//! The two Timed Text draft XML formats.
//!
//! The C# references are `TimedText200604.cs` and `TimedText.cs` (the latter is
//! the 2006-10 draft, named `TimedText` in C#). They are distinct namespaces of
//! the same early TTML lineage, not aliases:
//!
//! | Rust type | C# class | namespace | C# name |
//! |---|---|---|---|
//! | [`TimedText200604`] | `TimedText200604` | `http://www.w3.org/2006/04/ttaf1` | Timed Text draft 2006-04 |
//! | [`TimedText200610`] | `TimedText` | `http://www.w3.org/2006/10/ttaf1` | Timed Text draft 2006-10 |
//!
//! Both readers take `<p begin="..." end="...">` (or `dur`), turn `<br>` into a
//! newline, resolve italic styling on `<span>` runs and decode XML character
//! references. The 2006-10 reader also understands `<i>`/`<b>` elements,
//! referential `<style>` italics and `tts:color` runs, and keeps a paragraph's
//! style name in `Paragraph::extra` as the C# reader does.
//!
//! Documented limits and divergences:
//!
//! - the 2006-04 writer strips inline tags, as `TimedText200604.ToText` does;
//!   the reader still recovers italic spans;
//! - the 2006-10 writer always uses `hh:mm:ss.mmm`, the C# default; the
//!   optional two-digit-hundredths setting is not part of the Rust settings
//!   model;
//! - the C# 2006-10 reader has a post-pass that multiplies a two-digit fraction
//!   by ten after `GetTimeCode` already scaled it. This port scales a fraction
//!   once by its digit count, which is the TTML meaning and the behaviour the
//!   C# `TimedText200604` reader was fixed to use;
//! - a two-digit fraction such as `00:00:01.05` resolves to 1050 ms, not the
//!   1500 ms the stale C# post-pass produced;
//! - frame conversion uses the C# default 23.976 fps; a document's
//!   `ttp:frameRate` is not consulted, matching these two C# readers;
//! - only unprefixed timing attributes are read; a namespaced `ttp:begin` or
//!   `tts:end` is not interpreted;
//! - the C# 2006-04 writer stores `title` in the first style element, which
//!   replaces the default style. This port keeps the default style and does not
//!   emit the title there.
//!
//! The 2006-10 writer does emit a style name that was read into `extra` when it
//! is a safe XML identifier; the C# writer drops the reference.

use std::collections::HashMap;

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{
    decode_html_entities, frames_to_milliseconds_at, frames_to_milliseconds_max_999_at,
    optimal_display_milliseconds, strip_html_tags,
};
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The 2006-04 draft namespace.
const NS_200604: &str = "http://www.w3.org/2006/04/ttaf1";
/// The 2006-10 draft namespace.
const NS_200610: &str = "http://www.w3.org/2006/10/ttaf1";
/// The C# default frame rate.
const FRAME_RATE: f64 = 23.976;
/// The highest time this engine carries.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// The Timed Text draft of 2006-04.
#[derive(Debug)]
pub struct TimedText200604;

/// The Timed Text draft of 2006-10 (the C# class `TimedText`).
#[derive(Debug)]
pub struct TimedText200610;

/// Which draft a shared helper is serving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Draft {
    April,
    October,
}

impl Draft {
    fn namespace(self) -> &'static str {
        match self {
            Self::April => NS_200604,
            Self::October => NS_200610,
        }
    }

    fn other_namespace(self) -> &'static str {
        match self {
            Self::April => NS_200610,
            Self::October => NS_200604,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::April => "Timed Text draft 2006-04",
            Self::October => "Timed Text draft 2006-10",
        }
    }
}

/// Parse one draft time expression into milliseconds.
fn parse_time(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(value) = text.strip_suffix("ms") {
        return valid_time(parse_decimal(value)?);
    }
    if let Some(value) = text.strip_suffix('s') {
        return valid_time(parse_decimal(value)? * TimeCode::BASE_UNIT);
    }
    if let Some(value) = text.strip_suffix('t') {
        let ticks: i64 = value.parse().ok()?;
        return valid_time(ticks as f64 / 10_000.0);
    }
    if let Some(value) = text.strip_suffix('f') {
        if text.contains(':') || text.contains('.') || text.contains(',') {
            return None;
        }
        return valid_time(frames_to_milliseconds_at(parse_decimal(value)?, FRAME_RATE));
    }
    if text.contains(':') {
        return parse_clock_time(text);
    }
    // A bare decimal is seconds, the shape the 2006-10 reader accepts for
    // `begin="1.5"`.
    parse_decimal(text).and_then(|seconds| valid_time(seconds * TimeCode::BASE_UNIT))
}

