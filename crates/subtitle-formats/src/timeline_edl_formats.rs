//! Wave 15 format pack C: Timeline (THE MOVIE TITRE EDITOR) ascii/footage/mvt,
//! the two CMX3600 EDL flavours (generic EDL and DaVinci Resolve marker EDL),
//! QubeMasterPro import, Ultech 1.30 captions, MediaTransData XML,
//! Image Logic Autocaption RTF, Kanopy HTML, MacSub and Karaoke CDG Creator text.
//!
//! C# references (`Subtitle/src/libse/SubtitleFormats/`):
//! - `TimelineAscii.cs` (`TimeLineAscii`), `TimelineFootageAscii.cs`
//!   (`TimeLineFootageAscii`), `TimelineMvt.cs` (`TimeLineMvt`)
//! - `DaVinciResolveMarkerEdl.cs`, `Edl.cs`, `QubeMasterImport.cs`
//! - `Ultech130.cs`, `MediaTransData.cs`, `ImageLogicAutocaption.cs`
//! - `KanopyHtml.cs`, `MacSub.cs`, `KaraokeCdgCreatorText.cs`
//!
//! # Documented divergences / limits
//!
//! - The C# `LoadSubtitle` implementations take decoded `lines` for every
//!   format except the three Timeline readers and `Ultech130`, which re-read
//!   the raw file from disk (`File.ReadAllBytes(fileName)`). This crate's text
//!   trait only receives decoded lines, so the Timeline ascii readers take
//!   their lines as given: the C# code splits the file on bare CR (`\r`) bytes
//!   and treats the first byte of every text line as a language code
//!   (0xB3 = windows-1251, 0xB1 = windows-1257, anything else windows-1252)
//!   whose code-page decoding happens there. Here the caller has already
//!   decoded the bytes, so the port drops the first *character* of each text
//!   line as the language marker and keeps the rest, including the C#
//!   first-line/second-line code consistency error counting. The byte-exact
//!   code-page selection is not reproducible from `&str` lines.
//! - `TimelineMvt` and `Ultech130` are binary formats and live in
//!   `BinarySubtitleFormat` / `BinaryFormatRegistry`. Their C# `ToText`
//!   returns `string.Empty` / `"Not supported!"` (Ultech writes through a
//!   separate static `Save`), Timeline is load-only, Ultech is read/write.
//! - Frame-based time codes convert at the crate default 23.976 fps
//!   ([`crate::text::DEFAULT_FRAME_RATE`]) with the exact NTSC rate, standing
//!   in for the C# `Configuration.Settings.General.CurrentFrameRate`.
//!   DaVinci's `FCM:` header therefore always reads `DROP FRAME` here.
//! - `HtmlUtil.RemoveHtmlTags(text, alsoSsaTags)` is approximated with
//!   [`crate::text::strip_html_tags`] plus [`crate::text::remove_ssa_tags`] when
//!   the C# flag asks for SSA removal; the crate-wide line-break convention is
//!   `"\n"` ([`crate::text::NEWLINE`]).
//! - Settings constants fixed at the libse defaults
//!   (`MinimumMillisecondsBetweenLines = 24`, `SubtitleMaximumDisplayMilliseconds
//!   = 8000`, reading speed 14.7 cps for `GetOptimalDisplayMilliseconds`).
//! - `ImageLogicAutocaption` needs an RTF reader/writer. `FromRtf`/`ToRtf` are
//!   ported as a small RTF subset: groups, destination groups (`\fonttbl`,
//!   `\*\...`), `\par`/`\line`/`\tab`, `\'hh` (windows-1252) and `\uN` text.
//!   Layout/alignment control words are ignored, as they carry no cue text.
//! - `MediaTransData` output is built from the C# template text with the
//!   paragraph nodes inserted as text (XML-escaped), instead of an
//!   `XmlDocument` round trip; the reader is a small bounds-checked scanner
//!   over `<DataN>` blocks rather than a strict XML parser, so malformed XML
//!   yields skipped cues instead of a whole-document failure.
//! - Ultech record lengths are single bytes in the C# writer too, so cues
//!   whose encoded text overflows one byte truncate exactly like C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_at, frames_to_milliseconds_max_999,
    is_integer, optimal_display_milliseconds, remove_ssa_tags, split_lines, strip_html_tags,
};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

/// libse `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_MS_BETWEEN_LINES: f64 = 24.0;
/// libse `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MILLISECONDS: f64 = 8000.0;
/// Reading speed `Utilities.GetOptimalDisplayMilliseconds` falls back to.
const OPTIMAL_CPS: f64 = 14.7;

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// The exact NTSC rate for `value`, or `value` itself - the C#
/// `SubtitleFormat.GetFrameForCalculation` rule `text.rs` also applies.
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

/// The C# `SubtitleFormat.MillisecondsToFrames` (no clamp) at the default rate.
fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    (milliseconds * exact_frame_rate(DEFAULT_FRAME_RATE) / TimeCode::BASE_UNIT).round() as i64
}

/// The C# `SubtitleFormat.FramesToMilliseconds` at the default rate.
fn frames_to_milliseconds(frames: f64) -> f64 {
    frames_to_milliseconds_at(frames, DEFAULT_FRAME_RATE)
}

/// `DecodeTimeCodeFramesFourParts`: `hh:mm:ss:ff` parts to a `TimeCode`.
fn decode_frames_four_parts(parts: &[i64]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let total = (parts[0] as f64 * 3600.0 + parts[1] as f64 * 60.0 + parts[2] as f64) * 1000.0
        + frames_to_milliseconds_max_999(parts[3] as f64);
    total.is_finite().then(|| TimeCode::new(total))
}

/// Split a time-code string on `separators` (dropping empty fields) and parse
/// each field as an integer.
fn int_parts(value: &str, separators: &[char]) -> Option<Vec<i64>> {
    let mut parts = Vec::new();
    for field in value.split(|c| separators.contains(&c)) {
        if field.is_empty() {
            continue;
        }
        parts.push(field.trim().parse::<i64>().ok()?);
    }
    Some(parts)
}

/// Decode `hh:mm:ss:ff`-style text with the given separator set.
fn decode_frames_text(value: &str, separators: &[char]) -> Option<TimeCode> {
    decode_frames_four_parts(&int_parts(value, separators)?)
}

/// The C# `EncodeTimeCode` every EDL-family writer shares:
/// `hh:mm:ss:ff` with `MillisecondsToFramesMaxFrameRate` on the ms part.
fn encode_time_code(time: &TimeCode, frame_separator: char) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}{frame_separator}{frames:02}")
}

/// The C# `TimeCode.ToHHMMSSFF`: round against the nominal rate and carry a
/// rounded-up full frame into the next second.
fn encode_hhmmssff(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        format!(
            "{:02}:{:02}:{:02}:00",
            total_seconds / 3600,
            (total_seconds / 60) % 60,
            total_seconds % 60
        )
    } else {
        let frame_component = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frame_component:02}")
    }
}

/// `HtmlUtil.RemoveHtmlTags(text, alsoSsaTags)` approximation used crate-wide.
fn strip_tags(text: &str, also_ssa_tags: bool) -> String {
    if text.chars().count() < 3 {
        return text.to_string();
    }
    let no_ssa = if also_ssa_tags {
        remove_ssa_tags(text, true, false)
    } else {
        text.to_string()
    };
    strip_html_tags(&no_ssa)
}

/// The C# `Utilities.GetNumberOfLines`: `SplitToLines` count (empty text = 1).
fn count_lines(text: &str) -> usize {
    split_lines(text).len()
}

/// True when `line` is exactly two digits, colon, two digits, colon, two
/// digits, then `separator`, then two digits - the regex shapes the EDL
/// readers and QubeMaster share.
fn is_smpte_shape(line: &str, separator: char) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() != 11 {
        return false;
    }
    let digit = |index: usize| bytes[index].is_ascii_digit();
    digit(0)
        && digit(1)
        && bytes[2] == b':'
        && digit(3)
        && digit(4)
        && bytes[5] == b':'
        && digit(6)
        && digit(7)
        && (bytes[8] == b':' || (bytes[8] as char) == separator)
        && digit(9)
        && digit(10)
}

// ===========================================================================
// Timeline ascii / footage ascii - load-only text readers
// ===========================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimelineExpecting {
    Number,
    TimeStart,
    TimeEnd,
    Text,
}

/// `HH:MM:SS.FF` (Timeline ascii) at the default frame rate.
fn timeline_ascii_time(line: &str) -> Option<TimeCode> {
    if !is_smpte_shape(line, '.') || line.as_bytes()[8] != b'.' {
        return None;
    }
    decode_frames_text(line, &[':', '.'])
}

/// `   41,10` (footage) - `C# DecodeTimeCode`: `16*a + b*16/24` frames.
fn timeline_footage_time(line: &str) -> Option<TimeCode> {
    let trimmed = line.trim_start();
    let (whole, fraction) = trimmed.split_once(',')?;
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() != 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let frames16: i64 = whole.parse().ok()?;
    let frames: i64 = fraction.parse().ok()?;
    Some(TimeCode::new(frames_to_milliseconds(
        16.0 * frames16 as f64 + frames as f64 * 16.0 / 24.0,
    )))
}

