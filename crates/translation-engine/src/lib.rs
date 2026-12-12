//! # Translation engine
//!
//! High-level translation orchestration combining local and cloud providers.
//!
//! ## Interface contract
//! - Translate a `core::Subtitle` from one language to another
//! - Fall back between local and cloud providers
//! - Language detection and routing
//! - [`migration`]: the mapping from the original's 32 translation providers
//!   to Rust provider descriptors

use cloud_providers::CloudAi;

pub mod migration;
use core::Subtitle;
use local_providers::LocalAsr;

/// Translation direction, specified as a source-to-target language pair.
#[derive(Clone, Debug)]
pub struct TranslationDirection {
    /// Source language BCP-47 code (e.g. "en", "auto" for auto-detect).
    pub source: String,
    /// Target language BCP-47 code (e.g. "es", "fr").
    pub target: String,
}

impl TranslationDirection {
    /// Create a new translation direction.
    pub fn new(source: String, target: String) -> Self {
        Self { source, target }
    }
}

/// Orchestrate translation of a subtitle using available local and cloud providers.
///
/// The local provider is passed in for the language check a later wave adds: the
/// providers wired in today only cover ASR and diarization, so translation goes
/// to the cloud provider, which the offline gate refuses when `offline_mode` is
/// on. An empty subtitle is not sent at all.
pub fn translate_subtitle(
    subtitle: &Subtitle,
    direction: &TranslationDirection,
    _local: &impl LocalAsr,
    cloud: &impl CloudAi,
) -> Result<Subtitle, translation_error::Error> {
    if subtitle.paragraphs.is_empty() {
        return Err(translation_error::Error::NoProvider);
    }

    if direction.target.trim().is_empty() {
        return Err(translation_error::Error::LocalUnsupported(
            "a target language must be given".to_string(),
        ));
    }

    cloud
        .translate(subtitle, &direction.target)
        .map_err(|e| translation_error::Error::Cloud(e.to_string()))
}

/// Error type for translation engine operations.
pub mod translation_error {
    /// The local provider does not support the requested language.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The local provider does not support the requested language.
        #[error("Local provider unsupported: {0}")]
        LocalUnsupported(String),
        /// The cloud provider failed.
        #[error("Cloud error: {0}")]
        Cloud(String),
        /// No provider (local or cloud) is available for the requested translation.
        #[error("No provider available")]
        NoProvider,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_providers::cloud_error;
    use core::{Paragraph, TimeCode};
    use std::path::Path;

    struct StubCloud;

    impl cloud_providers::CloudAi for StubCloud {
        fn translate(
            &self,
            subtitle: &Subtitle,
            target_language: &str,
        ) -> Result<Subtitle, cloud_error::Error> {
            let mut translated = subtitle.clone();
            for paragraph in &mut translated.paragraphs {
                paragraph.text = format!("[{}] {}", target_language, paragraph.text);
            }
            Ok(translated)
        }

        fn summarize(&self, _subtitle: &Subtitle) -> Result<String, cloud_error::Error> {
            Ok("summary".to_string())
        }

        fn id(&self) -> &str {
            "stub"
        }
    }

    struct StubLocal;

    impl local_providers::LocalAsr for StubLocal {
        fn transcribe(
            &self,
            _audio_path: &Path,
        ) -> Result<Vec<Paragraph>, local_providers::local_error::Error> {
            Ok(Vec::new())
        }

        fn diarize(
            &self,
            _audio_path: &Path,
        ) -> Result<Vec<(f64, f64, String)>, local_providers::local_error::Error> {
            Ok(Vec::new())
        }
    }

    fn direction() -> TranslationDirection {
        TranslationDirection::new("en".to_string(), "es".to_string())
    }

    fn subtitle() -> Subtitle {
        Subtitle::new(vec![Paragraph::new(
            1,
            "hello",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        )])
    }

    #[test]
    fn a_translation_reaches_the_cloud_provider() {
        let translated = translate_subtitle(&subtitle(), &direction(), &StubLocal, &StubCloud)
            .expect("the stub provider answers");

        assert_eq!(translated.paragraphs[0].text, "[es] hello");
    }

    #[test]
    fn an_empty_subtitle_is_not_sent() {
        let error = translate_subtitle(&Subtitle::empty(), &direction(), &StubLocal, &StubCloud)
            .expect_err("there is nothing to translate");
        assert!(matches!(error, translation_error::Error::NoProvider));
    }

    #[test]
    fn a_missing_target_language_is_reported() {
        let mut missing = direction();
        missing.target = "  ".to_string();
        let error = translate_subtitle(&subtitle(), &missing, &StubLocal, &StubCloud)
            .expect_err("no target language");
        assert!(matches!(
            error,
            translation_error::Error::LocalUnsupported(_)
        ));
    }

    #[test]
    fn a_failing_provider_says_why() {
        struct FailingCloud;

        impl cloud_providers::CloudAi for FailingCloud {
            fn translate(
                &self,
                _subtitle: &Subtitle,
                _target_language: &str,
            ) -> Result<Subtitle, cloud_error::Error> {
                Err(cloud_error::Error::Auth("no key".to_string()))
            }

            fn summarize(&self, _subtitle: &Subtitle) -> Result<String, cloud_error::Error> {
                Ok(String::new())
            }

            fn id(&self) -> &str {
                "failing"
            }
        }

        let error = translate_subtitle(&subtitle(), &direction(), &StubLocal, &FailingCloud)
            .expect_err("the provider refuses");
        assert!(matches!(error, translation_error::Error::Cloud(_)));
    }
}
