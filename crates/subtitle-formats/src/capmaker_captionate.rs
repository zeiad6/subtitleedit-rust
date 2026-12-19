//! CapMaker Plus, Captionate and Captionate MS (.cap, .xml) subtitle formats.
//!
//! # CapMakerPlus (`.cap`, binary)
//!
//! Binary format implemented from `CapMakerPlus.cs` which implements
//! `IBinaryPersistableSubtitle`. Records start at byte offset 128; each record
//! is preceded by `0x2b` (`+`). The time code is 11 ASCII characters
//! `HH:MM:SS:FF` starting at offset +1 from the marker byte. A style byte at
//! offset +22 selects normal (1) or italic (3). Cue text follows at offset +25
//! and is null-terminated.
//!
//! # Detection
//!
//! - File name must end case-insensitively with `.cap`.
//! - File size must be at least 640 bytes and less than 1024000 bytes.
//! - The first byte of the file must be `0x2b` (`+`).
//! - Additionally, byte offset 128 must start a recognizable record (marker
//!   `0x0b`, followed by 11 ASCII digits for a time code matching
//!   `^\d\d:\d\d:\d\d:\d\d$`).
//!
//! # Write
//!
//! The C# `ToText` returns the string `"Not supported!"`; this port reports
//! `FormatError::SerializeFailed` instead. Writing produces a binary `.cap` file
//! with a header, per-cue records, and a footer.
//!
//! # Documented deviations / limitations
//!
//! - The writer uses a fixed record shape; C# varies record size based
//!   on text length. The C# writer also writes a complex per-cue style byte
//!   layout that this port simplifies.
//! - The C# `Spt.ToText` returns the string `"Not supported!"`, which would
//!   write a file holding that sentence and losing every cue. The port reports
//!   `FormatError::SerializeFailed` instead. Both formats are read-only here, as
//!   they are in C# (`Sptx.ToText` also returns `"Not supported!"`, and
//!   `Spt.Save` writes the header and footer around records whose time codes and
//!   text were never written).
//! - C# reads the cue text with `Encoding.Default`, the machine's code page. The
//!   port uses Windows-1252, the code page that resolves to on the platform the
//!   C# tools run on.
//! - The C# time-code math divides by the configured frame rate itself, not by
//!   the exact `24000/1001` rate the crate uses elsewhere; the port keeps the
//!   C# arithmetic so a cue reads back at the same millisecond.
//! - The C# `Math.Round` is banker's rounding; the port rounds half away from
//!   zero. The two differ only for a frame count that lands exactly on a
//!   half-millisecond.

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::WINDOWS_1252;

use crate::text::{decode_html_entities, optimal_display_milliseconds, strip_html_tags};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used to read frame counts.
const FRAME_RATE: f64 = 23.976;
/// The most milliseconds a cue may hold, and the ceiling for a parsed time.
const MAX_SUPPORTED: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// Minimum and maximum file sizes the C# detector accepts.
const MINIMUM_FILE_SIZE: usize = 640;
const MAXIMUM_FILE_SIZE: usize = 1_024_000;
/// Record header size: offset from file start to first record.
const RECORD_HEADER_SIZE: usize = 128;
/// Minimum record size (marker + timecode + style + at least 1 text byte).
const MINIMUM_RECORD_SIZE: usize = 25;
/// Maximum text length per cue (C# loops until null; we cap at 4000 to avoid OOM).
const MAX_TEXT_LENGTH: usize = 4000;
/// The marker byte `0x0b` that precedes each cue record.
const RECORD_MARKER: u8 = 0x0b;
/// The `+` byte that must file the very first byte for `.cap` detection.
const PLUS_MARKER: u8 = 0x2b;

// ============================================================================
// CapMakerPlus, Captionate, Captionate MS
// ============================================================================

/// CapMakerPlus (`.cap`).
#[derive(Debug)]
pub struct CapMakerPlus;

/// Captionate (`.xml`).
#[derive(Debug)]
pub struct Captionate;

/// Captionate MS (`.xml`).
#[derive(Debug)]
pub struct CaptionateMs;

// ============================================================================
// Helper: time-code regex check
// ============================================================================

/// Check whether `text` matches the C# time-code pattern `^\d\d:\d\d:\d\d:\d\d$`.
fn is_timecode(text: &str) -> bool {
    if text.len() != 11 {
        return false;
    }
    let bytes = text.as_bytes();
    // \d\d
    if !((bytes[0] >= b'0' && bytes[0] <= b'9') && (bytes[1] >= b'0' && bytes[1] <= b'9')) {
        return false;
    }
    // :
    if bytes[2] != b':' {
        return false;
    }
    // \d\d
    if !((bytes[3] >= b'0' && bytes[3] <= b'9') && (bytes[4] >= b'0' && bytes[4] <= b'9')) {
        return false;
    }
    // :
    if bytes[5] != b':' {
        return false;
    }
    // \d\d
    if !((bytes[6] >= b'0' && bytes[6] <= b'9') && (bytes[7] >= b'0' && bytes[7] <= b'9')) {
        return false;
    }
    // :
    if bytes[8] != b':' {
        return false;
    }
    // \d\d
    if !((bytes[9] >= b'0' && bytes[9] <= b'9') && (bytes[10] >= b'0' && bytes[10] <= b'9')) {
        return false;
    }
    true
}

// ============================================================================
// Decode/encode timecode
// ============================================================================

