//! Unknown format family, pack U1: `Unknown 37` … `Unknown 47`.
//!
//! Ported from the C# reference files in
//! `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle37.cs` …
//! `UnknownSubtitle47.cs` (classes `UnknownSubtitle37` … `UnknownSubtitle47`).
//! Every class is registered in the C# `AllSubtitleFormats` list.
//!
//! # Documented differences / limits
//!
//! - The C# writers interpolate `Environment.NewLine`; the Rust writers emit
//!   [`NEWLINE`] (`\n`), as every writer in this crate does.
//! - Frame-based time codes use the C# default frame rate (23.976 nominal,
//!   24/1.001 for conversion) and [`frames_to_milliseconds_max_999`] where C#
//!   calls `FramesToMillisecondsMax999`. Unknown 41 explicitly uses 24 fps (the
//!   C# writer and reader set `CurrentFrameRate = 24.0`; this port passes 24.0
//!   locally because it has no global configuration object).
//! - Unknown 41's writer encodes frames back into a `footage.rest` pair; the
//!   `rest` field uses banker's rounding (`Math.Round` default in C#, Rust's
//!   `round_ties_even`).
//! - Unknown 41's reader keeps C#'s quirky "end-time with empty text buffer"
//!   handling: the end time is stored and loading stays in text mode.
//! - RTF handling (Unknown 37, 39, 45) reuses the pragmatic subset already
//!   ported in [`crate::unknown_subtitles_a`] (`from_rtf` / `to_rtf`): `\par`,
//!   `\tab`, `\'hh`, `\uN`, escaped specials and the common destination groups;
//!   it is not a full RTF engine.
//! - Unknown 43 uses a small hand-written XML reader (elements, attributes,
//!   text, the predefined entities and numeric references). DTDs, processing
//!   instructions inside content and namespace resolution beyond literal names
//!   are not supported. Its writer emits the same shape as the C# writer
//!   (`<?xml version="1.0" encoding="utf-8"?>`, indented `<parfums>`,
//!   `end` before `start`, `&lt;br /&gt;` between text lines); exact whitespace
//!   between elements follows the crate's two-space convention.
//! - Unknown 44's reader has a C# quirk: a line that contains `:` but no
//!   matching time code is ignored rather than counted as an error. That is
//!   reproduced.
//! - Unknown 45 and 46 stop loading early when the C# code returns (`p.Text`
//!   over 2000 characters in Unknown 45, more than 200 errors before any cue
//!   in Unknown 46); the cues parsed so far are kept.
//! - Unknown 46's C# loader takes the last whitespace-separated token of the
//!   raw line without guarding against an empty token list. This port treats
//!   a blank line as "no time code" and skips it, so it never panics.
//! - `\d` in the C# regular expressions also matches non-ASCII digits; the
//!   hand-written matchers accept ASCII digits only.
//! - As everywhere in this crate, loaders clear existing paragraphs first (C#
//!   appends to whatever subtitle is passed) and a valid load that finds no
//!   cue returns `FormatError::LoadFailed` instead of a silent empty subtitle.
//! - Unknown 46 fills a cue whose duration exceeds the 8000 ms maximum with
//!   the optimal display time (not the maximum), and Unknown 47 does the same
//!   after the 2000 ms default for its last cue. Both are reproduced.
//! - C# `string.Length` counts UTF-16 code units; the length gates in
//!   Unknown 38/41/42/44/47 are evaluated on characters here.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::scc_html::remove_html_tags;
use crate::text::{
    NEWLINE, decode_html_entities, frames_to_milliseconds_at, frames_to_milliseconds_max_999,
    optimal_display_milliseconds, split_lines,
};
use crate::time_codes_only2::TimeCodesOnly2;
use crate::unknown_subtitles_a::{
    UnknownSubtitle36, from_rtf, join_lines_trimmed, starts_with_rtf_header, to_rtf,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_MS_BETWEEN_LINES: f64 = 24.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;
/// C# `GeneralSettings.NewEmptyDefaultMs` default.
const NEW_EMPTY_DEFAULT_MS: f64 = 2000.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn time(hours: i64, minutes: i64, seconds: i64, milliseconds: i64) -> TimeCode {
    TimeCode::new((hours * 3600 + minutes * 60 + seconds) as f64 * 1000.0 + milliseconds as f64)
}

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// C# `fileName != null && !fileName.EndsWith(".rtf", OrdinalIgnoreCase)`:
/// an empty file name means "unknown", like a null C# argument.
fn has_rtf_extension(file_name: &str) -> bool {
    file_name.is_empty() || file_name.to_ascii_lowercase().ends_with(".rtf")
}

/// Unwrap an RTF file the way Unknown 37/39/45 do: require the header, join
/// the trimmed lines, then decode the RTF text and split it into lines.
fn unwrap_rtf_lines(lines: &[String]) -> Option<Vec<String>> {
    if !starts_with_rtf_header(lines) {
        return None;
    }
    let rtf = join_lines_trimmed(lines);
    if !rtf.starts_with("{\\rtf") {
        return None;
    }
    Some(split_lines(&from_rtf(&rtf)))
}

/// C# `DecodeTimeCodeFramesFourParts` for a split value (four tokens), using
/// the default frame rate and capping the frame field at 999 ms.
fn decode_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    if (parts[0] == "--" && parts[1] == "--" && parts[2] == "--" && parts[3] == "--")
        || (parts[0] == "-" && parts[1] == "-" && parts[2] == "-" && parts[3] == "-")
    {
        return Some(TimeCode::new(TimeCode::MAX_TIME));
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: f64 = parts[3].parse().ok()?;
    Some(time(
        hours,
        minutes,
        seconds,
        frames_to_milliseconds_max_999(frames) as i64,
    ))
}

fn decode_colon_four(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split(':').collect();
    decode_four_parts(&parts)
}

/// Decode an `hh:mm:ss:ff` field where every component is exactly two ASCII
/// digits (the shape the C# regular expressions require), as Unknown 38/42.
fn decode_two_digit_four(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    for part in &parts {
        if part.len() != 2 || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    decode_four_parts(&parts)
}

/// `hh:mm:ss:ff` with `MillisecondsToFramesMaxFrameRate` at the default rate.
fn format_hhmmssff(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// Is `chars[start..start+11]` exactly `dd:dd:dd:dd`?
fn is_dd_colon_dd_time(chars: &[char], start: usize) -> bool {
    if start + 11 > chars.len() {
        return false;
    }
    for offset in 0..11 {
        let ch = chars[start + offset];
        if matches!(offset, 2 | 5 | 8) {
            if ch != ':' {
                return false;
            }
        } else if !ch.is_ascii_digit() {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Unknown 37 (`.rtf`, RTF-wrapped Unknown 36)
// ---------------------------------------------------------------------------

/// Unknown 37 (`.rtf`): an RTF document wrapping the Unknown 36 layout.
///
/// C# reference: `UnknownSubtitle37.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle37;

impl SubtitleFormat for UnknownSubtitle37 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 37"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_rtf_extension(file_name) {
            return false;
        }
        let Some(decoded) = unwrap_rtf_lines(lines) else {
            return false;
        };
        let mut temp = Subtitle::empty();
        UnknownSubtitle36
            .load_subtitle(&mut temp, &decoded, "")
            .is_ok()
            && !temp.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let Some(decoded) = unwrap_rtf_lines(lines) else {
            return Err(FormatError::LoadFailed(
                "not an RTF Unknown 37 document".to_string(),
            ));
        };
        UnknownSubtitle36.load_subtitle(subtitle, &decoded, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Ok(to_rtf(&UnknownSubtitle36.to_text(subtitle, title)?))
    }
}

// ---------------------------------------------------------------------------
// Unknown 38 (`.txt`)
// ---------------------------------------------------------------------------

/// Unknown 38 (`.txt`): `index hh:mm:ss:ff hh:mm:ss:ff`, cue text below.
///
/// C# reference: `UnknownSubtitle38.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle38;

fn parse_unknown38_header(line: &str) -> Option<(TimeCode, TimeCode)> {
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() != 3 {
        return None;
    }
    if parts[0].is_empty() || !parts[0].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start = decode_two_digit_four(parts[1])?;
    let end = decode_two_digit_four(parts[2])?;
    Some((start, end))
}

fn parse_unknown38(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for line in lines {
        if let Some((start, end)) = parse_unknown38_header(line) {
            paragraphs.push(Paragraph::new(0, String::new(), start, end));
        } else if line.trim().is_empty() {
            continue;
        } else if let Some(paragraph) = paragraphs.last_mut() {
            if paragraph.text.is_empty() {
                paragraph.text = line.clone();
            } else {
                paragraph.text.push_str(NEWLINE);
                paragraph.text.push_str(line);
            }
        }
    }
    (paragraphs, 0)
}

impl SubtitleFormat for UnknownSubtitle38 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 38"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .first()
            .is_some_and(|line| line.starts_with("{\\rtf1"))
        {
            return false;
        }
        let (paragraphs, errors) = parse_unknown38(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown38(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 38 time-code line found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{index} {} {}{NEWLINE}{}{NEWLINE}",
                format_hhmmssff(&paragraph.start_time),
                format_hhmmssff(&paragraph.end_time),
                remove_html_tags(&paragraph.text, false)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 39 (`.rtf`, RTF-wrapped Unknown 38)
// ---------------------------------------------------------------------------

/// Unknown 39 (`.rtf`): an RTF document wrapping the Unknown 38 layout.
///
/// C# reference: `UnknownSubtitle39.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle39;

impl SubtitleFormat for UnknownSubtitle39 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 39"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_rtf_extension(file_name) {
            return false;
        }
        let Some(decoded) = unwrap_rtf_lines(lines) else {
            return false;
        };
        let mut temp = Subtitle::empty();
        UnknownSubtitle38
            .load_subtitle(&mut temp, &decoded, "")
            .is_ok()
            && !temp.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let Some(decoded) = unwrap_rtf_lines(lines) else {
            return Err(FormatError::LoadFailed(
                "not an RTF Unknown 39 document".to_string(),
            ));
        };
        UnknownSubtitle38.load_subtitle(subtitle, &decoded, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Ok(to_rtf(&UnknownSubtitle38.to_text(subtitle, title)?))
    }
}

// ---------------------------------------------------------------------------
// Unknown 40 (`.txt`)
// ---------------------------------------------------------------------------

/// Unknown 40 (`.txt`): `m:ss – m:ss` cue header, text below.
///
/// C# reference: `UnknownSubtitle40.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle40;

fn parse_minute_second(value: &str) -> Option<TimeCode> {
    let (minutes_text, seconds_text) = value.split_once(':')?;
    if seconds_text.len() != 2
        || !seconds_text.chars().all(|c| c.is_ascii_digit())
        || minutes_text.is_empty()
        || !minutes_text.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let minutes: i64 = minutes_text.parse().ok()?;
    let seconds: i64 = seconds_text.parse().ok()?;
    Some(time(0, minutes, seconds, 0))
}

fn parse_unknown40_header(line: &str) -> Option<(TimeCode, TimeCode)> {
    if line.trim() != line {
        return None;
    }
    let (left, right) = line.split_once(" – ")?;
    if right.contains(" – ") {
        return None;
    }
    let start = parse_minute_second(left)?;
    let end = parse_minute_second(right)?;
    Some((start, end))
}

fn parse_unknown40(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for line in lines {
        if let Some((start, end)) = parse_unknown40_header(line) {
            paragraphs.push(Paragraph::new(0, String::new(), start, end));
        } else if line.trim().is_empty() {
            continue;
        } else if let Some(paragraph) = paragraphs.last_mut() {
            if paragraph.text.is_empty() {
                paragraph.text = line.clone();
            } else {
                paragraph.text = format!("{}{NEWLINE}{line}", paragraph.text.trim_end());
            }
            if paragraph.text.chars().count() > 500 {
                break;
            }
        }
    }
    (paragraphs, 0)
}

fn encode_unknown40(time: &TimeCode) -> String {
    let (hours, minutes, seconds, _) = time_parts(time);
    format!("{}:{seconds:02}", hours * 60 + minutes)
}

impl SubtitleFormat for UnknownSubtitle40 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 40"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown40(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown40(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 40 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{} – {}{NEWLINE}{}{NEWLINE}",
                encode_unknown40(&paragraph.start_time),
                encode_unknown40(&paragraph.end_time),
                remove_html_tags(&paragraph.text, false)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 41 (`.txt`, 24 fps `footage.rest` time codes)
// ---------------------------------------------------------------------------

/// Unknown 41 (`.txt`): `footage.rest` start line, text, `end/` line at 24 fps.
///
/// C# reference: `UnknownSubtitle41.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle41;

fn is_unknown41_time(line: &str) -> bool {
    let Some((left, right)) = line.split_once('.') else {
        return false;
    };
    if left.is_empty() || !left.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    !right.is_empty() && right.len() <= 2 && right.chars().all(|c| c.is_ascii_digit())
}

fn decode_unknown41(line: &str) -> Option<TimeCode> {
    let (left, right) = line.split_once('.')?;
    let frames16: i64 = left.parse().ok()?;
    let frames: i64 = right.parse().ok()?;
    let total = 16 * frames16 + frames;
    Some(TimeCode::new(frames_to_milliseconds_at(total as f64, 24.0)))
}

fn encode_unknown41(time: &TimeCode) -> String {
    let frames = (time.total_milliseconds() / (TimeCode::BASE_UNIT / 24.0)).round() as i64;
    let footage = frames / 16;
    let rest = ((frames % 16) as f64 / 16.0 * 24.0).round_ties_even() as i64;
    format!("{footage}.{rest}")
}

fn parse_unknown41(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut text_on = false;
    let mut current: Option<Paragraph> = None;
    let mut buffer = String::new();

    for line in lines {
        if text_on {
            let trimmed = line.trim_end_matches('/');
            let length = line.chars().count();
            let time_length = trimmed.chars().count();
            if length > 1
                && length < 11
                && time_length > 1
                && time_length < 11
                && is_unknown41_time(trimmed)
            {
                match decode_unknown41(trimmed) {
                    Some(end) => {
                        if let Some(paragraph) = current.as_mut() {
                            paragraph.end_time = end;
                        }
                        if !buffer.is_empty() {
                            if let Some(mut paragraph) = current.take() {
                                paragraph.text = buffer.trim_end().to_string();
                                paragraphs.push(paragraph);
                            }
                            text_on = false;
                        }
                    }
                    None => {
                        text_on = false;
                        errors += 1;
                    }
                }
            } else {
                buffer.push_str(line);
                buffer.push('\n');
                if buffer.chars().count() > 500 {
                    errors += 10;
                    break;
                }
            }
        } else {
            let length = line.chars().count();
            if length > 1 && length < 11 && is_unknown41_time(line) {
                match decode_unknown41(line) {
                    Some(start) => {
                        current = Some(Paragraph::new(0, String::new(), start, TimeCode::new(0.0)));
                        buffer.clear();
                        text_on = true;
                    }
                    None => errors += 1,
                }
            }
        }
    }

    if text_on
        && !buffer.is_empty()
        && let Some(mut paragraph) = current.take()
    {
        paragraph.text = buffer.trim_end().to_string();
        paragraphs.push(paragraph);
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle41 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 41"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown41(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown41(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 41 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}{NEWLINE}{}{NEWLINE}{}/{NEWLINE}{NEWLINE}",
                encode_unknown41(&paragraph.start_time),
                paragraph.text,
                encode_unknown41(&paragraph.end_time)
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 42 (`.txt`, SUB[0 N ...>...] cue lines)
// ---------------------------------------------------------------------------

/// Unknown 42 (`.txt`): `SUB[0 N hh:mm:ss:ff>hh:mm:ss:ff]` cue header.
///
/// C# reference: `UnknownSubtitle42.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle42;

fn is_unknown42_header_shape(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    chars.len() >= 32
        && line.starts_with("SUB[")
        && chars[4].is_ascii_digit()
        && chars[5] == ' '
        && matches!(chars[6], 'N' | 'I')
        && chars[7] == ' '
        && chars[19] == '>'
        && chars[31] == ']'
}

fn parse_unknown42_header(line: &str) -> Option<(bool, TimeCode, TimeCode)> {
    if !is_unknown42_header_shape(line) {
        return None;
    }
    let chars: Vec<char> = line.chars().collect();
    let start_text: String = chars[8..19].iter().collect();
    let end_text: String = chars[20..31].iter().collect();
    let start = decode_two_digit_four(&start_text)?;
    let end = decode_two_digit_four(&end_text)?;
    Some((chars[6] == 'I', start, end))
}

fn parse_unknown42(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut italic = false;
    for line in lines {
        let trimmed = line.trim();
        if is_unknown42_header_shape(trimmed) {
            if let Some((is_italic, start, end)) = parse_unknown42_header(trimmed) {
                if italic && let Some(paragraph) = paragraphs.last_mut() {
                    paragraph.text = format!("<i>{}</i>", paragraph.text.trim());
                }
                italic = is_italic;
                paragraphs.push(Paragraph::new(0, String::new(), start, end));
            } else {
                errors += 1;
            }
            continue;
        }
        if let Some(paragraph) = paragraphs.last_mut()
            && !trimmed.is_empty()
            && !trimmed.starts_with('@')
        {
            if paragraph.text.is_empty() {
                paragraph.text = trimmed.to_string();
            } else {
                paragraph.text = format!("{}{NEWLINE}{trimmed}", paragraph.text.trim_end());
            }
        }
    }
    if italic && let Some(paragraph) = paragraphs.last_mut() {
        paragraph.text = format!("<i>{}</i>", paragraph.text.trim());
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle42 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 42"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown42(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown42(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 42 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let style = if paragraph.text.starts_with("<i>") && paragraph.text.ends_with("</i>") {
                "I"
            } else {
                "N"
            };
            output.push_str(&format!(
                "SUB[0 {style} {}>{}]{NEWLINE}{}{NEWLINE}{NEWLINE}",
                format_hhmmssff(&paragraph.start_time),
                format_hhmmssff(&paragraph.end_time),
                remove_html_tags(&paragraph.text, false)
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 43 (`.xml`, `<parfums>` document)
// ---------------------------------------------------------------------------

/// Unknown 43 (`.xml`): `<parfums><subtitle start="m:ss" end="m:ss">`.
///
/// C# reference: `UnknownSubtitle43.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle43;

#[derive(Debug)]
struct XmlNode {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<XmlChild>,
}

#[derive(Debug)]
enum XmlChild {
    Element(XmlNode),
    Text(String),
}

impl XmlNode {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn inner_text(&self) -> String {
        let mut output = String::new();
        for child in &self.children {
            match child {
                XmlChild::Text(text) => output.push_str(text),
                XmlChild::Element(element) => output.push_str(&element.inner_text()),
            }
        }
        output
    }
}

struct XmlParser<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> XmlParser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.position += ch.len_utf8();
        Some(ch)
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace()) {
            self.advance();
        }
    }

    fn skip_until(&mut self, marker: &str) -> Option<()> {
        let index = self.rest().find(marker)?;
        self.position += index + marker.len();
        Some(())
    }

    fn skip_misc(&mut self) -> Option<()> {
        loop {
            self.skip_whitespace();
            if self.rest().starts_with("<?") {
                self.position += 2;
                self.skip_until("?>")?;
            } else if self.rest().starts_with("<!--") {
                self.position += 4;
                self.skip_until("-->")?;
            } else if self.rest().starts_with("<!") {
                self.position += 2;
                self.skip_until(">")?;
            } else {
                break;
            }
        }
        Some(())
    }

    fn parse_name(&mut self) -> Option<String> {
        let start = self.position;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
        {
            self.advance();
        }
        if self.position == start {
            None
        } else {
            Some(self.source[start..self.position].to_string())
        }
    }

    fn parse_element(&mut self, depth: usize) -> Option<XmlNode> {
        if depth > 64 {
            return None;
        }
        if self.advance()? != '<' {
            return None;
        }
        let name = self.parse_name()?;
        let mut attributes = Vec::new();
        loop {
            self.skip_whitespace();
            if self.rest().starts_with("/>") {
                self.position += 2;
                return Some(XmlNode {
                    name,
                    attributes,
                    children: Vec::new(),
                });
            }
            if self.rest().starts_with('>') {
                self.position += 1;
                break;
            }
            let attribute_name = self.parse_name()?;
            self.skip_whitespace();
            if self.advance()? != '=' {
                return None;
            }
            self.skip_whitespace();
            let quote = self.advance()?;
            if quote != '"' && quote != '\'' {
                return None;
            }
            let offset = self.rest().find(quote)?;
            let raw_value = &self.rest()[..offset];
            self.position += offset + quote.len_utf8();
            if raw_value.contains('<') {
                return None;
            }
            attributes.push((attribute_name, decode_html_entities(raw_value)));
        }

        let mut children = Vec::new();
        loop {
            if self.position >= self.source.len() {
                return None;
            }
            if self.rest().starts_with("</") {
                self.position += 2;
                let close_name = self.parse_name()?;
                self.skip_whitespace();
                if self.advance()? != '>' || close_name != name {
                    return None;
                }
                return Some(XmlNode {
                    name,
                    attributes,
                    children,
                });
            }
            if self.rest().starts_with("<!--") {
                self.position += 4;
                self.skip_until("-->")?;
            } else if self.rest().starts_with("<![CDATA[") {
                self.position += 9;
                let end = self.rest().find("]]>")?;
                let text = self.rest()[..end].to_string();
                self.position += end + 3;
                children.push(XmlChild::Text(text));
            } else if self.rest().starts_with("<?") {
                self.position += 2;
                self.skip_until("?>")?;
            } else if self.rest().starts_with('<') {
                children.push(XmlChild::Element(self.parse_element(depth + 1)?));
            } else {
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let decoded = decode_html_entities(&self.rest()[..end]);
                self.position += end;
                children.push(XmlChild::Text(decoded));
            }
        }
    }
}

fn parse_xml_document(input: &str) -> Option<XmlNode> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut parser = XmlParser::new(input);
    parser.skip_misc()?;
    let root = parser.parse_element(0)?;
    parser.skip_misc()?;
    if parser.rest().is_empty() {
        Some(root)
    } else {
        None
    }
}

fn unknown43_time_string(time: &TimeCode) -> String {
    let total_seconds = time.total_seconds();
    let minutes = (total_seconds / 60.0).trunc() as i64;
    let seconds = (total_seconds % 60.0).trunc() as i64;
    format!("{minutes}:{seconds:02}")
}

fn unknown43_time_code(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split(':').collect();
    match parts.len() {
        1 => {
            let seconds: i64 = parts[0].trim().parse().ok()?;
            Some(time(0, 0, seconds, 0))
        }
        2 => {
            let minutes: i64 = parts[0].trim().parse().ok()?;
            let seconds: i64 = parts[1].trim().parse().ok()?;
            Some(time(0, minutes, seconds, 0))
        }
        3 => {
            let hours: i64 = parts[0].trim().parse().ok()?;
            let minutes: i64 = parts[1].trim().parse().ok()?;
            let seconds: i64 = parts[2].trim().parse().ok()?;
            Some(time(hours, minutes, seconds, 0))
        }
        _ => None,
    }
}

fn collect_unknown43_text(node: &XmlNode, output: &mut String) {
    for child in &node.children {
        match child {
            XmlChild::Text(text) => output.push_str(text),
            XmlChild::Element(element) => match element.name.as_str() {
                "br" => output.push('\n'),
                "span" => collect_unknown43_text(element, output),
                _ => output.push_str(&element.inner_text()),
            },
        }
    }
}

fn parse_unknown43(lines: &[String]) -> Result<Vec<Paragraph>, FormatError> {
    let document = join_lines_trimmed(lines);
    let root = parse_xml_document(&document)
        .ok_or_else(|| FormatError::LoadFailed("Unknown 43 XML is not well formed".to_string()))?;
    if root.name != "parfums" {
        return Err(FormatError::LoadFailed(
            "Unknown 43 root element is not <parfums>".to_string(),
        ));
    }
    let mut paragraphs = Vec::new();
    for child in &root.children {
        let XmlChild::Element(node) = child else {
            continue;
        };
        if node.name != "subtitle" {
            continue;
        }
        let Some(start_attr) = node.attribute("start") else {
            continue;
        };
        let Some(end_attr) = node.attribute("end") else {
            continue;
        };
        let (Some(start), Some(end)) = (
            unknown43_time_code(start_attr),
            unknown43_time_code(end_attr),
        ) else {
            continue;
        };
        let mut text = String::new();
        collect_unknown43_text(node, &mut text);
        let text = text.replace("   ", " ").replace("  ", " ");
        paragraphs.push(Paragraph::new(0, text, start, end));
    }
    if paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(
            "no Unknown 43 subtitle found".to_string(),
        ));
    }
    Ok(paragraphs)
}

fn xml_escape_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(ch),
        }
    }
    output
}

