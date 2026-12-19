//! FAB Subtitler (`.txt`) reader/writer.
//!
//! FAB Subtitler carries one line per cue: `HH:MM:SS:FF  HH:MM:SS:FF`,
//! with the cue text on the following line(s). The C# implementation is
//! `FabSubtitler`; the Rust port keeps its frame time-code clock at the
//! default 23.976 frame rate.
//!
//! Documented deviations from the C# source:
//! - The C# pair regex is enforced here as an explicit line-shape check
//!   (`^\d\d:\d\d:\d\d:\d\d  \d\d:\d\d:\d\d:\d\d$`), and a line whose
//!   clock fields do not decode keeps the previous cue, exactly like the
//!   C# `startParts.Length == 4` guard.
//! - Cue text lines are stored raw (the C# assigns `p.Text = line`), and a
//!   second text line appends with a `\n` join, as the C# `Environment.NewLine`.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// Whether the line is a FAB Subtitler cue line:
/// `^\d\d:\d\d:\d\d:\d\d  \d\d:\d\d:\d\d:\d\d$`.
fn is_pair_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() != 24 || bytes[11] != b' ' || bytes[12] != b' ' {
        return false;
    }
    let clock_ok = |clock: &[u8]| -> bool {
        clock.len() == 11
            && clock[2] == b':'
            && clock[5] == b':'
            && clock[8] == b':'
            && clock.iter().enumerate().all(|(index, byte)| {
                index == 2 || index == 5 || index == 8 || byte.is_ascii_digit()
            })
    };
    clock_ok(&bytes[..11]) && clock_ok(&bytes[13..])
}

/// Decode one `HH:MM:SS:FF` clock field (11 chars).
fn decode_clock_field(field: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = field.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let ms = frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    let total = ((hours * 3600 + minutes * 60 + seconds) as f64) * 1000.0 + ms;
    if !total.is_finite() || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(total))
}

/// Encode a time as `HH:MM:SS:FF` using the C# `EncodeTimeCode` shape:
/// the whole clock components plus the frame count clamped below the
/// frame rate.
fn encode_clock(time: &TimeCode) -> String {
    let total = time.total_milliseconds();
    if !total.is_finite() || total < 0.0 || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return "00:00:00:00".to_string();
    }
    let (hours, minutes, seconds, _ms) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(total);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// FAB Subtitler (`.txt`).
#[derive(Debug)]
pub struct FabSubtitler;

impl FabSubtitler {
    /// Parse one cue line: `HH:MM:SS:FF  HH:MM:SS:FF`.
    fn parse_pair(line: &str) -> Option<(TimeCode, TimeCode)> {
        if !is_pair_line(line) {
            return None;
        }
        let start = decode_clock_field(&line[..11])?;
        let end = decode_clock_field(&line[13..])?;
        Some((start, end))
    }
}

impl SubtitleFormat for FabSubtitler {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "FAB Subtitler"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| Self::parse_pair(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();

        // Index of the paragraph text lines append to, if any.
        let mut current: Option<usize> = None;
        for line in lines {
            if let Some((start, end)) = Self::parse_pair(line) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, String::new(), start, end));
                current = Some(subtitle.paragraphs.len() - 1);
            } else if line.trim().is_empty() {
                // The C# skips whitespace-only lines.
            } else if let Some(index) = current {
                let paragraph = &mut subtitle.paragraphs[index];
                if paragraph.text.is_empty() {
                    paragraph.text = line.clone();
                } else {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(line);
                }
            }
        }

        // subtitle.Renumber()
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let start = encode_clock(&paragraph.start_time);
            let end = encode_clock(&paragraph.end_time);
            let text = strip_html_tags(&paragraph.text);
            output.push_str(&format!("{start}  {end}{NEWLINE}{text}{NEWLINE}"));
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;
    use crate::{FormatRegistry, SubtitleFormat};

    fn sample() -> &'static str {
        "00:00:00:24  00:00:01:00\nHello world\nSecond line\n00:00:01:24  00:00:02:00\nGoodbye world\n"
    }

    fn load_with(fmt: &dyn SubtitleFormat, text: &str, name: &str) -> Subtitle {
        let mut sub = Subtitle::empty();
        let lines = split_lines(text);
        fmt.load_subtitle(&mut sub, &lines, name).expect("load");
        sub
    }

    #[test]
    fn fab_subtitler_detection_positive_negative() {
        let fmt = FabSubtitler;
        let lines = split_lines(sample());
        assert!(fmt.is_mine(&lines, "a.txt"));
        assert!(!fmt.is_mine(
            &split_lines("1\n00:00:01,000 --> 00:00:02,000\nHello\n"),
            "a.srt"
        ));
        assert!(!fmt.is_mine(&split_lines("just text\nmore text"), "a.txt"));
        assert!(!fmt.is_mine(&split_lines("00:00:00:24  00:00:01:0"), "a.txt"));
    }

    #[test]
    fn fab_subtitler_parse_write_round_trip() {
        let fmt = FabSubtitler;
        let sub = load_with(&fmt, sample(), "a.txt");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world\nSecond line");
        assert_eq!(sub.paragraphs[1].text, "Goodbye world");

        let written = fmt.to_text(&sub, "t".to_string()).expect("write");
        assert!(written.contains("  "));
        let sub2 = load_with(&fmt, &written, "a.txt");
        assert_eq!(sub2.paragraphs.len(), 2);
        assert_eq!(sub2.paragraphs[0].text, sub.paragraphs[0].text);
        assert_eq!(sub2.paragraphs[1].text, sub.paragraphs[1].text);
    }

    #[test]
    fn fab_subtitler_malformed_no_panic() {
        let fmt = FabSubtitler;
        let hostile = vec![
            "not a pair".to_string(),
            "00:00:00:24   00:00:01:00".to_string(),
            "00:00:00:24  00:00:01:0".to_string(),
        ];
        let mut sub = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut sub, &hostile, "a.aqt");
        assert!(!fmt.is_mine(&hostile, "a.txt"));
    }

    #[test]
    fn fab_subtitler_registered() {
        let ids = FormatRegistry::format_ids();
        assert!(ids.iter().any(|id| id.name == "FAB Subtitler"));
    }
}
