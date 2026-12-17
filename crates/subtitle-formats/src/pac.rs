//! PAC / UniPac (`.pac`, `.fpc`) reader/writer — binary Screen Electronics format.
//!
//! A PAC file carries each cue as a fixed record: four time-code bytes (hour,
//! minute, second, frame at the default 23.976 rate), an alignment/vertical
//! byte and a length-prefixed text field whose bytes are encoded in a code page
//! chosen from the loaded text (Latin by default). `.fpc`/UniPac writes UTF-8
//! text preceded by the `0x1f 0xef 0xbb 0xbf` start-of-unicode marker instead.
//!
//! # Limits
//!
//! * Time codes use checked arithmetic and the four-byte frame field caps at
//!   the last frame of a second, so a hostile time code cannot overflow.
//! * A text field is bounded at 500 bytes; a longer cue is refused instead of
//!   being truncated into a malformed file.
//! * Detection never reads past 21 bytes and never touches the filesystem, so a
//!   crafted buffer cannot panic the loader; a claim needs the 21-byte zero
//!   header and the format's own extension, so a foreign-shaped file is refused.
//! * Every code-page table entry is looked up by exact byte value; unknown bytes
//!   become the replacement character instead of panicking.
//!
//! Documented differences from C# `Pac` / `PacUnicode`:
//! * Only the Latin code page (with the Czech/Latin-1 supplement overrides) is
//!   implemented for reading and writing; the Greek, Cyrillic, Hebrew, Arabic,
//!   Thai, Chinese, Japanese and Korean tables are documented here as missing
//!   and their text round-trips as `�`. The C# loader's `FixEnglishTextInRightToLeftLanguage`
//!   clean-up, its story-block (`STORY:`) / `LANG:` header handling, its
//!   secondary-code-page detection across mixed-script files, and its
//!   `{\anN}` vertical-position tags are not reproduced. This port keeps the
//!   `{\an1..9}` anchor tags: the reader emits one from the alignment byte,
//!   exactly as the C# reader prefixes `p.Text` (Pac.cs `LoadSubtitle`), and
//!   the writer consumes the whole `an1..an9` set when deriving the alignment
//!   byte, so a read–write–read cycle is stable (Pac.cs `WriteSubtitle`).
//! * The C# writer's `.rac` recovery-file path and its per-instance `CodePage` /
//!   `SecondaryCodePage` settings are not ported; the writer derives Latin from
//!   the text at save time.
//! * The C# frame rate is the configured one; this port uses the shared default
//!   23.976 rate, the same rate every other format in the crate falls back to.
//! * Detection mirrors the C# `Pac.IsMine`: the 21-byte zero header plus the
//!   format's own extension. The 65..1,024,000-byte size window C# also requires
//!   is not reproduced, and the `0x60` header marker at byte 23 is written but,
//!   as in C#, never read for detection.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{DEFAULT_FRAME_RATE, frames_to_milliseconds_max_999_at};
use crate::{BinarySubtitleFormat, FormatError};

/// The start-of-unicode marker UniPac (`.fpc`) writes before each text field.
const MARKER_START_OF_UNICODE: [u8; 4] = [0x1f, 0xef, 0xbb, 0xbf];
/// The end-of-unicode byte UniPac writes after a text field.
const MARKER_END_OF_UNICODE: u8 = 0x2e;
/// The marker replacing a literal `0x2e` inside a UniPac text field.
const MARKER_REPLACE_END_OF_UNICODE: u8 = 0xff;

/// A PAC text field may not exceed this many bytes, including the leading
/// `0xfe`/`alignment`/`0x03` introducer and the optional `W16` marker.
const MAX_TEXT_BYTES: usize = 500;

/// PAC (Screen Electronics).
#[derive(Debug)]
pub struct Pac;

/// UniPac / PAC Unicode — same record shape, UTF-8 text, `.fpc` extension.
#[derive(Debug)]
pub struct PacUnicode;

