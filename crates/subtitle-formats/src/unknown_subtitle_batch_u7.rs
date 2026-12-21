//! Unknown format family, pack U7: `Unknown 103` … `Unknown 108`.
//!
//! Ported from the C# reference files in
//! `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle103.cs` …
//! `UnknownSubtitle108.cs` (classes `UnknownSubtitle103` … `UnknownSubtitle108`).
//! Only `UnknownSubtitle108Test.cs` exists among the C# tests; its fixtures
//! are adapted here to the crate's fixed 23.976 fps frame decoding (the C#
//! test pins `CurrentFrameRate = 25` for one of them).
//!
//! # Shapes
//!
//! - [`UnknownSubtitle103`] (`.txt`, `"Unknown 103"`): five blank lines, then
//!   per cue a 16-space prefix, the tag-free unbroken text padded to 56
//!   characters, one space and a seconds-resolution `HH:MM:SS`; a final blank
//!   line. The loader requires a line of at least 70 characters whose first
//!   15 characters are spaces, takes the leftmost `HH:MM:SS` in it, slices the
//!   text from character 14 up to the match, then recalculates display times
//!   (max CPS 25, optimal CPS 15, extend-only, 24 ms gap) and renumbers.
//! - [`UnknownSubtitle104`] (`.txt`, `"Unknown 104"`): every cue concatenated
//!   on one line as `[HH:MM:SS] text ` (the clock rounds the millisecond
//!   component to frames and carries a full second when it reaches the frame
//!   rate), followed by one final newline. The loader splits on
//!   `[HH:MM:SS]` tags, counts an error for every empty gap between tags,
//!   ignores a trailing fragment of 200+ characters, sets each end to the
//!   next start minus 24 ms capped at 8000 ms, and the last cue to its
//!   optimal display duration; then renumbers.
//! - [`UnknownSubtitle105`] (`.html`, `"Unknown 105"`): a chain of
//!   `[WAIT&nbsp;<seconds>sec]<br>` waits from zero. Text is written BEFORE
//!   its wait; a first cue starting after 100 ms gets a leading empty wait,
//!   and gaps over 100 ms between cues become extra waits. The loader
//!   accumulates trimmed lines between waits (`<br>` becomes a line break),
//!   pushes one paragraph per wait with the accumulated start, gives trailing
//!   text +3000 ms and removes empty paragraphs. C# never renumbers this
//!   format, so paragraph numbers stay 0 here too.
//! - [`UnknownSubtitle106`] (`.txt`, `"Unknown 106"`): `h:mm:ss<TAB>text`
//!   lines (single-digit hours; the whole writer output is trimmed). The
//!   loader reads the first seven characters as a clock, ends each cue at the
//!   next start minus 1 ms or at start + 2000 ms, repairs durations over
//!   8000 ms to the optimal display time, removes empty lines and renumbers.
//!   Its C# `IsMine` also excludes `TimeCodesOnly2` and `UnknownSubtitle47`
//!   files; both exclusions are honoured (see below).
//! - [`UnknownSubtitle107`] (`.txt`, `"Unknown 107"`): a Closed Caption
//!   Converter V3 file — an `@` comment line, a blank line,
//!   `<begin subtitles>`, per cue a `HH;MM;SS;FF HH;MM;SS;FF` line
//!   (semicolon-separated frames) followed by raw text lines, then
//!   `<end subtitles>`. The end time uses the C# Avid bugfix: frame counts
//!   2, 7, 12, 17, 22 or 27 are decremented. The loader requires the first
//!   `;` at index 2 plus the exact 23-character clock line, appends text
//!   lines with `\n` (first line raw, later lines after `TrimEnd`), counts a
//!   numeric line as an error, skips blank and `@` lines, and counts a
//!   missing begin/end marker as an error; then renumbers.
//! - [`UnknownSubtitle108`] (`.txt`, `"Unknown 108"`): a tab-separated list
//!   (Word-table exports included) with two rows per cue —
//!   `1<TAB>HH:MM:SS:FF<TAB>line1`, then `TAB HH:MM:SS:FF TAB line2`, then a
//!   `TAB TAB` separator row. The loader tolerates duration columns, `W`
//!   markers, `No.` header rows, dot-separated frames and zero-time
//!   placeholders, tracks a pending start until its end row arrives, and
//!   reads Word `.doc`/`.docx` files directly through
//!   [`crate::word_document_reader`]; then renumbers.
//!
//! # Documented differences
//!
//! - Writers emit [`NEWLINE`] (`\n`), matching the C# `Environment.NewLine`
//!   on the Linux reference; the C# code also uses `Environment.NewLine` in a
//!   few places, and we use `\n` consistently, as the rest of this crate does.
//! - `Configuration.Settings.General.CurrentFrameRate` is not available in
//!   this Rust port. Frame-based time codes use the crate default 23.976 fps
//!   ([`DEFAULT_FRAME_RATE`]). This affects Unknown 107 (the Avid frame
//!   bugfix applies at 23.976/24, and 23.976 is used) and Unknown 108 (frame
//!   decoding uses the default rate instead of a caller-selected rate; the C#
//!   test's 25 fps fixture decodes frame 1 as 42 ms here versus 40 ms there).
//! - `Configuration.Settings.General.SubtitleMaximumCharactersPerSeconds` /
//!   `SubtitleOptimalCharactersPerSeconds` / `SubtitleMaximumDisplayMilliseconds` /
//!   `MinimumMillisecondsBetweenLines` / `NewEmptyDefaultMs` are not wired
//!   here. We use the C# defaults (max CPS 25, optimal CPS 15, max display
//!   8000 ms, min gap 24 ms, new-empty default 2000 ms) where the original
//!   consults them.
//! - `Utilities.AutoBreakLine` (used by Unknown 104) is not ported
//!   crate-wide; Unknown 104 keeps the source text as-is (no automatic line
//!   breaking).
//! - Unknown 106's C# `IsMine` excludes `TimeCodesOnly2` and
//!   `UnknownSubtitle47`. `TimeCodesOnly2` exists in this crate and is
//!   checked; `UnknownSubtitle47` is not present in this worktree, so that
//!   exclusion is a documented no-op ([`is_unknown_subtitle47`] returns
//!   false) until Unknown 47 lands.
//! - Unknown 106's C# `LoadSubtitle` does not call `Paragraphs.Clear()` (its
//!   callers pass a fresh subtitle); this port clears the subtitle first, as
//!   the trait contract requires.
//! - The C# base `IsMine` runs the loader and requires
//!   `paragraphs.Count > _errorCount`. This port mirrors those counts with a
//!   lightweight scan; the display-time recalculation Unknown 103 runs inside
//!   its loader cannot change the counts, so detection is equivalent.
//!   Unknown 105's C# loader never increments `_errorCount`, so its
//!   detection is simply "at least one paragraph".
//! - Loaders clear `subtitle.paragraphs` (and header/footer) first and return
//!   [`FormatError::LoadFailed`] when no cues are produced (C# often returns
//!   silently with an empty subtitle). Unknown 108's Word-document branch
//!   counts one error and fails when the Word reader cannot read the file,
//!   matching the C# error count.
//! - Malformed input never panics; slicing is bounds-safe.
//! - `\d` is read as ASCII digits only; the C# regexes also match non-ASCII
//!   decimal digits, which .NET's integer parser then rejects.
//! - `string.Length`/`Substring`/`IndexOf` in C# count UTF-16 code units;
//!   this port uses character indices for layout parsing. The shipped
//!   formats are ASCII/Latin in structure, so the difference is not
//!   observable for valid files.
//! - Unknown 105 writes seconds with Rust's `Display` for `f64` instead of
//!   .NET's invariant general format; the values agree except for exponent
//!   notation at extreme magnitudes.
//! - `DecodeTimeCodeFramesFourParts`/`MillisecondsToFramesMaxFrameRate`/
//!   `ToHHMMSSFF` semantics are ported using the crate's existing time
//!   helpers at the default frame rate.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::line_format_helpers::renumber;
use crate::scc_html::remove_html_tags;
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999_at, is_integer,
    optimal_display_milliseconds, split_lines, visible_character_count,
};
use crate::time_codes_only2::TimeCodesOnly2;
use crate::word_document_reader::{get_lines as get_word_lines, is_word_document};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleMaximumCharactersPerSeconds`.
const MAX_CPS: f64 = 25.0;
/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds`.
const OPTIMAL_CPS: f64 = 15.0;
/// C# `GeneralSettings.MinimumMillisecondsBetweenLines`.
const MIN_GAP_MS: f64 = 24.0;
/// C# `GeneralSettings.SubtitleMaximumDisplayMilliseconds`.
const MAX_DISPLAY_MS: f64 = 8000.0;
/// C# `GeneralSettings.NewEmptyDefaultMs`.
const NEW_EMPTY_DEFAULT_MS: f64 = 2000.0;

