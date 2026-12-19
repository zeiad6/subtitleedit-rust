//! Miscellaneous subtitle formats (Wave 12, pack 2): AQTitle, BDN Xml,
//! Bilibili json, Caraoke Xml.
//!
//! C# references:
//! - `SubtitleEdit/src/libse/SubtitleFormats/AQTitle.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/BdnXml.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/Bilibili.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/CaraokeXml.cs`
//!
//! # Documented differences / limits
//!
//! - `AQTitle` uses the C# default frame-rate clock (`23.976` nominal, so the
//!   whole-number time-code rate is 24 fps, matching `SubtitleFormat
//!   .GetTimeCodeFrameRate`). The Rust port has no global configuration object;
//!   the same 24 fps grid is used explicitly.
//! - `AQTitle` writer removes SSA tags and keeps line breaks. C# also calls
//!   `Utilities.AutoBreakLine` when a cue has more than two lines; that
//!   convenience reflow is not ported (the text content is preserved).
//! - `BDN Xml` reads the real Blu-ray `<BDN>...<Events><Event ...>` documents
//!   that the C# loader accepts (including `InTC`/`OutTC`, `Forced`, and
//!   `Graphic` text/position, plus drop-frame and 23.976/59.94 SMPTE scaling).
//!   C# `ToText` writes a different, simplified `<Subtitle><Paragraph>` schema
//!   which C# `LoadSubtitle` does not read back; the Rust port keeps that
//!   writer output for fidelity and additionally accepts that same schema on
//!   load so round-tripping is possible (deliberate deviation, documented).
//! - `BDN Xml` parsing is dependency-free (no XML crate). It handles the
//!   attribute/text shapes used by C# and common BDN files; it does not
//!   implement full XML (DTD, entities beyond the standard five / numeric refs,
//!   or namespaces beyond literal name matching).
//! - `Bilibili` JSON is parsed/written with a small dependency-free scanner for
//!   the `body` array shape (`from`, `to`, `content`, seconds). C# uses
//!   `SeJsonParser`/`Json.EncodeJsonText`; the port accepts the same JSON
//!   escapes and the same fields but is intentionally limited to this shape.
//! - `Caraoke Xml` is parsed with a small dependency-free XML attribute/text
//!   scanner. C# uses `XmlDocument`; the port matches the supported
//!   `<caraoke><paragraph><item tc1 tc2 ...>` structure and rejects malformed
//!   documents with `FormatError` instead of panicking.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{DEFAULT_FRAME_RATE, decode_html_entities, remove_ssa_tags};
use crate::{FormatError, SubtitleFormat};

const MAX_TOTAL_MS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

// ---------------------------------------------------------------------------
// AQTitle
// ---------------------------------------------------------------------------

/// The C# default-frame time-code rate used by AQTitle (23.976 nominal -> 24).
const AQ_TIME_CODE_RATE: f64 = 24.0;

/// AQTitle (`.aqt`) frame-based subtitle format.
#[derive(Debug)]
pub struct AQTitle;

impl AQTitle {
    fn frames_to_milliseconds(frames: i64) -> f64 {
        (frames as f64 * (TimeCode::BASE_UNIT / AQ_TIME_CODE_RATE)).round()
    }

    fn milliseconds_to_frames(milliseconds: f64) -> i64 {
        (milliseconds / (TimeCode::BASE_UNIT / AQ_TIME_CODE_RATE)).round() as i64
    }

    fn parse_frame(text: &str) -> Option<i64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        // C# uses int.Parse; accept optional leading sign for robustness.
        let value: i64 = trimmed.parse().ok()?;
        if value < 0 {
            return None;
        }
        let ms = Self::frames_to_milliseconds(value);
        if !ms.is_finite() || !(0.0..=MAX_TOTAL_MS).contains(&ms) {
            return None;
        }
        Some(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AqExpecting {
    TimeStart,
    Text,
    TimeEndOrText,
}

impl SubtitleFormat for AQTitle {
    fn extension(&self) -> &str {
        "aqt"
    }

    fn name(&self) -> &str {
        "AQTitle"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut saw_marker = false;
        let mut saw_time = false;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("-->>") {
                saw_marker = true;
                let value = rest.trim();
                if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
                    saw_time = true;
                }
            } else if saw_marker {
                // normal text line after a marker is fine
            }
        }
        saw_marker && saw_time
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut paragraph: Option<Paragraph> = None;
        let mut expecting = AqExpecting::TimeStart;
        let mut errors: usize = 0;

        for line in lines {
            if let Some(rest) = line.strip_prefix("-->> ") {
                let time_part = rest.trim();
                if !time_part.is_empty() {
                    match Self::parse_frame(time_part) {
                        Some(frames) => {
                            let tc = TimeCode::new(Self::frames_to_milliseconds(frames));
                            match expecting {
                                AqExpecting::TimeStart => {
                                    paragraph = Some(Paragraph::new(
                                        0,
                                        String::new(),
                                        tc,
                                        TimeCode::new(0.0),
                                    ));
                                    expecting = AqExpecting::Text;
                                }
                                AqExpecting::TimeEndOrText => {
                                    if let Some(mut p) = paragraph.take() {
                                        p.end_time = tc;
                                        subtitle.paragraphs.push(p);
                                    }
                                    paragraph = None;
                                    expecting = AqExpecting::TimeStart;
                                }
                                AqExpecting::Text => {
                                    // Unexpected time while waiting for text; treat as start.
                                    paragraph = Some(Paragraph::new(
                                        0,
                                        String::new(),
                                        tc,
                                        TimeCode::new(0.0),
                                    ));
                                    expecting = AqExpecting::Text;
                                }
                            }
                        }
                        None => {
                            errors += 1;
                            paragraph = None;
                            expecting = AqExpecting::TimeStart;
                        }
                    }
                }
            } else {
                match expecting {
                    AqExpecting::Text | AqExpecting::TimeEndOrText => {
                        if !line.is_empty() {
                            let text = line.replace('|', "\n");
                            if let Some(p) = paragraph.as_mut() {
                                if p.text.is_empty() {
                                    p.text = text.trim().to_string();
                                } else {
                                    p.text.push('\n');
                                    p.text.push_str(&text);
                                }
                                if p.text.chars().count() > 2000 {
                                    return Err(FormatError::LoadFailed(
                                        "AQTitle paragraph text exceeded 2000 characters"
                                            .to_string(),
                                    ));
                                }
                            }
                        }
                        expecting = AqExpecting::TimeEndOrText;
                    }
                    AqExpecting::TimeStart => {
                        if !line.trim().is_empty() {
                            let ms = paragraph
                                .as_ref()
                                .map(|p| p.end_time.total_milliseconds())
                                .unwrap_or(0.0);
                            paragraph = Some(Paragraph::new(
                                0,
                                line.trim().to_string(),
                                TimeCode::new(ms),
                                TimeCode::new(0.0),
                            ));
                            expecting = AqExpecting::TimeEndOrText;
                        }
                    }
                }
            }
        }

        // C# drops an unfinished paragraph (no end marker seen) silently.
        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no AQTitle cues were parsed ({errors} malformed time markers)"
            )));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                // The format string ends with an extra newline; keep paragraphs separated.
            }
            let mut text = remove_ssa_tags(&p.text, false, false);
            // Normalize line endings.
            text = text.replace("\r\n", "\n").replace('\r', "\n");
            let line_count = if text.is_empty() {
                0
            } else {
                text.chars().filter(|c| *c == '\n').count() + 1
            };
            if line_count > 2 {
                // C# calls Utilities.AutoBreakLine here; keep content (deviation documented).
            } else if line_count == 1 {
                text.push('\n');
            }
            let start = Self::milliseconds_to_frames(p.start_time.total_milliseconds());
            let end = Self::milliseconds_to_frames(p.end_time.total_milliseconds());
            output.push_str("-->> ");
            output.push_str(&start.to_string());
            output.push('\n');
            output.push_str(&text);
            output.push('\n');
            output.push_str("-->> ");
            output.push_str(&end.to_string());
            output.push_str("\n\n");
        }
        Ok(output.trim_end().to_string())
    }
}

