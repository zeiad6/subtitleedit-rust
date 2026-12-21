//! Unknown 59 … Unknown 69 (Wave 16, batch U3).
//!
//! C# references: `UnknownSubtitle59.cs` … `UnknownSubtitle69.cs` in
//! `src/libse/SubtitleFormats/`.
//!
//! # Documented divergences / limits
//!
//! - Writers emit `\n` ([`NEWLINE`]) where the C# code interpolates
//!   `Environment.NewLine`, as every writer in this crate does.
//! - Frame fields use the C# default frame rate (23.976 nominal) because this
//!   port has no global configuration.
//! - `Utilities.AutoBreakLine` (Unknown 59 / 65) is not ported, so cue text is
//!   kept exactly as read instead of being reflowed.
//! - Detection mirrors the C# base `IsMine`, which is a trial load kept only
//!   when more cues than errors were counted. Where a numeric field overflows
//!   an integer the C# loader counts an error while this port treats the line
//!   as ordinary text; no cue is lost either way.
//! - Digit and whitespace classes in the hand-written matchers are ASCII,
//!   while the C# regexes use Unicode `\d` / `\s`.
//! - Unknown 62's `[NN]` suffix is the C# `p.Text.Length` (UTF-16 code units);
//!   this port counts UTF-16 units too, so astral text matches.
//! - Unknown 63 / 66 / 69 print a negative duration as zero: the clock helper
//!   clamps out-of-range totals, while C# would show negative components.
//! - Unknown 67 parses XML by hand: a `<Data>` root is required (the only root
//!   the writer emits), child `<Cue>` elements are read, CDATA and the five
//!   named entities plus numeric character references are understood. DTDs,
//!   namespaces and processing instructions are not.
//! - Unknown 68's header is written verbatim (the C# default header text) and
//!   read back line by line; `|` and `♪` swap exactly as in C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::line_format_helpers::{
    encode_clock, encode_clock_carried, encode_clock_unpadded_hours, renumber,
};
use crate::scc_html::remove_html_tags;
use crate::text::{
    NEWLINE, frames_to_milliseconds_max_999, is_integer, optimal_display_milliseconds,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_MS_BETWEEN_LINES: f64 = 24.0;
/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn new_paragraph() -> Paragraph {
    Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0))
}

fn zero_time() -> TimeCode {
    TimeCode::new(0.0)
}

fn time_from_parts(hours: i64, minutes: i64, seconds: i64, milliseconds: f64) -> TimeCode {
    TimeCode::new(
        (hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds as f64) * TimeCode::BASE_UNIT
            + milliseconds,
    )
}

/// Append one line to a cue text the way `(text + Environment.NewLine + line).Trim()` does.
fn append_trimmed(text: &str, line: &str) -> String {
    format!("{text}{NEWLINE}{line}").trim().to_string()
}

fn remove_empty_lines(paragraphs: &mut Vec<Paragraph>) {
    paragraphs.retain(|p| !p.text.chars().all(|c| c.is_whitespace() || c.is_control()));
}

fn finish_load(
    subtitle: &mut Subtitle,
    paragraphs: Vec<Paragraph>,
    errors: usize,
    format_name: &str,
) -> Result<(), FormatError> {
    subtitle.paragraphs = paragraphs;
    renumber(subtitle);
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no {format_name} cue found ({errors} counted errors)"
        )));
    }
    Ok(())
}

/// Two ASCII digits at `index`.
fn two_digits(bytes: &[u8], index: usize) -> bool {
    index + 1 < bytes.len() && bytes[index].is_ascii_digit() && bytes[index + 1].is_ascii_digit()
}

/// Consume one or more ASCII digits, returning the index after them.
fn ascii_digits(bytes: &[u8], mut index: usize) -> Option<usize> {
    let start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    (index > start).then_some(index)
}

/// `\d\d:\d\d:\d\d` at `start`.
fn hhmmss_at(bytes: &[u8], start: usize) -> bool {
    two_digits(bytes, start)
        && bytes.get(start + 2) == Some(&b':')
        && two_digits(bytes, start + 3)
        && bytes.get(start + 5) == Some(&b':')
        && two_digits(bytes, start + 6)
}

/// Consume one or more ASCII whitespace bytes.
fn skip_ws(bytes: &[u8], mut index: usize) -> Option<usize> {
    let start = index;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    (index > start).then_some(index)
}

/// C# `DecodeTimeCodeFramesFourParts`: `hh mm ss ff` at the default rate.
fn decode_frames_four(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i32 = parts[0].trim().parse().ok()?;
    let minutes: i32 = parts[1].trim().parse().ok()?;
    let seconds: i32 = parts[2].trim().parse().ok()?;
    let frames: i32 = parts[3].trim().parse().ok()?;
    let total = time_from_parts(
        hours as i64,
        minutes as i64,
        seconds as i64,
        frames_to_milliseconds_max_999(frames as f64),
    );
    total.total_milliseconds().is_finite().then_some(total)
}

/// `hh:mm:ss` split on `:` - Unknown 59's three-field clock.
fn decode_hms(token: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let hours: i32 = parts[0].trim().parse().ok()?;
    let minutes: i32 = parts[1].trim().parse().ok()?;
    let seconds: i32 = parts[2].trim().parse().ok()?;
    let total = time_from_parts(hours as i64, minutes as i64, seconds as i64, 0.0);
    total.total_milliseconds().is_finite().then_some(total)
}

/// Parse an 11-byte `hh:mm:ss<sep>ff` clock at `index`, returning it and the
/// index after it.
fn parse_clock_at(s: &str, index: usize, sep: u8) -> Option<(TimeCode, usize)> {
    let bytes = s.as_bytes();
    if !hhmmss_at(bytes, index) || bytes.get(index + 8) != Some(&sep) {
        return None;
    }
    if !two_digits(bytes, index + 9) {
        return None;
    }
    let token = s.get(index..index + 11)?;
    let parts: Vec<&str> = token.split([':', sep as char]).collect();
    Some((decode_frames_four(&parts)?, index + 11))
}

/// Split on single spaces, dropping empty runs - `String.Split(' ',
/// RemoveEmptyEntries)`.
fn split_space(s: &str) -> Vec<&str> {
    s.split(' ').filter(|part| !part.is_empty()).collect()
}

/// First two characters parse as an integer - C# `Utilities.IsInteger(text.Substring(0, 2))`.
fn first_two_is_integer(text: &str) -> bool {
    let head: String = text.chars().take(2).collect();
    head.chars().count() == 2 && is_integer(&head)
}

/// Fill end times from `start + optimal display`, clamped to the next start
/// minus the C# inter-line gap. `clamp_equal` selects `>=` (Unknown 60 / 61)
/// over `>` (Unknown 67).
fn fill_end_times(paragraphs: &mut [Paragraph], clamp_equal: bool) {
    let count = paragraphs.len();
    for index in 0..count {
        let start = paragraphs[index].start_time.total_milliseconds();
        let optimal = optimal_display_milliseconds(&paragraphs[index].text, OPTIMAL_CPS);
        let mut end = start + optimal;
        if index + 1 < count {
            let next = paragraphs[index + 1].start_time.total_milliseconds();
            if (clamp_equal && end >= next) || (!clamp_equal && end > next) {
                end = next - MIN_MS_BETWEEN_LINES;
            }
        }
        paragraphs[index].end_time = TimeCode::new(end);
    }
}

/// Unknown 60 / 61 tail: fill starts-only end times, but drop everything when
/// any cue already carried an end time (the C# `allNullEndTime` guard).
fn fill_end_times_60_61(paragraphs: &mut Vec<Paragraph>) {
    let all_null = paragraphs
        .iter()
        .all(|p| p.end_time.total_milliseconds() == 0.0);
    fill_end_times(paragraphs, true);
    if !all_null {
        paragraphs.clear();
    }
}

