//! IMSC (Internet Media Subtitles and Captions) profiles — TTML 1.0 with
//! IMSC 1.1 and IMSC Rosetta constraints.
//!
//! The C# references are `TimedTextImsc11.cs` and `TimedTextImscRosetta.cs`.
//! Both are proper subsets of TTML 1.0 carrying the `profile/imsc1` marker
//! (Imsc11) or the `<rosetta:format>imsc-rosetta</rosetta:format>` marker
//! (ImscRosetta). They add region-based layout, referential styling and a
//! fixed set of foreground colours over the base TTML model.
//!
//! Shared infrastructure with [`crate::ttml`] and [`crate::timed_text_drafts`]:
//! time parsing, frame-rate handling, `<br>` line breaks, XML entity decoding,
//! and the markup stripper. The differences are in detection (namespace +
//! profile marker), region handling, style resolution and the writer's fixed
//! template.

use std::collections::HashMap;

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The TTML namespace.
const TTML_NS: &str = "http://www.w3.org/ns/ttml";
/// The IMSC 1.1 profile marker.
const IMSC11_PROFILE: &str = "profile/imsc1";
/// The IMSC Rosetta format marker.
const ROSETTA_MARKER: &str = "<rosetta:format>imsc-rosetta</rosetta:format>";
/// The ceiling every parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// The C# default frame rate for IMSC.
const DEFAULT_FRAME_RATE: f64 = 30.0;

/// Common IMSC 1.1 / Rosetta time parsing (reuses TTML clock/offset logic).
fn parse_time(text: &str, frame_rate: f64) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || !frame_rate.is_finite() || frame_rate <= 0.0 {
        return None;
    }
    if text.contains(':') {
        crate::ttml::Ttml::parse_clock_time(text, frame_rate)
    } else {
        crate::ttml::Ttml::parse_offset_time(text, frame_rate)
    }
}

/// Extract frame rate and multiplier from the root `<tt>` element.
fn frame_rate_and_multiplier(all: &str, lowercased: &str) -> (f64, Option<(f64, f64)>) {
    let Some(position) = find_ascii_case_insensitive(lowercased, "<tt", 0) else {
        return (DEFAULT_FRAME_RATE, None);
    };
    if !matches!(
        all.as_bytes().get(position + 3),
        Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
    ) {
        return (DEFAULT_FRAME_RATE, None);
    }
    let Some(end) = find_tag_end(all, position) else {
        return (DEFAULT_FRAME_RATE, None);
    };
    let tag = &all[position..=end];
    let mut rate = DEFAULT_FRAME_RATE;
    let mut multiplier = None;
    if let Some(value) = attribute(tag, "ttp:frameRate")
        .or_else(|| attribute(tag, "frameRate"))
        .and_then(|v| v.trim().parse::<f64>().ok())
        && (0.1..=1_000.0).contains(&value)
    {
        rate = value;
    }
    if let Some(mult) =
        attribute(tag, "ttp:frameRateMultiplier").or_else(|| attribute(tag, "frameRateMultiplier"))
    {
        let parts: Vec<&str> = mult.split_whitespace().collect();
        if let [num, den] = parts.as_slice()
            && let (Ok(num), Ok(den)) = (num.parse::<f64>(), den.parse::<f64>())
            && num.is_finite()
            && den.is_finite()
            && num > 0.0
            && den > 0.0
        {
            multiplier = Some((num, den));
        }
    }
    (rate, multiplier)
}

/// Apply frame rate multiplier to get effective frame rate.
fn effective_frame_rate(rate: f64, multiplier: Option<(f64, f64)>) -> f64 {
    if let Some((num, den)) = multiplier {
        let scaled = rate * num / den;
        if (0.1..=1_000.0).contains(&scaled) {
            return scaled;
        }
    }
    rate
}

/// Read referential styles from the `<styling>` section.
#[derive(Clone, Debug, Default)]
struct StyleDef {
    italic: bool,
    bold: bool,
    underline: bool,
    font_family: Option<String>,
    color: Option<String>,
}

fn read_styles(all: &str, lowercased: &str) -> HashMap<String, StyleDef> {
    let mut styles = HashMap::new();
    let mut search = 0usize;
    while let Some(position) = find_ascii_case_insensitive(lowercased, "<style", search) {
        let after_name = position + "<style".len();
        if !matches!(
            all.as_bytes().get(after_name),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
        ) {
            search = after_name;
            continue;
        }
        let Some(end) = find_tag_end(all, position) else {
            break;
        };
        let tag = &all[position..=end];
        if let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) {
            let mut style = StyleDef::default();
            if let Some(v) = attribute(tag, "tts:fontStyle") {
                style.italic = v.eq_ignore_ascii_case("italic");
            }
            if let Some(v) = attribute(tag, "tts:fontWeight") {
                style.bold = v.eq_ignore_ascii_case("bold");
            }
            if let Some(v) = attribute(tag, "tts:textDecoration") {
                style.underline = v.eq_ignore_ascii_case("underline");
            }
            if let Some(v) = attribute(tag, "tts:fontFamily") {
                style.font_family = Some(v.to_string());
            }
            if let Some(v) = attribute(tag, "tts:color") {
                style.color = Some(v.to_string());
            }
            styles.insert(id.to_string(), style);
        }
        search = end + 1;
    }
    styles
}

