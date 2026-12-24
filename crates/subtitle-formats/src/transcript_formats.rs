//! Wave 13 transcript subtitle formats — the twenty C# classes that read
//! machine transcripts (JSON, plain text, XML and the `.ted` container).
//!
//! C# references (in `Subtitle/src/libse/SubtitleFormats/`): `ClqttJson.cs`,
//! `GooglePlayJson.cs`, `HollyStarJson.cs`, `NVivoTranscript.cs`, `OtterAi.cs`,
//! `PodcastIndexer.cs`, `Speechmatics.cs`, `Ted20.cs`, `TranscriberXml.cs`,
//! `TranscriptiveJson.cs`, `TwentyThreeJson.cs`, `TwentyThreeJsonEmbed.cs`,
//! `TwentyThreeJsonEmbedWebSrt.cs`, `VideoIndexerJson.cs`, `VocapiaSplit.cs`,
//! `WhisperRaw.cs`, `WhisperRaw2.cs`, `WistiaJson.cs`, `YouTubeTranscript.cs`
//! and `YouTubeTranscriptOneLine.cs`, plus the shared helpers `Json.cs`,
//! `SubtitleFormat.cs`, `Common/SeJsonParser.cs`, `Common/TimeCode.cs` and
//! `Common/Utilities.cs`.
//!
//! Documented differences from the C# implementation, shared by every format
//! in this module:
//!
//! - The C# base `IsMine` loads the file and counts paragraphs; the crate
//!   convention is a lightweight content-based `is_mine` instead, so each
//!   format claims a sample by its own shape (see the per-format docs).
//! - JSON is parsed with the strict dependency-free parser copied from
//!   [`crate::aws_transcribe_json`]. `SeJsonParser` in C# is a lenient
//!   character scanner: it accepts escapes that are not valid JSON (which
//!   `Regex.Unescape` then decodes, as in `ClqttJson`) and tolerates some
//!   malformed documents. The port rejects those documents with
//!   [`FormatError::LoadFailed`] instead of reading them.
//! - The `SeJsonParser` getters (`GetFirstObject`,
//!   `GetArrayElementsByName`, `GetAllTagsByNameAsStrings`,
//!   `GetRootElements`) are emulated over the parsed tree with document-order
//!   lookup, so a nested key shadows a later top-level one exactly as the raw
//!   character scan does. Their quirks on non-well-formed shapes (a numeric
//!   array captured twice, an object-valued tag read as an empty string) are
//!   not reproduced; only the shapes the real files use are supported.
//! - `Json.DecodeJsonText` runs on the already-decoded string (the JSON
//!   parser decodes escapes up front, like the C# parser's callers feeding it
//!   raw text): `<br />`, `<br>` and `<br/>` placeholders and literal
//!   backslash `r`/`n` sequences still become line breaks, and line breaks
//!   are normalized to `\n` exactly as the C# `SplitToLines`/`AppendLine`
//!   round trip does. C# writes those with `Environment.NewLine`
//!   (`\r\n` on Windows); the crate convention is `\n` everywhere.
//! - Culture-sensitive C# parsing (`double.Parse`, `int.Parse`,
//!   `long.TryParse` under a comma-decimal culture) is parsed invariantly;
//!   numeric fields are parsed as `f64` first and only then converted, so a
//!   field C# rejects (`from: "1.5"`) can still be rejected here by the
//!   integer check while a leading-zero field (`"007"`) parses the same.
//! - Character offsets that C# counts as UTF-16 code units (`ClqttJson`
//!   italic styles) are counted as Unicode scalar values (Rust `char`s) here;
//!   the two differ only for text outside the basic multilingual plane.
//! - Writers use `\n` (crate convention) where the C# writer used
//!   `Environment.NewLine` or `XmlWriter`'s `\r\n`, and the skipped C# passes
//!   are named in each format's own documentation.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{self, DEFAULT_FRAME_RATE, NEWLINE};
use crate::{FormatError, SubtitleFormat};

/// The maximum nesting depth the JSON parser walks before refusing a document.
const MAX_JSON_DEPTH: usize = 64;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// The C# `SubtitleFormat.ConcatLines`: the lines concatenated with no
/// separator (the caller already split away the line endings).
fn concat_lines(lines: &[String]) -> String {
    lines.concat()
}

/// The C# `Json.DecodeJsonText`, run on an already-decoded string.
///
/// The placeholder and backslash replaces match the C# order; the final
/// `SplitToLines`/`AppendLine` round trip normalizes every line-break variant
/// to `\n`.
fn decode_json_text(input: &str) -> String {
    let replaced = input
        .replace("<br />", NEWLINE)
        .replace("<br>", NEWLINE)
        .replace("<br/>", NEWLINE)
        .replace("\\r\\n", NEWLINE)
        .replace("\\n", NEWLINE);
    text::split_lines(&replaced).join(NEWLINE)
}

