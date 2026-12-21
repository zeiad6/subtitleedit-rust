//! Unknown format family, pack A: `Unknown 1` … `Unknown 36`.
//!
//! C# references: `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle1.cs` …
//! `UnknownSubtitle36.cs`.
//!
//! # Documented differences / limits
//!
//! - The C# code interpolates `Environment.NewLine`; the Rust writers emit
//!   [`NEWLINE`] (`\n`) instead, as every writer in this crate does. Where the
//!   C# format string embeds a literal `\r\n`, that literal is reproduced.
//! - Frame-based time codes use the C# default frame rate (23.976 nominal,
//!   24/1.001 for conversion) because the Rust port has no global
//!   configuration object.
//! - `Utilities.AutoBreakLine` (the two-line reflow used by Unknown 6 and
//!   Unknown 20) is not ported. Those writers keep the first line and join the
//!   remaining lines into the second one so no text is dropped.
//! - `HtmlUtil.RemoveHtmlTags` is the crate's simplified
//!   [`strip_html_tags`] port.
//! - RTF handling (Unknown 16, 21, 23, 24) is a pragmatic subset: it decodes
//!   the RTF that `StringExtensions.ToRtf` emits (`\par`, `\tab`, `\'hh`,
//!   `\uN`, escaped braces) and ignores font/style/info tables. It is not a
//!   full RTF engine.
//! - The C# property setters validate time-code ranges; the Rust `TimeCode`
//!   stores the total directly, so out-of-range fields carry over instead of
//!   being rejected.
//! - XML formats are parsed by hand (no XML crate), matching the existing
//!   ports: elements, attributes and the five predefined entities plus
//!   numeric references are understood; DTDs and namespaces beyond literal
//!   names are not.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    self, DEFAULT_FRAME_RATE, NEWLINE, optimal_display_milliseconds, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_MS_BETWEEN_LINES: f64 = 24.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn time(hours: i64, minutes: i64, seconds: i64, milliseconds: i64) -> TimeCode {
    TimeCode::new((hours * 3600 + minutes * 60 + seconds) as f64 * 1000.0 + milliseconds as f64)
}

/// `(hours, minutes, seconds, milliseconds)` of a total, like the C# `TimeSpan`
/// component properties. Negative totals are treated as zero.
fn ms_parts(total_ms: f64) -> (i64, i64, i64, i64) {
    let total = total_ms.max(0.0).trunc() as i64;
    let ms = total % 1000;
    let seconds = total / 1000;
    (seconds / 3600, (seconds / 60) % 60, seconds % 60, ms)
}

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn round_half_away(value: f64) -> f64 {
    value.round()
}

fn ms_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let frame_rate = DEFAULT_FRAME_RATE;
    let time_code_rate = 24.0;
    let frames = round_half_away(milliseconds / (TimeCode::BASE_UNIT / time_code_rate)) as i64;
    if frames as f64 >= frame_rate {
        (frame_rate - 0.01) as i64
    } else {
        frames
    }
}

fn frames_to_ms(frames: f64) -> f64 {
    text::frames_to_milliseconds_max_999(frames)
}

/// C# `TimeCode.ToHHMMSSFF` / `ToHHMMSSPeriodFF`: the frame field carries into
/// the next second when it reaches the frame rate.
fn encode_time_code_with_separator(time_code: &TimeCode, separator: char) -> String {
    let total = time_code.total_milliseconds();
    let raw_frames = round_half_away((total % 1000.0) / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE));
    let (hours, minutes, seconds, frames) = if raw_frames >= DEFAULT_FRAME_RATE - 0.001 {
        let (h, m, s, _) = ms_parts(total + 1000.0);
        (h, m, s, 0)
    } else {
        let (h, m, s, _) = ms_parts(total);
        (h, m, s, ms_to_frames_max_frame_rate(total % 1000.0))
    };
    format!("{hours:02}:{minutes:02}:{seconds:02}{separator}{frames:02}")
}

fn encode_hhmmssff(time_code: &TimeCode) -> String {
    encode_time_code_with_separator(time_code, ':')
}

fn encode_hhmmss_period_ff(time_code: &TimeCode) -> String {
    encode_time_code_with_separator(time_code, '.')
}

/// C# `DecodeTimeCodeFramesFourParts` at the default frame rate.
fn decode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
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
    Some(time(hours, minutes, seconds, frames_to_ms(frames) as i64))
}

/// C# `DecodeTimeCodeFramesTwoParts`.
fn decode_frames_two_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 2 {
        return None;
    }
    let seconds: i64 = parts[0].parse().ok()?;
    let frames: f64 = parts[1].parse().ok()?;
    Some(time(0, 0, seconds, frames_to_ms(frames) as i64))
}

/// C# `DecodeTimeCodeFrames(timestamp, splitChars)`: split, drop empties, then
/// the four-part decoder.
fn decode_frames(text_value: &str, split_chars: &[char]) -> Option<TimeCode> {
    let parts: Vec<&str> = text_value
        .split(split_chars)
        .filter(|part| !part.is_empty())
        .collect();
    decode_frames_four_parts(&parts)
}

fn is_digit(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_ascii_digit())
}

fn take_digits(chars: &[char], mut index: usize) -> Option<usize> {
    let start = index;
    while chars.get(index).is_some_and(|c| c.is_ascii_digit()) {
        index += 1;
    }
    if index > start { Some(index) } else { None }
}

fn take_char(chars: &[char], index: usize, expected: char) -> Option<usize> {
    if chars.get(index) == Some(&expected) {
        Some(index + 1)
    } else {
        None
    }
}

/// Matches the ASCII shape `dd:dd:dd` at `index`.
fn match_hhmmss(chars: &[char], mut index: usize) -> Option<usize> {
    for part in 0..3 {
        if part > 0 {
            index = take_char(chars, index, ':')?;
        }
        if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
            return None;
        }
        index += 2;
    }
    Some(index)
}

/// Trial load, the Rust equivalent of the C# base `IsMine`
/// (`subtitle.Paragraphs.Count > _errorCount`): the format's own loader must
/// accept the lines and produce at least one cue.
fn trial_claims(format: &dyn SubtitleFormat, lines: &[String], file_name: &str) -> bool {
    let mut subtitle = Subtitle::empty();
    format
        .load_subtitle(&mut subtitle, lines, file_name)
        .is_ok()
        && !subtitle.paragraphs.is_empty()
}

fn joined(lines: &[String]) -> String {
    lines.join(NEWLINE)
}

// -- XML mini helpers -------------------------------------------------------

fn xml_escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(value: &str) -> String {
    xml_escape_text(value).replace('"', "&quot;")
}

fn xml_unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        output.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            output.push('&');
            output.push_str(after);
            return output;
        };
        let entity = &after[..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        match decoded {
            Some(c) => output.push(c),
            None => {
                output.push('&');
                output.push_str(entity);
                output.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    output.push_str(rest);
    output
}

/// One parsed XML element: its open-tag attributes and its inner text.
struct XmlElement<'a> {
    attrs: &'a str,
    inner: &'a str,
}

fn xml_elements<'a>(document: &'a str, tag: &str) -> Vec<XmlElement<'a>> {
    let mut elements = Vec::new();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut position = 0usize;
    while let Some(relative) = document[position..].find(&open) {
        let start = position + relative;
        let after = start + open.len();
        match document[after..].chars().next() {
            Some(c) if c.is_whitespace() || c == '>' || c == '/' => {}
            _ => {
                position = after;
                continue;
            }
        }
        let Some(gt) = document[start..].find('>') else {
            break;
        };
        if document[start..start + gt].ends_with('/') {
            position = start + gt + 1;
            continue;
        }
        let body_start = start + gt + 1;
        let Some(end_relative) = document[body_start..].find(&close) else {
            break;
        };
        elements.push(XmlElement {
            attrs: &document[after..start + gt],
            inner: &document[body_start..body_start + end_relative],
        });
        position = body_start + end_relative + close.len();
    }
    elements
}

fn xml_self_closing<'a>(document: &'a str, tag: &str) -> Vec<&'a str> {
    let mut elements = Vec::new();
    let open = format!("<{tag}");
    let mut position = 0usize;
    while let Some(relative) = document[position..].find(&open) {
        let start = position + relative;
        let after = start + open.len();
        match document[after..].chars().next() {
            Some(c) if c.is_whitespace() || c == '/' || c == '>' => {}
            _ => {
                position = after;
                continue;
            }
        }
        let Some(gt) = document[start..].find('>') else {
            break;
        };
        if document[start..start + gt].ends_with('/') {
            elements.push(&document[after..start + gt]);
        }
        position = start + gt + 1;
    }
    elements
}

fn xml_attr(attrs: &str, name: &str) -> Option<String> {
    let chars: Vec<char> = attrs.chars().collect();
    let name_chars: Vec<char> = name.chars().collect();
    let mut index = 0usize;
    while index + name_chars.len() <= chars.len() {
        if chars[index..index + name_chars.len()] == name_chars[..]
            && (index == 0 || chars[index - 1].is_whitespace())
        {
            let mut cursor = index + name_chars.len();
            while chars.get(cursor).is_some_and(|c| c.is_whitespace()) {
                cursor += 1;
            }
            if chars.get(cursor) != Some(&'=') {
                index += 1;
                continue;
            }
            cursor += 1;
            while chars.get(cursor).is_some_and(|c| c.is_whitespace()) {
                cursor += 1;
            }
            let quote = *chars.get(cursor)?;
            if quote != '"' && quote != '\'' {
                return None;
            }
            cursor += 1;
            let start = cursor;
            while chars.get(cursor).is_some_and(|c| *c != quote) {
                cursor += 1;
            }
            if cursor >= chars.len() {
                return None;
            }
            return Some(xml_unescape(
                &chars[start..cursor].iter().collect::<String>(),
            ));
        }
        index += 1;
    }
    None
}

// -- RTF helpers -----------------------------------------------------------

fn cp1252_to_char(byte: u8) -> char {
    match byte {
        0x80 => '€',
        0x82 => '‚',
        0x83 => 'ƒ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => 'ˆ',
        0x89 => '‰',
        0x8a => 'Š',
        0x8b => '‹',
        0x8c => 'Œ',
        0x8e => 'Ž',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9a => 'š',
        0x9b => '›',
        0x9c => 'œ',
        0x9e => 'ž',
        0x9f => 'Ÿ',
        _ => byte as char,
    }
}

/// Port of C# `StringExtensions.ToRtf()` (plain text -> RTF).
pub(crate) fn to_rtf(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 16);
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '{' => escaped.push_str("\\{"),
            '}' => escaped.push_str("\\}"),
            '\n' => escaped.push_str("\\par\n"),
            '\r' => {}
            c if (c as u32) <= 0x7f => escaped.push(c),
            c => {
                escaped.push_str("\\u");
                escaped.push_str(&(c as u32).to_string());
                escaped.push('?');
            }
        }
    }
    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl\\f0\\fswiss Helvetica;}}\\f0\\pard {escaped}\\par\n}}"
    )
}

fn is_hex_digit(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_hexdigit())
}

/// Port of C# `RichTextToPlainText.ConvertToText` / `StringExtensions.FromRtf`
/// for the RTF the C# writers produce: control words, escaped specials, hex
/// escapes, unicode escapes, groups, and the ignorable font/style tables.
pub(crate) fn from_rtf(rtf: &str) -> String {
    let chars: Vec<char> = rtf.chars().collect();
    let mut output = String::new();
    let mut index = 0usize;
    let mut ignore_stack: Vec<bool> = Vec::new();
    let mut unicode_skip = 1usize;
    let mut skip_chars = 0usize;

    while index < chars.len() {
        let c = chars[index];
        let ignoring = ignore_stack.last().copied().unwrap_or(false);
        match c {
            '{' => {
                ignore_stack.push(ignoring);
                index += 1;
            }
            '}' => {
                ignore_stack.pop();
                index += 1;
            }
            '\\' => {
                index += 1;
                let Some(next) = chars.get(index).copied() else {
                    break;
                };
                if next == '\'' {
                    if is_hex_digit(chars.get(index + 1).copied())
                        && is_hex_digit(chars.get(index + 2).copied())
                    {
                        let hex: String = chars[index + 1..index + 3].iter().collect();
                        if let Ok(byte) = u8::from_str_radix(&hex, 16)
                            && !ignoring
                        {
                            output.push(cp1252_to_char(byte));
                        }
                        index += 3;
                    } else {
                        index += 1;
                    }
                } else if next == '\\' || next == '{' || next == '}' {
                    if !ignoring {
                        output.push(next);
                    }
                    index += 1;
                } else if next == '*' {
                    if let Some(last) = ignore_stack.last_mut() {
                        *last = true;
                    }
                    index += 1;
                } else if next == '~' {
                    if !ignoring {
                        output.push('\u{00A0}');
                    }
                    index += 1;
                } else if next == '-' {
                    if !ignoring {
                        output.push('\u{00AD}');
                    }
                    index += 1;
                } else if next == '_' {
                    if !ignoring {
                        output.push('\u{2011}');
                    }
                    index += 1;
                } else if next.is_ascii_alphabetic() {
                    let start = index;
                    while chars.get(index).is_some_and(|c| c.is_ascii_alphabetic()) {
                        index += 1;
                    }
                    let word: String = chars[start..index].iter().collect();
                    let mut negative = false;
                    if chars.get(index) == Some(&'-') {
                        negative = true;
                        index += 1;
                    }
                    let number_start = index;
                    while chars.get(index).is_some_and(|c| c.is_ascii_digit()) {
                        index += 1;
                    }
                    let parameter: Option<i64> = if index > number_start {
                        let text: String = chars[number_start..index].iter().collect();
                        text.parse()
                            .ok()
                            .map(|value: i64| if negative { -value } else { value })
                    } else {
                        None
                    };
                    if chars.get(index) == Some(&' ') {
                        index += 1;
                    }
                    if ignoring {
                        continue;
                    }
                    match word.as_str() {
                        "par" | "line" => output.push('\n'),
                        "tab" => output.push('\t'),
                        "uc" => unicode_skip = parameter.unwrap_or(1).max(0) as usize,
                        "u" => {
                            let mut value = parameter.unwrap_or(0);
                            if value < 0 {
                                value += 65536;
                            }
                            if let Some(ch) = char::from_u32(value as u32) {
                                output.push(ch);
                            }
                            skip_chars = unicode_skip;
                        }
                        "fonttbl" | "stylesheet" | "info" | "colortbl" | "header" | "footer"
                        | "pict" | "object" | "listtable" | "listoverridetable" | "rsidtbl"
                        | "generator" | "xmlnstbl" => {
                            if let Some(last) = ignore_stack.last_mut() {
                                *last = true;
                            }
                        }
                        _ => {}
                    }
                } else {
                    index += 1;
                }
            }
            '\r' | '\n' => {
                index += 1;
            }
            _ => {
                if skip_chars > 0 {
                    skip_chars -= 1;
                } else if !ignoring {
                    output.push(c);
                }
                index += 1;
            }
        }
    }
    output
}

pub(crate) fn starts_with_rtf_header(lines: &[String]) -> bool {
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        return line.trim_start().starts_with("{\\rtf");
    }
    false
}

pub(crate) fn join_lines_trimmed(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join(NEWLINE)
}

// ---------------------------------------------------------------------------
// Unknown 1
// ---------------------------------------------------------------------------

/// Unknown 1 (`.txt`): `m:ss – m:ss text` cue lines.
///
/// C# reference: `UnknownSubtitle1.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle1;

fn unknown1_prefix_len(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    let mut index = take_digits(&chars, 0)?;
    index = take_char(&chars, index, ':')?;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return None;
    }
    index += 2;
    index = take_char(&chars, index, ' ')?;
    index = take_char(&chars, index, '–')?;
    index = take_char(&chars, index, ' ')?;
    index = take_digits(&chars, index)?;
    index = take_char(&chars, index, ':')?;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return None;
    }
    index += 2;
    take_char(&chars, index, ' ')
}

fn decode_unknown1_time(code: &str) -> Option<TimeCode> {
    let mut parts = code.trim().split(':');
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(time(0, minutes, seconds, 0))
}

fn encode_unknown1_time(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(time_code.total_milliseconds());
    let total_minutes = minutes + hours * 60;
    let mut total_seconds = seconds;
    if milliseconds >= 500 {
        total_seconds += 1;
    }
    format!("{total_minutes}:{total_seconds:02}")
}

impl SubtitleFormat for UnknownSubtitle1 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 1"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| line.chars().count() > 11 && unknown1_prefix_len(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        let mut buffer = String::new();
        for line in lines {
            if line.chars().count() > 11
                && let Some(prefix) = unknown1_prefix_len(line)
            {
                if let Some(previous) = subtitle.paragraphs.last_mut() {
                    previous.text = format!("{}\n{}", previous.text, buffer).trim().to_string();
                }
                let prefix_text: String = line.chars().take(prefix).collect();
                let parts: Vec<&str> = prefix_text
                    .split(['–', ' '])
                    .filter(|part| !part.is_empty())
                    .collect();
                let decoded = if parts.len() >= 2 {
                    match (
                        decode_unknown1_time(parts[0]),
                        decode_unknown1_time(parts[1]),
                    ) {
                        (Some(start), Some(end)) => Some((start, end)),
                        _ => None,
                    }
                } else {
                    None
                };
                match decoded {
                    Some((start, end)) => {
                        let rest: String = line.chars().skip(prefix).collect();
                        subtitle
                            .paragraphs
                            .push(Paragraph::new(0, rest.trim(), start, end));
                        buffer.clear();
                    }
                    None => {
                        errors += 1;
                    }
                }
                if errors > 20 {
                    break;
                }
                continue;
            }
            if subtitle.paragraphs.is_empty() {
                errors += 1;
            } else {
                buffer.push_str(line);
                buffer.push('\n');
            }
            if errors > 20 {
                break;
            }
        }
        if let Some(previous) = subtitle.paragraphs.last_mut() {
            previous.text = format!("{}\n{}", previous.text, buffer).trim().to_string();
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 1 time-code line found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{} – {} {}{}",
                encode_unknown1_time(&paragraph.start_time),
                encode_unknown1_time(&paragraph.end_time),
                paragraph.text,
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}
// ---------------------------------------------------------------------------
// Unknown 2
// ---------------------------------------------------------------------------

