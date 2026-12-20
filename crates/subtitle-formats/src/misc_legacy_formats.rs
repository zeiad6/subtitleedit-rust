//! Miscellaneous legacy subtitle formats ported from C# SubtitleFormats.
//!
//! C# references:
//! - `SubtitleEdit/src/libse/SubtitleFormats/Cmaft.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/DlDd.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/DigiBeta.cs`
//! - `SubtitleEdit/src/libse/ContainerFormats/Mp4/CmafParser.cs` and its boxes
//!
//! # Documented differences / limits
//!
//! - `Cmaft` is load-only (`to_bytes` returns `SerializeFailed`, matching the
//!   C# `"Not implemented!"`). The MP4/CMAF box parser is a direct,
//!   bounds-checked port of `CmafParser` and the boxes it reads. The C# code
//!   reads a few fields across box boundaries and deliberately caps corrupt
//!   sizes; the Rust port mirrors those reads from the same byte slice.
//! - `DlDd` is load-only (C# `ToText` throws `NotImplementedException`). It
//!   uses a small strict XML scanner instead of `System.Xml.XmlDocument`:
//!   well-formedness is checked, comments/processing instructions/CDATA are
//!   handled, and entity references are decoded. The C# `AutoBreakLine` call
//!   is approximated with the same two-line midpoint split used by the other
//!   ported text formats (HTML-tag-aware line balancing and dialog heuristics
//!   are not reproduced).
//! - `DigiBeta` is read/write and follows the C# fixed-width field parsing and
//!   `EncodeTimeCode` formatting.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999_at, optimal_display_milliseconds,
    split_lines,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

// ===========================================================================
// Cmaft - CMAF Text (.cmft)
// ===========================================================================

/// CMAF Text (.cmft) - C# `Cmaft`.
///
/// Load-only binary format: the C# writer returns `"Not implemented!"`.
#[derive(Debug, Default)]
pub struct Cmaft;

impl BinarySubtitleFormat for Cmaft {
    fn extension(&self) -> &str {
        "cmft"
    }

    fn name(&self) -> &str {
        "CMAF Text"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        !file_name.is_empty()
            && file_name.to_ascii_lowercase().ends_with(".cmft")
            && !parse_cmaf(bytes).paragraphs.is_empty()
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let parsed = parse_cmaf(bytes);
        subtitle.paragraphs.clear();
        subtitle.paragraphs.extend(parsed.paragraphs);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed("Not implemented!".to_string()))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TimeSegment {
    duration: Option<u32>,
    size: Option<u32>,
    time_offset: Option<i64>,
    base_media_decode_time: u64,
}

#[derive(Clone, Copy, Debug)]
struct BoxHeader {
    name: [u8; 4],
    size: u64,
    cursor: u64,
    end: u64,
}

fn slice_at(bytes: &[u8], pos: u64, len: usize) -> Option<&[u8]> {
    let start = usize::try_from(pos).ok()?;
    let end = start.checked_add(len)?;
    bytes.get(start..end)
}

fn slice_from(bytes: &[u8], pos: u64) -> &[u8] {
    match usize::try_from(pos) {
        Ok(start) if start < bytes.len() => &bytes[start..],
        _ => &[],
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    let slice = bytes.get(offset..offset.checked_add(8)?)?;
    let mut value = [0u8; 8];
    value.copy_from_slice(slice);
    Some(u64::from_be_bytes(value))
}

fn read_box_header(bytes: &[u8], pos: u64) -> Option<BoxHeader> {
    let header = slice_at(bytes, pos, 8)?;
    let mut size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
    let name = [header[4], header[5], header[6], header[7]];
    let mut cursor = pos.wrapping_add(8);

    if size == 0 {
        let remaining = (bytes.len() as u64).wrapping_sub(cursor);
        size = remaining.wrapping_add(8);
    } else if size == 1 {
        let extension = slice_at(bytes, cursor, 8)?;
        let mut large = [0u8; 8];
        large.copy_from_slice(extension);
        size = u64::from_be_bytes(large).wrapping_sub(8);
        cursor = cursor.wrapping_add(8);
    }

    let mut end = cursor.wrapping_add(size).wrapping_sub(8);
    if end < cursor {
        end = cursor;
    }
    Some(BoxHeader {
        name,
        size,
        cursor,
        end,
    })
}

fn parse_cmaf(bytes: &[u8]) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    let mut moov: Option<MoovData> = None;
    let mut samples: Vec<TimeSegment> = Vec::new();
    let mut payloads: Vec<Option<String>> = Vec::new();

    let mut pos = 0u64;
    let mut count = 0u32;
    while let Some(header) = read_box_header(bytes, pos) {
        if header.size < 8 {
            return Subtitle::empty();
        }

        match &header.name {
            b"moov" => {
                if moov.is_none() {
                    moov = Some(parse_moov(bytes, header.cursor, header.end));
                }
            }
            b"mdat" => parse_mdat(bytes, header.cursor, header.end, &mut payloads),
            b"moof" => {
                let mut found = parse_moof_samples(bytes, header.cursor, header.end);
                samples.append(&mut found);
            }
            _ => {}
        }

        count += 1;
        if count > 10_000 {
            break;
        }
        if header.end > bytes.len() as u64 {
            break;
        }
        pos = header.end;
    }

    let mut time_scale = 0u64;
    if let Some(moov_data) = &moov {
        if moov_data.mvhd_time_scale > 0 {
            time_scale = moov_data.mvhd_time_scale;
        }
        if moov_data.has_track && moov_data.first_track_mdhd_time_scale > 0 {
            time_scale = moov_data.first_track_mdhd_time_scale;
        }
    }
    if time_scale == 0 {
        return subtitle;
    }

    let max = samples.len().min(payloads.len());
    for index in 0..max {
        let sample = samples[index];
        let Some(duration) = sample.duration else {
            continue;
        };
        let start_time = match sample.time_offset {
            Some(offset) => sample.base_media_decode_time.wrapping_add(offset as u64),
            None => sample.base_media_decode_time,
        };
        let current_time = start_time.wrapping_add(duration as u64);

        if let Some(payload) = &payloads[index] {
            let start_ms = start_time as f64 / time_scale as f64 * 1000.0;
            let end_ms = current_time as f64 / time_scale as f64 * 1000.0;
            subtitle.paragraphs.push(Paragraph::new(
                0,
                payload.clone(),
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }
    }
    renumber(&mut subtitle);
    subtitle
}

#[derive(Debug, Default)]
struct MoovData {
    mvhd_time_scale: u64,
    has_track: bool,
    first_track_mdhd_time_scale: u64,
}

fn parse_moov(bytes: &[u8], start: u64, max_end: u64) -> MoovData {
    let mut data = MoovData::default();
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return data;
        };
        match &header.name {
            b"trak" => {
                let time_scale = parse_trak(bytes, header.cursor, header.end);
                if !data.has_track {
                    data.first_track_mdhd_time_scale = time_scale;
                    data.has_track = true;
                }
            }
            b"mvhd" => {
                data.mvhd_time_scale = parse_mvhd(bytes, header.cursor).unwrap_or(0);
            }
            b"mvex" | b"udta" if !scan_nested_boxes(bytes, header.cursor, header.end) => {
                return data;
            }
            _ => {}
        }
        pos = header.end;
    }
    data
}

fn scan_nested_boxes(bytes: &[u8], start: u64, max_end: u64) -> bool {
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return false;
        };
        pos = header.end;
    }
    true
}

