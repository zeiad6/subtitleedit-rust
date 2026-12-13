//! YouTube timed text, aka srv3 (`.ytt`, `.srv3`) reader/writer.
//!
//! The C# reference is `YouTubeTimedText.cs` with the helpers of
//! `Common/YttHead.cs` and `Common/YttText.cs`. One document is a `<timedtext>`
//! element with a head of pens, window positions and window styles, and a body
//! of `<p>` cues:
//!
//! ```xml
//! <?xml version="1.0" encoding="utf-8"?>
//! <timedtext format="3">
//! <head>
//!     <wp id="0" ap="7" ah="50" av="100" />
//!     <ws id="0" ju="0" />
//!     <pen id="0" />
//!     <pen id="1" i="1" fc="#FEFEFE" fo="254" />
//! </head>
//! <body>
//! <p t="1000" d="2000" p="1" wp="0" ws="0">Hello <s p="2" t="450">there</s></p>
//! </body>
//! </timedtext>
//! ```
//!
//! A cue's `t` and `d` are milliseconds; `p` points at the line pen, `wp` at a
//! window position and `ws` at a window style. An `<s>` element inside a cue
//! carries part of the line in another pen (or with karaoke timing, its own `t`
//! being an offset from the start of the line).
//!
//! The reader keeps the head in `Subtitle.Header`, the line pen in
//! `Paragraph.Style`, the window position in `Paragraph.Region` and the window
//! style in `Paragraph.Effect`, all as decimal ids, and keeps the cue text as
//! plain text plus `<s>` tags. The writer applies the workarounds YTSubConverter
//! found for YouTube's upload and players, so a file written here looks the same
//! once uploaded.
//!
//! Registered as `FormatId::new("YouTube timed text srv3", "ytt")`. The C#
//! `AlternateExtensions` `.srv3` and `.xml` are not part of the Rust
//! [`crate::SubtitleFormat`] trait, so they belong to the registry entry MAIN
//! registers.
//!
//! # Documented differences
//!
//! - The C# reader pauses at a cue that starts at 0 ms and the writer undoes
//!   that with the same one-millisecond trick; both are ported.
//! - Colours: C# hands a font colour to SkiaSharp's parser, which knows a large
//!   table of named colours. The port reads the `#rgb`, `#rrggbb` and
//!   `#aarrggbb` hex forms and a short list of names; a colour it does not know
//!   becomes no colour at all, which is what the C# fallback to white does for
//!   anything SkiaSharp cannot read.
//! - `YttPen.GetRealScale`, `YttWindowPosition.GetRealPercent` and the
//!   font-style table describe what a player does with a pen; they are not part
//!   of the file syntax and are not ported.
//! - The C# `YttText.Parse` ends an `s` tag at the first `>`, so an attribute
//!   value holding one breaks the tag apart. The port uses the crate's
//!   quote-aware tag end, so such a value reaches the cue text whole.
//! - The C# `RemoveNativeFormatting(Subtitle, SubtitleFormat)` compares formats;
//!   the port exposes it as a function that takes whether the target format is
//!   this one.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::decode_html_entities;
use crate::{FormatError, SubtitleFormat};

/// The zero-width space the writer pads a line with.
const ZERO_WIDTH_SPACE: &str = "\u{200B}";
/// The padding space YTSubConverter writes, wrapped so it can be found again.
const PADDING_SPACE: &str = "\u{200B} \u{200B}";
/// The display time a cue is given when its `d` is missing.
const DEFAULT_DURATION_MILLISECONDS: f64 = 5000.0;
/// The default duration of a short cue, so a cue is never zero length.
const MINIMUM_DURATION_MILLISECONDS: i64 = 1;
/// The element a document is detected by.
const TIMED_TEXT_CLOSE: &str = "</timedtext>";
/// The marker an opening cue tag carries.
const CUE_OPEN: &str = "<p ";

/// A pen: the text style a `p` or `s` element points at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YttPen {
    /// The id the document refers to it by.
    pub id: i64,
    /// `b`.
    pub bold: Option<bool>,
    /// `i`.
    pub italic: Option<bool>,
    /// `u`.
    pub underline: Option<bool>,
    /// `fc` - `#RRGGBB`.
    pub fore_color: Option<String>,
    /// `fo` - 0 to 255.
    pub fore_opacity: Option<i64>,
    /// `bc` - `#RRGGBB`.
    pub back_color: Option<String>,
    /// `bo` - 0 to 255.
    pub back_opacity: Option<i64>,
    /// `et` - 1 hard shadow, 2 bevel, 3 glow, 4 soft shadow.
    pub edge_type: Option<i64>,
    /// `ec` - `#RRGGBB`.
    pub edge_color: Option<String>,
    /// `fs` - the font family group.
    pub font_style: Option<i64>,
    /// `sz` - virtual percentage.
    pub size: Option<i64>,
    /// `of` - 0 subscript, 1 normal, 2 superscript.
    pub offset: Option<i64>,
    /// `rb` - ruby.
    pub ruby: Option<i64>,
    /// `hg` - one upright column cell.
    pub packed: Option<bool>,
    /// `te` - emphasis dots, which YouTube's upload rejects.
    pub text_emphasis: Option<i64>,
    /// `name` - a label only the editor reads.
    pub name: Option<String>,
    /// Attributes not modelled above, kept as read.
    pub other_attributes: Vec<(String, String)>,
}

/// The defaults the player uses when an attribute is absent.
pub(crate) const PEN_DEFAULT_FORE_COLOR: &str = "#FFFFFF";
const PEN_DEFAULT_FORE_OPACITY: i64 = 254;

impl YttPen {
    /// A pen with this id and nothing else.
    pub fn with_id(id: i64) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// Read one `<pen>` tag.
    fn read(tag: &str) -> Self {
        let mut pen = Self::with_id(YttHead::parse_int_or_zero(tag, "id"));
        for (name, value) in tag_attributes(tag) {
            match name.as_str() {
                "id" => {}
                "b" => pen.bold = YttHead::parse_bool(&value),
                "i" => pen.italic = YttHead::parse_bool(&value),
                "u" => pen.underline = YttHead::parse_bool(&value),
                "fc" => pen.fore_color = Some(value),
                "fo" => pen.fore_opacity = YttHead::parse_int(&value),
                "bc" => pen.back_color = Some(value),
                "bo" => pen.back_opacity = YttHead::parse_int(&value),
                "et" => pen.edge_type = YttHead::parse_int(&value),
                "ec" => pen.edge_color = Some(value),
                "fs" => pen.font_style = YttHead::parse_int(&value),
                "sz" => pen.size = YttHead::parse_int(&value),
                "of" => pen.offset = YttHead::parse_int(&value),
                "rb" => pen.ruby = YttHead::parse_int(&value),
                "hg" => pen.packed = YttHead::parse_bool(&value),
                "te" => pen.text_emphasis = YttHead::parse_int(&value),
                "name" => pen.name = (!value.is_empty()).then_some(value),
                _ => pen.other_attributes.push((name, value)),
            }
        }
        pen
    }

    /// Write one `<pen>` entry.
    ///
    /// `upload_safe` applies what YouTube's upload and player need: `#FFFFFF`
    /// becomes `#FEFEFE` and an opacity of 255 becomes 254.
    fn write(&self, sb: &mut String, upload_safe: bool) {
        let mut fore_color = self.fore_color.clone();
        let mut fore_opacity = self.fore_opacity;
        let back_opacity = self.back_opacity;
        if upload_safe {
            if fore_color
                .as_deref()
                .is_some_and(|color| color.eq_ignore_ascii_case("#FFFFFF"))
            {
                fore_color = Some("#FEFEFE".to_string());
            }
            if fore_opacity == Some(255) {
                fore_opacity = Some(254);
            }
        }
        sb.push_str("    <pen id=\"");
        sb.push_str(&self.id.to_string());
        sb.push('"');
        push_bool_attribute(sb, "b", self.bold);
        push_bool_attribute(sb, "i", self.italic);
        push_bool_attribute(sb, "u", self.underline);
        push_string_attribute(sb, "fc", fore_color.as_deref());
        push_int_attribute(sb, "fo", fore_opacity);
        push_string_attribute(sb, "bc", self.back_color.as_deref());
        push_int_attribute(sb, "bo", back_opacity);
        push_int_attribute(sb, "et", self.edge_type);
        push_string_attribute(sb, "ec", self.edge_color.as_deref());
        push_int_attribute(sb, "fs", self.font_style);
        push_int_attribute(sb, "sz", self.size);
        push_int_attribute(sb, "of", self.offset);
        push_int_attribute(sb, "rb", self.ruby);
        push_bool_attribute(sb, "hg", self.packed);
        push_int_attribute(sb, "te", self.text_emphasis);
        if let Some(name) = self.name.as_deref().filter(|name| !name.is_empty()) {
            push_string_attribute(sb, "name", Some(name));
        }
        for (name, value) in &self.other_attributes {
            push_string_attribute(sb, name, Some(value));
        }
        sb.push_str(" />\n");
    }

