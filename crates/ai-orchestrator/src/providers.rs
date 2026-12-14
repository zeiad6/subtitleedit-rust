//! The provider trait layer - the eight contracts of
//! `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 5.
//!
//! Layering rule (design doc section 3): this module defines the contracts.
//! Provider crates (`local-providers`, `cloud-providers`) implement them. The
//! orchestrator owns routing and policy, and an adapter never reads global
//! settings or retrieves a credential itself - it never sees one. The gate in
//! [`crate::privacy`] runs before any of these methods is called, and a
//! request carries references to files, never their bytes: an adapter
//! materializes an input only after the gate approved the candidate.
//!
//! Ergonomics: async traits are dyn-compatible the way [`crate::AiRuntime`]
//! already is - every async method returns a boxed future and clones what it
//! needs, because the future is `'static` while `&self` is not. Streaming uses
//! a tokio channel rather than a `Stream`, so that dropping the receiver is
//! the cancellation signal and no extra dependency is needed.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use tokio::sync::mpsc::Sender;

use crate::privacy::{PrivacyDenial, ProviderLocation};

/// A stable local identifier for a provider. Never a key or a user name.
pub type ProviderId = String;

/// A provider's model identifier, as the provider spells it.
pub type ModelId = String;

/// The modality a provider accepts or produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modality {
    Text,
    Audio,
    Image,
    Embedding,
    GeneratedAudio,
}

/// What a provider says it can do, from its adapter and its configuration.
///
/// `context_limit`, `max_input_bytes` and language coverage are model-specific
/// where the provider says they are, so the negotiated result carries them per
/// model, not per provider.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub modalities: Vec<Modality>,
    pub streaming: bool,
    pub tool_calling: bool,
    pub structured_output: bool,
    pub context_limit: Option<u64>,
    pub max_input_bytes: Option<u64>,
    pub languages: Vec<String>,
}

/// The non-secret description of one provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub display_name: String,
    /// The gate's classification of where inference happens. An adapter does
    /// not get to choose it.
    pub location: ProviderLocation,
    /// The endpoint the transport will classify, or `None` for an FFI adapter.
    pub endpoint: Option<String>,
    pub capabilities: ProviderCapabilities,
}

/// What a task needs from a provider before it will run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestedCapabilities {
    pub modalities: Vec<Modality>,
    pub streaming: bool,
    pub structured_output: bool,
    pub languages: Vec<String>,
    /// How much context the task needs, in the provider's units.
    pub context_needed: Option<u64>,
}

/// What the provider can actually grant, after negotiation.
///
/// A failed negotiation returns conservative capabilities - the safest subset
/// the provider is known to support - and names what it could not grant. It
/// never triggers an inference probe with user data to find out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NegotiatedCapabilities {
    pub modalities: Vec<Modality>,
    pub streaming: bool,
    pub structured_output: bool,
    pub languages: Vec<String>,
    pub context_limit: Option<u64>,
    pub max_input_bytes: Option<u64>,
    /// What was requested and could not be granted, in words for the UI.
    pub unavailable: Vec<String>,
}

impl NegotiatedCapabilities {
    /// True when everything the task asked for was granted.
    pub fn satisfies(&self, requested: &RequestedCapabilities) -> bool {
        self.unavailable.is_empty()
            && requested
                .modalities
                .iter()
                .all(|modality| self.modalities.contains(modality))
            && (!requested.streaming || self.streaming)
            && (!requested.structured_output || self.structured_output)
            && requested
                .languages
                .iter()
                .all(|language| self.languages.contains(language))
            && match (requested.context_needed, self.context_limit) {
                (Some(needed), Some(limit)) => needed <= limit,
                _ => true,
            }
    }
}

/// Options for a health check. The default is metadata-only, which is the only
/// kind the product performs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthCheckOptions {
    /// Kept explicit so a future diagnostic probe cannot sneak in as a
    /// default. A contract probe with a fixed non-user string is a separate,
    /// consented, billable action (design doc section 11.2).
    pub metadata_only: bool,
}