fn xml_escape_attribute(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(ch),
        }
    }
    output
}

impl SubtitleFormat for UnknownSubtitle43 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 43"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let document = join_lines_trimmed(lines);
        if !document.contains("<subtitle") {
            return false;
        }
        let Some(root) = parse_xml_document(&document) else {
            return false;
        };
        if root.name != "parfums" {
            return false;
        }
        root.children
            .iter()
            .any(|child| matches!(child, XmlChild::Element(node) if node.name == "subtitle"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let paragraphs = parse_unknown43(lines)?;
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<parfums>");
        for paragraph in &subtitle.paragraphs {
            output.push_str("\n  <subtitle end=\"");
            output.push_str(&xml_escape_attribute(&unknown43_time_string(
                &paragraph.end_time,
            )));
            output.push_str("\" start=\"");
            output.push_str(&xml_escape_attribute(&unknown43_time_string(
                &paragraph.start_time,
            )));
            output.push_str("\">");
            for (index, line) in split_lines(&paragraph.text).iter().enumerate() {
                if index > 0 {
                    output.push_str("<br />");
                }
                output.push_str(&xml_escape_text(line));
            }
            output.push_str("</subtitle>");
        }
        output.push_str("\n</parfums>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 44 (`.txt`, padded text + time code lines)
// ---------------------------------------------------------------------------

/// Unknown 44 (`.txt`): `text` padded to 34+ columns followed by a time code.
///
/// C# reference: `UnknownSubtitle44.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle44;

fn unknown44_time_suffix_index(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 12 {
        return None;
    }
    let index = chars.len() - 12;
    if chars[index] != ' ' || !is_dd_colon_dd_time(&chars, index + 1) {
        return None;
    }
    Some(index)
}

fn unknown44_indexed_time_index(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    let mut end = chars.len();
    while end > 0 && chars[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if end == chars.len() {
        return None;
    }
    let digits_start = end;
    let mut spaces_start = digits_start;
    while spaces_start > 0 && chars[spaces_start - 1] == ' ' {
        spaces_start -= 1;
    }
    if digits_start - spaces_start < 9 || spaces_start < 12 {
        return None;
    }
    let time_start = spaces_start - 11;
    if chars[time_start - 1] != ' ' || !is_dd_colon_dd_time(&chars, time_start) {
        return None;
    }
    Some(time_start - 1)
}

fn take_chars_trimmed(value: &str, count: usize) -> String {
    value
        .chars()
        .take(count)
        .collect::<String>()
        .trim()
        .to_string()
}

fn parse_unknown44(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    for line in lines {
        let s = line.trim();
        let colon_index = s.find(':');
        if let Some(colon_index) = colon_index
            && colon_index > 0
        {
            let mut candidate = s.to_string();
            if let Some(index) = unknown44_indexed_time_index(s) {
                candidate = take_chars_trimmed(s, index + 13);
            }
            if let Some(index) = unknown44_time_suffix_index(&candidate)
                && index > 13
            {
                let text = candidate
                    .chars()
                    .take(index)
                    .collect::<String>()
                    .trim()
                    .to_string();
                let time_text: String = candidate.chars().skip(index).collect();
                let time_text = time_text.trim();
                let parts: Vec<&str> = time_text.split(':').collect();
                if let Some(start) = decode_four_parts(&parts) {
                    paragraphs.push(Paragraph::new(0, text, start, TimeCode::new(0.0)));
                } else {
                    errors += 1;
                }
            }
        } else if !s.is_empty() && !paragraphs.is_empty() {
            errors += 1;
            if errors > 200 && paragraphs.is_empty() {
                break;
            }
        }
    }

    let mut ends = Vec::with_capacity(paragraphs.len());
    for index in 0..paragraphs.len() {
        let start = paragraphs[index].start_time.total_milliseconds();
        let end = if let Some(next) = paragraphs.get(index + 1) {
            next.start_time.total_milliseconds() - MIN_MS_BETWEEN_LINES
        } else {
            start + optimal_display_milliseconds(&paragraphs[index].text, OPTIMAL_CPS)
        };
        let end = if end - start > MAX_DISPLAY_MS {
            start + MAX_DISPLAY_MS
        } else {
            end
        };
        ends.push(end);
    }
    for (paragraph, end) in paragraphs.iter_mut().zip(ends) {
        paragraph.end_time = TimeCode::new(end);
    }
    let mut subtitle = Subtitle::new(paragraphs);
    subtitle.remove_empty_lines();
    (subtitle.paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle44 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 44"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown44(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown44(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 44 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        let mut index = 0usize;
        let mut index2 = 0usize;
        for paragraph in &subtitle.paragraphs {
            index += 1;
            let mut text = remove_html_tags(&paragraph.text.replace('\n', " "), false);
            while text.chars().count() < 34 {
                text.push(' ');
            }
            if text.chars().count() >= 34 {
                text.push(' ');
            }
            output.push_str(&text);
            output.push_str(&format_hhmmssff(&paragraph.start_time));
            if index % 50 == 1 {
                index2 += 1;
                output.push_str(&" ".repeat(25));
                output.push_str(&index2.to_string());
            }
            output.push_str(NEWLINE);
            if let Some(next) = subtitle.paragraphs.get(index)
                && next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds()
                    > 150.0
            {
                output.push_str(&" ".repeat(34));
                output.push_str(&format_hhmmssff(&paragraph.end_time));
                output.push_str(NEWLINE);
            }
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 45 (`.rtf`, Avid-style `*` cue lines)
// ---------------------------------------------------------------------------

/// Unknown 45 (`.rtf`): `* 00001.00-00003.00 ...` cue lines inside RTF.
///
/// C# reference: `UnknownSubtitle45.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle45;

const UNKNOWN45_HEADER: &str =
    "0 2 1.0 1.0 3.0 048 0400 0040 0500 100 100 0 100 0 6600 6600 01\nCRULIC R1\nST 0 EB 3.10\n@\n";

fn decode_unknown45(value: &str) -> Option<TimeCode> {
    let (seconds_text, frames_text) = value.split_once('.')?;
    let seconds: i64 = seconds_text.parse().ok()?;
    let frames: i64 = frames_text.parse().ok()?;
    Some(TimeCode::new(
        seconds as f64 * 1000.0 + frames_to_milliseconds_max_999(frames as f64),
    ))
}

fn encode_unknown45(time: &TimeCode) -> String {
    let total_seconds = (time.total_milliseconds() / 1000.0).trunc() as i64;
    let (_, _, _, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{total_seconds:05}.{frames:02}")
}

fn parse_unknown45_header(line: &str) -> Option<(TimeCode, TimeCode)> {
    let chars: Vec<char> = line.trim().chars().collect();
    if chars.first() != Some(&'*') {
        return None;
    }
    let mut index = 1usize;
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    let digits_start = index;

    fn take_digits(chars: &[char], index: &mut usize, count: usize) -> bool {
        for _ in 0..count {
            if !chars.get(*index).is_some_and(|c| c.is_ascii_digit()) {
                return false;
            }
            *index += 1;
        }
        true
    }
    fn expect(chars: &[char], index: &mut usize, expected: char) -> bool {
        if chars.get(*index) == Some(&expected) {
            *index += 1;
            true
        } else {
            false
        }
    }
    fn take_any(chars: &[char], index: &mut usize) -> bool {
        if chars.get(*index).is_some() {
            *index += 1;
            true
        } else {
            false
        }
    }

    let valid = take_digits(&chars, &mut index, 5)
        && expect(&chars, &mut index, '.')
        && take_digits(&chars, &mut index, 2)
        && expect(&chars, &mut index, '-')
        && take_digits(&chars, &mut index, 5)
        && expect(&chars, &mut index, '.')
        && take_digits(&chars, &mut index, 2)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 2)
        && take_any(&chars, &mut index)
        && take_digits(&chars, &mut index, 2)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 2)
        && take_any(&chars, &mut index)
        && take_digits(&chars, &mut index, 1)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 1)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 4)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 2)
        && expect(&chars, &mut index, ' ')
        && take_digits(&chars, &mut index, 2)
        && expect(&chars, &mut index, '-')
        && take_digits(&chars, &mut index, 3)
        && expect(&chars, &mut index, '-')
        && take_digits(&chars, &mut index, 3)
        && index == chars.len();
    if !valid {
        return None;
    }

    let start_text: String = chars[digits_start..digits_start + 8].iter().collect();
    let end_text: String = chars[digits_start + 9..digits_start + 17].iter().collect();
    Some((decode_unknown45(&start_text)?, decode_unknown45(&end_text)?))
}

fn parse_unknown45(lines: &[String]) -> Option<Vec<Paragraph>> {
    let decoded = unwrap_rtf_lines(lines)?;
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for line in &decoded {
        if let Some((start, end)) = parse_unknown45_header(line) {
            paragraphs.push(Paragraph::new(0, String::new(), start, end));
        } else if line.trim().is_empty() || line.trim() == "@" {
            continue;
        } else if let Some(paragraph) = paragraphs.last_mut() {
            if paragraph.text.chars().count() > 2000 {
                break;
            }
            if paragraph.text.is_empty() {
                paragraph.text = line.clone();
            } else {
                paragraph.text.push_str(NEWLINE);
                paragraph.text.push_str(line);
            }
        }
    }
    Some(paragraphs)
}

impl SubtitleFormat for UnknownSubtitle45 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 45"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_rtf_extension(file_name) {
            return false;
        }
        parse_unknown45(lines).is_some_and(|paragraphs| !paragraphs.is_empty())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let paragraphs = parse_unknown45(lines)
            .ok_or_else(|| FormatError::LoadFailed("not an RTF Unknown 45 document".to_string()))?;
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 45 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::from(UNKNOWN45_HEADER);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = index + 1;
            body.push_str(&format!(
                "*         {}-{} 00.00 00.0 1 {number:04} 00 16-090-090{NEWLINE}{}{NEWLINE}@{NEWLINE}",
                encode_unknown45(&paragraph.start_time),
                encode_unknown45(&paragraph.end_time),
                remove_html_tags(&paragraph.text, false)
            ));
        }
        Ok(to_rtf(&body))
    }
}

