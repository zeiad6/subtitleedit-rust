//! LRC variants: 3-digit milliseconds and no-end-time (`.lrc`) readers/writers.
//!
//! The C# references are `Lrc3DigitsMs.cs` and `LrcNoEndTime.cs`. Both are
//! lyric formats shaped like `Lrc`: a time code at the start of a line,
//! `[mm:ss.xx]text`, header tags (`[ti:]`, `[ar:]`, ...) and an optional
//! `[offset:]`. `Lrc3DigitsMs` reads and writes a three-digit millisecond
//! fraction and writes an explicit end marker when the next cue starts more
//! than 100 ms after this one ends. `LrcNoEndTime` is the two-digit hundredths
//! variant that writes only start lines; its detection requires the
//! `Subtitle Edit - LRC No End Time` marker its writer emits.
//!
//! LRC has no duration field, so the reader derives each end time from the
//! next cue (24 ms gap, 8000 ms display ceiling) or from reading speed.
//!
//! # Documented differences
//!
//! - Line endings are `\n`, not `Environment.NewLine`.
//! - Time-code digits are ASCII only: the C# regexes use `\d`, which also
//!   matches other Unicode decimal digits that .NET's integer parser rejects.
//! - No process-wide settings: the 24 ms gap, the 8000 ms ceiling and the
//!   15 characters-per-second default are the C# defaults, not the editor's
//!   current configuration.
//! - Bounded input: a time code that overflows or leaves
//!   [`TimeCode::MAX_SUPPORTED_TOTAL_MILLIS`] counts as an error instead of
//!   being stored, an `[offset:]` that is not finite is ignored, and applying
//!   an offset clamps to the supported range instead of going negative or
//!   infinite.
//! - `Utilities.AutoBreakLine` is not ported (as in the `lrc` and `tmplayer`
//!   modules): the lyric text is kept as read.
//! - The multi-time-code pass and `GetTextAfterTimeCodes` consume the matched
//!   `[mm:ss.xx]` token instead of the C# fixed 10/11-character slices, which
//!   assume a two-digit minute and can throw on a short line.
//! - `Lrc3DigitsMs.IsMine` also rejects files claimed by `UnknownSubtitle33`
//!   and `UnknownSubtitle36`; those formats are not ported in this crate, so
//!   those two guards are omitted. The TMPlayer, Lrc and LrcNoEndTime guards
//!   are ported.
//! - `[offset:]` is parsed after removing thousands separators rather than
//!   with `NumberStyles.AllowThousands`.
//! - A load that finds no cue returns [`FormatError::LoadFailed`] instead of
//!   silently producing an empty subtitle.
//! - The C# `LrcNoEndTime` repeats an unreachable `else if` branch; the port
//!   keeps its effect once.

use core::{Paragraph, Subtitle, TimeCode};

use crate::lrc::Lrc;
use crate::text::{
    NEWLINE, is_integer, optimal_display_milliseconds, split_lines, strip_html_tags,
};
use crate::tmplayer::TmPlayer;
use crate::{FormatError, SubtitleFormat};

/// The marker `LrcNoEndTime.IsMine` requires and its writer emits by default.
const BY_SE_TEXT: &str = "Subtitle Edit - LRC No End Time";

/// The C# `MinimumMillisecondsBetweenLines` default.
const MINIMUM_GAP: f64 = 24.0;

/// The C# `SubtitleMaximumDisplayMilliseconds` default.
const MAXIMUM_DISPLAY: f64 = 8_000.0;

/// The C# `SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

/// The reading speed `Lrc3DigitsMs` passes to the display-time estimate.
const THREE_DIGITS_CPS: f64 = 16.0;

/// The extra display time the last `Lrc3DigitsMs` cue gets.
const LAST_CUE_PADDING: f64 = 1_500.0;

/// The gap before the writer adds an explicit end marker.
const END_MARKER_GAP: f64 = 100.0;