/// What a health check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HealthState {
    /// Ready to serve requests.
    Ready,
    /// The runtime binary or library is not present.
    MissingRuntime,
    /// The configured model is not installed.
    ModelMissing,
    /// The user disabled the provider.
    Disabled,
    /// A remote provider did not answer.
    Unreachable,
    /// The model and the runtime cannot work together.
    Incompatible,
    /// Not checked yet.
    Unknown,
}

/// A health report. It is advisory: it never authorizes a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthReport {
    pub state: HealthState,
    /// A short, sanitized reason. Never a user file, never a request body.
    pub detail: Option<String>,
}

/// Everything that can go wrong on a provider path.
///
/// The variants mirror the error taxonomy of the design doc section 14. A
/// `Provider` error may keep a status code and a request id; it never keeps a
/// header value, a request body, or a response body that could echo user
/// content.
#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProviderError {
    #[error("denied by the privacy gate: {0}")]
    PrivacyDenied(PrivacyDenial),

    #[error("the referenced credential is not in the store")]
    CredentialMissing,

    #[error("the credential store is unavailable")]
    CredentialUnavailable,

    #[error("the provider is not ready: {0}")]
    ProviderNotReady(String),

    #[error("the provider cannot serve this request: {requested}")]
    CapabilityMismatch {
        requested: String,
        provider: ProviderId,
    },

    #[error("the provider rate limited the request")]
    RateLimited,

    #[error("the provider reported an error: {message}")]
    Provider {
        provider: ProviderId,
        status: Option<u16>,
        message: String,
    },

    #[error("the provider's response could not be understood")]
    InvalidResponse { provider: ProviderId },

    #[error("the operation timed out")]
    Timeout,

    #[error("the operation was cancelled")]
    Cancelled,

    #[error("the model's license does not cover this use")]
    LicenseRestricted { model: ModelId },

    #[error("the application is offline")]
    Offline,
}

/// A boxed future, so every async trait method stays dyn-compatible.
pub type ProviderFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// How long one provider call gets before the caller gives up on it.
pub const PROVIDER_CALL_TIMEOUT: Duration = Duration::from_secs(300);

/// Await a provider future under an explicit bound.
pub async fn with_timeout_in<F>(timeout: Duration, future: F) -> Result<F::Output, ProviderError>
where
    F: Future + Send,
    F::Output: Send,
{
    tokio::time::timeout(timeout, future)
        .await
        .map_err(|_elapsed| ProviderError::Timeout)
}

/// Await a provider future under [`PROVIDER_CALL_TIMEOUT`].
///
/// A model that hangs must not hold the editing session; the next candidate
/// gets its turn and the caller sees [`ProviderError::Timeout`].
pub async fn with_timeout<F>(future: F) -> Result<F::Output, ProviderError>
where
    F: Future + Send,
    F::Output: Send,
{
    with_timeout_in(PROVIDER_CALL_TIMEOUT, future).await
}

/// The provider boundary every adapter crosses: identity, capabilities and
/// health, and nothing else.
pub trait AIProvider: Send + Sync + 'static {
    fn id(&self) -> ProviderId;

    fn descriptor(&self) -> &ProviderDescriptor;

    /// Agree what this provider can do for one task.
    ///
    /// Static capabilities come from the adapter and the user's configuration.
    /// Remote capabilities may refine them only through documented metadata
    /// endpoints. The method never turns a subtitle, an audio file, an image,
    /// or a previous result into a probe payload.
    fn negotiate_capabilities(
        &self,
        requested: &RequestedCapabilities,
    ) -> ProviderFuture<Result<NegotiatedCapabilities, ProviderError>>;

    /// Report what this provider can serve right now.
    ///
    /// A local check may look at the runtime, the model artifact and its pinned
    /// digest. A remote check may use a metadata or readiness endpoint. Neither
    /// opens user media, and neither writes a result into the user's document.
    fn health_check(
        &self,
        options: HealthCheckOptions,
    ) -> ProviderFuture<Result<HealthReport, ProviderError>>;
}

/// A provider that knows its models.
pub trait ModelProvider: AIProvider {
    fn list_models(&self) -> ProviderFuture<Result<Vec<ModelId>, ProviderError>>;

    fn resolve_model(&self, id: &ModelId) -> ProviderFuture<Result<ModelId, ProviderError>>;
}

