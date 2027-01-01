//! DVDSubtitle (`.sub`), DVD Subtitle System (`.txt`) and DV Subtitle
//! (`.dv`) readers/writers.
//!
//! The C# references are `DvdSubtitle.cs`, `DvdSubtitleSystem.cs` and
//! `DvSubtitle.cs`.
//!
//! - DVDSubtitle is a `{HEAD ...}` block followed by `{T hh:mm:ss:ff`, text
//!   and `}` cue blocks. The writer emits each cue twice: once carrying the
//!   text, once with empty text as an end-time marker. The reader gives every
//!   paragraph the start time of the block that follows it (the marker), then
//!   removes the empty marker paragraphs - exactly the C# algorithm.
//! - DVD Subtitle System is one line per cue:
//!   `hh:mm:ss:ff hh:mm:ss:ff text`, with `//` joining the lines of a cue.
//!   Times are frames at the C# default rate. Its `IsMine` rejects a file
//!   containing `#INPOINT OUTPOINT PATH` (a Pinnacle Impression file).
//!   The C# comment sketches a continuation line under a cue, but
//!   `LoadSubtitle` never appends one: a non-cue line of at least 24
//!   characters is silently ignored, and a shorter non-blank line costs 10
//!   errors. The port follows the code, not the comment.
//! - DV Subtitle is not time-based in C# (`IsTimeBased => false`): it is
//!   `c 1 <8-digit start frame> <8-digit end frame> <text> 0`, with Serbian
//!   Latin digraphs and diacritics escaped to single ASCII characters and
//!   the lines of a cue quoted with `'...'`. The Rust [`SubtitleFormat`]
//!   trait has no `is_time_based` member, so this limitation cannot be
//!   expressed: a DV file still arrives as frame numbers converted at the
//!   default frame rate, and a caller cannot tell from the trait that the
//!   source was non-time-based.
//!
//! # Documented deviations from C#
//!
//! - A load that yields no paragraphs returns [`FormatError::LoadFailed`],
//!   the crate convention (see e.g. `subviewer.rs`). The C# loaders leave an
//!   empty subtitle instead and report through `ErrorCount`; detection here
//!   still reproduces the C# rule (paragraph count greater than error count)
//!   from an internal parse, including DvdSubtitleSystem's 10-point charge
//!   per short line and DvSubtitle counting blank lines as errors.
//! - Writers emit `\n` ([`NEWLINE`]), not `Environment.NewLine` and not the
//!   literal `\r\n` joins inside the C# DVDSubtitle writer format.
//! - Digits are ASCII only. The C# regex `\d` also matches other Unicode
//!   decimal digits, which a cue written with them would carry; no Rust
//!   reader in this crate accepts those.
//! - Writer times are clamped at zero, and a parsed total beyond
//!   `TimeCode::MAX_SUPPORTED_TOTAL_MILLIS` is an error rather than the
//!   C# `TimeSpan` behaviour. All arithmetic is checked, so hostile digit
//!   strings count as errors instead of overflowing.
//! - DVD Subtitle System strips markup with the crate's
//!   `remove_ssa_tags` + `strip_html_tags` pair instead of the full
//!   `HtmlUtil.RemoveHtmlTags(..., true)`, whose `<box>`/`<v...>`/`<c...>`
//!   special cases and invalid-italic repair are not reproduced.
//! - DV Subtitle's uppercase adjustments use `char::is_uppercase` where the
//!   C# regexes use `\p{Lu}`; the sets differ for a few titlecase code
//!   points.
//! - The frame rate is the C# default 23.976 (converted through the exact
//!   NTSC rate by the `text` helpers on read), not the current project
//!   frame rate the C# code reads from settings.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    NEWLINE, frames_to_milliseconds_at, frames_to_milliseconds_max_999_at, remove_ssa_tags,
    split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by both directions.
const FRAME_RATE: f64 = 23.976;

/// The largest parsed total this crate accepts, in milliseconds.
const MAX_TOTAL_MILLIS: i64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS as i64;

/// The `{HEAD ...}` block the DVDSubtitle writer emits. The C# writer writes
/// it verbatim and ignores the subtitle title.
const DVD_SUBTITLE_HEADER: &str = "{HEAD
DISCID=
DVDTITLE=
CODEPAGE=1250
FORMAT=ASCII
LANG=
TITLE=1
ORIGINAL=ORIGINAL
AUTHOR=
WEB=
INFO=
LICENSE=
}";

/// Exactly the ASCII digits of `text` as an integer, nothing else.
fn parse_digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `hours`/`minutes`/`seconds`/`millis` to total milliseconds, checked, and
/// rejected past the supported maximum. Over-range fields carry into the
/// next unit, as the C# `TimeCode` constructor carries them.
fn checked_total_millis(hours: i64, minutes: i64, seconds: i64, millis: i64) -> Option<i64> {
    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)?;
    if (0..=MAX_TOTAL_MILLIS).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// Split a time into whole hours, minutes, seconds and milliseconds, the