// ---------------------------------------------------------------------------
// BDN Xml
// ---------------------------------------------------------------------------

/// BDN XML (`.xml`) - Blu-ray Disc Native subtitle format.
#[derive(Debug)]
pub struct BdnXml;

impl BdnXml {
    fn is_bdn_document(text: &str) -> bool {
        text.contains("<BDN") && (text.contains("<Events") || text.contains("<Event"))
    }

    fn is_subtitle_document(text: &str) -> bool {
        let lower = text.to_ascii_lowercase();
        lower.contains("<subtitle") && lower.contains("<paragraph")
    }

    fn parse_time_code_frames(value: &str) -> Option<f64> {
        // C# DecodeTimeCodeFrames handles HH:MM:SS:FF / HH;MM;SS;FF
        let parts: Vec<&str> = value.trim().split([':', ';', '.']).collect();
        if parts.len() != 4 {
            return None;
        }
        let h: f64 = parts[0].trim().parse().ok()?;
        let m: f64 = parts[1].trim().parse().ok()?;
        let s: f64 = parts[2].trim().parse().ok()?;
        let frames: f64 = parts[3].trim().parse().ok()?;
        if !h.is_finite() || !m.is_finite() || !s.is_finite() || !frames.is_finite() {
            return None;
        }
        if h < 0.0 || m < 0.0 || s < 0.0 || frames < 0.0 {
            return None;
        }
        // C# DecodeTimeCodeFrames: milliseconds = (hh*3600 + mm*60 + ss)*1000 + FramesToMillisecondsMax999(frames)
        // FramesToMillisecondsMax999 uses default frame rate (23.976 -> 24 timecode rate) and caps at 999.
        let base_ms = ((h * 3600.0) + (m * 60.0) + s) * 1000.0;
        let frame_ms = frames_to_milliseconds_max_999(frames, DEFAULT_FRAME_RATE);
        let total = base_ms + frame_ms;
        if total.is_finite() && (0.0..=MAX_TOTAL_MS).contains(&total) {
            Some(total)
        } else {
            None
        }
    }

