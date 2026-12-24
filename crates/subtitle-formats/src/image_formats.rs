//! Image and bitmap subtitle formats ported from the C# SubtitleFormats
//! classes `SpuImage`, `SeImageHtmlIndex`, `SonicDvdProducer`,
//! `SonicScenaristBitmaps`, `SatBoxPng`, `TimedTextImage`,
//! `TimedTextBase64Image` and `WebVttThumbnail`.
//!
//! C# file references (all under `/root/Downloads/Subtitle/src/libse/SubtitleFormats`):
//! - `SpuImage.cs`
//! - `SeImageHtmlIndex.cs`
//! - `SonicDvdProducer.cs`
//! - `SonicScenaristBitmaps.cs`
//! - `SatBoxPng.cs`
//! - `TimedTextImage.cs`
//! - `TimedTextBase64Image.cs`
//! - `WebVttThumbnail.cs`
//!
//! # Documented differences
//!
//! - `SatBoxPng` resolves image paths against the file's folder in C#;
//!   the port keeps the file name from the `i` attribute.
//! - `SonicDvdProducer` detection requires the column-padded shape the C#
//!   writer emits.
//! - The Sonic frame clocks are decoded at the default frame rate.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_carried, parse_clock, renumber, visible_text};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999_at, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

fn all_text(lines: &[String]) -> String {
    lines.join(NEWLINE)
}

fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{}=\"", name);
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// The `<spu ...>...</spu>` blocks as (start tag, inner text).
fn find_spu_blocks(all: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find("<spu") {
        let start = from + offset;
        let after = start + "<spu".len();
        if !matches!(all[after..].chars().next(), Some(' ') | Some('>')) {
            from = start + 5;
            continue;
        }
        let Some(gt_rel) = all[after..].find('>') else {
            break;
        };
        let gt = after + gt_rel;
        let tag = &all[start..=gt];
        if tag.trim_end().ends_with("/>") {
            // C# selects `stream/spu` nodes; self-closing entries are common.
            blocks.push((tag.to_string(), String::new()));
            from = gt + 1;
            continue;
        }
        let Some(close_rel) = all[gt + 1..].find("</spu>") else {
            break;
        };
        let close = gt + 1 + close_rel;
        blocks.push((tag.to_string(), all[gt + 1..close].to_string()));
        from = close + "</spu>".len();
    }
    blocks
}

/// `SPU Image` — the SpuImage class (`.xml`).
#[derive(Debug)]
pub struct SpuImage;

