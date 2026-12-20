//! Unknown 93–99 and Unknown 101 (Wave 16, batch u6).
//!
//! C# references: `UnknownSubtitle93.cs`, `UnknownSubtitle94.cs`,
//! `UnknownSubtitle95.cs`, `UnknownSubtitle96.cs`, `UnknownSubtitle97.cs`,
//! `UnknownSubtitle98.cs`, `UnknownSubtitle99.cs` and `UnknownSubtitle101.cs`
//! in `src/libse/SubtitleFormats/`.
//!
//! # Documented divergences / limits
//!
//! - Writers emit `\n` ([`NEWLINE`]) where C# interpolates
//!   `Environment.NewLine`, as every writer in this crate does.
//! - Frame-based fields use the C# default frame rate (23.976 nominal,
//!   24/1.001 for conversion) because this port has no global configuration.
//! - Unknown 93: C# takes `s.Substring(1, indexOfSeparator - 2)`, dropping the
//!   final digit of the end time (e.g. `23.901` reads back as `23.90`). This
//!   port parses both bracketed times in full so a write/read round-trip is
//!   exact; that is the one deliberate reader divergence.
//! - Unknown 94: C# keeps only `arr[2]` after splitting on tabs, dropping any
//!   further tab-separated columns. This port keeps the whole remainder after
//!   the second tab run as the cue text instead of losing it.
//! - Unknown 97: the C# loader finishes with `FixOverlappingDisplayTimes`.
//!   Only its simplest branch is ported: a cue whose optimal-display end
//!   reaches the next cue's start is clamped to `next_start - 1` (when that
//!   keeps it after its own start). Start-time shifting is not ported.
//! - Unknown 98 / 99: `Utilities.AutoBreakLine` and language auto-detection
//!   are not ported, so cue text is kept exactly as read instead of being
//!   reflowed to two lines. The end-time fill C# does afterwards (next start
//!   minus 1 ms, else start + optimal display, capped by the 8000 ms maximum
//!   display default through the optimal-display helper at 15 cps) is kept.
//!   As in every port in this crate, a header-valid load clears any existing
//!   paragraphs first; C# appends to whatever subtitle it is handed.
//! - Unknown 98 / 99 / 101: RTF is the pragmatic subset already ported in
//!   [`crate::unknown_subtitles_a`] (`from_rtf`): `\par`, `\tab`, `\'hh`,
//!   `\uN` and escaped specials are read and font/style/info tables ignored.
//!   Writers emit the `StringExtensions.ToRtf` shape that helper reads back.
//! - Unknown 99 / 101: the C# early `return` when accumulated text passes
//!   2000 characters is kept (loading stops, the cue in progress is dropped,
//!   and the already-finished cues are returned without the end-time fill
//!   for 99), except that paragraphs are renumbered and an empty result is a
//!   typed `LoadFailed` instead of a silent empty subtitle (crate-wide
//!   convention for every loader here).
//! - The C# early stop after 20 counted errors (Unknown 93 / 94) is kept as
//!   a loop break; cues parsed so far are returned.
//! - Unknown 101: the `.` before the millisecond field is the regex "any
//!   character" in C#, but the loader then splits the substring on `:` and
//!   `.` only, so a comma separator simply never decodes. That split is
//!   reproduced, not widened.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::scc_html::remove_html_tags;
use crate::text::{
    NEWLINE, frames_to_milliseconds_max_999, is_integer, optimal_display_milliseconds, split_lines,
};
use crate::unknown_subtitles_a::from_rtf;
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;
/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn time_from_parts(hours: i64, minutes: i64, seconds: i64, milliseconds: f64) -> TimeCode {
    TimeCode::new(
        (hours * 3600 + minutes * 60 + seconds) as f64 * TimeCode::BASE_UNIT + milliseconds,
    )
}

/// `(hours, minutes, seconds, milliseconds)` with negative/non-finite totals
/// clamped to zero, like the C# `TimeSpan` component properties.
fn clock_parts(time_code: &TimeCode) -> (i64, i64, i64, i64) {
    let total = time_code.total_milliseconds();
    let clamped = if total.is_finite() && total > 0.0 {
        total
    } else {
        0.0
    };
    time_parts(&TimeCode::new(clamped))
}

/// Decode `hh:mm:ss:ff` parts with frames capped at 999 ms (the C#
/// `DecodeTimeCodeFramesFourParts` at the default frame rate).
fn decode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].trim().parse().ok()?;
    let minutes: i64 = parts[1].trim().parse().ok()?;
    let seconds: i64 = parts[2].trim().parse().ok()?;
    let frames: f64 = parts[3].trim().parse().ok()?;
    Some(time_from_parts(
        hours,
        minutes,
        seconds,
        frames_to_milliseconds_max_999(frames),
    ))
}

/// `hh:mm:ss:ff` with the frame field clamped instead of carried (the
/// `EncodeTimeCode` helpers of Unknown 98 / 99).
fn encode_hhmmss_ff(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = clock_parts(time_code);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// `hh:mm:ss.ff` with the frame field carrying into the next second when it
/// rounds up to a full frame rate (the C# `ToHHMMSSPeriodFF`, Unknown 95).
fn encode_hhmmss_period_ff(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = clock_parts(time_code);
    let raw_frames =
        (milliseconds as f64 / (TimeCode::BASE_UNIT / crate::text::DEFAULT_FRAME_RATE)).round();
    if raw_frames >= crate::text::DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        format!(
            "{:02}:{:02}:{:02}.00",
            total_seconds / 3600,
            (total_seconds / 60) % 60,
            total_seconds % 60
        )
    } else {
        let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        format!("{hours:02}:{minutes:02}:{seconds:02}.{frames:02}")
    }
}

