//! Wave 16 format pack E3b: IAI subtitle, OpenDVT and Oresme Docx document.
//!
//! C# references (in `SubtitleEdit/src/libse/SubtitleFormats/`):
//! - `IaiSub.cs`
//! - `OpenDvt.cs`
//! - `OresmeDocXDocument.cs`
//!
//! # Documented differences / limits
//!
//! - [`IaiSub`] is registered as a binary format ([`BinarySubtitleFormat`]),
//!   matching the C# registry, which lists it among `GetBinaryFormats`. The C#
//!   `LoadSubtitle` ignores the decoded lines and re-reads the file; the port
//!   parses the bytes the binary API hands it, which is the same data without a
//!   second disk read. The C# writer throws `NotImplementedException`, so
//!   [`IaiSub::to_bytes`] returns a typed `SerializeFailed` refusal.
//! - IAI text bytes are appended one byte at a time. .NET's `Encoding.Default`
//!   on .NET Core is UTF-8, which turns every non-ASCII byte into U+FFFD; the
//!   port maps each byte to the code point of the same value (Latin-1), so
//!   accented text survives instead of being replaced.
//! - `RecalculateDisplayTimes` runs with the C# default constants: max
//!   25 chars/s, optimal 15 chars/s, 24 ms minimum gap between lines and the
//!   1000-8000 ms display bounds.
//! - [`OpenDvt`] and [`OresmeDocXDocument`] are parsed by a small
//!   dependency-free XML scanner (no DTD, no namespace resolution beyond
//!   literal prefixes). Entity references are the five XML entities plus
//!   numeric references; well-formedness is checked and a malformed document
//!   is rejected.
//! - Both XML writers build the document text directly with two-space
//!   indentation instead of serializing through .NET `XmlWriter`. The element
//!   tree, attribute values and escaped text match the C# documents; the XML
//!   declaration is always `<?xml version="1.0" encoding="utf-8"?>` (the C#
//!   writer preserves the declaration spelling of the loaded document).
//! - `HtmlUtil.RemoveHtmlTags(text, true)` is approximated with the crate's
//!   HTML tag stripper after SSA tag removal; the C# extra repairs (`< `
//!   italic fix-up, `<box>`/`<v>`/`<c>` handling) are not reproduced.
//! - [`OresmeDocXDocument`]: C# treats damaged XML as "not mine"
//!   (`_errorCount = 1` and an empty subtitle); the port returns `Ok` with no
//!   paragraphs for the same input. A row whose time code cannot be decoded
//!   is counted as an error and skipped, keeping the other rows.
//! - Line breaks: C# `AppendLine`/`Environment.NewLine` become the crate's
//!   [`NEWLINE`] (`"\n"`). The Oresme writer also folds a lone `\r` into a
//!   line break; the C# writer keeps it inside the `w:t` text.

use std::fmt::Write as _;

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_carried, renumber};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_at, frames_to_milliseconds_max_999_at,
    optimal_display_milliseconds, remove_ssa_tags, strip_html_tags, visible_character_count,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;
/// C# `GeneralSettings.SubtitleMaximumCharactersPerSeconds` default.
const MAXIMUM_CPS: f64 = 25.0;
/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
///
/// The display bounds (1000-8000 ms) are applied inside
/// [`optimal_display_milliseconds`].
const MINIMUM_GAP: f64 = 24.0;

/// Join lines the way the C# `SubtitleFormat.JoinLinesTrimmed` does.
fn join_lines_trimmed(lines: &[String]) -> String {
    let mut joined = String::new();
    for line in lines {
        joined.push_str(line);
        joined.push('\n');
    }
    joined.trim().to_string()
}

/// `HtmlUtil.RemoveHtmlTags(text, true)` for the practical subset: SSA tags are
/// removed first, then HTML-style tags.
fn remove_html_tags(text: &str) -> String {
    strip_html_tags(&remove_ssa_tags(text, false, false))
}

// ===========================================================================
// IaiSub - IAI subtitle (.sub), binary
// ===========================================================================

/// IAI subtitle (`.sub`) - C# `IaiSub`.
///
/// A byte container whose paragraphs are found by scanning for an eight-byte
/// `0xff` marker (or a `1a 00 .. 00 00` marker), followed by a two-byte
/// little-endian frame count for the start time, a second one for the end
/// time, and length-prefixed text chunks whose first seven bytes are control
/// data. Display times are recalculated after loading, as in C#.
#[derive(Debug, Default)]
pub struct IaiSub;

/// C# lower size bound is exclusive: `fi.Length > 100`.
const IAI_MIN_SIZE_EXCLUSIVE: usize = 100;
/// C# upper size bound is exclusive: `fi.Length < 1024000`.
const IAI_MAX_SIZE_EXCLUSIVE: usize = 1_024_000;
/// The header signature the C# `IsMine` compares.
const IAI_SIGNATURE: &[u8; 8] = b"IAI_SUBT";

impl IaiSub {
    fn claims(bytes: &[u8], file_name: &str) -> bool {
        !file_name.is_empty()
            && file_name.to_ascii_lowercase().ends_with(".sub")
            && bytes.len() > IAI_MIN_SIZE_EXCLUSIVE
            && bytes.len() < IAI_MAX_SIZE_EXCLUSIVE
            && bytes.starts_with(IAI_SIGNATURE)
    }

    /// The C# `DecodeTimeCode`: a two-byte little-endian frame count.
    fn decode_time_code(buffer: &[u8], index: usize) -> TimeCode {
        let frames = u32::from(buffer[index]) | (u32::from(buffer[index + 1]) << 8);
        TimeCode::new(frames_to_milliseconds_at(
            f64::from(frames),
            DEFAULT_FRAME_RATE,
        ))
    }

    /// Parse the whole buffer the way the C# `LoadSubtitle` loop does.
    fn parse(buffer: &[u8]) -> Vec<Paragraph> {
        let mut paragraphs = Vec::new();
        let mut index = 32usize;
        while index < buffer.len() {
            let before = index;
            if let Some(paragraph) = Self::get_paragraph(&mut index, buffer) {
                paragraphs.push(paragraph);
            }
            if index <= before {
                // The C# loop only advances the index; keep that invariant so a
                // hostile buffer can never spin here.
                break;
            }
        }
        paragraphs
    }

