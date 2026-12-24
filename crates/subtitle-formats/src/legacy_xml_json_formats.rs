//! Wave 15 format pack A — legacy XML/JSON subtitle formats.
//!
//! Ported from the C# reference files in
//! `/root/Downloads/Subtitle/src/libse/SubtitleFormats/`:
//! - `ESubXf.cs` (`.xml`, "ESUB-XF")
//! - `Ayato.cs` (`.aya`, "Ayato", binary)
//! - `Chk.cs` (`.chk`, "CHK", binary)
//! - `FLVCoreCuePoints.cs` (`.xml`, "FLVCoreCuePoints")
//! - `NkhCuePoints.cs` (`.xml`, "NkhCuePoints")
//! - `VocapiaSplit.cs` (`.xml`, "Vocapia Split")
//! - `VideoIndexerJson.cs` (`.json`, "Video Indexer Transcript")
//! - `TranscriptiveJson.cs` (`.json`, "Transcriptive Json", load-only)
//! - `WistiaJson.cs` (`.json`, "Wistia json")
//! - `PodcastIndexer.cs` (`.json`, "PodcastIndexer")
//! - `Gremots.cs` (`.gst`, "Gremots json")
//! - `TwentyThreeJsonEmbedWebSrt.cs` (`.json`, "TwentyThree json embed srt")
//!
//! `Ayato` and `Chk` are binary formats: they are registered in
//! `BinaryFormatRegistry::all()` and re-exported under `binary_formats`;
//! the other ten are text formats registered in `FormatRegistry::all()`.
//! `TranscriptiveJson` is load-only in C# (`ToText` throws
//! `NotImplementedException`), so its writer returns
//! [`FormatError::SerializeFailed`]. `Chk.ToText` returns the literal
//! "Not implemented!" in C#, so its binary writer refuses the same way.
//!
//! # Documented differences from the C# implementation
//!
//! - Writers emit `\n` line endings (crate convention) where C# used
//!   `Environment.NewLine` or `XmlWriter`'s indent newlines, and the XML
//!   writers hand-format indentation instead of `XmlWriter`'s; element and
//!   attribute order and content match the C# writers.
//! - JSON is parsed with a strict dependency-free parser (copied in spirit
//!   from `transcript_formats`). C#'s `SeJsonParser` is a lenient character
//!   scan: it tolerates malformed documents and non-JSON escapes such as
//!   `\x41`. Documents it would have read are refused here with
//!   [`FormatError::LoadFailed`] when the format's own guard matched.
//!   Lookups emulate the document-order first-match of the C# getters over
//!   the parsed tree; shapes the real files do not use (a tag named `text`
//!   inside a nested object shadowing the cue text, and similar) can
//!   therefore resolve differently.
//! - Numeric tag fields that C# reads as raw text and parses with
//!   `NumberStyles.AllowDecimalPoint` (no sign, no exponent) are read from
//!   the parsed value: a JSON number is formatted first and then put
//!   through the same decimal-point-only check, so `-1` still fails but an
//!   exponent-form number (`1e3`) is accepted where C# would skip the cue.
//! - XML is read with a small crate-local tag scanner (the crate has no XML
//!   parser dependency), not `XmlDocument`: namespace prefixes are matched
//!   by local name, entities are decoded with the crate's HTML-entity
//!   helper, comments/CDATA get no special treatment, and "direct child"
//!   selections (`SegmentList/SpeechSegment`, `hregion/line`,
//!   `subtitlelist/subtitle`, `Parameters/Parameter`) are approximated by
//!   scanning the parent element's content. A document whose container
//!   element is unterminated is refused with [`FormatError::LoadFailed`];
//!   individual cues with missing attributes or unparseable times are
//!   skipped, mirroring the C# per-paragraph `catch` blocks. The C#
//!   `_errorCount` bookkeeping has no counterpart in the Rust trait.
//! - `ESubXf.ToText` language detection (`LanguageAutoDetect` plus
//!   `CultureInfo`) is not reproduced: the writer emits the C# fallback
//!   `language="eng" langname="English"`.
//! - `ESubXf`'s nearest-colour lookup parses `#RRGGBB`, `#RRGGBBAA`,
//!   `rgb(...)`/`rgba(...)` and a subset of the HTML colour names
//!   `ColorTranslator.FromHtml` knows; an unparseable colour resolves to
//!   white, as the C# helper's own catch-all does.
//! - `VocapiaSplit.ToText` copies a present `<SpeakerList>` inner XML slice
//!   from `Subtitle.Header` verbatim; C# re-serializes the parsed nodes.
//! - Frame-based time codes use the C# defaults the crate carries
//!   everywhere: frame rate 23.976 (exact NTSC clock for conversions),
//!   `NewEmptyDefaultMs` 2000 (`NkhCuePoints`), 24 ms minimum gap and
//!   15 characters/second optimal duration (`FLVCoreCuePoints`).
//! - `NkhCuePoints.ToText` writes the `FLVCoreCuePoints` shape (a C# quirk
//!   replicated here), which its own loader — reading
//!   `<cuepoints><cuepoint time="…"><subtitle>…` documents — cannot read
//!   back; `FLVCoreCuePoints` reads that output instead.
//! - `Chk` text is decoded with a CP850 table (bytes < 0x80 keep their
//!   ASCII/control meaning) and `W16` segments with Big5 via `encoding_rs`,
//!   matching the C# code pages 850 and 950. Truncated trailing blocks
//!   stop the scan instead of throwing as the C# index arithmetic would.
//! - `Ayato` binary writing matches the C# `Save` stream byte layout;
//!   its length byte wraps modulo 256 exactly as the C# `(byte)` cast does.

use std::collections::VecDeque;

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{format_min_digits, milliseconds_to_frames_max_frame_rate, time_parts};
use crate::markup::{attribute, find_tag_end};
use crate::scc_html::fix_invalid_italic_tags;
use crate::srt::Srt;
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, decode_html_entities, frames_to_milliseconds_at,
    frames_to_milliseconds_max_999_at, optimal_display_milliseconds, remove_ssa_tags, split_lines,
    strip_html_tags,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// The C# `Configuration.Settings.General.NewEmptyDefaultMs` default.
const NEW_EMPTY_DEFAULT_MS: f64 = 2000.0;
/// The C# `Configuration.Settings.General.MinimumMillisecondsBetweenLines` default.
const MINIMUM_MS_BETWEEN_LINES: f64 = 24.0;
/// The C# `Configuration.Settings.General.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CHARACTERS_PER_SECOND: f64 = 15.0;

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// The C# `SubtitleFormat.ConcatLines`: lines joined with no separator.
fn concat_lines(lines: &[String]) -> String {
    lines.concat()
}

/// The C# `SubtitleFormat.JoinLines`: lines joined with the newline.
fn join_lines(lines: &[String]) -> String {
    lines.join(NEWLINE)
}

// ---------------------------------------------------------------------------
// Shared number / JSON-text helpers (style of `transcript_formats`)
// ---------------------------------------------------------------------------

/// The C# invariant-culture `double.ToString()` for a millisecond/second field.
fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    value.to_string()
}

/// `double.TryParse(..., NumberStyles.AllowDecimalPoint, InvariantCulture)`:
/// digits with at most one `.`, no sign, no exponent. The raw tag text the
/// C# scanner hands over is already trimmed of surrounding layout
/// whitespace, so the port trims first.
fn parse_allow_decimal_point(text: &str) -> Option<f64> {
    let text = text.trim();
    let mut dot_count = 0;
    let mut digit_count = 0;
    for c in text.chars() {
        if c == '.' {
            dot_count += 1;
            if dot_count > 1 {
                return None;
            }
        } else if c.is_ascii_digit() {
            digit_count += 1;
        } else {
            return None;
        }
    }
    if digit_count == 0 {
        return None;
    }
    let normalized = if let Some(rest) = text.strip_prefix('.') {
        format!("0.{rest}")
    } else if text.ends_with('.') {
        format!("{text}0")
    } else {
        text.to_string()
    };
    normalized.parse::<f64>().ok()
}

/// An `int.Parse` on trimmed tag text (32-bit result kept in an `i64`).
fn parse_i32(text: &str) -> Option<i64> {
    text.trim().parse::<i32>().map(i64::from).ok()
}

/// The C# `Json.DecodeJsonText`, run on an already-decoded string.
fn decode_json_text(input: &str) -> String {
    let replaced = input
        .replace("<br />", NEWLINE)
        .replace("<br>", NEWLINE)
        .replace("<br/>", NEWLINE)
        .replace("\\r\\n", NEWLINE)
        .replace("\\n", NEWLINE);
    split_lines(&replaced).join(NEWLINE)
}

/// The C# `Json.EncodeJsonText(text, newLineCharacter)`.
fn encode_json_text_with(input: &str, new_line_character: &str) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len());
    for c in normalized.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str(new_line_character),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            c if c < ' ' => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// The C# `Json.EncodeJsonText` with its default `<br />` placeholder.
fn encode_json_text(input: &str) -> String {
    encode_json_text_with(input, "<br />")
}

// ---------------------------------------------------------------------------
// Minimal strict JSON model (documented divergence above)
// ---------------------------------------------------------------------------

const MAX_JSON_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn parse(text: &str) -> Option<Json> {
        let mut parser = JsonParser {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        };
        parser.skip_whitespace();
        let value = parser.parse_value(0)?;
        parser.skip_whitespace();
        (parser.pos == parser.bytes.len()).then_some(value)
    }

    /// Direct members of an object; empty for anything else.
    fn members(&self) -> &[(String, Json)] {
        match self {
            Json::Object(entries) => entries,
            _ => &[],
        }
    }

    /// Direct member `key` of an object.
    fn direct(&self, key: &str) -> Option<&Json> {
        self.members()
            .iter()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, value)| value)
    }

    /// Elements of an array; empty for anything else.
    fn elements(&self) -> &[Json] {
        match self {
            Json::Array(items) => items,
            _ => &[],
        }
    }

    /// First value stored under `name` in document order (the C#
    /// `SeJsonParser` scan order): a key on an entry wins before the same
    /// key nested inside that entry's value is considered.
    fn lookup(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => {
                for (key, value) in entries {
                    if key == name {
                        return Some(value);
                    }
                    if let Some(found) = value.lookup(name) {
                        return Some(found);
                    }
                }
                None
            }
            Json::Array(items) => items.iter().find_map(|value| value.lookup(name)),
            _ => None,
        }
    }

    /// The `GetFirstObject` result for `name`: the string or raw number text
    /// of the first string/number value under it in document order, an
    /// empty string for anything else.
    fn tag_text(&self, name: &str) -> String {
        match self.lookup(name) {
            Some(Json::String(text)) => text.clone(),
            Some(Json::Number(number)) => format_number(*number),
            Some(_) => String::new(),
            None => String::new(),
        }
    }

    /// The first array stored under `name` in document order, if any.
    fn lookup_array(&self, name: &str) -> Option<&[Json]> {
        match self.lookup(name) {
            Some(Json::Array(items)) => Some(items),
            _ => None,
        }
    }
}

/// The `Dictionary<string, object>` value rendering `TranscriptiveJson`
/// uses (`Value.ToString()`): a string as written, a number invariant, a
/// boolean capitalised.
fn dictionary_value_to_string(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Number(number) => format_number(*number),
        Json::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Json::Null => String::new(),
        Json::Array(_) | Json::Object(_) => String::new(),
    }
}

/// Seconds field as the C# readers parse it: the raw tag text through
/// `AllowDecimalPoint`.
fn json_seconds(value: &Json) -> Option<f64> {
    let raw = match value {
        Json::String(text) => text.clone(),
        Json::Number(number) => format_number(*number),
        _ => return None,
    };
    parse_allow_decimal_point(&raw)
}

struct JsonParser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn skip_whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        self.skip_whitespace();
        match self.peek()? {
            b'{' => self.parse_object(depth),
            b'[' => self.parse_array(depth),
            b'"' => self.parse_string().map(Json::String),
            b't' => self.parse_literal("true", Json::Bool(true)),
            b'f' => self.parse_literal("false", Json::Bool(false)),
            b'n' => self.parse_literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn parse_literal(&mut self, literal: &str, value: Json) -> Option<Json> {
        if self.text[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Some(value)
        } else {
            None
        }
    }

    fn parse_object(&mut self, depth: usize) -> Option<Json> {
        self.pos += 1; // '{'
        self.skip_whitespace();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(Json::Object(entries));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return None;
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let value = self.parse_value(depth + 1)?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(Json::Object(entries));
                }
                _ => return None,
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Option<Json> {
        self.pos += 1; // '['
        self.skip_whitespace();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(Json::Array(items));
        }
        loop {
            items.push(self.parse_value(depth + 1)?);
            self.skip_whitespace();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(Json::Array(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        let mut segment_start = self.pos;
        loop {
            let byte = *self.bytes.get(self.pos)?;
            match byte {
                b'"' => {
                    out.push_str(&self.text[segment_start..self.pos]);
                    self.pos += 1;
                    return Some(out);
                }
                b'\\' => {
                    out.push_str(&self.text[segment_start..self.pos]);
                    self.pos += 1;
                    let escape = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return None;
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return None;
                                }
                                let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(combined)?);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return None;
                            } else {
                                out.push(char::from_u32(code)?);
                            }
                        }
                        _ => return None,
                    }
                    segment_start = self.pos;
                }
                byte if byte < 0x20 => return None,
                _ => self.pos += 1,
            }
        }
    }

    fn parse_hex4(&mut self) -> Option<u32> {
        let slice = self.text.get(self.pos..self.pos + 4)?;
        if !slice.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(slice, 16).ok()?;
        self.pos += 4;
        Some(value)
    }

    fn parse_number(&mut self) -> Option<Json> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return None;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let fraction_start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == fraction_start {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exponent_start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exponent_start {
                return None;
            }
        }
        let value: f64 = self.text[start..self.pos].parse().ok()?;
        value.is_finite().then_some(Json::Number(value))
    }
}

// ---------------------------------------------------------------------------
// Small XML scanner helpers
// ---------------------------------------------------------------------------

fn escape_xml_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            c if c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => output.push(c),
        }
    }
    output
}

fn escape_xml_attribute(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            '\r' => output.push_str("&#13;"),
            '\n' => output.push_str("&#10;"),
            '&' | '<' | '>' => output.push_str(&escape_xml_text(&character.to_string())),
            c if c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => output.push(c),
        }
    }
    output
}

/// The local name of a tag slice `<name …>`: any `prefix:` is dropped.
fn tag_local_name(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut end = 1;
    while end < bytes.len()
        && !bytes[end].is_ascii_whitespace()
        && bytes[end] != b'>'
        && bytes[end] != b'/'
    {
        end += 1;
    }
    let full = &tag[1..end];
    match full.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => full.to_string(),
    }
}

/// Whether the tag slice is self-closing (`<name/>` or `<name />`).
fn tag_is_self_closing(tag: &str) -> bool {
    tag.trim_end_matches('>').trim_end().ends_with('/')
}

