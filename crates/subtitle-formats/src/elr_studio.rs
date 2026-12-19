//! ELR Studio closed caption (`.elr`) reader and ELR Studio print (`.txt`)
//! reader/writer.
//!
//! The C# references are `ELRStudioClosedCaption.cs` and `ElrPrint.cs`.
//!
//! `ELRStudioClosedCaption` is a binary container: a fixed header followed by
//! cue records. The C# class is registered among the text formats but ignores
//! the decoded lines and reads the file at `fileName` itself; this port does
//! the same, so detection and loading need the real path, not just its text.
//! The header compare starts at offset 6 (the first six bytes are not
//! compared), the file must be between 640 bytes and 1,024,000 bytes, and the
//! accepted extensions are `.elr`, `.ela` and `.elb`.
//!
//! `ElrPrint` is a text cue list, one cue per block:
//!
//! ```text
//! 1 - 0 00:00:01:00 00:00:03:00 02:00
//! Hello
//! world
//! ```
//!
//! The first field is the cue number, the lone `0` is a fixed field, the next
//! two are the start and end `hh:mm:ss:ff` clocks, and the last field is the
//! duration as `seconds:frames`. The C# reader ignores everything after the
//! end clock and appends the following lines to the cue text.
//!
//! Registered as `FormatId::new("ELRStudio Closed Caption", "elr")` and
//! `FormatId::new("ELR Studio print", "txt")`.
//!
//! # Documented differences
//!
//! - The C# `ELRStudioClosedCaption.ToText` returns the string
//!   `"Not supported!"`, which would write a file holding that sentence and
//!   losing every cue. The port reports `FormatError::SerializeFailed`
//!   instead, as the other read-only formats do. The C# `Save` is an empty
//!   stub as well.
//! - The C# `ElrPrint.LoadSubtitle` never reports an error. The port returns
//!   `FormatError::LoadFailed` when a non-blank input produced no cue at all,
//!   so a caller can tell garbage from an empty document.
//! - The C# `ElrPrint` regular expression's `\d` matches every Unicode
//!   decimal digit; the port matches ASCII digits, the only ones its integer
//!   parse accepts.
//! - The C# writers use `Environment.NewLine`; the port emits `"\n"`, the
//!   crate-wide writer convention.
//! - The C# `ELRStudioClosedCaption` time-code reader formats each byte as
//!   `X4` and then parses that string as a decimal integer, so a byte with a
//!   hex letter (`0x0A`) zeroes the whole time code. The port keeps that
//!   arithmetic, and its `ReadText` also keeps the C# return value (the text
//!   start, not its end), so the same bytes are re-scanned.

use std::fs;
use std::io::Read;

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{self, NEWLINE};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by the frame-based clocks.
const FRAME_RATE: f64 = 23.976;

/// The header the C# `IsMine` compares, from offset 6 to the end.
///
/// Bytes 6.. read `A9 00 45 00 ...`: `"©Elrom Studio"` in UTF-16 little endian.
const ELR_COMPARE_BUFFER: [u8; 32] = [
    0x05, 0x01, 0x0D, 0x15, 0x11, 0x00, 0xA9, 0x00, 0x45, 0x00, 0x6C, 0x00, 0x72, 0x00, 0x6F, 0x00,
    0x6D, 0x00, 0x20, 0x00, 0x53, 0x00, 0x74, 0x00, 0x75, 0x00, 0x64, 0x00, 0x69, 0x00, 0x6F, 0x00,
];

/// The three extensions the C# detector accepts for the closed caption format.
const ELR_EXTENSIONS: [&str; 3] = [".elr", ".ela", ".elb"];

/// The C# size window: at least 640 bytes, below 1,024,000.
const ELR_MIN_LENGTH: u64 = 640;
const ELR_MAX_LENGTH: u64 = 1_024_000;

/// The most bytes a direct load reads from an untrusted file.
///
/// The C# reader has no cap; this crate's input policy requires one. 16 MiB is
/// far above any subtitle container the format can produce.
const ELR_MAX_READ: u64 = 16 * 1024 * 1024;