/// components the C# `TimeSpan` properties report. Negative times clamp to
/// zero; hours are not capped at 99 here (callers format with a two-digit
/// minimum width, as C# `{0:00}` does).
fn split_clock(time: &TimeCode) -> (i64, i64, i64, i64) {
    // TimeCode.TimeSpan rounds to a tick before the components are read.
    let total = (time.total_milliseconds().max(0.0) * 10_000.0).round() / 10_000.0;
    let total = total.trunc() as i64;
    (
        total / 3_600_000,
        (total / 60_000) % 60,
        (total / 1_000) % 60,
        total % 1_000,
    )
}

/// Number cues from one, the C# `Subtitle.Renumber`.
fn renumber(paragraphs: &mut [Paragraph]) {
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// DVDSubtitle (`.sub`).
#[derive(Debug)]
pub struct DvdSubtitle;

impl DvdSubtitle {
    /// The C# `^\{T \d+:\d+:\d+:\d+$` shape: a `{T ` line holding four
    /// non-empty digit groups (ASCII digits in this port).
    fn has_time_line_shape(line: &str) -> bool {
        let Some(rest) = line.strip_prefix("{T ") else {
            return false;
        };
        !rest.is_empty()
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b':')
            && rest.split(':').count() == 4
            && rest.split(':').all(|part| !part.is_empty())
    }

    /// The start time of a `{T ...` line in milliseconds. The last field is
    /// hundredths when it has exactly two digits (`27` becomes 270 ms) and
    /// raw milliseconds otherwise, as in C#.
    fn line_time_millis(line: &str) -> Option<i64> {
        let rest = line.strip_prefix("{T ")?;
        let mut parts = rest.split(':');
        let hours = parse_digits(parts.next()?)?;
        let minutes = parse_digits(parts.next()?)?;
        let seconds = parse_digits(parts.next()?)?;
        let last = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        let mut millis = parse_digits(last)?;
        if last.len() == 2 {
            millis = millis.checked_mul(10)?;
        }
        checked_total_millis(hours, minutes, seconds, millis)
    }

    /// Parse the lines and report how many matched-but-unparseable time
    /// lines there were, the two numbers C# detection compares.
    fn parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        let mut text_on = false;
        let mut text = String::new();
        let mut start_millis: i64 = 0;

        for line in lines {
            if text_on {
                if line.trim() == "}" {
                    // The C# code's `end` variable is never assigned, so a
                    // paragraph is created with a zero end; the pass below
                    // overwrites it with the next block's start.
                    let paragraph_text = std::mem::take(&mut text);
                    paragraphs.push(Paragraph::new(
                        0,
                        paragraph_text,
                        TimeCode::new(start_millis as f64),
                        TimeCode::new(0.0),
                    ));
                    start_millis = 0;
                    text_on = false;
                } else if text.is_empty() {
                    // The C# join tests the accumulated text, so leading
                    // blank lines of a block drop out of the join.
                    text.push_str(line);
                } else {
                    text.push_str(NEWLINE);
                    text.push_str(line);
                }
            } else if Self::has_time_line_shape(line) {
                match Self::line_time_millis(line) {
                    Some(millis) => {
                        text_on = true;
                        start_millis = millis;
                    }
                    None => errors += 1,
                }
            }
            // Lines outside a block (the header, prose) are ignored.
        }

        for index in 0..paragraphs.len().saturating_sub(1) {
            let next_start = paragraphs[index + 1].start_time.total_milliseconds();
            paragraphs[index].end_time = TimeCode::new(next_start);
        }
        // `Subtitle.RemoveEmptyLines`: the empty end-marker blocks (and any
        // whitespace-only text) go away.
        paragraphs.retain(|paragraph| {
            !paragraph
                .text
                .chars()
                .all(|c| c.is_whitespace() || c.is_control())
        });
        renumber(&mut paragraphs);
        (paragraphs, errors)
    }

    /// `hh:mm:ss:ff` with the C# truncation `Milliseconds / 10`, no carry.
    fn format_clock(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = split_clock(time);
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            milliseconds / 10
        )
    }
}

