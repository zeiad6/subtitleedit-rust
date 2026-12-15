//! Matroska chapter XML (`.xml`) reader and writer.
//!
//! This is the chapter interchange document that `mkvmerge --chapters` reads
//! and `mkvextract` writes. The C# reference is
//! `SubtitleFormats/MatroskaChaptersXml.cs`; its chapter model and conversion
//! helpers are `ContainerFormats/Chapters/Chapter.cs` and
//! `ContainerFormats/Chapters/ChapterHelper.cs`.
//!
//! A chapter is a point in time, not a cue with an independent duration. The
//! reader therefore gives every chapter the next chapter's start as its end
//! and gives the last chapter four seconds, exactly as the C# helper does.
//! The writer emits chapter start times in the nine-decimal nanosecond form
//! used by Matroska.
//!
//! # Compatibility notes
//!
//! - The C# `ParseChapters` helper reports whether an atom was nested and
//!   selects the title from the first `ChapterDisplay`. This port keeps both
//!   in [`Chapter`]. The C# `LoadSubtitle` path then loses the nested flag
//!   when it converts chapters to subtitle paragraphs, and this port does the
//!   same.
//! - The C# reader ignores `ChapterTimeEnd`, `ChapterUID`, `EditionUID`,
//!   `ChapterLanguage` and other display metadata. This port does too.
//!   `ChapterTimeEnd` is therefore not an authoritative end: the end is
//!   derived from the next chapter, or is four seconds after the last one.
//! - The C# `ToText` writer always writes `und` as the display language and
//!   regenerates sequential atom UIDs. [`MatroskaChaptersXml::to_xml`] keeps
//!   the C# helper's explicit language argument, while the `SubtitleFormat`
//!   writer uses `und` just like `ToText`.
//! - The C# writer emits every atom as a flat child of `EditionEntry`, even
//!   when a parsed chapter was nested. This port has the same behaviour.
//! - The C# uses `System.Xml.XmlDocument`. This port uses a bounded XML
//!   subset that validates matching tags and XML entities, rejects DTDs and
//!   external entities, and requires the real `Chapters` root element. The
//!   stricter root and DTD handling are deliberate compatibility hardening,
//!   not support for another XML dialect.
//! - Parsing is bounded to 16 MiB, 256 nested elements, 200,000 XML elements
//!   and 100,000 chapter atoms so hostile input cannot exhaust the process.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// How long the final chapter is made to look, the C# `ChapterHelper` value.
const LAST_CHAPTER_DURATION_MILLISECONDS: f64 = 4000.0;
/// The largest chapter document this parser accepts.
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// The deepest XML element nesting this parser accepts.
const MAX_XML_DEPTH: usize = 256;
/// The largest number of XML elements this parser accepts.
const MAX_XML_ELEMENTS: usize = 200_000;
/// The largest number of chapter atoms this parser accepts.
const MAX_CHAPTER_ATOMS: usize = 100_000;
/// The largest millisecond value a .NET `TimeSpan` can hold.
const MAX_TIME_SPAN_MILLISECONDS: f64 = 922_337_203_685_477.0;

/// One Matroska chapter mark.
///
/// The fields mirror the C# `Chapter` model. `nested` is true when the atom
/// was a direct child of another `ChapterAtom`.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// Where the chapter starts, in milliseconds.
    pub start_milliseconds: f64,
    /// The chapter title.
    pub title: String,
    /// Whether this atom was nested inside another chapter atom.
    pub nested: bool,
}

impl Chapter {
    /// Create a top-level chapter at `start_milliseconds` with `title`.
    pub fn new(start_milliseconds: f64, title: impl Into<String>) -> Self {
        Self {
            start_milliseconds,
            title: title.into(),
            nested: false,
        }
    }
}

/// Matroska chapter XML.
#[derive(Debug)]
pub struct MatroskaChaptersXml;

