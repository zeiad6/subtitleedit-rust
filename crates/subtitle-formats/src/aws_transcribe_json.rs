//! AWS Transcribe JSON (`.json`) reader/writer.
//!
//! The C# implementation is `AwsTranscribeJson`: item objects carry
//! `start_time`/`end_time` in seconds and an `alternatives` array whose first
//! entry has the `content` text. The writer wraps the items in a minimal
//! `results` object with a `jobName` (derived from the title, `untitled` when
//! empty) and `accountId` `"0"`.
//!
//! Documented differences from the C# implementation:
//!
//! - JSON is parsed with a small dependency-free parser that accepts the
//!   shapes the C# `SeJsonParser` accepts (objects, arrays, strings, numbers,
//!   booleans and null) and rejects malformed documents with `FormatError`
//!   rather than returning a partially loaded subtitle. A document whose
//!   `items` array parses to no cues is reported as a load error.
//! - `Json.DecodeJsonText` in C# decodes the `\t`, `\b`, `\f`, `\n`, `\r` and
//!   `\uXXXX` escapes but leaves `\"` and `\\` in the text; the port decodes
//!   every standard JSON escape while parsing, which is what the encoder's
//!   output needs for a lossless round trip. `<br />`, `<br>` and `<br/>`
//!   placeholders and literal `\n` sequences are still turned into line
//!   breaks, matching the C# text decoding.
//! - `start_time`/`end_time` values are accepted as numbers or as numeric
//!   strings, matching the C# parser's string tag scan.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// The largest time code a parsed cue may carry.
const MAX_TOTAL_MS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// The maximum nesting depth the JSON parser walks before refusing a document.
const MAX_JSON_DEPTH: usize = 64;

/// The C# `AwsTranscribeJson` format.
#[derive(Debug)]
pub struct AwsTranscribeJson;

impl AwsTranscribeJson {
    /// The C# `Json.EncodeJsonText` escaping, with `<br />` for a line break.
    fn encode_json_text(text: &str) -> String {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut out = String::with_capacity(normalized.len());
        for c in normalized.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("<br />"),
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

    /// The C# `Json.DecodeJsonText` placeholder handling that remains after
    /// the JSON parser has already decoded the standard escapes.
    fn decode_json_text(text: &str) -> String {
        text.replace("<br />", NEWLINE)
            .replace("<br>", NEWLINE)
            .replace("<br/>", NEWLINE)
            .replace("\\r\\n", NEWLINE)
            .replace("\\n", NEWLINE)
    }

    /// The C# invariant-culture `double.ToString()` used for seconds.
    fn format_seconds(milliseconds: f64) -> String {
        let seconds = milliseconds / TimeCode::BASE_UNIT;
        if seconds == 0.0 {
            "0".to_string()
        } else {
            seconds.to_string()
        }
    }

    /// Parse the items array out of a document and produce the subtitle.
    fn load_document(text: &str) -> Result<Subtitle, FormatError> {
        let document = Json::parse(text)
            .ok_or_else(|| FormatError::LoadFailed("invalid JSON document".to_string()))?;
        let items = document
            .lookup("results")
            .and_then(|results| results.lookup("items"))
            .or_else(|| document.lookup("items"))
            .and_then(Json::as_array)
            .ok_or_else(|| FormatError::LoadFailed("missing \"items\" array".to_string()))?;

        let mut subtitle = Subtitle::empty();
        let mut errors = 0usize;
        for item in items {
            let start = item.lookup("start_time").and_then(Json::as_f64);
            let end = item.lookup("end_time").and_then(Json::as_f64);
            let content = item.lookup("content").and_then(Json::as_str);
            let (Some(start_seconds), Some(end_seconds), Some(content)) = (start, end, content)
            else {
                errors += 1;
                continue;
            };
            if !start_seconds.is_finite() || !end_seconds.is_finite() {
                errors += 1;
                continue;
            }
            let start_ms = start_seconds * TimeCode::BASE_UNIT;
            let end_ms = end_seconds * TimeCode::BASE_UNIT;
            if !(0.0..=MAX_TOTAL_MS).contains(&start_ms) || !(0.0..=MAX_TOTAL_MS).contains(&end_ms)
            {
                errors += 1;
                continue;
            }
            let text = Self::decode_json_text(content);
            if text.is_empty() {
                errors += 1;
                continue;
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no AWS Transcribe items were parsed ({errors} malformed entries)"
            )));
        }
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(subtitle)
    }
}

