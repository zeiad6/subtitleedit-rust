//! Privacy-gated subtitle translation through an OpenAI-compatible endpoint.
//!
//! The desktop does not talk to the provider directly. It builds the
//! registry entry the adapter exposes, hands it to the invoker, and lets the
//! privacy gate approve or refuse every cue. A loopback endpoint is local and
//! may run in `LocalOnly` mode; a remote endpoint needs three separate
//! decisions from the user — cloud use for the translation category, the
//! provider's data-handling disclosure acknowledged, and an endpoint that is
//! not blocked by the offline switch — so no cue text leaves the machine
//! unless the user said each one explicitly.
//!
//! # Limits
//!
//! - One run translates at most [`MAX_CUES`] non-empty cues, one request per
//!   cue, in document order. This keeps a runaway selection from spending an
//!   unbounded amount of a user's quota.
//! - A cue over [`MAX_CUE_CHARS`] characters is refused rather than truncated.
//! - The credential is an environment variable *name*. The value is read when
//!   a call is made and is never stored in preferences or in the document.
//! - A failed run applies nothing: the caller receives the translated texts
//!   only after every cue succeeded, and applies them as one undo step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The OS credential store service the keyring source looks in.
///
/// The configuration carries only the reference; the store carries the token.
const KEYRING_SERVICE: &str = "subtitle-edit";

use ai_orchestrator::invoker::{GatePolicy, Invoker};
use ai_orchestrator::privacy::{DataClass, ExecutionMode, RequestIntent, TaskCategory};
use ai_orchestrator::providers::{ModelId, ProviderError, TranslationRequest};
use cloud_providers::keyring_source::KeyringCredentials;
use cloud_providers::openai_compatible::{CredentialSource, ProviderSpec, registry_entry};
use cloud_providers::{CloudAi, cloud_error};
use core::{Cancel, Subtitle};
use local_providers::local_error;
use local_providers::translation::MAX_INPUT_BYTES;
use local_providers::{LlamaCompletion, LocalTranslation};
use translation_engine::translation_error;
use translation_engine::{TranslationDirection, translate_subtitle_local_first};

use crate::preferences::{CredentialSourceKind, TranslationProviderKind};

/// The most cues one run will translate.
pub const MAX_CUES: usize = 200;

/// The longest single cue this module will send.
pub const MAX_CUE_CHARS: usize = 20_000;

/// The settings the AI panel passes to a translation run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationConfig {
    /// Which backend runs the translation.
    pub provider: TranslationProviderKind,
    /// OpenAI-compatible base URL, such as `http://127.0.0.1:8080/v1`.
    pub endpoint: String,
    /// Chat model name; empty means the adapter default.
    pub model: String,
    /// `llama-completion` executable or command name for local runs; empty
    /// resolves `SUBTITLE_RUST_LLAMA_COMPLETION` and `PATH`.
    pub llama_binary: String,
    /// Local GGUF model path; empty resolves `SUBTITLE_RUST_LLAMA_MODEL`.
    pub llama_model: String,
    /// Environment variable holding the bearer token; empty means no token.
    pub credential_env: String,
    /// Source language, or `auto` to let the provider detect it.
    pub source: String,
    /// Target language.
    pub target: String,
    /// Whether a remote endpoint may be used.
    pub allow_cloud: bool,
    /// Whether the user acknowledged the provider's data-handling disclosure
    /// for this endpoint and the current policy version.
    ///
    /// Cloud consent and disclosure are separate decisions: the consent says
    /// the category may use a remote provider at all, and the acknowledgement
    /// says the user read what the provider does with cue text. Neither
    /// implies the other, and a local endpoint needs neither.
    pub disclosure_acknowledged: bool,
    /// Whether the offline gate must refuse outbound requests.
    ///
    /// The settings' switch, not a copy of it: it is stronger than the consent
    /// checkbox, and with it on no cue leaves the machine whatever the
    /// consent says.
    pub offline_mode: bool,
    /// Where the bearer token comes from.
    pub credential_source: CredentialSourceKind,
}

impl Default for TranslationConfig {
    fn default() -> Self {
        Self {
            provider: TranslationProviderKind::Cloud,
            endpoint: String::new(),
            model: "gpt-4o-mini".to_string(),
            llama_binary: String::new(),
            llama_model: String::new(),
            credential_env: "SUBTITLE_RUST_AI_API_KEY".to_string(),
            source: "auto".to_string(),
            target: "ar".to_string(),
            allow_cloud: false,
            disclosure_acknowledged: false,
            offline_mode: true,
            credential_source: CredentialSourceKind::Environment,
        }
    }
}

/// What the credential lifecycle answers when it is asked to store or remove.
///
/// The status names the account and the outcome and carries nothing else: the
/// token is not a parameter of the message and there is no way to put it in
/// the status bar, a log line or a preferences file by way of these functions.
pub const CREDENTIAL_STORED: &str =
    "The token is stored in the OS credential store under this account.";