/// An unsigned decimal with `.` or `,` as the separator.
fn parse_decimal(text: &str) -> Option<f64> {
    if text.is_empty()
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.' || byte == b',')
    {
        return None;
    }
    let normalized = text.replace(',', ".");
    if normalized.matches('.').count() > 1 {
        return None;
    }
    let value: f64 = normalized.parse().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}

/// `hh:mm:ss[.fff]` or the legacy `hh:mm:ss:tt`.
fn parse_clock_time(text: &str) -> Option<f64> {
    let fields: Vec<&str> = text.split(':').collect();
    if !(3..=4).contains(&fields.len()) {
        return None;
    }
    let hours = parse_unsigned(fields[0])?;
    let minutes = parse_unsigned(fields[1])?;
    if hours > 9_999 || minutes >= 60 {
        return None;
    }
    let (seconds_text, fraction) = fields[2]
        .split_once('.')
        .or_else(|| fields[2].split_once(','))
        .map(|(seconds, fraction)| (seconds, Some(fraction)))
        .unwrap_or((fields[2], None));
    let seconds = parse_unsigned(seconds_text)?;
    if seconds >= 60 {
        return None;
    }
    let mut milliseconds = match fraction {
        Some(fraction) => parse_fraction(fraction)?,
        None => 0.0,
    };
    if fields.len() == 4 {
        // `TimedText10.GetTimeCode(..., frames: false)` treats a colon-separated
        // fourth field as milliseconds.
        milliseconds += parse_unsigned(fields[3])? as f64;
    }
    let total = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * TimeCode::BASE_UNIT
        + milliseconds;
    valid_time(total)
}

/// The value of a fractional second, scaled by the fraction's own digit count.
fn parse_fraction(text: &str) -> Option<f64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // More than nine digits cannot change a millisecond value. Truncating keeps
    // a hostile run of digits from overflowing the scale.
    let digits = if text.len() > 9 { &text[..9] } else { text };
    let value: f64 = digits.parse().ok()?;
    let scale = 10.0f64.powi(digits.len() as i32);
    valid_time(value / scale * TimeCode::BASE_UNIT)
}

/// Digits with no sign or separator.
fn parse_unsigned(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Accept a finite, non-negative time within the engine's range.
fn valid_time(milliseconds: f64) -> Option<f64> {
    (milliseconds.is_finite() && (0.0..=MAX_TOTAL_MILLIS).contains(&milliseconds))
        .then_some(milliseconds)
}

/// Write a time as the C# `hh:mm:ss.mmm`.
fn format_time(time: &TimeCode) -> String {
    let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS) as i64;
    let milliseconds = total % 1_000;
    let seconds = total / 1_000 % 60;
    let minutes = total / 60_000 % 60;
    let hours = total / 3_600_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{milliseconds:03}")
}

