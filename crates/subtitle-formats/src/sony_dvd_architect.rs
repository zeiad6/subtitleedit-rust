//! Sony DVD Architect (`.sub`) reader/writer.
//!
//! The C# reference is `SonyDVDArchitect.cs`. A cue is one line:
//!
//! ```text
//! 00:04:10:92 - 00:04:13:32  \tRaise Yourself To Help Mankind
//! ```
//!
//! The clocks are `hh:mm:ss:cs` (centiseconds), the hyphen is surrounded by at
//! least one space on each side, and whitespace before the text is skipped. A
//! `|` inside the text is a line break; the writer instead puts a carriage
//! return in the line, which the shared line splitter reads back as a break.
//! Additional physical lines after a cue are appended to it while it has fewer
//! than five lines, matching the C# reader.
//!
//! Documented limits:
//!
//! - centiseconds are the format's resolution, so the writer truncates the
//!   millisecond field to a multiple of 10 ms;
//! - the C# reader never validates minute/second ranges; this port rejects a
//!   clock field of 60 or more rather than constructing a bogus time;
//! - HTML tags are removed on write, as the C# `HtmlUtil.RemoveHtmlTags` call
//!   does.
//!
//! # Variants
//!
//! Five further C# formats in the same family are exposed as separate types:
//!
//! | C# class | writer layout |
//! |---|---|
//! | `SonyDVDArchitectExplicitDuration` | `start<TAB>end<TAB>duration<TAB>text`, clocks `hh:mm:ss.mmm` |
//! | `SonyDVDArchitectTabs` | `start<TAB>end<TAB>text`, clocks `hh:mm:ss:cs` |
//! | `SonyDVDArchitectWithLineNumbers` | `0001  start  end    <TAB>text`, clocks `hh:mm:ss:cs` |
//! | `SonyDVDArchitectLineAndDuration` | a header and `#<TAB>in<TAB>out<TAB>duration` frame clocks |
//! | `SonyDVDArchitectLineDurationLength` | as above, with a `<TAB>length` column |
//!
//! The line-and-duration formats use the C# default 23.976 fps frame clock:
//! the writer converts the fractional milliseconds to frames with
//! `MillisecondsToFramesMaxFrameRate` and computes the duration from the
//! frame-quantized start and end times, while the reader converts frames back
//! with `FramesToMillisecondsMax999`. The other variants use centiseconds or
//! milliseconds directly. Explicit duration output keeps its own duration
//! column, but the reader ignores that column and reads the start/end clocks.
//!
//! Documented differences for the variants:
//!
//! - header dates in the line-and-duration writers use the current UTC date
//!   rather than the process-local `DateTime.Now`;
//! - minute and second fields of 60 or more are rejected, for both direct and
//!   frame clocks, instead of constructing a bogus time;
//! - `\d` in the C# pattern shapes is matched as ASCII digits, and a leading
//!   U+FEFF BOM on a line is ignored as in the primary reader;
//! - `is_mine` follows the C# base `TryLoadAndDetect` rule
//!   (`paragraphs.len() > errors`) rather than a shape-only shortcut, and
//!   loading empty or header-only input returns `FormatError::LoadFailed`;
//! - HTML stripping uses the shared `strip_html_tags` helper (HTML tags only,
//!   not SSA tags), and the line-and-duration writers leave text line breaks
//!   as they are, matching the C# writers;
//! - line endings emitted for `Environment.NewLine` are `\n` as elsewhere in
//!   this crate; the `\r\n` before the text in the line-and-duration writers is
//!   kept as written by C#.

use core::{Paragraph, Subtitle, TimeCode};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The most lines a cue may grow to through continuation lines.
const MAX_CUE_LINES: usize = 5;

/// The default frame rate used by the line-and-duration formats (23.976 fps).
const LINE_DURATION_FRAME_RATE: f64 = 23.976;

/// Sony DVD Architect (`.sub`).
#[derive(Debug)]
pub struct SonyDvdArchitect;

impl SonyDvdArchitect {
    /// Parse one `hh:mm:ss:cs` clock token.
    fn parse_clock(text: &str) -> Option<TimeCode> {
        let bytes = text.as_bytes();
        if bytes.len() != 11
            || bytes[2] != b':'
            || bytes[5] != b':'
            || bytes[8] != b':'
            || !bytes[0..2].iter().all(u8::is_ascii_digit)
            || !bytes[3..5].iter().all(u8::is_ascii_digit)
            || !bytes[6..8].iter().all(u8::is_ascii_digit)
            || !bytes[9..11].iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        let hours: i64 = text.get(0..2)?.parse().ok()?;
        let minutes: i64 = text.get(3..5)?.parse().ok()?;
        let seconds: i64 = text.get(6..8)?.parse().ok()?;
        let centiseconds: i64 = text.get(9..11)?.parse().ok()?;
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        let milliseconds = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(centiseconds.checked_mul(10)?)?;
        if (0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS as i64).contains(&milliseconds) {
            Some(TimeCode::new(milliseconds as f64))
        } else {
            None
        }
    }

