//! Spt and Sptx (`.spt`, `.sptx`) readers.
//!
//! The C# references are `Spt.cs` and `Sptx.cs`, the two binary subtitle
//! formats of the same family: a one-byte offset to the first cue, then one
//! record per cue. `Spt` records are eight ASCII digits for the start, eight for
//! the end, a 20-byte marker block whose byte 4 is the italic flag, two one-byte
//! line lengths at offsets 36 and 40, and the cue text in the system's default
//! single-byte code page. `Sptx` records are eight ASCII start digits, eight end
//! digits, a marker block whose byte 4 is the italic flag, line lengths at
//! offsets 36 and 42, and UTF-16 little endian cue text from offset 50.
//!
//! Both formats count their frames against the C# default 23.976 rate, and both
//! turn `<`/`>` in the cue text into italic markers on the way in.
//!
//! They share one module because they share the record walk, the time-code
//! reader and the italic repair; only the field offsets, the text encoding and
//! the end-of-file rule differ.
//!
//! Registered as `FormatId::new("spt", "spt")` and
//! `FormatId::new("sptx", "sptx")`.
//!
//! # Documented differences
//!
//! - The C# `Spt.ToText` returns the string `"Not supported!"`, which would
//!   write a file holding that sentence and losing every cue. The port reports
//!   `FormatError::SerializeFailed` instead. Both formats are read-only here, as
//!   they are in C# (`Sptx.ToText` also returns `"Not supported!"`, and
//!   `Spt.Save` writes the header and footer around records whose time codes and
//!   text were never written).
//! - C# reads the cue text with `Encoding.Default`, the machine's code page. The
//!   port uses Windows-1252, the code page that resolves to on the platform the
//!   C# tools run on.
//! - The C# time-code math divides by the configured frame rate itself, not by
//!   the exact `24000/1001` rate the crate uses elsewhere; the port keeps the
//!   C# arithmetic so a cue reads back at the same millisecond.
//! - The C# `Math.Round` is banker's rounding; the port rounds half away from
//!   zero. The two differ only for a frame count that lands exactly on a
//!   half-millisecond.
//! - The C# `Sptx.IsMine` defers to its base `IsMine`, which loads the whole
//!   file and counts the cues it got to decide whether the format claims it.
//!   The port checks the shape instead: the size window, the `.sptx` extension,
//!   a first byte above 10 with a zero after it, and sixteen ASCII digits where
//!   that first byte points, the record head the reader scans for. A file that
//!   passes the shape check and then fails to parse is reported as a load
//!   failure, not as a file Sptx declines.

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::{UTF_16LE, WINDOWS_1252};

use crate::{BinarySubtitleFormat, FormatError};

/// The C# `GeneralSettings.DefaultFrameRate`, used to read frame counts.
const FRAME_RATE: f64 = 23.976;
/// The most milliseconds a cue may hold, and the ceiling for a parsed time.
const MAX_SUPPORTED: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// The size window both C# detectors accept.
const MINIMUM_FILE_LENGTH: usize = 100;
const MAXIMUM_FILE_LENGTH: usize = 1_023_999;

/// Spt (`.spt`).
#[derive(Debug)]
pub struct Spt;

/// Sptx (`.sptx`).
#[derive(Debug)]
pub struct Sptx;

