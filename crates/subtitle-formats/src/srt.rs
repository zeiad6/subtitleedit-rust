//! SubRip (.srt) reader/writer - the Rust port of the C# `SubRip` format.
//!
//! The reader is anchored on time code lines instead of walking a
//! number/time code/text state machine: every line that parses as
//! "start --> end" starts a paragraph, and the lines between two time code
//! lines are the text of the first one, minus surrounding blank lines and
//! minus a trailing number line (the next paragraph's number). That makes
//! missing numbers, missing or extra blank lines and blank lines inside the
//! text all fall out of the same rule, with no look-ahead window.
//!
//! Time code lines are parsed in place, tolerating the usual hand-edit damage:
//! '.', ';', ':' or Arabic commas as decimal separator, missing hours or
//! milliseconds, one- or four-digit fields, '->', '—>', '-- >', '- -' etc. as
//! the arrow, stray spaces, a letter O for a zero and trailing position info.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999, is_blank_line, is_space};
use crate::{FormatError, SubtitleFormat};

/// The C# `TimeCode.MaxSupportedTotalMilliseconds`: 9999:59:59,999, about
/// 416 days. Time codes past it are written through `TimeCode.ToString`.
const MAX_SUPPORTED_TOTAL_MILLIS: f64 = 35_999_999_999.0;

/// The two error messages the C# reader reports, with the same fields.
const ERROR_TIME_CODE: &str = "Line {0} - error reading time code: {1}";
const ERROR_NUMBER: &str = "Line {0} - expected subtitle number: {1}";

/// Beyond the error text the C# `MaxErrorsLength` caps.
const MAX_ERRORS_LENGTH: usize = 2000;

/// SubRip (.srt), plus the ".wsrt" alternate extension.
#[derive(Debug)]
pub struct Srt;

/// What a load reports beyond the paragraphs themselves.
///
/// The C# reader keeps its parse errors on the format instance
/// (`SubRip.Errors`/`ErrorCount`) and detection reads them back; a stateless
/// Rust reader returns them instead.
#[derive(Clone, Debug, Default)]
pub struct LoadReport {
    /// How many lines failed to parse.
    pub error_count: usize,
    /// The error text, one line per error, capped like the C# builder.
    pub errors: String,
    /// True when at least one cue line was damaged but recognisable.
    pub found_malformed_cue: bool,
}

/// One parsed "start --> end" line.
struct TimeCodeLine {
    start_total: i64,
    end_total: i64,
    start_ms: i32,
    end_ms: i32,
    start_ms_digits: i32,
    end_ms_digits: i32,
}

/// The outcome of reading one line, the C# `TryParseTimeCodeLine`'s return
/// value plus the `TimeCodeLine.LooksLikeTimeCode` the caller reads when the
/// parse fails: a damaged time code line is still treated as a cue, a text
/// line is not.
enum TimeCodeLineResult {
    /// The line parsed as "start --> end".
    Parsed(TimeCodeLine),
    /// The line did not parse, but it starts with a digit, holds a '>' and at
    /// least three ':' - a damaged time code rather than a text line.
    DamagedTimeCode,
    /// The line is not a time code at all.
    NotATimeCode,
}

impl TimeCodeLine {
    fn default() -> Self {
        Self {
            start_total: 0,
            end_total: 0,
            start_ms: 0,
            end_ms: 0,
            start_ms_digits: 0,
            end_ms_digits: 0,
        }
    }
}

/// One side of a tolerantly parsed time code.
#[derive(Clone, Copy, Default)]
struct TimeCodeSide {
    total: i64,
    ms: i32,
    ms_digits: i32,
    groups: i32,
    /// True when a ',' or '.' (not ':') preceded the milliseconds.
    ms_after_decimal: bool,
}

/// The state the C# reader carries across the line loop.
struct LoadState<'a> {
    lines: &'a [String],
    is_wsrt: bool,
    is_ms_frames: bool,
    error_count: usize,
    errors: String,
}

