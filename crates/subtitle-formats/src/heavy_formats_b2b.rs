//! Heavy subtitle formats batch B, part 2.
//!
//! Faithful Rust ports of:
//! - `PhoenixSubtitle` (`.pjs`)
//! - `PinnacleImpression` (`.txt`)
//! - `PlayCaptionsFreeEditor` (`.tmm`, read-only)
//!
//! C# reference files live in
//! `/root/Downloads/Subtitle/src/libse/SubtitleFormats/`:
//! `PhoenixSubtitle.cs`, `PinnacleImpression.cs`, `PlayCaptionsFreeEditor.cs`.
//!
//! ## Divergences and limits
//! - Writers emit [`NEWLINE`] (`\n`) where C# interpolates
//!   `Environment.NewLine`; on Linux this is identical.
//! - `PhoenixSubtitle` and `PinnacleImpression` return
//!   `FormatError::LoadFailed` when no cue could be parsed, as the rest of
//!   this crate does. C# simply leaves an empty paragraph list.
//! - `PhoenixSubtitle` decodes frame counts through `f64` instead of the C#
//!   `int` cast, so an out-of-range frame count does not wrap. Parsing the two
//!   digit groups still rejects values outside `i32`, incrementing the error
//!   counter like the C# `int.Parse` catch branch.
//! - `PlayCaptionsFreeEditor` reads the `.tmm` file and its sibling `.rtf`
//!   directly from disk, as the C# reader does; the decoded `lines` argument is
//!   ignored. File reads are capped at 16 MiB. The C# writer returns the string
//!   `"Not Implemented"`, so the Rust port refuses with
//!   `FormatError::SerializeFailed`, matching the other read-only formats.
//! - The `.rtf` sidecar is decoded as ASCII exactly like
//!   `FileUtil.ReadAllTextShared(path, Encoding.ASCII)`: bytes below `0x80`
//!   become that character and bytes at or above `0x80` become `?`. The plain
//!   text then goes through the crate's `from_rtf` port and `split_lines`.

use std::fs;
use std::io::Read;
use std::path::Path;

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{format_min_digits, time_parts};
use crate::line_format_helpers::renumber;
use crate::scc_html::remove_html_tags;
use crate::text::{DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_at, split_lines};
use crate::unknown_subtitles_a::from_rtf;
use crate::{FormatError, SubtitleFormat};

/// Read cap for the on-disk readers: far above any real subtitle sidecar and
/// matching the other capped readers in this crate.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

// ============================================================================
// PhoenixSubtitle - `.pjs`
// ============================================================================

/// Phoenix Subtitle (`.pjs`).
///
/// Reference: `PhoenixSubtitle.cs`.
#[derive(Debug)]
pub struct PhoenixSubtitle;

impl PhoenixSubtitle {
    /// Parse the C# `^(\d+),\s*(\d+),` prefix: returns the two digit groups and
    /// the remaining text after the matched comma.
    fn split_time_prefix(line: &str) -> Option<(&str, &str, &str)> {
        let bytes = line.as_bytes();
        let mut index = 0usize;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == 0 || bytes.get(index) != Some(&b',') {
            return None;
        }
        let first_end = index;
        index += 1;

        // C# `\s*`: Unicode white space, possibly empty.
        while let Some(ch) = line[index..].chars().next() {
            if ch.is_whitespace() {
                index += ch.len_utf8();
            } else {
                break;
            }
        }

        let second_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == second_start || bytes.get(index) != Some(&b',') {
            return None;
        }
        let second_end = index;
        index += 1;

        Some((
            &line[..first_end],
            &line[second_start..second_end],
            &line[index..],
        ))
    }

    /// Parse all lines the way `LoadSubtitle` does, returning paragraphs and
    /// the C# `_errorCount`.
    fn parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;

