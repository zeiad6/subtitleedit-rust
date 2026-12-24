//! Heavy subtitle formats batch B, part 1.
//!
//! Faithful Rust ports of:
//! - `MagicVideoTitler` (`.mvt`)
//! - `Wsb` (`.wsb`, read-only)
//! - `Rdf1` (`.xml`, read-only)
//! - `RxMarker` (`.txt`, "RX marker")
//!
//! C# reference files live in
//! `/root/Downloads/Subtitle/src/libse/SubtitleFormats/`:
//! `MagicVideoTitler.cs`, `Wsb.cs`, `Rdf1.cs`, `RxMarker.cs`.
//!
//! `Spc` (DVD Junior SPC) is already implemented in [`crate::spc`] and is not
//! duplicated here.
//!
//! ## Divergences
//! - `Rdf1` parses its small XMP/RDF subset by hand (no XML dependency):
//!   it matches the literal `rdf:` / `xmpDM:` prefixes instead of resolving
//!   arbitrary namespace prefixes, does not validate the full XML document,
//!   and uses `f64` parsing only for plain invariant floats. C# numbers with
//!   group separators are not accepted.
//! - `Wsb` preserves the C# reader's trailing re-add of the last paragraph
//!   (a quirk of the reference `LoadSubtitle`), so a valid record is emitted
//!   twice, exactly as the C# reader does.
//! - Loader failures return `FormatError::LoadFailed` when no cue could be
//!   parsed, as the rest of this crate does.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::renumber;
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

// ============================================================================
// MagicVideoTitler - `.mvt`
// ============================================================================

/// Magic Video Titler (`.mvt`).
///
/// Reference: `MagicVideoTitler.cs`.
#[derive(Debug)]
pub struct MagicVideoTitler;

impl MagicVideoTitler {
    /// Character decode table from `MagicVideoTitler.cs`.
    fn decode_text(s: &str) -> String {
        let mut result = String::with_capacity(s.len());
        for ch in s.chars() {
            let decoded = match ch {
                'Q' => Some("Lj"),
                'q' => Some("lj"),
                'W' => Some("Nj"),
                'w' => Some("nj"),
                '|' => Some("Ž"),
                '\\' => Some("ž"),
                '}' => Some("Đ"),
                ']' => Some("đ"),
                '{' => Some("Š"),
                '[' => Some("š"),
                '"' => Some("Ć"),
                '\'' => Some("ć"),
                ':' => Some("Č"),
                ';' => Some("č"),
                'Y' => Some("Dž"),
                'y' => Some("dž"),
                '@' => Some("\""),
                '>' => Some(":"),
                '`' => Some("'"),
                _ => None,
            };
            match decoded {
                Some(value) => result.push_str(value),
                None => result.push(ch),
            }
        }
        result
    }

    /// Reverse of [`Self::decode_text`], matching C# `EncodeText`: two-character
    /// decoded values (`Lj`, `lj`, `Nj`, `nj`, `Dž`, `dž`) win over single
    /// characters.
    fn encode_text(s: &str) -> String {
        let chars: Vec<char> = s.chars().collect();
        let mut result = String::with_capacity(s.len());
        let mut i = 0;
        while i < chars.len() {
            if i + 1 < chars.len() {
                let pair = match (chars[i], chars[i + 1]) {
                    ('L', 'j') => Some('Q'),
                    ('l', 'j') => Some('q'),
                    ('N', 'j') => Some('W'),
                    ('n', 'j') => Some('w'),
                    ('D', 'ž') => Some('Y'),
                    ('d', 'ž') => Some('y'),
                    _ => None,
                };
                if let Some(encoded) = pair {
                    result.push(encoded);
                    i += 2;
                    continue;
                }
            }
            let mapped = match chars[i] {
                'Ž' => Some('|'),
                'ž' => Some('\\'),
                'Đ' => Some('}'),
                'đ' => Some(']'),
                'Š' => Some('{'),
                'š' => Some('['),
                'Ć' => Some('"'),
                'ć' => Some('\''),
                'Č' => Some(':'),
                'č' => Some(';'),
                '"' => Some('@'),
                ':' => Some('>'),
                '\'' => Some('`'),
                ch => {
                    result.push(ch);
                    None
                }
            };
            if let Some(encoded) = mapped {
                result.push(encoded);
            }
            i += 1;
        }
        result
    }