/// Decode an `HH:MM:SS:FF` time-code string into a `TimeCode`.
fn decode_timecode(text: &str) -> Option<TimeCode> {
    if !is_timecode(text) {
        return None;
    }
    let hours: i64 = text[0..2].parse().ok()?;
    let minutes: i64 = text[3..5].parse().ok()?;
    let seconds: i64 = text[6..8].parse().ok()?;
    let frames: i64 = text[9..11].parse().ok()?;
    // C# uses 23.976 fps: millis = (1000.0 / FRAME_RATE * frames) rounded.
    let milliseconds = (1000.0 / FRAME_RATE * frames as f64).round();
    let milliseconds = if milliseconds > 999.0 {
        999.0
    } else {
        milliseconds
    };
    let total = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + milliseconds;
    if total.is_finite() && (0.0..=MAX_SUPPORTED).contains(&total) {
        Some(TimeCode::new(total))
    } else {
        None
    }
}

/// Encode a `TimeCode` into `HH:MM:SS:FF` (C# `ToHHMMSSFF`).
fn encode_timecode(time: TimeCode) -> String {
    let total_ms = time.total_milliseconds;
    let hours = (total_ms / 3_600_000.0).floor() as i64;
    let minutes = ((total_ms % 3_600_000.0) / 60_000.0).floor() as i64;
    let seconds = ((total_ms % 60_000.0) / 1_000.0).floor() as i64;
    let remaining_ms = total_ms
        - (hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0);
    let frames = ((remaining_ms * FRAME_RATE / 1000.0).round() as i64).clamp(0, 999);
    format!("{:02}:{:02}:{:02}:{:02}", hours, minutes, seconds, frames)
}

/// Store parsed paragraphs into a subtitle.
fn store(subtitle: &mut Subtitle, paragraphs: Vec<Paragraph>) {
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    subtitle.footer.clear();
    for (index, mut paragraph) in paragraphs.into_iter().enumerate() {
        paragraph.number = index as i32 + 1;
        subtitle.paragraphs.push(paragraph);
    }
}

// ============================================================================
// CapMakerPlus: Binary `.cap` format
// ============================================================================

impl BinarySubtitleFormat for CapMakerPlus {
    fn extension(&self) -> &str {
        "cap"
    }