        for raw_line in lines {
            let line = raw_line.trim();

            // C# `line.Length` counts UTF-16 code units.
            if line.encode_utf16().count() < 4 {
                errors += 1;
                continue;
            }

            let Some((start_text, end_text, rest)) = Self::split_time_prefix(line) else {
                errors += 1;
                continue;
            };
            let (Ok(start_frames), Ok(end_frames)) =
                (start_text.parse::<i32>(), end_text.parse::<i32>())
            else {
                errors += 1;
                continue;
            };

            let start_ms = frames_to_milliseconds_at(start_frames as f64, DEFAULT_FRAME_RATE);
            let end_ms = frames_to_milliseconds_at(end_frames as f64, DEFAULT_FRAME_RATE);

            let rest = rest.trim();
            let trimmed = rest.trim_matches(|ch| ch == ' ' || ch == '"');
            let text = if rest.encode_utf16().count() > 2 && rest.starts_with("\"\"") {
                format!("\"{trimmed}\"")
            } else {
                trimmed.to_string()
            };
            let text = text.split('|').collect::<Vec<_>>().join(NEWLINE);

            paragraphs.push(Paragraph::new(
                paragraphs.len() as i32 + 1,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }

        (paragraphs, errors)
    }

    /// C# `MillisecondsToFrames` at the default 23.976 rate (exact NTSC clock).
    fn milliseconds_to_frames(milliseconds: f64) -> i64 {
        let frame_rate = 24000.0 / 1001.0;
        (milliseconds / (TimeCode::BASE_UNIT / frame_rate)).round() as i64
    }
}

impl SubtitleFormat for PhoenixSubtitle {
    fn extension(&self) -> &str {
        "pjs"
    }

    fn name(&self) -> &str {
        "Phoenix Subtitle"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.to_ascii_lowercase().ends_with(".pjs") {
            return false;
        }
        let (paragraphs, errors) = Self::parse(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Load failed: no Phoenix Subtitle cues found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let start = Self::milliseconds_to_frames(paragraph.start_time.total_milliseconds());
            let end = Self::milliseconds_to_frames(paragraph.end_time.total_milliseconds());
            let text = remove_html_tags(&paragraph.text, true).replace(NEWLINE, "|");
            output.push_str(&format!("{start},{end},\"{text}\"\n"));
        }
        Ok(output)
    }
}

// ============================================================================
// PinnacleImpression - `.txt`
// ============================================================================

/// Pinnacle Impression (`.txt`).
///
/// Reference: `PinnacleImpression.cs`.
#[derive(Debug)]
pub struct PinnacleImpression;

impl PinnacleImpression {
    const DASHES: &'static str = "-------------------------------------------------";

    /// Parse the C# `^\d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d ` prefix.
    /// Returns the start and end time codes plus the cue text (the C# code
    /// removes the first 23 characters and trims the rest).
    fn parse_time_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let bytes = line.as_bytes();
        if bytes.len() < 24 {
            return None;
        }
        if bytes[2] != b':' || bytes[5] != b':' || bytes[8] != b':' || bytes[11] != b' ' {
            return None;
        }
        if bytes[14] != b':' || bytes[17] != b':' || bytes[20] != b':' || bytes[23] != b' ' {
            return None;
        }

        let two_digits = |at: usize| -> Option<i64> {
            let tens = *bytes.get(at)?;
            let ones = *bytes.get(at + 1)?;
            if tens.is_ascii_digit() && ones.is_ascii_digit() {
                Some((tens - b'0') as i64 * 10 + (ones - b'0') as i64)
            } else {
                None
            }
        };

        let start = Self::decode_time_code(
            two_digits(0)?,
            two_digits(3)?,
            two_digits(6)?,
            two_digits(9)?,
        );
        let end = Self::decode_time_code(
            two_digits(12)?,
            two_digits(15)?,
            two_digits(18)?,
            two_digits(21)?,
        );
        // The prefix is 23 ASCII bytes, so byte index 23 is a char boundary
        // and is the trailing space the C# `Remove(0, match.Length - 1)` keeps
        // before trimming.
        let text = line[23..].trim().to_string();
        Some((start, end, text))
    }

    fn decode_time_code(hours: i64, minutes: i64, seconds: i64, frames: i64) -> TimeCode {
        // C# `Math.Round` without a mode uses midpoint-to-even.
        let mut milliseconds = (1000.0 / 30.0 * frames as f64).round_ties_even() as i64;
        if milliseconds > 999 {
            milliseconds = 999;
        }
        let total = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + milliseconds;
        TimeCode::new(total as f64)
    }

    fn encode_time_code(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = time_parts(time);
        // C# `(int)(time.Milliseconds / (1000.0 / 30.0))` truncates, then
        // clamps the frame field to 29.
        let mut frames = (milliseconds as f64 / (1000.0 / 30.0)) as i64;
        if frames > 29 {
            frames = 29;
        }
        format!(
            "{}:{}:{}:{}",
            format_min_digits(hours, 2),
            format_min_digits(minutes, 2),
            format_min_digits(seconds, 2),
            format_min_digits(frames, 2),
        )
    }