/// Unknown 103: the shortest cue line the loader accepts.
const U103_MIN_LINE_LEN: usize = 70;
/// Unknown 103: text field width, the C# `73 - 17`.
const U103_TEXT_WIDTH: usize = 56;
/// Unknown 103: blank lines before the first cue.
const U103_HEADER_BLANK_LINES: usize = 5;
/// Unknown 105: the `[WAIT&nbsp;` marker and its length.
const U105_MARKER: &str = "[WAIT&nbsp;";
const U105_MARKER_LEN: usize = 11;

// ============================================================================
// Shared helpers
// ============================================================================

fn clear_subtitle(subtitle: &mut Subtitle) {
    subtitle.header.clear();
    subtitle.footer.clear();
    subtitle.paragraphs.clear();
}

fn char_len(text: &str) -> usize {
    text.chars().count()
}

/// C# `Substring` with character indices; clamped so malformed input never
/// panics.
fn char_slice(text: &str, start: usize, end: usize) -> String {
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

fn pad_right_spaces(text: &str, width: usize) -> String {
    let mut out = text.to_string();
    let len = char_len(&out);
    if len < width {
        out.push_str(&" ".repeat(width - len));
    }
    out
}

/// The C# regex fragment `\d\d:\d\d:\d\d` at `index` in `chars`.
fn is_hhmmss_at(chars: &[char], index: usize) -> bool {
    index + 8 <= chars.len()
        && chars[index].is_ascii_digit()
        && chars[index + 1].is_ascii_digit()
        && chars[index + 2] == ':'
        && chars[index + 3].is_ascii_digit()
        && chars[index + 4].is_ascii_digit()
        && chars[index + 5] == ':'
        && chars[index + 6].is_ascii_digit()
        && chars[index + 7].is_ascii_digit()
}

/// The C# regex fragment `\d\d:\d\d:\d\d[:.]\d\d` at `index` in `chars`
/// (Unknown 108 accepts a dot before the frames).
fn is_hhmmss_sep_at(chars: &[char], index: usize) -> bool {
    index + 11 <= chars.len()
        && chars[index].is_ascii_digit()
        && chars[index + 1].is_ascii_digit()
        && chars[index + 2] == ':'
        && chars[index + 3].is_ascii_digit()
        && chars[index + 4].is_ascii_digit()
        && chars[index + 5] == ':'
        && chars[index + 6].is_ascii_digit()
        && chars[index + 7].is_ascii_digit()
        && (chars[index + 8] == ':' || chars[index + 8] == '.')
        && chars[index + 9].is_ascii_digit()
        && chars[index + 10].is_ascii_digit()
}

/// The leftmost `\d\d:\d\d:\d\d` occurrence, as .NET `Regex.Match` finds it:
/// no digit-boundary requirement, character indices.
fn find_first_hhmmss(text: &str) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    for index in 0..chars.len().saturating_sub(7) {
        if is_hhmmss_at(&chars, index) {
            return Some((index, chars[index..index + 8].iter().collect()));
        }
    }
    None
}

/// A strict `HH:MM:SS` (two ASCII digits per field) as a time code. Out of
/// range fields carry through the total exactly as the C# `TimeCode(int,
/// int, int, int)` TimeSpan constructor does.
fn parse_hhmmss(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    for part in &parts {
        if part.len() != 2 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    Some(TimeCode::new(
        hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1_000.0,
    ))
}

/// The Unknown 103 writer clock: raw `TimeSpan` components, floored, with no
/// frame carry.
fn to_hhmmss(time: TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).floor() as i64;
    let seconds = total / 1000;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// C# `TimeCode.ToHHMMSS()`: the millisecond component is rounded to frames
/// at the default rate and carries a whole second when it reaches the frame
/// rate (so 1999 ms prints `00:00:02`).
fn to_hhmmss_carrying(time: TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(&time);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}",
            total_seconds / 3600,
            (total_seconds % 3600) / 60,
            total_seconds % 60
        );
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

/// C# `TimeCode.ToHHMMSSFF()` at the default frame rate: rounds the
/// millisecond component and carries when the rounded frames reach the frame
/// rate.
fn to_hhmmssff(time: TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0);
    let whole_seconds = (total / 1000.0).floor() as i64;
    let milliseconds = total - whole_seconds as f64 * 1000.0;
    let frames = (milliseconds / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).round();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = whole_seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}:00",
            total_seconds / 3600,
            (total_seconds % 3600) / 60,
            total_seconds % 60
        );
    }
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        whole_seconds / 3600,
        (whole_seconds % 3600) / 60,
        whole_seconds % 60,
        frames as i64
    )
}

/// C# `SubtitleFormat.DecodeTimeCodeFramesFourParts`: four fields, the frame
/// field converted through `FramesToMillisecondsMax999` at the default rate.
fn decode_timecode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    if hours < 0 || minutes < 0 || seconds < 0 || frames < 0 {
        return None;
    }
    let milliseconds = hours as f64 * 3_600_000.0
        + minutes as f64 * 60_000.0
        + seconds as f64 * 1_000.0
        + frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    Some(TimeCode::new(milliseconds))
}

/// Unknown 108 `DecodeTimeCode`: split on `:` and `.` then decode four
/// parts.
fn decode_timecode_str(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text.split([':', '.']).collect();
    decode_timecode_frames_four_parts(&parts)
}

/// C# `Utilities.UnbreakLine`: a single line returns unchanged; otherwise the
/// lines join with spaces, extra spaces collapse, and `</i> <i>`-style
/// adjacencies become one space.
fn unbreak_line(text: &str) -> String {
    let lines = split_lines(text);
    if lines.len() == 1 {
        return lines[0].to_string();
    }
    let joined = lines.join(" ");
    let mut single = fix_extra_spaces(&joined);
    for pattern in [
        "</i> <i>", "</i><i>", "</b> <b>", "</b><b>", "</u> <u>", "</u><u>",
    ] {
        single = single.replace(pattern, " ");
    }
    single
}

/// C# `StringExtensions.FixExtraSpaces` on a string without line breaks: the
/// leading space run is kept as-is; every interior or trailing run collapses
/// to a single space.
fn fix_extra_spaces(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut first = 0;
    while first < len && chars[first] == ' ' {
        first += 1;
    }
    let mut out = String::with_capacity(len);
    out.extend(chars[..first].iter().copied());
    let mut index = first;
    while index < len {
        if chars[index] != ' ' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        while index + 1 < len && chars[index + 1] == ' ' {
            index += 1;
        }
        out.push(' ');
        index += 1;
    }
    out
}