    fn decode_drop_frame_time_code(value: &str, nominal_fps: i32) -> Option<f64> {
        let parts: Vec<&str> = value.trim().split([':', ';', '.']).collect();
        if parts.len() != 4 {
            return None;
        }
        let hours: i64 = parts[0].trim().parse().ok()?;
        let minutes: i64 = parts[1].trim().parse().ok()?;
        let seconds: i64 = parts[2].trim().parse().ok()?;
        let frames: i64 = parts[3].trim().parse().ok()?;
        if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
            return None;
        }
        let nominal = i64::from(nominal_fps);
        let dropped_per_minute = nominal / 15;
        let total_minutes = hours * 60 + minutes;
        let frame_number = (hours * 3600 + minutes * 60 + seconds) * nominal + frames
            - dropped_per_minute * (total_minutes - total_minutes / 10);
        let ms = frame_number as f64 * 1001.0 / nominal_fps as f64;
        if ms.is_finite() && (0.0..=MAX_TOTAL_MS).contains(&ms) {
            Some(ms)
        } else {
            None
        }
    }

    fn parse_bdn_time(value: &str, drop_frame_base: i32) -> Option<f64> {
        if drop_frame_base > 0 {
            Self::decode_drop_frame_time_code(value, drop_frame_base)
        } else {
            Self::parse_time_code_frames(value)
        }
    }

    fn parse_frame_rate_and_drop_frame(text: &str) -> (Option<f64>, i32) {
        // Look for <Format ... FrameRate="..." DropFrame="..." ...>
        let mut search_from = 0;
        while let Some(pos) = text[search_from..].find("<Format") {
            let start = search_from + pos;
            let Some(end_rel) = text[start..].find('>') else {
                break;
            };
            let end = start + end_rel;
            let tag = &text[start..=end];
            // ensure it's the Description/Format kind of tag (has FrameRate or VideoFormat)
            if let Some(fr) = xml_attr(tag, "FrameRate")
                && let Ok(fr_val) = fr.trim().parse::<f64>()
            {
                let mut drop_base = 0i32;
                let nominal = fr_val.round() as i32;
                let convert_to_smpte = (fr_val.fract()).abs() > f64::EPSILON;
                if convert_to_smpte
                    && (nominal == 30 || nominal == 60)
                    && let Some(df) = xml_attr(tag, "DropFrame")
                    && df.trim().eq_ignore_ascii_case("true")
                {
                    drop_base = nominal;
                }
                return (Some(fr_val), drop_base);
            }
            search_from = end + 1;
        }
        (None, 0)
    }

    fn load_bdn(subtitle: &mut Subtitle, text: &str) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        if !Self::is_bdn_document(text) {
            return Err(FormatError::LoadFailed(
                "not a BDN XML document".to_string(),
            ));
        }

        let (frame_rate, drop_frame_base) = Self::parse_frame_rate_and_drop_frame(text);
        let convert_to_smpte = frame_rate
            .map(|fr| (fr.fract()).abs() > f64::EPSILON)
            .unwrap_or(false);

        let mut errors: usize = 0;
        let mut search = 0;
        while let Some(pos) = text[search..].find("<Event") {
            let start = search + pos;
            let Some(end_rel) = text[start..].find("</Event>") else {
                // try self-closing
                if let Some(self_end) = text[start..].find("/>") {
                    search = start + self_end + 2;
                    errors += 1;
                    continue;
                }
                break;
            };
            let end = start + end_rel + "</Event>".len();
            let block = &text[start..end];

            let start_tc = xml_attr(block, "InTC").or_else(|| xml_attr(block, "InTc"));
            let end_tc = xml_attr(block, "OutTC").or_else(|| xml_attr(block, "OutTc"));
            let (Some(start_tc), Some(end_tc)) = (start_tc, end_tc) else {
                errors += 1;
                search = end;
                continue;
            };

            let start_ms = Self::parse_bdn_time(&start_tc, drop_frame_base);
            let end_ms = Self::parse_bdn_time(&end_tc, drop_frame_base);
            let (Some(start_ms), Some(end_ms)) = (start_ms, end_ms) else {
                errors += 1;
                search = end;
                continue;
            };

            let mut text_builder = String::new();
            let mut position = String::new();
            let mut g_search = 0;
            while let Some(gpos) = block[g_search..].find("<Graphic") {
                let gstart = g_search + gpos;
                let Some(gend_rel) = block[gstart..].find("</Graphic>") else {
                    break;
                };
                let gend = gstart + gend_rel + "</Graphic>".len();
                let gblock = &block[gstart..gend];
                let gtag_end = gblock.find('>').unwrap_or(gblock.len().saturating_sub(1));
                let gtag = &gblock[..=gtag_end];
                if let (Some(x), Some(y)) = (xml_attr(gtag, "X"), xml_attr(gtag, "Y"))
                    && !x.is_empty()
                    && !y.is_empty()
                {
                    position = format!("{},{}", x, y);
                }
                let inner_start = gtag_end + 1;
                let inner_end = gblock.len().saturating_sub("</Graphic>".len());
                if inner_end >= inner_start {
                    let inner = &gblock[inner_start..inner_end];
                    let decoded = decode_xml_text(inner);
                    if !text_builder.is_empty() {
                        text_builder.push('\n');
                    }
                    text_builder.push_str(&decoded);
                }
                g_search = gend;
            }

            let mut p = Paragraph::new(
                0,
                text_builder.trim().to_string(),
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            );
            if let Some(forced) = xml_attr(block, "Forced")
                && forced.trim().eq_ignore_ascii_case("true")
            {
                p.forced = true;
            }
            if !position.is_empty() {
                p.extra = position;
            }
            subtitle.paragraphs.push(p);
            search = end;
        }

        if convert_to_smpte && drop_frame_base == 0 {
            for p in &mut subtitle.paragraphs {
                p.start_time = TimeCode::new(p.start_time.total_milliseconds() * 1.001);
                p.end_time = TimeCode::new(p.end_time.total_milliseconds() * 1.001);
            }
        }

        // Keep the source XML around for metadata (C# stores raw XML in Header).
        subtitle.header = text.to_string();

        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no BDN events were parsed ({errors} malformed events)"
            )));
        }

        Ok(())
    }

    fn load_subtitle_schema(subtitle: &mut Subtitle, text: &str) -> Result<(), FormatError> {
        // Accept the simplified <Subtitle><Paragraph> schema that C# ToText writes.
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let lower = text.to_ascii_lowercase();
        if !lower.contains("<subtitle") || !lower.contains("<paragraph") {
            return Err(FormatError::LoadFailed(
                "not a BDN subtitle schema document".to_string(),
            ));
        }
        let mut errors: usize = 0;
        let mut search = 0;
        while let Some(pos) = lower[search..].find("<paragraph") {
            let start = search + pos;
            let Some(end_rel) = lower[start..].find("</paragraph>") else {
                break;
            };
            let end = start + end_rel + "</paragraph>".len();
            let block = &text[start..end];
            let block_lower = &lower[start..end];

            let start_ms = xml_element_text(block, block_lower, "StartMilliseconds")
                .or_else(|| xml_element_text(block, block_lower, "StartTime"))
                .and_then(|v| v.trim().parse::<f64>().ok());
            let end_ms = xml_element_text(block, block_lower, "EndMilliseconds")
                .or_else(|| xml_element_text(block, block_lower, "EndTime"))
                .and_then(|v| v.trim().parse::<f64>().ok());
            let content = xml_element_text(block, block_lower, "Text").unwrap_or_default();

            match (start_ms, end_ms) {
                (Some(s), Some(e)) => {
                    let p = Paragraph::new(
                        0,
                        decode_xml_text(content.trim()),
                        TimeCode::new(s),
                        TimeCode::new(e),
                    );
                    subtitle.paragraphs.push(p);
                }
                _ => {
                    errors += 1;
                }
            }
            search = end;
        }

        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no BDN subtitle paragraphs were parsed ({errors} malformed paragraphs)"
            )));
        }
        Ok(())
    }
}

fn is_smpte_time_code_clock(frame_rate: f64) -> bool {
    (frame_rate - 23.976).abs() < 0.001
        || (frame_rate - 29.97).abs() < 0.001
        || (frame_rate - 59.94).abs() < 0.001
}

fn frame_for_calculation(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24_000.0 / 1_001.0
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30_000.0 / 1_001.0
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60_000.0 / 1_001.0
    } else {
        frame_rate
    }
}

fn time_code_frame_rate(frame_rate: f64) -> f64 {
    if is_smpte_time_code_clock(frame_rate) {
        frame_rate.round()
    } else {
        frame_for_calculation(frame_rate)
    }
}

fn frames_to_milliseconds_max_999(frames: f64, frame_rate: f64) -> f64 {
    let rate = time_code_frame_rate(frame_rate);
    if rate <= 0.0 {
        return 0.0;
    }
    let ms = (frames * (TimeCode::BASE_UNIT / rate)).round();
    ms.clamp(0.0, 999.0)
}

fn xml_attr(tag: &str, name: &str) -> Option<String> {
    // Very small attribute extractor: name="value" or name='value'
    let lower = tag.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search = 0;
    while let Some(pos) = lower[search..].find(&needle) {
        let i = search + pos;
        let before_ok = i == 0 || {
            let b = lower.as_bytes()[i - 1];
            b == b' '
                || b == b'\t'
                || b == b'\n'
                || b == b'\r'
                || b == b'"'
                || b == b'\''
                || b == b'<'
        };
        let after_idx = i + needle.len();
        if before_ok && after_idx < lower.len() {
            let mut j = after_idx;
            let bytes = lower.as_bytes();
            while j < bytes.len()
                && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\r' || bytes[j] == b'\n')
            {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len()
                    && (bytes[j] == b' '
                        || bytes[j] == b'\t'
                        || bytes[j] == b'\r'
                        || bytes[j] == b'\n')
                {
                    j += 1;
                }
                if j < bytes.len() {
                    let quote = bytes[j];
                    if quote == b'"' || quote == b'\'' {
                        let start_val = j + 1;
                        if let Some(end_rel) = tag[start_val..].find(quote as char) {
                            return Some(tag[start_val..start_val + end_rel].to_string());
                        }
                    } else {
                        // unquoted
                        let start_val = j;
                        let mut end_val = start_val;
                        while end_val < bytes.len()
                            && bytes[end_val] != b' '
                            && bytes[end_val] != b'\t'
                            && bytes[end_val] != b'\r'
                            && bytes[end_val] != b'\n'
                            && bytes[end_val] != b'>'
                            && bytes[end_val] != b'/'
                        {
                            end_val += 1;
                        }
                        return Some(tag[start_val..end_val].to_string());
                    }
                }
            }
        }
        search = i + 1;
        if search >= lower.len() {
            break;
        }
    }
    None
}

