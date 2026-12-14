//! EBU-TT-D (EBU Tech 3380) reader/writer.
//!
//! EBU-TT-D is the TTML distribution profile used by European broadcasters and
//! HbbTV. It is a media-timebase document: cues are `<p>` elements with
//! `begin`/`end`, all visible characters live in `<span>` elements, lines are
//! broken with `<br/>`, and styling is carried by referential styles on the
//! spans.
//!
//! The reader handles the shape broadcasters exchange: prefixed or unprefixed
//! TTML elements, clock and offset times, nested spans, `xml:lang` inheritance,
//! referential and inline italic/bold/colour, and top/bottom regions. It emits
//! the same `<i>`, `<b>` and `<font color="...">` tags the rest of the editor
//! uses.
//!
//! Deliberate limits, so support is not overstated:
//!
//! - background colour, font family/size, line padding, positioning percentages
//!   and animation are not interpreted; they survive as document styles only
//!   when this writer produced them;
//! - `<tt>` can carry a prefixed namespace, but the reader does not validate
//!   namespace declarations or resolve external entities — the markup is
//!   scanned, never expanded;
//! - unstyled text is written inside a `textStyle` span, while white text and
//!   unknown colours lose an explicit colour tag, as in the C# implementation.
//!
//! The C# reference is `EbuTtD.cs`.

use std::collections::{HashMap, HashSet};

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The namespace that identifies TTML.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The ceiling every parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// The eight teletext colours, at the RGB corners rather than the CSS palette.
const TELETEXT_COLORS: [(&str, u8, u8, u8); 8] = [
    ("black", 0, 0, 0),
    ("red", 255, 0, 0),
    ("green", 0, 255, 0),
    ("yellow", 255, 255, 0),
    ("blue", 0, 0, 255),
    ("magenta", 255, 0, 255),
    ("cyan", 0, 255, 255),
    ("white", 255, 255, 255),
];

/// EBU-TT-D.
#[derive(Debug)]
pub struct EbuTtD;

/// One scanned tag. Offsets bound the `<...>` slice in the document.
struct Tag {
    start: usize,
    end: usize,
    closing: bool,
    local: String,
}

/// The attributes a `<p>` element contributes to its text runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RunStyle {
    italic: bool,
    bold: bool,
    color: Option<String>,
}

/// One text run, or a line break, before tags are rebuilt around it.
struct Run {
    text: String,
    style: RunStyle,
    line_break: bool,
}

/// The styles a document declares.
#[derive(Default)]
struct Styles {
    italic: HashSet<String>,
    bold: HashSet<String>,
    /// `None` means the style explicitly resets the colour to white.
    colors: HashMap<String, Option<String>>,
}

/// One styled segment of a cue line, before serialization.
#[derive(Clone, Debug, Default)]
struct Segment {
    text: String,
    italic: bool,
    bold: bool,
    color: Option<String>,
}

/// Tag state while splitting a cue line into styled segments.
#[derive(Default)]
struct TagState {
    italic: usize,
    bold: usize,
    /// One entry per open `<font>`; `None` is a font tag without a colour.
    colors: Vec<Option<String>>,
}

impl TagState {
    fn current_color(&self) -> Option<String> {
        self.colors.iter().rev().flatten().next().cloned()
    }
}

/// Colour styles collected while writing, in first-use order.
#[derive(Default)]
struct ColorStyles {
    ordered: Vec<(String, String)>,
    seen: HashSet<String>,
}

impl ColorStyles {
    fn get(&mut self, value: &str) -> Option<String> {
        let (red, green, blue) = parse_color(value)?;
        if (red, green, blue) == (255, 255, 255) {
            return None;
        }
        let (id, color) = TELETEXT_COLORS
            .iter()
            .find(|(_, r, g, b)| (*r, *g, *b) == (red, green, blue))
            .map(|(name, _, _, _)| {
                let mut id = String::from("color");
                let mut chars = name.chars();
                if let Some(first) = chars.next() {
                    id.extend(first.to_uppercase());
                    id.push_str(chars.as_str());
                }
                (id, format!("#{red:02x}{green:02x}{blue:02x}"))
            })
            .unwrap_or_else(|| {
                (
                    format!("color{red:02X}{green:02X}{blue:02X}"),
                    format!("#{red:02x}{green:02x}{blue:02x}"),
                )
            });
        if self.seen.insert(id.clone()) {
            self.ordered.push((id.clone(), color));
        }
        Some(id)
    }
}

