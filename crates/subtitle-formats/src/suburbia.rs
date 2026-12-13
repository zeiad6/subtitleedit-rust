//! SubUrbia (`.json`) reader/writer.
//!
//! The C# reference is `SubUrbia.cs`. One document holds a `subtitleId` and a
//! list of cues, all on one line:
//!
//! ```json
//! {"header": { "subtitleId": "3f2504e0-4f89-11d3-9a0c-0305e82c3301" },"subtitles": [{"start":1000,"end":3000,"text":"Hello"},{"start":4000,"end":5000,"text":"Bye"}]}
//! ```
//!
//! `start` and `end` are milliseconds; `text` carries `<br />` for a line break
//! and the usual JSON escapes, and an optional `comment` is kept as the cue's
//! extra text.
//!
//! Registered as `FormatId::new("SubUrbia", "json")`.
//!
//! # Documented differences
//!
//! - The C# reader builds a `StringBuilder` it never fills and then walks
//!   *that* for cues, so it reads nothing at all and its load-based detection
//!   never claims a file. The port reads the joined lines, which is what the
//!   code around it intends.
//! - The C# writer generates a new identifier when `Subtitle.Header` is not a
//!   `Guid`. The port keeps the identifier it read in `Subtitle.Header` and
//!   reuses it on write, so a file written here reads back as the same document;
//!   any other header value is replaced, as in C#.
//! - The identifier is a fresh RFC 9562 version 8 value from the `core` crate,
//!   formatted in the canonical hyphenated form. C# parses `Subtitle.Header`
//!   with `Guid.TryParse`; the port accepts the same canonical form (and the
//!   braces around it), since `Guid` is not a string here.

use core::{Paragraph, Subtitle, TimeCode};

use crate::{FormatError, SubtitleFormat};

/// The tag whose value closes a cue object when a reader looks for its end.
const CUE_END: &str = "\"}";
/// The tag that separates two cue objects in the file.
const CUE_SEPARATOR: &str = "},{";
/// The marker the C# reader looks for before reading anything.
const SUBTITLES_TAG: &str = "\"subtitles\":";

/// SubUrbia (`.json`).
#[derive(Debug)]
pub struct SubUrbia;

impl SubUrbia {
    /// The C# `Json.ReadTag`: the value of a quoted tag, as raw JSON text for a
    /// string tag and as the digits before a `,` or `}` for a number tag.
    fn read_tag(source: &str, tag: &str) -> Option<String> {
        let start = index_of_quoted_tag(source, tag)?;
        if start + 3 + tag.len() > source.len() {
            return None;
        }
        let rest = source
            .get(start + 3 + tag.len()..)
            .unwrap_or_default()
            .trim()
            .trim_start_matches(':')
            .trim_start();
        if rest.starts_with('"') {
            let rest = Self::convert_special_characters(rest);
            let rest = rest.replace("\\\"", "@__1");
            let mut end = rest.find(CUE_END).unwrap_or(usize::MAX);
            if end == usize::MAX {
                end = rest.rfind('"').unwrap_or(usize::MAX);
            }
            let alternate = rest.find("\",");
            if let Some(alternate) = alternate
                && (end == usize::MAX || (alternate > 0 && alternate < end))
            {
                end = alternate;
            }
            if end == usize::MAX && rest.ends_with('"') {
                end = rest.len() - 1;
            }
            if end == 0 || end == usize::MAX {
                return None;
            }
            if rest.len() > 1 {
                return rest.get(1..end).map(|value| value.replace("@__1", "\\\""));
            }
            return Some(String::new());
        }
        let end = rest.find([',', '}'])?;
        rest.get(..end).map(str::to_string)
    }

    /// The C# `ConvertJsonSpecialCharacters`: `\u00XX` escapes for the printable
    /// range, as that helper lowers them.
    fn convert_special_characters(text: &str) -> String {
        if !text.contains("\\u00") {
            return text.to_string();
        }
        let mut text = text.to_string();
        for value in 33..200u32 {
            let escape = format!("\\u{value:04x}");
            if let Some(character) = char::from_u32(value) {
                text = text.replace(&escape, &character.to_string());
            }
        }
        text
    }
}