/// Shared port of `TimeLineAscii.LoadSubtitle` / `TimeLineFootageAscii`.
/// Returns the cues and the C# error count (bad times, inconsistent language
/// codes, over-long text).
fn parse_timeline(lines: &[String], footage: bool) -> (Vec<Paragraph>, usize) {
    let parse_time = if footage {
        timeline_footage_time
    } else {
        timeline_ascii_time
    };
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut expecting = TimelineExpecting::Number;
    let mut current: Option<Paragraph> = None;
    let mut first_line_code: Option<char> = None;
    let mut second_line_code: Option<char> = None;

    for line in lines {
        if line.ends_with('.') && is_integer(line.trim_end_matches('.')) {
            if let Some(p) = current.take()
                && !p.text.is_empty()
            {
                paragraphs.push(p);
            }
            current = Some(Paragraph::new(
                0,
                String::new(),
                TimeCode::new(0.0),
                TimeCode::new(0.0),
            ));
            expecting = TimelineExpecting::TimeStart;
            continue;
        }

        let expecting_time = matches!(
            expecting,
            TimelineExpecting::TimeStart | TimelineExpecting::TimeEnd
        );
        if expecting_time && let Some(paragraph) = current.as_mut() {
            if let Some(tc) = parse_time(line) {
                if expecting == TimelineExpecting::TimeStart {
                    paragraph.start_time = tc;
                    expecting = TimelineExpecting::TimeEnd;
                } else {
                    paragraph.end_time = tc;
                    expecting = TimelineExpecting::Text;
                }
                continue;
            }
            // A time-shaped line that does not decode is an error the C#
            // state machine also records (regex match, bad parts). Lines that
            // are not time-shaped at all silently fall through in C#.
            let time_shaped = if footage {
                timeline_footage_time(line).is_some()
                    || line.trim_start().split_once(',').is_some_and(|(a, b)| {
                        !a.is_empty()
                            && a.bytes().all(|c| c.is_ascii_digit())
                            && b.len() == 2
                            && b.bytes().all(|c| c.is_ascii_digit())
                    })
            } else {
                is_smpte_shape(line, '.') && line.as_bytes()[8] == b'.'
            };
            if time_shaped {
                errors += 1;
                expecting = TimelineExpecting::Number;
                continue;
            }
        }

        if expecting == TimelineExpecting::Text
            && let Some(paragraph) = current.as_mut()
        {
            let mut chars = line.chars();
            let Some(code) = chars.next() else {
                continue;
            };
            if line.chars().count() <= 1 {
                continue;
            }
            let mut text = chars.collect::<String>().trim().to_string();
            if let Some(rest) = text.strip_prefix('#') {
                text = format!("<i>{rest}</i>");
            }
            let joined = if paragraph.text.is_empty() {
                text
            } else {
                format!("{}{NEWLINE}{text}", paragraph.text)
            };
            paragraph.text = joined.trim().to_string();
            if paragraph.text.chars().count() > 2000 {
                errors += 100;
                break;
            }
            if paragraph.text.contains(NEWLINE) {
                if second_line_code.is_none() {
                    second_line_code = Some(code);
                }
                if second_line_code != Some(code) {
                    errors += 1;
                }
            } else {
                if first_line_code.is_none() {
                    first_line_code = Some(code);
                }
                if first_line_code != Some(code) {
                    errors += 1;
                }
            }
        }
    }
    if let Some(p) = current
        && !p.text.is_empty()
    {
        paragraphs.push(p);
    }
    (paragraphs, errors)
}

fn ends_with_extension(file_name: &str, extension: &str) -> bool {
    file_name
        .to_ascii_lowercase()
        .ends_with(&format!(".{extension}"))
}

/// Timeline ascii (.asc) - C# `TimeLineAscii`. Load-only.
#[derive(Debug, Default)]
pub struct TimelineAscii;

impl SubtitleFormat for TimelineAscii {
    fn extension(&self) -> &str {
        "asc"
    }

    fn name(&self) -> &str {
        "Timeline ascii"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        ends_with_extension(file_name, "asc") && {
            let (paragraphs, errors) = parse_timeline(lines, false);
            paragraphs.len() > errors
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_timeline(lines, false);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Timeline ascii export is not implemented".to_string(),
        ))
    }
}

/// Timeline footage ascii (.asc) - C# `TimeLineFootageAscii`. Load-only.
#[derive(Debug, Default)]
pub struct TimelineFootageAscii;

impl SubtitleFormat for TimelineFootageAscii {
    fn extension(&self) -> &str {
        "asc"
    }

    fn name(&self) -> &str {
        "Timeline footage ascii"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        ends_with_extension(file_name, "asc") && {
            let (paragraphs, errors) = parse_timeline(lines, true);
            paragraphs.len() > errors
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_timeline(lines, true);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Timeline footage ascii export is not implemented".to_string(),
        ))
    }
}

// ===========================================================================
// Timeline mvt - load-only binary format
// ===========================================================================

/// Timeline mvt (.mvt) - C# `TimeLineMvt`. Load-only binary format; the C#
/// writer returns `string.Empty`.
#[derive(Debug, Default)]
pub struct TimelineMvt;

fn mvt_encoding(language: &str) -> &'static encoding_rs::Encoding {
    match language {
        "Russian" => encoding_rs::WINDOWS_1251,
        "Estonian" | "Latvian" | "Lithuanian" => encoding_rs::WINDOWS_1257,
        _ => encoding_rs::WINDOWS_1252,
    }
}

fn mvt_field(bytes: &[u8], from: usize) -> Option<(String, usize)> {
    let end = bytes[from..].iter().position(|&b| b == 0x06)? + from;
    let text = String::from_utf8_lossy(&bytes[from..end]).into_owned();
    Some((text, end))
}

fn mvt_time_code(bytes: &[u8], index: usize) -> f64 {
    // Port of the C# GetTimeCode (marked TODO there): the 8 bytes starting at
    // `index` give a little-endian-ish value over bytes [2..6] divided by 1800.
    if bytes.len() < index + 8 {
        return 0.0;
    }
    let value = (i64::from(bytes[index + 5]) << 24)
        + (i64::from(bytes[index + 4]) << 16)
        + (i64::from(bytes[index + 3]) << 8)
        + i64::from(bytes[index + 2]);
    value as f64 / 1800.0
}

fn parse_timeline_mvt(bytes: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    if bytes.len() < 100 || bytes[0] != 0x54 || bytes[1] != 0x50 || bytes[2] != 0x46 {
        return paragraphs;
    }
    // title, language1, language2 - NUL-separated fields starting at offset 9.
    let Some((_title, mut index)) = mvt_field(bytes, 9) else {
        return paragraphs;
    };
    if index + 1 >= bytes.len() {
        return paragraphs;
    }
    index += 2;
    let Some((language1, next)) = mvt_field(bytes, index) else {
        return paragraphs;
    };
    index = next;
    if index + 1 >= bytes.len() {
        return paragraphs;
    }
    index += 2;
    let Some((language2, next)) = mvt_field(bytes, index) else {
        return paragraphs;
    };
    index = next;
    if index + 1 >= bytes.len() {
        return paragraphs;
    }
    let encoding1 = mvt_encoding(&language1);
    let encoding2 = mvt_encoding(&language2);

    let limit = bytes.len().saturating_sub(20);
    while index < limit {
        if bytes[index] == 5 && bytes[index + 1] == 0 && bytes[index + 2] == 0 {
            let time_start = index + 4;
            let time_end = index + 15;
            index += 22;
            while index < bytes.len() && bytes[index] != 0x06 {
                index += 1;
            }
            index += 2;
            while index < bytes.len() && bytes[index] == 0x06 {
                index += 2;
            }
            if index + 3 < bytes.len() {
                let start = index;
                while index < bytes.len() && bytes[index] != 0x06 {
                    index += 1;
                }
                if index + 3 < bytes.len() {
                    let (text1, _, _) = encoding1.decode(&bytes[start..index]);
                    index += 2;
                    let start2 = index;
                    while index < bytes.len() && bytes[index] != 0x05 {
                        index += 1;
                    }
                    if index + 1 < bytes.len() {
                        let (text2, _, _) = encoding2.decode(&bytes[start2..index]);
                        paragraphs.push(Paragraph::new(
                            0,
                            format!("{text1}{NEWLINE}{text2}"),
                            TimeCode::new(mvt_time_code(bytes, time_start)),
                            TimeCode::new(mvt_time_code(bytes, time_end)),
                        ));
                        index = index.saturating_sub(1);
                    }
                }
            }
        }
        index += 1;
    }
    paragraphs
}

impl BinarySubtitleFormat for TimelineMvt {
    fn extension(&self) -> &str {
        "mvt"
    }

    fn name(&self) -> &str {
        "Timeline mvt"
    }

    fn is_mine_bytes(&self, bytes: &[u8], _file_name: &str) -> bool {
        bytes.len() >= 100 && bytes[0] == 0x54 && bytes[1] == 0x50 && bytes[2] == 0x46
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = parse_timeline_mvt(bytes);
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "Timeline mvt export is not implemented".to_string(),
        ))
    }
}

// ===========================================================================
// DaVinci Resolve marker EDL and generic EDL
// ===========================================================================

/// Parse one CMX event line of either shape; returns the eight tokens when
/// the line is `num reel V C tc tc tc tc`.
fn parse_edl_event_tokens(line: &str) -> Option<Vec<&str>> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() != 8 {
        return None;
    }
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(tokens[0]) || tokens[2] != "V" || tokens[3] != "C" {
        return None;
    }
    if tokens[4..].iter().any(|token| !is_smpte_shape(token, ';')) {
        return None;
    }
    Some(tokens)
}

fn decode_edl_time_code(token: &str) -> Option<TimeCode> {
    decode_frames_text(&token.replace(';', ":"), &[':'])
}

fn parse_davinci(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut pending_start: Option<TimeCode> = None;

    for raw_line in lines {
        let line = raw_line.trim_end();
        if let Some(tokens) = parse_edl_event_tokens(line) {
            // C# match.Groups[3] is the record-in time code (third of four).
            match decode_edl_time_code(tokens[6]) {
                Some(tc) => pending_start = Some(tc),
                None => {
                    pending_start = None;
                    errors += 1;
                }
            }
            continue;
        }
        let Some(marker_index) = line.find("|M:") else {
            continue;
        };
        let Some(start) = pending_start else {
            continue;
        };
        let mut duration_frames = 0i64;
        let (name, duration_text) = match line[marker_index..].rfind("|D:") {
            Some(rel) if rel > 3 => {
                let duration_index = marker_index + rel;
                (
                    line[marker_index + 3..duration_index].trim().to_string(),
                    Some(line[duration_index + 3..].trim()),
                )
            }
            _ => (line[marker_index + 3..].trim().to_string(), None),
        };
        if let Some(text) = duration_text {
            duration_frames = text.parse::<i64>().unwrap_or(0);
        }
        let end_ms = if duration_frames > 1 {
            start.total_milliseconds() + frames_to_milliseconds(duration_frames as f64)
        } else {
            start.total_milliseconds() + optimal_display_milliseconds(&name, OPTIMAL_CPS)
        };
        paragraphs.push(Paragraph::new(0, name, start, TimeCode::new(end_ms)));
        pending_start = None;
    }
    (paragraphs, errors)
}

/// DaVinci Resolve Marker EDL (.edl) - C# `DaVinciResolveMarkerEdl`.
#[derive(Debug, Default)]
pub struct DaVinciResolveMarkerEdl;

impl SubtitleFormat for DaVinciResolveMarkerEdl {
    fn extension(&self) -> &str {
        "edl"
    }