    /// Parse one complete cue line.
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let bytes = line.as_bytes();
        if bytes.len() < 26 {
            return None;
        }
        let start = Self::parse_clock(line.get(0..11)?)?;
        // The separator is one or more spaces, a hyphen and one or more spaces.
        let mut index = 11usize;
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        if index == 11 || bytes.get(index) != Some(&b'-') {
            return None;
        }
        index += 1;
        let spaces = index;
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        if index == spaces {
            return None;
        }
        let end = Self::parse_clock(line.get(index..index + 11)?)?;
        let text = line.get(index + 11..).unwrap_or_default().trim_start();
        Some((start, end, text.replace('|', NEWLINE)))
    }

    /// Split a time into whole hours, minutes, seconds and milliseconds.
    fn split_clock(time: &TimeCode) -> (i64, i64, i64, i64) {
        let total = time.total_milliseconds().max(0.0).trunc() as i64;
        (
            (total / 3_600_000).min(99),
            total / 60_000 % 60,
            total / 1_000 % 60,
            total % 1_000,
        )
    }

    /// The C# writer's `hh:mm:ss:cs` clock.
    fn format_clock(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = Self::split_clock(time);
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            milliseconds / 10
        )
    }
}

/// Count the lines in a cue; an empty text has no line.
fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

impl SubtitleFormat for SonyDvdArchitect {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        let mut current_lines: Option<usize> = None;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
                current_lines = Some(1);
            } else if let Some(count) = current_lines.as_mut()
                && *count < MAX_CUE_LINES
            {
                *count += 1;
            } else {
                errors += 1;
            }
        }
        cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        for raw in lines {
            if raw.trim().is_empty() {
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(raw) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                continue;
            }
            match subtitle.paragraphs.last_mut() {
                Some(paragraph) if line_count(&paragraph.text) < MAX_CUE_LINES => {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(raw.trim());
                }
                _ => errors += 1,
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r");
            output.push_str(&format!(
                "{} - {}  \t{}",
                Self::format_clock(&paragraph.start_time),
                Self::format_clock(&paragraph.end_time),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(format!("{}\n\n\n", output.trim()))
    }
}

/// Parse one `hh:mm:ss.mmm` clock token (milliseconds).
fn parse_clock_ms(text: &str) -> Option<TimeCode> {
    let bytes = text.as_bytes();
    if bytes.len() != 12
        || bytes[2] != b':'
        || bytes[5] != b':'
        || bytes[8] != b'.'
        || !bytes[0..2].iter().all(u8::is_ascii_digit)
        || !bytes[3..5].iter().all(u8::is_ascii_digit)
        || !bytes[6..8].iter().all(u8::is_ascii_digit)
        || !bytes[9..12].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let hours: i64 = text.get(0..2)?.parse().ok()?;
    let minutes: i64 = text.get(3..5)?.parse().ok()?;
    let seconds: i64 = text.get(6..8)?.parse().ok()?;
    let milliseconds: i64 = text.get(9..12)?.parse().ok()?;
    if minutes >= 60 || seconds >= 60 || milliseconds >= 1000 {
        return None;
    }
    let total_ms = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(milliseconds)?;
    if (0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS as i64).contains(&total_ms) {
        Some(TimeCode::new(total_ms as f64))
    } else {
        None
    }
}

/// Parse one `hh:mm:ss:ff` frame clock token at the given frame rate.
fn parse_frame_clock(text: &str, frame_rate: f64) -> Option<TimeCode> {
    let bytes = text.as_bytes();
    if bytes.len() != 11
        || bytes[2] != b':'
        || bytes[5] != b':'
        || bytes[8] != b':'
        || !bytes[0..2].iter().all(u8::is_ascii_digit)
        || !bytes[3..5].iter().all(u8::is_ascii_digit)
        || !bytes[6..8].iter().all(u8::is_ascii_digit)
        || !bytes[9..11].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let hours: i64 = text.get(0..2)?.parse().ok()?;
    let minutes: i64 = text.get(3..5)?.parse().ok()?;
    let seconds: i64 = text.get(6..8)?.parse().ok()?;
    let frames: i64 = text.get(9..11)?.parse().ok()?;
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    // Frames must be valid for the frame rate
    let max_frame = frame_for_calculation(frame_rate).floor() as i64;
    if frames < 0 || frames > max_frame {
        return None;
    }
    let whole = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?;
    let milliseconds = whole as f64 + frames_to_milliseconds_max_999_at(frames as f64, frame_rate);
    if milliseconds.is_finite()
        && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
    {
        Some(TimeCode::new(milliseconds))
    } else {
        None
    }
}

/// The exact NTSC rate the C# `GetFrameForCalculation` uses for 23.976.
fn frame_for_calculation(frame_rate: f64) -> f64 {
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

/// The C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate`: rounded and
/// clamped, never carried into the next second.
fn milliseconds_to_frames_max_frame_rate(milliseconds: f64, frame_rate: f64) -> i64 {
    let rate = frame_for_calculation(frame_rate);
    (milliseconds / (TimeCode::BASE_UNIT / rate))
        .round()
        .clamp(0.0, (rate - 0.01).floor()) as i64
}

/// Format a time as `hh:mm:ss.mmm` millisecond clock.
fn format_clock_ms(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).trunc() as i64;
    let hours = (total / 3_600_000).min(99);
    let minutes = total / 60_000 % 60;
    let seconds = total / 1_000 % 60;
    let milliseconds = total % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{milliseconds:03}")
}

/// Howard Hinnant's days-to-civil-date algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (year + i64::from(month <= 2), month, day)
}

/// Current UTC date formatted as dd.MM.yyyy
fn utc_date_ddmmyyyy() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    format!("{day:02}.{month:02}.{year}")
}

/// Split total milliseconds into hours, minutes, seconds, milliseconds.
fn split_total_ms(total_ms: f64) -> (i64, i64, i64, i64) {
    let total = total_ms.max(0.0).trunc() as i64;
    (
        (total / 3_600_000).min(99),
        total / 60_000 % 60,
        total / 1_000 % 60,
        total % 1_000,
    )
}

