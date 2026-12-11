//! # Cloud providers
//!
! Integration with cloud-based AI and subtitle services.
//!
//! ## Interface contract
//!
//! - Cloud storage access (upload/download subtitle files)
//! - Cloud AI provider integration (translation, ASR, TTS)
//! - Authentication and credential management

use crate::core::Subtitle;
use std::path::Path;

//! A cloud provider that can store and retrieve subtitle files.
pub trait CloudStorage: Send + Sync + 'static {
    /// Upload a subtitle file to the cloud.
    fn upload(&self, subtitle: &Subtitle, path: &Path) -> Result<(), cloud_error::Error>;

    /// Download a subtitle file from the cloud.
    fn download(&self, path: &Path) -> Result<Subtitle, cloud_error::Error>;

    /// Check if a file exists in the cloud storage.
    fn exists(&self, path: &Path) -> bool;
}

//! Error type for cloud provider operations.
pub mod cloud_error {
    /// Error when credentials are missing or invalid.
    #[derive(Debug, thiserror::Error)]
    #[error("Authentication failed: {0}")]
    Auth(String),

    /// Error when the cloud operation failed.
    #[derive(Debug, thiserror::Error)]
    #[error("Operation failed: {0}")]
    Operation(String),

    /// Error when the requested file or resource was not found.
    #[derive(Debug, thiserror::Error)]
    #[error("Not found: {0}")]
    NotFound(String),
}

//! A cloud AI provider that can perform translation, summarization, or other
//! AI operations on subtitle content.
pub trait CloudAi: Send + Sync + 'static {
    /// Translate subtitle text to a target language.
    fn translate(&self, subtitle: &Subtitle, target_language: &str) -> Result<Subtitle, cloud_error::Error>;

    /// Summarize subtitle content.
    fn summarize(&self, subtitle: &Subtitle) -> Result<String, cloud_error::Error>;
}