impl MatroskaChaptersXml {
    /// Parse the chapter atoms in a Matroska chapter document.
    ///
    /// The returned order is document order, as in the C# `ParseChapters`
    /// helper. Invalid or missing start times skip their atom, while malformed
    /// XML is an error.
    pub fn parse_chapters(xml_as_text: &str) -> Result<Vec<Chapter>, FormatError> {
        let root = parse_xml_document(xml_as_text).map_err(|message| {
            FormatError::LoadFailed(format!("invalid Matroska chapters XML: {message}"))
        })?;
        if root.name != "Chapters" {
            return Err(FormatError::LoadFailed(format!(
                "the XML root is <{}>, not <Chapters>",
                root.name
            )));
        }
        chapters_from_root(&root).map_err(|message| {
            FormatError::LoadFailed(format!("invalid Matroska chapters XML: {message}"))
        })
    }

    /// Write chapters as a Matroska chapter document.
    ///
    /// `language` is written into every `ChapterDisplay`. A blank language
    /// becomes `und`, and chapter UIDs are regenerated from one, as in the C#
    /// helper.
    pub fn to_xml(chapters: &[Chapter], language: &str) -> Result<String, FormatError> {
        let language = if language.trim().is_empty() {
            "und"
        } else {
            language.trim()
        };
        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        output.push_str(NEWLINE);
        output.push_str("<Chapters>");
        output.push_str(NEWLINE);
        output.push_str("  <EditionEntry>");
        output.push_str(NEWLINE);
        output.push_str("    <EditionUID>1</EditionUID>");
        output.push_str(NEWLINE);

        for (index, chapter) in chapters.iter().enumerate() {
            let start = Self::encode_time_code(chapter.start_milliseconds).ok_or_else(|| {
                FormatError::SerializeFailed(
                    "a chapter start is outside the supported time range".to_string(),
                )
            })?;
            output.push_str("    <ChapterAtom>");
            output.push_str(NEWLINE);
            output.push_str(&format!("      <ChapterUID>{}</ChapterUID>", index + 1));
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "      <ChapterTimeStart>{start}</ChapterTimeStart>"
            ));
            output.push_str(NEWLINE);
            output.push_str("      <ChapterDisplay>");
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "        <ChapterString>{}</ChapterString>",
                escape_xml_text(&chapter.title)
            ));
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "        <ChapterLanguage>{}</ChapterLanguage>",
                escape_xml_text(language)
            ));
            output.push_str(NEWLINE);
            output.push_str("      </ChapterDisplay>");
            output.push_str(NEWLINE);
            output.push_str("    </ChapterAtom>");
            output.push_str(NEWLINE);
        }

        output.push_str("  </EditionEntry>");
        output.push_str(NEWLINE);
        output.push_str("</Chapters>");
        output.push_str(NEWLINE);
        Ok(output)
    }

    /// Decode a Matroska chapter time into milliseconds.
    ///
    /// The C# accepts `HH:MM:SS`, a millisecond fraction and the nine-decimal
    /// nanosecond form. Its fraction is truncated or right-padded to three
    /// digits, so `5`, `500` and `500000000` all mean half a second.
    pub fn decode_time_code(time: &str) -> Option<f64> {
        let parts: Vec<&str> = time
            .trim()
            .split([':', '.', ','])
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() < 3 {
            return None;
        }

        let hours = parts[0].trim().parse::<i32>().ok()?;
        let minutes = parts[1].trim().parse::<i32>().ok()?;
        let seconds = parts[2].trim().parse::<i32>().ok()?;
        let milliseconds = match parts.get(3) {
            Some(digits) => {
                let digits: String = digits.chars().take(3).collect();
                let padded = format!("{digits:0<3}");
                padded.parse::<i32>().ok()?
            }
            None => 0,
        };

        let total = (hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds as f64)
            * TimeCode::BASE_UNIT
            + milliseconds as f64;
        total.is_finite().then_some(total)
    }

    /// Encode milliseconds as a Matroska nanosecond chapter time.
    ///
    /// Negative values are clamped to zero, matching the C# writer. A
    /// non-finite or out-of-range value has no representation and returns
    /// `None`.
    pub fn encode_time_code(total_milliseconds: f64) -> Option<String> {
        if !total_milliseconds.is_finite() {
            return None;
        }
        let total = total_milliseconds.max(0.0).round();
        if total > MAX_TIME_SPAN_MILLISECONDS {
            return None;
        }
        let total = total as i64;
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        let milliseconds = total % 1000;
        Some(format!(
            "{hours:02}:{minutes:02}:{seconds:02}.{milliseconds:03}000000"
        ))
    }

    /// The chapter list a subtitle becomes, sorted by start time.
    pub fn chapters_from_subtitle(subtitle: &Subtitle) -> Vec<Chapter> {
        let mut chapters: Vec<Chapter> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| {
                Chapter::new(
                    paragraph.start_time.total_milliseconds(),
                    chapter_title(&paragraph.text),
                )
            })
            .collect();
        chapters.sort_by(|left, right| {
            left.start_milliseconds
                .partial_cmp(&right.start_milliseconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        chapters
    }

    /// The subtitle a chapter list becomes.
    ///
    /// Each chapter runs until the next one starts, and the final chapter gets
    /// four seconds. This is the C# `ChapterHelper.ToSubtitle` shape.
    pub fn subtitle_from_chapters(chapters: &[Chapter]) -> Subtitle {
        let mut chapters = chapters.to_vec();
        chapters.sort_by(|left, right| {
            left.start_milliseconds
                .partial_cmp(&right.start_milliseconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut subtitle = Subtitle::empty();
        for (index, chapter) in chapters.iter().enumerate() {
            let end = chapters.get(index + 1).map_or(
                chapter.start_milliseconds + LAST_CHAPTER_DURATION_MILLISECONDS,
                |next| next.start_milliseconds,
            );
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                chapter.title.clone(),
                TimeCode::new(chapter.start_milliseconds),
                TimeCode::new(end),
            ));
        }
        subtitle
    }
}

impl SubtitleFormat for MatroskaChaptersXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Matroska chapters"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let document = lines.join("\n").to_ascii_lowercase();
        if !document.contains("<chapters") || !document.contains("<chapteratom") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        self.load_subtitle(&mut subtitle, lines, _file_name).is_ok()
            && !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let chapters = Self::parse_chapters(&lines.join("\n"))?;
        if chapters.is_empty() {
            subtitle.paragraphs.clear();
            return Err(FormatError::LoadFailed(
                "the Matroska chapter document has no usable chapter atom".to_string(),
            ));
        }
        let parsed = Self::subtitle_from_chapters(&chapters);
        subtitle.paragraphs = parsed.paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let chapters = Self::chapters_from_subtitle(subtitle);
        Self::to_xml(&chapters, "und")
    }
}

