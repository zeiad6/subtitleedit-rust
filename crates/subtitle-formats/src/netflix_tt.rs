//! # The two Netflix TTML profiles
//!
//! Both are TTML 1.0 documents carrying a Netflix-specific marker, and both are
//! ports of a C# class in `libse/SubtitleFormats`:
//!
//! | Rust type | C# class | name | extension |
//! |---|---|---|---|
//! | [`NetflixTimedText`] | `NetflixTimedText` (extends `TimedText10`) | Netflix Timed Text | `dfxp` |
//! | [`NetflixImsc11Japanese`] | `NetflixImsc11Japanese` | Netflix IMSC 1.1 Japanese | `xml` |
//!
//! ## Detection markers
//!
//! `NetflixTimedText` claims a document the C# `HasNetflixMarker` plus the TTML
//! base check claim:
//!
//! - the file name ends in `.dfxp` or `.xml` — a document with no file name is
//!   accepted, as the C# accepts a null one;
//! - the text carries `>Netflix Subtitle`, the title Netflix writes inside
//!   `<ttm:title>`;
//! - the document is in the `http://www.w3.org/ns/ttml` namespace and has at
//!   least one `<p>` element with a `begin` time that parses.
//!
//! `NetflixImsc11Japanese` claims a document by the C#
//! `ContainsJapaneseProfileStyling` check plus the load that decides the C#
//! `base.IsMine`:
//!
//! - the file name ends in `.xml`;
//! - the document declares `lang="ja"`;
//! - it carries one of `bouten-`, `tts:ruby=` or `tts:rubyReserve=` — the IMSC
//!   1.1 Japanese styling that never occurs in EBU-TT-D;
//! - it is in the TTML namespace with at least one `<p>` carrying a usable
//!   time.
//!
//! Neither marker occurs in a plain TTML 1.0 document, so neither profile
//! claims one, and EBU-TT-D leaves the Japanese styling to this one by its own
//! exclusion. A Netflix document is plain TTML as well, though, so the generic
//! handler claims it too: these two formats have to be asked *before* it when a
//! registry is built, or whichever handler comes first silently decides.
//!
//! ## What is covered
//!
//! - clock times (`hh:mm:ss.mmm`, `hh:mm:ss:ff`) and offset times, against the
//!   `ttp:frameRate` and `ttp:frameRateMultiplier` of the document;
//! - `<br>` as a line break, `begin`/`end`/`dur` timing, and a cue that has
//!   none of them, whose start follows the previous cue;
//! - referential `<style>` elements, `tts:*` attributes on the cue itself, and
//!   the document's `<initial>` values, for the styling each profile reads;
//! - `xml:lang`, the `<region>` of a cue and the region's placement.
//!
//! - `NetflixTimedText.LoadSubtitle` applies the base loader's cue cleanups —
//!   `Trim()`, collapsing blank lines and dropping the default `{\an2}` — and
//!   then drops every other leading `{\anX}` tag but `{\an8}`; the writer drops
//!   whichever one decided the region under the C# `Length > 6` guard (a bare
//!   `{\an7}` stays) and applies `HtmlUtil.FixInvalidItalicTags` to the cue
//!   text;
//! - an ASS/SSA `[V4+ Styles]` header on the subtitle is converted to TTML
//!   `<style>` elements on write, with the font family, weight, italic, colour
//!   and size of each style — the C# `convertedFromSubStationAlpha` fallback;
//! - the Japanese reader trims the tail of a cue (`ReadParagraph`'s
//!   `TrimEnd`) — never its head, and without the Netflix loader's blank-line
//!   collapse — and maps regions by name or by their placement attributes,
//!   including vertical writing and the three screen thirds.
//!
//! ## What is not covered
//!
//! - the C# `TimedText10` style-index model, its style inheritance through
//!   `body`/`div`, the `NewSection` flag and the `SetExtra` effects: a Netflix
//!   cue is read as text, times and position, and the rest of the document is
//!   not round-tripped;
//! - the C# writer mutates `subtitle.Header` to the generated TTML head after
//!   the ASS conversion; this writer takes `&Subtitle`, so the generated style
//!   elements live only in the returned document. As in C#, the converted style
//!   name is not attached to a cue's `style` attribute;
//! - the timing a cue inherits from its parent `<div>` (the C#
//!   `ExtractTimeCodes` fallback) and the `body`-level default style;
//! - the C# settings that pick the written time code format: the Netflix writer
//!   always writes `hh:mm:ss.mmm`, the Japanese writer always writes the frames
//!   form its header declares;
//! - the bare-`&` and `Q&A` XML retries the C# readers make before giving up:
//!   the line scanner here is lenient, so those sequences already reach the
//!   document as text. Control characters are dropped on the Japanese write;
//! - images and embedded-font data are separate C# formats
//!   (`TimedTextImage`, `TimedTextBase64Image`) with their own registrations,
//!   not part of either Netflix profile; neither profile emits them;
//! - `NetflixImsc11Japanese.RemoveTags` and `RemoveNativeFormatting` are not
//!   part of the `SubtitleFormat` trait; the tag vocabulary is available as
//!   [`remove_tags`] for callers that convert to another format;
//! - `NetflixImsc11JapaneseToAss`, the LambdaCap ruby/bouten mapping and the
//!   Netflix quality checks that use them are separate C# identifiers. There
//!   is no kinsoku-style rewrapping or long-line splitting in either C#
//!   reader — not `TimedText10.ReadParagraph`, not
//!   `NetflixImsc11Japanese.ReadParagraph`: forced `<br/>` breaks and the
//!   region's alignment are the line-breaking rules they apply, and both are
//!   read and written here.

use std::collections::{HashMap, HashSet};

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::scc_html::fix_invalid_italic_tags;
use crate::text::{decode_html_entities, remove_ssa_tags, split_lines};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The TTML namespace both profiles declare.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The metadata text that marks a document as Netflix's.
const NETFLIX_MARKER: &str = ">Netflix Subtitle";
/// The ceiling every parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// The cue length a paragraph with neither an end nor a duration gets.
const DEFAULT_CUE_MILLIS: f64 = 3_000.0;
/// The frame rate the Japanese profile's header declares: 24 * 1000/1001.
const NTSC_24: f64 = 24000.0 / 1001.0;

/// Netflix Timed Text — the C# `NetflixTimedText`.
#[derive(Debug)]
pub struct NetflixTimedText;

/// Netflix IMSC 1.1 Japanese — the C# `NetflixImsc11Japanese`.
#[derive(Debug)]
pub struct NetflixImsc11Japanese;

/// One tag found by the linear scan of a document or a cue.
struct Tag {
    start: usize,
    end: usize,
    closing: bool,
    self_closing: bool,
    local: String,
}

