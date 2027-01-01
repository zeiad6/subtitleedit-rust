//! EBU-TT Part 1 (`.xml`, `.ttml`, `.dfxp`) reader/writer.
//!
//! EBU-TT Part 1 (EBU Tech 3350) is the XML interchange profile that can carry
//! a full EBU STL production: unlike EBU-TT-D, the distribution profile, it has
//! a `documentEbuttVersion` metadata marker, referential styles and the
//! teletext cell grid. This port reads and writes the document structure, the
//! timing and the inline styling, and keeps the teletext row of each cue:
//!
//! - `begin`/`end`/`dur` accept TTML clock and offset times, including
//!   `ttp:frameRate` and `ttp:frameRateMultiplier` for the frame form;
//! - `<br/>` is a line break; `<span>` references `tt:style` elements and
//!   inline `tts:*` attributes for colour, bold, italic, underline and the
//!   black box;
//! - a region with `tts:displayAlign="before"` and an `origin` row on the
//!   `ttp:cellResolution` grid becomes the paragraph's `margin_v` and
//!   `region`, and the writer restores it when the header came from this
//!   format;
//! - `{\anX}` alignment prefixes map to the top/middle/bottom regions and the
//!   left/right text-align styles, both ways;
//! - the `ebuttm:documentMetadata` fields of Tech 3350 (programme and episode
//!   titles, translator, dates, publisher, country of origin and the rest)
//!   travel in `subtitle.header` and are written back in the schema order the
//!   C# `DocumentMetadata.WriteTo` uses, together with the `sem:teletext`
//!   page/language/type sibling the C# writes for a `.dvbttx` source;
//! - a style whose `tts:fontSize` is `1c 2c` or `100% 200%` marks a
//!   double-height source, and the writer seeds the default style to `1c 2c`
//!   as the C# does from its seeded teletext settings.
//!
//! Documented limits:
//!
//! - global teletext settings (a document whose every span is boxed) are read
//!   as per-span `<box>` tags rather than a document flag; the application has
//!   no STL settings block to seed, so only double height is carried from the
//!   document itself;
//! - images, embedded fonts, animation, and timing on `<span>` begin/end are
//!   not interpreted;
//! - unknown elements inside a cue are dropped, keeping their text. GSI fields
//!   are not reverse-engineered out of a binary STL header (the C# reads them
//!   with its `Ebu.ReadHeader`), but every metadata element of an EBU-TT source
//!   and the `sem:teletext` attributes survive a round trip;
//! - the writer normalizes colours to `#rrggbb` and uses the conventional
//!   teletext style ids (`textRed`, ...) where the value is one of the eight
//!   teletext colours;
//! - `<style>` elements may reference other styles through their own `style`
//!   attribute; the chain is followed up to three `<style>` levels with cycle
//!   protection (C# resolves only the span's direct references). Later ids in
//!   a space-separated reference list still override an earlier colour, and
//!   inline `tts:*` attributes still override referenced styles, as in C#;
//! - colour spellings are normalized to `#rrggbb`; accepted forms include
//!   `#RGB`, `#RRGGBB`, and named teletext colours (black, red, green, yellow,
//!   blue, magenta, cyan, white).

use std::collections::BTreeMap;

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The TTML namespace every EBU-TT document declares.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The EBU-TT metadata namespace that carries `documentEbuttVersion`.
const EBUTTM_NAMESPACE: &str = "urn:ebu:tt:metadata";
/// The distribution-profile marker EBU-TT-D owns.
const EBUTTD_MARKER: &str = "urn:ebu:tt:distribution";
/// The metadata element that separates Part 1 from the distribution profile.
const VERSION_MARKER: &str = "documentebuttversion";
/// The teletext grid EBU Tech 3360 uses.
const CELL_COLUMNS: i64 = 40;
const CELL_ROWS: i64 = 24;
/// The document metadata elements of Tech 3350, in the order the C# writes them.
const METADATA_FIELDS: &[&str] = &[
    "documentOriginalProgrammeTitle",
    "documentOriginalEpisodeTitle",
    "documentTranslatedProgrammeTitle",
    "documentTranslatedEpisodeTitle",
    "documentTranslatorsName",
    "documentTranslatorsContactDetails",
    "documentSubtitleListReferenceCode",
    "documentCreationDate",
    "documentRevisionDate",
    "documentRevisionNumber",
    "documentStartOfProgramme",
    "documentCountryOfOrigin",
    "documentPublisher",
    "documentEditorsName",
    "documentEditorsContactDetails",
];
/// Length ceiling for one metadata value; a field is metadata, never markup.
const MAX_METADATA_VALUE: usize = 2_048;
/// Bound on the elements a metadata scan visits on hostile input.
const MAX_SCAN_ELEMENTS: usize = 20_000;
/// The `type` value the C# `DvbTeletext` writes for hearing-impaired pages.
const HEARING_IMPAIRED_TYPE: &str = "hearing-impaired";
/// The Subtitle Edit metadata namespace for DVB teletext page details.
const SE_METADATA_NAMESPACE: &str = "urn:subtitleedit:metadata";
/// How many `<style>` elements one reference chain may traverse.
const MAX_STYLE_CHAIN_DEPTH: usize = 3;

/// EBU-TT Part 1.
#[derive(Debug)]
pub struct EbuTt;

/// One `sem:teletext` element in a document's metadata.
#[derive(Clone, Debug)]
struct TeletextMetadata {
    page: u16,
    language: String,
    hearing_impaired: bool,
}

/// The document-level metadata carried from a source to the writer.
#[derive(Clone, Debug, Default)]
struct DocumentMetadata {
    /// `(lower-cased local name, value)` in the order encountered.
    fields: Vec<(String, String)>,
    teletext: Option<TeletextMetadata>,
}

impl DocumentMetadata {
    /// Append the metadata children in the C# `DocumentMetadata.WriteTo` order.
    fn append_to(&self, output: &mut String) {
        for name in METADATA_FIELDS {
            let Some((_, value)) = self.fields.iter().find(|(field, _)| field == name) else {
                continue;
            };
            output.push_str(&format!(
                "      <ebuttm:{name}>{}</ebuttm:{name}>\n",
                escape_xml(value)
            ));
        }
    }

    /// The `sem:teletext` sibling of `documentMetadata`, when the source had one.
    fn teletext_markup(&self) -> String {
        let Some(teletext) = &self.teletext else {
            return String::new();
        };
        let mut output = format!("      <sem:teletext page=\"{}\"", teletext.page);
        if !teletext.language.is_empty() {
            output.push_str(&format!(
                " language=\"{}\"",
                escape_xml(&teletext.language).replace('"', "&quot;")
            ));
        }
        if teletext.hearing_impaired {
            output.push_str(&format!(" type=\"{HEARING_IMPAIRED_TYPE}\""));
        }
        output.push_str("/>\n");
        output
    }
}

/// One element found by the bounded scan, with its opening tag and inner text.
struct XmlElement<'a> {
    local: String,
    tag: &'a str,
    content: &'a str,
}