    fn name(&self) -> &str {
        "DaVinci Resolve Marker EDL"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !ends_with_extension(file_name, "edl") {
            return false;
        }
        if !lines.iter().any(|line| line.contains("|M:")) {
            return false;
        }
        let (paragraphs, errors) = parse_davinci(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_davinci(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str(&format!("TITLE: {title}{NEWLINE}"));
        let frame_mode = if DEFAULT_FRAME_RATE.fract() > 0.01 {
            "FCM: DROP FRAME"
        } else {
            "FCM: NON-DROP FRAME"
        };
        out.push_str(frame_mode);
        out.push('\n');
        out.push('\n');
        let one_frame = frames_to_milliseconds(1.0);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let start = encode_time_code(&paragraph.start_time, ':');
            let start_plus_one = encode_time_code(
                &TimeCode::new(paragraph.start_time.total_milliseconds() + one_frame),
                ':',
            );
            let duration =
                paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
            let duration_frames = milliseconds_to_frames(duration).max(1);
            let name = strip_tags(&paragraph.text, true)
                .replace(NEWLINE, " ")
                .replace('|', " ")
                .trim()
                .to_string();
            out.push_str(&format!(
                "{:03}  001      V     C        {start} {start_plus_one} {start} {start_plus_one}  {NEWLINE}",
                index + 1
            ));
            out.push_str(&format!(
                " |C:ResolveColorBlue |M:{name} |D:{duration_frames}{NEWLINE}"
            ));
            out.push('\n');
        }
        Ok(format!("{}{NEWLINE}", out.trim()))
    }
}

fn is_skippable_edl_comment(line: &str) -> bool {
    if line.starts_with("M2 ") {
        return true;
    }
    if !line.starts_with('*') {
        return false;
    }
    let body = line.trim_start_matches('*').trim_start();
    !body.to_ascii_lowercase().starts_with("from clip name:")
}

fn strip_clip_name_prefix(text: &str) -> String {
    let stripped = text.trim_start_matches('*').trim_start();
    const PREFIX: &str = "from clip name:";
    if stripped.len() >= PREFIX.len() && stripped[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        stripped[PREFIX.len()..].trim_start().to_string()
    } else {
        text.to_string()
    }
}

/// EDL (.edl) - C# `Edl`. Black (`BL`) gap events are written around the cues
/// and are read back as separators, never as cues.
#[derive(Debug, Default)]
pub struct Edl;

fn parse_edl_event_line(line: &str) -> bool {
    // C#'s gates: trimmed length window and a colon past column 20, then its
    // regex over the eight event tokens.
    if !(65 < line.len() && line.len() < 500) || line.find(':').is_none_or(|pos| pos <= 20) {
        return false;
    }
    let Some(tokens) = parse_edl_event_tokens(line) else {
        return false;
    };
    // Reel names carry `[A-Za-z0-9_.-]{2,250}`; the generic CMX token check
    // above (any non-space token) is tightened here.
    (2..=250).contains(&tokens[1].len())
        && tokens[1]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && tokens[2].len() == 1
        && tokens[2].bytes().all(|b| b.is_ascii_uppercase())
        && tokens[3].len() == 1
        && tokens[3].bytes().all(|b| b.is_ascii_uppercase())
}

fn parse_edl(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    // The C# `lastParagraph` may be the BL sentinel `Paragraph("", -1, -1)`,
    // which is only flushed when a real cue event supersedes it (start + 1
    // != 0); the final paragraph is added unconditionally at EOF, sentinel
    // included. Ported literally.
    let mut last: Option<Paragraph> = None;
    let mut count = 0usize;

    for raw_line in lines {
        let line = raw_line.trim_end();
        if line.is_empty() {
            continue;
        }
        if is_skippable_edl_comment(line) {
            count += 1;
            continue;
        }

        let mut is_time_code = false;
        let mut success = false;
        if parse_edl_event_line(line) {
            is_time_code = true;
            if let Some(previous) = &last
                && (previous.start_time.total_milliseconds() + 1.0).abs() > 0.001
            {
                paragraphs.push(last.take().expect("checked by sentinel test"));
            }
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() == 8 && tokens[1] != "BL" {
                match (
                    decode_edl_time_code(tokens[6]),
                    decode_edl_time_code(tokens[7]),
                ) {
                    (Some(start), Some(end)) => {
                        last = Some(Paragraph::new(0, String::new(), start, end));
                        success = true;
                    }
                    _ => errors += 1,
                }
            } else {
                last = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(-1.0),
                    TimeCode::new(-1.0),
                ));
            }
        }
        if !is_time_code
            && !line.trim().is_empty()
            && let Some(paragraph) = last.as_mut()
            && count_lines(&paragraph.text) < 5
        {
            let existing = paragraph.text.clone();
            paragraph.text = format!("{existing}{NEWLINE}{line}").trim().to_string();
            success = true;
        }
        if !success && count > 9 {
            errors += 1;
        }
        count += 1;
    }
    if let Some(paragraph) = last {
        paragraphs.push(paragraph);
    }
    for paragraph in &mut paragraphs {
        paragraph.text = strip_clip_name_prefix(&paragraph.text);
    }
    (paragraphs, errors)
}

impl SubtitleFormat for Edl {
    fn extension(&self) -> &str {
        "edl"
    }

    fn name(&self) -> &str {
        "EDL"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_edl(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_edl(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        fn event_line(
            out: &mut String,
            number: usize,
            reel: &str,
            start: &TimeCode,
            end: &TimeCode,
        ) {
            out.push_str(&format!(
                "{number:06}  {reel}       V     C        {} {} {} {}{NEWLINE}",
                encode_time_code(start, ':'),
                encode_time_code(end, ':'),
                encode_time_code(start, ':'),
                encode_time_code(end, ':'),
            ));
        }

        let mut out = String::new();
        out.push_str(&format!(
            "TITLE: {title}{NEWLINE}FCM: NON-DROP FRAME{NEWLINE}{NEWLINE}"
        ));
        let mut event_number = 0usize;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index == 0 && paragraph.start_time.total_milliseconds() > 1000.0 {
                event_number += 1;
                let start = TimeCode::new(paragraph.start_time.total_milliseconds() - 1000.0);
                let end = TimeCode::new(paragraph.start_time.total_milliseconds() - 1.0);
                event_line(&mut out, event_number, "BL", &start, &end);
                out.push('\n');
            }
            event_number += 1;
            event_line(
                &mut out,
                event_number,
                "AX",
                &paragraph.start_time,
                &paragraph.end_time,
            );
            out.push_str(&format!(
                "* FROM CLIP NAME: {}{NEWLINE}{NEWLINE}",
                strip_tags(&paragraph.text, true)
            ));
            if let Some(next) = subtitle.paragraphs.get(index + 1)
                && next.start_time.total_milliseconds()
                    > paragraph.end_time.total_milliseconds() + 100.0
            {
                let start = TimeCode::new(paragraph.end_time.total_milliseconds() + 1.0);
                let mut end_ms = start.total_milliseconds() + 1000.0;
                if end_ms >= next.start_time.total_milliseconds() {
                    end_ms = next.start_time.total_milliseconds() - 1.0;
                }
                event_number += 1;
                event_line(&mut out, event_number, "BL", &start, &TimeCode::new(end_ms));
                out.push('\n');
            }
        }
        Ok(format!("{}{NEWLINE}", out.trim()))
    }
}

// ===========================================================================
// QubeMasterPro import and MacSub
// ===========================================================================

fn is_qube_time_line(line: &str) -> bool {
    is_smpte_shape(line, ':') && line.as_bytes()[8] == b':'
}

fn parse_qube(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut current = Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
    let mut entry_starts_with_number = false;
    let mut aborted = false;

    for line in lines {
        let trimmed = line.trim();
        if is_qube_time_line(trimmed) {
            let Some(tc) = decode_frames_text(trimmed, &[':']) else {
                errors += 1;
                continue;
            };
            if expect_start_time {
                current.start_time = tc;
                expect_start_time = false;
            } else {
                if current.end_time.total_milliseconds() > 0.01 {
                    errors += 1;
                }
                current.end_time = tc;
            }
        } else if trimmed.is_empty() {
            if current.start_time.total_milliseconds().abs() < 0.001
                && current.end_time.total_milliseconds().abs() < 0.001
            {
                errors += 1;
            } else {
                paragraphs.push(std::mem::replace(
                    &mut current,
                    Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0)),
                ));
            }
        } else {
            expect_start_time = true;
            if current.text.is_empty() {
                entry_starts_with_number = is_integer(trimmed) && trimmed.chars().count() <= 5;
            } else if entry_starts_with_number {
                entry_starts_with_number = false;
                errors += 1;
            }
            let existing = current.text.clone();
            current.text = format!("{existing}{NEWLINE}{line}").trim().to_string();
            if current.text.chars().count() > 500 {
                errors += 10;
                aborted = true;
                break;
            }
        }
    }
    if !aborted {
        if current.end_time.total_milliseconds() > 0.0 {
            paragraphs.push(current);
        }
        if !paragraphs.is_empty()
            && paragraphs
                .iter()
                .all(|p| p.end_time.total_milliseconds().abs() <= 0.001)
        {
            paragraphs.clear();
        }
        let mut subtitle = Subtitle::new(paragraphs);
        subtitle.remove_empty_lines();
        paragraphs = subtitle.paragraphs;
    }
    (paragraphs, errors)
}

/// QubeMasterPro Import (.txt) - C# `QubeMasterImport`.
#[derive(Debug, Default)]
pub struct QubeMasterImport;

