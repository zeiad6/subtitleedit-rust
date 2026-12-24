//! ARIB B-36 caption storage format (`.1HD`, `.2hd`, `.1sd`, `.2sd`), ported
//! from C# `AribB36.cs`.
//!
//! References:
//! - `src/libse/SubtitleFormats/AribB36.cs` — `ProgramManagement`,
//!   `PageManagement`, `CaptionTextPageManagement`, `CaptionText`,
//!   `AribText`, the block walker and the empty `Save`.
//! - `src/libse/SubtitleFormats/AribB24Decoder.cs` — the ARIB STD-B24 decoder
//!   for every `a`-tag run, ported in [`crate::arib_b24`].
//! - `Utilities.GetOptimalDisplayMilliseconds` (default 15.0 characters per
//!   second, 1000–8000 ms display bounds) and
//!   `SubtitleFormat.FramesToMillisecondsMax999` at the crate default frame
//!   rate.
//!
//! C# `AribB36` extends the text `SubtitleFormat` but reads the whole file
//! itself inside `LoadSubtitle` (the `lines` argument is ignored). This port
//! keeps that shape: [`AribB36`] implements [`SubtitleFormat`], `is_mine` and
//! `load_subtitle` read `file_name`, and `to_text` returns `SerializeFailed`
//! because the C# `ToText` throws `NotImplementedException` (writing is the
//! separate binary `Save`, which C# leaves empty).
//!
//! # Documented divergences from C#
//!
//! - Frame-unit timestamps and the optimal-display repair use the C# general
//!   settings defaults (23.976 fps, 15.0 CPS, 1000 ms minimum and 8000 ms
//!   maximum display, 24 ms minimum gap between lines); the crate has no
//!   settings object.
//! - Cue lines are joined with `"\n"` instead of `Environment.NewLine` (on the
//!   Linux reference the two are the same).
//! - The C# loader clears the subtitle, returns silently when the 8-byte
//!   label is not `DCAPTION`/`BCAPTION`/`MCAPTION`, and tracks a per-cue
//!   error count that the base `IsMine` compares against the cue count. This
//!   port keeps the count for detection (`paragraphs > errors`) but returns
//!   `FormatError::LoadFailed` when no cue is produced (bad label, truncated
//!   file or all cues malformed) so a caller can tell garbage from an empty
//!   document.
//! - The C# `ProgramManagement` block at offset `256 + 4` is constructed and
//!   never read; this port skips it.
//! - Buffer accesses the C# code leaves outside its per-cue `try` block (page
//!   management fields, the `0x3a`/`0x4a` markers) are bounds-checked here: a
//!   truncated structural block ends the walk instead of throwing out of
//!   `LoadSubtitle`. The C# `RoundUp(blockstart + length, 256)` would loop
//!   forever when a block declares length zero; this port advances one
//!   256-byte block in that case.
//! - Reads are capped at 16 MiB and a read past the cap is a `LoadFailed`.
//!   (`IsMine` already rejects files of 1024000 bytes or more.)
//! - The C# `AribText` regex `\d+;\d+ a` cannot match non-ASCII digits
//!   there because `code` is built with `Encoding.ASCII.GetString` (bytes
//!   above 0x7f become `?`); the port's hand scanner matches the same ASCII
//!   pattern leftmost.

use std::fs;
use std::io::Read;
use std::path::Path;

use core::{Paragraph, Subtitle, TimeCode};

use crate::arib_b24::arib_to_string;
use crate::line_format_helpers::renumber;
use crate::text::{NEWLINE, frames_to_milliseconds_max_999, optimal_display_milliseconds};
use crate::{FormatError, SubtitleFormat};

/// The C# `Extension` without its leading dot (trait convention).
const EXTENSION: &str = "1HD";
/// The C# `AlternateExtensions`, kept with the leading dot for `.NET`
/// `Path.GetExtension` comparisons.
const ALTERNATE_EXTENSIONS: [&str; 3] = [".2hd", ".1sd", ".2sd"];
/// The C# `Name`.
const NAME: &str = "ARIB";
/// First 256 bytes block is just the id, two next blocks hold the program
/// management information, then comes the list of page management blocks.
const START_POSITION: usize = 256 * 3;
/// Page blocks are aligned on 256-byte boundaries.
const BLOCK_SIZE: usize = 256;
/// C# `IsMine` file length window: not too small or too big.
const MIN_FILE_LENGTH: u64 = 3000;
const MAX_FILE_LENGTH: u64 = 1_024_000;
/// Safety cap for a direct `LoadSubtitle` read (the C# reader is uncapped).
const MAX_READ_BYTES: u64 = 16 * 1024 * 1024;
/// Bytes the C# `PageManagement` constructor reads (`index + 117 + 1`).
const PAGE_MANAGEMENT_LENGTH: usize = 118;
/// Bytes the C# `CaptionTextPageManagement` constructor reads
/// (`index + 18 + 1`).
const CAPTION_TEXT_PAGE_MANAGEMENT_LENGTH: usize = 19;
/// The C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MINIMUM_MILLISECONDS_BETWEEN_LINES: f64 = 24.0;
/// The C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CHARACTERS_PER_SECOND: f64 = 15.0;
/// C# `Math.Abs(...) < 0.001` zero-end check.
const ZERO_EPSILON: f64 = 0.001;
const PAGE_MANAGEMENT_MARKER: u8 = 0x2a;
const CAPTION_TEXT_PAGE_MANAGEMENT_MARKER: u8 = 0x3a;
const CAPTION_TEXT_MARKER: u8 = 0x4a;
const SEPARATOR: u8 = 0x9b;
const UNKNOWN_CHAR: char = '?';