    /// The C# `GetParagraph(ref int index, byte[] buffer)`, bounds checked.
    fn get_paragraph(index: &mut usize, buffer: &[u8]) -> Option<Paragraph> {
        let mut paragraph_found1 = false;
        let mut paragraph_found2 = false;
        while *index < buffer.len() && !(paragraph_found1 || paragraph_found2) {
            if *index > buffer.len().saturating_sub(15) {
                *index = index.saturating_add(20);
                return None;
            }
            // The guard above leaves at least eight readable bytes.
            paragraph_found1 = buffer[*index..*index + 8].iter().all(|byte| *byte == 0xff);
            paragraph_found2 = buffer[*index] == 0x1a
                && buffer[*index + 1] == 0x00
                && buffer[*index + 4] == 0x00
                && buffer[*index + 5] == 0x00;
            *index += 1;
        }
        if paragraph_found1 {
            *index += 7;
        } else {
            *index += 9;
        }
        if *index + 5 >= buffer.len() {
            return None;
        }
        let start_time = Self::decode_time_code(buffer, *index);
        *index += 4;
        if *index + 5 >= buffer.len() {
            return None;
        }
        let end_time = Self::decode_time_code(buffer, *index);

        let mut text = String::new();
        *index += 12;
        let start_text = *index;
        let max = start_text.saturating_add(100);
        while *index < buffer.len().saturating_sub(5)
            && buffer[*index] > 0
            && !(*index > start_text
                && buffer[*index - 1] == 0
                && buffer[*index] == 0x1a
                && buffer[*index + 1] == 0
                && ((buffer[*index + 4] == 0x00 && buffer[*index + 5] == 0x00)
                    || (buffer[*index + 4] == 0xff && buffer[*index + 5] == 0xff)))
            && *index < max
        {
            if *index + 5 >= buffer.len() {
                return None;
            }
            let length = usize::from(buffer[*index]);
            if *index + length > buffer.len() {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return None;
                }
                return Some(Paragraph::new(0, trimmed.to_string(), start_time, end_time));
            }
            for offset in 7..length {
                if buffer[*index + offset] >= 32 {
                    text.push(char::from(buffer[*index + offset]));
                }
            }
            text.push('\n');
            *index += length;
        }
        *index = index.saturating_sub(1);
        Some(Paragraph::new(
            0,
            text.trim().to_string(),
            start_time,
            end_time,
        ))
    }

    /// `Subtitle.RecalculateDisplayTimes(maxCharactersPerSecond, null,
    /// optimalCharactersPerSecond)` with the C# defaults for the gap and the
    /// display bounds.
    fn recalculate_display_times(subtitle: &mut Subtitle) {
        let count = subtitle.paragraphs.len();
        for index in 0..count {
            let (start, characters, duration) = {
                let paragraph = &subtitle.paragraphs[index];
                (
                    paragraph.start_time.total_milliseconds(),
                    visible_character_count(&paragraph.text) as f64,
                    optimal_display_milliseconds(&paragraph.text, OPTIMAL_CPS),
                )
            };
            let mut end = start + duration;

            let elapsed = end - start;
            let characters_per_second = if elapsed < 1.0 {
                999.0
            } else {
                characters / (elapsed / 1000.0)
            };
            if characters_per_second > MAXIMUM_CPS {
                let mut max_duration = (characters / MAXIMUM_CPS * 1000.0).floor();
                if characters / (max_duration / 1000.0) > MAXIMUM_CPS {
                    max_duration += 1.0;
                }
                end = start + max_duration;
            }

            let best_end = if index + 1 < count {
                subtitle.paragraphs[index + 1]
                    .start_time
                    .total_milliseconds()
                    - MINIMUM_GAP
            } else {
                f64::MAX
            };
            if end > best_end {
                end = best_end;
            }
            if end - start <= 0.0 {
                end = start + 1.0;
            }
            subtitle.paragraphs[index].end_time = TimeCode::new(end);
        }
    }
}

impl BinarySubtitleFormat for IaiSub {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "IAI subtitle"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        Self::claims(bytes, file_name)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = Self::parse(bytes);
        subtitle.header.clear();
        Self::recalculate_display_times(subtitle);
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed("Not implemented!".to_string()))
    }
}

// ===========================================================================
// A minimal XML scanner shared by OpenDvt and OresmeDocXDocument
// ===========================================================================

/// Deepest element nesting accepted; a hostile document cannot exhaust the
/// stack because the scanner is recursive up to this bound only.
const MAX_XML_DEPTH: usize = 256;

/// One parsed XML element.
#[derive(Debug)]
struct XmlElement {
    name: String,
    children: Vec<XmlPart>,
}

/// A child of an XML element.
#[derive(Debug)]
enum XmlPart {
    Element(XmlElement),
    Text(String),
}

/// True for the characters XML 1.0 allows in a document.
fn is_xml_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

/// Decode entity references the way `XmlDocument` requires: the five XML
/// entities and numeric references, all terminated. An unknown reference is
/// malformed XML and returns `None`.
fn decode_xml_entities(raw: &str) -> Option<String> {
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(ampersand) = rest.find('&') {
        output.push_str(&rest[..ampersand]);
        let after = &rest[ampersand + 1..];
        let semicolon = after.find(';')?;
        let entity = &after[..semicolon];
        let decoded = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let value = entity.strip_prefix('#')?;
                let code = match value.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => value.parse::<u32>().ok()?,
                };
                char::from_u32(code).filter(|ch| is_xml_char(*ch))?
            }
        };
        output.push(decoded);
        rest = &after[semicolon + 1..];
    }
    output.push_str(rest);
    Some(output)
}

/// A cursor over an XML document.
struct XmlScanner<'a> {
    input: &'a str,
    position: usize,
}

impl<'a> XmlScanner<'a> {
    fn new(input: &'a str) -> Self {
        let position = if input.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        Self { input, position }
    }

