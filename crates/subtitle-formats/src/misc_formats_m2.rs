//! Wave 16 formats M2: `Grid608`, `InqScribe`, `NVivoTranscript`, `OtterAi`,
//! `Pe2`, `SmartTitler`, `Ted20`, `TSB4`, `Titra`, `WinCaps32` and `ZeroG`.
//!
//! C# references (in `SubtitleEdit/src/libse/SubtitleFormats/`):
//! `Grid608.cs`, `InqScribe.cs`, `NVivoTranscript.cs`, `OtterAi.cs`, `PE2.cs`,
//! `SmartTitler.cs`, `Ted20.cs`, `TSB4.cs`, `Titra.cs`, `WinCaps32.cs`,
//! `ZeroG.cs`.
//!
//! `Grid608`, `InqScribe`, `NVivoTranscript`, `OtterAi`, `Pe2`, `SmartTitler`,
//! `Ted20`, `Titra` and `ZeroG` are text formats in the C# registry;
//! `TSB4` and `WinCaps32` are listed among the binary formats there and are
//! implemented as [`BinarySubtitleFormat`]s here.
//!
//! # Documented differences / limits
//!
//! - The crate has no `regex` dependency, so every C# `Regex` detector is a
//!   hand-written matcher that accepts the same line shape (and rejects the
//!   same near misses). `\d` is ASCII digits here, the only digits the integer
//!   parses accept.
//! - `TimeCode` stores total milliseconds only; clock components are
//!   recomputed from the total on write, and an absurd clock (beyond
//!   `TimeCode::MAX_SUPPORTED_TOTAL_MILLIS`) is treated as a parse error
//!   instead of silently wrapping.
//! - `Environment.NewLine` is the crate's [`NEWLINE`] (`"\n"`). `SmartTitler`
//!   keeps the literal `"\r\n"` its C# writer puts between the time line and
//!   the text, which is not `Environment.NewLine`.
//! - `Utilities.AutoBreakLine` and `Utilities.RemoveUnneededSpaces` are not
//!   ported (as in the other wave 16 modules): text stays as loaded and
//!   nothing is dropped.
//! - `Utilities.GetOptimalDisplayMilliseconds` runs with the C# defaults:
//!   optimal 15 chars/s and the 1000-8000 ms display bounds
//!   ([`optimal_display_milliseconds`]).
//! - [`Grid608`]: the C# grid row regex counts UTF-16 code units; this port
//!   counts `char`s. Grid files are ASCII, so only hostile input can tell the
//!   two apart.
//! - [`InqScribe`]: the declared `timecode.fps` is applied to this one load
//!   only (the C# code mutates the global frame rate and restores it
//!   afterwards). The writer's template uses `"\n"` line endings where the C#
//!   verbatim string keeps the source file's line endings.
//! - [`NVivoTranscript`]: the C# writer emits an unpadded hour
//!   (`1:01:05`) while the reader only accepts a two-digit hour, so a cue over
//!   one hour does not survive a save/load round trip in C#. The port keeps
//!   both behaviours rather than fixing the reference.
//! - [`OtterAi`]: the writer's negative-time formatting is reproduced by
//!   formatting the absolute value and prefixing `-`, which is what the C#
//!   `RemoveChar('-')` dance produces.
//! - [`Pe2`]: the C# reader assigns a 3000 ms end time to a trailing cue that
//!   never got an end-time line and then never adds it, silently losing the
//!   text. The port keeps the cue (documented divergence, no text is dropped).
//! - [`SmartTitler`]: `HtmlUtil.RemoveOpenCloseTags(text, HtmlUtil.TagFont)`
//!   is a small `<font ...>` / `</font>` scanner; the `ý` header lines are
//!   ignored by the reader exactly as in C#.
//! - [`Ted20`] reads the file itself (the C# class ignores the decoded lines),
//!   so detection and loading need a real path. The C# `IsMine` re-loads the
//!   file; the port reads it once, through an 8 KiB-chunked reader capped at
//!   the C# size window. A `0d 02 01` / `12 29` escape that runs past the end
//!   of the buffer stops the text instead of throwing. `Encoding.UTF8.GetString`
//!   per single byte is kept: bytes above 0x7f become U+FFFD.
//! - [`Tsb4`]: the C# code page number is mapped to the `encoding_rs` label
//!   for the common Windows code pages (874, 932, 936, 949, 950, 1250-1258 and
//!   65001); code page 0 and unknown pages decode as UTF-8 lossy instead of
//!   throwing. Byte counts that run past the buffer are clamped, and a
//!   negative text length is skipped, where C# would throw.
//! - [`WinCaps32`]: `Utilities.AutoBreakLine` is not ported, so the cue text
//!   keeps its own line breaks. Odd UTF-16 byte counts drop the trailing byte.
//! - Load-only formats return [`FormatError::SerializeFailed`] from their
//!   writer, matching the C# `"Not supported!"` / `NotImplementedException`
//!   stubs without writing a file that only holds that sentence.

use std::fs;
use std::io::Read;

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames, time_parts};
use crate::line_format_helpers::{renumber, visible_text};
use crate::text::{
    self, DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_at,
    frames_to_milliseconds_max_999_at, is_integer, optimal_display_milliseconds, split_lines,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_GAP: f64 = 24.0;
/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;
/// C# `GeneralSettings.SubtitleMaximumCharactersPerSeconds` default.
const MAXIMUM_CPS: f64 = 25.0;
/// C# `GeneralSettings.NewEmptyDefaultMs` default.
const NEW_EMPTY_DEFAULT_MS: f64 = 2000.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// The C# `GetFrameForCalculation`: the exact NTSC rate for 23.976, 29.97 and
/// 59.94, the rate itself otherwise.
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

/// C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate` at an explicit rate:
/// round away from zero, clamp a full frame count instead of carrying.
fn frames_max_at(milliseconds: f64, frame_rate: f64) -> i64 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(frame_rate))).round();
    if frames >= frame_rate {
        (frame_rate - 0.01) as i64
    } else {
        frames as i64
    }
}

/// C# `TimeCode.ToFrameString(separator)` at an explicit frame rate:
/// `hh:mm:ss<sep>ff`, carrying a rounded-up full frame into the next second.
fn encode_frame_string(tc: &TimeCode, separator: char, frame_rate: f64) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(tc);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / frame_rate)).round_ties_even();
    if frames >= frame_rate - 0.001 {
        let total_seconds = hours * 3_600 + minutes * 60 + seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}{separator}00",
            total_seconds / 3_600,
            total_seconds / 60 % 60,
            total_seconds % 60
        );
    }
    let frame_component = frames_max_at(milliseconds as f64, frame_rate);
    format!("{hours:02}:{minutes:02}:{seconds:02}{separator}{frame_component:02}")
}

/// C# `TimeCode.ToHHMMSSFF` at the default frame rate.
fn encode_hhmmss_ff(tc: &TimeCode) -> String {
    encode_frame_string(tc, ':', DEFAULT_FRAME_RATE)
}

/// Total milliseconds of a C# `TimeCode(hours, minutes, seconds, milliseconds)`.
fn time_code_from_parts(
    hours: i64,
    minutes: i64,
    seconds: i64,
    milliseconds: f64,
) -> Option<TimeCode> {
    let total = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + milliseconds;
    if !total.is_finite() || total < 0.0 || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(total))
}

/// Parse an integer the way `int.Parse` does for these formats: optional
/// surrounding white space and sign, decimal digits.
fn parse_int(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

/// C# `string.Split(SplitCharColon, StringSplitOptions.RemoveEmptyEntries)`.
fn split_colon_remove_empty(text: &str) -> Vec<&str> {
    text.split(':').filter(|part| !part.is_empty()).collect()
}

/// C# `DecodeTimeCodeFramesFourParts`: `h:mm:ss:ff`, the frame field converted
/// through `FramesToMillisecondsMax999` at the default frame rate.
fn decode_frames_four(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours = parse_int(parts[0])?;
    let minutes = parse_int(parts[1])?;
    let seconds = parse_int(parts[2])?;
    let frames = parse_int(parts[3])?;
    let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    time_code_from_parts(hours, minutes, seconds, milliseconds)
}

/// C# `SubtitleFormat.IsMine` default: run the loader and require more
/// paragraphs than errors.
fn load_based_detection(lines: &[String], parse: impl Fn(&[String]) -> (Subtitle, usize)) -> bool {
    let (subtitle, errors) = parse(lines);
    subtitle.paragraphs.len() > errors
}

/// C# `Subtitle.RecalculateDisplayTimes(maxCps, null, optimalCps)` with the
/// default gap and display bounds.
fn recalculate_display_times(subtitle: &mut Subtitle) {
    let count = subtitle.paragraphs.len();
    for index in 0..count {
        let (start, characters, optimal) = {
            let paragraph = &subtitle.paragraphs[index];
            (
                paragraph.start_time.total_milliseconds(),
                text::visible_character_count(&paragraph.text) as f64,
                optimal_display_milliseconds(&paragraph.text, OPTIMAL_CPS),
            )
        };
        let mut end = start + optimal;
        let elapsed = end - start;
        let characters_per_second = if elapsed < 1.0 {
            999.0
        } else {
            characters / (elapsed / 1000.0)
        };
        if characters_per_second > MAXIMUM_CPS {
            let mut max_duration = (characters / MAXIMUM_CPS * 1000.0).floor();
            if characters / (max_duration / 1000.0) > MAXIMUM_CPS {
                max_duration += 1.0;
            }
            end = start + max_duration;
        }
        let best_end = if index + 1 < count {
            subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds()
                - MIN_GAP
        } else {
            f64::MAX
        };
        if end > best_end {
            end = best_end;
        }
        if end - start <= 0.0 {
            end = start + 1.0;
        }
        subtitle.paragraphs[index].end_time = TimeCode::new(end);
    }
}

/// Read a file through a size-capped, chunked reader.
///
/// `std::fs::read` and `Read::read_to_end` are disallowed workspace-wide for
/// untrusted input, so the bytes are pulled in fixed chunks up to the cap.
fn read_capped(file_name: &str, limit: u64) -> std::io::Result<Vec<u8>> {
    let file = fs::File::open(file_name)?;
    let mut reader = file.take(limit);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    Ok(bytes)
}

/// Decode UTF-16 little endian, replacement characters for malformed units.
fn decode_utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

// ---------------------------------------------------------------------------
// Grid608
// ---------------------------------------------------------------------------

/// CCExtractor Grid 608 (`.g608`) - C# `Grid608`.
///
/// SubRip-like blocks where each caption is the verbatim 15-row CEA-608 grid.
/// Every row is 96 characters: 32 of text, 32 of per-cell color (`0`-`9`,
/// `9` = transparent/empty) and 32 of per-cell font (`R` regular, `I` italics,
/// `U` underline, `B` underline + italics).
#[derive(Debug)]
pub struct Grid608;

const GRID_ROWS: usize = 15;
const GRID_COLUMNS: usize = 32;

fn is_two_ascii_digits(bytes: &[u8], index: &mut usize) -> bool {
    if *index + 2 > bytes.len()
        || !bytes[*index].is_ascii_digit()
        || !bytes[*index + 1].is_ascii_digit()
    {
        return false;
    }
    *index += 2;
    true
}

fn is_three_ascii_digits(bytes: &[u8], index: &mut usize) -> bool {
    if *index + 3 > bytes.len()
        || !bytes[*index].is_ascii_digit()
        || !bytes[*index + 1].is_ascii_digit()
        || !bytes[*index + 2].is_ascii_digit()
    {
        return false;
    }
    *index += 3;
    true
}

fn expect_byte(bytes: &[u8], index: &mut usize, byte: u8) -> bool {
    if bytes.get(*index) != Some(&byte) {
        return false;
    }
    *index += 1;
    true
}

/// `^\d\d:\d\d:\d\d,\d\d\d --> \d\d:\d\d:\d\d,\d\d\d$`.
fn is_grid_time_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b',')
        && is_three_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b' ')
        && expect_byte(bytes, &mut i, b'-')
        && expect_byte(bytes, &mut i, b'-')
        && expect_byte(bytes, &mut i, b'>')
        && expect_byte(bytes, &mut i, b' ')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b',')
        && is_three_ascii_digits(bytes, &mut i)
        && i == bytes.len()
}