fn xml_element_text<'a>(block: &'a str, block_lower: &str, name: &str) -> Option<&'a str> {
    let needle_open = format!("<{}", name.to_ascii_lowercase());
    let needle_close = format!("</{}>", name.to_ascii_lowercase());
    let start = block_lower.find(&needle_open)?;
    let after_open = start + needle_open.len();
    let gt = block_lower[after_open..].find('>')? + after_open;
    let content_start = gt + 1;
    let end = block_lower[content_start..].find(&needle_close)? + content_start;
    Some(&block[content_start..end])
}

fn decode_xml_text(text: &str) -> String {
    // Decode standard XML entities and numeric refs, then strip tags? C# InnerText gives text.
    let decoded = decode_html_entities(text);
    // Also handle &#xA; style via decode_html_entities (it handles numeric).
    // Strip simple tags like <br/> inside Graphic? C# InnerText would keep text but not tags.
    strip_xml_tags(&decoded)
}

fn strip_xml_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // skip until '>'
            let mut tag_name = String::new();
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '>' {
                    break;
                }
                if tag_name.len() < 10 {
                    tag_name.push(nc);
                }
            }
            let tn = tag_name
                .trim()
                .trim_start_matches('/')
                .trim_end_matches('/')
                .trim()
                .to_ascii_lowercase();
            if tn == "br" {
                out.push('\n');
            }
            // other tags removed
        } else {
            out.push(c);
        }
    }
    out
}

fn encode_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn remove_html_tags_simple(text: &str) -> String {
    // C# uses HtmlUtil.RemoveHtmlTags(p.Text, true)
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // check for br
            let mut tag = String::new();
            let mut temp = chars.clone();
            while let Some(&nc) = temp.peek() {
                if nc == '>' {
                    break;
                }
                tag.push(nc);
                temp.next();
                if tag.len() > 20 {
                    break;
                }
            }
            let tn = tag.trim().trim_start_matches('/').to_ascii_lowercase();
            let is_br = tn.starts_with("br");
            // consume until >
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '>' {
                    break;
                }
            }
            if is_br {
                out.push('\n');
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl SubtitleFormat for BdnXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "BDN Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = lines.join("\n");
        // Only claim real BDN documents. The writer's simplified <Subtitle> schema
        // is also accepted by load_subtitle for round-trip, but must not be claimed
        // as "BDN" during detection because it is too generic.
        Self::is_bdn_document(&text)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = lines.join("\n");
        if Self::is_bdn_document(&text) {
            return Self::load_bdn(subtitle, &text);
        }
        if Self::is_subtitle_document(&text) {
            return Self::load_subtitle_schema(subtitle, &text);
        }
        Err(FormatError::LoadFailed(
            "not a BDN XML document".to_string(),
        ))
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // Faithful to C# BdnXml.ToText: writes a simplified <Subtitle> document.
        let mut sb = String::new();
        sb.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        sb.push_str("<Subtitle>\n");
        for p in &subtitle.paragraphs {
            sb.push_str("  <Paragraph>\n");
            sb.push_str("    <Number>");
            sb.push_str(&p.number.to_string());
            sb.push_str("</Number>\n");
            sb.push_str("    <StartMilliseconds>");
            let start_ms = p.start_time.total_milliseconds();
            if (start_ms.fract()).abs() < f64::EPSILON {
                sb.push_str(&format!("{}", start_ms as i64));
            } else {
                sb.push_str(&format!("{}", start_ms));
            }
            sb.push_str("</StartMilliseconds>\n");
            sb.push_str("    <EndMilliseconds>");
            let end_ms = p.end_time.total_milliseconds();
            if (end_ms.fract()).abs() < f64::EPSILON {
                sb.push_str(&format!("{}", end_ms as i64));
            } else {
                sb.push_str(&format!("{}", end_ms));
            }
            sb.push_str("</EndMilliseconds>\n");
            sb.push_str("    <Text>");
            let text = remove_html_tags_simple(&p.text);
            sb.push_str(&encode_xml_text(&text));
            sb.push_str("</Text>\n");
            sb.push_str("  </Paragraph>\n");
        }
        sb.push_str("</Subtitle>");
        Ok(sb)
    }
}

// ---------------------------------------------------------------------------
// Bilibili json
// ---------------------------------------------------------------------------

/// Bilibili json (`.bcc`).
#[derive(Debug)]
pub struct Bilibili;

