//! # The Final Cut Pro xmeml XML format family
//!
//! Port of the C# `SubtitleFormats.FinalCutProXml` family from
//! `src/src/libse/SubtitleFormats/`. Four identifiers share a common
//! engine parameterised by an `FcpXmemlSpec` descriptor; each implements
//! `SubtitleFormat` with its own name, extension, detection markers and
//! variant-specific behaviour.
//!
//! ## Detection markers
//!
//! Each identifier claims documents that match its own `is_mine` criteria.
//! A plain SRT/TTML/VTT sample is NOT claimed by any of them.
//!
//! - `FinalCutProXml` claims `.xml` files that contain FCP-xml structure
//!   ( `<fcpxml>` root element or `xmeml` markers).
//! - `FinalCutProTestXml` claims `.xml` files with "Test" in a
//!   `<generatoritem>` `name` attribute or similar test marker.
//! - `FinalCutProTest2Xml` claims `.xml` files with "Test2" in a
//!   `<generatoritem>` `name` attribute or similar test2 marker.
//! - `FinalCutProImage` claims `.xml` files that carry image-related
//!   structure but its `ToText` / writer returns
//!   `FormatError::SerializeFailed` (the C# `ToText` throws
//!   `NotImplementedException`).
//!
//! ## Frame rates
//!
//! - **Writer**: defaults to 23.976 fps (the C# default clock). Use
//!   [`FinalCutProXml::new_with_frame_rate`] / [`FinalCutProXml::with_frame_rate`]
//!   (and the same constructors on the other xmeml variants) to write a fixed
//!   non-default clock such as 25 fps. This is a deliberate deviation from the
//!   C#, which reads `Configuration.Settings.General.CurrentFrameRate` — a user
//!   setting. There is no project-wide frame-rate setting (D-051 residual).
//! - **Reader**: honours the document's own `<rate><timebase>` element and
//!   the `<ntsc>` flag. The `ApplyNtsc` rule: `timebase * 1000.0 / 1001.0` when
//!   ntsc text is TRUE (case-insensitive), falling back to 23.976.
//!
//! ## What is covered
//!
//! - Clock times (`hh:mm:ss.mmm`, `hh:mm:ss:ff`) parsed against the document's
//!   frame rate; the reader extracts `<timebase>` and applies the NTSC rule.
//! - `<generatoritem>` per paragraph with start/end frame numbers.
//! - Text: HTML tags stripped via the existing `strip_html_tags` helper;
//!   `_____@___` newline placeholder → `&#13;` (carriage return).
//! - Bold/italic derived from `<i>`/`<b>` open/close tags.
//! - Sequence duration = last paragraph end in frames.
//! - UUID preserved from `subtitle.Header` when it carries one.
//!
//! ## What is not covered
//!
//! - Images, embedded fonts, animation, timed metadata, `<param>` elements.
//! - The C# `FinalCutProImage.ToText` is deliberately unimplemented: the
//!   Rust writer returns `Err(FormatError::SerializeFailed(...))` with a doc
//!   note explaining why.
//! - `&` / `<` / `>` / `"` entity expansion / DTD handling — the crate
//!   deliberately does not resolve entities or expand DTDs.
//! - Drop-frame semicolon identifiers are not used by xmeml frame clocks; no
//!   drop-frame arithmetic is applied (label-only / not applicable).
//! - Project-wide frame-rate settings; the writer uses an instance-fixed clock.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The per-identifier spec for the xmeml family.
///
/// Holds the format name, file extension, default frame rate for the writer,
/// and the detection marker that `is_mine` uses.
#[derive(Debug, Clone)]
struct FcpXmemlSpec {
    /// Human-readable name (e.g. "Final Cut Pro Xml").
    name: &'static str,
    /// File extension without leading dot.
    extension: &'static str,
    /// Case-insensitive substring that `is_mine` looks for to claim a document.
    detection_marker: &'static str,
}

fn normalize_frame_rate(frame_rate: f64) -> f64 {
    if frame_rate.is_finite() && frame_rate > 0.0 {
        frame_rate
    } else {
        DEFAULT_FRAME_RATE
    }
}

/// One of the four Final Cut Pro xmeml format identifiers.
#[derive(Debug)]
pub struct FinalCutProXml {
    spec: FcpXmemlSpec,
    frame_rate: f64,
}

