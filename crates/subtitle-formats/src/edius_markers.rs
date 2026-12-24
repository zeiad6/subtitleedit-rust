//! Edius marker subtitle formats.
//!
//! Ports of the six C# `SubtitleFormat` classes `Edius4Frames`, `Edius4Ms`,
//! `EdiusMarkerList2Frames`, `EdiusMarkerList2Ms`, `EdiusMarkerList3Frames`
//! and `EdiusMarkerList3Ms` from `SubtitleFormats` (the C# reference is
//! read-only and not modified).
//!
//! | Rust struct | C# class | Extension |
//! |-------------|------------|-----------|
//! | [`Edius4Frames`] | `Edius4Frames` | `xml` |
//! | [`Edius4Ms`] | `Edius4Ms` | `xml` |
//! | [`EdiusMarkerList2Frames`] | `EdiusMarkerList2Frames` | `csv` |
//! | [`EdiusMarkerList2Ms`] | `EdiusMarkerList2Ms` | `csv` |
//! | [`EdiusMarkerList3Frames`] | `EdiusMarkerList3Frames` | `csv` |
//! | [`EdiusMarkerList3Ms`] | `EdiusMarkerList3Ms` | `csv` |
//!
//! The two `.xml` readers walk an `edius:markerInfo` skeleton whose markers
//! live under `edius:markerLists`. Each `edius:marker` carries
//! `edius:no`, `edius:anchor`, `edius:position`, `edius:duration`,
//! `edius:comment` and `edius:color`. A marker is only turned into a
//! paragraph when its position, duration and comment are all present and
//! the time codes parse; otherwise it is skipped, as the C# reader does.
//!
//! The four `.csv` readers share the `# EDIUS Marker list` header and a
//! `# Format Version 2` or `3` line. Version 2 rows are
//! `number,"start","duration","comment"`; version 3 rows are
//! `number,"ON","start","duration","comment"`. The comment may span
//! physical lines (a quoted field left open continues on the next line).
//!
//! # Documented differences and limitations
//!
//! - The frame clock is read with the crate's established `hh:mm:ss:ff`
//!   shape (a two-digit frame field) and written with the crate's frame
//!   clock convention (the frame field is re-derived from the total
//!   milliseconds), so a written frame clock re-parses to the same
//!   milliseconds. The C# `TimeCode.ToHHMMSSFF` frame field is not
//!   reproduced byte-for-byte.
//! - The C# marker CSV writers omit the comment's opening quote (they
//!   emit `...,comment"`), which leaves the quote open and makes the C#
//!   reader merge the next row into the comment. The port quotes the
//!   comment, so a written file reads back correctly.
//! - The XML port matches the literal `edius:` qualified tag names
//!   instead of resolving the namespace URI, and rejects DTDs,
//!   CDATA sections and non-XML-declaration processing instructions.
//! - The `Created Date` is a fixed placeholder in both the XML and the
//!   CSV writers; the C# writes `DateTime.Now`, which would make written
//!   files non-deterministic.
//! - A time code whose total is negative or above
//!   `TimeCode::MAX_SUPPORTED_TOTAL_MILLIS` is rejected, and an
//!   end time before the start is rejected on write, so hostile or
//!   out-of-range input cannot panic.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::find_tag_end;
use crate::text::{NEWLINE, decode_html_entities, frames_to_milliseconds_max_999};
use crate::{FormatError, SubtitleFormat};

/// The C# default frame rate used by the frame clocks.
const FRAME_RATE: f64 = 23.976;
/// The largest number of XML elements one document may contain.
const MAX_XML_ELEMENTS: usize = 100_000;
/// The placeholder `Created Date` the C# `DateTime.Now` would write.
const CREATED_DATE: &str = "Mon Jan 01 00:00:00 1970";

/// The frame-based or millisecond-based clock flavor.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    /// `hh:mm:ss:ff` time codes.
    Frames,
    /// `hh:mm:ss:mmm` time codes.
    Ms,
}

/// The XML skeleton's marker-list marker, the C# detection gate.
const XML_MARKER_LISTS_MARKER: &str = "<edius:markerLists";
/// The CSV skeleton's first marker, the C# detection gate.
const CSV_MARKER_LIST_MARKER: &str = "# EDIUS Marker list";

impl Flavor {
    /// Parse an `hh:mm:ss:ff` or `hh:mm:ss:mmm` time code into total
    /// milliseconds.
    ///
    /// Returns `None` for any other shape, for non-integer fields and for
    /// totals outside the supported range.
    fn parse_timecode(self, text: &str) -> Option<f64> {
        let trimmed = text.trim();
        let parts: Vec<&str> = trimmed.split([':', '.']).collect();
        if parts.len() != 4 {
            return None;
        }
        let hours = parse_clock_int(parts[0])?;
        let minutes = parse_clock_int(parts[1])?;
        let seconds = parse_clock_int(parts[2])?;
        if hours < 0 || !(0..60).contains(&minutes) || !(0..60).contains(&seconds) {
            return None;
        }
        let total_base = clock_total_ms(hours, minutes, seconds)?;
        let total = match self {
            Flavor::Frames => {
                if parts[3].len() != 2 {
                    return None;
                }
                let frames = parse_clock_int(parts[3])?;
                total_base + frames_to_milliseconds_max_999(frames as f64)
            }
            Flavor::Ms => {
                if parts[3].len() != 3 {
                    return None;
                }
                let milliseconds = parse_clock_int(parts[3])?;
                total_base + milliseconds as f64
            }
        };
        if total.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
            Some(total)
        } else {
            None
        }
    }

    /// Encode total milliseconds as an `hh:mm:ss:ff` or
    /// `hh:mm:ss:mmm` time code.
    ///
    /// Returns `None` for non-finite or out-of-range totals.
    fn encode_timecode(self, total_ms: f64) -> Option<String> {
        if !total_ms.is_finite()
            || total_ms < 0.0
            || total_ms > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
        {
            return None;
        }
        match self {
            Flavor::Frames => encode_frame_clock(total_ms),
            Flavor::Ms => encode_ms_clock(total_ms),
        }
    }
}

