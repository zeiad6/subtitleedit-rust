//! Scenarist (`.txt`) reader/writer.
//!
//! The C# reference is `Scenarist.cs`. A cue is one tab-separated line, shown
//! here with `\t` for the tab:
//!
//! ```text
//! 0001\t00:00:01:00\t00:00:02:00\tFirst line
//! 0002\t00:00:03:12\t00:00:05:00\tFirst line\tSecond line
//! ```
//!
//! The leading field is the cue number, the two clocks are `hh:mm:ss:ff`
//! frames at the format's frame rate (the C# default 23.976 fps), and a tab
//! inside the text is a line break. The C# writer clamps the frame field with
//! `MillisecondsToFramesMaxFrameRate`, and the reader converts it back with
//! `FramesToMillisecondsMax999`; the port uses the same pair of helpers.
//!
//! Like the C# reader, a cue ending exactly where the next one starts has its
//! end moved back by `MinimumMillisecondsBetweenLines` (24 ms) when the cue is
//! long enough to give up the time.
//!
//! Documented limits:
//!
//! - the frame rate defaults to the C# 23.976 and is configurable per reader or
//!   writer through `Scenarist::new_with_frame_rate`; there is no project-wide
//!   frame-rate setting (defect D-051);
//! - the clock is a colon-separated non-drop clock; drop-frame arithmetic is
//!   not part of this format;
//! - the two-digit hour field cannot represent 100 hours or more, so the writer
//!   clamps the hour field at 99;
//! - tag-only styling is removed on write, as the C# `HtmlUtil.RemoveHtmlTags`
//!   call does.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# default frame rate.
const FRAME_RATE: f64 = 23.976;
/// The C# `Configuration.Settings.General.MinimumMillisecondsBetweenLines`
/// default.
const MINIMUM_GAP: f64 = 24.0;

/// Scenarist (`.txt`).
#[derive(Debug)]
pub struct Scenarist {
    frame_rate: f64,
}

impl Default for Scenarist {
    fn default() -> Self {
        Self::new()
    }
}

impl Scenarist {
    /// Construct with the C# default 23.976 fps.
    pub const fn new() -> Self {
        Self {
            frame_rate: FRAME_RATE,
        }
    }

    /// Construct with a custom frame rate (e.g. 25.0, 29.97). A non-finite or
    /// non-positive rate falls back to the C# default 23.976.
    pub fn new_with_frame_rate(frame_rate: f64) -> Self {
        Self {
            frame_rate: if frame_rate.is_finite() && frame_rate > 0.0 {
                frame_rate
            } else {
                FRAME_RATE
            },
        }
    }

    /// Parse one `hh:mm:ss:ff` frame clock.
    fn parse_clock(&self, text: &str) -> Option<TimeCode> {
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
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        let whole = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?;
        let milliseconds =
            whole as f64 + frames_to_milliseconds_max_999_at(frames as f64, self.frame_rate);
        if milliseconds.is_finite()
            && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
        {
            Some(TimeCode::new(milliseconds))
        } else {
            None
        }
    }

    /// Parse one cue line, returning its times and text.
    fn parse_cue(&self, line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let bytes = line.as_bytes();
        if bytes.len() < 29
            || !bytes[0..4].iter().all(u8::is_ascii_digit)
            || bytes[4] != b'\t'
            || bytes[16] != b'\t'
            || bytes[28] != b'\t'
        {
            return None;
        }
        let start = self.parse_clock(line.get(5..16)?)?;
        let end = self.parse_clock(line.get(17..28)?)?;
        let text = line.get(29..).unwrap_or_default().trim();
        Some((start, end, text.replace('\t', NEWLINE)))
    }

    /// Split a time into whole hours, minutes, seconds and milliseconds.
    fn split_clock(time: &TimeCode) -> (i64, i64, i64, i64) {
        let total = time.total_milliseconds().max(0.0).trunc() as i64;
        (
            (total / 3_600_000).min(99),
            total / 60_000 % 60,
            total / 1_000 % 60,
            total % 1_000,
        )
    }

    /// The C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate`: rounded and
    /// clamped, never carried into the next second.
    fn format_clock(&self, time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = Self::split_clock(time);
        let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / self.frame_rate))
            .round()
            .clamp(0.0, (self.frame_rate - 0.01).floor()) as i64;
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
    }
}