    fn parse(lines: &[String]) -> Vec<Paragraph> {
        let mut paragraphs: Vec<Paragraph> = Vec::new();

        for line in lines {
            if let Some((start, end, text)) = Self::parse_time_line(line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            } else if line.trim_matches('-').trim().is_empty() {
                // Skip dashes and blank lines.
            } else if !line.trim().is_empty()
                && let Some(paragraph) = paragraphs.last_mut()
            {
                if paragraph.text.is_empty() {
                    paragraph.text = line.clone();
                } else {
                    paragraph.text.push_str(NEWLINE);
                    paragraph.text.push_str(line);
                }
            }
        }

        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        paragraphs
    }
}

impl SubtitleFormat for PinnacleImpression {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Pinnacle Impression"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !lines
            .iter()
            .any(|line| line.contains("#INPOINT OUTPOINT PATH"))
        {
            return false;
        }
        !Self::parse(lines).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = Self::parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "Load failed: no Pinnacle Impression cues found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(Self::DASHES);
        output.push('\n');
        output.push_str("#INPOINT OUTPOINT PATH\n");
        output.push_str(Self::DASHES);
        output.push('\n');

        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{} {} {}\n",
                Self::encode_time_code(&paragraph.start_time),
                Self::encode_time_code(&paragraph.end_time),
                remove_html_tags(&paragraph.text, false),
            ));
        }

        output.push_str(Self::DASHES);
        output.push('\n');
        Ok(output)
    }
}

// ============================================================================
// PlayCaptionsFreeEditor - `.tmm`
// ============================================================================

/// Play Captions FreeEditor (`.tmm`), read-only.
///
/// Reference: `PlayCaptionsFreeEditor.cs`. The C# `ToText` returns the string
/// `"Not Implemented"`, so this port refuses to write.
#[derive(Debug)]
pub struct PlayCaptionsFreeEditor;

impl PlayCaptionsFreeEditor {
    /// The C# `Path.GetExtension` result (dot included when present).
    fn file_extension(file_name: &str) -> &str {
        let Some(segment) = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
        else {
            return "";
        };
        match segment.rfind('.') {
            Some(index) if index + 1 < segment.len() => &segment[index..],
            _ => "",
        }
    }

    /// The C# `Path.GetFileNameWithoutExtension` result for the last path
    /// segment.
    fn file_stem(file_name: &str) -> String {
        let Some(segment) = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
        else {
            return String::new();
        };
        match segment.rfind('.') {
            Some(index) => segment[..index].to_string(),
            None => segment.to_string(),
        }
    }

    fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
        let file = fs::File::open(path)?;
        let mut reader = file.take(MAX_FILE_BYTES);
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

    /// Read the 26-byte time-code records from a `.tmm` file.
    fn read_time_codes(
        path: &Path,
        paragraphs: &mut Vec<Paragraph>,
        errors: &mut usize,
    ) -> std::io::Result<()> {
        let file = fs::File::open(path)?;
        let mut reader = file.take(MAX_FILE_BYTES);
        loop {
            let mut record = [0u8; 26];
            match reader.read_exact(&mut record) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(error),
            }

            if record[24] == 13 && record[25] == 10 {
                let start_frames =
                    record[0] as f64 + record[1] as f64 * 255.0 + record[2] as f64 * 255.0 * 255.0;
                let end_frames =
                    record[4] as f64 + record[5] as f64 * 255.0 + record[6] as f64 * 255.0 * 255.0;
                paragraphs.push(Paragraph::new(
                    paragraphs.len() as i32 + 1,
                    String::new(),
                    TimeCode::new(frames_to_milliseconds_at(start_frames, DEFAULT_FRAME_RATE)),
                    TimeCode::new(frames_to_milliseconds_at(end_frames, DEFAULT_FRAME_RATE)),
                ));
            } else {
                *errors += 1;
            }
        }