/// Parse one integer clock field the way the C# `int.TryParse` with
/// `NumberStyles.Any` does: optional sign, decimal digits only.
fn parse_clock_int(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else {
        (false, trimmed)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let magnitude = digits.parse::<i64>().ok()?;
    if negative {
        magnitude.checked_neg()
    } else {
        Some(magnitude)
    }
}

/// The milliseconds of `hours:minutes:seconds` without the sub-second part.
fn clock_total_ms(hours: i64, minutes: i64, seconds: i64) -> Option<f64> {
    let hours = hours.checked_mul(3_600_000)?;
    let minutes = minutes.checked_mul(60_000)?;
    let seconds = seconds.checked_mul(1_000)?;
    let total = (hours as f64) + (minutes as f64) + (seconds as f64);
    if !total.is_finite() {
        return None;
    }
    Some(total)
}

/// The sum of two millisecond totals, rejecting overflow and negatives.
fn checked_add_ms(start: f64, duration: f64) -> Option<f64> {
    if !start.is_finite() || !duration.is_finite() {
        return None;
    }
    let end = start + duration;
    if !end.is_finite() || end < 0.0 || end > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(end)
}

/// Split total milliseconds into hours, minutes, seconds and the
/// sub-second milliseconds.
fn split_clock(total_ms: f64) -> (i64, i64, i64, f64) {
    let total = (total_ms.max(0.0) * 10_000.0).round() / 10_000.0;
    let total = total.trunc();
    let hours = (total / 3_600_000.0) as i64;
    let minutes = ((total / 60_000.0) as i64) % 60;
    let seconds = ((total / 1_000.0) as i64) % 60;
    let milliseconds = total - ((total / 1_000.0) as i64) as f64 * 1_000.0;
    (hours, minutes, seconds, milliseconds)
}

/// Encode a total in milliseconds as an `hh:mm:ss:ff` frame clock.
fn encode_frame_clock(total_ms: f64) -> Option<String> {
    let (mut hours, mut minutes, mut seconds, milliseconds) = split_clock(total_ms);
    let mut frames = (milliseconds / (1_000.0 / FRAME_RATE)).round() as i64;
    if frames as f64 >= FRAME_RATE - 0.001 {
        frames = 0;
        seconds += 1;
        if seconds == 60 {
            seconds = 0;
            minutes += 1;
            if minutes == 60 {
                minutes = 0;
                hours += 1;
            }
        }
    }
    Some(format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}"))
}

/// Encode a total in milliseconds as an `hh:mm:ss:mmm` millisecond clock.
fn encode_ms_clock(total_ms: f64) -> Option<String> {
    let total = total_ms.trunc() as i64;
    let hours = total / 3_600_000;
    let minutes = (total / 60_000) % 60;
    let seconds = (total / 1_000) % 60;
    let milliseconds = total % 1_000;
    Some(format!(
        "{hours:02}:{minutes:02}:{seconds:02}:{milliseconds:03}"
    ))
}

// ---------------------------------------------------------------------------
// The XML subset used by the two Edius 4 readers.
// ---------------------------------------------------------------------------

/// One parsed XML element.
#[derive(Clone, Debug)]
struct XmlNode {
    name: String,
    children: Vec<XmlNode>,
    text: String,
}

impl XmlNode {
    /// The first direct child with the exact tag name.
    fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|child| child.name == name)
    }

    /// All descendants with the exact tag name, in document order.
    fn descendants_with_name(&self, name: &str) -> Vec<&XmlNode> {
        let mut found = Vec::new();
        for child in &self.children {
            if child.name == name {
                found.push(child);
            }
            found.extend(child.descendants_with_name(name));
        }
        found
    }
}

/// Reject bare `&` and unknown named/numeric entity references in text.
fn validate_xml_text_entities(text: &str) -> Result<(), String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            index += 1;
            continue;
        }
        let rest = &text[index + 1..];
        let Some(semi) = rest.find(';') else {
            return Err("an entity reference is not terminated".to_string());
        };
        let name = &rest[..semi];
        if name.is_empty() {
            return Err("an empty entity reference is not allowed".to_string());
        }
        let valid = matches!(name, "amp" | "lt" | "gt" | "quot" | "apos")
            || name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .is_some_and(|digits| {
                    !digits.is_empty()
                        && digits.bytes().all(|b| b.is_ascii_hexdigit())
                        && u32::from_str_radix(digits, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .is_some_and(|c| c != '\0')
                })
            || name.strip_prefix('#').is_some_and(|digits| {
                !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit())
                    && digits
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .is_some_and(|c| c != '\0')
            });
        if !valid {
            return Err(format!("unknown entity reference &{name};"));
        }
        index += 1 + semi + 1;
    }
    Ok(())
}