/// The C# `Json.EncodeJsonText` with its default `<br />` line-break
/// placeholder.
fn encode_json_text(input: &str) -> String {
    encode_json_text_with(input, "<br />")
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

/// The C# `(long)Math.Round(value)` — .NET rounds midpoint to even.
fn round_to_even(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round();
    let floor = value.floor();
    if (rounded - floor).abs() == 0.5 {
        // Midpoint: pick the even neighbour.
        let even = if (floor as i64) % 2 == 0 {
            floor
        } else {
            floor + 1.0
        };
        even as i64
    } else {
        rounded as i64
    }
}

/// The C# invariant-culture `double.ToString()` for a millisecond field.
fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    // .NET prints the shortest round-trip decimal without an exponent for the
    // ranges a time code lives in; so does Rust's `f64` `Display`.
    value.to_string()
}

/// Parse a numeric string field (`int.Parse`/`long.TryParse` on the raw
/// tag text): trimmed, invariant, integer only.
fn parse_integer(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

/// Parse a floating field (`Double.Parse` on the raw tag text): trimmed,
/// invariant, no thousands separators.
fn parse_double(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

// ---------------------------------------------------------------------------
// Shared JSON value model (copied from `aws_transcribe_json`, extended with
// the document-order lookups the C# `SeJsonParser` getters emulate)
// ---------------------------------------------------------------------------

/// One parsed JSON value. Object entries keep document order so a lookup
/// finds the first matching tag in the same place the C# character scan
/// does.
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
    /// Parse a complete document, refusing trailing content or excess depth.
    fn parse(text: &str) -> Option<Json> {
        let mut parser = JsonParser {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        };
        parser.skip_whitespace();
        let value = parser.parse_value(0)?;
        parser.skip_whitespace();
        if parser.pos != parser.bytes.len() {
            return None;
        }
        Some(value)
    }

    /// The first key `name` in document order whose value is a string or a
    /// number — the C# `SeJsonParser.GetFirstObject`: booleans, nulls and
    /// missing tags read as an empty string, containers are descended into
    /// and their contents scanned as the raw scan does.
    fn first_scalar(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => {
                for (key, value) in entries {
                    match value {
                        Json::String(_) | Json::Number(_) if key == name => return Some(value),
                        _ => {
                            if let Some(found) = value.first_scalar(name) {
                                return Some(found);
                            }
                        }
                    }
                }
                None
            }
            Json::Array(items) => items.iter().find_map(|value| value.first_scalar(name)),
            _ => None,
        }
    }

    /// Every scalar value stored under `name`, in document order — the C#
    /// `SeJsonParser.GetAllTagsByNameAsStrings` (booleans read as
    /// `"true"`/`"false"`, null as an empty string).
    fn all_scalars(&self, name: &str, out: &mut Vec<String>) {
        match self {
            Json::Object(entries) => {
                for (key, value) in entries {
                    match value {
                        Json::String(text) if key == name => out.push(text.clone()),
                        Json::Number(number) if key == name => out.push(format_number(*number)),
                        Json::Bool(flag) if key == name => {
                            out.push(if *flag { "true" } else { "false" }.to_string());
                        }
                        Json::Null if key == name => out.push(String::new()),
                        _ => value.all_scalars(name, out),
                    }
                }
            }
            Json::Array(items) => {
                for value in items {
                    value.all_scalars(name, out);
                }
            }
            _ => {}
        }
    }

    /// The elements of the first array stored under `name`, in document
    /// order — the C# `SeJsonParser.GetArrayElementsByName` for the array
    /// shapes the real files use; a scalar stored under `name` reads as a
    /// one-element list, as the C# string branch does.
    fn array_elements(&self, name: &str) -> Vec<&Json> {
        match self.first(&key_is(name)) {
            Some(Json::Array(items)) => items.iter().collect(),
            Some(scalar @ (Json::String(_) | Json::Number(_) | Json::Bool(_) | Json::Null)) => {
                vec![scalar]
            }
            _ => Vec::new(),
        }
    }

    /// The first value stored under `key`, searching nested values in
    /// document order.
    fn lookup(&self, key: &str) -> Option<&Json> {
        self.first(&key_is(key))
    }

    /// The first entry whose key satisfies `predicate`, searching nested
    /// values in document order.
    fn first(&self, predicate: &dyn Fn(&str) -> bool) -> Option<&Json> {
        match self {
            Json::Object(entries) => {
                for (key, value) in entries {
                    if predicate(key) {
                        return Some(value);
                    }
                    if let Some(found) = value.first(predicate) {
                        return Some(found);
                    }
                }
                None
            }
            Json::Array(items) => items.iter().find_map(|value| value.first(predicate)),
            _ => None,
        }
    }

    /// The direct members of an object (document order); empty for anything
    /// else — the C# `SeJsonParser.GetRootElements` on an object.
    fn members(&self) -> &[(String, Json)] {
        match self {
            Json::Object(entries) => entries,
            _ => &[],
        }
    }

    /// The elements of an array (document order); empty for anything else —
    /// the C# `GetRootElements` on an array.
    fn elements(&self) -> &[Json] {
        match self {
            Json::Array(items) => items,
            _ => &[],
        }
    }

    /// The C# `SeJsonParser.GetFirstObject` result as a string: the string
    /// value or the raw number text, an empty string for anything else.
    fn scalar_text(&self, name: &str) -> String {
        match self.first_scalar(name) {
            Some(Json::String(text)) => text.clone(),
            Some(Json::Number(number)) => format_number(*number),
            _ => String::new(),
        }
    }
}

