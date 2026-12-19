//! SoftNi (`.sub`) reader/writer, in the period and colon clock variants.
//!
//! The C# references are `SoftNiSub.cs` and `SoftNiColonSub.cs` (whose class
//! is `SoftNicolonSub`). A SoftNi file is a `*PART 1*` header, cues whose text
//! lines are followed by one timing line, and a `*`-prefixed trailer:
//!
//! ```text
//! *PART 1*
//! 00:00:00.00\00:00:00.00
//! Hello
//! 00:00:01.00\00:00:02.00
//! *END*
//! ...
//! ```
//!
//! The clock is `hh:mm:ss` plus a two-digit frame field at the C# default
//! 23.976 rate; the period variant separates the frames with `.` and the
//! colon variant with `:`. The reader keeps italics as `[`/`]` markers on disk
//! and turns them back into `<i>`/`</i>` on load; a leading `}` marks a cue
//! shown at the top of the screen (`{\an8}` in the editor).
//!
//! # Documented differences
//!
//! - Line endings are `\n`, not `Environment.NewLine`.
//! - The clock regexes accept ASCII digits only: the C# `\d` also matches
//!   other Unicode decimal digits.
//! - No process-wide settings: frames convert at the C# `DefaultFrameRate`
//!   (23.976) instead of `Configuration.Settings.General.CurrentFrameRate`,
//!   and `*TIMING*` writes that default's rounded rate.
//! - Bounded input: a clock that overflows or leaves
//!   [`TimeCode::MAX_SUPPORTED_TOTAL_MILLIS`] fails to decode (the cue line is
//!   then kept as text, as the C# keeps any non-matching line), and a
//!   negative or out-of-range time is written as zero instead of the C#
//!   negative `TimeSpan` fields.
//! - A load that finds no cue returns [`FormatError::LoadFailed`] instead of
//!   silently producing an empty subtitle.
//! - `HtmlUtil.RemoveHtmlTags`'s italic-repair pass is not ported; the shared
//!   [`crate::text::strip_html_tags`] removes the tags.
//! - The C# error counter can only be raised by an exception, which the strict
//!   clock shape (`dd:dd:ddXdd`) cannot produce; detection is therefore
//!   "at least one cue parsed".

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// The exact NTSC rate the C# `GetFrameForCalculation` uses for 23.976.
const EXACT_FRAME_RATE: f64 = 24_000.0 / 1_001.0;

/// Which separator the frame field follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clock {
    /// `hh:mm:ss.ff` - the C# `SoftNiSub`.
    Period,
    /// `hh:mm:ss:ff` - the C# `SoftNicolonSub`.
    Colon,
}

impl Clock {
    fn separator(self) -> char {
        match self {
            Clock::Period => '.',
            Clock::Colon => ':',
        }
    }
}

/// SoftNi `.sub` with a `.` before the frame field.
#[derive(Debug)]
pub struct SoftNiSub;

/// SoftNi `.sub` with a `:` before the frame field - the C#
/// `SoftNicolonSub`.
#[derive(Debug)]
pub struct SoftNicolonSub;

impl SubtitleFormat for SoftNiSub {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "SoftNi sub"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        !parse(lines, Clock::Period).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load(subtitle, lines, Clock::Period)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(write(subtitle, Clock::Period))
    }
}

impl SubtitleFormat for SoftNicolonSub {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "SoftNi colon sub"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        !parse(lines, Clock::Colon).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load(subtitle, lines, Clock::Colon)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(write(subtitle, Clock::Colon))
    }
}

fn load(subtitle: &mut Subtitle, lines: &[String], clock: Clock) -> Result<(), FormatError> {
    let paragraphs = parse(lines, clock);
    if paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(
            "no SoftNi cue was found".to_string(),
        ));
    }
    subtitle.paragraphs = paragraphs;
    Ok(())
}

/// Read the cues: text lines accumulate until a timing line closes them.
fn parse(lines: &[String], clock: Clock) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut pending = String::new();
    let mut has_cue = false;
    for line in lines {
        if let Some((start, end)) = parse_timing_line(line.trim(), clock) {
            let text = read_text(&pending);
            if !text.is_empty() {
                paragraphs.push(Paragraph::new(0, text, start, end));
            }
            pending.clear();
            has_cue = true;
        } else if !line.trim().is_empty() && !line.starts_with('*') && has_cue {
            // The C# skips blank lines and the `*`-prefixed header/trailer,
            // and keeps any other line as cue text once a cue has begun.
            pending.push_str(line);
            pending.push_str(NEWLINE);
        }
    }
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    paragraphs
}

