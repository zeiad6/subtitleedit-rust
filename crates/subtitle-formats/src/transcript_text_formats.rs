//! Wave 15 transcript text formats (formats B).
//!
//! C# references (in `/root/Downloads/Subtitle/src/libse/SubtitleFormats/`):
//! - `YouTubeTranscript.cs` (`.txt`, "YouTube Transcript")
//! - `YouTubeTranscriptOneLine.cs` (`.txt`, "YouTube Transcript one line")
//! - `WhisperRaw.cs` (`.txt`, "Whisper Raw")
//! - `WhisperRaw2.cs` (`.txt`, "Whisper Raw 2")
//!
//! Implemented and registered: YouTube Transcript, YouTube Transcript one
//! line, Whisper Raw and Whisper Raw 2.
//!
//! Deliberately left undone: `OtterAi`, `NVivoTranscript`, `InqScribe`,
//! `Titra`, `SmartTitler`, `CaptionAssistant`, `Cappella` and `CaptionsInc`
//! (XML, frame-clock and binary formats whose C# loaders depend on global
//! frame-rate configuration or byte-level parsing that no other module in
//! this crate provides).
//!
//! # Documented differences / limits
//!
//! - The crate convention is `\n` for line breaks where the C# writer used
//!   `Environment.NewLine`.
//! - `HtmlUtil.RemoveHtmlTags` is approximated with the crate's
//!   `strip_html_tags`.
//! - C# `Utilities.AutoBreakLine` is approximated with a small midpoint
//!   space split.
//! - C# `Subtitle.Renumber` is reproduced with an explicit renumber pass.
//! - C# `Subtitle.RecalculateDisplayTimes` / `FixOverlappingDisplayTimes`
//!   do not run; end times are derived from the following cue's start
//!   (next start minus 1 ms; the last cue gets a display duration).

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{optimal_display_milliseconds, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Re-number the paragraphs 1..n, like C# `Subtitle.Renumber`.
fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// Derive end times from the next cue's start (next start minus 1 ms) and
/// give the last cue a display duration.
fn finish_times(subtitle: &mut Subtitle) {
    let count = subtitle.paragraphs.len();
    for index in 0..count {
        let start = subtitle.paragraphs[index].start_time.total_milliseconds();
        let end = if index + 1 < count {
            subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds()
                - 1.0
        } else {
            start + optimal_display_milliseconds(&subtitle.paragraphs[index].text, 14.7)
        };
        subtitle.paragraphs[index].end_time = TimeCode::new(end.max(start));
    }
}

/// Approximation of C# `Utilities.AutoBreakLine`: trim, collapse internal
/// whitespace to single spaces, and split a long line once near the middle
/// space.
fn auto_break_line(text: &str) -> String {
    const MAX_LENGTH: usize = 43;
    const MERGE_LINES_SHORTER_THAN: usize = 33;

    if text.is_empty() {
        return String::new();
    }
    let replaced = text.replace('\u{00A0}', " ");
    if !replaced.contains(' ') && !replaced.contains('\n') {
        return replaced;
    }
    let mut single_line = replaced
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', " ");
    while single_line.contains("  ") {
        single_line = single_line.replace("  ", " ");
    }
    single_line = single_line.trim().to_string();
    if single_line.is_empty() {
        return single_line;
    }
    if single_line.chars().count() < MERGE_LINES_SHORTER_THAN {
        return single_line;
    }
    let chars: Vec<char> = single_line.chars().collect();
    if chars.len() <= MAX_LENGTH {
        if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
            let left: String = chars[..split_at].iter().collect();
            let right: String = chars[split_at + 1..].iter().collect();
            return format!(
                "{}\n{}",
                left.trim_end_matches(' '),
                right.trim_start_matches(' ')
            );
        }
        return single_line;
    }
    if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
        let left: String = chars[..split_at].iter().collect();
        let right: String = chars[split_at + 1..].iter().collect();
        return format!(
            "{}\n{}",
            left.trim_end_matches(' '),
            right.trim_start_matches(' ')
        );
    }
    single_line
}

fn nearest_space(chars: &[char], middle: usize) -> Option<usize> {
    for offset in 0..=middle {
        let left = middle.checked_sub(offset)?;
        if chars.get(left) == Some(&' ') {
            return Some(left);
        }
        let right = middle.checked_add(offset)?;
        if chars.get(right) == Some(&' ') {
            return Some(right);
        }
    }
    None
}