impl LoadState<'_> {
    fn add_error(&mut self, message: &str, line_index: usize, line: &str) {
        self.error_count += 1;
        if self.errors.len() < MAX_ERRORS_LENGTH {
            self.errors
                .push_str(&message.replace("{0}", &(line_index + 1).to_string()));
            self.errors.push('\n');
            let _ = line; // kept in the signature for parity with the C# helper
        }
    }
}

impl Srt {
    /// The C# `SubRip.IsMine`: load the lines and say whether they are SubRip.
    pub fn is_mine(lines: &[String], file_name: &str) -> bool {
        if !lines.is_empty()
            && lines[0]
                .get(..6)
                .is_some_and(|head| head.eq_ignore_ascii_case("WEBVTT"))
        {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        let (report, found_malformed_cue) = load_core(&mut subtitle, lines, file_name);
        subtitle.paragraphs.len() > report.error_count
            || (found_malformed_cue && !subtitle.paragraphs.is_empty())
    }

    /// Load the lines into `subtitle` and report what the parse found.
    pub fn load(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<LoadReport, FormatError> {
        let (report, _) = load_core(subtitle, lines, file_name);
        Ok(report)
    }

    /// The C# `SubRip.ToText`: number, time code line, text and a blank line
    /// per paragraph, the whole body trimmed, and two line breaks at the end.
    pub fn to_text(subtitle: &Subtitle) -> String {
        let mut body = String::new();
        for p in &subtitle.paragraphs {
            body.push_str(&p.number.to_string());
            body.push('\n');
            body.push_str(&format_time_code(&p.start_time));
            body.push_str(" --> ");
            body.push_str(&format_time_code(&p.end_time));
            body.push('\n');
            body.push_str(&p.text);
            body.push_str(NEWLINE);
            body.push_str(NEWLINE);
        }
        let mut out = body.trim().to_string();
        out.push_str(NEWLINE);
        out.push_str(NEWLINE);
        out
    }
}

impl SubtitleFormat for Srt {
    fn extension(&self) -> &str {
        "srt"
    }

    fn name(&self) -> &str {
        "SubRip"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Srt::is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        self.load(subtitle, lines, file_name).map(|_| ())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(Srt::to_text(subtitle))
    }
}

/// The C# `SubRip.LoadSubtitleCore`.
///
/// Returns the load report and the `foundMalformedCue` flag detection needs.
fn load_core(subtitle: &mut Subtitle, lines: &[String], file_name: &str) -> (LoadReport, bool) {
    let is_wsrt = file_name.to_lowercase().ends_with(".wsrt");
    let recover_numbered_cues = is_wsrt || file_name.to_lowercase().ends_with(".srt");
    subtitle.paragraphs.clear();

    let mut state = LoadState {
        lines,
        is_wsrt,
        is_ms_frames: true,
        error_count: 0,
        errors: String::new(),
    };
    let mut current: Option<usize> = None;
    let mut block_start = 0;
    let mut renumber = false;
    let mut found_malformed_cue = false;

    for i in 0..lines.len() {
        let line = &lines[i];
        match try_parse_time_code_line(line) {
            TimeCodeLineResult::Parsed(tc) => {
                let number = close_block(&mut state, subtitle, current, block_start, i);

                // Two-digit "milliseconds" no higher than 30 everywhere means they
                // are frames.
                if is_not_frames(tc.start_ms_digits, tc.start_ms)
                    || is_not_frames(tc.end_ms_digits, tc.end_ms)
                {
                    state.is_ms_frames = false;
                }

                let paragraph = Paragraph::new(
                    0,
                    "",
                    TimeCode::new(tc.start_total as f64),
                    TimeCode::new(tc.end_total as f64),
                );
                current = Some(subtitle.paragraphs.len());
                if number >= 0 {
                    subtitle.paragraphs.push(Paragraph {
                        number,
                        ..paragraph
                    });
                } else {
                    renumber = true;
                    subtitle.paragraphs.push(paragraph);
                }

                block_start = i + 1;
            }
            outcome => {
                let malformed_numbered_cue = recover_numbered_cues
                    && i > 0
                    && (i == 1 || is_blank_line(&lines[i - 2]))
                    && line.contains("-->")
                    && try_parse_number(&lines[i - 1]).is_some();
                let looks_like = matches!(outcome, TimeCodeLineResult::DamagedTimeCode);
                if looks_like || malformed_numbered_cue {
                    found_malformed_cue |= malformed_numbered_cue;
                    // Unreadable time code: the text below it belongs to no
                    // paragraph (and is counted as errors), as does its number
                    // line above it.
                    close_block(&mut state, subtitle, current, block_start, i);
                    state.add_error(ERROR_TIME_CODE, i, line);
                    current = None;
                    block_start = i + 1;
                }
            }
        }
    }

    close_block(&mut state, subtitle, current, block_start, lines.len());

    if renumber {
        renumber_paragraphs(subtitle);
    }

    if state.is_ms_frames && !subtitle.paragraphs.is_empty() {
        for p in &mut subtitle.paragraphs {
            p.start_time = frames_from_time_code(p.start_time);
            p.end_time = frames_from_time_code(p.end_time);
        }
    }

    let report = LoadReport {
        error_count: state.error_count,
        errors: state.errors,
        found_malformed_cue,
    };
    (report, found_malformed_cue)
}

/// Rewrite the milliseconds field of a time code from frames.
fn frames_from_time_code(time_code: TimeCode) -> TimeCode {
    let total = time_code.total_milliseconds;
    let ms = total.rem_euclid(1000.0);
    TimeCode::new(total - ms + frames_to_milliseconds_max_999(ms))
}

/// Renumber from one, the C# `Subtitle.Renumber`.
fn renumber_paragraphs(subtitle: &mut Subtitle) {
    for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
        p.number = index as i32 + 1;
    }
}

/// True when the milliseconds field is not a two-digit frame count no higher
/// than 30.
fn is_not_frames(ms_digits: i32, ms: i32) -> bool {
    ms_digits != 0 && (ms_digits != 2 || ms > 30)
}

/// The C# `SubRip.CloseBlock`: assign the lines `[from, to)` between two time
/// code lines to the current paragraph (minus surrounding blank lines and a
/// trailing number line) and return that number, or -1.
fn close_block(
    state: &mut LoadState<'_>,
    subtitle: &mut Subtitle,
    paragraph: Option<usize>,
    from: usize,
    to: usize,
) -> i32 {
    let lines = state.lines;
    let mut end = to;
    while end > from && is_blank_line(&lines[end - 1]) {
        end -= 1;
    }

    // At the end of the file there is no next paragraph, so a last number
    // line is only a (dangling) paragraph number when a blank line separates
    // it from the text - a paragraph whose only text is a number ("1999")
    // keeps it.
    let mut number = -1;
    if end > from
        && let Some(n) = try_parse_number(&lines[end - 1])
    {
        let dangling_is_number = to < lines.len()
            || paragraph.is_none()
            || (end - 1 > from && is_blank_line(&lines[end - 2]));
        if dangling_is_number {
            number = n;
            end -= 1;
            while end > from && is_blank_line(&lines[end - 1]) {
                end -= 1;
            }
        }
    }

    let mut start = from;
    while start < end && is_blank_line(&lines[start]) {
        start += 1;
    }

    if start >= end {
        return number;
    }

    match paragraph {
        None => {
            for (i, line) in lines.iter().enumerate().take(end).skip(start) {
                if !is_blank_line(line) {
                    state.add_error(ERROR_NUMBER, i, line);
                }
            }
            number
        }
        Some(index) => {
            let text = build_text(lines, start, end);
            let text = if state.is_wsrt && text.contains("<3") {
                replace_wsrt_italics(&text)
            } else {
                text
            };
            subtitle.paragraphs[index].text = text;
            number
        }
    }
}

/// Join the text lines `[start, end)` with a line break.
///
/// Each line loses trailing white space, DEL and NUL characters plus leading
/// DELs, and a NUL inside becomes a space.
fn build_text(lines: &[String], start: usize, end: usize) -> String {
    let bounds: Vec<(usize, usize, bool)> = lines[start..end]
        .iter()
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let (s, e) = text_bounds(&chars);
            let has_nul = chars[s..e].contains(&'\0');
            (s, e, has_nul)
        })
        .collect();

    let any_nul = bounds.iter().any(|(_, _, has_nul)| *has_nul);
    if end - start == 1 && !any_nul {
        let line = &lines[start];
        let chars: Vec<char> = line.chars().collect();
        let (s, e, _) = bounds[0];
        return if s == 0 && e == chars.len() {
            line.clone()
        } else {
            chars[s..e].iter().collect()
        };
    }

    let mut out = String::new();
    for (index, line) in lines[start..end].iter().enumerate() {
        if index > 0 {
            out.push_str(NEWLINE);
        }
        let chars: Vec<char> = line.chars().collect();
        let (s, e, _) = bounds[index];
        for &c in &chars[s..e] {
            out.push(if c == '\0' { ' ' } else { c });
        }
    }
    out
}

