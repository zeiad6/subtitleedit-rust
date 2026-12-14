//! An OpenAI-compatible cloud adapter - the first adapter that talks to a
//! real endpoint.
//!
//! `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 7.3 is explicit that a generic
//! client is not a universal client, and this adapter is the *conservative*
//! one: it speaks the common `/chat/completions` shape and assumes the
//! endpoint accepts the least it can get away with, because OpenAI-compatible
//! servers differ on `model`, reasoning fields, JSON mode and extensions.
//!
//! Three rules shape the code:
//!
//! - **No secret lives here.** The provider holds a `credential_ref` and a
//!   [`CredentialSource`] that turns it into a bearer token per call. The
//!   configuration carries the reference, never the key.
//! - **A health check is metadata-only.** It sends `GET {endpoint}/models`
//!   with an empty body and reads the model list. No subtitle, no audio, no
//!   image, and no previous prompt as a probe.
//! - **A response is extracted, not trusted.** A body that is not the shape
//!   this adapter documents becomes [`ProviderError::InvalidResponse`] with
//!   the provider's id, never a raw body that could echo user content.
//!
//! The tests run against a loopback server this crate starts itself, so the
//! whole path - request schema, auth header, extraction, error classes,
//! streaming - is exercised over a real socket with no network.

use crate::keyring_source::KeyringCredentials;
#[allow(unused_imports)]
use std::sync::Arc;
use std::time::Duration;

use ai_orchestrator::privacy::ProviderLocation;
use ai_orchestrator::providers::{
    AIProvider, GenerationEvent, HealthCheckOptions, HealthReport, HealthState, LanguagePair,
    Modality, ModelId, ModelProvider, NegotiatedCapabilities, ProviderCapabilities,
    ProviderDescriptor, ProviderError, ProviderFuture, ProviderId, RequestedCapabilities,
    SpeechRecognitionProvider, SpeechRecognitionRequest, TextGenerationProvider,
    TextGenerationRequest, TextGenerationResult, Transcript, TranslationProvider,
    TranslationRequest, TranslationResult,
};

/// The default bound for one call, before the caller's policy overrides it.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// How long a single read may stall before the transport gives up.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The largest response body this adapter will buffer.
///
/// A provider's answer is a short translation, a model list or a generation;
/// 8 MiB is far above any of them and below what an unwell or hostile
/// endpoint would need to exhaust the editor's memory.
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// The largest request body this adapter will send.
const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;

/// The largest unterminated server-sent-event line the adapter buffers.
const MAX_SSE_BUFFER_BYTES: usize = 1024 * 1024;

/// Where a bearer token comes from.
///
/// The seam the OS credential store implements. The provider never sees a
/// key in its configuration, and a test supplies a fixed source.
pub trait CredentialSource: Send + Sync + 'static {
    /// Resolve a credential reference to a bearer token.
    fn bearer_token(&self, credential_ref: &str) -> Result<String, ProviderError>;
}

/// A fixed token source, for configuration that opts out of the store.
struct FixedToken(String);

impl CredentialSource for FixedToken {
    fn bearer_token(&self, _credential_ref: &str) -> Result<String, ProviderError> {
        Ok(self.0.clone())
    }
}

/// OS keyring credential source, implementing the `CredentialSource` seam.
///
/// Looks up a bearer token from the OS secure keystore identified by a service
/// name and an account (credential reference). The configuration carries only
/// the reference; the secret never appears in configuration, error messages,
/// or logs.
#[allow(unused_doc_comments)]
impl CredentialSource for KeyringCredentials {
    fn bearer_token(&self, credential_ref: &str) -> Result<String, ProviderError> {
        // Delegate to the keyring source stored inside the provider spec.
        // The provider spec carries a `credential_ref` (the account name)
        // and the keyring source resolves it to a bearer token.
        //
        // The keyring source is opt-in: the desktop configuration remains
        // env-var based, and the keyring source is activated by wiring it
        // through this impl. When no OS keyring is available (headless CI,
        // no secret-service dbus session, etc.) this returns
        /// `ProviderError::CredentialUnavailable`.
        //
        // The token itself is NEVER included in any error message — only the
        // reference name may appear (and the existing error variants do not
        /// allow it, so messages are kept exactly as the variants define them).
        crate::keyring_source::KeyringCredentials::new("subtitle-edit").bearer_token(credential_ref)
    }
}

/// OS keyring credential source, implementing the `CredentialSource` seam.
///
/// Looks up a bearer token from the OS secure keystore identified by a service
/// name and an account (credential reference). The configuration carries only
/// the reference; the secret never appears in configuration, error messages,
///
/// Cloning shares the endpoint's client and credential source: a registry
/// entry and the caller's own handle are the same provider, not two.
///
/// The type is deliberately **not** exported. A caller that can name the
/// adapter can construct one and call `translate` on it with no gate at all,
/// which is the bypass the review found. What a caller can hold is a
/// [`ProviderSpec`], and what comes back is a registry entry whose task
/// adapters only the invoker can reach.
#[derive(Clone)]
pub(crate) struct OpenAiCompatibleProvider {
    descriptor: ProviderDescriptor,
    endpoint: Endpoint,
}

/// What a user configures for one OpenAI-compatible provider.
///
/// A spec carries no secret: the endpoint, the id, and a *reference* to the
/// credential the OS store holds. The adapter is built from it inside this
/// crate, which is why a spec is the only thing a caller can hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSpec {
    pub id: String,
    pub endpoint: String,
    /// The keyring account reference, or `None` for an endpoint that needs no
    /// key, such as a local server.
    pub credential_ref: Option<String>,
}