impl SubtitleFormat for SubUrbia {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "SubUrbia"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("");
        all.contains(SUBTITLES_TAG) && all.contains("\"start\"") && all.contains("\"text\"")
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

        // The C# reader concatenates the lines with no separator.
        let all = lines.join("");
        if !all.contains(SUBTITLES_TAG) {
            return Err(FormatError::LoadFailed(
                "the document carries no subtitles tag".to_string(),
            ));
        }
        // The C# writer's header line, so the identifier survives a round trip.
        if let Some(identifier) = read_identifier(&all)
            && parse_guid(&identifier).is_some()
        {
            subtitle.header = identifier;
        }

        let mut errors = 0usize;
        for raw in all.split(CUE_SEPARATOR) {
            // The C# splits the document on `},{` and appends one closing brace
            // to each line. The cue's own closing quote survives the split, so
            // appending a quote as well would leave a doubled quote in the text.
            let source = format!("{}}}", raw.trim());
            let start = Self::read_tag(&source, "start");
            let end = Self::read_tag(&source, "end");
            let text = Self::read_tag(&source, "text");
            let comment = Self::read_tag(&source, "comment");
            let (Some(start), Some(end), Some(text)) = (start, end, text) else {
                errors += 1;
                continue;
            };
            let (Ok(start_ms), Ok(end_ms)) = (parse_milliseconds(&start), parse_milliseconds(&end))
            else {
                errors += 1;
                continue;
            };
            let mut paragraph = Paragraph::new(
                0,
                decode_json_text(&text),
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            );
            if let Some(comment) = comment
                && !comment.is_empty()
            {
                paragraph.extra = decode_json_text(&comment);
            }
            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no SubUrbia cue carried a start, an end and a text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let identifier = subtitle.header.trim().trim_matches(['{', '}']).to_string();
        let identifier = match parse_guid(&identifier) {
            Some(identifier) => identifier,
            None => new_guid(),
        };

        let mut output = String::new();
        output.push_str("{\"header\": { \"subtitleId\": \"");
        output.push_str(&identifier);
        output.push_str("\" },\"subtitles\": [");
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            output.push_str("{\"start\":");
            output.push_str(&format_milliseconds(
                paragraph.start_time.total_milliseconds(),
            ));
            output.push_str(",\"end\":");
            output.push_str(&format_milliseconds(
                paragraph.end_time.total_milliseconds(),
            ));
            output.push_str(",\"text\":\"");
            output.push_str(&encode_json_text(&paragraph.text));
            output.push('"');
            if !paragraph.extra.trim().is_empty() {
                output.push_str(",\"comment\":\"");
                output.push_str(&encode_json_text(&paragraph.extra));
                output.push('"');
            }
            output.push('}');
        }
        output.push_str("]}");
        Ok(output.trim().to_string())
    }
}

/// The index of the opening quote of a quoted tag, double quotes first.
fn index_of_quoted_tag(source: &str, tag: &str) -> Option<usize> {
    index_of_quoted(source, tag, '"').or_else(|| index_of_quoted(source, tag, '\''))
}

fn index_of_quoted(source: &str, tag: &str, quote: char) -> Option<usize> {
    let mut from = 0;
    while let Some(index) = source.get(from..)?.find(tag) {
        let index = from + index;
        if index + tag.len() >= source.len() {
            return None;
        }
        let before = source[..index].chars().next_back();
        let after = source[index + tag.len()..].chars().next();
        if before == Some(quote) && after == Some(quote) {
            return Some(index - 1);
        }
        from = index + 1;
    }
    None
}