impl SubtitleFormat for SpuImage {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "SPU Image"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("<subpictures") || !all.contains("<spu ") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<subpictures") || !all.contains("<spu ") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        for (tag, _inner) in find_spu_blocks(&all) {
            let (Some(start), Some(end), Some(image)) = (
                tag_attr(&tag, "start"),
                tag_attr(&tag, "end"),
                tag_attr(&tag, "image"),
            ) else {
                continue;
            };
            let (Ok(start), Ok(end)) = (start.trim().parse::<f64>(), end.trim().parse::<f64>())
            else {
                continue;
            };
            if !start.is_finite() || !end.is_finite() || image.trim().is_empty() {
                continue;
            }
            paragraphs.push(Paragraph::new(
                0,
                image.trim().to_string(),
                TimeCode::new(start * 1000.0),
                TimeCode::new(end * 1000.0),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# throws NotImplementedException for SpuImage.
        Err(FormatError::SerializeFailed(
            "C# throws NotImplementedException".to_string(),
        ))
    }
}

/// `SE image HTML index` — the SeImageHtmlIndex class (`.html`).
#[derive(Debug)]
pub struct SeImageHtmlIndex;

fn is_se_index_line(line: &str) -> bool {
    if !line.contains(".png") || !line.contains("<div") {
        return false;
    }
    let trimmed = line.trim_start_matches('#');
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    !digits.is_empty() && trimmed[digits.len()..].starts_with(':')
}

fn decode_se_time(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text
        .split([':', '-', '>', ',', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let seconds = parts[parts.len() - 2].parse::<i64>().ok()?;
    let millis = parts[parts.len() - 1].parse::<i64>().ok()?;
    let minutes = if parts.len() >= 3 {
        parts[parts.len() - 3].parse::<i64>().ok()?
    } else {
        0
    };
    let hours = if parts.len() >= 4 {
        parts[parts.len() - 4].parse::<i64>().ok()?
    } else {
        0
    };
    Some(TimeCode::new(
        (hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + millis) as f64,
    ))
}

impl SubtitleFormat for SeImageHtmlIndex {
    fn extension(&self) -> &str {
        "html"
    }

    fn name(&self) -> &str {
        "SE image HTML index"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_lowercase().ends_with(".html") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            if !is_se_index_line(line) {
                continue;
            }
            let Some(idx) = line.find("<div") else {
                continue;
            };
            let s = line.get(..idx).unwrap_or("").replace("&gt;", ">");
            let cut = match s.find(':') {
                Some(position) => position + 1,
                None => continue,
            };
            let s = &s[cut..];
            let arr: Vec<&str> = s
                .split(['-', '>'])
                .filter(|part| !part.is_empty())
                .collect();
            if arr.len() < 2 {
                continue;
            }
            let (Some(start), Some(end)) = (decode_se_time(arr[0]), decode_se_time(arr[1])) else {
                continue;
            };
            let (Some(img_start), Some(img_end)) = (
                line.find("<img src=").map(|position| position + 9),
                line.find(".png").map(|position| position + 4),
            ) else {
                continue;
            };
            if img_end > img_start {
                let text = line[img_start..img_end]
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# throws NotImplementedException for SeImageHtmlIndex.
        Err(FormatError::SerializeFailed(
            "C# throws NotImplementedException".to_string(),
        ))
    }
}

/// `Sonic DVD Producer` — the SonicDvdProducer class (`.txt`).
#[derive(Debug)]
pub struct SonicDvdProducer;

/// A parsed Sonic DVD Producer entry: number, start clock, end clock, text.
struct SdpEntry {
    number: i32,
    start: TimeCode,
    end: TimeCode,
    text: String,
    /// The length of the whitespace run before the start clock.
    sep1: usize,
    /// The length of the whitespace run between the clocks.
    sep2: usize,
    /// The length of the whitespace run after the end clock.
    sep3: usize,
}

/// C# `RegexEntry` / `RegexTimeCodes` match the 11-character clock
/// `\d\d:\d\d:\d\d:\d\d`.
fn is_frame_tc(text: &str) -> bool {
    text.len() == 11
        && text.as_bytes()[2] == b':'
        && text.as_bytes()[5] == b':'
        && text.as_bytes()[8] == b':'
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b':')
}

fn parse_sdp_entry(line: &str) -> Option<SdpEntry> {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() && (bytes[index] == b' ' || bytes[index] == b'\t') {
        index += 1;
    }
    let number_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == number_start || index > number_start + 18 {
        return None;
    }
    let number: i32 = line[number_start..index].parse().ok()?;
    let sep1_start = index;
    while index < bytes.len() && (bytes[index] == b' ' || bytes[index] == b'\t') {
        index += 1;
    }
    if index == sep1_start {
        return None;
    }
    let sep1_len = index - sep1_start;
    if index + 11 > bytes.len() || !is_frame_tc(&line[index..index + 11]) {
        return None;
    }
    let start = parse_clock(&line[index..index + 11])?;
    index += 11;
    let sep2_start = index;
    if index >= bytes.len() || !(bytes[index] == b' ' || bytes[index] == b'\t') {
        return None;
    }
    while index < bytes.len() && (bytes[index] == b' ' || bytes[index] == b'\t') {
        index += 1;
    }
    if index == sep2_start || index + 11 > bytes.len() || !is_frame_tc(&line[index..index + 11]) {
        return None;
    }
    let sep2_len = index - sep2_start;
    let end = parse_clock(&line[index..index + 11])?;
    index += 11;
    let sep3_start = index;
    while index < bytes.len() && (bytes[index] == b' ' || bytes[index] == b'\t') {
        index += 1;
    }
    let sep3_len = index - sep3_start;
    let text = line[index..].trim().to_string();
    Some(SdpEntry {
        number,
        start,
        end,
        text,
        sep1: sep1_len,
        sep2: sep2_len,
        sep3: sep3_len,
    })
}

fn is_column_padded(entry: &SdpEntry) -> bool {
    entry.sep1 > 1 || entry.sep2 > 1 || entry.sep3 > 1
}

impl SubtitleFormat for SonicDvdProducer {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Sonic DVD Producer"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let padded = lines
            .iter()
            .filter_map(|line| parse_sdp_entry(line))
            .any(|entry| is_column_padded(&entry));
        if !padded {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraphs = Vec::new();
        let mut current: Option<Paragraph> = None;
        for line in lines {
            if let Some(entry) = parse_sdp_entry(line) {
                if let Some(paragraph) = current.take() {
                    paragraphs.push(paragraph);
                }
                current = Some(Paragraph::new(
                    entry.number,
                    entry.text,
                    entry.start,
                    entry.end,
                ));
            } else if line.trim().is_empty() {
                // entries may be separated by blank lines
            } else if let Some(paragraph) = current.as_mut() {
                if paragraph.text.is_empty() {
                    paragraph.text = line.trim().to_string();
                } else {
                    paragraph.text.push_str(NEWLINE);
                    paragraph.text.push_str(line.trim());
                }
            }
        }
        if let Some(paragraph) = current.take() {
            paragraphs.push(paragraph);
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let prefix = format!(
                "{:<4} {}  {}  ",
                index + 1,
                encode_clock_carried(paragraph.start_time),
                encode_clock_carried(paragraph.end_time)
            );
            let text_lines = split_lines(&visible_text(&paragraph.text));
            if text_lines.is_empty() {
                out.push_str(prefix.trim_end());
                out.push('\n');
                continue;
            }
            for (line_index, line) in text_lines.iter().enumerate() {
                if line_index == 0 {
                    out.push_str(&prefix);
                } else {
                    out.push_str(&" ".repeat(prefix.len()));
                }
                out.push_str(line);
                out.push('\n');
            }
        }
        Ok(out)
    }
}

/// `Sonic Scenarist Bitmaps` — the SonicScenaristBitmaps class (`.sst`).
#[derive(Debug)]
pub struct SonicScenaristBitmaps;

fn parse_sst_entry(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let trimmed = line.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    if !is_frame_tc(parts[1]) || !is_frame_tc(parts[2]) {
        return None;
    }
    let rest = parts[3..].join(" ");
    if !(rest.contains(".png") || rest.contains(".tif") || rest.contains(".bmp")) {
        return None;
    }
    let start = parse_clock(parts[1])?;
    let end = parse_clock(parts[2])?;
    Some((start, end, rest))
}

impl SubtitleFormat for SonicScenaristBitmaps {
    fn extension(&self) -> &str {
        "sst"
    }

    fn name(&self) -> &str {
        "Sonic Scenarist Bitmaps"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_lowercase().ends_with(".sst") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraphs = Vec::new();
        for line in lines {
            if let Some((start, end, text)) = parse_sst_entry(line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            }
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text).replace('\n', "\t");
            out.push_str(&format!(
                "{:04}       {}  {}  {}",
                index + 1,
                encode_clock_carried(paragraph.start_time),
                encode_clock_carried(paragraph.end_time),
                text
            ));
            out.push('\n');
        }
        Ok(out)
    }
}

/// `SatBox png` — the SatBoxPng class (`.txt`).
#[derive(Debug)]
pub struct SatBoxPng;

fn get_tag_value(line: &str, tag: &str) -> Option<String> {
    let needle = format!("{}=\"", tag);
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn parse_satbox_line(line: &str) -> Option<(f64, f64, String)> {
    if !(line.contains(" s=\"")
        && line.contains(" e=\"")
        && line.contains(" i=\"")
        && line.contains(".png"))
    {
        return None;
    }
    if !(line.contains("<I ") || line.contains("&lt;I ")) {
        return None;
    }
    let start = get_tag_value(line, "s")?.trim().parse::<f64>().ok()?;
    let end = get_tag_value(line, "e")?.trim().parse::<f64>().ok()?;
    let image = get_tag_value(line, "i")?;
    Some((start, end, image))
}

impl SubtitleFormat for SatBoxPng {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "SatBox png"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| parse_satbox_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraphs = Vec::new();
        for line in lines {
            if let Some((start, end, image)) = parse_satbox_line(line) {
                paragraphs.push(Paragraph::new(
                    0,
                    image,
                    TimeCode::new(start * 1000.0),
                    TimeCode::new(end * 1000.0),
                ));
            }
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# returns "Not implemented".
        Err(FormatError::SerializeFailed(
            "C# returns \"Not implemented\"".to_string(),
        ))
    }
}

// ========================================================================
// Timed Text Image — the C# `TimedTextImage` class
// ========================================================================

/// Parse a Timed Text time expression (C# `TimedText10.GetTimeCode`): `Xs`,
/// `Xms`, `Xt`, `Xf`, `hh:mm:ss`, `hh:mm:ss.mmm`, `hh:mm:ss:ff` or plain
/// seconds. Frames decode at the default frame rate.
fn parse_tt_time(text: &str) -> Option<TimeCode> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(value) = text.strip_suffix("ms") {
        let millis: f64 = value.trim().parse().ok()?;
        if millis.is_finite() {
            return Some(TimeCode::new(millis));
        }
        return None;
    }
    if let Some(value) = text.strip_suffix('s') {
        let seconds: f64 = value.trim().parse().ok()?;
        if seconds.is_finite() {
            return Some(TimeCode::new(seconds * 1000.0));
        }
        return None;
    }
    if let Some(value) = text.strip_suffix('t') {
        let ticks: i64 = value.trim().parse().ok()?;
        return Some(TimeCode::new(ticks as f64 / 10_000.0));
    }
    if let Some(value) = text.strip_suffix('f') {
        if text.contains(':') || text.contains('.') || text.contains(',') {
            return None;
        }
        let frames: f64 = value.trim().parse().ok()?;
        return Some(TimeCode::new(frames_to_milliseconds_max_999_at(
            frames,
            DEFAULT_FRAME_RATE,
        )));
    }
    let parts: Vec<&str> = text.split(':').collect();
    let total = match parts.len() {
        1 => {
            // Plain seconds, optionally with a fraction.
            let part = parts[0].trim();
            if part.contains('.') || part.contains(',') {
                let replaced = part.replace(',', ".");
                let (whole, fraction) = replaced.split_once('.')?;
                let seconds: f64 = whole.trim().parse().ok()?;
                let millis: f64 = if fraction.len() == 3 {
                    fraction.trim().parse().ok()?
                } else if fraction.is_empty() {
                    0.0
                } else {
                    let scale = 10f64.powi(fraction.len() as i32);
                    fraction.trim().parse::<f64>().ok()? / scale * 1000.0
                };
                seconds * 1000.0 + millis
            } else {
                part.parse::<f64>().ok()? * 1000.0
            }
        }
        3 => {
            let hours: i64 = parts[0].trim().parse().ok()?;
            let minutes: i64 = parts[1].trim().parse().ok()?;
            let seconds_part = parts[2].trim();
            let (seconds, millis) = match seconds_part.split_once(['.', ',']) {
                Some((whole, fraction)) => {
                    let seconds: i64 = whole.trim().parse().ok()?;
                    let millis: i64 = fraction.trim().parse().ok()?;
                    (seconds, millis)
                }
                None => (seconds_part.parse().ok()?, 0),
            };
            hours as f64 * 3_600_000.0
                + minutes as f64 * 60_000.0
                + seconds as f64 * 1000.0
                + millis as f64
        }
        4 => {
            // hh:mm:ss:ff — frames at the default frame rate.
            let hours: i64 = parts[0].trim().parse().ok()?;
            let minutes: i64 = parts[1].trim().parse().ok()?;
            let seconds: i64 = parts[2].trim().parse().ok()?;
            let frames: f64 = parts[3].trim().parse().ok()?;
            let millis = frames_to_milliseconds_max_999_at(frames, DEFAULT_FRAME_RATE);
            hours as f64 * 3_600_000.0
                + minutes as f64 * 60_000.0
                + seconds as f64 * 1000.0
                + millis
        }
        _ => return None,
    };
    if !total.is_finite() {
        return None;
    }
    Some(TimeCode::new(total))
}

/// The value of the attribute whose name ends with `name` (so `begin` matches
/// `begin`, `ttm:begin` and `smpte:begin`, but not `xbegin`).
fn tag_attr_ending_with(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let mut from = 0;
    while let Some(offset) = tag[from..].find(&needle) {
        let at = from + offset;
        let prev_is_name_char = tag[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if !prev_is_name_char {
            let rest = &tag[at + needle.len()..];
            if let Some(end) = rest.find('"') {
                return Some(rest[..end].to_string());
            }
        }
        from = at + 1;
    }
    None
}

/// Scan the element start tags `<name ...>` / `<name .../>` of the document,
/// skipping comments, processing instructions and declarations.
fn find_start_tags(all: &str) -> Vec<(usize, String)> {
    let mut tags = Vec::new();
    let bytes = all.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'<' {
            let Some(relative) = all[index + 1..].find('>') else {
                index += 1;
                continue;
            };
            let end = index + 1 + relative;
            let first = all[index + 1..].chars().next();
            if !matches!(first, Some('/') | Some('!') | Some('?')) {
                tags.push((index, all[index..=end].to_string()));
            }
            index = end + 1;
            continue;
        }
        index += 1;
    }
    tags
}

/// The `src` of the first `<image>` / `<prefix:image>` tag inside `window`.
fn window_image_src(window: &str) -> Option<String> {
    for needle in ["<image", ":image"] {
        let mut from = 0;
        while let Some(offset) = window[from..].find(needle) {
            let at = from + offset;
            let after = at + needle.len();
            if matches!(
                window[after..].chars().next(),
                Some(' ') | Some('\t') | Some('>') | Some('/')
            ) && let Some(gt_rel) = window[after..].find('>')
            {
                let tag = &window[at..=after + gt_rel];
                if let Some(src) = tag_attr(tag, "src") {
                    return Some(src);
                }
            }
            from = at + 1;
        }
    }
    None
}

/// Format total milliseconds as `hh:mm:ss.mmm`.
fn format_tt_time(total: f64) -> String {
    let total = total.round() as i64;
    let hours = total / 3_600_000;
    let minutes = (total % 3_600_000) / 60_000;
    let seconds = (total % 60_000) / 1_000;
    let millis = total % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// `Timed Text Image` — the TimedTextImage class (`.xml`).
///
/// C# has no `IsMine` guard beyond the marker checks; detection loads the
/// file. Cues are elements carrying a `*begin` attribute (C# also collects
/// leaf elements, but those never carry `begin` and are skipped). The C#
/// `couldBeFrames` / `couldBeMillisecondsWithMissingLastDigit` heuristics are
/// kept, although the port decodes `hh:mm:ss:ff` unambiguously as frames, so
/// the final frame/millisecond re-interpretation passes rarely fire.
#[derive(Debug)]
pub struct TimedTextImage;

impl SubtitleFormat for TimedTextImage {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Text Image"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if all.contains("xmlns:tts=\"http://www.w3.org/2006/04") {
            return false;
        }
        if !(all.contains("=\"http://www.w3.org/ns/ttml#parameter")
            && (all.contains(".png") || all.contains(".jpg") || all.contains(".bmp")))
        {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if all.contains("xmlns:tts=\"http://www.w3.org/2006/04") {
            return Ok(());
        }
        if !(all.contains("=\"http://www.w3.org/ns/ttml#parameter")
            && (all.contains(".png") || all.contains(".jpg") || all.contains(".bmp")))
        {
            return Ok(());
        }
        let cues: Vec<(usize, String)> = find_start_tags(&all)
            .into_iter()
            .filter(|(_, tag)| tag_attr_ending_with(tag, "begin").is_some())
            .collect();
        let mut paragraphs = Vec::new();
        let mut could_be_frames = true;
        let mut could_be_millis_missing_last_digit = true;
        for (cue_index, (position, tag)) in cues.iter().enumerate() {
            let Some(start_raw) = tag_attr_ending_with(tag, "begin") else {
                continue;
            };
            let end_raw = tag_attr_ending_with(tag, "end");
            let dur_raw = tag_attr_ending_with(tag, "duration");
            let window_end = cues
                .get(cue_index + 1)
                .map(|(next, _)| *next)
                .unwrap_or(all.len());
            let window = &all[position + tag.len()..window_end];
            let mut text = window_image_src(window).unwrap_or_default();
            if text.is_empty() {
                // IMSC image profile: <div smpte:backgroundImage="0001.png"/>.
                // A "#id" value points at an embedded image, which is the
                // Timed Text Base64 Image format.
                if let Some(background) = tag_attr_ending_with(tag, "backgroundImage") {
                    let background = background.trim().to_string();
                    if !background.starts_with('#') {
                        text = background;
                    }
                }
            }
            let text = text.trim().to_string();
            // C# parses `start` inside each branch; both branches return the
            // (start, end) pair they built.
            let (start_code, end_code) = if let Some(end_raw) = end_raw.as_deref() {
                let (start_str, end_str) = (start_raw.as_str(), end_raw);
                if !(end_str.len() == 11
                    && end_str.as_bytes().get(8) == Some(&b':')
                    && start_str.len() == 11
                    && start_str.as_bytes().get(8) == Some(&b':'))
                {
                    could_be_frames = false;
                }
                if !(could_be_millis_missing_last_digit
                    && end_str.len() == 11
                    && start_str.len() == 11
                    && end_str.as_bytes().get(8) == Some(&b'.')
                    && start_str.as_bytes().get(8) == Some(&b'.'))
                {
                    could_be_millis_missing_last_digit = false;
                }
                // Plain seconds: "1.5" / "2.75".
                if !start_str.contains(':')
                    && start_str.matches('.').count() == 1
                    && !end_str.contains(':')
                    && end_str.matches('.').count() == 1
                    && let (Ok(d_begin), Ok(d_end)) =
                        (start_str.parse::<f64>(), end_str.parse::<f64>())
                {
                    paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(d_begin * 1000.0),
                        TimeCode::new(d_end * 1000.0),
                    ));
                    continue;
                }
                let (mut start_str, mut end_str) = (start_str.to_string(), end_str.to_string());
                if !could_be_frames {
                    if end_str.len() == 11 && end_str.as_bytes()[8] == b'.' {
                        end_str.push('0');
                    } else if end_str.len() == 10 && end_str.as_bytes()[8] == b'.' {
                        end_str.push_str("00");
                    }
                    if start_str.len() == 11 && start_str.as_bytes()[8] == b'.' {
                        start_str.push('0');
                    } else if start_str.len() == 10 && start_str.as_bytes()[8] == b'.' {
                        start_str.push_str("00");
                    }
                    could_be_millis_missing_last_digit = false;
                }
                let start_bytes = start_str.as_bytes();
                let end_bytes = end_str.as_bytes();
                if start_bytes.len() == 8
                    && start_bytes[2] == b':'
                    && start_bytes[5] == b':'
                    && end_bytes.len() == 8
                    && end_bytes[2] == b':'
                    && end_bytes[5] == b':'
                {
                    // hh:mm:ss with no fractional part.
                    let parse_clock8 = |value: &str| -> Option<TimeCode> {
                        let parts: Vec<&str> = value.split(':').collect();
                        let hours: i64 = parts[0].parse().ok()?;
                        let minutes: i64 = parts[1].parse().ok()?;
                        let seconds: i64 = parts[2].parse().ok()?;
                        Some(TimeCode::new(
                            hours as f64 * 3_600_000.0
                                + minutes as f64 * 60_000.0
                                + seconds as f64 * 1000.0,
                        ))
                    };
                    let (Some(start), Some(end)) =
                        (parse_clock8(&start_str), parse_clock8(&end_str))
                    else {
                        continue;
                    };
                    (start, end)
                } else {
                    let (Some(start), Some(end)) =
                        (parse_tt_time(&start_str), parse_tt_time(&end_str))
                    else {
                        continue;
                    };
                    (start, end)
                }
            } else if let Some(dur_raw) = dur_raw.as_deref() {
                let (start_str, dur_str) = (start_raw.as_str(), dur_raw);
                if !(dur_str.len() == 11
                    && dur_str.as_bytes().get(8) == Some(&b':')
                    && start_str.len() == 11
                    && start_str.as_bytes().get(8) == Some(&b':'))
                {
                    could_be_frames = false;
                }
                if !(could_be_millis_missing_last_digit
                    && dur_str.len() == 11
                    && start_str.len() == 11
                    && dur_str.as_bytes().get(8) == Some(&b'.')
                    && start_str.as_bytes().get(8) == Some(&b'.'))
                {
                    could_be_millis_missing_last_digit = false;
                }
                let (Some(duration), Some(start)) =
                    (parse_tt_time(dur_str), parse_tt_time(start_str))
                else {
                    continue;
                };
                (
                    start,
                    TimeCode::new(start.total_milliseconds() + duration.total_milliseconds()),
                )
            } else {
                continue;
            };
            paragraphs.push(Paragraph::new(0, text, start_code, end_code));
        }
        // C# RemoveEmptyLines(): cues without text are dropped.
        paragraphs.retain(|paragraph| !paragraph.text.trim().is_empty());
        if could_be_frames && !paragraphs.is_empty() {
            let ms_component = |total: f64| total.rem_euclid(1000.0);
            let all_30_or_below = paragraphs.iter().all(|paragraph| {
                ms_component(paragraph.start_time.total_milliseconds()) <= 30.0
                    && ms_component(paragraph.end_time.total_milliseconds()) <= 30.0
            });
            if all_30_or_below {
                let convert = |total: f64| {
                    let component = ms_component(total);
                    (total - component)
                        + frames_to_milliseconds_max_999_at(component, DEFAULT_FRAME_RATE)
                };
                for paragraph in &mut paragraphs {
                    let start = convert(paragraph.start_time.total_milliseconds());
                    let end = convert(paragraph.end_time.total_milliseconds());
                    *paragraph = Paragraph::new(
                        paragraph.number,
                        paragraph.text.clone(),
                        TimeCode::new(start),
                        TimeCode::new(end),
                    );
                }
            }
        } else if could_be_millis_missing_last_digit {
            for paragraph in &mut paragraphs {
                let convert = |total: f64| {
                    let component = total.rem_euclid(1000.0);
                    (total - component) + component * 10.0
                };
                let start = convert(paragraph.start_time.total_milliseconds());
                let end = convert(paragraph.end_time.total_milliseconds());
                *paragraph = Paragraph::new(
                    paragraph.number,
                    paragraph.text.clone(),
                    TimeCode::new(start),
                    TimeCode::new(end),
                );
            }
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# throws NotImplementedException for TimedTextImage.
        Err(FormatError::SerializeFailed(
            "C# throws NotImplementedException".to_string(),
        ))
    }
}

// ========================================================================
// Timed Text Base64 Image — the C# `TimedTextBase64Image` class
// ========================================================================

/// The `<smpte:image ...>base64</smpte:image>` blocks as (start tag, inner).
fn find_smpte_image_blocks(all: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find("<smpte:image") {
        let start = from + offset;
        let after = start + "<smpte:image".len();
        if !matches!(
            all[after..].chars().next(),
            Some(' ') | Some('\t') | Some('\n') | Some('>') | Some('/')
        ) {
            from = start + 1;
            continue;
        }
        let Some(gt_rel) = all[after..].find('>') else {
            break;
        };
        let gt = after + gt_rel;
        let tag = &all[start..=gt];
        let Some(close_rel) = all[gt + 1..].find("</smpte:image>") else {
            break;
        };
        let close = gt + 1 + close_rel;
        blocks.push((tag.to_string(), all[gt + 1..close].to_string()));
        from = close + "</smpte:image>".len();
    }
    blocks
}

/// `Timed Text Base64 Image` — the TimedTextBase64Image class (`.xml`).
///
/// C# resolves `smpte:backgroundImage="#id"` fragment references against the
/// embedded `<smpte:image xml:id="id">` elements and falls back to document
/// order when the reference is not a fragment. The C# `ToText` is a stub that
/// writes paragraph numbers and times into the wrong elements; the port
/// writes the structure its own header comment documents, which round-trips
/// through this loader.
#[derive(Debug)]
pub struct TimedTextBase64Image;

impl SubtitleFormat for TimedTextBase64Image {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Text Base64 Image"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("smpte:backgroundImage")
            || !all.contains("smpte:image")
            || !all.contains("imagetype=")
        {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("smpte:backgroundImage")
            || !all.contains("smpte:image")
            || !all.contains("imagetype=")
        {
            return Ok(());
        }
        let mut images_by_id: Vec<(String, String)> = Vec::new();
        let mut images_in_order: Vec<String> = Vec::new();
        for (tag, inner) in find_smpte_image_blocks(&all) {
            let text = inner.trim().to_string();
            images_in_order.push(text.clone());
            if let Some(id) = tag_attr(&tag, "xml:id").or_else(|| tag_attr(&tag, "id")) {
                let id = id.trim().to_string();
                if !id.is_empty() && !images_by_id.iter().any(|(known, _)| known == &id) {
                    images_by_id.push((id, text));
                }
            }
        }
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut image_index = 0usize;
        for (_position, tag) in find_start_tags(&all) {
            let Some(reference) = tag_attr_ending_with(&tag, "backgroundImage") else {
                continue;
            };
            let (Some(start_raw), Some(end_raw)) = (
                tag_attr_ending_with(&tag, "begin"),
                tag_attr_ending_with(&tag, "end"),
            ) else {
                continue;
            };
            let (Some(start), Some(end)) = (parse_tt_time(&start_raw), parse_tt_time(&end_raw))
            else {
                continue;
            };
            let text = if let Some(fragment) = reference.strip_prefix('#') {
                match images_by_id.iter().find(|(id, _)| id == fragment) {
                    Some((_, text)) => text.clone(),
                    None => continue, // C# counts an error and skips
                }
            } else if image_index < images_in_order.len() {
                let text = images_in_order[image_index].clone();
                image_index += 1;
                text
            } else {
                continue;
            };
            // C# merges a repeated identical image shown for under 3 s.
            if let Some(last) = paragraphs.last_mut().filter(|last| {
                last.text == text
                    && (last.end_time.total_milliseconds() - end.total_milliseconds()).abs()
                        < 3000.0
            }) {
                last.end_time = end;
                continue;
            }
            paragraphs.push(Paragraph::new(0, text, start, end));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
            "<tt xml:lang=\"fr\" xmlns:smpte=\"http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt\" xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" tts:extent=\"720px 576px\">\n",
            "<head>\n",
            "  <ttp:profile use=\"http://www.w3.org/ns/ttml/profile/sdp-us\"/>\n",
            "   <metadata>\n",
        ));
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            out.push_str(&format!(
                "     <smpte:image xml:id=\"img{index}\" imagetype=\"PNG\" encoding=\"Base64\">{}</smpte:image>\n",
                paragraph.text
            ));
        }
        out.push_str(concat!(
            "   </metadata>\n",
            "  <layout>\n",
            "    <region tts:extent=\"100% 100%\" tts:origin=\"0px 0px\" xml:id=\"region1\"/>\n",
            "  </layout>\n",
            "</head>\n",
            "<body>\n",
        ));
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            out.push_str(&format!(
                "  <div smpte:backgroundImage=\"#img{index}\" xml:id=\"caption{index}\" ttm:role=\"caption\" begin=\"{}\" end=\"{}\" region=\"region1\"/>\n",
                format_tt_time(paragraph.start_time.total_milliseconds()),
                format_tt_time(paragraph.end_time.total_milliseconds())
            ));
        }
        out.push_str("</body>\n</tt>");
        Ok(out)
    }
}