fn parse_trak(bytes: &[u8], start: u64, max_end: u64) -> u64 {
    let mut time_scale = 0u64;
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return time_scale;
        };
        if &header.name == b"mdia" {
            time_scale = parse_mdia(bytes, header.cursor, header.end);
        }
        pos = header.end;
    }
    time_scale
}

fn parse_mdia(bytes: &[u8], start: u64, max_end: u64) -> u64 {
    let mut time_scale = 0u64;
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return time_scale;
        };
        if &header.name == b"mdhd" {
            time_scale = parse_mdhd(bytes, header.cursor, header.size).unwrap_or(0);
        }
        pos = header.end;
    }
    time_scale
}

fn parse_mdhd(bytes: &[u8], start: u64, size: u64) -> Option<u64> {
    const MAX_SIZE: u64 = 1024 * 1024;
    if !(26..=MAX_SIZE).contains(&size) {
        return None;
    }
    let buffer_len = usize::try_from(size - 4).ok()?;
    let buffer = slice_at(bytes, start, buffer_len)?;
    let version = buffer[0];
    if version != 0 && buffer.len() < 34 {
        return None;
    }
    if version == 0 {
        read_u32(buffer, 12).map(u64::from)
    } else {
        read_u32(buffer, 20).map(u64::from)
    }
}

fn parse_mvhd(bytes: &[u8], start: u64) -> Option<u64> {
    let buffer = slice_at(bytes, start, 20)?;
    let version = buffer[0];
    if version == 0 {
        read_u32(buffer, 12).map(u64::from)
    } else {
        let second = slice_at(bytes, start.checked_add(20)?, 12)?;
        read_u32(second, 0).map(u64::from)
    }
}

fn parse_mdat(bytes: &[u8], start: u64, max_end: u64, payloads: &mut Vec<Option<String>>) {
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return;
        };
        if &header.name == b"vttc" {
            payloads.push(parse_vttc(bytes, header.cursor, header.end));
        } else if &header.name == b"vtte" {
            payloads.push(None);
        }
        pos = header.end;
    }
}

fn read_filled(bytes: &[u8], pos: u64, len: usize) -> Vec<u8> {
    let mut buffer = vec![0u8; len];
    let available = slice_from(bytes, pos);
    let copy_len = available.len().min(len);
    if copy_len > 0 {
        buffer[..copy_len].copy_from_slice(&available[..copy_len]);
    }
    buffer
}

fn parse_vttc(bytes: &[u8], start: u64, max_end: u64) -> Option<String> {
    let mut payload: Option<String> = None;
    let mut count = 0u32;
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return payload;
        };
        if &header.name == b"payl" || &header.name == b"sttg" {
            let length = (header.size as u32 as i32).wrapping_sub(8);
            if length > 0 && length < 5000 {
                let buffer = read_filled(bytes, header.cursor, length as usize);
                let decoded = String::from_utf8_lossy(&buffer);
                let normalized = split_lines(&decoded).join(NEWLINE);
                let trimmed = normalized.trim().to_string();
                if &header.name == b"payl" {
                    payload = Some(trimmed);
                }
                count = count.wrapping_add(1);
            } else if &header.name == b"payl" {
                payload = Some(String::new());
            }
        }
        pos = header.end;
    }
    if count == 0 {
        payload = None;
    }
    payload
}

fn parse_moof_samples(bytes: &[u8], start: u64, max_end: u64) -> Vec<TimeSegment> {
    let mut pos = start;
    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return Vec::new();
        };
        if &header.name == b"traf" {
            let mut truns = parse_traf(bytes, header.cursor, header.end);
            return if truns.is_empty() {
                Vec::new()
            } else {
                truns.remove(0)
            };
        }
        pos = header.end;
    }
    Vec::new()
}

#[derive(Debug, Default)]
struct TfhdData {
    default_sample_duration: Option<u32>,
    default_sample_size: Option<u32>,
}

