//! # Cloud providers
//!
//! Integration with cloud-based AI and subtitle services.
//!
//! ## Interface contract
//! - Cloud storage access (upload/download subtitle files)
//! - Cloud AI provider integration (translation, ASR, TTS)
//! - Authentication and credential management
//! - [`openai_compatible`]: the first adapter that talks to a real endpoint,
//!   with its own loopback test server
//!
//! Every request goes through the offline gate the `ai-orchestrator` applies:
//! when `settings::Settings::offline_mode` is on, these traits are never
//! handed out at all. An adapter here implements the orchestrator's provider
//! traits; it never reads settings or retrieves a credential itself.

use core::Subtitle;
use std::path::Path;

pub mod openai_compatible;

pub mod keyring_source;
/// A cloud provider that can store and retrieve subtitle files.
pub trait CloudStorage: Send + Sync + 'static {
    /// Upload a subtitle file to the cloud.
    fn upload(&self, subtitle: &Subtitle, path: &Path) -> Result<(), cloud_error::Error>;

    /// Download a subtitle file from the cloud.
    fn download(&self, path: &Path) -> Result<Subtitle, cloud_error::Error>;

    /// Check if a file exists in the cloud storage.
    fn exists(&self, path: &Path) -> bool;

    /// The provider identifier, used by the offline gate to name the host.
    fn id(&self) -> &str;
}

/// A cloud AI provider that can perform translation, summarization, or other
/// AI operations on subtitle content.
pub trait CloudAi: Send + Sync + 'static {
    /// Translate subtitle text to a target language.
    fn translate(
        &self,
        subtitle: &Subtitle,
        target_language: &str,
    ) -> Result<Subtitle, cloud_error::Error>;

    /// Summarize subtitle content.
    fn summarize(&self, subtitle: &Subtitle) -> Result<String, cloud_error::Error>;

    /// The provider identifier, used by the offline gate to name the host.
    fn id(&self) -> &str;
}

/// Error type for cloud provider operations.
pub mod cloud_error {
    /// The credentials are missing or invalid.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// Authentication failed (missing key, rejected key, expired token).
        #[error("Authentication failed: {0}")]
        Auth(String),
        /// The cloud operation itself failed.
        #[error("Operation failed: {0}")]
        Operation(String),
        /// The requested file or resource was not found.
        #[error("Not found: {0}")]
        NotFound(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_names_what_failed() {
        assert_eq!(
            cloud_error::Error::Auth("no key".to_string()).to_string(),
            "Authentication failed: no key"
        );
        assert_eq!(
            cloud_error::Error::NotFound("a.srt".to_string()).to_string(),
            "Not found: a.srt"
        );
        assert_eq!(
            cloud_error::Error::Operation("timeout".to_string()).to_string(),
            "Operation failed: timeout"
        );
    }

    #[test]
    fn the_storage_trait_can_be_implemented_by_a_stub() {
        struct Stub;

        impl CloudStorage for Stub {
            fn upload(&self, _subtitle: &Subtitle, _path: &Path) -> Result<(), cloud_error::Error> {
                Err(cloud_error::Error::Operation("stub".to_string()))
            }

            fn download(&self, _path: &Path) -> Result<Subtitle, cloud_error::Error> {
                Ok(Subtitle::empty())
            }

            fn exists(&self, path: &Path) -> bool {
                path.exists()
            }

            fn id(&self) -> &str {
                "stub"
            }
        }

        let stub = Stub;
        assert_eq!(stub.id(), "stub");
        assert!(!stub.exists(Path::new("/nonexistent-cue.srt")));
        assert!(
            stub.download(Path::new("a.srt"))
                .expect("the stub answers")
                .is_empty()
        );
    }
}