/// Which C# class a shared code path is serving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LrcVariant {
    /// `[mm:ss.xxx]` - the C# `Lrc3DigitsMs`.
    ThreeDigitsMs,
    /// `[mm:ss.xx]` - the C# `LrcNoEndTime`.
    NoEndTime,
}

impl LrcVariant {
    fn fraction_digits(self) -> usize {
        match self {
            LrcVariant::ThreeDigitsMs => 3,
            LrcVariant::NoEndTime => 2,
        }
    }

    /// Hundredths are ten milliseconds each.
    fn fraction_multiplier(self) -> i64 {
        match self {
            LrcVariant::ThreeDigitsMs => 1,
            LrcVariant::NoEndTime => 10,
        }
    }

    fn software(self) -> &'static str {
        match self {
            LrcVariant::ThreeDigitsMs => "Subtitle Edit",
            LrcVariant::NoEndTime => BY_SE_TEXT,
        }
    }
}

/// LRC lyrics with a three-digit millisecond fraction.
#[derive(Debug)]
pub struct Lrc3DigitsMs;

/// LRC lyrics with two-digit hundredths and no end markers.
#[derive(Debug)]
pub struct LrcNoEndTime;

impl SubtitleFormat for Lrc3DigitsMs {
    fn extension(&self) -> &str {
        "lrc"
    }

    fn name(&self) -> &str {
        "LRC Lyrics ms"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let parsed = parse(lines, LrcVariant::ThreeDigitsMs);
        if !parsed.paragraphs.is_empty() && all_start_with_number(&parsed.paragraphs) {
            return false;
        }
        parsed.paragraphs.len() > parsed.errors
            && !TmPlayer.is_mine(lines, "")
            && !Lrc.is_mine(lines, "")
            && !LrcNoEndTime.is_mine(lines, "")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load(subtitle, lines, LrcVariant::ThreeDigitsMs)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Ok(write_three_digits(subtitle, &title))
    }
}

impl SubtitleFormat for LrcNoEndTime {
    fn extension(&self) -> &str {
        "lrc"
    }

    fn name(&self) -> &str {
        "LRC Lyrics, no end time"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined: String = lines.concat();
        if !joined.contains(BY_SE_TEXT) {
            return false;
        }
        let parsed = parse(lines, LrcVariant::NoEndTime);
        if !parsed.paragraphs.is_empty() && all_start_with_number(&parsed.paragraphs) {
            return false;
        }
        parsed.paragraphs.len() > parsed.errors && !TmPlayer.is_mine(lines, "")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load(subtitle, lines, LrcVariant::NoEndTime)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Ok(write_no_end_time(subtitle, &title))
    }
}

/// What one pass over the lines found.
struct Parsed {
    paragraphs: Vec<Paragraph>,
    header: String,
    errors: usize,
}

fn load(subtitle: &mut Subtitle, lines: &[String], variant: LrcVariant) -> Result<(), FormatError> {
    let parsed = parse(lines, variant);
    if parsed.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "{} lines were not an LRC cue",
            parsed.errors
        )));
    }
    subtitle.paragraphs = parsed.paragraphs;
    subtitle.header = parsed.header;
    Ok(())
}

/// True when every cue text begins with a two-character integer - the shape of
/// a frame-based text format, not lyrics.
fn all_start_with_number(paragraphs: &[Paragraph]) -> bool {
    paragraphs.iter().all(|paragraph| {
        if paragraph.text.chars().count() <= 1 {
            return true;
        }
        let prefix: String = paragraph.text.chars().take(2).collect();
        is_integer(&prefix)
    })
}