/// ARIB B-36 reader (`.1HD`, `.2hd`, `.1sd`, `.2sd`).
#[derive(Debug)]
pub struct AribB36;

/// Decode bytes as C# `Encoding.ASCII` does: values >= 0x80 become `?`.
fn ascii_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| {
            if byte < 0x80 {
                byte as char
            } else {
                UNKNOWN_CHAR
            }
        })
        .collect()
}

/// Read a big-endian 16-bit length, when both bytes lie inside `buffer`.
fn read_u16_be(buffer: &[u8], position: usize) -> Option<usize> {
    let bytes = buffer.get(position..position.checked_add(2)?)?;
    Some(((bytes[0] as usize) << 8) | bytes[1] as usize)
}

/// Read a big-endian 24-bit length.
fn read_u24_be(bytes: &[u8]) -> usize {
    ((bytes[0] as usize) << 16) | ((bytes[1] as usize) << 8) | bytes[2] as usize
}

/// `int.TryParse`/`int.Parse` with the default `NumberStyles.Integer`:
/// leading and trailing white space and an optional leading sign.
fn parse_csharp_int(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok()
}

/// `double.TryParse(text, NumberStyles.Float | NumberStyles.AllowThousands,
/// CultureInfo.InvariantCulture, out value)`.
///
/// Float allows white space, a leading sign, a decimal point and an
/// exponent; AllowThousands additionally allows `,` between digits. The
/// invariant culture means `.` decimal and `,` group separator.
fn try_parse_invariant_float(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.is_ascii() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut cleaned = String::with_capacity(bytes.len());
    let mut seen_decimal_or_exponent = false;
    for (position, &byte) in bytes.iter().enumerate() {
        match byte {
            b',' => {
                let between_digits = position > 0
                    && position + 1 < bytes.len()
                    && bytes[position - 1].is_ascii_digit()
                    && bytes[position + 1].is_ascii_digit();
                if seen_decimal_or_exponent || !between_digits {
                    return None;
                }
            }
            b'.' | b'e' | b'E' => {
                seen_decimal_or_exponent = true;
                cleaned.push(byte as char);
            }
            _ => cleaned.push(byte as char),
        }
    }
    cleaned.parse::<f64>().ok()
}

/// Leftmost match of the C# regex `\d+;\d+ a` (ASCII digits only, because
/// `code` comes from `Encoding.ASCII.GetString`). Returns
/// `(match start, match length)`.
fn find_atag(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut cursor = start;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b';') {
            continue;
        }
        cursor += 1;
        let second_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor > second_start
            && bytes.get(cursor) == Some(&b' ')
            && bytes.get(cursor + 1) == Some(&b'a')
        {
            return Some((start, cursor + 2 - start));
        }
    }
    None
}