fn parse_traf(bytes: &[u8], start: u64, max_end: u64) -> Vec<Vec<TimeSegment>> {
    let mut truns: Vec<Vec<TimeSegment>> = Vec::new();
    let mut tfhd: Option<TfhdData> = None;
    let mut tfdt: Option<u64> = None;
    let mut pos = start;

    while pos < max_end {
        let Some(header) = read_box_header(bytes, pos) else {
            return truns;
        };
        match &header.name {
            b"trun" => truns.push(parse_trun(bytes, header.cursor, header.end)),
            b"tfhd" => tfhd = Some(parse_tfhd(bytes, header.cursor, header.size)),
            b"tfdt" => tfdt = Some(parse_tfdt(bytes, header.cursor, header.size)),
            _ => {}
        }
        pos = header.end;
    }

    for trun in &mut truns {
        for sample in trun.iter_mut() {
            if let Some(base) = tfdt {
                sample.base_media_decode_time = base;
            }
            let Some(header) = &tfhd else {
                continue;
            };
            if sample.duration.is_none() && header.default_sample_duration.is_some() {
                sample.duration = header.default_sample_duration;
            }
            if sample.size.is_none() && header.default_sample_size.is_some() {
                sample.size = header.default_sample_size;
            }
        }
    }
    truns
}

fn parse_tfhd(bytes: &[u8], start: u64, size: u64) -> TfhdData {
    const MAX_SIZE: u64 = 1024 * 1024;
    let mut data = TfhdData::default();
    if !(16..=MAX_SIZE).contains(&size) {
        return data;
    }
    let Some(buffer_len) = usize::try_from(size - 8).ok() else {
        return data;
    };
    let Some(buffer) = slice_at(bytes, start, buffer_len) else {
        return data;
    };
    let Some(flags) = read_u32(buffer, 0) else {
        return data;
    };

    let required = 8usize
        + if flags & 0x1 != 0 { 8 } else { 0 }
        + if flags & 0x2 != 0 { 4 } else { 0 }
        + if flags & 0x8 != 0 { 4 } else { 0 }
        + if flags & 0x10 != 0 { 4 } else { 0 }
        + if flags & 0x20 != 0 { 4 } else { 0 };
    if buffer.len() < required {
        return data;
    }

    let mut index = 8usize;
    if flags & 0x1 != 0 {
        index += 8;
    }
    if flags & 0x2 != 0 {
        index += 4;
    }
    if flags & 0x8 != 0 {
        data.default_sample_duration = read_u32(buffer, index);
        index += 4;
    }
    if flags & 0x10 != 0 {
        data.default_sample_size = read_u32(buffer, index);
        index += 4;
    }
    let _ = index;
    data
}

fn parse_tfdt(bytes: &[u8], start: u64, size: u64) -> u64 {
    const MAX_SIZE: u64 = 1024 * 1024;
    if !(16..=MAX_SIZE).contains(&size) {
        return 0;
    }
    let Some(buffer_len) = usize::try_from(size - 8).ok() else {
        return 0;
    };
    let Some(buffer) = slice_at(bytes, start, buffer_len) else {
        return 0;
    };
    let version = buffer[0];
    if version == 1 {
        if buffer.len() < 12 {
            return 0;
        }
        read_u64(buffer, 4).unwrap_or(0)
    } else {
        read_u32(buffer, 4).map(u64::from).unwrap_or(0)
    }
}

fn parse_trun(bytes: &[u8], start: u64, max_end: u64) -> Vec<TimeSegment> {
    let mut samples = Vec::new();
    if max_end <= 4 {
        return samples;
    }
    let Some(first) = slice_at(bytes, start, 8) else {
        return samples;
    };
    let version_and_flags = u32::from_be_bytes([first[0], first[1], first[2], first[3]]);
    let version = version_and_flags >> 24;
    let flags = version_and_flags & 0x00FF_FFFF;
    let mut sample_count = u32::from_be_bytes([first[4], first[5], first[6], first[7]]);
    if sample_count == 0 {
        return samples;
    }

    let mut cursor = start.wrapping_add(8);
    if flags & 0x1 != 0 {
        let Some(data_offset) = slice_at(bytes, cursor, 4) else {
            return samples;
        };
        let _ = data_offset;
        cursor = cursor.wrapping_add(4);
    }

    let file_len = bytes.len() as u64;
    let bytes_left = file_len.saturating_sub(cursor);
    if flags & (0x000100 | 0x000200 | 0x000400 | 0x000800) == 0 {
        let cap = bytes_left.min(1_000_000) as u32;
        sample_count = sample_count.min(cap);
    }

    let sample_length = (sample_count as u64)
        .wrapping_mul(16)
        .wrapping_add(24)
        .min(bytes_left)
        .min(i32::MAX as u64);
    let Ok(buffer_length) = usize::try_from(sample_length) else {
        return samples;
    };
    let buffer = read_filled(bytes, cursor, buffer_length);
    if buffer.len() < 4 {
        return samples;
    }

    let mut pos = 0usize;
    if flags & 0x4 != 0 {
        pos += 4;
    }
    let limit = buffer.len().saturating_sub(4);
    for _ in 0..sample_count {
        let mut sample = TimeSegment::default();
        if pos > limit {
            return samples;
        }
        if flags & 0x100 != 0 {
            sample.duration = read_u32(&buffer, pos);
            pos += 4;
        }
        if pos > limit {
            return samples;
        }
        if flags & 0x200 != 0 {
            sample.size = read_u32(&buffer, pos);
            pos += 4;
        }
        if pos > limit {
            return samples;
        }
        if flags & 0x400 != 0 {
            pos += 4;
        }
        if pos > limit {
            return samples;
        }
        if flags & 0x800 != 0 {
            if let Some(raw) = read_u32(&buffer, pos) {
                sample.time_offset = Some(if version == 1 {
                    i64::from(raw as i32)
                } else {
                    i64::from(raw)
                });
            }
            pos += 4;
        }
        samples.push(sample);
    }
    samples
}

// ===========================================================================
// DlDd - dl dd span (.htm)
// ===========================================================================

/// DL DD span (.htm) - C# `DlDd`. Load-only.
///
/// Parses `<dl><dd><span data-time="...">` HTML/XML documents, using each
/// span's `InnerText` for the text and reading-speed duration.
#[derive(Debug, Default)]
pub struct DlDd;

