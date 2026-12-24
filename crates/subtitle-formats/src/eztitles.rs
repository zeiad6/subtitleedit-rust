//! The EZTitles family: the `.eztxml` project export and the read-only `.ezt`
//! binary project.
//!
//! | Rust type | C# class | Name | Extension | Trait |
//! |---|---|---|---|---|
//! | [`EZTSubtitlesProject`] | `EZTSubtitlesProject` | EZT XML | `.eztxml` | [`SubtitleFormat`] (text/XML) |
//! | [`EZTitlesBinary`] | `EZTitlesBinary` | EZTitles binary | `.ezt` | [`BinarySubtitleFormat`] (binary) |
//!
//! The C# binary class sets `IsTextBased => false`, so it is registered in
//! [`crate::BinaryFormatRegistry`] beside Avid STL and DVB Teletext rather than
//! in the text registry; its bytes are not valid decoded text. The XML class is
//! a normal text format and is appended at the end of
//! [`crate::FormatRegistry::all()`], after `OgmChapters`, so an existing `.xml`
//! writer keeps its file.
//!
//! # Deliberate deviations and limits
//!
//! ## Both formats
//!
//! - The crate has no global `Configuration.Settings.General.CurrentFrameRate`.
//!   The writer uses the C# default 23.976 fps and emits
//!   `TimeCodeStandard="24"` / `VideoFrameRate="23.976 fps"`, exactly what the
//!   C# writer produces from its default settings. The XML reader honours a
//!   frame rate declared in the document; the binary reader infers one from the
//!   largest frame field. See defect D-051 in `AUDIT/FEATURE_PARITY.md`.
//! - Cue-to-millisecond conversion uses the crate's `text::frames_to_*_at`
//!   helpers, which reproduce the C# exact-NTSC calculation. Times are checked
//!   for finiteness and non-negativity; hostile values become zero or a
//!   `FormatError::LoadFailed` instead of a panic.
//! - Line breaks are `\n` everywhere (C# `Environment.NewLine` on the test
//!   platforms).
//!
//! ## EZT XML
//!
//! - No XML parser dependency is used. A bounded in-module DOM scanner reads
//!   elements, attributes, CDATA and the five XML entities plus numeric
//!   references. A `DOCTYPE` is **rejected** rather than expanded: the crate
//!   resolves no external entities, so accepting one would only create a false
//!   promise. Namespace prefixes are not validated, and the nesting and node
//!   counts are capped (256 levels, 100 000 nodes).
//! - C# `base.IsMine` loads the document and answers
//!   `Paragraphs.Count > ErrorCount`; Rust `is_mine` loads into a scratch
//!   subtitle and requires at least one paragraph. The filename gate is kept:
//!   a file name must end in `.eztxml` or `.xml` (case-insensitive). An empty
//!   file name is rejected, matching C# where `""` is not `null` and fails both
//!   `EndsWith` checks.
//! - Malformed cue times return `LoadFailed` where C# throws
//!   `InvalidOperationException` out of `LoadSubtitle`. A cue whose time starts
//!   with `-` (including `--:--:--:--`) maps to 0, as the C# branch does, not to
//!   `TimeCode.MaxTime`.
//! - Cue text is stripped with `text::strip_html_tags` and
//!   `text::remove_ssa_tags` rather than the full C# `HtmlUtil.RemoveHtmlTags`,
//!   so the `<box>`/`<v>`/`<c>` cleanups are not reproduced.
//! - The written document has the same elements, attributes and cue content as
//!   the C# template, but indentation and attribute order follow this module's
//!   writer rather than .NET `XmlWriter`. `title` is ignored, as it is in C#.
//! - Styling mirrors the C# subset: `italic="true"` and a non-default
//!   `foreground_color` on a row or inline `<span>` become `<i>` and
//!   `<font color="...">`, and `VisualAttributes` becomes an ASS `{\anN}`
//!   override. Other attributes are ignored on read and not written.
//!
//! ## EZTitles binary
//!
//! - Writing is **not implemented**: `to_bytes` returns
//!   `FormatError::SerializeFailed`. This is the Rust form of the C# stub
//!   `ToText` returning `"Not implemented!"`.
//! - Detection checks the `EZTZ` magic, the `0x78` zlib header byte and the
//!   `.ezt` extension. C# additionally calls `File.Exists(fileName)`; the
//!   binary trait receives bytes, not a path, so no filesystem access happens
//!   here.
//! - DEFLATE is decoded by an in-module bounded inflater (stored, fixed and
//!   dynamic blocks; 64 MiB output cap, 100 000 block cap). No `flate2`
//!   dependency is added. Only the C# `0x78` header-byte check is reproduced;
//!   the Adler-32 trailer is not verified.
//! - Record reading follows the C# shape walk (locate a text row, walk back to
//!   the size field, chain preceding records). All offsets use checked
//!   arithmetic and out-of-range reads yield defaults rather than panics. Rows
//!   longer than 500 characters, invalid Unicode scalar values and implausible
//!   record headers are rejected. Where C# could loop forever on an invalid
//!   attribute size, this port advances past the block.
//! - The frame-rate heuristic is the C# one: 60 fps at 30+ frames, 29.97 at
//!   25+, 25 when the maximum is 24 and the default is below 25, else 23.976.
//! - The binary alignment override follows the crate's standard `\anN` ASS
//!   mapping (an = row + column, column = justification index) as the other
//!   readers use, rather than the literal C# expression; the `an == 2` case
//!   stays null.
//! - The binary reader assigns each paragraph a stable id derived from the
//!   sequence number, because the `.ezt` record carries no id.
//!
//! No new dependency, `unsafe` or global state is used.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    DEFAULT_FRAME_RATE, decode_html_entities, frames_to_milliseconds_at,
    frames_to_milliseconds_max_999_at, remove_ssa_tags, split_lines, strip_html_tags,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// EZT XML project export (`.eztxml`).
#[derive(Debug, Default, Clone, Copy)]
pub struct EZTSubtitlesProject;

/// EZTitles binary project (`.ezt`), read only.
#[derive(Debug, Default, Clone, Copy)]
pub struct EZTitlesBinary;

const MAX_XML_NODES: usize = 100_000;
const MAX_XML_DEPTH: usize = 256;
const MAX_CUES: usize = 100_000;
const MAX_ROW_LENGTH: usize = 500;
const MAX_RECORDS: usize = 100_000;
const MAX_DECOMPRESSED: usize = 64 * 1024 * 1024;

// ---------------------------------------------------------------------------
// A bounded XML scanner (no parser dependency).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum XmlNode {
    Element {
        name: String,
        tag: String,
        children: Vec<XmlNode>,
    },
    Text(String),
}

impl XmlNode {
    fn name(&self) -> Option<&str> {
        match self {
            Self::Element { name, .. } => Some(name),
            Self::Text(_) => None,
        }
    }

    fn attr(&self, name: &str) -> Option<String> {
        match self {
            Self::Element { tag, .. } => {
                crate::markup::attribute(tag, name).map(decode_html_entities)
            }
            Self::Text(_) => None,
        }
    }

    fn elem(&self, name: &str) -> Option<&XmlNode> {
        match self {
            Self::Element { children, .. } => {
                children.iter().find(|child| child.name() == Some(name))
            }
            Self::Text(_) => None,
        }
    }

    fn elems(&self, name: &str) -> Vec<&XmlNode> {
        match self {
            Self::Element { children, .. } => children
                .iter()
                .filter(|child| child.name() == Some(name))
                .collect(),
            Self::Text(_) => Vec::new(),
        }
    }