impl SubtitleFormat for QubeMasterImport {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "QubeMasterPro Import"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_qube(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_qube(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            if index != 0 {
                out.push('\n');
            }
            out.push_str(&strip_tags(&paragraph.text, false));
            out.push('\n');
            out.push_str(&encode_hhmmssff(&paragraph.start_time));
            out.push('\n');
            out.push_str(&encode_hhmmssff(&paragraph.end_time));
            out.push('\n');
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MacSubExpecting {
    StartFrame,
    Text,
    EndFrame,
}

/// Port of the C# `MacSub.ContainsOnlyNumber`, mirrored-digit test included:
/// a leading `/`, at most 11 chars, and every mirrored character pair digits.
fn macsub_contains_only_number(input: &str) -> bool {
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    if len == 0 || len > 11 || chars[0] != '/' {
        return false;
    }
    for i in 1..=(len / 2) {
        if !(chars[i].is_ascii_digit() && chars[len - i].is_ascii_digit()) {
            return false;
        }
    }
    true
}

fn macsub_frame(line: &str) -> Option<TimeCode> {
    let frames: i64 = line.trim_start_matches('/').parse().ok()?;
    Some(TimeCode::new(frames_to_milliseconds(frames as f64)))
}

fn parse_macsub(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut expecting = MacSubExpecting::StartFrame;
    let mut current = Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
    let mut line_number = 1i32;

    for (index, raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim();
        let next_line = lines.get(index + 1).map(|value| value.trim());
        match expecting {
            MacSubExpecting::StartFrame => {
                if macsub_contains_only_number(line) {
                    match macsub_frame(line) {
                        Some(tc) => {
                            current.start_time = tc;
                            expecting = MacSubExpecting::Text;
                        }
                        None => errors += 1,
                    }
                } else {
                    errors += 1;
                }
            }
            MacSubExpecting::Text => {
                let text = strip_tags(line, true);
                if current.text.is_empty() {
                    current.text = text;
                } else {
                    current.text = format!("{}{NEWLINE}{text}", current.text);
                }
                if next_line.is_none_or(|next| next.starts_with('/')) {
                    expecting = MacSubExpecting::EndFrame;
                    current.number = line_number;
                    line_number += 1;
                }
            }
            MacSubExpecting::EndFrame => {
                if macsub_contains_only_number(line) {
                    match macsub_frame(line) {
                        Some(tc) => {
                            current.end_time = tc;
                            paragraphs.push(std::mem::replace(
                                &mut current,
                                Paragraph::new(
                                    0,
                                    String::new(),
                                    TimeCode::new(0.0),
                                    TimeCode::new(0.0),
                                ),
                            ));
                            expecting = MacSubExpecting::StartFrame;
                        }
                        None => errors += 1,
                    }
                } else {
                    errors += 1;
                }
            }
        }
    }
    (paragraphs, errors)
}

/// MacSub (.txt) - C# `MacSub`. Frame based: `/start` lines of text `/end`.
#[derive(Debug, Default)]
pub struct MacSub;

impl SubtitleFormat for MacSub {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "MacSub"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_macsub(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_macsub(lines);
        subtitle.paragraphs = paragraphs;
        // C# assigns numbers during the read (already sequential); renumber
        // anyway so a truncated final cue cannot leave a gap.
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            out.push_str(&format!(
                "/{}{NEWLINE}{}{NEWLINE}/{}{NEWLINE}",
                milliseconds_to_frames(paragraph.start_time.total_milliseconds()),
                strip_tags(&paragraph.text, true),
                milliseconds_to_frames(paragraph.end_time.total_milliseconds()),
            ));
        }
        Ok(out)
    }
}

// ===========================================================================
// MediaTransData (.imtpro XML)
// ===========================================================================

const MEDIA_TRANS_TEMPLATE: &str = r##"<?xml version='1.0' encoding='UNICODE'?>
<MediaTransData Version='1'>
    <Settings Version='1'>
        <Type></Type>
        <Description Version='1'>
            <Count>2</Count>
            <Item1>For editing SDTV video</Item1>
            <Item2>Standard PAL video (4:3interlaced)</Item2>
        </Description>
        <General Version='1'>
            <EditingMode>SDTV</EditingMode>
            <Timebase>25.00 fps</Timebase>
            <DropFrame>True</DropFrame>
            <Horizontal>720</Horizontal>
            <Vertical>400</Vertical>
            <ScreenAspectRatio>720/400</ScreenAspectRatio>
            <PixelAspectRatio>D1/DV PAL (1.067)</PixelAspectRatio>
            <Editor>
                <LineSeparator>|</LineSeparator>
            </Editor>
        </General>
        <Render Version='1'>
            <Location>Default</Location>
            <Name>Default</Name>
            <Type>24Bit PNG</Type>
            <Index>0001</Index>
            <ExportPartial>False</ExportPartial>
            <ServerData Version='1'>
                <Track>0</Track>
                <Field>1</Field>
                <PAC>False</PAC>
                <Category>Default</Category>
                <Subtitle>FOX-HD-Malaysia</Subtitle>
                <Timecode>Default</Timecode>
                <NBJ>False</NBJ>
            </ServerData>
        </Render>
        <TimecodeBase Version='1'>
            <FramesPerSecTimesOneHundred>2500</FramesPerSecTimesOneHundred>
            <UseTimecodeBaseOfFile>FALSE</UseTimecodeBaseOfFile>
            <TimecodeBaseOfFile>00:00:00:00</TimecodeBaseOfFile>
            <RepeatOfTimecodeBaseOfFile>1</RepeatOfTimecodeBaseOfFile>
            <TimecodeBaseUserSupplied>09:59:35:00</TimecodeBaseUserSupplied>
            <RepeatOfTimecodeBaseUserSupplied>1</RepeatOfTimecodeBaseUserSupplied>
        </TimecodeBase>
    </Settings>
    <Movie Version='1'>
        <Name>C:\Project\uknown.mpg</Name>
        <Format>29.97DF</Format>
    </Movie>
    <Tracks Version='1'>
        <Count>1</Count>
        <Track1 Version='1'>
            <Owner></Owner>
            <Name>Track 1</Name>
            <Enabled>True</Enabled>
            <Locked>False</Locked>
            <Password></Password>
            <Columns Version='1'>
                <Count>7</Count>
                <Column1>
                    <Name>No</Name>
                    <Length>40</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column1>
                <Column2>
                    <Name>In</Name>
                    <Length>64</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column2>
                <Column3>
                    <Name>Out</Name>
                    <Length>66</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column3>
                <Column4>
                    <Name>Style</Name>
                    <Length>15</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column4>
                <Column5>
                    <Name>StyleEx</Name>
                    <Length>96</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column5>
                <Column6>
                    <Name>Comment</Name>
                    <Length>77</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column6>
                <Column7>
                    <Name>Language 01</Name>
                    <Length>349</Length>
                    <Locked>False</Locked>
                    <Password></Password>
                    <NonText>False</NonText>
                </Column7>
            </Columns>
            <Rows Version='1'>
                <Count>4096</Count>
            </Rows>
            <Data Version='1'>
                <Count>[COUNT]</Count>
            </Data>
            <Highlights Version='1'>
                <Count>0</Count>
            </Highlights>
        </Track1>
    </Tracks>
</MediaTransData>"##;

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Inner text of the first `<tag>...</tag>` in `text`, entity-decoded.
fn xml_tag_text(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(crate::text::decode_html_entities(&text[start..end]))
}

fn parse_media_trans(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let joined = lines.join(NEWLINE).trim().to_string();
    if !joined.contains("<Type>Text</Type>") || !joined.contains("</MediaTransData>") {
        return (paragraphs, errors);
    }

    let bytes = joined.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel) = joined[search_from..].find("<Data") {
        let tag_start = search_from + rel;
        let mut cursor = tag_start + "<Data".len();
        let digit_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == digit_start || bytes.get(cursor) != Some(&b'>') {
            search_from = tag_start + "<Data".len();
            continue;
        }
        let number = &joined[digit_start..cursor];
        let close_tag = format!("</Data{number}>");
        let block_start = cursor + 1;
        let Some(rel_end) = joined[block_start..].find(&close_tag) else {
            errors += 1;
            break;
        };
        let block = &joined[block_start..block_start + rel_end];
        search_from = block_start + rel_end + close_tag.len();

        let parsed = (|| {
            let in_text = xml_tag_text(block, "In")?;
            let out_text = xml_tag_text(block, "Out")?;
            let field = xml_tag_text(block, "Field1").or_else(|| {
                // Field1 carries attributes in some files; fall back to a
                // plain slice between its tags.
                let start = block.find("<Field1")?;
                let gt = block[start..].find('>')? + start + 1;
                let end = block[gt..].find("</Field1>")? + gt;
                Some(block[gt..end].to_string())
            })?;
            if xml_tag_text(&field, "Type")? != "Text" {
                return None;
            }
            let start = decode_frames_text(in_text.trim(), &[':'])?;
            let end = decode_frames_text(out_text.trim(), &[':'])?;
            let text = xml_tag_text(&field, "Data")?.replace('|', NEWLINE);
            Some(Paragraph::new(0, text, start, end))
        })();
        match parsed {
            Some(paragraph) => paragraphs.push(paragraph),
            None => errors += 1,
        }
    }
    (paragraphs, errors)
}

/// MediaTransData (.imtpro) - C# `MediaTransData`.
#[derive(Debug, Default)]
pub struct MediaTransData;

impl SubtitleFormat for MediaTransData {
    fn extension(&self) -> &str {
        "imtpro"
    }

    fn name(&self) -> &str {
        "MediaTransData"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_media_trans(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_media_trans(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut nodes = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = index + 1;
            nodes.push_str(&format!(
                "\n<Data{number}>\n<In>{}</In>\n<Out>{}</Out>\n<Style></Style>\n<StyleEx></StyleEx>\n<Comment></Comment>\n<Fields Version=\"2\">\n    <Field1>\n        <Type>Text</Type>\n        <Data>{}</Data>\n    </Field1>\n</Fields>\n</Data{number}>",
                encode_hhmmssff(&paragraph.start_time),
                encode_hhmmssff(&paragraph.end_time),
                xml_escape(&split_lines(&paragraph.text).join("|")),
            ));
        }
        let xml = MEDIA_TRANS_TEMPLATE.replace("[COUNT]", &subtitle.paragraphs.len().to_string());
        let anchor = "            </Data>\n            <Highlights Version='1'>";
        match xml.find(anchor) {
            Some(position) => {
                let mut out = String::with_capacity(xml.len() + nodes.len());
                out.push_str(&xml[..position]);
                out.push_str(&nodes);
                out.push('\n');
                out.push_str(&xml[position..]);
                Ok(out)
            }
            None => Ok(xml),
        }
    }
}

// ===========================================================================
// Kanopy HTML
// ===========================================================================

fn parse_kanopy(lines: &[String]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let all = lines.join(NEWLINE);
    if !all.contains(" begin=")
        || !all.contains(" end=")
        || all.contains("http://www.w3.org/ns/ttml")
        || all.contains("http://www.w3.org/20")
    {
        return paragraphs;
    }

    for raw_line in lines {
        let line = raw_line.trim();
        let (Some(begin_index), Some(end_index)) = (line.find("begin="), line.find("end=")) else {
            continue;
        };
        if begin_index == 0 || end_index == 0 {
            continue;
        }
        let collect_seconds = |from: usize| -> String {
            let mut value = String::from("0");
            for ch in line[from..].chars() {
                if !"0123456789\"'.".contains(ch) {
                    break;
                }
                if ch.is_ascii_digit() || ch == '.' {
                    value.push(ch);
                }
            }
            value
        };
        let start_text = collect_seconds(begin_index + 6);
        let end_text = collect_seconds(end_index + 4);

        let Some(span_rel) = line[end_index..].find("</span>") else {
            continue;
        };
        let span_index = end_index + span_rel;
        if span_index + 7 >= line.len() {
            continue;
        }
        let mut text = line[span_index + 7..]
            .trim()
            .replace("</p>", "")
            .trim_end()
            .to_string();
        for wrapper in ["</a>", "</div>", "</span>"] {
            if text.to_ascii_lowercase().ends_with(wrapper) {
                text.truncate(text.len() - wrapper.len());
                text = text.trim_end().to_string();
                break;
            }
        }
        text = text.replace(" <br />", NEWLINE).replace("<br />", NEWLINE);
        text = split_lines(&text)
            .iter()
            .map(|part| part.trim())
            .collect::<Vec<_>>()
            .join(NEWLINE);

        let parse_ok = |value: &str| value.parse::<f64>().ok();
        if !text.is_empty()
            && let (Some(start_seconds), Some(end_seconds)) =
                (parse_ok(&start_text), parse_ok(&end_text))
        {
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_seconds * TimeCode::BASE_UNIT),
                TimeCode::new(end_seconds * TimeCode::BASE_UNIT),
            ));
        }
    }
    paragraphs
}