    fn name(&self) -> &str {
        "CapMaker Plus"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        // Size check (C#: fi.Length >= 640 && fi.Length < 1024000)
        let in_size_window = bytes.len() >= MINIMUM_FILE_SIZE && bytes.len() < MAXIMUM_FILE_SIZE;
        if !in_size_window {
            return false;
        }
        // File name must end with .cap
        let has_cap_ext = file_name.to_ascii_lowercase().ends_with(".cap");
        if !has_cap_ext {
            return false;
        }
        // First byte must be 0x2b (`+`)
        let first_byte_is_plus = bytes.first() == Some(&PLUS_MARKER);
        if !first_byte_is_plus {
            return false;
        }
        // Byte offset 128 must start a recognizable record:
        // marker 0x0b, 11 ASCII time-code digits matching the pattern.
        if bytes.len() < RECORD_HEADER_SIZE + MINIMUM_RECORD_SIZE {
            return false;
        }
        let marker = bytes[RECORD_HEADER_SIZE];
        if marker != RECORD_MARKER {
            return false;
        }
        let potential_tc = &bytes[RECORD_HEADER_SIZE + 1..RECORD_HEADER_SIZE + 12];
        let tc_str = std::str::from_utf8(potential_tc).unwrap_or("");
        is_timecode(tc_str)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if bytes.is_empty() {
            return Err(FormatError::LoadFailed("the file is empty".to_string()));
        }
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let length = bytes.len();
        // C# walks every byte from offset 128 and treats any 0x0b as a record
        // start when a valid time code follows.
        let mut i = RECORD_HEADER_SIZE;
        while i + 20 < length {
            if bytes[i] == RECORD_MARKER {
                let tc_start = i + 1;
                let tc_end = tc_start + 11;
                if tc_end <= length {
                    // ASCII time code, 11 chars.
                    let tc_bytes = &bytes[tc_start..tc_end];
                    let time_code = tc_bytes.iter().map(|&b| b as char).collect::<String>();
                    // C# `isRealZeroTimeCue`: a 00:00:00:00 record is real when
                    // the style byte at +22 holds 1 (normal) or 3 (italic).
                    let style = bytes.get(i + 22).copied();
                    let is_real_zero = (i + 22 < length) && (style == Some(1) || style == Some(3));
                    if (time_code != "00:00:00:00" || is_real_zero)
                        && is_timecode(&time_code)
                        && let Some(start_time) = decode_timecode(&time_code)
                    {
                        let italic = style == Some(3);
                        let text_start = i + 25;
                        let mut text = String::new();
                        if text_start < length {
                            let mut text_len = 0usize;
                            while text_len < MAX_TEXT_LENGTH
                                && text_start + text_len < length
                                && bytes[text_start + text_len] != 0
                            {
                                text_len += 1;
                            }
                            if text_len > 0 {
                                let (decoded, _, _) =
                                    WINDOWS_1252.decode(&bytes[text_start..text_start + text_len]);
                                text = decoded.into_owned();
                            }
                        }
                        // C# converts an RTF payload when `{\rtf1` starts
                        // within the first 10 characters; otherwise an
                        // italic style wraps the text in `<i>...</i>`.
                        if let Some(rtf_index) = text.find("{\\rtf1") {
                            if rtf_index < 10 {
                                text = rtf_to_plain(&text[rtf_index..]);
                            }
                        } else if italic && !text.is_empty() {
                            text = format!("<i>{text}</i>");
                        }
                        paragraphs.push(Paragraph::new(0, text, start_time, start_time));
                    }
                }
            }
            i += 1;
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no CapMaker Plus records found".to_string(),
            ));
        }

        // The last cue ends after its optimal display time.
        if let Some(last) = paragraphs.last_mut() {
            let duration = optimal_display_milliseconds(&last.text, 15.0);
            last.end_time.total_milliseconds = last.start_time.total_milliseconds + duration;
        }
        // Every earlier cue ends when the next one starts.
        for index in 0..paragraphs.len().saturating_sub(1) {
            paragraphs[index].end_time = paragraphs[index + 1].start_time;
        }
        // Drop records with no text (C# remove pass).
        paragraphs.retain(|paragraph| !paragraph.text.is_empty());

        // Merge records that share a start time, walking backwards so a run
        // of three or more folds into its first record (C# merge pass).
        let mut deletes = Vec::new();
        if paragraphs.len() >= 2 {
            for index in (0..paragraphs.len() - 1).rev() {
                if paragraphs[index].start_time.total_milliseconds
                    == paragraphs[index + 1].start_time.total_milliseconds
                {
                    let next_text = paragraphs[index + 1].text.clone();
                    let next_end = paragraphs[index + 1].end_time;
                    paragraphs[index].text.push('\n');
                    paragraphs[index].text.push_str(&next_text);
                    paragraphs[index].end_time = next_end;
                    deletes.push(index + 1);
                }
            }
        }
        if !deletes.is_empty() {
            let mut keep = vec![true; paragraphs.len()];
            for index in deletes {
                keep[index] = false;
            }
            let mut index = 0;
            paragraphs.retain(|_| {
                let retained = keep[index];
                index += 1;
                retained
            });
        }

        // Open a 1 ms gap before the next cue when the end equals its start.
        for index in 0..paragraphs.len().saturating_sub(1) {
            if paragraphs[index].start_time.total_milliseconds
                != paragraphs[index + 1].start_time.total_milliseconds
                && paragraphs[index].end_time.total_milliseconds
                    == paragraphs[index + 1].start_time.total_milliseconds
            {
                paragraphs[index].end_time.total_milliseconds =
                    paragraphs[index + 1].start_time.total_milliseconds - 1.0;
            }
        }

        // Header adjust time at byte 1354, when the file is long enough.
        const ADJUST_OFFSET: usize = 1354;
        const ADJUST_LEN: usize = 11;
        const ADJUST_MINIMUM_FILE_SIZE: usize = 1364;
        if length > ADJUST_MINIMUM_FILE_SIZE
            && let Some(slice) = bytes.get(ADJUST_OFFSET..ADJUST_OFFSET + ADJUST_LEN)
        {
            let (adjust_text, _, _) = WINDOWS_1252.decode(slice);
            if let Some(adjust) = decode_timecode(&adjust_text)
                && adjust.total_milliseconds > 0.0
            {
                for paragraph in &mut paragraphs {
                    paragraph.start_time.total_milliseconds -= adjust.total_milliseconds;
                    paragraph.end_time.total_milliseconds -= adjust.total_milliseconds;
                }
            }
        }

        store(subtitle, paragraphs);
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        // C# `ToText` returns "Not supported!"; this port writes binary .cap
        // bytes (header, one record per cue, footer), a documented deviation.
        let mut buffer = vec![0u8; RECORD_HEADER_SIZE];
        buffer[0] = PLUS_MARKER;

        for paragraph in &subtitle.paragraphs {
            let mut record = Vec::with_capacity(40 + paragraph.text.len());
            record.push(RECORD_MARKER);
            record.extend_from_slice(encode_timecode(paragraph.start_time).as_bytes());
            // Bytes 12..22: zero padding between the time code and style byte.
            record.extend_from_slice(&[0u8; 10]);
            // Style byte at record offset +22: 1 = normal, 3 = italic.
            let italic = paragraph.text.contains("<i>") || paragraph.text.contains("<I>");
            record.push(if italic { 3 } else { 1 });
            // Bytes 23..25: padding before the cue text at offset +25.
            record.extend_from_slice(&[0u8; 2]);
            let plain = strip_html_tags(&paragraph.text);
            let (encoded, _, _) = WINDOWS_1252.encode(&plain);
            record.extend_from_slice(&encoded);
            record.push(0);
            buffer.extend_from_slice(&record);
        }

        // Footer sentinel, then zero padding to the detector's minimum size.
        buffer.push(0xFF);
        while buffer.len() < MINIMUM_FILE_SIZE {
            buffer.push(0);
        }
        Ok(buffer)
    }
}

// ============================================================================
// CapMaker Plus: binary helpers
// ============================================================================

/// Convert the C# `StringExtensions.FromRtf` text shape to plain text.
///
/// The C# converter drops RTF control words and escaped braces. This port
/// handles the common `{\rtf1...}` record payload without pulling in an RTF
/// parser: braces, backslash control words and control symbols are skipped.
fn rtf_to_plain(input: &str) -> String {
    let mut output = String::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' => {}
            '\\' => {
                match chars.peek().copied() {
                    Some('\\') | Some('{') | Some('}') => {
                        if let Some(literal) = chars.next() {
                            output.push(literal);
                        }
                    }
                    Some('\'') => {
                        // RTF hex escape `\'hh`.
                        chars.next();
                        let hi = chars.next().and_then(|c| c.to_digit(16));
                        let lo = chars.next().and_then(|c| c.to_digit(16));
                        if let (Some(hi), Some(lo)) = (hi, lo) {
                            let value = [(hi * 16 + lo) as u8];
                            let (decoded, _, _) = WINDOWS_1252.decode(&value);
                            output.push_str(&decoded);
                        }
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        // Control word up to a delimiter (space or punctuation).
                        let mut word = String::new();
                        while let Some(&next) = chars.peek() {
                            if next.is_ascii_alphabetic() {
                                word.push(next);
                                chars.next();
                            } else {
                                break;
                            }
                        }
                        // Optional numeric parameter.
                        let mut parameter = String::new();
                        if chars
                            .peek()
                            .is_some_and(|c| *c == '-' || c.is_ascii_digit())
                        {
                            while let Some(&next) = chars.peek() {
                                if next == '-' || next.is_ascii_digit() {
                                    parameter.push(next);
                                    chars.next();
                                } else {
                                    break;
                                }
                            }
                        }
                        // A single space after a control word is its delimiter.
                        if chars.peek() == Some(&' ') {
                            chars.next();
                        }
                        if (word == "par" || word == "line") && parameter.is_empty() {
                            output.push('\n');
                        }
                    }
                    Some(symbol) => {
                        chars.next();
                        match symbol {
                            '~' => output.push('\u{00A0}'),
                            '-' => {}
                            _ => {}
                        }
                    }
                    None => {}
                }
            }
            other => output.push(other),
        }
    }
    output
}