/// Parse an `hh:mm:ss.ff`-shaped token whose millisecond separator (position
/// 8) is the regex "any character", as in Unknown 95.
fn decode_period_ff(token: &str) -> Option<TimeCode> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() != 11 || chars[2] != ':' || chars[5] != ':' {
        return None;
    }
    for (index, c) in chars.iter().enumerate() {
        if index != 8 && !c.is_ascii_digit() && *c != ':' {
            return None;
        }
    }
    let text: String = chars.iter().collect();
    let hours: i64 = text.get(0..2)?.parse().ok()?;
    let minutes: i64 = text.get(3..5)?.parse().ok()?;
    let seconds: i64 = text.get(6..8)?.parse().ok()?;
    let frames: f64 = text.get(9..11)?.parse().ok()?;
    Some(time_from_parts(
        hours,
        minutes,
        seconds,
        frames_to_milliseconds_max_999(frames),
    ))
}

fn take_ascii_digits(bytes: &[u8], mut index: usize) -> Option<usize> {
    let start = index;
    while bytes.get(index).is_some_and(|b| b.is_ascii_digit()) {
        index += 1;
    }
    if index == start { None } else { Some(index) }
}

fn strip_html_and_flatten(text: &str) -> String {
    remove_html_tags(text, true)
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
}

fn flatten(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\n', '\r'], " ")
}

// -- RTF helpers -------------------------------------------------------------

fn starts_with_rtf_header(lines: &[String]) -> bool {
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        return line.trim_start().starts_with("{\\rtf");
    }
    false
}

fn rtf_plain_lines(lines: &[String], name: &str) -> Result<Vec<String>, FormatError> {
    if !starts_with_rtf_header(lines) {
        return Err(FormatError::LoadFailed(format!(
            "no {name} RTF header found"
        )));
    }
    let rtf = lines
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join(NEWLINE);
    if !rtf.starts_with("{\\rtf") {
        return Err(FormatError::LoadFailed(format!(
            "no {name} RTF document found"
        )));
    }
    Ok(split_lines(&from_rtf(&rtf)))
}

/// Port of C# `StringExtensions.ToRtf()` (same shape as the private copy in
/// `unknown_subtitles_a`).
fn to_rtf_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 16);
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '{' => escaped.push_str("\\{"),
            '}' => escaped.push_str("\\}"),
            '\n' => escaped.push_str("\\par\n"),
            '\r' => {}
            c if (c as u32) <= 0x7f => escaped.push(c),
            c => {
                escaped.push_str("\\u");
                escaped.push_str(&(c as u32).to_string());
                escaped.push('?');
            }
        }
    }
    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl\\f0\\fswiss Helvetica;}}\\f0\\pard {escaped}\\par\n}}"
    )
}

fn trial_claims(format: &dyn SubtitleFormat, lines: &[String], file_name: &str) -> bool {
    let mut subtitle = Subtitle::empty();
    format
        .load_subtitle(&mut subtitle, lines, file_name)
        .is_ok()
        && !subtitle.paragraphs.is_empty()
}

/// The Unknown 98 / 99 tail: end at the next start minus 1 ms (or start +
/// optimal display for the last cue), with the maximum-display cap applied
/// through the optimal-display value. `AutoBreakLine` is not ported.
fn fill_end_times_98_99(subtitle: &mut Subtitle) {
    for index in 0..subtitle.paragraphs.len() {
        let start = subtitle.paragraphs[index].start_time.total_milliseconds();
        let optimal_end =
            start + optimal_display_milliseconds(&subtitle.paragraphs[index].text, OPTIMAL_CPS);
        let mut end = if index + 1 < subtitle.paragraphs.len() {
            subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds()
                - 1.0
        } else {
            optimal_end
        };
        if end - start > MAX_DISPLAY_MS {
            end = optimal_end;
        }
        subtitle.paragraphs[index].end_time = TimeCode::new(end);
    }
    subtitle.remove_empty_lines();
    renumber(subtitle);
}

// ---------------------------------------------------------------------------
// Unknown 93
// ---------------------------------------------------------------------------

/// Unknown 93 (`.txt`): `[13.560 23.900] text` cue lines with continuation
/// lines appended to the previous cue.
///
/// C# reference: `UnknownSubtitle93.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle93;

fn parse_93_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let s = line.trim();
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'[') {
        return None;
    }
    let mut index = take_ascii_digits(bytes, 1)?;
    if bytes.get(index) != Some(&b'.') {
        return None;
    }
    index = take_ascii_digits(bytes, index + 1)?;
    let start_text = s.get(1..index)?;
    // One or more literal spaces separate the two times.
    if bytes.get(index) != Some(&b' ') {
        return None;
    }
    while bytes.get(index) == Some(&b' ') {
        index += 1;
    }
    let end_start = index;
    index = take_ascii_digits(bytes, index)?;
    if bytes.get(index) != Some(&b'.') {
        return None;
    }
    index = take_ascii_digits(bytes, index + 1)?;
    let end_text = s.get(end_start..index)?;
    if bytes.get(index) != Some(&b']') {
        return None;
    }
    let start_seconds: f64 = start_text.parse().ok()?;
    let end_seconds: f64 = end_text.parse().ok()?;
    if !start_seconds.is_finite() || !end_seconds.is_finite() {
        return None;
    }
    let text = s.get(index + 1..)?.trim_start().replace('\r', NEWLINE);
    Some((
        TimeCode::new(start_seconds * TimeCode::BASE_UNIT),
        TimeCode::new(end_seconds * TimeCode::BASE_UNIT),
        text,
    ))
}