impl SubtitleFormat for DlDd {
    fn extension(&self) -> &str {
        "htm"
    }

    fn name(&self) -> &str {
        "dl dd span"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        let errors = load_dl_dd(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let _errors = load_dl_dd(subtitle, lines);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "dl dd span export is not implemented".to_string(),
        ))
    }
}

fn join_lines_trimmed(lines: &[String]) -> String {
    let mut joined = String::new();
    for line in lines {
        joined.push_str(line);
        joined.push('\n');
    }
    joined.trim().to_string()
}

fn load_dl_dd(subtitle: &mut Subtitle, lines: &[String]) -> usize {
    subtitle.paragraphs.clear();
    let xml_as_text = join_lines_trimmed(lines);
    if !xml_as_text.contains("</dl>") || !xml_as_text.contains(" data-time") {
        return 0;
    }

    let Some(root) = parse_xml_document(&xml_as_text) else {
        return 1;
    };

    let mut error_count = 0usize;
    let mut spans: Vec<&XmlElement> = Vec::new();
    for child in &root.children {
        let XmlPart::Element(dd) = child else {
            continue;
        };
        if dd.name != "dd" {
            continue;
        }
        for span_child in &dd.children {
            if let XmlPart::Element(span) = span_child
                && span.name == "span"
            {
                spans.push(span);
            }
        }
    }

    for span in spans {
        let Some(time_value) = span.attribute("data-time") else {
            error_count += 1;
            continue;
        };
        let Ok(start_ms) = time_value.trim().parse::<f64>() else {
            error_count += 1;
            continue;
        };
        let inner = inner_text(span);
        let start = TimeCode::new(start_ms);
        let duration = optimal_display_milliseconds(&inner, 15.0);
        let end = TimeCode::new(start_ms + duration);
        let text = auto_break_line(&inner);
        subtitle
            .paragraphs
            .push(Paragraph::new(0, text, start, end));
    }

    subtitle.paragraphs.sort_by(|a, b| {
        a.start_time
            .total_milliseconds()
            .partial_cmp(&b.start_time.total_milliseconds())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for index in 0..subtitle.paragraphs.len().saturating_sub(1) {
        let next_start = subtitle.paragraphs[index + 1]
            .start_time
            .total_milliseconds();
        let end = subtitle.paragraphs[index].end_time.total_milliseconds();
        if next_start <= end {
            subtitle.paragraphs[index].end_time = TimeCode::new(next_start - 1.0);
        }
    }
    renumber(subtitle);
    error_count
}

fn auto_break_line(text: &str) -> String {
    // Approximation of Utilities.AutoBreakLine at the default 43-character
    // line length: short text is trimmed, longer single lines break near the
    // middle space. The C# HTML-tag/dialog balancing is not reproduced.
    const MAX_LENGTH: usize = 43;
    const MERGE_LINES_SHORTER_THAN: usize = 33;

    if text.len() < 3 {
        return text.to_string();
    }
    let replaced = text.replace('\u{00A0}', " ");
    if !replaced.contains(' ') && !replaced.contains('\n') {
        return text.to_string();
    }

    let mut single_line = replaced
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', " ");
    while single_line.contains("  ") {
        single_line = single_line.replace("  ", " ");
    }
    single_line = single_line.trim().to_string();

    if single_line.chars().count() < MERGE_LINES_SHORTER_THAN {
        return single_line;
    }

    let chars: Vec<char> = single_line.chars().collect();
    if chars.len() <= MAX_LENGTH {
        // C# still balances a 33..43 character line over two rows; approximate
        // that split near the middle space.
        if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
            let left: String = chars[..split_at].iter().collect();
            let right: String = chars[split_at + 1..].iter().collect();
            return format!(
                "{}\n{}",
                left.trim_end_matches(' '),
                right.trim_start_matches(' ')
            );
        }
        return single_line;
    }

    if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
        let left: String = chars[..split_at].iter().collect();
        let right: String = chars[split_at + 1..].iter().collect();
        return format!(
            "{}\n{}",
            left.trim_end_matches(' '),
            right.trim_start_matches(' ')
        );
    }
    single_line
}

fn nearest_space(chars: &[char], middle: usize) -> Option<usize> {
    for offset in 0..=middle {
        let left = middle.checked_sub(offset)?;
        if chars.get(left) == Some(&' ') {
            return Some(left);
        }
        let right = middle.checked_add(offset)?;
        if chars.get(right) == Some(&' ') {
            return Some(right);
        }
    }
    None
}

// --- Small strict XML reader for DlDd -------------------------------------

#[derive(Debug)]
struct XmlElement {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<XmlPart>,
}

#[derive(Debug)]
enum XmlPart {
    Element(XmlElement),
    Text(String),
}

impl XmlElement {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

fn inner_text(element: &XmlElement) -> String {
    let mut out = String::new();
    for part in &element.children {
        match part {
            XmlPart::Text(text) => out.push_str(text),
            XmlPart::Element(child) => out.push_str(&inner_text(child)),
        }
    }
    out
}

fn is_xml_space(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

fn is_xml_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

fn normalize_xml_input(input: &str) -> Option<String> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                output.push('\n');
            }
            other => {
                if !is_xml_char(other) {
                    return None;
                }
                output.push(other);
            }
        }
    }
    Some(output)
}

