//! Wave 13 heavy formats (pack A).
//!
//! C# references:
//! - `SubtitleEdit/src/libse/SubtitleFormats/Utx.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/UtxFrames.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/VidIcelandic.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/TmpegEncText.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/TmpegEncAW5.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/StructuredTitles.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/UniversalSubtitleFormat.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/Xif.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/Xmp.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/YouTubeAnnotations.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/PListCaption.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/ProjectionSubtitleList.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/SubtitleEditorProject.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/LambdaCap.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/MsOfficeWorkbook.cs`
//!
//! # Documented differences / limits
//!
//! - `Utx` / `UtxFrames` use `text::DEFAULT_FRAME_RATE` (23.976) for frame
//!   conversion, matching C#'s default `CurrentFrameRate`.
//! - `VidIcelandic` is load-only in C# (`ToText` returns "Not implemented!").
//!   The Rust port also refuses writing with `FormatError::SerializeFailed`.
//!   Detection is extension-gated (`.vid`) plus shape check; C# reads the file
//!   directly with a DOS-861 encoding fallback, which Rust cannot reproduce
//!   without the file bytes, so loading assumes already-decoded UTF-8 lines.
//! - `TmpegEncAW5` extends C# `TmpegEncXml`; the port reuses the same
//!   layout/writing logic in a self-contained form (no shared private helpers
//!   from `tmpegenc_xml.rs` are exposed).
//! - `StructuredTitles` preserves C# `EncodeTimeCode`/`DecodeTimeCodeFramesFourParts`
//!   semantics using the default frame rate and keeps the `C1Y00` position code
//!   default.
//! - `UniversalSubtitleFormat` / `Xif` / `Xmp` / `YouTubeAnnotations` /
//!   `PListCaption` / `ProjectionSubtitleList` / `SubtitleEditorProject` /
//!   `MsOfficeWorkbook` are parsed with dependency-free XML scanning, matching
//!   the supported C# element/attribute shapes. Full XML (DTD, namespaces beyond
//!   literal matching where C# uses them, arbitrary entities) is not implemented.
//! - `MsOfficeWorkbook` targets the C# "MS Office Workbook" SpreadsheetML shape
//!   (`urn:schemas-microsoft-com:office:spreadsheet`) and does not support real
//!   OOXML `.xlsx` zip packages (no zip dependency).
//! - `LambdaCap` implements the C# line-based `.cap` format (voice/text cues
//!   with `N ... VC/TC ...` records). It is distinct from the binary CapMaker
//!   Plus format already registered as a binary format.
//! - `WebVttAutoCaptionsCleaner` (static helper, not a `SubtitleFormat`),
//!   `AribB24Decoder`/`AribB24Tables` (decoder helpers, not `SubtitleFormat`
//!   classes), `AribB36` (binary caption file depending on Arib decoder +
//!   SkiaSharp), `TextST` (binary Blu-ray TextST), `VideoCdDat` (binary VCD
//!   DAT), `OresmeDocXDocument` (docx zip, no zip dependency), and `Ultech130`
//!   (binary .ult/.uld file-system loader) are intentionally not implemented as
//!   registered formats in this module.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, decode_html_entities, remove_ssa_tags, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

const MAX_TOTAL_MS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

fn join_lines(lines: &[String]) -> String {
    lines.join("\n")
}

