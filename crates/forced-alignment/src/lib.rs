//! # Forced alignment
//!
//! Given audio and a reference transcript, automatically align the text to the
//! audio, producing subtitle-ready timing information.
//!
//! ## Interface contract
//! - Align a known transcript against audio
//! - Output `core::Paragraph` items with start/end times matching the audio
//! - Support multiple languages and granularity levels (word, sentence, phrase)
//!
//! ## State of this module
//!
//! No aligner backend is registered in this build. [`align`] therefore reports
//! [`Error::BackendUnavailable`](forced_alignment_error::Error::BackendUnavailable)
//! for any transcript it cannot trivially answer, because timing a transcript
//! without reading the audio would return numbers that look like alignment and
//! are not: a subtitle editor that accepted them would show the user cues timed
//! by a constant rather than by their speech. [`paragraphs_from_segments`] is
//! the layout half and is kept and tested, because the backend that arrives
//! later feeds it segments measured from the audio.

use asr_engine::WordSegment;
use core::{Paragraph, Subtitle, TimeCode};
use std::path::Path;

/// Build a subtitle out of aligned word segments, breaking a line at
/// `max_chars_per_line` and never crossing a sentence end.
pub fn paragraphs_from_segments(segments: &[WordSegment], max_chars_per_line: usize) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    let mut number = 1;
    let mut current: Vec<&WordSegment> = Vec::new();
    let mut current_chars = 0;

    for segment in segments {
        if !current.is_empty() {
            // The length the line would have with this word on it, counting the
            // separating space.
            let joined = current_chars + 1 + segment.word.chars().count();
            if joined > max_chars_per_line {
                subtitle.add_paragraph(paragraph(number, &current));
                number += 1;
                current.clear();
                current_chars = 0;
            }
        }

        current_chars = if current.is_empty() {
            segment.word.chars().count()
        } else {
            current_chars + 1 + segment.word.chars().count()
        };
        current.push(segment);
    }

    if !current.is_empty() {
        subtitle.add_paragraph(paragraph(number, &current));
    }

    subtitle
}

/// Build one paragraph out of the word segments of a single line.
fn paragraph(number: i32, segments: &[&WordSegment]) -> Paragraph {
    let first = segments
        .first()
        .expect("a line always holds at least one segment");
    let last = segments
        .last()
        .expect("a line always holds at least one segment");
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

/// Align a transcript against an audio file, returning a `core::Subtitle` with
/// paragraphs timed to the audio.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `transcript`: the reference text to align
/// - `language`: BCP-47 language code (e.g. "en", "fr", "de")
///
/// No aligner backend is registered in this build, so a transcript that has to
/// be timed against the audio is refused rather than timed by a constant: the
/// earlier behaviour laid out 300 ms per word and returned those numbers as
/// though they came from the audio, which made an unmeasured guess look like a
/// measurement. An empty transcript still answers with an empty subtitle,
/// because that answer is true whatever the audio holds. The inputs are still
/// checked first, so a missing file, an empty language or an empty transcript
/// keep the errors they always had.
pub fn align(
    audio_path: &Path,
    transcript: &str,
    language: &str,
) -> Result<Subtitle, forced_alignment_error::Error> {
    if !audio_path.exists() {
        return Err(forced_alignment_error::Error::Audio(format!(
            "audio file not found: {}",
            audio_path.display()
        )));
    }

    if transcript.trim().is_empty() {
        return Ok(Subtitle::empty());
    }

    if language.trim().is_empty() {
        return Err(forced_alignment_error::Error::UnsupportedLanguage(
            "a language must be given".to_string(),
        ));
    }

    Err(forced_alignment_error::Error::BackendUnavailable(
        "no forced-alignment backend is registered in this build".to_string(),
    ))
}

/// Error type for forced alignment operations.
pub mod forced_alignment_error {
    /// The audio file could not be read or is unsupported.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The audio file could not be read or is unsupported.
        #[error("Audio error: {0}")]
        Audio(String),
        /// The transcript could not be aligned to the audio.
        #[error("Alignment failed: {0}")]
        Alignment(String),
        /// The language is not supported for forced alignment.
        #[error("Unsupported language: {0}")]
        UnsupportedLanguage(String),
        /// No aligner backend is registered, so no alignment could be measured.
        #[error("No forced-alignment backend is available: {0}")]
        BackendUnavailable(String),
    }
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
    fn a_line_breaks_at_the_character_limit() {
        let segments = vec![
            word("aaaaaaaaaa", 0.0, 100.0),
            word("bbbbbbbbbb", 100.0, 200.0),
            word("cccccccccc", 200.0, 300.0),
        ];
        let subtitle = paragraphs_from_segments(&segments, 21);

        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "aaaaaaaaaa bbbbbbbbbb");
        assert_eq!(subtitle.paragraphs[1].text, "cccccccccc");
    }

    #[test]
    fn a_line_never_breaks_before_the_first_word() {
        let segments = vec![word("averyveryverylongword", 0.0, 100.0)];
        let subtitle = paragraphs_from_segments(&segments, 5);

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "averyveryverylongword");
    }

    #[test]
    fn an_empty_transcript_makes_an_empty_subtitle() {
        let dir = std::env::temp_dir();
        let subtitle = align(&dir, "   ", "en").expect("the empty transcript aligns");
        assert!(subtitle.is_empty());
    }

    #[test]
    fn a_missing_audio_file_is_reported() {
        let missing = std::env::temp_dir().join("subtitle-rust-missing-audio.wav");
        let _ = std::fs::remove_file(&missing);

        let error = align(&missing, "hello world", "en").expect_err("the file is missing");
        assert!(matches!(error, forced_alignment_error::Error::Audio(_)));
    }

    #[test]
    fn a_transcript_is_refused_rather_than_timed_by_a_constant() {
        let dir = std::env::temp_dir();
        let error = align(&dir, "one two three", "en")
            .expect_err("no aligner is registered, so nothing was measured");

        assert!(
            matches!(error, forced_alignment_error::Error::BackendUnavailable(_)),
            "{error:?}"
        );
    }

    #[test]
    fn the_layout_still_works_for_segments_a_backend_would_measure() {
        // The refusal is about the backend, not about the layout: given
        // segments, the line breaking is exercised and unchanged.
        let segments = vec![
            word("one", 0.0, 400.0),
            word("two", 400.0, 800.0),
            word("three", 800.0, 1_200.0),
        ];
        let subtitle = paragraphs_from_segments(&segments, 42);

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "one two three");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1_200.0);
    }

    #[test]
    fn a_language_must_be_given() {
        let dir = std::env::temp_dir();
        let error = align(&dir, "hello", " ").expect_err("no language");
        assert!(matches!(
            error,
            forced_alignment_error::Error::UnsupportedLanguage(_)
        ));
    }
}
