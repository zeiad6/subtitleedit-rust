//! # Diarization
//!
//! Speaker diarization: answering "who spoke when" in audio paired with subtitles.
//!
//! ## Interface contract
//! - Identify speaker turns in audio
//! - Align speaker labels with subtitle paragraphs
//! - Provide speaker-change timestamps
//!
//! ## Heuristic (documented)
//!
//! Acoustic-change segmentation over voice-activity intervals:
//!
//! 1. Decode the audio to a [`Waveform`](audio_engine::Waveform) and run
//!    voice-activity detection ([`asr_engine::vad::Vad`]) to obtain speech
//!    intervals.
//! 2. For each speech interval, compute its mean peak energy.
//! 3. Walk the intervals in time order. The first interval opens `speaker 1`.
//!    When the mean energy of the next interval differs from the current
//!    speaker's running mean by more than [`DiarizationConfig::change_threshold`]
//!    (a fraction of the running mean), a speaker change is recorded and a new
//!    speaker slot (`speaker 2`, `speaker 3`, ...) opens.
//! 4. Adjacent intervals judged to be the same speaker are merged into one
//!    turn; each turn is labeled `speaker N` (never a fabricated name or
//!    identity).
//!
//! ## Unknown handling
//!
//! - No speech intervals → no turns.
//! - A single continuous speech region (no significant energy change) → one
//!   turn, `speaker 1`.
//!
//! ## Limits
//!
//! - This is an energy-based heuristic, not a speaker-embedding model. It can
//!   separate a loud speaker from a quiet one but cannot recognize the same
//!   voice across long gaps, and it never invents identities.
//! - Labels are `speaker 1..N` in order of first appearance.
//! - `language` is accepted for API compatibility but the energy heuristic is
//!   language-agnostic.

use asr_engine::vad::{SpeechInterval, Vad, VadConfig};
use audio_engine::{WaveformOptions, decode_waveform};
use core::{Paragraph, Subtitle, TimeCode};
use std::path::Path;

/// A speaker turn with a time range and a speaker label.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeakerTurn {
    /// Start time in milliseconds.
    pub start_ms: f64,
    /// End time in milliseconds.
    pub end_ms: f64,
    /// Speaker label (`speaker 1`, `speaker 2`, ... in order of first
    /// appearance — never a fabricated identity).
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

/// Configuration for the energy-based diarization heuristic.
#[derive(Clone, Copy, Debug)]
pub struct DiarizationConfig {
    /// A new speaker is opened when an interval's mean energy differs from the
    /// current speaker's running mean by more than this fraction
    /// (`0.0..=1.0`, default `0.5`).
    pub change_threshold: f32,
    /// The voice-activity configuration used to find speech intervals.
    pub vad: asr_engine::vad::VadConfig,
}