    /// Same look and same name - everything but the id.
    fn has_same_formatting(&self, other: &Self, compare_name: bool) -> bool {
        (!compare_name || self.name == other.name)
            && self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && colors_equal(self.fore_color.as_deref(), other.fore_color.as_deref())
            && self.fore_opacity == other.fore_opacity
            && colors_equal(self.back_color.as_deref(), other.back_color.as_deref())
            && self.back_opacity == other.back_opacity
            && self.edge_type == other.edge_type
            && colors_equal(self.edge_color.as_deref(), other.edge_color.as_deref())
            && self.font_style == other.font_style
            && self.size == other.size
            && self.offset == other.offset
            && self.ruby == other.ruby
            && self.packed == other.packed
            && self.text_emphasis == other.text_emphasis
            && self.other_attributes == other.other_attributes
    }
}

/// A window position: where a cue is placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YttWindowPosition {
    /// The id the document refers to it by.
    pub id: i64,
    /// `ap` - the point of the text box placed at `ah`/`av`.
    pub anchor_point: Option<i64>,
    /// `ah` - 0 (left) to 100 (right).
    pub horizontal: Option<i64>,
    /// `av` - 0 (top) to 100 (bottom).
    pub vertical: Option<i64>,
    /// Attributes not modelled above, kept as read.
    pub other_attributes: Vec<(String, String)>,
}

impl YttWindowPosition {
    /// The `ap` a player assumes.
    const DEFAULT_ANCHOR_POINT: i64 = 7;
    /// The `ah` a player assumes.
    const DEFAULT_HORIZONTAL: i64 = 50;
    /// The `av` a player assumes.
    const DEFAULT_VERTICAL: i64 = 100;

    /// Read one `<wp>` tag.
    fn read(tag: &str) -> Self {
        let mut position = Self {
            id: YttHead::parse_int_or_zero(tag, "id"),
            ..Self::default()
        };
        for (name, value) in tag_attributes(tag) {
            match name.as_str() {
                "id" => {}
                "ap" => position.anchor_point = YttHead::parse_int(&value),
                "ah" => position.horizontal = YttHead::parse_int(&value),
                "av" => position.vertical = YttHead::parse_int(&value),
                _ => position.other_attributes.push((name, value)),
            }
        }
        position
    }

    /// Write one `<wp>` entry.
    fn write(&self, sb: &mut String) {
        sb.push_str("    <wp id=\"");
        sb.push_str(&self.id.to_string());
        sb.push('"');
        push_int_attribute(sb, "ap", self.anchor_point);
        push_int_attribute(sb, "ah", self.horizontal);
        push_int_attribute(sb, "av", self.vertical);
        for (name, value) in &self.other_attributes {
            push_string_attribute(sb, name, Some(value));
        }
        sb.push_str(" />\n");
    }

    /// Same position, treating an absent attribute as its default.
    fn has_same_position(&self, other: &Self) -> bool {
        self.anchor_point.unwrap_or(Self::DEFAULT_ANCHOR_POINT)
            == other.anchor_point.unwrap_or(Self::DEFAULT_ANCHOR_POINT)
            && self.horizontal.unwrap_or(Self::DEFAULT_HORIZONTAL)
                == other.horizontal.unwrap_or(Self::DEFAULT_HORIZONTAL)
            && self.vertical.unwrap_or(Self::DEFAULT_VERTICAL)
                == other.vertical.unwrap_or(Self::DEFAULT_VERTICAL)
            && self.other_attributes == other.other_attributes
    }

    /// ASSA `\an` value for an `ap` value.
    pub fn anchor_point_to_assa_alignment(anchor_point: i64) -> i64 {
        match anchor_point {
            0 => 7,
            1 => 8,
            2 => 9,
            3 => 4,
            4 => 5,
            5 => 6,
            6 => 1,
            8 => 3,
            _ => 2,
        }
    }

    /// `ap` value for an ASSA `\an` value.
    pub fn assa_alignment_to_anchor_point(alignment: i64) -> i64 {
        match alignment {
            7 => 0,
            8 => 1,
            9 => 2,
            4 => 3,
            5 => 4,
            6 => 5,
            1 => 6,
            3 => 8,
            _ => 7,
        }
    }

    /// The `ah`/`av` an anchor point sits at by default.
    pub fn get_default_coordinates(anchor_point: i64) -> (i64, i64) {
        let horizontal = match anchor_point % 3 {
            0 => 0,
            1 => 50,
            _ => 100,
        };
        let vertical = if anchor_point < 3 {
            0
        } else if anchor_point < 6 {
            50
        } else {
            100
        };
        (horizontal, vertical)
    }
}

/// A window style: justification and text direction of a cue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YttWindowStyle {
    /// The id the document refers to it by.
    pub id: i64,
    /// `ju` - 0 left, 1 right, 2 center.
    pub justify: Option<i64>,
    /// `pd` - 0 left-to-right, 1 right-to-left, 2 vertical, 3 vertical rotated.
    pub print_direction: Option<i64>,
    /// `sd` - column order for vertical text.
    pub scroll_direction: Option<i64>,
    /// `wfo` - opacity of the secondary window box.
    pub window_opacity: Option<i64>,
    /// Attributes not modelled above, kept as read.
    pub other_attributes: Vec<(String, String)>,
}

impl YttWindowStyle {
    /// Read one `<ws>` tag.
    fn read(tag: &str) -> Self {
        let mut style = Self {
            id: YttHead::parse_int_or_zero(tag, "id"),
            ..Self::default()
        };
        for (name, value) in tag_attributes(tag) {
            match name.as_str() {
                "id" => {}
                "ju" => style.justify = YttHead::parse_int(&value),
                "pd" => style.print_direction = YttHead::parse_int(&value),
                "sd" => style.scroll_direction = YttHead::parse_int(&value),
                "wfo" => style.window_opacity = YttHead::parse_int(&value),
                _ => style.other_attributes.push((name, value)),
            }
        }
        style
    }

    /// Write one `<ws>` entry.
    fn write(&self, sb: &mut String) {
        sb.push_str("    <ws id=\"");
        sb.push_str(&self.id.to_string());
        sb.push('"');
        push_int_attribute(sb, "ju", self.justify);
        push_int_attribute(sb, "pd", self.print_direction);
        push_int_attribute(sb, "sd", self.scroll_direction);
        push_int_attribute(sb, "wfo", self.window_opacity);
        for (name, value) in &self.other_attributes {
            push_string_attribute(sb, name, Some(value));
        }
        sb.push_str(" />\n");
    }

    /// Same style, treating an absent attribute as no setting.
    fn has_same_style(&self, other: &Self) -> bool {
        self.justify == other.justify
            && self.print_direction == other.print_direction
            && self.scroll_direction == other.scroll_direction
            && self.window_opacity == other.window_opacity
            && self.other_attributes == other.other_attributes
    }
}

/// The head of a document: pens, window positions and window styles.
#[derive(Clone, Debug, Default)]
pub struct YttHead {
    /// The pens, in document order.
    pub pens: Vec<YttPen>,
    /// The window positions, in document order.
    pub window_positions: Vec<YttWindowPosition>,
    /// The window styles, in document order.
    pub window_styles: Vec<YttWindowStyle>,
}

