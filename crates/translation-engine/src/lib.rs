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
use local_providers::{LocalAsr, LocalTranslation, local_error};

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

/// Translate a subtitle with an optional local provider before the cloud.
///
/// Non-blank cues are translated one at a time by `local`, preserving each
/// cue's number, timings and every other field; blank cues are copied
/// unchanged and neither provider sees them. If `local` is `None`, or a cue
/// reports [`local_providers::local_error::Error::NotAvailable`] (no local
/// model or runtime configured), the original subtitle is handed to `cloud`
/// exactly as [`translate_subtitle`] does. Any other local failure is
/// returned as [`translation_error::Error::Local`] and nothing is sent to the
/// cloud provider.
///
/// The local path needs no network and no credential. On the cloud path the
/// caller is responsible for the orchestrator's privacy gate: a `cloud`
/// provider is only obtained after that gate approved the request, and the
/// offline gate refuses to hand one out at all when offline mode is on.
pub fn translate_subtitle_local_first(
    subtitle: &Subtitle,
    direction: &TranslationDirection,
    local: Option<&dyn LocalTranslation>,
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

    let Some(local) = local else {
        return translate_via_cloud(subtitle, direction, cloud);
    };

    let mut translated = subtitle.clone();
    for paragraph in &mut translated.paragraphs {
        if paragraph.text.trim().is_empty() {
            continue;
        }
        match local.translate_text(&paragraph.text, &direction.target) {
            Ok(text) => {
                let text = text.trim();
                if text.is_empty() {
                    return Err(translation_error::Error::Local(format!(
                        "{} returned an empty translation for cue {}",
                        local.id(),
                        paragraph.number
                    )));
                }
                paragraph.text = text.to_string();
            }
            Err(local_error::Error::NotAvailable(_)) => {
                return translate_via_cloud(subtitle, direction, cloud);
            }
            Err(local_error::Error::Operation(message)) => {
                return Err(translation_error::Error::Local(message));
            }
        }
    }
    Ok(translated)
}

