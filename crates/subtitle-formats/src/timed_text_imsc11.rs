//! Timed Text IMSC 1.1 (`.xml`) reader and writer.
//!
//! The C# reference is `SubtitleFormats/TimedTextImsc11.cs`. IMSC 1.1 is a
//! TTML 1.0 document carrying the `profile/imsc1` marker, so it is distinct
//! from [`crate::ttml`] (generic TTML 1.0) and from
//! [`crate::timed_text_drafts`] (the 2006 drafts). The reader walks the TTML
//! paragraphs, maps each `region` to the C# style markers, and keeps the
//! region name on the paragraph; the writer emits the C# IMSC 1.1 template
//! with its styling and layout regions.
//!
//! # Compatibility notes
//!
//! - The C# writer reads the current frame rate from the application settings
//!   and auto-detects the language with an online service. This port has
//!   neither: it writes the crate's [`DEFAULT_FRAME_RATE`] (23.976, declared
//!   as 24 with a `1000 1001` multiplier) and keeps the `xml:lang` of the
//!   document it loaded, falling back to `en`.
//! - The C# `ToText` assigns the generated document back to
//!   `subtitle.Header` as a side effect. [`SubtitleFormat::to_text`] takes an
//!   immutable subtitle, so this port does not.
//! - The C# writer parses the paragraph text as XML and converts `<i>` and
//!   `<br>` elements, dropping any other tag it recognises while keeping the
//!   words. This port converts the same two tags and escapes every other
//!   `<`/`>` as literal text, which keeps stray markup visible instead of
//!   silently deleting it; a literal `5 < 6` survives instead of triggering
//!   the C# fallback path.
//! - The C# `ApplyHeaderProperties` copies root attributes, the body
//!   `style`/`region` attributes and the head `style`/`region` nodes from the
//!   loaded document into the generated one, namespace-aware. This port does
//!   the same by copying attribute values and the raw `<style>`/`<region>`
//!   tags of the loaded document: a tag whose `xml:id` matches one in the
//!   template replaces it, an unknown id is appended (bounded by
//!   [`MAX_COPIED_HEAD_NODES`]).
//! - The C# region-to-ASS snapping reads every region node the head index
//!   knows. This port indexes the `<style>` and `<region>` tags it finds in
//!   the document (bounded, below) and applies the same name map and the same
//!   screen-thirds snapping for regions without a known name.
//! - The C# `RemoveNativeFormatting` (bouten/ruby tag removal) belongs to the
//!   Japanese profile; this handler refuses those documents in detection
//!   (they belong to [`crate::netflix_tt`]'s Japanese handler), so the port
//!   does not carry that cleanup.
//! - The C# `Lrc`-style exclusion of `UnknownSubtitle33/36` has no Rust
//!   counterpart because those formats are not registered here.
//! - Bounds for hostile input: the joined document must not exceed
//!   [`MAX_DOCUMENT_BYTES`], tag scanning is capped at [`MAX_TAGS`] tags,
//!   paragraph-text nesting at [`MAX_DEPTH`] spans, and parsed times must
//!   stay inside [`TimeCode::MAX_SUPPORTED_TOTAL_MILLIS`]. The TTML paragraph
//!   scan itself is [`crate::ttml`]'s bounded scan.
//!
//! [`SubtitleFormat::to_text`]: crate::SubtitleFormat::to_text
//! [`DEFAULT_FRAME_RATE`]: crate::text::DEFAULT_FRAME_RATE

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, decode_html_entities, optimal_display_milliseconds,
    remove_ssa_tags,
};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The TTML namespace every IMSC 1.1 document carries.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The profile marker that separates IMSC 1.1 from generic TTML 1.0.
const PROFILE_MARKER: &str = "profile/imsc1";
/// The marker of the Japanese Netflix profile, which has its own handler.
const JAPANESE_MARKER: &str = "bouten-";
/// The marker of the IMSC Rosetta profile, which this handler must not claim.
const ROSETTA_MARKER: &str = "<rosetta:format>imsc-rosetta</rosetta:format>";
/// The largest document this parser accepts.
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// The largest number of tags the head/body scans visit.
const MAX_TAGS: usize = 100_000;
/// The deepest nested `<span>` the paragraph builder accepts.
const MAX_DEPTH: usize = 32;
/// The largest number of `<style>`/`<region>` nodes copied from a loaded
/// document back into a generated one.
const MAX_COPIED_HEAD_NODES: usize = 200;
/// The largest number of paragraphs a writer emits in one document.
const MAX_PARAGRAPHS: usize = 100_000;