fn decode_xml_entities(raw: &str, attribute: bool) -> Result<String, ()> {
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        output.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';').ok_or(())?;
        let entity = &after[..semi];
        let decoded = if let Some(numeric) = entity.strip_prefix('#') {
            let value = if let Some(hex) = numeric.strip_prefix('x') {
                if hex.is_empty() {
                    return Err(());
                }
                u32::from_str_radix(hex, 16).map_err(|_| ())?
            } else {
                if numeric.is_empty() || !numeric.chars().all(|c| c.is_ascii_digit()) {
                    return Err(());
                }
                numeric.parse::<u32>().map_err(|_| ())?
            };
            char::from_u32(value)
                .filter(|c| is_xml_char(*c))
                .ok_or(())?
        } else {
            match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => return Err(()),
            }
        };
        output.push(decoded);
        rest = &after[semi + 1..];
    }
    output.push_str(rest);
    if attribute {
        for ch in output.chars() {
            if ch == '<' {
                return Err(());
            }
        }
    }
    Ok(output)
}

struct XmlReader<'a> {
    source: &'a str,
    pos: usize,
    depth: usize,
}

impl<'a> XmlReader<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            pos: 0,
            depth: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn skip_ws(&mut self) -> bool {
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if is_xml_space(ch) {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        self.pos > start
    }

    fn consume(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest().strip_prefix(token) {
            self.pos = self.source.len() - rest.len();
            true
        } else {
            false
        }
    }

    fn skip_comment(&mut self) -> Result<(), ()> {
        if !self.consume("<!--") {
            return Err(());
        }
        let rest = self.rest();
        let end = rest.find("-->").ok_or(())?;
        if rest[..end].contains("--") {
            return Err(());
        }
        self.pos += end + 3;
        Ok(())
    }

    fn skip_pi(&mut self) -> Result<(), ()> {
        if !self.consume("<?") {
            return Err(());
        }
        let rest = self.rest();
        let end = rest.find("?>").ok_or(())?;
        if rest[..end].trim().is_empty() {
            return Err(());
        }
        self.pos += end + 2;
        Ok(())
    }

    fn skip_doctype(&mut self) -> Result<(), ()> {
        if !self.consume("<!DOCTYPE") {
            return Err(());
        }
        let mut quote: Option<char> = None;
        let mut bracket_depth = 0usize;
        while let Some(ch) = self.rest().chars().next() {
            self.pos += ch.len_utf8();
            match quote {
                Some(q) if ch == q => quote = None,
                Some(_) => {}
                None if ch == '"' || ch == '\'' => quote = Some(ch),
                None if ch == '[' => bracket_depth += 1,
                None if ch == ']' => bracket_depth = bracket_depth.saturating_sub(1),
                None if ch == '>' && bracket_depth == 0 => return Ok(()),
                None => {}
            }
        }
        Err(())
    }

    fn skip_prolog(&mut self) -> Result<(), ()> {
        loop {
            self.skip_ws();
            if self.starts_with("<!--") {
                self.skip_comment()?;
            } else if self.starts_with("<?") {
                self.skip_pi()?;
            } else if self.starts_with("<!DOCTYPE") {
                self.skip_doctype()?;
            } else {
                return Ok(());
            }
        }
    }

    fn parse_name(&mut self) -> Result<String, ()> {
        let start = self.pos;
        for ch in self.rest().chars() {
            if is_xml_space(ch) || matches!(ch, '/' | '>' | '=' | '<') {
                break;
            }
            self.pos += ch.len_utf8();
        }
        if self.pos == start {
            return Err(());
        }
        let name = &self.source[start..self.pos];
        let first = name.chars().next().ok_or(())?;
        if first.is_ascii_digit() || first == '-' || first == '.' {
            return Err(());
        }
        Ok(name.to_string())
    }

    fn parse_element(&mut self) -> Result<XmlElement, ()> {
        if self.depth > 256 || !self.consume("<") || self.starts_with("/") {
            return Err(());
        }
        self.depth += 1;
        let name = self.parse_name()?;
        let mut attributes: Vec<(String, String)> = Vec::new();
        let self_closing;
        loop {
            let had_space = self.skip_ws();
            if self.consume("/>") {
                self_closing = true;
                break;
            }
            if self.consume(">") {
                self_closing = false;
                break;
            }
            if !had_space {
                return Err(());
            }
            let attr_name = self.parse_name()?;
            if attributes
                .iter()
                .any(|(existing, _)| existing == &attr_name)
            {
                return Err(());
            }
            self.skip_ws();
            if !self.consume("=") {
                return Err(());
            }
            self.skip_ws();
            let Some(quote) = self.rest().chars().next() else {
                return Err(());
            };
            if quote != '"' && quote != '\'' {
                return Err(());
            }
            self.pos += 1;
            let rest = self.rest();
            let end = rest.find(quote).ok_or(())?;
            let raw = &rest[..end];
            if raw.contains('<') {
                return Err(());
            }
            let value = decode_xml_entities(raw, true)?;
            self.pos += end + 1;
            attributes.push((attr_name, value));
        }
        self.depth = self.depth.saturating_sub(1);

        let mut children = Vec::new();
        if self_closing {
            return Ok(XmlElement {
                name,
                attributes,
                children,
            });
        }

        loop {
            if self.rest().is_empty() {
                return Err(());
            }
            if self.starts_with("</") {
                self.pos += 2;
                let closing = self.parse_name()?;
                self.skip_ws();
                if !self.consume(">") || closing != name {
                    return Err(());
                }
                break;
            }
            if self.starts_with("<!--") {
                self.skip_comment()?;
            } else if self.starts_with("<?") {
                self.skip_pi()?;
            } else if self.starts_with("<![CDATA[") {
                self.pos += "<![CDATA[".len();
                let rest = self.rest();
                let end = rest.find("]]>").ok_or(())?;
                children.push(XmlPart::Text(rest[..end].to_string()));
                self.pos += end + 3;
            } else if self.starts_with("<!") || self.starts_with("</") {
                return Err(());
            } else if self.starts_with("<") {
                children.push(XmlPart::Element(self.parse_element()?));
            } else {
                let rest = self.rest();
                let end = rest.find('<').unwrap_or(rest.len());
                let raw = &rest[..end];
                if raw.contains("]]>") {
                    return Err(());
                }
                let text = decode_xml_entities(raw, false)?;
                children.push(XmlPart::Text(text));
                self.pos += end;
            }
        }

        Ok(XmlElement {
            name,
            attributes,
            children,
        })
    }

    fn skip_trailing(&mut self) -> Result<(), ()> {
        loop {
            self.skip_ws();
            if self.starts_with("<!--") {
                self.skip_comment()?;
            } else if self.starts_with("<?") {
                self.skip_pi()?;
            } else if self.rest().is_empty() {
                return Ok(());
            } else {
                return Err(());
            }
        }
    }
}