// ---------------------------------------------------------------------------
// Unknown 46 (`.pst`, AM/PM time-code lines)
// ---------------------------------------------------------------------------

/// Unknown 46 (`.pst`): `text        h:mm:ss:ffAM` lines.
///
/// C# reference: `UnknownSubtitle46.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle46;

fn is_unknown46_time(token: &str) -> bool {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() < 10 {
        return false;
    }
    if !chars[0].is_ascii_digit()
        || chars[1] != ':'
        || !chars[2].is_ascii_digit()
        || !chars[3].is_ascii_digit()
        || chars[4] != ':'
        || !chars[5].is_ascii_digit()
        || !chars[6].is_ascii_digit()
        || chars[7] != ':'
        || !chars[8].is_ascii_digit()
        || !chars[9].is_ascii_digit()
    {
        return false;
    }
    let suffix: String = chars[10..].iter().collect();
    suffix.starts_with("AM") || suffix.starts_with("PM")
}

fn fill_end_times_next_minus_one(
    paragraphs: &mut [Paragraph],
    last_extra: f64,
    always_optimal_when_over_max: bool,
) {
    let mut ends = Vec::with_capacity(paragraphs.len());
    for index in 0..paragraphs.len() {
        let start = paragraphs[index].start_time.total_milliseconds();
        let optimal = optimal_display_milliseconds(&paragraphs[index].text, OPTIMAL_CPS);
        let end = if let Some(next) = paragraphs.get(index + 1) {
            next.start_time.total_milliseconds() - 1.0
        } else {
            start
                + if last_extra > 0.0 {
                    last_extra
                } else {
                    optimal
                }
        };
        let end = if end - start > MAX_DISPLAY_MS {
            if always_optimal_when_over_max {
                start + optimal
            } else {
                start + MAX_DISPLAY_MS
            }
        } else {
            end
        };
        ends.push(end);
    }
    for (paragraph, end) in paragraphs.iter_mut().zip(ends) {
        paragraph.end_time = TimeCode::new(end);
    }
}