/// The bounds of the text of one line: no trailing white space, DEL or NUL,
/// no leading DEL. Leading white space is kept, like the C# `GetTextBounds`.
fn text_bounds(chars: &[char]) -> (usize, usize) {
    let mut start = 0;
    let mut end = chars.len();
    while end > 0 {
        let c = chars[end - 1];
        if c == '\u{007F}' || c == '\0' || c.is_whitespace() {
            end -= 1;
        } else {
            break;
        }
    }
    while start < end && chars[start] == '\u{007F}' {
        start += 1;
    }
    (start, end)
}

/// The C# `SubRip.TryParseNumber`: 1-9 digits, nothing else, after trimming
/// the C# white space set at both ends.
fn try_parse_number(line: &str) -> Option<i32> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut len = chars.len();
    while i < len && is_space(chars[i]) {
        i += 1;
    }
    while len > i && is_space(chars[len - 1]) {
        len -= 1;
    }
    if len <= i || len - i > 9 {
        return None;
    }
    let mut number: i32 = 0;
    for &c in &chars[i..len] {
        let d = (c as i32) - ('0' as i32);
        if !(0..=9).contains(&d) {
            return None;
        }
        number = number * 10 + d;
    }
    Some(number)
}

/// Write a time code as "hh:mm:ss,fff" - the C# `AppendTimeCode`.
///
/// Hours are two digits up to 99 and plain above it; a negative time code or
/// one past the supported maximum goes through `TimeCode.ToString`, which
/// carries the sign.
pub fn format_time_code(time_code: &TimeCode) -> String {
    let total = time_code.total_milliseconds;
    if total < 0.0 || total > MAX_SUPPORTED_TOTAL_MILLIS {
        return format_time_code_with_sign(time_code);
    }
    // The C# builds a TimeSpan, which rounds to its nearest tick first.
    let total = (time_code.total_milliseconds * 10000.0).round() / 10000.0;
    let total = total.trunc();
    let ms = total.rem_euclid(1000.0) as i64;
    let sec = (total / 1000.0).rem_euclid(60.0) as i64;
    let min = (total / 60000.0).rem_euclid(60.0) as i64;
    let hours = (total / 3600000.0) as i64;

    let hours_text = if hours > 99 {
        hours.to_string()
    } else {
        format!("{hours:02}")
    };
    format!("{hours_text}:{min:02}:{sec:02},{:03}", ms)
}