/// `^.{32}[0-9E]{32}[RIUBE]{32}\s*$`.
fn is_grid_row(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut end = chars.len();
    while end > 0 && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    if end != 3 * GRID_COLUMNS {
        return false;
    }
    chars[GRID_COLUMNS..2 * GRID_COLUMNS]
        .iter()
        .all(|ch| ch.is_ascii_digit() || *ch == 'E')
        && chars[2 * GRID_COLUMNS..3 * GRID_COLUMNS]
            .iter()
            .all(|ch| "RIUBE".contains(*ch))
}

/// The `hh:mm:ss,mmm` clock a Grid608 timing line carries.
fn encode_grid_time(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(tc);
    format!("{hours:02}:{minutes:02}:{seconds:02},{milliseconds:03}")
}

/// Parse an `hh:mm:ss,mmm --> hh:mm:ss,mmm` line (already shape-checked).
fn parse_grid_time_line(line: &str) -> Option<(TimeCode, TimeCode)> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for ch in line.chars() {
        if matches!(ch, ':' | ',' | ' ' | '-' | '>') {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.len() != 8 {
        return None;
    }
    let numbers: Vec<i64> = parts
        .iter()
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    let start = time_code_from_parts(numbers[0], numbers[1], numbers[2], numbers[3] as f64)?;
    let end = time_code_from_parts(numbers[4], numbers[5], numbers[6], numbers[7] as f64)?;
    Some((start, end))
}

fn add_grid_paragraph(subtitle: &mut Subtitle, paragraph: Option<Paragraph>, text: &str) {
    let Some(mut paragraph) = paragraph else {
        return;
    };
    paragraph.text = text
        .replace(&format!("</i>{NEWLINE}<i>"), NEWLINE)
        .trim()
        .to_string();
    if !paragraph.text.is_empty() {
        subtitle.paragraphs.push(paragraph);
    }
}

fn parse_grid608(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut errors = 0usize;
    let mut paragraph: Option<Paragraph> = None;
    let mut text = String::new();
    for line in lines {
        if is_grid_time_line(line) {
            add_grid_paragraph(&mut subtitle, paragraph.take(), &text);
            text.clear();
            match parse_grid_time_line(line) {
                Some((start, end)) => {
                    paragraph = Some(Paragraph::new(0, "", start, end));
                }
                None => {
                    errors += 1;
                    paragraph = None;
                }
            }
        } else if paragraph.is_some()
            && line.chars().count() >= 3 * GRID_COLUMNS
            && is_grid_row(line)
        {
            // CCExtractor writes NUL bytes for grid cells a stream never
            // touched - blanks.
            let chars: Vec<char> = line.chars().collect();
            let cells: String = chars[..GRID_COLUMNS]
                .iter()
                .map(|ch| if ch.is_control() { ' ' } else { *ch })
                .collect();
            let row_text = cells.trim();
            if !row_text.is_empty() {
                let font_block = &chars[2 * GRID_COLUMNS..3 * GRID_COLUMNS];
                let cell_chars: Vec<char> = cells.chars().collect();
                let first_cell = cell_chars.iter().position(|ch| *ch != ' ').unwrap_or(0);
                let mut is_italic = true;
                for (column, _) in row_text.chars().enumerate() {
                    let index = first_cell + column;
                    let cell = cell_chars.get(index).copied().unwrap_or(' ');
                    let font = font_block.get(index).copied().unwrap_or('R');
                    if cell != ' ' && font != 'I' && font != 'B' {
                        is_italic = false;
                        break;
                    }
                }
                if !text.is_empty() {
                    text.push_str(NEWLINE);
                }
                if is_italic {
                    text.push_str("<i>");
                    text.push_str(row_text);
                    text.push_str("</i>");
                } else {
                    text.push_str(row_text);
                }
            }
        } else if paragraph.is_none() && !line.trim().is_empty() && !is_integer(line.trim()) {
            errors += 1;
        }
    }
    add_grid_paragraph(&mut subtitle, paragraph, &text);
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn grid608_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::new();
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        output.push_str(&(index + 1).to_string());
        output.push('\n');
        output.push_str(&format!(
            "{} --> {}",
            encode_grid_time(&paragraph.start_time),
            encode_grid_time(&paragraph.end_time)
        ));
        output.push('\n');

        let text_lines = split_lines(&visible_text(&paragraph.text));
        let first_text_row = GRID_ROWS.saturating_sub(text_lines.len());
        for row in 0..GRID_ROWS {
            let mut text = String::new();
            if row >= first_text_row && row - first_text_row < text_lines.len() {
                text = text_lines[row - first_text_row]
                    .chars()
                    .take(GRID_COLUMNS)
                    .collect();
            }
            let mut colors = String::with_capacity(GRID_COLUMNS);
            for column in 0..GRID_COLUMNS {
                let non_blank = text.chars().nth(column).is_some_and(|ch| ch != ' ');
                colors.push(if non_blank { '0' } else { '9' });
            }
            let mut padded = text;
            let length = padded.chars().count();
            if length < GRID_COLUMNS {
                padded.push_str(&" ".repeat(GRID_COLUMNS - length));
            }
            output.push_str(&padded);
            output.push_str(&colors);
            output.push_str(&"R".repeat(GRID_COLUMNS));
            output.push('\n');
        }
        output.push('\n');
    }
    output.trim().to_string()
}

impl SubtitleFormat for Grid608 {
    fn extension(&self) -> &str {
        "g608"
    }

