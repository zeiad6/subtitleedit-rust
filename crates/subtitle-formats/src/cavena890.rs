//! Cavena 890 (`.890`) binary subtitle format.
//!
//! Ported from the C# `Cavena890` reference in `SubtitleEdit` / `libse`.
//!
//! # Detection
//!
//! `is_mine_bytes` claims a file when:
//! - The file name ends with `.890` (case-insensitive; C# checks case-sensitively).
//! - The file size is in the C# window: `>= 512` and `< 1_024_000` bytes.
//! - The header carries a recognizable font name at bytes 187..193 or 246..252
//!   (ASCII codes used by C#: `HLV23N`, `VFONTL`, `CCKM44`, `ARA19N`/`ARABIC`,
//!   `KYRIL4`/`KYRIL`, `HEBNOA`, `GREEK4`/`GREEK`), or a known language id at
//!   byte 146/147.
//! - The first 128-byte record at offset 388 has a non-zero paragraph number and
//!   a plausible timecode (start/end frame values decode to finite, non-negative
//!   milliseconds).
//!
//! # Record layout (128 bytes, first record at byte offset 388)
//!
//! Matches C# `Save`/`LoadSubtitle`:
//! - 0..2: paragraph number (big-endian, starts at 16, increments by 16)
//! - 2..5: start frame (24-bit big-endian)
//! - 5..8: end frame (24-bit big-endian)
//! - 8: justification/alignment byte (`0x50` left, `0x52` right, `0x54` center)
//! - 9..16: padding (zeros)
//! - 16..67: line 1 text (51 bytes, cp1252 / language-mapped)
//! - 67..73: 6-byte separator; byte 70 (index 3 of this block) is box flag `0xA0..=0xA9`
//! - 73..124: line 2 text (51 bytes)
//! - 124..128: tail padding (4 bytes, omitted for the last record in C#; we always write 4)
//!
//! # Deviations from C#
//!
//! - C# reads/writes through `Configuration.Settings` (language ids, titles, translator,
//!   start-of-message, frame rate) and uses `Encoding.Default`/language-specific maps for
//!   many scripts. This port uses sensible defaults (English language id, 23.976 fps) and a
//!   simplified cp1252-oriented text mapping; full per-language glyph tables (Hebrew/Arabic/
//!   Russian/Greek/Chinese) are not ported byte-for-byte.
//! - C# `IsMine` defers to `base.IsMine` after extension/size checks; this port performs an
//!   explicit structural check instead (safer for hostile input).
//! - C# `ToText` returns `"Not supported!"`; binary formats in this crate serialize via
//!   `to_bytes()` instead.
//! - Errors are reported as `FormatError` rather than silent corruption/empty output.
//! - Frame/time conversion uses the crate's default 23.976 rate (the same constant C# uses by
//!   default) with round-half-away-from-zero.

use core::{Paragraph, Subtitle, TimeCode};

use crate::{BinarySubtitleFormat, FormatError};

/// Cavena 890 extension constant (without dot).
pub const CAVENA890_EXTENSION: &str = "890";
/// Cavena 890 human-readable name.
pub const CAVENA890_NAME: &str = "Cavena 890";

/// First paragraph record offset in bytes.
const FIRST_RECORD_OFFSET: usize = 388;
/// Record size in bytes.
const RECORD_SIZE: usize = 128;
/// Text field length in bytes.
const TEXT_LENGTH: usize = 51;
/// C# minimum accepted file size.
const MIN_SIZE: usize = 512;
/// C# maximum accepted file size (exclusive).
const MAX_SIZE: usize = 1_024_000;

/// Default frame rate used by C# (`Configuration.Settings.General.CurrentFrameRate` default).
const FRAME_RATE: f64 = 23.976;

/// Language identifiers matching the C# `Cavena890` class constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LanguageId {
    Danish = 0x07,
    Swedish = 0x28,
    Norwegian = 0x1e,
    English = 0x09,
    Russian = 0x56,
    Greek = 0x70,
    Arabic = 0x80,
    Hebrew = 0x8f,
    ChineseTraditional = 0x90,
    ChineseSimplified = 0x91,
}