fn key_is(name: &str) -> impl Fn(&str) -> bool + '_ {
    move |key: &str| key == name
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

    /// Parse a string starting at its opening quote, decoding every standard
    /// JSON escape including `\uXXXX` and surrogate pairs.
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
                                // A high surrogate must be followed by `\uXXXX`
                                // carrying the low surrogate.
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
        if !value.is_finite() {
            return None;
        }
        Some(Json::Number(value))
    }
}

// ---------------------------------------------------------------------------
// CLQTT JSON
// ---------------------------------------------------------------------------

/// The C# `ClqttJson` (`.clqtt`, `Name = "CLQTT JSON"`).
///
/// Detection is content based: the C# `IsMine` is the load-based base
/// implementation wrapped in a `try/catch`, which the crate's lightweight
/// convention replaces with the `"events"` + `"eventType"` shape the real
/// files carry.
///
/// Divergences beyond the module-wide ones:
///
/// - `ToText` returns `Err(FormatError::SerializeFailed)` where the C#
///   writer returns the literal string `"Not implemented"` (the C# format is
///   read-only).
/// - The C# `Regex.Unescape` over the raw `txt` value is already done by the
///   JSON parser; non-JSON escapes it would decode (`\x41`, octal) are
///   rejected as malformed JSON instead.
/// - `FixOverlappingDisplayTimes` and `RecalculateDisplayTimes` do not run;
///   no time fixer is part of this port.
#[derive(Debug)]
pub struct ClqttJson;

impl ClqttJson {
    fn load_document(text: &str) -> Result<Subtitle, FormatError> {
        let root = Json::parse(text)
            .ok_or_else(|| FormatError::LoadFailed("invalid JSON document".to_string()))?;

        let mut frame_rate = DEFAULT_FRAME_RATE;
        let meta = root
            .members()
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("meta"))
            .map(|(_, value)| value);
        if let Some(meta) = meta {
            let time_format = meta.scalar_text("timeFormat");
            if !time_format.eq_ignore_ascii_case("FRAMES") {
                return Err(FormatError::LoadFailed(format!(
                    "Unknown time format '{time_format}'"
                )));
            }
            let fps = meta.scalar_text("fps");
            frame_rate = if fps.eq_ignore_ascii_case("FPS_2397") {
                24000.0 / 1001.0
            } else if fps.eq_ignore_ascii_case("FPS_2997") {
                30000.0 / 1001.0
            } else if fps.eq_ignore_ascii_case("FPS_5994") {
                60000.0 / 1001.0
            } else {
                // `double.Parse(fps.Replace("FPS_", "")) / 100`, silent fail
                // keeps the default frame rate.
                fps.replace("FPS_", "")
                    .trim()
                    .parse::<f64>()
                    .map(|value| value / 100.0)
                    .unwrap_or(frame_rate)
            };
        }

        let events = root
            .members()
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("events"))
            .map(|(_, value)| value)
            .ok_or_else(|| FormatError::LoadFailed("Element 'events' not found.".to_string()))?;
        // `GetRootElements` on the raw `events` value yields the array
        // elements (an object value yields its members; a scalar yields
        // nothing and the C# scan reports no `events` element).
        let event_values: Vec<&Json> = match events {
            Json::Array(items) => items.iter().collect(),
            Json::Object(entries) => entries.iter().map(|(_, value)| value).collect(),
            _ => {
                return Err(FormatError::LoadFailed(
                    "Element 'events' not found.".to_string(),
                ));
            }
        };

        let mut subtitle = Subtitle::empty();
        for (index, event) in event_values.iter().enumerate() {
            let number = index + 1;
            let wrap = |message: String| {
                FormatError::LoadFailed(format!("Parse error in event #{number}: {message}"))
            };

            let kind = event.scalar_text("eventType");
            if !kind.eq_ignore_ascii_case("TIMED_TEXT_EVENT") {
                return Err(wrap(format!("Unknown type of event #{number}: '{kind}'")));
            }

            let start_text = event.scalar_text("start");
            let end_text = event.scalar_text("end");
            let text_value = event.scalar_text("txt");
            let region = event.scalar_text("rgn");
            let styles = event.array_elements("styles");

            let mut annotations = Vec::new();
            if let Some((_, annotation_element)) = event
                .members()
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("annotations"))
            {
                for annotation in annotation_element.elements() {
                    let description = annotation.scalar_text("description");
                    annotations.push(decode_json_text(&description));
                }
            }

            if start_text.is_empty() || end_text.is_empty() {
                continue;
            }
            let start = parse_double(&start_text)
                .ok_or_else(|| wrap(format!("Could not parse '{start_text}' as a number")))?;
            let end = parse_double(&end_text)
                .ok_or_else(|| wrap(format!("Could not parse '{end_text}' as a number")))?;

            let mut sub_text = text_value;
            for style in styles {
                if !style.scalar_text("type").eq_ignore_ascii_case("italic") {
                    continue;
                }
                let from = parse_integer(&style.scalar_text("from"))
                    .and_then(|value| usize::try_from(value).ok())
                    .ok_or_else(|| {
                        wrap(format!(
                            "Parse error in style: {}",
                            style.scalar_text("from")
                        ))
                    })?;
                let to = parse_integer(&style.scalar_text("to"))
                    .and_then(|value| usize::try_from(value).ok())
                    .ok_or_else(|| {
                        wrap(format!("Parse error in style: {}", style.scalar_text("to")))
                    })?;
                // C# `Substring` throws when the range is outside the text;
                // the catch rethrows it as a parse error.
                let chars: Vec<char> = sub_text.chars().collect();
                if from > chars.len() || to > chars.len() || to < from {
                    return Err(wrap(
                        "Parse error in style: range outside the text".to_string(),
                    ));
                }
                let mut styled = String::new();
                styled.extend(&chars[..from]);
                styled.push_str("<i>");
                styled.extend(&chars[from..to]);
                styled.push_str("</i>");
                styled.extend(&chars[to..]);
                sub_text = styled;
            }

            let prefix = if region.eq_ignore_ascii_case("top") {
                "{\\an8}"
            } else {
                ""
            };
            let paragraph_text = format!("{prefix}{}", decode_json_text(&sub_text));

            let mut paragraph = Paragraph::new(
                0,
                paragraph_text,
                TimeCode::new(text::frames_to_milliseconds_at(start, frame_rate)),
                TimeCode::new(text::frames_to_milliseconds_at(end, frame_rate)),
            );
            paragraph.region = region;
            if !annotations.is_empty() {
                paragraph.bookmark = annotations.join("\n\n");
            }
            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(subtitle)
    }
}