impl EbuTtD {
    /// True when the document carries EBU-TT-D markers and no Part 1 marker.
    ///
    /// The marker selection matches the C# `EbuTtD.IsMine`: the distribution
    /// URN or line padding is enough, while the style URN only identifies the
    /// profile together with the media timebase. A bare metadata URN also
    /// appears in EBU-TT Part 1, so it is not enough on its own.
    fn is_ebu_ttd(all: &str) -> bool {
        let lower = all.to_ascii_lowercase();
        if !lower.contains(TTML_NAMESPACE) {
            return false;
        }
        if lower.contains("documentebuttversion") {
            return false; // EBU-TT Part 1, not the distribution profile.
        }
        let distribution = lower.contains("urn:ebu:tt:distribution");
        let line_padding = lower.contains("ebutts:linepadding");
        let style_urn = lower.contains("urn:ebu:tt:style");
        let media_timebase =
            lower.contains("ttp:timebase=\"media\"") || lower.contains("ttp:timebase='media'");
        if !(distribution || line_padding || (style_urn && media_timebase)) {
            return false;
        }
        // Netflix IMSC 1.1 Japanese documents also use the EBU style namespace,
        // but their ruby and bouten styling never occurs in EBU-TT-D.
        let japanese = lower.contains("lang=\"ja\"") || lower.contains("lang='ja'");
        let japanese_styling = lower.contains("bouten-")
            || lower.contains("tts:ruby=")
            || lower.contains("tts:rubyreserve=");
        !(japanese && japanese_styling)
    }

    /// Whether the file name has one of the profile's extensions.
    fn has_profile_extension(file_name: &str) -> bool {
        let name = file_name.to_ascii_lowercase();
        name.ends_with(".xml") || name.ends_with(".ttml") || name.ends_with(".dfxp")
    }

    /// The language declared on the root `<tt>` element.
    fn root_language(all: &str) -> &str {
        let mut search = 0;
        while let Some(tag) = next_tag(all, search) {
            if !tag.closing && tag.local == "tt" {
                let tag_text = &all[tag.start..=tag.end];
                return attribute(tag_text, "xml:lang")
                    .or_else(|| attribute(tag_text, "lang"))
                    .unwrap_or("");
            }
            search = tag.end + 1;
        }
        ""
    }

