//! # AI orchestrator
//!
//! Coordinates AI-driven operations (translation, summarization, caption generation)
//! within the subtitle editing workflow.
//!
//! ## Interface contract
//!
//! - Model lifecycle management (load/unload)
//! - Job submission to model runtimes
//! - Orchestrates batch operations across multiple models

use crate::core::Subtitle;
use tokio::task::JoinError;

//! A high-level AI operation that can be executed against a model runtime.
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

//! Status of an AI operation in progress or completed.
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
/// This is a skeleton; concrete runtimes (e.g. `ModelRuntime`, `CloudProvider`)
! implement the `execute` method.
pub trait AiRuntime: Send + Sync + 'static {
    /// Execute an AI operation against this runtime.
    fn execute(&self, operation: &AiOperation, input: &Subtitle) -> impl std::future::Future<Output = Result<AiStatus, AiError>> + Send + 'static;
}

/// Error type for AI orchestrator operations.
#[derive(Debug, Clone, thiserror::Error)]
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

//! Orchestrates AI operations across available runtimes, handling queuing,
//! execution, and result aggregation.
pub struct AiOrchestrator {
    /// Available runtimes, keyed by identifier.
    runtimes: std::collections::HashMap<String, Box<dyn AiRuntime>>,
}

impl AiOrchestrator {
    /// Create a new orchestrator with no runtimes registered.
    pub fn new() -> Self {
        Self {
            runtimes: std::collections::HashMap::new(),
        }
    }

    /// Register an AI runtime for later operation execution.
    pub fn register_runtime(&mut self, id: String, runtime: Box<dyn AiRuntime>) {
        self.runtimes.insert(id, runtime);
    }

    /// Execute an operation against the first available runtime that supports it.
    pub async fn execute_operation(
        &mut self,
        operation: AiOperation,
        input: &Subtitle,
    ) -> Result<AiStatus, AiError> {
        for (id, runtime) in &self.runtimes {
            let result = runtime.execute(&operation, input).await;
            if result.is_ok() {
                return result;
            }
        }
        Err(AiError::NoRuntime)
    }
}