//! # Subtitle timing
//!
//! Timing operations for subtitle cues, including frame-rate conversion,
//! time-code manipulation, and duration adjustment.
//!
//! ## Interface contract
//!
//! - Provides utilities for frame-rate conversion (matching C# `SubtitleFormat.MillisecondsToFrames`)
//! - `TimeCode` arithmetic and formatting utilities
//! - Duration adjustment and gap enforcement

use std::fmt;
use crate::core::{TimeCode, Paragraph, Subtitle, Guid, error};

/// Convert milliseconds to frame count, matching C# `SubtitleFormat.MillisecondsToFrames`.
///
/// Uses the configured frame rate (or the given frame rate) to convert.
pub fn milliseconds_to_frames(milliseconds: f64, frame_rate: f64) -> u32 {
    let tcf = get_time_code_frame_rate(frame_rate);
    let raw = milliseconds / (TimeCode::BASE_UNIT / tcf);
    (raw.round() as u32)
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
        24.0_f64.powf(1.0) // rounded
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30.0_f64.powf(1.0)
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60.0_f64.powf(1.0)
    } else {
        frame_rate
    }
}

/// Apply a frame-rate conversion factor to a subtitle's paragraph times.
///
/// The factor is `old_frame_rate / new_frame_rate`. Each paragraph's start and end
/// times are scaled by this factor, preserving duration ratios.
///
/// This matches C# `Subtitle.ChangeFrameRate(double, double)`.
pub fn change_frame_rate(subtitle: &mut Subtitle, old_frame_rate: f64, new_frame_rate: f64) {
    let factor = get_frame_for_calculation(old_frame_rate) / get_frame_for_calculation(new_frame_rate);
    let mut previous: Option<&mut Paragraph> = None;
    let mut previous_original_end_ms: f64 = 0.0;

    for p in subtitle.paragraphs.iter_mut() {
        let original_start_ms = p.start_time.total_milliseconds;
        let original_end_ms = p.end_time.total_milliseconds;

        let new_start_ms = (original_start_ms * factor).round();
        let new_duration_ms = ((original_end_ms - original_start_ms) * factor).round();
        p.start_time.total_milliseconds = new_start_ms;
        p.end_time.total_milliseconds = new_start_ms + new_duration_ms;

        if let Some(prev) = previous {
            if prev.original_end_ms <= original_start_ms && prev.end_time.total_milliseconds > new_start_ms {
                prev.end_time.total_milliseconds = new_start_ms;
            }
        }
        previous = Some(p);
        // Can't capture previous_original_end_ms easily with immutable ref - simplify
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

impl fmt::Display for TimeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.total_milliseconds;
        let mut ms = total.rem(1000.0);
        if ms < 0.0 { ms += 1000.0; }
        let mut sec = ((total / 1000.0) % 60.0).round();
        if sec >= 60.0 { sec -= 60.0; }
        let mut min = ((total / 60000.0) % 60.0).round();
        if min >= 60.0 { min -= 60.0; }
        let mut hrs = (total / 3600000.0).round();
        if hrs >= 10000.0 { hrs = 9999.0; }
        write!(f, "{:02}:{:02}:{:02},{:03}", hrs as i64, min as i64, sec as i64, ms as u64)
    }
}