/// The C# `GetXmlStructure` template, with the single quotes of the C#
/// string already converted to double quotes.
const XML_STRUCTURE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<tt xml:lang=\"en\" xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" xmlns:ittp=\"http://www.w3.org/ns/ttml/profile/imsc1#parameter\" xmlns:itts=\"http://www.w3.org/ns/ttml/profile/imsc1#styling\" ttp:profile=\"http://www.w3.org/ns/ttml/profile/imsc1.1/text\" ttp:contentProfiles=\"http://www.w3.org/ns/ttml/profile/imsc1.1/text\" ttp:frameRate=\"[frameRate]\" ttp:frameRateMultiplier=\"[frameRateMultiplier]\" ttp:timeBase=\"media\">\n\
  <head>\n\
    <metadata>\n\
      <ttm:title>[title]</ttm:title>\n\
    </metadata>\n\
    <styling>\n\
      <style xml:id=\"style.center\" tts:color=\"#ffffff\" tts:opacity=\"1\" tts:fontSize=\"100%\" tts:fontFamily=\"default\" tts:textAlign=\"center\"/>\n\
      <style xml:id=\"italic\" tts:fontStyle=\"italic\" tts:shear=\"16.6667%\" tts:opacity=\"1\" tts:fontSize=\"100%\"/>\n\
    </styling>\n\
    <layout>\n\
      <region xml:id=\"region.topLeft\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n\
      <region xml:id=\"region.topCenter\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n\
      <region xml:id=\"region.topRight\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n\
      <region xml:id=\"region.centerLeft\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n\
      <region xml:id=\"region.centerCenter\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n\
      <region xml:id=\"region.centerRight\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n\
      <region xml:id=\"region.bottomLeft\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n\
      <region xml:id=\"region.bottomCenter\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n\
      <region xml:id=\"region.bottomRight\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n\
    </layout>\n\
  </head>\n\
  <body>\n\
    <div xml:id=\"d0\" style=\"style.center\">\n\
    </div>\n\
  </body>\n\
</tt>\n";

/// One `<style>` node of a document, reduced to what the C# reader consumes.
#[derive(Debug, Default, Clone)]
struct StyleDef {
    italic: bool,
    bold: bool,
    underline: bool,
    font_family: Option<String>,
    color: Option<String>,
}

/// One `<region>` node of a document, reduced to the geometry the C# reader
/// snaps to the screen thirds.
#[derive(Debug, Clone)]
struct RegionDef {
    display_align: String,
    text_align: String,
    origin_y: f64,
    extent_y: f64,
}

/// The `<style>` and `<region>` nodes of a document, indexed by `xml:id`.
#[derive(Debug, Default)]
struct HeadIndex {
    styles: Vec<(String, StyleDef)>,
    regions: Vec<(String, RegionDef)>,
}

/// The per-span state the paragraph builder keeps on its stack: italic,
/// bold, underline, then the resolved font family and colour.
///
/// Named because the tuple would otherwise be spelled out at the stack
/// declaration and at every [`resolve_span`] return, which clippy's
/// `type_complexity` denies.
type SpanFlags = (bool, bool, bool, Option<String>, Option<String>);

impl HeadIndex {
    fn style(&self, name: &str) -> Option<&StyleDef> {
        self.styles
            .iter()
            .find(|(id, _)| id == name)
            .map(|(_, definition)| definition)
    }

    fn region(&self, name: &str) -> Option<&RegionDef> {
        self.regions
            .iter()
            .find(|(id, _)| id == name)
            .map(|(_, definition)| definition)
    }
}

/// Timed Text IMSC 1.1.
#[derive(Debug)]
pub struct TimedTextImsc11;

impl TimedTextImsc11 {
    /// The C# `GetAssStyleFromRegionName` map.
    fn ass_style_from_region_name(region: &str) -> &'static str {
        match region {
            "region.topLeft" => "{\\an7}",
            "region.topCenter" => "{\\an8}",
            "region.topRight" => "{\\an9}",
            "region.centerLeft" => "{\\an4}",
            "region.centerCenter" => "{\\an5}",
            "region.centerRight" => "{\\an6}",
            "region.bottomLeft" => "{\\an1}",
            "region.bottomRight" => "{\\an3}",
            _ => "",
        }
    }

    /// The C# `GetRegionFromText`: an SSA alignment tag prefix picks the
    /// region, otherwise the document default, otherwise bottom center.
    fn region_from_text(text: &str, default_region: &str) -> String {
        if text.starts_with("{\\an7") {
            return "region.topLeft".to_string();
        }
        if text.starts_with("{\\an8") {
            return "region.topCenter".to_string();
        }
        if text.starts_with("{\\an9") {
            return "region.topRight".to_string();
        }
        if text.starts_with("{\\an4") {
            return "region.centerLeft".to_string();
        }
        if text.starts_with("{\\an5") {
            return "region.centerCenter".to_string();
        }
        if text.starts_with("{\\an6") {
            return "region.centerRight".to_string();
        }
        if text.starts_with("{\\an1") {
            return "region.bottomLeft".to_string();
        }
        if text.starts_with("{\\an3") {
            return "region.bottomRight".to_string();
        }
        if !default_region.is_empty() {
            return default_region.to_string();
        }
        "region.bottomCenter".to_string()
    }
}

/// The value of attribute `name` in a tag's text, e.g. `attribute("<p begin=\"1s\">", "begin")`.
///
/// The name must start at a name boundary, so `end` does not match the
/// `end` inside `extent`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let name_bytes = name.as_bytes();
    let mut i = 0;
    while i + name_bytes.len() <= bytes.len() {
        if &bytes[i..i + name_bytes.len()] != name_bytes {
            i += 1;
            continue;
        }
        let before_ok = i == 0
            || !matches!(bytes[i - 1], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b':' | b'.' | b'_' | b'-');
        let after = bytes.get(i + name_bytes.len()).copied();
        let after_ok = after.is_none_or(
            |c| !matches!(c, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b':' | b'.' | b'_' | b'-'),
        );
        if !before_ok || !after_ok {
            i += 1;
            continue;
        }
        let mut j = i + name_bytes.len();
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        if bytes.get(j) != Some(&b'=') {
            i += 1;
            continue;
        }
        j += 1;
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        let quote = *bytes.get(j)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let value_start = j + 1;
        let relative = tag[value_start..].find(quote as char)?;
        return Some(&tag[value_start..value_start + relative]);
    }
    None
}

