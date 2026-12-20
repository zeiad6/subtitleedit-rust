//! Unknown format family, pack U2: `Unknown 48` … `Unknown 58`.
//!
//! Ported from the C# reference files in
//! `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle48.cs` …
//! `UnknownSubtitle58.cs` (classes `UnknownSubtitle48` … `UnknownSubtitle58`).
//! Every class is registered in the C# `AllSubtitleFormats` list.
//!
//! # Documented differences / limits
//!
//! - The C# writers interpolate `Environment.NewLine`; the Rust writers emit
//!   [`NEWLINE`] (`\n`), which is what `Environment.NewLine` is on the Linux
//!   reference. The one literal `\r\n` inside Unknown 50's cue header is kept
//!   as written.
//! - Frame-based time codes use the C# default frame rate (23.976, i.e.
//!   24000/1001 for the frame arithmetic) because the Rust port has no global
//!   configuration object.
//! - `HtmlUtil.RemoveHtmlTags` is the crate's simplified
//!   [`strip_html_tags`] port; where the C# call passes `alsoSsaTags`, the
//!   crate's [`remove_ssa_tags`] runs first, like the C# code.
//! - `Utilities.AutoBreakLine` (Unknown 50, only for cues with more than two
//!   lines) is approximated with a midpoint space split that keeps every word.
//! - RTF handling (Unknown 55 and 58) is a pragmatic subset of
//!   `RichTextToPlainText.ConvertToText` and `StringExtensions.ToRtf`: `\par`,
//!   `\line`, `\tab`, `\'hh`, `\uN`, `\ucN`, escaped braces/backslashes, the
//!   common special escapes and the common destination groups are understood;
//!   font/style/info tables are skipped. It is not a full RTF engine.
//! - `\d` in the C# regular expressions also matches non-ASCII digits; the
//!   hand-written matchers accept ASCII digits only.
//! - C# `string.Length` counts UTF-16 code units. Lengths that gate parsing
//!   (Unknown 51, 57) are counted in characters here; Unknown 55's `[nn]`
//!   payload length is written from `encode_utf16().count()`, which matches C#.
//! - The C# `TimeCode` property setters reject out-of-range fields; the Rust
//!   [`TimeCode`] stores the total directly, so out-of-range fields carry over
//!   instead of being rejected.
//! - Unknown 52's writer clamps a negative cue duration to zero when it
//!   formats the duration field (the C# `TimeSpan` components would print
//!   negative fields).

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    self, DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999,
    optimal_display_milliseconds, remove_ssa_tags, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn time(hours: i64, minutes: i64, seconds: i64, milliseconds: i64) -> TimeCode {
    TimeCode::new((hours * 3600 + minutes * 60 + seconds) as f64 * 1000.0 + milliseconds as f64)
}

/// `(hours, minutes, seconds, milliseconds)` of a total, like the C# `TimeSpan`
/// component properties. Negative totals are treated as zero.
fn ms_parts(total_ms: f64) -> (i64, i64, i64, i64) {
    let total = total_ms.max(0.0).trunc() as i64;
    let ms = total % 1000;
    let seconds = total / 1000;
    (seconds / 3600, (seconds / 60) % 60, seconds % 60, ms)
}

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn empty_paragraph() -> Paragraph {
    Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0))
}

/// The exact NTSC rate the C# `GetFrameForCalculation` uses at the default
/// 23.976 frame rate.
fn frame_for_calculation() -> f64 {
    if (DEFAULT_FRAME_RATE - 23.976).abs() < 0.001 {
        24000.0 / 1001.0
    } else if (DEFAULT_FRAME_RATE - 29.97).abs() < 0.001 {
        30000.0 / 1001.0
    } else if (DEFAULT_FRAME_RATE - 59.94).abs() < 0.001 {
        60000.0 / 1001.0
    } else {
        DEFAULT_FRAME_RATE
    }
}

/// C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate` at the default rate.
fn ms_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / frame_for_calculation())).round();
    if frames >= DEFAULT_FRAME_RATE {
        (DEFAULT_FRAME_RATE - 0.01) as i64
    } else {
        frames as i64
    }
}

/// C# `SubtitleFormat.FramesToMillisecondsMax999` at the default rate.
fn frames_to_ms(frames: i64) -> f64 {
    frames_to_milliseconds_max_999(frames as f64)
}

/// C# `DecodeTimeCodeFramesFourParts`.
fn decode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    if parts.iter().all(|part| *part == "--") || parts.iter().all(|part| *part == "-") {
        return Some(TimeCode::new(TimeCode::MAX_TIME));
    }
    let hours: i64 = parts[0].trim().parse().ok()?;
    let minutes: i64 = parts[1].trim().parse().ok()?;
    let seconds: i64 = parts[2].trim().parse().ok()?;
    let frames: i64 = parts[3].trim().parse().ok()?;
    Some(time(hours, minutes, seconds, frames_to_ms(frames) as i64))
}

/// C# `DecodeTimeCodeFrames(timestamp, splitChars)`.
fn decode_frames(timestamp: &str, split_chars: &[char]) -> Option<TimeCode> {
    let parts: Vec<&str> = timestamp
        .split(split_chars)
        .filter(|part| !part.is_empty())
        .collect();
    decode_frames_four_parts(&parts)
}

/// C# `ToHHMMSSFF` / `ToHHMMSSPeriodFF` shape: `HH:MM:SS<sep>FF`.
fn encode_hhmmss_frames(time_code: &TimeCode, separator: char) -> String {
    let (hours, minutes, seconds, milliseconds) = ms_parts(time_code.total_milliseconds());
    let frames = ms_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}{separator}{frames:02}")
}

fn take_digits(chars: &[char], mut index: usize) -> Option<usize> {
    let start = index;
    while chars.get(index).is_some_and(|c| c.is_ascii_digit()) {
        index += 1;
    }
    if index > start { Some(index) } else { None }
}

fn take_whitespace(chars: &[char], mut index: usize) -> Option<usize> {
    let start = index;
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    if index > start { Some(index) } else { None }
}

fn take_literal(chars: &[char], index: usize, literal: &str) -> Option<usize> {
    let lit: Vec<char> = literal.chars().collect();
    if index + lit.len() <= chars.len() && chars[index..index + lit.len()] == lit[..] {
        Some(index + lit.len())
    } else {
        None
    }
}

fn take_two_digits(chars: &[char], index: usize) -> Option<usize> {
    if chars.get(index).is_some_and(|c| c.is_ascii_digit())
        && chars.get(index + 1).is_some_and(|c| c.is_ascii_digit())
    {
        Some(index + 2)
    } else {
        None
    }
}

/// `dd:dd:dd` at `index`.
fn take_hhmmss(chars: &[char], mut index: usize) -> Option<usize> {
    for part in 0..3 {
        if part > 0 {
            if chars.get(index) != Some(&':') {
                return None;
            }
            index += 1;
        }
        index = take_two_digits(chars, index)?;
    }
    Some(index)
}

/// `dd:dd:dd.dd` at `index`.
fn take_hhmmss_frames_dot(chars: &[char], index: usize) -> Option<usize> {
    let index = take_hhmmss(chars, index)?;
    if chars.get(index) != Some(&'.') {
        return None;
    }
    take_two_digits(chars, index + 1)
}

/// `dd:dd:dd:dd` at `index`.
fn take_hhmmss_frames_colon(chars: &[char], index: usize) -> Option<usize> {
    let index = take_hhmmss(chars, index)?;
    if chars.get(index) != Some(&':') {
        return None;
    }
    take_two_digits(chars, index + 1)
}

/// C# `HtmlUtil.RemoveOpenCloseTags(source, tag)`.
fn remove_open_close_tags(source: &str, tag: &str) -> String {
    if source.is_empty() || !source.contains('<') {
        return source.to_string();
    }
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(open) = rest.find('<') {
        output.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            output.push_str(&rest[open..]);
            return output;
        };
        let inside = after[..close].trim_start();
        let inside = inside.strip_prefix('/').unwrap_or(inside).trim_start();
        let name: String = inside
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.eq_ignore_ascii_case(tag) {
            output.push('<');
            output.push_str(&after[..close]);
            output.push('>');
        }
        rest = &after[close + 1..];
    }
    output.push_str(rest);
    output
}

/// C# `Utilities.GetNumberOfLines`: one plus the number of `\n`.
fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    1 + text.matches('\n').count()
}

fn nearest_space(chars: &[char], middle: usize) -> Option<usize> {
    for offset in 0..=middle {
        if let Some(left) = middle.checked_sub(offset)
            && chars.get(left) == Some(&' ')
        {
            return Some(left);
        }
        if chars.get(middle + offset) == Some(&' ') {
            return Some(middle + offset);
        }
    }
    None
}

/// Approximates C# `Utilities.AutoBreakLine`: reflow to two lines at a space
/// near the midpoint, keeping every word.
fn auto_break_line(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let replaced = text.replace('\u{00A0}', " ");
    if !replaced.contains(' ') && !replaced.contains('\n') {
        return replaced;
    }
    let mut single = replaced
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', " ");
    while single.contains("  ") {
        single = single.replace("  ", " ");
    }
    let single = single.trim().to_string();
    if single.chars().count() < 33 {
        return single;
    }
    let chars: Vec<char> = single.chars().collect();
    if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
        let left: String = chars[..split_at].iter().collect();
        let right: String = chars[split_at + 1..].iter().collect();
        return format!("{}\n{}", left.trim_end(), right.trim_start());
    }
    single
}

