//! Avid STL (`.stl`) reader/writer.
//!
//! This is the small binary format Avid's subtitle tools write, not EBU STL:
//! a 1024-byte header followed by fixed 128-byte blocks. Each block carries a
//! start and end time (hour, minute, second, frame) and a 112-byte text field.
//! The C# implementation is `AvidStl`; its writer leaves the header fields the
//! EBU standard defines mostly zero and marks text bytes with Windows-1252.
//!
//! The frame count has no frame-rate field, so the C# code converts frames with
//! the configured frame rate. This port uses the default 23.976 time-code rate
//! (`24000/1001`), the rate the rest of the crate uses where a format does not
//! carry its own.
//!
//! # Limits
//!
//! A text field holds 112 bytes. The C# writer truncates longer text; this port
//! refuses it instead, because a silent truncation loses subtitle text. Text
//! that Windows-1252 cannot represent is refused for the same reason.
//! A subtitle with more than 65,535 cues cannot be numbered in the block's
//! 16-bit subtitle-number field, so serialization fails rather than wrapping
//! the number and writing a malformed file.

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::WINDOWS_1252;

use crate::text;
use crate::{BinarySubtitleFormat, FormatError};

/// The 1024-byte general subtitle information block.
const HEADER_LEN: usize = 1024;
/// One text and timing information block.
const BLOCK_LEN: usize = 128;
/// The text bytes inside a block (offsets 16..128).
const TEXT_LEN: usize = 112;

/// The default frame rate the C# configuration uses.
const FRAME_RATE: f64 = text::DEFAULT_FRAME_RATE;
/// The exact NTSC rate the C# time-code conversion uses for 23.976.
const EXACT_FRAME_RATE: f64 = 24000.0 / 1001.0;
/// One frame in milliseconds.
const FRAME_MILLISECONDS: f64 = 1000.0 / EXACT_FRAME_RATE;

/// Avid's binary STL format.
#[derive(Debug)]
pub struct AvidStl;

impl AvidStl {
    /// The four time bytes C# `WriteTimeCode` writes: hours, minutes, seconds
    /// and the frame inside the second.
    fn write_timecode(total_milliseconds: f64) -> [u8; 4] {
        let total = total_milliseconds.max(0.0) as u64;
        let hours = (total / 3_600_000) as u8;
        let minutes = ((total / 60_000) % 60) as u8;
        let seconds = ((total / 1_000) % 60) as u8;
        let milliseconds = (total % 1_000) as f64;

        let mut frames = (milliseconds / FRAME_MILLISECONDS).round() as i64;
        // C# `MillisecondsToFramesMaxFrameRate` caps a value that would carry
        // into the next second at the last frame of this one.
        if frames as f64 >= FRAME_RATE {
            frames = (FRAME_RATE - 0.01) as i64;
        }

        [hours, minutes, seconds, frames as u8]
    }

    /// Four time bytes back to a time code, through the shared frame helper.
    fn read_timecode(bytes: &[u8]) -> TimeCode {
        let frames = f64::from(bytes[3]);
        let milliseconds = text::frames_to_milliseconds_max_999_at(frames, FRAME_RATE);
        let total = f64::from(bytes[0]) * 3_600_000.0
            + f64::from(bytes[1]) * 60_000.0
            + f64::from(bytes[2]) * 1_000.0
            + milliseconds;
        TimeCode::new(total)
    }

