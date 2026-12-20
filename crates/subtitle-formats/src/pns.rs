//! PNS (`.pns`) binary subtitle format.
//!
//! Ported from the C# `Pns` reference in `SubtitleEdit` / `libse`.
//!
//! # Detection
//!
//! `is_mine_bytes` claims a file when:
//! - The file name ends with `.pns` (case-insensitive).
//! - The file size is in the C# window: `> 100` and `< 1_024_000` bytes.
//! - The first two bytes satisfy `bytes[0] != 0 && bytes[1] == 0`.
//! - Loading yields at least one non-empty paragraph (C#
//!   `sub.Paragraphs.Count > 0` after `RemoveEmptyLines`).
//!
//! # Record layout
//!
//! The first record starts at byte offset 40 (after the 40-byte header).
//! A record starts with a 16-byte header followed by `textLength` text bytes:
//!
//! - `0..2`: zero bytes (checked by the record pattern)
//! - `2..4`: start seconds, little-endian (low byte first)
//! - `4..6`: zero bytes (checked by the record pattern)
//! - `6`: start frame
//! - `7`: checked `<= 1`
//! - `8..10`: end seconds, little-endian
//! - `10..12`: zero bytes (checked by the record pattern)
//! - `12`: end frame
//! - `13`: checked `<= 1`
//! - `14`: text length in bytes
//! - `15`: zero byte (checked by the record pattern)
//! - `16..16 + textLength`: Windows-1250 text with control codes
//!
//! Control codes inside the text: `1` skips one byte, `2` skips two bytes,
//! `5` emits `<i>`, `15` emits `</i>`; other bytes below 32 (except CR/LF) are
//! dropped.
//!
//! The C# writer returns `"Not supported!"`, so this port is read-only:
//! [`Pns::to_bytes`] returns [`FormatError::SerializeFailed`].

use core::{Paragraph, Subtitle, TimeCode};

use crate::{
    BinarySubtitleFormat, FormatError,
    text::{self, NEWLINE, frames_to_milliseconds_max_999},
};

/// PNS human-readable name.
pub const PNS_NAME: &str = "PNS";

/// C# lower size bound is exclusive: `fi.Length > 100`.
const MIN_SIZE_EXCLUSIVE: usize = 100;
/// C# upper size bound is exclusive: `fi.Length < 1024000`.
const MAX_SIZE_EXCLUSIVE: usize = 1_024_000;
/// First paragraph record offset in bytes.
const FIRST_RECORD_OFFSET: usize = 40;

/// Decode one text byte the way C# `Encoding.GetEncoding(1250)` does.
fn decode_text_byte(byte: u8) -> char {
    encoding_rs::WINDOWS_1250
        .decode(&[byte])
        .0
        .chars()
        .next()
        .unwrap_or('\u{FFFD}')
}

/// Decode the raw record text bytes, honouring the PNS control codes.
fn decode_pns_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut skip_count: u8 = 0;

    for &v in bytes {
        if skip_count > 0 {
            skip_count -= 1;
            continue;
        }

        if v < 32 && v != 0x0d && v != 0x0a {
            match v {
                1 => skip_count = 1,
                2 => skip_count = 2,
                5 => out.push_str("<i>"),
                15 => out.push_str("</i>"),
                _ => {}
            }
        } else {
            out.push(decode_text_byte(v));
        }
    }

    out
}

/// Apply the C# `LoadSubtitle` text cleanup (NULs, newlines, italics, trim).
fn normalize_pns_text(raw: String) -> String {
    let double_newline = format!("{NEWLINE}{NEWLINE}");
    let mut text = raw.replace('\0', "");
    text = text.replace('\n', "\r");
    text = text.replace('\r', NEWLINE);
    text = text.replace(&double_newline, NEWLINE);
    text = text::split_lines(&text).join(NEWLINE);
    text = text.replace(&double_newline, NEWLINE);
    if let Some(rest) = text.strip_prefix("</i>") {
        text = rest.to_string();
    }
    text = text.trim().to_string();

    // C# FixItalics: an unterminated leading <i> is closed at the end.
    if text.starts_with("<i>") && !text.contains("</i>") {
        text = format!("<i>{}</i>", text.replace("<i>", ""));
    }

    text
}