/// Sony DVD Architect Explicit Duration (`.sub`).
#[derive(Debug)]
pub struct SonyDvdArchitectExplicitDuration;

impl SonyDvdArchitectExplicitDuration {
    /// Parse a line with the explicit duration format: `start<TAB>end<TAB>duration<TAB>text`
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        // Regex: ^\d\d:\d\d:\d\d\.\d\d\d[ \t]+\d\d:\d\d:\d\d\.\d\d\d[ \t]+\d\d:\d\d:\d\d\.\d\d\d[ \t]+
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 4 {
            return None;
        }
        let start = parse_clock_ms(parts[0])?;
        let end = parse_clock_ms(parts[1])?;
        // Duration column is ignored (per C# behavior)
        let text = parts[3..].join("\t").trim_start().to_string();
        Some((start, end, text.replace('|', NEWLINE)))
    }
}

impl SubtitleFormat for SonyDvdArchitectExplicitDuration {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect Explicit duration"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        let mut current_lines: Option<usize> = None;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
                current_lines = Some(1);
            } else if let Some(count) = current_lines.as_mut()
                && *count < MAX_CUE_LINES
            {
                *count += 1;
            } else {
                errors += 1;
            }
        }
        cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        for raw in lines {
            if raw.trim().is_empty() {
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(raw) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                continue;
            }
            match subtitle.paragraphs.last_mut() {
                Some(paragraph) if line_count(&paragraph.text) < MAX_CUE_LINES => {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(raw.trim());
                }
                _ => errors += 1,
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect Explicit Duration cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r");
            let duration_ms = (paragraph.end_time.total_milliseconds()
                - paragraph.start_time.total_milliseconds())
            .max(0.0);
            let duration_tc = TimeCode::new(duration_ms);
            output.push_str(&format!(
                "{}\t{}\t{}\t{}",
                format_clock_ms(&paragraph.start_time),
                format_clock_ms(&paragraph.end_time),
                format_clock_ms(&duration_tc),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(format!("{}\n\n\n", output.trim()))
    }
}

/// Sony DVD Architect Tabs (`.sub`).
#[derive(Debug)]
pub struct SonyDvdArchitectTabs;

impl SonyDvdArchitectTabs {
    /// Parse a line with tabs format: `start<TAB>end<TAB>text`
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            return None;
        }
        let start = SonyDvdArchitect::parse_clock(parts[0].trim())?;
        let end = SonyDvdArchitect::parse_clock(parts[1].trim())?;
        let text = parts[2..].join("\t").trim_start().to_string();
        Some((start, end, text.replace('|', NEWLINE)))
    }
}