    /// All `<style>` declarations with the attributes this profile uses.
    fn read_styles(all: &str) -> Styles {
        let mut styles = Styles::default();
        for (start, end) in start_tags(all, "style") {
            let tag = &all[start..=end];
            let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
                continue;
            };
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            let italic = attribute(tag, "tts:fontStyle")
                .or_else(|| attribute(tag, "fontStyle"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("italic"));
            let bold = attribute(tag, "tts:fontWeight")
                .or_else(|| attribute(tag, "fontWeight"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("bold"));
            if italic {
                styles.italic.insert(id.to_string());
            }
            if bold {
                styles.bold.insert(id.to_string());
            }
            if let Some(color) = attribute(tag, "tts:color").or_else(|| attribute(tag, "color")) {
                styles.colors.insert(id.to_string(), font_color_tag(color));
            }
        }
        styles
    }

    /// The ids of regions aligned at the top of the screen.
    fn top_regions(all: &str) -> HashSet<String> {
        let mut regions = HashSet::new();
        for (start, end) in start_tags(all, "region") {
            let tag = &all[start..=end];
            let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) else {
                continue;
            };
            let before = attribute(tag, "tts:displayAlign")
                .or_else(|| attribute(tag, "displayAlign"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("before"));
            if before {
                regions.insert(id.trim().to_string());
            }
        }
        regions
    }

    /// The `<p>` elements: tag bounds and the content between them.
    fn paragraphs(all: &str) -> Vec<(usize, usize, usize, usize)> {
        let mut result = Vec::new();
        for (start, end) in start_tags(all, "p") {
            let tag = &all[start..=end];
            let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
            if self_closing {
                result.push((start, end, end + 1, end + 1));
                continue;
            }
            let mut content_end = all.len();
            let mut search = end + 1;
            while let Some(tag) = next_tag(all, search) {
                if tag.closing && tag.local == "p" {
                    content_end = tag.start;
                    break;
                }
                search = tag.end + 1;
            }
            result.push((start, end, end + 1, content_end));
        }
        result
    }

    /// Apply a run of span attributes on top of the inherited style.
    fn apply_span_style(tag: &str, style: &mut RunStyle, styles: &Styles) {
        if let Some(references) = attribute(tag, "style") {
            for reference in references.split_whitespace() {
                if styles.italic.contains(reference) {
                    style.italic = true;
                }
                if styles.bold.contains(reference) {
                    style.bold = true;
                }
                if let Some(color) = styles.colors.get(reference) {
                    style.color = color.clone();
                }
            }
        }
        if attribute(tag, "tts:fontStyle")
            .or_else(|| attribute(tag, "fontStyle"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("italic"))
        {
            style.italic = true;
        }
        if attribute(tag, "tts:fontWeight")
            .or_else(|| attribute(tag, "fontWeight"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("bold"))
        {
            style.bold = true;
        }
        if let Some(color) = attribute(tag, "tts:color").or_else(|| attribute(tag, "color")) {
            style.color = font_color_tag(color);
        }
    }

    /// Read one `<p>` content range into editable tags.
    fn read_paragraph(content: &str, styles: &Styles, inherited: &RunStyle) -> String {
        let mut runs = Vec::new();
        let mut stack = vec![inherited.clone()];
        let mut buffer = String::new();
        let mut position = 0usize;

        while position < content.len() {
            let Some(tag) = next_tag(content, position) else {
                buffer.push_str(&decode_html_entities(&content[position..]));
                break;
            };
            if tag.start > position {
                buffer.push_str(&decode_html_entities(&content[position..tag.start]));
            }
            let style = stack.last().cloned().unwrap_or_default();
            match (tag.closing, tag.local.as_str()) {
                (false, "br") => {
                    push_text(&mut runs, &mut buffer, &style);
                    runs.push(Run {
                        text: String::new(),
                        style: style.clone(),
                        line_break: true,
                    });
                }
                (false, "span") => {
                    push_text(&mut runs, &mut buffer, &style);
                    let mut child = style;
                    Self::apply_span_style(&content[tag.start..=tag.end], &mut child, styles);
                    stack.push(child);
                }
                (true, "span") => {
                    push_text(&mut runs, &mut buffer, &style);
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                _ => {}
            }
            position = tag.end + 1;
        }

        let style = stack.last().cloned().unwrap_or_default();
        push_text(&mut runs, &mut buffer, &style);
        build_text(&runs)
    }

    /// Parse a cue's begin and optional end from its `<p>` tag.
    fn times(tag: &str, frame_rate: f64) -> Option<(f64, Option<f64>)> {
        let begin =
            attribute(tag, "begin").and_then(|value| Ttml::parse_time(value, frame_rate))?;
        let end = attribute(tag, "end")
            .and_then(|value| Ttml::parse_time(value, frame_rate))
            .filter(|end| *end > begin)
            .or_else(|| {
                attribute(tag, "dur")
                    .and_then(|value| Ttml::parse_time(value, frame_rate))
                    .filter(|duration| *duration > 0.0)
                    .map(|duration| begin + duration)
            });
        Some((begin, end))
    }

    /// Split a cue line into italic/bold/colour segments.
    fn styled_segments(text: &str, state: &mut TagState) -> Vec<Segment> {
        let mut segments = Vec::new();
        let mut buffer = String::new();
        let mut position = 0usize;

        while position < text.len() {
            let Some(tag) = next_tag(text, position) else {
                // The common tail append below consumes the remaining text
                // exactly once, including an unterminated '<'.
                break;
            };
            if tag.start > position {
                buffer.push_str(&text[position..tag.start]);
            }
            let inside = text[tag.start + 1..tag.end].trim().to_ascii_lowercase();
            match inside.as_str() {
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
                "u" | "/u" => {
                    // Underline has no EBU-TT-D span mapping here; keep the text.
                }
                _ if inside.starts_with("font") => {
                    push_segment(&mut segments, &mut buffer, state);
                    let color = attribute(&text[tag.start..=tag.end], "color")
                        .map(|value| value.trim().to_string());
                    state.colors.push(color.filter(|value| !value.is_empty()));
                }
                "/font" => {
                    push_segment(&mut segments, &mut buffer, state);
                    state.colors.pop();
                }
                _ => buffer.push_str(&text[tag.start..=tag.end]),
            }
            position = tag.end + 1;
        }

        buffer.push_str(&text[position..]);
        push_segment(&mut segments, &mut buffer, state);
        segments
    }

    /// Serialize one cue, collecting the colour styles it needs.
    fn paragraph_markup(paragraph: &Paragraph, number: usize, colors: &mut ColorStyles) -> String {
        let mut text = paragraph.text.replace("\r\n", "\n").replace('\r', "\n");
        let mut region = "bottom";
        for prefix in ["{\\an7}", "{\\an8}", "{\\an9}"] {
            if let Some(rest) = text.strip_prefix(prefix) {
                region = "top";
                text = rest.trim_start().to_string();
                break;
            }
        }
        if paragraph.region.eq_ignore_ascii_case("top") {
            region = "top";
        }

        let mut state = TagState::default();
        let mut spans = Vec::new();
        for (index, line) in text.lines().enumerate() {
            if index > 0 {
                spans.push("<br/>".to_string());
            }
            for segment in Self::styled_segments(line, &mut state) {
                if segment.text.is_empty() {
                    continue;
                }
                let mut styles = vec!["textStyle".to_string()];
                if segment.italic {
                    styles.push("italicStyle".to_string());
                }
                if segment.bold {
                    styles.push("boldStyle".to_string());
                }
                if let Some(color) = segment.color.as_deref()
                    && let Some(id) = colors.get(color)
                {
                    styles.push(id);
                }
                spans.push(format!(
                    "<span style=\"{}\">{}</span>",
                    styles.join(" "),
                    escape_text(&segment.text)
                ));
            }
        }
        if spans.is_empty() {
            spans.push("<span style=\"textStyle\"></span>".to_string());
        }

        format!(
            "      <p xml:id=\"sub{number}\" begin=\"{}\" end=\"{}\" region=\"{region}\">{}</p>\n",
            Ttml::format_time(&paragraph.start_time),
            Ttml::format_time(&paragraph.end_time),
            spans.join("")
        )
    }

    /// The `<style>` elements for the colours this document uses.
    fn color_style_markup(colors: &ColorStyles) -> String {
        let mut markup = String::new();
        for (id, color) in &colors.ordered {
            markup.push_str("      <style xml:id=\"");
            markup.push_str(id);
            markup.push_str("\" tts:color=\"");
            markup.push_str(color);
            markup.push_str("\"/>\n");
        }
        markup
    }
}

/// Find the next complete tag at or after `from`.
fn next_tag(text: &str, from: usize) -> Option<Tag> {
    let relative = text[from..].find('<')?;
    let start = from + relative;
    let end = find_tag_end(text, start)?;
    let inside = text[start + 1..end].trim_start();
    let closing = inside.starts_with('/');
    let body = inside.strip_prefix('/').unwrap_or(inside);
    let name = body
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("");
    let local = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
    Some(Tag {
        start,
        end,
        closing,
        local,
    })
}

/// Offsets of every opening tag whose local name is `local`.
fn start_tags(text: &str, local: &str) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    let mut search = 0;
    while let Some(tag) = next_tag(text, search) {
        if !tag.closing && tag.local == local {
            result.push((tag.start, tag.end));
        }
        search = tag.end + 1;
    }
    result
}

/// Append buffered text with the current style.
fn push_text(runs: &mut Vec<Run>, buffer: &mut String, style: &RunStyle) {
    // With PreserveWhitespace the C# reader counts mixed-content
    // SignificantWhitespace as a single space, while layout-only Whitespace
    // (the newline and indentation between child elements) is not text. The
    // line-based scanner has no node types, so a whitespace-only run that
    // contains a newline is layout and a same-line run is a real separator.
    // That keeps `<span>Hello</span> <span>world</span>` from becoming
    // `Helloworld` without turning indentation into blank cue lines.
    if buffer.trim().is_empty() {
        let separator = !buffer.is_empty() && !buffer.contains('\n') && !buffer.contains('\r');
        buffer.clear();
        if separator {
            runs.push(Run {
                text: " ".to_string(),
                style: style.clone(),
                line_break: false,
            });
        }
        return;
    }
    runs.push(Run {
        text: std::mem::take(buffer),
        style: style.clone(),
        line_break: false,
    });
}

/// Append buffered text with the current tag state.
fn push_segment(segments: &mut Vec<Segment>, buffer: &mut String, state: &TagState) {
    if !buffer.is_empty() {
        segments.push(Segment {
            text: std::mem::take(buffer),
            italic: state.italic > 0,
            bold: state.bold > 0,
            color: state.current_color(),
        });
    }
}

/// Rebuild editable tags around the runs, nesting font > i > b.
fn build_text(runs: &[Run]) -> String {
    let mut output = String::new();
    let mut pending = String::new();
    let mut open_font: Option<String> = None;
    let mut italic_open = false;
    let mut bold_open = false;

    for run in runs {
        if run.line_break {
            pending.push('\n');
            continue;
        }
        if run.text.trim().is_empty() {
            pending.push_str(&run.text);
            continue;
        }

        let font_change = open_font.as_deref() != run.style.color.as_deref();
        let italic_change = italic_open != run.style.italic;
        let bold_change = bold_open != run.style.bold;

        if bold_open && (bold_change || italic_change || font_change) {
            output.push_str("</b>");
            bold_open = false;
        }
        if italic_open && (italic_change || font_change) {
            output.push_str("</i>");
            italic_open = false;
        }
        if open_font.is_some() && font_change {
            output.push_str("</font>");
            open_font = None;
        }

        output.push_str(&pending);
        pending.clear();

        if let Some(color) = run.style.color.as_deref()
            && open_font.is_none()
        {
            output.push_str("<font color=\"");
            output.push_str(color);
            output.push_str("\">");
            open_font = Some(color.to_string());
        }
        if run.style.italic && !italic_open {
            output.push_str("<i>");
            italic_open = true;
        }
        if run.style.bold && !bold_open {
            output.push_str("<b>");
            bold_open = true;
        }
        output.push_str(&run.text);
    }

    if bold_open {
        output.push_str("</b>");
    }
    if italic_open {
        output.push_str("</i>");
    }
    if open_font.is_some() {
        output.push_str("</font>");
    }
    output.push_str(&pending);
    normalize_text(&output)
}

/// Collapse layout whitespace the way the C# reader does.
fn normalize_text(text: &str) -> String {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    while text.contains("  ") {
        text = text.replace("  ", " ");
    }
    text.lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Map a TTML colour value to the editor's `<font color>` value.
///
/// White is the profile default and returns `None`; teletext corners keep their
/// names; every other colour becomes lowercase `#rrggbb`.
fn font_color_tag(value: &str) -> Option<String> {
    let (red, green, blue) = parse_color(value)?;
    if (red, green, blue) == (255, 255, 255) {
        return None;
    }
    for (name, r, g, b) in TELETEXT_COLORS {
        if (r, g, b) == (red, green, blue) {
            return Some(name.to_string());
        }
    }
    Some(format!("#{red:02x}{green:02x}{blue:02x}"))
}

/// Parse a teletext colour name, `#rgb`, `#rrggbb` or `#rrggbbaa`.
fn parse_color(value: &str) -> Option<(u8, u8, u8)> {
    let value = value.trim();
    for (name, red, green, blue) in TELETEXT_COLORS {
        if value.eq_ignore_ascii_case(name) {
            return Some((red, green, blue));
        }
    }
    let hex = value.strip_prefix('#')?;
    // `get` keeps a multi-byte colour value from splitting a char boundary and
    // panicking; a value that is not ASCII hex digits simply fails to parse.
    let component = |start: usize| {
        let pair = hex.get(start..start + 2)?;
        u8::from_str_radix(pair, 16).ok()
    };
    match hex.len() {
        3 => {
            let expand = |index: usize| {
                let digit = hex.as_bytes().get(index).copied()?;
                let value = (digit as char).to_digit(16)? as u8;
                Some(value * 17)
            };
            Some((expand(0)?, expand(1)?, expand(2)?))
        }
        6 | 8 => Some((component(0)?, component(2)?, component(4)?)),
        _ => None,
    }
}

/// Escape text for an XML text node.
fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl SubtitleFormat for EbuTtD {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "EBU-TT-D"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !Self::has_profile_extension(file_name) {
            return false;
        }
        let all = lines.join("\n");
        if !Self::is_ebu_ttd(&all) {
            return false;
        }
        let frame_rate = Ttml::frame_rate(&all, &all.to_ascii_lowercase());
        Self::paragraphs(&all)
            .iter()
            .any(|(start, end, _, _)| Self::times(&all[*start..=*end], frame_rate).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        if !all.to_ascii_lowercase().contains(TTML_NAMESPACE) {
            return Err(FormatError::LoadFailed(
                "the document is not in the TTML namespace".to_string(),
            ));
        }
        if !Self::is_ebu_ttd(&all) {
            return Err(FormatError::LoadFailed(
                "the document is not EBU-TT-D".to_string(),
            ));
        }

        let lower = all.to_ascii_lowercase();
        let frame_rate = Ttml::frame_rate(&all, &lower);
        let styles = Self::read_styles(&all);
        let top_regions = Self::top_regions(&all);
        let document_language = Self::root_language(&all).to_string();
        subtitle.paragraphs.clear();

        let mut errors = 0usize;
        for (start, end, content_start, content_end) in Self::paragraphs(&all) {
            let tag = &all[start..=end];
            let Some((begin, end_time)) = Self::times(tag, frame_rate) else {
                errors += 1;
                continue;
            };
            let content = &all[content_start..content_end.min(all.len())];
            let text = Self::read_paragraph(content, &styles, &RunStyle::default());
            if text.is_empty() {
                continue;
            }
            let end_time = end_time
                .unwrap_or_else(|| begin + optimal_display_milliseconds(&text, 14.7))
                .min(MAX_TOTAL_MILLIS)
                .max((begin + 1.0).min(MAX_TOTAL_MILLIS));
            let mut text = text;
            if attribute(tag, "region").is_some_and(|region| top_regions.contains(region.trim())) {
                text.insert_str(0, "{\\an8}");
            }
            let mut paragraph =
                Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end_time));
            paragraph.language = attribute(tag, "xml:lang")
                .or_else(|| attribute(tag, "lang"))
                .unwrap_or(&document_language)
                .to_string();
            paragraph.region = attribute(tag, "region").unwrap_or("").to_string();
            paragraph.style = attribute(tag, "style").unwrap_or("").to_string();
            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no EBU-TT-D <p> carried a begin/end time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let language = Ttml::document_language(subtitle);
        let mut colors = ColorStyles::default();
        let mut body = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if paragraph.text.trim().is_empty() {
                continue;
            }
            let number = index + 1;
            body.push_str(&Self::paragraph_markup(paragraph, number, &mut colors));
        }
        if body.is_empty() {
            body.push_str("      <p xml:id=\"sub1\" begin=\"00:00:00.000\" end=\"00:00:01.000\" region=\"bottom\"><span style=\"textStyle\"></span></p>\n");
        }

        let output = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <tt xmlns=\"http://www.w3.org/ns/ttml\" \
             xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" \
             xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" \
             xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" \
             xmlns:ebuttdt=\"urn:ebu:tt:datatypes\" \
             xmlns:ebutts=\"urn:ebu:tt:style\" \
             xmlns:ebuttm=\"urn:ebu:tt:metadata\" \
             ttp:timeBase=\"media\" ttp:cellResolution=\"32 15\" xml:lang=\"{language}\">\n\
             \x20 <head>\n\
             \x20   <metadata>\n\
             \x20     <ebuttm:documentMetadata>\n\
             \x20       <ebuttm:conformsToStandard>urn:ebu:tt:distribution:2018-04</ebuttm:conformsToStandard>\n\
             \x20     </ebuttm:documentMetadata>\n\
             \x20   </metadata>\n\
             \x20   <styling>\n\
             \x20     <style xml:id=\"defaultStyle\" tts:fontFamily=\"sansSerif\" tts:fontSize=\"100%\" tts:lineHeight=\"125%\" tts:textAlign=\"center\" tts:color=\"#ffffff\" tts:backgroundColor=\"transparent\" tts:fontStyle=\"normal\" tts:fontWeight=\"normal\"/>\n\
             \x20     <style xml:id=\"textStyle\" tts:color=\"#ffffff\" tts:backgroundColor=\"#000000c2\" ebutts:linePadding=\"0.5c\"/>\n\
             \x20     <style xml:id=\"italicStyle\" tts:fontStyle=\"italic\"/>\n\
             \x20     <style xml:id=\"boldStyle\" tts:fontWeight=\"bold\"/>\n\
             {colors}\
             \x20   </styling>\n\
             \x20   <layout>\n\
             \x20     <region xml:id=\"bottom\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" tts:displayAlign=\"after\" tts:overflow=\"visible\"/>\n\
             \x20     <region xml:id=\"top\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" tts:displayAlign=\"before\" tts:overflow=\"visible\"/>\n\
             \x20   </layout>\n\
             \x20 </head>\n\
             \x20 <body style=\"defaultStyle\">\n\
             \x20   <div>\n\
             {body}\
             \x20   </div>\n\
             \x20 </body>\n\
             </tt>\n",
            colors = Self::color_style_markup(&colors),
        );
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<tt:tt xmlns:tt="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling"
       xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:ebuttm="urn:ebu:tt:metadata"
       xmlns:ebutts="urn:ebu:tt:style" ttp:timeBase="media" ttp:cellResolution="32 15" xml:lang="de">
  <tt:head>
    <tt:metadata>
      <ebuttm:documentMetadata>
        <ebuttm:conformsToStandard>urn:ebu:tt:distribution:2014-01</ebuttm:conformsToStandard>
      </ebuttm:documentMetadata>
    </tt:metadata>
    <tt:styling>
      <tt:style xml:id="s0" tts:fontFamily="Verdana, Arial" tts:fontSize="160%"/>
      <tt:style xml:id="s1" tts:color="#FFFFFF" tts:backgroundColor="#000000c2" ebutts:linePadding="0.5c"/>
      <tt:style xml:id="s2" tts:fontStyle="italic"/>
      <tt:style xml:id="s3" tts:fontWeight="bold"/>
      <tt:style xml:id="yellowText" tts:color="#FFFF00"/>
    </tt:styling>
    <tt:layout>
      <tt:region xml:id="r0" tts:origin="10% 10%" tts:extent="80% 80%" tts:displayAlign="after"/>
      <tt:region xml:id="r1" tts:origin="10% 10%" tts:extent="80% 80%" tts:displayAlign="before"/>
    </tt:layout>
  </tt:head>
  <tt:body tts:textAlign="center" style="s0">
    <tt:div>
      <tt:p xml:id="sub0" begin="00:00:01.240" end="00:00:03.120" region="r0">
        <tt:span style="s1">Erste Zeile &amp; mehr</tt:span>
        <tt:br/>
        <tt:span style="s1 s2">kursive <tt:span style="s3">zweite</tt:span> Zeile</tt:span>
      </tt:p>
      <tt:p xml:id="sub1" begin="00:00:04.000" end="00:00:05.500" region="r1">
        <tt:span style="s1 yellowText">مرحبا</tt:span>
      </tt:p>
    </tt:div>
  </tt:body>
</tt:tt>"##;

    #[test]
    fn a_prefixed_broadcaster_document_reads_styles_regions_and_text() {
        let mut subtitle = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "sample.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1240.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3120.0);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "Erste Zeile & mehr\n<i>kursive <b>zweite</b> Zeile</i>"
        );
        assert_eq!(subtitle.paragraphs[0].language, "de");
        assert_eq!(subtitle.paragraphs[0].region, "r0");
        assert_eq!(
            subtitle.paragraphs[1].text,
            "{\\an8}<font color=\"yellow\">مرحبا</font>"
        );
        assert_eq!(subtitle.paragraphs[1].language, "de");
        assert_eq!(subtitle.paragraphs[1].region, "r1");
    }

    #[test]
    fn detection_claims_ebu_ttd_and_rejects_neighbours() {
        assert!(EbuTtD.is_mine(&lines(FIXTURE), "sample.xml"));
        assert!(EbuTtD.is_mine(&lines(FIXTURE), "sample.ttml"));
        assert!(!EbuTtD.is_mine(&lines(FIXTURE), "sample.srt"));
        let plain = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="1s" end="2s">x</p></div></body></tt>"#;
        assert!(!EbuTtD.is_mine(&lines(plain), "plain.xml"));
        let part_one = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ebuttm="urn:ebu:tt:metadata"><head><metadata><ebuttm:documentMetadata><ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion></ebuttm:documentMetadata></metadata></head><body><div><p begin="1s" end="2s">x</p></div></body></tt>"#;
        assert!(!EbuTtD.is_mine(&lines(part_one), "part1.xml"));
        // A bare metadata URN also appears in EBU-TT Part 1, so it must not
        // win the document on its own.
        let metadata_only = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ebuttm="urn:ebu:tt:metadata"><head><metadata><ebuttm:documentMetadata/></metadata></head><body><div><p begin="1s" end="2s">x</p></div></body></tt>"#;
        assert!(!EbuTtD.is_mine(&lines(metadata_only), "meta.xml"));
        // Single-quoted attributes are valid XML and broadcaster tools emit
        // them; the style URN plus a media timebase still identifies the profile.
        let single_quotes = r#"<tt xmlns='http://www.w3.org/ns/ttml' xmlns:ebutts='urn:ebu:tt:style' xmlns:ttp='http://www.w3.org/ns/ttml#parameter' ttp:timeBase='media'><body><div><p begin='1s' end='2s'><span>x</span></p></div></body></tt>"#;
        assert!(EbuTtD.is_mine(&lines(single_quotes), "single.xml"));
        // Netflix IMSC 1.1 Japanese uses the EBU style namespace too.
        let imsc_japanese = r#"<tt xml:lang="ja" xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ebutts="urn:ebu:tt:style" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:timeBase="media"><head><styling><style xml:id="ruby-base" tts:ruby="base"/></styling></head><body><div><p begin="1s" end="2s"><span>あ</span></p></div></body></tt>"#;
        assert!(!EbuTtD.is_mine(&lines(imsc_japanese), "imsc.xml"));
    }

    #[test]
    fn a_space_between_two_spans_is_kept_but_indentation_is_not() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ebutts="urn:ebu:tt:style" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:timeBase="media">
  <body>
    <div>
      <p begin="1s" end="2s">
        <span>Hello</span> <span>world</span>
      </p>
    </div>
  </body>
</tt>"#;
        let mut subtitle = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut subtitle, &lines(source), "spaces.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn a_multibyte_colour_value_is_rejected_without_panicking() {
        assert_eq!(parse_color("#\u{20ac}abc"), None);
        assert_eq!(parse_color("#\u{e9}\u{e9}\u{e9}"), None);
        assert_eq!(parse_color("#00ff00"), Some((0, 255, 0)));
        assert_eq!(parse_color("#0f0"), Some((0, 255, 0)));
        assert_eq!(parse_color("#00ff0080"), Some((0, 255, 0)));
    }