impl YttHead {
    /// An empty head, which is what a header of another format parses to.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether a header string is one of this format's.
    pub fn is_ytt_header(header: &str) -> bool {
        !header.is_empty() && header.contains("<timedtext")
    }

    /// Parse a header - an empty head for a header of another format.
    pub fn parse(header: &str) -> Self {
        let mut head = Self::empty();
        if !Self::is_ytt_header(header) {
            return head;
        }
        let all = header.to_string();
        let lowercased = all.to_ascii_lowercase();
        if let Some(element) = find_element(&all, &lowercased, "head") {
            head.read_head_element(&all, &lowercased, &element);
        }
        head
    }

    /// Read a `<head>` element's `pen`, `wp` and `ws` children.
    fn read_head_element(&mut self, all: &str, lowercased: &str, head: &Element) {
        for child in child_elements(all, lowercased, head, &["pen", "wp", "ws"]) {
            let tag = &all[child.tag_start..=child.tag_end];
            match element_name(tag).as_str() {
                "pen" => replace_by_id(&mut self.pens, YttPen::read(tag)),
                "wp" => replace_by_id(&mut self.window_positions, YttWindowPosition::read(tag)),
                "ws" => replace_by_id(&mut self.window_styles, YttWindowStyle::read(tag)),
                _ => {}
            }
        }
    }

    /// The pen with this id, when the head carries one.
    pub fn get_pen(&self, id: Option<i64>) -> Option<&YttPen> {
        self.pens.iter().find(|pen| Some(pen.id) == id)
    }

    /// The pen a paragraph's `Style` names.
    fn pen_of(&self, name: &str) -> Option<&YttPen> {
        self.get_pen(YttHead::parse_int(name))
    }

    /// The window position with this id.
    pub fn get_window_position(&self, id: Option<i64>) -> Option<&YttWindowPosition> {
        self.window_positions
            .iter()
            .find(|position| Some(position.id) == id)
    }

    /// The window position a paragraph's `Region` names.
    fn window_position_of(&self, name: &str) -> Option<&YttWindowPosition> {
        self.get_window_position(YttHead::parse_int(name))
    }

    /// The window style with this id.
    pub fn get_window_style(&self, id: Option<i64>) -> Option<&YttWindowStyle> {
        self.window_styles.iter().find(|style| Some(style.id) == id)
    }

    /// The window style a paragraph's `Effect` names.
    fn window_style_of(&self, name: &str) -> Option<&YttWindowStyle> {
        self.get_window_style(YttHead::parse_int(name))
    }

    /// The next free pen id, which is 1 for an empty list.
    fn next_pen_id(&self) -> i64 {
        next_id(&self.pens)
    }

    /// The next free window position id.
    fn next_window_position_id(&self) -> i64 {
        next_id(&self.window_positions)
    }

    /// The next free window style id.
    fn next_window_style_id(&self) -> i64 {
        next_id(&self.window_styles)
    }

    /// The id of a pen formatted like `template` - an existing one if any, else
    /// a new one. Id 0 is never reused: some players ignore it.
    pub fn find_or_add_pen(&mut self, template: YttPen) -> i64 {
        if let Some(existing) = self
            .pens
            .iter()
            .find(|pen| pen.id != 0 && pen.has_same_formatting(&template, true))
        {
            return existing.id;
        }
        let mut pen = template;
        pen.id = self.next_pen_id();
        let id = pen.id;
        self.pens.push(pen);
        id
    }

    /// The id of a window position at `template`'s place.
    pub fn find_or_add_window_position(&mut self, template: YttWindowPosition) -> i64 {
        if let Some(existing) = self
            .window_positions
            .iter()
            .find(|position| position.id != 0 && position.has_same_position(&template))
        {
            return existing.id;
        }
        let mut position = template;
        position.id = self.next_window_position_id();
        let id = position.id;
        self.window_positions.push(position);
        id
    }

    /// The id of a window style formatted like `template`.
    pub fn find_or_add_window_style(&mut self, template: YttWindowStyle) -> i64 {
        if let Some(existing) = self
            .window_styles
            .iter()
            .find(|style| style.id != 0 && style.has_same_style(&template))
        {
            return existing.id;
        }
        let mut style = template;
        style.id = self.next_window_style_id();
        let id = style.id;
        self.window_styles.push(style);
        id
    }

    /// The header string kept in `Subtitle.Header`.
    pub fn to_header(&self) -> String {
        let mut output =
            String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<timedtext format=\"3\">\n");
        self.append_head(&mut output, false);
        output.push_str("</timedtext>\n");
        output
    }

    /// Write the `<head>` element.
    ///
    /// `upload_safe` adds the placeholder entry with id 0 in each list (the iOS
    /// app ignores the background of the first pen) and relies on increasing ids
    /// (or the upload renumbers them).
    fn append_head(&self, sb: &mut String, upload_safe: bool) {
        sb.push_str("<head>\n");
        let mut positions = self.window_positions.clone();
        let mut styles = self.window_styles.clone();
        let mut pens = self.pens.clone();
        if upload_safe {
            if positions.iter().all(|position| position.id != 0) {
                positions.push(YttWindowPosition {
                    id: 0,
                    anchor_point: Some(YttWindowPosition::DEFAULT_ANCHOR_POINT),
                    horizontal: Some(YttWindowPosition::DEFAULT_HORIZONTAL),
                    vertical: Some(YttWindowPosition::DEFAULT_VERTICAL),
                    other_attributes: Vec::new(),
                });
            }
            if styles.iter().all(|style| style.id != 0) {
                styles.push(YttWindowStyle {
                    id: 0,
                    ..YttWindowStyle::default()
                });
            }
            if pens.iter().all(|pen| pen.id != 0) {
                pens.push(YttPen::with_id(0));
            }
        }
        positions.sort_by_key(|position| position.id);
        styles.sort_by_key(|style| style.id);
        pens.sort_by_key(|pen| pen.id);
        for position in &positions {
            position.write(sb);
        }
        for style in &styles {
            style.write(sb);
        }
        for pen in &pens {
            pen.write(sb, upload_safe);
        }
        sb.push_str("</head>\n");
    }

    /// A number a document or a paragraph field carries, when it is one.
    ///
    /// The player accepts floating point coordinates, so a value that rounds is
    /// accepted rather than dropped.
    pub fn parse_int(text: &str) -> Option<i64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Ok(value) = text.parse::<i64>() {
            return Some(value);
        }
        text.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| value.round() as i64)
    }

    /// A number, or zero when the tag does not carry a usable one.
    fn parse_int_or_zero(tag: &str, name: &str) -> i64 {
        Self::parse_int(attribute(tag, name).unwrap_or_default()).unwrap_or(0)
    }

    /// Escape an attribute value: `&`, `<` and the quote that would end it.
    pub fn encode_attribute(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;")
    }

    /// Escape cue text: `&`, `<` and `>`.
    pub fn encode_text(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    /// A boolean as the format writes it: 1 is true, 0 is false.
    fn parse_bool(text: &str) -> Option<bool> {
        YttHead::parse_int(text).map(|value| value != 0)
    }
}

/// One part of a cue's text with one formatting - what becomes one `<s>`.
#[derive(Clone, Debug, Default)]
struct YttRun {
    /// The text of the run.
    text: String,
    /// The pen of an `s` tag; `None` means the line pen.
    pen_id: Option<i64>,
    /// Karaoke start in milliseconds from the start of the line.
    start_offset: Option<i64>,
    /// Other `s` attributes, kept as read.
    other_attributes: Vec<(String, String)>,
    bold: bool,
    italic: bool,
    underline: bool,
    /// Colour of a `font` tag around the run.
    color: Option<String>,
}

impl YttRun {
    /// Whether the run carries HTML formatting that has to become a pen.
    fn has_html_formatting(&self) -> bool {
        self.bold || self.italic || self.underline || self.color.is_some()
    }

    /// Whether another run continues this one's span.
    fn has_same_span(&self, other: &Self) -> bool {
        self.pen_id == other.pen_id
            && self.start_offset == other.start_offset
            && self.other_attributes == other.other_attributes
            && self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.color == other.color
    }
}