    fn rest(&self) -> &'a str {
        &self.input[self.position..]
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn advance(&mut self, bytes: usize) {
        self.position = self.position.saturating_add(bytes).min(self.input.len());
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if !ch.is_whitespace() {
                break;
            }
            self.advance(ch.len_utf8());
        }
    }

    fn skip_past(&mut self, terminator: &str) -> Option<()> {
        let index = self.rest().find(terminator)?;
        self.advance(index + terminator.len());
        Some(())
    }

    /// Skip the prolog/epilog: whitespace, the XML declaration, comments,
    /// processing instructions and the document type declaration.
    fn skip_misc(&mut self) -> Option<()> {
        loop {
            self.skip_whitespace();
            if self.starts_with("<?") {
                self.skip_past("?>")?;
            } else if self.starts_with("<!--") {
                self.skip_past("-->")?;
            } else if self.starts_with("<!") {
                let rest = self.rest();
                let bytes = rest.as_bytes();
                let mut index = 0usize;
                let mut bracket_depth = 0usize;
                while index < bytes.len() {
                    match bytes[index] {
                        b'[' => bracket_depth += 1,
                        b']' => bracket_depth = bracket_depth.saturating_sub(1),
                        b'>' if bracket_depth == 0 => break,
                        _ => {}
                    }
                    index += 1;
                }
                if index >= bytes.len() {
                    return None;
                }
                self.advance(index + 1);
            } else {
                return Some(());
            }
        }
    }

    /// Read an element or attribute name up to a delimiter.
    fn parse_name(&mut self) -> Option<String> {
        let rest = self.rest();
        let end = rest
            .char_indices()
            .take_while(|(_, ch)| {
                !ch.is_whitespace()
                    && !matches!(ch, '<' | '>' | '/' | '=' | '"' | '\'' | '&' | '!' | '?')
            })
            .map(|(index, ch)| index + ch.len_utf8())
            .last()?;
        let name = rest[..end].to_string();
        self.advance(end);
        Some(name)
    }

    /// Read a quoted attribute value and decode its entities.
    fn parse_quoted_value(&mut self) -> Option<String> {
        let quote = self.rest().chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let after = &self.rest()[1..];
        let end = after.find(quote)?;
        let raw = &after[..end];
        self.advance(1 + end + 1);
        decode_xml_entities(raw)
    }

    fn parse_element(&mut self, depth: usize) -> Option<XmlElement> {
        if depth > MAX_XML_DEPTH || !self.starts_with("<") || self.starts_with("</") {
            return None;
        }
        self.advance(1);
        let name = self.parse_name()?;
        loop {
            self.skip_whitespace();
            if self.starts_with("/>") {
                self.advance(2);
                return Some(XmlElement {
                    name,
                    children: Vec::new(),
                });
            }
            if self.rest().starts_with('>') {
                self.advance(1);
                break;
            }
            self.parse_name()?;
            self.skip_whitespace();
            if !self.rest().starts_with('=') {
                return None;
            }
            self.advance(1);
            self.skip_whitespace();
            // Attributes are validated (well-formed name, quoted value,
            // decodable entities) but none of the three formats needs them.
            self.parse_quoted_value()?;
        }

        let mut children = Vec::new();
        loop {
            if self.rest().is_empty() {
                return None;
            }
            if self.starts_with("</") {
                self.advance(2);
                let closing_name = self.parse_name()?;
                self.skip_whitespace();
                if closing_name != name || !self.rest().starts_with('>') {
                    return None;
                }
                self.advance(1);
                return Some(XmlElement { name, children });
            }
            if self.starts_with("<!--") {
                self.skip_past("-->")?;
            } else if self.starts_with("<![CDATA[") {
                self.advance("<![CDATA[".len());
                let rest = self.rest();
                let end = rest.find("]]>")?;
                if end > 0 {
                    children.push(XmlPart::Text(rest[..end].to_string()));
                }
                self.advance(end + 3);
            } else if self.starts_with("<?") {
                self.skip_past("?>")?;
            } else if self.starts_with("<!") {
                self.skip_past(">")?;
            } else if self.rest().starts_with('<') {
                children.push(XmlPart::Element(self.parse_element(depth + 1)?));
            } else {
                let rest = self.rest();
                let end = rest.find('<').unwrap_or(rest.len());
                let text = decode_xml_entities(&rest[..end])?;
                if !text.is_empty() {
                    children.push(XmlPart::Text(text));
                }
                self.advance(end);
            }
        }
    }
}

/// Parse a complete XML document into its root element.
fn parse_xml_document(input: &str) -> Option<XmlElement> {
    let mut scanner = XmlScanner::new(input);
    scanner.skip_misc()?;
    let root = scanner.parse_element(0)?;
    scanner.skip_misc()?;
    if !scanner.rest().is_empty() {
        return None;
    }
    Some(root)
}

impl XmlElement {
    fn child_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|part| match part {
            XmlPart::Element(element) => Some(element),
            XmlPart::Text(_) => None,
        })
    }

    fn first_child(&self, name: &str) -> Option<&XmlElement> {
        self.child_elements().find(|element| element.name == name)
    }

    fn append_inner_text(&self, output: &mut String) {
        for part in &self.children {
            match part {
                XmlPart::Text(text) => output.push_str(text),
                XmlPart::Element(element) => element.append_inner_text(output),
            }
        }
    }

    fn inner_text(&self) -> String {
        let mut output = String::new();
        self.append_inner_text(&mut output);
        output
    }

    fn collect_descendants<'a>(&'a self, name: &str, output: &mut Vec<&'a XmlElement>) {
        for part in &self.children {
            if let XmlPart::Element(element) = part {
                if element.name == name {
                    output.push(element);
                }
                element.collect_descendants(name, output);
            }
        }
    }
}

/// Every element reachable from `node` by walking `path` one direct child at
/// a time, in document order (the shape of an XPath `a/b/c` expression).
fn descendants_along_path<'a>(node: &'a XmlElement, path: &[&str]) -> Vec<&'a XmlElement> {
    let mut current = vec![node];
    for name in path {
        let mut next = Vec::new();
        for element in current {
            next.extend(element.child_elements().filter(|child| child.name == *name));
        }
        current = next;
    }
    current
}