// ---------------------------------------------------------------------------
// RTF helpers (Unknown 55 and 58)
// ---------------------------------------------------------------------------

fn is_rtf_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// The destinations the C# `RichTextToPlainText` converter skips. A pragmatic
/// subset of the C# set: enough for the RTF this crate writes and the usual
/// Word/WordPad chrome.
fn is_rtf_destination(word: &str) -> bool {
    matches!(
        word,
        "aftncn"
            | "aftnsep"
            | "aftnsepc"
            | "annotation"
            | "atnauthor"
            | "atndate"
            | "atnicn"
            | "atnid"
            | "atnparent"
            | "atnref"
            | "atntime"
            | "atrfend"
            | "atrfstart"
            | "author"
            | "background"
            | "bkmkend"
            | "bkmkstart"
            | "blipuid"
            | "buptim"
            | "category"
            | "colorschememapping"
            | "colortbl"
            | "comment"
            | "company"
            | "creatim"
            | "datafield"
            | "datastore"
            | "defchp"
            | "defpap"
            | "do"
            | "doccomm"
            | "docvar"
            | "dptxbxtext"
            | "ebcend"
            | "ebcstart"
            | "factoidname"
            | "falt"
            | "fchars"
            | "ffdeftext"
            | "ffentrymcr"
            | "ffexitmcr"
            | "ffformat"
            | "ffhelptext"
            | "ffl"
            | "ffname"
            | "ffstattext"
            | "field"
            | "file"
            | "filetbl"
            | "fldinst"
            | "fldrslt"
            | "fldtype"
            | "fname"
            | "fontemb"
            | "fontfile"
            | "fonttbl"
            | "footer"
            | "footerf"
            | "footerl"
            | "footerr"
            | "footnote"
            | "formfield"
            | "ftncn"
            | "ftnsep"
            | "ftnsepc"
            | "generator"
            | "header"
            | "headerf"
            | "headerl"
            | "headerr"
            | "hl"
            | "hlfr"
            | "hlinkbase"
            | "hlloc"
            | "hlsrc"
            | "hsv"
            | "htmltag"
            | "info"
            | "keycode"
            | "keywords"
            | "latentstyles"
            | "lchars"
            | "levelnumbers"
            | "leveltext"
            | "lfolevel"
            | "linkval"
            | "list"
            | "listlevel"
            | "listname"
            | "listoverride"
            | "listoverridetable"
            | "listpicture"
            | "liststylename"
            | "listtable"
            | "listtext"
            | "manager"
            | "margpr"
            | "mhtmltag"
            | "mmath"
            | "mmathpict"
            | "mmathpr"
            | "mmodso"
            | "mmodsofilter"
            | "mmodsofldmpdata"
            | "mmodsomappedname"
            | "mmodsoname"
            | "mmodsorecipdata"
            | "mmodsosort"
            | "mmodsosrc"
            | "mmodsotable"
            | "mmodsoudl"
            | "mmodsoudldata"
            | "mmodsouniquetag"
            | "mmquery"
            | "nesttableprops"
            | "nextfile"
            | "nonesttables"
            | "object"
            | "objalias"
            | "objclass"
            | "objdata"
            | "objname"
            | "objsect"
            | "objtime"
            | "oldcprops"
            | "oldpprops"
            | "oldsprops"
            | "oldtprops"
            | "oleclsid"
            | "operator"
            | "panose"
            | "password"
            | "passwordhash"
            | "pgp"
            | "pgptbl"
            | "picprop"
            | "pict"
            | "pn"
            | "pnseclvl"
            | "pntext"
            | "pntxta"
            | "pntxtb"
            | "printim"
            | "private"
            | "propname"
            | "protend"
            | "protstart"
            | "protusertbl"
            | "pxe"
            | "result"
            | "revtbl"
            | "revtim"
            | "rsidtbl"
            | "rxe"
            | "shp"
            | "shpinst"
            | "shppict"
            | "shprslt"
            | "shptxt"
            | "sn"
            | "sp"
            | "staticval"
            | "stylesheet"
            | "subject"
            | "sv"
            | "template"
            | "themedata"
            | "title"
            | "txe"
            | "ud"
            | "upr"
            | "userprops"
            | "wgrffmtfilter"
            | "windowcaption"
            | "windowcontrol"
            | "writereservation"
            | "writereservhash"
            | "xe"
            | "xform"
            | "xmlattrname"
            | "xmlattrvalue"
            | "xmlclose"
            | "xmlname"
            | "xmlnstbl"
            | "xmlopen"
    )
}

fn rtf_special(word: &str) -> Option<&'static str> {
    match word {
        "par" | "line" => Some("\n"),
        "sect" | "page" => Some("\n\n"),
        "tab" => Some("\t"),
        "emdash" => Some("\u{2014}"),
        "endash" => Some("\u{2013}"),
        "emspace" => Some("\u{2003}"),
        "enspace" => Some("\u{2002}"),
        "qmspace" => Some("\u{2005}"),
        "bullet" => Some("\u{2022}"),
        "lquote" => Some("\u{2018}"),
        "rquote" => Some("\u{2019}"),
        "ldblquote" => Some("\u{201C}"),
        "rdblquote" => Some("\u{201D}"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct RtfStackEntry {
    ucskip: i32,
    ignorable: bool,
}

/// Port of C# `RichTextToPlainText.ConvertToText` (RTF to plain text).
fn rtf_to_plain(input_rtf: &str) -> String {
    if input_rtf.is_empty() {
        return String::new();
    }

    let chars: Vec<char> = input_rtf.chars().collect();
    let len = chars.len();
    let mut stack: Vec<RtfStackEntry> = Vec::new();
    let mut ignorable = false;
    let mut ucskip: i32 = 1;
    let mut curskip: i32 = 0;
    let mut output = String::with_capacity(input_rtf.len());
    let mut index = 0usize;

    while index < len {
        let ch = chars[index];
        if ch == '\\' && index + 1 < len {
            let next = chars[index + 1];
            if is_rtf_letter(next) {
                let word_start = index + 1;
                let mut word_end = word_start + 1;
                while word_end < len
                    && (word_end - word_start) < 32
                    && is_rtf_letter(chars[word_end])
                {
                    word_end += 1;
                }
                let mut end = word_end;
                let number_start = if end < len && chars[end] == '-' {
                    end + 1
                } else {
                    end
                };
                let mut number_end = number_start;
                while number_end < len
                    && (number_end - number_start) < 10
                    && chars[number_end].is_ascii_digit()
                {
                    number_end += 1;
                }
                let parameter_end;
                if number_end > number_start {
                    parameter_end = number_end;
                    end = number_end;
                } else {
                    parameter_end = word_end;
                }
                if end < len && chars[end] == ' ' {
                    end += 1;
                }
                index = end;
                curskip = 0;
                let word: String = chars[word_start..word_end].iter().collect();
                if is_rtf_destination(&word) {
                    ignorable = true;
                } else if ignorable {
                    // text inside a skipped destination
                } else if let Some(special) = rtf_special(&word) {
                    output.push_str(special);
                } else if word == "uc" {
                    let parameter: String = chars[word_end..parameter_end].iter().collect();
                    ucskip = parameter.parse().unwrap_or(1);
                } else if word == "u" {
                    let parameter: String = chars[word_end..parameter_end].iter().collect();
                    let mut value: i32 = parameter.parse().unwrap_or(0);
                    if value < 0 {
                        value += 0x10000;
                    }
                    if let Some(c) = char::from_u32(value as u32) {
                        output.push(c);
                    }
                    curskip = ucskip;
                }
                continue;
            }

            if next == '\'' && index + 3 < len {
                let high = chars[index + 2];
                let low = chars[index + 3];
                if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() {
                    if curskip > 0 {
                        curskip -= 1;
                    } else if !ignorable {
                        let code =
                            high.to_digit(16).unwrap_or(0) * 16 + low.to_digit(16).unwrap_or(0);
                        if let Some(c) = char::from_u32(code) {
                            output.push(c);
                        }
                    }
                    index += 4;
                    continue;
                }
            }

            curskip = 0;
            if next == '~' {
                if !ignorable {
                    output.push('\u{00A0}');
                }
            } else if next == '{' || next == '}' || next == '\\' {
                if !ignorable {
                    output.push(next);
                }
            } else if next == '*' {
                ignorable = true;
            }
            index += 2;
            continue;
        }

        if ch == '{' || ch == '}' {
            curskip = 0;
            if ch == '{' {
                stack.push(RtfStackEntry { ucskip, ignorable });
            } else if let Some(entry) = stack.pop() {
                ucskip = entry.ucskip;
                ignorable = entry.ignorable;
            }
            index += 1;
            continue;
        }

        if ch == '\r' || ch == '\n' {
            while index < len && (chars[index] == '\r' || chars[index] == '\n') {
                index += 1;
            }
            continue;
        }

        if curskip > 0 {
            curskip -= 1;
        } else if !ignorable {
            output.push(ch);
        }
        index += 1;
    }

    output
}

/// Port of C# `StringExtensions.ToRtf()` (plain text to RTF).
fn plain_to_rtf(value: &str) -> String {
    let mut escaped = value.replace('\\', "\\\\");
    escaped = escaped.replace('{', "\\{");
    escaped = escaped.replace('}', "\\}");
    let normalized = escaped.replace("\r\n", "\n").replace('\r', "\n");
    let escaped = normalized.replace('\n', "\\par\n");

    let mut body = String::with_capacity(escaped.len() + 16);
    for unit in escaped.encode_utf16() {
        if unit <= 0x7f {
            body.push(unit as u8 as char);
        } else {
            body.push_str("\\u");
            body.push_str(&unit.to_string());
            body.push('?');
        }
    }

    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl\\f0\\fswiss Helvetica;}}\\f0\\pard {body}\\par\n}}"
    )
}