/// One word of a transcript, with its own timings.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub confidence: Option<f32>,
}

/// One segment of a transcript, as the engine produced it.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub words: Vec<TranscriptWord>,
}

/// An alternative reading of the whole audio, offered for review.
///
/// Alternatives are how a correction reaches the user: the raw segments stay
/// untouched, and nothing is silently replaced by a correction.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptAlternative {
    pub text: String,
    /// How the alternative was produced, when it was not the engine's first
    /// pass ("second pass", "beam 5", ...).
    pub note: Option<String>,
}

/// A recognition result. The engine's own output is preserved in `segments`.
#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    pub model: ModelId,
    pub language: Option<String>,
    pub segments: Vec<TranscriptSegment>,
    pub alternatives: Vec<TranscriptAlternative>,
    /// The engine's confidence in its own output, when it reports one.
    pub confidence: Option<f32>,
}

/// A speech recognition request. The audio is referenced, not carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechRecognitionRequest {
    pub audio_path: PathBuf,
    pub language: Option<String>,
    pub word_timestamps: bool,
    pub diarize: bool,
    pub model: Option<ModelId>,
}

/// A provider that transcribes audio.
pub trait SpeechRecognitionProvider: ModelProvider {
    fn transcribe(
        &self,
        request: SpeechRecognitionRequest,
    ) -> ProviderFuture<Result<Transcript, ProviderError>>;
}

/// A language pair a provider can translate between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguagePair {
    pub source: String,
    pub target: String,
}

/// A translation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationRequest {
    pub text: String,
    /// `None` asks the provider to detect the source language.
    pub source: Option<String>,
    pub target: String,
    pub model: Option<ModelId>,
}

/// A translation result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationResult {
    pub text: String,
    pub model: ModelId,
    /// The language the provider detected, when it was asked to.
    pub detected_source: Option<String>,
}

/// A provider that translates text.
pub trait TranslationProvider: ModelProvider {
    fn supported_languages(&self) -> ProviderFuture<Result<Vec<LanguagePair>, ProviderError>>;

    fn translate(
        &self,
        request: TranslationRequest,
    ) -> ProviderFuture<Result<TranslationResult, ProviderError>>;
}

/// A recognized region of an image, in pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrRegion {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// An OCR request. The image is referenced, not carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrRequest {
    pub image_path: PathBuf,
    pub language: Option<String>,
    pub model: Option<ModelId>,
}

/// An OCR result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrResult {
    pub text: String,
    pub model: ModelId,
    pub regions: Vec<OcrRegion>,
}

/// A provider that reads text out of images.
pub trait OcrProvider: ModelProvider {
    fn recognize(&self, request: OcrRequest) -> ProviderFuture<Result<OcrResult, ProviderError>>;
}

/// A text generation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextGenerationRequest {
    pub prompt: String,
    pub system: Option<String>,
    pub model: Option<ModelId>,
    /// A JSON schema the output must satisfy, when the provider supports it.
    pub json_schema: Option<String>,
    pub max_tokens: Option<u32>,
}

/// A text generation result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextGenerationResult {
    pub text: String,
    pub model: ModelId,
    pub finish_reason: Option<String>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
}

/// One event of a streaming generation.
///
/// The provider pushes these into a channel; dropping the receiver is the
/// cancellation signal, because the next send then fails and the provider
/// stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationEvent {
    Started,
    Delta { text: String },
    Finished { finish_reason: Option<String> },
    Failed { message: String },
}

/// A provider that generates text, with or without streaming.
pub trait TextGenerationProvider: ModelProvider {
    fn generate(
        &self,
        request: TextGenerationRequest,
    ) -> ProviderFuture<Result<TextGenerationResult, ProviderError>>;

    /// Stream a generation into `events`. Returns when the stream ends, or
    /// with [`ProviderError::Cancelled`] when the receiver was dropped.
    ///
    /// The channel is bounded: a slow consumer applies backpressure to the
    /// provider instead of letting an unattended stream grow without limit.
    fn generate_stream(
        &self,
        request: TextGenerationRequest,
        events: Sender<GenerationEvent>,
    ) -> ProviderFuture<Result<(), ProviderError>>;
}