/// Escape text content the way `XmlWriter` does.
fn escape_xml_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '\r' => output.push_str("&#xD;"),
            _ => output.push(ch),
        }
    }
    output
}

/// Escape an attribute value.
fn escape_xml_attribute(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\r' => output.push_str("&#xD;"),
            '\n' => output.push_str("&#xA;"),
            '\t' => output.push_str("&#x9;"),
            _ => output.push(ch),
        }
    }
    output
}

// ===========================================================================
// OpenDvt - OpenDVT (.xml)
// ===========================================================================

/// OpenDVT (`.xml`) - C# `OpenDvt`.
///
/// A deposition transcript XML: `<OpenDVT>` holds an `<Information>` block and
/// a `<Lines>` list whose `<Line>` children carry a `<TimeMs>` start time and
/// a `<Text>`. End times are not stored; they are derived from reading speed.
#[derive(Debug)]
pub struct OpenDvt;

impl OpenDvt {
    fn load(subtitle: &mut Subtitle, lines: &[String]) -> Result<(), FormatError> {
        let joined = join_lines_trimmed(lines);
        let root = parse_xml_document(&joined)
            .ok_or_else(|| FormatError::LoadFailed("malformed OpenDVT xml".to_string()))?;
        let lines_element = root.first_child("Lines").ok_or_else(|| {
            FormatError::LoadFailed("OpenDVT document has no Lines element".to_string())
        })?;

        let mut paragraphs = Vec::new();
        for node in lines_element.child_elements() {
            let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
            if let Some(text_element) = node.first_child("Text") {
                let mut text = String::new();
                for part in &text_element.children {
                    match part {
                        XmlPart::Element(element) if element.name == "br" => {
                            text.push_str(NEWLINE);
                        }
                        XmlPart::Element(element) => text.push_str(&element.inner_text()),
                        XmlPart::Text(value) => text.push_str(value),
                    }
                }
                paragraph.text = text;
            }
            if let Some(time_element) = node.first_child("TimeMs")
                && let Ok(milliseconds) = time_element.inner_text().trim().parse::<i64>()
            {
                paragraph.start_time = TimeCode::new(milliseconds as f64);
            }
            paragraph.end_time = TimeCode::new(
                paragraph.start_time.total_milliseconds()
                    + optimal_display_milliseconds(&paragraph.text, OPTIMAL_CPS),
            );
            paragraphs.push(paragraph);
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }
}

impl SubtitleFormat for OpenDvt {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "OpenDVT"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = join_lines_trimmed(lines);
        if !joined.contains("OpenDVT") {
            return false;
        }
        let Some(root) = parse_xml_document(&joined) else {
            return false;
        };
        root.first_child("Lines")
            .map(|element| element.child_elements().next().is_some())
            .unwrap_or(false)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        Self::load(subtitle, lines)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        // C# `new Guid().ToString()` is the empty GUID.
        const GUID: &str = "00000000-0000-0000-0000-000000000000";

        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        let _ = writeln!(
            output,
            "<OpenDVT UUID=\"{{{GUID}}}\" ShortID=\"{}\" Type=\"Deposition\" Version=\"1.3\">",
            escape_xml_attribute(&title)
        );
        output.push_str("  <Information>\n");
        output.push_str("    <Origination>\n");
        let _ = writeln!(output, "      <ID>{GUID}</ID>");
        output.push_str("      <AppName>Subtitle Edit</AppName>\n");
        output.push_str("      <AppVersion>2.9</AppVersion>\n");
        output.push_str("      <VendorName>Nikse.dk</VendorName>\n");
        output.push_str("      <VendorPhone />\n");
        output.push_str("      <VendorURL>www.nikse.dk.com</VendorURL>\n");
        output.push_str("    </Origination>\n");
        output.push_str("    <Case>\n");
        output.push_str("      <MatterNumber />\n");
        output.push_str("    </Case>\n");
        output.push_str("    <Deponent>\n");
        output.push_str("      <FirstName />\n");
        output.push_str("      <LastName />\n");
        output.push_str("    </Deponent>\n");
        output.push_str("    <ReportingFirm>\n");
        output.push_str("      <Name />\n");
        output.push_str("    </ReportingFirm>\n");
        output.push_str("    <FirstPageNo>1</FirstPageNo>\n");
        output.push_str("    <LastPageNo>3</LastPageNo>\n");
        output.push_str("    <MaxLinesPerPage>25</MaxLinesPerPage>\n");
        output.push_str("    <Volume>1</Volume>\n");
        output.push_str("    <TakenOn>06/02/2010</TakenOn>\n");
        output.push_str("    <TranscriptVerify />\n");
        output.push_str("    <PrintVerify />\n");
        output.push_str("  </Information>\n");
        let _ = writeln!(output, "  <Lines Count=\"{}\">", subtitle.paragraphs.len());
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let _ = writeln!(output, "    <Line ID=\"{index}\">");
            output.push_str("      <Stream>0</Stream>\n");
            let _ = writeln!(
                output,
                "      <TimeMs>{}</TimeMs>",
                round_to_long(paragraph.start_time.total_milliseconds())
            );
            output.push_str("      <PageNo>1</PageNo>\n");
            output.push_str("      <LineNo>1</LineNo>\n");
            output.push_str("      <QA>-</QA>\n");
            let _ = writeln!(
                output,
                "      <Text>{}</Text>",
                escape_xml_text(&remove_html_tags(&paragraph.text))
            );
            output.push_str("    </Line>\n");
        }
        output.push_str("  </Lines>\n");
        output.push_str("  <Streams Count=\"0\">\n");
        output.push_str("    <Stream ID=\"0\" />\n");
        output.push_str("  </Streams>\n");
        output.push_str("</OpenDVT>");
        Ok(output)
    }
}

