//! The D-Cinema Interop and SMPTE (2007/2010/2014) XML subtitle formats.
//!
//! | Rust type | C# class | C# name | root element |
//! |---|---|---|---|
//! | [`DCinemaInterop`] | `DCinemaInterop` | D-Cinema interop | `DCSubtitle` |
//! | [`DCinemaSmpte2007`] | `DCinemaSmpte2007` | D-Cinema SMPTE 2007 | `SubtitleReel` |
//! | [`DCinemaSmpte2010`] | `DCinemaSmpte2010` | D-Cinema SMPTE 2010 | `SubtitleReel` |
//! | [`DCinemaSmpte2014`] | `DCinemaSmpte2014` | D-Cinema SMPTE 2014 | `SubtitleReel` |
//!
//! The nested [`dcinema_edit_rate`] module is the port of the C#
//! `DCinemaEditRate` helper (standard values, strict rational parsing and the
//! valid-or-default normalization). The three SMPTE readers share the
//! frame-clock machinery and differ in namespace, load colour conversion and
//! the quirks noted below; each reader rejects the other two namespaces, as
//! the C# readers do.
//!
//! ## Detection
//!
//! - Interop: the root element is `DCSubtitle` and at least one `Subtitle`
//!   descendant carries parseable `TimeIn` / `TimeOut` attributes.
//! - SMPTE 2007/2010/2014: the document contains neither of the other two
//!   DCST namespaces, the root element's local name is `SubtitleReel` (a
//!   `dcst:` prefix is stripped, as in C#), and at least one parseable
//!   `Subtitle` exists. A namespace-less `SubtitleReel` document is claimed
//!   by all three readers, as in C#; registry order resolves it to 2007.
//!
//! Both roots are specific enough that unrelated XML (TTML, FCP XML,
//! Matroska chapters, Premiere projects) is rejected, and the two formats
//! reject each other's documents.
//!
//! ## Times and edit rates
//!
//! - Interop times are `hh:mm:ss:ttt` where the fourth field counts
//!   quarter-milliseconds (`ms / 4` on write, `field * 4` capped at 999 on
//!   read). A `.` before the fourth field switches the reader to the C#
//!   decimal branch: the field is padded on the right to three digits, so
//!   `00:00:01.5` is 1500 ms while a comma field keeps the `* 4` rule.
//! - SMPTE times (2007/2010/2014) are true frame counts at the reel rate.
//!   On load the
//!   `TimeCodeRate` element wins over `EditRate`, exactly as in C#
//!   (`_frameRate` is overwritten by the time-code rate); with neither, the
//!   rate is 24 fps. `MsToFramesMaxFrameRate` rounding (ties to even via
//!   C#'s default `Math.Round`) and its frame-rate cap are reproduced.
//! - On write the port couples the declared `EditRate` / `TimeCodeRate` to
//!   the conversion rate, so header and cue timecodes always agree. A fresh
//!   document (no usable header values) declares `24 1` / `24` and converts
//!   at 24 fps - the 24 fps branch of `DCinemaEditRate.ToValidOrDefault`
//!   and the properties-dialog default.
//!
//! ## Alignment and styles
//!
//! SSA/ASS alignment tags (`{\an1}` … `{\an9}` and the legacy `{\a…}`
//! spellings) map to `HAlign` / `VAlign` / `VPosition` exactly as in C#,
//! including the `HPosition="10"` written only for left/right alignment and
//! the per-line `VPosition` step of `round(fontSize / 7.4)` from the bottom
//! margin 8 (bottom), 8 (top) or a negative half-height (center). On load,
//! `Text` elements are regrouped by their `VPosition` string; bottom-aligned
//! cues are ordered by descending position, all others ascending, and a
//! single resulting `{\an…}` prefix is kept on the first line (Interop also
//! strips the prefix from continuation lines, as in C#).
//!
//! `Font` runs inside a `Text` become `<i>`, `<b>`, `<font color="…">` and
//! the Interop `<non-italic>` marker, following the C# branch order
//! (italic, then non-italic, then bold, then colour). That order is a C#
//! limitation the port reproduces: a run that is italic *and* bold reloads
//! as italic only. Colour conversion differs per format on load (Interop
//! and SMPTE 2010/2014 rotate an 8-digit `AARRGGBB` value to `#RRGGBBAA`;
//! SMPTE 2007 lower-cases and prefixes `#`), while the writer shares the
//! C# `GetDCinemaColorString`
//! normalization to uppercase `AARRGGBB`. Parent-`Font` italic/bold wrapping
//! and `DCinemaInterop.FixInvalidItalicTags` (including the upstream
//! mixed-italic-keeps-colour case) are ported, ending in the crate's
//! `HtmlUtil.FixInvalidItalicTags` port where C# applies it.
//!
//! ## Documented differences from C#
//!
//! - There is no process-wide `SubtitleSettings`. Writer defaults come from
//!   the C# settings constructors and `InitializeDCinemaSettings`
//!   (font size 42, white on border black, bottom margin 8, fade times 0,
//!   `Arial.ttf` / `Font1` for Interop, the SMPTE load-font UUID /
//!   `theFontId` for the SMPTE variants). Fields the C# loader actually
//!   round-trips
//!   through settings (subtitle/movie/reel/language/font attributes,
//!   SMPTE edit/time-code rates and start time) are recovered from
//!   `Subtitle.header` on write; the main-font `Italic` / `Underlined` /
//!   `Script` (Interop) and `Weight` (SMPTE) attributes stay at the C#
//!   writer's template constants, because the C# loaders never read them.
//! - Language auto-detection (`AutoDetectGoogleLanguage`) is not reproduced:
//!   a fresh Interop document says `English`, a fresh SMPTE document `en`.
//! - A fresh SMPTE `IssueDate` is the C# template's fixed timestamp instead
//!   of `DateTime.Now` (`2012-06-26T12:33:59.000-00:00` for 2007/2010,
//!   `2012-06-26T12:33:59` for 2014, whose writer also truncates a reused
//!   issue date to 19 characters, as in C#).
//! - The 2010 loader's parent-bold copy bug is reproduced: a bold parent
//!   `Font` wraps a cue with no `{\an…}` prefix in `<i>` instead of `<b>`
//!   (2007/2014 wrap in `<b>`), and 2010 also trims trailing whitespace
//!   from a cue's final line and honours a `Font` directly under
//!   `Subtitle`, where 2007/2014 append its inner text plainly. The 2014
//!   writer's misspelled `bold` attribute in its `</font></b>` path is not
//!   reproduced; this writer emits `Weight="bold"` there, which every
//!   reader (including C# 2014's) understands.
//! - Fresh identifiers are derived from the core `Guid` counter instead of
//!   `Guid.NewGuid`, and a header identifier is preserved on re-save where
//!   C# (with auto-generate on) would mint a new one.
//! - The C# writer's `ZPosition` (settings default 0, emitted only for a
//!   non-default setting) is never emitted, and its whitespace-collapsing
//!   string replacements are not reproduced; the emitted XML is the same
//!   document shape with compact `Text` content.
//! - The SMPTE writer's post-pass `FixDcsTextSameLine` is not applied: this
//!   writer inserts no whitespace inside `Text`, so there is nothing to
//!   trim, and intentional leading/trailing spaces in a run survive where
//!   the C# regex would eat them. XSD validation of the SMPTE output
//!   (the C# `Errors` property) has no equivalent here.
//! - The XML reader is the crate's bounded, hand-written scanner: no DTD or
//!   external entities (no XXE surface), element prefixes are stripped to
//!   local names, CDATA is unwrapped, comments and processing instructions
//!   are dropped, and malformed or truncated documents (unclosed elements,
//!   mismatched tags, multiple roots, nesting past the bound) fail the
//!   whole load instead of recovering. Attribute *names* are matched
//!   case-insensitively (a superset of C#'s exact `TimeIn` lookup, and the
//!   `VPosition` / `Vposition` variants C# already tolerates); element
//!   names stay case-sensitive. Detection additionally requires the exact
//!   root element and at least one cue with parseable times, where C#
//!   accepts any root containing the marker text and any `Subtitle`.
//! - A cue whose final text is empty is skipped on load (C# adds a blank
//!   paragraph). The Interop writer also skips empty-text paragraphs, as
//!   C# does; the SMPTE writer writes them as a single-space `Text`, as
//!   C# does.
//! - Empty or unconvertible `Font` colours are dropped on load and write
//!   instead of being emitted verbatim (C# passes some garbage values
//!   through). The writer's colour parser accepts three-digit hex shorthand
//!   and the sixteen HTML colour names; C# delegates names to
//!   `ColorTranslator` and keeps the raw string on failure.
//! - Times must be exactly four unsigned decimal fields; overflow,
//!   negative, non-finite or out-of-range values reject the cue (or the
//!   whole write) with a typed error instead of throwing per cue.
//! - `Subtitle.header` stores the joined input lines; C# stores the
//!   namespace-stripped `OuterXml`. The writer parses either form.
//! - Line breaks are normalized to `\n` (the C# `Environment.NewLine` on
//!   the platforms its tests run on).

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::scc_html::fix_invalid_italic_tags as html_fix_invalid_italic_tags;
use crate::text::{decode_html_entities, remove_ssa_tags, split_lines, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The largest number of XML elements one document may contribute.
const MAX_ELEMENTS: usize = 100_000;
/// The deepest XML nesting one document may contribute.
const MAX_DEPTH: usize = 256;
/// The largest number of cues one load may contribute.
const MAX_CUES: usize = 100_000;
/// The longest header scalar (title, language, …) the writer will reuse.
const MAX_SCALAR_CHARS: usize = 4096;
/// The C# settings default D-Cinema font size.
const DEFAULT_FONT_SIZE: i32 = 42;
/// The C# settings default bottom margin (`DCinemaBottomMargin = 8`).
const BOTTOM_MARGIN: i64 = 8;
/// The Interop template's load-font URI (`DCinemaFontFile` default).
const INTEROP_FONT_URI: &str = "Arial.ttf";
/// The SMPTE template's load-font resource (`DCinemaLoadFontResource`).
const SMPTE_FONT_URI: &str = "urn:uuid:3dec6dc0-39d0-498d-97d0-928d2eb78391";
/// The SMPTE 2007 DCST namespace.
const NS_2007: &str = "http://www.smpte-ra.org/schemas/428-7/2007/DCST";
/// The SMPTE 2010 DCST namespace (the other SMPTE readers reject it, as in C#).
const NS_2010: &str = "http://www.smpte-ra.org/schemas/428-7/2010/DCST";
/// The SMPTE 2014 DCST namespace (the other SMPTE readers reject it, as in C#).
const NS_2014: &str = "http://www.smpte-ra.org/schemas/428-7/2014/DCST";
/// The fixed template issue date used for a fresh 2007/2010 document.
const DEFAULT_ISSUE_DATE: &str = "2012-06-26T12:33:59.000-00:00";
/// The fixed template issue date used for a fresh 2014 document.
const DEFAULT_ISSUE_DATE_2014: &str = "2012-06-26T12:33:59";

/// Port of the C# `DCinemaEditRate` helper: a rational edit rate written as
/// two space-separated positive integers (`"24 1"`).
pub mod dcinema_edit_rate {
    /// Composition edit rates for a DCP: 24 and 48 (SMPTE ST 429-2) plus
    /// 25, 30, 50 and 60 (SMPTE ST 429-13 / ST 428-11).
    pub const STANDARD_VALUES: [&str; 6] = ["24 1", "48 1", "25 1", "30 1", "50 1", "60 1"];
    /// Time-code rates matching [`STANDARD_VALUES`].
    pub const STANDARD_TIME_CODE_RATES: [&str; 6] = ["24", "25", "30", "48", "50", "60"];

    /// Parse `"numerator denominator"` where both are positive `i32`s.
    ///
    /// Mirrors C#'s `NumberStyles.None` parsing: unsigned decimal digits
    /// only, split on spaces and tabs with empty fields removed.
    pub fn try_parse(edit_rate: &str) -> Option<(i32, i32)> {
        let mut parts = edit_rate.split([' ', '\t']).filter(|part| !part.is_empty());
        let numerator = parse_positive(parts.next()?)?;
        let denominator = parse_positive(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some((numerator, denominator))
    }

    /// Digits only, no sign, fitting `i32`, greater than zero.
    fn parse_positive(text: &str) -> Option<i32> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let value: i32 = text.parse().ok()?;
        (value > 0).then_some(value)
    }

    /// Whether the value is one of the standard D-Cinema composition rates.
    pub fn is_standard(edit_rate: &str) -> bool {
        let Some((numerator, denominator)) = try_parse(edit_rate) else {
            return false;
        };
        STANDARD_VALUES.contains(&format!("{numerator} {denominator}").as_str())
    }

    /// The edit rate to write: the given value normalized to `"n d"` when
    /// well-formed, otherwise `"24 1"` for a 24 fps project and `"25 1"`
    /// for anything else. A non-finite `current_frame_rate` takes the
    /// `"25 1"` branch, as in C#.
    pub fn to_valid_or_default(edit_rate: &str, current_frame_rate: f64) -> String {
        if let Some((numerator, denominator)) = try_parse(edit_rate) {
            return format!("{numerator} {denominator}");
        }
        if (current_frame_rate - 24.0).abs() < 0.01 {
            "24 1".to_string()
        } else {
            "25 1".to_string()
        }
    }
}

/// D-Cinema Interop (`DCSubtitle`) — the C# `DCinemaInterop` format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DCinemaInterop;

/// D-Cinema SMPTE 2007 (`SubtitleReel`) — the C# `DCinemaSmpte2007` format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DCinemaSmpte2007;

/// D-Cinema SMPTE 2010 (`SubtitleReel`) — the C# `DCinemaSmpte2010` format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DCinemaSmpte2010;

/// D-Cinema SMPTE 2014 (`SubtitleReel`) — the C# `DCinemaSmpte2014` format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DCinemaSmpte2014;

/// Which of the formats a shared helper is serving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Interop,
    Smpte2007,
    Smpte2010,
    Smpte2014,
}

impl Kind {
    const fn root_name(self) -> &'static str {
        match self {
            Self::Interop => "DCSubtitle",
            Self::Smpte2007 | Self::Smpte2010 | Self::Smpte2014 => "SubtitleReel",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Interop => "D-Cinema interop",
            Self::Smpte2007 => "D-Cinema SMPTE 2007",
            Self::Smpte2010 => "D-Cinema SMPTE 2010",
            Self::Smpte2014 => "D-Cinema SMPTE 2014",
        }
    }

    /// The DCST namespace of an SMPTE kind; empty for Interop.
    const fn namespace(self) -> &'static str {
        match self {
            Self::Interop => "",
            Self::Smpte2007 => NS_2007,
            Self::Smpte2010 => NS_2010,
            Self::Smpte2014 => NS_2014,
        }
    }

    /// Whether this kind is one of the SMPTE `SubtitleReel` variants.
    const fn is_smpte(self) -> bool {
        !matches!(self, Self::Interop)
    }

    /// Whether `all` carries either of the other SMPTE DCST namespaces,
    /// which each C# SMPTE reader rejects outright.
    fn has_foreign_namespace(self, all: &str) -> bool {
        self.is_smpte()
            && [NS_2007, NS_2010, NS_2014]
                .iter()
                .any(|namespace| *namespace != self.namespace() && all.contains(namespace))
    }
}