/// A number the C# `double.TryParse` with `AllowDecimalPoint` would read.
fn parse_milliseconds(text: &str) -> Result<f64, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Err(());
    }
    let mut digits = 0usize;
    let mut point = 0usize;
    for (index, character) in text.chars().enumerate() {
        match character {
            '0'..='9' => digits += 1,
            '.' if point == 0 => point = index + 1,
            _ => return Err(()),
        }
    }
    if digits == 0 || point > 1 {
        return Err(());
    }
    let value: f64 = text.parse().map_err(|_| ())?;
    if value.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&value) {
        Ok(value)
    } else {
        Err(())
    }
}

/// The C# `TotalMilliseconds.ToString(InvariantCulture)`: the value in its
/// shortest round-trip form, so `1000` stays `1000` and `1000.5` keeps its
/// fraction (the format's resolution is the millisecond).
fn format_milliseconds(total: f64) -> String {
    if total.is_finite() {
        format!("{}", total.max(0.0))
    } else {
        "0".to_string()
    }
}

/// The C# `Json.EncodeJsonText` with its default `<br />` line break.
fn encode_json_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("<br />"),
            '\t' => output.push_str("\\t"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000C}' => output.push_str("\\f"),
            c if c < ' ' => output.push_str(&format!("\\u{:04x}", c as u32)),
            c => output.push(c),
        }
    }
    output
}

/// The C# `Json.DecodeJsonText`, including its `<br />` line break and its
/// per-character escape walk.
fn decode_json_text(text: &str) -> String {
    let mut text = text
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("<br/>", "\n");
    text = text.replace("\\r\\n", "\n").replace("\\n", "\n");

    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(characters.len());
    let mut index = 0;
    let mut keep_next = false;
    while index < characters.len() {
        let character = characters[index];
        if character == '\\' && !keep_next {
            keep_next = true;
            if index + 5 < characters.len()
                && characters[index + 1] == 'u'
                && characters[index + 2].is_ascii_hexdigit()
                && characters[index + 3].is_ascii_hexdigit()
                && characters[index + 4].is_ascii_hexdigit()
                && characters[index + 5].is_ascii_hexdigit()
            {
                let code: String = characters[index + 2..index + 6].iter().collect();
                if let Some(decoded) = u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)
                {
                    output.push(decoded);
                    index += 5;
                    keep_next = false;
                } else {
                    keep_next = false;
                }
            } else if index + 1 < characters.len() {
                let escaped = match characters[index + 1] {
                    't' => Some('\t'),
                    'b' => Some('\u{0008}'),
                    'f' => Some('\u{000C}'),
                    'n' => Some('\n'),
                    'r' => Some('\r'),
                    _ => None,
                };
                if let Some(escaped) = escaped {
                    output.push(escaped);
                    index += 1;
                    keep_next = false;
                }
            }
        } else {
            output.push(character);
            keep_next = false;
        }
        index += 1;
    }
    // A line break inside the cue text becomes the internal form.
    output.replace("\r\n", "\n").replace('\r', "\n")
}

/// The canonical hyphenated form of a GUID string, when the text is one.
///
/// C# reads the identifier with `Guid.TryParse`; this accepts what that
/// accepts in the canonical and braced forms.
fn parse_guid(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['{', '}']).trim();
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let expected = [8, 4, 4, 4, 12];
    for (part, length) in parts.iter().zip(expected) {
        if part.len() != length || !part.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
    }
    Some(text.to_ascii_lowercase())
}

/// A fresh RFC 9562 version 8 identifier, in the canonical hyphenated form.
fn new_guid() -> String {
    let guid = core::Guid::new();
    let upper = guid.upper;
    let lower = guid.lower;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (upper >> 32) as u32,
        ((upper >> 16) & 0xFFFF) as u16,
        (upper & 0xFFFF) as u16,
        ((lower >> 48) & 0xFFFF) as u16,
        lower & 0xFFFF_FFFF_FFFF
    )
}