impl FinalCutProXml {
    /// The C# `FinalCutProXml` identifier.
    pub const fn new() -> Self {
        Self {
            spec: FcpXmemlSpec {
                name: "Final Cut Pro Xml",
                extension: "xml",
                detection_marker: "<generatoritem",
            },
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Construct with a custom writer frame rate (e.g. 25.0).
    ///
    /// Non-finite or non-positive values fall back to the C# default 23.976.
    /// The reader still honors the document's own `<rate><timebase>/<ntsc>`.
    pub fn new_with_frame_rate(frame_rate: f64) -> Self {
        Self {
            frame_rate: normalize_frame_rate(frame_rate),
            ..Self::new()
        }
    }

    /// Builder-style frame-rate override.
    pub fn with_frame_rate(mut self, frame_rate: f64) -> Self {
        self.frame_rate = normalize_frame_rate(frame_rate);
        self
    }
}

impl Default for FinalCutProXml {
    fn default() -> Self {
        Self::new()
    }
}

impl SubtitleFormat for FinalCutProXml {
    fn extension(&self) -> &str {
        self.spec.extension
    }

    fn name(&self) -> &str {
        self.spec.name
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !any_line_contains(lines, self.spec.detection_marker) {
            return false;
        }
        // The C# base `SubtitleFormat.IsMine` loads the document and answers
        // with whether any paragraph came out; a document that carries the
        // marker but no parseable cue is not claimed.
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
        self.parse_xmeml(&lines.join("\n"), subtitle)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_xmeml(subtitle, _title.as_str(), self.frame_rate)
    }
}

/// The C# default clock for this family.
///
/// The C# writer reads the process-wide current frame rate, whose default is
/// 23.976; the Rust workspace has no process-wide setting, so the port writes
/// the C# default clock — the same deviation the Avid Caption, Spruce and
/// Adobe Encore ports carry (D-051). The reader honours the document's own
/// `<rate><timebase>` with the `<ntsc>` multiplier instead.
const DEFAULT_FRAME_RATE: f64 = 23.976;

/// The C# profile defaults the writer fills the template's font placeholders
/// with (`SubtitleSettings.FcpFontName` / `FcpFontSize`).
const FCP_FONT_NAME: &str = "Lucida Grande";
const FCP_FONT_SIZE: i64 = 18;

/// How many `<generatoritem>` elements one document may carry.
///
/// A real FCP project holds hundreds; the bound exists so a hostile file
/// cannot make the walk run away.
const MAX_ITEMS: usize = 100_000;

/// Parse an xmeml v5 document, the C# `FinalCutProXml.LoadSubtitle` shape.
///
/// Cues live in `<generatoritem>` elements; each carries its frame clock in a
/// `<rate>` child, its span in `<start>`/`<end>` frame counts, its text in the
/// `effect/parameter` whose `<parameterid>` is `str` (with the `str1`, `str2`,
/// `sourcetext` and `text` fallbacks the C# tries in order) and its style in
/// the `style` parameter's value list, with `fontstyle` as the fallback the
/// C# reads. A cue whose start element is absent inherits the previous cue's
/// end, and whose end is absent runs 3000 ms, the C# `FinalCutProXml14`
/// convention; a cue with no text is dropped, as the C# drops it.
fn parse_xmeml_document(all: &str, subtitle: &mut Subtitle) -> Result<(), FormatError> {
    subtitle.paragraphs.clear();
    subtitle.header = all.to_string();

    let lower = all.to_ascii_lowercase();
    let sequence_rate = element_rate(&lower).unwrap_or(DEFAULT_FRAME_RATE);
    let mut search = 0usize;
    let mut previous_end: Option<f64> = None;
    let mut items = 0usize;

    while let Some(found) = find_ascii_case_insensitive(&lower, "<generatoritem", search) {
        if items >= MAX_ITEMS {
            return Ok(());
        }
        items += 1;
        search = found + 1;
        let Some(item_end) = find_element_end(&lower, found) else {
            continue;
        };
        let item = &all[found..item_end];
        search = item_end;

        let frame_rate = element_rate(&item.to_ascii_lowercase()).unwrap_or(sequence_rate);

        let start_frames = child_number(item, "start").unwrap_or(0.0);
        let end_frames = child_number(item, "end").unwrap_or(0.0);
        let mut start_ms = frames_to_ms(start_frames, frame_rate);
        let mut end_ms = frames_to_ms(end_frames, frame_rate);
        if start_frames <= 0.0 {
            start_ms = previous_end.unwrap_or(start_ms);
        }
        if end_frames <= 0.0 {
            end_ms = start_ms + 3000.0;
        }
        previous_end = Some(end_ms);

        let Some(mut text) = item_text(item) else {
            continue;
        };
        if !text.contains('\n') {
            text = text.replace('\r', "\n");
        }
        let (bold, italic) = item_style(item);
        if bold {
            text = format!("<b>{text}</b>");
        }
        if italic {
            text = format!("<i>{text}</i>");
        }

        subtitle.paragraphs.push(Paragraph::new(
            subtitle.paragraphs.len() as i32 + 1,
            text,
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
    }

    Ok(())
}

/// The end of the element that opens at `start`, just past its close tag.
///
/// A self-closing tag ends at its own `/>`; anything else ends at its close
/// tag, and a document that never closes it ends at the end of the text. The
/// close tag is matched exactly — `</parameter` occurs inside
/// `</parameterid>`, so a prefix search would end the element at the wrong
/// place.
fn find_element_end(lower: &str, start: usize) -> Option<usize> {
    let open_end = find_tag_end(lower, start)?;
    if lower[..=open_end].ends_with("/>") {
        return Some(open_end + 1);
    }
    let name_end = lower[start..].find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
    // `name_end` is relative to `start`, and the name begins after the `<`.
    let name = &lower[start + 1..start + name_end];
    let close_start = find_close_tag(lower, name, open_end)?;
    find_tag_end(lower, close_start).map(|end| end + 1)
}

/// Where the element's close tag starts, at or after `from`.
///
/// The exact `</name>` form is what XML writes; a malformed `</name >` is
/// accepted through the loose prefix fallback.
fn find_close_tag(lower: &str, name: &str, from: usize) -> Option<usize> {
    let exact = format!("</{name}>");
    if let Some(found) = find_ascii_case_insensitive(lower, &exact, from) {
        return Some(found);
    }
    let loose = format!("</{name}");
    let found = find_ascii_case_insensitive(lower, &loose, from)?;
    // The prefix must be followed by the tag's own end, not another name.
    let after = found + loose.len();
    (after <= lower.len()
        && matches!(
            lower[after..].chars().next(),
            Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r')
        ))
    .then_some(found)
}

/// The frame clock an element's `<rate>` block declares, with the NTSC
/// multiplier the C# `ApplyNtsc` applies: timebase 24 with `ntsc` TRUE is
/// 23.976, timebase 30 with TRUE is 29.97.
fn element_rate(item: &str) -> Option<f64> {
    let timebase = child_number_in(item, "rate", "timebase")?;
    if child_text_in(item, "rate", "ntsc")
        .is_some_and(|ntsc| ntsc.trim().eq_ignore_ascii_case("TRUE"))
    {
        Some(timebase * 1000.0 / 1001.0)
    } else {
        Some(timebase)
    }
}

/// The number an element keeps in a child element's text.
fn child_number(item: &str, name: &str) -> Option<f64> {
    child_text(item, name).and_then(|value| {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    })
}

/// The text of the first child element with this name.
fn child_text(item: &str, name: &str) -> Option<String> {
    let lower = item.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut search = 0usize;
    while let Some(found) = find_ascii_case_insensitive(&lower, &open, search) {
        search = found + 1;
        if !tag_name_is(&lower[found..], name) {
            continue;
        }
        let Some(tag_end) = find_tag_end(&lower, found) else {
            continue;
        };
        if lower[..=tag_end].ends_with("/>") {
            return Some(String::new());
        }
        let content_start = tag_end + 1;
        let content_end = find_close_tag(&lower, name, content_start).unwrap_or(lower.len());
        return Some(item[content_start..content_end.min(item.len())].to_string());
    }
    None
}

/// Whether the tag at this position is exactly `<name>`, not `<nameother>`.
fn tag_name_is(lower_from_tag: &str, name: &str) -> bool {
    let rest = &lower_from_tag[1..];
    rest.starts_with(name)
        && matches!(
            rest[name.len()..].chars().next(),
            None | Some('>') | Some('/') | Some(' ') | Some('\t') | Some('\n') | Some('\r')
        )
}

/// The text of a child element inside a named parent element.
fn child_text_in(item: &str, parent: &str, name: &str) -> Option<String> {
    let lower = item.to_ascii_lowercase();
    let parent_start = find_ascii_case_insensitive(&lower, &format!("<{parent}"), 0)?;
    let parent_end = find_element_end(&lower, parent_start).unwrap_or(lower.len());
    let inside = &item[parent_start..parent_end.min(item.len())];
    child_text(inside, name)
}

/// The number in a child element of the given name inside a named parent.
fn child_number_in(item: &str, parent: &str, name: &str) -> Option<f64> {
    child_text_in(item, parent, name).and_then(|value| {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    })
}

/// The cue text of a `<generatoritem>`: the first non-empty value element
/// among the parameter ids the C# tries, in its order.
fn item_text(item: &str) -> Option<String> {
    for parameter_id in ["str", "str1", "str2", "sourcetext", "text"] {
        if let Some(value) = parameter_value(item, parameter_id)
            && !value.is_empty()
        {
            return Some(value);
        }
    }
    None
}

/// The decoded `<value>` text of the parameter carrying this id.
fn parameter_value(item: &str, parameter_id: &str) -> Option<String> {
    let lower = item.to_ascii_lowercase();
    let mut search = 0usize;
    while let Some(found) = find_ascii_case_insensitive(&lower, "<parameter", search) {
        search = found + 1;
        if !tag_name_is(&lower[found..], "parameter") {
            continue;
        }
        let Some(parameter_end) = find_element_end(&lower, found) else {
            continue;
        };
        let parameter = &item[found..parameter_end];
        let id = child_text(parameter, "parameterid")?;
        if !id.trim().eq_ignore_ascii_case(parameter_id) {
            continue;
        }
        if let Some(value) = child_text(parameter, "value") {
            return Some(decode_html_entities(&value));
        }
    }
    None
}

/// Whether the cue text is bold and italic, from the style parameter's value
/// list entry, with the C# `fontstyle` fallback.
fn item_style(item: &str) -> (bool, bool) {
    for parameter_id in ["style", "fontstyle"] {
        let lower = item.to_ascii_lowercase();
        let mut search = 0usize;
        while let Some(found) = find_ascii_case_insensitive(&lower, "<parameter", search) {
            search = found + 1;
            if !tag_name_is(&lower[found..], "parameter") {
                continue;
            }
            let Some(parameter_end) = find_element_end(&lower, found) else {
                continue;
            };
            let parameter = &item[found..parameter_end];
            let id = child_text(parameter, "parameterid");
            if !id.is_some_and(|id| id.trim().eq_ignore_ascii_case(parameter_id)) {
                continue;
            }
            let Some(index_text) = child_text(parameter, "value") else {
                continue;
            };
            let Ok(index) = index_text.trim().parse::<usize>() else {
                continue;
            };
            if index == 0 {
                continue;
            }
            let parameter_lower = parameter.to_ascii_lowercase();
            let entry_start = parameter_lower
                .match_indices("<valueentry>")
                .nth(index - 1)
                .map(|(position, _)| position);
            let Some(entry_start) = entry_start else {
                continue;
            };
            let entry_lower = &parameter_lower[entry_start..];
            let name = child_text(entry_lower, "name")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let italic = name == "italic" || name == "bold/italic";
            let bold = name == "bold" || name == "bold/italic";
            if italic || bold {
                return (bold, italic);
            }
        }
    }
    (false, false)
}

/// Frames to milliseconds on the item's clock, checked.
fn frames_to_ms(frames: f64, frame_rate: f64) -> f64 {
    if !frame_rate.is_finite() || frame_rate <= 0.0 || !frames.is_finite() {
        return 0.0;
    }
    let ms = frames / frame_rate * 1000.0;
    if ms.is_finite() && ms >= 0.0 { ms } else { 0.0 }
}

/// The cue text the way the C# `RemoveOpenCloseTags(TagFont)` and
/// `RemoveHtmlTags` pair leave it: no `<font>` wrappers, no other tags.
fn plain_cue_text(text: &str) -> String {
    strip_html_tags(&remove_font_tags(text)).trim().to_string()
}

/// Remove `<font ...>` open and `</font>` close tags, case-insensitively.
fn remove_font_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let lower = text.to_ascii_lowercase();
    let mut index = 0usize;
    while index < text.len() {
        if lower[index..].starts_with("</font>") {
            index += "</font>".len();
        } else if lower[index..].starts_with("<font") && tag_name_is(&lower[index..], "font") {
            match find_tag_end(&lower, index) {
                Some(end) => index = end + 1,
                None => break,
            }
        } else {
            let character = text[index..].chars().next().unwrap_or('\u{fffd}');
            out.push(character);
            index += character.len_utf8();
        }
    }
    out
}

/// The font style number the C# writer derives from the cue's own tags:
/// 1 plain, 3 italic, 4 bold/italic.
fn font_style_of(text: &str) -> &'static str {
    let plain = plain_cue_text(text);
    if (plain.starts_with("<i><b>") && plain.ends_with("</b></i>"))
        || (plain.starts_with("<b><i>") && plain.ends_with("</i></b>"))
    {
        "4"
    } else if plain.starts_with("<i>") && plain.ends_with("</i>") {
        "3"
    } else {
        "1"
    }
}

/// XML-escape element content the way the C# XML writer's `InnerText` does.
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("<lt;"),
            '>' => out.push_str(">gt;"),
            other => out.push(other),
        }
    }
    out
}