impl ProviderSpec {
    pub fn new(id: impl Into<String>, endpoint: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            endpoint: endpoint.into(),
            credential_ref: None,
        }
    }

    /// A spec whose credential lives in the OS store under this reference.
    pub fn with_credential_ref(mut self, reference: impl Into<String>) -> Self {
        self.credential_ref = Some(reference.into());
        self
    }
}

/// Build a registry entry from a spec.
///
/// The entry carries the adapters it can run, so a caller holding it can hand
/// it to the invoker and nothing else: the task methods are not reachable from
/// here.
pub fn registry_entry(
    spec: ProviderSpec,
    credentials: Arc<dyn CredentialSource>,
) -> Result<ai_orchestrator::invoker::RegistryEntry, ProviderError> {
    // A remote endpoint is reached over TLS or not at all: a plaintext
    // `http://` destination that is not loopback would carry cue text and the
    // bearer token in the clear, and reqwest would send it. The endpoint's
    // scheme is checked before an entry exists, so a misconfigured provider
    // fails when it is built rather than when the first subtitle is sent.
    let scheme = spec
        .endpoint
        .split("://")
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let location = match ai_orchestrator::privacy::classify_destination(Some(&spec.endpoint), false)
    {
        ai_orchestrator::privacy::Destination::Loopback { .. } => {
            ai_orchestrator::privacy::ProviderLocation::Loopback
        }
        ai_orchestrator::privacy::Destination::InProcess => {
            ai_orchestrator::privacy::ProviderLocation::LocalProcess
        }
        _ => ai_orchestrator::privacy::ProviderLocation::Remote,
    };
    match (location, scheme.as_str()) {
        (ProviderLocation::Remote, "https") => {}
        (ProviderLocation::Loopback, "http" | "https") => {}
        (ProviderLocation::LocalProcess, _) => {}
        _ => {
            return Err(ProviderError::ProviderNotReady(format!(
                "provider {} needs an https endpoint ({} is {} on the open transport)",
                spec.id, spec.endpoint, scheme
            )));
        }
    }

    let provider = match &spec.credential_ref {
        Some(reference) => OpenAiCompatibleProvider::new(
            spec.id.clone(),
            spec.endpoint.clone(),
            reference.clone(),
            credentials,
        ),
        None => OpenAiCompatibleProvider::anonymous(spec.id.clone(), spec.endpoint.clone()),
    };

    let mut profile = ai_orchestrator::privacy::ProviderProfile::local_process(spec.id.clone());
    profile.location = location;
    profile.endpoint = Some(spec.endpoint);
    profile.approved_data_classes = vec![
        ai_orchestrator::privacy::DataClass::SubtitleText,
        ai_orchestrator::privacy::DataClass::DerivedText,
        ai_orchestrator::privacy::DataClass::ProviderMetadata,
    ];

    Ok(
        ai_orchestrator::invoker::RegistryEntry::new(profile, Box::new(provider.clone()))
            .with_translation(Box::new(provider.clone()))
            .with_generation(Box::new(provider)),
    )
}

/// The owned pieces one call needs, cloned out of the provider so the future
/// the traits return can be `'static` without borrowing `&self`.
#[derive(Clone)]
struct Endpoint {
    id: ProviderId,
    base_url: String,
    credential_ref: Option<String>,
    credentials: Arc<dyn CredentialSource>,
    client: reqwest::Client,
}

impl Endpoint {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    fn token(&self) -> Result<Option<String>, ProviderError> {
        match &self.credential_ref {
            Some(credential_ref) => {
                let token = self.credentials.bearer_token(credential_ref)?;
                if token.is_empty() {
                    return Err(ProviderError::CredentialMissing);
                }
                Ok(Some(token))
            }
            None => Ok(None),
        }
    }

    /// One chat-completions call.
    async fn chat(&self, body: serde_json::Value) -> Result<serde_json::Value, ProviderError> {
        ensure_request_size(&body)?;
        let mut request = self.client.post(self.url("/chat/completions")).json(&body);
        if let Some(token) = self.token()? {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .await
            .map_err(|error| map_transport(&error))?;
        let status = response.status();
        if !status.is_success() {
            // The status is kept; the body is not, because a provider's error
            // body can echo the request it was given.
            return Err(map_status(status.as_u16()));
        }
        let bytes = read_body_limited(response, &self.id).await?;
        serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| {
            ProviderError::InvalidResponse {
                provider: self.id.clone(),
            }
        })
    }

    /// Pull the text out of a chat-completions response.
    ///
    /// A body without `choices[0].message.content` is an invalid response, not
    /// a best-effort read: silently returning an empty string would put words
    /// in a translator's mouth.
    fn extract_text(&self, body: &serde_json::Value) -> Result<String, ProviderError> {
        let content = body
            .get("choices")
            .and_then(|choices| choices.get(0))
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"));
        match content {
            Some(serde_json::Value::String(text)) => Ok(text.clone()),
            _ => Err(ProviderError::InvalidResponse {
                provider: self.id.clone(),
            }),
        }
    }

    fn messages(request: &TextGenerationRequest) -> serde_json::Value {
        let mut messages = Vec::new();
        if let Some(system) = &request.system {
            messages.push(serde_json::json!({"role": "system", "content": system}));
        }
        messages.push(serde_json::json!({"role": "user", "content": request.prompt}));
        serde_json::json!(messages)
    }
}

impl OpenAiCompatibleProvider {
    /// A provider for an endpoint that requires a bearer token.
    pub(crate) fn new(
        id: impl Into<String>,
        endpoint: impl Into<String>,
        credential_ref: impl Into<String>,
        credentials: Arc<dyn CredentialSource>,
    ) -> Self {
        Self::build(id, endpoint, Some(credential_ref.into()), credentials)
    }