/// Unknown 2 (`.txt`): `Subtitle number:` / `Start time (or frames):` /
/// `End time (or frames):` / `Subtitle text:` blocks.
///
/// C# reference: `UnknownSubtitle2.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle2;

#[derive(Clone, Copy, PartialEq)]
enum Unknown2Expecting {
    Number,
    StartTime,
    EndTime,
    Text,
}

fn decode_unknown2_time(line: &str) -> Option<TimeCode> {
    let normalized = line.trim().replace(',', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() < 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, milliseconds))
}

fn encode_unknown2_time(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(time_code.total_milliseconds());
    format!("{hours:02}:{minutes:02}:{seconds:02},{milliseconds:03}:0000000000")
}

impl SubtitleFormat for UnknownSubtitle2 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 2"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| line.starts_with("Subtitle number: "))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph =
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
        let mut has_paragraph = false;
        let mut expecting = Unknown2Expecting::Number;
        for line in lines {
            match expecting {
                Unknown2Expecting::Number => {
                    if line.starts_with("Subtitle number: ") {
                        expecting = Unknown2Expecting::StartTime;
                    }
                }
                Unknown2Expecting::StartTime => {
                    if line.starts_with("Start time (or frames): ") {
                        if let Some(tc) = decode_unknown2_time(&line[23..]) {
                            paragraph.start_time = tc;
                        }
                        has_paragraph = true;
                        expecting = Unknown2Expecting::EndTime;
                    }
                }
                Unknown2Expecting::EndTime => {
                    if line.starts_with("End time (or frames): ") {
                        if let Some(tc) = decode_unknown2_time(&line[21..]) {
                            paragraph.end_time = tc;
                        }
                        expecting = Unknown2Expecting::Text;
                    }
                }
                Unknown2Expecting::Text => {
                    if line.starts_with("Subtitle text: ") {
                        let text = line[14..].trim().replace('|', "\n");
                        paragraph.text = text;
                        if has_paragraph {
                            subtitle.paragraphs.push(paragraph.clone());
                        }
                        paragraph = Paragraph::new(
                            0,
                            String::new(),
                            TimeCode::new(0.0),
                            TimeCode::new(0.0),
                        );
                        has_paragraph = false;
                        expecting = Unknown2Expecting::Number;
                    }
                }
            }
        }
        if !paragraph.text.trim().is_empty() {
            subtitle.paragraphs.push(paragraph);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 2 cue block found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "Subtitle number: {}\r\nStart time (or frames): {}\r\nEnd time (or frames): {}\r\nSubtitle text: {}\r\n",
                paragraph.number,
                encode_unknown2_time(&paragraph.start_time),
                encode_unknown2_time(&paragraph.end_time),
                paragraph.text.replace('\n', "|")
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 3
// ---------------------------------------------------------------------------

/// Unknown 3 (`.txt`): `start_ms||end_ms||text||` lines.
///
/// C# reference: `UnknownSubtitle3.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle3;

fn split_unknown3_line(line: &str) -> Option<(i64, i64, String)> {
    let parts: Vec<&str> = line.split('|').filter(|part| !part.is_empty()).collect();
    if parts.len() != 3 {
        return None;
    }
    let start: i64 = parts[0].trim().parse().ok()?;
    let end: i64 = parts[1].trim().parse().ok()?;
    Some((start, end, parts[2].to_string()))
}

impl SubtitleFormat for UnknownSubtitle3 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 3"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| {
            split_unknown3_line(line).is_some_and(|(start, end, _)| start >= 0 && end >= 0)
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            if let Some((start, end, text)) = split_unknown3_line(line) {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text.replace("\\~", "\n"),
                    TimeCode::new(start as f64),
                    TimeCode::new(end as f64),
                ));
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 3 cue line found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}||{}||{}||{}",
                paragraph.start_time.total_milliseconds().round() as i64,
                paragraph.end_time.total_milliseconds().round() as i64,
                paragraph.text.replace('\n', "\\~"),
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 4
// ---------------------------------------------------------------------------

/// Unknown 4 (`.sub`): `hh:mm:ss.cc, hh:mm:ss.cc` then one text line.
///
/// C# reference: `UnknownSubtitle4.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle4;

fn match_unknown4_clock(chars: &[char], mut index: usize) -> Option<usize> {
    for part in 0..3 {
        if part > 0 {
            index = take_char(chars, index, ':')?;
        }
        if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
            return None;
        }
        index += 2;
    }
    index += 1; // the regex `.` is any character
    if index > chars.len() {
        return None;
    }
    take_digits(chars, index)
}

fn is_unknown4_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_unknown4_clock(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ',') else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ' ') else {
        return false;
    };
    match_unknown4_clock(&chars, index) == Some(chars.len())
}

fn parse_fraction(value: &str) -> Option<i64> {
    let parsed: i64 = value.parse().ok()?;
    Some(match value.len() {
        1 => parsed * 100,
        2 => parsed * 10,
        _ => parsed,
    })
}

fn decode_formatting(text: &str) -> String {
    text.replace('|', "\n")
        .replace("[br]", "\n")
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("{\\i1}", "<i>")
        .replace("{\\i0}", "</i>")
        .replace("{\\i}", "</i>")
        .replace("{\\b1}", "<b>'")
        .replace("{\\b0}", "</b>")
        .replace("{\\b}", "</b>")
        .replace("{\\u1}", "<u>")
        .replace("{\\u0}", "</u>")
        .replace("{\\u}", "</u>")
}

fn encode_formatting(text: &str) -> String {
    text.replace('\n', "|")
        .replace("<i>", "{\\i1}")
        .replace("</i>", "{\\i0}")
        .replace("<b>", "{\\b1}")
        .replace("</b>", "{\\b0}")
        .replace("<u>", "{\\u1}")
        .replace("</u>", "{\\u0}")
}