/// The local name of an opening tag (`<tt:body>` gives `tt:body`), or `None`
/// for a closing tag, comment or declaration.
fn opening_tag_local_name(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix('<')?;
    if rest.starts_with('/') || rest.starts_with('!') || rest.starts_with('?') {
        return None;
    }
    let end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
    Some(&rest[..end])
}

/// The end offset (inclusive) of the tag starting at 0 of `text`, skipping a
/// `>` that appears inside a quoted attribute value.
fn find_tag_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &c) in bytes.iter().enumerate().skip(1) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'>' => return Some(i),
            _ => {}
        }
    }
    None
}

/// The next tag in `document` from `from`, as (start, end) offsets inclusive.
fn next_tag(document: &str, from: usize) -> Option<(usize, usize)> {
    let relative = document[from..].find('<')?;
    let start = from + relative;
    let end = start + find_tag_end(&document[start..])?;
    Some((start, end))
}

/// One component of a `tts:origin`/`tts:extent` percentage pair, the C#
/// `ParseRegionPercent`.
fn percent_component(value: Option<&str>, index: usize, fallback: f64) -> f64 {
    let Some(value) = value else { return fallback };
    let parts: Vec<&str> = value.split(' ').collect();
    let Some(part) = parts.get(index) else {
        return fallback;
    };
    part.trim_end_matches('%')
        .parse::<f64>()
        .ok()
        .filter(|parsed| parsed.is_finite())
        .unwrap_or(fallback)
}

/// The text between `<tag>` and `</tag>`, entities still encoded.
fn inner_of<'a>(document: &'a str, tag_name: &str) -> Option<&'a str> {
    let open = format!("<{tag_name}>");
    let close = format!("</{tag_name}>");
    let start = document.find(&open)? + open.len();
    let end = document[start..].find(&close)? + start;
    Some(&document[start..end])
}

/// XML-escape text for a template or attribute value.
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// The C# `GetXmlStructure` template with the frame rate, multiplier, title
/// and language filled in, then the loaded document's attributes, styles and
/// regions copied over [`ApplyHeaderProperties`]'s string-level equivalent.
impl TimedTextImsc11 {
    /// Whether the file name carries one of the extensions the C# `IsMine`
    /// accepts. An empty file name skips the gate, mirroring the C# `null`
    /// case.
    fn has_accepted_extension(file_name: &str) -> bool {
        if file_name.is_empty() {
            return true;
        }
        let lower = file_name.to_ascii_lowercase();
        lower.ends_with(".xml") || lower.ends_with(".ttml") || lower.ends_with(".dfxp")
    }

    /// The shared document gate of [`SubtitleFormat::is_mine`] and
    /// [`SubtitleFormat::load_subtitle`].
    fn document_gate(all: &str) -> bool {
        if all.len() > MAX_DOCUMENT_BYTES {
            return false;
        }
        if all.contains("lang=\"ja\"") && all.contains(JAPANESE_MARKER) {
            return false;
        }
        if all.contains(ROSETTA_MARKER) {
            return false;
        }
        all.contains(PROFILE_MARKER)
    }