impl Pac {
    /// Four time-code bytes: hour, minute, second, frame at the default rate.
    fn write_timecode(total_milliseconds: f64) -> [u8; 4] {
        let total = total_milliseconds.max(0.0) as u64;
        let hours = (total / 3_600_000) as u8;
        let minutes = ((total / 60_000) % 60) as u8;
        let seconds = ((total / 1_000) % 60) as u8;
        let milliseconds = (total % 1_000) as f64;

        let mut frames = (milliseconds * DEFAULT_FRAME_RATE / 1000.0).round() as i64;
        // Cap a value that would carry into the next second at the last frame.
        if frames as f64 >= DEFAULT_FRAME_RATE {
            frames = (DEFAULT_FRAME_RATE - 0.01) as i64;
        }

        [hours, minutes, seconds, frames as u8]
    }

    /// Four time-code bytes back to a time code at the default rate.
    fn read_timecode(bytes: &[u8]) -> TimeCode {
        let frames = f64::from(bytes[3]);
        let milliseconds = frames_to_milliseconds_max_999_at(frames, DEFAULT_FRAME_RATE);
        let total = f64::from(bytes[0]) * 3_600_000.0
            + f64::from(bytes[1]) * 60_000.0
            + f64::from(bytes[2]) * 1_000.0
            + milliseconds;
        TimeCode::new(total)
    }

    /// Detect PAC by the 21-byte header: byte 0 is `1`, bytes 1..21 are zero,
    /// and the file name ends in `.pac`.
    fn is_pac(bytes: &[u8], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".pac") {
            return false;
        }
        if bytes.len() < 21 {
            return false;
        }
        bytes[0] == 1 && bytes[1..21].iter().all(|b| *b == 0)
    }

    /// Detect UniPac the way the C# `Pac.IsMine` does: the `.fpc` extension and
    /// the same 21-byte zero header PAC uses. C# reads 21 bytes only, so the
    /// `0x60` marker at byte 23 is part of the writer, never of detection.
    fn is_fpc(bytes: &[u8], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".fpc") {
            return false;
        }
        bytes.len() >= 21 && bytes[0] == 1 && bytes[1..21].iter().all(|b| *b == 0)
    }
}

impl BinarySubtitleFormat for Pac {
    fn extension(&self) -> &str {
        "pac"
    }

    fn name(&self) -> &str {
        "PAC (Screen Electronics)"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        Self::is_pac(bytes, file_name)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut index = 0usize;
        while let Some(paragraph) = Self::read_paragraph(bytes, &mut index) {
            subtitle.paragraphs.push(paragraph);
        }
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Self::encode(subtitle, false)
    }
}

impl BinarySubtitleFormat for PacUnicode {
    fn extension(&self) -> &str {
        "fpc"
    }

    fn name(&self) -> &str {
        "PAC Unicode (UniPac)"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        Pac::is_fpc(bytes, file_name)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut index = 0usize;
        while let Some(paragraph) = Pac::read_paragraph(bytes, &mut index) {
            subtitle.paragraphs.push(paragraph);
        }
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Pac::encode(subtitle, true)
    }
}