    fn collect_descendants<'a>(&'a self, name: &str, out: &mut Vec<&'a XmlNode>) {
        if let Self::Element { children, .. } = self {
            for child in children {
                if child.name() == Some(name) {
                    out.push(child);
                }
                child.collect_descendants(name, out);
            }
        }
    }

    fn inner_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Element { children, .. } => {
                let mut result = String::new();
                for child in children {
                    result.push_str(&child.inner_text());
                }
                result
            }
        }
    }
}

struct XmlScanner<'a> {
    source: &'a str,
    pos: usize,
    nodes: usize,
}

impl<'a> XmlScanner<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            pos: 0,
            nodes: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn skip_until(&mut self, end: &str) -> Result<(), ()> {
        let offset = self.rest().find(end).ok_or(())?;
        self.pos = self
            .pos
            .checked_add(offset)
            .and_then(|pos| pos.checked_add(end.len()))
            .ok_or(())?;
        Ok(())
    }

    fn skip_misc(&mut self) -> Result<(), ()> {
        loop {
            self.skip_whitespace();
            if self.rest().starts_with("<!--") {
                self.skip_until("-->")?;
            } else if self.rest().starts_with("<?") {
                self.skip_until("?>")?;
            } else if self.rest().starts_with("<!") {
                // DTD and entity declarations are deliberately refused.
                return Err(());
            } else {
                return Ok(());
            }
        }
    }

    fn parse_document(&mut self) -> Result<XmlNode, ()> {
        self.skip_misc()?;
        let root = self.parse_element(0)?;
        self.skip_misc()?;
        if self.pos != self.source.len() {
            return Err(());
        }
        Ok(root)
    }

    fn read_name(&mut self) -> Option<String> {
        let mut name = String::new();
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.') {
                name.push(c);
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if name.is_empty() { None } else { Some(name) }
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, ()> {
        if depth > MAX_XML_DEPTH || self.nodes >= MAX_XML_NODES {
            return Err(());
        }
        self.nodes += 1;
        if !self.rest().starts_with('<') {
            return Err(());
        }
        let tag_start = self.pos;
        self.pos += 1;
        let name = self.read_name().ok_or(())?;
        let tag_end = crate::markup::find_tag_end(self.source, tag_start).ok_or(())?;
        let tag = self.source.get(tag_start..=tag_end).ok_or(())?.to_string();
        self.pos = tag_end + 1;
        let self_closing = tag.trim_end().ends_with("/>");

        let mut children = Vec::new();
        if !self_closing {
            loop {
                if self.pos >= self.source.len() {
                    return Err(());
                }
                if self.rest().starts_with("</") {
                    self.pos += 2;
                    let close_name = self.read_name().ok_or(())?;
                    self.skip_whitespace();
                    if !self.rest().starts_with('>') || close_name != name {
                        return Err(());
                    }
                    self.pos += 1;
                    break;
                }
                if self.rest().starts_with("<!--") || self.rest().starts_with("<?") {
                    self.skip_misc()?;
                } else if self.rest().starts_with("<![CDATA[") {
                    self.pos += 9;
                    let offset = self.rest().find("]]>").ok_or(())?;
                    let text = self
                        .source
                        .get(self.pos..self.pos + offset)
                        .ok_or(())?
                        .to_string();
                    self.pos += offset + 3;
                    children.push(XmlNode::Text(text));
                } else if self.rest().starts_with("<!") {
                    return Err(());
                } else if self.rest().starts_with('<') {
                    children.push(self.parse_element(depth + 1)?);
                } else {
                    let next = self.rest().find('<').unwrap_or(self.rest().len());
                    let raw = self.source.get(self.pos..self.pos + next).ok_or(())?;
                    self.pos += next;
                    if !raw.is_empty() {
                        children.push(XmlNode::Text(decode_html_entities(raw)));
                    }
                }
            }
        }
        Ok(XmlNode::Element {
            name,
            tag,
            children,
        })
    }
}

fn parse_xml(source: &str) -> Option<XmlNode> {
    XmlScanner::new(source).parse_document().ok()
}

// ---------------------------------------------------------------------------
// EZT XML helpers.
// ---------------------------------------------------------------------------

/// Parse one C# EZTitles time-code standard ("24", "30drop", "23.976 fps", ...).
fn try_parse_time_code_standard(text: &str) -> Option<f64> {
    let lower = text.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let (numeric, drop) = match lower.strip_suffix("drop") {
        Some(rest) => (rest, true),
        None => (lower.as_str(), false),
    };
    let numeric = numeric.replace("fps", "");
    let numeric = numeric.trim();
    if numeric.is_empty()
        || !numeric
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return None;
    }
    let rate: f64 = numeric.parse().ok()?;
    if !rate.is_finite() || rate <= 0.0 {
        return None;
    }
    let mut frame_rate = if drop {
        rate.mul_div(1000.0, 1001.0)?
    } else {
        rate
    };
    if (frame_rate - 30_000.0 / 1001.0).abs() < 0.01 {
        frame_rate = 29.97;
    } else if (frame_rate - 60_000.0 / 1001.0).abs() < 0.01 {
        frame_rate = 59.94;
    } else if (frame_rate - 24_000.0 / 1001.0).abs() < 0.01 {
        frame_rate = 23.976;
    }
    (frame_rate.is_finite() && frame_rate > 0.0).then_some(frame_rate)
}

/// Small checked `value * numerator / denominator` helper.
trait CheckedMulDiv: Sized {
    fn mul_div(self, numerator: f64, denominator: f64) -> Option<f64>;
}

impl CheckedMulDiv for f64 {
    fn mul_div(self, numerator: f64, denominator: f64) -> Option<f64> {
        if !self.is_finite() || denominator == 0.0 {
            return None;
        }
        let result = self * numerator / denominator;
        result.is_finite().then_some(result)
    }
}

/// The C# `ToTimeCodeStandard` value for a frame rate.
fn to_time_code_standard(frame_rate: f64) -> String {
    if (frame_rate - 29.97).abs() < 0.01 {
        "30drop".to_string()
    } else if (frame_rate - 59.94).abs() < 0.01 {
        "60drop".to_string()
    } else if frame_rate.is_finite() {
        format!("{}", frame_rate.round() as i64)
    } else {
        "24".to_string()
    }
}