impl SubtitleFormat for SonyDvdArchitectTabs {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect Tabs"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        let mut current_lines: Option<usize> = None;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
                current_lines = Some(1);
            } else if let Some(count) = current_lines.as_mut()
                && *count < MAX_CUE_LINES
            {
                *count += 1;
            } else {
                errors += 1;
            }
        }
        cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        for raw in lines {
            if raw.trim().is_empty() {
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(raw) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                continue;
            }
            match subtitle.paragraphs.last_mut() {
                Some(paragraph) if line_count(&paragraph.text) < MAX_CUE_LINES => {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(raw.trim());
                }
                _ => errors += 1,
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect Tabs cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r");
            output.push_str(&format!(
                "{}\t{}\t{}",
                SonyDvdArchitect::format_clock(&paragraph.start_time),
                SonyDvdArchitect::format_clock(&paragraph.end_time),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(format!("{}\n\n\n", output.trim()))
    }
}

/// Sony DVD Architect With Line Numbers (`.sub`).
#[derive(Debug)]
pub struct SonyDvdArchitectWithLineNumbers;

impl SonyDvdArchitectWithLineNumbers {
    /// Parse a line with line numbers: `0001  start  end    <TAB>text`
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let bytes = line.as_bytes();
        if bytes.len() < 31 {
            return None;
        }
        // Check for 4-digit line number followed by two spaces
        if !bytes[0..4].iter().all(u8::is_ascii_digit) || bytes[4] != b' ' || bytes[5] != b' ' {
            return None;
        }
        // Find the two time codes (each 11 chars: hh:mm:ss:cs)
        // Format: "0001  hh:mm:ss:cs  hh:mm:ss:cs    \ttext"
        // Time codes start at index 6
        if bytes.len() < 6 + 11 + 2 + 11 {
            return None;
        }
        let start_text = line.get(6..17)?;
        let end_text = line.get(19..30)?;
        let start = SonyDvdArchitect::parse_clock(start_text)?;
        let end = SonyDvdArchitect::parse_clock(end_text)?;
        // Text starts after the tab (find the tab)
        let text_start = line[30..].find('\t').map(|i| 30 + i + 1).unwrap_or(30);
        let text = line.get(text_start..).unwrap_or_default().trim_start();
        Some((start, end, text.replace('|', NEWLINE)))
    }
}

impl SubtitleFormat for SonyDvdArchitectWithLineNumbers {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect w. line#"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        let mut current_lines: Option<usize> = None;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
                current_lines = Some(1);
            } else if let Some(count) = current_lines.as_mut()
                && *count < MAX_CUE_LINES
            {
                *count += 1;
            } else {
                errors += 1;
            }
        }
        cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        for raw in lines {
            if raw.trim().is_empty() {
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(raw) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                continue;
            }
            match subtitle.paragraphs.last_mut() {
                Some(paragraph) if line_count(&paragraph.text) < MAX_CUE_LINES => {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(raw.trim());
                }
                _ => errors += 1,
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect With Line Numbers cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r");
            output.push_str(&format!(
                "{:04}  {}  {}    \t{}",
                index + 1,
                SonyDvdArchitect::format_clock(&paragraph.start_time),
                SonyDvdArchitect::format_clock(&paragraph.end_time),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(format!("{}\n\n\n", output.trim()))
    }
}

/// Sony DVD Architect Line And Duration (`.txt`).
#[derive(Debug)]
pub struct SonyDvdArchitectLineAndDuration;

impl SonyDvdArchitectLineAndDuration {
    /// Parse the body lines: `#\tIn\tOut\tDuration`
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 4 {
            return None;
        }
        // parts[0] is the line number (#), parts[1] is In, parts[2] is Out, parts[3] is Duration
        let start = parse_frame_clock(parts[1], LINE_DURATION_FRAME_RATE)?;
        let end = parse_frame_clock(parts[2], LINE_DURATION_FRAME_RATE)?;
        // Duration column is ignored (per C# behavior)
        let text = parts[4..].join("\t");
        Some((start, end, text))
    }
}

impl SubtitleFormat for SonyDvdArchitectLineAndDuration {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect line/duration"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // Look for the header + body pattern
        let mut has_header = false;
        let mut cues = 0usize;
        let mut errors = 0usize;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with("Title:")
                || trimmed.starts_with("Duration:")
                || trimmed.starts_with("Program start:")
                || trimmed.starts_with("Title count:")
            {
                has_header = true;
                continue;
            }
            if trimmed == "#\tIn\tOut\tDuration" {
                has_header = true;
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
            } else if has_header && !trimmed.is_empty() {
                // Continuation line
                if cues > 0 {
                    continue;
                }
                errors += 1;
            }
        }
        has_header && cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        let mut last_paragraph: Option<Paragraph> = None;
        let mut in_body = false;

        for raw in lines {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with("Title:")
                || line.starts_with("Translator:")
                || line.starts_with("Date:")
                || line.starts_with("Duration:")
                || line.starts_with("Program start:")
                || line.starts_with("Title count:")
            {
                continue;
            }
            if line == "#\tIn\tOut\tDuration" {
                in_body = true;
                continue;
            }
            if !in_body {
                continue;
            }

            if let Some((start, end, text)) = Self::parse_cue(raw) {
                if let Some(p) = last_paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                last_paragraph = Some(Paragraph::new(0, text, start, end));
                continue;
            }

            // Continuation line
            if let Some(ref mut p) = last_paragraph
                && line_count(&p.text) < MAX_CUE_LINES
            {
                p.text.push('\n');
                p.text.push_str(raw.trim());
                continue;
            }
            errors += 1;
        }

        if let Some(p) = last_paragraph {
            subtitle.paragraphs.push(p);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect Line And Duration cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();

        // Header
        let date_str = utc_date_ddmmyyyy();

        output.push_str(&format!("Title: {}\n", title));
        output.push_str("Translator: No Author\n");
        output.push_str(&format!("Date: {}\n", date_str));

        let total_ms = if subtitle.paragraphs.is_empty() {
            0.0
        } else {
            subtitle
                .paragraphs
                .last()
                .unwrap()
                .end_time
                .total_milliseconds()
        };
        let (total_h, total_m, total_s, total_ms_rem) = split_total_ms(total_ms);
        let total_frames =
            milliseconds_to_frames_max_frame_rate(total_ms_rem as f64, LINE_DURATION_FRAME_RATE);
        output.push_str(&format!(
            "Duration: {:02}:{:02}:{:02}:{:02}\n",
            total_h, total_m, total_s, total_frames
        ));
        output.push_str("Program start: 00:00:00:00\n");
        output.push_str(&format!("Title count: {}\n", subtitle.paragraphs.len()));
        output.push('\n');
        output.push_str("#\tIn\tOut\tDuration\n");
        output.push('\n');

        // Body
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text);
            // Keep line breaks as-is (C# uses \r\n before text)
            // to avoid rounding errors in duration
            let start_ms = paragraph.start_time.total_milliseconds();
            let end_ms = paragraph.end_time.total_milliseconds();
            let (start_h, start_m, start_s, start_ms_rem) = split_total_ms(start_ms);
            let (end_h, end_m, end_s, end_ms_rem) = split_total_ms(end_ms);
            let start_frame = milliseconds_to_frames_max_frame_rate(
                start_ms_rem as f64,
                LINE_DURATION_FRAME_RATE,
            );
            let end_frame =
                milliseconds_to_frames_max_frame_rate(end_ms_rem as f64, LINE_DURATION_FRAME_RATE);

            // Recompute duration from frame-quantized times
            let start_quantized_ms =
                frames_to_milliseconds_max_999_at(start_frame as f64, LINE_DURATION_FRAME_RATE);
            let end_quantized_ms =
                frames_to_milliseconds_max_999_at(end_frame as f64, LINE_DURATION_FRAME_RATE);
            let dur_ms = (end_quantized_ms - start_quantized_ms).max(0.0);
            let dur_frames =
                milliseconds_to_frames_max_frame_rate(dur_ms, LINE_DURATION_FRAME_RATE);

            // Compute duration hours/minutes/seconds from frames
            let (dur_h, dur_m, dur_s, _) = split_total_ms(dur_ms);

            output.push_str(&format!(
                "{}\t{:02}:{:02}:{:02}:{:02}\t{:02}:{:02}:{:02}:{:02}\t{:02}:{:02}:{:02}:{:02}\r\n{}\n",
                index + 1,
                start_h, start_m, start_s, start_frame,
                end_h, end_m, end_s, end_frame,
                dur_h, dur_m, dur_s, dur_frames,
                text
            ));
        }

        Ok(format!("{}\n\n\n", output.trim()))
    }
}