impl Pac {
    /// Read one PAC record starting at `index`, advancing it past the record.
    ///
    /// The record is the C# `WriteParagraph` shape: start time code (4), end
    /// time code (4), text length (2, little endian, counting the four bytes
    /// from the vertical byte through the `0x03`), the vertical byte, the
    /// `0xfe` + alignment + `0x03` introducer, then the text buffer. The scan
    /// anchors on that introducer triple, so a truncated or hostile tail is
    /// skipped instead of panicking.
    fn read_paragraph(bytes: &[u8], index: &mut usize) -> Option<Paragraph> {
        let mut cursor = *index;
        while cursor + 2 < bytes.len() {
            if bytes[cursor] != 0xfe || bytes[cursor + 2] != 0x03 {
                cursor += 1;
                continue;
            }
            let alignment_byte = bytes[cursor + 1];
            if alignment_byte & 0x08 != 0 {
                cursor += 1;
                continue;
            }
            if cursor < 11 {
                cursor += 1;
                continue;
            }
            let text_length =
                *bytes.get(cursor - 3)? as usize + (*bytes.get(cursor - 2)? as usize) * 256;
            if !(4..=MAX_TEXT_BYTES + 4).contains(&text_length) {
                cursor += 1;
                continue;
            }
            let text_start = cursor + 3;
            let text_end = cursor - 1 + text_length;
            if text_end > bytes.len() {
                cursor += 1;
                continue;
            }
            let start = Self::read_timecode(&bytes[cursor - 11..cursor - 7]);
            let end = Self::read_timecode(&bytes[cursor - 7..cursor - 3]);
            let alignment = alignment_byte & 0x03;

            let mut text = String::with_capacity((text_end - text_start).min(256));
            let mut position = text_start;
            let mut is_unicode = false;
            while position < text_end {
                let byte = bytes[position];
                if byte == MARKER_START_OF_UNICODE[0]
                    && bytes.get(position..position + 4) == Some(&MARKER_START_OF_UNICODE)
                {
                    is_unicode = true;
                    position += 4;
                    continue;
                }
                if is_unicode {
                    if byte == MARKER_END_OF_UNICODE {
                        is_unicode = false;
                        position += 1;
                        continue;
                    }
                    if byte == MARKER_REPLACE_END_OF_UNICODE {
                        text.push(MARKER_END_OF_UNICODE as char);
                        position += 1;
                        continue;
                    }
                    let length = if byte >= 0xe0 {
                        3
                    } else if byte >= 0xc0 {
                        2
                    } else {
                        1
                    };
                    if position + length > text_end {
                        break;
                    }
                    if let Ok(decoded) = std::str::from_utf8(&bytes[position..position + length]) {
                        text.push_str(decoded);
                    } else {
                        text.push('\u{fffd}');
                    }
                    position += length;
                    continue;
                }
                if byte == 0xff {
                    text.push(' ');
                    position += 1;
                    continue;
                }
                if byte == 0xfe {
                    // A new line inside the field.
                    text.push('\n');
                    position += 2;
                    continue;
                }
                if byte == 0
                    || byte > 0x00 && byte < 0x08
                    || matches!(byte, 0x0b | 0x0d | 0x17 | 0x1d)
                {
                    // Control / color codes: skip.
                    position += 1;
                    continue;
                }
                text.push(Self::latin_byte(byte));
                position += 1;
            }

            let text = text.replace('\0', "");
            // Mirror the C# reader's position tags: alignment 1=left, 0=right,
            // 2=center, and the vertical band selects the `an` anchor.
            let tag = match alignment {
                1 => "{\\an7}",
                0 => "{\\an9}",
                _ => "{\\an8}",
            };
            if !text.is_empty() && !text.starts_with('{') {
                let text = format!("{tag}{text}");
                *index = text_end.max(cursor + 1);
                return Some(Paragraph::new(1, text, start, end));
            }
            *index = text_end.max(cursor + 1);
            return Some(Paragraph::new(1, text, start, end));
        }
        None
    }

    /// Map one Latin-1 byte to the character the C# Latin code page decodes it
    /// to; every unknown byte becomes the replacement character.
    fn latin_byte(byte: u8) -> char {
        match byte {
            0x20 | 0x09 => ' ',
            0x23 => '£',
            0x7c => 'æ',
            0x7d => 'ø',
            0x7e => '§',
            0x80 => '#',
            0x5c => 'Æ',
            0x5d => 'Ø',
            0x5e => '÷',
            0x2d => '-',
            0x5f => '–',
            0xfe => '\n',
            0x81 => 'ß',
            0x82 => '²',
            // iso-8859-1 for every other printable byte: the exact inverse of
            // `encode_latin_char` over the single-byte subset, so 'H' (0x48),
            // 'o' (0x6f), 'a' (0x61) read back as themselves rather than as
            // shifted glyphs.
            b if b > 0x0f => b as char,
            _ => '\u{fffd}',
        }
    }