/// Read a file through a size-capped reader.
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

/// ELR Studio closed caption (`.elr`), a binary container.
#[derive(Debug)]
pub struct ELRStudioClosedCaption;

impl ELRStudioClosedCaption {
    /// Read the first 32 bytes of a file that passes the C# size window.
    fn read_header(file_name: &str) -> Option<[u8; 32]> {
        let metadata = fs::metadata(file_name).ok()?;
        if !metadata.is_file() {
            return None;
        }
        if !(ELR_MIN_LENGTH..ELR_MAX_LENGTH).contains(&metadata.len()) {
            return None;
        }
        let mut file = fs::File::open(file_name).ok()?;
        let mut buffer = [0u8; 32];
        file.read_exact(&mut buffer).ok()?;
        Some(buffer)
    }

    /// The C# compare loop starts at index 6, so the first six bytes are free.
    fn header_matches(buffer: &[u8; 32]) -> bool {
        (6..ELR_COMPARE_BUFFER.len()).all(|index| buffer[index] == ELR_COMPARE_BUFFER[index])
    }
}

impl SubtitleFormat for ELRStudioClosedCaption {
    fn extension(&self) -> &str {
        "elr"
    }

    fn name(&self) -> &str {
        "ELRStudio Closed Caption"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() {
            return false;
        }
        let lowercased = file_name.to_ascii_lowercase();
        if !ELR_EXTENSIONS
            .iter()
            .any(|extension| lowercased.ends_with(extension))
        {
            return false;
        }
        let Some(buffer) = Self::read_header(file_name) else {
            return false;
        };
        if !Self::header_matches(&buffer) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        self.load_subtitle(&mut subtitle, lines, file_name).is_ok()
            && !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        let buffer = read_capped(file_name, ELR_MAX_READ).map_err(|error| {
            FormatError::LoadFailed(format!("cannot read {file_name}: {error}"))
        })?;
        let mut paragraphs = parse_elr(&buffer);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no ELR Studio captions found".to_string(),
            ));
        }
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "ELRStudio Closed Caption is read-only: the C# ToText returns \"Not supported!\""
                .to_string(),
        ))
    }
}

/// ELR Studio print (`.txt`).
#[derive(Debug)]
pub struct ElrPrint;

impl ElrPrint {
    /// Parse the cue list, returning the cues and the C# error count.
    ///
    /// The C# reader counts a line as an error only before the first cue; a
    /// line after one is cue text, however it looks.
    fn parse_lines(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut errors = 0usize;
        for line in lines {
            let trimmed = line.trim();
            if is_time_code_line(trimmed) {
                let fields: Vec<&str> = trimmed.split_whitespace().collect();
                let (Some(start), Some(end)) = (fields.get(3), fields.get(4)) else {
                    errors += 1;
                    continue;
                };
                paragraphs.push(Paragraph::new(
                    0,
                    "",
                    TimeCode::new(parse_hhmmssff(start)),
                    TimeCode::new(parse_hhmmssff(end)),
                ));
            } else if let Some(paragraph) = paragraphs.last_mut() {
                paragraph.text = format!("{}{}{}", paragraph.text, NEWLINE, line)
                    .trim()
                    .to_string();
            } else {
                errors += 1;
            }
        }
        (paragraphs, errors)
    }
}

impl SubtitleFormat for ElrPrint {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "ELR Studio print"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // The C# joins the lines and rejects the PE2 marker, then defers to
        // the base detector, which loads and compares cues against errors.
        if lines.iter().any(|line| line.contains("#PE2")) {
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
        subtitle.paragraphs.clear();
        let (mut paragraphs, errors) = Self::parse_lines(lines);
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.paragraphs = paragraphs;

        let has_content = lines.iter().any(|line| !line.trim().is_empty());
        if subtitle.paragraphs.is_empty() && has_content {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an ELR Studio print cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            output.push_str(&format!(
                "{} - 0 {} {} {}{}{}",
                index + 1,
                format_hhmmssff(&paragraph.start_time),
                format_hhmmssff(&paragraph.end_time),
                duration_string(paragraph),
                NEWLINE,
                paragraph.text
            ));
            output.push_str(NEWLINE);
        }
        Ok(output.trim().to_string())
    }
}