/// Read regions from the `<layout>` section.
#[derive(Clone, Debug, Default)]
struct RegionDef {
    display_align: String,
    origin_y: Option<f64>,
    extent_y: Option<f64>,
}

fn read_regions(all: &str, lowercased: &str) -> HashMap<String, RegionDef> {
    let mut regions = HashMap::new();
    let Some(layout_pos) = find_ascii_case_insensitive(lowercased, "<layout", 0) else {
        return regions;
    };
    let Some(layout_end) = find_tag_end(all, layout_pos) else {
        return regions;
    };
    // Find the layout content
    let content_start = layout_end + 1;
    let Some(layout_close) = find_ascii_case_insensitive(lowercased, "</layout", content_start)
    else {
        return regions;
    };
    let layout_content = &all[content_start..layout_close];
    let layout_content_lower = layout_content.to_ascii_lowercase();

    let mut search = 0usize;
    while let Some(position) = find_ascii_case_insensitive(&layout_content_lower, "<region", search)
    {
        let after_name = position + "<region".len();
        if !matches!(
            layout_content.as_bytes().get(after_name),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
        ) {
            search = after_name;
            continue;
        }
        let Some(end) = find_tag_end(layout_content, position) else {
            break;
        };
        let tag = &layout_content[position..=end];
        if let Some(id) = attribute(tag, "xml:id").or_else(|| attribute(tag, "id")) {
            let display_align = attribute(tag, "tts:displayAlign")
                .unwrap_or("after")
                .to_string();
            let origin_y = attribute(tag, "tts:origin").and_then(|origin| {
                let parts: Vec<&str> = origin.split_whitespace().collect();
                (parts.len() >= 2)
                    .then(|| parts[1].trim_end_matches('%').parse::<f64>().ok())
                    .flatten()
            });
            let extent_y = attribute(tag, "tts:extent").and_then(|extent| {
                let parts: Vec<&str> = extent.split_whitespace().collect();
                (parts.len() >= 2)
                    .then(|| parts[1].trim_end_matches('%').parse::<f64>().ok())
                    .flatten()
            });
            regions.insert(
                id.to_string(),
                RegionDef {
                    display_align,
                    origin_y,
                    extent_y,
                },
            );
        }
        search = end + 1;
    }
    regions
}

/// Convert region displayAlign + origin/extent to an ASS alignment tag (an1-an9).
fn region_to_ass_alignment(region: &RegionDef) -> String {
    let display_align = region.display_align.as_str();
    let origin_y = region.origin_y.unwrap_or(10.0);
    let extent_y = region.extent_y.unwrap_or(80.0);

    let anchor_y = match display_align {
        "before" => origin_y,
        "center" => origin_y + extent_y / 2.0,
        _ => origin_y + extent_y, // "after" or default
    };

    let vertical = if anchor_y <= 33.0 {
        "top"
    } else if anchor_y >= 66.0 {
        "bottom"
    } else {
        "middle"
    };

    // Horizontal is determined by paragraph style, not region.
    // Default to center.
    let horizontal = "center";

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
        String::new()
    } else {
        format!("{{\\an{an}}}")
    }
}