    fn name(&self) -> &str {
        "Grid 608"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // Require at least one well-formed grid row so plain SubRip files
        // never match.
        if !lines
            .iter()
            .any(|line| line.chars().count() >= 3 * GRID_COLUMNS && is_grid_row(line))
        {
            return false;
        }
        load_based_detection(lines, parse_grid608)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_grid608(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no Grid 608 captions found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(grid608_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// InqScribe
// ---------------------------------------------------------------------------

/// InqScribe 1.1 (`.inqscr`) - C# `InqScribe`.
///
/// A key=value template whose `text=` line holds `[hh:mm:ss.ff]` stamps (at the
/// declared `timecode.fps`) followed by the cue text, with `\r` escapes for
/// line breaks.
#[derive(Debug)]
pub struct InqScribe;

const INQSCRIBE_TEMPLATE: &str = r"app=InqScribe
cache.mediastart=[START]
cache.mediaend=[END]
file.data=
font.name=Arial
font.size=12
print.bottom=1.
print.left=1.
print.right=1.
print.top=1.
print.units=1
state.aspectratio=0.
state.leftcolwidth=890
state.mediaheight=720
state.mediawidth=1280
state.windowpos=327,155,1241,800
tc.format=[x]
tc.includesourcename=0
tc.omitframes=0
tc.unbracketed=0
text=[TEXT]
timecode.fps=30
type=file
version=1.1

";

/// The frame rate the InqScribe writer declares and encodes at.
const INQSCRIBE_WRITE_FPS: f64 = 30.0;

fn encode_inq_scribe_time(tc: &TimeCode) -> String {
    encode_frame_string(tc, '.', INQSCRIBE_WRITE_FPS)
}

/// Byte ranges of the `[hh:mm:ss.ff]` stamps in a text line.
fn inq_scribe_time_matches(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0;
    while i + 13 <= bytes.len() {
        let is_stamp = bytes[i] == b'['
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 3] == b':'
            && bytes[i + 4].is_ascii_digit()
            && bytes[i + 5].is_ascii_digit()
            && bytes[i + 6] == b':'
            && bytes[i + 7].is_ascii_digit()
            && bytes[i + 8].is_ascii_digit()
            && bytes[i + 9] == b'.'
            && bytes[i + 10].is_ascii_digit()
            && bytes[i + 11].is_ascii_digit()
            && bytes[i + 12] == b']';
        if is_stamp {
            matches.push((i, i + 13));
            i += 13;
        } else {
            i += 1;
        }
    }
    matches
}

fn decode_inq_scribe_time(value: &str, frame_rate: f64) -> Option<TimeCode> {
    let inner = value.trim_start_matches('[').trim_end_matches(']');
    let parts: Vec<&str> = inner
        .split([':', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours = parse_int(parts[0])?;
    let minutes = parse_int(parts[1])?;
    let seconds = parse_int(parts[2])?;
    let frames = parse_int(parts[3])?;
    let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, frame_rate);
    time_code_from_parts(hours, minutes, seconds, milliseconds)
}

fn parse_inq_scribe(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut load_frame_rate: Option<f64> = None;
    let mut id_found = false;
    let mut text_line = String::new();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !id_found {
            if line == "app=InqScribe" {
                id_found = true;
            } else if index > 10 {
                return (subtitle, 0);
            }
        } else if trimmed.starts_with("text=") {
            text_line = trimmed.to_string();
        } else if let Some(fps) = trimmed.strip_prefix("timecode.fps=")
            && let Ok(rate) = fps.parse::<f64>()
            && rate > 20.0
            && rate < 200.0
        {
            load_frame_rate = Some(rate);
        }
    }

    let frame_rate = load_frame_rate.unwrap_or(DEFAULT_FRAME_RATE);
    let matches = inq_scribe_time_matches(&text_line);
    for (i, &(start, end)) in matches.iter().enumerate() {
        let Some(start_time) = decode_inq_scribe_time(&text_line[start..end], frame_rate) else {
            continue;
        };
        let text = if i + 1 >= matches.len() {
            &text_line[end..]
        } else {
            &text_line[end..matches[i + 1].0]
        };
        let text = text.replace("\\r", NEWLINE).trim().to_string();
        subtitle
            .paragraphs
            .push(Paragraph::new(0, text, start_time, TimeCode::new(0.0)));
    }

    if subtitle.paragraphs.is_empty() {
        return (subtitle, 0);
    }

    let count = subtitle.paragraphs.len();
    for index in 0..count - 1 {
        let next_start = subtitle.paragraphs[index + 1]
            .start_time
            .total_milliseconds();
        let next_empty = subtitle.paragraphs[index + 1].text.is_empty();
        subtitle.paragraphs[index].end_time = if next_empty {
            TimeCode::new(next_start)
        } else {
            TimeCode::new(next_start - MIN_GAP)
        };
    }
    if let Some(last) = subtitle.paragraphs.last_mut() {
        let optimal = optimal_display_milliseconds(&last.text, OPTIMAL_CPS);
        last.end_time = TimeCode::new(last.start_time.total_milliseconds() + optimal);
    }
    subtitle.remove_empty_lines();
    renumber(&mut subtitle);
    (subtitle, 0)
}

fn inq_scribe_to_text(subtitle: &Subtitle) -> String {
    let mut template = INQSCRIBE_TEMPLATE.to_string();
    if subtitle.paragraphs.is_empty() {
        return template;
    }
    let first = &subtitle.paragraphs[0];
    let last = &subtitle.paragraphs[subtitle.paragraphs.len() - 1];
    template = template.replace("[START]", &encode_inq_scribe_time(&first.start_time));
    template = template.replace("[END]", &encode_inq_scribe_time(&last.end_time));

    let mut body = String::new();
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        body.push('[');
        body.push_str(&encode_inq_scribe_time(&paragraph.start_time));
        body.push_str("]\\r");
        body.push_str(&paragraph.text.replace(NEWLINE, "\\r"));
        body.push_str("\\r");
        if index + 1 < subtitle.paragraphs.len() {
            let next = &subtitle.paragraphs[index + 1];
            if next.start_time.total_milliseconds()
                > paragraph.end_time.total_milliseconds() + 200.0
            {
                body.push('[');
                body.push_str(&encode_inq_scribe_time(&paragraph.end_time));
                body.push_str("]\\r\\r");
            }
        } else {
            // The last paragraph has no following start time to imply its end,
            // so it needs an explicit end stamp.
            body.push('[');
            body.push_str(&encode_inq_scribe_time(&paragraph.end_time));
            body.push_str("]\\r");
        }
    }
    template.replace("[TEXT]", &body)
}

impl SubtitleFormat for InqScribe {
    fn extension(&self) -> &str {
        "inqscr"
    }

    fn name(&self) -> &str {
        "InqScribe 1.1"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_inq_scribe)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_inq_scribe(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no InqScribe text found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(inq_scribe_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// NVivoTranscript
// ---------------------------------------------------------------------------

/// nVivo transcript (`.txt`) - C# `NVivoTranscript`.
///
/// One cue per line: `mm:ss<TAB>SPEAKER:<TAB>text` (or `hh:mm:ss`), with the
/// speaker kept as the paragraph actor.
#[derive(Debug)]
pub struct NVivoTranscript;

/// Match `^\d\d:\d\d(:\d\d)?\t[A-Z\d]+:\t` and return the clock prefix length.
fn n_vivo_time_prefix_len(line: &str, with_hours: bool) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = 0;
    if !is_two_ascii_digits(bytes, &mut i) {
        return None;
    }
    if !expect_byte(bytes, &mut i, b':') || !is_two_ascii_digits(bytes, &mut i) {
        return None;
    }
    if with_hours && (!expect_byte(bytes, &mut i, b':') || !is_two_ascii_digits(bytes, &mut i)) {
        return None;
    }
    if !expect_byte(bytes, &mut i, b'\t') {
        return None;
    }
    let speaker_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_uppercase() || bytes[i].is_ascii_digit()) {
        i += 1;
    }
    if i == speaker_start || !expect_byte(bytes, &mut i, b':') || !expect_byte(bytes, &mut i, b'\t')
    {
        return None;
    }
    Some(speaker_start)
}

fn encode_n_vivo_time(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, _milliseconds) = time_parts(tc);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn parse_n_vivo(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut errors = 0usize;
    for line in lines {
        let trimmed = line.trim();
        let clock = if n_vivo_time_prefix_len(trimmed, false).is_some() {
            Some(format!("00:{}:00", &trimmed[..5]))
        } else if n_vivo_time_prefix_len(trimmed, true).is_some() {
            Some(format!("{}:00", &trimmed[..8]))
        } else {
            None
        };
        if let Some(clock) = clock {
            let fields: Vec<&str> = trimmed.split('\t').collect();
            if fields.len() == 3 {
                match decode_frames_four(&split_colon_remove_empty(&clock)) {
                    Some(start) => {
                        let mut paragraph =
                            Paragraph::new(0, fields[2].trim(), start, TimeCode::new(0.0));
                        paragraph.actor = fields[1].trim().to_string();
                        subtitle.paragraphs.push(paragraph);
                    }
                    None => errors += 1,
                }
            }
        } else if !trimmed.is_empty() {
            errors += 1;
        }
        if errors > 10 {
            return (subtitle, errors);
        }
    }

    let count = subtitle.paragraphs.len();
    for index in 0..count {
        let start = subtitle.paragraphs[index].start_time.total_milliseconds();
        let optimal = optimal_display_milliseconds(&subtitle.paragraphs[index].text, OPTIMAL_CPS);
        let mut end = if index + 1 < count {
            subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds()
                - 1.0
        } else {
            start + NEW_EMPTY_DEFAULT_MS
        };
        if end - start > MAX_DISPLAY_MS {
            end = start + optimal;
        }
        subtitle.paragraphs[index].end_time = TimeCode::new(end);
    }
    subtitle.remove_empty_lines();
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn n_vivo_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::new();
    for paragraph in &subtitle.paragraphs {
        output.push_str(&encode_n_vivo_time(&paragraph.start_time));
        output.push('\t');
        output.push_str(if paragraph.actor.is_empty() {
            "UNKNOWN1:"
        } else {
            paragraph.actor.as_str()
        });
        output.push('\t');
        output.push_str(&paragraph.text.replace(NEWLINE, " "));
        output.push('\n');
    }
    output.trim().to_string()
}

impl SubtitleFormat for NVivoTranscript {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "nVivo transcript"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_n_vivo)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_n_vivo(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no nVivo transcript lines found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(n_vivo_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// OtterAi
// ---------------------------------------------------------------------------

/// Otter AI transcription (`.txt`) - C# `OtterAi`.
///
/// Speaker headings ending in a short `m:ss` / `h:mm:ss` clock, followed by the
/// spoken text lines and a closing `Transcribed by https://otter.ai` tag.
#[derive(Debug)]
pub struct OtterAi;

const OTTER_SIGNATURE: &str = "Transcribed by https://otter.ai";

/// The leftmost ` \d{1,2}:\d\d$` match, else the leftmost ` \d{1,2}:\d\d:\d\d$`.
///
/// Returns the byte offset of the leading space and whether the match has
/// three clock fields.
fn otter_time_match(line: &str) -> Option<(usize, bool)> {
    let bytes = line.as_bytes();
    let two_part = (0..bytes.len()).find(|&i| {
        bytes[i] == b' ' && {
            let rest = &bytes[i + 1..];
            let mut j = 0;
            let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=2).contains(&digits) || digits == rest.len() {
                false
            } else {
                j += digits;
                rest.get(j) == Some(&b':')
                    && rest.get(j + 1).is_some_and(|b| b.is_ascii_digit())
                    && rest.get(j + 2).is_some_and(|b| b.is_ascii_digit())
                    && j + 3 == rest.len()
            }
        }
    });
    if let Some(index) = two_part {
        return Some((index, false));
    }
    let three_part = (0..bytes.len()).find(|&i| {
        bytes[i] == b' ' && {
            let rest = &bytes[i + 1..];
            let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=2).contains(&digits) || digits == rest.len() {
                false
            } else {
                let j = digits;
                rest.get(j) == Some(&b':')
                    && rest.get(j + 1).is_some_and(|b| b.is_ascii_digit())
                    && rest.get(j + 2).is_some_and(|b| b.is_ascii_digit())
                    && rest.get(j + 3) == Some(&b':')
                    && rest.get(j + 4).is_some_and(|b| b.is_ascii_digit())
                    && rest.get(j + 5).is_some_and(|b| b.is_ascii_digit())
                    && j + 6 == rest.len()
            }
        }
    });
    three_part.map(|index| (index, true))
}

/// `DecodeTimeCode`: `mm:ss` or `hh:mm:ss`, no frames.
fn decode_otter_time(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split(':').collect();
    match parts.len() {
        2 => {
            let minutes = parse_int(parts[0])?;
            let seconds = parse_int(parts[1])?;
            Some(TimeCode::new(
                minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0,
            ))
        }
        3 => {
            let hours = parse_int(parts[0])?;
            let minutes = parse_int(parts[1])?;
            let seconds = parse_int(parts[2])?;
            Some(TimeCode::new(
                hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0,
            ))
        }
        _ => None,
    }
}

/// `0:ss` / `m:ss` / `h:mm:ss`, with a `-` prefix for negative times.
fn encode_otter_time(tc: &TimeCode) -> String {
    let total = tc.total_milliseconds();
    let (hours, minutes, seconds, _milliseconds) = time_parts(&TimeCode::new(total.abs()));
    let clock = if minutes == 0 && hours == 0 {
        format!("0:{seconds:02}")
    } else if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    };
    if total < 0.0 {
        format!("-{clock}")
    } else {
        clock
    }
}

fn parse_otter_ai(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    if !lines.iter().any(|line| line.contains(OTTER_SIGNATURE)) {
        return (subtitle, 0);
    }
    let mut paragraph: Option<Paragraph> = None;
    let mut buffer = String::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == OTTER_SIGNATURE {
            continue;
        }
        if let Some((start, _three)) = otter_time_match(trimmed) {
            if let Some(mut previous) = paragraph.take()
                && !buffer.is_empty()
            {
                previous.text = buffer.trim().to_string();
                subtitle.paragraphs.push(previous);
            }
            let mut next = Paragraph::new(
                0,
                "",
                decode_otter_time(&trimmed[start..]).unwrap_or(TimeCode::new(0.0)),
                TimeCode::new(0.0),
            );
            if start > 0 {
                next.actor = trimmed[..start].trim().to_string();
            }
            buffer.clear();
            paragraph = Some(next);
        } else if paragraph.is_some() {
            buffer.push_str(trimmed);
            buffer.push('\n');
        }
    }
    if let Some(mut last) = paragraph
        && !buffer.is_empty()
    {
        last.text = buffer.trim().to_string();
        subtitle.paragraphs.push(last);
    }
    recalculate_display_times(&mut subtitle);
    renumber(&mut subtitle);
    (subtitle, 0)
}

fn otter_ai_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::new();
    for paragraph in &subtitle.paragraphs {
        if paragraph.actor.trim().is_empty() {
            output.push_str("Speaker");
        } else {
            output.push_str(&paragraph.actor);
        }
        output.push_str("  ");
        output.push_str(&encode_otter_time(&paragraph.start_time));
        output.push('\n');
        output.push_str(&paragraph.text);
        output.push_str("\n\n");
    }
    output.push_str(OTTER_SIGNATURE);
    output.push('\n');
    output
}