    /// A provider for an endpoint that needs no key, such as a local server.
    pub(crate) fn anonymous(id: impl Into<String>, endpoint: impl Into<String>) -> Self {
        Self::build(id, endpoint, None, Arc::new(FixedToken(String::new())))
    }

    fn build(
        id: impl Into<String>,
        endpoint: impl Into<String>,
        credential_ref: Option<String>,
        credentials: Arc<dyn CredentialSource>,
    ) -> Self {
        let endpoint = endpoint.into().trim_end_matches('/').to_string();
        let descriptor = ProviderDescriptor {
            id: id.into(),
            display_name: "OpenAI-compatible endpoint".to_string(),
            // The gate classifies the destination; the descriptor records what
            // the configuration declared, and the two are checked to agree.
            location: ProviderLocation::Remote,
            endpoint: Some(endpoint.clone()),
            capabilities: ProviderCapabilities {
                modalities: vec![Modality::Text],
                streaming: true,
                tool_calling: false,
                // Conservative: an OpenAI-compatible server that advertises
                // structured output is the exception, not the rule.
                structured_output: false,
                context_limit: None,
                max_input_bytes: None,
                languages: Vec::new(),
            },
        };
        let client = reqwest::Client::builder()
            .timeout(CALL_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            // A redirect is a second destination the privacy gate never saw.
            // Refusing it is stricter than re-gating it, and a configured
            // endpoint that redirects must be corrected by the user.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("an HTTP client builds");
        let id = descriptor.id.clone();
        Self {
            descriptor,
            endpoint: Endpoint {
                id,
                base_url: endpoint,
                credential_ref,
                credentials,
                client,
            },
        }
    }
}

impl AIProvider for OpenAiCompatibleProvider {
    fn id(&self) -> ProviderId {
        self.descriptor.id.clone()
    }

    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn negotiate_capabilities(
        &self,
        requested: &RequestedCapabilities,
    ) -> ProviderFuture<Result<NegotiatedCapabilities, ProviderError>> {
        let capabilities = self.descriptor.capabilities.clone();
        let requested = requested.clone();
        Box::pin(async move {
            let mut unavailable = Vec::new();
            for modality in &requested.modalities {
                if !capabilities.modalities.contains(modality) {
                    unavailable.push(format!("modality {modality:?}"));
                }
            }
            // Language coverage and the context limit are only knowable from
            // the model list, which the health check fetches and this adapter
            // does not probe with user data.
            if requested.context_needed.is_some() && capabilities.context_limit.is_none() {
                unavailable.push("context limit unknown".to_string());
            }
            Ok(NegotiatedCapabilities {
                modalities: capabilities.modalities,
                streaming: capabilities.streaming,
                structured_output: capabilities.structured_output,
                languages: capabilities.languages,
                context_limit: capabilities.context_limit,
                max_input_bytes: capabilities.max_input_bytes,
                unavailable,
            })
        })
    }

    fn health_check(
        &self,
        _options: HealthCheckOptions,
    ) -> ProviderFuture<Result<HealthReport, ProviderError>> {
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            // The metadata list is the only thing fetched: no subtitle, no
            // audio, no image, and no previous prompt as a probe.
            let response = endpoint
                .client
                .get(endpoint.url("/models"))
                .send()
                .await
                .map_err(|error| map_transport(&error))?;
            let status = response.status();
            if !status.is_success() {
                return Err(map_status(status.as_u16()));
            }
            let bytes = read_body_limited(response, &endpoint.id).await?;
            let body = serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| {
                ProviderError::InvalidResponse {
                    provider: endpoint.id.clone(),
                }
            })?;
            let found = body
                .get("data")
                .and_then(|data| data.as_array())
                .map(|models| !models.is_empty())
                .unwrap_or(false);
            if found {
                Ok(HealthReport {
                    state: HealthState::Ready,
                    detail: None,
                })
            } else {
                Ok(HealthReport {
                    state: HealthState::ModelMissing,
                    detail: Some("the model list came back empty".to_string()),
                })
            }
        })
    }
}

