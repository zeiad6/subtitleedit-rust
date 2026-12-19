//! Cheetah Caption family: the two binary `.cap` variants and the text `.asc`
//! companion.
//!
//! The C# references are `SubtitleFormats/CheetahCaption.cs`,
//! `SubtitleFormats/CheetahCaptionOld.cs` and
//! `SubtitleFormats/CheetahCaptionAsc.cs`.
//!
//! | Rust type | C# `Name` | C# `Extension` | shape |
//! |---|---|---|---|
//! | [`CheetahCaption`] | `Cheetah Caption` | `.cap` | 128-byte header (`EA 22`), then variable-length records: length byte, type byte (`61`/`62` long, `41`/`42` short), start and end time codes (hour, minute, second, frame), a 9- or 5-byte style block, and Windows-1252 text whose bytes are walked for captions |
//! | [`CheetahCaptionOld`] | `Cheetah Caption Old` | `.cap` | 128-byte header (`EA 10`), then fixed 178-byte records: two time codes and two 38-byte ASCII text slots at offsets 26 and 64 |
//! | [`CheetahCaptionAsc`] | `Cheetah Caption ASC` | `.asc` | `** Caption Number n` blocks with `*T`/`*E` frame time codes, other `*` positioning commands, and text lines ending in `\E` |
//!
//! # Documented differences and limits
//!
//! - **Settings are not ported.** The C# readers and writers take the frame
//!   rate, the minimum gap between lines (24 ms), the minimum/maximum display
//!   times (1000/8000 ms), the optimal characters-per-second (15.0) and the
//!   `CheetahCaptionAlwayWriteEndTime` flag from the editor settings. This
//!   port uses the C# defaults (`GeneralSettings`): a 23.976 frame rate for
//!   every frame conversion, a 24 ms gap, 1000/8000 ms display bounds, 15.0
//!   optimal characters per second, and the `AlwaysWriteEndTime = false`
//!   rule that a cue whose next cue starts less than 1500 ms after it ends is
//!   written in the short (sentinel-end) form. The ASC writer's `*DropFrame`
//!   line, which C# emits only at a configured 29.97/59.94 rate, is therefore
//!   never written; the ASC reader ignores that command like every other
//!   `*` positioning command, so a file carrying it still reads.
//! - **Line breaks are `\n` everywhere.** The C# writers emit
//!   `Environment.NewLine`; the new-`.cap` writer here folds CRLF, LF and CR
//!   in a cue to one break (four zero bytes), where C# on the reference
//!   platform recognises only its own newline sequence. The old-`.cap`
//!   writer and the ASC reader already fold every break style, as in C#.
//! - **No Unicode normalisation.** C# transliteration decomposes a character
//!   (`NormalizationForm.FormD`), drops the combining marks and keeps the
//!   ASCII base. Without a normalisation dependency this port strips
//!   diacritics through a table covering the Latin-1 and common
//!   Latin Extended-A letters; a character outside the table that has no
//!   direct Windows-1252 byte becomes `?` where C# might have kept a base
//!   letter. The ASC caption/time patterns likewise accept ASCII digits
//!   only, where the C# regex `\d` also matches other Unicode decimal digits.
//! - **Detection works on the bytes handed in**, unlike the C# `IsMine`
//!   overloads, which open the named file. The size window (200 to
//!   1,024,000 bytes, exclusive at the top) and the `.cap` extension are
//!   part of both binary detectors, exactly as in C#. The new variant scans
//!   for the `EA 22` marker with a third byte of at most 3 anywhere the C#
//!   scan looks. The old variant keeps the C# parse-based rule
//!   (`paragraphs > errors || errors > 25`), including the `errors > 25`
//!   arm, run over the supplied bytes. The ASC detector keeps the C# rule:
//!   a raw (untrimmed) `** Caption Number` line must be present and the
//!   parse must yield more paragraphs than errors.
//! - **Binary loaders validate the header.** Both need at least the 128-byte
//!   header and its magic (new: `EA 22` with third byte at most 3; old:
//!   `EA 10`), and report anything shorter or foreign as
//!   [`FormatError::LoadFailed`] instead of walking it as C# does. A
//!   header-only file is a valid empty subtitle, so an empty subtitle
//!   round-trips. A new-variant record whose text range runs past the end
//!   of the file is skipped (C# indexes into it and throws); records are
//!   only started while at least 16 bytes remain, as in the C# loop
//!   condition. The old reader only takes whole 178-byte records. The
//!   new-variant reader keeps the C# quirks: the pre-text style bytes above
//!   `0x10` are pulled into the text range (up to four), a cue written in
//!   short form reads back with its end repaired to the next start minus
//!   24 ms rather than its written end, and only the last cue's
//!   out-of-range duration is repaired with the optimal display time in the
//!   main pass (sentinel ends elsewhere are repaired afterwards).
//! - **The new-variant writer refuses over-long records.** C# casts the
//!   record length to a byte, wrapping past 255 and corrupting every record
//!   after it; this port returns [`FormatError::SerializeFailed`] when a
//!   record would need more than 255 bytes. The paragraph count in the
//!   header still wraps at 16 bits, as the two C# count bytes do; the
//!   reader ignores the count. An empty cue is written as a 20-byte record
//!   the reader then skips (`textLength` is zero), so empty cues are lost
//!   on a new-`.cap` round trip, again as in C#. The old format's fixed
//!   records and the ASC `\E` line both preserve an empty cue.
//! - **Positioning is write-only for `{\anN}` and dropped for ASC.** The
//!   new-`.cap` writer consumes a leading `{\anN}` tag (and any other short
//!   leading `{...}` block) into its style bytes exactly as C# does, top /
//!   centre / bottom and left / centre / right; the reader ignores style
//!   bytes and never restores the tag, as in C#. The ASC writer always
//!   writes `*PopOn`, `*BottomUp` and `*Cf16`, and its reader ignores every
//!   other `*` command — a text line starting with `*` is lost, as in C#.
//! - **The old writer's `AutoBreakLine` is approximated.** C# re-breaks a
//!   cue with more than two lines using the editor's line-length settings;
//!   this port keeps the first line and joins the remaining lines with
//!   spaces into the second 38-byte slot instead of dropping them. Each
//!   slot is still truncated to 38 characters after ASCII transliteration,
//!   as in C#.
//! - **The new writer's character rules are kept**, including the
//!   `DicCodeLatin` table for bytes `0x81`-`0x95`, the refusal of direct
//!   bytes at or below `0x14`, at or above `0xC0`, or colliding with the
//!   table in place of transliteration, and italics only when the whole cue
//!   text starts with `<i>` and ends with `</i>` (re-opened after every
//!   line break, and collapsed back by the reader across a break).
//! - **The ASC loader follows the crate's text-loader convention** and
//!   returns [`FormatError::LoadFailed`] when no caption with a start time
//!   survives, where C# silently yields an empty subtitle. A caption
//!   without `*E` still lasts until the next caption minus 24 ms, or gets
//!   the optimal display time when it is last (or would end at or before
//!   its own start), exactly as in C#.
//! - **Extreme times are clamped, never overflow.** Binary time-code bytes
//!   wrap modulo 256 exactly like the C# `(byte)` casts for finite times
//!   inside the supported range; a non-finite or past-the-limit time writes
//!   as zero in both binary writers and in the ASC writer, where C# casts
//!   would wrap or overflow. ASC `ToHHMMSSFF` keeps the C# carry of a
//!   rounded-up full frame into the next second and its banker's rounding
//!   of the frame count. Out-of-range clock fields on read (for example
//!   minute byte 99) carry into the next unit arithmetically, as the C#
//!   `TimeCode` construction does; the frame field is capped at 999 ms.

use core::{Paragraph, Subtitle, TimeCode};

use encoding_rs::WINDOWS_1252;

