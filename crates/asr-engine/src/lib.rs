//! # ASR engine
//!
//! Automatic Speech Recognition integration for aligning audio with subtitles.
//!
//! ## Interface contract
//! - Transcribe audio to text via an ASR provider
//! - Output segments compatible with `core::Subtitle` / `core::Paragraph`
//! - Diarization support (speaker separation)
//! - [`migration`]: the mapping from the original's 35 STT identifiers to Rust
//!   provider descriptors
//! - [`timing_fix`]: C# `SpeechToTextTimingFixer` equivalents for waveform-based
//!   onset shortening, overlap removal and display-duration caps
//! - [`quality`]: C# `SpeechToTextQualityReport` equivalents for transcript
//!   defect reporting and log formatting

use crate::runtime::WhisperCli;
use core::{Paragraph, Subtitle, TimeCode};
use std::path::Path;

pub mod migration;
pub mod profiles;
pub mod quality;
pub mod runtime;
pub mod timing_fix;
pub mod vad;

pub use quality::{
    SPARSE_CHARS_PER_SECOND, SPARSE_MIN_DURATION_MS, SpeechToTextQualityIssue,
    SpeechToTextQualityIssueType, SpeechToTextQualityReport,
};
pub use timing_fix::{
    MIN_DURATION_MS, PERCENTAGE_MAX, shorten_long_duration, shorten_via_wave_peaks,
    sort_and_remove_overlaps,
};

/// A word-level segment returned by an ASR system.
#[derive(Clone, Debug, PartialEq)]
pub struct WordSegment {
    /// Start time in milliseconds.
    pub start_ms: f64,
    /// End time in milliseconds.
    pub end_ms: f64,
    /// Recognized word text.
    pub word: String,
}

/// Align ASR segments to a `core::Subtitle` by snapping/sub-sampling.
///
/// Consecutive word segments that share no gap larger than `gap_ms` are joined
/// into one paragraph, so the result reads like a human-authored subtitle rather
/// than a word-by-word dump.
pub fn align_to_subtitle(
    segments: &[WordSegment],
    gap_ms: f64,
) -> Result<Subtitle, asr_error::Error> {
    if segments.is_empty() {
        return Ok(Subtitle::empty());
    }

    let mut subtitle = Subtitle::empty();
    let mut current: Vec<&WordSegment> = Vec::new();
    let mut number = 1;

    for segment in segments {
        if let Some(previous) = current.last()
            && segment.start_ms - previous.end_ms > gap_ms
        {
            subtitle.add_paragraph(paragraph_from_segments(number, &current));
            number += 1;
            current.clear();
        }
        current.push(segment);
    }

    if !current.is_empty() {
        subtitle.add_paragraph(paragraph_from_segments(number, &current));
    }

    Ok(subtitle)
}

/// Build one paragraph out of the word segments of a single cue.
fn paragraph_from_segments(number: i32, segments: &[&WordSegment]) -> Paragraph {
    let first = segments
        .first()
        .expect("a cue always holds at least one segment");
    let last = segments
        .last()
        .expect("a cue always holds at least one segment");
    let text = segments
        .iter()
        .map(|s| s.word.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    Paragraph::new(
        number,
        text,
        TimeCode::new(first.start_ms),
        TimeCode::new(last.end_ms),
    )
}

/// Error type for ASR engine operations.
pub mod asr_error {
    use std::time::Duration;

    /// Error type for ASR engine operations.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The audio file could not be read or is unsupported.
        #[error("Audio error: {0}")]
        Audio(String),
        /// Transcription failed.
        #[error("Transcription failed: {0}")]
        Transcription(String),
        /// The language is not supported by the ASR provider.
        #[error("Unsupported language: {0}")]
        UnsupportedLanguage(String),
        /// The ASR executable is missing or could not be started.
        #[error("whisper.cpp is unavailable: {0}")]
        EngineUnavailable(String),
        /// The ASR process exceeded its wall-clock limit and was killed.
        #[error("transcription timed out after {0:?}")]
        Timeout(Duration),
        /// The ASR process produced more output than the parser accepts.
        #[error("transcription output exceeded the {limit} byte limit")]
        OutputTooLarge {
            /// The cap that was crossed, in bytes.
            limit: usize,
        },
        /// The run was cancelled: the caller's flag was set while whisper.cpp
        /// was still working, and the child was killed and reaped.
        #[error("the transcription run was cancelled")]
        Cancelled,
    }
}

/// Transcribe an audio file, returning word-level timestamps.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `model`: path to the whisper.cpp model file (GGUF)
/// - `language`: BCP-47 language code (e.g. "en", "fr", "de")
///
/// Returns a vector of segments with word-level start/end times and text.
pub fn transcribe(
    audio_path: &Path,
    model: &Path,
    language: &str,
) -> Result<Vec<WordSegment>, asr_error::Error> {
    transcribe_with(audio_path, model, language, WhisperCli::discover)
}

/// [`transcribe`] with an injected discovery step, so the missing-backend path
/// stays testable on a host that has `whisper-cli` installed.
fn transcribe_with<F>(
    audio_path: &Path,
    model: &Path,
    language: &str,
    discover: F,
) -> Result<Vec<WordSegment>, asr_error::Error>
where
    F: FnOnce() -> Result<WhisperCli, asr_error::Error>,
{
    discover()?
        .with_model(model)?
        .with_language(language)?
        .transcribe_file(audio_path, None, None, None)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start_ms: f64, end_ms: f64) -> WordSegment {
        WordSegment {
            start_ms,
            end_ms,
            word: text.to_string(),
        }
    }

    #[test]
    fn no_segments_make_an_empty_subtitle() {
        assert_eq!(
            align_to_subtitle(&[], 500.0).expect("no segments"),
            Subtitle::empty()
        );
    }

    #[test]
    fn words_with_no_gap_share_one_paragraph() {
        let segments = vec![word("hello", 0.0, 100.0), word("world", 100.0, 200.0)];
        let subtitle = align_to_subtitle(&segments, 500.0).expect("aligned");

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "hello world");
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 200.0);
    }

    #[test]
    fn a_gap_starts_a_new_paragraph() {
        let segments = vec![
            word("hello", 0.0, 100.0),
            word("world", 1000.0, 1100.0),
            word("again", 1100.0, 1200.0),
        ];
        let subtitle = align_to_subtitle(&segments, 500.0).expect("aligned");

        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "hello");
        assert_eq!(subtitle.paragraphs[1].text, "world again");
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn transcription_reports_a_missing_backend() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let model = directory.path().join("model.bin");
        std::fs::write(&model, "a model").expect("the model stages");
        let error = transcribe_with(Path::new("a.wav"), &model, "en", || {
            Err(asr_error::Error::EngineUnavailable(
                "whisper-cli was not found on PATH".to_string(),
            ))
        })
        .expect_err("no backend");
        assert!(
            matches!(error, asr_error::Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }
}