/// The title form the C# `ChapterHelper.ToTitle` writes: one plain line.
fn chapter_title(text: &str) -> String {
    strip_html_tags(text)
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .trim()
        .to_string()
}

/// Escape XML element text the way the C# helper does.
fn escape_xml_text(text: &str) -> String {
    text.replace('&', concat!("&", "amp;"))
        .replace('<', concat!("&", "lt;"))
        .replace('>', concat!("&", "gt;"))
}

/// One parsed XML element.
#[derive(Debug)]
struct XmlElement {
    /// The element's case-sensitive name.
    name: String,
    /// The element's decoded text, including text held by child elements.
    content: String,
    /// The element's direct children in document order.
    children: Vec<XmlElement>,
}

/// An XML element whose closing tag has not been read yet.
#[derive(Debug)]
struct OpenXmlElement {
    /// The element's case-sensitive name.
    name: String,
    /// The element's decoded text so far.
    content: String,
    /// The element's direct children so far.
    children: Vec<XmlElement>,
}

/// Parse a bounded XML document and return its root element.
fn parse_xml_document(input: &str) -> Result<XmlElement, String> {
    if input.len() > MAX_DOCUMENT_BYTES {
        return Err("the document is too large".to_string());
    }
    XmlParser::new(input).parse()
}

/// A small, non-expanding XML parser for the chapter document.
struct XmlParser<'a> {
    input: &'a str,
    position: usize,
    element_count: usize,
    stack: Vec<OpenXmlElement>,
    root: Option<XmlElement>,
}