impl Spt {
    /// Read every cue, as the C# reader walks the records.
    fn load_bytes(bytes: &[u8]) -> Result<Vec<Paragraph>, FormatError> {
        if bytes.is_empty() {
            return Err(FormatError::LoadFailed("the file is empty".to_string()));
        }
        let mut paragraphs = Vec::new();
        let mut index = bytes[0] as usize;
        let mut errors = 0usize;
        while index < bytes.len() {
            match Self::parse_record(bytes, &mut index) {
                Some(paragraph) => paragraphs.push(paragraph),
                None => errors += 1,
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Spt record carried cue text ({errors} skipped)"
            )));
        }
        Ok(paragraphs)
    }

    /// One record, advancing `index` past it the way the C# reader does.
    fn parse_record(bytes: &[u8], index: &mut usize) -> Option<Paragraph> {
        let start = *index;
        // The 16-byte time-code block, the 20-byte marker block and the four
        // bytes of lengths must be inside the file.
        if start + 16 + 20 + 4 >= bytes.len() {
            *index = start + 16 + 20 + 4;
            return None;
        }
        let first_length = bytes[start + 16 + 20] as usize;
        let second_length = bytes[start + 16 + 20 + 4] as usize;
        let all_italic = bytes[start + 16 + 4] == 1;
        if first_length == 0 && second_length == 0 {
            *index = start + 16 + 20 + 16;
            return None;
        }

        let text_start = start + 16 + 20 + 16;
        let text = decode_ansi(bytes, text_start, first_length);
        let text = match text {
            Some(text) => text,
            None => {
                // The C# catch block: the record is skipped, the index still
                // moves past the whole record.
                *index = start.saturating_add(16 + 20 + 16 + first_length + second_length);
                return None;
            }
        };
        let mut text = fix_italics(&text);
        if second_length > 0 {
            let second = decode_ansi(bytes, text_start + first_length, second_length);
            let Some(second) = second else {
                *index = start.saturating_add(16 + 20 + 16 + first_length + second_length);
                return None;
            };
            text.push('\n');
            text.push_str(&second);
        }
        let start_time = time_code_from_ascii(bytes, start);
        let end_time = time_code_from_ascii(bytes, start + 8);
        let (start_time, end_time) = match (start_time, end_time) {
            (Some(start), Some(end)) => (start, end),
            _ => {
                *index = start.saturating_add(16 + 20 + 16 + first_length + second_length);
                return None;
            }
        };
        if all_italic {
            text = format!("<i>{}</i>", text.trim());
        }

        *index = start.saturating_add(16 + 20 + 16 + first_length + second_length);
        Some(Paragraph::new(0, text, start_time, end_time))
    }
}

impl Sptx {
    /// Read every cue, as the C# reader scans for the next time-code block.
    fn load_bytes(bytes: &[u8]) -> Result<Vec<Paragraph>, FormatError> {
        if bytes.is_empty() {
            return Err(FormatError::LoadFailed("the file is empty".to_string()));
        }
        let mut paragraphs = Vec::new();
        let mut index = bytes[0] as usize;
        while let Some(paragraph) = Self::parse_record(bytes, &mut index) {
            paragraphs.push(paragraph);
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Sptx record carried cue text".to_string(),
            ));
        }
        Ok(paragraphs)
    }

    /// One record, or `None` when no further record is inside the file.
    ///
    /// The C# reader scans forward one byte at a time until it finds sixteen
    /// ASCII digits, so the index lands in the middle of the previous record's
    /// text and has to be searched rather than stepped.
    fn parse_record(bytes: &[u8], index: &mut usize) -> Option<Paragraph> {
        while index.saturating_add(50) <= bytes.len() {
            let start = *index;
            if !(0..16).all(|offset| bytes.get(start + offset).is_some_and(u8::is_ascii_digit)) {
                *index += 1;
                continue;
            }
            let all_italic = bytes.get(start + 16 + 4) == Some(&1);
            let first_length = bytes[start + 16 + 20] as usize;
            let second_length = bytes[start + 16 + 26] as usize;
            let mut length = first_length;
            if length == 0 || (length > 200 && second_length < 200) {
                length = second_length;
            }
            if start + 16 + 34 + length >= bytes.len() {
                *index += 1;
                continue;
            }

            let text = if length > 0 {
                decode_utf16(bytes, start + 16 + 34, length)
            } else {
                Some(String::new())
            };
            let text = match text {
                Some(text) => fix_italics(&text),
                None => {
                    *index += 1;
                    continue;
                }
            };
            let (Some(start_time), Some(end_time)) = (
                time_code_from_ascii(bytes, start),
                time_code_from_ascii(bytes, start + 8),
            ) else {
                *index += 1;
                continue;
            };
            let text = if all_italic {
                format!("<i>{}</i>", text.trim())
            } else {
                text
            };

            *index += 16;
            return Some(Paragraph::new(0, text, start_time, end_time));
        }
        None
    }
}