// ========================================================================
// WebVTT based thumbnails — the C# `WebVttThumbnail` class
// ========================================================================

/// C# checks the cue text against the image suffixes, case-insensitive.
fn is_thumbnail_text(text: &str) -> bool {
    let lowercased = text.to_lowercase();
    lowercased.ends_with(".png")
        || lowercased.ends_with(".jpg")
        || lowercased.ends_with(".jpeg")
        || lowercased.contains(".png#xywh=")
        || lowercased.contains(".jpg#xywh=")
        || lowercased.contains(".jpeg#xywh=")
}

/// `WebVTT based thumbnails` — the WebVttThumbnail class (`.vtt`).
///
/// Read-only: C# `ToText` throws `NotImplementedException`. The file is a
/// plain WebVTT document whose every cue names an image (with or without a
/// `#xywh=` sprite suffix); one non-image cue makes the file not this
/// format. The C# `GetBitmap` sprite-sheet cropping has no counterpart in
/// this crate, which carries text only.
#[derive(Debug)]
pub struct WebVttThumbnail;

impl SubtitleFormat for WebVttThumbnail {
    fn extension(&self) -> &str {
        "vtt"
    }

    fn name(&self) -> &str {
        "WebVTT based thumbnails"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut loaded = Subtitle::empty();
        if crate::vtt::Vtt
            .load_subtitle(&mut loaded, lines, file_name)
            .is_err()
        {
            return Ok(());
        }
        if loaded.paragraphs.is_empty() {
            return Ok(());
        }
        if loaded
            .paragraphs
            .iter()
            .all(|paragraph| is_thumbnail_text(&paragraph.text))
        {
            subtitle.paragraphs = loaded.paragraphs;
        }
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# throws NotImplementedException for WebVttThumbnail.
        Err(FormatError::SerializeFailed(
            "C# throws NotImplementedException".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    // ---- existing formats -------------------------------------------------

    const SPU_IMAGE: &str = "<subpictures>\n\
<spu start=\"1.0\" end=\"2.5\" image=\"img1.png\"/>\n\
<spu start=\"3.0\" end=\"4.0\" image=\"img2.png\"/>\n\
</subpictures>";

    #[test]
    fn spu_image_detects_loads_and_is_read_only() {
        let source = lines(SPU_IMAGE);
        assert!(SpuImage.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        SpuImage
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "img1.png");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 4000.0);
        assert!(SpuImage.to_text(&subtitle, String::new()).is_err());
        assert!(!SpuImage.is_mine(&lines("<subpictures/>"), "a.xml"));
    }

    #[test]
    fn se_image_html_index_detects_and_loads() {
        // The C# regex gate is `^#\d+:\d+` and the time tokens must be clean
        // (C# `int.Parse` does not trim), so the clocks hug the `--&gt;`.
        let line = "#00:00:01.000--&gt;00:00:02.000<div><img src=\"img1.png\"/></div>";
        let source = lines(line);
        assert!(SeImageHtmlIndex.is_mine(&source, "index.html"));
        // The extension gate: a .xml file is never claimed.
        assert!(!SeImageHtmlIndex.is_mine(&source, "index.xml"));
        let mut subtitle = Subtitle::empty();
        SeImageHtmlIndex
            .load_subtitle(&mut subtitle, &source, "index.html")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "img1.png");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert!(SeImageHtmlIndex.to_text(&subtitle, String::new()).is_err());
    }

    #[test]
    fn sonic_dvd_producer_detects_loads_and_round_trips() {
        let source = lines("1     00:00:01:00  00:00:04:00  Hello world");
        assert!(SonicDvdProducer.is_mine(&source, "a.txt"));
        // Without the column padding this is not the format.
        assert!(!SonicDvdProducer.is_mine(&lines("1 00:00:01:00 00:00:04:00 Hello"), "a.txt"));
        let mut subtitle = Subtitle::empty();
        SonicDvdProducer
            .load_subtitle(&mut subtitle, &source, "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        let written = SonicDvdProducer.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("Hello world"));
    }

    #[test]
    fn sonic_scenarist_bitmaps_detects_loads_and_round_trips() {
        let source = lines("0001       00:00:01:00  00:00:04:00  img1.png");
        assert!(SonicScenaristBitmaps.is_mine(&source, "a.sst"));
        // The extension gate.
        assert!(!SonicScenaristBitmaps.is_mine(&source, "a.txt"));
        let mut subtitle = Subtitle::empty();
        SonicScenaristBitmaps
            .load_subtitle(&mut subtitle, &source, "a.sst")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "img1.png");
        let written = SonicScenaristBitmaps
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.contains("img1.png"));
    }

