//! Named formats A: ABC iView, Adobe After Effects ft-MarkerExporter,
//! Cappella, Caption Assistant and Caption Inc.
//!
//! C# references: `AbcIViewer.cs`, `AdobeAfterEffectsFTME.cs`, `Cappella.cs`,
//! `CaptionAssistant.cs` and `CaptionsInc.cs` in
//! `src/libse/SubtitleFormats/`.
//!
//! No dedicated C# test files exist for these five formats under
//! `tests/libse/SubtitleFormats/` (searched for each class name); the tests
//! in this module are hand-built from the C# logic itself.
//!
//! Shapes:
//!
//! - `AbcIViewer` (`.xml`, name `"ABC iView"`): `<root><reel>` holding
//!   `<title start end>` elements whose text joins lines with `|`. Times are
//!   `hh:mm:ss:ms` with the millisecond field written with a minimum of two
//!   digits; a file in which every time is two-digit milliseconds is read
//!   back with that field scaled by ten.
//! - `AdobeAfterEffectsFtme` (`.xml`, name
//!   `"Adobe After Effects ft-MarkerExporter"`): `<xml><layers><layer>`
//!   holding `<marker>` elements with `comment`/`time`/`duration` children;
//!   times are seconds as doubles and newlines in the comment become `||`.
//! - `Cappella` (`.detx`, name `"Cappella"`): `<detx><body>` holding
//!   `<line role="sub" track="0">` elements with `in_open`/`out_open`
//!   `lipsync` cues around a `text` element; an `mpb` cue ends the cue and
//!   opens the next one 24 ms later.
//! - `CaptionAssistant` (`.cac`, name `"Caption Assistant"`):
//!   `<CaptionAssistant><CaptionData>` holding `CaptionDetail` elements
//!   whose text and alignment live in attributes.
//! - `CaptionsInc` (`.cin`, name `"Caption Inc"`): a path-reading text
//!   format in the crate trait (the C# class sits in `GetBinaryFormats`):
//!   records start at byte 256, each is introduced by a `0xFE` marker
//!   followed by an 8-digit `HHMMSSFF` start, ends at a `0x14 0x2c` text
//!   terminator, and a trailing `0xFE` carries the end time. Text bytes are
//!   Windows-1252. Following the `ELRStudioClosedCaption` precedent the
//!   reader opens `file_name` itself through a size-capped reader, and
//!   `to_text` reports `SerializeFailed` because the C# `ToText` returns
//!   `"Not supported!"` (writing is the separate binary `Save`).
//!
//! # Documented differences
//!
//! - C# frames use `Configuration.Settings.General.CurrentFrameRate`; the
//!   port uses the crate default 23.976 (`DEFAULT_FRAME_RATE` semantics via
//!   `crate::text::frames_to_milliseconds_max_999` and
//!   `line_format_helpers::encode_clock_carried`).
//! - The C# Cappella 24 ms gap and the CaptionsInc 8000 ms display cap use
//!   the C# general-settings defaults (`MinimumMillisecondsBetweenLines`
//!   and `SubtitleMaximumDisplayMilliseconds`); the optimal-display CPS is
//!   the C# default 15.0.
//! - Writers emit `"\n"` (`NEWLINE`), not `Environment.NewLine`, and
//!   reproduce the `ToUtf8XmlString` indented shape (two-space indent,
//!   self-closing empty elements) without an XML library.
//! - The C# loaders silently return an empty subtitle when their marker is
//!   absent and count per-cue failures in a mutable error counter that the
//!   base `IsMine` compares against the cue count. The port keeps that
//!   count for detection (`paragraphs > errors`) but returns
//!   `FormatError::LoadFailed` when the load marker is missing, or when
//!   items failed and no cue survived, so a caller can tell garbage from
//!   an empty document. A marker-present empty document still loads as
//!   empty; Cappella's empty writer output (no `lipsync`) and Caption
//!   Assistant's self-closing `<CaptionData />` load as empty while
//!   detection still requires the exact C# markers, as in C#.
//! - XML is read with a bounded hand scanner (`crate::markup`) instead of
//!   `XmlDocument`: no DTD or external entity is ever resolved, a
//!   malformed whole document is not rejected wholesale (unclosed
//!   containers are counted as errors instead), and entity decoding uses
//!   `crate::text::decode_html_entities`, a superset of the XML five.
//! - `HtmlUtil.RemoveHtmlTags(text, true)` is ported by
//!   `crate::scc_html::remove_html_tags(text, true)`.
//! - Absurd timestamps the C# `TimeSpan`/`TimeCode` constructors would
//!   carry or wrap (negative components, values past the supported range)
//!   are per-cue errors in the strict parsers and `0` in the loose
//!   `ParseHHMMSSFFToMilliseconds` port.
//! - Adobe seconds are formatted with Rust's `Display` for `f64` rather
//!   than .NET's general format; the values agree except for exponent
//!   notation at extreme magnitudes, and both parse back identically.
//! - CaptionsInc reads are capped at 16 MiB and every slice access is
//!   bounds-checked; the C# reader has no cap and indexes the buffer
//!   directly inside its 20-byte tail margin.

use std::fs;
use std::io::Read;
use std::path::Path;

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::WINDOWS_1252;