impl SubtitleFormat for OtterAi {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Otter AI transcription"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_otter_ai)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_otter_ai(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no Otter AI transcription found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(otter_ai_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// PE2
// ---------------------------------------------------------------------------

/// PE2 (`.txt`) - C# `Pe2`.
///
/// A `#PE2 Format file` marker followed by cue pairs: a `hh:mm:ss:ff text`
/// line and a bare `hh:mm:ss:ff` end line. `//` inside the text is a line
/// break.
#[derive(Debug)]
pub struct Pe2;

const PE2_TIME_START: u8 = 0;
const PE2_TEXT: u8 = 1;
const PE2_TIME_END_OR_TEXT: u8 = 2;

/// `^\d\d:\d\d:\d\d:\d\d `.
fn is_pe2_time_start(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b' ')
}

/// `^\d\d:\d\d:\d\d:\d\d$`.
fn is_pe2_time_end(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && expect_byte(bytes, &mut i, b':')
        && is_two_ascii_digits(bytes, &mut i)
        && i == bytes.len()
}

fn parse_pe2(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut paragraph: Option<Paragraph> = None;
    let mut expecting = PE2_TIME_START;
    let mut errors = 0usize;
    for line in lines {
        if is_pe2_time_start(line) {
            let parts = split_colon_remove_empty(&line[..11]);
            if let Some(tc) = decode_frames_four(&parts) {
                if let Some(mut previous) = paragraph.take() {
                    if previous.end_time.total_milliseconds() < 0.001 {
                        previous.end_time = TimeCode::new(tc.total_milliseconds() - MIN_GAP);
                    }
                    subtitle.paragraphs.push(previous);
                }
                let mut next = Paragraph::new(0, "", tc, TimeCode::new(0.0));
                expecting = PE2_TEXT;
                if line.chars().count() > 12 {
                    next.text = line[12..].trim().replace("//", NEWLINE);
                }
                paragraph = Some(next);
            } else {
                errors += 1;
            }
        } else if is_pe2_time_end(line) {
            let parts = split_colon_remove_empty(&line[..11]);
            if parts.len() == 4 && paragraph.is_some() {
                if let Some(tc) = decode_frames_four(&parts) {
                    let mut previous = paragraph.take().expect("checked above");
                    previous.end_time = tc;
                    if previous.start_time.total_milliseconds() < 0.001 {
                        errors += 1;
                    }
                    subtitle.paragraphs.push(previous);
                    expecting = PE2_TIME_START;
                } else {
                    errors += 1;
                }
            }
        } else if expecting == PE2_TEXT
            && let Some(current) = paragraph.as_mut()
        {
            if !line.is_empty() {
                let text = line.replace("//", NEWLINE);
                current.text.push_str(NEWLINE);
                current.text.push_str(&text);
                expecting = PE2_TIME_END_OR_TEXT;
                if current.text.chars().count() > 2000 {
                    errors += 100;
                    return (subtitle, errors);
                }
            }
        } else if !line.trim().is_empty() && line != "#PE2 Format file" {
            errors += 1;
        }
    }
    if let Some(mut last) = paragraph {
        if !last.text.is_empty() && last.end_time.total_milliseconds() < 0.001 {
            last.end_time = TimeCode::new(3000.0);
        }
        // C# drops this cue after assigning the end time; keeping it avoids
        // losing the text.
        if !last.text.is_empty() {
            subtitle.paragraphs.push(last);
        }
    }
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn pe2_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::from("#PE2 Format file\n");
    for paragraph in &subtitle.paragraphs {
        output.push_str(&encode_hhmmss_ff(&paragraph.start_time));
        output.push(' ');
        output.push_str(&paragraph.text.replace(NEWLINE, "//"));
        output.push('\n');
        output.push_str(&encode_hhmmss_ff(&paragraph.end_time));
        output.push('\n');
    }
    output.trim().to_string()
}

impl SubtitleFormat for Pe2 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "PE2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !lines.iter().any(|line| line.contains("#PE2")) {
            return false;
        }
        load_based_detection(lines, parse_pe2)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_pe2(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed("no PE2 cues found".to_string()));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(pe2_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// SmartTitler
// ---------------------------------------------------------------------------

/// Smart Titler (`.tek`) - C# `SmartTitler`.
///
/// A `ý`-prefixed configuration block, then `startFrame endFrame 1 1 0` time
/// lines followed by the (code page 1250-ish) text. A small character
/// dictionary maps the Latin digraphs back and forth.
#[derive(Debug)]
pub struct SmartTitler;

const SMART_TITLER_HEADER: &str = r"ý Smart Titl Editor / Smart Titler  (A)(C)1992-2001. Dragutin Nikolic
ý Serial No: XXXXXXXXXXXXXX
ý Korisnik: Prava i Prevodi - prevodioci
ý
ý KONFIGURACIONI PODACI
ý Dozvoljeno slova u redu: 30
ý Vremenska korekcija:  1.0000000000E+00
ý Radjeno vremenskih korekcija: TRUE
ý Slovni raspored ASCIR
ý
ý                                       Kraj info blocka.";

/// The C# `DecodeDictionary`: file character -> decoded text.
const SMART_TITLER_TABLE: &[(char, &str)] = &[
    ('Q', "Lj"),
    ('q', "lj"),
    ('W', "Nj"),
    ('w', "nj"),
    ('@', "Ž"),
    ('`', "ž"),
    ('\\', "Đ"),
    ('|', "đ"),
    ('[', "Š"),
    ('{', "š"),
    (']', "Ć"),
    ('}', "ć"),
    ('^', "Č"),
    ('~', "č"),
    ('Y', "Dž"),
    ('y', "dž"),
];

fn decode_smart_titler_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        match SMART_TITLER_TABLE.iter().find(|(key, _)| *key == ch) {
            Some((_, value)) => output.push_str(value),
            None => output.push(ch),
        }
    }
    output
}

fn encode_smart_titler_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len() {
            let pair = [chars[i], chars[i + 1]];
            if let Some((key, _)) = SMART_TITLER_TABLE
                .iter()
                .find(|(_, value)| value.chars().count() == 2 && value.chars().eq(pair))
            {
                output.push(*key);
                i += 2;
                continue;
            }
        }
        if let Some((key, _)) = SMART_TITLER_TABLE
            .iter()
            .find(|(_, value)| value.chars().count() == 1 && value.starts_with(chars[i]))
        {
            output.push(*key);
        } else {
            output.push(chars[i]);
        }
        i += 1;
    }
    output
}

/// `^\d+ \d+ \d \d \d$`.
fn is_smart_titler_time_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > start
    };
    if !digits(&mut i) || !expect_byte(bytes, &mut i, b' ') || !digits(&mut i) {
        return false;
    }
    for _ in 0..3 {
        if !expect_byte(bytes, &mut i, b' ') {
            return false;
        }
        if i >= bytes.len() || !bytes[i].is_ascii_digit() {
            return false;
        }
        i += 1;
    }
    i == bytes.len()
}

/// The C# `HtmlUtil.RemoveOpenCloseTags(text, HtmlUtil.TagFont)`: remove
/// `<font ...>` and `</font>` tags (case-insensitive), keep every other tag.
fn remove_font_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        output.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            output.push_str(&rest[open..]);
            return output;
        };
        let tag = &rest[open..open + close + 1];
        let inner = tag[1..tag.len() - 1].trim();
        let inner = inner.strip_prefix('/').unwrap_or(inner).trim_start();
        let name: String = inner
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect();
        if !name.eq_ignore_ascii_case("font") {
            output.push_str(tag);
        }
        rest = &rest[open + close + 1..];
    }
    output.push_str(rest);
    output
}