/// Find the next complete tag at or after `from`.
///
/// The crate has no XML parser: the scan is over the already-decoded text, it
/// resolves no entities and expands no DTD, so the external-entity class of
/// attacks has no surface here.
fn next_tag(text: &str, from: usize) -> Option<Tag> {
    let relative = text[from..].find('<')?;
    let start = from + relative;
    let end = find_tag_end(text, start)?;
    let inside = text[start + 1..end].trim();
    let closing = inside.starts_with('/');
    let body = inside.strip_prefix('/').unwrap_or(inside);
    let name = body
        .split(|c: char| c.is_ascii_whitespace() || c == '/')
        .next()
        .unwrap_or("");
    let local = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
    Some(Tag {
        start,
        end,
        closing,
        self_closing: body.ends_with('/'),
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

/// The local element name of a tag's inside, or an empty string.
fn tag_local_name(inside: &str) -> String {
    let inside = inside.trim_start().trim_start_matches('/');
    let name = inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("");
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

/// Whether `<` at this position starts a tag that can be an element name.
///
/// A literal `<` in cue text (`5 < 6`) does not, and stays text rather than
/// taking the rest of the line with it.
fn opens_element(inside: &str) -> bool {
    let mut chars = inside.trim_start().trim_start_matches('/').chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
}

/// Whether the file name is one of `extensions`; no name rejects nothing.
fn has_extension(file_name: &str, extensions: &[&str]) -> bool {
    if file_name.is_empty() {
        return true;
    }
    let lowered = file_name.to_ascii_lowercase();
    extensions
        .iter()
        .any(|extension| lowered.ends_with(extension))
}

/// Whether the document is TTML and has a `<p>` with a usable time.
///
/// This is the Rust equivalent of the C# `base.IsMine` for these two profiles:
/// the document must load into paragraphs, so a document that only looks like
/// TTML is left alone.
fn has_ttml_paragraph(all: &str, lowercased: &str, frame_rate: f64) -> bool {
    if !all.contains(TTML_NAMESPACE) {
        return false;
    }
    Ttml::paragraph_ranges(all, lowercased).iter().any(|range| {
        let tag = &all[range.tag_start..=range.tag_end];
        attribute(tag, "begin")
            .and_then(|value| Ttml::parse_time(value, frame_rate))
            .is_some()
    })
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

/// The style value of one element, following its style references.
///
/// The element's own attribute wins; then the styles its `style` attribute
/// lists, later ids winning; then the document's `initial` values when
/// `include_initial` is set. Referential styling is what Netflix documents
/// actually use, so the ids alone (`style0`, `style1`) are never enough.
fn style_value(
    styles: &HashMap<String, String>,
    initials: &[String],
    tag: &str,
    name: &str,
    include_initial: bool,
) -> Option<String> {
    style_value_at(styles, tag, name, 0).or_else(|| {
        if include_initial {
            initials
                .iter()
                .find_map(|initial| attribute(initial, name))
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        } else {
            None
        }
    })
}

/// `style_value`, bounded so a style that references itself cannot recurse.
fn style_value_at(
    styles: &HashMap<String, String>,
    tag: &str,
    name: &str,
    depth: usize,
) -> Option<String> {
    if depth > 5 {
        return None;
    }
    if let Some(value) = attribute(tag, name) {
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    let references = attribute(tag, "style")?;
    for id in references.split_whitespace().rev() {
        // An id the document does not define is skipped, as the C# index does.
        if let Some(referenced) = styles.get(id)
            && let Some(value) = style_value_at(styles, referenced, name, depth + 1)
        {
            return Some(value);
        }
    }
    None
}

/// The second component of a two-value style such as `tts:origin` or
/// `tts:extent`, when it is a percentage — the vertical placement of a region.
fn percent_y(value: &str) -> Option<f64> {
    let mut parts = value.split_whitespace();
    let second = parts.nth(1)?;
    let number = second.strip_suffix('%')?;
    number
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

/// Strip one leading `{\anX}` tag, keeping the top-center `{\an8}`.
///
/// This is the C# `NetflixTimedText.LoadSubtitle` post-pass, whose character
/// class is `1-7,9` — every alignment but the top-center one is dropped.
fn strip_alignment_tag(text: &str) -> &str {
    let bytes = text.as_bytes();
    let is_tag = bytes.starts_with(b"{\\an")
        && matches!(bytes.get(5), Some(b'}'))
        && matches!(bytes.get(4), Some(code) if matches!(code, b'1'..=b'7' | b'9' | b','));
    if is_tag { &text[6..] } else { text }
}

/// Collapse the blank lines the C# `TimedText10` loader collapses.
///
/// The C# replaces `Environment.NewLine + Environment.NewLine` with a single
/// newline until none is left; on this platform that is `\n`, and
/// `str::replace` scans left-to-right over non-overlapping matches exactly as
/// `String.Replace` does, so a run of three newlines ends as one.
fn collapse_blank_lines(text: &str) -> String {
    let mut collapsed = text.to_string();
    while collapsed.contains("\n\n") {
        collapsed = collapsed.replace("\n\n", "\n");
    }
    collapsed
}

/// Drop one leading `{\an2}` tag — the default alignment the C#
/// `TimedText10.LoadSubtitle` pass removes after the load.
fn strip_default_alignment(text: &str) -> &str {
    text.strip_prefix("{\\an2}").unwrap_or(text)
}

/// Remove the control characters the C# `RemoveControlCharactersButWhiteSpace`
/// removes, keeping `\t`, `\n` and `\r`.
fn without_control_characters(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

/// Escape text for an XML text node.
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Milliseconds to frames at a frame rate.
fn milliseconds_to_frames(milliseconds: f64, frame_rate: f64) -> u32 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / frame_rate)).round();
    let per_second = frame_rate.round();
    let clamped = if frames >= per_second {
        per_second - 1.0
    } else {
        frames
    };
    clamped.max(0.0) as u32
}

/// The `<p>` elements of a document, with their content range.
struct Paragraphs<'a> {
    all: &'a str,
    ranges: Vec<(usize, usize, usize, usize)>,
}

impl<'a> Paragraphs<'a> {
    fn scan(all: &'a str) -> Self {
        let lowercased = all.to_ascii_lowercase();
        let ranges = Ttml::paragraph_ranges(all, &lowercased)
            .into_iter()
            .map(|range| {
                (
                    range.tag_start,
                    range.tag_end,
                    range.tag_end + 1,
                    range.content_end,
                )
            })
            .collect();
        Self { all, ranges }
    }

    /// The tag of the `index`th paragraph.
    fn tag(&self, index: usize) -> &'a str {
        let (start, end, _, _) = self.ranges[index];
        &self.all[start..=end]
    }

    /// The content that follows it.
    fn content(&self, index: usize) -> &'a str {
        let (_, _, start, end) = self.ranges[index];
        &self.all[start.min(self.all.len())..end.min(self.all.len())]
    }

    fn len(&self) -> usize {
        self.ranges.len()
    }
}

/// The cue's start and end in milliseconds.
struct CueTimes {
    begin: f64,
    end: f64,
}

/// Read a cue's begin, end and duration, as the C# `ExtractTimeCodes` does.
///
/// A cue with neither an end nor a duration ends three seconds after its start,
/// and a cue with no begin at all starts where the previous one ended.
fn cue_times(tag: &str, frame_rate: f64, previous_end: Option<f64>) -> Option<CueTimes> {
    let begin = attribute(tag, "begin")
        .and_then(|value| Ttml::parse_time(value, frame_rate))
        .or(previous_end)?;
    let end = attribute(tag, "end")
        .and_then(|value| Ttml::parse_time(value, frame_rate))
        .filter(|end| *end > begin)
        .or_else(|| {
            attribute(tag, "dur")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .filter(|duration| *duration > 0.0)
                .map(|duration| begin + duration)
        });
    let end = end
        .unwrap_or(begin + DEFAULT_CUE_MILLIS)
        .clamp(begin + 1.0, MAX_TOTAL_MILLIS);
    Some(CueTimes { begin, end })
}

/// One open element while a cue's content is read.
struct Frame {
    local: String,
    /// The tags written when the element opened, closed in reverse order.
    tags: Vec<String>,
    /// True for an element this profile drops, together with its subtree.
    dropped: bool,
}

impl Frame {
    fn local(&self) -> &str {
        &self.local
    }
}

/// How one profile turns TTML cue content into editable text.
trait CueStyler {
    /// The tags an opening `<span>` becomes.
    fn span_tags(&self, tag: &str) -> Vec<String>;

    /// The tags the cue's own `<p>` element wraps around the whole content.
    fn outer_tags(&self) -> Vec<String> {
        Vec::new()
    }

    /// The tag that wraps each text node of a cue that is styled itself.
    fn text_tag(&self) -> Option<&'static str> {
        None
    }
}

/// Read one cue's content into the editor's markup.
///
/// Only `<span>` elements carry style, `<br>` is a line break and every other
/// element is dropped with its subtree, as the C# readers do: they walk the
/// children of a `<p>` and of a `<span>` and visit nothing else. A cue-level
/// style wraps the content as a whole, and a profile that inherits a style into
/// the text nodes wraps each one.
fn read_cue_content(content: &str, styler: &dyn CueStyler) -> String {
    let mut body = String::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut position = 0usize;
    while position < content.len() {
        let Some(tag) = next_tag(content, position) else {
            append_text(&mut body, &content[position..], styler, &stack);
            break;
        };
        if tag.start > position {
            append_text(&mut body, &content[position..tag.start], styler, &stack);
        }
        let tag_text = &content[tag.start..=tag.end];
        if tag.closing {
            if stack.last().map(Frame::local) == Some(tag.local.as_str())
                && let Some(frame) = stack.pop()
                && !frame.dropped
            {
                close_tags(&mut body, &frame.tags);
            }
        } else if tag.local == "br" {
            if !is_dropped(&stack) {
                body.push('\n');
            }
        } else if tag.local == "span" && !tag.self_closing {
            let tags = styler.span_tags(tag_text);
            if !is_dropped(&stack) {
                for tag in &tags {
                    body.push_str(&open_tag(tag));
                }
            }
            stack.push(Frame {
                local: tag.local.clone(),
                tags,
                dropped: is_dropped(&stack),
            });
        } else if !tag.self_closing {
            stack.push(Frame {
                local: tag.local.clone(),
                tags: Vec::new(),
                dropped: true,
            });
        }
        position = tag.end + 1;
    }
    while let Some(frame) = stack.pop() {
        if !frame.dropped {
            close_tags(&mut body, &frame.tags);
        }
    }

    if body.trim().is_empty() {
        return String::new();
    }
    let mut output = String::new();
    let outer = styler.outer_tags();
    for tag in &outer {
        output.push_str(&open_tag(tag));
    }
    output.push_str(&body);
    close_tags(&mut output, &outer);
    output
}

/// Whether the innermost element on the stack is one this profile drops.
fn is_dropped(stack: &[Frame]) -> bool {
    stack.iter().any(|frame| frame.dropped)
}

/// Append a text node, decoding its entities.
///
/// With whitespace preserved the C# reader counts mixed-content whitespace as a
/// single space, while the newline and indentation between child elements are
/// layout and not text. The line-based scan has no node types, so a whitespace
/// run that contains a newline is layout and a same-line run is a separator.
fn append_text(output: &mut String, raw: &str, styler: &dyn CueStyler, stack: &[Frame]) {
    if is_dropped(stack) {
        return;
    }
    let decoded = decode_html_entities(raw);
    if decoded.trim().is_empty() {
        let separator = !decoded.is_empty() && !decoded.contains('\n') && !decoded.contains('\r');
        if separator {
            output.push(' ');
        }
        return;
    }
    // Only the cue's own text nodes inherit its style: the C# reader passes the
    // span's resolved style down, so a plain span inside a styled cue keeps the
    // plain text it has.
    if stack.is_empty()
        && let Some(tag) = styler.text_tag()
    {
        output.push_str(&format!("<{tag}>{decoded}</{tag}>"));
    } else {
        output.push_str(&decoded);
    }
}

/// The opening tag for one of the markup tags this module writes.
///
/// The tags are `<i>`, `<b>`, `<u>`, `<bouten-dot-before>`, `<ruby-base>` and
/// `<font color="...">`-shaped, and every one of them is safe to open here: the
/// value comes from a tts attribute that was already read out of the document.
fn open_tag(tag: &str) -> String {
    format!("<{tag}>")
}

/// The closing tag for one of them: a `<font>` tag keeps only its name.
fn close_tag(tag: &str) -> String {
    let name = tag.split([' ', '\t']).next().unwrap_or(tag).trim();
    format!("</{name}>")
}

/// Close tags in reverse order, so `<font>` and `<i>` stay nested.
fn close_tags(output: &mut String, tags: &[String]) {
    for tag in tags.iter().rev() {
        output.push_str(&close_tag(tag));
    }
}

impl NetflixTimedText {
    /// Read the document's referential styles.
    fn read_styles(all: &str) -> NetflixStyles {
        let mut styles = NetflixStyles::default();
        for (start, end) in start_tags(all, "style") {
            let tag = &all[start..=end];
            let Some(id) = attribute(tag, "xml:id")
                .or_else(|| attribute(tag, "id"))
                .map(str::trim)
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            if attribute(tag, "tts:fontStyle")
                .or_else(|| attribute(tag, "fontStyle"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("italic"))
            {
                styles.italic.insert(id.to_string());
            }
            if attribute(tag, "tts:fontWeight")
                .or_else(|| attribute(tag, "fontWeight"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("bold"))
            {
                styles.bold.insert(id.to_string());
            }
            if attribute(tag, "tts:textDecoration")
                .or_else(|| attribute(tag, "textDecoration"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("underline"))
            {
                styles.underline.insert(id.to_string());
            }
            if let Some(color) = attribute(tag, "tts:color").or_else(|| attribute(tag, "color")) {
                let color = color.trim();
                if !color.is_empty() && color.len() <= 32 {
                    styles.colors.insert(id.to_string(), color.to_string());
                }
            }
        }
        styles
    }

    /// The ids of the regions aligned at the top of the screen.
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
}

/// The referential styles the Netflix reader understands.
#[derive(Default)]
struct NetflixStyles {
    italic: HashSet<String>,
    bold: HashSet<String>,
    underline: HashSet<String>,
    colors: HashMap<String, String>,
}

/// The tags a `<span>` of a Netflix document becomes.
struct NetflixCue<'a> {
    styles: &'a NetflixStyles,
    /// The `<p>` element, whose style wraps the whole cue.
    paragraph: &'a str,
}

impl CueStyler for NetflixCue<'_> {
    fn span_tags(&self, tag: &str) -> Vec<String> {
        self.style_tags(tag)
    }

    fn outer_tags(&self) -> Vec<String> {
        self.style_tags(self.paragraph)
    }
}

impl NetflixCue<'_> {
    /// The markup tags one element's styling becomes, innermost last.
    fn style_tags(&self, tag: &str) -> Vec<String> {
        let mut tags = Vec::new();
        let mut italic = false;
        let mut bold = false;
        let mut underline = false;
        let mut color = None;
        if let Some(references) = attribute(tag, "style") {
            for id in references.split_whitespace() {
                italic |= self.styles.italic.contains(id);
                bold |= self.styles.bold.contains(id);
                underline |= self.styles.underline.contains(id);
                if let Some(declared) = self.styles.colors.get(id) {
                    color = Some(declared.clone());
                }
            }
        }
        if attribute(tag, "tts:fontStyle")
            .or_else(|| attribute(tag, "fontStyle"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("italic"))
        {
            italic = true;
        }
        if attribute(tag, "tts:fontWeight")
            .or_else(|| attribute(tag, "fontWeight"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("bold"))
        {
            bold = true;
        }
        if attribute(tag, "tts:textDecoration")
            .or_else(|| attribute(tag, "textDecoration"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("underline"))
        {
            underline = true;
        }
        if let Some(value) = attribute(tag, "tts:color").or_else(|| attribute(tag, "color")) {
            let value = value.trim();
            if !value.is_empty() && value.len() <= 32 {
                color = Some(value.to_string());
            }
        }
        if italic {
            tags.push("i".to_string());
        }
        if bold {
            tags.push("b".to_string());
        }
        if underline {
            tags.push("u".to_string());
        }
        if let Some(color) = color {
            tags.push(format!("font color=\"{color}\""));
        }
        tags
    }
}

/// The `{\an}` tag a region name maps to, as the C# `TimedText10` reader does.
fn region_anchor(region: &str, top_regions: &HashSet<String>) -> Option<&'static str> {
    let anchor = match region {
        "bottomLeft" => Some("{\\an1}"),
        "bottomCenter" => Some("{\\an2}"),
        "bottomRight" => Some("{\\an3}"),
        "centerLeft" => Some("{\\an4}"),
        "centerCenter" => Some("{\\an5}"),
        "centerRight" => Some("{\\an6}"),
        "topLeft" => Some("{\\an7}"),
        "topCenter" => Some("{\\an8}"),
        "topRight" => Some("{\\an9}"),
        _ => None,
    };
    anchor.or_else(|| top_regions.contains(region).then_some("{\\an8}"))
}

/// Load a Netflix Timed Text document.
fn load_netflix(subtitle: &mut Subtitle, lines: &[String]) -> Result<(), FormatError> {
    let all = lines.join("\n");
    if !all.contains(TTML_NAMESPACE) {
        return Err(FormatError::LoadFailed(
            "the document is not in the TTML namespace".to_string(),
        ));
    }
    if !all.contains(NETFLIX_MARKER) {
        return Err(FormatError::LoadFailed(
            "the document carries no Netflix marker".to_string(),
        ));
    }
    let lowercased = all.to_ascii_lowercase();
    let frame_rate = Ttml::frame_rate(&all, &lowercased);
    let styles = NetflixTimedText::read_styles(&all);
    let top_regions = NetflixTimedText::top_regions(&all);
    let language = root_language(&all).to_string();
    let paragraphs = Paragraphs::scan(&all);
    let paragraph_count = paragraphs.len();
    subtitle.paragraphs.clear();
    subtitle.header = all.clone();

    let mut errors = 0usize;
    let mut previous_end: Option<f64> = None;
    for index in 0..paragraph_count {
        let tag = paragraphs.tag(index);
        let Some(times) = cue_times(tag, frame_rate, previous_end) else {
            errors += 1;
            continue;
        };
        let content = paragraphs.content(index);
        let mut text = read_cue_content(
            content,
            &NetflixCue {
                styles: &styles,
                paragraph: tag,
            },
        );
        if text.is_empty() {
            continue;
        }
        if let Some(region) = attribute(tag, "region")
            && let Some(anchor) = region_anchor(region.trim(), &top_regions)
        {
            text.insert_str(0, anchor);
        }
        // The C# base loader trims the cue, collapses its blank lines and then
        // drops the default `{\an2}`; the Netflix post-pass drops one more
        // leading anchor, keeping only `{\an8}`.
        let text = text.trim();
        let text = collapse_blank_lines(text);
        let text = strip_default_alignment(&text);
        let text = strip_alignment_tag(text).to_string();
        let mut paragraph = Paragraph::new(
            0,
            text,
            TimeCode::new(times.begin),
            TimeCode::new(times.end),
        );
        paragraph.language = attribute(tag, "xml:lang")
            .or_else(|| attribute(tag, "lang"))
            .unwrap_or(&language)
            .to_string();
        paragraph.region = attribute(tag, "region").unwrap_or("").to_string();
        paragraph.style = attribute(tag, "style").unwrap_or("").to_string();
        previous_end = Some(times.end);
        subtitle.paragraphs.push(paragraph);
    }

    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no Netflix <p> carried a time and text ({errors} skipped)"
        )));
    }
    Ok(())
}