/// Find the next opening tag whose local name is `local`, at or after `pos`.
/// Returns `(tag_start, tag_end)`; `None` when no such tag — or a candidate
/// tag is unterminated — remains.
fn find_open_tag(xml: &str, pos: usize, local: &str) -> Option<(usize, usize)> {
    let bytes = xml.as_bytes();
    let mut cursor = pos;
    while let Some(found) = bytes[cursor..].iter().position(|&byte| byte == b'<') {
        let start = cursor + found;
        match bytes.get(start + 1) {
            Some(&first) if first.is_ascii_alphabetic() || first == b'_' => {}
            _ => {
                cursor = start + 1;
                continue;
            }
        }
        let tag_end = find_tag_end(xml, start)?;
        if tag_local_name(&xml[start..=tag_end]) == local {
            return Some((start, tag_end));
        }
        cursor = tag_end + 1;
    }
    None
}

/// One element's content range inside its parent slice.
struct Element {
    /// Byte index of the opening `<`.
    start: usize,
    /// Byte index of the opening tag's `>`.
    tag_end: usize,
    /// Content start (just past the opening tag).
    inner_start: usize,
    /// Content end (the closing tag's `<`, or the opening tag end + 1 when
    /// self-closing).
    inner_end: usize,
}

impl Element {
    fn tag<'a>(&self, xml: &'a str) -> &'a str {
        &xml[self.start..=self.tag_end]
    }

    fn inner<'a>(&self, xml: &'a str) -> &'a str {
        xml.get(self.inner_start..self.inner_end).unwrap_or("")
    }

    fn attribute(&self, xml: &str, name: &str) -> Option<String> {
        attribute(self.tag(xml), name).map(decode_html_entities)
    }
}

/// The content of the element whose opening tag ends at `tag_end`, with
/// nested same-name elements balanced. `None` when the closing tag never
/// comes (malformed input for this scanner).
fn element_content(
    xml: &str,
    start: usize,
    tag_end: usize,
    local: &str,
) -> Option<(usize, usize, usize)> {
    if tag_is_self_closing(&xml[start..=tag_end]) {
        return Some((tag_end + 1, tag_end + 1, tag_end + 1));
    }
    let bytes = xml.as_bytes();
    let mut depth = 1usize;
    let mut cursor = tag_end + 1;
    while let Some(found) = bytes[cursor..].iter().position(|&byte| byte == b'<') {
        let at = cursor + found;
        let close_end = if bytes.get(at + 1) == Some(&b'/') {
            let end = find_tag_end(xml, at)?;
            if tag_local_name(&xml[at + 1..=end]) == local {
                depth -= 1;
                if depth == 0 {
                    return Some((tag_end + 1, at, end + 1));
                }
            }
            Some(end)
        } else if matches!(bytes.get(at + 1), Some(&first) if first.is_ascii_alphabetic() || first == b'_')
        {
            let end = find_tag_end(xml, at)?;
            if tag_local_name(&xml[at..=end]) == local && !tag_is_self_closing(&xml[at..=end]) {
                depth += 1;
            }
            Some(end)
        } else {
            None
        };
        cursor = close_end.map_or(at + 1, |end| end + 1);
    }
    None
}

/// The next element named `local` at or after `pos`, within `xml`.
fn next_element(xml: &str, pos: usize, local: &str) -> Option<Element> {
    let (start, tag_end) = find_open_tag(xml, pos, local)?;
    let (inner_start, inner_end, _) = element_content(xml, start, tag_end, local)?;
    Some(Element {
        start,
        tag_end,
        inner_start,
        inner_end,
    })
}

/// All elements named `local` inside `range`, in document order. Elements
/// nested inside a matched element are not listed separately (the search
/// resumes after the matched element), which matches how the format
/// readers walk direct-child lists in practice. `None` signals an
/// unterminated container tag.
fn child_elements(
    xml: &str,
    range_start: usize,
    range_end: usize,
    local: &str,
) -> Option<Vec<Element>> {
    let mut out = Vec::new();
    let mut cursor = range_start;
    while cursor < range_end {
        let Some((start, tag_end)) = find_open_tag(xml, cursor, local) else {
            break;
        };
        if start >= range_end {
            break;
        }
        let (inner_start, inner_end, after) = element_content(xml, start, tag_end, local)?;
        out.push(Element {
            start,
            tag_end,
            inner_start,
            inner_end,
        });
        cursor = after.max(tag_end + 1);
    }
    Some(out)
}

/// `XmlNode.InnerText` over a slice: tags removed, text concatenated,
/// entities decoded.
fn inner_text(slice: &str) -> String {
    let bytes = slice.as_bytes();
    let mut out = String::with_capacity(slice.len());
    let mut cursor = 0usize;
    while cursor < slice.len() {
        match bytes[cursor..].iter().position(|&byte| byte == b'<') {
            Some(found) => {
                let at = cursor + found;
                out.push_str(&slice[cursor..at]);
                match find_tag_end(slice, at) {
                    Some(end) => cursor = end + 1,
                    None => {
                        out.push_str(&slice[at..]);
                        cursor = slice.len();
                    }
                }
            }
            None => {
                out.push_str(&slice[cursor..]);
                break;
            }
        }
    }
    decode_html_entities(&out)
}

/// The inner text of the first direct element named `local` inside
/// `content`, if present.
fn child_inner_text(
    xml: &str,
    content_start: usize,
    content_end: usize,
    local: &str,
) -> Option<String> {
    let element = next_element_range(xml, content_start, content_end, local)?;
    Some(inner_text(element.inner(xml)))
}

/// [`next_element`] bounded to a content range.
fn next_element_range(
    xml: &str,
    range_start: usize,
    range_end: usize,
    local: &str,
) -> Option<Element> {
    let (start, tag_end) = find_open_tag(xml, range_start, local)?;
    if start >= range_end {
        return None;
    }
    let (inner_start, inner_end, _) = element_content(xml, start, tag_end, local)?;
    Some(Element {
        start,
        tag_end,
        inner_start,
        inner_end: inner_end.min(range_end),
    })
}

// ---------------------------------------------------------------------------
// Time helpers
// ---------------------------------------------------------------------------

/// The C# `TimeCode.ToHHMMSSFF` at the default frame rate (the logic is the
/// one `csv_family` documents; the helper itself is private there).
fn to_hhmmssff(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames =
        (milliseconds as f64 / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round_ties_even();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        format!(
            "{}:{}:{}:00",
            format_min_digits(total_seconds / 3600, 2),
            format_min_digits((total_seconds / 60) % 60, 2),
            format_min_digits(total_seconds % 60, 2),
        )
    } else {
        let frame_component = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        format!(
            "{}:{}:{}:{}",
            format_min_digits(hours, 2),
            format_min_digits(minutes, 2),
            format_min_digits(seconds, 2),
            format_min_digits(frame_component, 2),
        )
    }
}

/// The C# `TimeCode.ToString(false)` with the decimal comma already turned
/// into a dot (`VideoIndexerJson` writer): `hh:mm:ss.mmm`.
fn format_hhmmss_millis(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    format!(
        "{}:{}:{}.{}",
        format_min_digits(hours, 2),
        format_min_digits(minutes, 2),
        format_min_digits(seconds, 2),
        format_min_digits(milliseconds, 3),
    )
}

/// The exact frame rate `GetFrameForCalculation` uses for the NTSC rates.
fn exact_frame_rate(frame_rate: f64) -> f64 {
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

/// The C# `SubtitleFormat.MillisecondsToFrames` at the default rate.
fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(DEFAULT_FRAME_RATE))).round() as i64
}

/// Seconds formatted like the C# `"0.0##"` pattern (`VocapiaSplit`): rounded
/// to three decimal digits, trailing zeros dropped but one kept.
fn format_seconds_pattern(milliseconds: f64) -> String {
    let seconds = milliseconds / TimeCode::BASE_UNIT;
    if !seconds.is_finite() {
        return "0.0".to_string();
    }
    let rounded = (seconds * 1000.0).round() / 1000.0;
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') && text.contains('.') {
        text.pop();
    }
    if text.ends_with('.') {
        text.push('0');
    }
    if text == "-0.0" {
        text = "0.0".to_string();
    }
    text
}

/// The C# `HtmlUtil.RemoveHtmlTags` common-tag behaviour used by
/// `VocapiaSplit` (no SSA tag removal) and, after SSA removal, by `Ayato`:
/// only the i/b/u/font tags (exact forms), `<box>`/`</box>`, `<v …>`/`</v>`
/// and `<c.…>`/`</c>` are stripped; any other `<` stays literal, which is
/// what lets the `<s/>` line-break marker survive the Vocapia writer.
fn remove_common_html_tags(input: &str) -> String {
    if input.chars().count() < 3 {
        return input.to_string();
    }
    let lowered = input.to_ascii_lowercase();
    let mut text = input.replace("<box>", "").replace("</box>", "").to_string();
    // `<v …>` and `<v.…>` opener removal, then `</v>`.
    loop {
        let lowered_now = text.to_ascii_lowercase();
        let starts: Vec<usize> = ["<v ", "<v."]
            .iter()
            .filter_map(|needle| {
                lowered_now.find(needle).or_else(|| {
                    if needle.contains(' ') {
                        lowered_now.find("<v.")
                    } else {
                        lowered_now.find("<v ")
                    }
                })
            })
            .collect();
        let _ = starts;
        let mut removed = false;
        let lowered_now = text.to_ascii_lowercase();
        for needle in ["<v ", "<v."] {
            if let Some(at) = lowered_now.find(needle) {
                if let Some(end) = text[at..].find('>') {
                    text.replace_range(at..=at + end, "");
                    removed = true;
                }
                break;
            }
        }
        if !removed {
            break;
        }
    }
    text = text.replace("</v>", "");
    // `<c.…>` opener removal, then `</c>`.
    loop {
        let lowered_now = text.to_ascii_lowercase();
        let Some(at) = lowered_now.find("<c.") else {
            break;
        };
        let Some(end) = text[at..].find('>') else {
            break;
        };
        text.replace_range(at..=at + end, "");
    }
    text = text.replace("</c>", "");
    let _ = lowered;

    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if bytes[cursor] != b'<' {
            let next = text[cursor..]
                .char_indices()
                .nth(1)
                .map_or(text.len(), |(index, _)| cursor + index);
            out.push_str(&text[cursor..next]);
            cursor = next;
            continue;
        }
        let rest_lower = &text[cursor..].to_ascii_lowercase();
        let mut strip_len: Option<usize> = None;
        for candidate in [
            "</font>", "< /font>", "</ font>", "<i>", "</i>", "<b>", "</b>", "<u>", "</u>", "<i/>",
            "<b/>", "<u/>",
        ] {
            if rest_lower.starts_with(candidate) {
                strip_len = Some(candidate.len());
                break;
            }
        }
        if strip_len.is_none()
            && rest_lower.starts_with("<font")
            && let Some(end) = text[cursor..].find('>')
        {
            strip_len = Some(end + 1);
        }
        match strip_len {
            Some(length) => cursor += length,
            None => {
                out.push('<');
                cursor += 1;
            }
        }
    }
    out
}

// ===========================================================================
// ESubXf - .xml "ESUB-XF"
// ===========================================================================

/// ESUB-XF (`.xml`) — "ESUB-XF".
///
/// An `urn:esub-xf` document: `<subtitlelist>` holds `<subtitle>` cues with
/// `display`/`clear` SMPTE frame time codes (or millisecond `timebase`),
/// each holding an `<hregion>` of `<line>` elements that either carry plain
/// text or `<span>` runs with `italic`/`bold`/`underline`/`textcolor`
/// attributes. Read/write; see the module docs for the language-detection
/// and colour-name divergences.
#[derive(Debug)]
pub struct ESubXf;

const ESUB_PALETTE: [(&str, (u8, u8, u8)); 8] = [
    ("white", (0xFF, 0xFF, 0xFF)),
    ("green", (0x72, 0xFD, 0x59)),
    ("cyan", (0x91, 0xFF, 0xFF)),
    ("purple", (0xF5, 0x5F, 0xF5)),
    ("red", (0xFF, 0x2D, 0x34)),
    ("blue", (0x45, 0x45, 0xFF)),
    ("yellow", (0xE8, 0xE8, 0x58)),
    ("violet", (0x85, 0x05, 0xFD)),
];

/// Parse an HTML colour to RGB the way `ESubXf.GetAllowedColor` needs it:
/// `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)` / `rgba(r,g,b,a)` and a subset of
/// the named colours.
fn parse_html_color(value: &str) -> Option<(u8, u8, u8)> {
    let text = value.trim();
    let lower = text.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('#') {
        if rest.len() == 6 || rest.len() == 8 {
            let red = u8::from_str_radix(&rest[0..2], 16).ok()?;
            let green = u8::from_str_radix(&rest[2..4], 16).ok()?;
            let blue = u8::from_str_radix(&rest[4..6], 16).ok()?;
            return Some((red, green, blue));
        }
        return None;
    }
    for prefix in ["rgba(", "rgb("] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let body = rest.trim_end_matches(')');
            let parts: Vec<&str> = body.split(',').collect();
            if parts.len() < 3 {
                return None;
            }
            let red = parts[0].trim().parse::<u8>().ok()?;
            let green = parts[1].trim().parse::<u8>().ok()?;
            let blue = parts[2].trim().parse::<u8>().ok()?;
            return Some((red, green, blue));
        }
    }
    named_html_color(&lower)
}

/// A subset of the CSS/HTML colour names (the basic sixteen plus common
/// extended names), as `ColorTranslator.FromHtml` would resolve them.
fn named_html_color(name: &str) -> Option<(u8, u8, u8)> {
    Some(match name {
        "black" => (0, 0, 0),
        "silver" => (0xC0, 0xC0, 0xC0),
        "gray" | "grey" => (0x80, 0x80, 0x80),
        "white" => (255, 255, 255),
        "maroon" => (0x80, 0, 0),
        "red" => (255, 0, 0),
        "purple" => (0x80, 0, 0x80),
        "fuchsia" | "magenta" => (255, 0, 255),
        "green" => (0, 0x80, 0),
        "lime" => (0, 255, 0),
        "olive" => (0x80, 0x80, 0),
        "yellow" => (255, 255, 0),
        "navy" => (0, 0, 0x80),
        "blue" => (0, 0, 255),
        "teal" => (0, 0x80, 0x80),
        "aqua" | "cyan" => (0, 255, 255),
        "orange" => (255, 0xA5, 0),
        "pink" => (255, 0xC0, 0xCB),
        "brown" => (0xA5, 0x2A, 0x2A),
        "gold" => (255, 0xD7, 0),
        "violet" => (0xEE, 0x82, 0xEE),
        "lightblue" => (0xAD, 0xD8, 0xE6),
        "lightgreen" => (0x90, 0xEE, 0x90),
        "darkred" => (0x8B, 0, 0),
        "darkblue" => (0, 0, 0x8B),
        "darkgreen" => (0, 0x64, 0),
        _ => return None,
    })
}