/// The identifier the document's header carries, so a round trip keeps it.
///
/// The C# reads the header from the document it is about to write, and the
/// value's own closing quote is already there, so only the brace is added.
fn read_identifier(all: &str) -> Option<String> {
    let header = all.split(SUBTITLES_TAG).next().unwrap_or_default();
    SubUrbia::read_tag(&format!("{header}}}"), "subtitleId")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        SubUrbia
            .load_subtitle(&mut subtitle, &lines, "clip.json")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn the_writers_shape_detects_itself() {
        let text = "{\"header\": { \"subtitleId\": \"3f2504e0-4f89-11d3-9a0c-0305e82c3301\" },\"subtitles\": [{\"start\":1000,\"end\":3000,\"text\":\"Hello\"}]}";
        let lines = crate::text::split_lines(text);
        assert!(SubUrbia.is_mine(&lines, "clip.json"));
    }

    #[test]
    fn a_document_reads_cues_times_text_and_a_comment() {
        let text = "{\"header\": { \"subtitleId\": \"3f2504e0-4f89-11d3-9a0c-0305e82c3301\" },\"subtitles\": [{\"start\":1000,\"end\":3000,\"text\":\"Tr\\u00e8s bien\"},{\"start\":4000,\"end\":5500,\"text\":\"第二行\",\"comment\":\"translator note\"}]}";
        let reloaded = load(text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(reloaded.paragraphs[1].text, "第二行");
        assert_eq!(reloaded.paragraphs[1].extra, "translator note");
        assert_eq!(
            reloaded.header, "3f2504e0-4f89-11d3-9a0c-0305e82c3301",
            "the identifier is kept so a round trip keeps the document"
        );
    }

    #[test]
    fn a_round_trip_keeps_cues_times_text_and_the_identifier() {
        let original = subtitle(&[
            ("Très bien\n第二行", 1000.0, 3000.0),
            ("مرحبا", 4000.0, 5500.0),
        ]);
        let text = SubUrbia
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(text.contains("\"subtitles\": ["), "{text:?}");
        assert!(
            text.contains("{\"start\":1000,\"end\":3000,\"text\":\"Tr"),
            "{text:?}"
        );
        assert!(
            text.contains("<br />"),
            "a line break is the JSON placeholder"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\n第二行");
        assert_eq!(reloaded.paragraphs[1].text, "مرحبا");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(reloaded.paragraphs[1].end_time.total_milliseconds(), 5500.0);
        // The writer's identifier is a real one, and reading it back keeps it.
        let identifier = read_identifier(&text).expect("the document carries an identifier");
        assert!(parse_guid(&identifier).is_some(), "{identifier}");
        let rewritten = SubUrbia
            .to_text(&reloaded, "clip".to_string())
            .expect("the cues write again");
        assert_eq!(
            text, rewritten,
            "the identifier is stable across a round trip"
        );
    }

    #[test]
    fn an_unrelated_json_document_is_not_claimed() {
        let other = "{\"name\": \"clip\", \"length\": 12}";
        let lines = crate::text::split_lines(other);
        assert!(!SubUrbia.is_mine(&lines, "clip.json"));
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!SubUrbia.is_mine(&srt, "clip.json"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SubUrbia
                .load_subtitle(&mut subtitle, &srt, "clip.json")
                .is_err()
        );
        assert!(
            SubUrbia
                .load_subtitle(&mut subtitle, &lines, "clip.json")
                .is_err()
        );
    }

    #[test]
    fn a_cue_without_a_number_pair_is_skipped() {
        let text = "{\"subtitles\": [{\"start\":1000,\"text\":\"no end\"},{\"start\":2000,\"end\":2500,\"text\":\"kept\"}]}";
        let reloaded = load(text);
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "kept");
    }

    #[test]
    fn an_empty_cue_list_loads_nothing() {
        let text = "{\"header\": { \"subtitleId\": \"3f2504e0-4f89-11d3-9a0c-0305e82c3301\" },\"subtitles\": []}";
        let mut subtitle = Subtitle::empty();
        assert!(
            SubUrbia
                .load_subtitle(&mut subtitle, &crate::text::split_lines(text), "clip.json")
                .is_err()
        );
    }
}