    /// Index every `<style>` and `<region>` tag of the document by `xml:id`.
    fn build_head_index(document: &str) -> HeadIndex {
        let mut index = HeadIndex::default();
        let mut search = 0;
        let mut visits = 0;
        while let Some((start, end)) = next_tag(document, search) {
            visits += 1;
            if visits > MAX_TAGS {
                break;
            }
            search = end + 1;
            let tag = &document[start..=end];
            let Some(local) = opening_tag_local_name(tag) else {
                continue;
            };
            let local = local.to_ascii_lowercase();
            let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
                continue;
            };
            match local.as_str() {
                "style" => {
                    let definition = StyleDef {
                        italic: attribute(tag, "tts:fontStyle") == Some("italic"),
                        bold: attribute(tag, "tts:fontWeight") == Some("bold"),
                        underline: attribute(tag, "tts:textDecoration") == Some("underline"),
                        font_family: attribute(tag, "tts:fontFamily")
                            .filter(|family| family != &"default")
                            .map(str::to_string),
                        color: attribute(tag, "tts:color").map(str::to_string),
                    };
                    index.styles.push((id.to_string(), definition));
                }
                "region" => {
                    let definition = RegionDef {
                        display_align: attribute(tag, "tts:displayAlign")
                            .unwrap_or("after")
                            .to_string(),
                        text_align: attribute(tag, "tts:textAlign")
                            .unwrap_or("center")
                            .to_string(),
                        origin_y: percent_component(attribute(tag, "tts:origin"), 1, 10.0),
                        extent_y: percent_component(attribute(tag, "tts:extent"), 1, 80.0),
                    };
                    index.regions.push((id.to_string(), definition));
                }
                _ => {}
            }
        }
        index
    }

    /// The C# `GetAssStyleFromRegion`: the name map first, then the screen
    /// thirds snap of the region geometry.
    fn ass_style_for_region(region_id: &str, head: &HeadIndex) -> String {
        let named = Self::ass_style_from_region_name(region_id);
        if !named.is_empty() {
            return named.to_string();
        }
        let Some(definition) = head.region(region_id) else {
            return String::new();
        };
        let anchor_y = match definition.display_align.as_str() {
            "before" => definition.origin_y,
            "center" => definition.origin_y + definition.extent_y / 2.0,
            _ => definition.origin_y + definition.extent_y,
        };
        let vertical = if anchor_y <= 33.0 {
            "top"
        } else if anchor_y >= 66.0 {
            "bottom"
        } else {
            "middle"
        };
        let horizontal = if matches!(definition.text_align.as_str(), "left" | "start") {
            "left"
        } else if matches!(definition.text_align.as_str(), "right" | "end") {
            "right"
        } else {
            "center"
        };
        let an = match (vertical, horizontal) {
            ("bottom", "left") => 1,
            ("bottom", "center") => 2,
            ("bottom", "right") => 3,
            ("middle", "left") => 4,
            ("middle", "center") => 5,
            ("middle", "right") => 6,
            ("top", "left") => 7,
            ("top", "center") => 8,
            ("top", "right") => 9,
            _ => 2,
        };
        if an == 2 {
            return String::new();
        }
        format!("{{\\an{an}}}")
    }

    /// The C# `ReadParagraph`: build the paragraph text, keeping the line
    /// breaks a trailing `<br/>` adds and trimming only the tail behind the
    /// last forced break.
    fn read_paragraph(content: &str, head: &HeadIndex) -> String {
        let mut raw = String::new();
        let mut last_break: Option<usize> = None;
        let mut stack: Vec<SpanFlags> = Vec::new();
        let mut visits = 0;
        let mut i = 0;
        while i < content.len() {
            visits += 1;
            if visits > MAX_TAGS {
                break;
            }
            let Some(relative) = content[i..].find('<') else {
                raw.push_str(&decode_html_entities(&content[i..]));
                break;
            };
            raw.push_str(&decode_html_entities(&content[i..i + relative]));
            let tag_start = i + relative;
            let Some(tag_end) = find_tag_end(&content[tag_start..]) else {
                // Unterminated tag: the remainder is text, as the C# XML
                // parse would have rejected the whole document.
                raw.push_str(&decode_html_entities(&content[tag_start..]));
                break;
            };
            let tag = &content[tag_start..tag_start + tag_end + 1];
            i = tag_start + tag_end + 1;
            let closing = tag.starts_with("</");
            let after_marker = if closing { &tag[2..] } else { &tag[1..] };
            let name_end = after_marker
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(after_marker.len());
            let name = after_marker[..name_end].to_ascii_lowercase();
            let bare = name.rsplit(':').next().unwrap_or("").to_string();
            if closing {
                if bare == "span" && !stack.is_empty() {
                    let (italic, bold, underline, font_family, color) =
                        stack.pop().expect("non-empty");
                    if font_family.is_some() || color.is_some() {
                        raw.push_str("</font>");
                    }
                    if underline {
                        raw.push_str("</u>");
                    }
                    if bold {
                        raw.push_str("</b>");
                    }
                    if italic {
                        raw.push_str("</i>");
                    }
                }
                continue;
            }
            match bare.as_str() {
                "br" => {
                    raw.push('\n');
                    last_break = Some(raw.len());
                }
                "span" => {
                    if stack.len() >= MAX_DEPTH {
                        continue;
                    }
                    let flags = Self::resolve_span(tag, head);
                    if flags.0 {
                        raw.push_str("<i>");
                    }
                    if flags.1 {
                        raw.push_str("<b>");
                    }
                    if flags.2 {
                        raw.push_str("<u>");
                    }
                    if flags.3.is_some() || flags.4.is_some() {
                        raw.push_str("<font");
                        if let Some(family) = &flags.3 {
                            raw.push_str(&format!(" face=\"{}\"", escape_xml_text(family)));
                        }
                        if let Some(color) = &flags.4 {
                            raw.push_str(&format!(" color=\"{}\"", escape_xml_text(color)));
                        }
                        raw.push('>');
                    }
                    stack.push(flags);
                }
                "#significant-whitespace" => {
                    // The C# appends the element's InnerText.
                    let inner = Self::significant_whitespace_content(content, i);
                    raw.push_str(&decode_html_entities(inner));
                    i = Self::skip_element(content, i, &bare);
                }
                _ => {}
            }
        }
        while let Some((italic, bold, underline, font_family, color)) = stack.pop() {
            if font_family.is_some() || color.is_some() {
                let _ = (&font_family, &color);
                raw.push_str("</font>");
            }
            if underline {
                raw.push_str("</u>");
            }
            if bold {
                raw.push_str("</b>");
            }
            if italic {
                raw.push_str("</i>");
            }
        }
        match last_break {
            None => raw.trim_end().to_string(),
            Some(end) => format!("{}{}", &raw[..end], raw[end..].trim_end()),
        }
    }

    /// The text inside a `#significant-whitespace` element.
    fn significant_whitespace_content(content: &str, from: usize) -> &str {
        for name in ["#significant-whitespace", "tt:#significant-whitespace"] {
            if let Some(found) = content[from..].find(&format!("</{name}>")) {
                return &content[from..found];
            }
        }
        &content[from..]
    }

    /// Skip past the element starting at `from`, returning the offset behind
    /// its closing tag (or the end of the content when it has none).
    fn skip_element(content: &str, from: usize, local: &str) -> usize {
        for name in [local, &format!("tt:{local}")] {
            let close = format!("</{name}>");
            if let Some(found) = content[from..].find(&close) {
                return from + found + close.len();
            }
        }
        content.len()
    }

    /// The C# span style resolution: the referenced `<style>` nodes first,
    /// then the direct `tts:` attributes of the span.
    fn resolve_span(tag: &str, head: &HeadIndex) -> SpanFlags {
        let mut italic = false;
        let mut bold = false;
        let mut underline = false;
        let mut font_family: Option<String> = None;
        let mut color: Option<String> = None;
        if let Some(style_attribute) = attribute(tag, "style") {
            for name in style_attribute.split_whitespace() {
                if let Some(definition) = head.style(name) {
                    italic |= definition.italic;
                    bold |= definition.bold;
                    underline |= definition.underline;
                    if definition.font_family.is_some() {
                        font_family = definition.font_family.clone();
                    }
                    if definition.color.is_some() {
                        color = definition.color.clone();
                    }
                }
            }
        }
        if attribute(tag, "tts:fontStyle") == Some("italic")
            || attribute(tag, "style") == Some("italic")
        {
            italic = true;
        }
        if attribute(tag, "tts:fontWeight") == Some("bold") {
            bold = true;
        }
        if attribute(tag, "tts:textDecoration") == Some("underline") {
            underline = true;
        }
        if let Some(family) = attribute(tag, "tts:fontFamily") {
            font_family = Some(family.to_string());
        }
        if let Some(value) = attribute(tag, "tts:color") {
            color = Some(value.to_string());
        }
        if font_family.as_deref() == Some("default") {
            font_family = None;
        }
        (italic, bold, underline, font_family, color)
    }

    /// The C# `MakeParagraph` content conversion: SSA tags removed, line
    /// breaks as `<br/>`, `<i>` as an italic span, `<b>`/`<u>`/`<font>`
    /// dropped like the C# XML walk drops them, everything else escaped.
    fn paragraph_content(text: &str) -> String {
        let cleaned = remove_ssa_tags(text, false, false);
        let mut out = String::new();
        for (index, segment) in crate::text::split_lines(&cleaned).into_iter().enumerate() {
            if index > 0 {
                out.push_str("<br/>");
            }
            Self::convert_markup(&segment, &mut out);
        }
        out
    }

    /// Convert the `<i>`/`<br>` markers of one line, drop the `<b>`/`<u>`/
    /// `<font>` tags the way the C# XML walk drops them, and escape every
    /// other `<` as literal text.
    fn convert_markup(segment: &str, out: &mut String) {
        let mut i = 0;
        while i < segment.len() {
            let Some(relative) = segment[i..].find('<') else {
                out.push_str(&escape_xml_text(&segment[i..]));
                return;
            };
            out.push_str(&escape_xml_text(&segment[i..i + relative]));
            let tag_start = i + relative;
            let Some(tag_end) = find_tag_end(&segment[tag_start..]) else {
                out.push_str("&lt;");
                i = tag_start + 1;
                continue;
            };
            let tag = &segment[tag_start..tag_start + tag_end + 1];
            let after_marker = tag
                .strip_prefix("</")
                .or_else(|| tag.strip_prefix('<'))
                .unwrap_or(tag);
            let name_end = after_marker
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(after_marker.len());
            let name = after_marker[..name_end].to_ascii_lowercase();
            match name.as_str() {
                "i" if !tag.starts_with("</") => out.push_str("<span style=\"italic\">"),
                "i" => out.push_str("</span>"),
                "br" => out.push_str("<br/>"),
                "b" | "u" | "font" => {}
                _ => {
                    // Unknown markup stays visible as text; the C# XML walk
                    // would drop it, which loses the words around malformed
                    // input (see the module header).
                    out.push_str("&lt;");
                    i = tag_start + 1;
                    continue;
                }
            }
            i = tag_start + tag_end + 1;
        }
    }

    /// The root `xml:lang`/`lang` of a document, the C# `xml:lang` copy.
    fn root_language(document: &str) -> Option<String> {
        let mut search = 0;
        let mut visits = 0;
        while let Some((start, end)) = next_tag(document, search) {
            visits += 1;
            if visits > MAX_TAGS {
                return None;
            }
            search = end + 1;
            let tag = &document[start..=end];
            if opening_tag_local_name(tag).map(|name| name.eq_ignore_ascii_case("tt")) == Some(true)
            {
                if let Some(value) = attribute(tag, "xml:lang").or_else(|| attribute(tag, "lang")) {
                    return Some(value.to_string());
                }
                return None;
            }
        }
        None
    }

    /// Set (or replace) `name="value"` on the first non-closing tag whose
    /// local name is `tag_name`, the string-level `CopyAttribute`.
    fn set_tag_attribute(document: &mut String, tag_name: &str, name: &str, value: &str) {
        let escaped = escape_xml_text(value);
        let mut search = 0;
        let mut visits = 0;
        while let Some((start, end)) = next_tag(document, search) {
            visits += 1;
            if visits > MAX_TAGS {
                return;
            }
            search = end + 1;
            let tag = &document[start..=end];
            if opening_tag_local_name(tag).map(|local| local.eq_ignore_ascii_case(tag_name))
                == Some(true)
            {
                let replacement = {
                    let tag_text = &document[start..=end];
                    let needle = format!("{name}=\"");
                    if let Some(position) = tag_text.find(&needle) {
                        let value_start = position + needle.len();
                        tag_text[value_start..].find('"').map(|value_end| {
                            format!(
                                "{}{}{}{}",
                                &tag_text[..position],
                                needle,
                                escaped,
                                &tag_text[value_start + value_end..]
                            )
                        })
                    } else {
                        Some(format!(
                            "{} {name}=\"{}\"{}",
                            &tag_text[..tag_text.len() - 1],
                            escaped,
                            &tag_text[tag_text.len() - 1..]
                        ))
                    }
                };
                if let Some(replacement) = replacement {
                    document.replace_range(start..=end, &replacement);
                }
                return;
            }
        }
    }

    /// Copy one `<style>`/`<region>` node of the loaded document into the
    /// generated one, replacing the template node with the same `xml:id` or
    /// appending it to the section, the C# `CopyHeaderNodes`.
    fn copy_head_node(document: &mut String, section: &str, tag: &str) {
        let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
            return;
        };
        let section_open = format!("<{section}>");
        let section_close = format!("</{section}>");
        let Some(open) = document.find(&section_open) else {
            return;
        };
        let Some(close) = document[open..]
            .find(&section_close)
            .map(|found| open + found)
        else {
            return;
        };
        for quote in ['"', '\''] {
            let needle = format!("xml:id={quote}{id}{quote}");
            if let Some(position) = document[open..close].find(&needle) {
                let absolute = open + position;
                let tag_start = document[..absolute]
                    .rfind('<')
                    .expect("needle inside a tag");
                if let Some(tag_end) = find_tag_end(&document[tag_start..]) {
                    document.replace_range(tag_start..tag_start + tag_end + 1, tag);
                    return;
                }
            }
        }
        document.insert_str(close, &format!("{NEWLINE}{tag}{NEWLINE}"));
    }
}

