//! Adobe Premiere markers (`.csv`) reader/writer.
//!
//! The C# reference is `AdobePremiereMarkersCsv.cs`. Despite the `.csv`
//! extension the file is tab separated, and the first line is a fixed header:
//!
//! ```text
//! Marker Name    Description    In    Out    Duration    Marker Type
//! Chapter one    Chapter one    00:00:00:00    00:00:04:00    00:00:04:00    Comment
//! ```
//!
//! The clocks are `hh:mm:ss:ff`, or `hh;mm;ss;ff` for drop-frame video, at the
//! C# default 23.976 rate. A point marker has `Out` equal to `In` and a zero
//! `Duration`; the reader gives such a cue one second so it has a usable
//! duration.
//!
//! Registered as `FormatId::new("Adobe Premiere Markers", "csv")`.
//!
//! # Documented differences
//!
//! - The C# writer puts the cue text in both the name and the description
//!   column. The port does the same, so a file written here reads back with the
//!   same text the description column would have carried.
//! - The `Marker Type` column the writer emits is not read back: C# ignores it
//!   too, and a cue has no field for it.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `HeaderStart`: the five columns every export starts with.
const HEADER_START: &str = "Marker Name\tDescription\tIn\tOut\tDuration";
/// The C# `GeneralSettings.DefaultFrameRate`.
const FRAME_RATE: f64 = 23.976;
/// The duration a point marker is given, in milliseconds.
const POINT_MARKER_MILLISECONDS: f64 = 1000.0;

/// Adobe Premiere markers (`.csv`).
#[derive(Debug)]
pub struct AdobePremiereMarkers;

impl AdobePremiereMarkers {
    /// The C# `TryDecodeTimeCode`: `hh:mm:ss:ff`, semicolons accepted.
    fn parse_clock(text: &str) -> Option<TimeCode> {
        let normalized = text.trim().replace(';', ":");
        let fields: Vec<&str> = normalized.split(':').collect();
        if fields.len() != 4 {
            return None;
        }
        let hours = parse_integer(fields[0])?;
        let minutes = parse_integer(fields[1])?;
        let seconds = parse_integer(fields[2])?;
        let frames = parse_integer(fields[3])?;
        let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, FRAME_RATE);
        let total = hours as f64 * 3_600_000.0
            + minutes as f64 * 60_000.0
            + seconds as f64 * 1_000.0
            + milliseconds;
        if (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
            Some(TimeCode::new(total))
        } else {
            None
        }
    }

    /// The C# `EncodeTimeCode`: whole clock fields plus a frame field.
    fn format_clock(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = split_clock(time);
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            milliseconds_to_frames(milliseconds)
        )
    }
}

/// The C# `GetFrameForCalculation`: the exact NTSC rate for 23.976.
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

/// The C# `MillisecondsToFramesMaxFrameRate`, clamped at the last frame.
fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    let frames = (milliseconds / (1000.0 / exact_frame_rate(FRAME_RATE))).round() as i64;
    if frames as f64 >= FRAME_RATE {
        (FRAME_RATE - 0.01) as i64
    } else {
        frames
    }
}