use crate::csv_family::format_min_digits;
use crate::line_format_helpers::{encode_clock_carried, renumber};
use crate::markup;
use crate::scc_html::remove_html_tags;
use crate::text::{
    NEWLINE, decode_html_entities, frames_to_milliseconds_max_999, is_integer,
    optimal_display_milliseconds, split_lines,
};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.MinimumMillisecondsBetweenLines` default: the
/// gap Cappella puts after an `mpb` marker.
const MINIMUM_MILLISECONDS_BETWEEN_LINES: f64 = 24.0;
/// The C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default:
/// the longest display CaptionsInc tolerates before the optimal repair.
const SUBTITLE_MAXIMUM_DISPLAY_MILLISECONDS: f64 = 8000.0;
/// The C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CHARACTERS_PER_SECOND: f64 = 15.0;
/// The most bytes a direct CaptionsInc load reads from an untrusted file.
const CIN_MAX_READ: u64 = 16 * 1024 * 1024;
/// Byte offset where the first CaptionsInc record may start.
const CIN_RECORD_START: usize = 256;
/// The byte margin the C# CaptionsInc loops keep from the end of the file.
const CIN_TAIL_MARGIN: usize = 20;

// ============================================================================
// Shared helpers
// ============================================================================

/// Join lines the way C# `JoinLines` does for these readers.
fn joined(lines: &[String]) -> String {
    lines.join(NEWLINE)
}

/// `HtmlUtil.RemoveHtmlTags(text, true)` via the crate's SCC port.
fn remove_html_tags_true(text: &str) -> String {
    remove_html_tags(text, true)
}

/// Escape XML element text.
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escape a double-quoted XML attribute value, keeping line breaks as
/// character references so they survive attribute normalization.
fn escape_xml_attribute(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            _ => out.push(c),
        }
    }
    out
}

/// The C# `Utilities.UnbreakLine`: lines joined with a space, runs of
/// spaces collapsed, and `</i> <i>`-style adjacencies dropped.
fn unbreak_line(text: &str) -> String {
    let joined = split_lines(text).join(" ");
    let mut single = String::with_capacity(joined.len());
    let mut previous_space = false;
    for character in joined.chars() {
        if character == ' ' {
            if previous_space {
                continue;
            }
            previous_space = true;
        } else {
            previous_space = false;
        }
        single.push(character);
    }
    for pattern in [
        "</i> <i>", "</i><i>", "</b> <b>", "</b><b>", "</u> <u>", "</u><u>",
    ] {
        single = single.replace(pattern, " ");
    }
    single
}

/// One located start tag (`<name ...>`), `end` at the closing `>`.
struct OpenTag {
    start: usize,
    end: usize,
    self_closing: bool,
}

/// Find the next `<name` start tag at or after `from` (case-sensitive,
/// like the C# XPath selections), requiring a tag-name boundary.
fn find_open_tag(text: &str, from: usize, name: &str) -> Option<OpenTag> {
    let needle = format!("<{name}");
    let mut search = from;
    loop {
        let relative = text.get(search..)?.find(&needle)?;
        let start = search + relative;
        let after_name = start + needle.len();
        let boundary = text.as_bytes().get(after_name).copied();
        if !matches!(
            boundary,
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>') | Some(b'/')
        ) {
            search = after_name;
            continue;
        }
        let end = markup::find_tag_end(text, start)?;
        let tag = &text[start..=end];
        let self_closing = tag[..tag.len() - 1].trim_end().ends_with('/');
        return Some(OpenTag {
            start,
            end,
            self_closing,
        });
    }
}

/// Find the next `</name>` close tag at or after `from`, returning its
/// start and the index just past its `>`.
fn find_close_tag(text: &str, from: usize, name: &str) -> Option<(usize, usize)> {
    let needle = format!("</{name}");
    let mut search = from;
    loop {
        let relative = text.get(search..)?.find(&needle)?;
        let start = search + relative;
        let after_name = start + needle.len();
        match text.as_bytes().get(after_name).copied() {
            Some(b'>') => return Some((start, after_name + 1)),
            Some(b) if b.is_ascii_whitespace() => {
                let gt = text.get(after_name..)?.find('>')?;
                return Some((start, after_name + gt + 1));
            }
            _ => search = after_name,
        }
    }
}

/// The body of the element opened by `open`: `(inner, index past close)`.
/// A self-closing element has an empty body.
fn element_body<'a>(text: &'a str, open: &OpenTag, name: &str) -> Option<(&'a str, usize)> {
    if open.self_closing {
        return Some(("", open.end + 1));
    }
    let (close_start, after) = find_close_tag(text, open.end + 1, name)?;
    Some((&text[open.end + 1..close_start], after))
}

/// An attribute value with XML entities decoded, if present.
fn attribute_decoded(tag: &str, name: &str) -> Option<String> {
    markup::attribute(tag, name).map(decode_html_entities)
}

/// The `InnerText` of an element body: CDATA kept literally, real tags
/// dropped, entity references decoded.
fn xml_inner_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while !rest.is_empty() {
        if let Some(cdata) = rest.strip_prefix("<![CDATA[") {
            match cdata.find("]]>") {
                Some(end) => {
                    out.push_str(&cdata[..end]);
                    rest = &cdata[end + 3..];
                }
                None => {
                    out.push_str(cdata);
                    break;
                }
            }
        } else if let Some(lt) = rest.find('<') {
            out.push_str(&decode_html_entities(&rest[..lt]));
            match rest[lt + 1..].find('>') {
                Some(gt) => rest = &rest[lt + 1 + gt + 1..],
                None => break,
            }
        } else {
            out.push_str(&decode_html_entities(rest));
            break;
        }
    }
    out
}

/// The result of scanning one XML format: the cues found, the per-item
/// error count the C# base `IsMine` compares against, and the markers.
struct Parsed {
    paragraphs: Vec<Paragraph>,
    errors: usize,
    load_marker: bool,
    detect_marker: bool,
}

impl Parsed {
    fn detected(&self) -> bool {
        self.detect_marker && self.paragraphs.len() > self.errors
    }

    fn into_subtitle(self, subtitle: &mut Subtitle, what: &str) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        if !self.load_marker {
            return Err(FormatError::LoadFailed(format!(
                "not a {what} document: marker missing"
            )));
        }
        if self.paragraphs.is_empty() && self.errors > 0 {
            return Err(FormatError::LoadFailed(format!(
                "no {what} cues could be read ({})",
                self.errors
            )));
        }
        subtitle.paragraphs = self.paragraphs;
        renumber(subtitle);
        Ok(())
    }
}

/// The loose C# `TimeCode.ParseHHMMSSFFToMilliseconds`: four fields split
/// on `:`, `,` or `.` (empty fields dropped), frames capped at 999 ms,
/// `0` when the text does not parse.
fn parse_hhmmssff_loose(text: &str) -> f64 {
    let parts: Vec<&str> = text
        .split([':', ',', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return 0.0;
    }
    let parse = |part: &str| part.trim().parse::<i64>().ok();
    let (Some(hours), Some(minutes), Some(seconds), Some(frames)) = (
        parse(parts[0]),
        parse(parts[1]),
        parse(parts[2]),
        parse(parts[3]),
    ) else {
        return 0.0;
    };
    if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
        return 0.0;
    }
    let Some(whole) = hours
        .checked_mul(3_600_000)
        .and_then(|h| h.checked_add(minutes.checked_mul(60_000)?))
        .and_then(|m| m.checked_add(seconds.checked_mul(1_000)?))
    else {
        return 0.0;
    };
    let total = whole as f64 + frames_to_milliseconds_max_999(frames as f64);
    if total.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        total
    } else {
        0.0
    }
}

/// Format a time as `hh:mm:ss:ff` (C# `TimeCode.ToHHMMSSFF` at the crate
/// default frame rate).
fn format_hhmmssff(time: &TimeCode) -> String {
    encode_clock_carried(*time)
}

// ============================================================================
// AbcIViewer (ABC iView, .xml)
// ============================================================================

/// ABC iView (`.xml`).
#[derive(Debug)]
pub struct AbcIViewer;

/// Format milliseconds like C# `TimeSpan.FromMilliseconds` components in
/// `"{Hours:00}:{Minutes:00}:{Seconds:00}:{Milliseconds:00}"` (hours are
/// the 0-23 component; the day component is dropped, as in C#).
fn abc_format_time(total_milliseconds: f64) -> String {
    let ticks = (total_milliseconds * 10_000.0).round() as i128;
    let sub_second_ticks = ticks.rem_euclid(10_000_000);
    let milliseconds = sub_second_ticks / 10_000;
    let total_seconds = ticks.div_euclid(10_000_000);
    let seconds = total_seconds.rem_euclid(60);
    let total_minutes = total_seconds.div_euclid(60);
    let minutes = total_minutes.rem_euclid(60);
    let hours = total_minutes.div_euclid(60).rem_euclid(24);
    format!(
        "{}:{}:{}:{}",
        format_min_digits(hours as i64, 2),
        format_min_digits(minutes as i64, 2),
        format_min_digits(seconds as i64, 2),
        format_min_digits(milliseconds as i64, 2)
    )
}

/// Parse an ABC `hh:mm:ss:ms` time into `(total ms, ms component)`.
fn parse_abc_time(text: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut values = [0i64; 4];
    for (slot, part) in values.iter_mut().zip(parts.iter()) {
        *slot = part.trim().parse::<i64>().ok()?;
    }
    let [hours, minutes, seconds, milliseconds] = values;
    if hours < 0 || minutes < 0 || seconds < 0 || milliseconds < 0 {
        return None;
    }
    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(milliseconds)?;
    if total as f64 > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some((total as f64, (total % 1_000) as f64))
}

fn parse_abc_i_viewer(lines: &[String]) -> Parsed {
    let xml = joined(lines);
    let marker = xml.contains("<reel");
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut components: Vec<(f64, f64)> = Vec::new();
    let mut errors = 0usize;
    let mut all_two_digit_ms = true;

    let section: &str = match find_open_tag(&xml, 0, "reel") {
        Some(open) if open.self_closing => "",
        Some(open) => match element_body(&xml, &open, "reel") {
            Some((body, _)) => body,
            None => {
                // An unclosed reel is the C# whole-document parse failure.
                return Parsed {
                    paragraphs,
                    errors: 1,
                    load_marker: marker,
                    detect_marker: marker,
                };
            }
        },
        None => "",
    };

    let mut pos = 0usize;
    while let Some(open) = find_open_tag(section, pos, "title") {
        let tag = &section[open.start..=open.end];
        let start_raw = attribute_decoded(tag, "start");
        let end_raw = attribute_decoded(tag, "end");
        let (Some(start_s), Some(end_s)) = (&start_raw, &end_raw) else {
            errors += 1;
            pos = open.end + 1;
            continue;
        };
        let two_digit = |s: &str| s.len() == 11 && s.as_bytes().get(8) == Some(&b':');
        if all_two_digit_ms && !(two_digit(start_s) && two_digit(end_s)) {
            all_two_digit_ms = false;
        }
        let (body, after) = match element_body(section, &open, "title") {
            Some(pair) => pair,
            None => {
                errors += 1;
                break;
            }
        };
        pos = after;
        let (Some((start_ms, start_comp)), Some((end_ms, end_comp))) =
            (parse_abc_time(start_s), parse_abc_time(end_s))
        else {
            errors += 1;
            continue;
        };
        let text = xml_inner_text(body).replace('|', NEWLINE);
        paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
        components.push((start_comp, end_comp));
    }

    if all_two_digit_ms {
        for (paragraph, (start_comp, end_comp)) in paragraphs.iter_mut().zip(components.iter()) {
            paragraph.start_time.total_milliseconds =
                paragraph.start_time.total_milliseconds - start_comp + start_comp * 10.0;
            paragraph.end_time.total_milliseconds =
                paragraph.end_time.total_milliseconds - end_comp + end_comp * 10.0;
        }
    }

    Parsed {
        paragraphs,
        errors,
        load_marker: marker,
        detect_marker: marker,
    }
}

impl SubtitleFormat for AbcIViewer {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "ABC iView"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        parse_abc_i_viewer(lines).detected()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        parse_abc_i_viewer(lines).into_subtitle(subtitle, "ABC iView")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<root fps=\"25\" movie=\"program title\" language=\"GBR:English (UK)\" font=\"Arial\" style=\"normal\" size=\"48\">\n");
        if subtitle.paragraphs.is_empty() {
            out.push_str("  <reel start=\"\" first=\"\" last=\"\" />\n");
        } else {
            out.push_str("  <reel start=\"\" first=\"\" last=\"\">\n");
            for paragraph in &subtitle.paragraphs {
                let joined_text = paragraph
                    .text
                    .replace("\r\n", "|")
                    .replace(['\n', '\r'], "|");
                let plain = remove_html_tags_true(&joined_text);
                out.push_str(&format!(
                    "    <title start=\"{}\" end=\"{}\">{}</title>\n",
                    abc_format_time(paragraph.start_time.total_milliseconds),
                    abc_format_time(paragraph.end_time.total_milliseconds),
                    escape_xml_text(&plain)
                ));
            }
            out.push_str("  </reel>\n");
        }
        out.push_str("</root>");
        Ok(out)
    }
}

// ============================================================================
// AdobeAfterEffectsFTME (Adobe After Effects ft-MarkerExporter, .xml)
// ============================================================================

/// Adobe After Effects ft-MarkerExporter (`.xml`).
#[derive(Debug)]
pub struct AdobeAfterEffectsFtme;

/// Alias spelled as in C#.
pub type AdobeAfterEffectsFTME = AdobeAfterEffectsFtme;

/// Format seconds like .NET's invariant general format for common
/// magnitudes (Rust `Display` agrees outside exponent notation).
fn format_seconds(value: f64) -> String {
    format!("{value}")
}

fn parse_seconds(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

fn parse_adobe_after_effects(lines: &[String]) -> Parsed {
    let xml = joined(lines);
    let marker = xml.contains("<layers") || xml.contains("<marker>");
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;

    let mut pos = 0usize;
    while let Some(open) = find_open_tag(&xml, pos, "marker") {
        if open.self_closing {
            errors += 1;
            pos = open.end + 1;
            continue;
        }
        let Some((body, after)) = element_body(&xml, &open, "marker") else {
            errors += 1;
            break;
        };
        pos = after;
        let child_value = |name: &str| -> Option<String> {
            let child = find_open_tag(body, 0, name)?;
            attribute_decoded(&body[child.start..=child.end], "value")
        };
        let (Some(comment), Some(time_s), Some(duration_s)) = (
            child_value("comment"),
            child_value("time"),
            child_value("duration"),
        ) else {
            errors += 1;
            continue;
        };
        let (Some(start_s), Some(duration_s)) =
            (parse_seconds(&time_s), parse_seconds(&duration_s))
        else {
            errors += 1;
            continue;
        };
        let start_ms = start_s * TimeCode::BASE_UNIT;
        let end_ms = (start_s + duration_s) * TimeCode::BASE_UNIT;
        if start_ms.abs() > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
            || end_ms.abs() > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
        {
            errors += 1;
            continue;
        }
        let text = comment.replace("||", NEWLINE);
        paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
    }

    Parsed {
        paragraphs,
        errors,
        load_marker: marker,
        detect_marker: marker,
    }
}

impl SubtitleFormat for AdobeAfterEffectsFtme {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Adobe After Effects ft-MarkerExporter"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        parse_adobe_after_effects(lines).detected()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        parse_adobe_after_effects(lines)
            .into_subtitle(subtitle, "Adobe After Effects ft-MarkerExporter")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<xml>\n");
        out.push_str("  <general>\n");
        out.push_str("    <version>1</version>\n");
        out.push_str("  </general>\n");
        out.push_str("  <layers>\n");
        if subtitle.paragraphs.is_empty() {
            out.push_str("    <layer name=\"myLayer\" index=\"1\" />\n");
        } else {
            out.push_str("    <layer name=\"myLayer\" index=\"1\">\n");
            for paragraph in &subtitle.paragraphs {
                let plain = remove_html_tags_true(&paragraph.text)
                    .replace("\r\n", "||")
                    .replace(['\n', '\r'], "||");
                let start = paragraph.start_time.total_milliseconds / TimeCode::BASE_UNIT;
                let duration = (paragraph.end_time.total_milliseconds
                    - paragraph.start_time.total_milliseconds)
                    / TimeCode::BASE_UNIT;
                out.push_str("      <marker>\n");
                out.push_str(&format!(
                    "        <comment value=\"{}\" />\n",
                    escape_xml_attribute(&plain)
                ));
                out.push_str(&format!(
                    "        <time value=\"{}\" />\n",
                    format_seconds(start)
                ));
                out.push_str(&format!(
                    "        <duration value=\"{}\" />\n",
                    format_seconds(duration)
                ));
                out.push_str("      </marker>\n");
            }
            out.push_str("    </layer>\n");
        }
        out.push_str("  </layers>\n");
        out.push_str("</xml>");
        Ok(out)
    }
}

// ============================================================================
// Cappella (.detx)
// ============================================================================

/// Cappella (`.detx`).
#[derive(Debug)]
pub struct Cappella;

fn parse_cappella(lines: &[String]) -> Parsed {
    let xml = joined(lines);
    let load_marker = xml.contains("<detx");
    let detect_marker = load_marker && xml.contains("<lipsync ");
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;

    // Restrict the scan to <body> when one is present, as the C# XPath does.
    let section: &str = match find_open_tag(&xml, 0, "body") {
        Some(open) if open.self_closing => "",
        Some(open) => element_body(&xml, &open, "body").map_or("", |(body, _)| body),
        None => &xml,
    };

    let mut pos = 0usize;
    while let Some(open) = find_open_tag(section, pos, "line") {
        if open.self_closing {
            pos = open.end + 1;
            continue;
        }
        let Some((line_body, after)) = element_body(section, &open, "line") else {
            errors += 1;
            break;
        };
        pos = after;

        let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
        let mut line_error = false;
        let mut inner_pos = 0usize;
        loop {
            let text_tag = find_open_tag(line_body, inner_pos, "text");
            let sync_tag = find_open_tag(line_body, inner_pos, "lipsync");
            let (is_text, tag) = match (text_tag, sync_tag) {
                (Some(t), Some(s)) => {
                    if t.start <= s.start {
                        (true, t)
                    } else {
                        (false, s)
                    }
                }
                (Some(t), None) => (true, t),
                (None, Some(s)) => (false, s),
                (None, None) => break,
            };
            if is_text {
                let Some((inner, after_inner)) = element_body(line_body, &tag, "text") else {
                    line_error = true;
                    break;
                };
                inner_pos = after_inner;
                let inner_text = xml_inner_text(inner);
                paragraph.text = format!("{}{NEWLINE}{inner_text}", paragraph.text)
                    .trim()
                    .to_string();
            } else {
                let tag_text = &line_body[tag.start..=tag.end];
                let kind = attribute_decoded(tag_text, "type");
                let tc = attribute_decoded(tag_text, "timecode");
                let advance = if tag.self_closing {
                    tag.end + 1
                } else {
                    match element_body(line_body, &tag, "lipsync") {
                        Some((_, after_inner)) => after_inner,
                        None => {
                            line_error = true;
                            break;
                        }
                    }
                };
                inner_pos = advance;
                if let (Some(kind), Some(tc)) = (kind.as_deref(), tc.as_deref()) {
                    let tc_ms = parse_hhmmssff_loose(tc);
                    match kind {
                        "in_open" => paragraph.start_time = TimeCode::new(tc_ms),
                        "out_open" => paragraph.end_time = TimeCode::new(tc_ms),
                        "mpb" => {
                            paragraph.end_time = TimeCode::new(tc_ms);
                            let finished = std::mem::replace(
                                &mut paragraph,
                                Paragraph::new(
                                    0,
                                    "",
                                    TimeCode::new(tc_ms + MINIMUM_MILLISECONDS_BETWEEN_LINES),
                                    TimeCode::new(0.0),
                                ),
                            );
                            if !finished.text.trim().is_empty() {
                                paragraphs.push(finished);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if line_error {
            errors += 1;
        } else if !paragraph.text.trim().is_empty() {
            paragraphs.push(paragraph);
        }
    }

    Parsed {
        paragraphs,
        errors,
        load_marker,
        detect_marker,
    }
}

impl SubtitleFormat for Cappella {
    fn extension(&self) -> &str {
        "detx"
    }

    fn name(&self) -> &str {
        "Cappella"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        parse_cappella(lines).detected()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        parse_cappella(lines).into_subtitle(subtitle, "Cappella")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let last = subtitle
            .paragraphs
            .last()
            .map(|p| format_hhmmssff(&p.end_time))
            .unwrap_or_else(|| "00:00:00:00".to_string());
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<detx copyright=\"Chinkel S.A., 2007 - 2016\">\n");
        out.push_str("  <header>\n");
        out.push_str("    <cappella version=\"3.7.0\" />\n");
        out.push_str(&format!(
            "    <last_position timecode=\"{last}\" track=\"0\" />\n"
        ));
        out.push_str("  </header>\n");
        out.push_str("  <roles>\n");
        out.push_str(
            "    <role color=\"#000000\" description=\"subtitle\" id=\"sub\" name=\"sub\" />\n",
        );
        out.push_str("  </roles>\n");
        if subtitle.paragraphs.is_empty() {
            out.push_str("  <body />\n");
        } else {
            out.push_str("  <body>\n");
            for paragraph in &subtitle.paragraphs {
                let plain = remove_html_tags_true(&unbreak_line(&paragraph.text));
                out.push_str("    <line role=\"sub\" track=\"0\">\n");
                out.push_str(&format!(
                    "      <lipsync timecode=\"{}\" type=\"in_open\" />\n",
                    format_hhmmssff(&paragraph.start_time)
                ));
                out.push_str(&format!("      <text>{}</text>\n", escape_xml_text(&plain)));
                out.push_str(&format!(
                    "      <lipsync timecode=\"{}\" type=\"out_open\" />\n",
                    format_hhmmssff(&paragraph.end_time)
                ));
                out.push_str("    </line>\n");
            }
            out.push_str("  </body>\n");
        }
        out.push_str("</detx>");
        Ok(out)
    }
}

// ============================================================================
// CaptionAssistant (.cac)
// ============================================================================

/// Caption Assistant (`.cac`).
#[derive(Debug)]
pub struct CaptionAssistant;

/// The strict C# `CaptionAssistant.DecodeTimeCode`: fields split on `:`
/// or `;` with empty fields dropped, the first four parsed as integers.
fn decode_caption_assistant_time(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text
        .split([':', ';'])
        .filter(|part| !part.is_empty())
        .collect();
    let fields = parts.get(..4)?;
    let mut values = [0i64; 4];
    for (slot, part) in values.iter_mut().zip(fields.iter()) {
        *slot = part.trim().parse::<i64>().ok()?;
    }
    let [hours, minutes, seconds, frames] = values;
    if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
        return None;
    }
    let whole = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?;
    let total = whole as f64 + frames_to_milliseconds_max_999(frames as f64);
    (total.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total))
        .then_some(TimeCode::new(total))
}

fn parse_caption_assistant(lines: &[String]) -> Parsed {
    let xml = joined(lines);
    // Detection needs the exact C# markers; loading also accepts the
    // self-closing <CaptionData /> the writer emits for an empty subtitle.
    let load_marker = xml.contains("<CaptionAssistant>") && xml.contains("<CaptionData");
    let detect_marker = xml.contains("<CaptionAssistant>") && xml.contains("<CaptionData>");
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;

    let mut pos = 0usize;
    while let Some(open) = find_open_tag(&xml, pos, "CaptionDetail") {
        let tag = &xml[open.start..=open.end];
        let caption_text = attribute_decoded(tag, "CaptionText");
        let position_in = attribute_decoded(tag, "PositionIn");
        let position_out = attribute_decoded(tag, "PositionOut");
        let align = attribute_decoded(tag, "Align");
        pos = if open.self_closing {
            open.end + 1
        } else {
            element_body(&xml, &open, "CaptionDetail").map_or(open.end + 1, |(_, after)| after)
        };
        let (Some(caption_text), Some(position_in), Some(position_out)) =
            (caption_text, position_in, position_out)
        else {
            errors += 1;
            continue;
        };
        let (Some(start), Some(end)) = (
            decode_caption_assistant_time(&position_in),
            decode_caption_assistant_time(&position_out),
        ) else {
            errors += 1;
            continue;
        };
        let mut text = caption_text.trim().to_string();
        if let Some(align) = align.as_deref().map(str::trim) {
            if align.eq_ignore_ascii_case("left") {
                text = format!("{{\\an1}}{text}");
            } else if align.eq_ignore_ascii_case("right") {
                text = format!("{{\\an3}}{text}");
            }
        }
        paragraphs.push(Paragraph::new(0, text, start, end));
    }

    Parsed {
        paragraphs,
        errors,
        load_marker,
        detect_marker,
    }
}

impl SubtitleFormat for CaptionAssistant {
    fn extension(&self) -> &str {
        "cac"
    }

    fn name(&self) -> &str {
        "Caption Assistant"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        parse_caption_assistant(lines).detected()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        parse_caption_assistant(lines).into_subtitle(subtitle, "Caption Assistant")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<CaptionAssistant>\n");
        if subtitle.paragraphs.is_empty() {
            out.push_str("  <CaptionData />\n");
        } else {
            out.push_str("  <CaptionData>\n");
            for paragraph in &subtitle.paragraphs {
                let align = if paragraph.text.starts_with("{\\an1}")
                    || paragraph.text.starts_with("{\\an4}")
                    || paragraph.text.starts_with("{\\an7}")
                {
                    "Left"
                } else if paragraph.text.starts_with("{\\an3}")
                    || paragraph.text.starts_with("{\\an6}")
                    || paragraph.text.starts_with("{\\an9}")
                {
                    "Right"
                } else {
                    "Center"
                };
                let plain = remove_html_tags_true(&paragraph.text);
                out.push_str(&format!(
                    "    <CaptionDetail PositionIn=\"{}\" PositionOut=\"{}\" CaptionText=\"{}\" Align=\"{align}\" CaptionType=\"608CC1\" />\n",
                    format_hhmmssff(&paragraph.start_time),
                    format_hhmmssff(&paragraph.end_time),
                    escape_xml_attribute(&plain)
                ));
            }
            out.push_str("  </CaptionData>\n");
        }
        out.push_str("</CaptionAssistant>");
        Ok(out)
    }
}

// ============================================================================
// CaptionsInc (Caption Inc, .cin) - path-reading text format
// ============================================================================

/// Caption Inc (`.cin`): a text-trait format whose load reads the file at
/// `file_name`, following the C# `LoadSubtitle` which ignores `lines`.
#[derive(Debug)]
pub struct CaptionsInc;

/// Read a file through a size-capped reader (never `read_to_end`).
fn read_capped(file_name: &str, limit: u64) -> std::io::Result<Vec<u8>> {
    let file = fs::File::open(file_name)?;
    let mut reader = file.take(limit);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    Ok(bytes)
}

/// Decode bytes as C# `Encoding.ASCII` does: non-ASCII becomes `?`.
fn ascii_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { '?' })
        .collect()
}

/// The 8 bytes at `start`, when they lie inside `buffer`.
fn slice_at(buffer: &[u8], start: usize, len: usize) -> Option<&[u8]> {
    start
        .checked_add(len)
        .and_then(|end| buffer.get(start..end))
}

/// The C# `CaptionsInc.DecodeTimestamp` over an 8-digit `HHMMSSFF` ASCII
/// string: pairs of digits, frames capped at 999 ms, `0` on any failure.
fn decode_timestamp(text: &str) -> TimeCode {
    let pair =
        |range: std::ops::Range<usize>| text.get(range).and_then(|s| s.trim().parse::<i64>().ok());
    let (Some(hours), Some(minutes), Some(seconds), Some(frames)) =
        (pair(0..2), pair(2..4), pair(4..6), pair(6..8))
    else {
        return TimeCode::new(0.0);
    };
    if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
        return TimeCode::new(0.0);
    }
    let Some(whole) = hours
        .checked_mul(3_600_000)
        .and_then(|h| h.checked_add(minutes.checked_mul(60_000)?))
        .and_then(|m| m.checked_add(seconds.checked_mul(1_000)?))
    else {
        return TimeCode::new(0.0);
    };
    let total = whole as f64 + frames_to_milliseconds_max_999(frames as f64);
    if total.is_finite() && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        TimeCode::new(total)
    } else {
        TimeCode::new(0.0)
    }
}

/// The timestamp in the 8 bytes at `start`, when they are a C#
/// `Utilities.IsInteger` string.
fn timestamp_at(buffer: &[u8], start: usize) -> Option<TimeCode> {
    let slice = slice_at(buffer, start, 8)?;
    let text = ascii_string(slice);
    is_integer(&text).then(|| decode_timestamp(&text))
}

/// A faithful, bounds-checked walk of the C# CaptionsInc record scan.
fn parse_captions_inc(buffer: &[u8]) -> Vec<Paragraph> {
    let limit = buffer.len().saturating_sub(CIN_TAIL_MARGIN);
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut last_index: Option<usize> = None;
    let mut i = CIN_RECORD_START;

    while i < limit {
        let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
        let mut added_index: Option<usize> = None;

        while i < limit && buffer.get(i) != Some(&0xFE) {
            i += 1;
        }
        if buffer.get(i) == Some(&0xFE) {
            i += 4;
            if let Some(start) = timestamp_at(buffer, i) {
                paragraph.start_time = start;
            }
            i += 8;
        }

        // Skip style/control bytes to the first text byte (or the
        // 0x14 0x2c text-end marker), exactly as the C# scan does.
        let mut start_found = false;
        let mut text_end = false;
        while !start_found && !text_end && i < limit {
            let Some(&byte) = buffer.get(i) else { break };
            let mut skip = false;
            match byte {
                0x0D => i += 1,
                0x0A => skip = true,
                0x14 if buffer.get(i + 1) == Some(&0x2C) => text_end = true,
                b if b <= 0x20 => i += 1,
                _ => start_found = true,
            }
            if !skip {
                i += 1;
            }
        }
        i += 1;

        if !text_end {
            i = i.saturating_sub(2);
            let mut sb = String::new();
            while !text_end && i < limit {
                let Some(&byte) = buffer.get(i) else { break };
                if (byte == 0x14 && buffer.get(i + 1) == Some(&0x2C))
                    || (byte == 0x0D && buffer.get(i + 1) == Some(&0x0A))
                {
                    text_end = true;
                } else if byte <= 0x17 {
                    if !sb.ends_with(NEWLINE) {
                        sb.push_str(NEWLINE);
                    }
                    i += 1;
                } else {
                    let (decoded, _, _) = WINDOWS_1252.decode(&buffer[i..i + 1]);
                    sb.push_str(&decoded);
                }
                i += 1;
            }
            i += 1;
            if !sb.is_empty() {
                paragraph.text = sb.trim().to_string();
                paragraphs.push(paragraph.clone());
                added_index = Some(paragraphs.len() - 1);
                last_index = added_index;
            }
        }

        // End time: a 0xFE here carries it four bytes on; otherwise the
        // scan runs to the next line feed and checks for a 0xFE there.
        let mut end_time: Option<TimeCode> = None;
        if buffer.get(i) == Some(&0xFE) {
            end_time = timestamp_at(buffer, i + 4);
            while i < buffer.len() && buffer.get(i) != Some(&0x0A) {
                i += 1;
            }
            i += 1;
        } else {
            while i < buffer.len() && buffer.get(i) != Some(&0x0A) {
                i += 1;
            }
            i += 1;
            if i.checked_add(12).is_some_and(|end| end <= buffer.len())
                && buffer.get(i) == Some(&0xFE)
            {
                end_time = timestamp_at(buffer, i + 4);
            }
        }
        if let Some(end) = end_time {
            if let Some(index) = added_index {
                paragraphs[index].end_time = end;
            } else {
                paragraph.end_time = end;
            }
        }
    }

    if let Some(index) = last_index {
        let duration = paragraphs[index].end_time.total_milliseconds
            - paragraphs[index].start_time.total_milliseconds;
        if duration > SUBTITLE_MAXIMUM_DISPLAY_MILLISECONDS {
            let optimal = optimal_display_milliseconds(
                &paragraphs[index].text.clone(),
                OPTIMAL_CHARACTERS_PER_SECOND,
            );
            paragraphs[index].end_time =
                TimeCode::new(paragraphs[index].start_time.total_milliseconds + optimal);
        }
    }
    paragraphs
}

impl SubtitleFormat for CaptionsInc {
    fn extension(&self) -> &str {
        "cin"
    }

    fn name(&self) -> &str {
        "Caption Inc"
    }

    fn is_mine(&self, _lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() || !Path::new(file_name).is_file() {
            return false;
        }
        if !file_name.to_ascii_lowercase().ends_with(".cin") {
            return false;
        }
        match read_capped(file_name, CIN_MAX_READ) {
            Ok(buffer) => !parse_captions_inc(&buffer).is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let buffer = read_capped(file_name, CIN_MAX_READ).map_err(|error| {
            FormatError::LoadFailed(format!("cannot read {file_name}: {error}"))
        })?;
        let paragraphs = parse_captions_inc(&buffer);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Caption Inc captions found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Caption Inc is read-only in the text trait: the C# ToText returns \
             \"Not supported!\" (writing is the separate binary Save)"
                .to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn cue(number: i32, text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start), TimeCode::new(end))
    }

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut sub = Subtitle::empty();
        for (index, &(text, start, end)) in cues.iter().enumerate() {
            sub.paragraphs.push(cue(index as i32 + 1, text, start, end));
        }
        sub
    }

    /// A uniquely named file in the system temporary directory.
    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(suffix: &str, bytes: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("w17a-{}-{unique}-{suffix}", std::process::id()));
            std::fs::write(&path, bytes).expect("the fixture writes");
            Self { path }
        }

        fn name(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn names_and_extensions_match_csharp() {
        assert_eq!(AbcIViewer.name(), "ABC iView");
        assert_eq!(AbcIViewer.extension(), "xml");
        assert_eq!(
            AdobeAfterEffectsFtme.name(),
            "Adobe After Effects ft-MarkerExporter"
        );
        assert_eq!(AdobeAfterEffectsFtme.extension(), "xml");
        let aliased: AdobeAfterEffectsFTME = AdobeAfterEffectsFtme;
        assert_eq!(aliased.name(), "Adobe After Effects ft-MarkerExporter");
        assert_eq!(Cappella.name(), "Cappella");
        assert_eq!(Cappella.extension(), "detx");
        assert_eq!(CaptionAssistant.name(), "Caption Assistant");
        assert_eq!(CaptionAssistant.extension(), "cac");
        assert_eq!(CaptionsInc.name(), "Caption Inc");
        assert_eq!(CaptionsInc.extension(), "cin");
    }

    // -- ABC iView ---------------------------------------------------------

    const ABC_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<root fps=\"25\"><reel start=\"\" first=\"\" last=\"\">\n",
        "<title start=\"00:00:01:123\" end=\"00:00:03:500\">Hello|world</title>\n",
        "<title start=\"00:00:04:000\" end=\"00:00:05:250\">Second &amp; third</title>\n",
        "</reel></root>"
    );

    #[test]
    fn abc_detects_only_its_own_document() {
        assert!(AbcIViewer.is_mine(&lines(ABC_FIXTURE), "a.xml"));
        assert!(!AbcIViewer.is_mine(&lines("<root><title/></root>"), "a.xml"));
        assert!(!AbcIViewer.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"), "a.srt"));
        assert!(!AbcIViewer.is_mine(&lines(""), "a.xml"));
    }

    #[test]
    fn abc_loads_three_digit_milliseconds_without_scaling() {
        let mut sub = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut sub, &lines(ABC_FIXTURE), "a.xml")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello\nworld");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1123.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 3500.0);
        assert_eq!(sub.paragraphs[1].text, "Second & third");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 4000.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 5250.0);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn abc_scales_two_digit_milliseconds_by_ten() {
        let doc = concat!(
            "<root><reel>",
            "<title start=\"00:00:01:12\" end=\"00:00:03:05\">Two digit</title>",
            "</reel></root>"
        );
        let mut sub = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut sub, &lines(doc), "a.xml")
            .expect("loads");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1120.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 3050.0);

        // One three-digit time anywhere disables the scaling for every cue,
        // exactly like the C# allTwoCifferMs flag.
        let mixed = concat!(
            "<root><reel>",
            "<title start=\"00:00:01:12\" end=\"00:00:03:05\">A</title>",
            "<title start=\"00:00:04:000\" end=\"00:00:05:250\">B</title>",
            "</reel></root>"
        );
        let mut sub = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut sub, &lines(mixed), "a.xml")
            .expect("loads");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1012.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 5250.0);
    }

    #[test]
    fn abc_write_then_load_round_trip() {
        let original = subtitle(&[
            ("<i>Hello</i>\nworld & more", 1000.0, 3500.0),
            ("Plain", 4000.0, 5000.0),
        ]);
        let written = AbcIViewer
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(written.contains("<root fps=\"25\""), "{written}");
        assert!(written.contains("start=\"00:00:01:00\""), "{written}");
        assert!(written.contains("end=\"00:00:03:500\""), "{written}");
        assert!(written.contains("Hello|world &amp; more"), "{written}");
        assert!(AbcIViewer.is_mine(&lines(&written), "a.xml"));

        let mut reloaded = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .expect("reloads");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nworld & more");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds, 1000.0);
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds, 3500.0);
    }

    #[test]
    fn abc_empty_document_loads_empty_and_malformed_is_skipped() {
        let written = AbcIViewer
            .to_text(&Subtitle::empty(), "t".to_string())
            .expect("writes");
        let mut reloaded = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .expect("an empty reel loads");
        assert!(reloaded.paragraphs.is_empty());
        assert!(!AbcIViewer.is_mine(&lines(&written), "a.xml"));

        // Missing end attribute: that cue is an error, the valid one loads.
        let doc = concat!(
            "<root><reel>",
            "<title start=\"00:00:01:000\">No end</title>",
            "<title start=\"00:00:02:000\" end=\"00:00:03:000\">Good</title>",
            "</reel></root>"
        );
        let mut sub = Subtitle::empty();
        AbcIViewer
            .load_subtitle(&mut sub, &lines(doc), "a.xml")
            .expect("one cue loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Good");
        // One good cue against one error is not a detection (C# base rule).
        assert!(!AbcIViewer.is_mine(&lines(doc), "a.xml"));

        let mut sub = Subtitle::empty();
        assert!(
            AbcIViewer
                .load_subtitle(&mut sub, &lines("garbage"), "a.xml")
                .is_err()
        );
        let mut sub = Subtitle::empty();
        assert!(
            AbcIViewer
                .load_subtitle(&mut sub, &lines("<root><reel><title"), "a.xml")
                .is_err()
        );
    }

    // -- Adobe After Effects ft-MarkerExporter -----------------------------

    const ADOBE_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<xml><general><version>1</version></general><layers>",
        "<layer name=\"myLayer\" index=\"1\">",
        "<marker><comment value=\"Hello||world\"/><time value=\"1.5\"/><duration value=\"2.25\"/></marker>",
        "<marker><comment value=\"Second &amp; more\"/><time value=\"10\"/><duration value=\"0.5\"/></marker>",
        "</layer></layers></xml>"
    );

    #[test]
    fn adobe_detects_only_its_own_document() {
        assert!(AdobeAfterEffectsFtme.is_mine(&lines(ADOBE_FIXTURE), "a.xml"));
        assert!(!AdobeAfterEffectsFtme.is_mine(&lines(ABC_FIXTURE), "a.xml"));
        assert!(!AdobeAfterEffectsFtme.is_mine(&lines("<xml><layers></layers></xml>"), "a.xml"));
    }

    #[test]
    fn adobe_loads_seconds_and_duration() {
        let mut sub = Subtitle::empty();
        AdobeAfterEffectsFtme
            .load_subtitle(&mut sub, &lines(ADOBE_FIXTURE), "a.xml")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello\nworld");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1500.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 3750.0);
        assert_eq!(sub.paragraphs[1].text, "Second & more");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 10_000.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 10_500.0);
    }

    #[test]
    fn adobe_write_then_load_round_trip() {
        let original = subtitle(&[
            ("<b>Hi</b>\nthere", 1500.0, 3750.0),
            ("Next", 10_000.0, 10_500.0),
        ]);
        let written = AdobeAfterEffectsFtme
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(
            written.contains("<layer name=\"myLayer\" index=\"1\">"),
            "{written}"
        );
        assert!(
            written.contains("<comment value=\"Hi||there\" />"),
            "{written}"
        );
        assert!(written.contains("<time value=\"1.5\" />"), "{written}");
        assert!(written.contains("<duration value=\"2.25\" />"), "{written}");
        assert!(AdobeAfterEffectsFtme.is_mine(&lines(&written), "a.xml"));

        let mut reloaded = Subtitle::empty();
        AdobeAfterEffectsFtme
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .expect("reloads");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hi\nthere");
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds, 3750.0);
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds,
            10_000.0
        );
    }

    #[test]
    fn adobe_empty_and_malformed_documents() {
        let written = AdobeAfterEffectsFtme
            .to_text(&Subtitle::empty(), "t".to_string())
            .expect("writes");
        let mut reloaded = Subtitle::empty();
        AdobeAfterEffectsFtme
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .expect("an empty layer loads");
        assert!(reloaded.paragraphs.is_empty());
        assert!(!AdobeAfterEffectsFtme.is_mine(&lines(&written), "a.xml"));

        // A marker without a duration is skipped and counts as an error.
        let doc = concat!(
            "<xml><layers><layer>",
            "<marker><comment value=\"Bad\"/><time value=\"1\"/></marker>",
            "<marker><comment value=\"Good\"/><time value=\"2\"/><duration value=\"1\"/></marker>",
            "</layer></layers></xml>"
        );
        let mut sub = Subtitle::empty();
        AdobeAfterEffectsFtme
            .load_subtitle(&mut sub, &lines(doc), "a.xml")
            .expect("one marker loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Good");

        let mut sub = Subtitle::empty();
        assert!(
            AdobeAfterEffectsFtme
                .load_subtitle(&mut sub, &lines("<xml/>"), "a.xml")
                .is_err()
        );
    }

    // -- Cappella ------------------------------------------------------------

    const CAPPELLA_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<detx copyright=\"Chinkel S.A., 2007 - 2016\"><header>",
        "<cappella version=\"3.7.0\" /><last_position timecode=\"00:00:05:00\" track=\"0\" />",
        "</header><roles><role color=\"#000000\" description=\"subtitle\" id=\"sub\" name=\"sub\" /></roles>",
        "<body>",
        "<line role=\"sub\" track=\"0\">",
        "<lipsync timecode=\"00:00:01:12\" type=\"in_open\" />",
        "<text>Hello</text><text>world</text>",
        "<lipsync timecode=\"00:00:03:00\" type=\"out_open\" />",
        "</line>",
        "</body></detx>"
    );

    #[test]
    fn cappella_detects_only_with_detx_and_lipsync() {
        assert!(Cappella.is_mine(&lines(CAPPELLA_FIXTURE), "a.detx"));
        assert!(!Cappella.is_mine(&lines("<detx><body></body></detx>"), "a.detx"));
        assert!(!Cappella.is_mine(&lines(ADOBE_FIXTURE), "a.xml"));
    }

    #[test]
    fn cappella_loads_joined_text_and_frame_times() {
        let mut sub = Subtitle::empty();
        Cappella
            .load_subtitle(&mut sub, &lines(CAPPELLA_FIXTURE), "a.detx")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nworld");
        // 12 frames at 23.976 -> 500 ms.
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1500.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 3000.0);
    }

    #[test]
    fn cappella_mpb_splits_the_cue_with_the_minimum_gap() {
        let doc = concat!(
            "<detx><body><line role=\"sub\" track=\"0\">",
            "<lipsync timecode=\"00:00:01:00\" type=\"in_open\" />",
            "<text>First</text>",
            "<lipsync timecode=\"00:00:02:00\" type=\"mpb\" />",
            "<text>Second</text>",
            "<lipsync timecode=\"00:00:04:00\" type=\"out_open\" />",
            "</line></body></detx>"
        );
        let mut sub = Subtitle::empty();
        Cappella
            .load_subtitle(&mut sub, &lines(doc), "a.detx")
            .expect("loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "First");
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 2000.0);
        assert_eq!(sub.paragraphs[1].text, "Second");
        // mpb time plus the 24 ms minimum between lines.
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 2024.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 4000.0);
    }

    #[test]
    fn cappella_write_then_load_round_trip() {
        let original = subtitle(&[
            ("<i>Hello</i>\nworld", 1000.0, 3000.0),
            ("Second", 4000.0, 5000.0),
        ]);
        let written = Cappella
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(
            written.contains("copyright=\"Chinkel S.A., 2007 - 2016\""),
            "{written}"
        );
        // last_position carries the last cue's end time.
        assert!(written.contains("timecode=\"00:00:05:00\""), "{written}");
        // UnbreakLine: the newline becomes a space.
        assert!(written.contains("<text>Hello world</text>"), "{written}");
        assert!(Cappella.is_mine(&lines(&written), "a.detx"));

        let mut reloaded = Subtitle::empty();
        Cappella
            .load_subtitle(&mut reloaded, &lines(&written), "a.detx")
            .expect("reloads");
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello world");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds, 1000.0);
        assert_eq!(reloaded.paragraphs[1].end_time.total_milliseconds, 5000.0);
    }

    #[test]
    fn cappella_empty_document_loads_empty_but_is_not_detected() {
        let written = Cappella
            .to_text(&Subtitle::empty(), "t".to_string())
            .expect("writes");
        assert!(written.contains("<body />"), "{written}");
        let mut reloaded = Subtitle::empty();
        Cappella
            .load_subtitle(&mut reloaded, &lines(&written), "a.detx")
            .expect("empty detx loads");
        assert!(reloaded.paragraphs.is_empty());
        assert!(!Cappella.is_mine(&lines(&written), "a.detx"));

        let mut sub = Subtitle::empty();
        assert!(
            Cappella
                .load_subtitle(&mut sub, &lines("<xml/>"), "a.detx")
                .is_err()
        );
    }

    // -- Caption Assistant ---------------------------------------------------

    const CAPTION_ASSISTANT_FIXTURE: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
        "<CaptionAssistant><CaptionData>",
        "<CaptionDetail PositionIn=\"00:00:01:00\" PositionOut=\"00:00:03:00\" CaptionText=\"  Left cue  \" Align=\"Left\" CaptionType=\"608CC1\" />",
        "<CaptionDetail PositionIn=\"00:00:04;00\" PositionOut=\"00:00:05:12\" CaptionText=\"Right &amp; cue\" Align=\"right\" CaptionType=\"608CC1\" />",
        "<CaptionDetail PositionIn=\"00:00:06:00\" PositionOut=\"00:00:07:00\" CaptionText=\"Center cue\" Align=\"Center\" CaptionType=\"608CC1\" />",
        "</CaptionData></CaptionAssistant>"
    );

    #[test]
    fn caption_assistant_detects_only_its_markers() {
        assert!(CaptionAssistant.is_mine(&lines(CAPTION_ASSISTANT_FIXTURE), "a.cac"));
        assert!(!CaptionAssistant.is_mine(&lines(CAPPELLA_FIXTURE), "a.detx"));
        assert!(!CaptionAssistant.is_mine(&lines("<CaptionAssistant/>"), "a.cac"));
    }

    #[test]
    fn caption_assistant_loads_alignment_and_entities() {
        let mut sub = Subtitle::empty();
        CaptionAssistant
            .load_subtitle(&mut sub, &lines(CAPTION_ASSISTANT_FIXTURE), "a.cac")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 3);
        assert_eq!(sub.paragraphs[0].text, "{\\an1}Left cue");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1000.0);
        assert_eq!(sub.paragraphs[1].text, "{\\an3}Right & cue");
        // Semicolon separator accepted; 12 frames -> 500 ms.
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 4000.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 5500.0);
        assert_eq!(sub.paragraphs[2].text, "Center cue");
        assert_eq!(sub.paragraphs[2].number, 3);
    }

    #[test]
    fn caption_assistant_writer_maps_alignment_prefixes() {
        let original = subtitle(&[
            ("{\\an1}Left one", 1000.0, 2000.0),
            ("{\\an7}Left two", 3000.0, 4000.0),
            ("{\\an6}Right one", 5000.0, 6000.0),
            ("Plain", 7000.0, 8000.0),
        ]);
        let written = CaptionAssistant
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert_eq!(written.matches("Align=\"Left\"").count(), 2, "{written}");
        assert_eq!(written.matches("Align=\"Right\"").count(), 1, "{written}");
        assert_eq!(written.matches("Align=\"Center\"").count(), 1, "{written}");
        assert!(written.contains("CaptionType=\"608CC1\""), "{written}");

        let mut reloaded = Subtitle::empty();
        CaptionAssistant
            .load_subtitle(&mut reloaded, &lines(&written), "a.cac")
            .expect("reloads");
        assert_eq!(reloaded.paragraphs.len(), 4);
        // an7 reads back as an1 per the C# reader; an6 as an3.
        assert_eq!(reloaded.paragraphs[0].text, "{\\an1}Left one");
        assert_eq!(reloaded.paragraphs[1].text, "{\\an1}Left two");
        assert_eq!(reloaded.paragraphs[2].text, "{\\an3}Right one");
        assert_eq!(reloaded.paragraphs[3].text, "Plain");
    }

    #[test]
    fn caption_assistant_attribute_escapes_round_trip() {
        let original = subtitle(&[("Quote \"x\" & <tag>\nnext", 1000.0, 2000.0)]);
        let written = CaptionAssistant
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(written.contains("&quot;x&quot;"), "{written}");
        assert!(written.contains("&amp;"), "{written}");
        assert!(written.contains("&#10;"), "{written}");
        let mut reloaded = Subtitle::empty();
        CaptionAssistant
            .load_subtitle(&mut reloaded, &lines(&written), "a.cac")
            .expect("reloads");
        assert_eq!(reloaded.paragraphs[0].text, "Quote \"x\" & <tag>\nnext");
    }

    #[test]
    fn caption_assistant_empty_and_malformed_documents() {
        let written = CaptionAssistant
            .to_text(&Subtitle::empty(), "t".to_string())
            .expect("writes");
        let mut reloaded = Subtitle::empty();
        CaptionAssistant
            .load_subtitle(&mut reloaded, &lines(&written), "a.cac")
            .expect("empty document loads");
        assert!(reloaded.paragraphs.is_empty());
        assert!(!CaptionAssistant.is_mine(&lines(&written), "a.cac"));

        // Missing CaptionText: skipped as an error, the valid cue loads.
        let doc = concat!(
            "<CaptionAssistant><CaptionData>",
            "<CaptionDetail PositionIn=\"00:00:01:00\" PositionOut=\"00:00:02:00\" />",
            "<CaptionDetail PositionIn=\"00:00:03:00\" PositionOut=\"00:00:04:00\" CaptionText=\"Good\" />",
            "</CaptionData></CaptionAssistant>"
        );
        let mut sub = Subtitle::empty();
        CaptionAssistant
            .load_subtitle(&mut sub, &lines(doc), "a.cac")
            .expect("one cue loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Good");

        let mut sub = Subtitle::empty();
        assert!(
            CaptionAssistant
                .load_subtitle(&mut sub, &lines("junk"), "a.cac")
                .is_err()
        );
    }

    // -- Caption Inc ---------------------------------------------------------

    /// Build a `.cin` buffer the C# reader accepts: a 256-byte header, then
    /// per cue `FE "002" start8 style-bytes text 14 2C FE "002" end8 CRLF`,
    /// with `14 74` between text lines and trailing padding for the
    /// reader's 20-byte tail margin. Text is encoded as Windows-1252.
    fn cin_bytes(cues: &[(&str, &str, &str)]) -> Vec<u8> {
        let mut bytes = vec![b' '; CIN_RECORD_START];
        for &(text, start8, end8) in cues {
            bytes.push(0xFE);
            bytes.extend_from_slice(b"002");
            bytes.extend_from_slice(start8.as_bytes());
            bytes.extend_from_slice(&[0x0D, 0x0A, 0x14, 0x20, 0x14, 0x2E, 0x14, 0x54, 0x17]);
            // The line-count indicator Save writes (0x22 one line, 0x21
            // more): the reader's start scan consumes it on the way to
            // the first text byte.
            bytes.push(if text.contains('\n') { 0x21 } else { 0x22 });
            for (line_index, line) in text.split('\n').enumerate() {
                if line_index > 0 {
                    bytes.extend_from_slice(&[0x14, 0x74]);
                }
                let (encoded, _, _) = WINDOWS_1252.encode(line);
                bytes.extend_from_slice(&encoded);
            }
            bytes.extend_from_slice(&[0x14, 0x2C]);
            bytes.push(0xFE);
            bytes.extend_from_slice(b"002");
            bytes.extend_from_slice(end8.as_bytes());
            bytes.extend_from_slice(&[0x0D, 0x0A]);
        }
        // Trailing text-end markers: the C# tail scan re-enters at
        // len-21, where an odd pad length lands it on a 0x14 0x2c pair,
        // so the padding ends without adding a phantom cue.
        for index in 0..63 {
            bytes.push(if index % 2 == 0 { 0x14 } else { 0x2C });
        }
        bytes
    }

    #[test]
    fn captions_inc_detects_only_an_existing_cin_file_with_cues() {
        let bytes = cin_bytes(&[("Hello", "00000100", "00000300")]);
        let cin = TempFile::new("captions.cin", &bytes);
        assert!(CaptionsInc.is_mine(&[], &cin.name()));

        // The same bytes under another extension are not this format.
        let txt = TempFile::new("captions.txt", &bytes);
        assert!(!CaptionsInc.is_mine(&[], &txt.name()));

        // A .cin path that does not exist, and a bare file name, are not it.
        assert!(!CaptionsInc.is_mine(&[], "missing-file.cin"));
        assert!(!CaptionsInc.is_mine(&[], "captions.cin"));
        assert!(!CaptionsInc.is_mine(&[], ""));

        // Existing .cin bytes with no readable cue are not it either.
        let garbage_bytes: Vec<u8> = (0..601)
            .map(|i| if i % 2 == 0 { 0x14 } else { 0x2C })
            .collect();
        let garbage = TempFile::new("garbage.cin", &garbage_bytes);
        assert!(!CaptionsInc.is_mine(&[], &garbage.name()));
    }

    #[test]
    fn captions_inc_loads_records_frames_and_cp1252_text() {
        // "Café" carries CP1252 0xE9 for é; 12 frames = 500 ms at 23.976.
        let bytes = cin_bytes(&[
            ("Café\nsecond line", "00000112", "00000300"),
            ("Next cue", "00000400", "00000500"),
        ]);
        let file = TempFile::new("captions.cin", &bytes);
        let mut sub = Subtitle::empty();
        // The lines argument is ignored: the reader works from the path.
        CaptionsInc
            .load_subtitle(&mut sub, &[], &file.name())
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Café\nsecond line");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds, 1500.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 3000.0);
        assert_eq!(sub.paragraphs[0].number, 1);
        assert_eq!(sub.paragraphs[1].text, "Next cue");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 4000.0);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn captions_inc_caps_only_the_last_overlong_cue() {
        // First cue runs 19 s (kept); the last runs 19 s and is repaired to
        // its optimal display time (1000 ms for the two-letter text).
        let bytes = cin_bytes(&[
            ("First long cue", "00000100", "00002000"),
            ("Hi", "00002100", "00004000"),
        ]);
        let file = TempFile::new("captions.cin", &bytes);
        let mut sub = Subtitle::empty();
        CaptionsInc
            .load_subtitle(&mut sub, &[], &file.name())
            .expect("loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds, 20_000.0);
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds, 21_000.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds, 22_000.0);
    }

    #[test]
    fn captions_inc_to_text_refuses_and_bad_files_do_not_panic() {
        let result = CaptionsInc.to_text(&Subtitle::empty(), "t".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));

        let mut sub = Subtitle::empty();
        assert!(
            CaptionsInc
                .load_subtitle(&mut sub, &[], "missing-file.cin")
                .is_err()
        );

        // Truncated records and random bytes: an error, never a panic.
        for bytes in [
            vec![0u8; 10],
            vec![b' '; 256],
            cin_bytes(&[("Hello", "00000100", "00000300")])[..280].to_vec(),
            vec![0xFE; 400],
        ] {
            let file = TempFile::new("bad.cin", &bytes);
            let mut sub = Subtitle::empty();
            let _ = CaptionsInc.load_subtitle(&mut sub, &[], &file.name());
            let _ = CaptionsInc.is_mine(&[], &file.name());
        }
    }

    // -- Cross-format ---------------------------------------------------------

    #[test]
    fn the_xml_formats_do_not_claim_each_others_output() {
        let original = subtitle(&[("Hello", 1000.0, 2000.0)]);
        let abc = AbcIViewer
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(!AdobeAfterEffectsFtme.is_mine(&lines(&abc), "a.xml"));
        assert!(!Cappella.is_mine(&lines(&abc), "a.xml"));
        assert!(!CaptionAssistant.is_mine(&lines(&abc), "a.xml"));

        let adobe = AdobeAfterEffectsFtme
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(!AbcIViewer.is_mine(&lines(&adobe), "a.xml"));

        let cappella = Cappella
            .to_text(&original, "t".to_string())
            .expect("writes");
        assert!(!CaptionAssistant.is_mine(&lines(&cappella), "a.detx"));
    }
}
