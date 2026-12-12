//! # Diarization
//!
//! Speaker diarization: answering "who spoke when" in audio paired with subtitles.
//!
//! ## Interface contract
//! - Identify speaker turns in audio
//! - Align speaker labels with subtitle paragraphs
//! - Provide speaker-change timestamps

use asr_engine::WordSegment;
use core::{Paragraph, Subtitle, TimeCode};
use std::path::Path;

/// A speaker turn with a time range and a speaker label.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeakerTurn {
    /// Start time in milliseconds.
    pub start_ms: f64,
    /// End time in milliseconds.
    pub end_ms: f64,
    /// Speaker label (e.g. "Speaker A", "S1", "unknown").
    pub label: String,
}

/// Diarization result containing all speaker turns across the audio duration.
#[derive(Clone, Debug)]
pub struct DiarizationResult {
    /// Sample rate of the audio in Hz.
    pub sample_rate: u32,
    /// Speaker turns, sorted by start time.
    pub turns: Vec<SpeakerTurn>,
}

/// Attach the speaker label of the turn covering each paragraph to the
/// paragraph's actor field.
pub fn apply_turns(subtitle: &mut Subtitle, result: &DiarizationResult) {
    for paragraph in &mut subtitle.paragraphs {
        let start = paragraph.start_time.total_milliseconds;
        if let Some(turn) = result
            .turns
            .iter()
            .find(|turn| start >= turn.start_ms && start <= turn.end_ms)
        {
            paragraph.actor = turn.label.clone();
        }
    }
}

/// Build a subtitle out of word segments, labelling each paragraph with the
/// speaker the segments were diarized into.
pub fn subtitle_from_segments(segments: &[WordSegment], turns: &[SpeakerTurn]) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    let mut number = 1;
    let mut current: Vec<&WordSegment> = Vec::new();

    for segment in segments {
        let speaker = speaker_at(turns, segment.start_ms);
        if let Some(previous) = current.last()
            && speaker.as_deref() != speaker_at(turns, previous.start_ms).as_deref()
        {
            subtitle.add_paragraph(paragraph(number, &current));
            number += 1;
            current.clear();
        }
        current.push(segment);
    }

    if !current.is_empty() {
        subtitle.add_paragraph(paragraph(number, &current));
    }

    subtitle
}

/// The speaker label covering a time position, if any.
fn speaker_at(turns: &[SpeakerTurn], position_ms: f64) -> Option<String> {
    turns
        .iter()
        .find(|turn| position_ms >= turn.start_ms && position_ms <= turn.end_ms)
        .map(|turn| turn.label.clone())
}

/// Build one paragraph out of the word segments of a single cue.
fn paragraph(number: i32, segments: &[&WordSegment]) -> Paragraph {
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

/// Perform speaker diarization on an audio file.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `language`: BCP-47 language code (e.g. "en", "fr", "de")
///
/// Returns a `DiarizationResult` with detected speaker turns. No diarization
/// model is bundled in this build yet, so the call reports that.
pub fn diarize(
    _audio_path: &Path,
    _language: &str,
) -> Result<DiarizationResult, diarization_error::Error> {
    Err(diarization_error::Error::Diarization(
        "no diarization model is registered in this build".to_string(),
    ))
}

/// Error type for diarization operations.
pub mod diarization_error {
    /// The audio file could not be read or is unsupported.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The audio file could not be read or is unsupported.
        #[error("Audio error: {0}")]
        Audio(String),
        /// The diarization model failed or returned no result.
        #[error("Diarization failed: {0}")]
        Diarization(String),
        /// The language is not supported for diarization.
        #[error("Unsupported language: {0}")]
        UnsupportedLanguage(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn turn(label: &str, start_ms: f64, end_ms: f64) -> SpeakerTurn {
        SpeakerTurn {
            start_ms,
            end_ms,
            label: label.to_string(),
        }
    }

    fn word(text: &str, start_ms: f64) -> WordSegment {
        WordSegment {
            start_ms,
            end_ms: start_ms + 100.0,
            word: text.to_string(),
        }
    }

    #[test]
    fn a_paragraph_is_labelled_with_the_speaker_speaking() {
        let mut subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "text",
            TimeCode::new(500.0),
            TimeCode::new(1500.0),
        )]);
        let result = DiarizationResult {
            sample_rate: 16000,
            turns: vec![
                turn("Speaker A", 0.0, 1000.0),
                turn("Speaker B", 1000.0, 2000.0),
            ],
        };

        apply_turns(&mut subtitle, &result);
        assert_eq!(subtitle.paragraphs[0].actor, "Speaker A");
    }

    #[test]
    fn a_paragraph_outside_every_turn_keeps_its_actor() {
        let mut subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "text",
            TimeCode::new(5000.0),
            TimeCode::new(6000.0),
        )]);
        let result = DiarizationResult {
            sample_rate: 16000,
            turns: vec![turn("Speaker A", 0.0, 1000.0)],
        };

        apply_turns(&mut subtitle, &result);
        assert_eq!(subtitle.paragraphs[0].actor, "");
    }

    #[test]
    fn a_speaker_change_starts_a_new_paragraph() {
        let segments = vec![
            word("hello", 0.0),
            word("there", 200.0),
            word("world", 1200.0),
        ];
        let turns = vec![
            turn("Speaker A", 0.0, 1000.0),
            turn("Speaker B", 1000.0, 2000.0),
        ];

        let subtitle = subtitle_from_segments(&segments, &turns);
        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "hello there");
        assert_eq!(subtitle.paragraphs[1].text, "world");
    }

    #[test]
    fn diarization_reports_a_missing_model() {
        let error = diarize(Path::new("a.wav"), "en").expect_err("no model");
        assert!(matches!(error, diarization_error::Error::Diarization(_)));
    }
}