/// A voice a TTS provider offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceDescriptor {
    pub id: String,
    pub display_name: String,
    pub language: String,
}

/// A synthesis request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SynthesisRequest {
    pub text: String,
    pub voice: Option<String>,
    pub model: Option<ModelId>,
}

/// A synthesized audio artifact, written where the adapter put it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioArtifact {
    pub path: PathBuf,
    pub mime_type: String,
    pub duration_ms: Option<u64>,
}

/// A provider that speaks text.
pub trait TextToSpeechProvider: ModelProvider {
    fn list_voices(&self) -> ProviderFuture<Result<Vec<VoiceDescriptor>, ProviderError>>;

    fn synthesize(
        &self,
        request: SynthesisRequest,
    ) -> ProviderFuture<Result<AudioArtifact, ProviderError>>;
}

/// An embedding request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddingRequest {
    pub texts: Vec<String>,
    pub model: Option<ModelId>,
}

/// An embedding batch.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddingBatch {
    pub model: ModelId,
    pub vectors: Vec<Vec<f32>>,
    pub dimensions: usize,
}

/// A provider that embeds text.
///
/// An embedding is a remote data disclosure even when the source is text, so
/// [`crate::privacy`] blocks a remote embedding provider in local-only mode
/// exactly as it blocks remote inference.
pub trait EmbeddingProvider: ModelProvider {
    fn embed(
        &self,
        request: EmbeddingRequest,
    ) -> ProviderFuture<Result<EmbeddingBatch, ProviderError>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::{
        DataClass, Destination, ExecutionMode, GateInputs, PrivacyGate, ProviderProfile,
        RequestIntent, TaskCategory,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    /// Drive a future to completion on a real runtime: these tests need timers
    /// and channels, which the noop-waker trick the other crates use cannot
    /// provide.
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    /// One fake that implements all eight contracts, so the traits can be
    /// exercised without a runtime or a network.
    #[derive(Clone, Default)]
    struct FakeProvider {
        descriptor: Option<ProviderDescriptor>,
        /// Every path the provider was asked about, health checks included.
        touched_paths: Arc<Mutex<Vec<String>>>,
        stream_calls: Arc<AtomicUsize>,
    }

    impl FakeProvider {
        fn text_provider() -> Self {
            Self {
                descriptor: Some(ProviderDescriptor {
                    id: "fake".to_string(),
                    display_name: "Fake".to_string(),
                    location: ProviderLocation::LocalProcess,
                    endpoint: None,
                    capabilities: ProviderCapabilities {
                        modalities: vec![Modality::Text],
                        streaming: true,
                        tool_calling: false,
                        structured_output: false,
                        context_limit: Some(4096),
                        max_input_bytes: Some(1024 * 1024),
                        languages: vec!["en".to_string(), "ar".to_string()],
                    },
                }),
                touched_paths: Arc::default(),
                stream_calls: Arc::default(),
            }
        }
    }

    fn descriptor_of(provider: &FakeProvider) -> ProviderDescriptor {
        provider.descriptor.clone().expect("the fake is configured")
    }

    impl AIProvider for FakeProvider {
        fn id(&self) -> ProviderId {
            descriptor_of(self).id
        }

        fn descriptor(&self) -> &ProviderDescriptor {
            self.descriptor.as_ref().expect("the fake is configured")
        }

        fn negotiate_capabilities(
            &self,
            requested: &RequestedCapabilities,
        ) -> ProviderFuture<Result<NegotiatedCapabilities, ProviderError>> {
            let capabilities = descriptor_of(self).capabilities;
            let requested = requested.clone();
            Box::pin(async move {
                let mut unavailable = Vec::new();
                if requested.streaming && !capabilities.streaming {
                    unavailable.push("streaming".to_string());
                }
                if requested.structured_output && !capabilities.structured_output {
                    unavailable.push("structured output".to_string());
                }
                for language in &requested.languages {
                    if !capabilities.languages.contains(language) {
                        unavailable.push(format!("language {language}"));
                    }
                }
                for modality in &requested.modalities {
                    if !capabilities.modalities.contains(modality) {
                        unavailable.push(format!("modality {modality:?}"));
                    }
                }
                if let (Some(needed), Some(limit)) =
                    (requested.context_needed, capabilities.context_limit)
                    && needed > limit
                {
                    unavailable.push(format!("context {needed} over the limit {limit}"));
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
            Box::pin(async move {
                Ok(HealthReport {
                    state: HealthState::Ready,
                    detail: None,
                })
            })
        }
    }

    impl ModelProvider for FakeProvider {
        fn list_models(&self) -> ProviderFuture<Result<Vec<ModelId>, ProviderError>> {
            Box::pin(async move { Ok(vec!["fake-model".to_string()]) })
        }

        fn resolve_model(&self, id: &ModelId) -> ProviderFuture<Result<ModelId, ProviderError>> {
            let id = id.clone();
            Box::pin(async move {
                if id == "fake-model" {
                    Ok(id)
                } else {
                    Err(ProviderError::CapabilityMismatch {
                        requested: id,
                        provider: "fake".to_string(),
                    })
                }
            })
        }
    }

    impl SpeechRecognitionProvider for FakeProvider {
        fn transcribe(
            &self,
            request: SpeechRecognitionRequest,
        ) -> ProviderFuture<Result<Transcript, ProviderError>> {
            self.touched_paths
                .lock()
                .unwrap()
                .push(request.audio_path.display().to_string());
            Box::pin(async move {
                Ok(Transcript {
                    model: "fake-model".to_string(),
                    language: Some("ar".to_string()),
                    segments: vec![TranscriptSegment {
                        start_ms: 1000,
                        end_ms: 4000,
                        text: "مرحبا".to_string(),
                        words: vec![],
                    }],
                    alternatives: vec![TranscriptAlternative {
                        text: "مرحبا بالعالم".to_string(),
                        note: Some("second pass".to_string()),
                    }],
                    confidence: Some(0.91),
                })
            })
        }
    }

    impl TranslationProvider for FakeProvider {
        fn supported_languages(&self) -> ProviderFuture<Result<Vec<LanguagePair>, ProviderError>> {
            Box::pin(async move {
                Ok(vec![LanguagePair {
                    source: "en".to_string(),
                    target: "ar".to_string(),
                }])
            })
        }

        fn translate(
            &self,
            request: TranslationRequest,
        ) -> ProviderFuture<Result<TranslationResult, ProviderError>> {
            Box::pin(async move {
                Ok(TranslationResult {
                    text: format!("[{}] {}", request.target, request.text),
                    model: "fake-model".to_string(),
                    detected_source: request.source,
                })
            })
        }
    }

    impl OcrProvider for FakeProvider {
        fn recognize(
            &self,
            request: OcrRequest,
        ) -> ProviderFuture<Result<OcrResult, ProviderError>> {
            self.touched_paths
                .lock()
                .unwrap()
                .push(request.image_path.display().to_string());
            Box::pin(async move {
                Ok(OcrResult {
                    text: "OPEN".to_string(),
                    model: "fake-model".to_string(),
                    regions: vec![OcrRegion {
                        text: "OPEN".to_string(),
                        x: 0,
                        y: 0,
                        width: 40,
                        height: 12,
                    }],
                })
            })
        }
    }

    impl TextGenerationProvider for FakeProvider {
        fn generate(
            &self,
            _request: TextGenerationRequest,
        ) -> ProviderFuture<Result<TextGenerationResult, ProviderError>> {
            Box::pin(async move {
                Ok(TextGenerationResult {
                    text: "generated".to_string(),
                    model: "fake-model".to_string(),
                    finish_reason: Some("stop".to_string()),
                    prompt_tokens: Some(10),
                    completion_tokens: Some(1),
                })
            })
        }

        fn generate_stream(
            &self,
            _request: TextGenerationRequest,
            events: Sender<GenerationEvent>,
        ) -> ProviderFuture<Result<(), ProviderError>> {
            let calls = Arc::clone(&self.stream_calls);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                for chunk in ["gen", "erated"] {
                    if events
                        .send(GenerationEvent::Delta { text: chunk.into() })
                        .await
                        .is_err()
                    {
                        // The receiver went away: that is the cancellation.
                        return Err(ProviderError::Cancelled);
                    }
                }
                events
                    .send(GenerationEvent::Finished {
                        finish_reason: Some("stop".into()),
                    })
                    .await
                    .map_err(|_| ProviderError::Cancelled)
            })
        }
    }

    impl TextToSpeechProvider for FakeProvider {
        fn list_voices(&self) -> ProviderFuture<Result<Vec<VoiceDescriptor>, ProviderError>> {
            Box::pin(async move {
                Ok(vec![VoiceDescriptor {
                    id: "fake-voice".to_string(),
                    display_name: "Fake".to_string(),
                    language: "en".to_string(),
                }])
            })
        }

        fn synthesize(
            &self,
            _request: SynthesisRequest,
        ) -> ProviderFuture<Result<AudioArtifact, ProviderError>> {
            Box::pin(async move {
                Ok(AudioArtifact {
                    path: PathBuf::from("/tmp/fake.wav"),
                    mime_type: "audio/wav".to_string(),
                    duration_ms: Some(1000),
                })
            })
        }
    }

    impl EmbeddingProvider for FakeProvider {
        fn embed(
            &self,
            request: EmbeddingRequest,
        ) -> ProviderFuture<Result<EmbeddingBatch, ProviderError>> {
            let count = request.texts.len();
            Box::pin(async move {
                Ok(EmbeddingBatch {
                    model: "fake-model".to_string(),
                    vectors: vec![vec![0.5; 4]; count],
                    dimensions: 4,
                })
            })
        }
    }

    fn text_request() -> RequestedCapabilities {
        RequestedCapabilities {
            modalities: vec![Modality::Text],
            streaming: false,
            structured_output: false,
            languages: vec!["en".to_string()],
            context_needed: None,
        }
    }

    fn generation_request() -> TextGenerationRequest {
        TextGenerationRequest {
            prompt: "hi".to_string(),
            system: None,
            model: None,
            json_schema: None,
            max_tokens: None,
        }
    }

    #[test]
    fn negotiation_grants_what_the_adapter_declares() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let negotiated = provider
                .negotiate_capabilities(&text_request())
                .await
                .expect("negotiation succeeds");

            assert!(negotiated.satisfies(&text_request()));
            assert!(negotiated.unavailable.is_empty());
            assert_eq!(negotiated.context_limit, Some(4096));
        });
    }

    #[test]
    fn negotiation_returns_conservative_capabilities_and_names_the_gap() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let requested = RequestedCapabilities {
                modalities: vec![Modality::Text],
                streaming: true,
                // The fake declares no structured output and no Japanese.
                structured_output: true,
                languages: vec!["ja".to_string()],
                context_needed: Some(1_000_000),
            };

            let negotiated = provider
                .negotiate_capabilities(&requested)
                .await
                .expect("a failed negotiation is not an error");

            assert!(!negotiated.satisfies(&requested));
            assert!(
                negotiated
                    .unavailable
                    .iter()
                    .any(|gap| gap.contains("structured output"))
            );
            assert!(
                negotiated
                    .unavailable
                    .iter()
                    .any(|gap| gap.contains("language ja"))
            );
            assert!(
                negotiated
                    .unavailable
                    .iter()
                    .any(|gap| gap.contains("context"))
            );
            // Nothing was probed with user data: no path was opened for this.
            assert!(provider.touched_paths.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn an_unknown_model_is_a_capability_mismatch_not_a_provider_error() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            assert_eq!(
                provider
                    .resolve_model(&"nope".to_string())
                    .await
                    .unwrap_err(),
                ProviderError::CapabilityMismatch {
                    requested: "nope".to_string(),
                    provider: "fake".to_string(),
                }
            );
        });
    }

    #[test]
    fn a_health_check_never_opens_user_media() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let report = provider
                .health_check(HealthCheckOptions {
                    metadata_only: true,
                })
                .await
                .expect("health succeeds");
            assert_eq!(report.state, HealthState::Ready);

            provider
                .transcribe(SpeechRecognitionRequest {
                    audio_path: PathBuf::from("/tmp/clip.wav"),
                    language: Some("ar".to_string()),
                    word_timestamps: true,
                    diarize: false,
                    model: None,
                })
                .await
                .expect("transcription succeeds");
            // Only the task touched the file: the health check did not.
            assert_eq!(
                provider.touched_paths.lock().unwrap().as_slice(),
                ["/tmp/clip.wav"]
            );
        });
    }

    #[test]
    fn a_raw_transcript_keeps_its_alternatives_for_review() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let transcript = provider
                .transcribe(SpeechRecognitionRequest {
                    audio_path: PathBuf::from("/tmp/clip.wav"),
                    language: Some("ar".to_string()),
                    word_timestamps: false,
                    diarize: false,
                    model: None,
                })
                .await
                .expect("transcription succeeds");

            assert_eq!(transcript.segments.len(), 1);
            assert_eq!(transcript.segments[0].text, "مرحبا");
            assert_eq!(transcript.alternatives.len(), 1);
            // The engine's own output is what a writer would emit; the
            // alternative is offered, never substituted.
            assert_ne!(transcript.alternatives[0].text, transcript.segments[0].text);
        });
    }

    #[test]
    fn dropping_the_receiver_cancels_a_stream() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let (tx, rx) = tokio::sync::mpsc::channel(16);
            let streaming = tokio::spawn({
                let provider = provider.clone();
                async move { provider.generate_stream(generation_request(), tx).await }
            });

            drop(rx);
            assert_eq!(
                streaming.await.unwrap(),
                Err(ProviderError::Cancelled),
                "the provider stops when the receiver goes away"
            );
            assert_eq!(provider.stream_calls.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn a_stream_delivers_every_event_and_finishes() {
        block_on(async {
            let provider = FakeProvider::text_provider();
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);
            let streaming = tokio::spawn({
                let provider = provider.clone();
                async move { provider.generate_stream(generation_request(), tx).await }
            });

            let mut text = String::new();
            while let Some(event) = rx.recv().await {
                match event {
                    GenerationEvent::Delta { text: chunk } => text.push_str(&chunk),
                    GenerationEvent::Finished { .. } => break,
                    _ => {}
                }
            }
            assert_eq!(text, "generated");
            assert_eq!(streaming.await.unwrap(), Ok(()));
        });
    }

    #[test]
    fn a_hanging_call_times_out_rather_than_hanging_the_session() {
        block_on(async {
            // A call that never answers is cut loose.
            let timed_out = with_timeout_in(Duration::from_millis(50), async {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Ok::<(), ProviderError>(())
            })
            .await;
            assert_eq!(timed_out, Err(ProviderError::Timeout));

            // A call that answers inside the bound completes.
            let finished = with_timeout_in(Duration::from_millis(50), async {
                tokio::time::sleep(Duration::from_millis(5)).await;
                Ok::<(), ProviderError>(())
            })
            .await;
            assert_eq!(finished, Ok(Ok(())));
        });
    }

    #[test]
    fn a_request_only_reaches_an_adapter_the_gate_approved() {
        // The layering contract: the gate runs first, and what it returns is
        // the destination the adapter must use.
        block_on(async {
            let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
            let intent = RequestIntent {
                category: TaskCategory::Translation,
                data_classes: vec![DataClass::SubtitleText],
                explicitly_requested: false,
            };
            let denied = GateInputs {
                mode: ExecutionMode::LocalOnly,
                offline: false,
                category_allows_cloud: false,
                policy_acknowledged: false,
                verified_loopback_host: None,
                intent: &intent,
            };
            let denial = PrivacyGate::authorize(&profile, &denied).unwrap_err();
            assert_eq!(
                denial,
                crate::privacy::PrivacyDenial::ModeForbidsRemote {
                    mode: ExecutionMode::LocalOnly,
                    destination: "remote api.openai.com".to_string(),
                }
            );

            let allowed = GateInputs {
                mode: ExecutionMode::Hybrid,
                offline: false,
                category_allows_cloud: true,
                policy_acknowledged: true,
                verified_loopback_host: None,
                intent: &intent,
            };
            let destination = PrivacyGate::authorize(&profile, &allowed).expect("approved");
            assert_eq!(
                destination,
                Destination::Remote {
                    host: "api.openai.com".to_string()
                }
            );
        });
    }
}