        while paragraphs
            .last()
            .is_some_and(|paragraph| paragraph.end_time.total_milliseconds().abs() < 0.001)
        {
            paragraphs.pop();
        }
        Ok(())
    }

    fn read_texts(path: &Path) -> std::io::Result<Vec<String>> {
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let bytes = Self::read_capped(path)?;
        // `Encoding.ASCII` maps bytes below 0x80 to that character and
        // replaces every byte at or above 0x80 with '?'.
        let rtf: String = bytes
            .iter()
            .map(|&byte| if byte < 0x80 { byte as char } else { '?' })
            .collect();
        let plain = from_rtf(&rtf);
        Ok(split_lines(&plain))
    }

    fn fill_texts(paragraphs: &mut [Paragraph], lines: &[String], errors: &mut usize) {
        let mut counter = 0usize;
        let mut buffer = String::new();
        for line in lines {
            if line.is_empty() {
                if !buffer.is_empty() {
                    if counter < paragraphs.len() {
                        paragraphs[counter].text = buffer.trim().to_string();
                        counter += 1;
                        buffer.clear();
                    } else {
                        *errors += 1;
                    }
                }
            } else {
                buffer.push_str(line);
                buffer.push('\n');
            }
        }
    }

    /// Parse the `.tmm` file named by `file_name`, mirroring `LoadSubtitle`'s
    /// side effects: paragraphs from the binary records plus text from the
    /// sibling `.rtf`, and the accumulated error count.
    fn parse_file(file_name: &str) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;

        if file_name.is_empty() {
            return (paragraphs, errors);
        }
        let path = Path::new(file_name);
        if !path.is_file() || !Self::file_extension(file_name).eq_ignore_ascii_case(".tmm") {
            return (paragraphs, errors);
        }

        if Self::read_time_codes(path, &mut paragraphs, &mut errors).is_ok()
            && let Some(parent) = path.parent()
        {
            let sidecar = parent.join(format!("{}.rtf", Self::file_stem(file_name)));
            if let Ok(texts) = Self::read_texts(&sidecar) {
                Self::fill_texts(&mut paragraphs, &texts, &mut errors);
            }
        }

        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        (paragraphs, errors)
    }
}

impl SubtitleFormat for PlayCaptionsFreeEditor {
    fn extension(&self) -> &str {
        "tmm"
    }

    fn name(&self) -> &str {
        "Play Captions FreeEditor"
    }

    fn is_mine(&self, _lines: &[String], file_name: &str) -> bool {
        let (paragraphs, errors) = Self::parse_file(file_name);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = Self::parse_file(file_name);
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Play Captions FreeEditor is a read-only format - cannot write".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    // ========================================================================
    // PhoenixSubtitle
    // ========================================================================

    const PHOENIX_FIXTURE: &str = "2447,   2513, \"You should come to the Drama Club, too.\"\n2513,   2594, \"Yeah. The Drama Club is worried|that you haven't been coming.\"\n2603,   2675, \"I see. Sorry, I'll drop by next time.\"";

    #[test]
    fn phoenix_metadata_and_detection() {
        assert_eq!(PhoenixSubtitle.extension(), "pjs");
        assert_eq!(PhoenixSubtitle.name(), "Phoenix Subtitle");
        assert!(PhoenixSubtitle.is_mine(&lines(PHOENIX_FIXTURE), "movie.pjs"));
        assert!(PhoenixSubtitle.is_mine(&lines(PHOENIX_FIXTURE), "MOVIE.PJS"));
        // The extension gate rejects another extension even for valid cues.
        assert!(!PhoenixSubtitle.is_mine(&lines(PHOENIX_FIXTURE), "movie.txt"));
        assert!(!PhoenixSubtitle.is_mine(&lines(PHOENIX_FIXTURE), ""));
        // More failed lines than cues loses detection.
        assert!(!PhoenixSubtitle.is_mine(&[], "movie.pjs"));
        assert!(!PhoenixSubtitle.is_mine(&lines("not a cue"), "movie.pjs"));
    }

    #[test]
    fn phoenix_load_parses_times_text_and_quotes() {
        let mut subtitle = Subtitle::empty();
        PhoenixSubtitle
            .load_subtitle(&mut subtitle, &lines(PHOENIX_FIXTURE), "movie.pjs")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);

        let first = &subtitle.paragraphs[0];
        assert_eq!(first.number, 1);
        assert_eq!(first.start_time.total_milliseconds(), 102_060.0);
        assert_eq!(first.end_time.total_milliseconds(), 104_813.0);
        assert_eq!(first.text, "You should come to the Drama Club, too.");

        let second = &subtitle.paragraphs[1];
        assert_eq!(second.number, 2);
        assert_eq!(second.start_time.total_milliseconds(), 104_813.0);
        assert_eq!(second.end_time.total_milliseconds(), 108_191.0);
        assert_eq!(
            second.text,
            "Yeah. The Drama Club is worried\nthat you haven't been coming."
        );

        let third = &subtitle.paragraphs[2];
        assert_eq!(third.number, 3);
        assert_eq!(third.start_time.total_milliseconds(), 108_567.0);
        assert_eq!(third.end_time.total_milliseconds(), 111_570.0);
        assert_eq!(third.text, "I see. Sorry, I'll drop by next time.");
    }