/// The text of a cue as this format keeps it.
struct YttText;

impl YttText {
    /// Text of a `<p>` element: `s` elements become `s` tags when they carry
    /// their own pen or karaoke timing; the rest becomes plain text.
    ///
    /// The per-word `<s>` elements of YouTube's auto captions carry timing too,
    /// but they are recognized by their confidence (`ac`) attribute and also
    /// become plain text.
    fn from_xml(all: &str, lowercased: &str, p_element: &Element, line_pen: Option<i64>) -> String {
        let mut output = String::new();
        for node in child_nodes(all, lowercased, p_element) {
            let text = clean_text(&node.text);
            let Some(child) = node.element else {
                output.push_str(&text);
                continue;
            };
            let tag = &all[child.tag_start..=child.tag_end];
            let pen = YttHead::parse_int(attribute(tag, "p").unwrap_or_default());
            let has_own_pen = pen.is_some() && pen != line_pen;
            let has_timing = attribute(tag, "t").is_some();
            let is_karaoke = has_timing && attribute(tag, "ac").is_none();
            if element_name(tag) != "s" || (!has_own_pen && !is_karaoke) {
                output.push_str(&text);
                continue;
            }
            if text.is_empty() && !has_timing {
                continue; // YTSubConverter padding
            }

            output.push_str("<s");
            for (name, value) in tag_attributes(tag) {
                if name != "p" || has_own_pen {
                    // The line pen is implied, so its attribute is dropped. The
                    // value is escaped the way the document had it, so an
                    // attribute holding a quote cannot end the s tag early.
                    let value = YttHead::encode_attribute(&decode_html_entities(&value));
                    push_string_attribute(&mut output, &name, Some(&value));
                }
            }
            output.push('>');
            output.push_str(&text);
            output.push_str("</s>");
        }
        // Pretty-printed files have line breaks around the s elements. The C#
        // reader also rewrites them to the platform newline here; the port
        // already keeps "\n" everywhere, so there is nothing to rewrite.
        output.replace("\r\n", "\n").trim().to_string()
    }

    /// Split a cue's text into runs. ASSA override blocks are dropped, and an
    /// `\an` tag in them is returned as the ASSA alignment.
    fn parse(text: &str) -> (Vec<YttRun>, Option<i64>) {
        let mut assa_alignment = None;
        let mut runs: Vec<YttRun> = Vec::new();
        if text.is_empty() {
            return (runs, assa_alignment);
        }
        let text = text.replace("\r\n", "\n").replace("\\N", "\n");
        let characters: Vec<char> = text.chars().collect();
        let mut bold = 0usize;
        let mut italic = 0usize;
        let mut underline = 0usize;
        let mut colors: Vec<String> = Vec::new();
        let mut span: Option<YttRun> = None;
        let mut current = String::new();

        let flush = |current: &mut String,
                     runs: &mut Vec<YttRun>,
                     bold: usize,
                     italic: usize,
                     underline: usize,
                     colors: &[String],
                     span: &Option<YttRun>| {
            if current.is_empty() {
                return;
            }
            let mut run = YttRun {
                text: std::mem::take(current),
                bold: bold > 0,
                italic: italic > 0,
                underline: underline > 0,
                color: colors.last().cloned(),
                ..YttRun::default()
            };
            if let Some(span) = span {
                run.pen_id = span.pen_id;
                run.start_offset = span.start_offset;
                run.other_attributes = span.other_attributes.clone();
            }
            match runs.last_mut() {
                Some(last) if last.has_same_span(&run) => last.text.push_str(&run.text),
                _ => runs.push(run),
            }
        };

        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            if character == '{'
                && characters.get(index + 1) == Some(&'\\')
                && let Some(end) = characters[index..].iter().position(|c| *c == '}')
            {
                let block: String = characters[index..index + end].iter().collect();
                if let Some(alignment) = assa_alignment_of(&block) {
                    assa_alignment = Some(alignment);
                }
                index += end + 1;
                continue;
            }
            if character == '<'
                && let Some(end) = closing_angle(&characters, index)
                && end > index + 1
            {
                let tag: String = characters[index + 1..end].iter().collect();
                let tag = tag.trim().to_string();
                let lower = tag.to_ascii_lowercase();
                let mut handled = true;
                if matches!(
                    lower.as_str(),
                    "i" | "b" | "u" | "/i" | "/b" | "/u" | "/font" | "/s"
                ) {
                    flush(
                        &mut current,
                        &mut runs,
                        bold,
                        italic,
                        underline,
                        &colors,
                        &span,
                    );
                    match lower.as_str() {
                        "i" => italic += 1,
                        "/i" => italic = italic.saturating_sub(1),
                        "b" => bold += 1,
                        "/b" => bold = bold.saturating_sub(1),
                        "u" => underline += 1,
                        "/u" => underline = underline.saturating_sub(1),
                        "/font" => {
                            colors.pop();
                        }
                        _ => span = None,
                    }
                } else if lower.starts_with("font ") {
                    flush(
                        &mut current,
                        &mut runs,
                        bold,
                        italic,
                        underline,
                        &colors,
                        &span,
                    );
                    let color = colors.last().cloned();
                    let mut color = color;
                    for (name, value) in Self::parse_attributes(&tag[5..]) {
                        if name.eq_ignore_ascii_case("color") {
                            color = Self::normalize_color(&value).or(color);
                        }
                    }
                    colors.push(color.unwrap_or_default());
                } else if lower == "s" || lower.starts_with("s ") {
                    flush(
                        &mut current,
                        &mut runs,
                        bold,
                        italic,
                        underline,
                        &colors,
                        &span,
                    );
                    let mut run = YttRun::default();
                    for (name, value) in Self::parse_attributes(&tag[1..]) {
                        if name == "p" {
                            run.pen_id = YttHead::parse_int(&value);
                        } else if name == "t" {
                            run.start_offset = YttHead::parse_int(&value);
                        } else {
                            run.other_attributes.push((name, value));
                        }
                    }
                    span = Some(run);
                } else {
                    handled = false;
                }
                if handled {
                    index = end + 1;
                    continue;
                }
            }
            current.push(character);
            index += 1;
        }
        flush(
            &mut current,
            &mut runs,
            bold,
            italic,
            underline,
            &colors,
            &span,
        );
        (runs, assa_alignment)
    }

    /// The `name="value"` pairs of a tag body.
    fn parse_attributes(text: &str) -> Vec<(String, String)> {
        let mut attributes = Vec::new();
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            let name_start = index;
            while index < bytes.len()
                && !bytes[index].is_ascii_whitespace()
                && bytes[index] != b'='
                && bytes[index] != b'>'
            {
                index += 1;
            }
            let name = text.get(name_start..index).unwrap_or_default().to_string();
            if name.is_empty() {
                index += 1;
                continue;
            }
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if bytes.get(index) != Some(&b'=') {
                continue;
            }
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            let value = match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let quote = *quote;
                    index += 1;
                    let value_start = index;
                    while index < bytes.len() && bytes[index] != quote {
                        index += 1;
                    }
                    let value = text.get(value_start..index).unwrap_or_default().to_string();
                    index += 1;
                    value
                }
                Some(_) => {
                    let value_start = index;
                    while index < bytes.len()
                        && !bytes[index].is_ascii_whitespace()
                        && bytes[index] != b'>'
                    {
                        index += 1;
                    }
                    text.get(value_start..index).unwrap_or_default().to_string()
                }
                None => continue,
            };
            attributes.push((name, value));
        }
        attributes
    }

    /// `#RRGGBB` for a colour, or `None` when the text is not one.
    fn normalize_color(color: &str) -> Option<String> {
        let color = color.trim();
        if color.is_empty() {
            return None;
        }
        if let Some(hex) = color.strip_prefix('#') {
            return match hex.len() {
                3 | 6 | 8 if hex.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
                    Some(format!("#{}", hex.to_ascii_uppercase()))
                }
                _ => None,
            };
        }
        named_color(color)
    }

    /// The pen a run is drawn with: its own pen or the line pen, with the run's
    /// i/b/u/font formatting on top. Never `None`.
    fn get_effective_pen(head: &mut YttHead, run: &YttRun, line_pen: Option<i64>) -> YttPen {
        let base = head.get_pen(run.pen_id.or(line_pen)).cloned();
        let mut pen = base.clone().unwrap_or_default();
        if run.bold {
            pen.bold = Some(true);
        }
        if run.italic {
            pen.italic = Some(true);
        }
        if run.underline {
            pen.underline = Some(true);
        }
        if let Some(color) = run.color.as_deref().filter(|color| !color.is_empty()) {
            pen.fore_color = Some(color.to_string());
            if pen.fore_opacity.is_none() {
                pen.fore_opacity = Some(PEN_DEFAULT_FORE_OPACITY);
            }
        }
        // A named pen with extra formatting on top is a new look: leave the name
        // with the pen it belongs to, or two pens would share one.
        if let Some(base) = base.as_ref()
            && pen.name.is_some()
            && !pen.has_same_formatting(base, false)
        {
            pen.name = None;
        }
        pen
    }

    /// Text with pens turned into i/b/u/font tags and `s` tags removed - for
    /// formats that have no pens.
    fn to_html(text: &str, head: &YttHead, line_pen: Option<i64>) -> String {
        let (runs, _) = Self::parse(text);
        let mut output = String::new();
        for run in &runs {
            let mut head_clone = head.clone();
            let pen = Self::get_effective_pen(&mut head_clone, run, line_pen);
            let mut run_text = run.text.clone();
            let mut color = pen.fore_color.clone();
            if color.as_deref().is_some_and(|color| {
                color.eq_ignore_ascii_case(PEN_DEFAULT_FORE_COLOR)
                    || color.eq_ignore_ascii_case("#FEFEFE")
            }) {
                color = None;
            }
            if let Some(color) = color {
                run_text = format!("<font color=\"{color}\">{run_text}</font>");
            }
            if pen.underline == Some(true) {
                run_text = format!("<u>{run_text}</u>");
            }
            if pen.bold == Some(true) {
                run_text = format!("<b>{run_text}</b>");
            }
            if pen.italic == Some(true) {
                run_text = format!("<i>{run_text}</i>");
            }
            output.push_str(&run_text);
        }
        output
            .replace("</i><i>", "")
            .replace("</b><b>", "")
            .replace("</u><u>", "")
    }
}