impl SubtitleFormat for ClqttJson {
    fn extension(&self) -> &str {
        "clqtt"
    }

    fn name(&self) -> &str {
        "CLQTT JSON"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines);
        text.contains("\"events\"")
            && (text.contains("\"eventType\"") || text.contains("TIMED_TEXT_EVENT"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = concat_lines(lines);
        let text = text.trim_start();
        if !text.contains("\"events\"") {
            return Ok(());
        }
        let loaded = Self::load_document(text)?;
        subtitle.paragraphs = loaded.paragraphs;
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "CLQTT JSON writer is not implemented".to_string(),
        ))
    }
}

#[cfg(test)]
mod clqtt_tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"{
  "meta": { "timeFormat": "FRAMES", "fps": "FPS_2397" },
  "events": [
    {
      "eventType": "TIMED_TEXT_EVENT",
      "start": 24,
      "end": 48,
      "txt": "Hello\nworld",
      "rgn": "top",
      "styles": [ { "type": "italic", "from": 0, "to": 5 } ],
      "annotations": [ { "description": "note" } ]
    },
    {
      "eventType": "TIMED_TEXT_EVENT",
      "start": 72,
      "end": 96,
      "txt": "Second line",
      "rgn": "bottom"
    }
  ]
}"#;

    #[test]
    fn detection_requires_the_events_and_event_type_shape() {
        assert!(ClqttJson.is_mine(&lines(FIXTURE), "a.clqtt"));
        assert!(!ClqttJson.is_mine(&lines(r#"{"events": []}"#), "a.json"));
        assert!(!ClqttJson.is_mine(&lines(r#"{"items": [], "alternatives": []}"#), "a.json"));
        assert!(!ClqttJson.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), "a.srt"));
    }

    #[test]
    fn a_fixture_loads_frames_at_the_meta_frame_rate() {
        let mut subtitle = Subtitle::empty();
        ClqttJson
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "a.clqtt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        // 24 frames at 24000/1001 -> 1001 ms, 48 frames -> 2002 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1001.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2002.0);
        assert_eq!(subtitle.paragraphs[0].text, "{\\an8}<i>Hello</i>\nworld");
        assert_eq!(subtitle.paragraphs[0].region, "top");
        assert_eq!(subtitle.paragraphs[0].bookmark, "note");
        assert_eq!(subtitle.paragraphs[1].text, "Second line");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3003.0
        );
    }

    #[test]
    fn a_top_region_prefixes_the_an8_tag_and_style_bounds_fail() {
        // Without a `meta` block the times stay in frames at the default
        // 23.976 rate (24000/1001 for the calculation).
        let document = r#"{"events":[{"eventType":"TIMED_TEXT_EVENT","start":24,"end":48,"txt":"abc","rgn":"TOP"}]}"#;
        let mut subtitle = Subtitle::empty();
        ClqttJson
            .load_subtitle(&mut subtitle, &lines(document), "a.clqtt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "{\\an8}abc");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1001.0
        );

        let bad_style = r#"{"events":[{"eventType":"TIMED_TEXT_EVENT","start":1,"end":2,"txt":"abc","styles":[{"type":"italic","from":0,"to":99}]}]}"#;
        let error = ClqttJson
            .load_subtitle(&mut Subtitle::empty(), &lines(bad_style), "a.clqtt")
            .unwrap_err();
        assert!(error.to_string().contains("Parse error in event #1"));
    }

    #[test]
    fn malformed_shapes_are_load_errors_or_a_silent_skip() {
        let mut subtitle = Subtitle::empty();
        let error = ClqttJson
            .load_subtitle(&mut subtitle, &lines(r#"{"events": "oops"}"#), "a.clqtt")
            .unwrap_err();
        assert!(error.to_string().contains("not found"));

        let error = ClqttJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"meta":{"timeFormat":"MILLIS"},"events":[]}"#),
                "a.clqtt",
            )
            .unwrap_err();
        assert!(error.to_string().contains("Unknown time format"));

        // No "events" tag at all: the C# loader returns without touching the
        // subtitle.
        ClqttJson
            .load_subtitle(&mut subtitle, &lines(r#"{"a":1}"#), "a.clqtt")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());

        // Unknown event type reports the event number.
        let error = ClqttJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"events":[{"eventType":"OTHER","start":1,"end":2,"txt":"x"}]}"#),
                "a.clqtt",
            )
            .unwrap_err();
        assert!(error.to_string().contains("Unknown type of event #1"));
    }

    #[test]
    fn the_writer_reports_itself_as_unimplemented() {
        let error = ClqttJson
            .to_text(&Subtitle::empty(), String::new())
            .unwrap_err();
        assert!(error.to_string().contains("not implemented"));
    }
}

// ---------------------------------------------------------------------------
// Google Play json
// ---------------------------------------------------------------------------

/// The C# `GooglePlayJson` (`.json`, `Name = "Google Play json"`).
///
/// Detection is content based: the C# `IsMine` is the load-based base
/// implementation; the port claims the `{` + `"events"` + `"tStartMs"` shape.
///
/// Divergences beyond the module-wide ones:
///
/// - The C# loader runs `FixOverlappingDisplayTimes` after loading; that
///   pass is not part of this port, so overlapping cues stay as written.
/// - `double.TryParse(..., NumberStyles.AllowDecimalPoint, ...)`: only
///   digits and a single `.` parse, with no sign, exponent or surrounding
///   whitespace (and `,` replaced by `.` first), exactly as the C# number
///   style allows.
#[derive(Debug)]
pub struct GooglePlayJson;

/// The C# `NumberStyles.AllowDecimalPoint` parsing after the `,` → `.`
/// replacement: digits with at most one `.`, no sign, no exponent, no
/// whitespace.
fn parse_decimal_point_only(text: &str) -> Option<f64> {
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
    let normalized = if text.starts_with('.') {
        format!("0{text}")
    } else if text.ends_with('.') {
        format!("{text}0")
    } else {
        text.to_string()
    };
    normalized.parse::<f64>().ok()
}

/// A `tStartMs`/`dDurationMs` tag: the C# `ToString()` of the dictionary
/// value (a string as written, a number in the current culture) with `,`
/// replaced by `.`, parsed with [`parse_decimal_point_only`].
fn parse_tag_double(value: &Json) -> Option<f64> {
    let raw = match value {
        Json::String(text) => text.replace(',', "."),
        Json::Number(number) => format_number(*number),
        _ => return None,
    };
    parse_decimal_point_only(&raw)
}

impl SubtitleFormat for GooglePlayJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "Google Play json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines);
        let trimmed = text.trim_start();
        trimmed.starts_with('{') && text.contains("\"events\"") && text.contains("\"tStartMs\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all_text = concat_lines(lines).trim().to_string();
        // Without an `events` array there is nothing to find: skip the full
        // parse (this runs for every json file in format detection), and a
        // document that does not parse as an object is skipped the same way
        // the C# `ParserException`/`as` cast does.
        if !all_text.starts_with('{') || !all_text.contains("\"events\"") {
            return Ok(());
        }
        let root = match Json::parse(&all_text) {
            Some(root @ Json::Object(_)) => root,
            _ => return Ok(()),
        };
        let events = match root.lookup("events") {
            Some(Json::Array(items)) => items,
            _ => return Ok(()),
        };

        let mut loaded = Subtitle::empty();
        for group in events {
            let entries = group.members();
            if entries.is_empty() {
                continue;
            }
            let mut text = String::new();
            let mut start = -1.0f64;
            let mut duration = -1.0f64;
            for (key, value) in entries {
                match key.as_str() {
                    "segs" => {
                        if let Json::Array(segments) = value {
                            for segment in segments {
                                if let Some(utf8) =
                                    segment.members().iter().find_map(|(tag, tag_value)| {
                                        (tag == "utf8").then(|| match tag_value {
                                            Json::String(text) => text.clone(),
                                            Json::Number(number) => format_number(*number),
                                            _ => String::new(),
                                        })
                                    })
                                {
                                    text.push(' ');
                                    text.push_str(&text::split_lines(&utf8).join(NEWLINE));
                                }
                            }
                        }
                    }
                    "tStartMs" => {
                        if let Some(parsed) = parse_tag_double(value) {
                            start = parsed;
                        }
                    }
                    "dDurationMs" => {
                        if let Some(parsed) = parse_tag_double(value) {
                            duration = parsed;
                        }
                    }
                    _ => {}
                }
            }

            let sub_text = text
                .replace("  ", " ")
                .replace(&format!("{NEWLINE}  "), NEWLINE)
                .trim()
                .to_string();
            if !sub_text.is_empty() && duration > 0.0 {
                loaded.paragraphs.push(Paragraph::new(
                    0,
                    sub_text,
                    TimeCode::new(start),
                    TimeCode::new(start + duration),
                ));
            }
        }

        for (index, paragraph) in loaded.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.paragraphs = loaded.paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{\n  \"events\": [ ");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            sb.push_str(if index > 0 { ", {\n" } else { "  {\n" });
            sb.push_str(&format!(
                "    \"tStartMs\": {},\n",
                format_number(paragraph.start_time.total_milliseconds())
            ));
            sb.push_str(&format!(
                "    \"dDurationMs\": {},\n",
                format_number(
                    paragraph.end_time.total_milliseconds()
                        - paragraph.start_time.total_milliseconds()
                )
            ));
            sb.push_str("    \"segs\": [ {\n");
            sb.push_str(&format!(
                "      \"utf8\": \"{}\"\n",
                encode_json_text(&paragraph.text).replace("<br />", "\\n")
            ));
            sb.push_str("    } ]\n");
            sb.push_str("  }");
        }
        sb.push_str("]\n}\n");
        Ok(sb.trim().to_string())
    }
}