impl SubtitleFormat for UnknownSubtitle4 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Unknown 4"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_unknown4_time_line(line))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph =
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
        let mut expecting_text = false;
        for line in lines {
            if line.chars().nth(2) == Some(':') && is_unknown4_time_line(line) {
                let parts: Vec<&str> = line
                    .split([':', ',', '.', ' '])
                    .filter(|part| !part.is_empty())
                    .collect();
                if parts.len() == 8 {
                    let decoded = (|| {
                        let start_hours: i64 = parts[0].parse().ok()?;
                        let start_minutes: i64 = parts[1].parse().ok()?;
                        let start_seconds: i64 = parts[2].parse().ok()?;
                        let start_ms = parse_fraction(parts[3])?;
                        let end_hours: i64 = parts[4].parse().ok()?;
                        let end_minutes: i64 = parts[5].parse().ok()?;
                        let end_seconds: i64 = parts[6].parse().ok()?;
                        let end_ms = parse_fraction(parts[7])?;
                        Some((
                            time(start_hours, start_minutes, start_seconds, start_ms),
                            time(end_hours, end_minutes, end_seconds, end_ms),
                        ))
                    })();
                    match decoded {
                        Some((start, end)) => {
                            paragraph.start_time = start;
                            paragraph.end_time = end;
                            expecting_text = true;
                        }
                        None => expecting_text = false,
                    }
                }
            } else if expecting_text && !line.is_empty() {
                paragraph.text = decode_formatting(line);
                subtitle.paragraphs.push(paragraph.clone());
                paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                expecting_text = false;
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 4 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let (sh, sm, ss, sms) = ms_parts(paragraph.start_time.total_milliseconds());
            let (eh, em, es, ems) = ms_parts(paragraph.end_time.total_milliseconds());
            output.push_str(&format!(
                "{sh:02}:{sm:02}:{ss:02}.{:02}, {eh:02}:{em:02}:{es:02}.{:02}{}{}{}",
                (sms as f64 / 10.0).round() as i64,
                (ems as f64 / 10.0).round() as i64,
                NEWLINE,
                encode_formatting(&paragraph.text),
                NEWLINE
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 5
// ---------------------------------------------------------------------------

/// Unknown 5 (`.xml`): `<transcript><text start="s" dur="s">…</text></transcript>`.
///
/// C# reference: `UnknownSubtitle5.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle5;

impl SubtitleFormat for UnknownSubtitle5 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 5"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<transcript") && all.contains("<text") && all.contains("start=")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("<text") || !all.contains("start=") {
            return Err(FormatError::LoadFailed(
                "no Unknown 5 transcript found".to_string(),
            ));
        }
        for element in xml_elements(&all, "text") {
            let Some(start) = xml_attr(element.attrs, "start") else {
                continue;
            };
            let Some(duration) = xml_attr(element.attrs, "dur") else {
                continue;
            };
            let start: f64 = start.replace(',', ".").parse().unwrap_or(0.0);
            let duration: f64 = duration.replace(',', ".").parse().unwrap_or(0.0);
            let text_value = xml_unescape(element.inner).replace("&quot;", "\"");
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text_value,
                TimeCode::new(start * TimeCode::BASE_UNIT),
                TimeCode::new((start + duration) * TimeCode::BASE_UNIT),
            ));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 5 text element found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<transcript>\n");
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds() / TimeCode::BASE_UNIT;
            let duration = (paragraph.end_time.total_milliseconds()
                - paragraph.start_time.total_milliseconds())
                / TimeCode::BASE_UNIT;
            output.push_str(&format!(
                "  <text start=\"{}\" dur=\"{}\">{}</text>\n",
                start,
                duration,
                xml_escape_text(&paragraph.text)
            ));
        }
        output.push_str("</transcript>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 6
// ---------------------------------------------------------------------------

/// Unknown 6 (`.titl`): a fixed header followed by frame pairs, a
/// six-number line and up to two text lines.
///
/// C# reference: `UnknownSubtitle6.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle6;

fn unknown6_centiseconds(time_code: &TimeCode) -> String {
    ((time_code.total_milliseconds() / 10.0).round() as i64).to_string()
}

fn is_unknown6_time_pair(line: &str) -> bool {
    // ^\d+\s+\d+$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(mut index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(end) = take_digits(&chars, index) else {
        return false;
    };
    index = end;
    index == chars.len()
}

fn take_whitespace(chars: &[char], mut index: usize) -> Option<usize> {
    let start = index;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    if index > start { Some(index) } else { None }
}

fn is_unknown6_before_text(line: &str) -> bool {
    // ^\d\s+\d\s+\d\s+\d\s+\d\s+\d$
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    for part in 0..6 {
        if part > 0 {
            let Some(next) = take_whitespace(&chars, index) else {
                return false;
            };
            index = next;
        }
        if !is_digit(chars.get(index)) {
            return false;
        }
        index += 1;
    }
    index == chars.len()
}

impl SubtitleFormat for UnknownSubtitle6 {
    fn extension(&self) -> &str {
        "titl"
    }

    fn name(&self) -> &str {
        "Unknown 6"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        lines.iter().any(|line| is_unknown6_time_pair(line.trim()))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph =
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
        let mut has_paragraph = false;
        let mut expecting_text = false;
        for line in lines {
            let s = line.trim();
            if s.chars().count() > 2
                && s.chars().next().is_some_and(|c| c.is_ascii_digit())
                && is_unknown6_time_pair(s)
            {
                if has_paragraph && !paragraph.text.is_empty() {
                    subtitle.paragraphs.push(paragraph.clone());
                }
                paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                let parts: Vec<&str> = s.split_whitespace().collect();
                if parts.len() == 2 {
                    if let (Ok(start), Ok(end)) = (parts[0].parse::<i64>(), parts[1].parse::<i64>())
                    {
                        paragraph.start_time = TimeCode::new(start as f64 * 10.0);
                        paragraph.end_time = TimeCode::new(end as f64 * 10.0);
                        has_paragraph = true;
                        expecting_text = false;
                    } else {
                        has_paragraph = false;
                    }
                }
            } else if s.chars().count() > 2
                && s.chars().next().is_some_and(|c| c.is_ascii_digit())
                && is_unknown6_before_text(s)
            {
                expecting_text = true;
            } else if expecting_text && !s.is_empty() {
                if paragraph.text.is_empty() {
                    paragraph.text = s.to_string();
                } else {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(s);
                }
            }
        }
        if has_paragraph && !paragraph.text.is_empty() {
            subtitle.paragraphs.push(paragraph);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 6 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push(' ');
        output.push_str(&subtitle.paragraphs.len().to_string());
        output.push_str("           4             1234 ");
        output.push_str(NEWLINE);
        output.push_str("NORMAL\n00:00:00.00\n\nSRPSKI\n\n00:00:00.00\n26.11.2008  18:54:15");
        output.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let cue_lines = split_lines(&paragraph.text);
            let first = cue_lines.first().cloned().unwrap_or_default();
            let second = if cue_lines.len() > 2 {
                cue_lines[1..].join(" ")
            } else {
                cue_lines.get(1).cloned().unwrap_or_default()
            };
            output.push_str(&format!(
                " {}          {} \n1    0    0    0    0    0\n{}\n{}",
                unknown6_centiseconds(&paragraph.start_time),
                unknown6_centiseconds(&paragraph.end_time),
                first,
                second
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}
// ---------------------------------------------------------------------------
// Unknown 7
// ---------------------------------------------------------------------------

/// Unknown 7 (`.txt`): `hh:mm:ss:ff text` cues closed by a `hh:mm:ss:ff<TAB>`
/// line.
///
/// C# reference: `UnknownSubtitle7.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle7;

fn unknown7_time_prefix(line: &str) -> Option<&str> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 11 {
        return None;
    }
    match_hhmmss(&chars, 0)?;
    if chars.get(8) != Some(&':') || !(is_digit(chars.get(9)) && is_digit(chars.get(10))) {
        return None;
    }
    Some(&line[..11])
}

fn unknown7_start_line(line: &str) -> Option<&str> {
    let prefix = unknown7_time_prefix(line)?;
    if line.as_bytes().get(11) == Some(&b' ') {
        Some(prefix)
    } else {
        None
    }
}

fn unknown7_end_line(line: &str) -> Option<&str> {
    unknown7_time_prefix(line)?;
    if line.as_bytes().get(11) == Some(&b'\t') {
        Some(&line[..11])
    } else {
        None
    }
}

impl SubtitleFormat for UnknownSubtitle7 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 7"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| unknown7_start_line(line).is_some())
            && lines.iter().any(|line| unknown7_end_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph =
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
        let mut has_paragraph = false;
        let mut expecting_text = false;
        for (index, line) in lines.iter().enumerate() {
            if let Some(prefix) = unknown7_start_line(line) {
                let parts: Vec<&str> = prefix.split(':').collect();
                if parts.len() == 4 {
                    match decode_frames_four_parts(&parts) {
                        Some(tc) => {
                            if !expecting_text {
                                paragraph =
                                    Paragraph::new(0, String::new(), tc, TimeCode::new(0.0));
                                has_paragraph = true;
                                expecting_text = true;
                                if line.chars().count() > 12 {
                                    paragraph.text = line.chars().skip(12).collect::<String>();
                                    paragraph.text = paragraph.text.trim().to_string();
                                }
                            }
                        }
                        None => {
                            has_paragraph = false;
                            expecting_text = false;
                        }
                    }
                }
            } else if unknown7_end_line(line).is_some()
                || (index + 1 == lines.len() && unknown7_end_line(&format!("{line}\t")).is_some())
            {
                let prefix: String = line.chars().take(11).collect();
                let parts: Vec<&str> = prefix.split(':').collect();
                if parts.len() == 4
                    && let Some(tc) = decode_frames_four_parts(&parts)
                {
                    paragraph.end_time = tc;
                    if has_paragraph {
                        subtitle.paragraphs.push(paragraph.clone());
                    }
                    paragraph =
                        Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                    has_paragraph = false;
                    expecting_text = false;
                }
            } else if expecting_text && !line.is_empty() {
                let text_value = line.replace('|', "\n");
                paragraph.text.push('\n');
                paragraph.text.push_str(&text_value);
                if paragraph.text.len() > 2000 {
                    renumber(subtitle);
                    return Err(FormatError::LoadFailed(
                        "Unknown 7 cue text is too long".to_string(),
                    ));
                }
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 7 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{} {}{}{}\t{}",
                encode_hhmmssff(&paragraph.start_time),
                paragraph.text,
                NEWLINE,
                encode_hhmmssff(&paragraph.end_time),
                NEWLINE
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 8
// ---------------------------------------------------------------------------

/// Unknown 8 (`.txt`): bare `hh:mm:ss.mmm` start lines followed by text; end
/// times are derived from the next start (or start + 2.5 s for the last).
///
/// C# reference: `UnknownSubtitle8.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle8;

fn is_unknown8_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_hhmmss(&chars, 0) else {
        return false;
    };
    if index != 8 {
        return false;
    }
    let mut index = index;
    if index >= chars.len() {
        return false;
    }
    index += 1; // any separator
    let Some(end) = take_digits(&chars, index) else {
        return false;
    };
    end == chars.len() && end - index == 3
}

fn decode_unknown8_time(line: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = line.split([':', '.']).collect();
    if parts.len() < 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, milliseconds))
}

impl SubtitleFormat for UnknownSubtitle8 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 8"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut saw_time = false;
        for line in lines {
            if is_unknown8_time_line(line.trim_end()) {
                saw_time = true;
            } else if saw_time && !line.trim().is_empty() {
                return true;
            }
        }
        false
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        for raw_line in lines {
            let line = raw_line.trim_end();
            if is_unknown8_time_line(line) {
                if let Some(p) = paragraph.take()
                    && !p.text.trim().is_empty()
                {
                    subtitle.paragraphs.push(p);
                }
                paragraph = decode_unknown8_time(line)
                    .map(|start| Paragraph::new(0, String::new(), start, TimeCode::new(0.0)));
            } else if let Some(p) = paragraph.as_mut()
                && !line.trim().is_empty()
            {
                p.text = format!("{}\n{}", p.text, line).trim().to_string();
            }
        }
        if let Some(p) = paragraph.take()
            && !p.text.trim().is_empty()
        {
            subtitle.paragraphs.push(p);
        }
        for index in 0..subtitle.paragraphs.len() {
            let next_start = subtitle
                .paragraphs
                .get(index + 1)
                .map(|next| next.start_time.total_milliseconds());
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            subtitle.paragraphs[index].end_time =
                TimeCode::new(next_start.map_or(start + 2500.0, |next| next - 1.0));
            subtitle.paragraphs[index].text = subtitle.paragraphs[index].text.replace("\n\n", "\n");
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 8 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}\r\n{}\r\n",
                paragraph.start_time.to_string().replace(',', "."),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 9
// ---------------------------------------------------------------------------

/// Unknown 9 (`.html`): `<a class="caption" starttime="…" duration="…">text</a>`
/// anchors inside a transcript div.
///
/// C# reference: `UnknownSubtitle9.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle9;

fn digits_after(line: &str, marker_len: usize, start: usize) -> String {
    let bytes: Vec<char> = line.chars().collect();
    let mut value = String::from("0");
    let mut index = start + marker_len;
    while index < bytes.len() && "0123456789\"'.,".contains(bytes[index]) {
        if "0123456789,.".contains(bytes[index]) {
            value.push(bytes[index]);
        }
        index += 1;
    }
    value
}

impl SubtitleFormat for UnknownSubtitle9 {
    fn extension(&self) -> &str {
        "html"
    }

    fn name(&self) -> &str {
        "Unknown 9"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        joined(lines).contains("class=\"caption\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("class=\"caption\"") {
            return Err(FormatError::LoadFailed(
                "no Unknown 9 caption anchor found".to_string(),
            ));
        }
        for line in lines {
            let line = line.trim();
            let Some(start_index) = line.find("starttime=") else {
                continue;
            };
            let Some(duration_index) = line.find("duration=") else {
                continue;
            };
            if !line.contains("class=\"caption\"") {
                continue;
            }
            let start_time = digits_after(line, 10, start_index);
            let duration = digits_after(line, 9, duration_index);
            let mut text_value = String::new();
            if let Some(gt) = line[duration_index..].find('>') {
                let after = duration_index + gt + 1;
                if after < line.len() {
                    text_value = line[after..].trim().to_string();
                    if let Some(close) = text_value.find("</") {
                        text_value.truncate(close);
                    }
                    text_value = text_value.replace("<br />", "\n");
                }
            }
            if !text_value.is_empty()
                && let (Ok(start), Ok(duration)) =
                    (start_time.parse::<i64>(), duration.parse::<i64>())
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text_value,
                    TimeCode::new(start as f64),
                    TimeCode::new((start + duration) as f64),
                ));
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 9 caption found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("<div id=\"transcript\">\n");
        output.push_str("  <div name=\"transcriptText\" id=\"transcriptText\">\n");
        output.push_str("    <div id=\"transcriptPanel\">\n");
        for paragraph in &subtitle.paragraphs {
            let text_value =
                strip_html_tags(&crate::text::remove_ssa_tags(&paragraph.text, true, false))
                    .replace('\n', "<br />");
            output.push_str(&format!(
                "      <a class=\"caption\" starttime=\"{}\" duration=\"{}\">{}</a>\n",
                paragraph.start_time.total_milliseconds().round() as i64,
                (paragraph.end_time.total_milliseconds()
                    - paragraph.start_time.total_milliseconds())
                .round() as i64,
                text_value
            ));
        }
        output.push_str("    </div>\n  </div>\n</div>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 10
// ---------------------------------------------------------------------------

/// Unknown 10 (`.txt`): a JSON transcript
/// `{"language_code":"en","subtitles":[{"content":…,"start_time":…,"end_time":…}]}`.
///
/// C# reference: `UnknownSubtitle10.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle10;

fn encode_json_text(value: &str, new_line: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for c in value.replace("\r\n", "\n").replace('\r', "\n").chars() {
        match c {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str(new_line),
            '\t' => output.push_str("\\t"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            c if (c as u32) < 0x20 => output.push_str(&format!("\\u{:04x}", c as u32)),
            c => output.push(c),
        }
    }
    output
}

fn decode_json_text(value: &str) -> String {
    let text_value = value
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("\\r\\n", "\n")
        .replace("\\n", "\n");
    let mut output = String::new();
    let text_lines = split_lines(&text_value);
    for (index, line) in text_lines.iter().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() {
                match chars[i + 1] {
                    'n' => {
                        output.push('\n');
                        i += 2;
                    }
                    't' => {
                        output.push('\t');
                        i += 2;
                    }
                    'r' => {
                        output.push('\r');
                        i += 2;
                    }
                    '\\' => {
                        output.push('\\');
                        i += 2;
                    }
                    '"' => {
                        output.push('"');
                        i += 2;
                    }
                    _ => {
                        output.push(chars[i]);
                        i += 1;
                    }
                }
            } else {
                output.push(chars[i]);
                i += 1;
            }
        }
        if index + 1 < text_lines.len() {
            output.push('\n');
        }
    }
    output
}

fn get_milliseconds(field: &str) -> Option<i64> {
    let chars: Vec<char> = field.chars().collect();
    let mut index = 0usize;
    while chars.len() - index > 1 && chars[index] != ':' {
        index += 1;
    }
    let value: String = chars[index..].iter().collect();
    let value = value.trim().trim_matches(':').trim_matches('"').trim();
    let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

impl SubtitleFormat for UnknownSubtitle10 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 10"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("{\"content\":\"") && all.contains("\"start_time\":")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("{\"content\":\"") {
            return Err(FormatError::LoadFailed(
                "no Unknown 10 content field found".to_string(),
            ));
        }
        let normalized = all.replace('\n', "").replace("{\"content\":\"", "\n");
        let arr: Vec<&str> = normalized.split('\n').collect();
        for line in arr {
            let line = line.trim();
            let Some(start_index) = line.find("\"start_time\":") else {
                continue;
            };
            let Some(end_index) = line.find("\"end_time\":") else {
                continue;
            };
            let text_end = start_index.min(end_index);
            // C# takes the substring before the comma and `TrimEnd('"')`s it,
            // which also eats the quote of a trailing escaped quote. Strip the
            // comma and exactly one closing quote instead so that text
            // survives (documented divergence).
            let mut raw_text = line[..text_end].trim();
            if let Some(stripped) = raw_text.strip_suffix(',') {
                raw_text = stripped.trim_end();
            }
            let raw_text = raw_text.strip_suffix('"').unwrap_or(raw_text);
            let text_value = decode_json_text(raw_text);
            let text_value = text_value
                .replace("<br>", "\n")
                .replace("<BR>", "\n")
                .replace("<br/>", "\n")
                .replace("<BR/>", "\n");
            let mut text_value = text_value;
            for _ in 0..3 {
                text_value = text_value.replace("\n ", "\n");
            }
            for _ in 0..3 {
                text_value = text_value.replace(" \n", "\n");
            }
            let (Some(start), Some(end)) = (
                get_milliseconds(&line[start_index..]),
                get_milliseconds(&line[end_index..]),
            ) else {
                continue;
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text_value,
                TimeCode::new(start as f64),
                TimeCode::new(end as f64),
            ));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 10 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("{\"language_code\":\"en\",\"subtitles\":[");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            output.push('{');
            output.push_str(&format!(
                "\"content\":\"{}\",\"start_time\":{},\"end_time\":{}",
                encode_json_text(&paragraph.text, " <br> "),
                paragraph.start_time.total_milliseconds().round() as i64,
                paragraph.end_time.total_milliseconds().round() as i64
            ));
            output.push('}');
        }
        output.push_str("]}");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 11
// ---------------------------------------------------------------------------

/// Unknown 11 (`.sub`): MicroDVD-style `{h:mm:ss}{h:mm:ss}` cues with
/// `{y:i}`/`{Y:i}` style markers.
///
/// C# reference: `UnknownSubtitle11.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle11;

fn remove_illegal_spaces_and_fix_empty_codes(line: &str) -> String {
    if line.is_empty() || line.len() > 2000 {
        return line.to_string();
    }
    let mut line = line.to_string();
    if let Some(mut index) = line.find('}') {
        if let Some(second) = line[index..].get(1..).and_then(|rest| rest.find('}')) {
            index += second + 1;
        } else {
            return line;
        }
        if index + 1 < line.len() {
            if let Some(brackets) = line.find("{}")
                && brackets < index
            {
                line.insert(brackets + 1, '0');
                index += 1;
            }
            while let Some(space) = line.find(' ') {
                if space >= index {
                    break;
                }
                line.remove(space);
                index -= 1;
            }
        }
    }
    line
}

fn is_unknown11_line(line: &str) -> bool {
    // ^\{-?\d+:\d+:\d+\}\{-?\d+:\d+:\d+\}.*$
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    for _ in 0..2 {
        index = take_char(&chars, index, '{').unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        if chars.get(index) == Some(&'-') {
            index += 1;
        }
        index = take_digits(&chars, index).unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        index = take_char(&chars, index, ':').unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        index = take_digits(&chars, index).unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        index = take_char(&chars, index, ':').unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        index = take_digits(&chars, index).unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        index = take_char(&chars, index, '}').unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
    }
    true
}

fn decode_hms(time_code: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = time_code.split(':').filter(|p| !p.is_empty()).collect();
    if parts.len() != 3 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    Some(time(hours, minutes, seconds, 0))
}

fn encode_hms(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, _) = ms_parts(time_code.total_milliseconds());
    format!("{hours}:{minutes:02}:{seconds:02}")
}

impl SubtitleFormat for UnknownSubtitle11 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Unknown 11"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut valid = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if line.contains('{') {
                let fixed = remove_illegal_spaces_and_fix_empty_codes(line);
                if is_unknown11_line(&fixed) {
                    valid += 1;
                } else {
                    errors += 1;
                }
            } else {
                errors += 1;
            }
        }
        valid > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            let fixed = remove_illegal_spaces_and_fix_empty_codes(line);
            if !is_unknown11_line(&fixed) {
                errors += 1;
                continue;
            }
            let text_index = {
                let mut index = 0usize;
                let mut tag_count = 0usize;
                let chars: Vec<char> = fixed.chars().collect();
                while index < chars.len() && tag_count < 4 {
                    if chars[index] == '{' || chars[index] == '}' {
                        tag_count += 1;
                    }
                    index += 1;
                }
                index
            };
            let chars: Vec<char> = fixed.chars().collect();
            if text_index >= chars.len() {
                errors += 1;
                continue;
            }
            let text_value: String = chars[text_index..].iter().collect();
            let time_part: String = chars[..text_index - 1].iter().collect();
            let frames_text = time_part.replace("}{", ";").replace(['{', '}'], "");
            let frames: Vec<&str> = frames_text.split(';').collect();
            if frames.len() < 2 {
                errors += 1;
                continue;
            }
            let (Some(start_time), Some(end_time)) = (decode_hms(frames[0]), decode_hms(frames[1]))
            else {
                errors += 1;
                continue;
            };
            let mut post = String::new();
            let mut line_text = String::new();
            for (index, part) in text_value
                .split('|')
                .filter(|part| !part.is_empty())
                .enumerate()
            {
                if index > 0 {
                    line_text.push('\n');
                }
                let mut part = part.trim().to_string();
                if part.starts_with("{Y:i}") {
                    part = format!("<i>{}", part.replace("{Y:i}", ""));
                    post.push_str("</i>");
                } else if part.starts_with("{Y:b}") {
                    part = format!("<b>{}", part.replace("{Y:b}", ""));
                    post.push_str("</b>");
                } else if part.starts_with("{Y:u}") {
                    part = format!("<u>{}", part.replace("{Y:u}", ""));
                    post.push_str("</u>");
                } else if part.starts_with("{y:i}") {
                    part = format!("<i>{}</i>", part.replace("{y:i}", ""));
                } else if part.starts_with("{y:b}") {
                    part = format!("<b>{}</b>", part.replace("{y:b}", ""));
                } else if part.starts_with("{y:u}") {
                    part = format!("<u>{}</u>", part.replace("{y:u}", ""));
                }
                for tag in ["{Y:i}", "{y:i}", "{Y:b}", "{y:b}", "{Y:u}", "{y:u}"] {
                    part = part.replace(tag, "");
                }
                line_text.push_str(&part);
            }
            line_text.push_str(&post);
            subtitle
                .paragraphs
                .push(Paragraph::new(0, line_text, start_time, end_time));
        }
        for index in 0..subtitle.paragraphs.len() {
            if subtitle.paragraphs[index].start_time.total_milliseconds() == 0.0 && index > 0 {
                let previous_end = subtitle.paragraphs[index - 1].end_time.total_milliseconds();
                subtitle.paragraphs[index].start_time = TimeCode::new(previous_end + 1.0);
            }
            if subtitle.paragraphs[index].end_time.total_milliseconds() == 0.0 {
                subtitle.paragraphs[index].end_time = subtitle.paragraphs[index].start_time;
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Unknown 11 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push('{');
            output.push_str(&encode_hms(&paragraph.start_time));
            output.push_str("}{");
            output.push_str(&encode_hms(&paragraph.end_time));
            output.push('}');
            let parts = split_lines(&paragraph.text);
            let mut line_output = String::new();
            let mut italic_on = false;
            let mut bold_on = false;
            let mut underline_on = false;
            for (count, line) in parts.iter().enumerate() {
                if count > 0 {
                    line_output.push('|');
                }
                if line.starts_with("<i>") || italic_on {
                    italic_on = true;
                    bold_on = false;
                    underline_on = false;
                    line_output.push_str("{y:i}");
                } else if line.starts_with("<b>") || bold_on {
                    italic_on = false;
                    bold_on = true;
                    underline_on = false;
                    line_output.push_str("{y:b}");
                } else if line.starts_with("<u>") || underline_on {
                    italic_on = false;
                    bold_on = false;
                    underline_on = true;
                    line_output.push_str("{y:u}");
                }
                if line.contains("</i>") {
                    italic_on = false;
                }
                if line.contains("</b>") {
                    bold_on = false;
                }
                if line.contains("</u>") {
                    underline_on = false;
                }
                line_output.push_str(&strip_html_tags(line));
            }
            let no_of_lines = line_output.matches('|').count() + 1;
            if no_of_lines > 1 && line_output.matches("{y:i}").count() == no_of_lines {
                line_output = format!("{{Y:i}}{}", line_output.replace("{y:i}", ""));
            } else if no_of_lines > 1 && line_output.matches("{y:b}").count() == no_of_lines {
                line_output = format!("{{Y:b}}{}", line_output.replace("{y:b}", ""));
            } else if no_of_lines > 1 && line_output.matches("{y:u}").count() == no_of_lines {
                line_output = format!("{{Y:u}}{}", line_output.replace("{y:u}", ""));
            }
            output.push_str(&strip_html_tags(&line_output));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 12
// ---------------------------------------------------------------------------

/// Unknown 12 (`.txt`): `ss.cc<TAB><TAB>ss.cc` clock lines followed by text.
///
/// C# reference: `UnknownSubtitle12.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle12;

fn is_unknown12_time_line(line: &str) -> bool {
    // ^\d+\.\d\d\t\t\d+\.\d\d\t*$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, '.') else {
        return false;
    };
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    let mut index = index + 2;
    index = take_char(&chars, index, '\t').unwrap_or(usize::MAX);
    index = take_char(&chars, index, '\t').unwrap_or(usize::MAX);
    if index == usize::MAX {
        return false;
    }
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    let Some(mut index) = take_char(&chars, index, '.') else {
        return false;
    };
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    index += 2;
    while chars.get(index) == Some(&'\t') {
        index += 1;
    }
    index == chars.len()
}

fn decode_unknown12_time(code: &str) -> Option<TimeCode> {
    let seconds: f64 = code.trim().parse().ok()?;
    Some(TimeCode::new(seconds * TimeCode::BASE_UNIT))
}

impl SubtitleFormat for UnknownSubtitle12 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 12"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_unknown12_time_line(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim();
            if is_unknown12_time_line(s) {
                if let Some(mut p) = paragraph.take() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let parts: Vec<&str> = s.split('\t').filter(|p| !p.is_empty()).collect();
                if parts.len() >= 2
                    && let (Some(start), Some(end)) = (
                        decode_unknown12_time(parts[0]),
                        decode_unknown12_time(parts[1]),
                    )
                {
                    paragraph = Some(Paragraph::new(0, String::new(), start, end));
                }
            } else if paragraph.is_some() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }
        if let Some(mut p) = paragraph.take()
            && !buffer.is_empty()
        {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 12 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{:.2}\t\t{:.2}\t\t\n{}\n\n",
                paragraph.start_time.total_seconds(),
                paragraph.end_time.total_seconds(),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}
// ---------------------------------------------------------------------------
// Unknown 13
// ---------------------------------------------------------------------------

/// Unknown 13 (`.xml`): `<subtitle><config …/><entry timeOut timeIn id>text</entry></subtitle>`.
///
/// C# reference: `UnknownSubtitle13.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle13;

fn decode_hmsms(time_code: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = time_code
        .split([':', ',', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, milliseconds))
}

impl SubtitleFormat for UnknownSubtitle13 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 13"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<subtitle>") && all.contains("timeIn=") && all.contains("<entry")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("<subtitle>") || !all.contains("timeIn=") {
            return Err(FormatError::LoadFailed(
                "no Unknown 13 subtitle document found".to_string(),
            ));
        }
        for element in xml_elements(&all, "entry") {
            let (Some(start), Some(end)) = (
                xml_attr(element.attrs, "timeIn"),
                xml_attr(element.attrs, "timeOut"),
            ) else {
                continue;
            };
            let (Some(start), Some(end)) = (decode_hmsms(&start), decode_hmsms(&end)) else {
                continue;
            };
            let mut text_value = xml_unescape(element.inner);
            if text_value.starts_with("![CDATA[") {
                text_value.drain(..8);
            }
            if text_value.starts_with("<![CDATA[") {
                text_value.drain(..9);
            }
            if text_value.ends_with("]]") {
                text_value.truncate(text_value.len() - 2);
            }
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text_value, start, end));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 13 entry found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<subtitle>\n  <config bgAlpha=\"0.5\" bgColor=\"0x000000\" defaultColor=\"0xCCffff\" fontSize=\"16\" />\n",
        );
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "  <entry timeOut=\"{}\" timeIn=\"{}\" id=\"{}\">&lt;![CDATA[{}]]</entry>\n",
                paragraph.end_time,
                paragraph.start_time,
                index + 1,
                xml_escape_text(&paragraph.text)
            ));
        }
        output.push_str("</subtitle>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 14
// ---------------------------------------------------------------------------

/// Unknown 14 (`.xml`): `<Subtitle><Phrase TimeStart TimeEnd><Text>…</Text></Phrase></Subtitle>`.
///
/// C# reference: `UnknownSubtitle14.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle14;

impl SubtitleFormat for UnknownSubtitle14 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 14"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<Subtitle") && all.contains("TimeStart=")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("<Subtitle") || !all.contains("TimeStart=") {
            return Err(FormatError::LoadFailed(
                "no Unknown 14 Subtitle document found".to_string(),
            ));
        }
        for element in xml_elements(&all, "Phrase") {
            let (Some(start), Some(end)) = (
                xml_attr(element.attrs, "TimeStart"),
                xml_attr(element.attrs, "TimeEnd"),
            ) else {
                continue;
            };
            let (Ok(start), Ok(end)) = (start.parse::<f64>(), end.parse::<f64>()) else {
                continue;
            };
            let text_value = xml_elements(element.inner, "Text")
                .first()
                .map(|text_element| xml_unescape(text_element.inner))
                .unwrap_or_default()
                .replace("\\n", "\n");
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text_value,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 14 Phrase found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Subtitle xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\n",
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "  <Phrase TimeStart=\"{}\" TimeEnd=\"{}\">\n    <Text>{}</Text>\n  </Phrase>\n",
                paragraph.start_time.total_milliseconds().round() as i64,
                paragraph.end_time.total_milliseconds().round() as i64,
                xml_escape_text(&strip_html_tags(&paragraph.text).replace('\n', "\\n"))
            ));
        }
        output.push_str("</Subtitle>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 15
// ---------------------------------------------------------------------------

/// Unknown 15 (`.xml`): `<page><video><cuepoint><name/><startTime/><endTime/></cuepoint>…`.
///
/// C# reference: `UnknownSubtitle15.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle15;

fn encode_unknown15_time(time_code: &TimeCode) -> String {
    let rounded = (time_code.total_milliseconds() / 10.0).round() * 10.0;
    let (hours, minutes, seconds, milliseconds) = ms_parts(rounded);
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
        milliseconds / 10
    )
}