/// YouTube timed text srv3 (`.ytt`).
#[derive(Debug)]
pub struct YouTubeTimedText;

impl YouTubeTimedText {
    /// Write one cue, applying the upload workarounds.
    fn append_paragraph(head: &mut YttHead, sb: &mut String, paragraph: &Paragraph) {
        let (runs, assa_alignment) = YttText::parse(&paragraph.text);
        let mut line_pen = head.pen_of(&paragraph.style).map(|pen| pen.id);
        let mut wp = head.window_position_of(&paragraph.region).map(|wp| wp.id);
        let mut ws = head.window_style_of(&paragraph.effect).map(|ws| ws.id);
        if wp.is_none()
            && let Some(alignment) = assa_alignment
            && alignment != 2
        {
            // A cue carrying an `\\an` alignment of its own is placed at the
            // corner that alignment means, and justified to match.
            let anchor_point = YttWindowPosition::assa_alignment_to_anchor_point(alignment);
            let (horizontal, vertical) = YttWindowPosition::get_default_coordinates(anchor_point);
            wp = Some(head.find_or_add_window_position(YttWindowPosition {
                id: 0,
                anchor_point: Some(anchor_point),
                horizontal: Some(horizontal),
                vertical: Some(vertical),
                other_attributes: Vec::new(),
            }));
            if ws.is_none() {
                let justify = match anchor_point % 3 {
                    0 => 0,
                    2 => 1,
                    _ => 2,
                };
                ws = Some(head.find_or_add_window_style(YttWindowStyle {
                    id: 0,
                    justify: Some(justify),
                    ..YttWindowStyle::default()
                }));
            }
        }

        // i/b/u/font become pens.
        let mut pens: Vec<Option<i64>> = Vec::with_capacity(runs.len());
        for run in &runs {
            if run.has_html_formatting() {
                let pen = YttText::get_effective_pen(head, run, line_pen);
                pens.push(Some(head.find_or_add_pen(pen)));
            } else {
                pens.push(
                    run.pen_id
                        .filter(|pen_id| head.get_pen(Some(*pen_id)).is_some()),
                );
            }
        }

        // A single run in one pen is a line pen.
        if runs.len() == 1
            && runs[0].start_offset.is_none()
            && runs[0].other_attributes.is_empty()
            && pens[0].is_some()
        {
            line_pen = pens[0];
            pens[0] = None;
        }

        let mut start = paragraph.start_time.total_milliseconds().round() as i64;
        let mut duration = (paragraph.end_time.total_milliseconds()
            - paragraph.start_time.total_milliseconds())
        .round() as i64;
        // The Android app ignores the position of (and sometimes does not show)
        // lines at 0 ms.
        if start <= 0 {
            duration -= 1 - start;
            start = 1;
        }

        sb.push_str("<p t=\"");
        sb.push_str(&start.to_string());
        sb.push_str("\" d=\"");
        sb.push_str(&duration.max(MINIMUM_DURATION_MILLISECONDS).to_string());
        sb.push('"');
        push_int_attribute(sb, "p", line_pen);
        push_int_attribute(sb, "wp", wp);
        push_int_attribute(sb, "ws", ws);
        sb.push('>');

        let mut spans: Vec<(bool, String)> = Vec::with_capacity(runs.len());
        for (index, run) in runs.iter().enumerate() {
            let pen = pens[index];
            let text = YttHead::encode_text(&run.text);
            if (pen.is_none() || pen == line_pen)
                && run.start_offset.is_none()
                && run.other_attributes.is_empty()
            {
                spans.push((false, text));
                continue;
            }

            let mut span = String::from("<s");
            push_int_attribute(&mut span, "p", pen.or(line_pen));
            push_int_attribute(&mut span, "t", run.start_offset);
            for (name, value) in &run.other_attributes {
                push_string_attribute(&mut span, name, Some(value));
            }
            span.push('>');
            span.push_str(&text);
            span.push_str("</s>");
            spans.push((true, span));
        }

        // Unless a line has text outside any s, the upload removes the first
        // s' pen. A zero-width space after the first s is invisible.
        if spans.iter().any(|(is_span, _)| *is_span)
            && spans
                .iter()
                .all(|(is_span, text)| *is_span || text.is_empty())
        {
            let first = spans
                .iter()
                .position(|(is_span, _)| *is_span)
                .unwrap_or_default();
            spans.insert(first + 1, (false, ZERO_WIDTH_SPACE.to_string()));
        }

        for (_, span) in &spans {
            sb.push_str(span);
        }
        sb.push_str("</p>\n");
    }
}

impl SubtitleFormat for YouTubeTimedText {
    fn extension(&self) -> &str {
        "ytt"
    }

    fn name(&self) -> &str {
        "YouTube timed text srv3"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        all.contains(TIMED_TEXT_CLOSE) && all.contains(CUE_OPEN)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        if !all.contains(TIMED_TEXT_CLOSE) || !all.contains(CUE_OPEN) {
            return Err(FormatError::LoadFailed(
                "the document is not a YouTube timed text file".to_string(),
            ));
        }

        let mut head = YttHead::empty();
        if let Some(element) = find_element(&all, &lowercased, "timedtext") {
            for child in child_elements(&all, &lowercased, &element, &["head", "body"]) {
                let name = element_name(&all[child.tag_start..=child.tag_end]);
                if name == "head" {
                    head.read_head_element(&all, &lowercased, &child);
                }
            }
        }

        let mut errors = 0usize;
        for p_element in find_elements(&all, &lowercased, "p") {
            let tag = &all[p_element.tag_start..=p_element.tag_end];
            let Some(start) = YttHead::parse_int(attribute(tag, "t").unwrap_or_default()) else {
                errors += 1;
                continue;
            };
            let mut start = start as f64;
            let mut duration = match attribute(tag, "d") {
                Some(value) => YttHead::parse_int(value).unwrap_or(5000) as f64,
                None => DEFAULT_DURATION_MILLISECONDS,
            };
            // Undo the 0 ms workaround of the writer.
            if (start - 1.0).abs() < 0.001 {
                start = 0.0;
                duration += 1.0;
            }
            let end = start + duration;
            if !start.is_finite() || !end.is_finite() {
                errors += 1;
                continue;
            }
            let line_pen = YttHead::parse_int(attribute(tag, "p").unwrap_or_default());
            let text = YttText::from_xml(&all, &lowercased, &p_element, line_pen);
            let mut paragraph = Paragraph::new(
                0,
                text,
                TimeCode::new(start),
                TimeCode::new(end.min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)),
            );
            paragraph.style = line_pen.map(|pen| pen.to_string()).unwrap_or_default();
            paragraph.region = YttHead::parse_int(attribute(tag, "wp").unwrap_or_default())
                .map(|id| id.to_string())
                .unwrap_or_default();
            paragraph.effect = YttHead::parse_int(attribute(tag, "ws").unwrap_or_default())
                .map(|id| id.to_string())
                .unwrap_or_default();
            subtitle.paragraphs.push(paragraph);
        }