impl BinarySubtitleFormat for Spt {
    fn extension(&self) -> &str {
        "spt"
    }

    fn name(&self) -> &str {
        "spt"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        let in_window = bytes.len() > MINIMUM_FILE_LENGTH && bytes.len() < MAXIMUM_FILE_LENGTH;
        in_window
            && bytes.first().is_some_and(|byte| *byte > 10)
            && bytes.get(1) == Some(&0)
            && file_name.to_ascii_lowercase().ends_with(".spt")
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = Self::load_bytes(bytes)?;
        store(subtitle, paragraphs);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        // The C# writer is a stub that never writes a time code or cue text.
        Err(FormatError::SerializeFailed(
            "Spt is read-only: the C# writer never writes cue data".to_string(),
        ))
    }
}

/// Whether the record the first byte points at begins the way an Sptx record
/// does: sixteen ASCII digits, the start time-code block and the end one, the
/// same block `Sptx::parse_record` scans the file for.
///
/// The check reads one record head and stops. It walks no further records,
/// decodes no text and looks at no cue bytes, so it costs the same whatever the
/// file holds.
fn looks_like_sptx(bytes: &[u8]) -> bool {
    let Some(&first) = bytes.first() else {
        return false;
    };
    let offset = first as usize;
    bytes
        .get(offset..offset + 16)
        .is_some_and(|head| head.iter().all(u8::is_ascii_digit))
}

impl BinarySubtitleFormat for Sptx {
    fn extension(&self) -> &str {
        "sptx"
    }

    fn name(&self) -> &str {
        "sptx"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        let in_window = bytes.len() > MINIMUM_FILE_LENGTH && bytes.len() < MAXIMUM_FILE_LENGTH;
        in_window
            && bytes.first().is_some_and(|byte| *byte > 10)
            && bytes.get(1) == Some(&0)
            && looks_like_sptx(bytes)
            && file_name.to_ascii_lowercase().ends_with(".sptx")
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = Self::load_bytes(bytes)?;
        store(subtitle, paragraphs);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "Sptx is read-only: the C# writer is not supported".to_string(),
        ))
    }
}

/// Number the parsed cues and put them in the subtitle.
fn store(subtitle: &mut Subtitle, paragraphs: Vec<Paragraph>) {
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    subtitle.footer.clear();
    for (index, mut paragraph) in paragraphs.into_iter().enumerate() {
        paragraph.number = index as i32 + 1;
        subtitle.paragraphs.push(paragraph);
    }
}

/// Decode `length` bytes of single-byte text, as C# `Encoding.Default` does.
fn decode_ansi(bytes: &[u8], start: usize, length: usize) -> Option<String> {
    let end = start.checked_add(length)?;
    let slice = bytes.get(start..end)?;
    let (text, _, _) = WINDOWS_1252.decode(slice);
    Some(text.into_owned())
}

/// Decode `length` bytes of UTF-16 little endian text.
fn decode_utf16(bytes: &[u8], start: usize, length: usize) -> Option<String> {
    let end = start.checked_add(length)?;
    let slice = bytes.get(start..end)?;
    let (text, _, _) = UTF_16LE.decode(slice);
    Some(text.into_owned())
}

/// Eight ASCII digits to a time code, as the C# `GetTimeCode` reads them.
fn time_code_from_ascii(bytes: &[u8], start: usize) -> Option<TimeCode> {
    let slice = bytes.get(start..start + 8)?;
    if !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let text = std::str::from_utf8(slice).ok()?;
    let hours: i64 = text.get(0..2)?.parse().ok()?;
    let minutes: i64 = text.get(2..4)?.parse().ok()?;
    let seconds: i64 = text.get(4..6)?.parse().ok()?;
    let frames: i64 = text.get(6..8)?.parse().ok()?;
    let milliseconds = (1000.0 / FRAME_RATE * frames as f64).round();
    let milliseconds = if milliseconds > 999.0 {
        999.0
    } else {
        milliseconds
    };
    let total = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + milliseconds;
    if total.is_finite() && (0.0..=MAX_SUPPORTED).contains(&total) {
        Some(TimeCode::new(total))
    } else {
        None
    }
}