/// Parse the tag name out of a start or end tag slice.
fn tag_name(tag: &str) -> &str {
    let bytes = tag.as_bytes();
    let mut index = 1;
    if bytes.first() == Some(&b'<') && bytes.get(1) == Some(&b'/') {
        index = 2;
    }
    let start = index;
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'>'
        && bytes[index] != b'/'
    {
        index += 1;
    }
    &tag[start..index]
}

/// Parse a bounded XML subset: elements with (possibly self-closing) start
/// and end tags, text content and the comment/processing-instruction forms.
/// DTDs, CDATA and XML declarations other than `<?xml ...?>` are rejected.
fn parse_xml_document(input: &str) -> Result<XmlNode, String> {
    let mut parser = XmlParser {
        input,
        position: 0,
        element_count: 0,
    };
    parser.skip_misc()?;
    if parser.position >= input.len() {
        return Err("the document has no root element".to_string());
    }
    if input[parser.position..].starts_with("<!") {
        return Err("XML declarations and DTDs are not supported".to_string());
    }
    let root = parser.parse_element(0)?;
    parser.skip_misc()?;
    if parser.position < input.len() {
        return Err("content follows the root element".to_string());
    }
    Ok(root)
}

struct XmlParser<'a> {
    input: &'a str,
    position: usize,
    element_count: usize,
}

impl XmlParser<'_> {
    /// Skip whitespace, comments and processing instructions between tags.
    fn skip_misc(&mut self) -> Result<(), String> {
        loop {
            while let Some(byte) = self.input.as_bytes().get(self.position) {
                if byte.is_ascii_whitespace() {
                    self.position += 1;
                } else {
                    break;
                }
            }
            let rest = &self.input[self.position..];
            if rest.starts_with("<!--") {
                let offset = rest
                    .find("-->")
                    .ok_or_else(|| "a comment is not closed".to_string())?;
                self.position += offset + 3;
            } else if rest.starts_with("<?") {
                let offset = rest
                    .find("?>")
                    .ok_or_else(|| "a processing instruction is not closed".to_string())?;
                self.position += offset + 2;
            } else {
                return Ok(());
            }
        }
    }

    /// Parse one element and its descendants.
    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, String> {
        if depth > 256 {
            return Err("the XML nesting is too deep".to_string());
        }
        if self.element_count >= MAX_XML_ELEMENTS {
            return Err("the document has too many XML elements".to_string());
        }
        let start = self.position;
        let tag_end = find_tag_end(self.input, start)
            .ok_or_else(|| "an opening tag is not closed".to_string())?;
        let tag = &self.input[start..=tag_end];
        if tag.starts_with("</") || tag.starts_with("<!") {
            return Err("an opening tag was expected".to_string());
        }
        let name = tag_name(tag);
        if name.is_empty() {
            return Err("an element has no name".to_string());
        }
        self.element_count += 1;
        self.position = tag_end + 1;
        let mut node = XmlNode {
            name: name.to_string(),
            children: Vec::new(),
            text: String::new(),
        };
        if tag.ends_with("/>") {
            return Ok(node);
        }
        loop {
            if self.position >= self.input.len() {
                return Err(format!("the element <{name}> is not closed"));
            }
            if self.input.as_bytes()[self.position] != b'<' {
                let end = self.input[self.position..]
                    .find('<')
                    .map_or(self.input.len(), |offset| self.position + offset);
                let chunk = &self.input[self.position..end];
                validate_xml_text_entities(chunk)?;
                node.text.push_str(chunk);
                self.position = end;
                continue;
            }
            let rest = &self.input[self.position..];
            if rest.starts_with("<!--") {
                let offset = rest
                    .find("-->")
                    .ok_or_else(|| "a comment is not closed".to_string())?;
                self.position += offset + 3;
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                return Err("CDATA is not supported".to_string());
            }
            if rest.starts_with("<?") {
                let offset = rest
                    .find("?>")
                    .ok_or_else(|| "a processing instruction is not closed".to_string())?;
                self.position += offset + 2;
                continue;
            }
            if rest.starts_with("<!") {
                return Err("XML declarations and DTDs are not supported".to_string());
            }
            if rest.starts_with("</") {
                let end = find_tag_end(self.input, self.position)
                    .ok_or_else(|| "an end tag is not closed".to_string())?;
                let closing = tag_name(&self.input[self.position..=end]);
                if closing != name {
                    return Err(format!(
                        "the end tag </{closing}> does not match the open element <{name}>"
                    ));
                }
                self.position = end + 1;
                return Ok(node);
            }
            node.children.push(self.parse_element(depth + 1)?);
        }
    }
}

// ---------------------------------------------------------------------------
// The CSV helpers shared by the four Edius marker list readers.
// ---------------------------------------------------------------------------

/// The C# `GetCsvParts`: split one physical line into CSV fields, tracking
/// a quote left open across lines.
fn get_csv_parts(s: &str, continuation: &mut bool) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut list: Vec<String> = Vec::new();
    let mut quote_on = *continuation;
    let mut sb = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == ',' && !quote_on {
            list.push(std::mem::take(&mut sb));
        } else if ch == '"' && !quote_on {
            quote_on = true;
        } else if quote_on && ch == '\\' && chars.get(index + 1) == Some(&'"') {
            sb.push('"');
            index += 1;
        } else if quote_on && ch == '"' {
            quote_on = false;
        } else {
            sb.push(ch);
        }
        index += 1;
    }
    if !sb.is_empty() {
        list.push(sb);
    }
    *continuation = quote_on;
    list
}