impl SubtitleFormat for DvdSubtitle {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "DVDSubtitle"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // The C# base `IsMine`: load and compare counts, file name aside.
        let (paragraphs, errors) = Self::parse(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, errors) = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a DVDSubtitle cue"
            )));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(DVD_SUBTITLE_HEADER);
        output.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{{T {}\n{}\n}}",
                Self::format_clock(&paragraph.start_time),
                paragraph.text
            ));
            output.push_str(NEWLINE);
            // The empty end-marker block the C# writer emits per cue.
            output.push_str(&format!(
                "{{T {}\n\n}}",
                Self::format_clock(&paragraph.end_time)
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

/// DVD Subtitle System (`.txt`).
#[derive(Debug)]
pub struct DvdSubtitleSystem;

impl DvdSubtitleSystem {
    /// Exactly two ASCII digits.
    fn parse_two_digits(text: &str) -> Option<i64> {
        if text.len() != 2 {
            return None;
        }
        parse_digits(text)
    }

    /// One `hh:mm:ss:ff` clock through the C# `DecodeTimeCodeFramesFourParts`:
    /// the frame field converts at the default rate capped at 999 ms, and
    /// over-range minutes/seconds carry rather than reject.
    fn parse_clock(text: &str) -> Option<TimeCode> {
        let mut parts = text.split(':');
        let hours = Self::parse_two_digits(parts.next()?)?;
        let minutes = Self::parse_two_digits(parts.next()?)?;
        let seconds = Self::parse_two_digits(parts.next()?)?;
        let frames = Self::parse_two_digits(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        let whole = checked_total_millis(hours, minutes, seconds, 0)?;
        let frame_millis = frames_to_milliseconds_max_999_at(frames as f64, FRAME_RATE) as i64;
        let total = whole.checked_add(frame_millis)?;
        if total > MAX_TOTAL_MILLIS {
            return None;
        }
        Some(TimeCode::new(total as f64))
    }

    /// One cue line: `hh:mm:ss:ff hh:mm:ss:ff text` with `//` for a line
    /// break inside the text. The shape is the C# regex
    /// `^\d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d `.
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        if line.as_bytes().get(11) != Some(&b' ') || line.as_bytes().get(23) != Some(&b' ') {
            return None;
        }
        let start = Self::parse_clock(line.get(0..11)?)?;
        let end = Self::parse_clock(line.get(12..23)?)?;
        let text = line.get(24..)?.trim().replace("//", NEWLINE);
        Some((start, end, text))
    }

    /// Parse the lines and report the error count detection compares
    /// against: 10 per non-blank line shorter than 24 characters, nothing
    /// for blank lines or for longer lines that are not cues.
    fn parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            // The C# `line.Length` is counted in UTF-16 code units.
            if line.chars().map(char::len_utf16).sum::<usize>() < 24 {
                errors += 10;
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            }
        }
        renumber(&mut paragraphs);
        (paragraphs, errors)
    }

    /// `hh:mm:ss:ff` with the C# `MillisecondsToFramesMaxFrameRate` frame
    /// field: rounded and clamped at the frame rate, never carried.
    fn format_clock(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = split_clock(time);
        let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / FRAME_RATE))
            .round()
            .clamp(0.0, (FRAME_RATE - 0.01).floor()) as i64;
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
    }
}

impl SubtitleFormat for DvdSubtitleSystem {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "DVD Subtitle System"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .iter()
            .any(|line| line.contains("#INPOINT OUTPOINT PATH"))
        {
            return false; // Pinnacle Impression
        }
        let (paragraphs, errors) = Self::parse(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, errors) = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a DVD Subtitle System cue"
            )));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let joined = paragraph
                .text
                .replace("\r\n", "//")
                .replace(['\r', '\n'], "//");
            let cleaned = strip_html_tags(&remove_ssa_tags(&joined, false, false));
            output.push_str(&format!(
                "{} {} {}",
                Self::format_clock(&paragraph.start_time),
                Self::format_clock(&paragraph.end_time),
                cleaned
            ));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// DV Subtitle (`.dv`).
#[derive(Debug)]
pub struct DvSubtitle;

impl DvSubtitle {
    /// The C# line shape `^c 1 \d{8} \d{8} .+`: fixed ASCII prefix and two
    /// 8-digit frame fields, then at least one character of text.
    fn is_cue_shape(line: &str) -> bool {
        let bytes = line.as_bytes();
        bytes.len() > 22
            && line.starts_with("c 1 ")
            && bytes[4..12].iter().all(u8::is_ascii_digit)
            && bytes[12] == b' '
            && bytes[13..21].iter().all(u8::is_ascii_digit)
            && bytes[21] == b' '
    }

    /// One cue line to its times (frames at the default rate) and text.
    fn parse_cue(line: &str) -> Option<(f64, f64, String)> {
        if !Self::is_cue_shape(line) {
            return None;
        }
        let mut fields = line.split_whitespace();
        fields.next()?;
        fields.next()?;
        let start = parse_digits(fields.next()?)?;
        let end = parse_digits(fields.next()?)?;
        let text = Self::read_text(line.get(22..)?);
        Some((
            frames_to_milliseconds_at(start as f64, FRAME_RATE),
            frames_to_milliseconds_at(end as f64, FRAME_RATE),
            text,
        ))
    }

    /// Milliseconds to a whole-file frame number, rounding half away from
    /// zero as the C# `MillisecondsToFrames` does.
    fn milliseconds_to_frames(milliseconds: f64) -> i64 {
        let total = milliseconds.max(0.0);
        (total / (TimeCode::BASE_UNIT / FRAME_RATE)).round() as i64
    }