impl Default for DiarizationConfig {
    fn default() -> Self {
        Self {
            change_threshold: 0.5,
            vad: VadConfig::default(),
        }
    }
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
pub fn subtitle_from_segments(
    segments: &[asr_engine::WordSegment],
    turns: &[SpeakerTurn],
) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    let mut number = 1;
    let mut current: Vec<&asr_engine::WordSegment> = Vec::new();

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
fn paragraph(number: i32, segments: &[&asr_engine::WordSegment]) -> Paragraph {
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

/// Segment VAD intervals into speaker turns using the acoustic-change heuristic.
///
/// Returns the turns sorted by start time, labeled `speaker 1..N`. A single
/// continuous speech region with no significant energy change becomes one
/// turn (`speaker 1`). No intervals yields no turns.
pub fn segment_speakers(
    waveform: &audio_engine::Waveform,
    intervals: &[SpeechInterval],
    config: &DiarizationConfig,
) -> Vec<SpeakerTurn> {
    if intervals.is_empty() {
        return Vec::new();
    }

    let bucket_ms = waveform.bucket_ms;
    if !bucket_ms.is_finite() || bucket_ms <= 0.0 {
        return Vec::new();
    }

    // Mean peak energy per interval.
    let energies: Vec<f32> = intervals
        .iter()
        .map(|interval| interval_energy(waveform, interval))
        .collect();

    let mut turns: Vec<SpeakerTurn> = Vec::new();
    let mut current_speaker: u32 = 1;
    let mut turn_start = intervals[0].start_ms;
    let mut running_mean = energies[0];

    for index in 1..intervals.len() {
        let energy = energies[index];
        let changed = is_significant_change(running_mean, energy, config.change_threshold);
        if changed {
            // Close the current turn and open a new speaker.
            turns.push(SpeakerTurn {
                start_ms: turn_start,
                end_ms: intervals[index - 1].end_ms,
                label: format!("speaker {current_speaker}"),
            });
            current_speaker += 1;
            turn_start = intervals[index].start_ms;
            running_mean = energy;
        } else {
            // Fold the interval into the current speaker's running mean.
            running_mean = (running_mean + energy) / 2.0;
        }
    }

    // Close the final turn.
    turns.push(SpeakerTurn {
        start_ms: turn_start,
        end_ms: intervals.last().map(|i| i.end_ms).unwrap_or(turn_start),
        label: format!("speaker {current_speaker}"),
    });

    turns
}

/// The mean peak energy of the waveform buckets covered by an interval.
fn interval_energy(waveform: &audio_engine::Waveform, interval: &SpeechInterval) -> f32 {
    let bucket_ms = waveform.bucket_ms;
    let start = (interval.start_ms / bucket_ms) as usize;
    let end = (interval.end_ms / bucket_ms) as usize;
    let start = start.min(waveform.peaks.len());
    let end = end.max(start).min(waveform.peaks.len());
    let slice = &waveform.peaks[start..end];
    if slice.is_empty() {
        return 0.0;
    }
    let sum: f32 = slice.iter().sum();
    sum / slice.len() as f32
}

/// Whether an energy difference is large enough to mark a speaker change.
fn is_significant_change(previous: f32, current: f32, threshold: f32) -> bool {
    let threshold = threshold.clamp(0.0, 1.0);
    if previous == 0.0 {
        // A silent-to-speech transition is not, by itself, a speaker change.
        return current > 0.0 && current > previous * 2.0;
    }
    let difference = (current - previous).abs();
    let reference = previous.abs().max(current.abs());
    if reference == 0.0 {
        return false;
    }
    difference / reference > threshold
}

/// Perform speaker diarization on an audio file.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `language`: BCP-47 language code (e.g. "en", "fr", "de") — accepted for
///   compatibility; the energy heuristic is language-agnostic.
///
/// Returns a [`DiarizationResult`] with detected speaker turns labeled
/// `speaker 1..N`.
pub fn diarize(
    audio_path: &Path,
    language: &str,
) -> Result<DiarizationResult, diarization_error::Error> {
    let _ = language; // language-agnostic heuristic; kept for API compatibility.
    let options = WaveformOptions::default();
    let waveform = decode_waveform(audio_path, &options).map_err(|error| {
        diarization_error::Error::Audio(format!(
            "failed to decode {}: {error}",
            audio_path.display()
        ))
    })?;
    let vad = Vad::with_config(Default::default());
    let intervals = vad.detect(&waveform);
    let config = DiarizationConfig::default();
    let turns = segment_speakers(&waveform, &intervals, &config);
    Ok(DiarizationResult {
        sample_rate: waveform.sample_rate,
        turns,
    })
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
    use asr_engine::vad::VadConfig;
    use audio_engine::Waveform;

    fn turn(label: &str, start_ms: f64, end_ms: f64) -> SpeakerTurn {
        SpeakerTurn {
            start_ms,
            end_ms,
            label: label.to_string(),
        }
    }

    fn word(text: &str, start_ms: f64) -> asr_engine::WordSegment {
        asr_engine::WordSegment {
            start_ms,
            end_ms: start_ms + 100.0,
            word: text.to_string(),
        }
    }

    fn waveform(peaks: &[f32], bucket_ms: f64, sample_rate: u32) -> Waveform {
        Waveform {
            peaks: peaks.to_vec(),
            bucket_ms,
            sample_rate,
            truncated: false,
        }
    }

    fn interval(start_ms: f64, end_ms: f64) -> SpeechInterval {
        SpeechInterval { start_ms, end_ms }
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
                turn("speaker 1", 0.0, 1000.0),
                turn("speaker 2", 1000.0, 2000.0),
            ],
        };

        apply_turns(&mut subtitle, &result);
        assert_eq!(subtitle.paragraphs[0].actor, "speaker 1");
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
            turns: vec![turn("speaker 1", 0.0, 1000.0)],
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
            turn("speaker 1", 0.0, 1000.0),
            turn("speaker 2", 1000.0, 2000.0),
        ];