/// Hand the whole subtitle to the cloud provider (the privacy gate already
/// ran before the caller obtained `cloud`).
fn translate_via_cloud(
    subtitle: &Subtitle,
    direction: &TranslationDirection,
    cloud: &impl CloudAi,
) -> Result<Subtitle, translation_error::Error> {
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
        /// The local provider failed after it started; the cloud provider was
        /// not asked.
        #[error("Local error: {0}")]
        Local(String),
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

    #[derive(Clone, Copy)]
    enum LocalAnswer {
        Translate(&'static str),
        Blank,
        NotAvailable,
        Fail,
    }

    struct StubLocalTranslation {
        answer: LocalAnswer,
        seen: std::sync::Mutex<Vec<String>>,
    }

    impl StubLocalTranslation {
        fn new(answer: LocalAnswer) -> Self {
            Self {
                answer,
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().expect("seen lock").clone()
        }
    }

    impl local_providers::LocalTranslation for StubLocalTranslation {
        fn translate_text(
            &self,
            text: &str,
            _target_language: &str,
        ) -> Result<String, local_providers::local_error::Error> {
            self.seen.lock().expect("seen lock").push(text.to_string());
            match self.answer {
                LocalAnswer::Translate(prefix) => Ok(format!("{prefix} {text}")),
                LocalAnswer::Blank => Ok("   ".to_string()),
                LocalAnswer::NotAvailable => {
                    Err(local_providers::local_error::Error::NotAvailable(
                        "no local model configured".to_string(),
                    ))
                }
                LocalAnswer::Fail => Err(local_providers::local_error::Error::Operation(
                    "llama-completion timed out".to_string(),
                )),
            }
        }

        fn id(&self) -> &str {
            "stub-local"
        }
    }

    fn two_cue_subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(1, "hello", TimeCode::new(0.0), TimeCode::new(1000.0)),
            Paragraph::new(2, "   ", TimeCode::new(1000.0), TimeCode::new(1500.0)),
            Paragraph::new(3, "world", TimeCode::new(1500.0), TimeCode::new(2500.0)),
        ])
    }

    #[test]
    fn a_local_provider_translates_non_blank_cues_and_keeps_timings() {
        let local = StubLocalTranslation::new(LocalAnswer::Translate("[ar]"));
        let translated = translate_subtitle_local_first(
            &two_cue_subtitle(),
            &direction(),
            Some(&local),
            &StubCloud,
        )
        .expect("the local provider answers");

        assert_eq!(translated.paragraphs[0].text, "[ar] hello");
        assert_eq!(translated.paragraphs[1].text, "   ");
        assert_eq!(translated.paragraphs[2].text, "[ar] world");
        assert_eq!(translated.paragraphs[2].number, 3);
        assert_eq!(translated.paragraphs[2].start_time, TimeCode::new(1500.0));
        assert_eq!(translated.paragraphs[2].end_time, TimeCode::new(2500.0));
        assert_eq!(local.seen(), vec!["hello".to_string(), "world".to_string()]);
    }

    #[test]
    fn a_local_not_available_falls_back_to_the_cloud() {
        let local = StubLocalTranslation::new(LocalAnswer::NotAvailable);
        let translated = translate_subtitle_local_first(
            &two_cue_subtitle(),
            &direction(),
            Some(&local),
            &StubCloud,
        )
        .expect("the cloud provider answers");

        assert_eq!(translated.paragraphs[0].text, "[es] hello");
        assert_eq!(
            translated.paragraphs[1].text,
            format!("[es] {}", "   "),
            "fallback sends the original subtitle to the cloud provider"
        );
        assert_eq!(translated.paragraphs[2].text, "[es] world");
        assert_eq!(local.seen(), vec!["hello".to_string()]);
    }

    #[test]
    fn a_local_failure_is_reported_and_never_reaches_the_cloud() {
        struct FailingCloud;

        impl cloud_providers::CloudAi for FailingCloud {
            fn translate(
                &self,
                _subtitle: &Subtitle,
                _target_language: &str,
            ) -> Result<Subtitle, cloud_error::Error> {
                Err(cloud_error::Error::Operation(
                    "cloud must not be called".to_string(),
                ))
            }

            fn summarize(&self, _subtitle: &Subtitle) -> Result<String, cloud_error::Error> {
                Ok(String::new())
            }

            fn id(&self) -> &str {
                "failing"
            }
        }

        let local = StubLocalTranslation::new(LocalAnswer::Fail);
        let error = translate_subtitle_local_first(
            &two_cue_subtitle(),
            &direction(),
            Some(&local),
            &FailingCloud,
        )
        .expect_err("local operation failure surfaces");
        assert!(
            matches!(&error, translation_error::Error::Local(message) if message.contains("timed out")),
            "{error:?}"
        );
    }

    #[test]
    fn a_blank_local_answer_is_reported_as_a_local_error() {
        let local = StubLocalTranslation::new(LocalAnswer::Blank);
        let error =
            translate_subtitle_local_first(&subtitle(), &direction(), Some(&local), &StubCloud)
                .expect_err("an empty translation is not accepted");
        assert!(
            matches!(&error, translation_error::Error::Local(message) if message.contains("empty translation")),
            "{error:?}"
        );
    }

    #[test]
    fn without_a_local_provider_the_cloud_is_used() {
        let translated =
            translate_subtitle_local_first(&subtitle(), &direction(), None, &StubCloud)
                .expect("the cloud provider answers");
        assert_eq!(translated.paragraphs[0].text, "[es] hello");
    }

    #[test]
    fn a_blank_only_subtitle_never_calls_either_provider() {
        let blank_only = Subtitle::new(vec![Paragraph::new(
            1,
            "  ",
            TimeCode::new(0.0),
            TimeCode::new(500.0),
        )]);
        let local = StubLocalTranslation::new(LocalAnswer::Fail);
        let translated =
            translate_subtitle_local_first(&blank_only, &direction(), Some(&local), &StubCloud)
                .expect("nothing needs translating");
        assert_eq!(translated.paragraphs[0].text, "  ");
        assert!(local.seen().is_empty());
    }

    #[test]
    fn empty_and_missing_target_validation_matches_the_cloud_function() {
        let local = StubLocalTranslation::new(LocalAnswer::Translate("[ar]"));
        let error = translate_subtitle_local_first(
            &Subtitle::empty(),
            &direction(),
            Some(&local),
            &StubCloud,
        )
        .expect_err("nothing to translate");
        assert!(matches!(error, translation_error::Error::NoProvider));

        let mut missing = direction();
        missing.target = "  ".to_string();
        let error = translate_subtitle_local_first(&subtitle(), &missing, Some(&local), &StubCloud)
            .expect_err("no target language");
        assert!(matches!(
            error,
            translation_error::Error::LocalUnsupported(_)
        ));
    }
}
