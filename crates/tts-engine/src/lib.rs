//! # TTS engine
//!
//! Text-to-speech synthesis for generating audio from subtitle text.
//!
//! ## Interface contract
//! - Synthesize text to audio files
//! - List available voices and languages
//! - Configure voice parameters (speed, pitch, volume)

pub mod tts;

use crate::tts::Synthesizer;
use core::Subtitle;
use std::path::Path;

/// A TTS voice configuration.
#[derive(Clone, Debug)]
pub struct Voice {
    /// Voice identifier (e.g. "en-US-AvaNeural", "de-DE-Katja").
    pub id: String,
    /// Human-readable voice name.
    pub name: String,
    /// Language code (BCP-47).
    pub language: String,
    /// Speech speed multiplier (typically 0.5–2.0).
    pub rate: f32,
    /// Pitch scaling factor.
    pub pitch: f32,
    /// Volume scaling factor.
    pub volume: f32,
}

impl Voice {
    /// Create a new voice configuration.
    pub fn new(id: String, name: String, language: String) -> Self {
        Self {
            id,
            name,
            language,
            rate: 1.0,
            pitch: 1.0,
            volume: 1.0,
        }
    }
}

/// Synthesize text to speech, writing the audio file to `output_path`.
///
/// The output format is typically WAV or FLAC, depending on the provider. The
/// synthesizer is discovered from `SUBTITLE_RUST_PIPER` / `SUBTITLE_RUST_ESPEAK`
/// or `PATH`; Arabic text is passed through unchanged.
pub fn synthesize(text: &str, voice: &Voice, output_path: &Path) -> Result<(), tts_error::Error> {
    synthesize_with(text, voice, output_path, Synthesizer::discover)
}

/// [`synthesize`] with an injected discovery step, so the missing-backend path
/// stays testable on a host that has piper or espeak-ng installed.
fn synthesize_with<F>(
    text: &str,
    voice: &Voice,
    output_path: &Path,
    discover: F,
) -> Result<(), tts_error::Error>
where
    F: FnOnce() -> Result<Synthesizer, tts_error::Error>,
{
    if text.trim().is_empty() {
        return Err(tts_error::Error::Synthesis(
            "there is no text to synthesize".to_string(),
        ));
    }

    if !output_path.parent().is_some_and(|parent| parent.is_dir()) {
        return Err(tts_error::Error::Output(format!(
            "output directory does not exist: {}",
            output_path.display()
        )));
    }

    let _ = voice;
    let synthesizer = discover()?;
    synthesizer.synthesize_file(text, output_path, None)
}

/// Synthesize a subtitle's text as one audio file, separating the cues with a
/// blank line so each cue keeps a pause.
pub fn synthesize_subtitle(
    subtitle: &Subtitle,
    voice: &Voice,
    output_path: &Path,
) -> Result<(), tts_error::Error> {
    synthesize_subtitle_with(subtitle, voice, output_path, Synthesizer::discover)
}

/// [`synthesize_subtitle`] with an injected discovery step.
fn synthesize_subtitle_with<F>(
    subtitle: &Subtitle,
    voice: &Voice,
    output_path: &Path,
    discover: F,
) -> Result<(), tts_error::Error>
where
    F: FnOnce() -> Result<Synthesizer, tts_error::Error>,
{
    let text = subtitle
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    synthesize_with(&text, voice, output_path, discover)
}

/// Error type for TTS engine operations.
pub mod tts_error {
    /// The requested voice was not found, or synthesis failed.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The voice was not found or is not available.
        #[error("Voice not found: {0}")]
        VoiceNotFound(String),
        /// Synthesis failed (backend error, invalid text, etc.).
        #[error("Synthesis failed: {0}")]
        Synthesis(String),
        /// The output path is invalid or unwritable.
        #[error("Output error: {0}")]
        Output(String),
        /// The synthesizer executable is missing or could not be started.
        #[error("synthesizer unavailable: {0}")]
        EngineUnavailable(String),
        /// The synthesis process exceeded its wall-clock limit and was killed.
        #[error("synthesis timed out after {0:?}")]
        Timeout(std::time::Duration),
        /// The synthesis output exceeded the byte limit.
        #[error("synthesis output exceeded the {limit} byte limit")]
        OutputTooLarge {
            /// The cap that was crossed, in bytes.
            limit: usize,
        },
        /// The run was cancelled: the caller's flag was set while the
        /// synthesizer was still working, and the child was killed and reaped.
        #[error("the synthesis run was cancelled")]
        Cancelled,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn voice() -> Voice {
        Voice::new("en-US-Ava".to_string(), "Ava".to_string(), "en".to_string())
    }

    fn output_dir() -> std::path::PathBuf {
        std::env::temp_dir()
    }

    #[test]
    fn a_voice_starts_at_neutral_parameters() {
        let voice = voice();
        assert_eq!(voice.rate, 1.0);
        assert_eq!(voice.pitch, 1.0);
        assert_eq!(voice.volume, 1.0);
    }

    fn missing_engine() -> Result<Synthesizer, tts_error::Error> {
        Err(tts_error::Error::EngineUnavailable(
            "neither piper nor espeak-ng was found".to_string(),
        ))
    }

    #[test]
    fn synthesis_reports_a_missing_backend() {
        let error = synthesize_with(
            "hello",
            &voice(),
            &output_dir().join("out.wav"),
            missing_engine,
        )
        .expect_err("no backend");
        assert!(
            matches!(error, tts_error::Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn there_must_be_text_to_synthesize() {
        let error = synthesize("  ", &voice(), &output_dir().join("out.wav"))
            .expect_err("there is no text");
        assert!(matches!(error, tts_error::Error::Synthesis(_)));
    }

    #[test]
    fn a_missing_output_directory_is_reported() {
        let error = synthesize("hello", &voice(), Path::new("/nonexistent-dir/out.wav"))
            .expect_err("the directory does not exist");
        assert!(matches!(error, tts_error::Error::Output(_)));
    }

    #[test]
    fn a_subtitle_is_synthesized_as_one_file() {
        // The paragraphs are joined with a blank line; the write still fails
        // because the injected discovery reports no engine.
        let mut subtitle = core::Subtitle::empty();
        subtitle.add_paragraph(core::Paragraph::new(
            1,
            "one",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        ));
        subtitle.add_paragraph(core::Paragraph::new(
            2,
            "two",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        ));

        let error = synthesize_subtitle_with(
            &subtitle,
            &voice(),
            &output_dir().join("out.wav"),
            missing_engine,
        )
        .expect_err("no backend");
        assert!(
            matches!(error, tts_error::Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }
}