impl Bilibili {
    fn encode_json_text(text: &str, newline_replacement: &str) -> String {
        let mut out = String::with_capacity(text.len() + 8);
        for c in text.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str(newline_replacement),
                '\r' => {}
                '\t' => out.push_str("\\t"),
                '\u{0008}' => out.push_str("\\b"),
                '\u{000C}' => out.push_str("\\f"),
                c if c < ' ' => {
                    use std::fmt::Write as _;
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out
    }

    fn decode_json_text(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' && i + 1 < chars.len() {
                let n = chars[i + 1];
                match n {
                    '"' => {
                        out.push('"');
                        i += 2;
                        continue;
                    }
                    '\\' => {
                        out.push('\\');
                        i += 2;
                        continue;
                    }
                    '/' => {
                        out.push('/');
                        i += 2;
                        continue;
                    }
                    'n' => {
                        out.push('\n');
                        i += 2;
                        continue;
                    }
                    'r' => {
                        out.push('\r');
                        i += 2;
                        continue;
                    }
                    't' => {
                        out.push('\t');
                        i += 2;
                        continue;
                    }
                    'b' => {
                        out.push('\u{0008}');
                        i += 2;
                        continue;
                    }
                    'f' => {
                        out.push('\u{000C}');
                        i += 2;
                        continue;
                    }
                    'u' => {
                        if i + 5 < chars.len() {
                            let hex: String = chars[i + 2..=i + 5].iter().collect();
                            if let Ok(code) = u32::from_str_radix(&hex, 16)
                                && let Some(ch) = char::from_u32(code)
                            {
                                out.push(ch);
                                i += 6;
                                continue;
                            }
                        }
                        // invalid escape: keep literally
                        out.push('\\');
                        i += 1;
                        continue;
                    }
                    _ => {
                        // unknown escape: keep char
                        out.push(n);
                        i += 2;
                        continue;
                    }
                }
            } else {
                out.push(c);
                i += 1;
            }
        }
        out
    }

    fn find_body_array(text: &str) -> Option<&str> {
        // Find "body" key and then the following '[' ... matching ']'
        let lower = text.to_ascii_lowercase();
        let key_pos = lower.find("\"body\"")?;
        let after_key = key_pos + "\"body\"".len();
        let rest = &text[after_key..];
        let bracket_rel = rest.find('[')?;
        let arr_start = after_key + bracket_rel;
        let bytes = text.as_bytes();
        let mut depth: i32 = 0;
        let mut in_string = false;
        let mut escape = false;
        let mut i = arr_start;
        while i < bytes.len() {
            let b = bytes[i];
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        // return inside of array
                        let inner_start = arr_start + 1;
                        let inner_end = i;
                        return text.get(inner_start..inner_end);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn extract_objects(array_inner: &str) -> Vec<String> {
        let mut objects = Vec::new();
        let bytes = array_inner.as_bytes();
        let mut depth: i32 = 0;
        let mut in_string = false;
        let mut escape = false;
        let mut start: Option<usize> = None;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'{' => {
                    if depth == 0 {
                        start = Some(i);
                    }
                    depth += 1;
                }
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(s) = start
                            && let Some(obj) = array_inner.get(s..=i)
                        {
                            objects.push(obj.to_string());
                        }
                        start = None;
                    }
                    if depth < 0 {
                        depth = 0;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        objects
    }

    fn get_json_string_value(obj: &str, key: &str) -> Option<String> {
        // Find "key" : "value" (string). Handles escaped quotes.
        let needle = format!("\"{}\"", key);
        let mut search = 0;
        while let Some(pos) = obj[search..].find(&needle) {
            let i = search + pos;
            let after_key = i + needle.len();
            let rest = &obj[after_key..];
            // skip whitespace and colon
            let mut j = 0;
            let rbytes = rest.as_bytes();
            while j < rbytes.len()
                && (rbytes[j] == b' '
                    || rbytes[j] == b'\t'
                    || rbytes[j] == b'\r'
                    || rbytes[j] == b'\n'
                    || rbytes[j] == b':')
            {
                // ensure we passed colon
                if rbytes[j] == b':' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            // if we didn't see colon, continue scanning
            let mut saw_colon = rest[..j].contains(':');
            if !saw_colon {
                // look for colon
                while j < rbytes.len()
                    && (rbytes[j] == b' '
                        || rbytes[j] == b'\t'
                        || rbytes[j] == b'\r'
                        || rbytes[j] == b'\n')
                {
                    j += 1;
                }
                if j < rbytes.len() && rbytes[j] == b':' {
                    saw_colon = true;
                    j += 1;
                }
            }
            if !saw_colon {
                search = i + 1;
                continue;
            }
            while j < rbytes.len()
                && (rbytes[j] == b' '
                    || rbytes[j] == b'\t'
                    || rbytes[j] == b'\r'
                    || rbytes[j] == b'\n')
            {
                j += 1;
            }
            if j < rbytes.len() && rbytes[j] == b'"' {
                // parse string
                let mut out = String::new();
                let mut k = j + 1;
                while k < rbytes.len() {
                    let b = rbytes[k];
                    if b == b'\\' {
                        if k + 1 < rbytes.len() {
                            let nb = rbytes[k + 1];
                            match nb {
                                b'"' => {
                                    out.push('"');
                                    k += 2;
                                    continue;
                                }
                                b'\\' => {
                                    out.push('\\');
                                    k += 2;
                                    continue;
                                }
                                b'/' => {
                                    out.push('/');
                                    k += 2;
                                    continue;
                                }
                                b'n' => {
                                    out.push('\n');
                                    k += 2;
                                    continue;
                                }
                                b'r' => {
                                    out.push('\r');
                                    k += 2;
                                    continue;
                                }
                                b't' => {
                                    out.push('\t');
                                    k += 2;
                                    continue;
                                }
                                b'b' => {
                                    out.push('\u{0008}');
                                    k += 2;
                                    continue;
                                }
                                b'f' => {
                                    out.push('\u{000C}');
                                    k += 2;
                                    continue;
                                }
                                b'u' => {
                                    if k + 5 < rbytes.len()
                                        && let Ok(hex) = std::str::from_utf8(&rbytes[k + 2..k + 6])
                                        && let Ok(code) = u32::from_str_radix(hex, 16)
                                        && let Some(ch) = char::from_u32(code)
                                    {
                                        out.push(ch);
                                        k += 6;
                                        continue;
                                    }
                                    out.push('\\');
                                    k += 1;
                                    continue;
                                }
                                _ => {
                                    out.push(nb as char);
                                    k += 2;
                                    continue;
                                }
                            }
                        } else {
                            break;
                        }
                    } else if b == b'"' {
                        return Some(out);
                    } else {
                        // normal char (could be multibyte UTF-8)
                        if let Some(ch) = rest[k..].chars().next() {
                            out.push(ch);
                            k += ch.len_utf8();
                            continue;
                        }
                        k += 1;
                    }
                }
                return Some(out);
            } else {
                search = i + 1;
                continue;
            }
        }
        None
    }

    fn get_json_number_value(obj: &str, key: &str) -> Option<f64> {
        let needle = format!("\"{}\"", key);
        let mut search = 0;
        while let Some(pos) = obj[search..].find(&needle) {
            let i = search + pos;
            let after_key = i + needle.len();
            let rest = &obj[after_key..];
            let rbytes = rest.as_bytes();
            let mut j = 0;
            // skip to colon
            while j < rbytes.len()
                && (rbytes[j] == b' '
                    || rbytes[j] == b'\t'
                    || rbytes[j] == b'\r'
                    || rbytes[j] == b'\n')
            {
                j += 1;
            }
            if j >= rbytes.len() || rbytes[j] != b':' {
                search = i + 1;
                continue;
            }
            j += 1;
            while j < rbytes.len()
                && (rbytes[j] == b' '
                    || rbytes[j] == b'\t'
                    || rbytes[j] == b'\r'
                    || rbytes[j] == b'\n')
            {
                j += 1;
            }
            if j >= rbytes.len() {
                search = i + 1;
                continue;
            }
            // number or string-number
            if rbytes[j] == b'"' {
                // quoted number
                let start = j + 1;
                if let Some(end_rel) = rest[start..].find('"') {
                    let num_str = &rest[start..start + end_rel];
                    if let Ok(v) = num_str.trim().parse::<f64>() {
                        return Some(v);
                    }
                }
                search = i + 1;
                continue;
            } else {
                let start = j;
                while j < rbytes.len()
                    && (rbytes[j].is_ascii_digit()
                        || rbytes[j] == b'-'
                        || rbytes[j] == b'+'
                        || rbytes[j] == b'.'
                        || rbytes[j] == b'e'
                        || rbytes[j] == b'E')
                {
                    j += 1;
                }
                if j > start {
                    let num_str = &rest[start..j];
                    if let Ok(v) = num_str.trim().parse::<f64>() {
                        return Some(v);
                    }
                }
                search = i + 1;
                continue;
            }
        }
        None
    }
}

impl SubtitleFormat for Bilibili {
    fn extension(&self) -> &str {
        "bcc"
    }

    fn name(&self) -> &str {
        "Bilibili json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = lines.join("\n");
        let lower = text.to_ascii_lowercase();
        // Must look like Bilibili: has "body" array and "from"/"to"/"content" fields.
        // Must not claim SubUrbia ("subtitles" + "start" + "text").
        if lower.contains("\"subtitles\"") {
            return false;
        }
        lower.contains("\"body\"")
            && lower.contains("\"from\"")
            && (lower.contains("\"content\"") || lower.contains("\"to\""))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let text = lines.join("\n");
        let trimmed = text.trim();
        if !trimmed.contains("\"body\"") {
            return Err(FormatError::LoadFailed(
                "missing \"body\" field".to_string(),
            ));
        }

        let Some(body_inner) = Self::find_body_array(trimmed) else {
            return Err(FormatError::LoadFailed("missing body array".to_string()));
        };
        let objects = Self::extract_objects(body_inner);
        let mut errors: usize = 0;
        for obj in objects {
            let from = Self::get_json_number_value(&obj, "from");
            let to = Self::get_json_number_value(&obj, "to");
            let content = Self::get_json_string_value(&obj, "content");
            match (from, to, content) {
                (Some(from_s), Some(to_s), Some(content)) => {
                    if !from_s.is_finite() || !to_s.is_finite() {
                        errors += 1;
                        continue;
                    }
                    let start_ms = from_s * 1000.0;
                    let end_ms = to_s * 1000.0;
                    if !(0.0..=MAX_TOTAL_MS).contains(&start_ms)
                        || !(0.0..=MAX_TOTAL_MS).contains(&end_ms)
                    {
                        errors += 1;
                        continue;
                    }
                    // C# does Json.DecodeJsonText on the content.
                    let decoded = Self::decode_json_text(&content);
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        decoded,
                        TimeCode::new(start_ms),
                        TimeCode::new(end_ms),
                    ));
                }
                _ => {
                    errors += 1;
                }
            }
        }

        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Bilibili cues were parsed ({errors} malformed entries)"
            )));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let template = r##"{
    "font_size": 0.4,
    "font_color": "#FFFFFF",
    "background_alpha": 0.5,
    "background_color": "#9C27B0",
    "Stroke": "none",
    "body": [
      LINES
    ]
}"##;

        let mut sb = String::new();
        for (count, p) in subtitle.paragraphs.iter().enumerate() {
            if count > 0 {
                sb.push(',');
            }
            sb.push('\n');
            sb.push_str("\t{ ");
            sb.push_str("\"from\":");
            sb.push_str(&format_seconds(p.start_time.total_milliseconds()));
            sb.push_str(", ");
            sb.push_str("\"to\":");
            sb.push_str(&format_seconds(p.end_time.total_milliseconds()));
            sb.push_str(", ");
            sb.push_str("\"location\": 2, ");
            sb.push_str("\"content\":\"");
            sb.push_str(&Self::encode_json_text(&p.text, "\\n"));
            sb.push('"');
            sb.push_str(" }");
        }

        Ok(template.replace("LINES", &sb).trim().to_string())
    }
}