/// The C# record pattern check (the commented-out byte checks stay unchecked).
fn has_record_pattern(index: usize, buffer: &[u8]) -> bool {
    buffer.len() > index + 20
        && buffer[index] == 0
        && buffer[index + 1] == 0
        && buffer[index + 4] == 0
        && buffer[index + 5] == 0
        && buffer[index + 7] <= 1
        && buffer[index + 10] == 0
        && buffer[index + 11] == 0
        && buffer[index + 13] <= 1
        && buffer[index + 15] == 0
}

/// Parse one paragraph starting at `*index`, advancing it like the C# `ref int index`.
fn get_paragraph(index: &mut usize, buffer: &[u8]) -> Option<Paragraph> {
    while *index < buffer.len().saturating_sub(20) {
        if has_record_pattern(*index, buffer) {
            let i = *index;
            let start_seconds = u32::from(buffer[i + 3]) * 256 + u32::from(buffer[i + 2]);
            let start_frame = buffer[i + 6];
            let end_seconds = u32::from(buffer[i + 9]) * 256 + u32::from(buffer[i + 8]);
            let end_frame = buffer[i + 12];
            let text_length = buffer[i + 14] as usize;

            if buffer.len() > i + 15 + text_length {
                let text =
                    normalize_pns_text(decode_pns_text(&buffer[i + 16..i + 16 + text_length]));
                let start_ms = f64::from(start_seconds) * 1000.0
                    + frames_to_milliseconds_max_999(f64::from(start_frame));
                let end_ms = f64::from(end_seconds) * 1000.0
                    + frames_to_milliseconds_max_999(f64::from(end_frame));

                *index += 15 + text_length;
                return Some(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(start_ms),
                    TimeCode::new(end_ms),
                ));
            }

            *index += 100;
            return None;
        }
        *index += 1;
    }

    *index += 1;
    None
}

/// Parse every paragraph from the raw file bytes (before empty-line removal).
fn parse_paragraphs(buffer: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut index = FIRST_RECORD_OFFSET;
    while index < buffer.len() {
        if let Some(paragraph) = get_paragraph(&mut index, buffer) {
            paragraphs.push(paragraph);
        }
    }
    paragraphs
}

/// PNS binary subtitle format.
#[derive(Debug)]
pub struct Pns;

impl BinarySubtitleFormat for Pns {
    fn extension(&self) -> &str {
        "pns"
    }

    fn name(&self) -> &str {
        PNS_NAME
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".pns") {
            return false;
        }
        if bytes.len() <= MIN_SIZE_EXCLUSIVE || bytes.len() >= MAX_SIZE_EXCLUSIVE {
            return false;
        }
        if bytes.len() < 2 || bytes[0] == 0 || bytes[1] != 0 {
            return false;
        }

        let mut probe = Subtitle::empty();
        self.load_subtitle_bytes(&mut probe, bytes, file_name)
            .is_ok()
            && !probe.paragraphs.is_empty()
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();

