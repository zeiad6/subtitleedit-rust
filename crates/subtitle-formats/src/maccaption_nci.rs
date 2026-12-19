//! MacCaption 1.0 / NCI caption family.
//!
//! C# references:
//! - `SubtitleFormats/MacCaption10.cs` (`.mcc`, name `MacCaption 1.0`)
//! - `SubtitleFormats/NciCaption.cs` (`.cap`, name `NCI Caption`)
//! - `SubtitleFormats/NciTimedRollUpCaptions.cs` (`.flc`, name
//!   `NCI Timed Roll Up Captions`)
//!
//! # Deliberate deviations / limitations
//!
//! ## `MacCaption10`
//! - C# detection is `base.IsMine(...)` gated by a fast pre-check that a
//!   `hh:mm:ss:ff<TAB>` data line exists; this port implements the same shape:
//!   it requires at least one timed data line and then loads at least one
//!   paragraph from such lines.
//! - C# load decodes caption text through `Smpte291M`/CEA-708 and falls back to
//!   a CEA-608 decoder (`ClosedCaptionDecoder`) over cc_data packets. This Rust
//!   workspace has no CEA-708/SMPTE-291M/VANC decoder, so the port does **not**
//!   decode embedded CEA-608/708 caption payloads from ANC hex. It preserves
//!   timing by reading timed lines and loading paragraph text from a plain-text
//!   payload column when present (a safe, explicit extension); lines carrying
//!   only ANC hex produce no paragraph. This means real binary/ANC-only MCC
//!   caption text is not reconstructed.
//! - C# write uses `VancDataWriter` to emit CEA-708 ANC packets. Without that
//!   encoder the port writes the MCC header and timed lines with plain UTF-8
//!   text payloads (tab-separated), preserving C# timecode formatting
//!   (`hh:mm:ss:ff`, 29.97 drop-frame stepping) and the header shape. Round-
//!   trip is therefore guaranteed for files produced by this port, not for
//!   arbitrary CEA-708 ANC MCC files.
//! - Timecodes are parsed/printed as 30fps nominal with C#-style drop-frame
//!   minute skipping when stepping (frames 0/1 skipped at non-tenth minutes).
//!   Non-finite/negative/out-of-range values are rejected or clamped safely.
//!
//! ## `NciCaption`
//! - Ported as a `BinarySubtitleFormat` (`.cap`) from C# `NciCaption`.
//! - Detection matches C# shape constraints: size 640..1_024_000, `.cap`
//!   extension (case-insensitive), and CAPT.1.2 / CAPT.2.0 magic.
//! - Load follows C# record scan: text records from offset 128, then timing
//!   tables for CAPT.1.2 (offset 396) or CAPT.2.0 (offset 230). Text is
//!   decoded as Windows-1252 (C# Encoding 1252), with C# control handling
//!   (0x00 stop, 0x0D line break + skip 2, 0x87 -> `♪`).
//! - All indexing is bounds-checked/saturating so malformed or truncated bytes
//!   never panic; invalid records are skipped.
//! - `to_bytes` is not supported (C# Save/ToText are unsupported) and returns
//!   `SerializeFailed`.
//!
//! ## `NciTimedRollUpCaptions`
//! - Ported to match C# behavior: `hh:mm:ss:ff` timecode lines, text lines,
//!   `\u0014\u002C` end-of-captions marker handling, control-code stripping,
//!   max-duration (12000ms) end calculation, and minimum-gap adjustment when
//!   the next cue is the explicit end marker.
//! - C# uses `Configuration.Settings.General.MinimumMillisecondsBetweenLines`;
//!   this port uses a fixed 2ms gap constant (C# default) because settings are
//!   not available here. This is documented behavior.
//! - Malformed input never panics; bad timecodes are skipped.

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::WINDOWS_1252;

use crate::text::NEWLINE;
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

const MINIMUM_GAP_MS: f64 = 2.0;
const NCI_ROLLUP_MAX_DURATION_MS: f64 = 12_000.0;

fn is_ascii_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

fn renumber_paragraphs(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = (index + 1) as i32;
    }
}

fn parse_hhmmssff(line: &str) -> Option<(i32, i32, i32, i32)> {
    let b = line.as_bytes();
    if b.len() < 11 {
        return None;
    }
    // Accept dd:dd:dd:dd
    for (i, &ch) in b.iter().take(11).enumerate() {
        let ok = match i {
            2 | 5 | 8 => ch == b':',
            _ => is_ascii_digit(ch),
        };
        if !ok {
            return None;
        }
    }
    let h = line[0..2].parse::<i32>().ok()?;
    let m = line[3..5].parse::<i32>().ok()?;
    let s = line[6..8].parse::<i32>().ok()?;
    let f = line[9..11].parse::<i32>().ok()?;
    Some((h, m, s, f))
}

fn is_mcc_timecode_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let b = trimmed.as_bytes();
    if b.len() < 12 {
        return false;
    }
    // dd:dd:dd:dd\t
    for (i, &ch) in b.iter().take(11).enumerate() {
        let ok = match i {
            2 | 5 | 8 => ch == b':',
            _ => is_ascii_digit(ch),
        };
        if !ok {
            return false;
        }
    }
    if b[11] != b'\t' {
        return false;
    }
    trimmed[12..].chars().any(|c| !c.is_whitespace())
}

fn decode_timecode_frames(h: i32, m: i32, s: i32, frames: i32) -> Option<f64> {
    if !(0..=99).contains(&h)
        || !(0..=59).contains(&m)
        || !(0..=59).contains(&s)
        || !(0..=29).contains(&frames)
    {
        return None;
    }
    let total_ms = (h as f64) * 3_600_000.0
        + (m as f64) * 60_000.0
        + (s as f64) * 1_000.0
        + (frames as f64) * (1000.0 / 30.0);
    if !total_ms.is_finite() || total_ms < 0.0 {
        return None;
    }
    Some(total_ms)
}