    fn parse(lines: &[String]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        let mut current = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));

        for line in lines {
            let s = line.trim();
            if let Some(rest) = s.strip_prefix("`TITLIN=") {
                if current.end_time.total_milliseconds() > 0.0 && !current.text.is_empty() {
                    subtitle.paragraphs.push(current);
                }
                current = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                if let Some(ms) = rest
                    .trim()
                    .parse::<i64>()
                    .ok()
                    .and_then(|number| number.checked_mul(10))
                {
                    current.start_time = TimeCode::new(ms as f64);
                }
            } else if let Some(rest) = s.strip_prefix("`TITLOUT=") {
                if let Some(ms) = rest
                    .trim()
                    .parse::<i64>()
                    .ok()
                    .and_then(|number| number.checked_mul(10))
                {
                    current.end_time = TimeCode::new(ms as f64);
                }
            } else if s.len() > 7 && s.starts_with("`TITL") && s.as_bytes().get(6) == Some(&b'=') {
                let decoded = Self::decode_text(&s[7..]);
                current.text = format!("{}{NEWLINE}{}", current.text, decoded)
                    .trim()
                    .to_string();
            }
        }

        if current.end_time.total_milliseconds() > 0.0 && !current.text.is_empty() {
            subtitle.paragraphs.push(current);
        }
        renumber(&mut subtitle);
        subtitle
    }
}

impl SubtitleFormat for MagicVideoTitler {
    fn extension(&self) -> &str {
        "mvt"
    }