fn format_seconds(total_ms: f64) -> String {
    // C# ToString(CultureInfo.InvariantCulture) on double seconds.
    let secs = total_ms / 1000.0;
    if !secs.is_finite() {
        return "0".to_string();
    }
    // Use Rust default display which is similar to invariant for common values.
    // For values like 1.0, C# prints "1"; Rust prints "1". For 1.5 prints "1.5".
    // But Rust's default formatting may differ for very precise floats. Good enough.
    let s = format!("{}", secs);
    s
}

// ---------------------------------------------------------------------------
// Caraoke Xml
// ---------------------------------------------------------------------------

/// Caraoke Xml (`.crk`).
#[derive(Debug)]
pub struct CaraokeXml;

impl CaraokeXml {
    fn is_caraoke_document(text: &str) -> bool {
        text.to_ascii_lowercase().contains("<caraoke")
    }
}

impl SubtitleFormat for CaraokeXml {
    fn extension(&self) -> &str {
        "crk"
    }

    fn name(&self) -> &str {
        "Caraoke Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let text = lines.join("\n");
        Self::is_caraoke_document(&text)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut text = lines.join("\n");
        if !Self::is_caraoke_document(&text) {
            return Err(FormatError::LoadFailed(
                "not a Caraoke XML document".to_string(),
            ));
        }

        // C# does: xmlAsText = xmlAsText.Replace("< /", "</");
        text = text.replace("< /", "</");

        let lower = text.to_ascii_lowercase();
        let mut errors: usize = 0;
        let mut search = 0;
        while let Some(pos) = lower[search..].find("<item") {
            let start = search + pos;
            // find end of this item
            let tag_end_rel = match lower[start..].find('>') {
                Some(v) => v,
                None => break,
            };
            let tag_end = start + tag_end_rel;
            let tag = &text[start..=tag_end];
            let is_self_closing = tag.trim_end().ends_with("/>");

            let (item_text, next_search) = if is_self_closing {
                (String::new(), tag_end + 1)
            } else {
                let close_rel = lower[tag_end + 1..].find("</item>");
                if let Some(cr) = close_rel {
                    let content_start = tag_end + 1;
                    let content_end = tag_end + 1 + cr;
                    let inner = &text[content_start..content_end];
                    (decode_xml_text(inner), content_end + "</item>".len())
                } else {
                    // malformed; skip
                    errors += 1;
                    search = tag_end + 1;
                    continue;
                }
            };

            let tc1 = xml_attr(tag, "tc1");
            let tc2 = xml_attr(tag, "tc2");
            match (tc1, tc2) {
                (Some(s1), Some(s2)) => {
                    let start_ms = s1.trim().parse::<f64>();
                    let end_ms = s2.trim().parse::<f64>();
                    match (start_ms, end_ms) {
                        (Ok(sm), Ok(em))
                            if sm.is_finite()
                                && em.is_finite()
                                && sm >= 0.0
                                && em >= 0.0
                                && sm <= MAX_TOTAL_MS
                                && em <= MAX_TOTAL_MS =>
                        {
                            subtitle.paragraphs.push(Paragraph::new(
                                0,
                                item_text,
                                TimeCode::new(sm),
                                TimeCode::new(em),
                            ));
                        }
                        _ => {
                            errors += 1;
                        }
                    }
                }
                _ => {
                    errors += 1;
                }
            }
            search = next_search;
        }

        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Caraoke items were parsed ({errors} malformed items)"
            )));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n");
        sb.push_str("<caraoke name=\"\" filename=\"\">\n");
        sb.push_str("  <paragraph attr=\"\">\n");
        for p in &subtitle.paragraphs {
            sb.push_str("    <item tc1=\"");
            sb.push_str(&format_ms_value(p.start_time.total_milliseconds()));
            sb.push_str("\" tc2=\"");
            sb.push_str(&format_ms_value(p.end_time.total_milliseconds()));
            sb.push_str("\" attr=\"\">");
            sb.push_str(&encode_xml_text(&p.text));
            sb.push_str("</item>\n");
        }
        sb.push_str("  </paragraph>\n");
        sb.push_str("</caraoke>");
        Ok(sb)
    }
}