/// .NET `double.TryParse` with `NumberStyles.AllowDecimalPoint`: optional
/// surrounding white space, digits and at most one decimal point; no sign,
/// no exponent, at least one digit.
fn parse_decimal_allow_point(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let mut seen_dot = false;
    let mut has_digit = false;
    for c in trimmed.chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if c == '.' {
            if seen_dot {
                return None;
            }
            seen_dot = true;
        } else {
            return None;
        }
    }
    if !has_digit {
        return None;
    }
    let value: f64 = trimmed.parse().ok()?;
    value.is_finite().then_some(value)
}

/// Unknown 106's C# `IsMine` excludes `UnknownSubtitle47`; that format is not
/// present in this worktree, so the exclusion is a documented no-op.
fn is_unknown_subtitle47(_lines: &[String], _file_name: &str) -> bool {
    false
}

// ============================================================================
// Unknown 103
// ============================================================================

/// Unknown 103 (`.txt`): space-padded fixed-width cue lines ending in a
/// seconds-resolution time code.
#[derive(Debug)]
pub struct UnknownSubtitle103;

/// C# `RegexTimeCodeLine`: `^ {15}.+\s+\d\d:\d\d:\d\d\s*`. The first 15
/// characters must be spaces, and a time code at index >= 17 must carry a
/// white space immediately before it (the `.+` and `\s+` groups).
fn u103_line_is_cue(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 15 || !chars[..15].iter().all(|c| *c == ' ') {
        return false;
    }
    if chars.len() < 25 {
        return false;
    }
    (17..=chars.len() - 8)
        .any(|index| is_hhmmss_at(&chars, index) && chars[index - 1].is_whitespace())
}

/// The C# loader scan: cue lines plus the error count the base `IsMine`
/// compares against.
fn u103_scan(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0;
    for line in lines {
        if char_len(line) >= U103_MIN_LINE_LEN && u103_line_is_cue(line) {
            // The line matcher guarantees a time code exists; `RegexTimeCode`
            // then takes the leftmost one.
            let parsed = find_first_hhmmss(line)
                .and_then(|(index, time)| parse_hhmmss(&time).map(|tc| (index, tc)));
            if let Some((index, tc)) = parsed {
                let text = char_slice(line, 14, index).trim().to_string();
                let ms = tc.total_milliseconds();
                paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(ms),
                    TimeCode::new(ms),
                ));
            }
            // Unreachable: the matchers only fire on two-digit-per-field
            // ASCII time codes, which always parse.
        } else if !paragraphs.is_empty() && !line.trim().is_empty() {
            errors += 1;
        }
    }
    (paragraphs, errors)
}

/// C# `Subtitle.RecalculateDisplayTimes(25, null, 15, extendOnly: true)` as
/// invoked by the Unknown 103 loader.
fn recalculate_display_times_u103(subtitle: &mut Subtitle) {
    let count = subtitle.paragraphs.len();
    for index in 0..count {
        let original_end = subtitle.paragraphs[index].end_time.total_milliseconds();
        let start = subtitle.paragraphs[index].start_time.total_milliseconds();
        let text = subtitle.paragraphs[index].text.clone();
        let mut end = start + optimal_display_milliseconds(&text, OPTIMAL_CPS);
        let elapsed = end - start;
        let characters = visible_character_count(&text) as f64;
        let characters_per_second = if elapsed < 1.0 {
            999.0
        } else {
            characters / (elapsed / 1000.0)
        };
        if characters_per_second > MAX_CPS {
            let mut max_duration = (characters / MAX_CPS * 1000.0).floor();
            if characters / (max_duration / 1000.0) > MAX_CPS {
                max_duration += 1.0;
            }
            end = start + max_duration;
        }
        // extendOnly: never shrink below the loaded end time.
        if end < original_end {
            end = original_end;
        }
        let best_end = if index + 1 < count {
            subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds()
                - MIN_GAP_MS
        } else {
            f64::MAX
        };
        let wanted_end = end;
        end = if wanted_end <= best_end {
            wanted_end
        } else {
            best_end
        };
        if end - start <= 0.0 {
            end = start + 1.0;
        }
        subtitle.paragraphs[index].end_time = TimeCode::new(end);
    }
}

impl SubtitleFormat for UnknownSubtitle103 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 103"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = u103_scan(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let (paragraphs, _errors) = u103_scan(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 103 cue line found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        recalculate_display_times_u103(subtitle);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for _ in 0..U103_HEADER_BLANK_LINES {
            out.push_str(NEWLINE);
        }
        for paragraph in &subtitle.paragraphs {
            let text = unbreak_line(&remove_html_tags(&paragraph.text, true));
            let text = pad_right_spaces(&text, U103_TEXT_WIDTH);
            let start = to_hhmmss(paragraph.start_time);
            out.push_str(&format!("{}{text} {start}{NEWLINE}", " ".repeat(16)));
        }
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ============================================================================
// Unknown 104
// ============================================================================

/// Unknown 104 (`.txt`): one line of `[HH:MM:SS] text ` segments.
#[derive(Debug)]
pub struct UnknownSubtitle104;

/// The C# loader scan over the joined text: `[HH:MM:SS]` tags, the text up
/// to the next tag, and the error count the base `IsMine` compares against.
fn u104_scan(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let all_text = lines.join(NEWLINE);
    let chars: Vec<char> = all_text.chars().collect();
    let mut tags: Vec<(usize, usize, f64)> = Vec::new();
    let mut index = 0;
    while index + 10 <= chars.len() {
        if chars[index] == '[' && is_hhmmss_at(&chars, index + 1) && chars[index + 9] == ']' {
            let time_text: String = chars[index + 1..index + 9].iter().collect();
            if let Some(tc) = parse_hhmmss(&time_text) {
                tags.push((index, index + 10, tc.total_milliseconds()));
                index += 10;
                continue;
            }
        }
        index += 1;
    }

    let mut paragraphs = Vec::new();
    let mut errors = 0;
    for (position, &(_, end, ms)) in tags.iter().enumerate() {
        let stop = tags.get(position + 1).map_or(chars.len(), |tag| tag.0);
        let text = char_slice_chars(&chars, end, stop).trim().to_string();
        if position + 1 < tags.len() {
            if text.is_empty() {
                errors += 1;
            } else {
                paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(ms),
                    TimeCode::new(ms),
                ));
            }
        } else if !text.is_empty() && char_len(&text) < 200 {
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(ms),
                TimeCode::new(ms),
            ));
        }
    }
    (paragraphs, errors)
}

fn char_slice_chars(chars: &[char], start: usize, end: usize) -> String {
    chars
        .get(start.min(chars.len())..end.min(chars.len()))
        .map_or_else(String::new, |slice| slice.iter().collect())
}

impl SubtitleFormat for UnknownSubtitle104 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 104"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = u104_scan(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let (mut paragraphs, _errors) = u104_scan(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 104 [HH:MM:SS] tag found".to_string(),
            ));
        }
        // The C# applies Utilities.AutoBreakLine here; this port keeps the
        // text as-is (documented difference).
        let count = paragraphs.len();
        for index in 0..count {
            let start = paragraphs[index].start_time.total_milliseconds();
            let end = if index + 1 < count {
                let mut end = paragraphs[index + 1].start_time.total_milliseconds() - MIN_GAP_MS;
                if end - start > MAX_DISPLAY_MS {
                    end = start + MAX_DISPLAY_MS;
                }
                end
            } else {
                start + optimal_display_milliseconds(&paragraphs[index].text, OPTIMAL_CPS)
            };
            paragraphs[index].end_time = TimeCode::new(end);
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# appends every cue to one line, then a single AppendLine().
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            out.push_str(&format!(
                "[{}] {} ",
                to_hhmmss_carrying(paragraph.start_time),
                paragraph.text
            ));
        }
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ============================================================================
// Unknown 105
// ============================================================================

