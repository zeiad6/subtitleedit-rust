//! Avid location markers (`.txt`) reader/writer.
//!
//! The C# reference is `AvidLocationMarkers.cs`. A marker is one line:
//!
//! ```text
//!     00:00:04:11    A1      black    Chapter one
//! ```
//!
//! that is a leading tab, a `hh:mm:ss:ff` clock at the C# default 23.976 rate, a
//! tab, a track code (`[A-Z]\d`), a tab, a three-to-eight-letter colour, a tab,
//! and the marker text. The writer emits an extra `start` line before the first
//! marker, and every marker gets the track `A1` and the colour `black`.
//!
//! A marker is a point, so the reader gives every cue the same start and end
//! time and then applies the short-display-time repair the C# reader runs
//! (`FixShortDisplayTimes` with the default settings: a minimum display time of
//! 1000 ms and 24 ms between lines).
//!
//! Registered as `FormatId::new("Avid Loc Markers", "txt")`.
//!
//! # Documented differences
//!
//! - The C# reader runs `Utilities.AutoBreakLine` over the marker text, which
//!   rebalances a line longer than the configured 43-character maximum. This
//!   port keeps the text as read: rebalancing is a presentation choice made
//!   from editor settings, not part of the file syntax.
//! - The short-display-time repair is the first branch of the C# fix only
//!   (extend to the minimum display time, or take what the gap to the next
//!   marker allows). The C# characters-per-second pass and the start-time move
//!   variants are not ported; the latter is off by default.
//! - The C# `FixShortDisplayTimes` is an editor fix with callbacks and logging;
//!   the port applies it silently, as the C# format reader does with
//!   `EmptyFixCallback`.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate` used by both directions.
const FRAME_RATE: f64 = 23.976;
/// The C# `GeneralSettings.SubtitleMinimumDisplayMilliseconds`.
const MINIMUM_DISPLAY_MILLISECONDS: f64 = 1000.0;
/// The C# `GeneralSettings.MinimumMillisecondsBetweenLines`.
const MINIMUM_MILLISECONDS_BETWEEN_LINES: f64 = 24.0;
/// The track code the C# writer emits.
const TRACK: &str = "A1";
/// The colour the C# writer emits.
const COLOR: &str = "black";

/// Avid location markers (`.txt`).
#[derive(Debug)]
pub struct AvidLocationMarkers;

impl AvidLocationMarkers {
    /// The cue a marker line carries, when it has the C# shape.
    ///
    /// Returns the marker time (start and end are the same point) and the text.
    fn parse_marker(line: &str) -> Option<(TimeCode, &str)> {
        let mut fields = line.splitn(5, '\t');
        let leading = fields.next()?;
        let clock = fields.next()?;
        let track = fields.next()?;
        let color = fields.next()?;
        let text = fields.next()?;
        if !leading.is_empty() {
            return None;
        }
        if !is_track_code(track) || !is_color(color) {
            return None;
        }
        let time = Self::parse_clock(clock)?;
        Some((time, text.trim()))
    }

    /// One `hh:mm:ss:ff` clock at the default frame rate.
    fn parse_clock(text: &str) -> Option<TimeCode> {
        let bytes = text.as_bytes();
        if bytes.len() != 11
            || bytes[2] != b':'
            || bytes[5] != b':'
            || bytes[8] != b':'
            || !bytes[0..2].iter().all(u8::is_ascii_digit)
            || !bytes[3..5].iter().all(u8::is_ascii_digit)
            || !bytes[6..8].iter().all(u8::is_ascii_digit)
            || !bytes[9..11].iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        let hours: i64 = text.get(0..2)?.parse().ok()?;
        let minutes: i64 = text.get(3..5)?.parse().ok()?;
        let seconds: i64 = text.get(6..8)?.parse().ok()?;
        let frames: i64 = text.get(9..11)?.parse().ok()?;
        let total = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(frames_to_milliseconds_max_999(frames as f64) as i64)?;
        if (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&(total as f64)) {
            Some(TimeCode::new(total as f64))
        } else {
            None
        }
    }