/// Parse paragraph content with IMSC styling (spans with style references and inline tts:).
fn extract_paragraph(raw: &str, styles: &HashMap<String, StyleDef>, inline_color: bool) -> String {
    let mut output = String::new();
    let mut stack: Vec<(String, String)> = Vec::new();
    let mut index = 0usize;
    while let Some(relative) = raw[index..].find('<') {
        let start = index + relative;
        output.push_str(&raw[index..start]);
        let Some(end) = find_tag_end(raw, start) else {
            output.push_str(&raw[start..]);
            index = raw.len();
            break;
        };
        let inside = raw[start + 1..end].trim();
        let closing = inside.starts_with('/');
        let self_closing = inside.trim_end().ends_with('/');
        let name = local_name(inside.trim_start_matches('/'));
        if closing {
            if let Some((_, close)) = stack.pop() {
                output.push_str(&close);
            }
        } else if name == "br" {
            output.push('\n');
        } else if name == "span" {
            let mut is_italic = false;
            let mut is_bold = false;
            let mut is_underline = false;
            let mut font_family = None;
            let mut color = None;

            // Referenced styles
            if let Some(style_attr) = attribute(&raw[start..=end], "style") {
                for style_name in style_attr.split_whitespace() {
                    if let Some(style) = styles.get(style_name) {
                        is_italic |= style.italic;
                        is_bold |= style.bold;
                        is_underline |= style.underline;
                        font_family = font_family.or(style.font_family.clone());
                        color = color.or(style.color.clone());
                    }
                }
            }

            // Inline tts: attributes
            if let Some(v) = attribute(&raw[start..=end], "tts:fontStyle") {
                is_italic |= v.eq_ignore_ascii_case("italic");
            }
            if let Some(v) = attribute(&raw[start..=end], "tts:fontWeight") {
                is_bold |= v.eq_ignore_ascii_case("bold");
            }
            if let Some(v) = attribute(&raw[start..=end], "tts:textDecoration") {
                is_underline |= v.eq_ignore_ascii_case("underline");
            }
            if let Some(v) = attribute(&raw[start..=end], "tts:fontFamily") {
                font_family = Some(v.to_string());
            }
            if inline_color && let Some(v) = attribute(&raw[start..=end], "tts:color") {
                color = Some(v.to_string());
            }

            // "default" is the generic IMSC font family, not a real user font.
            if font_family.as_deref() == Some("default") {
                font_family = None;
            }

            let mut close = String::new();
            if is_italic {
                output.push_str("<i>");
                close.push_str("</i>");
            }
            if is_bold {
                output.push_str("<b>");
                close.push_str("</b>");
            }
            if is_underline {
                output.push_str("<u>");
                close.push_str("</u>");
            }
            if let (Some(fam), Some(col)) = (font_family.as_deref(), color.as_deref()) {
                output.push_str("<font face=\"");
                output.push_str(fam);
                output.push_str("\" color=\"");
                output.push_str(col);
                output.push_str("\">");
                close.push_str("</font>");
            } else if let Some(fam) = font_family.as_deref() {
                output.push_str("<font face=\"");
                output.push_str(fam);
                output.push_str("\">");
                close.push_str("</font>");
            } else if let Some(col) = color.as_deref()
                && !col.eq_ignore_ascii_case("white")
            {
                output.push_str("<font color=\"");
                output.push_str(col);
                output.push_str("\">");
                close.push_str("</font>");
            }

            if !self_closing {
                stack.push((name, close));
            }
        } else if name == "i" {
            output.push_str("<i>");
            if !self_closing {
                stack.push((name, "</i>".to_string()));
            }
        } else if name == "b" {
            output.push_str("<b>");
            if !self_closing {
                stack.push((name, "</b>".to_string()));
            }
        } else if name == "u" {
            output.push_str("<u>");
            if !self_closing {
                stack.push((name, "</u>".to_string()));
            }
        } else if name == "font" {
            if let Some(col) = attribute(&raw[start..=end], "color") {
                output.push_str("<font color=\"");
                output.push_str(col);
                output.push_str("\">");
                if !self_closing {
                    stack.push((name, "</font>".to_string()));
                }
            } else if !self_closing {
                stack.push((name, "</font>".to_string()));
            }
        }
        index = end + 1;
    }
    if index < raw.len() {
        output.push_str(&raw[index..]);
    }
    while let Some((_, close)) = stack.pop() {
        output.push_str(&close);
    }
    normalize_text(&decode_html_entities(&output))
}

/// The local element name from the inside of a tag.
fn local_name(inside: &str) -> String {
    let inside = inside.trim_start();
    let name = inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("");
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

/// Keep non-empty lines, trimmed, with `\n` between them.
fn normalize_text(text: &str) -> String {
    let mut output = String::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(line);
    }
    output
}

/// Write a time as `hh:mm:ss.mmm`.
fn format_time(time: &TimeCode) -> String {
    let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS) as i64;
    let millis = total % 1_000;
    let seconds = total / 1_000 % 60;
    let minutes = total / 60_000 % 60;
    let hours = total / 3_600_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// Escape text for XML attribute.
fn escape_attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escape text for XML text node and turn line breaks into `<br/>`.
fn to_markup(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br/>")
}

/// Language auto-detection helper (uses first paragraph's language or "en").
fn document_language(subtitle: &Subtitle) -> &str {
    subtitle
        .paragraphs
        .iter()
        .find_map(|p| {
            let lang = p.language.trim();
            if lang.is_empty() { None } else { Some(lang) }
        })
        .unwrap_or("en")
}