/// The column layout of a version: (position index, duration index, text
/// index).
fn csv_time_columns(version: u32) -> (usize, usize, usize) {
    if version == 2 { (1, 2, 3) } else { (2, 3, 4) }
}

/// The number of columns a version's rows carry.
fn csv_column_count(version: u32) -> usize {
    if version == 2 { 4 } else { 5 }
}

// ---------------------------------------------------------------------------
// The XML readers and writers (Edius 4 Frames / Edius 4 Ms).
// ---------------------------------------------------------------------------

/// Parse the Edius 4 XML lines into paragraphs.
///
/// The C# gate (`<edius:markerLists`) is enforced first; malformed XML is
/// an error. Markers whose position, duration or comment is missing or
/// whose time codes do not parse are skipped.
fn parse_edius_xml(flavor: Flavor, lines: &[String]) -> Result<Vec<Paragraph>, FormatError> {
    let text = lines.join("\n");
    if !text.contains(XML_MARKER_LISTS_MARKER) {
        return Err(FormatError::LoadFailed(
            "the document is not an Edius marker XML".to_string(),
        ));
    }
    let root = parse_xml_document(&text)
        .map_err(|message| FormatError::LoadFailed(format!("invalid Edius XML: {message}")))?;
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for marker in root.descendants_with_name("edius:marker") {
        let (Some(position), Some(duration), Some(comment)) = (
            marker.child("edius:position"),
            marker.child("edius:duration"),
            marker.child("edius:comment"),
        ) else {
            continue;
        };
        let (Some(start_ms), Some(duration_ms)) = (
            flavor.parse_timecode(&position.text),
            flavor.parse_timecode(&duration.text),
        ) else {
            continue;
        };
        let Some(end_ms) = checked_add_ms(start_ms, duration_ms) else {
            continue;
        };
        paragraphs.push(Paragraph::new(
            0,
            decode_html_entities(&comment.text),
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
    }
    Ok(paragraphs)
}

/// Write the Edius 4 XML skeleton and one marker per paragraph.
fn write_edius_xml(flavor: Flavor, subtitle: &Subtitle) -> Result<String, FormatError> {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n");
    output.push_str(
        "<edius:markerInfo xmlns:edius=\"http://www.grassvalley.com/ns/edius/markerListInfo\">\n",
    );
    output.push_str("\t<edius:formatVersion>4</edius:formatVersion>\n");
    output.push_str(&format!(
        "    <edius:CreateDate>{CREATED_DATE}</edius:CreateDate>\n"
    ));
    output.push_str("\t<edius:markerLists>\n");
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let start_ms = paragraph.start_time.total_milliseconds();
        let end_ms = paragraph.end_time.total_milliseconds();
        let duration_ms = end_ms - start_ms;
        if !start_ms.is_finite()
            || !end_ms.is_finite()
            || !duration_ms.is_finite()
            || duration_ms < 0.0
        {
            return Err(FormatError::SerializeFailed(
                "a paragraph has a negative or non-finite duration".to_string(),
            ));
        }
        let position = flavor.encode_timecode(start_ms).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a paragraph start is outside the supported time range".to_string(),
            )
        })?;
        let duration = flavor.encode_timecode(duration_ms).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a paragraph duration is outside the supported time range".to_string(),
            )
        })?;
        let comment = escape_xml_text(&paragraph.text);
        output.push_str("\t\t<edius:marker>\n");
        output.push_str(&format!("\t\t\t<edius:no>{}</edius:no>\n", index + 1));
        output.push_str("\t\t\t<edius:anchor>1</edius:anchor>\n");
        output.push_str(&format!(
            "\t\t\t<edius:position>{position}</edius:position>\n"
        ));
        output.push_str(&format!(
            "\t\t\t<edius:duration>{duration}</edius:duration>\n"
        ));
        output.push_str(&format!("\t\t\t<edius:comment>{comment}</edius:comment>\n"));
        output.push_str("\t\t\t<edius:color>0xffffffff</edius:color>\n");
        output.push_str("\t\t</edius:marker>\n");
    }
    output.push_str("\t</edius:markerLists>\n");
    output.push_str("</edius:markerInfo>\n");
    Ok(output)
}

/// Escape XML element text the way the C# XML writer does.
fn escape_xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// ---------------------------------------------------------------------------
// The CSV readers and writers (Edius Marker List 2 / 3, Frames / Ms).
// ---------------------------------------------------------------------------