/// Parse a C# `SKPoint` built from two semicolon-separated integers
/// (`arr.Length == 2 && int.TryParse(...)`).
fn parse_point(text: &str) -> Option<(i32, i32)> {
    let mut parts = text.split(';');
    let x = parse_csharp_int(parts.next()?)?;
    let y = parse_csharp_int(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((x, y))
}

/// One `AribTextATag` entry: the `x;y a` location and the decoded text.
#[derive(Debug, Default)]
#[allow(dead_code)] // `location` is parsed for fidelity; cue building reads `text`
struct AribTextATag {
    location: (i32, i32),
    text: String,
}

/// The parsed `AribText` code groups. Only `texts` feeds cue text; the
/// layout metadata below is parsed exactly as C# does and kept for tests.
#[derive(Debug, Default)]
#[allow(dead_code)]
struct AribText {
    duration_in_seconds: f64,
    area_size: (i32, i32),
    area_location: (i32, i32),
    font_width_and_height: (i32, i32),
    character_spacing: i32,
    line_spacing: i32,
    texts: Vec<AribTextATag>,
}

/// Process one `0x9b`/length-terminated `AribText` code group.
fn handle_arib_code(
    arib_text: &mut AribText,
    buffer: &[u8],
    code: &str,
    start_buffer: usize,
    end_pos: usize,
) {
    if let Some((match_start, match_len)) = find_atag(code) {
        let value = &code[match_start..match_start + match_len];
        let trimmed = value.trim_end_matches('a').trim_end();
        let mut parts = trimmed.split(';');
        let (Some(x_text), Some(y_text), None) = (parts.next(), parts.next(), parts.next()) else {
            return;
        };
        let (Some(x), Some(y)) = (parse_csharp_int(x_text), parse_csharp_int(y_text)) else {
            return;
        };
        // C# computes start = startBuffer + match.Length and does not add
        // match.Index; mirror that exactly.
        let start = start_buffer + match_len;
        let text = match end_pos.checked_sub(start) {
            Some(length) => arib_to_string(buffer, start, length),
            None => String::new(),
        };
        arib_text.texts.push(AribTextATag {
            location: (x, y),
            text,
        });
    } else if code.ends_with(" S")
        && let Some(duration) = try_parse_invariant_float(code.trim_end_matches('S'))
    {
        arib_text.duration_in_seconds = duration;
    } else if code.ends_with(" V")
        && let Some(point) = parse_point(code.trim_end_matches('V').trim_end())
    {
        arib_text.area_size = point;
    } else if code.ends_with(" _")
        && let Some(point) = parse_point(code.trim_end_matches('_').trim_end())
    {
        arib_text.area_location = point;
    } else if code.ends_with(" W")
        && let Some(point) = parse_point(code.trim_end_matches('W').trim_end())
    {
        arib_text.font_width_and_height = point;
    } else if code.ends_with(" X")
        && let Some(spacing) = parse_csharp_int(code.trim_end_matches('X').trim_end())
    {
        arib_text.character_spacing = spacing;
    } else if code.ends_with(" Y")
        && let Some(spacing) = parse_csharp_int(code.trim_end_matches('Y').trim_end())
    {
        arib_text.line_spacing = spacing;
    }
}

/// Port of the C# `AribText` constructor. The C# loop reads `index + length`
/// inclusive, so the byte after the unit payload must exist as well; a
/// missing byte makes the constructor throw, which the caller counts as a
/// cue error (`None` here).
fn parse_arib_text(
    buffer: &[u8],
    index: usize,
    _language_code: &str,
    length: usize,
) -> Option<AribText> {
    if index.checked_add(length)? >= buffer.len() {
        return None;
    }
    let mut arib_text = AribText::default();
    let mut code = String::new();
    let mut start_buffer = index;
    let mut offset = 0usize;
    loop {
        let byte = buffer[index + offset];
        if byte == SEPARATOR || offset == length {
            handle_arib_code(&mut arib_text, buffer, &code, start_buffer, index + offset);
            code.clear();
            start_buffer = index + offset + 1;
        } else {
            code.push(if byte < 0x80 {
                byte as char
            } else {
                UNKNOWN_CHAR
            });
        }
        if offset == length {
            break;
        }
        offset += 1;
    }
    Some(arib_text)
}

/// The kept `CaptionText` units. C# also reads the data group header fields
/// (`DataGroupId`, `DataGroupVersion`, the link numbers, `DataGroupSize`,
/// `DataUnitLoopLength`); `LoadSubtitle` only iterates the units.
struct CaptionText {
    units: Vec<AribText>,
}

/// Port of the C# `CaptionText` constructor: header at `index`, a 24-bit
/// data unit loop length at offsets 12..15, then data units of
/// `separator`, `parameter`, 24-bit size and `AribText` payload.
fn parse_caption_text(buffer: &[u8], index: usize, language_code: &str) -> Option<CaptionText> {
    let header_end = index.checked_add(15)?;
    let header = buffer.get(index..header_end)?;
    let loop_length = read_u24_be(&header[12..15]);
    let end = header_end.checked_add(loop_length)?;
    let mut unit_index = header_end;
    let mut units = Vec::new();
    while unit_index < end {
        let unit_header_end = unit_index.checked_add(5)?;
        let unit_header = buffer.get(unit_index..unit_header_end)?;
        let separator = unit_header[0];
        let parameter = unit_header[1];
        let size = read_u24_be(&unit_header[2..5]);
        unit_index = unit_header_end;
        let arib_text = parse_arib_text(buffer, unit_index, language_code, size)?;
        unit_index = unit_index.checked_add(size)?;
        // 0x20 = text, 0x35 = bitmap data; only non-empty text units are kept.
        if separator == 0x1f && parameter == 0x20 && !arib_text.texts.is_empty() {
            units.push(arib_text);
        }
    }
    Some(CaptionText { units })
}

/// The C# `PageManagement` fields the loader uses. C# also reads the page
/// number, material type, display area, memo and the rest of the 118-byte
/// structure; none of those fields are read by `LoadSubtitle`.
struct PageManagement {
    specified_timing_unit: String,
    transmission_timing: String,
    erase_timing: String,
}

impl PageManagement {
    /// Requires the full C# constructor span (`index .. index + 118`).
    fn parse(buffer: &[u8], index: usize) -> Option<Self> {
        let block = buffer.get(index..index.checked_add(PAGE_MANAGEMENT_LENGTH)?)?;
        Some(Self {
            specified_timing_unit: ascii_string(&block[9..10]),
            transmission_timing: ascii_string(&block[10..19]),
            erase_timing: ascii_string(&block[19..28]),
        })
    }

    fn start_time(&self) -> Option<TimeCode> {
        get_time(&self.transmission_timing, &self.specified_timing_unit)
    }

    fn end_time(&self) -> Option<TimeCode> {
        let trimmed = self.erase_timing.trim();
        if trimmed == "F" || trimmed == "0" || trimmed.is_empty() {
            return Some(TimeCode::new(0.0));
        }
        get_time(&self.erase_timing, &self.specified_timing_unit)
    }
}

/// The C# `PageManagement.GetTime`: only a 9-character string is parsed;
/// `"T"` reads milliseconds from characters 6..9, anything else reads frames
/// from characters 6..8 (`FramesToMillisecondsMax999`). `int.Parse`
/// failures return `None` (C# throws inside its per-cue `try` block).
fn get_time(text: &str, timing_unit: &str) -> Option<TimeCode> {
    if text.len() != 9 {
        return Some(TimeCode::new(0.0));
    }
    let hours = parse_csharp_int(text.get(0..2)?)?;
    let minutes = parse_csharp_int(text.get(2..4)?)?;
    let seconds = parse_csharp_int(text.get(4..6)?)?;
    let whole = hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0;
    if timing_unit == "T" {
        let milliseconds = parse_csharp_int(text.get(6..9)?)?;
        Some(TimeCode::new(whole + milliseconds as f64))
    } else {
        let frames = parse_csharp_int(text.get(6..8)?)?;
        Some(TimeCode::new(
            whole + frames_to_milliseconds_max_999(frames as f64),
        ))
    }
}

/// The ISO 639 language code of `CaptionTextPageManagement` (bytes 14..17 of
/// the 19-byte structure). C# carries it into `CaptionText` and `AribText`
/// where it is never read, but the constructor still reads all 19 bytes.
fn parse_caption_text_iso639(buffer: &[u8], index: usize) -> Option<String> {
    let block = buffer.get(index..index.checked_add(CAPTION_TEXT_PAGE_MANAGEMENT_LENGTH)?)?;
    Some(ascii_string(&block[14..17]))
}

/// What one page block contributes, mirroring the C# control flow: no
/// caption, a caption that failed inside the `try` block, or a cue.
enum BlockCue {
    None,
    Failed,
    Paragraph(Box<Paragraph>),
}

/// The body of the C# `try` around `CaptionText` and the paragraph times.
fn parse_caption_try(
    buffer: &[u8],
    index: usize,
    language_code: &str,
    page_management: &PageManagement,
) -> BlockCue {
    let Some(caption_text) = parse_caption_text(buffer, index, language_code) else {
        return BlockCue::Failed;
    };
    let Some(start_time) = page_management.start_time() else {
        return BlockCue::Failed;
    };
    let Some(end_time) = page_management.end_time() else {
        return BlockCue::Failed;
    };
    let mut text = String::new();
    for unit in &caption_text.units {
        for tag in &unit.texts {
            text = format!("{text}{NEWLINE}{}", tag.text).trim().to_string();
        }
    }
    BlockCue::Paragraph(Box::new(Paragraph::new(0, text, start_time, end_time)))
}

/// C# `RoundUp(int number, int multiple)`.
fn round_up(number: usize, multiple: usize) -> usize {
    if multiple == 0 {
        return number;
    }
    let remainder = number % multiple;
    if remainder == 0 {
        number
    } else {
        number + multiple - remainder
    }
}

/// `RoundUp(blockstart + length, 256)`, guarded against the C# zero-length
/// block that would round to `blockstart` and loop forever.
fn next_block_index(blockstart: usize, length: usize) -> usize {
    let rounded = round_up(blockstart.saturating_add(length), BLOCK_SIZE);
    if rounded <= blockstart {
        blockstart + BLOCK_SIZE
    } else {
        rounded
    }
}

/// Walk one `0x2a` page block starting at `blockstart`.
///
/// `None` means the C# code would have thrown outside its per-cue `try`
/// block (a structural field lies past the buffer); the walker stops there.
fn parse_caption_block(buffer: &[u8], blockstart: usize) -> Option<(usize, BlockCue)> {
    let length = read_u16_be(buffer, blockstart.checked_add(2)?)?;
    let next_block = next_block_index(blockstart, length);
    let mut cursor = blockstart.checked_add(5)?;

    let page_management_length = read_u16_be(buffer, cursor)?;
    cursor = cursor.checked_add(2)?;
    let page_management = PageManagement::parse(buffer, cursor)?;
    cursor = cursor.checked_add(page_management_length)?;
    if *buffer.get(cursor)? != CAPTION_TEXT_PAGE_MANAGEMENT_MARKER {
        return Some((next_block, BlockCue::None));
    }

    cursor += 1;
    let caption_text_pm_length = read_u16_be(buffer, cursor)?;
    cursor += 2;
    let language_code = parse_caption_text_iso639(buffer, cursor)?;
    cursor = cursor.checked_add(caption_text_pm_length)?;
    if *buffer.get(cursor)? != CAPTION_TEXT_MARKER {
        return Some((next_block, BlockCue::None));
    }

    cursor += 1;
    // C# reads the subtitle data length (it never uses it) before its try.
    let _subtitle_data_length = read_u16_be(buffer, cursor)?;
    cursor += 2;
    let cue = parse_caption_try(buffer, cursor, &language_code, &page_management);
    Some((next_block, cue))
}

/// The result of one whole-file walk.
#[derive(Default)]
struct ParseOutcome {
    paragraphs: Vec<Paragraph>,
    error_count: usize,
}

/// The C# `LoadSubtitle` walk, without the pre-parse `ProgramManagement`
/// block that C# constructs and never reads.
fn parse_arib_b36(buffer: &[u8]) -> ParseOutcome {
    let mut outcome = ParseOutcome::default();
    let Some(label_bytes) = buffer.get(0..8) else {
        return outcome;
    };
    let label = ascii_string(label_bytes);
    if label != "DCAPTION" && label != "BCAPTION" && label != "MCAPTION" {
        return outcome;
    }

    let mut index = START_POSITION;
    while index.saturating_add(BLOCK_SIZE - 1) < buffer.len() {
        if buffer.get(index + 4) == Some(&PAGE_MANAGEMENT_MARKER) {
            let Some((next, cue)) = parse_caption_block(buffer, index) else {
                break;
            };
            match cue {
                BlockCue::None => {}
                BlockCue::Failed => outcome.error_count += 1,
                BlockCue::Paragraph(paragraph) => outcome.paragraphs.push(*paragraph),
            }
            index = next;
        } else {
            index += BLOCK_SIZE;
        }
    }

    repair_end_times(&mut outcome.paragraphs);
    outcome
}

/// The C# post-processing: a zero end time takes the next start minus the
/// minimum gap, and a zero end time on the last cue takes the optimal
/// display duration.
fn repair_end_times(paragraphs: &mut [Paragraph]) {
    for position in 0..paragraphs.len().saturating_sub(1) {
        if paragraphs[position].end_time.total_milliseconds.abs() < ZERO_EPSILON {
            let next_start = paragraphs[position + 1].start_time.total_milliseconds;
            paragraphs[position].end_time =
                TimeCode::new(next_start - MINIMUM_MILLISECONDS_BETWEEN_LINES);
        }
    }
    if let Some(last) = paragraphs.last_mut()
        && last.end_time.total_milliseconds.abs() < ZERO_EPSILON
    {
        let start = last.start_time.total_milliseconds;
        let optimal = optimal_display_milliseconds(&last.text, OPTIMAL_CHARACTERS_PER_SECOND);
        last.end_time = TimeCode::new(start + optimal);
    }
}

/// Read a file through a size-capped reader (never `read_to_end`).
fn read_capped(file_name: &str) -> Result<Vec<u8>, FormatError> {
    let file = fs::File::open(file_name)
        .map_err(|error| FormatError::LoadFailed(format!("cannot read {file_name}: {error}")))?;
    let mut reader = file.take(MAX_READ_BYTES + 1);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk).map_err(|error| {
            FormatError::LoadFailed(format!("cannot read {file_name}: {error}"))
        })?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    if bytes.len() as u64 > MAX_READ_BYTES {
        return Err(FormatError::LoadFailed(format!(
            "{file_name} exceeds the {MAX_READ_BYTES} byte ARIB B-36 read limit"
        )));
    }
    Ok(bytes)
}