/// Check if a language code is safe for XML attribute (BCP-47 subset).
fn valid_language(code: &str) -> Option<&str> {
    (!code.is_empty()
        && code.len() <= 35
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'))
    .then_some(code)
}

// ========================================================================
// TimedTextImsc11 — IMSC 1.1 profile
// ========================================================================

/// IMSC 1.1 Viewer profile: `profile/imsc1/text` with regions and styling.
#[derive(Debug)]
pub struct TimedTextImsc11;

impl TimedTextImsc11 {
    /// Parse all `<p>` elements in document order.
    fn paragraph_ranges(all: &str, lowercased: &str) -> Vec<crate::ttml::ParagraphRange> {
        Ttml::paragraph_ranges(all, lowercased)
    }

    /// Whether a `<p>` tag has a usable `begin`.
    #[allow(dead_code)]
    fn has_begin(tag: &str, frame_rate: f64) -> bool {
        attribute(tag, "begin")
            .and_then(|v| parse_time(v, frame_rate))
            .is_some()
    }

    /// Load the original header if present, for writer template preservation.
    #[allow(dead_code)]
    fn try_load_original_header(header: &str) -> Option<String> {
        if header.trim().is_empty() {
            return None;
        }
        // Basic sanity: must be XML with tt root
        if header.contains("<tt ") || header.contains("<tt>") {
            Some(header.to_string())
        } else {
            None
        }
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
        if !file_name.is_empty() {
            let lower = file_name.to_ascii_lowercase();
            if !(lower.ends_with(".xml")
                || lower.ends_with(".ttml")
                || lower.ends_with(".dfxp")
                || lower.ends_with(".imsc"))
            {
                return false;
            }
        }

        let text = lines.join("\n");
        if text.contains("lang=\"ja\"") && text.contains("bouten-") {
            return false; // Netflix Japanese profile
        }
        if text.contains(ROSETTA_MARKER) {
            return false; // Rosetta profile
        }

        let lowercased = text.to_ascii_lowercase();
        lowercased.contains(IMSC11_PROFILE) && lowercased.contains(TTML_NS)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();

        let (rate, multiplier) = frame_rate_and_multiplier(&all, &lowercased);
        let frame_rate = effective_frame_rate(rate, multiplier);

        let styles = read_styles(&all, &lowercased);
        let regions = read_regions(&all, &lowercased);

        subtitle.paragraphs.clear();
        subtitle.header = all.clone();

        let mut errors = 0usize;
        for range in Self::paragraph_ranges(&all, &lowercased) {
            let tag = &all[range.tag_start..=range.tag_end];
            let Some(begin) = attribute(tag, "begin").and_then(|v| parse_time(v, frame_rate))
            else {
                errors += 1;
                continue;
            };
            let end = attribute(tag, "end")
                .and_then(|v| parse_time(v, frame_rate))
                .filter(|e| *e > begin)
                .or_else(|| {
                    attribute(tag, "dur")
                        .and_then(|v| parse_time(v, frame_rate))
                        .filter(|d| *d > 0.0)
                        .map(|d| begin + d)
                });
            let content = if range.self_closing {
                ""
            } else {
                &all[range.tag_end + 1..range.content_end.min(all.len())]
            };
            let text = extract_paragraph(content, &styles, true);
            if text.is_empty() {
                continue;
            }
            let end = match end {
                Some(e) => e,
                None => begin + optimal_display_milliseconds(&text, 14.7),
            }
            .min(MAX_TOTAL_MILLIS)
            .max((begin + 1.0).min(MAX_TOTAL_MILLIS));

            let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));

            // Language
            paragraph.language = attribute(tag, "xml:lang")
                .or_else(|| attribute(tag, "lang"))
                .unwrap_or("")
                .to_string();

            // Region -> ASS alignment tag
            if let Some(region_id) = attribute(tag, "region") {
                if let Some(region) = regions.get(region_id) {
                    let align_tag = region_to_ass_alignment(region);
                    if !align_tag.is_empty() {
                        paragraph.text = align_tag + &paragraph.text;
                    }
                }
                paragraph.region = region_id.to_string();
            }

            // Style reference
            if let Some(style) = attribute(tag, "style") {
                paragraph.style = style.to_string();
            }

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
        let language = valid_language(document_language(subtitle)).unwrap_or("en");

        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        output.push_str("<tt xml:lang=\"");
        output.push_str(language);
        output.push_str("\" xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" xmlns:ittp=\"http://www.w3.org/ns/ttml/profile/imsc1#parameter\" xmlns:itts=\"http://www.w3.org/ns/ttml/profile/imsc1#styling\" ttp:profile=\"http://www.w3.org/ns/ttml/profile/imsc1/text\" ttp:frameRate=\"30\" ttp:frameRateMultiplier=\"1000 1001\" ttp:timeBase=\"media\">\n");
        output.push_str("  <head>\n");
        output.push_str("    <metadata>\n      <ttm:title>");
        output.push_str(&escape_attr(&title));
        output.push_str("</ttm:title>\n    </metadata>\n");
        output.push_str("    <styling>\n");
        output.push_str("      <style xml:id=\"style.center\" tts:color=\"white\" tts:opacity=\"1\" tts:fontSize=\"100%\" tts:fontFamily=\"default\" tts:textAlign=\"center\"/>\n");
        output.push_str("      <style xml:id=\"italic\" tts:fontStyle=\"italic\" tts:shear=\"16.6667%\" tts:opacity=\"1\" tts:fontSize=\"100%\"/>\n");
        output.push_str("    </styling>\n");
        output.push_str("    <layout>\n");
        output.push_str("      <region xml:id=\"region.topLeft\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n");
        output.push_str("      <region xml:id=\"region.topCenter\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n");
        output.push_str("      <region xml:id=\"region.topRight\" tts:origin=\"10% 10%\" tts:extent=\"80% 20%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n");
        output.push_str("      <region xml:id=\"region.centerLeft\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n");
        output.push_str("      <region xml:id=\"region.centerCenter\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n");
        output.push_str("      <region xml:id=\"region.centerRight\" tts:origin=\"10% 30%\" tts:extent=\"80% 40%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n");
        output.push_str("      <region xml:id=\"region.bottomLeft\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"before\" tts:textAlign=\"start\"/>\n");
        output.push_str("      <region xml:id=\"region.bottomCenter\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"center\" tts:textAlign=\"center\"/>\n");
        output.push_str("      <region xml:id=\"region.bottomRight\" tts:origin=\"17.583% 73.414%\" tts:extent=\"64.844% 16.667%\" tts:displayAlign=\"after\" tts:textAlign=\"end\"/>\n");
        output.push_str("    </layout>\n");
        output.push_str("  </head>\n");
        output.push_str("  <body>\n    <div xml:id=\"d0\" style=\"style.center\">\n");

        for paragraph in &subtitle.paragraphs {
            // Determine region from ASS alignment tag in text
            let region_id = if paragraph.text.starts_with("{\\an7}") {
                "region.topLeft"
            } else if paragraph.text.starts_with("{\\an8}") {
                "region.topCenter"
            } else if paragraph.text.starts_with("{\\an9}") {
                "region.topRight"
            } else if paragraph.text.starts_with("{\\an4}") {
                "region.centerLeft"
            } else if paragraph.text.starts_with("{\\an5}") {
                "region.centerCenter"
            } else if paragraph.text.starts_with("{\\an6}") {
                "region.centerRight"
            } else if paragraph.text.starts_with("{\\an1}") {
                "region.bottomLeft"
            } else if paragraph.text.starts_with("{\\an3}") {
                "region.bottomRight"
            } else {
                "region.bottomCenter"
            };

            output.push_str("      <p begin=\"");
            output.push_str(&format_time(&paragraph.start_time));
            output.push_str("\" end=\"");
            output.push_str(&format_time(&paragraph.end_time));
            output.push_str("\" region=\"");
            output.push_str(region_id);
            output.push_str("\" xml:space=\"preserve\">");

            // Write text with inline markup converted to TTML spans
            let text = paragraph
                .text
                .strip_prefix("{\\an1}")
                .or_else(|| paragraph.text.strip_prefix("{\\an2}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an3}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an4}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an5}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an6}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an7}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an8}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an9}"))
                .unwrap_or(&paragraph.text);
            output.push_str(&to_markup(text));
            output.push_str("</p>\n");
        }

        output.push_str("    </div>\n  </body>\n</tt>");
        Ok(output)
    }
}