impl SubtitleFormat for Scenarist {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Scenarist"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if self.parse_cue(line).is_some() {
                cues += 1;
            } else {
                errors += 1;
            }
        }
        cues > 0 && cues > errors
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
            let line = raw.strip_prefix('\u{feff}').unwrap_or(raw);
            if let Some((start, end, text)) = self.parse_cue(line) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
            } else if !line.trim().is_empty() {
                errors += 1;
            }
        }

        for index in 0..subtitle.paragraphs.len().saturating_sub(1) {
            let next_start = subtitle.paragraphs[index + 1]
                .start_time
                .total_milliseconds();
            let current = &mut subtitle.paragraphs[index];
            let end = current.end_time.total_milliseconds();
            if (end - next_start).abs() < 0.01
                && end - MINIMUM_GAP > current.start_time.total_milliseconds()
            {
                current.end_time = TimeCode::new(end - MINIMUM_GAP);
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Scenarist cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\t");
            output.push_str(&format!(
                "{:04}\t{}\t{}\t{}",
                index + 1,
                self.format_clock(&paragraph.start_time),
                self.format_clock(&paragraph.end_time),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{AdobeEncore, AdobeEncoreVariant, TmPlayer};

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
        Scenarist::new()
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn a_cue_with_unicode_and_arabic_round_trips() {
        let original = subtitle(&[
            ("Très bien\nمرحبا بالعالم", 500.0, 1_500.0),
            ("第二行", 2_500.0, 3_500.0),
        ]);
        let text = Scenarist::new()
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(
            text.starts_with("0001\t00:00:00:12\t00:00:01:12\t"),
            "{text:?}"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\nمرحبا بالعالم");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            500.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "第二行");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            2_500.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            3_500.0
        );
    }

    #[test]
    fn the_fixture_from_the_csharp_comment_loads() {
        let text = "0003\t00:00:28:16\t00:00:31:04\tJeg vil lære jer\tfrygten for HERREN.";
        let reloaded = load(text);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "Jeg vil lære jer\nfrygten for HERREN."
        );
        assert_eq!(reloaded.paragraphs[0].number, 1);
    }

    #[test]
    fn detection_is_shape_based_and_rejects_other_txt_formats() {
        let scenarist = vec!["0001\t00:00:01:00\t00:00:02:00\thello".to_string()];
        assert!(Scenarist::new().is_mine(&scenarist, "clip.txt"));

        let adobe = vec!["00:00:01:00 00:00:02:00 hello".to_string()];
        assert!(!Scenarist::new().is_mine(&adobe, "clip.txt"));
        assert!(!AdobeEncore::new(AdobeEncoreVariant::Standard).is_mine(&scenarist, "clip.txt"));

        let sony = vec!["00:00:01:00 - 00:00:02:00  \thello".to_string()];
        assert!(!Scenarist::new().is_mine(&sony, "clip.txt"));
        assert!(!Scenarist::new().is_mine(&[String::new()], "clip.txt"));
        assert!(!Scenarist::new().is_mine(&["garbage".to_string()], "clip.txt"));
    }

    #[test]
    fn the_shared_txt_extension_is_settled_by_shape_not_by_extension() {
        let scenarist = vec!["0001\t00:00:01:00\t00:00:02:00\thello".to_string()];
        // The loose `.txt` handlers reject the tab-separated cue shape.
        assert!(!TmPlayer.is_mine(&scenarist, "clip.txt"));
        assert!(!AdobeEncore::new(AdobeEncoreVariant::Standard).is_mine(&scenarist, "clip.txt"));

        let lines = crate::text::split_lines("0001\t00:00:01:00\t00:00:02:00\thello");
        let detected = crate::FormatRegistry::detect_best(&lines, "clip.txt")
            .expect("a format claims the file");
        assert_eq!(detected.name(), "Scenarist");
    }

    #[test]
    fn malformed_fields_are_rejected_without_panicking() {
        let lines = crate::text::split_lines(
            "0001\t00:99:01:00\t00:00:02:00\thello\n0002\t00:00:01:00\t00:00:02:00\n",
        );
        let mut subtitle = Subtitle::empty();
        assert!(
            Scenarist::new()
                .load_subtitle(&mut subtitle, &lines, "clip.txt")
                .is_err()
        );
        assert!(!Scenarist::new().is_mine(&lines, "clip.txt"));
    }

    #[test]
    fn a_shared_end_and_next_start_is_pulled_back_by_the_default_gap() {
        let text = "0001\t00:00:01:00\t00:00:02:00\tone\n0002\t00:00:02:00\t00:00:03:00\ttwo";
        let reloaded = load(text);
        let gap = reloaded.paragraphs[1].start_time.total_milliseconds()
            - reloaded.paragraphs[0].end_time.total_milliseconds();
        assert!((gap - MINIMUM_GAP).abs() < 0.01, "gap was {gap}");
    }

    #[test]
    fn custom_25fps_round_trip() {
        let format = Scenarist::new_with_frame_rate(25.0);
        let original = subtitle(&[("Hello", 1_000.0, 1_960.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(
            text.starts_with("0001\t00:00:01:00\t00:00:01:24\tHello"),
            "{text:?}"
        );
        let mut reloaded = Subtitle::empty();
        format
            .load_subtitle(&mut reloaded, &crate::text::split_lines(&text), "clip.txt")
            .expect("the 25 fps clock reloads");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1_960.0
        );
        // The same clock read at the default 23.976 is a different time.
        let default_read = load(&text);
        assert!((default_read.paragraphs[0].end_time.total_milliseconds() - 1_960.0).abs() > 1.0);
    }

    #[test]
    fn non_positive_frame_rate_falls_back_to_default() {
        assert_eq!(Scenarist::new_with_frame_rate(0.0).frame_rate, FRAME_RATE);
        assert_eq!(Scenarist::new_with_frame_rate(-25.0).frame_rate, FRAME_RATE);
        assert_eq!(
            Scenarist::new_with_frame_rate(f64::NAN).frame_rate,
            FRAME_RATE
        );
        assert_eq!(
            Scenarist::new_with_frame_rate(f64::INFINITY).frame_rate,
            FRAME_RATE
        );
        assert_eq!(Scenarist::new().frame_rate, FRAME_RATE);
        assert_eq!(Scenarist::default().frame_rate, FRAME_RATE);
    }
}