impl LanguageId {
    fn from_byte(value: u8) -> Option<Self> {
        match value {
            0x07 => Some(Self::Danish),
            0x28 => Some(Self::Swedish),
            0x1e => Some(Self::Norwegian),
            0x09 => Some(Self::English),
            0x56 => Some(Self::Russian),
            0x70 => Some(Self::Greek),
            0x80 => Some(Self::Arabic),
            0x8f => Some(Self::Hebrew),
            0x90 => Some(Self::ChineseTraditional),
            0x91 => Some(Self::ChineseSimplified),
            _ => None,
        }
    }
}

fn is_known_language_id(value: u8) -> bool {
    LanguageId::from_byte(value).is_some()
}

fn font_name_from_language_id(lang: LanguageId) -> &'static [u8] {
    match lang {
        LanguageId::ChineseTraditional | LanguageId::ChineseSimplified => b"CCKM44.V",
        LanguageId::Arabic => b"ARA19N.V",
        LanguageId::Russian => b"KYRIL4.V",
        LanguageId::Hebrew => b"HEBNOA.V",
        LanguageId::Danish | LanguageId::Swedish | LanguageId::Norwegian => b"VFONTL.V",
        LanguageId::English | LanguageId::Greek => b"HLV23N.V",
    }
}

fn is_known_font_name(bytes: &[u8]) -> bool {
    let name = String::from_utf8_lossy(bytes);
    let trimmed = name.trim_end_matches('\0').trim();
    matches!(
        trimmed,
        "HLV23N" | "VFONTL" | "CCKM44" | "ARA19N" | "ARABIC" | "KYRIL4" | "HEBNOA" | "GREEK4"
    ) || trimmed.starts_with("KYRIL")
        || trimmed.starts_with("GREEK")
}

/// C# `FramesToMillisecondsMaxFrameRate` equivalent for the default frame rate.
fn frames_to_milliseconds(frames: i64) -> f64 {
    ((frames as f64) * (TimeCode::BASE_UNIT / FRAME_RATE)).round()
}

/// C# `MillisecondsToFrames` equivalent for the default frame rate (total frame count).
fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    if !milliseconds.is_finite() || milliseconds <= 0.0 {
        return 0;
    }
    (milliseconds / (TimeCode::BASE_UNIT / FRAME_RATE)).round() as i64
}

fn read_u16_be(bytes: &[u8], offset: usize) -> Option<u16> {
    let hi = *bytes.get(offset)?;
    let lo = *bytes.get(offset + 1)?;
    Some((u16::from(hi) << 8) | u16::from(lo))
}

fn read_u24_be(bytes: &[u8], offset: usize) -> Option<i64> {
    let b0 = *bytes.get(offset)? as i64;
    let b1 = *bytes.get(offset + 1)? as i64;
    let b2 = *bytes.get(offset + 2)? as i64;
    Some(b0 * 256 * 256 + b1 * 256 + b2)
}

fn write_u16_be(out: &mut [u8], offset: usize, value: u16) {
    out[offset] = (value / 256) as u8;
    out[offset + 1] = (value % 256) as u8;
}

fn write_u24_be(out: &mut [u8], offset: usize, frames: i64) {
    let value = frames.clamp(0, 0x00FF_FFFF);
    out[offset] = ((value / 256 / 256) & 0xFF) as u8;
    out[offset + 1] = ((value / 256) & 0xFF) as u8;
    out[offset + 2] = (value % 256) as u8;
}