/// Quantized duration `(seconds, frames)` used by Unknown 63 / 66: the start
/// and end milliseconds are first snapped to whole frames.
fn quantized_duration(start: &TimeCode, end: &TimeCode) -> (i64, i64) {
    let (sh, sm, ss, sms) = time_parts(start);
    let (eh, em, es, ems) = time_parts(end);
    let start_frames = milliseconds_to_frames_max_frame_rate(sms as f64);
    let end_frames = milliseconds_to_frames_max_frame_rate(ems as f64);
    let start_total = time_from_parts(
        sh,
        sm,
        ss,
        frames_to_milliseconds_max_999(start_frames as f64),
    )
    .total_milliseconds();
    let end_total = time_from_parts(
        eh,
        em,
        es,
        frames_to_milliseconds_max_999(end_frames as f64),
    )
    .total_milliseconds();
    let (_, _, seconds, milliseconds) = time_parts(&TimeCode::new(end_total - start_total));
    (
        seconds,
        milliseconds_to_frames_max_frame_rate(milliseconds as f64),
    )
}

// ---------------------------------------------------------------------------
// Unknown 59
// ---------------------------------------------------------------------------

/// Unknown 59 (`.txt`): `hh:mm:ss<TAB>text<TAB>hh:mm:ss` cue lines, with
/// `TAB`-prefixed continuation lines and start-only / end-only time lines.
///
/// C# reference: `UnknownSubtitle59.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle59;

/// `^\d\d:\d\d:\d\d\t.+\t\d\d:\d\d:\d\d$`.
fn match_59_time_codes(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    len > 18
        && hhmmss_at(bytes, 0)
        && bytes[8] == b'\t'
        && bytes[len - 9] == b'\t'
        && hhmmss_at(bytes, len - 8)
}

/// `^\d\d:\d\d:\d\d.+\d\d:\d\d:\d\d$` (the C# `.` matches the tab too).
fn match_59_time_codes2(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    len > 16 && hhmmss_at(bytes, 0) && hhmmss_at(bytes, len - 8)
}

/// `^\d\d:\d\d:\d\d\t.+$`.
fn match_59_start_only(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() > 9 && bytes[8] == b'\t' && hhmmss_at(bytes, 0)
}

/// `\d\d:\d\d:\d\d$` (unanchored at the start).
fn match_59_end_only(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 8 && hhmmss_at(bytes, bytes.len() - 8)
}

fn encode_59_time(time: &TimeCode) -> String {
    // Round to whole seconds on the total so 59.6 s carries into the minute.
    let total = time.total_milliseconds();
    let rounded = if total.is_finite() {
        (total / 1000.0).round_ties_even() * 1000.0
    } else {
        0.0
    };
    let (hours, minutes, seconds, _) = time_parts(&TimeCode::new(rounded));
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

fn parse_59(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    // C# keeps `p` pointing at the last cue already added to the list.
    let mut current: Option<usize> = None;

    for line in lines {
        let s = line.trim();
        let len = s.len();
        let bytes = s.as_bytes();

        if len > 7 && two_digits(bytes, 0) && bytes.get(2) == Some(&b':') {
            let re1 = match_59_time_codes(s);
            let re2 = match_59_time_codes2(s);
            if re1 || re2 {
                if !re1 && re2 {
                    errors += 1;
                }
                let start = s.get(..8).and_then(decode_hms);
                let end = s.get(len - 8..).and_then(decode_hms);
                let text = s
                    .get(8..)
                    .map(str::trim)
                    .filter(|text| text.len() >= 8)
                    .map(|text| text[..text.len() - 8].trim());
                match (start, end, text) {
                    (Some(start), Some(end), Some(text)) => {
                        if first_two_is_integer(text) {
                            errors += 1;
                        }
                        paragraphs.push(Paragraph::new(0, text, start, end));
                        current = Some(paragraphs.len() - 1);
                    }
                    _ => errors += 1,
                }
            } else if match_59_start_only(s) {
                match s.get(..8).and_then(decode_hms) {
                    Some(start) => {
                        let text = s.get(8..).unwrap_or("").trim();
                        if first_two_is_integer(text) {
                            errors += 1;
                        }
                        paragraphs.push(Paragraph::new(0, text, start, zero_time()));
                        current = Some(paragraphs.len() - 1);
                    }
                    None => errors += 1,
                }
            } else if match_59_end_only(s) {
                if let Some(index) = current {
                    match s.get(len - 8..).and_then(decode_hms) {
                        Some(end) => {
                            let extra = s.get(..len - 8).unwrap_or("").trim();
                            let paragraph = &mut paragraphs[index];
                            paragraph.end_time = end;
                            paragraph.text = format!("{}{NEWLINE}{}", paragraph.text, extra)
                                .trim()
                                .to_string();
                            if first_two_is_integer(extra) {
                                errors += 1;
                            }
                            current = None;
                        }
                        None => errors += 1,
                    }
                }
            } else if !is_integer(s) {
                append_59(&mut paragraphs, current, s, &mut errors);
            }
        } else if !s.is_empty() && !is_integer(s) {
            append_59(&mut paragraphs, current, s, &mut errors);
        }
    }

    for paragraph in &mut paragraphs {
        let duration =
            paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
        if duration > MAX_DISPLAY_MS {
            paragraph.end_time =
                TimeCode::new(paragraph.start_time.total_milliseconds() + MAX_DISPLAY_MS);
        }
    }
    (paragraphs, errors)
}

fn append_59(paragraphs: &mut [Paragraph], current: Option<usize>, s: &str, errors: &mut usize) {
    if let Some(index) = current
        && !paragraphs[index].text.contains(NEWLINE)
    {
        // C# does not trim after appending here.
        paragraphs[index].text = format!("{}{NEWLINE}{}", paragraphs[index].text, s.trim());
        return;
    }
    *errors += 1;
}

impl SubtitleFormat for UnknownSubtitle59 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 59"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_59(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_59(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 59")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let plain = remove_html_tags(&paragraph.text, false);
            let cue_lines = crate::text::split_lines(&plain);
            let first = cue_lines.first().map(|line| line.trim()).unwrap_or("");
            output.push_str(&format!(
                "{}\t{first}\t{}{NEWLINE}",
                encode_59_time(&paragraph.start_time),
                encode_59_time(&paragraph.end_time)
            ));
            for line in cue_lines.iter().skip(1) {
                output.push_str(&format!("\t{}{NEWLINE}", line.trim()));
            }
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 60
// ---------------------------------------------------------------------------

/// Unknown 60 (`.txt`): `hh:mm:ss:ff` start-only lines, an actor line
/// (uppercase) and the cue text.
///
/// C# reference: `UnknownSubtitle60.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle60;

fn parse_60(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut expect_actor = false;
    let mut p = new_paragraph();

    for line in lines {
        let s = line.trim();
        let clock = if s.len() == 11 {
            parse_clock_at(s, 0, b':').map(|(time, _)| time)
        } else {
            None
        };
        if let Some(start) = clock {
            if p.start_time.total_milliseconds() > 0.0 {
                if p.text.is_empty() {
                    errors += 1;
                }
                paragraphs.push(p);
            }
            p = new_paragraph();
            p.start_time = start;
            expect_actor = true;
            expect_start_time = false;
        } else if !line.trim().is_empty() && expect_actor {
            if line == &line.to_uppercase() {
                p.actor = line.clone();
            } else {
                errors += 1;
            }
            expect_actor = false;
        } else if !line.trim().is_empty() && !expect_actor && !expect_start_time {
            p.text = append_trimmed(&p.text, line);
            if p.text.chars().count() > 5000 {
                return (paragraphs, errors + 10);
            }
        }
    }
    if p.start_time.total_milliseconds() > 0.0 {
        paragraphs.push(p);
    }

    fill_end_times_60_61(&mut paragraphs);
    remove_empty_lines(&mut paragraphs);
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle60 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 60"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_60(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_60(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 60")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&encode_clock(paragraph.start_time));
            output.push_str(NEWLINE);
            if paragraph.actor.is_empty() {
                output.push_str("UNKNOWN ACTOR");
            } else {
                output.push_str(&paragraph.actor.to_uppercase());
            }
            output.push_str(NEWLINE);
            output.push_str(&remove_html_tags(&paragraph.text, false));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 61