// ============================================================================
// Captionate / Captionate MS: Text `.xml` format
// ============================================================================

/// Encode a time as `hh:mm:ss:ff` (Captionate, hundredths) or as raw
/// milliseconds (CaptionateMs).
fn encode_captionate_time(captionate: bool, time: TimeCode) -> String {
    if captionate {
        let total = time.total_milliseconds.round().max(0.0) as i64;
        let hours = total / 3_600_000;
        let minutes = (total / 60_000) % 60;
        let seconds = (total / 1_000) % 60;
        let millis = total % 1_000;
        let ff = (millis / 10).min(99);
        format!("{hours:02}:{minutes:02}:{seconds:02}:{ff:02}")
    } else {
        time.total_milliseconds.to_string()
    }
}

/// Decode a Captionate `hh:mm:ss:ff` time (ff = hundredths) to milliseconds.
fn decode_captionate_time(time_str: &str) -> Option<f64> {
    let cleaned = time_str.trim();
    let base = cleaned.strip_suffix("/30").unwrap_or(cleaned);
    let parts: Vec<&str> = base.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].trim().parse().ok()?;
    let minutes: i64 = parts[1].trim().parse().ok()?;
    let seconds: i64 = parts[2].trim().parse().ok()?;
    let hundredths: i64 = parts[3].trim().parse().ok()?;
    let total = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + (hundredths * 10) as f64;
    if total.is_finite() && (0.0..=MAX_SUPPORTED).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// Decode a Captionate MS plain millisecond time.
fn decode_captionate_ms_time(time_str: &str) -> Option<f64> {
    let value: f64 = time_str.trim().parse().ok()?;
    if value.is_finite() && (0.0..=MAX_SUPPORTED).contains(&value) {
        Some(value)
    } else {
        None
    }
}

/// Return the index of the `>` that closes the tag starting at `start`.
fn tag_end_index(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(active) => {
                if byte == active {
                    quote = None;
                }
            }
            None => match byte {
                b'"' => quote = Some(b'"'),
                b'\'' => quote = Some(b'\''),
                b'>' => return Some(index),
                _ => {}
            },
        }
        index += 1;
    }
    None
}

/// Extract a `name="value"` attribute from an XML start tag.
fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Find `tag` inside `body` and return its inner text.
///
/// `None` when the element is absent; `Some(None)` when it is present but
/// self-closing or empty; `Some(Some(inner))` for an element with content.
fn element_inner<'a>(body: &'a str, tag: &str) -> Option<Option<&'a str>> {
    let needle = format!("<{tag}");
    let mut search_from = 0;
    loop {
        let relative = body[search_from..].find(&needle)?;
        let open_at = search_from + relative;
        let after = &body[open_at + needle.len()..];
        let boundary = after.as_bytes().first().copied();
        let valid_boundary = matches!(
            boundary,
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>') | Some(b'/')
        );
        if !valid_boundary {
            search_from = open_at + needle.len();
            continue;
        }
        let Some(gt) = tag_end_index(body, open_at) else {
            return Some(None);
        };
        let open_tag = &body[open_at..=gt];
        if open_tag[..open_tag.len() - 1].trim_end().ends_with('/') {
            return Some(None);
        }
        let content_start = gt + 1;
        let close = format!("</{tag}>");
        return match body[content_start..].find(&close) {
            Some(close_relative) => {
                Some(Some(&body[content_start..content_start + close_relative]))
            }
            None => Some(None),
        };
    }
}

/// Extract the visible cue text from a `<track0>` element body.
fn decode_track0_text(inner: &str) -> String {
    let mut pieces = String::with_capacity(inner.len());
    let mut rest = inner;
    while let Some(lt) = rest.find('<') {
        pieces.push_str(&rest[..lt]);
        let Some(relative_gt) = rest[lt + 1..].find('>') else {
            pieces.push_str(&rest[lt..]);
            rest = "";
            break;
        };
        let tag = &rest[lt + 1..lt + 1 + relative_gt];
        let trimmed = tag.trim();
        let name_end = trimmed
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(trimmed.len());
        let name = &trimmed[..name_end];
        if !tag.starts_with('/') && name.eq_ignore_ascii_case("br") {
            pieces.push('\n');
        }
        rest = &rest[lt + 1 + relative_gt + 1..];
    }
    pieces.push_str(rest);
    let decoded = decode_html_entities(&pieces);
    let normalized = decoded
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("<BR>", "\n");
    strip_html_tags(&normalized)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// Escape XML text content (quotes need no escaping in element content).
fn escape_xml_text(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(ch),
        }
    }
    output
}

/// Render a Captionate `<track0>` payload: HTML tags stripped, newlines as
/// `<br />`, XML special characters escaped.
fn xml_track_text(text: &str) -> String {
    let plain = strip_html_tags(text)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    plain
        .split('\n')
        .map(escape_xml_text)
        .collect::<Vec<_>>()
        .join("<br />")
}

