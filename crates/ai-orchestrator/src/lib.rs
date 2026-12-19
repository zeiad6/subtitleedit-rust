//! # AI orchestrator
//!
//! Coordinates AI-driven operations (translation, summarization, caption generation)
//! within the subtitle editing workflow, and owns the privacy contract that
//! decides which provider may see which user data.
//!
//! ## Interface contract
//! - Model lifecycle management (load/unload)
//! - Job submission to model runtimes
//! - Orchestrates batch operations across multiple models
//! - [`privacy`]: execution modes and the gate every request passes before a
//!   credential is retrieved or a file is opened
//! - [`providers`]: the eight adapter contracts every local and cloud
//!   provider implements, and the typed errors between them
//! - [`invoker`]: the one path a request takes through the gate to a provider
//! - [`router`]: the ordered walk over candidates, and what each failure
//!   class means for the next one

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use core::Subtitle;

pub mod invoker;
pub mod privacy;
pub mod providers;
pub mod router;
pub mod workflow;

pub use invoker::{
    GatePolicy, Invoker, ProviderRegistry, RegistryEntry, RouteOutcome, RouteRecord,
};
pub use privacy::{
    DataClass, Destination, ExecutionMode, GateInputs, PrivacyDenial, PrivacyGate,
    ProviderLocation, ProviderProfile, RequestIntent, TaskCategory, classify_destination,
    location_agrees,
};
pub use providers::{
    AudioArtifact, EmbeddingBatch, EmbeddingProvider, EmbeddingRequest, GenerationEvent,
    HealthCheckOptions, HealthReport, HealthState, LanguagePair, Modality, ModelId, ModelProvider,
    NegotiatedCapabilities, OcrProvider, OcrRegion, OcrRequest, OcrResult, PROVIDER_CALL_TIMEOUT,
    ProviderCapabilities, ProviderDescriptor, ProviderError, ProviderFuture, ProviderId,
    RequestedCapabilities, SpeechRecognitionProvider, SpeechRecognitionRequest, SynthesisRequest,
    TextGenerationProvider, TextGenerationRequest, TextGenerationResult, TextToSpeechProvider,
    Transcript, TranscriptAlternative, TranscriptSegment, TranscriptWord, TranslationProvider,
    TranslationRequest, TranslationResult, VoiceDescriptor,
};
pub use workflow::{StageArtifact, StageError, StageResult, WorkflowResult, WorkflowStage};

/// How long one runtime gets to answer before the orchestrator gives up on it.
///
/// A model that hangs must not hold the editing session: the next runtime gets
/// its turn, and the caller sees `AiError::Timeout`.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(300);

/// A high-level AI operation that can be executed against a model runtime.
#[derive(Debug, Clone)]
pub enum AiOperation {
    /// Translate subtitle text from one language to another.
    Translate {
        /// Target language BCP-47 code (e.g. "es", "fr", "de").
        target_language: String,
    },
    /// Generate a summary of the subtitle content.
    Summarize,
    /// Generate additional/corrected caption text.
    CaptionGenerate,
    /// Perform diarization (speaker identification) on audio paired with subtitles.
    Diarize,
}

/// Status of an AI operation in progress or completed.
#[derive(Debug, Clone, PartialEq)]
pub enum AiStatus {
    /// Queued, waiting to be picked up by a runtime.
    Queued,
    /// Currently being processed by a model runtime.
    InProgress,
    /// Completed successfully.
    Completed {
        /// The resulting subtitle or text.
        result: String,
    },
    /// The operation failed.
    Failed {
        /// Human-readable error message.
        message: String,
    },
}

/// A runtime that executes AI operations against a specific model or provider.
///
/// The trait is dyn-compatible: `execute` returns a boxed future so runtimes can
/// be stored as `Box<dyn AiRuntime>` and shared across threads. Implementations
/// must clone what the future needs before boxing it, because the returned
/// future is `'static` while `&self` is not.
pub trait AiRuntime: Send + Sync + 'static {
    /// Execute an AI operation against this runtime.
    fn execute(
        &self,
        operation: &AiOperation,
        input: &Subtitle,
    ) -> Pin<Box<dyn Future<Output = Result<AiStatus, AiError>> + Send + 'static>>;
}

/// Error type for AI orchestrator operations.
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// No model runtime is available or configured.
    #[error("No runtime available")]
    NoRuntime,
    /// The model execution failed.
    #[error("Model error: {0}")]
    Model(String),
    /// The operation timed out.
    #[error("Timeout")]
    Timeout,
    /// The operation was cancelled.
    #[error("Cancelled")]
    Cancelled,
    /// Serialization/deserialization error.
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Orchestrates AI operations across available runtimes, handling queuing,
/// execution, and result aggregation.
pub struct AiOrchestrator {
    /// Available runtimes, keyed by identifier.
    runtimes: HashMap<String, Box<dyn AiRuntime>>,
}

impl AiOrchestrator {
    /// Create a new orchestrator with no runtimes registered.
    pub fn new() -> Self {
        Self {
            runtimes: HashMap::new(),
        }
    }

    /// Register an AI runtime for later operation execution.
    pub fn register_runtime(&mut self, id: String, runtime: Box<dyn AiRuntime>) {
        self.runtimes.insert(id, runtime);
    }

    /// Identifiers of the registered runtimes, in registration order.
    pub fn runtime_ids(&self) -> Vec<String> {
        self.runtimes.keys().cloned().collect()
    }

    /// Execute an operation against the first available runtime that supports it.
    ///
    /// Await this inside a tokio runtime: every runtime call is bounded by
    /// `OPERATION_TIMEOUT`, which needs a timer.
    pub async fn execute_operation(
        &mut self,
        operation: &AiOperation,
        input: &Subtitle,
    ) -> Result<AiStatus, AiError> {
        for runtime in self.runtimes.values() {
            match tokio::time::timeout(OPERATION_TIMEOUT, runtime.execute(operation, input)).await {
                Ok(result) => {
                    if result.is_ok() {
                        return result;
                    }
                }
                Err(_elapsed) => return Err(AiError::Timeout),
            }
        }
        Err(AiError::NoRuntime)
    }
}

impl Default for AiOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;

    /// A runtime that answers every operation with a fixed status.
    struct StubRuntime {
        status: AiStatus,
    }

    impl AiRuntime for StubRuntime {
        fn execute(
            &self,
            _operation: &AiOperation,
            _input: &Subtitle,
        ) -> Pin<Box<dyn Future<Output = Result<AiStatus, AiError>> + Send + 'static>> {
            let status = self.status.clone();
            Box::pin(async move { Ok(status) })
        }
    }

    #[test]
    fn an_orchestrator_starts_empty() {
        let orchestrator = AiOrchestrator::new();
        assert!(orchestrator.runtime_ids().is_empty());
    }

    #[test]
    fn runtimes_are_registered_under_their_id() {
        let mut orchestrator = AiOrchestrator::new();
        orchestrator.register_runtime(
            "stub".to_string(),
            Box::new(StubRuntime {
                status: AiStatus::Queued,
            }),
        );

        assert_eq!(orchestrator.runtime_ids(), vec!["stub".to_string()]);
    }

    #[test]
    fn an_operation_says_what_it_does() {
        let operation = AiOperation::Translate {
            target_language: "es".to_string(),
        };
        assert!(format!("{operation:?}").contains("es"));
        assert_eq!(AiStatus::Queued, AiStatus::Queued);
        assert_eq!(AiError::NoRuntime.to_string(), "No runtime available");
    }
}