/// One styled run of a cue line, before the spans are written.
#[derive(Default)]
struct StyledRun {
    text: String,
    italic: bool,
    bold: bool,
    underline: bool,
    color: Option<String>,
}

/// The state of the inline tags while a cue line is split into runs.
#[derive(Default)]
struct RunState {
    italic: usize,
    bold: usize,
    underline: usize,
    colors: Vec<Option<String>>,
}

impl RunState {
    /// The colour of the innermost open `<font>` tag.
    fn color(&self) -> Option<String> {
        self.colors.iter().rev().flatten().next().cloned()
    }

    /// Start a styled run from the buffered text.
    fn take(&self, buffer: &mut String) -> Option<StyledRun> {
        if buffer.is_empty() {
            return None;
        }
        Some(StyledRun {
            text: std::mem::take(buffer),
            italic: self.italic > 0,
            bold: self.bold > 0,
            underline: self.underline > 0,
            color: self.color(),
        })
    }
}

/// Split one cue line into styled runs.
fn styled_runs(line: &str) -> Vec<StyledRun> {
    let mut runs = Vec::new();
    let mut buffer = String::new();
    let mut state = RunState::default();
    let mut position = 0usize;
    while position < line.len() {
        let Some(relative) = line[position..].find('<') else {
            break;
        };
        let start = position + relative;
        if start > position {
            buffer.push_str(&line[position..start]);
        }
        let Some(end) = find_tag_end(line, start) else {
            buffer.push_str(&line[start..]);
            break;
        };
        let inside = line[start + 1..end].trim().to_ascii_lowercase();
        match inside.as_str() {
            "i" => {
                runs.extend(state.take(&mut buffer));
                state.italic += 1;
            }
            "/i" => {
                runs.extend(state.take(&mut buffer));
                state.italic = state.italic.saturating_sub(1);
            }
            "b" => {
                runs.extend(state.take(&mut buffer));
                state.bold += 1;
            }
            "/b" => {
                runs.extend(state.take(&mut buffer));
                state.bold = state.bold.saturating_sub(1);
            }
            "u" => {
                runs.extend(state.take(&mut buffer));
                state.underline += 1;
            }
            "/u" => {
                runs.extend(state.take(&mut buffer));
                state.underline = state.underline.saturating_sub(1);
            }
            _ if inside.starts_with("font") => {
                runs.extend(state.take(&mut buffer));
                let color = attribute(&line[start..=end], "color")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string);
                state.colors.push(color);
            }
            "/font" => {
                runs.extend(state.take(&mut buffer));
                state.colors.pop();
            }
            // An unknown tag is not one of the markup tags the writers emit.
            _ => buffer.push_str(&line[start..=end]),
        }
        position = end + 1;
    }
    buffer.push_str(&line[position.min(line.len())..]);
    runs.extend(state.take(&mut buffer));
    runs
}

/// Strip one leading `{\anX}` tag whatever its value.
///
/// The writer decides the region from the tag and then removes it, so the text
/// it writes carries no alignment marker, as the C# `NetflixTimedText.ToText`
/// does. Its guard counts UTF-16 units — `StartsWith("{\an") && Length > 6 &&
/// text[5] == '}'`, then `Remove(0, 6)` — which here means: the prefix spells
/// `{\an`, the character at unit four is a single unit (were it astral, unit
/// five would be its low surrogate and not `}`), the character at unit five is
/// `}` and a seventh unit follows. A bare `{\an7}` and a `{\an99}` therefore
/// both stay, as in C#.
fn strip_leading_alignment(text: &str) -> &str {
    if !text.starts_with("{\\an") {
        return text;
    }
    // Units 0-3 are the `{\an` prefix the check above already matched.
    let mut rest = text.char_indices().skip(4);
    let Some((_, unit_four)) = rest.next() else {
        return text;
    };
    if unit_four.len_utf16() != 1 {
        return text;
    }
    let Some((_, unit_five)) = rest.next() else {
        return text;
    };
    if unit_five != '}' {
        return text;
    }
    // `Length > 6`: one more unit must follow the closing brace, and the
    // `Remove(0, 6)` lands where that unit starts.
    rest.next().map_or(text, |(start, _)| &text[start..])
}

/// Write one cue as a Netflix `<p>` element.
fn netflix_paragraph_markup(paragraph: &Paragraph, number: usize) -> String {
    let text = paragraph.text.replace("\r\n", "\n").replace('\r', "\n");
    let region = if ["{\\an7}", "{\\an8}", "{\\an9}"]
        .iter()
        .any(|prefix| text.starts_with(prefix))
    {
        "topCenter"
    } else {
        "bottomCenter"
    };
    // The C# `TimedText10.MakeParagraph` repairs malformed italic tags before
    // it splits the text into runs.
    let text = fix_invalid_italic_tags(&text);
    let text = strip_leading_alignment(&text);

    let mut spans = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            spans.push_str("<br/>");
        }
        for run in styled_runs(line) {
            if run.text.is_empty() {
                continue;
            }
            let mut attributes = String::new();
            if run.italic {
                attributes.push_str(" tts:fontStyle=\"italic\"");
            }
            if run.bold {
                attributes.push_str(" tts:fontWeight=\"bold\"");
            }
            if run.underline {
                attributes.push_str(" tts:textDecoration=\"underline\"");
            }
            if let Some(color) = &run.color {
                attributes.push_str(&format!(" tts:color=\"{color}\""));
            }
            if attributes.is_empty() {
                spans.push_str(&escape_xml(&run.text));
            } else {
                spans.push_str(&format!(
                    "<span{attributes}>{}</span>",
                    escape_xml(&run.text)
                ));
            }
        }
    }
    format!(
        "      <p xml:id=\"p{number}\" begin=\"{}\" end=\"{}\" region=\"{region}\">{spans}</p>\n",
        Ttml::format_time(&paragraph.start_time),
        Ttml::format_time(&paragraph.end_time),
    )
}

/// One style read from an ASS/SSA header for the C# font fallback.
#[derive(Debug)]
struct SsaStyle {
    name: String,
    font_family: String,
    font_size: String,
    color: String,
    bold: bool,
    italic: bool,
}

/// The ASS v4+ `Format:` order, used when a header has no `Format:` line.
const SSA_V4_PLUS_FIELDS: &[&str] = &[
    "name",
    "fontname",
    "fontsize",
    "primarycolour",
    "secondarycolour",
    "outlinecolour",
    "backcolour",
    "bold",
    "weight",
    "underline",
    "strikeout",
    "scalex",
    "scaley",
    "spacing",
    "angle",
    "borderstyle",
    "outline",
    "shadow",
    "alignment",
    "marginl",
    "marginr",
    "marginv",
    "encoding",
];
/// Bounds on a converted style: it is metadata, never markup.
const MAX_SSA_STYLE_NAME: usize = 64;
const MAX_SSA_FONT_FAMILY: usize = 128;
const MAX_SSA_STYLES: usize = 256;

/// Convert `&HAABBGGRR` to the `#rrggbb` form the TTML style uses.
///
/// A value that is not an ASS colour becomes white, the C# `GetSsaColor`
/// default. Only hex digits are accepted, so a hostile value cannot reach an
/// attribute.
fn ssa_color_to_hex(value: &str) -> String {
    let trimmed = value.trim().trim_matches('&').to_ascii_lowercase();
    let Some(digits) = trimmed.strip_prefix('h') else {
        return "#ffffff".to_string();
    };
    if digits.is_empty() || digits.len() > 8 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return "#ffffff".to_string();
    }
    // `&HAABBGGRR&` carries an alpha byte; the TTML style has no alpha.
    let digits = if digits.len() == 8 {
        &digits[2..]
    } else {
        digits
    };
    let padded = format!("{digits:0>6}");
    format!("#{}{}{}", &padded[4..6], &padded[2..4], &padded[0..2])
}

/// Read the `[V4+ Styles]` / `[V4 Styles]` table of an ASS/SSA header.
///
/// The C# `NetflixTimedText.ToText` converts these into TTML styles when it
/// has no XML head to keep. A `Format:` line supplies the column order; the
/// standard v4+ order is the fallback.
fn ssa_styles_from_header(header: &str) -> Vec<SsaStyle> {
    let lowered = header.to_ascii_lowercase();
    if !lowered.contains("[v4+ styles]") && !lowered.contains("[v4 styles]") {
        return Vec::new();
    }
    let mut fields: Vec<String> = SSA_V4_PLUS_FIELDS
        .iter()
        .map(|field| field.to_string())
        .collect();
    let mut styles = Vec::new();
    for line in header.lines() {
        let line = line.trim();
        if line.len() > 7 && line[..7].eq_ignore_ascii_case("format:") {
            fields = line[7..]
                .split(',')
                .map(|field| field.trim().to_ascii_lowercase())
                .collect();
            continue;
        }
        if !(line.len() > 6 && line[..6].eq_ignore_ascii_case("style:")) {
            continue;
        }
        let values: Vec<&str> = line[6..].split(',').map(str::trim).collect();
        let mut style = SsaStyle {
            name: String::new(),
            font_family: String::new(),
            font_size: "100%".to_string(),
            color: "#ffffff".to_string(),
            bold: false,
            italic: false,
        };
        for (index, field) in fields.iter().enumerate() {
            let Some(value) = values.get(index) else {
                break;
            };
            match field.as_str() {
                "name" => style.name = value.to_string(),
                "fontname" => style.font_family = value.to_string(),
                "fontsize" => {
                    if value
                        .parse::<f64>()
                        .is_ok_and(|size| size.is_finite() && size <= 512.0)
                    {
                        style.font_size = value.to_string();
                    }
                }
                "primarycolour" => style.color = ssa_color_to_hex(value),
                "bold" => style.bold = *value == "-1" || *value == "1",
                "italic" => style.italic = *value == "-1" || *value == "1",
                _ => {}
            }
        }
        let safe_name = !style.name.is_empty()
            && style.name.len() <= MAX_SSA_STYLE_NAME
            && style
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '));
        if safe_name && styles.len() < MAX_SSA_STYLES {
            if style.font_family.len() > MAX_SSA_FONT_FAMILY {
                style.font_family.clear();
            }
            styles.push(style);
        }
    }
    styles
}