/// Remove a markdown bold wrapper around a time code, C# `RemoveMarkdownBold`.
fn strip_markdown_bold(s: &str) -> String {
    if s.len() > 4 && s.starts_with("**") && s.ends_with("**") {
        return s[2..s.len() - 2].trim().to_string();
    }
    s.trim().to_string()
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn digits_in_range(s: &str, min: usize, max: usize) -> bool {
    s.len() >= min && s.len() <= max && all_digits(s)
}

fn digits_exact(s: &str, count: usize) -> bool {
    s.len() == count && all_digits(s)
}

// ---------------------------------------------------------------------------
// YouTube Transcript
// ---------------------------------------------------------------------------

/// YouTube Transcript (`.txt`) — "YouTube Transcript".
///
/// Lines are either a time code (`0:07`, `1:01:01`, optionally wrapped in
/// markdown bold) or the text of the cue that follows it.
#[derive(Debug)]
pub struct YouTubeTranscript;

/// YouTube Transcript one line (`.txt`) — "YouTube Transcript one line".
#[derive(Debug)]
pub struct YouTubeTranscriptOneLine;

impl YouTubeTranscript {
    /// C# `RegexTimeCodes` (`^\d{1,3}:\d\d$`).
    fn is_short_timecode(s: &str) -> bool {
        let parts: Vec<&str> = s.split(':').collect();
        parts.len() == 2 && digits_in_range(parts[0], 1, 3) && digits_exact(parts[1], 2)
    }

    /// C# `RegexTimeCodesHours` (`^\d{1,2}:\d{1,3}:\d\d$`).
    fn is_hours_timecode(s: &str) -> bool {
        let parts: Vec<&str> = s.split(':').collect();
        parts.len() == 3
            && digits_in_range(parts[0], 1, 2)
            && digits_in_range(parts[1], 1, 3)
            && digits_exact(parts[2], 2)
    }

    fn decode_short(s: &str) -> Option<TimeCode> {
        let parts: Vec<&str> = s.split(':').collect();
        let minutes: i64 = parts[0].parse().ok()?;
        let seconds: i64 = parts[1].parse().ok()?;
        if minutes < 0 || !(0..=59).contains(&seconds) {
            return None;
        }
        Some(TimeCode::new(
            ((minutes * 60) + seconds) as f64 * TimeCode::BASE_UNIT,
        ))
    }

    fn decode_hours(s: &str) -> Option<TimeCode> {
        let parts: Vec<&str> = s.split(':').collect();
        let hours: i64 = parts[0].parse().ok()?;
        let minutes: i64 = parts[1].parse().ok()?;
        let seconds: i64 = parts[2].parse().ok()?;
        if hours < 0 || !(0..=59).contains(&minutes) || !(0..=59).contains(&seconds) {
            return None;
        }
        Some(TimeCode::new(
            ((hours * 3600 + minutes * 60 + seconds) as f64) * TimeCode::BASE_UNIT,
        ))
    }

    fn encode_time_code(time: &TimeCode) -> String {
        let total = time.total_milliseconds();
        let hours = (total / 3_600_000.0).floor() as i64;
        let minutes = ((total % 3_600_000.0) / 60_000.0).floor() as i64;
        let seconds = ((total % 60_000.0) / 1000.0).floor() as i64;
        if hours > 0 {
            format!("{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("{}:{seconds:02}", minutes)
        }
    }

    /// C# `IsSpokenTimeCode`.
    fn is_spoken_time_code(s: &str, time: &TimeCode) -> bool {
        if s.is_empty() || s.chars().count() > 80 {
            return false;
        }
        let total = time.total_milliseconds();
        let hours = (total / 3_600_000.0).floor() as i64;
        let minutes = ((total % 3_600_000.0) / 60_000.0).floor() as i64;
        let seconds = ((total % 60_000.0) / 1000.0).floor() as i64;
        let mut expected: Vec<i64> = Vec::new();
        if hours != 0 {
            expected.push(hours);
        }
        if minutes != 0 {
            expected.push(minutes);
        }
        if seconds != 0 {
            expected.push(seconds);
        }
        if expected.is_empty() {
            expected.push(0);
        }
        let mut numbers: Vec<i64> = Vec::new();
        let mut current: i64 = -1;
        for ch in s.chars() {
            if ch.is_ascii_digit() {
                let digit = ch.to_digit(10).unwrap_or(0) as i64;
                current = if current < 0 {
                    digit
                } else {
                    current * 10 + digit
                };
                if current > 9999 {
                    return false;
                }
            } else if current >= 0 {
                numbers.push(current);
                current = -1;
            }
        }
        if current >= 0 {
            numbers.push(current);
        }
        !(numbers.len() != expected.len() || numbers.iter().zip(&expected).any(|(a, b)| a != b))
    }
}

impl SubtitleFormat for YouTubeTranscript {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "YouTube Transcript"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        match self.load_subtitle(&mut subtitle, lines, file_name) {
            Ok(()) => !subtitle.paragraphs.is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut current: Option<usize> = None;
        let mut after_time_code = false;
        // (paragraph index, line) for "spoken time code" lines.
        let mut skipped_spoken: Vec<(usize, String)> = Vec::new();
        for line in lines {
            let s = strip_markdown_bold(line);
            if Self::is_short_timecode(&s) || Self::is_hours_timecode(&s) {
                let start = if Self::is_short_timecode(&s) {
                    Self::decode_short(&s)
                } else {
                    Self::decode_hours(&s)
                }
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {s:?}")))?;
                let index = subtitle.paragraphs.len();
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, String::new(), start, start));
                current = Some(index);
                after_time_code = true;
                continue;
            }
            if s.trim().is_empty() {
                // skip these lines
                continue;
            }
            let is_spoken = after_time_code
                && current.is_some()
                && Self::is_spoken_time_code(&s, &subtitle.paragraphs[current.unwrap()].start_time);
            after_time_code = false;
            if is_spoken {
                skipped_spoken.push((current.unwrap(), s));
            } else if let Some(index) = current {
                if subtitle.paragraphs[index].text.is_empty() {
                    subtitle.paragraphs[index].text = s;
                } else {
                    let text = subtitle.paragraphs[index].text.clone();
                    subtitle.paragraphs[index].text = format!("{text}\n{s}");
                }
            }
        }
        // A "spoken time code" line that was the only text was real text after all.
        for (index, line) in skipped_spoken {
            if subtitle.paragraphs[index].text.is_empty() {
                subtitle.paragraphs[index].text = line;
            }
        }
        for paragraph in subtitle.paragraphs.iter_mut() {
            paragraph.text = auto_break_line(&paragraph.text);
        }
        renumber(subtitle);
        finish_times(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text.replace('\n', " "));
            out.push_str(&format!(
                "{}\n{}",
                Self::encode_time_code(&paragraph.start_time),
                text
            ));
            out.push('\n');
        }
        Ok(out)
    }
}