/// `ESubXf.GetAllowedColor`: a palette name passes through; anything else
/// snaps to the nearest palette colour by summed absolute channel
/// difference, and an unparseable colour resolves to white (the C#
/// `GetColorFromString` catch returns white rather than throwing).
fn esub_allowed_color(color: &str) -> String {
    if ESUB_PALETTE.iter().any(|(name, _)| *name == color) {
        return color.to_string();
    }
    let Some((red, green, blue)) = parse_html_color(color) else {
        return "white".to_string();
    };
    let mut best = "white";
    let mut best_diff = i32::MAX;
    for (name, (pr, pg, pb)) in ESUB_PALETTE {
        let diff = (i32::from(pr) - i32::from(red)).abs()
            + (i32::from(pg) - i32::from(green)).abs()
            + (i32::from(pb) - i32::from(blue)).abs();
        if diff < best_diff {
            best_diff = diff;
            best = name;
        }
    }
    best.to_string()
}

/// `ESubXf.GetColor`: the span's colour name, or nothing when absent,
/// `white`, or not a palette name.
fn esub_span_color(raw: Option<&str>) -> Option<&str> {
    let name = raw?;
    if name == "white" {
        return None;
    }
    ESUB_PALETTE
        .iter()
        .find(|(palette_name, _)| *palette_name == name)
        .map(|(palette_name, _)| *palette_name)
}

/// `ESubXf.GetTextWithStyle`: style tags wrapped inside-out in the C# order
/// (italic, then bold, then underline, then the font colour outermost).
fn esub_styled_text(
    text: &str,
    italic: bool,
    bold: bool,
    underline: bool,
    color: Option<&str>,
) -> String {
    let mut out = text.to_string();
    if italic {
        out = format!("<i>{out}</i>");
    }
    if bold {
        out = format!("<b>{out}</b>");
    }
    if underline {
        out = format!("<u>{out}</u>");
    }
    match color {
        Some(color) => format!("<font color=\"{color}\">{out}</font>"),
        None => out,
    }
}

/// One styled run gathered by the writer's span generator.
struct SpanRun {
    text: String,
    italic: bool,
    bold: bool,
    underline: bool,
    color: String,
}

fn flush_span(
    runs: &mut Vec<SpanRun>,
    current: &mut String,
    italic: bool,
    bold: bool,
    underline: bool,
    color: &str,
) {
    if current.is_empty() {
        return;
    }
    runs.push(SpanRun {
        text: std::mem::take(current),
        italic,
        bold,
        underline,
        color: color.to_string(),
    });
}

/// The C# `ESubXf.GenerateLineWithSpan` scan of one line (state carried
/// across lines by the caller): returns the runs for the line.
fn esub_line_spans(line: &str, state: &mut (bool, bool, bool, String)) -> Vec<SpanRun> {
    let (italic_on, bold_on, underline_on, current_color) = state;
    let mut runs = Vec::new();
    let mut current = String::new();
    let mut index = 0usize;
    while index < line.len() {
        let rest = &line[index..];
        let rest_lower_prefix = rest.to_ascii_lowercase();
        let check = |tag: &str| rest_lower_prefix.starts_with(tag);
        if check("<i>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *italic_on = true;
            index += 3;
        } else if check("</i>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *italic_on = false;
            index += 4;
        } else if check("<b>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *bold_on = true;
            index += 3;
        } else if check("</b>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *bold_on = false;
            index += 4;
        } else if check("<u>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *underline_on = true;
            index += 3;
        } else if check("</u>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *underline_on = false;
            index += 4;
        } else if check("<font ") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            *current_color = String::new();
            match rest.find('>') {
                Some(end) => {
                    let tag = &rest[..=end];
                    let tag_lower = tag.to_ascii_lowercase();
                    if let Some(color_start) = tag_lower.find(" color=")
                        && let Some(color_end) = tag[color_start + " color=".len() + 1..].find('"')
                    {
                        let absolute_end = color_start + " color=".len() + 1 + color_end;
                        let raw = &tag[color_start..absolute_end];
                        let raw = raw.strip_prefix(" color=").unwrap_or(raw);
                        *current_color = raw.trim_matches('"').trim_matches('\'').to_string();
                    }
                    index += end + 1;
                }
                None => break,
            }
        } else if check("</font>") {
            flush_span(
                &mut runs,
                &mut current,
                *italic_on,
                *bold_on,
                *underline_on,
                current_color,
            );
            current_color.clear();
            index += 7;
        } else {
            let ch = rest.chars().next().unwrap_or_default();
            current.push(ch);
            index += ch.len_utf8().max(1);
        }
    }
    flush_span(
        &mut runs,
        &mut current,
        *italic_on,
        *bold_on,
        *underline_on,
        current_color,
    );
    runs
}

/// `ESubXf.DecodeTimeCodeFrames`: SMPTE four-part frames, or raw
/// milliseconds when the timebase is `msec`.
fn esub_decode_time(timestamp: &str, smpte: bool, frame_rate: f64) -> Option<f64> {
    if smpte {
        let parts: Vec<&str> = timestamp
            .split(':')
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() != 4 {
            return None;
        }
        let hours: i64 = parts[0].trim().parse().ok()?;
        let minutes: i64 = parts[1].trim().parse().ok()?;
        let seconds: i64 = parts[2].trim().parse().ok()?;
        let frames: i64 = parts[3].trim().parse().ok()?;
        if parts.iter().all(|part| *part == "--") {
            return Some(TimeCode::MAX_TIME);
        }
        let base = ((hours * 60 + minutes) * 60 + seconds) * 1000;
        Some(base as f64 + frames_to_milliseconds_max_999_at(frames as f64, frame_rate))
    } else {
        timestamp.trim().parse::<i32>().map(f64::from).ok()
    }
}

impl SubtitleFormat for ESubXf {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "ESUB-XF"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        join_lines(lines).contains("<subtitlelist")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let xml = join_lines(lines);
        if !xml.contains("<subtitlelist") {
            return Ok(());
        }
        let list = next_element(&xml, 0, "subtitlelist").ok_or_else(|| {
            FormatError::LoadFailed("ESUB-XF subtitlelist element is unterminated".to_string())
        })?;
        subtitle.header = xml.clone();

        let mut frame_rate = DEFAULT_FRAME_RATE;
        let smpte = match find_open_tag(&xml, 0, "esub-xf") {
            Some((start, tag_end)) => {
                let root_tag = &xml[start..=tag_end];
                let timebase = attribute(root_tag, "timebase").unwrap_or("");
                if timebase != "msec"
                    && let Some(raw_rate) = attribute(root_tag, "framerate")
                    && let Ok(declared) = raw_rate.trim().parse::<f64>()
                    && (1.0..200.0).contains(&declared)
                    && declared.is_finite()
                {
                    frame_rate = declared;
                }
                timebase != "msec"
            }
            None => true,
        };

        let cues = child_elements(&xml, list.inner_start, list.inner_end, "subtitle").ok_or_else(
            || FormatError::LoadFailed("ESUB-XF subtitle element is unterminated".to_string()),
        )?;
        for cue in &cues {
            let (Some(start_raw), Some(end_raw)) =
                (cue.attribute(&xml, "display"), cue.attribute(&xml, "clear"))
            else {
                continue;
            };
            let (Some(start_ms), Some(end_ms)) = (
                esub_decode_time(&start_raw, smpte, frame_rate),
                esub_decode_time(&end_raw, smpte, frame_rate),
            ) else {
                continue;
            };
            let Some(hregion) = next_element_range(&xml, cue.inner_start, cue.inner_end, "hregion")
            else {
                continue;
            };
            let top_align = hregion.attribute(&xml, "vposition").as_deref() == Some("top");
            let line_elements =
                match child_elements(&xml, hregion.inner_start, hregion.inner_end, "line") {
                    Some(elements) => elements,
                    None => continue,
                };
            let mut text = String::new();
            for line_element in &line_elements {
                let spans = child_elements(
                    &xml,
                    line_element.inner_start,
                    line_element.inner_end,
                    "span",
                )
                .unwrap_or_default();
                if !spans.is_empty() {
                    // C# `SelectNodes` on the line: spans only, in order.
                    let mut first = true;
                    for span in &spans {
                        if !first {
                            text.push(' ');
                        }
                        let color_raw = span.attribute(&xml, "textcolor");
                        let styled = esub_styled_text(
                            &inner_text(span.inner(&xml)),
                            span.attribute(&xml, "italic").as_deref() == Some("on"),
                            span.attribute(&xml, "bold").as_deref() == Some("on"),
                            span.attribute(&xml, "underline").as_deref() == Some("on"),
                            esub_span_color(color_raw.as_deref()),
                        );
                        text.push_str(&styled);
                        first = false;
                    }
                    text.push('\n');
                } else {
                    text.push_str(&inner_text(line_element.inner(&xml)));
                    text.push('\n');
                }
            }
            let mut paragraph_text = fix_invalid_italic_tags(text.trim());
            if top_align {
                paragraph_text = format!("{{\\an8}}{paragraph_text}");
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                paragraph_text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(&format!(
            "<esub-xf xmlns=\"urn:esub-xf\" framerate=\"{}\" timebase=\"smpte\">\n",
            format_number(DEFAULT_FRAME_RATE)
        ));
        out.push_str(
            "  <subtitlelist language=\"eng\" langname=\"English\" type=\"translation\">\n",
        );

        for paragraph in &subtitle.paragraphs {
            out.push_str(&format!(
                "    <subtitle display=\"{}\" clear=\"{}\">\n",
                to_hhmmssff(&paragraph.start_time),
                to_hhmmssff(&paragraph.end_time)
            ));
            let top = paragraph.text.starts_with("{\\an7}")
                || paragraph.text.starts_with("{\\an8}")
                || paragraph.text.starts_with("{\\an9}");
            if top {
                out.push_str("      <hregion vposition=\"top\">");
            } else {
                out.push_str("      <hregion>");
            }
            let text = remove_ssa_tags(&paragraph.text, false, false);
            let needs_spans = text.to_ascii_lowercase().contains("<i>")
                || text.to_ascii_lowercase().contains("<b>")
                || text.to_ascii_lowercase().contains("<font");
            if needs_spans {
                let mut state = (false, false, false, String::new());
                for line in split_lines(&text) {
                    out.push_str("\n        <line>");
                    for run in esub_line_spans(&line, &mut state) {
                        out.push_str("<span");
                        if !run.color.is_empty() {
                            out.push_str(&format!(
                                " textcolor=\"{}\"",
                                escape_xml_attribute(&esub_allowed_color(&run.color))
                            ));
                        }
                        if run.italic {
                            out.push_str(" italic=\"on\"");
                        }
                        if run.bold {
                            out.push_str(" bold=\"on\"");
                        }
                        if run.underline {
                            out.push_str(" underline=\"on\"");
                        }
                        out.push('>');
                        out.push_str(&escape_xml_text(&run.text));
                        out.push_str("</span>");
                    }
                    out.push_str("</line>");
                }
                out.push('\n');
            } else {
                for line in split_lines(&text) {
                    out.push_str("\n        <line>");
                    out.push_str(&escape_xml_text(&line));
                    out.push_str("</line>");
                }
                out.push('\n');
            }
            out.push_str("      </hregion>\n");
            out.push_str("    </subtitle>\n");
        }

        out.push_str("  </subtitlelist>\n");
        out.push_str("</esub-xf>");
        Ok(out)
    }
}

// ===========================================================================
// FLVCoreCuePoints - .xml "FLVCoreCuePoints"
// ===========================================================================

/// FLVCore cue points (`.xml`) — "FLVCoreCuePoints".
///
/// A `<FLVCoreCuePoints Version="1">` root holding `<CuePoint>` elements
/// with `<Time>` (milliseconds), `<Type>event</Type>`, `<Name>` (the cue
/// text) and `<Parameters>` (`source`/`duration`/`confidence`). A cue point
/// without a `duration` parameter gets the optimal display duration and is
/// then clamped to end before the next cue. Read/write.
#[derive(Debug)]
pub struct FlvCoreCuePoints;

impl FlvCoreCuePoints {
    fn write_document(subtitle: &Subtitle, round: bool) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        if subtitle.paragraphs.is_empty() {
            out.push_str("<FLVCoreCuePoints Version=\"1\" />");
            return out;
        }
        out.push_str("<FLVCoreCuePoints Version=\"1\">\n");
        for paragraph in &subtitle.paragraphs {
            let start = if round {
                format_number(paragraph.start_time.total_milliseconds().round_ties_even())
            } else {
                format_number(paragraph.start_time.total_milliseconds())
            };
            let duration_ms =
                paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
            let duration = if round {
                format_number(duration_ms.round_ties_even())
            } else {
                format_number(duration_ms)
            };
            out.push_str("  <CuePoint>\n");
            out.push_str(&format!("    <Time>{start}</Time>\n"));
            out.push_str("    <Type>event</Type>\n");
            out.push_str(&format!(
                "    <Name>{}</Name>\n",
                escape_xml_text(&paragraph.text)
            ));
            out.push_str("    <Parameters>\n");
            for (name, value) in [
                ("source", "transcription".to_string()),
                ("duration", duration),
                ("confidence", "50".to_string()),
            ] {
                out.push_str("      <Parameter>\n");
                out.push_str(&format!("        <Name>{name}</Name>\n"));
                out.push_str(&format!(
                    "        <Value>{}</Value>\n",
                    escape_xml_text(&value)
                ));
                out.push_str("      </Parameter>\n");
            }
            out.push_str("    </Parameters>\n");
            out.push_str("  </CuePoint>\n");
        }
        out.push_str("</FLVCoreCuePoints>");
        out
    }
}