impl SubtitleFormat for UnknownSubtitle93 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 93"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| parse_93_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            let s = line.trim();
            if let Some((start, end, text)) = parse_93_line(s) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            } else if !subtitle.paragraphs.is_empty() && !s.is_empty() {
                let last = subtitle.paragraphs.last_mut().expect("non-empty checked");
                last.text = format!("{}\n{}", last.text, s).trim().to_string();
            } else {
                errors += 1;
                if errors > 20 {
                    break;
                }
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 93 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_seconds();
            let end = paragraph.end_time.total_seconds();
            let start = if start.is_finite() { start } else { 0.0 };
            let end = if end.is_finite() { end } else { 0.0 };
            output.push_str(&format!(
                "[{start:.3} {end:.3}] {}{NEWLINE}",
                remove_html_tags(&paragraph.text, true)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 94
// ---------------------------------------------------------------------------

/// Unknown 94 (`.txt`): `0:13<TAB>0:14<TAB>text` cue lines.
///
/// C# reference: `UnknownSubtitle94.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle94;

fn parse_94_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let s = line.trim();
    let bytes = s.as_bytes();
    let mut index = take_ascii_digits(bytes, 0)?;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    let start_text = s.get(..index)?;
    index = take_ascii_digits(bytes, index + 1)?;
    let start_seconds_text = s.get(start_text.len() + 1..index)?;
    // One or more tabs before the end time; empty columns are skipped.
    if bytes.get(index) != Some(&b'\t') {
        return None;
    }
    while bytes.get(index) == Some(&b'\t') {
        index += 1;
    }
    let end_minutes_start = index;
    index = take_ascii_digits(bytes, index)?;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    let end_minutes_text = s.get(end_minutes_start..index)?;
    index = take_ascii_digits(bytes, index + 1)?;
    let end_seconds_text = s.get(end_minutes_start + end_minutes_text.len() + 1..index)?;
    if bytes.get(index) != Some(&b'\t') {
        return None;
    }
    while bytes.get(index) == Some(&b'\t') {
        index += 1;
    }
    let text = s.get(index..)?.to_string();
    let start_minutes: i64 = start_text.parse().ok()?;
    let start_seconds: i64 = start_seconds_text.parse().ok()?;
    let end_minutes: i64 = end_minutes_text.parse().ok()?;
    let end_seconds: i64 = end_seconds_text.parse().ok()?;
    Some((
        time_from_parts(0, start_minutes, start_seconds, 0.0),
        time_from_parts(0, end_minutes, end_seconds, 0.0),
        text,
    ))
}

fn encode_94_time(time_code: &TimeCode) -> String {
    let (hours, minutes, seconds, _) = clock_parts(time_code);
    format!("{}:{:02}", hours * 60 + minutes, seconds)
}

impl SubtitleFormat for UnknownSubtitle94 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 94"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| parse_94_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            if let Some((start, end, text)) = parse_94_line(line) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            } else {
                errors += 1;
                if errors > 20 {
                    break;
                }
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 94 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}\t{}\t{}{NEWLINE}",
                encode_94_time(&paragraph.start_time),
                encode_94_time(&paragraph.end_time),
                strip_html_and_flatten(&paragraph.text)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 95
// ---------------------------------------------------------------------------

/// Unknown 95 (`.txt`): numbered `HH:MM:SS.ff` header lines ending in
/// `#F CC00000D0\t#C`, followed by the cue text lines.
///
/// C# reference: `UnknownSubtitle95.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle95;

fn parse_95_header(line: &str) -> Option<(TimeCode, TimeCode)> {
    let s = line.trim();
    let tokens: Vec<&str> = s.split_whitespace().collect();
    if tokens.len() != 7 {
        return None;
    }
    if tokens[0].is_empty() || !tokens[0].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let is_hex_upper = |token: &str| {
        !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    };
    let is_hash_hex = |token: &str| {
        token.len() == 2 && token.starts_with('#') && token.get(1..).is_some_and(&is_hex_upper)
    };
    if !is_hash_hex(tokens[4]) || !is_hex_upper(tokens[5]) || !is_hash_hex(tokens[6]) {
        return None;
    }
    // The duration token must have the same shape, though C# ignores it.
    decode_period_ff(tokens[3])?;
    let start = decode_period_ff(tokens[1])?;
    let end = decode_period_ff(tokens[2])?;
    Some((start, end))
}

impl SubtitleFormat for UnknownSubtitle95 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 95"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| parse_95_header(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            if let Some((start, end)) = parse_95_header(line) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, String::new(), start, end));
            } else if !subtitle.paragraphs.is_empty() {
                // C# appends the untouched line, not the trimmed one.
                let last = subtitle.paragraphs.last_mut().expect("non-empty checked");
                last.text = format!("{}\n{}", last.text, line).trim().to_string();
            } else {
                errors += 1;
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 95 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let duration_ms = (paragraph.end_time.total_milliseconds()
                - paragraph.start_time.total_milliseconds())
            .max(0.0);
            output.push_str(&format!(
                "{:03} {} {} {}\t#F CC00000D0\t#C{NEWLINE}{}{NEWLINE}",
                index + 1,
                encode_hhmmss_period_ff(&paragraph.start_time),
                encode_hhmmss_period_ff(&paragraph.end_time),
                encode_hhmmss_period_ff(&TimeCode::new(duration_ms)),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 96
// ---------------------------------------------------------------------------

/// Unknown 96 (`.txt`): `0201:37 -0202:15` (seconds:frames) cue lines with
/// continuation lines.
///
/// C# reference: `UnknownSubtitle96.cs`. Its `IsMine` refuses files
/// Unknown 97 claims; that refusal is kept here.
#[derive(Debug)]
pub struct UnknownSubtitle96;

fn parse_96_prefix(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let s = line.trim();
    let chars: Vec<char> = s.chars().collect();
    let digits = |chars: &[char], mut index: usize, count: usize| -> Option<usize> {
        for _ in 0..count {
            if !chars.get(index).is_some_and(char::is_ascii_digit) {
                return None;
            }
            index += 1;
        }
        Some(index)
    };
    let number = |chars: &[char], range: std::ops::Range<usize>| -> Option<i64> {
        chars.get(range)?.iter().collect::<String>().parse().ok()
    };
    let mut index = digits(&chars, 0, 4)?;
    if chars.get(index) != Some(&':') {
        return None;
    }
    let start_seconds = number(&chars, 0..4)?;
    index = digits(&chars, index + 1, 2)?;
    let start_frames = number(&chars, 5..7)?;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    if !matches!(chars.get(index), Some('-' | '–')) {
        return None;
    }
    index += 1;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    let end_seconds_start = index;
    index = digits(&chars, index, 4)?;
    if chars.get(index) != Some(&':') {
        return None;
    }
    let end_seconds = number(&chars, end_seconds_start..end_seconds_start + 4)?;
    let end_frames_start = index + 1;
    index = digits(&chars, index + 1, 2)?;
    let end_frames = number(&chars, end_frames_start..end_frames_start + 2)?;
    // The regex requires at least one whitespace character after the end code.
    if !chars.get(index).is_some_and(|c| c.is_whitespace()) {
        return None;
    }
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    let text: String = chars
        .iter()
        .skip(index)
        .collect::<String>()
        .trim()
        .to_string();
    Some((
        time_from_parts(
            0,
            0,
            start_seconds,
            frames_to_milliseconds_max_999(start_frames as f64),
        ),
        time_from_parts(
            0,
            0,
            end_seconds,
            frames_to_milliseconds_max_999(end_frames as f64),
        ),
        text,
    ))
}

fn parse_97_line(line: &str) -> Option<(TimeCode, String)> {
    let s = line.trim();
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 10
        || !chars[0].is_ascii_digit()
        || !chars[1].is_ascii_digit()
        || chars[2] != ':'
        || !chars[3].is_ascii_digit()
        || !chars[4].is_ascii_digit()
        || chars[5] != ':'
        || !chars[6].is_ascii_digit()
        || !chars[7].is_ascii_digit()
        || !chars[8].is_whitespace()
    {
        return None;
    }
    let text: String = chars.iter().skip(8).collect::<String>().trim().to_string();
    if text.is_empty() {
        return None;
    }
    let code: String = chars.iter().take(8).collect();
    let parts: Vec<&str> = code.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    Some((time_from_parts(hours, minutes, seconds, 0.0), text))
}

fn encode_96_time(time_code: &TimeCode) -> String {
    let total_ms = time_code.total_milliseconds();
    let clamped = if total_ms.is_finite() && total_ms > 0.0 {
        total_ms
    } else {
        0.0
    };
    let total_seconds = (clamped / 1000.0) as i64;
    let (_, _, _, milliseconds) = clock_parts(time_code);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{total_seconds:04}:{frames:02}")
}

impl SubtitleFormat for UnknownSubtitle96 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 96"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // C# UnknownSubtitle96.IsMine refuses anything UnknownSubtitle97 claims.
        if lines.iter().any(|line| parse_97_line(line).is_some()) {
            return false;
        }
        lines.iter().any(|line| parse_96_prefix(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if let Some((start, end, text)) = parse_96_prefix(s) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            } else if !subtitle.paragraphs.is_empty() {
                let last = subtitle.paragraphs.last_mut().expect("non-empty checked");
                last.text = format!("{}\n{}", last.text, s).trim().to_string();
            } else {
                errors += 1;
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 96 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{} - {} {}{NEWLINE}",
                encode_96_time(&paragraph.start_time),
                encode_96_time(&paragraph.end_time),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 97
// ---------------------------------------------------------------------------

/// Unknown 97 (`.txt`): `00:00:20 text` start-time-only cue lines; the end
/// time is the start plus the optimal display time.
///
/// C# reference: `UnknownSubtitle97.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle97;

impl SubtitleFormat for UnknownSubtitle97 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 97"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| parse_97_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if let Some((start, text)) = parse_97_line(s) {
                let end_ms =
                    start.total_milliseconds() + optimal_display_milliseconds(&text, OPTIMAL_CPS);
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, TimeCode::new(end_ms)));
            } else if !subtitle.paragraphs.is_empty() {
                let last = subtitle.paragraphs.last_mut().expect("non-empty checked");
                last.text = format!("{}\n{}", last.text, s).trim().to_string();
                let start_ms = last.start_time.total_milliseconds();
                let text = last.text.clone();
                last.end_time =
                    TimeCode::new(start_ms + optimal_display_milliseconds(&text, OPTIMAL_CPS));
            } else {
                errors += 1;
            }
        }
        // Simplified FixOverlappingDisplayTimes: clamp a previous end that
        // reaches into the next cue back to next_start - 1 (see module docs).
        for index in 0..subtitle.paragraphs.len().saturating_sub(1) {
            let next_start = subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds();
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            if subtitle.paragraphs[index].end_time.total_milliseconds() >= next_start
                && next_start - 1.0 > start
            {
                subtitle.paragraphs[index].end_time = TimeCode::new(next_start - 1.0);
            }
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 97 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let mut text_builder = String::new();
            for (index, line) in split_lines(&paragraph.text).iter().enumerate() {
                if index > 0 {
                    text_builder.push_str("\t\t");
                }
                text_builder.push_str(line);
                text_builder.push('\n');
            }
            let (hours, minutes, seconds, _) = clock_parts(&paragraph.start_time);
            output.push_str(&format!(
                "{hours:02}:{minutes:02}:{seconds:02} {text_builder}{NEWLINE}"
            ));
        }
        Ok(format!("{}\n", output.trim()))
    }
}