impl YouTubeTranscriptOneLine {
    /// Length of a leading `^\d{1,3}:\d\d` prefix, if the line continues.
    fn short_time_prefix_len(line: &str) -> Option<usize> {
        let bytes = line.as_bytes();
        let mut index = 0usize;
        let mut digits = 0usize;
        while digits < 3 && index < bytes.len() && bytes[index].is_ascii_digit() {
            digits += 1;
            index += 1;
        }
        if digits < 1 || index >= bytes.len() || bytes[index] != b':' {
            return None;
        }
        index += 1;
        if index + 2 > bytes.len()
            || !bytes[index].is_ascii_digit()
            || !bytes[index + 1].is_ascii_digit()
        {
            return None;
        }
        Some(index + 2)
    }

    /// Length of a leading `^\d{1,2}:\d\d:\d\d` prefix that is followed
    /// by a space or tab (C# `RegexTimeCodesHoursWithText`).
    fn hours_time_prefix_len(line: &str) -> Option<usize> {
        let bytes = line.as_bytes();
        let mut index = 0usize;
        let mut first = 0usize;
        while first < 2 && index < bytes.len() && bytes[index].is_ascii_digit() {
            first += 1;
            index += 1;
        }
        if first < 1 || index >= bytes.len() || bytes[index] != b':' {
            return None;
        }
        index += 1;
        if index + 2 > bytes.len()
            || !bytes[index].is_ascii_digit()
            || !bytes[index + 1].is_ascii_digit()
            || index + 2 >= bytes.len()
            || bytes[index + 2] != b':'
        {
            return None;
        }
        index += 3;
        if index + 2 > bytes.len()
            || !bytes[index].is_ascii_digit()
            || !bytes[index + 1].is_ascii_digit()
            || index + 2 >= bytes.len()
            || !(bytes[index + 2] == b' ' || bytes[index + 2] == b'\t')
        {
            return None;
        }
        Some(index + 2)
    }