#[cfg(test)]
mod google_play_tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"{
  "events": [
    {
      "tStartMs": 1000,
      "dDurationMs": 1500,
      "segs": [ { "utf8": "Hello" }, { "utf8": "world" } ]
    },
    {
      "tStartMs": 3000,
      "dDurationMs": 2000,
      "segs": [ { "utf8": "Second\nline" } ]
    }
  ]
}"#;

    #[test]
    fn detection_requires_the_events_and_tstartms_shape() {
        assert!(GooglePlayJson.is_mine(&lines(FIXTURE), "a.json"));
        assert!(!GooglePlayJson.is_mine(&lines(r#"{"events": []}"#), "a.json"));
        assert!(!GooglePlayJson.is_mine(
            &lines(r#"{"results":{"items":[{"alternatives":[]}]}}"#),
            "a.json"
        ));
        assert!(!GooglePlayJson.is_mine(
            &lines(r#"{"eventType":"TIMED_TEXT_EVENT","events":[]}"#),
            "a.json"
        ));
    }

    #[test]
    fn a_fixture_loads_segments_and_appends_a_space_per_segment() {
        let mut subtitle = Subtitle::empty();
        GooglePlayJson
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 5000.0);
    }

    #[test]
    fn malformed_documents_silently_load_nothing() {
        let mut subtitle = Subtitle::empty();
        GooglePlayJson
            .load_subtitle(&mut subtitle, &lines("[{\"tStartMs\": 1}]"), "a.json")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        GooglePlayJson
            .load_subtitle(&mut subtitle, &lines("{\"events\": {}}"), "a.json")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        // No duration, no cue (the C# `dur > 0` guard).
        GooglePlayJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"events":[{"tStartMs":5,"segs":[{"utf8":"x"}]}]}"#),
                "a.json",
            )
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn the_writer_matches_the_csharp_shape() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello\nworld",
                TimeCode::new(1000.0),
                TimeCode::new(2500.0),
            ),
            Paragraph::new(2, "Two", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ]);
        let written = GooglePlayJson.to_text(&subtitle, String::new()).unwrap();
        let expected = concat!(
            "{\n",
            "  \"events\": [   {\n",
            "    \"tStartMs\": 1000,\n",
            "    \"dDurationMs\": 1500,\n",
            "    \"segs\": [ {\n",
            "      \"utf8\": \"Hello\\nworld\"\n",
            "    } ]\n",
            "  }, {\n",
            "    \"tStartMs\": 3000,\n",
            "    \"dDurationMs\": 1000,\n",
            "    \"segs\": [ {\n",
            "      \"utf8\": \"Two\"\n",
            "    } ]\n",
            "  }]\n",
            "}"
        );
        assert_eq!(written, expected);
    }

    #[test]
    fn a_round_trip_keeps_text_and_times() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Quote \" and\nnewline",
            TimeCode::new(1250.0),
            TimeCode::new(3750.0),
        )]);
        let written = GooglePlayJson.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        GooglePlayJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Quote \" and\nnewline");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3750.0);
    }
}