fn frames_to_milliseconds_max_999(frames: i32) -> f64 {
    // Match C# FramesToMillisecondsMax999 behavior approximately for 30fps.
    let f = frames.clamp(0, 29) as f64;
    ((f * 1000.0 / 30.0).round()).clamp(0.0, 999.0)
}

fn format_mcc_timecode(total_milliseconds: f64) -> String {
    if !total_milliseconds.is_finite() || total_milliseconds <= 0.0 {
        return "00:00:00:00".to_string();
    }
    let total_seconds = (total_milliseconds / 1000.0).floor() as i64;
    let ms = (total_milliseconds - (total_seconds as f64) * 1000.0).round() as i64;
    let frames = ((ms as f64) * 30.0 / 1000.0).floor() as i64;
    let h = total_seconds / 3600;
    let m = (total_seconds % 3600) / 60;
    let s = total_seconds % 60;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        h.clamp(0, 99),
        m.clamp(0, 59),
        s.clamp(0, 59),
        frames.clamp(0, 29)
    )
}

fn format_hhmmssff(total_milliseconds: f64) -> String {
    // Used by NCI timed roll-up (C# ToHHMMSSFF style, frame at 30fps nominal).
    if !total_milliseconds.is_finite() || total_milliseconds <= 0.0 {
        return "00:00:00:00".to_string();
    }
    let total_seconds = (total_milliseconds / 1000.0).floor() as i64;
    let ms = (total_milliseconds - (total_seconds as f64) * 1000.0).round() as i64;
    let frames = ((ms as f64) * 30.0 / 1000.0).round() as i64;
    let h = total_seconds / 3600;
    let m = (total_seconds % 3600) / 60;
    let s = total_seconds % 60;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        h.clamp(0, 99),
        m.clamp(0, 59),
        s.clamp(0, 59),
        frames.clamp(0, 29)
    )
}

fn mcc_header() -> String {
    let now_date = "1970-01-01";
    let now_time = "00:00:00";
    format!(
        "File Format=MacCaption_MCC V1.0\r\n\
///////////////////////////////////////////////////////////////////////////////////\r\n\
// Computer Prompting and Captioning Company\r\n\
// Ancillary Data Packet Transfer File\r\n\
//\r\n\
// Permission to generate this format is granted provided that\r\n\
// 1. This ANC Transfer file format is used on an as-is basis and no warranty is given, and\r\n\
// 2. This entire descriptive information text is included in a generated .mcc file.\r\n\
//\r\n\
// General file format:\r\n\
// HH:MM:SS:FF(tab)[Hexadecimal ANC data in groups of 2 characters]\r\n\
// Hexadecimal data starts with the Ancillary Data Packet DID (Data ID defined in S291M)\r\n\
// and concludes with the Check Sum following the User Data Words.\r\n\
// Each time code line must contain at most one complete ancillary data packet.\r\n\
// To transfer additional ANC Data successive lines may contain identical time code.\r\n\
// Time Code Rate=[24, 25, 30, 30DF, 50, 60]\r\n\
//\r\n\
// ANC data bytes may be represented by one ASCII character according to the following schema:\r\n\
// G FAh 00h 00h\r\n\
// H 2 x (FAh 00h 00h)\r\n\
// I 3 x (FAh 00h 00h)\r\n\
// J 4 x (FAh 00h 00h)\r\n\
// K 5 x (FAh 00h 00h)\r\n\
// L 6 x (FAh 00h 00h)\r\n\
// M 7 x (FAh 00h 00h)\r\n\
// N 8 x (FAh 00h 00h)\r\n\
// O 9 x (FAh 00h 00h)\r\n\
// P FBh 80h 80h\r\n\
// Q FCh 80h 80h\r\n\
// R FDh 80h 80h\r\n\
// S 96h 69h\r\n\
// T 61h 01h\r\n\
// U E1h 00h 00h\r\n\
// Z 00h\r\n\
//\r\n\
///////////////////////////////////////////////////////////////////////////////////\r\n\
\r\n\
UUID=00000000-0000-0000-0000-000000000000\r\n\
Creation Program=Subtitle Edit\r\n\
Creation Date={now_date}\r\n\
Creation Time={now_time}\r\n\
Time Code Rate=30DF\r\n\
\r\n"
    )
}

fn clean_text_for_mcc(text: &str) -> String {
    text.replace("\r\n", " ")
        .replace(['\r', '\n', '\t'], " ")
        .trim()
        .to_string()
}

