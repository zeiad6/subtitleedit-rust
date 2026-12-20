//! Wave 16 formats U5: `Unknown 81` … `Unknown 92`.
//!
//! C# references: `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle81.cs` …
//! `UnknownSubtitle92.cs`.
//!
//! # Documented differences / limits
//!
//! - The crate has no `regex` dependency, so every C# `Regex` detection is a
//!   hand-written index matcher that accepts the same line shape (and rejects
//!   the same near-misses). Frame conversions use the crate's default 23.976
//!   rate, matching `line_format_helpers`.
//! - `Utilities.AutoBreakLine` (C# Unknown 86/88/89) is not ported; text is
//!   kept as loaded so nothing is dropped. `RecalculateDisplayTimes` is
//!   mirrored with the default C# limits (8000 ms max display, 24 ms gap, 15
//!   cps) applied in the loader, exactly as the C# readers do.
//! - `HtmlUtil.RemoveHtmlTags(text, true)` is [`visible_text`] (tags plus SSA
//!   blocks); the single-argument form is [`strip_html_tags`].
//! - RTF (Unknown 83) is a pragmatic subset: it round-trips the `\par`,
//!   `\tab`, escaped braces, `\'hh` and `\uN` escapes the C# `ToRtf` writer
//!   emits, and ignores font/style/info tables. It is not a full RTF engine.
//! - XML (Unknown 91/92) is parsed by hand: elements, attributes and CDATA
//!   sections are understood; DTDs, namespaces and processing instructions
//!   are not. `XmlResolver = null` is honoured by never resolving anything.
//! - `TimeCode` stores total milliseconds only; there is no `(h, m, s, ms)`
//!   constructor, so components are recomputed from the total on write.
//! - Negative time codes (C# Unknown 87) fail to parse in the reference
//!   itself (the `'-'` is normalised to `':'` before splitting), so they are
//!   treated as undetectable here too — matching C#, not improving on it.
//! - The C# writer for Unknown 84 emits `<start><end>` with no separator;
//!   that literal shape is reproduced, not the spaced shape shown in a code
//!   comment.
//! - Unknown 81's writer emits the fixed `Enigma / PAL / SDI Media Group`
//!   header; Unknown 85's writer emits the `ISUBTITLES MASTER` / `[END]`
//!   frame.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::line_format_helpers::{renumber, visible_text};
use crate::markup::{attribute, find_tag_end};
use crate::text::{
    decode_html_entities, is_integer, NEWLINE, optimal_display_milliseconds,
    split_lines, strip_html_tags, DEFAULT_FRAME_RATE,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MIN_MS_BETWEEN_LINES: f64 = 24.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

/// Frame count at which a two-digit frame field is carried into the next
/// second (23.976 - 0.001, rounded down to 23 for an integral comparison).
const FRAME_CARRY: i64 = 24;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn ms_to_frames(ms: f64) -> i64 {
    milliseconds_to_frames_max_frame_rate(ms)
}

/// Clock components `(hours, minutes, seconds, milliseconds)` of a total.
fn tc_parts(tc: &TimeCode) -> (i64, i64, i64, i64) {
    time_parts(tc)
}

/// `hh:mm:ss:ff` / `hh:mm:ss.ff` with a frame count that reaches the frame
/// rate carried into the next second - the C# `ToHHMMSSFF` shape.
fn encode_carried(tc: &TimeCode, sep: char) -> String {
    let (hours, minutes, seconds, milliseconds) = tc_parts(tc);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round() as i64;
    if frames >= FRAME_CARRY {
        let total_seconds = hours * 3_600 + minutes * 60 + seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}{sep}00",
            total_seconds / 3_600,
            (total_seconds / 60) % 60,
            total_seconds % 60
        );
    }
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}{sep}{frames:02}"
    )
}

/// `hh:mm:ss.ff` (period separator) with carry - Unknown 81's writer.
fn encode_period_ff(tc: &TimeCode) -> String {
    encode_carried(tc, '.')
}

/// `hh:mm:ss:ff` (colon separator) - Unknown 83/84's writer.
fn encode_colon_ff(tc: &TimeCode) -> String {
    encode_carried(tc, ':')
}

/// `hh:mm:ss` (whole seconds, optional leading minus) - Unknown 85's writer.
fn encode_hms(tc: &TimeCode) -> String {
    let total = tc.total_milliseconds();
    let sign = if total < 0.0 { "-" } else { "" };
    let (hours, minutes, seconds, _ms) = tc_parts(tc);
    format!(
        "{sign}{:02}:{:02}:{:02}",
        hours.abs(),
        minutes.abs(),
        seconds.abs()
    )
}

/// `m:ss` / `h:mm:ss` total-minutes clock - Unknown 88's writer.
fn encode_min_sec(tc: &TimeCode) -> String {
    let total = tc.total_milliseconds().max(0.0);
    let total_minutes = (total / 60_000.0).trunc() as i64;
    let seconds = ((total / 1_000.0).trunc() as i64) % 60;
    format!("{total_minutes}:{seconds:02}")
}

/// `0:ss` / `m:ss` / `h:mm:ss`, dropping whole minutes when under a minute -
/// Unknown 89's writer.
fn encode_89_time(tc: &TimeCode) -> String {
    let total = tc.total_milliseconds();
    let sign = if total < 0.0 { "-" } else { "" };
    let (hours, minutes, seconds, _ms) = tc_parts(&TimeCode::new(total.abs()));
    let text = if hours == 0 && minutes == 0 {
        format!("0:{seconds:02}")
    } else if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    };
    format!("{sign}{text}")
}

/// `HH:MM:SS:ff` / `HH:MM:SS.dd` split on `:` and `.` into four fields.
fn split_colon_dot(s: &str) -> Vec<&str> {
    s.split(|c| c == ':' || c == '.').collect()
}

/// Four-field clock `h:mm:ss:ff` at the default rate.
fn decode_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let millis = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000
        + ms_to_frames(frames as f64);
    Some(TimeCode::new(millis as f64))
}

/// Two- or three-field clock `m:ss` or `h:mm:ss` (no frames).
fn decode_hhmmss(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() == 2 {
        let minutes: i64 = parts[0].parse().ok()?;
        let seconds: i64 = parts[1].parse().ok()?;
        return Some(TimeCode::new(minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0));
    }
    if parts.len() == 3 {
        let hours: i64 = parts[0].parse().ok()?;
        let minutes: i64 = parts[1].parse().ok()?;
        let seconds: i64 = parts[2].parse().ok()?;
        return Some(TimeCode::new(
            hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0,
        ));
    }
    None
}

/// Whitespace runs are ASCII space and tab, matching the C# split char sets.
fn is_ws(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Split on space/tab, dropping empty runs - `String.Split(chars,
/// RemoveEmptyEntries)`.
fn split_ws(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && is_ws(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !is_ws(bytes[i]) {
            i += 1;
        }
        out.push(&s[start..i]);
    }
    out
}

fn two_digits(bytes: &[u8], i: &mut usize) -> bool {
    if *i + 2 > bytes.len() {
        return false;
    }
    if !bytes[*i].is_ascii_digit() || !bytes[*i + 1].is_ascii_digit() {
        return false;
    }
    *i += 2;
    true
}

fn digits(bytes: &[u8], i: &mut usize) -> bool {
    let start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    *i > start
}

// ---------------------------------------------------------------------------
// Unknown 81
// ---------------------------------------------------------------------------
//! Unknown 81 (`.txt`).
//!
//! Line shape: `N:  **hh:mm:ss.dd  hh:mm:ss.dd**  dd.dd  N` where the `**`
//! surrounds the time codes, the text itself uses `#` as an italics toggle
//! and `@+` / `@/` / `@|` as placement markers. C# reference:
//! `UnknownSubtitle81.cs`.

fn is_mine_line_81(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    if !digits(bytes, &mut i) {
        return false;
    }
    if i < bytes.len() && bytes[i] == b'a' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    while i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    }
    if !match_hhmmss_dd(bytes, &mut i) {
        return false;
    }
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    if !match_hhmmss_dd(bytes, &mut i) {
        return false;
    }
    while i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    }
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    if !match_dd_dot_dd(bytes, &mut i) {
        return false;
    }
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    i == bytes.len()
}

fn match_hhmmss_dd(bytes: &[u8], i: &mut usize) -> bool {
    if !two_digits(bytes, i) {
        return false;
    }
    if *i >= bytes.len() || bytes[*i] != b':' {
        return false;
    }
    *i += 1;
    if !two_digits(bytes, i) {
        return false;
    }
    if *i >= bytes.len() || bytes[*i] != b':' {
        return false;
    }
    *i += 1;
    if !two_digits(bytes, i) {
        return false;
    }
    if *i >= bytes.len() || bytes[*i] != b'.' {
        return false;
    }
    *i += 1;
    two_digits(bytes, i)
}

fn match_dd_dot_dd(bytes: &[u8], i: &mut usize) -> bool {
    if !two_digits(bytes, i) {
        return false;
    }
    if *i >= bytes.len() || bytes[*i] != b'.' {
        return false;
    }
    *i += 1;
    two_digits(bytes, i)
}