fn parse(lines: &[String], variant: LrcVariant) -> Parsed {
    let digits = variant.fraction_digits();
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut header = String::new();
    let mut errors = 0usize;
    let mut offset = 0.0f64;

    for line in lines {
        if line.starts_with('[')
            && let Some(parts) = time_code_text(line, digits)
        {
            match clock_milliseconds(&parts, variant.fraction_multiplier()) {
                Some(start) => {
                    let text = bracket_text(line);
                    paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start),
                        TimeCode::new(0.0),
                    ));
                }
                None => errors += 1,
            }
        } else if is_header_line(line, variant) {
            if paragraphs.is_empty() {
                push_header(&mut header, line);
            }
        } else if line.starts_with("[offset:") {
            if let Some(value) = parse_offset(line) {
                offset = value;
            }
        } else if !line.trim().is_empty() {
            if paragraphs.is_empty() {
                push_header(&mut header, line);
            }
            errors += 1;
        } else if paragraphs.is_empty() {
            push_header(&mut header, line);
        }
    }

    // A line may carry several time codes; the C# splits the extra ones out of
    // the first cue's text into cues of their own.
    let initial = paragraphs.len();
    for index in 0..initial {
        while let Some(parts) = time_code_text(&paragraphs[index].text, digits) {
            let parsed_start = clock_milliseconds(&parts, variant.fraction_multiplier());
            let close = paragraphs[index].text.find(']').unwrap_or(0);
            paragraphs[index].text = paragraphs[index].text[close + 1..].trim().to_string();
            match parsed_start {
                Some(start) => {
                    let text = text_after_time_codes(&paragraphs[index].text, digits);
                    paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start),
                        TimeCode::new(0.0),
                    ));
                }
                None => errors += 1,
            }
        }
    }

    match variant {
        LrcVariant::ThreeDigitsMs => {
            // The C# order: sort, derive ends, drop empty lines, renumber,
            // then shift both times by the offset.
            sort_paragraphs(&mut paragraphs);
            assign_end_times(&mut paragraphs, false);
            remove_empty_lines(&mut paragraphs);
            shift(&mut paragraphs, offset, true);
        }
        LrcVariant::NoEndTime => {
            // Here the offset moves only the start times, before the ends are
            // derived from them.
            sort_paragraphs(&mut paragraphs);
            remove_empty_lines(&mut paragraphs);
            shift(&mut paragraphs, offset, false);
            assign_end_times(&mut paragraphs, true);
        }
    }

    Parsed {
        paragraphs,
        header,
        errors,
    }
}

fn push_header(header: &mut String, line: &str) {
    header.push_str(line);
    header.push_str(NEWLINE);
}

/// The header-tag lines the C# reader keeps in `subtitle.Header`.
fn is_header_line(line: &str, variant: LrcVariant) -> bool {
    const TAGS: [&str; 8] = [
        "[ar:", "[id:", "[al:", "[ti:", "[au:", "[length:", "[by:", "[ve:",
    ];
    TAGS.iter().any(|tag| line.starts_with(tag))
        || (variant == LrcVariant::ThreeDigitsMs && line.starts_with("[re:"))
}

/// The four time-code fields of a `[mm:ss.xx]` line, when the shape matches.
struct TimeCodeText<'a> {
    minutes: &'a str,
    seconds: &'a str,
    fraction: &'a str,
}

fn time_code_text(line: &str, fraction_digits: usize) -> Option<TimeCodeText<'_>> {
    let rest = line.strip_prefix('[')?;
    let close = rest.find(']')?;
    let inside = &rest[..close];
    let (minutes, after_minutes) = inside.split_once(':')?;
    let (seconds, fraction) = after_minutes.split_once('.')?;
    if minutes.is_empty() || !minutes.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if seconds.len() != 2 || !seconds.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if fraction.len() != fraction_digits || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(TimeCodeText {
        minutes,
        seconds,
        fraction,
    })
}

/// The C# `new TimeCode(0, minutes, seconds, milliseconds)` with the fraction
/// scaled to milliseconds, bounded by the supported range.
fn clock_milliseconds(parts: &TimeCodeText<'_>, fraction_multiplier: i64) -> Option<f64> {
    let minutes: i64 = parts.minutes.parse().ok()?;
    let seconds: i64 = parts.seconds.parse().ok()?;
    let fraction: i64 = parts.fraction.parse().ok()?;
    let milliseconds = fraction.checked_mul(fraction_multiplier)?;
    let total = minutes
        .checked_mul(60_000)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(milliseconds)?;
    let total = total as f64;
    if !total.is_finite() || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(total)
}