    #[test]
    fn sat_box_png_detects_loads_and_is_read_only() {
        let source = lines("<I s=\"0.600\" e=\"3.720\" i=\"AYZ-1.png\"/>");
        assert!(SatBoxPng.is_mine(&source, "a.txt"));
        let mut subtitle = Subtitle::empty();
        SatBoxPng
            .load_subtitle(&mut subtitle, &source, "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "AYZ-1.png");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            600.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3720.0);
        assert!(SatBoxPng.to_text(&subtitle, String::new()).is_err());
        assert!(!SatBoxPng.is_mine(&lines("no images here"), "a.txt"));
    }

    // ---- new formats ------------------------------------------------------

    const TIMED_TEXT_IMAGE: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" ttp:timeBase=\"media\" tts:extent=\"720px 576px\">\n\
<head><metadata/></head>\n\
<body><div>\n\
<div smpte:backgroundImage=\"0001.png\" begin=\"00:00:01.000\" end=\"00:00:02.000\"/>\n\
<div smpte:backgroundImage=\"0002.png\" begin=\"00:00:02.500\" end=\"00:00:03.000\"/>\n\
</div></body>\n\
</tt>";

    #[test]
    fn timed_text_image_detects_loads_and_is_read_only() {
        let source = lines(TIMED_TEXT_IMAGE);
        assert!(TimedTextImage.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        TimedTextImage
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "0001.png");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[1].text, "0002.png");
        assert!(TimedTextImage.to_text(&subtitle, String::new()).is_err());
        // Negative: the 2006-04 styling namespace disqualifies the document.
        assert!(!TimedTextImage.is_mine(
            &lines(&TIMED_TEXT_IMAGE.replace(
                "http://www.w3.org/ns/ttml#styling",
                "http://www.w3.org/2006/04/ttaf1#styling"
            )),
            "a.xml"
        ));
        // Negative: no image extension anywhere.
        assert!(
            !TimedTextImage.is_mine(
                &lines(
                    &TIMED_TEXT_IMAGE
                        .replace("0001.png", "0001.bmp")
                        .replace("0002.png", "0002.bmp")
                        .replace(".bmp", ".tif")
                ),
                "a.xml"
            )
        );
    }