// ---------------------------------------------------------------------------
// HoliStar Json
// ---------------------------------------------------------------------------

/// The C# `HollyStarJson` (`.json`, `Name = "HoliStar Json"`).
///
/// Detection is content based: the C# `IsMine` is the load-based base
/// implementation; the port claims the `"SubtitleLanguages"` +
/// `"SubtitleItems"` shape.
///
/// Divergences beyond the module-wide ones:
///
/// - The C# writer picks its language with
///   `LanguageAutoDetect.AutoDetectGoogleLanguage` (script analysis over the
///   paragraph texts, `?? "en"`); the port uses the first paragraph's
///   `language` field and falls back to `"en"`. The `CultureInfo` English and
///   native names are always the C# invalid-culture fallback `"unknown"`
///   (the port carries no culture table).
/// - `GetAllTagsByNameAsStrings` returns raw (still escaped) tag text in C#;
///   the port returns the JSON-decoded value. `ShowTime`/`HideTime` are
///   digits in real files, so only a `ClassName` carrying escapes differs.
/// - Array-valued tags are not counted by `GetAllTagsByNameAsStrings` in the
///   port: the C# scan pushes them under a `name_array_value` key that never
///   matches, so the two agree there after all; a string tag under the name
///   counts once, as in C#.
#[derive(Debug)]
pub struct HollyStarJson;

