//! # Model runtime
//!
//! Concrete runtime implementations for AI models. Currently provides a scaffolding
//! for running operations against on-device or cloud models.
//!
//! ## Interface contract
//! - Implements `ai-orchestrator::AiRuntime`
//! - Handles model loading, execution, and unloading
//! - Provides a fallback/no-op runtime for build-time checking

use std::future::Future;
use std::pin::Pin;

use ai_orchestrator::{AiOperation, AiRuntime, AiStatus};
use core::Subtitle;

/// The boxed future every runtime returns, aliased so implementors and callers
/// agree on one shape.
pub type RuntimeFuture =
    Pin<Box<dyn Future<Output = Result<AiStatus, ai_orchestrator::AiError>> + Send + 'static>>;

/// A no-op / skeleton runtime that always returns `AiStatus::Failed` with a "not implemented" message.
///
/// Use this as a compile-time scaffold: concrete runtimes (e.g. ONNX, Whisper,
/// cloud APIs) should implement the `execute` method with actual model inference logic.
pub struct NoOpRuntime;

impl AiRuntime for NoOpRuntime {
    fn execute(&self, _operation: &AiOperation, _input: &Subtitle) -> RuntimeFuture {
        Box::pin(async move {
            Ok(AiStatus::Failed {
                message: "No Op runtime: model execution not implemented".into(),
            })
        })
    }
}

/// A runtime that runs a model inference call. This is a skeleton; the actual
/// inference backend (ONNX Runtime, a cloud API, etc.) is plugged in where the
/// `AiStatus::Failed` is returned.
pub struct ModelRuntime {
    /// Human-readable name of the model.
    name: String,
}

impl ModelRuntime {
    /// Create a runtime for the named model.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl AiRuntime for ModelRuntime {
    fn execute(&self, _operation: &AiOperation, _input: &Subtitle) -> RuntimeFuture {
        // The future must be `'static`, so the parts it reports on are moved
        // in rather than borrowed from `self`.
        let name = self.name.clone();
        Box::pin(async move {
            Ok(AiStatus::Failed {
                message: format!("Model '{name}' execution not yet implemented"),
            })
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Poll a future to completion without a runtime.
    ///
    /// The stub futures never yield, so a `Pending` result is a bug rather than
    /// something to wait for.
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        struct NoopWake;

        impl std::task::Wake for NoopWake {
            fn wake(self: std::sync::Arc<Self>) {}
        }

        let waker = std::task::Waker::from(std::sync::Arc::new(NoopWake));
        let mut context = std::task::Context::from_waker(&waker);
        let mut future = Box::pin(future);

        loop {
            match future.as_mut().poll(&mut context) {
                std::task::Poll::Ready(output) => return output,
                std::task::Poll::Pending => panic!("the stub runtime never yields"),
            }
        }
    }

    fn failed_message(status: Result<AiStatus, ai_orchestrator::AiError>) -> String {
        match status.expect("the runtime answers") {
            AiStatus::Failed { message } => message,
            other => panic!("expected a failure, got {other:?}"),
        }
    }

    #[test]
    fn the_no_op_runtime_says_it_is_a_scaffold() {
        let status = block_on(NoOpRuntime.execute(&AiOperation::Summarize, &Subtitle::empty()));
        assert!(failed_message(status).contains("not implemented"));
    }

    #[test]
    fn a_named_runtime_names_the_model() {
        let runtime = ModelRuntime::new("vera");
        let status = block_on(runtime.execute(&AiOperation::Summarize, &Subtitle::empty()));

        assert!(failed_message(status).contains("vera"));
    }
}