/// A timing line: two clocks separated by one backslash, each `dd:dd:ddXdd`.
fn parse_timing_line(line: &str, clock: Clock) -> Option<(TimeCode, TimeCode)> {
    let (start, end) = line.split_once('\\')?;
    if end.contains('\\') {
        return None;
    }
    let start = decode_clock(clock_fields(start, clock)?)?;
    let end = decode_clock(clock_fields(end, clock)?)?;
    Some((start, end))
}

/// Split `dd:dd:ddXdd` into its four fields, the C# regex shape.
fn clock_fields(text: &str, clock: Clock) -> Option<[&str; 4]> {
    let bytes = text.as_bytes();
    if bytes.len() != 11
        || bytes[2] != b':'
        || bytes[5] != b':'
        || bytes[8] != clock.separator() as u8
    {
        return None;
    }
    let digit_positions = [0usize, 1, 3, 4, 6, 7, 9, 10];
    if !digit_positions
        .iter()
        .all(|&index| bytes[index].is_ascii_digit())
    {
        return None;
    }
    Some([&text[0..2], &text[3..5], &text[6..8], &text[9..11]])
}

/// The C# `DecodeTimeCodeFramesFourParts` at the default frame rate.
fn decode_clock(parts: [&str; 4]) -> Option<TimeCode> {
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let total_seconds = hours
        .checked_mul(3_600)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(seconds)?;
    let milliseconds =
        total_seconds as f64 * TimeCode::BASE_UNIT + frames_to_milliseconds_max_999(frames as f64);
    if !milliseconds.is_finite() || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(milliseconds))
}

/// The C# writer: one cue's text (with `[`/`]` italics) and its timing line.
fn write(subtitle: &Subtitle, clock: Clock) -> String {
    let mut output = String::new();
    output.push_str("*PART 1*");
    output.push_str(NEWLINE);
    output.push_str(match clock {
        Clock::Period => "00:00:00.00\\00:00:00.00",
        Clock::Colon => "00:00:00:00\\00:00:00:00",
    });
    output.push_str(NEWLINE);
    for paragraph in &subtitle.paragraphs {
        output.push_str(&write_text(&paragraph.text));
        output.push_str(NEWLINE);
        output.push_str(&format_frame_clock(
            &paragraph.start_time,
            clock.separator(),
        ));
        output.push('\\');
        output.push_str(&format_frame_clock(&paragraph.end_time, clock.separator()));
        output.push_str(NEWLINE);
    }
    write_end(&mut output, subtitle);
    write_trailer(&mut output);
    output
}

/// The `*END*` block: a placeholder for an empty subtitle, the last end time
/// (whole second, plus one) otherwise.
fn write_end(output: &mut String, subtitle: &Subtitle) {
    match subtitle.paragraphs.last() {
        None => {
            output.push_str("*END*");
            output.push_str(NEWLINE);
            output.push_str("...........\\...........");
            output.push_str(NEWLINE);
        }
        Some(last) if !last.text.starts_with("*END") => {
            // The C# keeps the period separator here even in the colon
            // variant, so this line does not read back as a timing line.
            let clock = format_frame_clock(
                &TimeCode::new(floor_to_second(
                    last.end_time.total_milliseconds() + 1_000.0,
                )),
                '.',
            );
            output.push_str("*END*");
            output.push_str(NEWLINE);
            output.push_str(&clock);
            output.push('\\');
            output.push_str(&clock);
            output.push_str(NEWLINE);
        }
        Some(_) => {}
    }
}

/// The fixed trailer the C# writer appends.
fn write_trailer(output: &mut String) {
    for line in [
        "*CODE*",
        "0000000000000000",
        "*CAST*",
        "*GENERATOR*",
        "*FONTS*",
        "*READ*",
        "0,300 15,000 130,000 100,000 25,000",
        "*TIMING*",
    ] {
        output.push_str(line);
        output.push_str(NEWLINE);
    }
    output.push_str(&format!("1 {} 0", DEFAULT_FRAME_RATE.round() as i64));
    output.push_str(NEWLINE);
    for line in [
        "*TIMED BACKUP NAME*",
        "C:\\",
        "*FORMAT SAMPLE ÅåÉéÌìÕõÛûÿ*",
        "*READ ADVANCED*",
        "< > 1 1 0,300",
        "*MARKERS*",
    ] {
        output.push_str(line);
        output.push_str(NEWLINE);
    }
}