impl SubtitleFormat for AwsTranscribeJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "AWS Transcribe"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = lines.join("\n");
        text.contains("\"items\"") && text.contains("\"alternatives\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = lines.join("\n");
        if !text.contains("\"items\"") || !text.contains("\"alternatives\"") {
            return Err(FormatError::LoadFailed(
                "missing \"items\" or \"alternatives\"".to_string(),
            ));
        }
        let loaded = Self::load_document(&text)?;
        subtitle.paragraphs = loaded.paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let title = if title.is_empty() { "untitled" } else { &title };
        let mut sb = String::new();
        sb.push_str("{ \"jobName\": \"");
        sb.push_str(&Self::encode_json_text(title));
        sb.push_str("\", \"accountId\": \"0\", \"results\": { \"items\": [ ");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                sb.push(',');
            }
            sb.push_str("{ \"start_time\":");
            sb.push_str(&Self::format_seconds(
                paragraph.start_time.total_milliseconds(),
            ));
            sb.push_str(", \"end_time\":");
            sb.push_str(&Self::format_seconds(
                paragraph.end_time.total_milliseconds(),
            ));
            sb.push_str(", \"alternatives\": [ { \"confidence\": \"1\", \"content\": \"");
            sb.push_str(&Self::encode_json_text(&paragraph.text));
            sb.push_str("\" } ]");
            sb.push_str(",\"type\": \"pronunciation\"");
            sb.push('}');
        }
        sb.push_str("]}}");
        Ok(sb.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Minimal dependency-free JSON value and parser
// ---------------------------------------------------------------------------

/// One parsed JSON value. Object entries keep document order so a lookup finds
/// the first matching tag, as the C# `SeJsonParser` does.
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

    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            Json::String(value) => value.trim().parse().ok(),
            _ => None,
        }
    }

    /// The first value stored under `key`, searching nested values in document
    /// order. This mirrors the C# tag scan used for `content`.
    fn lookup(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => {
                for (name, value) in entries {
                    if name == key {
                        return Some(value);
                    }
                    if let Some(found) = value.lookup(key) {
                        return Some(found);
                    }
                }
                None
            }
            Json::Array(items) => items.iter().find_map(|value| value.lookup(key)),
            _ => None,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"{
  "jobName": "interview",
  "accountId": "0",
  "results": {
    "items": [
      { "start_time": 0.5, "end_time": 2.25, "alternatives": [ { "confidence": "1", "content": "Hello \"world\"" } ], "type": "pronunciation" },
      { "start_time": 3.0, "end_time": 4.0, "alternatives": [ { "confidence": "1", "content": "Second<br />line" } ], "type": "pronunciation" }
    ]
  }
}"#;

    #[test]
    fn detection_requires_the_items_and_alternatives_tags() {
        assert!(AwsTranscribeJson.is_mine(&lines(FIXTURE), "interview.json"));
        assert!(!AwsTranscribeJson.is_mine(&lines(r#"{"a":1}"#), "a.json"));
        assert!(
            !AwsTranscribeJson.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), "a.srt")
        );
    }

    #[test]
    fn a_fixture_loads_seconds_as_milliseconds_and_decodes_text() {
        let mut subtitle = Subtitle::empty();
        AwsTranscribeJson
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "interview.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2250.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello \"world\"");
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3000.0
        );
    }

    #[test]
    fn the_writer_matches_the_csharp_shape() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello \"world\"",
                TimeCode::new(1000.0),
                TimeCode::new(2500.0),
            ),
            Paragraph::new(
                2,
                "Line one\nLine two",
                TimeCode::new(3000.0),
                TimeCode::new(4000.0),
            ),
        ]);
        let written = AwsTranscribeJson
            .to_text(&subtitle, "My title".to_string())
            .unwrap();
        let expected = concat!(
            "{ \"jobName\": \"My title\", \"accountId\": \"0\", \"results\": { \"items\": [ ",
            "{ \"start_time\":1, \"end_time\":2.5, \"alternatives\": [ { \"confidence\": \"1\", \"content\": \"Hello \\\"world\\\"\" } ],\"type\": \"pronunciation\"}",
            ",",
            "{ \"start_time\":3, \"end_time\":4, \"alternatives\": [ { \"confidence\": \"1\", \"content\": \"Line one<br />Line two\" } ],\"type\": \"pronunciation\"}",
            "]}}"
        );
        assert_eq!(written, expected);
    }

    #[test]
    fn an_empty_title_writes_untitled() {
        let written = AwsTranscribeJson
            .to_text(&Subtitle::empty(), String::new())
            .unwrap();
        assert_eq!(
            written,
            "{ \"jobName\": \"untitled\", \"accountId\": \"0\", \"results\": { \"items\": [ ]}}"
        );
    }

    #[test]
    fn a_round_trip_keeps_text_times_and_escapes() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Quote \" and backslash \\ and\nnewline",
            TimeCode::new(1250.0),
            TimeCode::new(3750.0),
        )]);
        let written = AwsTranscribeJson
            .to_text(&subtitle, "Round \"trip\"".to_string())
            .unwrap();
        assert!(written.contains("\\\" and backslash \\\\ and<br />newline"));
        let mut reread = Subtitle::empty();
        AwsTranscribeJson
            .load_subtitle(&mut reread, &lines(&written), "round.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(
            reread.paragraphs[0].text,
            "Quote \" and backslash \\ and\nnewline"
        );
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3750.0);
    }

    #[test]
    fn unicode_escapes_and_surrogate_pairs_are_decoded() {
        let document = r#"{"results":{"items":[{"start_time":"1","end_time":"2","alternatives":[{"content":"caf\u00e9 \ud83d\ude00"}]}]}}"#;
        let mut subtitle = Subtitle::empty();
        AwsTranscribeJson
            .load_subtitle(&mut subtitle, &lines(document), "u.json")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "café 😀");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
    }

    #[test]
    fn malformed_or_empty_documents_are_load_errors() {
        let mut subtitle = Subtitle::empty();
        let error = AwsTranscribeJson
            .load_subtitle(
                &mut subtitle,
                &lines("{\"items\": [\"alternatives\""),
                "bad.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("invalid JSON"));

        let error = AwsTranscribeJson
            .load_subtitle(
                &mut subtitle,
                &lines(r#"{"items":[],"alternatives":[]}"#),
                "empty.json",
            )
            .unwrap_err();
        assert!(error.to_string().contains("no AWS Transcribe items"));
    }
}