/// Escape text for an XML text node.
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The visible text of one `<p>` run, with `<i>` and `<font>` markup restored.
fn extract_text(
    raw: &str,
    styles: &HashMap<String, DraftStyle>,
    literal_i_b: bool,
    inline_color: bool,
) -> String {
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
        } else {
            let close = opening_markup(
                &name,
                &raw[start..=end],
                styles,
                literal_i_b,
                inline_color,
                &mut output,
            );
            if !self_closing {
                stack.push((name, close));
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

/// Write the markup for an opening tag and return its closing markup.
fn opening_markup(
    name: &str,
    tag: &str,
    styles: &HashMap<String, DraftStyle>,
    literal_i_b: bool,
    inline_color: bool,
    output: &mut String,
) -> String {
    let mut close = String::new();
    if name == "i" && literal_i_b {
        output.push_str("<i>");
        close.push_str("</i>");
    } else if name == "b" && literal_i_b {
        output.push_str("<b>");
        close.push_str("</b>");
    } else if name == "span" {
        let referenced = attribute(tag, "style").and_then(|id| styles.get(id));
        let italic = attribute(tag, "tts:fontStyle")
            .is_some_and(|value| value.eq_ignore_ascii_case("italic"))
            || referenced.is_some_and(|style| style.italic);
        let color = if inline_color {
            attribute(tag, "tts:color")
                .and_then(valid_color)
                .or_else(|| referenced.and_then(|style| style.color.as_deref()))
        } else {
            None
        };
        if italic {
            output.push_str("<i>");
            close.push_str("</i>");
        }
        if let Some(color) = color
            && !color.eq_ignore_ascii_case("white")
        {
            output.push_str("<font color=\"");
            output.push_str(color);
            output.push_str("\">");
            close.push_str("</font>");
        }
    }
    close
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

/// A conservative colour value safe to put inside `<font color="...">`.
fn valid_color(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"#(),.%".contains(&byte)))
    .then_some(value)
}

/// A conservative style identifier.
fn valid_style_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The styling one `<style>` element declares.
#[derive(Clone, Debug, Default)]
struct DraftStyle {
    italic: bool,
    color: Option<String>,
}

/// Read the document's referential `<style>` elements.
fn read_styles(all: &str, lowercased: &str) -> HashMap<String, DraftStyle> {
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
            let style = DraftStyle {
                italic: attribute(tag, "tts:fontStyle")
                    .is_some_and(|value| value.eq_ignore_ascii_case("italic")),
                color: attribute(tag, "tts:color")
                    .and_then(valid_color)
                    .map(str::to_string),
            };
            styles.entry(id.to_string()).or_insert(style);
        }
        search = end + 1;
    }
    styles
}

/// Whether the lines are one of the two drafts.
fn is_draft(lines: &[String], draft: Draft) -> bool {
    let all = lines.join("\n");
    if all.contains(draft.other_namespace()) || !all.contains(draft.namespace()) {
        return false;
    }
    let lowercased = all.to_ascii_lowercase();
    if !lowercased.contains("<tt") || !lowercased.contains("<body") {
        return false;
    }
    Ttml::paragraph_ranges(&all, &lowercased)
        .iter()
        .any(|range| {
            let tag = &all[range.tag_start..=range.tag_end];
            attribute(tag, "begin").and_then(parse_time).is_some()
        })
}

/// Load either draft.
fn load_draft(subtitle: &mut Subtitle, lines: &[String], draft: Draft) -> Result<(), FormatError> {
    let all = lines.join("\n");
    let lowercased = all.to_ascii_lowercase();
    let styles = if draft == Draft::October {
        read_styles(&all, &lowercased)
    } else {
        HashMap::new()
    };
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    subtitle.footer.clear();

    let mut errors = 0usize;
    let mut frames_candidates: Vec<bool> = Vec::new();
    for range in Ttml::paragraph_ranges(&all, &lowercased) {
        let tag = &all[range.tag_start..=range.tag_end];
        let Some(begin_raw) = attribute(tag, "begin") else {
            errors += 1;
            continue;
        };
        let Some(begin) = parse_time(begin_raw) else {
            errors += 1;
            continue;
        };
        let end_raw = attribute(tag, "end");
        let raw_end = end_raw
            .and_then(parse_time)
            .or_else(|| {
                attribute(tag, "dur")
                    .or_else(|| attribute(tag, "duration"))
                    .and_then(parse_time)
                    .map(|duration| begin + duration)
            })
            .filter(|end| *end > begin);
        let content = if range.self_closing {
            ""
        } else {
            &all[range.tag_end + 1..range.content_end.min(all.len())]
        };
        let text = extract_text(
            content,
            &styles,
            draft == Draft::October,
            draft == Draft::October,
        );
        if text.is_empty() {
            continue;
        }
        let end = raw_end
            .unwrap_or_else(|| begin + optimal_display_milliseconds(&text, 14.7))
            .min(MAX_TOTAL_MILLIS)
            .max((begin + 1.0).min(MAX_TOTAL_MILLIS));
        let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));
        if let Some(style) = attribute(tag, "style")
            && valid_style_id(style)
        {
            paragraph.extra = style.to_string();
        }
        let begin_is_frames = begin_raw.len() == 11 && begin_raw.as_bytes().get(8) == Some(&b':');
        let end_is_frames = end_raw
            .is_some_and(|value| value.len() == 11 && value.as_bytes().get(8) == Some(&b':'));
        frames_candidates.push(begin_is_frames && end_is_frames);
        subtitle.paragraphs.push(paragraph);
    }

    if draft == Draft::October
        && !subtitle.paragraphs.is_empty()
        && frames_candidates.iter().all(|candidate| *candidate)
        && subtitle.paragraphs.iter().all(|paragraph| {
            paragraph.start_time.total_milliseconds() % 1_000.0 <= 30.0
                && paragraph.end_time.total_milliseconds() % 1_000.0 <= 30.0
        })
    {
        for paragraph in &mut subtitle.paragraphs {
            paragraph.start_time = frames_clock(paragraph.start_time);
            paragraph.end_time = frames_clock(paragraph.end_time);
        }
    }

    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no {} paragraph carried a begin time and text ({errors} skipped)",
            draft.name()
        )));
    }
    Ok(())
}