impl SubtitleFormat for TimedTextImsc11 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Text IMSC 1.1"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !Self::has_accepted_extension(file_name) {
            return false;
        }
        let all = lines.join("\n");
        if !Self::document_gate(&all) {
            return false;
        }
        let lowercased = all.to_ascii_lowercase();
        if !lowercased.contains(TTML_NAMESPACE) {
            return false;
        }
        let frame_rate = Ttml::frame_rate(&all, &lowercased);
        Ttml::paragraph_ranges(&all, &lowercased)
            .iter()
            .any(|range| {
                let tag = &all[range.tag_start..=range.tag_end];
                attribute(tag, "begin")
                    .and_then(|value| Ttml::parse_time(value, frame_rate))
                    .is_some()
            })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        if !Self::document_gate(&all) || !all.to_ascii_lowercase().contains(TTML_NAMESPACE) {
            return Err(FormatError::LoadFailed(
                "the lines are not an IMSC 1.1 document".to_string(),
            ));
        }
        let frame_rate = Ttml::frame_rate(&all, &all.to_ascii_lowercase());
        subtitle.paragraphs.clear();
        subtitle.header = all.clone();
        let head = Self::build_head_index(&all);
        let mut errors = 0usize;
        for range in Ttml::paragraph_ranges(&all, &all.to_ascii_lowercase()) {
            let tag = &all[range.tag_start..=range.tag_end];
            let Some(begin) = attribute(tag, "begin")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .filter(|begin| begin.is_finite() && *begin >= 0.0)
            else {
                errors += 1;
                continue;
            };
            if begin > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
                errors += 1;
                continue;
            }
            let content = if range.self_closing {
                ""
            } else {
                &all[range.tag_end + 1..range.content_end.min(all.len())]
            };
            let text = Self::read_paragraph(content, &head);
            if text.is_empty() {
                continue;
            }
            let declared_end = attribute(tag, "end")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .filter(|end| end.is_finite() && *end > begin)
                .or_else(|| {
                    attribute(tag, "dur")
                        .and_then(|value| Ttml::parse_time(value, frame_rate))
                        .filter(|dur| dur.is_finite() && *dur > 0.0)
                        .map(|dur| begin + dur)
                });
            let end = declared_end
                .unwrap_or_else(|| begin + optimal_display_milliseconds(&text, 14.7))
                .min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
                .max((begin + 1.0).min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS));
            let region = attribute(tag, "region").unwrap_or("");
            let ass_style = Self::ass_style_for_region(region, &head);
            let mut paragraph = Paragraph::new(
                0,
                format!("{ass_style}{text}"),
                TimeCode::new(begin),
                TimeCode::new(end),
            );
            paragraph.region = region.to_string();
            subtitle.paragraphs.push(paragraph);
        }
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no IMSC 1.1 <p> carried a begin time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        if subtitle.paragraphs.len() > MAX_PARAGRAPHS {
            return Err(FormatError::SerializeFailed(format!(
                "refusing to write more than {MAX_PARAGRAPHS} paragraphs"
            )));
        }
        let original =
            if subtitle.header.contains(TTML_NAMESPACE) && !subtitle.header.trim().is_empty() {
                Some(subtitle.header.as_str())
            } else {
                None
            };

        let mut document = String::from(XML_STRUCTURE);
        document = document.replace(
            "[frameRate]",
            &(DEFAULT_FRAME_RATE.round() as i64).to_string(),
        );
        let frame_diff = DEFAULT_FRAME_RATE % 1.0;
        let multiplier = if frame_diff < 0.001 {
            "1 1"
        } else {
            "1000 1001"
        };
        document = document.replace("[frameRateMultiplier]", multiplier);

        // The title: the loaded document's `ttm:title` wins, like the C#
        // writer, then the file name stem, then the title argument, then
        // "Untitled".
        let mut xml_title = String::new();
        if let Some(original) = original {
            if let Some(inner) =
                inner_of(original, "ttm:title").or_else(|| inner_of(original, "title"))
            {
                xml_title = decode_html_entities(inner).trim().to_string();
            }
            if let Some(time_base) = Self::root_attribute(original, "ttp:timeBase")
                .filter(|value| value == "clock" || value == "smpte")
            {
                Self::set_tag_attribute(&mut document, "tt", "ttp:timeBase", &time_base);
            }
            if let Some(language) = Self::root_language(original) {
                Self::set_tag_attribute(&mut document, "tt", "xml:lang", &language);
            }
            for name in ["ttp:frameRate", "ttp:frameRateMultiplier", "ttp:dropMode"] {
                if let Some(value) = Self::root_attribute(original, name) {
                    Self::set_tag_attribute(&mut document, "tt", name, &value);
                }
            }
        }
        if xml_title.is_empty() {
            xml_title = if subtitle.file_name.is_empty() {
                title
            } else {
                std::path::Path::new(&subtitle.file_name)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().to_string())
                    .unwrap_or_default()
            };
        }
        if xml_title.is_empty() {
            xml_title = "Untitled".to_string();
        }
        document = document.replace("[title]", &escape_xml_text(&xml_title));

        // Body attributes and the head style/region nodes of the loaded
        // document, the C# `ApplyHeaderProperties`.
        let mut copied = 0;
        if let Some(original) = original {
            if let Some(value) = Self::body_attribute(original, "style") {
                Self::set_tag_attribute(&mut document, "body", "style", &value);
            }
            if let Some(value) = Self::body_attribute(original, "region") {
                Self::set_tag_attribute(&mut document, "body", "region", &value);
            }
            for (section, local) in [("styling", "style"), ("layout", "region")] {
                let mut search = 0;
                let mut visits = 0;
                while copied < MAX_COPIED_HEAD_NODES {
                    let Some((start, end)) = next_tag(original, search) else {
                        break;
                    };
                    visits += 1;
                    search = end + 1;
                    if visits > MAX_TAGS {
                        break;
                    }
                    let tag = &original[start..=end];
                    if opening_tag_local_name(tag).map(|name| name.eq_ignore_ascii_case(local))
                        == Some(true)
                    {
                        Self::copy_head_node(&mut document, section, tag);
                        copied += 1;
                    }
                }
            }
        }

        let default_region = Self::body_attribute(&document, "region").unwrap_or_default();
        let mut paragraphs = String::new();
        for paragraph in &subtitle.paragraphs {
            let region = Self::region_from_text(&paragraph.text, &default_region);
            let begin = Ttml::format_time(&paragraph.start_time);
            let end = Ttml::format_time(&paragraph.end_time);
            let content = Self::paragraph_content(&paragraph.text);
            paragraphs.push_str(&format!(
                "{NEWLINE}    <p begin=\"{begin}\" end=\"{end}\" region=\"{}\">{content}</p>",
                escape_xml_text(&region)
            ));
        }
        if let Some(position) = document.rfind("</div>") {
            document.insert_str(position, &paragraphs);
        }
        Ok(document)
    }
}