impl HollyStarJson {
    /// The writer header: the C# raw literal with `'` → `"` and the
    /// language placeholders replaced.
    fn header(language: &str) -> String {
        format!(
            "\n{{\n    \"SubtitleLanguages\": [\n        {{\n            \
             \"IsForced\": false,\n            \"ClassName\": \"{language}\",\n            \
             \"Name\": \"unknown\",\n            \"NativeName\": \"unknown\",\n            \
             \"SubtitleItems\": ["
        )
    }

    /// The writer footer: the C# raw literal with `'` → `"`.
    const FOOTER: &'static str = "\n            ],\n            \"ReturnCode\": {\n                \"Id\": 1,\n                \"Code\": \"SUCCESS\"\n            }\n        }\n    ]\n}";
}

impl SubtitleFormat for HollyStarJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "HoliStar Json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = concat_lines(lines);
        text.contains("\"SubtitleLanguages\"") && text.contains("\"SubtitleItems\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all_text = concat_lines(lines);
        let index_of_main_tag = match all_text.find("\"SubtitleLanguages\"") {
            Some(index) => index,
            None => return Ok(()),
        };
        // C#: `allText.Remove(indexOfMainTag).LastIndexOf('{')`.
        let start_index = match all_text[..index_of_main_tag].rfind('{') {
            Some(index) => index,
            None => return Ok(()),
        };
        let root = Json::parse(&all_text[start_index..])
            .ok_or_else(|| FormatError::LoadFailed("invalid JSON document".to_string()))?;

        for item in root.array_elements("SubtitleItems") {
            let text_lines = item.array_elements("TextLines");
            let mut show_times = Vec::new();
            item.all_scalars("ShowTime", &mut show_times);
            let mut hide_times = Vec::new();
            item.all_scalars("HideTime", &mut hide_times);
            if text_lines.is_empty() || show_times.len() != 1 || hide_times.len() != 1 {
                continue;
            }
            let (Some(start_ms), Some(end_ms)) =
                (parse_integer(&show_times[0]), parse_integer(&hide_times[0]))
            else {
                continue;
            };

            let mut text = String::new();
            for line in &text_lines {
                match *line {
                    Json::String(value) => text.push_str(&decode_json_text(value)),
                    Json::Number(number) => {
                        text.push_str(&decode_json_text(&format_number(*number)));
                    }
                    _ => {}
                }
                text.push_str(NEWLINE);
            }
            let mut paragraph = Paragraph::new(
                0,
                text.trim().to_string(),
                TimeCode::new(start_ms as f64),
                TimeCode::new(end_ms as f64),
            );
            let mut class_names = Vec::new();
            item.all_scalars("ClassName", &mut class_names);
            if class_names.len() == 1 {
                paragraph.language = class_names[0].clone();
            }
            subtitle.add_paragraph(paragraph);
        }

        subtitle.remove_empty_lines();
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let language = subtitle
            .paragraphs
            .first()
            .map(|paragraph| paragraph.language.as_str())
            .filter(|language| !language.is_empty())
            .unwrap_or("en");

        let mut sb = String::new();
        sb.push_str(&Self::header(language));
        sb.push_str(NEWLINE);

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                sb.push_str("\t\t,");
                sb.push_str(NEWLINE);
            }
            sb.push_str("\t\t{");
            sb.push_str(NEWLINE);
            sb.push_str("\t\t\t\"TextLines\": [");
            sb.push_str(NEWLINE);
            let lines = text::split_lines(&paragraph.text);
            for (line_index, line) in lines.iter().enumerate() {
                sb.push_str("\t\t\t\"");
                sb.push_str(&encode_json_text(line));
                sb.push('"');
                if line_index < lines.len() - 1 {
                    sb.push(',');
                }
                sb.push_str(NEWLINE);
            }
            sb.push_str("\t\t\t],");
            sb.push_str(NEWLINE);
            sb.push_str(&format!("\t\t\t\"ClassName\": \"{language}\", "));
            sb.push_str(NEWLINE);
            sb.push_str(&format!(
                "\t\t\t\"ShowTime\": {}, ",
                round_to_even(paragraph.start_time.total_milliseconds())
            ));
            sb.push_str(NEWLINE);
            sb.push_str(&format!(
                "\t\t\t\"HideTime\": {}",
                round_to_even(paragraph.end_time.total_milliseconds())
            ));
            sb.push_str(NEWLINE);
            sb.push_str("\t\t}");
            sb.push_str(NEWLINE);
        }

        sb.push_str(Self::FOOTER);
        Ok(sb.trim().to_string())
    }
}