pub const CREDENTIAL_REMOVED: &str = "The stored token was removed from the OS credential store.";
pub const CREDENTIAL_MISSING_REFERENCE: &str =
    "Name the credential reference before storing a token in the OS store.";
pub const CREDENTIAL_MISSING_TOKEN: &str = "Type the token before storing it.";
pub const CREDENTIAL_STORE_UNAVAILABLE: &str =
    "The OS credential store is unavailable on this machine, so the token was not stored.";

/// Store a token in the OS credential store under `reference`.
///
/// The reference is the account name a run reads back, so the panel field that
/// names the environment variable also names the store account. The write is
/// the add and the update path: storing again replaces the entry.
///
/// This is a blocking OS call; the caller runs it on a blocking pool rather
/// than on the async executor.
pub fn store_token(reference: &str, token: &str) -> String {
    store_token_with(&KeyringCredentials::new(KEYRING_SERVICE), reference, token)
}

/// Remove the token stored under `reference`.
pub fn remove_token(reference: &str) -> String {
    remove_token_with(&KeyringCredentials::new(KEYRING_SERVICE), reference)
}

/// The store path over an explicit source, so the message can be tested
/// without a keyring and without a machine that has one.
pub fn store_token_with(credentials: &KeyringCredentials, reference: &str, token: &str) -> String {
    let reference = reference.trim();
    let token = token.trim();
    if reference.is_empty() {
        return CREDENTIAL_MISSING_REFERENCE.to_string();
    }
    if token.is_empty() {
        return CREDENTIAL_MISSING_TOKEN.to_string();
    }
    match credentials.store(reference, token) {
        Ok(()) => CREDENTIAL_STORED.to_string(),
        Err(_) => CREDENTIAL_STORE_UNAVAILABLE.to_string(),
    }
}

/// The removal path over an explicit source.
pub fn remove_token_with(credentials: &KeyringCredentials, reference: &str) -> String {
    let reference = reference.trim();
    if reference.is_empty() {
        return CREDENTIAL_MISSING_REFERENCE.to_string();
    }
    match credentials.delete(reference) {
        Ok(()) => CREDENTIAL_REMOVED.to_string(),
        Err(_) => CREDENTIAL_STORE_UNAVAILABLE.to_string(),
    }
}

/// The result of a successful run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationReport {
    /// The translated cues, in document order, with the index they replace.
    pub translations: Vec<(usize, String)>,
    /// The model the provider reported.
    pub model: String,
    /// How many provider calls were made.
    pub calls: usize,
}

impl TranslationReport {
    /// How many cues will change.
    #[cfg(test)]
    pub fn cue_count(&self) -> usize {
        self.translations.len()
    }
}

/// Why a translation run could not start or finish.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    #[error("enter an OpenAI-compatible endpoint such as http://127.0.0.1:8080/v1")]
    MissingEndpoint,
    #[error("the endpoint must start with http:// or https:// and contain no spaces")]
    InvalidEndpoint,
    #[error("enter a target language such as ar or en")]
    MissingTarget,
    #[error("the document has no non-empty cue to translate")]
    NoCues,
    #[error("this run would translate {count} cues; select a cue or use at most {MAX_CUES}")]
    TooManyCues { count: usize },
    #[error("cue {cue} is longer than {MAX_CUE_CHARS} characters")]
    CueTooLong { cue: usize },
    #[error("cue {cue} is {bytes} bytes; the local translation limit is 4096 bytes")]
    LocalCueTooLong { cue: usize, bytes: usize },
    #[error("the local translator is unavailable: {message}")]
    LocalUnavailable { message: String },
    #[error("local translation failed: {message}")]
    Local { message: String },
    #[error("a remote endpoint needs the consent checkbox in the AI panel")]
    ConsentRequired,
    #[error(
        "acknowledge the provider's data-handling disclosure in the AI panel before cue text leaves this machine"
    )]
    DisclosureRequired,
    #[error("the provider cannot be used: {message}")]
    ProviderRefused { message: String },
    #[error("the translation run was cancelled")]
    Cancelled,
    #[error("cue {cue}: {message}")]
    Provider { cue: usize, message: String },
}

/// Translate every non-empty cue through the configured provider.
///
/// Tests call this to exercise the environment credential source; the desktop
/// calls [`translate_cues_with_cancel`] so the panel's Cancel stops the loop.
#[cfg(test)]
pub async fn translate_cues(
    subtitle: &Subtitle,
    config: &TranslationConfig,
) -> Result<TranslationReport, TranslationError> {
    translate_cues_with_cancel(subtitle, config, Arc::new(EnvCredentials), None).await
}

/// Translate with an explicit credential source.
#[cfg(test)]
pub async fn translate_cues_with(
    subtitle: &Subtitle,
    config: &TranslationConfig,
    credentials: Arc<dyn CredentialSource>,
) -> Result<TranslationReport, TranslationError> {
    translate_cues_with_cancel(subtitle, config, credentials, None).await
}