use crate::scc_html::remove_html_tags;
use crate::text::{
    NEWLINE, frames_to_milliseconds_max_999_at, optimal_display_milliseconds, split_lines,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used for every frame field.
const FRAME_RATE: f64 = 23.976;
/// The C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const GAP_MILLISECONDS: f64 = 24.0;
/// The C# `GeneralSettings.SubtitleMinimumDisplayMilliseconds` default.
const MINIMUM_DISPLAY_MILLISECONDS: f64 = 1000.0;
/// The C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAXIMUM_DISPLAY_MILLISECONDS: f64 = 8000.0;
/// The C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CHARACTERS_PER_SECOND: f64 = 15.0;
/// The size window both binary C# detectors accept.
const MINIMUM_FILE_LENGTH: usize = 200;
const MAXIMUM_FILE_LENGTH: usize = 1_024_000;
/// The header both binary readers skip to the first record.
const HEADER_LENGTH: usize = 128;
/// The sentinel end time of a short-form new-`.cap` record: 02:01:00:00.
const SENTINEL_END_MILLISECONDS: f64 = 2.0 * 3_600_000.0 + 60_000.0;
/// The gap at or above which the C# new-`.cap` writer always writes the end
/// time in long form.
const LONG_FORM_GAP_MILLISECONDS: f64 = 1500.0;
/// The old-`.cap` record size and its two text slots.
const OLD_RECORD_LENGTH: usize = 0xb2;
const OLD_LINE_ONE_OFFSET: usize = 0x1a;
const OLD_LINE_TWO_OFFSET: usize = 0x40;
const OLD_LINE_LENGTH: usize = 38;
/// The end-of-caption marker of the ASC text format.
const ASC_END_OF_CAPTION: &str = "\\E";

/// Cheetah Caption (binary `.cap`).
#[derive(Debug)]
pub struct CheetahCaption;

/// Cheetah Caption Old (binary `.cap`).
#[derive(Debug)]
pub struct CheetahCaptionOld;

/// Cheetah Caption ASC (text `.asc`).
#[derive(Debug)]
pub struct CheetahCaptionAsc;

impl CheetahCaption {
    /// Whether the bytes carry the new variant's `EA 22` header marker.
    fn has_header(bytes: &[u8]) -> bool {
        bytes.first() == Some(&0xEA)
            && bytes.get(1) == Some(&0x22)
            && bytes.get(2).is_some_and(|byte| *byte <= 3)
    }

    /// The C# detection scan: the marker anywhere the loop reaches, inside
    /// the size window, under a `.cap` name.
    fn detect(bytes: &[u8], file_name: &str) -> bool {
        if !(MINIMUM_FILE_LENGTH..MAXIMUM_FILE_LENGTH).contains(&bytes.len())
            || !file_name.to_ascii_lowercase().ends_with(".cap")
        {
            return false;
        }
        (0..bytes.len().saturating_sub(20)).any(|index| {
            bytes[index] == 0xEA
                && bytes.get(index + 1) == Some(&0x22)
                && bytes.get(index + 2).is_some_and(|byte| *byte <= 3)
        })
    }

    /// Read every cue, as the C# reader walks the variable-length records.
    fn load_bytes(bytes: &[u8]) -> Result<Vec<Paragraph>, FormatError> {
        if bytes.len() < HEADER_LENGTH {
            return Err(FormatError::LoadFailed(format!(
                "the file is {} bytes; a Cheetah Caption header is {HEADER_LENGTH}",
                bytes.len()
            )));
        }
        if !Self::has_header(bytes) {
            return Err(FormatError::LoadFailed(
                "the file does not start with the Cheetah Caption EA 22 header".to_string(),
            ));
        }

        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut last_index: Option<usize> = None;
        let mut index = HEADER_LENGTH;
        while index < bytes.len().saturating_sub(16) {
            let Some(&length_byte) = bytes.get(index) else {
                break;
            };
            let mut length = length_byte as usize;
            let (Some(start_time), Some(end_time)) = (
                decode_timestamp(bytes, index + 2),
                decode_timestamp(bytes, index + 6),
            ) else {
                break;
            };

            let mut used_bytes: i32 = 20;
            let duration = end_time.total_milliseconds() - start_time.total_milliseconds();
            if is_sentinel_end(end_time) && (duration < 0.0 || duration > 5000.0) {
                used_bytes = 16;
            }
            let mut text_length: i32 = length as i32 - used_bytes;
            let mut start_offset: i32 = used_bytes - 1;
            // The C# adjustment: a style byte above 0x10 just before the
            // text (the right-alignment code) is pulled into the text
            // range, at most four of them.
            for _ in 0..4 {
                let check = index as i32 + start_offset - 1;
                if check < 0 || check as usize >= bytes.len() {
                    break;
                }
                if bytes[check as usize] > 0x10 {
                    start_offset -= 1;
                    text_length += 1;
                }
            }

            if text_length > 0 {
                let text_start = index.saturating_add(start_offset.max(0) as usize);
                let text_end = text_start.checked_add(text_length as usize);
                if let Some(text_end) = text_end
                    && text_end <= bytes.len()
                {
                    if let Some(previous) = last_index
                        && paragraphs[previous].end_time.total_milliseconds()
                            > start_time.total_milliseconds()
                    {
                        paragraphs[previous].end_time =
                            TimeCode::new(start_time.total_milliseconds() - GAP_MILLISECONDS);
                    }
                    let text = decode_new_text(&bytes[text_start..text_end]);
                    paragraphs.push(Paragraph::new(0, text, start_time, end_time));
                    last_index = Some(paragraphs.len() - 1);
                }
            }

            if length == 0 {
                length = 1;
            }
            index = index.saturating_add(length);
        }

        if let Some(last) = paragraphs.len().checked_sub(1) {
            let duration = paragraphs[last].end_time.total_milliseconds()
                - paragraphs[last].start_time.total_milliseconds();
            if duration > MAXIMUM_DISPLAY_MILLISECONDS || duration < MINIMUM_DISPLAY_MILLISECONDS {
                let optimal = optimal_display_milliseconds(
                    &paragraphs[last].text,
                    OPTIMAL_CHARACTERS_PER_SECOND,
                );
                let repaired = paragraphs[last].start_time.total_milliseconds() + optimal;
                paragraphs[last].end_time = TimeCode::new(repaired);
            }
        }
        for position in 0..paragraphs.len().saturating_sub(1) {
            let end = paragraphs[position].end_time;
            let start = paragraphs[position].start_time.total_milliseconds();
            let duration = end.total_milliseconds() - start;
            if is_sentinel_end(end) && (duration < 0.0 || duration > 5000.0) {
                let repaired =
                    paragraphs[position + 1].start_time.total_milliseconds() - GAP_MILLISECONDS;
                paragraphs[position].end_time = TimeCode::new(repaired);
            }
        }

        renumber(&mut paragraphs);
        Ok(paragraphs)
    }

    /// Encode a subtitle as new-`.cap` bytes, following the C# writer.
    fn encode(subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&[0xEA, 0x22, 1, 0]);
        let count = subtitle.paragraphs.len();
        out.push((count & 0xFF) as u8);
        out.push(((count >> 8) & 0xFF) as u8);
        out.extend_from_slice(&[9, 0xA8, 0xAF, 0x4F]);
        out.extend(std::iter::repeat_n(0, 118));

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let next_start = subtitle
                .paragraphs
                .get(index + 1)
                .map(|next| next.start_time.total_milliseconds());
            // Normal:        12 01 00 00 00 00 03 0F 10
            // Right-top:     12 01 00 00 00 00 03 01 1C (comment in C#)
            // Top:           12 01 00 00 00 00 03 01 10
            // Left-top:      12 01 00 00 00 00 03 01 05 (comment in C#)
            // Left:          12 01 00 00 00 00 03 0F 0A (comment in C#)
            // Right:         12 01 00 00 00 00 03 0F 1E
            // Left (alt.):   12 03 00 00 00 00 03 0F 07 (comment in C#)
            let mut style = [0x12u8, 1, 0, 0, 0, 0, 3, 0x0F, 0x10];
            let mut style_short = [0u8, 0, 3, 0x0E, 0x10];
            let original = &paragraph.text;
            if original.starts_with("{\\an7}")
                || original.starts_with("{\\an8}")
                || original.starts_with("{\\an9}")
            {
                style[7] = 1;
                style_short[3] = 1;
            } else if original.starts_with("{\\an4}")
                || original.starts_with("{\\an5}")
                || original.starts_with("{\\an6}")
            {
                style[7] = 8;
                style_short[3] = 8;
            }
            if original.starts_with("{\\an7}")
                || original.starts_with("{\\an4}")
                || original.starts_with("{\\an1}")
            {
                style[8] = 2;
                style_short[4] = 2;
            } else if original.starts_with("{\\an9}")
                || original.starts_with("{\\an6}")
                || original.starts_with("{\\an3}")
            {
                style[8] = 0x1E;
                style_short[4] = 0x1E;
            }

            let mut text = original.as_str();
            if text.starts_with("{\\")
                && let Some((byte_index, _)) = text.char_indices().find(|&(_, c)| c == '}')
                && text[..byte_index].chars().count() < 10
            {
                text = &text[byte_index + 1..];
            }

            let italic = original.starts_with("<i>") && original.ends_with("</i>");
            let stripped = remove_html_tags(text, false);
            let mut text_bytes: Vec<u8> = Vec::new();
            if italic {
                text_bytes.push(0xD0);
            }
            let mut characters = stripped.chars().peekable();
            while let Some(character) = characters.next() {
                if character == '\r' || character == '\n' {
                    if character == '\r' && characters.peek() == Some(&'\n') {
                        characters.next();
                    }
                    text_bytes.extend_from_slice(&[0, 0, 0, 0]);
                    if italic {
                        text_bytes.push(0xD0);
                    }
                } else {
                    add_new_text_char(&mut text_bytes, character, true);
                }
            }

            let multiline = original.trim().contains(['\n', '\r']);
            let long_form = match next_start {
                None => true,
                Some(next) => {
                    next - paragraph.end_time.total_milliseconds() >= LONG_FORM_GAP_MILLISECONDS
                }
            };
            let record_length = if long_form {
                text_bytes.len() + 20
            } else {
                text_bytes.len() + 16
            };
            if record_length > 255 {
                return Err(FormatError::SerializeFailed(format!(
                    "cue {} needs {} record bytes; the Cheetah Caption length byte holds at most 255",
                    index + 1,
                    record_length
                )));
            }

            let record_start = out.len();
            out.push(record_length as u8);
            out.push(match (long_form, multiline) {
                (true, true) => 0x62,
                (true, false) => 0x61,
                (false, true) => 0x42,
                (false, false) => 0x41,
            });
            out.extend_from_slice(&write_time_code(paragraph.start_time));
            if long_form {
                out.extend_from_slice(&write_time_code(paragraph.end_time));
                out.extend_from_slice(&style);
            } else {
                out.extend_from_slice(&[2, 1, 0, 0]);
                out.extend_from_slice(&style_short);
            }
            out.extend_from_slice(&text_bytes);
            while out.len() - record_start < record_length {
                out.push(0);
            }
        }

        Ok(out)
    }
}