    #[test]
    fn phoenix_load_quote_rule_and_error_lines() {
        let fixture = [
            "1, 2, \"\"quoted\"\"",
            "3,4,  \"plain\"  ",
            "5, 6, \"\"",
            "7, 8, \"\"\"",
            "bad",
            "99999999999999999999, 2, overflow",
            "9, 10, trailing|pipe|",
        ]
        .map(str::to_string);
        let (paragraphs, errors) = PhoenixSubtitle::parse(&fixture);
        // Two invalid lines: \"bad\" is shorter than four UTF-16 units; the
        // overflow is outside i32 in the C# int.Parse call.
        assert_eq!(errors, 2);
        assert_eq!(paragraphs.len(), 5);
        assert_eq!(paragraphs[0].text, "\"quoted\"");
        assert_eq!(paragraphs[1].text, "plain");
        assert_eq!(paragraphs[2].text, "");
        assert_eq!(paragraphs[3].text, "\"\"");
        assert_eq!(paragraphs[4].text, "trailing\npipe\n");
        assert_eq!(paragraphs[4].number, 5);

        // No cues: the crate convention returns LoadFailed.
        let mut subtitle = Subtitle::empty();
        assert!(matches!(
            PhoenixSubtitle.load_subtitle(&mut subtitle, &lines("junk"), "a.pjs"),
            Err(FormatError::LoadFailed(_))
        ));

        // Emoji: four UTF-16 code units (two surrogates per emoji) passes the
        // length check even though it is only two scalar values.
        let (paragraphs, errors) = PhoenixSubtitle::parse(&["😀😀".to_string()]);
        assert_eq!(paragraphs.len(), 0);
        assert_eq!(errors, 1);
        let (paragraphs, errors) = PhoenixSubtitle::parse(&["😀😀,".to_string()]);
        assert_eq!(paragraphs.len(), 0);
        assert_eq!(errors, 1);
    }