/// C# `(long)Math.Round(value)`: banker's rounding, saturated instead of
/// wrapping on a non-finite or out-of-range value.
fn round_to_long(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round_ties_even();
    if rounded >= i64::MAX as f64 {
        i64::MAX
    } else if rounded <= i64::MIN as f64 {
        i64::MIN
    } else {
        rounded as i64
    }
}

// ===========================================================================
// OresmeDocXDocument - Oresme Docx document (.xml)
// ===========================================================================

/// Oresme Docx document (`.xml`) - C# `OresmeDocXDocument`.
///
/// The `document.xml` part of a WordprocessingML file: a table whose rows
/// carry a `HH:MM:SS:FF` time code in the first cell and the cue text in the
/// second. Only start times are stored; each cue ends where the next begins.
#[derive(Debug)]
pub struct OresmeDocXDocument;

/// The document prolog and table preamble (the C# `Layout`, with its single
/// quotes turned into double quotes).
const ORESME_DOCX_HEADER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:wpc="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:w10="urn:schemas-microsoft-com:office:word" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wpi="http://schemas.microsoft.com/office/word/2010/wordprocessingInk" xmlns:wne="http://schemas.microsoft.com/office/word/2006/wordml" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" mc:Ignorable="w14 wp14">
  <w:body>
    <w:tbl>
      <w:tblPr>
        <w:tblW w:w="0" w:type="auto" />
        <w:tblBorders>
          <w:top w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
          <w:left w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
          <w:bottom w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
          <w:right w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
          <w:insideH w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
          <w:insideV w:val="single" w:sz="4" w:space="0" w:color="FFCC00" />
        </w:tblBorders>
        <w:tblLayout w:type="fixed" />
        <w:tblCellMar>
          <w:left w:w="70" w:type="dxa" />
          <w:right w:w="70" w:type="dxa" />
        </w:tblCellMar>
        <w:tblLook w:val="0000" w:firstRow="0" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="0" />
      </w:tblPr>
      <w:tblGrid>
        <w:gridCol w:w="1240" />
        <w:gridCol w:w="5560" />
      </w:tblGrid>
"#;

/// The rest of the C# `Layout` after the table rows.
const ORESME_DOCX_FOOTER: &str = r#"    </w:tbl>
    <w:p w:rsidR="00D56C9E" w:rsidRDefault="00D56C9E" />
    <w:sectPr w:rsidR="00D56C9E">
      <w:pgSz w:w="12240" w:h="15840" />
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0" />
      <w:cols w:space="720" />
    </w:sectPr>
  </w:body>
</w:document>"#;

/// The result of reading a WordprocessingML document part.
struct OresmeDocxParse {
    paragraphs: Vec<Paragraph>,
    errors: usize,
}

impl OresmeDocXDocument {
    /// C# `DecodeTimeCodeFrames(text, SplitCharColon)`: `h:mm:ss:ff` with
    /// empty entries removed, frames at the default 23.976 rate capped at 999.
    fn decode_time_code(text: &str) -> Option<TimeCode> {
        let parts: Vec<&str> = text.split(':').filter(|part| !part.is_empty()).collect();
        if parts.len() != 4 {
            return None;
        }
        let hours: i64 = parts[0].trim().parse().ok()?;
        let minutes: i64 = parts[1].trim().parse().ok()?;
        let seconds: i64 = parts[2].trim().parse().ok()?;
        let frames: i64 = parts[3].trim().parse().ok()?;
        if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
            return None;
        }
        let total = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)? as f64
            + frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
        if !total.is_finite() || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return None;
        }
        Some(TimeCode::new(total))
    }

    /// True when a run's text is a `HH:MM:SS:FF` time code (C#
    /// `length == 11 && RemoveChar(':').Length == 8`, in UTF-16 units).
    fn is_time_code_text(text: &str) -> bool {
        let length: usize = text.encode_utf16().count();
        let without_colons: usize = text
            .chars()
            .filter(|ch| *ch != ':')
            .map(char::len_utf16)
            .sum();
        length == 11 && without_colons == 8
    }

    /// Parse rows; `None` when the document is not well-formed XML.
    fn parse(xml_text: &str) -> Option<OresmeDocxParse> {
        let root = parse_xml_document(xml_text)?;
        let mut rows = Vec::new();
        root.collect_descendants("w:tr", &mut rows);

        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        for row in rows {
            let time_elements = descendants_along_path(row, &["w:tc", "w:p", "w:r", "w:t"]);
            let Some(time_element) = time_elements.first().copied() else {
                continue;
            };
            let Some(start) = Self::decode_time_code(time_element.inner_text().trim()) else {
                errors += 1;
                continue;
            };

            let mut text = String::new();
            for run in descendants_along_path(row, &["w:tc", "w:p", "w:r"]) {
                for part in &run.children {
                    let XmlPart::Element(child) = part else {
                        continue;
                    };
                    if child.name == "w:t" {
                        let inner = child.inner_text();
                        if !Self::is_time_code_text(&inner) {
                            text.push_str(&inner);
                        }
                    } else if child.name == "w:br" {
                        text.push_str(NEWLINE);
                    }
                }
            }
            paragraphs.push(Paragraph::new(0, text, start, TimeCode::new(0.0)));
        }
        Some(OresmeDocxParse { paragraphs, errors })
    }

    /// One `w:tr` row for a paragraph, with the time code cell and the text
    /// cell (the C# `CreateXmlParagraph`).
    fn create_row(paragraph: &Paragraph) -> String {
        let mut output = String::new();
        output.push_str("      <w:tr>\n");

        output.push_str("        <w:tc>\n");
        output.push_str("          <w:tcPr>\n");
        output.push_str("            <w:tcW w:w=\"1240\" w:type=\"dxa\" />\n");
        output.push_str("          </w:tcPr>\n");
        output.push_str("          <w:p w:rsidR=\"00D56C9E\" w:rsidRDefault=\"00D56C9E\">\n");
        output.push_str("            <w:pPr>\n");
        output.push_str("              <w:pStyle w:val=\"TimeCode\" />\n");
        output.push_str("            </w:pPr>\n");
        output.push_str("            <w:r>\n");
        let _ = writeln!(
            output,
            "              <w:t>{}</w:t>",
            encode_clock_carried(paragraph.start_time)
        );
        output.push_str("            </w:r>\n");
        output.push_str("          </w:p>\n");
        output.push_str("        </w:tc>\n");

        output.push_str("        <w:tc>\n");
        output.push_str("          <w:tcPr>\n");
        output.push_str("            <w:tcW w:w=\"5560\" w:type=\"dxa\" />\n");
        output.push_str("            <w:vAlign w:val=\"bottom\" />\n");
        output.push_str("          </w:tcPr>\n");
        output.push_str("          <w:p w:rsidR=\"00D56C9E\" w:rsidRDefault=\"00D56C9E\">\n");
        output.push_str("            <w:pPr>\n");
        output.push_str("              <w:pStyle w:val=\"PopOn\" />\n");
        output.push_str("            </w:pPr>\n");

        let text = remove_html_tags(&paragraph.text)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        for (index, line) in text.split('\n').enumerate() {
            output.push_str("            <w:r>\n");
            if index > 0 {
                output.push_str("              <w:br />\n");
            }
            if line.is_empty() {
                output.push_str("              <w:t />\n");
            } else {
                let _ = writeln!(output, "              <w:t>{}</w:t>", escape_xml_text(line));
            }
            output.push_str("            </w:r>\n");
        }

        output.push_str("          </w:p>\n");
        output.push_str("        </w:tc>\n");
        output.push_str("      </w:tr>\n");
        output
    }

    /// The end-time pass of the C# loader: chain each cue to the next start,
    /// give the last cue 2500 ms, drop empty cues, then undo exact touching
    /// boundaries by one millisecond.
    fn finish(subtitle: &mut Subtitle) {
        let count = subtitle.paragraphs.len();
        for index in 0..count.saturating_sub(1) {
            let next_start = subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds();
            subtitle.paragraphs[index].end_time = TimeCode::new(next_start);
        }
        if let Some(last) = subtitle.paragraphs.last_mut() {
            last.end_time = TimeCode::new(last.start_time.total_milliseconds() + 2500.0);
        }

        subtitle
            .paragraphs
            .retain(|paragraph| !is_only_whitespace_or_control(&paragraph.text));

        for index in 0..subtitle.paragraphs.len().saturating_sub(1) {
            let end = subtitle.paragraphs[index].end_time.total_milliseconds();
            let next_start = subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds();
            if (end - next_start).abs() < 0.01 {
                subtitle.paragraphs[index].end_time = TimeCode::new(next_start - 1.0);
            }
        }
        renumber(subtitle);
    }
}