impl BinarySubtitleFormat for CheetahCaption {
    fn extension(&self) -> &str {
        "cap"
    }

    fn name(&self) -> &str {
        "Cheetah Caption"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        Self::detect(bytes, file_name)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = Self::load_bytes(bytes)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Self::encode(subtitle)
    }
}

impl CheetahCaptionOld {
    /// Whether the bytes carry the old variant's `EA 10` header.
    fn has_header(bytes: &[u8]) -> bool {
        bytes.first() == Some(&0xEA) && bytes.get(1) == Some(&0x10)
    }

    /// Read every cue with its error count, as the C# reader walks the
    /// fixed 178-byte records.
    fn load_bytes(bytes: &[u8]) -> Result<(Vec<Paragraph>, usize), FormatError> {
        if bytes.len() < HEADER_LENGTH {
            return Err(FormatError::LoadFailed(format!(
                "the file is {} bytes; a Cheetah Caption Old header is {HEADER_LENGTH}",
                bytes.len()
            )));
        }
        if !Self::has_header(bytes) {
            return Err(FormatError::LoadFailed(
                "the file does not start with the Cheetah Caption Old EA 10 header".to_string(),
            ));
        }

        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        let mut index = HEADER_LENGTH;
        while index < bytes.len().saturating_sub(OLD_RECORD_LENGTH - 1) {
            let Some(record) = bytes.get(index..index + OLD_RECORD_LENGTH) else {
                break;
            };
            if record.first().is_some_and(|byte| *byte > 30) {
                errors += 1;
            }
            let line_one = decode_ascii_without_nul(
                &record[OLD_LINE_ONE_OFFSET..OLD_LINE_ONE_OFFSET + OLD_LINE_LENGTH],
            );
            let line_two = decode_ascii_without_nul(
                &record[OLD_LINE_TWO_OFFSET..OLD_LINE_TWO_OFFSET + OLD_LINE_LENGTH],
            );
            let text = format!("{line_one}\n{line_two}").trim().to_string();
            let (Some(start_time), Some(end_time)) =
                (decode_timestamp(record, 0), decode_timestamp(record, 4))
            else {
                break;
            };
            paragraphs.push(Paragraph::new(0, text, start_time, end_time));
            index = index.saturating_add(OLD_RECORD_LENGTH);
        }

        for position in 0..paragraphs.len() {
            let start = paragraphs[position].start_time.total_milliseconds();
            let mut end = paragraphs[position].end_time.total_milliseconds();
            if (end - start) / 1000.0 > 100.0 {
                errors += 1;
            }
            if end.abs() < 0.1 || end - start < 0.1 {
                let next_start = paragraphs
                    .get(position + 1)
                    .map(|next| next.start_time.total_milliseconds());
                if let Some(next) = next_start {
                    end = next - GAP_MILLISECONDS;
                    paragraphs[position].end_time = TimeCode::new(end);
                }
                if next_start.is_none() || end - start > MAXIMUM_DISPLAY_MILLISECONDS {
                    let optimal = optimal_display_milliseconds(
                        &paragraphs[position].text,
                        OPTIMAL_CHARACTERS_PER_SECOND,
                    );
                    paragraphs[position].end_time = TimeCode::new(start + optimal);
                }
            }
        }

        renumber(&mut paragraphs);
        Ok((paragraphs, errors))
    }

    /// Encode a subtitle as old-`.cap` bytes, following the C# writer.
    fn encode(subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        let mut out: Vec<u8> =
            Vec::with_capacity(HEADER_LENGTH + subtitle.paragraphs.len() * OLD_RECORD_LENGTH);
        let mut header = [0u8; HEADER_LENGTH];
        header[0] = 0xEA;
        header[1] = 0x10;
        out.extend_from_slice(&header);

        for paragraph in &subtitle.paragraphs {
            let mut record = [0u8; OLD_RECORD_LENGTH];
            record[..4].copy_from_slice(&write_time_code(paragraph.start_time));
            record[4..8].copy_from_slice(&write_time_code(paragraph.end_time));
            let text = remove_html_tags(&paragraph.text, false);
            let lines = old_text_lines(&text);
            write_old_line(
                &mut record,
                OLD_LINE_ONE_OFFSET,
                lines.first().map_or("", String::as_str),
            );
            write_old_line(
                &mut record,
                OLD_LINE_TWO_OFFSET,
                lines.get(1).map_or("", String::as_str),
            );
            out.extend_from_slice(&record);
        }

        Ok(out)
    }
}

impl BinarySubtitleFormat for CheetahCaptionOld {
    fn extension(&self) -> &str {
        "cap"
    }

    fn name(&self) -> &str {
        "Cheetah Caption Old"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if !(MINIMUM_FILE_LENGTH..MAXIMUM_FILE_LENGTH).contains(&bytes.len())
            || !file_name.to_ascii_lowercase().ends_with(".cap")
            || !Self::has_header(bytes)
        {
            return false;
        }
        match Self::load_bytes(bytes) {
            Ok((paragraphs, errors)) => paragraphs.len() > errors || errors > 25,
            Err(_) => false,
        }
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = Self::load_bytes(bytes)?;
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Self::encode(subtitle)
    }
}