impl SubtitleFormat for FlvCoreCuePoints {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "FLVCoreCuePoints"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = join_lines(lines);
        text.contains("<FLVCoreCuePoints") && text.contains("<CuePoint")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let xml = join_lines(lines);
        if !xml.contains("<FLVCoreCuePoints") || !xml.contains("<CuePoint") {
            return Ok(());
        }
        let root = next_element(&xml, 0, "FLVCoreCuePoints").ok_or_else(|| {
            FormatError::LoadFailed("FLVCoreCuePoints root element is unterminated".to_string())
        })?;
        let cues = child_elements(&xml, root.inner_start, root.inner_end, "CuePoint").ok_or_else(
            || {
                FormatError::LoadFailed(
                    "FLVCoreCuePoints CuePoint element is unterminated".to_string(),
                )
            },
        )?;
        for cue in &cues {
            let (Some(text), Some(time_raw)) = (
                child_inner_text(&xml, cue.inner_start, cue.inner_end, "Name"),
                child_inner_text(&xml, cue.inner_start, cue.inner_end, "Time"),
            ) else {
                continue;
            };
            let Some(start) = parse_i32(&time_raw) else {
                continue;
            };
            let mut duration = optimal_display_milliseconds(&text, OPTIMAL_CHARACTERS_PER_SECOND);
            let mut bad_parameter = false;
            if let Some(parameters) =
                next_element_range(&xml, cue.inner_start, cue.inner_end, "Parameters")
                && let Some(items) = child_elements(
                    &xml,
                    parameters.inner_start,
                    parameters.inner_end,
                    "Parameter",
                )
            {
                for item in &items {
                    let param_name =
                        child_inner_text(&xml, item.inner_start, item.inner_end, "Name");
                    if param_name.as_deref() == Some("duration") {
                        let value =
                            child_inner_text(&xml, item.inner_start, item.inner_end, "Value");
                        match value.and_then(|raw| parse_i32(&raw)) {
                            Some(parsed) => duration = parsed as f64,
                            None => {
                                bad_parameter = true;
                                break;
                            }
                        }
                    }
                }
            }
            if bad_parameter {
                continue;
            }
            let start_ms = start as f64;
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(start_ms + duration),
            ));
        }

        for index in 0..subtitle.paragraphs.len() {
            let (start_ms, text) = {
                let paragraph = &subtitle.paragraphs[index];
                (
                    paragraph.start_time.total_milliseconds(),
                    paragraph.text.clone(),
                )
            };
            if subtitle.paragraphs[index].end_time.total_milliseconds() - start_ms < 1.0 {
                let end =
                    start_ms + optimal_display_milliseconds(&text, OPTIMAL_CHARACTERS_PER_SECOND);
                subtitle.paragraphs[index].end_time = TimeCode::new(end);
            }
            if index + 1 < subtitle.paragraphs.len() {
                let next_start = subtitle.paragraphs[index + 1]
                    .start_time
                    .total_milliseconds();
                if subtitle.paragraphs[index].end_time.total_milliseconds() > next_start {
                    subtitle.paragraphs[index].end_time =
                        TimeCode::new(next_start - MINIMUM_MS_BETWEEN_LINES);
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(Self::write_document(subtitle, true))
    }
}

// ===========================================================================
// NkhCuePoints - .xml "NkhCuePoints"
// ===========================================================================

/// NHK-style cue points (`.xml`) — "NkhCuePoints".
///
/// The reader walks `<cuepoints><cuepoint time="seconds">` elements: a
/// cuepoint with a `<subtitle>` child starts a cue (defaulting to a
/// `NewEmptyDefaultMs` duration), and a following bare cuepoint ends it.
/// The writer emits the `FLVCoreCuePoints` shape with unrounded times,
/// exactly as the C# class does — see the module docs.
#[derive(Debug)]
pub struct NkhCuePoints;

impl SubtitleFormat for NkhCuePoints {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "NkhCuePoints"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = join_lines(lines);
        text.contains("<cuepoints") && text.contains("<cuepoint")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut xml = join_lines(lines).trim().to_string();
        // C#: strip at most five leading non-'<' characters.
        let mut removals = 5;
        while !xml.is_empty() && !xml.starts_with('<') && removals > 0 {
            xml.remove(0);
            removals -= 1;
        }
        if !xml.contains("<cuepoints") && xml.contains("<subtitle") {
            return Ok(());
        }
        let root = next_element(&xml, 0, "cuepoints").ok_or_else(|| {
            FormatError::LoadFailed("NkhCuePoints cuepoints element is unterminated".to_string())
        })?;
        let cues = child_elements(&xml, root.inner_start, root.inner_end, "cuepoint").ok_or_else(
            || FormatError::LoadFailed("NkhCuePoints cuepoint element is unterminated".to_string()),
        )?;

        let mut last_was_subtitle = false;
        for cue in &cues {
            let seconds = cue
                .attribute(&xml, "time")
                .and_then(|raw| parse_allow_decimal_point(&raw));
            match seconds {
                Some(seconds) => {
                    let has_subtitle =
                        next_element_range(&xml, cue.inner_start, cue.inner_end, "subtitle")
                            .is_some();
                    if has_subtitle {
                        let start_ms = seconds * 1000.0;
                        subtitle.paragraphs.push(Paragraph::new(
                            0,
                            inner_text(cue.inner(&xml)),
                            TimeCode::new(start_ms),
                            TimeCode::new(start_ms + NEW_EMPTY_DEFAULT_MS),
                        ));
                        last_was_subtitle = true;
                    } else if last_was_subtitle && let Some(last) = subtitle.paragraphs.last_mut() {
                        last.end_time = TimeCode::new(seconds * 1000.0);
                    }
                }
                None => {
                    last_was_subtitle = false;
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(FlvCoreCuePoints::write_document(subtitle, false))
    }
}

// ===========================================================================
// VocapiaSplit - .xml "Vocapia Split"
// ===========================================================================

/// Vocapia Split (`.xml`) — "Vocapia Split".
///
/// An `<AudioDoc>` holding a `<SegmentList>` of `<SpeechSegment>` elements
/// with `stime`/`etime` attributes in seconds (the `"0.0##"` pattern) and
/// an optional `spkid` speaker id. Line breaks inside the segment text are
/// the literal `<s/>` marker. A `<SpeakerList>` from the loaded header is
/// carried back into the written document. Read/write.
#[derive(Debug)]
pub struct VocapiaSplit;

impl VocapiaSplit {
    /// The `<SpeakerList>` inner XML slice of a loaded header, when the
    /// header carries one (the C# writer copies the parsed node's inner
    /// XML; the port copies the raw slice — see module docs).
    fn speaker_list_inner(header: &str) -> Option<String> {
        if !header.contains("<SpeakerList") {
            return None;
        }
        let element = next_element(header, 0, "SpeakerList")?;
        Some(header[element.inner_start..element.inner_end].to_string())
    }
}

impl SubtitleFormat for VocapiaSplit {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Vocapia Split"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        join_lines(lines).contains("<SpeechSegment")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let xml = join_lines(lines);
        if !xml.contains("<SpeechSegment") {
            return Ok(());
        }
        let segment_list = next_element(&xml, 0, "SegmentList").ok_or_else(|| {
            FormatError::LoadFailed("Vocapia SegmentList element is unterminated".to_string())
        })?;
        let segments = child_elements(
            &xml,
            segment_list.inner_start,
            segment_list.inner_end,
            "SpeechSegment",
        )
        .ok_or_else(|| {
            FormatError::LoadFailed("Vocapia SpeechSegment element is unterminated".to_string())
        })?;
        for segment in &segments {
            let (Some(start_raw), Some(end_raw)) = (
                segment.attribute(&xml, "stime"),
                segment.attribute(&xml, "etime"),
            ) else {
                continue;
            };
            let (Ok(start_seconds), Ok(end_seconds)) = (
                start_raw.trim().parse::<f64>(),
                end_raw.trim().parse::<f64>(),
            ) else {
                continue;
            };
            if !start_seconds.is_finite() || !end_seconds.is_finite() {
                continue;
            }
            let text = inner_text(segment.inner(&xml))
                .replace("<s/>", NEWLINE)
                .replace("  ", " ");
            let mut paragraph = Paragraph::new(
                0,
                text,
                TimeCode::new(start_seconds * TimeCode::BASE_UNIT),
                TimeCode::new(end_seconds * TimeCode::BASE_UNIT),
            );
            if let Some(spkid) = segment.attribute(&xml, "spkid") {
                paragraph.extra = spkid.clone();
                paragraph.actor = spkid;
            }
            subtitle.paragraphs.push(paragraph);
        }
        renumber(subtitle);
        if !subtitle.paragraphs.is_empty() {
            subtitle.header = xml;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str(&format!(
            "<AudioDoc name=\"{}\">\n",
            escape_xml_attribute(&title)
        ));
        match Self::speaker_list_inner(&subtitle.header) {
            Some(inner) if !inner.is_empty() => {
                out.push_str(&format!("  <SpeakerList>{inner}</SpeakerList>\n"));
            }
            _ => out.push_str("  <SpeakerList />\n"),
        }
        if subtitle.paragraphs.is_empty() {
            out.push_str("  <SegmentList />\n");
        } else {
            out.push_str("  <SegmentList>\n");
            for paragraph in &subtitle.paragraphs {
                out.push_str(&format!(
                    "    <SpeechSegment stime=\"{}\" etime=\"{}\"",
                    format_seconds_pattern(paragraph.start_time.total_milliseconds()),
                    format_seconds_pattern(paragraph.end_time.total_milliseconds())
                ));
                if !paragraph.actor.is_empty() {
                    out.push_str(&format!(
                        " spkid=\"{}\"",
                        escape_xml_attribute(&paragraph.actor)
                    ));
                }
                out.push('>');
                let marked = paragraph
                    .text
                    .replace(NEWLINE, "<s/>")
                    .replace("\r\n", "<s/>");
                let stripped = remove_common_html_tags(&marked);
                out.push_str(&escape_xml_text(&stripped));
                out.push_str("</SpeechSegment>\n");
            }
            out.push_str("  </SegmentList>\n");
        }
        out.push_str("</AudioDoc>");
        Ok(out)
    }
}

// ===========================================================================
// VideoIndexerJson - .json "Video Indexer Transcript"
// ===========================================================================

/// Video Indexer transcript (`.json`) — "Video Indexer Transcript".
///
/// `{ "transcript": [ { "id", "text", "instances": [ { "start", "end" } ] } ] }`
/// with `hh:mm:ss.mmm` string times. Only the first instance of each entry
/// is read, and the millisecond part is right-padded to three digits.
/// Read/write.
#[derive(Debug)]
pub struct VideoIndexerJson;

impl VideoIndexerJson {
    /// `DecodeTimeCodeMsFourParts` over a `:`/`.` split, with the C#
    /// `PadRight(3, '0')` on the millisecond part.
    fn decode_millis_time(timestamp: &str) -> Option<f64> {
        let parts: Vec<&str> = timestamp.split([':', '.']).collect();
        if parts.len() != 4 {
            return None;
        }
        let millis = parts[3];
        let padded_millis: String = if millis.chars().count() < 3 {
            format!("{millis}{}", "0".repeat(3 - millis.chars().count()))
        } else {
            millis.to_string()
        };
        let hours: i64 = parts[0].trim().parse().ok()?;
        let minutes: i64 = parts[1].trim().parse().ok()?;
        let seconds: i64 = parts[2].trim().parse().ok()?;
        let millis_value: i64 = padded_millis.trim().parse().ok()?;
        Some(((hours * 60 + minutes) * 60 + seconds) as f64 * 1000.0 + millis_value as f64)
    }
}

impl SubtitleFormat for VideoIndexerJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "Video Indexer Transcript"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines);
        text.contains("\"transcript\"") && text.contains("\"instances\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines);
        if !text.contains("\"transcript\"") {
            return Ok(());
        }
        let root = Json::parse(&text).ok_or_else(|| {
            FormatError::LoadFailed("Video Indexer transcript: invalid JSON document".to_string())
        })?;
        let Some(transcript) = root.lookup_array("transcript") else {
            return Ok(());
        };
        for entry in transcript {
            let text_value = entry.tag_text("text");
            let Some(instances) = entry.lookup("instances").and_then(|value| match value {
                Json::Array(items) => Some(items.as_slice()),
                _ => None,
            }) else {
                continue;
            };
            let Some(first_instance) = instances.first() else {
                continue;
            };
            let (Some(start_ms), Some(end_ms)) = (
                first_instance
                    .tag_text("start")
                    .parse::<String>()
                    .ok()
                    .and_then(|raw| Self::decode_millis_time(&raw)),
                Self::decode_millis_time(&first_instance.tag_text("end")),
            ) else {
                continue;
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                decode_json_text(&text_value),
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("{\n  \"transcript\": [");
        out.push('\n');
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                out.push_str(",\n");
            }
            out.push_str("    {\n");
            out.push_str(&format!("      \"id\":{index},\n"));
            out.push_str(&format!(
                "      \"text\": \"{}\",\n",
                encode_json_text(&paragraph.text)
            ));
            out.push_str("      \"instances\": [\n");
            out.push_str("        {\n");
            out.push_str(&format!(
                "          \"start\": \"{}\",\n",
                format_hhmmss_millis(&paragraph.start_time)
            ));
            out.push_str(&format!(
                "          \"end\": \"{}\"\n",
                format_hhmmss_millis(&paragraph.end_time)
            ));
            out.push_str("        }\n");
            out.push_str("      ]\n");
            out.push_str("    }");
        }
        out.push_str("\n  ]\n}");
        Ok(out)
    }
}

// ===========================================================================
// TranscriptiveJson - .json "Transcriptive Json" (load-only)
// ===========================================================================

/// Transcriptive/Watson transcript JSON (`.json`) — "Transcriptive Json".
///
/// Reads `results[].alternatives[]` entries: `transcript` text plus
/// `timestamps` as a list of `[word, start, end]` triples, flattened so the
/// first parseable number becomes the start and every later one
/// overwrites the end. Load-only: `ToText` throws in C#, so the writer
/// returns [`FormatError::SerializeFailed`].
#[derive(Debug)]
pub struct TranscriptiveJson;

impl SubtitleFormat for TranscriptiveJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "Transcriptive Json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines).trim_start().to_string();
        text.starts_with('{') && text.contains("\"alternatives\"") && text.contains("\"results\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines).trim().to_string();
        if !text.starts_with('{') || !text.contains("\"alternatives\"") {
            return Ok(());
        }
        let root = match Json::parse(&text) {
            Some(root @ Json::Object(_)) => root,
            _ => return Ok(()),
        };
        let Some(results) = root.direct("results") else {
            return Ok(());
        };
        for result in results.elements() {
            for alternative in result
                .direct("alternatives")
                .map_or(&[][..], Json::elements)
            {
                let mut cue_text = String::new();
                let mut start = -1.0f64;
                let mut end = -1.0f64;
                for (key, value) in alternative.members() {
                    if key == "transcript" {
                        cue_text = dictionary_value_to_string(value);
                    } else if key == "timestamps" {
                        for timestamp in value.elements() {
                            for timestamp_value in timestamp.elements() {
                                let raw =
                                    dictionary_value_to_string(timestamp_value).replace(',', ".");
                                let parsed = parse_allow_decimal_point(&raw);
                                if start < 0.0 {
                                    if let Some(value_seconds) = parsed {
                                        start = value_seconds;
                                    }
                                } else if let Some(value_seconds) = parsed {
                                    end = value_seconds;
                                }
                            }
                        }
                    }
                }
                if !cue_text.is_empty() && end > 0.0 {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        cue_text,
                        TimeCode::new(start * TimeCode::BASE_UNIT),
                        TimeCode::new(end * TimeCode::BASE_UNIT),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Transcriptive Json writer is not implemented".to_string(),
        ))
    }
}

// ===========================================================================
// WistiaJson - .json "Wistia json"
// ===========================================================================

/// Wistia captions JSON (`.json`) — "Wistia json".
///
/// `{ "captions": [ { "hash": { "lines": [ { "start", "end", "text": ["…"] } ] } } ] }`
/// with times in seconds; `text` is one array entry per display line
/// (older exports carry a plain string). Only the first caption track is
/// read. Read/write.
#[derive(Debug)]
pub struct WistiaJson;

impl SubtitleFormat for WistiaJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "Wistia json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines).trim_start().to_string();
        text.starts_with('{')
            && text.contains("\"captions\"")
            && text.contains("\"hash\"")
            && text.contains("\"lines\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        // The C# reader clears the paragraph list before its guard runs.
        subtitle.paragraphs.clear();
        let text = concat_lines(lines).trim_start().to_string();
        if !text.starts_with('{')
            || !text.contains("\"captions\"")
            || !text.contains("\"hash\"")
            || !text.contains("\"lines\"")
        {
            return Ok(());
        }
        let root = Json::parse(&text).ok_or_else(|| {
            FormatError::LoadFailed("Wistia json: invalid JSON document".to_string())
        })?;
        let Some(tracks) = root.lookup_array("captions") else {
            return Ok(());
        };
        let Some(first_track) = tracks.first() else {
            return Ok(());
        };
        let Some(lines_array) = first_track.lookup_array("lines") else {
            return Ok(());
        };
        for element in lines_array {
            let (Some(start_value), Some(end_value)) = (
                element.lookup("start").and_then(json_seconds),
                element.lookup("end").and_then(json_seconds),
            ) else {
                continue;
            };
            let mut paragraph_text = String::new();
            let text_values: Vec<String> = match element.lookup("text") {
                Some(Json::Array(items)) => items
                    .iter()
                    .map(|item| match item {
                        Json::String(text) => text.clone(),
                        Json::Number(number) => format_number(*number),
                        _ => String::new(),
                    })
                    .collect(),
                Some(Json::String(text)) => vec![text.clone()],
                Some(Json::Number(number)) => vec![format_number(*number)],
                _ => Vec::new(),
            };
            for text_line in &text_values {
                if !paragraph_text.is_empty() {
                    paragraph_text.push('\n');
                }
                paragraph_text.push_str(&decode_json_text(text_line));
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                paragraph_text,
                TimeCode::new(start_value * TimeCode::BASE_UNIT),
                TimeCode::new(end_value * TimeCode::BASE_UNIT),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"captions\": [\n");
        out.push_str("    {\n");
        out.push_str("      \"bcp47LanguageTag\": \"en\",\n");
        out.push_str("      \"hasCaptions\": true,\n");
        out.push_str("      \"hash\": {\n");
        out.push_str("        \"lines\": [\n");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            out.push_str("          {\n");
            out.push_str(&format!(
                "            \"start\": {},\n",
                format_number(paragraph.start_time.total_seconds())
            ));
            out.push_str(&format!(
                "            \"end\": {},\n",
                format_number(paragraph.end_time.total_seconds())
            ));
            out.push_str("            \"text\": [\n");
            let text_lines = split_lines(&paragraph.text);
            for (line_index, line) in text_lines.iter().enumerate() {
                out.push_str(&format!("              \"{}\"", encode_json_text(line)));
                if line_index + 1 < text_lines.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str("            ]\n");
            if index + 1 < subtitle.paragraphs.len() {
                out.push_str("          },\n");
            } else {
                out.push_str("          }\n");
            }
        }
        out.push_str("        ]\n");
        out.push_str("      }\n");
        out.push_str("    }\n");
        out.push_str("  ]\n");
        out.push_str("}\n");
        Ok(out)
    }
}

// ===========================================================================
// PodcastIndexer - .json "PodcastIndexer"
// ===========================================================================

/// Podcast Indexer JSON (`.json`) — "PodcastIndexer".
///
/// `{ "version": "1.0.0", "segments": [ { "speaker", "startTime", "endTime", "body" } ] }`
/// with times in seconds and an optional speaker per segment. Read/write.
#[derive(Debug)]
pub struct PodcastIndexer;

impl SubtitleFormat for PodcastIndexer {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "PodcastIndexer"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines);
        text.contains("\"segments\"") && text.contains("\"startTime\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines).trim_start().to_string();
        if !text.contains("\"segments\"") {
            return Ok(());
        }
        let root = Json::parse(&text).ok_or_else(|| {
            FormatError::LoadFailed("PodcastIndexer: invalid JSON document".to_string())
        })?;
        let Some(segments) = root.lookup_array("segments") else {
            return Ok(());
        };
        for segment in segments {
            let body = segment.tag_text("body");
            let start_raw = segment.tag_text("startTime");
            let end_raw = segment.tag_text("endTime");
            if body.is_empty() || start_raw.is_empty() || end_raw.is_empty() {
                continue;
            }
            let (Some(start_seconds), Some(end_seconds)) = (
                parse_allow_decimal_point(&start_raw),
                parse_allow_decimal_point(&end_raw),
            ) else {
                continue;
            };
            let mut paragraph = Paragraph::new(
                0,
                decode_json_text(&body),
                TimeCode::new(start_seconds * TimeCode::BASE_UNIT),
                TimeCode::new(end_seconds * TimeCode::BASE_UNIT),
            );
            let speaker = segment.tag_text("speaker");
            if !speaker.is_empty() {
                paragraph.actor = decode_json_text(&speaker);
            }
            subtitle.paragraphs.push(paragraph);
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("{\n  \"version\": \"1.0.0\",\n  \"segments\": [");
        for paragraph in &subtitle.paragraphs {
            out.push_str(",\n");
            out.push_str("    {\n");
            if !paragraph.actor.is_empty() {
                out.push_str(&format!(
                    "      \"speaker\": \"{}\",\n",
                    encode_json_text(&paragraph.actor)
                ));
            }
            out.push_str(&format!(
                "      \"startTime\": {},\n",
                format_number(paragraph.start_time.total_seconds())
            ));
            out.push_str(&format!(
                "      \"endTime\": {},\n",
                format_number(paragraph.end_time.total_seconds())
            ));
            out.push_str(&format!(
                "      \"body\": \"{}\"\n",
                encode_json_text_with(&paragraph.text, "\\n")
            ));
            out.push_str("    }");
        }
        // The C# builder appends a comma before every segment after the
        // first and a newline after the opening bracket; reproduce that
        // shape without the stray leading comma on the first entry by
        // rebuilding the separator placement.
        let mut rebuilt = String::from("{\n  \"version\": \"1.0.0\",\n  \"segments\": [");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                rebuilt.push(',');
            }
            rebuilt.push_str("\n    {\n");
            if !paragraph.actor.is_empty() {
                rebuilt.push_str(&format!(
                    "      \"speaker\": \"{}\",\n",
                    encode_json_text(&paragraph.actor)
                ));
            }
            rebuilt.push_str(&format!(
                "      \"startTime\": {},\n",
                format_number(paragraph.start_time.total_seconds())
            ));
            rebuilt.push_str(&format!(
                "      \"endTime\": {},\n",
                format_number(paragraph.end_time.total_seconds())
            ));
            rebuilt.push_str(&format!(
                "      \"body\": \"{}\"\n",
                encode_json_text_with(&paragraph.text, "\\n")
            ));
            rebuilt.push_str("    }");
        }
        rebuilt.push_str(" ]\n}");
        let _ = out;
        Ok(rebuilt)
    }
}