/// Scan the document's elements for metadata extraction.
///
/// This is deliberately narrower than a DOM: it tracks opening and closing
/// local names, skips comments and declarations, and stops at a bounded count
/// so hostile input cannot allocate without limit. The element itself is
/// returned when it closes, so malformed documents simply lose their metadata.
fn scan_elements(all: &str) -> Vec<XmlElement<'_>> {
    let mut result = Vec::new();
    let mut open: Vec<(String, usize)> = Vec::new();
    let mut position = 0usize;
    while result.len() < MAX_SCAN_ELEMENTS {
        let Some(relative) = all[position..].find('<') else {
            break;
        };
        let start = position + relative;
        if all[start..].starts_with("<!--") {
            let Some(offset) = all[start + 4..].find("-->") else {
                break;
            };
            position = start + 4 + offset + 3;
            continue;
        }
        let Some(end) = find_tag_end(all, start) else {
            break;
        };
        let tag = &all[start..=end];
        let inside = tag[1..tag.len() - 1].trim();
        position = end + 1;
        if inside.starts_with('?') || inside.starts_with('!') {
            continue;
        }
        let closing = inside.starts_with('/');
        let self_closing = inside.ends_with('/');
        let name = inside
            .trim_start_matches('/')
            .split_ascii_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        let local = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
        if local.is_empty() {
            continue;
        }
        if closing {
            if let Some(index) = open.iter().rposition(|(name, _)| name == &local) {
                let (_, content_start) = open.remove(index);
                result.push(XmlElement {
                    local,
                    tag,
                    content: &all[content_start..start],
                });
            }
        } else if self_closing {
            result.push(XmlElement {
                local,
                tag,
                content: "",
            });
        } else {
            open.push((local, position));
        }
    }
    result
}

/// Read document metadata, ignoring anything malformed or oversized.
fn read_metadata(all: &str) -> DocumentMetadata {
    let mut metadata = DocumentMetadata::default();
    for element in scan_elements(all) {
        match element.local.as_str() {
            "documentmetadata" => {
                for child in scan_elements(element.content) {
                    let Some(canonical) = METADATA_FIELDS
                        .iter()
                        .find(|field| field.eq_ignore_ascii_case(&child.local))
                    else {
                        continue;
                    };
                    if metadata.fields.iter().any(|(field, _)| field == canonical) {
                        continue;
                    }
                    let value = decode_html_entities(child.content).trim().to_string();
                    if !value.is_empty() && value.len() <= MAX_METADATA_VALUE {
                        metadata.fields.push((canonical.to_string(), value));
                    }
                }
            }
            "teletext" => {
                if let Some(page) = attribute(element.tag, "page")
                    .and_then(|value| value.trim().parse::<u16>().ok())
                    .filter(|page| (100..=899).contains(page))
                {
                    let language = attribute(element.tag, "language")
                        .map(str::trim)
                        .filter(|value| !value.is_empty() && value.len() <= 16)
                        .unwrap_or("")
                        .to_string();
                    let hearing_impaired = attribute(element.tag, "type").is_some_and(|value| {
                        value.trim().eq_ignore_ascii_case(HEARING_IMPAIRED_TYPE)
                    });
                    metadata.teletext = Some(TeletextMetadata {
                        page,
                        language,
                        hearing_impaired,
                    });
                }
            }
            _ => {}
        }
    }
    metadata
}

/// The styling a `<span>` or a `<style>` element carries.
#[derive(Clone, Debug, Default, PartialEq)]
struct RunStyle {
    color: Option<String>,
    boxed: bool,
    italic: bool,
    bold: bool,
    underline: bool,
}

/// The attributes a `<style>` element declares.
#[derive(Clone, Debug, Default)]
struct StyleInfo {
    style: RunStyle,
    text_align: Option<String>,
    /// `tts:fontSize` of `1c 2c` / `100% 200%`, the C# double-height marker.
    double_height: bool,
    /// Original `style` attribute text from the `<style>` element, for chain resolution.
    style_attribute: Option<String>,
}

/// The teletext row a `<region>` describes, when it has one.
#[derive(Clone, Debug, Default)]
struct RegionInfo {
    row: Option<i64>,
    display_align: Option<String>,
    text_align: Option<String>,
}

/// A text run or an explicit line break while a cue is read.
enum Run {
    Text(String, RunStyle),
    Break,
}

/// One styled segment of a cue line, before serialization.
#[derive(Clone, Debug)]
struct Segment {
    text: String,
    style: RunStyle,
}

/// Tag state while splitting editor text into styled segments.
#[derive(Default)]
struct TagState {
    italic: usize,
    bold: usize,
    underline: usize,
    boxed: usize,
    colors: Vec<Option<String>>,
}

impl TagState {
    fn style(&self) -> RunStyle {
        RunStyle {
            color: self.colors.iter().rev().flatten().next().cloned(),
            boxed: self.boxed > 0,
            italic: self.italic > 0,
            bold: self.bold > 0,
            underline: self.underline > 0,
        }
    }
}

/// One cue on its way to the writer.
struct CueData {
    start: TimeCode,
    end: TimeCode,
    region: String,
    horizontal_style: Option<&'static str>,
    lines: Vec<Vec<Segment>>,
}

/// Styles collected while writing, in first-use order.
#[derive(Default)]
struct HeadStyles {
    /// `(id, tts attribute, value)` in the order the body first needs them.
    styles: Vec<(String, &'static str, String)>,
    /// Row regions in first-use order.
    regions: Vec<i64>,
}

impl HeadStyles {
    /// Record one named style and return its id.
    fn ensure(&mut self, id: &str, tts_attribute: &'static str, value: &str) -> String {
        if let Some(existing) = self.styles.iter().find(|(name, _, _)| name == id) {
            return existing.0.clone();
        }
        let id = id.to_string();
        self.styles
            .push((id.clone(), tts_attribute, value.to_string()));
        id
    }

    /// Record a colour style and return its id. The id follows the teletext
    /// names for the eight EBU colours and the hex value otherwise.
    fn color(&mut self, color: &str) -> String {
        let hex = normalize_color(color).unwrap_or_else(|| "#ffffff".to_string());
        let id = match teletext_color_name(&hex) {
            Some(name) => format!("text{name}"),
            None => format!("color{}", hex.trim_start_matches('#')),
        };
        self.ensure(&id, "color", &hex)
    }
}

impl EbuTt {
    /// True when the document is an EBU-TT Part 1 document.
    fn is_part_one(all: &str) -> bool {
        let lower = all.to_ascii_lowercase();
        lower.contains(TTML_NAMESPACE)
            && lower.contains(EBUTTM_NAMESPACE)
            && lower.contains(VERSION_MARKER)
            && !lower.contains(EBUTTD_MARKER)
    }

    fn cell_resolution(all: &str, lower: &str) -> (i64, i64) {
        let mut columns = CELL_COLUMNS;
        let mut rows = CELL_ROWS;
        let Some(position) = find_ascii_case_insensitive(lower, "<tt", 0) else {
            return (columns, rows);
        };
        if !matches!(
            all.as_bytes().get(position + 3),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
        ) {
            return (columns, rows);
        }
        let Some(end) = find_tag_end(all, position) else {
            return (columns, rows);
        };
        let tag = &all[position..=end];
        if let Some(value) =
            attribute(tag, "ttp:cellResolution").or_else(|| attribute(tag, "cellResolution"))
        {
            let parts: Vec<&str> = value.split_whitespace().collect();
            if let [columns_text, rows_text] = parts.as_slice()
                && let (Ok(parsed_columns), Ok(parsed_rows)) =
                    (columns_text.parse::<i64>(), rows_text.parse::<i64>())
                && (1..=1_000).contains(&parsed_columns)
                && (2..=1_000).contains(&parsed_rows)
            {
                columns = parsed_columns;
                rows = parsed_rows;
            }
        }
        (columns, rows)
    }