// ========================================================================
// Bounded XML scanner
// ========================================================================

/// One XML element in the bounded, strictly nested document tree.
#[derive(Clone, Debug)]
struct Element {
    /// Local name with any namespace prefix stripped, case preserved.
    name: String,
    tag_start: usize,
    tag_end: usize,
    content_start: usize,
    content_end: usize,
    node_end: usize,
    parent: Option<usize>,
    children: Vec<usize>,
}

/// The bounded, entity-limited XML tree used by both readers.
#[derive(Debug)]
struct Document {
    all: String,
    elements: Vec<Element>,
    root: Option<usize>,
}

impl Document {
    /// Parse the joined document, or `None` when it is not one well-nested
    /// XML document within the bounds (unterminated tag, mismatched or
    /// unclosed elements, a second root, too many elements or too deep).
    fn parse(all: &str) -> Option<Self> {
        let mut document = Self {
            all: all.to_string(),
            elements: Vec::new(),
            root: None,
        };
        let mut stack: Vec<usize> = Vec::new();
        let mut position = 0usize;

        while position < document.all.len() {
            let Some(relative) = document.all[position..].find('<') else {
                break;
            };
            let tag_start = position + relative;
            let next = document.all.as_bytes().get(tag_start + 1).copied();
            match next {
                Some(b'!') => {
                    position = skip_non_element(&document.all, tag_start)?;
                }
                Some(b'?') => {
                    position = skip_processing_instruction(&document.all, tag_start)?;
                }
                Some(b'/') => {
                    let tag_end = find_tag_end(&document.all, tag_start)?;
                    let name = element_name(&document.all[tag_start + 1..tag_end]);
                    if name.is_empty() || !valid_element_name(&name) {
                        return None;
                    }
                    let top = stack.pop()?;
                    if document.elements[top].name != name {
                        return None;
                    }
                    document.elements[top].content_end = tag_start;
                    document.elements[top].node_end = tag_end + 1;
                    position = tag_end + 1;
                }
                _ => {
                    let tag_end = find_tag_end(&document.all, tag_start)?;
                    let name = element_name(&document.all[tag_start + 1..tag_end]);
                    if name.is_empty() || !valid_element_name(&name) {
                        return None;
                    }
                    let self_closing = document.all[tag_start..=tag_end]
                        .trim_end_matches('>')
                        .trim_end()
                        .ends_with('/');
                    if document.elements.len() >= MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                        return None;
                    }
                    let parent = stack.last().copied();
                    if parent.is_none() && document.root.is_some() {
                        return None;
                    }
                    let index = document.elements.len();
                    document.elements.push(Element {
                        name,
                        tag_start,
                        tag_end,
                        content_start: tag_end + 1,
                        content_end: tag_end + 1,
                        node_end: tag_end + 1,
                        parent,
                        children: Vec::new(),
                    });
                    match parent {
                        Some(parent) => document.elements[parent].children.push(index),
                        None => document.root = Some(index),
                    }
                    if !self_closing {
                        stack.push(index);
                    }
                    position = tag_end + 1;
                }
            }
        }

        if !stack.is_empty() {
            return None;
        }
        document.root?;
        Some(document)
    }

    /// The root element index.
    fn root_index(&self) -> Option<usize> {
        self.root
    }

    /// The root element's local name.
    fn root_name(&self) -> Option<&str> {
        self.root.map(|index| self.elements[index].name.as_str())
    }

    /// One attribute of an element, entity-decoded. Names match ASCII
    /// case-insensitively, covering both the Interop (`VPosition`) and the
    /// SMPTE (`Vposition`) spellings with one lookup.
    fn attr(&self, index: usize, name: &str) -> Option<String> {
        let element = self.elements.get(index)?;
        let tag = self.all.get(element.tag_start..=element.tag_end)?;
        attribute(tag, name).map(decode_html_entities)
    }

    /// Direct children with an exact local name.
    fn children(&self, index: usize, name: &str) -> Vec<usize> {
        self.elements
            .get(index)
            .map(|element| {
                element
                    .children
                    .iter()
                    .copied()
                    .filter(|child| self.elements[*child].name == name)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every descendant with an exact local name, in document order.
    fn descendants(&self, index: usize, name: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let Some(element) = self.elements.get(index) else {
            return found;
        };
        let mut pending: Vec<usize> = element.children.iter().rev().copied().collect();
        while let Some(current) = pending.pop() {
            if self.elements[current].name == name {
                found.push(current);
            }
            pending.extend(self.elements[current].children.iter().rev().copied());
        }
        found
    }

    /// The decoded text content of an element, descendants included.
    fn inner_text(&self, index: usize) -> String {
        let Some(element) = self.elements.get(index) else {
            return String::new();
        };
        let mut output = String::new();
        let mut cursor = element.content_start;
        for child in &element.children {
            let child_element = &self.elements[*child];
            if cursor < child_element.tag_start {
                output.push_str(&decode_segment(&self.all[cursor..child_element.tag_start]));
            }
            output.push_str(&self.inner_text(*child));
            cursor = child_element.node_end.min(element.content_end);
        }
        if cursor < element.content_end {
            output.push_str(&decode_segment(&self.all[cursor..element.content_end]));
        }
        output
    }

    /// The element's raw markup, start tag through end tag.
    fn outer(&self, index: usize) -> String {
        self.elements
            .get(index)
            .and_then(|element| self.all.get(element.tag_start..element.node_end))
            .unwrap_or_default()
            .to_string()
    }

    /// The text of the first direct child with this local name.
    fn direct_text(&self, parent: usize, name: &str) -> Option<String> {
        let child = self.children(parent, name).into_iter().next()?;
        Some(self.inner_text(child))
    }
}

/// One node inside a `Text` element, in document order.
enum ChildItem {
    Element(usize),
    Text(String),
}

/// The ordered content items of an element (elements and text runs).
fn child_items(document: &Document, index: usize) -> Vec<ChildItem> {
    let mut items = Vec::new();
    let Some(element) = document.elements.get(index) else {
        return items;
    };
    let content_end = element.content_end;
    let mut cursor = element.content_start;
    for child in &element.children {
        let child_element = &document.elements[*child];
        if cursor < child_element.tag_start {
            items.push(ChildItem::Text(decode_segment(
                &document.all[cursor..child_element.tag_start],
            )));
        }
        items.push(ChildItem::Element(*child));
        cursor = child_element.node_end.min(content_end);
    }
    if cursor < content_end {
        items.push(ChildItem::Text(decode_segment(
            &document.all[cursor..content_end],
        )));
    }
    items
}

/// Skip a comment, CDATA section or declaration; `None` when unterminated.
fn skip_non_element(all: &str, start: usize) -> Option<usize> {
    if all[start..].starts_with("<!--") {
        let end = all[start + 4..].find("-->")?;
        return Some(start + 4 + end + 3);
    }
    if all[start..].starts_with("<![CDATA[") {
        let end = all[start + 9..].find("]]>")?;
        return Some(start + 9 + end + 3);
    }
    find_tag_end(all, start).map(|end| end + 1)
}

/// Skip a processing instruction; `None` when unterminated.
fn skip_processing_instruction(all: &str, start: usize) -> Option<usize> {
    let end = all[start + 2..].find("?>")?;
    Some(start + 2 + end + 2)
}

/// The local name inside a tag: any namespace prefix stripped, case kept.
fn element_name(inside: &str) -> String {
    let inside = inside.trim_start().trim_start_matches('/');
    let name = inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/')
        .next()
        .unwrap_or("");
    name.rsplit(':').next().unwrap_or(name).to_string()
}

/// Whether a local name can start an element (letter or `_`, then name chars).
fn valid_element_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => {
            (first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        }
        None => false,
    }
}

/// Decode a raw text segment: entities resolved, CDATA unwrapped, comments
/// and processing instructions dropped.
fn decode_segment(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(offset) = rest.find('<') {
        output.push_str(&decode_html_entities(&rest[..offset]));
        let tail = &rest[offset..];
        if let Some(stripped) = tail.strip_prefix("<!--") {
            match stripped.find("-->") {
                Some(end) => rest = &stripped[end + 3..],
                None => return output,
            }
        } else if let Some(stripped) = tail.strip_prefix("<![CDATA[") {
            match stripped.find("]]>") {
                Some(end) => {
                    output.push_str(&stripped[..end]);
                    rest = &stripped[end + 3..];
                }
                None => return output,
            }
        } else if let Some(stripped) = tail.strip_prefix("<?") {
            match stripped.find("?>") {
                Some(end) => rest = &stripped[end + 2..],
                None => return output,
            }
        } else if tail.starts_with("<!") {
            match find_tag_end(tail, 0) {
                Some(end) => rest = &tail[end + 1..],
                None => return output,
            }
        } else {
            output.push('<');
            rest = &tail[1..];
        }
    }
    output.push_str(&decode_html_entities(rest));
    output
}

// ========================================================================
// Timecodes
// ========================================================================

/// One unsigned decimal field, saturating instead of overflowing.
fn parse_field(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(text.bytes().fold(0i64, |accumulated, byte| {
        accumulated
            .saturating_mul(10)
            .saturating_add(i64::from(byte - b'0'))
    }))
}

/// Split `hh:mm:ss:ff` into its four fields and the separators before
/// fields 2–4 (the Interop reader's `.` branch keys off the last one).
fn split_time_fields(text: &str) -> Option<([i64; 4], [char; 4], [usize; 4])> {
    let mut fields: Vec<&str> = Vec::new();
    let mut separators: Vec<char> = Vec::new();
    let mut current = 0usize;
    for (offset, character) in text.char_indices() {
        if matches!(character, ':' | '.' | ',') {
            fields.push(&text[current..offset]);
            separators.push(character);
            current = offset + character.len_utf8();
        }
    }
    fields.push(&text[current..]);
    if fields.len() != 4 {
        return None;
    }
    let values = [
        parse_field(fields[0])?,
        parse_field(fields[1])?,
        parse_field(fields[2])?,
        parse_field(fields[3])?,
    ];
    let lengths = [
        fields[0].trim().len(),
        fields[1].trim().len(),
        fields[2].trim().len(),
        fields[3].trim().len(),
    ];
    Some((
        values,
        [':', separators[0], separators[1], separators[2]],
        lengths,
    ))
}

/// `hh`, `mm`, `ss`, `ms` into a checked total millisecond value.
fn total_millis(hours: i64, minutes: i64, seconds: i64, millis: i64) -> Option<f64> {
    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)?;
    if total < 0 || total as f64 > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(total as f64)
}

/// The Interop timecode reader: fourth field × 4, or the C# decimal branch
/// (pad right to three digits) when the last separator is `.`; capped at 999.
fn parse_interop_time(text: &str) -> Option<f64> {
    let (values, separators, lengths) = split_time_fields(text.trim())?;
    let millis = if separators[3] == '.' {
        let scale = [1i64, 10, 100, 1][lengths[3].min(3)];
        let padded = values[3].saturating_mul(scale);
        cap_millis_999(padded)
    } else {
        cap_millis_999(values[3].saturating_mul(4))
    };
    total_millis(values[0], values[1], values[2], millis)
}

/// The SMPTE (2007/2010/2014) frame-count reader at `frame_rate`, capped
/// at 999 ms.
fn parse_smpte_time(text: &str, frame_rate: f64) -> Option<f64> {
    if !frame_rate.is_finite() || frame_rate <= 0.0 {
        return None;
    }
    let (values, _, _) = split_time_fields(text.trim())?;
    let raw = values[3] as f64 * (TimeCode::BASE_UNIT / frame_rate);
    if !raw.is_finite() {
        return None;
    }
    let millis = raw.round_ties_even().clamp(0.0, 999.0) as i64;
    total_millis(values[0], values[1], values[2], millis)
}

/// Cap a millisecond component at 999, as both C# readers do.
fn cap_millis_999(millis: i64) -> i64 {
    millis.clamp(0, 999)
}

/// Parse a timecode attribute with the reader for `kind`.
fn parse_time(kind: Kind, text: &str, frame_rate: f64) -> Option<f64> {
    match kind {
        Kind::Interop => parse_interop_time(text),
        Kind::Smpte2007 | Kind::Smpte2010 | Kind::Smpte2014 => parse_smpte_time(text, frame_rate),
    }
}

/// Validate one writable cue time and return both whole-millisecond totals.
fn cue_times(paragraph: &Paragraph) -> Result<(i64, i64), FormatError> {
    for time in [&paragraph.start_time, &paragraph.end_time] {
        let total = time.total_milliseconds();
        if !total.is_finite() || total < 0.0 || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return Err(FormatError::SerializeFailed(format!(
                "paragraph {} has an unrepresentable time ({total} ms)",
                paragraph.number
            )));
        }
    }
    if paragraph.end_time.total_milliseconds() < paragraph.start_time.total_milliseconds() {
        return Err(FormatError::SerializeFailed(format!(
            "paragraph {} ends before it starts",
            paragraph.number
        )));
    }
    Ok((
        paragraph.start_time.total_milliseconds().trunc() as i64,
        paragraph.end_time.total_milliseconds().trunc() as i64,
    ))
}

/// The `hh:mm:ss` head of a whole-millisecond total, plus its ms remainder.
fn time_parts(total: i64) -> (i64, i64, i64, i64) {
    let hours = total / 3_600_000;
    let minutes = total / 60_000 % 60;
    let seconds = total / 1_000 % 60;
    let millis = total % 1_000;
    (hours, minutes, seconds, millis)
}

/// The Interop writer clock: `hh:mm:ss:mmm` with `mmm = ms / 4`.
fn format_interop_time(total: i64) -> String {
    let (hours, minutes, seconds, millis) = time_parts(total);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{:03}", millis / 4)
}

/// The SMPTE writer clock: frame count at `frame_rate`, capped below the
/// rate with C#'s `MsToFramesMaxFrameRate` rule.
fn format_smpte_time(total: i64, frame_rate: f64) -> Option<String> {
    if !frame_rate.is_finite() || frame_rate <= 0.0 {
        return None;
    }
    let (hours, minutes, seconds, millis) = time_parts(total);
    let raw = millis as f64 / (TimeCode::BASE_UNIT / frame_rate);
    if !raw.is_finite() {
        return None;
    }
    let mut frames = raw.round_ties_even();
    if frames >= frame_rate {
        frames = (frame_rate - 0.01).trunc();
    }
    if !frames.is_finite() || frames < 0.0 || frames > 9.0e18 {
        return None;
    }
    Some(format!(
        "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
        frames as i64
    ))
}