// ===========================================================================
// Gremots - .gst "Gremots json"
// ===========================================================================

/// Gremots JSON (`.gst`) — "Gremots json".
///
/// A compact JSON array `[{"st":ms,"et":ms,"tt":"text"}, …]` with
/// millisecond times. Read/write.
#[derive(Debug)]
pub struct Gremots;

impl SubtitleFormat for Gremots {
    fn extension(&self) -> &str {
        "gst"
    }

    fn name(&self) -> &str {
        "Gremots json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        concat_lines(lines).trim_start().starts_with("[{\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines);
        if !text.trim_start().starts_with("[{\"") {
            return Ok(());
        }
        let root = Json::parse(text.trim()).ok_or_else(|| {
            FormatError::LoadFailed("Gremots json: invalid JSON document".to_string())
        })?;
        for item in root.elements() {
            let (Some(start), Some(end), Some(text_value)) = (
                item.direct("st").and_then(json_seconds),
                item.direct("et").and_then(json_seconds),
                item.direct("tt"),
            ) else {
                continue;
            };
            let cue_text = match text_value {
                Json::String(value) => value.clone(),
                Json::Number(number) => format_number(*number),
                _ => continue,
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                decode_json_text(&cue_text),
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("[");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str("{\"st\":");
            out.push_str(&format_number(paragraph.start_time.total_milliseconds()));
            out.push_str(",\"et\":");
            out.push_str(&format_number(paragraph.end_time.total_milliseconds()));
            out.push_str(",\"tt\":\"");
            out.push_str(&encode_json_text(&paragraph.text));
            out.push_str("\"}");
        }
        out.push(']');
        Ok(out)
    }
}

// ===========================================================================
// TwentyThreeJsonEmbedWebSrt - .json "TwentyThree json embed srt"
// ===========================================================================

/// TwentyThree json embed srt (`.json`) — "TwentyThree json embed srt".
///
/// `{ "data": { "websrt": "<SRT document, JSON-escaped>" } }`: a whole
/// SubRip document carried as one JSON string. Read/write (the writer
/// delegates to the crate's SubRip writer, tabs become spaces first, as in
/// C#).
#[derive(Debug)]
pub struct TwentyThreeJsonEmbedWebSrt;

impl SubtitleFormat for TwentyThreeJsonEmbedWebSrt {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "TwentyThree json embed srt"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        concat_lines(lines).contains("\"websrt\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines);
        if !text.contains("\"websrt\"") && !text.contains("\"data\"") {
            return Ok(());
        }
        if !text.contains('{') {
            return Ok(());
        }
        let start = text.find('{').unwrap_or(0);
        let root = Json::parse(&text[start..]).ok_or_else(|| {
            FormatError::LoadFailed("TwentyThree json embed srt: invalid JSON document".to_string())
        })?;
        let websrt = root.tag_text("websrt");
        if websrt.is_empty() {
            return Ok(());
        }
        let inner = decode_json_text(&websrt);
        let inner_lines = split_lines(&inner);
        Srt.load_subtitle(subtitle, &inner_lines, "")
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let data = Srt.to_text(subtitle, title)?;
        let data = data.replace('\t', " ");
        let encoded = encode_json_text(&data).replace("<br />", "\\n");
        Ok(format!(
            "{{\n  \"data\": {{ \"websrt\" : \"{encoded}\" }} \n}}"
        ))
    }
}

// ===========================================================================
// Ayato - .aya "Ayato" (binary)
// ===========================================================================

/// Ayato (`.aya`) — "Ayato".
///
/// A binary format with a 2713-byte header followed by variable-length
/// records starting at offset 0xA99: a 3-byte little-endian frame count
/// for start and end times, a text-length byte at offset 16, and UTF-8
/// text at offset 72 whose lines are separated by control-byte markers
/// around 0x07. Detection mirrors the C# `IsMine`: `.aya` extension,
/// length in `[2786, 1024000)`, and a `0x01` record marker at 0xA99.
/// Read/write (binary).
#[derive(Debug, Default)]
pub struct Ayato;

const AYATO_HEADER_LEN: usize = 2713;
const AYATO_RECORD_START: usize = 0xA99;
const AYATO_TEXT_POSITION: usize = 72;

impl Ayato {
    fn get_frames(bytes: &[u8], index: usize) -> i64 {
        let low = i64::from(*bytes.get(index).unwrap_or(&0));
        let mid = i64::from(*bytes.get(index + 1).unwrap_or(&0));
        let high = i64::from(*bytes.get(index + 2).unwrap_or(&0));
        (high << 16) + (mid << 8) + low
    }

    fn get_text(bytes: &[u8], index: usize, length: usize) -> String {
        if length < 1 || index >= bytes.len() {
            return String::new();
        }
        let mut offset = 0usize;
        if bytes.get(index) == Some(&7) {
            offset = 1;
        } else if bytes.get(index + 1) == Some(&7) {
            offset = 2;
        } else if bytes.get(index + 2) == Some(&7) {
            offset = 3;
        }
        if bytes.get(index + offset).is_some_and(|byte| *byte < 32) {
            offset += 1;
        }
        if length <= offset {
            return String::new();
        }
        let max = (index + length).min(bytes.len());
        let mut start = index + offset;
        let mut out = String::new();
        let mut line_bytes: Vec<u8> = Vec::new();
        while start < max {
            let byte = bytes[start];
            let branch_cut;
            if start + 3 < max
                && byte < 32
                && bytes[start + 1] < 32
                && bytes[start + 2] < 32
                && bytes[start + 3] == 7
            {
                branch_cut = 3usize;
                if start + 4 < max && bytes[start + 4] < 32 {
                    start += 1;
                }
            } else if start + 2 < max && byte < 32 && bytes[start + 1] < 32 && bytes[start + 2] == 7
            {
                branch_cut = 2usize;
                if start + 3 < max && bytes[start + 3] < 32 {
                    start += 1;
                }
            } else if start + 1 < max && byte < 32 && bytes[start + 1] == 7 {
                branch_cut = 1usize;
                if start + 2 < max && bytes[start + 2] < 32 {
                    start += 1;
                }
            } else if byte == 7 {
                branch_cut = 0usize;
                if start + 1 < max && bytes[start + 1] < 32 {
                    start += 1;
                }
            } else {
                line_bytes.push(byte);
                start += 1;
                continue;
            }
            if !line_bytes.is_empty() {
                out.push_str(&String::from_utf8_lossy(&line_bytes));
                line_bytes.clear();
            }
            out.push('\n');
            start += branch_cut;
            start += 1;
        }
        if !line_bytes.is_empty() {
            out.push_str(&String::from_utf8_lossy(&line_bytes));
        }
        out
    }

    fn make_text_bytes(text: &str) -> Vec<u8> {
        let plain = remove_common_html_tags(&remove_ssa_tags(text, false, false));
        let mut bytes = Vec::new();
        for (index, line) in split_lines(&plain).iter().enumerate() {
            if index > 0 {
                bytes.push(0x1F);
                bytes.push(7);
            }
            bytes.extend_from_slice(line.as_bytes());
        }
        bytes
    }

    fn write_frames(out: &mut Vec<u8>, time: &TimeCode) {
        let frames = milliseconds_to_frames(time.total_milliseconds()) as u32;
        out.push((frames & 0xFF) as u8);
        out.push(((frames >> 8) & 0xFF) as u8);
        out.push(((frames >> 16) & 0xFF) as u8);
    }
}

impl BinarySubtitleFormat for Ayato {
    fn extension(&self) -> &str {
        "aya"
    }

    fn name(&self) -> &str {
        "Ayato"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        (2786..1024000).contains(&bytes.len())
            && file_name.to_ascii_lowercase().ends_with(".aya")
            && bytes.get(AYATO_RECORD_START) == Some(&1)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if bytes.len() <= AYATO_RECORD_START {
            return Err(FormatError::LoadFailed(
                "Ayato file is shorter than its 2713-byte header".to_string(),
            ));
        }
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        if bytes[AYATO_RECORD_START] != 1 {
            return Ok(());
        }
        let mut index = AYATO_RECORD_START;
        while index + AYATO_TEXT_POSITION < bytes.len() {
            let text_length = usize::from(bytes[index + 16]);
            if text_length > 0 && index + AYATO_TEXT_POSITION + text_length <= bytes.len() {
                let text = Self::get_text(bytes, index + AYATO_TEXT_POSITION, text_length);
                if !text.trim().is_empty() {
                    let start_frames = Self::get_frames(bytes, index + 4);
                    let end_frames = Self::get_frames(bytes, index + 8);
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(frames_to_milliseconds_at(
                            start_frames as f64,
                            DEFAULT_FRAME_RATE,
                        )),
                        TimeCode::new(frames_to_milliseconds_at(
                            end_frames as f64,
                            DEFAULT_FRAME_RATE,
                        )),
                    ));
                }
            }
            index += AYATO_TEXT_POSITION + text_length;
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        let mut header = vec![0u8; AYATO_HEADER_LEN];
        let assignments: [(usize, u8); 73] = [
            (0, 0x05),
            (1, 0x30),
            (2, 0x32),
            (3, 0x2E),
            (4, 0x30),
            (5, 0x33),
            (6, 0x05),
            (7, 0x41),
            (8, 0x79),
            (9, 0x61),
            (10, 0x74),
            (11, 0x6F),
            (12, 0x02),
            (77, 0x01),
            (81, 0x01),
            (608, 0x3B),
            (609, 0x32),
            (613, 0x58),
            (614, 0x02),
            (615, 0xE8),
            (616, 0x03),
            (617, 0xE8),
            (618, 0x03),
            (619, 0xE8),
            (620, 0x03),
            (621, 0xE8),
            (622, 0x03),
            (639, 0x02),
            (686, 0x09),
            (687, 0x04),
            (751, 0x08),
            (760, 0x01),
            (761, 0x0A),
            (830, 0x58),
            (831, 0x48),
            (2048, 0x99),
            (2049, 0x02),
            (2069, 0x17),
            (2071, 0x17),
            (2073, 0x02),
            (2075, 0x27),
            (2077, 0x0C),
            (2079, 0x04),
            (2082, 0x01),
            (2085, 0x01),
            (2120, 0x1F),
            (2123, 0x01),
            (2124, 0x02),
            (2128, 0xFF),
            (2136, 0x02),
            (2176, 0x01),
            (2193, 0x02),
            (2194, 0x02),
            (2197, 0x0C),
            (2198, 0x14),
            (2199, 0x0C),
            (2200, 0x01),
            (2201, 0xE8),
            (2202, 0x03),
            (2203, 0xE8),
            (2204, 0x03),
            (2205, 0xE8),
            (2206, 0x03),
            (2207, 0xE8),
            (2208, 0x03),
            (2225, 0x13),
            (2226, 0x08),
            (2227, 0xDF),
            (2228, 0x07),
            (2229, 0x13),
            (2230, 0x08),
            (2231, 0xDF),
            (2232, 0x07),
        ];
        for (offset, value) in assignments {
            header[offset] = value;
        }
        // "Microsoft Sans Serif" at 2088 (offsets counted in the C# source).
        let font_name = b"Microsoft Sans Serif";
        header[2088..2088 + font_name.len()].copy_from_slice(font_name);

        let count = subtitle.paragraphs.len();
        header[682] = (count & 0xFF) as u8;
        header[683] = ((count >> 8) & 0xFF) as u8;
        header[2050] = (count & 0xFF) as u8;
        header[2051] = ((count >> 8) & 0xFF) as u8;

        let mut out = header;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = (index + 1) as u32;
            out.push((number & 0xFF) as u8);
            out.push(((number >> 8) & 0xFF) as u8);
            out.push(0);
            out.push(0);
            Self::write_frames(&mut out, &paragraph.start_time);
            out.push(0);
            Self::write_frames(&mut out, &paragraph.end_time);
            out.push(0);
            out.extend_from_slice(&[0x17, 0, 2, 0]);

            let text_bytes = Self::make_text_bytes(&paragraph.text);
            out.push(((text_bytes.len() + 1) & 0xFF) as u8);
            out.extend_from_slice(&[0u8; 55]);
            out.push(7);
            out.extend_from_slice(&text_bytes);
        }
        Ok(out)
    }
}