/// The text after the leading `]`, with the C# trim / `TrimStart(']')` / trim.
fn bracket_text(line: &str) -> String {
    let close = line.find(']').unwrap_or(0);
    line[close..]
        .trim()
        .trim_start_matches(']')
        .trim()
        .to_string()
}

/// Strip further leading time codes from a cue text, the C#
/// `GetTextAfterTimeCodes`.
fn text_after_time_codes(text: &str, fraction_digits: usize) -> String {
    let mut text = text;
    while time_code_text(text, fraction_digits).is_some() {
        let close = text.find(']').unwrap_or(0);
        text = text[close + 1..].trim();
    }
    text.to_string()
}

/// Parse `[offset:]` the way the C# does: strip the tag, the closing bracket,
/// quotes and spaces, then parse the invariant number.
fn parse_offset(line: &str) -> Option<f64> {
    let value = line.replace("[offset:", "").replace([']', '\'', ' '], "");
    let parsed = value.replace(',', "").parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

/// Stable sort by start time, then paragraph number - the C#
/// `Subtitle.Sort(SubtitleSortCriteria.StartTime)`.
fn sort_paragraphs(paragraphs: &mut [Paragraph]) {
    paragraphs.sort_by(|left, right| {
        left.start_time
            .total_milliseconds()
            .total_cmp(&right.start_time.total_milliseconds())
            .then(left.number.cmp(&right.number))
    });
}

/// Drop paragraphs whose text is only white space or control characters, then
/// renumber from one - the C# `Subtitle.RemoveEmptyLines` + `Renumber`.
fn remove_empty_lines(paragraphs: &mut Vec<Paragraph>) {
    paragraphs.retain(|paragraph| {
        !paragraph
            .text
            .chars()
            .all(|character| character.is_whitespace() || character.is_control())
    });
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// Add the `[offset:]` to the cue times, clamped to the supported range.
fn shift(paragraphs: &mut [Paragraph], offset: f64, shift_end: bool) {
    if offset.abs() <= 0.01 {
        return;
    }
    let shift_one = |time: TimeCode| {
        TimeCode::new(
            (time.total_milliseconds() + offset).clamp(0.0, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS),
        )
    };
    for paragraph in paragraphs.iter_mut() {
        paragraph.start_time = shift_one(paragraph.start_time);
        if shift_end {
            paragraph.end_time = shift_one(paragraph.end_time);
        }
    }
}

/// Derive each cue's end time.
///
/// `no_end_time` selects the `LrcNoEndTime` rules (only cues without a next
/// cue get an estimated time, and the max-time sentinel is respected); the
/// `Lrc3DigitsMs` rules cap an over-long cue and pad the last one.
fn assign_end_times(paragraphs: &mut [Paragraph], no_end_time: bool) {
    for index in 0..paragraphs.len() {
        let start = paragraphs[index].start_time.total_milliseconds();
        let text = paragraphs[index].text.clone();
        let next = paragraphs.get(index + 1).map(|next| {
            (
                next.start_time.total_milliseconds(),
                next.start_time.is_max_time(),
            )
        });

        if no_end_time {
            let mut with_mark = text;
            with_mark.push('!');
            match next {
                Some((next_start, next_is_max))
                    if !paragraphs[index].start_time.is_max_time() && !next_is_max =>
                {
                    let mut end = next_start - MINIMUM_GAP;
                    if end - start > MAXIMUM_DISPLAY {
                        end = start + optimal_display_milliseconds(&with_mark, OPTIMAL_CPS);
                    }
                    paragraphs[index].end_time = TimeCode::new(end);
                }
                None => {
                    paragraphs[index].end_time = TimeCode::new(
                        start + optimal_display_milliseconds(&with_mark, OPTIMAL_CPS),
                    );
                }
                Some(_) => {}
            }
        } else {
            let end = match next {
                Some((next_start, _)) => {
                    let mut end = if paragraphs[index + 1].text.is_empty() {
                        next_start
                    } else {
                        next_start - MINIMUM_GAP
                    };
                    if end - start > MAXIMUM_DISPLAY {
                        end = start + MAXIMUM_DISPLAY;
                    }
                    end
                }
                None => {
                    start + optimal_display_milliseconds(&text, THREE_DIGITS_CPS) + LAST_CUE_PADDING
                }
            };
            paragraphs[index].end_time = TimeCode::new(end);
        }
    }
}

/// The header to write: the tag lines already in the subtitle, except
/// `[offset:]` because the reader has already applied it - the C#
/// `Lrc.GetHeaderOrDefault`.
fn header_or_default(header: &str, title: &str, software: &str) -> String {
    let mut output = String::new();
    for line in split_lines(header) {
        let trimmed = line.trim();
        if is_header_tag(trimmed) && !trimmed.starts_with("[offset:") {
            output.push_str(trimmed);
            output.push_str(NEWLINE);
        }
    }
    if !output.is_empty() {
        return output;
    }
    if !title.is_empty() {
        output.push_str(&format!("[ti:{}]{NEWLINE}", title.replace(['[', ']'], "")));
    }
    output.push_str(&format!("[re: {software}]{NEWLINE}"));
    output.push_str(&format!("[ve: {}]{NEWLINE}", env!("CARGO_PKG_VERSION")));
    output
}

/// The C# `RegexHeaderTag`: `^\[[A-Za-z]+:.*\]$`.
fn is_header_tag(line: &str) -> bool {
    let Some(inside) = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return false;
    };
    let Some((key, _)) = inside.split_once(':') else {
        return false;
    };
    !key.is_empty() && key.chars().all(|character| character.is_ascii_alphabetic())
}

/// The C# `Lrc3DigitsMs.ToText`.
fn write_three_digits(subtitle: &Subtitle, title: &str) -> String {
    let mut output = header_or_default(
        &subtitle.header,
        title,
        LrcVariant::ThreeDigitsMs.software(),
    );
    output.push_str(NEWLINE);
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let text = strip_html_tags(&paragraph.text).replace(NEWLINE, " ");
        output.push_str(&three_digits_clock(&paragraph.start_time));
        output.push_str(&text);
        output.push_str(NEWLINE);

        let next = subtitle.paragraphs.get(index + 1);
        if next.is_none_or(|next| {
            next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds()
                > END_MARKER_GAP
        }) {
            output.push_str(&three_digits_clock(&paragraph.end_time));
            output.push_str(NEWLINE);
        }
    }
    output.trim().to_string()
}