impl TimedTextImsc11 {
    /// An attribute of the root `<tt>` tag.
    fn root_attribute(document: &str, name: &str) -> Option<String> {
        let mut search = 0;
        let mut visits = 0;
        while let Some((start, end)) = next_tag(document, search) {
            visits += 1;
            if visits > MAX_TAGS {
                return None;
            }
            search = end + 1;
            let tag = &document[start..=end];
            if opening_tag_local_name(tag).map(|local| local.eq_ignore_ascii_case("tt"))
                == Some(true)
            {
                return attribute(tag, name).map(str::to_string);
            }
        }
        None
    }

    /// An attribute of the `<body>` tag.
    fn body_attribute(document: &str, name: &str) -> Option<String> {
        let mut search = 0;
        let mut visits = 0;
        while let Some((start, end)) = next_tag(document, search) {
            visits += 1;
            if visits > MAX_TAGS {
                return None;
            }
            search = end + 1;
            let tag = &document[start..=end];
            if opening_tag_local_name(tag).map(|local| local.eq_ignore_ascii_case("body"))
                == Some(true)
            {
                return attribute(tag, name).map(str::to_string);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample_document() -> String {
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<tt xml:lang=\"en\" xmlns=\"http://www.w3.org/ns/ttml\" ",
            "xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" ",
            "xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" ttp:profile=\"http://www.w3.org/ns/ttml/profile/imsc1.1/text\" ",
            "ttp:timeBase=\"media\">\n",
            "  <head>\n",
            "    <metadata><ttm:title>Sample</ttm:title></metadata>\n",
            "    <styling><style xml:id=\"italic\" tts:fontStyle=\"italic\" tts:fontSize=\"100%\"/></styling>\n",
            "    <layout><region xml:id=\"region.topCenter\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/></layout>\n",
            "  </head>\n",
            "  <body>\n",
            "    <div xml:id=\"d0\">\n",
            "      <p begin=\"00:00:01.000\" end=\"00:00:02.000\" region=\"region.topCenter\">Hello <span style=\"italic\">world</span></p>\n",
            "      <p begin=\"00:00:03.000\" end=\"00:00:04.500\">مرحبا بالعالم</p>\n",
            "    </div>\n",
            "  </body>\n",
            "</tt>\n"
        )
        .to_string()
    }

    #[test]
    fn an_imsc_document_reads_cues_regions_and_styles() {
        let source = sample_document();
        let mut subtitle = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
            .expect("the sample loads");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "{\\an8}Hello <i>world</i>");
        assert_eq!(subtitle.paragraphs[0].region, "region.topCenter");
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 4500.0);
        assert!(subtitle.header.contains("profile/imsc1"));
    }