fn parse_xml_document(input: &str) -> Option<XmlElement> {
    let normalized = normalize_xml_input(input)?;
    let mut reader = XmlReader::new(&normalized);
    reader.skip_prolog().ok()?;
    let root = reader.parse_element().ok()?;
    reader.skip_trailing().ok()?;
    Some(root)
}

// ===========================================================================
// DigiBeta (.txt)
// ===========================================================================

/// DigiBeta (.txt) - C# `DigiBeta`.
///
/// Frame-based format: `HH MM SS FF<TAB>HH MM SS FF<TAB>text`, using the
/// default 23.976 fps frame rate.
#[derive(Debug, Default)]
pub struct DigiBeta;

const DIGIBETA_DIGIT_POSITIONS: [usize; 16] =
    [0, 1, 3, 4, 6, 7, 9, 10, 12, 13, 15, 16, 18, 19, 21, 22];
const DIGIBETA_SPACE_POSITIONS: [usize; 6] = [2, 5, 8, 14, 17, 20];
const DIGIBETA_TAB_POSITIONS: [usize; 2] = [11, 23];

impl DigiBeta {
    fn is_time_line(line: &str) -> bool {
        let bytes = line.as_bytes();
        if bytes.len() < 24 {
            return false;
        }
        DIGIBETA_DIGIT_POSITIONS
            .iter()
            .all(|&index| bytes[index].is_ascii_digit())
            && DIGIBETA_SPACE_POSITIONS
                .iter()
                .all(|&index| bytes[index] == b' ')
            && DIGIBETA_TAB_POSITIONS
                .iter()
                .all(|&index| bytes[index] == b'\t')
    }
}

fn decode_digibeta_time(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)? as f64
        + milliseconds;
    if total.is_finite() {
        Some(TimeCode::new(total))
    } else {
        None
    }
}

fn encode_digibeta_time(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02} {minutes:02} {seconds:02} {frames:02}")
}