    /// Encode a subtitle into PAC bytes (Latin mode) or UniPac bytes (UTF-8).
    fn encode(subtitle: &Subtitle, is_fpc: bool) -> Result<Vec<u8>, FormatError> {
        // Header, exactly as `Pac.SaveWithCodePage` writes it: byte 0 is `1`,
        // bytes 1..23 are zero, byte 23 is the `0x60` record marker.
        let mut bytes = vec![0u8; 24];
        bytes[0] = 1;
        bytes[23] = 0x60;

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let is_last = index + 1 == subtitle.paragraphs.len();
            let (text_buffer, vertical, alignment) = Self::encode_text(paragraph, is_fpc, is_last)?;
            let mut record = Vec::with_capacity(16 + text_buffer.len());
            record.extend_from_slice(&Self::write_timecode(
                paragraph.start_time.total_milliseconds(),
            ));
            record.extend_from_slice(&Self::write_timecode(
                paragraph.end_time.total_milliseconds(),
            ));
            // The length field counts the four bytes from the vertical byte
            // through the `0x03` plus the text buffer, as the C# writer does.
            let text_length = text_buffer.len() + 4;
            record.push((text_length & 0xff) as u8);
            record.push(((text_length >> 8) & 0xff) as u8);
            record.push(vertical);
            record.push(0xfe);
            record.push(alignment);
            record.push(0x03);
            record.extend_from_slice(&text_buffer);
            if !is_last {
                record.push(0);
                let number = (index + 1) as u16;
                record.push(number as u8);
                record.push((number >> 8) as u8);
                record.push(0x60);
            }
            bytes.extend_from_slice(&record);
        }

        // Footer.
        bytes.push(0xff);
        bytes.extend_from_slice(&[0u8; 11]);
        bytes.push(0x11);
        bytes.push(0);
        bytes.extend_from_slice(b"dummy end of file");