/// Whether a line is the C# `^\d+ - \d \d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d \d\d:\d\d$`
/// shape.
fn is_time_code_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return false;
    }
    if !bytes
        .get(index..)
        .is_some_and(|rest| rest.starts_with(b" - "))
    {
        return false;
    }
    index += 3;
    if !bytes.get(index).is_some_and(u8::is_ascii_digit) {
        return false;
    }
    index += 1;
    if bytes.get(index) != Some(&b' ') {
        return false;
    }
    index += 1;
    let Some(rest) = bytes.get(index..) else {
        return false;
    };
    rest.len() == 29
        && is_clock(&rest[0..11])
        && rest[11] == b' '
        && is_clock(&rest[12..23])
        && rest[23] == b' '
        && rest[24].is_ascii_digit()
        && rest[25].is_ascii_digit()
        && rest[26] == b':'
        && rest[27].is_ascii_digit()
        && rest[28].is_ascii_digit()
}

/// Whether an 11-byte slice is `\d\d:\d\d:\d\d:\d\d`.
fn is_clock(bytes: &[u8]) -> bool {
    bytes.len() == 11
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes[8] == b':'
        && [0usize, 1, 3, 4, 6, 7, 9, 10]
            .iter()
            .all(|&index| bytes[index].is_ascii_digit())
}

/// The C# `TimeCode.ParseHHMMSSFFToMilliseconds`: four integer fields, or 0.
fn parse_hhmmssff(text: &str) -> f64 {
    let mut parts = text.split(':');
    let (Some(hours), Some(minutes), Some(seconds), Some(frames)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return 0.0;
    };
    if parts.next().is_some() {
        return 0.0;
    }
    let (Ok(hours), Ok(minutes), Ok(seconds), Ok(frames)) = (
        hours.parse::<i64>(),
        minutes.parse::<i64>(),
        seconds.parse::<i64>(),
        frames.parse::<i64>(),
    ) else {
        return 0.0;
    };
    hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + text::frames_to_milliseconds_max_999(frames as f64)
}

/// The exact rate the C# `GetFrameForCalculation` uses for 23.976.
fn exact_frame_rate(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24000.0 / 1001.0
    } else {
        frame_rate
    }
}

/// The C# `SubtitleFormat.MillisecondsToFrames`, rounding half away from zero.
fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(FRAME_RATE))).round() as i64
}

/// The C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate`, clamped to the
/// highest frame number of the current rate.
fn milliseconds_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let mut frames = milliseconds_to_frames(milliseconds);
    if frames as f64 >= FRAME_RATE {
        frames = (FRAME_RATE - 0.01) as i64;
    }
    frames
}

/// A number formatted like .NET's `{value:00}`: sign first, then two digits.
fn net_format_int(value: i64, width: usize) -> String {
    let digits = value.unsigned_abs().to_string();
    let padded = format!("{digits:0>width$}");
    if value < 0 {
        format!("-{padded}")
    } else {
        padded
    }
}

/// The components of a `TimeSpan`, as the C# property exposes them.
#[derive(Clone, Copy)]
struct ClockParts {
    hours: i64,
    minutes: i64,
    seconds: i64,
    milliseconds: i64,
}

/// Ticks (100 ns) for a time, as `TimeSpan.FromMilliseconds` rounds them.
fn time_span_ticks(total_milliseconds: f64) -> i64 {
    if total_milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
        || total_milliseconds < -TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
    {
        return 0;
    }
    let scaled = total_milliseconds * 10_000.0;
    if scaled >= 0.0 {
        (scaled + 0.5) as i64
    } else {
        (scaled - 0.5) as i64
    }
}

/// Split ticks into the signed components `TimeSpan` reports.
fn clock_parts_from_ticks(ticks: i64) -> ClockParts {
    let total_seconds = ticks / 10_000_000;
    ClockParts {
        hours: total_seconds / 3_600,
        minutes: (total_seconds / 60) % 60,
        seconds: total_seconds % 60,
        milliseconds: (ticks / 10_000) % 1_000,
    }
}