/// Kanopy Html (.html) - C# `KanopyHtml`.
#[derive(Debug, Default)]
pub struct KanopyHtml;

impl SubtitleFormat for KanopyHtml {
    fn extension(&self) -> &str {
        "html"
    }

    fn name(&self) -> &str {
        "Kanopy Html"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        !parse_kanopy(lines).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = parse_kanopy(lines);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("<html>\n<body>\n<div>");
        for paragraph in &subtitle.paragraphs {
            let (hours, minutes, seconds, _) = time_parts(&paragraph.start_time);
            let mut label = format!("{minutes:02}:{seconds:02}");
            if hours > 0 {
                label = format!("{hours:02}:{label}");
            }
            out.push_str(&format!(
                "\n      <a href='#' begin=\"{:.3}\" end=\"{:.3}\"><span class='ts'>{label}</span> {}</a>",
                paragraph.start_time.total_seconds(),
                paragraph.end_time.total_seconds(),
                paragraph.text.replace(NEWLINE, " <br />"),
            ));
        }
        out.push_str("\n</div>\n</body>\n</html>");
        Ok(out.trim().to_string())
    }
}

// ===========================================================================
// Karaoke CDG Creator text - load-only
// ===========================================================================

fn karaoke_time_shape(value: &str) -> bool {
    // ^\d+(:\d+)?\.\d+$
    let Some((head, fraction)) = value.split_once('.') else {
        return false;
    };
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    head.split(':')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        && head.matches(':').count() <= 1
}

fn karaoke_decode_time(value: &str) -> Option<TimeCode> {
    let parts = int_parts(value, &[':', '.', ','])?;
    match parts.len() {
        4 => decode_frames_four_parts(&[
            parts[0], parts[1], parts[2],
            // C# DecodeTimeCodeMsFourParts reads the 4th field as milliseconds.
            0,
        ])
        .map(|_| {
            TimeCode::new(
                (parts[0] as f64 * 3600.0 + parts[1] as f64 * 60.0 + parts[2] as f64) * 1000.0
                    + parts[3] as f64,
            )
        }),
        3 => Some(TimeCode::new(
            (parts[0] as f64 * 60.0 + parts[1] as f64) * 1000.0 + parts[2] as f64,
        )),
        2 => Some(TimeCode::new(parts[0] as f64 * 1000.0 + parts[1] as f64)),
        _ => None,
    }
}

fn parse_karaoke(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut has_current = false;

    for line in lines {
        let matched = (|| {
            let first = line.find(" : ")?;
            let second = line[first + 3..].find(" : ")? + first + 3;
            let start_text = &line[..first];
            let end_text = &line[first + 3..second];
            let rest = &line[second + 3..];
            if rest.is_empty() || !karaoke_time_shape(start_text) || !karaoke_time_shape(end_text) {
                return None;
            }
            let start = karaoke_decode_time(start_text)?;
            let end = karaoke_decode_time(end_text)?;
            let text = rest.trim().trim_start_matches('\0').replace("\\n", NEWLINE);
            Some(Paragraph::new(0, text, start, end))
        })();
        match matched {
            Some(paragraph) => {
                paragraphs.push(paragraph);
                has_current = true;
            }
            None if line.trim().is_empty() => {}
            None if has_current => errors += 1,
            None => {}
        }
    }

    // Merge cues that start less than a second after the previous cue ends
    // (the C# merge pass), then strip the '*' syllable separator.
    let mut index = 0usize;
    while index + 1 < paragraphs.len() {
        let next_start = paragraphs[index + 1].start_time.total_milliseconds();
        let should_merge = next_start - 1000.0 < paragraphs[index].end_time.total_milliseconds()
            && !paragraphs[index + 1].text.starts_with(NEWLINE)
            && !paragraphs[index].text.ends_with(NEWLINE);
        if should_merge {
            let next = paragraphs.remove(index + 1);
            paragraphs[index].text = format!("{} {}", paragraphs[index].text, next.text);
            paragraphs[index].end_time = next.end_time;
        } else {
            index += 1;
        }
    }
    for paragraph in &mut paragraphs {
        paragraph.text = paragraph
            .text
            .replace("* ", "")
            .replace('*', "")
            .trim()
            .to_string();
    }
    (paragraphs, errors)
}

/// Karaoke CDG Creator text (.txt) - C# `KaraokeCdgCreatorText`. Load-only:
/// the C# `ToText` throws `NotImplementedException`.
#[derive(Debug, Default)]
pub struct KaraokeCdgCreatorText;

impl SubtitleFormat for KaraokeCdgCreatorText {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Karaoke CDG Creator text"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_karaoke(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_karaoke(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Karaoke CDG Creator text export is not implemented".to_string(),
        ))
    }
}

// ===========================================================================
// Image Logic Autocaption (.rtf)
// ===========================================================================

#[derive(Clone)]
struct RtfGroup {
    suppress: bool,
    star_pending: bool,
    uc: usize,
    seen_token: bool,
}

const RTF_DESTINATION_WORDS: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "datatime",
    "themedata",
    "colorschememapping",
    "latentstyles",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "filetbl",
    "revtbl",
    "header",
    "footer",
    "footnote",
    "annotation",
];

fn rtf_cp1252_byte(byte: u8) -> char {
    encoding_rs::WINDOWS_1252
        .decode(&[byte])
        .0
        .chars()
        .next()
        .unwrap_or('\u{FFFD}')
}

/// A small RTF-to-text decoder for the subset real Autocaption files use:
/// `\par`/`\line` line breaks, `\tab` tabs, `\'hh` and `\uN` characters, and
/// destination groups such as the font table. Control words carrying layout
/// only are dropped.
fn rtf_to_text(rtf: &str) -> String {
    let chars: Vec<char> = rtf.chars().collect();
    let mut out = String::new();
    let mut stack: Vec<RtfGroup> = vec![RtfGroup {
        suppress: false,
        star_pending: false,
        uc: 1,
        seen_token: false,
    }];
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '{' => {
                let parent = stack.last().cloned().unwrap_or(RtfGroup {
                    suppress: false,
                    star_pending: false,
                    uc: 1,
                    seen_token: false,
                });
                stack.push(RtfGroup {
                    suppress: parent.suppress,
                    star_pending: false,
                    uc: parent.uc,
                    seen_token: false,
                });
                i += 1;
            }
            '}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                let next = chars[i];
                if next.is_ascii_alphabetic() {
                    let word_start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word: String = chars[word_start..i].iter().collect();
                    let mut param: Option<i64> = None;
                    let mut sign = 1i64;
                    if i < chars.len() && chars[i] == '-' {
                        sign = -1;
                        i += 1;
                    }
                    let digits_start = i;
                    let mut value = 0i64;
                    let mut any_digit = false;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        value = value
                            .saturating_mul(10)
                            .saturating_add(chars[i] as i64 - '0' as i64);
                        i += 1;
                        any_digit = true;
                    }
                    if any_digit {
                        param = Some(sign * value);
                    } else if sign < 0 {
                        i -= 1;
                    }
                    let _ = digits_start;
                    if i < chars.len() && chars[i] == ' ' {
                        i += 1;
                    }
                    let group = stack.last_mut().expect("stack never empties");
                    if !group.seen_token && RTF_DESTINATION_WORDS.contains(&word.as_str()) {
                        group.suppress = true;
                    }
                    if group.star_pending
                        && !matches!(word.as_str(), "par" | "line" | "tab" | "cell" | "row" | "u")
                    {
                        group.suppress = true;
                    }
                    group.star_pending = false;
                    group.seen_token = true;
                    let suppress = group.suppress;
                    match word.as_str() {
                        "par" | "line" => {
                            if !suppress {
                                out.push('\n');
                            }
                        }
                        "tab" | "cell" => {
                            if !suppress {
                                out.push('\t');
                            }
                        }
                        "row" => {
                            if !suppress {
                                out.push('\n');
                            }
                        }
                        "uc" => {
                            if let Some(n) = param
                                && n >= 0
                            {
                                group.uc = n as usize;
                            }
                        }
                        "u" => {
                            if !suppress && let Some(n) = param {
                                let code = if n < 0 { n + 65536 } else { n };
                                if let Some(c) = u32::try_from(code).ok().and_then(char::from_u32) {
                                    out.push(c);
                                }
                            }
                            // Skip the \uc fallback characters.
                            let uc = group.uc;
                            for _ in 0..uc {
                                if i < chars.len() && chars[i] == '\\' {
                                    // \'hh fallback occupies four characters.
                                    if i + 3 < chars.len()
                                        && chars.get(i + 1) == Some(&'\'')
                                        && chars[i + 2].is_ascii_hexdigit()
                                        && chars[i + 3].is_ascii_hexdigit()
                                    {
                                        i += 4;
                                    } else {
                                        break;
                                    }
                                } else if i < chars.len() {
                                    i += 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    // Control symbol.
                    let group = stack.last_mut().expect("stack never empties");
                    group.seen_token = true;
                    let suppress = group.suppress;
                    match next {
                        '\'' => {
                            if i + 2 < chars.len()
                                && chars[i + 1].is_ascii_hexdigit()
                                && chars[i + 2].is_ascii_hexdigit()
                            {
                                let hex: String = chars[i + 1..=i + 2].iter().collect();
                                if let Ok(byte) = u8::from_str_radix(&hex, 16)
                                    && !suppress
                                {
                                    out.push(rtf_cp1252_byte(byte));
                                }
                                i += 3;
                                continue;
                            }
                            i += 1;
                        }
                        '*' => {
                            group.star_pending = true;
                            i += 1;
                        }
                        '\\' => {
                            if !suppress {
                                out.push('\\');
                            }
                            i += 1;
                        }
                        '{' => {
                            if !suppress {
                                out.push('{');
                            }
                            i += 1;
                        }
                        '}' => {
                            if !suppress {
                                out.push('}');
                            }
                            i += 1;
                        }
                        '~' => {
                            if !suppress {
                                out.push('\u{00A0}');
                            }
                            i += 1;
                        }
                        '-' => {
                            i += 1;
                        }
                        '_' => {
                            if !suppress {
                                out.push('-');
                            }
                            i += 1;
                        }
                        '\n' | '\r' => {
                            if !suppress {
                                out.push('\n');
                            }
                            i += 1;
                            if next == '\r' && i < chars.len() && chars[i] == '\n' {
                                i += 1;
                            }
                        }
                        _ => {
                            i += 1;
                        }
                    }
                }
            }
            '\r' | '\n' => {
                i += 1;
            }
            _ => {
                if !stack.last().is_some_and(|g| g.suppress) {
                    out.push(ch);
                }
                if let Some(group) = stack.last_mut() {
                    group.seen_token = true;
                }
                i += 1;
            }
        }
    }
    out
}