impl CheetahCaptionAsc {
    /// Parse the ASC lines, reporting unusable captions - the C# `_errorCount`.
    fn parse_lines(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        let mut current: Option<Paragraph> = None;
        let mut has_start = false;
        let mut has_end = false;
        let mut text = String::new();
        let mut missing_ends: Vec<usize> = Vec::new();

        for raw_line in lines {
            let line = raw_line.trim();
            if is_caption_number_line(line) {
                finish_caption(
                    &mut paragraphs,
                    &mut current,
                    has_start,
                    has_end,
                    &text,
                    &mut missing_ends,
                    &mut errors,
                );
                current = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                has_start = false;
                has_end = false;
                text.clear();
                continue;
            }

            let Some(paragraph) = current.as_mut() else {
                continue;
            };
            if line.is_empty() {
                continue;
            }
            if let Some((is_start, time_code)) = parse_asc_time_line(line) {
                if is_start {
                    paragraph.start_time = time_code;
                    has_start = true;
                } else {
                    paragraph.end_time = time_code;
                    has_end = true;
                }
            } else if line.starts_with('*') {
                // Other commands (*PopOn, *BottomUp, *Cf16, ...): positioning
                // is not kept, exactly as in C#.
            } else {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(line);
            }
        }
        finish_caption(
            &mut paragraphs,
            &mut current,
            has_start,
            has_end,
            &text,
            &mut missing_ends,
            &mut errors,
        );

        for &position in &missing_ends {
            let start = paragraphs[position].start_time.total_milliseconds();
            let candidate = paragraphs.get(position + 1).and_then(|next| {
                let candidate = next.start_time.total_milliseconds() - GAP_MILLISECONDS;
                (candidate > start).then_some(candidate)
            });
            let end = candidate.unwrap_or_else(|| {
                start
                    + optimal_display_milliseconds(
                        &paragraphs[position].text,
                        OPTIMAL_CHARACTERS_PER_SECOND,
                    )
            });
            paragraphs[position].end_time = TimeCode::new(end);
        }

        renumber(&mut paragraphs);
        (paragraphs, errors)
    }

    /// Whether any raw line is a caption-number line, as detection asks
    /// before deferring to the load-based rule.
    fn has_caption_number(lines: &[String]) -> bool {
        lines.iter().any(|line| is_caption_number_line(line))
    }
}

impl SubtitleFormat for CheetahCaptionAsc {
    fn extension(&self) -> &str {
        "asc"
    }

    fn name(&self) -> &str {
        "Cheetah Caption ASC"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !Self::has_caption_number(lines) {
            return false;
        }
        let (paragraphs, errors) = Self::parse_lines(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, errors) = Self::parse_lines(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Cheetah Caption ASC caption has a start time ({errors} unusable caption(s))"
            )));
        }
        subtitle.paragraphs.clear();
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("*WIDTH 32");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!("** Caption Number {}\n", index + 1));
            output.push_str("*PopOn\n");
            output.push_str(&format!("*T {}\n", to_hhmmssff(paragraph.start_time)));
            output.push_str(&format!("*E {}\n", to_hhmmssff(paragraph.end_time)));
            output.push_str("*BottomUp\n");
            output.push_str("*Cf16\n");
            let text = remove_html_tags(&paragraph.text, true);
            output.push_str(text.trim_end());
            output.push_str(ASC_END_OF_CAPTION);
            output.push_str("\n\n");
        }
        Ok(output)
    }
}

/// Finish the caption being read, as the C# `AddCaption` does.
fn finish_caption(
    paragraphs: &mut Vec<Paragraph>,
    current: &mut Option<Paragraph>,
    has_start: bool,
    has_end: bool,
    text: &str,
    missing_ends: &mut Vec<usize>,
    errors: &mut usize,
) {
    let Some(mut paragraph) = current.take() else {
        return;
    };
    if !has_start {
        *errors += 1;
        return;
    }
    let mut caption_text = text.trim_end().to_string();
    if let Some(stripped) = caption_text.strip_suffix(ASC_END_OF_CAPTION) {
        caption_text = stripped.trim_end().to_string();
    }
    paragraph.text = caption_text;
    paragraphs.push(paragraph);
    if !has_end {
        missing_ends.push(paragraphs.len() - 1);
    }
}

/// Whether a line matches `^\*\* ?Caption Number \d+\s*$` (case-insensitive,
/// ASCII digits). The caller decides whether the raw line or the trimmed
/// line is matched, mirroring the C# detection/load asymmetry.
fn is_caption_number_line(line: &str) -> bool {
    let Some(after_stars) = line.strip_prefix("**") else {
        return false;
    };
    let rest = after_stars.strip_prefix(' ').unwrap_or(after_stars);
    let Some(after_words) = rest
        .get(.."Caption Number ".len())
        .filter(|prefix| prefix.eq_ignore_ascii_case("Caption Number "))
        .map(|_| &rest["Caption Number ".len()..])
    else {
        return false;
    };
    let digits = after_words.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && after_words[digits..].chars().all(|c| c.is_whitespace())
}

/// Parse a `*T`/`*E` time line: `^\*([TE]) +(\d\d?:\d\d:\d\d[:;]\d\d)\s*$`
/// with ASCII digits, frames converted like the C# `DecodeTimeCodeFrames`.
fn parse_asc_time_line(line: &str) -> Option<(bool, TimeCode)> {
    let after_star = line.strip_prefix('*')?;
    let (is_start, rest) = match after_star.chars().next() {
        Some('T') => (true, &after_star[1..]),
        Some('E') => (false, &after_star[1..]),
        _ => return None,
    };
    let time = rest.trim_start_matches(' ');
    if !rest.starts_with(' ') {
        return None;
    }
    let bytes = time.as_bytes();
    if bytes.len() != 10 && bytes.len() != 11 {
        return None;
    }
    let frame_separator = bytes.len() - 3;
    let second_separator = bytes.len() - 6;
    let first_separator = bytes.len() - 9;
    if bytes[first_separator] != b':' || bytes[second_separator] != b':' {
        return None;
    }
    if bytes[frame_separator] != b':' && bytes[frame_separator] != b';' {
        return None;
    }
    let fields = [
        time.get(..first_separator)?,
        time.get(first_separator + 1..second_separator)?,
        time.get(second_separator + 1..frame_separator)?,
        time.get(frame_separator + 1..)?,
    ];
    let mut values = [0i64; 4];
    for (slot, field) in values.iter_mut().zip(fields.iter()) {
        if field.is_empty() || !field.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *slot = field.parse().ok()?;
    }
    let milliseconds = frames_to_milliseconds_max_999_at(values[3] as f64, FRAME_RATE);
    let total = values[0] as f64 * 3_600_000.0
        + values[1] as f64 * 60_000.0
        + values[2] as f64 * 1000.0
        + milliseconds;
    if !total.is_finite() || !(0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        return None;
    }
    Some((is_start, TimeCode::new(total)))
}

/// Four clock bytes (hour, minute, second, frame) to a time code, with the
/// frame field capped at 999 ms; fields past their usual range carry into
/// the next unit arithmetically, as the C# `TimeCode` construction does.
fn decode_timestamp(bytes: &[u8], index: usize) -> Option<TimeCode> {
    let fields = bytes.get(index..index + 4)?;
    let milliseconds = frames_to_milliseconds_max_999_at(f64::from(fields[3]), FRAME_RATE);
    let total = f64::from(fields[0]) * 3_600_000.0
        + f64::from(fields[1]) * 60_000.0
        + f64::from(fields[2]) * 1000.0
        + milliseconds;
    total.is_finite().then_some(TimeCode::new(total))
}

/// Whether a decoded end time is the short-form sentinel 02:01:00:00.
fn is_sentinel_end(time: TimeCode) -> bool {
    time.total_milliseconds() == SENTINEL_END_MILLISECONDS
}

/// The exact NTSC rate the C# `GetFrameForCalculation` uses for 23.976,
/// the rate itself otherwise (the same table the crate keeps elsewhere).
fn exact_frame_rate(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24000.0 / 1001.0
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30000.0 / 1001.0
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60000.0 / 1001.0
    } else {
        frame_rate
    }
}