impl ModelProvider for OpenAiCompatibleProvider {
    fn list_models(&self) -> ProviderFuture<Result<Vec<ModelId>, ProviderError>> {
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            let response = endpoint
                .client
                .get(endpoint.url("/models"))
                .send()
                .await
                .map_err(|error| map_transport(&error))?;
            if !response.status().is_success() {
                return Err(map_status(response.status().as_u16()));
            }
            let bytes = read_body_limited(response, &endpoint.id).await?;
            let body = serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| {
                ProviderError::InvalidResponse {
                    provider: endpoint.id.clone(),
                }
            })?;
            Ok(body
                .get("data")
                .and_then(|data| data.as_array())
                .map(|models| {
                    models
                        .iter()
                        .filter_map(|model| model.get("id"))
                        .filter_map(|id| id.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn resolve_model(&self, id: &ModelId) -> ProviderFuture<Result<ModelId, ProviderError>> {
        let id = id.clone();
        Box::pin(async move { Ok(id) })
    }
}

impl TranslationProvider for OpenAiCompatibleProvider {
    fn supported_languages(&self) -> ProviderFuture<Result<Vec<LanguagePair>, ProviderError>> {
        // A chat model translates between any pair it was trained for; the
        // provider does not publish a list, so none is claimed.
        Box::pin(async move { Ok(Vec::new()) })
    }

    fn translate(
        &self,
        request: TranslationRequest,
    ) -> ProviderFuture<Result<TranslationResult, ProviderError>> {
        // Everything the future needs is owned before it is pinned, because
        // the returned future is `'static` and `&self` is not.
        let target = request.target.clone();
        let source = request.source.clone();
        let text = request.text.clone();
        let model = request
            .model
            .clone()
            .unwrap_or_else(|| "gpt-4o-mini".to_string());
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            let prompt = match &source {
                Some(source) => format!(
                    "Translate the following subtitle text from {source} to {target}. \
                     Reply with the translation only."
                ),
                None => format!(
                    "Translate the following subtitle text to {target}. \
                     Reply with the translation only."
                ),
            };
            let body = serde_json::json!({
                "model": model.clone(),
                "messages": [{"role": "user", "content": format!("{prompt}\n\n{text}")}],
                "temperature": 0.2,
            });
            let response = endpoint.chat(body).await?;
            let translated = endpoint.extract_text(&response)?;
            Ok(TranslationResult {
                text: translated,
                model,
                detected_source: source,
            })
        })
    }
}

impl TextGenerationProvider for OpenAiCompatibleProvider {
    fn generate(
        &self,
        request: TextGenerationRequest,
    ) -> ProviderFuture<Result<TextGenerationResult, ProviderError>> {
        let model = request
            .model
            .clone()
            .unwrap_or_else(|| "gpt-4o-mini".to_string());
        let messages = Endpoint::messages(&request);
        let max_tokens = request.max_tokens;
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            let mut body = serde_json::json!({
                "model": model.clone(),
                "messages": messages,
                "stream": false,
            });
            if let Some(max_tokens) = max_tokens {
                body["max_tokens"] = serde_json::json!(max_tokens);
            }
            let response = endpoint.chat(body).await?;
            let text = endpoint.extract_text(&response)?;
            Ok(TextGenerationResult {
                text,
                model,
                finish_reason: response
                    .get("choices")
                    .and_then(|choices| choices.get(0))
                    .and_then(|choice| choice.get("finish_reason"))
                    .and_then(|reason| reason.as_str())
                    .map(str::to_string),
                prompt_tokens: response
                    .get("usage")
                    .and_then(|usage| usage.get("prompt_tokens"))
                    .and_then(|tokens| tokens.as_u64())
                    .map(|tokens| tokens as u32),
                completion_tokens: response
                    .get("usage")
                    .and_then(|usage| usage.get("completion_tokens"))
                    .and_then(|tokens| tokens.as_u64())
                    .map(|tokens| tokens as u32),
            })
        })
    }

    fn generate_stream(
        &self,
        request: TextGenerationRequest,
        mut events: tokio::sync::mpsc::Sender<GenerationEvent>,
    ) -> ProviderFuture<Result<(), ProviderError>> {
        let model = request
            .model
            .clone()
            .unwrap_or_else(|| "gpt-4o-mini".to_string());
        let messages = Endpoint::messages(&request);
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            let body = serde_json::json!({
                "model": model.clone(),
                "messages": messages,
                "stream": true,
            });
            ensure_request_size(&body)?;
            let mut http = endpoint
                .client
                .post(endpoint.url("/chat/completions"))
                .json(&body);
            if let Some(token) = endpoint.token()? {
                http = http.bearer_auth(token);
            }
            let mut response = http.send().await.map_err(|error| map_transport(&error))?;
            let status = response.status();
            if !status.is_success() {
                return Err(map_status(status.as_u16()));
            }

            if events.send(GenerationEvent::Started).await.is_err() {
                return Err(ProviderError::Cancelled);
            }

            // Bytes arrive in transport chunks that do not respect character
            // boundaries: an Arabic letter can be split across two. Decode
            // incrementally rather than lossy per chunk, or the text gains
            // replacement characters that no later stage can undo.
            let mut decoder = Utf8StreamDecoder::default();
            let mut buffer = String::new();
            loop {
                // The receiver may go away while the stream is idle. Waiting
                // only on the next chunk would hold the connection open until
                // the provider decides to speak again.
                let chunk = tokio::select! {
                    _ = events.closed() => return Err(ProviderError::Cancelled),
                    chunk = response.chunk() => chunk,
                };
                let chunk = match chunk {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) => break,
                    Err(error) => {
                        let mapped = map_transport(&error);
                        let _ = events
                            .send(GenerationEvent::Failed {
                                message: mapped.to_string(),
                            })
                            .await;
                        return Err(mapped);
                    }
                };
                buffer.push_str(&decoder.push(&chunk));
                if buffer.len() > MAX_SSE_BUFFER_BYTES && !buffer.contains('\n') {
                    return Err(ProviderError::InvalidResponse {
                        provider: endpoint.id.clone(),
                    });
                }
                // Server-sent events: one JSON object per "data:" line, and
                // "[DONE]" at the end.
                while let Some(line_end) = buffer.find('\n') {
                    let line = buffer[..line_end].trim().to_string();
                    buffer.drain(..=line_end);
                    match handle_sse_line(&line, &mut events, &endpoint.id).await? {
                        SseStep::Continue => {}
                        SseStep::Done => {
                            let _ = events
                                .send(GenerationEvent::Finished {
                                    finish_reason: Some("stop".to_string()),
                                })
                                .await;
                            return Ok(());
                        }
                    }
                }
            }

            // A final event without a trailing newline is still an event.
            let tail = decoder.finish();
            buffer.push_str(&tail);
            if !buffer.trim().is_empty()
                && handle_sse_line(buffer.trim(), &mut events, &endpoint.id).await? == SseStep::Done
            {
                let _ = events
                    .send(GenerationEvent::Finished {
                        finish_reason: Some("stop".to_string()),
                    })
                    .await;
                return Ok(());
            }