    /// All opening tags with a given local name.
    fn elements(all: &str, lower: &str, local: &str) -> Vec<(usize, usize)> {
        let needle = format!("<{local}");
        let mut result = Vec::new();
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(lower, &needle, search) {
            let after = position + needle.len();
            if !matches!(
                all.as_bytes().get(after),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            ) {
                search = after;
                continue;
            }
            let Some(end) = find_tag_end(all, position) else {
                break;
            };
            result.push((position, end));
            search = end + 1;
        }
        result
    }

    fn style_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        attribute(tag, &format!("tts:{name}")).or_else(|| attribute(tag, name))
    }

    fn read_styles(all: &str, lower: &str) -> BTreeMap<String, StyleInfo> {
        let mut styles = BTreeMap::new();
        for (start, end) in Self::elements(all, lower, "style") {
            let tag = &all[start..=end];
            let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
                continue;
            };
            if styles.contains_key(id) {
                continue;
            }
            let style = RunStyle {
                color: Self::style_attribute(tag, "color").and_then(normalize_color),
                italic: Self::style_attribute(tag, "fontStyle")
                    .is_some_and(|value| value.eq_ignore_ascii_case("italic")),
                bold: Self::style_attribute(tag, "fontWeight")
                    .is_some_and(|value| value.eq_ignore_ascii_case("bold")),
                underline: Self::style_attribute(tag, "textDecoration")
                    .is_some_and(|value| value.eq_ignore_ascii_case("underline")),
                boxed: Self::style_attribute(tag, "backgroundColor").is_some_and(|value| {
                    !value.eq_ignore_ascii_case("transparent")
                        && !value.eq_ignore_ascii_case("none")
                }),
            };
            let text_align = Self::style_attribute(tag, "textAlign")
                .map(|value| value.trim().to_ascii_lowercase());
            let double_height = Self::style_attribute(tag, "fontSize").is_some_and(|value| {
                let value = value.trim();
                value.eq_ignore_ascii_case("1c 2c") || value.eq_ignore_ascii_case("100% 200%")
            });
            let style_attribute = attribute(tag, "style").map(str::to_string);
            styles.insert(
                id.to_string(),
                StyleInfo {
                    style,
                    text_align,
                    double_height,
                    style_attribute,
                },
            );
        }
        styles
    }

    /// Whether a style in a source document marks a double-height teletext look.
    fn has_double_height(all: &str) -> bool {
        let lower = all.to_ascii_lowercase();
        Self::read_styles(all, &lower)
            .values()
            .any(|info| info.double_height)
    }

    fn read_regions(all: &str, lower: &str, rows: i64) -> BTreeMap<String, RegionInfo> {
        let mut regions = BTreeMap::new();
        for (start, end) in Self::elements(all, lower, "region") {
            let tag = &all[start..=end];
            let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
                continue;
            };
            if regions.contains_key(id) {
                continue;
            }
            let display_align = Self::style_attribute(tag, "displayAlign")
                .map(|value| value.trim().to_ascii_lowercase());
            let text_align = Self::style_attribute(tag, "textAlign")
                .map(|value| value.trim().to_ascii_lowercase());
            let mut row = None;
            if display_align.as_deref() == Some("before")
                && let Some((_, top)) = percent_pair(Self::style_attribute(tag, "origin"))
            {
                let candidate = (top * rows as f64 / 100.0).round() as i64;
                if (1..rows).contains(&candidate) {
                    row = Some(candidate);
                }
            }
            regions.insert(
                id.to_string(),
                RegionInfo {
                    row,
                    display_align,
                    text_align,
                },
            );
        }
        regions
    }

    /// Rebuild a `<p>`'s text with the editor's HTML-like tags.
    fn content_text(content: &str, styles: &BTreeMap<String, StyleInfo>) -> String {
        let mut runs = Vec::new();
        collect_runs(content, styles, &mut runs);
        build_text(&runs)
    }

    /// The `{\anX}` prefix a region and a text alignment stand for, if any.
    fn alignment_tag(
        row: Option<i64>,
        rows: i64,
        display_align: Option<&str>,
        text_align: Option<&str>,
    ) -> Option<&'static str> {
        let text_align = text_align.unwrap_or("");
        let left = text_align == "left" || text_align == "start";
        let right = text_align == "right" || text_align == "end";
        let vertical = match row {
            Some(row) => {
                let visible_rows = rows - 1;
                if row < 3 {
                    -1
                } else if row <= visible_rows / 2 + 1 {
                    0
                } else {
                    1
                }
            }
            None => match display_align {
                Some("before") => -1,
                Some("center") => 0,
                _ => 1,
            },
        };
        match vertical {
            -1 => Some(if left {
                "{\\an7}"
            } else if right {
                "{\\an9}"
            } else {
                "{\\an8}"
            }),
            0 => Some(if left {
                "{\\an4}"
            } else if right {
                "{\\an6}"
            } else {
                "{\\an5}"
            }),
            _ => {
                if left {
                    Some("{\\an1}")
                } else if right {
                    Some("{\\an3}")
                } else {
                    None
                }
            }
        }
    }

    /// Split editor text into styled segments, tracking `<i>`, `<b>`, `<u>`,
    /// `<font color>` and `<box>` across lines.
    fn styled_segments(text: &str, state: &mut TagState) -> Vec<Segment> {
        let mut segments = Vec::new();
        let mut buffer = String::new();
        let mut position = 0usize;
        while position < text.len() {
            let Some(relative) = text[position..].find('<') else {
                buffer.push_str(&text[position..]);
                position = text.len();
                break;
            };
            let start = position + relative;
            if start > position {
                buffer.push_str(&text[position..start]);
            }
            let Some(end) = find_tag_end(text, start) else {
                buffer.push_str(&text[start..]);
                break;
            };
            let tag = &text[start..=end];
            let inside = tag[1..tag.len() - 1].trim();
            let lower = inside.to_ascii_lowercase();
            match lower.as_str() {
                "i" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.italic += 1;
                }
                "/i" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.italic = state.italic.saturating_sub(1);
                }
                "b" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.bold += 1;
                }
                "/b" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.bold = state.bold.saturating_sub(1);
                }
                "u" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.underline += 1;
                }
                "/u" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.underline = state.underline.saturating_sub(1);
                }
                "box" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.boxed += 1;
                }
                "/box" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.boxed = state.boxed.saturating_sub(1);
                }
                "/font" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.colors.pop();
                }
                _ if lower == "font" || lower.starts_with("font ") => {
                    push_segment(&mut segments, &mut buffer, state);
                    let color = attribute(tag, "color")
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string);
                    state.colors.push(color);
                }
                _ => {
                    // Not one of the editor's tags: keep it as text, as the
                    // C# reader does, so an unknown construct is visible.
                    buffer.push_str(tag);
                }
            }
            position = end + 1;
        }
        buffer.push_str(&text[position.min(text.len())..]);
        push_segment(&mut segments, &mut buffer, state);
        segments
    }

    /// Serialize one cue.
    fn paragraph_markup(cue: &CueData, number: usize, head: &mut HeadStyles) -> String {
        let mut output = format!(
            "      <p xml:id=\"sub{number}\" begin=\"{}\" end=\"{}\" region=\"{}\"",
            Ttml::format_time(&cue.start),
            Ttml::format_time(&cue.end),
            cue.region
        );
        if let Some(style) = cue.horizontal_style {
            let id = head.ensure(
                style,
                "textAlign",
                if style == "textLeft" { "left" } else { "right" },
            );
            output.push_str(&format!(" style=\"{id}\""));
        }
        output.push_str(">\n");
        for (line_index, line) in cue.lines.iter().enumerate() {
            if line_index > 0 {
                output.push_str("        <br/>\n");
            }
            for segment in line {
                let mut style_ids = Vec::new();
                if let Some(color) = segment.style.color.as_deref() {
                    style_ids.push(head.color(color));
                }
                if segment.style.boxed {
                    style_ids.push(head.ensure("boxStyle", "backgroundColor", "#000000"));
                }
                if segment.style.italic {
                    style_ids.push(head.ensure("italicStyle", "fontStyle", "italic"));
                }
                if segment.style.bold {
                    style_ids.push(head.ensure("boldStyle", "fontWeight", "bold"));
                }
                if segment.style.underline {
                    style_ids.push(head.ensure("underlineStyle", "textDecoration", "underline"));
                }
                output.push_str("        <span");
                if !style_ids.is_empty() {
                    output.push_str(&format!(" style=\"{}\"", style_ids.join(" ")));
                }
                output.push('>');
                output.push_str(&escape_xml(&segment.text));
                output.push_str("</span>\n");
            }
        }
        output.push_str("      </p>\n");
        output
    }
}