/// Translate with an explicit credential source and an optional stop flag.
///
/// The flag is checked before each provider call, so cancelling stops the loop
/// after the call already in flight instead of leaving it to spend the rest of
/// the run's quota. The caller still ignores any report returned by a cancelled
/// run.
pub async fn translate_cues_with_cancel(
    subtitle: &Subtitle,
    config: &TranslationConfig,
    credentials: Arc<dyn CredentialSource>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<TranslationReport, TranslationError> {
    validate(subtitle, config)?;
    let cancelled = || {
        cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    };

    let mut spec = ProviderSpec::new("desktop-openai", config.endpoint.trim());
    if !config.credential_env.trim().is_empty() {
        spec = spec.with_credential_ref(config.credential_env.trim());
    }
    let credentials: Arc<dyn CredentialSource> = match config.credential_source {
        CredentialSourceKind::Environment => credentials,
        // The OS store answer falls back to the environment source when the
        // machine has no store, so a headless desktop keeps working; the
        // panel's status names which source answered.
        // No fallback to the environment source: a source named "OS
        // credential store" that silently reads an environment variable would
        // report a credential the user never stored. A machine with no keyring
        // answers CredentialUnavailable when the call is made, which is the
        // honest answer and the one the panel's status names.
        CredentialSourceKind::Keyring => Arc::new(KeyringCredentials::new(KEYRING_SERVICE)),
    };
    let mut entry =
        registry_entry(spec, credentials).map_err(|error| TranslationError::ProviderRefused {
            message: error.to_string(),
        })?;
    // The entry is registered *unacknowledged*, and it is marked acknowledged
    // only when the user's recorded decision says so: the flag comes from an
    // acknowledgement stored with its policy version and provider identity,
    // not from the fact that a run is happening. Without it the invoker's
    // gate refuses every remote call before a credential is retrieved or a
    // cue is sent, so registration is not approval and cannot become one.
    if config.disclosure_acknowledged {
        entry = entry.acknowledged();
    }

    let mut policy = GatePolicy {
        mode: if config.allow_cloud {
            ExecutionMode::Hybrid
        } else {
            ExecutionMode::LocalOnly
        },
        offline: config.offline_mode,
        ..GatePolicy::default()
    };
    if config.allow_cloud {
        policy.allow_cloud(TaskCategory::Translation);
    }
    let invoker = Invoker::new(policy);
    let intent = RequestIntent {
        category: TaskCategory::Translation,
        data_classes: vec![DataClass::SubtitleText],
        explicitly_requested: true,
    };
    let source = match config.source.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => None,
        other => Some(other.to_string()),
    };
    let target = config.target.trim().to_ascii_lowercase();
    let model = config.model.trim();
    let model = if model.is_empty() {
        None
    } else {
        Some(ModelId::from(model))
    };

    let mut translations = Vec::new();
    let mut calls = 0;
    let mut reported_model = String::new();
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let text = paragraph.text.trim();
        if text.is_empty() {
            continue;
        }
        if cancelled() {
            return Err(TranslationError::Cancelled);
        }
        let result = invoker
            .translate(
                &entry,
                &intent,
                TranslationRequest {
                    text: paragraph.text.clone(),
                    source: source.clone(),
                    target: target.clone(),
                    model: model.clone(),
                },
            )
            .await
            .map_err(|error| provider_error(index + 1, config, error))?;
        if cancelled() {
            return Err(TranslationError::Cancelled);
        }
        calls += 1;
        if reported_model.is_empty() {
            reported_model = result.model;
        }
        translations.push((index, result.text));
    }

    Ok(TranslationReport {
        translations,
        model: reported_model,
        calls,
    })
}

/// Turn a provider refusal into a message the user can act on.
fn provider_error(
    cue: usize,
    config: &TranslationConfig,
    error: ProviderError,
) -> TranslationError {
    match error {
        ProviderError::PrivacyDenied(denial) => match denial {
            ai_orchestrator::privacy::PrivacyDenial::PolicyNotAcknowledged { .. } => {
                TranslationError::DisclosureRequired
            }
            _ if config.allow_cloud => TranslationError::Provider {
                cue,
                message: format!("the privacy gate refused the request: {denial}"),
            },
            _ => TranslationError::ConsentRequired,
        },
        other => TranslationError::Provider {
            cue,
            message: other.to_string(),
        },
    }
}