fn decode_text_field(bytes: &[u8]) -> String {
    // Simplified cp1252 decode: keep ASCII printable bytes, map common cp1252 control-range
    // values used by the format, drop 0x7F filler and NUL.
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            0x00 | 0x7F => {}
            0x20..=0x7E => out.push(char::from(b)),
            0x0A => out.push('\n'),
            0xA0 => out.push('\u{00A0}'),
            0xA4 => out.push('¤'),
            0xA7 => out.push('§'),
            0xAB => out.push('«'),
            0xBB => out.push('»'),
            0xB0 => out.push('°'),
            0xB5 => out.push('µ'),
            0xBF => out.push('¿'),
            0xC0..=0xFF => {
                // Latin-1 supplement maps directly for this range in cp1252.
                if let Some(ch) = char::from_u32(u32::from(b)) {
                    out.push(ch);
                }
            }
            0x80 => out.push('€'),
            0x82 => out.push('‚'),
            0x83 => out.push('ƒ'),
            0x84 => out.push('„'),
            0x85 => out.push('…'),
            0x86 => out.push('†'),
            0x87 => out.push('‡'),
            0x88 => out.push('ˆ'),
            0x89 => out.push('‰'),
            0x8A => out.push('Š'),
            0x8B => out.push('‹'),
            0x8C => out.push('Œ'),
            0x8E => out.push('Ž'),
            0x91 => out.push('‘'),
            0x92 => out.push('’'),
            0x93 => out.push('“'),
            0x94 => out.push('”'),
            0x95 => out.push('•'),
            0x96 => out.push('–'),
            0x97 => out.push('—'),
            0x98 => out.push('˜'),
            0x99 => out.push('™'),
            0x9A => out.push('š'),
            0x9B => out.push('›'),
            0x9C => out.push('œ'),
            0x9E => out.push('ž'),
            0x9F => out.push('Ÿ'),
            _ => {
                // Unknown control byte: skip (keeps parser tolerant like C# filler stripping).
            }
        }
    }
    out
}

fn encode_text_field(text: &str) -> [u8; TEXT_LENGTH] {
    let mut out = [0x7F_u8; TEXT_LENGTH];
    let mut i = 0usize;
    for ch in text.chars() {
        if i >= TEXT_LENGTH {
            break;
        }
        let b = match ch {
            '\n' | '\r' => continue,
            ' '..='~' => ch as u8,
            '€' => 0x80,
            '‚' => 0x82,
            'ƒ' => 0x83,
            '„' => 0x84,
            '…' => 0x85,
            '†' => 0x86,
            '‡' => 0x87,
            'ˆ' => 0x88,
            '‰' => 0x89,
            'Š' => 0x8A,
            '‹' => 0x8B,
            'Œ' => 0x8C,
            'Ž' => 0x8E,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            '˜' => 0x98,
            '™' => 0x99,
            'š' => 0x9A,
            '›' => 0x9B,
            'œ' => 0x9C,
            'ž' => 0x9E,
            'Ÿ' => 0x9F,
            '\u{00A0}' => 0xA0,
            '¡'..='ÿ' => ch as u8,
            _ => b'?',
        };
        out[i] = b;
        i += 1;
    }
    out
}

fn split_lines(text: &str) -> (String, String) {
    let cleaned = text
        .replace("<box>", "")
        .replace("</box>", "")
        .replace('\r', "");
    let mut lines = cleaned
        .split('\n')
        .map(str::trim_end)
        .filter(|l| !l.is_empty());
    let line1 = lines.next().unwrap_or_default().to_owned();
    let line2 = lines.next().unwrap_or_default().to_owned();
    if line2.is_empty() && !cleaned.contains('\n') {
        return (cleaned.trim_end().to_owned(), String::new());
    }
    (line1, line2)
}

fn is_box_text(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with("<box>") || trimmed.contains("<box>")
}

