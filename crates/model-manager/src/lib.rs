//! # Model manager
//!
//! Lifecycle management for AI models: loading, unloading, caching, and versioning.
//!
//! ## Interface contract
//!
//! - Model discovery and registration
//! - Load/unload models on demand
//! - Cache model runtimes for the `ai-orchestrator`
//! - Provide model metadata (name, version, capabilities)

//use crate::core::Subtitle;
use ai_orchestrator::{AiOperation, AiRuntime, AiOrchestrator, AiStatus, AiError};

//! A model identifier, matching the C# `ModelId` concept.
//!
//! Uniquely identifies a model by name and version/alias.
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

//! A model runtime wrapper that adapts a concrete `AiRuntime` implementation
//! with model-specific configuration.
#[derive(Clone)]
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
    pub async fn execute(&self, operation: &AiOperation, input: &Subtitle) -> Result<AiStatus, AiError> {
        self.runtime.execute(operation, input).await
    }
}

//! The model manager maintains a registry of named models and can load/unload
//! them on demand. It adapts runtimes through the `AiOrchestrator` interface.
pub struct ModelManager {
    /// Map from model name to `ModelRuntime`.
    models: std::collections::HashMap<String, ModelRuntime>,
}

impl ModelManager {
    /// Create a new, empty model manager.
    pub fn new() -> Self {
        Self {
            models: std::collections::HashMap::new(),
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
        let model = self.models.get(model_name)
            .ok_or_else(|| AiError::Model(format!("Model '{}' not registered", model_name)))?;
        model.execute(operation, input).await
    }
}