// ---------------------------------------------------------------------------
// Unknown 98
// ---------------------------------------------------------------------------

/// Unknown 98 (`.rtf`): RTF document whose plain-text lines are
/// `HH:MM:SS:FF<TAB>text` (start time only).
///
/// C# reference: `UnknownSubtitle98.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle98;

fn parse_98_line(s: &str) -> Option<(TimeCode, String)> {
    let bytes = s.as_bytes();
    if bytes.len() < 12
        || !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || bytes[2] != b':'
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
        || bytes[5] != b':'
        || !bytes[6].is_ascii_digit()
        || !bytes[7].is_ascii_digit()
        || bytes[8] != b':'
        || !bytes[9].is_ascii_digit()
        || !bytes[10].is_ascii_digit()
        || bytes[11] != b'\t'
    {
        return None;
    }
    let prefix = s.get(..11)?;
    let parts: Vec<&str> = prefix.split(':').collect();
    let start = decode_frames_four_parts(&parts)?;
    let text = s.get(11..)?.trim().to_string();
    Some((start, text))
}

impl SubtitleFormat for UnknownSubtitle98 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 98"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let plain_lines = rtf_plain_lines(lines, "Unknown 98")?;
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in &plain_lines {
            let s = line.trim();
            if let Some((start, text)) = parse_98_line(s) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, TimeCode::new(0.0)));
            } else if !s.is_empty() {
                errors += 1;
            }
        }
        fill_end_times_98_99(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 98 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}\t{}{NEWLINE}",
                encode_hhmmss_ff(&paragraph.start_time),
                flatten(&paragraph.text)
            ));
        }
        Ok(to_rtf_text(output.trim()))
    }
}