impl SubtitleFormat for AribB36 {
    fn extension(&self) -> &str {
        EXTENSION
    }

    fn name(&self) -> &str {
        NAME
    }

    fn is_mine(&self, _lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() {
            return false;
        }
        let path = Path::new(file_name);
        let Ok(metadata) = fs::metadata(path) else {
            return false;
        };
        if !metadata.is_file() || !(MIN_FILE_LENGTH..MAX_FILE_LENGTH).contains(&metadata.len()) {
            return false;
        }
        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            return false;
        };
        let dotted = format!(".{extension}");
        let recognized = dotted.eq_ignore_ascii_case(&format!(".{EXTENSION}"))
            || ALTERNATE_EXTENSIONS
                .iter()
                .any(|alternate| alternate.eq_ignore_ascii_case(&dotted));
        if !recognized {
            return false;
        }
        match read_capped(file_name) {
            Ok(buffer) => {
                let outcome = parse_arib_b36(&buffer);
                outcome.paragraphs.len() > outcome.error_count
            }
            Err(_) => false,
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        if file_name.is_empty() {
            return Err(FormatError::LoadFailed(
                "ARIB B-36 load requires a file name".to_string(),
            ));
        }
        let buffer = read_capped(file_name)?;
        let outcome = parse_arib_b36(&buffer);
        if outcome.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no ARIB B-36 cues found".to_string(),
            ));
        }
        subtitle.paragraphs = outcome.paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "ARIB B-36 is read-only: the C# ToText throws NotImplementedException".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(suffix: &str, bytes: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("w17arib-{}-{unique}-{suffix}", std::process::id()));
            std::fs::write(&path, bytes).expect("the fixture writes");
            Self { path }
        }

        fn name(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn hiragana_ai() -> Vec<u8> {
        vec![0xA2, 0xA4]
    }

    /// One `AribText` unit payload: `x;y a`, the raw ARIB bytes, then the
    /// 0x9b code group separator.
    fn atag_unit(x: i32, y: i32, raw: &[u8]) -> Vec<u8> {
        let mut payload = format!("{x};{y} a").into_bytes();
        payload.extend_from_slice(raw);
        payload.push(SEPARATOR);
        payload
    }

    /// Build the `CaptionText` block: 15-byte header with a 24-bit unit loop
    /// length at 12..15, then data units of separator, parameter, 24-bit
    /// size and payload.
    fn caption_text(units: &[(u8, u8, Vec<u8>)]) -> Vec<u8> {
        let mut loop_bytes = Vec::new();
        for (separator, parameter, payload) in units {
            loop_bytes.push(*separator);
            loop_bytes.push(*parameter);
            loop_bytes.push(((payload.len() >> 16) & 0xff) as u8);
            loop_bytes.push(((payload.len() >> 8) & 0xff) as u8);
            loop_bytes.push((payload.len() & 0xff) as u8);
            loop_bytes.extend_from_slice(payload);
        }
        let mut data = vec![0u8; 15];
        data[12] = ((loop_bytes.len() >> 16) & 0xff) as u8;
        data[13] = ((loop_bytes.len() >> 8) & 0xff) as u8;
        data[14] = (loop_bytes.len() & 0xff) as u8;
        data.extend_from_slice(&loop_bytes);
        data
    }

    fn page_management(transmission: &str, erase: &str, timing_unit: &str) -> Vec<u8> {
        assert_eq!(transmission.len(), 9);
        assert_eq!(erase.len(), 9);
        let mut block = vec![b' '; PAGE_MANAGEMENT_LENGTH];
        block[9] = timing_unit.as_bytes()[0];
        block[10..19].copy_from_slice(transmission.as_bytes());
        block[19..28].copy_from_slice(erase.as_bytes());
        block
    }

    /// One 256-byte page block with the C# marker order: `0x2a` page block,
    /// 118-byte `PageManagement`, `0x3a` + 19-byte caption text page
    /// management, `0x4a` + 16-bit caption length + `CaptionText`.
    fn page_block(
        transmission: &str,
        erase: &str,
        timing_unit: &str,
        units: &[(u8, u8, Vec<u8>)],
    ) -> Vec<u8> {
        let data = caption_text(units);
        let mut block = vec![0u8; 5];
        block[2] = 0x01;
        block[3] = 0x00;
        block[4] = PAGE_MANAGEMENT_MARKER;
        block.extend_from_slice(&(PAGE_MANAGEMENT_LENGTH as u16).to_be_bytes());
        block.extend_from_slice(&page_management(transmission, erase, timing_unit));
        block.push(CAPTION_TEXT_PAGE_MANAGEMENT_MARKER);
        block.extend_from_slice(&(CAPTION_TEXT_PAGE_MANAGEMENT_LENGTH as u16).to_be_bytes());
        let mut text_pm = vec![0u8; CAPTION_TEXT_PAGE_MANAGEMENT_LENGTH];
        text_pm[14..17].copy_from_slice(b"jpn");
        block.extend_from_slice(&text_pm);
        block.push(CAPTION_TEXT_MARKER);
        block.extend_from_slice(&(data.len() as u16).to_be_bytes());
        block.extend_from_slice(&data);
        assert!(
            block.len() <= BLOCK_SIZE,
            "fixture block is {} bytes",
            block.len()
        );
        block.resize(BLOCK_SIZE, 0);
        block
    }

    fn arib_file(label: &str, blocks: &[Vec<u8>], pad_to: usize) -> Vec<u8> {
        let mut file = vec![0u8; START_POSITION];
        file[..label.len()].copy_from_slice(label.as_bytes());
        for block in blocks {
            assert_eq!(block.len(), BLOCK_SIZE);
            file.extend_from_slice(block);
        }
        if file.len() < pad_to {
            file.resize(pad_to, 0);
        }
        file
    }

    #[test]
    fn name_and_extension_match_csharp() {
        assert_eq!(AribB36.name(), "ARIB");
        assert_eq!(AribB36.extension(), "1HD");
    }

    #[test]
    fn to_text_is_read_only() {
        let result = AribB36.to_text(&Subtitle::empty(), "title".to_string());
        assert!(
            matches!(result, Err(FormatError::SerializeFailed(message)) if message.contains("NotImplementedException"))
        );
    }

    #[test]
    fn loads_dcaption_frame_timed_cue() {
        let block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(100, 200, &hiragana_ai()))],
        );
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.error_count, 0);
        assert_eq!(outcome.paragraphs.len(), 1);
        let cue = &outcome.paragraphs[0];
        assert_eq!(cue.text, "あい");
        assert!((cue.start_time.total_milliseconds - 1000.0).abs() < 0.001);
        assert!((cue.end_time.total_milliseconds - 3000.0).abs() < 0.001);
    }

    #[test]
    fn loads_time_unit_milliseconds() {
        let block = page_block(
            "000001500",
            "000002250",
            "T",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.error_count, 0);
        assert_eq!(outcome.paragraphs.len(), 1);
        assert!((outcome.paragraphs[0].start_time.total_milliseconds - 1500.0).abs() < 0.001);
        assert!((outcome.paragraphs[0].end_time.total_milliseconds - 2250.0).abs() < 0.001);
    }

    #[test]
    fn accepts_bcaption_and_mcaption_labels() {
        for label in ["BCAPTION", "MCAPTION"] {
            let block = page_block(
                "00000100F",
                "00000300F",
                "F",
                &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
            );
            let file = arib_file(label, &[block], 0);
            let outcome = parse_arib_b36(&file);
            assert_eq!(outcome.paragraphs.len(), 1, "label {label}");
            assert_eq!(outcome.paragraphs[0].text, "あい");
        }
    }

    #[test]
    fn unknown_label_yields_no_cues() {
        let block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let file = arib_file("XXXXXXXX", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 0);
    }

    #[test]
    fn repairs_zero_end_times_from_next_start_and_optimal_display() {
        let first = page_block(
            "00000100F",
            "        F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let second = page_block(
            "00000500F",
            "        F",
            "F",
            &[(0x1f, 0x20, atag_unit(3, 4, &hiragana_ai()))],
        );
        let file = arib_file("DCAPTION", &[first, second], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.paragraphs.len(), 2);
        assert!((outcome.paragraphs[0].start_time.total_milliseconds - 1000.0).abs() < 0.001);
        assert!((outcome.paragraphs[0].end_time.total_milliseconds - 4976.0).abs() < 0.001);
        assert!((outcome.paragraphs[1].start_time.total_milliseconds - 5000.0).abs() < 0.001);
        assert!((outcome.paragraphs[1].end_time.total_milliseconds - 6000.0).abs() < 0.001);
    }

    #[test]
    fn last_zero_end_uses_csharp_optimal_display_defaults() {
        let raw = vec![0xA2; 20];
        let block = page_block(
            "00000100F",
            "        F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &raw))],
        );
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.paragraphs.len(), 1);
        let cue = &outcome.paragraphs[0];
        assert_eq!(cue.text, "あ".repeat(20));
        // 20 characters at 15 cps is below 1400 ms, so * 1.2 gives 1600 ms.
        assert!(
            (cue.end_time.total_milliseconds - cue.start_time.total_milliseconds - 1600.0).abs()
                < 0.001
        );
    }

    #[test]
    fn arib_text_parses_layout_suffix_codes() {
        let mut content = atag_unit(100, 200, &hiragana_ai());
        content.extend_from_slice(b"12.5 S");
        content.push(SEPARATOR);
        content.extend_from_slice(b"640;480 V");
        content.push(SEPARATOR);
        content.extend_from_slice(b"10;20 _");
        content.push(SEPARATOR);
        content.extend_from_slice(b"32;36 W");
        content.push(SEPARATOR);
        content.extend_from_slice(b"4 X");
        content.push(SEPARATOR);
        content.extend_from_slice(b"6 Y");
        content.push(SEPARATOR);
        content.push(0);
        let length = content.len() - 1;
        let parsed = parse_arib_text(&content, 0, "jpn", length).expect("the unit parses");
        assert_eq!(parsed.texts.len(), 1);
        assert_eq!(parsed.texts[0].location, (100, 200));
        assert_eq!(parsed.texts[0].text, "あい");
        assert!((parsed.duration_in_seconds - 12.5).abs() < 1e-9);
        assert_eq!(parsed.area_size, (640, 480));
        assert_eq!(parsed.area_location, (10, 20));
        assert_eq!(parsed.font_width_and_height, (32, 36));
        assert_eq!(parsed.character_spacing, 4);
        assert_eq!(parsed.line_spacing, 6);
    }

    #[test]
    fn atag_start_uses_match_length_without_match_index() {
        let mut content = b"xx100;200 a".to_vec();
        let raw_offset = content.len();
        content.extend_from_slice(&[0xA2, 0xA4]);
        content.push(SEPARATOR);
        let end_of_code = raw_offset + 2;
        let expected = arib_to_string(&content, 9, end_of_code - 9);
        content.push(0);
        let length = content.len() - 1;
        let parsed = parse_arib_text(&content, 0, "jpn", length).expect("the unit parses");
        assert_eq!(parsed.texts.len(), 1);
        assert_eq!(parsed.texts[0].location, (100, 200));
        assert_eq!(parsed.texts[0].text, expected);
        assert_ne!(parsed.texts[0].text, "あい");
    }

    #[test]
    fn invariant_float_parser_matches_dotnet_summary() {
        assert_eq!(try_parse_invariant_float("12.5 "), Some(12.5));
        assert_eq!(try_parse_invariant_float(" 1,234.5 "), Some(1234.5));
        assert_eq!(try_parse_invariant_float("1e2"), Some(100.0));
        assert_eq!(try_parse_invariant_float("-2.5"), Some(-2.5));
        assert_eq!(try_parse_invariant_float("1,2.5"), Some(12.5));
        assert_eq!(try_parse_invariant_float(",5"), None);
        assert_eq!(try_parse_invariant_float("abc"), None);
        assert_eq!(try_parse_invariant_float("1e2,0"), None);
        assert_eq!(try_parse_invariant_float(""), None);
    }

    #[test]
    fn malformed_atag_and_suffix_values_are_ignored() {
        let mut content = b"100;abc a".to_vec();
        content.push(0xA2);
        content.push(SEPARATOR);
        content.extend_from_slice(b"10;20;30 V");
        content.push(SEPARATOR);
        content.extend_from_slice(b"4;5 X");
        content.push(SEPARATOR);
        content.extend_from_slice(b"5;6 Y");
        content.push(SEPARATOR);
        content.push(0);
        let length = content.len() - 1;
        let parsed = parse_arib_text(&content, 0, "jpn", length).expect("the unit parses");
        assert!(parsed.texts.is_empty());
        assert_eq!(parsed.area_size, (0, 0));
        assert_eq!(parsed.character_spacing, 0);
        assert_eq!(parsed.line_spacing, 0);
    }

    #[test]
    fn filters_units_by_separator_parameter_and_nonempty_texts() {
        let payload = atag_unit(1, 2, &hiragana_ai());
        let mut data = caption_text(&[
            (0x1f, 0x20, payload.clone()),
            (0x1f, 0x35, atag_unit(3, 4, &[0xA2])),
            (0x1f, 0x20, b"plain text".to_vec()),
            (0x1e, 0x20, payload),
        ]);
        data.push(0);
        let parsed = parse_caption_text(&data, 0, "jpn").expect("caption text parses");
        assert_eq!(parsed.units.len(), 1);
        assert_eq!(parsed.units[0].texts.len(), 1);
        assert_eq!(parsed.units[0].texts[0].text, "あい");
    }

    #[test]
    fn multiple_units_join_with_newlines_and_trim() {
        let block = page_block(
            "00000100F",
            "00000400F",
            "F",
            &[
                (0x1f, 0x20, atag_unit(1, 2, &hiragana_ai())),
                (0x1f, 0x20, atag_unit(3, 4, &[0xA6, 0xA8])),
            ],
        );
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.paragraphs.len(), 1);
        assert_eq!(outcome.paragraphs[0].text, "あい\nうえ");
    }

    #[test]
    fn malformed_timing_digits_count_as_cue_error() {
        let block = page_block(
            "AB000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 1);
    }

    #[test]
    fn malformed_caption_text_counts_as_cue_error() {
        let mut block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        // CaptionText starts at 150; its 24-bit unit loop length is at 162..165.
        block[162] = 0xFF;
        block[163] = 0xFF;
        block[164] = 0xFF;
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 1);
    }

    #[test]
    fn zero_length_block_advances_instead_of_looping() {
        let mut block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        block[2] = 0;
        block[3] = 0;
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert_eq!(outcome.paragraphs.len(), 1);
        assert_eq!(outcome.error_count, 0);
    }

    #[test]
    fn oversized_subblock_length_stops_walk_without_panicking() {
        let mut block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        block[5] = 0xFF;
        block[6] = 0xFF;
        let file = arib_file("DCAPTION", &[block], 0);
        let outcome = parse_arib_b36(&file);
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 0);
        let shortest = parse_arib_b36(&[0u8; 4]);
        assert!(shortest.paragraphs.is_empty());
        assert_eq!(shortest.error_count, 0);
    }

    #[test]
    fn missing_caption_markers_are_skipped() {
        let block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let mut no_text_marker = block.clone();
        // 0x3a marker is at 5 + 2 + 118 = 125; 0x4a marker is at
        // 125 + 1 + 2 + 19 = 147.
        no_text_marker[125] = 0;
        let outcome = parse_arib_b36(&arib_file("DCAPTION", &[no_text_marker], 0));
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 0);
        let mut no_caption_text = block;
        no_caption_text[147] = 0;
        let outcome = parse_arib_b36(&arib_file("DCAPTION", &[no_caption_text], 0));
        assert!(outcome.paragraphs.is_empty());
        assert_eq!(outcome.error_count, 0);
    }

    #[test]
    fn get_time_handles_units_lengths_and_bad_digits() {
        let frames = get_time("00000099F", "F").expect("frames parse");
        assert!((frames.total_milliseconds - frames_to_milliseconds_max_999(99.0)).abs() < 1e-9);
        let time = get_time("010203500", "T").expect("time parses");
        assert_eq!(time.total_milliseconds, 3_723_500.0);
        assert_eq!(
            get_time("short", "T")
                .expect("short returns zero")
                .total_milliseconds,
            0.0
        );
        assert!(get_time("00000100F", "T").is_none());
        assert!(get_time("00000100F", "F").is_some());
        assert!(get_time("0000010XF", "F").is_none());
    }

    #[test]
    fn load_subtitle_clears_previous_state_and_renumbers() {
        let first = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let second = page_block(
            "00000400F",
            "00000600F",
            "F",
            &[(0x1f, 0x20, atag_unit(3, 4, &[0xA6, 0xA8]))],
        );
        let file = arib_file("DCAPTION", &[first, second], 0);
        let fixture = TempFile::new("load.1HD", &file);
        let mut subtitle = Subtitle::empty();
        subtitle.header = "old header".to_string();
        subtitle.footer = "old footer".to_string();
        subtitle.paragraphs.push(Paragraph::new(
            9,
            "old",
            TimeCode::new(0.0),
            TimeCode::new(1.0),
        ));
        AribB36
            .load_subtitle(&mut subtitle, &[], &fixture.name())
            .expect("the fixture loads");
        assert!(subtitle.header.is_empty());
        assert!(subtitle.footer.is_empty());
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(subtitle.paragraphs[0].text, "あい");
        assert_eq!(subtitle.paragraphs[1].text, "うえ");
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds - 1000.0).abs() < 0.001);
        assert!((subtitle.paragraphs[1].end_time.total_milliseconds - 6000.0).abs() < 0.001);
    }

    #[test]
    fn load_subtitle_reports_missing_file_and_empty_caption_files() {
        let mut subtitle = Subtitle::empty();
        let missing = AribB36.load_subtitle(&mut subtitle, &[], "/definitely/missing/file.1HD");
        assert!(matches!(missing, Err(FormatError::LoadFailed(_))));
        let empty = TempFile::new("empty.1HD", &arib_file("DCAPTION", &[], 0));
        let result = AribB36.load_subtitle(&mut subtitle, &[], &empty.name());
        assert!(
            matches!(result, Err(FormatError::LoadFailed(message)) if message.contains("no ARIB B-36 cues"))
        );
        let wrong = TempFile::new("wrong.1HD", &arib_file("XXXXXXXX", &[], 4096));
        assert!(matches!(
            AribB36.load_subtitle(&mut subtitle, &[], &wrong.name()),
            Err(FormatError::LoadFailed(_))
        ));
        let short = TempFile::new("short.1HD", &[0u8; 4]);
        assert!(matches!(
            AribB36.load_subtitle(&mut subtitle, &[], &short.name()),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(matches!(
            AribB36.load_subtitle(&mut subtitle, &[], ""),
            Err(FormatError::LoadFailed(_))
        ));
    }

    #[test]
    fn is_mine_checks_size_extension_and_cues() {
        let block = page_block(
            "00000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(100, 200, &hiragana_ai()))],
        );
        let file = arib_file("DCAPTION", &[block], 4096);
        let ok = TempFile::new("ok.1HD", &file);
        assert!(AribB36.is_mine(&[], &ok.name()));
        let alternate = TempFile::new("ok.2hd", &file);
        assert!(AribB36.is_mine(&[], &alternate.name()));
        let upper_alternate = TempFile::new("ok.1SD", &file);
        assert!(AribB36.is_mine(&[], &upper_alternate.name()));
        let second_sd = TempFile::new("ok.2sd", &file);
        assert!(AribB36.is_mine(&[], &second_sd.name()));
        let wrong_extension = TempFile::new("ok.txt", &file);
        assert!(!AribB36.is_mine(&[], &wrong_extension.name()));
        let too_small = TempFile::new("small.1HD", &file[..2000]);
        assert!(!AribB36.is_mine(&[], &too_small.name()));
        let too_big = TempFile::new("big.1HD", &vec![0u8; MAX_FILE_LENGTH as usize]);
        assert!(!AribB36.is_mine(&[], &too_big.name()));
        let wrong_label = TempFile::new("label.1HD", &arib_file("XXXXXXXX", &[], 4096));
        assert!(!AribB36.is_mine(&[], &wrong_label.name()));
        assert!(!AribB36.is_mine(&[], ""));
        assert!(!AribB36.is_mine(&[], "/definitely/missing/file.1HD"));
    }

    #[test]
    fn is_mine_requires_more_cues_than_errors() {
        let good = page_block(
            "00000100F",
            "00000200F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let bad = page_block(
            "AB000100F",
            "00000300F",
            "F",
            &[(0x1f, 0x20, atag_unit(1, 2, &hiragana_ai()))],
        );
        let all_failed = TempFile::new(
            "errors.1HD",
            &arib_file("DCAPTION", std::slice::from_ref(&bad), 4096),
        );
        assert!(!AribB36.is_mine(&[], &all_failed.name()));
        let mixed = TempFile::new(
            "mixed.1HD",
            &arib_file("DCAPTION", &[good.clone(), bad, good], 4096),
        );
        assert!(AribB36.is_mine(&[], &mixed.name()));
    }
}