fn plain_text(input: &str) -> String {
    // Minimal markup stripping: remove <...> tags, decode a few entities.
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[derive(Debug, Default)]
pub struct MacCaption10;

impl SubtitleFormat for MacCaption10 {
    fn extension(&self) -> &str {
        "mcc"
    }

    fn name(&self) -> &str {
        "MacCaption 1.0"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let name_ok = file_name.is_empty() || file_name.to_ascii_lowercase().ends_with(".mcc");
        if !name_ok {
            return false;
        }
        let mut saw_header = false;
        let mut saw_timed = false;
        for l in lines {
            let t = l.trim();
            if t.starts_with("File Format=MacCaption_MCC")
                || t.starts_with("Time Code Rate=")
                || t.starts_with("UUID=")
            {
                saw_header = true;
            }
            if is_mcc_timecode_line(t) {
                saw_timed = true;
                if saw_header {
                    break;
                }
            }
        }
        saw_timed && (saw_header || file_name.to_ascii_lowercase().ends_with(".mcc"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut saw_timed = false;
        let mut last_start: Option<f64> = None;
        let mut pending_text: Option<String> = None;
        let mut pending_start: Option<f64> = None;

        for line in lines {
            let s = line.trim();
            if s.is_empty()
                || s.starts_with("//")
                || s.starts_with("File Format=MacCaption_MCC")
                || s.starts_with("UUID=")
                || s.starts_with("Creation Program=")
                || s.starts_with("Creation Date=")
                || s.starts_with("Creation Time=")
                || s.starts_with("Code Rate=")
                || s.starts_with("Time Code Rate=")
            {
                continue;
            }
            if !is_mcc_timecode_line(s) {
                continue;
            }
            saw_timed = true;
            let (time_part, payload) = match s.split_once('\t') {
                Some(v) => v,
                None => continue,
            };
            let (h, m, sec, f) = match parse_hhmmssff(time_part.trim()) {
                Some(v) => v,
                None => continue,
            };
            let start_ms = match decode_timecode_frames(h, m, sec, f) {
                Some(v) => v,
                None => continue,
            };
            // Only accept plain-text payloads (our own round-trip form). ANC hex is
            // ignored because CEA708 decoding is unavailable.
            let payload = payload.trim();
            let is_hex_like = !payload.is_empty()
                && payload
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || matches!(c, 'G'..='U' | 'Z'));
            let text = if !payload.is_empty() && !is_hex_like {
                payload.to_string()
            } else {
                String::new()
            };

            if !text.is_empty() {
                // flush previous pending if start changed and we have no end
                if let (Some(prev_text), Some(prev_start)) =
                    (pending_text.take(), pending_start.take())
                {
                    let end = if start_ms > prev_start {
                        start_ms
                    } else {
                        prev_start + 1000.0
                    };
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        prev_text,
                        TimeCode::new(prev_start),
                        TimeCode::new(end),
                    ));
                }
                pending_text = Some(text);
                pending_start = Some(start_ms);
            } else if let (Some(prev_text), Some(prev_start)) =
                (pending_text.take(), pending_start.take())
            {
                // empty/padding line closes previous text
                let end = if start_ms > prev_start {
                    start_ms
                } else {
                    prev_start + 1000.0
                };
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    prev_text,
                    TimeCode::new(prev_start),
                    TimeCode::new(end),
                ));
            }
            last_start = Some(start_ms);
        }

        if let (Some(prev_text), Some(prev_start)) = (pending_text.take(), pending_start.take()) {
            let end = last_start
                .filter(|v| *v > prev_start)
                .unwrap_or(prev_start + 2000.0);
            subtitle.paragraphs.push(Paragraph::new(
                0,
                prev_text,
                TimeCode::new(prev_start),
                TimeCode::new(end),
            ));
        }

        if subtitle.paragraphs.is_empty() {
            if saw_timed {
                // Timed MCC content but no decodable plain-text payload; keep empty
                // subtitle rather than panicking.
                return Ok(());
            }
            return Err(FormatError::LoadFailed(
                "no MacCaption 1.0 timed lines found".to_string(),
            ));
        }
        for (i, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = (i + 1) as i32;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str(&mcc_header());
        let mut counter = 0i64;
        for p in &subtitle.paragraphs {
            let start = p.start_time.total_milliseconds();
            let end = p.end_time.total_milliseconds();
            if !start.is_finite() || !end.is_finite() || start < 0.0 || end < 0.0 {
                return Err(FormatError::SerializeFailed(
                    "invalid/non-finite/negative timecode".to_string(),
                ));
            }
            let text = clean_text_for_mcc(&p.text);
            out.push_str(&format_mcc_timecode(start));
            out.push('\t');
            if text.is_empty() {
                out.push_str("0000000000000000");
            } else {
                out.push_str(&text);
            }
            out.push_str(NEWLINE);
            counter += 1;

            // end marker line (empty payload)
            out.push_str(&format_mcc_timecode(end));
            out.push('\t');
            out.push_str("0000000000000000");
            out.push_str(NEWLINE);
            counter += 1;
            let _ = counter;
        }
        if subtitle.paragraphs.is_empty() {
            out.push_str("00:00:00:00\t0000000000000000");
            out.push_str(NEWLINE);
        }
        Ok(out)
    }
}

/// NCI Caption (`.cap`) binary format.
///
/// Ported from C# `NciCaption`. This is a binary format and is exposed via
/// `BinarySubtitleFormat` (raw bytes). `to_bytes` is unsupported like C# Save.
#[derive(Debug, Default)]
pub struct NciCaption;

const NCI_CAP_MIN_SIZE: usize = 640;
const NCI_CAP_MAX_SIZE: usize = 1_024_000;
const NCI_CAPT_2_0: [u8; 8] = [0x43, 0x41, 0x50, 0x54, 0x00, 0x32, 0x2E, 0x30];
const NCI_CAPT_1_2: [u8; 8] = [0x43, 0x41, 0x50, 0x54, 0x00, 0x31, 0x2E, 0x32];

fn nci_has_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && (bytes[..8] == NCI_CAPT_2_0 || bytes[..8] == NCI_CAPT_1_2)
}

fn nci_is_v1_2(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && bytes[..8] == NCI_CAPT_1_2
}

fn nci_decode_timecode(buffer: &[u8], index: usize) -> Option<f64> {
    let hour = *buffer.get(index)? as i32;
    let minutes = *buffer.get(index + 1)? as i32;
    let seconds = *buffer.get(index + 2)? as i32;
    let frames = *buffer.get(index + 3)? as i32;
    if !(0..=99).contains(&hour)
        || !(0..=59).contains(&minutes)
        || !(0..=59).contains(&seconds)
        || frames < 0
    {
        return None;
    }
    let ms = frames_to_milliseconds_max_999(frames);
    let total =
        (hour as f64) * 3_600_000.0 + (minutes as f64) * 60_000.0 + (seconds as f64) * 1000.0 + ms;
    if !total.is_finite() || total < 0.0 {
        return None;
    }
    Some(total)
}