fn decode_81_time(s: &str) -> Option<TimeCode> {
    decode_four_parts(&split_colon_dot(s))
}

/// Remove `#` / `*` italics and placement markers the way `DecodeText` does.
fn decode_81_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut italic_on = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' {
            out.push_str(if italic_on { "</i>" } else { "<i>" });
            italic_on = !italic_on;
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    if italic_on {
        out.push_str("</i>");
    }
    out = out.replace("@+", "").replace("@/", "").replace("@|", "");
    // " </i>" -> "</i> "
    let mut result = String::with_capacity(out.len());
    let mut search = 0;
    while let Some(pos) = out[search..].find(" </i>") {
        result.push_str(&out[search..search + pos]);
        result.push_str("</i> ");
        search += pos + 5;
    }
    result.push_str(&out[search..]);
    result
}

/// Encode `<i>` / `</i>` as `#` and strip the rest of the markup - `EncodeText`.
fn encode_81_text(text: &str) -> String {
    let text = text.replace('#', "");
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if i + 3 <= chars.len() && chars[i] == '<' && chars[i + 1] == 'i' && chars[i + 2] == '>' {
            out.push('#');
            i += 3;
        } else if i + 4 <= chars.len()
            && chars[i] == '<'
            && chars[i + 1] == '/'
            && chars[i + 2] == 'i'
            && chars[i + 3] == '>'
        {
            out.push('#');
            i += 4;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    strip_html_tags(out.trim_end_matches('#').trim(), false)
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle81;

impl SubtitleFormat for UnknownSubtitle81 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 81"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_81(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut error_count = 0usize;
        let mut current: Option<Paragraph> = None;

        for line in lines {
            let s = line.trim();
            if s.len() >= 38 && s.len() <= 47 && is_mine_line_81(s) {
                if let Some(p) = current.take() {
                    subtitle.paragraphs.push(p);
                }
                let cleaned = s.replace('*', "");
                let parts = split_ws(&cleaned);
                if parts.len() >= 3 {
                    match (decode_81_time(parts[1]), decode_81_time(parts[2])) {
                        (Some(start), Some(end)) => {
                            current = Some(Paragraph::new(0, String::new(), start, end));
                        }
                        _ => {
                            error_count += 1;
                        }
                    }
                } else {
                    error_count += 1;
                }
            } else if let Some(p) = current.as_mut() {
                if !s.is_empty() {
                    if p.text.len() > 500 {
                        error_count += 1;
                        return Ok(());
                    }
                    if p.text.is_empty() {
                        p.text = s.to_string();
                    } else {
                        p.text.push(NEWLINE);
                        p.text.push_str(s);
                    }
                }
            }
        }
        if let Some(p) = current {
            subtitle.paragraphs.push(p);
        }

        for p in subtitle.paragraphs.iter_mut() {
            p.text = decode_81_text(&p.text);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{error_count} lines were not an Unknown 81 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str(&title);
        out.push_str(NEWLINE);
        out.push_str("Enigma");
        out.push_str(NEWLINE);
        out.push_str("PAL");
        out.push_str(NEWLINE);
        out.push_str("SDI Media Group");
        out.push_str(NEWLINE);
        out.push_str("ENGLISH (US)");
        out.push_str(NEWLINE);
        out.push_str("WB,GDMX,1:33,4x3");
        for _ in 0..7 {
            out.push_str(NEWLINE);
            out.push_str("0000.00");
        }
        out.push_str(NEWLINE);
        out.push_str("#: Italics Text");
        out.push_str(NEWLINE);
        out.push_str("@/: Force title");
        out.push_str(NEWLINE);
        out.push_str("@+: reposition top");
        out.push_str(NEWLINE);
        out.push_str("@|: reposition middle");
        out.push_str(NEWLINE);
        out.push_str(NEWLINE);
        out.push_str(NEWLINE); // AppendLine(pre) adds the trailing break

        let mut count = 1i32;
        for p in &subtitle.paragraphs {
            let dur_ms = (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).max(0.0);
            let (_h, _m, dur_s, dur_ms_part) = tc_parts(&TimeCode::new(dur_ms));
            let frames = ms_to_frames(dur_ms_part as f64);
            out.push_str(&format!(
                "     {count}:  {}  {}  {dur_s:02}.{frames:02}  {}\n",
                encode_period_ff(&p.start_time),
                encode_period_ff(&p.end_time),
                p.text.chars().count()
            ));
            for line in encode_81_text(&p.text).split('\n') {
                out.push_str("        ");
                out.push_str(line);
                out.push_str(NEWLINE);
            }
            out.push_str(NEWLINE);
            count += 1;
        }
        out.push_str(NEWLINE);
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Unknown 83
// ---------------------------------------------------------------------------
//! Unknown 83 (`.rtf`).
//!
//! Line shape: `N) hh:mm:ss:ff hh:mm:ss:ff Durée m:s Lis : n Nbc : n` followed
//! by the cue text on the next line. The whole document is RTF; the loader
//! decodes RTF first. C# reference: `UnknownSubtitle83.cs`.

fn is_mine_line_83(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b')' {
        return false;
    }
    i += 1;
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    if !match_colon_clock(bytes, &mut i) {
        return false;
    }
    let sp = i;
    while i < bytes.len() && is_ws(bytes[i]) {
        i += 1;
    }
    if i == sp {
        return false;
    }
    if !match_colon_clock(bytes, &mut i) {
        return false;
    }
    match_literal(bytes, &mut i, " Durée ")
        && match_colon_clock(bytes, &mut i)
        && match_literal(bytes, &mut i, " Lis : ")
        && digits(bytes, &mut i)
        && match_literal(bytes, &mut i, " Nbc : ")
        && digits(bytes, &mut i)
        && i == bytes.len()
}

fn match_colon_clock(bytes: &[u8], i: &mut usize) -> bool {
    if !digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if !digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if !digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    digits(bytes, i)
}

fn match_literal(bytes: &[u8], i: &mut usize, text: &str) -> bool {
    let tb = text.as_bytes();
    if i + tb.len() > bytes.len() {
        return false;
    }
    if &bytes[i..i + tb.len()] == tb {
        *i += tb.len();
        true
    } else {
        false
    }
}

fn decode_83_colon_clock(s: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    decode_four_parts(parts)
}

/// Minimal RTF -> plain text for the output of the C# `ToRtf` writer.
fn from_rtf(rtf: &str) -> String {
    let chars: Vec<char> = rtf.chars().collect();
    let mut output = String::new();
    let mut index = 0usize;
    let mut ignore_stack: Vec<bool> = Vec::new();
    let mut unicode_skip = 1usize;
    let mut skip_chars = 0usize;

    while index < chars.len() {
        let c = chars[index];
        let ignoring = ignore_stack.last().copied().unwrap_or(false);
        match c {
            '{' => {
                ignore_stack.push(ignoring);
                index += 1;
            }
            '}' => {
                if !ignore_stack.is_empty() {
                    ignore_stack.pop();
                }
                index += 1;
            }
            '\\' => {
                index += 1;
                let Some(next) = chars.get(index).copied() else {
                    break;
                };
                if next == '\'' {
                    if index + 2 < chars.len()
                        && chars[index + 1].is_ascii_hexdigit()
                        && chars[index + 2].is_ascii_hexdigit()
                    {
                        let hex: String = chars[index + 1..index + 3].iter().collect();
                        if let Ok(byte) = u8::from_str_radix(&hex, 16) && !ignoring {
                            output.push(byte as char);
                        }
                        index += 3;
                    } else {
                        index += 1;
                    }
                } else if next == '\\' || next == '{' || next == '}' {
                    if !ignoring {
                        output.push(next);
                    }
                    index += 1;
                } else if next == '*' {
                    if let Some(last) = ignore_stack.last_mut() {
                        *last = true;
                    }
                    index += 1;
                } else if next == '~' {
                    if !ignoring {
                        output.push('\u{00a0}');
                    }
                    index += 1;
                } else if next == '-' {
                    if !ignoring {
                        output.push('\u{00ad}');
                    }
                    index += 1;
                } else if next == '_' {
                    if !ignoring {
                        output.push('\u{2011}');
                    }
                    index += 1;
                } else if next.is_ascii_alphabetic() {
                    let start = index;
                    while chars.get(index).is_some_and(|c| c.is_ascii_alphabetic()) {
                        index += 1;
                    }
                    let word: String = chars[start..index].iter().collect();
                    let mut negative = false;
                    if chars.get(index) == Some(&'-') {
                        negative = true;
                        index += 1;
                    }
                    let number_start = index;
                    while chars.get(index).is_some_and(|c| c.is_ascii_digit()) {
                        index += 1;
                    }
                    let parameter: Option<i64> = if index > number_start {
                        chars[number_start..index]
                            .iter()
                            .collect::<String>()
                            .parse()
                            .ok()
                            .map(|value| if negative { -value } else { value })
                    } else {
                        None
                    };
                    if chars.get(index) == Some(&' ') {
                        index += 1;
                    }
                    if ignoring {
                        continue;
                    }
                    match word.as_str() {
                        "par" | "line" => output.push('\n'),
                        "tab" => output.push('\t'),
                        "uc" => unicode_skip = parameter.unwrap_or(1).max(0) as usize,
                        "u" => {
                            let mut value = parameter.unwrap_or(0);
                            if value < 0 {
                                value += 65536;
                            }
                            if let Some(ch) = char::from_u32(value as u32) {
                                output.push(ch);
                            }
                            skip_chars = unicode_skip;
                        }
                        "fonttbl" | "stylesheet" | "info" | "colortbl" | "header" | "footer"
                        | "pict" | "object" | "listtable" | "listoverridetable" | "rsidtbl"
                        | "generator" | "xmlnstbl" => {
                            if let Some(last) = ignore_stack.last_mut() {
                                *last = true;
                            }
                        }
                        _ => {}
                    }
                } else {
                    index += 1;
                }
            }
            '\r' | '\n' => {
                index += 1;
            }
            _ => {
                if skip_chars > 0 {
                    skip_chars -= 1;
                } else if !ignoring {
                    output.push(c);
                }
                index += 1;
            }
        }
    }
    output
}

/// Plain text -> minimal RTF for the C# `ToRtf` shape.
fn to_rtf(value: &str) -> String {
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

fn starts_with_rtf_header(lines: &[String]) -> bool {
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        return trimmed.starts_with("{\\rtf");
    }
    false
}

fn join_lines_trimmed(lines: &[String]) -> String {
    lines.iter().map(|line| line.trim_end()).collect::<Vec<_>>().join(NEWLINE)
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle83;

impl SubtitleFormat for UnknownSubtitle83 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 83"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty()
            || !file_name.to_ascii_lowercase().ends_with(".rtf")
        {
            return false;
        }
        lines.iter().any(|line| is_mine_line_83(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if !starts_with_rtf_header(lines) {
            return Ok(());
        }
        let rtf = join_lines_trimmed(lines);
        if !rtf.starts_with("{\\rtf") {
            return Ok(());
        }
        let decoded = from_rtf(&rtf);
        let lines = split_lines(&decoded);

        let mut error_count = 0usize;
        let mut current: Option<Paragraph> = None;

        for line in lines {
            if is_mine_line_83(&line) {
                if let Some(p) = current.take() {
                    subtitle.paragraphs.push(p);
                }
                let paren = line.find(')').unwrap_or(0);
                let duree = line.find("Durée").unwrap_or(0);
                if duree <= paren {
                    error_count += 1;
                    continue;
                }
                let between = line[paren + 1..duree].trim();
                let times: Vec<&str> = split_ws(between).collect();
                if times.len() >= 2 {
                    match (
                        decode_83_colon_clock(times[0]),
                        decode_83_colon_clock(times[1]),
                    ) {
                        (Some(start), Some(end)) => {
                            current = Some(Paragraph::new(0, String::new(), start, end));
                        }
                        _ => {
                            error_count += 1;
                        }
                    }
                } else {
                    error_count += 1;
                }
            } else if let Some(p) = current.as_mut() {
                if !line.is_empty() && p.text.len() < 1000 {
                    if p.text.is_empty() {
                        p.text = line.to_string();
                    } else {
                        p.text.push(NEWLINE);
                        p.text.push_str(line);
                    }
                } else {
                    error_count += 1;
                    if error_count > 50 {
                        return Ok(());
                    }
                }
            } else {
                error_count += 1;
                if error_count > 50 {
                    return Ok(());
                }
            }
        }
        if let Some(p) = current {
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        let mut index = 1i32;
        for p in &subtitle.paragraphs {
            let dur_ms = (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).max(0.0);
            let frames = ms_to_frames(dur_ms);
            let lis = ((frames as f64) / 2.0).round() as i64;
            let (_h, _m, dur_s, dur_ms_part) = tc_parts(&TimeCode::new(dur_ms));
            let dur_frames = ms_to_frames(dur_ms_part as f64);
            out.push_str(&format!(
                "{index}) {} {} Durée {dur_s:02}:{dur_frames:02} Lis : {lis} Nbc : {}\n{}\n",
                encode_colon_ff(&p.start_time),
                encode_colon_ff(&p.end_time),
                p.text.chars().count(),
                p.text
            ));
            index += 1;
        }
        Ok(to_rtf(&out))
    }
}

// ---------------------------------------------------------------------------
// Unknown 84
// ---------------------------------------------------------------------------
//! Unknown 84 (`.txt`).
//!
//! Line shape: `<hh:mm:ss:ff><hh:mm:ss:ff>` (exactly 26 characters). Text
//! precedes its time codes; the loader flushes accumulated text only when a
//! time-code line is seen, so text after the final cue is dropped - matching
//! C#. C# reference: `UnknownSubtitle84.cs`.

fn is_mine_line_84(s: &str) -> bool {
    s.len() == 26
        && s.as_bytes()[0] == b'<'
        && match_hhmmss_colon_ff(&s.as_bytes()[1..], &mut 0)
        && s.as_bytes()[12] == b'>'
        && s.as_bytes()[13] == b'<'
        && match_hhmmss_colon_ff(&s.as_bytes()[14..], &mut 0)
        && s.as_bytes()[25] == b'>'
}

fn match_hhmmss_colon_ff(bytes: &[u8], i: &mut usize) -> bool {
    if !two_digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if !two_digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if !two_digits(bytes, i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    two_digits(bytes, i)
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle84;

impl SubtitleFormat for UnknownSubtitle84 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 84"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_84(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut sb = String::new();

        for line in lines {
            let s = line.trim();
            if s.len() == 26 && is_mine_line_84(s) {
                let start = &s[1..12];
                let end = &s[14..25];
                let start_parts: Vec<&str> = start.split(':').collect();
                let end_parts: Vec<&str> = end.split(':').collect();
                if start_parts.len() == 4 && end_parts.len() == 4 {
                    if let (Some(st), Some(en)) =
                        (decode_four_parts(&start_parts), decode_four_parts(&end_parts))
                    {
                        subtitle.paragraphs.push(Paragraph::new(
                            0,
                            sb.trim().to_string(),
                            st,
                            en,
                        ));
                    }
                }
                sb.clear();
            } else {
                if !sb.is_empty() {
                    sb.push_str(NEWLINE);
                }
                sb.push_str(s);
                if sb.len() > 1000 {
                    return Ok(());
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            out.push_str(&visible_text(&p.text));
            out.push_str(NEWLINE);
            out.push_str("<");
            out.push_str(&encode_colon_ff(&p.start_time));
            out.push_str("><");
            out.push_str(&encode_colon_ff(&p.end_time));
            out.push_str(">");
            out.push_str(NEWLINE);
            out.push_str(NEWLINE);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Unknown 85
// ---------------------------------------------------------------------------
//! Unknown 85 (`.txt`).
//!
//! Header `ISUBTITLES MASTER`, footer `[END]`. Cue: a number line, then
//! `hh:mm:ss text` where `\N` is a line break. End times are synthesized from
//! reading speed. C# reference: `UnknownSubtitle85.cs`.

fn starts_with_hhmmss_space(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 9 {
        return false;
    }
    if !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() {
        return false;
    }
    if bytes[2] != b':' || !bytes[3].is_ascii_digit() || !bytes[4].is_ascii_digit() {
        return false;
    }
    if bytes[5] != b':' || !bytes[6].is_ascii_digit() || !bytes[7].is_ascii_digit() {
        return false;
    }
    bytes[8] == b' '
}

fn starts_with_hhmmss_hhmmss_space(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 19 {
        return false;
    }
    if !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() {
        return false;
    }
    if bytes[2] != b':' || !bytes[3].is_ascii_digit() || !bytes[4].is_ascii_digit() {
        return false;
    }
    if bytes[5] != b':' || !bytes[6].is_ascii_digit() || !bytes[7].is_ascii_digit() {
        return false;
    }
    if bytes[8] != b' ' {
        return false;
    }
    if !bytes[9].is_ascii_digit() || !bytes[10].is_ascii_digit() {
        return false;
    }
    if bytes[11] != b':' || !bytes[12].is_ascii_digit() || !bytes[13].is_ascii_digit() {
        return false;
    }
    if bytes[14] != b':' || !bytes[15].is_ascii_digit() || !bytes[16].is_ascii_digit() {
        return false;
    }
    bytes[17] == b' '
}

fn is_mine_line_85(s: &str) -> bool {
    starts_with_hhmmss_space(s) && !starts_with_hhmmss_hhmmss_space(s)
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle85;

impl SubtitleFormat for UnknownSubtitle85 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 85"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_85(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Expecting {
            Number,
            TimeAndText,
        }
        let mut expecting = Expecting::Number;
        let mut error_count: i64 = 0;
        subtitle.paragraphs.clear();

        for line in lines {
            match expecting {
                Expecting::Number => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if trimmed.parse::<i64>().is_ok() {
                            expecting = Expecting::TimeAndText;
                        } else if trimmed == "ISUBTITLES MASTER" || trimmed == "[END]" {
                            // header / footer written by ToText
                        } else {
                            error_count += 1;
                        }
                    }
                }
                Expecting::TimeAndText => {
                    let trimmed = line.trim();
                    if starts_with_hhmmss_space(trimmed) && !starts_with_hhmmss_hhmmss_space(trimmed) {
                        let text = trimmed[9..].trim().replace("\\N", NEWLINE);
                        match decoded_hhmmss(&trimmed[..9]) {
                            Some(start) => {
                                subtitle.paragraphs.push(Paragraph::new(
                                    0,
                                    text,
                                    start,
                                    TimeCode::new(0.0),
                                ));
                                expecting = Expecting::Number;
                            }
                            None => {
                                error_count += 10;
                            }
                        }
                    } else if trimmed.is_empty() || trimmed.chars().all(|c| c.is_whitespace()) {
                        expecting = Expecting::Number;
                    } else {
                        error_count += 1;
                    }
                }
            }
        }

        for i in 0..subtitle.paragraphs.len() {
            let start = subtitle.paragraphs[i].start_time.total_milliseconds();
            let text = &subtitle.paragraphs[i].text;
            let mut end = start + optimal_display_milliseconds(text, OPTIMAL_CPS);
            if let Some(next) = subtitle.paragraphs.get(i + 1) {
                let next_start = next.start_time.total_milliseconds();
                if next_start < end {
                    end = next_start - MIN_MS_BETWEEN_LINES;
                    if end - start < 0.0 {
                        error_count += 1;
                    }
                } else if next_start - start < MAX_DISPLAY_MS {
                    end = next_start;
                }
            }
            subtitle.paragraphs[i].end_time = TimeCode::new(end);
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("ISUBTITLES MASTER");
        out.push_str(NEWLINE);
        out.push_str(NEWLINE);
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            out.push_str(&format!("{}\n", i + 1));
            let mut ts = p.start_time.total_milliseconds();
            let ms_part = ts.trunc() as i64 % 1_000;
            if ms_part >= 500 {
                ts += 1_000.0;
            }
            let tc = TimeCode::new(ts);
            let (h, m, s, _ms) = tc_parts(&tc);
            let sign = if ts < 0.0 { "-" } else { "" };
            out.push_str(&format!(
                "{sign}{h:02}:{m:00}:{s:00} {}\n",
                strip_html_tags(&p.text).replace(NEWLINE, "\\N")
            ));
            out.push_str(NEWLINE);
        }
        out.push_str("[END]");
        out.push_str(NEWLINE);
        Ok(out)
    }
}

fn decoded_hhmmss(s: &str) -> Option<TimeCode> {
    // s is exactly "hh:mm:ss"
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let s: i64 = parts[2].parse().ok()?;
    Some(TimeCode::new(h as f64 * 3_600_000.0 + m as f64 * 60_000.0 + s as f64 * 1_000.0))
}

// ---------------------------------------------------------------------------
// Unknown 86
// ---------------------------------------------------------------------------
//! Unknown 86 (`.txt`).
//!
//! Line shape: `[hh.mm.ss] text` where `|` is a line break. End times are
//! synthesized from reading speed and then clamped against neighbouring cues.
//! C# reference: `UnknownSubtitle86.cs`.

fn is_mine_line_86(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 11 || bytes[0] != b'[' {
        return false;
    }
    if !bytes[1].is_ascii_digit() || !bytes[2].is_ascii_digit() {
        return false;
    }
    if bytes[3] != b'.' || !bytes[4].is_ascii_digit() || !bytes[5].is_ascii_digit() {
        return false;
    }
    if bytes[6] != b'.' || !bytes[7].is_ascii_digit() || !bytes[8].is_ascii_digit() {
        return false;
    }
    bytes[9] == b']' && bytes[10] == b' '
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle86;

impl SubtitleFormat for UnknownSubtitle86 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 86"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_86(line.trim_start()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut error_count = 0usize;

        for line in lines {
            let mut success = false;
            let s = line.trim_start();
            if s.starts_with('[') && is_mine_line_86(s) {
                if let (Some(h), Some(m), Some(se)) = (
                    s[1..3].parse::<i64>().ok(),
                    s[4..6].parse::<i64>().ok(),
                    s[7..9].parse::<i64>().ok(),
                ) {
                    // s[1..9] is "hh.mm.ss"
                    let text = s[10..].trim_start().replace('|', NEWLINE);
                    let start = TimeCode::new(h as f64 * 3_600_000.0 + m as f64 * 60_000.0 + se as f64 * 1_000.0);
                    let duration = optimal_display_milliseconds(&text, OPTIMAL_CPS);
                    let end = TimeCode::new(start.total_milliseconds() + duration);
                    subtitle.paragraphs.push(Paragraph::new(0, text, start, end));
                    success = true;
                }
            }
            if !success {
                error_count += 1;
            }
        }

        for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
            if let Some(next) = subtitle.paragraphs.get(index + 1) {
                if next.start_time.total_milliseconds() <= p.end_time.total_milliseconds() {
                    p.end_time = TimeCode::new(
                        next.start_time.total_milliseconds() - MIN_MS_BETWEEN_LINES,
                    );
                }
            }
            if p.end_time.total_milliseconds() - p.start_time.total_milliseconds()
                > MAX_DISPLAY_MS
            {
                p.end_time = TimeCode::new(
                    p.start_time.total_milliseconds() + MAX_DISPLAY_MS,
                );
            }
            p.number = (index + 1) as i32;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            let (h, m, s, _ms) = tc_parts(&p.start_time);
            let text = strip_html_tags(&p.text).replace(NEWLINE, " ");
            out.push_str(&format!(
                "[{h:00}.{m:00}.{s:00}] {text}\n"
            ));
        }
        Ok(out.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 87
// ---------------------------------------------------------------------------
//! Unknown 87 (`.txt`).
//!
//! State-machine reader: number line, `h:m:s:ms0 – h:m:s:ms0` time-code line
//! (the final digit is tenths of a millisecond), then text lines. Detection
//! performs a full load, matching the C# `IsMine`. Negative fields fail to
//! parse in the reference itself, so they are undetectable here too. C#
//! reference: `UnknownSubtitle87.cs`.

#[derive(Clone, Copy, PartialEq)]
enum Expect87 {
    Number,
    TimeCodes,
    Text,
}

fn is_mine_line_87(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if i + 4 > bytes.len() {
        return false;
    }
    if !bytes[i].is_ascii_digit()
        || !bytes[i + 1].is_ascii_digit()
        || !bytes[i + 2].is_ascii_digit()
        || !bytes[i + 3].is_ascii_digit()
    {
        return false;
    }
    i += 4;
    let sep_ok = i + 3 <= bytes.len()
        && ((bytes[i] == b' ' && bytes[i + 1] == b'–' && bytes[i + 2] == b' ')
            || (bytes[i] == b' ' && bytes[i + 1] == b'-' && bytes[i + 2] == b' '));
    if !sep_ok {
        return false;
    }
    i += 3;
    // second time code
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    if i + 4 > bytes.len() {
        return false;
    }
    if !bytes[i].is_ascii_digit()
        || !bytes[i + 1].is_ascii_digit()
        || !bytes[i + 2].is_ascii_digit()
        || !bytes[i + 3].is_ascii_digit()
    {
        return false;
    }
    i == bytes.len()
}

fn try_read_87_times(line: &str) -> Option<(TimeCode, TimeCode)> {
    let m = is_mine_line_87_match(line)?;
    let start = decode_87_field(&m.0)?;
    let end = decode_87_field(&m.1)?;
    Some((start, end))
}

// Returns the matched start and end substrings (before the en-dash separator).
fn is_mine_line_87_match(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    let start_start = i;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    let ms_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i - ms_start != 4 {
        return None;
    }
    let sep = i;
    // separator " – " or " - "
    if !(i + 3 <= bytes.len()
        && ((bytes[i] == b' ' && bytes[i + 1] == b'–' && bytes[i + 2] == b' ')
            || (bytes[i] == b' ' && bytes[i + 1] == b'-' && bytes[i + 2] == b' ')))
    {
        return None;
    }
    i += 3;
    let end_start = i;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    let end_ms_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i != bytes.len() || i - end_ms_start != 4 {
        return None;
    }
    Some((&line[start_start..sep], &line[end_start..sep + 3]))
}

fn decode_87_field(field: &str) -> Option<TimeCode> {
    let cleaned = field.replace('–', ":").replace('-', ":").replace(' ', "");
    let parts: Vec<&str> = cleaned.split(|c| c == ':' || c == ',').collect();
    if parts.len() < 8 {
        return None;
    }
    let mut parse = |p: &str| -> Option<i64> { p.parse().ok() };
    let sh = parse(parts[0])?;
    let sm = parse(parts[1])?;
    let ss = parse(parts[2])?;
    let sms: i64 = parse(parts[3])? / 10;
    let eh = parse(parts[4])?;
    let em = parse(parts[5])?;
    let es = parse(parts[6])?;
    let ems: i64 = parse(parts[7])? / 10;
    let mut start = sh * 3_600_000 + sm * 60_000 + ss * 1_000 + sms;
    let mut end = eh * 3_600_000 + em * 60_000 + es * 1_000 + ems;
    // The reference normalises '-' to ':' before splitting, so a leading '-'
    // can never survive here; the negation branch is dead code in C# too. Keep
    // the shape for documentation only: negative fields are not supported.
    let _ = (sh, eh);
    if start < 0 {
        start = -start;
    }
    if end < 0 {
        end = -end;
    }
    Some((TimeCode::new(start as f64), TimeCode::new(end as f64)))
}

fn is_text_87(text: &str) -> bool {
    !text.trim().is_empty()
        && !is_integer(text.trim_end_matches('.'))
        && !is_mine_line_87(text)
}

fn remove_bad_chars(line: &str) -> String {
    line.replace('\0', " ")
}

fn load_87(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraph = Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0));
    let mut last_paragraph: Option<Paragraph> = None;
    let mut expecting = Expect87::Number;
    let mut error_count = 0usize;
    let mut out: Vec<Paragraph> = Vec::new();

    for i in 0..lines.len() {
        let mut line = lines[i].trim_end();
        line = line.trim_matches('\u{007f}');
        let next = lines.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        let next_next = lines.get(i + 2).map(|s| s.as_str()).unwrap_or("");

        // A new line is missing between two paragraphs (buggy srt file).
        if expecting == Expect87::Text
            && i + 1 < lines.len()
            && !paragraph.text.is_empty()
            && is_integer(line.trim_end_matches('.'))
            && is_mine_line_87(lines[i + 1])
        {
            read_line_87(
                &mut out,
                &mut paragraph,
                &mut last_paragraph,
                &mut expecting,
                &mut error_count,
                "",
                "",
                "",
            );
        }
        if expecting == Expect87::Number && is_mine_line_87(line) {
            expecting = Expect87::TimeCodes;
        }
        read_line_87(
            &mut out,
            &mut paragraph,
            &mut last_paragraph,
            &mut expecting,
            &mut error_count,
            line,
            next,
            next_next,
        );
    }
    if paragraph.end_time.total_milliseconds() > paragraph.start_time.total_milliseconds() {
        out.push(paragraph);
    }
    (out, error_count)
}

fn read_line_87(
    out: &mut Vec<Paragraph>,
    paragraph: &mut Paragraph,
    last_paragraph: &mut Option<Paragraph>,
    expecting: &mut Expect87,
    error_count: &mut usize,
    line: &str,
    next: &str,
    next_next: &str,
) {
    match *expecting {
        Expect87::Number => {
            if let Ok(number) = line.trim_end_matches('.').parse::<i32>() {
                paragraph.number = number;
                *expecting = Expect87::TimeCodes;
            } else if !line.is_empty() && !line.chars().all(|c| c.is_whitespace()) {
                let append_to_last = last_paragraph.as_ref().is_some_and(|lp| {
                    !next_next.is_empty() && (lp.number + 1).to_string() == next_next
                });
                if append_to_last {
                    if let Some(lp) = last_paragraph.as_mut() {
                        if lp.text.is_empty() {
                            lp.text = line.trim().to_string();
                        } else {
                            lp.text.push_str(NEWLINE);
                            lp.text.push_str(line.trim());
                        }
                    }
                } else {
                    *error_count += 1;
                }
            }
        }
        Expect87::TimeCodes => {
            if let Some((start, end)) = try_read_87_times(line) {
                paragraph.start_time = start;
                paragraph.end_time = end;
                paragraph.text = String::new();
                // Compute the rest of the line after the full time-code match.
                if let Some(rest) = rest_after_87_times(line) {
                    let rest = rest.trim();
                    if rest.starts_with("0 ") {
                        let rest = &rest[2..];
                        if !rest.is_empty() && rest != "0" && rest != ":" {
                            paragraph.text = rest.to_string();
                        }
                    } else if !rest.is_empty() && rest != "0" && rest != ":" {
                        paragraph.text = rest.to_string();
                    }
                }
                *expecting = Expect87::Text;
            } else if !line.is_empty() && !line.chars().all(|c| c.is_whitespace()) {
                *error_count += 1;
                *expecting = Expect87::Number;
            }
        }
        Expect87::Text => {
            if !line.is_empty() && !line.chars().all(|c| c.is_whitespace()) || is_text_87(next) {
                if !paragraph.text.is_empty() {
                    paragraph.text.push_str(NEWLINE);
                }
                let cleaned = remove_bad_chars(line).trim_end().to_string();
                let cleaned = cleaned.replace(&format!("{NEWLINE}{NEWLINE}"), NEWLINE);
                paragraph.text.push_str(&cleaned);
            } else if line.is_empty() && paragraph.text.is_empty() {
                paragraph.text = String::new();
                if !next.is_empty()
                    && (is_integer(next.trim_end_matches('.')) || is_mine_line_87(next))
                {
                    out.push(paragraph.clone());
                    *last_paragraph = Some(paragraph.clone());
                    *paragraph = Paragraph::new(
                        0,
                        String::new(),
                        TimeCode::new(0.0),
                        TimeCode::new(0.0),
                    );
                    *expecting = Expect87::Number;
                }
            } else {
                out.push(paragraph.clone());
                *last_paragraph = Some(paragraph.clone());
                *paragraph = Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                );
                *expecting = Expect87::Number;
            }
        }
    }
}

/// The text of an Unknown 87 line after the complete time-code match.
fn rest_after_87_times(line: &str) -> Option<&str> {
    let (_, _end) = is_mine_line_87_match(line)?;
    // Find the separator position: scan like the matcher.
    let bytes = line.as_bytes();
    let mut i = 0;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i += 1; // ':'
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i += 1; // ':'
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i += 1; // ':'
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    i += 4; // ms
    i += 3; // separator " X "
    Some(&line[i..])
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle87;

impl SubtitleFormat for UnknownSubtitle87 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 87"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, error_count) = load_87(lines);
        paragraphs.len() > error_count
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _error_count) = load_87(lines);
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            out.push_str(&format!("{}.\r\n", p.number));
            out.push_str(&format!(
                "{}\u{2013} {}\r\n{}\r\n\r\n",
                encode_87(&p.start_time),
                encode_87(&p.end_time),
                p.text
            ));
        }
        Ok(out.trim().to_string() + NEWLINE)
    }
}

/// `hh:mm:ss:mmm0` (milliseconds followed by a `0`) - Unknown 87's writer.
fn encode_87(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, ms) = tc_parts(tc);
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}:{ms:02}0",
        hours = hours.abs(),
        minutes = minutes.abs(),
        seconds = seconds.abs(),
        ms = ms.abs()
    )
}