/// The C# `IsOnlyControlCharactersOrWhiteSpace` predicate.
fn is_only_whitespace_or_control(text: &str) -> bool {
    text.chars().all(|ch| ch.is_whitespace() || ch.is_control())
}

impl SubtitleFormat for OresmeDocXDocument {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Oresme Docx document"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = join_lines_trimmed(lines);
        if !joined.contains("<w:tc>") {
            return false;
        }
        match Self::parse(&joined) {
            Some(parsed) => parsed.paragraphs.len() > parsed.errors,
            None => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let joined = join_lines_trimmed(lines);
        let Some(parsed) = Self::parse(&joined) else {
            // The C# loader treats damaged XML as "not mine": _errorCount = 1
            // and return. Keep that: no cues, no error out of the reader.
            return Ok(());
        };
        subtitle.paragraphs = parsed.paragraphs;
        Self::finish(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(ORESME_DOCX_HEADER);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&Self::create_row(paragraph));
            if index + 1 < subtitle.paragraphs.len() {
                let next_start = subtitle.paragraphs[index + 1]
                    .start_time
                    .total_milliseconds();
                if (paragraph.end_time.total_milliseconds() - next_start).abs() > 100.0 {
                    let end_paragraph =
                        Paragraph::new(0, "", paragraph.end_time, TimeCode::new(0.0));
                    output.push_str(&Self::create_row(&end_paragraph));
                }
            }
        }
        output.push_str(ORESME_DOCX_FOOTER);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------
    // IaiSub
    // -----------------------------------------------------------------------

    /// A 200-byte IAI container with two paragraphs:
    /// "Hello\nWorld" at 25 frames and "Bye!!" at 50 frames.
    fn iai_fixture() -> Vec<u8> {
        let mut buffer = vec![0u8; 200];
        buffer[..8].copy_from_slice(IAI_SIGNATURE);
        buffer[32..40].fill(0xff);
        buffer[40] = 25; // start frames, little endian
        buffer[41] = 0;
        buffer[44] = 50; // end frames
        buffer[45] = 0;
        buffer[56..68].copy_from_slice(&[12, 0, 0, 0, 0, 0, 0, b'H', b'e', b'l', b'l', b'o']);
        buffer[68..80].copy_from_slice(&[12, 0, 0, 0, 0, 0, 0, b'W', b'o', b'r', b'l', b'd']);
        buffer[84..92].fill(0xff);
        buffer[92] = 50; // start frames of the second paragraph
        buffer[93] = 0;
        buffer[96] = 75; // end frames
        buffer[97] = 0;
        buffer[108..120].copy_from_slice(&[12, 0, 0, 0, 0, 0, 0, b'B', b'y', b'e', b'!', b'!']);
        buffer
    }

    #[test]
    fn iai_claims_only_its_magic_extension_and_size_window() {
        let bytes = iai_fixture();
        assert!(IaiSub::claims(&bytes, "a.sub"));
        assert!(
            IaiSub::claims(&bytes, "A.SUB"),
            "extension match is case-insensitive"
        );
        assert!(!IaiSub::claims(&bytes, "a.srt"), "wrong extension");
        assert!(!IaiSub::claims(&bytes, ""), "no file name");
        assert!(
            !IaiSub::claims(&bytes[..100], "a.sub"),
            "the C# size window is exclusive at both ends"
        );
        let mut wrong_magic = bytes.clone();
        wrong_magic[0] = b'X';
        assert!(!IaiSub::claims(&wrong_magic, "a.sub"));
    }