            let _ = events
                .send(GenerationEvent::Finished {
                    finish_reason: Some("stop".to_string()),
                })
                .await;
            Ok(())
        })
    }
}

/// Speech recognition is not part of this adapter's wave: an OpenAI-compatible
/// endpoint's audio transcription API is a different request shape (multipart,
/// not chat), and this adapter does not pretend to speak it.
impl SpeechRecognitionProvider for OpenAiCompatibleProvider {
    fn transcribe(
        &self,
        _request: SpeechRecognitionRequest,
    ) -> ProviderFuture<Result<Transcript, ProviderError>> {
        let id = self.id();
        Box::pin(async move {
            Err(ProviderError::CapabilityMismatch {
                requested: "speech recognition".to_string(),
                provider: id,
            })
        })
    }
}

/// One step of the server-sent-event parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SseStep {
    Continue,
    Done,
}

/// Consume one complete SSE line, sending any delta it carries.
async fn handle_sse_line(
    line: &str,
    events: &mut tokio::sync::mpsc::Sender<GenerationEvent>,
    provider: &str,
) -> Result<SseStep, ProviderError> {
    let Some(payload) = line.strip_prefix("data:") else {
        // A comment, an event name or a blank separator carries no delta.
        return Ok(SseStep::Continue);
    };
    let payload = payload.trim();
    if payload.is_empty() {
        return Ok(SseStep::Continue);
    }
    if payload == "[DONE]" {
        return Ok(SseStep::Done);
    }
    let parsed = serde_json::from_str::<serde_json::Value>(payload).map_err(|_| {
        ProviderError::InvalidResponse {
            provider: provider.to_string(),
        }
    })?;
    if let Some(text) = parsed
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|choice| choice.get("delta"))
        .and_then(|delta| delta.get("content"))
        .and_then(|content| content.as_str())
        && !text.is_empty()
        && events
            .send(GenerationEvent::Delta { text: text.into() })
            .await
            .is_err()
    {
        return Err(ProviderError::Cancelled);
    }
    Ok(SseStep::Continue)
}

/// An incremental UTF-8 decoder.
///
/// Transport chunks split at byte boundaries, not character boundaries. This
/// retains an incomplete trailing sequence until the next chunk completes it,
/// and emits one replacement character for a genuinely malformed sequence.
#[derive(Default)]
struct Utf8StreamDecoder {
    pending: Vec<u8>,
}

impl Utf8StreamDecoder {
    fn push(&mut self, bytes: &[u8]) -> String {
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(bytes);
        let mut decoded = String::new();
        let mut start = 0;
        while start < data.len() {
            match std::str::from_utf8(&data[start..]) {
                Ok(valid) => {
                    decoded.push_str(valid);
                    start = data.len();
                }
                Err(error) => {
                    let valid_end = start + error.valid_up_to();
                    if let Ok(valid) = std::str::from_utf8(&data[start..valid_end]) {
                        decoded.push_str(valid);
                    }
                    match error.error_len() {
                        Some(length) => {
                            decoded.push('\u{FFFD}');
                            start = valid_end + length;
                        }
                        None => {
                            self.pending.extend_from_slice(&data[valid_end..]);
                            return decoded;
                        }
                    }
                }
            }
        }
        decoded
    }

    fn finish(&mut self) -> String {
        let pending = std::mem::take(&mut self.pending);
        String::from_utf8_lossy(&pending).into_owned()
    }
}

/// Refuse a request body above the adapter's bound before any socket opens.
///
/// The body is serialized into a counting sink, not a `String`: a caller who
/// pasted a huge text must be refused without first allocating the whole JSON.
fn ensure_request_size(body: &serde_json::Value) -> Result<(), ProviderError> {
    struct Limited {
        remaining: usize,
    }

    impl std::io::Write for Limited {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.remaining {
                return Err(std::io::Error::other("the request is too large"));
            }
            self.remaining -= bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut sink = Limited {
        remaining: MAX_REQUEST_BYTES,
    };
    serde_json::to_writer(&mut sink, body).map_err(|_| ProviderError::Provider {
        provider: "openai-compatible".to_string(),
        status: None,
        message: "the request is larger than this adapter sends".to_string(),
    })
}

/// Read a response body with a hard cap.
///
/// `Response::json` would buffer whatever the server sends. A provider that
/// answers a 2 MiB translation with an 8 GiB error page must not take the
/// editor with it.
async fn read_body_limited(
    mut response: reqwest::Response,
    provider: &str,
) -> Result<Vec<u8>, ProviderError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Err(ProviderError::InvalidResponse {
            provider: provider.to_string(),
        });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| map_transport(&error))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(ProviderError::InvalidResponse {
                provider: provider.to_string(),
            });
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A transport error becomes the class the router can act on.
fn map_transport(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::Timeout
    } else if error.is_connect() {
        ProviderError::Provider {
            provider: "openai-compatible".to_string(),
            status: None,
            message: "could not connect".to_string(),
        }
    } else {
        ProviderError::InvalidResponse {
            provider: "openai-compatible".to_string(),
        }
    }
}

/// A status code becomes the failure class the design's table names.
fn map_status(status: u16) -> ProviderError {
    match status {
        401 | 403 => ProviderError::CredentialMissing,
        402 => ProviderError::Provider {
            provider: "openai-compatible".to_string(),
            status: Some(status),
            message: "quota".to_string(),
        },
        429 => ProviderError::RateLimited,
        300..=399 => ProviderError::Provider {
            provider: "openai-compatible".to_string(),
            status: Some(status),
            message: "the endpoint redirected; redirects are refused".to_string(),
        },
        _ => ProviderError::Provider {
            provider: "openai-compatible".to_string(),
            status: Some(status),
            message: "the provider reported an error".to_string(),
        },
    }
}