// ---------------------------------------------------------------------------
// Unknown 88
// ---------------------------------------------------------------------------
//! Unknown 88 (`.txt`).
//!
//! Speaker line (`Letters:`), then a time code (`m:ss` or `h:mm:ss`), then the
//! cue text. End times are synthesized and clamped against neighbours. C#
//! reference: `UnknownSubtitle88.cs`.

fn is_speaker_line(s: &str) -> bool {
    let s = s.trim();
    if !s.ends_with(':') || s.is_empty() {
        return false;
    }
    let name = &s[..s.len() - 1];
    !name.is_empty() && name.chars().all(|c| c.is_alphabetic())
}

fn is_mine_line_88_time(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return false;
    }
    // \d{1,3}:\d\d  or  \d{1,3}:\d\d:\d\d  (anchored, whole trimmed line)
    let mut i = 0;
    let mut n = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        n += 1;
        i += 1;
    }
    if n < 1 || n > 3 || i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i + 2 > bytes.len() || !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
        return false;
    }
    i += 2;
    if i == bytes.len() {
        return true;
    }
    if bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i + 2 > bytes.len() || !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
        return false;
    }
    i == bytes.len()
}

fn is_mine_line_88(s: &str) -> bool {
    let s = s.trim();
    is_speaker_line(s) || is_mine_line_88_time(s)
}