/// A C# `double.TryParse` with thousands separators, then rate checks.
fn parse_double_rate(text: &str) -> Option<f64> {
    let cleaned: String = text.trim().chars().filter(|c| *c != ',').collect();
    let value: f64 = cleaned.parse().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

/// The edit-rate ratio (`"24 1"` → 24.0) through the C# double parse.
fn edit_rate_ratio(text: &str) -> Option<f64> {
    let mut parts = text.split_whitespace();
    let numerator = parse_double_rate(parts.next()?)?;
    let denominator = parse_double_rate(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    let ratio = numerator / denominator;
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}

/// The SMPTE load clock: `TimeCodeRate` wins over `EditRate`, as in C#,
/// and 24 fps is the fall-back when neither parses.
fn document_frame_rate(document: &Document, root: usize) -> f64 {
    let mut frame_rate = 24.0;
    if let Some(edit_rate) = document.direct_text(root, "EditRate")
        && let Some(ratio) = edit_rate_ratio(&edit_rate)
    {
        frame_rate = ratio;
    }
    if let Some(time_code_rate) = document.direct_text(root, "TimeCodeRate")
        && let Some(rate) = parse_double_rate(&time_code_rate)
    {
        frame_rate = rate;
    }
    frame_rate
}

// ========================================================================
// Colours
// ========================================================================

/// The writer-side colour normalization (`GetDCinemaColorString`):
/// `#rrggbb` is padded on the left with `F` to `AARRGGBB`; bare hex and the
/// HTML colour names resolve to `AARRGGBB`; anything else is dropped here
/// instead of being emitted verbatim as C# does.
fn dc_writer_color(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_matches('"').trim_matches('\'').trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() > 8 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        return Some(format!(
            "{}{}",
            "F".repeat(8 - hex.len()),
            hex.to_ascii_uppercase()
        ));
    }
    if trimmed.len() == 8 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some(trimmed.to_ascii_uppercase());
    }
    if trimmed.len() == 6 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some(format!("FF{}", trimmed.to_ascii_uppercase()));
    }
    if trimmed.len() == 3 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let expanded: String = trimmed.chars().flat_map(|c| [c, c]).collect();
        return Some(format!("FF{}", expanded.to_ascii_uppercase()));
    }
    named_color(trimmed).map(str::to_string)
}

/// The sixteen HTML colour names as `AARRGGBB`, the subset of
/// `ColorTranslator` this port resolves.
fn named_color(name: &str) -> Option<&'static str> {
    let value = match name.to_ascii_lowercase().as_str() {
        "black" => "FF000000",
        "white" => "FFFFFFFF",
        "red" => "FFFF0000",
        "green" => "FF008000",
        "lime" => "FF00FF00",
        "blue" => "FF0000FF",
        "yellow" => "FFFFFF00",
        "cyan" | "aqua" => "FF00FFFF",
        "magenta" | "fuchsia" => "FFFF00FF",
        "gray" | "grey" => "FF808080",
        "silver" => "FFC0C0C0",
        "maroon" => "FF800000",
        "olive" => "FF808000",
        "purple" => "FF800080",
        "teal" => "FF008080",
        "navy" => "FF000080",
        "orange" => "FFFFA500",
        "transparent" => "00000000",
        _ => return None,
    };
    Some(value)
}

/// Whether a converted colour is safe to embed in a `color="…"` run:
/// short, and only `#` plus alphanumerics.
fn safe_color_html(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 16
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'#')
}

/// Interop load conversion (`GetColorStringFromDCinema`): an 8-digit value
/// rotates `AARRGGBB` to `#RRGGBBAA`; a bare hex value gains `#`; a
/// `#`-prefixed or named value passes through. Unsafe values are dropped.
fn interop_color_html(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        return None;
    }
    let converted = if value.is_ascii() && value.chars().count() == 8 {
        format!("#{}{}", &value[2..], &value[..2])
    } else if value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        format!("#{value}")
    } else {
        value.to_string()
    };
    safe_color_html(&converted).then_some(converted)
}

/// SMPTE 2007 load conversion (its own `GetColorStringFromDCinema`):
/// lower-cased; a pure-hex value gains `#` (or keeps its own).
fn smpte_color_html(value: &str) -> Option<String> {
    let lowered = value.trim().to_ascii_lowercase();
    if lowered.is_empty() {
        return None;
    }
    let pure_hex = lowered.chars().all(|c| c == '#' || c.is_ascii_hexdigit());
    let converted = if pure_hex {
        if lowered.starts_with('#') {
            lowered
        } else {
            format!("#{lowered}")
        }
    } else {
        value.to_string()
    };
    safe_color_html(&converted).then_some(converted)
}

/// Normalize a header `Color` / `EffectColor` (`AARRGGBB`, optionally
/// `#`-prefixed) for re-emission.
fn normalize_argb(value: &str) -> Option<String> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() == 8 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Some(hex.to_ascii_uppercase())
    } else if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Some(format!("FF{}", hex.to_ascii_uppercase()))
    } else {
        None
    }
}

// ========================================================================
// Italic-tag repair
// ========================================================================

/// Port of `DCinemaInterop.FixInvalidItalicTags`: `<non-italic>` sections
/// close and reopen `<i>` so colour tags inside them survive; a lone
/// `<non-italic>` is stripped; unbalanced mixes end in the crate's
/// `HtmlUtil.FixInvalidItalicTags` port (which also removes the empty
/// `<i></i>` pair the reopening leaves behind).
fn fix_dcinema_italic_tags(input: &str) -> String {
    let has_italic = input.contains("<i>");
    let has_non_italic = input.contains("<non-italic");
    if !has_italic && !has_non_italic {
        return input.to_string();
    }
    if has_italic && !has_non_italic {
        return input.to_string();
    }
    if !has_italic {
        return input
            .replace("<non-italic>", "")
            .replace("</non-italic>", "");
    }

    let mut output = String::with_capacity(input.len());
    let mut temp_tag = String::new();
    let mut is_italic = false;
    let mut is_skipping = false;
    for character in input.chars() {
        if character == '<' {
            temp_tag = "<".to_string();
            is_skipping = true;
        } else if character == '>' {
            temp_tag.push('>');
            is_skipping = false;
            match temp_tag.as_str() {
                "<i>" => {
                    is_italic = true;
                    output.push_str(&temp_tag);
                }
                "</i>" => {
                    is_italic = false;
                    output.push_str(&temp_tag);
                }
                "<non-italic>" => {
                    if is_italic {
                        output.push_str("</i>");
                        is_italic = false;
                    }
                }
                "</non-italic>" => {
                    if !is_italic {
                        output.push_str("<i>");
                        is_italic = true;
                    }
                }
                _ => output.push_str(&temp_tag),
            }
        } else if is_skipping {
            temp_tag.push(character);
        } else {
            output.push(character);
        }
    }
    // The crate's HtmlUtil port lacks C#'s final empty-pair strip
    // (`Replace("<i></i>", "")`), which removes the pair the reopening
    // above leaves behind when no text follows `</non-italic>`.
    html_fix_invalid_italic_tags(&output).replace("<i></i>", "")
}

/// Wrap `text` in an italic/bold pair, inserting after a leading
/// `{\an…}` tag when present (the C# parent-font wrap).
fn wrap_insert(text: &str, tag: &str) -> String {
    let close = if tag == "<i>" { "</i>" } else { "</b>" };
    if text.starts_with("{\\an") && text.chars().count() > 6 && text.is_char_boundary(6) {
        let mut wrapped = String::with_capacity(text.len() + tag.len() + close.len());
        wrapped.push_str(&text[..6]);
        wrapped.push_str(tag);
        wrapped.push_str(&text[6..]);
        wrapped.push_str(close);
        wrapped
    } else {
        format!("{tag}{text}{close}")
    }
}

// ========================================================================
// Loading
// ========================================================================
/// Append one `Text` child run to the cue buffer, following the C#
/// branch order for `Font` children.
fn append_run(document: &Document, element: usize, kind: Kind, buffer: &mut String) {
    if document.elements[element].name != "Font" {
        buffer.push_str(&document.inner_text(element));
        return;
    }
    let italic = document.attr(element, "Italic");
    let weight = document.attr(element, "Weight");
    let color = document.attr(element, "Color");
    let inner = document.inner_text(element);
    let color_html = color.as_deref().and_then(|value| match kind {
        // 2010/2014 delegate to DCinemaInterop.GetColorStringFromDCinema,
        // like Interop; only 2007 uses its own lower-casing conversion.
        Kind::Interop | Kind::Smpte2010 | Kind::Smpte2014 => interop_color_html(value),
        Kind::Smpte2007 => smpte_color_html(value),
    });
    let is_yes = |value: &Option<String>, wanted: &str| {
        value
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case(wanted))
    };
    let with_color = |open: &str, close: &str, buffer: &mut String| {
        buffer.push_str(open);
        if let Some(color) = &color_html {
            buffer.push_str(&format!("<font color=\"{color}\">"));
        }
        buffer.push_str(&inner);
        if color_html.is_some() {
            buffer.push_str("</font>");
        }
        buffer.push_str(close);
    };
    if is_yes(&italic, "yes") {
        with_color("<i>", "</i>", buffer);
    } else if is_yes(&italic, "no") {
        with_color("<non-italic>", "</non-italic>", buffer);
    } else if is_yes(&weight, "bold") {
        with_color("<b>", "</b>", buffer);
    } else if color.is_some() {
        match &color_html {
            Some(color) => {
                buffer.push_str(&format!("<font color=\"{color}\">{inner}</font>"));
            }
            None => buffer.push_str(&inner),
        }
    } else {
        buffer.push_str(&inner);
    }
}

/// The alignment prefix for one `Text` node, as in C#: top and center win
/// over the bottom-left/right defaults, and only left/right get a prefix
/// in the bottom branch.
fn alignment_prefix(left: bool, right: bool, top: bool, center: bool) -> &'static str {
    if top {
        if left {
            "{\\an7}"
        } else if right {
            "{\\an9}"
        } else {
            "{\\an8}"
        }
    } else if center {
        if left {
            "{\\an4}"
        } else if right {
            "{\\an6}"
        } else {
            "{\\an5}"
        }
    } else if left {
        "{\\an1}"
    } else if right {
        "{\\an3}"
    } else {
        ""
    }
}

/// Build one cue from a `Subtitle` element, or `None` when C# would skip
/// it (unparseable times, or - the port's deviation - empty final text).
fn build_paragraph(
    document: &Document,
    subtitle: usize,
    kind: Kind,
    frame_rate: f64,
) -> Option<Paragraph> {
    let start = parse_time(kind, &document.attr(subtitle, "TimeIn")?, frame_rate)?;
    let end = parse_time(kind, &document.attr(subtitle, "TimeOut")?, frame_rate)?;

    let parent = document.elements[subtitle].parent;
    let parent_is_font = parent.is_some_and(|index| document.elements[index].name == "Font");
    let parent_italic = parent_is_font
        && parent
            .and_then(|index| document.attr(index, "Italic"))
            .is_some_and(|value| value.eq_ignore_ascii_case("yes"));
    let parent_bold = parent_is_font
        && parent
            .and_then(|index| document.attr(index, "Weight"))
            .is_some_and(|value| value.eq_ignore_ascii_case("bold"));

    // (text, VPosition string, VAlign string) per visual line.
    let mut text_lines: Vec<(String, String, String)> = Vec::new();
    let mut buffer = String::new();
    let mut v_alignment = String::new();
    let mut last_v_position = String::new();
    let mut extra = String::new();

    for child in document.elements[subtitle].children.clone() {
        let child_name = document.elements[child].name.clone();
        if child_name == "Text" {
            extra = document.outer(child);
            if let Some(v_position) = document.attr(child, "VPosition") {
                if let Some(v_align) = document.attr(child, "VAlign") {
                    v_alignment = v_align;
                }
                if v_position != last_v_position {
                    if !buffer.is_empty() && !last_v_position.is_empty() {
                        text_lines.push((
                            std::mem::take(&mut buffer),
                            last_v_position.clone(),
                            v_alignment.clone(),
                        ));
                    }
                    last_v_position = v_position;
                }
            }

            let h_align = document.attr(child, "HAlign").unwrap_or_default();
            let v_align = document.attr(child, "VAlign").unwrap_or_default();
            let align_left = h_align == "left";
            let align_right = h_align == "right";
            let align_top = v_align == "top";
            let align_center = v_align == "center";
            if (align_left || align_right || align_top || align_center)
                && !buffer.starts_with("{\\an")
            {
                let prefix = alignment_prefix(align_left, align_right, align_top, align_center);
                if !prefix.is_empty() {
                    buffer = format!("{prefix}{buffer}");
                }
            }

            if document.elements[child].children.is_empty() {
                buffer.push_str(&document.inner_text(child));
            } else {
                for item in child_items(document, child) {
                    match item {
                        ChildItem::Text(segment) => {
                            // Whitespace-only runs between elements are the
                            // pretty-printer's, dropped as C#'s
                            // non-preserving XmlDocument drops them.
                            if !segment.trim().is_empty() {
                                buffer.push_str(&segment);
                            }
                        }
                        ChildItem::Element(element) => {
                            append_run(document, element, kind, &mut buffer);
                        }
                    }
                }
            }
        } else if kind == Kind::Interop && child_name == "Font" {
            // Legacy shape: a Font directly under Subtitle wrapping the
            // positioned runs. Only the Interop reader walks it this way.
            let italic = document
                .attr(child, "Italic")
                .is_some_and(|value| value.eq_ignore_ascii_case("yes"));
            let bold = document
                .attr(child, "Weight")
                .is_some_and(|value| value.eq_ignore_ascii_case("bold"));
            let mut pre = String::new();
            if italic {
                pre.push_str("<i>");
            }
            if bold {
                pre.push_str("<b>");
            }
            for inner in document.elements[child].children.clone() {
                if let Some(v_position) = document.attr(inner, "VPosition")
                    && v_position != last_v_position
                {
                    if !buffer.is_empty() && !last_v_position.is_empty() {
                        buffer.push('\n');
                        buffer.push_str(&pre);
                        pre.clear();
                    }
                    last_v_position = v_position;
                }
                buffer.push_str(&pre);
                pre.clear();
                buffer.push_str(&document.inner_text(inner));
            }
            if italic {
                buffer.push_str("</i>");
            }
            if bold {
                buffer.push_str("</b>");
            }
        } else if kind == Kind::Smpte2010 && child_name == "Font" {
            // C# 2010 only: a Font directly under Subtitle wraps its runs
            // (exact "yes"/"bold" checks, Interop colour conversion, and a
            // trailing newline the final TrimEnd then removes). 2007 and
            // 2014 fall through to the plain inner-text branch below.
            let italic = document.attr(child, "Italic").as_deref() == Some("yes");
            let bold = document.attr(child, "Weight").as_deref() == Some("bold");
            let color_html = document
                .attr(child, "Color")
                .and_then(|value| interop_color_html(&value));
            if italic {
                buffer.push_str("<i>");
            }
            if bold {
                buffer.push_str("<b>");
            }
            if let Some(color) = &color_html {
                buffer.push_str(&format!("<font color=\"{color}\">"));
            }
            for inner in document.elements[child].children.clone() {
                buffer.push_str(&document.inner_text(inner));
            }
            if color_html.is_some() {
                buffer.push_str("</font>");
            }
            if italic {
                buffer.push_str("</i>");
            }
            if bold {
                buffer.push_str("</b>");
            }
            buffer.push('\n');
        } else {
            buffer.push_str(&document.inner_text(child));
        }
    }

    if !buffer.is_empty() {
        // The 2010 reader TrimEnds its final accumulated line; the
        // intermediate lines pushed above are not trimmed.
        let line_text = if kind == Kind::Smpte2010 {
            buffer.trim_end().to_string()
        } else {
            buffer.clone()
        };
        text_lines.push((line_text, last_v_position, v_alignment));
    }

    let vpos_number = |line: &(String, String, String)| {
        line.1.trim().parse::<f64>().map_or(
            0.0,
            |value| {
                if value.is_finite() { value } else { 0.0 }
            },
        )
    };
    let all_bottom = text_lines
        .iter()
        .all(|line| line.2.eq_ignore_ascii_case("bottom"));
    if all_bottom {
        text_lines.sort_by(|left, right| vpos_number(right).total_cmp(&vpos_number(left)));
    } else {
        text_lines.sort_by(|left, right| vpos_number(left).total_cmp(&vpos_number(right)));
    }
    let mut text = text_lines
        .iter()
        .map(|line| line.0.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    match kind {
        Kind::Interop => {
            for digit in '1'..='9' {
                text = text.replace(&format!("\n{{\\an{digit}}}"), "\n");
            }
            if parent_italic && !text.contains("<i>") {
                text = wrap_insert(&text, "<i>");
            }
            text = fix_dcinema_italic_tags(&text);
            if parent_bold && !text.contains("<b>") {
                text = wrap_insert(&text, "<b>");
            }
            text = html_fix_invalid_italic_tags(&text);
        }
        Kind::Smpte2007 | Kind::Smpte2014 => {
            // C# tests the last line buffer (`pText`), not the joined text,
            // and italic wins over bold in an else-if.
            if parent_italic && !buffer.contains("<i>") {
                text = wrap_insert(&text, "<i>");
            } else if parent_bold && !buffer.contains("<b>") {
                text = wrap_insert(&text, "<b>");
            }
            text = fix_dcinema_italic_tags(&text);
        }
        Kind::Smpte2010 => {
            // As 2007, except the C# 2010 parent-bold branch wraps in
            // "<i>" (not "<b>") when there is no {\an…} prefix to insert
            // after — a copy bug this port reproduces (see module docs).
            if parent_italic && !buffer.contains("<i>") {
                text = wrap_insert(&text, "<i>");
            } else if parent_bold && !buffer.contains("<b>") {
                let has_an_prefix = text.starts_with("{\\an")
                    && text.chars().count() > 6
                    && text.is_char_boundary(6);
                text = if has_an_prefix {
                    wrap_insert(&text, "<b>")
                } else {
                    format!("<i>{text}</i>")
                };
            }
            text = fix_dcinema_italic_tags(&text);
        }
    }

    if text.is_empty() {
        return None;
    }
    let mut paragraph = Paragraph::new(0, text, TimeCode::new(start), TimeCode::new(end));
    if kind == Kind::Interop {
        paragraph.extra = extra;
    }
    Some(paragraph)
}

/// Load either format into `subtitle`, replacing its paragraphs on success
/// and leaving it untouched on failure.
fn load_kind(subtitle: &mut Subtitle, lines: &[String], kind: Kind) -> Result<(), FormatError> {
    let all = lines.join("\n");
    if all.trim().is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "empty {} document",
            kind.name()
        )));
    }
    if kind.has_foreign_namespace(&all) {
        return Err(FormatError::LoadFailed(format!(
            "document carries a different SMPTE DCST namespace than the {} reader accepts",
            kind.name()
        )));
    }
    let Some(document) = Document::parse(&all) else {
        return Err(FormatError::LoadFailed(format!(
            "malformed XML in {} document",
            kind.name()
        )));
    };
    let Some(root) = document.root_index() else {
        return Err(FormatError::LoadFailed(format!(
            "no root element in {} document",
            kind.name()
        )));
    };
    if document.elements[root].name != kind.root_name() {
        return Err(FormatError::LoadFailed(format!(
            "not a {} document (root is <{}>)",
            kind.name(),
            document.elements[root].name
        )));
    }

    let frame_rate = if kind.is_smpte() {
        document_frame_rate(&document, root)
    } else {
        24.0
    };
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    for cue in document.descendants(root, "Subtitle") {
        match build_paragraph(&document, cue, kind, frame_rate) {
            Some(mut paragraph) if paragraphs.len() < MAX_CUES => {
                paragraph.number = i32::try_from(paragraphs.len() + 1).unwrap_or(i32::MAX);
                paragraphs.push(paragraph);
            }
            _ => errors += 1,
        }
    }
    if paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no {} cue carried usable TimeIn/TimeOut and text ({errors} skipped)",
            kind.name()
        )));
    }
    subtitle.paragraphs = paragraphs;
    subtitle.header = all;
    Ok(())
}