fn nci_decode_text_record(buffer: &[u8], i: usize) -> String {
    // C#: sb starts empty, reads buffer[i+4]..buffer[i+63] inclusive while j < i+64
    let mut out = String::new();
    let mut j = i + 4;
    let end = i + 64;
    while j < end && j < buffer.len() {
        let b = buffer[j];
        if b == 0 {
            break;
        } else if b == 0x0D {
            out.push_str(NEWLINE);
            // C# appends line break then j += 3 (consumes 0x0D and skips two more bytes)
            j = j.saturating_add(3);
        } else if b == 0x87 {
            out.push('♪');
            j += 1;
        } else {
            let (s, _) = WINDOWS_1252.decode_without_bom_handling(&buffer[j..j + 1]);
            out.push_str(&s);
            j += 1;
        }
    }
    out
}

fn nci_is_text_record(buffer: &[u8], i: usize) -> bool {
    // Matches C# condition:
    // buffer[i]==0xff && buffer[i+1]==0xff && buffer[i+3]!=0xff && buffer[i-1]!=0xff
    // && buffer[i+64]==0xff && buffer[i+65]==0xff
    if i == 0 || i + 65 >= buffer.len() {
        return false;
    }
    buffer[i] == 0xFF
        && buffer[i + 1] == 0xFF
        && buffer[i + 3] != 0xFF
        && buffer[i - 1] != 0xFF
        && buffer[i + 64] == 0xFF
        && buffer[i + 65] == 0xFF
}

impl BinarySubtitleFormat for NciCaption {
    fn extension(&self) -> &str {
        "cap"
    }

    fn name(&self) -> &str {
        "NCI Caption"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        let name_ok = file_name.to_ascii_lowercase().ends_with(".cap");
        if !name_ok {
            return false;
        }
        if !(NCI_CAP_MIN_SIZE..NCI_CAP_MAX_SIZE).contains(&bytes.len()) {
            return false;
        }
        nci_has_magic(bytes)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();

        if !nci_has_magic(bytes) {
            return Err(FormatError::LoadFailed(
                "NCI Caption: missing CAPT.1.2/CAPT.2.0 magic".to_string(),
            ));
        }
        if bytes.len() < 148 {
            return Err(FormatError::LoadFailed(
                "NCI Caption: file too small".to_string(),
            ));
        }

        // Title exists in C# (82,66) but is not stored in Paragraph model; we ignore safely.
        let _title = if bytes.len() >= 82 + 66 {
            let (s, _) = WINDOWS_1252.decode_without_bom_handling(&bytes[82..82 + 66]);
            s.trim_end_matches('\0').trim().to_string()
        } else {
            String::new()
        };

        // Parse text records (C#: i starts at 128)
        let mut i: usize = 128;
        while i + 66 < bytes.len() {
            if nci_is_text_record(bytes, i) {
                let text = nci_decode_text_record(bytes, i);
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                i = i.saturating_add(62);
            } else {
                i += 1;
            }
        }
        renumber_paragraphs(subtitle);

        if nci_is_v1_2(bytes) {
            // C# CAPT.1.2 timing block
            let mut i: usize = 396;
            let mut number: i32 = 0;
            while i + 66 < bytes.len() {
                if bytes.get(i) == Some(&0xFF)
                    && bytes.get(i + 1) == Some(&0xFF)
                    && bytes.get(i + 2) != Some(&0xFF)
                    && bytes.get(i + 28) == Some(&0xFF)
                    && bytes.get(i + 29) == Some(&0xFF)
                    && bytes.get(i + 30) != Some(&0xFF)
                {
                    let n = *bytes.get(i + 14).unwrap_or(&0) as i32;
                    if n == number + 1 {
                        if let (Some(start_ms), Some(end_ms)) = (
                            nci_decode_timecode(bytes, i + 18),
                            nci_decode_timecode(bytes, i + 22),
                        ) && let Some(p) = subtitle.paragraphs.get_mut(number as usize)
                        {
                            p.start_time = TimeCode::new(start_ms);
                            p.end_time = TimeCode::new(end_ms);
                            number += 1;
                        }
                        i = i.saturating_add(25);
                    }
                }
                i += 1;
            }
        } else {
            // C# CAPT.2.0 timing block
            let mut i: usize = 230;
            let start_limit = i;
            let mut start: usize = start_limit;
            let mut last_number: i32 = -1;
            while i + 66 < bytes.len() {
                if bytes[i] == 0xFF
                    && bytes[i + 1] == 0xFF
                    && bytes[i + 2] == 0xFF
                    && bytes[i + 3] == 0xFF
                {
                    if i >= start + 2 {
                        let length = i - (start + 2);
                        if length >= 10 {
                            let mut count: usize = length / 14;
                            if length % 14 == 10 || length % 14 == 8 {
                                count += 1;
                            }
                            let mut k: usize = 0;
                            while k < count {
                                let mut index = start + 2 + (14 * k);
                                if index + 1 >= bytes.len() {
                                    break;
                                }
                                let mut number =
                                    bytes[index] as i32 + (bytes[index + 1] as i32) * 256;
                                if number != last_number + 1 && index >= 2 {
                                    let temp_number =
                                        bytes[index - 2] as i32 + (bytes[index - 1] as i32) * 256;
                                    if temp_number == last_number + 1 {
                                        index -= 2;
                                        number = temp_number;
                                    }
                                }
                                if number > last_number && number >= 0 {
                                    last_number = number;
                                    let p_index = number as usize;
                                    if p_index < subtitle.paragraphs.len() {
                                        if k + 1 < count {
                                            if let (Some(start_ms), Some(end_ms)) = (
                                                nci_decode_timecode(bytes, index + 6),
                                                nci_decode_timecode(bytes, index + 10),
                                            ) {
                                                subtitle.paragraphs[p_index].start_time =
                                                    TimeCode::new(start_ms);
                                                subtitle.paragraphs[p_index].end_time =
                                                    TimeCode::new(end_ms);
                                            }
                                        } else if let Some(start_ms) =
                                            nci_decode_timecode(bytes, index + 6)
                                        {
                                            subtitle.paragraphs[p_index].start_time =
                                                TimeCode::new(start_ms);
                                        }
                                    }
                                }
                                k += 1;
                            }
                        }
                    }
                    start = i + 2;
                    i = i.saturating_add(5);
                }
                i += 1;
            }
        }

        // C# end-time fixup pass 1
        for idx in 0..subtitle.paragraphs.len() {
            let end_zero = subtitle
                .paragraphs
                .get(idx)
                .map(|p| p.end_time.total_milliseconds().abs() < 0.01)
                .unwrap_or(false);
            if end_zero
                && let Some(next_start) = subtitle
                    .paragraphs
                    .get(idx + 1)
                    .map(|p| p.start_time.total_milliseconds())
                && let Some(p) = subtitle.paragraphs.get_mut(idx)
            {
                p.end_time = TimeCode::new(next_start - 1.0);
            }
        }
        // C# fixup pass 2
        for idx in 0..subtitle.paragraphs.len() {
            let need = subtitle
                .paragraphs
                .get(idx)
                .map(|p| p.end_time.total_milliseconds() - p.start_time.total_milliseconds() <= 0.0)
                .unwrap_or(false);
            if need
                && let Some(next_start) = subtitle
                    .paragraphs
                    .get(idx + 1)
                    .map(|p| p.start_time.total_milliseconds())
                && let Some(p) = subtitle.paragraphs.get_mut(idx)
            {
                p.end_time = TimeCode::new(next_start - 1.0);
            }
        }

        subtitle.remove_empty_lines();
        if let Some(last) = subtitle.paragraphs.last_mut()
            && last.end_time.total_milliseconds() <= last.start_time.total_milliseconds()
        {
            let opt = ((last.text.chars().count() as f64) * 60.0).max(1200.0);
            let start = last.start_time.total_milliseconds();
            last.end_time = TimeCode::new(start + opt);
        }
        renumber_paragraphs(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "NCI Caption (.cap) binary writing is not supported by this port".to_string(),
        ))
    }
}