    /// Escape the Serbian Latin letters the format cannot carry, then quote
    /// each line of the text. A single-line text still gets a trailing
    /// ` ''`, which the reader turns into its closing line.
    fn write_text(input: &str) -> String {
        let text = input
            .replace("Đ", "\\")
            .replace("đ", "|")
            .replace("Dž", "Y")
            .replace("DŽ", "Y")
            .replace("dž", "y")
            .replace("dŽ", "y")
            .replace("Ž", "@")
            .replace("ž", "`")
            .replace("Lj", "Q")
            .replace("LJ", "Q")
            .replace("lj", "q")
            .replace("Nj", "W")
            .replace("NJ", "W")
            .replace("nj", "w")
            .replace("Ć", "]")
            .replace("ć", "}")
            .replace("Č", "^")
            .replace("č", "~")
            .replace("Š", "[")
            .replace("š", "{");
        let lines = split_lines(&text);
        let mut output = String::new();
        for line in &lines {
            if !output.is_empty() {
                output.push(' ');
            }
            output.push('\'');
            output.push_str(line);
            output.push('\'');
        }
        if lines.len() == 1 {
            output.push_str(" ''");
        }
        output
    }

    /// Undo [`Self::write_text`]: unescape, restore the all-caps digraphs
    /// next to uppercase letters, drop the trailing `0` field and unquote
    /// the lines.
    fn read_text(input: &str) -> String {
        let text = input
            .replace('\\', "Đ")
            .replace('|', "đ")
            .replace('@', "Ž")
            .replace('`', "ž")
            .replace('Q', "Lj")
            .replace('q', "lj")
            .replace('W', "Nj")
            .replace('w', "nj")
            .replace(']', "Ć")
            .replace('}', "ć")
            .replace('^', "Č")
            .replace('~', "č")
            .replace('Y', "Dž")
            .replace('y', "dž")
            .replace('[', "Š")
            .replace('{', "š");

        let text = uppercase_before_upper(&text, "ž", "Ž");
        let text = uppercase_after_double_upper(&text, "ž", "Ž");
        let text = uppercase_before_upper(&text, "Lj", "LJ");
        let text = uppercase_after_double_upper(&text, "Lj", "LJ");
        let text = uppercase_before_upper(&text, "Nj", "NJ");
        let text = uppercase_after_double_upper(&text, "Nj", "NJ");

        let trimmed = text.trim_end_matches('0').replace("' '", NEWLINE);
        let lines = split_lines(&trimmed);
        let mut output = String::new();
        for (index, raw_line) in lines.iter().enumerate() {
            let mut line = raw_line.trim();
            if index == 0 && line.starts_with('\'') {
                line = line.strip_prefix('\'').unwrap_or(line);
            } else if index + 1 == lines.len() && line.ends_with('\'') {
                line = line.strip_suffix('\'').unwrap_or(line);
            }
            output.push_str(line);
            output.push_str(NEWLINE);
        }
        output.trim().to_string()
    }
}

impl SubtitleFormat for DvSubtitle {
    fn extension(&self) -> &str {
        "dv"
    }

    fn name(&self) -> &str {
        "DV Subtitle"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut ok_count = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if !line.trim().is_empty() && Self::is_cue_shape(line) {
                ok_count += 1;
            } else {
                errors += 1;
            }
        }
        ok_count > errors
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
        let mut stopped_early = false;
        for line in lines {
            if !line.trim().is_empty() && Self::is_cue_shape(line) {
                match Self::parse_cue(line) {
                    Some((start, end, text)) => subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start),
                        TimeCode::new(end),
                    )),
                    None => errors += 1,
                }
            } else {
                errors += 1;
            }
            if errors > 25 {
                // The C# reader returns here, before its final renumber.
                stopped_early = true;
                break;
            }
        }
        if !stopped_early {
            renumber(&mut subtitle.paragraphs);
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a DV Subtitle cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "c 1 {:08} {:08} {} 0",
                Self::milliseconds_to_frames(paragraph.start_time.total_milliseconds()),
                Self::milliseconds_to_frames(paragraph.end_time.total_milliseconds()),
                Self::write_text(&paragraph.text)
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

/// Replace `needle` with `replacement` when an uppercase letter follows it,
/// consuming that letter, as the C# `ž(\p{Lu})`, `Lj(\p{Lu})` and
/// `Nj(\p{Lu})` regex replacements do.
fn uppercase_before_upper(text: &str, needle: &str, replacement: &str) -> String {
    let needle: Vec<char> = needle.chars().collect();
    let replacement: Vec<char> = replacement.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut output = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        if chars.len() - index > needle.len()
            && chars[index..index + needle.len()] == needle[..]
            && chars[index + needle.len()].is_uppercase()
        {
            output.extend_from_slice(&replacement);
            output.push(chars[index + needle.len()]);
            index += needle.len() + 1;
        } else {
            output.push(chars[index]);
            index += 1;
        }
    }
    output.iter().collect()
}

