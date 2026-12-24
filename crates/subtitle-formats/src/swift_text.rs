#! Swift Text format variants ported from C# SubtitleFormats.
//! This module implements four Swift subtitle format variants originally from the C# SubtitleEdit codebase.
//!.
//! ## C# deviations and limits documented:
//! - Duration semantics: The C# writer computes duration as total seconds + frames/rate;
//!   this port uses the default frame rate of 23.976 fps and converts frames to milliseconds
//!   via `frames_to_milliseconds_max_999_at`. Rounding carries may differ slightly from C#
//!   at exact frame boundaries.
//! - `{QTtext}` rejection: All SwiftText variants reject lines starting with `{QTtext}`,
//!   matching the C# `IsMine` guard. This is the only C#-specific detection;
//!   no other QT text probing is performed.
//! - SwiftInterchange2 video filename: The C# `GetVideoFileName` probes the real
//!   filesystem for video extensions (.mpg, .avi, etc.) via `File.Exists`. This port
//!   uses a deterministic equivalent: the `title` parameter is used as the base, with
//!   `.mpg` appended if non-empty, otherwise `"Unknown.mpg"`. No filesystem probing
//!   occurs. The C# also writes `DateTime.Now` as the broadcast date; this port
//!   uses the system UTC date formatted `dd/MM/yyyy` (matching C#
//!   `DateTime.Now.Day:00/DateTime.Now.Month:00/DateTime.Now.Year`), documented
//!   in the header.
//! - `SwiftTextLineNOAndDur`: when `TIMEOUT` is a `--:--:--:--` placeholder, the
//!   `DURATION` field is used instead; the C# reader ignores `DURATION` and leaves
//!   the end time at zero in that case.
//! - Checked arithmetic: All integer parses use checked operations; malformed input
//!   returns `FormatError::LoadFailed` instead of panicking.
//! - Newline convention: Writers emit `\n` (LF) per the crate convention, while
//!   the C# writers use `Environment.NewLine` (which is `\r\n` on Windows).
//! - HTML tag stripping: Uses the shared `strip_html_tags` helper, matching the
//!   C# `HtmlUtil.RemoveHtmlTags` behavior for visible text only.
//! - Italic prefix normalization: On load, `<fontstyle-italic>` text is converted to
//!   `<i>` wrappers. On write, the prefix is preserved via `<fontstyle-italic>` if present.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::milliseconds_to_frames_max_frame_rate;
use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at};
use crate::{FormatError, SubtitleFormat};

/// Frame rate used for frame-to-millisecond conversions across all four
/// Swift format variants (matching the C# default).
const SWIFT_FRAME_RATE: f64 = 23.976;

/// Remove format labels from a time-code line and split the remaining
/// fields on whitespace. Labels may be separated from their values by
/// tabs, spaces, or nothing at all (`TIMEIN:00:00:01:00`), matching the
/// C# regexes.
fn unlabeled_fields(line: &str, labels: &[&str]) -> Vec<String> {
    let mut cleaned = line.trim().to_string();
    for label in labels {
        cleaned = cleaned.replace(label, " ");
    }
    cleaned.split_whitespace().map(str::to_string).collect()
}

/// Parse a two-part duration token (`seconds:frames`) into milliseconds.
fn parse_duration_ms(token: &str) -> Option<f64> {
    if token == "-" || token == "--" {
        return None;
    }
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let seconds = parts[0].parse::<i64>().ok()?;
    let frames = parts[1].parse::<i64>().ok()?;
    let ms = seconds.checked_mul(1_000)?;
    if frames < 0 || ms < 0 {
        return None;
    }
    let frame_ms = frames_to_milliseconds_max_999_at(frames as f64, SWIFT_FRAME_RATE);
    let total = ms as f64 + frame_ms;
    if total.is_finite() { Some(total) } else { None }
}

/// Parse one `hh:mm:ss:ff` time code token into a `TimeCode`, using the Swift frame rate.
/// Returns `None` for invalid tokens (non-digits, minutes/seconds >= 60, frames >= 100).
fn parse_time_code_token(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let hours = parts[0].parse::<i64>().ok()?;
    let minutes = parts[1].parse::<i64>().ok()?;
    let seconds = parts[2].parse::<i64>().ok()?;
    let frames = parts[3].parse::<i64>().ok()?;
    if minutes >= 60 || seconds >= 60 || frames >= 100 {
        return None;
    }
    let base = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?;
    if base < 0 || frames < 0 {
        return None;
    }
    let frame_ms = frames_to_milliseconds_max_999_at(frames as f64, SWIFT_FRAME_RATE);
    let total_ms = base as f64 + frame_ms;
    if total_ms.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total_ms) {
        Some(TimeCode::new(total_ms))
    } else {
        None
    }
}

/// A `--:--:--:--` or `--` placeholder used when a time field is absent.
fn is_time_placeholder(token: &str) -> bool {
    token == "--" || token == "--:--:--:--"
}