impl<'a> XmlParser<'a> {
    /// Create a parser over `input`.
    fn new(input: &'a str) -> Self {
        Self {
            input,
            position: 0,
            element_count: 0,
            stack: Vec::new(),
            root: None,
        }
    }

    /// Parse the whole document.
    fn parse(mut self) -> Result<XmlElement, String> {
        while self.position < self.input.len() {
            if self.input.as_bytes()[self.position] == b'<' {
                self.parse_markup()?;
            } else {
                self.parse_text()?;
            }
        }
        if !self.stack.is_empty() {
            return Err("an element is not closed".to_string());
        }
        self.root
            .ok_or_else(|| "the document has no root element".to_string())
    }

    /// Parse one markup item at the current position.
    fn parse_markup(&mut self) -> Result<(), String> {
        let rest = &self.input[self.position..];
        if rest.starts_with("<!--") {
            self.skip_comment()
        } else if rest.starts_with("<![CDATA[") {
            self.parse_cdata()
        } else if rest.starts_with("<?") {
            self.skip_processing_instruction()
        } else if rest.starts_with("<!") {
            Err("DTDs and other declarations are not supported".to_string())
        } else if rest.starts_with("</") {
            self.parse_end_tag()
        } else {
            self.parse_start_tag()
        }
    }

    /// Parse text before the next markup item.
    fn parse_text(&mut self) -> Result<(), String> {
        let end = self.input[self.position..]
            .find('<')
            .map_or(self.input.len(), |offset| self.position + offset);
        let raw = &self.input[self.position..end];
        self.position = end;
        let text = decode_xml_text(raw)?;
        if self.stack.is_empty() {
            if !text.trim().is_empty() {
                return Err("text appears outside the root element".to_string());
            }
        } else if let Some(parent) = self.stack.last_mut() {
            parent.content.push_str(&text);
        }
        Ok(())
    }

    /// Skip a comment.
    fn skip_comment(&mut self) -> Result<(), String> {
        let rest = &self.input[self.position + 4..];
        let end = rest
            .find("-->")
            .ok_or_else(|| "a comment is not closed".to_string())?;
        self.position += 4 + end + 3;
        Ok(())
    }

    /// Skip a processing instruction.
    fn skip_processing_instruction(&mut self) -> Result<(), String> {
        let rest = &self.input[self.position + 2..];
        let end = rest
            .find("?>")
            .ok_or_else(|| "a processing instruction is not closed".to_string())?;
        self.position += 2 + end + 2;
        Ok(())
    }

    /// Parse a CDATA text section.
    fn parse_cdata(&mut self) -> Result<(), String> {
        let rest = &self.input[self.position + 9..];
        let end = rest
            .find("]]>")
            .ok_or_else(|| "a CDATA section is not closed".to_string())?;
        if self.stack.is_empty() {
            return Err("CDATA appears outside the root element".to_string());
        }
        if rest[..end]
            .chars()
            .any(|character| !is_xml_character(character))
        {
            return Err("CDATA contains a character XML does not allow".to_string());
        }
        if let Some(parent) = self.stack.last_mut() {
            parent.content.push_str(&rest[..end]);
        }
        self.position += 9 + end + 3;
        Ok(())
    }

    /// Parse an opening or self-closing element tag.
    fn parse_start_tag(&mut self) -> Result<(), String> {
        self.position += 1;
        let name = self.parse_name()?;
        let mut attributes = Vec::new();
        let self_closing = self.parse_attributes(&mut attributes)?;
        self.element_count += 1;
        if self.element_count > MAX_XML_ELEMENTS {
            return Err("the document has too many XML elements".to_string());
        }
        let element = XmlElement {
            name,
            content: String::new(),
            children: Vec::new(),
        };
        if self_closing {
            self.append_element(element)
        } else {
            if self.stack.len() >= MAX_XML_DEPTH {
                return Err("the document is nested too deeply".to_string());
            }
            self.stack.push(OpenXmlElement {
                name: element.name,
                content: element.content,
                children: element.children,
            });
            Ok(())
        }
    }