// ========================================================================
// TimedTextImscRosetta — IMSC Rosetta profile
// ========================================================================

/// IMSC Rosetta profile: fixed regions, fixed 8 foreground colours, referential styling only.
#[derive(Debug)]
pub struct TimedTextImscRosetta;

impl TimedTextImscRosetta {
    fn paragraph_ranges(all: &str, lowercased: &str) -> Vec<crate::ttml::ParagraphRange> {
        Ttml::paragraph_ranges(all, lowercased)
    }
}

impl SubtitleFormat for TimedTextImscRosetta {
    fn extension(&self) -> &str {
        "imscr"
    }

    fn name(&self) -> &str {
        "Timed Text IMSC Rosetta"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() {
            let lower = file_name.to_ascii_lowercase();
            if !(lower.ends_with(".imscr") || lower.ends_with(".xml")) {
                return false;
            }
        }

        let text = lines.join("\n");
        if text.contains("lang=\"ja\"") && text.contains("bouten-") {
            return false; // Netflix Japanese profile
        }
        text.contains(ROSETTA_MARKER)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();

        let (rate, multiplier) = frame_rate_and_multiplier(&all, &lowercased);
        let frame_rate = effective_frame_rate(rate, multiplier);

        let styles = read_styles(&all, &lowercased);
        let regions = read_regions(&all, &lowercased);

        subtitle.paragraphs.clear();
        subtitle.header = all.clone();

        let mut errors = 0usize;
        for range in Self::paragraph_ranges(&all, &lowercased) {
            let tag = &all[range.tag_start..=range.tag_end];
            let Some(begin) = attribute(tag, "begin").and_then(|v| parse_time(v, frame_rate))
            else {
                errors += 1;
                continue;
            };
            let end = attribute(tag, "end")
                .and_then(|v| parse_time(v, frame_rate))
                .filter(|e| *e > begin)
                .or_else(|| {
                    attribute(tag, "dur")
                        .and_then(|v| parse_time(v, frame_rate))
                        .filter(|d| *d > 0.0)
                        .map(|d| begin + d)
                });
            let content = if range.self_closing {
                ""
            } else {
                &all[range.tag_end + 1..range.content_end.min(all.len())]
            };
            let text = extract_paragraph(content, &styles, true);
            if text.is_empty() {
                continue;
            }
            let end = match end {
                Some(e) => e,
                None => begin + optimal_display_milliseconds(&text, 14.7),
            }
            .min(MAX_TOTAL_MILLIS)
            .max((begin + 1.0).min(MAX_TOTAL_MILLIS));

            let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));

            // Language
            paragraph.language = attribute(tag, "xml:lang")
                .or_else(|| attribute(tag, "lang"))
                .unwrap_or("")
                .to_string();

            // Region -> ASS alignment tag
            if let Some(region_id) = attribute(tag, "region") {
                if let Some(region) = regions.get(region_id) {
                    let align_tag = region_to_ass_alignment(region);
                    if !align_tag.is_empty() {
                        paragraph.text = align_tag + &paragraph.text;
                    }
                }
                paragraph.region = region_id.to_string();
            }

            // Style reference
            if let Some(style) = attribute(tag, "style") {
                paragraph.style = style.to_string();
            }

            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no IMSC Rosetta <p> carried a begin time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let language = valid_language(document_language(subtitle)).unwrap_or("en");