// ---------------------------------------------------------------------------

/// Unknown 61 (`.txt`): `hh:mm:ss.hh` start-only lines (hundredths) followed
/// by the cue text.
///
/// C# reference: `UnknownSubtitle61.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle61;

fn match_61(s: &str) -> Option<TimeCode> {
    if s.len() != 11 {
        return None;
    }
    let bytes = s.as_bytes();
    if !hhmmss_at(bytes, 0) || bytes.get(8) != Some(&b'.') || !two_digits(bytes, 9) {
        return None;
    }
    let parts: Vec<&str> = s.split([':', '.']).filter(|p| !p.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i32 = parts[0].parse().ok()?;
    let minutes: i32 = parts[1].parse().ok()?;
    let seconds: i32 = parts[2].parse().ok()?;
    let hundredths: i32 = parts[3].parse().ok()?;
    let total = time_from_parts(
        hours as i64,
        minutes as i64,
        seconds as i64,
        hundredths as f64 * 10.0,
    );
    total.total_milliseconds().is_finite().then_some(total)
}

fn parse_61(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut p = new_paragraph();

    for line in lines {
        let s = line.trim();
        if let Some(start) = match_61(s) {
            if !expect_start_time {
                errors += 1;
            }
            if p.start_time.total_milliseconds() > 0.0 {
                if p.text.is_empty() {
                    errors += 1;
                }
                paragraphs.push(p);
            }
            p = new_paragraph();
            p.start_time = start;
            expect_start_time = false;
        } else if line.trim().is_empty() {
            expect_start_time = true;
        } else if !expect_start_time {
            p.text = append_trimmed(&p.text, line);
            if p.text.chars().count() > 5000 {
                return (paragraphs, errors + 10);
            }
        } else {
            errors += 1;
        }
    }
    if p.start_time.total_milliseconds() > 0.0 {
        paragraphs.push(p);
    }

    fill_end_times_60_61(&mut paragraphs);
    remove_empty_lines(&mut paragraphs);
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle61 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 61"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_61(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_61(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 61")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let (hours, minutes, seconds, milliseconds) = time_parts(&paragraph.start_time);
            output.push_str(&format!(
                "{hours:02}:{minutes:02}:{seconds:02}.{:02}{NEWLINE}",
                milliseconds / 10
            ));
            output.push_str(&remove_html_tags(&paragraph.text, false));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Numbered time-line family (Unknown 62 / 63 / 66)
// ---------------------------------------------------------------------------

fn parse_numbered(
    lines: &[String],
    match_time: fn(&str) -> Option<(TimeCode, TimeCode)>,
    zero_check_on_blank: bool,
) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut p = new_paragraph();

    for line in lines {
        let s = line.trim().replace('*', "");
        if let Some((start, end)) = match_time(&s) {
            if !p.text.is_empty() {
                paragraphs.push(p);
                p = new_paragraph();
            }
            p.start_time = start;
            p.end_time = end;
            expect_start_time = false;
        } else if line.trim().is_empty() {
            if zero_check_on_blank
                && p.start_time.total_milliseconds().abs() < 0.001
                && p.end_time.total_milliseconds().abs() < 0.001
            {
                errors += 1;
            } else {
                paragraphs.push(p);
            }
            p = new_paragraph();
        } else if !expect_start_time {
            p.text = append_trimmed(&p.text, line);
            if p.text.chars().count() > 500 {
                return (paragraphs, errors + 10);
            }
            while p.text.contains(&format!("{NEWLINE} ")) {
                p.text = p.text.replace(&format!("{NEWLINE} "), NEWLINE);
            }
        }
    }
    if !p.text.is_empty() {
        paragraphs.push(p);
    }
    remove_empty_lines(&mut paragraphs);
    (paragraphs, errors)
}

/// `hh:mm:ss.ff` with the frame field clamped - Unknown 62's `EncodeTimeCode`.
fn encode_period_ff(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}.{:02}",
        milliseconds_to_frames_max_frame_rate(milliseconds as f64)
    )
}

// ---------------------------------------------------------------------------
// Unknown 62
// ---------------------------------------------------------------------------

/// Unknown 62 (`.txt`): `  338:  00:24:34.00  00:24:37.10   [51]` header
/// lines followed by the cue text.
///
/// C# reference: `UnknownSubtitle62.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle62;

fn match_62(s: &str) -> Option<(TimeCode, TimeCode)> {
    let bytes = s.as_bytes();
    let mut index = ascii_digits(bytes, 0)?;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index = skip_ws(bytes, index + 1)?;
    let (start, next) = parse_clock_at(s, index, b'.')?;
    index = skip_ws(bytes, next)?;
    let (end, next) = parse_clock_at(s, index, b'.')?;
    index = skip_ws(bytes, next)?;
    if bytes.get(index) != Some(&b'[') {
        return None;
    }
    index = ascii_digits(bytes, index + 1)?;
    if bytes.get(index) != Some(&b']') || index + 1 != bytes.len() {
        return None;
    }
    Some((start, end))
}