fn frames_to_ms_default(frames: i64) -> f64 {
    (frames as f64 * (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round()
}

fn ms_to_frames_default(ms: f64) -> i64 {
    (ms / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round() as i64
}

fn decode_timecode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    // C# DecodeTimeCodeFramesFourParts: HH:MM:SS:FF (frames) using default frame rate
    if parts.len() != 4 {
        return None;
    }
    let h: i64 = parts[0].trim().parse().ok()?;
    let m: i64 = parts[1].trim().parse().ok()?;
    let s: i64 = parts[2].trim().parse().ok()?;
    let f: i64 = parts[3].trim().parse().ok()?;
    if h < 0 || m < 0 || s < 0 || f < 0 {
        return None;
    }
    let ms = frames_to_ms_default(f);
    let total = ((h * 3600 + m * 60 + s) as f64) * 1000.0 + ms;
    if !total.is_finite() || !(0.0..=MAX_TOTAL_MS).contains(&total) {
        return None;
    }
    Some(TimeCode::new(total))
}

fn ms_to_hhmmssff_default(total_ms: f64) -> (i64, i64, i64, i64) {
    let total = total_ms.max(0.0).round() as i64;
    let ms = total % 1000;
    let total_seconds = total / 1000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    let frames = ms_to_frames_default(ms as f64);
    (hours, minutes, seconds, frames)
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    decode_html_entities(s)
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle1 = format!("{name}=\"");
    if let Some(i) = tag.find(&needle1) {
        let rest = &tag[i + needle1.len()..];
        let end = rest.find('"')?;
        return Some(xml_unescape(&rest[..end]));
    }
    let needle2 = format!("{name}='");
    if let Some(i) = tag.find(&needle2) {
        let rest = &tag[i + needle2.len()..];
        let end = rest.find('\'')?;
        return Some(xml_unescape(&rest[..end]));
    }
    None
}

fn extract_tag_inner(xml: &str, tag: &str) -> Option<String> {
    let open_pat = format!("<{tag}");
    let start = xml.find(&open_pat)?;
    let after_open = &xml[start..];
    let gt = after_open.find('>')?;
    // handle self-closing
    if after_open.as_bytes().get(gt.wrapping_sub(1)) == Some(&b'/') {
        return Some(String::new());
    }
    let content_start = start + gt + 1;
    let close_pat = format!("</{tag}>");
    let end = xml[content_start..].find(&close_pat)? + content_start;
    Some(xml[content_start..end].to_string())
}

fn extract_attr_ci(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();
    for quote in ['"', '\''] {
        let needle = format!("{name_lower}={quote}");
        if let Some(i) = lower.find(&needle) {
            let rest = &tag[i + needle.len()..];
            let end = rest.find(quote)?;
            return Some(xml_unescape(&rest[..end]));
        }
    }
    None
}

fn extract_tag_inner_ci(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let tag_lower = tag.to_ascii_lowercase();
    let open_pat = format!("<{tag_lower}");
    let start = lower.find(&open_pat)?;
    let after_open = &lower[start..];
    let gt = after_open.find('>')?;
    if after_open.as_bytes().get(gt.wrapping_sub(1)) == Some(&b'/') {
        return Some(String::new());
    }
    let content_start = start + gt + 1;
    let close_pat = format!("</{tag_lower}>");
    let end_rel = lower[content_start..].find(&close_pat)?;
    let end = content_start + end_rel;
    Some(xml[content_start..end].to_string())
}

fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn parse_timecode_hms_ms(s: &str) -> Option<TimeCode> {
    // accepts hh:mm:ss:ms or hh:mm:ss.ms or hh:mm:ss,ms or variants
    let t = s.trim();
    let parts: Vec<&str> = t.split([':', '.', ',']).filter(|p| !p.is_empty()).collect();
    if parts.len() == 4 {
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let sec: i64 = parts[2].parse().ok()?;
        let ms: i64 = parts[3].parse().ok()?;
        let total = ((h * 3600 + m * 60 + sec) as f64) * 1000.0 + ms as f64;
        if (0.0..=MAX_TOTAL_MS).contains(&total) {
            return Some(TimeCode::new(total));
        }
    } else if parts.len() == 3 {
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let sec: i64 = parts[2].parse().ok()?;
        let total = ((h * 3600 + m * 60 + sec) as f64) * 1000.0;
        if (0.0..=MAX_TOTAL_MS).contains(&total) {
            return Some(TimeCode::new(total));
        }
    } else if parts.len() == 2 {
        let sec: i64 = parts[0].parse().ok()?;
        let ms: i64 = parts[1].parse().ok()?;
        let total = sec as f64 * 1000.0 + ms as f64;
        if (0.0..=MAX_TOTAL_MS).contains(&total) {
            return Some(TimeCode::new(total));
        }
    } else if parts.len() == 1 {
        let sec: i64 = parts[0].parse().ok()?;
        let total = sec as f64 * 1000.0;
        if (0.0..=MAX_TOTAL_MS).contains(&total) {
            return Some(TimeCode::new(total));
        }
    }
    None
}

fn format_hhmmss_ms_dot(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).round() as i64;
    let ms = total % 1000;
    let ts = total / 1000;
    let s = ts % 60;
    let m = (ts / 60) % 60;
    let h = ts / 3600;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

fn is_digit_str(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

// ---------------------------------------------------------------------------
// Utx
// ---------------------------------------------------------------------------

/// UTX subtitle format (.utx) - C# `Utx`.
#[derive(Debug, Default)]
pub struct Utx;

impl Utx {
    fn parse_time_line(line: &str) -> Option<(TimeCode, TimeCode)> {
        // #0:03:03.23,0:03:08.05
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            return None;
        }
        let body = &trimmed[1..];
        let (left, right) = body.split_once(',')?;
        let start_parts: Vec<&str> = left.trim().split([':', '.']).collect();
        let end_parts: Vec<&str> = right.trim().split([':', '.']).collect();
        let start = decode_timecode_frames_four_parts(&start_parts)?;
        let end = decode_timecode_frames_four_parts(&end_parts)?;
        Some((start, end))
    }

    fn encode_time(time: &TimeCode) -> String {
        let (h, m, s, f) = ms_to_hhmmssff_default(time.total_milliseconds());
        format!("{h}:{m:02}:{s:02}.{f:02}")
    }
}

impl SubtitleFormat for Utx {
    fn extension(&self) -> &str {
        "utx"
    }
    fn name(&self) -> &str {
        "UTX"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut saw = 0usize;
        for line in lines {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if Self::parse_time_line(t).is_some() {
                saw += 1;
                if saw >= 1 {
                    return true;
                }
            }
        }
        false
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut sb = String::new();
        let mut count: i32 = 0;
        for line in lines {
            let trimmed = line.trim();
            if let Some((start, end)) = Self::parse_time_line(trimmed) {
                let text = sb.trim().to_string();
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                sb.clear();
                count += 1;
            } else if !trimmed.is_empty() {
                if !sb.is_empty() {
                    sb.push('\n');
                }
                sb.push_str(trimmed);
                if sb.len() > 5000 {
                    return Ok(());
                }
            } else {
                sb.clear();
            }
            let _ = count;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            out.push_str(&p.text);
            out.push_str(NEWLINE);
            out.push('#');
            out.push_str(&Self::encode_time(&p.start_time));
            out.push(',');
            out.push_str(&Self::encode_time(&p.end_time));
            out.push_str(NEWLINE);
            if i + 1 < subtitle.paragraphs.len() {
                // C# AppendLine adds a newline; the format puts a blank line between blocks
                // (the text+time line was already added; C# uses AppendLine on the formatted string which includes trailing newline)
            }
        }
        Ok(out.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// UtxFrames
// ---------------------------------------------------------------------------

/// UTX (frames) subtitle format (.utx) - C# `UtxFrames`.
#[derive(Debug, Default)]
pub struct UtxFrames;

impl UtxFrames {
    fn parse_time_line(line: &str) -> Option<(TimeCode, TimeCode)> {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            return None;
        }
        let body = &trimmed[1..];
        let parts: Vec<&str> = body
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() != 2 {
            return None;
        }
        let start_frames: i64 = parts[0].parse().ok()?;
        let end_frames: i64 = parts[1].parse().ok()?;
        Some((
            TimeCode::new(frames_to_ms_default(start_frames)),
            TimeCode::new(frames_to_ms_default(end_frames)),
        ))
    }

    fn encode_time(time: &TimeCode) -> String {
        ms_to_frames_default(time.total_milliseconds()).to_string()
    }
}

impl SubtitleFormat for UtxFrames {
    fn extension(&self) -> &str {
        "utx"
    }
    fn name(&self) -> &str {
        "UTX (frames)"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // Must look like "#123,456" (pure integers) and not like Utx timecode with colons/dots
        let mut saw = 0usize;
        for line in lines {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if t.starts_with('#')
                && !t.contains(':')
                && !t.contains('.')
                && Self::parse_time_line(t).is_some()
            {
                saw += 1;
                if saw >= 1 {
                    return true;
                }
            }
        }
        saw > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut text = String::new();
        for line in lines {
            let trimmed = line.trim();
            if let Some((start, end)) = Self::parse_time_line(trimmed) {
                if trimmed.contains(':') { // don't confuse with timecode utx
                    // but parse_time_line only accepts pure ints; safe
                }
                let t = text.trim().to_string();
                subtitle.paragraphs.push(Paragraph::new(0, t, start, end));
                text.clear();
            } else if !trimmed.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(trimmed);
                if text.len() > 5000 {
                    return Ok(());
                }
            } else {
                text.clear();
            }
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            out.push_str(&p.text);
            out.push_str(NEWLINE);
            out.push('#');
            out.push_str(&Self::encode_time(&p.start_time));
            out.push(',');
            out.push_str(&Self::encode_time(&p.end_time));
            out.push_str(NEWLINE);
        }
        Ok(out.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// VidIcelandic
// ---------------------------------------------------------------------------

/// Vid Icelandic (.vid) - C# `VidIcelandic`. Load-only.
#[derive(Debug, Default)]
pub struct VidIcelandic;

impl VidIcelandic {
    fn parse_timecode(line: &str) -> Option<TimeCode> {
        // #S... or #T...  14 chars total: # S H MM SS FF ...? C# uses: hour at [2,1], minutes [3,2], seconds [5,2], frames [7,2]
        // example pattern: #ST? actually regex ^#[ST]\d{14}$
        if line.len() < 9 {
            return None;
        }
        let bytes = line.as_bytes();
        if bytes[0] != b'#' {
            return None;
        }
        if bytes[1] != b'S' && bytes[1] != b'T' {
            return None;
        }
        let hour: i64 = line.get(2..3)?.parse().ok()?;
        let minutes: i64 = line.get(3..5)?.parse().ok()?;
        let seconds: i64 = line.get(5..7)?.parse().ok()?;
        let frames: i64 = line.get(7..9)?.parse().ok()?;
        Some(TimeCode::new(
            ((hour * 3600 + minutes * 60 + seconds) as f64) * 1000.0 + frames_to_ms_default(frames),
        ))
    }

    fn parse_duration(start: &TimeCode, line: &str) -> TimeCode {
        // seconds at [10,2], frames at [12,2]
        let seconds: i64 = line.get(10..12).and_then(|s| s.parse().ok()).unwrap_or(0);
        let frames: i64 = line.get(12..14).and_then(|s| s.parse().ok()).unwrap_or(0);
        let start_total = start.total_milliseconds();
        let (h, m, s, _) = {
            let total = start_total.max(0.0).round() as i64;
            let ts = total / 1000;
            (ts / 3600, (ts / 60) % 60, ts % 60, total % 1000)
        };
        TimeCode::new(
            ((h * 3600 + m * 60 + (s + seconds)) as f64) * 1000.0
                + (start_total % 1000.0).floor()
                + frames_to_ms_default(frames),
        )
    }
}

impl SubtitleFormat for VidIcelandic {
    fn extension(&self) -> &str {
        "vid"
    }
    fn name(&self) -> &str {
        "Vid Icelandic"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let ext_ok = file_name.to_ascii_lowercase().ends_with(".vid");
        let mut saw = 0usize;
        for line in lines {
            let t = line.trim();
            if t.len() == 16
                && (t.starts_with("#S") || t.starts_with("#T"))
                && t[2..].bytes().all(|b| b.is_ascii_digit())
            {
                saw += 1;
            }
        }
        (ext_ok && saw > 0) || saw >= 2
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut current: Option<Paragraph> = None;
        for line in lines {
            let t = line.trim_end().to_string();
            if t.len() == 16
                && (t.starts_with("#S") || t.starts_with("#T"))
                && t[2..].bytes().all(|b| b.is_ascii_digit())
            {
                if let Some(p) = current.take() {
                    subtitle.paragraphs.push(p);
                }
                let start = Self::parse_timecode(&t).unwrap_or_else(|| TimeCode::new(0.0));
                let end = Self::parse_duration(&start, &t);
                current = Some(Paragraph::new(0, String::new(), start, end));
            } else if t.len() > 11 && t.starts_with('B') {
                if let Some(p) = current.as_mut() {
                    let text_part = t[11..].trim().to_string();
                    if p.text.is_empty() {
                        p.text = text_part;
                    } else {
                        p.text.push('\n');
                        p.text.push_str(&text_part);
                    }
                }
            } else if t.len() > 9 && t.starts_with("DG @015 A") {
                let Some(p) = current.as_mut() else {
                    continue;
                };
                let text_part = t[9..].trim().to_string();
                if p.text.is_empty() {
                    p.text = text_part;
                } else {
                    p.text.push('\n');
                    p.text.push_str(&text_part);
                }
            }
        }
        if let Some(p) = current.take() {
            subtitle.paragraphs.push(p);
        }
        // remove empty
        subtitle.paragraphs.retain(|p| !p.text.trim().is_empty());
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Vid Icelandic export is not implemented in C# reference".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------------
// TmpegEncText
// ---------------------------------------------------------------------------

/// Tmpeg Encoder Text (.subtitle) - C# `TmpegEncText`.
#[derive(Debug, Default)]
pub struct TmpegEncText;

impl TmpegEncText {
    fn parse_time(code: &str) -> Option<TimeCode> {
        let code = code.trim().trim_matches('"');
        let parts: Vec<&str> = code
            .split([':', '.', ','])
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() != 4 {
            return None;
        }
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let s: i64 = parts[2].parse().ok()?;
        let ms: i64 = parts[3].parse().ok()?;
        Some(TimeCode::new(
            ((h * 3600 + m * 60 + s) as f64) * 1000.0 + ms as f64,
        ))
    }
}

impl SubtitleFormat for TmpegEncText {
    fn extension(&self) -> &str {
        "subtitle"
    }
    fn name(&self) -> &str {
        "Tmpeg Encoder Text"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines(lines);
        if !all.contains("[ItemData]") {
            return false;
        }
        // look for a line like: 1,1,"00:01:57,269","00:01:59,169",0,"..."
        for line in lines {
            let t = line.trim();
            if t.is_empty()
                || t.starts_with('[')
                || t.starts_with('\'')
                || t.starts_with('"') && t.contains("LayoutData")
            {
                continue;
            }
            let arr: Vec<&str> = t.split(',').collect();
            if arr.len() >= 8 && is_digit_str(arr[0].trim()) && is_digit_str(arr[1].trim()) {
                return true;
            }
        }
        false
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = join_lines(lines);
        if !all.contains("[ItemData]") {
            return Ok(());
        }
        for line in lines {
            let t = line.trim();
            let arr: Vec<&str> = t.split(',').collect();
            if arr.len() >= 8 && is_digit_str(arr[0].trim()) && is_digit_str(arr[1].trim()) {
                let start = match Self::parse_time(format!("{},{}", arr[2], arr[3]).as_str()) {
                    Some(v) => v,
                    None => continue,
                };
                let end = match Self::parse_time(format!("{},{}", arr[4], arr[5]).as_str()) {
                    Some(v) => v,
                    None => continue,
                };
                // text is from last quote segment
                let mut text = t.trim().trim_end_matches('"').to_string();
                if let Some(pos) = text.rfind('"') {
                    text = text[pos + 1..].to_string();
                }
                text = text.replace("\\n", "\n");
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            }
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str(
            r#"[LayoutData]
"Picture bottom layout",4,Tahoma,0.069,17588159451135,0,0,0,0,1,2,0,1,0.00345,0
"Picture top layout",4,Tahoma,0.1,17588159451135,0,0,0,0,1,0,0,1,0.005,0
"Picture left layout",4,Tahoma,0.1,17588159451135,0,0,0,0,0,1,1,1,0.005,0
"Picture right layout",4,Tahoma,0.1,17588159451135,0,0,0,0,2,1,1,1,0.005,0

[LayoutDataEx]
1,0
1,0
1,0
1,1

[ItemData]
"#,
        );
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let text = p.text.replace('\n', "\\n").replace('"', "");
            let start = p.start_time.to_string().replace('.', ",");
            let end = p.end_time.to_string().replace('.', ",");
            sb.push_str(&format!(
                "{},1,\"{}\",\"{}\",0,\"{}\"\n",
                i + 1,
                start,
                end,
                text
            ));
        }
        Ok(sb.trim_end_matches('\n').to_string() + "\n")
    }
}

// ---------------------------------------------------------------------------
// StructuredTitles
// ---------------------------------------------------------------------------

/// Structured titles (.txt) - C# `StructuredTitles`.
#[derive(Debug, Default)]
pub struct StructuredTitles;

fn is_structured_titles_time_line(line: &str) -> bool {
    // ^\d\d\d\d[ a-z]: \d\d:\d\d:\d\d:\d\d,\d\d:\d\d:\d\d:\d\d,\d{1,2}
    let b = line.as_bytes();
    if b.len() < 32 {
        return false;
    }
    if !b[0..4].iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if b[4] != b' ' && !(b[4] as char).is_ascii_lowercase() {
        return false;
    }
    if b[5] != b':' || b[6] != b' ' {
        return false;
    }
    let t1 = &line[7..18];
    let t2 = &line[19..30];
    fn ok_time(t: &str) -> bool {
        let bytes = t.as_bytes();
        bytes.len() == 11
            && bytes[0].is_ascii_digit()
            && bytes[1].is_ascii_digit()
            && bytes[2] == b':'
            && bytes[3].is_ascii_digit()
            && bytes[4].is_ascii_digit()
            && bytes[5] == b':'
            && bytes[6].is_ascii_digit()
            && bytes[7].is_ascii_digit()
            && bytes[8] == b':'
            && bytes[9].is_ascii_digit()
            && bytes[10].is_ascii_digit()
    }
    if !ok_time(t1) {
        return false;
    }
    if b[18] != b',' {
        return false;
    }
    if !ok_time(t2) {
        return false;
    }
    if b[30] != b',' {
        return false;
    }
    let rest = &line[31..];
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    !num.is_empty() && num.len() <= 2
}

fn parse_structured_time(s: &str) -> Option<TimeCode> {
    // HH:MM:SS:FF
    let parts: Vec<&str> = s.trim().split(':').collect();
    decode_timecode_frames_four_parts(&parts)
}

fn encode_structured_time(time: &TimeCode) -> String {
    let (h, m, s, f) = ms_to_hhmmssff_default(time.total_milliseconds());
    format!("{h:02}:{m:02}:{s:02}:{f:02}")
}

fn get_position_code(line_number: usize, extra: &str) -> String {
    if !extra.trim().is_empty() {
        let arr: Vec<&str> = extra.split(':').collect();
        if line_number < arr.len() && arr[line_number].len() == 5 {
            return arr[line_number].to_string();
        }
    }
    "C1Y00".to_string()
}

fn structured_fix_italics(subtitle: &mut Subtitle) {
    for para in &mut subtitle.paragraphs {
        if para.text.contains('<') && para.text.contains('>') {
            let mut sb = String::new();
            for line in normalize_newlines(&para.text).lines() {
                if line.starts_with('<') && line.ends_with('>') {
                    sb.push_str("<i>");
                    sb.push_str(line.trim_start_matches('<').trim_end_matches('>'));
                    sb.push_str("</i>");
                } else {
                    sb.push_str(line);
                }
                sb.push_str(NEWLINE);
            }
            let trimmed = sb.trim_end();
            para.text = crate::scc_html::fix_invalid_italic_tags(trimmed);
        }
    }
}

impl SubtitleFormat for StructuredTitles {
    fn extension(&self) -> &str {
        "txt"
    }
    fn name(&self) -> &str {
        "Structured titles"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut saw_header = false;
        let mut saw_time = 0usize;
        for line in lines {
            if line.trim() == "Structured titles" {
                saw_header = true;
            }
            if is_structured_titles_time_line(line) {
                saw_time += 1;
            }
        }
        saw_time > 0 && (saw_header || saw_time >= 2)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut p: Option<Paragraph> = None;
        let re_text = |line: &str| -> bool {
            // ^[A-Z]\d[A-Z]\d\d
            let b = line.as_bytes();
            b.len() >= 6
                && b[0].is_ascii_uppercase()
                && b[1].is_ascii_digit()
                && b[2].is_ascii_uppercase()
                && b[3].is_ascii_digit()
                && b[4].is_ascii_digit()
                && b[5] == b' '
        };
        let re_some_codes = |line: &str| -> bool {
            let b = line.as_bytes();
            b.len() >= 8
                && b[0].is_ascii_digit()
                && b[1].is_ascii_digit()
                && b[2] == b' '
                && b[3].is_ascii_digit()
                && b[4].is_ascii_digit()
                && b[5] == b' '
                && b[6].is_ascii_digit()
                && b[7].is_ascii_digit()
        };

        for line in lines {
            if line.len() >= 6
                && line.as_bytes().get(5) == Some(&b':')
                && is_structured_titles_time_line(line)
            {
                if let Some(prev) = p.take() {
                    subtitle.paragraphs.push(prev);
                }
                let start =
                    parse_structured_time(&line[7..18]).unwrap_or_else(|| TimeCode::new(0.0));
                let end =
                    parse_structured_time(&line[19..30]).unwrap_or_else(|| TimeCode::new(0.0));
                let mut para = Paragraph::new(0, String::new(), start, end);
                if line.trim_end().ends_with(",1") || line.trim_end().ends_with(",2") {
                    para.text = "{\\an8}".to_string();
                }
                p = Some(para);
            } else if let Some(cur) = p.as_mut() {
                if re_text(line) {
                    let code = line[0..5].to_string();
                    let rest = line[5..].trim().to_string();
                    if cur.text.is_empty() {
                        cur.extra = code;
                        cur.text = rest;
                    } else if cur.text == "{\\an8}" {
                        cur.extra = code;
                        cur.text.push_str(&rest);
                    } else {
                        cur.extra.push(':');
                        cur.extra.push_str(&code);
                        cur.text.push('\n');
                        cur.text.push_str(&rest);
                    }
                } else if line.trim().is_empty() || (line.len() < 10 && re_some_codes(line)) {
                    // skip these lines
                } else if !line.trim_end().ends_with(": --:--:--:--,--:--:--:--,-1") {
                    if cur.text.is_empty() {
                        cur.text = line.trim().to_string();
                    } else {
                        cur.text.push('\n');
                        cur.text.push_str(line.trim());
                    }
                }
            }
        }
        if let Some(cur) = p.filter(|cur| !cur.text.is_empty()) {
            subtitle.paragraphs.push(cur);
        }

        structured_fix_italics(subtitle);

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("Structured titles");
        out.push_str(NEWLINE);
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            let vertical_alignment = if p.text.starts_with("{\\an8}") {
                "1".to_string()
            } else {
                let count = normalize_newlines(&p.text)
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .count()
                    .max(1) as i32;
                (12 - count).to_string()
            };
            out.push_str(&format!(
                "{:04} : {},{},{}",
                index + 1,
                encode_structured_time(&p.start_time),
                encode_structured_time(&p.end_time),
                vertical_alignment
            ));
            out.push_str(NEWLINE);
            out.push_str("80 80 80");
            out.push_str(NEWLINE);
            let text_no_ssa = remove_ssa_tags(&p.text, false, false);
            let italic = text_no_ssa
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("<i>")
                && text_no_ssa
                    .trim_end()
                    .to_ascii_lowercase()
                    .ends_with("</i>");
            let (pre, post) = if italic { ("<", ">") } else { ("", "") };
            let plain = strip_html_tags(&p.text);
            let normalized_plain = normalize_newlines(&plain);
            let lines_vec: Vec<&str> = normalized_plain.lines().collect();
            for (i, line) in lines_vec.iter().enumerate() {
                let code = get_position_code(i, &p.extra);
                out.push_str(&format!("{} {}{}{}", code, pre, line.trim(), post));
                out.push_str(NEWLINE);
            }
            out.push_str(NEWLINE);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// UniversalSubtitleFormat (.usf)
// ---------------------------------------------------------------------------

/// Universal Subtitle Format (.usf) - C# `UniversalSubtitleFormat`.
#[derive(Debug, Default)]
pub struct UniversalSubtitleFormat;

impl UniversalSubtitleFormat {
    fn parse_timecode(s: &str) -> Option<TimeCode> {
        // C# splits on ':', '.', ',' and accepts 1..4 parts
        parse_timecode_hms_ms(s)
    }

    fn get_text_from_usf_node(inner: &str) -> String {
        // very small parser for <br/>, <i>,<b>,<u>, text
        let mut out = String::new();
        let mut i = 0usize;
        let bytes = inner.as_bytes();
        while i < bytes.len() {
            if bytes[i] == b'<' {
                if let Some(gt) = inner[i..].find('>') {
                    let tag = &inner[i + 1..i + gt];
                    let tag_lower = tag.trim().trim_end_matches('/').trim().to_ascii_lowercase();
                    let tag_name = tag_lower.strip_prefix("tt:").unwrap_or(&tag_lower);
                    match tag_name {
                        "br" => {
                            out.push('\n');
                        }
                        "i" | "b" | "u" => {
                            // find matching close
                            let close = format!("</{}>", tag_name);
                            let close2 = format!("</tt:{}>", tag_name);
                            let rest = &inner[i + gt + 1..];
                            if let Some(pos) = rest
                                .to_ascii_lowercase()
                                .find(&close)
                                .or_else(|| rest.to_ascii_lowercase().find(&close2))
                            {
                                let inner_text = &rest[..pos];
                                out.push('<');
                                out.push_str(tag_name);
                                out.push('>');
                                out.push_str(&Self::get_text_from_usf_node(inner_text));
                                out.push_str("</");
                                out.push_str(tag_name);
                                out.push('>');
                                // advance past close tag
                                let close_len =
                                    if rest.to_ascii_lowercase()[pos..].starts_with(&close) {
                                        close.len()
                                    } else {
                                        close2.len()
                                    };
                                i = i + gt + 1 + pos + close_len;
                                continue;
                            }
                        }
                        _ if tag_name.starts_with('/') => {}
                        _ => {
                            // unknown tag: keep inner text by just skipping tag
                        }
                    }
                    i = i + gt + 1;
                    continue;
                } else {
                    break;
                }
            } else {
                let ch = inner[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        xml_unescape(&out).trim().to_string()
    }
}

impl SubtitleFormat for UniversalSubtitleFormat {
    fn extension(&self) -> &str {
        "usf"
    }
    fn name(&self) -> &str {
        "Universal Subtitle Format"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("<usfsubtitles") && s.contains("<subtitles")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<usfsubtitles") || !lower.contains("<subtitles") {
            return Ok(());
        }
        // find <subtitle ...> blocks
        let mut pos = 0usize;
        while let Some(rel) = xml[pos..].to_ascii_lowercase().find("<subtitle") {
            let start = pos + rel;
            // ensure it's <subtitle ... not <subtitles
            let after = &xml[start + 9..];
            if after.starts_with('s') || after.starts_with('S') {
                pos = start + 9;
                continue;
            }
            let Some(gt) = xml[start..].find('>') else {
                break;
            };
            let tag = &xml[start..start + gt + 1];
            let start_attr = extract_attr(tag, "start").unwrap_or_default();
            let stop_attr = extract_attr(tag, "stop").unwrap_or_default();
            let close = xml[start..]
                .to_ascii_lowercase()
                .find("</subtitle>")
                .map(|p| start + p);
            let Some(end) = close else {
                pos = start + gt + 1;
                continue;
            };
            let block = &xml[start..end];
            let text_inner = extract_tag_inner(block, "text")
                .or_else(|| extract_tag_inner(block, "tt:text"))
                .unwrap_or_default();
            let text = Self::get_text_from_usf_node(&text_inner);
            if let (Some(st), Some(et)) = (
                Self::parse_timecode(&start_attr),
                Self::parse_timecode(&stop_attr),
            ) {
                subtitle.paragraphs.push(Paragraph::new(0, text, st, et));
            }
            pos = end + "</subtitle>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<USFSubtitles version=\"1.0\">\n");
        out.push_str("<metadata>\n");
        out.push_str("    <title>");
        out.push_str(&xml_escape(&title));
        out.push_str("</title>\n");
        out.push_str("    <author>\n      <name>SubtitleEdit</name>\n      <email>nikse.dk@gmail.com</email>\n      <url>https://www.nikse.dk/</url>\n    </author>\n");
        out.push_str("   <language code=\"eng\">English</language>\n");
        out.push_str(
            "  <date>[DATE]</date>\n    <comment>This is a USF file</comment>\n  </metadata>\n",
        );
        out.push_str("  <styles>\n    <!-- Here we redefine the default style -->\n    <style name=\"Default\">\n      <fontstyle face=\"Arial\" size=\"24\" color=\"#FFFFFF\" back-color=\"#AAAAAA\" />\n      <position alignment=\"BottomCenter\" vertical-margin=\"20%\" relative-to=\"Window\" />\n    </style>\n  </styles>\n\n  <subtitles>\n");
        for p in &subtitle.paragraphs {
            let start = format_hhmmss_ms_dot(&p.start_time);
            let stop = format_hhmmss_ms_dot(&p.end_time);
            out.push_str("    <subtitle start=\"");
            out.push_str(&start);
            out.push_str("\" stop=\"");
            out.push_str(&stop);
            out.push_str("\">\n      <text style=\"Default\">");
            let plain = strip_html_tags(&p.text);
            let mut first = true;
            for line in normalize_newlines(&plain).lines() {
                if !first {
                    out.push_str("<br />");
                }
                first = false;
                out.push_str(&xml_escape(line));
            }
            out.push_str("</text>\n    </subtitle>\n");
        }
        out.push_str("  </subtitles>\n</USFSubtitles>");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Xmp (.xmp) - C# `Xmp`
// ---------------------------------------------------------------------------

/// Adobe XMP subtitles (.xmp) - C# `Xmp`.
#[derive(Debug, Default)]
pub struct Xmp;

fn xmp_parse_frame_rate(input: &str) -> Option<f64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (num, den) = if let Some(rest) = trimmed
        .strip_prefix('f')
        .or_else(|| trimmed.strip_prefix('F'))
    {
        let mut parts = rest.split('s');
        let num: f64 = parts.next()?.parse().ok()?;
        let den: f64 = match parts.next() {
            Some(d) => d.parse().ok()?,
            None => 1.0,
        };
        if parts.next().is_some() || num <= 0.0 || den <= 0.0 {
            return None;
        }
        (num, den)
    } else {
        let fps: f64 = trimmed.parse().ok()?;
        if fps <= 0.0 {
            return None;
        }
        (fps, 1.0)
    };
    Some(num / den)
}

fn xmp_detect_frame_rate(xml: &str) -> Option<f64> {
    let inner = extract_tag_inner_ci(xml, "xmpDM:frameRate");
    if let Some(rate) = inner.as_deref().and_then(xmp_parse_frame_rate) {
        return Some(rate);
    }
    let lower = xml.to_ascii_lowercase();
    for attr in ["xmpDM:videoFrameRate", "xmpDM:frameRate"] {
        let needle = format!("{}=", attr.to_ascii_lowercase());
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find(&needle) {
            let at = pos + rel;
            let rest = &xml[at + needle.len()..];
            let Some(quote) = rest.chars().next() else {
                break;
            };
            if matches!(quote, '"' | '\'')
                && let Some(end) = rest[1..].find(quote)
            {
                let value = &rest[1..1 + end];
                if let Some(rate) = xmp_parse_frame_rate(value) {
                    return Some(rate);
                }
                pos = at + needle.len() + 1 + end + 1;
                continue;
            }
            pos = at + needle.len();
        }
    }
    None
}

fn xmp_marker_field(open_tag: &str, li_block: &str, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(value) =
            extract_attr_ci(open_tag, name).filter(|value| !value.trim().is_empty())
        {
            return Some(value);
        }
    }
    for name in names {
        if let Some(value) = extract_tag_inner_ci(li_block, name) {
            return Some(xml_unescape(&value));
        }
    }
    None
}

impl Xmp {
    fn timecode_to_frames(tc: &TimeCode, frame_rate: f64) -> i64 {
        if frame_rate <= 0.0 {
            return 0;
        }
        ((tc.total_milliseconds() / (1000.0 / frame_rate)).round()) as i64
    }
}

impl SubtitleFormat for Xmp {
    fn extension(&self) -> &str {
        "xmp"
    }
    fn name(&self) -> &str {
        "XMP"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("<x:xmpmeta") && s.contains("xmpdm:")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<x:xmpmeta") {
            return Ok(());
        }
        let frame_rate = xmp_detect_frame_rate(&xml).unwrap_or(DEFAULT_FRAME_RATE);
        if !frame_rate.is_finite() || frame_rate <= 0.0 {
            return Ok(());
        }
        let needle = "xmpdm:starttime";
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find(needle) {
            let at = pos + rel;
            let li_start = match lower[..at].rfind("<rdf:li") {
                Some(v) => v,
                None => {
                    pos = at + needle.len();
                    continue;
                }
            };
            let Some(li_open_rel) = xml[li_start..].find('>') else {
                break;
            };
            let li_open_end = li_start + li_open_rel;
            let open_tag = &xml[li_start..li_open_end + 1];
            let li_end = lower[li_open_end + 1..]
                .find("</rdf:li>")
                .map(|v| li_open_end + 1 + v)
                .unwrap_or(xml.len());
            let li_block = &xml[li_start..li_end];
            let next_pos = lower[li_end..]
                .find('>')
                .map(|v| li_end + v + 1)
                .unwrap_or(xml.len())
                .max(at + needle.len());
            let start_text = xmp_marker_field(open_tag, li_block, &["xmpDM:startTime"]);
            let dur_text = xmp_marker_field(open_tag, li_block, &["xmpDM:duration"]);
            pos = next_pos;
            let (Some(start_text), Some(dur_text)) = (start_text, dur_text) else {
                continue;
            };
            let (Ok(start_value), Ok(dur_value)) = (
                start_text.trim().parse::<f64>(),
                dur_text.trim().parse::<f64>(),
            ) else {
                continue;
            };
            if !start_value.is_finite()
                || !dur_value.is_finite()
                || start_value < 0.0
                || dur_value < 0.0
            {
                continue;
            }
            let text = xmp_marker_field(open_tag, li_block, &["xmpDM:comment", "xmpDM:name"])
                .unwrap_or_default();
            let start_ms = start_value * 1000.0 / frame_rate;
            let end_ms = start_ms + dur_value * 1000.0 / frame_rate;
            if start_ms.is_finite()
                && end_ms.is_finite()
                && start_ms >= 0.0
                && end_ms <= MAX_TOTAL_MS
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(start_ms),
                    TimeCode::new(end_ms),
                ));
            }
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        out.push_str("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n");
        out.push_str("  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n");
        out.push_str(
            "    <rdf:Description xmlns:xmpDM=\"http://ns.adobe.com/xmp/1.0/DynamicMedia/\">\n",
        );
        out.push_str("      <xmpDM:Tracks>\n        <rdf:Bag>\n          <rdf:li rdf:parseType=\"Resource\">\n");
        out.push_str("            <xmpDM:frameRate>f25</xmpDM:frameRate>\n");
        out.push_str("            <xmpDM:markers>\n              <rdf:Seq>\n");
        let frame_rate = 25.0;
        for p in &subtitle.paragraphs {
            let st = Self::timecode_to_frames(&p.start_time, frame_rate);
            let dur = (Self::timecode_to_frames(&p.end_time, frame_rate) - st).max(0);
            let text = xml_escape(&p.text);
            out.push_str("                <rdf:li rdf:parseType=\"Resource\">\n");
            out.push_str(&format!(
                "                  <xmpDM:comment>{text}</xmpDM:comment>\n"
            ));
            out.push_str(&format!(
                "                  <xmpDM:duration>{dur}</xmpDM:duration>\n"
            ));
            out.push_str(&format!(
                "                  <xmpDM:startTime>{st}</xmpDM:startTime>\n"
            ));
            out.push_str("                </rdf:li>\n");
        }
        out.push_str("              </rdf:Seq>\n            </xmpDM:markers>\n          </rdf:li>\n        </rdf:Bag>\n      </xmpDM:Tracks>\n    </rdf:Description>\n  </rdf:RDF>\n</x:xmpmeta>\n");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// XIF (.xif) - C# `Xif`
// ---------------------------------------------------------------------------

/// XIF (.xif) - C# `Xif`.
#[derive(Debug, Default)]
pub struct Xif;

impl Xif {
    fn parse_time(s: &str) -> Option<TimeCode> {
        // C# uses DecodeTimeCodeFrames for hh:mm:ss:ff or similar; also ms forms
        let parts: Vec<&str> = s.trim().split([':', '.', ';']).collect();
        if parts.len() == 4 {
            // could be hh:mm:ss:ff
            let h: i64 = parts[0].parse().ok()?;
            let m: i64 = parts[1].parse().ok()?;
            let sec: i64 = parts[2].parse().ok()?;
            let last: i64 = parts[3].parse().ok()?;
            // Heuristic: if last > 99 treat as ms, else frames
            if parts[3].len() >= 3 {
                return Some(TimeCode::new(
                    ((h * 3600 + m * 60 + sec) as f64) * 1000.0 + last as f64,
                ));
            } else {
                return Some(TimeCode::new(
                    ((h * 3600 + m * 60 + sec) as f64) * 1000.0 + frames_to_ms_default(last),
                ));
            }
        }
        parse_timecode_hms_ms(s)
    }
}

impl SubtitleFormat for Xif {
    fn extension(&self) -> &str {
        "xif"
    }
    fn name(&self) -> &str {
        "XIF"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("<xif") && (s.contains("<subtitle") || s.contains("<bxf"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<xif") {
            return Ok(());
        }
        // try <TimeIn>/<TimeOut> or <start>/<end> or attributes
        let mut pos = 0usize;
        let l = xml.to_ascii_lowercase();
        while let Some(rel) = l[pos..].find("<subtitle") {
            let start = pos + rel;
            let after = &l[start + 9..];
            if after.starts_with('s') {
                pos = start + 9;
                continue;
            }
            let Some(gt) = xml[start..].find('>') else {
                break;
            };
            let tag = &xml[start..start + gt + 1];
            let start_attr = extract_attr(tag, "start")
                .or_else(|| extract_attr(tag, "timeIn"))
                .or_else(|| extract_attr(tag, "TimeIn"));
            let end_attr = extract_attr(tag, "end")
                .or_else(|| extract_attr(tag, "timeOut"))
                .or_else(|| extract_attr(tag, "TimeOut"));
            let close = l[start..].find("</subtitle>").map(|p| start + p);
            let Some(end_idx) = close else {
                pos = start + gt + 1;
                continue;
            };
            let block = &xml[start..end_idx];
            let text = extract_tag_inner(block, "text")
                .or_else(|| extract_tag_inner(block, "Text"))
                .map(|t| Self::clean_text(&t))
                .unwrap_or_else(|| Self::clean_text(&strip_xml_tags(block)));
            let st = start_attr.as_deref().and_then(Self::parse_time);
            let en = end_attr.as_deref().and_then(Self::parse_time);
            if let (Some(st), Some(en)) = (st, en) {
                subtitle.paragraphs.push(Paragraph::new(0, text, st, en));
            }
            pos = end_idx + "</subtitle>".len();
        }
        // fallback: <Caption> elements
        if subtitle.paragraphs.is_empty() {
            let mut pos = 0usize;
            while let Some(rel) = l[pos..].find("<caption") {
                let start = pos + rel;
                let Some(gt) = xml[start..].find('>') else {
                    break;
                };
                let tag = &xml[start..start + gt + 1];
                let st = extract_attr(tag, "TimeIn").or_else(|| extract_attr(tag, "start"));
                let en = extract_attr(tag, "TimeOut").or_else(|| extract_attr(tag, "end"));
                let close = l[start..].find("</caption>").map(|p| start + p);
                let Some(end_idx) = close else {
                    pos = start + gt + 1;
                    continue;
                };
                let block = &xml[start..end_idx];
                let text = extract_tag_inner(block, "Text")
                    .or_else(|| extract_tag_inner(block, "text"))
                    .map(|t| Self::clean_text(&t))
                    .unwrap_or_default();
                if let (Some(st), Some(en)) = (
                    st.as_deref().and_then(Self::parse_time),
                    en.as_deref().and_then(Self::parse_time),
                ) {
                    subtitle.paragraphs.push(Paragraph::new(0, text, st, en));
                }
                pos = end_idx + "</caption>".len();
            }
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        out.push_str("<XIF Version=\"1.0\">\n");
        out.push_str(&format!("  <Title>{}</Title>\n", xml_escape(&title)));
        out.push_str("  <Subtitles>\n");
        for p in &subtitle.paragraphs {
            out.push_str(&format!(
                "    <Subtitle start=\"{}\" end=\"{}\">\n",
                format_hhmmss_ms_dot(&p.start_time),
                format_hhmmss_ms_dot(&p.end_time)
            ));
            out.push_str("      <Text>");
            out.push_str(&xml_escape(&p.text.replace('\n', "<br/>")));
            out.push_str("</Text>\n    </Subtitle>\n");
        }
        out.push_str("  </Subtitles>\n</XIF>\n");
        Ok(out)
    }
}

impl Xif {
    fn clean_text(s: &str) -> String {
        let mut t = s
            .replace("<br/>", "\n")
            .replace("<br />", "\n")
            .replace("<BR/>", "\n");
        t = strip_xml_tags(&t);
        xml_unescape(&t).trim().to_string()
    }
}

// ---------------------------------------------------------------------------
// YouTubeAnnotations (.xml) - C# `YouTubeAnnotations`
// ---------------------------------------------------------------------------

/// YouTube Annotations (.xml) - C# `YouTubeAnnotations`.
#[derive(Debug, Default)]
pub struct YouTubeAnnotations;

impl SubtitleFormat for YouTubeAnnotations {
    fn extension(&self) -> &str {
        "xml"
    }
    fn name(&self) -> &str {
        "YouTube Annotations"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("<document>") && s.contains("<annotations") && s.contains("annotation")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<annotations") {
            return Ok(());
        }
        // <annotation ...><TEXT>..</TEXT><segment><movingRegion><rectRegion t="0:01.0" d="0:03.0"/></movingRegion></segment>
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<annotation") {
            let start = pos + rel;
            let Some(end_rel) = lower[start..].find("</annotation>") else {
                break;
            };
            let end = start + end_rel;
            let block = &xml[start..end];
            let text = extract_tag_inner(block, "TEXT")
                .or_else(|| extract_tag_inner(block, "text"))
                .unwrap_or_default();
            let text = xml_unescape(&strip_xml_tags(&text)).trim().to_string();
            // find rectRegion or anchoring
            let mut st: Option<TimeCode> = None;
            let mut en: Option<TimeCode> = None;
            let b_lower = block.to_ascii_lowercase();
            if let Some(rr) = b_lower.find("<rectregion") {
                let Some(gt) = block[rr..].find('>') else {
                    pos = end + 13;
                    continue;
                };
                let tag = &block[rr..rr + gt + 1];
                let t_attr = extract_attr(tag, "t").unwrap_or_default();
                let d_attr = extract_attr(tag, "d").unwrap_or_default();
                st = parse_youtube_time(&t_attr);
                let dur = parse_youtube_time(&d_attr);
                if let (Some(sv), Some(dv)) = (st, dur) {
                    en = Some(TimeCode::new(
                        sv.total_milliseconds() + dv.total_milliseconds(),
                    ));
                }
            }
            if st.is_none() || en.is_none() {
                // try <segment> <movingRegion> <anchoredRegion t="..." d="..."/>
                if let Some(ar) = b_lower.find("<anchoredregion") {
                    let Some(gt) = block[ar..].find('>') else {
                        pos = end + 13;
                        continue;
                    };
                    let tag = &block[ar..ar + gt + 1];
                    let t_attr = extract_attr(tag, "t").unwrap_or_default();
                    let d_attr = extract_attr(tag, "d").unwrap_or_default();
                    st = parse_youtube_time(&t_attr);
                    let dur = parse_youtube_time(&d_attr);
                    if let (Some(sv), Some(dv)) = (st, dur) {
                        en = Some(TimeCode::new(
                            sv.total_milliseconds() + dv.total_milliseconds(),
                        ));
                    }
                }
            }
            if let Some((st, en)) = st.zip(en).filter(|_| !text.is_empty()) {
                subtitle.paragraphs.push(Paragraph::new(0, text, st, en));
            }
            pos = end + "</annotation>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str("<document>\n  <annotations>\n");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let st = format_youtube_time(p.start_time.total_milliseconds());
            let dur = format_youtube_time(
                (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).max(0.0),
            );
            out.push_str(&format!(
                "    <annotation id=\"annotation_{}\" type=\"text\" style=\"popup\">\n",
                i + 1
            ));
            out.push_str(&format!("      <TEXT>{}</TEXT>\n", xml_escape(&p.text)));
            out.push_str("      <segment>\n        <movingRegion type=\"rect\">\n");
            out.push_str(&format!(
                "          <rectRegion x=\"0\" y=\"0\" w=\"30\" h=\"10\" t=\"{}\" d=\"{}\"/>\n",
                st, dur
            ));
            out.push_str("        </movingRegion>\n      </segment>\n    </annotation>\n");
        }
        out.push_str("  </annotations>\n</document>\n");
        Ok(out)
    }
}

fn parse_youtube_time(s: &str) -> Option<TimeCode> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    // formats like 0:01.0 or 1:23:45.6 or seconds
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() == 3 {
        let h: f64 = parts[0].parse().ok()?;
        let m: f64 = parts[1].parse().ok()?;
        let sec: f64 = parts[2].parse().ok()?;
        return Some(TimeCode::new((h * 3600.0 + m * 60.0 + sec) * 1000.0));
    } else if parts.len() == 2 {
        let m: f64 = parts[0].parse().ok()?;
        let sec: f64 = parts[1].parse().ok()?;
        return Some(TimeCode::new((m * 60.0 + sec) * 1000.0));
    } else if parts.len() == 1 {
        let sec: f64 = parts[0].parse().ok()?;
        return Some(TimeCode::new(sec * 1000.0));
    }
    None
}

fn format_youtube_time(ms: f64) -> String {
    let total = (ms.max(0.0) / 1000.0 * 10.0).round() / 10.0;
    let hours = (total / 3600.0).floor() as i64;
    let rem = total - (hours as f64) * 3600.0;
    let minutes = (rem / 60.0).floor() as i64;
    let seconds = rem - (minutes as f64) * 60.0;
    if hours > 0 {
        format!("{}:{:02}:{:04.1}", hours, minutes, seconds)
    } else {
        format!("{}:{:04.1}", minutes, seconds)
    }
}

// ---------------------------------------------------------------------------
// PListCaption (.caption) - C# `PListCaption`
// ---------------------------------------------------------------------------

/// PList Caption xml (.caption) - C# `PListCaption`.
#[derive(Debug, Default)]
pub struct PListCaption;

fn plist_block_paragraph(block: &str) -> Option<Paragraph> {
    let lower = block.to_ascii_lowercase();
    let mut last_key = String::new();
    let mut start_ms = 0.0f64;
    let mut end_ms = 0.0f64;
    let mut text_lines: Vec<String> = Vec::new();
    let mut i = 0usize;
    while let Some(rel) = block[i..].find('<') {
        let tag_start = i + rel;
        let Some(gt_rel) = block[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + gt_rel;
        let raw = &block[tag_start + 1..tag_end];
        let raw_trim = raw.trim();
        if raw_trim.starts_with('/') || raw_trim.starts_with('?') || raw_trim.starts_with('!') {
            i = tag_end + 1;
            continue;
        }
        let name_len = raw_trim
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(raw_trim.len());
        let name = raw_trim[..name_len].to_ascii_lowercase();
        if raw_trim.ends_with('/')
            || !matches!(name.as_str(), "key" | "real" | "integer" | "string")
        {
            i = tag_end + 1;
            continue;
        }
        let close_pat = format!("</{name}>");
        let Some(close_rel) = lower[tag_end + 1..].find(&close_pat) else {
            i = tag_end + 1;
            continue;
        };
        let inner_start = tag_end + 1;
        let inner_end = inner_start + close_rel;
        let inner = block[inner_start..inner_end].trim();
        match name.as_str() {
            "key" => last_key = inner.to_string(),
            "real" | "integer" => {
                if let Ok(value) = inner.parse::<f64>() {
                    if last_key == "in" || last_key == "start" {
                        start_ms = value * 1000.0;
                    } else if last_key == "out" || last_key == "end" {
                        end_ms = value * 1000.0;
                    }
                }
            }
            "string" if last_key.starts_with("text") => {
                text_lines.push(xml_unescape(inner));
            }
            _ => {}
        }
        i = inner_end + close_pat.len();
    }
    let text = text_lines.join("\n");
    let text = text.trim().to_string();
    if start_ms >= 0.0
        && end_ms > 0.0
        && !text.is_empty()
        && start_ms.is_finite()
        && end_ms.is_finite()
        && end_ms <= MAX_TOTAL_MS
    {
        Some(Paragraph::new(
            0,
            text,
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ))
    } else {
        None
    }
}

impl SubtitleFormat for PListCaption {
    fn extension(&self) -> &str {
        "caption"
    }
    fn name(&self) -> &str {
        "PList Caption xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let lower = join_lines(lines).to_ascii_lowercase();
        lower.contains("<plist")
            && lower.contains("</plist>")
            && lower.contains("<array")
            && lower.contains("<dict")
            && lower.contains("</dict>")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<plist") {
            return Ok(());
        }
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<dict") {
            let start = pos + rel;
            let Some(gt_rel) = lower[start..].find('>') else {
                break;
            };
            let content_start = start + gt_rel + 1;
            if lower[start..content_start].trim_end().ends_with("/>") {
                pos = content_start;
                continue;
            }
            let Some(end_rel) = lower[content_start..].find("</dict>") else {
                break;
            };
            let content_end = content_start + end_rel;
            if let Some(paragraph) = plist_block_paragraph(&xml[content_start..content_end]) {
                subtitle.paragraphs.push(paragraph);
            }
            pos = content_end + "</dict>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        out.push_str("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n");
        out.push_str("<plist version=\"1.0\">\n   <array>\n");
        for p in &subtitle.paragraphs {
            out.push_str("      <dict>\n");
            out.push_str("         <key>in</key>\n");
            out.push_str(&format!(
                "         <real>{}</real>\n",
                p.start_time.total_milliseconds() / 1000.0
            ));
            out.push_str("         <key>out</key>\n");
            out.push_str(&format!(
                "         <real>{}</real>\n",
                p.end_time.total_milliseconds() / 1000.0
            ));
            for (idx, line) in p.text.lines().enumerate() {
                let key = if idx == 0 {
                    "text".to_string()
                } else {
                    format!("text{}", idx + 1)
                };
                out.push_str(&format!("         <key>{key}</key>\n"));
                out.push_str(&format!("         <string>{}</string>\n", xml_escape(line)));
            }
            out.push_str("      </dict>\n");
        }
        out.push_str("   </array>\n</plist>\n");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// ProjectionSubtitleList (.psl) - C# `ProjectionSubtitleList`
// ---------------------------------------------------------------------------

/// Projection Subtitle List (.psl) - C# `ProjectionSubtitleList`.
#[derive(Debug, Default)]
pub struct ProjectionSubtitleList;

impl SubtitleFormat for ProjectionSubtitleList {
    fn extension(&self) -> &str {
        "psl"
    }
    fn name(&self) -> &str {
        "Projection Subtitle List"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        (s.contains("<projection") && s.contains("<subtitle"))
            || (s.contains("<subtitles") && s.contains("projection"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<subtitle") {
            let start = pos + rel;
            let after = &lower[start + 9..];
            if after.starts_with('s') {
                pos = start + 9;
                continue;
            }
            let Some(gt) = xml[start..].find('>') else {
                break;
            };
            let tag = &xml[start..start + gt + 1];
            let st = extract_attr(tag, "in")
                .or_else(|| extract_attr(tag, "start"))
                .or_else(|| extract_attr(tag, "timeIn"));
            let en = extract_attr(tag, "out")
                .or_else(|| extract_attr(tag, "end"))
                .or_else(|| extract_attr(tag, "timeOut"));
            let Some(end_rel) = lower[start..].find("</subtitle>") else {
                pos = start + gt + 1;
                continue;
            };
            let end_idx = start + end_rel;
            let block = &xml[start..end_idx];
            let text = extract_tag_inner(block, "text")
                .or_else(|| extract_tag_inner(block, "Text"))
                .map(|t| {
                    xml_unescape(&strip_xml_tags(
                        &t.replace("<br/>", "\n").replace("<br />", "\n"),
                    ))
                    .trim()
                    .to_string()
                })
                .unwrap_or_else(|| xml_unescape(&strip_xml_tags(block)).trim().to_string());
            if let (Some(st), Some(en)) = (
                st.as_deref().and_then(parse_timecode_hms_ms),
                en.as_deref().and_then(parse_timecode_hms_ms),
            ) {
                subtitle.paragraphs.push(Paragraph::new(0, text, st, en));
            }
            pos = end_idx + "</subtitle>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        out.push_str(&format!(
            "<ProjectionSubtitleList title=\"{}\">\n  <Subtitles>\n",
            xml_escape(&title)
        ));
        for p in &subtitle.paragraphs {
            out.push_str(&format!(
                "    <Subtitle in=\"{}\" out=\"{}\">",
                format_hhmmss_ms_dot(&p.start_time),
                format_hhmmss_ms_dot(&p.end_time)
            ));
            out.push_str(&xml_escape(&p.text.replace('\n', "<br/>")));
            out.push_str("</Subtitle>\n");
        }
        out.push_str("  </Subtitles>\n</ProjectionSubtitleList>\n");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// SubtitleEditorProject (.xml) - C# `SubtitleEditorProject`
// ---------------------------------------------------------------------------

/// Subtitle Editor Project (.xml) - C# `SubtitleEditorProject`.
#[derive(Debug, Default)]
pub struct SubtitleEditorProject;

impl SubtitleFormat for SubtitleEditorProject {
    fn extension(&self) -> &str {
        "xml"
    }
    fn name(&self) -> &str {
        "Subtitle Editor Project"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("<subtitleeditorproject")
            || (s.contains("<subtitleeditor") && s.contains("<subtitles"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<subtitle") {
            let start = pos + rel;
            let after = &lower[start + 9..];
            if after.starts_with('s') || after.starts_with("editor") {
                pos = start + 9;
                continue;
            }
            let Some(gt) = xml[start..].find('>') else {
                break;
            };
            let tag = &xml[start..start + gt + 1];
            let st = extract_attr(tag, "start").or_else(|| extract_attr(tag, "in"));
            let en = extract_attr(tag, "end").or_else(|| extract_attr(tag, "out"));
            let dur = extract_attr(tag, "duration");
            let Some(end_rel) = lower[start..].find("</subtitle>") else {
                pos = start + gt + 1;
                continue;
            };
            let end_idx = start + end_rel;
            let block = &xml[start..end_idx];
            let text = extract_tag_inner(block, "text")
                .or_else(|| extract_tag_inner(block, "Text"))
                .map(|t| {
                    xml_unescape(
                        &t.replace("<br/>", "\n")
                            .replace("<br />", "\n")
                            .replace("<br>", "\n"),
                    )
                })
                .map(|t| strip_xml_tags(&t).trim().to_string())
                .unwrap_or_default();
            let st_tc = st.as_deref().and_then(parse_timecode_hms_ms);
            let en_tc = en.as_deref().and_then(parse_timecode_hms_ms).or_else(|| {
                match (st_tc, dur.as_deref().and_then(parse_timecode_hms_ms)) {
                    (Some(sv), Some(dv)) => Some(TimeCode::new(
                        sv.total_milliseconds() + dv.total_milliseconds(),
                    )),
                    _ => None,
                }
            });
            if let (Some(st_tc), Some(en_tc)) = (st_tc, en_tc) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, st_tc, en_tc));
            }
            pos = end_idx + "</subtitle>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        out.push_str("<SubtitleEditorProject version=\"1.0\">\n  <player uri=\"\" />\n  <waveform uri=\"\" />\n  <styles />\n  <subtitles timing_mode=\"TIME\" edit_mode=\"TIMES\" framerate=\"25\">\n");
        for p in &subtitle.paragraphs {
            let dur_ms =
                (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).max(0.0);
            out.push_str(&format!(
                "    <subtitle start=\"{}\" end=\"{}\" duration=\"{}\">\n",
                format_hhmmss_ms_dot(&p.start_time),
                format_hhmmss_ms_dot(&p.end_time),
                format_hhmmss_ms_dot(&TimeCode::new(dur_ms))
            ));
            out.push_str(&format!("      <text>{}</text>\n", xml_escape(&p.text)));
            out.push_str("    </subtitle>\n");
        }
        out.push_str("  </subtitles>\n  <subtitles-selection />\n</SubtitleEditorProject>\n");
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// TmpegEncAW5 (.xsubtitle) - C# `TmpegEncAW5 : TmpegEncXml`
// ---------------------------------------------------------------------------

/// TMPGEnc AW5 (.xsubtitle) - C# `TmpegEncAW5`.
#[derive(Debug, Default)]
pub struct TmpegEncAW5;

impl TmpegEncAW5 {
    fn layout_xml() -> String {
        // C# uses LayoutReplaceFOUR + different structure; keep a practical equivalent layout.
        // The key differences from TmpegEncXml: different Name/Layout items. We'll reuse the common structure.
        // C# GetLayout() returns a specific AW5 layout. For fidelity we emit a compatible AW5 layout.
        r#"<?xml version="1.0" encoding="UTF-8"?>
<TMPGEncVMESubtitleTextFormat>
    <Layout>
        <LayoutItem>
            <Name>Picture bottom layout</Name>
            <Position>23</Position>
            <HorizontalMargin>1.000</HorizontalMargin>
            <VerticalMargin>5.000</VerticalMargin>
            <BorderWidth>1.500</BorderWidth>
            <BorderHeight>1.500</BorderHeight>
            <FontName>[FontName]</FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <VerticalDirection>0</VerticalDirection>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem>
            <Name>Picture top layout</Name>
            <Position>7</Position>
            <HorizontalMargin>1.000</HorizontalMargin>
            <VerticalMargin>5.000</VerticalMargin>
            <BorderWidth>1.500</BorderWidth>
            <BorderHeight>1.500</BorderHeight>
            <FontName>[FontName]</FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <VerticalDirection>0</VerticalDirection>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
    </Layout>
    <Subtitle>
@
    </Subtitle>
</TMPGEncVMESubtitleTextFormat>
"#
        .to_string()
    }

    fn layout_index_from_text(text: &str) -> i32 {
        let t = text.trim();
        let lower = t.to_ascii_lowercase();
        if lower.starts_with("{\\an7}")
            || lower.starts_with("{\\an8}")
            || lower.starts_with("{\\an9}")
        {
            return 1;
        }
        0
    }

    fn format_time_code(total_ms: f64) -> String {
        let clamped = if total_ms.is_finite() && total_ms >= 0.0 {
            total_ms
        } else {
            0.0
        };
        let total = clamped.round() as i64;
        let ms = total % 1000;
        let total_seconds = total / 1000;
        let seconds = total_seconds % 60;
        let minutes = (total_seconds / 60) % 60;
        let hours = total_seconds / 3600;
        format!("{hours:02}:{minutes:02}:{seconds:02},{ms:03}")
    }
}

impl SubtitleFormat for TmpegEncAW5 {
    fn extension(&self) -> &str {
        "xsubtitle"
    }
    fn name(&self) -> &str {
        "TMPGEnc AW5"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml = join_lines(lines);
        let has_marker = xml.contains("<TMPGEncVMESubtitleTextFormat>")
            || (xml.contains("<SubtitleItem ") && xml.contains("<Subtitle"));
        if !has_marker {
            return false;
        }
        // C# delegates to base IsMine (TryLoadAndDetect). We do a lightweight shape check.
        xml.contains("<SubtitleItem") && xml.contains("starttime")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        // Same as TmpegEncXml load (C# calls LoadTMpeg(..., true))
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        if xml.trim().is_empty() {
            return Ok(());
        }
        let Some(subtitle_start) = xml.find("<Subtitle>") else {
            return Ok(());
        };
        let section = &xml[subtitle_start..];
        let mut pos = 0usize;
        let mut start_fallback = 0.0f64;
        while let Some(rel) = section[pos..].find("<SubtitleItem") {
            let item_start = pos + rel;
            let Some(close_rel) = section[item_start..].find("</SubtitleItem>") else {
                break;
            };
            let item_end = item_start + close_rel + "</SubtitleItem>".len();
            let item = &section[item_start..item_end];
            pos = item_end;

            let text = extract_tag_inner(item, "Text")
                .map(|t| {
                    let t = if let Some(a) = t.find("<![CDATA[") {
                        let rest = &t[a + 9..];
                        if let Some(b) = rest.find("]]>") {
                            rest[..b].to_string()
                        } else {
                            rest.to_string()
                        }
                    } else {
                        xml_unescape(&t)
                    };
                    t.replace("\\n", "\n")
                })
                .unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            let start_attr = extract_attr(item, "starttime");
            let end_attr = extract_attr(item, "endtime");
            let start_ms = start_attr
                .as_deref()
                .and_then(parse_aw5_time_ms)
                .unwrap_or(start_fallback * 1000.0);
            let end_ms = end_attr
                .as_deref()
                .and_then(parse_aw5_time_ms)
                .unwrap_or(start_ms + 3000.0);
            start_fallback = end_ms / 1000.0;
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut items = String::new();
        for p in &subtitle.paragraphs {
            let plain = strip_html_tags(&p.text);
            let normalized = normalize_newlines(&plain).replace('\n', "\\n");
            let layout_index = Self::layout_index_from_text(&p.text);
            let start = Self::format_time_code(p.start_time.total_milliseconds());
            let end = Self::format_time_code(p.end_time.total_milliseconds());
            if normalized.contains("]]>") {
                items.push_str(&format!("        <SubtitleItem layoutindex=\"{layout_index}\" enable=\"1\" starttime=\"{start}\" endtime=\"{end}\">\n            <Text>{}</Text>\n        </SubtitleItem>\n", xml_escape(&normalized)));
            } else {
                items.push_str(&format!("        <SubtitleItem layoutindex=\"{layout_index}\" enable=\"1\" starttime=\"{start}\" endtime=\"{end}\">\n            <Text><![CDATA[{normalized}\\n]]></Text>\n        </SubtitleItem>\n"));
            }
        }
        let layout = Self::layout_xml();
        Ok(layout.replace("@", &items))
    }
}

fn parse_aw5_time_ms(s: &str) -> Option<f64> {
    let t = s.trim();
    // formats like "00:00:01,000" or "0:00:01.00"
    let parts: Vec<&str> = t.split([':', ',', '.']).collect();
    if parts.len() == 4 {
        let h: f64 = parts[0].parse().ok()?;
        let m: f64 = parts[1].parse().ok()?;
        let sec: f64 = parts[2].parse().ok()?;
        let ms: f64 = parts[3].parse().ok()?;
        let ms_val = if parts[3].len() <= 2 { ms * 10.0 } else { ms };
        return Some(((h * 3600.0 + m * 60.0 + sec) * 1000.0) + ms_val);
    }
    parse_timecode_hms_ms(t).map(|tc| tc.total_milliseconds())
}

// ---------------------------------------------------------------------------
// MsOfficeWorkbook (.xml) - C# `MsOfficeWorkbook`
// ---------------------------------------------------------------------------

/// MS Office Workbook SpreadsheetML (.xml) - C# `MsOfficeWorkbook`.
#[derive(Debug, Default)]
pub struct MsOfficeWorkbook;

impl SubtitleFormat for MsOfficeWorkbook {
    fn extension(&self) -> &str {
        "xml"
    }
    fn name(&self) -> &str {
        "MS Office Workbook"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let s = join_lines(lines).to_ascii_lowercase();
        s.contains("urn:schemas-microsoft-com:office:excel")
            && s.contains("<workbook")
            && s.contains("<worksheet")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = join_lines(lines);
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("urn:schemas-microsoft-com:office:excel") {
            return Ok(());
        }
        // parse rows
        let mut pos = 0usize;
        let mut row_index = 0usize;
        while let Some(rel) = lower[pos..].find("<row") {
            let start = pos + rel;
            let Some(end_rel) = lower[start..].find("</row>") else {
                break;
            };
            let end = start + end_rel;
            let row = &xml[start..end];
            row_index += 1;
            // collect cell Data values
            let mut cells: Vec<String> = Vec::new();
            let mut cpos = 0usize;
            let row_lower = row.to_ascii_lowercase();
            while let Some(crel) = row_lower[cpos..].find("<cell") {
                let cstart = cpos + crel;
                let Some(cend_rel) = row_lower[cstart..].find("</cell>") else {
                    break;
                };
                let cend = cstart + cend_rel;
                let cell = &row[cstart..cend];
                // find Data
                let data = extract_tag_inner(cell, "ss:Data")
                    .or_else(|| extract_tag_inner(cell, "Data"))
                    .unwrap_or_default();
                cells.push(xml_unescape(&strip_xml_tags(&data)).trim().to_string());
                cpos = cend + "</cell>".len();
            }
            // header row? skip if contains "Start" "End" "Text"
            if row_index == 1 {
                let joined = cells.join("|").to_ascii_lowercase();
                if joined.contains("start") && joined.contains("end") && joined.contains("text") {
                    pos = end + "</row>".len();
                    continue;
                }
            }
            if cells.len() >= 3 {
                let start_tc =
                    parse_timecode_hms_ms(&cells[0]).or_else(|| parse_hhmmssff(&cells[0]));
                let end_tc = parse_timecode_hms_ms(&cells[1]).or_else(|| parse_hhmmssff(&cells[1]));
                let text = cells[2].clone();
                if let Some((st, en)) = start_tc.zip(end_tc).filter(|_| !text.is_empty()) {
                    let mut p = Paragraph::new(0, text, st, en);
                    if cells.len() >= 10 {
                        p.actor = cells[9].clone();
                    }
                    subtitle.paragraphs.push(p);
                }
            }
            pos = end + "</row>".len();
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str(r##"<?xml version="1.0" encoding="utf-8" ?>
<Workbook xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet" xmlns:html="http://www.w3.org/TR/REC-html40" xmlns="urn:schemas-microsoft-com:office:spreadsheet" xmlns:x="urn:schemas-microsoft-com:office:excel" xmlns:o="urn:schemas-microsoft-com:office:office">
    <DocumentProperties xmlns="urn:schemas-microsoft-com:office:office"><Author>Author</Author>
        <LastAuthor>No Author</LastAuthor>
        <Created>2020-08-05T17:33:25Z</Created>
    </DocumentProperties>
    <Styles>
        <Style ss:ID="s0"><Alignment ss:WrapText="1"></Alignment>
        </Style>
        <Style ss:ID="s00">
            <Font ss:FontName="Calibri" ss:Size="12" ss:Bold="1"></Font>
            <Interior ss:Color="#c0c0c0" ss:Pattern="Solid"></Interior>
            <Alignment ss:Vertical="Center"></Alignment>
            <Borders>
                <Border ss:LineStyle="Continuous" ss:Color="#000000" ss:Weight="0.3" ss:Position="Bottom"></Border>
                <Border ss:LineStyle="Continuous" ss:Color="#000000" ss:Weight="0.3" ss:Position="Right"></Border>
            </Borders>
        </Style>
        <Style ss:ID="s2"><Alignment ss:WrapText="1" ss:Horizontal="Center"></Alignment>
            <Font ss:FontName="Calibri" ss:Size="12"></Font>
        </Style>
    </Styles>
    <Worksheet ss:Name="Sheet1">
        <Table>
            <Column ss:Width="80"></Column>
            <Column ss:Width="80"></Column>
            <Column ss:Width="300"></Column>
            <Column ss:Width="200"></Column>
            <Column ss:Width="200"></Column>
            <Column ss:Width="50"></Column>
            <Column ss:Width="50"></Column>
            <Column ss:Width="50"></Column>
            <Column ss:Width="50"></Column>
            <Column ss:Width="120"></Column>
            <Row ss:Height="30">
                <Cell ss:StyleID="s00"><Data ss:Type="String">Start</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">End</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Text</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Description</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Comment</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Good</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Marked</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Position</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Line Shift</Data>
                </Cell>
                <Cell ss:StyleID="s00"><Data ss:Type="String">Actors</Data>
                </Cell>
            </Row>
"##);
        for p in &subtitle.paragraphs {
            let start = format_time_hhmmssff(p.start_time.total_milliseconds());
            let end = format_time_hhmmssff(p.end_time.total_milliseconds());
            let text = strip_html_tags(&p.text);
            out.push_str("            <Row ss:Height=\"30\">\n");
            for val in [
                start,
                end,
                xml_escape(&text),
                String::new(),
                String::new(),
                "0".to_string(),
                "0".to_string(),
            ] {
                out.push_str(&format!("                <Cell ss:StyleID=\"s0\"><Data ss:Type=\"String\">{}</Data>\n                </Cell>\n", val));
            }
            // Position
            out.push_str("                <Cell ss:StyleID=\"s0\"><Data ss:Type=\"String\">None</Data>\n                </Cell>\n");
            // Line Shift
            out.push_str("                <Cell ss:StyleID=\"s0\"><Data ss:Type=\"String\">None</Data>\n                </Cell>\n");
            // Actors
            out.push_str(&format!("                <Cell ss:StyleID=\"s0\"><Data ss:Type=\"String\">{}</Data>\n                </Cell>\n", xml_escape(&p.actor)));
            out.push_str("            </Row>\n");
        }
        out.push_str("         </Table>\n    </Worksheet>\n</Workbook>");
        Ok(out)
    }
}

fn parse_hhmmssff(s: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = s.trim().split([':', ';', '.']).collect();
    if parts.len() == 4 {
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let sec: i64 = parts[2].parse().ok()?;
        let ff: i64 = parts[3].parse().ok()?;
        let ms = frames_to_ms_default(ff);
        return Some(TimeCode::new(
            ((h * 3600 + m * 60 + sec) as f64) * 1000.0 + ms,
        ));
    }
    None
}

fn format_time_hhmmssff(total_ms: f64) -> String {
    let (h, m, s, f) = ms_to_hhmmssff_default(total_ms);
    format!("{h:02}:{m:02}:{s:02}:{f:02}")
}

// ---------------------------------------------------------------------------
// LambdaCap (.cap) - C# `LambdaCap`
// ---------------------------------------------------------------------------

/// Lambda Cap (.cap) - C# `LambdaCap` (text/tab-delimited variant).
#[derive(Debug, Default)]
pub struct LambdaCap;

impl LambdaCap {
    fn parse_timecode(s: &str) -> Option<TimeCode> {
        // format like 00000000 (hhmmssff?) C# uses EncodeTimeCode/DecodeTimeCode with 8 digits: hhmmssff
        let t = s.trim();
        if t.len() < 8 || !t.chars().take(8).all(|c| c.is_ascii_digit()) {
            return None;
        }
        let hh: i64 = t[0..2].parse().ok()?;
        let mm: i64 = t[2..4].parse().ok()?;
        let ss: i64 = t[4..6].parse().ok()?;
        let ff: i64 = t[6..8].parse().ok()?;
        let ms = frames_to_ms_default(ff);
        Some(TimeCode::new(
            ((hh * 3600 + mm * 60 + ss) as f64) * 1000.0 + ms,
        ))
    }

    fn encode_timecode(tc: &TimeCode) -> String {
        let (h, m, s, f) = ms_to_hhmmssff_default(tc.total_milliseconds());
        format!("{h:02}{m:02}{s:02}{f:02}")
    }

    fn is_time_line(line: &str) -> bool {
        // ^\d+[A-Z]*\s*\t\s*\d{8}/\d{8}\s*\t\s*
        let t = line.trim_start();
        let mut chars = t.chars().peekable();
        let mut saw_digit = false;
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() {
                saw_digit = true;
                chars.next();
            } else {
                break;
            }
        }
        if !saw_digit {
            return false;
        }
        while let Some(&c) = chars.peek() {
            if c.is_ascii_uppercase() {
                chars.next();
            } else {
                break;
            }
        }
        // skip spaces/tabs
        let rest: String = chars.collect();
        let rest = rest.trim_start_matches([' ', '\t']);
        // expect dddddddd/dddddddd
        if rest.len() < 17 {
            return false;
        }
        let b = rest.as_bytes();
        if !b[0..8].iter().all(|c| c.is_ascii_digit()) {
            return false;
        }
        if b[8] != b'/' {
            return false;
        }
        if !b[9..17].iter().all(|c| c.is_ascii_digit()) {
            return false;
        }
        true
    }
}

impl SubtitleFormat for LambdaCap {
    fn extension(&self) -> &str {
        "cap"
    }
    fn name(&self) -> &str {
        "Lambda Cap"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines(lines);
        if all.starts_with("{\\rtf1") {
            return false;
        }
        let mut matches = 0usize;
        for line in lines {
            if Self::is_time_line(line) {
                matches += 1;
                if matches >= 1 {
                    return true;
                }
            }
        }
        // header hint
        let lower = all.to_ascii_lowercase();
        if lower.contains("lambda字幕") && matches == 0 {
            return false;
        }
        matches > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut current_text: Vec<String> = Vec::new();
        let mut current_start: Option<TimeCode> = None;
        let mut current_end: Option<TimeCode> = None;

        let flush = |subtitle: &mut Subtitle,
                     current_text: &mut Vec<String>,
                     current_start: &mut Option<TimeCode>,
                     current_end: &mut Option<TimeCode>| {
            if let (Some(st), Some(en)) = (*current_start, *current_end) {
                let text = current_text.join("\n");
                let text = text.trim().to_string();
                if !text.is_empty() {
                    subtitle.paragraphs.push(Paragraph::new(0, text, st, en));
                }
            }
            current_text.clear();
            *current_start = None;
            *current_end = None;
        };

        for line in lines {
            if Self::is_time_line(line) {
                flush(
                    subtitle,
                    &mut current_text,
                    &mut current_start,
                    &mut current_end,
                );
                // parse: number \t start/end \t text \t codes...
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 2 {
                    let time_part = parts[1].trim();
                    if let Some((a, b)) = time_part.split_once('/') {
                        current_start = Self::parse_timecode(a);
                        current_end = Self::parse_timecode(b);
                    }
                }
                if parts.len() >= 3 {
                    let text = parts[2].trim().to_string();
                    if !text.is_empty() {
                        current_text.push(text);
                    }
                }
                // continuation lines follow; extra layout codes in parts[3..] are ignored for text
            } else if current_start.is_some() {
                // continuation line: indented with tabs
                let t = line.trim_start_matches('\t').trim_end().to_string();
                if !t.is_empty() {
                    // skip lines that are only layout codes
                    if t.starts_with('＠') || t.starts_with('@') {
                        // ignore layout-only continuation
                    } else {
                        current_text.push(t.trim_start().to_string());
                    }
                }
            }
        }
        flush(
            subtitle,
            &mut current_text,
            &mut current_start,
            &mut current_end,
        );
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        let header = "Lambda字幕V4\tDF0+1\tSCENE\"和文標準\"";
        sb.push_str(header);
        sb.push_str(NEWLINE);
        sb.push_str(NEWLINE);
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let text = p.text.replace('\n', "\t\t\t\t");
            sb.push_str(&format!(
                "{}\t{}/{}\t{}",
                i + 1,
                Self::encode_timecode(&p.start_time),
                Self::encode_timecode(&p.end_time),
                text
            ));
            sb.push_str(NEWLINE);
        }
        Ok(sb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.replace("\r\n", "\n")
            .lines()
            .map(|l| l.to_string())
            .collect()
    }

    #[test]
    fn utx_detect_parse_roundtrip() {
        let fmt = Utx;
        let text = "Hello\n#0:00:01.00,0:00:02.00\n\nWorld\n#0:00:03.00,0:00:04.00";
        let ls = lines(text);
        assert!(fmt.is_mine(&ls, "a.utx"));
        assert!(!fmt.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nhi"), "a.srt"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.utx").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.utx").unwrap();
        assert_eq!(sub2.paragraphs.len(), 2);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("#bad"), "a.utx")
            .unwrap();
        assert_eq!(sub3.paragraphs.len(), 0);
    }

    #[test]
    fn utx_frames_detect_parse_roundtrip() {
        let fmt = UtxFrames;
        let text = "Hello\n#24,48\n\nWorld\n#72,96";
        let ls = lines(text);
        assert!(fmt.is_mine(&ls, "a.utx"));
        assert!(!fmt.is_mine(&lines("#0:00:01.00,0:00:02.00"), "a.utx"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.utx").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.utx").unwrap();
        assert_eq!(sub2.paragraphs[0].text, "Hello");
        // edge: empty input
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines(""), "a.utx").unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn vid_icelandic_detect_and_load() {
        let fmt = VidIcelandic;
        let sample = "#S00000000020000\nB0000010000Hello there\n#S00000005020000\nB0000010000World";
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.vid"));
        assert!(!fmt.is_mine(&lines("random"), "a.txt"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.vid").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert!(sub.paragraphs[0].text.contains("Hello"));
        // write refused
        assert!(fmt.to_text(&sub, "".to_string()).is_err());
        // malformed
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines("#X"), "a.vid").unwrap();
        assert!(sub2.paragraphs.is_empty());
    }

    #[test]
    fn tmpeg_enc_text_detect_parse_roundtrip() {
        let fmt = TmpegEncText;
        let sample = "[LayoutData]\n\"x\",4\n[ItemData]\n1,1,\"00:01:57,269\",\"00:01:59,169\",0,\"Hello world\"\n2,1,\"00:02:00,000\",\"00:02:01,000\",0,\"Line2\"";
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.subtitle"));
        assert!(!fmt.is_mine(&lines("nope"), "a.txt"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.subtitle").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.subtitle")
            .unwrap();
        assert_eq!(sub2.paragraphs.len(), 2);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("[ItemData]\nbad"), "a.subtitle")
            .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn tmpeg_enc_aw5_detect_parse_roundtrip() {
        let fmt = TmpegEncAW5;
        let sample = r#"<?xml version="1.0"?><TMPGEncVMESubtitleTextFormat><Layout></Layout><Subtitle>
<SubtitleItem layoutindex="0" enable="1" starttime="00:00:01,000" endtime="00:00:02,000"><Text><![CDATA[Hello]]></Text></SubtitleItem>
</Subtitle></TMPGEncVMESubtitleTextFormat>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xsubtitle"));
        assert!(!fmt.is_mine(&lines("<root/>"), "a.xml"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xsubtitle").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xsubtitle")
            .unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(
            &mut sub3,
            &lines("<TMPGEncVMESubtitleTextFormat><Subtitle>"),
            "a.xsubtitle",
        )
        .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn structured_titles_detect_parse_roundtrip() {
        let fmt = StructuredTitles;
        let sample = "Structured titles\n0001 : 01:07:25:08,01:07:29:00,10\n80 80 80\nC1Y00 Some text here.\n";
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.txt"));
        assert!(!fmt.is_mine(&lines("hello"), "a.txt"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.txt").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert!(sub.paragraphs[0].text.contains("Some text"));
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("Structured titles"));
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.txt").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // edge: top alignment
        let sample2 = "Structured titles\n0001 : 00:00:01:00,00:00:02:00,1\n80 80 80\nC1Y00 Top\n";
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines(sample2), "a.txt")
            .unwrap();
        assert!(sub3.paragraphs[0].text.starts_with("{\\an8}"));
    }

    #[test]
    fn universal_subtitle_format_detect_parse_roundtrip() {
        let fmt = UniversalSubtitleFormat;
        let sample = r#"<?xml version="1.0" encoding="utf-8" ?><USFSubtitles version="1.0"><metadata></metadata><styles></styles><subtitles><subtitle start="00:00:01.000" stop="00:00:02.000"><text style="Default">Hello</text></subtitle></subtitles></USFSubtitles>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.usf"));
        assert!(!fmt.is_mine(&lines("<html></html>"), "a.usf"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.usf").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "t".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.usf").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("<USFSubtitles><subtitles>"), "a.usf")
            .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn xmp_detect_parse_roundtrip() {
        let fmt = Xmp;
        let sample = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:xmpDM="http://ns.adobe.com/xmp/1.0/DynamicMedia/" xmpDM:videoFrameRate="25"><xmpDM:Tracks><rdf:Bag><rdf:li><rdf:Description><xmpDM:markers><rdf:Seq><rdf:li xmpDM:startTime="25" xmpDM:duration="25" xmpDM:name="Hello" /></rdf:Seq></xmpDM:markers></rdf:Description></rdf:li></rdf:Bag></xmpDM:Tracks></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xmp"));
        assert!(!fmt.is_mine(&lines("<nope/>"), "a.xmp"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xmp").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xmp").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(
            &mut sub3,
            &lines("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>"),
            "a.xmp",
        )
        .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn xif_detect_parse_roundtrip() {
        let fmt = Xif;
        let sample = r#"<?xml version="1.0"?><XIF><Subtitles><Subtitle start="00:00:01.000" end="00:00:02.000"><Text>Hello</Text></Subtitle></Subtitles></XIF>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xif"));
        assert!(!fmt.is_mine(&lines("<root/>"), "a.xif"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xif").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "t".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xif").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // edge: empty
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("<XIF></XIF>"), "a.xif")
            .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn youtube_annotations_detect_parse_roundtrip() {
        let fmt = YouTubeAnnotations;
        let sample = r#"<?xml version="1.0"?><document><annotations><annotation id="a1" type="text"><TEXT>Hello</TEXT><segment><movingRegion type="rect"><rectRegion x="0" y="0" w="1" h="1" t="0:01.0" d="0:02.0"/></movingRegion></segment></annotation></annotations></document>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xml"));
        assert!(!fmt.is_mine(&lines("<html/>"), "a.xml"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xml").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("<annotations>"));
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xml").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(
            &mut sub3,
            &lines("<document><annotations></annotations></document>"),
            "a.xml",
        )
        .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn plist_caption_detect_parse_roundtrip() {
        let fmt = PListCaption;
        let sample = r#"<?xml version="1.0"?><plist version="1.0"><array><dict><key>in</key><real>1.0</real><key>out</key><real>2.0</real><key>text</key><string>Hello</string></dict></array></plist>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.caption"));
        assert!(!fmt.is_mine(&lines("<plist></plist>"), "a.caption"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.caption").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.caption")
            .unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // edge: multiple text lines via text2
        let sample2 = r#"<plist><array><dict><key>in</key><real>1.0</real><key>out</key><real>3.0</real><key>text</key><string>Yo</string><key>text2</key><string>there</string></dict></array></plist>"#;
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines(sample2), "a.caption")
            .unwrap();
        assert_eq!(sub3.paragraphs.len(), 1);
        assert_eq!(sub3.paragraphs[0].text, "Yo\nthere");
        assert!((sub3.paragraphs[0].end_time.total_milliseconds() - 3000.0).abs() < 50.0);
    }

    #[test]
    fn projection_subtitle_list_detect_parse_roundtrip() {
        let fmt = ProjectionSubtitleList;
        let sample = r#"<ProjectionSubtitleList><Subtitles><Subtitle in="00:00:01.000" out="00:00:02.000">Hello</Subtitle></Subtitles></ProjectionSubtitleList>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.psl"));
        assert!(!fmt.is_mine(&lines("<x/>"), "a.psl"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.psl").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        let out = fmt.to_text(&sub, "t".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.psl").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(
            &mut sub3,
            &lines("<ProjectionSubtitleList></ProjectionSubtitleList>"),
            "a.psl",
        )
        .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn subtitle_editor_project_detect_parse_roundtrip() {
        let fmt = SubtitleEditorProject;
        let sample = r#"<SubtitleEditorProject version="1.0"><subtitles><subtitle start="00:00:01.000" end="00:00:02.000"><text>Hello</text></subtitle></subtitles></SubtitleEditorProject>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xml"));
        assert!(!fmt.is_mine(&lines("<x/>"), "a.xml"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xml").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xml").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // edge: empty
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(
            &mut sub3,
            &lines("<SubtitleEditorProject></SubtitleEditorProject>"),
            "a.xml",
        )
        .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn lambda_cap_detect_parse_roundtrip() {
        let fmt = LambdaCap;
        let sample = "Lambda字幕V4\tDF0+1\tSCENE\"和文標準\"\n\n1\t00000100/00000200\tHello\n2\t00000300/00000400\tWorld\n";
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.cap"));
        assert!(!fmt.is_mine(&lines("just text"), "a.cap"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.cap").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.cap").unwrap();
        assert_eq!(sub2.paragraphs.len(), 2);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("nope"), "a.cap")
            .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }

    #[test]
    fn ms_office_workbook_detect_parse_roundtrip() {
        let fmt = MsOfficeWorkbook;
        let sample = r#"<?xml version="1.0"?>
<Workbook xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet" xmlns="urn:schemas-microsoft-com:office:spreadsheet" xmlns:x="urn:schemas-microsoft-com:office:excel">
  <Worksheet ss:Name="Sheet1"><Table>
    <Row><Cell><Data ss:Type="String">Start</Data></Cell><Cell><Data ss:Type="String">End</Data></Cell><Cell><Data ss:Type="String">Text</Data></Cell></Row>
    <Row><Cell><Data ss:Type="String">00:00:01:00</Data></Cell><Cell><Data ss:Type="String">00:00:02:00</Data></Cell><Cell><Data ss:Type="String">Hello</Data></Cell></Row>
  </Table></Worksheet></Workbook>"#;
        let ls = lines(sample);
        assert!(fmt.is_mine(&ls, "a.xml"));
        assert!(!fmt.is_mine(&lines("<Workbook></Workbook>"), "a.xml"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &ls, "a.xml").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &lines(&out), "a.xml").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        // malformed
        let mut sub3 = Subtitle::empty();
        fmt.load_subtitle(&mut sub3, &lines("not xml"), "a.xml")
            .unwrap();
        assert!(sub3.paragraphs.is_empty());
    }
}