/// The `<style>` elements a Netflix writer adds for an ASS/SSA source.
fn ssa_style_markup(header: &str) -> String {
    fn attribute_value(value: &str) -> String {
        escape_xml(value).replace('"', "&quot;")
    }
    let mut markup = String::new();
    for style in ssa_styles_from_header(header) {
        markup.push_str(&format!(
            "      <style xml:id=\"{}\" tts:fontFamily=\"{}\" \
             tts:fontWeight=\"{}\" tts:fontStyle=\"{}\" tts:color=\"{}\" \
             tts:fontSize=\"{}\"/>\n",
            attribute_value(&style.name),
            attribute_value(&style.font_family),
            if style.bold { "bold" } else { "normal" },
            if style.italic { "italic" } else { "normal" },
            style.color,
            attribute_value(&style.font_size),
        ));
    }
    markup
}

/// Serialize a Netflix Timed Text document.
fn write_netflix(subtitle: &Subtitle, title: &str) -> Result<String, FormatError> {
    let document_title = if title.trim().is_empty() {
        "Netflix Subtitle".to_string()
    } else {
        format!("Netflix Subtitle for {}", title.trim())
    };
    let mut paragraphs = String::new();
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        if paragraph.text.trim().is_empty() {
            continue;
        }
        paragraphs.push_str(&netflix_paragraph_markup(paragraph, index + 1));
    }
    if paragraphs.is_empty() {
        paragraphs.push_str(
            "      <p xml:id=\"p1\" begin=\"00:00:00.000\" end=\"00:00:01.000\" \
             region=\"bottomCenter\"></p>\n",
        );
    }

    let styles = ssa_style_markup(&subtitle.header);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <tt xmlns=\"http://www.w3.org/ns/ttml\" \
         xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" \
         xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xml:lang=\"en\">\n\
         \x20 <head>\n\
         \x20   <metadata>\n\
         \x20     <ttm:title>{title}</ttm:title>\n\
         \x20   </metadata>\n\
         \x20   <styling>\n\
         \x20     <style tts:fontStyle=\"normal\" tts:fontWeight=\"normal\" xml:id=\"s1\" \
         tts:color=\"white\" tts:fontFamily=\"Arial\" tts:fontSize=\"100%\"/>\n\
         {styles}\
         \x20   </styling>\n\
         \x20   <layout>\n\
         \x20     <region tts:extent=\"80% 40%\" tts:origin=\"10% 10%\" \
         tts:displayAlign=\"before\" tts:textAlign=\"center\" xml:id=\"topCenter\"/>\n\
         \x20     <region tts:extent=\"80% 40%\" tts:origin=\"10% 50%\" \
         tts:displayAlign=\"after\" tts:textAlign=\"center\" xml:id=\"bottomCenter\"/>\n\
         \x20   </layout>\n\
         \x20 </head>\n\
         \x20 <body>\n\
         \x20   <div style=\"s1\" xml:id=\"d1\">\n\
         {paragraphs}\
         \x20   </div>\n\
         \x20 </body>\n\
         </tt>\n",
        title = escape_xml(&document_title),
    ))
}

impl SubtitleFormat for NetflixTimedText {
    fn extension(&self) -> &str {
        "dfxp"
    }

    fn name(&self) -> &str {
        "Netflix Timed Text"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_extension(file_name, &[".dfxp", ".xml"]) {
            return false;
        }
        let all = lines.join("\n");
        if !all.contains(NETFLIX_MARKER) {
            return false;
        }
        let lowercased = all.to_ascii_lowercase();
        has_ttml_paragraph(&all, &lowercased, Ttml::frame_rate(&all, &lowercased))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_netflix(subtitle, lines)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_netflix(subtitle, &title)
    }
}

/// The document the Japanese profile's writer starts from.
///
/// It is the C# `GetXmlStructure` template: the IMSC 1.1 text profile on a media
/// timebase, at the declared 24 fps with a 1000/1001 multiplier, with the
/// bouten, ruby and horizontalDigit styles and the five regions a Japanese
/// author may use. `{cues}` is where the paragraphs go; the C# writer takes a
/// title and writes nothing of it, so this one does the same.
const JAPANESE_TEMPLATE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<tt xml:lang="ja" xmlns="http://www.w3.org/ns/ttml" ttp:contentProfiles="http://www.w3.org/ns/ttml/profile/imsc1.1/text" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:timeBase="media" ttp:frameRate="24" ttp:frameRateMultiplier="1000 1001" ttp:tickRate="10000000" xmlns:ebutts="urn:ebu:tt:style" xmlns:itts="http://www.w3.org/ns/ttml/profile/imsc1#styling" xmlns:ittp="http://www.w3.org/ns/ttml/profile/imsc1#parameter" xmlns:ittm="http://www.w3.org/ns/ttml/profile/imsc1#metadata" ittp:aspectRatio="16 9">
  <head>
    <styling>
      <initial tts:color="white" tts:fontFamily="proportionalSansSerif" tts:fontSize="100%" tts:rubyReserve="outside" xml:id="initialStyles"/>
      <style tts:shear="16.6667%" xml:id="italic"/>

      <!-- Variants of bouten styles -->
      <style tts:textEmphasis="dot before" xml:id="bouten-dot-before"/>
      <style tts:textEmphasis="dot after" xml:id="bouten-dot-after"/>
      <style tts:textEmphasis="dot outside" xml:id="bouten-dot-outside"/>
      <style tts:textEmphasis="filled circle outside" xml:id="bouten-filled-circle-outside"/>
      <style tts:textEmphasis="open circle outside" xml:id="bouten-open-circle-outside"/>
      <style tts:textEmphasis="open dot outside" xml:id="bouten-open-dot-outside"/>
      <style tts:textEmphasis="filled sesame outside" xml:id="bouten-filled-sesame-outside"/>
      <style tts:textEmphasis="open sesame outside" xml:id="bouten-open-sesame-outside"/>
      <style tts:textEmphasis="auto outside" xml:id="bouten-auto-outside"/>
      <style tts:textEmphasis="auto" xml:id="bouten-auto"/>

      <style tts:textCombine="all" xml:id="horizontalDigit"/>
      <style tts:ruby="base" xml:id="ruby-base"/>
      <style tts:ruby="text" xml:id="ruby-text"/>
      <style tts:ruby="text" xml:id="ruby-text-after"/>
      <style tts:ruby="base" tts:shear="16.6667%" xml:id="ruby-base-italic"/>
      <style tts:ruby="text" tts:shear="16.6667%" xml:id="ruby-text-italic"/>
      <style tts:ruby="container" xml:id="ruby-container"/>
    </styling>
    <layout>
      <region ebutts:multiRowAlign="start" tts:displayAlign="after" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="center" xml:id="bottom-left-justified"/>

      <!-- The top-center row English events use; it is not for Japanese authoring -->
      <region tts:displayAlign="before" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="center" xml:id="top-center-justified"/>

      <!-- Forced narrative events may be placed to mimic on-screen text -->
      <region ebutts:multiRowAlign="end" tts:displayAlign="before" tts:extent="50.000% 50.000%" tts:origin="30.000% 50.000%" tts:textAlign="center" tts:shear="16.6667%" xml:id="force-narrative-example-region"/>

      <region ebutts:multiRowAlign="start" tts:displayAlign="after" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="start" tts:writingMode="tbrl" xml:id="left"/>
      <region ebutts:multiRowAlign="start" tts:displayAlign="before" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="start" tts:writingMode="tbrl" xml:id="right"/>
    </layout>
  </head>
  <body>
    <div>
{cues}    </div>
  </body>
</tt>
"#;

/// The styling the Japanese profile reads off a `<span>`.
#[derive(Default)]
struct JapaneseStyle {
    italic: bool,
    bold: bool,
    underlined: bool,
    font_family: Option<String>,
    color: Option<String>,
    bouten: Option<String>,
    horizontal_digit: bool,
    ruby_container: bool,
    ruby_base: bool,
    ruby_text: bool,
    ruby_text_after: bool,
}

impl JapaneseStyle {
    /// The markup tags this styling becomes, outermost first.
    ///
    /// A sheared ruby base or text carries the italic in its own style name, so
    /// it does not also get an `<i>` around it.
    fn tags(&self) -> Vec<String> {
        let italic_via_ruby = self.italic && (self.ruby_base || self.ruby_text);
        let italic_tag = self.italic && !italic_via_ruby;
        let mut tags = Vec::new();
        if italic_tag {
            tags.push("i".to_string());
        }
        if self.bold {
            tags.push("b".to_string());
        }
        if self.underlined {
            tags.push("u".to_string());
        }
        if let Some(bouten) = &self.bouten {
            tags.push(bouten.clone());
        }
        if self.horizontal_digit {
            tags.push("horizontalDigit".to_string());
        }
        if self.ruby_container {
            tags.push("ruby-container".to_string());
        }
        if self.ruby_base {
            tags.push(if italic_via_ruby {
                "ruby-base-italic".to_string()
            } else {
                "ruby-base".to_string()
            });
        }
        if self.ruby_text {
            tags.push(if self.ruby_text_after {
                "ruby-text-after".to_string()
            } else if italic_via_ruby {
                "ruby-text-italic".to_string()
            } else {
                "ruby-text".to_string()
            });
        }
        tags
    }
}

/// The cue reader of the Japanese profile.
struct JapaneseCue<'a> {
    index: &'a DocumentIndex,
    /// The cue's own paragraph tag, whose style makes the text italic.
    paragraph: &'a str,
}

impl CueStyler for JapaneseCue<'_> {
    fn span_tags(&self, tag: &str) -> Vec<String> {
        japanese_style(self.index, tag).tags()
    }

    fn text_tag(&self) -> Option<&'static str> {
        if japanese_style(self.index, self.paragraph).italic {
            Some("i")
        } else {
            None
        }
    }
}

/// The bouten style name a `tts:textEmphasis` value maps to.
///
/// The profile's vocabulary is fixed; anything outside it still gets an emphasis
/// mark rather than being dropped silently, as the C# does.
fn bouten_style_name(text_emphasis: &str) -> Option<String> {
    let trimmed = text_emphasis.trim();
    if trimmed.is_empty() || trimmed == "none" {
        return None;
    }
    let name = format!(
        "bouten-{}",
        trimmed.split_whitespace().collect::<Vec<_>>().join("-")
    );
    Some(if BOUTEN_STYLES.contains(&name.as_str()) {
        name
    } else {
        "bouten-auto".to_string()
    })
}

/// The style names the profile's own writer uses.
const BOUTEN_STYLES: [&str; 10] = [
    "bouten-dot-before",
    "bouten-dot-after",
    "bouten-dot-outside",
    "bouten-filled-circle-outside",
    "bouten-open-circle-outside",
    "bouten-open-dot-outside",
    "bouten-filled-sesame-outside",
    "bouten-open-sesame-outside",
    "bouten-auto-outside",
    "bouten-auto",
];

/// The tag names `remove_tags` strips.
const JAPANESE_TAGS: [&str; 17] = [
    "bouten-dot-before",
    "bouten-dot-after",
    "bouten-dot-outside",
    "bouten-filled-circle-outside",
    "bouten-open-circle-outside",
    "bouten-open-dot-outside",
    "bouten-filled-sesame-outside",
    "bouten-open-sesame-outside",
    "bouten-auto-outside",
    "bouten-auto",
    "horizontalDigit",
    "ruby-container",
    "ruby-base",
    "ruby-base-italic",
    "ruby-text",
    "ruby-text-after",
    "ruby-text-italic",
];