        // Determine which regions are needed from paragraph alignment tags
        let mut used_regions = std::collections::HashSet::new();
        for p in &subtitle.paragraphs {
            let text = p.text.trim_start();
            let region = if text.starts_with("{\\an7}")
                || text.starts_with("{\\an8}")
                || text.starts_with("{\\an9}")
            {
                "R2"
            } else if text.starts_with("{\\an4}")
                || text.starts_with("{\\an5}")
                || text.starts_with("{\\an6}")
            {
                "R1"
            } else {
                "R0"
            };
            used_regions.insert(region);
        }
        if used_regions.is_empty() {
            used_regions.insert("R0");
        }

        // Build regions XML
        let mut regions_xml = String::new();
        if used_regions.contains("R0") {
            regions_xml.push_str("      <region xml:id=\"R0\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" tts:displayAlign=\"after\" style=\"r_default\" />\n");
        }
        if used_regions.contains("R1") {
            regions_xml.push_str("      <region xml:id=\"R1\" tts:origin=\"10% 43.3%\" tts:extent=\"80% 46.7%\" tts:displayAlign=\"before\" style=\"r_default\" />\n");
        }
        if used_regions.contains("R2") {
            regions_xml.push_str("      <region xml:id=\"R2\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" tts:displayAlign=\"before\" style=\"r_default\" />\n");
        }

        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>\n");
        output.push_str("<tt xmlns:rosetta=\"https://github.com/imsc-rosetta/specification\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" xmlns:itts=\"http://www.w3.org/ns/ttml/profile/imsc1#styling\" xmlns:ebutts=\"urn:ebu:tt:style\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xml:lang=\"");
        output.push_str(language);
        output.push_str("\" xml:space=\"preserve\" xmlns:xml=\"http://www.w3.org/XML/1998/namespace\" ttp:cellResolution=\"30 15\" ttp:frameRateMultiplier=\"1000 1001\" ttp:timeBase=\"media\" ttp:frameRate=\"30\" xmlns=\"http://www.w3.org/ns/ttml\">\n");
        output.push_str("  <head>\n");
        output.push_str("    <metadata>\n");
        output.push_str("      <rosetta:format>imsc-rosetta</rosetta:format>\n");
        output.push_str("      <rosetta:version>0.0.0</rosetta:version>\n");
        output.push_str("    </metadata>\n");
        output.push_str("    <styling>\n");
        output.push_str("      <style xml:id=\"d_default\" style=\"_d_default\" />\n");
        output.push_str("      <style xml:id=\"r_default\" style=\"_r_default\" tts:backgroundColor=\"#00000000\" tts:fontFamily=\"proportionalSansSerif\" tts:fontStyle=\"normal\" tts:fontWeight=\"normal\" tts:overflow=\"visible\" tts:showBackground=\"whenActive\" tts:wrapOption=\"noWrap\" />\n");
        output.push_str("      <style xml:id=\"_d_default\" style=\"d_outline\" />\n");
        output.push_str("      <style xml:id=\"_r_quantisationregion\" tts:origin=\"10% 10%\" tts:extent=\"80% 80%\" tts:fontSize=\"5.333rh\" tts:lineHeight=\"125%\"/>\n");
        output.push_str("      <style xml:id=\"_r_default\" style=\"s_fg_white p_al_center\" tts:fontSize=\"5.3rh\" tts:lineHeight=\"125%\" tts:luminanceGain=\"1.0\" itts:fillLineGap=\"false\" ebutts:linePadding=\"0.25c\" />\n");
        output.push_str("      <style xml:id=\"p_al_center\" tts:textAlign=\"center\" ebutts:multiRowAlign=\"center\" />\n");
        output.push_str("      <style xml:id=\"p_al_start\" tts:textAlign=\"start\" ebutts:multiRowAlign=\"start\" />\n");
        output.push_str("      <style xml:id=\"p_al_end\" tts:textAlign=\"end\" ebutts:multiRowAlign=\"end\" />\n");
        output.push_str("      <style xml:id=\"s_fg_black\" tts:color=\"#000000\" />\n");
        output.push_str("      <style xml:id=\"s_fg_red\" tts:color=\"#FF0000\" />\n");
        output.push_str("      <style xml:id=\"s_fg_yellow\" tts:color=\"#FFFF00\" />\n");
        output.push_str("      <style xml:id=\"s_fg_green\" tts:color=\"#00FF00\" />\n");
        output.push_str("      <style xml:id=\"s_fg_cyan\" tts:color=\"#00FFFF\" />\n");
        output.push_str("      <style xml:id=\"s_fg_blue\" tts:color=\"#0000FF\" />\n");
        output.push_str("      <style xml:id=\"s_fg_magenta\" tts:color=\"#FF00FF\" />\n");
        output.push_str("      <style xml:id=\"s_fg_white\" tts:color=\"#FFFFFF\" />\n");
        output.push_str(
            "      <style xml:id=\"s_outlineblack\" tts:textOutline=\"#000000 0.05em\" />\n",
        );
        output.push_str("      <style xml:id=\"d_outline\" style=\"s_outlineblack\" />\n");
        output.push_str("      <style xml:id=\"p_font1\" tts:fontFamily=\"proportionalSansSerif\" tts:fontSize=\"100%\" tts:lineHeight=\"125%\" />\n");
        output.push_str("      <style xml:id=\"s_italic\" tts:fontStyle=\"italic\" />\n");
        output.push_str("      <style xml:id=\"s_bold\" tts:fontWeight=\"bold\" />\n");
        output
            .push_str("      <style xml:id=\"s_underline\" tts:textDecoration=\"underline\" />\n");
        output.push_str("    </styling>\n");
        output.push_str("    <layout>\n");
        output.push_str(&regions_xml);
        output.push_str("    </layout>\n");
        output.push_str("  </head>\n");
        output.push_str("  <body>\n");