/// The C# `LrcNoEndTime.ToText`: start lines only.
fn write_no_end_time(subtitle: &Subtitle, title: &str) -> String {
    let mut output = header_or_default(&subtitle.header, title, LrcVariant::NoEndTime.software());
    output.push_str(NEWLINE);
    for paragraph in &subtitle.paragraphs {
        let text = strip_html_tags(&paragraph.text).replace(NEWLINE, " ");
        output.push_str(&hundredths_clock(&paragraph.start_time));
        output.push_str(&text);
        output.push_str(NEWLINE);
    }
    output.trim().to_string()
}

/// `[mm:ss.xxx]` from the `TimeCode` components.
fn three_digits_clock(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    format!(
        "[{:02}:{:02}.{:03}]",
        hours * 60 + minutes,
        seconds,
        milliseconds
    )
}

/// `[mm:ss.xx]` from the `TimeCode` components, carrying a fraction that rounds
/// to a full hundredth into the next second.
fn hundredths_clock(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let mut total = (hours * 3_600 + minutes * 60 + seconds) * 1_000;
    let mut fraction = (milliseconds as f64 / 10.0).round_ties_even() as i64;
    if fraction >= 100 {
        total += 1_000;
        fraction = 0;
    }
    format!(
        "[{:02}:{:02}.{:02}]",
        total / 60_000,
        total / 1_000 % 60,
        fraction
    )
}