/// The C# `FixItalics`: `<` and `>` in the cue text become italic markers.
fn fix_italics(text: &str) -> String {
    if !text.contains('<') || !text.contains('>') {
        return text.to_string();
    }
    let mut output = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        match character {
            '<' => output.push_str(" <i>"),
            '>' => output.push_str("</i> "),
            _ => output.push(character),
        }
    }
    output
        .replace("  ", " ")
        .replace("\r\n ", "\r\n")
        .replace(" \r\n", "\r\n")
        .replace("\n ", "\n")
        .replace(" \n", "\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an Spt record around a cue, following the C# field offsets.
    fn spt_record(start: &str, end: &str, first: &str, second: &str, italic: bool) -> Vec<u8> {
        let mut record = Vec::new();
        record.extend_from_slice(start.as_bytes());
        record.extend_from_slice(end.as_bytes());
        record.extend_from_slice(&[0u8; 4]);
        record.push(u8::from(italic));
        record.extend_from_slice(&[0u8; 15]);
        record.push(first.len() as u8);
        record.extend_from_slice(&[0u8; 3]);
        record.push(second.len() as u8);
        record.extend_from_slice(&[0u8; 11]);
        record.extend_from_slice(first.as_bytes());
        record.extend_from_slice(second.as_bytes());
        record
    }

    /// Wrap records in the file shape both readers expect: one byte of first
    /// cue offset, then the records.
    ///
    /// The offset is 24: the C# detector wants a first byte above 10 and a
    /// second byte of zero, which is what a file whose header holds no cue
    /// looks like. The bytes between the two are the header.
    fn spt_file(offset: usize, records: &[Vec<u8>]) -> Vec<u8> {
        let mut file = vec![offset as u8];
        file.extend(std::iter::repeat_n(0u8, offset - 1));
        for record in records {
            file.extend_from_slice(record);
        }
        // Keep the file inside both detectors' size window, with room after
        // the last record the way a real file has.
        while file.len() < 300 {
            file.push(0);
        }
        file
    }

    /// Build an Sptx record: two eight-digit clocks, a marker block, two line
    /// lengths and UTF-16 text at offset 50.
    fn sptx_record(start: &str, end: &str, text: &str, italic: bool) -> Vec<u8> {
        let mut record = Vec::new();
        record.extend_from_slice(start.as_bytes());
        record.extend_from_slice(end.as_bytes());
        record.extend_from_slice(&[0u8; 4]);
        record.push(u8::from(italic));
        record.extend_from_slice(&[0u8; 15]);
        // Offset 36: the first line length.
        record.push(text.encode_utf16().count() as u8 * 2);
        record.extend_from_slice(&[0u8; 5]);
        // Offset 42: the second line length.
        record.push(0);
        record.extend_from_slice(&[0u8; 7]);
        // Offset 50: the text.
        for unit in text.encode_utf16() {
            record.extend_from_slice(&unit.to_le_bytes());
        }
        record
    }

    fn sptx_file(offset: usize, records: &[Vec<u8>]) -> Vec<u8> {
        let mut file = vec![offset as u8];
        file.extend(std::iter::repeat_n(0u8, offset - 1));
        for record in records {
            file.extend_from_slice(record);
        }
        while file.len() < 300 {
            file.push(0);
        }
        file
    }

    fn load_spt(bytes: &[u8]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        Spt.load_subtitle_bytes(&mut subtitle, bytes, "clip.spt")
            .expect("the fixture loads");
        subtitle
    }

    fn load_sptx(bytes: &[u8]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        Sptx.load_subtitle_bytes(&mut subtitle, bytes, "clip.sptx")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn an_spt_file_reads_cues_with_two_lines_and_italics() {
        let file = spt_file(
            24,
            &[
                spt_record("00000100", "00000300", "First line", "second line", false),
                spt_record("00000500", "00000800", "whispered", "", true),
            ],
        );
        assert!(Spt.is_mine_bytes(&file, "clip.spt"));
        let reloaded = load_spt(&file);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(reloaded.paragraphs[1].text, "<i>whispered</i>");
        assert_eq!(reloaded.paragraphs[1].number, 2);
    }

    #[test]
    fn an_spt_file_rereads_the_same_cues() {
        let file = spt_file(
            24,
            &[spt_record("00000100", "00000300", "Très bien", "", false)],
        );
        let first = load_spt(&file);
        // Read-only, as in C#: the writer refuses rather than writing a stub.
        assert!(Spt.to_bytes(&first).is_err());
        let second = load_spt(&file);
        assert_eq!(first.paragraphs.len(), second.paragraphs.len());
        assert_eq!(first.paragraphs[0].text, second.paragraphs[0].text);
        assert_eq!(
            first.paragraphs[0].start_time.total_milliseconds(),
            second.paragraphs[0].start_time.total_milliseconds()
        );
    }

    #[test]
    fn an_sptx_file_reads_unicode_and_the_italic_flag() {
        let file = sptx_file(
            24,
            &[
                sptx_record("00000200", "00000600", "Très bien 第二行", false),
                sptx_record("00001000", "00001200", "whispered", true),
            ],
        );
        assert!(Sptx.is_mine_bytes(&file, "clip.sptx"));
        let reloaded = load_sptx(&file);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien 第二行");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            2000.0
        );
        assert_eq!(reloaded.paragraphs[0].end_time.total_milliseconds(), 6000.0);
        assert_eq!(reloaded.paragraphs[1].text, "<i>whispered</i>");
    }

    #[test]
    fn an_sptx_file_rereads_the_same_cues() {
        let file = sptx_file(24, &[sptx_record("00000200", "00000600", "مرحبا", false)]);
        let first = load_sptx(&file);
        assert!(Sptx.to_bytes(&first).is_err());
        let second = load_sptx(&file);
        assert_eq!(first.paragraphs[0].text, second.paragraphs[0].text);
        assert_eq!(
            first.paragraphs[0].end_time.total_milliseconds(),
            second.paragraphs[0].end_time.total_milliseconds()
        );
    }

    #[test]
    fn angle_brackets_in_a_cue_become_italic_markers() {
        let file = spt_file(
            24,
            &[spt_record("00000100", "00000300", "a < b > c", "", false)],
        );
        let reloaded = load_spt(&file);
        assert_eq!(reloaded.paragraphs[0].text, "a <i> b </i> c");
    }

    #[test]
    fn a_plain_text_file_is_not_claimed_by_either_reader() {
        let mut padded = b"1\n00:00:01,000 --> 00:00:04,000\nHello\n".to_vec();
        while padded.len() < 300 {
            padded.push(b' ');
        }
        assert!(!Spt.is_mine_bytes(&padded, "clip.spt"));
        assert!(!Sptx.is_mine_bytes(&padded, "clip.sptx"));
        let mut subtitle = Subtitle::empty();
        assert!(
            Spt.load_subtitle_bytes(&mut subtitle, &padded, "clip.spt")
                .is_err()
        );
        assert!(
            Sptx.load_subtitle_bytes(&mut subtitle, &padded, "clip.sptx")
                .is_err()
        );
    }

    #[test]
    fn the_wrong_extension_or_a_short_file_is_not_claimed() {
        let file = spt_file(
            24,
            &[spt_record("00000100", "00000300", "hello", "", false)],
        );
        assert!(
            !Spt.is_mine_bytes(&file, "clip.txt"),
            "the extension is part of the shape"
        );
        assert!(!Spt.is_mine_bytes(&file[..20], "clip.spt"), "too short");
        assert!(!Sptx.is_mine_bytes(&file, "clip.spt"));
        assert!(Spt.is_mine_bytes(&file, "CLIP.SPT"));
    }

    #[test]
    fn a_well_formed_sptx_file_is_claimed_by_its_shape() {
        let file = sptx_file(
            24,
            &[sptx_record("00000200", "00000600", "Très bien", false)],
        );
        assert!(Sptx.is_mine_bytes(&file, "clip.sptx"));
        // Detection and the parse agree on the file the shape describes: a
        // detector that claims a file which then refuses to load is guessing.
        assert_eq!(load_sptx(&file).paragraphs.len(), 1);
    }

    #[test]
    fn an_sptx_file_whose_record_head_is_not_a_time_code_is_not_claimed() {
        // The right size window and the right extension, but the bytes the
        // first byte points at are not two eight-digit clocks. The C# detector
        // rejected these by failing the parse; the port rejects them on the
        // shape, and the parse refuses them all the same.
        let file = sptx_file(24, &[vec![b'A'; 60]]);
        assert!(!Sptx.is_mine_bytes(&file, "clip.sptx"));
        let mut subtitle = Subtitle::empty();
        assert!(
            Sptx.load_subtitle_bytes(&mut subtitle, &file, "clip.sptx")
                .is_err()
        );
    }

    #[test]
    fn a_corrupt_text_region_is_claimed_but_fails_the_load() {
        // The record head is intact and the file is big enough, but the cue
        // text the record promises is not all there. Detection is structural:
        // the detector still claims the file, and the parse failure has to
        // reach the caller instead of hiding as "not my format".
        let text = "abcdefghij".repeat(6);
        let mut file = sptx_file(24, &[sptx_record("00000200", "00000600", &text, false)]);
        file.truncate(24 + 50 + 60);
        assert!(Sptx.is_mine_bytes(&file, "clip.sptx"));
        let mut subtitle = Subtitle::empty();
        assert!(
            Sptx.load_subtitle_bytes(&mut subtitle, &file, "clip.sptx")
                .is_err()
        );
    }

    #[test]
    fn a_truncated_sptx_file_is_not_claimed() {
        let file = sptx_file(24, &[sptx_record("00000200", "00000600", "hello", false)]);
        // The header and a few bytes of the first record: below the size
        // window, and never enough bytes left to read a record head.
        for cut in [1, 24, 32, 60] {
            assert!(
                !Sptx.is_mine_bytes(&file[..cut], "clip.sptx"),
                "the file cut at {cut} bytes is claimed"
            );
        }
        // Inside the window, but only the start time code survived the cut, so
        // the sixteen bytes at the offset are not all digits.
        let mut cut_record = sptx_file(24, &[]);
        cut_record[24..32].copy_from_slice(b"00000200");
        cut_record.truncate(120);
        assert!(!Sptx.is_mine_bytes(&cut_record, "clip.sptx"));
        // Inside the window, but the offset points past what is left of the
        // file, so there is no record head to read at all.
        let mut pointing_past_the_end = sptx_file(200, &[]);
        pointing_past_the_end.truncate(150);
        assert!(!Sptx.is_mine_bytes(&pointing_past_the_end, "clip.sptx"));
    }

    #[test]
    fn an_sptx_file_with_the_wrong_extension_is_not_claimed() {
        let file = sptx_file(24, &[sptx_record("00000200", "00000600", "hello", false)]);
        assert!(!Sptx.is_mine_bytes(&file, "clip.spt"));
        assert!(!Sptx.is_mine_bytes(&file, "clip.txt"));
        assert!(Sptx.is_mine_bytes(&file, "CLIP.SPTX"));
    }

    #[test]
    fn a_payload_that_only_looks_like_an_sptx_header_is_not_claimed() {
        // A first byte above 10 and a zero after it are two bytes of shape; the
        // record head is the part that says the file is Sptx. This payload has
        // digits in it, every third byte, but no sixteen-digit block where the
        // header says the first record starts.
        let mut payload = vec![24u8, 0];
        for index in 0..200 {
            payload.push(if index % 3 == 0 {
                b'7'
            } else {
                b'a' + (index % 26) as u8
            });
        }
        assert!(payload.len() > MINIMUM_FILE_LENGTH);
        assert!(!Sptx.is_mine_bytes(&payload, "clip.sptx"));

        // A whole time-code block in the wrong place does not help either. The
        // detector reads the record the header points at; it does not scan the
        // file for one, which is what the C# parse-and-count detector did.
        let mut displaced = vec![24u8, 0];
        displaced.extend(std::iter::repeat_n(b'x', 24));
        displaced.extend_from_slice(b"0000000100000002");
        displaced.extend(std::iter::repeat_n(b'x', 300));
        assert!(!Sptx.is_mine_bytes(&displaced, "clip.sptx"));
    }
}