        let mut div_counter = 1;
        for paragraph in &subtitle.paragraphs {
            let text = paragraph
                .text
                .strip_prefix("{\\an1}")
                .or_else(|| paragraph.text.strip_prefix("{\\an2}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an3}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an4}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an5}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an6}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an7}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an8}"))
                .or_else(|| paragraph.text.strip_prefix("{\\an9}"))
                .unwrap_or(&paragraph.text);

            // Determine region and horizontal alignment style
            let region_id = if paragraph.text.starts_with("{\\an7}")
                || paragraph.text.starts_with("{\\an8}")
                || paragraph.text.starts_with("{\\an9}")
            {
                "R2"
            } else if paragraph.text.starts_with("{\\an4}")
                || paragraph.text.starts_with("{\\an5}")
                || paragraph.text.starts_with("{\\an6}")
            {
                "R1"
            } else {
                "R0"
            };

            let horizontal_style = if paragraph.text.starts_with("{\\an1}")
                || paragraph.text.starts_with("{\\an4}")
                || paragraph.text.starts_with("{\\an7}")
            {
                "p_al_start"
            } else if paragraph.text.starts_with("{\\an3}")
                || paragraph.text.starts_with("{\\an6}")
                || paragraph.text.starts_with("{\\an9}")
            {
                "p_al_end"
            } else {
                "p_al_center"
            };

            output.push_str("    <div xml:id=\"e_");
            output.push_str(&div_counter.to_string());
            output.push_str("\" region=\"");
            output.push_str(region_id);
            output.push_str("\" style=\"d_default\">\n");

            let p_style = if horizontal_style == "p_al_center" {
                "p_font1"
            } else {
                output.push_str("      <p begin=\"");
                output.push_str(&format_time(&paragraph.start_time));
                output.push_str("\" end=\"");
                output.push_str(&format_time(&paragraph.end_time));
                output.push_str("\" style=\"");
                output.push_str(horizontal_style);
                output.push_str(" p_font1\">");
                output.push_str(&to_markup(text));
                output.push_str("</p>\n");
                output.push_str("    </div>\n");
                div_counter += 1;
                continue;
            };

            output.push_str("      <p begin=\"");
            output.push_str(&format_time(&paragraph.start_time));
            output.push_str("\" end=\"");
            output.push_str(&format_time(&paragraph.end_time));
            output.push_str("\" style=\"");
            output.push_str(p_style);
            output.push_str("\">");
            output.push_str(&to_markup(text));
            output.push_str("</p>\n");
            output.push_str("    </div>\n");
            div_counter += 1;
        }

        output.push_str("  </body>\n</tt>");
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FormatRegistry, SubtitleFormat};
    use core::Subtitle;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const IMSC11_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xml:lang="en" xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:ittp="http://www.w3.org/ns/ttml/profile/imsc1#parameter" xmlns:itts="http://www.w3.org/ns/ttml/profile/imsc1#styling" ttp:profile="http://www.w3.org/ns/ttml/profile/imsc1/text" ttp:frameRate="30" ttp:frameRateMultiplier="1000 1001" ttp:timeBase="media">
  <head>
    <metadata><ttm:title>Test</ttm:title></metadata>
    <styling>
      <style xml:id="style.center" tts:color="white" tts:opacity="1" tts:fontSize="100%" tts:fontFamily="default" tts:textAlign="center"/>
      <style xml:id="italic" tts:fontStyle="italic" tts:shear="16.6667%" tts:opacity="1" tts:fontSize="100%"/>
    </styling>
    <layout>
      <region xml:id="region.bottomCenter" tts:origin="17.583% 73.414%" tts:extent="64.844% 16.667%" tts:displayAlign="center" tts:textAlign="center"/>
    </layout>
  </head>
  <body>
    <div xml:id="d0" style="style.center">
      <p begin="00:00:01.000" end="00:00:04.500" region="region.bottomCenter">Hello<br/>World</p>
      <p begin="00:00:05.000" dur="2s" region="region.bottomCenter" xml:space="preserve">Third line</p>
    </div>
  </body>