/// Whether the lines are a document of `kind` with at least one cue whose
/// times parse (the deliberate stricter-than-C# detection gate).
fn is_mine_kind(lines: &[String], kind: Kind) -> bool {
    let all = lines.join("\n");
    if kind.has_foreign_namespace(&all) {
        return false;
    }
    let Some(document) = Document::parse(&all) else {
        return false;
    };
    let Some(root) = document.root_index() else {
        return false;
    };
    if document.elements[root].name != kind.root_name() {
        return false;
    }
    let frame_rate = if kind.is_smpte() {
        document_frame_rate(&document, root)
    } else {
        24.0
    };
    document.descendants(root, "Subtitle").iter().any(|cue| {
        let times = [
            document.attr(*cue, "TimeIn"),
            document.attr(*cue, "TimeOut"),
        ];
        times.iter().all(|time| {
            time.as_deref()
                .is_some_and(|t| parse_time(kind, t, frame_rate).is_some())
        })
    })
}

// ========================================================================
// Writing: styles, alignment, header reuse
// ========================================================================

/// Escape text for an XML text node, dropping characters XML forbids.
fn escape_xml_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            c if c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => output.push(c),
        }
    }
    output
}

/// Escape text for an XML attribute value.
fn escape_xml_attribute(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            '\r' => output.push_str("&#13;"),
            '\n' => output.push_str("&#10;"),
            '&' | '<' | '>' => output.push_str(&escape_xml_text(&character.to_string())),
            c if c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => output.push(c),
        }
    }
    output
}

/// One styled run of editor text.
#[derive(Clone, Debug)]
struct Run {
    text: String,
    italic: bool,
    bold: bool,
    color: Option<String>,
}

/// Whether `bytes` starts with `prefix`, ASCII case-insensitively.
fn starts_with_ci(bytes: &[u8], prefix: &str) -> bool {
    bytes.len() >= prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Push the buffered text as a run under the current style depths.
fn flush_run(
    buffer: &mut String,
    runs: &mut Vec<Run>,
    italic_depth: i32,
    bold_depth: i32,
    colors: &[Option<String>],
) {
    if buffer.is_empty() {
        return;
    }
    runs.push(Run {
        text: std::mem::take(buffer),
        italic: italic_depth > 0,
        bold: bold_depth > 0,
        color: colors.last().cloned().flatten(),
    });
}

/// Split one editor line into the style subset D-Cinema understands:
/// `<i>`, `<b>` and `<font color="…">`, nested by depth/stack. Unknown tags
/// stay literal in the buffer (the C# writer escapes them in plain runs
/// and strips them inside `Font` runs).
fn split_runs(line: &str) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut buffer = String::new();
    let mut italic_depth: i32 = 0;
    let mut bold_depth: i32 = 0;
    let mut colors: Vec<Option<String>> = Vec::new();
    let mut position = 0usize;

    while position < line.len() {
        let Some(relative) = line[position..].find('<') else {
            buffer.push_str(&line[position..]);
            break;
        };
        let start = position + relative;
        buffer.push_str(&line[position..start]);
        let rest = &line[start..];
        let bytes = rest.as_bytes();
        if starts_with_ci(bytes, "<i>") {
            flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
            italic_depth += 1;
            position = start + 3;
        } else if starts_with_ci(bytes, "</i>") {
            if italic_depth > 0 {
                flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
                italic_depth -= 1;
            } else {
                buffer.push_str("</i>");
            }
            position = start + 4;
        } else if starts_with_ci(bytes, "<b>") {
            flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
            bold_depth += 1;
            position = start + 3;
        } else if starts_with_ci(bytes, "</b>") {
            if bold_depth > 0 {
                flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
                bold_depth -= 1;
            } else {
                buffer.push_str("</b>");
            }
            position = start + 4;
        } else if starts_with_ci(bytes, "</font>") {
            if colors.is_empty() {
                buffer.push_str("</font>");
            } else {
                flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
                colors.pop();
            }
            position = start + 7;
        } else if starts_with_ci(bytes, "<font")
            && matches!(
                bytes.get(5),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            )
        {
            match find_tag_end(line, start) {
                Some(end) => {
                    let tag = &line[start..=end];
                    match attribute(tag, "color") {
                        Some(raw) => {
                            flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
                            colors.push(dc_writer_color(raw));
                        }
                        None => buffer.push_str(tag),
                    }
                    position = end + 1;
                }
                None => {
                    buffer.push('<');
                    position = start + 1;
                }
            }
        } else if matches!(bytes.get(1), Some(b) if b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'))
        {
            match find_tag_end(line, start) {
                Some(end) => {
                    buffer.push_str(&line[start..=end]);
                    position = end + 1;
                }
                None => {
                    buffer.push('<');
                    position = start + 1;
                }
            }
        } else {
            buffer.push('<');
            position = start + 1;
        }
    }
    flush_run(&mut buffer, &mut runs, italic_depth, bold_depth, &colors);
    runs
}

/// Emit one editor line as `Text` content: plain runs escaped, styled runs
/// as `Font` elements (uppercase `AARRGGBB` colour). An all-tag line keeps
/// the C# single-space placeholder.
fn emit_runs(line: &str) -> String {
    let runs = split_runs(line);
    if runs.is_empty() {
        return " ".to_string();
    }
    let mut output = String::new();
    for run in &runs {
        if !run.italic && !run.bold && run.color.is_none() {
            output.push_str(&escape_xml_text(&run.text));
            continue;
        }
        output.push_str("<Font");
        if run.italic {
            output.push_str(" Italic=\"yes\"");
        }
        if run.bold {
            output.push_str(" Weight=\"bold\"");
        }
        if let Some(color) = &run.color {
            output.push_str(&format!(" Color=\"{}\"", escape_xml_attribute(color)));
        }
        output.push('>');
        output.push_str(&escape_xml_text(&strip_html_tags(&run.text)));
        output.push_str("</Font>");
    }
    if output.is_empty() {
        " ".to_string()
    } else {
        output
    }
}

/// The four alignment facts the C# writers read off SSA/ASS prefixes.
struct Alignment {
    left: bool,
    right: bool,
    top: bool,
    center: bool,
}

/// The C# prefix tables, legacy `{\a…}` and advanced `{\an…}` spellings.
fn alignment_of(text: &str) -> Alignment {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| text.starts_with(prefix));
    Alignment {
        left: starts(&[
            "{\\a1}", "{\\a5}", "{\\a9}", "{\\an1}", "{\\an4}", "{\\an7}",
        ]),
        right: starts(&[
            "{\\a3}", "{\\a7}", "{\\a11}", "{\\an3}", "{\\an6}", "{\\an9}",
        ]),
        top: starts(&[
            "{\\a5}", "{\\a6}", "{\\a7}", "{\\an7}", "{\\an8}", "{\\an9}",
        ]),
        center: starts(&[
            "{\\a9}", "{\\a10}", "{\\a11}", "{\\an4}", "{\\an5}", "{\\an6}",
        ]),
    }
}

/// The rounded `fontSize / 7.4` line step, ties to even as in C#.
fn vpos_factor(font_size: i32) -> i64 {
    (f64::from(font_size) / 7.4).round_ties_even() as i64
}

/// The first line's `VPosition` for a cue, per the C# formulas.
fn first_vpos(
    line_count: usize,
    alignment: &Alignment,
    font_size: i32,
) -> Result<i64, FormatError> {
    let factor = vpos_factor(font_size);
    let count = i64::try_from(line_count)
        .map_err(|_| FormatError::SerializeFailed("paragraph has too many lines".to_string()))?;
    if alignment.top {
        Ok(BOTTOM_MARGIN)
    } else if alignment.center {
        let value = -(count
            .checked_mul(factor)
            .ok_or_else(|| FormatError::SerializeFailed("vertical position overflow".to_string()))?
            as f64)
            / 2.0;
        Ok(value.round_ties_even() as i64)
    } else {
        count
            .checked_mul(factor)
            .and_then(|scaled| scaled.checked_sub(factor))
            .and_then(|scaled| scaled.checked_add(BOTTOM_MARGIN))
            .ok_or_else(|| FormatError::SerializeFailed("vertical position overflow".to_string()))
    }
}

/// The `VPosition` step after one emitted line.
fn next_vpos(vpos: i64, alignment: &Alignment, font_size: i32) -> Result<i64, FormatError> {
    let factor = vpos_factor(font_size);
    let next = if alignment.top {
        vpos.checked_add(factor)
    } else {
        vpos.checked_sub(factor)
    };
    next.ok_or_else(|| FormatError::SerializeFailed("vertical position overflow".to_string()))
}

/// A fresh hyphenated lowercase identifier from the core guid counter.
fn fresh_id() -> String {
    let guid = core::Guid::new();
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (guid.upper >> 32) as u32,
        (guid.upper >> 16) & 0xffff,
        guid.upper & 0xffff,
        (guid.lower >> 48) & 0xffff,
        guid.lower & 0xffff_ffff_ffff,
    )
}

/// Trim a header scalar, reject it when over the size bound, and strip
/// characters XML forbids. Empty stays `Some("")` so callers can tell a
/// present-but-empty element from an absent one.
fn scalar_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > MAX_SCALAR_CHARS {
        return None;
    }
    Some(
        trimmed
            .chars()
            .filter(|c| !((c.is_control() && *c != '\t') || *c == '\u{FFFE}' || *c == '\u{FFFF}'))
            .collect(),
    )
}

/// A header scalar field: the first direct child's trimmed text.
fn header_scalar(document: &Document, root: usize, name: &str) -> Option<String> {
    document
        .direct_text(root, name)
        .and_then(|text| scalar_value(&text))
}