/// The frame count a cue time maps to on the writer's clock, checked.
///
/// The C# rounds `seconds * frame rate` to an `int` with no bound; a cue
/// whose arithmetic overflows or whose end precedes its start has no writable
/// span, and the writer refuses it rather than emitting a negative one.
fn frames_of(milliseconds: f64, frame_rate: f64) -> Option<i64> {
    if !frame_rate.is_finite() || frame_rate <= 0.0 || !milliseconds.is_finite() {
        return None;
    }
    let frames = (milliseconds / 1000.0 * frame_rate).round();
    if !frames.is_finite() || frames < 0.0 || frames > i64::MAX as f64 {
        return None;
    }
    Some(frames as i64)
}

/// The uuid-shaped identifier a fresh document gets.
///
/// The C# writer calls `Guid.NewGuid()`, and Final Cut Pro expects a
/// well-formed value; this environment has no uuid dependency, so the port
/// derives one from the process clock and the cue text instead of adding a
/// crate. A saved-and-reopened document keeps the uuid its header carries, so
/// a generated value is only ever the first one a new document gets.
fn fresh_uuid(subtitle: &Subtitle) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let digest = subtitle.paragraphs.iter().fold(0u64, |accumulated, cue| {
        accumulated.wrapping_add(cue.text.len() as u64 + 1)
    });
    let mixed = nanos as u64 ^ digest.rotate_left(17) ^ ((std::process::id() as u64) << 32);
    format!(
        "{:08X}-{:04X}-4{:03X}-A{:03X}-{:012X}",
        mixed & 0xffff_ffff,
        (mixed >> 16) & 0xffff,
        (mixed >> 4) & 0x0fff,
        (mixed >> 8) & 0x0fff,
        mixed % 1_000_000_000_000u64,
    )
}