/// Replace `needle` with `replacement` when two uppercase letters precede
/// it, consuming all four, as the C# `(\p{Lu}\p{Lu})ž` (and `Lj`/`Nj`)
/// regex replacements do.
fn uppercase_after_double_upper(text: &str, needle: &str, replacement: &str) -> String {
    let needle: Vec<char> = needle.chars().collect();
    let replacement: Vec<char> = replacement.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut output = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        if index + 2 + needle.len() <= chars.len()
            && chars[index].is_uppercase()
            && chars[index + 1].is_uppercase()
            && chars[index + 2..index + 2 + needle.len()] == needle[..]
        {
            output.push(chars[index]);
            output.push(chars[index + 1]);
            output.extend_from_slice(&replacement);
            index += 2 + needle.len();
        } else {
            output.push(chars[index]);
            index += 1;
        }
    }
    output.iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{AdobeEncore, AdobeEncoreVariant, MicroDvd, Scenarist, Srt, SubViewer2};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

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

    fn load(format: &dyn SubtitleFormat, text: &str, file_name: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), file_name)
            .expect("the fixture loads");
        subtitle
    }

    const DVD_SUBTITLE_FIXTURE: &str = "{HEAD
DISCID=
DVDTITLE=
CODEPAGE=1250
FORMAT=ASCII
LANG=
TITLE=1
ORIGINAL=ORIGINAL
AUTHOR=
WEB=
INFO=
LICENSE=
}
{T 00:03:14:27
This is line one.
This is line two.
}
{T 00:03:23:10

}
{T 00:03:30:00
Second cue

blank line inside
}
{T 00:03:35:00

}
";

    #[test]
    fn dvd_subtitle_detects_its_blocks_and_parses_them() {
        assert_eq!(DvdSubtitle.name(), "DVDSubtitle");
        assert_eq!(DvdSubtitle.extension(), "sub");
        assert!(DvdSubtitle.is_mine(&lines(DVD_SUBTITLE_FIXTURE), "movie.sub"));
        assert!(DvdSubtitle.is_mine(&lines(DVD_SUBTITLE_FIXTURE), "any.txt"));

        let loaded = load(&DvdSubtitle, DVD_SUBTITLE_FIXTURE, "movie.sub");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(
            loaded.paragraphs[0].text,
            "This is line one.\nThis is line two."
        );
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            194_270.0
        );
        assert_eq!(
            loaded.paragraphs[0].end_time.total_milliseconds(),
            203_100.0
        );
        assert_eq!(loaded.paragraphs[1].text, "Second cue\n\nblank line inside");
        assert_eq!(
            loaded.paragraphs[1].start_time.total_milliseconds(),
            210_000.0
        );
        assert_eq!(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            215_000.0
        );
        assert_eq!(loaded.paragraphs[1].number, 2);
    }

    #[test]
    fn dvd_subtitle_round_trips_times_text_and_line_breaks() {
        let original = subtitle(&[
            ("Très bien\nمرحبا بالعالم", 1_510.0, 2_500.0),
            ("第二行", 4_000.0, 6_500.0),
        ]);
        let written = DvdSubtitle
            .to_text(&original, "ignored".to_string())
            .unwrap();
        assert!(written.starts_with("{HEAD\nDISCID=\n"), "{written:?}");
        assert!(written.contains("CODEPAGE=1250"), "{written:?}");
        assert!(
            written.contains("{T 00:00:01:51\nTrès bien\nمرحبا بالعالم\n}"),
            "{written:?}"
        );
        assert!(written.contains("{T 00:00:02:50\n\n}"), "{written:?}");

        let reloaded = load(&DvdSubtitle, &written, "movie.sub");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\nمرحبا بالعالم");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_510.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_500.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "第二行");
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            6_500.0
        );
        assert!(DvdSubtitle.is_mine(&lines(&written), "movie.sub"));
    }

    #[test]
    fn dvd_subtitle_an_unparseable_time_line_costs_one_error() {
        // One good cue pair is 1 paragraph after the empty markers are
        // removed; one overflowing time line makes it 1 > 1, which the C#
        // base detection rejects. Prose outside blocks costs nothing.
        let source = "{T 00:00:01:00\nHello\n}\n{T 00:00:02:00\n\n}\n\
                      a prose line the reader ignores\n\
                      {T 99999999999999999999:00:00:00\norphan\n}\n";
        let found = lines(source);
        assert!(!DvdSubtitle.is_mine(&found, "movie.sub"));
        let loaded = load(&DvdSubtitle, source, "movie.sub");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn dvd_subtitle_unclosed_and_whitespace_blocks_drop_out() {
        let unclosed = "{T 00:00:01:00\nnever closed\n";
        assert!(!DvdSubtitle.is_mine(&lines(unclosed), "movie.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            DvdSubtitle
                .load_subtitle(&mut subtitle, &lines(unclosed), "movie.sub")
                .is_err()
        );

        let whitespace_only = "{T 00:00:01:00\n   \n}\n{T 00:00:02:00\n\n}\n";
        assert!(!DvdSubtitle.is_mine(&lines(whitespace_only), "movie.sub"));
    }

    #[test]
    fn dvd_subtitle_an_empty_subtitle_writes_only_the_header() {
        let written = DvdSubtitle
            .to_text(&Subtitle::empty(), "title".to_string())
            .unwrap();
        assert!(written.starts_with("{HEAD\n"), "{written:?}");
        assert!(written.ends_with("LICENSE=\n}"), "{written:?}");
        assert!(!DvdSubtitle.is_mine(&lines(&written), "empty.sub"));

        let mut subtitle = Subtitle::empty();
        assert!(
            DvdSubtitle
                .load_subtitle(&mut subtitle, &[], "empty.sub")
                .is_err()
        );
    }

    const DVD_SYSTEM_FIXTURE: &str = "00:03:15:22 00:03:23:10 This is line one.//This is line two.\n\
                                      00:03:30:00 00:03:35:12 Second cue\n";

    #[test]
    fn dvd_subtitle_system_detects_and_parses_its_lines() {
        assert_eq!(DvdSubtitleSystem.name(), "DVD Subtitle System");
        assert_eq!(DvdSubtitleSystem.extension(), "txt");
        assert!(DvdSubtitleSystem.is_mine(&lines(DVD_SYSTEM_FIXTURE), "clip.txt"));

        let loaded = load(&DvdSubtitleSystem, DVD_SYSTEM_FIXTURE, "clip.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(
            loaded.paragraphs[0].text,
            "This is line one.\nThis is line two."
        );
        let frame_ms = |frames: f64| crate::text::frames_to_milliseconds_max_999_at(frames, 23.976);
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            195_000.0 + frame_ms(22.0)
        );
        assert_eq!(
            loaded.paragraphs[0].end_time.total_milliseconds(),
            203_000.0 + frame_ms(10.0)
        );
        assert_eq!(loaded.paragraphs[1].text, "Second cue");
        assert_eq!(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            215_000.0 + frame_ms(12.0)
        );
        assert_eq!(loaded.paragraphs[1].number, 2);
    }

    #[test]
    fn dvd_subtitle_system_round_trips_and_strips_markup_on_write() {
        let original = subtitle(&[
            ("<b>Bold</b> plain\nsecond line", 1_500.0, 3_250.0),
            ("مرحبا", 4_000.0, 6_000.0),
        ]);
        let written = DvdSubtitleSystem
            .to_text(&original, "clip".to_string())
            .unwrap();
        assert!(
            written.starts_with("00:00:01:12 00:00:03:06 Bold plain//second line\n"),
            "{written:?}"
        );
        assert!(!written.contains("<b>"), "{written:?}");

        let reloaded = load(&DvdSubtitleSystem, &written, "clip.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Bold plain\nsecond line");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            3_250.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "مرحبا");
        assert!(DvdSubtitleSystem.is_mine(&lines(&written), "clip.txt"));
    }

    #[test]
    fn dvd_subtitle_system_rejects_pinnacle_impression_files() {
        let pinnacle = vec![
            "#INPOINT OUTPOINT PATH".to_string(),
            "00:00:01:00 00:00:02:00 one".to_string(),
            "00:00:03:00 00:00:04:00 two".to_string(),
        ];
        assert!(!DvdSubtitleSystem.is_mine(&pinnacle, "clip.txt"));
    }

    #[test]
    fn dvd_subtitle_system_short_lines_cost_ten_errors_each() {
        // One cue against one short line: 1 paragraph is not > 10 errors.
        let one = vec![
            "00:00:01:00 00:00:02:00 one".to_string(),
            "short".to_string(),
        ];
        assert!(!DvdSubtitleSystem.is_mine(&one, "clip.txt"));

        // Eleven cues against one short line is a detection again.
        let mut many: Vec<String> = (1..=11)
            .map(|second| format!("00:00:{second:02}:00 00:00:{second:02}:12 cue {second}"))
            .collect();
        many.push("short".to_string());
        assert!(DvdSubtitleSystem.is_mine(&many, "clip.txt"));

        // Blank lines cost nothing, however many there are (this is the
        // trailing newline of a saved file), and a long non-cue line is
        // ignored rather than appended as a continuation.
        let with_blanks = vec![
            String::new(),
            "00:00:01:00 00:00:02:00 one".to_string(),
            "   ".to_string(),
            "a long prose line that follows the cue".to_string(),
            String::new(),
        ];
        assert!(DvdSubtitleSystem.is_mine(&with_blanks, "clip.txt"));
        let loaded = load(&DvdSubtitleSystem, &with_blanks.join("\n"), "clip.txt");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "one");
    }

    #[test]
    fn dvd_subtitle_system_an_empty_subtitle_writes_nothing() {
        assert_eq!(
            DvdSubtitleSystem
                .to_text(&Subtitle::empty(), "clip".to_string())
                .unwrap(),
            ""
        );
        assert!(!DvdSubtitleSystem.is_mine(&[], "clip.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            DvdSubtitleSystem
                .load_subtitle(&mut subtitle, &[], "clip.txt")
                .is_err()
        );
    }

    fn dv_frames(frames: f64) -> f64 {
        crate::text::frames_to_milliseconds_at(frames, 23.976)
    }

    #[test]
    fn dv_subtitle_detects_counts_blank_lines_as_errors() {
        assert_eq!(DvSubtitle.name(), "DV Subtitle");
        assert_eq!(DvSubtitle.extension(), "dv");
        let two = lines("c 1 00000024 00000072 'Hello' '' 0\nc 1 00000100 00000150 'Drugi' '' 0\n");
        assert!(DvSubtitle.is_mine(&two, "clip.dv"));
        // One cue plus the trailing blank line of a saved file: 1 > 1 fails.
        let one_and_blank = vec![
            "c 1 00000024 00000072 'Hello' '' 0".to_string(),
            String::new(),
        ];
        assert!(!DvSubtitle.is_mine(&one_and_blank, "clip.dv"));
        assert!(!DvSubtitle.is_mine(&[], "clip.dv"));
        assert!(!DvSubtitle.is_mine(&lines("garbage\nmore garbage\n"), "clip.dv"));
    }

    #[test]
    fn dv_subtitle_parses_frames_and_quoted_lines() {
        let source = "c 1 00000024 00000072 'Hello' '' 0\n\
                      c 1 00000100 00000150 'Prvi red' 'Drugi red' 0\n";
        let loaded = load(&DvSubtitle, source, "clip.dv");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            dv_frames(24.0)
        );
        assert_eq!(
            loaded.paragraphs[0].end_time.total_milliseconds(),
            dv_frames(72.0)
        );
        assert_eq!(loaded.paragraphs[1].text, "Prvi red\nDrugi red");
        assert_eq!(
            loaded.paragraphs[1].start_time.total_milliseconds(),
            dv_frames(100.0)
        );
        assert_eq!(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            dv_frames(150.0)
        );
        assert_eq!(loaded.paragraphs[1].number, 2);
    }

    #[test]
    fn dv_subtitle_escapes_serbian_diacritics_and_back() {
        let original = subtitle(&[("Đđ Dž Žž Ćć Čč Šš", dv_frames(24.0), dv_frames(72.0))]);
        let written = DvSubtitle.to_text(&original, "clip".to_string()).unwrap();
        assert_eq!(written, "c 1 00000024 00000072 '\\| Y @` ]} ^~ [{' '' 0");
        let reloaded = load(&DvSubtitle, &written, "clip.dv");
        assert_eq!(reloaded.paragraphs[0].text, "Đđ Dž Žž Ćć Čč Šš");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            dv_frames(24.0)
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            dv_frames(72.0)
        );

        // Every mapped letter and digraph as its own token, unescaped by
        // hand. Tokens stay apart, so no uppercase adjustment fires.
        let hand_written = "c 1 00000024 00000072 '\\ | Y y @ ` Q q W w ] } ^ ~ [ {' '' 0";
        let loaded = load(&DvSubtitle, hand_written, "clip.dv");
        assert_eq!(
            loaded.paragraphs[0].text,
            "Đ đ Dž dž Ž ž Lj lj Nj nj Ć ć Č č Š š"
        );
    }

    #[test]
    fn dv_subtitle_restores_all_caps_digraphs_next_to_uppercase() {
        // ` is the ž escape, Q the Lj escape and W the Nj escape.
        let source = "c 1 00000024 00000072 'a`A AB`a QABC ABQC WA Wb' '' 0";
        let loaded = load(&DvSubtitle, source, "clip.dv");
        assert_eq!(loaded.paragraphs[0].text, "aŽA ABŽa LJABC ABLJC NJA Njb");
    }

    #[test]
    fn dv_subtitle_round_trips_multiline_text_and_an_empty_subtitle() {
        let original = subtitle(&[
            ("Prvi red\nDrugi red", dv_frames(24.0), dv_frames(72.0)),
            ("مرحبا", dv_frames(100.0), dv_frames(150.0)),
        ]);
        let written = DvSubtitle.to_text(&original, "clip".to_string()).unwrap();
        assert!(
            written.starts_with("c 1 00000024 00000072 'Prvi red' 'Drugi red' 0\n"),
            "{written:?}"
        );
        assert!(
            written.contains("c 1 00000100 00000150 'مرحبا' '' 0"),
            "{written:?}"
        );
        assert!(DvSubtitle.is_mine(&lines(&written), "clip.dv"));

        let reloaded = load(&DvSubtitle, &written, "clip.dv");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Prvi red\nDrugi red");
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            dv_frames(72.0)
        );
        assert_eq!(reloaded.paragraphs[1].text, "مرحبا");

        assert_eq!(
            DvSubtitle
                .to_text(&Subtitle::empty(), "clip".to_string())
                .unwrap(),
            ""
        );
        let mut subtitle = Subtitle::empty();
        assert!(
            DvSubtitle
                .load_subtitle(&mut subtitle, &[], "clip.dv")
                .is_err()
        );
    }

    #[test]
    fn the_shared_extensions_are_settled_by_shape_not_stolen() {
        let dvd_lines = lines(DVD_SUBTITLE_FIXTURE);
        let subviewer_lines = lines("[INFORMATION]\n[SUBTITLE]\n00:00:01.00,00:00:02.00\nHello\n");
        let microdvd_lines = lines("{0}{48}Hello|world\n{48}{96}Second\n");
        let srt_lines = lines("1\n00:00:01,000 --> 00:00:04,000\nHello\n");
        let scenarist_lines = lines("0001\t00:00:01:00\t00:00:02:00\tHello\n");
        let system_lines = lines(DVD_SYSTEM_FIXTURE);

        // DVDSubtitle does not claim the other `.sub` shapes, and they do
        // not claim its blocks back.
        assert!(!DvdSubtitle.is_mine(&subviewer_lines, "a.sub"));
        assert!(!DvdSubtitle.is_mine(&microdvd_lines, "a.sub"));
        assert!(!SubViewer2.is_mine(&dvd_lines, "a.sub"));
        assert!(!MicroDvd.is_mine(&dvd_lines, "a.sub"));
        let detected = crate::FormatRegistry::detect_best(&dvd_lines, "a.sub")
            .expect("a format claims the DVDSubtitle blocks");
        assert_eq!(detected.name(), "DVDSubtitle");

        // DVD Subtitle System does not claim Scenarist's tabbed `.txt`
        // cues or a SubRip file, and Scenarist does not claim its lines.
        assert!(!DvdSubtitleSystem.is_mine(&scenarist_lines, "a.txt"));
        assert!(!DvdSubtitleSystem.is_mine(&srt_lines, "a.txt"));
        assert!(!Scenarist::new().is_mine(&system_lines, "a.txt"));
        // A System cue whose text carries the `//` line join is refused by
        // the Adobe Encore reader registered ahead of it.
        assert!(!AdobeEncore::new(AdobeEncoreVariant::Standard).is_mine(&system_lines, "a.txt"));

        // None of the three claims a SubRip file.
        for format_lines in [&srt_lines, &subviewer_lines, &microdvd_lines] {
            assert!(!DvdSubtitleSystem.is_mine(format_lines, "a.txt"));
            assert!(!DvSubtitle.is_mine(format_lines, "a.dv"));
        }
        assert!(!DvSubtitle.is_mine(&srt_lines, "a.dv"));
        assert!(!Srt.is_mine(&dvd_lines, "a.srt"));
        assert!(!Srt.is_mine(&system_lines, "a.srt"));

        let dv_lines =
            lines("c 1 00000024 00000072 'Hello' '' 0\nc 1 00000100 00000150 'Drugi' '' 0\n");
        let detected = crate::FormatRegistry::detect_best(&dv_lines, "a.dv")
            .expect("a format claims the DV lines");
        assert_eq!(detected.name(), "DV Subtitle");
    }

    #[test]
    fn hostile_input_never_panics_any_of_the_three() {
        let inputs: Vec<Vec<String>> = vec![
            vec![],
            vec![String::new()],
            vec!["\0\0\0".to_string(), "{T ".to_string(), "c 1 ".to_string()],
            vec![
                "{T 999999999999999999999999999999:00:00:00".to_string(),
                "text".to_string(),
                "}".to_string(),
            ],
            vec!["{T 00:00:01:00".to_string(), "unterminated".to_string()],
            vec![
                "c 1 99999999 99999999 '".to_string(),
                "c 1 0000000a 00000001 text 0".to_string(),
                "c 1 00000001 00000002 ''{{{{\"".to_string(),
            ],
            vec![
                "00:99:99:99 99:99:99:99 \u{1F600}".to_string(),
                "\u{FEFF}{T 00:00:01:00".to_string(),
            ],
            vec!["x".repeat(100_000)],
        ];
        let formats: Vec<Box<dyn SubtitleFormat>> = vec![
            Box::new(DvdSubtitle),
            Box::new(DvdSubtitleSystem),
            Box::new(DvSubtitle),
        ];
        for hostile_lines in &inputs {
            for format in &formats {
                let _ = format.is_mine(hostile_lines, "hostile.sub");
                let mut subtitle = Subtitle::empty();
                if format
                    .load_subtitle(&mut subtitle, hostile_lines, "hostile.sub")
                    .is_ok()
                {
                    let _ = format.to_text(&subtitle, "hostile".to_string());
                }
            }
        }

        // Extreme times on the writer side clamp or saturate, never panic.
        let extreme = subtitle(&[
            ("negative", -50_000.0, -1.0),
            ("huge", 1.0e20, f64::INFINITY),
            ("nan", f64::NAN, 0.0),
        ]);
        for format in &formats {
            assert!(format.to_text(&extreme, "hostile".to_string()).is_ok());
        }
    }
}