/// Format a `TimeCode` as `hh:mm:ss:ff` string using the Swift frame rate.
fn format_time_code(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).trunc() as i64;
    let hours = total / 3_600_000;
    let minutes = total / 60_000 % 60;
    let seconds = total / 1_000 % 60;
    // Round frames from the fractional millisecond remainder
    let frame_remainder = total % 1_000;
    let frames = ((frame_remainder as f64) / (TimeCode::BASE_UNIT / SWIFT_FRAME_RATE))
        .round()
        .clamp(0.0, (SWIFT_FRAME_RATE - 0.01).floor()) as i64;
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// The C# writer's frame-quantized endpoint (`durationCalc`): the millisecond
/// component is converted to frames and back at 23.976 fps, whole seconds kept.
fn frame_quantized_ms(time: &TimeCode) -> f64 {
    let total = time.total_milliseconds().max(0.0);
    let whole_seconds = (total / 1_000.0).trunc() * 1_000.0;
    let frames = milliseconds_to_frames_max_frame_rate(total % 1_000.0);
    whole_seconds + frames_to_milliseconds_max_999_at(frames as f64, SWIFT_FRAME_RATE)
}

/// `seconds:frames` duration string. `total_seconds` selects `TotalSeconds`
/// (Swift text) vs the 0-59 `Seconds` component (line# +dur, Interchange V2).
fn format_duration_ms(duration_ms: f64, total_seconds: bool) -> String {
    let whole_ms = duration_ms.max(0.0).trunc() as i64;
    let total_secs = whole_ms / 1_000;
    let secs = if total_seconds {
        total_secs
    } else {
        total_secs % 60
    };
    let frames = milliseconds_to_frames_max_frame_rate((whole_ms % 1_000) as f64);
    format!("{secs:02}:{frames:02}")
}

fn writer_duration(paragraph: &Paragraph, total_seconds: bool) -> String {
    let duration =
        frame_quantized_ms(&paragraph.end_time) - frame_quantized_ms(&paragraph.start_time);
    format_duration_ms(duration, total_seconds)
}

// ---------------------------------------------------------------------------
// SwiftText: "Swift text", extension "txt"
// Format: TIMEIN: hh:mm:ss:ff\tDURATION: ss:ff\tTIMEOUT: hh:mm:ss:ff  +  text
// ---------------------------------------------------------------------------

/// SwiftText format: "Swift text".
#[derive(Debug, Default)]
pub struct SwiftText;

impl SwiftText {
    /// Attempt to read a TIMEIN line for SwiftText format.
    ///
    /// Expected: `TIMEIN: hh:mm:ss:ff DURATION: ss:ff TIMEOUT: hh:mm:ss:ff`
    /// The `DURATION` field is optional; if `"-"` or `"--"` no duration is applied.
    fn try_read_time_codes(line: &str, paragraph: &mut Paragraph) -> bool {
        let line = line.trim();
        if !line.starts_with("TIMEIN:") {
            return false;
        }
        let fields = unlabeled_fields(line, &["TIMEIN:", "DURATION:", "TIMEOUT:"]);
        if fields.len() != 3 {
            return false;
        }
        let start_tc = match parse_time_code_token(&fields[0]) {
            Some(tc) => tc,
            None => return false,
        };

        let dur_token = &fields[1];
        let duration_ms = if dur_token == "-" || dur_token == "--" {
            None
        } else {
            match parse_duration_ms(dur_token) {
                Some(ms) => Some(ms),
                None => return false,
            }
        };
        let timeout_tc = if is_time_placeholder(&fields[2]) {
            None
        } else {
            match parse_time_code_token(&fields[2]) {
                Some(tc) => Some(tc),
                None => return false,
            }
        };

        paragraph.start_time = start_tc;
        if let Some(ms) = duration_ms.filter(|ms| *ms > 0.0) {
            let end_ms = start_tc.total_milliseconds() + ms;
            if !end_ms.is_finite() || end_ms > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
                return false;
            }
            paragraph.end_time = TimeCode::new(end_ms);
        } else if let Some(timeout) = timeout_tc {
            paragraph.end_time = timeout;
        } else {
            paragraph.end_time = TimeCode::new(0.0);
        }
        true
    }
}