/// A whole-number field of a clock, as C# `int.Parse` reads it.
fn parse_integer(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Split a time into whole hours, minutes, seconds and milliseconds.
fn split_clock(time: &TimeCode) -> (i64, i64, i64, f64) {
    let total = time.total_milliseconds().max(0.0).trunc();
    let hours = (total / 3_600_000.0) as i64;
    let minutes = ((total / 60_000.0) as i64) % 60;
    let seconds = ((total / 1_000.0) as i64) % 60;
    let milliseconds = total - ((total / 1_000.0) as i64) as f64 * 1_000.0;
    (hours, minutes, seconds, milliseconds)
}

impl SubtitleFormat for AdobePremiereMarkers {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Adobe Premiere Markers"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .find(|line| !line.trim().is_empty())
            .is_some_and(|line| line.starts_with(HEADER_START))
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
        let mut header_seen = false;
        for raw in lines {
            if raw.trim().is_empty() {
                continue;
            }
            if !header_seen {
                header_seen = true;
                if raw.starts_with(HEADER_START) {
                    continue;
                }
                return Err(FormatError::LoadFailed(
                    "the first line is not an Adobe Premiere markers header".to_string(),
                ));
            }

            let fields: Vec<&str> = raw.split('\t').collect();
            if fields.len() < 4 {
                errors += 1;
                continue;
            }
            let Some(start) = Self::parse_clock(fields[2]) else {
                errors += 1;
                continue;
            };
            let mut end = Self::parse_clock(fields[3]).unwrap_or(start);
            if end.total_milliseconds() <= start.total_milliseconds() {
                // A point marker: give it a usable duration, as C# does.
                end = TimeCode::new(start.total_milliseconds() + POINT_MARKER_MILLISECONDS);
            }

            let name = fields[0].trim();
            let description = fields[1].trim();
            let text = if description.is_empty() {
                name.to_string()
            } else {
                description.to_string()
            };
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, end));
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Adobe Premiere marker row carried an in point ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = format!("{HEADER_START}\tMarker Type");
        output.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text).replace('\n', " ");
            let duration = TimeCode::new(
                (paragraph.end_time.total_milliseconds()
                    - paragraph.start_time.total_milliseconds())
                .max(0.0),
            );
            output.push_str(&format!(
                "{text}\t{text}\t{}\t{}\t{}\tComment",
                Self::format_clock(&paragraph.start_time),
                Self::format_clock(&paragraph.end_time),
                Self::format_clock(&duration),
            ));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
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
        AdobePremiereMarkers
            .load_subtitle(&mut subtitle, &lines, "markers.csv")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn the_header_is_the_detection_marker() {
        let header = "Marker Name\tDescription\tIn\tOut\tDuration\tMarker Type".to_string();
        let lines = vec![
            header,
            "one\tone\t00:00:00:00\t00:00:04:00\t00:00:04:00\tComment".to_string(),
        ];
        assert!(AdobePremiereMarkers.is_mine(&lines, "markers.csv"));
    }

    #[test]
    fn an_export_reads_times_text_and_a_point_marker() {
        let source = "Marker Name\tDescription\tIn\tOut\tDuration\tMarker Type\n\
                      Chapter one\tChapter one\t00:00:00:00\t00:00:04:12\t00:00:04:12\tComment\n\
                      Marker\tNote here\t00:01:00:00\t00:01:00:00\t00:00:00:00\tComment\n\
                      Named only\t\t00:00:10:00\t00:00:12:00\t00:00:02:00\tComment\n";
        let reloaded = load(source);
        assert_eq!(reloaded.paragraphs.len(), 3);
        assert_eq!(reloaded.paragraphs[0].text, "Chapter one");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            // Twelve frames at the exact 23.976 rate is 500 ms once the C#
            // midpoint rounding of FramesToMillisecondsMax999 is applied.
            4_500.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "Note here");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            60_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            61_000.0,
            "a point marker gets one second"
        );
        assert_eq!(
            reloaded.paragraphs[2].text, "Named only",
            "an empty description falls back to the name"
        );
    }

    #[test]
    fn a_drop_frame_clock_is_read_with_semicolons() {
        let source = "Marker Name\tDescription\tIn\tOut\tDuration\n\
                      one\tone\t00:00:01;00\t00:00:02;12\t00:00:01;12\n";
        let reloaded = load(source);
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
    }

    #[test]
    fn a_round_trip_keeps_times_and_text() {
        let original = subtitle(&[
            ("Très bien\n第二行", 0.0, 4_000.0),
            ("مرحبا", 60_000.0, 62_500.0),
        ]);
        let text = AdobePremiereMarkers
            .to_text(&original, "markers".to_string())
            .expect("the markers write");
        assert!(
            text.starts_with("Marker Name\tDescription\tIn\tOut\tDuration\tMarker Type\n"),
            "{text:?}"
        );
        assert!(
            text.contains("\t00:00:00:00\t00:00:04:00\t00:00:04:00\tComment\n"),
            "{text:?}"
        );
        assert!(text.contains("Très bien 第二行"), "{text:?}");
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien 第二行");
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            60_000.0
        );
        assert!(
            (reloaded.paragraphs[1].end_time.total_milliseconds() - 62_500.0).abs() < 1.0,
            "{:?}",
            reloaded.paragraphs[1].end_time
        );
    }

    #[test]
    fn an_unrelated_file_is_not_claimed() {
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!AdobePremiereMarkers.is_mine(&srt, "a.srt"));
        let xml = vec!["<?xml version=\"1.0\"?>".to_string(), "<root/>".to_string()];
        assert!(!AdobePremiereMarkers.is_mine(&xml, "a.xml"));
        let mut subtitle = Subtitle::empty();
        assert!(
            AdobePremiereMarkers
                .load_subtitle(&mut subtitle, &srt, "a.csv")
                .is_err()
        );
        // A header without the fixed column names is another tool's CSV.
        let other = vec![
            "Name\tIn\tOut".to_string(),
            "one\t00:00:00:00\t00:00:01:00".to_string(),
        ];
        assert!(!AdobePremiereMarkers.is_mine(&other, "other.csv"));
    }

    #[test]
    fn a_row_without_an_in_point_is_skipped() {
        let source = "Marker Name\tDescription\tIn\tOut\tDuration\n\
                      one\tone\tnot a time\t00:00:02:00\t00:00:02:00\n\
                      two\ttwo\t00:00:01:00\t00:00:02:00\t00:00:01:00\n";
        let reloaded = load(source);
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "two");
    }
}