fn parse_smart_titler(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut paragraph: Option<Paragraph> = None;
    let mut errors = 0usize;
    for line in lines {
        let trimmed = line.trim();
        if is_smart_titler_time_line(trimmed) {
            if let Some(previous) = paragraph.take() {
                subtitle.paragraphs.push(previous);
            }
            let mut next = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() == 5 {
                match (parts[0].parse::<i64>(), parts[1].parse::<i64>()) {
                    (Ok(start), Ok(end)) => {
                        next.start_time = TimeCode::new(frames_to_milliseconds_at(
                            start as f64,
                            DEFAULT_FRAME_RATE,
                        ));
                        next.end_time = TimeCode::new(frames_to_milliseconds_at(
                            end as f64,
                            DEFAULT_FRAME_RATE,
                        ));
                    }
                    _ => errors += 1,
                }
            }
            paragraph = Some(next);
        } else if let Some(current) = paragraph.as_mut() {
            if !trimmed.is_empty() {
                current.text = format!(
                    "{}{}{}",
                    current.text,
                    NEWLINE,
                    decode_smart_titler_text(trimmed)
                );
                current.text = current.text.trim().to_string();
                if current.text.chars().count() > 2000 {
                    errors += 100;
                    return (subtitle, errors);
                }
            }
        } else if !trimmed.is_empty() && !trimmed.starts_with('ý') {
            errors += 1;
        }
    }
    if let Some(last) = paragraph {
        subtitle.paragraphs.push(last);
    }
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn smart_titler_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::from(SMART_TITLER_HEADER);
    output.push_str("\n\n");
    for paragraph in &subtitle.paragraphs {
        let text = remove_font_tags(&paragraph.text);
        output.push_str(&format!(
            "{} {} 1 1 0\r\n{}\n",
            milliseconds_to_frames(paragraph.start_time.total_milliseconds()),
            milliseconds_to_frames(paragraph.end_time.total_milliseconds()),
            encode_smart_titler_text(&text)
        ));
    }
    output.trim().to_string()
}

impl SubtitleFormat for SmartTitler {
    fn extension(&self) -> &str {
        "tek"
    }

    fn name(&self) -> &str {
        "Smart Titler"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_smart_titler)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_smart_titler(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no Smart Titler cues found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(smart_titler_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// Ted20
// ---------------------------------------------------------------------------

/// TED Caption 2.0 (`.ted`) - C# `Ted20`.
///
/// A binary caption container read from the file itself: 14-byte time code
/// blocks from offset 244, then 64-byte text buffers marked `ff ff 01 01 01`.
/// Read-only; the C# writer returns `"Not supported!"`.
#[derive(Debug)]
pub struct Ted20;

/// The C# `IsMine` size window: at least 200 bytes, below 1,024,000.
const TED_MIN_LENGTH: u64 = 200;
const TED_MAX_LENGTH: u64 = 1_024_000;
/// The most bytes a direct load reads from an untrusted file.
const TED_MAX_READ: u64 = 16 * 1024 * 1024;
/// `CAPT.2.` - the header signature the C# `IsMine` compares.
const TED_SIGNATURE: [u8; 7] = [0x43, 0x41, 0x50, 0x54, 0x00, 0x32, 0x2E];
/// C# `Ted20.TextBufferSize`.
const TED_TEXT_BUFFER_SIZE: usize = 64;

/// The C# `TimeCode(h, m, s, FramesToMillisecondsMax999(frames))`.
fn ted_time(hours: u8, minutes: u8, seconds: u8, frames: u8) -> TimeCode {
    let milliseconds = frames_to_milliseconds_max_999_at(f64::from(frames), DEFAULT_FRAME_RATE);
    TimeCode::new(
        f64::from(hours) * 3_600_000.0
            + f64::from(minutes) * 60_000.0
            + f64::from(seconds) * 1_000.0
            + milliseconds,
    )
}

fn read_ted_time_code(buffer: &[u8], i: usize, number: i64) -> Option<Paragraph> {
    if i + 14 > buffer.len() {
        return None;
    }
    if i64::from(buffer[i]) + i64::from(buffer[i + 1]) * 256 != number {
        return None;
    }
    let start = ted_time(buffer[i + 6], buffer[i + 7], buffer[i + 8], buffer[i + 9]);
    let end = if buffer[i + 10] == 0xff
        && buffer[i + 11] == 0xff
        && buffer[i + 12] == 0xff
        && buffer[i + 13] == 0xff
    {
        TimeCode::new(0.0)
    } else {
        ted_time(
            buffer[i + 10],
            buffer[i + 11],
            buffer[i + 12],
            buffer[i + 13],
        )
    };
    Some(Paragraph::new(0, "", start, end))
}

fn read_ted_text(buffer: &[u8], i: usize) -> String {
    let mut output = String::new();
    let mut index = 21;
    while index < TED_TEXT_BUFFER_SIZE {
        let Some(&byte) = buffer.get(i + index) else {
            break;
        };
        if byte == 3 {
            break;
        }
        if byte == 0x0d
            && buffer.get(i + index + 1) == Some(&2)
            && buffer.get(i + index + 2) == Some(&1)
        {
            index += 3;
        } else if byte == 0x12 && buffer.get(i + index + 1) == Some(&0x29) {
            index += 2;
        } else if byte == 0 {
            index += 1;
        } else {
            // C# decodes one byte at a time as UTF-8: ASCII survives, every
            // byte above 0x7f becomes U+FFFD.
            output.push(if byte < 0x80 {
                char::from(byte)
            } else {
                '\u{FFFD}'
            });
            index += 1;
        }
    }
    output
}

fn parse_ted20(buffer: &[u8]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut errors = 0usize;
    let mut i = 244usize;
    let mut number = 1i64;
    let mut time_codes_done = false;
    while i + 15 < buffer.len() && !time_codes_done {
        match read_ted_time_code(buffer, i, number) {
            Some(paragraph) => subtitle.paragraphs.push(paragraph),
            None => time_codes_done = true,
        }
        i += 14;
        number += 1;
    }

    let mut texts = Vec::new();
    while i + TED_TEXT_BUFFER_SIZE < buffer.len() {
        if buffer[i] == 0xff
            && buffer[i + 1] == 0xff
            && buffer[i + 2] == 0x01
            && buffer[i + 3] == 0x01
            && buffer[i + 4] == 0x01
            && buffer[i + TED_TEXT_BUFFER_SIZE] == 0xff
        {
            texts.push(read_ted_text(buffer, i));
            i += TED_TEXT_BUFFER_SIZE;
        } else {
            i += 1;
        }
    }

    for index in 0..subtitle.paragraphs.len() {
        if index < texts.len() {
            subtitle.paragraphs[index].text = texts[index].clone();
        }
        let next = subtitle
            .paragraphs
            .get(index + 1)
            .map(|p| p.start_time.total_milliseconds());
        if subtitle.paragraphs[index].end_time.total_seconds() > 100.0 {
            errors += 1;
        }
        let end = subtitle.paragraphs[index].end_time.total_milliseconds();
        let start = subtitle.paragraphs[index].start_time.total_milliseconds();
        if end.abs() < 0.1 || end - start < 0.1 {
            if let Some(next_start) = next {
                subtitle.paragraphs[index].end_time = TimeCode::new(next_start - MIN_GAP);
            }
            let duration = subtitle.paragraphs[index].end_time.total_milliseconds() - start;
            if next.is_none() || duration > MAX_DISPLAY_MS {
                let optimal =
                    optimal_display_milliseconds(&subtitle.paragraphs[index].text, OPTIMAL_CPS);
                subtitle.paragraphs[index].end_time = TimeCode::new(start + optimal);
            }
        }
    }
    subtitle.remove_empty_lines();
    renumber(&mut subtitle);
    (subtitle, errors)
}

/// Read the first seven bytes of a file that passes the C# size window.
fn read_ted_header(file_name: &str) -> Option<[u8; 7]> {
    let metadata = fs::metadata(file_name).ok()?;
    if !metadata.is_file() || !(TED_MIN_LENGTH..TED_MAX_LENGTH).contains(&metadata.len()) {
        return None;
    }
    let mut file = fs::File::open(file_name).ok()?;
    let mut buffer = [0u8; 7];
    file.read_exact(&mut buffer).ok()?;
    Some(buffer)
}

impl SubtitleFormat for Ted20 {
    fn extension(&self) -> &str {
        "ted"
    }

    fn name(&self) -> &str {
        "TED Caption 2.0"
    }

    fn is_mine(&self, _lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty()
            || !file_name.to_ascii_lowercase().ends_with(".ted")
            || read_ted_header(file_name) != Some(TED_SIGNATURE)
        {
            return false;
        }
        let Ok(bytes) = read_capped(file_name, TED_MAX_LENGTH) else {
            return false;
        };
        let (subtitle, errors) = parse_ted20(&bytes);
        subtitle.paragraphs.len() > errors || errors > 25
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        let bytes = read_capped(file_name, TED_MAX_READ).map_err(|error| {
            FormatError::LoadFailed(format!("cannot read {file_name}: {error}"))
        })?;
        if !bytes.starts_with(&TED_SIGNATURE) {
            return Err(FormatError::LoadFailed(
                "not a TED Caption 2.0 file".to_string(),
            ));
        }
        let (parsed, _errors) = parse_ted20(&bytes);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed(
                "no TED Caption 2.0 captions found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "TED Caption 2.0 is read-only: the C# ToText returns \"Not supported!\"".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------------
// TSB4
// ---------------------------------------------------------------------------

/// TSB4 / SubtitleNext (`.sub`) - C# `TSB4`.
///
/// A binary container of `TITL ... TIME` blocks with `LINE` text chunks. The
/// code page comes from a `CPAG` block; italics are toggled by byte `0x7f`.
/// Read-only; the C# writer returns `"Not supported!"`.
#[derive(Debug)]
pub struct Tsb4;

/// Map a C# code page number to the `encoding_rs` label for it.
fn code_page_label(code_page: u16) -> Option<&'static str> {
    match code_page {
        874 => Some("windows-874"),
        932 => Some("shift_jis"),
        936 => Some("gbk"),
        949 => Some("euc-kr"),
        950 => Some("big5"),
        1250 => Some("windows-1250"),
        1251 => Some("windows-1251"),
        1252 => Some("windows-1252"),
        1253 => Some("windows-1253"),
        1254 => Some("windows-1254"),
        1255 => Some("windows-1255"),
        1256 => Some("windows-1256"),
        1257 => Some("windows-1257"),
        1258 => Some("windows-1258"),
        65001 => Some("utf-8"),
        _ => None,
    }
}

/// `Encoding.GetEncoding(code_page)`: code page 0 and unknown pages fall back
/// to UTF-8 instead of throwing.
fn decode_code_page(bytes: &[u8], code_page: u16) -> String {
    if let Some(label) = code_page_label(code_page)
        && let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes())
    {
        return encoding.decode(bytes).0.into_owned();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn fix_italics_and_binary_zero(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 5);
    let mut italic_on = false;
    for ch in text.chars() {
        match ch {
            '\u{007f}' => {
                output.push_str(if italic_on { "</i>" } else { "<i>" });
                italic_on = !italic_on;
            }
            '\r' | '\n' => {
                if italic_on {
                    output.push_str("</i>");
                    italic_on = false;
                }
                output.push(ch);
            }
            '\0' => output.push(' '),
            _ => output.push(ch),
        }
    }
    output.trim().to_string()
}

fn parse_tsb4(bytes: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    if bytes.len() < 100 || !bytes.starts_with(b"TSB4") {
        return paragraphs;
    }
    let mut code_page: u16 = 0;
    let mut space_mode = true;
    let mut i = 0usize;
    while i + 20 < bytes.len() {
        if bytes[i..].starts_with(b"CPAG\x04\x00\x00\x00") {
            code_page = u16::from_le_bytes([bytes[i + 8], bytes[i + 9]]);
            i += 12;
        }
        if i + 20 < bytes.len()
            && bytes[i..].starts_with(b"TITL")
            && bytes[i + 8..].starts_with(b"TIME")
        {
            if bytes[i + 5] != 32 {
                space_mode = false;
            }
            let mut end_of_text = usize::from(bytes[i + 4]);
            if !space_mode {
                end_of_text += usize::from(bytes[i + 5]) * 256;
            }
            let mut start = usize::from(bytes[i + 16]) + usize::from(bytes[i + 17]) * 256;
            if bytes[i + 18] != 32 || !space_mode {
                start += usize::from(bytes[i + 18]) * 65_536;
            }
            let mut end = usize::from(bytes[i + 20]) + usize::from(bytes[i + 21]) * 256;
            if bytes[i + 22] != 32 || !space_mode {
                end += usize::from(bytes[i + 22]) * 65_536;
            }

            let mut text_start = i;
            let limit = i + end_of_text + 4;
            while text_start <= limit
                && text_start + 4 <= bytes.len()
                && &bytes[text_start..text_start + 4] != b"LINE"
            {
                text_start += 1;
            }
            if text_start + 6 > bytes.len() {
                break;
            }
            let mut length = usize::from(bytes[text_start + 4]);
            if bytes[text_start + 5] != 32 || !space_mode {
                length += usize::from(bytes[text_start + 5]) * 256;
            }
            let text_start = text_start + 8;
            let text_bytes = if text_start + length > bytes.len() {
                if text_start < bytes.len() {
                    &bytes[text_start..]
                } else {
                    &[]
                }
            } else {
                &bytes[text_start..text_start + length]
            };
            let mut text = decode_code_page(text_bytes, code_page);
            text = fix_italics_and_binary_zero(&text);
            text = split_lines(&text).join(NEWLINE);
            text = text
                .replace(&format!(" {NEWLINE}"), NEWLINE)
                .trim()
                .to_string();
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(frames_to_milliseconds_at(start as f64, DEFAULT_FRAME_RATE)),
                TimeCode::new(frames_to_milliseconds_at(end as f64, DEFAULT_FRAME_RATE)),
            ));
            i += end_of_text + 5;
        }
        i += 1;
    }
    paragraphs
}

impl BinarySubtitleFormat for Tsb4 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "TSB4"
    }

    fn is_mine_bytes(&self, bytes: &[u8], _file_name: &str) -> bool {
        bytes.len() >= 100 && bytes.starts_with(b"TSB4") && !parse_tsb4(bytes).is_empty()
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = parse_tsb4(bytes);
        subtitle.header.clear();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no TSB4 captions found".to_string(),
            ));
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "TSB4 is read-only: the C# ToText returns \"Not supported!\"".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Titra
// ---------------------------------------------------------------------------

/// Titra (`.txt`) - C# `Titra`.
///
/// A French TITRA FILM header, then `* n :<TAB>start<TAB>end<TAB>NNc` lines
/// with the cue text on the following lines.
#[derive(Debug)]
pub struct Titra;

const TITRA_HEADER: &str = r"TVS - TITRA FILM

Titre VO :   L'heure d'été
Titre VST :
Création :   23/10/2009 - 16:31
Révision :   26/10/2009 - 17:48
Langue VO :  Français
Langue VST : Espagnol
Bobine :     e01

BEWARE : No more than 40 characters ON A LINE
ATTENTION : Pas plus de 40 caractères PAR LIGNE

";

/// One `dd:dd:dd:dd` clock at the cursor.
fn match_clock(bytes: &[u8], index: &mut usize) -> bool {
    is_two_ascii_digits(bytes, index)
        && expect_byte(bytes, index, b':')
        && is_two_ascii_digits(bytes, index)
        && expect_byte(bytes, index, b':')
        && is_two_ascii_digits(bytes, index)
        && expect_byte(bytes, index, b':')
        && is_two_ascii_digits(bytes, index)
}

/// `^\* \d+ :\t\d\d:\d\d:\d\d:\d\d\t\d\d:\d\d:\d\d:\d\d\t\d+c`.
fn is_titra_time_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    if !line.starts_with("* ") {
        return false;
    }
    let mut i = 2;
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start || !expect_byte(bytes, &mut i, b' ') || !expect_byte(bytes, &mut i, b':') {
        return false;
    }
    if !expect_byte(bytes, &mut i, b'\t') || !match_clock(bytes, &mut i) {
        return false;
    }
    if !expect_byte(bytes, &mut i, b'\t') || !match_clock(bytes, &mut i) {
        return false;
    }
    if !expect_byte(bytes, &mut i, b'\t') {
        return false;
    }
    let digits_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i > digits_start && expect_byte(bytes, &mut i, b'c') && i == bytes.len()
}