/// Check every setting and the document before a provider is built.
///
/// The desktop calls this before it starts a background task, so a bad
/// endpoint or an oversized run is reported immediately rather than after a
/// task has been queued.
pub fn validate(subtitle: &Subtitle, config: &TranslationConfig) -> Result<(), TranslationError> {
    if config.provider == TranslationProviderKind::Cloud {
        let endpoint = config.endpoint.trim();
        if endpoint.is_empty() {
            return Err(TranslationError::MissingEndpoint);
        }
        if (!endpoint.starts_with("http://") && !endpoint.starts_with("https://"))
            || endpoint.chars().any(char::is_whitespace)
        {
            return Err(TranslationError::InvalidEndpoint);
        }
    }
    if config.target.trim().is_empty() {
        return Err(TranslationError::MissingTarget);
    }
    // A remote destination needs the disclosure acknowledged before the run
    // starts. This is a fail-fast for the message the user sees, not the
    // decision itself: the invoker's gate refuses the same run on its own,
    // before a credential is retrieved or a cue is sent. A local endpoint
    // stays on this machine and needs no cloud disclosure, and the local
    // provider never leaves this machine at all.
    if config.provider == TranslationProviderKind::Cloud
        && config.allow_cloud
        && !config.disclosure_acknowledged
        && ai_orchestrator::privacy::classify_destination(Some(config.endpoint.trim()), None)
            .is_remote()
    {
        return Err(TranslationError::DisclosureRequired);
    }
    let mut count = 0;
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        if paragraph.text.trim().is_empty() {
            continue;
        }
        match config.provider {
            TranslationProviderKind::Cloud => {
                if paragraph.text.chars().count() > MAX_CUE_CHARS {
                    return Err(TranslationError::CueTooLong { cue: index + 1 });
                }
            }
            TranslationProviderKind::Local => {
                if paragraph.text.len() > MAX_INPUT_BYTES {
                    return Err(TranslationError::LocalCueTooLong {
                        cue: index + 1,
                        bytes: paragraph.text.len(),
                    });
                }
            }
        }
        count += 1;
    }
    if count == 0 {
        return Err(TranslationError::NoCues);
    }
    if count > MAX_CUES {
        return Err(TranslationError::TooManyCues { count });
    }
    Ok(())
}

/// The message the local provider returns when its cancellation flag fires.
const LOCAL_CANCELLED: &str = "the local translation run was cancelled";

/// Translate every non-empty cue with a local `llama-completion` process.
///
/// A local run needs no endpoint, consent or disclosure acknowledgement:
/// every cue is translated by a child process on this machine. This blocks
/// while the child processes run, so the desktop calls it on the blocking
/// pool. Cancellation stops the child in flight and before the next cue; a
/// cancelled or failed run applies nothing.
pub fn translate_cues_local(
    subtitle: &Subtitle,
    config: &TranslationConfig,
    cancel: Option<Cancel>,
) -> Result<TranslationReport, TranslationError> {
    validate(subtitle, config)?;
    let binary = config.llama_binary.trim();
    let provider = if binary.is_empty() {
        LlamaCompletion::discover().map_err(local_unavailable)?
    } else {
        LlamaCompletion::new(binary)
    };
    let model = config.llama_model.trim();
    let provider = if model.is_empty() {
        provider
    } else {
        provider.with_model(model).map_err(local_unavailable)?
    };
    let model_label = provider
        .model()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| provider.id().to_string());
    let local = CancellableLocal {
        provider,
        cancel: cancel.unwrap_or_default(),
    };
    translate_with_local_provider(subtitle, config, &local, model_label)
}

/// Map a local provider construction error to a desktop translation error.
fn local_unavailable(error: local_error::Error) -> TranslationError {
    match error {
        local_error::Error::NotAvailable(message) => TranslationError::LocalUnavailable { message },
        local_error::Error::Operation(message) => TranslationError::Local { message },
    }
}

/// Run the local-first engine over an explicit local provider.
///
/// The engine keeps each cue's number and timing, skips blank cues and
/// returns the whole translated subtitle only after every cue succeeded.
fn translate_with_local_provider(
    subtitle: &Subtitle,
    config: &TranslationConfig,
    local: &dyn LocalTranslation,
    model: String,
) -> Result<TranslationReport, TranslationError> {
    let direction = TranslationDirection::new(
        config.source.trim().to_string(),
        config.target.trim().to_string(),
    );
    let translated = translate_subtitle_local_first(subtitle, &direction, Some(local), &NoCloud)
        .map_err(local_translation_error)?;
    let mut translations = Vec::new();
    for (index, (source, result)) in subtitle
        .paragraphs
        .iter()
        .zip(&translated.paragraphs)
        .enumerate()
    {
        if source.text.trim().is_empty() {
            continue;
        }
        translations.push((index, result.text.clone()));
    }
    let calls = translations.len();
    Ok(TranslationReport {
        translations,
        model,
        calls,
    })
}

/// Turn an engine error into a desktop translation error.
fn local_translation_error(error: translation_error::Error) -> TranslationError {
    match error {
        translation_error::Error::Local(message) if message == LOCAL_CANCELLED => {
            TranslationError::Cancelled
        }
        translation_error::Error::Local(message)
        | translation_error::Error::LocalUnsupported(message) => {
            TranslationError::Local { message }
        }
        translation_error::Error::Cloud(message) => {
            let message = message
                .strip_prefix("Operation failed: ")
                .unwrap_or(&message)
                .to_string();
            TranslationError::LocalUnavailable { message }
        }
        translation_error::Error::NoProvider => TranslationError::NoCues,
    }
}

/// Wraps the process-backed provider so the run's cancel token stops it.
struct CancellableLocal {
    provider: LlamaCompletion,
    cancel: Cancel,
}

