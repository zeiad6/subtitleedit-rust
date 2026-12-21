//! Belle Nuit Subtitler (`.stp`) reader/writer.
//!
//! A Belle Nuit `.stp` file is an Apple plist-style XML document whose root
//! is `<xmldict>`. Among the document/style dictionaries it carries one cue
//! list: the `<string>` element that follows `<key>titlelist</key>`. Inside
//! that element each cue is a `/tc HH:MM:SS:FF HH:MM:SS:FF` timing line
//! followed by its (possibly multi-line) text, with blank lines between cues
//! and optional `/file NNNN` numbering lines. Alignment is carried by a
//! leading style line (`/STYLE RIGHT`, `/STYLE LEFT`, `/STYLE TOP` or
//! `/STYLE VERTICAL(-25)` … `/STYLE VERTICAL(-10)`), which the loader maps
//! to ASS override blocks `{\an3}`, `{\an1}`, `{\an8}` and `{\an5}`.
//!
//! The C# reference is `BelleNuitSubtitler.cs`. The C# class has no `IsMine`
//! override, so detection is the base-class load-and-count rule
//! (`paragraphs.Count > _errorCount`); this port trial-parses into a scratch
//! result and applies the same rule, after a quick reject when no line
//! contains `<xmldict`.
//!
//! # Documented differences
//!
//! - The writer emits the static XML skeleton as text with the four-space
//!   indentation of the C# source literal, instead of serializing through
//!   .NET `XmlWriter` (which re-indents with two spaces and spells empty
//!   elements `<false />` / `<string />`). Element names, values and the
//!   `<?xml version="1.0" encoding="utf-8"?>` declaration (the C# output
//!   after its utf-16→utf-8 replacement) match; the only difference is
//!   whitespace spelling in the static chrome.
//! - The XML reader is a small local scanner (no XML dependency in this
//!   crate), modelled on the one in `heavy_formats_e3b`. It decodes the five
//!   XML entities and numeric references and rejects unknown references or
//!   mismatched tags as malformed. A DOCTYPE is skipped, so a document that
//!   defines its own entities in an internal subset is rejected where
//!   `XmlDocument` would expand them; nesting past 256 elements is rejected
//!   instead of recursing without bound.
//! - The C# `\d`/`\s` regex classes are implemented over ASCII digits and
//!   whitespace. A time code written with non-ASCII decimal digits would
//!   match the C# regex and then fail its integer parse as one error; here
//!   it simply is not a timing line (and becomes cue text or an error line,
//!   depending on position).
//! - Alignment normalization is the C# one and is lossy on a round trip:
//!   `{\an4}` reads back as `{\an1}`, `{\an6}` as `{\an3}`, `{\an7}` and
//!   `{\an9}` as `{\an8}`, and `{\an2}`/`{\an5}` are stripped on write and
//!   read back with no override at all. `/STYLE TOP` is decode-only; the
//!   writer never emits it.
//! - `Environment.NewLine` is the crate [`NEWLINE`] (`"\n"`), and paragraph
//!   text is normalized to `\n` line breaks on write.
//! - The trait has no error-count field, so `load_subtitle` returns `Ok`
//!   with whatever paragraphs were recovered (empty for a missing
//!   `<xmldict`, malformed XML, or a document without a `titlelist`),
//!   mirroring the C# early returns that only set `_errorCount`.
//! - Characters that cannot appear in XML 1.0 are written as U+FFFD; the
//!   C# writer would throw on them instead. Invalid italic markup is
//!   repaired with the crate's [`fix_invalid_italic_tags`] port.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{format_min_digits, milliseconds_to_frames_max_frame_rate, time_parts};
use crate::scc_html::fix_invalid_italic_tags;
use crate::text::{NEWLINE, frames_to_milliseconds_max_999};
use crate::{FormatError, SubtitleFormat};

/// Deepest element nesting the XML scanner accepts.
const MAX_XML_DEPTH: usize = 256;