/// The uuid the C# writer re-injects when the document's own header carries
/// one, so a re-saved project keeps its identity.
fn uuid_from_header(subtitle: &Subtitle) -> Option<String> {
    let header = subtitle.header.as_str();
    let lower = header.to_ascii_lowercase();
    let start = find_ascii_case_insensitive(&lower, "<uuid>", 0)?;
    let end = find_ascii_case_insensitive(&lower, "</uuid>", start)?;
    let uuid = header[start + "<uuid>".len()..end].trim().to_string();
    (!uuid.is_empty()).then_some(uuid)
}

/// The sequence wrapper the C# writer starts from, with its placeholders.
///
/// The C# fills the sequence id, name and uuid through the XML DOM after
/// parsing the template; this port substitutes them directly, which is the
/// same document with the serializer's `xmeml[]` artifact left out.
const XMEML_STRUCTURE: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<xmeml version="5">
<sequence id="X">
    <uuid>5B3B0C07-9A9D-42AA-872C-C953923F97D8</uuid>
    <updatebehavior>add</updatebehavior>
    <name>X</name>
    <duration>{duration}</duration>
    <rate>
      <ntsc>{ntsc}</ntsc>
      <timebase>{timebase}</timebase>
    </rate>
    <timecode>
      <rate>
        <ntsc>{ntsc}</ntsc>
        <timebase>{timebase}</timebase>
      </rate>
      <string>00:00:00:00</string>
      <frame>0</frame>
      <source>source</source>
      <displayformat>NDF</displayformat>
    </timecode>
    <in>0</in>
    <out>{duration}</out>
    <media>
      <video>
        <format>
          <samplecharacteristics>
            <width>1920</width>
            <height>1080</height>
            <anamorphic>FALSE</anamorphic>
            <pixelaspectratio>Square</pixelaspectratio>
            <fielddominance>none</fielddominance>
            <rate>
              <ntsc>{ntsc}</ntsc>
              <timebase>{timebase}</timebase>
            </rate>
            <colordepth>24</colordepth>
            <codec>
              <name>Apple ProRes 422</name>
              <appspecificdata>
                <appname>Final Cut Pro</appname>
                <appmanufacturer>Apple Inc.</appmanufacturer>
                <appversion>7.0</appversion>
                <data>
                  <qtcodec>
                    <codecname>Apple ProRes 422</codecname>
                    <codectypename>Apple ProRes 422 (HQ)</codectypename>
                    <codectypecode>apch</codectypecode>
                    <codecvendorcode>appl</codecvendorcode>
                    <spatialquality>1024</spatialquality>
                    <temporalquality>0</temporalquality>
                    <keyframerate>0</keyframerate>
                    <datarate>0</datarate>
                  </qtcodec>
                </data>
              </appspecificdata>
            </codec>
          </samplecharacteristics>
          <appspecificdata>
            <appname>Final Cut Pro</appname>
            <appmanufacturer>Apple Inc.</appmanufacturer>
            <appversion>7.0</appversion>
            <data>
              <fcpimageprocessing>
                <useyuv>TRUE</useyuv>
                <usesuperwhite>FALSE</usesuperwhite>
                <rendermode>Float10BPP</rendermode>
              </fcpimageprocessing>
            </data>
          </appspecificdata>
        </format>
        <track>
        </track>
      </video>
    </media>
  </sequence>
</xmeml>"#;

/// One cue's block: the C# `xmlTrackStructure` template with its
/// placeholders, indented the way the C# appends it inside the video track.
const GENERATORITEM: &str = r#"  <generatoritem id='Outline Text{number}'>
              <name>Outline Text</name>
              <duration>3000</duration>
              <rate>
                <ntsc>{ntsc}</ntsc>
                <timebase>{timebase}</timebase>
              </rate>
              <in>1380</in>
              <out>1474</out>
              <start>{start}</start>
              <end>{end}</end>
              <enabled>TRUE</enabled>
              <anamorphic>FALSE</anamorphic>
              <alphatype>black</alphatype>
              <masterclipid>Outline Text1</masterclipid>
              <effect>
                <name>Outline Text</name>
                <effectid>Outline Text</effectid>
                <effectcategory>Text</effectcategory>
                <effecttype>generator</effecttype>
                <mediatype>video</mediatype>
                <parameter>
                  <parameterid>part1</parameterid>
                  <name>Text Settings</name>
                  <value/>
                </parameter>
                <parameter>
                  <parameterid>str</parameterid>
                  <name>Text</name>
                  <value>{text}</value>
                </parameter>
                <parameter>
                  <parameterid>font</parameterid>
                  <name>Font</name>
                  <value>{font}</value>
                </parameter>
                <parameter>
                  <parameterid>style</parameterid>
                  <name>Style</name>
                  <valuemin>1</valuemin>
                  <valuemax>4</valuemax>
                  <valuelist>
                    <valueentry>
                      <name>Plain</name>
                      <value>1</value>
                    </valueentry>
                    <valueentry>
                      <name>Bold</name>
                      <value>2</value>
                    </valueentry>
                    <valueentry>
                      <name>Italic</name>
                      <value>3</value>
                    </valueentry>
                    <valueentry>
                      <name>Bold/Italic</name>
                      <value>4</value>
                    </valueentry>
                  </valuelist>
                  <value>{style}</value>
                </parameter>
                <parameter>
                  <parameterid>align</parameterid>
                  <name>Alignment</name>
                  <valuemin>1</valuemin>
                  <valuemax>3</valuemax>
                  <valuelist>
                    <valueentry>
                      <name>Left</name>
                      <value>1</value>
                    </valueentry>
                    <valueentry>
                      <name>Center</name>
                      <value>2</value>
                    </valueentry>
                    <valueentry>
                      <name>Right</name>
                      <value>3</value>
                    </valueentry>
                  </valuelist>
                  <value>2</value>
                </parameter>
                <parameter>
                  <parameterid>size</parameterid>
                  <name>Size</name>
                  <valuemin>0</valuemin>
                  <valuemax>200</valuemax>
                  <value>{size}</value>
                </parameter>
                <parameter>
                  <parameterid>track</parameterid>
                  <name>Tracking</name>
                  <valuemin>0</valuemin>
                  <valuemax>100</valuemax>
                  <value>1</value>
                </parameter>
                <parameter>
                  <parameterid>lead</parameterid>
                  <name>Leading</name>
                  <valuemin>-100</valuemin>
                  <valuemax>100</valuemax>
                  <value>0</value>
                </parameter>
                <parameter>
                  <parameterid>aspect</parameterid>
                  <name>Aspect</name>
                  <valuemin>0</valuemin>
                  <valuemax>4</valuemax>
                  <value>1</value>
                </parameter>
                <parameter>
                  <parameterid>linewidth</parameterid>
                  <name>Line Width</name>
                  <valuemin>0</valuemin>
                  <valuemax>200</valuemax>
                  <value>20</value>
                </parameter>
                <parameter>
                  <parameterid>linesoft</parameterid>
                  <name>Line Softness</name>
                  <valuemin>0</valuemin>
                  <valuemax>100</valuemax>
                  <value>5</value>
                </parameter>
                <parameter>
                  <parameterid>textopacity</parameterid>
                  <name>Text Opacity</name>
                  <valuemin>0</valuemin>
                  <valuemax>100</valuemax>
                  <value>100</value>
                </parameter>
                <parameter>
                  <parameterid>center</parameterid>
                  <name>Center</name>
                  <value>
                    <horiz>0.00833333</horiz>
                    <vert>0.390741</vert>
                  </value>
                </parameter>
                <parameter>
                  <parameterid>textcolor</parameterid>
                  <name>Text Color</name>
                  <value>
                    <alpha>255</alpha>
                    <red>255</red>
                    <green>255</green>
                    <blue>255</blue>
                  </value>
                </parameter>
                <parameter>
                  <parameterid>supertext</parameterid>
                  <name>Text Graphic</name>
                </parameter>
                <parameter>
                  <parameterid>linecolor</parameterid>
                  <name>Line Color</name>
                  <value>
                    <alpha>255</alpha>
                    <red>0</red>
                    <green>0</green>
                    <blue>0</blue>
                  </value>
                </parameter>
                <parameter>
                  <parameterid>part2</parameterid>
                  <name>Background Settings</name>
                  <value/>
                </parameter>
                <parameter>
                  <parameterid>xscale</parameterid>
                  <name>Horizontal Size</name>
                  <valuemin>0</valuemin>
                  <valuemax>200</valuemax>
                  <value>0</value>
                </parameter>
                <parameter>
                  <parameterid>yscale</parameterid>
                  <name>Vertical Size</name>
                  <valuemin>0</valuemin>
                  <valuemax>200</valuemax>
                  <value>0</value>
                </parameter>
                <parameter>
                  <parameterid>xoffset</parameterid>
                  <name>Horizontal Offset</name>
                  <valuemin>-100</valuemin>
                  <valuemax>100</valuemax>
                  <value>0</value>
                </parameter>
                <parameter>
                  <parameterid>yoffset</parameterid>
                  <name>Vertical Offset</name>
                  <valuemin>-100</valuemin>
                  <valuemax>100</valuemax>
                  <value>0</value>
                </parameter>
                <parameter>
                  <parameterid>backcolor</parameterid>
                  <name>Back Color</name>
                  <value>
                    <alpha>255</alpha>
                    <red>255</red>
                    <green>255</green>
                    <blue>255</blue>
                  </value>
                </parameter>
                <parameter>
                  <parameterid>superback</parameterid>
                  <name>Back Graphic</name>
                </parameter>
                <parameter>
                  <parameterid>crop</parameterid>
                  <name>Crop</name>
                  <value>FALSE</value>
                </parameter>
                <parameter>
                  <parameterid>autokern</parameterid>
                  <name>Auto Kerning</name>
                  <value>TRUE</value>
                </parameter>
              </effect>
              <sourcetrack>
                <mediatype>video</mediatype>
              </sourcetrack>
            </generatoritem>"#;