fn decode_88_time(s: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() == 2 {
        let m: i64 = parts[0].parse().ok()?;
        let sec: i64 = parts[1].parse().ok()?;
        return Some(TimeCode::new(m as f64 * 60_000.0 + sec as f64 * 1_000.0));
    }
    if parts.len() == 3 {
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let sec: i64 = parts[2].parse().ok()?;
        return Some(TimeCode::new(h as f64 * 3_600_000.0 + m as f64 * 60_000.0 + sec as f64 * 1_000.0));
    }
    None
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle88;

impl SubtitleFormat for UnknownSubtitle88 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 88"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_88(line))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut error_count = 0usize;
        let mut speaker = String::new();
        let mut is_new = true;
        subtitle.paragraphs.clear();

        for line in lines {
            let s = line.trim_end();
            if s.ends_with(':') && is_speaker_line(s) {
                speaker = s.trim_end_matches(':').to_string();
            } else if is_mine_line_88_time(s) {
                if let Some(start) = decode_88_time(s) {
                    let mut p = Paragraph::new(0, String::new(), start, TimeCode::new(0.0));
                    p.actor = speaker.clone();
                    subtitle.paragraphs.push(p);
                    if speaker.is_empty()
                        || speaker.chars().filter(|c| c.is_ascii_digit()).count() == speaker.len()
                    {
                        error_count += 1;
                    }
                }
                speaker = String::new();
                is_new = true;
            } else if s.chars().all(|c| c.is_whitespace()) {
                is_new = false;
            } else if let Some(last) = subtitle.paragraphs.last_mut() {
                if is_new {
                    if last.text.is_empty() {
                        last.text = s.to_string();
                    } else {
                        last.text.push_str(NEWLINE);
                        last.text.push_str(s);
                    }
                    if last.text.len() > 800 {
                        error_count += 1;
                        return Ok(());
                    }
                }
            }
        }
        for p in subtitle.paragraphs.iter_mut() {
            p.text = auto_break_line_placeholder(&p.text);
        }
        recalculate_display_times(subtitle);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            let speaker = if p.actor.is_empty() {
                "UNKNOWN"
            } else {
                p.actor.trim_end().to_ascii_uppercase().as_str()
            };
            out.push_str(speaker);
            out.push_str(":\n");
            let (h, m, s, _ms) = tc_parts(&p.start_time);
            out.push_str(&format!("{}:{:02}\n", h * 60 + m, s));
            out.push_str(&strip_html_tags(&p.text));
            out.push_str(NEWLINE);
            out.push_str(NEWLINE);
        }
        Ok(out)
    }
}

