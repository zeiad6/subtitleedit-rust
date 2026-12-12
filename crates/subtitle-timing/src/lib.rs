//! # Subtitle timing
//!
//! Timing operations for subtitle cues, including frame-rate conversion,
//! time-code manipulation, and duration adjustment.
//!
//! ## Interface contract
//! - Provides utilities for frame-rate conversion (matching C# `SubtitleFormat.MillisecondsToFrames`)
//! - `TimeCode` arithmetic and formatting utilities
//! - Duration adjustment and gap enforcement

use core::{Subtitle, TimeCode};

/// Convert milliseconds to frame count, matching C# `SubtitleFormat.MillisecondsToFrames`.
///
/// Uses the configured frame rate (or the given frame rate) to convert.
pub fn milliseconds_to_frames(milliseconds: f64, frame_rate: f64) -> u32 {
    let tcf = get_time_code_frame_rate(frame_rate);
    let raw = milliseconds / (TimeCode::BASE_UNIT / tcf);
    raw.round() as u32
}

/// Convert frames to milliseconds, matching C# `SubtitleFormat.FramesToMilliseconds`.
pub fn frames_to_milliseconds(frames: u32, frame_rate: f64) -> f64 {
    let tcf = get_time_code_frame_rate(frame_rate);
    frames as f64 * (TimeCode::BASE_UNIT / tcf)
}

/// Get the effective time code frame rate, matching C# `SubtitleFormat.GetTimeCodeFrameRate`.
///
/// If the frame rate is an SMPTE rate (23.976, 29.97, 59.94), returns the rounded
/// integer rate; otherwise returns the exact frame rate.
fn get_time_code_frame_rate(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24.0
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30.0
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60.0
    } else {
        frame_rate
    }
}

/// Apply a frame-rate conversion factor to a subtitle's paragraph times.
///
/// The factor is `old_frame_rate / new_frame_rate`. Each paragraph's start and
/// end times are scaled by this factor, preserving duration ratios, and the
/// paragraphs are then kept in order so a paragraph never starts before the
/// previous one ends.
///
/// This matches C# `Subtitle.ChangeFrameRate(double, double)`.
pub fn change_frame_rate(subtitle: &mut Subtitle, old_frame_rate: f64, new_frame_rate: f64) {
    if subtitle.paragraphs.is_empty() {
        return;
    }

    let factor =
        get_frame_for_calculation(old_frame_rate) / get_frame_for_calculation(new_frame_rate);

    // Snapshot the original spans: the loop below writes the new times while
    // still needing the original start of each paragraph.
    let original: Vec<(f64, f64)> = subtitle
        .paragraphs
        .iter()
        .map(|p| {
            (
                p.start_time.total_milliseconds,
                p.end_time.total_milliseconds,
            )
        })
        .collect();

    for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
        let (original_start_ms, original_end_ms) = original[index];
        let new_start_ms = (original_start_ms * factor).round();
        let new_duration_ms = ((original_end_ms - original_start_ms) * factor).round();
        p.start_time.total_milliseconds = new_start_ms;
        p.end_time.total_milliseconds = new_start_ms + new_duration_ms;
    }

    for index in 1..subtitle.paragraphs.len() {
        let previous_end = subtitle.paragraphs[index - 1].end_time.total_milliseconds;
        let current_start = subtitle.paragraphs[index].start_time.total_milliseconds;
        if current_start < previous_end {
            subtitle.paragraphs[index].start_time.total_milliseconds = previous_end;
            let current_end = subtitle.paragraphs[index].end_time.total_milliseconds;
            if current_end < previous_end {
                subtitle.paragraphs[index].end_time.total_milliseconds = previous_end;
            }
        }
    }
}

/// Helper: frame rate for calculation purposes, matching C# `SubtitleFormat.GetFrameForCalculation`.
fn get_frame_for_calculation(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24000.0 / 1001.0
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30000.0 / 1001.0
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60000.0 / 1001.0
    } else {
        frame_rate
    }
}

/// Shift every paragraph by `offset_ms`, keeping the durations.
pub fn offset_subtitle(subtitle: &mut Subtitle, offset_ms: f64) {
    for p in &mut subtitle.paragraphs {
        p.start_time.total_milliseconds += offset_ms;
        p.end_time.total_milliseconds += offset_ms;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::Paragraph;

    fn paragraph(number: i32, start_ms: f64, end_ms: f64) -> Paragraph {
        Paragraph::new(
            number,
            "text",
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        )
    }

    #[test]
    fn milliseconds_and_frames_convert_both_ways() {
        assert_eq!(milliseconds_to_frames(1000.0, 25.0), 25);
        assert_eq!(milliseconds_to_frames(1000.0, 29.97), 30);
        assert_close(frames_to_milliseconds(25, 25.0), 1000.0);
        assert_close(frames_to_milliseconds(30, 30.0), 1000.0);
        assert_close(frames_to_milliseconds(25, 23.976), 1041.666);
    }

    #[test]
    fn a_frame_rate_change_keeps_the_frame_numbers() {
        // Frame numbers survive a frame-rate change: a frame that was 40 ms at
        // 25 fps is 40 ms at 50 fps, so a second becomes half a second.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 2000.0)]);
        change_frame_rate(&mut subtitle, 25.0, 50.0);

        let first = &subtitle.paragraphs[0];
        assert_close(first.start_time.total_milliseconds, 500.0);
        assert_close(first.end_time.total_milliseconds, 1000.0);
    }

    /// Compare milliseconds within the rounding the conversion itself introduces.
    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 0.001,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn a_frame_rate_change_keeps_the_paragraphs_in_order() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0),
            paragraph(2, 1000.0, 2000.0),
            paragraph(3, 2000.0, 3000.0),
        ]);
        change_frame_rate(&mut subtitle, 25.0, 12.5);

        for pair in subtitle.paragraphs.windows(2) {
            assert!(pair[1].start_time.total_milliseconds >= pair[0].end_time.total_milliseconds);
        }
    }

    #[test]
    fn an_offset_moves_every_paragraph_by_the_same_amount() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 1000.0, 2000.0),
            paragraph(2, 3000.0, 4000.0),
        ]);
        offset_subtitle(&mut subtitle, 500.0);

        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 1500.0);
        assert_eq!(subtitle.paragraphs[1].start_time.total_milliseconds, 3500.0);
    }
}