    #[test]
    fn a_written_imsc_document_round_trips() {
        let source = sample_document();
        let mut subtitle = Subtitle::empty();
        subtitle.file_name = "movie.xml".to_string();
        TimedTextImsc11
            .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
            .expect("the sample loads");
        let written = TimedTextImsc11
            .to_text(&subtitle, "title".to_string())
            .expect("the writer answers");
        assert!(written.contains("profile/imsc1.1/text"));
        // The loaded document's own title wins, exactly as the C# writer's
        // `[title]` replacement order does.
        assert!(written.contains("<ttm:title>Sample</ttm:title>"));
        assert!(written.contains("region=\"region.topCenter\""));

        let mut reread = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .expect("the written document loads");
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(reread.paragraphs[1].text, "مرحبا بالعالم");
        assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn detection_claims_imsc_only() {
        let imsc = lines(&sample_document());
        assert!(TimedTextImsc11.is_mine(&imsc, "a.xml"));
        assert!(TimedTextImsc11.is_mine(&imsc, "a.ttml"));
        assert!(TimedTextImsc11.is_mine(&imsc, "A.DFXP"));
        assert!(!TimedTextImsc11.is_mine(&imsc, "a.srt"));

        // Generic TTML 1.0 without the profile marker is not IMSC.
        let plain = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\" end=\"2s\">hi</p></body></tt>";
        assert!(!TimedTextImsc11.is_mine(&lines(plain), "a.xml"));

        // The Japanese Netflix profile and Rosetta belong to other handlers.
        let japanese = sample_document()
            .replace("lang=\"en\"", "lang=\"ja\"")
            .replace("</p>", "<bouten-dot-before/></p>");
        assert!(japanese.contains(JAPANESE_MARKER));
        assert!(!TimedTextImsc11.is_mine(&lines(&japanese), "a.xml"));
        let rosetta = sample_document().replace(
            "<head>",
            "<head><rosetta:format>imsc-rosetta</rosetta:format>",
        );
        assert!(!TimedTextImsc11.is_mine(&lines(&rosetta), "a.xml"));
    }

    #[test]
    fn malformed_and_hostile_input_never_panics() {
        let truncated = sample_document().trim_end_matches("</tt>").to_string();
        let mut subtitle = Subtitle::empty();
        let _ = TimedTextImsc11.load_subtitle(&mut subtitle, &lines(&truncated), "a.xml");

        let empty = vec![String::new()];
        assert!(
            TimedTextImsc11
                .load_subtitle(&mut subtitle, &empty, "a.xml")
                .is_err()
        );

        let hostile = sample_document().replace(
            "Hello <span style=\"italic\">world</span>",
            "5 < 6 <<>> {{{\\an9} & \"quoted\" <span style=\""
                .repeat(2)
                .as_str(),
        );
        let _ = TimedTextImsc11.load_subtitle(&mut subtitle, &lines(&hostile), "a.xml");

        let huge = "x".repeat(MAX_DOCUMENT_BYTES + 1);
        assert!(!TimedTextImsc11.is_mine(&lines(&huge), "a.xml"));
        assert!(
            TimedTextImsc11
                .load_subtitle(&mut subtitle, &lines(&huge), "a.xml")
                .is_err()
        );
    }

    #[test]
    fn a_custom_region_snaps_to_the_screen_thirds() {
        let document = sample_document().replace(
            "region=\"region.topCenter\"",
            "region=\"region.mine\"",
        ).replace(
            "<region xml:id=\"region.topCenter\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>",
            "<region xml:id=\"region.mine\" tts:origin=\"10% 80%\" tts:extent=\"80% 15%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>",
        );
        let mut subtitle = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut subtitle, &lines(&document), "a.xml")
            .expect("the custom region loads");
        // anchorY = 80 + 15 = 95 -> bottom; textAlign end -> right -> an3.
        assert!(subtitle.paragraphs[0].text.starts_with("{\\an3}"));
        assert_eq!(subtitle.paragraphs[0].region, "region.mine");
    }

    #[test]
    fn attribute_matching_respects_name_boundaries() {
        let tag = "<p begin=\"1s\" extent=\"2\" endx=\"3\" />";
        assert_eq!(attribute(tag, "begin"), Some("1s"));
        assert_eq!(attribute(tag, "end"), None, "end must not match endx");
        assert_eq!(attribute(tag, "endx"), Some("3"));
        assert_eq!(attribute("<p region='r1'>", "region"), Some("r1"));
    }
}