fn build_header(paragraph_count: usize, title: &str) -> Vec<u8> {
    let mut header = Vec::with_capacity(FIRST_RECORD_OFFSET);

    // 0..2
    header.extend_from_slice(&[0x00, 0x00]);
    // 2..22 tape number
    header.extend_from_slice(&[0u8; 20]);
    // 22..40
    header.extend_from_slice(&[0u8; 18]);

    // 40..68 translated programme title (28 bytes, ASCII, zero padded)
    let mut title_buf = [0u8; 28];
    for (dst, src) in title_buf.iter_mut().zip(title.as_bytes().iter().take(28)) {
        *dst = *src;
    }
    header.extend_from_slice(&title_buf);

    // 68..96 translator
    header.extend_from_slice(&[0u8; 28]);
    // 96..105
    header.extend_from_slice(&[0u8; 9]);
    // 105..116 translated episode title
    header.extend_from_slice(&[0u8; 11]);
    // 116..134
    header.extend_from_slice(&[0u8; 18]);

    // 134..148 language codes prefix + line1/line2 language ids
    header.extend_from_slice(&[
        0xA0,
        0x05,
        0x04,
        0x03,
        0x06,
        0x06,
        0x08,
        0x90,
        0x00,
        0x00,
        0x00,
        0x00,
        LanguageId::English as u8,
        LanguageId::English as u8,
    ]);

    // 148..172 comments
    header.extend_from_slice(&[0u8; 24]);
    // 172..179
    header.extend_from_slice(&[0x08, 0x90, 0x00, 0x00, 0x00, 0x00, 0x00]);

    // 179..181 number of subtitles
    let count = u16::try_from(paragraph_count).unwrap_or(u16::MAX);
    header.push((count % 256) as u8);
    header.push((count / 256) as u8);

    // 181..195 font field (14 bytes), prefixed with zeros
    let font = font_name_from_language_id(LanguageId::English);
    let pad = 14usize.saturating_sub(font.len());
    header.extend(std::iter::repeat_n(0u8, pad));
    header.extend_from_slice(font);

    // 195..208
    header.extend_from_slice(&[0u8; 13]);
    // 208..210 number of subtitles again
    header.push((count % 256) as u8);
    header.push((count / 256) as u8);
    // 210..212 number of subtitles again again
    header.push((count % 256) as u8);
    header.push((count / 256) as u8);
    // 212..218
    header.extend_from_slice(&[0u8; 6]);

    // 218..246 original programme title
    header.extend_from_slice(&title_buf);

    // 246..(246+font len) font bytes again (C# writes font here, no fixed 14-byte slot)
    header.extend_from_slice(font);

    // then 0x3d, 0x8d
    header.extend_from_slice(&[0x3d, 0x8d]);

    // start of message time (11 bytes in C# sample "10:00:00:00")
    header.extend_from_slice(b"10:00:00:00");

    // fixed 29-byte block from C#
    header.extend_from_slice(&[
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x54, 0x44,
    ]);

    // 92 bytes padding to reach 388
    header.extend(std::iter::repeat_n(0u8, 92));

    // The manual construction above is intentionally conservative; C#'s exact header is
    // settings-dependent. Ensure the header is exactly FIRST_RECORD_OFFSET bytes.
    if header.len() < FIRST_RECORD_OFFSET {
        header.extend(std::iter::repeat_n(0u8, FIRST_RECORD_OFFSET - header.len()));
    } else if header.len() > FIRST_RECORD_OFFSET {
        header.truncate(FIRST_RECORD_OFFSET);
    }

    // Ensure known detection-relevant bytes are set as C# would expect.
    header[146] = LanguageId::English as u8;
    header[147] = LanguageId::English as u8;
    // Font name line 1 at 187..193
    let font1 = b"HLV23N";
    header[187..193].copy_from_slice(font1);
    // Font name line 2 at 246..252 when within header (our fixed layout keeps it there).
    if header.len() >= 252 {
        header[246..252].copy_from_slice(font1);
    }

    header
}