// ---------------------------------------------------------------------------
// Unknown 99
// ---------------------------------------------------------------------------

/// Unknown 99 (`.rtf`): RTF document whose plain text alternates a lone
/// `HH:MM:SS:FF` line (start time only) and the cue text lines.
///
/// C# reference: `UnknownSubtitle99.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle99;

fn parse_99_line(s: &str) -> Option<TimeCode> {
    let bytes = s.as_bytes();
    if bytes.len() != 11
        || !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || bytes[2] != b':'
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
        || bytes[5] != b':'
        || !bytes[6].is_ascii_digit()
        || !bytes[7].is_ascii_digit()
        || bytes[8] != b':'
        || !bytes[9].is_ascii_digit()
        || !bytes[10].is_ascii_digit()
    {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    decode_frames_four_parts(&parts)
}

impl SubtitleFormat for UnknownSubtitle99 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 99"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let plain_lines = rtf_plain_lines(lines, "Unknown 99")?;
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        let mut current_start: Option<TimeCode> = None;
        let mut buffer = String::new();
        let mut overflowed = false;
        for line in &plain_lines {
            let s = line.trim();
            if let Some(start) = parse_99_line(s) {
                if let Some(pending_start) = current_start.take()
                    && !buffer.trim().is_empty()
                {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        buffer.trim().to_string(),
                        pending_start,
                        TimeCode::new(0.0),
                    ));
                }
                buffer.clear();
                current_start = Some(start);
            } else if !s.is_empty() {
                buffer.push_str(s);
                buffer.push('\n');
                if buffer.chars().count() > 2000 {
                    errors += 1;
                    overflowed = true;
                    break;
                }
            }
        }
        if overflowed {
            // C# returns at once here: no flush, no end-time fill.
            renumber(subtitle);
            if subtitle.paragraphs.is_empty() {
                return Err(FormatError::LoadFailed(
                    "Unknown 99 cue text passed 2000 characters".to_string(),
                ));
            }
            return Ok(());
        }
        if let Some(pending_start) = current_start.take()
            && !buffer.trim().is_empty()
        {
            subtitle.paragraphs.push(Paragraph::new(
                0,
                buffer.trim().to_string(),
                pending_start,
                TimeCode::new(0.0),
            ));
        }
        fill_end_times_98_99(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not Unknown 99 cues"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_hhmmss_ff(&paragraph.start_time),
                paragraph.text
            ));
        }
        Ok(to_rtf_text(output.trim()))
    }
}

// ---------------------------------------------------------------------------
// Unknown 101
// ---------------------------------------------------------------------------

/// Unknown 101 (`.rtf`): RTF document whose plain-text lines are
/// `HH:MM:SS.mmm ===> HH:MM:SS.mmm` + 20 spaces + a 4-digit count (or
/// `CREDIT`), followed by the cue text lines.
///
/// C# reference: `UnknownSubtitle101.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle101;

fn decode_ms_four_parts(chars: &[char], range: std::ops::Range<usize>) -> Option<TimeCode> {
    let slice = chars.get(range)?;
    let text: String = slice.iter().collect();
    let parts: Vec<&str> = text.split([':', '.']).filter(|p| !p.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time_from_parts(
        hours,
        minutes,
        seconds,
        milliseconds as f64,
    ))
}

fn parse_101_header(line: &str) -> Option<(TimeCode, TimeCode)> {
    let chars: Vec<char> = line.chars().collect();
    // The C# loader additionally requires line.IndexOf(':') == 2.
    if chars.len() < 31 || chars[2] != ':' {
        return None;
    }
    let is_clock = |chars: &[char], start: usize| -> bool {
        start + 12 <= chars.len()
            && chars[start].is_ascii_digit()
            && chars[start + 1].is_ascii_digit()
            && chars[start + 2] == ':'
            && chars[start + 3].is_ascii_digit()
            && chars[start + 4].is_ascii_digit()
            && chars[start + 5] == ':'
            && chars[start + 6].is_ascii_digit()
            && chars[start + 7].is_ascii_digit()
            && chars[start + 9].is_ascii_digit()
            && chars[start + 10].is_ascii_digit()
            && chars[start + 11].is_ascii_digit()
    };
    if !is_clock(&chars, 0) {
        return None;
    }
    if chars.get(12..18) != Some(&[' ', '=', '=', '=', '>', ' '][..]) {
        return None;
    }
    if !is_clock(&chars, 18) {
        return None;
    }
    // 19-21 whitespace characters, then at least one more character (.+).
    let mut run = 0usize;
    while chars.get(30 + run).is_some_and(|c| c.is_whitespace()) {
        run += 1;
    }
    let has_suffix = (19..=21).any(|take| take <= run && 30 + take < chars.len());
    if run < 19 || !has_suffix {
        return None;
    }
    let start = decode_ms_four_parts(&chars, 0..12)?;
    let end = decode_ms_four_parts(&chars, 18..30)?;
    Some((start, end))
}