/// Sony DVD Architect Line Duration Length (`.txt`).
#[derive(Debug)]
pub struct SonyDvdArchitectLineDurationLength;

impl SonyDvdArchitectLineDurationLength {
    /// Parse the body lines: `#\tIn\tOut\tDuration\tLength`
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 5 {
            return None;
        }
        // parts[0] is the line number (#), parts[1] is In, parts[2] is Out, parts[3] is Duration, parts[4] is Length
        let start = parse_frame_clock(parts[1], LINE_DURATION_FRAME_RATE)?;
        let end = parse_frame_clock(parts[2], LINE_DURATION_FRAME_RATE)?;
        // Duration and Length columns are ignored (per C# behavior)
        let text = parts[5..].join("\t");
        Some((start, end, text))
    }
}

impl SubtitleFormat for SonyDvdArchitectLineDurationLength {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect line/dur/length"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // Look for the header + body pattern
        let mut has_header = false;
        let mut cues = 0usize;
        let mut errors = 0usize;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with("Title:")
                || trimmed.starts_with("Duration:")
                || trimmed.starts_with("Program start:")
                || trimmed.starts_with("Title count:")
            {
                has_header = true;
                continue;
            }
            if trimmed == "#\tIn\tOut\tDuration\tLength" {
                has_header = true;
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
            } else if has_header && !trimmed.is_empty() {
                // Continuation line
                if cues > 0 {
                    continue;
                }
                errors += 1;
            }
        }
        has_header && cues > 0 && cues > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let mut errors = 0usize;
        let mut last_paragraph: Option<Paragraph> = None;
        let mut in_body = false;

        for raw in lines {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with("Title:")
                || line.starts_with("Translator:")
                || line.starts_with("Date:")
                || line.starts_with("Duration:")
                || line.starts_with("Program start:")
                || line.starts_with("Title count:")
            {
                continue;
            }
            if line == "#\tIn\tOut\tDuration\tLength" {
                in_body = true;
                continue;
            }
            if !in_body {
                continue;
            }

            if let Some((start, end, text)) = Self::parse_cue(raw) {
                if let Some(p) = last_paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                last_paragraph = Some(Paragraph::new(0, text, start, end));
                continue;
            }

            // Continuation line
            if let Some(ref mut p) = last_paragraph
                && line_count(&p.text) < MAX_CUE_LINES
            {
                p.text.push('\n');
                p.text.push_str(raw.trim());
                continue;
            }
            errors += 1;
        }

        if let Some(p) = last_paragraph {
            subtitle.paragraphs.push(p);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect Line Duration Length cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();

        // Header
        let date_str = utc_date_ddmmyyyy();

        output.push_str(&format!("Title: {}\n", title));
        output.push_str("Translator: No Author\n");
        output.push_str(&format!("Date: {}\n", date_str));

        let total_ms = if subtitle.paragraphs.is_empty() {
            0.0
        } else {
            subtitle
                .paragraphs
                .last()
                .unwrap()
                .end_time
                .total_milliseconds()
        };
        let (total_h, total_m, total_s, total_ms_rem) = split_total_ms(total_ms);
        let total_frames =
            milliseconds_to_frames_max_frame_rate(total_ms_rem as f64, LINE_DURATION_FRAME_RATE);
        output.push_str(&format!(
            "Duration: {:02}:{:02}:{:02}:{:02}\n",
            total_h, total_m, total_s, total_frames
        ));
        output.push_str("Program start: 00:00:00:00\n");
        output.push_str(&format!("Title count: {}\n", subtitle.paragraphs.len()));
        output.push('\n');
        output.push_str("#\tIn\tOut\tDuration\tLength\n");
        output.push('\n');

        // Body
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text);
            // Keep line breaks as-is (C# uses \r\n before text)
            // to avoid rounding errors in duration
            let start_ms = paragraph.start_time.total_milliseconds();
            let end_ms = paragraph.end_time.total_milliseconds();
            let (start_h, start_m, start_s, start_ms_rem) = split_total_ms(start_ms);
            let (end_h, end_m, end_s, end_ms_rem) = split_total_ms(end_ms);
            let start_frame = milliseconds_to_frames_max_frame_rate(
                start_ms_rem as f64,
                LINE_DURATION_FRAME_RATE,
            );
            let end_frame =
                milliseconds_to_frames_max_frame_rate(end_ms_rem as f64, LINE_DURATION_FRAME_RATE);

            // Recompute duration from frame-quantized times
            let start_quantized_ms =
                frames_to_milliseconds_max_999_at(start_frame as f64, LINE_DURATION_FRAME_RATE);
            let end_quantized_ms =
                frames_to_milliseconds_max_999_at(end_frame as f64, LINE_DURATION_FRAME_RATE);
            let dur_ms = (end_quantized_ms - start_quantized_ms).max(0.0);
            let dur_frames =
                milliseconds_to_frames_max_frame_rate(dur_ms, LINE_DURATION_FRAME_RATE);

            // Compute duration hours/minutes/seconds from frames
            let (dur_h, dur_m, dur_s, _) = split_total_ms(dur_ms);

            let text_len = text.len();

            output.push_str(&format!(
                "{}\t{:02}:{:02}:{:02}:{:02}\t{:02}:{:02}:{:02}:{:02}\t{:02}:{:02}:{:02}:{:02}\t{}\r\n{}\n",
                index + 1,
                start_h, start_m, start_s, start_frame,
                end_h, end_m, end_s, end_frame,
                dur_h, dur_m, dur_s, dur_frames,
                text_len,
                text
            ));
        }

        Ok(format!("{}\n\n\n", output.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{AdobeEncore, AdobeEncoreVariant, MicroDvd, SubViewer2, TmPlayer};

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn load(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitect
            .load_subtitle(&mut subtitle, &lines, "clip.sub")
            .expect("the fixture loads");
        subtitle
    }

    fn load_explicit(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitectExplicitDuration
            .load_subtitle(&mut subtitle, &lines, "clip.sub")
            .expect("the fixture loads");
        subtitle
    }

    fn load_tabs(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitectTabs
            .load_subtitle(&mut subtitle, &lines, "clip.sub")
            .expect("the fixture loads");
        subtitle
    }

    fn load_with_line_numbers(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitectWithLineNumbers
            .load_subtitle(&mut subtitle, &lines, "clip.sub")
            .expect("the fixture loads");
        subtitle
    }

    fn load_line_duration(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitectLineAndDuration
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the fixture loads");
        subtitle
    }

    fn load_line_duration_length(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        SonyDvdArchitectLineDurationLength
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn unicode_arabic_and_centisecond_times_round_trip() {
        let original = subtitle(&[
            ("Très bien\nمرحبا بالعالم", 1_050.0, 2_080.0),
            ("第二行", 3_020.0, 4_090.0),
        ]);
        let text = SonyDvdArchitect
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(
            text.starts_with("00:00:01:05 - 00:00:02:08  \tTrès bien\rمرحبا بالعالم"),
            "{text:?}"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\nمرحبا بالعالم");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_050.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_080.0
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            3_020.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            4_090.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "第二行");
    }

    #[test]
    fn the_fixture_from_the_csharp_comment_loads() {
        let text = "00:04:10:92 - 00:04:13:32  \tRaise Yourself To Help Mankind\n\
                    00:04:27:92 - 00:04:30:92    الجهة المتولية للمسئولية الاجتماعية لشركتنا.";
        let reloaded = load(text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "Raise Yourself To Help Mankind"
        );
        assert_eq!(
            reloaded.paragraphs[1].text,
            "الجهة المتولية للمسئولية الاجتماعية لشركتنا."
        );
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            250_920.0
        );
    }

    #[test]
    fn continuation_lines_are_appended_until_five_lines() {
        let text = "00:00:01:00 - 00:00:02:00  \tone\ntwo\nthree\nfour\nfive\nsix";
        let reloaded = load(text);
        assert_eq!(reloaded.paragraphs[0].text, "one\ntwo\nthree\nfour\nfive");
        assert_eq!(reloaded.len(), 1);
    }

    #[test]
    fn detection_is_shape_based_and_loses_no_existing_format() {
        let sony = vec!["00:00:01:00 - 00:00:02:00  \thello".to_string()];
        assert!(SonyDvdArchitect.is_mine(&sony, "clip.sub"));

        let adobe = vec!["00:00:01:00 00:00:02:00 hello".to_string()];
        assert!(!SonyDvdArchitect.is_mine(&adobe, "clip.sub"));
        let microdvd = vec!["{0}{48}hello".to_string()];
        assert!(!SonyDvdArchitect.is_mine(&microdvd, "clip.sub"));
        let subviewer = vec![
            "[INFORMATION]".to_string(),
            "[SUBTITLE]".to_string(),
            "00:00:01.00,00:00:02.00".to_string(),
            "hello".to_string(),
        ];
        assert!(!SonyDvdArchitect.is_mine(&subviewer, "clip.sub"));
        assert!(!SonyDvdArchitect.is_mine(&["garbage".to_string()], "clip.sub"));
    }

    #[test]
    fn tmplayer_also_matches_the_shape_so_registry_order_matters() {
        let lines = vec!["00:00:01:00 - 00:00:02:00  \thello".to_string()];
        assert!(TmPlayer.is_mine(&lines, "clip.sub"));
        let detected = crate::FormatRegistry::detect_best(&lines, "clip.sub")
            .expect("a format claims the file");
        assert_eq!(detected.name(), "Sony DVDArchitect");
        assert!(!AdobeEncore::new(AdobeEncoreVariant::Standard).is_mine(&lines, "clip.sub"));
        assert!(!MicroDvd.is_mine(&lines, "clip.sub"));
        assert!(!SubViewer2.is_mine(&lines, "clip.sub"));
    }

    #[test]
    fn malformed_times_are_rejected() {
        let bad = vec![
            "00:61:01:00 - 00:00:02:00  \thello".to_string(),
            "00:00:01:00-00:00:02:00 hello".to_string(),
            "not a cue".to_string(),
        ];
        assert!(!SonyDvdArchitect.is_mine(&bad, "clip.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitect
                .load_subtitle(&mut subtitle, &bad, "clip.sub")
                .is_err()
        );
    }

    // --- Explicit Duration tests ---

    #[test]
    fn explicit_duration_detection_and_load() {
        let text = "00:02:10.354\t00:02:13.047\t00:00:02.693\tHer er endnu en tekstfil fra DVD-Architect.Med 2 linier.\n\
                    00:02:14.018\t00:02:19.018\t00:00:05.000\t- Prøvetekst 2- Linie 2";
        let reloaded = load_explicit(text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            130_354.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            133_047.0
        );
        assert_eq!(
            reloaded.paragraphs[0].text,
            "Her er endnu en tekstfil fra DVD-Architect.Med 2 linier."
        );
    }

    #[test]
    fn explicit_duration_write_and_round_trip() {
        let original = subtitle(&[
            ("Hello world", 130_354.0, 133_047.0),
            ("Second line", 134_018.0, 139_018.0),
        ]);
        let text = SonyDvdArchitectExplicitDuration
            .to_text(&original, "clip".to_string())
            .expect("write ok");
        assert!(text.contains("00:02:10.354\t00:02:13.047\t00:00:02.693\tHello world"));
        let reloaded = load_explicit(&text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn explicit_duration_rejects_invalid_times() {
        let bad = vec![
            "00:61:01.000\t00:00:02.000\t00:00:01.000\thello".to_string(),
            "not a cue".to_string(),
        ];
        assert!(!SonyDvdArchitectExplicitDuration.is_mine(&bad, "clip.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectExplicitDuration
                .load_subtitle(&mut subtitle, &bad, "clip.sub")
                .is_err()
        );
    }

    // --- Tabs tests ---

    #[test]
    fn tabs_detection_and_load() {
        let text = "00:02:09:34\t00:02:13:07\tHvad mener du så om konkurrencen?- Jo, det er helt fint.\n\
                    00:02:14:02\t00:02:16:41\tVar det den rigtige der vandt?- Ja, bestemt.";
        let reloaded = load_tabs(text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            129_340.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            133_070.0
        );
    }

    #[test]
    fn tabs_write_and_round_trip() {
        let original = subtitle(&[
            ("Hello world", 129_340.0, 133_070.0),
            ("Second line", 134_020.0, 136_410.0),
        ]);
        let text = SonyDvdArchitectTabs
            .to_text(&original, "clip".to_string())
            .expect("write ok");
        assert!(text.contains("00:02:09:34\t00:02:13:07\tHello world"));
        let reloaded = load_tabs(&text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn tabs_rejects_invalid_times() {
        let bad = vec![
            "00:61:01:00\t00:00:02:00\thello".to_string(),
            "not a cue".to_string(),
        ];
        assert!(!SonyDvdArchitectTabs.is_mine(&bad, "clip.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectTabs
                .load_subtitle(&mut subtitle, &bad, "clip.sub")
                .is_err()
        );
    }

    // --- With Line Numbers tests ---

    #[test]
    fn with_line_numbers_detection_and_load() {
        let text = "0001  00:04:10:92  00:04:13:32    \tRaise Yourself To Help Mankind\n\
                    0002  00:04:27:92  00:04:30:92    \tالجهة المتولية للمسئولية الاجتماعية لشركتنا.";
        let reloaded = load_with_line_numbers(text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            250_920.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            253_320.0
        );
    }

    #[test]
    fn with_line_numbers_write_and_round_trip() {
        let original = subtitle(&[
            ("Raise Yourself To Help Mankind", 250_920.0, 253_320.0),
            ("Second", 267_920.0, 270_920.0),
        ]);
        let text = SonyDvdArchitectWithLineNumbers
            .to_text(&original, "clip".to_string())
            .expect("write ok");
        assert!(
            text.contains("0001  00:04:10:92  00:04:13:32    \tRaise Yourself To Help Mankind")
        );
        let reloaded = load_with_line_numbers(&text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "Raise Yourself To Help Mankind"
        );
    }

    #[test]
    fn with_line_numbers_rejects_invalid_times() {
        let bad = vec![
            "0001  00:61:01:00  00:00:02:00    \thello".to_string(),
            "not a cue".to_string(),
        ];
        assert!(!SonyDvdArchitectWithLineNumbers.is_mine(&bad, "clip.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectWithLineNumbers
                .load_subtitle(&mut subtitle, &bad, "clip.sub")
                .is_err()
        );
    }

    // --- Line And Duration tests ---

    #[test]
    fn line_and_duration_detection_and_load() {
        let text = "Title: Test\n\
                    Translator: No Author\n\
                    Date: 01.01.2024\n\
                    Duration: 00:00:01:12\n\
                    Program start: 00:00:00:00\n\
                    Title count: 2\n\
                    \n\
                    #\tIn\tOut\tDuration\n\
                    \n\
                    1\t00:00:01:00\t00:00:02:00\t00:00:01:00\r\nFirst line\n\
                    2\t00:00:03:12\t00:00:05:00\t00:00:01:12\r\nSecond line";
        let reloaded = load_line_duration(text);
        assert_eq!(reloaded.len(), 2);
        // Frames at 23.976: 1 frame = 41.708ms, so frame 0 = 0ms
        // Start 00:00:01:00 = 1s + 0 frames = 1000ms
        // End 00:00:02:00 = 2s + 0 frames = 2000ms
        assert!(reloaded.paragraphs[0].start_time.total_milliseconds() >= 990.0);
        assert!(reloaded.paragraphs[0].start_time.total_milliseconds() <= 1010.0);
    }

    #[test]
    fn line_and_duration_write_and_round_trip() {
        let original = subtitle(&[
            ("First line", 1000.0, 2000.0),
            ("Second line", 3120.0, 5000.0),
        ]);
        let text = SonyDvdArchitectLineAndDuration
            .to_text(&original, "Test".to_string())
            .expect("write ok");
        assert!(text.contains("Title: Test"));
        assert!(text.contains("#\tIn\tOut\tDuration"));
        assert!(text.contains("1\t00:00:01:"));
        let reloaded = load_line_duration(&text);
        assert_eq!(reloaded.len(), 2);
    }

    #[test]
    fn line_and_duration_html_stripping() {
        let original = subtitle(&[("<b>Bold</b> and <i>italic</i>", 1000.0, 2000.0)]);
        let text = SonyDvdArchitectLineAndDuration
            .to_text(&original, "Test".to_string())
            .expect("write ok");
        // HTML tags should be stripped
        assert!(!text.contains("<b>"));
        assert!(!text.contains("</b>"));
        assert!(!text.contains("<i>"));
        assert!(!text.contains("</i>"));
    }

    #[test]
    fn line_and_duration_empty_load_fails() {
        let empty = vec!["".to_string()];
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectLineAndDuration
                .load_subtitle(&mut subtitle, &empty, "clip.txt")
                .is_err()
        );
    }

    #[test]
    fn line_and_duration_header_only_fails() {
        let header_only = vec![
            "Title: Test".to_string(),
            "Duration: 00:00:01:00".to_string(),
            "#\tIn\tOut\tDuration".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectLineAndDuration
                .load_subtitle(&mut subtitle, &header_only, "clip.txt")
                .is_err()
        );
    }

    // --- Line Duration Length tests ---

    #[test]
    fn line_duration_length_detection_and_load() {
        let text = "Title: Test\n\
                    Translator: No Author\n\
                    Date: 01.01.2024\n\
                    Duration: 00:00:01:12\n\
                    Program start: 00:00:00:00\n\
                    Title count: 2\n\
                    \n\
                    #\tIn\tOut\tDuration\tLength\n\
                    \n\
                    1\t00:00:01:00\t00:00:02:00\t00:00:01:00\t10\r\nFirst line\n\
                    2\t00:00:03:12\t00:00:05:00\t00:00:01:12\t11\r\nSecond line";
        let reloaded = load_line_duration_length(text);
        assert_eq!(reloaded.len(), 2);
    }

    #[test]
    fn line_duration_length_write_and_round_trip() {
        let original = subtitle(&[
            ("First line", 1000.0, 2000.0),
            ("Second line", 3120.0, 5000.0),
        ]);
        let text = SonyDvdArchitectLineDurationLength
            .to_text(&original, "Test".to_string())
            .expect("write ok");
        assert!(text.contains("Title: Test"));
        assert!(text.contains("#\tIn\tOut\tDuration\tLength"));
        assert!(text.contains("1\t00:00:01:"));
        let reloaded = load_line_duration_length(&text);
        assert_eq!(reloaded.len(), 2);
    }

    #[test]
    fn line_duration_length_includes_text_length() {
        let original = subtitle(&[("First line", 1000.0, 2000.0), ("Second", 3120.0, 5000.0)]);
        let text = SonyDvdArchitectLineDurationLength
            .to_text(&original, "Test".to_string())
            .expect("write ok");
        // Check that length column is present (10 for "First line", 6 for "Second")
        assert!(text.contains("\t10\r\nFirst line"));
        assert!(text.contains("\t6\r\nSecond"));
    }

    #[test]
    fn line_duration_length_empty_load_fails() {
        let empty = vec!["".to_string()];
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectLineDurationLength
                .load_subtitle(&mut subtitle, &empty, "clip.txt")
                .is_err()
        );
    }

    #[test]
    fn line_duration_length_header_only_fails() {
        let header_only = vec![
            "Title: Test".to_string(),
            "Duration: 00:00:01:00".to_string(),
            "#\tIn\tOut\tDuration\tLength".to_string(),
        ];
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitectLineDurationLength
                .load_subtitle(&mut subtitle, &header_only, "clip.txt")
                .is_err()
        );
    }

    // --- Cross-variant non-detection tests ---

    #[test]
    fn variants_do_not_detect_each_other() {
        let explicit = vec!["00:02:10.354\t00:02:13.047\t00:00:02.693\thello".to_string()];
        let tabs = vec!["00:02:09:34\t00:02:13:07\thello".to_string()];
        let line_num = vec!["0001  00:04:10:92  00:04:13:32    \thello".to_string()];

        assert!(!SonyDvdArchitectTabs.is_mine(&explicit, "clip.sub"));
        assert!(!SonyDvdArchitectWithLineNumbers.is_mine(&explicit, "clip.sub"));
        assert!(!SonyDvdArchitect.is_mine(&explicit, "clip.sub"));

        assert!(!SonyDvdArchitectExplicitDuration.is_mine(&tabs, "clip.sub"));
        assert!(!SonyDvdArchitectWithLineNumbers.is_mine(&tabs, "clip.sub"));
        assert!(!SonyDvdArchitect.is_mine(&tabs, "clip.sub"));

        assert!(!SonyDvdArchitectExplicitDuration.is_mine(&line_num, "clip.sub"));
        assert!(!SonyDvdArchitectTabs.is_mine(&line_num, "clip.sub"));
        assert!(!SonyDvdArchitect.is_mine(&line_num, "clip.sub"));
    }

    #[test]
    fn frame_clock_parsing_rejects_invalid_frames() {
        // At 23.976 fps, max frame is 23
        assert!(parse_frame_clock("00:00:01:24", LINE_DURATION_FRAME_RATE).is_none());
        // Minutes >= 60 rejected
        assert!(parse_frame_clock("00:60:00:00", LINE_DURATION_FRAME_RATE).is_none());
        // Seconds >= 60 rejected
        assert!(parse_frame_clock("00:00:60:00", LINE_DURATION_FRAME_RATE).is_none());
    }

    #[test]
    fn ms_clock_parsing_rejects_invalid() {
        assert!(parse_clock_ms("00:60:00.000").is_none());
        assert!(parse_clock_ms("00:00:60.000").is_none());
        assert!(parse_clock_ms("00:00:00.1000").is_none());
    }

    #[test]
    fn centisecond_clock_parsing_rejects_invalid() {
        assert!(SonyDvdArchitect::parse_clock("00:60:00:00").is_none());
        assert!(SonyDvdArchitect::parse_clock("00:00:60:00").is_none());
    }
}