    /// Encode cue text into a fixed 112-byte field.
    ///
    /// `0x8a` is the line break (the C# writer replaces the platform newline
    /// with `Š`, Windows-1252 `0x8a`), and unused bytes are `0x8f`.
    fn encode_text(text: &str, cue: usize) -> Result<[u8; TEXT_LEN], FormatError> {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let encoded = normalized.replace('\n', "\u{0160}");
        let (bytes, _, had_errors) = WINDOWS_1252.encode(&encoded);
        if had_errors {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} contains a character Windows-1252 cannot write",
                cue + 1
            )));
        }
        if bytes.len() > TEXT_LEN {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} needs {} text bytes; the Avid STL field holds {TEXT_LEN}",
                cue + 1,
                bytes.len()
            )));
        }

        let mut field = [0x8f; TEXT_LEN];
        field[..bytes.len()].copy_from_slice(&bytes);
        Ok(field)
    }

    /// Decode a 112-byte text field the way the C# reader does: the padding
    /// byte and NUL are spaces, `0x8a` is a line break, then Windows-1252.
    fn decode_text(field: &[u8]) -> String {
        let cleaned: Vec<u8> = field
            .iter()
            .map(|byte| match *byte {
                0x8f | 0 => b' ',
                0x8a => b'\n',
                other => other,
            })
            .collect();
        // The C# reader asks `Trim()` for the result, so only the cue's own
        // leading and trailing whitespace is dropped.
        let (text, _, _) = WINDOWS_1252.decode(&cleaned);
        text.trim().to_string()
    }

    /// True when bytes look like the Avid header rather than an EBU STL one.
    fn header_is_avid(bytes: &[u8]) -> bool {
        if bytes.len() < HEADER_LEN || &bytes[0..3] != b"850" {
            return false;
        }
        // EBU STL puts its disk format code here ("STL25.01"). Avid leaves it
        // zero, which is what separates the two formats that share `.stl`.
        if bytes
            .get(3..11)
            .is_some_and(|code| code.starts_with(b"STL"))
        {
            return false;
        }
        true
    }

    /// The 16-bit subtitle number of a block, when the block is the last
    /// extension block of a group, as the C# detector requires.
    fn block_number(bytes: &[u8], offset: usize) -> Option<u16> {
        let block = bytes.get(offset..offset + BLOCK_LEN)?;
        if block[0] != 0 || block[3] != 0xff {
            return None;
        }
        Some(u16::from_le_bytes([block[1], block[2]]))
    }
}

impl BinarySubtitleFormat for AvidStl {
    fn extension(&self) -> &str {
        "stl"
    }