/// The C# writer's per-paragraph text pass: `{\an8}` becomes a leading `}`
/// marker and italics become `[`/`]` markers.
fn write_text(input: &str) -> String {
    let mut text = input.to_string();
    let mut position_top = false;
    if let Some(rest) = text.strip_prefix("{\\an8}") {
        position_top = true;
        text = rest.to_string();
    }

    let mut line_buffer = String::new();
    let mut next_line_in_italics = false;
    for (index, line) in split_lines(&text).into_iter().enumerate() {
        if index > 0 {
            line_buffer.push_str(NEWLINE);
        }
        let mut temp = line;
        if next_line_in_italics {
            temp = format!("<i>{temp}");
            next_line_in_italics = false;
        }
        if temp.starts_with("<i>") && temp.ends_with("</i>") {
            // A whole italic line is one bracketed marker.
            temp = format!("[{}]", &temp[3..temp.len() - 4]);
        } else if temp.starts_with("<i>") && count_tag(&temp, "<i>") > count_tag(&temp, "</i>") {
            // Italics opened here close on the next line.
            next_line_in_italics = true;
            temp.push(']');
        }
        line_buffer.push_str(&temp);

        // The C# rebuilds and strips the accumulated text on every line.
        text = line_buffer
            .replace("<i>", "[")
            .replace("</i>]", "]")
            .replace("</i>", "]");
        text = strip_html_tags(&text);
    }

    if position_top {
        text.insert(0, '}');
    }
    text
}

/// The C# reader's per-paragraph text pass: `[`/`]` become italics, each line
/// closes what it opened, and the top marker becomes `{\an8}`.
fn read_text(input: &str) -> String {
    let mut text = input.trim().to_string();
    let mut position_top = false;
    if let Some(rest) = text.strip_prefix('}') {
        position_top = true;
        text = rest.to_string();
    }
    text = text.replace('[', "<i>").replace(']', "</i>");

    let mut line_buffer = String::new();
    for (index, line) in split_lines(&text).into_iter().enumerate() {
        if index > 0 {
            line_buffer.push_str(NEWLINE);
        }
        let mut temp = line;
        if count_tag(&temp, "<i>") > count_tag(&temp, "</i>") {
            temp.push_str("</i>");
        }
        line_buffer.push_str(&temp);
    }
    text = line_buffer.replace(&format!("</i>{NEWLINE}<i>"), NEWLINE);

    if position_top {
        text.insert_str(0, "{\\an8}");
    }
    text
}

/// Non-overlapping occurrences, the C# `Utilities.CountTagInText`.
fn count_tag(text: &str, tag: &str) -> usize {
    text.matches(tag).count()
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

/// The C# `TimeCode.ToHHMMSSPeriodFF` (or the same clock with another frame
/// separator): rounds the milliseconds against the exact NTSC rate, carries a
/// rounded-up full frame into the next second, and writes the frame through
/// `MillisecondsToFramesMaxFrameRate`.
fn format_frame_clock(time: &TimeCode, separator: char) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frame_step = TimeCode::BASE_UNIT / EXACT_FRAME_RATE;

    let rounded = (milliseconds as f64 / frame_step).round_ties_even();
    if rounded >= DEFAULT_FRAME_RATE - 0.001 {
        let total_seconds = hours * 3_600 + minutes * 60 + seconds + 1;
        return format!(
            "{:02}:{:02}:{:02}{separator}00",
            total_seconds / 3_600,
            (total_seconds / 60) % 60,
            total_seconds % 60,
        );
    }

    let mut frames = (milliseconds as f64 / frame_step).round();
    if frames >= DEFAULT_FRAME_RATE {
        frames = (DEFAULT_FRAME_RATE - 0.01).trunc();
    }
    format!(
        "{hours:02}:{minutes:02}:{seconds:02}{separator}{:02}",
        frames as i64
    )
}