/// A negative time code the way the C# `TimeCode.ToString` writes it: a sign
/// in front of the absolute components.
fn format_time_code_with_sign(time_code: &TimeCode) -> String {
    let total = (time_code.total_milliseconds * 10000.0).round() / 10000.0;
    let sign = if total < 0.0 { "-" } else { "" };
    let total = total.abs().trunc();
    format!(
        "{sign}{:02}:{:02}:{:02},{:03}",
        (total / 3600000.0) as i64,
        (total / 60000.0).rem_euclid(60.0) as i64,
        (total / 1000.0).rem_euclid(60.0) as i64,
        total.rem_euclid(1000.0) as i64
    )
}

/// Replace the `.wsrt` italic markers `<3x>`/`</3x>` with `<i>`/`</i>`.
fn replace_wsrt_italics(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let matched = if chars[i] == '<' {
            let start = chars[i..].starts_with(&['<', '3']).then(|| {
                chars.get(i + 2).is_some_and(|c| c.is_ascii_digit())
                    && chars.get(i + 3) == Some(&'>')
            });
            let end = chars[i..].starts_with(&['<', '/', '3']).then(|| {
                chars.get(i + 3).is_some_and(|c| c.is_ascii_digit())
                    && chars.get(i + 4) == Some(&'>')
            });
            match (start, end) {
                (Some(true), _) => {
                    out.push_str("<i>");
                    i += 4;
                    true
                }
                (_, Some(true)) => {
                    out.push_str("</i>");
                    i += 5;
                    true
                }
                _ => false,
            }
        } else {
            false
        };
        if !matched {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The C# `SubRip.TryParseTimeCodeLine`.
fn try_parse_time_code_line(line: &str) -> TimeCodeLineResult {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut pos = 0;
    while pos < len && is_space(chars[pos]) {
        pos += 1;
    }
    if len - pos < 7 {
        return TimeCodeLineResult::NotATimeCode;
    }
    let first = chars[pos];
    if !(first.is_ascii_digit() || first == '-') {
        return TimeCodeLineResult::NotATimeCode;
    }

    let mut result = TimeCodeLine::default();
    if len - pos >= 29 && try_parse_canonical(&chars, pos, &mut result) {
        return TimeCodeLineResult::Parsed(result);
    }
    if try_parse_tolerant(&chars, pos, &mut result) {
        return TimeCodeLineResult::Parsed(result);
    }

    // The C# sets `TimeCodeLine.LooksLikeTimeCode` on its out parameter and
    // returns false, and the caller reads it to tell a damaged time code from
    // a text line - the same flag the two gates above refuse on.
    if first != '-' && chars[pos..].contains(&'>') && count_colons(&chars, pos) >= 3 {
        TimeCodeLineResult::DamagedTimeCode
    } else {
        TimeCodeLineResult::NotATimeCode
    }
}

/// A damaged time code line has the colons of two time codes; text such as
/// "10:30 --> 11:00" does not.
fn count_colons(chars: &[char], pos: usize) -> i32 {
    chars[pos..].iter().filter(|c| **c == ':').count() as i32
}

/// "hh:mm:ss,mmm --> hh:mm:ss,mmm", optionally followed by a space and
/// anything else (position info).
fn try_parse_canonical(chars: &[char], p: usize, result: &mut TimeCodeLine) -> bool {
    let at = |i: usize| chars[p + i];
    let ok_shape = at(2) == ':'
        && at(5) == ':'
        && at(8) == ','
        && at(12) == ' '
        && at(13) == '-'
        && at(14) == '-'
        && at(15) == '>'
        && at(16) == ' '
        && at(19) == ':'
        && at(22) == ':'
        && at(25) == ','
        && is_valid_tail(chars, p + 29, true);
    if !ok_shape {
        return false;
    }

    let start_h = digits2(chars, p);
    let start_m = digits2(chars, p + 3);
    let start_s = digits2(chars, p + 6);
    let start_ms = digits3(chars, p + 9);
    let end_h = digits2(chars, p + 17);
    let end_m = digits2(chars, p + 20);
    let end_s = digits2(chars, p + 23);
    let end_ms = digits3(chars, p + 26);
    if [
        start_h, start_m, start_s, start_ms, end_h, end_m, end_s, end_ms,
    ]
    .iter()
    .any(|v| *v < 0)
    {
        return false;
    }

    result.start_total =
        ((start_h as i64 * 60 + start_m as i64) * 60 + start_s as i64) * 1000 + start_ms as i64;
    result.end_total =
        ((end_h as i64 * 60 + end_m as i64) * 60 + end_s as i64) * 1000 + end_ms as i64;
    result.start_ms = start_ms;
    result.end_ms = end_ms;
    result.start_ms_digits = 3;
    result.end_ms_digits = 3;
    true
}

fn digits2(chars: &[char], i: usize) -> i32 {
    let a = chars[i] as i32 - '0' as i32;
    let b = chars[i + 1] as i32 - '0' as i32;
    if !(0..=9).contains(&a) || !(0..=9).contains(&b) {
        return -1;
    }
    a * 10 + b
}

fn digits3(chars: &[char], i: usize) -> i32 {
    let a = chars[i] as i32 - '0' as i32;
    let b = chars[i + 1] as i32 - '0' as i32;
    let c = chars[i + 2] as i32 - '0' as i32;
    if !(0..=9).contains(&a) || !(0..=9).contains(&b) || !(0..=9).contains(&c) {
        return -1;
    }
    a * 100 + b * 10 + c
}

/// The tolerant reader: two time codes separated by any mix of arrow
/// characters, each side 2-4 numeric groups with an optional leading '-'.
fn try_parse_tolerant(chars: &[char], pos: usize, result: &mut TimeCodeLine) -> bool {
    let mut pos = pos;
    let mut start = TimeCodeSide::default();
    if !try_parse_side(chars, &mut pos, &mut start) {
        return false;
    }

    // The arrow: any mix of '-', '–', '—', '=', '~', '>' and spaces ("-->",
    // "->", "—>", "- ->", "-->>", "==>", "--"...). A '-' straight after the
    // '>' that is followed by a digit is the sign of a negative end time, not
    // part of the arrow.
    let len = chars.len();
    let mut arrow_chars = 0;
    let mut has_greater_than = false;
    while pos < len {
        let c = chars[pos];
        if c == '>' {
            has_greater_than = true;
        } else if c == '-' || c == '\u{2013}' || c == '\u{2014}' || c == '=' || c == '~' {
            if has_greater_than && pos + 1 < len && chars[pos + 1].is_ascii_digit() {
                break;
            }
        } else if !is_space(c) {
            break;
        } else {
            pos += 1;
            continue;
        }
        arrow_chars += 1;
        pos += 1;
    }

    if arrow_chars == 0 {
        return false;
    }
    let mut end = TimeCodeSide::default();
    if !try_parse_side(chars, &mut pos, &mut end) {
        return false;
    }

    // Only accept full-looking time codes, so text such as "10:30 --> 11:00"
    // or "10:30:00 - 11:00:00" does not turn into a paragraph. Without a '>'
    // they must be complete "hh:mm:ss,mmm" - other formats use "-" or "–"
    // between frame time codes.
    if has_greater_than {
        if start.groups < 3 || end.groups < 3 {
            return false;
        }
    } else if !is_complete_with_milliseconds(&start) || !is_complete_with_milliseconds(&end) {
        return false;
    }

    if !is_valid_tail(chars, pos, false) {
        return false;
    }

    result.start_total = start.total;
    result.end_total = end.total;
    result.start_ms = start.ms;
    result.end_ms = end.ms;
    result.start_ms_digits = start.ms_digits;
    result.end_ms_digits = end.ms_digits;
    true
}

fn is_complete_with_milliseconds(side: &TimeCodeSide) -> bool {
    side.groups == 4 && side.ms_digits == 3 && side.ms_after_decimal
}

/// After the end time: nothing but white space, or position info ("X1:100
/// X2:200 Y1:10 Y2:20"). The canonical line also keeps the old reader's "a
/// space and anything". Other text there is another format's line (Sony
/// DVDArchitect, Unknown 101...), not SubRip.
fn is_valid_tail(chars: &[char], pos: usize, allow_any_after_space: bool) -> bool {
    let len = chars.len();
    let mut i = pos;
    while i < len && is_space(chars[i]) {
        i += 1;
    }
    if i >= len {
        return true;
    }
    if (chars[i] == 'X' || chars[i] == 'x') && i + 1 < len && chars[i + 1].is_ascii_digit() {
        return true;
    }
    allow_any_after_space && chars[pos] == ' '
}

fn is_group_separator(c: char) -> bool {
    c == ':'
        || c == ','
        || c == '.'
        || c == ';'
        || c == '\u{066C}'
        || c == '\u{00A1}'
        || c == '\u{0098}'
        || c == '\u{FF1A}'
        || c == '\u{FF0C}'
        || c == '\u{066B}'
}

fn is_decimal_separator(c: char) -> bool {
    c != ':' && c != '\u{FF1A}'
}

/// Reads one time code: 2-4 numeric groups separated by ':', ',', '.', ';'
/// (with optional spaces around the separator), with an optional leading '-'.
fn try_parse_side(chars: &[char], pos: &mut usize, side: &mut TimeCodeSide) -> bool {
    let len = chars.len();
    while *pos < len && is_space(chars[*pos]) {
        *pos += 1;
    }

    let mut negative = false;
    if *pos < len && chars[*pos] == '-' {
        negative = true;
        *pos += 1;
        while *pos < len && is_space(chars[*pos]) {
            *pos += 1;
        }
    }

    let mut groups = [0i32; 4];
    let mut group_count = 0;
    let mut last_digits; // assigned on every iteration that can reach the break
    let mut last_separator = '\0';
    loop {
        let mut value: i32 = 0;
        let mut digits = 0;
        let mut real_digits = 0;
        while *pos < len {
            let c = chars[*pos];
            let d = if c.is_ascii_digit() {
                real_digits += 1;
                c.to_digit(10).unwrap() as i32
            } else if c == 'O' || c == 'o' {
                0 // OCR/typing slip: letter O for zero
            } else {
                break;
            };
            digits += 1;
            if digits > 9 {
                return false;
            }
            value = value * 10 + d;
            *pos += 1;
        }

        if real_digits == 0 {
            return false;
        }

        groups[group_count.min(3)] = value;
        group_count += 1;
        last_digits = digits;

        let mut p = *pos;
        while p < len && chars[p] == ' ' {
            p += 1;
        }
        if group_count == 4 || p >= len || !is_group_separator(chars[p]) {
            break;
        }

        let separator = chars[p];
        p += 1;
        while p < len && chars[p] == ' ' {
            p += 1;
        }
        if p >= len || (chars[p].to_digit(10).is_none() && chars[p] != 'O' && chars[p] != 'o') {
            break; // e.g. a trailing '.', leave it
        }

        last_separator = separator;
        *pos = p;
    }

    let (h, m, sec, mut ms, mut ms_digits) = match group_count {
        4 => (groups[0], groups[1], groups[2], groups[3], last_digits),
        3 => {
            if is_decimal_separator(last_separator) || last_digits == 3 {
                (0, groups[0], groups[1], groups[2], last_digits) // missing hours
            } else {
                (groups[0], groups[1], groups[2], 0, 0) // missing milliseconds
            }
        }
        2 => {
            if is_decimal_separator(last_separator) {
                (0, 0, groups[0], groups[1], last_digits)
            } else {
                (0, groups[0], groups[1], 0, 0)
            }
        }
        _ => return false,
    };

    // Milliseconds with too many digits: keep the first three
    // ("01,0005" -> 0 ms).
    while ms_digits > 3 {
        ms /= 10;
        ms_digits -= 1;
    }

    let total = ((h as i64 * 60 + m as i64) * 60 + sec as i64) * 1000 + ms as i64;
    side.total = if negative { -total } else { total };
    side.ms = ms;
    side.ms_digits = ms_digits;
    side.groups = group_count as i32;
    side.ms_after_decimal = ms_digits > 0 && is_decimal_separator(last_separator);
    true
}