    /// Parse the attributes and the end of an opening tag.
    fn parse_attributes(&mut self, attributes: &mut Vec<String>) -> Result<bool, String> {
        loop {
            self.skip_whitespace();
            match self.input.as_bytes().get(self.position) {
                Some(b'>') => {
                    self.position += 1;
                    return Ok(false);
                }
                Some(b'/') => {
                    self.position += 1;
                    if self.input.as_bytes().get(self.position) != Some(&b'>') {
                        return Err("a self-closing tag has no '>'".to_string());
                    }
                    self.position += 1;
                    return Ok(true);
                }
                Some(_) => {
                    let name = self.parse_name()?;
                    if attributes.iter().any(|existing| existing == &name) {
                        return Err(format!("the attribute {name:?} appears twice"));
                    }
                    attributes.push(name);
                    self.parse_attribute_value()?;
                }
                None => return Err("an opening tag is not closed".to_string()),
            }
        }
    }

    /// Parse one attribute value.
    fn parse_attribute_value(&mut self) -> Result<(), String> {
        self.skip_whitespace();
        if self.input.as_bytes().get(self.position) != Some(&b'=') {
            return Err("an attribute has no value".to_string());
        }
        self.position += 1;
        self.skip_whitespace();
        let quote = match self.input.as_bytes().get(self.position) {
            Some(&quote @ (b'"' | b'\'')) => quote,
            _ => return Err("an attribute value is not quoted".to_string()),
        };
        self.position += 1;
        let start = self.position;
        while self.position < self.input.len() {
            let byte = self.input.as_bytes()[self.position];
            if byte == quote {
                let value = &self.input[start..self.position];
                self.position += 1;
                decode_xml_text(value)?;
                return Ok(());
            }
            if byte == b'<' {
                return Err("an attribute value contains '<'".to_string());
            }
            self.position += 1;
        }
        Err("an attribute value is not closed".to_string())
    }

    /// Parse an element or attribute name.
    fn parse_name(&mut self) -> Result<String, String> {
        let start = self.position;
        while let Some(character) = self.next_character() {
            if character.is_whitespace() || matches!(character, '/' | '>' | '=') {
                self.position -= character.len_utf8();
                break;
            }
        }
        let name = &self.input[start..self.position];
        if name.is_empty() || !is_xml_name(name) {
            return Err("an XML name is invalid".to_string());
        }
        Ok(name.to_string())
    }

    /// Parse a closing element tag.
    fn parse_end_tag(&mut self) -> Result<(), String> {
        self.position += 2;
        let name = self.parse_name()?;
        self.skip_whitespace();
        if self.input.as_bytes().get(self.position) != Some(&b'>') {
            return Err("a closing tag is malformed".to_string());
        }
        self.position += 1;
        let open = self
            .stack
            .pop()
            .ok_or_else(|| format!("the closing tag </{name}> has no opening tag"))?;
        if open.name != name {
            return Err(format!(
                "the closing tag </{name}> does not match <{}>",
                open.name
            ));
        }
        self.append_element(XmlElement {
            name: open.name,
            content: open.content,
            children: open.children,
        })
    }

    /// Attach a completed element to its parent or make it the root.
    fn append_element(&mut self, element: XmlElement) -> Result<(), String> {
        if let Some(parent) = self.stack.last_mut() {
            parent.content.push_str(&element.content);
            parent.children.push(element);
            Ok(())
        } else if self.root.is_none() {
            self.root = Some(element);
            Ok(())
        } else {
            Err("the document has more than one root element".to_string())
        }
    }

    /// Skip XML whitespace.
    fn skip_whitespace(&mut self) {
        while matches!(
            self.input.as_bytes().get(self.position),
            Some(b' ' | b'\t' | b'\r' | b'\n')
        ) {
            self.position += 1;
        }
    }

    /// Return the next character and advance over it.
    fn next_character(&mut self) -> Option<char> {
        let character = self.input[self.position..].chars().next()?;
        self.position += character.len_utf8();
        Some(character)
    }
}