    #[test]
    fn iai_loads_paragraphs_and_recalculates_end_times() {
        let mut subtitle = Subtitle::empty();
        IaiSub
            .load_subtitle_bytes(&mut subtitle, &iai_fixture(), "a.sub")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(subtitle.paragraphs[1].text, "Bye!!");
        // 25 and 50 frames at 23.976 fps.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1043.0
        );
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            2085.0
        );
        // End times come from the reading speed, capped by the next start.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2043.0);
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 3085.0);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn iai_hostile_buffers_never_panic() {
        let hostile: [&[u8]; 7] = [
            b"",
            b"\0",
            &[0u8; 200],
            &[0xffu8; 200],
            b"IAI_SUBT\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x1a\x00\x00\x00\x00\x00",
            b"IAI_SUBT\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x1a\x00\x00\x00\x00\x00",
            b"IAI_SUBT\xff\xff\xff\xff\xff\xff\xff\xff\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\x00\x00\x00\x00\x00\xff\x00\x00\x00\x00",
        ];
        for bytes in hostile {
            let _ = IaiSub.is_mine_bytes(bytes, "hostile.sub");
            let mut subtitle = Subtitle::empty();
            if IaiSub
                .load_subtitle_bytes(&mut subtitle, bytes, "hostile.sub")
                .is_ok()
            {
                let _ = IaiSub.to_bytes(&subtitle);
            }
        }
    }

    #[test]
    fn iai_writing_is_refused() {
        let result = IaiSub.to_bytes(&Subtitle::empty());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    // -----------------------------------------------------------------------
    // OpenDvt
    // -----------------------------------------------------------------------

    const OPENDVT_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<OpenDVT UUID="{00000000-0000-0000-0000-000000000000}" ShortID="Test" Type="Deposition" Version="1.3">
  <Lines Count="2">
    <Line ID="0">
      <Stream>0</Stream>
      <TimeMs>1000</TimeMs>
      <PageNo>1</PageNo>
      <LineNo>1</LineNo>
      <QA>-</QA>
      <Text>Hello world</Text>
    </Line>
    <Line ID="1">
      <TimeMs>5000</TimeMs>
      <Text>Second<br />line</Text>
    </Line>
  </Lines>
  <Streams Count="0">
    <Stream ID="0" />
  </Streams>
</OpenDVT>"#;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn opendvt_detects_its_marker_and_line_list_only() {
        assert!(OpenDvt.is_mine(&lines(OPENDVT_FIXTURE), "a.xml"));
        assert!(
            !OpenDvt.is_mine(&lines("<Other><Lines><Line /></Lines></Other>"), "a.xml"),
            "the OpenDVT marker is required"
        );
        assert!(
            !OpenDvt.is_mine(&lines("<OpenDVT><Lines></Lines></OpenDVT>"), "a.xml"),
            "Lines needs at least one child"
        );
        assert!(
            !OpenDvt.is_mine(&lines("<OpenDVT><Lines>"), "a.xml"),
            "malformed xml is not claimed"
        );
    }

    #[test]
    fn opendvt_loads_text_breaks_and_start_times() {
        let mut subtitle = Subtitle::empty();
        OpenDvt
            .load_subtitle(&mut subtitle, &lines(OPENDVT_FIXTURE), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        // 11 visible characters at 15 cps stay at the 1000 ms minimum.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn opendvt_writes_and_reloads_its_own_document() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello <i>world</i>",
            TimeCode::new(1234.0),
            TimeCode::new(3000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Bye & <thanks>",
            TimeCode::new(4000.0),
            TimeCode::new(5000.0),
        ));
        let written = OpenDvt.to_text(&subtitle, "My title".to_string()).unwrap();
        assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        assert!(written.contains("ShortID=\"My title\""));
        assert!(written.contains("<Lines Count=\"2\">"));
        assert!(written.contains("<TimeMs>1234</TimeMs>"));
        assert!(written.contains("<Text>Hello world</Text>"));
        assert!(
            written.contains("<Text>Bye &amp; </Text>"),
            "tags are stripped and text escaped"
        );

        assert!(OpenDvt.is_mine(&lines(&written), "a.xml"));
        let mut reloaded = Subtitle::empty();
        OpenDvt
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1234.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "Bye & ");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            4000.0
        );
    }

    #[test]
    fn opendvt_rounds_half_to_even_like_math_round() {
        assert_eq!(round_to_long(1500.5), 1500);
        assert_eq!(round_to_long(1501.5), 1502);
        assert_eq!(round_to_long(-0.5), 0);
        assert_eq!(round_to_long(f64::NAN), 0);
    }

    #[test]
    fn opendvt_reads_nested_text_and_refuses_malformed_input() {
        let document = "<OpenDVT><Lines><Line><TimeMs>10</TimeMs><Text>a<b>bold</b>c</Text></Line></Lines></OpenDVT>";
        let mut subtitle = Subtitle::empty();
        OpenDvt
            .load_subtitle(&mut subtitle, &lines(document), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "aboldc");

        let mut broken = Subtitle::empty();
        let result = OpenDvt.load_subtitle(&mut broken, &lines("<OpenDVT><Lines>"), "a.xml");
        assert!(matches!(result, Err(FormatError::LoadFailed(_))));
        assert!(broken.paragraphs.is_empty());
    }

    // -----------------------------------------------------------------------
    // OresmeDocXDocument
    // -----------------------------------------------------------------------

    fn oresme_row(time_code: &str, text_runs: &str) -> String {
        format!(
            r#"      <w:tr>
        <w:tc>
          <w:tcPr>
            <w:tcW w:w="1240" w:type="dxa" />
          </w:tcPr>
          <w:p w:rsidR="00D56C9E" w:rsidRDefault="00D56C9E">
            <w:pPr>
              <w:pStyle w:val="TimeCode" />
            </w:pPr>
            <w:r>
              <w:t>{time_code}</w:t>
            </w:r>
          </w:p>
        </w:tc>
        <w:tc>
          <w:tcPr>
            <w:tcW w:w="5560" w:type="dxa" />
            <w:vAlign w:val="bottom" />
          </w:tcPr>
          <w:p w:rsidR="00D56C9E" w:rsidRDefault="00D56C9E">
            <w:pPr>
              <w:pStyle w:val="PopOn" />
            </w:pPr>
{text_runs}
          </w:p>
        </w:tc>
      </w:tr>
"#
        )
    }

    fn oresme_document(rows: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:tbl>
{rows}    </w:tbl>
  </w:body>
</w:document>"#
        )
    }

    const TWO_ROWS: &str = r#"            <w:r>
              <w:t>Hello</w:t>
            </w:r>"#;

    #[test]
    fn oresme_docx_detects_its_marker_and_rows() {
        let document = oresme_document(&oresme_row("00:00:01:00", TWO_ROWS));
        assert!(OresmeDocXDocument.is_mine(&lines(&document), "a.xml"));
        assert!(
            !OresmeDocXDocument.is_mine(&lines("<w:p><w:tc>no rows</w:tc></w:p>"), "a.xml"),
            "the w:tc marker alone is not enough"
        );
        assert!(
            !OresmeDocXDocument.is_mine(&lines(&oresme_document("")), "a.xml"),
            "no rows means nothing was loaded"
        );
        assert!(
            !OresmeDocXDocument.is_mine(&lines("<w:tc><broken>"), "a.xml"),
            "malformed xml is not claimed"
        );
    }

    #[test]
    fn oresme_docx_loads_rows_and_chains_end_times() {
        let rows = oresme_row("00:00:01:00", TWO_ROWS)
            + &oresme_row(
                "00:00:05:00",
                r#"            <w:r>
              <w:t>Second</w:t>
            </w:r>
            <w:r>
              <w:br />
              <w:t>line</w:t>
            </w:r>"#,
            );
        let document = oresme_document(&rows);
        let mut subtitle = Subtitle::empty();
        OresmeDocXDocument
            .load_subtitle(&mut subtitle, &lines(&document), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        // Touching boundary: end is pulled back one millisecond.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4999.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 7500.0);
    }

    #[test]
    fn oresme_docx_skips_time_code_runs_in_the_text_cell() {
        let text_runs = r#"            <w:r>
              <w:t>00:00:09:12</w:t>
            </w:r>
            <w:r>
              <w:t>kept</w:t>
            </w:r>"#;
        let document = oresme_document(&oresme_row("00:00:01:00", text_runs));
        let mut subtitle = Subtitle::empty();
        OresmeDocXDocument
            .load_subtitle(&mut subtitle, &lines(&document), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "kept");
    }

    #[test]
    fn oresme_docx_writes_and_reloads_its_own_document() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "First line\nsecond line",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Next",
            TimeCode::new(5000.0),
            TimeCode::new(6000.0),
        ));
        let written = OresmeDocXDocument
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        assert!(written.contains("<w:t>00:00:01:00</w:t>"));
        // The 3000 ms gap inserts an empty paragraph row at the first end time.
        assert!(written.contains("<w:t>00:00:02:00</w:t>"));
        assert!(written.contains("<w:br />"));

        assert!(OresmeDocXDocument.is_mine(&lines(&written), "a.xml"));
        let mut reloaded = Subtitle::empty();
        OresmeDocXDocument
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(reloaded.paragraphs[1].text, "Next");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
    }

    #[test]
    fn oresme_docx_damaged_xml_loads_empty_and_counts_bad_rows() {
        let mut subtitle = Subtitle::empty();
        OresmeDocXDocument
            .load_subtitle(&mut subtitle, &lines("<w:tc><broken>"), "a.xml")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty(), "damaged xml loads nothing");

        // One good row and one row whose time code cannot be decoded.
        let rows = oresme_row("00:00:01:00", TWO_ROWS) + &oresme_row("nonsense", TWO_ROWS);
        let document = oresme_document(&rows);
        let mut subtitle = Subtitle::empty();
        OresmeDocXDocument
            .load_subtitle(&mut subtitle, &lines(&document), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
    }

    #[test]
    fn oresme_docx_hostile_xml_never_panics() {
        let hostile = [
            "",
            "<w:tc>",
            "<w:tc><w:tr><w:tc><w:p><w:r><w:t>::::</w:t></w:r></w:p></w:tc></w:tr></w:tc>",
            "<w:tc><w:tr><w:tc><w:p><w:r><w:t>99:99:99:99</w:t></w:r></w:p></w:tc></w:tr></w:tc>",
            "<w:tc><w:tr><w:tc><w:p><w:r><w:t>00:00:01:00</w:t></w:r><w:r><w:br/><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tc>",
            "<w:tc><w:tr>&amp;&#x110000;<w:tc></w:tr></w:tc>",
        ];
        for document in hostile {
            let source = lines(document);
            let _ = OresmeDocXDocument.is_mine(&source, "a.xml");
            let mut subtitle = Subtitle::empty();
            if OresmeDocXDocument
                .load_subtitle(&mut subtitle, &source, "a.xml")
                .is_ok()
            {
                let _ = OresmeDocXDocument.to_text(&subtitle, String::new());
            }
        }
    }

    #[test]
    fn the_xml_scanner_rejects_ill_formed_documents() {
        assert!(parse_xml_document("<a><b /></a>").is_some());
        assert!(
            parse_xml_document("<?xml version=\"1.0\"?><a x=\"&amp;\"><![CDATA[raw]]></a>")
                .is_some()
        );
        assert!(
            parse_xml_document("<a><b></a>").is_none(),
            "mismatched close"
        );
        assert!(parse_xml_document("<a>").is_none(), "unclosed");
        assert!(
            parse_xml_document("<a>&unknown;</a>").is_none(),
            "unknown entity"
        );
        assert!(parse_xml_document("<a></a><b></b>").is_none(), "two roots");
        assert!(parse_xml_document("").is_none());
        let deep = format!(
            "{}{}",
            "<a>".repeat(MAX_XML_DEPTH + 2),
            "</a>".repeat(MAX_XML_DEPTH + 2)
        );
        assert!(parse_xml_document(&deep).is_none(), "depth is bounded");
    }
}