/// Push buffered text as a styled segment.
fn push_segment(segments: &mut Vec<Segment>, buffer: &mut String, state: &TagState) {
    if !buffer.is_empty() {
        segments.push(Segment {
            text: std::mem::take(buffer),
            style: state.style(),
        });
    }
}

/// Read a `<p>`'s content into text runs and explicit breaks.
fn collect_runs(content: &str, styles: &BTreeMap<String, StyleInfo>, runs: &mut Vec<Run>) {
    let mut stack: Vec<RunStyle> = vec![RunStyle::default()];
    let mut position = 0usize;
    while position < content.len() {
        let Some(relative) = content[position..].find('<') else {
            push_text(&content[position..], stack.last(), runs);
            break;
        };
        let start = position + relative;
        if start > position {
            push_text(&content[position..start], stack.last(), runs);
        }
        if content[start..].starts_with("<!--") {
            match content[start + 4..].find("-->") {
                Some(offset) => position = start + 4 + offset + 3,
                None => break,
            }
            continue;
        }
        let Some(end) = find_tag_end(content, start) else {
            push_text(&content[start..], stack.last(), runs);
            break;
        };
        let tag = &content[start..=end];
        let local = element_name(tag);
        let closing = tag[1..].trim_start().starts_with('/');
        match local.as_str() {
            "br" => runs.push(Run::Break),
            "span" if !closing => {
                let mut style = stack.last().cloned().unwrap_or_default();
                apply_style_refs(&mut style, tag, styles);
                apply_inline_style(&mut style, tag);
                stack.push(style);
            }
            "span" if stack.len() > 1 => {
                stack.pop();
            }
            _ => {}
        }
        position = end + 1;
    }
}

/// One text chunk; layout whitespace collapses to single spaces and entities
/// are decoded before the text can be mistaken for markup.
fn push_text(text: &str, style: Option<&RunStyle>, runs: &mut Vec<Run>) {
    if text.is_empty() {
        return;
    }
    // Whitespace that carries a line break is the pretty-printer's layout
    // between elements, not cue text; same-line whitespace is a real space
    // between two inline spans.
    if text.trim().is_empty() && text.contains(['\r', '\n']) {
        return;
    }
    let text = if text.contains(['\r', '\n', '\t']) {
        let mut collapsed = String::with_capacity(text.len());
        let mut space = false;
        for c in text.chars() {
            if c.is_whitespace() {
                if !space {
                    collapsed.push(' ');
                    space = true;
                }
            } else {
                collapsed.push(c);
                space = false;
            }
        }
        collapsed
    } else {
        text.to_string()
    };
    let decoded = decode_html_entities(&text);
    if !decoded.is_empty() {
        runs.push(Run::Text(decoded, style.cloned().unwrap_or_default()));
    }
}

/// Apply the style references of one `<span style="...">` tag.
///
/// The C# reader walks the space-separated ids in order: a later id's colour
/// replaces an earlier one, and its flags are ORed. Each `<style>` may also
/// carry its own `style` attribute; that chain is resolved first so the
/// referring style's own attributes win, with cycle protection and a bounded
/// depth.
fn apply_style_refs(style: &mut RunStyle, tag: &str, styles: &BTreeMap<String, StyleInfo>) {
    let Some(references) = attribute(tag, "style") else {
        return;
    };
    let mut visiting: Vec<&str> = Vec::new();
    for reference in references.split_whitespace() {
        apply_style_chain(style, reference, styles, 1, &mut visiting);
    }
}

fn apply_style_chain<'a>(
    style: &mut RunStyle,
    id: &'a str,
    styles: &'a BTreeMap<String, StyleInfo>,
    depth: usize,
    visiting: &mut Vec<&'a str>,
) {
    if depth > MAX_STYLE_CHAIN_DEPTH || visiting.contains(&id) {
        return;
    }
    let Some(info) = styles.get(id) else {
        return;
    };
    if let Some(parents) = info.style_attribute.as_deref() {
        visiting.push(id);
        for parent in parents.split_whitespace() {
            apply_style_chain(style, parent, styles, depth + 1, visiting);
        }
        visiting.pop();
    }
    if let Some(color) = &info.style.color {
        style.color = Some(color.clone());
    }
    style.boxed |= info.style.boxed;
    style.italic |= info.style.italic;
    style.bold |= info.style.bold;
    style.underline |= info.style.underline;
}

/// Inline styling is not valid EBU-TT but appears in files in the wild.
fn apply_inline_style(style: &mut RunStyle, tag: &str) {
    if let Some(color) = EbuTt::style_attribute(tag, "color").and_then(normalize_color) {
        style.color = Some(color);
    }
    if EbuTt::style_attribute(tag, "fontStyle")
        .is_some_and(|value| value.eq_ignore_ascii_case("italic"))
    {
        style.italic = true;
    }
    if EbuTt::style_attribute(tag, "fontWeight")
        .is_some_and(|value| value.eq_ignore_ascii_case("bold"))
    {
        style.bold = true;
    }
    if EbuTt::style_attribute(tag, "textDecoration")
        .is_some_and(|value| value.eq_ignore_ascii_case("underline"))
    {
        style.underline = true;
    }
    if EbuTt::style_attribute(tag, "backgroundColor").is_some_and(|value| {
        !value.eq_ignore_ascii_case("transparent") && !value.eq_ignore_ascii_case("none")
    }) {
        style.boxed = true;
    }
}