fn decode_unknown15_time(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value
        .split([';', ':'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let hundredths: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, hundredths * 10))
}

impl SubtitleFormat for UnknownSubtitle15 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 15"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<page") && all.contains("<cuepoint") && all.contains("<startTime>")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("<page") || !all.contains("<cuepoint") {
            return Err(FormatError::LoadFailed(
                "no Unknown 15 page found".to_string(),
            ));
        }
        for element in xml_elements(&all, "cuepoint") {
            let text_value = xml_elements(element.inner, "name")
                .first()
                .map(|e| xml_unescape(e.inner))
                .unwrap_or_default();
            let start = xml_elements(element.inner, "startTime")
                .first()
                .and_then(|e| decode_unknown15_time(e.inner.trim()));
            let end = xml_elements(element.inner, "endTime")
                .first()
                .and_then(|e| decode_unknown15_time(e.inner.trim()));
            let (Some(start), Some(end)) = (start, end) else {
                continue;
            };
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text_value, start, end));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 15 cuepoint found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output =
            String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<page>\n  <video>\n");
        for paragraph in &subtitle.paragraphs {
            let text_value = strip_html_tags(&paragraph.text)
                .replace('\n', " ")
                .replace("  ", " ");
            output.push_str(&format!(
                "    <cuepoint>\n      <name>{}</name>\n      <startTime>{}</startTime>\n      <endTime>{}</endTime>\n    </cuepoint>\n",
                xml_escape_text(&text_value),
                encode_unknown15_time(&paragraph.start_time),
                encode_unknown15_time(&paragraph.end_time)
            ));
        }
        output.push_str("  </video>\n</page>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 16 (RTF wrapper around Unknown 52)
// ---------------------------------------------------------------------------

/// Unknown 16 (`.cip`): the RTF-encoded form of the Unknown 52 cue list.
///
/// C# reference: `UnknownSubtitle16.cs` (which delegates to
/// `UnknownSubtitle52.cs`). Unknown 52 is not registered here; its line shape
/// is implemented privately so this class keeps its C# behaviour.
#[derive(Debug)]
pub struct UnknownSubtitle16;

const UNKNOWN52_HEADER: &str = "FILE_INFO_BEGIN
VIDEOFILE:
ORIG_TITLE: [TITLE]
PGM_TITLE:
EP_TITLE: 03
PROD:
TRANSL: SDI Media
CLIENT: FIC-HD
COMMENT:
TAPE#: TN10179565
CRE_DATE:
REP_DATE:
TR_DATE:
PROG_LEN:
SOM: 09:59:35:00
TRA_FONT:
LANG_CO: English
LIST_FONT: Arial Unicode MS 450
TV_SYS: 625/50
TV_FPS: EBU 625/50
LINE_LEN: 43.2
SW_VER: 2.25
FILE_INFO_END";

fn match_clock_dot_cc(chars: &[char], mut index: usize) -> Option<usize> {
    for part in 0..3 {
        if part > 0 {
            index = take_char(chars, index, ':')?;
        }
        if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
            return None;
        }
        index += 2;
    }
    index = take_char(chars, index, '.')?;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return None;
    }
    Some(index + 2)
}

fn is_unknown52_time_line(line: &str) -> bool {
    // ^#\d{5}\t hh:mm:ss.cc \t hh:mm:ss.cc \t hh:mm:ss.cc \t .*$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_char(&chars, 0, '#') else {
        return false;
    };
    let mut digits = 0usize;
    let mut index = index;
    while digits < 5 && is_digit(chars.get(index)) {
        digits += 1;
        index += 1;
    }
    if digits != 5 {
        return false;
    }
    for _ in 0..3 {
        let Some(next) = take_char(&chars, index, '\t') else {
            return false;
        };
        index = next;
        let Some(next) = match_clock_dot_cc(&chars, index) else {
            return false;
        };
        index = next;
    }
    take_char(&chars, index, '\t').is_some()
}

fn encode_unknown52_time(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(time_code.total_milliseconds());
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}.{:02}",
        ms_to_frames_max_frame_rate(milliseconds as f64)
    )
}

fn unknown52_load(subtitle: &mut Subtitle, lines: &[String]) {
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    let mut text_buffer = String::new();
    let mut header = String::new();
    let mut started = false;
    for line in lines {
        if is_unknown52_time_line(line) {
            started = true;
            if let Some(previous) = subtitle.paragraphs.last_mut() {
                previous.text = text_buffer.trim().to_string();
            }
            text_buffer.clear();
            let start: String = line.chars().skip(7).take(11).collect();
            let end: String = line.chars().skip(19).take(11).collect();
            let (Some(start), Some(end)) = (
                decode_frames(&start, &[':', ',', '.']),
                decode_frames(&end, &[':', ',', '.']),
            ) else {
                continue;
            };
            subtitle
                .paragraphs
                .push(Paragraph::new(0, String::new(), start, end));
        } else if !started {
            header.push_str(line);
            header.push('\n');
        } else if subtitle
            .paragraphs
            .last()
            .is_some_and(|p| p.text.len() < 200)
        {
            text_buffer.push_str(line);
            text_buffer.push('\n');
        }
    }
    if let Some(last) = subtitle.paragraphs.last_mut() {
        last.text = text_buffer.trim().to_string();
    }
    subtitle.header = header;
    subtitle.remove_empty_lines();
    renumber(subtitle);
}

fn unknown52_to_text(subtitle: &Subtitle) -> String {
    let header = if subtitle.header.contains("FILE_INFO_BEGIN") {
        subtitle.header.trim_end().to_string()
    } else {
        UNKNOWN52_HEADER.to_string()
    };
    let mut output = String::new();
    output.push_str(&header);
    output.push_str(NEWLINE);
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let start = encode_unknown52_time(&paragraph.start_time);
        let end = encode_unknown52_time(&paragraph.end_time);
        let duration_ms = (paragraph.end_time.total_milliseconds()
            - paragraph.start_time.total_milliseconds())
        .max(0.0);
        let duration = encode_unknown52_time(&TimeCode::new(duration_ms));
        output.push_str(&format!(
            "#{:05}\t{}\t{}\t{}\t#F\tCC00000D0\t#C \n{}",
            index + 1,
            start,
            end,
            duration,
            strip_html_tags(&paragraph.text)
        ));
        output.push_str(NEWLINE);
    }
    output.trim().to_string()
}

impl SubtitleFormat for UnknownSubtitle16 {
    fn extension(&self) -> &str {
        "cip"
    }

    fn name(&self) -> &str {
        "Unknown 16"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .first()
            .is_some_and(|line| line.trim_start().starts_with("{\\rtf1"))
            && lines.iter().any(|line| {
                let joined_line = line.replace("\\'23", "#");
                is_unknown52_time_line(&joined_line)
            })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if lines.is_empty() || !lines[0].trim_start().starts_with("{\\rtf1") {
            return Err(FormatError::LoadFailed(
                "no Unknown 16 RTF header found".to_string(),
            ));
        }
        let rtf = joined(lines);
        let plain = from_rtf(&rtf);
        let plain_lines = split_lines(plain.trim());
        unknown52_load(subtitle, &plain_lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 16 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(to_rtf(&unknown52_to_text(subtitle)))
    }
}

// ---------------------------------------------------------------------------
// Unknown 17
// ---------------------------------------------------------------------------

/// Unknown 17 (`.txt`): a `[HEADER]…[/HEADER][BODY]` block followed by
/// numbered `[n]` / start / end / text cues.
///
/// C# reference: `UnknownSubtitle17.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle17;

const UNKNOWN17_HEADER: &str = "[HEADER]
SUBTITLING_COMPANY=Softitler Net, Inc.
TIME_FORMAT=NTSC
CLIENT=UNIVERSAL
LANGUAGE=Finnish
DATE=5/28/2007
JOB_ID=89972
JOB_TYPE=Feature
TITLE=Notting Hill
SUBNAME=BD TRTL
YEAR=1999
DIGITAL_CINEMA=YES
[/HEADER]
[BODY]";

fn is_unknown17_number(line: &str) -> bool {
    // ^\[\d+\]$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_char(&chars, 0, '[') else {
        return false;
    };
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    take_char(&chars, index, ']') == Some(chars.len())
}

fn is_hhmmssff(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    match match_hhmmss(&chars, 0) {
        Some(index) => {
            chars.get(index) == Some(&':')
                && is_digit(chars.get(index + 1))
                && is_digit(chars.get(index + 2))
        }
        None => false,
    }
}

fn is_hhmmss_colon_colon(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d:  (the prefix used by Unknown 27)
    let chars: Vec<char> = line.chars().collect();
    match match_hhmmss(&chars, 0) {
        Some(index) => {
            chars.get(index) == Some(&':')
                && chars.get(index + 1) == Some(&' ')
                && chars.get(index + 2) == Some(&' ')
        }
        None => false,
    }
}

impl SubtitleFormat for UnknownSubtitle17 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 17"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("[HEADER]") && all.contains("[BODY]") && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut expecting_start = false;
        let mut expecting_end = false;
        let mut expecting_text = false;
        for raw_line in lines {
            let line = raw_line.replace("[L]", "").replace("[N]", "");
            let line = line.trim_end();
            if is_unknown17_number(line) {
                if let Some(p) = paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                expecting_start = true;
                expecting_end = false;
                expecting_text = false;
            } else if let Some(p) = paragraph.as_mut() {
                if expecting_start && is_hhmmssff(line) {
                    let parts: Vec<&str> = line.split(':').collect();
                    match decode_frames_four_parts(&parts) {
                        Some(tc) => {
                            p.start_time = tc;
                            expecting_start = false;
                            expecting_end = true;
                        }
                        None => {
                            expecting_start = false;
                        }
                    }
                } else if expecting_end && is_hhmmssff(line) {
                    let parts: Vec<&str> = line.split(':').collect();
                    match decode_frames_four_parts(&parts) {
                        Some(tc) => {
                            p.end_time = tc;
                            expecting_end = false;
                            expecting_text = true;
                        }
                        None => {
                            expecting_end = false;
                        }
                    }
                } else if expecting_text && !line.is_empty() {
                    let mut s = line.to_string();
                    if s.to_lowercase().starts_with("[i]") {
                        s = format!("<i>{}", &s[3..]);
                        if s.to_lowercase().ends_with("[/i]") {
                            s.truncate(s.len() - 4);
                        }
                        s.push_str("</i>");
                    }
                    s = s.replace("[I]", "<i>");
                    s = s.replace("[/I]", "</i>");
                    s = s.replace("[P]", "");
                    s = s.replace("[/P]", "");
                    s = s.replace('\0', "");
                    p.text = format!("{}\n{}", p.text, s).trim().to_string();
                    if p.text.len() > 2000 {
                        renumber(subtitle);
                        return Err(FormatError::LoadFailed(
                            "Unknown 17 cue text is too long".to_string(),
                        ));
                    }
                }
            }
        }
        if let Some(mut p) = paragraph.take()
            && !p.text.is_empty()
        {
            p.text = p.text.replace("[/BODY]", "").trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 17 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(UNKNOWN17_HEADER);
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text_value = paragraph.text.replace("<i>", "[I]").replace("</i>", "[/I]");
            output.push_str(&format!(
                "[{}]{}{}{}{}{}{}",
                index + 1,
                NEWLINE,
                encode_hhmmssff(&paragraph.start_time),
                NEWLINE,
                encode_hhmmssff(&paragraph.end_time),
                NEWLINE,
                text_value
            ));
            output.push_str(NEWLINE);
        }
        output.push_str("[/BODY]");
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 18
// ---------------------------------------------------------------------------

/// Unknown 18 (`.txt`): `NNNN hh:mm:ss:ff hh:mm:ss:ff`, a blank line, then text.
///
/// C# reference: `UnknownSubtitle18.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle18;

fn is_unknown18_time_line(line: &str) -> bool {
    // ^\d\d\d\d \d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d$
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    for _ in 0..4 {
        if !is_digit(chars.get(index)) {
            return false;
        }
        index += 1;
    }
    if chars.get(index) != Some(&' ') {
        return false;
    }
    index += 1;
    for _ in 0..2 {
        let Some(next) = match_hhmmss(&chars, index) else {
            return false;
        };
        index = take_char(&chars, next, ':').unwrap_or(usize::MAX);
        if index == usize::MAX || !is_digit(chars.get(index)) || !is_digit(chars.get(index + 1)) {
            return false;
        }
        index += 2;
        if index < chars.len() && chars[index] == ' ' {
            index += 1;
        }
    }
    index == chars.len()
}

fn decode_unknown18_time_line(line: &str) -> Option<(TimeCode, TimeCode)> {
    let start: String = line.chars().skip(5).take(11).collect();
    let end: String = line.chars().skip(17).take(11).collect();
    let start_parts: Vec<&str> = start.split(':').filter(|p| !p.is_empty()).collect();
    let end_parts: Vec<&str> = end.split(':').filter(|p| !p.is_empty()).collect();
    if start_parts.len() != 4 || end_parts.len() != 4 {
        return None;
    }
    let start_hours: i64 = start_parts[0].parse().ok()?;
    let start_minutes: i64 = start_parts[1].parse().ok()?;
    let start_seconds: i64 = start_parts[2].parse().ok()?;
    let start_ms = frames_to_ms(start_parts[3].parse().ok()?);
    let end_hours: i64 = end_parts[0].parse().ok()?;
    let end_minutes: i64 = end_parts[1].parse().ok()?;
    let end_seconds: i64 = end_parts[2].parse().ok()?;
    let end_ms = frames_to_ms(end_parts[3].parse().ok()?);
    Some((
        time(start_hours, start_minutes, start_seconds, start_ms as i64),
        time(end_hours, end_minutes, end_seconds, end_ms as i64),
    ))
}

fn unknown18_load(subtitle: &mut Subtitle, lines: &[String]) {
    subtitle.paragraphs.clear();
    let mut paragraph = Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
    let mut text_buffer = String::new();
    let mut expecting_blank = false;
    let mut expecting_text = false;
    for line in lines {
        if expecting_text {
            if !line.trim().is_empty() {
                text_buffer.push_str(line.trim_end());
                text_buffer.push('\n');
            } else {
                paragraph.text = text_buffer.trim().to_string();
                subtitle.paragraphs.push(paragraph.clone());
                paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                text_buffer.clear();
                expecting_text = false;
            }
        } else if expecting_blank {
            if line.trim().is_empty() {
                text_buffer.clear();
                expecting_text = true;
                expecting_blank = false;
            } else {
                expecting_text = true;
                expecting_blank = false;
            }
        } else if let Some((start, end)) = decode_unknown18_time_line(line.trim()) {
            paragraph.start_time = start;
            paragraph.end_time = end;
            expecting_blank = true;
        }
    }
    if !text_buffer.trim().is_empty() {
        paragraph.text = text_buffer.trim().to_string();
        subtitle.paragraphs.push(paragraph);
    }
    renumber(subtitle);
}