impl LocalTranslation for CancellableLocal {
    fn translate_text(
        &self,
        text: &str,
        target_language: &str,
    ) -> Result<String, local_error::Error> {
        if self.cancel.is_cancelled() {
            return Err(local_error::Error::Operation(LOCAL_CANCELLED.to_string()));
        }
        self.provider
            .translate_text_cancellable(text, target_language, Some(&self.cancel))
    }

    fn id(&self) -> &str {
        self.provider.id()
    }
}

/// The desktop's local provider mode configures no cloud fallback: a local
/// runtime or model that is unavailable is reported, never sent elsewhere.
struct NoCloud;

impl CloudAi for NoCloud {
    fn translate(
        &self,
        _subtitle: &Subtitle,
        _target_language: &str,
    ) -> Result<Subtitle, cloud_error::Error> {
        Err(cloud_error::Error::Operation(
            "no local translation model was available; set the llama-completion path and GGUF model file, or SUBTITLE_RUST_LLAMA_COMPLETION and SUBTITLE_RUST_LLAMA_MODEL"
                .to_string(),
        ))
    }

    fn summarize(&self, _subtitle: &Subtitle) -> Result<String, cloud_error::Error> {
        Err(cloud_error::Error::Operation(
            "summarization is not configured in the desktop app".to_string(),
        ))
    }

    fn id(&self) -> &str {
        "none"
    }
}

/// Read the bearer token from the environment variable the reference names.
///
/// The reference is a variable name, never a token. A missing or empty
/// variable is an authentication failure, not an anonymous call.
pub struct EnvCredentials;

impl CredentialSource for EnvCredentials {
    fn bearer_token(&self, reference: &str) -> Result<String, ProviderError> {
        let name = reference.trim();
        if name.is_empty() {
            return Err(ProviderError::CredentialMissing);
        }
        let value = std::env::var(name).map_err(|_| ProviderError::CredentialMissing)?;
        if value.trim().is_empty() {
            return Err(ProviderError::CredentialMissing);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ai_orchestrator::providers::ProviderError;
    use core::{Paragraph, TimeCode};
    use test_support::fake_server::FakeServer;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    fn subtitle(texts: &[&str]) -> Subtitle {
        Subtitle::new(
            texts
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    Paragraph::new(
                        index as i32 + 1,
                        *text,
                        TimeCode::new(index as f64 * 1000.0),
                        TimeCode::new(index as f64 * 1000.0 + 900.0),
                    )
                })
                .collect(),
        )
    }

    fn config(endpoint: &str) -> TranslationConfig {
        TranslationConfig {
            endpoint: endpoint.to_string(),
            source: "en".to_string(),
            target: "ar".to_string(),
            // The tests exercise the loopback path, which the offline gate
            // allows: a loopback server answers on this machine. The remote
            // tests set allow_cloud themselves.
            allow_cloud: true,
            disclosure_acknowledged: true,
            offline_mode: false,
            credential_source: CredentialSourceKind::Environment,
            ..TranslationConfig::default()
        }
    }

    /// A fixed token source that also proves the adapter asked for one.
    struct FixedToken;

    impl CredentialSource for FixedToken {
        fn bearer_token(&self, _reference: &str) -> Result<String, ProviderError> {
            Ok("test-token".to_string())
        }
    }