    /// Split a line into (time code, text) when it starts with a time code
    /// and continues with text.
    fn take_time_with_text(line: &str) -> Option<(&str, &str)> {
        if let Some(len) = Self::hours_time_prefix_len(line)
            && len < line.len()
        {
            return Some((&line[..len], line[len..].trim()));
        }
        if let Some(len) = Self::short_time_prefix_len(line)
            && len < line.len()
        {
            return Some((&line[..len], line[len..].trim()));
        }
        None
    }
}

impl SubtitleFormat for YouTubeTranscriptOneLine {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "YouTube Transcript one line"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        match self.load_subtitle(&mut subtitle, lines, file_name) {
            Ok(()) => !subtitle.paragraphs.is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut current: Option<usize> = None;
        for line in lines {
            let s = strip_markdown_bold(line);
            if YouTubeTranscript::is_short_timecode(&s) || YouTubeTranscript::is_hours_timecode(&s)
            {
                let start = if YouTubeTranscript::is_short_timecode(&s) {
                    YouTubeTranscript::decode_short(&s)
                } else {
                    YouTubeTranscript::decode_hours(&s)
                }
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {s:?}")))?;
                let index = subtitle.paragraphs.len();
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, String::new(), start, start));
                current = Some(index);
                continue;
            }
            if let Some((time_code, text)) = Self::take_time_with_text(&s) {
                let start = if YouTubeTranscript::is_short_timecode(time_code) {
                    YouTubeTranscript::decode_short(time_code)
                } else {
                    YouTubeTranscript::decode_hours(time_code)
                }
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {time_code:?}")))?;
                let index = subtitle.paragraphs.len();
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text.to_string(), start, start));
                current = Some(index);
                continue;
            }
            if !s.trim().is_empty()
                && let Some(index) = current
            {
                let paragraph = &mut subtitle.paragraphs[index];
                if paragraph.text.is_empty() {
                    paragraph.text = s;
                } else {
                    let text = paragraph.text.clone();
                    paragraph.text = format!("{text}\n{s}");
                }
            }
        }
        for paragraph in subtitle.paragraphs.iter_mut() {
            paragraph.text = auto_break_line(&paragraph.text);
        }
        renumber(subtitle);
        finish_times(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text.replace('\n', " "));
            out.push_str(&format!(
                "{} {}",
                YouTubeTranscript::encode_time_code(&paragraph.start_time),
                text
            ));
            out.push('\n');
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Whisper Raw / Whisper Raw 2
// ---------------------------------------------------------------------------

/// Parse a Whisper Raw time code: `mm:ss.mmm` or `mm:ss:ff.mmm`.
fn parse_whisper_time(s: &str) -> Option<TimeCode> {
    let normalized = s.replace(',', ".");
    let (left, right) = normalized.split_once('.')?;
    let right: i64 = right.parse().ok()?;
    if !(0..=999).contains(&right) {
        return None;
    }
    let parts: Vec<&str> = left.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let total_ms = match parts.len() {
        2 => {
            let minutes: i64 = parts[0].parse().ok()?;
            let seconds: i64 = parts[1].parse().ok()?;
            if seconds > 59 {
                return None;
            }
            ((minutes * 60) + seconds) * 1000
        }
        _ => {
            let hours: i64 = parts[0].parse().ok()?;
            let minutes: i64 = parts[1].parse().ok()?;
            let seconds: i64 = parts[2].parse().ok()?;
            if minutes > 59 || seconds > 59 {
                return None;
            }
            ((hours * 3600) + (minutes * 60) + seconds) * 1000
        }
    };
    Some(TimeCode::new(total_ms as f64 + right as f64))
}

/// Format a time the way C# `TimeCode.ToString()` does: `HH:MM:SS,mmm`,
/// hours padded to at least two digits, comma decimal separator.
fn encode_whisper_time(time: &TimeCode) -> String {
    let total = (time.total_milliseconds().round() as i64).max(0);
    let ms = total % 1000;
    let whole_seconds = total / 1000;
    let seconds = whole_seconds % 60;
    let minutes = (whole_seconds / 60) % 60;
    let hours = whole_seconds / 3600;
    format!("{hours:02}:{minutes:02}:{seconds:02},{ms:03}")
}

/// Parse a Whisper Raw 2 time code: `1.5s`.
fn parse_whisper2_time(s: &str) -> Option<TimeCode> {
    let value = s.strip_suffix('s')?.parse::<f64>().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    Some(TimeCode::new(value * 1000.0))
}

/// Format a time as `1.50s` for the Whisper Raw 2 writer.
fn encode_whisper2_time(time: &TimeCode) -> String {
    format!("{:.2}s", time.total_seconds())
}