impl SubtitleFormat for UnknownSubtitle18 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 18"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        lines.iter().any(|line| is_unknown18_time_line(line.trim()))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        unknown18_load(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 18 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{:04} {} {} \r\n\r\n{}\r\n{}",
                index + 1,
                encode_hhmmssff(&paragraph.start_time),
                encode_hhmmssff(&paragraph.end_time),
                paragraph.text,
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}
// ---------------------------------------------------------------------------
// Unknown 19
// ---------------------------------------------------------------------------

/// Unknown 19 (`.xml`): `<Subtitle …><Clip start="s.s" end="s.s" text="…"/></Subtitle>`.
///
/// C# reference: `UnknownSubtitle19.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle19;

impl SubtitleFormat for UnknownSubtitle19 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 19"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<Subtitle") && all.contains("<Clip ")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("</Subtitle>") || !all.contains("<Clip ") {
            return Err(FormatError::LoadFailed(
                "no Unknown 19 Subtitle document found".to_string(),
            ));
        }
        for attrs in xml_self_closing(&all, "Clip") {
            let (Some(text_value), Some(start), Some(end)) = (
                xml_attr(attrs, "text"),
                xml_attr(attrs, "start"),
                xml_attr(attrs, "end"),
            ) else {
                continue;
            };
            let (Ok(start), Ok(end)) = (start.parse::<f64>(), end.parse::<f64>()) else {
                continue;
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text_value.trim(),
                TimeCode::new(start * TimeCode::BASE_UNIT),
                TimeCode::new(end * TimeCode::BASE_UNIT),
            ));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 19 Clip found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Subtitle version=\"1.0\" timeline=\"ee_disc1\" name=\"Subtitle 1:\" language=\"English\" type=\"text\">\n",
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "  <Clip start=\"{:.1}\" end=\"{:.1}\" text=\"{}\" />\n",
                paragraph.start_time.total_seconds(),
                paragraph.end_time.total_seconds(),
                xml_escape_attr(&strip_html_tags(&paragraph.text))
            ));
        }
        output.push_str("</Subtitle>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 20
// ---------------------------------------------------------------------------

/// Unknown 20 (`.C`): Colori cue lists with page/frame counters:
/// `     hh:mm:ss:ff     NNNN            text`.
///
/// C# reference: `UnknownSubtitle20.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle20;

fn unknown20_line_prefix(line: &str) -> Option<&str> {
    // ^     \d\d:\d\d:\d\d:\d\d     (5 spaces then 11 chars)
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 16 {
        return None;
    }
    for _ in 0..5 {
        if chars.first() != Some(&' ') {
            return None;
        }
    }
    if !(0..5).all(|i| chars[i] == ' ') {
        return None;
    }
    match_hhmmss(&chars, 5)?;
    if chars.get(13) != Some(&':') || !(is_digit(chars.get(14)) && is_digit(chars.get(15))) {
        return None;
    }
    Some(&line[..16])
}

fn is_unknown20_time1(line: &str) -> bool {
    // ^     hh:mm:ss:ff     \d\d\d\d            $
    let Some(rest) = unknown20_line_prefix(line).and_then(|prefix| line.get(prefix.len()..)) else {
        return false;
    };
    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0usize;
    for _ in 0..5 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    let Some(mut index) = take_digits(&chars, index) else {
        return false;
    };
    if index - 5 != 4 {
        // four digits after the five spaces
        return false;
    }
    for _ in 0..12 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    index <= chars.len()
}

fn is_unknown20_time1_empty(line: &str) -> bool {
    // ^     hh:mm:ss:ff     \d\d\d\d$
    let Some(rest) = unknown20_line_prefix(line).and_then(|prefix| line.get(prefix.len()..)) else {
        return false;
    };
    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0usize;
    for _ in 0..5 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    index - 5 == 4 && index == chars.len()
}

fn is_unknown20_time2(line: &str) -> bool {
    // ^     hh:mm:ss:ff     \d\d\d\-\d\d          $
    let Some(rest) = unknown20_line_prefix(line).and_then(|prefix| line.get(prefix.len()..)) else {
        return false;
    };
    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0usize;
    for _ in 0..5 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    for _ in 0..3 {
        if !is_digit(chars.get(index)) {
            return false;
        }
        index += 1;
    }
    if chars.get(index) != Some(&'-') {
        return false;
    }
    index += 1;
    for _ in 0..2 {
        if !is_digit(chars.get(index)) {
            return false;
        }
        index += 1;
    }
    for _ in 0..10 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    index <= chars.len()
}

impl SubtitleFormat for UnknownSubtitle20 {
    fn extension(&self) -> &str {
        "C"
    }

    fn name(&self) -> &str {
        "Unknown 20"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| {
            is_unknown20_time1(line.trim_end()) || is_unknown20_time1_empty(line.trim_end())
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.trim_end();
            if s.contains(':') {
                if is_unknown20_time1(s) {
                    let time_part: String = s.chars().skip(5).take(11).collect();
                    let text_part: String = s.chars().skip(37).collect();
                    if let Some(start) = decode_frames(&time_part, &[':']) {
                        subtitle.paragraphs.push(Paragraph::new(
                            0,
                            text_part.trim(),
                            start,
                            TimeCode::new(0.0),
                        ))
                    }
                } else if is_unknown20_time1_empty(s) {
                    let time_part: String = s.chars().skip(5).take(11).collect();
                    if let Some(start) = decode_frames(&time_part, &[':']) {
                        subtitle.paragraphs.push(Paragraph::new(
                            0,
                            String::new(),
                            start,
                            TimeCode::new(0.0),
                        ));
                    }
                } else if is_unknown20_time2(s) {
                    let time_part: String = s.chars().skip(5).take(11).collect();
                    let text_part: String = s.chars().skip(37).collect();
                    if let (Some(last), Some(end)) = (
                        subtitle.paragraphs.last_mut(),
                        decode_frames(&time_part, &[':']),
                    ) {
                        last.end_time = end;
                        if last.text.trim().is_empty() {
                            last.text = text_part.trim().to_string();
                        } else {
                            last.text = format!("{}\n{}", last.text, text_part.trim());
                        }
                    }
                }
            }
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 20 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let cue_lines = split_lines(&paragraph.text);
            let (first, second) = if cue_lines.len() <= 1 {
                (
                    String::new(),
                    cue_lines.first().cloned().unwrap_or_default(),
                )
            } else {
                (cue_lines[0].clone(), cue_lines[1..].join(" "))
            };
            output.push_str(&format!(
                "     {}     {:04}            {}\n",
                encode_hhmmssff(&paragraph.start_time),
                index + 1,
                first
            ));
            output.push_str(&format!(
                "     {}     {:03}-{:02}          {}\n\n",
                encode_hhmmssff(&paragraph.end_time),
                index / 7 + 1,
                index % 7 + 1,
                second
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 21
// ---------------------------------------------------------------------------

/// Unknown 21 (`.rtf`): an RTF cue list with
/// `NNNNN<TAB>hh:mm:ss;ff<TAB>text<TAB>` lines.
///
/// C# reference: `UnknownSubtitle21.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle21;

fn encode_unknown21_time(time_code: &TimeCode) -> String {
    encode_time_code_with_separator(time_code, ';')
}

fn is_unknown21_time_line(line: &str) -> bool {
    // ^\s*\d+\t\d\d:\d\d:\d\d;\d\d
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, '\t') else {
        return false;
    };
    let Some(index) = match_hhmmss(&chars, index) else {
        return false;
    };
    take_char(&chars, index, ';')
        .is_some_and(|index| is_digit(chars.get(index)) && is_digit(chars.get(index + 1)))
}

impl SubtitleFormat for UnknownSubtitle21 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 21"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if !starts_with_rtf_header(lines) {
            return Err(FormatError::LoadFailed(
                "no Unknown 21 RTF header found".to_string(),
            ));
        }
        let rtf = join_lines_trimmed(lines);
        if !rtf.starts_with("{\\rtf") {
            return Err(FormatError::LoadFailed(
                "no Unknown 21 RTF document found".to_string(),
            ));
        }
        let plain = from_rtf(&rtf);
        let rtf_lines = split_lines(&plain);
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        for line in &rtf_lines {
            let s = line.trim_end();
            if is_unknown21_time_line(s) {
                if let Some(p) = paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                let parts: Vec<&str> = s.split('\t').collect();
                if parts.len() > 1
                    && let Some(start) = decode_frames(parts[1], &[':', ';', ','])
                {
                    let text_value = parts
                        .get(2)
                        .map(|text| text.trim().to_string())
                        .unwrap_or_default();
                    paragraph = Some(Paragraph::new(0, text_value, start, TimeCode::new(0.0)));
                }
            } else if s.starts_with("\t\t")
                && let Some(p) = paragraph.as_mut()
            {
                p.text = format!("{}\n{}", p.text, s.trim());
            }
        }
        if let Some(p) = paragraph.take() {
            subtitle.paragraphs.push(p);
        }
        for index in 0..subtitle.paragraphs.len().saturating_sub(1) {
            let next_start = subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds();
            subtitle.paragraphs[index].end_time = TimeCode::new(next_start - MIN_MS_BETWEEN_LINES);
        }
        if let Some(last) = subtitle.paragraphs.last_mut() {
            last.end_time = TimeCode::new(
                last.start_time.total_milliseconds()
                    + optimal_display_milliseconds(&last.text, OPTIMAL_CPS),
            );
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 21 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("#\tAppearance\tCaption\t");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        let mut count = 1i64;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text_value = strip_html_tags(&paragraph.text).replace('\n', "\n\t\t");
            output.push_str(&format!(
                "{count:>5}\t{}\t{}\t\n\t\t\t\t\n",
                encode_unknown21_time(&paragraph.start_time),
                text_value
            ));
            let next_start = subtitle
                .paragraphs
                .get(index + 1)
                .map(|next| next.start_time.total_milliseconds());
            if next_start
                .is_none_or(|next| (paragraph.end_time.total_milliseconds() - next).abs() > 50.0)
            {
                count += 1;
                output.push_str(&format!(
                    "{count:>5}\t{}\n",
                    encode_unknown21_time(&paragraph.end_time)
                ));
            }
            count += 1;
        }
        Ok(to_rtf(&output))
    }
}

// ---------------------------------------------------------------------------
// Unknown 22
// ---------------------------------------------------------------------------

/// Unknown 22 (`.txt`): `N<TAB>hh:mm:ss:ff<TAB>ss:ff<TAB>hh:mm:ss:ff` cues
/// followed by text lines.
///
/// C# reference: `UnknownSubtitle22.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle22;

fn is_unknown22_time_line(line: &str) -> bool {
    // ^\d+\t hh:mm:ss:ff \t dd:dd \t hh:mm:ss:ff$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, '\t') else {
        return false;
    };
    let Some(index) = match_hhmmss(&chars, index) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ':') else {
        return false;
    };
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    let mut index = index + 2;
    let Some(next) = take_char(&chars, index, '\t') else {
        return false;
    };
    index = next;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    index += 2;
    let Some(next) = take_char(&chars, index, ':') else {
        return false;
    };
    index = next;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    index += 2;
    let Some(next) = take_char(&chars, index, '\t') else {
        return false;
    };
    index = next;
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    let Some(next) = take_char(&chars, index, ':') else {
        return false;
    };
    index = next;
    is_digit(chars.get(index)) && is_digit(chars.get(index + 1)) && index + 2 == chars.len()
}

impl SubtitleFormat for UnknownSubtitle22 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 22"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_unknown22_time_line(line.trim_end()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim_end();
            if is_unknown22_time_line(s) {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split('\t').collect();
                if arr.len() == 4 {
                    let (Some(start), Some(end)) = (
                        decode_frames(arr[1], &[':', ';', ',']),
                        decode_frames(arr[3], &[':', ';', ',']),
                    ) else {
                        continue;
                    };
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, String::new(), start, end));
                }
            } else if !s.trim().is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 22 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("#\tAppearance\tCaption\t");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text_value = strip_html_tags(&paragraph.text);
            let start_frame =
                ms_to_frames_max_frame_rate(paragraph.start_time.total_milliseconds() % 1000.0);
            let end_frame =
                ms_to_frames_max_frame_rate(paragraph.end_time.total_milliseconds() % 1000.0);
            let start = time(
                ms_parts(paragraph.start_time.total_milliseconds()).0,
                ms_parts(paragraph.start_time.total_milliseconds()).1,
                ms_parts(paragraph.start_time.total_milliseconds()).2,
                frames_to_ms(start_frame as f64) as i64,
            );
            let end = time(
                ms_parts(paragraph.end_time.total_milliseconds()).0,
                ms_parts(paragraph.end_time.total_milliseconds()).1,
                ms_parts(paragraph.end_time.total_milliseconds()).2,
                frames_to_ms(end_frame as f64) as i64,
            );
            let duration = (end.total_milliseconds() - start.total_milliseconds()).max(0.0);
            output.push_str(&format!(
                "{}\t{}\t{:02}:{:02}\t{}\r\n{}\r\n{}\n",
                index + 1,
                encode_hhmmssff(&paragraph.start_time),
                ms_parts(duration).2,
                ms_to_frames_max_frame_rate(duration % 1000.0),
                encode_hhmmssff(&paragraph.end_time),
                text_value,
                NEWLINE
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 23
// ---------------------------------------------------------------------------

/// Unknown 23 (`.rtf`): an RTF cue list with a fixed header and
/// `N:  hh:mm:ss.ff  hh:mm:ss.ff` lines.
///
/// C# reference: `UnknownSubtitle23.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle23;

fn is_unknown23_time_line(line: &str) -> bool {
    // ^\s*\d+:\s+ hh:mm:ss.ff \s+ hh:mm:ss.ff \s*$
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ':') else {
        return false;
    };
    let Some(mut index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    let Some(next) = take_char(&chars, index, '.') else {
        return false;
    };
    index = next;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    index += 2;
    let Some(next) = take_whitespace(&chars, index) else {
        return false;
    };
    index = next;
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    let Some(next) = take_char(&chars, index, '.') else {
        return false;
    };
    index = next;
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    index += 2;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    index == chars.len()
}

impl SubtitleFormat for UnknownSubtitle23 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 23"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if !starts_with_rtf_header(lines) {
            return Err(FormatError::LoadFailed(
                "no Unknown 23 RTF header found".to_string(),
            ));
        }
        let rtf = join_lines_trimmed(lines);
        if !rtf.starts_with("{\\rtf") {
            return Err(FormatError::LoadFailed(
                "no Unknown 23 RTF document found".to_string(),
            ));
        }
        let plain = from_rtf(&rtf);
        let rtf_lines = split_lines(&plain);
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in &rtf_lines {
            let s = line.trim_end();
            if is_unknown23_time_line(s) {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split_whitespace().collect();
                if arr.len() == 3 {
                    let (Some(start), Some(end)) = (
                        decode_frames(arr[1], &[':', ';', ',', '.']),
                        decode_frames(arr[2], &[':', ';', ',', '.']),
                    ) else {
                        continue;
                    };
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, String::new(), start, end));
                }
            } else if !s.is_empty() && !subtitle.paragraphs.is_empty() {
                buffer.push_str(s.trim());
                buffer.push('\n');
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 23 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(&title);
        output.push_str(NEWLINE);
        output.push_str("1ab\n\n23/03/2012\n03/05/2012\n**:**:**.**\n01:00:00.00\n**:**:**.**\n**:**:**.**\n01:01:01.12\n01:02:30.00\n01:02:54.01\n**:**:**.**\n**:**:**.**\n01:19:33.08\n");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{:>9}:  {}  {}\r\n{}",
                index + 1,
                encode_hhmmss_period_ff(&paragraph.start_time),
                encode_hhmmss_period_ff(&paragraph.end_time),
                paragraph.text
            ));
            output.push_str(NEWLINE);
        }
        Ok(to_rtf(output.trim()))
    }
}

// ---------------------------------------------------------------------------
// Unknown 24
// ---------------------------------------------------------------------------

/// Unknown 24 (`.rtf`): the RTF form of Unknown 18.
///
/// C# reference: `UnknownSubtitle24.cs` (extends `UnknownSubtitle18`).
#[derive(Debug)]
pub struct UnknownSubtitle24;

impl SubtitleFormat for UnknownSubtitle24 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 24"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_lowercase().ends_with(".rtf") {
            return false;
        }
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if !starts_with_rtf_header(lines) {
            return Err(FormatError::LoadFailed(
                "no Unknown 24 RTF header found".to_string(),
            ));
        }
        let rtf = join_lines_trimmed(lines);
        if !rtf.starts_with("{\\rtf") {
            return Err(FormatError::LoadFailed(
                "no Unknown 24 RTF document found".to_string(),
            ));
        }
        let plain = from_rtf(&rtf);
        let rtf_lines = split_lines(&plain);
        unknown18_load(subtitle, &rtf_lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 24 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(to_rtf(&UnknownSubtitle18.to_text(subtitle, String::new())?))
    }
}
// ---------------------------------------------------------------------------
// Unknown 25
// ---------------------------------------------------------------------------

/// Unknown 25 (`.sub`): a `TITLE=`-style header and delta/duration second
/// pairs followed by text.
///
/// C# reference: `UnknownSubtitle25.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle25;

fn format_seconds_short(value: f64) -> String {
    // C# "{0:0.0#}": one or two decimals.
    let rounded = (value * 100.0).round() / 100.0;
    let mut text = format!("{rounded:.2}");
    if text.ends_with('0') {
        text.truncate(text.len() - 1);
    }
    text
}