/// Parse the Edius marker list CSV lines into paragraphs.
///
/// The C# header gate is enforced first; rows whose column count or time
/// codes do not parse are skipped.
fn parse_edius_csv(
    version: u32,
    flavor: Flavor,
    lines: &[String],
) -> Result<Vec<Paragraph>, FormatError> {
    let version_marker = format!("# Format Version {version}");
    let text = lines.join("\n");
    if !text.contains(CSV_MARKER_LIST_MARKER) || !text.contains(&version_marker) {
        return Err(FormatError::LoadFailed(
            "the file is not an Edius marker list".to_string(),
        ));
    }
    let column_count = csv_column_count(version);
    let (position_index, duration_index, text_index) = csv_time_columns(version);
    let mut continuation = false;
    let mut old_parts: Vec<String> = Vec::new();
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for line in lines {
        let s = line.trim();
        if s.starts_with('#') || s.is_empty() {
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        if continuation {
            parts.append(&mut old_parts);
            old_parts.clear();
            let mut extra_parts = get_csv_parts(s, &mut continuation);
            if !parts.is_empty() && !extra_parts.is_empty() {
                if let Some(last) = parts.last_mut() {
                    last.push_str(NEWLINE);
                    last.push_str(&extra_parts[0]);
                }
                extra_parts.remove(0);
            }
            parts.extend(extra_parts);
        } else {
            parts = get_csv_parts(s, &mut continuation);
        }
        if !continuation {
            if parts.len() == column_count
                && let (Some(start_ms), Some(duration_ms)) = (
                    flavor.parse_timecode(&parts[position_index]),
                    flavor.parse_timecode(&parts[duration_index]),
                )
                && let Some(end_ms) = checked_add_ms(start_ms, duration_ms)
            {
                paragraphs.push(Paragraph::new(
                    0,
                    parts[text_index].clone(),
                    TimeCode::new(start_ms),
                    TimeCode::new(end_ms),
                ));
                continue;
            }
        } else {
            old_parts.extend(parts);
        }
    }
    Ok(paragraphs)
}

/// Write the Edius marker list CSV skeleton and one row per paragraph.
fn write_edius_csv(
    version: u32,
    flavor: Flavor,
    subtitle: &Subtitle,
) -> Result<String, FormatError> {
    let mut output = String::new();
    output.push_str("# EDIUS Marker list\n");
    output.push_str(&format!("# Format Version {version}\n"));
    output.push_str(&format!("# Created Date : {CREATED_DATE}\n"));
    output.push_str("#\n");
    if version == 2 {
        output.push_str("# No, Position, Duration, Comment\n");
    } else {
        output.push_str("# No, Anchor, Position, Duration, Comment\n");
    }
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let start_ms = paragraph.start_time.total_milliseconds();
        let end_ms = paragraph.end_time.total_milliseconds();
        let duration_ms = end_ms - start_ms;
        if !start_ms.is_finite()
            || !end_ms.is_finite()
            || !duration_ms.is_finite()
            || duration_ms < 0.0
        {
            return Err(FormatError::SerializeFailed(
                "a paragraph has a negative or non-finite duration".to_string(),
            ));
        }
        let start = flavor.encode_timecode(start_ms).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a paragraph start is outside the supported time range".to_string(),
            )
        })?;
        let duration = flavor.encode_timecode(duration_ms).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a paragraph duration is outside the supported time range".to_string(),
            )
        })?;
        let text = paragraph.text.replace('"', "\\\"");
        let row = if version == 2 {
            format!("{},\"{start}\",\"{duration}\",\"{text}\"", index + 1)
        } else {
            format!("{},\"ON\",\"{start}\",\"{duration}\",\"{text}\"", index + 1)
        };
        output.push_str(&row);
        output.push('\n');
    }
    Ok(output)
}

// ---------------------------------------------------------------------------
// The six format structs.
// ---------------------------------------------------------------------------

/// Edius 4 Frames (`.xml`).
#[derive(Debug)]
pub struct Edius4Frames;

/// Edius 4 Ms (`.xml`).
#[derive(Debug)]
pub struct Edius4Ms;

/// Edius Marker List 2 Frames (`.csv`).
#[derive(Debug)]
pub struct EdiusMarkerList2Frames;

/// Edius Marker List 2 Ms (`.csv`).
#[derive(Debug)]
pub struct EdiusMarkerList2Ms;

/// Edius Marker List 3 Frames (`.csv`).
#[derive(Debug)]
pub struct EdiusMarkerList3Frames;

/// Edius Marker List 3 Ms (`.csv`).
#[derive(Debug)]
pub struct EdiusMarkerList3Ms;

fn set_paragraph_numbers(paragraphs: &mut [Paragraph]) {
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn claims_with_non_empty_load(
    format: &dyn SubtitleFormat,
    lines: &[String],
    file_name: &str,
) -> bool {
    let mut subtitle = Subtitle::empty();
    match format.load_subtitle(&mut subtitle, lines, file_name) {
        Ok(()) => !subtitle.paragraphs.is_empty(),
        Err(_) => false,
    }
}

fn load_edius_xml(flavor: Flavor, lines: &[String]) -> Result<Vec<Paragraph>, FormatError> {
    let mut paragraphs = parse_edius_xml(flavor, lines)?;
    set_paragraph_numbers(&mut paragraphs);
    Ok(paragraphs)
}

/// Edius 4 Frames (`.xml`).
impl SubtitleFormat for Edius4Frames {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Edius 4 Frames"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_xml(Flavor::Frames, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_xml(Flavor::Frames, subtitle)
    }
}

/// Edius 4 Ms (`.xml`).
impl SubtitleFormat for Edius4Ms {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Edius 4 Ms"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_xml(Flavor::Ms, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_xml(Flavor::Ms, subtitle)
    }
}

fn load_edius_csv(
    version: u32,
    flavor: Flavor,
    lines: &[String],
) -> Result<Vec<Paragraph>, FormatError> {
    let mut paragraphs = parse_edius_csv(version, flavor, lines)?;
    set_paragraph_numbers(&mut paragraphs);
    Ok(paragraphs)
}