    fn name(&self) -> &str {
        "Magic Video Titler"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        !Self::parse(lines).paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let parsed = Self::parse(lines);
        if parsed.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Load failed: no Magic Video Titler cues found".to_string(),
            ));
        }
        subtitle.paragraphs = parsed.paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("`ABOUT=Subtitle Edit export to Magic Video Titler III Professional");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);

        for paragraph in &subtitle.paragraphs {
            let start = (paragraph.start_time.total_milliseconds() / 10.0).round() as i64;
            let end = (paragraph.end_time.total_milliseconds() / 10.0).round() as i64;
            output.push_str(&format!("`TITLIN={start:08}"));
            output.push_str(NEWLINE);
            output.push_str(&format!("`TITLOUT={end:08}"));
            output.push_str(NEWLINE);

            let letters = ['A', 'B', 'C', 'D', 'E'];
            for (index, line) in split_lines(&paragraph.text).iter().enumerate() {
                if index < letters.len() {
                    output.push_str(&format!(
                        "`TITL{}={}",
                        letters[index],
                        Self::encode_text(line)
                    ));
                    output.push_str(NEWLINE);
                }
            }
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

// ============================================================================
// Wsb - read-only
// ============================================================================

/// WSB (`.wsb`, read-only import).
///
/// Reference: `Wsb.cs`. The C# writer throws `NotImplementedException`; this
/// port refuses to write with `FormatError::SerializeFailed`.
#[derive(Debug)]
pub struct Wsb;

impl Wsb {
    fn decode_four(parts: [&str; 4]) -> Option<TimeCode> {
        let hours = parts[0].parse::<i64>().ok()?;
        let minutes = parts[1].parse::<i64>().ok()?;
        let seconds = parts[2].parse::<i64>().ok()?;
        let frames = parts[3].parse::<i64>().ok()?;
        let whole = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000;
        let frames_ms = frames_to_milliseconds_max_999(frames as f64);
        Some(TimeCode::new((whole as f64) + frames_ms))
    }

    fn parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        let mut last: Option<Paragraph> = None;

        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let marker = line.find("7\u{1}\u{1}\u{0}");
            let separator = line.find("     10     ");
            if let (Some(index_of_7001), Some(index_of_ten)) = (marker, separator) {
                if index_of_ten > 0 {
                    let parsed = if index_of_7001 >= 16 {
                        let text_opt = line.get(..index_of_ten);
                        let time_opt = line.get(index_of_7001 - 16..index_of_7001);
                        match (text_opt, time_opt) {
                            (Some(text), Some(time)) if time.len() == 16 => {
                                let start = Self::decode_four([
                                    time.get(0..2).unwrap_or(""),
                                    time.get(2..4).unwrap_or(""),
                                    time.get(4..6).unwrap_or(""),
                                    time.get(6..8).unwrap_or(""),
                                ]);
                                let end = Self::decode_four([
                                    time.get(8..10).unwrap_or(""),
                                    time.get(10..12).unwrap_or(""),
                                    time.get(12..14).unwrap_or(""),
                                    time.get(14..16).unwrap_or(""),
                                ]);
                                match (start, end) {
                                    (Some(start), Some(end)) => {
                                        Some(Paragraph::new(0, text.trim().to_string(), start, end))
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };

                    match parsed {
                        Some(paragraph) => {
                            paragraphs.push(paragraph.clone());
                            last = Some(paragraph);
                        }
                        None => errors += 1,
                    }
                } else if last.is_some() {
                    errors += 1;
                }
            } else if last.is_some() {
                errors += 1;
            }
        }

        // Reference quirk: `Wsb.cs` adds the last paragraph once more after
        // the loop when it has text.
        if let Some(paragraph) = last.as_ref().filter(|paragraph| !paragraph.text.is_empty()) {
            paragraphs.push(paragraph.clone());
        }

        (paragraphs, errors)
    }
}

impl SubtitleFormat for Wsb {
    fn extension(&self) -> &str {
        "wsb"
    }

    fn name(&self) -> &str {
        "WSB"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".wsb") {
            return false;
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
        let (paragraphs, _errors) = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Load failed: no WSB cues found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "WSB is a read-only format - cannot write".to_string(),
        ))
    }
}

// ============================================================================
// Rdf1 - read-only XML
// ============================================================================

/// Rdf1 XMP/RDF XML (`.xml`, read-only import).
///
/// Reference: `Rdf1.cs`.
#[derive(Debug)]
pub struct Rdf1;

fn xml_unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        if let Some(semi) = tail.find(';') {
            let entity = &tail[1..semi];
            let decoded = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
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
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &tail[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// Finds the `>` that closes a tag starting at byte `start`, skipping quoted
/// attribute values.
fn find_tag_close(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'<') {
        return None;
    }
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_tag_attributes(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut i = 0usize;
    // Skip the element name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
        i += 1;
    }
    let mut attributes = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && bytes[i] != b'='
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &tag[name_start..i];
        if name.is_empty() {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote == b'"' || quote == b'\'' {
            i += 1;
            let value_start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let value = &tag[value_start..i];
            if i < bytes.len() {
                i += 1;
            }
            attributes.push((name.to_string(), xml_unescape(value)));
        } else {
            let value_start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'/'
                && bytes[i] != b'>'
            {
                i += 1;
            }
            attributes.push((name.to_string(), xml_unescape(&tag[value_start..i])));
        }
    }
    attributes
}

/// Returns the inner XML of the first child element named `name`.
fn xml_child_block<'a>(parent: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut search = 0usize;
    loop {
        let idx = parent[search..].find(&open)? + search;
        let after = idx + open.len();
        let boundary = parent
            .as_bytes()
            .get(after)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/');
        if !boundary {
            search = idx + 1;
            continue;
        }
        let tag_end = find_tag_close(parent, idx)?;
        let self_closing = parent.as_bytes().get(tag_end.wrapping_sub(1)) == Some(&b'/');
        if self_closing {
            return Some("");
        }
        let content_start = tag_end + 1;
        let close = format!("</{name}");
        let close_offset = parent[content_start..].find(&close)?;
        return Some(&parent[content_start..content_start + close_offset]);
    }
}

fn xml_inner_text(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for ch in fragment.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
            }
        } else if ch == '<' {
            in_tag = true;
        } else {
            out.push(ch);
        }
    }
    xml_unescape(&out)
}