impl SubtitleFormat for UnknownSubtitle62 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 62"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_numbered(lines, match_62, true);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_numbered(lines, match_62, true);
        finish_load(subtitle, paragraphs, errors, "Unknown 62")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            output.push_str(&format!(
                "{count}:  {}  {}   [{}]{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_period_ff(&paragraph.start_time),
                encode_period_ff(&paragraph.end_time),
                paragraph.text.encode_utf16().count(),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 63
// ---------------------------------------------------------------------------

/// Unknown 63 (`.txt`): `3:       00:00:09:23 00:00:16:21 06:23` header lines
/// followed by the cue text.
///
/// C# reference: `UnknownSubtitle63.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle63;

fn match_63(s: &str) -> Option<(TimeCode, TimeCode)> {
    let bytes = s.as_bytes();
    let mut index = ascii_digits(bytes, 0)?;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index = skip_ws(bytes, index + 1)?;
    let (start, next) = parse_clock_at(s, index, b':')?;
    if bytes.get(next) != Some(&b' ') {
        return None;
    }
    let (end, next) = parse_clock_at(s, next + 1, b':')?;
    if bytes.get(next) != Some(&b' ') {
        return None;
    }
    let tail = next + 1;
    if tail + 5 != bytes.len()
        || !two_digits(bytes, tail)
        || bytes.get(tail + 2) != Some(&b':')
        || !two_digits(bytes, tail + 3)
    {
        return None;
    }
    Some((start, end))
}

impl SubtitleFormat for UnknownSubtitle63 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 63"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_numbered(lines, match_63, true);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_numbered(lines, match_63, true);
        finish_load(subtitle, paragraphs, errors, "Unknown 63")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            let (seconds, frames) = quantized_duration(&paragraph.start_time, &paragraph.end_time);
            output.push_str(&format!(
                "{count}:       {} {} {seconds:02}:{frames:02}{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_clock(paragraph.start_time),
                encode_clock(paragraph.end_time),
                paragraph.text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 64
// ---------------------------------------------------------------------------

/// Unknown 64 (`.txt`): number, start `h:mm:ss:ff`, end `h:mm:ss:ff`, text.
///
/// C# reference: `UnknownSubtitle64.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expecting64 {
    Number,
    TimeStart,
    TimeEnd,
    Text,
}

fn match_64(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some(mut index) = ascii_digits(bytes, 0) else {
        return false;
    };
    if bytes.get(index) != Some(&b':') {
        return false;
    }
    index += 1;
    for field in 0..3 {
        if !two_digits(bytes, index) {
            return false;
        }
        index += 2;
        if field < 2 {
            if bytes.get(index) != Some(&b':') {
                return false;
            }
            index += 1;
        }
    }
    index == bytes.len()
}

/// The C# `HtmlUtil.RemoveOpenCloseTags(source, TagFont)`: remove `<font ...>`
/// and `</font ...>` tags (case-insensitive name, attributes ignored).
fn remove_font_tags(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'<'
            && let Some(end) = find_tag_end(&input[index..])
        {
            let end = index + end;
            let inner = &input[index + 1..end];
            let name: String = inner
                .trim_start()
                .strip_prefix('/')
                .unwrap_or_else(|| inner.trim_start())
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.eq_ignore_ascii_case("font") {
                index = end + 1;
                continue;
            }
        }
        let ch = input[index..].chars().next().expect("index is a boundary");
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

fn parse_64(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut paragraph: Option<Paragraph> = None;
    let mut expecting = Expecting64::Number;

    for line in lines {
        if line.chars().count() < 6 && is_integer(line) {
            if let Some(done) = paragraph.take() {
                paragraphs.push(done);
            }
            paragraph = Some(new_paragraph());
            expecting = Expecting64::TimeStart;
        } else if let Some(p) = paragraph.as_mut() {
            if expecting == Expecting64::TimeStart && match_64(line) {
                let parts: Vec<&str> = line.split(':').filter(|p| !p.is_empty()).collect();
                if parts.len() == 4 {
                    match decode_frames_four(&parts) {
                        Some(time) => {
                            p.start_time = time;
                            expecting = Expecting64::TimeEnd;
                        }
                        None => {
                            errors += 1;
                            expecting = Expecting64::Number;
                        }
                    }
                }
            } else if expecting == Expecting64::TimeEnd && match_64(line) {
                let parts: Vec<&str> = line.split(':').filter(|p| !p.is_empty()).collect();
                if parts.len() == 4 {
                    match decode_frames_four(&parts) {
                        Some(time) => {
                            p.end_time = time;
                            expecting = Expecting64::Text;
                        }
                        None => {
                            errors += 1;
                            expecting = Expecting64::Number;
                        }
                    }
                }
            } else if expecting == Expecting64::Text {
                if !line.is_empty() {
                    p.text = append_trimmed(&p.text, line);
                    if p.text.chars().count() > 2000 {
                        return (paragraphs, errors + 100);
                    }
                }
            } else {
                errors += 1;
            }
        } else {
            errors += 1;
        }
    }
    if let Some(p) = paragraph
        && !p.text.is_empty()
    {
        paragraphs.push(p);
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle64 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 64"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_64(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_64(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 64")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let count = index + 1;
            output.push_str(&format!(
                "{count}{NEWLINE}{}{NEWLINE}{}{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_clock_unpadded_hours(paragraph.start_time),
                encode_clock_unpadded_hours(paragraph.end_time),
                remove_font_tags(&paragraph.text)
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 65
// ---------------------------------------------------------------------------

/// Unknown 65 (`.txt`): `hh:mm:ss,hh:mm:ss` (whole seconds) followed by one
/// text line.
///
/// C# reference: `UnknownSubtitle65.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle65;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expecting65 {
    TimeCodes,
    Text,
}

fn match_65(s: &str) -> bool {
    let bytes = s.as_bytes();
    s.len() == 17 && hhmmss_at(bytes, 0) && bytes.get(8) == Some(&b',') && hhmmss_at(bytes, 9)
}

fn round_seconds(time: &TimeCode) -> i64 {
    let (_, _, seconds, milliseconds) = time_parts(time);
    (seconds as f64 + milliseconds as f64 / TimeCode::BASE_UNIT).round_ties_even() as i64
}

fn parse_65(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut paragraph = new_paragraph();
    let mut expecting = Expecting65::TimeCodes;
    let errors = 0usize;

    for line in lines {
        if match_65(line) {
            let parts: Vec<&str> = line
                .split([':', ',', '.', ' '])
                .filter(|p| !p.is_empty())
                .collect();
            if parts.len() == 6 {
                let parsed: Option<Vec<i32>> = parts.iter().map(|p| p.parse().ok()).collect();
                if let Some(values) = parsed {
                    paragraph.start_time =
                        time_from_parts(values[0] as i64, values[1] as i64, values[2] as i64, 0.0);
                    paragraph.end_time =
                        time_from_parts(values[3] as i64, values[4] as i64, values[5] as i64, 0.0);
                    expecting = Expecting65::Text;
                } else {
                    expecting = Expecting65::TimeCodes;
                }
            }
        } else if expecting == Expecting65::Text && !line.is_empty() {
            // C# runs Utilities.AutoBreakLine here; not ported.
            paragraph.text = line.trim().to_string();
            paragraphs.push(paragraph);
            paragraph = new_paragraph();
            expecting = Expecting65::TimeCodes;
        }
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle65 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 65"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_65(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_65(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 65")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let (start_h, start_m, _, _) = time_parts(&paragraph.start_time);
            let (end_h, end_m, _, _) = time_parts(&paragraph.end_time);
            let text = paragraph.text.replace('\n', " ");
            output.push_str(&format!(
                "{start_h:02}:{start_m:02}:{:02},{end_h:02}:{end_m:02}:{:02}{NEWLINE}{text}{NEWLINE}{NEWLINE}",
                round_seconds(&paragraph.start_time),
                round_seconds(&paragraph.end_time)
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 66
// ---------------------------------------------------------------------------

/// Unknown 66 (`.txt`): `   24       10:08:57:17   10:08:59:15       01:23`
/// header lines followed by the cue text.
///
/// C# reference: `UnknownSubtitle66.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle66;

fn match_66(s: &str) -> Option<(TimeCode, TimeCode)> {
    let bytes = s.as_bytes();
    let mut index = ascii_digits(bytes, 0)?;
    index = skip_ws(bytes, index)?;
    let (start, next) = parse_clock_at(s, index, b':')?;
    index = skip_ws(bytes, next)?;
    let (end, next) = parse_clock_at(s, index, b':')?;
    index = skip_ws(bytes, next)?;
    if index + 5 != bytes.len()
        || !two_digits(bytes, index)
        || bytes.get(index + 2) != Some(&b':')
        || !two_digits(bytes, index + 3)
    {
        return None;
    }
    Some((start, end))
}

impl SubtitleFormat for UnknownSubtitle66 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 66"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_numbered(lines, match_66, false);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_numbered(lines, match_66, false);
        finish_load(subtitle, paragraphs, errors, "Unknown 66")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            let (seconds, frames) = quantized_duration(&paragraph.start_time, &paragraph.end_time);
            output.push_str(&format!(
                "{count:>5}       {}   {}       {seconds:02}:{frames:02}{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_clock(paragraph.start_time),
                encode_clock(paragraph.end_time),
                paragraph.text
            ));
        }
        Ok(output.trim_end().to_string())
    }
}

// ---------------------------------------------------------------------------
// XML helpers (Unknown 67)
// ---------------------------------------------------------------------------

/// Index of the `>` that closes a tag, skipping quoted attribute values.
fn find_tag_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    for (index, &byte) in bytes.iter().enumerate() {
        match quote {
            Some(open) => {
                if byte == open {
                    quote = None;
                }
            }
            None => match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'>' => return Some(index),
                _ => {}
            },
        }
    }
    None
}

/// Value of the named attribute inside a tag's attribute text.
fn attribute_value<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let bytes = attrs.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        let name_start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric()
                || matches!(bytes[index], b'_' | b'-' | b':' | b'.'))
        {
            index += 1;
        }
        if name_start == index {
            index += 1;
            continue;
        }
        let attr_name = &attrs[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) != Some(&b'=') {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let (value, next) = match bytes.get(index) {
            Some(&quote @ (b'"' | b'\'')) => {
                let start = index + 1;
                let end = start + attrs[start..].find(quote as char)?;
                (&attrs[start..end], end + 1)
            }
            _ => {
                let start = index;
                while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                (&attrs[start..index], index)
            }
        };
        if attr_name == name {
            return Some(value);
        }
        index = next;
    }
    None
}

fn decode_xml_entities(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position..];
        let decoded = after.find(';').and_then(|semi| {
            let entity = &after[1..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                    .and_then(char::from_u32),
            };
            decoded.map(|ch| (ch, semi))
        });
        match decoded {
            Some((ch, semi)) => {
                output.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                output.push('&');
                rest = &after[1..];
            }
        }
    }
    output.push_str(rest);
    output
}