/// Unknown 105 (`.html`): a chain of `[WAIT&nbsp;<seconds>sec]<br>` waits
/// with the text before each wait.
#[derive(Debug)]
pub struct UnknownSubtitle105;

fn u105_encode_time(seconds: f64) -> String {
    format!("[WAIT&nbsp;{seconds}sec]<br>")
}

/// C# `GetMs`: the substring after `[WAIT&nbsp;` up to the first `]`, with
/// `sec` stripped, parsed as a decimal number of seconds.
fn u105_get_ms(line: &str) -> f64 {
    let chars: Vec<char> = line.chars().collect();
    let Some(end_index) = chars.iter().position(|c| *c == ']') else {
        return 0.0;
    };
    if end_index < U105_MARKER_LEN {
        return 0.0;
    }
    let second_string: String = chars[U105_MARKER_LEN..end_index].iter().collect();
    let second_string = second_string.replace("sec", "");
    parse_decimal_allow_point(&second_string).map_or(0.0, |d| d * 1000.0)
}

fn u105_parse(lines: &[String]) -> Vec<Paragraph> {
    let all_text = lines.join(NEWLINE);
    if !all_text.contains(U105_MARKER) {
        return Vec::new();
    }
    let mut paragraphs = Vec::new();
    let mut text = String::new();
    let mut milliseconds = 0.0f64;
    for line in lines {
        let line = line.trim();
        if line.starts_with(U105_MARKER) {
            let ms = u105_get_ms(line);
            let cue_text = text.replace("<br>", NEWLINE).trim().to_string();
            paragraphs.push(Paragraph::new(
                0,
                cue_text,
                TimeCode::new(milliseconds),
                TimeCode::new(milliseconds + ms),
            ));
            milliseconds += ms;
            text = String::new();
        } else {
            text.push_str(NEWLINE);
            text.push_str(line);
        }
    }
    if !text.is_empty() {
        let text = text.replace("<br>", NEWLINE).trim().to_string();
        paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(milliseconds),
            TimeCode::new(milliseconds + 3000.0),
        ));
    }
    paragraphs
}

impl SubtitleFormat for UnknownSubtitle105 {
    fn extension(&self) -> &str {
        "html"
    }

    fn name(&self) -> &str {
        "Unknown 105"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // The C# loader never increments `_errorCount`, so the base
        // `paragraphs > errors` detection reduces to "at least one paragraph".
        !u105_parse(lines).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let paragraphs = u105_parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no [WAIT&nbsp; markers found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        // The C# loader does not call Renumber here: paragraph numbers stay 0.
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        if let Some(first) = subtitle.paragraphs.first() {
            // The timeline is a chain of waits from zero - an empty wait
            // carries the first cue's offset.
            if first.start_time.total_milliseconds() > 100.0 {
                out.push_str("<br>");
                out.push_str(NEWLINE);
                out.push_str(&u105_encode_time(first.start_time.total_seconds()));
                out.push_str(NEWLINE);
            }
        }
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            // The reader shows the text accumulated BEFORE a [WAIT] line for
            // that wait's duration, so the text goes first.
            out.push_str(&paragraph.text);
            out.push_str(NEWLINE);
            let duration_seconds = (paragraph.end_time.total_milliseconds()
                - paragraph.start_time.total_milliseconds())
                / TimeCode::BASE_UNIT;
            out.push_str(&u105_encode_time(duration_seconds));
            out.push_str(NEWLINE);
            if let Some(next) = subtitle.paragraphs.get(index + 1)
                && next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds()
                    > 100.0
            {
                out.push_str("<br>");
                out.push_str(NEWLINE);
                let gap_seconds =
                    next.start_time.total_seconds() - paragraph.end_time.total_seconds();
                out.push_str(&u105_encode_time(gap_seconds));
                out.push_str(NEWLINE);
            }
        }
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ============================================================================
// Unknown 106
// ============================================================================

/// Unknown 106 (`.txt`): `h:mm:ss<TAB>text` cue lines with single-digit
/// hours.
#[derive(Debug)]
pub struct UnknownSubtitle106;

/// C# `RegexTimeCodes`: `^\d\:\d\d\:\d\d\t` on the trimmed line.
fn u106_line_matches(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    chars.len() >= 8
        && chars[0].is_ascii_digit()
        && chars[1] == ':'
        && chars[2].is_ascii_digit()
        && chars[3].is_ascii_digit()
        && chars[4] == ':'
        && chars[5].is_ascii_digit()
        && chars[6].is_ascii_digit()
        && chars[7] == '\t'
}

fn u106_parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs = Vec::new();
    let mut errors = 0;
    for line in lines {
        let s = line.trim();
        if u106_line_matches(s) {
            let head: String = s.chars().take(7).collect();
            let parts: Vec<&str> = head.split(':').collect();
            let parsed: Option<(i64, i64, i64)> = if parts.len() == 3 {
                let hours = parts[0].parse().ok();
                let minutes = parts[1].parse().ok();
                let seconds = parts[2].parse().ok();
                match (hours, minutes, seconds) {
                    (Some(hours), Some(minutes), Some(seconds)) => Some((hours, minutes, seconds)),
                    _ => None,
                }
            } else {
                None
            };
            match parsed {
                Some((hours, minutes, seconds)) => {
                    let ms = hours as f64 * 3_600_000.0
                        + minutes as f64 * 60_000.0
                        + seconds as f64 * 1_000.0;
                    let text = s.chars().skip(7).collect::<String>().trim().to_string();
                    paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(ms),
                        TimeCode::new(ms),
                    ));
                }
                // Unreachable for ASCII-digit lines the matcher accepts.
                None => errors += 1,
            }
        } else if !s.is_empty() {
            errors += 1;
        }
    }
    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle106 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 106"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let (paragraphs, errors) = u106_parse(lines);
        if paragraphs.len() <= errors {
            return false;
        }
        if TimeCodesOnly2.is_mine(lines, file_name) {
            return false;
        }
        if is_unknown_subtitle47(lines, file_name) {
            return false;
        }
        true
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let (mut paragraphs, _errors) = u106_parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 106 h:mm:ss<TAB>text line found".to_string(),
            ));
        }
        let count = paragraphs.len();
        for index in 0..count {
            let start = paragraphs[index].start_time.total_milliseconds();
            let mut end = if index + 1 < count {
                paragraphs[index + 1].start_time.total_milliseconds() - 1.0
            } else {
                start + NEW_EMPTY_DEFAULT_MS
            };
            if end - start > MAX_DISPLAY_MS {
                end = start + optimal_display_milliseconds(&paragraphs[index].text, OPTIMAL_CPS);
            }
            paragraphs[index].end_time = TimeCode::new(end);
        }
        subtitle.paragraphs = paragraphs;
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let (hours, minutes, seconds, _) = time_parts(&paragraph.start_time);
            let text = paragraph.text.replace(NEWLINE, " ");
            out.push_str(&format!(
                "{hours}:{minutes:02}:{seconds:02}\t{text}{NEWLINE}"
            ));
        }
        Ok(out.trim().to_string())
    }
}

// ============================================================================
// Unknown 107
// ============================================================================

/// Unknown 107 (`.txt`): Closed Caption Converter V3 files with
/// semicolon-separated frame time codes.
#[derive(Debug)]
pub struct UnknownSubtitle107;