    #[test]
    fn phoenix_write_round_trip_and_html_stripping() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello <i>world</i>\n{\\i1}Again{\\i0}",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let text = PhoenixSubtitle.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            text, "24,96,\"Hello world|Again\"\n",
            "HTML and SSA tags are stripped and line breaks become pipes"
        );

        let mut read_back = Subtitle::empty();
        PhoenixSubtitle
            .load_subtitle(&mut read_back, &lines(text.trim_end()), "x.pjs")
            .unwrap();
        assert_eq!(read_back.paragraphs.len(), 1);
        assert_eq!(read_back.paragraphs[0].text, "Hello world\nAgain");
        assert_eq!(
            read_back.paragraphs[0].start_time.total_milliseconds(),
            1_001.0
        );
        assert_eq!(
            read_back.paragraphs[0].end_time.total_milliseconds(),
            4_004.0
        );

        // Hostile frame values do not panic and still emit a cue.
        let mut huge = Subtitle::empty();
        huge.paragraphs.push(Paragraph::new(
            1,
            "x",
            TimeCode::new(9_999_999_999.0),
            TimeCode::new(-5_000.0),
        ));
        assert!(PhoenixSubtitle.to_text(&huge, String::new()).is_ok());
    }

    // ========================================================================
    // PinnacleImpression
    // ========================================================================

    const PINNACLE_FIXTURE: &str = "-------------------------------------------------\n#INPOINT OUTPOINT PATH\n-------------------------------------------------\n00:03:15:22 00:03:23:10 This is line one.\nThis is line two.\n00:00:00:00 00:00:01:00 on same line\n-------------------------------------------------";

    #[test]
    fn pinnacle_metadata_and_detection() {
        assert_eq!(PinnacleImpression.extension(), "txt");
        assert_eq!(PinnacleImpression.name(), "Pinnacle Impression");
        assert_eq!(PinnacleImpression::DASHES.len(), 49);
        assert!(PinnacleImpression.is_mine(&lines(PINNACLE_FIXTURE), "movie.txt"));
        // The marker is required, and so is at least one cue.
        assert!(
            !PinnacleImpression.is_mine(&lines("00:03:15:22 00:03:23:10 no marker"), "movie.txt")
        );
        assert!(!PinnacleImpression.is_mine(
            &lines("#INPOINT OUTPOINT PATH\n-------------------------------------------------"),
            "movie.txt"
        ));
        assert!(!PinnacleImpression.is_mine(
            &lines("-------------------------------------------------\n#INPOINT OUTPOINT PATH"),
            "movie.txt"
        ));
    }

    #[test]
    fn pinnacle_load_parses_times_and_continuations() {
        let mut subtitle = Subtitle::empty();
        PinnacleImpression
            .load_subtitle(&mut subtitle, &lines(PINNACLE_FIXTURE), "movie.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);

        let first = &subtitle.paragraphs[0];
        assert_eq!(first.number, 1);
        assert_eq!(first.start_time.total_milliseconds(), 195_733.0);
        assert_eq!(first.end_time.total_milliseconds(), 203_333.0);
        assert_eq!(first.text, "This is line one.\nThis is line two.");

        let second = &subtitle.paragraphs[1];
        assert_eq!(second.number, 2);
        assert_eq!(second.start_time.total_milliseconds(), 0.0);
        assert_eq!(second.end_time.total_milliseconds(), 1_000.0);
        assert_eq!(second.text, "on same line");

        // Continuation raw lines are kept untouched, and a time line with
        // empty text is appended directly by the next non-empty line.
        let fixture = [
            "00:00:00:00 00:00:01:00 ".to_string(),
            "  indented line ".to_string(),
            "****".to_string(),
            "---".to_string(),
            "00:00:02:00 00:00:03:00 last".to_string(),
            "   ".to_string(),
        ];
        let paragraphs = PinnacleImpression::parse(&fixture);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text, "  indented line \n****");
        assert_eq!(paragraphs[1].text, "last");

        let mut subtitle = Subtitle::empty();
        assert!(matches!(
            PinnacleImpression.load_subtitle(
                &mut subtitle,
                &lines("#INPOINT OUTPOINT PATH\n----------------"),
                "a.txt"
            ),
            Err(FormatError::LoadFailed(_))
        ));
    }

    #[test]
    fn pinnacle_write_format_and_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello <i>world</i>\nline two",
            TimeCode::new(1_000.0),
            TimeCode::new(4_000.0),
        ));
        let written = PinnacleImpression
            .to_text(&subtitle, String::new())
            .unwrap();
        assert_eq!(
            written,
            "-------------------------------------------------\n#INPOINT OUTPOINT PATH\n-------------------------------------------------\n00:00:01:00 00:00:04:00 Hello world\nline two\n-------------------------------------------------\n"
        );

        let reloaded = PinnacleImpression::parse(&lines(written.trim_end()));
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].text, "Hello world\nline two");
        assert_eq!(reloaded[0].start_time.total_milliseconds(), 1_000.0);
        assert_eq!(reloaded[0].end_time.total_milliseconds(), 4_000.0);

        // SSA tags are not removed: Pinnacle calls RemoveHtmlTags without
        // alsoSsaTags.
        let mut ssa = Subtitle::empty();
        ssa.paragraphs.push(Paragraph::new(
            1,
            "{\\i1}Hi{\\i0}",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        ));
        let ssa_text = PinnacleImpression.to_text(&ssa, String::new()).unwrap();
        assert!(ssa_text.contains("{\\i1}Hi{\\i0}"));

        // EncodeTimeCode uses C# truncation and 2-digit zero padding.
        assert_eq!(
            PinnacleImpression::encode_time_code(&TimeCode::new(1_000.0)),
            "00:00:01:00"
        );
        assert_eq!(
            PinnacleImpression::encode_time_code(&TimeCode::new(100_000_000.0)),
            "27:46:40:00"
        );
        assert_eq!(
            PinnacleImpression::decode_time_code(1, 2, 3, 30).total_milliseconds(),
            3_723_999.0,
            "frame 30 rounds to 1000 ms and is clamped to 999"
        );
    }

    // ========================================================================
    // PlayCaptionsFreeEditor
    // ========================================================================

    /// A uniquely named directory removed on drop.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "subtitle-formats-playcaptions-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("the temp dir creates");
            Self { path }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }

        fn name(&self, name: &str) -> String {
            self.file(name).to_string_lossy().into_owned()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// One 26-byte `.tmm` record with base-255 frame fields.
    fn record(start_frames: i64, end_frames: i64) -> [u8; 26] {
        let mut bytes = [0u8; 26];
        bytes[0] = (start_frames % 255) as u8;
        bytes[1] = ((start_frames / 255) % 255) as u8;
        bytes[2] = ((start_frames / (255 * 255)) % 255) as u8;
        bytes[3] = 0x5A;
        bytes[4] = (end_frames % 255) as u8;
        bytes[5] = ((end_frames / 255) % 255) as u8;
        bytes[6] = ((end_frames / (255 * 255)) % 255) as u8;
        for byte in &mut bytes[7..24] {
            *byte = 0xA5;
        }
        bytes[24] = 13;
        bytes[25] = 10;
        bytes
    }

    #[test]
    fn playcaptions_metadata_and_writer_refusal() {
        assert_eq!(PlayCaptionsFreeEditor.extension(), "tmm");
        assert_eq!(PlayCaptionsFreeEditor.name(), "Play Captions FreeEditor");
        match PlayCaptionsFreeEditor.to_text(&Subtitle::empty(), String::new()) {
            Err(FormatError::SerializeFailed(message)) => {
                assert!(message.contains("read-only"));
            }
            other => panic!("expected SerializeFailed refusal, got {other:?}"),
        }
        // Missing file and empty name are harmless and not detected.
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], ""));
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], "does-not-exist.tmm"));
        let mut subtitle = Subtitle::empty();
        assert!(
            PlayCaptionsFreeEditor
                .load_subtitle(&mut subtitle, &[], "does-not-exist.tmm")
                .is_ok()
        );
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn playcaptions_loads_binary_records_and_rtf_sidecar() {
        let dir = TempDir::new();
        let tmm = dir.file("sample.tmm");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&record(24, 96));
        bytes.extend_from_slice(&record(48, 120));
        std::fs::write(&tmm, &bytes).expect("the tmm fixture writes");
        std::fs::write(
            dir.file("sample.rtf"),
            "{\\rtf1 Hello world\\par\\par Goodbye world\\par\\par}",
        )
        .expect("the rtf fixture writes");

        let name = dir.name("sample.tmm");
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &["ignored".to_string()], &name)
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);

        let first = &subtitle.paragraphs[0];
        assert_eq!(first.number, 1);
        assert_eq!(first.start_time.total_milliseconds(), 1_001.0);
        assert_eq!(first.end_time.total_milliseconds(), 4_004.0);
        assert_eq!(first.text, "Hello world");

        let second = &subtitle.paragraphs[1];
        assert_eq!(second.number, 2);
        assert_eq!(second.start_time.total_milliseconds(), 2_002.0);
        assert_eq!(second.end_time.total_milliseconds(), 5_005.0);
        assert_eq!(second.text, "Goodbye world");

        assert!(PlayCaptionsFreeEditor.is_mine(&[], &name));
        // Extension comparison is case-insensitive.
        let upper = dir.file("SAMPLE2.TMM");
        std::fs::write(&upper, record(24, 96)).expect("the upper fixture writes");
        assert!(PlayCaptionsFreeEditor.is_mine(&[], &dir.name("SAMPLE2.TMM")));
    }

    #[test]
    fn playcaptions_base255_fields_ignore_unknown_bytes_and_pop_zero_end() {
        let dir = TempDir::new();
        let tmm = dir.file("base.tmm");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&record(70_000, 96));
        std::fs::write(&tmm, &bytes).expect("fixture writes");
        let name = dir.name("base.tmm");

        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &name)
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            frames_to_milliseconds_at(70_000.0, DEFAULT_FRAME_RATE)
        );
        assert_eq!(subtitle.paragraphs[0].text, "");

        // A trailing cue with end time zero is removed (C# while loop), while
        // a non-final zero-end cue stays when a later cue has an end time.
        let pop = dir.file("pop.tmm");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&record(24, 0));
        bytes.extend_from_slice(&record(48, 0));
        std::fs::write(&pop, &bytes).expect("fixture writes");
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &dir.name("pop.tmm"))
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], &dir.name("pop.tmm")));

        let keep = dir.file("keep.tmm");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&record(24, 0));
        bytes.extend_from_slice(&record(48, 96));
        std::fs::write(&keep, &bytes).expect("fixture writes");
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &dir.name("keep.tmm"))
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 0.0);
    }

    #[test]
    fn playcaptions_errors_partial_records_and_overflow_text() {
        let dir = TempDir::new();
        // One bad record and one valid record: paragraph count equals error
        // count, so IsMine (paragraphs > errors) is false, while loading still
        // returns the valid cue.
        let mixed = dir.file("mixed.tmm");
        let mut bytes = vec![0u8; 26];
        bytes[24] = 0;
        bytes[25] = 0;
        bytes.extend_from_slice(&record(24, 96));
        std::fs::write(&mixed, &bytes).expect("fixture writes");
        let name = dir.name("mixed.tmm");
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], &name));
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &name)
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);

        // A trailing partial record does not count as an error.
        let partial = dir.file("partial.tmm");
        let mut bytes = record(24, 96).to_vec();
        bytes.extend_from_slice(&[1, 2, 3, 4]);
        std::fs::write(&partial, &bytes).expect("fixture writes");
        let name = dir.name("partial.tmm");
        assert!(PlayCaptionsFreeEditor.is_mine(&[], &name));
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &name)
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);

        // Sidecar overflow (more text blocks than cues) increments the error
        // count; 1 paragraph and 1 error is no longer detected.
        let overflow = dir.file("overflow.tmm");
        std::fs::write(&overflow, record(24, 96)).expect("fixture writes");
        std::fs::write(
            dir.file("overflow.rtf"),
            "{\\rtf1 one\\par\\par two\\par\\par}",
        )
        .expect("rtf writes");
        let name = dir.name("overflow.tmm");
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], &name));
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &name)
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "one");

        // ASCII decoding maps bytes >= 0x80 to '?'.
        let ascii = dir.file("ascii.tmm");
        std::fs::write(&ascii, record(24, 96)).expect("fixture writes");
        let mut rtf = b"{\\rtf1 caf".to_vec();
        rtf.push(0xE9);
        rtf.extend_from_slice(b"\\par\\par}");
        std::fs::write(dir.file("ascii.rtf"), &rtf).expect("rtf writes");
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &dir.name("ascii.tmm"))
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "caf?");

        // Extension gate: a valid file with another extension is ignored.
        let wrong = dir.file("wrong.bin");
        std::fs::write(&wrong, record(24, 96)).expect("fixture writes");
        let name = dir.name("wrong.bin");
        assert!(!PlayCaptionsFreeEditor.is_mine(&[], &name));
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &name)
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());

        // Missing sidecar leaves the cue text empty; loading still succeeds.
        let lonely = dir.file("lonely.tmm");
        std::fs::write(&lonely, record(24, 96)).expect("fixture writes");
        let mut subtitle = Subtitle::empty();
        PlayCaptionsFreeEditor
            .load_subtitle(&mut subtitle, &[], &dir.name("lonely.tmm"))
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "");
        assert!(PlayCaptionsFreeEditor.is_mine(&[], &dir.name("lonely.tmm")));
    }

    #[test]
    fn playcaptions_path_helpers_match_csharp() {
        assert_eq!(PlayCaptionsFreeEditor::file_extension("a/b/c.tmm"), ".tmm");
        assert_eq!(PlayCaptionsFreeEditor::file_extension("c.TMM"), ".TMM");
        assert_eq!(PlayCaptionsFreeEditor::file_extension(".tmm"), ".tmm");
        assert_eq!(PlayCaptionsFreeEditor::file_extension("noext"), "");
        assert_eq!(PlayCaptionsFreeEditor::file_extension("trailing."), "");
        assert_eq!(PlayCaptionsFreeEditor::file_stem("a/b/c.tmm"), "c");
        assert_eq!(PlayCaptionsFreeEditor::file_stem("a.b.tmm"), "a.b");
        assert_eq!(PlayCaptionsFreeEditor::file_stem(".tmm"), "");
        assert_eq!(PlayCaptionsFreeEditor::file_stem("noext"), "noext");
    }
}