/// The C# `TimeCode.ToHHMMSSFF`, including its carry into the next second and
/// its sign normalization.
fn format_hhmmssff(time: &TimeCode) -> String {
    let ticks = time_span_ticks(time.total_milliseconds());
    let parts = clock_parts_from_ticks(ticks);
    let frames =
        (parts.milliseconds as f64 / (TimeCode::BASE_UNIT / FRAME_RATE)).round_ties_even() as i64;
    let (parts, frames) = if frames as f64 >= FRAME_RATE - 0.001 {
        (clock_parts_from_ticks(ticks + 10_000_000), 0)
    } else {
        (
            parts,
            milliseconds_to_frames_max_frame_rate(parts.milliseconds as f64),
        )
    };
    let formatted = format!(
        "{}:{}:{}:{}",
        net_format_int(parts.hours, 2),
        net_format_int(parts.minutes, 2),
        net_format_int(parts.seconds, 2),
        net_format_int(frames, 2)
    );
    prefix_sign(time.total_milliseconds(), formatted)
}

/// The C# `TimeCode.PrefixSign`: a leading `-` and no inner signs for a
/// negative time.
fn prefix_sign(total_milliseconds: f64, time: String) -> String {
    if total_milliseconds >= 0.0 {
        return time;
    }
    let mut result = String::from("-");
    result.extend(time.chars().filter(|character| *character != '-'));
    result
}

/// The C# `ElrPrint.GetDuration`: the duration as `seconds:frames`.
fn duration_string(paragraph: &Paragraph) -> String {
    let total = paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
    let parts = clock_parts_from_ticks(time_span_ticks(total));
    let frames = milliseconds_to_frames(parts.milliseconds as f64);
    let formatted = if frames as f64 >= FRAME_RATE - 0.001 {
        format!("{}:00", net_format_int(parts.seconds + 1, 2))
    } else {
        format!(
            "{}:{}",
            net_format_int(parts.seconds, 2),
            net_format_int(
                milliseconds_to_frames_max_frame_rate(parts.milliseconds as f64),
                2
            )
        )
    };
    if total >= 0.0 {
        formatted
    } else {
        prefix_sign(-1.0, formatted)
    }
}

/// Whether the nine bytes at `index` are a C# ELR sub-number marker
/// (`00 00 FE FF FF FF` plus a 24-bit number).
fn is_sub_number(buffer: &[u8], index: usize) -> Option<i32> {
    let slice = buffer.get(index..index.checked_add(9)?)?;
    if slice[0] == 0
        && slice[1] == 0
        && slice[2] == 0xFE
        && slice[3] == 0xFF
        && slice[4] == 0xFF
        && slice[5] == 0xFF
    {
        Some(((slice[6] as i32) << 16) + ((slice[7] as i32) << 8) + slice[8] as i32)
    } else {
        None
    }
}

/// The C# `ELRStudioClosedCaption.GetTimeCode`.
///
/// Each byte is formatted as `X4` and parsed as a decimal integer, so only a
/// byte whose two hex digits are both decimal digits survives; any other byte
/// zeroes the whole time code, as the C# catch does.
fn get_time_code(buffer: &[u8], index: usize) -> TimeCode {
    let component = |offset: usize| -> Option<i64> {
        let byte = *buffer.get(index.checked_add(offset)?)?;
        let high = i64::from(byte >> 4);
        let low = i64::from(byte & 0x0F);
        if high <= 9 && low <= 9 {
            Some(high * 10 + low)
        } else {
            None
        }
    };
    let (Some(frames), Some(seconds), Some(minutes), Some(hours)) =
        (component(0), component(1), component(2), component(3))
    else {
        return TimeCode::new(0.0);
    };
    TimeCode::new(
        hours as f64 * 3_600_000.0
            + minutes as f64 * 60_000.0
            + seconds as f64 * 1_000.0
            + text::frames_to_milliseconds_max_999(frames as f64),
    )
}