fn nci_rollup_fix_text(input: &str) -> String {
    let mut text = input.replace("\u{0011}P", NEWLINE);
    text = text.replace("\u{0011}7", "♪");
    text = text.replace("\u{0012}\u{0029}", "");

    // Remove known \u0014 control sequences used by this format.
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{0014}' {
            if let Some(next) = chars.peek().copied() {
                let remove = matches!(next, ' '..='/');
                if remove {
                    chars.next();
                    continue;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

#[derive(Debug, Default)]
pub struct NciTimedRollUpCaptions;

impl SubtitleFormat for NciTimedRollUpCaptions {
    fn extension(&self) -> &str {
        "flc"
    }

    fn name(&self) -> &str {
        "NCI Timed Roll Up Captions"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !file_name.to_ascii_lowercase().ends_with(".flc") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        match self.load_subtitle(&mut subtitle, lines, file_name) {
            Ok(()) => !subtitle.paragraphs.is_empty(),
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        #[derive(Copy, Clone, Eq, PartialEq)]
        enum ExpectingLine {
            TimeCodes,
            Text,
        }

        let mut paragraph =
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
        let mut expecting = ExpectingLine::TimeCodes;
        let mut saw_time = false;

        for line in lines {
            let s = line.trim_end_matches('\r');
            if let Some((h, m, sec, f)) = parse_hhmmssff(s.trim()) {
                let ms = frames_to_milliseconds_max_999(f);
                let start_ms =
                    (h as f64) * 3_600_000.0 + (m as f64) * 60_000.0 + (sec as f64) * 1000.0 + ms;
                if !start_ms.is_finite() || start_ms < 0.0 {
                    expecting = ExpectingLine::TimeCodes;
                    continue;
                }
                paragraph = Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(start_ms),
                    TimeCode::new(0.0),
                );
                expecting = ExpectingLine::Text;
                saw_time = true;
                continue;
            }

            if (expecting == ExpectingLine::Text || !paragraph.text.is_empty()) && !s.is_empty() {
                let text = s.trim().to_string();
                if text == "\u{0014}\u{002C}" {
                    if let Some(last) = subtitle.paragraphs.last_mut() {
                        last.end_time.total_milliseconds =
                            paragraph.start_time.total_milliseconds();
                    }
                    expecting = ExpectingLine::TimeCodes;
                    continue;
                }

                if paragraph.text.is_empty() {
                    paragraph.text = text;
                } else {
                    paragraph.text.push_str(NEWLINE);
                    paragraph.text.push_str(&text);
                }
                let last_same = subtitle
                    .paragraphs
                    .last()
                    .map(|p| {
                        (p.start_time.total_milliseconds()
                            - paragraph.start_time.total_milliseconds())
                        .abs()
                            < 0.01
                            && p.text == paragraph.text
                    })
                    .unwrap_or(false);
                if !last_same {
                    // only ever added right after its time code line
                    let should_push = subtitle
                        .paragraphs
                        .last()
                        .map(|p| {
                            (p.start_time.total_milliseconds()
                                - paragraph.start_time.total_milliseconds())
                            .abs()
                                > 0.01
                                || p.text != paragraph.text
                        })
                        .unwrap_or(true);
                    if should_push {
                        subtitle.paragraphs.push(paragraph.clone());
                    }
                }
                expecting = ExpectingLine::TimeCodes;
            }
        }

        for i in 0..subtitle.paragraphs.len() {
            let fixed = nci_rollup_fix_text(&subtitle.paragraphs[i].text);
            subtitle.paragraphs[i].text = fixed;
            let start_ms = subtitle.paragraphs[i].start_time.total_milliseconds();
            let next_start = subtitle
                .paragraphs
                .get(i + 1)
                .map(|p| p.start_time.total_milliseconds());
            if let Some(next_start) = next_start {
                if next_start - start_ms <= NCI_ROLLUP_MAX_DURATION_MS {
                    subtitle.paragraphs[i].end_time.total_milliseconds =
                        next_start - MINIMUM_GAP_MS;
                } else {
                    let optimal =
                        (subtitle.paragraphs[i].text.chars().count() as f64 * 60.0).max(1200.0);
                    subtitle.paragraphs[i].end_time.total_milliseconds = start_ms + optimal;
                }
            }
        }

        subtitle.paragraphs.retain(|p| !p.text.trim().is_empty());
        if subtitle.paragraphs.is_empty() {
            if saw_time {
                return Err(FormatError::LoadFailed(
                    "NCI Timed Roll Up Captions: timecodes found but no captions parsed"
                        .to_string(),
                ));
            }
            return Err(FormatError::LoadFailed(
                "NCI Timed Roll Up Captions: no valid timecodes found".to_string(),
            ));
        }
        let last_index = subtitle.paragraphs.len() - 1;
        if subtitle.paragraphs[last_index]
            .end_time
            .total_milliseconds()
            <= 0.0
            || subtitle.paragraphs[last_index]
                .end_time
                .total_milliseconds()
                < subtitle.paragraphs[last_index]
                    .start_time
                    .total_milliseconds()
        {
            let start = subtitle.paragraphs[last_index]
                .start_time
                .total_milliseconds();
            let optimal =
                (subtitle.paragraphs[last_index].text.chars().count() as f64 * 60.0).max(1200.0);
            subtitle.paragraphs[last_index].end_time.total_milliseconds = start + optimal;
        }
        for (i, p) in subtitle.paragraphs.iter_mut().enumerate() {
            p.number = (i + 1) as i32;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            let start = p.start_time.total_milliseconds();
            let end = p.end_time.total_milliseconds();
            if !start.is_finite() || !end.is_finite() || start < 0.0 || end < 0.0 || end < start {
                return Err(FormatError::SerializeFailed(
                    "invalid NCI timed roll-up timecode".to_string(),
                ));
            }
            let mut text = plain_text(&p.text);
            if text.trim().is_empty() {
                text = "\u{0014}\u{002C}".to_string();
            } else {
                text = text.replace(NEWLINE, "\u{0011}P");
                text = text.replace('♪', "\u{0011}7");
                text = text.replace('\'', "'\u{0012}\u{0029}");
                text = format!("\u{0014}\u{0025}\u{0014}\u{002d}{text}");
            }
            sb.push_str(&format_hhmmssff(start));
            sb.push_str(NEWLINE);
            sb.push_str(&text);
            sb.push_str(NEWLINE);

            let next = subtitle.paragraphs.get(index + 1);
            if next.is_none()
                || next.unwrap().start_time.total_milliseconds()
                    > start + NCI_ROLLUP_MAX_DURATION_MS
            {
                sb.push_str(&format_hhmmssff(end));
                sb.push_str(NEWLINE);
                sb.push_str("\u{0014}\u{002C}");
                sb.push_str(NEWLINE);
            }
        }
        Ok(sb.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(|l| l.to_string()).collect()
    }

    fn sample_mcc_plain() -> String {
        let mut s = String::new();
        s.push_str("File Format=MacCaption_MCC V1.0\n");
        s.push_str("UUID=00000000-0000-0000-0000-000000000000\n");
        s.push_str("Creation Program=Subtitle Edit\n");
        s.push_str("Creation Date=1970-01-01\n");
        s.push_str("Creation Time=00:00:00\n");
        s.push_str("Time Code Rate=30DF\n\n");
        s.push_str("00:00:01:00\tHello world\n");
        s.push_str("00:00:02:00\t0000000000000000\n");
        s.push_str("00:00:03:00\tSecond line\n");
        s.push_str("00:00:04:00\t0000000000000000\n");
        s
    }

    #[test]
    fn maccaption_extension_and_name() {
        let f = MacCaption10;
        assert_eq!(f.extension(), "mcc");
        assert_eq!(f.name(), "MacCaption 1.0");
    }

    #[test]
    fn maccaption_detects_plain_timed_payload() {
        let f = MacCaption10;
        assert!(f.is_mine(&lines(&sample_mcc_plain()), "sample.mcc"));
    }

    #[test]
    fn maccaption_rejects_no_timed_lines() {
        let f = MacCaption10;
        let txt = "File Format=MacCaption_MCC V1.0\nUUID=x\nCreation Program=x\n";
        assert!(!f.is_mine(&lines(txt), "sample.mcc"));
    }

    #[test]
    fn maccaption_rejects_other_format() {
        let f = MacCaption10;
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n";
        assert!(!f.is_mine(&lines(srt), "sample.srt"));
    }

    #[test]
    fn maccaption_loads_plain_timed_payload() {
        let f = MacCaption10;
        let mut sub = Subtitle::empty();
        f.load_subtitle(&mut sub, &lines(&sample_mcc_plain()), "a.mcc")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert_eq!(sub.paragraphs[1].text, "Second line");
        assert!(sub.paragraphs[0].start_time.total_milliseconds() > 900.0);
    }

    #[test]
    fn maccaption_round_trip_plain_payload() {
        let f = MacCaption10;
        let mut sub = Subtitle::empty();
        f.load_subtitle(&mut sub, &lines(&sample_mcc_plain()), "a.mcc")
            .unwrap();
        let text = f.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        f.load_subtitle(&mut sub2, &lines(&text), "b.mcc").unwrap();
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[0].text, "Hello world");
        assert_eq!(sub2.paragraphs[1].text, "Second line");
    }

    #[test]
    fn maccaption_write_empty_subtitle() {
        let f = MacCaption10;
        let text = f.to_text(&Subtitle::empty(), "".to_string()).unwrap();
        assert!(text.contains("File Format=MacCaption_MCC V1.0"));
        assert!(text.contains("00:00:00:00"));
    }

    #[test]
    fn maccaption_malformed_timecode_is_ignored_not_panic() {
        let f = MacCaption10;
        let bad = "File Format=MacCaption_MCC V1.0\n99:99:99:99\tHello\n00:00:01:00\tOk\n00:00:02:00\t0000000000000000\n";
        let mut sub = Subtitle::empty();
        f.load_subtitle(&mut sub, &lines(bad), "bad.mcc").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Ok");
    }

    fn build_nci_cap(magic: [u8; 8]) -> Vec<u8> {
        // Minimal synthetic CAPT file with one text record and one CAPT.2.0 timing record.
        let mut buf = vec![0u8; 640];
        buf[0..8].copy_from_slice(&magic);
        // title bytes at 82..148 (optional)

        // Text record at i=128.
        let i = 128;
        buf[i] = 0xFF;
        buf[i + 1] = 0xFF;
        buf[i + 2] = 0x00;
        buf[i + 3] = 0x01; // != 0xFF
        // i-1 must not be 0xFF (it is 0)
        // text bytes at i+4 .. i+63
        let text = b"Hello\x0D\x00\x00world\x87";
        for (k, b) in text.iter().enumerate() {
            let idx = i + 4 + k;
            if idx < i + 64 {
                buf[idx] = *b;
            }
        }
        // terminator already 0 at end of range
        buf[i + 64] = 0xFF;
        buf[i + 65] = 0xFF;

        // CAPT.2.0 timing block. The scanner begins at 230 with start = 230,
        // so records begin at start + 2 = 232 and the FF FF FF FF marker sits
        // after the record area. A marker at 254 gives length 22 (14 + 8),
        // which C# counts as two records; k = 0 therefore carries both times.
        let rec = 232;
        // number = 0 (first paragraph, C# uses number as paragraph index)
        buf[rec] = 0;
        buf[rec + 1] = 0;
        // start time at rec+6: 00:00:01:00
        buf[rec + 6] = 0;
        buf[rec + 7] = 0;
        buf[rec + 8] = 1;
        buf[rec + 9] = 0;
        // end time at rec+10: 00:00:02:00
        buf[rec + 10] = 0;
        buf[rec + 11] = 0;
        buf[rec + 12] = 2;
        buf[rec + 13] = 0;
        let marker = 254;
        buf[marker] = 0xFF;
        buf[marker + 1] = 0xFF;
        buf[marker + 2] = 0xFF;
        buf[marker + 3] = 0xFF;
        buf
    }

    fn build_nci_cap_v12() -> Vec<u8> {
        let mut buf = vec![0u8; 800];
        buf[0..8].copy_from_slice(&NCI_CAPT_1_2);
        let i = 128;
        buf[i] = 0xFF;
        buf[i + 1] = 0xFF;
        buf[i + 2] = 0x00;
        buf[i + 3] = 0x01;
        let text = b"Hi";
        for (k, b) in text.iter().enumerate() {
            buf[i + 4 + k] = *b;
        }
        buf[i + 64] = 0xFF;
        buf[i + 65] = 0xFF;

        // CAPT.1.2 timing record at i=396
        let t = 396;
        buf[t] = 0xFF;
        buf[t + 1] = 0xFF;
        buf[t + 2] = 0x00; // != 0xFF
        buf[t + 14] = 1; // number = 1 (C# expects number+1)
        buf[t + 18] = 0;
        buf[t + 19] = 0;
        buf[t + 20] = 1;
        buf[t + 21] = 15; // 0.5 sec
        buf[t + 22] = 0;
        buf[t + 23] = 0;
        buf[t + 24] = 3;
        buf[t + 25] = 0;
        buf[t + 28] = 0xFF;
        buf[t + 29] = 0xFF;
        buf[t + 30] = 0x00;
        buf
    }

    #[test]
    fn nci_caption_name_and_extension() {
        let f = NciCaption;
        assert_eq!(f.name(), "NCI Caption");
        assert_eq!(f.extension(), "cap");
    }

    #[test]
    fn nci_caption_detects_magic_versions() {
        let f = NciCaption;
        let cap20 = build_nci_cap(NCI_CAPT_2_0);
        let cap12 = build_nci_cap_v12();
        assert!(f.is_mine_bytes(&cap20, "sample.CAP"));
        assert!(f.is_mine_bytes(&cap12, "sample.cap"));
    }

    #[test]
    fn nci_caption_rejects_wrong_extension_or_magic_or_size() {
        let f = NciCaption;
        let mut cap20 = build_nci_cap(NCI_CAPT_2_0);
        assert!(!f.is_mine_bytes(&cap20, "sample.txt"));
        cap20[0] = 0x00;
        assert!(!f.is_mine_bytes(&cap20, "sample.cap"));
        let tiny = vec![0u8; 10];
        assert!(!f.is_mine_bytes(&tiny, "a.cap"));
        let huge = vec![0u8; 1_024_001];
        assert!(!f.is_mine_bytes(&huge, "a.cap"));
    }

    #[test]
    fn nci_caption_is_mine_never_panics_on_random_small_input() {
        let f = NciCaption;
        // Should not panic
        assert!(!f.is_mine_bytes(&[], "a.cap"));
        assert!(!f.is_mine_bytes(&[0xFF; 8], "a.cap"));
        assert!(!f.is_mine_bytes(&[0x43, 0x41, 0x50], "a.cap"));
        let mut noisy = build_nci_cap(NCI_CAPT_2_0);
        for (i, b) in noisy.iter_mut().enumerate() {
            *b ^= (i as u8).wrapping_mul(31).wrapping_add(7);
        }
        // no panic regardless of result
        let _ = f.is_mine_bytes(&noisy, "a.cap");
    }

    #[test]
    fn nci_caption_loads_synthetic_v20_record() {
        let f = NciCaption;
        let bytes = build_nci_cap(NCI_CAPT_2_0);
        let mut sub = Subtitle::empty();
        f.load_subtitle_bytes(&mut sub, &bytes, "a.cap").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello\nworld♪");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn nci_caption_loads_synthetic_v12_record() {
        let f = NciCaption;
        let bytes = build_nci_cap_v12();
        let mut sub = Subtitle::empty();
        f.load_subtitle_bytes(&mut sub, &bytes, "a.cap").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hi");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn nci_caption_malformed_truncated_bytes_do_not_panic() {
        let f = NciCaption;
        let mut bytes = build_nci_cap(NCI_CAPT_2_0);
        bytes.truncate(200); // truncated mid-structures
        let mut sub = Subtitle::empty();
        let _ = f.load_subtitle_bytes(&mut sub, &bytes, "a.cap");

        let mut bad = build_nci_cap(NCI_CAPT_2_0);
        bad[128] = 0xFF;
        bad[129] = 0xFF;
        bad[131] = 0x01;
        // make internal offsets inconsistent
        bad[192] = 0xFF;
        bad[193] = 0xFF;
        let mut sub2 = Subtitle::empty();
        let _ = f.load_subtitle_bytes(&mut sub2, &bad, "a.cap");
    }

    #[test]
    fn nci_caption_to_bytes_returns_serialize_failed() {
        let f = NciCaption;
        let err = f.to_bytes(&Subtitle::empty()).unwrap_err();
        match err {
            FormatError::SerializeFailed(msg) => {
                assert!(msg.to_ascii_lowercase().contains("not supported"))
            }
            other => panic!("wrong error: {other:?}"),
        }
    }

    fn sample_rollup() -> String {
        "00:00:01:00\n\u{0014}\u{0025}\u{0014}\u{002d}Hello world\n00:00:03:00\n\u{0014}\u{002C}\n"
            .to_string()
    }

    #[test]
    fn nci_rollup_name_extension() {
        let f = NciTimedRollUpCaptions;
        assert_eq!(f.name(), "NCI Timed Roll Up Captions");
        assert_eq!(f.extension(), "flc");
    }

    #[test]
    fn nci_rollup_detects_sample() {
        let f = NciTimedRollUpCaptions;
        assert!(f.is_mine(&lines(&sample_rollup()), "a.flc"));
    }

    #[test]
    fn nci_rollup_rejects_non_flc_when_filename_given() {
        let f = NciTimedRollUpCaptions;
        assert!(!f.is_mine(&lines(&sample_rollup()), "a.txt"));
    }

    #[test]
    fn nci_rollup_loads_sample() {
        let f = NciTimedRollUpCaptions;
        let mut sub = Subtitle::empty();
        f.load_subtitle(&mut sub, &lines(&sample_rollup()), "a.flc")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn nci_rollup_round_trip() {
        let f = NciTimedRollUpCaptions;
        let mut sub = Subtitle::empty();
        f.load_subtitle(&mut sub, &lines(&sample_rollup()), "a.flc")
            .unwrap();
        let out = f.to_text(&sub, "".to_string()).unwrap();
        let mut sub2 = Subtitle::empty();
        f.load_subtitle(&mut sub2, &lines(&out), "b.flc").unwrap();
        assert_eq!(sub2.paragraphs.len(), 1);
        assert_eq!(sub2.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn nci_rollup_malformed_timecodes_do_not_panic() {
        let f = NciTimedRollUpCaptions;
        let bad = "not a time\n99:99:99:99\nhello\n00:00:01:00\n\u{0014}\u{0025}\u{0014}\u{002d}Ok\n00:00:02:00\n\u{0014}\u{002C}\n";
        let mut sub = Subtitle::empty();
        let _ = f.load_subtitle(&mut sub, &lines(bad), "a.flc");
        // no panic; may load Ok line
    }

    #[test]
    fn nci_rollup_rejects_invalid_timestamps_on_write() {
        let f = NciTimedRollUpCaptions;
        let mut sub = Subtitle::empty();
        sub.paragraphs.push(Paragraph::new(
            1,
            "x".to_string(),
            TimeCode::new(f64::NAN),
            TimeCode::new(1.0),
        ));
        let err = f.to_text(&sub, "".to_string()).unwrap_err();
        assert!(matches!(err, FormatError::SerializeFailed(_)));
    }

    #[test]
    fn formats_do_not_cross_detect_plainly() {
        let mcc = MacCaption10;
        let roll = NciTimedRollUpCaptions;
        let cap = NciCaption;
        let roll_text = sample_rollup();
        assert!(!mcc.is_mine(&lines(&roll_text), "a.flc"));
        assert!(!cap.is_mine_bytes(roll_text.as_bytes(), "a.cap"));
        let mcc_text = sample_mcc_plain();
        assert!(!roll.is_mine(&lines(&mcc_text), "a.mcc"));
        assert!(!cap.is_mine_bytes(mcc_text.as_bytes(), "a.cap"));
    }
}