// ===========================================================================
// Chk - .chk "CHK" (binary, load-only)
// ===========================================================================

/// CHK (`.chk`) — "CHK".
///
/// A binary format of 128-byte blocks after a 256-byte header: blocks
/// starting with `0x01` carry cue text (CP850, or Big5 for `W16` segments)
/// and pair with the time codes queued by the preceding time-code block
/// (fifteen 8-byte frame entries). Load-only in C# (`ToText` returns
/// "Not implemented!"), so the writer refuses. See the module docs for the
/// code-page and truncation notes.
#[derive(Debug, Default)]
pub struct Chk;

/// CP850 mapping for bytes 0x80..=0xFF (generated from the standard
/// code-page table; byte 0xFF maps to U+00A0).
const CP850_HIGH: [char; 128] = [
    '\u{00C7}', '\u{00FC}', '\u{00E9}', '\u{00E2}', '\u{00E4}', '\u{00E0}', '\u{00E5}', '\u{00E7}',
    '\u{00EA}', '\u{00EB}', '\u{00E8}', '\u{00EF}', '\u{00EE}', '\u{00EC}', '\u{00C4}', '\u{00C5}',
    '\u{00C9}', '\u{00E6}', '\u{00C6}', '\u{00F4}', '\u{00F6}', '\u{00F2}', '\u{00FB}', '\u{00F9}',
    '\u{00FF}', '\u{00D6}', '\u{00DC}', '\u{00F8}', '\u{00A3}', '\u{00D8}', '\u{00D7}', '\u{0192}',
    '\u{00E1}', '\u{00ED}', '\u{00F3}', '\u{00FA}', '\u{00F1}', '\u{00D1}', '\u{00AA}', '\u{00BA}',
    '\u{00BF}', '\u{00AE}', '\u{00AC}', '\u{00BD}', '\u{00BC}', '\u{00A1}', '\u{00AB}', '\u{00BB}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{00C1}', '\u{00C2}', '\u{00C0}',
    '\u{00A9}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{00A2}', '\u{00A5}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{00E3}', '\u{00C3}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{00A4}',
    '\u{00F0}', '\u{00D0}', '\u{00CA}', '\u{00CB}', '\u{00C8}', '\u{0131}', '\u{00CD}', '\u{00CE}',
    '\u{00CF}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{00A6}', '\u{00CC}', '\u{2580}',
    '\u{00D3}', '\u{00DF}', '\u{00D4}', '\u{00D2}', '\u{00F5}', '\u{00D5}', '\u{00B5}', '\u{00FE}',
    '\u{00DE}', '\u{00DA}', '\u{00DB}', '\u{00D9}', '\u{00FD}', '\u{00DD}', '\u{00AF}', '\u{00B4}',
    '\u{00AD}', '\u{00B1}', '\u{2017}', '\u{00BE}', '\u{00B6}', '\u{00A7}', '\u{00F7}', '\u{00B8}',
    '\u{00B0}', '\u{00A8}', '\u{00B7}', '\u{00B9}', '\u{00B3}', '\u{00B2}', '\u{25A0}', '\u{00A0}',
];

fn decode_cp850(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| {
            if byte < 0x80 {
                byte as char
            } else {
                CP850_HIGH[usize::from(byte - 0x80)]
            }
        })
        .collect()
}

/// The CHK `GetText` special-language replacements, in C# order.
fn chk_replace_language_codes(text: &str) -> String {
    let replacements: [(&str, &str); 36] = [
        ("ÔA", "Á"),
        ("ÔE", "É"),
        ("ÔI", "Í"),
        ("ÓN", "Ñ"),
        ("ÔO", "Ó"),
        ("ÔU", "Ú"),
        ("Ôa", "á"),
        ("Ôe", "é"),
        ("Ôi", "í"),
        ("Ón", "ñ"),
        ("Ôo", "ó"),
        ("Ôu", "ú"),
        ("ÒA", "À"),
        ("ÒE", "È"),
        ("ÒU", "Ù"),
        ("Òa", "à"),
        ("Òe", "è"),
        ("Òu", "ù"),
        ("ÕU", "Ü"),
        ("ÕA", "Ä"),
        ("ÕO", "Ö"),
        ("Õu", "ü"),
        ("Õa", "ä"),
        ("Õo", "ö"),
        ("õa", "â"),
        ("õe", "ê"),
        ("õi", "î"),
        ("õu", "û"),
        ("õA", "Â"),
        ("õE", "Ê"),
        ("õI", "Î"),
        ("õU", "Û"),
        ("Ôa", "á"),
        ("Ôe", "é"),
        ("Ôi", "í"),
        ("Ôo", "ó"),
    ];
    let mut out = text.to_string();
    for (from, to) in replacements {
        out = out.replace(from, to);
    }
    out
}

/// The CHK `ApplyFont`: control bytes select font colours, balanced at the
/// end; a whitespace-only result collapses to empty.
fn chk_apply_font(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut post = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = chars[index];
        let at = |offset: usize| chars.get(index + offset).copied();
        let mut color: Option<&str> = None;
        let mut advance = 1usize;
        if current == '\u{0001}'
            && index + 4 < chars.len()
            && at(1) == Some('\u{001D}')
            && at(2) == Some('\u{0007}')
        {
            color = Some("Red");
            advance = 3;
        } else if current == '\u{0001}' && index + 4 < chars.len() && at(1) == Some('\u{0006}') {
            color = Some("Cyan");
            advance = 2;
        } else if current == '\u{0002}' {
            color = Some("Green");
        } else if current == '\u{0003}' {
            color = Some("Yellow");
        } else if current == '\u{0006}' {
            color = Some("Cyan");
        } else if current == '\u{0007}' {
            color = Some("Red");
        }
        match color {
            Some(color) => {
                if !post.is_empty() {
                    out.push_str("</font>");
                }
                out.push_str(&format!("<font color=\"{color}\">"));
                post = "</font>".to_string();
                index += advance;
            }
            None => {
                out.push(current);
                index += 1;
            }
        }
    }
    out.push_str(&post);
    if strip_html_tags(&out).trim().is_empty() {
        String::new()
    } else {
        out
    }
}

impl Chk {
    fn get_text(bytes: &[u8], start: usize, end: usize) -> String {
        let end = end.min(bytes.len());
        if start >= end {
            return String::new();
        }
        let mut text = if bytes.len() >= start + 4
            && bytes[start] == 0x1F
            && bytes[start + 1] == b'W'
            && bytes[start + 2] == b'1'
            && bytes[start + 3] == b'6'
        {
            if end - start > 4 {
                let (decoded, _, _) = encoding_rs::BIG5.decode(&bytes[start + 4..end]);
                decoded.into_owned()
            } else {
                String::new()
            }
        } else {
            decode_cp850(&bytes[start..end])
        };
        let chars: Vec<char> = text.chars().collect();
        if chars.len() > 4
            && chars[0] == '\u{001F}'
            && chars[1] == 'R'
            && chars[4] == '.'
            && chars[2].is_ascii_digit()
            && chars[3].is_ascii_digit()
        {
            text = chars[5..].iter().collect();
        }
        let text = chk_replace_language_codes(&text);
        chk_apply_font(&text)
    }

    fn frames_milliseconds(frames: i64) -> f64 {
        frames_to_milliseconds_at(frames as f64, DEFAULT_FRAME_RATE)
    }

    fn read_timecode_block(bytes: &[u8], index: usize) -> Option<VecDeque<Paragraph>> {
        let mut queue = VecDeque::new();
        for entry in 0..15usize {
            let start = index + 2 + entry * 8;
            let frame_high = *bytes.get(start + 3)?;
            let frame_mid = *bytes.get(start + 5)?;
            let frame_low = *bytes.get(start + 4)?;
            let duration_frames = *bytes.get(start + 6)?;
            let total_frames =
                (i64::from(frame_high) << 16) + (i64::from(frame_mid) << 8) + i64::from(frame_low);
            queue.push_back(Paragraph::new(
                0,
                "",
                TimeCode::new(Self::frames_milliseconds(total_frames)),
                TimeCode::new(Self::frames_milliseconds(
                    total_frames + i64::from(duration_frames),
                )),
            ));
        }
        Some(queue)
    }

    fn is_sequential(queue: &VecDeque<Paragraph>) -> bool {
        let mut last_ms = 0.0;
        for paragraph in queue {
            let start = paragraph.start_time.total_milliseconds();
            if start < last_ms {
                return false;
            }
            last_ms = start;
        }
        true
    }

    fn read_text_block(
        bytes: &[u8],
        index: usize,
        queue: &mut VecDeque<Paragraph>,
    ) -> Option<Paragraph> {
        let length_byte = i64::from(*bytes.get(index + 2)?);
        let text_length = length_byte - 11;
        let text_start = index + 13;
        let mut text = String::new();
        let mut segment_start = text_start;
        let mut skip_count = 0i64;
        let mut offset = 0i64;
        while offset <= text_length {
            let position = (text_start as i64 + offset) as usize;
            if skip_count > 0 {
                skip_count -= 1;
            } else if bytes.get(position) == Some(&0xFE) {
                text.push_str(&Self::get_text(bytes, segment_start, position));
                segment_start = position + 3;
                skip_count = 2;
                text.push('\n');
            } else if bytes.get(position) == Some(&0) {
                text.push_str(&Self::get_text(bytes, segment_start, position));
                break;
            }
            if offset == text_length {
                text.push_str(&Self::get_text(bytes, segment_start, position + 1));
            }
            offset += 1;
            if position >= bytes.len() {
                break;
            }
        }
        let mut paragraph = queue.pop_front()?;
        paragraph.number =
            i32::from(*bytes.get(index + 3)?) * 256 + i32::from(*bytes.get(index + 4)?);
        paragraph.text = text;
        Some(paragraph)
    }
}

impl BinarySubtitleFormat for Chk {
    fn extension(&self) -> &str {
        "chk"
    }

    fn name(&self) -> &str {
        "CHK"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        file_name.to_ascii_lowercase().ends_with(".chk") && bytes.first() == Some(&0x1D)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut queue: VecDeque<Paragraph> = VecDeque::new();
        let mut index = 256usize;
        while index < bytes.len() {
            let marker = bytes[index];
            if marker == 1 && !queue.is_empty() {
                if let Some(paragraph) = Self::read_text_block(bytes, index, &mut queue) {
                    subtitle.paragraphs.push(paragraph);
                }
            } else if (marker == 0x0A || marker == 0x09) && !queue.is_empty() {
                // C# no-op blocks.
            } else {
                match Self::read_timecode_block(bytes, index) {
                    Some(new_queue) => {
                        if queue.len() != 15 || Self::is_sequential(&new_queue) {
                            queue = new_queue;
                        }
                    }
                    None => break,
                }
            }
            index += 128;
        }
        if subtitle.paragraphs.len() > 1 {
            if subtitle.paragraphs[0].text.trim().is_empty() {
                subtitle.paragraphs.remove(0);
            }
            if subtitle
                .paragraphs
                .last()
                .is_some_and(|paragraph| paragraph.text.trim().is_empty())
            {
                subtitle.paragraphs.pop();
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed("Not implemented!".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample_subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello world",
                TimeCode::new(1000.0),
                TimeCode::new(2500.0),
            ),
            Paragraph::new(
                2,
                "Second <i>line</i>",
                TimeCode::new(3000.0),
                TimeCode::new(4200.0),
            ),
        ])
    }