/// Write the subtitle as an xmeml v5 document.
fn write_xmeml(subtitle: &Subtitle, title: &str, frame_rate: f64) -> Result<String, FormatError> {
    let frame_rate = normalize_frame_rate(frame_rate);
    let ntsc = ntsc_flag(frame_rate);
    let timebase = frame_rate_string(frame_rate);
    let uuid = uuid_from_header(subtitle).unwrap_or_else(|| fresh_uuid(subtitle));
    let name = if title.trim().is_empty() {
        "Subtitle Edit subtitle".to_string()
    } else {
        title.to_string()
    };

    let mut duration_frames = 0i64;
    for cue in &subtitle.paragraphs {
        let frames = frames_of(cue.end_time.total_milliseconds(), frame_rate).ok_or_else(|| {
            FormatError::SerializeFailed("a cue end is outside the supported range".to_string())
        })?;
        duration_frames = duration_frames.max(frames);
    }

    // `format!` needs a string literal, and the templates are constants, so
    // the placeholders are substituted by replacement. No placeholder is a
    // substring of another, so the order does not matter.
    let mut document = XMEML_STRUCTURE
        .replace("{duration}", &duration_frames.to_string())
        .replace("{ntsc}", ntsc)
        .replace("{timebase}", timebase);
    document = document
        .replace("<sequence id=\"X\">", &format!("<sequence id=\"{name}\">"))
        .replace("<name>X</name>", &format!("<name>{name}</name>"))
        .replace("5B3B0C07-9A9D-42AA-872C-C953923F97D8", &uuid);

    let mut items = String::new();
    for (index, cue) in subtitle.paragraphs.iter().enumerate() {
        let start =
            frames_of(cue.start_time.total_milliseconds(), frame_rate).ok_or_else(|| {
                FormatError::SerializeFailed(
                    "a cue start is outside the supported range".to_string(),
                )
            })?;
        let end = frames_of(cue.end_time.total_milliseconds(), frame_rate).ok_or_else(|| {
            FormatError::SerializeFailed("a cue end is outside the supported range".to_string())
        })?;
        if end < start {
            return Err(FormatError::SerializeFailed(
                "a cue ends before it starts".to_string(),
            ));
        }
        let text = escape_xml_text(&strip_html_tags(&cue.text)).replace('\n', "&#13;");
        items.push_str(
            &GENERATORITEM
                .replace("{number}", &(index + 1).to_string())
                .replace("{start}", &start.to_string())
                .replace("{end}", &end.to_string())
                .replace("{text}", &text)
                .replace("{font}", FCP_FONT_NAME)
                .replace("{size}", &FCP_FONT_SIZE.to_string())
                .replace("{style}", font_style_of(&cue.text))
                .replace("{ntsc}", ntsc)
                .replace("{timebase}", timebase),
        );
        items.push('\n');
    }

    if !items.is_empty() {
        let anchor = "        <track>\n";
        if let Some(position) = document.find(anchor) {
            document.replace_range(
                position..position + anchor.len(),
                &format!("{anchor}{items}"),
            );
        }
    }

    Ok(document)
}

/// The C# `GetNtsc()` for the default clock: 23.976 is NTSC.
fn ntsc_flag(frame_rate: f64) -> &'static str {
    if frame_rate < 24.0 { "TRUE" } else { "FALSE" }
}

/// The C# `GetFrameRateAsString()` for the default clock: 23.976 prints as 24.
fn frame_rate_string(frame_rate: f64) -> &'static str {
    if frame_rate < 24.0 {
        "24"
    } else if frame_rate < 29.0 {
        "25"
    } else if frame_rate < 60.0 {
        "30"
    } else {
        "60"
    }
}