fn match_seconds_field(chars: &[char], index: usize, require_decimal: bool) -> Option<usize> {
    let index = take_digits(chars, index)?;
    if require_decimal || chars.get(index) == Some(&'.') {
        let index = take_char(chars, index, '.')?;
        let index = take_digits(chars, index)?;
        Some(index)
    } else {
        Some(index)
    }
}

fn is_unknown25_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_seconds_field(&chars, 0, false) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ' ') else {
        return false;
    };
    match_seconds_field(&chars, index, false) == Some(chars.len()) && line.contains('.')
}

impl SubtitleFormat for UnknownSubtitle25 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Unknown 25"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = joined(lines);
        let header = [
            "TITLE=",
            "FILE=",
            "AUTHOR=",
            "TYPE=VIDEO",
            "FORMAT=TIME",
            "NOTE=",
        ]
        .iter()
        .any(|marker| all.contains(marker));
        (header
            || lines.iter().any(|line| {
                let s = line.trim_end();
                s.len() > 3
                    && s.chars().next().is_some_and(|c| c.is_ascii_digit())
                    && is_unknown25_time_line(s)
            }))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim_end();
            if s.len() > 3
                && s.chars().next().is_some_and(|c| c.is_ascii_digit())
                && is_unknown25_time_line(s)
            {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split_whitespace().collect();
                if arr.len() == 2
                    && let (Ok(mut since_last), Ok(duration)) =
                        (arr[0].parse::<f64>(), arr[1].parse::<f64>())
                {
                    if let Some(previous_end) = subtitle
                        .paragraphs
                        .last()
                        .map(|p| p.end_time.total_seconds())
                    {
                        since_last += previous_end;
                    }
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        String::new(),
                        TimeCode::new((since_last * TimeCode::BASE_UNIT).round()),
                        TimeCode::new(((since_last + duration) * TimeCode::BASE_UNIT).round()),
                    ));
                }
            } else if !s.trim().is_empty() {
                if !subtitle.paragraphs.is_empty() {
                    buffer.push_str(s.trim());
                    buffer.push('\n');
                } else {
                    let is_header = [
                        "TITLE=",
                        "FILE=",
                        "AUTHOR=",
                        "TYPE=VIDEO",
                        "FORMAT=",
                        "NOTE=",
                    ]
                    .iter()
                    .any(|marker| s.starts_with(marker));
                    if !is_header {
                        continue;
                    }
                }
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 25 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for line in [
            "TITLE=",
            "FILE=",
            "AUTHOR=",
            "TYPE=VIDEO",
            "FORMAT=TIME",
            "NOTE=",
        ] {
            output.push_str(line);
            output.push_str(NEWLINE);
        }
        output.push_str(NEWLINE);
        let mut last_end = 0.0f64;
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_seconds();
            let duration = paragraph.end_time.total_seconds() - start;
            output.push_str(&format!(
                "{} {}\r\n{}\r\n",
                format_seconds_short(start - last_end),
                format_seconds_short(duration),
                paragraph.text
            ));
            last_end = paragraph.end_time.total_seconds();
        }
        Ok(output.trim().replace(NEWLINE, "\n"))
    }
}

// ---------------------------------------------------------------------------
// Unknown 26
// ---------------------------------------------------------------------------

/// Unknown 26 (`.txt`): a header and `N:  hh:mm:ss.ff  hh:mm:ss.ff` cue lines
/// followed by text.
///
/// C# reference: `UnknownSubtitle26.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle26;

fn is_unknown26_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ':') else {
        return false;
    };
    let Some(mut index) = take_char(&chars, index, ' ') else {
        return false;
    };
    index = match take_char(&chars, index, ' ') {
        Some(next) => next,
        None => return false,
    };
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    if chars.get(index) != Some(&'.')
        || !(is_digit(chars.get(index + 1)) && is_digit(chars.get(index + 2)))
    {
        return false;
    }
    index += 3;
    if chars.get(index) != Some(&' ') || chars.get(index + 1) != Some(&' ') {
        return false;
    }
    index += 2;
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    if chars.get(index) != Some(&'.')
        || !(is_digit(chars.get(index + 1)) && is_digit(chars.get(index + 2)))
    {
        return false;
    }
    index += 3;
    while chars.get(index) == Some(&'*') {
        index += 1;
    }
    index == chars.len()
}

impl SubtitleFormat for UnknownSubtitle26 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 26"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_unknown26_time_line(line.trim_end()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim_end();
            if is_unknown26_time_line(s) {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split_whitespace().collect();
                if arr.len() == 3 {
                    let (Some(start), Some(end)) = (
                        decode_frames(arr[1].trim_end_matches('*'), &[':', ';', ',', '.']),
                        decode_frames(arr[2].trim_end_matches('*'), &[':', ';', ',', '.']),
                    ) else {
                        continue;
                    };
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, String::new(), start, end));
                }
            } else if !s.trim().is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 26 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(&title);
        output.push_str(NEWLINE);
        output.push_str("1ab\n\n10/01/2012\n10/01/2012\n01:00:22.09\n01:00:30.09\n**:**:**.**\n**:**:**.**\n01:00:51.09\n01:00:55.22\n01:01:10.09\n**:**:**.**\n**:**:**.**\n01:13:23.09");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{}:  {}  {}\r\n{}\r\n{}",
                index + 1,
                encode_hhmmss_period_ff(&paragraph.start_time),
                encode_hhmmss_period_ff(&paragraph.end_time),
                strip_html_tags(&paragraph.text),
                NEWLINE
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 27
// ---------------------------------------------------------------------------

/// Unknown 27 (`.txt`): `hh:mm:ss:  text` cue lines; end times are derived
/// from the next start (or the optimal display time).
///
/// C# reference: `UnknownSubtitle27.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle27;

fn decode_unknown27_time(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 3 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    Some(time(hours, minutes, seconds, 0))
}

fn encode_unknown27_time(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(time_code.total_milliseconds());
    let mut seconds = seconds;
    if milliseconds >= 500 {
        seconds += 1;
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}:")
}

impl SubtitleFormat for UnknownSubtitle27 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 27"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| line.trim().chars().count() >= 11 && is_hhmmss_colon_colon(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.trim();
            if s.chars().count() >= 11 && is_hhmmss_colon_colon(s) {
                let prefix: String = s.chars().take(8).collect();
                let parts: Vec<&str> = prefix.split(':').collect();
                if parts.len() == 3
                    && let Some(start) = decode_unknown27_time(&parts)
                {
                    let text_value: String = s.chars().skip(10).collect();
                    let text_value = text_value.trim().replace("  ", "\n");
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text_value,
                        start,
                        TimeCode::new(0.0),
                    ));
                }
            }
        }
        for index in 0..subtitle.paragraphs.len() {
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            let end = match subtitle.paragraphs.get(index + 1) {
                Some(next) => next.start_time.total_milliseconds() - MIN_MS_BETWEEN_LINES,
                None => {
                    start
                        + optimal_display_milliseconds(
                            &subtitle.paragraphs[index].text,
                            OPTIMAL_CPS,
                        )
                }
            };
            subtitle.paragraphs[index].end_time = TimeCode::new(end);
            if subtitle.paragraphs[index].end_time.total_milliseconds() - start > MAX_DISPLAY_MS {
                subtitle.paragraphs[index].end_time = TimeCode::new(start + MAX_DISPLAY_MS);
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 27 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text_value = strip_html_tags(&paragraph.text).replace('\n', "  ");
            output.push_str(&format!(
                "{}  {}{}{}",
                encode_unknown27_time(&paragraph.start_time),
                text_value,
                NEWLINE,
                NEWLINE
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 28
// ---------------------------------------------------------------------------

/// Unknown 28 (`.xml`): `<titles><title id><time start end/><text1/>…</title></titles>`.
///
/// C# reference: `UnknownSubtitle28.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle28;

fn encode_unknown28_time(total_ms: f64) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(total_ms);
    format!("{hours:02}:{minutes:02}:{seconds:02},{milliseconds:02}")
}

fn decode_unknown28_time(value: &str) -> Option<f64> {
    let parts: Vec<&str> = value
        .split([':', ',', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, milliseconds).total_milliseconds())
}

impl SubtitleFormat for UnknownSubtitle28 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 28"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = joined(lines);
        all.contains("<titles") && all.contains("<text1>")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = joined(lines);
        if !all.contains("<titles") || !all.contains("<text1>") {
            return Err(FormatError::LoadFailed(
                "no Unknown 28 titles document found".to_string(),
            ));
        }
        for element in xml_elements(&all, "title") {
            let Some(time_attrs) = xml_self_closing(element.inner, "time").first().copied() else {
                continue;
            };
            let (Some(start), Some(end)) =
                (xml_attr(time_attrs, "start"), xml_attr(time_attrs, "end"))
            else {
                continue;
            };
            let (Some(start), Some(end)) =
                (decode_unknown28_time(&start), decode_unknown28_time(&end))
            else {
                continue;
            };
            let mut text_value = String::new();
            for number in 1..10 {
                let tag = format!("text{number}");
                let text_elements = xml_elements(element.inner, &tag);
                if let Some(text_element) = text_elements.first() {
                    text_value = format!("{}\n{}", text_value, xml_unescape(text_element.inner))
                        .trim()
                        .to_string();
                }
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text_value,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 28 title found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<titles>\n");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "  <title id=\"{}\">\n    <time start=\"{}\" end=\"{}\" />\n",
                index + 1,
                encode_unknown28_time(paragraph.start_time.total_milliseconds()),
                encode_unknown28_time(paragraph.end_time.total_milliseconds())
            ));
            for (line_index, line) in split_lines(&paragraph.text).iter().enumerate() {
                output.push_str(&format!(
                    "    <text{}>{}</text{}>\n",
                    line_index + 1,
                    xml_escape_text(line),
                    line_index + 1
                ));
            }
            output.push_str("  </title>\n");
        }
        output.push_str("</titles>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 29
// ---------------------------------------------------------------------------

/// Unknown 29 (`.txt`): `hh:mm:ss:ff<TAB>hh:mm:ss:ff` cue lines followed by
/// text.
///
/// C# reference: `UnknownSubtitle29.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle29;

fn is_unknown29_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_hhmmss(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ':') else {
        return false;
    };
    if !(is_digit(chars.get(index)) && is_digit(chars.get(index + 1))) {
        return false;
    }
    let mut index = index + 2;
    let Some(next) = take_char(&chars, index, '\t') else {
        return false;
    };
    index = next;
    let Some(next) = match_hhmmss(&chars, index) else {
        return false;
    };
    index = next;
    let Some(next) = take_char(&chars, index, ':') else {
        return false;
    };
    index = next;
    is_digit(chars.get(index)) && is_digit(chars.get(index + 1)) && index + 2 == chars.len()
}

impl SubtitleFormat for UnknownSubtitle29 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 29"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_unknown29_time_line(line.trim_end()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim_end();
            if is_unknown29_time_line(s) {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split('\t').collect();
                if arr.len() == 2 {
                    let (Some(start), Some(end)) = (
                        decode_frames(arr[0], &[':', ';', ',']),
                        decode_frames(arr[1], &[':', ';', ',']),
                    ) else {
                        continue;
                    };
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, String::new(), start, end));
                }
            } else if !s.trim().is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 29 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}\t{}\r\n{}\r\n",
                encode_hhmmssff(&paragraph.start_time),
                encode_hhmmssff(&paragraph.end_time),
                strip_html_tags(&paragraph.text)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 30
// ---------------------------------------------------------------------------

/// Unknown 30 (`.asc`): a `@ headers` line and `N.` / start / end / text
/// blocks.
///
/// C# reference: `UnknownSubtitle30.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle30;

fn is_unknown30_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    match match_hhmmss(&chars, 0) {
        Some(index) => {
            chars.get(index) == Some(&':')
                && is_digit(chars.get(index + 1))
                && is_digit(chars.get(index + 2))
                && index + 3 == chars.len()
        }
        None => false,
    }
}

fn is_number_line(line: &str) -> bool {
    line.ends_with('.') && crate::text::is_integer(line.trim_end_matches('.'))
}

impl SubtitleFormat for UnknownSubtitle30 {
    fn extension(&self) -> &str {
        "asc"
    }

    fn name(&self) -> &str {
        "Unknown 30"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        lines.iter().any(|line| is_number_line(line))
            && lines.iter().any(|line| is_unknown30_time_line(line))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut expecting_start = false;
        let mut expecting_end = false;
        let mut expecting_text = false;
        for line in lines {
            let line = line.as_str();
            if is_number_line(line) {
                if let Some(p) = paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                expecting_start = true;
                expecting_end = false;
                expecting_text = false;
            } else if let Some(p) = paragraph.as_mut() {
                if expecting_start && is_unknown30_time_line(line) {
                    let parts: Vec<&str> = line.split(':').collect();
                    match decode_frames_four_parts(&parts) {
                        Some(tc) => {
                            p.start_time = tc;
                            expecting_start = false;
                            expecting_end = true;
                        }
                        None => {
                            expecting_start = false;
                        }
                    }
                } else if expecting_end && is_unknown30_time_line(line) {
                    let parts: Vec<&str> = line.split(':').collect();
                    match decode_frames_four_parts(&parts) {
                        Some(tc) => {
                            p.end_time = tc;
                            expecting_end = false;
                            expecting_text = true;
                        }
                        None => {
                            expecting_end = false;
                        }
                    }
                } else if expecting_text && !line.is_empty() {
                    p.text = format!("{}\n{}", p.text, line).trim().to_string();
                    if p.text.len() > 2000 {
                        return Err(FormatError::LoadFailed(
                            "Unknown 30 cue text is too long".to_string(),
                        ));
                    }
                }
            } else if !line.is_empty() && line != "@ headers" {
                // ignored header noise
            }
        }
        if let Some(p) = paragraph.take()
            && !p.text.is_empty()
        {
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 30 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("@ headers");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text_value = remove_font_tags(&paragraph.text);
            output.push_str(&format!(
                "{}.{}{}{}{}{}{}{}",
                index + 1,
                NEWLINE,
                encode_hhmmssff(&paragraph.start_time),
                NEWLINE,
                encode_hhmmssff(&paragraph.end_time),
                NEWLINE,
                text_value,
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}

fn remove_font_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(open) = rest.find('<') else {
            output.push_str(rest);
            break;
        };
        output.push_str(&rest[..open]);
        let after = &rest[open..];
        let bytes = after.as_bytes();
        if bytes.len() >= 5 && bytes[..5].eq_ignore_ascii_case(b"<font") {
            match after.find('>') {
                Some(close) => rest = &after[close + 1..],
                None => {
                    output.push_str(after);
                    break;
                }
            }
        } else if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"</font>") {
            rest = &after[7..];
        } else {
            output.push('<');
            rest = &after[1..];
        }
    }
    output
}
// ---------------------------------------------------------------------------
// Unknown 31
// ---------------------------------------------------------------------------

/// Unknown 31 (`.txt`): `N.` blocks with `foot.rest` time pairs (16 frames
/// per foot).
///
/// C# reference: `UnknownSubtitle31.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle31;

fn ms_to_frames(milliseconds: f64) -> i64 {
    let time_code_rate = 24.0;
    round_half_away(milliseconds / (TimeCode::BASE_UNIT / time_code_rate)) as i64
}

fn encode_unknown31_time(time_code: &TimeCode) -> String {
    let frames = ms_to_frames(time_code.total_milliseconds());
    let footage = frames / 16;
    let rest = frames % 16;
    format!("{footage}.{rest:02}")
}

fn decode_unknown31_time(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 2 {
        return None;
    }
    let frames16: i64 = parts[0].parse().ok()?;
    let frames: i64 = parts[1].parse().ok()?;
    let total_frames = 16 * frames16 + frames;
    let ms = text::frames_to_milliseconds_at(total_frames as f64, DEFAULT_FRAME_RATE);
    Some(TimeCode::new(ms))
}

fn is_unknown31_time_line(line: &str) -> bool {
    // ^\d+\.\d\d$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, '.') else {
        return false;
    };
    is_digit(chars.get(index)) && is_digit(chars.get(index + 1)) && index + 2 == chars.len()
}

