//! Shared clock helpers for the line-oriented text formats ported in this wave.
//!
//! The C# readers use `SubtitleFormat.DecodeTimeCodeFramesFourParts` (or the
//! equivalent four-field split) and write with either
//! `MillisecondsToFramesMaxFrameRate` or `TimeCode.ToHHMMSSFF`. Keeping those
//! two conversions in one place avoids eight subtly different copies.

use core::{Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::text::{DEFAULT_FRAME_RATE, frames_to_milliseconds_max_999_at, strip_html_tags};

/// Parse a four-field clock (`h:mm:ss:ff` or `hh:mm:ss:ff`) at the default
/// 23.976 grid. The hour field may be one or more digits, matching the C#
/// `^\d+:\d\d:\d\d:\d\d$` detectors.
pub(crate) fn parse_clock(text: &str) -> Option<TimeCode> {
    let fields: Vec<&str> = text.split(':').collect();
    if fields.len() != 4 {
        return None;
    }
    let hours = parse_uint(fields[0], 1)?;
    let minutes = parse_uint(fields[1], 2)?;
    let seconds = parse_uint(fields[2], 2)?;
    let frames = parse_uint(fields[3], 2)?;
    if minutes > 59 || seconds > 59 {
        return None;
    }
    let whole = hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0;
    let milliseconds = whole + frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    if !milliseconds.is_finite()
        || milliseconds < 0.0
        || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
    {
        return None;
    }
    Some(TimeCode::new(milliseconds))
}

fn parse_uint(text: &str, min_digits: usize) -> Option<i64> {
    if text.len() < min_digits || text.len() > 18 || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    text.parse().ok()
}

/// C# `MillisecondsToFramesMaxFrameRate` clock: `hh:mm:ss:ff`, with a frame
/// count that is clamped rather than carried into the next second.
pub(crate) fn encode_clock(time: TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(&time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// The Time Codes Only 2 variant, whose C# encoder writes hours unpadded.
pub(crate) fn encode_clock_unpadded_hours(time: TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(&time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// C# `TimeCode.ToHHMMSSFF`: rounds against the nominal 23.976 rate and
/// carries a frame count that reaches the frame rate into the next second.
pub(crate) fn encode_clock_carried(time: TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(&time);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3_600 + minutes * 60 + seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}:00",
            total_seconds / 3_600,
            total_seconds / 60 % 60,
            total_seconds % 60
        );
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// C# `HtmlUtil.RemoveHtmlTags(text, true)` as the internal text is stored:
/// HTML-style tags are removed, SSA override blocks are removed too.
pub(crate) fn visible_text(text: &str) -> String {
    let plain = strip_html_tags(text);
    crate::text::remove_ssa_tags(&plain, true, true)
}

/// Renumber the paragraphs in place, as C# `subtitle.Renumber()` does.
pub(crate) fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}