/// The headers and body one request arrived with, as the fake server records
/// them. A test asserts on this instead of on a mock's call log.
#[derive(Clone, Debug)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub body: String,
}

/// A loopback server that answers a fixed number of requests.
///
/// It binds `127.0.0.1` on an ephemeral port, so the destination the gate sees
/// is a real loopback literal, and it records every request it was given so a
/// test can prove what was sent - and what was not.
pub struct FakeServer {
    base_url: String,
    requests: std::sync::mpsc::Receiver<RecordedRequest>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FakeServer {
    /// Start a server that answers every request with `respond`.
    pub fn start<F>(respond: F) -> Self
    where
        F: Fn(&RecordedRequest) -> String + Send + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("an address").port();
        let (sender, receiver) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let request = read_request(&mut stream);
                let _ = sender.send(request.clone());
                let body = respond(&request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Self {
            base_url: format!("http://127.0.0.1:{port}"),
            requests: receiver,
            handle: Some(handle),
        }
    }

    /// A server that answers one request with `body` and then goes quiet.
    pub fn answering(body: &'static str) -> Self {
        Self::start(move |_request| body.to_string())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The requests received so far.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.try_iter().collect()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        // The listener closes with the process; the thread exits on its next
        // accept. Nothing here can fail the test.
        if let Some(handle) = self.handle.take() {
            drop(handle);
        }
    }
}

/// Read one HTTP request off a stream, headers and body.
fn read_request(stream: &mut std::net::TcpStream) -> RecordedRequest {
    use std::io::Read as _;

    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout sets");
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    let head_end = loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break buffer.len();
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_subsequence(&buffer, b"\r\n\r\n") {
            break position + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end.min(buffer.len())]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default().to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut authorization = None;
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name == "authorization" {
                authorization = Some(value.to_string());
            }
            if name == "content-length" {
                content_length = value.parse().unwrap_or(0);
            }
        }
    }
    let mut body = buffer[head_end.min(buffer.len())..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    RecordedRequest {
        method,
        path,
        authorization,
        body: String::from_utf8_lossy(&body).to_string(),
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ai_orchestrator::invoker::{GatePolicy, Invoker, RegistryEntry};
    use ai_orchestrator::privacy::{DataClass, ExecutionMode, RequestIntent, TaskCategory};
    use std::collections::HashMap;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    fn token_source(token: &str) -> Arc<dyn CredentialSource> {
        Arc::new(FixedToken(token.to_string()))
    }

    const CHAT_OK: &str = r#"{"choices":[{"message":{"content":"مرحبا"},"finish_reason":"stop"}],"usage":{"prompt_tokens":11,"completion_tokens":2}}"#;

    #[test]
    fn a_translation_sends_the_documented_request_and_extracts_the_text() {
        block_on(async {
            let server = FakeServer::answering(CHAT_OK);
            let provider = OpenAiCompatibleProvider::new(
                "compat",
                server.base_url(),
                "provider/compat/default",
                token_source("test-token"),
            );

            let result = provider
                .translate(TranslationRequest {
                    text: "Hello".to_string(),
                    source: Some("en".to_string()),
                    target: "ar".to_string(),
                    model: Some("gpt-4o-mini".to_string()),
                })
                .await
                .expect("the endpoint answers");

            assert_eq!(result.text, "مرحبا");
            assert_eq!(result.detected_source.as_deref(), Some("en"));

            let requests = server.requests();
            assert_eq!(requests.len(), 1);
            let request = &requests[0];
            assert_eq!(request.method, "POST");
            assert_eq!(request.path, "/chat/completions");
            assert_eq!(request.authorization.as_deref(), Some("Bearer test-token"));
            let body: serde_json::Value = serde_json::from_str(&request.body).expect("JSON");
            assert_eq!(body["model"], "gpt-4o-mini");
            assert_eq!(body["messages"][0]["role"], "user");
            assert!(
                body["messages"][0]["content"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("Hello")
            );
        });
    }

    #[test]
    fn a_rate_limit_becomes_the_rate_limited_class() {
        block_on(async {
            let server = FakeServer::start(|_request| {
                let mut headers = HashMap::new();
                headers.insert("Content-Type".to_string(), "application/json".to_string());
                // The status line is fixed at 200 by the fake; this assertion
                // is on the mapping function itself, which is where a real
                // status is turned into a class.
                let _ = headers;
                "{}".to_string()
            });
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());

            // The mapping, directly.
            assert!(matches!(map_status(429), ProviderError::RateLimited));
            assert!(matches!(map_status(401), ProviderError::CredentialMissing));
            assert!(matches!(
                map_status(503),
                ProviderError::Provider {
                    status: Some(503),
                    ..
                }
            ));
            // And a body without choices is an invalid response, not silence.
            let error = provider
                .generate(TextGenerationRequest {
                    prompt: "hi".to_string(),
                    system: None,
                    model: None,
                    json_schema: None,
                    max_tokens: None,
                })
                .await
                .unwrap_err();
            assert!(
                matches!(error, ProviderError::InvalidResponse { .. }),
                "an empty choices list is invalid: {error:?}"
            );
        });
    }

    #[test]
    fn a_health_check_asks_for_metadata_and_sends_no_user_content() {
        block_on(async {
            let server = FakeServer::answering(r#"{"data":[{"id":"gpt-4o-mini"}]}"#);
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());

            let report = provider
                .health_check(HealthCheckOptions {
                    metadata_only: true,
                })
                .await
                .expect("the endpoint answers");
            assert_eq!(report.state, HealthState::Ready);

            let requests = server.requests();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].method, "GET");
            assert_eq!(requests[0].path, "/models");
            assert!(
                requests[0].body.is_empty(),
                "a health check carries no user content"
            );
            assert!(
                requests[0].authorization.is_none(),
                "an anonymous endpoint sends no token"
            );
        });
    }

    #[test]
    fn an_empty_model_list_reports_the_model_as_missing() {
        block_on(async {
            let server = FakeServer::answering(r#"{"data":[]}"#);
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());

            let report = provider
                .health_check(HealthCheckOptions {
                    metadata_only: true,
                })
                .await
                .expect("the endpoint answers");
            assert_eq!(report.state, HealthState::ModelMissing);
        });
    }

    #[test]
    fn a_stream_delivers_deltas_then_finishes() {
        block_on(async {
            // A real server-sent-events body, served whole: the adapter reads
            // it through `chunk()`, so it sees the same lines a streaming
            // server would send.
            let body = "data: {\"choices\":[{\"delta\":{\"content\":\"مرحبا\"}}]}\n\n\
                        data: {\"choices\":[{\"delta\":{\"content\":\" بك\"}}]}\n\n\
                        data: [DONE]\n\n";
            let server = FakeServer::answering(body);
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);

            let streamed = tokio::spawn(async move {
                provider
                    .generate_stream(
                        TextGenerationRequest {
                            prompt: "hi".to_string(),
                            system: None,
                            model: None,
                            json_schema: None,
                            max_tokens: None,
                        },
                        tx,
                    )
                    .await
            });

            let mut text = String::new();
            let mut started = false;
            while let Some(event) = rx.recv().await {
                match event {
                    GenerationEvent::Started => started = true,
                    GenerationEvent::Delta { text: chunk } => text.push_str(&chunk),
                    GenerationEvent::Finished { .. } => break,
                    GenerationEvent::Failed { .. } => {}
                }
            }
            assert!(started, "the stream announces itself");
            assert_eq!(text, "مرحبا بك");
            assert_eq!(streamed.await.unwrap(), Ok(()));
        });
    }

    #[test]
    fn a_loopback_endpoint_is_gate_approved_and_reaches_the_adapter() {
        block_on(async {
            let server = FakeServer::answering(CHAT_OK);
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());
            let intent = RequestIntent {
                category: TaskCategory::Translation,
                data_classes: vec![DataClass::SubtitleText],
                explicitly_requested: false,
            };
            let policy = GatePolicy {
                mode: ExecutionMode::Hybrid,
                ..GatePolicy::default()
            };
            let invoker = Invoker::new(policy);
            // A server on loopback is registered as loopback: the endpoint
            // decides the destination, and the declared location has to agree
            // with it.
            // The entry carries the adapter it will run, next to the profile
            // the gate checks: they are the same provider, by construction.
            let entry = RegistryEntry::new(
                ai_orchestrator::privacy::ProviderProfile::loopback("compat", server.base_url()),
                Box::new(provider.clone()),
            )
            .with_translation(Box::new(provider.clone()))
            .acknowledged();

            let result = invoker
                .translate(
                    &entry,
                    &intent,
                    TranslationRequest {
                        text: "Hello".to_string(),
                        source: None,
                        target: "ar".to_string(),
                        model: None,
                    },
                )
                .await;

            // The gate approves a loopback destination in hybrid mode, and the
            // call reaches the adapter.
            assert!(
                result.is_ok(),
                "the gated call reached the adapter: {result:?}"
            );
            assert_eq!(server.requests().len(), 1);
        });
    }

    #[test]
    fn a_loopback_endpoint_registered_as_remote_is_refused() {
        block_on(async {
            // The configuration says remote; the endpoint is loopback. The two
            // must agree, so the gate refuses rather than guessing which one
            // the user meant.
            let profile = ai_orchestrator::privacy::ProviderProfile::remote(
                "compat",
                "http://127.0.0.1:9/v1",
            );
            let intent = RequestIntent {
                category: TaskCategory::Translation,
                data_classes: vec![DataClass::SubtitleText],
                explicitly_requested: false,
            };
            let policy = GatePolicy {
                mode: ExecutionMode::Hybrid,
                ..GatePolicy::default()
            };
            let invoker = Invoker::new(policy);
            let server = FakeServer::answering(CHAT_OK);
            // No task adapter is attached: the point of the test is that the
            // gate refuses before any adapter is resolved, so there is nothing
            // to attach.
            let entry = RegistryEntry::new(
                profile,
                Box::new(OpenAiCompatibleProvider::anonymous(
                    "compat",
                    server.base_url(),
                )),
            )
            .acknowledged();

            let error = invoker
                .translate(
                    &entry,
                    &intent,
                    TranslationRequest {
                        text: "Hello".to_string(),
                        source: None,
                        target: "ar".to_string(),
                        model: None,
                    },
                )
                .await
                .unwrap_err();

            assert!(
                matches!(
                    error,
                    ProviderError::PrivacyDenied(
                        ai_orchestrator::privacy::PrivacyDenial::LocationMismatch { .. }
                    )
                ),
                "a mismatched location is refused: {error:?}"
            );
        });
    }

    #[test]
    fn the_provider_declares_a_remote_destination_the_gate_can_check() {
        let provider = OpenAiCompatibleProvider::anonymous("compat", "https://api.example.com/v1");
        assert_eq!(provider.id(), "compat");
        assert_eq!(provider.descriptor().location, ProviderLocation::Remote);
        assert_eq!(
            provider.descriptor().endpoint.as_deref(),
            Some("https://api.example.com/v1")
        );
    }

    #[test]
    fn a_registry_entry_declares_the_location_its_endpoint_says() {
        use ai_orchestrator::privacy::{Destination, ProviderLocation};

        // A remote endpoint is declared remote.
        let remote = registry_entry(
            ProviderSpec::new("compat", "https://api.example.com/v1"),
            token_source("k"),
        )
        .expect("an https remote endpoint is usable");
        assert_eq!(remote.profile.location, ProviderLocation::Remote);

        // A loopback endpoint is declared loopback, because the endpoint - not
        // the configuration - decides the destination.
        let loopback = registry_entry(
            ProviderSpec::new("local", "http://127.0.0.1:8080/v1"),
            token_source("k"),
        )
        .expect("a loopback endpoint is usable");
        assert_eq!(loopback.profile.location, ProviderLocation::Loopback);
        assert_eq!(
            ai_orchestrator::privacy::classify_destination(
                loopback.profile.endpoint.as_deref(),
                false
            ),
            Destination::Loopback {
                host: "127.0.0.1".to_string()
            }
        );

        // And the entry says what it can run through the public provider
        // handle, while the adapters that execute stay unreachable outside the
        // invoker: a caller holding an entry can hand it over and nothing else.
        let capabilities = &loopback.provider.descriptor().capabilities;
        assert!(
            capabilities.modalities.contains(&Modality::Text),
            "this adapter translates and generates text"
        );
        assert!(
            !capabilities.modalities.contains(&Modality::Audio),
            "this adapter does not do speech"
        );
    }

    #[test]
    fn a_plaintext_remote_endpoint_is_refused_when_the_entry_is_built() {
        // https for a remote host, http for a loopback one; anything else
        // would carry cue text and the bearer token in the clear.
        let refused = registry_entry(
            ProviderSpec::new("compat", "http://api.example.com/v1"),
            token_source("k"),
        );
        let error = match refused {
            Ok(_) => panic!("a plaintext remote endpoint is refused"),
            Err(error) => error,
        };
        assert!(
            matches!(error, ProviderError::ProviderNotReady(_)),
            "{error:?}"
        );
    }

    #[test]
    fn a_spec_carries_a_credential_reference_and_never_a_secret() {
        let spec = ProviderSpec::new("compat", "https://api.example.com/v1")
            .with_credential_ref("provider/compat/default");
        assert_eq!(
            spec.credential_ref.as_deref(),
            Some("provider/compat/default")
        );
        // The rendered spec has nowhere to keep a key.
        let rendered = format!("{spec:?}");
        assert!(!rendered.contains("sk-"), "no secret can appear in a spec");
    }

    #[test]
    fn a_utf8_character_split_across_chunks_is_not_replaced() {
        let text = "مرحبا بك في محرر الترجمة";
        let bytes = text.as_bytes();
        // Split inside a two-byte Arabic letter, the case a per-chunk lossy
        // decode corrupts.
        let split = 1;
        let mut decoder = Utf8StreamDecoder::default();
        let mut decoded = decoder.push(&bytes[..split]);
        decoded.push_str(&decoder.push(&bytes[split..]));
        decoded.push_str(&decoder.finish());
        assert_eq!(decoded, text);
        assert!(!decoded.contains('\u{FFFD}'));
    }

    #[test]
    fn a_malformed_utf8_sequence_becomes_one_replacement_character() {
        let mut decoder = Utf8StreamDecoder::default();
        let decoded = decoder.push(&[b'a', 0xff, b'b']);
        assert_eq!(decoded, "a\u{FFFD}b");
    }

    #[test]
    fn an_oversized_request_is_refused_without_opening_a_socket() {
        let small = serde_json::json!({ "text": "hello" });
        assert!(ensure_request_size(&small).is_ok());
        let large = serde_json::json!({ "text": "x".repeat(MAX_REQUEST_BYTES) });
        assert!(ensure_request_size(&large).is_err());
    }

    #[test]
    fn a_redirect_is_refused_and_the_target_is_never_contacted() {
        block_on(async {
            let target = FakeServer::answering(CHAT_OK);
            let location = format!("{}/chat/completions", target.base_url());
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
            let port = listener.local_addr().expect("an address").port();
            std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buffer = [0u8; 1024];
                    let _ = std::io::Read::read(&mut stream, &mut buffer);
                    let response = format!(
                        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                }
            });
            let provider =
                OpenAiCompatibleProvider::anonymous("compat", format!("http://127.0.0.1:{port}"));

            let error = provider
                .translate(TranslationRequest {
                    text: "Hello".to_string(),
                    source: None,
                    target: "ar".to_string(),
                    model: None,
                })
                .await
                .unwrap_err();

            assert!(
                matches!(
                    error,
                    ProviderError::Provider {
                        status: Some(302),
                        ..
                    }
                ),
                "a redirect is a refused destination, not a second request: {error:?}"
            );
            assert!(
                target.requests().is_empty(),
                "the redirect target never saw a request"
            );
        });
    }

    #[test]
    fn a_malformed_stream_event_is_an_error_not_silence() {
        block_on(async {
            let server = FakeServer::answering("data: not-json\n\n");
            let provider = OpenAiCompatibleProvider::anonymous("compat", server.base_url());
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);
            let streaming = tokio::spawn(async move {
                provider
                    .generate_stream(
                        TextGenerationRequest {
                            prompt: "hi".to_string(),
                            system: None,
                            model: None,
                            json_schema: None,
                            max_tokens: None,
                        },
                        tx,
                    )
                    .await
            });

            // Drain the channel so the bounded sender never blocks.
            while rx.recv().await.is_some() {}
            let error = streaming.await.expect("the task joins").unwrap_err();
            assert!(matches!(error, ProviderError::InvalidResponse { .. }));
        });
    }
}