/// Read the chapter atoms below a `Chapters` root.
fn chapters_from_root(root: &XmlElement) -> Result<Vec<Chapter>, String> {
    let mut chapters = Vec::new();
    let mut atoms = 0usize;
    let mut pending: Vec<(&XmlElement, bool)> = root
        .children
        .iter()
        .rev()
        .map(|child| (child, false))
        .collect();

    while let Some((element, parent_is_atom)) = pending.pop() {
        if element.name == "ChapterAtom" {
            atoms += 1;
            if atoms > MAX_CHAPTER_ATOMS {
                return Err("the document has too many chapter atoms".to_string());
            }
            if let Some(chapter) = chapter_from_atom(element, parent_is_atom) {
                chapters.push(chapter);
            }
            pending.extend(element.children.iter().rev().map(|child| (child, true)));
        } else {
            pending.extend(element.children.iter().rev().map(|child| (child, false)));
        }
    }
    Ok(chapters)
}

/// Read one chapter atom.
fn chapter_from_atom(atom: &XmlElement, nested: bool) -> Option<Chapter> {
    let start = direct_child(atom, "ChapterTimeStart")?;
    if start.content.trim().is_empty() {
        return None;
    }
    let start_milliseconds = MatroskaChaptersXml::decode_time_code(&start.content)?;
    let title = direct_child(atom, "ChapterDisplay")
        .and_then(|display| direct_child(display, "ChapterString"))
        .map_or_else(String::new, |title| title.content.trim().to_string());
    Some(Chapter {
        start_milliseconds,
        title,
        nested,
    })
}

/// The first direct child with this exact name.
fn direct_child<'a>(element: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    element.children.iter().find(|child| child.name == name)
}

/// Decode XML text and reject references XML does not define.
fn decode_xml_text(input: &str) -> Result<String, String> {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(ampersand) = rest.find('&') {
        output.push_str(&rest[..ampersand]);
        let after = &rest[ampersand + 1..];
        let semicolon = after
            .char_indices()
            .take(16)
            .find(|(_, character)| *character == ';')
            .map(|(index, _)| index)
            .ok_or_else(|| "an XML entity is not closed".to_string())?;
        output.push_str(&decode_xml_reference(&after[..semicolon])?);
        rest = &after[semicolon + 1..];
    }
    output.push_str(rest);
    if output.contains("]]>") {
        return Err("text contains the reserved ']]>' sequence".to_string());
    }
    if output.chars().any(|character| !is_xml_character(character)) {
        return Err("text contains a character XML does not allow".to_string());
    }
    Ok(output)
}

/// Decode one XML character or predefined entity reference.
fn decode_xml_reference(reference: &str) -> Result<String, String> {
    match reference {
        "amp" => Ok("&".to_string()),
        "lt" => Ok("<".to_string()),
        "gt" => Ok(">".to_string()),
        "quot" => Ok("\"".to_string()),
        "apos" => Ok("'".to_string()),
        _ => decode_numeric_reference(reference),
    }
}

/// Decode one numeric XML character reference.
fn decode_numeric_reference(reference: &str) -> Result<String, String> {
    let digits = reference
        .strip_prefix('#')
        .ok_or_else(|| format!("the XML entity &{reference}; is not defined"))?;
    let (radix, digits) = match digits.strip_prefix(['x', 'X']) {
        Some(digits) => (16, digits),
        None => (10, digits),
    };
    if digits.is_empty() {
        return Err("a numeric XML entity has no value".to_string());
    }
    let value = u32::from_str_radix(digits, radix)
        .map_err(|_| "a numeric XML entity is invalid".to_string())?;
    let character = char::from_u32(value)
        .filter(|character| is_xml_character(*character))
        .ok_or_else(|| "a numeric XML entity is invalid".to_string())?;
    Ok(character.to_string())
}

/// Whether a character may occur in an XML document.
fn is_xml_character(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r')
        || ('\u{20}'..='\u{D7FF}').contains(&character)
        || ('\u{E000}'..='\u{FFFD}').contains(&character)
        || ('\u{10000}'..='\u{10FFFF}').contains(&character)
}