    #[test]
    fn timed_text_image_reads_seconds_and_frame_clocks() {
        let seconds = lines(concat!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\">",
            "<body><div><div smpte:backgroundImage=\"a.png\" begin=\"1.0\" end=\"2.5\"/></div></body></tt>"
        ));
        let mut subtitle = Subtitle::empty();
        TimedTextImage
            .load_subtitle(&mut subtitle, &seconds, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);

        let frames = lines(concat!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\">",
            "<body><div><div smpte:backgroundImage=\"a.png\" begin=\"00:00:01:00\" end=\"00:00:02:00\"/></div></body></tt>"
        ));
        let mut subtitle = Subtitle::empty();
        TimedTextImage
            .load_subtitle(&mut subtitle, &frames, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    const TIMED_TEXT_BASE64_IMAGE: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<tt xml:lang=\"en\" xmlns:smpte=\"http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt\" xmlns=\"http://www.w3.org/ns/ttml\">\n\
<head><metadata>\n\
<smpte:image xml:id=\"img0\" imagetype=\"PNG\" encoding=\"Base64\">iVBORw0KGgo=</smpte:image>\n\
</metadata></head>\n\
<body>\n\
<div smpte:backgroundImage=\"#img0\" begin=\"00:00:01.000\" end=\"00:00:02.000\"/>\n\
</div></body>\n\
</tt>";

    #[test]
    fn timed_text_base64_image_detects_loads_and_round_trips() {
        let source = lines(TIMED_TEXT_BASE64_IMAGE);
        assert!(TimedTextBase64Image.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        TimedTextBase64Image
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "iVBORw0KGgo=");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        let written = TimedTextBase64Image
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.contains("imagetype=\"PNG\""));
        assert!(written.contains("smpte:backgroundImage=\"#img0\""));
        let mut reloaded = Subtitle::empty();
        TimedTextBase64Image
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "iVBORw0KGgo=");
        // Negative: missing markers.
        assert!(!TimedTextBase64Image.is_mine(&lines("<tt>nothing</tt>"), "a.xml"));
    }

    #[test]
    fn timed_text_base64_image_merges_repeated_images() {
        let source = lines(concat!(
            "<tt xmlns:smpte=\"http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt\">\n",
            "<head><metadata><smpte:image xml:id=\"img0\" imagetype=\"PNG\" encoding=\"Base64\">AAAA</smpte:image></metadata></head>\n",
            "<body>\n",
            "<div smpte:backgroundImage=\"#img0\" begin=\"00:00:01.000\" end=\"00:00:02.000\"/>\n",
            "<div smpte:backgroundImage=\"#img0\" begin=\"00:00:01.500\" end=\"00:00:02.500\"/>\n",
            "</body></tt>"
        ));
        let mut subtitle = Subtitle::empty();
        TimedTextBase64Image
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        // The second cue repeats the same image under 3 s, so it merges.
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
    }

    const WEBVTT_THUMBNAILS: &str = "WEBVTT\n\
\n\
00:00:01.000 --> 00:00:02.000\n\
img1.png\n\
\n\
00:00:02.000 --> 00:00:03.000\n\
sprites.png#xywh=0,0,160,90\n\
";

    #[test]
    fn webvtt_thumbnail_detects_loads_and_is_read_only() {
        let source = lines(WEBVTT_THUMBNAILS);
        assert!(WebVttThumbnail.is_mine(&source, "a.vtt"));
        let mut subtitle = Subtitle::empty();
        WebVttThumbnail
            .load_subtitle(&mut subtitle, &source, "a.vtt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "img1.png");
        assert_eq!(subtitle.paragraphs[1].text, "sprites.png#xywh=0,0,160,90");
        assert!(WebVttThumbnail.to_text(&subtitle, String::new()).is_err());
        // One non-image cue disqualifies the whole document.
        let mixed = WEBVTT_THUMBNAILS.replace("img1.png", "Hello world");
        assert!(!WebVttThumbnail.is_mine(&lines(&mixed), "a.vtt"));
        let mut subtitle = Subtitle::empty();
        WebVttThumbnail
            .load_subtitle(&mut subtitle, &lines(&mixed), "a.vtt")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn wave13b_image_formats_never_panic_on_hostile_input() {
        let formats: [&dyn SubtitleFormat; 8] = [
            &SpuImage,
            &SeImageHtmlIndex,
            &SonicDvdProducer,
            &SonicScenaristBitmaps,
            &SatBoxPng,
            &TimedTextImage,
            &TimedTextBase64Image,
            &WebVttThumbnail,
        ];
        for input in [
            "",
            "<",
            "<smpte:image",
            "<div smpte:backgroundImage=\"#",
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n",
            "<tt xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\"><div smpte:backgroundImage=\"a.png\" begin=\"x\" end=\"y\"/></tt>",
        ] {
            let source = lines(input);
            for format in formats {
                let _ = format.is_mine(&source, "a.xml");
                let mut subtitle = Subtitle::empty();
                let _ = format.load_subtitle(&mut subtitle, &source, "a.xml");
                let _ = format.to_text(&subtitle, String::new());
            }
        }
    }

    #[test]
    fn parse_tt_time_covers_the_common_shapes() {
        assert_eq!(parse_tt_time("1.5s").unwrap().total_milliseconds(), 1500.0);
        assert_eq!(parse_tt_time("250ms").unwrap().total_milliseconds(), 250.0);
        assert_eq!(
            parse_tt_time("00:00:01.000").unwrap().total_milliseconds(),
            1000.0
        );
        assert_eq!(
            parse_tt_time("00:00:01,500").unwrap().total_milliseconds(),
            1500.0
        );
        assert_eq!(
            parse_tt_time("00:00:02").unwrap().total_milliseconds(),
            2000.0
        );
        assert_eq!(
            parse_tt_time("00:00:01:00").unwrap().total_milliseconds(),
            1000.0
        );
        assert!(parse_tt_time("").is_none());
        assert!(parse_tt_time("garbage").is_none());
        assert!(parse_tt_time("00:99:99:99:99").is_none());
    }
}