    /// The C# `TimeCode.ToHHMMSSFF`, including its carry into the next second.
    fn format_clock(time: &TimeCode) -> String {
        let (mut hours, mut minutes, mut seconds, milliseconds) = split_clock(time);
        let mut frames = (milliseconds / (1_000.0 / FRAME_RATE)).round() as i64;
        if frames as f64 >= FRAME_RATE - 0.001 {
            frames = 0;
            seconds += 1;
            if seconds == 60 {
                seconds = 0;
                minutes += 1;
                if minutes == 60 {
                    minutes = 0;
                    hours += 1;
                }
            }
        }
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
    }

    /// The part of the C# `FixShortDisplayTimes` a marker list needs.
    ///
    /// A marker has no duration of its own, so the reader has to invent one.
    fn repair_short_display_times(subtitle: &mut Subtitle) {
        let count = subtitle.paragraphs.len();
        for index in 0..count {
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            let end = subtitle.paragraphs[index].end_time.total_milliseconds();
            if end - start >= MINIMUM_DISPLAY_MILLISECONDS {
                continue;
            }
            let next_start = subtitle
                .paragraphs
                .get(index + 1)
                .map(|paragraph| paragraph.start_time.total_milliseconds());
            let Some(extended) = (match next_start {
                // Nothing follows, or there is room for the full minimum.
                None => Some(start + MINIMUM_DISPLAY_MILLISECONDS),
                Some(next)
                    if start
                        + MINIMUM_DISPLAY_MILLISECONDS
                        + MINIMUM_MILLISECONDS_BETWEEN_LINES
                        < next =>
                {
                    Some(start + MINIMUM_DISPLAY_MILLISECONDS)
                }
                // Take whatever the gap allows.
                Some(next) => {
                    let gap_end = next - MINIMUM_MILLISECONDS_BETWEEN_LINES;
                    (gap_end > end).then_some(gap_end)
                }
            }) else {
                continue;
            };
            let extended = extended.min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
            subtitle.paragraphs[index].end_time.total_milliseconds = extended;
        }
    }
}

impl SubtitleFormat for AvidLocationMarkers {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Avid Loc Markers"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| Self::parse_marker(line).is_some_and(|(_, text)| !text.is_empty()))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut errors = 0usize;
        for raw in lines {
            let line = raw.trim_end();
            let Some((start, text)) = Self::parse_marker(line) else {
                continue;
            };
            if text.is_empty() {
                errors += 1;
                continue;
            }
            if text_is_only_time_code_characters(text) {
                errors += 1;
            }
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, start));
        }
        Self::repair_short_display_times(subtitle);

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Avid location marker"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&unbreak_line(&paragraph.text));
            if index == 0 {
                output.push_str(&format!(
                    "\t{}\tstart",
                    Self::format_clock(&paragraph.start_time)
                ));
                output.push_str(NEWLINE);
            }
            output.push_str(&format!(
                "\t{}\t{}\t{}\t{}",
                Self::format_clock(&paragraph.start_time),
                TRACK,
                COLOR,
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// `[A-Z]\d`, the C# track code field.
fn is_track_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_uppercase() && bytes[1].is_ascii_digit()
}

/// `[a-z]{3,8}`, the C# colour field.
fn is_color(text: &str) -> bool {
    (3..=8).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_lowercase())
}

/// The C# `IsOnlyCharsOrWhiteSpace` over the time-code character set.
fn text_is_only_time_code_characters(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ':' || c == ',' || c.is_whitespace())
}

/// The C# `Utilities.UnbreakLine`: one line of text, extra spaces collapsed and
/// adjacent closing/opening tags of the same kind dropped.
fn unbreak_line(text: &str) -> String {
    let joined = crate::text::split_lines(text).join(" ");
    let mut single = String::with_capacity(joined.len());
    let mut previous_space = false;
    for character in joined.chars() {
        if character == ' ' {
            if previous_space {
                continue;
            }
            previous_space = true;
        } else {
            previous_space = false;
        }
        single.push(character);
    }
    for pattern in [
        "</i> <i>", "</i><i>", "</b> <b>", "</b><b>", "</u> <u>", "</u><u>",
    ] {
        single = single.replace(pattern, " ");
    }
    single
}