    #[test]
    fn a_round_trip_keeps_text_times_language_styles_and_region() {
        let mut subtitle = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "sample.xml")
            .unwrap();
        let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("urn:ebu:tt:distribution:2018-04"));
        assert!(written.contains("ttp:timeBase=\"media\""));
        assert!(written.contains("ttp:cellResolution=\"32 15\""));
        assert!(written.contains("ebutts:linePadding"));
        assert!(written.contains("xml:lang=\"de\""));
        assert!(written.contains("<span style=\"textStyle italicStyle\">kursive </span>"));
        assert!(written.contains("<span style=\"textStyle italicStyle boldStyle\">zweite</span>"));
        assert!(written.contains("<style xml:id=\"colorYellow\" tts:color=\"#ffff00\"/>"));
        assert!(written.contains("region=\"top\""));
        assert!(written.contains("begin=\"00:00:01.240\""));
        assert!(written.contains("end=\"00:00:03.120\""));

        let written_lines = lines(&written);
        assert!(EbuTtD.is_mine(&written_lines, "out.xml"));
        let mut reread = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut reread, &written_lines, "out.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(reread.paragraphs[1].text, subtitle.paragraphs[1].text);
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1240.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3120.0);
        assert_eq!(reread.paragraphs[0].language, "de");
        assert_eq!(reread.paragraphs[1].language, "de");
    }

    #[test]
    fn a_simple_round_trip_writes_every_character_inside_a_span() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hi & bye <i>now</i>",
            TimeCode::new(0.0),
            TimeCode::new(2000.0),
        ));
        let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<span style=\"textStyle\">Hi &amp; bye </span>"));
        assert!(written.contains("<span style=\"textStyle italicStyle\">now</span>"));
        assert!(
            !written
                .contains("<p begin=\"00:00:00.000\" end=\"00:00:02.000\" region=\"bottom\">Hi")
        );
    }

    #[test]
    fn colours_round_trip_through_referential_styles() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "<font color=\"cyan\"><i>whispering</i></font> and <font color=\"#ff8800\">orange</font>",
            TimeCode::new(0.0),
            TimeCode::new(3000.0),
        ));
        let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<style xml:id=\"colorCyan\" tts:color=\"#00ffff\"/>"));
        assert!(written.contains("<style xml:id=\"colorFF8800\" tts:color=\"#ff8800\"/>"));
        assert!(
            written.contains("<span style=\"textStyle italicStyle colorCyan\">whispering</span>")
        );
        assert!(written.contains("<span style=\"textStyle colorFF8800\">orange</span>"));

        let mut reread = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut reread, &lines(&written), "out.xml")
            .unwrap();
        assert_eq!(
            reread.paragraphs[0].text,
            "<font color=\"cyan\"><i>whispering</i></font> and <font color=\"#ff8800\">orange</font>"
        );
    }

    #[test]
    fn invalid_and_truncated_documents_fail_without_panicking() {
        let cases = [
            "",
            "<tt",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\">Hello",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ebutts=\"urn:ebu:tt:style\" ttp:timeBase=\"media\"><body><div><p begin=\"bad\" end=\"2s\">x</p></div></body></tt>",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ebutts=\"urn:ebu:tt:style\" ttp:timeBase=\"media\"><body><div><p begin=\"1s\" end=\"0.5s\">x</p></div></body></tt>",
        ];
        for source in cases {
            let mut subtitle = Subtitle::empty();
            let _ = EbuTtD.load_subtitle(&mut subtitle, &lines(source), "broken.xml");
        }
    }

    #[test]
    fn timing_precision_and_unicode_survive_a_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "مرحبا بالعالم\n日本語 😀 & <done>",
            TimeCode::new(10.0),
            TimeCode::new(3_599_990.0),
        ));
        subtitle.paragraphs[0].language = "ar".to_string();
        let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("xml:lang=\"ar\""));
        assert!(written.contains("begin=\"00:00:00.010\""));
        assert!(written.contains("end=\"00:59:59.990\""));
        assert!(written.contains("مرحبا بالعالم"));
        assert!(written.contains("日本語 😀 &amp; &lt;done&gt;"));

        let mut reread = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut reread, &lines(&written), "out.xml")
            .unwrap();
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 10.0);
        assert_eq!(
            reread.paragraphs[0].end_time.total_milliseconds(),
            3_599_990.0
        );
        assert_eq!(
            reread.paragraphs[0].text,
            "مرحبا بالعالم\n日本語 😀 & <done>"
        );
        assert_eq!(reread.paragraphs[0].language, "ar");
    }

    #[test]
    fn offset_times_and_style_inheritance_are_understood() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ebutts="urn:ebu:tt:style" ttp:timeBase="media"><head><styling><style xml:id="a" tts:fontStyle="italic"/></styling></head><body><div><p begin="1.5s" dur="500ms"><span style="a">one <span tts:fontWeight="bold">two</span></span></p></div></body></tt>"#;
        let mut subtitle = Subtitle::empty();
        EbuTtD
            .load_subtitle(&mut subtitle, &lines(source), "offset.xml")
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[0].text, "<i>one <b>two</b></i>");
    }

    #[test]
    fn the_writer_uses_the_first_cue_language_and_neutralizes_hostile_values() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "hello",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        subtitle.paragraphs[0].language = "\" onload=\"alert(1)".to_string();
        let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("xml:lang=\"en\""));
        assert!(!written.contains("onload"));
    }
}