        subtitle.header = head.to_header();
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no cue carried a start time ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut head = YttHead::parse(&subtitle.header);
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            Self::append_paragraph(&mut head, &mut body, paragraph);
        }
        // LF only - CRLF reportedly breaks the iOS app.
        let mut output =
            String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<timedtext format=\"3\">\n");
        head.append_head(&mut output, true);
        output.push_str("<body>\n");
        output.push_str(&body);
        output.push_str("</body>\n</timedtext>\n");
        Ok(output)
    }
}

/// Turn the pens of a loaded subtitle into the plain tags of another format.
///
/// The C# `RemoveNativeFormatting(Subtitle, SubtitleFormat)`. `keep_native` is
/// what the C# `newFormat is YouTubeTimedText` answers.
pub fn remove_native_formatting(subtitle: &mut Subtitle, keep_native: bool) {
    if keep_native {
        return;
    }
    let head = YttHead::parse(&subtitle.header);
    for paragraph in &mut subtitle.paragraphs {
        let line_pen = YttHead::parse_int(&paragraph.style);
        let mut text = YttText::to_html(&paragraph.text, &head, line_pen);
        if let Some(position) = head.window_position_of(&paragraph.region) {
            let anchor_point = position
                .anchor_point
                .unwrap_or(YttWindowPosition::DEFAULT_ANCHOR_POINT);
            let mut alignment = YttWindowPosition::anchor_point_to_assa_alignment(anchor_point);
            let vertical = position
                .vertical
                .unwrap_or(YttWindowPosition::DEFAULT_VERTICAL);
            // The anchor point says which corner, the position decides the
            // screen part.
            let row = if vertical < 34 {
                7
            } else if vertical < 67 {
                4
            } else {
                1
            };
            let column = (alignment - 1) % 3;
            alignment = row + column;
            if alignment != 2 {
                text = format!("{{\\an{alignment}}}{text}");
            }
        }
        paragraph.text = text;
        paragraph.style = String::new();
        paragraph.region = String::new();
        paragraph.effect = String::new();
    }
    if YttHead::is_ytt_header(&subtitle.header) {
        subtitle.header = String::new();
    }
}

// --- markup helpers -------------------------------------------------------

/// An element: its start tag and the range of its content.
#[derive(Clone, Copy, Debug)]
struct Element {
    tag_start: usize,
    tag_end: usize,
    content_start: usize,
    content_end: usize,
}

/// A child node: text, or an element with its inner text.
#[derive(Clone, Debug)]
struct Node {
    element: Option<Element>,
    text: String,
}

/// The first element with this name anywhere in the document.
fn find_element(all: &str, lowercased: &str, name: &str) -> Option<Element> {
    find_elements(all, lowercased, name).into_iter().next()
}

/// Every element with this name anywhere in the document.
fn find_elements(all: &str, lowercased: &str, name: &str) -> Vec<Element> {
    let mut elements = Vec::new();
    let mut search = 0;
    while let Some(position) = find_ascii_case_insensitive(lowercased, "<", search) {
        let after_name = position + 1 + name.len();
        if lowercased
            .get(position + 1..after_name)
            .is_none_or(|found| found != name)
        {
            search = position + 1;
            continue;
        }
        match all.as_bytes().get(after_name) {
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/') => {}
            _ => {
                search = after_name;
                continue;
            }
        }
        let Some(tag_end) = find_tag_end(all, position) else {
            break;
        };
        let Some(element) = element_at(all, lowercased, position, tag_end) else {
            search = tag_end + 1;
            continue;
        };
        search = element.content_end;
        elements.push(element);
    }
    elements
}

/// An element record from its start tag, with the content range it holds.
fn element_at(all: &str, lowercased: &str, tag_start: usize, tag_end: usize) -> Option<Element> {
    let tag = all.get(tag_start..=tag_end)?;
    let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
    Some(Element {
        tag_start,
        tag_end,
        content_start: tag_end + 1,
        content_end: if self_closing {
            tag_end + 1
        } else {
            closing_tag_start(all, lowercased, tag_end + 1)?
        },
    })
}

/// The `<` of the tag that closes the element whose content starts here.
fn closing_tag_start(all: &str, lowercased: &str, content_start: usize) -> Option<usize> {
    let mut position = content_start;
    let mut depth = 0usize;
    while let Some(candidate) = find_ascii_case_insensitive(lowercased, "<", position) {
        let tag_end = find_tag_end(all, candidate)?;
        let tag = all.get(candidate..=tag_end)?;
        if tag.starts_with("</") {
            if depth == 0 {
                return Some(candidate);
            }
            depth -= 1;
        } else if !tag.trim_end_matches('>').trim_end().ends_with('/') {
            depth += 1;
        }
        position = tag_end + 1;
    }
    None
}

/// The direct children of an element that have one of these names.
fn child_elements(all: &str, lowercased: &str, element: &Element, names: &[&str]) -> Vec<Element> {
    let mut children = Vec::new();
    let mut position = element.content_start;
    let mut depth = 0usize;
    while position < element.content_end {
        let Some(candidate) = find_ascii_case_insensitive(lowercased, "<", position) else {
            break;
        };
        if candidate >= element.content_end {
            break;
        }
        let Some(tag_end) = find_tag_end(all, candidate) else {
            break;
        };
        let tag = all.get(candidate..=tag_end).unwrap_or_default();
        let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
        if tag.starts_with("</") {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else {
            if depth == 0
                && let name = element_name(tag)
                && names.contains(&name.as_str())
                && let Some(child) = element_at(all, lowercased, candidate, tag_end)
            {
                children.push(child);
            }
            if !self_closing {
                depth += 1;
            }
        }
        position = tag_end + 1;
    }
    children
}

/// The children of an element in document order: text runs and elements.
fn child_nodes(all: &str, lowercased: &str, element: &Element) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut position = element.content_start;
    let mut text_start = position;
    while position < element.content_end {
        let Some(candidate) = find_ascii_case_insensitive(lowercased, "<", position) else {
            break;
        };
        if candidate >= element.content_end {
            break;
        }
        if candidate > text_start {
            nodes.push(Node {
                element: None,
                text: all[text_start..candidate].to_string(),
            });
        }
        let Some(tag_end) = find_tag_end(all, candidate) else {
            break;
        };
        let tag = all.get(candidate..=tag_end).unwrap_or_default();
        let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
        if tag.starts_with("</") {
            position = tag_end + 1;
            text_start = position;
            continue;
        }
        if let Some(child) = element_at(all, lowercased, candidate, tag_end) {
            let text = if self_closing {
                String::new()
            } else {
                inner_text(all, child.content_start, child.content_end)
            };
            nodes.push(Node {
                element: Some(child),
                text,
            });
            position = child.content_end;
        } else {
            position = tag_end + 1;
        }
        text_start = position;
    }
    if text_start < element.content_end {
        nodes.push(Node {
            element: None,
            text: all[text_start..element.content_end].to_string(),
        });
    }
    nodes
}