impl SubtitleFormat for UnknownSubtitle31 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 31"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        lines.iter().any(|line| is_number_line(line))
            && lines.iter().any(|line| is_unknown31_time_line(line))
            && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut expecting_start = false;
        let mut expecting_end = false;
        let mut expecting_text = false;
        for line in lines {
            let line = line.as_str();
            if is_number_line(line) {
                if let Some(p) = paragraph.take()
                    && !p.text.is_empty()
                {
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                expecting_start = true;
                expecting_end = false;
                expecting_text = false;
            } else if let Some(p) = paragraph.as_mut() {
                if expecting_start && is_unknown31_time_line(line) {
                    let parts: Vec<&str> = line.split('.').filter(|p| !p.is_empty()).collect();
                    match decode_unknown31_time(&parts) {
                        Some(tc) => {
                            p.start_time = tc;
                            expecting_start = false;
                            expecting_end = true;
                        }
                        None => {
                            expecting_start = false;
                        }
                    }
                } else if expecting_end && is_unknown31_time_line(line) {
                    let parts: Vec<&str> = line.split('.').filter(|p| !p.is_empty()).collect();
                    match decode_unknown31_time(&parts) {
                        Some(tc) => {
                            p.end_time = tc;
                            expecting_end = false;
                            expecting_text = true;
                        }
                        None => {
                            expecting_end = false;
                        }
                    }
                } else if expecting_text && !line.is_empty() {
                    p.text = format!("{}\n{}", p.text, line).trim().to_string();
                    if p.text.len() > 2000 {
                        return Err(FormatError::LoadFailed(
                            "Unknown 31 cue text is too long".to_string(),
                        ));
                    }
                }
            }
        }
        if let Some(p) = paragraph.take()
            && !p.text.is_empty()
        {
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 31 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{}.{}{}{}{}{}{}{}",
                index + 1,
                NEWLINE,
                encode_unknown31_time(&paragraph.start_time),
                NEWLINE,
                encode_unknown31_time(&paragraph.end_time),
                NEWLINE,
                remove_font_tags(&paragraph.text),
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 32
// ---------------------------------------------------------------------------

/// Unknown 32 (`.txt`): an `STTRIO` header and `N:  hh:mm:ss.ff  hh:mm:ss.ff`
/// cue lines with `#`-marked italics and `@+`/`@|` position markers.
///
/// C# reference: `UnknownSubtitle32.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle32;

fn is_unknown32_time_line(line: &str) -> bool {
    // ^\d+:\s+ hh:mm:ss.ff  hh:mm:ss.ff$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_char(&chars, index, ':') else {
        return false;
    };
    let Some(index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(index) = match_hhmmss(&chars, index) else {
        return false;
    };
    if chars.get(index) != Some(&'.')
        || !(is_digit(chars.get(index + 1)) && is_digit(chars.get(index + 2)))
    {
        return false;
    }
    let mut index = index + 3;
    if chars.get(index) != Some(&' ') || chars.get(index + 1) != Some(&' ') {
        return false;
    }
    index += 2;
    let Some(index) = match_hhmmss(&chars, index) else {
        return false;
    };
    chars.get(index) == Some(&'.')
        && is_digit(chars.get(index + 1))
        && is_digit(chars.get(index + 2))
        && index + 3 == chars.len()
}

impl SubtitleFormat for UnknownSubtitle32 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 32"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_unknown32_time_line(&line.trim().replace('*', "")))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let mut s = line.trim().replace('*', "");
            if is_unknown32_time_line(&s) {
                if let Some(p) = subtitle.paragraphs.last()
                    && p.text.is_empty()
                {
                    subtitle.paragraphs.pop();
                }
                let parts: Vec<&str> = s.split_whitespace().collect();
                let mut paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                if parts.len() >= 3
                    && let (Some(start), Some(end)) = (
                        decode_frames(parts[1], &[':', ';', ',', '.']),
                        decode_frames(parts[2], &[':', ';', ',', '.']),
                    )
                {
                    paragraph.start_time = start;
                    paragraph.end_time = end;
                }
                subtitle.paragraphs.push(paragraph);
            } else if let Some(p) = subtitle.paragraphs.last_mut()
                && !s.is_empty()
            {
                let mut italic_on = false;
                while let Some(index) = s.find('#') {
                    let replacement = if italic_on { "</i>" } else { "<i>" };
                    s.replace_range(index..index + 1, replacement);
                    italic_on = !italic_on;
                }
                s = s.replace("@/", "");
                p.text = format!("{}\n{}", p.text, s).trim().to_string();
                if p.text.len() > 2000 {
                    return Err(FormatError::LoadFailed(
                        "Unknown 32 cue text is too long".to_string(),
                    ));
                }
            }
        }
        for paragraph in subtitle.paragraphs.iter_mut() {
            if paragraph.text.contains("@+") {
                paragraph.text = format!(
                    "{{\\an8}}{}",
                    paragraph.text.replace("@+", "").replace("@|", "")
                );
            } else if paragraph.text.contains("@|") {
                paragraph.text = format!(
                    "{{\\an5}}{}",
                    paragraph.text.replace("@+", "").replace("@|", "")
                );
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 32 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("STTRIO\nTheatrical\nPAL\nSDI Media\nENGLISH\nSony,Sony DVD/UMD,1:85,16x9\n0000.00\n0000.00\n0000.00\n0000.00\n0000.00\n0000.00\n0000.00\n#: Italics Text\n@/: Force title\n@+: reposition top\n@|: reposition middle\n");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut text_value = paragraph.text.replace("<i>", "#").replace("</i>", "#");
            text_value = strip_html_tags(&text_value);
            if text_value.starts_with("{\\an8}") {
                text_value = format!("{}@+", &text_value[6..]);
            }
            if text_value.starts_with("{\\an5}") {
                text_value = format!("{}@|", &text_value[6..]);
            }
            if text_value.starts_with("{\\an")
                && text_value.len() > 6
                && text_value.as_bytes().get(5) == Some(&b'}')
            {
                text_value = text_value[6..].to_string();
            }
            text_value = text_value.replace('\n', &format!("\n{}", " ".repeat(8)));
            text_value = format!("{}{}", " ".repeat(8), text_value);
            output.push_str(&format!(
                "     {}:  {}  {}{}{}{}",
                index + 1,
                encode_hhmmss_period_ff(&paragraph.start_time),
                encode_hhmmss_period_ff(&paragraph.end_time),
                NEWLINE,
                text_value,
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 33
// ---------------------------------------------------------------------------

/// Unknown 33 (`.txt`): `hh:mm:ss  N    text` lines with numbered
/// continuation lines and page breaks.
///
/// C# reference: `UnknownSubtitle33.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle33;

fn is_unknown33_time_line(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d\s+\d+    (with s[2] == ':')
    let chars: Vec<char> = line.chars().collect();
    if chars.get(2) != Some(&':') {
        return false;
    }
    let Some(index) = match_hhmmss(&chars, 0) else {
        return false;
    };
    let Some(index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(mut index) = take_digits(&chars, index) else {
        return false;
    };
    for _ in 0..4 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    index <= chars.len()
}

fn is_number_and_text(line: &str) -> bool {
    // ^\d+    [^ ]
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let mut index = index;
    for _ in 0..4 {
        if chars.get(index) != Some(&' ') {
            return false;
        }
        index += 1;
    }
    chars.get(index).is_some_and(|c| *c != ' ')
}

fn encode_unknown33_time(time_code: &TimeCode) -> String {
    let rounded = (time_code.total_milliseconds() / 1000.0).round() * 1000.0;
    let (hours, minutes, seconds, _) = ms_parts(rounded);
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

impl SubtitleFormat for UnknownSubtitle33 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 33"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| line.trim().len() > 4 && is_unknown33_time_line(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.trim();
            if s.len() > 4 && is_unknown33_time_line(s) {
                if let Some(p) = subtitle.paragraphs.last() {
                    if !p.text.is_empty() {
                        // keep it; a new cue starts below
                    } else {
                        subtitle.paragraphs.pop();
                    }
                }
                let prefix: String = s.chars().take(8).collect();
                let arr: Vec<&str> = prefix.split(':').collect();
                let mut paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                if arr.len() == 3
                    && let (Ok(hours), Ok(minutes), Ok(seconds)) = (
                        arr[0].parse::<i64>(),
                        arr[1].parse::<i64>(),
                        arr[2].parse::<i64>(),
                    )
                {
                    paragraph.start_time = time(hours, minutes, seconds, 0);
                    let text_value: String = s.chars().skip(12).collect();
                    paragraph.text = text_value.trim().to_string();
                }
                subtitle.paragraphs.push(paragraph);
            } else if is_number_and_text(s)
                && let Some(p) = subtitle.paragraphs.last_mut()
            {
                if p.text.len() > 1000 {
                    return Err(FormatError::LoadFailed(
                        "Unknown 33 cue text is too long".to_string(),
                    ));
                }
                let text_value: String = s.chars().skip(2).collect();
                p.text = format!("{}\n{}", p.text, text_value.trim())
                    .trim()
                    .to_string();
            }
        }
        if let Some(p) = subtitle.paragraphs.last()
            && p.text.is_empty()
        {
            subtitle.paragraphs.pop();
        }
        for index in 0..subtitle.paragraphs.len() {
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            let end = match subtitle.paragraphs.get(index + 1) {
                Some(next) => next.start_time.total_milliseconds() - 1.0,
                None => {
                    start
                        + optimal_display_milliseconds(
                            &subtitle.paragraphs[index].text,
                            OPTIMAL_CPS,
                        )
                }
            };
            subtitle.paragraphs[index].end_time = TimeCode::new(end);
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 33 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        let mut count = 1i64;
        let mut count2 = 1i64;
        for paragraph in &subtitle.paragraphs {
            let cue_lines = split_lines(&strip_html_tags(&paragraph.text));
            let first = cue_lines.first().cloned().unwrap_or_default();
            output.push_str(&format!(
                "{} {:>2}    {}\n",
                encode_unknown33_time(&paragraph.start_time),
                count,
                first
            ));
            for line in cue_lines.iter().skip(1) {
                count += 1;
                if count > 26 {
                    output.push_str(&format!("{}{}", " ".repeat(38), count2));
                    output.push('\n');
                    output.push('\n');
                    count = 1;
                    count2 += 1;
                }
                output.push_str(&format!("{} {:>10}    {}\n", "", count, line));
            }
            count += 1;
            if count > 26 {
                output.push_str(&format!("{}{}", " ".repeat(38), count2));
                output.push('\n');
                output.push('\n');
                count = 1;
                count2 += 1;
            }
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 34
// ---------------------------------------------------------------------------

/// Unknown 34 (`.txt`): `hh:mm:ss<TAB>text` cue lines with tab-prefixed
/// continuation lines.
///
/// C# reference: `UnknownSubtitle34.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle34;

fn is_unknown34_time_line(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d\t[^ ]
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_hhmmss(&chars, 0) else {
        return false;
    };
    chars.get(index) == Some(&'\t')
        && chars
            .get(index + 1)
            .is_some_and(|c| *c != ' ' && *c != '\t')
}

fn is_unknown59_time_line(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d\t.+\t\d\d:\d\d:\d\d$
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = match_hhmmss(&chars, 0) else {
        return false;
    };
    if chars.get(index) != Some(&'\t') {
        return false;
    }
    let Some(tab) = chars.iter().rposition(|c| *c == '\t') else {
        return false;
    };
    if tab <= index {
        return false;
    }
    let tail = &chars[tab + 1..];
    matches!(match_hhmmss(tail, 0), Some(end) if end == tail.len() && end == 8)
}

impl SubtitleFormat for UnknownSubtitle34 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 34"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| {
            let s = line.trim();
            s.contains(':') && is_unknown34_time_line(s) && !is_unknown59_time_line(s)
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.trim();
            if s.contains(':') && is_unknown34_time_line(s) && !is_unknown59_time_line(s) {
                if let Some(p) = subtitle.paragraphs.last()
                    && p.text.is_empty()
                {
                    subtitle.paragraphs.pop();
                }
                let prefix: String = s.chars().take(8).collect();
                let arr: Vec<&str> = prefix.split(':').collect();
                let mut paragraph =
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
                if arr.len() == 3
                    && let (Ok(hours), Ok(minutes), Ok(seconds)) = (
                        arr[0].parse::<i64>(),
                        arr[1].parse::<i64>(),
                        arr[2].parse::<i64>(),
                    )
                {
                    paragraph.start_time = time(hours, minutes, seconds, 0);
                    let text_value: String = s.chars().skip(8).collect();
                    paragraph.text = text_value.trim().to_string();
                }
                subtitle.paragraphs.push(paragraph);
            } else if line.starts_with('\t')
                && !subtitle.paragraphs.is_empty()
                && let Some(p) = subtitle.paragraphs.last_mut()
            {
                if p.text.len() > 1000 {
                    return Err(FormatError::LoadFailed(
                        "Unknown 34 cue text is too long".to_string(),
                    ));
                }
                p.text = format!("{}\n{}", p.text, s).trim().to_string();
            }
        }
        if let Some(p) = subtitle.paragraphs.last()
            && p.text.is_empty()
        {
            subtitle.paragraphs.pop();
        }
        for index in 0..subtitle.paragraphs.len() {
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            let end = match subtitle.paragraphs.get(index + 1) {
                Some(next) => next.start_time.total_milliseconds() - 1.0,
                None => {
                    start
                        + optimal_display_milliseconds(
                            &subtitle.paragraphs[index].text,
                            OPTIMAL_CPS,
                        )
                }
            };
            subtitle.paragraphs[index].end_time = TimeCode::new(end);
        }
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 34 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let cue_lines = split_lines(&strip_html_tags(&paragraph.text));
            let first = cue_lines.first().cloned().unwrap_or_default();
            output.push_str(&format!(
                "{}\t{}\n",
                encode_unknown33_time(&paragraph.start_time),
                first
            ));
            for line in cue_lines.iter().skip(1) {
                output.push_str(&format!("\t{line}\n"));
            }
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 35
// ---------------------------------------------------------------------------

/// Unknown 35 (`.txt`): `SSSS.ff-SSSS.ff` cue lines followed by text.
///
/// C# reference: `UnknownSubtitle35.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle35;

fn is_unknown35_time_line(line: &str) -> bool {
    // ^\d\d\d\d\.\d\d-\d\d\d\d\.\d\d$
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    for field in 0..2 {
        if field > 0 {
            index = take_char(&chars, index, '-').unwrap_or(usize::MAX);
            if index == usize::MAX {
                return false;
            }
        }
        for _ in 0..4 {
            if !is_digit(chars.get(index)) {
                return false;
            }
            index += 1;
        }
        index = take_char(&chars, index, '.').unwrap_or(usize::MAX);
        if index == usize::MAX {
            return false;
        }
        for _ in 0..2 {
            if !is_digit(chars.get(index)) {
                return false;
            }
            index += 1;
        }
    }
    index == chars.len()
}

fn decode_unknown35_time(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split([':', ';', ',', '.']).collect();
    if parts.len() < 2 {
        return None;
    }
    decode_frames_two_parts(&[parts[0], parts[1]])
}

impl SubtitleFormat for UnknownSubtitle35 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 35"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_unknown35_time_line(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut buffer = String::new();
        for line in lines {
            let s = line.trim();
            if is_unknown35_time_line(s) {
                if let Some(mut p) = subtitle.paragraphs.pop() {
                    p.text = buffer.trim().to_string();
                    subtitle.paragraphs.push(p);
                }
                buffer.clear();
                let arr: Vec<&str> = s.split('-').collect();
                if arr.len() == 2
                    && let (Some(start), Some(end)) =
                        (decode_unknown35_time(arr[0]), decode_unknown35_time(arr[1]))
                {
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, String::new(), start, end));
                }
            } else if !s.trim().is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }
        if let Some(mut p) = subtitle.paragraphs.pop() {
            p.text = buffer.trim().to_string();
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 35 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}-{}\r\n{}\r\n",
                encode_unknown35_time(&paragraph.start_time),
                encode_unknown35_time(&paragraph.end_time),
                strip_html_tags(&paragraph.text)
            ));
        }
        Ok(output)
    }
}

fn encode_unknown35_time(time_code: &TimeCode) -> String {
    let total_seconds = time_code.total_seconds().max(0.0) as i64;
    let milliseconds = time_code.total_milliseconds().max(0.0) as i64 % 1000;
    format!(
        "{total_seconds:04}.{:02}",
        ms_to_frames_max_frame_rate(milliseconds as f64)
    )
}

// ---------------------------------------------------------------------------
// Unknown 36
// ---------------------------------------------------------------------------

/// Unknown 36 (`.txt`): `hh:mm:ss:ff           ,           hh:mm:ss:ff           ,text`.
///
/// C# reference: `UnknownSubtitle36.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle36;

fn match_unknown36_prefix(chars: &[char]) -> Option<usize> {
    let mut index = 0usize;
    for block in 0..2 {
        if block > 0 {
            for _ in 0..11 {
                if chars.get(index) != Some(&' ') {
                    return None;
                }
                index += 1;
            }
            if chars.get(index) != Some(&',') {
                return None;
            }
            index += 1;
            for _ in 0..11 {
                if chars.get(index) != Some(&' ') {
                    return None;
                }
                index += 1;
            }
        }
        for part in 0..4 {
            if part > 0 {
                if chars.get(index) != Some(&':') {
                    return None;
                }
                index += 1;
            }
            let next = take_digits(chars, index)?;
            index = next;
        }
    }
    // the second block's trailing spaces and comma
    for _ in 0..11 {
        if chars.get(index) != Some(&' ') {
            return None;
        }
        index += 1;
    }
    if chars.get(index) != Some(&',') {
        return None;
    }
    Some(index + 1)
}