/// C# `SubtitleFormat.StartsWithRtfHeader`.
fn starts_with_rtf_header(lines: &[String]) -> bool {
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        return line.trim_start().starts_with("{\\rtf");
    }
    false
}

/// C# `SubtitleFormat.JoinLinesTrimmed`: every line plus a newline, trimmed.
fn join_lines_trimmed(lines: &[String]) -> String {
    let mut joined = String::new();
    for line in lines {
        joined.push_str(line);
        joined.push('\n');
    }
    joined.trim().to_string()
}

// ---------------------------------------------------------------------------
// Unknown 48 - "Unknown 48" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 48 (`.txt`): `HH:MM:SS.mmm HH:MM:SS.mmm text`, one cue per line.
///
/// C# reference: `UnknownSubtitle48.cs`. The time codes carry milliseconds
/// directly (they are not frame fields).
#[derive(Debug)]
pub struct UnknownSubtitle48;

/// `^\d\d:\d\d:\d\d.\d\d\d \d\d:\d\d:\d\d.\d\d\d .*$` (the `.` is a wildcard in
/// the C# pattern, as written).
fn unknown48_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 26 {
        return false;
    }
    let digit = |index: usize| chars[index].is_ascii_digit();
    digit(0)
        && digit(1)
        && chars[2] == ':'
        && digit(3)
        && digit(4)
        && chars[5] == ':'
        && digit(6)
        && digit(7)
        && digit(9)
        && digit(10)
        && digit(11)
        && chars[12] == ' '
        && digit(13)
        && digit(14)
        && chars[15] == ':'
        && digit(16)
        && digit(17)
        && chars[18] == ':'
        && digit(19)
        && digit(20)
        && digit(22)
        && digit(23)
        && digit(24)
        && chars[25] == ' '
}

fn decode_unknown48_time(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split([':', '.']).collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let milliseconds: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, milliseconds))
}