/// The index of the first `;`, as C# `line.IndexOf(';')`.
fn first_semicolon_index(line: &str) -> Option<usize> {
    line.chars().position(|c| c == ';')
}

/// C# `RegexTimeCodes`: `^\d\d;\d\d;\d\d;\d\d \d\d;\d\d;\d\d;\d\d$`.
fn u107_is_timecode_line(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    chars.len() == 23
        && chars[0].is_ascii_digit()
        && chars[1].is_ascii_digit()
        && chars[2] == ';'
        && chars[3].is_ascii_digit()
        && chars[4].is_ascii_digit()
        && chars[5] == ';'
        && chars[6].is_ascii_digit()
        && chars[7].is_ascii_digit()
        && chars[8] == ';'
        && chars[9].is_ascii_digit()
        && chars[10].is_ascii_digit()
        && chars[11] == ' '
        && chars[12].is_ascii_digit()
        && chars[13].is_ascii_digit()
        && chars[14] == ';'
        && chars[15].is_ascii_digit()
        && chars[16].is_ascii_digit()
        && chars[17] == ';'
        && chars[18].is_ascii_digit()
        && chars[19].is_ascii_digit()
        && chars[20] == ';'
        && chars[21].is_ascii_digit()
        && chars[22].is_ascii_digit()
}

/// The C# loader: paragraphs plus the error count (including the missing
/// begin/end marker errors counted after the loop).
fn u107_parse(lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut last: Option<usize> = None;
    let mut errors = 0;
    let mut begin_found = false;
    let mut end_found = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("<begin subtitles>") {
            begin_found = true;
        } else if trimmed.eq_ignore_ascii_case("<end subtitles>") {
            end_found = true;
            break;
        }

        if first_semicolon_index(line) == Some(2) && u107_is_timecode_line(line) {
            let start_text: String = line.chars().take(11).collect();
            let end_text: String = line.chars().skip(12).take(11).collect();
            let start_parts: Vec<&str> = start_text.split(';').collect();
            let end_parts: Vec<&str> = end_text.split(';').collect();
            if start_parts.len() == 4
                && end_parts.len() == 4
                && let (Some(start), Some(end)) = (
                    decode_timecode_frames_four_parts(&start_parts),
                    decode_timecode_frames_four_parts(&end_parts),
                )
            {
                paragraphs.push(Paragraph::new(0, String::new(), start, end));
                last = Some(paragraphs.len() - 1);
            }
        } else if trimmed.is_empty() || trimmed.starts_with('@') {
            // skip these lines
        } else if let Some(index) = last {
            if paragraphs[index].text.is_empty() {
                paragraphs[index].text = line.to_string();
            } else {
                if is_integer(line) {
                    errors += 1;
                }
                let previous = paragraphs[index].text.trim_end().to_string();
                paragraphs[index].text = format!("{previous}{NEWLINE}{line}");
            }
        }
    }

    if !begin_found {
        errors += 1;
    }
    if !end_found {
        errors += 1;
    }
    (paragraphs, errors)
}

fn encode_hhmmssff_semicolons(time: TimeCode) -> String {
    to_hhmmssff(time).replace(':', ";")
}

/// C# `EncodeEndTimeCode`: the Avid bugfix applies at 23.976/24 fps (the
/// crate pins 23.976): frame counts 2, 7, 12, 17, 22 or 27 - computed from
/// the millisecond component alone - are decremented.
fn encode_end_time_code_u107(time: TimeCode) -> String {
    let avid_fix =
        (DEFAULT_FRAME_RATE - 23.976).abs() < 0.01 || (DEFAULT_FRAME_RATE - 24.0).abs() < 0.01;
    if avid_fix {
        let (hours, minutes, seconds, milliseconds) = time_parts(&time);
        let mut frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        if matches!(frames, 2 | 7 | 12 | 17 | 22 | 27) {
            frames -= 1;
        }
        return format!("{hours:02};{minutes:02};{seconds:02};{frames:02}");
    }
    encode_hhmmssff_semicolons(time)
}

impl SubtitleFormat for UnknownSubtitle107 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 107"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = u107_parse(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let (paragraphs, _errors) = u107_parse(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 107 HH;MM;SS;FF time code line found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("@ This file written with Closed Caption Converter V3");
        out.push_str(NEWLINE);
        out.push_str(NEWLINE);
        out.push_str("<begin subtitles>");
        out.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let start = encode_hhmmssff_semicolons(paragraph.start_time);
            let end = encode_end_time_code_u107(paragraph.end_time);
            let text = remove_html_tags(&paragraph.text, true);
            out.push_str(&format!("{start} {end}{NEWLINE}{text}{NEWLINE}"));
        }
        out.push_str("<end subtitles>");
        out.push_str(NEWLINE);
        Ok(out)
    }
}

// ============================================================================
// Unknown 108
// ============================================================================

/// Unknown 108 (`.txt`): a tab-separated two-row-per-cue list, read back from
/// Word tables as well.
#[derive(Debug)]
pub struct UnknownSubtitle108;

/// C# `RegexStart`: `^(\d+) *\t[\t ]*(\d\d:\d\d:\d\d[:.]\d\d)(.*)$` -
/// returns the time code and the rest of the line.
fn u108_parse_start(line: &str) -> Option<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    while index < chars.len() && chars[index] == ' ' {
        index += 1;
    }
    if chars.get(index) != Some(&'\t') {
        return None;
    }
    index += 1;
    while index < chars.len() && (chars[index] == '\t' || chars[index] == ' ') {
        index += 1;
    }
    if !is_hhmmss_sep_at(&chars, index) {
        return None;
    }
    let time_text: String = chars[index..index + 11].iter().collect();
    let rest: String = chars[index + 11..].iter().collect();
    Some((time_text, rest))
}

/// C# `RegexEnd`: `^[\t ]+(\d\d:\d\d:\d\d[:.]\d\d)(.*)$` - returns the time
/// code and the rest of the line.
fn u108_parse_end(line: &str) -> Option<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() && (chars[index] == '\t' || chars[index] == ' ') {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    if !is_hhmmss_sep_at(&chars, index) {
        return None;
    }
    let time_text: String = chars[index..index + 11].iter().collect();
    let rest: String = chars[index + 11..].iter().collect();
    Some((time_text, rest))
}

/// C# `RegexStartRest`: `^[\t ]*(?:W(?=[\t ])[\t ]*)?(?:\d{1,2}:\d\d(?=\t|$))?(.*)$`
/// - the captured text, trimmed.
fn u108_start_rest_text(rest: &str) -> String {
    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0;
    while index < chars.len() && (chars[index] == '\t' || chars[index] == ' ') {
        index += 1;
    }
    if chars.get(index) == Some(&'W') && matches!(chars.get(index + 1), Some(&'\t') | Some(&' ')) {
        index += 1;
        while index < chars.len() && (chars[index] == '\t' || chars[index] == ' ') {
            index += 1;
        }
    }
    if let Some(end) = u108_time_group_end(&chars, index) {
        index = end;
    }
    chars[index..].iter().collect::<String>().trim().to_string()
}

/// The optional `\d{1,2}:\d\d(?=\t|$)` group: greedy two-digit hour first,
/// then one digit, with the tab-or-end lookahead.
fn u108_time_group_end(chars: &[char], index: usize) -> Option<usize> {
    for digits in [2usize, 1] {
        let end = index + digits + 3;
        if end > chars.len() {
            continue;
        }
        if !chars[index..index + digits]
            .iter()
            .all(|c| c.is_ascii_digit())
        {
            continue;
        }
        if chars[index + digits] != ':' {
            continue;
        }
        if !chars[index + digits + 1].is_ascii_digit()
            || !chars[index + digits + 2].is_ascii_digit()
        {
            continue;
        }
        if end == chars.len() || chars[end] == '\t' {
            return Some(end);
        }
    }
    None
}