fn rtf_escape_line(line: &str) -> String {
    let mut out = String::new();
    for ch in line.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\t' => out.push_str("\\tab "),
            '\u{20}'..='\u{7E}' => out.push(ch),
            '\u{A0}'..='\u{FF}' => out.push_str(&format!("\\'{:02x}", ch as u32)),
            _ => {
                let code = ch as i32;
                let signed = if code > 32767 { code - 65536 } else { code };
                out.push_str(&format!("\\u{signed}?"));
            }
        }
    }
    out
}

fn image_logic_time(time: &TimeCode) -> String {
    encode_time_code(time, ';')
}

fn image_logic_row(line: &str) -> Option<(TimeCode, Option<String>)> {
    // ^\s*\d+\t\d\d:\d\d:\d\d;\d\d
    let trimmed_start = line.trim_start();
    let mut digit_end = 0usize;
    for ch in trimmed_start.chars() {
        if ch.is_ascii_digit() {
            digit_end += ch.len_utf8();
        } else {
            break;
        }
    }
    if digit_end == 0 || !trimmed_start[digit_end..].starts_with('\t') {
        return None;
    }
    let fields: Vec<&str> = line.split('\t').collect();
    // arr[0] may carry leading spaces; the time is the field after the number.
    let number_field = fields.first()?;
    if number_field.trim().parse::<i64>().is_err() {
        return None;
    }
    let time_field = fields.get(1)?;
    if !is_smpte_shape(time_field, ';') || time_field.as_bytes()[8] != b';' {
        return None;
    }
    let start = decode_frames_text(time_field, &[':', ';', ','])?;
    let text = fields.get(2).map(|value| value.trim().to_string());
    Some((start, text))
}

fn parse_image_logic(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let joined = lines.join(NEWLINE).trim().to_string();
    if !joined.starts_with("{\\rtf") {
        return (paragraphs, errors);
    }
    let plain_lines = split_lines(&rtf_to_text(&joined));
    let mut current: Option<Paragraph> = None;

    for line in &plain_lines {
        let trimmed_end = line.trim_end();
        if let Some((start, text)) = image_logic_row(trimmed_end) {
            if let Some(paragraph) = current.take() {
                paragraphs.push(paragraph);
            }
            current = Some(Paragraph::new(
                0,
                text.unwrap_or_default(),
                start,
                TimeCode::new(0.0),
            ));
        } else if trimmed_end.starts_with("\t\t") {
            if let Some(paragraph) = current.as_mut() {
                paragraph.text = format!("{}{NEWLINE}{}", paragraph.text, trimmed_end.trim());
            }
        } else if !trimmed_end.trim().is_empty() {
            errors += 1;
        }
    }
    if let Some(paragraph) = current.take() {
        paragraphs.push(paragraph);
    }

    for index in 0..paragraphs.len().saturating_sub(1) {
        let next_start = paragraphs[index + 1].start_time.total_milliseconds();
        let next_is_end_row = paragraphs[index + 1].text.trim().is_empty();
        paragraphs[index].end_time = TimeCode::new(if next_is_end_row {
            next_start
        } else {
            next_start - MIN_MS_BETWEEN_LINES
        });
    }
    if let Some(last) = paragraphs.last_mut() {
        let optimal = optimal_display_milliseconds(&last.text.clone(), OPTIMAL_CPS);
        last.end_time = TimeCode::new(last.start_time.total_milliseconds() + optimal);
    }
    let mut subtitle = Subtitle::new(paragraphs);
    subtitle.remove_empty_lines();
    (subtitle.paragraphs, errors)
}

/// Image Logic Autocaption (.rtf) - C# `ImageLogicAutocaption`.
#[derive(Debug, Default)]
pub struct ImageLogicAutocaption;

impl SubtitleFormat for ImageLogicAutocaption {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Image Logic Autocaption"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = lines.join(NEWLINE).trim().to_string();
        if !joined.starts_with("{\\rtf") {
            return false;
        }
        let (paragraphs, errors) = parse_image_logic(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _) = parse_image_logic(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut plain_lines: Vec<String> = vec![format!("#{NEWLINE}")];
        // Header row is "#\tAppearance\tCaption\t" (tabs literal in plain text).
        plain_lines[0] = "#\tAppearance\tCaption\t".to_string();
        plain_lines.push(String::new());
        let mut count = 1usize;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text =
                strip_tags(&paragraph.text, false).replace(NEWLINE, &format!("{NEWLINE}\t\t"));
            plain_lines.push(format!(
                "{count:>5}\t{}\t{text}\t",
                image_logic_time(&paragraph.start_time)
            ));
            plain_lines.push("\t\t\t\t".to_string());
            let next = subtitle.paragraphs.get(index + 1);
            let gap = next.map(|value| {
                (paragraph.end_time.total_milliseconds() - value.start_time.total_milliseconds())
                    .abs()
            });
            if next.is_none() || gap.is_some_and(|value| value > 50.0) {
                count += 1;
                plain_lines.push(format!(
                    "{count:>5}\t{}",
                    image_logic_time(&paragraph.end_time)
                ));
            }
            count += 1;
        }

        let mut out = String::from(
            "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fnil Arial;}}\n\\f0\\fs24 ",
        );
        for line in &plain_lines {
            out.push_str(&rtf_escape_line(line));
            out.push_str("\\par\n");
        }
        out.push('}');
        Ok(out)
    }
}

// ===========================================================================
// Ultech 1.30 - binary read/write
// ===========================================================================

/// "ULTECH\01.30" - the `\0` is a literal NUL byte in the C# string.
const ULTECH_ID: &[u8] = b"ULTECH\x001.30";
const ULTECH_FOOTER: [u8; 14] = [
    0xF1, 0x0B, 0x00, 0x00, 0x00, 0x1B, 0x18, 0x14, 0x20, 0x14, 0x2E, 0x14, 0x2F, 0x00,
];

fn ultech_has_magic(bytes: &[u8]) -> bool {
    bytes.len() >= ULTECH_ID.len() && bytes[..ULTECH_ID.len()].eq_ignore_ascii_case(ULTECH_ID)
}

fn ultech_decode_time(bytes: &[u8], index: usize) -> f64 {
    let (h, m, s, f) = (
        f64::from(bytes[index]),
        f64::from(bytes[index + 1]),
        f64::from(bytes[index + 2]),
        f64::from(bytes[index + 3]),
    );
    (h * 3600.0 + m * 60.0 + s) * 1000.0 + frames_to_milliseconds_max_999(f)
}

fn ultech_write_time(time: &TimeCode) -> [u8; 4] {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    [hours as u8, minutes as u8, seconds as u8, frames as u8]
}

fn ultech_header_fill() -> [u8; 182] {
    // The C# writer's fixed fill buffer between the paragraph count and the
    // "Subtitle Edit" banner; only these bytes are non-zero.
    let mut fill = [0u8; 182];
    for (index, value) in [
        (4usize, 1u8),
        (6, 15),
        (7, 21),
        (15, 1),
        (17, 14),
        (18, 21),
        (26, 1),
        (28, 13),
        (29, 21),
        (37, 1),
        (39, 12),
        (40, 21),
        (48, 1),
    ] {
        fill[index] = value;
    }
    fill
}

fn ultech_ascii_bytes(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| if (ch as u32) < 128 { ch as u8 } else { b'?' })
        .collect()
}

/// Port of `Ultech130.LoadSubtitle`. `last` tracks whether the open cue is in
/// the paragraph list or is a preceding end-record's time-only paragraph,
/// mirroring the C# reference/object behaviour.
fn parse_ultech(bytes: &[u8]) -> Vec<Paragraph> {
    #[derive(Clone, Copy)]
    enum Last {
        Pushed(usize),
        Phantom,
        None,
    }

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut last = Last::None;
    let limit = bytes.len().saturating_sub(25);
    let mut i = 512usize;

    while i < limit {
        let length = usize::from(bytes[i + 1]);
        let start_ms = ultech_decode_time(bytes, i + 3);
        if let Last::Pushed(index) = last
            && paragraphs[index].end_time.total_milliseconds().abs() < 0.001
        {
            paragraphs[index].end_time = TimeCode::new(start_ms - 1.0);
        }

        if length > 22 {
            let mut text = String::new();
            let mut skip_count = 0usize;
            let mut italics = false;
            let end = (i + length).min(bytes.len());
            let mut k = i + 7;
            while k < end {
                let b = bytes[k];
                if skip_count > 0 {
                    skip_count -= 1;
                } else if b < 0x1F {
                    let Some(&b2) = bytes.get(k + 1) else {
                        break;
                    };
                    skip_count = 1;
                    if !text.is_empty() && !text.ends_with(NEWLINE) && !text.ends_with('>') {
                        if italics {
                            text.push_str("</i>");
                        }
                        text.push('\n');
                        italics = false;
                    }
                    if b == 0x11 && b2 == 0x2E {
                        text.push_str("<i>");
                        italics = true;
                    }
                } else if b != 0x80 {
                    text.push_str(&encoding_rs::WINDOWS_1252.decode(&[b]).0);
                }
                k += 1;
            }
            let mut text = text.trim().to_string();
            if italics {
                text.push_str("</i>");
            }
            for _ in 0..3 {
                text = text.replace("\n\n", NEWLINE);
            }
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(0.0),
            ));
            last = Last::Pushed(paragraphs.len() - 1);
        } else {
            if let Last::Pushed(index) = last {
                paragraphs[index].end_time = TimeCode::new(start_ms);
            }
            last = Last::Phantom;
        }
        i += length + 3;
    }

    if let Last::Pushed(index) = last {
        let start = paragraphs[index].start_time.total_milliseconds();
        if paragraphs[index].end_time.total_milliseconds().abs() < 0.001 {
            paragraphs[index].end_time = TimeCode::new(start + 2500.0);
        }
        let duration = paragraphs[index].end_time.total_milliseconds() - start;
        if duration > MAX_DISPLAY_MILLISECONDS {
            let optimal =
                optimal_display_milliseconds(&paragraphs[index].text.clone(), OPTIMAL_CPS);
            paragraphs[index].end_time = TimeCode::new(start + optimal);
        }
    }
    paragraphs
}

