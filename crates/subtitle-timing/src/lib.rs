//! # Subtitle timing
//!
//! Timing operations for subtitle cues, including frame-rate conversion,
//! time-code manipulation, and duration adjustment.
//!
//! ## Interface contract
//! - Provides utilities for frame-rate conversion (matching C# `SubtitleFormat.MillisecondsToFrames`)
//! - `TimeCode` arithmetic and formatting utilities
//! - Duration adjustment and gap enforcement
//! - The `seconv convert` timing transforms: whole-millisecond frame-rate
//!   conversion (C# `Subtitle.ChangeFrameRateWholeMilliseconds`), speed change
//!   (C# `Sync > Change Speed`), display-time adjustment (C#
//!   `Subtitle.AdjustDisplayTimeUsingSeconds`) and offset shifting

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

/// Frame-rate conversion that lands on whole milliseconds, matching C#
/// `Subtitle.ChangeFrameRateWholeMilliseconds`.
///
/// The start and the duration are rounded separately (half away from zero)
/// instead of scaling start and end independently, so two cues of equal
/// length stay equal after conversion (upstream issue #14056). Rounding can
/// push a clean join one millisecond past the next start; that overlap is
/// removed by clamping the previous end to the current start. Overlaps that
/// already existed in the source are left untouched.
///
/// Invalid rates (non-finite, zero or negative) or a factor that is not a
/// finite positive number leave `subtitle` unchanged; CLI callers validate
/// the flags before converting.
pub fn change_frame_rate_whole_milliseconds(
    subtitle: &mut Subtitle,
    old_frame_rate: f64,
    new_frame_rate: f64,
) {
    if subtitle.paragraphs.is_empty() {
        return;
    }

    let old = get_frame_for_calculation(old_frame_rate);
    let new = get_frame_for_calculation(new_frame_rate);
    if !old.is_finite() || !new.is_finite() || old <= 0.0 || new <= 0.0 {
        return;
    }
    let factor = old / new;
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }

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

    let mut scaled: Vec<(f64, f64)> = Vec::with_capacity(original.len());
    for &(original_start_ms, original_end_ms) in &original {
        let new_start_ms = (original_start_ms * factor).round();
        let new_duration_ms = ((original_end_ms - original_start_ms) * factor).round();
        let new_end_ms = new_start_ms + new_duration_ms;
        if !new_start_ms.is_finite() || !new_end_ms.is_finite() {
            return;
        }
        scaled.push((new_start_ms, new_end_ms));
    }

    // Clamp a rounding-induced overlap only where the source had a clean join
    // (`previous original end <= current original start`), as upstream does.
    for index in 1..original.len() {
        if original[index - 1].1 <= original[index].0 && scaled[index - 1].1 > scaled[index].0 {
            scaled[index - 1].1 = scaled[index].0;
        }
    }

    for (paragraph, (start_ms, end_ms)) in subtitle.paragraphs.iter_mut().zip(scaled) {
        paragraph.start_time.total_milliseconds = start_ms;
        paragraph.end_time.total_milliseconds = end_ms;
    }
}

/// Scale every paragraph's start and end by `100 / percent`, matching the
/// C# `seconv --change-speed` / `Sync > Change Speed` behaviour.
///
/// A percent above 100 makes cues shorter and below 100 makes them longer.
/// Each timestamp is rounded to whole milliseconds half away from zero, so
/// SubRip and friends do not truncate a fractional millisecond. A percent
/// within `0.0001` of 100, or a non-finite/non-positive percent, leaves the
/// subtitle unchanged.
pub fn change_speed_percent(subtitle: &mut Subtitle, percent: f64) {
    if !percent.is_finite() || percent <= 0.0 || (percent - 100.0).abs() <= 0.0001 {
        return;
    }
    let factor = 100.0 / percent;
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }

    let mut scaled: Vec<(f64, f64)> = Vec::with_capacity(subtitle.paragraphs.len());
    for paragraph in &subtitle.paragraphs {
        let start_ms = (paragraph.start_time.total_milliseconds * factor).round();
        let end_ms = (paragraph.end_time.total_milliseconds * factor).round();
        if !start_ms.is_finite() || !end_ms.is_finite() {
            return;
        }
        scaled.push((start_ms, end_ms));
    }

    for (paragraph, (start_ms, end_ms)) in subtitle.paragraphs.iter_mut().zip(scaled) {
        paragraph.start_time.total_milliseconds = start_ms;
        paragraph.end_time.total_milliseconds = end_ms;
    }
}