/// Whether a shear value slants the text.
fn is_shear_set(shear: &str) -> bool {
    let trimmed = shear.trim();
    if trimmed.is_empty() {
        return false;
    }
    match trimmed.trim_end_matches('%').trim().parse::<f64>() {
        Ok(percent) => percent.abs() > 0.001,
        // A value this reader cannot read still slants the text, as the C# does.
        Err(_) => true,
    }
}

/// Apply one of the profile's own style names.
fn apply_known_style_name(name: &str, style: &mut JapaneseStyle) {
    if BOUTEN_STYLES.contains(&name) {
        style.bouten = Some(name.to_string());
        return;
    }
    match name {
        "italic" => style.italic = true,
        "horizontalDigit" => style.horizontal_digit = true,
        "ruby-container" => style.ruby_container = true,
        "ruby-base" => style.ruby_base = true,
        "ruby-base-italic" => {
            style.ruby_base = true;
            style.italic = true;
        }
        "ruby-text" => style.ruby_text = true,
        "ruby-text-italic" => {
            style.ruby_text = true;
            style.italic = true;
        }
        "ruby-text-after" => {
            style.ruby_text = true;
            style.ruby_text_after = true;
        }
        _ => {}
    }
}

/// The document's styles, regions and initial values, built once per load.
///
/// Netflix generates `style0`, `style1` and `region0`, `region1`, so the real
/// styling has to come off the attributes of the referenced nodes; the ids the
/// profile's own writer uses are honoured first so its files round-trip even
/// when their definitions are missing.
struct DocumentIndex {
    styles: HashMap<String, String>,
    regions: HashMap<String, String>,
    initials: Vec<String>,
}

impl DocumentIndex {
    fn build(all: &str) -> Self {
        let mut index = Self {
            styles: HashMap::new(),
            regions: HashMap::new(),
            initials: Vec::new(),
        };
        for (start, end) in start_tags(all, "style") {
            let tag = &all[start..=end];
            if let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) {
                index
                    .styles
                    .entry(id.trim().to_string())
                    .or_insert(tag.to_string());
            }
        }
        for (start, end) in start_tags(all, "region") {
            let tag = &all[start..=end];
            if let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) {
                index
                    .regions
                    .entry(id.trim().to_string())
                    .or_insert(tag.to_string());
            }
        }
        for (start, end) in start_tags(all, "initial") {
            index.initials.push(all[start..=end].to_string());
        }
        index
    }

    /// A style value of one element, following its style references.
    ///
    /// Layout attributes take the document's `initial` values as a fallback;
    /// presentation attributes must not, or the document-wide default colour
    /// and font would end up around every span.
    fn value(&self, tag: &str, name: &str, include_initial: bool) -> Option<String> {
        style_value(&self.styles, &self.initials, tag, name, include_initial)
    }
}

/// The styling a `<span>` of a Japanese document carries.
fn japanese_style(index: &DocumentIndex, tag: &str) -> JapaneseStyle {
    let mut style = JapaneseStyle::default();
    if let Some(references) = attribute(tag, "style") {
        for name in references.split_whitespace() {
            apply_known_style_name(name, &mut style);
        }
    }
    match index.value(tag, "tts:ruby", false).as_deref() {
        Some("container") => style.ruby_container = true,
        Some("base") => style.ruby_base = true,
        Some("text") => {
            style.ruby_text = true;
            if index.value(tag, "tts:rubyPosition", false).as_deref() == Some("after") {
                style.ruby_text_after = true;
            }
        }
        // Grouping wrappers with no text of their own: nothing to mark up.
        _ => {}
    }
    style.bouten = bouten_style_name(
        &index
            .value(tag, "tts:textEmphasis", false)
            .unwrap_or_default(),
    );
    if index.value(tag, "tts:textCombine", false).as_deref() == Some("all") {
        style.horizontal_digit = true;
    }
    // The profile has no tts:fontStyle: a slanted cue is expressed as a shear.
    let italic = index.value(tag, "tts:fontStyle", false).as_deref() == Some("italic")
        || index
            .value(tag, "tts:shear", false)
            .is_some_and(|shear| is_shear_set(&shear));
    if italic {
        style.italic = true;
    }
    if index.value(tag, "tts:fontWeight", false).as_deref() == Some("bold") {
        style.bold = true;
    }
    if index.value(tag, "tts:textDecoration", false).as_deref() == Some("underline") {
        style.underlined = true;
    }
    if let Some(family) = index.value(tag, "tts:fontFamily", false) {
        style.font_family = Some(family);
    }
    if let Some(color) = index.value(tag, "tts:color", false) {
        style.color = Some(color);
    }
    style
}

/// The `{\an}` tag a region name maps to, when the name is the profile's own.
fn ass_style_from_region_name(region: &str) -> Option<&'static str> {
    match region {
        "top-center-justified" => Some("{\\an8}"),
        "force-narrative-example-region" => Some("{\\an5}"),
        "left" => Some("{\\an7}"),
        "right" => Some("{\\an9}"),
        _ => None,
    }
}

/// The `{\an}` tag of a region, by name or by its placement.
///
/// Real Netflix documents name their regions `region0`, `region1`; only files
/// this writer produced use the names above, so the fallback reads the region's
/// attributes and keeps vertical and top/middle placement.
fn ass_style_from_region(region: &str, index: &DocumentIndex) -> String {
    if let Some(anchor) = ass_style_from_region_name(region) {
        return anchor.to_string();
    }
    let Some(tag) = index.regions.get(region) else {
        return String::new();
    };
    let display_align = index
        .value(tag, "tts:displayAlign", true)
        .unwrap_or_else(|| "after".to_string());
    let writing_mode = index
        .value(tag, "tts:writingMode", true)
        .unwrap_or_else(|| "lrtb".to_string());

    if writing_mode.starts_with("tb") {
        // Vertical writing: displayAlign picks a side, not a height. tbrl stacks
        // columns right-to-left, so "before" is the right edge; tblr mirrors it.
        let right_to_left = !writing_mode.starts_with("tblr");
        let at_start = display_align != "after";
        return if right_to_left == at_start {
            "{\\an9}".to_string()
        } else {
            "{\\an7}".to_string()
        };
    }

    let origin_y =
        percent_y(&index.value(tag, "tts:origin", true).unwrap_or_default()).unwrap_or(10.0);
    let extent_y =
        percent_y(&index.value(tag, "tts:extent", true).unwrap_or_default()).unwrap_or(80.0);
    let anchor_y = match display_align.as_str() {
        "before" => origin_y,
        "center" => origin_y + extent_y / 2.0,
        _ => origin_y + extent_y,
    };
    if anchor_y <= 33.0 {
        return "{\\an8}".to_string();
    }
    if anchor_y < 66.0 {
        return "{\\an5}".to_string();
    }
    // The bottom is the default region.
    String::new()
}

/// The region a cue's `{\an}` tag names.
fn region_from_text(text: &str) -> &'static str {
    if text.starts_with("{\\an8") {
        "top-center-justified"
    } else if text.starts_with("{\\an5") {
        "force-narrative-example-region"
    } else if text.starts_with("{\\an4") || text.starts_with("{\\an7") {
        "left"
    } else if text.starts_with("{\\an6") || text.starts_with("{\\an9") {
        "right"
    } else {
        "bottom-left-justified"
    }
}

/// Load a Netflix IMSC 1.1 Japanese document.
fn load_japanese(subtitle: &mut Subtitle, lines: &[String]) -> Result<(), FormatError> {
    let all = lines.join("\n");
    if !all.contains(TTML_NAMESPACE) {
        return Err(FormatError::LoadFailed(
            "the document is not in the TTML namespace".to_string(),
        ));
    }
    if !has_japanese_marker(&all) {
        return Err(FormatError::LoadFailed(
            "the document carries no Japanese profile marker".to_string(),
        ));
    }
    let lowercased = all.to_ascii_lowercase();
    let frame_rate = Ttml::frame_rate(&all, &lowercased);
    let index = DocumentIndex::build(&all);
    let language = root_language(&all).to_string();
    let paragraphs = Paragraphs::scan(&all);
    let paragraph_count = paragraphs.len();
    subtitle.paragraphs.clear();
    subtitle.header = all.clone();

    let mut errors = 0usize;
    let mut previous_end: Option<f64> = None;
    for position in 0..paragraph_count {
        let tag = paragraphs.tag(position);
        let Some(times) = cue_times(tag, frame_rate, previous_end) else {
            errors += 1;
            continue;
        };
        previous_end = Some(times.end);
        let mut text = ass_style_from_region(attribute(tag, "region").unwrap_or("").trim(), &index);
        text.push_str(&read_cue_content(
            paragraphs.content(position),
            &JapaneseCue {
                index: &index,
                paragraph: tag,
            },
        ));
        // The C# `ReadParagraph` trims the tail of the text it read; a trailing
        // `<br/>` is layout, not a fourth line of the cue.
        let text = text.trim_end().to_string();
        if text.trim().is_empty() {
            continue;
        }
        let mut paragraph = Paragraph::new(
            0,
            text,
            TimeCode::new(times.begin),
            TimeCode::new(times.end),
        );
        paragraph.language = attribute(tag, "xml:lang")
            .or_else(|| attribute(tag, "lang"))
            .unwrap_or(&language)
            .to_string();
        paragraph.region = attribute(tag, "region").unwrap_or("").to_string();
        subtitle.paragraphs.push(paragraph);
    }

    for (number, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = number as i32 + 1;
    }
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no Japanese <p> carried a time and text ({errors} skipped)"
        )));
    }
    Ok(())
}

/// Write one cue as a Japanese profile `<p>` element.
fn japanese_paragraph_markup(paragraph: &Paragraph) -> String {
    let region = region_from_text(&paragraph.text);
    let text = without_control_characters(&paragraph.text);
    let text = remove_ssa_tags(&text, false, false);
    let joined = split_lines(&text).join("<br/>");
    let duration = (paragraph.end_time.total_milliseconds()
        - paragraph.start_time.total_milliseconds())
    .clamp(0.0, MAX_TOTAL_MILLIS);
    format!(
        "      <p begin=\"{}\" dur=\"{}\" region=\"{region}\">{}</p>\n",
        format_frames(&paragraph.start_time),
        format_frames(&TimeCode::new(duration)),
        markup_to_ttml(&joined),
    )
}

/// Write a time as the frames form the profile's header declares.
fn format_frames(time: &TimeCode) -> String {
    let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS) as i64;
    let millis = total % 1_000;
    let seconds = total / 1_000 % 60;
    let minutes = total / 60_000 % 60;
    let hours = total / 3_600_000;
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
        milliseconds_to_frames(millis as f64, NTSC_24)
    )
}

/// Turn the editor's markup into the spans the profile writes.
///
/// The profile's vocabulary is `<i>`, its bouten, ruby and horizontalDigit
/// spans and `<br/>`; `<b>`, `<u>` and `<font>` keep their text and lose their
/// tag, as the C# writer does. A `<` that cannot open an element stays text, so
/// a literal `5 < 6` survives instead of taking the line with it.
fn markup_to_ttml(text: &str) -> String {
    let mut output = String::new();
    let mut position = 0usize;
    while position < text.len() {
        let Some(relative) = text[position..].find('<') else {
            output.push_str(&escape_xml(&text[position..]));
            break;
        };
        let start = position + relative;
        output.push_str(&escape_xml(&text[position..start]));
        let Some(end) = find_tag_end(text, start) else {
            output.push_str(&escape_xml("<"));
            position = start + 1;
            continue;
        };
        let inside = text[start + 1..end].trim();
        if !opens_element(inside) {
            // A `<` that cannot open an element is text, as `5 < 6` is.
            output.push_str(&escape_xml("<"));
            position = start + 1;
            continue;
        }
        let closing = inside.starts_with('/');
        let name = tag_local_name(inside);
        match (closing, name.as_str()) {
            (_, "br") => output.push_str("<br/>"),
            (false, "i") => output.push_str("<span style=\"italic\">"),
            (true, "i") => output.push_str("</span>"),
            (false, builtin) if is_profile_style(builtin) => {
                output.push_str(&format!("<span style=\"{builtin}\">"));
            }
            (true, builtin) if is_profile_style(builtin) => output.push_str("</span>"),
            // Anything else keeps its text and loses its tag.
            _ => {}
        }
        position = end + 1;
    }
    output
}