/// A safe short token (font ids, effects): alphanumerics and `-_.`.
fn safe_token(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// A safe identifier scalar (subtitle ids): token chars plus `:`.
fn safe_id(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 80
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Cap caller-supplied text (the `title` argument) to the scalar bound.
fn cap_scalar(value: &str) -> String {
    value.chars().take(MAX_SCALAR_CHARS).collect()
}

/// Parse `Subtitle.header` back into a document of `kind`, when it is one.
fn header_document(subtitle: &Subtitle, kind: Kind) -> Option<Document> {
    if subtitle.header.trim().is_empty() {
        return None;
    }
    let document = Document::parse(&subtitle.header)?;
    (document.root_name() == Some(kind.root_name())).then_some(document)
}

/// The resolved writer settings for one document, header fields first.
struct HeadSettings {
    id: String,
    movie_title: String,
    reel_number: String,
    language: String,
    load_font_uri: String,
    load_font_id: String,
    font_size: i32,
    font_color: String,
    effect: Option<String>,
    effect_color: String,
    /// SMPTE-only resolved fields.
    annotation: String,
    issue_date: String,
    edit_rate: String,
    time_code_rate: String,
    start_time: String,
    frame_rate: f64,
}

/// The header `Font` element a writer reuses (direct child for Interop,
/// `SubtitleList/Font` for the SMPTE variants).
fn header_font(document: &Document, root: usize, kind: Kind) -> Option<usize> {
    match kind {
        Kind::Interop => document.children(root, "Font").into_iter().next(),
        Kind::Smpte2007 | Kind::Smpte2010 | Kind::Smpte2014 => {
            let list = document.children(root, "SubtitleList").into_iter().next()?;
            document.children(list, "Font").into_iter().next()
        }
    }
}

/// A header font size, bounded to a sane writable range.
fn header_font_size(document: &Document, font: Option<usize>) -> i32 {
    font.and_then(|index| document.attr(index, "Size"))
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|size| (1..=100_000).contains(size))
        .unwrap_or(DEFAULT_FONT_SIZE)
}

/// Resolve the Interop writer settings: header values C# round-trips
/// through its settings, else the C# defaults.
fn interop_settings(subtitle: &Subtitle, title: &str) -> HeadSettings {
    let head = header_document(subtitle, Kind::Interop);
    let scalar = |name: &str| {
        head.as_ref().and_then(|document| {
            let root = document.root_index()?;
            header_scalar(document, root, name).filter(|value| !value.is_empty())
        })
    };
    let root_font = |document: &Document| {
        let root = document.root_index()?;
        header_font(document, root, Kind::Interop)
    };
    let font_attr = |name: &str| {
        head.as_ref().and_then(|document| {
            let font = root_font(document)?;
            document.attr(font, name)
        })
    };
    let load_font_attr = |name: &str| {
        head.as_ref().and_then(|document| {
            let root = document.root_index()?;
            let load_font = document.children(root, "LoadFont").into_iter().next()?;
            document.attr(load_font, name)
        })
    };

    let id = scalar("SubtitleID")
        .and_then(|value| safe_id(&value))
        .map(|value| {
            let stripped = value
                .strip_prefix("urn:uuid:")
                .or_else(|| value.strip_prefix("URN:UUID:"))
                .unwrap_or(&value);
            stripped.to_string()
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(fresh_id);
    let movie_title = scalar("MovieTitle").unwrap_or_else(|| cap_scalar(title));
    let font_size = head
        .as_ref()
        .and_then(|document| header_font_size(document, root_font(document)).into())
        .unwrap_or(DEFAULT_FONT_SIZE);
    let effect = match font_attr("Effect") {
        Some(value) => Some(safe_token(&value).unwrap_or_default()),
        None => Some("border".to_string()),
    };
    HeadSettings {
        id,
        movie_title,
        reel_number: scalar("ReelNumber").unwrap_or_else(|| "1".to_string()),
        language: scalar("Language").unwrap_or_else(|| "English".to_string()),
        load_font_uri: load_font_attr("URI")
            .and_then(|value| scalar_value(&value))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| INTEROP_FONT_URI.to_string()),
        load_font_id: font_attr("Id")
            .or_else(|| font_attr("ID"))
            .and_then(|value| safe_token(&value))
            .or_else(|| load_font_attr("Id").and_then(|value| safe_token(&value)))
            .unwrap_or_else(|| "Font1".to_string()),
        font_size,
        font_color: font_attr("Color")
            .and_then(|value| normalize_argb(&value))
            .unwrap_or_else(|| "FFFFFFFF".to_string()),
        effect,
        effect_color: font_attr("EffectColor")
            .and_then(|value| normalize_argb(&value))
            .unwrap_or_else(|| "FF000000".to_string()),
        annotation: String::new(),
        issue_date: String::new(),
        edit_rate: String::new(),
        time_code_rate: String::new(),
        start_time: String::new(),
        frame_rate: 24.0,
    }
}

/// Resolve the SMPTE writer settings and the coupled frame rate.
fn smpte_settings(kind: Kind, subtitle: &Subtitle, title: &str) -> HeadSettings {
    let head = header_document(subtitle, kind);
    let scalar = |name: &str| {
        head.as_ref().and_then(|document| {
            let root = document.root_index()?;
            header_scalar(document, root, name).filter(|value| !value.is_empty())
        })
    };
    let list_font = |document: &Document| {
        let root = document.root_index()?;
        header_font(document, root, kind)
    };
    let font_attr = |name: &str| {
        head.as_ref().and_then(|document| {
            let font = list_font(document)?;
            document.attr(font, name)
        })
    };
    let load_font = head.as_ref().and_then(|document| {
        let root = document.root_index()?;
        document.children(root, "LoadFont").into_iter().next()
    });

    let id = scalar("Id")
        .and_then(|value| safe_id(&value))
        .map(|value| {
            if value.to_ascii_lowercase().starts_with("urn:uuid:") {
                value
            } else {
                format!("urn:uuid:{value}")
            }
        })
        .unwrap_or_else(|| format!("urn:uuid:{}", fresh_id()));

    // Coupled rate: TimeCodeRate wins, then EditRate, then 24 fps. The
    // declared rates are derived from the same value so they cannot
    // disagree with the cue timecodes.
    let edit_raw = scalar("EditRate");
    let tc_raw = scalar("TimeCodeRate");
    let tc_rate = tc_raw.as_deref().and_then(parse_double_rate);
    let edit_ratio = edit_raw.as_deref().and_then(edit_rate_ratio);
    let frame_rate = tc_rate.or(edit_ratio).unwrap_or(24.0);
    let edit_rate = match edit_raw.as_deref().and_then(dcinema_edit_rate::try_parse) {
        Some((numerator, denominator)) => format!("{numerator} {denominator}"),
        None if frame_rate.fract() == 0.0 && (1.0..=9999.0).contains(&frame_rate) => {
            format!("{} 1", frame_rate as i64)
        }
        None => "24 1".to_string(),
    };
    let time_code_rate = match (&tc_raw, tc_rate) {
        (Some(raw), Some(rate)) if rate.fract() == 0.0 && rate <= 9.0e15 => {
            format!("{}", rate as i64)
        }
        (Some(raw), Some(_)) => raw.clone(),
        _ => format!("{}", frame_rate.round() as i64),
    };
    let start_time = scalar("StartTime")
        .filter(|value| parse_smpte_time(value, frame_rate).is_some())
        .unwrap_or_else(|| "00:00:00:00".to_string());

    // C# writes Effect/EffectColor only when the loaded effect is
    // non-empty; an absent attribute keeps the "border" default because
    // the loader initializes settings before reading.
    let effect = match font_attr("Effect") {
        Some(value) => safe_token(&value),
        None => Some("border".to_string()),
    };

    HeadSettings {
        id,
        movie_title: scalar("ContentTitleText").unwrap_or_else(|| cap_scalar(title)),
        reel_number: scalar("ReelNumber").unwrap_or_else(|| "1".to_string()),
        language: scalar("Language").unwrap_or_else(|| "en".to_string()),
        load_font_uri: load_font
            .and_then(|index| {
                head.as_ref().and_then(|document| {
                    scalar_value(&document.inner_text(index)).filter(|value| !value.is_empty())
                })
            })
            .unwrap_or_else(|| SMPTE_FONT_URI.to_string()),
        load_font_id: font_attr("ID")
            .or_else(|| font_attr("Id"))
            .and_then(|value| safe_token(&value))
            .or_else(|| {
                load_font.and_then(|index| {
                    head.as_ref()
                        .and_then(|document| document.attr(index, "ID"))
                        .and_then(|value| safe_token(&value))
                })
            })
            .unwrap_or_else(|| "theFontId".to_string()),
        font_size: head
            .as_ref()
            .and_then(|document| header_font_size(document, list_font(document)).into())
            .unwrap_or(DEFAULT_FONT_SIZE),
        font_color: font_attr("Color")
            .and_then(|value| normalize_argb(&value))
            .unwrap_or_else(|| "FFFFFFFF".to_string()),
        effect,
        effect_color: font_attr("EffectColor")
            .and_then(|value| normalize_argb(&value))
            .unwrap_or_else(|| "FF000000".to_string()),
        annotation: scalar("AnnotationText")
            .unwrap_or_else(|| "This is a subtitle file".to_string()),
        issue_date: {
            let resolved = scalar("IssueDate")
                .filter(|value| {
                    value.len() <= 64
                        && value.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric()
                                || matches!(byte, b'-' | b'T' | b':' | b'.' | b'+' | b'Z' | b'z')
                        })
                })
                .unwrap_or_else(|| {
                    if kind == Kind::Smpte2014 {
                        DEFAULT_ISSUE_DATE_2014.to_string()
                    } else {
                        DEFAULT_ISSUE_DATE.to_string()
                    }
                });
            // The C# 2014 writer truncates the issue date to 19 chars.
            if kind == Kind::Smpte2014 {
                resolved.chars().take(19).collect()
            } else {
                resolved
            }
        },
        edit_rate,
        time_code_rate,
        start_time,
        frame_rate,
    }
}

/// Serialize the Interop document.
fn write_interop(subtitle: &Subtitle, title: &str) -> Result<String, FormatError> {
    let settings = interop_settings(subtitle, title);
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    output.push_str("<DCSubtitle Version=\"1.0\">\n");
    output.push_str(&format!(
        "    <SubtitleID>{}</SubtitleID>\n",
        escape_xml_text(&settings.id)
    ));
    output.push_str(&format!(
        "    <MovieTitle>{}</MovieTitle>\n",
        escape_xml_text(&settings.movie_title)
    ));
    output.push_str(&format!(
        "    <ReelNumber>{}</ReelNumber>\n",
        escape_xml_text(&settings.reel_number)
    ));
    output.push_str(&format!(
        "    <Language>{}</Language>\n",
        escape_xml_text(&settings.language)
    ));
    output.push_str(&format!(
        "    <LoadFont URI=\"{}\" Id=\"{}\"/>\n",
        escape_xml_attribute(&settings.load_font_uri),
        escape_xml_attribute(&settings.load_font_id)
    ));
    output.push_str(&format!(
        "    <Font Id=\"{}\" Color=\"{}\" Effect=\"{}\" EffectColor=\"{}\" Italic=\"no\" Underlined=\"no\" Script=\"normal\" Size=\"{}\">\n",
        escape_xml_attribute(&settings.load_font_id),
        settings.font_color,
        escape_xml_attribute(settings.effect.as_deref().unwrap_or_default()),
        settings.effect_color,
        settings.font_size,
    ));

    let mut spot = 0usize;
    for paragraph in &subtitle.paragraphs {
        if paragraph.text.is_empty() {
            continue;
        }
        let (start, end) = cue_times(paragraph)?;
        let alignment = alignment_of(&paragraph.text);
        let cleaned = remove_ssa_tags(&paragraph.text, false, false);
        let lines = split_lines(&cleaned);
        let mut vpos = first_vpos(lines.len(), &alignment, settings.font_size)?;
        spot = spot
            .checked_add(1)
            .ok_or_else(|| FormatError::SerializeFailed("too many paragraphs".to_string()))?;
        output.push_str(&format!(
            "    <Subtitle SpotNumber=\"{spot}\" FadeUpTime=\"0\" FadeDownTime=\"0\" TimeIn=\"{}\" TimeOut=\"{}\">",
            format_interop_time(start),
            format_interop_time(end),
        ));
        let v_align = if alignment.top {
            "top"
        } else if alignment.center {
            "center"
        } else {
            "bottom"
        };
        let h_align = if alignment.left {
            "left"
        } else if alignment.right {
            "right"
        } else {
            "center"
        };
        for line in &lines {
            output.push_str(&format!(
                "<Text VPosition=\"{vpos}\" VAlign=\"{v_align}\" HAlign=\"{h_align}\""
            ));
            if alignment.left || alignment.right {
                output.push_str(" HPosition=\"10\"");
            }
            output.push_str(" Direction=\"horizontal\">");
            output.push_str(&emit_runs(line));
            output.push_str("</Text>");
            vpos = next_vpos(vpos, &alignment, settings.font_size)?;
        }
        output.push_str("</Subtitle>\n");
    }
    output.push_str("    </Font>\n</DCSubtitle>");
    Ok(output)
}

/// Serialize an SMPTE document (2007/2010/2014). Empty-text paragraphs
/// are written with a single-space `Text`, as in C#. The 2014 template
/// carries no `xmlns:xs` declaration, unlike 2007/2010.
fn write_smpte(kind: Kind, subtitle: &Subtitle, title: &str) -> Result<String, FormatError> {
    let settings = smpte_settings(kind, subtitle, title);
    let frame_rate = settings.frame_rate;
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    match kind {
        Kind::Smpte2014 => {
            output.push_str(&format!("<SubtitleReel xmlns=\"{NS_2014}\">\n"));
        }
        Kind::Smpte2007 | Kind::Smpte2010 => {
            output.push_str(&format!(
                "<SubtitleReel xmlns=\"{}\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\">\n",
                kind.namespace()
            ));
        }
        Kind::Interop => {}
    }
    output.push_str(&format!("  <Id>{}</Id>\n", escape_xml_text(&settings.id)));
    output.push_str(&format!(
        "  <ContentTitleText>{}</ContentTitleText>\n",
        escape_xml_text(&settings.movie_title)
    ));
    output.push_str(&format!(
        "  <AnnotationText>{}</AnnotationText>\n",
        escape_xml_text(&settings.annotation)
    ));
    output.push_str(&format!(
        "  <IssueDate>{}</IssueDate>\n",
        escape_xml_text(&settings.issue_date)
    ));
    output.push_str(&format!(
        "  <ReelNumber>{}</ReelNumber>\n",
        escape_xml_text(&settings.reel_number)
    ));
    output.push_str(&format!(
        "  <Language>{}</Language>\n",
        escape_xml_text(&settings.language)
    ));
    output.push_str(&format!(
        "  <EditRate>{}</EditRate>\n",
        escape_xml_text(&settings.edit_rate)
    ));
    output.push_str(&format!(
        "  <TimeCodeRate>{}</TimeCodeRate>\n",
        escape_xml_text(&settings.time_code_rate)
    ));
    output.push_str(&format!(
        "  <StartTime>{}</StartTime>\n",
        escape_xml_text(&settings.start_time)
    ));
    output.push_str(&format!(
        "  <LoadFont ID=\"{}\">{}</LoadFont>\n",
        escape_xml_attribute(&settings.load_font_id),
        escape_xml_text(&settings.load_font_uri),
    ));
    output.push_str("  <SubtitleList>\n");
    output.push_str(&format!(
        "    <Font ID=\"{}\" Size=\"{}\" Weight=\"normal\" Color=\"{}\"",
        escape_xml_attribute(&settings.load_font_id),
        settings.font_size,
        settings.font_color,
    ));
    if let Some(effect) = &settings.effect {
        output.push_str(&format!(
            " Effect=\"{}\" EffectColor=\"{}\"",
            escape_xml_attribute(effect),
            settings.effect_color,
        ));
    }
    output.push_str(">\n");

    let mut spot = 0usize;
    for paragraph in &subtitle.paragraphs {
        let (start, end) = cue_times(paragraph)?;
        let alignment = alignment_of(&paragraph.text);
        let cleaned = remove_ssa_tags(&paragraph.text, false, false);
        let lines = split_lines(&cleaned);
        let mut vpos = first_vpos(lines.len(), &alignment, settings.font_size)?;
        spot = spot
            .checked_add(1)
            .ok_or_else(|| FormatError::SerializeFailed("too many paragraphs".to_string()))?;
        let time_in = format_smpte_time(start, frame_rate).ok_or_else(|| {
            FormatError::SerializeFailed(format!(
                "paragraph {} time is outside the SMPTE frame clock",
                paragraph.number
            ))
        })?;
        let time_out = format_smpte_time(end, frame_rate).ok_or_else(|| {
            FormatError::SerializeFailed(format!(
                "paragraph {} time is outside the SMPTE frame clock",
                paragraph.number
            ))
        })?;
        output.push_str(&format!(
            "    <Subtitle SpotNumber=\"{spot}\" FadeUpTime=\"00:00:00:00\" FadeDownTime=\"00:00:00:00\" TimeIn=\"{time_in}\" TimeOut=\"{time_out}\">"
        ));
        let v_align = if alignment.top {
            "top"
        } else if alignment.center {
            "center"
        } else {
            "bottom"
        };
        let h_align = if alignment.left {
            "left"
        } else if alignment.right {
            "right"
        } else {
            "center"
        };
        for line in &lines {
            output.push_str(&format!(
                "<Text Vposition=\"{vpos}\" Valign=\"{v_align}\" Halign=\"{h_align}\""
            ));
            if alignment.left || alignment.right {
                output.push_str(" Hposition=\"10\"");
            }
            output.push_str(" Direction=\"ltr\">");
            output.push_str(&emit_runs(line));
            output.push_str("</Text>");
            vpos = next_vpos(vpos, &alignment, settings.font_size)?;
        }
        output.push_str("</Subtitle>\n");
    }
    output.push_str("    </Font>\n  </SubtitleList>\n</SubtitleReel>");
    Ok(output)
}