/// The C# `ELRStudioClosedCaption.ReadText`.
///
/// Returns the position C# returns - the text start, not its end - so the
/// caller re-scans the text bytes exactly as the C# does. `None` stands for the
/// C# exception when a length runs past the buffer.
fn read_text(buffer: &[u8], index: usize) -> Option<(usize, String)> {
    let length = *buffer.get(index.checked_sub(1)?)? as usize;
    let start = index + 12;
    let end = start.checked_add(length * 4)?;
    if end > buffer.len() {
        return None;
    }
    let mut decoded = String::new();
    let mut position = start;
    while position < end {
        let unit = u16::from_le_bytes([buffer[position], buffer[position + 1]]);
        decoded.push_str(&String::from_utf16_lossy(&[unit]));
        position += 4;
    }
    Some((start, decoded))
}

/// Walk the binary records, one paragraph per sub-number marker.
///
/// This is the C# loop with its `try`/`catch` split into explicit outcomes: a
/// marker that cannot be read is skipped by five bytes, a non-marker by one.
fn parse_elr(buffer: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut index = 128usize;
    while index < buffer.len().saturating_sub(40) {
        let Some(number) = is_sub_number(buffer, index) else {
            index += 1;
            continue;
        };
        let start_time = get_time_code(buffer, index.saturating_sub(12));
        let end_time = get_time_code(buffer, index.saturating_sub(4));

        let mut position = index + 9;
        let mut decoded = String::new();
        let mut failed = false;
        while position < buffer.len().saturating_sub(10)
            && is_sub_number(buffer, position).is_none()
        {
            let is_text = buffer[position] >= 9
                && buffer.get(position + 1) == Some(&0)
                && buffer.get(position + 2) == Some(&0x44);
            if is_text {
                match read_text(buffer, position) {
                    Some((next, chunk)) => {
                        decoded.push_str(&chunk);
                        decoded.push_str(NEWLINE);
                        position = next;
                    }
                    None => {
                        failed = true;
                        break;
                    }
                }
            } else {
                position += 1;
            }
        }

        if failed {
            index += 5;
        } else {
            paragraphs.push(Paragraph::new(
                number,
                format!(" {decoded}").trim().to_string(),
                start_time,
                end_time,
            ));
            index = position;
        }
    }
    paragraphs
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A uniquely named file in the system temporary directory, removed on drop.
    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(suffix: &str, bytes: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "subtitle-formats-elr-{}-{unique}-{suffix}",
                std::process::id()
            ));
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

    /// The ELR header plus one caption, padded past the 640-byte minimum.
    ///
    /// The four time bytes are `(frames, seconds, minutes, hours)`.
    fn elr_bytes(text: &str, start: (u8, u8, u8, u8), end: (u8, u8, u8, u8)) -> Vec<u8> {
        let mut bytes = vec![0u8; 700];
        bytes[..32].copy_from_slice(&ELR_COMPARE_BUFFER);

        bytes[116] = start.0;
        bytes[117] = start.1;
        bytes[118] = start.2;
        bytes[119] = start.3;
        bytes[124] = end.0;
        bytes[125] = end.1;
        bytes[126] = end.2;
        bytes[127] = end.3;

        // Sub number 1 at 128, then a text trigger at 140: the length sits at
        // 139 and the 12-byte record head puts the UTF-16 text at 152.
        bytes[128..137].copy_from_slice(&[0x00, 0x00, 0xFE, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x01]);
        let units: Vec<u16> = text.encode_utf16().collect();
        assert!(units.len() < 128, "the fixture text must fit");
        bytes[139] = units.len() as u8;
        bytes[140] = 0x48;
        bytes[141] = 0x00;
        bytes[142] = 0x44;
        for (position, unit) in units.iter().enumerate() {
            let at = 152 + position * 4;
            bytes[at..at + 2].copy_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    fn padded(bytes: &[u8]) -> Vec<u8> {
        let mut padded = bytes.to_vec();
        padded.resize(700, b' ');
        padded
    }

    fn lines(text: &str) -> Vec<String> {
        text::split_lines(text)
    }

    fn load_print(text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        ElrPrint
            .load_subtitle(&mut subtitle, &lines(text), "print.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn names_and_extensions_match_csharp() {
        assert_eq!(ELRStudioClosedCaption.name(), "ELRStudio Closed Caption");
        assert_eq!(ELRStudioClosedCaption.extension(), "elr");
        assert_eq!(ElrPrint.name(), "ELR Studio print");
        assert_eq!(ElrPrint.extension(), "txt");
    }

    #[test]
    fn elr_print_detects_its_fixture_only() {
        let fixture = "1 - 0 00:00:01:00 00:00:03:00 02:00\nHello\n";
        assert!(ElrPrint.is_mine(&lines(fixture), "print.txt"));

        let srt = "1\n00:00:01,000 --> 00:00:04,000\nHello\n";
        assert!(!ElrPrint.is_mine(&lines(srt), "a.srt"));
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n";
        assert!(!ElrPrint.is_mine(&lines(vtt), "a.vtt"));
        assert!(!ElrPrint.is_mine(&lines("just some prose\nand more\n"), "a.txt"));
        assert!(!ElrPrint.is_mine(&lines("00:00:01:00 00:00:02:00 hello\n"), "a.txt"));
        // The PE2 marker rejects an otherwise valid file, as the C# does.
        let pe2 = format!("#PE2\n{fixture}");
        assert!(!ElrPrint.is_mine(&lines(&pe2), "a.txt"));
    }

    #[test]
    fn elr_print_loads_a_representative_fixture() {
        let source = "1 - 0 00:00:01:00 00:00:03:00 02:00\nHello\nworld\n\
                      2 - 0 00:00:04:00 00:00:06:12 02:12\nSecond\n";
        let subtitle = load_print(source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_000.0
        );
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].text, "Second");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            6_500.0
        );
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn elr_print_write_then_load_round_trip() {
        let original = Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello\nworld",
                TimeCode::new(1_000.0),
                TimeCode::new(3_000.0),
            ),
            Paragraph::new(2, "Second", TimeCode::new(4_000.0), TimeCode::new(6_500.0)),
        ]);
        let written = ElrPrint
            .to_text(&original, "print".to_string())
            .expect("the cues write");
        assert_eq!(
            written,
            "1 - 0 00:00:01:00 00:00:03:00 02:00\nHello\nworld\n\
             2 - 0 00:00:04:00 00:00:06:12 02:12\nSecond"
        );

        let reloaded = load_print(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello\nworld");
        assert_eq!(reloaded.paragraphs[1].text, "Second");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            6_500.0
        );
    }

    #[test]
    fn elr_print_empty_subtitle_writes_an_empty_document_that_loads_back() {
        let written = ElrPrint
            .to_text(&Subtitle::empty(), "empty".to_string())
            .expect("an empty subtitle writes");
        assert_eq!(written, "");

        let mut reloaded = Subtitle::empty();
        ElrPrint
            .load_subtitle(&mut reloaded, &lines(&written), "empty.txt")
            .expect("an empty document loads");
        assert!(reloaded.paragraphs.is_empty());
    }

    #[test]
    fn elr_print_malformed_input_is_an_error_without_a_panic() {
        let mut subtitle = Subtitle::empty();
        let result =
            ElrPrint.load_subtitle(&mut subtitle, &lines("garbage\nmore garbage\n"), "bad.txt");
        assert!(result.is_err());

        let result = ElrPrint.load_subtitle(
            &mut subtitle,
            &lines("1 - 0 00:00:01:00\n"),
            "truncated.txt",
        );
        assert!(result.is_err());
    }

    #[test]
    fn elr_print_duration_carries_a_full_second() {
        // 999 ms of a 0-second clock is a full frame count, so the C# carries
        // into the seconds field instead of writing 24+ frames.
        let nearly_a_second = Subtitle::new(vec![Paragraph::new(
            1,
            "carry",
            TimeCode::new(1_000.0),
            TimeCode::new(1_999.0),
        )]);
        let written = ElrPrint
            .to_text(&nearly_a_second, String::new())
            .expect("the cue writes");
        assert!(written.contains(" 01:00\n"), "{written:?}");
    }

    #[test]
    fn elr_closed_caption_detects_only_its_binary_header() {
        let fixture = elr_bytes("Hi", (0, 1, 0, 0), (0, 3, 0, 0));

        let elr = TempFile::new("captions.elr", &fixture);
        assert!(ELRStudioClosedCaption.is_mine(&[], &elr.name()));

        // The same bytes under a `.txt` name are not this format.
        let txt = TempFile::new("captions.txt", &fixture);
        assert!(!ELRStudioClosedCaption.is_mine(&[], &txt.name()));

        // A right-sized `.elr` holding ordinary SRT text fails the header.
        let srt = TempFile::new(
            "text.elr",
            &padded(b"1\n00:00:01,000 --> 00:00:02,000\nHello\n"),
        );
        assert!(!ELRStudioClosedCaption.is_mine(&[], &srt.name()));

        // The header alone is not enough: the file must pass the size window.
        let small = TempFile::new("small.elr", &fixture[..100]);
        assert!(!ELRStudioClosedCaption.is_mine(&[], &small.name()));

        assert!(!ELRStudioClosedCaption.is_mine(&[], "missing.elr"));
        assert!(!ELRStudioClosedCaption.is_mine(&[], ""));
    }

    #[test]
    fn elr_closed_caption_loads_a_representative_fixture() {
        let fixture = elr_bytes("Hi", (0, 1, 0, 0), (0, 3, 0, 0));
        let file = TempFile::new("captions.elr", &fixture);
        let mut subtitle = Subtitle::empty();
        ELRStudioClosedCaption
            .load_subtitle(&mut subtitle, &[], &file.name())
            .expect("the fixture loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hi");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_000.0
        );
        assert_eq!(subtitle.paragraphs[0].number, 1);
    }

    #[test]
    fn elr_closed_caption_to_text_refuses_like_csharp() {
        let result = ELRStudioClosedCaption.to_text(&Subtitle::empty(), "title".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn elr_closed_caption_truncated_or_garbage_input_does_not_panic() {
        // A valid header over bytes that are not a caption record.
        let mut garbage = vec![0u8; 700];
        garbage[..32].copy_from_slice(&ELR_COMPARE_BUFFER);
        garbage[32..].fill(0xFF);
        let file = TempFile::new("garbage.elr", &garbage);
        let mut subtitle = Subtitle::empty();
        assert!(
            ELRStudioClosedCaption
                .load_subtitle(&mut subtitle, &[], &file.name())
                .is_err()
        );
        assert!(!ELRStudioClosedCaption.is_mine(&[], &file.name()));

        // A caption cut off in the middle of its text record.
        let truncated = TempFile::new(
            "truncated.elr",
            &elr_bytes("Hi", (0, 1, 0, 0), (0, 3, 0, 0))[..150],
        );
        let mut subtitle = Subtitle::empty();
        let _ = ELRStudioClosedCaption.load_subtitle(&mut subtitle, &[], &truncated.name());

        // A path that does not exist is an error, not a panic.
        let mut subtitle = Subtitle::empty();
        assert!(
            ELRStudioClosedCaption
                .load_subtitle(&mut subtitle, &[], "missing.elr")
                .is_err()
        );
    }

    #[test]
    fn the_two_elr_formats_cross_reject() {
        let fixture = elr_bytes("Hi", (0, 1, 0, 0), (0, 3, 0, 0));
        let (document, _) = text::decode(&fixture);
        let elr_lines = text::split_lines(&document);
        assert!(!ElrPrint.is_mine(&elr_lines, "captions.elr"));

        let print_lines = lines("1 - 0 00:00:01:00 00:00:03:00 02:00\nHello\n");
        assert!(!ELRStudioClosedCaption.is_mine(&print_lines, "print.txt"));
        assert!(!ELRStudioClosedCaption.is_mine(&print_lines, "print.elr"));
    }
}