fn parse_titra(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut current: Option<usize> = None;
    let mut errors = 0usize;
    for line in lines {
        if is_titra_time_line(line) {
            let parts: Vec<&str> = line.split('\t').collect();
            let (Some(start), Some(end)) = (parts.get(1), parts.get(2)) else {
                errors += 10;
                continue;
            };
            let start_parts = split_colon_remove_empty(start);
            let end_parts = split_colon_remove_empty(end);
            if start_parts.len() == 4 && end_parts.len() == 4 {
                match (
                    decode_frames_four(&start_parts),
                    decode_frames_four(&end_parts),
                ) {
                    (Some(start_time), Some(end_time)) => {
                        subtitle
                            .paragraphs
                            .push(Paragraph::new(0, "", start_time, end_time));
                        current = Some(subtitle.paragraphs.len() - 1);
                    }
                    _ => errors += 10,
                }
            }
        } else if line.trim().is_empty() {
            // skip
        } else if let Some(index) = current {
            let paragraph = &mut subtitle.paragraphs[index];
            if paragraph.text.is_empty() {
                paragraph.text = line.clone();
            } else {
                paragraph.text = format!("{}{}{}", paragraph.text, NEWLINE, line);
            }
        } else if !subtitle.paragraphs.is_empty() {
            errors += 1;
        }
    }
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn titra_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::from(TITRA_HEADER);
    let mut index = 0;
    for paragraph in &subtitle.paragraphs {
        index += 1;
        let text = visible_text(&paragraph.text);
        let max_chars = (15.7
            * (paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds())
            / 1000.0)
            .round_ties_even() as i64;
        output.push_str(&format!(
            "* {index} :\t{}\t{}\t{max_chars}c\n{text}\n\n",
            encode_hhmmss_ff(&paragraph.start_time),
            encode_hhmmss_ff(&paragraph.end_time)
        ));
        if !text.contains('\n') {
            output.push('\n');
        }
    }
    output
}

impl SubtitleFormat for Titra {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Titra"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_titra)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_titra(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed("no Titra cues found".to_string()));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(titra_to_text(subtitle))
    }
}

// ---------------------------------------------------------------------------
// WinCaps32
// ---------------------------------------------------------------------------

/// Wincaps W32 (`.w32`) - C# `WinCaps32`.
///
/// A binary Wincaps caption file: `FCX` header, then 528-byte blocks starting
/// at offset 100. Each subtitle block is `10 00 01`, with `TAEMIT` time codes
/// and `OFf` UTF-16 text chunks. Read-only; the C# `ToText` throws
/// `NotImplementedException`.
#[derive(Debug)]
pub struct WinCaps32;

const WINCAPS_BLOCK_SIZE: usize = 528;
const WINCAPS_MIN_LENGTH: usize = 640;
const WINCAPS_MAX_LENGTH: usize = 1_024_000;

fn decode_wincaps_time(buffer: &[u8], index: usize) -> TimeCode {
    let frames = f64::from(buffer[index]);
    let seconds = i64::from(buffer[index + 1]);
    let minutes = i64::from(buffer[index + 2]);
    TimeCode::new(
        minutes as f64 * 60_000.0
            + seconds as f64 * 1_000.0
            + frames_to_milliseconds_max_999_at(frames, DEFAULT_FRAME_RATE),
    )
}

fn parse_wincaps32(bytes: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut i = 100usize;
    while i + WINCAPS_BLOCK_SIZE < bytes.len() {
        if bytes[i] == 0x10 && bytes[i + 1] == 0 && bytes[i + 2] == 1 {
            let mut paragraph = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
            let mut text = String::new();
            let mut index = i;
            let next_position = i + WINCAPS_BLOCK_SIZE;
            while index < next_position {
                if index + 2 < bytes.len()
                    && bytes[index] == 0x4f
                    && bytes[index + 1] == 0x46
                    && bytes[index + 2] == 0x66
                {
                    if index + 5 < bytes.len() {
                        let length = i64::from(bytes[index + 4]) - 2;
                        if length < 0 {
                            index += 1;
                            continue;
                        }
                        let start = index + 6;
                        let take = (length as usize).min(bytes.len().saturating_sub(start));
                        text.push_str(&decode_utf16_le(&bytes[start..start + take]));
                        text.push(' ');
                        index += length as usize + 4;
                        continue;
                    }
                } else if index + 5 < bytes.len() && &bytes[index..index + 6] == b"TAEMIT" {
                    if index + 16 < bytes.len() {
                        paragraph.start_time = decode_wincaps_time(bytes, index + 10);
                        paragraph.end_time = decode_wincaps_time(bytes, index + 14);
                    }
                    index += 15;
                    continue;
                }
                index += 1;
            }
            paragraph.text = text.trim_end().to_string();
            if !paragraph.text.is_empty() {
                paragraphs.push(paragraph);
            }
            i = next_position;
        } else {
            i += 1;
        }
    }
    paragraphs
}

impl BinarySubtitleFormat for WinCaps32 {
    fn extension(&self) -> &str {
        "w32"
    }