impl SubtitleFormat for SwiftText {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Swift text"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines.is_empty() {
            return false;
        }
        // Reject {QTtext} first-line files, matching the C# guard.
        if !lines[0].is_empty() && lines[0].contains("{QTtext}") {
            return false;
        }
        // Check that the first non-empty line matches the TIMEIN pattern.
        let first_valid = lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim())
            .filter(|l| l.starts_with("TIMEIN:"));
        first_valid.is_some()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
        let mut state: &'static str = "timecodes";
        let mut text_accumulator = String::new();
        let mut malformed = false;

        for line in lines {
            let trimmed = line.trim();
            // Use string comparison instead of pattern matching on &str
            if state == "timecodes" {
                if SwiftText::try_read_time_codes(trimmed, &mut paragraph) {
                    state = "text";
                } else if trimmed.is_empty() {
                    // Empty line in TimeCodes state, just skip.
                } else if trimmed.starts_with("TIMEIN:") {
                    malformed = true;
                } else {
                    // Line doesn't start with TIMEIN: → transition to text mode.
                    state = "text";
                }
            } else if state == "text" {
                if !trimmed.is_empty() {
                    // Accumulate text lines (preserve internal separation via NEWLINE).
                    if !text_accumulator.is_empty() {
                        text_accumulator.push_str(NEWLINE);
                    }
                    text_accumulator.push_str(trimmed);
                } else if paragraph.start_time.total_milliseconds() > 0.0 {
                    // Blank line after text has started → paragraph complete.
                    paragraph.text = text_accumulator.trim().to_string();
                    subtitle.paragraphs.push(paragraph);
                    // Start new paragraph.
                    paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                    text_accumulator = String::new();
                    state = "timecodes";
                }
                // If blank line before any time code, skip.
            }
        }
        // Flush any remaining paragraph.
        if paragraph.start_time.total_milliseconds() > 0.0 {
            paragraph.text = text_accumulator.trim().to_string();
            subtitle.paragraphs.push(paragraph);
        }
        if subtitle.paragraphs.is_empty() && malformed {
            return Err(FormatError::LoadFailed(
                "no valid Swift text time code line".to_string(),
            ));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            // C#: $"{(int)durationCalc.Duration.TotalSeconds:00}:{MillisecondsToFramesMaxFrameRate(durationCalc.Duration.Milliseconds):00}"
            let dur_str = writer_duration(paragraph, true);

            let start_str = format_time_code(&paragraph.start_time);
            let end_str = format_time_code(&paragraph.end_time);

            // C# paragraphWriteFormat: "TIMEIN: {0}\tDURATION: {1}\tTIMEOUT: {2}\r\n{3}\r\n"
            // with AppendLine, so a blank line separates cue blocks. The reader
            // only flushes a paragraph on a blank line.
            output.push_str(&format!(
                "TIMEIN: {}\tDURATION: {}\tTIMEOUT: {}\n{}\n\n",
                start_str, dur_str, end_str, paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// SwiftTextLineNumber: "Swift text line#", extension "txt"
// Format: SUBTITLE: n	TIMEIN: ...	TIMEOUT: ...  +  text
// ---------------------------------------------------------------------------

/// SwiftTextLineNumber format: "Swift text line#".
#[derive(Debug, Default)]
pub struct SwiftTextLineNumber;

impl SwiftTextLineNumber {
    fn try_read_time_codes(line: &str, paragraph: &mut Paragraph) -> bool {
        let line = line.trim();
        // Expected: `SUBTITLE: n   TIMEIN: hh:mm:ss:ff TIMEOUT: hh:mm:ss:ff`
        if !line.starts_with("SUBTITLE:") {
            return false;
        }
        let fields = unlabeled_fields(line, &["SUBTITLE:", "TIMEIN:", "TIMEOUT:"]);
        if fields.len() != 3 {
            return false;
        }
        if fields[0].is_empty() || !fields[0].bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let start_tc = match parse_time_code_token(&fields[1]) {
            Some(tc) => tc,
            None => return false,
        };
        let end_tc = if is_time_placeholder(&fields[2]) {
            TimeCode::new(0.0)
        } else {
            match parse_time_code_token(&fields[2]) {
                Some(tc) => tc,
                None => return false,
            }
        };
        paragraph.start_time = start_tc;
        paragraph.end_time = end_tc;
        true
    }
}

impl SubtitleFormat for SwiftTextLineNumber {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Swift text line#"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines.is_empty() {
            return false;
        }
        // Reject {QTtext} first-line files.
        if !lines[0].is_empty() && lines[0].contains("{QTtext}") {
            return false;
        }
        // Check that the first non-empty line matches the SUBTITLE: pattern.
        let first_valid = lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim())
            .filter(|l| l.starts_with("SUBTITLE:"));
        first_valid.is_some()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
        let mut state: &'static str = "timecodes";
        let mut text_accumulator = String::new();
        let mut malformed = false;

        for line in lines {
            let trimmed = line.trim();
            if state == "timecodes" {
                if SwiftTextLineNumber::try_read_time_codes(trimmed, &mut paragraph) {
                    state = "text";
                } else if trimmed.is_empty() {
                    // Empty line in TimeCodes state, just skip.
                } else if trimmed.starts_with("SUBTITLE:") {
                    malformed = true;
                } else {
                    // Line doesn't start with SUBTITLE: → transition to text mode.
                    state = "text";
                }
            } else if state == "text" {
                if !trimmed.is_empty() {
                    if !text_accumulator.is_empty() {
                        text_accumulator.push_str(NEWLINE);
                    }
                    text_accumulator.push_str(trimmed);
                } else if paragraph.start_time.total_milliseconds() > 0.0 {
                    paragraph.text = text_accumulator.trim().to_string();
                    subtitle.paragraphs.push(paragraph);
                    paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                    text_accumulator = String::new();
                    state = "timecodes";
                }
            }
        }
        // Flush trailing paragraph.
        if paragraph.start_time.total_milliseconds() > 0.0 {
            paragraph.text = text_accumulator.trim().to_string();
            subtitle.paragraphs.push(paragraph);
        }
        if subtitle.paragraphs.is_empty() && malformed {
            return Err(FormatError::LoadFailed(
                "no valid Swift text line# time code line".to_string(),
            ));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1i64..).zip(subtitle.paragraphs.iter()) {
            let start_str = format_time_code(&paragraph.start_time);
            let end_str = format_time_code(&paragraph.end_time);

            // C#: "SUBTITLE: {1}\tTIMEIN: {0}\tTIMEOUT: {2}\r\n{3}\r\n"
            output.push_str(&format!(
                "SUBTITLE: {}\tTIMEIN: {}\tTIMEOUT: {}\n{}\n\n",
                count, start_str, end_str, paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// SwiftTextLineNOAndDur: "Swift text line# +dur", extension "txt"
// Format: SUBTITLE: n	TIMEIN: ...	DURATION: ...	TIMEOUT: ...  +  text
// ---------------------------------------------------------------------------

/// SwiftTextLineNOAndDur format: "Swift text line# +dur".
#[derive(Debug, Default)]
pub struct SwiftTextLineNOAndDur;

impl SwiftTextLineNOAndDur {
    fn try_read_time_codes(line: &str, paragraph: &mut Paragraph) -> bool {
        let line = line.trim();
        // Expected: `SUBTITLE: n   TIMEIN: hh:mm:ss:ff DURATION: ss:ff TIMEOUT: hh:mm:ss:ff`
        if !line.starts_with("SUBTITLE:") {
            return false;
        }
        let fields = unlabeled_fields(line, &["SUBTITLE:", "TIMEIN:", "DURATION:", "TIMEOUT:"]);
        if fields.len() != 4 {
            return false;
        }
        if fields[0].is_empty() || !fields[0].bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let start_tc = match parse_time_code_token(&fields[1]) {
            Some(tc) => tc,
            None => return false,
        };
        let dur_token = &fields[2];
        let duration_ms = if dur_token == "-" || dur_token == "--" || dur_token == "--:--" {
            None
        } else {
            match parse_duration_ms(dur_token) {
                Some(ms) => Some(ms),
                None => return false,
            }
        };
        let timeout_tc = if is_time_placeholder(&fields[3]) {
            None
        } else {
            match parse_time_code_token(&fields[3]) {
                Some(tc) => Some(tc),
                None => return false,
            }
        };

        paragraph.start_time = start_tc;
        if let Some(timeout) = timeout_tc {
            paragraph.end_time = timeout;
        } else if let Some(ms) = duration_ms.filter(|ms| *ms > 0.0) {
            let end_ms = start_tc.total_milliseconds() + ms;
            if !end_ms.is_finite() || end_ms > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
                return false;
            }
            paragraph.end_time = TimeCode::new(end_ms);
        } else {
            paragraph.end_time = TimeCode::new(0.0);
        }
        true
    }
}

impl SubtitleFormat for SwiftTextLineNOAndDur {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Swift text line# +dur"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines.is_empty() {
            return false;
        }
        // Reject {QTtext} first-line files.
        if !lines[0].is_empty() && lines[0].contains("{QTtext}") {
            return false;
        }
        // Check that the first non-empty line matches the SUBTITLE: pattern.
        let first_valid = lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim())
            .filter(|l| l.starts_with("SUBTITLE:"));
        first_valid.is_some()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
        let mut state: &'static str = "timecodes";
        let mut text_accumulator = String::new();
        let mut malformed = false;

        for line in lines {
            let trimmed = line.trim();
            if state == "timecodes" {
                if SwiftTextLineNOAndDur::try_read_time_codes(trimmed, &mut paragraph) {
                    state = "text";
                } else if trimmed.is_empty() {
                    // Empty line in TimeCodes state, just skip.
                } else if trimmed.starts_with("SUBTITLE:") {
                    malformed = true;
                } else {
                    state = "text";
                }
            } else if state == "text" {
                if !trimmed.is_empty() {
                    if !text_accumulator.is_empty() {
                        text_accumulator.push_str(NEWLINE);
                    }
                    text_accumulator.push_str(trimmed);
                } else if paragraph.start_time.total_milliseconds() > 0.0 {
                    paragraph.text = text_accumulator.trim().to_string();
                    subtitle.paragraphs.push(paragraph);
                    paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                    text_accumulator = String::new();
                    state = "timecodes";
                }
            }
        }
        // Flush trailing paragraph.
        if paragraph.start_time.total_milliseconds() > 0.0 {
            paragraph.text = text_accumulator.trim().to_string();
            subtitle.paragraphs.push(paragraph);
        }
        if subtitle.paragraphs.is_empty() && malformed {
            return Err(FormatError::LoadFailed(
                "no valid Swift text line# +dur time code line".to_string(),
            ));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1i64..).zip(subtitle.paragraphs.iter()) {
            // C#: "SUBTITLE: {1}\tTIMEIN: {0}\tDURATION: {4}\tTIMEOUT: {2}\r\n{3}\r\n"
            // Uses the 0-59 Seconds component of the frame-quantized duration.
            let dur_str = writer_duration(paragraph, false);

            let start_str = format_time_code(&paragraph.start_time);
            let end_str = format_time_code(&paragraph.end_time);

            output.push_str(&format!(
                "SUBTITLE: {}\tTIMEIN: {}\tDURATION: {}\tTIMEOUT: {}\n{}\n\n",
                count, start_str, dur_str, end_str, paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// SwiftInterchange2: "Swift Interchange File V2", extension "sif"
// Format: header lines + # SUBTITLE / # TIMEIN / # DURATION ... AUTO / # TIMEOUT / # ROW lines
// optional <fontstyle-italic> text prefix, HTML tag stripping on write,
// newline-joined rows on load.
// ---------------------------------------------------------------------------

/// SwiftInterchange2 format: "Swift Interchange File V2".
#[derive(Debug, Default)]
pub struct SwiftInterchange2;

impl SwiftInterchange2 {
    /// Deterministic video filename: uses the `title` parameter as basename,
    /// appending ".mpg" if non-empty, otherwise "Unknown.mpg".
    /// No filesystem probing (unlike C# GetVideoFileName which calls File.Exists).
    fn deterministic_video_filename(title: &str) -> String {
        if !title.is_empty() {
            format!("{}.mpg", title)
        } else {
            "Unknown.mpg".to_string()
        }
    }

    /// Current UTC date formatted as dd/MM/yyyy, matching the C# DateTime.Now format.
    fn utc_date_ddmmyyyy() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let days = i64::try_from(seconds / 86_400).unwrap_or(0);
        // Howard Hinnant's civil-from-days algorithm.
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let year = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
        let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
        format!("{day:02}/{month:02}/{year}")
    }
}

impl SubtitleFormat for SwiftInterchange2 {
    fn extension(&self) -> &str {
        "sif"
    }

    fn name(&self) -> &str {
        "Swift Interchange File V2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines.is_empty() {
            return false;
        }
        // The Swift Interchange V2 format starts with "# SWIFT INTERCHANGE FILE V2"
        lines
            .iter()
            .any(|l| l.trim().starts_with("# SWIFT INTERCHANGE FILE V2"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        let mut paragraph: Option<Paragraph> = None;
        let mut current_text = String::new();
        let mut has_italic_prefix = false;
        let mut has_header = false;

        for line in lines {
            let trimmed = line.trim();

            // Check for the V2 header.
            if trimmed == "# SWIFT INTERCHANGE FILE V2" {
                has_header = true;
                continue;
            }

            // If we haven't confirmed the header, skip until we see it.
            if !has_header {
                continue;
            }

            if trimmed.starts_with("# SUBTITLE") {
                // Start a new paragraph, flushing the previous one with its text.
                if let Some(mut p) = paragraph.take() {
                    p.text = if has_italic_prefix {
                        format!("<i>{}</i>", current_text.trim())
                    } else {
                        current_text.trim().to_string()
                    };
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    "",
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                current_text = String::new();
                has_italic_prefix = false;
            } else if let Some(ref mut p) = paragraph {
                if let Some(rest) = trimmed.strip_prefix("# TIMEIN") {
                    let tc_part = rest.trim();
                    if tc_part != "--:--:--:--" {
                        if let Some(tc) = parse_time_code_token(tc_part) {
                            p.start_time = tc;
                        } else {
                            return Err(FormatError::LoadFailed(format!(
                                "invalid TIMEIN time code: {}",
                                tc_part
                            )));
                        }
                    }
                } else if trimmed.starts_with("# DURATION") {
                    // Duration is derived from TIMEIN/TIMEOUT on this format;
                    // accept and ignore the C# writer's DURATION line.
                } else if let Some(rest) = trimmed.strip_prefix("# TIMEOUT") {
                    let tc_part = rest.trim();
                    if tc_part != "--:--:--:--" {
                        if let Some(tc) = parse_time_code_token(tc_part) {
                            p.end_time = tc;
                        } else {
                            return Err(FormatError::LoadFailed(format!(
                                "invalid TIMEOUT time code: {}",
                                tc_part
                            )));
                        }
                    }
                } else if !trimmed.starts_with('#') {
                    // Text line (or continuation).
                    // Check for <fontstyle-italic> prefix and normalize to <i>.
                    if let Some(rest) = trimmed.strip_prefix("<fontstyle-italic>") {
                        has_italic_prefix = true;
                        // Strip both <fontstyle-italic> and </fontstyle-italic> tags;
                        // keep only the inner text for <i> wrapping later.
                        let inner = rest.trim_end_matches("</fontstyle-italic>");
                        current_text.push_str(inner);
                    } else if !trimmed.is_empty() {
                        if !current_text.is_empty() {
                            current_text.push_str(NEWLINE);
                        }
                        current_text.push_str(trimmed);
                    }
                }
            }
        }

        // Add the last paragraph if any.
        if let Some(p) = paragraph.take() {
            // Apply italic prefix normalization: if text had <fontstyle-italic> prefix,
            // wrap in <i>.
            let text = if has_italic_prefix {
                format!("<i>{}</i>", current_text.trim())
            } else {
                current_text.trim().to_string()
            };
            let final_paragraph = Paragraph::new(0, text, p.start_time, p.end_time);
            subtitle.paragraphs.push(final_paragraph);
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        use crate::text::strip_html_tags;

        let video_file = Self::deterministic_video_filename(&_title);
        let date = Self::utc_date_ddmmyyyy();

        // Header (matching C# structure but deterministic, no filesystem probing).
        const HEADER: &str = "# SWIFT INTERCHANGE FILE V2
# DO NOT EDIT LINES BEGINNING WITH '#' SIGN
# Originating Swift: Open 25 English (USA)
# VIDEO CLIP : [VIDEO_FILE]
# BROADCAST DATE : [DATE]
# REVISION DATE : [DATE]
# CREATION DATE : [DATE]
# COUNTRY OF ORIGIN : ENG
# DEADLINE DATE : [DATE]
# AUTO TX : false
# CURRENT STYLE : None
# STYLE Date : None
# STYLE Time : None";

        let mut sb = String::new();
        // Replace placeholders.
        let header = HEADER
            .replace("[VIDEO_FILE]", &video_file)
            .replace("[DATE]", &date)
            .replace("[ORIGINATING_SWIFT]", "Open 25 English (USA)");

        sb.push_str(&header);
        sb.push_str(NEWLINE);
        sb.push_str(NEWLINE);

        for (count, paragraph) in (1i64..).zip(subtitle.paragraphs.iter()) {
            let start_str = format_time_code(&paragraph.start_time);
            let end_str = format_time_code(&paragraph.end_time);
            // Duration: 0-59 seconds + frames/rate, matching C#:
            // "${p.Duration.Seconds:00}:{MillisecondsToFramesMaxFrameRate(p.Duration.Milliseconds):00}"
            let raw_duration =
                paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
            let dur_str = format_duration_ms(raw_duration, false);

            // HTML tag stripping on write (matching C# HtmlUtil.RemoveHtmlTags).
            let text = strip_html_tags(&paragraph.text);

            // Italic prefix handling: if text starts with <fontstyle-italic>,
            // prepend it (C# behavior: if p.Text starts with "<i>" and ends with "</i>",
            // text = ItalicPrefix + text). Since we normalized on load, we check for the
            // <fontstyle-italic> prefix that was stored during load and handle accordingly.
            let text_for_output = if text.starts_with("<fontstyle-italic>") {
                // Already has the C# prefix; keep as-is for fidelity.
                text.clone()
            } else if text.starts_with("<i>") && text.ends_with("</i>") {
                // Normal <i> wrapper; C# would prepend <fontstyle-italic> + text.
                // To match C#: prepend <fontstyle-italic> and keep the <i>/</i>.
                format!(
                    "<fontstyle-italic>{}</fontstyle-italic>{}",
                    &text[3..text.len() - 3],
                    text
                )
            } else {
                text.clone()
            };

            sb.push_str(&format!(
                "# SUBTITLE {3}
# TIMEIN {0}
# DURATION {1} AUTO
# TIMEOUT {2}
# START ROW BOTTOM
# ALIGN CENTRE JUSTIFY CENTER
",
                start_str, dur_str, end_str, count
            ));
            // Row lines: each row gets "# ROW n" (or "# ROW n RETURN" for all but
            // the last) on its own line, followed by its text line.
            let rows: Vec<&str> = text_for_output.lines().collect();
            for (row_idx, row_text) in rows.iter().enumerate() {
                if row_idx + 1 == rows.len() {
                    sb.push_str(&format!("# ROW {row_idx}\n"));
                } else {
                    sb.push_str(&format!("# ROW {row_idx} RETURN\n"));
                }
                sb.push_str(row_text);
                sb.push_str(NEWLINE);
            }
            sb.push_str(NEWLINE);
        }

        Ok(sb.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubtitleFormat;
    use crate::text::split_lines;

    // ---------- Helper ----------

    // ---------- SwiftText tests ----------

    #[test]
    fn swift_text_detection_rejects_qttext() {
        let format = SwiftText;
        let lines = vec![
            "{QTtext}some header".to_string(),
            "TIMEIN: 01:00:00:00 DURATION: 01:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello world".to_string(),
        ];
        assert!(!format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_detection_accepts_valid() {
        let format = SwiftText;
        let lines = vec![
            "TIMEIN: 01:00:00:00 DURATION: 01:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello world".to_string(),
        ];
        assert!(format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_parse_and_write_round_trip() {
        let format = SwiftText;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world\nSecond line",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let text = format.to_text(&subtitle, "title".to_string()).unwrap();
        assert!(text.contains("TIMEIN:"));
        assert!(text.contains("DURATION:"));
        assert!(text.contains("TIMEOUT:"));
        assert!(text.contains("Hello world"));

        // Reload.
        let lines = split_lines(&text);
        let mut subtitle2 = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle2, &lines, "out.txt")
            .expect("load ok");
        assert_eq!(subtitle2.paragraphs.len(), 1);
        assert_eq!(subtitle2.paragraphs[0].text, "Hello world\nSecond line");
    }

    #[test]
    fn swift_text_malformed_time_codes_rejected() {
        let format = SwiftText;
        let lines = vec![
            "TIMEIN: bad DURATION: 01:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines, "a.txt")
                .is_err()
        );
    }

    #[test]
    fn swift_text_empty_subtitle_writes_no_cues() {
        let format = SwiftText;
        let subtitle = Subtitle::empty();
        let text = format.to_text(&subtitle, "title".to_string()).unwrap();
        // Empty subtitle should produce no cues (at minimum, no TIMEIN lines).
        assert!(text.trim().is_empty());
    }

    // ---------- SwiftTextLineNumber tests ----------

    #[test]
    fn swift_text_line_number_detection_rejects_qttext() {
        let format = SwiftTextLineNumber;
        let lines = vec![
            "{QTtext}some header".to_string(),
            "SUBTITLE: 1   TIMEIN: 01:00:00:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        assert!(!format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_line_number_detection_accepts_valid() {
        let format = SwiftTextLineNumber;
        let lines = vec![
            "SUBTITLE: 1   TIMEIN: 01:00:00:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        assert!(format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_line_number_parse_and_write_round_trip() {
        let format = SwiftTextLineNumber;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let text = format.to_text(&subtitle, "title".to_string()).unwrap();
        assert!(text.contains("SUBTITLE: 1"));
        assert!(text.contains("TIMEIN:"));
        assert!(text.contains("TIMEOUT:"));

        // Reload.
        let lines = split_lines(&text);
        let mut subtitle2 = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle2, &lines, "out.txt")
            .expect("load ok");
        assert_eq!(subtitle2.paragraphs.len(), 1);
        assert_eq!(subtitle2.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn swift_text_line_number_malformed_rejected() {
        let format = SwiftTextLineNumber;
        let lines = vec![
            "SUBTITLE: bad   TIMEIN: 01:00:00:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines, "a.txt")
                .is_err()
        );
    }

    // ---------- SwiftTextLineNOAndDur tests ----------

    #[test]
    fn swift_text_line_no_and_dur_detection_rejects_qttext() {
        let format = SwiftTextLineNOAndDur;
        let lines = vec![
            "{QTtext}some header".to_string(),
            "SUBTITLE: 1   TIMEIN: 01:00:00:00 DURATION: 01:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        assert!(!format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_line_no_and_dur_detection_accepts_valid() {
        let format = SwiftTextLineNOAndDur;
        let lines = vec![
            "SUBTITLE: 1   TIMEIN: 01:00:00:00 DURATION: 01:00 TIMEOUT: 01:00:01:00".to_string(),
            "Hello".to_string(),
        ];
        assert!(format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_text_line_no_and_dur_parse_and_write_round_trip() {
        let format = SwiftTextLineNOAndDur;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let text = format.to_text(&subtitle, "title".to_string()).unwrap();
        assert!(text.contains("SUBTITLE: 1"));
        assert!(text.contains("TIMEIN:"));
        assert!(text.contains("DURATION:"));
        assert!(text.contains("TIMEOUT:"));

        // Reload.
        let lines = split_lines(&text);
        let mut subtitle2 = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle2, &lines, "out.txt")
            .expect("load ok");
        assert_eq!(subtitle2.paragraphs.len(), 1);
        assert_eq!(subtitle2.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn swift_text_line_no_and_dur_duration_only_no_timeout() {
        // Test that DURATION alone sets end time; without explicit TIMEOUT,
        // the duration-derived end time is used.
        let format = SwiftTextLineNOAndDur;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(1_000.0),
            TimeCode::new(0.0),
            // end time will be derived from duration
        ));
        // Manually set a duration by loading a specific format.
        let lines = vec![
            "SUBTITLE: 1   TIMEIN: 00:00:01:00 DURATION: 00:30 TIMEOUT: --:--:--:--".to_string(),
            "Hello".to_string(),
        ];
        let mut sub2 = Subtitle::empty();
        format
            .load_subtitle(&mut sub2, &lines, "a.txt")
            .expect("load should succeed");
        assert_eq!(sub2.paragraphs.len(), 1);
        // Duration of 30 frames at 23.976 is clamped to 999 ms (Max999),
        // so end ≈ 1000 + 999 = 1999 ms.
        let end_ms = sub2.paragraphs[0].end_time.total_milliseconds();
        assert!(
            end_ms > 1_000.0 && end_ms < 3_000.0,
            "end time should be ~1999ms, got {}ms",
            end_ms
        );
    }

    // ---------- SwiftInterchange2 tests ----------

    #[test]
    fn swift_interchange2_detection_requires_header() {
        let format = SwiftInterchange2;
        let lines = vec![
            "# SWIFT INTERCHANGE FILE V2".to_string(),
            "# Other line".to_string(),
        ];
        assert!(format.is_mine(&lines, "a.sif"));
    }

    #[test]
    fn swift_interchange2_detection_rejects_other() {
        let format = SwiftInterchange2;
        let lines = vec!["Some other line".to_string()];
        assert!(!format.is_mine(&lines, "a.txt"));
    }

    #[test]
    fn swift_interchange2_load_and_write_round_trip() {
        let format = SwiftInterchange2;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world\nSecond line",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let text = format.to_text(&subtitle, "my video".to_string()).unwrap();
        assert!(text.contains("# SWIFT INTERCHANGE FILE V2"));
        assert!(text.contains("# VIDEO CLIP : my video.mpg"));
        assert!(text.contains("# BROADCAST DATE :"));
        assert!(text.contains("# SUBTITLE 1"));
        assert!(text.contains("# TIMEIN"));
        assert!(text.contains("# DURATION"));
        assert!(text.contains("# TIMEOUT"));
        assert!(text.contains("# ROW"));

        // Reload.
        let lines = split_lines(&text);
        let mut subtitle2 = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle2, &lines, "out.sif")
            .expect("load ok");
        assert!(!subtitle2.paragraphs.is_empty());
        // Check text was preserved (may have <i> wrap from italic normalization).
        let reloaded_text = &subtitle2.paragraphs[0].text;
        assert!(
            reloaded_text.contains("Hello") || reloaded_text.contains("world"),
            "reloaded text should contain original content, got: {}",
            reloaded_text
        );
    }

    #[test]
    fn swift_interchange2_italic_prefix_on_load() {
        let format = SwiftInterchange2;
        let lines = vec![
            "# SWIFT INTERCHANGE FILE V2".to_string(),
            "# SUBTITLE 1".to_string(),
            "# TIMEIN 01:00:00:00".to_string(),
            "# DURATION 01:00 AUTO".to_string(),
            "# TIMEOUT 01:00:01:00".to_string(),
            "<fontstyle-italic>Hello world</fontstyle-italic>".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines, "a.sif")
            .expect("load ok");
        // Text should be normalized to <i>Hello world</i>
        let text = &subtitle.paragraphs[0].text;
        assert!(
            text.starts_with("<i>"),
            "italic text should be wrapped in <i>, got: {}",
            text
        );
        assert!(
            text.contains("Hello world"),
            "text should contain original content, got: {}",
            text
        );
    }

    #[test]
    fn swift_interchange2_malformed_time_codes() {
        let format = SwiftInterchange2;
        let lines = vec![
            "# SWIFT INTERCHANGE FILE V2".to_string(),
            "# SUBTITLE 1".to_string(),
            "# TIMEIN invalid".to_string(),
            "# DURATION 01:00 AUTO".to_string(),
            "# TIMEOUT 01:00:01:00".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines, "a.sif")
                .is_err()
        );
    }

    #[test]
    fn swift_interchange2_empty_subtitle() {
        let format = SwiftInterchange2;
        let subtitle = Subtitle::empty();
        let text = format.to_text(&subtitle, "title".to_string()).unwrap();
        // Empty subtitle should produce header only (no paragraph bodies).
        assert!(text.contains("# SWIFT INTERCHANGE FILE V2"));
        // Should still have the header structure.
    }

    #[test]
    fn swift_text_two_cues_round_trip_and_duration_is_seconds() {
        let format = SwiftText;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Goodbye world",
            TimeCode::new(5_000.0),
            TimeCode::new(8_000.0),
        ));
        let text = format.to_text(&subtitle, "title".into()).unwrap();
        assert!(
            text.contains("DURATION: 03:00\tTIMEOUT: 00:00:04:00"),
            "duration must be whole seconds, got: {text}"
        );
        let lines = split_lines(&text);
        let mut reloaded = Subtitle::empty();
        format
            .load_subtitle(&mut reloaded, &lines, "out.txt")
            .expect("load ok");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
        assert_eq!(reloaded.paragraphs[1].text, "Goodbye world");
    }

    #[test]
    fn swift_variants_round_trip_two_cues() {
        let formats: [&dyn SubtitleFormat; 4] = [
            &SwiftText,
            &SwiftTextLineNumber,
            &SwiftTextLineNOAndDur,
            &SwiftInterchange2,
        ];
        for format in formats {
            let mut subtitle = Subtitle::empty();
            subtitle.paragraphs.push(Paragraph::new(
                1,
                "Hello world",
                TimeCode::new(1_000.0),
                TimeCode::new(4_000.0),
            ));
            subtitle.paragraphs.push(Paragraph::new(
                2,
                "Goodbye world",
                TimeCode::new(5_000.0),
                TimeCode::new(8_000.0),
            ));
            let text = format.to_text(&subtitle, "title".into()).unwrap();
            let lines = split_lines(&text);
            let mut reloaded = Subtitle::empty();
            format
                .load_subtitle(&mut reloaded, &lines, "out.txt")
                .unwrap_or_else(|error| panic!("{}: {error}", format.name()));
            assert_eq!(
                reloaded.paragraphs.len(),
                2,
                "{} read back {} cues",
                format.name(),
                reloaded.paragraphs.len()
            );
            assert_eq!(reloaded.paragraphs[0].text, "Hello world");
            assert_eq!(reloaded.paragraphs[1].text, "Goodbye world");
        }
    }
}