fn write_ultech(subtitle: &Subtitle) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(ULTECH_ID);
    out.extend_from_slice(&[0, 0, 2, 0x1D, 0]);
    let count = subtitle.paragraphs.len();
    out.push((count % 256) as u8);
    out.push((count / 256) as u8);
    out.extend_from_slice(&ultech_header_fill());
    out.extend_from_slice(b"Subtitle Edit");
    while out.len() < 512 {
        out.push(0);
    }

    for paragraph in &subtitle.paragraphs {
        let number_of_lines = count_lines(&paragraph.text);
        let italic = paragraph.text.starts_with("<i>") && paragraph.text.ends_with("</i>");
        let text = strip_html_tags(&paragraph.text);

        // Convert line breaks to the EIA-608 centre codes the C# writer emits.
        let mut sb = String::new();
        let mut line = String::new();
        if italic {
            sb.push('\u{11}');
            sb.push('.');
        }
        let mut y = 0x74i64 - (number_of_lines as i64 * 0x20);
        for ch in text.chars() {
            if ch == '\n' {
                y += 0x20;
                if !line.is_empty() {
                    sb.push_str(&line);
                    line.clear();
                }
                sb.push('\u{14}');
                sb.push(char::from(y as u8));
                sb.push('\u{17}');
                sb.push('!');
                if italic {
                    sb.push('\u{11}');
                    sb.push('.');
                }
            } else {
                line.push(ch);
            }
        }
        if !line.is_empty() {
            sb.push_str(&line);
        }

        out.push(0xF1);
        out.push((sb.chars().count() + 15) as u8);
        out.push(0);
        out.extend_from_slice(&ultech_write_time(&paragraph.start_time));
        out.extend_from_slice(&[
            0x14,
            0x20,
            0x14,
            0x2E,
            0x14,
            (0x74 - number_of_lines as u8 * 0x20),
            0x17,
            0x21,
        ]);
        out.extend_from_slice(&ultech_ascii_bytes(&sb));
        out.extend_from_slice(&[0x14, 0x2F, 0]);
        out.push(0xF1);
        out.push(7);
        out.push(0);
        out.extend_from_slice(&ultech_write_time(&paragraph.end_time));
        out.extend_from_slice(&[0x14, 0x2C, 0]);
    }
    out.extend_from_slice(&ULTECH_FOOTER);
    out
}

/// Ultech 1.30 Caption (.ult, also .uld) - C# `Ultech130`.
#[derive(Debug, Default)]
pub struct Ultech130;

impl BinarySubtitleFormat for Ultech130 {
    fn extension(&self) -> &str {
        "ult"
    }

    fn name(&self) -> &str {
        "Ultech 1.30 Caption"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        let lower = file_name.to_ascii_lowercase();
        let has_extension = file_name.ends_with(".ult")
            || file_name.ends_with(".uld")
            || lower.ends_with(".ult")
            || lower.ends_with(".uld");
        // C# checks Ordinal (case-sensitive) extensions but mirrors the
        // common files; the magic + size window gate the claim anyway.
        has_extension
            && bytes.len() >= ULTECH_ID.len()
            && (200..1_024_000).contains(&bytes.len())
            && ultech_has_magic(bytes)
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs = parse_ultech(bytes);
        renumber(subtitle);
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Ok(write_ultech(subtitle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn texts(subtitle: &Subtitle) -> Vec<&str> {
        subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect()
    }

    fn approx(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 0.01
    }

    // --- Timeline ascii / footage -------------------------------------------

    #[test]
    fn timeline_ascii_parses_number_times_and_language_marked_text() {
        let source = "1.\n00:00:43.02\n00:00:47.03\n\u{B1}First line\n\u{B3}Second line\n\n\
            2.\n00:01:36.00\n00:01:37.00\n\u{B1}Another cue";
        let fmt = TimelineAscii;
        assert!(fmt.is_mine(&lines(source), "a.asc"));
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.asc")
            .unwrap();
        assert_eq!(
            texts(&subtitle),
            vec!["First line\nSecond line", "Another cue"]
        );
        assert!(approx(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            43_083.0
        ));
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn timeline_ascii_detection_and_italics_edges() {
        let fmt = TimelineAscii;
        // Wrong extension, or footage-shaped times, are not claimed.
        assert!(!fmt.is_mine(&lines("1.\n00:00:01.00\n00:00:02.00\n\u{B1}Hi"), "a.txt"));
        assert!(!fmt.is_mine(&lines("1.\n   41,10\n   46,10\n\u{B1}Hi"), "a.asc"));
        // '#' after the language marker wraps the line in italics; a
        // marker-only line (length 1) is dropped.
        let source = "1.\n00:00:01.00\n00:00:02.00\n\u{B1}#Italic text\n\u{B1}";
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.asc")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["<i>Italic text</i>"]);
        // Load-only.
        assert!(matches!(
            fmt.to_text(&Subtitle::empty(), "t".to_string()),
            Err(FormatError::SerializeFailed(_))
        ));
    }

    #[test]
    fn timeline_footage_parses_frame_counts() {
        let source = "1.\n   41,10\n   46,10\n\u{B1}Hello footage";
        let fmt = TimelineFootageAscii;
        assert!(fmt.is_mine(&lines(source), "a.asc"));
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.asc")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["Hello footage"]);
        let expected_start = frames_to_milliseconds_at(16.0 * 41.0 + 10.0 * 16.0 / 24.0, 23.976);
        assert!(approx(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            expected_start
        ));
        assert!(!fmt.is_mine(&lines("1.\n00:00:01.00\n00:00:02.00\n\u{B1}x"), "a.asc"));
        assert!(matches!(
            fmt.to_text(&Subtitle::empty(), "t".to_string()),
            Err(FormatError::SerializeFailed(_))
        ));
    }

    #[test]
    fn timeline_malformed_input_is_safe() {
        let fmt = TimelineAscii;
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines("nonsense\n..\n00:00:99.99"), "a.asc")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
        assert!(!fmt.is_mine(&lines(""), "a.asc"));
    }

    // --- Timeline mvt --------------------------------------------------------

    fn mvt_sample() -> Vec<u8> {
        let mut bytes = vec![0x54, 0x50, 0x46, 0, 0, 0, 0, 0, 0];
        // title at offset 9
        bytes.extend_from_slice(b"My Title");
        bytes.push(0x06);
        bytes.push(0);
        bytes.extend_from_slice(b"Russian");
        bytes.push(0x06);
        bytes.push(0);
        bytes.extend_from_slice(b"English");
        bytes.push(0x06);
        bytes.push(0);
        // record marker
        let marker = bytes.len();
        bytes.extend_from_slice(&[5, 0, 0, 0]);
        // start time code bytes at marker+4: value/1800 = 1001ms -> 1801800
        let start_value: i64 = 1_801_800;
        bytes.push((start_value & 0xFF) as u8); // filler at +4
        bytes.push(0); // +5 unused by the formula offsets below
        bytes.push((start_value & 0xFF) as u8); // +6 = low byte
        bytes.push(((start_value >> 8) & 0xFF) as u8); // +7
        bytes.push(((start_value >> 16) & 0xFF) as u8); // +8
        bytes.push(((start_value >> 24) & 0xFF) as u8); // +9
        // pad to time_end index = marker+15, which reads bytes +17..+21
        while bytes.len() < marker + 15 {
            bytes.push(0);
        }
        bytes.push(0); // +15
        bytes.push(0); // +16
        let end_value: i64 = 3_603_000; // 2001.666.. ms -> use value directly below
        bytes.push((end_value & 0xFF) as u8); // +17 low
        bytes.push(((end_value >> 8) & 0xFF) as u8);
        bytes.push(((end_value >> 16) & 0xFF) as u8);
        bytes.push(((end_value >> 24) & 0xFF) as u8);
        // index jumps +22 from marker, then scans to 0x06
        while bytes.len() < marker + 22 {
            bytes.push(0x09);
        }
        bytes.push(0x06);
        bytes.push(0);
        bytes.extend_from_slice(b"Privet");
        bytes.push(0x06);
        bytes.push(0);
        bytes.extend_from_slice(b"Hello");
        bytes.push(0x05);
        bytes.extend(std::iter::repeat_n(0, 64));
        bytes
    }

    #[test]
    fn timeline_mvt_parses_title_languages_and_record_times() {
        let bytes = mvt_sample();
        assert!(TimelineMvt.is_mine_bytes(&bytes, "a.mvt"));
        let mut subtitle = Subtitle::empty();
        TimelineMvt
            .load_subtitle_bytes(&mut subtitle, &bytes, "a.mvt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(texts(&subtitle), vec!["Privet\nHello"]);
        assert!(approx(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_801_800.0 / 1800.0
        ));
        assert!(approx(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_603_000.0 / 1800.0
        ));
        assert!(!TimelineMvt.is_mine_bytes(b"not a timeline file........", "a.mvt"));
        assert!(matches!(
            TimelineMvt.to_bytes(&Subtitle::empty()),
            Err(FormatError::SerializeFailed(_))
        ));
    }

    // --- DaVinci / EDL --------------------------------------------------------

    #[test]
    fn davinci_edl_round_trips_marker_names_and_durations() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Blue marker one",
            TimeCode::new(5000.0),
            TimeCode::new(5000.0 + frames_to_milliseconds(48.0)),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "<i>Second</i> name",
            TimeCode::new(20000.0),
            TimeCode::new(21000.0),
        ));
        let written = DaVinciResolveMarkerEdl
            .to_text(&subtitle, "Timeline".to_string())
            .unwrap();
        assert!(written.contains("TITLE: Timeline"));
        assert!(written.contains("|M:Blue marker one |D:48"));
        assert!(DaVinciResolveMarkerEdl.is_mine(&lines(&written), "a.edl"));

        let mut reread = Subtitle::empty();
        DaVinciResolveMarkerEdl
            .load_subtitle(&mut reread, &lines(&written), "a.edl")
            .unwrap();
        assert_eq!(texts(&reread), vec!["Blue marker one", "Second name"]);
        assert!(approx(
            reread.paragraphs[0].start_time.total_milliseconds(),
            5000.0
        ));
    }

    #[test]
    fn davinci_edl_reads_drop_frame_separators_and_ignores_orphan_markers() {
        let source = "TITLE: x\nFCM: DROP FRAME\n\n\
            |M:Orphan without event |D:10\n\
            001  001      V     C        01:00:05;00 01:00:05;01 01:00:05;00 01:00:05;01\n\
             |C:ResolveColorBlue |M:Marker name |D:120";
        let mut subtitle = Subtitle::empty();
        DaVinciResolveMarkerEdl
            .load_subtitle(&mut subtitle, &lines(source), "a.edl")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["Marker name"]);
        assert!(approx(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            3_605_000.0
        ));
        assert!(!DaVinciResolveMarkerEdl.is_mine(&lines("TITLE: x\nno markers"), "a.edl"));
    }