/// The static head of the written document: everything of the C# template
/// up to (and including) the newline after `<key>titlelist</key>`. The
/// title-list `<string>` element and the closing root tag follow it.
const XML_SKELETON_PREFIX: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<xmldict>
    <key>document</key>
    <dict>
        <key>creator</key>
        <string>SICT</string>
        <key>type</key>
        <string>STLI</string>
        <key>version</key>
        <real>1.4</real>
        <key>applicationversion</key>
        <string>Belle Nuit Subtitler 1.7.8</string>
        <key>creationdate</key>
        <date>2012-03-13 16:30:32</date>
        <key>modificationdate</key>
        <date>2012-03-13 16:30:32</date>
    </dict>
    <key>mainleft</key>
    <integer>40</integer>
    <key>maintop</key>
    <integer>48</integer>
    <key>mainwidth</key>
    <integer>825</integer>
    <key>mainheight</key>
    <integer>886</integer>
    <key>styledt</key>
    <false/>
    <key>exportdt</key>
    <true/>
    <key>previewdt</key>
    <true/>
    <key>moviedt</key>
    <true/>
    <key>exportformat</key>
    <string>TIFF</string>
    <key>style</key>
    <dict>
        <key>font</key>
        <string>Geneva</string>
        <key>size</key>
        <integer>26</integer>
        <key>spacing</key>
        <real>1</real>
        <key>leading</key>
        <real>7</real>
        <key>bold</key>
        <false/>
        <key>italic</key>
        <false/>
        <key>underline</key>
        <false/>
        <key>vertical</key>
        <integer>486</integer>
        <key>halin</key>
        <integer>1</integer>
        <key>valign</key>
        <integer>2</integer>
        <key>standard</key>
        <string>PAL</string>
        <key>height</key>
        <integer>576</integer>
        <key>width</key>
        <integer>720</integer>
        <key>widthreal</key>
        <integer>768</integer>
        <key>antialiasing</key>
        <integer>4</integer>
        <key>left</key>
        <integer>40</integer>
        <key>right</key>
        <integer>680</integer>
        <key>wrapmethod</key>
        <integer>2</integer>
        <key>interlaced</key>
        <true/>
        <key>textcolor</key>
        <color>#FBFFF2</color>
        <key>textalpha</key>
        <real>1</real>
        <key>textsoft</key>
        <integer>0</integer>
        <key>bordercolor</key>
        <color>#F0F10</color>
        <key>borderalpha</key>
        <real>1</real>
        <key>bordersoft</key>
        <integer>0</integer>
        <key>borderwidth</key>
        <integer>6</integer>
        <key>rectcolor</key>
        <color>#0</color>
        <key>rectalpha</key>
        <real>0</real>
        <key>rectsoft</key>
        <integer>0</integer>
        <key>rectform</key>
        <integer>1</integer>
        <key>shadowcolor</key>
        <color>#7F7F7F</color>
        <key>shadowalpha</key>
        <real>0</real>
        <key>shadowsoft</key>
        <integer>0</integer>
        <key>shadowx</key>
        <integer>2</integer>
        <key>shadowy</key>
        <integer>2</integer>
        <key>framerate</key>
        <string>25</string>
    </dict>
    <key>folderpath</key>
    <string></string>
    <key>prefix</key>
    <string></string>
    <key>moviepath</key>
    <string></string>
    <key>movieoffset</key>
    <string>00:00:00:00</string>
    <key>moviesyncoption</key>
    <true/>
    <key>pagesetup</key>
    <null/>
    <key>titlelist</key>
"##;

/// What a trial parse produced: the recovered cues and the C# `_errorCount`.
struct ParseOutcome {
    paragraphs: Vec<Paragraph>,
    errors: usize,
}

/// Belle Nuit Subtitler (`.stp`).
#[derive(Debug)]
pub struct BelleNuitSubtitler;