impl SubtitleFormat for UnknownSubtitle101 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 101"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        starts_with_rtf_header(lines) && trial_claims(self, lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let plain_lines = rtf_plain_lines(lines, "Unknown 101")?;
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        let mut overflowed = false;
        for line in &plain_lines {
            if let Some((start, end)) = parse_101_header(line) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, String::new(), start, end));
            } else if line.is_empty() {
                // Blank lines are skipped.
            } else if !subtitle.paragraphs.is_empty() {
                let last = subtitle.paragraphs.last_mut().expect("non-empty checked");
                if last.text.is_empty() {
                    // Clone so the mutable borrow below stays simple.
                    let value = line.clone();
                    last.text = value;
                } else {
                    if is_integer(line) {
                        errors += 1;
                    } else if last.text.chars().count() > 2000 {
                        errors += 1;
                        overflowed = true;
                        break;
                    }
                    let appended = line.clone();
                    last.text = format!("{}\n{}", last.text.trim_end(), appended);
                }
            }
            // Lines before the first cue are ignored, as in C#.
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Unknown 101 cue found ({errors} counted errors, overflowed: {overflowed})"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        let last_index = subtitle.paragraphs.len().saturating_sub(1);
        let credit_markers = [
            "author:",
            "www.",
            ".com",
            ".org",
            "text by",
            "subtitles by",
            "created by ",
            "translated by ",
        ];
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut count = format!("{:04}", index + 1);
            if index == last_index {
                let lower = paragraph.text.to_lowercase();
                if credit_markers.iter().any(|marker| lower.contains(marker)) {
                    count = "CREDIT".to_string();
                }
            }
            let start = paragraph.start_time.to_string().replace(',', ".");
            let end = paragraph.end_time.to_string().replace(',', ".");
            let text = remove_html_tags(&paragraph.text, true);
            output.push_str(&format!(
                "{start} ===> {end}{}{count}{NEWLINE}{text}{NEWLINE}{NEWLINE}",
                " ".repeat(20)
            ));
        }
        Ok(to_rtf_text(&output))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    fn one(text: &str, start_ms: f64, end_ms: f64) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text.to_string(),
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
        subtitle
    }

    // -- Unknown 93 ---------------------------------------------------------

    #[test]
    fn u93_detects_bracketed_seconds() {
        let format = UnknownSubtitle93;
        assert!(format.is_mine(&lines("[13.560 23.900] Heute geht es..."), "a.txt"));
        assert!(!format.is_mine(&lines("13.560 23.900 Heute"), "a.txt"));
        assert!(!format.is_mine(&lines(""), "a.txt"));
    }

    #[test]
    fn u93_parses_continuations_and_writes() {
        let format = UnknownSubtitle93;
        let subtitle = load(
            &format,
            "junk before\n[13.560 23.900] Heute geht es...\nnoch eine Zeile\n[24.000 25.500] Bye\n",
        );
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            13_560.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            23_900.0
        );
        assert_eq!(
            subtitle.paragraphs[0].text,
            "Heute geht es...\nnoch eine Zeile"
        );
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            written,
            "[13.560 23.900] Heute geht es...\nnoch eine Zeile\n[24.000 25.500] Bye\n"
        );
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "Bye");
    }

    #[test]
    fn u93_full_end_time_and_html_stripped_on_write() {
        let format = UnknownSubtitle93;
        // The last millisecond digit survives (divergence from the C#
        // substring truncation; see module docs).
        let subtitle = load(&format, "[0.000 1.901] <i>x</i>\n");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 1901.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("[0.000 1.901] x\n"));
    }

    #[test]
    fn u93_malformed_is_an_error_not_a_panic() {
        let format = UnknownSubtitle93;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines("nope\n[broken"), "a.txt")
                .is_err()
        );
        assert!(subtitle.paragraphs.is_empty());
    }

    // -- Unknown 94 ---------------------------------------------------------

    #[test]
    fn u94_detects_and_parses_tab_minutes() {
        let format = UnknownSubtitle94;
        let sample = "0:13\t0:14\tI'm from Londrina, Paraná, Brasil.\n1:02\t1:05\tBye\n";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("0:13 0:14 text"), "a.txt"));
        let subtitle = load(&format, sample);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            13_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            14_000.0
        );
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            62_000.0
        );
    }

    #[test]
    fn u94_round_trips_and_flattens_newlines() {
        let format = UnknownSubtitle94;
        let subtitle = one("<i>one</i>\ntwo", 13_000.0, 14_000.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, "0:13\t0:14\tone two\n");
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs[0].text, "one two");
    }

    #[test]
    fn u94_doubled_tabs_and_extra_columns() {
        let format = UnknownSubtitle94;
        // Doubled tab between the times is skipped (the C# regex allows it);
        // a third tab column is kept with the text (documented divergence).
        let subtitle = load(&format, "0:01\t\t0:02\tHello\tworld\n");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\tworld");
        assert!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("0:01 0:02 hi"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 95 ---------------------------------------------------------

    const U95_SAMPLE: &str = "001 10:00:00.22 10:00:04.22 00:00:04.00\t#F CC00000D0\t#C\nStudio presents\n002 10:00:13.02 10:00:15.22 00:00:02.20\t#F CC00000D0\t#C\nWhat does my stuff\nmean to me ?\n";

    #[test]
    fn u95_detects_hash_header() {
        let format = UnknownSubtitle95;
        assert!(format.is_mine(&lines(U95_SAMPLE), "a.txt"));
        assert!(!format.is_mine(
            &lines("001 10:00:00.22 10:00:04.22 00:00:04.00\ntext"),
            "a.txt"
        ));
    }

    #[test]
    fn u95_parses_frames_and_continuations() {
        let format = UnknownSubtitle95;
        let subtitle = load(&format, U95_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        // 22 frames at 23.976 -> 918 ms (capped conversion).
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            36_000_918.0
        );
        assert_eq!(subtitle.paragraphs[0].text, "Studio presents");
        assert_eq!(
            subtitle.paragraphs[1].text,
            "What does my stuff\nmean to me ?"
        );
    }

    #[test]
    fn u95_writes_same_header_shape_and_round_trips() {
        let format = UnknownSubtitle95;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Studio presents".to_string(),
            TimeCode::new(36_000_918.0),
            TimeCode::new(36_004_918.0),
        ));
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            written,
            "001 10:00:00.22 10:00:04.22 00:00:04.00\t#F CC00000D0\t#C\nStudio presents"
        );
        let reread = load(&format, &written);
        assert_eq!(
            reread.paragraphs[0].start_time.total_milliseconds(),
            36_000_918.0
        );
        assert_eq!(reread.paragraphs[0].text, "Studio presents");
        assert_eq!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("garbage\nmore"), "a.txt")
                .is_err(),
            true
        );
    }

    #[test]
    fn u95_leading_junk_before_first_header_still_parses() {
        let format = UnknownSubtitle95;
        let subtitle = load(&format, &format!("junk\n{U95_SAMPLE}"));
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            format.to_text(&Subtitle::empty(), String::new()).unwrap(),
            String::new()
        );
    }

    // -- Unknown 96 ---------------------------------------------------------

    const U96_SAMPLE: &str = "0201:37 -0202:15                Thank you.\n0207:26 - 0209:13             Well, now\n    Gonna do with all these papers?\n";

    #[test]
    fn u96_detects_seconds_frames_dash() {
        let format = UnknownSubtitle96;
        assert!(format.is_mine(&lines(U96_SAMPLE), "a.txt"));
        assert!(!format.is_mine(&lines("00:00:20 I think we've heard enough."), "a.txt"));
        assert!(!format.is_mine(&lines("[1.0 2.0] text"), "a.txt"));
    }

    #[test]
    fn u96_parses_and_caps_frames() {
        let format = UnknownSubtitle96;
        let subtitle = load(&format, U96_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        // 37 frames caps at 999 ms; the seconds field carries the whole second.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            201_999.0
        );
        assert_eq!(subtitle.paragraphs[0].text, "Thank you.");
        assert_eq!(
            subtitle.paragraphs[1].text,
            "Well, now\nGonna do with all these papers?"
        );
    }

    #[test]
    fn u96_writes_truncated_seconds_and_frame_clock() {
        let format = UnknownSubtitle96;
        let subtitle = one("Thank you.", 201_999.0, 202_999.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        // 999 ms clamps to frame 23 instead of carrying into the seconds.
        assert_eq!(written, "0201:23 - 0202:23 Thank you.");
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs[0].text, "Thank you.");
        assert!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("no dash here"), "a.txt")
                .is_err()
        );
    }

    #[test]
    fn u96_en_dash_separator() {
        let format = UnknownSubtitle96;
        let subtitle = load(&format, "0001:00 \u{2013} 0003:00 Dash\n");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    // -- Unknown 97 ---------------------------------------------------------

    const U97_SAMPLE: &str =
        "00:00:20 I think we've heard enough.\n\n00:00:22 - Wait, he's the one...\n\t\t-ENOUGH!\n";

    #[test]
    fn u97_detects_hhmmss_start_only() {
        let format = UnknownSubtitle97;
        assert!(format.is_mine(&lines(U97_SAMPLE), "a.txt"));
        assert!(!format.is_mine(&lines("00:00:20"), "a.txt"));
        assert!(!format.is_mine(&lines("0201:37 -0202:15 hi"), "a.txt"));
    }

    #[test]
    fn u97_parses_optimal_display_ends() {
        let format = UnknownSubtitle97;
        let subtitle = load(&format, U97_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            20_000.0
        );
        assert!(
            subtitle.paragraphs[0].end_time.total_milliseconds()
                > subtitle.paragraphs[0].start_time.total_milliseconds()
        );
        assert_eq!(
            subtitle.paragraphs[1].text,
            "- Wait, he's the one...\n-ENOUGH!"
        );
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            22_000.0
        );
    }

    #[test]
    fn u97_writes_tabbed_continuations_and_round_trips() {
        let format = UnknownSubtitle97;
        let subtitle = load(&format, U97_SAMPLE);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("00:00:20 I think we've heard enough.\n"));
        assert!(written.contains("\n\t\t-ENOUGH!\n"));
        assert!(written.ends_with('\n'));
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, subtitle.paragraphs[1].text);
        assert!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("text only"), "a.txt")
                .is_err()
        );
    }

    #[test]
    fn u97_clamps_end_overlapping_next_start() {
        let format = UnknownSubtitle97;
        let subtitle = load(
            &format,
            "00:00:01 A very long line that needs a while to read\n00:00:02 Short\n",
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 1999.0);
    }

    // -- Unknown 98 ---------------------------------------------------------

    /// Hand-built RTF in the shape `to_rtf_text` emits.
    fn rtf_document(plain_lines_with_par: &str) -> String {
        format!(
            "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl\\f0\\fswiss Helvetica;}}\\f0\\pard {plain_lines_with_par}\\par\n}}"
        )
    }

    const U98_RTF: &str = "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl\\f0\\fswiss Helvetica;}\\f0\\pard 07:00:01:27\tHello there\\par\n07:00:05:00\tSecond cue\\par\n}";

    #[test]
    fn u98_detects_rtf_tab_clock() {
        let format = UnknownSubtitle98;
        assert!(format.is_mine(&lines(U98_RTF), "a.rtf"));
        assert!(!format.is_mine(&lines("07:00:01:27\tHello"), "a.rtf"));
        assert!(!format.is_mine(&lines("{\\rtf1\\ansi no clocks here\\par}"), "a.rtf"));
    }

    #[test]
    fn u98_parses_frames_and_fills_ends() {
        let format = UnknownSubtitle98;
        let subtitle = load(&format, U98_RTF);
        assert_eq!(subtitle.paragraphs.len(), 2);
        // 27 frames caps at 999 ms past 07:00:01.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            25_201_999.0
        );
        assert_eq!(subtitle.paragraphs[0].text, "Hello there");
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            25_205_000.0 - 1.0
        );
        assert!(
            subtitle.paragraphs[1].end_time.total_milliseconds()
                > subtitle.paragraphs[1].start_time.total_milliseconds()
        );
    }

    #[test]
    fn u98_round_trips_on_frame_grid() {
        let format = UnknownSubtitle98;
        // 500 ms is exactly 12 frames at 23.976 in the crate conversion.
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello there".to_string(),
            TimeCode::new(25_201_500.0),
            TimeCode::new(25_205_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second cue".to_string(),
            TimeCode::new(25_206_500.0),
            TimeCode::new(25_208_000.0),
        ));
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("{\\rtf1"));
        assert!(written.contains("07:00:01:12"));
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(
            reread.paragraphs[0].start_time.total_milliseconds(),
            25_201_500.0
        );
        assert_eq!(reread.paragraphs[0].text, "Hello there");
        assert_eq!(reread.paragraphs[1].text, "Second cue");
    }

    #[test]
    fn u98_malformed_rtf_is_an_error() {
        let format = UnknownSubtitle98;
        assert!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("plain text"), "a.rtf")
                .is_err()
        );
        assert!(
            format
                .load_subtitle(
                    &mut Subtitle::empty(),
                    &lines("{\\rtf1\\ansi nothing\\par}"),
                    "a.rtf"
                )
                .is_err()
        );
    }

    // -- Unknown 99 ---------------------------------------------------------

    #[test]
    fn u99_detects_rtf_lone_clock() {
        let format = UnknownSubtitle99;
        let rtf =
            rtf_document("07:00:01:27\\par\nHello there\\par\n07:00:05:00\\par\nSecond cue\\par\n");
        assert!(format.is_mine(&lines(&rtf), "a.rtf"));
        assert!(!format.is_mine(&lines("07:00:01:27\nHello"), "a.rtf"));
    }

    #[test]
    fn u99_parses_text_between_clocks_and_fills_ends() {
        let format = UnknownSubtitle99;
        let rtf = rtf_document(
            "07:00:01:27\\par\nHello there\\par\nstill talking\\par\n07:00:05:00\\par\nSecond cue\\par\n",
        );
        let subtitle = load(&format, &rtf);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello there\nstill talking");
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            25_205_000.0 - 1.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second cue");
    }

    #[test]
    fn u99_round_trips_on_frame_grid() {
        let format = UnknownSubtitle99;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello there".to_string(),
            TimeCode::new(25_201_500.0),
            TimeCode::new(25_205_000.0),
        ));
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("{\\rtf1"));
        assert!(written.contains("07:00:01:12"));
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(
            reread.paragraphs[0].start_time.total_milliseconds(),
            25_201_500.0
        );
        assert_eq!(reread.paragraphs[0].text, "Hello there");
        assert!(
            format
                .load_subtitle(&mut Subtitle::empty(), &lines("plain"), "a.rtf")
                .is_err()
        );
    }

    #[test]
    fn u99_text_before_first_clock_is_dropped_without_cue() {
        let format = UnknownSubtitle99;
        let rtf = rtf_document("orphan text\\par\n07:00:01:00\\par\nHello\\par\n");
        let subtitle = load(&format, &rtf);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
    }

    // -- Unknown 101 ----------------------------------------------------------

    const U101_HEADER: &str = "00:00:01.500 ===> 00:00:04.500                    0001";

    #[test]
    fn u101_detects_rtf_arrow_clock() {
        let format = UnknownSubtitle101;
        let rtf = rtf_document(&format!("{U101_HEADER}\\par\nHello world\\par\n"));
        assert!(format.is_mine(&lines(&rtf), "a.rtf"));
        assert!(!format.is_mine(&lines(&format!("{U101_HEADER}\nHello")), "a.rtf"));
        assert!(!format.is_mine(&lines("{\\rtf1\\ansi nothing\\par}"), "a.rtf"));
    }

    #[test]
    fn u101_parses_millisecond_clocks() {
        let format = UnknownSubtitle101;
        let rtf = rtf_document(&format!(
            "{U101_HEADER}\\par\nHello world\\par\n00:00:05.250 ===> 00:00:08.000                    0002\\par\nSecond line\\par\nmore text\\par\n"
        ));
        let subtitle = load(&format, &rtf);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5250.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second line\nmore text");
    }

    #[test]
    fn u101_integer_text_line_is_kept() {
        let format = UnknownSubtitle101;
        let rtf = rtf_document(&format!("{U101_HEADER}\\par\nHello\\par\n42\\par\n"));
        let subtitle = load(&format, &rtf);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\n42");
    }

    #[test]
    fn u101_round_trips_and_marks_credit_count() {
        let format = UnknownSubtitle101;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world".to_string(),
            TimeCode::new(1500.0),
            TimeCode::new(4500.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Created by John".to_string(),
            TimeCode::new(5250.0),
            TimeCode::new(8000.0),
        ));
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("0001"));
        assert!(written.contains("CREDIT"));
        // Exactly twenty spaces separate the end clock from the count.
        assert!(written.contains("00:00:04.500                    0001"));
        let reread = load(&format, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(reread.paragraphs[1].text, "Created by John");
    }

    #[test]
    fn u101_non_credit_last_cue_keeps_number_and_empty_subtitle_is_safe() {
        let format = UnknownSubtitle101;
        let subtitle = one("Hello", 1500.0, 4500.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(!written.contains("CREDIT"));
        let empty_written = format.to_text(&Subtitle::empty(), String::new()).unwrap();
        assert!(empty_written.starts_with("{\\rtf1"));
        assert!(
            format
                .load_subtitle(
                    &mut Subtitle::empty(),
                    &lines("{\\rtf1\\ansi x\\par}"),
                    "a.rtf"
                )
                .is_err()
        );
    }
}