/// `XmlNode.InnerText`: text nodes concatenated, tags dropped, CDATA kept.
fn xml_inner_text(input: &str) -> String {
    let mut output = String::new();
    let mut rest = input;
    while let Some(position) = rest.find('<') {
        output.push_str(&rest[..position]);
        let after = &rest[position..];
        if let Some(cdata) = after.strip_prefix("<![CDATA[") {
            match cdata.find("]]>") {
                Some(end) => {
                    output.push_str(&cdata[..end]);
                    rest = &cdata[end + 3..];
                    continue;
                }
                None => break,
            }
        }
        match after.find('>') {
            Some(end) => rest = &after[end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    output.push_str(rest);
    decode_xml_entities(&output)
}

fn escape_xml_text(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// ---------------------------------------------------------------------------
// Unknown 67
// ---------------------------------------------------------------------------

/// Unknown 67 (`.xml`): `<Data autoStart="true" contentPath=""><Cue
/// value="<start ms>" lineBreakBefore="true">text</Cue>…</Data>`.
///
/// C# reference: `UnknownSubtitle67.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle67;

fn parse_67(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let all_text = lines.join(NEWLINE);
    // Only <Cue> elements are read, so without one there is nothing to parse.
    if !all_text.contains("<Cue") {
        return (Vec::new(), 0);
    }
    let Some(root_open) = all_text.find("<Data") else {
        return (Vec::new(), 1);
    };
    let after_name = root_open + 5;
    if !matches!(
        all_text.as_bytes().get(after_name),
        Some(byte) if byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/'
    ) {
        return (Vec::new(), 1);
    }
    let Some(open_end) = find_tag_end(&all_text[after_name..]).map(|end| after_name + end) else {
        return (Vec::new(), 1);
    };
    if all_text[root_open..=open_end].trim_end().ends_with("/>") {
        return (Vec::new(), 0);
    }
    let Some(close) = all_text.rfind("</Data>") else {
        return (Vec::new(), 1);
    };
    if close < open_end {
        return (Vec::new(), 1);
    }

    let mut content = &all_text[open_end + 1..close];
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    while let Some(position) = content.find("<Cue") {
        let after = &content[position + 4..];
        if !matches!(
            after.as_bytes().first(),
            Some(byte) if byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/'
        ) {
            content = after;
            continue;
        }
        let Some(end_rel) = find_tag_end(after) else {
            // XmlDocument would have rejected the whole document.
            return (Vec::new(), 1);
        };
        let attrs = &after[..end_rel];
        let self_closing = attrs.trim_end().ends_with('/');
        let remainder = &after[end_rel + 1..];
        let (inner, rest) = if self_closing {
            ("", remainder)
        } else {
            match remainder.find("</Cue>") {
                Some(close_rel) => (&remainder[..close_rel], &remainder[close_rel + 6..]),
                None => return (Vec::new(), 1),
            }
        };
        let text = xml_inner_text(inner);
        match attribute_value(attrs, "value") {
            Some(value) => {
                let normalized = value.replace(',', ".");
                match normalized.trim().parse::<f64>() {
                    Ok(seconds) if seconds.is_finite() => {
                        paragraphs.push(Paragraph::new(
                            0,
                            text,
                            TimeCode::new(seconds),
                            zero_time(),
                        ));
                    }
                    _ => errors += 1,
                }
            }
            None => errors += 1,
        }
        content = rest;
    }
    fill_end_times(&mut paragraphs, false);
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle67 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 67"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_67(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_67(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 67")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        if subtitle.paragraphs.is_empty() {
            output.push_str("<Data autoStart=\"true\" contentPath=\"\" />");
            return Ok(output);
        }
        output.push_str("<Data autoStart=\"true\" contentPath=\"\">\n");
        for paragraph in &subtitle.paragraphs {
            let value = paragraph.start_time.total_milliseconds().round_ties_even() as i64;
            output.push_str(&format!(
                "  <Cue value=\"{value}\" lineBreakBefore=\"true\">{}</Cue>\n",
                escape_xml_text(&paragraph.text)
            ));
        }
        output.push_str("</Data>");
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 68
// ---------------------------------------------------------------------------

/// Unknown 68 (`.txt`): header block of `;»` lines, then cue text lines
/// followed by `  hh:mm:ssFff   hh:mm:ssFff` time lines.
///
/// C# reference: `UnknownSubtitle68.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle68;

const DEFAULT_68_HEADER: &str = r#";» Video file: C:\Documents and Settings\video.mpg
;» Last edited: 24 sept. 09 11:26
;» Timing model: NTSC (30 fps)
;» Drop frame timing: ON
;» Number of captions: 1348
;» Caption time codes: 10:00:02F00 - 11:32:07F00
;» Video start time: 09:59:15F12 (Forced)
;» Insertion disk created: NO
;» Reading speed: 300
;» Minimum display time: 30
;» Maximum display time (sec.): 5
;» Minimum erase time: 0
;» Tab stop value: 4
;» Sticky mode: OFF
;» Right justification ragged left: OFF
;» Parallelogram filter: OFF
;» Coding standard: EIA-608
;» "Bottom" row: 15
;» Lines per caption: 15
;» Characters per line: 32
;» Default horizontal position: Center
;» Default vertical position: Bottom
;» Default mode: PopOn
;» Captioning channel: 1

;» DO NOT MODIFY THE FOLLOWING 3 LINES
;»»10<210>10000001000000040?000?000100030000100?:?8;;:400685701001000100210<1509274
;»»2000000000200500005>??????091000000014279616<6000000000000000000000000000000000000000000000000000000005000105=4641;?
;»»0020??000000900<0<0<008000000000000<0<0<0080000000??00<0??000=200>1000;5=83<:;
;»
;» ************************************************************************"#;

fn encode_68_time(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}F{:02}",
        milliseconds_to_frames_max_frame_rate(milliseconds as f64)
    )
}

struct Parsed68 {
    paragraphs: Vec<Paragraph>,
    header: String,
    errors: usize,
    overflowed: bool,
}

fn make_text_paragraph(text: &str, start: TimeCode, end: TimeCode) -> Paragraph {
    let mut paragraph = Paragraph::new(0, text.trim(), start, end);
    if paragraph.text.starts_with(&format!(",b{NEWLINE}")) {
        paragraph.text = format!("<i>{}</i>", paragraph.text[2..].trim());
    } else if paragraph.text.starts_with(&format!(",1{NEWLINE}")) {
        paragraph.text = format!("{{\\an8}}{}", paragraph.text[2..].trim());
    } else if paragraph.text.starts_with(&format!(",12{NEWLINE}")) {
        paragraph.text = format!("{{\\an8}}{}", paragraph.text[3..].trim());
    }
    paragraph
}

fn parse_68(lines: &[String]) -> Parsed68 {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut text = String::new();
    let mut header = String::new();
    let mut current: Option<usize> = None;

    for raw in lines {
        let line = raw.trim();
        if (paragraphs.is_empty() && line.starts_with(';')) || line.is_empty() {
            header.push_str(line);
            header.push('\n');
        } else if let Some((start, _)) = parse_clock_at(line, 0, b'F') {
            let time_parts_vec = split_space(line);
            if time_parts_vec.len() == 1 {
                if let Some(index) = current
                    && paragraphs[index].end_time.total_milliseconds().abs() < 0.001
                {
                    paragraphs[index].end_time =
                        TimeCode::new(start.total_milliseconds() - MIN_MS_BETWEEN_LINES);
                }
                paragraphs.push(make_text_paragraph(&text, start, zero_time()));
                current = Some(paragraphs.len() - 1);
                text.clear();
            } else if time_parts_vec.len() == 2 {
                let end = parse_clock_at(time_parts_vec[1], 0, b'F').map(|(time, _)| time);
                match end {
                    Some(end) => {
                        if let Some(index) = current
                            && paragraphs[index].end_time.total_milliseconds().abs() < 0.001
                        {
                            paragraphs[index].end_time =
                                TimeCode::new(start.total_milliseconds() - MIN_MS_BETWEEN_LINES);
                        }
                        paragraphs.push(make_text_paragraph(&text, start, end));
                        current = Some(paragraphs.len() - 1);
                        text.clear();
                    }
                    None => errors += 1,
                }
            }
        } else if !line.is_empty() {
            text.push_str(&line.replace('|', "♪"));
            text.push('\n');
            if text.chars().count() > 5000 {
                return Parsed68 {
                    paragraphs,
                    header: String::new(),
                    errors,
                    overflowed: true,
                };
            }
        } else {
            text.clear();
        }
    }
    Parsed68 {
        paragraphs,
        header,
        errors,
        overflowed: false,
    }
}

impl SubtitleFormat for UnknownSubtitle68 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 68"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let parsed = parse_68(lines);
        parsed.paragraphs.len() > parsed.errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let parsed = parse_68(lines);
        subtitle.paragraphs = parsed.paragraphs;
        if !parsed.overflowed {
            subtitle.header = parsed.header;
            renumber(subtitle);
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Unknown 68 cue found ({} counted errors)",
                parsed.errors
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        if subtitle
            .header
            .contains(";» DO NOT MODIFY THE FOLLOWING 3 LINES")
        {
            output.push_str(subtitle.header.trim());
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        } else {
            output.push_str(DEFAULT_68_HEADER);
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        for paragraph in &subtitle.paragraphs {
            let mut text = paragraph.text.replace('♪', "|");
            if text.starts_with("<i>") {
                text = format!(",b{NEWLINE}{text}");
            }
            if text.starts_with("{\\an8}") {
                text = format!(",12{NEWLINE}{text}");
            }
            let text = remove_html_tags(&text, true);
            output.push_str(&format!(
                "{text}{NEWLINE}  {}   {}{NEWLINE}",
                encode_68_time(&paragraph.start_time),
                encode_68_time(&paragraph.end_time)
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 69
// ---------------------------------------------------------------------------

/// Unknown 69 (`.txt`): `1) hh:mm:ss:ff hh:mm:ss:ff Durée : ss:ff …` header
/// lines followed by the cue text.
///
/// C# reference: `UnknownSubtitle69.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle69;

fn match_69(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some(mut index) = ascii_digits(bytes, 0) else {
        return false;
    };
    if bytes.get(index) != Some(&b')') || bytes.get(index + 1) != Some(&b' ') {
        return false;
    }
    index += 2;
    let Some(next) = clock_shape(bytes, index, b':') else {
        return false;
    };
    if bytes.get(next) != Some(&b' ') {
        return false;
    }
    let Some(next) = clock_shape(bytes, next + 1, b':') else {
        return false;
    };
    let Some(tail) = s.get(next..) else {
        return false;
    };
    let Some(duration) = tail.strip_prefix(" Durée : ") else {
        return false;
    };
    duration.len() >= 5
        && two_digits(duration.as_bytes(), 0)
        && duration.as_bytes().get(2) == Some(&b':')
        && two_digits(duration.as_bytes(), 3)
}

/// `hh:mm:ss<sep>ff` starting at `index`, returning the index after it.
fn clock_shape(bytes: &[u8], index: usize, sep: u8) -> Option<usize> {
    if !hhmmss_at(bytes, index)
        || bytes.get(index + 8) != Some(&sep)
        || !two_digits(bytes, index + 9)
    {
        return None;
    }
    Some(index + 11)
}

fn parse_69(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut text = String::new();
    let mut current: Option<usize> = None;

    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            if let Some(index) = current {
                paragraphs[index].text = text.trim().to_string();
            }
        } else if match_69(line) {
            let time_parts_vec = split_space(line);
            if time_parts_vec.len() > 4 {
                let start = parse_clock_at(time_parts_vec[1], 0, b':');
                let end = parse_clock_at(time_parts_vec[2], 0, b':');
                match (start, end) {
                    (Some((start, _)), Some((end, _))) => {
                        paragraphs.push(Paragraph::new(0, "", start, end));
                        current = Some(paragraphs.len() - 1);
                        text.clear();
                    }
                    _ => {
                        // C# leaves `p` as an unadded fresh paragraph here.
                        current = None;
                        errors += 1;
                    }
                }
            }
        } else {
            text.push_str(line);
            text.push('\n');
            if text.chars().count() > 5000 {
                return (paragraphs, errors);
            }
        }
    }
    if let Some(index) = current {
        paragraphs[index].text = text.trim().to_string();
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle69 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 69"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_69(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = parse_69(lines);
        finish_load(subtitle, paragraphs, errors, "Unknown 69")
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            let text = remove_html_tags(&paragraph.text, true);
            let duration = TimeCode::new(
                paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds(),
            );
            let (_, _, seconds, milliseconds) = time_parts(&duration);
            let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
            let nbc = text.encode_utf16().count();
            output.push_str(&format!(
                "{count}) {} {} Durée : {seconds:02}:{frames:02} Lisibilité : 011 Intervalle : 06:14 Nbc : {nbc:03}{NEWLINE}{text}{NEWLINE}{NEWLINE}",
                encode_clock_carried(paragraph.start_time),
                encode_clock_carried(paragraph.end_time)
            ));
        }
        Ok(output.trim().to_string())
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

    fn ms(value: &TimeCode) -> f64 {
        value.total_milliseconds()
    }

    // -- Unknown 59 ---------------------------------------------------------

    #[test]
    fn u59_detects_time_code_lines() {
        let format = UnknownSubtitle59;
        assert!(format.is_mine(&lines("00:06:12\tHello\t00:06:13"), "a.txt"));
        assert!(format.is_mine(&lines("00:00:01\tOnly start"), "a.txt"));
        assert!(!format.is_mine(&lines("just text"), "a.txt"));
        assert!(!format.is_mine(&lines(""), "a.txt"));
    }

    #[test]
    fn u59_parses_continuations_and_round_trips() {
        let format = UnknownSubtitle59;
        let subtitle = load(
            &format,
            "00:00:01\tFirst line\t00:00:03\n\tsecond line\n00:00:04\tNext\t00:00:06\n",
        );
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(ms(&subtitle.paragraphs[0].start_time), 1000.0);
        assert_eq!(ms(&subtitle.paragraphs[0].end_time), 3000.0);
        assert_eq!(subtitle.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(subtitle.paragraphs[1].text, "Next");

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            written,
            "00:00:01\tFirst line\t00:00:03\n\tsecond line\n00:00:04\tNext\t00:00:06"
        );
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "First line\nsecond line");
    }

    #[test]
    fn u59_write_rounds_seconds_and_load_clamps_long_cues() {
        let format = UnknownSubtitle59;
        let written = format
            .to_text(&one("Hi", 59_600.0, 60_000.0), String::new())
            .unwrap();
        assert_eq!(written, "00:01:00\tHi\t00:01:00");

        let loaded = load(&format, "00:00:01\tHi\t00:00:20\n");
        assert_eq!(ms(&loaded.paragraphs[0].end_time), 9000.0);
    }

    #[test]
    fn u59_malformed_input_is_rejected() {
        let format = UnknownSubtitle59;
        let text = "00:0x:12\tHello\t00:06:13";
        assert!(!format.is_mine(&lines(text), "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(text), "a.txt")
                .is_err()
        );
    }

    #[test]
    fn u59_integer_prefixed_text_counts_an_error() {
        let format = UnknownSubtitle59;
        // One cue with one error does not detect (1 > 1 is false); two cues do.
        assert!(!format.is_mine(&lines("00:00:01\t12 apples\t00:00:02"), "a.txt"));
        assert!(format.is_mine(
            &lines("00:00:01\t12 apples\t00:00:02\n00:00:03\tNext\t00:00:04"),
            "a.txt"
        ));
    }

    // -- Unknown 60 ---------------------------------------------------------

    #[test]
    fn u60_detects_and_parses_start_only_cues() {
        let format = UnknownSubtitle60;
        let sample = "01:00:31:14\nTHE PRIME MINISTER\nThank you.";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(
            &format,
            "00:00:01:00\nFIRST\nLine one\nLine two\n\n00:00:05:00\nSECOND\nNext\n",
        );
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].actor, "FIRST");
        assert_eq!(subtitle.paragraphs[0].text, "Line one\nLine two");
        assert!(ms(&subtitle.paragraphs[0].end_time) > ms(&subtitle.paragraphs[0].start_time));
        assert_eq!(subtitle.paragraphs[1].actor, "SECOND");
    }

    #[test]
    fn u60_writes_actor_and_round_trips() {
        let format = UnknownSubtitle60;
        let written = format
            .to_text(&one("Hello", 1000.0, 3000.0), String::new())
            .unwrap();
        assert_eq!(written, "00:00:01:00\nUNKNOWN ACTOR\nHello\n\n");

        let mut subtitle = one("Hi", 1000.0, 2000.0);
        subtitle.paragraphs[0].actor = "Bob".to_string();
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("BOB\nHi\n\n"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].actor, "BOB");
        assert_eq!(reread.paragraphs[0].text, "Hi");
    }

    #[test]
    fn u60_lowercase_actor_counts_an_error() {
        let format = UnknownSubtitle60;
        let subtitle = load(&format, "00:00:01:00\nlower actor\nText\n");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(subtitle.paragraphs[0].actor.is_empty());
        assert_eq!(subtitle.paragraphs[0].text, "Text");
    }

    // -- Unknown 61 ---------------------------------------------------------

    #[test]
    fn u61_detects_parses_and_round_trips() {
        let format = UnknownSubtitle61;
        assert!(format.is_mine(&lines("00:02:23.59\nText"), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, "00:00:01.50\nFirst\n\n00:00:03.25\nSecond\n");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(ms(&subtitle.paragraphs[0].start_time), 1500.0);
        assert_eq!(ms(&subtitle.paragraphs[1].start_time), 3250.0);
        assert!(ms(&subtitle.paragraphs[0].end_time) > 1500.0);

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01.50\nFirst\n\n"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
    }

    #[test]
    fn u61_malformed_and_missing_text_are_rejected() {
        let format = UnknownSubtitle61;
        assert!(!format.is_mine(&lines("00:00:01.50"), "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines("00:00:01.50"), "a.txt")
                .is_err()
        );
    }

    #[test]
    fn u61_consecutive_time_codes_count_an_error() {
        let format = UnknownSubtitle61;
        let subtitle = load(&format, "00:00:01.00\nFirst\n00:00:03.00\nSecond\n");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First");
        assert_eq!(subtitle.paragraphs[1].text, "Second");
    }

    // -- Unknown 62 ---------------------------------------------------------

    #[test]
    fn u62_detects_parses_and_round_trips() {
        let format = UnknownSubtitle62;
        let sample = "  338:  00:24:34.00  00:24:37.10   [51]\nHello";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, &format!("{sample}\n\n"));
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(ms(&subtitle.paragraphs[0].start_time), 1_474_000.0);
        assert!(ms(&subtitle.paragraphs[0].end_time) > 1_474_000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("1:  00:24:34.00  "));
        assert!(written.ends_with("[5]\nHello"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "Hello");
    }

    #[test]
    fn u62_cleans_leading_spaces_in_continuations() {
        let format = UnknownSubtitle62;
        let subtitle = load(&format, "1: 00:00:01.00 00:00:02.00 [5]\nHi\n more\n\n");
        assert_eq!(subtitle.paragraphs[0].text, "Hi\nmore");
    }

    #[test]
    fn u62_header_without_text_is_rejected() {
        let format = UnknownSubtitle62;
        let text = "1: 00:00:01.00 00:00:02.00 [5]\n";
        assert!(!format.is_mine(&lines(text), "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(text), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 63 ---------------------------------------------------------

    #[test]
    fn u63_detects_parses_and_round_trips() {
        let format = UnknownSubtitle63;
        let sample = "3:       00:00:09:23 00:00:16:21 06:23\nAlustame sellest...";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, &format!("{sample}\n\n"));
        assert_eq!(subtitle.paragraphs.len(), 1);
        let start = ms(&subtitle.paragraphs[0].start_time);
        assert!((9000.0..10_000.0).contains(&start), "start was {start}");
        assert_eq!(subtitle.paragraphs[0].text, "Alustame sellest...");

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("1:       "));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "Alustame sellest...");
    }

    #[test]
    fn u63_keeps_asterisks_in_text() {
        let format = UnknownSubtitle63;
        let subtitle = load(&format, "1: 00:00:01:00 00:00:02:00 01:00\n*Hi*\n\n");
        assert_eq!(subtitle.paragraphs[0].text, "*Hi*");
    }

    #[test]
    fn u63_header_without_text_is_rejected() {
        let format = UnknownSubtitle63;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(
                    &mut subtitle,
                    &lines("1: 00:00:01:00 00:00:02:00 01:00"),
                    "a.txt"
                )
                .is_err()
        );
    }

    // -- Unknown 64 ---------------------------------------------------------

    #[test]
    fn u64_detects_parses_and_round_trips() {
        let format = UnknownSubtitle64;
        let sample = "1\n00:00:04:12\n00:00:06:05\nBerniukai, tik pažiūrėkit.";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, sample);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(ms(&subtitle.paragraphs[0].start_time) >= 4000.0);
        assert!(ms(&subtitle.paragraphs[0].end_time) > ms(&subtitle.paragraphs[0].start_time));
        assert_eq!(subtitle.paragraphs[0].text, "Berniukai, tik pažiūrėkit.");

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("1\n"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Berniukai, tik pažiūrėkit.");
    }

    #[test]
    fn u64_write_removes_font_tags_only() {
        let format = UnknownSubtitle64;
        let subtitle = one("<font color=\"red\">Hi</font> <i>x</i>", 1000.0, 2000.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("Hi <i>x</i>"));
        assert!(!written.contains("<font"));
    }

    #[test]
    fn u64_number_without_cue_is_rejected() {
        let format = UnknownSubtitle64;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines("1\ngarbage"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 65 ---------------------------------------------------------

    #[test]
    fn u65_detects_parses_and_round_trips() {
        let format = UnknownSubtitle65;
        let sample = "00:00:08,00:00:13\nThe 8.7 update will bring the British guns,";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, sample);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(ms(&subtitle.paragraphs[0].start_time), 8000.0);
        assert_eq!(ms(&subtitle.paragraphs[0].end_time), 13_000.0);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "The 8.7 update will bring the British guns,"
        );

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            written,
            "00:00:08,00:00:13\nThe 8.7 update will bring the British guns,"
        );
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
    }

    #[test]
    fn u65_write_rounds_seconds_and_flattens_lines() {
        let format = UnknownSubtitle65;
        let written = format
            .to_text(&one("a\nb", 59_600.0, 61_400.0), String::new())
            .unwrap();
        assert!(written.starts_with("00:00:60,00:01:01\na b"));
    }

    #[test]
    fn u65_time_code_without_text_is_rejected() {
        let format = UnknownSubtitle65;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines("00:00:08,00:00:13"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 66 ---------------------------------------------------------

    #[test]
    fn u66_detects_parses_and_round_trips() {
        let format = UnknownSubtitle66;
        let sample = "   24       10:08:57:17   10:08:59:15       01:23\nThe question is,\n\n   25       10:08:59:19   10:09:04:01       04:07\nis this upside-down vision\npermanent or only temporary?";
        assert!(format.is_mine(&lines(sample), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, sample);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "The question is,");
        assert_eq!(
            subtitle.paragraphs[1].text,
            "is this upside-down vision\npermanent or only temporary?"
        );

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("    1       "));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "The question is,");
    }

    #[test]
    fn u66_header_without_text_is_rejected() {
        let format = UnknownSubtitle66;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(
                    &mut subtitle,
                    &lines("1       00:00:01:00   00:00:02:00       01:00"),
                    "a.txt"
                )
                .is_err()
        );
    }

    // -- Unknown 67 ---------------------------------------------------------

    #[test]
    fn u67_writes_parses_and_round_trips() {
        let format = UnknownSubtitle67;
        let subtitle = one("Tom & Jerry <3", 1500.0, 2500.0);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            written,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Data autoStart=\"true\" contentPath=\"\">\n  <Cue value=\"1500\" lineBreakBefore=\"true\">Tom &amp; Jerry &lt;3</Cue>\n</Data>"
        );
        assert!(format.is_mine(&lines(&written), "a.xml"));

        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Tom & Jerry <3");
        assert_eq!(ms(&reread.paragraphs[0].start_time), 1500.0);
        assert!(ms(&reread.paragraphs[0].end_time) > 1500.0);
    }

    #[test]
    fn u67_empty_subtitle_writes_self_closing_root() {
        let format = UnknownSubtitle67;
        let written = format.to_text(&Subtitle::empty(), String::new()).unwrap();
        assert_eq!(
            written,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Data autoStart=\"true\" contentPath=\"\" />"
        );
    }

    #[test]
    fn u67_comma_value_and_malformed_xml() {
        let format = UnknownSubtitle67;
        let subtitle = load(
            &format,
            "<Data autoStart=\"true\" contentPath=\"\"><Cue value=\"1,5\" lineBreakBefore=\"true\">x</Cue></Data>",
        );
        // C# reads the value as total milliseconds, so "1,5" is 1.5 ms.
        assert_eq!(ms(&subtitle.paragraphs[0].start_time), 1.5);

        assert!(!format.is_mine(&lines("<Cue value=\"1\">x</Cue>"), "a.xml"));
        let mut broken = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut broken, &lines("<Data><Cue value=\"1\">x"), "a.xml")
                .is_err()
        );
    }

    // -- Unknown 68 ---------------------------------------------------------

    #[test]
    fn u68_detects_parses_and_round_trips() {
        let format = UnknownSubtitle68;
        assert!(format.is_mine(&lines("Hello\n  10:00:44F11\n"), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, ";» header\n\nHello\n  10:00:44F11  10:00:46F18\n");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert!(subtitle.header.contains(";» header"));
        assert!(ms(&subtitle.paragraphs[0].start_time) > 36_000_000.0);
        assert!(ms(&subtitle.paragraphs[0].end_time) > ms(&subtitle.paragraphs[0].start_time));

        let written = format
            .to_text(&one("First\nSecond", 1000.0, 3000.0), String::new())
            .unwrap();
        assert!(written.starts_with(";» Video file:"));
        assert!(written.contains("First\nSecond\n  00:00:01F00   00:00:03F00"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "First\nSecond");
    }

    #[test]
    fn u68_music_note_and_italic_markers_round_trip() {
        let format = UnknownSubtitle68;
        let written = format
            .to_text(&one("♪ la", 1000.0, 2000.0), String::new())
            .unwrap();
        assert!(written.contains("| la\n"));

        let written = format
            .to_text(&one("<i>Hi</i>", 1000.0, 2000.0), String::new())
            .unwrap();
        assert!(written.contains(",b\nHi\n"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "<i>Hi</i>");
    }

    #[test]
    fn u68_second_time_code_closes_a_missing_end() {
        let format = UnknownSubtitle68;
        let subtitle = load(&format, "One\n  10:00:01F00\nTwo\n  10:00:03F00\n");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            ms(&subtitle.paragraphs[0].end_time),
            ms(&subtitle.paragraphs[1].start_time) - 24.0
        );
    }

    #[test]
    fn u68_empty_input_is_rejected() {
        let format = UnknownSubtitle68;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(";» only a header"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 69 ---------------------------------------------------------

    const U69_SAMPLE: &str = "1) 00:00:06:14 00:00:07:07 Durée : 00:18 Lisibilité : 011 Intervalle : 06:14 Nbc : 018\ntext";

    #[test]
    fn u69_detects_parses_and_round_trips() {
        let format = UnknownSubtitle69;
        assert!(format.is_mine(&lines(U69_SAMPLE), "a.txt"));
        assert!(!format.is_mine(&lines("hello"), "a.txt"));

        let subtitle = load(&format, U69_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(ms(&subtitle.paragraphs[0].start_time) >= 6000.0);
        assert!(ms(&subtitle.paragraphs[0].end_time) > ms(&subtitle.paragraphs[0].start_time));
        assert_eq!(subtitle.paragraphs[0].text, "text");

        let written = format
            .to_text(&one("Hello", 1000.0, 3000.0), String::new())
            .unwrap();
        assert_eq!(
            written,
            "1) 00:00:01:00 00:00:03:00 Durée : 02:00 Lisibilité : 011 Intervalle : 06:14 Nbc : 005\nHello"
        );
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "Hello");
    }

    #[test]
    fn u69_blank_line_does_not_split_text() {
        let format = UnknownSubtitle69;
        let subtitle = load(
            &format,
            "1) 00:00:06:14 00:00:07:07 Durée : 00:18 Lisibilité : 011 Intervalle : 06:14 Nbc : 018\nline1\n\nline2\n",
        );
        assert_eq!(subtitle.paragraphs[0].text, "line1\nline2");
    }

    #[test]
    fn u69_plain_text_is_rejected() {
        let format = UnknownSubtitle69;
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines("no cues here"), "a.txt")
                .is_err()
        );
    }
}