fn format_ms_value(ms: f64) -> String {
    if !ms.is_finite() {
        return "0".to_string();
    }
    // C# ToString(CultureInfo.InvariantCulture) for double
    // Keep integer-looking values as integers for tidiness, but don't change meaning.
    if (ms.fract()).abs() < f64::EPSILON {
        format!("{}", ms as i64)
    } else {
        format!("{}", ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;
    use crate::{FormatRegistry, SubtitleFormat};

    fn sample_aq() -> &'static str {
        "-->> 072058\n<i>Meine Mutter und meine Schwester,\n\n-->> 072169\n\n-->> 072172\n<i>die in Zürich lebt, und ich,\n\n-->> 072247\n"
    }

    fn sample_bdn() -> &'static str {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<BDN Version="0.93" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <Description>
    <Name Title="Test" Content=""/>
    <Language Code="eng"/>
    <Format VideoFormat="1080p" FrameRate="23.976" DropFrame="False"/>
    <Events LastEventOutTC="00:00:10:00" NumberofEvents="2" Type="Graphic"/>
  </Description>
  <Events>
    <Event InTC="00:00:01:00" OutTC="00:00:02:00" Forced="False">
      <Graphic Width="1920" Height="1080" X="0" Y="0">Hello world</Graphic>
    </Event>
    <Event InTC="00:00:03:00" OutTC="00:00:04:12" Forced="True">
      <Graphic Width="1920" Height="1080" X="10" Y="20">Line one</Graphic>
      <Graphic Width="1920" Height="1080" X="10" Y="40">Line two</Graphic>
    </Event>
  </Events>
</BDN>"#
    }

    fn sample_bilibili() -> &'static str {
        r##"{
    "font_size": 0.4,
    "font_color": "#FFFFFF",
    "background_alpha": 0.5,
    "background_color": "#9C27B0",
    "Stroke": "none",
    "body": [
      { "from":1.1, "to":3.5, "location": 2, "content":"Hello" },
      { "from":4, "to":5.25, "location": 2, "content":"Line 1\nLine 2" }
    ]
}"##
    }

    fn sample_caraoke() -> &'static str {
        r#"<?xml version="1.0" encoding="utf-8" ?>
<caraoke name="" filename="">
  <paragraph attr="">
    <item tc1="1000" tc2="3000" attr="">Hello</item>
    <item tc1="4000.5" tc2="5000" attr="">World &amp; friends</item>
  </paragraph>