    // -- ESubXf ------------------------------------------------------------

    const ESUB_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<esub-xf xmlns=\"urn:esub-xf\" framerate=\"25\" timebase=\"smpte\">\n",
        "  <subtitlelist language=\"eng\" langname=\"English\" type=\"translation\">\n",
        "    <subtitle display=\"00:00:01:00\" clear=\"00:00:02:12\">\n",
        "      <hregion vposition=\"top\">\n",
        "        <line><span italic=\"on\">Styled</span><span>plain</span></line>\n",
        "        <line>Second line</line>\n",
        "      </hregion>\n",
        "    </subtitle>\n",
        "    <subtitle display=\"00:00:03:00\" clear=\"00:00:04:00\">\n",
        "      <hregion>\n",
        "        <line>Bottom</line>\n",
        "      </hregion>\n",
        "    </subtitle>\n",
        "  </subtitlelist>\n",
        "</esub-xf>"
    );

    #[test]
    fn esubxf_detects_and_loads_frames_at_declared_rate() {
        assert!(ESubXf.is_mine(&lines(ESUB_FIXTURE), "a.xml"));
        assert!(!ESubXf.is_mine(
            &lines("<FLVCoreCuePoints><CuePoint/></FLVCoreCuePoints>"),
            "a.xml"
        ));
        assert!(!ESubXf.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), "a.srt"));

        let mut subtitle = Subtitle::empty();
        ESubXf
            .load_subtitle(&mut subtitle, &lines(ESUB_FIXTURE), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        // 25 fps declared: frame 12 -> 480 ms (max999 frame conversion).
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2480.0);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "{\\an8}<i>Styled</i> plain\nSecond line"
        );
        assert_eq!(subtitle.paragraphs[1].text, "Bottom");
        assert!(subtitle.header.contains("<subtitlelist"));
    }

    #[test]
    fn esubxf_loads_msec_timebase_and_skips_bad_cues() {
        let fixture = concat!(
            "<esub-xf xmlns=\"urn:esub-xf\" timebase=\"msec\">",
            "<subtitlelist>",
            "<subtitle display=\"1500\" clear=\"2750\"><hregion><line>Ms</line></hregion></subtitle>",
            "<subtitle display=\"bad\" clear=\"1\"><hregion><line>skip</line></hregion></subtitle>",
            "</subtitlelist></esub-xf>"
        );
        let mut subtitle = Subtitle::empty();
        ESubXf
            .load_subtitle(&mut subtitle, &lines(fixture), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2750.0);
        assert_eq!(subtitle.paragraphs[0].text, "Ms");

        let error = ESubXf
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("<esub-xf><subtitlelist><subtitle display=\"00:00:01:00\""),
                "a.xml",
            )
            .unwrap_err();
        assert!(error.to_string().contains("unterminated"));
    }

    #[test]
    fn esubxf_writer_round_trips_styles_and_top_position() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "{\\an8}<i>Hello</i> world",
                TimeCode::new(1000.0),
                TimeCode::new(2000.0),
            ),
            Paragraph::new(
                2,
                "Plain\ntwo lines",
                TimeCode::new(3000.0),
                TimeCode::new(4000.0),
            ),
        ]);
        let written = ESubXf.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("framerate=\"23.976\""));
        assert!(written.contains("vposition=\"top\""));
        assert!(written.contains("<span italic=\"on\">Hello</span>"));
        assert!(ESubXf.is_mine(&lines(&written), "a.xml"));

        let mut reread = Subtitle::empty();
        ESubXf
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "{\\an8}<i>Hello</i>  world");
        assert_eq!(reread.paragraphs[1].text, "Plain\ntwo lines");
        // Frame-coded times survive at the 23.976 clock: 1000 ms -> frame 0
        // of the second (24 frames class), written back as :00/:24-ish;
        // start lands within one frame of 1000 ms.
        let start = reread.paragraphs[0].start_time.total_milliseconds();
        assert!((start - 1000.0).abs() <= 42.0, "start {start}");
    }

    // -- FLVCoreCuePoints ---------------------------------------------------

    const FLV_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<FLVCoreCuePoints Version=\"1\">\n",
        "  <CuePoint><Time>1000</Time><Type>event</Type><Name>First</Name>",
        "<Parameters><Parameter><Name>source</Name><Value>transcription</Value></Parameter>",
        "<Parameter><Name>duration</Name><Value>2000</Value></Parameter>",
        "<Parameter><Name>confidence</Name><Value>50</Value></Parameter></Parameters></CuePoint>\n",
        "  <CuePoint><Time>1500</Time><Type>event</Type><Name>Second cue text here</Name></CuePoint>\n",
        "</FLVCoreCuePoints>"
    );

    #[test]
    fn flv_loads_duration_param_and_clamps_to_next_cue() {
        assert!(FlvCoreCuePoints.is_mine(&lines(FLV_FIXTURE), "a.xml"));
        assert!(!FlvCoreCuePoints.is_mine(&lines("<cuepoints><cuepoint/></cuepoints>"), "a.xml"));
        let mut subtitle = Subtitle::empty();
        FlvCoreCuePoints
            .load_subtitle(&mut subtitle, &lines(FLV_FIXTURE), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        // Duration 2000 would end at 3000, clamped to next start - 24 ms.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 1476.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second cue text here");
        assert!(subtitle.paragraphs[1].end_time.total_milliseconds() > 1500.0);
    }

    #[test]
    fn flv_writer_round_trips_and_empty_document_self_closes() {
        let written = FlvCoreCuePoints
            .to_text(&sample_subtitle(), String::new())
            .unwrap();
        assert!(written.contains("<Time>1000</Time>"));
        assert!(written.contains("<Value>1500</Value>"));
        assert!(FlvCoreCuePoints.is_mine(&lines(&written), "a.xml"));
        let mut reread = Subtitle::empty();
        FlvCoreCuePoints
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 2500.0);

        let empty = FlvCoreCuePoints
            .to_text(&Subtitle::empty(), String::new())
            .unwrap();
        assert!(empty.contains("<FLVCoreCuePoints Version=\"1\" />"));
    }

    #[test]
    fn flv_malformed_cue_is_skipped() {
        let fixture = concat!(
            "<FLVCoreCuePoints Version=\"1\">",
            "<CuePoint><Name>No time</Name></CuePoint>",
            "<CuePoint><Time>0</Time><Name>Ok</Name></CuePoint>",
            "</FLVCoreCuePoints>"
        );
        let mut subtitle = Subtitle::empty();
        FlvCoreCuePoints
            .load_subtitle(&mut subtitle, &lines(fixture), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Ok");
        // No duration parameter: optimal display duration applies.
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() >= 1000.0);
    }

    // -- NkhCuePoints ---------------------------------------------------------

    const NKH_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\"?><cuepoints>",
        "<cuepoint time=\"1.5\"><subtitle>First cue</subtitle></cuepoint>",
        "<cuepoint time=\"4\"/>",
        "<cuepoint time=\"oops\"><subtitle>Bad time</subtitle></cuepoint>",
        "<cuepoint time=\"6\"><subtitle>Second cue</subtitle></cuepoint>",
        "</cuepoints>"
    );

    #[test]
    fn nkh_loads_subtitle_cuepoints_and_bare_end_markers() {
        assert!(NkhCuePoints.is_mine(&lines(NKH_FIXTURE), "a.xml"));
        assert!(!NkhCuePoints.is_mine(&lines(FLV_FIXTURE), "a.xml"));
        let mut subtitle = Subtitle::empty();
        NkhCuePoints
            .load_subtitle(&mut subtitle, &lines(NKH_FIXTURE), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First cue");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        // The bare cuepoint at 4 s ends the first cue.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        // Default empty-cue duration of 2000 ms applies after the bad-time
        // cuepoint resets the end-marker state.
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            6000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 8000.0);
    }

    #[test]
    fn nkh_writer_emits_the_flv_shape_like_csharp() {
        let written = NkhCuePoints
            .to_text(&sample_subtitle(), String::new())
            .unwrap();
        assert!(written.contains("<FLVCoreCuePoints Version=\"1\">"));
        assert!(written.contains("<Time>1000</Time>"));
        assert!(!NkhCuePoints.is_mine(&lines(&written), "a.xml"));
        assert!(FlvCoreCuePoints.is_mine(&lines(&written), "a.xml"));
    }

    #[test]
    fn nkh_malformed_xml_is_a_load_error_after_the_guard() {
        let error = NkhCuePoints
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("<cuepoints><cuepoint time=\"1\"><subtitle>x"),
                "a.xml",
            )
            .unwrap_err();
        assert!(error.to_string().contains("unterminated"));
        // Guard failure (subtitle document without cuepoints) is a no-op.
        let mut subtitle = Subtitle::empty();
        NkhCuePoints
            .load_subtitle(
                &mut subtitle,
                &lines("<doc><subtitle>x</subtitle></doc>"),
                "a.xml",
            )
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    // -- VocapiaSplit ---------------------------------------------------------

    const VOCAPIA_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<AudioDoc name=\"MyTitle\"><SpeakerList><Speaker id=\"SP1\"/>Person One</SpeakerList>",
        "<SegmentList>",
        "<SpeechSegment stime=\"2.35\" etime=\"4.5\" spkid=\"SP1\">Hello&lt;s/&gt;world  again</SpeechSegment>",
        "<SpeechSegment stime=\"5\" etime=\"6.25\">No speaker</SpeechSegment>",
        "<SpeechSegment stime=\"7\">Missing end</SpeechSegment>",
        "</SegmentList></AudioDoc>"
    );

    #[test]
    fn vocapia_loads_segments_speaker_and_line_marker() {
        assert!(VocapiaSplit.is_mine(&lines(VOCAPIA_FIXTURE), "a.xml"));
        assert!(!VocapiaSplit.is_mine(&lines(FLV_FIXTURE), "a.xml"));
        let mut subtitle = Subtitle::empty();
        VocapiaSplit
            .load_subtitle(&mut subtitle, &lines(VOCAPIA_FIXTURE), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld again");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            2350.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].actor, "SP1");
        assert_eq!(subtitle.paragraphs[0].extra, "SP1");
        assert_eq!(subtitle.paragraphs[1].actor, "");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 6250.0);
        assert!(subtitle.header.contains("<AudioDoc"));
    }

    #[test]
    fn vocapia_writer_round_trips_and_carries_speaker_list() {
        let mut source = sample_subtitle();
        source.paragraphs[0].actor = "SP2".to_string();
        source.paragraphs[0].text = "Line one\nLine two".to_string();
        source.header =
            "<AudioDoc><SpeakerList><Speaker id=\"SP2\"/>Two</SpeakerList></AudioDoc>".to_string();
        let written = VocapiaSplit
            .to_text(&source, "My Title".to_string())
            .unwrap();
        assert!(written.contains("<AudioDoc name=\"My Title\">"));
        assert!(written.contains("<Speaker id=\"SP2\"/>Two</SpeakerList>"));
        assert!(written.contains("stime=\"1.0\""));
        assert!(written.contains("etime=\"2.5\""));
        assert!(written.contains("spkid=\"SP2\""));
        assert!(written.contains("Line one&lt;s/&gt;Line two"));

        let mut reread = Subtitle::empty();
        VocapiaSplit
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Line one\nLine two");
        assert_eq!(reread.paragraphs[0].actor, "SP2");
        assert_eq!(reread.paragraphs[1].text, "Second line");
    }

    #[test]
    fn vocapia_guard_failure_leaves_subtitle_untouched() {
        let mut subtitle = sample_subtitle();
        VocapiaSplit
            .load_subtitle(&mut subtitle, &lines("<doc/>"), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        let error = VocapiaSplit
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("<AudioDoc><SegmentList><SpeechSegment stime=\"1\""),
                "a.xml",
            )
            .unwrap_err();
        assert!(error.to_string().contains("unterminated"));
    }

    // -- VideoIndexerJson -------------------------------------------------------

    const VIDEO_INDEXER_FIXTURE: &str = r#"{
  "transcript": [
    {
      "id": 0,
      "text": "Hello<br />world",
      "instances": [ { "start": "00:00:01.5", "end": "00:00:03.250" } ]
    },
    {
      "id": 1,
      "text": "No instances here"
    },
    {
      "id": 2,
      "text": "Bad parts",
      "instances": [ { "start": "00:01", "end": "00:02" } ]
    },
    {
      "id": 3,
      "text": "Second",
      "instances": [ { "start": "01:02:03.004", "end": "01:02:05.5" },
                      { "start": "09:09:09.009", "end": "09:09:10.009" } ]
    }
  ]
}"#;

    #[test]
    fn video_indexer_loads_padded_millis_and_first_instance() {
        assert!(VideoIndexerJson.is_mine(&lines(VIDEO_INDEXER_FIXTURE), "a.json"));
        assert!(!VideoIndexerJson.is_mine(
            &lines(r#"{"results":[{"alternatives":[{"transcript":"x"}]}]}"#),
            "a.json"
        ));
        let mut subtitle = Subtitle::empty();
        VideoIndexerJson
            .load_subtitle(&mut subtitle, &lines(VIDEO_INDEXER_FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        // ".5" pads right to 500 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3250.0);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3723004.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            3725500.0
        );
    }

    #[test]
    fn video_indexer_writer_round_trips() {
        let written = VideoIndexerJson
            .to_text(&sample_subtitle(), String::new())
            .unwrap();
        assert!(written.contains("\"id\":0,"));
        assert!(written.contains("\"start\": \"00:00:01.000\""));
        assert!(VideoIndexerJson.is_mine(&lines(&written), "a.json"));
        let mut reread = Subtitle::empty();
        VideoIndexerJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        assert_eq!(reread.paragraphs[1].text, "Second <i>line</i>");
    }

    #[test]
    fn video_indexer_invalid_json_after_guard_is_an_error() {
        let error = VideoIndexerJson
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("{\"transcript\": [oops"),
                "a.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    // -- TranscriptiveJson -------------------------------------------------------

    const TRANSCRIPTIVE_FIXTURE: &str = r#"{
  "results": [
    {
      "alternatives": [
        {
          "transcript": "Hello world",
          "timestamps": [ ["Hello", 0.12, 0.5], ["world", "0,5", 1.25] ]
        },
        {
          "transcript": "No timestamps"
        }
      ]
    },
    {
      "alternatives": [
        {
          "timestamps": [ ["word", 2, 3] ]
        }
      ]
    }
  ]
}"#;

    #[test]
    fn transcriptive_loads_flattened_timestamps() {
        assert!(TranscriptiveJson.is_mine(&lines(TRANSCRIPTIVE_FIXTURE), "a.json"));
        assert!(!TranscriptiveJson.is_mine(&lines(VIDEO_INDEXER_FIXTURE), "a.json"));
        let mut subtitle = Subtitle::empty();
        TranscriptiveJson
            .load_subtitle(&mut subtitle, &lines(TRANSCRIPTIVE_FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            120.0
        );
        // Comma-decimal "0,5" parses mid-stream; the last number wins as end.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 1250.0);
    }

    #[test]
    fn transcriptive_is_load_only_and_guards_silently() {
        let error = TranscriptiveJson
            .to_text(&sample_subtitle(), String::new())
            .unwrap_err();
        assert!(error.to_string().contains("not implemented"));
        let mut subtitle = Subtitle::empty();
        TranscriptiveJson
            .load_subtitle(&mut subtitle, &lines(r#"{"something": []}"#), "a.json")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        TranscriptiveJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"alternatives": "not json at all"#),
                "a.json",
            )
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    // -- WistiaJson ---------------------------------------------------------------

    const WISTIA_FIXTURE: &str = r#"{
  "captions": [
    {
      "bcp47LanguageTag": "en",
      "hash": {
        "lines": [
          { "start": 0.17, "end": 0.62, "text": ["line 1", "line 2"] },
          { "start": 1, "end": 2.5, "text": "plain string" },
          { "start": "bad", "end": 3, "text": ["skip me"] }
        ]
      }
    },
    {
      "hash": { "lines": [ { "start": 9, "end": 10, "text": ["other track"] } ] }
    }
  ]
}"#;

    #[test]
    fn wistia_loads_first_track_array_and_string_text() {
        assert!(WistiaJson.is_mine(&lines(WISTIA_FIXTURE), "a.json"));
        assert!(!WistiaJson.is_mine(&lines(r#"{"captions": []}"#), "a.json"));
        let mut subtitle = Subtitle::empty();
        WistiaJson
            .load_subtitle(&mut subtitle, &lines(WISTIA_FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "line 1\nline 2");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            170.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 620.0);
        assert_eq!(subtitle.paragraphs[1].text, "plain string");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 2500.0);
    }

    #[test]
    fn wistia_writer_round_trips_and_loader_clears_first() {
        let written = WistiaJson
            .to_text(&sample_subtitle(), String::new())
            .unwrap();
        assert!(written.contains("\"bcp47LanguageTag\": \"en\""));
        assert!(written.contains("\"start\": 1,"));
        assert!(WistiaJson.is_mine(&lines(&written), "a.json"));
        let mut reread = sample_subtitle();
        WistiaJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "Second <i>line</i>");
        // The C# reader clears paragraphs even on guard failure.
        let mut cleared = sample_subtitle();
        WistiaJson
            .load_subtitle(&mut cleared, &lines("{}"), "a.json")
            .unwrap();
        assert!(cleared.paragraphs.is_empty());
    }

    #[test]
    fn wistia_invalid_json_after_guard_is_an_error() {
        let error = WistiaJson
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("{\"captions\": [{\"hash\": {\"lines\": [oops"),
                "a.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    // -- PodcastIndexer -------------------------------------------------------------

    const PODCAST_FIXTURE: &str = r#"{
  "version": "1.0.0",
  "segments": [
    { "speaker": "Ada", "startTime": 1.5, "endTime": 3, "body": "Hello\\nworld" },
    { "startTime": 4, "endTime": 5.25, "body": "No speaker" },
    { "speaker": "Bob", "startTime": 6, "body": "Missing end" },
    { "speaker": "Eve", "startTime": "bad", "endTime": 9, "body": "Bad start" }
  ]
}"#;

    #[test]
    fn podcast_loads_segments_and_speakers() {
        assert!(PodcastIndexer.is_mine(&lines(PODCAST_FIXTURE), "a.json"));
        assert!(!PodcastIndexer.is_mine(&lines(WISTIA_FIXTURE), "a.json"));
        let mut subtitle = Subtitle::empty();
        PodcastIndexer
            .load_subtitle(&mut subtitle, &lines(PODCAST_FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        assert_eq!(subtitle.paragraphs[0].actor, "Ada");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[1].actor, "");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 5250.0);
    }

    #[test]
    fn podcast_writer_round_trips_with_and_without_speaker() {
        let mut source = sample_subtitle();
        source.paragraphs[0].actor = "Ada".to_string();
        let written = PodcastIndexer.to_text(&source, String::new()).unwrap();
        assert!(written.contains("\"version\": \"1.0.0\""));
        assert!(written.contains("\"speaker\": \"Ada\""));
        // Only one speaker line: the second cue has no actor.
        assert_eq!(written.matches("\"speaker\"").count(), 1);
        assert!(PodcastIndexer.is_mine(&lines(&written), "a.json"));
        let mut reread = Subtitle::empty();
        PodcastIndexer
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].actor, "Ada");
        assert_eq!(reread.paragraphs[1].text, "Second <i>line</i>");
        assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn podcast_invalid_json_after_guard_is_an_error() {
        let error = PodcastIndexer
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("{\"segments\": [oops"),
                "a.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    // -- Gremots ---------------------------------------------------------------------

    const GREMOTS_FIXTURE: &str = "[{\"st\":1000,\"et\":2500.5,\"tt\":\"Hello<br />world\"},{\"st\":3000,\"et\":4000,\"tt\":\"Two\"},{\"st\":5000,\"tt\":\"missing et\"}]";

    #[test]
    fn gremots_loads_millisecond_times_and_decodes_text() {
        assert!(Gremots.is_mine(&lines(GREMOTS_FIXTURE), "a.gst"));
        assert!(!Gremots.is_mine(&lines("{\"st\":1}"), "a.gst"));
        assert!(!Gremots.is_mine(&lines(VIDEO_INDEXER_FIXTURE), "a.json"));
        let mut subtitle = Subtitle::empty();
        Gremots
            .load_subtitle(&mut subtitle, &lines(GREMOTS_FIXTURE), "a.gst")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.5);
    }

    #[test]
    fn gremots_writer_is_compact_and_round_trips() {
        let written = Gremots.to_text(&sample_subtitle(), String::new()).unwrap();
        assert_eq!(
            written,
            "[{\"st\":1000,\"et\":2500,\"tt\":\"Hello world\"},{\"st\":3000,\"et\":4200,\"tt\":\"Second <i>line</i>\"}]"
        );
        assert!(Gremots.is_mine(&lines(&written), "a.gst"));
        let mut reread = Subtitle::empty();
        Gremots
            .load_subtitle(&mut reread, &lines(&written), "a.gst")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "Second <i>line</i>");
    }

    #[test]
    fn gremots_guardless_and_malformed_inputs() {
        let mut subtitle = Subtitle::empty();
        Gremots
            .load_subtitle(&mut subtitle, &lines("[1,2,3]"), "a.gst")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        let error = Gremots
            .load_subtitle(&mut Subtitle::empty(), &lines("[{\"st\":1,"), "a.gst")
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    // -- TwentyThreeJsonEmbedWebSrt ----------------------------------------------------

    const EMBED_SRT: &str = "1\n00:00:01,000 --> 00:00:02,500\nHello world\n\n2\n00:00:03,000 --> 00:00:04,200\nSecond line\n";

    #[test]
    fn embed_web_srt_loads_the_inner_srt_document() {
        let escaped = EMBED_SRT.replace('\n', "\\n");
        let fixture = format!("{{\"data\": {{ \"websrt\" : \"{escaped}\" }} }}");
        assert!(TwentyThreeJsonEmbedWebSrt.is_mine(&lines(&fixture), "a.json"));
        // The plain TwentyThree embed shape (data as a string) must not claim.
        assert!(
            !TwentyThreeJsonEmbedWebSrt
                .is_mine(&lines(r#"{"data": "{\"timestamp_begin\": 1}"}"#), "a.json")
        );
        let mut subtitle = Subtitle::empty();
        TwentyThreeJsonEmbedWebSrt
            .load_subtitle(&mut subtitle, &lines(&fixture), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
    }

    #[test]
    fn embed_web_srt_writer_round_trips_and_flattens_tabs() {
        let mut source = sample_subtitle();
        source.paragraphs[0].text = "Tab\there".to_string();
        let written = TwentyThreeJsonEmbedWebSrt
            .to_text(&source, String::new())
            .unwrap();
        assert!(written.contains("\"websrt\" : \""));
        assert!(written.contains("Tab here"));
        assert!(TwentyThreeJsonEmbedWebSrt.is_mine(&lines(&written), "a.json"));
        let mut reread = Subtitle::empty();
        TwentyThreeJsonEmbedWebSrt
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Tab here");
    }

    #[test]
    fn embed_web_srt_missing_websrt_and_bad_json() {
        let mut subtitle = sample_subtitle();
        TwentyThreeJsonEmbedWebSrt
            .load_subtitle(&mut subtitle, &lines(r#"{"data": "plain"}"#), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        let error = TwentyThreeJsonEmbedWebSrt
            .load_subtitle(
                &mut Subtitle::empty(),
                &lines("{\"websrt\": [oops"),
                "a.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    // -- Ayato (binary) ------------------------------------------------------------------

    #[test]
    fn ayato_round_trips_through_binary_writer() {
        let mut source = sample_subtitle();
        source.paragraphs[1].text = "Multi\nline <i>cue</i>".to_string();
        let bytes = Ayato.to_bytes(&source).unwrap();
        assert_eq!(
            bytes.len(),
            AYATO_HEADER_LEN + 73 + "Hello world".len() + 73 + "Multi\u{1f}\u{7}line cue".len()
        );
        assert_eq!(
            &bytes[2088..2088 + "Microsoft Sans Serif".len()],
            b"Microsoft Sans Serif"
        );
        assert_eq!(bytes[AYATO_RECORD_START], 1);
        assert!(Ayato.is_mine_bytes(&bytes, "a.aya"));
        assert!(!Ayato.is_mine_bytes(&bytes, "a.srt"));
        assert!(!Ayato.is_mine_bytes(&bytes[..100], "a.aya"));

        let mut reread = Subtitle::empty();
        Ayato
            .load_subtitle_bytes(&mut reread, &bytes, "a.aya")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[1].text, "Multi\nline cue");
        // 1000 ms at 23.976 = 24 frames -> 1001 ms back.
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1001.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 2502.0);
    }

    #[test]
    fn ayato_detection_and_truncation_edges() {
        let bytes = Ayato.to_bytes(&sample_subtitle()).unwrap();
        let mut damaged = bytes.clone();
        damaged[AYATO_RECORD_START] = 0;
        assert!(!Ayato.is_mine_bytes(&damaged, "a.aya"));
        let mut subtitle = sample_subtitle();
        Ayato
            .load_subtitle_bytes(&mut subtitle, &damaged, "a.aya")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());

        let error = Ayato
            .load_subtitle_bytes(&mut Subtitle::empty(), &bytes[..100], "a.aya")
            .unwrap_err();
        assert!(error.to_string().contains("shorter"));
    }

    // -- Chk (binary) ----------------------------------------------------------------------

    /// A synthetic CHK file: 256-byte header, one time-code block (entry 0:
    /// frame 24 for 24 frames; later entries sequential), then text blocks.
    fn chk_fixture(text_blocks: &[(&[u8], u16)]) -> Vec<u8> {
        let mut bytes = vec![0u8; 256];
        bytes[0] = 0x1D;
        // Time-code block.
        let mut block = vec![0u8; 128];
        block[0] = 0x02;
        for entry in 0..15usize {
            let frame = 24u32 + (entry as u32) * 48;
            let start = 2 + entry * 8;
            block[start + 3] = (frame >> 16) as u8;
            block[start + 5] = ((frame >> 8) & 0xFF) as u8;
            block[start + 4] = (frame & 0xFF) as u8;
            block[start + 6] = 24;
        }
        bytes.extend_from_slice(&block);
        for (payload, number) in text_blocks {
            let mut text_block = vec![0u8; 128];
            text_block[0] = 1;
            text_block[2] = (payload.len() + 11) as u8;
            text_block[3] = (number >> 8) as u8;
            text_block[4] = (number & 0xFF) as u8;
            text_block[13..13 + payload.len()].copy_from_slice(payload);
            bytes.extend_from_slice(&text_block);
        }
        bytes
    }

    #[test]
    fn chk_detects_by_extension_and_first_byte() {
        let bytes = chk_fixture(&[(b"Hello\0", 1)]);
        assert!(Chk.is_mine_bytes(&bytes, "a.chk"));
        assert!(Chk.is_mine_bytes(&bytes, "a.CHK"));
        assert!(!Chk.is_mine_bytes(&bytes, "a.aya"));
        let mut damaged = bytes.clone();
        damaged[0] = 0x02;
        assert!(!Chk.is_mine_bytes(&damaged, "a.chk"));
        assert!(!Chk.is_mine_bytes(&[], "a.chk"));
    }

    #[test]
    fn chk_loads_timecodes_text_blocks_and_cp850() {
        // "W\x94rld" carries CP850 ö (0x94); the 0xFE marker splits lines.
        let mut second = b"AB".to_vec();
        second.push(0xFE);
        second.extend_from_slice(&[0, 0]);
        second.extend_from_slice(b"CD\0");
        let bytes = chk_fixture(&[(b"Hello\0", 1), (&second, 2), (b"W\x94rld\0", 3)]);
        let mut subtitle = Subtitle::empty();
        Chk.load_subtitle_bytes(&mut subtitle, &bytes, "a.chk")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        // 24 frames at 23.976 -> 1001 ms, +24 frames -> 2002 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1001.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2002.0);
        assert_eq!(subtitle.paragraphs[1].text, "AB\nCD");
        assert_eq!(subtitle.paragraphs[2].text, "Wörld");
        assert_eq!(subtitle.paragraphs[2].number, 3);
    }

    #[test]
    fn chk_font_codes_and_trailing_blank_removal() {
        let mut green = vec![2u8];
        green.extend_from_slice(b"Green\0");
        let bytes = chk_fixture(&[(b"First\0", 1), (&green, 2), (b" \0", 3)]);
        let mut subtitle = Subtitle::empty();
        Chk.load_subtitle_bytes(&mut subtitle, &bytes, "a.chk")
            .unwrap();
        // Whitespace-only trailing cue is removed.
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[1].text,
            "<font color=\"Green\">Green</font>"
        );
    }

    #[test]
    fn chk_writer_refuses_and_hostile_bytes_do_not_panic() {
        let error = Chk.to_bytes(&sample_subtitle()).unwrap_err();
        assert!(error.to_string().contains("Not implemented"));
        for bytes in [Vec::new(), vec![0x1D], vec![0x1D; 300], vec![0xFF; 1000]] {
            let mut subtitle = Subtitle::empty();
            let _ = Chk.load_subtitle_bytes(&mut subtitle, &bytes, "a.chk");
        }
        // A text block without a queued time code pairs with nothing.
        let mut header_only = vec![0u8; 256];
        header_only[0] = 0x1D;
        let mut text_block = vec![0u8; 128];
        text_block[0] = 1;
        text_block[13..19].copy_from_slice(b"Hello\0");
        header_only.extend_from_slice(&text_block);
        let mut subtitle = Subtitle::empty();
        Chk.load_subtitle_bytes(&mut subtitle, &header_only, "a.chk")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }
}