impl SubtitleFormat for UnknownSubtitle36 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 36"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .first()
            .is_some_and(|line| line.starts_with("{\\rtf1"))
        {
            return false;
        }
        lines.iter().any(|line| {
            let chars: Vec<char> = line.chars().collect();
            chars.len() > 57 && match_unknown36_prefix(&chars).is_some()
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut number = 1i32;
        for line in lines {
            if line.trim().is_empty() || line.trim_matches('-').trim().is_empty() {
                continue;
            }
            let chars: Vec<char> = line.chars().collect();
            if chars.len() > 57
                && let Some(prefix) = match_unknown36_prefix(&chars)
            {
                let time_parts: Vec<&str> = line.split(',').filter(|p| !p.is_empty()).collect();
                if time_parts.len() < 2 {
                    continue;
                }
                let (Some(start), Some(end)) = (
                    decode_frames(time_parts[0].trim(), &[':']),
                    decode_frames(time_parts[1].trim(), &[':']),
                ) else {
                    continue;
                };
                let rest: String = chars[prefix..].iter().collect();
                let text_value = rest.replace(" | ", "\n").replace('|', "\n");
                subtitle
                    .paragraphs
                    .push(Paragraph::new(number, text_value, start, end));
                number += 1;
            }
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 36 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}           ,           {}           ,{}{}",
                encode_hhmmssff(&paragraph.start_time),
                encode_hhmmssff(&paragraph.end_time),
                strip_html_tags(&paragraph.text.replace('\n', " | ")),
                NEWLINE
            ));
        }
        Ok(output.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text_value: &str) -> Vec<String> {
        text_value.lines().map(str::to_string).collect()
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

    const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nHello";

    #[test]
    fn unknown1_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle1;
        let sample = "0:01 – 0:11 Hello\n0:17 – 0:19 World";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[1].text, "World");
        // A continuation line joins the cue text.
        let sub = load(&fmt, "0:01 – 0:11 First\nSecond line", "a.txt");
        assert_eq!(sub.paragraphs[0].text, "First\nSecond line");
        // Rounding: 500 ms carries into the next second on write.
        let mut rounded = Subtitle::empty();
        rounded.paragraphs.push(Paragraph::new(
            0,
            "x",
            TimeCode::new(1500.0),
            TimeCode::new(2600.0),
        ));
        assert!(write(&fmt, &rounded).starts_with("0:02 – 0:03"));
        assert_malformed(&fmt, "not a subtitle", "a.txt");
    }

    #[test]
    fn unknown2_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle2;
        let sample = "Subtitle number: 1\nStart time (or frames): 00:00:01,000:0000000000\nEnd time (or frames): 00:00:02,500:0000000000\nSubtitle text: Hello|World";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nWorld");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nWorld");
        assert_malformed(&fmt, "Subtitle number: 1\nno times", "a.txt");
    }

    #[test]
    fn unknown3_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle3;
        let sample = "150583||3968723||Rythme standard.\\~Second line||\n155822||160350||Another||";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Rythme standard.\nSecond line");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 150583.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Rythme standard.\nSecond line");
        // A malformed mid-line is skipped, not fatal.
        let sub = load(&fmt, "1||2||ok||\nbroken line", "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_malformed(&fmt, "nothing", "a.txt");
    }

    #[test]
    fn unknown4_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle4;
        let sample = "00:00:01.50, 00:00:02.00\nHello <i>world</i>";
        assert!(fmt.is_mine(&lines(sample), "a.sub"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.sub");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_eq!(sub.paragraphs[0].text, "Hello <i>world</i>");
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.sub");
        assert_eq!(reloaded.paragraphs[0].text, "Hello <i>world</i>");
        // Formatting tokens decode on load.
        let sub = load(
            &fmt,
            "00:00:01.00, 00:00:02.00\n{\\i1}Hi{\\i0} [br] there",
            "a.sub",
        );
        assert_eq!(sub.paragraphs[0].text, "<i>Hi</i> \n there");
        assert_malformed(&fmt, "00:00:01.00, 00:00:02.00", "a.sub");
    }

    #[test]
    fn unknown5_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle5;
        let sample = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<transcript>\n  <text start=\"1.5\" dur=\"2\">Hello &amp; goodbye</text>\n</transcript>";
        assert!(fmt.is_mine(&lines(sample), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.xml");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello & goodbye");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 3500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.xml");
        assert_eq!(reloaded.paragraphs[0].text, "Hello & goodbye");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 3500.0);
        assert_malformed(
            &fmt,
            "<transcript><text>no times</text></transcript>",
            "a.xml",
        );
    }

    #[test]
    fn unknown6_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle6;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "First\nSecond",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.contains("100          200"));
        assert!(fmt.is_mine(&lines(&written), "a.titl"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.titl");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "First\nSecond");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        // Three-line text keeps every line.
        let mut three = Subtitle::empty();
        three.paragraphs.push(Paragraph::new(
            0,
            "One\nTwo\nThree",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let reloaded = load(&fmt, &write(&fmt, &three), "a.titl");
        assert_eq!(reloaded.paragraphs[0].text, "One\nTwo Three");
        assert_malformed(&fmt, "NORMAL\n00:00:00.00", "a.titl");
    }

    #[test]
    fn unknown7_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle7;
        let sample = "00:00:01:00 Hello\n00:00:02:00\t";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text.trim(), "Hello");
        // Continuation text is appended line by line.
        let sub = load(&fmt, "00:00:01:00 Start\nMore\n00:00:02:00\t", "a.txt");
        assert_eq!(sub.paragraphs[0].text, "Start\nMore");
        let sub = load(&fmt, "00:00:01:00 \nMore\n00:00:02:00\t", "a.txt");
        assert_eq!(sub.paragraphs[0].text, "\nMore");
        assert_malformed(&fmt, "00:00:01:00 no end", "a.txt");
    }

    #[test]
    fn unknown8_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle8;
        let sample = "00:00:01.500\nHello\n00:00:03.000\nWorld";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2999.0);
        assert_close(sub.paragraphs[1].end_time.total_milliseconds(), 5500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[1].text, "World");
        assert_malformed(&fmt, "just text", "a.txt");
    }

    #[test]
    fn unknown9_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle9;
        let sample = "<div id=\"transcript\"><a class=\"caption\" starttime=\"0\" duration=\"16000\">Hello<br />there</a></div>";
        assert!(fmt.is_mine(&lines(sample), "a.html"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.html");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nthere");
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 16000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.html");
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nthere");
        assert_malformed(&fmt, "<div>no captions</div>", "a.html");
    }

    #[test]
    fn unknown10_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle10;
        let sample = "{\"language_code\":\"en\",\"subtitles\":[{\"content\":\"Hello \\\"you\\\"\",\"start_time\":1000,\"end_time\":2000}]}";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello \"you\"");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs[0].text, "Hello \"you\"");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        // Newlines become the `<br>` marker and come back as lines.
        let mut multi = Subtitle::empty();
        multi.paragraphs.push(Paragraph::new(
            0,
            "A\nB",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        let reloaded = load(&fmt, &write(&fmt, &multi), "a.txt");
        assert_eq!(reloaded.paragraphs[0].text, "A\nB");
        assert_malformed(&fmt, "{\"language_code\":\"en\"}", "a.txt");
    }

    #[test]
    fn unknown11_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle11;
        let sample = "{0:00:01}{0:00:02}Hello|World";
        assert!(fmt.is_mine(&lines(sample), "a.sub"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.sub");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nWorld");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.sub");
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nWorld");
        // A zero end time follows the cue's start time.
        let sub = load(&fmt, "{0:00:01}{0:00:00}Text", "a.sub");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 1000.0);
        assert_malformed(&fmt, "not a microdvd line", "a.sub");
    }

    #[test]
    fn unknown12_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle12;
        let sample = "1.00\t\t2.50\t\t\nHello";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_malformed(&fmt, "Hello", "a.txt");
    }

    #[test]
    fn unknown13_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle13;
        let sample = "<subtitle>\n<config bgAlpha=\"0.5\" />\n<entry timeOut=\"00:00:02,000\" timeIn=\"00:00:01,000\" id=\"1\">&lt;![CDATA[Hello]]</entry>\n</subtitle>";
        assert!(fmt.is_mine(&lines(sample), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.xml");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.xml");
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_malformed(
            &fmt,
            "<subtitle><entry>no attrs</entry></subtitle>",
            "a.xml",
        );
    }

    #[test]
    fn unknown14_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle14;
        let sample = "<Subtitle xmlns:xsi=\"x\" xmlns:xsd=\"y\"><Phrase TimeStart=\"1000\" TimeEnd=\"2500\"><Text>Hello\\nWorld</Text></Phrase></Subtitle>";
        assert!(fmt.is_mine(&lines(sample), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.xml");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nWorld");
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.xml");
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nWorld");
        // A phrase without text still keeps its timing.
        let sub = load(
            &fmt,
            "<Subtitle><Phrase TimeStart=\"0\" TimeEnd=\"1\"></Phrase></Subtitle>",
            "a.xml",
        );
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "");
        assert_malformed(&fmt, "<Subtitle><Phrase></Phrase></Subtitle>", "a.xml");
    }

    #[test]
    fn unknown15_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle15;
        let sample = "<page><video><cuepoint><name>Hello</name><startTime>00:00:01:50</startTime><endTime>00:00:02:50</endTime></cuepoint></video></page>";
        assert!(fmt.is_mine(&lines(sample), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.xml");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_close(sub.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.xml");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1500.0,
        );
        // Semitcolon separators decode too.
        let sub = load(
            &fmt,
            "<page><video><cuepoint><name>x</name><startTime>00;00;01;50</startTime><endTime>00;00;02;50</endTime></cuepoint></video></page>",
            "a.xml",
        );
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_malformed(&fmt, "<page><video></video></page>", "a.xml");
    }

    #[test]
    fn unknown16_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle16;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello world",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("{\\rtf1"));
        assert!(fmt.is_mine(&lines(&written), "a.cip"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.cip");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        // The Unknown 52 header block round-trips through the RTF text.
        assert!(reloaded.header.contains("FILE_INFO_BEGIN"));
        assert_malformed(&fmt, "not rtf", "a.cip");
    }

    #[test]
    fn unknown17_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle17;
        let sample =
            "[HEADER]\nX=1\n[/HEADER]\n[BODY]\n[1]\n00:00:01:00\n00:00:02:00\nHello\n[/BODY]";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        // Italic markers round-trip.
        let mut italic = Subtitle::empty();
        italic.paragraphs.push(Paragraph::new(
            0,
            "<i>Hi</i>",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        let reloaded = load(&fmt, &write(&fmt, &italic), "a.txt");
        assert_eq!(reloaded.paragraphs[0].text, "<i>Hi</i>");
        assert_malformed(&fmt, "[HEADER]\n[BODY]", "a.txt");
    }

    #[test]
    fn unknown18_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle18;
        let sample = "0001 01:00:15:08 01:00:18:05\n\nFirst line\nSecond line\n\n0002 01:00:19:00 01:00:20:00\n\nNext";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "First line\nSecond line");
        assert_close(
            sub.paragraphs[0].start_time.total_milliseconds(),
            3_615_334.0,
        );
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[1].text, "Next");
        assert_malformed(&fmt, "only text", "a.txt");
    }

    #[test]
    fn unknown19_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle19;
        let sample = "<Subtitle version=\"1.0\" timeline=\"ee_disc1\" type=\"text\"><Clip start=\"121.888\" end=\"125.092\" text=\"Hello\" /></Subtitle>";
        assert!(fmt.is_mine(&lines(sample), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.xml");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_close(sub.paragraphs[0].start_time.total_milliseconds(), 121888.0);
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.xml");
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        // The writer keeps one decimal of seconds, so the end time is within 100 ms.
        assert!((reloaded.paragraphs[0].end_time.total_milliseconds() - 125092.0).abs() < 100.0);
        // Clip without a text attribute is skipped, not fatal.
        let mut skipped = Subtitle::empty();
        let _ = fmt.load_subtitle(
            &mut skipped,
            &lines("<Subtitle><Clip start=\"1\" end=\"2\" /></Subtitle>"),
            "a.xml",
        );
        assert_eq!(skipped.paragraphs.len(), 0);
        assert_malformed(&fmt, "<Subtitle></Subtitle>", "a.xml");
    }

    #[test]
    fn unknown20_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle20;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "First\nSecond",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("     00:00:01:00     0001"));
        assert!(fmt.is_mine(&lines(&written), "a.C"));
        assert!(!fmt.is_mine(&lines(SRT), "a.txt"));
        let reloaded = load(&fmt, &written, "a.C");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "First\nSecond");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        // Empty first text line is the empty-variant regex.
        let sub = load(
            &fmt,
            "     00:00:01:00     0001\n     00:00:02:00     001-01          Only second",
            "a.C",
        );
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Only second");
        assert_malformed(&fmt, "     00:00:01:00", "a.C");
    }

    #[test]
    fn unknown21_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle21;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "World",
            TimeCode::new(2100.0),
            TimeCode::new(3000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("{\\rtf1"));
        assert!(fmt.is_mine(&lines(&written), "a.rtf"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.rtf");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_eq!(reloaded.paragraphs[1].text, "World");
        // The written end-marker lines become empty cues that are removed, so
        // the first cue's end is the second cue's start minus the minimum gap.
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 1976.0);
        assert_malformed(&fmt, "{\\rtf1 no cues}", "a.rtf");
    }

    #[test]
    fn unknown22_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle22;
        let sample = "25\t10:03:20:23\t02:07\t10:03:23:05\nI see, on my way.";
        assert!(fmt.is_mine(&lines(sample), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let sub = load(&fmt, sample, "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "I see, on my way.");
        assert_close(
            sub.paragraphs[0].start_time.total_milliseconds(),
            36_200_959.0,
        );
        let written = write(&fmt, &sub);
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "I see, on my way.");
        assert_malformed(&fmt, "no timecode", "a.txt");
    }

    #[test]
    fn unknown23_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle23;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("{\\rtf1"));
        assert!(fmt.is_mine(&lines(&written), "a.rtf"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.rtf");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        assert_malformed(&fmt, "{\\rtf1 no cues}", "a.rtf");
    }

    #[test]
    fn unknown24_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle24;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("{\\rtf1"));
        assert!(fmt.is_mine(&lines(&written), "a.rtf"));
        // The extension gate is part of this format's C# IsMine.
        assert!(!fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.rtf"));
        let reloaded = load(&fmt, &written, "a.rtf");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_malformed(&fmt, "{\\rtf1 no cues}", "a.rtf");
    }

    fn sample_two_cues() -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "World",
            TimeCode::new(3000.0),
            TimeCode::new(4500.0),
        ));
        subtitle
    }

    #[test]
    fn unknown25_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle25;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("TITLE="));
        assert!(fmt.is_mine(&lines(&written), "a.sub"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.sub");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        assert_close(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            3000.0,
        );
        assert_close(reloaded.paragraphs[1].end_time.total_milliseconds(), 4500.0);
        assert_malformed(&fmt, "TITLE=\nFILE=", "a.sub");
    }

    #[test]
    fn unknown26_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle26;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_eq!(reloaded.paragraphs[1].text, "World");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        // Starred end times still parse.
        let sub = load(&fmt, "1:  01:00:01.00  01:00:02.00*\nStarred", "a.txt");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Starred");
        assert_malformed(&fmt, "title only", "a.txt");
    }

    #[test]
    fn unknown27_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle27;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2976.0);
        // The last cue gets the optimal display time, capped at the maximum.
        assert!(
            reloaded.paragraphs[1].end_time.total_milliseconds()
                - reloaded.paragraphs[1].start_time.total_milliseconds()
                <= MAX_DISPLAY_MS
        );
        // Double spaces in the text become line breaks.
        let sub = load(&fmt, "00:00:01:  A  B", "a.txt");
        assert_eq!(sub.paragraphs[0].text, "A\nB");
        assert_malformed(&fmt, "no cue", "a.txt");
    }

    #[test]
    fn unknown28_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle28;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "First\nSecond",
            TimeCode::new(1000.0),
            TimeCode::new(2500.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.xml"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.xml");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "First\nSecond");
        assert_close(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0,
        );
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        assert_malformed(&fmt, "<titles></titles>", "a.xml");
    }

    #[test]
    fn unknown29_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle29;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[1].text, "World");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_malformed(&fmt, "no cue", "a.txt");
    }

    #[test]
    fn unknown30_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle30;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("@ headers"));
        assert!(fmt.is_mine(&lines(&written), "a.asc"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.asc");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_close(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            3000.0,
        );
        // Font tags are not part of the cue text.
        let mut font = Subtitle::empty();
        font.paragraphs.push(Paragraph::new(
            0,
            "<font color=\"red\">Hi</font>",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        let reloaded = load(&fmt, &write(&fmt, &font), "a.asc");
        assert_eq!(reloaded.paragraphs[0].text, "Hi");
        assert_malformed(&fmt, "@ headers", "a.asc");
    }

    #[test]
    fn unknown31_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle31;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        // The 16-frame foot round-trips within one frame of drift.
        assert!((reloaded.paragraphs[0].start_time.total_milliseconds() - 1000.0).abs() <= 42.0);
        // 24 frames is one foot and eight frames.
        let sub = load(&fmt, "1.\n1.08\n2.00\nText", "a.txt");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 1001.0).abs() < 0.001);
        assert_malformed(&fmt, "1.", "a.txt");
    }

    #[test]
    fn unknown32_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle32;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "<i>Hello</i>\nWorld",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("STTRIO"));
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "<i>Hello</i>\nWorld");
        // Position markers become ASSA alignment tags.
        let sub = load(
            &fmt,
            "     1:  00:00:01.00  00:00:02.00\n      Top@+",
            "a.txt",
        );
        assert!(sub.paragraphs[0].text.starts_with("{\\an8}"));
        assert_malformed(&fmt, "STTRIO", "a.txt");
    }

    #[test]
    fn unknown33_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle33;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello\nContinued",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "World",
            TimeCode::new(3000.0),
            TimeCode::new(4000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("00:00:01  1    Hello"));
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nContinued");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2999.0);
        assert_malformed(&fmt, "no cue", "a.txt");
    }

    #[test]
    fn unknown34_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle34;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello\nContinued",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("00:00:01\tHello"));
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nContinued");
        // A line also matching the Unknown 59 shape is not claimed.
        let unknown59 = "00:00:01\tHello\t00:00:02";
        assert!(!fmt.is_mine(&lines(unknown59), "a.txt"));
        assert_malformed(&fmt, "no cue", "a.txt");
    }

    #[test]
    fn unknown35_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle35;
        let subtitle = sample_two_cues();
        let written = write(&fmt, &subtitle);
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_eq!(reloaded.paragraphs[1].text, "World");
        // The frame field is clamped to 999 ms worth of frames.
        let sub = load(&fmt, "0001.00-0002.00\nText", "a.txt");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_malformed(&fmt, "no cue", "a.txt");
    }

    #[test]
    fn unknown36_detection_parse_write_round_trip_and_edges() {
        let fmt = UnknownSubtitle36;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello\nWorld",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = write(&fmt, &subtitle);
        assert!(written.starts_with("00:00:01:00           ,"));
        assert!(fmt.is_mine(&lines(&written), "a.txt"));
        assert!(!fmt.is_mine(&lines(SRT), "a.srt"));
        // An RTF document is refused up front.
        assert!(!fmt.is_mine(&lines("{\\rtf1 ..."), "a.txt"));
        let reloaded = load(&fmt, &written, "a.txt");
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nWorld");
        assert_close(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_malformed(&fmt, "no cue", "a.txt");
    }
}