    fn name(&self) -> &str {
        "Avid STL"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if !Self::header_is_avid(bytes) {
            return false;
        }

        // A file with no cues is only the header. C# rejects it as too short,
        // but the writer can legitimately produce it, so it is recognized when
        // the two counts agree and the group count is the one the writer writes.
        if bytes.len() == HEADER_LEN {
            let count = &bytes[238..243];
            return count.iter().all(u8::is_ascii_digit)
                && &bytes[243..248] == count
                && &bytes[248..251] == b"001";
        }

        // The C# detector only considers files between 1,150 bytes and
        // 1,024,000 bytes; a smaller file cannot hold one complete block.
        if bytes.len() <= 1150 || bytes.len() >= 1_024_000 {
            return false;
        }

        // First C# rule: the first block is group 0, subtitle 0, last
        // extension block.
        if Self::block_number(bytes, HEADER_LEN) == Some(0) {
            return true;
        }

        // Second C# rule, only for `.stl`: a file whose first three blocks
        // number 1, 2 and 3.
        file_name.to_ascii_lowercase().ends_with(".stl")
            && Self::block_number(bytes, HEADER_LEN) == Some(1)
            && Self::block_number(bytes, HEADER_LEN + BLOCK_LEN) == Some(2)
            && Self::block_number(bytes, HEADER_LEN + 2 * BLOCK_LEN) == Some(3)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        let mut number = 1;
        let (blocks, _remainder) = bytes
            .get(HEADER_LEN..)
            .unwrap_or_default()
            .as_chunks::<BLOCK_LEN>();
        for block in blocks {
            let text = Self::decode_text(&block[16..]);
            if text.is_empty() {
                // Padding and empty cues carry no subtitle; skipping them also
                // keeps a file whose tail was padded with zeros from gaining
                // blank paragraphs.
                continue;
            }
            let start = Self::read_timecode(&block[5..9]);
            let end = Self::read_timecode(&block[9..13]);
            subtitle
                .paragraphs
                .push(Paragraph::new(number, text, start, end));
            number += 1;
        }

        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        if subtitle.paragraphs.len() > 65_535 {
            return Err(FormatError::SerializeFailed(
                "Avid STL numbers cues in 16 bits, so it cannot hold more than 65,535".to_string(),
            ));
        }

        let mut bytes = vec![0u8; HEADER_LEN];
        bytes[0..3].copy_from_slice(b"850");
        bytes[12..16].copy_from_slice(b"0009"); // English

        let count = format!("{:05}", subtitle.paragraphs.len());
        bytes[238..243].copy_from_slice(count.as_bytes());
        bytes[243..248].copy_from_slice(count.as_bytes());
        bytes[248..251].copy_from_slice(b"001");
        bytes[272..274].copy_from_slice(b"11");

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = Self::encode_text(&paragraph.text, index)?;
            let mut block = [0u8; BLOCK_LEN];
            block[0] = 0; // subtitle group number
            block[1..3].copy_from_slice(&(index as u16).to_le_bytes());
            block[3] = 0xff; // last extension block
            block[4] = 0; // cumulative status
            block[5..9].copy_from_slice(&Self::write_timecode(
                paragraph.start_time.total_milliseconds(),
            ));
            block[9..13].copy_from_slice(&Self::write_timecode(
                paragraph.end_time.total_milliseconds(),
            ));
            block[13] = 1; // vertical position
            block[14] = 2; // centred
            block[15] = 0; // not a comment
            block[16..].copy_from_slice(&text);
            bytes.extend_from_slice(&block);
        }

        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello, world!",
            TimeCode::new(1042.0),
            TimeCode::new(3042.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Line one\nLíné two",
            TimeCode::new(4042.0),
            TimeCode::new(6042.0),
        ));
        subtitle
    }

    #[test]
    fn the_written_header_and_first_block_match_the_avid_layout() {
        let bytes = AvidStl.to_bytes(&sample()).expect("the sample writes");

        assert_eq!(bytes.len(), HEADER_LEN + 2 * BLOCK_LEN);
        assert_eq!(&bytes[0..3], b"850");
        assert!(
            bytes[3..12].iter().all(|byte| *byte == 0),
            "Avid leaves the EBU disk-format fields zero"
        );
        assert_eq!(&bytes[12..16], b"0009");
        assert_eq!(&bytes[238..243], b"00002");
        assert_eq!(&bytes[243..248], b"00002");
        assert_eq!(&bytes[248..251], b"001");
        assert_eq!(&bytes[272..274], b"11");

        let block = &bytes[HEADER_LEN..HEADER_LEN + BLOCK_LEN];
        assert_eq!(&block[1..3], &[0, 0], "the first subtitle number is zero");
        assert_eq!(block[3], 0xff, "the block is the last extension block");
        assert_eq!(block[13], 1);
        assert_eq!(block[14], 2);
        assert!(block[16..].starts_with(b"Hello, world!"));
        assert_eq!(
            block[16 + "Hello, world!".len()],
            0x8f,
            "the rest of the text field is padding"
        );
    }

    #[test]
    fn a_round_trip_keeps_text_and_timing() {
        let written = AvidStl.to_bytes(&sample()).expect("the sample writes");

        let mut loaded = Subtitle::empty();
        AvidStl
            .load_subtitle_bytes(&mut loaded, &written, "sample.stl")
            .expect("the written bytes load");

        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello, world!");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1042.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3042.0);
        assert_eq!(loaded.paragraphs[1].text, "Line one\nLíné two");
        assert_eq!(loaded.paragraphs[1].start_time.total_milliseconds(), 4042.0);
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 6042.0);
    }

    #[test]
    fn detection_accepts_the_avid_magic_and_rejects_ebu_stl() {
        let written = AvidStl.to_bytes(&sample()).expect("the sample writes");
        assert!(AvidStl.is_mine_bytes(&written, "sample.stl"));

        let mut ebu = written.clone();
        ebu[3..11].copy_from_slice(b"STL25.01");
        assert!(
            !AvidStl.is_mine_bytes(&ebu, "sample.stl"),
            "an EBU STL header must be left to the EBU reader"
        );

        assert!(!AvidStl.is_mine_bytes(b"1\n00:00:01,000 --> 00:00:02,000\nHi\n", "x.stl"));
        assert!(!AvidStl.is_mine_bytes(&written[..100], "x.stl"));
    }

    #[test]
    fn a_file_numbered_from_one_is_detected_only_under_stl() {
        let mut subtitle = Subtitle::empty();
        for index in 0..3 {
            subtitle.paragraphs.push(Paragraph::new(
                index + 1,
                format!("Cue {}", index + 1),
                TimeCode::new(1000.0 + f64::from(index) * 1000.0),
                TimeCode::new(1500.0 + f64::from(index) * 1000.0),
            ));
        }
        let mut bytes = AvidStl.to_bytes(&subtitle).expect("three cues write");
        for (block, number) in (1u16..=3).enumerate() {
            let offset = HEADER_LEN + block * BLOCK_LEN;
            bytes[offset + 1..offset + 3].copy_from_slice(&number.to_le_bytes());
        }

        assert!(
            AvidStl.is_mine_bytes(&bytes, "numbered.stl"),
            "the C# reader accepts blocks numbered 1, 2 and 3"
        );
        assert!(
            !AvidStl.is_mine_bytes(&bytes, "numbered.sub"),
            "that fallback rule is only consulted for .stl"
        );
    }

    #[test]
    fn an_empty_block_does_not_become_a_blank_cue() {
        let mut bytes = AvidStl.to_bytes(&sample()).expect("the sample writes");
        bytes.extend_from_slice(&[0u8; BLOCK_LEN]);

        let mut loaded = Subtitle::empty();
        AvidStl
            .load_subtitle_bytes(&mut loaded, &bytes, "padded.stl")
            .expect("the padded file loads");
        assert_eq!(loaded.paragraphs.len(), 2);
    }

    #[test]
    fn an_empty_subtitle_writes_a_header_that_is_still_recognized() {
        let bytes = AvidStl
            .to_bytes(&Subtitle::empty())
            .expect("an empty subtitle writes");
        assert_eq!(bytes.len(), HEADER_LEN);
        assert!(AvidStl.is_mine_bytes(&bytes, "empty.stl"));

        let mut loaded = Subtitle::empty();
        AvidStl
            .load_subtitle_bytes(&mut loaded, &bytes, "empty.stl")
            .expect("the header loads");
        assert!(loaded.paragraphs.is_empty());
    }

    #[test]
    fn an_unsupported_character_is_refused_instead_of_becoming_a_question_mark() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "مرحبا",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let error = AvidStl.to_bytes(&subtitle).expect_err("Arabic is refused");
        assert!(
            error.to_string().contains("Windows-1252"),
            "the error names the field's encoding: {error}"
        );
    }

    #[test]
    fn a_cue_too_long_for_the_text_field_is_refused() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "a".repeat(TEXT_LEN + 1),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let error = AvidStl
            .to_bytes(&subtitle)
            .expect_err("a cue longer than the field is refused");
        assert!(
            error.to_string().contains("112"),
            "the error names the real limit: {error}"
        );
    }

    #[test]
    fn a_truncated_tail_is_ignored() {
        let mut written = AvidStl.to_bytes(&sample()).expect("the sample writes");
        written.truncate(HEADER_LEN + BLOCK_LEN + 50);

        let mut loaded = Subtitle::empty();
        AvidStl
            .load_subtitle_bytes(&mut loaded, &written, "cut.stl")
            .expect("the complete block loads");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello, world!");
    }

    #[test]
    fn a_hostile_timecode_stays_finite() {
        let mut written = AvidStl.to_bytes(&sample()).expect("the sample writes");
        let block = &mut written[HEADER_LEN..HEADER_LEN + BLOCK_LEN];
        block[5..9].copy_from_slice(&[255, 255, 255, 255]);
        block[9..13].copy_from_slice(&[255, 255, 255, 255]);

        let mut loaded = Subtitle::empty();
        AvidStl
            .load_subtitle_bytes(&mut loaded, &written, "hostile.stl")
            .expect("the bytes still load");
        let start = loaded.paragraphs[0].start_time.total_milliseconds();
        assert!(start.is_finite());
        assert!(start > 0.0);
    }

    #[test]
    fn the_frame_inside_a_second_is_capped_like_the_csharp_writer() {
        assert_eq!(AvidStl::write_timecode(999.0)[3], 23);
        assert_eq!(AvidStl::write_timecode(1001.0)[3], 0);
        assert_eq!(
            AvidStl::read_timecode(&[0, 0, 1, 24]).total_milliseconds(),
            1999.0
        );
    }
}