/// The C# `MillisecondsToFramesMaxFrameRate` at the default rate: rounded
/// away from zero against the exact rate, clamped below the frame rate.
fn milliseconds_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(FRAME_RATE))).round();
    if frames >= FRAME_RATE {
        (FRAME_RATE - 0.01) as i64
    } else {
        frames as i64
    }
}

/// Split a time into whole hours, minutes, seconds and milliseconds, as
/// the C# `TimeSpan` components a writer reads. A non-finite or
/// past-the-limit time reads as zero (see the module notes).
fn clock_parts(total_milliseconds: f64) -> (i64, i64, i64, i64) {
    if !total_milliseconds.is_finite()
        || total_milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
        || total_milliseconds < -TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
    {
        return (0, 0, 0, 0);
    }
    let total = total_milliseconds.trunc() as i64;
    let milliseconds = total % 1000;
    let total_seconds = total / 1000;
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let hours = total_minutes / 60;
    (hours, minutes, seconds, milliseconds)
}

/// A time code as the four binary bytes both `.cap` writers emit. The byte
/// casts wrap modulo 256 exactly like the C# `(byte)` casts.
fn write_time_code(time: TimeCode) -> [u8; 4] {
    let (hours, minutes, seconds, milliseconds) = clock_parts(time.total_milliseconds());
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    [hours as u8, minutes as u8, seconds as u8, frames as u8]
}

/// Format an integer with C# `{0:00}` semantics: a sign for negatives and
/// at least `min_digits` decimal digits.
fn format_min_digits(value: i64, min_digits: usize) -> String {
    let magnitude = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{magnitude:0width$}", width = min_digits)
}

/// The C# `TimeCode.ToHHMMSSFF`, including the carry of a frame count that
/// rounds (ties to even) up to the frame rate into the next second.
/// Negative, non-finite and past-the-limit times read as zero; see the
/// module notes.
fn to_hhmmssff(time: TimeCode) -> String {
    let total = time.total_milliseconds();
    let (hours, minutes, seconds, milliseconds) =
        if !total.is_finite() || total < 0.0 || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            (0, 0, 0, 0)
        } else {
            clock_parts(total)
        };
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / FRAME_RATE)).round_ties_even();
    if frames >= FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        return format!(
            "{}:{}:{}:00",
            format_min_digits(total_seconds / 3600, 2),
            format_min_digits(total_seconds / 60 % 60, 2),
            format_min_digits(total_seconds % 60, 2),
        );
    }
    let frame_component = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!(
        "{}:{}:{}:{}",
        format_min_digits(hours, 2),
        format_min_digits(minutes, 2),
        format_min_digits(seconds, 2),
        format_min_digits(frame_component, 2),
    )
}

/// Renumber paragraphs from one, the C# `Subtitle.Renumber`.
fn renumber(paragraphs: &mut [Paragraph]) {
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// The character the C# `DicCodeLatin` table maps a byte to, for the
/// contiguous range `0x81`-`0x95`.
fn latin_table_char(byte: u8) -> Option<char> {
    Some(match byte {
        0x81 => '♪',
        0x82 => 'á',
        0x83 => 'é',
        0x84 => 'í',
        0x85 => 'ó',
        0x86 => 'ú',
        0x87 => 'â',
        0x88 => 'ê',
        0x89 => 'î',
        0x8A => 'ô',
        0x8B => 'û',
        0x8C => 'à',
        0x8D => 'è',
        0x8E => 'Ñ',
        0x8F => 'ñ',
        0x90 => 'ç',
        0x91 => '¢',
        0x92 => '£',
        0x93 => '¿',
        0x94 => '½',
        0x95 => '®',
        _ => return None,
    })
}

/// The byte the C# reverse lookup assigns to a character of
/// `DicCodeLatin`.
fn latin_table_byte(character: char) -> Option<u8> {
    Some(match character {
        '♪' => 0x81,
        'á' => 0x82,
        'é' => 0x83,
        'í' => 0x84,
        'ó' => 0x85,
        'ú' => 0x86,
        'â' => 0x87,
        'ê' => 0x88,
        'î' => 0x89,
        'ô' => 0x8A,
        'û' => 0x8B,
        'à' => 0x8C,
        'è' => 0x8D,
        'Ñ' => 0x8E,
        'ñ' => 0x8F,
        'ç' => 0x90,
        '¢' => 0x91,
        '£' => 0x92,
        '¿' => 0x93,
        '½' => 0x94,
        '®' => 0x95,
        _ => return None,
    })
}

/// Decode one non-table, non-control byte as Windows-1252. Only the range
/// the reader reaches needs an exact answer (0x20-0xBF minus the table):
/// ASCII and Latin-1 are identity, the `0x80`/`0x96`-`0x9F` block carries
/// the cp1252 punctuation an identity decode would miss.
fn decode_cp1252_byte(byte: u8) -> char {
    match byte {
        0x80 => '€',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9A => 'š',
        0x9B => '›',
        0x9C => 'œ',
        0x9E => 'ž',
        0x9F => 'Ÿ',
        _ => byte as char,
    }
}

/// Decode a new-`.cap` text range, as the C# reader does: zero bytes are
/// line breaks (four in a row collapse to one), table bytes become their
/// characters, `0xD0` toggles italics on, every other control or style
/// byte at or above `0xC0` or at or below `0x1F` is dropped, and the rest
/// is single-byte Windows-1252.
fn decode_new_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    let mut italics = false;
    for &byte in bytes {
        if byte == 0 {
            if italics {
                text.push_str("</i>");
                italics = false;
            }
            if !text.ends_with('\n') {
                text.push('\n');
            }
        } else if let Some(character) = latin_table_char(byte) {
            text.push(character);
        } else if byte >= 0xC0 || byte <= 0x1F {
            if byte == 0xD0 {
                italics = true;
                text.push_str("<i>");
            }
        } else {
            text.push(decode_cp1252_byte(byte));
        }
    }
    if italics {
        text.push_str("</i>");
    }
    text.trim().replace("</i>\n<i>", NEWLINE)
}

/// Append one character to the new-`.cap` text bytes, following the C#
/// `AddTextChar`: table characters take their table byte, a character with
/// a safe single Windows-1252 byte (above `0x14`, below `0xC0`, not `?`,
/// not a table byte) takes that byte, and anything else is transliterated
/// (without further expansion on the recursive pass).
fn add_new_text_char(text_bytes: &mut Vec<u8>, character: char, allow_expansion: bool) {
    if let Some(byte) = latin_table_byte(character) {
        text_bytes.push(byte);
        return;
    }
    if character == '?' {
        text_bytes.push(b'?');
        return;
    }
    let mut buffer = [0u8; 4];
    let encoded = WINDOWS_1252.encode(character.encode_utf8(&mut buffer));
    let encoded = encoded.0;
    if encoded.len() == 1 {
        let byte = encoded[0];
        if byte > 0x14 && byte < 0xC0 && byte != b'?' && latin_table_char(byte).is_none() {
            text_bytes.push(byte);
            return;
        }
    }
    if !allow_expansion {
        text_bytes.push(b'?');
        return;
    }
    for replacement in transliterate_new(character).chars() {
        add_new_text_char(text_bytes, replacement, false);
    }
}

/// The C# `Transliterate` of the new variant: the special cases, then the
/// diacritic-stripped base letter, then `?`.
fn transliterate_new(character: char) -> String {
    let special = match character {
        'ß' => "ss",
        'Æ' => "AE",
        'æ' => "ae",
        'Ø' => "O",
        'ø' => "o",
        'Đ' => "D",
        'đ' => "d",
        'Þ' => "Th",
        'þ' => "th",
        '…' => "...",
        '‘' | '’' => "'",
        '“' | '”' | '„' => "\"",
        '‚' => ",",
        '–' | '—' => "-",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_string();
    }
    base_letter(character).map_or_else(|| "?".to_string(), str::to_string)
}