/// Reinterpret the millisecond remainder of a clock as a frame count.
fn frames_clock(time: TimeCode) -> TimeCode {
    let total = time.total_milliseconds();
    let whole = total.trunc() as i64;
    let remainder = whole.rem_euclid(1_000);
    let base = (whole - remainder) as f64;
    TimeCode::new(base + frames_to_milliseconds_max_999_at(remainder as f64, FRAME_RATE))
}

/// Write one text run, escaping XML and turning line breaks into `<br/>`.
fn write_text(text: &str) -> String {
    let text = strip_html_tags(&text.replace("\r\n", "\n").replace('\r', "\n"));
    let mut output = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            output.push_str("<br/>");
        }
        output.push_str(&escape_xml(line));
    }
    output
}

/// Serialize either draft.
fn write_draft(subtitle: &Subtitle, title: String, draft: Draft) -> Result<String, FormatError> {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    match draft {
        Draft::April => {
            output.push_str("<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\" xmlns:tts=\"http://www.w3.org/2006/04/ttaf1#styling\">\n");
            output.push_str("  <head>\n    <styling>\n");
            output.push_str("      <style id=\"defaultSpeaker\" tts:fontSize=\"12px\" tts:fontFamily=\"SansSerif\" tts:fontWeight=\"normal\" tts:fontStyle=\"normal\" tts:textDecoration=\"none\" tts:color=\"white\" tts:backgroundColor=\"black\" tts:textAlign=\"center\"/>\n");
            output.push_str("    </styling>\n  </head>\n");
            output.push_str("  <body id=\"thebody\" style=\"defaultCaption\">\n    <div>\n");
            for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
                output.push_str(&format!(
                    "      <p begin=\"{}\" id=\"p{index}\" end=\"{}\">{}</p>\n",
                    format_time(&paragraph.start_time),
                    format_time(&paragraph.end_time),
                    write_text(&paragraph.text)
                ));
            }
            output.push_str("    </div>\n  </body>\n</tt>");
        }
        Draft::October => {
            output.push_str("<tt xmlns=\"http://www.w3.org/2006/10/ttaf1\" xmlns:ttp=\"http://www.w3.org/2006/10/ttaf1#parameter\" ttp:timeBase=\"media\" xmlns:tts=\"http://www.w3.org/2006/10/ttaf1#style\" xml:lang=\"en\" xmlns:ttm=\"http://www.w3.org/2006/10/ttaf1#metadata\">\n");
            output.push_str("  <head>\n    <metadata>\n      <ttm:title>");
            output.push_str(&escape_xml(&title));
            output.push_str("</ttm:title>\n    </metadata>\n    <styling>\n");
            output.push_str("      <style id=\"s0\" tts:backgroundColor=\"black\" tts:fontStyle=\"normal\" tts:fontSize=\"16\" tts:fontFamily=\"sansSerif\" tts:color=\"white\"/>\n");
            output.push_str("    </styling>\n  </head>\n");
            output.push_str("  <body tts:textAlign=\"center\" style=\"s0\">\n    <div>\n");
            for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
                output.push_str(&format!(
                    "      <p begin=\"{}\" id=\"p{index}\" end=\"{}\"",
                    format_time(&paragraph.start_time),
                    format_time(&paragraph.end_time)
                ));
                if valid_style_id(&paragraph.extra) {
                    output.push_str(" style=\"");
                    output.push_str(&paragraph.extra);
                    output.push('"');
                }
                output.push('>');
                output.push_str(&write_text(&paragraph.text));
                output.push_str("</p>\n");
            }
            output.push_str("    </div>\n  </body>\n</tt>");
        }
    }
    Ok(output)
}