/// Read an `hh:mm:ss:ff` cue into milliseconds, like the C# four-part decoder.
fn decode_cue(cue: &str, frame_rate: f64) -> Option<f64> {
    let parts: Vec<&str> = cue.split(':').filter(|part| !part.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    if parts.iter().all(|part| *part == "--") || parts.iter().all(|part| *part == "-") {
        return Some(core::TimeCode::MAX_TIME);
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
        return None;
    }
    let frame_ms = frames_to_milliseconds_max_999_at(frames as f64, frame_rate);
    let total = (hours as f64) * 3_600_000.0
        + (minutes as f64) * 60_000.0
        + (seconds as f64) * 1_000.0
        + frame_ms;
    if total.is_finite() && (0.0..=core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// Render a time as the C# `ToHHMMSSFF` string at the fixed writer rate.
fn to_hhmmssff(total_ms: f64) -> String {
    let clamped = if total_ms.is_finite() && total_ms > 0.0 {
        total_ms.min(core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
    } else {
        0.0
    };
    let total = clamped.trunc() as i64;
    let hours = total / 3_600_000;
    let remainder = total % 3_600_000;
    let mut minutes = remainder / 60_000;
    let remainder = remainder % 60_000;
    let mut seconds = remainder / 1_000;
    let millisecond_part = remainder % 1_000;
    let mut frames = (millisecond_part as f64 * DEFAULT_FRAME_RATE / 1_000.0).round() as i64;
    if frames as f64 >= DEFAULT_FRAME_RATE - 0.001 {
        frames = 0;
        seconds += 1;
        if seconds >= 60 {
            seconds = 0;
            minutes += 1;
            if minutes >= 60 {
                minutes = 0;
            }
        }
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// The C# `ApplyStyle` subset for a row or inline span.
fn apply_style(node: &XmlNode, text: &str) -> String {
    if text.is_empty() {
        return text.to_string();
    }
    let mut result = text.to_string();
    if node.attr("italic").is_some_and(|value| value == "true") {
        result = format!("<i>{result}</i>");
    }
    if let Some(color) = node.attr("foreground_color")
        && !color.is_empty()
        && color != "white"
    {
        result = format!("<font color=\"{color}\">{result}</font>");
    }
    result
}

/// The C# `GetRowText` walk: inline spans keep their own bold/colour style.
fn get_row_text(row: &XmlNode) -> String {
    let Some(text_node) = row.elem("Text") else {
        return row.inner_text();
    };
    let mut result = String::new();
    if let XmlNode::Element { children, .. } = text_node {
        for child in children {
            match child {
                XmlNode::Element { .. } => {
                    result.push_str(&apply_style(child, &child.inner_text()))
                }
                XmlNode::Text(text) => result.push_str(text),
            }
        }
    }
    apply_style(row, &result)
}

/// The C# `GetAssAlignment` for a `VisualAttributes` node.
fn get_ass_alignment(node: Option<&XmlNode>) -> Option<String> {
    let node = node?;
    let vertical = node.attr("vertical_align");
    let justification = node.attr("row_justification");
    let row = match vertical.as_deref() {
        Some("top") => 7,
        Some("center") => 4,
        _ => 1,
    };
    let column = match justification.as_deref() {
        Some("left") => 0,
        Some("right") => 2,
        _ => 1,
    };
    let an = row + column;
    (an != 2).then(|| format!("{{\\an{an}}}"))
}

fn escape_xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

impl SubtitleFormat for EZTSubtitlesProject {
    fn extension(&self) -> &str {
        "eztxml"
    }

    fn name(&self) -> &str {
        "EZT XML"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".eztxml")
            && !file_name.to_ascii_lowercase().ends_with(".xml")
        {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        self.load_subtitle(&mut subtitle, lines, file_name).is_ok()
            && !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let document = lines.join("\n");
        if !document.contains("<EZTSubtitlesProject") {
            return Ok(());
        }
        let root = parse_xml(&document).ok_or_else(|| {
            FormatError::LoadFailed("the EZT XML document is not well formed".to_string())
        })?;
        if root.name() != Some("EZTSubtitlesProject") {
            return Ok(());
        }
        let Some(subtitles) = root.elem("Subtitles") else {
            return Ok(());
        };

        let mut time_code_node = Vec::new();
        root.collect_descendants("TimeCodeStandard", &mut time_code_node);
        let mut frame_rate = time_code_node
            .first()
            .and_then(|node| try_parse_time_code_standard(&node.inner_text()));
        if frame_rate.is_none() {
            let mut frame_rate_node = Vec::new();
            root.collect_descendants("VideoFrameRate", &mut frame_rate_node);
            frame_rate = frame_rate_node
                .first()
                .and_then(|node| try_parse_time_code_standard(&node.inner_text()));
        }
        let frame_rate = frame_rate.unwrap_or(DEFAULT_FRAME_RATE);

        let mut error_count = 0usize;
        for node in subtitles.elems("Subtitle") {
            if subtitle.paragraphs.len() >= MAX_CUES {
                break;
            }
            let (Some(in_cue), Some(out_cue)) = (node.attr("incue"), node.attr("outcue")) else {
                error_count += 1;
                continue;
            };
            let Some(rows) = node.elem("Rows") else {
                error_count += 1;
                continue;
            };
            let mut text = String::new();
            for row in rows.elems("Row") {
                text.push_str(&get_row_text(row));
                text.push('\n');
            }
            let text = text.trim_end().to_string();
            let alignment = get_ass_alignment(node.elem("VisualAttributes"));
            let full_text = match alignment {
                Some(alignment) if !text.is_empty() => format!("{alignment}{text}"),
                _ => text,
            };
            let start = if in_cue.starts_with('-') {
                0.0
            } else {
                decode_cue(&in_cue, frame_rate).ok_or_else(|| {
                    FormatError::LoadFailed(format!("invalid EZT in cue: {in_cue:?}"))
                })?
            };
            let end = if out_cue.starts_with('-') {
                0.0
            } else {
                decode_cue(&out_cue, frame_rate).ok_or_else(|| {
                    FormatError::LoadFailed(format!("invalid EZT out cue: {out_cue:?}"))
                })?
            };
            let number = subtitle.paragraphs.len() as i32 + 1;
            subtitle.paragraphs.push(Paragraph::new(
                number,
                full_text,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }
        let _ = error_count;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        for paragraph in &subtitle.paragraphs {
            if !paragraph.start_time.total_milliseconds.is_finite()
                || !paragraph.end_time.total_milliseconds.is_finite()
                || paragraph.start_time.total_milliseconds < 0.0
                || paragraph.end_time.total_milliseconds < 0.0
            {
                return Err(FormatError::SerializeFailed(
                    "EZT XML time codes must be finite and non-negative".to_string(),
                ));
            }
        }
        let frame_rate = DEFAULT_FRAME_RATE;
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        out.push_str("<EZTSubtitlesProject version=\"1.3\">\n");
        out.push_str("  <ProjectConfiguration>\n");
        out.push_str("    <SubtitlesType>open</SubtitlesType>\n");
        out.push_str("    <SubtitlesMode>native</SubtitlesMode>\n");
        out.push_str("    <DvdSystem>None</DvdSystem>\n");
        out.push_str("    <VideoFormat>HD1080</VideoFormat>\n");
        out.push_str(&format!(
            "    <VideoFrameRate>{frame_rate} fps</VideoFrameRate>\n"
        ));
        out.push_str("    <AspectRatio>16x9</AspectRatio>\n");
        out.push_str("    <Letterbox>none</Letterbox>\n");
        out.push_str(&format!(
            "    <TimeCodeStandard>{}</TimeCodeStandard>\n",
            to_time_code_standard(frame_rate)
        ));
        out.push_str("    <SafeArea units=\"pixels\" left_edge=\"192\" center=\"960\" right_edge=\"1728\" top_edge=\"108\" bottom_edge=\"1007\" spacing_type=\"row_interval\" spacing=\"-8\" sa_override=\"true\" max_chars=\"42\" max_chars_vertical=\"36\" max_chars_count_halfwidth_as_half=\"false\">\n");
        out.push_str("      <BottomAlign type=\"above_bottom\" base_line=\"810\"/>\n");
        out.push_str("      <ClosedCaptions double_control_codes=\"true\" interleave_23_976_CC_data=\"false\" blank_between_popons=\"2\" use_extended_char_set=\"true\"/>\n");
        out.push_str("    </SafeArea>\n");
        out.push_str("    <Fonts number_of_fonts=\"2\">\n");
        out.push_str("      <Font1 name=\"Arial\" height=\"25\" metric_language=\"\" metric=\"\" bold=\"false\" spacing=\"0\" scalex=\"100\" rtl=\"false\" asian_font_name=\"\"/>\n");
        out.push_str("      <Font2 name=\"Arial Unicode MS\" height=\"54\" metric_language=\"\" metric=\"\" bold=\"false\" spacing=\"0\" scalex=\"100\" rtl=\"false\" asian_font_name=\"\"/>\n");
        out.push_str("    </Fonts>\n");
        out.push_str("  </ProjectConfiguration>\n");
        out.push_str(&format!(
            "  <Subtitles count=\"{}\">\n",
            subtitle.paragraphs.len()
        ));
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = index + 1;
            out.push_str(&format!(
                "    <Subtitle id=\"sub{number}\" number=\"{number}\" incue=\"{}\" outcue=\"{}\">\n",
                to_hhmmssff(paragraph.start_time.total_milliseconds),
                to_hhmmssff(paragraph.end_time.total_milliseconds)
            ));
            out.push_str("      <Rows>\n");
            let plain = remove_ssa_tags(&strip_html_tags(&paragraph.text), false, false);
            for line in split_lines(&plain) {
                out.push_str("        <Row><Text>");
                out.push_str(&escape_xml_text(&line));
                out.push_str("</Text></Row>\n");
            }
            out.push_str("      </Rows>\n");
            out.push_str("    </Subtitle>\n");
        }
        out.push_str("  </Subtitles>\n");
        out.push_str("</EZTSubtitlesProject>");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Bounded raw-DEFLATE decoder (no compression dependency).
// ---------------------------------------------------------------------------

mod inflate {
    const LENGTH_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LENGTH_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DISTANCE_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DISTANCE_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CODE_LENGTH_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    const MAX_BLOCKS: usize = 100_000;

    struct Bits<'a> {
        data: &'a [u8],
        byte: usize,
        bit: u8,
    }

    impl<'a> Bits<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self {
                data,
                byte: 0,
                bit: 0,
            }
        }

        fn read(&mut self, count: u8) -> Option<u32> {
            let mut value = 0u32;
            for index in 0..count {
                let byte = *self.data.get(self.byte)?;
                value |= (u32::from((byte >> self.bit) & 1)) << index;
                self.bit += 1;
                if self.bit == 8 {
                    self.bit = 0;
                    self.byte += 1;
                }
            }
            Some(value)
        }

        fn align_to_byte(&mut self) {
            if self.bit != 0 {
                self.bit = 0;
                self.byte += 1;
            }
        }
    }

    struct Huffman {
        // Indexed by code length minus one.
        table: Vec<Vec<(u32, u16)>>,
    }

    impl Huffman {
        fn new(lengths: &[u8]) -> Option<Self> {
            let max = lengths.iter().copied().max().unwrap_or(0) as usize;
            if max > 15 {
                return None;
            }
            if max == 0 {
                return Some(Self { table: Vec::new() });
            }
            let mut counts = [0u32; 16];
            for &length in lengths {
                if length > 0 {
                    counts[length as usize] += 1;
                }
            }
            let mut left = 1i64;
            for count in counts.iter().skip(1).copied() {
                left = (left << 1) - i64::from(count);
                if left < 0 {
                    return None;
                }
            }
            let mut next_code = [0u32; 16];
            let mut code = 0u32;
            for bits in 1..=15 {
                code = (code + counts[bits - 1]) << 1;
                next_code[bits] = code;
            }
            let mut table = vec![Vec::new(); max];
            for (symbol, &length) in lengths.iter().enumerate() {
                if length == 0 {
                    continue;
                }
                let assigned = next_code[length as usize];
                next_code[length as usize] += 1;
                if assigned >= (1u32 << length) {
                    return None;
                }
                table[length as usize - 1].push((assigned, symbol as u16));
            }
            Some(Self { table })
        }

        fn decode(&self, bits: &mut Bits<'_>) -> Option<u16> {
            let mut code = 0u32;
            for length in 1..=self.table.len() {
                code = (code << 1) | bits.read(1)?;
                for &(candidate, symbol) in &self.table[length - 1] {
                    if candidate == code {
                        return Some(symbol);
                    }
                }
            }
            None
        }
    }

    fn fixed_tables() -> Option<(Huffman, Huffman)> {
        let mut lit_lengths = [0u8; 288];
        for (symbol, length) in lit_lengths.iter_mut().enumerate() {
            *length = match symbol {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }
        let distance_lengths = [5u8; 30];
        Some((
            Huffman::new(&lit_lengths)?,
            Huffman::new(&distance_lengths)?,
        ))
    }

    fn read_lengths(
        bits: &mut Bits<'_>,
        count: usize,
        code_length_huffman: &Huffman,
    ) -> Option<Vec<u8>> {
        let mut lengths = Vec::with_capacity(count);
        while lengths.len() < count {
            let symbol = code_length_huffman.decode(bits)?;
            match symbol {
                0..=15 => lengths.push(symbol as u8),
                16 => {
                    let previous = *lengths.last()?;
                    let repeat = bits.read(2)? as usize + 3;
                    let next = lengths.len().checked_add(repeat)?;
                    if next > count {
                        return None;
                    }
                    lengths.resize(next, previous);
                }
                17 => {
                    let repeat = bits.read(3)? as usize + 3;
                    let next = lengths.len().checked_add(repeat)?;
                    if next > count {
                        return None;
                    }
                    lengths.resize(next, 0);
                }
                18 => {
                    let repeat = bits.read(7)? as usize + 11;
                    let next = lengths.len().checked_add(repeat)?;
                    if next > count {
                        return None;
                    }
                    lengths.resize(next, 0);
                }
                _ => return None,
            }
        }
        Some(lengths)
    }

    fn dynamic_tables(bits: &mut Bits<'_>) -> Option<(Huffman, Huffman)> {
        let literal_count = bits.read(5)? as usize + 257;
        let distance_count = bits.read(5)? as usize + 1;
        let code_length_count = bits.read(4)? as usize + 4;
        if literal_count > 286 || distance_count > 32 || code_length_count > 19 {
            return None;
        }
        let mut code_lengths = [0u8; 19];
        for &position in CODE_LENGTH_ORDER.iter().take(code_length_count) {
            code_lengths[position] = bits.read(3)? as u8;
        }
        let code_length_huffman = Huffman::new(&code_lengths)?;
        let lengths = read_lengths(
            bits,
            literal_count.checked_add(distance_count)?,
            &code_length_huffman,
        )?;
        let (literal_lengths, distance_lengths) = lengths.split_at(literal_count);
        Some((
            Huffman::new(literal_lengths)?,
            Huffman::new(distance_lengths)?,
        ))
    }

    /// Decode a raw DEFLATE stream with a hard output cap.
    pub(super) fn inflate_raw(data: &[u8], limit: usize) -> Option<Vec<u8>> {
        let mut bits = Bits::new(data);
        let mut output = Vec::new();
        let mut blocks = 0usize;
        loop {
            blocks += 1;
            if blocks > MAX_BLOCKS {
                return None;
            }
            let is_final = bits.read(1)? == 1;
            let block_type = bits.read(2)?;
            match block_type {
                0 => {
                    bits.align_to_byte();
                    let length = bits.read(16)? as usize;
                    let inverse = bits.read(16)? as usize;
                    if (length ^ 0xFFFF) != inverse {
                        return None;
                    }
                    if output.len().checked_add(length)? > limit {
                        return None;
                    }
                    for _ in 0..length {
                        output.push(bits.read(8)? as u8);
                    }
                }
                1 | 2 => {
                    let (literal, distance) = if block_type == 1 {
                        fixed_tables()?
                    } else {
                        dynamic_tables(&mut bits)?
                    };
                    loop {
                        let symbol = literal.decode(&mut bits)? as usize;
                        if symbol == 256 {
                            break;
                        }
                        if symbol < 256 {
                            if output.len() >= limit {
                                return None;
                            }
                            output.push(symbol as u8);
                            continue;
                        }
                        if symbol > 285 {
                            return None;
                        }
                        let length_index = symbol - 257;
                        let length = LENGTH_BASE[length_index]
                            + bits.read(LENGTH_EXTRA[length_index])? as usize;
                        let distance_symbol = distance.decode(&mut bits)? as usize;
                        if distance_symbol >= DISTANCE_BASE.len() {
                            return None;
                        }
                        let distance = DISTANCE_BASE[distance_symbol]
                            + bits.read(DISTANCE_EXTRA[distance_symbol])? as usize;
                        if distance == 0 || distance > output.len() {
                            return None;
                        }
                        if output.len().checked_add(length)? > limit {
                            return None;
                        }
                        for _ in 0..length {
                            let byte = output[output.len() - distance];
                            output.push(byte);
                        }
                    }
                }
                _ => return None,
            }
            if is_final {
                break;
            }
        }
        Some(output)
    }
}

// ---------------------------------------------------------------------------
// EZT binary record walk.
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Record {
    start_ms: f64,
    start_frames: f64,
    end_ms: f64,
    end_frames: f64,
    vertical_align: u8,
    justification: u8,
    rows: Vec<String>,
}

fn byte_at(data: &[u8], position: usize) -> u8 {
    data.get(position).copied().unwrap_or(0)
}

fn i16_at(data: &[u8], position: usize) -> Option<i16> {
    let bytes = data.get(position..position.checked_add(2)?)?;
    Some(i16::from_le_bytes([bytes[0], bytes[1]]))
}

fn i32_at(data: &[u8], position: usize) -> Option<i32> {
    let bytes = data.get(position..position.checked_add(4)?)?;
    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn is_ezt_zlib(bytes: &[u8]) -> bool {
    bytes.len() >= 6
        && bytes[0] == b'E'
        && bytes[1] == b'Z'
        && bytes[2] == b'T'
        && bytes[3] == b'Z'
        && bytes[4] == 0x78
}

fn decompress_ezt(bytes: &[u8]) -> Result<Vec<u8>, FormatError> {
    if !is_ezt_zlib(bytes) {
        return Err(FormatError::LoadFailed(
            "not an EZTZ zlib stream".to_string(),
        ));
    }
    // C# skips the four magic bytes and the two zlib header bytes before
    // handing the raw stream to DeflateStream.
    inflate::inflate_raw(&bytes[6..], MAX_DECOMPRESSED).ok_or_else(|| {
        FormatError::LoadFailed("the EZT zlib stream could not be inflated".to_string())
    })
}

/// Find the next text row: justification + 0x03, an int32 char count, UTF-32LE
/// characters and the char count again. Returns (char-count position, text,
/// position after the trailing count).
fn find_row(data: &[u8], start: usize, end: usize) -> Option<(usize, String, usize)> {
    let mut position = start.max(4);
    while position.checked_add(10)? <= end {
        if byte_at(data, position - 4) != 0
            || byte_at(data, position - 3) != 0
            || byte_at(data, position - 2) > 0x02
            || byte_at(data, position - 1) != 0x03
        {
            position += 1;
            continue;
        }
        let length = i32_at(data, position)?;
        if length <= 0 || length as usize > MAX_ROW_LENGTH {
            position += 1;
            continue;
        }
        let count = length as usize;
        let text_start = position.checked_add(4)?;
        let text_end = text_start.checked_add(count.checked_mul(4)?)?;
        if text_end.checked_add(4)? > end || i32_at(data, text_end)? != length {
            position += 1;
            continue;
        }
        let mut text = String::with_capacity(count);
        let mut valid = true;
        for index in 0..count {
            let code = i32_at(data, text_start.checked_add(index.checked_mul(4)?)?)?;
            if !(0x20..=0x10_FFFF).contains(&code) {
                valid = false;
                break;
            }
            match char::from_u32(code as u32) {
                Some(character) => text.push(character),
                None => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid {
            position += 1;
            continue;
        }
        return Some((position, text, text_end + 4));
    }
    None
}

fn find_record_start(data: &[u8], first_row_length_position: usize) -> Option<usize> {
    let prefix = 2usize + 8 + 19;
    let record_start = first_row_length_position.checked_sub(prefix)?;
    let size_position = record_start.checked_sub(4)?;
    let size = i32_at(data, size_position)?;
    if size < 19 || record_start.checked_add(size as usize)? > data.len() {
        return None;
    }
    Some(size_position)
}

fn is_plausible_record_header(data: &[u8], record_start: usize) -> bool {
    byte_at(data, record_start + 3) < 60
        && byte_at(data, record_start + 4) < 60
        && byte_at(data, record_start + 5) < 60
        && byte_at(data, record_start + 7) < 60
        && byte_at(data, record_start + 8) < 60
        && byte_at(data, record_start + 9) < 60
        && byte_at(data, record_start + 18) <= 8
}

fn find_preceding_records(data: &[u8], mut size_position: usize) -> usize {
    let mut next_number = i16_at(data, size_position + 4).unwrap_or(0);
    let mut iterations = 0usize;
    loop {
        if size_position == 0 || iterations >= MAX_RECORDS {
            break;
        }
        iterations += 1;
        let Some(mut position) = size_position.checked_sub(4 + 19) else {
            break;
        };
        let mut found = false;
        loop {
            if iterations >= MAX_RECORDS {
                break;
            }
            iterations += 1;
            let size = i32_at(data, position).unwrap_or(-1);
            if size >= 19
                && position
                    .checked_add(4)
                    .and_then(|start| start.checked_add(size as usize))
                    == Some(size_position)
                && is_plausible_record_header(data, position + 4)
            {
                let number = i16_at(data, position + 4).unwrap_or(0);
                if number >= 1 && number <= next_number {
                    size_position = position;
                    next_number = number;
                    found = true;
                    break;
                }
            }
            if position == 0 {
                break;
            }
            position -= 1;
        }
        if !found {
            break;
        }
    }
    size_position
}

fn append_run(output: &mut String, text: &str, italic: bool, color: Option<&str>) {
    if text.is_empty() {
        return;
    }
    let mut value = text.to_string();
    if italic {
        value = format!("<i>{value}</i>");
    }
    if let Some(color) = color {
        value = format!("<font color=\"{color}\">{value}</font>");
    }
    output.push_str(&value);
}

/// Format one row with its per-character italic/colour attributes.
fn format_row(
    data: &[u8],
    length_position: usize,
    attributes_position: usize,
    end: usize,
    text: &str,
) -> (String, usize) {
    let length = i32_at(data, length_position).unwrap_or(0);
    if length <= 0 || length > MAX_ROW_LENGTH as i32 {
        return (text.to_string(), attributes_position.saturating_add(1));
    }
    let count = length as usize;
    let Some(attribute_size_value) = i32_at(data, attributes_position) else {
        return (text.to_string(), attributes_position.saturating_add(1));
    };
    if !(5..=64).contains(&attribute_size_value) {
        return (text.to_string(), attributes_position.saturating_add(4));
    }
    let attribute_size = attribute_size_value as usize;
    let attributes_end = attributes_position
        .checked_add(4)
        .and_then(|start| start.checked_add(attribute_size.checked_mul(count)?));
    if attributes_end.is_none_or(|next| next > end) {
        return (text.to_string(), attributes_position.saturating_add(4));
    }

    let text_position = length_position + 4;
    let mut attribute_position = attributes_position + 4;
    let mut output = String::new();
    let mut run = String::new();
    let mut run_italic = false;
    let mut run_color: Option<String> = None;
    for index in 0..count {
        let Some(code) = i32_at(data, text_position + index * 4) else {
            break;
        };
        let Some(character) = char::from_u32(code as u32) else {
            break;
        };
        let italic = byte_at(data, attribute_position) & 0x02 != 0;
        let color = if byte_at(data, attribute_position + 4) == 0x1f {
            None
        } else {
            let rgb = format!(
                "#{:02x}{:02x}{:02x}",
                byte_at(data, attribute_position + 1),
                byte_at(data, attribute_position + 2),
                byte_at(data, attribute_position + 3)
            );
            (rgb != "#ffffff").then_some(rgb)
        };
        if index > 0 && (italic != run_italic || color != run_color) {
            append_run(&mut output, &run, run_italic, run_color.as_deref());
            run.clear();
        }
        run_italic = italic;
        run_color = color;
        run.push(character);
        attribute_position += attribute_size;
    }
    append_run(&mut output, &run, run_italic, run_color.as_deref());
    (output, attribute_position)
}

fn read_records(data: &[u8]) -> Vec<Record> {
    let mut records = Vec::new();
    let Some((first_row, _, _)) = find_row(data, 0, data.len()) else {
        return records;
    };
    let Some(mut position) = find_record_start(data, first_row) else {
        return records;
    };
    position = find_preceding_records(data, position);

    while position
        .checked_add(4)
        .is_some_and(|next| next <= data.len())
        && records.len() < MAX_RECORDS
    {
        let size = i32_at(data, position).unwrap_or(-1);
        if size < 19 {
            break;
        }
        let record_start = position + 4;
        let Some(record_end) = record_start.checked_add(size as usize) else {
            break;
        };
        if record_end > data.len() {
            break;
        }
        let mut record = Record {
            start_frames: f64::from(byte_at(data, record_start + 3)),
            start_ms: f64::from(byte_at(data, record_start + 4)) * 1_000.0
                + f64::from(byte_at(data, record_start + 5)) * 60_000.0
                + f64::from(byte_at(data, record_start + 6)) * 3_600_000.0,
            end_frames: f64::from(byte_at(data, record_start + 7)),
            end_ms: f64::from(byte_at(data, record_start + 8)) * 1_000.0
                + f64::from(byte_at(data, record_start + 9)) * 60_000.0
                + f64::from(byte_at(data, record_start + 10)) * 3_600_000.0,
            vertical_align: byte_at(data, record_start + 17),
            justification: 2,
            rows: Vec::new(),
        };
        let mut cursor = record_start + 19;
        let mut previous_cursor = 0usize;
        while cursor < record_end && cursor != previous_cursor {
            previous_cursor = cursor;
            let Some((row_position, text, next)) = find_row(data, cursor, record_end) else {
                break;
            };
            if record.rows.is_empty() {
                record.justification = byte_at(data, row_position.saturating_sub(2));
            }
            let (formatted, after_attributes) =
                format_row(data, row_position, next, record_end, &text);
            record.rows.push(formatted);
            cursor = if after_attributes > row_position {
                after_attributes
            } else {
                next.saturating_add(1)
            };
        }
        records.push(record);
        position = record_end;
    }
    records
}

fn get_binary_ass_alignment(vertical_align: u8, justification: u8) -> Option<String> {
    let row = match vertical_align {
        2 => 7,
        1 => 4,
        _ => 1,
    };
    let column = justification.min(2) as usize;
    let an = row + column;
    (an != 2).then(|| format!("{{\\an{an}}}"))
}

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value.min(core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
    } else {
        0.0
    }
}

impl BinarySubtitleFormat for EZTitlesBinary {
    fn extension(&self) -> &str {
        "ezt"
    }

    fn name(&self) -> &str {
        "EZTitles binary"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".ezt") {
            return false;
        }
        is_ezt_zlib(bytes)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let data = decompress_ezt(bytes)?;
        let records = read_records(&data);
        let max_frame = records
            .iter()
            .map(|record| record.start_frames.max(record.end_frames))
            .fold(0.0, f64::max);
        let mut frame_rate = DEFAULT_FRAME_RATE;
        if max_frame >= 30.0 {
            frame_rate = 60.0;
        } else if max_frame >= 25.0 {
            frame_rate = 29.97;
        } else if max_frame == 24.0 && frame_rate < 25.0 {
            frame_rate = 25.0;
        }
        for (index, record) in records.into_iter().enumerate() {
            if subtitle.paragraphs.len() >= MAX_CUES {
                break;
            }
            let text = record.rows.join("\n");
            let text = text.trim().to_string();
            let full_text =
                match get_binary_ass_alignment(record.vertical_align, record.justification) {
                    Some(alignment) if !text.is_empty() => format!("{alignment}{text}"),
                    _ => text,
                };
            let start = finite_or_zero(
                record.start_ms + frames_to_milliseconds_at(record.start_frames, frame_rate),
            );
            let end = finite_or_zero(
                record.end_ms + frames_to_milliseconds_at(record.end_frames, frame_rate),
            );
            let number = index as i32 + 1;
            let mut paragraph =
                Paragraph::new(number, full_text, TimeCode::new(start), TimeCode::new(end));
            // The binary format carries no paragraph id, so derive one from the
            // sequence number to keep loading the same file reproducible.
            paragraph.id = core::Guid {
                upper: number as u64,
                lower: 0,
            };
            subtitle.paragraphs.push(paragraph);
        }
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "EZTitles binary is read only; writing is not implemented".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BinaryFormatRegistry, FormatRegistry};

    fn lines(text: &str) -> Vec<String> {
        crate::text::split_lines(text)
    }

    fn xml_sample() -> String {
        r#"<?xml version="1.0"?>
<EZTSubtitlesProject version="1.3">
  <ProjectConfiguration>
    <VideoFrameRate>23.976 fps</VideoFrameRate>
    <TimeCodeStandard>24</TimeCodeStandard>
  </ProjectConfiguration>
  <Subtitles count="1">
    <Subtitle id="sub1" number="1" incue="00:00:01:00" outcue="00:00:03:00">
      <Rows><Row><Text>Hello &amp; goodbye</Text></Row><Row><Text>第二行</Text></Row></Rows>
    </Subtitle>
  </Subtitles>
</EZTSubtitlesProject>"#
            .to_string()
    }

    #[test]
    fn xml_detection_accepts_the_marker_by_extension_and_rejects_others() {
        let format = EZTSubtitlesProject;
        let sample = xml_sample();
        assert!(format.is_mine(&lines(&sample), "clip.eztxml"));
        assert!(format.is_mine(&lines(&sample), "clip.XML"));
        assert!(!format.is_mine(&lines(&sample), "clip.srt"));
        assert!(!format.is_mine(&lines(&sample), ""));
        assert!(!format.is_mine(&lines("<srt>1</srt>"), "clip.eztxml"));
        assert!(!format.is_mine(&lines("garbage"), "clip.eztxml"));
    }

    #[test]
    fn xml_is_registered_after_ogm_and_wins_only_on_its_own_file() {
        let registry = FormatRegistry::all();
        let names: Vec<&str> = registry.iter().map(|format| format.name()).collect();
        let ogm = names
            .iter()
            .position(|name| *name == "OGM Chapters")
            .expect("OGM Chapters is registered");
        let ezt = names
            .iter()
            .position(|name| *name == "EZT XML")
            .expect("EZT XML is registered");
        assert!(
            ezt > ogm,
            "EZT XML must stay after OGM Chapters in the registry"
        );
        let detected = FormatRegistry::detect_best(&lines(&xml_sample()), "clip.eztxml")
            .expect("the EZT XML sample is detected");
        assert_eq!(detected.name(), "EZT XML");
        assert_eq!(detected.extension(), "eztxml");
        let unrelated = FormatRegistry::detect_best(
            &lines("1\n00:00:01,000 --> 00:00:02,000\nhello"),
            "clip.srt",
        )
        .expect("an existing format still claims the SRT");
        assert_eq!(unrelated.name(), "SubRip");
    }

    #[test]
    fn xml_load_reads_rows_entities_and_times() {
        let mut subtitle = Subtitle::empty();
        EZTSubtitlesProject
            .load_subtitle(&mut subtitle, &lines(&xml_sample()), "clip.eztxml")
            .expect("the sample loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let paragraph = &subtitle.paragraphs[0];
        assert_eq!(paragraph.text, "Hello & goodbye\n第二行");
        assert_eq!(paragraph.start_time.total_milliseconds, 1_000.0);
        assert_eq!(paragraph.end_time.total_milliseconds, 3_000.0);
        assert_eq!(paragraph.number, 1);
    }

    #[test]
    fn xml_load_honours_the_declared_drop_frame_time_code_standard() {
        let sample = xml_sample()
            .replace(
                "<TimeCodeStandard>24</TimeCodeStandard>",
                "<TimeCodeStandard>30drop</TimeCodeStandard>",
            )
            .replace("incue=\"00:00:01:00\"", "incue=\"00:00:01:29\"");
        let mut subtitle = Subtitle::empty();
        EZTSubtitlesProject
            .load_subtitle(&mut subtitle, &lines(&sample), "clip.eztxml")
            .expect("the drop-frame sample loads");
        // 29 frames at 29.97 fps = round(29 * 1001/30) = 968 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds,
            1_968.0
        );
    }

    #[test]
    fn xml_load_applies_inline_and_row_styles_and_alignment() {
        let sample = r#"<EZTSubtitlesProject><Subtitles count="1"><Subtitle incue="00:00:01:00" outcue="00:00:02:00">
<VisualAttributes vertical_align="top" row_justification="left"/>
<Rows><Row italic="true" foreground_color="red"><Text>Only <span italic="true" foreground_color="blue">THIS</span> here</Text></Row></Rows>
</Subtitle></Subtitles></EZTSubtitlesProject>"#;
        let mut subtitle = Subtitle::empty();
        EZTSubtitlesProject
            .load_subtitle(&mut subtitle, &lines(sample), "clip.eztxml")
            .expect("the styled sample loads");
        let text = &subtitle.paragraphs[0].text;
        assert!(text.starts_with("{\\an7}"), "text: {text}");
        assert!(
            text.contains("<font color=\"red\"><i>Only <font color=\"blue\"><i>THIS</i></font> here</i></font>"),
            "text: {text}"
        );
    }

    #[test]
    fn xml_load_skips_cues_without_timing_or_rows() {
        let sample = xml_sample().replace(
            "</Subtitles>",
            r#"<Subtitle number="2" incue="00:00:04:00"><Rows><Row><Text>no out cue</Text></Row></Rows></Subtitle>
  </Subtitles>"#,
        );
        let mut subtitle = Subtitle::empty();
        EZTSubtitlesProject
            .load_subtitle(&mut subtitle, &lines(&sample), "clip.eztxml")
            .expect("the valid cue still loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].number, 1);
    }

    #[test]
    fn xml_load_rejects_malformed_xml_and_doctype() {
        let truncated = "<EZTSubtitlesProject><Subtitles count=\"1\">";
        let mut subtitle = Subtitle::empty();
        assert!(
            EZTSubtitlesProject
                .load_subtitle(&mut subtitle, &lines(truncated), "clip.eztxml")
                .is_err()
        );
        assert!(!EZTSubtitlesProject.is_mine(&lines(truncated), "clip.eztxml"));
        let with_dtd =
            "<!DOCTYPE EZTSubtitlesProject [<!ENTITY x \"y\">]>".to_string() + &xml_sample();
        assert!(
            EZTSubtitlesProject
                .load_subtitle(&mut subtitle, &lines(&with_dtd), "clip.eztxml")
                .is_err()
        );
    }

    #[test]
    fn xml_load_tolerates_garbage_without_panicking() {
        for text in [
            "",
            "garbage",
            "<?xml version=\"1.0\"?>",
            "<EZTSubtitlesProject>",
        ] {
            let mut subtitle = Subtitle::empty();
            let _ = EZTSubtitlesProject.load_subtitle(&mut subtitle, &lines(text), "clip.eztxml");
        }
    }

    #[test]
    fn xml_load_rejects_bad_and_overflowing_cue_times() {
        let mut subtitle = Subtitle::empty();
        for bad in ["bad", "00:00:01", "999999999999999999:00:00:00"] {
            let sample = xml_sample().replace("incue=\"00:00:01:00\"", &format!("incue=\"{bad}\""));
            assert!(
                EZTSubtitlesProject
                    .load_subtitle(&mut subtitle, &lines(&sample), "clip.eztxml")
                    .is_err(),
                "cue {bad} must be refused"
            );
        }
        let dashes = xml_sample().replace("incue=\"00:00:01:00\"", "incue=\"--:--:--:--\"");
        EZTSubtitlesProject
            .load_subtitle(&mut subtitle, &lines(&dashes), "clip.eztxml")
            .expect("a dashes cue is legal");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 0.0);
    }

    #[test]
    fn xml_write_emits_the_template_and_strips_markup_from_cues() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Hello <b>world</b>\nsecond",
            TimeCode::new(1_001.0),
            TimeCode::new(2_002.0),
        )]);
        let text = EZTSubtitlesProject
            .to_text(&subtitle, "ignored".to_string())
            .expect("the subtitle writes");
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        assert!(text.contains("<EZTSubtitlesProject version=\"1.3\">"));
        assert!(text.contains("<Subtitles count=\"1\">"));
        assert!(text.contains("incue=\"00:00:01:00\""));
        assert!(text.contains("outcue=\"00:00:02:00\""));
        assert!(text.contains("<Row><Text>Hello world</Text></Row>"));
        assert!(text.contains("<Row><Text>second</Text></Row>"));
        assert!(text.contains("<TimeCodeStandard>24</TimeCodeStandard>"));
        assert!(text.contains("<VideoFrameRate>23.976 fps</VideoFrameRate>"));
        assert!(!text.contains('<') || text.contains("<Row>"));
    }

    #[test]
    fn xml_empty_subtitle_writes_zero_cues() {
        let text = EZTSubtitlesProject
            .to_text(&Subtitle::empty(), "title".to_string())
            .expect("an empty subtitle writes");
        assert!(text.contains("<Subtitles count=\"0\">"));
        assert!(!text.contains("<Subtitle id="));
    }

    #[test]
    fn xml_write_then_load_round_trips_the_cue() {
        let original = Subtitle::new(vec![Paragraph::new(
            1,
            "Hello & goodbye\nsecond",
            TimeCode::new(1_001.0),
            TimeCode::new(3_003.0),
        )]);
        let text = EZTSubtitlesProject
            .to_text(&original, "title".to_string())
            .expect("the subtitle writes");
        let mut loaded = Subtitle::empty();
        EZTSubtitlesProject
            .load_subtitle(&mut loaded, &lines(&text), "round.eztxml")
            .expect("the written document loads");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello & goodbye\nsecond");
        assert!((loaded.paragraphs[0].start_time.total_milliseconds - 1_001.0).abs() <= 50.0);
        assert!((loaded.paragraphs[0].end_time.total_milliseconds - 3_003.0).abs() <= 50.0);
    }

    #[test]
    fn xml_write_rejects_non_finite_and_negative_times() {
        for time in [f64::NAN, f64::INFINITY, -1.0] {
            let subtitle = Subtitle::new(vec![Paragraph::new(
                1,
                "x",
                TimeCode::new(time),
                TimeCode::new(2_000.0),
            )]);
            assert!(matches!(
                EZTSubtitlesProject.to_text(&subtitle, "title".to_string()),
                Err(FormatError::SerializeFailed(_))
            ));
        }
    }

    struct TestRow {
        chars: Vec<char>,
        italic: bool,
        color: Option<[u8; 3]>,
    }

    fn make_record(
        number: i16,
        start: [u8; 4],
        end: [u8; 4],
        vertical_align: u8,
        justification: u8,
        rows: &[TestRow],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&number.to_le_bytes());
        body.push(0);
        body.extend_from_slice(&start);
        body.extend_from_slice(&end);
        body.extend_from_slice(&[0, 0, 0, 0, 0, 0, vertical_align]);
        body.push(rows.len() as u8);
        for row in rows {
            body.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
            body.push(justification);
            body.push(0x03);
            let count = row.chars.len() as i32;
            body.extend_from_slice(&count.to_le_bytes());
            for character in &row.chars {
                body.extend_from_slice(&(*character as u32).to_le_bytes());
            }
            body.extend_from_slice(&count.to_le_bytes());
            body.extend_from_slice(&5i32.to_le_bytes());
            for _ in &row.chars {
                let flags = if row.italic { 0x02 } else { 0x00 };
                match row.color {
                    Some([red, green, blue]) => {
                        body.extend_from_slice(&[flags, red, green, blue, 0x00]);
                    }
                    None => body.extend_from_slice(&[flags, 0, 0, 0, 0x1f]),
                }
            }
        }
        let mut record = (body.len() as i32).to_le_bytes().to_vec();
        record.extend_from_slice(&body);
        record
    }

    fn wrap_stored(raw: &[u8]) -> Vec<u8> {
        assert!(raw.len() <= u16::MAX as usize);
        let length = raw.len() as u16;
        let mut bytes = b"EZTZ".to_vec();
        bytes.extend_from_slice(&[0x78, 0x01, 0x01]);
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&(!length).to_le_bytes());
        bytes.extend_from_slice(raw);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    fn plain_row(text: &str) -> TestRow {
        TestRow {
            chars: text.chars().collect(),
            italic: false,
            color: None,
        }
    }

    fn sample_binary() -> Vec<u8> {
        wrap_stored(&make_record(
            1,
            [0, 1, 0, 0],
            [0, 3, 0, 0],
            0,
            1,
            &[plain_row("Hi")],
        ))
    }

    #[test]
    fn binary_detection_checks_magic_and_extension() {
        let format = EZTitlesBinary;
        let bytes = sample_binary();
        assert!(format.is_mine_bytes(&bytes, "clip.ezt"));
        assert!(format.is_mine_bytes(&bytes, "CLIP.EZT"));
        assert!(!format.is_mine_bytes(&bytes, "clip.xml"));
        assert!(!format.is_mine_bytes(b"EZTZ\x78", "clip.ezt"));
        assert!(!format.is_mine_bytes(&bytes[1..], "clip.ezt"));
        let detected = BinaryFormatRegistry::detect_best(&bytes, "clip.ezt")
            .expect("the generated file is detected");
        assert_eq!(detected.name(), "EZTitles binary");
        assert_eq!(detected.extension(), "ezt");
        let writer = BinaryFormatRegistry::all()
            .into_iter()
            .find(|format| format.extension() == "ezt")
            .expect("the binary writer is registered");
        assert_eq!(writer.name(), "EZTitles binary");
    }

    #[test]
    fn binary_load_reads_text_and_times() {
        let mut subtitle = Subtitle::empty();
        EZTitlesBinary
            .load_subtitle_bytes(&mut subtitle, &sample_binary(), "clip.ezt")
            .expect("the sample loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let paragraph = &subtitle.paragraphs[0];
        assert_eq!(paragraph.text, "Hi");
        assert_eq!(paragraph.start_time.total_milliseconds, 1_000.0);
        assert_eq!(paragraph.end_time.total_milliseconds, 3_000.0);
        assert_eq!(paragraph.number, 1);
    }

    #[test]
    fn binary_load_applies_alignment_and_character_attributes() {
        let raw = make_record(
            1,
            [0, 1, 0, 0],
            [0, 2, 0, 0],
            2,
            0,
            &[TestRow {
                chars: vec!['A'],
                italic: true,
                color: Some([0xff, 0x00, 0x00]),
            }],
        );
        let mut subtitle = Subtitle::empty();
        EZTitlesBinary
            .load_subtitle_bytes(&mut subtitle, &wrap_stored(&raw), "clip.ezt")
            .expect("the styled sample loads");
        assert_eq!(
            subtitle.paragraphs[0].text,
            "{\\an7}<font color=\"#ff0000\"><i>A</i></font>"
        );
    }

    #[test]
    fn binary_load_joins_multiple_rows_and_uses_the_max_frame_rate() {
        let raw = make_record(
            1,
            [30, 1, 0, 0],
            [0, 3, 0, 0],
            0,
            1,
            &[plain_row("one"), plain_row("two")],
        );
        let mut subtitle = Subtitle::empty();
        EZTitlesBinary
            .load_subtitle_bytes(&mut subtitle, &wrap_stored(&raw), "clip.ezt")
            .expect("the sample loads");
        assert_eq!(subtitle.paragraphs[0].text, "one\ntwo");
        // 30 frames at 60 fps = 500 ms, so 1 s + 500 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds,
            1_500.0
        );
    }

    #[test]
    fn binary_load_tolerates_broken_zlib_and_truncated_records() {
        let mut subtitle = Subtitle::empty();
        for bytes in [
            b"EZTZ\x78\x01\x01\x02\x00\xfd\xff".to_vec(),
            b"EZTZ\x78\x01\x03\x00\x00\x00".to_vec(),
            sample_binary()[..12].to_vec(),
        ] {
            let _ = EZTitlesBinary.load_subtitle_bytes(&mut subtitle, &bytes, "clip.ezt");
            assert!(subtitle.paragraphs.is_empty());
        }
    }

    #[test]
    fn binary_load_tolerates_garbage_without_panicking() {
        let garbage: [&[u8]; 4] = [b"", b"garbage", &[0u8; 32], b"EZTZ\x78\x01\x01"];
        let mut subtitle = Subtitle::empty();
        for bytes in garbage {
            let _ = EZTitlesBinary.load_subtitle_bytes(&mut subtitle, bytes, "clip.ezt");
            assert!(subtitle.paragraphs.is_empty());
        }
    }

    #[test]
    fn binary_write_is_read_only() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Hi",
            TimeCode::new(1_000.0),
            TimeCode::new(2_000.0),
        )]);
        assert!(matches!(
            EZTitlesBinary.to_bytes(&subtitle),
            Err(FormatError::SerializeFailed(_))
        ));
        assert!(!subtitle.paragraphs.is_empty());
    }

    #[test]
    fn binary_generated_file_round_trips_through_the_test_writer() {
        let raw = make_record(
            1,
            [12, 0, 0, 0],
            [24, 2, 0, 0],
            1,
            1,
            &[plain_row("hello"), plain_row("world")],
        );
        let first = wrap_stored(&raw);
        let second = wrap_stored(&raw);
        let mut left = Subtitle::empty();
        let mut right = Subtitle::empty();
        EZTitlesBinary
            .load_subtitle_bytes(&mut left, &first, "a.ezt")
            .expect("the first file loads");
        EZTitlesBinary
            .load_subtitle_bytes(&mut right, &second, "b.ezt")
            .expect("the re-encoded file loads");
        assert_eq!(left.paragraphs, right.paragraphs);
        assert_eq!(left.paragraphs[0].text, "{\\an5}hello\nworld");
    }
}