/// The whole-clock components the C# reads through `TimeCode.TimeSpan`: total
/// hours (days folded in), minutes, seconds and milliseconds.
///
/// `TimeSpan` is zero outside the supported range and its fields go negative
/// for a negative time; this port returns zero for both.
fn time_parts(time: &TimeCode) -> (i64, i64, i64, i64) {
    let total = time.total_milliseconds();
    if !total.is_finite() || !(0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        return (0, 0, 0, 0);
    }
    // TimeSpan.FromMilliseconds rounds to a tick (100 ns); round only the
    // fraction so a huge total keeps its exact integer part.
    let whole = total.trunc();
    let fraction = ((total - whole) * 10_000.0).round() / 10_000.0;
    let total = whole + fraction;
    let milliseconds = (total % 1_000.0) as i64;
    let total_seconds = (total / 1_000.0) as i64;
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let hours = total_minutes / 60;
    (hours, minutes, seconds, milliseconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load_with(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "a.lrc")
            .expect("the fixture loads");
        subtitle
    }

    const THREE_DIGITS_FIXTURE: &str = "[ti:Song]\n\
        [00:01.500]First line\n\
        [00:04.000]\n\
        [00:05.250]Second line\n\
        [00:09.000]\n";

    #[test]
    fn a_three_digit_fixture_reads_and_writes_back() {
        let subtitle = load_with(&Lrc3DigitsMs, THREE_DIGITS_FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second line");
        assert!(subtitle.header.contains("[ti:Song]"));

        let written = Lrc3DigitsMs.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("[ti:Song]\n\n[00:01.500]First line\n"));
        assert!(written.contains("[00:05.250]Second line\n"));
        // The last cue's marker closes the document (the writer trims).
        assert!(written.ends_with("[00:09.000]"), "{written}");

        let reloaded = load_with(&Lrc3DigitsMs, &written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            5_250.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            9_000.0
        );
    }

    #[test]
    fn a_line_with_several_time_codes_becomes_several_cues() {
        let subtitle = load_with(
            &Lrc3DigitsMs,
            "[00:01.000][00:02.000][00:03.000]same words\n",
        );
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert!(subtitle.paragraphs.iter().all(|p| p.text == "same words"));
        assert_eq!(
            subtitle.paragraphs[2].start_time.total_milliseconds(),
            3_000.0
        );
    }

    #[test]
    fn an_offset_moves_the_times_and_is_not_written_back() {
        let subtitle = load_with(&Lrc3DigitsMs, "[offset:-500]\n[00:10.000]shifted\n");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            9_500.0
        );
        let written = Lrc3DigitsMs.to_text(&subtitle, String::new()).unwrap();
        assert!(!written.contains("[offset:"));
        assert!(written.contains("[00:09.500]shifted"), "{written}");
    }

    #[test]
    fn a_no_end_time_fixture_reads_and_writes() {
        let source = "[re: Subtitle Edit - LRC No End Time]\n\
                      [00:01.00]First line\n\
                      [00:04.00]Second line\n";
        assert!(LrcNoEndTime.is_mine(&lines(source), "a.lrc"));
        let subtitle = load_with(&LrcNoEndTime, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_976.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            4_000.0 + optimal_display_milliseconds("Second line!", OPTIMAL_CPS)
        );

        let written = LrcNoEndTime.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.starts_with("[re: Subtitle Edit - LRC No End Time]\n"),
            "{written}"
        );
        assert!(written.contains("[00:01.00]First line\n"), "{written}");
        assert!(written.contains("[00:04.00]Second line"), "{written}");

        let reloaded = load_with(&LrcNoEndTime, &written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            4_000.0
        );
    }

    #[test]
    fn a_no_end_time_file_needs_its_marker() {
        let plain = "[00:01.00]First line\n[00:04.00]Second line\n";
        assert!(!LrcNoEndTime.is_mine(&lines(plain), "a.lrc"));
        // One cue and one unparsed header line is not enough (the C#
        // `paragraphs > errors` rule counts the `[re:]` line as an error).
        let one_cue = "[re: Subtitle Edit - LRC No End Time]\n[00:01.00]only\n";
        assert!(!LrcNoEndTime.is_mine(&lines(one_cue), "a.lrc"));
    }

    #[test]
    fn a_hundredth_fraction_carries_into_the_next_second() {
        // 999 ms rounds to 100 hundredths, which the C# carries.
        assert_eq!(hundredths_clock(&TimeCode::new(1_999.0)), "[00:02.00]");
        assert_eq!(hundredths_clock(&TimeCode::new(1_000.0)), "[00:01.00]");
        assert_eq!(hundredths_clock(&TimeCode::new(65_432.0)), "[01:05.43]");
    }

    #[test]
    fn detection_separates_the_variants() {
        assert!(Lrc3DigitsMs.is_mine(&lines(THREE_DIGITS_FIXTURE), "a.lrc"));
        assert!(!LrcNoEndTime.is_mine(&lines(THREE_DIGITS_FIXTURE), "a.lrc"));
        // A two-digit file is the plain Lrc's, not the three-digit variant's.
        let two_digits = "[00:01.00]one\n[00:02.00]two\n";
        assert!(!Lrc3DigitsMs.is_mine(&lines(two_digits), "a.lrc"));
        // A frame-based text format is not lyrics.
        let numbered = "[00:01.000]12 hello\n[00:02.000]34 world\n";
        assert!(!Lrc3DigitsMs.is_mine(&lines(numbered), "a.lrc"));
    }

    #[test]
    fn hostile_input_never_panics() {
        let inputs = [
            "",
            "[",
            "[]",
            "[00:01.000",
            "[00:01.000]",
            "[00:01.000][00:02.000",
            "[1:05.999]short minutes\n[1:06.999]again\n",
            "[9223372036854775807:00.000]huge\n",
            "[999999999999999999999999:00.000]huge\n",
            "[offset:NaN]\n[00:01.000]x\n",
            "[offset:1e300]\n[00:01.000]x\n",
            "[offset:-1e300]\n[00:01.000]x\n",
            "[offset:1,234.5]\n[00:01.000]x\n",
            "[offset:'-250']\n[00:01.000]x\n",
            "[ar:Artist]\n[ti:Title]\n\n[00:01.000]x\n[00:02.000]\n",
            "[re: Subtitle Edit - LRC No End Time]\n[00:01.00]x\n[00:02.00]y\n",
            "[re: Subtitle Edit - LRC No End Time]\n[1:05.99]short\n[00:02.00]y\n",
            "مرحبا\n[00:01.000]<b>bold</b>\n",
            "[00:01.000]<i>unclosed\n",
        ];
        for input in inputs {
            let source_lines: Vec<String> = input.lines().map(str::to_string).collect();
            for format in [&Lrc3DigitsMs as &dyn SubtitleFormat, &LrcNoEndTime] {
                let _ = format.is_mine(&source_lines, "hostile.lrc");
                let mut subtitle = Subtitle::empty();
                if format
                    .load_subtitle(&mut subtitle, &source_lines, "hostile.lrc")
                    .is_ok()
                {
                    let written = format.to_text(&subtitle, "hostile".to_string()).unwrap();
                    let _ = format.load_subtitle(&mut subtitle, &lines(&written), "hostile.lrc");
                }
            }
        }
    }

    #[test]
    fn an_absurd_offset_stays_inside_the_supported_range() {
        let subtitle = load_with(
            &Lrc3DigitsMs,
            "[offset:1e300]\n[00:01.000]one\n[00:02.000]two\n",
        );
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds();
            assert!(start.is_finite());
            assert_eq!(start, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
        }
    }
}