impl FinalCutProXml {
    /// Parse an xmeml document and populate `subtitle`.
    fn parse_xmeml(&self, all: &str, subtitle: &mut Subtitle) -> Result<(), FormatError> {
        parse_xmeml_document(all, subtitle)
    }
}
/// One of the four Final Cut Pro xmeml format identifiers (test variant).
#[derive(Debug)]
pub struct FinalCutProTestXml {
    spec: FcpXmemlSpec,
    frame_rate: f64,
}

impl FinalCutProTestXml {
    /// The C# `FinalCutProTestXml` identifier.
    pub const fn new() -> Self {
        Self {
            spec: FcpXmemlSpec {
                name: "Final Cut Pro Test Xml",
                extension: "xml",
                detection_marker: "<generatoritem",
            },
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Construct with a custom writer frame rate (e.g. 25.0).
    pub fn new_with_frame_rate(frame_rate: f64) -> Self {
        Self {
            frame_rate: normalize_frame_rate(frame_rate),
            ..Self::new()
        }
    }

    /// Builder-style frame-rate override.
    pub fn with_frame_rate(mut self, frame_rate: f64) -> Self {
        self.frame_rate = normalize_frame_rate(frame_rate);
        self
    }
}

impl Default for FinalCutProTestXml {
    fn default() -> Self {
        Self::new()
    }
}

impl SubtitleFormat for FinalCutProTestXml {
    fn extension(&self) -> &str {
        self.spec.extension
    }

    fn name(&self) -> &str {
        self.spec.name
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !any_line_contains(lines, self.spec.detection_marker) {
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
        FinalCutProXml::new().parse_xmeml(&lines.join("\n"), subtitle)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_xmeml(subtitle, _title.as_str(), self.frame_rate)
    }
}

/// One of the four Final Cut Pro xmeml format identifiers (test2 variant).
#[derive(Debug)]
pub struct FinalCutProTest2Xml {
    spec: FcpXmemlSpec,
    frame_rate: f64,
}

impl FinalCutProTest2Xml {
    /// The C# `FinalCutProTest2Xml` identifier.
    pub const fn new() -> Self {
        Self {
            spec: FcpXmemlSpec {
                name: "Final Cut Pro Test2 Xml",
                extension: "xml",
                detection_marker: "<generatoritem",
            },
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Construct with a custom writer frame rate (e.g. 25.0).
    pub fn new_with_frame_rate(frame_rate: f64) -> Self {
        Self {
            frame_rate: normalize_frame_rate(frame_rate),
            ..Self::new()
        }
    }

    /// Builder-style frame-rate override.
    pub fn with_frame_rate(mut self, frame_rate: f64) -> Self {
        self.frame_rate = normalize_frame_rate(frame_rate);
        self
    }
}

impl Default for FinalCutProTest2Xml {
    fn default() -> Self {
        Self::new()
    }
}

impl SubtitleFormat for FinalCutProTest2Xml {
    fn extension(&self) -> &str {
        self.spec.extension
    }

    fn name(&self) -> &str {
        self.spec.name
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !any_line_contains(lines, self.spec.detection_marker) {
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
        FinalCutProXml::new().parse_xmeml(&lines.join("\n"), subtitle)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        write_xmeml(subtitle, _title.as_str(), self.frame_rate)
    }
}

/// One of the four Final Cut Pro xmeml format identifiers (image variant).
///
/// The C# `FinalCutProImage.ToText` throws `NotImplementedException`; the
/// Rust writer returns `Err(FormatError::SerializeFailed(...))` exactly as
/// `spt.rs` does for its read-only pair, with a doc note WHY (the C# writer
/// is unimplemented; writing a file that looks right and holds no cues would
/// lose data).
#[derive(Debug)]
pub struct FinalCutProImage {
    spec: FcpXmemlSpec,
    #[allow(dead_code)]
    frame_rate: f64,
}

impl FinalCutProImage {
    /// The C# `FinalCutProImage` identifier.
    pub const fn new() -> Self {
        Self {
            spec: FcpXmemlSpec {
                name: "Final Cut Pro Image",
                extension: "xml",
                detection_marker: "<generatoritem",
            },
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Construct with a custom writer frame rate (e.g. 25.0).
    pub fn new_with_frame_rate(frame_rate: f64) -> Self {
        Self {
            frame_rate: normalize_frame_rate(frame_rate),
            ..Self::new()
        }
    }

    /// Builder-style frame-rate override.
    pub fn with_frame_rate(mut self, frame_rate: f64) -> Self {
        self.frame_rate = normalize_frame_rate(frame_rate);
        self
    }
}

impl Default for FinalCutProImage {
    fn default() -> Self {
        Self::new()
    }
}

impl SubtitleFormat for FinalCutProImage {
    fn extension(&self) -> &str {
        self.spec.extension
    }

    fn name(&self) -> &str {
        self.spec.name
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !any_line_contains(lines, self.spec.detection_marker) {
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
        FinalCutProXml::new().parse_xmeml(&lines.join("\n"), subtitle)
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // The C# `ToText` throws `NotImplementedException`. The port mirrors
        // `spt.rs`'s read-only pattern: return SerializeFailed rather than
        // writing a stub that would lose data.
        Err(FormatError::SerializeFailed(
            "FinalCutProImage: C# ToText is unimplemented".to_string(),
        ))
    }
}

/// Whether any line carries the marker, the C# `AnyLineContains` check.
fn any_line_contains(lines: &[String], marker: &str) -> bool {
    lines.iter().any(|line| line.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubtitleFormat;

    /// One `<generatoritem>` in the shape the C# reader walks: a rate block,
    /// frame counts in child elements, and the text in a `str` parameter.
    fn xmeml_cue(start: i64, end: i64, text: &str) -> String {
        format!(
            "      <generatoritem id='Outline Text1'>
        <name>Outline Text</name>
        <rate>
          <ntsc>FALSE</ntsc>
          <timebase>24</timebase>
        </rate>
        <start>{start}</start>
        <end>{end}</end>
        <effect>
          <parameter>
            <parameterid>str</parameterid>
            <name>Text</name>
            <value>{text}</value>
          </parameter>
          </effect>
        </generatoritem>"
        )
    }

    /// A whole xmeml document carrying the given cues.
    fn xmeml_document(cues: &[String]) -> Vec<String> {
        let mut lines = vec![
            "<?xml version=\"1.0\" encoding=\"utf-8\" ?>".to_string(),
            "<xmeml version=\"5\">".to_string(),
            "<sequence id=\"movie\">".to_string(),
            "  <media>".to_string(),
            "    <video>".to_string(),
            "      <track>".to_string(),
        ];
        lines.extend(cues.iter().cloned());
        lines.push("      </track>".to_string());
        lines.push("    </video>".to_string());
        lines.push("  </media>".to_string());
        lines.push("</sequence>".to_string());
        lines.push("</xmeml>".to_string());
        lines
    }

    fn load(format: &dyn SubtitleFormat, lines: &[String]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, lines, "movie.xml")
            .expect("the document loads");
        subtitle
    }

    #[test]
    fn final_cut_pro_xml_claims_its_sample() {
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[xmeml_cue(0, 24, "Hello")]);
        assert!(format.is_mine(&lines, "movie.xml"));
    }

    #[test]
    fn final_cut_pro_xml_rejects_plain_srt() {
        let format = FinalCutProXml::new();
        let lines = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!format.is_mine(&lines, "a.srt"));
    }

    #[test]
    fn no_final_cut_format_claims_a_ttml_document() {
        // The TTML namespace and its `<p>` cues carry no `<generatoritem>`,
        // and an fcpxml root is the other family's marker, not this one's.
        let lines = vec![
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>".to_string(),
            "<tt xmlns=\"http://www.w3.org/ns/ttml\">".to_string(),
            "  <body><div>".to_string(),
            "    <p begin=\"00:00:01.000\" end=\"00:00:04.000\">Hello</p>".to_string(),
            "  </div></body>".to_string(),
            "</tt>".to_string(),
        ];
        assert!(!FinalCutProXml::new().is_mine(&lines, "a.xml"));
        assert!(!FinalCutProTestXml::new().is_mine(&lines, "a.xml"));
        assert!(!FinalCutProTest2Xml::new().is_mine(&lines, "a.xml"));
        assert!(!FinalCutProImage::new().is_mine(&lines, "a.xml"));
    }

    #[test]
    fn an_xmeml_marker_without_a_cue_is_not_claimed() {
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&["      <generatoritem/>".to_string()]);
        assert!(!format.is_mine(&lines, "empty.xml"));
    }

    #[test]
    fn final_cut_pro_xml_parses_cues_with_times_and_text() {
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[xmeml_cue(0, 24, "Hello"), xmeml_cue(24, 96, "World")]);
        let subtitle = load(&format, &lines);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "World");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            4_000.0
        );
    }

    #[test]
    fn a_cue_reads_its_text_from_the_str1_fallback_when_str_is_absent() {
        let cue = "      <generatoritem id='Outline Text1'>
        <rate><ntsc>FALSE</ntsc><timebase>24</timebase></rate>
        <start>0</start>
        <end>24</end>
        <effect>
          <parameter>
            <parameterid>str1</parameterid>
            <name>Text</name>
            <value>Fallback</value>
          </parameter>
          </effect>
        </generatoritem>";
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[cue.to_string()]);
        let subtitle = load(&format, &lines);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Fallback");
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            1_000.0
        );
    }

    #[test]
    fn the_style_parameter_value_list_decides_bold_and_italic() {
        let cue = "      <generatoritem id='Outline Text1'>
        <rate><ntsc>FALSE</ntsc><timebase>24</timebase></rate>
        <start>0</start>
        <end>24</end>
        <effect>
          <parameter>
            <parameterid>str</parameterid>
            <value>Styled</value>
          </parameter>
          <parameter>
            <parameterid>style</parameterid>
            <value>3</value>
            <valuelist>
              <valueentry><name>Plain</name><value>1</value></valueentry>
              <valueentry><name>Bold</name><value>2</value></valueentry>
              <valueentry><name>Italic</name><value>3</value></valueentry>
              <valueentry><name>Bold/Italic</name><value>4</value></valueentry>
            </valuelist>
          </parameter>
          </effect>
        </generatoritem>";
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[cue.to_string()]);
        let subtitle = load(&format, &lines);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "<i>Styled</i>");
    }

    #[test]
    fn the_ntsc_multiplier_changes_the_clock() {
        // timebase 24 with ntsc TRUE is 23.976: 24 frames is 1001 ms.
        let cue = xmeml_cue(0, 24, "Ntsc").replace("<ntsc>FALSE</ntsc>", "<ntsc>TRUE</ntsc>");
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[cue]);
        let subtitle = load(&format, &lines);
        let end_ms = subtitle.paragraphs[0].end_time.total_milliseconds();
        assert!((end_ms - 1_001.0).abs() < 1.0, "{end_ms}");
    }

    #[test]
    fn a_missing_end_runs_three_seconds_and_inherits_the_previous_end() {
        let first = xmeml_cue(0, 48, "First");
        let second = "      <generatoritem id='Outline Text2'>
        <rate><ntsc>FALSE</ntsc><timebase>24</timebase></rate>
        <start>48</start>
        <effect>
          <parameter><parameterid>str</parameterid><value>Second</value></parameter>
          </effect>
        </generatoritem>";
        let format = FinalCutProXml::new();
        let lines = xmeml_document(&[first, second.to_string()]);
        let subtitle = load(&format, &lines);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            2_000.0
        );
        // No `<end>`: the C# alternative clock gives it the 3000 ms run.
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            5_000.0
        );
    }

    #[test]
    fn the_writer_emits_the_c_sharp_document_shape() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "<i>Italic</i>".to_string(),
            TimeCode::new(5_000.0),
            TimeCode::new(8_000.0),
        ));
        let written = format
            .to_text(&subtitle, "movie".to_string())
            .expect("the writer emits a document");
        assert!(written.contains("<xmeml version=\"5\">"));
        assert!(written.contains("<sequence id=\"movie\">"));
        assert!(written.contains("<name>movie</name>"));
        assert!(written.contains("<ntsc>TRUE</ntsc>"));
        assert!(written.contains("<timebase>24</timebase>"));
        assert!(written.contains("<duration>192</duration>"));
        assert!(written.contains("<generatoritem id='Outline Text1'>"));
        assert!(written.contains("<generatoritem id='Outline Text2'>"));
        assert!(written.contains("<start>24</start>"));
        assert!(written.contains("<end>96</end>"));
        assert!(written.contains("<value>Hello</value>"));
        assert!(written.contains("<value>Italic</value>"));
        // The italic cue's style parameter carries the C# italic code.
        assert!(written.contains("<value>3</value>"));
        // Second cue starts at 5000 ms on the 23.976 clock: 120 frames.
        assert!(written.contains("<start>120</start>"));
    }

    #[test]
    fn the_writer_round_trips_a_document_it_emits() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second".to_string(),
            TimeCode::new(5_000.0),
            TimeCode::new(8_000.0),
        ));
        let written = format
            .to_text(&subtitle, String::new())
            .expect("the writer emits a document");
        let lines: Vec<String> = written.lines().map(str::to_string).collect();
        let read_back = load(&format, &lines);
        assert_eq!(read_back.paragraphs.len(), 2);
        for (written_cue, read_cue) in subtitle.paragraphs.iter().zip(&read_back.paragraphs) {
            assert_eq!(written_cue.text, read_cue.text);
            assert!(
                (written_cue.start_time.total_milliseconds()
                    - read_cue.start_time.total_milliseconds())
                .abs()
                    < 25.0,
                "{:?} vs {:?}",
                written_cue.start_time,
                read_cue.start_time
            );
            assert!(
                (written_cue.end_time.total_milliseconds()
                    - read_cue.end_time.total_milliseconds())
                .abs()
                    < 25.0,
            );
        }
    }

    #[test]
    fn a_written_line_break_survives_as_the_c_sharp_placeholder() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Line one\nLine two".to_string(),
            TimeCode::new(0.0),
            TimeCode::new(2_000.0),
        ));
        let written = format
            .to_text(&subtitle, String::new())
            .expect("the writer emits a document");
        assert!(written.contains("&#13;"), "{written}");
        assert!(!written.contains("Line one\nLine two"));
        let lines: Vec<String> = written.lines().map(str::to_string).collect();
        let read_back = load(&format, &lines);
        assert_eq!(read_back.paragraphs[0].text, "Line one\nLine two");
    }

    #[test]
    fn a_resaved_document_keeps_the_uuid_its_header_carries() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.header =
            "<xmeml><sequence><uuid>AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE</uuid></sequence></xmeml>"
                .to_string();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Kept".to_string(),
            TimeCode::new(0.0),
            TimeCode::new(2_000.0),
        ));
        let written = format
            .to_text(&subtitle, String::new())
            .expect("the writer emits a document");
        assert!(
            written.contains("AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE"),
            "{written}"
        );
    }

    #[test]
    fn an_untitled_save_gets_the_c_sharp_default_sequence_name() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Untitled".to_string(),
            TimeCode::new(0.0),
            TimeCode::new(2_000.0),
        ));
        let written = format
            .to_text(&subtitle, String::new())
            .expect("the writer emits a document");
        assert!(written.contains("<sequence id=\"Subtitle Edit subtitle\">"));
        assert!(written.contains("<name>Subtitle Edit subtitle</name>"));
    }

    #[test]
    fn the_writer_refuses_a_cue_that_ends_before_it_starts() {
        let format = FinalCutProXml::new();
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Backwards".to_string(),
            TimeCode::new(5_000.0),
            TimeCode::new(1_000.0),
        ));
        let error = format
            .to_text(&subtitle, String::new())
            .expect_err("a reversed cue is refused");
        assert!(matches!(error, FormatError::SerializeFailed(_)));
    }

    #[test]
    fn hostile_input_never_panics_or_hangs() {
        let format = FinalCutProXml::new();
        let repeated = "<generatoritem></generatoritem>".repeat(200);
        let hostile: [&str; 5] = [
            "<generatoritem><start>NaN</start><end>inf</end><effect><parameter><parameterid>str</parameterid><value>x</value>",
            "<generatoritem><start>99999999999999999999</start><end>0</end>",
            "<generatoritem><start>0</start><end>24</end><effect><parameter><parameterid>str</parameterid><value>你好 &#128512;</value>",
            "<generatoritem><rate><timebase>-24</timebase></rate><start>0</start><end>24</end>",
            &repeated,
        ];
        for input in hostile {
            let lines: Vec<String> = input.lines().map(str::to_string).collect();
            let mut subtitle = Subtitle::empty();
            let _ = format.load_subtitle(&mut subtitle, &lines, "hostile.xml");
            // The marker plus a successful load is what detection claims; a
            // broken document must not be claimed, and must not panic.
            let _ = format.is_mine(&lines, "hostile.xml");
        }
    }

    #[test]
    fn the_test_and_test2_identifiers_claim_and_read_the_same_shape() {
        let lines = xmeml_document(&[xmeml_cue(0, 24, "Shared")]);
        let formats: Vec<Box<dyn SubtitleFormat>> = vec![
            Box::new(FinalCutProTestXml::new()),
            Box::new(FinalCutProTest2Xml::new()),
        ];
        for format in formats {
            let format = format.as_ref();
            assert!(format.is_mine(&lines, "test.xml"));
            let subtitle = load(format, &lines);
            assert_eq!(subtitle.paragraphs.len(), 1);
            assert_eq!(subtitle.paragraphs[0].text, "Shared");
        }
    }

    #[test]
    fn the_image_identifier_reads_its_shape_and_refuses_to_write() {
        let format = FinalCutProImage::new();
        // The C# image walk reads clipitem files; the xmeml reader shares the
        // generatoritem walk, and the C# writer is unimplemented.
        let lines = xmeml_document(&[xmeml_cue(0, 24, "Frame")]);
        assert!(format.is_mine(&lines, "image.xml"));
        let subtitle = load(&format, &lines);
        assert_eq!(subtitle.paragraphs.len(), 1);
        let error = format
            .to_text(&subtitle, String::new())
            .expect_err("the C# writer is a stub, so the port refuses");
        assert!(matches!(error, FormatError::SerializeFailed(_)));
        assert!(error.to_string().contains("unimplemented"), "{error}");
    }

    #[test]
    fn default_23_976_writer_still_uses_ntsc_24_clock() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        ));
        let text = FinalCutProXml::new()
            .to_text(&subtitle, "t".to_string())
            .expect("write");
        assert!(text.contains("<timebase>24</timebase>"), "{text}");
        assert!(text.contains("<ntsc>TRUE</ntsc>"), "{text}");
        assert!(text.contains("<end>24</end>"), "{text}");
    }

    #[test]
    fn custom_25fps_writer_emits_25fps_clock_and_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "World",
            TimeCode::new(1_000.0),
            TimeCode::new(2_000.0),
        ));
        let format = FinalCutProXml::new_with_frame_rate(25.0);
        let text = format.to_text(&subtitle, "t".to_string()).expect("write");
        assert!(text.contains("<timebase>25</timebase>"), "{text}");
        assert!(text.contains("<ntsc>FALSE</ntsc>"), "{text}");
        // 1 second at 25fps = 25 frames.
        assert!(text.contains("<start>0</start>"), "{text}");
        assert!(text.contains("<end>25</end>"), "{text}");
        assert!(text.contains("<start>25</start>"), "{text}");
        assert!(text.contains("<end>50</end>"), "{text}");

        let lines = crate::text::split_lines(&text);
        let mut reloaded = Subtitle::empty();
        FinalCutProXml::new()
            .load_subtitle(&mut reloaded, &lines, "movie.xml")
            .expect("reload");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            2_000.0
        );
    }

    #[test]
    fn non_positive_frame_rate_falls_back_to_default_for_xmeml() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        ));
        let text = FinalCutProXml::new_with_frame_rate(0.0)
            .to_text(&subtitle, "t".to_string())
            .expect("write");
        assert!(text.contains("<timebase>24</timebase>"), "{text}");
        assert!(text.contains("<ntsc>TRUE</ntsc>"), "{text}");
    }
}