fn parse_rdf1(xml: &str) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut search = 0usize;

    while let Some(rel) = xml[search..].find("<rdf:Description") {
        let start = search + rel;
        let after = start + 1 + "rdf:Description".len();
        let boundary = xml
            .as_bytes()
            .get(after)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/');
        if !boundary {
            search = start + 1;
            continue;
        }
        let Some(tag_end) = find_tag_close(xml, start) else {
            return (Vec::new(), 1);
        };
        let self_closing = xml.as_bytes().get(tag_end.wrapping_sub(1)) == Some(&b'/');
        if self_closing {
            search = tag_end + 1;
            continue;
        }
        let Some(close_rel) = xml[tag_end + 1..].find("</rdf:Description>") else {
            return (Vec::new(), 1);
        };
        let inner = &xml[tag_end + 1..tag_end + 1 + close_rel];
        let next_search = tag_end + 1 + close_rel + "</rdf:Description>".len();

        let attributes = parse_tag_attributes(&xml[start + 1..tag_end]);
        let find_attr = |key: &str| -> Option<&str> {
            attributes
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };

        let (Some(start_value), Some(duration_value)) =
            (find_attr("xmpDM:startTime"), find_attr("xmpDM:duration"))
        else {
            search = next_search;
            continue;
        };
        let start_ms = start_value.trim().parse::<f64>();
        let duration_ms = duration_value.trim().parse::<f64>();
        let (Ok(start_ms), Ok(duration_ms)) = (start_ms, duration_ms) else {
            errors += 1;
            search = next_search;
            continue;
        };
        if !start_ms.is_finite() || !duration_ms.is_finite() {
            errors += 1;
            search = next_search;
            continue;
        }

        let text_node = xml_child_block(inner, "xmpDM:name")
            .and_then(|name_block| xml_child_block(name_block, "rdf:Alt"))
            .and_then(|alt_block| xml_child_block(alt_block, "rdf:li"));
        let Some(text_node) = text_node else {
            search = next_search;
            continue;
        };

        let mut text = xml_inner_text(text_node).trim().to_string();
        if text.starts_with("{\\rtf1 ") {
            text = text[6..].to_string();
            text = text.replace("\\par", NEWLINE);
            text = text.replace(&format!("{NEWLINE} "), NEWLINE);
            text = text.trim_end_matches('}').trim().to_string();
        }

        paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(start_ms),
            TimeCode::new(start_ms + duration_ms),
        ));
        search = next_search;
    }

    (paragraphs, errors)
}

impl SubtitleFormat for Rdf1 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Rdf1"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = lines.join(NEWLINE);
        let xml = joined.trim();
        if !xml.contains("<rdf:") {
            return false;
        }
        let (paragraphs, errors) = parse_rdf1(xml);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let joined = lines.join(NEWLINE);
        let xml = joined.trim();
        if !xml.contains("<rdf:") {
            return Err(FormatError::LoadFailed(
                "Load failed: no rdf: markup".to_string(),
            ));
        }
        let (paragraphs, errors) = parse_rdf1(xml);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "Load failed: no valid Rdf1 cues ({errors} malformed)"
            )));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Rdf1 is a read-only format - cannot write".to_string(),
        ))
    }
}

// ============================================================================
// RxMarker - "RX marker" (`.txt`)
// ============================================================================

/// RX marker (`.txt`).
///
/// Reference: `RxMarker.cs`.
#[derive(Debug)]
pub struct RxMarker;

impl RxMarker {
    fn decode_time_code(fields: &[&str]) -> Option<TimeCode> {
        if fields.len() != 5 {
            return None;
        }
        let hours = fields[0].trim().parse::<i64>().ok()?;
        let minutes = fields[1].trim().parse::<i64>().ok()?;
        let seconds = fields[2].trim().parse::<i64>().ok()?;
        let hundredths = fields[3].trim().parse::<i64>().ok()?;
        let fraction = fields[4].trim().parse::<i64>().ok()?;
        let total =
            ((hours * 60 + minutes) * 60 + seconds) * 1000 + hundredths * 10 + fraction / 10;
        Some(TimeCode::new(total as f64))
    }

    fn is_two_digits(bytes: &[u8]) -> bool {
        bytes.len() == 2 && bytes.iter().all(u8::is_ascii_digit)
    }

    fn match_time_field(bytes: &[u8], start: usize) -> Option<usize> {
        // dd:dd:dd:dd.dd
        let field = bytes.get(start..start + 14)?;
        if !Self::is_two_digits(&field[0..2])
            || field[2] != b':'
            || !Self::is_two_digits(&field[3..5])
            || field[5] != b':'
            || !Self::is_two_digits(&field[6..8])
            || field[8] != b':'
            || !Self::is_two_digits(&field[9..11])
            || field[11] != b'.'
            || !Self::is_two_digits(&field[12..14])
        {
            return None;
        }
        Some(start + 14)
    }