fn parse_unknown46(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    for line in lines {
        let s = line.trim();
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let time_code = tokens.last().copied().unwrap_or("");
        let colon_position = line.find(':');
        if colon_position.is_some_and(|position| position > 0) && is_unknown46_time(time_code) {
            let prefix: String = time_code.chars().take(10).collect();
            if let Some(start) = decode_colon_four(&prefix) {
                let text_start = s.find(time_code).unwrap_or(0);
                let text = s[..text_start].trim().to_string();
                paragraphs.push(Paragraph::new(0, text, start, TimeCode::new(0.0)));
            } else {
                errors += 1;
            }
        } else if !s.is_empty() {
            errors += 1;
            if errors > 200 && paragraphs.is_empty() {
                break;
            }
        }
    }
    fill_end_times_next_minus_one(&mut paragraphs, 0.0, true);
    let mut subtitle = Subtitle::new(paragraphs);
    subtitle.remove_empty_lines();
    (subtitle.paragraphs, errors)
}

fn encode_unknown46(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours}:{minutes:02}:{seconds:02}:{frames:02}AM")
}

impl SubtitleFormat for UnknownSubtitle46 {
    fn extension(&self) -> &str {
        "pst"
    }

    fn name(&self) -> &str {
        "Unknown 46"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown46(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown46(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 46 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = paragraph.text.replace('\n', " ");
            let mut padded = text;
            while padded.chars().count() < 35 {
                padded.push(' ');
            }
            output.push_str(&padded);
            output.push_str(&encode_unknown46(&paragraph.start_time));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 47 (`.txt`, tab-separated time code and text)
// ---------------------------------------------------------------------------

/// Unknown 47 (`.txt`): `h:mm:ss:ff<TAB>text`.
///
/// C# reference: `UnknownSubtitle47.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle47;

fn is_unknown47_prefix(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 11 {
        return false;
    }
    chars[0].is_ascii_digit()
        && chars[1] == ':'
        && chars[2].is_ascii_digit()
        && chars[3].is_ascii_digit()
        && chars[4] == ':'
        && chars[5].is_ascii_digit()
        && chars[6].is_ascii_digit()
        && chars[7] == ':'
        && chars[8].is_ascii_digit()
        && chars[9].is_ascii_digit()
        && chars[10] == '\t'
}

fn parse_unknown47(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    for line in lines {
        let s = line.trim();
        if is_unknown47_prefix(s) {
            let prefix: String = s.chars().take(10).collect();
            if let Some(start) = decode_colon_four(&prefix) {
                let text: String = s.chars().skip(10).collect();
                paragraphs.push(Paragraph::new(
                    0,
                    text.trim().to_string(),
                    start,
                    TimeCode::new(0.0),
                ));
            } else {
                errors += 1;
            }
        } else if !s.is_empty() {
            errors += 1;
        }
    }
    fill_end_times_next_minus_one(&mut paragraphs, NEW_EMPTY_DEFAULT_MS, true);
    let mut subtitle = Subtitle::new(paragraphs);
    subtitle.remove_empty_lines();
    (subtitle.paragraphs, errors)
}

fn encode_unknown47(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours}:{minutes:02}:{seconds:02}:{frames:02}")
}

impl SubtitleFormat for UnknownSubtitle47 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 47"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if TimeCodesOnly2.is_mine(lines, file_name) {
            return false;
        }
        let (paragraphs, errors) = parse_unknown47(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown47(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 47 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}\t{}{NEWLINE}",
                encode_unknown47(&paragraph.start_time),
                paragraph.text.replace('\n', " ")
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello world",
                TimeCode::new(1000.0),
                TimeCode::new(3000.0),
            ),
            Paragraph::new(
                2,
                "Second line",
                TimeCode::new(4000.0),
                TimeCode::new(6000.0),
            ),
        ])
    }

    fn load(format: &dyn SubtitleFormat, text_value: &str, file_name: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text_value), file_name)
            .expect("the sample loads");
        subtitle
    }

    fn write(format: &dyn SubtitleFormat, subtitle: &Subtitle) -> String {
        format
            .to_text(subtitle, "Title".to_string())
            .expect("the sample writes")
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 0.001,
            "expected {expected}, got {actual}"
        );
    }

    fn assert_malformed(format: &dyn SubtitleFormat, text_value: &str, file_name: &str) {
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(text_value), file_name)
                .is_err(),
            "malformed input must be refused"
        );
    }

    #[test]
    fn all_formats_expose_the_csharp_name_and_extension() {
        let formats: Vec<(Box<dyn SubtitleFormat>, &str, &str)> = vec![
            (Box::new(UnknownSubtitle37), "Unknown 37", "rtf"),
            (Box::new(UnknownSubtitle38), "Unknown 38", "txt"),
            (Box::new(UnknownSubtitle39), "Unknown 39", "rtf"),
            (Box::new(UnknownSubtitle40), "Unknown 40", "txt"),
            (Box::new(UnknownSubtitle41), "Unknown 41", "txt"),
            (Box::new(UnknownSubtitle42), "Unknown 42", "txt"),
            (Box::new(UnknownSubtitle43), "Unknown 43", "xml"),
            (Box::new(UnknownSubtitle44), "Unknown 44", "txt"),
            (Box::new(UnknownSubtitle45), "Unknown 45", "rtf"),
            (Box::new(UnknownSubtitle46), "Unknown 46", "pst"),
            (Box::new(UnknownSubtitle47), "Unknown 47", "txt"),
        ];
        for (format, name, extension) in formats {
            assert_eq!(format.name(), name);
            assert_eq!(format.extension(), extension);
        }
    }

    #[test]
    fn unknown37_round_trips_through_rtf() {
        let format = UnknownSubtitle37;
        let written = write(&format, &sample());
        assert!(written.starts_with("{\\rtf1"));
        assert!(written.contains("\\par"));
        let loaded = load(&format, &written, "cues.rtf");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[1].text, "Second line");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_close(loaded.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        assert_close(loaded.paragraphs[1].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn unknown37_detection_requires_rtf_and_extension() {
        let format = UnknownSubtitle37;
        let written = write(&format, &sample());
        assert!(format.is_mine(&lines(&written), "cues.rtf"));
        assert!(format.is_mine(&lines(&written), "CUES.RTF"));
        assert!(format.is_mine(&lines(&written), ""));
        assert!(!format.is_mine(&lines(&written), "cues.txt"));
        assert!(!format.is_mine(&lines("not rtf"), "cues.rtf"));
        assert_malformed(&format, "plain text", "cues.rtf");
    }

    #[test]
    fn unknown38_round_trips_and_keeps_multiline_text() {
        let format = UnknownSubtitle38;
        let written = write(&format, &sample());
        assert!(written.starts_with("0 00:00:01:00 00:00:03:00\nHello world\n"));
        assert!(written.contains("\n1 00:00:04:00 00:00:06:00\nSecond line\n"));
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[1].end_time.total_milliseconds(), 6000.0);

        let multiline =
            "0 00:00:01:00 00:00:03:00\nLine one\nLine two\n\n1 00:00:04:00 00:00:06:00\nNext\n";
        let loaded = load(&format, multiline, "cues.txt");
        assert_eq!(loaded.paragraphs[0].text, "Line one\nLine two");
        assert_eq!(loaded.paragraphs[1].text, "Next");
    }

    #[test]
    fn unknown38_detection_and_malformed_input() {
        let format = UnknownSubtitle38;
        let written = write(&format, &sample());
        assert!(format.is_mine(&lines(&written), "cues.txt"));
        assert!(!format.is_mine(&lines("just some text"), "cues.txt"));
        assert_malformed(&format, "not a cue", "cues.txt");
    }

    #[test]
    fn unknown39_round_trips_through_rtf_and_checks_extension() {
        let format = UnknownSubtitle39;
        let written = write(&format, &sample());
        assert!(written.starts_with("{\\rtf1"));
        let loaded = load(&format, &written, "cues.rtf");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_close(loaded.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        assert!(format.is_mine(&lines(&written), "cues.rtf"));
        assert!(!format.is_mine(&lines(&written), "cues.txt"));
        assert_malformed(&format, "not rtf", "cues.rtf");
    }

    #[test]
    fn unknown40_round_trips() {
        let format = UnknownSubtitle40;
        let written = write(&format, &sample());
        assert!(written.contains("0:01 – 0:03\nHello world\n"));
        assert!(written.contains("0:04 – 0:06\nSecond line\n"));
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert!(format.is_mine(&lines(&written), "cues.txt"));
        assert!(!format.is_mine(&lines("plain"), "cues.txt"));
        assert_malformed(&format, "plain", "cues.txt");
    }

    #[test]
    fn unknown40_handles_hours_and_long_text_stop() {
        let format = UnknownSubtitle40;
        let source = "62:03 – 62:04\nHour text\n";
        let loaded = load(&format, source, "cues.txt");
        assert_close(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            (62 * 60 + 3) as f64 * 1000.0,
        );
        let long_line = "x".repeat(501);
        let input = format!("0:01 – 0:02\n{long_line}\n0:03 – 0:04\nAfter\n");
        let loaded = load(&format, &input, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text.chars().count(), 501);
    }

    #[test]
    fn unknown41_round_trips_with_24_fps_time_codes() {
        let format = UnknownSubtitle41;
        let written = write(&format, &sample());
        // 1000 ms at 24 fps is 24 frames -> footage 1, rest round(8/16*24) = 12.
        // 3000 ms is 72 frames -> 4.12; 4000 ms -> 6.0; 6000 ms -> 9.0.
        assert!(
            written.starts_with("1.12\nHello world\n4.12/\n"),
            "{written}"
        );
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        // Decoding reads 16*1+12 = 28 frames at 24 fps = 1167 ms: the format is lossy.
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1167.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3167.0);
        assert_close(loaded.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        assert_close(loaded.paragraphs[1].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn unknown41_detection_and_malformed_input() {
        let format = UnknownSubtitle41;
        let written = write(&format, &sample());
        assert!(format.is_mine(&lines(&written), "cues.txt"));
        assert!(!format.is_mine(&lines("plain text"), "cues.txt"));
        assert_malformed(&format, "plain text", "cues.txt");
        // An end time with an empty text buffer is stored but creates no cue.
        assert_malformed(&format, "1.8\n4.8/", "cues.txt");
        // With text after it, the C# reader keeps the stored end time and text.
        let loaded = load(&format, "1.8\n4.8/\nHello\n", "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn unknown42_round_trips_and_preserves_italics() {
        let format = UnknownSubtitle42;
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "<i>Italic line</i>",
                TimeCode::new(1000.0),
                TimeCode::new(3000.0),
            ),
            Paragraph::new(
                2,
                "Normal line",
                TimeCode::new(4000.0),
                TimeCode::new(6000.0),
            ),
        ]);
        let written = write(&format, &subtitle);
        assert!(written.starts_with("SUB[0 I 00:00:01:00>00:00:03:00]\nItalic line\n"));
        assert!(written.contains("SUB[0 N 00:00:04:00>00:00:06:00]\nNormal line"));
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "<i>Italic line</i>");
        assert_eq!(loaded.paragraphs[1].text, "Normal line");
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn unknown42_ignores_at_lines_and_detects() {
        let format = UnknownSubtitle42;
        let source = "SUB[0 N 00:00:01:00>00:00:03:00]\nHello\n@ignored\nWorld\n";
        let loaded = load(&format, source, "cues.txt");
        assert_eq!(loaded.paragraphs[0].text, "Hello\nWorld");
        assert!(format.is_mine(&lines(source), "cues.txt"));
        assert!(!format.is_mine(&lines("plain"), "cues.txt"));
        assert_malformed(&format, "plain", "cues.txt");
    }

    #[test]
    fn unknown43_round_trips_with_breaks_and_entities() {
        let format = UnknownSubtitle43;
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Line one\nLine two & <more>",
            TimeCode::new(60_000.0),
            TimeCode::new(63_000.0),
        )]);
        let written = write(&format, &subtitle);
        assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<parfums>"));
        assert!(written.contains("<subtitle end=\"1:03\" start=\"1:00\">Line one<br />Line two &amp; &lt;more&gt;</subtitle>"));
        let loaded = load(&format, &written, "cues.xml");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Line one\nLine two & <more>");
        assert_close(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            60_000.0,
        );
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 63_000.0);
    }

    #[test]
    fn unknown43_reads_nested_spans_and_three_part_times() {
        let format = UnknownSubtitle43;
        let source = "<parfums><subtitle start=\"01:02:03\" end=\"01:02:05\"><span>Outer <span>inner<br />next</span></span></subtitle></parfums>";
        let loaded = load(&format, source, "cues.xml");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Outer inner\nnext");
        assert_close(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            (3600.0 + 123.0) * 1000.0,
        );
    }

    #[test]
    fn unknown43_detection_and_rejection() {
        let format = UnknownSubtitle43;
        let good = "<parfums><subtitle start=\"0:01\" end=\"0:02\">Hi</subtitle></parfums>";
        assert!(format.is_mine(&lines(good), "cues.xml"));
        assert!(!format.is_mine(
            &lines("<other><subtitle start=\"0:01\" end=\"0:02\">Hi</subtitle></other>"),
            "cues.xml"
        ));
        assert!(!format.is_mine(&lines("<parfums></parfums>"), "cues.xml"));
        assert!(!format.is_mine(&lines("not xml"), "cues.xml"));
        assert_malformed(&format, "<parfums><subtitle", "cues.xml");
        assert_malformed(&format, "<other/>", "cues.xml");
    }

    #[test]
    fn unknown44_round_trips_and_fills_end_times() {
        let format = UnknownSubtitle44;
        let written = write(&format, &sample());
        let out_lines: Vec<&str> = written.lines().collect();
        // First cue (index % 50 == 1) has an end line because of the 1000 ms gap.
        assert_eq!(out_lines.len(), 3);
        let first_prefix = format!("{:<35}00:00:01:00", "Hello world");
        assert!(out_lines[0].starts_with(&first_prefix), "{}", out_lines[0]);
        assert_eq!(
            &out_lines[0][first_prefix.len()..],
            format!("{}1", " ".repeat(25))
        );
        assert_eq!(out_lines[1], format!("{}00:00:03:00", " ".repeat(34)));
        assert!(out_lines[2].starts_with("Second line"));
        assert!(out_lines[2].ends_with("00:00:04:00"));
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3976.0);
        assert_close(loaded.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        let expected_last = 4000.0 + optimal_display_milliseconds("Second line", OPTIMAL_CPS);
        assert_close(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            expected_last,
        );
    }

    #[test]
    fn unknown44_handles_index_suffix_and_long_text() {
        let format = UnknownSubtitle44;
        let text = "x".repeat(40);
        let source = format!("{text} 00:00:01:00         7\n");
        let loaded = load(&format, &source, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, text);
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert!(format.is_mine(&lines(&source), "cues.txt"));
        assert!(!format.is_mine(&lines("short 00:00:01:00"), "cues.txt"));
        assert_malformed(&format, "short 00:00:01:00", "cues.txt");
    }

    #[test]
    fn unknown45_round_trips_through_rtf() {
        let format = UnknownSubtitle45;
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "First cue",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        )]);
        let written = write(&format, &subtitle);
        assert!(written.starts_with("{\\rtf1"));
        assert!(written.contains("CRULIC R1"));
        let loaded = load(&format, &written, "cues.rtf");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "First cue");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn unknown45_rejects_non_rtf_and_checks_extension() {
        let format = UnknownSubtitle45;
        let written = write(&format, &sample());
        assert!(format.is_mine(&lines(&written), "cues.rtf"));
        assert!(!format.is_mine(&lines(&written), "cues.txt"));
        assert_malformed(&format, "plain text", "cues.rtf");
        let header_only_rtf = "{\\rtf1 0 2 1.0 1.0 3.0 048 0400 0040 0500 100 100 0 100 0 6600 6600 01\\par CRULIC R1\\par ST 0 EB 3.10\\par @\\par}";
        assert!(!format.is_mine(&lines(header_only_rtf), "cues.rtf"));
        assert_malformed(&format, header_only_rtf, "cues.rtf");
    }

    #[test]
    fn unknown46_round_trips_and_fills_end_times() {
        let format = UnknownSubtitle46;
        let written = write(&format, &sample());
        assert!(written.contains("0:00:01:00AM"));
        assert!(written.contains("0:00:04:00AM"));
        let loaded = load(&format, &written, "cues.pst");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3999.0);
        assert_close(loaded.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        let expected_last = 4000.0 + optimal_display_milliseconds("Second line", OPTIMAL_CPS);
        assert_close(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            expected_last,
        );
    }

    #[test]
    fn unknown46_skips_blank_lines_and_detects() {
        let format = UnknownSubtitle46;
        let source = "First cue                           0:00:01:00AM\n\nSecond cue                          0:00:04:00AM\n";
        let loaded = load(&format, source, "cues.pst");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "First cue");
        assert_eq!(loaded.paragraphs[1].text, "Second cue");
        assert!(format.is_mine(&lines(source), "cues.pst"));
        assert!(!format.is_mine(&lines("plain text"), "cues.pst"));
        assert_malformed(&format, "plain text", "cues.pst");
    }

    #[test]
    fn unknown47_round_trips_and_uses_default_last_duration() {
        let format = UnknownSubtitle47;
        let written = write(&format, &sample());
        assert!(written.starts_with("0:00:01:00\tHello world\n0:00:04:00\tSecond line"));
        let loaded = load(&format, &written, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_close(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(loaded.paragraphs[0].end_time.total_milliseconds(), 3999.0);
        let expected_last = 4000.0 + NEW_EMPTY_DEFAULT_MS;
        assert_close(
            loaded.paragraphs[1].end_time.total_milliseconds(),
            expected_last,
        );
    }

    #[test]
    fn unknown47_detection_excludes_time_codes_only_two() {
        let format = UnknownSubtitle47;
        let written = write(&format, &sample());
        assert!(format.is_mine(&lines(&written), "cues.txt"));
        assert!(!format.is_mine(&lines("plain"), "cues.txt"));
        let time_codes_only_2 = "1:01:08:05\t1:01:10:21\n2:01:08:05\t2:01:10:21\n";
        assert!(!format.is_mine(&lines(time_codes_only_2), "cues.txt"));
        assert_malformed(&format, "plain", "cues.txt");
    }

    #[test]
    fn unknown47_fills_end_times_and_caps_long_cues() {
        let format = UnknownSubtitle47;
        let single = load(&format, "9:00:00:00\tLast cue\n", "cues.txt");
        assert_eq!(single.paragraphs.len(), 1);
        assert_close(
            single.paragraphs[0].start_time.total_milliseconds(),
            9.0 * 3600.0 * 1000.0,
        );
        assert_close(
            single.paragraphs[0].end_time.total_milliseconds(),
            9.0 * 3600.0 * 1000.0 + NEW_EMPTY_DEFAULT_MS,
        );

        // A cue longer than 8 s before the next cue is capped to the optimal
        // display time (here the 8000 ms upper bound for 400 characters).
        let long_text = "x".repeat(400);
        let source = format!("9:00:00:00\t{long_text}\n9:00:20:00\tNext\n");
        let loaded = load(&format, &source, "cues.txt");
        assert_eq!(loaded.paragraphs.len(), 2);
        let optimal = optimal_display_milliseconds(&long_text, OPTIMAL_CPS);
        assert_eq!(optimal, MAX_DISPLAY_MS);
        assert_close(
            loaded.paragraphs[0].end_time.total_milliseconds(),
            9.0 * 3600.0 * 1000.0 + optimal,
        );
        assert_close(
            loaded.paragraphs[1].start_time.total_milliseconds(),
            9.0 * 3600.0 * 1000.0 + 20_000.0,
        );
    }

    #[test]
    fn hostile_input_never_panics() {
        let hostile = [
            "",
            "{\\rtf",
            "{\\rtf1 junk",
            "*         ",
            "SUB[0",
            "0.1",
            "9.99",
            "0 00:00:00:00 00:00:00:00",
            "<parfums><subtitle start=\"x\" end=\"y\">",
            "7:00:01:27AM",
            "1:00:00:00\t",
            "00001.00-00003.00",
            "x 00:00:01:00         1",
            "9:99 – 99:99",
        ];
        for text_value in hostile {
            let input = lines(text_value);
            let mut subtitle = Subtitle::empty();
            let _ = UnknownSubtitle37.is_mine(&input, "x.rtf");
            let _ = UnknownSubtitle38.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle39.is_mine(&input, "x.rtf");
            let _ = UnknownSubtitle40.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle41.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle42.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle43.is_mine(&input, "x.xml");
            let _ = UnknownSubtitle44.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle45.is_mine(&input, "x.rtf");
            let _ = UnknownSubtitle46.is_mine(&input, "x.pst");
            let _ = UnknownSubtitle47.is_mine(&input, "x.txt");
            let _ = UnknownSubtitle37.load_subtitle(&mut subtitle, &input, "x.rtf");
            let _ = UnknownSubtitle38.load_subtitle(&mut subtitle, &input, "x.txt");
            let _ = UnknownSubtitle39.load_subtitle(&mut subtitle, &input, "x.rtf");
            let _ = UnknownSubtitle40.load_subtitle(&mut subtitle, &input, "x.txt");
            let _ = UnknownSubtitle41.load_subtitle(&mut subtitle, &input, "x.txt");
            let _ = UnknownSubtitle42.load_subtitle(&mut subtitle, &input, "x.txt");
            let _ = UnknownSubtitle43.load_subtitle(&mut subtitle, &input, "x.xml");
            let _ = UnknownSubtitle44.load_subtitle(&mut subtitle, &input, "x.txt");
            let _ = UnknownSubtitle45.load_subtitle(&mut subtitle, &input, "x.rtf");
            let _ = UnknownSubtitle46.load_subtitle(&mut subtitle, &input, "x.pst");
            let _ = UnknownSubtitle47.load_subtitle(&mut subtitle, &input, "x.txt");
        }
    }
}