    fn name(&self) -> &str {
        "Wincaps W32"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        !file_name.is_empty()
            && file_name.to_ascii_lowercase().ends_with(".w32")
            && (WINCAPS_MIN_LENGTH..WINCAPS_MAX_LENGTH).contains(&bytes.len())
            && bytes.starts_with(b"FCX")
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = parse_wincaps32(bytes);
        subtitle.header.clear();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Wincaps W32 captions found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "Wincaps W32 is read-only: the C# ToText throws NotImplementedException".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------------
// ZeroG
// ---------------------------------------------------------------------------

/// Zero G (`.zeg`) - C# `ZeroG`.
///
/// `% Zero G 1.0` header plus `E 1 h:mm:ss.cc h:mm:ss.cc Default NTP text`
/// lines. `\n` inside the text is escaped as ` \n `.
#[derive(Debug)]
pub struct ZeroG;

/// Match `^E 1 \d:\d\d:\d\d.\d\d \d:\d\d:\d\d.\d\d Default NTP ` (the C#
/// pattern's `.` is any character) and report whether it matched.
fn is_zero_g_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let expect = |i: &mut usize, ch: char| {
        if chars.get(*i) == Some(&ch) {
            *i += 1;
            true
        } else {
            false
        }
    };
    let digits = |i: &mut usize, count: usize| {
        if *i + count > chars.len() || !chars[*i..*i + count].iter().all(|ch| ch.is_ascii_digit()) {
            return false;
        }
        *i += count;
        true
    };
    expect(&mut i, 'E')
        && expect(&mut i, ' ')
        && expect(&mut i, '1')
        && expect(&mut i, ' ')
        && digits(&mut i, 1)
        && expect(&mut i, ':')
        && digits(&mut i, 2)
        && expect(&mut i, ':')
        && digits(&mut i, 2)
        && i < chars.len()
        && {
            i += 1;
            true
        }
        && digits(&mut i, 2)
        && expect(&mut i, ' ')
        && digits(&mut i, 1)
        && expect(&mut i, ':')
        && digits(&mut i, 2)
        && expect(&mut i, ':')
        && digits(&mut i, 2)
        && i < chars.len()
        && {
            i += 1;
            true
        }
        && digits(&mut i, 2)
        && {
            let rest: String = chars[i..].iter().collect();
            rest.starts_with(" Default NTP ")
        }
}

fn encode_zero_g_time(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(tc);
    format!("{hours}:{minutes:02}:{seconds:02}.{:02}", milliseconds / 10)
}

/// C# `DecodeTimeCode`: split on `:` and `.`, four numeric fields, last * 10 ms.
fn decode_zero_g_time(time_part: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = time_part
        .split([':', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours = parse_int(parts[0])?;
    let minutes = parse_int(parts[1])?;
    let seconds = parse_int(parts[2])?;
    let milliseconds = parse_int(parts[3])? * 10;
    time_code_from_parts(hours, minutes, seconds, milliseconds as f64)
}

fn parse_zero_g(lines: &[String]) -> (Subtitle, usize) {
    let mut subtitle = Subtitle::empty();
    let mut errors = 0usize;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.chars().count() > 35 && is_zero_g_time_line(trimmed) {
            let chars: Vec<char> = trimmed.chars().collect();
            let start_part: String = chars[4..14]
                .iter()
                .collect::<String>()
                .trim_end()
                .to_string();
            let end_part: String = chars[15..25].iter().collect::<String>().trim().to_string();
            match (
                decode_zero_g_time(&start_part),
                decode_zero_g_time(&end_part),
            ) {
                (Some(start), Some(end)) => {
                    let text: String = chars[38.min(chars.len())..]
                        .iter()
                        .collect::<String>()
                        .replace(" \\n ", NEWLINE)
                        .replace("\\n", NEWLINE);
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text, start, end));
                }
                _ => errors += 1,
            }
        }
    }
    renumber(&mut subtitle);
    (subtitle, errors)
}

fn zero_g_to_text(subtitle: &Subtitle) -> String {
    let mut output = String::from("% Zero G 1.0\n\n");
    for paragraph in &subtitle.paragraphs {
        output.push_str(&format!(
            "E 1 {} {} Default NTP {}\n",
            encode_zero_g_time(&paragraph.start_time),
            encode_zero_g_time(&paragraph.end_time),
            paragraph.text.replace(NEWLINE, " \\n ")
        ));
    }
    output.trim().to_string()
}

impl SubtitleFormat for ZeroG {
    fn extension(&self) -> &str {
        "zeg"
    }

    fn name(&self) -> &str {
        "Zero G"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        load_based_detection(lines, parse_zero_g)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (parsed, _errors) = parse_zero_g(lines);
        let empty = parsed.paragraphs.is_empty();
        *subtitle = parsed;
        if empty {
            return Err(FormatError::LoadFailed("no Zero G cues found".to_string()));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(zero_g_to_text(subtitle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn cue(text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(0, text, TimeCode::new(start), TimeCode::new(end))
    }

    // -----------------------------------------------------------------------
    // Grid608
    // -----------------------------------------------------------------------

    #[test]
    fn grid608_round_trips_a_cue() {
        let mut subtitle = Subtitle::empty();
        subtitle
            .paragraphs
            .push(cue("Hello\nworld", 1000.0, 3000.0));
        let text = Grid608.to_text(&subtitle, String::new()).unwrap();
        assert!(text.starts_with("1\n00:00:01,000 --> 00:00:03,000\n"));
        assert!(Grid608.is_mine(&lines(&text), "a.g608"));

        let mut loaded = Subtitle::empty();
        Grid608
            .load_subtitle(&mut loaded, &lines(&text), "a.g608")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello\nworld");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn grid608_rejects_plain_subrip_and_reads_italics() {
        let srt = "1\n00:00:01,000 --> 00:00:03,000\nHello\n";
        assert!(!Grid608.is_mine(&lines(srt), "a.srt"));

        let mut row = String::from("Hi");
        row.push_str(&" ".repeat(30));
        row.push_str(&"9".repeat(32));
        row.push_str(&"I".repeat(32));
        let input = format!("1\n00:00:01,000 --> 00:00:03,000\n{row}\n");
        let mut loaded = Subtitle::empty();
        Grid608
            .load_subtitle(&mut loaded, &lines(&input), "a.g608")
            .unwrap();
        assert_eq!(loaded.paragraphs[0].text, "<i>Hi</i>");
    }

    // -----------------------------------------------------------------------
    // InqScribe
    // -----------------------------------------------------------------------

    #[test]
    fn inq_scribe_round_trips_at_the_declared_rate() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1000.0, 2000.0));
        subtitle.paragraphs.push(cue("World", 3000.0, 4000.0));
        let text = InqScribe.to_text(&subtitle, String::new()).unwrap();
        assert!(text.contains("timecode.fps=30"));
        assert!(InqScribe.is_mine(&lines(&text), "a.inqscr"));

        let mut loaded = Subtitle::empty();
        InqScribe
            .load_subtitle(&mut loaded, &lines(&text), "a.inqscr")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(loaded.paragraphs[1].text, "World");
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 4000.0);
    }

    #[test]
    fn inq_scribe_rejects_unrelated_text_and_stops_after_ten_lines() {
        assert!(!InqScribe.is_mine(&lines("some random text"), "a.txt"));
        let mut late = String::new();
        for _ in 0..12 {
            late.push_str("filler\n");
        }
        late.push_str("text=[00:00:01.00]\\rHi\\r\n");
        assert!(!InqScribe.is_mine(&lines(&late), "a.inqscr"));
    }

    // -----------------------------------------------------------------------
    // NVivoTranscript
    // -----------------------------------------------------------------------