/// Split a time into whole hours, minutes, seconds and milliseconds.
fn split_clock(time: &TimeCode) -> (i64, i64, i64, f64) {
    // TimeCode.TimeSpan rounds to a tick before the components are read.
    let total = (time.total_milliseconds().max(0.0) * 10_000.0).round() / 10_000.0;
    let total = total.trunc();
    let hours = (total / 3_600_000.0) as i64;
    let minutes = ((total / 60_000.0) as i64) % 60;
    let seconds = ((total / 1_000.0) as i64) % 60;
    let milliseconds = total - ((total / 1_000.0) as i64) as f64 * 1_000.0;
    (hours, minutes, seconds, milliseconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn load(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        AvidLocationMarkers
            .load_subtitle(&mut subtitle, &lines, "markers.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn a_marker_list_loads_with_the_short_display_time_repaired() {
        let source = "\t00:00:00:00\tA1\tblack\tIntro\n\
                      \t00:00:01:11\tA1\tblack\tThe argument\n\
                      \t00:00:02:11\tA1\tblack\tProof\n";
        let reloaded = load(source);
        assert_eq!(reloaded.paragraphs.len(), 3);
        assert_eq!(reloaded.paragraphs[0].text, "Intro");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1000.0,
            "a marker is a point, so the reader gives it the minimum display time"
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            1_459.0
        );
        // No room for the full minimum, so the gap to the next marker is used: the
        // third marker is at 2,459 ms and the profile leaves 24 ms between cues.
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            2_459.0 - 24.0
        );
        assert_eq!(reloaded.paragraphs[2].number, 3);
    }

    #[test]
    fn a_marker_list_detects_itself() {
        let lines = crate::text::split_lines(
            "\t00:00:00:00\tA1\tblack\tIntro\n\t00:00:01:11\tA1\tblack\tNext\n",
        );
        assert!(AvidLocationMarkers.is_mine(&lines, "markers.txt"));
    }

    #[test]
    fn a_round_trip_keeps_the_times_and_the_text() {
        let original = subtitle(&[
            ("Très bien", 0.0, 1000.0),
            ("第二行\nمرحبا", 2000.0, 3000.0),
        ]);
        let text = AvidLocationMarkers
            .to_text(&original, "markers".to_string())
            .expect("the markers write");
        assert!(text.starts_with("\t00:00:00:00\tstart\n"), "{text:?}");
        assert!(
            text.contains("\t00:00:02:00\tA1\tblack\t第二行 مرحبا"),
            "{text:?}"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien");
        assert_eq!(reloaded.paragraphs[1].text, "第二行 مرحبا");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            2000.0
        );
    }

    #[test]
    fn an_unrelated_cue_list_is_not_claimed() {
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!AvidLocationMarkers.is_mine(&srt, "a.srt"));
        assert!(!AvidLocationMarkers.is_mine(&["garbage".to_string()], "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            AvidLocationMarkers
                .load_subtitle(&mut subtitle, &srt, "a.srt")
                .is_err()
        );
        // The cue line of an Avid DVD file is not a marker line.
        let dvd = vec!["1\t00:00:01:00\t00:00:03:00\thello".to_string()];
        assert!(!AvidLocationMarkers.is_mine(&dvd, "a.txt"));
    }

    #[test]
    fn a_marker_without_text_is_not_a_cue() {
        let lines = vec!["\t00:00:00:00\tA1\tblack\t".to_string()];
        assert!(!AvidLocationMarkers.is_mine(&lines, "markers.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            AvidLocationMarkers
                .load_subtitle(&mut subtitle, &lines, "markers.txt")
                .is_err()
        );
    }
}
