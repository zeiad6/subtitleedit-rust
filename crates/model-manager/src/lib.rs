//! # Model manager
//!
//! Lifecycle management for AI models: loading, unloading, caching, and versioning.
//!
//! ## Interface contract
//! - Model discovery and registration
//! - Load/unload models on demand
//! - Cache model runtimes for the `ai-orchestrator`
//! - Provide model metadata (name, version, capabilities)
//! - [`store`]: digest-verified, atomic installation and storage accounting
//! - [`download`]: resume, pause and cancel, with truncation caught in flight
//! - [`http_source`]: the `Range` request path a real download takes

use std::collections::HashMap;

pub mod download;
pub mod http_source;
pub mod store;

use ai_orchestrator::{AiError, AiOperation, AiRuntime, AiStatus};
use core::Subtitle;

/// A model identifier, matching the C# `ModelId` concept.
///
/// Uniquely identifies a model by name and version/alias.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelId {
    /// Human-readable model name (e.g. "whisper-large-v3", "gpt-4o").
    pub name: String,
    /// Version or tag (e.g. "v3", "2024-06-15", "latest").
    pub version: String,
}

impl ModelId {
    /// Create a new `ModelId`.
    pub fn new(name: String, version: String) -> Self {
        Self { name, version }
    }
}

/// A model runtime wrapper that adapts a concrete `AiRuntime` implementation
/// with model-specific configuration.
pub struct ModelRuntime {
    /// The model identifier.
    id: ModelId,
    /// The underlying runtime implementation.
    runtime: Box<dyn AiRuntime>,
}

impl ModelRuntime {
    /// Create a new `ModelRuntime` from an `AiRuntime` and its ID.
    pub fn new(id: ModelId, runtime: Box<dyn AiRuntime>) -> Self {
        Self { id, runtime }
    }

    /// Get the model ID.
    pub fn id(&self) -> &ModelId {
        &self.id
    }

    /// Execute an AI operation against this model runtime.
    ///
    /// The call forwards to the wrapped runtime, which owns the future's lifetime.
    pub async fn execute(
        &self,
        operation: &AiOperation,
        input: &Subtitle,
    ) -> Result<AiStatus, AiError> {
        self.runtime.execute(operation, input).await
    }
}

/// The model manager maintains a registry of named models and can load/unload
/// them on demand. It adapts runtimes through the `AiOrchestrator` interface.
pub struct ModelManager {
    /// Map from model name to `ModelRuntime`.
    models: HashMap<String, ModelRuntime>,
}

impl ModelManager {
    /// Create a new, empty model manager.
    pub fn new() -> Self {
        Self {
            models: HashMap::new(),
        }
    }

    /// Register a model runtime with the manager.
    pub fn register(&mut self, model: ModelRuntime) {
        let name = model.id().name.clone();
        self.models.insert(name, model);
    }

    /// Look up a model by its name.
    pub fn get(&self, name: &str) -> Option<&ModelRuntime> {
        self.models.get(name)
    }

    /// List all registered model names.
    pub fn list(&self) -> Vec<String> {
        self.models.keys().cloned().collect()
    }

    /// Execute an operation against a named model, loading it if necessary.
    pub async fn execute_operation(
        &mut self,
        model_name: &str,
        operation: &AiOperation,
        input: &Subtitle,
    ) -> Result<AiStatus, AiError> {
        let model = self
            .models
            .get(model_name)
            .ok_or_else(|| AiError::Model(format!("Model '{model_name}' not registered")))?;
        model.execute(operation, input).await
    }
}

impl Default for ModelManager {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;

    use ai_orchestrator::{AiOperation, AiRuntime, AiStatus};

    /// A runtime that answers every operation with a fixed status.
    struct StubRuntime {
        status: AiStatus,
    }

    impl AiRuntime for StubRuntime {
        fn execute(
            &self,
            _operation: &AiOperation,
            _input: &Subtitle,
        ) -> Pin<
            Box<dyn Future<Output = Result<AiStatus, ai_orchestrator::AiError>> + Send + 'static>,
        > {
            let status = self.status.clone();
            Box::pin(async move { Ok(status) })
        }
    }

    fn stub(name: &str) -> Box<dyn AiRuntime> {
        Box::new(StubRuntime {
            status: AiStatus::Completed {
                result: format!("{name} ran"),
            },
        })
    }

    #[test]
    fn a_model_id_names_and_versions_a_model() {
        let id = ModelId::new("whisper".to_string(), "1.0".to_string());
        assert_eq!(id.name, "whisper");
        assert_eq!(id.version, "1.0");
    }

    #[test]
    fn models_can_be_registered_and_listed() {
        let mut manager = ModelManager::new();
        assert!(manager.list().is_empty());

        manager.register(ModelRuntime::new(
            ModelId::new("whisper".to_string(), "1.0".to_string()),
            stub("whisper"),
        ));
        manager.register(ModelRuntime::new(
            ModelId::new("vera".to_string(), "2.0".to_string()),
            stub("vera"),
        ));

        assert_eq!(manager.list().len(), 2);
        assert!(manager.get("whisper").is_some());
        assert!(manager.get("missing").is_none());
    }
}