fn auto_break_line_placeholder(text: &str) -> String {
    // C# `Utilities.AutoBreakLine` is not ported; keep the text intact so
    // nothing is dropped. Documented divergence.
    text.to_string()
}

fn recalculate_display_times(subtitle: &mut Subtitle) {
    // Mirrors C# `RecalculateDisplayTimes(max_cps, None, optimal_cps)` using
    // the default limits: optimal display from reading speed, then neighbour
    // clamping identical to Unknown 86.
    for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
        let duration = optimal_display_milliseconds(&p.text, OPTIMAL_CPS);
        p.end_time = TimeCode::new(p.start_time.total_milliseconds() + duration);
    }
    for (index, p) in subtitle.paragraphs.iter_mut().enumerate() {
        if let Some(next) = subtitle.paragraphs.get(index + 1) {
            if next.start_time.total_milliseconds() <= p.end_time.total_milliseconds() {
                p.end_time = TimeCode::new(
                    next.start_time.total_milliseconds() - MIN_MS_BETWEEN_LINES,
                );
            }
        }
        if p.end_time.total_milliseconds() - p.start_time.total_milliseconds() > MAX_DISPLAY_MS {
            p.end_time = TimeCode::new(
                p.start_time.total_milliseconds() + MAX_DISPLAY_MS,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Unknown 89
// ---------------------------------------------------------------------------
//! Unknown 89 (`.txt`).
//!
//! Line shape: `m:ss Actor` or `h:mm:ss Actor`, then the cue text on the
//! following line(s). End times are synthesised and clamped. C# reference:
//! `UnknownSubtitle89.cs`.

fn is_mine_line_89_time1(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 5 {
        return false;
    }
    let mut i = 0;
    let mut n = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        n += 1;
        i += 1;
    }
    if n < 1 || n > 2 || i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i + 2 > bytes.len() || !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
        return false;
    }
    i += 2;
    i == bytes.len() || bytes[i] == b' '
}

fn is_mine_line_89_time2(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 8 {
        return false;
    }
    let mut i = 0;
    let mut n = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        n += 1;
        i += 1;
    }
    if n < 1 || n > 2 || i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i + 2 > bytes.len() || !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
        return false;
    }
    i += 2;
    if i >= bytes.len() || bytes[i] != b':' {
        return false;
    }
    i += 1;
    if i + 2 > bytes.len() || !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
        return false;
    }
    i += 2;
    i == bytes.len() || bytes[i] == b' '
}