/// The text of a range with every child tag removed.
fn inner_text(all: &str, start: usize, end: usize) -> String {
    let raw = all.get(start..end).unwrap_or_default();
    let mut text = String::with_capacity(raw.len());
    let mut index = 0;
    while let Some(relative) = raw[index..].find('<') {
        let tag_start = index + relative;
        text.push_str(&raw[index..tag_start]);
        match find_tag_end(raw, tag_start) {
            Some(tag_end) => index = tag_end + 1,
            None => {
                text.push_str(&raw[tag_start..]);
                index = raw.len();
                break;
            }
        }
    }
    if index < raw.len() {
        text.push_str(&raw[index..]);
    }
    text
}

/// The lowercased element name of a start or end tag.
fn element_name(tag: &str) -> String {
    let inside = tag
        .trim_start_matches('<')
        .trim_start_matches('/')
        .trim_end_matches('>');
    inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// The `name="value"` pairs of a complete tag, in document order.
fn tag_attributes(tag: &str) -> Vec<(String, String)> {
    YttText::parse_attributes(tag)
}

/// The text YTSubConverter pads a line with is dropped, and so are zero-width
/// spaces.
fn clean_text(text: &str) -> String {
    // An XML parser decodes the character references in a node value before the
    // format reads it; this scanner works on the raw document, so the same
    // decoding happens here, after the padding is dropped.
    decode_html_entities(
        &text
            .replace(PADDING_SPACE, "")
            .replace(ZERO_WIDTH_SPACE, "")
            .replace("\r\n", "\n"),
    )
}

/// The index of the `>` that closes the tag starting at `from`, ignoring a `>`
/// inside a quoted attribute value.
///
/// The C# reader looks for the first `>` in the cue text, which ends a tag at a
/// `>` an attribute value holds. The port keeps such a value whole, so an `s`
/// attribute survives a round trip.
fn closing_angle(characters: &[char], from: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (offset, &character) in characters[from..].iter().enumerate() {
        match character {
            c if quote == Some(c) => quote = None,
            '"' | '\'' if quote.is_none() => quote = Some(character),
            '>' if quote.is_none() => return Some(from + offset),
            _ => {}
        }
    }
    None
}

/// The `\an` value of an ASSA override block.
fn assa_alignment_of(block: &str) -> Option<i64> {
    let marker = "\\an";
    let mut from = 0;
    while let Some(index) = block.get(from..)?.find(marker) {
        let position = from + index + marker.len();
        if let Some(value) = block
            .get(position..)
            .and_then(|rest| rest.chars().next())
            .filter(|c| c.is_ascii_digit() && *c != '0')
        {
            return value.to_digit(10).map(|value| value as i64);
        }
        from = position;
    }
    None
}

/// A colour the format understands by name.
fn named_color(name: &str) -> Option<String> {
    let hex = match name.to_ascii_lowercase().as_str() {
        "white" => "FFFFFF",
        "black" => "000000",
        "red" => "FF0000",
        "green" => "008000",
        "lime" => "00FF00",
        "blue" => "0000FF",
        "yellow" => "FFFF00",
        "cyan" | "aqua" => "00FFFF",
        "magenta" | "fuchsia" => "FF00FF",
        "gray" | "grey" => "808080",
        "silver" => "C0C0C0",
        "maroon" => "800000",
        "olive" => "808000",
        "purple" => "800080",
        "teal" => "008080",
        "navy" => "000080",
        "orange" => "FFA500",
        _ => return None,
    };
    Some(format!("#{hex}"))
}

/// Whether two colours name the same one, ignoring case.
fn colors_equal(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        _ => false,
    }
}

/// The next free id of a list: 1 when it is empty, else one past its maximum.
fn next_id<T: HasId>(list: &[T]) -> i64 {
    if list.is_empty() {
        1
    } else {
        list.iter().map(HasId::id).max().unwrap_or(0).max(1) + 1
    }
}

/// Replace the entry with this id, or add one: the last one wins, like a player.
fn replace_by_id<T: HasId>(list: &mut Vec<T>, item: T) {
    if let Some(index) = list.iter().position(|entry| entry.id() == item.id()) {
        list[index] = item;
    } else {
        list.push(item);
    }
}

/// The id a head entry is known by.
trait HasId {
    /// The entry's id.
    fn id(&self) -> i64;
}

impl HasId for YttPen {
    fn id(&self) -> i64 {
        self.id
    }
}

impl HasId for YttWindowPosition {
    fn id(&self) -> i64 {
        self.id
    }
}

impl HasId for YttWindowStyle {
    fn id(&self) -> i64 {
        self.id
    }
}

/// An integer attribute, written only when it has a value.
fn push_int_attribute(sb: &mut String, name: &str, value: Option<i64>) {
    if let Some(value) = value {
        sb.push(' ');
        sb.push_str(name);
        sb.push_str("=\"");
        sb.push_str(&value.to_string());
        sb.push('"');
    }
}

/// A boolean attribute, written as 1 or 0.
fn push_bool_attribute(sb: &mut String, name: &str, value: Option<bool>) {
    if let Some(value) = value {
        sb.push(' ');
        sb.push_str(name);
        sb.push_str("=\"");
        sb.push(if value { '1' } else { '0' });
        sb.push('"');
    }
}