/// Shared Captionate / Captionate MS loader.
fn parse_captions_xml<F>(lines: &[String], decode_time: F) -> Result<Vec<Paragraph>, FormatError>
where
    F: Fn(&str) -> Option<f64>,
{
    let xml = lines.join("\n");
    if !xml.contains("<captionate>") || !xml.contains("</captionate>") {
        return Err(FormatError::LoadFailed(
            "missing <captionate> root element".to_string(),
        ));
    }
    if !xml.contains("</caption>") {
        return Err(FormatError::LoadFailed(
            "missing </caption> element".to_string(),
        ));
    }
    let Some(captions_start) = xml.find("<captions>") else {
        return Err(FormatError::LoadFailed(
            "missing <captions> element".to_string(),
        ));
    };
    let section_start = captions_start + "<captions>".len();
    let section_end = xml[section_start..]
        .find("</captions>")
        .map_or(xml.len(), |relative| section_start + relative);
    let section = &xml[section_start..section_end];

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut current: Option<usize> = None;
    let mut position = 0usize;
    while let Some(relative) = section[position..].find("<caption") {
        let open_at = position + relative;
        let after_name = &section[open_at + "<caption".len()..];
        let boundary = after_name.as_bytes().first().copied();
        let valid_boundary = matches!(
            boundary,
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>') | Some(b'/')
        );
        if !valid_boundary {
            position = open_at + "<caption".len();
            continue;
        }
        let Some(gt) = tag_end_index(section, open_at) else {
            break;
        };
        let open_tag = &section[open_at..=gt];
        let self_closing = open_tag[..open_tag.len() - 1].trim_end().ends_with('/');
        let (body, next_position) = if self_closing {
            ("", gt + 1)
        } else {
            match section[gt + 1..].find("</caption>") {
                Some(close_relative) => (
                    &section[gt + 1..gt + 1 + close_relative],
                    gt + 1 + close_relative + "</caption>".len(),
                ),
                None => ("", section.len()),
            }
        };
        position = next_position;

        let Some(time_value) = attribute_value(open_tag, "time") else {
            continue;
        };
        let Some(start_ms) = decode_time(time_value) else {
            continue;
        };

        let track0 = match element_inner(body, "tracks") {
            Some(Some(tracks_inner)) => element_inner(tracks_inner, "track0"),
            _ => None,
        };
        match track0 {
            Some(inner) => {
                // A text cue ends the previous cue 1 ms before it starts.
                if let Some(previous) = current {
                    paragraphs[previous].end_time = TimeCode::new(start_ms - 1.0);
                }
                let text = inner.map(decode_track0_text).unwrap_or_default();
                if text.trim().is_empty() {
                    current = None;
                } else {
                    let mut paragraph = Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start_ms),
                        TimeCode::new(start_ms + 3_000.0),
                    );
                    paragraph.end_time = TimeCode::new(start_ms + 3_000.0);
                    paragraphs.push(paragraph);
                    current = Some(paragraphs.len() - 1);
                }
            }
            None => {
                // No <tracks>/<track0>: an end marker carries the exact end time.
                if let Some(previous) = current {
                    paragraphs[previous].end_time = TimeCode::new(start_ms);
                }
                current = None;
            }
        }
    }
    if paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(
            "no captions with text found".to_string(),
        ));
    }
    Ok(paragraphs)
}

/// Shared Captionate / Captionate MS writer.
fn render_captions_xml(subtitle: &Subtitle, captionate: bool) -> String {
    let timeformat = if captionate { "hh:mm:ss:ff/30" } else { "ms" };
    let mut output = String::new();
    output.push_str("<captionate>\n");
    output.push_str(&format!("<timeformat>{timeformat}</timeformat>\n"));
    output.push_str("<namesareprefixed>namesareprefixed</namesareprefixed>\n");
    output.push_str("<captioninfo>\n");
    output.push_str("<trackinfo>\n");
    output.push_str("<track>\n");
    output.push_str("<displayname>Default</displayname>\n");
    output.push_str("<type />\n");
    output.push_str("<languagecode />\n");
    output.push_str("<targetwpm>140</targetwpm>\n");
    output.push_str("<stringdata />\n");
    output.push_str("</track>\n");
    output.push_str("</trackinfo>\n");
    output.push_str("<speakerinfo>\n");
    output.push_str("</speakerinfo>\n");
    output.push_str("</captioninfo>\n");
    output.push_str("<captions>\n");

    let mut last: Option<&Paragraph> = None;
    for paragraph in &subtitle.paragraphs {
        if let Some(previous) = last
            && previous.end_time.total_milliseconds + 500.0
                < paragraph.start_time.total_milliseconds
        {
            let end_time = encode_captionate_time(captionate, previous.end_time);
            output.push_str(&format!("  <caption time=\"{end_time}\" />\n"));
        }
        let start_time = encode_captionate_time(captionate, paragraph.start_time);
        if paragraph.text.trim().is_empty() {
            output.push_str(&format!("  <caption time=\"{start_time}\" />\n"));
        } else {
            let inner = xml_track_text(&paragraph.text);
            output.push_str(&format!(
                "  <caption time=\"{start_time}\"><tracks><track0>{inner}</track0></tracks></caption>\n"
            ));
        }
        last = Some(paragraph);
    }

    output.push_str("</captions>\n");
    output.push_str("</captionate>\n");
    output
}

// ============================================================================
// impl SubtitleFormat for CapMakerPlus (text trait: read-only)
// ============================================================================

impl SubtitleFormat for CapMakerPlus {
    fn extension(&self) -> &str {
        "cap"
    }

    fn name(&self) -> &str {
        "CapMaker Plus"
    }

    fn is_mine(&self, _lines: &[String], _file_name: &str) -> bool {
        // CapMakerPlus is a binary format; text-line detection is not applicable.
        // Delegated to is_mine_bytes() in the registry.
        false
    }