impl SubtitleFormat for TimedText200604 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        Draft::April.name()
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_draft(lines, Draft::April)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_draft(subtitle, lines, Draft::April)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_draft(subtitle, title, Draft::April)
    }
}

impl SubtitleFormat for TimedText200610 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        Draft::October.name()
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_draft(lines, Draft::October)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_draft(subtitle, lines, Draft::October)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        write_draft(subtitle, title, Draft::October)
    }
}

// ========================================================================
// TimedTextNoNs — TTML without a namespace
// ========================================================================

/// Timed Text without a namespace: accepts `<tt>` with no xmlns, reads `<p>` under `<body>`.
/// The C# reference is `TimedTextNoNs.cs`.
#[derive(Debug)]
pub struct TimedTextNoNs;

impl TimedTextNoNs {
    fn paragraph_ranges(all: &str, lowercased: &str) -> Vec<crate::ttml::ParagraphRange> {
        crate::ttml::Ttml::paragraph_ranges(all, lowercased)
    }
}

impl SubtitleFormat for TimedTextNoNs {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Text No Namespace"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        let xml_as_string = all.trim();

        if xml_as_string.contains("xmlns=") {
            return false;
        }
        if xml_as_string.contains("<timedtext") {
            return false; // YouTube timed text (srv3/.ytt)
        }
        if xml_as_string.contains("profile/imsc1") {
            // If it has IMSC profile, let TimedTextImsc11 claim it
            if crate::imsc::TimedTextImsc11.is_mine(lines, "") {
                return false;
            }
        }

        let lowercased = xml_as_string.to_ascii_lowercase();
        if !lowercased.contains("<body") || !lowercased.contains("<p") {
            return false;
        }