impl SubtitleFormat for DCinemaInterop {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "D-Cinema interop"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_kind(lines, Kind::Interop)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_kind(subtitle, lines, Kind::Interop)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_interop(subtitle, &title)
    }
}

impl SubtitleFormat for DCinemaSmpte2007 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "D-Cinema SMPTE 2007"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_kind(lines, Kind::Smpte2007)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_kind(subtitle, lines, Kind::Smpte2007)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_smpte(Kind::Smpte2007, subtitle, &title)
    }
}

impl SubtitleFormat for DCinemaSmpte2010 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "D-Cinema SMPTE 2010"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_kind(lines, Kind::Smpte2010)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_kind(subtitle, lines, Kind::Smpte2010)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_smpte(Kind::Smpte2010, subtitle, &title)
    }
}

impl SubtitleFormat for DCinemaSmpte2014 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "D-Cinema SMPTE 2014"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_kind(lines, Kind::Smpte2014)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_kind(subtitle, lines, Kind::Smpte2014)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_smpte(Kind::Smpte2014, subtitle, &title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatRegistry;
    use crate::formats::{EbuTtD, Ttml};

    const INTEROP_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<DCSubtitle Version="1.0"><SubtitleID>4EB245B8-4D3A-4158-9516-95DD20E8322E</SubtitleID><MovieTitle>Film</MovieTitle><ReelNumber>1</ReelNumber><Language>English</Language><LoadFont URI="a.ttf" Id="MyFont"/><Font Id="MyFont" Color="FFFFFFFF" Effect="border" EffectColor="FF000000" Italic="no" Underlined="no" Script="normal" Size="42"><Subtitle SpotNumber="1" TimeIn="00:00:01:000" TimeOut="00:00:02:125" FadeUpTime="20" FadeDownTime="20"><Text VPosition="14" VAlign="bottom" HAlign="center" Direction="horizontal">Hello</Text><Text VPosition="8" VAlign="bottom" HAlign="center" Direction="horizontal">world</Text></Subtitle><Subtitle SpotNumber="2" TimeIn="00:00:03.250" TimeOut="00:00:04:250"><Text VPosition="8" VAlign="top" HAlign="left" Direction="horizontal"><Font Italic="yes">italic</Font><Font Weight="bold">bold</Font><Font Color="FFFF0000">red</Font></Text></Subtitle></Font></DCSubtitle>"#;

    const SMPTE_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<dcst:SubtitleReel xmlns:dcst="http://www.smpte-ra.org/schemas/428-7/2007/DCST" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <dcst:Id>urn:uuid:7be835a3-cfb4-43d0-bb4b-f0b4c95e962e</dcst:Id>
  <dcst:ContentTitleText>Movie</dcst:ContentTitleText>
  <dcst:AnnotationText>note</dcst:AnnotationText>
  <dcst:IssueDate>2012-06-26T12:33:59.000-00:00</dcst:IssueDate>
  <dcst:ReelNumber>1</dcst:ReelNumber>
  <dcst:Language>en</dcst:Language>
  <dcst:EditRate>24 1</dcst:EditRate>
  <dcst:TimeCodeRate>25</dcst:TimeCodeRate>
  <dcst:StartTime>00:00:00:00</dcst:StartTime>
  <dcst:LoadFont ID="theFontId">urn:uuid:3dec6dc0-39d0-498d-97d0-928d2eb78391</dcst:LoadFont>
  <dcst:SubtitleList>
    <dcst:Font ID="theFontId" Size="39" Weight="normal" Color="FFFFFFFF">
      <dcst:Subtitle SpotNumber="1" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:01:12" TimeOut="00:00:02:00"><dcst:Text Vposition="10.0" Valign="bottom" Halign="center">Hello</dcst:Text></dcst:Subtitle>
      <dcst:Subtitle SpotNumber="2" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:03:00" TimeOut="00:00:04:10"><dcst:Text Vposition="10.0" Valign="center" Halign="right"><dcst:Font Italic="yes" Weight="bold" Color="FFFF0000">both</dcst:Font>plain</dcst:Text></dcst:Subtitle>
    </dcst:Font>
  </dcst:SubtitleList>
</dcst:SubtitleReel>"#;

    const SMPTE2010_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<dcst:SubtitleReel xmlns:dcst="http://www.smpte-ra.org/schemas/428-7/2010/DCST" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <dcst:Id>urn:uuid:7be835a3-cfb4-43d0-bb4b-f0b4c95e962e</dcst:Id>
  <dcst:ContentTitleText>Movie</dcst:ContentTitleText>
  <dcst:AnnotationText>note</dcst:AnnotationText>
  <dcst:IssueDate>2012-06-26T12:33:59.000-00:00</dcst:IssueDate>
  <dcst:ReelNumber>1</dcst:ReelNumber>
  <dcst:Language>en</dcst:Language>
  <dcst:EditRate>24 1</dcst:EditRate>
  <dcst:TimeCodeRate>25</dcst:TimeCodeRate>
  <dcst:StartTime>00:00:00:00</dcst:StartTime>
  <dcst:LoadFont ID="theFontId">urn:uuid:3dec6dc0-39d0-498d-97d0-928d2eb78391</dcst:LoadFont>
  <dcst:SubtitleList>
    <dcst:Font ID="theFontId" Size="39" Weight="normal" Color="FFFFFFFF">
      <dcst:Subtitle SpotNumber="1" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:01:12" TimeOut="00:00:02:00"><dcst:Text Vposition="10.0" Valign="bottom" Halign="center">Hello</dcst:Text></dcst:Subtitle>
      <dcst:Subtitle SpotNumber="2" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:03:00" TimeOut="00:00:04:10"><dcst:Text Vposition="10.0" Valign="center" Halign="right"><dcst:Font Italic="yes" Weight="bold" Color="FFFF0000">both</dcst:Font>plain</dcst:Text></dcst:Subtitle>
    </dcst:Font>
  </dcst:SubtitleList>
</dcst:SubtitleReel>"#;

    const SMPTE2014_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<dcst:SubtitleReel xmlns:dcst="http://www.smpte-ra.org/schemas/428-7/2014/DCST">
  <dcst:Id>urn:uuid:7be835a3-cfb4-43d0-bb4b-f0b4c95e962e</dcst:Id>
  <dcst:ContentTitleText>Movie</dcst:ContentTitleText>
  <dcst:AnnotationText>note</dcst:AnnotationText>
  <dcst:IssueDate>2012-06-26T12:33:59</dcst:IssueDate>
  <dcst:ReelNumber>1</dcst:ReelNumber>
  <dcst:Language>en</dcst:Language>
  <dcst:EditRate>24 1</dcst:EditRate>
  <dcst:TimeCodeRate>25</dcst:TimeCodeRate>
  <dcst:StartTime>00:00:00:00</dcst:StartTime>
  <dcst:LoadFont ID="theFontId">urn:uuid:3dec6dc0-39d0-498d-97d0-928d2eb78391</dcst:LoadFont>
  <dcst:SubtitleList>
    <dcst:Font ID="theFontId" Size="39" Weight="normal" Color="FFFFFFFF">
      <dcst:Subtitle SpotNumber="1" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:01:12" TimeOut="00:00:02:00"><dcst:Text Vposition="10.0" Valign="bottom" Halign="center">Hello</dcst:Text></dcst:Subtitle>
      <dcst:Subtitle SpotNumber="2" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00" TimeIn="00:00:03:00" TimeOut="00:00:04:10"><dcst:Text Vposition="10.0" Valign="center" Halign="right"><dcst:Font Italic="yes" Weight="bold" Color="FFFF0000">both</dcst:Font>plain</dcst:Text></dcst:Subtitle>
    </dcst:Font>
  </dcst:SubtitleList>
</dcst:SubtitleReel>"#;

    fn lines(text: &str) -> Vec<String> {
        crate::text::split_lines(text)
    }

    fn load_ok(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "sample.xml")
            .expect("the fixture loads");
        subtitle
    }

    fn make_subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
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

    #[test]
    fn names_extensions_and_detection_accept_own_documents() {
        assert_eq!(DCinemaInterop.name(), "D-Cinema interop");
        assert_eq!(DCinemaInterop.extension(), "xml");
        assert_eq!(DCinemaSmpte2007.name(), "D-Cinema SMPTE 2007");
        assert_eq!(DCinemaSmpte2007.extension(), "xml");
        assert!(DCinemaInterop.is_mine(&lines(INTEROP_FIXTURE), "a.xml"));
        assert!(DCinemaSmpte2007.is_mine(&lines(SMPTE_FIXTURE), "a.xml"));
        // The SMPTE writer's own unprefixed shape is accepted too.
        let unprefixed = "<SubtitleReel xmlns=\"http://www.smpte-ra.org/schemas/428-7/2007/DCST\"><SubtitleList><Font ID=\"f\"><Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"1\" Valign=\"bottom\">x</Text></Subtitle></Font></SubtitleList></SubtitleReel>";
        assert!(DCinemaSmpte2007.is_mine(&lines(unprefixed), "a.xml"));
        assert!(!DCinemaInterop.is_mine(&[], "a.xml"));
        assert!(!DCinemaSmpte2007.is_mine(&[], "a.xml"));
        assert!(!DCinemaInterop.is_mine(&lines("<DCSubtitle></DCSubtitle>"), "a.xml"));
    }

    #[test]
    fn detection_rejects_the_other_format_and_unrelated_xml() {
        assert!(!DCinemaInterop.is_mine(&lines(SMPTE_FIXTURE), "a.xml"));
        assert!(!DCinemaSmpte2007.is_mine(&lines(INTEROP_FIXTURE), "a.xml"));

        let samples = [
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\">hello</p></body></tt>",
            "<fcpxml version=\"1.8\"><resources/></fcpxml>",
            "<Chapters><EditionEntry><ChapterAtom><ChapterTimeStart>00:00:01.000000000</ChapterTimeStart></ChapterAtom></EditionEntry></Chapters>",
            "<PremiereData><Project/></PremiereData>",
            "plain text\n00:00:01,000 --> 00:00:02,000\nhello",
        ];
        for sample in samples {
            assert!(!DCinemaInterop.is_mine(&lines(sample), "a.xml"), "{sample}");
            assert!(
                !DCinemaSmpte2007.is_mine(&lines(sample), "a.xml"),
                "{sample}"
            );
        }
        assert!(!EbuTtD.is_mine(&lines(INTEROP_FIXTURE), "a.xml"));
        assert!(!Ttml.is_mine(&lines(SMPTE_FIXTURE), "a.xml"));
    }

    #[test]
    fn interop_loads_times_lines_and_styles() {
        let loaded = load_ok(&DCinemaInterop, INTEROP_FIXTURE);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2_500.0);
        assert!(
            loaded.paragraphs[0].extra.contains("VPosition=\"8\""),
            "{}",
            loaded.paragraphs[0].extra
        );
        // Dot field is decimal-parsed (250 ms); colon field is *4 capped (999).
        assert_eq!(
            loaded.paragraphs[1].start_time.total_milliseconds(),
            3_250.0
        );
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 4_999.0);
        assert_eq!(
            loaded.paragraphs[1].text,
            "{\\an7}<i>italic</i><b>bold</b><font color=\"#FF0000FF\">red</font>"
        );
        assert!(!loaded.header.is_empty());
    }

    #[test]
    fn smpte_loads_prefixed_fixture_time_code_rate_wins_and_styles() {
        let loaded = load_ok(&DCinemaSmpte2007, SMPTE_FIXTURE);
        assert_eq!(loaded.len(), 2);
        // 12 frames at TimeCodeRate 25 (not the 24 1 EditRate) = 480 ms.
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            1_480.0
        );
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2_000.0);
        // Italic branch wins over bold in the C# run order; colour is the
        // SMPTE lower-case conversion.
        assert_eq!(
            loaded.paragraphs[1].text,
            "{\\an6}<i><font color=\"#ffff0000\">both</font></i>plain"
        );
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 4_400.0);
        assert_eq!(loaded.paragraphs[1].extra, "");
    }

    #[test]
    fn load_alignment_prefixes_and_continuation_stripping() {
        let xml = "<DCSubtitle><Font Id=\"f\" Size=\"42\">\
            <Subtitle TimeIn=\"00:00:01:000\" TimeOut=\"00:00:02:000\"><Text VPosition=\"5\" VAlign=\"center\" HAlign=\"right\">mid</Text></Subtitle>\
            <Subtitle TimeIn=\"00:00:03:000\" TimeOut=\"00:00:04:000\"><Text VPosition=\"5\" VAlign=\"bottom\" HAlign=\"left\">low</Text></Subtitle>\
            <Subtitle TimeIn=\"00:00:05:000\" TimeOut=\"00:00:06:000\"><Text VPosition=\"8\" VAlign=\"top\" HAlign=\"left\">one</Text><Text VPosition=\"14\" VAlign=\"top\" HAlign=\"left\">two</Text></Subtitle>\
            </Font></DCSubtitle>";
        let loaded = load_ok(&DCinemaInterop, xml);
        assert_eq!(loaded.paragraphs[0].text, "{\\an6}mid");
        assert_eq!(loaded.paragraphs[1].text, "{\\an1}low");
        // Interop strips the {\an…} prefix from continuation lines.
        assert_eq!(loaded.paragraphs[2].text, "{\\an7}one\ntwo");
    }

    #[test]
    fn parent_font_wraps_italic_then_bold() {
        let interop = "<DCSubtitle><Font Id=\"f\" Italic=\"yes\" Weight=\"bold\">\
            <Subtitle TimeIn=\"00:00:01:000\" TimeOut=\"00:00:02:000\"><Text VPosition=\"8\" VAlign=\"bottom\" HAlign=\"center\">all</Text></Subtitle>\
            </Font></DCSubtitle>";
        let loaded = load_ok(&DCinemaInterop, interop);
        assert_eq!(loaded.paragraphs[0].text, "<b><i>all</i></b>");

        let smpte = "<SubtitleReel xmlns=\"http://www.smpte-ra.org/schemas/428-7/2007/DCST\">\
            <SubtitleList><Font ID=\"f\" Italic=\"yes\">\
            <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"8\" Valign=\"bottom\">all</Text></Subtitle>\
            </Font></SubtitleList></SubtitleReel>";
        let loaded = load_ok(&DCinemaSmpte2007, smpte);
        assert_eq!(loaded.paragraphs[0].text, "<i>all</i>");
    }

    #[test]
    fn fix_dcinema_mixed_italic_keeps_colour() {
        // The upstream BugHunt20261010Round3Test expectation.
        assert_eq!(
            fix_dcinema_italic_tags(
                "<i>a<non-italic><font color=\"#FF0000\">b</font></non-italic></i>"
            ),
            "<i>a</i><font color=\"#FF0000\">b</font>"
        );
        assert_eq!(
            fix_dcinema_italic_tags("a<non-italic><font color=\"#FF0000\">b</font></non-italic>"),
            "a<font color=\"#FF0000\">b</font>"
        );
        assert_eq!(fix_dcinema_italic_tags("plain"), "plain");
        assert_eq!(fix_dcinema_italic_tags("<i>x</i>"), "<i>x</i>");
    }

    #[test]
    fn colour_conversions_follow_each_formats_reader() {
        // Interop: 6-digit bare hex gains '#'; SMPTE: '#'-prefixed stays
        // lower-cased.
        let interop = "<DCSubtitle><Font Id=\"f\">\
            <Subtitle TimeIn=\"00:00:01:000\" TimeOut=\"00:00:02:000\"><Text VPosition=\"8\"><Font Color=\"FF0000\">x</Font></Text></Subtitle>\
            </Font></DCSubtitle>";
        let loaded = load_ok(&DCinemaInterop, interop);
        assert_eq!(
            loaded.paragraphs[0].text,
            "<font color=\"#FF0000\">x</font>"
        );

        let smpte = "<SubtitleReel><SubtitleList><Font ID=\"f\">\
            <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"8\"><Font Color=\"#FF0000\">x</Font></Text></Subtitle>\
            </Font></SubtitleList></SubtitleReel>";
        let loaded = load_ok(&DCinemaSmpte2007, smpte);
        assert_eq!(
            loaded.paragraphs[0].text,
            "<font color=\"#ff0000\">x</font>"
        );
    }

    #[test]
    fn interop_write_round_trip() {
        let original = make_subtitle(&[
            ("{\\an8}Top <i>it</i> & <b>bold</b>", 1_000.0, 2_612.0),
            (
                "Line1\n<font color=\"#FF0000\">red</font>",
                4_000.0,
                5_000.0,
            ),
            ("{\\an4}مرحبا left", 6_000.0, 7_000.0),
        ]);
        let written = DCinemaInterop
            .to_text(&original, "My Film".to_string())
            .expect("the cues write");
        assert!(
            written.contains("<DCSubtitle Version=\"1.0\">"),
            "{written}"
        );
        assert!(
            written.contains("<MovieTitle>My Film</MovieTitle>"),
            "{written}"
        );
        assert!(written.contains("TimeIn=\"00:00:01:000\""), "{written}");
        assert!(written.contains("TimeOut=\"00:00:02:153\""), "{written}");
        assert!(written.contains("VAlign=\"top\""), "{written}");
        assert!(written.contains("VPosition=\"14\""), "{written}");
        assert!(written.contains("HPosition=\"10\""), "{written}");
        assert!(written.contains("Direction=\"horizontal\""), "{written}");

        let reloaded = load_ok(&DCinemaInterop, &written);
        assert_eq!(reloaded.len(), 3);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "{\\an8}Top <i>it</i> & <b>bold</b>"
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_612.0
        );
        // Writer colour FFFF0000 reloads through the Interop rotation.
        assert_eq!(
            reloaded.paragraphs[1].text,
            "Line1\n<font color=\"#FF0000FF\">red</font>"
        );
        assert_eq!(reloaded.paragraphs[2].text, "{\\an4}مرحبا left");
    }

    #[test]
    fn smpte_fresh_write_round_trip_defaults_to_24() {
        let original = make_subtitle(&[("{\\an8}Top <i>it</i>", 1_500.0, 2_500.0)]);
        let written = DCinemaSmpte2007
            .to_text(&original, "Fresh".to_string())
            .expect("the cue writes");
        assert!(
            written.contains(&format!("xmlns=\"{NS_2007}\"")),
            "{written}"
        );
        assert!(written.contains("<EditRate>24 1</EditRate>"), "{written}");
        assert!(
            written.contains("<TimeCodeRate>24</TimeCodeRate>"),
            "{written}"
        );
        assert!(written.contains("TimeIn=\"00:00:01:12\""), "{written}");
        assert!(written.contains("TimeOut=\"00:00:02:12\""), "{written}");
        assert!(written.contains("Direction=\"ltr\""), "{written}");
        assert!(
            written.contains("<ContentTitleText>Fresh</ContentTitleText>"),
            "{written}"
        );

        let reloaded = load_ok(&DCinemaSmpte2007, &written);
        assert_eq!(reloaded.paragraphs[0].text, "{\\an8}Top <i>it</i>");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_500.0
        );
    }

    #[test]
    fn smpte_write_preserves_header_edit_rate_and_font() {
        let loaded = load_ok(&DCinemaSmpte2007, SMPTE_FIXTURE);
        let written = DCinemaSmpte2007
            .to_text(&loaded, "ignored".to_string())
            .expect("the cues write");
        assert!(written.contains("<EditRate>24 1</EditRate>"), "{written}");
        assert!(
            written.contains("<TimeCodeRate>25</TimeCodeRate>"),
            "{written}"
        );
        assert!(
            written.contains("<ContentTitleText>Movie</ContentTitleText>"),
            "{written}"
        );
        assert!(written.contains("Size=\"39\""), "{written}");
        assert!(written.contains("ID=\"theFontId\""), "{written}");
        // 1480 ms at 25 fps is frame 12 of second 1.
        assert!(written.contains("TimeIn=\"00:00:01:12\""), "{written}");

        let reloaded = load_ok(&DCinemaSmpte2007, &written);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_480.0
        );
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn empty_subtitle_and_empty_text_behaviour() {
        for format in [&DCinemaInterop as &dyn SubtitleFormat, &DCinemaSmpte2007] {
            let written = format
                .to_text(&Subtitle::empty(), "t".to_string())
                .expect("an empty subtitle writes its skeleton");
            assert!(!written.contains("<Subtitle "), "{}", format.name());
            assert!(
                !format.is_mine(&lines(&written), "a.xml"),
                "{}",
                format.name()
            );
            let mut subtitle = Subtitle::empty();
            assert!(
                format
                    .load_subtitle(&mut subtitle, &lines(&written), "a.xml")
                    .is_err(),
                "{}",
                format.name()
            );
        }

        // Interop skips empty-text paragraphs (C#); SMPTE writes them as a
        // single-space Text (also C#).
        let blank = make_subtitle(&[("", 1_000.0, 2_000.0)]);
        let interop_text = DCinemaInterop
            .to_text(&blank, "t".to_string())
            .expect("writes");
        assert!(!interop_text.contains("<Subtitle "), "{interop_text}");

        let smpte_text = DCinemaSmpte2007
            .to_text(&blank, "t".to_string())
            .expect("writes");
        assert!(smpte_text.contains("<Subtitle "), "{smpte_text}");
        assert!(smpte_text.contains("> </Text>"), "{smpte_text}");
        let reloaded = load_ok(&DCinemaSmpte2007, &smpte_text);
        assert_eq!(reloaded.paragraphs[0].text, " ");
    }

    #[test]
    fn malformed_inputs_fail_without_panic() {
        let interop_cases = [
            "".to_string(),
            "garbage".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"00:00:01:000\" TimeOut=\"00:00:02:000\"><Text>hi</Text></Subtitle></Font>".to_string(),
            "<DCSubtitle><Font></DCSubtitle></Font>".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"00:00:01:000\"><Text>hi</Text></Subtitle></Font></DCSubtitle>".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"00:00:0x:00\" TimeOut=\"00:00:02:000\"><Text>hi</Text></Subtitle></Font></DCSubtitle>".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"-01:00:00:00\" TimeOut=\"00:00:02:000\"><Text>hi</Text></Subtitle></Font></DCSubtitle>".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"99999999999999999999999:00:00:00\" TimeOut=\"00:00:02:000\"><Text>hi</Text></Subtitle></Font></DCSubtitle>".to_string(),
            "<DCSubtitle><Font><Subtitle TimeIn=\"00:00:01:000\" TimeOut=\"00:00:02:000\"><Text>hi</Text".to_string(),
        ];
        for case in &interop_cases {
            assert!(!DCinemaInterop.is_mine(&lines(case), "a.xml"), "{case}");
            let mut subtitle = Subtitle::empty();
            assert!(
                DCinemaInterop
                    .load_subtitle(&mut subtitle, &lines(case), "a.xml")
                    .is_err(),
                "{case}"
            );
            assert!(subtitle.paragraphs.is_empty(), "{case}");
        }

        let smpte_cases = [
            "".to_string(),
            "garbage".to_string(),
            "<SubtitleReel><SubtitleList><Font><Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle>".to_string(),
            "<SubtitleReel><SubtitleList><Font><Subtitle TimeIn=\"00:00:01\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle></Font></SubtitleList></SubtitleReel>".to_string(),
        ];
        for case in &smpte_cases {
            assert!(!DCinemaSmpte2007.is_mine(&lines(case), "a.xml"), "{case}");
            let mut subtitle = Subtitle::empty();
            assert!(
                DCinemaSmpte2007
                    .load_subtitle(&mut subtitle, &lines(case), "a.xml")
                    .is_err(),
                "{case}"
            );
            assert!(subtitle.paragraphs.is_empty(), "{case}");
        }
    }

    #[test]
    fn smpte_rejects_2010_and_2014_namespaces() {
        for namespace in [NS_2010, NS_2014] {
            let xml = format!(
                "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font ID=\"f\"><Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle></Font></SubtitleList></SubtitleReel>"
            );
            assert!(!DCinemaSmpte2007.is_mine(&lines(&xml), "a.xml"), "{xml}");
            let mut subtitle = Subtitle::empty();
            assert!(
                DCinemaSmpte2007
                    .load_subtitle(&mut subtitle, &lines(&xml), "a.xml")
                    .is_err(),
                "{xml}"
            );
            assert!(!DCinemaInterop.is_mine(&lines(&xml), "a.xml"), "{xml}");
        }
    }

    #[test]
    fn writer_rejects_hostile_times() {
        let hostile: [(f64, f64); 5] = [
            (f64::NAN, 1_000.0),
            (0.0, f64::INFINITY),
            (-1.0, 1_000.0),
            (2_000.0, 1_000.0),
            (0.0, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS + 1.0),
        ];
        for (start, end) in hostile {
            let subtitle = make_subtitle(&[("x", start, end)]);
            for format in [&DCinemaInterop as &dyn SubtitleFormat, &DCinemaSmpte2007] {
                let result = format.to_text(&subtitle, "t".to_string());
                assert!(
                    matches!(result, Err(FormatError::SerializeFailed(_))),
                    "{} {start} {end}",
                    format.name()
                );
            }
        }
    }

    #[test]
    fn edit_rate_helper_standards_and_fallbacks() {
        use dcinema_edit_rate::{is_standard, to_valid_or_default, try_parse};
        assert_eq!(try_parse("24 1"), Some((24, 1)));
        assert_eq!(try_parse("  48\t1 "), Some((48, 1)));
        assert_eq!(try_parse("24 0"), None);
        assert_eq!(try_parse("-24 1"), None);
        assert_eq!(try_parse("+24 1"), None);
        assert_eq!(try_parse("24.0 1"), None);
        assert_eq!(try_parse("24"), None);
        assert_eq!(try_parse("24 1 2"), None);
        assert_eq!(try_parse(""), None);
        assert_eq!(try_parse("99999999999999999999 1"), None);

        assert!(is_standard("48 1"));
        assert!(is_standard("25 1"));
        assert!(!is_standard("24 2"));
        assert!(!is_standard("240 10"));
        assert!(!is_standard("abc"));

        assert_eq!(to_valid_or_default(" 48  1 ", 25.0), "48 1");
        assert_eq!(to_valid_or_default("", 24.0), "24 1");
        assert_eq!(to_valid_or_default("", 23.976), "25 1");
        assert_eq!(to_valid_or_default("garbage", 24.0), "24 1");
        assert_eq!(to_valid_or_default("", f64::NAN), "25 1");
    }

    #[test]
    fn bad_edit_rates_fall_back_on_load_and_write() {
        assert_eq!(edit_rate_ratio("48 0"), None);
        assert_eq!(edit_rate_ratio("24 1"), Some(24.0));
        assert_eq!(edit_rate_ratio("3 2"), Some(1.5));
        assert_eq!(parse_double_rate("-5"), None);
        assert_eq!(parse_double_rate("inf"), None);
        assert_eq!(parse_double_rate("25"), Some(25.0));

        let xml = "<SubtitleReel><EditRate>abc</EditRate><TimeCodeRate>-5</TimeCodeRate>\
            <SubtitleList><Font ID=\"f\">\
            <Subtitle TimeIn=\"00:00:01:12\" TimeOut=\"00:00:02:00\"><Text Vposition=\"8\">x</Text></Subtitle>\
            </Font></SubtitleList></SubtitleReel>";
        let loaded = load_ok(&DCinemaSmpte2007, xml);
        // Neither rate parses, so the 24 fps fall-back applies: 12 * 1000/24.
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        let written = DCinemaSmpte2007
            .to_text(&loaded, "t".to_string())
            .expect("writes");
        assert!(written.contains("<EditRate>24 1</EditRate>"), "{written}");
        assert!(
            written.contains("<TimeCodeRate>24</TimeCodeRate>"),
            "{written}"
        );
        assert!(written.contains("TimeIn=\"00:00:01:12\""), "{written}");
    }

    #[test]
    fn registry_detects_dcinema_and_keeps_existing_xml_writer() {
        let detected = FormatRegistry::detect_best(&lines(INTEROP_FIXTURE), "a.xml")
            .expect("a format claims the Interop fixture");
        assert_eq!(detected.name(), "D-Cinema interop");
        let detected = FormatRegistry::detect_best(&lines(SMPTE_FIXTURE), "a.xml")
            .expect("a format claims the SMPTE fixture");
        assert_eq!(detected.name(), "D-Cinema SMPTE 2007");

        // Existing samples keep their owners.
        let ttml =
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\">hello</p></body></tt>";
        let detected = FormatRegistry::detect_best(&lines(ttml), "a.xml")
            .expect("a format claims the TTML sample");
        assert_eq!(detected.name(), "Timed Text 1.0");

        // The shared .xml writer stays the first registered .xml format.
        let writer = FormatRegistry::all()
            .into_iter()
            .find(|format| format.extension() == "xml")
            .expect("an XML writer is registered");
        assert_eq!(writer.name(), "EBU-TT-D");
    }

    #[test]
    fn hostile_numbers_do_not_panic() {
        assert_eq!(parse_interop_time(""), None);
        assert_eq!(parse_interop_time("00:00:01"), None);
        assert_eq!(parse_interop_time("ää:00:00:00"), None);
        assert_eq!(
            parse_interop_time("00:00:01:999999999999999999999"),
            Some(1_999.0)
        );
        assert_eq!(parse_interop_time("00:00:01.999999999999"), Some(1_999.0));
        assert_eq!(parse_smpte_time("00:00:01:12", 0.0), None);
        assert_eq!(parse_smpte_time("00:00:01:12", f64::NAN), None);
        assert_eq!(parse_smpte_time("00:00:01:12", f64::INFINITY), None);
        assert_eq!(parse_smpte_time("garbage", 24.0), None);
        assert_eq!(format_smpte_time(1_500, 0.0), None);
        assert_eq!(dc_writer_color("not a colour at all {{{"), None);
        assert_eq!(dc_writer_color("#FF0000"), Some("FFFF0000".to_string()));
        assert_eq!(dc_writer_color("#F00"), Some("FFFFFF00".to_string()));
    }

    #[test]
    fn smpte2010_2014_names_and_detection_matrix() {
        assert_eq!(DCinemaSmpte2010.name(), "D-Cinema SMPTE 2010");
        assert_eq!(DCinemaSmpte2010.extension(), "xml");
        assert_eq!(DCinemaSmpte2014.name(), "D-Cinema SMPTE 2014");
        assert_eq!(DCinemaSmpte2014.extension(), "xml");

        // Each fixture is claimed only by its own reader, and the other
        // SMPTE readers (and Interop) refuse to load it.
        let matrix: [(&dyn SubtitleFormat, &str, &str); 4] = [
            (&DCinemaInterop, INTEROP_FIXTURE, "interop"),
            (&DCinemaSmpte2007, SMPTE_FIXTURE, "2007"),
            (&DCinemaSmpte2010, SMPTE2010_FIXTURE, "2010"),
            (&DCinemaSmpte2014, SMPTE2014_FIXTURE, "2014"),
        ];
        for (_owner, fixture, owner_name) in &matrix {
            for (candidate, _, candidate_name) in &matrix {
                let claimed = candidate.is_mine(&lines(fixture), "a.xml");
                assert_eq!(
                    claimed,
                    candidate_name == owner_name,
                    "{candidate_name} vs {owner_name}"
                );
                if candidate_name != owner_name {
                    let mut subtitle = Subtitle::empty();
                    assert!(
                        candidate
                            .load_subtitle(&mut subtitle, &lines(fixture), "a.xml")
                            .is_err(),
                        "{candidate_name} loads the {owner_name} fixture"
                    );
                    assert!(subtitle.paragraphs.is_empty());
                }
            }
        }

        // A namespace-less SubtitleReel is claimed by all three SMPTE
        // readers, as in C# (registry order resolves it to 2007).
        let bare = "<SubtitleReel><SubtitleList><Font ID=\"f\">\
            <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"1\">x</Text></Subtitle>\
            </Font></SubtitleList></SubtitleReel>";
        assert!(!DCinemaInterop.is_mine(&lines(bare), "a.xml"));
        assert!(DCinemaSmpte2007.is_mine(&lines(bare), "a.xml"));
        assert!(DCinemaSmpte2010.is_mine(&lines(bare), "a.xml"));
        assert!(DCinemaSmpte2014.is_mine(&lines(bare), "a.xml"));
        assert!(!DCinemaSmpte2010.is_mine(&[], "a.xml"));
        assert!(!DCinemaSmpte2014.is_mine(&[], "a.xml"));
    }

    #[test]
    fn smpte2010_and_2014_load_times_and_interop_colours() {
        for (format, fixture) in [
            (&DCinemaSmpte2010 as &dyn SubtitleFormat, SMPTE2010_FIXTURE),
            (&DCinemaSmpte2014, SMPTE2014_FIXTURE),
        ] {
            let loaded = load_ok(format, fixture);
            assert_eq!(loaded.len(), 2, "{}", format.name());
            // 12 frames at TimeCodeRate 25 (not the 24 1 EditRate) = 480 ms.
            assert_eq!(loaded.paragraphs[0].text, "Hello");
            assert_eq!(
                loaded.paragraphs[0].start_time.total_milliseconds(),
                1_480.0
            );
            assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2_000.0);
            // 2010/2014 delegate colour conversion to Interop: FFFF0000
            // rotates to #RRGGBBAA, unlike 2007's lower-cased #ffff0000.
            assert_eq!(
                loaded.paragraphs[1].text,
                "{\\an6}<i><font color=\"#FF0000FF\">both</font></i>plain",
                "{}",
                format.name()
            );
            assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 4_400.0);
        }
    }

    #[test]
    fn smpte2010_parent_bold_bug_and_2014_correct_wrap() {
        let bold_parent = |namespace: &str, text_attrs: &str| {
            format!(
                "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font ID=\"f\" Weight=\"bold\">\
                 <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"8\" {text_attrs}>all</Text></Subtitle>\
                 </Font></SubtitleList></SubtitleReel>"
            )
        };
        // No {\an…} prefix: the C# 2010 writer of the parent-bold branch
        // emits "<i>" — reproduced here; 2014 correctly emits "<b>".
        let loaded = load_ok(&DCinemaSmpte2010, &bold_parent(NS_2010, ""));
        assert_eq!(loaded.paragraphs[0].text, "<i>all</i>");
        let loaded = load_ok(&DCinemaSmpte2014, &bold_parent(NS_2014, ""));
        assert_eq!(loaded.paragraphs[0].text, "<b>all</b>");
        // With an {\an…} prefix the 2010 insertion point is correct.
        let loaded = load_ok(
            &DCinemaSmpte2010,
            &bold_parent(NS_2010, "Valign=\"bottom\" Halign=\"left\""),
        );
        assert_eq!(loaded.paragraphs[0].text, "{\\an1}<b>all</b>");
    }

    #[test]
    fn smpte2010_font_under_subtitle_differs_from_2014() {
        let nested = |namespace: &str| {
            format!(
                "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font ID=\"f\">\
                 <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\">\
                 <Font Italic=\"yes\" Color=\"FFFF0000\"><Text>x</Text></Font>\
                 </Subtitle></Font></SubtitleList></SubtitleReel>"
            )
        };
        // 2010 honours a Font directly under Subtitle (and TrimEnds the
        // trailing newline its branch appends).
        let loaded = load_ok(&DCinemaSmpte2010, &nested(NS_2010));
        assert_eq!(
            loaded.paragraphs[0].text,
            "<i><font color=\"#FF0000FF\">x</font></i>"
        );
        // 2014 appends the Font's inner text plainly, like 2007.
        let loaded = load_ok(&DCinemaSmpte2014, &nested(NS_2014));
        assert_eq!(loaded.paragraphs[0].text, "x");
    }

    #[test]
    fn smpte2010_and_2014_write_round_trip() {
        let original = make_subtitle(&[("{\\an8}Top <i>it</i>", 1_500.0, 2_500.0)]);

        let written2010 = DCinemaSmpte2010
            .to_text(&original, "Fresh".to_string())
            .expect("the cue writes");
        assert!(
            written2010.contains(&format!("xmlns=\"{NS_2010}\"")),
            "{written2010}"
        );
        assert!(
            written2010.contains("xmlns:xs=\"http://www.w3.org/2001/XMLSchema\""),
            "{written2010}"
        );
        assert!(
            written2010.contains("<EditRate>24 1</EditRate>"),
            "{written2010}"
        );
        assert!(
            written2010.contains("<TimeCodeRate>24</TimeCodeRate>"),
            "{written2010}"
        );
        assert!(
            written2010.contains("<IssueDate>2012-06-26T12:33:59.000-00:00</IssueDate>"),
            "{written2010}"
        );
        assert!(
            written2010.contains("TimeIn=\"00:00:01:12\""),
            "{written2010}"
        );
        assert!(written2010.contains("Direction=\"ltr\""), "{written2010}");

        let written2014 = DCinemaSmpte2014
            .to_text(&original, "Fresh".to_string())
            .expect("the cue writes");
        assert!(
            written2014.contains(&format!("xmlns=\"{NS_2014}\"")),
            "{written2014}"
        );
        assert!(!written2014.contains("xmlns:xs"), "{written2014}");
        assert!(
            written2014.contains("<IssueDate>2012-06-26T12:33:59</IssueDate>"),
            "{written2014}"
        );
        assert!(!written2014.contains(".000-00:00"), "{written2014}");
        assert!(
            written2014.contains("TimeIn=\"00:00:01:12\""),
            "{written2014}"
        );

        for (format, written, other) in [
            (
                &DCinemaSmpte2010 as &dyn SubtitleFormat,
                &written2010,
                &DCinemaSmpte2014 as &dyn SubtitleFormat,
            ),
            (&DCinemaSmpte2014, &written2014, &DCinemaSmpte2010),
        ] {
            assert!(
                format.is_mine(&lines(written), "a.xml"),
                "{}",
                format.name()
            );
            assert!(!other.is_mine(&lines(written), "a.xml"), "{}", other.name());
            assert!(!DCinemaSmpte2007.is_mine(&lines(written), "a.xml"));
            let mut subtitle = Subtitle::empty();
            assert!(
                other
                    .load_subtitle(&mut subtitle, &lines(written), "a.xml")
                    .is_err(),
                "{}",
                other.name()
            );
            let reloaded = load_ok(format, written);
            assert_eq!(reloaded.paragraphs[0].text, "{\\an8}Top <i>it</i>");
            assert_eq!(
                reloaded.paragraphs[0].start_time.total_milliseconds(),
                1_500.0
            );
            assert_eq!(
                reloaded.paragraphs[0].end_time.total_milliseconds(),
                2_500.0
            );

            // An empty subtitle writes a skeleton no reader claims.
            let empty = format
                .to_text(&Subtitle::empty(), "t".to_string())
                .expect("an empty subtitle writes its skeleton");
            assert!(!empty.contains("<Subtitle "), "{}", format.name());
            assert!(
                !format.is_mine(&lines(&empty), "a.xml"),
                "{}",
                format.name()
            );
        }
    }

    #[test]
    fn smpte2014_write_truncates_reused_issue_date() {
        let xml = format!(
            "<SubtitleReel xmlns=\"{NS_2014}\"><IssueDate>2012-06-26T12:33:59.000-00:00</IssueDate>\
             <EditRate>25 1</EditRate><TimeCodeRate>25</TimeCodeRate>\
             <SubtitleList><Font ID=\"f\">\
             <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text Vposition=\"8\">x</Text></Subtitle>\
             </Font></SubtitleList></SubtitleReel>"
        );
        let loaded = load_ok(&DCinemaSmpte2014, &xml);
        let written2014 = DCinemaSmpte2014
            .to_text(&loaded, "t".to_string())
            .expect("writes");
        assert!(
            written2014.contains("<IssueDate>2012-06-26T12:33:59</IssueDate>"),
            "{written2014}"
        );
        // 2010 keeps the reused issue date whole.
        let written2010 = DCinemaSmpte2010
            .to_text(&loaded, "t".to_string())
            .expect("writes");
        assert!(
            written2010.contains("<IssueDate>2012-06-26T12:33:59.000-00:00</IssueDate>"),
            "{written2010}"
        );
    }

    #[test]
    fn smpte2010_2014_malformed_inputs_fail_without_panic() {
        for (format, namespace) in [
            (&DCinemaSmpte2010 as &dyn SubtitleFormat, NS_2010),
            (&DCinemaSmpte2014, NS_2014),
        ] {
            let cases = [
                String::new(),
                "garbage".to_string(),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font><Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle>"
                ),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font></SubtitleReel></Font></SubtitleList>"
                ),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font><Subtitle TimeIn=\"00:00:01:00\"><Text>hi</Text></Subtitle></Font></SubtitleList></SubtitleReel>"
                ),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font><Subtitle TimeIn=\"00:00:0x:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle></Font></SubtitleList></SubtitleReel>"
                ),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font><Subtitle TimeIn=\"99999999999999999999999:00:00:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle></Font></SubtitleList></SubtitleReel>"
                ),
                format!(
                    "<SubtitleReel xmlns=\"{namespace}\"><SubtitleList><Font><Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text"
                ),
            ];
            for case in &cases {
                assert!(
                    !format.is_mine(&lines(case), "a.xml"),
                    "{}: {case}",
                    format.name()
                );
                let mut subtitle = Subtitle::empty();
                assert!(
                    format
                        .load_subtitle(&mut subtitle, &lines(case), "a.xml")
                        .is_err(),
                    "{}: {case}",
                    format.name()
                );
                assert!(subtitle.paragraphs.is_empty(), "{}: {case}", format.name());
            }
        }
    }

    #[test]
    fn smpte2010_2014_writer_rejects_hostile_times() {
        let subtitle = make_subtitle(&[("x", f64::NAN, 1_000.0)]);
        for format in [&DCinemaSmpte2010 as &dyn SubtitleFormat, &DCinemaSmpte2014] {
            let result = format.to_text(&subtitle, "t".to_string());
            assert!(
                matches!(result, Err(FormatError::SerializeFailed(_))),
                "{}",
                format.name()
            );
        }
    }

    #[test]
    fn registry_detects_smpte2010_and_2014() {
        let detected = FormatRegistry::detect_best(&lines(SMPTE2010_FIXTURE), "a.xml")
            .expect("a format claims the 2010 fixture");
        assert_eq!(detected.name(), "D-Cinema SMPTE 2010");
        let detected = FormatRegistry::detect_best(&lines(SMPTE2014_FIXTURE), "a.xml")
            .expect("a format claims the 2014 fixture");
        assert_eq!(detected.name(), "D-Cinema SMPTE 2014");

        // A bare SubtitleReel resolves to the first registered SMPTE
        // reader (2007), as in C#'s registry order.
        let bare = "<SubtitleReel><SubtitleList><Font ID=\"f\">\
            <Subtitle TimeIn=\"00:00:01:00\" TimeOut=\"00:00:02:00\"><Text>hi</Text></Subtitle>\
            </Font></SubtitleList></SubtitleReel>";
        let detected = FormatRegistry::detect_best(&lines(bare), "a.xml")
            .expect("a format claims the bare fixture");
        assert_eq!(detected.name(), "D-Cinema SMPTE 2007");
    }
}