// ---------------------------------------------------------------------------
// Whisper Raw
// ---------------------------------------------------------------------------

/// Whisper Raw (`.txt`) — "Whisper Raw".
///
/// Cue lines look like `[00:07.500 --> 00:13.500] text`.
#[derive(Debug)]
pub struct WhisperRaw;

impl SubtitleFormat for WhisperRaw {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Whisper Raw"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        match self.load_subtitle(&mut subtitle, lines, file_name) {
            Ok(()) => !subtitle.paragraphs.is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let trimmed = line.trim();
            if !trimmed.starts_with('[') {
                continue;
            }
            let Some(close) = trimmed.find(']') else {
                continue;
            };
            let header = &trimmed[..=close];
            let inner = &header[1..close];
            let Some((start_text, end_text)) = inner.split_once(" --> ") else {
                continue;
            };
            let text = trimmed[close + 1..].trim();
            if text.is_empty() {
                continue;
            }
            let start = parse_whisper_time(start_text)
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {start_text:?}")))?;
            let end = parse_whisper_time(end_text)
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {end_text:?}")))?;
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text.to_string(), start, end));
        }
        subtitle.paragraphs.sort_by(|a, b| {
            a.start_time
                .total_milliseconds()
                .partial_cmp(&b.start_time.total_milliseconds())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text.replace('\n', " "));
            out.push_str(&format!(
                "[{} --> {}]   {}",
                encode_whisper_time(&paragraph.start_time),
                encode_whisper_time(&paragraph.end_time),
                text
            ));
            out.push('\n');
            out.push('\n');
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Whisper Raw 2
// ---------------------------------------------------------------------------

/// Whisper Raw 2 (`.txt`) — "Whisper Raw 2".
///
/// Cue lines look like `[1.5s -> 2.5s] text`.
#[derive(Debug)]
pub struct WhisperRaw2;

impl SubtitleFormat for WhisperRaw2 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Whisper Raw 2"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        match self.load_subtitle(&mut subtitle, lines, file_name) {
            Ok(()) => !subtitle.paragraphs.is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let trimmed = line.trim();
            if !trimmed.starts_with('[') {
                continue;
            }
            let Some(close) = trimmed.find(']') else {
                continue;
            };
            let header = &trimmed[..=close];
            let inner = &header[1..close];
            let Some((start_text, end_text)) = inner.split_once(" -> ") else {
                continue;
            };
            let text = trimmed[close + 1..].trim();
            if text.is_empty() {
                continue;
            }
            let start = parse_whisper2_time(start_text)
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {start_text:?}")))?;
            let end = parse_whisper2_time(end_text)
                .ok_or_else(|| FormatError::LoadFailed(format!("bad time code {end_text:?}")))?;
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text.to_string(), start, end));
        }
        subtitle.paragraphs.sort_by(|a, b| {
            a.start_time
                .total_milliseconds()
                .partial_cmp(&b.start_time.total_milliseconds())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text.replace('\n', " "));
            out.push_str(&format!(
                "[{} -> {}]   {}",
                encode_whisper2_time(&paragraph.start_time),
                encode_whisper2_time(&paragraph.end_time),
                text
            ));
            out.push('\n');
            out.push('\n');
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FormatRegistry, SubtitleFormat};

    fn lines(source: &str) -> Vec<String> {
        source.lines().map(str::to_string).collect()
    }

    fn load(format: &dyn SubtitleFormat, source: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .expect("load ok");
        subtitle
    }

    #[test]
    fn youtube_transcript_detects_and_parses() {
        let format = YouTubeTranscript;
        let source = "0:07\nHello world\n0:07:05\nSecond cue\n";
        assert!(format.is_mine(&lines(source), "a.txt"));
        assert!(!format.is_mine(&lines("Hello\nWorld"), "a.txt"));
        let subtitle = load(&format, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            7000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second cue");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            425000.0
        );
        // writer: one line per cue, time code, newline, text, newline.
        let text = format.to_text(&subtitle, "t".to_string()).unwrap();
        assert!(text.contains("0:07\nHello world\n"), "got: {text:?}");
        // markdown bold time code and a "spoken time code" line.
        let bold = "**0:07**\n7 seconds\nHello bold\n";
        let subtitle = load(&format, bold);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello bold");
    }

    #[test]
    fn youtube_transcript_one_line_detects_and_parses() {
        let format = YouTubeTranscriptOneLine;
        let source = "0:07 Hello world\n1:01:01 Second cue\n";
        assert!(format.is_mine(&lines(source), "a.txt"));
        assert!(!format.is_mine(&lines("Hello\nWorld"), "a.txt"));
        let subtitle = load(&format, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "Second cue");
        let text = format.to_text(&subtitle, "t".to_string()).unwrap();
        assert!(text.contains("0:07 Hello world\n"), "got: {text:?}");
    }

    #[test]
    fn whisper_raw_detects_and_parses() {
        let format = WhisperRaw;
        let source = "[00:07.500 --> 00:13.500] Hello\n[00:20.000 --> 00:25.000] Second\n";
        assert!(format.is_mine(&lines(source), "a.txt"));
        assert!(!format.is_mine(&lines("Hello\nWorld"), "a.txt"));
        let subtitle = load(&format, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            7500.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            13500.0
        );
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            20000.0
        );
        let text = format.to_text(&subtitle, "t".to_string()).unwrap();
        assert!(
            text.contains("[00:00:07,500 --> 00:00:13,500]   Hello"),
            "got: {text:?}"
        );
    }

    #[test]
    fn whisper_raw2_detects_and_parses() {
        let format = WhisperRaw2;
        let source = "[1.5s -> 2.5s] Hello\n[3.0s -> 4.0s] Second\n";
        assert!(format.is_mine(&lines(source), "a.txt"));
        assert!(!format.is_mine(&lines("Hello\nWorld"), "a.txt"));
        let subtitle = load(&format, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3000.0
        );
        let text = format.to_text(&subtitle, "t".to_string()).unwrap();
        assert!(text.contains("[1.50s -> 2.50s]   Hello"), "got: {text:?}");
    }

    #[test]
    fn malformed_inputs_do_not_panic() {
        let srt = lines("1\n00:00:01,000 --> 00:00:02,000\nHello");
        let hostile = vec![
            "[[[".to_string(),
            "0:99".to_string(),
            "1:2:3:4".to_string(),
            "[x --> y] z".to_string(),
            "[1 -> 2] ".to_string(),
            String::new(),
        ];
        let formats: Vec<Box<dyn SubtitleFormat>> = vec![
            Box::new(YouTubeTranscript),
            Box::new(YouTubeTranscriptOneLine),
            Box::new(WhisperRaw),
            Box::new(WhisperRaw2),
        ];
        for format in formats {
            let mut subtitle = Subtitle::empty();
            assert!(format.load_subtitle(&mut subtitle, &srt, "a.txt").is_ok());
            let mut subtitle = Subtitle::empty();
            let _ = format.load_subtitle(&mut subtitle, &hostile, "a.txt");
            // to_text on an empty subtitle must not panic either.
            let text = format.to_text(&Subtitle::empty(), "t".to_string()).unwrap();
            assert!(text.is_empty());
        }
    }

    #[test]
    fn edge_cases_create_empty_or_skip_cues() {
        // YouTubeTranscript: a bare time code creates a cue with empty text.
        let format = YouTubeTranscript;
        let subtitle = load(&format, "0:07\nHello\n1:01:01\n");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert!(subtitle.paragraphs[1].text.is_empty());
        // YouTubeTranscriptOneLine: bare time codes create cues with empty
        // text.
        let format = YouTubeTranscriptOneLine;
        let subtitle = load(&format, "0:07\n1:01:01\n");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert!(subtitle.paragraphs[0].text.is_empty());
        assert!(subtitle.paragraphs[1].text.is_empty());
        // WhisperRaw: a cue without text is skipped; one with text is kept.
        let format = WhisperRaw;
        let subtitle = load(
            &format,
            "[00:07.500 --> 00:13.500]\n[00:07.500 --> 00:13.500] Hello\n",
        );
        assert_eq!(subtitle.paragraphs.len(), 1);
        // WhisperRaw2: a cue without text is skipped.
        let format = WhisperRaw2;
        let subtitle = load(&format, "[1.5s -> 2.5s]\n[1.5s -> 2.5s] Hello\n");
        assert_eq!(subtitle.paragraphs.len(), 1);
    }

    #[test]
    fn the_registry_lists_the_wave15_format_b_ids() {
        let ids = FormatRegistry::format_ids();
        let names: Vec<&str> = ids.iter().map(|id| id.name.as_str()).collect();
        assert!(names.contains(&"YouTube Transcript"));
        assert!(names.contains(&"YouTube Transcript one line"));
        assert!(names.contains(&"Whisper Raw"));
        assert!(names.contains(&"Whisper Raw 2"));
    }
}