        // Check that <p> elements exist with a begin attribute
        let ranges = Self::paragraph_ranges(&all, &lowercased);
        ranges.iter().any(|range| {
            crate::markup::attribute(&all[range.tag_start..=range.tag_end], "begin").is_some()
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let xml = fix_bad_xml(&all);
        let lowercased = xml.to_ascii_lowercase();

        // Find body content
        let Some(body_start) = find_ascii_case_insensitive(&lowercased, "<body", 0) else {
            return Err(FormatError::LoadFailed("no <body> element".to_string()));
        };
        let Some(body_tag_end) = find_tag_end(&xml, body_start) else {
            return Err(FormatError::LoadFailed("malformed <body>".to_string()));
        };
        let body_content_start = body_tag_end + 1;
        let Some(body_end) = find_ascii_case_insensitive(&lowercased, "</body", body_content_start)
        else {
            return Err(FormatError::LoadFailed("no </body>".to_string()));
        };
        let body_content = &xml[body_content_start..body_end];

        subtitle.paragraphs.clear();
        subtitle.header = all;

        let mut errors = 0usize;
        let mut search = 0usize;
        while let Some(p_pos) =
            find_ascii_case_insensitive(&body_content.to_ascii_lowercase(), "<p", search)
        {
            let after_name = p_pos + "<p".len();
            if !matches!(
                body_content.as_bytes().get(after_name),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            ) {
                search = after_name;
                continue;
            }
            let Some(p_tag_end) = find_tag_end(body_content, p_pos) else {
                break;
            };
            let p_tag = &body_content[p_pos..=p_tag_end];
            let _self_closing = p_tag.trim_end_matches('>').trim_end().ends_with('/');

            let Some(begin_str) = crate::markup::attribute(p_tag, "begin") else {
                errors += 1;
                search = p_tag_end + 1;
                continue;
            };
            let Some(begin) = parse_time(begin_str) else {
                errors += 1;
                search = p_tag_end + 1;
                continue;
            };

            let end_attr = crate::markup::attribute(p_tag, "end");
            let dur_attr = crate::markup::attribute(p_tag, "dur");
            let end = end_attr
                .and_then(parse_time)
                .filter(|e| *e > begin)
                .or_else(|| {
                    dur_attr
                        .and_then(parse_time)
                        .filter(|d| *d > 0.0)
                        .map(|d| begin + d)
                });

            let content = if _self_closing {
                ""
            } else {
                let content_start = p_tag_end + 1;
                let mut closing = find_ascii_case_insensitive(
                    &body_content.to_ascii_lowercase(),
                    "</p",
                    content_start,
                );
                while let Some(candidate) = closing {
                    if matches!(
                        body_content.as_bytes().get(candidate + 3),
                        Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
                    ) {
                        break;
                    }
                    closing = find_ascii_case_insensitive(
                        &body_content.to_ascii_lowercase(),
                        "</p",
                        candidate + 3,
                    );
                }
                match closing {
                    Some(closing_start) => {
                        let closing_end =
                            find_tag_end(body_content, closing_start).unwrap_or(body_content.len());
                        search = closing_end.saturating_add(1);
                        &body_content[content_start..closing_start]
                    }
                    None => {
                        search = body_content.len();
                        &body_content[content_start..]
                    }
                }
            };

            let text = extract_text_no_ns(content);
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

            if let Some(style) = crate::markup::attribute(p_tag, "style")
                && valid_style_id(style)
            {
                paragraph.extra = style.to_string();
            }

            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no TimedTextNoNs <p> carried a begin time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        output.push_str("<tt>\n");
        output.push_str("  <body>\n");
        output.push_str("    <div>\n");

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str("      <p begin=\"");
            output.push_str(&format_time(&paragraph.start_time));
            output.push_str("\" end=\"");
            output.push_str(&format_time(&paragraph.end_time));
            output.push('"');
            if valid_style_id(&paragraph.extra) {
                output.push_str(" style=\"");
                output.push_str(&paragraph.extra);
                output.push('"');
            }
            output.push_str(" id=\"p");
            output.push_str(&index.to_string());
            output.push_str("\">");
            output.push_str(&write_text(&paragraph.text));
            output.push_str("</p>\n");
        }

        output.push_str("    </div>\n");
        output.push_str("  </body>\n");
        output.push_str("</tt>");
        Ok(output)
    }
}

/// Fix common XML issues: drop content before first '<', escape bare '&'.
fn fix_bad_xml(xml: &str) -> String {
    let idx = xml.find('<').unwrap_or(0);
    let result = &xml[idx..];
    // Escape unescaped ampersands
    let mut out = String::with_capacity(result.len() + 16);
    let mut last = 0;
    while let Some(amp) = result[last..].find('&') {
        let abs = last + amp;
        out.push_str(&result[last..abs]);
        if result[abs..].starts_with("&amp;") {
            out.push_str("&amp;");
            last = abs + 5;
        } else if result[abs..].starts_with("&lt;")
            || result[abs..].starts_with("&gt;")
            || result[abs..].starts_with("&quot;")
            || result[abs..].starts_with("&apos;")
            || result[abs..].starts_with("&#")
        {
            out.push('&');
            last = abs + 1;
        } else {
            out.push_str("&amp;");
            last = abs + 1;
        }
    }
    out.push_str(&result[last..]);
    out
}

/// Extract text from a <p> content string for no-namespace TTML.
fn extract_text_no_ns(content: &str) -> String {
    let mut output = String::new();
    let mut index = 0usize;
    while let Some(relative) = content[index..].find('<') {
        let start = index + relative;
        output.push_str(&content[index..start]);
        let Some(end) = find_tag_end(content, start) else {
            output.push_str(&content[start..]);
            index = content.len();
            break;
        };
        let inside = content[start + 1..end].trim();
        let closing = inside.starts_with('/');
        let name = local_name(inside.trim_start_matches('/'));
        if closing {
            // ignore closing tags in text extraction
        } else if name == "br" {
            output.push('\n');
        } else if name == "span" || name == "i" || name == "b" || name == "u" || name == "font" {
            // Recurse into inline content
            let inner_start = end + 1;
            let mut inner_end = find_ascii_case_insensitive(
                &content.to_ascii_lowercase(),
                &format!("</{name}"),
                inner_start,
            );
            while let Some(candidate) = inner_end {
                if matches!(
                    content.as_bytes().get(candidate + name.len() + 2),
                    Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
                ) {
                    break;
                }
                inner_end = find_ascii_case_insensitive(
                    &content.to_ascii_lowercase(),
                    &format!("</{name}"),
                    candidate + 3,
                );
            }
            if let Some(inner_close) = inner_end {
                let inner_content = &content[inner_start..inner_close];
                output.push_str(&extract_text_no_ns(inner_content));
                index = inner_close + name.len() + 3;
                continue;
            }
        }
        index = end + 1;
    }
    if index < content.len() {
        output.push_str(&content[index..]);
    }
    normalize_text(&decode_html_entities(&output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{EbuTtD, TimedText200604 as RegisteredApril, Ttml};

    const APRIL_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/2006/04/ttaf1" xmlns:tts="http://www.w3.org/2006/04/ttaf1#styling">
  <head><styling><style id="defaultSpeaker" tts:fontStyle="normal"/></styling></head>
  <body id="thebody" style="defaultCaption">
    <div>
      <p begin="00:00:01.050" end="00:00:02.080" id="p0">First<br/><span tts:fontStyle="italic">kursive</span> Zeile</p>
      <p begin="00:00:03.020" end="00:00:04.090" id="p1">مرحبا &amp; goodbye</p>
    </div>
  </body>
</tt>"#;

    const OCTOBER_FIXTURE: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/2006/10/ttaf1" xmlns:tts="http://www.w3.org/2006/10/ttaf1#style">
  <head>
    <styling>
      <style xml:id="italicStyle" tts:fontStyle="italic"/>
      <style id="redStyle" tts:color="#ff0000"/>
    </styling>
  </head>
  <body>
    <div>
      <p begin="00:00:01.050" end="00:00:02.080" style="italicStyle"><span style="italicStyle">Hello</span><br/><span tts:color="#00ff00">green</span></p>
      <p begin="00:00:03.020" end="00:00:04.090" id="p1"><i>Second</i></p>
    </div>
  </body>
</tt>"##;

    fn lines(text: &str) -> Vec<String> {
        crate::text::split_lines(text)
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "draft.xml")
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

    #[test]
    fn the_april_fixture_reads_text_styles_and_fractional_seconds() {
        let reloaded = load(&TimedText200604, APRIL_FIXTURE);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "First\n<i>kursive</i> Zeile");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_050.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_080.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "مرحبا & goodbye");
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            4_090.0
        );
    }