    /// Matches `^Region \d+\t<tc>\t<tc>\t.+$`.
    fn match_region_line(line: &str) -> bool {
        let bytes = line.as_bytes();
        let Some(rest) = line.strip_prefix("Region ") else {
            return false;
        };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return false;
        }
        let mut pos = "Region ".len() + digits;
        if bytes.get(pos) != Some(&b'\t') {
            return false;
        }
        pos += 1;
        let Some(mut pos) = Self::match_time_field(bytes, pos) else {
            return false;
        };
        if bytes.get(pos) != Some(&b'\t') {
            return false;
        }
        pos += 1;
        let Some(pos) = Self::match_time_field(bytes, pos) else {
            return false;
        };
        if bytes.get(pos) != Some(&b'\t') {
            return false;
        }
        pos + 1 < bytes.len()
    }

    fn is_timecode_or_whitespace(text: &str) -> bool {
        text.chars()
            .all(|ch| ch.is_whitespace() || ch.is_ascii_digit() || matches!(ch, '.' | ':' | ','))
    }

    fn parse_line_time_codes(line: &str) -> Option<(TimeCode, TimeCode, &str)> {
        // `Region <digits>\t<tc>\t<tc>\t<text>`
        let mut parts = line.splitn(4, '\t');
        let _region = parts.next()?;
        let start_field = parts.next()?;
        let end_field = parts.next()?;
        let text = parts.next().unwrap_or("");
        let start_parts: Vec<&str> = start_field.split([',', '.', ':']).collect();
        let end_parts: Vec<&str> = end_field.split([',', '.', ':']).collect();
        let start = Self::decode_time_code(&start_parts)?;
        let end = Self::decode_time_code(&end_parts)?;
        Some((start, end, text))
    }

    fn parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        let mut current: Option<Paragraph> = None;
        let mut buffer = String::new();

        for line in lines {
            let s = line.trim_end();
            if Self::match_region_line(s) {
                if let Some(mut paragraph) = current.take() {
                    paragraph.text = buffer.replace('|', NEWLINE).trim().to_string();
                    paragraphs.push(paragraph);
                }
                buffer.clear();
                match Self::parse_line_time_codes(s) {
                    Some((start, end, text)) => {
                        let text = text.trim();
                        if Self::is_timecode_or_whitespace(text) {
                            errors += 1;
                        }
                        buffer.push_str(text);
                        buffer.push('\n');
                        current = Some(Paragraph::new(0, "", start, end));
                    }
                    None => {
                        errors += 1;
                    }
                }
            } else if !s.trim().is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
            }
        }

        if let Some(mut paragraph) = current {
            paragraph.text = buffer.replace('|', NEWLINE).trim().to_string();
            paragraphs.push(paragraph);
        }

        (paragraphs, errors)
    }

    fn make_time_code(time: &TimeCode) -> String {
        let total = time.total_milliseconds();
        let (hours, minutes, seconds, milliseconds) = if total.is_finite() && total >= 0.0 {
            let whole = total.trunc() as i64;
            (
                whole / 3_600_000,
                (whole / 60_000) % 60,
                (whole / 1_000) % 60,
                whole % 1_000,
            )
        } else {
            (0, 0, 0, 0)
        };
        let mut hundredths = (milliseconds as f64 / 10.0).round() as i64;
        let mut hours = hours;
        let mut minutes = minutes;
        let mut seconds = seconds;
        if hundredths >= 100 {
            let total_seconds = hours * 3_600 + minutes * 60 + seconds + 1;
            hours = total_seconds / 3_600;
            minutes = (total_seconds / 60) % 60;
            seconds = total_seconds % 60;
            hundredths = 0;
        }
        format!("{hours:02}:{minutes:02}:{seconds:02}:{hundredths:02}.00")
    }
}