/// Limits applied by [`adjust_display_time_seconds`], mirroring the C#
/// `General` settings the display-time adjustment reads.
///
/// The defaults are the C# `GeneralSettings` defaults: minimum display 1000
/// ms, maximum display 8000 ms and 24 ms between cues. The effective minimum
/// duration is never below 100 ms, matching `Math.Max(..., 100)` upstream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayTimeLimits {
    /// Minimum cue display time in milliseconds (`SubtitleMinimumDisplayMilliseconds`).
    pub minimum_display_ms: f64,
    /// Maximum cue display time in milliseconds (`SubtitleMaximumDisplayMilliseconds`).
    pub maximum_display_ms: f64,
    /// Minimum gap before the next cue in milliseconds (`MinimumMillisecondsBetweenLines`).
    pub minimum_gap_ms: f64,
}

impl Default for DisplayTimeLimits {
    fn default() -> Self {
        Self {
            minimum_display_ms: 1000.0,
            maximum_display_ms: 8000.0,
            minimum_gap_ms: 24.0,
        }
    }
}

/// Add `seconds` to (or, when negative, remove it from) every cue's end time,
/// matching C# `Subtitle.AdjustDisplayTimeUsingSeconds(seconds, null)`.
///
/// Per cue, in the order upstream applies them:
/// 1. an end below `start + max(minimum_display_ms, 100)` is raised to that
///    minimum duration;
/// 2. an end past `next start - minimum_gap_ms` is clamped so the next cue
///    keeps its gap;
/// 3. a duration above `maximum_display_ms` is capped at that maximum;
/// 4. an adjustment that would move the end the wrong way (for example
///    extending a cue that is already longer than the maximum) is discarded.
///
/// An absolute `seconds` below 0.001 is a no-op, like upstream. Start times
/// are never changed.
pub fn adjust_display_time_seconds(
    subtitle: &mut Subtitle,
    seconds: f64,
    limits: &DisplayTimeLimits,
) {
    if !seconds.is_finite() || seconds.abs() < 0.001 {
        return;
    }
    let adjust_ms = seconds * TimeCode::BASE_UNIT;
    if !adjust_ms.is_finite() {
        return;
    }
    let min_duration = limits.minimum_display_ms.max(100.0);

    for index in 0..subtitle.paragraphs.len() {
        let next_start_ms = subtitle
            .paragraphs
            .get(index + 1)
            .map_or(f64::MAX, |next| next.start_time.total_milliseconds);
        let paragraph = &mut subtitle.paragraphs[index];
        let start_ms = paragraph.start_time.total_milliseconds;
        let old_end_ms = paragraph.end_time.total_milliseconds;
        let mut new_end_ms = old_end_ms + adjust_ms;

        // Fix too-short duration.
        if start_ms + min_duration > new_end_ms {
            new_end_ms = start_ms + min_duration;
        }
        // Keep the gap to the next cue.
        if new_end_ms > next_start_ms - limits.minimum_gap_ms {
            new_end_ms = next_start_ms - limits.minimum_gap_ms;
        }
        // Cap at the maximum duration.
        if new_end_ms - start_ms > limits.maximum_display_ms {
            new_end_ms = start_ms + limits.maximum_display_ms;
        }
        // Never move the end the wrong way.
        if (adjust_ms > 0.0 && new_end_ms < old_end_ms)
            || (adjust_ms < 0.0 && new_end_ms > old_end_ms)
        {
            continue;
        }
        paragraph.end_time.total_milliseconds = new_end_ms;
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

    #[test]
    fn whole_millisecond_frame_rate_change_rounds_start_and_duration() {
        // 25 -> 50 fps halves the frame time, like the existing conversion.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 2000.0)]);
        change_frame_rate_whole_milliseconds(&mut subtitle, 25.0, 50.0);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 500.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1000.0);

        // 25 -> 23.976 fps: equal-length cues keep equal durations and land on
        // whole milliseconds (start and duration rounded, not start and end).
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1500.0),
            paragraph(2, 1500.0, 3000.0),
        ]);
        change_frame_rate_whole_milliseconds(&mut subtitle, 25.0, 23.976);
        let first = &subtitle.paragraphs[0];
        let second = &subtitle.paragraphs[1];
        assert_eq!(first.start_time.total_milliseconds, 0.0);
        assert_eq!(first.end_time.total_milliseconds, 1564.0);
        assert_eq!(second.start_time.total_milliseconds, 1564.0);
        assert_eq!(second.end_time.total_milliseconds, 3128.0);
        assert_eq!(
            first.end_time.total_milliseconds - first.start_time.total_milliseconds,
            second.end_time.total_milliseconds - second.start_time.total_milliseconds
        );
    }

    #[test]
    fn whole_millisecond_frame_rate_change_repairs_a_rounding_overlap_on_a_clean_join() {
        // 30 -> 20 fps is a factor of 1.5. Cue 1 starts at 1 ms (rounds to 2)
        // and lasts 1 ms (rounds to 2), so its rounded end is 4 while cue 2
        // starts at 2 ms (rounds to 3). The clean join is clamped back to 3.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1.0, 2.0), paragraph(2, 2.0, 3.0)]);
        change_frame_rate_whole_milliseconds(&mut subtitle, 30.0, 20.0);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 2.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 3.0);
        assert_eq!(subtitle.paragraphs[1].start_time.total_milliseconds, 3.0);
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds, 5.0);
    }

    #[test]
    fn whole_millisecond_frame_rate_change_keeps_pre_existing_overlaps() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 2000.0),
            paragraph(2, 1000.0, 3000.0),
        ]);
        change_frame_rate_whole_milliseconds(&mut subtitle, 25.0, 50.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1000.0);
        assert_eq!(subtitle.paragraphs[1].start_time.total_milliseconds, 500.0);
    }

    #[test]
    fn whole_millisecond_frame_rate_change_ignores_invalid_rates() {
        let original = vec![paragraph(1, 1000.0, 2000.0)];
        for (old_rate, new_rate) in [
            (0.0, 25.0),
            (25.0, 0.0),
            (f64::NAN, 25.0),
            (25.0, f64::INFINITY),
            (-25.0, 50.0),
        ] {
            let mut subtitle = Subtitle::new(original.clone());
            change_frame_rate_whole_milliseconds(&mut subtitle, old_rate, new_rate);
            assert_eq!(
                subtitle.paragraphs[0].start_time.total_milliseconds, 1000.0,
                "rates {old_rate} -> {new_rate} must leave times unchanged"
            );
            assert_eq!(
                subtitle.paragraphs[0].end_time.total_milliseconds, 2000.0,
                "rates {old_rate} -> {new_rate} must leave times unchanged"
            );
        }
    }

    #[test]
    fn change_speed_scales_times_with_away_from_zero_rounding() {
        // 200% halves every time; half a millisecond rounds away from zero.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 3000.0)]);
        change_speed_percent(&mut subtitle, 200.0);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 500.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1500.0);

        let mut subtitle = Subtitle::new(vec![paragraph(1, 1.0, 3.0)]);
        change_speed_percent(&mut subtitle, 200.0);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 1.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 2.0);

        // 50% doubles every time.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 3000.0)]);
        change_speed_percent(&mut subtitle, 50.0);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 2000.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 6000.0);
    }

    #[test]
    fn change_speed_is_a_no_op_at_100_percent_or_for_invalid_values() {
        for percent in [
            100.0,
            100.00005,
            99.99995,
            0.0,
            -50.0,
            f64::NAN,
            f64::INFINITY,
        ] {
            let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.4, 2000.6)]);
            change_speed_percent(&mut subtitle, percent);
            assert_eq!(
                subtitle.paragraphs[0].start_time.total_milliseconds, 1000.4,
                "percent {percent} must not move the start"
            );
            assert_eq!(
                subtitle.paragraphs[0].end_time.total_milliseconds, 2000.6,
                "percent {percent} must not move the end"
            );
        }
    }

    #[test]
    fn adjust_display_time_extends_every_cue_end_and_keeps_starts() {
        let limits = DisplayTimeLimits::default();
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 1000.0, 2000.0),
            paragraph(2, 5000.0, 6000.0),
        ]);
        adjust_display_time_seconds(&mut subtitle, 0.5, &limits);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 1000.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 2500.0);
        assert_eq!(subtitle.paragraphs[1].start_time.total_milliseconds, 5000.0);
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds, 6500.0);
    }

    #[test]
    fn adjust_display_time_enforces_minimum_duration_and_gap_to_next_cue() {
        let limits = DisplayTimeLimits::default();

        // Extending cue 1 would cross into cue 2; it stops 24 ms before it.
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0),
            paragraph(2, 2000.0, 3000.0),
        ]);
        adjust_display_time_seconds(&mut subtitle, 2.0, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1976.0);
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds, 5000.0);

        // Shrinking cue 1 stops at the 1000 ms minimum duration.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 3000.0)]);
        adjust_display_time_seconds(&mut subtitle, -5.0, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 2000.0);
    }

    #[test]
    fn adjust_display_time_caps_at_the_maximum_duration() {
        let limits = DisplayTimeLimits::default();
        let mut subtitle = Subtitle::new(vec![paragraph(1, 0.0, 7000.0)]);
        adjust_display_time_seconds(&mut subtitle, 2.0, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 8000.0);
    }

    #[test]
    fn adjust_display_time_never_moves_a_cue_the_wrong_way() {
        let limits = DisplayTimeLimits::default();

        // Extending a cue that is already longer than the maximum would make
        // it shorter, so it stays at its original end.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 0.0, 9500.0)]);
        adjust_display_time_seconds(&mut subtitle, 0.5, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 9500.0);

        // Shrinking a cue that is already shorter than the minimum would make
        // it longer, so it stays at its original end.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 0.0, 500.0)]);
        adjust_display_time_seconds(&mut subtitle, -1.0, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 500.0);
    }

    #[test]
    fn adjust_display_time_honours_custom_limits_and_tiny_values() {
        let limits = DisplayTimeLimits {
            minimum_display_ms: 500.0,
            maximum_display_ms: 4000.0,
            minimum_gap_ms: 100.0,
        };

        // Gap 100 ms caps cue 1 at 1900 ms; cue 2 is capped at 4000 ms of
        // display time (start 2000 + 4000 = 6000).
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0),
            paragraph(2, 2000.0, 3000.0),
        ]);
        adjust_display_time_seconds(&mut subtitle, 4.0, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1900.0);
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds, 6000.0);

        // A 50 ms minimum is raised to the 100 ms floor upstream enforces.
        let tiny_minimum = DisplayTimeLimits {
            minimum_display_ms: 50.0,
            ..DisplayTimeLimits::default()
        };
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 1200.0)]);
        adjust_display_time_seconds(&mut subtitle, -1.0, &tiny_minimum);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1100.0);

        // Below the 0.001 s threshold nothing happens.
        let mut subtitle = Subtitle::new(vec![paragraph(1, 1000.0, 2000.0)]);
        adjust_display_time_seconds(&mut subtitle, 0.0009, &limits);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 2000.0);
    }
}