        let subtitle = subtitle_from_segments(&segments, &turns);
        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "hello there");
        assert_eq!(subtitle.paragraphs[1].text, "world");
    }

    #[test]
    fn a_single_continuous_speech_region_is_one_speaker() {
        // Two intervals with similar energy: no significant change → one speaker.
        let waveform = waveform(&vec![0.5f32; 200], 10.0, 8_000);
        let intervals = vec![interval(500.0, 1500.0), interval(1600.0, 2500.0)];
        let turns = segment_speakers(&waveform, &intervals, &DiarizationConfig::default());
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].label, "speaker 1");
        assert!((turns[0].start_ms - 500.0).abs() < 1.0);
        assert!((turns[0].end_ms - 2500.0).abs() < 1.0);
    }

    #[test]
    fn an_energy_change_opens_a_new_speaker() {
        // First half quiet, second half loud: a speaker change between them.
        let mut peaks = vec![0.1f32; 100];
        peaks.extend(std::iter::repeat_n(0.8f32, 100));
        let waveform = waveform(&peaks, 10.0, 8_000);
        // Each interval sits inside one energy bucket range so the interval's
        // mean energy is uniform (0.1 then 0.8). Intervals that straddle the
        // energy change would dilute the mean and hide the change the test is
        // meant to prove.
        let intervals = vec![interval(0.0, 1000.0), interval(1000.0, 2000.0)];
        let turns = segment_speakers(&waveform, &intervals, &DiarizationConfig::default());
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].label, "speaker 1");
        assert_eq!(turns[1].label, "speaker 2");
        assert!((turns[0].start_ms - 0.0).abs() < 1.0);
        assert!((turns[0].end_ms - 1000.0).abs() < 1.0);
        assert!((turns[1].start_ms - 1000.0).abs() < 1.0);
        assert!((turns[1].end_ms - 2000.0).abs() < 1.0);
    }

    #[test]
    fn no_intervals_yields_no_turns() {
        let waveform = waveform(&vec![0.0f32; 100], 10.0, 8_000);
        let turns = segment_speakers(&waveform, &[], &DiarizationConfig::default());
        assert!(turns.is_empty());
    }

    #[test]
    fn turns_are_labeled_speaker_one_to_n_in_order() {
        let mut peaks = vec![0.1f32; 50];
        peaks.extend(std::iter::repeat_n(0.8f32, 50));
        peaks.extend(std::iter::repeat_n(0.1f32, 50));
        peaks.extend(std::iter::repeat_n(0.8f32, 50));
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = vec![
            interval(0.0, 500.0),
            interval(500.0, 1000.0),
            interval(1000.0, 1500.0),
            interval(1500.0, 2000.0),
        ];
        let turns = segment_speakers(&waveform, &intervals, &DiarizationConfig::default());
        assert_eq!(turns.len(), 4);
        for (index, turn) in turns.iter().enumerate() {
            assert_eq!(turn.label, format!("speaker {}", index + 1));
        }
    }

    #[test]
    fn a_high_threshold_merges_everything_into_one_speaker() {
        let mut peaks = vec![0.1f32; 50];
        peaks.extend(std::iter::repeat_n(0.8f32, 50));
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = vec![interval(0.0, 500.0), interval(500.0, 1000.0)];
        let turns = segment_speakers(
            &waveform,
            &intervals,
            &DiarizationConfig {
                change_threshold: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].label, "speaker 1");
    }

    #[test]
    fn empty_intervals_produce_no_turns() {
        let waveform = waveform(&vec![0.5f32; 100], 10.0, 8_000);
        let turns = segment_speakers(&waveform, &[], &DiarizationConfig::default());
        assert!(turns.is_empty());
    }

    #[test]
    fn vad_config_is_used_for_interval_detection() {
        let waveform = waveform(&vec![0.5f32; 200], 10.0, 8_000);
        let vad = Vad::with_config(VadConfig {
            min_run_ms: 500.0,
            ..Default::default()
        });
        let intervals = vad.detect(&waveform);
        // The whole waveform is one 2000 ms run, above the 500 ms minimum.
        assert_eq!(intervals.len(), 1);
    }
}