fn is_mine_line_89(s: &str) -> bool {
    is_mine_line_89_time1(s) || is_mine_line_89_time2(s)
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle89;

impl SubtitleFormat for UnknownSubtitle89 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 89"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_89(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut error_count = 0usize;
        let mut current: Option<Paragraph> = None;
        let mut sb = String::new();
        let mut match1 = None;
        let mut match2 = None;

        for line in lines {
            let s = line.trim();
            let contains_colon = s.contains(':');
            if contains_colon {
                match1 = if is_mine_line_89_time1(s) {
                    Some(s)
                } else {
                    None
                };
                match2 = if is_mine_line_89_time2(s) {
                    Some(s)
                } else {
                    None
                };
            }
            if contains_colon && (match1.is_some() || match2.is_some()) {
                let m = match1.as_ref().or(match2.as_ref()).unwrap();
                if let Some(p) = current.take() {
                    if !sb.is_empty() {
                        let mut p = p;
                        p.text = sb.trim().to_string();
                        if p.text.is_empty() {
                            error_count += 1;
                            if error_count > 200 && subtitle.paragraphs.is_empty() {
                                return Ok(());
                            }
                        }
                        subtitle.paragraphs.push(p);
                    }
                }
                let m = m.trim();
                let actor_start = m.len();
                let actor = s[actor_start..].trim();
                let time_code = &m[..m.trim_end().len()];
                let start = decode_89_time(time_code);
                let mut p = Paragraph::new(
                    0,
                    String::new(),
                    start.unwrap_or(TimeCode::new(0.0)),
                    TimeCode::new(0.0),
                );
                p.actor = actor.to_string();
                current = Some(p);
                sb.clear();
                if actor.split_whitespace().count() > 3 {
                    error_count += 1;
                    if error_count > 200 && subtitle.paragraphs.is_empty() {
                        return Ok(());
                    }
                }
            } else if current.is_some() {
                sb.push_str(s);
                sb.push_str(NEWLINE);
            }
        }

        if let Some(mut p) = current.take() {
            if !sb.is_empty() {
                p.text = sb.trim().to_string();
                subtitle.paragraphs.push(p);
            }
        }
        recalculate_display_times(subtitle);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            out.push_str(&encode_89_time(&p.start_time));
            out.push_str(' ');
            out.push_str(if p.actor.is_empty() { "Speaker" } else { &p.actor });
            out.push_str(NEWLINE);
            out.push_str(&p.text);
            out.push_str(NEWLINE);
            out.push_str(NEWLINE);
        }
        Ok(out)
    }
}

fn decode_89_time(s: &str) -> TimeCode {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() == 2 {
        let m: i64 = parts[0].parse().unwrap_or(0);
        let sec: i64 = parts[1].parse().unwrap_or(0);
        return TimeCode::new(m as f64 * 60_000.0 + sec as f64 * 1_000.0);
    }
    if parts.len() == 3 {
        let h: i64 = parts[0].parse().unwrap_or(0);
        let m: i64 = parts[1].parse().unwrap_or(0);
        let sec: i64 = parts[2].parse().unwrap_or(0);
        return TimeCode::new(h as f64 * 3_600_000.0 + m as f64 * 60_000.0 + sec as f64 * 1_000.0);
    }
    TimeCode::new(0.0)
}

// ---------------------------------------------------------------------------
// Unknown 90
// ---------------------------------------------------------------------------
//! Unknown 90 (`.ctm`).
//!
//! Line shape: `data_000001 1 0.13 0.63 text` (start and duration in seconds).
//! Newlines are written as `<br>`. C# reference: `UnknownSubtitle90.cs`.