/// Rebuild editable tags around the runs, nesting box > font > i > b > u.
fn build_text(runs: &[Run]) -> String {
    let mut output = String::new();
    let mut line: Vec<(String, RunStyle)> = Vec::new();
    for run in runs {
        match run {
            Run::Text(text, style) => line.push((text.clone(), style.clone())),
            Run::Break => flush_line(&mut line, &mut output),
        }
    }
    flush_line(&mut line, &mut output);
    output
}

/// Finish one line and append it to the rebuilt cue text.
fn flush_line(line: &mut Vec<(String, RunStyle)>, output: &mut String) {
    trim_line(line);
    let merged = merge_line(line);
    if !merged.is_empty() && !output.is_empty() {
        output.push('\n');
    }
    for (text, style) in merged {
        write_styled_run(output, &text, &style);
    }
}

/// Trim the line's edges across runs, then drop what became empty.
fn trim_line(line: &mut Vec<(String, RunStyle)>) {
    while let Some((text, _)) = line.first_mut() {
        *text = text.trim_start().to_string();
        if text.is_empty() {
            line.remove(0);
        } else {
            break;
        }
    }
    while let Some((text, _)) = line.last_mut() {
        *text = text.trim_end().to_string();
        if text.is_empty() {
            line.pop();
        } else {
            break;
        }
    }
}

/// Merge neighbouring runs that carry the same style.
fn merge_line(line: &mut Vec<(String, RunStyle)>) -> Vec<(String, RunStyle)> {
    let mut merged: Vec<(String, RunStyle)> = Vec::new();
    for (text, style) in line.drain(..) {
        if let Some((last_text, last_style)) = merged.last_mut()
            && *last_style == style
        {
            last_text.push_str(&text);
            continue;
        }
        merged.push((text, style));
    }
    merged
}

/// Write one run with its editable style tags.
fn write_styled_run(output: &mut String, text: &str, style: &RunStyle) {
    if style.boxed {
        output.push_str("<box>");
    }
    if let Some(color) = style.color.as_deref() {
        output.push_str(&format!("<font color=\"{color}\">"));
    }
    if style.italic {
        output.push_str("<i>");
    }
    if style.bold {
        output.push_str("<b>");
    }
    if style.underline {
        output.push_str("<u>");
    }
    output.push_str(text);
    if style.underline {
        output.push_str("</u>");
    }
    if style.bold {
        output.push_str("</b>");
    }
    if style.italic {
        output.push_str("</i>");
    }
    if style.color.is_some() {
        output.push_str("</font>");
    }
    if style.boxed {
        output.push_str("</box>");
    }
}

/// The lowercased element name from the inside of a tag.
fn element_name(tag: &str) -> String {
    let inside = tag
        .trim_start_matches('<')
        .trim_start_matches('/')
        .trim_start();
    inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Parse an `x% y%` pair.
fn percent_pair(text: Option<&str>) -> Option<(f64, f64)> {
    let parts: Vec<&str> = text?.split_whitespace().collect();
    let [x, y] = parts.as_slice() else {
        return None;
    };
    let x = x.trim_end_matches('%').parse::<f64>().ok()?;
    let y = y.trim_end_matches('%').parse::<f64>().ok()?;
    if !(0.0..=100.0).contains(&x) || !(0.0..=100.0).contains(&y) {
        return None;
    }
    Some((x, y))
}

/// Normalize a CSS-like colour to lowercase `#rrggbb`.
fn normalize_color(value: &str) -> Option<String> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let expanded = match hex.len() {
            3 => {
                let mut out = String::with_capacity(6);
                for c in hex.chars() {
                    out.push(c);
                    out.push(c);
                }
                out
            }
            6 => hex.to_string(),
            _ => return None,
        };
        if expanded.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("#{}", expanded.to_ascii_lowercase()));
        }
        return None;
    }
    let named = match value.to_ascii_lowercase().as_str() {
        "black" => "#000000",
        "red" => "#ff0000",
        "green" => "#00ff00",
        "yellow" => "#ffff00",
        "blue" => "#0000ff",
        "magenta" => "#ff00ff",
        "cyan" => "#00ffff",
        "white" => "#ffffff",
        _ => return None,
    };
    Some(named.to_string())
}