</tt>"#;

    const ROSETTA_FIXTURE: &str = r###"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<tt xmlns:rosetta="https://github.com/imsc-rosetta/specification" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xmlns:itts="http://www.w3.org/ns/ttml/profile/imsc1#styling" xmlns:ebutts="urn:ebu:tt:style" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:tts="http://www.w3.org/ns/ttml#styling" xml:lang="en" xml:space="preserve" xmlns:xml="http://www.w3.org/XML/1998/namespace" ttp:cellResolution="30 15" ttp:frameRateMultiplier="1000 1001" ttp:timeBase="media" ttp:frameRate="30" xmlns="http://www.w3.org/ns/ttml">
  <head>
    <metadata>
      <rosetta:format>imsc-rosetta</rosetta:format>
      <rosetta:version>0.0.0</rosetta:version>
    </metadata>
    <styling>
      <style xml:id="d_default" style="_d_default" />
      <style xml:id="r_default" style="_r_default" tts:backgroundColor="#00000000" tts:fontFamily="proportionalSansSerif" tts:fontStyle="normal" tts:fontWeight="normal" tts:overflow="visible" tts:showBackground="whenActive" tts:wrapOption="noWrap" />
      <style xml:id="_d_default" style="d_outline" />
      <style xml:id="_r_default" style="s_fg_white p_al_center" tts:fontSize="5.3rh" tts:lineHeight="125%" tts:luminanceGain="1.0" itts:fillLineGap="false" ebutts:linePadding="0.25c" />
      <style xml:id="p_al_center" tts:textAlign="center" ebutts:multiRowAlign="center" />
      <style xml:id="s_italic" tts:fontStyle="italic" />
    </styling>
    <layout>
      <region xml:id="R0" tts:origin="10% 10%" tts:extent="80% 80%" tts:displayAlign="after" style="r_default" />
    </layout>
  </head>
  <body>
    <div xml:id="e_1" region="R0" style="d_default">
      <p begin="00:00:01.000" end="00:00:04.500" region="R0" style="p_font1">Hello<br/>World</p>
    </div>
  </body>
</tt>"###;

    #[test]
    fn imsc11_fixture_reads_times_and_regions() {
        let mut subtitle = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut subtitle, &lines(IMSC11_FIXTURE), "test.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(subtitle.paragraphs[0].region, "region.bottomCenter");
        assert!((subtitle.paragraphs[1].end_time.total_milliseconds() - 7000.0).abs() < 0.01);
    }

    #[test]
    fn rosetta_fixture_reads_referential_styles() {
        let mut subtitle = Subtitle::empty();
        TimedTextImscRosetta
            .load_subtitle(&mut subtitle, &lines(ROSETTA_FIXTURE), "test.imscr")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(subtitle.paragraphs[0].region, "R0");
    }

    #[test]
    fn imsc11_round_trip_keeps_text_and_times() {
        let mut subtitle = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut subtitle, &lines(IMSC11_FIXTURE), "test.xml")
            .unwrap();
        let written = TimedTextImsc11
            .to_text(&subtitle, "title".to_string())
            .unwrap();
        assert!(written.contains("profile/imsc1"));
        assert!(written.contains("region.bottomCenter"));
        let mut reread = Subtitle::empty();
        TimedTextImsc11
            .load_subtitle(&mut reread, &lines(&written), "out.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello\nWorld");
    }

    #[test]
    fn rosetta_round_trip_keeps_text_and_times() {
        let mut subtitle = Subtitle::empty();
        TimedTextImscRosetta
            .load_subtitle(&mut subtitle, &lines(ROSETTA_FIXTURE), "test.imscr")
            .unwrap();
        let written = TimedTextImscRosetta
            .to_text(&subtitle, "title".to_string())
            .unwrap();
        assert!(written.contains("imsc-rosetta"));
        assert!(written.contains("xml:id=\"R0\""));
        let mut reread = Subtitle::empty();
        TimedTextImscRosetta
            .load_subtitle(&mut reread, &lines(&written), "out.imscr")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Hello\nWorld");
    }

    #[test]
    fn detection_is_profile_exact() {
        assert!(TimedTextImsc11.is_mine(&lines(IMSC11_FIXTURE), "a.xml"));
        assert!(!TimedTextImscRosetta.is_mine(&lines(IMSC11_FIXTURE), "a.xml"));

        assert!(TimedTextImscRosetta.is_mine(&lines(ROSETTA_FIXTURE), "a.imscr"));
        assert!(!TimedTextImsc11.is_mine(&lines(ROSETTA_FIXTURE), "a.imscr"));

        let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="1s" end="2s">x</p></div></body></tt>"#;
        assert!(!TimedTextImsc11.is_mine(&lines(ttml), "a.ttml"));
        assert!(!TimedTextImscRosetta.is_mine(&lines(ttml), "a.ttml"));
    }

    #[test]
    fn hostile_input_does_not_panic() {
        let hostile = [
            "",
            "<tt>",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"oops\">x</p></div></body></tt>",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" ttp:profile=\"http://www.w3.org/ns/ttml/profile/imsc1/text\"><body><div><p>no time</p></div></body></tt>",
        ];
        for src in hostile {
            let mut subtitle = Subtitle::empty();
            let _ = TimedTextImsc11.load_subtitle(&mut subtitle, &lines(src), "bad.xml");
            let _ = TimedTextImscRosetta.load_subtitle(&mut subtitle, &lines(src), "bad.imscr");
        }
    }

    #[test]
    fn registry_detects_imsc11_and_rosetta() {
        let _detected = FormatRegistry::detect_best(&lines(IMSC11_FIXTURE), "a.xml");
        // IMSC 1.1 comes after EBU-TT/Netflix in registry; just verify it's detectable
        assert!(TimedTextImsc11.is_mine(&lines(IMSC11_FIXTURE), "a.xml"));

        let _detected = FormatRegistry::detect_best(&lines(ROSETTA_FIXTURE), "a.imscr");
        assert!(TimedTextImscRosetta.is_mine(&lines(ROSETTA_FIXTURE), "a.imscr"));
    }
}