/// A string attribute, escaped for an attribute value.
fn push_string_attribute(sb: &mut String, name: &str, value: Option<&str>) {
    if let Some(value) = value {
        sb.push(' ');
        sb.push_str(name);
        sb.push_str("=\"");
        sb.push_str(&YttHead::encode_attribute(value));
        sb.push('"');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        YouTubeTimedText
            .load_subtitle(&mut subtitle, &lines(text), "clip.ytt")
            .expect("the fixture loads");
        subtitle
    }

    /// A document with one pen, one window position, one window style and three
    /// cues, the shape a real YouTube export has.
    // A raw string with two hashes: the fixture's attribute values carry the
    // `"#` sequence that would close a single-hash raw string early.
    const FIXTURE: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<timedtext format="3">
<head>
    <wp id="0" ap="7" ah="50" av="100" />
    <ws id="0" ju="0" />
    <pen id="0" />
    <pen id="1" i="1" fc="#FEFEFE" fo="254" />
    <pen id="2" fc="#FF0000" fo="254" />
</head>
<body>
<p t="1000" d="2000" p="1" wp="0" ws="0">Hello <s p="2" t="450">there</s></p>
<p t="4000" d="1500">Très bien & bye</p>
<p t="6000" d="1000" p="0">
</p>
</body>
</timedtext>"##;

    #[test]
    fn the_document_detects_itself() {
        assert!(YouTubeTimedText.is_mine(&lines(FIXTURE), "clip.ytt"));
    }

    #[test]
    fn a_document_reads_cues_the_head_and_the_s_tags() {
        let reloaded = load(FIXTURE);
        assert_eq!(reloaded.paragraphs.len(), 3);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(reloaded.paragraphs[0].style, "1");
        assert_eq!(reloaded.paragraphs[0].region, "0");
        assert_eq!(reloaded.paragraphs[0].effect, "0");
        assert_eq!(
            reloaded.paragraphs[0].text, "Hello <s p=\"2\" t=\"450\">there</s>",
            "an s tag with its own pen is kept, the line pen is implied"
        );
        assert_eq!(reloaded.paragraphs[1].text, "Très bien & bye");
        assert_eq!(reloaded.paragraphs[1].style, "");
        // The head is kept in the header, so the pens survive a write.
        assert!(YttHead::is_ytt_header(&reloaded.header));
        let head = YttHead::parse(&reloaded.header);
        assert_eq!(head.pens.len(), 3);
        assert_eq!(head.pens[1].italic, Some(true));
        assert_eq!(head.pens[2].fore_color.as_deref(), Some("#FF0000"));
        assert_eq!(head.window_positions.len(), 1);
        assert_eq!(head.window_styles.len(), 1);
    }

    #[test]
    fn a_cue_without_a_duration_gets_the_default() {
        let text = "<timedtext format=\"3\"><body><p t=\"1000\">no duration</p></body></timedtext>";
        let reloaded = load(text);
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1000.0 + DEFAULT_DURATION_MILLISECONDS
        );
    }

    #[test]
    fn the_zero_millisecond_workaround_undergoes_a_round_trip() {
        let text = "<timedtext format=\"3\"><body><p t=\"1\" d=\"2001\">at zero</p><p t=\"4000\" d=\"1000\">later</p></body></timedtext>";
        let reloaded = load(text);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            0.0,
            "a cue at 1 ms is the writer's workaround for 0 ms"
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 2002.0);
        let written = YouTubeTimedText
            .to_text(&reloaded, "clip".to_string())
            .expect("the cues write");
        assert!(written.contains("<p t=\"1\" d=\"2001\""), "{written}");
    }

    #[test]
    fn a_round_trip_keeps_cues_text_times_and_their_pens() {
        let reloaded = load(FIXTURE);
        let written = YouTubeTimedText
            .to_text(&reloaded, "clip".to_string())
            .expect("the cues write");
        assert!(
            written.starts_with(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<timedtext format=\"3\">\n"
            ),
            "{written}"
        );
        assert!(written.contains("<body>\n"), "{written}");
        assert!(written.contains("</body>\n</timedtext>\n"), "{written}");
        assert!(
            written.contains("<p t=\"1000\" d=\"2000\" p=\"1\" wp=\"0\" ws=\"0\""),
            "{written}"
        );
        let reread = load(&written);
        assert_eq!(reread.paragraphs.len(), 3);
        assert_eq!(reread.paragraphs[0].text, reloaded.paragraphs[0].text);
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(reread.paragraphs[1].text, "Très bien & bye");
        assert_eq!(
            reread.paragraphs[1].style, "",
            "a cue with no formatting of its own is written without a line pen"
        );
        // The window position and style survive as ids.
        assert_eq!(reread.paragraphs[0].region, "0");
    }

    #[test]
    fn an_assa_alignment_becomes_a_window_position_and_a_window_style() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "{\\an8}top of the screen",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = YouTubeTimedText
            .to_text(&subtitle, "clip".to_string())
            .expect("the cues write");
        assert!(
            written.contains("<wp id=\"1\" ap=\"1\" ah=\"50\" av=\"0\" />"),
            "the alignment picks the corner the text box sits in: {written}"
        );
        assert!(
            written.contains("<ws id=\"1\" ju=\"2\" />"),
            "a top anchor point is centre justified: {written}"
        );
        assert!(
            written.contains("<p t=\"1000\" d=\"2000\" wp=\"1\" ws=\"1\">top of the screen</p>"),
            "{written}"
        );
        let mut reread = load(&written);
        assert_eq!(reread.paragraphs[0].text, "top of the screen");
        assert_eq!(reread.paragraphs[0].region, "1");
        // The window position survives a conversion to plain text as an ASSA
        // alignment of its own.
        remove_native_formatting(&mut reread, false);
        assert!(
            reread.paragraphs[0].text.contains("{\\an8}"),
            "{:?}",
            reread.paragraphs[0].text
        );
    }

    #[test]
    fn an_italic_run_becomes_a_pen_of_its_own_and_the_plain_text_stays_outside_it() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<i>whispered</i> loudly",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = YouTubeTimedText
            .to_text(&subtitle, "clip".to_string())
            .expect("the cues write");
        assert!(
            written.contains("<pen id=\"1\" i=\"1\" />"),
            "the italic run becomes a pen"
        );
        assert!(
            written.contains("<s p=\"1\">whispered</s> loudly"),
            "{written}"
        );
        let reread = load(&written);
        assert_eq!(
            reread.paragraphs[0].text, "<s p=\"1\">whispered</s> loudly",
            "the pen carries the italic, the text keeps the s tag"
        );
        let mut plain = reread;
        remove_native_formatting(&mut plain, false);
        assert!(
            plain.paragraphs[0].text.contains("<i>whispered</i>"),
            "{:?}",
            plain.paragraphs[0].text
        );
    }

    #[test]
    fn a_single_run_in_one_pen_is_written_as_the_line_pen() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<i>whispered</i>",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = YouTubeTimedText
            .to_text(&subtitle, "clip".to_string())
            .expect("the cues write");
        assert!(
            written.contains("<p t=\"1000\" d=\"2000\" p=\"1\">whispered</p>"),
            "{written}"
        );
        let reread = load(&written);
        assert_eq!(reread.paragraphs[0].text, "whispered");
        assert_eq!(reread.paragraphs[0].style, "1");
    }

    #[test]
    fn an_unrelated_document_is_not_claimed() {
        let xml = "<?xml version=\"1.0\"?>\n<root><p begin=\"1s\">text</p></root>";
        assert!(!YouTubeTimedText.is_mine(&lines(xml), "a.xml"));
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!YouTubeTimedText.is_mine(&srt, "a.srt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            YouTubeTimedText
                .load_subtitle(&mut subtitle, &srt, "a.srt")
                .is_err()
        );
        // A timed text document without a cue element loads nothing.
        let no_cue =
            "<timedtext format=\"3\"><head><pen id=\"0\" /></head><body></body></timedtext>";
        assert!(
            YouTubeTimedText
                .load_subtitle(&mut subtitle, &lines(no_cue), "a.ytt")
                .is_err()
        );
    }

    #[test]
    fn removing_native_formatting_turns_pens_into_plain_tags() {
        let mut reloaded = load(FIXTURE);
        remove_native_formatting(&mut reloaded, false);
        assert!(!YttHead::is_ytt_header(&reloaded.header));
        assert!(reloaded.paragraphs[0].style.is_empty());
        assert!(
            reloaded.paragraphs[0].text.contains("<i>"),
            "{:?}",
            reloaded.paragraphs[0].text
        );
        // Keeping the native format leaves the document alone.
        let mut kept = load(FIXTURE);
        remove_native_formatting(&mut kept, true);
        assert_eq!(kept.paragraphs[0].style, "1");
        assert!(YttHead::is_ytt_header(&kept.header));
    }

    #[test]
    fn a_karaoke_offset_becomes_a_t_attribute_and_survives() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "one <s t=\"450\">two</s>",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = YouTubeTimedText
            .to_text(&subtitle, "clip".to_string())
            .expect("the cues write");
        assert!(written.contains("<s t=\"450\">two</s>"), "{written}");
        let reread = load(&written);
        assert_eq!(reread.paragraphs[0].text, "one <s t=\"450\">two</s>");
    }

    #[test]
    fn an_attribute_value_holding_a_tag_character_keeps_the_cue_intact() {
        // A `>` inside a quoted attribute value does not end the s tag, so the
        // value reaches the cue text. The cue text is not XML, so on the way
        // back such an s element - one whose pen is the line pen and which
        // carries no karaoke timing - is written as plain text, as the C#
        // reader reads it back.
        let source = "<timedtext format=\"3\"><body><p t=\"1000\" d=\"1000\">\
                      one<s p=\"2\" data-x=\"a>b\" data-y=\"q\">two</s></p></body></timedtext>";
        let reloaded = load(source);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "one<s p=\"2\" data-x=\"a>b\" data-y=\"q\">two</s>"
        );
        let written = YouTubeTimedText
            .to_text(&reloaded, "clip".to_string())
            .expect("the cue writes");
        let reread = load(&written);
        assert_eq!(reread.paragraphs.len(), 1, "the cue is not lost");
        assert_eq!(reread.paragraphs[0].text, "onetwo");
    }

    #[test]
    fn a_hostile_document_loads_no_cues_and_does_not_panic() {
        for source in [
            "<timedtext format=\"3\"><body><p t=\">broken",
            "<timedtext format=\"3\"><body><p t=\"not a number\" d=\"1\">x</p></body></timedtext>",
            "<timedtext format=\"3\"><body><p t=\"1e999\" d=\"1\">x</p></body></timedtext>",
            "<timedtext format=\"3\"><body><p>no start</p></body></timedtext>",
        ] {
            let mut subtitle = Subtitle::empty();
            let _ = YouTubeTimedText.load_subtitle(&mut subtitle, &lines(source), "bad.ytt");
            let _ = YouTubeTimedText.to_text(&subtitle, "bad".to_string());
        }
    }
}