    fn chat_response(content: &str) -> String {
        serde_json::json!({
            "choices": [{
                "message": {"role": "assistant", "content": content},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2}
        })
        .to_string()
    }

    #[test]
    fn a_loopback_translation_reaches_the_provider_in_order() {
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let endpoint = format!("{}/v1", server.base_url());
        let report = block_on(translate_cues_with(
            &subtitle(&["hello", "goodbye"]),
            &config(&endpoint),
            Arc::new(FixedToken),
        ))
        .expect("the loopback provider answers");

        assert_eq!(report.cue_count(), 2);
        assert_eq!(report.calls, 2);
        assert_eq!(report.translations[0], (0, "مرحبا".to_string()));
        assert_eq!(report.translations[1], (1, "مرحبا".to_string()));
        assert_eq!(report.model, "gpt-4o-mini");
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].path, "/v1/chat/completions");
        assert_eq!(
            requests[0].authorization.as_deref(),
            Some("Bearer test-token")
        );
        assert!(requests[0].body.contains("\"model\":\"gpt-4o-mini\""));
    }

    #[test]
    fn empty_cues_are_skipped_and_an_empty_document_is_refused() {
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let endpoint = format!("{}/v1", server.base_url());
        let report = block_on(translate_cues_with(
            &subtitle(&["hello", "  ", ""]),
            &config(&endpoint),
            Arc::new(FixedToken),
        ))
        .expect("one cue remains");
        assert_eq!(report.cue_count(), 1);
        assert_eq!(server.requests().len(), 1);

        let error = block_on(translate_cues_with(
            &subtitle(&["", " "]),
            &config(&endpoint),
            Arc::new(FixedToken),
        ))
        .expect_err("nothing to translate");
        assert!(matches!(error, TranslationError::NoCues));
    }

    #[test]
    fn a_remote_endpoint_without_consent_is_refused_before_a_socket_opens() {
        // Consent off: the shared test config allows the loopback, and this
        // test is the one path that must stay local-only.
        let mut settings = config("https://example.invalid/v1");
        settings.allow_cloud = false;
        let error = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &settings,
            Arc::new(FixedToken),
        ))
        .expect_err("local-only mode forbids a remote endpoint");
        assert!(matches!(error, TranslationError::ConsentRequired));
    }

    #[test]
    fn offline_mode_refuses_a_remote_endpoint_even_with_consent() {
        // Consent on, disclosure acknowledged, offline on: the switch is the
        // stronger rule, so no cue leaves the machine whatever the consent
        // checkbox says.
        let mut settings = config("https://example.invalid/v1");
        settings.allow_cloud = true;
        settings.disclosure_acknowledged = true;
        settings.offline_mode = true;
        let error = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &settings,
            Arc::new(FixedToken),
        ))
        .expect_err("offline mode forbids a remote endpoint");
        // The refusal lands wherever the policy is enforced first; what
        // matters is that it lands before a socket opens.
        let message = error.to_string();
        assert!(
            message.contains("offline") || message.contains("consent"),
            "{message}"
        );
    }

    #[test]
    fn a_remote_endpoint_without_the_disclosure_is_refused_before_anything_is_sent() {
        // Consent on but the disclosure unacknowledged: the run is refused
        // before a provider is built, so no credential is resolved and no
        // socket can open.
        let mut settings = config("https://example.invalid/v1");
        settings.allow_cloud = true;
        settings.disclosure_acknowledged = false;
        let error = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &settings,
            Arc::new(FixedToken),
        ))
        .expect_err("the disclosure was never acknowledged");
        assert!(
            matches!(error, TranslationError::DisclosureRequired),
            "{error:?}"
        );
    }

    #[test]
    fn a_local_endpoint_needs_no_disclosure_at_all() {
        // Local execution is not a cloud decision: a loopback provider runs
        // with consent off and the disclosure unacknowledged.
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let mut settings = config(&format!("{}/v1", server.base_url()));
        settings.allow_cloud = false;
        settings.disclosure_acknowledged = false;
        settings.offline_mode = true;
        let report = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &settings,
            Arc::new(FixedToken),
        ))
        .expect("a loopback provider is local work, not a cloud decision");
        assert_eq!(report.cue_count(), 1);
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn an_acknowledged_disclosure_is_what_lets_the_remote_call_through() {
        // The same remote configuration is refused without the
        // acknowledgement and allowed with it, and the difference is checked
        // without opening a socket: a regression test must not depend on an
        // external name resolving, or on it not resolving.
        let mut without = config("https://example.invalid/v1");
        without.disclosure_acknowledged = false;
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&["hello"]),
                &without,
                Arc::new(FixedToken)
            ))
            .expect_err("unacknowledged"),
            TranslationError::DisclosureRequired
        ));

        let mut with = without.clone();
        with.disclosure_acknowledged = true;
        validate(&subtitle(&["hello"]), &with)
            .expect("the acknowledged run passes the pre-flight, so the gate is the next decision");
        assert!(
            matches!(
                validate(&subtitle(&["hello"]), &without),
                Err(TranslationError::DisclosureRequired)
            ),
            "the unacknowledged run never reaches a provider"
        );

        // And the acknowledged run really does reach a provider when the
        // endpoint answers: the loopback server proves the call path end to
        // end with the acknowledgement in place.
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let mut loopback = with.clone();
        loopback.endpoint = format!("{}/v1", server.base_url());
        loopback.disclosure_acknowledged = true;
        let report = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &loopback,
            Arc::new(FixedToken),
        ))
        .expect("an acknowledged run reaches the endpoint that answers");
        assert_eq!(report.calls, 1);
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn a_plaintext_remote_endpoint_is_refused_before_a_socket_opens() {
        // http:// to a non-loopback host would carry cue text and the token in
        // the clear; the entry is not built at all.
        let error = block_on(translate_cues_with(
            &subtitle(&["hello"]),
            &config("http://api.example.invalid/v1"),
            Arc::new(FixedToken),
        ))
        .expect_err("a plaintext remote endpoint is refused");
        assert!(
            matches!(error, TranslationError::ProviderRefused { .. }),
            "{error:?}"
        );
    }

    /// A source over an in-memory store, so the credential lifecycle is
    /// proven without a keyring and without a machine that has one.
    fn fake_store() -> Arc<cloud_providers::keyring_source::MemoryStore> {
        Arc::new(cloud_providers::keyring_source::MemoryStore::new())
    }

    #[test]
    fn a_token_can_be_stored_and_removed_through_the_product_path() {
        let store = fake_store();
        let credentials = KeyringCredentials::with_store("subtitle-edit", store.clone());

        assert_eq!(
            store_token_with(&credentials, "provider/compat/default", "sk-token"),
            CREDENTIAL_STORED
        );
        assert!(
            credentials
                .has_credential("provider/compat/default")
                .expect("an answer")
        );
        // A run reads the same account the write named.
        assert_eq!(
            credentials.bearer_token("provider/compat/default"),
            Ok("sk-token".to_string())
        );

        // Updating replaces rather than adding a second entry.
        assert_eq!(
            store_token_with(&credentials, "provider/compat/default", "sk-rotated"),
            CREDENTIAL_STORED
        );
        assert_eq!(
            credentials.bearer_token("provider/compat/default"),
            Ok("sk-rotated".to_string())
        );

        assert_eq!(
            remove_token_with(&credentials, "provider/compat/default"),
            CREDENTIAL_REMOVED
        );
        assert!(
            !credentials
                .has_credential("provider/compat/default")
                .expect("an answer")
        );
    }

    #[test]
    fn a_locked_store_is_reported_without_the_token_in_the_message() {
        let store = fake_store();
        store.set_locked(true);
        let credentials = KeyringCredentials::with_store("subtitle-edit", store);

        let token = "sk-DO-NOT-SHOW-1234";
        let status = store_token_with(&credentials, "provider/compat/default", token);
        assert_eq!(status, CREDENTIAL_STORE_UNAVAILABLE);
        assert!(!status.contains(token), "{status}");
        let removal = remove_token_with(&credentials, "provider/compat/default");
        assert!(!removal.contains(token), "{removal}");
    }

    #[test]
    fn an_incomplete_credential_is_refused_before_the_store_is_asked() {
        let store = fake_store();
        let credentials = KeyringCredentials::with_store("subtitle-edit", store.clone());

        assert_eq!(
            store_token_with(&credentials, "", "sk-token"),
            CREDENTIAL_MISSING_REFERENCE
        );
        assert_eq!(
            store_token_with(&credentials, "provider/compat/default", "   "),
            CREDENTIAL_MISSING_TOKEN
        );
        assert_eq!(
            remove_token_with(&credentials, "  "),
            CREDENTIAL_MISSING_REFERENCE
        );
        // The store was never asked, because the request was incomplete.
        assert!(store.accounts().is_empty(), "{:?}", store.accounts());
    }

    #[test]
    fn no_status_message_can_carry_a_token() {
        // Every message the lifecycle can answer with is one of the constants,
        // and none of them interpolates the secret: the only value that
        // reaches a message is the reference the user typed.
        let store = fake_store();
        let credentials = KeyringCredentials::with_store("subtitle-edit", store.clone());
        let token = "sk-DO-NOT-SHOW-1234";
        for status in [
            store_token_with(&credentials, "provider/compat/default", token),
            store_token_with(&credentials, "provider/compat/default", ""),
            store_token_with(&credentials, "", token),
            remove_token_with(&credentials, "provider/compat/default"),
            CREDENTIAL_STORED.to_string(),
        ] {
            assert!(!status.contains(token), "{status}");
        }
    }

    #[test]
    fn the_keyring_source_is_selectable_on_a_machine_without_a_store() {
        // A headless machine has no secret service; the source still builds,
        // and a missing store answers as CredentialUnavailable rather than a
        // silent plaintext fallback.
        let credentials = KeyringCredentials::new("subtitle-edit-test");
        let error = credentials
            .bearer_token("provider/compat/default")
            .expect_err("no store answers on this machine");
        // A store that answers "no entry" and a machine with no store are both
        // refusals; neither falls back to a plaintext token.
        assert!(
            matches!(
                error,
                ProviderError::CredentialMissing | ProviderError::CredentialUnavailable
            ),
            "{error:?}"
        );
    }

    #[test]
    fn bad_settings_and_an_oversized_run_are_refused() {
        let endpoint = "http://127.0.0.1:9/v1";
        let mut missing = config("");
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&["hello"]),
                &missing,
                Arc::new(FixedToken)
            ))
            .expect_err("no endpoint"),
            TranslationError::MissingEndpoint
        ));
        missing.endpoint = endpoint.to_string();
        missing.target.clear();
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&["hello"]),
                &missing,
                Arc::new(FixedToken)
            ))
            .expect_err("no target"),
            TranslationError::MissingTarget
        ));
        let mut invalid = config("ftp://127.0.0.1/v1");
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&["hello"]),
                &invalid,
                Arc::new(FixedToken)
            ))
            .expect_err("not http"),
            TranslationError::InvalidEndpoint
        ));
        invalid.endpoint = "http://127.0.0.1:9/v1 with space".to_string();
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&["hello"]),
                &invalid,
                Arc::new(FixedToken)
            ))
            .expect_err("a space is not a URL"),
            TranslationError::InvalidEndpoint
        ));

        let many: Vec<String> = (0..MAX_CUES + 1).map(|_| "cue".to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(matches!(
            block_on(translate_cues_with(
                &subtitle(&many),
                &config(endpoint),
                Arc::new(FixedToken)
            ))
            .expect_err("the run is capped"),
            TranslationError::TooManyCues { count } if count == MAX_CUES + 1
        ));
    }

    #[test]
    fn a_cancelled_run_stops_before_a_provider_call() {
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let endpoint = format!("{}/v1", server.base_url());
        let cancel = Arc::new(AtomicBool::new(true));
        let error = block_on(translate_cues_with_cancel(
            &subtitle(&["hello", "goodbye"]),
            &config(&endpoint),
            Arc::new(FixedToken),
            Some(cancel),
        ))
        .expect_err("the flag is already set");
        assert!(matches!(error, TranslationError::Cancelled));
        assert!(
            server.requests().is_empty(),
            "a cancelled run must not spend a provider call"
        );
    }

    #[test]
    fn a_missing_credential_is_reported_after_the_gate_allows_the_loopback_call() {
        let reply = chat_response("مرحبا");
        let server = FakeServer::start(move |_request| reply.clone());
        let endpoint = format!("{}/v1", server.base_url());
        let mut with_key = config(&endpoint);
        with_key.credential_env = "SUBTITLE_RUST_TEST_KEY_THAT_DOES_NOT_EXIST".to_string();
        let error = block_on(translate_cues(&subtitle(&["hello"]), &with_key))
            .expect_err("the environment has no such key");
        assert!(
            matches!(&error, TranslationError::Provider { message, .. } if message.contains("credential")),
            "{error}"
        );
        assert!(
            server.requests().is_empty(),
            "no request can carry a token that was never resolved"
        );
    }

    #[test]
    fn a_local_run_needs_no_endpoint_or_consent() {
        let mut local = TranslationConfig {
            provider: TranslationProviderKind::Local,
            source: "en".to_string(),
            target: "ar".to_string(),
            ..TranslationConfig::default()
        };
        // The cloud defaults (empty endpoint, no consent, no disclosure,
        // offline mode on) do not block the local provider.
        validate(&subtitle(&["hello"]), &local).expect("a local run needs no endpoint");
        local.target.clear();
        assert!(matches!(
            validate(&subtitle(&["hello"]), &local),
            Err(TranslationError::MissingTarget)
        ));
        local.target = "ar".to_string();
        let long = "a".repeat(MAX_INPUT_BYTES + 1);
        assert!(matches!(
            validate(&subtitle(&[long.as_str()]), &local),
            Err(TranslationError::LocalCueTooLong { cue: 1, bytes }) if bytes == MAX_INPUT_BYTES + 1
        ));
    }

    #[cfg(unix)]
    fn fake_llama(dir: &std::path::Path, body: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        use std::os::unix::fs::PermissionsExt as _;
        let binary = dir.join("llama-completion");
        let contents = format!("#!/bin/sh\n{body}\n");
        std::fs::write(&binary, contents).expect("write script");
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755))
            .expect("chmod script");
        let model = dir.join("qwen2.5.gguf");
        std::fs::write(&model, b"GGUF").expect("write model");
        (binary, model)
    }

    #[cfg(unix)]
    #[test]
    fn a_local_run_translates_each_non_empty_cue_in_order() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let (binary, model) = fake_llama(directory.path(), "printf 'مرحبا [end of text]\\n\\n\\n'");
        let config = TranslationConfig {
            provider: TranslationProviderKind::Local,
            llama_binary: binary.display().to_string(),
            llama_model: model.display().to_string(),
            source: "en".to_string(),
            target: "ar".to_string(),
            ..TranslationConfig::default()
        };

        let report = translate_cues_local(&subtitle(&["Hello", "   ", "Goodbye"]), &config, None)
            .expect("the fake local completion answers");

        assert_eq!(report.calls, 2);
        assert_eq!(report.model, "qwen2.5.gguf");
        assert_eq!(
            report.translations,
            vec![(0, "مرحبا".to_string()), (2, "مرحبا".to_string()),]
        );
    }

    #[test]
    fn a_cancelled_local_run_applies_nothing() {
        let cancel = Cancel::new();
        cancel.cancel();
        let config = TranslationConfig {
            provider: TranslationProviderKind::Local,
            llama_binary: "/nonexistent/llama-completion".to_string(),
            source: "en".to_string(),
            target: "ar".to_string(),
            ..TranslationConfig::default()
        };
        let error = translate_cues_local(&subtitle(&["Hello"]), &config, Some(cancel))
            .expect_err("the flag is already set");
        assert!(matches!(error, TranslationError::Cancelled), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_local_model_is_reported_without_cloud_fallback() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let (binary, _) = fake_llama(directory.path(), "exit 0");
        let mut config = TranslationConfig {
            provider: TranslationProviderKind::Local,
            llama_binary: binary.display().to_string(),
            source: "en".to_string(),
            target: "ar".to_string(),
            ..TranslationConfig::default()
        };
        // An explicit model that is not a regular file is refused before a
        // child starts, and the local provider never falls back to the cloud.
        config.llama_model = directory.path().join("missing.gguf").display().to_string();
        let error = translate_cues_local(&subtitle(&["Hello"]), &config, None)
            .expect_err("the model file does not exist");
        assert!(
            matches!(error, TranslationError::LocalUnavailable { .. }),
            "{error}"
        );
    }
}
