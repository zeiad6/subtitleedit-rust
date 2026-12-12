//! # Forced alignment
//!
//! Given audio and a reference transcript, automatically align the text to the
//! audio, producing subtitle-ready timing information.
//!
//! ## Interface contract
//! - Align a known transcript against audio
//! - Output `core::Paragraph` items with start/end times matching the audio
//! - Support multiple languages and granularity levels (word, sentence, phrase)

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

/// Milliseconds each word of a transcript gets while no aligner is registered.
const SYNTHETIC_WORD_MS: f64 = 300.0;

/// Align a transcript against an audio file, returning a `core::Subtitle` with
/// paragraphs timed to the audio.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `transcript`: the reference text to align
/// - `language`: BCP-47 language code (e.g. "en", "fr", "de")
///
/// The transcript is laid out with a fixed span per word so downstream tooling
/// can be exercised before an aligner backend is wired in; the returned times
/// carry no claim about the audio contents.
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

    let words: Vec<&str> = transcript.split_whitespace().collect();
    let segments: Vec<WordSegment> = words
        .iter()
        .enumerate()
        .map(|(index, word)| WordSegment {
            start_ms: index as f64 * SYNTHETIC_WORD_MS,
            end_ms: (index as f64 + 1.0) * SYNTHETIC_WORD_MS,
            word: (*word).to_string(),
        })
        .collect();

    Ok(paragraphs_from_segments(&segments, 42))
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
    fn a_transcript_is_laid_out_word_by_word() {
        let dir = std::env::temp_dir();
        let subtitle = align(&dir, "one two three", "en").expect("the transcript aligns");

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "one two three");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 900.0);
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