fn is_mine_line_90(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 14 || !s.starts_with("data_") {
        return false;
    }
    let mut i = 5;
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b' ' {
        return false;
    }
    i += 1;
    if i >= bytes.len() || !bytes[i].is_ascii_digit() {
        return false;
    }
    i += 1;
    if i >= bytes.len() || bytes[i] != b' ' {
        return false;
    }
    i += 1;
    // digits.digits
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b'.' {
        return false;
    }
    i += 1;
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b' ' {
        return false;
    }
    i += 1;
    if !digits(bytes, &mut i) {
        return false;
    }
    if i >= bytes.len() || bytes[i] != b'.' {
        return false;
    }
    i += 1;
    if !digits(bytes, &mut i) {
        return false;
    }
    i < bytes.len() && bytes[i] == b' '
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle90;

impl SubtitleFormat for UnknownSubtitle90 {
    fn extension(&self) -> &str {
        "ctm"
    }

    fn name(&self) -> &str {
        "Unknown 90"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_mine_line_90(line.trim()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut error_count = 0usize;
        subtitle.paragraphs.clear();

        for line in lines {
            let s = line.trim();
            if !is_mine_line_90(&s) {
                error_count += 2;
                continue;
            }
            // Find the end of the matched prefix: "data_N N d.d d.d "
            let bytes = s.as_bytes();
            let mut i = 5;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i += 1; // space
            i += 1; // sequence digit
            i += 1; // space
            // skip start seconds
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i += 1; // '.'
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i += 1; // space
            // skip duration seconds
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i += 1; // '.'
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i += 1; // trailing space
            let text = s[i..].trim().replace("<br>", NEWLINE).replace("</br>", NEWLINE);
            let prefix = &s[..i.saturating_sub(1)];
            let arr: Vec<&str> = prefix.split(' ').collect();
            if arr.len() >= 4 {
                match (decode_90_time(arr[2]), decode_90_time(arr[3])) {
                    (Some(start), Some(dur)) => {
                        let end = TimeCode::new(
                            start.total_milliseconds() + dur.total_milliseconds(),
                        );
                        subtitle.paragraphs.push(Paragraph::new(0, text, start, end));
                    }
                    _ => {
                        error_count += 1;
                    }
                }
                if !text.is_empty()
                    && text.as_bytes()[0].is_ascii_digit()
                {
                    error_count += 1;
                }
            } else {
                error_count += 1;
            }
        }
        for p in subtitle.paragraphs.iter_mut() {
            p.text = auto_break_line_placeholder(&p.text);
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for p in &subtitle.paragraphs {
            let start = p.start_time.total_seconds();
            let dur = (p.end_time.total_milliseconds() - p.start_time.total_milliseconds())
                .max(0.0)
                / 1_000.0;
            let text = strip_html_tags(&p.text).replace(NEWLINE, "<br>").replace("</br>", NEWLINE);
            out.push_str(&format!(
                "data_000001 1 {start:.2} {dur:.2} {text}\n"
            ));
        }
        Ok(out)
    }
}

fn decode_90_time(s: &str) -> Option<TimeCode> {
    let seconds: f64 = s.parse().ok()?;
    Some(TimeCode::new(seconds * 1_000.0))
}

// ---------------------------------------------------------------------------
// Unknown 91
// ---------------------------------------------------------------------------
//! Unknown 91 (`.xml`).
//!
//! `<captions><caption time_in="x" time_out="y"><![CDATA[text]]></caption></captions>`.
//! C# reference: `UnknownSubtitle91.cs`.

fn is_mine_91(text: &str) -> bool {
    text.contains("</captions>") && text.contains("<caption ")
}

fn extract_captions(text: &str) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(open) = find_tag_open(text, "caption", index) {
        let tag_end = match find_tag_end(text, open) {
            Some(t) => t,
            None => break,
        };
        let tag = &text[open..=tag_end];
        let time_in = attribute(tag, "time_in").map(|s| s.to_string());
        let time_out = attribute(tag, "time_out").map(|s| s.to_string());
        let content_start = tag_end + 1;
        let close = text[content_start..].find("</caption>").map(|o| content_start + o);
        let close = match close {
            Some(c) => c,
            None => break,
        };
        let inner = &text[content_start..close];
        let text_content = extract_cdata(inner)
            .unwrap_or_else(|| strip_tags(inner))
            .trim()
            .to_string();
        index = close + "</caption>".len();
        match (time_in, time_out) {
            (Some(si), Some(so)) => {
                if let (Some(start), Some(end)) = (decode_91_time(&si), decode_91_time(&so)) {
                    out.push(Paragraph::new(0, text_content, start, end));
                }
            }
            _ => {}
        }
    }
    out
}

fn find_tag_open(text: &str, tag: &str, from: usize) -> Option<usize> {
    let needle = format!("<{tag}");
    let mut index = from;
    while let Some(pos) = text[index..].find(&needle) {
        let abs = index + pos;
        let after = abs + needle.len();
        if after >= text.len()
            || text.as_bytes()[after].is_ascii_whitespace()
            || text.as_bytes()[after] == b'>'
            || text.as_bytes()[after] == b'/'
        {
            return Some(abs);
        }
        index = after;
    }
    None
}

fn extract_cdata(text: &str) -> Option<&str> {
    let needle = "<![CDATA[";
    let start = text.find(needle)?;
    let start = start + needle.len();
    let end = text[start..].find("]]>")?;
    Some(&text[start..start + end])
}

fn strip_tags(text: &str) -> String {
    strip_html_tags(text)
}

fn decode_91_time(s: &str) -> Option<TimeCode> {
    let seconds: f64 = s.parse().ok()?;
    Some(TimeCode::new(seconds * 1_000.0))
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle91;

impl SubtitleFormat for UnknownSubtitle91 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 91"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_91(&lines.join(NEWLINE))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all_text = lines.join(NEWLINE);
        if !all_text.contains("</captions>") || !all_text.contains("<caption ") {
            return Ok(());
        }
        // The reference parses with XmlResolver = null and fails closed on a
        // parse error; our hand parser is lenient and never fails, so a
        // well-shaped marker block is enough.
        subtitle.paragraphs = extract_captions(&all_text);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>");
        out.push_str(NEWLINE);
        out.push_str("<captions>");
        out.push_str(NEWLINE);
        for p in &subtitle.paragraphs {
            out.push_str("<caption time_in=\"");
            out.push_str(&format!("{}", p.start_time.total_seconds()));
            out.push_str("\" time_out=\"");
            out.push_str(&format!("{}", p.end_time.total_seconds()));
            out.push_str("\"><![CDATA[");
            out.push_str(&strip_html_tags(&p.text));
            out.push_str("]]></caption>");
            out.push_str(NEWLINE);
        }
        out.push_str("</captions>");
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Unknown 92
// ---------------------------------------------------------------------------
//! Unknown 92 (`.xml`).
//!
//! `<xml><dia><sub><![CDATA[text]]></sub><st>ms</st><et>ms</et></dia></xml>`.
//! `et` holds the end time in milliseconds. C# reference: `UnknownSubtitle92.cs`.

fn is_mine_92(text: &str) -> bool {
    text.contains("</dia>") && text.contains("</sub>")
}

fn extract_dias(text: &str) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(open) = find_tag_open(text, "dia", index) {
        let tag_end = match find_tag_end(text, open) {
            Some(t) => t,
            None => break,
        };
        let content_start = tag_end + 1;
        let close = text[content_start..].find("</dia>").map(|o| content_start + o);
        let close = match close {
            Some(c) => c,
            None => break,
        };
        let inner = &text[content_start..close];
        let sub = extract_element(inner, "sub");
        let st = extract_element(inner, "st");
        let et = extract_element(inner, "et");
        index = close + "</dia>".len();
        let (Some(start), Some(end)) = (decode_92_time(&st), decode_92_time(&et)) else {
            continue;
        };
        out.push(Paragraph::new(0, sub.trim().to_string(), start, end));
    }
    out
}

fn extract_element(inner: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let Some(start) = inner.find(&open) else {
        return String::new();
    };
    let start = start + open.len();
    let Some(end) = inner[start..].find(&close) else {
        return String::new();
    };
    inner[start..start + end].to_string()
}

fn decode_92_time(s: &str) -> Option<TimeCode> {
    let millis: i64 = s.parse().ok()?;
    Some(TimeCode::new(millis as f64))
}

#[derive(Debug, Default)]
pub struct UnknownSubtitle92;

impl SubtitleFormat for UnknownSubtitle92 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 92"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine_92(&lines.join(NEWLINE))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all_text = lines.join(NEWLINE);
        if !all_text.contains("</dia>") || !all_text.contains("</sub>") {
            return Ok(());
        }
        subtitle.paragraphs = extract_dias(&all_text);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>");
        out.push_str(NEWLINE);
        out.push_str("<xml>");
        out.push_str(NEWLINE);
        for p in &subtitle.paragraphs {
            out.push_str("<dia><sub><![CDATA[");
            out.push_str(&strip_html_tags(&p.text));
            out.push_str("]]></sub>");
            out.push_str("<st>");
            out.push_str(&format!("{}", p.start_time.total_milliseconds() as i64));
            out.push_str("</st>");
            out.push_str("<et>");
            out.push_str(&format!("{}", p.end_time.total_milliseconds() as i64));
            out.push_str("</et></dia>");
            out.push_str(NEWLINE);
        }
        out.push_str("</xml>");
        out.push_str(NEWLINE);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    // ------------------------------------------------------------------
    // Unknown 81
    // ------------------------------------------------------------------
    #[test]
    fn unknown_81_detects_its_own_shape() {
        let f = UnknownSubtitle81;
        assert!(f.is_mine(
            &lines("1:   00:00:01.00  00:00:05.00   04.00  25"),
            "a.txt"
        ));
        assert!(!f.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), "a.txt"));
        assert!(!f.is_mine(&lines("hello world"), "a.txt"));
    }

    #[test]
    fn unknown_81_loads_and_writes() {
        let f = UnknownSubtitle81;
        let source = "1:   00:00:01.00  00:00:05.00   04.00  25\n        Hello #world#\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 5000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello <i>world</i>");

        let written = f.to_text(&subtitle, "TITLE".to_string()).unwrap();
        assert!(written.starts_with("TITLE\nEnigma\nPAL\nSDI Media Group\n"));
        assert!(written.contains("00:00:01.00  00:00:05.00"));
    }

    #[test]
    fn unknown_81_malformed_is_rejected() {
        let f = UnknownSubtitle81;
        let mut subtitle = Subtitle::empty();
        assert!(f
            .load_subtitle(&mut subtitle, &lines("not a cue"), "a.txt")
            .is_err());
    }

    // ------------------------------------------------------------------
    // Unknown 83
    // ------------------------------------------------------------------
    #[test]
    fn unknown_83_detects_rtf_shape() {
        let f = UnknownSubtitle83;
        assert!(f.is_mine(
            &lines("1) 00:00:08:02 00:00:10:10 Durée 02:08 Lis : 28 Nbc : 19"),
            "a.rtf"
        ));
        assert!(!f.is_mine(
            &lines("1) 00:00:08:02 00:00:10:10 Durée 02:08 Lis : 28 Nbc : 19"),
            "a.txt"
        ));
        assert!(!f.is_mine(&lines("hello"), "a.rtf"));
    }

    #[test]
    fn unknown_83_loads_and_writes() {
        let f = UnknownSubtitle83;
        let rtf = "{\\rtf1\\ansi 1) 00:00:08:02 00:00:10:10 Durée 02:08 Lis : 28 Nbc : 19\\par\nHello world\\par\n}";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(rtf), "a.rtf").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 8020.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 10010.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("1) 00:00:08:02 00:00:10:10"));
        assert!(written.contains("Hello world"));
        assert!(written.contains("\\rtf"));
    }

    // ------------------------------------------------------------------
    // Unknown 84
    // ------------------------------------------------------------------
    #[test]
    fn unknown_84_detects_its_own_shape() {
        let f = UnknownSubtitle84;
        assert!(f.is_mine(
            &lines("<12:03:29:03><12:03:35:06>"),
            "a.txt"
        ));
        assert!(!f.is_mine(&lines("<12:03:29:03> <12:03:35:06>"), "a.txt"));
    }

    #[test]
    fn unknown_84_loads_and_writes() {
        let f = UnknownSubtitle84;
        let source = "Var vi bedre end japanerne\n<12:03:29:03><12:03:35:06>\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Var vi bedre end japanerne");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<12:03:29:03><12:03:35:06>"));
    }

    // ------------------------------------------------------------------
    // Unknown 85
    // ------------------------------------------------------------------
    #[test]
    fn unknown_85_detects_its_own_shape() {
        let f = UnknownSubtitle85;
        assert!(f.is_mine(&lines("00:02:03 e simbolizam"), "a.txt"));
        assert!(!f.is_mine(
            &lines("00:02:03 00:02:05 two times"),
            "a.txt"
        ));
    }

    #[test]
    fn unknown_85_loads_and_writes() {
        let f = UnknownSubtitle85;
        let source = "ISUBTITLES MASTER\n\n1\n00:06:31 including members \\N of the forum\n\n[END]\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 631000.0);
        assert_eq!(subtitle.paragraphs[0].text, "including members \n of the forum");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("ISUBTITLES MASTER\n\n1\n00:06:31 "));
        assert!(written.ends_with("[END]\n"));
    }

    // ------------------------------------------------------------------
    // Unknown 86
    // ------------------------------------------------------------------
    #[test]
    fn unknown_86_detects_its_own_shape() {
        let f = UnknownSubtitle86;
        assert!(f.is_mine(&lines("[00.07.50] Hello world"), "a.txt"));
        assert!(!f.is_mine(&lines("00:07.50 Hello"), "a.txt"));
    }

    #[test]
    fn unknown_86_loads_and_writes() {
        let f = UnknownSubtitle86;
        let source = "[00.07.50] Hello|world\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 7500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nworld");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("[00.07.50] Hello world"));
    }

    // ------------------------------------------------------------------
    // Unknown 87
    // ------------------------------------------------------------------
    #[test]
    fn unknown_87_detects_its_own_shape() {
        let f = UnknownSubtitle87;
        assert!(f.is_mine(
            &lines("1.\r\n00:00:01:0000 – 00:00:02:0000\r\nHello\r\n"),
            "a.txt"
        ));
        assert!(!f.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), "a.txt"));
    }

    #[test]
    fn unknown_87_loads_and_writes() {
        let f = UnknownSubtitle87;
        let source = "1.\r\n00:00:01:0000 – 00:00:02:0000\r\nHello\r\n\r\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01:1000"));
    }

    // ------------------------------------------------------------------
    // Unknown 88
    // ------------------------------------------------------------------
    #[test]
    fn unknown_88_detects_its_own_shape() {
        let f = UnknownSubtitle88;
        assert!(f.is_mine(&lines("JOHN:\n1:05\nHello"), "a.txt"));
        assert!(!f.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), "a.txt"));
    }

    #[test]
    fn unknown_88_loads_and_writes() {
        let f = UnknownSubtitle88;
        let source = "JOHN:\n1:05\nHello world\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 65000.0);
        assert_eq!(subtitle.paragraphs[0].actor, "JOHN");
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("JOHN:\n1:05\nHello world"));
    }

    // ------------------------------------------------------------------
    // Unknown 89
    // ------------------------------------------------------------------
    #[test]
    fn unknown_89_detects_its_own_shape() {
        let f = UnknownSubtitle89;
        assert!(f.is_mine(&lines("1:05 JOHN\nHello"), "a.txt"));
        assert!(f.is_mine(&lines("1:05:30 JOHN\nHello"), "a.txt"));
        assert!(!f.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), "a.txt"));
    }

    #[test]
    fn unknown_89_loads_and_writes() {
        let f = UnknownSubtitle89;
        let source = "1:05 JOHN\nHello world\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.txt").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 65000.0);
        assert_eq!(subtitle.paragraphs[0].actor, "JOHN");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("1:05 JOHN"));
        assert!(written.contains("Hello world"));
    }

    // ------------------------------------------------------------------
    // Unknown 90
    // ------------------------------------------------------------------
    #[test]
    fn unknown_90_detects_its_own_shape() {
        let f = UnknownSubtitle90;
        assert!(f.is_mine(&lines("data_000001 1 0.13 0.63 Hello"), "a.ctm"));
        assert!(!f.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), "a.ctm"));
    }

    #[test]
    fn unknown_90_loads_and_writes() {
        let f = UnknownSubtitle90;
        let source = "data_000001 1 0.13 0.63 Hello\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.ctm").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 130.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 760.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("data_000001 1 0.13 0.63 Hello"));
    }

    // ------------------------------------------------------------------
    // Unknown 91
    // ------------------------------------------------------------------
    #[test]
    fn unknown_91_detects_its_own_shape() {
        let f = UnknownSubtitle91;
        assert!(f.is_mine(
            &lines("<captions><caption time_in=\"0.64\" time_out=\"4.74\"><![CDATA[Line 1]]></caption></captions>"),
            "a.xml"
        ));
        assert!(!f.is_mine(&lines("<xml><dia></dia></xml>"), "a.xml"));
    }

    #[test]
    fn unknown_91_loads_and_writes() {
        let f = UnknownSubtitle91;
        let source = "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n<captions>\n<caption time_in=\"0.64\" time_out=\"4.74\" action=\"\"><![CDATA[Line 1]]></caption>\n</captions>\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.xml").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 640.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4740.0);
        assert_eq!(subtitle.paragraphs[0].text, "Line 1");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("time_in=\"0.64\""));
        assert!(written.contains("time_out=\"4.74\""));
        assert!(written.contains("<![CDATA[Line 1]]>"));
    }

    // ------------------------------------------------------------------
    // Unknown 92
    // ------------------------------------------------------------------
    #[test]
    fn unknown_92_detects_its_own_shape() {
        let f = UnknownSubtitle92;
        assert!(f.is_mine(
            &lines("<xml><dia><sub><![CDATA[text]]></sub><st>1000</st><et>2000</et></dia></xml>"),
            "a.xml"
        ));
        assert!(!f.is_mine(&lines("<captions></captions>"), "a.xml"));
    }

    #[test]
    fn unknown_92_loads_and_writes() {
        let f = UnknownSubtitle92;
        let source = "<xml><dia><sub><![CDATA[Hello]]></sub><st>1000</st><et>2000</et></dia></xml>\n";
        let mut subtitle = Subtitle::empty();
        f.load_subtitle(&mut subtitle, &lines(source), "a.xml").unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");

        let written = f.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<st>1000</st>"));
        assert!(written.contains("<et>2000</et>"));
        assert!(written.contains("<![CDATA[Hello]]>"));
    }

    // ------------------------------------------------------------------
    // Shared: hostile input never panics
    // ------------------------------------------------------------------
    #[test]
    fn unknown_u5_hostile_input_never_panics() {
        let inputs = [
            "",
            "\0\0\0",
            "1:   00:00:01.00  00:00:05.00   04.00  25",
            "{\\rtf1\\ansi garbage",
            "<12:03:29:03><12:03:35:06>",
            "00:02:03 not a time",
            "[00.07.50]",
            "1.\r\n00:00:01:0000 – 00:00:02:0000\r\n",
            "JOHN:\n1:05\n",
            "1:05 JOHN\n",
            "data_000001 1 0.13 0.63",
            "<captions><caption time_in=\"x\" time_out=\"y\"></caption></captions>",
            "<xml><dia><sub></sub><st>x</st><et>y</et></dia></xml>",
        ];
        let formats: Vec<Box<dyn SubtitleFormat>> = vec![
            Box::new(UnknownSubtitle81),
            Box::new(UnknownSubtitle83),
            Box::new(UnknownSubtitle84),
            Box::new(UnknownSubtitle85),
            Box::new(UnknownSubtitle86),
            Box::new(UnknownSubtitle87),
            Box::new(UnknownSubtitle88),
            Box::new(UnknownSubtitle89),
            Box::new(UnknownSubtitle90),
            Box::new(UnknownSubtitle91),
            Box::new(UnknownSubtitle92),
        ];
        for source in inputs {
            let lines = lines(source);
            for format in &formats {
                let mut subtitle = Subtitle::empty();
                if format.load_subtitle(&mut subtitle, &lines, "hostile").is_ok() {
                    let _ = format.to_text(&subtitle, "hostile".to_string());
                }
            }
        }
    }
}