fn parse_record(bytes: &[u8], record_start: usize) -> Option<(u16, i64, i64, u8, String)> {
    if record_start + RECORD_SIZE > bytes.len() {
        return None;
    }
    let number = read_u16_be(bytes, record_start)?;
    let start_frames = read_u24_be(bytes, record_start + 2)?;
    let end_frames = read_u24_be(bytes, record_start + 5)?;
    let _alignment = *bytes.get(record_start + 8)?;
    let line1 = decode_text_field(bytes.get(record_start + 16..record_start + 16 + TEXT_LENGTH)?);
    let box_type = *bytes.get(record_start + 70)?;
    let line2 = decode_text_field(bytes.get(record_start + 73..record_start + 73 + TEXT_LENGTH)?);

    let text = [line1.trim_end(), line2.trim_end()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n");

    Some((number, start_frames, end_frames, box_type, text))
}

/// Cavena 890 binary subtitle format.
#[derive(Debug)]
pub struct Cavena890;

impl BinarySubtitleFormat for Cavena890 {
    fn extension(&self) -> &str {
        CAVENA890_EXTENSION
    }

    fn name(&self) -> &str {
        CAVENA890_NAME
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".890") {
            return false;
        }
        if bytes.len() < MIN_SIZE || bytes.len() >= MAX_SIZE {
            return false;
        }
        if bytes.len() < FIRST_RECORD_OFFSET + RECORD_SIZE {
            return false;
        }

        let lang1 = *bytes.get(146).unwrap_or(&0);
        let lang2 = *bytes.get(147).unwrap_or(&0);
        let font1 = bytes.get(187..193).unwrap_or(&[]);
        let font2 = bytes.get(246..252).unwrap_or(&[]);

        let has_font = is_known_font_name(font1) || is_known_font_name(font2);
        let has_lang = is_known_language_id(lang1) || is_known_language_id(lang2);
        if !has_font && !has_lang {
            return false;
        }

        let Some((number, start_frames, end_frames, _box_type, text)) =
            parse_record(bytes, FIRST_RECORD_OFFSET)
        else {
            return false;
        };

        if number == 0 {
            return false;
        }
        if start_frames < 0 || end_frames < 0 {
            return false;
        }

        let start_ms = frames_to_milliseconds(start_frames);
        let end_ms = frames_to_milliseconds(end_frames);
        if !start_ms.is_finite() || !end_ms.is_finite() || start_ms < 0.0 || end_ms < 0.0 {
            return false;
        }

        // Require some textual/structural signal: either parsed text is non-empty or
        // the raw line-1 field is not all zero/filler.
        let line1_raw = bytes
            .get(FIRST_RECORD_OFFSET + 16..FIRST_RECORD_OFFSET + 16 + TEXT_LENGTH)
            .unwrap_or(&[]);
        let line1_all_zero = line1_raw.iter().all(|&b| b == 0);
        let line1_all_filler = line1_raw.iter().all(|&b| b == 0x7F);
        !(text.is_empty() && (line1_all_zero || line1_all_filler))
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if bytes.len() < FIRST_RECORD_OFFSET + RECORD_SIZE {
            return Err(FormatError::LoadFailed(
                "Cavena 890 file too small to contain a paragraph record".to_owned(),
            ));
        }

        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut offset = FIRST_RECORD_OFFSET;
        let mut last_number: Option<u16> = None;

        while offset + RECORD_SIZE <= bytes.len() {
            let Some((number, start_frames, end_frames, box_type, text)) =
                parse_record(bytes, offset)
            else {
                offset += RECORD_SIZE;
                continue;
            };

            if number == 0 {
                offset += RECORD_SIZE;
                continue;
            }

            let start_ms = frames_to_milliseconds(start_frames);
            let end_ms = frames_to_milliseconds(end_frames);
            if !start_ms.is_finite() || !end_ms.is_finite() {
                offset += RECORD_SIZE;
                continue;
            }

            // C# merges consecutive records with the same number.
            if Some(number) == last_number
                && let Some(last) = subtitle.paragraphs.last_mut()
            {
                if !text.trim().is_empty() {
                    if last.text.is_empty() {
                        last.text = text.clone();
                    } else {
                        last.text.push('\n');
                        last.text.push_str(&text);
                    }
                }
                offset += RECORD_SIZE;
                continue;
            }

            let has_box = (0xA0..=0xA9).contains(&box_type);
            let final_text = if has_box && !text.is_empty() && !is_box_text(&text) {
                format!("<box>{text}</box>")
            } else {
                text
            };

            subtitle.paragraphs.push(Paragraph::new(
                0,
                final_text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
            last_number = Some(number);
            offset += RECORD_SIZE;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Cavena 890: no valid paragraph records found".to_owned(),
            ));
        }

        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        let title = subtitle
            .paragraphs
            .first()
            .and_then(|p| p.text.lines().next())
            .unwrap_or_default();
        let mut out = build_header(subtitle.paragraphs.len(), title);

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut record = [0u8; RECORD_SIZE];

            let number = ((index as u16) + 1) * 16;
            write_u16_be(&mut record, 0, number);

            let start_frames = milliseconds_to_frames(paragraph.start_time.total_milliseconds());
            let end_frames = milliseconds_to_frames(paragraph.end_time.total_milliseconds());
            write_u24_be(&mut record, 2, start_frames);
            write_u24_be(&mut record, 5, end_frames);

            // Alignment: center by default (matches C# default path).
            record[8] = 0x54;

            let has_box = is_box_text(&paragraph.text);
            let (line1, line2) = split_lines(&paragraph.text);
            let line1_bytes = encode_text_field(&line1);
            let line2_bytes = encode_text_field(&line2);

            record[16..16 + TEXT_LENGTH].copy_from_slice(&line1_bytes);

            // 6-byte separator block: C# sets index 3 to 0xA0 when boxed.
            if has_box {
                record[70] = 0xA0;
            }

            record[73..73 + TEXT_LENGTH].copy_from_slice(&line2_bytes);

            // Tail 4 bytes remain zero (C# omits them for the last record; harmless to keep).

            out.extend_from_slice(&record);
        }

        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_bytes() -> Vec<u8> {
        let mut bytes = vec![0u8; FIRST_RECORD_OFFSET + RECORD_SIZE];

        // Header detection signals.
        bytes[146] = LanguageId::English as u8;
        bytes[147] = LanguageId::English as u8;
        bytes[187..193].copy_from_slice(b"HLV23N");
        bytes[246..252].copy_from_slice(b"HLV23N");

        // First record at 388.
        let rec = FIRST_RECORD_OFFSET;
        // number = 16 (BE)
        bytes[rec] = 0x00;
        bytes[rec + 1] = 0x10;
        // start frame = 100 (BE 24-bit) => 0x00 0x00 0x64
        bytes[rec + 2] = 0x00;
        bytes[rec + 3] = 0x00;
        bytes[rec + 4] = 0x64;
        // end frame = 124 (BE 24-bit) => 0x00 0x00 0x7C
        bytes[rec + 5] = 0x00;
        bytes[rec + 6] = 0x00;
        bytes[rec + 7] = 0x7C;
        // alignment
        bytes[rec + 8] = 0x54;
        // line1 "Hello" at rec+16
        bytes[rec + 16] = b'H';
        bytes[rec + 17] = b'e';
        bytes[rec + 18] = b'l';
        bytes[rec + 19] = b'l';
        bytes[rec + 20] = b'o';
        // line2 "World" at rec+73
        bytes[rec + 73] = b'W';
        bytes[rec + 74] = b'o';
        bytes[rec + 75] = b'r';
        bytes[rec + 76] = b'l';
        bytes[rec + 77] = b'd';

        bytes
    }

    #[test]
    fn is_mine_accepts_valid_file() {
        let bytes = build_minimal_bytes();
        assert!(Cavena890.is_mine_bytes(&bytes, "sample.890"));
    }

    #[test]
    fn is_mine_accepts_case_insensitive_extension() {
        let bytes = build_minimal_bytes();
        assert!(Cavena890.is_mine_bytes(&bytes, "SAMPLE.890"));
        assert!(Cavena890.is_mine_bytes(&bytes, "Sample.890"));
    }

    #[test]
    fn is_mine_rejects_wrong_extension() {
        let bytes = build_minimal_bytes();
        assert!(!Cavena890.is_mine_bytes(&bytes, "sample.srt"));
    }

    #[test]
    fn is_mine_rejects_size_window_edges() {
        let small = vec![0u8; MIN_SIZE - 1];
        assert!(!Cavena890.is_mine_bytes(&small, "sample.890"));

        let large = vec![0u8; MAX_SIZE];
        assert!(!Cavena890.is_mine_bytes(&large, "sample.890"));
    }

    #[test]
    fn is_mine_rejects_garbage() {
        let bytes = b"not a cavena file at all".to_vec();
        assert!(!Cavena890.is_mine_bytes(&bytes, "sample.890"));
    }

    #[test]
    fn load_valid_file_reads_paragraph() {
        let bytes = build_minimal_bytes();
        let mut subtitle = Subtitle::empty();
        Cavena890
            .load_subtitle_bytes(&mut subtitle, &bytes, "sample.890")
            .expect("load should succeed");

        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nWorld");

        let expected_start = frames_to_milliseconds(100);
        let expected_end = frames_to_milliseconds(124);
        assert!(
            (subtitle.paragraphs[0].start_time.total_milliseconds() - expected_start).abs() < 0.001
        );
        assert!(
            (subtitle.paragraphs[0].end_time.total_milliseconds() - expected_end).abs() < 0.001
        );
    }

    #[test]
    fn round_trip_preserves_text_and_timing() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello\nWorld".to_owned(),
            TimeCode::new(frames_to_milliseconds(100)),
            TimeCode::new(frames_to_milliseconds(148)),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Second line".to_owned(),
            TimeCode::new(frames_to_milliseconds(200)),
            TimeCode::new(frames_to_milliseconds(248)),
        ));

        let bytes = Cavena890.to_bytes(&subtitle).expect("write should succeed");
        assert!(Cavena890.is_mine_bytes(&bytes, "roundtrip.890"));

        let mut loaded = Subtitle::empty();
        Cavena890
            .load_subtitle_bytes(&mut loaded, &bytes, "roundtrip.890")
            .expect("reload should succeed");

        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(loaded.paragraphs[1].text, "Second line");
        let got_start = loaded.paragraphs[0].start_time.total_milliseconds();
        let expected_start = frames_to_milliseconds(100);
        assert!(
            (got_start - expected_start).abs() < 0.001,
            "start: got {got_start} expected {expected_start}"
        );
        let got_end = loaded.paragraphs[0].end_time.total_milliseconds();
        let expected_end = frames_to_milliseconds(148);
        assert!(
            (got_end - expected_end).abs() < 0.001,
            "end: got {got_end} expected {expected_end}"
        );
    }

    #[test]
    fn load_truncated_file_fails() {
        let bytes = vec![0u8; FIRST_RECORD_OFFSET]; // header only, no record
        let mut subtitle = Subtitle::empty();
        let result = Cavena890.load_subtitle_bytes(&mut subtitle, &bytes, "bad.890");
        assert!(result.is_err());
    }

    #[test]
    fn load_empty_bytes_fails() {
        let mut subtitle = Subtitle::empty();
        let result = Cavena890.load_subtitle_bytes(&mut subtitle, b"", "bad.890");
        assert!(result.is_err());
    }

    #[test]
    fn hostile_bytes_never_panic() {
        let hostile: Vec<Vec<u8>> = vec![
            vec![],
            vec![0u8],
            vec![0xFF; 10],
            vec![0x00; MIN_SIZE],
            vec![0xFF; FIRST_RECORD_OFFSET + RECORD_SIZE],
            {
                let mut b = build_minimal_bytes();
                b[146] = 0;
                b[147] = 0;
                b[187..193].copy_from_slice(b"XXXXXX");
                b
            },
        ];

        for bytes in hostile {
            let _ = Cavena890.is_mine_bytes(&bytes, "hostile.890");
            let mut subtitle = Subtitle::empty();
            let _ = Cavena890.load_subtitle_bytes(&mut subtitle, &bytes, "hostile.890");
        }
    }

    #[test]
    fn malformed_record_number_zero_is_not_claimed() {
        let mut bytes = build_minimal_bytes();
        let rec = FIRST_RECORD_OFFSET;
        bytes[rec] = 0x00;
        bytes[rec + 1] = 0x00;
        assert!(!Cavena890.is_mine_bytes(&bytes, "bad.890"));

        let mut subtitle = Subtitle::empty();
        let result = Cavena890.load_subtitle_bytes(&mut subtitle, &bytes, "bad.890");
        assert!(result.is_err());
    }
}