impl SubtitleFormat for DigiBeta {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "DigiBeta"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| Self::is_time_line(line) && line.len() > 24)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            if !Self::is_time_line(line) || line.len() <= 24 {
                continue;
            }
            let start_parts: Vec<&str> = line[..11]
                .split(' ')
                .filter(|part| !part.is_empty())
                .collect();
            if start_parts.len() != 4 {
                continue;
            }
            let Some(start) = decode_digibeta_time(&start_parts) else {
                continue;
            };
            let end_parts: Vec<&str> = line[12..23]
                .split(' ')
                .filter(|part| !part.is_empty())
                .collect();
            let Some(end) = decode_digibeta_time(&end_parts) else {
                continue;
            };
            let text = line[24..].trim().replace('\t', NEWLINE);
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, end));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut lines = Vec::with_capacity(subtitle.paragraphs.len());
        for paragraph in &subtitle.paragraphs {
            let start = encode_digibeta_time(&paragraph.start_time);
            let end = encode_digibeta_time(&paragraph.end_time);
            let text = paragraph.text.replace(NEWLINE, "\t");
            lines.push(format!("{start}\t{end}\t{text}"));
        }
        Ok(lines.join(NEWLINE).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;

    fn paragraph_texts(subtitle: &Subtitle) -> Vec<&str> {
        subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect()
    }

    // --- Cmaft tests ---

    fn mp4_box(name: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let size = (payload.len() + 8) as u32;
        let mut out = Vec::with_capacity(size as usize);
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(payload);
        out
    }

    fn mvhd_box(time_scale: u32) -> Vec<u8> {
        let mut payload = vec![0u8; 20];
        payload[12..16].copy_from_slice(&time_scale.to_be_bytes());
        mp4_box(b"mvhd", &payload)
    }

    fn mdhd_box(time_scale: u32) -> Vec<u8> {
        let mut payload = vec![0u8; 24];
        payload[12..16].copy_from_slice(&time_scale.to_be_bytes());
        mp4_box(b"mdhd", &payload)
    }

    fn tfhd_box(default_duration: Option<u32>) -> Vec<u8> {
        let mut payload = Vec::new();
        let flags: u32 = if default_duration.is_some() { 0x8 } else { 0 };
        payload.extend_from_slice(&flags.to_be_bytes());
        payload.extend_from_slice(&1u32.to_be_bytes());
        if let Some(duration) = default_duration {
            payload.extend_from_slice(&duration.to_be_bytes());
        }
        mp4_box(b"tfhd", &payload)
    }

    fn tfdt_box_v0(base_media_decode_time: u32) -> Vec<u8> {
        let mut payload = vec![0u8; 8];
        payload[4..8].copy_from_slice(&base_media_decode_time.to_be_bytes());
        mp4_box(b"tfdt", &payload)
    }

    fn trun_box(flags: u32, durations: &[u32]) -> Vec<u8> {
        let mut payload = Vec::new();
        let version_and_flags = flags & 0x00FF_FFFF;
        payload.extend_from_slice(&version_and_flags.to_be_bytes());
        payload.extend_from_slice(&(durations.len() as u32).to_be_bytes());
        for duration in durations {
            payload.extend_from_slice(&duration.to_be_bytes());
        }
        mp4_box(b"trun", &payload)
    }

    fn sample_cmaf_bytes() -> Vec<u8> {
        let mdia = mp4_box(b"mdia", &mdhd_box(1_000));
        let trak = mp4_box(b"trak", &mdia);
        let mut moov_payload = mvhd_box(90_000);
        moov_payload.extend_from_slice(&trak);
        let moov = mp4_box(b"moov", &moov_payload);

        let tfhd = tfhd_box(None);
        let tfdt = tfdt_box_v0(1_000);
        let trun = trun_box(0x100, &[2_000]);
        let mut traf_payload = tfdt;
        traf_payload.extend_from_slice(&tfhd);
        traf_payload.extend_from_slice(&trun);
        let traf = mp4_box(b"traf", &traf_payload);
        let moof = mp4_box(b"moof", &traf);

        let payl = mp4_box(b"payl", b"Line one\r\nLine two ");
        let sttg = mp4_box(b"sttg", b"align:start");
        let mut vttc_payload = payl;
        vttc_payload.extend_from_slice(&sttg);
        let vttc = mp4_box(b"vttc", &vttc_payload);
        let mdat = mp4_box(b"mdat", &vttc);

        let mut file = moov;
        file.extend_from_slice(&moof);
        file.extend_from_slice(&mdat);
        file
    }

    #[test]
    fn cmaft_parses_moov_track_timescale_and_payl() {
        let bytes = sample_cmaf_bytes();
        let mut subtitle = Subtitle::empty();
        Cmaft
            .load_subtitle_bytes(&mut subtitle, &bytes, "sample.cmft")
            .expect("load");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Line one\nLine two");
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds() - 1_000.0).abs() < 1e-9);
        assert!((subtitle.paragraphs[0].end_time.total_milliseconds() - 3_000.0).abs() < 1e-9);
    }

    #[test]
    fn cmaft_detection_requires_extension_and_cues() {
        let bytes = sample_cmaf_bytes();
        assert!(Cmaft.is_mine_bytes(&bytes, "sample.cmft"));
        assert!(Cmaft.is_mine_bytes(&bytes, "SAMPLE.CMFT"));
        assert!(!Cmaft.is_mine_bytes(&bytes, "sample.mp4"));
        assert!(!Cmaft.is_mine_bytes(&bytes, ""));
        assert!(!Cmaft.is_mine_bytes(b"not a cmaf file", "sample.cmft"));
    }

    #[test]
    fn cmaft_vtte_keeps_payload_alignment_and_tfhd_supplies_default_duration() {
        let mdia = mp4_box(b"mdia", &mdhd_box(1_000));
        let trak = mp4_box(b"trak", &mdia);
        let moov_payload = [mvhd_box(1_000), trak].concat();
        let moov = mp4_box(b"moov", &moov_payload);

        // One sample with no per-sample fields: the tfhd default fills its duration.
        let trun = trun_box(0, &[0]);
        let mut traf_payload = tfdt_box_v0(0);
        traf_payload.extend_from_slice(&tfhd_box(Some(1_500)));
        traf_payload.extend_from_slice(&trun);
        let traf = mp4_box(b"traf", &traf_payload);
        let moof = mp4_box(b"moof", &traf);

        let mut vttc_payload = mp4_box(b"payl", b"First");
        let first_vttc = mp4_box(b"vttc", &vttc_payload);
        vttc_payload = mp4_box(b"payl", b"Second");
        let second_vttc = mp4_box(b"vttc", &vttc_payload);
        let vtte = mp4_box(b"vtte", &[]);
        let mdat = mp4_box(b"mdat", &[first_vttc, vtte, second_vttc].concat());

        let bytes = [moov, moof, mdat].concat();
        let mut subtitle = Subtitle::empty();
        Cmaft
            .load_subtitle_bytes(&mut subtitle, &bytes, "sample.cmft")
            .expect("load");
        assert_eq!(paragraph_texts(&subtitle), vec!["First"]);
        assert_eq!(subtitle.paragraphs[0].number, 1);
    }

    #[test]
    fn cmaft_mvhd_fallback_and_negative_time_offset_wrap() {
        let mut moov_payload = mvhd_box(1_000);
        let mut mdhd = mdhd_box(0);
        // Invalid/zero mdhd timescale falls back to mvhd.
        mdhd[20..24].copy_from_slice(&0u32.to_be_bytes());
        moov_payload.extend_from_slice(&mp4_box(b"trak", &mp4_box(b"mdia", &mdhd)));
        let moov = mp4_box(b"moov", &moov_payload);

        let mut trun_payload = Vec::new();
        // version 1, flags: duration + time offset
        trun_payload.extend_from_slice(&0x0100_0900u32.to_be_bytes());
        trun_payload.extend_from_slice(&1u32.to_be_bytes());
        trun_payload.extend_from_slice(&500u32.to_be_bytes());
        trun_payload.extend_from_slice(&(-200i32).to_be_bytes());
        let trun = mp4_box(b"trun", &trun_payload);
        let mut traf_payload = tfdt_box_v0(1_000);
        traf_payload.extend_from_slice(&tfhd_box(None));
        traf_payload.extend_from_slice(&trun);
        let moof = mp4_box(b"moof", &mp4_box(b"traf", &traf_payload));

        let mdat = mp4_box(b"mdat", &mp4_box(b"vttc", &mp4_box(b"payl", b"Offset")));
        let bytes = [moov, moof, mdat].concat();
        let mut subtitle = Subtitle::empty();
        Cmaft
            .load_subtitle_bytes(&mut subtitle, &bytes, "sample.cmft")
            .expect("load");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Offset");
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds() - 800.0).abs() < 1e-9);
        assert!((subtitle.paragraphs[0].end_time.total_milliseconds() - 1_300.0).abs() < 1e-9);
    }

    #[test]
    fn cmaft_rejects_bad_box_size_without_panicking() {
        let bytes = [0u8, 0, 0, 4, b'm', b'o', b'o', b'f'];
        let mut subtitle = Subtitle::empty();
        Cmaft
            .load_subtitle_bytes(&mut subtitle, &bytes, "bad.cmft")
            .expect("malformed load stays safe");
        assert!(subtitle.paragraphs.is_empty());
        assert!(!Cmaft.is_mine_bytes(&bytes, "bad.cmft"));
    }

    #[test]
    fn cmaft_refuses_write() {
        let result = Cmaft.to_bytes(&Subtitle::empty());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    // --- DlDd tests ---

    #[test]
    fn dldd_detection_positive_negative() {
        let fmt = DlDd;
        let positive = "<dl><dd><span data-time=\"1000\">Hello</span></dd></dl>";
        let negative_srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        assert!(fmt.is_mine(&split_lines(positive), "a.htm"));
        assert!(!fmt.is_mine(&split_lines(negative_srt), "a.htm"));
        let malformed = "<dl><dd><span data-time=\"1000\">Hello</dd></dl>";
        assert!(!fmt.is_mine(&split_lines(malformed), "a.htm"));
    }

    #[test]
    fn dldd_loads_inner_text_entities_cdata_and_optimal_duration() {
        let fmt = DlDd;
        let input = concat!(
            "<dl>",
            "<dd><span data-time=\"1000\">Line <b>one</b></span></dd>",
            "<dd><span data-time=\"2500\"><![CDATA[Line <two> & more]]></span></dd>",
            "<dd><span data-time=\"9000\">Tom &amp; Jerry&#160;</span></dd>",
            "</dl>"
        );
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &split_lines(input), "a.htm")
            .expect("load");
        assert_eq!(
            paragraph_texts(&sub),
            vec!["Line one", "Line <two> & more", "Tom & Jerry"]
        );
        let expected_duration = optimal_display_milliseconds("Line one", 15.0);
        assert!(
            (sub.paragraphs[0].end_time.total_milliseconds() - (1_000.0 + expected_duration)).abs()
                < 1e-9
        );
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn dldd_overlap_trims_previous_end_and_sorts() {
        let fmt = DlDd;
        let input = "<dl>\
            <dd><span data-time=\"5000\">Later</span></dd>\
            <dd><span data-time=\"1000\">Earlier</span></dd>\
            <dd><span data-time=\"1200\">Next</span></dd>\
            </dl>";
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &split_lines(input), "a.htm")
            .expect("load");
        assert_eq!(paragraph_texts(&sub), vec!["Earlier", "Next", "Later"]);
        assert_eq!(sub.paragraphs[0].number, 1);
        assert_eq!(sub.paragraphs[1].number, 2);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 1_199.0).abs() < 1e-9);
    }

    #[test]
    fn dldd_malformed_xml_and_bad_spans_count_as_errors_and_keep_safe() {
        let fmt = DlDd;
        let malformed = "<dl><dd><span data-time=\"1000\">Hello</dd></dl>";
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &split_lines(malformed), "a.htm")
            .expect("load");
        assert!(sub.paragraphs.is_empty());

        let some_bad_spans = concat!(
            "<dl>",
            "<dd><span data-time=\"not-a-number\">Bad</span></dd>",
            "<dd><span>No attribute</span></dd>",
            "<dd><span data-time=\"1000\">Good</span></dd>",
            "</dl>"
        );
        let mut sub = Subtitle::empty();
        let mut lines = split_lines(some_bad_spans);
        lines.push(String::new());
        fmt.load_subtitle(&mut sub, &lines, "a.htm").expect("load");
        assert_eq!(paragraph_texts(&sub), vec!["Good"]);
        assert_eq!(sub.paragraphs.len(), 1);
        assert!(
            fmt.load_subtitle(&mut Subtitle::empty(), &lines, "a.htm")
                .is_ok()
        );
    }

    #[test]
    fn dldd_refuses_write() {
        let result = DlDd.to_text(&Subtitle::empty(), "test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    // --- DigiBeta tests ---

    #[test]
    fn digibeta_detection_positive_negative() {
        let fmt = DigiBeta;
        let positive = "00 01 37 23\t00 01 42 01\tHello world";
        let negative = "00:00:01,000 --> 00:00:02,000\nHello\n";
        assert!(fmt.is_mine(&split_lines(positive), "a.txt"));
        assert!(!fmt.is_mine(&split_lines(negative), "a.txt"));
        assert!(!fmt.is_mine(&split_lines("00 01 37 23\t00 01 42 01\t"), "a.txt"));
    }

    #[test]
    fn digibeta_load_assert() {
        let fmt = DigiBeta;
        let input = "00 01 00 00\t00 01 05 00\tHello world\tSecond line here";
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &split_lines(input), "a.txt")
            .expect("load");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello world\nSecond line here");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 60_000.0).abs() < 1e-9);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 65_000.0).abs() < 1e-9);
    }

    #[test]
    fn digibeta_round_trip_and_empty_load_is_ok() {
        let fmt = DigiBeta;
        let input = "00 01 00 00\t00 01 05 00\tHello world\tSecond line here";
        let mut sub1 = Subtitle::empty();
        fmt.load_subtitle(&mut sub1, &split_lines(input), "a.txt")
            .expect("load");

        let written = fmt.to_text(&sub1, "test".to_string()).expect("write");
        assert_eq!(
            written,
            "00 01 00 00\t00 01 05 00\tHello world\tSecond line here"
        );

        let mut sub2 = Subtitle::empty();
        fmt.load_subtitle(&mut sub2, &split_lines(&written), "a.txt")
            .expect("load");
        assert_eq!(sub1.paragraphs.len(), sub2.paragraphs.len());
        assert_eq!(sub1.paragraphs[0].text, sub2.paragraphs[0].text);

        let mut empty = Subtitle::empty();
        fmt.load_subtitle(&mut empty, &[], "empty.txt")
            .expect("empty load is not an error");
        assert!(empty.paragraphs.is_empty());
    }
}