</caraoke>"#
    }

    fn load_with(fmt: &dyn SubtitleFormat, text: &str, name: &str) -> Subtitle {
        let mut sub = Subtitle::empty();
        let lines = split_lines(text);
        fmt.load_subtitle(&mut sub, &lines, name).expect("load");
        sub
    }

    #[test]
    fn aqtitle_detection_positive_negative() {
        let fmt = AQTitle;
        let lines = split_lines(sample_aq());
        assert!(fmt.is_mine(&lines, "a.aqt"));
        assert!(!fmt.is_mine(
            &split_lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"),
            "a.srt"
        ));
        assert!(!fmt.is_mine(&split_lines("{\\rtf1 hello}"), "a.rtf"));
    }

    #[test]
    fn aqtitle_parse_write_round_trip() {
        let fmt = AQTitle;
        let sub = load_with(&fmt, sample_aq(), "a.aqt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert!(sub.paragraphs[0].text.contains("Meine Mutter"));
        assert!(sub.paragraphs[0].start_time.total_milliseconds() > 0.0);
        assert!(
            sub.paragraphs[1].end_time.total_milliseconds()
                > sub.paragraphs[1].start_time.total_milliseconds()
        );

        let written = fmt.to_text(&sub, "t".to_string()).expect("write");
        assert!(written.contains("-->> "));
        let sub2 = load_with(&fmt, &written, "a.aqt");
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[0].text, sub.paragraphs[0].text);
        // Frame-grid round trip: compare frame-derived ms.
        assert_eq!(
            sub2.paragraphs[0].start_time.total_milliseconds(),
            sub.paragraphs[0].start_time.total_milliseconds()
        );
        assert_eq!(
            sub2.paragraphs[1].end_time.total_milliseconds(),
            sub.paragraphs[1].end_time.total_milliseconds()
        );
    }

    #[test]
    fn aqtitle_malformed_empty_and_no_panic() {
        let fmt = AQTitle;
        let mut sub = Subtitle::empty();
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines(""), "a.aqt")
                .is_err()
        );
        let hostile = vec![
            "-->> notanumber".to_string(),
            "-->> 999999999999999999999999".to_string(),
            "text".to_string(),
            "-->> -1".to_string(),
            "\0\0\0".to_string(),
        ];
        let mut sub2 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub2, &hostile, "a.aqt"); // must not panic
    }

    #[test]
    fn bdn_detection_positive_negative_and_non_theft() {
        let fmt = BdnXml;
        assert!(fmt.is_mine(&split_lines(sample_bdn()), "a.xml"));
        // TTML / FCP / Matroska must not be claimed.
        let ttml = r#"<?xml version="1.0"?><tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="0s" end="1s">x</p></div></body></tt>"#;
        assert!(!fmt.is_mine(&split_lines(ttml), "a.xml"));
        let fcp = r#"<?xml version="1.0"?><xmeml version="4"><sequence><media><video><track></track></video></media></sequence></xmeml>"#;
        assert!(!fmt.is_mine(&split_lines(fcp), "a.xml"));
        let matroska = r#"<?xml version="1.0"?><Chapters><EditionEntry><ChapterAtom><ChapterTimeStart>00:00:00.000</ChapterTimeStart></ChapterAtom></EditionEntry></Chapters>"#;
        assert!(!fmt.is_mine(&split_lines(matroska), "a.xml"));
    }

    #[test]
    fn bdn_parse_write_round_trip() {
        let fmt = BdnXml;
        let sub = load_with(&fmt, sample_bdn(), "a.xml");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert_eq!(sub.paragraphs[1].text, "Line one\nLine two");
        assert!(sub.paragraphs[1].forced);
        // C# overwrites position per Graphic; last Graphic wins.
        assert_eq!(sub.paragraphs[1].extra, "10,40");
        assert!(sub.paragraphs[0].start_time.total_milliseconds() > 900.0);
        assert!(sub.paragraphs[0].start_time.total_milliseconds() < 1100.0);

        let written = fmt.to_text(&sub, "t".to_string()).expect("write");
        assert!(written.contains("<Subtitle>"));
        assert!(written.contains("<StartMilliseconds>"));
        // Round trip via the documented simplified-schema load support.
        let sub2 = load_with(&fmt, &written, "a.xml");
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[0].text, "Hello world");
        assert_eq!(sub2.paragraphs[1].text, "Line one\nLine two");
        assert_eq!(
            sub2.paragraphs[0].start_time.total_milliseconds(),
            sub.paragraphs[0].start_time.total_milliseconds()
        );
    }

    #[test]
    fn bdn_malformed_empty_and_no_panic() {
        let fmt = BdnXml;
        let mut sub = Subtitle::empty();
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines(""), "a.xml")
                .is_err()
        );
        assert!(
            fmt.load_subtitle(
                &mut sub,
                &split_lines("<BDN><Events></Events></BDN>"),
                "a.xml"
            )
            .is_err()
        );
        let hostile = "<BDN><Events><Event InTC=\"bad\" OutTC=\"also\" Forced=\"maybe\"><Graphic>Hello</Graphic></Event></Events></BDN>";
        let mut sub2 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub2, &split_lines(hostile), "a.xml"); // no panic
        let hostile2 = "<BDN><Events><Event InTC=\"00:00:01:00\" OutTC=\"00:00:02:00\"><Graphic";
        let mut sub3 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub3, &split_lines(hostile2), "a.xml");
    }

    #[test]
    fn bilibili_detection_positive_negative_and_non_theft() {
        let fmt = Bilibili;
        assert!(fmt.is_mine(&split_lines(sample_bilibili()), "a.bcc"));
        // SubUrbia json should not be claimed.
        let suburbia = r#"{"header": { "subtitleId": "x" },"subtitles": [{"start":1000,"end":3000,"text":"Hello"}]}"#;
        assert!(!fmt.is_mine(&split_lines(suburbia), "a.json"));
        assert!(!fmt.is_mine(&split_lines("not json"), "a.bcc"));
    }

    #[test]
    fn bilibili_parse_write_round_trip() {
        let fmt = Bilibili;
        let sub = load_with(&fmt, sample_bilibili(), "a.bcc");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 1100.0).abs() < 0.01);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 3500.0).abs() < 0.01);
        assert_eq!(sub.paragraphs[1].text, "Line 1\nLine 2");

        let written = fmt.to_text(&sub, "t".to_string()).expect("write");
        assert!(written.contains("\"body\""));
        assert!(written.contains("\"from\""));
        let sub2 = load_with(&fmt, &written, "a.bcc");
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[0].text, "Hello");
        assert_eq!(sub2.paragraphs[1].text, "Line 1\nLine 2");
        assert!((sub2.paragraphs[1].end_time.total_milliseconds() - 5250.0).abs() < 0.01);
    }

    #[test]
    fn bilibili_malformed_empty_and_no_panic() {
        let fmt = Bilibili;
        let mut sub = Subtitle::empty();
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines(""), "a.bcc")
                .is_err()
        );
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines("{\"body\":[]}"), "a.bcc")
                .is_err()
        );
        let hostile =
            "{\"body\":[{\"from\":\"nope\",\"to\":{},\"content\":123}, {\"from\":1,\"to\":2}]}";
        let mut sub2 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub2, &split_lines(hostile), "a.bcc");
        let hostile2 = "{ \"body\": [ { \"from\": 1, \"to\": 2, \"content\": \"unterminated } ]";
        let mut sub3 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub3, &split_lines(hostile2), "a.bcc");
    }

    #[test]
    fn caraoke_detection_positive_negative() {
        let fmt = CaraokeXml;
        assert!(fmt.is_mine(&split_lines(sample_caraoke()), "a.crk"));
        assert!(!fmt.is_mine(&split_lines("<html><body>hi</body></html>"), "a.html"));
        assert!(!fmt.is_mine(&split_lines(sample_bdn()), "a.xml"));
    }

    #[test]
    fn caraoke_parse_write_round_trip() {
        let fmt = CaraokeXml;
        let sub = load_with(&fmt, sample_caraoke(), "a.crk");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(sub.paragraphs[1].text, "World & friends");

        let written = fmt.to_text(&sub, "t".to_string()).expect("write");
        assert!(written.contains("<caraoke"));
        assert!(written.contains("tc1=\"1000\""));
        let sub2 = load_with(&fmt, &written, "a.crk");
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[1].text, "World & friends");
        assert_eq!(sub2.paragraphs[1].start_time.total_milliseconds(), 4000.5);
    }

    #[test]
    fn caraoke_malformed_empty_and_no_panic() {
        let fmt = CaraokeXml;
        let mut sub = Subtitle::empty();
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines(""), "a.crk")
                .is_err()
        );
        assert!(
            fmt.load_subtitle(&mut sub, &split_lines("<caraoke></caraoke>"), "a.crk")
                .is_err()
        );
        let hostile = "<caraoke><paragraph><item tc1=\"x\" tc2=\"y\">bad</item><item>missing attrs</item></paragraph></caraoke>";
        let mut sub2 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub2, &split_lines(hostile), "a.crk");
        let hostile2 = "<caraoke><paragraph><item tc1=\"1\" tc2=\"2\">unterminated";
        let mut sub3 = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub3, &split_lines(hostile2), "a.crk");
    }

    #[test]
    fn shared_extension_non_theft() {
        // .xml: a TTML/FCP/Matroska document must not be claimed by BDN.
        let bdn = BdnXml;
        let ttml = split_lines(
            r#"<?xml version="1.0"?><tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="0s" end="1s">x</p></div></body></tt>"#,
        );
        let fcp = split_lines(
            r#"<?xml version="1.0"?><xmeml version="4"><sequence><media><video><track><clipitem><start>0</start><end>1</end><name>x</name></clipitem></track></video></media></sequence></xmeml>"#,
        );
        let mk = split_lines(
            r#"<?xml version="1.0"?><Chapters><EditionEntry><ChapterAtom><ChapterTimeStart>00:00:00.000</ChapterTimeStart><ChapterDisplay><ChapterString>x</ChapterString></ChapterDisplay></ChapterAtom></EditionEntry></Chapters>"#,
        );
        assert!(!bdn.is_mine(&ttml, "a.xml"));
        assert!(!bdn.is_mine(&fcp, "a.xml"));
        assert!(!bdn.is_mine(&mk, "a.xml"));

        // Ensure registry detection does not resolve those to BDN.
        for (lines, name) in [(&ttml, "a.xml"), (&fcp, "a.xml"), (&mk, "a.xml")] {
            if let Some(fmt) = FormatRegistry::detect_best(lines, name) {
                assert_ne!(fmt.name(), "BDN Xml", "BDN must not steal {}", name);
            }
        }

        // .aqt/.bcc/.crk must not be claimed by loose text formats that happen to exist.
        let aq = AQTitle;
        let bi = Bilibili;
        let ck = CaraokeXml;
        let srt = split_lines("1\n00:00:01,000 --> 00:00:02,000\nHello\n");
        let plain = split_lines("Hello world\nJust text");
        assert!(!aq.is_mine(&srt, "a.srt"));
        assert!(!bi.is_mine(&srt, "a.srt"));
        assert!(!ck.is_mine(&srt, "a.srt"));
        assert!(!aq.is_mine(&plain, "a.txt"));
        assert!(!bi.is_mine(&plain, "a.txt"));
        assert!(!ck.is_mine(&plain, "a.txt"));
    }
}