/// The ASCII base letter a Latin letter decomposes to under FormD with its
/// combining marks dropped, for the Latin-1 and common Latin Extended-A
/// letters (see the module notes on normalisation). Letters whose canonical
/// decomposition keeps a non-ASCII base (Ð, Þ, Ŋ, Ŧ and the like) are
/// deliberately absent: C# turns them into `?` as well.
fn base_letter(character: char) -> Option<&'static str> {
    Some(match character {
        'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'Ç' | 'Ć' | 'Ĉ' | 'Č' => "C",
        'ç' | 'ć' | 'ĉ' | 'č' => "c",
        'Ď' => "D",
        'ď' => "d",
        'È'..='Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'Ĥ' => "H",
        'ĥ' => "h",
        'Ì'..='Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => "I",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => "i",
        'Ĵ' => "J",
        'ĵ' => "j",
        'Ķ' => "K",
        'ķ' => "k",
        'Ĺ' | 'Ļ' | 'Ľ' => "L",
        'ĺ' | 'ļ' | 'ľ' => "l",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'Ò'..='Ö' | 'Ō' | 'Ŏ' | 'Ő' | 'Ơ' => "O",
        'ò'..='ö' | 'ō' | 'ŏ' | 'ő' | 'ơ' => "o",
        'Ŕ' | 'Ŗ' | 'Ř' => "R",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => "S",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'Ţ' | 'Ť' => "T",
        'ţ' | 'ť' => "t",
        'Ù'..='Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ư' => "U",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' => "u",
        'Ý' | 'Ŷ' | 'Ÿ' => "Y",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'Ź' | 'Ż' | 'Ž' => "Z",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// The lines the old writer puts in its two slots: the C# split, with a
/// cue of more than two lines folded to first line plus the rest joined
/// with spaces (see the module notes on `AutoBreakLine`).
fn old_text_lines(text: &str) -> Vec<String> {
    let lines = split_lines(text);
    if lines.len() <= 2 {
        return lines;
    }
    let mut folded = vec![lines[0].clone(), lines[1..].join(" ")];
    folded.truncate(2);
    folded
}

/// Write one transliterated ASCII line into a 38-byte old-`.cap` slot,
/// truncating past 38 characters as the C# writer does.
fn write_old_line(record: &mut [u8; OLD_RECORD_LENGTH], offset: usize, text: &str) {
    let safe = transliterate_old_line(text);
    for (slot, byte) in record[offset..offset + OLD_LINE_LENGTH]
        .iter_mut()
        .zip(safe.bytes().take(OLD_LINE_LENGTH))
    {
        *slot = byte;
    }
}

/// Transliterate a line to ASCII the way the old C# writer does: ASCII
/// passes through, the special cases expand, every other character keeps
/// its stripped ASCII base letter or becomes `?`.
fn transliterate_old_line(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for character in text.chars() {
        if (character as u32) < 0x80 {
            safe.push(character);
            continue;
        }
        match character {
            'ß' => safe.push_str("ss"),
            'Æ' => safe.push_str("AE"),
            'æ' => safe.push_str("ae"),
            'Ø' => safe.push('O'),
            'ø' => safe.push('o'),
            'Đ' => safe.push('D'),
            'đ' => safe.push('d'),
            '…' => safe.push_str("..."),
            '‘' | '’' => safe.push('\''),
            '“' | '”' | '„' => safe.push('"'),
            '–' | '—' => safe.push('-'),
            _ => safe.push_str(base_letter(character).unwrap_or("?")),
        }
    }
    safe
}

/// Decode one old-`.cap` text slot: ASCII bytes as themselves, bytes at or
/// above 0x80 as `?` (the .NET ASCII fallback), NUL bytes dropped.
fn decode_ascii_without_nul(bytes: &[u8]) -> String {
    bytes
        .iter()
        .filter(|&&byte| byte != 0)
        .map(|&byte| if byte < 0x80 { byte as char } else { '?' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BinaryFormatRegistry, FormatRegistry};

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn test_lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn load_new(bytes: &[u8]) -> Subtitle {
        let mut loaded = Subtitle::empty();
        CheetahCaption
            .load_subtitle_bytes(&mut loaded, bytes, "clip.cap")
            .expect("the fixture loads");
        loaded
    }

    fn load_old(bytes: &[u8]) -> Subtitle {
        let mut loaded = Subtitle::empty();
        CheetahCaptionOld
            .load_subtitle_bytes(&mut loaded, bytes, "clip.cap")
            .expect("the fixture loads");
        loaded
    }

    #[test]
    fn the_names_and_extensions_match_the_csharp_values() {
        assert_eq!(CheetahCaption.name(), "Cheetah Caption");
        assert_eq!(CheetahCaption.extension(), "cap");
        assert_eq!(CheetahCaptionOld.name(), "Cheetah Caption Old");
        assert_eq!(CheetahCaptionOld.extension(), "cap");
        assert_eq!(CheetahCaptionAsc.name(), "Cheetah Caption ASC");
        assert_eq!(CheetahCaptionAsc.extension(), "asc");
    }

    #[test]
    fn a_new_cap_file_is_detected_inside_the_size_window() {
        let sample = subtitle(&[
            ("Hello world, this is a caption", 1000.0, 3000.0),
            ("Second caption line follows here", 5000.0, 7000.0),
            ("Third caption line closes it out", 9000.0, 11000.0),
        ]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        assert!(bytes.len() >= MINIMUM_FILE_LENGTH);
        assert!(CheetahCaption.is_mine_bytes(&bytes, "clip.cap"));
        assert!(CheetahCaption.is_mine_bytes(&bytes, "CLIP.CAP"));
        assert!(
            !CheetahCaption.is_mine_bytes(&bytes, "clip.txt"),
            "the extension is part of the shape"
        );
        assert!(!CheetahCaption.is_mine_bytes(&bytes[..100], "clip.cap"));

        let mut without_marker = bytes.clone();
        without_marker[1] = 0x99;
        let mut padded = without_marker.clone();
        while padded.len() < 300 {
            padded.push(0);
        }
        assert!(
            !CheetahCaption.is_mine_bytes(&padded, "clip.cap"),
            "no EA 22 marker, no claim"
        );
    }

    #[test]
    fn an_old_cap_file_is_detected_by_its_header_and_parse() {
        let sample = subtitle(&[("Hello world", 1000.0, 3000.0)]);
        let bytes = CheetahCaptionOld
            .to_bytes(&sample)
            .expect("the sample writes");
        assert_eq!(bytes.len(), HEADER_LENGTH + OLD_RECORD_LENGTH);
        assert!(CheetahCaptionOld.is_mine_bytes(&bytes, "clip.cap"));
        assert!(CheetahCaptionOld.is_mine_bytes(&bytes, "CLIP.CAP"));
        assert!(!CheetahCaptionOld.is_mine_bytes(&bytes, "clip.txt"));
        assert!(!CheetahCaptionOld.is_mine_bytes(&bytes[..150], "clip.cap"));
    }

    #[test]
    fn the_two_binary_variants_reject_each_other_and_existing_formats() {
        let sample = subtitle(&[
            ("Hello world, this is a caption", 1000.0, 3000.0),
            ("Second caption line follows here", 5000.0, 7000.0),
        ]);
        let new_bytes = CheetahCaption.to_bytes(&sample).expect("new writes");
        let old_bytes = CheetahCaptionOld.to_bytes(&sample).expect("old writes");

        assert!(CheetahCaption.is_mine_bytes(&new_bytes, "clip.cap"));
        assert!(!CheetahCaption.is_mine_bytes(&old_bytes, "clip.cap"));
        assert!(CheetahCaptionOld.is_mine_bytes(&old_bytes, "clip.cap"));
        assert!(!CheetahCaptionOld.is_mine_bytes(&new_bytes, "clip.cap"));

        let mut loaded = Subtitle::empty();
        assert!(
            CheetahCaption
                .load_subtitle_bytes(&mut loaded, &old_bytes, "clip.cap")
                .is_err()
        );
        assert!(
            CheetahCaptionOld
                .load_subtitle_bytes(&mut loaded, &new_bytes, "clip.cap")
                .is_err()
        );

        // No earlier binary format claims either file, and the registry
        // resolves each to its own variant.
        assert_eq!(
            BinaryFormatRegistry::detect_best(&new_bytes, "clip.cap")
                .expect("the new file is claimed")
                .name(),
            "Cheetah Caption"
        );
        assert_eq!(
            BinaryFormatRegistry::detect_best(&old_bytes, "clip.cap")
                .expect("the old file is claimed")
                .name(),
            "Cheetah Caption Old"
        );
        assert!(!crate::pac::Pac.is_mine_bytes(&new_bytes, "clip.cap"));
        assert!(!crate::spt::Spt.is_mine_bytes(&old_bytes, "clip.cap"));
    }

    #[test]
    fn a_new_cap_round_trip_keeps_text_and_times() {
        let sample = subtitle(&[
            ("Hello world", 1000.0, 3000.0),
            ("Line one\nLine two", 5000.0, 7000.0),
            ("Third cue", 9000.0, 11000.0),
        ]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        assert_eq!(&bytes[..4], &[0xEA, 0x22, 1, 0]);
        assert_eq!(&bytes[4..6], &[3, 0]);
        assert_eq!(&bytes[6..10], &[9, 0xA8, 0xAF, 0x4F]);
        assert!(bytes[10..HEADER_LENGTH].iter().all(|byte| *byte == 0));

        let loaded = load_new(&bytes);
        assert_eq!(loaded.paragraphs.len(), 3);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(loaded.paragraphs[1].text, "Line one\nLine two");
        assert_eq!(loaded.paragraphs[1].number, 2);
        assert_eq!(loaded.paragraphs[2].text, "Third cue");
        assert_eq!(loaded.paragraphs[2].end_time.total_milliseconds(), 11000.0);
    }

    #[test]
    fn a_new_cap_close_cue_uses_the_short_form_and_repairs_its_end() {
        let sample = subtitle(&[
            ("First\nsecond", 1000.0, 2000.0),
            ("Next cue", 3000.0, 5000.0),
        ]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        // The first record is short-form multi-line: type 0x42 and the
        // 02:01:00:00 sentinel end.
        assert_eq!(bytes[HEADER_LENGTH + 1], 0x42);
        assert_eq!(&bytes[HEADER_LENGTH + 6..HEADER_LENGTH + 10], &[2, 1, 0, 0]);

        let loaded = load_new(&bytes);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "First\nsecond");
        // The reader repairs a sentinel end to the next start minus 24 ms,
        // not to the written end of 2000 ms.
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2976.0);
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 5000.0);
    }

    #[test]
    fn a_new_cap_last_cue_with_an_out_of_range_duration_is_repaired() {
        let sample = subtitle(&[("Short", 1000.0, 3000.0), ("Last cue", 5000.0, 20_000.0)]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        let loaded = load_new(&bytes);
        assert_eq!(loaded.paragraphs.len(), 2);
        // Eight visible characters at 15 cps is under the 1000 ms floor, so
        // the repaired end is start + 1000 ms.
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn a_new_cap_round_trip_keeps_italics_and_table_characters() {
        let sample = subtitle(&[
            ("<i>First line\nsecond line</i>", 1000.0, 3000.0),
            ("áéíóú âêîôû\nàè Ññ ç¢ £¿½® ♪", 5000.0, 7000.0),
        ]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        let loaded = load_new(&bytes);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "<i>First line\nsecond line</i>");
        assert_eq!(loaded.paragraphs[1].text, "áéíóú âêîôû\nàè Ññ ç¢ £¿½® ♪");
    }

    #[test]
    fn a_new_cap_writer_transliterates_what_cp1252_cannot_write_directly() {
        let sample = subtitle(&[
            ("Café … “quoted” — €", 1000.0, 3000.0),
            ("你好 test", 5000.0, 7000.0),
        ]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        let loaded = load_new(&bytes);
        assert_eq!(loaded.paragraphs[0].text, "Café ... \"quoted\" — €");
        assert_eq!(loaded.paragraphs[1].text, "?? test");
    }

    #[test]
    fn a_new_cap_empty_subtitle_writes_a_header_only_file() {
        let bytes = CheetahCaption
            .to_bytes(&Subtitle::empty())
            .expect("an empty subtitle writes");
        assert_eq!(bytes.len(), HEADER_LENGTH);
        assert_eq!(&bytes[..4], &[0xEA, 0x22, 1, 0]);
        assert!(!CheetahCaption.is_mine_bytes(&bytes, "clip.cap"));
        let loaded = load_new(&bytes);
        assert!(loaded.paragraphs.is_empty());
    }

    #[test]
    fn a_new_cap_cue_past_the_length_byte_is_refused() {
        let sample = subtitle(&[(&"a".repeat(300), 1000.0, 3000.0)]);
        let error = CheetahCaption
            .to_bytes(&sample)
            .expect_err("a too-long cue is refused");
        assert!(
            error.to_string().contains("255"),
            "the error names the length byte limit: {error}"
        );
    }

    #[test]
    fn an_old_cap_round_trip_keeps_two_lines_and_times() {
        let sample = subtitle(&[
            ("Hello world", 1000.0, 3000.0),
            ("First line\nsecond line", 5000.0, 7000.0),
        ]);
        let bytes = CheetahCaptionOld
            .to_bytes(&sample)
            .expect("the sample writes");
        assert_eq!(bytes.len(), HEADER_LENGTH + 2 * OLD_RECORD_LENGTH);
        assert_eq!(&bytes[..2], &[0xEA, 0x10]);
        assert_eq!(
            &bytes[HEADER_LENGTH + OLD_LINE_ONE_OFFSET..HEADER_LENGTH + OLD_LINE_ONE_OFFSET + 11],
            b"Hello world"
        );

        let loaded = load_old(&bytes);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(loaded.paragraphs[1].text, "First line\nsecond line");
        assert_eq!(loaded.paragraphs[1].number, 2);
    }

    #[test]
    fn an_old_cap_writer_truncates_and_transliterates_its_slots() {
        let sample = subtitle(&[
            (&"0123456789".repeat(5), 1000.0, 3000.0),
            ("Café — €uro", 5000.0, 7000.0),
            ("one\ntwo\nthree", 9000.0, 11000.0),
        ]);
        let bytes = CheetahCaptionOld
            .to_bytes(&sample)
            .expect("the sample writes");
        let loaded = load_old(&bytes);
        assert_eq!(loaded.paragraphs.len(), 3);
        assert_eq!(loaded.paragraphs[0].text.len(), OLD_LINE_LENGTH);
        assert_eq!(loaded.paragraphs[0].text, "0123456789".repeat(5)[..38]);
        assert_eq!(loaded.paragraphs[1].text, "Cafe - ?uro");
        assert_eq!(loaded.paragraphs[2].text, "one\ntwo three");
    }

    #[test]
    fn an_old_cap_zero_end_is_repaired_from_the_next_cue_and_last_cue() {
        let sample = subtitle(&[
            ("First", 1000.0, 1000.0),
            ("Middle", 4000.0, 6000.0),
            ("last", 10000.0, 10000.0),
        ]);
        let bytes = CheetahCaptionOld
            .to_bytes(&sample)
            .expect("the sample writes");
        let loaded = load_old(&bytes);
        assert_eq!(loaded.paragraphs.len(), 3);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3976.0);
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 6000.0);
        // Four visible characters are under the 1000 ms floor.
        assert_eq!(loaded.paragraphs[2].end_time.total_milliseconds(), 11000.0);
    }

    #[test]
    fn an_old_cap_empty_subtitle_writes_a_header_only_file() {
        let bytes = CheetahCaptionOld
            .to_bytes(&Subtitle::empty())
            .expect("an empty subtitle writes");
        assert_eq!(bytes.len(), HEADER_LENGTH);
        assert!(bytes[2..].iter().all(|byte| *byte == 0));
        assert!(!CheetahCaptionOld.is_mine_bytes(&bytes, "clip.cap"));
        let loaded = load_old(&bytes);
        assert!(loaded.paragraphs.is_empty());
    }

    #[test]
    fn an_asc_file_is_detected_by_its_caption_numbers() {
        let good = test_lines(
            "*WIDTH 32\n\n** Caption Number 1\n*PopOn\n*T 00:00:01:00\n*E 00:00:03:00\n*BottomUp\n*Cf16\nHello\\E\n",
        );
        assert!(CheetahCaptionAsc.is_mine(&good, "clip.asc"));
        assert_eq!(
            FormatRegistry::detect_best(&good, "clip.asc")
                .expect("a format claims the file")
                .name(),
            "Cheetah Caption ASC"
        );

        let lower = test_lines("** caption number 7\n*T 00:00:01:00\nHello\n");
        assert!(CheetahCaptionAsc.is_mine(&lower, "clip.asc"));

        assert!(!CheetahCaptionAsc.is_mine(&test_lines("Just prose\nmore prose\n"), "clip.asc"));
        assert!(
            !CheetahCaptionAsc.is_mine(
                &test_lines("** Caption Number 1\nno time codes here\n"),
                "clip.txt"
            ),
            "a caption without a start does not outnumber its error"
        );
    }

    #[test]
    fn an_asc_parse_handles_frames_missing_ends_and_commands() {
        let source = test_lines(
            "*WIDTH 32\n\
             ** Caption Number 1\n\
             *PopOn\n\
             *T 00:00:01:12\n\
             *E 00:00:03:00\n\
             *BottomUp\n\
             *Cf16\n\
             One\\E\n\
             \n\
             ** Caption Number 2\n\
             *T 00:00:05:00\n\
             Two\n\
             lines\n\
             ** Caption Number 3\n\
             *T 00:00:10:00\n\
             Three\\E\n",
        );
        let mut loaded = Subtitle::empty();
        CheetahCaptionAsc
            .load_subtitle(&mut loaded, &source, "clip.asc")
            .expect("the captions load");
        assert_eq!(loaded.paragraphs.len(), 3);
        assert_eq!(loaded.paragraphs[0].text, "One");
        // 12 frames at 23.976 read as 500 ms.
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(loaded.paragraphs[1].text, "Two\nlines");
        // No *E: the caption lasts until the next starts, minus the gap.
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 9976.0);
        assert_eq!(loaded.paragraphs[2].text, "Three");
        // Last caption without *E gets the optimal (floored) duration.
        assert_eq!(loaded.paragraphs[2].end_time.total_milliseconds(), 11000.0);
        assert_eq!(loaded.paragraphs[2].number, 3);
    }

    #[test]
    fn an_asc_caption_without_a_start_is_dropped_as_an_error() {
        let source = test_lines(
            "** Caption Number 1\n\
             *E 00:00:03:00\n\
             No start here\n\
             ** Caption Number 2\n\
             *T 00:00:05:00\n\
             Kept\n",
        );
        let (paragraphs, errors) = CheetahCaptionAsc::parse_lines(&source);
        assert_eq!(paragraphs.len(), 1);
        assert_eq!(errors, 1);
        assert_eq!(paragraphs[0].text, "Kept");
        assert!(
            !CheetahCaptionAsc.is_mine(&source, "clip.asc"),
            "one paragraph does not outnumber one error"
        );
    }

    #[test]
    fn an_asc_writer_emits_the_csharp_shape_and_round_trips() {
        let sample = subtitle(&[
            ("Hello", 1000.0, 3000.0),
            ("<i>World</i>\nAgain", 5000.0, 7000.0),
        ]);
        let written = CheetahCaptionAsc
            .to_text(&sample, String::new())
            .expect("the sample writes");
        assert_eq!(
            written,
            "*WIDTH 32\n\n\
             ** Caption Number 1\n\
             *PopOn\n\
             *T 00:00:01:00\n\
             *E 00:00:03:00\n\
             *BottomUp\n\
             *Cf16\n\
             Hello\\E\n\n\
             ** Caption Number 2\n\
             *PopOn\n\
             *T 00:00:05:00\n\
             *E 00:00:07:00\n\
             *BottomUp\n\
             *Cf16\n\
             World\n\
             Again\\E\n\n"
        );

        let mut loaded = Subtitle::empty();
        CheetahCaptionAsc
            .load_subtitle(&mut loaded, &test_lines(&written), "clip.asc")
            .expect("the written captions load");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        // The writer strips the italic tags, as in C#.
        assert_eq!(loaded.paragraphs[1].text, "World\nAgain");
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 7000.0);
    }

    #[test]
    fn an_asc_time_code_carries_a_full_frame_into_the_next_second() {
        assert_eq!(to_hhmmssff(TimeCode::new(1999.0)), "00:00:02:00");
        assert_eq!(to_hhmmssff(TimeCode::new(1500.0)), "00:00:01:12");
        assert_eq!(to_hhmmssff(TimeCode::new(f64::NAN)), "00:00:00:00");
    }

    #[test]
    fn an_asc_empty_subtitle_and_malformed_lines_fail_the_load() {
        let written = CheetahCaptionAsc
            .to_text(&Subtitle::empty(), String::new())
            .expect("an empty subtitle writes");
        assert_eq!(written, "*WIDTH 32\n\n");
        let mut loaded = Subtitle::empty();
        assert!(
            CheetahCaptionAsc
                .load_subtitle(&mut loaded, &test_lines(&written), "clip.asc")
                .is_err()
        );
        assert!(
            CheetahCaptionAsc
                .load_subtitle(
                    &mut loaded,
                    &test_lines("** Caption Number 1\n*t 00:00:01:00\nHi\n"),
                    "clip.asc"
                )
                .is_err(),
            "a lowercase *t start is not a time line"
        );
        assert!(
            CheetahCaptionAsc
                .load_subtitle(&mut loaded, &[], "clip.asc")
                .is_err()
        );
    }

    #[test]
    fn hostile_binary_input_never_panics_either_loader() {
        let mut new_garbage = vec![0xEA, 0x22, 1, 0];
        new_garbage.extend(std::iter::repeat_n(0xFF, 300));
        let mut old_garbage = vec![0xEA, 0x10];
        old_garbage.extend(std::iter::repeat_n(0xFF, 400));
        let patterned: Vec<u8> = (0..500).map(|index| (index * 37 % 256) as u8).collect();
        let mut new_patterned = vec![0xEA, 0x22, 1, 0];
        new_patterned.extend(std::iter::repeat_n(0, 124));
        new_patterned.extend_from_slice(&patterned);
        let mut old_patterned = vec![0xEA, 0x10];
        old_patterned.extend(std::iter::repeat_n(0, 126));
        old_patterned.extend_from_slice(&patterned);

        for bytes in [
            b"".as_slice(),
            b"\xEA\x22\x01".as_slice(),
            b"not a cheetah file at all, padded out to length...........".as_slice(),
            new_garbage.as_slice(),
            new_patterned.as_slice(),
        ] {
            let mut loaded = Subtitle::empty();
            let _ = CheetahCaption.load_subtitle_bytes(&mut loaded, bytes, "hostile.cap");
            let _ = CheetahCaptionOld.load_subtitle_bytes(&mut loaded, bytes, "hostile.cap");
        }
        for bytes in [old_garbage.as_slice(), old_patterned.as_slice()] {
            let mut loaded = Subtitle::empty();
            let _ = CheetahCaptionOld.load_subtitle_bytes(&mut loaded, bytes, "hostile.cap");
            let _ = CheetahCaption.load_subtitle_bytes(&mut loaded, bytes, "hostile.cap");
        }

        // A truncated new-`.cap` record is skipped, not indexed into.
        let sample = subtitle(&[("Hello world, truncated soon", 1000.0, 3000.0)]);
        let bytes = CheetahCaption.to_bytes(&sample).expect("the sample writes");
        let mut loaded = Subtitle::empty();
        CheetahCaption
            .load_subtitle_bytes(&mut loaded, &bytes[..150], "clip.cap")
            .expect("a truncated record loads as no cues");
        assert!(loaded.paragraphs.is_empty());

        // Hostile times on the writer side write zero clock bytes instead
        // of overflowing.
        let hostile = subtitle(&[("x", f64::NAN, f64::INFINITY)]);
        assert!(CheetahCaption.to_bytes(&hostile).is_ok());
        assert!(CheetahCaptionOld.to_bytes(&hostile).is_ok());
        assert!(CheetahCaptionAsc.to_text(&hostile, String::new()).is_ok());
    }
}