    #[test]
    fn edl_round_trips_with_black_gap_events() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "First cue",
            TimeCode::new(2000.0),
            TimeCode::new(4000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second cue",
            TimeCode::new(9000.0),
            TimeCode::new(11000.0),
        ));
        let written = Edl.to_text(&subtitle, "Reel A".to_string()).unwrap();
        // Leading BL (first cue starts after 1s), AX, BL gap, AX.
        assert_eq!(written.matches(" BL ").count(), 2);
        assert!(written.contains("* FROM CLIP NAME: First cue"));
        assert!(Edl.is_mine(&lines(&written), "a.edl"));

        let mut reread = Subtitle::empty();
        Edl.load_subtitle(&mut reread, &lines(&written), "a.edl")
            .unwrap();
        assert_eq!(texts(&reread), vec!["First cue", "Second cue"]);
    }

    #[test]
    fn edl_skips_other_comments_and_strips_clip_prefix_variants() {
        let source = concat!(
            "TITLE: x\nFCM: NON-DROP FRAME\n\n",
            "* FROM CLIP: /some/path.mov\n",
            "M2 some motion memory\n",
            "000001  AX       V     C        00:00:01:00 00:00:03:00 00:00:01:00 00:00:03:00\n",
            "* FROM CLIP NAME: Clip One\n",
            "000002  BL       V     C        00:00:03:01 00:00:08:00 00:00:03:01 00:00:08:00\n",
        );
        let mut subtitle = Subtitle::empty();
        Edl.load_subtitle(&mut subtitle, &lines(source), "a.edl")
            .unwrap();
        // Only the real cue survives as text; the trailing BL sentinel is the
        // empty paragraph the C# loader also appends.
        assert_eq!(subtitle.paragraphs[0].text, "Clip One");
        assert!(
            subtitle
                .paragraphs
                .iter()
                .all(|p| p.text != "* FROM CLIP: /some/path.mov")
        );
    }

    // --- QubeMaster / MacSub ---------------------------------------------------

    #[test]
    fn qube_master_round_trips_text_and_times() {
        let source =
            "SubLine1\nSubLine2\n10:01:04:12\n10:01:07:09\n\nNext cue\n10:01:10:00\n10:01:12:00\n";
        let fmt = QubeMasterImport;
        assert!(fmt.is_mine(&lines(source), "a.txt"));
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["SubLine1\nSubLine2", "Next cue"]);
        let written = fmt.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        fmt.load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(texts(&reread), texts(&subtitle));
    }

    #[test]
    fn qube_master_rejects_numbered_entries_and_garbage() {
        let numbered = "1\n00:00:32:07\n00:00:38:04\nSome text\n";
        assert!(!QubeMasterImport.is_mine(&lines(numbered), "a.txt"));
        let mut subtitle = Subtitle::empty();
        QubeMasterImport
            .load_subtitle(&mut subtitle, &lines("not a qube file\n"), "a.txt")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn macsub_round_trips_frame_lines() {
        let fmt = MacSub;
        let source = "/100\nHello world\n/125\n/200\nSecond cue\nline two\n/250\n";
        assert!(fmt.is_mine(&lines(source), "a.txt"));
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(
            texts(&subtitle),
            vec!["Hello world", "Second cue\nline two"]
        );
        let written = fmt.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("/100\nHello world\n/125\n"));
        let mut reread = Subtitle::empty();
        fmt.load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(texts(&reread), texts(&subtitle));
    }

    #[test]
    fn macsub_detection_edges_follow_the_mirrored_digit_rule() {
        assert!(macsub_contains_only_number("/10"));
        assert!(macsub_contains_only_number("/12321"));
        assert!(!macsub_contains_only_number("100"));
        assert!(!macsub_contains_only_number("/12a"));
        assert!(!MacSub.is_mine(&lines("plain text\nno frames here"), "a.txt"));
    }

    // --- MediaTransData ---------------------------------------------------------

    #[test]
    fn media_trans_round_trips_escaped_multiline_text() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Line1 & <two>",
            TimeCode::new(62_150_000.0),
            TimeCode::new(62_161_750.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second\ncue",
            TimeCode::new(62_200_000.0),
            TimeCode::new(62_210_000.0),
        ));
        let written = MediaTransData.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<Count>2</Count>"));
        assert!(written.contains("Line1 &amp; &lt;two&gt;"));
        assert!(written.contains("Second|cue"));
        assert!(MediaTransData.is_mine(&lines(&written), "a.imtpro"));

        let mut reread = Subtitle::empty();
        MediaTransData
            .load_subtitle(&mut reread, &lines(&written), "a.imtpro")
            .unwrap();
        assert_eq!(texts(&reread), vec!["Line1 & <two>", "Second\ncue"]);
    }

    #[test]
    fn media_trans_rejects_documents_without_text_fields() {
        let source = "<MediaTransData><Tracks/></MediaTransData>";
        assert!(!MediaTransData.is_mine(&lines(source), "a.imtpro"));
        let mut subtitle = Subtitle::empty();
        MediaTransData
            .load_subtitle(&mut subtitle, &lines("<broken"), "a.imtpro")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Kanopy -----------------------------------------------------------------

    #[test]
    fn kanopy_round_trips_begin_end_and_br_lines() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "First line\nsecond <i>line</i>",
            TimeCode::new(5706.0),
            TimeCode::new(8289.0),
        ));
        let written = KanopyHtml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("begin=\"5.706\" end=\"8.289\""));
        assert!(written.contains("<span class='ts'>00:05</span>"));
        assert!(KanopyHtml.is_mine(&lines(&written), "a.html"));

        let mut reread = Subtitle::empty();
        KanopyHtml
            .load_subtitle(&mut reread, &lines(&written), "a.html")
            .unwrap();
        assert_eq!(texts(&reread), vec!["First line\nsecond <i>line</i>"]);
        assert!(approx(
            reread.paragraphs[0].start_time.total_milliseconds(),
            5706.0
        ));
    }

    #[test]
    fn kanopy_parses_the_documented_sample_and_refuses_ttml() {
        let source = concat!(
            "<html><body><div>\n",
            "      <a href='#' begin=\"13.037\" end=\"14.961\"><span class='ts'>00:13</span> - A Swiss scientist</a>\n",
            "</div></body></html>"
        );
        let mut subtitle = Subtitle::empty();
        KanopyHtml
            .load_subtitle(&mut subtitle, &lines(source), "a.html")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["- A Swiss scientist"]);

        let ttml = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\" end=\"2s\">x</p></body></tt>";
        assert!(!KanopyHtml.is_mine(&lines(ttml), "a.html"));
    }

    // --- Karaoke ------------------------------------------------------------------

    #[test]
    fn karaoke_parses_times_strips_stars_and_merges_close_cues() {
        let source =
            "59.874 : 1:00.113 : Toa* night\n1:10.500 : 1:12.000 : Far* away\nplain junk line";
        let fmt = KaraokeCdgCreatorText;
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["Toanight", "Faraway"]);
        assert!(approx(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            59_874.0
        ));
        assert!(approx(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            60_113.0
        ));
        assert!(fmt.is_mine(&lines(source), "a.txt"));
        assert!(matches!(
            fmt.to_text(&Subtitle::empty(), "t".to_string()),
            Err(FormatError::SerializeFailed(_))
        ));
    }

    #[test]
    fn karaoke_merges_cues_less_than_a_second_apart() {
        let source = "0:01.000 : 0:02.000 : Hello\n0:02.500 : 0:03.000 : world\\nagain";
        let mut subtitle = Subtitle::empty();
        KaraokeCdgCreatorText
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["Hello world\nagain"]);
        assert!(!KaraokeCdgCreatorText.is_mine(&lines("no times here"), "a.txt"));
    }

    // --- Image Logic ---------------------------------------------------------------

    #[test]
    fn image_logic_round_trips_through_rtf() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello there",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second cue\ncontinued",
            TimeCode::new(5000.0),
            TimeCode::new(7000.0),
        ));
        let written = ImageLogicAutocaption
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.starts_with("{\\rtf1"));
        assert!(ImageLogicAutocaption.is_mine(&lines(&written), "a.rtf"));

        let mut reread = Subtitle::empty();
        ImageLogicAutocaption
            .load_subtitle(&mut reread, &lines(&written), "a.rtf")
            .unwrap();
        assert_eq!(texts(&reread), texts(&subtitle));
        assert!(approx(
            reread.paragraphs[0].end_time.total_milliseconds(),
            3000.0
        ));
    }

    #[test]
    fn image_logic_reads_a_hand_written_rtf_and_rejects_plain_text() {
        let source = "{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}\\f0\\fs24 \
            #\\tab Appearance\\tab Caption\\tab\\par\n\
            \\par\n\
            1\\tab 00:00:01;00\\tab Hand written\\tab\\par\n\
            2\\tab 00:00:03;00\\par\n\
            }";
        let mut subtitle = Subtitle::empty();
        ImageLogicAutocaption
            .load_subtitle(&mut subtitle, &lines(source), "a.rtf")
            .unwrap();
        assert_eq!(texts(&subtitle), vec!["Hand written"]);
        assert!(approx(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3000.0
        ));
        assert!(!ImageLogicAutocaption.is_mine(&lines("plain text"), "a.rtf"));
        let malformed = "{\\rtf1\\ansi {\\fonttbl bad";
        let mut other = Subtitle::empty();
        ImageLogicAutocaption
            .load_subtitle(&mut other, &lines(malformed), "a.rtf")
            .unwrap();
        assert!(other.paragraphs.is_empty());
    }

    // --- Ultech ----------------------------------------------------------------------

    #[test]
    fn ultech_round_trips_cues_through_the_binary_records() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello Ultech",
            TimeCode::new(1000.0),
            TimeCode::new(2500.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "<i>Italic line one</i>",
            TimeCode::new(5000.0),
            TimeCode::new(7500.0),
        ));
        let bytes = Ultech130.to_bytes(&subtitle).unwrap();
        assert!(Ultech130.is_mine_bytes(&bytes, "a.ult"));
        assert!(Ultech130.is_mine_bytes(&bytes, "a.uld"));

        let mut reread = Subtitle::empty();
        Ultech130
            .load_subtitle_bytes(&mut reread, &bytes, "a.ult")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(texts(&reread)[0], "Hello Ultech");
        assert!(texts(&reread)[1].contains("Italic line one"));
        assert!(texts(&reread)[1].starts_with("<i>"));
        assert!(approx(
            reread.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        ));
        assert!(approx(
            reread.paragraphs[1].end_time.total_milliseconds(),
            7500.0
        ));
    }

    #[test]
    fn ultech_detection_needs_the_magic_and_size_window() {
        assert!(!Ultech130.is_mine_bytes(b"too short", "a.ult"));
        let mut bytes = vec![b'X'; 600];
        bytes[..ULTECH_ID.len()].copy_from_slice(ULTECH_ID);
        assert!(Ultech130.is_mine_bytes(&bytes, "a.ult"));
        assert!(!Ultech130.is_mine_bytes(&bytes, "a.srt"));
        let mut subtitle = Subtitle::empty();
        Ultech130
            .load_subtitle_bytes(&mut subtitle, &bytes[..300], "a.ult")
            .unwrap();
        assert!(subtitle.paragraphs.is_empty());
    }
}