/// The C# loader: paragraphs plus the error count. Word documents are read
/// through `word_document_reader`; an unreadable one counts one error.
fn u108_parse(lines: &[String], file_name: &str) -> (Vec<Paragraph>, usize) {
    let word_lines: Vec<String>;
    let lines: &[String] = if is_word_document(file_name) {
        match get_word_lines(file_name) {
            Some(loaded) => {
                word_lines = loaded;
                &word_lines
            }
            None => return (Vec::new(), 1),
        }
    } else {
        lines
    };

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut pending: Option<Paragraph> = None;
    let mut expect_end = false;
    let mut errors = 0;

    for line in lines {
        if line.trim().is_empty() {
            continue;
        }

        if let Some((time_text, rest)) = u108_parse_start(line) {
            if expect_end {
                errors += 1;
            }
            let text = u108_start_rest_text(&rest);
            match decode_timecode_str(&time_text) {
                Some(start) => {
                    pending = Some(Paragraph::new(0, text, start, TimeCode::new(0.0)));
                    expect_end = true;
                }
                None => {
                    pending = None;
                    expect_end = false;
                    errors += 1;
                }
            }
            continue;
        }

        if let Some((time_text, rest)) = u108_parse_end(line)
            && expect_end
            && let Some(mut paragraph) = pending.take()
        {
            match decode_timecode_str(&time_text) {
                Some(end) => {
                    paragraph.end_time = end;
                    let text = rest.trim();
                    if !text.is_empty() {
                        paragraph.text = if paragraph.text.is_empty() {
                            text.to_string()
                        } else {
                            format!("{}{NEWLINE}{text}", paragraph.text)
                        };
                    }
                    // skip empty placeholder rows like "579 00:00:00:00"
                    if !paragraph.text.is_empty()
                        || paragraph.start_time.total_milliseconds() > 0.0
                        || paragraph.end_time.total_milliseconds() > 0.0
                    {
                        paragraphs.push(paragraph);
                    }
                    expect_end = false;
                }
                None => {
                    errors += 1;
                    expect_end = false;
                }
            }
            continue;
        }

        if paragraphs.is_empty() && pending.is_none() && line.trim_start().starts_with("No.") {
            // header row: "No.	Timecode	Er.	Dur.	Subtitle text"
            continue;
        }

        errors += 1;
    }

    (paragraphs, errors)
}