#[cfg(test)]
mod holly_star_tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"{
    "SubtitleLanguages": [
        {
            "IsForced": false,
            "ClassName": "en",
            "Name": "English",
            "NativeName": "English",
            "SubtitleItems": [
                {
                    "TextLines": ["Hello", "world"],
                    "ClassName": "en",
                    "ShowTime": 1000,
                    "HideTime": 2500
                },
                {
                    "TextLines": ["Second"],
                    "ClassName": "fr",
                    "ShowTime": 3000,
                    "HideTime": 4000
                }
            ]
        }
    ]
}"#;

    #[test]
    fn detection_requires_the_subtitle_languages_shape() {
        assert!(HollyStarJson.is_mine(&lines(FIXTURE), "a.json"));
        assert!(!HollyStarJson.is_mine(&lines(r#"{"SubtitleLanguages": []}"#), "a.json"));
        assert!(!HollyStarJson.is_mine(&lines(r#"{"events": [], "tStartMs": 1}"#), "a.json"));
        assert!(!HollyStarJson.is_mine(&lines(r#"{"items": []}"#), "a.json"));
    }

    #[test]
    fn a_fixture_loads_text_lines_and_languages() {
        let mut subtitle = Subtitle::empty();
        HollyStarJson
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        assert_eq!(subtitle.paragraphs[0].language, "en");
        assert_eq!(subtitle.paragraphs[1].text, "Second");
        assert_eq!(subtitle.paragraphs[1].language, "fr");
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn an_item_needs_exactly_one_show_and_hide_time() {
        let document = r#"{
            "SubtitleLanguages": [
                {
                    "SubtitleItems": [
                        { "TextLines": ["a"], "ShowTime": 1, "ShowTime": 2, "HideTime": 3 },
                        { "TextLines": ["b"], "HideTime": 4 },
                        { "TextLines": ["c"], "ShowTime": "5.5", "HideTime": 6 },
                        { "TextLines": [], "ShowTime": 7, "HideTime": 8 },
                        { "TextLines": ["d"], "ShowTime": 9, "HideTime": 10 }
                    ]
                }
            ]
        }"#;
        let mut subtitle = Subtitle::empty();
        HollyStarJson
            .load_subtitle(&mut subtitle, &lines(document), "a.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "d");
    }

    #[test]
    fn a_missing_main_tag_or_a_broken_document_is_handled() {
        let mut subtitle = Subtitle::empty();
        HollyStarJson
            .load_subtitle(&mut subtitle, &lines(r#"{"a": 1}"#), "a.json")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());

        let error = HollyStarJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"SubtitleLanguages": oops"#),
                "a.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));
    }

    #[test]
    fn the_writer_matches_the_csharp_shape() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Hello\nworld",
            TimeCode::new(1000.0),
            TimeCode::new(2500.0),
        )]);
        let written = HollyStarJson.to_text(&subtitle, String::new()).unwrap();
        let expected = concat!(
            "{\n",
            "    \"SubtitleLanguages\": [\n",
            "        {\n",
            "            \"IsForced\": false,\n",
            "            \"ClassName\": \"en\",\n",
            "            \"Name\": \"unknown\",\n",
            "            \"NativeName\": \"unknown\",\n",
            "            \"SubtitleItems\": [\n",
            "\t\t{\n",
            "\t\t\t\"TextLines\": [\n",
            "\t\t\t\"Hello\",\n",
            "\t\t\t\"world\"\n",
            "\t\t\t],\n",
            "\t\t\t\"ClassName\": \"en\", \n",
            "\t\t\t\"ShowTime\": 1000, \n",
            "\t\t\t\"HideTime\": 2500\n",
            "\t\t}\n",
            "\n",
            "            ],\n",
            "            \"ReturnCode\": {\n",
            "                \"Id\": 1,\n",
            "                \"Code\": \"SUCCESS\"\n",
            "            }\n",
            "        }\n",
            "    ]\n",
            "}"
        );
        assert_eq!(written, expected);
    }

    #[test]
    fn a_round_trip_keeps_text_times_and_languages() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "Quote \" and\nnewline",
                TimeCode::new(1000.0),
                TimeCode::new(2500.0),
            ),
            Paragraph::new(2, "Second", TimeCode::new(3000.4), TimeCode::new(4000.6)),
        ]);
        let written = HollyStarJson.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        HollyStarJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Quote \" and\nnewline");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(reread.paragraphs[1].text, "Second");
        // `(long)Math.Round` is banker's rounding: 3000.4 -> 3000, 4000.6 ->
        // 4001.
        assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 3000.0);
        assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 4001.0);
    }

    #[test]
    fn an_empty_subtitle_writes_the_header_and_footer() {
        let written = HollyStarJson
            .to_text(&Subtitle::empty(), String::new())
            .unwrap();
        assert!(written.starts_with("{\n    \"SubtitleLanguages\": ["));
        assert!(written.ends_with("    ]\n}"));
        let mut reread = Subtitle::empty();
        HollyStarJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert!(reread.paragraphs.is_empty());
    }
}

// __APPEND_MARK__