    #[test]
    fn the_october_fixture_reads_referential_and_inline_styles() {
        let reloaded = load(&TimedText200610, OCTOBER_FIXTURE);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "<i>Hello</i>\n<font color=\"#00ff00\">green</font>"
        );
        assert_eq!(reloaded.paragraphs[0].extra, "italicStyle");
        assert_eq!(reloaded.paragraphs[1].text, "<i>Second</i>");
    }

    #[test]
    fn both_drafts_round_trip_unicode_arabic_and_times() {
        for format in [&TimedText200604 as &dyn SubtitleFormat, &TimedText200610] {
            let original = subtitle(&[
                ("Très bien\nمرحبا بالعالم", 1_050.0, 2_080.0),
                ("第二行 & more", 3_020.0, 4_090.0),
            ]);
            let text = format
                .to_text(&original, "titre".to_string())
                .expect("the cues write");
            let reloaded = load(format, &text);
            assert_eq!(reloaded.len(), 2, "{}: {text}", format.name());
            assert_eq!(reloaded.paragraphs[0].text, "Très bien\nمرحبا بالعالم");
            assert_eq!(
                reloaded.paragraphs[0].start_time.total_milliseconds(),
                1_050.0
            );
            assert_eq!(
                reloaded.paragraphs[0].end_time.total_milliseconds(),
                2_080.0
            );
            assert_eq!(reloaded.paragraphs[1].text, "第二行 & more");
            assert_eq!(
                reloaded.paragraphs[1].end_time.total_milliseconds(),
                4_090.0
            );
        }
    }

    #[test]
    fn the_october_style_name_survives_its_writer() {
        let original = subtitle(&[("Hello", 1_000.0, 2_000.0)]);
        let mut original = original;
        original.paragraphs[0].extra = "italicStyle".to_string();
        let text = TimedText200610
            .to_text(&original, "t".to_string())
            .expect("the cue writes");
        assert!(text.contains("style=\"italicStyle\""), "{text}");
        let reloaded = load(&TimedText200610, &text);
        assert_eq!(reloaded.paragraphs[0].extra, "italicStyle");
    }

    #[test]
    fn detection_is_namespace_exact_and_rejects_the_other_drafts() {
        assert!(TimedText200604.is_mine(&lines(APRIL_FIXTURE), "a.xml"));
        assert!(!TimedText200610.is_mine(&lines(APRIL_FIXTURE), "a.xml"));
        assert!(TimedText200610.is_mine(&lines(OCTOBER_FIXTURE), "a.xml"));
        assert!(!TimedText200604.is_mine(&lines(OCTOBER_FIXTURE), "a.xml"));

        let ttml = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\" end=\"2s\">hello</p></div></body></tt>";
        assert!(!TimedText200604.is_mine(&lines(ttml), "a.xml"));
        assert!(!TimedText200610.is_mine(&lines(ttml), "a.xml"));
        assert!(!EbuTtD.is_mine(&lines(APRIL_FIXTURE), "a.xml"));
        assert!(!Ttml.is_mine(&lines(APRIL_FIXTURE), "a.xml"));
        assert!(!Ttml.is_mine(&lines(OCTOBER_FIXTURE), "a.xml"));
        assert!(!TimedText200604.is_mine(&["garbage".to_string()], "a.xml"));
    }

    #[test]
    fn the_registry_picks_the_namespace_draft() {
        let detected = crate::FormatRegistry::detect_best(&lines(APRIL_FIXTURE), "a.xml")
            .expect("a format claims the April fixture");
        assert_eq!(detected.name(), "Timed Text draft 2006-04");
        let detected = crate::FormatRegistry::detect_best(&lines(OCTOBER_FIXTURE), "a.xml")
            .expect("a format claims the October fixture");
        assert_eq!(detected.name(), "Timed Text draft 2006-10");
        assert_eq!(RegisteredApril.name(), "Timed Text draft 2006-04");
    }

    #[test]
    fn october_frame_clocks_are_converted_when_every_value_is_a_small_frame() {
        let frames = r#"<tt xmlns="http://www.w3.org/2006/10/ttaf1"><body><div>
            <p begin="00:00:01:12" end="00:00:02:00">one</p>
            <p begin="00:00:02:12" end="00:00:03:00">two</p>
        </div></body></tt>"#;
        let reloaded = load(&TimedText200610, frames);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_000.0
        );

        let milliseconds = r#"<tt xmlns="http://www.w3.org/2006/10/ttaf1"><body><div>
            <p begin="00:00:01:12" end="00:00:02:00">one</p>
            <p begin="00:00:02:00" end="00:00:03:50">two</p>
        </div></body></tt>"#;
        let reloaded = load(&TimedText200610, milliseconds);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_012.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            3_050.0
        );
    }

    #[test]
    fn malformed_xml_is_not_detected_and_does_not_load() {
        let malformed = [
            "garbage".to_string(),
            "<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\"><body><div><p begin=\"oops\">x</p></div></body></tt>".to_string(),
            "<tt xmlns=\"http://www.w3.org/2006/10/ttaf1\"><body><div><p>no time</p></div></body></tt>".to_string(),
        ];
        assert!(!TimedText200604.is_mine(&malformed, "a.xml"));
        assert!(!TimedText200610.is_mine(&malformed, "a.xml"));
        let mut subtitle = Subtitle::empty();
        assert!(
            TimedText200604
                .load_subtitle(&mut subtitle, &malformed, "a.xml")
                .is_err()
        );
    }

    #[test]
    fn hostile_times_and_fractions_do_not_panic() {
        let hostile = [
            "00:00:01.999999999999999999999999999999999999",
            "999999999999999999999999:00:00",
            "-1s",
            "1e999999s",
            "00:99:99.999",
            "00:00:01:999999999999999999999",
            "00:00:01t",
        ];
        for value in hostile {
            let _ = parse_time(value);
        }
        let hundredths = parse_time("00:00:01.05").unwrap_or_default();
        assert!((hundredths - 1_050.0).abs() < 0.001, "{hundredths}");
        assert_eq!(parse_time("1.5s"), Some(1_500.0));
        assert_eq!(parse_time("250ms"), Some(250.0));
    }
}