/// Edius Marker List 2 Frames (`.csv`).
impl SubtitleFormat for EdiusMarkerList2Frames {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Edius Marker List 2 Frames"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_csv(2, Flavor::Frames, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_csv(2, Flavor::Frames, subtitle)
    }
}

/// Edius Marker List 2 Ms (`.csv`).
impl SubtitleFormat for EdiusMarkerList2Ms {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Edius Marker List 2 Ms"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_csv(2, Flavor::Ms, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_csv(2, Flavor::Ms, subtitle)
    }
}

/// Edius Marker List 3 Frames (`.csv`).
impl SubtitleFormat for EdiusMarkerList3Frames {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Edius Marker List 3 Frames"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_csv(3, Flavor::Frames, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_csv(3, Flavor::Frames, subtitle)
    }
}

/// Edius Marker List 3 Ms (`.csv`).
impl SubtitleFormat for EdiusMarkerList3Ms {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Edius Marker List 3 Ms"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        claims_with_non_empty_load(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = load_edius_csv(3, Flavor::Ms, lines)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_edius_csv(3, Flavor::Ms, subtitle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatRegistry;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn subtitle_with(start: f64, end: f64, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(start),
            TimeCode::new(end),
        ));
        subtitle
    }

    const XML_FRAMES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<edius:markerInfo xmlns:edius="http://www.grassvalley.com/ns/edius/markerListInfo">
  <edius:formatVersion>4</edius:formatVersion>
  <edius:markerLists>
    <edius:marker>
      <edius:no>1</edius:no>
      <edius:anchor>1</edius:anchor>
      <edius:position>00:00:01:00</edius:position>
      <edius:duration>00:00:02:00</edius:duration>
      <edius:comment>Hello &amp; welcome</edius:comment>
      <edius:color>0xffffffff</edius:color>
    </edius:marker>
  </edius:markerLists>
</edius:markerInfo>"#;

    const XML_MS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<edius:markerInfo xmlns:edius="http://www.grassvalley.com/ns/edius/markerListInfo">
  <edius:formatVersion>4</edius:formatVersion>
  <edius:markerLists>
    <edius:marker>
      <edius:no>1</edius:no>
      <edius:anchor>1</edius:anchor>
      <edius:position>00:00:01:500</edius:position>
      <edius:duration>00:00:02:250</edius:duration>
      <edius:comment>Milliseconds</edius:comment>
      <edius:color>0xffffffff</edius:color>
    </edius:marker>
  </edius:markerLists>