impl BelleNuitSubtitler {
    /// Trial-parse the lines: the C# `LoadSubtitle` body, with its error
    /// count returned alongside the paragraphs for the detection rule.
    fn parse(lines: &[String]) -> ParseOutcome {
        let outcome =
            |paragraphs: Vec<Paragraph>, errors: usize| ParseOutcome { paragraphs, errors };
        // The root element must be <xmldict>: don't copy and XML-parse every
        // other file that reaches this format during auto-detect.
        if !lines.iter().any(|line| line.contains("<xmldict")) {
            return outcome(Vec::new(), 1);
        }
        let mut document = String::new();
        for line in lines {
            document.push_str(line);
            document.push('\n');
        }
        let Some(root) = parse_xml_document(&document) else {
            return outcome(Vec::new(), 1);
        };
        if root.name != "xmldict"
            || !root
                .child_elements()
                .any(|element| element.name == "string")
        {
            return outcome(Vec::new(), 0);
        }

        let mut key_name = String::new();
        let mut text: Option<String> = None;
        for node in root.child_elements() {
            if node.name == "key" {
                key_name = node.inner_text();
            } else if node.name == "string" && key_name == "titlelist" {
                text = Some(node.inner_text());
                break;
            }
        }
        let Some(text) = text else {
            return outcome(Vec::new(), 0);
        };

        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        let mut buffer = String::new();
        let mut current: Option<usize> = None;
        // C#: text.Split(Utilities.NewLineChars) — split on either '\r' or
        // '\n', keeping the empty entries a "\r\n" pair produces.
        for line in text.split(['\r', '\n']) {
            if Self::is_time_code_line(line) {
                let start_parts: Vec<&str> = line
                    .get(4..15)
                    .map(|part| {
                        part.split(':')
                            .filter(|token| !token.is_empty())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if start_parts.len() == 4 {
                    let end_parts: Vec<&str> = line
                        .get(16..27)
                        .map(|part| {
                            part.split(':')
                                .filter(|token| !token.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    match (
                        Self::decode_time_code_frames_four_parts(&start_parts),
                        Self::decode_time_code_frames_four_parts(&end_parts),
                    ) {
                        (Some(start), Some(end)) => {
                            if let Some(index) = current
                                && !buffer.trim().is_empty()
                            {
                                paragraphs[index].text = Self::decode_text(&buffer);
                            }
                            paragraphs.push(Paragraph::new(0, String::new(), start, end));
                            current = Some(paragraphs.len() - 1);
                            buffer.clear();
                        }
                        _ => errors += 1,
                    }
                }
            } else if Self::is_file_line(line) {
                continue; // skip Belle-Nuit's numbering lines ("/file 0001")
            } else if current.is_some() {
                buffer.push_str(line);
                buffer.push('\n');
            } else {
                errors += 1;
            }
        }
        if let Some(index) = current
            && !buffer.trim().is_empty()
        {
            paragraphs[index].text = Self::decode_text(&buffer);
        }
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        outcome(paragraphs, errors)
    }

    /// The C# `RegexTimeCode` shape: `/tc ` plus two `HH:MM:SS:FF` clocks.
    /// The C# pattern is not end-anchored, so trailing characters are allowed.
    fn is_time_code_line(line: &str) -> bool {
        let bytes = line.as_bytes();
        bytes.len() >= 27
            && bytes.starts_with(b"/tc ")
            && Self::is_clock_at(bytes, 4)
            && bytes[15] == b' '
            && Self::is_clock_at(bytes, 16)
    }

    /// Eight digits at the colon positions of an 11-byte `HH:MM:SS:FF` field.
    fn is_clock_at(bytes: &[u8], offset: usize) -> bool {
        bytes.len() >= offset + 11
            && bytes[offset + 2] == b':'
            && bytes[offset + 5] == b':'
            && bytes[offset + 8] == b':'
            && [0, 1, 3, 4, 6, 7, 9, 10]
                .iter()
                .all(|index| bytes[offset + index].is_ascii_digit())
    }

    /// The C# `RegexFileNum` shape: `^\/file\s+\d+$`.
    fn is_file_line(line: &str) -> bool {
        let Some(rest) = line.strip_prefix("/file") else {
            return false;
        };
        let trimmed = rest.trim_start();
        !trimmed.is_empty()
            && trimmed.len() < rest.len()
            && trimmed.bytes().all(|byte| byte.is_ascii_digit())
    }

    /// The C# `DecodeTimeCodeFramesFourParts`: hours/minutes/seconds plus a
    /// frame count through `FramesToMillisecondsMax999` at the default rate.
    fn decode_time_code_frames_four_parts(tokens: &[&str]) -> Option<TimeCode> {
        if tokens.len() != 4 {
            return None;
        }
        if tokens.iter().all(|token| *token == "--") || tokens.iter().all(|token| *token == "-") {
            return Some(TimeCode::new(TimeCode::MAX_TIME_CODE_TOTAL_MILLIS));
        }
        let hours: i64 = tokens[0].trim().parse().ok()?;
        let minutes: i64 = tokens[1].trim().parse().ok()?;
        let seconds: i64 = tokens[2].trim().parse().ok()?;
        let frames: i64 = tokens[3].trim().parse().ok()?;
        let total = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(frames_to_milliseconds_max_999(frames as f64) as i64)?;
        Some(TimeCode::new(total as f64))
    }

    /// The C# `EncodeTimeCode`: `MillisecondsToFramesMaxFrameRate` clamps a
    /// full frame count to 23 instead of carrying into the next second.
    fn encode_time_code(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = time_parts(time);
        let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        format!(
            "{}:{}:{}:{}",
            format_min_digits(hours, 2),
            format_min_digits(minutes, 2),
            format_min_digits(seconds, 2),
            format_min_digits(frames, 2),
        )
    }

    /// The C# `DecodeText`: trim, collapse doubled line breaks (twice, as in
    /// C#), rewrite a leading style line to an ASS override block, then
    /// repair invalid italic tags.
    fn decode_text(buffer: &str) -> String {
        let mut text = buffer.trim().to_string();
        let doubled_newline = format!("{NEWLINE}{NEWLINE}");
        text = text.replace(&doubled_newline, NEWLINE);
        text = text.replace(&doubled_newline, NEWLINE);

        let strip_style = |text: &str, marker: &str, replacement: &str| -> Option<String> {
            text.strip_prefix(marker)
                .map(|rest| format!("{replacement}{}", rest.trim()))
        };
        if let Some(rewritten) = strip_style(&text, "/STYLE RIGHT\n", "{\\an3}") {
            text = rewritten;
        }
        if let Some(rewritten) = strip_style(&text, "/STYLE LEFT\n", "{\\an1}") {
            text = rewritten;
        }
        if let Some(rewritten) = strip_style(&text, "/STYLE TOP\n", "{\\an8}") {
            text = rewritten;
        }
        for value in (19..=25).rev() {
            let marker = format!("/STYLE VERTICAL(-{value})\n");
            if let Some(rewritten) = strip_style(&text, &marker, "{\\an8}") {
                text = rewritten;
            }
        }
        for value in (10..=18).rev() {
            let marker = format!("/STYLE VERTICAL(-{value})\n");
            if let Some(rewritten) = strip_style(&text, &marker, "{\\an5}") {
                text = rewritten;
            }
        }
        fix_invalid_italic_tags(&text)
    }

    /// The C# `EncodeText`: drop bold/underline/font tags, then rewrite a
    /// leading ASS override block to a style line. The C# checks run in
    /// sequence on the mutated string, so a second override exposed by the
    /// first rewrite (or by its trim) is rewritten too.
    fn encode_text(text: &str) -> String {
        let normalized = text.replace("\r\n", NEWLINE).replace('\r', NEWLINE);
        let mut text = remove_open_close_tags(&normalized);
        if text.starts_with("{\\an3}") || text.starts_with("{\\an6}") {
            text = format!("/STYLE RIGHT{NEWLINE}{}", text[6..].trim());
        }
        if text.starts_with("{\\an1}") || text.starts_with("{\\an4}") {
            text = format!("/STYLE LEFT{NEWLINE}{}", text[6..].trim());
        }
        if text.starts_with("{\\an7}") || text.starts_with("{\\an8}") || text.starts_with("{\\an9}")
        {
            text = format!("/STYLE VERTICAL(-25){NEWLINE}{}", text[6..].trim());
        }
        if text.starts_with("{\\an2}") || text.starts_with("{\\an5}") {
            text = text[6..].trim().to_string();
        }
        text
    }
}

impl SubtitleFormat for BelleNuitSubtitler {
    fn extension(&self) -> &str {
        "stp"
    }

    fn name(&self) -> &str {
        "Belle Nuit Subtitler"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !lines.iter().any(|line| line.contains("<xmldict")) {
            return false;
        }
        let outcome = Self::parse(lines);
        outcome.paragraphs.len() > outcome.errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let outcome = Self::parse(lines);
        subtitle.paragraphs = outcome.paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut cues = String::new();
        for paragraph in &subtitle.paragraphs {
            cues.push_str("/tc ");
            cues.push_str(&Self::encode_time_code(&paragraph.start_time));
            cues.push(' ');
            cues.push_str(&Self::encode_time_code(&paragraph.end_time));
            cues.push_str(NEWLINE);
            cues.push_str(&Self::encode_text(&paragraph.text));
            cues.push_str(NEWLINE);
            cues.push_str(NEWLINE);
        }
        let title_list = format!("{}{NEWLINE}{NEWLINE}", cues.trim());

        let mut output = String::with_capacity(XML_SKELETON_PREFIX.len() + title_list.len() + 64);
        output.push_str(XML_SKELETON_PREFIX);
        output.push_str("    <string>");
        output.push_str(&escape_xml_text(&title_list));
        output.push_str("</string>\n</xmldict>");
        Ok(output)
    }
}

/// The C# `HtmlUtil.RemoveOpenCloseTags(s, TagBold, TagUnderline, TagFont)`:
/// remove every `b`, `u` and `font` tag (the `<\s*(?:/\s*)?(\w+)[^>]*>`
/// pattern, tag name compared case-insensitively), keeping all other text —
/// other tags included — byte for byte.
fn remove_open_close_tags(source: &str) -> String {
    if !source.contains('<') {
        return source.to_string();
    }
    let bytes = source.as_bytes();
    let mut output = String::with_capacity(source.len());
    let mut copied_until = 0usize;
    let mut search_from = 0usize;
    while let Some(relative) = source[search_from..].find('<') {
        let start = search_from + relative;
        let mut index = start + 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'/' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
        }
        let name_start = index;
        while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
        {
            index += 1;
        }
        let Some(relative_end) = source[index..].find('>') else {
            break;
        };
        let name = &source[name_start..index];
        let tag_end = index + relative_end + 1;
        if name.eq_ignore_ascii_case("b")
            || name.eq_ignore_ascii_case("u")
            || name.eq_ignore_ascii_case("font")
        {
            output.push_str(&source[copied_until..start]);
            copied_until = tag_end;
            search_from = tag_end;
        } else {
            search_from = start + 1;
        }
    }
    output.push_str(&source[copied_until..]);
    output
}

/// True for the characters XML 1.0 allows in a document.
fn is_xml_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

/// Decode entity references the way `XmlDocument` requires: the five XML
/// entities and numeric references, all terminated, resolving to characters
/// XML allows. An unknown or unterminated reference is malformed (`None`).
fn decode_xml_entities(raw: &str) -> Option<String> {
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(ampersand) = rest.find('&') {
        let plain = &rest[..ampersand];
        if !plain.chars().all(is_xml_char) {
            return None;
        }
        output.push_str(plain);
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
    if !rest.chars().all(is_xml_char) {
        return None;
    }
    output.push_str(rest);
    Some(output)
}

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
            // decodable entities) but the format needs none of them.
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
                let content = &rest[..end];
                if !content.chars().all(is_xml_char) {
                    return None;
                }
                if end > 0 {
                    children.push(XmlPart::Text(content.to_string()));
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

    fn append_inner_text(&self, output: &mut String) {
        for part in &self.children {
            match part {
                XmlPart::Text(text) => output.push_str(text),
                XmlPart::Element(element) => element.append_inner_text(output),
            }
        }
    }

    /// The C# `InnerText`: all descendant text and CDATA content concatenated.
    fn inner_text(&self) -> String {
        let mut output = String::new();
        self.append_inner_text(&mut output);
        output
    }
}

/// Escape text content the way `XmlWriter` does; characters XML forbids are
/// written as U+FFFD so the output stays well-formed.
fn escape_xml_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '\r' => output.push_str("&#xD;"),
            ch if is_xml_char(ch) => output.push(ch),
            _ => output.push('\u{fffd}'),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    /// A minimal Belle Nuit document around a raw (already XML-escaped)
    /// title-list payload.
    fn document(title_list: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<xmldict>\n<key>titlelist</key>\n<string>{title_list}</string>\n</xmldict>"
        )
    }

    fn load(text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        BelleNuitSubtitler
            .load_subtitle(&mut subtitle, &lines(text), "movie.stp")
            .expect("the Belle loader returns Ok");
        subtitle
    }

    #[test]
    fn extension_and_name_match_the_registry_entry() {
        let format = BelleNuitSubtitler;
        assert_eq!(format.extension(), "stp");
        assert_eq!(format.name(), "Belle Nuit Subtitler");
    }

    #[test]
    fn detects_and_loads_a_two_cue_document() {
        let source = document(
            "/tc 00:00:35:09 00:00:38:05\nHello &lt;i&gt;world&lt;/i&gt;\n/file 0001\n\n\
             /tc 00:00:40:00 00:00:42:10\nFirst line\nSecond line\n\n",
        );
        assert!(BelleNuitSubtitler.is_mine(&lines(&source), "movie.stp"));

        let subtitle = load(&source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        let first = &subtitle.paragraphs[0];
        assert_eq!(first.number, 1);
        // 9 frames at 23.976 round to 375 ms; 5 frames to 209 ms.
        assert_eq!(first.start_time.total_milliseconds(), 35_375.0);
        assert_eq!(first.end_time.total_milliseconds(), 38_209.0);
        assert_eq!(first.text, "Hello <i>world</i>");
        let second = &subtitle.paragraphs[1];
        assert_eq!(second.number, 2);
        assert_eq!(second.start_time.total_milliseconds(), 40_000.0);
        assert_eq!(second.end_time.total_milliseconds(), 42_417.0);
        assert_eq!(second.text, "First line\nSecond line");
    }

    #[test]
    fn detection_requires_more_cues_than_error_lines() {
        // Two junk lines before the only cue: 1 paragraph is not > 2 errors,
        // but the cue still loads.
        let source = document("junk one\njunk two\n/tc 00:00:01:00 00:00:02:00\nText\n");
        assert!(!BelleNuitSubtitler.is_mine(&lines(&source), "movie.stp"));
        assert_eq!(load(&source).paragraphs.len(), 1);

        // A leading empty line is an error too (C# increments for any line
        // before the first /tc), so 1 cue against 1 error is not claimed.
        let source = document("\n/tc 00:00:01:00 00:00:02:00\nText\n");
        assert!(!BelleNuitSubtitler.is_mine(&lines(&source), "movie.stp"));
        assert_eq!(load(&source).paragraphs.len(), 1);
    }

    #[test]
    fn detection_rejects_non_belle_documents() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        assert!(!BelleNuitSubtitler.is_mine(&lines(srt), "a.srt"));

        // An <xmldict> without a titlelist gains the C# early return.
        let other = "<xmldict><key>other</key><string>x</string></xmldict>";
        assert!(!BelleNuitSubtitler.is_mine(&lines(other), "a.stp"));

        // The /tc payload under a different root is not claimed.
        let wrong_root = "<notxmldict><key>titlelist</key><string>/tc 00:00:01:00 00:00:02:00\nText</string></notxmldict>";
        assert!(!BelleNuitSubtitler.is_mine(&lines(wrong_root), "a.stp"));
    }

    #[test]
    fn malformed_xml_is_not_mine_and_loads_empty() {
        let unclosed = "<xmldict><key>titlelist</key><string>/tc 00:00:01:00 00:00:02:00\nText";
        assert!(!BelleNuitSubtitler.is_mine(&lines(unclosed), "a.stp"));
        assert!(load(unclosed).paragraphs.is_empty());

        let bad_entity = document("/tc 00:00:01:00 00:00:02:00\nFish &bogus; Chips\n");
        assert!(!BelleNuitSubtitler.is_mine(&lines(&bad_entity), "a.stp"));
        assert!(load(&bad_entity).paragraphs.is_empty());
    }

    #[test]
    fn load_without_an_xmldict_marker_returns_empty() {
        assert!(load("just some text\nwith no xml").paragraphs.is_empty());
        assert!(load("").paragraphs.is_empty());
    }

    #[test]
    fn a_cue_with_no_text_lines_is_kept_empty() {
        let source = document("/tc 00:00:01:00 00:00:02:00\n/tc 00:00:03:00 00:00:04:00\nText\n");
        let subtitle = load(&source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "");
        assert_eq!(subtitle.paragraphs[1].text, "Text");
    }

    #[test]
    fn decode_text_maps_every_style_line() {
        let cases = [
            ("/STYLE RIGHT\nRight", "{\\an3}Right"),
            ("/STYLE LEFT\nLeft", "{\\an1}Left"),
            ("/STYLE TOP\nTop", "{\\an8}Top"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                BelleNuitSubtitler::decode_text(input),
                expected,
                "{input:?}"
            );
        }
        for value in 19..=25 {
            let input = format!("/STYLE VERTICAL(-{value})\nTall");
            assert_eq!(
                BelleNuitSubtitler::decode_text(&input),
                "{\\an8}Tall",
                "vertical -{value}"
            );
        }
        for value in 10..=18 {
            let input = format!("/STYLE VERTICAL(-{value})\nMiddle");
            assert_eq!(
                BelleNuitSubtitler::decode_text(&input),
                "{\\an5}Middle",
                "vertical -{value}"
            );
        }
        assert_eq!(BelleNuitSubtitler::decode_text("Plain"), "Plain");
        // A marker with nothing after it is not rewritten: DecodeText trims
        // the buffer first, which removes the newline the prefix test needs.
        assert_eq!(
            BelleNuitSubtitler::decode_text("/STYLE RIGHT\n"),
            "/STYLE RIGHT"
        );
    }

    #[test]
    fn decode_text_trims_and_collapses_blank_lines_twice() {
        assert_eq!(BelleNuitSubtitler::decode_text("  a\n\n\n\nb  \n"), "a\nb");
        assert_eq!(BelleNuitSubtitler::decode_text("a\nb"), "a\nb");
    }

    #[test]
    fn decode_text_fixes_invalid_italic_tags() {
        assert_eq!(BelleNuitSubtitler::decode_text("<I>hi</I>"), "<i>hi</i>");
        assert_eq!(
            BelleNuitSubtitler::decode_text("{\\an3}<I>hi</I>"),
            "{\\an3}<i>hi</i>"
        );
    }

    #[test]
    fn encode_text_strips_bold_underline_and_font_only() {
        assert_eq!(
            BelleNuitSubtitler::encode_text(
                "<b>bold</b> <u>under</u> <font color=\"#fff\">font</font> \
                 <i>italic</i> <strong>strong</strong> <B>caps</B>"
            ),
            "bold under font <i>italic</i> <strong>strong</strong> caps"
        );
        // A '<' with no '>' is literal text, not a tag.
        assert_eq!(BelleNuitSubtitler::encode_text("a < b"), "a < b");
    }

    #[test]
    fn encode_text_rewrites_alignment_overrides() {
        let cases = [
            ("{\\an3}X", "/STYLE RIGHT\nX"),
            ("{\\an6}X", "/STYLE RIGHT\nX"),
            ("{\\an1}X", "/STYLE LEFT\nX"),
            ("{\\an4}X", "/STYLE LEFT\nX"),
            ("{\\an7}X", "/STYLE VERTICAL(-25)\nX"),
            ("{\\an8}X", "/STYLE VERTICAL(-25)\nX"),
            ("{\\an9}X", "/STYLE VERTICAL(-25)\nX"),
            ("{\\an2}X", "X"),
            ("{\\an5}X", "X"),
            ("Plain\nlines", "Plain\nlines"),
            // Tag stripping runs first, so a tag before the text does not
            // hide the override from the prefix check.
            ("{\\an3}<b>Bold</b>", "/STYLE RIGHT\nBold"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                BelleNuitSubtitler::encode_text(input),
                expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn encode_time_code_clamps_frames_at_the_default_rate() {
        let zero = TimeCode::new(0.0);
        assert_eq!(BelleNuitSubtitler::encode_time_code(&zero), "00:00:00:00");
        // 234 ms is 5.61 frames at 23.976, rounding to 6.
        assert_eq!(
            BelleNuitSubtitler::encode_time_code(&TimeCode::new(1_234.0)),
            "00:00:01:06"
        );
        // 417 ms is 9.998 frames, rounding to 10.
        assert_eq!(
            BelleNuitSubtitler::encode_time_code(&TimeCode::new(3_661_417.0)),
            "01:01:01:10"
        );
        // 999 ms would round to a 24th frame; it clamps to 23.
        assert_eq!(
            BelleNuitSubtitler::encode_time_code(&TimeCode::new(3_661_999.0)),
            "01:01:01:23"
        );
    }

    #[test]
    fn decode_time_code_frames_four_parts_matches_csharp() {
        let decoded =
            BelleNuitSubtitler::decode_time_code_frames_four_parts(&["01", "02", "03", "10"]);
        assert_eq!(
            decoded.map(|time| time.total_milliseconds()),
            Some(3_723_417.0)
        );
        for sentinel in ["--", "-"] {
            let decoded = BelleNuitSubtitler::decode_time_code_frames_four_parts(&[
                sentinel, sentinel, sentinel, sentinel,
            ]);
            assert_eq!(
                decoded.map(|time| time.total_milliseconds()),
                Some(TimeCode::MAX_TIME_CODE_TOTAL_MILLIS),
                "sentinel {sentinel}"
            );
        }
        assert!(BelleNuitSubtitler::decode_time_code_frames_four_parts(&["01", "02"]).is_none());
        assert!(
            BelleNuitSubtitler::decode_time_code_frames_four_parts(&["aa", "02", "03", "10"])
                .is_none()
        );
    }

    #[test]
    fn load_decodes_xml_entities_in_the_title_list() {
        let source = document(
            "/tc 00:00:01:00 00:00:02:00\n\
             Fish &amp; Chips &lt;tag&gt; &quot;q&quot; &apos;a&apos; &#65;&#x42;\n",
        );
        let subtitle = load(&source);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "Fish & Chips <tag> \"q\" 'a' AB"
        );
    }

    #[test]
    fn writer_emits_the_static_template_and_title_list() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world",
            TimeCode::new(1_000.0),
            TimeCode::new(2_000.0),
        ));
        let written = BelleNuitSubtitler
            .to_text(&subtitle, "movie".to_string())
            .expect("serialize");
        assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<xmldict>\n"));
        for needle in [
            "<string>SICT</string>",
            "<string>STLI</string>",
            "<string>Belle Nuit Subtitler 1.7.8</string>",
            "<integer>576</integer>",
            "<integer>720</integer>",
            "<color>#FBFFF2</color>",
            "<color>#7F7F7F</color>",
            "<string>25</string>",
            "<key>titlelist</key>",
        ] {
            assert!(written.contains(needle), "missing {needle}");
        }
        assert!(written.contains("<string>/tc 00:00:01:00 00:00:02:00\nHello world\n\n</string>"));
        assert!(written.ends_with("</xmldict>"));
    }

    #[test]
    fn round_trip_preserves_cues_text_and_stable_alignments() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs = vec![
            Paragraph::new(
                1,
                "{\\an3}Right aligned",
                TimeCode::new(0.0),
                TimeCode::new(1_000.0),
            ),
            Paragraph::new(
                2,
                "{\\an1}Left one\nLeft two",
                TimeCode::new(1_250.0),
                TimeCode::new(2_250.0),
            ),
            Paragraph::new(
                3,
                "{\\an8}Top",
                TimeCode::new(3_000.0),
                TimeCode::new(4_000.0),
            ),
            Paragraph::new(
                4,
                "Plain <i>italic</i> & <angle>",
                TimeCode::new(5_000.0),
                TimeCode::new(6_000.0),
            ),
            Paragraph::new(
                5,
                "<b>Bold</b> plain",
                TimeCode::new(7_000.0),
                TimeCode::new(8_000.0),
            ),
            // The C# mapping strips {\an2}/{\an5} on write and restores no
            // override on load; the text survives in both cases.
            Paragraph::new(
                6,
                "{\\an5}Center",
                TimeCode::new(9_000.0),
                TimeCode::new(10_000.0),
            ),
        ];
        let written = BelleNuitSubtitler
            .to_text(&subtitle, "movie".to_string())
            .expect("serialize");
        assert!(BelleNuitSubtitler.is_mine(&lines(&written), "movie.stp"));

        let reloaded = load(&written);
        let texts: Vec<&str> = reloaded
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(
            texts,
            [
                "{\\an3}Right aligned",
                "{\\an1}Left one\nLeft two",
                "{\\an8}Top",
                "Plain <i>italic</i> & <angle>",
                "Bold plain",
                "Center",
            ]
        );
        let numbers: Vec<i32> = reloaded
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.number)
            .collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5, 6]);
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            1_250.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            2_250.0
        );
    }

    #[test]
    fn written_text_escapes_xml_and_reads_back() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Fish & Chips <tag> \"q\" 'a'",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        ));
        let written = BelleNuitSubtitler
            .to_text(&subtitle, "movie".to_string())
            .expect("serialize");
        assert!(written.contains("Fish &amp; Chips &lt;tag&gt;"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs[0].text, "Fish & Chips <tag> \"q\" 'a'");
    }

    #[test]
    fn an_empty_subtitle_writes_an_empty_title_list_that_loads_back_empty() {
        let written = BelleNuitSubtitler
            .to_text(&Subtitle::empty(), "movie".to_string())
            .expect("serialize");
        assert!(written.contains("<string>\n\n</string>"));
        assert!(load(&written).paragraphs.is_empty());
        assert!(!BelleNuitSubtitler.is_mine(&lines(&written), "movie.stp"));
    }

    #[test]
    fn hostile_inputs_never_panic() {
        let deep = format!("<xmldict>{}</xmldict>", "<a>".repeat(10_000));
        let inputs = [
            String::new(),
            "<xmldict>".to_string(),
            "<xmldict><string>".to_string(),
            "<xmldict>&#x110000;</xmldict>".to_string(),
            "<xmldict>&#0;</xmldict>".to_string(),
            "<xmldict><key>titlelist</key><string>/tc 99:99:99:99 99:99:99:99\nboom</string></xmldict>".to_string(),
            deep,
        ];
        for input in &inputs {
            let input_lines = lines(input);
            let _ = BelleNuitSubtitler.is_mine(&input_lines, "hostile.stp");
            let loaded = load(input);
            let _ = BelleNuitSubtitler
                .to_text(&loaded, "hostile".to_string())
                .expect("serialize");
        }
    }
}