/// Whether a tag name is one of the profile's span styles.
fn is_profile_style(name: &str) -> bool {
    name.starts_with("bouten-") || name == "horizontalDigit" || name.starts_with("ruby-")
}

/// Remove the profile's markup from a text, as the C# `RemoveTags` does.
///
/// A conversion to a format that does not read the ruby, bouten and
/// horizontalDigit tags needs them gone; a conversion to one that does must keep
/// them.
pub fn remove_tags(text: &str) -> String {
    let mut output = text.to_string();
    for tag in JAPANESE_TAGS {
        output = output
            .replace(&format!("<{tag}>"), "")
            .replace(&format!("</{tag}>"), "");
    }
    output
}

/// Serialize a Netflix IMSC 1.1 Japanese document.
fn write_japanese(subtitle: &Subtitle) -> Result<String, FormatError> {
    let mut cues = String::new();
    for paragraph in &subtitle.paragraphs {
        if paragraph.text.trim().is_empty() {
            continue;
        }
        cues.push_str(&japanese_paragraph_markup(paragraph));
    }
    if cues.is_empty() {
        cues.push_str(
            "      <p begin=\"00:00:00:00\" dur=\"00:00:01:00\" \
             region=\"bottom-left-justified\"></p>\n",
        );
    }
    Ok(JAPANESE_TEMPLATE.replace("{cues}", &cues))
}

/// Whether the document carries the Japanese profile's styling markers.
fn has_japanese_marker(all: &str) -> bool {
    let lowercased = all.to_ascii_lowercase();
    let language = lowercased.contains("lang=\"ja\"") || lowercased.contains("lang='ja'");
    let styling = lowercased.contains("bouten-")
        || lowercased.contains("tts:ruby=")
        || lowercased.contains("tts:rubyreserve=");
    language && styling
}

impl SubtitleFormat for NetflixImsc11Japanese {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Netflix IMSC 1.1 Japanese"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_extension(file_name, &[".xml"]) {
            return false;
        }
        let all = lines.join("\n");
        if !has_japanese_marker(&all) {
            return false;
        }
        let lowercased = all.to_ascii_lowercase();
        has_ttml_paragraph(&all, &lowercased, Ttml::frame_rate(&all, &lowercased))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_japanese(subtitle, lines)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_japanese(subtitle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{EbuTtD, Ttml};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(format: &dyn SubtitleFormat, text: &str, file_name: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), file_name)
            .expect("the fixture loads");
        subtitle
    }

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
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

    /// A Netflix Timed Text document in the shape the C# writer produces.
    const NETFLIX_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xml:lang="en">
  <head>
    <metadata>
      <ttm:title>Netflix Subtitle</ttm:title>
    </metadata>
    <styling>
      <style tts:fontStyle="normal" tts:fontWeight="normal" xml:id="s1" tts:color="white" tts:fontFamily="Arial" tts:fontSize="100%"></style>
      <style tts:fontStyle="italic" xml:id="italicStyle"/>
    </styling>
    <layout>
      <region tts:extent="80% 40%" tts:origin="10% 10%" tts:displayAlign="before" tts:textAlign="center" xml:id="topCenter"/>
      <region tts:extent="80% 40%" tts:origin="10% 50%" tts:displayAlign="after" tts:textAlign="center" xml:id="bottomCenter"/>
    </layout>
  </head>
  <body>
    <div style="s1" xml:id="d1">
      <p xml:id="p1" begin="00:00:04.000" end="00:00:06.000" region="bottomCenter">Hello there<br/><span tts:fontStyle="italic">friend</span></p>
      <p xml:id="p2" begin="00:00:07.500" end="00:00:09.250" region="topCenter">Top line</p>
      <p xml:id="p3" begin="00:00:10.000" end="00:00:11.000" region="bottomCenter"><span style="italicStyle">slanted</span> and plain</p>
    </div>
  </body>
</tt>"#;

    /// A plain TTML 1.0 document, with none of the Netflix markers.
    const PLAIN_TTML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:timeBase="media" xml:lang="en">
  <body><div><p begin="00:00:04.000" end="00:00:06.000">Hello there</p></div></body>
</tt>"#;

    /// A document that is XML but carries no TTML at all.
    const PLAIN_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<root><p begin="00:00:04.000">Hello there</p></root>"#;

    /// An EBU-TT-D document, whose profile markers are not Netflix's.
    const EBU_TTD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:ebutts="urn:ebu:tt:style" xmlns:ebuttm="urn:ebu:tt:metadata" ttp:timeBase="media" xml:lang="en">
  <head><metadata><ebuttm:documentMetadata><ebuttm:conformsToStandard>urn:ebu:tt:distribution:2018-04</ebuttm:conformsToStandard></ebuttm:documentMetadata></metadata></head>
  <body><div><p begin="00:00:04.000" end="00:00:06.000"><span>Hello there</span></p></div></body>
</tt>"#;

    /// A Netflix IMSC 1.1 Japanese document in the shape the C# writer produces.
    const JAPANESE_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<tt xml:lang="ja" xmlns="http://www.w3.org/ns/ttml" ttp:contentProfiles="http://www.w3.org/ns/ttml/profile/imsc1.1/text" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:timeBase="media" ttp:frameRate="24" ttp:frameRateMultiplier="1000 1001" ttp:tickRate="10000000" xmlns:ebutts="urn:ebu:tt:style" xmlns:itts="http://www.w3.org/ns/ttml/profile/imsc1#styling" xmlns:ittp="http://www.w3.org/ns/ttml/profile/imsc1#parameter" xmlns:ittm="http://www.w3.org/ns/ttml/profile/imsc1#metadata" ittp:aspectRatio="16 9">
  <head>
    <styling>
      <initial tts:color="white" tts:fontFamily="proportionalSansSerif" tts:fontSize="100%" tts:rubyReserve="outside" xml:id="initialStyles"/>
      <style tts:shear="16.6667%" xml:id="italic"/>
      <style tts:textEmphasis="filled circle outside" xml:id="bouten-filled-circle-outside"/>
      <style tts:textCombine="all" xml:id="horizontalDigit"/>
      <style tts:ruby="container" xml:id="ruby-container"/>
      <style tts:ruby="base" tts:shear="16.6667%" xml:id="ruby-base-italic"/>
      <style tts:ruby="text" xml:id="ruby-text"/>
    </styling>
    <layout>
      <region ebutts:multiRowAlign="start" tts:displayAlign="after" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="center" xml:id="bottom-left-justified"/>
      <region tts:displayAlign="before" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="center" xml:id="top-center-justified"/>
      <region ebutts:multiRowAlign="start" tts:displayAlign="before" tts:extent="80.000% 80.000%" tts:origin="10.000% 10.000%" tts:textAlign="start" tts:writingMode="tbrl" xml:id="right"/>
      <region tts:displayAlign="before" tts:origin="10.000% 10.000%" tts:extent="80.000% 80.000%" xml:id="region0"/>
      <region tts:displayAlign="before" tts:writingMode="tblr" tts:origin="10.000% 10.000%" tts:extent="80.000% 80.000%" xml:id="region1"/>
      <region tts:origin="10.000% 10.000%" tts:extent="80.000% 40.000%" tts:displayAlign="after" xml:id="region2"/>
    </layout>
  </head>
  <body>
    <div>
      <p begin="00:00:06:00" dur="00:00:03:00" region="bottom-left-justified">こんにちは</p>
      <p begin="00:00:10:00" dur="00:00:02:12" region="right"><span style="ruby-container"><span style="ruby-base-italic">成都</span><span style="ruby-text">せいと</span></span></p>
      <p begin="00:00:14:00" dur="00:00:02:00" region="bottom-left-justified" tts:shear="16.6667%">sheared line</p>
      <p begin="00:00:18:00" dur="00:00:02:00" region="bottom-left-justified"><span tts:textEmphasis="filled circle outside">圏点</span>の文</p>
      <p begin="00:00:22:00" dur="00:00:02:00" region="region0"> Prozent</p>
      <p begin="00:00:26:00" dur="00:00:02:00" region="region1">縦書き</p>
      <p begin="00:00:30:00" dur="00:00:02:00" region="region2">中央</p>
      <p begin="00:00:30:00" region="bottom-left-justified">2 < 3 と 4 &#62; 1</p>
    </div>
  </body>
</tt>"#;

    /// A Japanese-language TTML document without the profile's styling.
    const PLAIN_JAPANESE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xml:lang="ja" xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling">
  <body><div><p begin="00:00:04.000" end="00:00:06.000">こんにちは</p></div></body>