    #[test]
    fn n_vivo_round_trips_and_keeps_the_actor() {
        let mut subtitle = Subtitle::empty();
        let mut paragraph = cue("Hello there", 65_000.0, 66_000.0);
        paragraph.actor = "SPEAKER1:".to_string();
        subtitle.paragraphs.push(paragraph);
        let text = NVivoTranscript.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(text, "01:05\tSPEAKER1:\tHello there");
        assert!(NVivoTranscript.is_mine(&lines(&text), "a.txt"));

        let mut loaded = Subtitle::empty();
        NVivoTranscript
            .load_subtitle(&mut loaded, &lines(&text), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs[0].text, "Hello there");
        assert_eq!(loaded.paragraphs[0].actor, "SPEAKER1:");
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            65_000.0
        );
    }

    #[test]
    fn n_vivo_accepts_the_hour_clock_and_rejects_plain_text() {
        let input = "00:01:02\tUNKNOWN1:\tHi\n";
        let mut loaded = Subtitle::empty();
        NVivoTranscript
            .load_subtitle(&mut loaded, &lines(input), "a.txt")
            .unwrap();
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            62_000.0
        );
        assert!(!NVivoTranscript.is_mine(&lines("just some text\n"), "a.txt"));
    }

    // -----------------------------------------------------------------------
    // OtterAi
    // -----------------------------------------------------------------------

    #[test]
    fn otter_ai_round_trips_and_requires_the_signature() {
        let mut subtitle = Subtitle::empty();
        let mut paragraph = cue("Hello", 1000.0, 2000.0);
        paragraph.actor = "Speaker".to_string();
        subtitle.paragraphs.push(paragraph);
        let text = OtterAi.to_text(&subtitle, String::new()).unwrap();
        assert!(text.ends_with("Transcribed by https://otter.ai\n"));
        assert!(OtterAi.is_mine(&lines(&text), "a.txt"));

        let mut loaded = Subtitle::empty();
        OtterAi
            .load_subtitle(&mut loaded, &lines(&text), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].actor, "Speaker");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);

        assert!(!OtterAi.is_mine(&lines("Speaker  0:01\nHello\n"), "a.txt"));
    }

    #[test]
    fn otter_ai_encodes_short_and_hour_times() {
        assert_eq!(encode_otter_time(&TimeCode::new(5000.0)), "0:05");
        assert_eq!(encode_otter_time(&TimeCode::new(65_000.0)), "1:05");
        assert_eq!(encode_otter_time(&TimeCode::new(3_665_000.0)), "1:01:05");
        assert_eq!(encode_otter_time(&TimeCode::new(-5000.0)), "-0:05");
    }

    // -----------------------------------------------------------------------
    // PE2
    // -----------------------------------------------------------------------

    #[test]
    fn pe2_round_trips_and_requires_its_marker() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1000.0, 3000.0));
        let text = Pe2.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(text, "#PE2 Format file\n00:00:01:00 Hello\n00:00:03:00");
        assert!(Pe2.is_mine(&lines(&text), "a.txt"));
        assert!(!Pe2.is_mine(&lines("00:00:01:00 Hello\n00:00:03:00"), "a.txt"));

        let mut loaded = Subtitle::empty();
        Pe2.load_subtitle(&mut loaded, &lines(&text), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn pe2_keeps_a_trailing_cue_without_an_end_line() {
        let input = "#PE2 Format file\n00:00:01:00 Hello\n";
        let mut loaded = Subtitle::empty();
        Pe2.load_subtitle(&mut loaded, &lines(input), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn pe2_joins_multiline_text_with_double_slash() {
        let input = "#PE2 Format file\n00:00:01:00 Hello//world\n00:00:03:00\n";
        let mut loaded = Subtitle::empty();
        Pe2.load_subtitle(&mut loaded, &lines(input), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs[0].text, "Hello\nworld");
    }

    // -----------------------------------------------------------------------
    // SmartTitler
    // -----------------------------------------------------------------------

    #[test]
    fn smart_titler_round_trips_through_its_character_table() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Ljubav", 1001.0, 2002.0));
        let text = SmartTitler.to_text(&subtitle, String::new()).unwrap();
        assert!(text.contains("24 48 1 1 0"));
        assert!(text.contains("Qubav"));
        assert!(SmartTitler.is_mine(&lines(&text), "a.tek"));

        let mut loaded = Subtitle::empty();
        SmartTitler
            .load_subtitle(&mut loaded, &lines(&text), "a.tek")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Ljubav");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1001.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2002.0);
    }

    #[test]
    fn smart_titler_ignores_its_header_and_rejects_it_alone() {
        let header = SMART_TITLER_HEADER;
        assert!(!SmartTitler.is_mine(&lines(header), "a.tek"));
        let mut loaded = Subtitle::empty();
        assert!(
            SmartTitler
                .load_subtitle(&mut loaded, &lines(header), "a.tek")
                .is_err()
        );
    }

    // -----------------------------------------------------------------------
    // Ted20
    // -----------------------------------------------------------------------

    /// A minimal synthetic TED Caption 2.0 file: one cue 1s-3s with the text
    /// "Hello".
    fn ted_bytes() -> Vec<u8> {
        let mut bytes = vec![0u8; 400];
        bytes[..7].copy_from_slice(b"CAPT\x002.");
        // First 14-byte time block at 244: number 1, start 00:00:01:00,
        // end 00:00:03:00.
        bytes[244] = 1;
        bytes[245] = 0;
        bytes[250] = 0;
        bytes[251] = 0;
        bytes[252] = 1;
        bytes[253] = 0;
        bytes[254] = 0;
        bytes[255] = 0;
        bytes[256] = 3;
        bytes[257] = 0;
        // The C# loop advances past the failed block (i = 258 + 14 = 272),
        // so the text buffer starts there: marker, "Hello" at +21, a
        // terminator, and the closing marker at +64.
        bytes[272..277].copy_from_slice(&[0xff, 0xff, 0x01, 0x01, 0x01]);
        bytes[293..298].copy_from_slice(b"Hello");
        bytes[298] = 3;
        bytes[336] = 0xff;
        bytes
    }

    #[test]
    fn ted20_reads_a_synthetic_file_and_refuses_to_write() {
        let bytes = ted_bytes();
        let path = std::env::temp_dir().join(format!("ted20-{}.ted", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let file_name = path.to_str().unwrap().to_string();
        let decoded = text::decode_lines(&bytes).0;

        assert!(Ted20.is_mine(&decoded, &file_name));
        let mut loaded = Subtitle::empty();
        Ted20
            .load_subtitle(&mut loaded, &decoded, &file_name)
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert!(Ted20.to_text(&loaded, String::new()).is_err());

        assert!(!Ted20.is_mine(&decoded, "a.srt"));
        std::fs::remove_file(&path).ok();
    }

    // -----------------------------------------------------------------------
    // TSB4
    // -----------------------------------------------------------------------

    fn tsb4_bytes() -> Vec<u8> {
        let mut bytes = vec![0u8; 120];
        bytes[..4].copy_from_slice(b"TSB4");
        bytes[4..8].copy_from_slice(b"TITL");
        bytes[8] = 26; // end of text
        bytes[9] = 32;
        bytes[12..16].copy_from_slice(b"TIME");
        bytes[20] = 30; // start frames
        bytes[21] = 0;
        bytes[22] = 32;
        bytes[24] = 60; // end frames
        bytes[25] = 0;
        bytes[26] = 32;
        bytes[30..34].copy_from_slice(b"LINE");
        bytes[34] = 5; // text length
        bytes[35] = 32;
        bytes[38..43].copy_from_slice(b"Hello");
        bytes
    }

    #[test]
    fn tsb4_reads_a_synthetic_buffer_and_refuses_to_write() {
        let bytes = tsb4_bytes();
        assert!(Tsb4.is_mine_bytes(&bytes, "a.sub"));
        let mut loaded = Subtitle::empty();
        Tsb4.load_subtitle_bytes(&mut loaded, &bytes, "a.sub")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1251.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2502.0);
        assert!(Tsb4.to_bytes(&loaded).is_err());
    }

    #[test]
    fn tsb4_rejects_garbage_and_toggles_italics() {
        assert!(!Tsb4.is_mine_bytes(b"not a subtitle", "a.sub"));
        assert!(!Tsb4.is_mine_bytes(&vec![0u8; 200], "a.sub"));

        let mut bytes = tsb4_bytes();
        bytes[34] = 6;
        bytes[38] = 0x7f;
        bytes[39..44].copy_from_slice(b"Hello");
        let mut loaded = Subtitle::empty();
        Tsb4.load_subtitle_bytes(&mut loaded, &bytes, "a.sub")
            .unwrap();
        // The C# fix-up only closes italics on a line break, so an unterminated
        // italic run keeps its open tag.
        assert_eq!(loaded.paragraphs[0].text, "<i>Hello");
    }

    // -----------------------------------------------------------------------
    // Titra
    // -----------------------------------------------------------------------

    #[test]
    fn titra_round_trips_with_its_header() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(cue("Hello", 1000.0, 3000.0));
        subtitle.paragraphs.push(cue("World", 4000.0, 6000.0));
        let text = Titra.to_text(&subtitle, String::new()).unwrap();
        assert!(text.starts_with("TVS - TITRA FILM\n"));
        assert!(text.contains("* 1 :\t00:00:01:00\t00:00:03:00\t"));
        assert!(Titra.is_mine(&lines(&text), "a.txt"));

        let mut loaded = Subtitle::empty();
        Titra
            .load_subtitle(&mut loaded, &lines(&text), "a.txt")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(loaded.paragraphs[1].text, "World");
    }

    #[test]
    fn titra_rejects_a_header_only_document() {
        assert!(!Titra.is_mine(&lines(TITRA_HEADER), "a.txt"));
    }

    // -----------------------------------------------------------------------
    // WinCaps32
    // -----------------------------------------------------------------------

    fn wincaps_bytes() -> Vec<u8> {
        let mut bytes = vec![0u8; 640];
        bytes[..3].copy_from_slice(b"FCX");
        bytes[100] = 0x10;
        bytes[101] = 0;
        bytes[102] = 1;
        bytes[110..116].copy_from_slice(b"TAEMIT");
        // Start 00:00:01:00, end 00:00:02:00 (frames, seconds, minutes).
        bytes[120] = 0;
        bytes[121] = 1;
        bytes[122] = 0;
        bytes[124] = 0;
        bytes[125] = 2;
        bytes[126] = 0;
        bytes[140..143].copy_from_slice(b"OFf");
        bytes[144] = 6; // text length 4
        bytes[146] = b'H';
        bytes[147] = 0;
        bytes[148] = b'i';
        bytes[149] = 0;
        bytes
    }

    #[test]
    fn wincaps32_reads_a_synthetic_buffer_and_refuses_to_write() {
        let bytes = wincaps_bytes();
        assert!(WinCaps32.is_mine_bytes(&bytes, "a.w32"));
        assert!(!WinCaps32.is_mine_bytes(&bytes, "a.txt"));
        let mut loaded = Subtitle::empty();
        WinCaps32
            .load_subtitle_bytes(&mut loaded, &bytes, "a.w32")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Hi");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert!(WinCaps32.to_bytes(&loaded).is_err());
    }

    // -----------------------------------------------------------------------
    // ZeroG
    // -----------------------------------------------------------------------

    #[test]
    fn zero_g_round_trips_including_line_breaks() {
        let mut subtitle = Subtitle::empty();
        subtitle
            .paragraphs
            .push(cue("Hello\nworld", 1000.0, 3000.0));
        let text = ZeroG.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            text,
            "% Zero G 1.0\n\nE 1 0:00:01.00 0:00:03.00 Default NTP Hello \\n world"
        );
        assert!(ZeroG.is_mine(&lines(&text), "a.zeg"));

        let mut loaded = Subtitle::empty();
        ZeroG
            .load_subtitle(&mut loaded, &lines(&text), "a.zeg")
            .unwrap();
        assert_eq!(loaded.paragraphs[0].text, "Hello\nworld");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn the_registry_detects_my_formats_before_their_shared_extension_rivals() {
        // Grid 608 is SubRip-shaped, and PE2's `hh:mm:ss:ff text` lines are
        // TMPlayer-shaped: both readers must be registered before those.
        let grid = format!(
            "1\n00:00:01,000 --> 00:00:03,000\n{:<32}{}{}\n",
            "Hi",
            "9".repeat(32),
            "R".repeat(32)
        );
        let detected = crate::FormatRegistry::detect_best(&lines(&grid), "a.g608")
            .expect("a format claims it");
        assert_eq!(detected.name(), "Grid 608");

        let pe2 = "#PE2 Format file\n00:00:01:00 Hello\n00:00:03:00\n";
        let detected =
            crate::FormatRegistry::detect_best(&lines(pe2), "a.txt").expect("a format claims it");
        assert_eq!(detected.name(), "PE2");
    }

    #[test]
    fn zero_g_counts_a_malformed_clock_as_an_error() {
        let input = "E 1 0:00:01x00 0:00:03.00 Default NTP some text here\n";
        assert!(!ZeroG.is_mine(&lines(input), "a.zeg"));
    }
}