impl SubtitleFormat for RxMarker {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "RX marker"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = Self::parse(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Load failed: no RX marker cues found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("Marker file version: 1");
        output.push_str(NEWLINE);
        output.push_str("Time format: Timecode");
        output.push_str(NEWLINE);
        output.push_str("Frame rate: 25,000");
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text).replace(NEWLINE, "|");
            output.push_str(&format!(
                "Region {}\t{}\t{}\t{text}",
                index + 1,
                Self::make_time_code(&paragraph.start_time),
                Self::make_time_code(&paragraph.end_time)
            ));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// Keep the default frame rate visible for parity checks on WSB frames.
const _: f64 = DEFAULT_FRAME_RATE;

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "sample")
            .unwrap();
        subtitle
    }

    // ========================================================================
    // MagicVideoTitler
    // ========================================================================

    const MVT_FIXTURE: &str = "`ABOUT=Subtitle Edit export to Magic Video Titler III Professional\n\n`TITLIN=00010000\n`TITLOUT=00015000\n`TITLA=Hello\n`TITLB=@World > Ljubljana\n\n";

    #[test]
    fn magic_video_titler_detection() {
        assert!(MagicVideoTitler.is_mine(&lines(MVT_FIXTURE), "a.mvt"));
        assert!(!MagicVideoTitler.is_mine(&lines("random text"), "a.txt"));
        assert!(!MagicVideoTitler.is_mine(&[], "a.mvt"));
    }

    #[test]
    fn magic_video_titler_load_decode_and_edges() {
        let subtitle = load(&MagicVideoTitler, MVT_FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            100_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            150_000.0
        );
        assert_eq!(subtitle.paragraphs[0].text, "Hello\n\"Njorld : Ljubljana");
        // A paragraph without TITLOUT is not committed (C# checks end time).
        assert!(
            MagicVideoTitler
                .load_subtitle(
                    &mut Subtitle::empty(),
                    &lines("`TITLIN=00010000\n`TITLA=Hello"),
                    "a.mvt"
                )
                .is_err()
        );
    }

    #[test]
    fn magic_video_titler_write_round_trip_and_codec() {
        let subtitle = load(&MagicVideoTitler, MVT_FIXTURE);
        let written = MagicVideoTitler.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("`TITLIN=00010000"));
        assert!(written.contains("`TITLOUT=00015000"));
        assert!(written.contains("`TITLA=Hello"));
        assert!(written.contains("`TITLB=@World > Qubqana"));
        let reloaded = load(&MagicVideoTitler, &written);
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            100_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            150_000.0
        );
        // Codec covers the full table and two-character digraphs.
        let decoded = MagicVideoTitler::decode_text("QqWw|\\}] {[?");
        assert!(decoded.starts_with("LjljNjnjŽžĐđ"));
        assert_eq!(
            MagicVideoTitler::decode_text(&MagicVideoTitler::encode_text("Dž dž Lj Ljubljana")),
            "Dž dž Lj Ljubljana"
        );
        // Hostile values never panic.
        let mut ignored = Subtitle::empty();
        let _ = MagicVideoTitler.load_subtitle(
            &mut ignored,
            &lines("`TITLIN=999999999999999999999999\n`TITLA=x"),
            "a.mvt",
        );
    }

    // ========================================================================
    // Wsb
    // ========================================================================

    fn wsb_fixture() -> String {
        let time = "0100000001000100"; // 01:00:00:00 -> 01:00:01:00
        format!("Hello     10     {time}7\u{1}\u{1}\u{0}")
    }

    #[test]
    fn wsb_detection_and_extension_guard() {
        let text = wsb_fixture();
        // The C# reader re-adds the last paragraph after the loop.
        assert!(Wsb.is_mine(&lines(&text), "a.wsb"));
        assert!(Wsb.is_mine(&lines(&text), "A.WSB"));
        assert!(!Wsb.is_mine(&lines(&text), "a.txt"));
        assert!(!Wsb.is_mine(&lines("random"), "a.wsb"));
        assert!(!Wsb.is_mine(&[], "a.wsb"));
    }

    #[test]
    fn wsb_load_and_malformed() {
        let text = wsb_fixture();
        let subtitle = load(&Wsb, &text);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            3_600_000.0 + frames_to_milliseconds_max_999(0.0)
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_600_000.0 + 1_000.0 + frames_to_milliseconds_max_999(0.0)
        );
        assert_eq!(subtitle.paragraphs[1].text, "Hello");

        // Truncated time field (fewer than 16 bytes before the marker).
        let malformed = "Bad     10     0107\u{1}\u{1}\u{0}";
        assert!(
            Wsb.load_subtitle(&mut Subtitle::empty(), &lines(malformed), "a.wsb")
                .is_err()
        );
        // Invalid digits in the 16-byte time field.
        let invalid = "Bad     10     abcdefghijklmnop7\u{1}\u{1}\u{0}";
        assert!(
            Wsb.load_subtitle(&mut Subtitle::empty(), &lines(invalid), "a.wsb")
                .is_err()
        );
        let mut ignored = Subtitle::empty();
        let _ = Wsb.load_subtitle(&mut ignored, &lines("\u{0}7\u{1}\u{1}\u{0}"), "a.wsb");
    }

    #[test]
    fn wsb_refuses_to_write() {
        match Wsb.to_text(&Subtitle::empty(), String::new()) {
            Err(FormatError::SerializeFailed(message)) => {
                assert!(message.contains("read-only"));
            }
            other => panic!("expected SerializeFailed refusal, got {other:?}"),
        }
    }

    // ========================================================================
    // Rdf1
    // ========================================================================

    const RDF_FIXTURE: &str = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmpDM="http://ns.adobe.com/xmp/1.0/DynamicMedia/">