/// The teletext name of one of the eight EBU colours.
fn teletext_color_name(hex: &str) -> Option<&'static str> {
    Some(match hex {
        "#000000" => "Black",
        "#ff0000" => "Red",
        "#00ff00" => "Green",
        "#ffff00" => "Yellow",
        "#0000ff" => "Blue",
        "#ff00ff" => "Magenta",
        "#00ffff" => "Cyan",
        "#ffffff" => "White",
        _ => return None,
    })
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Format a percentage for a region attribute, without trailing zeros.
fn format_percent(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The horizontal and vertical alignment a cue's `{\anX}` prefix asks for.
fn parse_alignment(text: &str) -> ((i64, i64), &str) {
    if let Some(rest) = text.strip_prefix("{\\an")
        && let Some(number) = rest.chars().next()
        && rest[number.len_utf8()..].starts_with('}')
    {
        let alignment = match number {
            '7' => (-1, -1),
            '8' => (0, -1),
            '9' => (1, -1),
            '4' => (-1, 0),
            '5' => (0, 0),
            '6' => (1, 0),
            '1' => (-1, 1),
            '3' => (1, 1),
            _ => (0, 1),
        };
        return (alignment, &rest[number.len_utf8() + 1..]);
    }
    ((0, 1), text)
}

impl SubtitleFormat for EbuTt {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "EBU-TT"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() {
            let lower = file_name.to_ascii_lowercase();
            if !lower.ends_with(".xml") && !lower.ends_with(".ttml") && !lower.ends_with(".dfxp") {
                return false;
            }
        }
        let all = lines.join("\n");
        if !Self::is_part_one(&all) {
            return false;
        }
        let lower = all.to_ascii_lowercase();
        let frame_rate = Ttml::frame_rate(&all, &lower);
        Ttml::paragraph_ranges(&all, &lower).iter().any(|range| {
            attribute(&all[range.tag_start..=range.tag_end], "begin")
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
        let lower = all.to_ascii_lowercase();
        if !all.contains(TTML_NAMESPACE) {
            return Err(FormatError::LoadFailed(
                "the document is not in the TTML namespace".to_string(),
            ));
        }
        if !lower.contains(VERSION_MARKER) {
            return Err(FormatError::LoadFailed(
                "the document has no ebuttm:documentEbuttVersion".to_string(),
            ));
        }
        if lower.contains(EBUTTD_MARKER) {
            return Err(FormatError::LoadFailed(
                "the document is the EBU-TT-D distribution profile".to_string(),
            ));
        }

        let frame_rate = Ttml::frame_rate(&all, &lower);
        let (_, rows) = Self::cell_resolution(&all, &lower);
        let styles = Self::read_styles(&all, &lower);
        let regions = Self::read_regions(&all, &lower, rows);
        let document_language = root_language(&all, &lower).unwrap_or("").to_string();

        subtitle.paragraphs.clear();
        subtitle.header = all.clone();

        let mut errors = 0usize;
        for range in Ttml::paragraph_ranges(&all, &lower) {
            let tag = &all[range.tag_start..=range.tag_end];
            let Some(begin) =
                attribute(tag, "begin").and_then(|value| Ttml::parse_time(value, frame_rate))
            else {
                errors += 1;
                continue;
            };
            let end = attribute(tag, "end")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .filter(|end| *end > begin)
                .or_else(|| {
                    attribute(tag, "dur")
                        .and_then(|value| Ttml::parse_time(value, frame_rate))
                        .filter(|duration| *duration > 0.0)
                        .map(|duration| begin + duration)
                });
            let content = if range.self_closing {
                ""
            } else {
                &all[range.tag_end + 1..range.content_end.min(all.len())]
            };
            let text = Self::content_text(content, &styles);
            if text.is_empty() {
                continue;
            }
            let end = match end {
                Some(end) => end,
                None => begin + optimal_display_milliseconds(&text, 14.7),
            }
            .min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
            .max((begin + 1.0).min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS));

            let region_id = attribute(tag, "region").unwrap_or("");
            let region = regions.get(region_id);
            let row = region.and_then(|region| region.row);
            let text_align = attribute(tag, "style")
                .and_then(|references| {
                    references
                        .split_whitespace()
                        .filter_map(|reference| styles.get(reference))
                        .filter_map(|style| style.text_align.as_deref())
                        .next_back()
                })
                .or_else(|| region.and_then(|region| region.text_align.as_deref()))
                .or_else(|| {
                    find_ascii_case_insensitive(&lower, "<body", 0).and_then(|position| {
                        let end = find_tag_end(&all, position)?;
                        attribute(&all[position..=end], "style").and_then(|references| {
                            references
                                .split_whitespace()
                                .filter_map(|reference| styles.get(reference))
                                .filter_map(|style| style.text_align.as_deref())
                                .next_back()
                        })
                    })
                });
            let display_align = region.and_then(|region| region.display_align.as_deref());
            let alignment = Self::alignment_tag(row, rows, display_align, text_align);
            let text = match alignment {
                Some(tag) => format!("{tag}{text}"),
                None => text,
            };

            let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));
            paragraph.language = attribute(tag, "xml:lang")
                .or_else(|| attribute(tag, "lang"))
                .unwrap_or(&document_language)
                .to_string();
            paragraph.region = region_id.to_string();
            paragraph.style = attribute(tag, "style").unwrap_or("").to_string();
            paragraph.margin_v = row.map(|row| row.to_string()).unwrap_or_default();
            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no EBU-TT <p> carried a begin time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let lower = subtitle.header.to_ascii_lowercase();
        let teletext_source = lower.contains(VERSION_MARKER);
        let language = Ttml::document_language(subtitle);
        let mut head = HeadStyles::default();
        let mut cues = Vec::new();

        for paragraph in &subtitle.paragraphs {
            let text = paragraph.text.replace("\r\n", "\n").replace('\r', "\n");
            let ((horizontal, vertical), rest) = parse_alignment(&text);
            let mut cue = CueData {
                start: paragraph.start_time,
                end: paragraph.end_time,
                region: String::new(),
                horizontal_style: match horizontal {
                    -1 => Some("textLeft"),
                    1 => Some("textRight"),
                    _ => None,
                },
                lines: Vec::new(),
            };
            let row = if teletext_source {
                paragraph
                    .margin_v
                    .trim()
                    .parse::<i64>()
                    .ok()
                    .filter(|row| (1..CELL_ROWS).contains(row))
            } else {
                None
            };
            cue.region = match row {
                Some(row) => {
                    let id = format!("rowRegion{row}");
                    if !head.regions.contains(&row) {
                        head.regions.push(row);
                    }
                    id
                }
                None => match vertical {
                    -1 => "top".to_string(),
                    0 => "middle".to_string(),
                    _ => "bottom".to_string(),
                },
            };
            let mut state = TagState::default();
            for line in rest.lines() {
                let segments = Self::styled_segments(line, &mut state);
                if !segments.is_empty() {
                    cue.lines.push(segments);
                }
            }
            cues.push(cue);
        }

        let mut body = String::new();
        for (index, cue) in cues.iter().enumerate() {
            body.push_str(&Self::paragraph_markup(cue, index + 1, &mut head));
        }

        let metadata = read_metadata(&subtitle.header);
        let font_size = if Self::has_double_height(&subtitle.header) {
            "1c 2c"
        } else {
            "1c 1c"
        };
        let mut output = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <tt xmlns=\"http://www.w3.org/ns/ttml\" \
             xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" \
             xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" \
             xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" \
             xmlns:ebuttdt=\"urn:ebu:tt:datatypes\" \
             xmlns:ebutts=\"urn:ebu:tt:style\" \
             xmlns:ebuttm=\"urn:ebu:tt:metadata\" \
             xmlns:sem=\"{sem_namespace}\" \
             ttp:timeBase=\"media\" ttp:cellResolution=\"40 24\" xml:lang=\"{language}\">\n\
             \x20 <head>\n\
             \x20   <metadata>\n\
             \x20     <ebuttm:documentMetadata>\n\
             \x20       <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>\n\
             \x20       <ebuttm:documentOriginatingSystem>Subtitle Edit Rust</ebuttm:documentOriginatingSystem>\n",
            sem_namespace = SE_METADATA_NAMESPACE,
        );
        metadata.append_to(&mut output);
        output.push_str("      </ebuttm:documentMetadata>\n");
        output.push_str(&metadata.teletext_markup());
        output.push_str(&format!(
            "  </metadata>\n\
             \x20   <styling>\n\
             \x20     <style xml:id=\"defaultStyle\" tts:fontFamily=\"monospaceSansSerif\" \
             tts:fontSize=\"{font_size}\" tts:lineHeight=\"normal\" tts:textAlign=\"center\" \
             tts:color=\"#ffffff\" tts:backgroundColor=\"transparent\" \
             tts:fontStyle=\"normal\" tts:fontWeight=\"normal\"/>\n"
        ));
        for (id, name, value) in &head.styles {
            output.push_str(&format!(
                "        <style xml:id=\"{id}\" tts:{name}=\"{value}\"/>\n"
            ));
        }
        output.push_str(
            "  </styling>\n\
             \x20   <layout>\n\
             \x20     <region xml:id=\"bottom\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" \
             tts:displayAlign=\"after\" tts:overflow=\"visible\"/>\n",
        );
        for region in ["top", "middle"] {
            if cues.iter().any(|cue| cue.region == region) {
                let display_align = if region == "top" { "before" } else { "center" };
                output.push_str(&format!(
                    "        <region xml:id=\"{region}\" tts:origin=\"10% 10%\" \
                     tts:extent=\"80% 80%\" tts:displayAlign=\"{display_align}\" \
                     tts:overflow=\"visible\"/>\n"
                ));
            }
        }
        for row in &head.regions {
            let y_value = *row as f64 * 100.0 / CELL_ROWS as f64;
            let y = format_percent(y_value);
            let height = format_percent(100.0 - y_value);
            output.push_str(&format!(
                "        <region xml:id=\"rowRegion{row}\" tts:origin=\"0% {y}%\" \
                 tts:extent=\"100% {height}%\" tts:displayAlign=\"before\" \
                 tts:overflow=\"visible\"/>\n"
            ));
        }
        output.push_str(
            "  </layout>\n\
             \x20 </head>\n\
             \x20 <body style=\"defaultStyle\">\n\
             \x20   <div>\n",
        );
        output.push_str(&body);
        output.push_str("    </div>\n  </body>\n</tt>");
        Ok(output)
    }
}