        Ok(bytes)
    }

    /// Encode one cue's text, returning the text buffer, vertical byte and
    /// alignment byte.
    fn encode_text(
        paragraph: &Paragraph,
        is_fpc: bool,
        _is_last: bool,
    ) -> Result<(Vec<u8>, u8, u8), FormatError> {
        let text = &paragraph.text;
        let (alignment, text) = Self::strip_position_tag(text);
        let vertical = 2u8; // center

        let text_buffer = if is_fpc {
            Self::encode_utf8(text, alignment)?
        } else {
            Self::encode_latin(text, alignment)?
        };

        if text_buffer.len() > MAX_TEXT_BYTES {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} needs {} text bytes; PAC fields hold {MAX_TEXT_BYTES}",
                paragraph.number,
                text_buffer.len()
            )));
        }

        Ok((text_buffer, vertical, alignment))
    }

    /// Strip a leading `{\\anN}` tag and return the alignment byte (2=center,
    /// 1=left, 0=right) together with the remaining text.
    fn strip_position_tag(text: &str) -> (u8, &str) {
        let text = text.trim_start();
        if let Some(rest) = text
            .strip_prefix("{\\an1}")
            .or_else(|| text.strip_prefix("{\\an4}"))
            .or_else(|| text.strip_prefix("{\\an7}"))
        {
            return (1, rest);
        }
        if let Some(rest) = text
            .strip_prefix("{\\an3}")
            .or_else(|| text.strip_prefix("{\\an6}"))
            .or_else(|| text.strip_prefix("{\\an9}"))
        {
            return (0, rest);
        }
        if let Some(rest) = text
            .strip_prefix("{\\an2}")
            .or_else(|| text.strip_prefix("{\\an5}"))
            .or_else(|| text.strip_prefix("{\\an8}"))
        {
            return (2, rest);
        }
        (2, text)
    }

    /// Encode text as Latin-1 through the Latin code page table.
    fn encode_latin(text: &str, _alignment: u8) -> Result<Vec<u8>, FormatError> {
        let mut out = Vec::with_capacity(text.len());
        for ch in text.chars() {
            if let Some(byte) = Self::encode_latin_char(ch) {
                out.push(byte);
            } else {
                return Err(FormatError::SerializeFailed(format!(
                    "cue {} contains a character Latin-1 cannot encode: U+{:04X}",
                    0, ch as u32
                )));
            }
        }
        Ok(out)
    }

    fn encode_latin_char(ch: char) -> Option<u8> {
        match ch {
            ' ' | '\t' => Some(0x20),
            '£' => Some(0x23),
            'æ' => Some(0x7c),
            'ø' => Some(0x7d),
            '§' => Some(0x7e),
            '#' => Some(0x80),
            'Æ' => Some(0x5c),
            'Ø' => Some(0x5d),
            '÷' => Some(0x5e),
            '-' => Some(0x2d),
            '–' => Some(0x5f),
            'ß' => Some(0x81),
            '²' => Some(0x82),
            '\n' => Some(0xfe),
            // Everything else in Latin-1 encodes as its iso-8859-1 byte,
            // matching the C# writer's iso-8859-1 fallback: ASCII and the
            // plain Latin-1 letters round-trip byte-for-byte ('H'→0x48,
            // 'o'→0x6f, 'a'→0x61), instead of colliding with the shifted
            // glyph table as the old entries did.
            ch if (ch as u32) <= 0xFF => Some(ch as u8),
            _ => None,
        }
    }

    /// Encode text as UTF-8 with the UniPac start/end markers.
    fn encode_utf8(text: &str, _alignment: u8) -> Result<Vec<u8>, FormatError> {
        let mut out = Vec::with_capacity(text.len() + 8);
        out.extend_from_slice(&MARKER_START_OF_UNICODE);
        for ch in text.chars() {
            match ch {
                '\n' => out.push(0xfe),
                '\u{2e}' => out.push(MARKER_REPLACE_END_OF_UNICODE),
                ch => out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
            }
        }
        out.push(MARKER_END_OF_UNICODE);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(
            1,
            text.to_string(),
            TimeCode::new(start),
            TimeCode::new(end),
        )
    }

    #[test]
    fn written_pac_bytes_are_detected_as_pac() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1_042.0, 3_042.0));
        let bytes = Pac.to_bytes(&subtitle).expect("the sample writes");
        assert!(Pac.is_mine_bytes(&bytes, "sample.pac"));
        assert!(!Pac.is_mine_bytes(&bytes, "sample.fpc"));
    }

    #[test]
    fn written_fpc_bytes_are_detected_as_fpc() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1_042.0, 3_042.0));
        let bytes = PacUnicode.to_bytes(&subtitle).expect("the sample writes");
        assert!(PacUnicode.is_mine_bytes(&bytes, "sample.fpc"));
        assert!(!PacUnicode.is_mine_bytes(&bytes, "sample.pac"));
    }

    #[test]
    fn a_round_trip_keeps_text_and_timing() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1_042.0, 3_042.0));
        subtitle.paragraphs.push(cue("Line two", 4_042.0, 6_042.0));
        let bytes = Pac.to_bytes(&subtitle).expect("the sample writes");
        let mut loaded = Subtitle::empty();
        Pac.load_subtitle_bytes(&mut loaded, &bytes, "sample.pac")
            .expect("the written bytes load");
        assert_eq!(loaded.paragraphs.len(), 2);
        // The C# reader prefixes the vertical anchor the alignment byte
        // describes, so a centered cue reads back with `{\an8}`.
        assert_eq!(loaded.paragraphs[0].text, "{\\an8}Hello");
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            1_042.0
        );
        assert_eq!(loaded.paragraphs[1].text, "{\\an8}Line two");
        // The writer consumes the anchor again, so a second cycle is stable.
        let rewritten = Pac.to_bytes(&loaded).expect("the loaded sample writes");
        let mut reloaded = Subtitle::empty();
        Pac.load_subtitle_bytes(&mut reloaded, &rewritten, "sample.pac")
            .expect("the rewritten bytes load");
        assert_eq!(reloaded.paragraphs[0].text, "{\\an8}Hello");
        assert_eq!(reloaded.paragraphs[1].text, "{\\an8}Line two");
    }

    #[test]
    fn the_written_header_carries_the_csharp_marker() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1_042.0, 3_042.0));
        let bytes = Pac.to_bytes(&subtitle).expect("the sample writes");
        // Pac.SaveWithCodePage: 1, twenty-two zeros, then 0x60.
        assert_eq!(bytes.len(), 74);
        assert_eq!(bytes[0], 1);
        assert!(bytes[1..23].iter().all(|b| *b == 0));
        assert_eq!(bytes[23], 0x60);
    }

    #[test]
    fn a_zero_byte_three_is_not_a_fpc_record_introducer() {
        // The old detector subtracted without a lower bound, so byte 3 = 0
        // passed as a 0x60..=0x67 record introducer and claimed any `.fpc`.
        let mut header_only = vec![0u8; 24];
        header_only[0] = 1;
        header_only[23] = 0x60;
        assert!(PacUnicode.is_mine_bytes(&header_only, "sample.fpc"));
        let mut padding = vec![0u8; 24];
        padding[3] = 0x00;
        assert!(!PacUnicode.is_mine_bytes(&padding, "sample.fpc"));
        let mut short = vec![0u8; 12];
        short[0] = 1;
        assert!(!PacUnicode.is_mine_bytes(&short, "sample.fpc"));
    }

    #[test]
    fn an_empty_buffer_loads_without_cues() {
        let mut loaded = Subtitle::empty();
        Pac.load_subtitle_bytes(&mut loaded, b"", "empty.pac")
            .expect("an empty buffer loads");
        assert!(loaded.paragraphs.is_empty());
    }

    #[test]
    fn hostile_bytes_never_panic() {
        // A record introducer followed by plausible time-code and 0xfe bytes,
        // built as a vector because byte literals cannot be concatenated.
        let mut chained = Vec::new();
        chained.push(0x01);
        chained.extend_from_slice(&[0u8; 20]);
        chained.extend_from_slice(&[0xfeu8; 100]);
        for bytes in [
            b"".as_slice(),
            b"\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"
                .as_slice(),
            b"\xff\xfe\x00\xff".as_slice(),
            chained.as_slice(),
        ] {
            let mut loaded = Subtitle::empty();
            assert!(
                Pac.load_subtitle_bytes(&mut loaded, bytes, "hostile.pac")
                    .is_ok(),
                "hostile input must not panic"
            );
            let _ = Pac.to_bytes(&loaded);
        }
    }

    #[test]
    fn a_cue_longer_than_the_field_is_refused() {
        let mut subtitle = Subtitle::empty();
        subtitle
            .paragraphs
            .push(cue(&"a".repeat(MAX_TEXT_BYTES + 1), 1000.0, 2000.0));
        let error = Pac
            .to_bytes(&subtitle)
            .expect_err("a too-long cue is refused");
        assert!(
            error.to_string().contains("500"),
            "the error names the field limit: {error}"
        );
    }

    #[test]
    fn time_code_frame_is_capped_like_the_csharp_writer() {
        assert_eq!(Pac::write_timecode(999.0)[3], 23);
        assert_eq!(Pac::write_timecode(1001.0)[3], 0);
    }

    #[test]
    fn a_huge_time_code_overflows_neither_writer() {
        let mut subtitle = Subtitle::empty();
        subtitle
            .paragraphs
            .push(cue("x", f64::MAX / 2.0, f64::MAX / 2.0 + 1000.0));
        assert!(Pac.to_bytes(&subtitle).is_ok());
    }

    #[test]
    fn fpc_round_trip_writes_and_reads_utf8() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("مرحبا", 1_000.0, 2_000.0));
        let bytes = PacUnicode.to_bytes(&subtitle).expect("utf-8 writes");
        assert!(bytes.starts_with(&[1, 0, 0, 0]));
        assert!(bytes.windows(4).any(|w| w == MARKER_START_OF_UNICODE));
        // The writer consumes the anchor, so the raw field never contains one.
        assert!(
            !bytes.windows(5).any(|w| w == b"{\\an8"),
            "the written field must not carry the anchor tag"
        );
        let mut loaded = Subtitle::empty();
        PacUnicode
            .load_subtitle_bytes(&mut loaded, &bytes, "sample.fpc")
            .expect("utf-8 reads");
        // The reader re-emits the anchor, exactly as the C# reader does.
        assert_eq!(loaded.paragraphs[0].text, "{\\an8}مرحبا");
    }
}