<rdf:Description rdf:about="" xmpDM:startTime="1000" xmpDM:duration="2500">
<xmpDM:name><rdf:Alt><rdf:li xml:lang="x-default">First &amp; second &lt;line&gt;</rdf:li></rdf:Alt></xmpDM:name>
</rdf:Description>
<rdf:Description xmpDM:startTime="5000" xmpDM:duration="0">
<xmpDM:name><rdf:Alt><rdf:li>{\rtf1 \par Second\par  line}</rdf:li></rdf:Alt></xmpDM:name>
</rdf:Description>
</rdf:RDF>"#;

    #[test]
    fn rdf1_detection() {
        assert!(Rdf1.is_mine(&lines(RDF_FIXTURE), "a.xml"));
        assert!(!Rdf1.is_mine(&lines("<xml>plain</xml>"), "a.xml"));
        assert!(!Rdf1.is_mine(&lines("<rdf:RDF></rdf:RDF>"), "a.xml"));
        assert!(!Rdf1.is_mine(&[], "a.xml"));
    }

    #[test]
    fn rdf1_load_attributes_entities_and_rtf_quirk() {
        let subtitle = load(&Rdf1, RDF_FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First & second <line>");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3500.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second\n line");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 5000.0);
    }

    #[test]
    fn rdf1_malformed_and_incomplete_descriptions() {
        // Missing duration -> skipped without an error count.
        let missing_duration = r#"<rdf:RDF><rdf:Description xmpDM:startTime="1"><xmpDM:name><rdf:Alt><rdf:li>x</rdf:li></rdf:Alt></xmpDM:name></rdf:Description></rdf:RDF>"#;
        assert!(!Rdf1.is_mine(&lines(missing_duration), "a.xml"));
        assert!(
            Rdf1.load_subtitle(&mut Subtitle::empty(), &lines(missing_duration), "a.xml")
                .is_err()
        );
        // Non-numeric values increment the error count.
        let bad_number = r#"<rdf:RDF><rdf:Description xmpDM:startTime="abc" xmpDM:duration="10"><xmpDM:name><rdf:Alt><rdf:li>x</rdf:li></rdf:Alt></xmpDM:name></rdf:Description></rdf:RDF>"#;
        assert!(!Rdf1.is_mine(&lines(bad_number), "a.xml"));
        // Unclosed description is rejected like XmlDocument.LoadXml.
        let unclosed = r#"<rdf:RDF><rdf:Description xmpDM:startTime="0" xmpDM:duration="1">"#;
        assert!(
            Rdf1.load_subtitle(&mut Subtitle::empty(), &lines(unclosed), "a.xml")
                .is_err()
        );
        // Self-closing description has no xmpDM:name child.
        let empty_desc =
            r#"<rdf:RDF><rdf:Description xmpDM:startTime="0" xmpDM:duration="1"/></rdf:RDF>"#;
        assert!(!Rdf1.is_mine(&lines(empty_desc), "a.xml"));
        let mut ignored = Subtitle::empty();
        let _ = Rdf1.load_subtitle(&mut ignored, &lines("&#999999999;&#xZZ;&"), "a.xml");
    }

    #[test]
    fn rdf1_refuses_to_write() {
        match Rdf1.to_text(&Subtitle::empty(), String::new()) {
            Err(FormatError::SerializeFailed(message)) => {
                assert!(message.contains("read-only"));
            }
            other => panic!("expected SerializeFailed refusal, got {other:?}"),
        }
    }

    // ========================================================================
    // RxMarker
    // ========================================================================

    const RX_FIXTURE: &str = "Marker file version: 1\nTime format: Timecode\nFrame rate: 25,000\nRegion 1\t00:00:01:50.00\t00:00:02:00.00\tHello|world\nRegion 2\t00:00:03:00.00\t00:00:04:00.00\tSecond\n";

    #[test]
    fn rx_marker_detection() {
        assert!(RxMarker.is_mine(&lines(RX_FIXTURE), "a.txt"));
        assert!(!RxMarker.is_mine(&lines("not a marker file"), "a.txt"));
        assert!(!RxMarker.is_mine(&[], "a.txt"));
        // Text made only of time-code characters increments the error count,
        // which matches or outnumbers the cue so detection is rejected.
        let time_only = "Region 1\t00:00:01:50.00\t00:00:02:00.00\t00:00:01:00.00";
        assert!(!RxMarker.is_mine(&lines(time_only), "a.txt"));
    }

    #[test]
    fn rx_marker_load_multiline_and_round_trip() {
        let subtitle = load(&RxMarker, RX_FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second");

        let written = RxMarker.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("Marker file version: 1\nTime format: Timecode\nFrame rate: 25,000\nRegion 1\t00:00:01:50.00\t00:00:02:00.00\tHello|world\n"));
        assert!(written.contains("Region 2\t00:00:03:00.00\t00:00:04:00.00\tSecond\n"));
        let reloaded = load(&RxMarker, &written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(reloaded.paragraphs[1].end_time.total_milliseconds(), 4000.0);

        // Continuation lines after a cue are appended to its text.
        let continuation = "Region 1\t00:00:01:00.00\t00:00:02:00.00\tFirst\nSecond line\n";
        let multi = load(&RxMarker, continuation);
        assert_eq!(multi.paragraphs.len(), 1);
        assert_eq!(multi.paragraphs[0].text, "First\nSecond line");
    }

    #[test]
    fn rx_marker_time_code_rounding_and_malformed() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(0, "A<b>B</b>", TimeCode::new(997.0), TimeCode::new(1000.0)),
            Paragraph::new(
                0,
                "C",
                TimeCode::new(3_600_000.0 + 2_000.0),
                TimeCode::new(3_600_000.0 + 4_000.0),
            ),
        ]);
        let written = RxMarker.to_text(&subtitle, String::new()).unwrap();
        // 997 ms rounds the hundredths to 100, carrying into the next second.
        assert!(written.contains("Region 1\t00:00:01:00.00\t00:00:01:00.00\tAB\n"));
        assert!(written.contains("Region 2\t01:00:02:00.00\t01:00:04:00.00\tC\n"));

        // Regex-shaped two-digit fields are accepted even out of normal ranges,
        // matching the C# reader (which never range-checks the fields).
        let wide = "Region 1\t99:99:99:99.99\t00:00:02:00.00\tText";
        assert!(RxMarker.is_mine(&lines(wide), "a.txt"));
        let loaded = load(&RxMarker, wide);
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            ((99 * 60 + 99) * 60 + 99) as f64 * 1000.0 + 999.0
        );
        // A line that misses the regex is treated as plain text, so with no cue
        // line at all the file is rejected.
        let malformed = "Region 1\t0:0:01:00.00\t00:00:02:00.00\tText";
        assert!(!RxMarker.is_mine(&lines(malformed), "a.txt"));
        assert!(
            RxMarker
                .load_subtitle(&mut Subtitle::empty(), &lines(malformed), "a.txt")
                .is_err()
        );
        let mut ignored = Subtitle::empty();
        let _ = RxMarker.load_subtitle(
            &mut ignored,
            &lines("Region 999999999999999999999\t00:00:00:00.00\t00:00:00:00.00\tx"),
            "a.txt",
        );
    }
}