/// The C# `new TimeCode(x) { Milliseconds = 0 }`: the whole-second part.
fn floor_to_second(total_milliseconds: f64) -> f64 {
    let (hours, minutes, seconds, _) = time_parts(&TimeCode::new(total_milliseconds));
    (hours * 3_600 + minutes * 60 + seconds) as f64 * TimeCode::BASE_UNIT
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
            .load_subtitle(&mut subtitle, &lines(text), "a.sub")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn a_softni_fixture_reads_and_writes_back() {
        let source = "*PART 1*\n\
                      00:00:00.00\\00:00:00.00\n\
                      Hello\n\
                      00:00:01.00\\00:00:02.00\n\
                      Second line\n\
                      00:00:03.00\\00:00:04.00\n\
                      *END*\n\
                      00:00:05.00\\00:00:05.00\n\
                      *CODE*\n\
                      0000000000000000\n\
                      *MARKERS*\n";
        let subtitle = load_with(&SoftNiSub, source);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            2_000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second line");
        assert_eq!(subtitle.paragraphs[1].number, 2);

        let written = SoftNiSub.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("*PART 1*\n00:00:00.00\\00:00:00.00\n"));
        assert!(
            written.contains("Hello\n00:00:01.00\\00:00:02.00\n"),
            "{written}"
        );
        // The last end time is one second later, on a whole second.
        assert!(
            written.contains("*END*\n00:00:05.00\\00:00:05.00\n"),
            "{written}"
        );
        assert!(written.ends_with("*MARKERS*\n"), "{written}");

        let reloaded = load_with(&SoftNiSub, &written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            3_000.0
        );
    }

    #[test]
    fn the_colon_variant_reads_its_own_clock() {
        let source = "*PART 1*\n\
                      00:00:00:00\\00:00:00:00\n\
                      Hello\n\
                      00:00:01:00\\00:00:02:00\n\
                      *END*\n";
        let subtitle = load_with(&SoftNicolonSub, source);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );

        let written = SoftNicolonSub.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.contains("Hello\n00:00:01:00\\00:00:02:00\n"),
            "{written}"
        );
        assert!(
            written.contains("*END*\n00:00:03.00\\00:00:03.00\n"),
            "the C# keeps the period clock in the END line: {written}"
        );

        // The period reader rejects the colon clock.
        assert!(!SoftNiSub.is_mine(&lines(source), "a.sub"));
        assert!(SoftNicolonSub.is_mine(&lines(source), "a.sub"));
    }

    #[test]
    fn frames_convert_at_the_default_rate() {
        // 12 frames at 23.976 is 500.5 ms.
        let subtitle = load_with(
            &SoftNiSub,
            "*PART 1*\n00:00:00.00\\00:00:00.00\nx\n00:00:00.12\\00:00:01.00\n",
        );
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            500.0
        );
        // 00:00:01.00 -> 1000 ms, so the frame field rounds back to 0.
        let written = SoftNiSub.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:00.12\\00:00:01.00"), "{written}");
    }

    #[test]
    fn top_position_and_italics_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "{\\an8}<i>one\ntwo</i>",
            TimeCode::new(1_000.0),
            TimeCode::new(2_000.0),
        ));
        let written = SoftNiSub.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("}[one]\n[two]\n"), "{written}");

        let reloaded = load_with(&SoftNiSub, &written);
        assert_eq!(reloaded.paragraphs[0].text, "{\\an8}<i>one\ntwo</i>");
    }

    #[test]
    fn an_empty_subtitle_writes_the_placeholder_end_block() {
        let written = SoftNiSub
            .to_text(&Subtitle::empty(), String::new())
            .unwrap();
        assert!(
            written.contains("*END*\n...........\\...........\n"),
            "{written}"
        );
    }

    #[test]
    fn an_unrelated_cue_list_is_not_claimed() {
        let srt = [
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!SoftNiSub.is_mine(&srt, "a.srt"));
        assert!(!SoftNicolonSub.is_mine(&srt, "a.srt"));
        assert!(!SoftNiSub.is_mine(&lines("just prose\n"), "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SoftNiSub
                .load_subtitle(&mut subtitle, &srt, "a.srt")
                .is_err()
        );
    }

    #[test]
    fn hostile_input_never_panics() {
        let inputs = [
            "",
            "\\",
            "00:00:00.00\\00:00:00.00\\00:00:00.00",
            "00:00:00.00\\",
            "\\00:00:00.00",
            "99:99:99.99\\99:99:99.99",
            "00:00:00.00\\00:00:00.0",
            "00:00:00.00\\00:00:00.00 ",
            "00:00:00.0٠\\00:00:00.00",
            "*PART 1*",
            "}",
            "[",
            "]",
            "<i>",
            "<i></i>",
            "{\\an8}",
            "{\\an8}<i>open",
            "مرحبا\n00:00:01.00\\00:00:02.00\n<i>one\ntwo</i>",
        ];
        for input in inputs {
            let source_lines: Vec<String> = input.lines().map(str::to_string).collect();
            for format in [&SoftNiSub as &dyn SubtitleFormat, &SoftNicolonSub] {
                let _ = format.is_mine(&source_lines, "hostile.sub");
                let mut subtitle = Subtitle::empty();
                if format
                    .load_subtitle(&mut subtitle, &source_lines, "hostile.sub")
                    .is_ok()
                {
                    let written = format.to_text(&subtitle, "hostile".to_string()).unwrap();
                    let _ = format.load_subtitle(&mut subtitle, &lines(&written), "hostile.sub");
                }
            }
        }
    }

    #[test]
    fn a_hostile_time_is_written_as_zero() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "x",
            TimeCode::new(-5_000.0),
            TimeCode::new(f64::INFINITY),
        ));
        let written = SoftNiSub.to_text(&subtitle, String::new()).unwrap();
        assert!(
            written.contains("x\n00:00:00.00\\00:00:00.00\n"),
            "{written}"
        );
    }
}