/// Whether a string is a usable XML name.
fn is_xml_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    is_xml_name_start(first)
        && characters.all(|character| {
            is_xml_name_start(character)
                || character.is_ascii_digit()
                || matches!(character, '-' | '.')
        })
}

/// Whether a character may start an XML name.
fn is_xml_name_start(character: char) -> bool {
    character == '_' || character == ':' || character.is_alphabetic()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatRegistry;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const ONE_CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Chapters>
  <EditionEntry>
    <EditionUID>1</EditionUID>
    <ChapterAtom>
      <ChapterUID>1</ChapterUID>
      <ChapterTimeStart>00:00:05.500000000</ChapterTimeStart>
      <ChapterDisplay>
        <ChapterString>Opening</ChapterString>
        <ChapterLanguage>eng</ChapterLanguage>
      </ChapterDisplay>
    </ChapterAtom>
  </EditionEntry>
</Chapters>"#;

    #[test]
    fn a_csharp_shaped_document_is_detected_and_read() {
        let format = MatroskaChaptersXml;
        let source = lines(ONE_CHAPTER);
        assert!(format.is_mine(&source, "chapters.xml"));

        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &source, "chapters.xml")
            .expect("the document loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Opening");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            5500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 9500.0);
    }

    #[test]
    fn detection_does_not_steal_ttml_fcp_or_generic_xml() {
        let format = MatroskaChaptersXml;
        let ttml = lines(
            r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="1s" end="2s">Hello</p></div></body></tt>"#,
        );
        let fcp = lines(
            r#"<xmeml version="5"><sequence><media><video><track>
<generatoritem><rate><ntsc>FALSE</ntsc><timebase>24</timebase></rate><start>0</start><end>24</end><effect><parameter><parameterid>str</parameterid><value>Hello</value></parameter></effect></generatoritem>
</track></video></media></sequence></xmeml>"#,
        );
        let generic = lines(
            "<root><ChapterAtom><ChapterTimeStart>00:00:01</ChapterTimeStart></ChapterAtom></root>",
        );

        assert!(!format.is_mine(&ttml, "captions.xml"));
        assert!(!format.is_mine(&fcp, "timeline.xml"));
        assert!(!format.is_mine(&generic, "generic.xml"));
        assert_eq!(
            FormatRegistry::detect_best(&ttml, "captions.xml")
                .expect("TTML is detected")
                .name(),
            "Timed Text 1.0"
        );
        assert_eq!(
            FormatRegistry::detect_best(&fcp, "timeline.xml")
                .expect("FCP XML is detected")
                .name(),
            "Final Cut Pro Xml"
        );
    }

    #[test]
    fn malformed_xml_is_refused_without_a_panic() {
        let malformed = [
            "<Chapters><ChapterAtom><ChapterTimeStart>00:00:01</ChapterTimeStart>",
            "<Chapters><EditionEntry></Chapters>",
            "<Chapters><ChapterAtom>unknown &entity;</ChapterAtom></Chapters>",
            "<Chapters attr=unquoted></Chapters>",
        ];
        for source in malformed {
            let source = lines(source);
            assert!(!MatroskaChaptersXml.is_mine(&source, "broken.xml"));
            let mut subtitle = Subtitle::empty();
            assert!(
                MatroskaChaptersXml
                    .load_subtitle(&mut subtitle, &source, "broken.xml")
                    .is_err()
            );
            assert!(subtitle.paragraphs.is_empty());
        }
    }

    #[test]
    fn an_empty_document_and_one_chapter_are_distinct_edge_cases() {
        let empty = Subtitle::empty();
        let written = MatroskaChaptersXml
            .to_text(&empty, String::new())
            .expect("the empty document writes");
        assert!(written.contains("<EditionEntry>"));
        assert!(!written.contains("<ChapterAtom>"));
        assert!(!MatroskaChaptersXml.is_mine(&lines(&written), "empty.xml"));

        let one = lines(ONE_CHAPTER);
        let mut subtitle = Subtitle::empty();
        MatroskaChaptersXml
            .load_subtitle(&mut subtitle, &one, "one.xml")
            .expect("the one-chapter document loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
    }

    #[test]
    fn a_round_trip_keeps_titles_and_start_times() {
        let mut original = Subtitle::empty();
        original.paragraphs.push(Paragraph::new(
            1,
            "Opening",
            TimeCode::new(0.0),
            TimeCode::new(4000.0),
        ));
        original.paragraphs.push(Paragraph::new(
            2,
            "Finale & Credits",
            TimeCode::new(3_725_500.0),
            TimeCode::new(3_729_500.0),
        ));

        let written = MatroskaChaptersXml
            .to_text(&original, String::new())
            .expect("the chapters write");
        assert!(written.contains("<ChapterTimeStart>01:02:05.500000000</ChapterTimeStart>"));
        assert!(written.contains(concat!(
            "<ChapterString>Finale &",
            "amp; Credits</ChapterString>"
        )));
        assert!(written.contains("<ChapterLanguage>und</ChapterLanguage>"));

        let mut reread = Subtitle::empty();
        MatroskaChaptersXml
            .load_subtitle(&mut reread, &lines(&written), "out.xml")
            .expect("the written document loads");
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Opening");
        assert_eq!(reread.paragraphs[1].text, "Finale & Credits");
        assert_eq!(
            reread.paragraphs[1].start_time.total_milliseconds(),
            3_725_500.0
        );
    }

    #[test]
    fn time_codes_accept_the_csharp_nanosecond_and_millisecond_forms() {
        for (time, expected) in [
            ("00:00:05.500000000", 5500.0),
            ("00:00:05.500", 5500.0),
            ("00:00:05", 5000.0),
            ("01:02:05.250000000", 3_725_250.0),
        ] {
            assert_eq!(
                MatroskaChaptersXml::decode_time_code(time),
                Some(expected),
                "time: {time}"
            );
        }
        assert_eq!(
            MatroskaChaptersXml::encode_time_code(3_725_500.0),
            Some("01:02:05.500000000".to_string())
        );
    }

    #[test]
    fn nested_atoms_and_display_language_follow_the_csharp_reader() {
        let source = lines(
            r#"<Chapters><EditionEntry>
<ChapterAtom>
  <ChapterTimeStart>00:00:00.000000000</ChapterTimeStart>
  <ChapterDisplay><ChapterString>Parent</ChapterString><ChapterLanguage>eng</ChapterLanguage></ChapterDisplay>
  <ChapterDisplay><ChapterString>Ignored translation</ChapterString><ChapterLanguage>deu</ChapterLanguage></ChapterDisplay>
  <ChapterAtom><ChapterTimeStart>00:00:10.000000000</ChapterTimeStart><ChapterDisplay><ChapterString>Child</ChapterString></ChapterDisplay></ChapterAtom>
</ChapterAtom>
</EditionEntry></Chapters>"#,
        );
        let chapters = MatroskaChaptersXml::parse_chapters(&source.join("\n"))
            .expect("the nested document parses");
        assert_eq!(chapters.len(), 2);
        assert!(!chapters[0].nested);
        assert!(chapters[1].nested);
        assert_eq!(chapters[0].title, "Parent");
        assert_eq!(chapters[1].title, "Child");

        let subtitle = MatroskaChaptersXml::subtitle_from_chapters(&chapters);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].language, "");
    }

    #[test]
    fn explicit_chapter_end_times_are_not_preserved() {
        let source = lines(
            r#"<Chapters><EditionEntry><ChapterAtom>
<ChapterTimeStart>00:00:00.000000000</ChapterTimeStart>
<ChapterTimeEnd>00:00:09.500000000</ChapterTimeEnd>
<ChapterDisplay><ChapterString>Opening</ChapterString></ChapterDisplay>
</ChapterAtom></EditionEntry></Chapters>"#,
        );
        let mut subtitle = Subtitle::empty();
        MatroskaChaptersXml
            .load_subtitle(&mut subtitle, &source, "chapters.xml")
            .expect("the document loads");
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            4000.0,
            "the C# derives the end instead of reading ChapterTimeEnd"
        );
    }
}