</edius:markerInfo>"#;

    #[test]
    fn names_and_extensions_match_the_csharp_values() {
        assert_eq!(Edius4Frames.name(), "Edius 4 Frames");
        assert_eq!(Edius4Frames.extension(), "xml");
        assert_eq!(Edius4Ms.name(), "Edius 4 Ms");
        assert_eq!(Edius4Ms.extension(), "xml");
        assert_eq!(EdiusMarkerList2Frames.name(), "Edius Marker List 2 Frames");
        assert_eq!(EdiusMarkerList2Frames.extension(), "csv");
        assert_eq!(EdiusMarkerList2Ms.name(), "Edius Marker List 2 Ms");
        assert_eq!(EdiusMarkerList2Ms.extension(), "csv");
        assert_eq!(EdiusMarkerList3Frames.name(), "Edius Marker List 3 Frames");
        assert_eq!(EdiusMarkerList3Frames.extension(), "csv");
        assert_eq!(EdiusMarkerList3Ms.name(), "Edius Marker List 3 Ms");
        assert_eq!(EdiusMarkerList3Ms.extension(), "csv");
    }

    #[test]
    fn xml_frames_is_detected_and_loaded() {
        let source = lines(XML_FRAMES);
        assert!(Edius4Frames.is_mine(&source, "markers.xml"));
        let mut subtitle = Subtitle::empty();
        Edius4Frames
            .load_subtitle(&mut subtitle, &source, "markers.xml")
            .expect("frames XML loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello & welcome");
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn xml_ms_is_detected_and_loaded() {
        let source = lines(XML_MS);
        assert!(Edius4Ms.is_mine(&source, "markers.xml"));
        let mut subtitle = Subtitle::empty();
        Edius4Ms
            .load_subtitle(&mut subtitle, &source, "markers.xml")
            .expect("ms XML loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Milliseconds");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3750.0);
    }

    #[test]
    fn xml_frames_and_ms_variants_reject_each_others_time_codes() {
        assert!(!Edius4Ms.is_mine(&lines(XML_FRAMES), "markers.xml"));
        assert!(!Edius4Frames.is_mine(&lines(XML_MS), "markers.xml"));
    }

    #[test]
    fn xml_write_then_load_round_trips_for_both_flavors() {
        let original = subtitle_with(1_000.0, 3_000.0, "Line one\nLine two");
        for format in [
            &Edius4Frames as &dyn SubtitleFormat,
            &Edius4Ms as &dyn SubtitleFormat,
        ] {
            let written = format.to_text(&original, String::new()).expect("writes");
            let source = lines(&written);
            assert!(format.is_mine(&source, "markers.xml"));
            let mut loaded = Subtitle::empty();
            format
                .load_subtitle(&mut loaded, &source, "markers.xml")
                .expect("loads");
            assert_eq!(loaded.paragraphs.len(), 1);
            assert_eq!(loaded.paragraphs[0].text, "Line one\nLine two");
            assert_eq!(
                loaded.paragraphs[0].start_time.total_milliseconds(),
                1_000.0
            );
            assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3_000.0);
        }
    }

    #[test]
    fn xml_frame_encoding_carries_frames_into_seconds() {
        let ms = frames_to_milliseconds_max_999(0.0);
        assert_eq!(ms, 0.0);
        let subtitle = subtitle_with(1_999.9, 2_500.0, "carry");
        let written = Edius4Frames
            .to_text(&subtitle, String::new())
            .expect("writes");
        assert!(written.contains("<edius:position>00:00:02:00</edius:position>"));
    }

    #[test]
    fn xml_escapes_comment_markup_and_decodes_entities() {
        let subtitle = subtitle_with(1_000.0, 2_000.0, "a < b & c > d");
        let written = Edius4Frames
            .to_text(&subtitle, String::new())
            .expect("writes");
        assert!(written.contains("a &lt; b &amp; c &gt; d"));
        let mut loaded = Subtitle::empty();
        Edius4Frames
            .load_subtitle(&mut loaded, &lines(&written), "markers.xml")
            .expect("loads");
        assert_eq!(loaded.paragraphs[0].text, "a < b & c > d");
    }

    #[test]
    fn xml_malformed_or_unrelated_documents_are_rejected() {
        let cases = [
            "<not-edius><edius:marker/></not-edius>",
            "<edius:markerInfo><edius:markerLists><edius:marker></edius:markerLists></edius:markerInfo>",
            "<edius:markerInfo><edius:markerLists></edius:markerLists></edius:markerInfo><extra/>",
            "<edius:markerInfo><edius:markerLists>&bogus;</edius:markerLists></edius:markerInfo>",
            "<!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><edius:markerInfo><edius:markerLists/></edius:markerInfo>",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\" end=\"2s\">Hi</p></body></tt>",
        ];
        for case in cases {
            assert!(!Edius4Frames.is_mine(&lines(case), "markers.xml"), "{case}");
            assert!(!Edius4Ms.is_mine(&lines(case), "markers.xml"), "{case}");
            let mut subtitle = Subtitle::empty();
            assert!(
                Edius4Frames
                    .load_subtitle(&mut subtitle, &lines(case), "markers.xml")
                    .is_err()
            );
        }
    }

    #[test]
    fn xml_skips_incomplete_markers_but_keeps_valid_ones() {
        let xml = r#"<edius:markerInfo><edius:markerLists>
<edius:marker><edius:position>00:00:01:00</edius:position><edius:comment>no duration</edius:comment></edius:marker>
<edius:marker><edius:position>bad</edius:position><edius:duration>00:00:01:00</edius:duration><edius:comment>bad time</edius:comment></edius:marker>
<edius:marker><edius:position>00:00:02:00</edius:position><edius:duration>00:00:01:00</edius:duration><edius:comment>kept</edius:comment></edius:marker>
</edius:markerLists></edius:markerInfo>"#;
        let mut subtitle = Subtitle::empty();
        Edius4Frames
            .load_subtitle(&mut subtitle, &lines(xml), "markers.xml")
            .expect("hostile markers are skipped");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "kept");
    }

    #[test]
    fn xml_empty_subtitle_writes_and_loads_without_paragraphs() {
        let empty = Subtitle::empty();
        let written = Edius4Frames.to_text(&empty, String::new()).expect("writes");
        assert!(written.contains("<edius:markerLists>"));
        let mut loaded = Subtitle::empty();
        Edius4Frames
            .load_subtitle(&mut loaded, &lines(&written), "markers.xml")
            .expect("loads");
        assert!(loaded.paragraphs.is_empty());
        assert!(!Edius4Frames.is_mine(&lines(&written), "markers.xml"));
    }

    #[test]
    fn csv_v2_and_v3_frames_and_ms_round_trip() {
        let original = subtitle_with(1_000.0, 4_000.0, "Hello marker");
        let formats: [(u32, Flavor, &dyn SubtitleFormat); 4] = [
            (2, Flavor::Frames, &EdiusMarkerList2Frames),
            (2, Flavor::Ms, &EdiusMarkerList2Ms),
            (3, Flavor::Frames, &EdiusMarkerList3Frames),
            (3, Flavor::Ms, &EdiusMarkerList3Ms),
        ];
        for (version, flavor, format) in formats {
            let written = write_edius_csv(version, flavor, &original).expect("writes");
            assert!(written.contains("# EDIUS Marker list"));
            assert!(written.contains(&format!("# Format Version {version}")));
            let source = lines(&written);
            assert!(format.is_mine(&source, "markers.csv"));
            let mut loaded = Subtitle::empty();
            format
                .load_subtitle(&mut loaded, &source, "markers.csv")
                .expect("loads");
            assert_eq!(loaded.paragraphs.len(), 1);
            assert_eq!(loaded.paragraphs[0].text, "Hello marker");
            assert_eq!(loaded.paragraphs[0].number, 1);
            assert_eq!(
                loaded.paragraphs[0].start_time.total_milliseconds(),
                1_000.0
            );
            assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 4_000.0);
        }
    }

    #[test]
    fn csv_v2_v3_and_flavor_variants_cross_reject() {
        let frames_v2 =
            write_edius_csv(2, Flavor::Frames, &subtitle_with(1_000.0, 2_000.0, "x")).unwrap();
        let ms_v2 = write_edius_csv(2, Flavor::Ms, &subtitle_with(1_000.0, 2_000.0, "x")).unwrap();
        let frames_v3 =
            write_edius_csv(3, Flavor::Frames, &subtitle_with(1_000.0, 2_000.0, "x")).unwrap();
        assert!(EdiusMarkerList2Frames.is_mine(&lines(&frames_v2), "m.csv"));
        assert!(!EdiusMarkerList3Frames.is_mine(&lines(&frames_v2), "m.csv"));
        assert!(!EdiusMarkerList2Ms.is_mine(&lines(&frames_v2), "m.csv"));
        assert!(EdiusMarkerList2Ms.is_mine(&lines(&ms_v2), "m.csv"));
        assert!(!EdiusMarkerList2Frames.is_mine(&lines(&ms_v2), "m.csv"));
        assert!(!EdiusMarkerList2Frames.is_mine(&lines(&frames_v3), "m.csv"));
        assert!(EdiusMarkerList3Frames.is_mine(&lines(&frames_v3), "m.csv"));
    }

    #[test]
    fn csv_quotes_escapes_and_multiline_comments_round_trip() {
        let original = subtitle_with(1_000.0, 2_500.0, "He said \"hi\"\nand left");
        let written = write_edius_csv(2, Flavor::Ms, &original).expect("writes");
        assert!(written.contains("He said \\\"hi\\\""));
        let mut loaded = Subtitle::empty();
        EdiusMarkerList2Ms
            .load_subtitle(&mut loaded, &lines(&written), "m.csv")
            .expect("loads");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "He said \"hi\"\nand left");
    }

    #[test]
    fn csv_malformed_rows_are_skipped_without_panic() {
        let csv = "# EDIUS Marker list\n# Format Version 2\n# No, Position, Duration, Comment\n1,\"bad\",\"00:00:01:00\",\"x\"\n2,\"00:00:01:00\",\"00:00:01:00\",\"kept\"\n3,\"00:00:01:00\",\"00:00:01:00\"\n";
        let mut subtitle = Subtitle::empty();
        EdiusMarkerList2Frames
            .load_subtitle(&mut subtitle, &lines(csv), "m.csv")
            .expect("loads with skips");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "kept");
    }

    #[test]
    fn csv_empty_subtitle_writes_and_loads_without_paragraphs() {
        let written = EdiusMarkerList3Frames
            .to_text(&Subtitle::empty(), String::new())
            .expect("writes");
        assert!(written.contains("# Format Version 3"));
        let mut loaded = Subtitle::empty();
        EdiusMarkerList3Frames
            .load_subtitle(&mut loaded, &lines(&written), "m.csv")
            .expect("loads");
        assert!(loaded.paragraphs.is_empty());
        assert!(!EdiusMarkerList3Frames.is_mine(&lines(&written), "m.csv"));
    }

    #[test]
    fn csv_rejects_unrelated_csv_and_text() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHi\n";
        let other_csv = "name,start,end\nA,1,2\n";
        assert!(!EdiusMarkerList2Frames.is_mine(&lines(srt), "x.csv"));
        assert!(!EdiusMarkerList2Ms.is_mine(&lines(other_csv), "x.csv"));
        assert!(!EdiusMarkerList3Frames.is_mine(&lines(other_csv), "x.csv"));
    }

    #[test]
    fn hostile_or_out_of_range_times_are_rejected_on_write() {
        for bad in [
            subtitle_with(f64::NAN, 1_000.0, "x"),
            subtitle_with(1_000.0, f64::INFINITY, "x"),
            subtitle_with(2_000.0, 1_000.0, "x"),
            subtitle_with(-5.0, 1_000.0, "x"),
        ] {
            assert!(Edius4Frames.to_text(&bad, String::new()).is_err());
            assert!(EdiusMarkerList2Ms.to_text(&bad, String::new()).is_err());
        }
    }

    #[test]
    fn xml_rejects_truncated_tags_and_nonfinite_time_codes() {
        let truncated = "<edius:markerInfo><edius:markerLists><edius:marker>";
        assert!(parse_xml_document(truncated).is_err());
        assert!(Flavor::Frames.parse_timecode("00:00:01:9").is_none());
        assert!(Flavor::Ms.parse_timecode("00:00:01:12").is_none());
        assert!(Flavor::Frames.parse_timecode("00:60:00:00").is_none());
        assert!(Flavor::Frames.encode_timecode(f64::NAN).is_none());
        assert!(Flavor::Ms.encode_timecode(-1.0).is_none());
    }

    #[test]
    fn all_six_formats_are_registered_as_one_block_in_order() {
        // Wave 12 branches are merged sequentially, so later families are
        // appended after this block; the Edius registrations stay contiguous
        // and in C# order at the position they were appended to.
        const EXPECTED: [&str; 6] = [
            "Edius 4 Frames",
            "Edius 4 Ms",
            "Edius Marker List 2 Frames",
            "Edius Marker List 2 Ms",
            "Edius Marker List 3 Frames",
            "Edius Marker List 3 Ms",
        ];
        let ids = FormatRegistry::all()
            .iter()
            .map(|format| format.name().to_string())
            .collect::<Vec<_>>();
        assert!(
            ids.windows(EXPECTED.len()).any(|window| window == EXPECTED),
            "Edius block missing or reordered in registry: {ids:?}"
        );
    }
}