</tt>"#;

    #[test]
    fn the_netflix_fixture_reads_times_text_and_the_top_region() {
        let reloaded = load(&NetflixTimedText, NETFLIX_FIXTURE, "netflix.dfxp");
        assert_eq!(reloaded.paragraphs.len(), 3);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            6_000.0
        );
        assert_eq!(reloaded.paragraphs[0].text, "Hello there\n<i>friend</i>");
        assert_eq!(reloaded.paragraphs[0].region, "bottomCenter");
        // The top-center region survives; every other alignment is dropped.
        assert_eq!(reloaded.paragraphs[1].text, "{\\an8}Top line");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            7_500.0
        );
        assert_eq!(reloaded.paragraphs[2].text, "<i>slanted</i> and plain");
        assert_eq!(reloaded.paragraphs[0].language, "en");
    }

    #[test]
    fn the_japanese_fixture_reads_ruby_bouten_shear_and_regions() {
        let reloaded = load(&NetflixImsc11Japanese, JAPANESE_FIXTURE, "netflix.xml");
        assert_eq!(reloaded.paragraphs.len(), 8);
        assert_eq!(reloaded.paragraphs[0].text, "こんにちは");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            6_000.0
        );
        assert_eq!(reloaded.paragraphs[0].language, "ja");
        // The sheared ruby base keeps the italic in its own style name.
        assert_eq!(
            reloaded.paragraphs[1].text,
            "{\\an9}<ruby-container><ruby-base-italic>成都</ruby-base-italic>\
             <ruby-text>せいと</ruby-text></ruby-container>"
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            12_500.5
        );
        // A shear on the paragraph itself makes the whole cue italic.
        assert_eq!(reloaded.paragraphs[2].text, "<i>sheared line</i>");
        assert_eq!(
            reloaded.paragraphs[3].text,
            "<bouten-filled-circle-outside>圏点</bouten-filled-circle-outside>の文"
        );
        // Real region names fall back to the region's own attributes: the
        // three vertical bands, and vertical writing.
        assert_eq!(reloaded.paragraphs[4].text, "{\\an8} Prozent");
        assert_eq!(reloaded.paragraphs[5].text, "{\\an7}縦書き");
        assert_eq!(reloaded.paragraphs[6].text, "{\\an5}中央");
        // A literal angle bracket stays text.
        assert_eq!(reloaded.paragraphs[7].text, "2 < 3 と 4 > 1");
        assert_eq!(
            reloaded.paragraphs[7].end_time.total_milliseconds(),
            33_000.0
        );
    }

    #[test]
    fn a_netflix_document_round_trips_text_times_and_position() {
        let original = subtitle(&[
            ("Hello there\n<i>friend</i>", 4_000.0, 6_000.0),
            ("{\\an8}Top line", 7_500.0, 9_250.0),
        ]);
        let written = NetflixTimedText
            .to_text(&original, String::new())
            .expect("the cues write");
        assert!(
            written.contains("<ttm:title>Netflix Subtitle</ttm:title>"),
            "{written}"
        );
        assert!(
            written.contains("begin=\"00:00:04.000\" end=\"00:00:06.000\""),
            "{written}"
        );
        assert!(written.contains("region=\"topCenter\""), "{written}");
        assert!(written.contains("<br/>"), "{written}");
        assert!(
            written.contains("<span tts:fontStyle=\"italic\">friend</span>"),
            "{written}"
        );
        assert!(!written.contains("{\\an"), "{written}");

        let written_lines = lines(&written);
        assert!(NetflixTimedText.is_mine(&written_lines, "out.dfxp"));
        let reloaded = load(&NetflixTimedText, &written, "out.dfxp");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello there\n<i>friend</i>");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            6_000.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "{\\an8}Top line");
    }

    #[test]
    fn a_japanese_document_round_trips_markup_and_the_declared_frame_rate() {
        let original = subtitle(&[
            ("<i>斜体</i>です", 6_000.0, 9_000.0),
            (
                "<ruby-container><ruby-base>成都</ruby-base><ruby-text>せいと</ruby-text></ruby-container>",
                10_000.0,
                12_000.0,
            ),
        ]);
        let written = NetflixImsc11Japanese
            .to_text(&original, String::new())
            .expect("the cues write");
        // The header declares 24 fps with a 1000/1001 multiplier, so the frames
        // are written at that rate and not at any other.
        assert!(written.contains("ttp:frameRate=\"24\""), "{written}");
        assert!(
            written.contains("ttp:frameRateMultiplier=\"1000 1001\""),
            "{written}"
        );
        assert!(
            written.contains("begin=\"00:00:06:00\" dur=\"00:00:03:00\""),
            "{written}"
        );
        assert!(
            written.contains("region=\"bottom-left-justified\""),
            "{written}"
        );
        assert!(
            written.contains("<span style=\"italic\">斜体</span>"),
            "{written}"
        );
        assert!(
            written
                .contains("<span style=\"ruby-container\"><span style=\"ruby-base\">成都</span>"),
            "{written}"
        );

        let written_lines = lines(&written);
        assert!(NetflixImsc11Japanese.is_mine(&written_lines, "out.xml"));
        let reloaded = load(&NetflixImsc11Japanese, &written, "out.xml");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "<i>斜体</i>です");
        assert_eq!(reloaded.paragraphs[1].text, original.paragraphs[1].text);
        // A value that is not on a frame boundary reads back half a frame off.
        for (index, paragraph) in reloaded.paragraphs.iter().enumerate() {
            let drift = (paragraph.start_time.total_milliseconds()
                - original.paragraphs[index].start_time.total_milliseconds())
            .abs();
            assert!(drift <= (TimeCode::BASE_UNIT / NTSC_24), "{index}: {drift}");
        }
    }

    #[test]
    fn the_writers_use_the_title_and_the_empty_cases() {
        let original = subtitle(&[("Hello", 0.0, 1_000.0)]);
        let written = NetflixTimedText
            .to_text(&original, "Episode 1".to_string())
            .expect("the cue writes");
        assert!(
            written.contains("<ttm:title>Netflix Subtitle for Episode 1</ttm:title>"),
            "{written}"
        );
        assert!(written.contains("xml:lang=\"en\""), "{written}");

        let empty = Subtitle::empty();
        let netflix = NetflixTimedText
            .to_text(&empty, String::new())
            .expect("an empty subtitle still writes a document");
        assert!(
            netflix.contains("<div style=\"s1\" xml:id=\"d1\">"),
            "{netflix}"
        );
        let japanese = NetflixImsc11Japanese
            .to_text(&empty, String::new())
            .expect("an empty subtitle still writes a document");
        assert!(japanese.contains("ttp:timeBase=\"media\""), "{japanese}");
        assert!(japanese.contains("<div>"), "{japanese}");
    }

    #[test]
    fn detection_claims_netflix_documents_and_ignores_the_others() {
        assert!(NetflixTimedText.is_mine(&lines(NETFLIX_FIXTURE), "netflix.dfxp"));
        assert!(NetflixTimedText.is_mine(&lines(NETFLIX_FIXTURE), "netflix.xml"));
        assert!(!NetflixTimedText.is_mine(&lines(NETFLIX_FIXTURE), "netflix.srt"));
        assert!(NetflixImsc11Japanese.is_mine(&lines(JAPANESE_FIXTURE), "netflix.xml"));
        assert!(!NetflixImsc11Japanese.is_mine(&lines(JAPANESE_FIXTURE), "netflix.dfxp"));

        // A plain TTML 1.0 document belongs to the generic handler.
        assert!(!NetflixTimedText.is_mine(&lines(PLAIN_TTML), "plain.xml"));
        assert!(!NetflixImsc11Japanese.is_mine(&lines(PLAIN_TTML), "plain.xml"));
        assert!(Ttml.is_mine(&lines(PLAIN_TTML), "plain.xml"));

        // A plain XML document belongs to nobody.
        assert!(!NetflixTimedText.is_mine(&lines(PLAIN_XML), "plain.xml"));
        assert!(!NetflixImsc11Japanese.is_mine(&lines(PLAIN_XML), "plain.xml"));
        assert!(!Ttml.is_mine(&lines(PLAIN_XML), "plain.xml"));

        // The EBU-TT-D markers are not Netflix markers.
        assert!(!NetflixTimedText.is_mine(&lines(EBU_TTD), "ebu.xml"));
        assert!(!NetflixImsc11Japanese.is_mine(&lines(EBU_TTD), "ebu.xml"));
        assert!(EbuTtD.is_mine(&lines(EBU_TTD), "ebu.xml"));

        // A Japanese document without the profile's styling is plain TTML.
        assert!(!NetflixImsc11Japanese.is_mine(&lines(PLAIN_JAPANESE), "plain.xml"));
        assert!(Ttml.is_mine(&lines(PLAIN_JAPANESE), "plain.xml"));
        // A Netflix document is plain TTML as well, so the generic handler
        // claims it too: these two profiles have to be asked before it.
        assert!(Ttml.is_mine(&lines(NETFLIX_FIXTURE), "netflix.xml"));
        assert!(Ttml.is_mine(&lines(JAPANESE_FIXTURE), "netflix.xml"));
        // EBU-TT-D leaves the Japanese styling to this profile.
        assert!(!EbuTtD.is_mine(&lines(JAPANESE_FIXTURE), "netflix.xml"));

        // A single-quoted language attribute is valid XML too.
        let single = PLAIN_JAPANESE.replace("xml:lang=\"ja\"", "xml:lang='ja'");
        assert!(!NetflixImsc11Japanese.is_mine(&lines(&single), "plain.xml"));
        let styled = JAPANESE_FIXTURE.replace("xml:lang=\"ja\"", "xml:lang='ja'");
        assert!(NetflixImsc11Japanese.is_mine(&lines(&styled), "netflix.xml"));
    }

    #[test]
    fn malformed_and_hostile_documents_do_not_load_or_panic() {
        let cases = [
            "".to_string(),
            "<tt".to_string(),
            "garbage".to_string(),
            NETFLIX_FIXTURE.to_string().replace("00:00:04.000", "oops"),
            "<?xml version=\"1.0\"?>\n<tt xmlns=\"http://www.w3.org/ns/ttml\" \
             xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\">\
             <metadata><ttm:title>Netflix Subtitle</ttm:title></metadata>\
             <body><div><p begin=\"1s\">Hello"
                .to_string(),
            format!(
                "<tt xmlns=\"{TTML_NAMESPACE}\"><body><div>\
                 <p begin=\"999999999999999999h\" end=\"1h\">x</p></div></body></tt>"
            ),
        ];
        for source in cases {
            let mut subtitle = Subtitle::empty();
            let _ = NetflixTimedText.load_subtitle(&mut subtitle, &lines(&source), "bad.xml");
            let _ = NetflixImsc11Japanese.load_subtitle(&mut subtitle, &lines(&source), "bad.xml");
        }
        // A cue with no end and no duration ends three seconds after its start.
        let source = "<tt xmlns=\"http://www.w3.org/ns/ttml\" \
                      xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\"><head><metadata>\
                      <ttm:title>Netflix Subtitle</ttm:title></metadata></head>\
                      <body><div><p begin=\"10s\">No end here</p></div></body></tt>";
        let reloaded = load(&NetflixTimedText, source, "x.xml");
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds()
                - reloaded.paragraphs[0].start_time.total_milliseconds(),
            3_000.0
        );
    }

    #[test]
    fn a_cue_level_style_reaches_only_the_cues_own_text_nodes() {
        let source = format!(
            "<tt xml:lang=\"ja\" xmlns=\"{TTML_NAMESPACE}\" \
             xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" tts:rubyReserve=\"outside\"><body><div>
             <p begin=\"0s\" end=\"1s\" tts:shear=\"16.6667%\">slant \
             <span>plain</span></p></div></body></tt>"
        );
        let reloaded = load(&NetflixImsc11Japanese, &source, "x.xml");
        assert_eq!(reloaded.paragraphs[0].text, "<i>slant </i>plain");
    }

    #[test]
    fn the_alignment_and_placement_helpers_keep_their_edges() {
        // Every alignment but the top-center one is dropped from a cue.
        assert_eq!(strip_alignment_tag("{\\an8}kept"), "{\\an8}kept");
        assert_eq!(strip_alignment_tag("{\\an2}gone"), "gone");
        assert_eq!(strip_alignment_tag("{\\an9}gone"), "gone");
        assert_eq!(strip_alignment_tag("{\\anX}kept"), "{\\anX}kept");
        assert_eq!(strip_alignment_tag("no tag"), "no tag");
        // The writer's own strip takes any of them, but only past the C#'s
        // six-unit floor: a bare `{\an7}` and a two-digit tag both stay.
        assert_eq!(strip_leading_alignment("{\\an8}gone"), "gone");
        assert_eq!(strip_leading_alignment("{\\an1}gone"), "gone");
        assert_eq!(strip_leading_alignment("{\\an7}"), "{\\an7}");
        assert_eq!(strip_leading_alignment("{\\an99}kept"), "{\\an99}kept");
        assert_eq!(strip_leading_alignment("{\\anZ}gone"), "gone");
        // The base loader's own passes: the default alignment goes once, the
        // blank lines collapse to a fixed point.
        assert_eq!(strip_default_alignment("{\\an2}gone"), "gone");
        assert_eq!(strip_default_alignment("{\\an8}kept"), "{\\an8}kept");
        assert_eq!(collapse_blank_lines("a\n\n\nb"), "a\nb");
        assert_eq!(collapse_blank_lines("a\nb"), "a\nb");
        // A region percentage needs both components.
        assert_eq!(percent_y("10.000% 80.000%"), Some(80.0));
        assert_eq!(percent_y("80%"), None);
        assert_eq!(percent_y("10% 10"), None);
        assert_eq!(percent_y("10% x%"), None);
        // Frames are converted at the declared rate and capped below one second.
        assert_eq!(milliseconds_to_frames(0.0, NTSC_24), 0);
        assert_eq!(milliseconds_to_frames(500.0, NTSC_24), 12);
        assert_eq!(milliseconds_to_frames(999.0, NTSC_24), 23);
        assert_eq!(milliseconds_to_frames(-5.0, NTSC_24), 0);
    }

    #[test]
    fn a_style_reference_chain_resolves_and_survives_an_unknown_id() {
        let mut index = DocumentIndex {
            styles: HashMap::new(),
            regions: HashMap::new(),
            initials: Vec::new(),
        };
        index.styles.insert(
            "a".to_string(),
            "<style xml:id=\"a\" tts:color=\"red\"/>".to_string(),
        );
        index.styles.insert(
            "b".to_string(),
            "<style xml:id=\"b\" style=\"a\" tts:fontWeight=\"bold\"/>".to_string(),
        );
        index
            .initials
            .push("<initial tts:fontFamily=\"sansSerif\" xml:id=\"i\"/>".to_string());
        let cue = "<p style=\"b missing\" tts:fontStyle=\"italic\">x</p>";
        // An unknown id in the list does not stop the chain.
        assert_eq!(index.value(cue, "tts:color", false).as_deref(), Some("red"));
        assert_eq!(
            index.value(cue, "tts:fontWeight", false).as_deref(),
            Some("bold")
        );
        // A layout attribute falls back to the initial value.
        assert_eq!(
            index.value(cue, "tts:fontFamily", true).as_deref(),
            Some("sansSerif")
        );
        // A presentation attribute must not.
        assert_eq!(index.value(cue, "tts:fontFamily", false), None);
        assert_eq!(
            index.value(cue, "tts:fontStyle", false).as_deref(),
            Some("italic")
        );
        // A style that references itself stops at the depth bound.
        index.styles.insert(
            "loop".to_string(),
            "<style xml:id=\"loop\" style=\"loop\" tts:color=\"blue\"/>".to_string(),
        );
        assert_eq!(
            index
                .value("<span style=\"loop\">", "tts:color", false)
                .as_deref(),
            Some("blue")
        );
    }

    #[test]
    fn the_writers_keep_a_document_the_reader_takes_back() {
        let original = subtitle(&[
            ("{\\an8}上\n<ruby-base>成都</ruby-base>", 0.0, 2_000.0),
            (
                "bouten <bouten-dot-before>圏点</bouten-dot-before>",
                3_000.0,
                4_000.0,
            ),
        ]);
        for (name, format) in [
            (
                "Netflix Timed Text",
                &NetflixTimedText as &dyn SubtitleFormat,
            ),
            ("Netflix IMSC 1.1 Japanese", &NetflixImsc11Japanese),
        ] {
            let written = format
                .to_text(&original, String::new())
                .expect("the cues write");
            let written_lines = lines(&written);
            assert!(
                format.is_mine(&written_lines, ""),
                "{name} loses its own output"
            );
            let reloaded = load(format, &written, "");
            assert_eq!(reloaded.paragraphs.len(), 2, "{name}");
            assert_eq!(
                reloaded.paragraphs[0].start_time.total_milliseconds(),
                0.0,
                "{name}"
            );
            assert_eq!(
                reloaded.paragraphs[1].start_time.total_milliseconds(),
                3_000.0,
                "{name}"
            );
        }
    }

    #[test]
    fn the_written_documents_are_well_formed_xml() {
        // Every tag the writers open is closed again, in the right order, and a
        // second read of the same document gives the same paragraphs.
        let original = subtitle(&[
            ("{\\an8}上\n<ruby-base>成都</ruby-base>", 0.0, 2_000.0),
            (
                "bouten <bouten-dot-before>圏点</bouten-dot-before>",
                3_000.0,
                4_000.0,
            ),
        ]);
        for (name, format) in [
            (
                "Netflix Timed Text",
                &NetflixTimedText as &dyn SubtitleFormat,
            ),
            ("Netflix IMSC 1.1 Japanese", &NetflixImsc11Japanese),
        ] {
            let written = format
                .to_text(&original, String::new())
                .expect("the cues write");
            assert!(is_well_formed(&written), "{name} leaves unclosed markup");
            let reloaded = load(format, &written, "");
            let again = load(format, &written, "");
            for (index, paragraph) in reloaded.paragraphs.iter().enumerate() {
                assert_eq!(paragraph.text, again.paragraphs[index].text, "{name}");
            }
        }
    }

    /// True when every tag the scan opens is closed again, in the right order.
    fn is_well_formed(document: &str) -> bool {
        let mut open: Vec<String> = Vec::new();
        let mut position = 0usize;
        while let Some(tag) = next_tag(document, position) {
            if tag.local == "?xml" || tag.local.starts_with('!') {
                position = tag.end + 1;
                continue;
            }
            if tag.closing {
                if open.pop().as_deref() != Some(tag.local.as_str()) {
                    return false;
                }
            } else if !tag.self_closing {
                open.push(tag.local.clone());
            }
            position = tag.end + 1;
        }
        open.is_empty()
    }

    #[test]
    fn the_markup_tags_are_removed_for_a_format_that_does_not_read_them() {
        let tagged = "<i>a</i><ruby-container><ruby-base>b</ruby-base>\
                      <ruby-text>c</ruby-text></ruby-container>\
                      <bouten-dot-before>d</bouten-dot-before><horizontalDigit>1</horizontalDigit>";
        // The tags go, the text inside them stays.
        assert_eq!(remove_tags(tagged), "<i>a</i>bcd1");
        assert_eq!(remove_tags("plain text"), "plain text");
    }

    #[test]
    fn hostile_markup_stays_text_and_no_injection_reaches_an_attribute() {
        let hostile = subtitle(&[("</span><script>alert(1)</script>", 0.0, 1_000.0)]);
        let written = NetflixImsc11Japanese
            .to_text(&hostile, String::new())
            .expect("the cue writes");
        // Tags outside the profile's vocabulary lose their tag and keep their
        // text, exactly as the C# writer does.
        assert!(written.contains("alert(1)"), "{written}");
        assert!(!written.contains("<script"), "{written}");
        assert!(!written.contains("</span"), "{written}");

        let with_anchor = subtitle(&[("{\\an7}{\\an8}\\left aligned", 0.0, 1_000.0)]);
        let written = NetflixImsc11Japanese
            .to_text(&with_anchor, String::new())
            .expect("the cue writes");
        assert!(written.contains("region=\"left\""), "{written}");
        assert!(!written.contains("{\\an"), "{written}");
    }

    #[test]
    fn an_ass_header_supplies_the_netflix_font_fallback() {
        let mut source = subtitle(&[("Hello", 0.0, 1_000.0)]);
        source.header = concat!(
            "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\n",
            "Format: Name, Fontname, Fontsize, PrimaryColour, Bold, Italic\n",
            "Style: Default,Arial,20,&H00FFFFFF,-1,0\n",
            "Style: Notes,Courier New,12,&H000000FF,0,-1\n"
        )
        .to_string();
        let written = NetflixTimedText.to_text(&source, String::new()).unwrap();
        assert!(
            written.contains(
                "<style xml:id=\"Default\" tts:fontFamily=\"Arial\" tts:fontWeight=\"bold\" \
                 tts:fontStyle=\"normal\" tts:color=\"#ffffff\" tts:fontSize=\"20\"/>"
            ),
            "{written}"
        );
        assert!(
            written.contains(
                "<style xml:id=\"Notes\" tts:fontFamily=\"Courier New\" tts:fontWeight=\"normal\" \
                 tts:fontStyle=\"italic\" tts:color=\"#ff0000\" tts:fontSize=\"12\"/>"
            ),
            "{written}"
        );
        // A subtitle with no ASS header keeps only the template style.
        let plain = NetflixTimedText
            .to_text(&subtitle(&[("Hi", 0.0, 1_000.0)]), String::new())
            .unwrap();
        assert!(!plain.contains("xml:id=\"Default\""), "{plain}");
    }

    #[test]
    fn hostile_ass_styles_cannot_inject_markup() {
        let mut source = subtitle(&[("Hello", 0.0, 1_000.0)]);
        source.header = concat!(
            "[V4+ Styles]\n",
            "Format: Name, Fontname, Fontsize, PrimaryColour, Bold, Italic\n",
            "Style: <script>,Arial,20,&H00FFFFFF,0,0\n",
            "Style: Safe,Arial\" onload=\"alert(1),20,not-a-colour,0,0\n"
        )
        .to_string();
        let written = NetflixTimedText.to_text(&source, String::new()).unwrap();
        assert!(!written.contains("<script"), "{written}");
        assert!(!written.contains("onload=\"alert(1)\""), "{written}");
        assert!(written.contains("onload=&quot;alert(1)"), "{written}");
        assert!(written.contains("tts:color=\"#ffffff\""), "{written}");
        assert_eq!(ssa_color_to_hex("&H0000FF&"), "#ff0000");
        assert_eq!(ssa_color_to_hex("&H00FF00&"), "#00ff00");
        assert_eq!(ssa_color_to_hex("&H000000FF&"), "#ff0000");
        assert_eq!(ssa_color_to_hex("&H00FF0000&"), "#0000ff");
        assert_eq!(ssa_color_to_hex("nonsense"), "#ffffff");
    }

    #[test]
    fn the_netflix_writer_repairs_malformed_italic_tags() {
        let original = subtitle(&[("<I>hello</I>", 0.0, 1_000.0)]);
        let written = NetflixTimedText.to_text(&original, String::new()).unwrap();
        assert!(
            written.contains("<span tts:fontStyle=\"italic\">hello</span>"),
            "{written}"
        );
        let reloaded = load(&NetflixTimedText, &written, "out.dfxp");
        assert_eq!(reloaded.paragraphs[0].text, "<i>hello</i>");
    }

    #[test]
    fn a_japanese_trailing_forced_break_is_layout_not_a_cue_line() {
        let source = JAPANESE_FIXTURE.replace(
            "region=\"bottom-left-justified\">こんにちは</p>",
            "region=\"bottom-left-justified\">こんにちは<br/></p>",
        );
        let reloaded = load(&NetflixImsc11Japanese, &source, "netflix.xml");
        assert_eq!(reloaded.paragraphs[0].text, "こんにちは");
        assert!(reloaded.paragraphs[1].text.ends_with("</ruby-container>"));
    }

    #[test]
    fn loading_drops_every_leading_anchor_but_the_top_center_one() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xml:lang="en"><head><metadata><ttm:title>Netflix Subtitle</ttm:title></metadata></head><body><div><p begin="1s" end="2s">{\an2}Dropped</p><p begin="2s" end="3s">{\an8}Kept</p><p begin="3s" end="4s">{\an2}{\an2}Once</p></div></body></tt>"#;
        let reloaded = load(&NetflixTimedText, source, "x.dfxp");
        assert_eq!(reloaded.paragraphs.len(), 3);
        assert_eq!(reloaded.paragraphs[0].text, "Dropped");
        assert_eq!(reloaded.paragraphs[1].text, "{\\an8}Kept");
        // The base loader's `{\an2}` pass and the Netflix regex pass each
        // drop one leading tag, so both of these go — as in C#.
        assert_eq!(reloaded.paragraphs[2].text, "Once");
    }

    #[test]
    fn loading_trims_the_cue_and_collapses_its_blank_lines() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xml:lang="en"><head><metadata><ttm:title>Netflix Subtitle</ttm:title></metadata></head><body><div><p begin="1s" end="2s">  Hello  </p><p begin="2s" end="3s">one<br/><br/>two</p></div></body></tt>"#;
        let reloaded = load(&NetflixTimedText, source, "x.dfxp");
        assert_eq!(reloaded.paragraphs.len(), 2);
        // The C# `Trim()` runs after the region anchor is prepended, so the
        // cue's own surrounding space goes.
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        // `<br/><br/>` reaches the text as a blank line, which the C# loader
        // collapses back to a single break.
        assert_eq!(reloaded.paragraphs[1].text, "one\ntwo");
    }

    #[test]
    fn the_japanese_loader_keeps_blank_lines_that_the_netflix_one_collapses() {
        let source = JAPANESE_FIXTURE.replace(
            "region=\"bottom-left-justified\">こんにちは</p>",
            "region=\"bottom-left-justified\">one<br/><br/>two</p>",
        );
        let reloaded = load(&NetflixImsc11Japanese, &source, "netflix.xml");
        // The C# Japanese `ReadParagraph` only trims the tail: no `Trim()` on
        // the head and no blank-line collapse.
        assert_eq!(reloaded.paragraphs[0].text, "one\n\ntwo");

        let netflix = "<tt xmlns=\"http://www.w3.org/ns/ttml\" \
                       xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xml:lang=\"en\">\
                       <head><metadata><ttm:title>Netflix Subtitle</ttm:title></metadata></head>\
                       <body><div><p begin=\"1s\" end=\"2s\">one<br/><br/>two</p></div></body></tt>";
        let reloaded = load(&NetflixTimedText, netflix, "x.dfxp");
        assert_eq!(reloaded.paragraphs[0].text, "one\ntwo");
    }
}