        let mut paragraphs = parse_paragraphs(bytes);
        paragraphs.retain(|paragraph| {
            !paragraph
                .text
                .chars()
                .all(|c| c.is_whitespace() || c.is_control())
        });

        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "PNS: the C# writer is not supported".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        start_seconds: u16,
        start_frame: u8,
        end_seconds: u16,
        end_frame: u8,
        text: &[u8],
    ) -> Vec<u8> {
        assert!(text.len() <= 255);
        let mut rec = vec![0u8; 16 + text.len()];
        let start = start_seconds.to_le_bytes();
        rec[2] = start[0];
        rec[3] = start[1];
        rec[6] = start_frame;
        let end = end_seconds.to_le_bytes();
        rec[8] = end[0];
        rec[9] = end[1];
        rec[12] = end_frame;
        rec[14] = text.len() as u8;
        rec[16..].copy_from_slice(text);
        rec
    }

    fn file_with(records: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = vec![0u8; FIRST_RECORD_OFFSET];
        bytes[0] = 0x02;
        for rec in records {
            bytes.extend_from_slice(rec);
        }
        if bytes.len() <= 128 {
            bytes.resize(128, 0);
        }
        bytes
    }

    fn padded(record_bytes: &[u8], len: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; FIRST_RECORD_OFFSET];
        bytes[0] = 0x02;
        bytes.extend_from_slice(record_bytes);
        bytes.resize(len, 0);
        bytes
    }

    #[test]
    fn metadata_matches_csharp() {
        assert_eq!(Pns.extension(), "pns");
        assert_eq!(Pns.name(), "PNS");
    }

    #[test]
    fn is_mine_accepts_valid_pns_file() {
        let bytes = file_with(&[record(2, 12, 4, 24, b"Hello")]);
        assert!(Pns.is_mine_bytes(&bytes, "test.pns"));
    }

    #[test]
    fn is_mine_extension_is_case_insensitive() {
        let bytes = file_with(&[record(0, 0, 1, 0, b"Hello")]);
        assert!(Pns.is_mine_bytes(&bytes, "TEST.PNS"));
        assert!(Pns.is_mine_bytes(&bytes, "Test.Pns"));
    }

    #[test]
    fn is_mine_rejects_wrong_or_empty_extension() {
        let bytes = file_with(&[record(0, 0, 1, 0, b"Hello")]);
        assert!(!Pns.is_mine_bytes(&bytes, "test.srt"));
        assert!(!Pns.is_mine_bytes(&bytes, ""));
    }

    #[test]
    fn is_mine_enforces_size_bounds() {
        let rec = record(0, 0, 1, 0, b"Hello");
        assert!(!Pns.is_mine_bytes(&padded(&rec, 100), "test.pns"));
        assert!(Pns.is_mine_bytes(&padded(&rec, 101), "test.pns"));
        assert!(!Pns.is_mine_bytes(&padded(&rec, MAX_SIZE_EXCLUSIVE), "test.pns"));
    }

    #[test]
    fn is_mine_checks_first_two_bytes() {
        let rec = record(0, 0, 1, 0, b"Hello");
        let mut bytes = padded(&rec, 128);
        let saved = bytes[0];
        bytes[0] = 0;
        assert!(!Pns.is_mine_bytes(&bytes, "test.pns"));
        bytes[0] = saved;
        bytes[1] = 1;
        assert!(!Pns.is_mine_bytes(&bytes, "test.pns"));
    }

    #[test]
    fn is_mine_rejects_header_only_file() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 0x02;
        assert!(!Pns.is_mine_bytes(&bytes, "test.pns"));
    }

    #[test]
    fn loads_paragraph_text_and_time_codes() {
        let bytes = file_with(&[record(2, 12, 4, 24, b"Hello")]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .expect("PNS load should succeed");

        assert_eq!(subtitle.paragraphs.len(), 1);
        let p = &subtitle.paragraphs[0];
        assert_eq!(p.text, "Hello");
        assert_eq!(p.number, 1);
        let expected_start = 2000.0 + frames_to_milliseconds_max_999(f64::from(12u8));
        let expected_end = 4000.0 + frames_to_milliseconds_max_999(f64::from(24u8));
        assert!((p.start_time.total_milliseconds - expected_start).abs() < 0.001);
        assert!((p.end_time.total_milliseconds - expected_end).abs() < 0.001);
    }

    #[test]
    fn loads_multiple_paragraphs_in_order() {
        let bytes = file_with(&[record(1, 0, 2, 0, b"One"), record(3, 0, 4, 0, b"Two")]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "One");
        assert_eq!(subtitle.paragraphs[1].text, "Two");
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn load_clears_existing_subtitle_contents() {
        let bytes = file_with(&[record(0, 0, 1, 0, b"New")]);
        let mut subtitle = Subtitle::empty();
        subtitle.header = "stale header".to_string();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Old",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));

        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert!(subtitle.header.is_empty());
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "New");
    }

    #[test]
    fn load_removes_empty_paragraphs_and_renumbers() {
        let bytes = file_with(&[record(0, 0, 1, 0, b"   "), record(1, 0, 2, 0, b"Real")]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Real");
        assert_eq!(subtitle.paragraphs[0].number, 1);
    }

    #[test]
    fn decodes_control_codes_and_skips() {
        // 1 skips "X", 2 skips "Y" and "B", 5 emits <i>, 15 emits </i>.
        let raw = [1u8, b'X', b'A', 2, b'Y', b'B', b'C', 5, b'i', b't', 15];
        let bytes = file_with(&[record(0, 0, 1, 0, &raw)]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert_eq!(subtitle.paragraphs[0].text, "AC<i>it</i>");
    }

    #[test]
    fn decodes_windows_1250_text() {
        let bytes = file_with(&[record(0, 0, 1, 0, &[0x8a, b't'])]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert_eq!(subtitle.paragraphs[0].text, "Št");
    }

    #[test]
    fn normalizes_newlines_and_whitespace() {
        assert_eq!(normalize_pns_text("A\r\nB".to_string()), "A\nB");
        assert_eq!(normalize_pns_text("A\n\nB".to_string()), "A\nB");
        assert_eq!(normalize_pns_text("A\n\n\nB".to_string()), "A\nB");
        assert_eq!(normalize_pns_text("  Hi  ".to_string()), "Hi");
        assert_eq!(normalize_pns_text("A\0B".to_string()), "AB");
    }

    #[test]
    fn strips_leading_closing_italic() {
        let raw = [15u8, b'H', b'i'];
        let bytes = file_with(&[record(0, 0, 1, 0, &raw)]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();

        assert_eq!(subtitle.paragraphs[0].text, "Hi");
    }

    #[test]
    fn fixes_unclosed_italics() {
        let raw = [5u8, b'H', b'i'];
        let bytes = file_with(&[record(0, 0, 1, 0, &raw)]);
        let mut subtitle = Subtitle::empty();
        Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "<i>Hi</i>");

        assert_eq!(normalize_pns_text("<i>A</i>B".to_string()), "<i>A</i>B");
    }

    #[test]
    fn handles_truncated_text_length_without_panic() {
        let mut rec = record(0, 0, 1, 0, b"");
        rec[14] = 250;
        let mut bytes = vec![0u8; FIRST_RECORD_OFFSET];
        bytes[0] = 0x02;
        bytes.extend_from_slice(&rec);
        bytes.resize(128, 0);

        let mut subtitle = Subtitle::empty();
        assert!(
            Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns")
                .is_ok()
        );
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn arbitrary_bytes_load_without_panic() {
        let bytes: Vec<u8> = (0..=255u8).cycle().take(600).collect();
        let mut subtitle = Subtitle::empty();
        let _ = Pns.load_subtitle_bytes(&mut subtitle, &bytes, "test.pns");
        let _ = Pns.is_mine_bytes(&bytes, "test.pns");
    }

    #[test]
    fn writer_is_read_only() {
        let subtitle = Subtitle::empty();
        match Pns.to_bytes(&subtitle) {
            Err(FormatError::SerializeFailed(message)) => {
                assert!(
                    message.contains("not supported"),
                    "unexpected message: {message}"
                );
            }
            other => panic!("expected SerializeFailed, got {other:?}"),
        }
    }
}