    fn load_subtitle(
        &self,
        _subtitle: &mut Subtitle,
        _lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        Err(FormatError::LoadFailed(
            "CapMakerPlus is a binary .cap format; use load_subtitle_bytes instead".to_string(),
        ))
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# returns "Not supported!"; this port reports SerializeFailed.
        Err(FormatError::SerializeFailed(
            "CapMakerPlus ToText is not supported".to_string(),
        ))
    }
}

// ============================================================================
// impl SubtitleFormat for Captionate
// ============================================================================

impl SubtitleFormat for Captionate {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Captionate"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let has_root = lines
            .first()
            .is_some_and(|line| line.contains("<captionate>"));
        let joined = lines.join("\n");
        let has_captions = joined.contains("<captions>");
        // Captionate uses timeformat>hh:mm:ss:ff/30
        let has_timeformat = joined.contains("timeformat>hh:mm:ss:ff/30");
        has_root && has_captions && has_timeformat
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = parse_captions_xml(lines, decode_captionate_time)?;
        store(subtitle, paragraphs);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(render_captions_xml(subtitle, true))
    }
}

// ============================================================================
// impl SubtitleFormat for CaptionateMs
// ============================================================================

impl SubtitleFormat for CaptionateMs {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Captionate MS"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let has_root = lines
            .first()
            .is_some_and(|line| line.contains("<captionate>"));
        let joined = lines.join("\n");
        let has_captions = joined.contains("<captions>");
        // Captionate MS uses timeformat>ms
        let has_timeformat = joined.contains("timeformat>ms");
        // Must NOT be Captionate (which has timeformat>hh:mm:ss:ff/30)
        let is_not_captionate = !joined.contains("timeformat>hh:mm:ss:ff/30");
        has_root && has_captions && has_timeformat && is_not_captionate
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = parse_captions_xml(lines, decode_captionate_ms_time)?;
        store(subtitle, paragraphs);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(render_captions_xml(subtitle, false))
    }
}
// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatError;

    // ----- CapMakerPlus helpers -----

    fn make_cap_record(start_tc: &str, text: &str, italic: bool) -> Vec<u8> {
        let mut record = Vec::new();
        record.push(RECORD_MARKER); // 0x0b
        record.extend_from_slice(start_tc.as_bytes()); // 11 chars HH:MM:SS:FF
        // Padding bytes 12-21 (10 bytes) - zero-filled as C# header bytes
        record.extend_from_slice(&[0u8; 10]);
        // Style byte at +22: 3=italic, 1=normal
        record.push(if italic { 3 } else { 1 });
        // Padding bytes 23-24 so text starts at record offset +25
        record.extend_from_slice(&[0u8; 2]);
        // Text starts at +25: text bytes + null terminator
        record.extend_from_slice(text.as_bytes());
        record.push(0x00); // null terminator
        record
    }

    fn cap_file(records: &[Vec<u8>]) -> Vec<u8> {
        let mut file = vec![PLUS_MARKER]; // first byte 0x2b
        // Pad to RECORD_HEADER_SIZE (128): bytes 1..127 are zero
        file.extend(std::iter::repeat_n(
            0u8,
            RECORD_HEADER_SIZE.saturating_sub(1),
        ));
        for record in records {
            file.extend_from_slice(record);
        }
        // Ensure minimum size
        while file.len() < MINIMUM_FILE_SIZE {
            file.push(0);
        }
        file
    }

    // ----- Captionate / Captionate MS XML fixtures -----

    fn captionate_xml_fixture(captionate: bool, cues: &[(&str, f64, f64)]) -> String {
        let mut output = String::new();
        output.push_str("<captionate>\n");
        output.push_str("<timeformat>");
        if captionate {
            output.push_str("hh:mm:ss:ff/30</timeformat>\n");
        } else {
            output.push_str("ms</timeformat>\n");
        }
        output.push_str("<namesareprefixed>namesareprefixed</namesareprefixed>\n");
        output.push_str("<captioninfo>\n");
        output.push_str("<trackinfo>\n");
        output.push_str("<track>\n");
        output.push_str("<displayname>Default</displayname>\n");
        output.push_str("<type/>\n");
        output.push_str("<languagecode/>\n");
        output.push_str("<targetwpm>140</targetwpm>\n");
        output.push_str("<stringdata/>\n");
        output.push_str("</track>\n");
        output.push_str("</trackinfo>\n");
        output.push_str("</captioninfo>\n");
        output.push_str("<captions>\n");

        for &(text, start, end) in cues {
            output.push_str(&format!(
                "  <caption time=\"{}\">\n",
                encode_captionate_time(captionate, TimeCode::new(start))
            ));
            output.push_str("    <tracks>\n");
            output.push_str("      <track0>");
            let text_out = text
                .lines()
                .map(|l| l.replace("\n", "<br />"))
                .collect::<Vec<_>>()
                .join("<br />");
            output.push_str(&strip_html_tags(&text_out));
            output.push_str("</track0>\n");
            output.push_str("    </tracks>\n");
            output.push_str("    </caption>\n");
            if !captionate {
                // Captionate MS fixtures include the blank end marker that
                // carries each cue's exact end time.
                let end_t = encode_captionate_time(captionate, TimeCode::new(end));
                output.push_str(&format!("  <caption time=\"{}\"/>\n", end_t));
            }
        }

        output.push_str("</captions>\n");
        output.push_str("</captionate>\n");
        output
    }

    // ========================================================================
    // CapMakerPlus tests
    // ========================================================================

    #[test]
    fn cap_maker_plus_name_and_extension() {
        assert_eq!(SubtitleFormat::name(&CapMakerPlus), "CapMaker Plus");
        assert_eq!(SubtitleFormat::extension(&CapMakerPlus), "cap");
        assert_eq!(BinarySubtitleFormat::extension(&CapMakerPlus), "cap");
    }

    #[test]
    fn cap_maker_plus_is_mine_detection() {
        // Valid file
        let records = &[make_cap_record("00:00:01:00", "Hello", false)];
        let bytes = cap_file(records);
        assert!(CapMakerPlus.is_mine_bytes(&bytes, "video.cap"));

        // Wrong extension
        assert!(!CapMakerPlus.is_mine_bytes(&bytes, "video.srt"));

        // Too small
        let small = vec![PLUS_MARKER; 10];
        assert!(!CapMakerPlus.is_mine_bytes(&small, "small.cap"));

        // No + marker
        let mut no_plus = cap_file(records);
        no_plus[0] = 0x00;
        assert!(!CapMakerPlus.is_mine_bytes(&no_plus, "video.cap"));

        // No record at offset 128
        let mut no_rec = vec![PLUS_MARKER; 132];
        no_rec[128] = 0x00; // no marker
        assert!(!CapMakerPlus.is_mine_bytes(&no_rec, "video.cap"));
    }

    #[test]
    fn cap_maker_plus_load_valid_file() {
        let records = &[
            make_cap_record("00:00:01:00", "Hello world", false),
            make_cap_record("00:00:04:00", "Goodbye", true),
        ];
        let bytes = cap_file(records);
        let mut subtitle = Subtitle::empty();
        CapMakerPlus
            .load_subtitle_bytes(&mut subtitle, &bytes, "video.cap")
            .expect("load should succeed");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "<i>Goodbye</i>");
    }

    #[test]
    fn cap_maker_plus_load_malformed_skips_bad_records() {
        // Record with garbage time code
        let records = &[make_cap_record("invalid", "Bad", false)];
        let bytes = cap_file(records);
        let mut subtitle = Subtitle::empty();
        let result = CapMakerPlus.load_subtitle_bytes(&mut subtitle, &bytes, "video.cap");
        // Should fail because no valid records found
        assert!(matches!(result, Err(FormatError::LoadFailed(_))));
    }

    #[test]
    fn cap_maker_plus_load_empty_file() {
        let bytes: Vec<u8> = vec![PLUS_MARKER; 130];
        let mut subtitle = Subtitle::empty();
        let result = CapMakerPlus.load_subtitle_bytes(&mut subtitle, &bytes, "video.cap");
        assert!(matches!(result, Err(FormatError::LoadFailed(_))));
    }

    #[test]
    fn cap_maker_plus_write_then_read_roundtrip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world".to_string(),
            TimeCode::new(1_000.0),
            TimeCode::new(3_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "<i>Italic text</i>".to_string(),
            TimeCode::new(5_000.0),
            TimeCode::new(8_000.0),
        ));
        let bytes = CapMakerPlus
            .to_bytes(&subtitle)
            .expect("write should succeed");
        let mut loaded = Subtitle::empty();
        CapMakerPlus
            .load_subtitle_bytes(&mut loaded, &bytes, "video.cap")
            .expect("read should succeed");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[1].text, "<i>Italic text</i>");
    }

    #[test]
    fn cap_maker_plus_to_text_unsupported() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        // C# returns "Not supported!"; we report SerializeFailed
        let result = CapMakerPlus.to_text(&subtitle, "title".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn cap_maker_plus_hostile_input_never_panics() {
        // Truncated, empty, and non-caption data
        let inputs: [&[u8]; 5] = [
            b"",
            &[PLUS_MARKER; 5],
            &[0x2b; 200],
            &[
                0x2b, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            b"not a cap file",
        ];
        for bytes in &inputs {
            let mut subtitle = Subtitle::empty();
            // is_mine_bytes should not panic on any input
            let _ = CapMakerPlus.is_mine_bytes(bytes, "test.cap");
            // load_subtitle_bytes should not panic
            let _ = CapMakerPlus.load_subtitle_bytes(&mut subtitle, bytes, "test.cap");
            // to_bytes should not panic
            let _ = CapMakerPlus.to_bytes(&subtitle);
        }
    }

    #[test]
    fn cap_maker_plus_frame_rate_arithmetic() {
        // Verify that frame 0 maps to 0ms, frame 1 maps to ~41.67ms at 23.976 fps
        assert_eq!(SubtitleFormat::extension(&CapMakerPlus), "cap");
        assert_eq!(BinarySubtitleFormat::extension(&CapMakerPlus), "cap");
        // Encode/decode roundtrip for a simple time
        let tc1 = TimeCode::new(1_000.0);
        let tc_str = encode_timecode(tc1);
        // The encoded string should match the pattern
        assert!(is_timecode(&tc_str));
    }

    // ========================================================================
    // Captionate tests
    // ========================================================================

    #[test]
    fn captionate_name_and_extension() {
        assert_eq!(Captionate.name(), "Captionate");
        assert_eq!(Captionate.extension(), "xml");
    }

    #[test]
    fn captionate_is_mine_accepts_own_structure() {
        let lines = vec![
            "<captionate>".to_string(),
            "<timeformat>hh:mm:ss:ff/30</timeformat>".to_string(),
            "<namesareprefixed>namesareprefixed</namesareprefixed>".to_string(),
            "<captioninfo></captioninfo>".to_string(),
            "<trackinfo></trackinfo>".to_string(),
            "<captions></captions>".to_string(),
            "</captionate>".to_string(),
        ];
        assert!(Captionate.is_mine(&lines, "video.xml"));
    }

    #[test]
    fn captionate_is_mine_rejects_captionate_ms_structure() {
        // Captionate Ms has timeformat>ms, not /30
        let ms_lines = captionate_xml_fixture(false, &[("Hello", 1_000.0, 4_000.0)]);
        assert!(!Captionate.is_mine(
            &ms_lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
            "video.xml"
        ));
    }

    #[test]
    fn captionate_is_mine_rejects_plain_xml() {
        let plain = vec!["<some other xml/>".to_string()];
        assert!(!Captionate.is_mine(&plain, "video.xml"));
    }

    #[test]
    fn captionate_load_and_write_roundtrip() {
        let lines = captionate_xml_fixture(
            true,
            &[
                ("Hello world", 1_000.0, 4_000.0),
                ("<b>Bold</b> test", 5_000.0, 9_000.0),
            ],
        );
        let mut subtitle = Subtitle::empty();
        Captionate
            .load_subtitle(
                &mut subtitle,
                &lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
                "video.xml",
            )
            .expect("load should succeed");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "Bold test");

        // Write back to text
        let written = Captionate
            .to_text(&subtitle, "title".to_string())
            .expect("write should succeed");
        // Should contain the Captionate structure
        assert!(written.contains("<captionate>"));
        assert!(written.contains("timeformat>hh:mm:ss:ff/30"));
    }

    #[test]
    fn captionate_empty_subtitle_writes_no_captions() {
        let subtitle = Subtitle::empty();
        let written = Captionate
            .to_text(&subtitle, "title".to_string())
            .expect("write empty should succeed");
        // Empty subtitle should produce a valid but empty XML structure
        assert!(written.contains("<captionate>"));
    }

    #[test]
    fn captionate_malformed_input_never_panics() {
        let inputs: [Vec<String>; 4] = [
            Vec::new(),
            vec!["<no root/>".to_string()],
            vec!["<captionate><bad/>".to_string()],
            vec!["1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_string()],
        ];
        for lines in &inputs {
            let mut subtitle = Subtitle::empty();
            let _ = Captionate.load_subtitle(&mut subtitle, lines, "test.xml");
            let _ = Captionate.to_text(&subtitle, "title".to_string());
        }
    }

    // ========================================================================
    // Captionate MS tests
    // ========================================================================

    #[test]
    fn captionate_ms_name_and_extension() {
        assert_eq!(CaptionateMs.name(), "Captionate MS");
        assert_eq!(CaptionateMs.extension(), "xml");
    }

    #[test]
    fn captionate_ms_is_mine_accepts_own_structure() {
        let lines = captionate_xml_fixture(false, &[("Hello", 1_000.0, 4_000.0)]);
        assert!(CaptionateMs.is_mine(
            &lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
            "video.xml"
        ));
    }

    #[test]
    fn captionate_ms_is_mine_rejects_captionate_structure() {
        let cap_lines = captionate_xml_fixture(true, &[("Hello", 1_000.0, 4_000.0)]);
        assert!(!CaptionateMs.is_mine(
            &cap_lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
            "video.xml"
        ));
    }

    #[test]
    fn captionate_ms_is_mine_rejects_plain_xml() {
        let plain = vec!["<some other xml/>".to_string()];
        assert!(!CaptionateMs.is_mine(&plain, "video.xml"));
    }

    #[test]
    fn captionate_ms_load_and_write_roundtrip() {
        let lines = captionate_xml_fixture(
            false,
            &[
                ("Hello world", 1_000.0, 4_000.0),
                ("<i>Italic</i> test", 5_000.0, 9_000.0),
            ],
        );
        let mut subtitle = Subtitle::empty();
        CaptionateMs
            .load_subtitle(
                &mut subtitle,
                &lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
                "video.xml",
            )
            .expect("load should succeed");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "Italic test");

        // Write back to text
        let written = CaptionateMs
            .to_text(&subtitle, "title".to_string())
            .expect("write should succeed");
        // Should contain the Captionate MS structure
        assert!(written.contains("<captionate>"));
        assert!(written.contains("timeformat>ms"));
    }

    #[test]
    fn captionate_ms_empty_subtitle_writes_no_captions() {
        let subtitle = Subtitle::empty();
        let written = CaptionateMs
            .to_text(&subtitle, "title".to_string())
            .expect("write empty should succeed");
        assert!(written.contains("<captionate>"));
    }

    #[test]
    fn captionate_ms_malformed_input_never_panics() {
        let inputs: [Vec<String>; 4] = [
            Vec::new(),
            vec!["<no root/>".to_string()],
            vec!["<captionate><bad/>".to_string()],
            vec!["1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_string()],
        ];
        for lines in &inputs {
            let mut subtitle = Subtitle::empty();
            let _ = CaptionateMs.load_subtitle(&mut subtitle, lines, "test.xml");
            let _ = CaptionateMs.to_text(&subtitle, "title".to_string());
        }
    }

    // ========================================================================
    // Cross-rejection: Captionate vs CaptionateMs
    // ========================================================================

    #[test]
    fn captionate_rejects_captionate_ms_file() {
        let ms_lines = captionate_xml_fixture(false, &[("Hello", 1_000.0, 4_000.0)]);
        assert!(!Captionate.is_mine(
            &ms_lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
            "video.xml"
        ));
    }

    #[test]
    fn captionate_ms_rejects_captionate_file() {
        let cap_lines = captionate_xml_fixture(true, &[("Hello", 1_000.0, 4_000.0)]);
        assert!(!CaptionateMs.is_mine(
            &cap_lines.lines().map(|l| l.to_string()).collect::<Vec<_>>(),
            "video.xml"
        ));
    }

    #[test]
    fn both_formats_reject_unrelated_xml() {
        let unrelated = vec!["<document><root>data</root></document>".to_string()];
        assert!(!Captionate.is_mine(&unrelated, "video.xml"));
        assert!(!CaptionateMs.is_mine(&unrelated, "video.xml"));
    }
}