/// The language declared on the root `<tt>` element.
fn root_language<'a>(all: &'a str, lower: &str) -> Option<&'a str> {
    let position = find_ascii_case_insensitive(lower, "<tt", 0)?;
    if !matches!(
        all.as_bytes().get(position + 3),
        Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
    ) {
        return None;
    }
    let end = find_tag_end(all, position)?;
    let tag = &all[position..=end];
    attribute(tag, "xml:lang").or_else(|| attribute(tag, "lang"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> &'static str {
        r##"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:ebuttm="urn:ebu:tt:metadata" ttp:timeBase="media" ttp:cellResolution="40 24" xml:lang="ar">
  <head>
    <metadata>
      <ebuttm:documentMetadata>
        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>
      </ebuttm:documentMetadata>
    </metadata>
    <styling>
      <style xml:id="defaultStyle" tts:fontSize="1c 1c"/>
      <style xml:id="textRed" tts:color="#ff0000"/>
      <style xml:id="italicStyle" tts:fontStyle="italic"/>
      <style xml:id="boxStyle" tts:backgroundColor="#000000"/>
      <style xml:id="textLeft" tts:textAlign="left"/>
    </styling>
    <layout>
      <region xml:id="bottom" tts:origin="10% 10%" tts:extent="80% 80%" tts:displayAlign="after"/>
      <region xml:id="rowRegion20" tts:origin="0% 83.333%" tts:extent="100% 16.667%" tts:displayAlign="before"/>
    </layout>
  </head>
  <body style="defaultStyle">
    <div>
      <p xml:id="sub1" begin="00:00:01.000" end="00:00:04.500" region="bottom">
        <span>Hello</span><br/>
        <span style="textRed italicStyle boxStyle">مرحبا</span>
      </p>
      <p xml:id="sub2" begin="00:00:05.000" dur="00:00:02.000" region="rowRegion20" style="textLeft" xml:lang="ar">
        <span style="italicStyle">Second cue</span>
      </p>
    </div>
  </body>
</tt>"##
    }

    #[test]
    fn an_ebu_tt_part_one_document_reads_its_text_styles_and_rows() {
        let format = EbuTt;
        assert!(format.is_mine(&lines(sample()), "a.xml"));
        assert!(!format.is_mine(&lines(sample()), "a.txt"));
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(sample()), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "Hello\n<box><font color=\"#ff0000\"><i>مرحبا</i></font></box>"
        );
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].language, "ar");
        assert_eq!(subtitle.paragraphs[1].text, "{\\an1}<i>Second cue</i>");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 7000.0);
        assert_eq!(subtitle.paragraphs[1].margin_v, "20");
        assert_eq!(subtitle.paragraphs[1].region, "rowRegion20");
    }

    #[test]
    fn a_round_trip_keeps_the_marker_times_styles_and_row_region() {
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(sample()), "a.xml")
            .unwrap();
        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.contains("<ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>")
        );
        assert!(written.contains("xml:id=\"rowRegion20\""));
        assert!(written.contains("begin=\"00:00:01.000\" end=\"00:00:04.500\""));
        assert!(written.contains("<span style=\"textRed boxStyle italicStyle\">مرحبا</span>"));
        assert!(written.contains("<span style=\"italicStyle\">Second cue</span>"));

        let mut reread = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(reread.paragraphs[1].text, subtitle.paragraphs[1].text);
        assert_eq!(reread.paragraphs[1].margin_v, "20");
        assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 5000.0);
        assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 7000.0);
    }

    #[test]
    fn detection_rejects_the_distribution_profile_and_other_xml() {
        let distribution = sample()
            .replace(
                "<ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>",
                "",
            )
            .replace(
                "xmlns:ebuttm=\"urn:ebu:tt:metadata\"",
                "xmlns:ebutts=\"urn:ebu:tt:style\"",
            )
            .replace(
                "<tt ",
                "<tt xmlns:ebutts=\"urn:ebu:tt:style\" xmlns:ebuttdt=\"urn:ebu:tt:datatypes\" ",
            );
        assert!(!EbuTt.is_mine(&lines(&distribution), "a.xml"));
        assert!(!EbuTt.is_mine(
            &lines(
                "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\">x</p></body></tt>"
            ),
            "a.ttml"
        ));
        assert!(!EbuTt.is_mine(&lines("<root>not XML at all</root>"), "a.xml"));
    }

    #[test]
    fn hostile_times_and_a_truncated_document_are_errors_not_panics() {
        let broken = sample().replace(
            "begin=\"00:00:01.000\"",
            "begin=\"99999999999999999999:00:00.000\"",
        );
        let mut subtitle = Subtitle::empty();
        // The second cue still loads; the hostile field is skipped rather than
        // overflowing.
        EbuTt
            .load_subtitle(&mut subtitle, &lines(&broken), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(subtitle.paragraphs[0].text.contains("Second cue"));

        let only_hostile = "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ebuttm=\"urn:ebu:tt:metadata\"><head><metadata><ebuttm:documentMetadata><ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion></ebuttm:documentMetadata></metadata></head><body><div><p begin=\"99999999999999999999:00:00.000\" end=\"1s\">x</p></div></body></tt>";
        let mut subtitle = Subtitle::empty();
        assert!(
            EbuTt
                .load_subtitle(&mut subtitle, &lines(only_hostile), "a.xml")
                .is_err()
        );
        assert!(
            EbuTt
                .load_subtitle(
                    &mut subtitle,
                    &lines("<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\">x"),
                    "a.xml"
                )
                .is_err()
        );
    }

    #[test]
    fn unicode_line_breaks_and_inline_whitespace_survive() {
        let source = sample().replace(
            "        <span>Hello</span><br/>\n        <span style=\"textRed italicStyle boxStyle\">مرحبا</span>",
            "        <span>Hello\n        world</span><br/><span>مرحبا &amp; goodbye</span>",
        );
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Hello world\nمرحبا & goodbye");
    }

    #[test]
    fn alignment_prefixes_become_regions_and_come_back() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "{\\an9}top right",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("region=\"top\""));
        assert!(written.contains("style=\"textRight\""));
        let mut reread = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "{\\an9}top right");
    }

    #[test]
    fn english_and_arabic_round_trip_through_the_writer() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<i>مرحبا</i> & <b>world</b>",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs[0].language = "ar".to_string();
        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<span style=\"italicStyle\">مرحبا</span>"));
        assert!(written.contains("> &amp; <"));
        let mut reread = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "<i>مرحبا</i> & <b>world</b>");
    }

    #[test]
    fn document_metadata_and_teletext_page_survive_a_round_trip() {
        let source = sample()
            .replace(
                "        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>",
                "        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>\n\
                 <ebuttm:documentOriginalProgrammeTitle>Plan &amp; &lt;Test&gt;</ebuttm:documentOriginalProgrammeTitle>\n\
                 <ebuttm:documentTranslatorsName>Jane \"JJ\" Doe</ebuttm:documentTranslatorsName>\n\
                 <ebuttm:documentCreationDate>2026-12-19</ebuttm:documentCreationDate>\n\
                 <ebuttm:documentRevisionNumber>3</ebuttm:documentRevisionNumber>",
            )
            .replace(
                "      </ebuttm:documentMetadata>",
                "      </ebuttm:documentMetadata>\n\
                 <sem:teletext page=\"123\" language=\"en\" type=\"hearing-impaired\"/>",
            );
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
            .unwrap();

        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.contains(
                "<ebuttm:documentOriginalProgrammeTitle>Plan &amp; &lt;Test&gt;</ebuttm:documentOriginalProgrammeTitle>"
            ),
            "{written}"
        );
        assert!(
            written.contains(
                "<ebuttm:documentTranslatorsName>Jane \"JJ\" Doe</ebuttm:documentTranslatorsName>"
            ),
            "{written}"
        );
        assert!(
            written
                .contains("<ebuttm:documentCreationDate>2026-12-19</ebuttm:documentCreationDate>"),
            "{written}"
        );
        assert!(
            written.contains("<ebuttm:documentRevisionNumber>3</ebuttm:documentRevisionNumber>"),
            "{written}"
        );
        assert!(
            written
                .contains("<sem:teletext page=\"123\" language=\"en\" type=\"hearing-impaired\"/>"),
            "{written}"
        );
        // A second round trip does not duplicate the fields.
        let mut again = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut again, &lines(&written), "a.xml")
            .unwrap();
        let rewritten = EbuTt.to_text(&again, String::new()).unwrap();
        assert_eq!(
            rewritten.matches("<ebuttm:documentCreationDate>").count(),
            1
        );
        assert_eq!(rewritten.matches("<sem:teletext").count(), 1);
    }

    #[test]
    fn malformed_metadata_is_ignored_and_its_markup_is_escaped() {
        let source = sample().replace(
            "        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>",
            "        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>\n\
             <ebuttm:documentPublisher><script>alert(1)</script></ebuttm:documentPublisher>\n\
             <sem:teletext page=\"12\" language=\"en\"/>",
        );
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
            .unwrap();
        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{written}"
        );
        assert!(!written.contains("<script"), "{written}");
        // A page outside the DVB teletext range is not written back.
        assert!(!written.contains("<sem:teletext"), "{written}");

        let truncated = sample().replace(
            "      </ebuttm:documentMetadata>",
            "<ebuttm:documentEditorsName>unfinished",
        );
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(&truncated), "a.xml")
            .unwrap();
        let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
        assert!(!written.contains("unfinished"), "{written}");
    }

    #[test]
    fn a_double_height_source_seeds_the_default_style_but_a_fresh_one_does_not() {
        for declaration in ["1c 2c", "100% 200%"] {
            let source = sample().replace(
                "<style xml:id=\"defaultStyle\" tts:fontSize=\"1c 1c\"/>",
                &format!("<style xml:id=\"defaultStyle\" tts:fontSize=\"{declaration}\"/>"),
            );
            let mut subtitle = Subtitle::empty();
            EbuTt
                .load_subtitle(&mut subtitle, &lines(&source), "a.xml")
                .unwrap();
            let written = EbuTt.to_text(&subtitle, String::new()).unwrap();
            assert!(
                written.contains("tts:fontSize=\"1c 2c\""),
                "{declaration}: {written}"
            );
        }

        let mut fresh = Subtitle::empty();
        fresh.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = EbuTt.to_text(&fresh, String::new()).unwrap();
        assert!(written.contains("tts:fontSize=\"1c 1c\""), "{written}");
    }

    fn document_with(styling: &str, cue: &str) -> String {
        format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:ebuttm="urn:ebu:tt:metadata" ttp:timeBase="media" ttp:cellResolution="40 24" xml:lang="en">
  <head>
    <metadata>
      <ebuttm:documentMetadata>
        <ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion>
      </ebuttm:documentMetadata>
    </metadata>
    <styling>
{styling}
    </styling>
  </head>
  <body>
    <div>
      <p begin="00:00:01.000" end="00:00:02.000">{cue}</p>
    </div>
  </body>
</tt>"##
        )
    }

    fn first_cue_text(source: &str) -> String {
        let mut subtitle = Subtitle::empty();
        EbuTt
            .load_subtitle(&mut subtitle, &lines(source), "a.xml")
            .unwrap();
        subtitle.paragraphs[0].text.clone()
    }

    #[test]
    fn later_style_references_and_inline_attributes_win() {
        let styling = r##"      <style xml:id="redStyle" tts:color="#f00"/>
      <style xml:id="blueStyle" tts:color="blue"/>
      <style xml:id="italicStyle" tts:fontStyle="italic"/>"##;
        let text = first_cue_text(&document_with(
            styling,
            r#"<span style="redStyle blueStyle italicStyle">later wins</span>"#,
        ));
        assert_eq!(text, "<font color=\"#0000ff\"><i>later wins</i></font>");

        let text = first_cue_text(&document_with(
            styling,
            r##"<span style="redStyle" tts:color="#0f0" tts:fontStyle="italic">inline wins</span>"##,
        ));
        assert_eq!(text, "<font color=\"#00ff00\"><i>inline wins</i></font>");
    }

    #[test]
    fn style_chains_resolve_parent_before_child_and_stop_on_cycles_and_depth() {
        let styling = r##"      <style xml:id="base" tts:color="#ff0000" tts:fontStyle="italic"/>
      <style xml:id="child" style="base" tts:color="#0000ff"/>
      <style xml:id="grandchild" style="child" tts:fontWeight="bold"/>"##;
        let text = first_cue_text(&document_with(
            styling,
            r#"<span style="grandchild">chained</span>"#,
        ));
        assert_eq!(text, "<font color=\"#0000ff\"><i><b>chained</b></i></font>");

        let cycle = r##"      <style xml:id="a" style="b" tts:color="#ff0000"/>
      <style xml:id="b" style="a" tts:color="#0000ff"/>"##;
        let text = first_cue_text(&document_with(cycle, r#"<span style="a">cycle</span>"#));
        assert_eq!(text, "<font color=\"#ff0000\">cycle</font>");

        let deep = r##"      <style xml:id="d1" tts:color="#ff0000"/>
      <style xml:id="d2" style="d1" tts:fontStyle="italic"/>
      <style xml:id="d3" style="d2" tts:fontWeight="bold"/>
      <style xml:id="d4" style="d3" tts:textDecoration="underline"/>"##;
        let text = first_cue_text(&document_with(deep, r#"<span style="d4">bounded</span>"#));
        assert_eq!(text, "<i><b><u>bounded</u></b></i>");
    }

    #[test]
    fn colour_spellings_normalize_to_six_digit_hex() {
        assert_eq!(normalize_color("#abc").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_color("#FF00AA").as_deref(), Some("#ff00aa"));
        assert_eq!(normalize_color("Blue").as_deref(), Some("#0000ff"));
        assert_eq!(normalize_color("white").as_deref(), Some("#ffffff"));
        assert_eq!(normalize_color("#12345"), None);
        assert_eq!(normalize_color("chartreuse"), None);
    }
}
