//! # Model runtime
//!
//! Concrete runtime implementations for AI models. Currently provides a scaffolding
//! for running operations against on-device or cloud models.
//!
//! ## Interface contract
//!
//! - Implements `ai-orchestrator::AiRuntime`
//! - Handles model loading, execution, and unloading
//! - Provides a fallback/no-op runtime for build-time checking

use ai_orchestrator::{AiOperation, AiRuntime, AiStatus, AiError};
use crate::core::Subtitle;
use std::future::Future;
use std::pin::Pin;

/// A no-op / skeleton runtime that always returns `AiStatus::Failed` with a "not implemented" message.
///
/// Use this as a compile-time scaffold: concrete runtimes (e.g. ONNX, Whisper,
! cloud APIs) should implement the `execute` method with actual model inference logic.
pub struct NoOpRuntime;

impl AiRuntime for NoOpRuntime {
    fn execute(
        &self,
        _operation: &AiOperation,
        _input: &Subtitle,
    ) -> Pin<Box<dyn Future<Output = Result<AiStatus, AiError>> + Send + 'static>> {
        Box::pin(async move {
            AiStatus::Failed {
                message: "No Op runtime: model execution not implemented".into(),
            }
        })
    }
}

/// A runtime that runs a model inference call. This is a skeleton; the actual
//! inference backend (ONNX Runtime, a cloud API, etc.) is plugged in via the
//! `run` async block.
pub struct ModelRuntime {
    /// Human-readable name of the model.
    name: String,
}

impl AiRuntime for ModelRuntime {
    fn execute(
        &self,
        _operation: &AiOperation,
        _input: &Subtitle,
    ) -> Pin<Box<dyn Future<Output = Result<AiStatus, AiError>> + Send + 'static>> {
        Box::pin(async move {
            // TODO: invoke actual model inference here.
            AiStatus::Failed {
                message: format!("Model '{}' execution not yet implemented", self.name),
            }
        })
    }
}