fn parse_unknown48(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    for line in lines {
        if !unknown48_time_line(line) {
            // C# counts only lines the regex rejects - a matching line whose
            // time codes fail to parse is dropped silently.
            errors += 10;
            continue;
        }
        let parts: Vec<&str> = line.split(' ').collect();
        if parts.len() > 2
            && let (Some(start), Some(end)) = (
                decode_unknown48_time(parts[0].trim()),
                decode_unknown48_time(parts[1].trim()),
            )
        {
            let text: String = line.chars().skip(25).collect();
            paragraphs.push(Paragraph::new(0, text.trim(), start, end));
        }
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle48 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 48"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .first()
            .is_some_and(|line| line.starts_with("{\\rtf1"))
        {
            return false;
        }
        let (paragraphs, errors) = parse_unknown48(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown48(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 48 time-code line found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let (sh, sm, ss, sms) = ms_parts(paragraph.start_time.total_milliseconds());
            let (eh, em, es, ems) = ms_parts(paragraph.end_time.total_milliseconds());
            let text = strip_html_tags(&paragraph.text.replace('\n', " "));
            output.push_str(&format!(
                "{sh:02}:{sm:02}:{ss:02}.{sms:03} {eh:02}:{em:02}:{es:02}.{ems:03} {text}{NEWLINE}"
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 49 - "Unknown 49" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 49 (`.txt`): four space-separated frame fields for start and end,
/// then the cue text lines.
///
/// C# reference: `UnknownSubtitle49.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle49;

/// `^\d\d \d\d \d\d \d\d ?$` (the C# patterns, with and without trailing space).
fn unknown49_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() != 11 && chars.len() != 12 {
        return false;
    }
    chars.iter().enumerate().all(|(index, c)| {
        if index == 11 || matches!(index, 2 | 5 | 8) {
            *c == ' '
        } else {
            c.is_ascii_digit()
        }
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unknown49Expecting {
    TimeStart,
    TimeEnd,
    Text,
}

fn parse_unknown49(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut current: Option<Paragraph> = None;
    let mut expecting = Unknown49Expecting::TimeStart;
    let mut errors = 0usize;

    for line in lines {
        let is_time = unknown49_time_line(line);
        if current.is_none() && expecting == Unknown49Expecting::TimeStart && is_time {
            current = Some(empty_paragraph());
        } else if current.is_some() && expecting == Unknown49Expecting::Text && is_time {
            let paragraph = current.as_ref().expect("current paragraph");
            if paragraph.text.is_empty() || paragraph.start_time.total_milliseconds() < 0.1 {
                errors += 1;
            }
            paragraphs.push(current.take().expect("current paragraph"));
            current = Some(empty_paragraph());
            expecting = Unknown49Expecting::TimeStart;
        }

        if let Some(paragraph) = current.as_mut()
            && expecting == Unknown49Expecting::TimeStart
            && is_time
        {
            let parts: Vec<&str> = line.split(' ').filter(|part| !part.is_empty()).collect();
            if parts.len() == 4 {
                match decode_frames_four_parts(&parts) {
                    Some(time_code) => {
                        paragraph.start_time = time_code;
                        expecting = Unknown49Expecting::TimeEnd;
                    }
                    None => {
                        errors += 1;
                        expecting = Unknown49Expecting::TimeStart;
                    }
                }
            }
        } else if let Some(paragraph) = current.as_mut()
            && expecting == Unknown49Expecting::TimeEnd
            && is_time
        {
            let parts: Vec<&str> = line.split(' ').filter(|part| !part.is_empty()).collect();
            if parts.len() == 4 {
                match decode_frames_four_parts(&parts) {
                    Some(time_code) => {
                        paragraph.end_time = time_code;
                        expecting = Unknown49Expecting::Text;
                    }
                    None => {
                        errors += 1;
                        expecting = Unknown49Expecting::TimeStart;
                    }
                }
            }
        } else if let Some(paragraph) = current.as_mut()
            && expecting == Unknown49Expecting::Text
            && !line.is_empty()
        {
            paragraph.text = format!("{}\n{}", paragraph.text, line).trim().to_string();
            if paragraph.text.chars().count() > 2000 {
                errors += 100;
                return (paragraphs, errors);
            }
        } else if current.is_none() && !line.is_empty() {
            errors += 1;
            if errors > 200 && paragraphs.is_empty() {
                return (paragraphs, errors);
            }
        }
    }

    if let Some(paragraph) = current
        && !paragraph.text.is_empty()
    {
        paragraphs.push(paragraph);
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle49 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 49"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown49(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown49(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 49 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let mut text = remove_open_close_tags(&paragraph.text, "font");
            if !text.contains('\n') {
                text = format!("{NEWLINE}{text}");
            }
            let (sh, sm, ss, sms) = ms_parts(paragraph.start_time.total_milliseconds());
            let (eh, em, es, ems) = ms_parts(paragraph.end_time.total_milliseconds());
            let start = format!(
                "{sh:02} {sm:02} {ss:02} {:02} ",
                ms_to_frames_max_frame_rate(sms as f64)
            );
            let end = format!(
                "{eh:02} {em:02} {es:02} {:02} ",
                ms_to_frames_max_frame_rate(ems as f64)
            );
            output.push_str(&format!("{start}{NEWLINE}{end}{NEWLINE}{text}{NEWLINE}"));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 50 - "Unknown 50" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 50 (`.txt`): `HH.MM.SS.FF-HH.MM.SS.FF` followed by up to two text
/// lines; `||` marks italics.
///
/// C# reference: `UnknownSubtitle50.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle50;

/// `^\d\d\.\d\d\.\d\d\.\d\d-\d\d\.\d\d\.\d\d\.\d\d$`.
fn unknown50_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() != 23 {
        return false;
    }
    for (index, c) in chars.iter().enumerate() {
        if index == 11 {
            if *c != '-' {
                return false;
            }
        } else if matches!(index, 2 | 5 | 8 | 14 | 17 | 20) {
            if *c != '.' {
                return false;
            }
        } else if !c.is_ascii_digit() {
            return false;
        }
    }
    true
}

fn try_read_unknown50_time_codes(line: &str, paragraph: &mut Paragraph) -> bool {
    let normalized = line.replace('-', ".");
    let parts: Vec<&str> = normalized.split('.').collect();
    if parts.len() != 8 {
        return false;
    }
    let mut numbers = [0i64; 8];
    for (slot, part) in numbers.iter_mut().zip(parts.iter()) {
        match part.parse::<i32>() {
            Ok(value) => *slot = i64::from(value),
            Err(_) => return false,
        }
    }
    paragraph.start_time = time(
        numbers[0],
        numbers[1],
        numbers[2],
        frames_to_ms(numbers[3]) as i64,
    );
    paragraph.end_time = time(
        numbers[4],
        numbers[5],
        numbers[6],
        frames_to_ms(numbers[7]) as i64,
    );
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unknown50Expecting {
    TimeCodes,
    Text1,
    Text2,
}

fn parse_unknown50(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut paragraph = empty_paragraph();
    let mut expecting = Unknown50Expecting::TimeCodes;
    let mut errors = 0usize;

    for line in lines {
        if expecting == Unknown50Expecting::TimeCodes && unknown50_time_line(line) {
            if !paragraph.text.is_empty() || paragraph.end_time.total_milliseconds() > 0.1 {
                paragraphs.push(paragraph);
                paragraph = empty_paragraph();
            }
            if try_read_unknown50_time_codes(line, &mut paragraph) {
                expecting = Unknown50Expecting::Text1;
            } else {
                errors += 1;
            }
        } else if expecting == Unknown50Expecting::Text1 {
            if paragraph.text.chars().count() > 500 {
                errors += 100;
                return (paragraphs, errors);
            }
            let mut line = line.clone();
            if line.starts_with("||") {
                line = format!("<i>{}</i>", line.replace("||", ""));
            }
            paragraph.text = line.trim().to_string();
            expecting = Unknown50Expecting::Text2;
        } else if expecting == Unknown50Expecting::Text2 {
            if paragraph.text.chars().count() > 500 {
                errors += 100;
                return (paragraphs, errors);
            }
            let mut line = line.clone();
            if line.starts_with("||") {
                line = format!("<i>{}</i>", line.replace("||", ""));
            }
            paragraph.text = format!(
                "{}{newline}{}",
                paragraph.text,
                line.trim(),
                newline = NEWLINE
            )
            .trim()
            .to_string();
            expecting = Unknown50Expecting::TimeCodes;
        }
    }

    if !paragraph.text.trim().is_empty() {
        paragraphs.push(paragraph);
    }

    (paragraphs, errors)
}

/// C# `Utilities.CountTagInText` (ordinal, non-overlapping).
fn count_tag_in_text(text: &str, tag: &str) -> usize {
    if tag.is_empty() {
        return 0;
    }
    text.matches(tag).count()
}

impl SubtitleFormat for UnknownSubtitle50 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 50"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown50(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown50(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 50 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let mut text = paragraph.text.clone();
            if count_lines(&text) > 2 {
                text = auto_break_line(&text);
            }
            text = strip_html_tags(&remove_ssa_tags(&text, false, false));
            if paragraph.text.contains("<i>") {
                let starts_italic = paragraph.text.to_ascii_lowercase().starts_with("<i>");
                let ends_italic = paragraph.text.to_ascii_lowercase().ends_with("</i>");
                let open = count_tag_in_text(&paragraph.text, "<i>");
                let close = count_tag_in_text(&paragraph.text, "</i>");
                if (open == 1 && close == 1 && starts_italic && ends_italic)
                    || (open == 2
                        && close == 2
                        && starts_italic
                        && ends_italic
                        && paragraph.text.contains(&format!("</i>{NEWLINE}<i>")))
                {
                    text = format!("||{}||", text.replace('\n', &format!("||{NEWLINE}||")));
                }
            }
            if !text.contains('\n') {
                text = format!("{NEWLINE}{text}");
            }
            let (sh, sm, ss, sms) = ms_parts(paragraph.start_time.total_milliseconds());
            let (eh, em, es, ems) = ms_parts(paragraph.end_time.total_milliseconds());
            let start = format!(
                "{sh:02}.{sm:02}.{ss:02}.{:02}",
                ms_to_frames_max_frame_rate(sms as f64)
            );
            let end = format!(
                "{eh:02}.{em:02}.{es:02}.{:02}",
                ms_to_frames_max_frame_rate(ems as f64)
            );
            output.push_str(&format!("{start}-{end}\r\n{text}{NEWLINE}"));
        }
        output.push_str(NEWLINE);
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 51 - "Unknown 51" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 51 (`.txt`): `H:MM:SS:FF  ,  H:MM:SS:FF  , text`, pipe marks a line
/// break.
///
/// C# reference: `UnknownSubtitle51.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle51;

/// `^\d+:\d+:\d+:\d+  ,  \d+:\d+:\d+:\d+  , .*$`.
fn unknown51_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = unknown51_time_field(&chars, 0) else {
        return false;
    };
    let Some(index) = take_literal(&chars, index, "  ,  ") else {
        return false;
    };
    let Some(index) = unknown51_time_field(&chars, index) else {
        return false;
    };
    take_literal(&chars, index, "  , ").is_some()
}

fn unknown51_time_field(chars: &[char], mut index: usize) -> Option<usize> {
    for part in 0..4 {
        if part > 0 {
            if chars.get(index) != Some(&':') {
                return None;
            }
            index += 1;
        }
        index = take_digits(chars, index)?;
    }
    Some(index)
}

fn decode_unknown51_time(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    Some(time(hours, minutes, seconds, frames_to_ms(frames) as i64))
}

fn parse_unknown51(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let mut number = 0i32;
    // C# keeps `p` even when it was never added to the subtitle; continuation
    // lines then go into that dangling paragraph and are discarded. `current`
    // is the index of an added paragraph, `dangling` stands for the other case.
    let mut current: Option<usize> = None;
    let mut dangling = false;

    for line in lines {
        if line.trim().is_empty() || line.trim_matches('-').trim().is_empty() {
            continue;
        }

        if unknown51_time_line(line) {
            let three_part: Vec<&str> = line.split(',').collect();
            current = None;
            dangling = true;
            if three_part.len() > 2
                && line.chars().count() > 32
                && let (Some(start), Some(end)) = (
                    decode_unknown51_time(three_part[0].trim()),
                    decode_unknown51_time(three_part[1].trim()),
                )
            {
                number += 1;
                let text: String = line.chars().skip(31).collect();
                let mut paragraph = Paragraph::new(
                    0,
                    text.trim().replace(" | ", NEWLINE).replace('|', NEWLINE),
                    start,
                    end,
                );
                paragraph.number = number;
                paragraphs.push(paragraph);
                current = Some(paragraphs.len() - 1);
                dangling = false;
            }
        } else if line.starts_with("//") {
            // comment
        } else if let Some(index) = current {
            let paragraph = &mut paragraphs[index];
            if paragraph.text.chars().count() < 200 {
                paragraph.text = format!(
                    "{}{newline}{}",
                    paragraph.text,
                    line.trim(),
                    newline = NEWLINE
                )
                .trim()
                .to_string();
            }
        } else if !dangling {
            errors += 1;
        }
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle51 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 51"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .first()
            .is_some_and(|line| line.starts_with("{\\rtf1"))
        {
            return false;
        }
        let (paragraphs, errors) = parse_unknown51(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown51(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 51 cue found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text.replace('\n', " | "));
            output.push_str(&format!(
                "{}  ,  {}  , {}\r\n",
                encode_hhmmss_frames(&paragraph.start_time, ':'),
                encode_hhmmss_frames(&paragraph.end_time, ':'),
                text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 52 - "Unknown 52" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 52 (`.txt`): a `FILE_INFO_BEGIN` header, then
/// `#00001\tHH:MM:SS.FF\tHH:MM:SS.FF\tduration\t#F\tCC00000D0\t#C` cue lines
/// followed by their text.
///
/// C# reference: `UnknownSubtitle52.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle52;

const UNKNOWN52_DEFAULT_HEADER: &str = "FILE_INFO_BEGIN
VIDEOFILE:
ORIG_TITLE: [TITLE]
PGM_TITLE:
EP_TITLE: 03
PROD:
TRANSL: SDI Media
CLIENT: FIC-HD
COMMENT:
TAPE#: TN10179565
CRE_DATE:
REP_DATE:
TR_DATE:
PROG_LEN:
SOM: 09:59:35:00
TRA_FONT:
LANG_CO: English
LIST_FONT: Arial Unicode MS 450
TV_SYS: 625/50
TV_FPS: EBU 625/50
LINE_LEN: 43.2
SW_VER: 2.25
FILE_INFO_END";

/// `^\#\d\d\d\d\d\t\d\d:\d\d:\d\d\.\d\d\t...\t.*$`.
fn unknown52_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 43 {
        return false;
    }
    if chars[0] != '#' {
        return false;
    }
    if chars[1..6].iter().any(|c| !c.is_ascii_digit()) {
        return false;
    }
    if chars[6] != '\t' {
        return false;
    }
    let time_shape = |start: usize| -> bool {
        (0..11).all(|offset| match offset {
            2 | 5 => chars[start + offset] == ':',
            8 => chars[start + offset] == '.',
            _ => chars[start + offset].is_ascii_digit(),
        })
    };
    time_shape(7)
        && chars[18] == '\t'
        && time_shape(19)
        && chars[30] == '\t'
        && time_shape(31)
        && chars[42] == '\t'
}

struct Unknown52Parsed {
    paragraphs: Vec<Paragraph>,
    header: String,
    errors: usize,
}

fn parse_unknown52(lines: &[String]) -> Unknown52Parsed {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut current: Option<usize> = None;
    let mut started = false;
    let mut header = String::new();
    let mut text_buffer = String::new();
    let mut errors = 0usize;

    for line in lines {
        if unknown52_time_line(line) {
            started = true;
            if let Some(index) = current {
                paragraphs[index].text = text_buffer.trim().to_string();
            }
            text_buffer.clear();
            let chars: Vec<char> = line.chars().collect();
            let start: String = chars[7..18].iter().collect();
            let end: String = chars[19..30].iter().collect();
            let split_chars = [':', ',', '.'];
            match (
                decode_frames(&start, &split_chars),
                decode_frames(&end, &split_chars),
            ) {
                (Some(start), Some(end)) => {
                    paragraphs.push(Paragraph::new(0, "", start, end));
                    current = Some(paragraphs.len() - 1);
                }
                _ => errors += 1,
            }
        } else if !started {
            header.push_str(line);
            header.push('\n');
        } else {
            text_buffer.push_str(line);
            text_buffer.push('\n');
        }
    }

    if let Some(index) = current {
        paragraphs[index].text = text_buffer.trim().to_string();
    }

    Unknown52Parsed {
        paragraphs,
        header,
        errors,
    }
}

impl SubtitleFormat for UnknownSubtitle52 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 52"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines
            .first()
            .is_some_and(|line| line.starts_with("{\\rtf1"))
        {
            return false;
        }
        let parsed = parse_unknown52(lines);
        parsed.paragraphs.len() > parsed.errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let parsed = parse_unknown52(lines);
        subtitle.paragraphs = parsed.paragraphs;
        subtitle.header = parsed.header;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 52 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let header = if !subtitle.header.is_empty() && subtitle.header.contains("FILE_INFO_BEGIN") {
            subtitle.header.clone()
        } else {
            UNKNOWN52_DEFAULT_HEADER.to_string()
        };
        let mut output = String::new();
        output.push_str(&header);
        output.push('\n');
        for (number, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            let start = encode_hhmmss_frames(&paragraph.start_time, '.');
            let end = encode_hhmmss_frames(&paragraph.end_time, '.');

            let (sh, sm, ss, sms) = ms_parts(paragraph.start_time.total_milliseconds());
            let start_full = time(
                sh,
                sm,
                ss,
                frames_to_ms(ms_to_frames_max_frame_rate(sms as f64)) as i64,
            );
            let (eh, em, es, ems) = ms_parts(paragraph.end_time.total_milliseconds());
            let end_full = time(
                eh,
                em,
                es,
                frames_to_ms(ms_to_frames_max_frame_rate(ems as f64)) as i64,
            );

            let (dh, dm, ds, dms) =
                ms_parts(end_full.total_milliseconds() - start_full.total_milliseconds());
            let duration = format!(
                "{dh:02}:{dm:02}:{ds:02}.{:02}",
                ms_to_frames_max_frame_rate(dms as f64)
            );
            let text = strip_html_tags(&paragraph.text);
            output.push_str(&format!(
                "#{number:05}\t{start}\t{end}\t{duration}\t#F\tCC00000D0\t#C {NEWLINE}{text}{NEWLINE}"
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 53 - "Unknown 53" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 53 (`.txt`): `HH:MM:SS:FF text` start lines; a bare `HH:MM:SS:FF`
/// line closes the cue, and ♪ is written as `\M`.
///
/// C# reference: `UnknownSubtitle53.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle53;

/// `^\d\d:\d\d:\d\d:\d\d .+`.
fn unknown53_start_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    chars.len() >= 12 && is_hhmmss_ff(&chars[..11]) && chars[11] == ' '
}

/// `^\d\d:\d\d:\d\d:\d\d$`.
fn unknown53_end_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    chars.len() == 11 && is_hhmmss_ff(&chars)
}

fn is_hhmmss_ff(chars: &[char]) -> bool {
    chars.len() == 11
        && chars.iter().enumerate().all(|(index, c)| match index {
            2 | 5 | 8 => *c == ':',
            _ => c.is_ascii_digit(),
        })
}

fn parse_unknown53(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut current: Option<Paragraph> = None;

    for line in lines {
        let s = line.trim();
        if unknown53_start_line(s) {
            if let Some(previous) = current.as_ref()
                && !previous.text.is_empty()
            {
                paragraphs.push(previous.clone());
            }
            let mut paragraph = empty_paragraph();
            let prefix: String = s.chars().take(11).collect();
            let parts: Vec<&str> = prefix.split(':').collect();
            match decode_frames_four_parts(&parts) {
                Some(start) => {
                    paragraph.start_time = start;
                    let text: String = s.chars().skip(11).collect();
                    let text = text.trim().to_string();
                    if text.chars().count() > 1
                        && text::is_integer(&text.chars().take(2).collect::<String>())
                    {
                        errors += 1;
                    }
                    if text.contains("<<Graphic>>") {
                        errors += 1;
                    }
                    paragraph.text = text;
                }
                None => errors += 1,
            }
            current = Some(paragraph);
        } else if s.chars().count() == 11
            && unknown53_end_line(line)
            && let Some(paragraph) = current.as_mut()
        {
            let parts: Vec<&str> = s.split(':').collect();
            if let Some(end) = decode_frames_four_parts(&parts) {
                paragraph.end_time = end;
            }
        } else if !s.is_empty()
            && let Some(paragraph) = current.as_mut()
        {
            paragraph.text = format!("{}{newline}{}", paragraph.text, s, newline = NEWLINE)
                .trim()
                .to_string();
        } else if !s.is_empty() {
            errors += 1;
        }
    }

    if let Some(paragraph) = current
        && !paragraph.text.is_empty()
    {
        paragraphs.push(paragraph);
    }

    for index in 1..=paragraphs.len() {
        paragraphs[index - 1].text = paragraphs[index - 1].text.replace("\\M", "\u{266A}");
        let start = paragraphs[index - 1].start_time.total_milliseconds();
        if let Some(next) = paragraphs.get(index) {
            if paragraphs[index - 1].end_time.total_milliseconds() < 0.01 {
                paragraphs[index - 1].end_time =
                    TimeCode::new(next.start_time.total_milliseconds() - 1.0);
            }
        } else {
            let text = paragraphs[index - 1].text.clone();
            paragraphs[index - 1].end_time =
                TimeCode::new(start + optimal_display_milliseconds(&text, OPTIMAL_CPS));
        }
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle53 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 53"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown53(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown53(lines);
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 53 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text).replace('\u{266A}', "\\M");
            output.push_str(&format!(
                "{} {}{NEWLINE}",
                encode_hhmmss_frames(&paragraph.start_time, ':'),
                text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 54 - "Unknown 54" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 54 (`.txt`): a start time line, an end time line and the text,
/// separated by blank lines.
///
/// C# reference: `UnknownSubtitle54.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle54;

/// `^\d\d:\d\d:\d\d:\d\d$`.
fn unknown54_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    is_hhmmss_ff(&chars)
}

fn parse_unknown54(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut paragraph = empty_paragraph();

    for line in lines {
        let s = line.trim();
        if unknown54_time_line(s) {
            let parts: Vec<&str> = s.split(':').collect();
            match decode_frames_four_parts(&parts) {
                Some(time_code) => {
                    if expect_start_time {
                        paragraph.start_time = time_code;
                        expect_start_time = false;
                    } else {
                        if paragraph.start_time.total_milliseconds() < 0.01 {
                            errors += 1;
                        }
                        if !paragraph.text.is_empty() {
                            errors += 1;
                        }
                        paragraph.end_time = time_code;
                    }
                }
                None => errors += 1,
            }
        } else if line.trim().is_empty() {
            if paragraph.start_time.total_milliseconds().abs() < 0.001
                && paragraph.end_time.total_milliseconds().abs() < 0.001
            {
                errors += 1;
            } else {
                paragraphs.push(paragraph);
            }
            paragraph = empty_paragraph();
        } else {
            expect_start_time = true;
            paragraph.text = format!("{}{newline}{}", paragraph.text, line, newline = NEWLINE)
                .trim()
                .to_string();
            if paragraph.text.chars().count() > 500 {
                errors += 10;
                return (paragraphs, errors);
            }
        }
    }

    if paragraph.end_time.total_milliseconds() > 0.0 {
        paragraphs.push(paragraph);
    }

    if paragraphs
        .iter()
        .all(|p| p.end_time.total_milliseconds().abs() <= 0.001)
    {
        paragraphs.clear();
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle54 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 54"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown54(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown54(lines);
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 54 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "{}{NEWLINE}{}{NEWLINE}{}{NEWLINE}{NEWLINE}",
                encode_hhmmss_frames(&paragraph.start_time, ':'),
                encode_hhmmss_frames(&paragraph.end_time, ':'),
                strip_html_tags(&paragraph.text)
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 55 - "Unknown 55" (.rtf)
// ---------------------------------------------------------------------------

/// Unknown 55 (`.rtf`): an RTF document of `N:  HH:MM:SS.FF  HH:MM:SS.FF   [len]`
/// lines followed by their text.
///
/// C# reference: `UnknownSubtitle55.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle55;

/// `^\d+:\s+\d\d:\d\d:\d\d\.\d\d\s+\d\d:\d\d:\d\d\.\d\d\s+\[\d+\]$`.
fn unknown55_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_digits(&chars, 0) else {
        return false;
    };
    let Some(index) = take_literal(&chars, index, ":") else {
        return false;
    };
    let Some(index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(index) = take_hhmmss_frames_dot(&chars, index) else {
        return false;
    };
    let Some(index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(index) = take_hhmmss_frames_dot(&chars, index) else {
        return false;
    };
    let Some(index) = take_whitespace(&chars, index) else {
        return false;
    };
    let Some(index) = take_literal(&chars, index, "[") else {
        return false;
    };
    let Some(index) = take_digits(&chars, index) else {
        return false;
    };
    take_literal(&chars, index, "]").is_some()
}

fn parse_unknown55(lines: &[String]) -> (Vec<Paragraph>, usize) {
    if !starts_with_rtf_header(lines) {
        return (Vec::new(), 0);
    }
    let rtf = join_lines_trimmed(lines);
    if !rtf.starts_with("{\\rtf") {
        return (Vec::new(), 0);
    }
    let plain = rtf_to_plain(&rtf);
    let rtf_lines = split_lines(&plain);

    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut paragraph = empty_paragraph();

    for line in &rtf_lines {
        let s = line.trim().replace('*', "");
        if unknown55_time_line(&s) {
            let parts: Vec<&str> = s.split_whitespace().collect();
            if parts.len() == 4 {
                match (
                    decode_frames(parts[1], &['.', ':']),
                    decode_frames(parts[2], &['.', ':']),
                ) {
                    (Some(start), Some(end)) => {
                        if !paragraph.text.is_empty() {
                            paragraphs.push(paragraph);
                            paragraph = empty_paragraph();
                        }
                        paragraph.start_time = start;
                        paragraph.end_time = end;
                        expect_start_time = false;
                    }
                    _ => errors += 1,
                }
            }
        } else if line.trim().is_empty() {
            if paragraph.start_time.total_milliseconds().abs() < 0.001
                && paragraph.end_time.total_milliseconds().abs() < 0.001
            {
                errors += 1;
            } else {
                paragraphs.push(paragraph);
            }
            paragraph = empty_paragraph();
        } else if !expect_start_time {
            paragraph.text = format!("{}{newline}{}", paragraph.text, line, newline = NEWLINE)
                .trim()
                .to_string();
            if paragraph.text.chars().count() > 500 {
                errors += 10;
                return (paragraphs, errors);
            }
            while paragraph.text.contains("\n ") {
                paragraph.text = paragraph.text.replace("\n ", "\n");
            }
        }
    }

    if !paragraph.text.is_empty() {
        paragraphs.push(paragraph);
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle55 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 55"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown55(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown55(lines);
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 55 cue found in the RTF text".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut inner = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            inner.push_str(&format!(
                "{count}:  {}  {}   [{}]{NEWLINE}",
                encode_hhmmss_frames(&paragraph.start_time, '.'),
                encode_hhmmss_frames(&paragraph.end_time, '.'),
                paragraph.text.encode_utf16().count()
            ));
            inner.push_str(&paragraph.text);
            inner.push_str(NEWLINE);
            inner.push_str(NEWLINE);
        }
        Ok(plain_to_rtf(&inner))
    }
}

// ---------------------------------------------------------------------------
// Unknown 56 - "Unknown 56" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 56 (`.txt`): `0001\tHH:MM:SS:FF\tHH:MM:SS:FF` followed by the text.
/// Angle brackets in the text are italic markers.
///
/// C# reference: `UnknownSubtitle56.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle56;

/// `^\d\d\d\d\t\d\d:\d\d:\d\d:\d\d\t\d\d:\d\d:\d\d:\d\d$`.
fn unknown56_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() != 28 {
        return false;
    }
    if !(0..4).all(|index| chars[index].is_ascii_digit()) || chars[4] != '\t' {
        return false;
    }
    take_hhmmss_frames_colon(&chars, 5) == Some(16)
        && chars[16] == '\t'
        && take_hhmmss_frames_colon(&chars, 17) == Some(28)
}

fn parse_unknown56(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut expect_start_time = true;
    let mut paragraph = empty_paragraph();
    let split_chars = ['.', ':'];

    for line in lines {
        let s = line.trim();
        if unknown56_time_line(s) {
            let parts: Vec<&str> = s.split('\t').collect();
            if parts.len() == 3 {
                match (
                    decode_frames(parts[1], &split_chars),
                    decode_frames(parts[2], &split_chars),
                ) {
                    (Some(start), Some(end)) => {
                        if !paragraph.text.is_empty() {
                            paragraphs.push(paragraph);
                            paragraph = empty_paragraph();
                        }
                        paragraph.start_time = start;
                        paragraph.end_time = end;
                        expect_start_time = false;
                    }
                    _ => errors += 1,
                }
            }
        } else if line.trim().is_empty() {
            if paragraph.start_time.total_milliseconds().abs() < 0.01
                && paragraph.end_time.total_milliseconds().abs() < 0.01
            {
                errors += 1;
            } else {
                paragraphs.push(paragraph);
            }
            paragraph = empty_paragraph();
        } else if !expect_start_time {
            paragraph.text = format!("{}{newline}{}", paragraph.text, line, newline = NEWLINE)
                .trim()
                .to_string();
            if paragraph.text.chars().count() > 500 {
                errors += 10;
                return (paragraphs, errors);
            }
            while paragraph.text.contains("\n ") {
                paragraph.text = paragraph.text.replace("\n ", "\n");
            }
        }
    }

    if paragraph.end_time.total_milliseconds() > 0.0 {
        paragraphs.push(paragraph);
    }

    for paragraph in &mut paragraphs {
        paragraph.text = paragraph
            .text
            .replace('<', "@ITALIC_START")
            .replace('>', "</i>")
            .replace("@ITALIC_START", "<i>");
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle56 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 56"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown56(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown56(lines);
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 56 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (count, paragraph) in (1..).zip(subtitle.paragraphs.iter()) {
            output.push_str(&format!(
                "{count:04}\t{}\t{}{NEWLINE}",
                encode_hhmmss_frames(&paragraph.start_time, ':'),
                encode_hhmmss_frames(&paragraph.end_time, ':')
            ));
            output.push_str(&strip_html_tags(&paragraph.text));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 57 - "Unknown 57" (.txt)
// ---------------------------------------------------------------------------

/// Unknown 57 (`.txt`): `HH:MM:SS.FF HH:MM:SS.FF text`; `//` marks a line
/// break.
///
/// C# reference: `UnknownSubtitle57.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle57;

/// `^\d\d:\d\d:\d\d\.\d\d \d\d:\d\d:\d\d\.\d\d .+`.
fn unknown57_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let Some(index) = take_hhmmss_frames_dot(&chars, 0) else {
        return false;
    };
    let Some(index) = take_literal(&chars, index, " ") else {
        return false;
    };
    let Some(index) = take_hhmmss_frames_dot(&chars, index) else {
        return false;
    };
    let Some(index) = take_literal(&chars, index, " ") else {
        return false;
    };
    index < chars.len()
}

fn parse_unknown57(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut errors = 0usize;
    let split_chars = [':', '.'];

    for line in lines {
        if unknown57_time_line(line) {
            if line.chars().count() >= 23 {
                let chars: Vec<char> = line.chars().collect();
                let start_text: String = chars[0..11].iter().collect();
                let end_text: String = chars[12..23].iter().collect();
                let text: String = chars[23..].iter().collect();
                let mut text = text.trim().to_string();
                if !text.contains('\n') {
                    text = text.replace("//", NEWLINE);
                }
                match (
                    decode_frames(&start_text, &split_chars),
                    decode_frames(&end_text, &split_chars),
                ) {
                    (Some(start), Some(end)) => {
                        paragraphs.push(Paragraph::new(0, text, start, end));
                    }
                    _ => errors += 1,
                }
            }
        } else if line.trim().is_empty() {
            // ignored
        } else if let Some(paragraph) = paragraphs.last_mut()
            && paragraph.text.chars().count() < 200
        {
            paragraph.text = format!("{}{newline}{}", paragraph.text, line, newline = NEWLINE)
                .trim()
                .to_string();
        }
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle57 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 57"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown57(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown57(lines);
        subtitle.paragraphs = paragraphs;
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 57 cue found".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text).replace('\n', "//");
            output.push_str(&format!(
                "{} {} {text}{NEWLINE}",
                encode_hhmmss_frames(&paragraph.start_time, '.'),
                encode_hhmmss_frames(&paragraph.end_time, '.')
            ));
        }
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Unknown 58 - "Unknown 58" (.rtf)
// ---------------------------------------------------------------------------

/// Unknown 58 (`.rtf`): an RTF document of `[HH:MM:SS:FF]` bracket lines
/// around the cue text.
///
/// C# reference: `UnknownSubtitle58.cs`.
#[derive(Debug)]
pub struct UnknownSubtitle58;

/// `^\[\d\d:\d\d:\d\d:\d\d\]$`.
fn unknown58_time_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    chars.len() == 13 && chars[0] == '[' && chars[12] == ']' && is_hhmmss_ff(&chars[1..12])
}

fn parse_unknown58(lines: &[String]) -> (Vec<Paragraph>, usize) {
    if !starts_with_rtf_header(lines) {
        return (Vec::new(), 0);
    }
    let rtf = join_lines_trimmed(lines);
    if !rtf.starts_with("{\\rtf") {
        return (Vec::new(), 0);
    }
    let plain = rtf_to_plain(&rtf);
    let rtf_lines = split_lines(&plain);

    let mut paragraphs = Vec::new();
    let mut errors = 0usize;
    let mut paragraph = empty_paragraph();

    for line in &rtf_lines {
        let chars: Vec<char> = line.trim().chars().collect();
        let mut s: String = chars.iter().collect();
        if chars.len() > 13 && chars[0] == '[' && chars.last() == Some(&'>') && chars[12] == ']' {
            s = chars[..13].iter().collect();
        }

        if unknown58_time_line(&s) {
            let part: String = s.replace(['[', ']'], "");
            let parts: Vec<&str> = part.split(' ').filter(|p| !p.is_empty()).collect();
            if parts.len() == 1 {
                match decode_frames(parts[0], &[':']) {
                    Some(time_code) => {
                        if !paragraph.text.is_empty() {
                            paragraph.end_time = time_code;
                            paragraphs.push(paragraph);
                            paragraph = empty_paragraph();
                        } else {
                            paragraph.start_time = time_code;
                        }
                    }
                    None => errors += 1,
                }
            }
        } else if line.trim().is_empty() {
            // ignored
        } else {
            paragraph.text = format!("{}{newline}{}", paragraph.text, line, newline = NEWLINE)
                .trim()
                .to_string();
            if paragraph.text.chars().count() > 500 {
                errors += 10;
                return (paragraphs, errors);
            }
            while paragraph.text.contains("\n ") {
                paragraph.text = paragraph.text.replace("\n ", "\n");
            }
        }
    }

    if !paragraph.text.is_empty() {
        paragraphs.push(paragraph);
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle58 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "Unknown 58"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = parse_unknown58(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = parse_unknown58(lines);
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 58 cue found in the RTF text".to_string(),
            ));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut inner = String::new();
        for paragraph in &subtitle.paragraphs {
            inner.push_str(&format!(
                "[{}]{newline}{newline}{}{newline}{newline}[{}]{newline}{newline}",
                encode_hhmmss_frames(&paragraph.start_time, ':'),
                paragraph.text,
                encode_hhmmss_frames(&paragraph.end_time, ':'),
                newline = NEWLINE
            ));
        }
        Ok(plain_to_rtf(&inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "sample.txt")
            .expect("load");
        subtitle
    }

    // -- Unknown 48 ------------------------------------------------------

    #[test]
    fn unknown48_detection_and_parse() {
        let source = "00:01:27.703 00:01:29.514 Okay.\n00:01:29.259 00:01:31.514 Okaaayyyy.";
        assert!(UnknownSubtitle48.is_mine(&lines(source), "a.txt"));
        assert!(!UnknownSubtitle48.is_mine(&lines("not a subtitle"), "a.txt"));
        assert!(!UnknownSubtitle48.is_mine(&lines("{\\rtf1 hello"), "a.txt"));

        let subtitle = load(&UnknownSubtitle48, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            87703.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            89514.0
        );
        assert_eq!(subtitle.paragraphs[0].text, "Okay.");
        assert_eq!(subtitle.paragraphs[1].text, "Okaaayyyy.");
    }

    #[test]
    fn unknown48_write_round_trip_strips_html_and_newlines() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            0,
            "<i>Hello</i>\nworld",
            TimeCode::new(1000.0),
            TimeCode::new(4500.0),
        )]);
        let written = UnknownSubtitle48
            .to_text(&subtitle, String::new())
            .expect("write");
        assert_eq!(written, "00:00:01.000 00:00:04.500 Hello world");
        let reread = load(&UnknownSubtitle48, &written);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 4500.0);
    }

    #[test]
    fn unknown48_malformed_input_is_rejected() {
        assert!(
            UnknownSubtitle48
                .load_subtitle(&mut Subtitle::empty(), &lines("garbage\nmore"), "a.txt")
                .is_err()
        );
        // A time-shaped line whose fields do not parse is dropped silently.
        assert!(!UnknownSubtitle48.is_mine(&lines("00:00:xx.000 00:00:02.000 Hi"), "a.txt"));
    }

    // -- Unknown 49 ------------------------------------------------------

    const UNKNOWN49_SAMPLE: &str =
        "10 04 36 00\n10 04 37 00\n\nGreetings.\n10 04 37 00\n10 04 40 00\nIt's confirmed";

    #[test]
    fn unknown49_detection_and_parse() {
        assert!(UnknownSubtitle49.is_mine(&lines(UNKNOWN49_SAMPLE), "a.txt"));
        assert!(!UnknownSubtitle49.is_mine(&lines("just some text"), "a.txt"));

        let subtitle = load(&UnknownSubtitle49, UNKNOWN49_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Greetings.");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            (10.0 * 3600.0 + 4.0 * 60.0 + 36.0) * 1000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "It's confirmed");
    }

    #[test]
    fn unknown49_write_round_trip_removes_font_tags_only() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                0,
                "<font color=\"red\">Hi</font><i>x</i>",
                TimeCode::new(1000.0),
                TimeCode::new(2000.0),
            ),
            Paragraph::new(0, "Bye", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ]);
        let written = UnknownSubtitle49
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("00 00 01 00 \n00 00 02 00 "));
        assert!(written.contains("Hi<i>x</i>"));
        let reread = load(&UnknownSubtitle49, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hi<i>x</i>");
        assert_eq!(reread.paragraphs[1].text, "Bye");
    }

    #[test]
    fn unknown49_garbage_is_rejected() {
        let mut subtitle = Subtitle::empty();
        assert!(
            UnknownSubtitle49
                .load_subtitle(&mut subtitle, &lines("abc\ndef"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 50 ------------------------------------------------------

    #[test]
    fn unknown50_detection_and_parse() {
        let source =
            "00.00.05.00-00.00.08.00\nFirst line\nsecond line\n00.00.09.00-00.00.11.00\nOnly line";
        assert!(UnknownSubtitle50.is_mine(&lines(source), "a.txt"));
        assert!(!UnknownSubtitle50.is_mine(&lines("nope"), "a.txt"));

        let subtitle = load(&UnknownSubtitle50, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(subtitle.paragraphs[1].text, "Only line");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            5000.0
        );
    }

    #[test]
    fn unknown50_write_round_trip() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(0, "First", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(0, "Second", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ]);
        let written = UnknownSubtitle50
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("\n\n\n"));
        assert!(written.contains("00.00.01.00-00.00.02.00\r\n"));
        let reread = load(&UnknownSubtitle50, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "First");
        assert_eq!(reread.paragraphs[1].text, "Second");
    }

    #[test]
    fn unknown50_pipe_pairs_become_italics() {
        let source = "00.00.05.00-00.00.08.00\n||Italic||\nplain";
        let subtitle = load(&UnknownSubtitle50, source);
        assert_eq!(subtitle.paragraphs[0].text, "<i>Italic</i>\nplain");
    }

    // -- Unknown 51 ------------------------------------------------------

    const UNKNOWN51_SAMPLE: &str =
        "00:00:01:00  ,  00:00:02:00  , Hello\n00:00:03:00  ,  00:00:04:00  , Second | line";

    #[test]
    fn unknown51_detection_and_parse() {
        assert!(UnknownSubtitle51.is_mine(&lines(UNKNOWN51_SAMPLE), "a.txt"));
        assert!(!UnknownSubtitle51.is_mine(&lines("nope"), "a.txt"));
        assert!(!UnknownSubtitle51.is_mine(&lines("{\\rtf1 nope"), "a.txt"));

        let subtitle = load(&UnknownSubtitle51, UNKNOWN51_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
    }

    #[test]
    fn unknown51_write_round_trip_and_continuation() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            0,
            "Hello\ncontinued",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        )]);
        let written = UnknownSubtitle51
            .to_text(&subtitle, String::new())
            .expect("write");
        assert_eq!(written, "00:00:01:00  ,  00:00:02:00  , Hello | continued");
        let reread = load(&UnknownSubtitle51, &written);
        assert_eq!(reread.paragraphs[0].text, "Hello\ncontinued");
    }

    #[test]
    fn unknown51_comment_lines_are_ignored() {
        let source = "00:00:01:00  ,  00:00:02:00  , Hello\n// a comment\nextra";
        let subtitle = load(&UnknownSubtitle51, source);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nextra");
    }

    // -- Unknown 52 ------------------------------------------------------

    const UNKNOWN52_SAMPLE: &str = "FILE_INFO_BEGIN\nFILE_INFO_END\n#00001\t10:00:02.00\t10:00:04.00\t00:00:02.00\t#F\tCC00000D0\t#C \nHello";

    #[test]
    fn unknown52_detection_and_parse() {
        assert!(UnknownSubtitle52.is_mine(&lines(UNKNOWN52_SAMPLE), "a.txt"));
        assert!(!UnknownSubtitle52.is_mine(&lines("nope"), "a.txt"));

        let subtitle = load(&UnknownSubtitle52, UNKNOWN52_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            (10.0 * 3600.0 + 2.0) * 1000.0
        );
        assert!(subtitle.header.contains("FILE_INFO_BEGIN"));
    }

    #[test]
    fn unknown52_write_round_trip_keeps_header() {
        let mut subtitle = load(&UnknownSubtitle52, UNKNOWN52_SAMPLE);
        subtitle.paragraphs[0].end_time = TimeCode::new((10.0 * 3600.0 + 4.0) * 1000.0);
        let written = UnknownSubtitle52
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("FILE_INFO_BEGIN\nFILE_INFO_END"));
        assert!(
            written.contains(
                "#00001\t10:00:02.00\t10:00:04.00\t00:00:02.00\t#F\tCC00000D0\t#C \nHello"
            )
        );
        let reread = load(&UnknownSubtitle52, &written);
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Hello");
    }

    #[test]
    fn unknown52_default_header_is_written_when_missing() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            0,
            "Hi",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        )]);
        let written = UnknownSubtitle52
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("FILE_INFO_BEGIN\nVIDEOFILE:\nORIG_TITLE: [TITLE]"));
    }

    #[test]
    fn unknown52_malformed_is_rejected() {
        let mut subtitle = Subtitle::empty();
        assert!(
            UnknownSubtitle52
                .load_subtitle(&mut subtitle, &lines("#00001 bad"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 53 ------------------------------------------------------

    #[test]
    fn unknown53_detection_and_parse_fills_end_times() {
        let source = "10:56:54:00 FEATURING\n10:56:59:00 USUAL SUSPECTS.";
        assert!(UnknownSubtitle53.is_mine(&lines(source), "a.txt"));
        assert!(!UnknownSubtitle53.is_mine(&lines("junk"), "a.txt"));

        let subtitle = load(&UnknownSubtitle53, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            subtitle.paragraphs[1].start_time.total_milliseconds() - 1.0
        );
        assert!(
            subtitle.paragraphs[1].end_time.total_milliseconds()
                > subtitle.paragraphs[1].start_time.total_milliseconds()
        );
    }

    #[test]
    fn unknown53_write_round_trip_and_music_symbol() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                0,
                "\u{266A} La la",
                TimeCode::new(1000.0),
                TimeCode::new(2000.0),
            ),
            Paragraph::new(0, "Two", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ]);
        let written = UnknownSubtitle53
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("00:00:01:00 \\M La la\n"));
        let reread = load(&UnknownSubtitle53, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "\u{266A} La la");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
    }

    // -- Unknown 54 ------------------------------------------------------

    const UNKNOWN54_SAMPLE: &str = "10:00:31:00\n10:00:33:00\nThis is the king's royal court.\n\n10:00:33:00\n10:00:35:00\nThis is the place,";

    #[test]
    fn unknown54_detection_and_parse() {
        assert!(UnknownSubtitle54.is_mine(&lines(UNKNOWN54_SAMPLE), "a.txt"));
        assert!(!UnknownSubtitle54.is_mine(&lines("junk"), "a.txt"));

        let subtitle = load(&UnknownSubtitle54, UNKNOWN54_SAMPLE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "This is the king's royal court."
        );
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            (10.0 * 3600.0 + 33.0) * 1000.0
        );
    }

    #[test]
    fn unknown54_write_round_trip() {
        let subtitle = load(&UnknownSubtitle54, UNKNOWN54_SAMPLE);
        let written = UnknownSubtitle54
            .to_text(&subtitle, String::new())
            .expect("write");
        let reread = load(&UnknownSubtitle54, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(
            reread.paragraphs[1].end_time.total_milliseconds(),
            subtitle.paragraphs[1].end_time.total_milliseconds()
        );
    }

    #[test]
    fn unknown54_start_without_end_is_rejected() {
        let mut subtitle = Subtitle::empty();
        assert!(
            UnknownSubtitle54
                .load_subtitle(&mut subtitle, &lines("10:00:31:00\n\n"), "a.txt")
                .is_err()
        );
    }

    // -- Unknown 55 ------------------------------------------------------

    fn two_cue_subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(0, "Hello", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(0, "Second", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ])
    }

    #[test]
    fn unknown55_rtf_round_trip_and_detection() {
        // Three cues: the reader counts the two trailing blank lines of the RTF
        // as errors (as the C# loader does), so a two-cue file is not detected
        // by `paragraphs.Count > _errorCount` while a three-cue file is.
        let source = Subtitle::new(vec![
            Paragraph::new(0, "Hello", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(0, "Second", TimeCode::new(3000.0), TimeCode::new(4000.0)),
            Paragraph::new(0, "Third", TimeCode::new(5000.0), TimeCode::new(6000.0)),
        ]);
        let rtf = UnknownSubtitle55
            .to_text(&source, String::new())
            .expect("write");
        assert!(rtf.starts_with("{\\rtf1"));
        assert!(rtf.contains("[5]"));
        let rtf_lines = split_lines(&rtf);
        assert!(UnknownSubtitle55.is_mine(&rtf_lines, "a.rtf"));
        assert!(!UnknownSubtitle55.is_mine(&lines("plain text"), "a.rtf"));

        let mut subtitle = Subtitle::empty();
        UnknownSubtitle55
            .load_subtitle(&mut subtitle, &rtf_lines, "a.rtf")
            .expect("load");
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[2].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn unknown55_rtf_without_cues_is_rejected() {
        let rtf = "{\\rtf1\\ansi\\pard only text\\par}";
        assert!(
            UnknownSubtitle55
                .load_subtitle(&mut Subtitle::empty(), &lines(rtf), "a.rtf")
                .is_err()
        );
    }

    #[test]
    fn unknown55_length_field_counts_utf16_units() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            0,
            "Hi \u{1F600}",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        )]);
        let rtf = UnknownSubtitle55
            .to_text(&subtitle, String::new())
            .expect("write");
        // H, i, space and the two UTF-16 units of the emoji.
        assert!(rtf.contains("[5]"));
    }

    // -- Unknown 56 ------------------------------------------------------

    #[test]
    fn unknown56_detection_and_parse() {
        let source = "0001\t01:00:37:22\t01:00:39:11\nText";
        assert!(UnknownSubtitle56.is_mine(&lines(source), "a.txt"));
        assert!(!UnknownSubtitle56.is_mine(&lines("junk"), "a.txt"));

        let subtitle = load(&UnknownSubtitle56, source);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Text");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            (3600.0 + 37.0) * 1000.0 + frames_to_ms(22)
        );
    }

    #[test]
    fn unknown56_write_round_trip() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(0, "First", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(0, "Second", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ]);
        let written = UnknownSubtitle56
            .to_text(&subtitle, String::new())
            .expect("write");
        assert!(written.starts_with("0001\t00:00:01:00\t00:00:02:00\nFirst\n\n0002\t"));
        let reread = load(&UnknownSubtitle56, &written);
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "Second");
    }

    #[test]
    fn unknown56_angle_brackets_become_italics() {
        let source = "0001\t00:00:01:00\t00:00:02:00\nHello <world>";
        let subtitle = load(&UnknownSubtitle56, source);
        assert_eq!(subtitle.paragraphs[0].text, "Hello <i>world</i>");
    }

    // -- Unknown 57 ------------------------------------------------------

    #[test]
    fn unknown57_detection_and_parse() {
        let source = "00:00:54.08 00:00:58.06 - Saucers...\n00:01:00.00 00:01:01.00 Second//line";
        assert!(UnknownSubtitle57.is_mine(&lines(source), "a.txt"));
        assert!(!UnknownSubtitle57.is_mine(&lines("junk"), "a.txt"));

        let subtitle = load(&UnknownSubtitle57, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[1].text, "Second\nline");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            54000.0 + frames_to_ms(8)
        );
    }

    #[test]
    fn unknown57_write_round_trip_and_continuation() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            0,
            "First\nsecond",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        )]);
        let written = UnknownSubtitle57
            .to_text(&subtitle, String::new())
            .expect("write");
        assert_eq!(written, "00:00:01.00 00:00:02.00 First//second\n");

        let source = format!("{written}continued");
        let reread = load(&UnknownSubtitle57, &source);
        assert_eq!(reread.paragraphs[0].text, "First\nsecond\ncontinued");
    }

    // -- Unknown 58 ------------------------------------------------------

    #[test]
    fn unknown58_rtf_round_trip_and_detection() {
        let rtf = UnknownSubtitle58
            .to_text(&two_cue_subtitle(), String::new())
            .expect("write");
        assert!(rtf.starts_with("{\\rtf1"));
        let rtf_lines = split_lines(&rtf);
        assert!(UnknownSubtitle58.is_mine(&rtf_lines, "a.rtf"));
        assert!(!UnknownSubtitle58.is_mine(&lines("plain text"), "a.rtf"));

        let mut subtitle = Subtitle::empty();
        UnknownSubtitle58
            .load_subtitle(&mut subtitle, &rtf_lines, "a.rtf")
            .expect("load");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(subtitle.paragraphs[1].text, "Second");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 4000.0);
    }

    #[test]
    fn unknown58_bracket_line_with_trailing_junk_is_truncated() {
        let inner = "[00:00:01:00]\n\nHello\n\n[00:00:02:00] junk >\n\n";
        let rtf = plain_to_rtf(inner);
        let subtitle = load(&UnknownSubtitle58, &rtf);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn unknown58_rtf_without_cues_is_rejected() {
        let rtf = "{\\rtf1\\ansi\\pard \\par}";
        assert!(
            UnknownSubtitle58
                .load_subtitle(&mut Subtitle::empty(), &lines(rtf), "a.rtf")
                .is_err()
        );
    }

    // -- Shared ----------------------------------------------------------

    #[test]
    fn hostile_input_never_panics() {
        let formats: Vec<Box<dyn SubtitleFormat>> = vec![
            Box::new(UnknownSubtitle48),
            Box::new(UnknownSubtitle49),
            Box::new(UnknownSubtitle50),
            Box::new(UnknownSubtitle51),
            Box::new(UnknownSubtitle52),
            Box::new(UnknownSubtitle53),
            Box::new(UnknownSubtitle54),
            Box::new(UnknownSubtitle55),
            Box::new(UnknownSubtitle56),
            Box::new(UnknownSubtitle57),
            Box::new(UnknownSubtitle58),
        ];
        let hostile = [
            "",
            "\u{0}\u{1}\u{feff}",
            "{\\rtf1 {{{{\\u-99999?\\par",
            "99:99:99:99\n----------\n\n\n",
            "#00000\t99:99:99.99\t99:99:99.99\t99:99:99.99\t",
            "00.00.00.00-00.00.00.00\n\n\n",
            "1:  00:00:00.00  00:00:00.00   [0]",
            "😀😀😀\n\u{2028}\r\r\n",
        ];
        for format in &formats {
            for input in hostile {
                let input_lines = split_lines(input);
                let _ = format.is_mine(&input_lines, "hostile");
                let mut subtitle = Subtitle::empty();
                let _ = format.load_subtitle(&mut subtitle, &input_lines, "hostile");
            }
        }
    }
}