impl SubtitleFormat for UnknownSubtitle108 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 108"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let (paragraphs, errors) = u108_parse(lines, file_name);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        clear_subtitle(subtitle);
        let (paragraphs, _errors) = u108_parse(lines, file_name);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Unknown 108 number<TAB>time code row found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = index as i32 + 1;
            let plain = remove_html_tags(&paragraph.text, true);
            let lines = split_lines(&plain);
            let (line1, line2) = if lines.len() <= 1 {
                (
                    String::new(),
                    lines.first().map_or("", |line| line.trim()).to_string(),
                )
            } else {
                (
                    lines[0].trim().to_string(),
                    lines[1..].join(" ").trim().to_string(),
                )
            };
            out.push_str(&format!(
                "{number}\t{}\t{line1}{NEWLINE}",
                to_hhmmssff(paragraph.start_time)
            ));
            out.push_str(&format!(
                "\t{}\t{line2}{NEWLINE}",
                to_hhmmssff(paragraph.end_time)
            ));
            out.push_str("\t\t\n");
        }
        Ok(out)
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut sub = Subtitle::empty();
        for (index, &(text, start, end)) in cues.iter().enumerate() {
            sub.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                text,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }
        sub
    }

    /// A uniquely named file in the system temporary directory.
    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(suffix: &str, bytes: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("w17u7-{}-{unique}-{suffix}", std::process::id()));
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

    #[test]
    fn names_and_extensions_match_csharp() {
        assert_eq!(UnknownSubtitle103.name(), "Unknown 103");
        assert_eq!(UnknownSubtitle103.extension(), "txt");
        assert_eq!(UnknownSubtitle104.name(), "Unknown 104");
        assert_eq!(UnknownSubtitle104.extension(), "txt");
        assert_eq!(UnknownSubtitle105.name(), "Unknown 105");
        assert_eq!(UnknownSubtitle105.extension(), "html");
        assert_eq!(UnknownSubtitle106.name(), "Unknown 106");
        assert_eq!(UnknownSubtitle106.extension(), "txt");
        assert_eq!(UnknownSubtitle107.name(), "Unknown 107");
        assert_eq!(UnknownSubtitle107.extension(), "txt");
        assert_eq!(UnknownSubtitle108.name(), "Unknown 108");
        assert_eq!(UnknownSubtitle108.extension(), "txt");
    }

    // -- Unknown 103 ---------------------------------------------------------

    fn u103_cue_line(text: &str, start: &str) -> String {
        format!("{}{:<56} {}\n", " ".repeat(16), text, start)
    }

    #[test]
    fn u103_writer_shape() {
        let sub = subtitle(&[("Hi", 1000.0, 2000.0)]);
        let text = UnknownSubtitle103
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        let expected = format!("\n\n\n\n\n{}{:<56} 00:00:01\n\n", " ".repeat(16), "Hi");
        assert_eq!(text, expected);
    }

    #[test]
    fn u103_writer_unbreaks_and_strips_tags() {
        let sub = subtitle(&[("Line one\nLine two", 1000.0, 2000.0)]);
        let text = UnknownSubtitle103
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        let cue_line = text.lines().nth(5).expect("the cue line");
        assert!(cue_line.contains("Line one Line two"));
        assert!(cue_line.ends_with("00:00:01"));
    }

    #[test]
    fn u103_loads_and_recalculates() {
        let fixture = format!(
            "{}{}",
            u103_cue_line("Hi", "00:00:01"),
            u103_cue_line("There", "00:00:02")
        );
        let mut sub = Subtitle::empty();
        UnknownSubtitle103
            .load_subtitle(&mut sub, &lines(&fixture), "a.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hi");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        // 1000 + optimal("Hi") = 2000, capped at next start - 24 = 1976.
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 1976.0);
        assert_eq!(sub.paragraphs[1].text, "There");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds(), 2000.0);
        // No next cue: 2000 + optimal("There") clamped to 1000.
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds(), 3000.0);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn u103_is_mine_rejects_other_shapes() {
        let good = u103_cue_line("Hi", "00:00:01");
        assert!(UnknownSubtitle103.is_mine(&lines(&good), "a.txt"));
        assert!(
            !UnknownSubtitle103.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"), "a.txt")
        );
        assert!(!UnknownSubtitle103.is_mine(&lines(""), "a.txt"));
        // 16 spaces plus text but no time code and under 70 characters.
        assert!(
            !UnknownSubtitle103.is_mine(&lines(&format!("{}hello world", " ".repeat(16))), "a.txt")
        );
    }

    #[test]
    fn u103_junk_after_cues_reduces_detection() {
        let mut fixture = u103_cue_line("Hi", "00:00:01");
        fixture.push_str("junk line here\n");
        // One cue, one error: the C# base IsMine requires cues > errors.
        assert!(!UnknownSubtitle103.is_mine(&lines(&fixture), "a.txt"));
        let mut sub = Subtitle::empty();
        UnknownSubtitle103
            .load_subtitle(&mut sub, &lines(&fixture), "a.txt")
            .expect("the cue still loads");
        assert_eq!(sub.paragraphs.len(), 1);
    }

    // -- Unknown 104 ---------------------------------------------------------

    #[test]
    fn u104_writer_single_line_with_carry() {
        let sub = subtitle(&[("Hello", 1000.0, 3000.0), ("World", 5000.0, 7000.0)]);
        let text = UnknownSubtitle104
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert_eq!(text, "[00:00:01] Hello [00:00:05] World \n");

        // ToHHMMSS carries the millisecond component: 1999 ms rounds to 24
        // frames and prints as the next second.
        let sub = subtitle(&[("X", 1999.0, 2000.0)]);
        let text = UnknownSubtitle104
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert_eq!(text, "[00:00:02] X \n");
    }

    #[test]
    fn u104_loads_tags_and_ends() {
        let mut sub = Subtitle::empty();
        UnknownSubtitle104
            .load_subtitle(
                &mut sub,
                &lines("[00:00:01] Hello [00:00:03] World "),
                "a.txt",
            )
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        // Next start - 24 ms.
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 2976.0);
        assert_eq!(sub.paragraphs[1].text, "World");
        // Last cue: start + optimal("World") clamped to 1000.
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds(), 4000.0);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn u104_caps_display_at_8000() {
        let mut sub = Subtitle::empty();
        UnknownSubtitle104
            .load_subtitle(&mut sub, &lines("[00:00:00] A [00:00:20] B "), "a.txt")
            .expect("the fixture loads");
        // 20000 - 24 = 19976 > 8000, so the end is capped at start + 8000.
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 8000.0);
    }

    #[test]
    fn u104_empty_gap_and_long_tail() {
        // The empty gap between the two tags counts one error, so detection
        // fails (1 cue, 1 error) even though the cue loads.
        let fixture = "[00:00:01]  [00:00:03] x";
        assert!(!UnknownSubtitle104.is_mine(&lines(fixture), "a.txt"));
        let mut sub = Subtitle::empty();
        UnknownSubtitle104
            .load_subtitle(&mut sub, &lines(fixture), "a.txt")
            .expect("the cue loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "x");

        // A trailing fragment of 200+ characters is dropped.
        let long = "y".repeat(250);
        let mut sub = Subtitle::empty();
        let error = UnknownSubtitle104
            .load_subtitle(&mut sub, &lines(&format!("[00:00:01] {long}")), "a.txt")
            .expect_err("the long tail fails the load");
        assert!(matches!(error, FormatError::LoadFailed(_)));
    }

    #[test]
    fn u104_is_mine() {
        assert!(UnknownSubtitle104.is_mine(&lines("[00:00:01] Hello "), "a.txt"));
        assert!(!UnknownSubtitle104.is_mine(&lines("no tags here"), "a.txt"));
        assert!(!UnknownSubtitle104.is_mine(&lines(""), "a.txt"));
    }

    // -- Unknown 105 ---------------------------------------------------------

    #[test]
    fn u105_writer_text_before_waits() {
        let sub = subtitle(&[("Hello", 1000.0, 3000.0), ("World", 5000.0, 7000.0)]);
        let text = UnknownSubtitle105
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        let expected = "<br>\n[WAIT&nbsp;1sec]<br>\nHello\n[WAIT&nbsp;2sec]<br>\n<br>\n[WAIT&nbsp;2sec]<br>\nWorld\n[WAIT&nbsp;2sec]<br>\n\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn u105_writer_no_first_marker_at_or_below_100ms() {
        let sub = subtitle(&[("Late", 50.0, 1050.0)]);
        let text = UnknownSubtitle105
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert_eq!(text, "Late\n[WAIT&nbsp;1sec]<br>\n\n");
    }

    #[test]
    fn u105_round_trip() {
        let sub = subtitle(&[("Hello", 1000.0, 3000.0), ("World", 5000.0, 7000.0)]);
        let text = UnknownSubtitle105
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        let mut loaded = Subtitle::empty();
        UnknownSubtitle105
            .load_subtitle(&mut loaded, &lines(&text), "a.html")
            .expect("the fixture loads");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(loaded.paragraphs[1].text, "World");
        assert_eq!(loaded.paragraphs[1].start_time.total_milliseconds(), 5000.0);
        assert_eq!(loaded.paragraphs[1].end_time.total_milliseconds(), 7000.0);
        // The C# loader never renumbers this format.
        assert_eq!(loaded.paragraphs[0].number, 0);
        assert_eq!(loaded.paragraphs[1].number, 0);
    }

    #[test]
    fn u105_decimal_wait_and_trailing_text() {
        let fixture = "hello\n[WAIT&nbsp;2.5sec]<br>\nworld";
        let mut sub = Subtitle::empty();
        UnknownSubtitle105
            .load_subtitle(&mut sub, &lines(fixture), "a.html")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "hello");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 2500.0);
        // Trailing text gets +3000 ms.
        assert_eq!(sub.paragraphs[1].text, "world");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds(), 2500.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds(), 5500.0);
        assert!(UnknownSubtitle105.is_mine(&lines(fixture), "a.html"));
    }

    #[test]
    fn u105_no_marker_fails() {
        let mut sub = Subtitle::empty();
        let error = UnknownSubtitle105
            .load_subtitle(&mut sub, &lines("<p>no waits</p>"), "a.html")
            .expect_err("the marker-less document fails");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(sub.paragraphs.is_empty());
        assert!(!UnknownSubtitle105.is_mine(&lines("<p>no waits</p>"), "a.html"));
    }

    // -- Unknown 106 ---------------------------------------------------------

    #[test]
    fn u106_writer_single_digit_hours_and_trim() {
        let sub = subtitle(&[("First", 3_661_000.0, 3_662_000.0)]);
        let text = UnknownSubtitle106
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert_eq!(text, "1:01:01\tFirst");

        // Line breaks in the text become spaces; the whole output trims.
        let sub = subtitle(&[("a\nb", 0.0, 1000.0)]);
        let text = UnknownSubtitle106
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert_eq!(text, "0:00:00\ta b");
    }

    #[test]
    fn u106_loads_tab_lines_with_caps() {
        let mut sub = Subtitle::empty();
        UnknownSubtitle106
            .load_subtitle(
                &mut sub,
                &lines("7:00:01\tFirst\n7:00:05\tSecond\n"),
                "a.txt",
            )
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "First");
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds(),
            25_201_000.0
        );
        // Next start - 1 ms.
        assert_eq!(
            sub.paragraphs[0].end_time.total_milliseconds(),
            25_204_999.0
        );
        // Last cue: start + 2000 ms.
        assert_eq!(
            sub.paragraphs[1].end_time.total_milliseconds(),
            25_207_000.0
        );

        // Durations over 8000 ms are repaired to the optimal display time.
        let mut sub = Subtitle::empty();
        UnknownSubtitle106
            .load_subtitle(&mut sub, &lines("0:00:00\tA\n0:00:20\tB"), "a.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 1000.0);
    }

    #[test]
    fn u106_is_mine_excludes_time_codes_only2() {
        assert!(UnknownSubtitle106.is_mine(&lines("7:00:01\tFirst\n"), "a.txt"));
        // A Time Codes Only 2 file also matches the U106 clock regex, but the
        // C# IsMine hands it to TimeCodesOnly2 instead.
        let time_codes = "1:01:08:05\t1:01:10:21\n";
        assert!(TimeCodesOnly2.is_mine(&lines(time_codes), "a.txt"));
        assert!(!UnknownSubtitle106.is_mine(&lines(time_codes), "a.txt"));
        assert!(!UnknownSubtitle106.is_mine(&lines("hello\n"), "a.txt"));
        assert!(!UnknownSubtitle106.is_mine(&lines(""), "a.txt"));
    }

    // -- Unknown 107 ---------------------------------------------------------

    #[test]
    fn u107_writer_header_and_avid_frame_bugfix() {
        // End 5100 ms: the millisecond component 100 is 2 frames, and the Avid
        // bugfix decrements it to 1.
        let sub = subtitle(&[("Hello", 1000.0, 5100.0)]);
        let text = UnknownSubtitle107
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        let expected = "@ This file written with Closed Caption Converter V3\n\n<begin subtitles>\n00;00;01;00 00;00;05;01\nHello\n<end subtitles>\n";
        assert_eq!(text, expected);

        // End 5200 ms: 200 ms is 5 frames, not in the decremented set.
        let sub = subtitle(&[("Hello", 1000.0, 5200.0)]);
        let text = UnknownSubtitle107
            .to_text(&sub, "t".to_string())
            .expect("the writer");
        assert!(text.contains("00;00;01;00 00;00;05;05\n"));
    }

    #[test]
    fn u107_loads_cc_converter_file() {
        let fixture = "@ This file written with Closed Caption Converter V3\n\n<begin subtitles>\n00;00;01;00 00;00;03;00\nHello\n00;00;05;00 00;00;06;10\nWorld\n<end subtitles>\n";
        assert!(UnknownSubtitle107.is_mine(&lines(fixture), "a.txt"));
        let mut sub = Subtitle::empty();
        UnknownSubtitle107
            .load_subtitle(&mut sub, &lines(fixture), "a.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(sub.paragraphs[1].text, "World");
        // Frame 10 at 23.976 fps is round(10 * 1001 / 24) = 417 ms.
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds(), 6417.0);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn u107_joins_text_lines_raw_then_trim_end() {
        // The first text line is stored raw (trailing spaces kept); a second
        // line appends after TrimEnd of the previous text.
        let fixture =
            "<begin subtitles>\n00;00;01;00 00;00;03;00\nFirst  \nSecond\n<end subtitles>\n";
        let mut sub = Subtitle::empty();
        UnknownSubtitle107
            .load_subtitle(&mut sub, &lines(fixture), "a.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "First\nSecond");
    }

    #[test]
    fn u107_missing_markers_count_errors() {
        // Two cues but no begin/end markers: two errors, so detection fails
        // (the C# base IsMine requires cues > errors).
        let no_markers = "00;00;01;00 00;00;03;00\nHello\n00;00;05;00 00;00;06;00\nWorld\n";
        assert!(!UnknownSubtitle107.is_mine(&lines(no_markers), "a.txt"));
        let mut sub = Subtitle::empty();
        UnknownSubtitle107
            .load_subtitle(&mut sub, &lines(&no_markers), "a.txt")
            .expect("the cues still load");
        assert_eq!(sub.paragraphs.len(), 2);
    }

    // -- Unknown 108 ---------------------------------------------------------

    #[test]
    fn u108_loads_plain_tab_export() {
        // The C# test pins 25 fps; at the crate's 23.976 fps the frame fields
        // decode to 42/125/584/918 ms instead of 40/120/560/880.
        let fixture = "1\t00:02:10:01\tFirst line one,\n\t00:02:15:03\tfirst line two\n\t\t\n2\t00:02:23:14\t\n\t00:02:26:03\tSingle line\n\t\t\n3\t00:03:23:03\tThird one\n\t00:03:27:22\tand two\n";
        assert!(UnknownSubtitle108.is_mine(&lines(fixture), "test.txt"));
        let mut sub = Subtitle::empty();
        UnknownSubtitle108
            .load_subtitle(&mut sub, &lines(fixture), "test.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 3);
        assert_eq!(sub.paragraphs[0].text, "First line one,\nfirst line two");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 130_042.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 135_125.0);
        assert_eq!(sub.paragraphs[1].text, "Single line");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds(), 143_584.0);
        assert_eq!(sub.paragraphs[2].end_time.total_milliseconds(), 207_918.0);
        assert_eq!(sub.paragraphs[2].number, 3);
    }

    #[test]
    fn u108_loads_word_table_quirks() {
        let fixture = "No.\tTimecode\tEr.\tDur.\tSubtitle text\n\n1\t00:02:10:01\t5:02\tFirst line one,\n\t00:02:15:03\t\tfirst line two\n\n2\t00:05:11:23\t1:24\n\t00:05:13:22\t\tSingle line\n\n3 \t00:15:36:04       W         4:15\tWord… marker\n\t00:15:40:19\t\tsecond\n\n4\t01:03:02.13\t2:11\t\n\t01:03:04:24\t\tDot frames\n\n5\t00:00:00:00        W\t\t\n\t00:00:00:00\n";
        let mut sub = Subtitle::empty();
        UnknownSubtitle108
            .load_subtitle(&mut sub, &lines(fixture), "test.txt")
            .expect("the fixture loads");
        assert_eq!(sub.paragraphs.len(), 4);
        assert_eq!(sub.paragraphs[0].text, "First line one,\nfirst line two");
        assert_eq!(sub.paragraphs[1].text, "Single line");
        assert_eq!(sub.paragraphs[2].text, "Word… marker\nsecond");
        assert_eq!(sub.paragraphs[3].text, "Dot frames");
        // Dot frames: 01:03:02.13 -> frame 13 = round(13 * 1001 / 24) = 542 ms.
        assert_eq!(
            sub.paragraphs[3].start_time.total_milliseconds(),
            3_782_542.0
        );
        let minutes = (sub.paragraphs[3].start_time.total_milliseconds() / 60_000.0) as i64 % 60;
        let seconds = (sub.paragraphs[3].start_time.total_milliseconds() / 1_000.0) as i64 % 60;
        assert_eq!(minutes, 3);
        assert_eq!(seconds, 2);
    }

    #[test]
    fn u108_round_trip() {
        let sub = subtitle(&[
            ("One line", 1000.0, 3000.0),
            ("Line one\nLine two", 4000.0, 6000.0),
        ]);
        let text = UnknownSubtitle108
            .to_text(&sub, "test".to_string())
            .expect("the writer");
        assert_eq!(
            text,
            "1\t00:00:01:00\t\n\t00:00:03:00\tOne line\n\t\t\n2\t00:00:04:00\tLine one\n\t00:00:06:00\tLine two\n\t\t\n"
        );
        let mut loaded = Subtitle::empty();
        UnknownSubtitle108
            .load_subtitle(&mut loaded, &lines(&text), "test.txt")
            .expect("the fixture loads");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "One line");
        assert_eq!(loaded.paragraphs[1].text, "Line one\nLine two");
        assert!((loaded.paragraphs[1].start_time.total_milliseconds() - 4000.0).abs() <= 50.0);
    }

    #[test]
    fn u108_word_document_failure() {
        // A .docx-named file with the PK magic but garbage content: the Word
        // check accepts it, the reader fails, and the load reports one error
        // and LoadFailed (the C# counts the error and returns empty).
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.extend(std::iter::repeat(b'x').take(200));
        let temp = TempFile::new("u7-fake.docx", &bytes);
        assert!(is_word_document(&temp.name()));
        let mut sub = Subtitle::empty();
        let error = UnknownSubtitle108
            .load_subtitle(&mut sub, &lines(""), &temp.name())
            .expect_err("the unreadable Word document fails");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(sub.paragraphs.is_empty());
    }

    #[test]
    fn u108_is_mine_rejects_other_shapes() {
        assert!(
            !UnknownSubtitle108.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"), "a.txt")
        );
        assert!(!UnknownSubtitle108.is_mine(&lines(""), "a.txt"));
        assert!(!UnknownSubtitle108.is_mine(&lines("hello\n"), "a.txt"));
    }
}
