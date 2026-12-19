//! Avid Caption (`.txt`) reader/writer, including the drop-frame variant.
//!
//! The file is a marker block followed by cues:
//!
//! ```text
//! @ This file written with the Avid Caption plugin, version 1
//!
//! <begin subtitles>
//! 00:00:01:00 00:00:03:00
//! First line
//! Second line
//! <end subtitles>
//! ```
//!
//! Times are `hh:mm:ss:ff` frames. The default rate is C# `GeneralSettings.DefaultFrameRate` (23.976);
//! other frame rates are supported via `AvidCaption::new_with_frame_rate`.
//! The drop-frame identifier labels the frame field with `;` and otherwise uses the
//! same arithmetic, as the C# `AvidCaptionDropFrame` does. The C# writer moves
//! an end frame off the 02/07/12/17/22/27 values that Avid refuses to import at
//! 23.976 and 24 fps; this port keeps that repair.
//!
//! Documented limits:
//!
//! - the frame rate is the C# default 23.976 rather than a project setting, so a
//!   25 fps master is not auto-detected; use `AvidCaption::new_with_frame_rate(fps)` to override;
//! - a drop-frame file keeps the `;` label but is not converted through drop
//!   frame arithmetic, matching the C# reader and writer;
//! - the reader accepts the timing line only on its own line, as the C# regular
//!   expression does; a cue with text after the end time is not this format.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by both variants as default.
const FRAME_RATE: f64 = 23.976;

/// The end frames Avid rejects at 23.976 and 24 fps.
const AVID_BAD_END_FRAMES: [i64; 6] = [2, 7, 12, 17, 22, 27];

/// Avid Caption and Avid Caption Drop Frame.
#[derive(Debug)]
pub struct AvidCaption {
    drop_frame: bool,
    frame_rate: f64,
}

impl AvidCaption {
    /// Construct the normal (`false`) or drop-frame (`true`) variant with the C# default 23.976 fps.
    pub const fn new(drop_frame: bool) -> Self {
        Self {
            drop_frame,
            frame_rate: FRAME_RATE,
        }
    }

    /// Construct with a custom frame rate (e.g. 25.0, 29.97).
    pub fn new_with_frame_rate(drop_frame: bool, frame_rate: f64) -> Self {
        Self {
            drop_frame,
            frame_rate,
        }
    }

    /// The separator the timing line uses.
    fn separator(&self) -> char {
        if self.drop_frame { ';' } else { ':' }
    }

    /// Parse one complete `hh:mm:ss:ff` timing token.
    fn parse_time(&self, token: &str) -> Option<TimeCode> {
        let separator = self.separator();
        let bytes = token.as_bytes();
        if bytes.len() != 11 || bytes[2] != b':' || bytes[5] != b':' || bytes[8] != separator as u8
        {
            return None;
        }
        let hours: i64 = token.get(0..2)?.parse().ok()?;
        let minutes: i64 = token.get(3..5)?.parse().ok()?;
        let seconds: i64 = token.get(6..8)?.parse().ok()?;
        let frames: i64 = token.get(9..11)?.parse().ok()?;
        if minutes >= 60 || seconds >= 60 || frames >= 100 {
            return None;
        }
        let milliseconds = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1000)?)?;
        let milliseconds =
            milliseconds as f64 + frames_to_milliseconds_max_999_at(frames as f64, self.frame_rate);
        if milliseconds.is_finite()
            && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
        {
            Some(TimeCode::new(milliseconds))
        } else {
            None
        }
    }

    /// Split a timing line into its start and end tokens.
    fn parse_timing(&self, line: &str) -> Option<(TimeCode, TimeCode)> {
        let line = line.trim();
        let mut fields = line.split_ascii_whitespace();
        let start = fields.next()?;
        let end = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        Some((self.parse_time(start)?, self.parse_time(end)?))
    }

    /// True when a line is a timing line for this variant.
    fn is_timing(&self, line: &str) -> bool {
        self.parse_timing(line).is_some()
    }

    /// The end frame the writer emits, applying Avid's 23.976/24 fps repair.
    fn end_frame(time: &TimeCode, frame_rate: f64) -> i64 {
        let total = time.total_milliseconds().max(0.0).round() as i64;
        let frame_ms = total % 1000;
        let mut frames = (frame_ms as f64 / (TimeCode::BASE_UNIT / frame_rate)).round() as i64;
        // The C# end-time helper clamps instead of carrying into the next
        // second, unlike the start-time formatter below.
        let ceiling = (frame_rate - 0.01) as i64;
        if frames > ceiling {
            frames = ceiling;
        }
        let applies_avid_repair =
            (frame_rate - 23.976).abs() < 0.01 || (frame_rate - 24.0).abs() < 0.01;
        if applies_avid_repair && AVID_BAD_END_FRAMES.contains(&frames) {
            frames -= 1;
        }
        frames.clamp(0, 99)
    }

    /// One complete timing line.
    fn format_timing(&self, paragraph: &Paragraph) -> String {
        let start = self.format_token(&paragraph.start_time, false);
        let end = self.format_token(&paragraph.end_time, true);
        format!("{start} {end}")
    }

    /// Format one `hh:mm:ss:ff` token. The start token carries a rounded frame
    /// into the next second; the end token clamps, as the C# writer does.
    fn format_token(&self, time: &TimeCode, is_end: bool) -> String {
        let mut total = time.total_milliseconds().max(0.0).round() as i64;
        let frame_ms = total % 1000;
        let mut frames = (frame_ms as f64 / (TimeCode::BASE_UNIT / self.frame_rate)).round() as i64;
        if frames as f64 >= self.frame_rate - 0.001 {
            if is_end {
                frames = (self.frame_rate - 0.01) as i64;
            } else {
                total += 1000;
                frames = 0;
            }
        } else if is_end {
            frames = Self::end_frame(time, self.frame_rate);
        }
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}{}{:02}",
            self.separator(),
            frames
        )
    }
}

impl SubtitleFormat for AvidCaption {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        if self.drop_frame {
            "Avid Caption Drop Frame"
        } else {
            "Avid Caption"
        }
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let has_begin = lines
            .iter()
            .any(|line| line.trim().eq_ignore_ascii_case("<begin subtitles>"));
        let has_end = lines
            .iter()
            .any(|line| line.trim().eq_ignore_ascii_case("<end subtitles>"));
        has_begin && has_end && lines.iter().any(|line| self.is_timing(line))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut current: Option<Paragraph> = None;
        let mut errors = 0usize;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.eq_ignore_ascii_case("<begin subtitles>") {
                continue;
            }
            if trimmed.eq_ignore_ascii_case("<end subtitles>") {
                break;
            }
            if trimmed.is_empty() || trimmed.starts_with('@') {
                continue;
            }
            if let Some((start, end)) = self.parse_timing(line) {
                if let Some(paragraph) = current.take() {
                    subtitle.paragraphs.push(paragraph);
                }
                current = Some(Paragraph::new(0, "", start, end));
                continue;
            }
            match current.as_mut() {
                Some(paragraph) if !trimmed.chars().all(|c| c.is_ascii_digit()) => {
                    if !paragraph.text.is_empty() {
                        paragraph.text.push('\n');
                    }
                    paragraph.text.push_str(line.trim_end());
                }
                Some(_) => errors += 1,
                None => errors += 1,
            }
        }
        if let Some(paragraph) = current {
            subtitle.paragraphs.push(paragraph);
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Avid Caption cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(
            "@ This file written with the Avid Caption plugin, version 1\n\n<begin subtitles>\n",
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str(&self.format_timing(paragraph));
            output.push('\n');
            output.push_str(&strip_html_tags(&paragraph.text));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        output.push_str("<end subtitles>\n");
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> &'static str {
        "@ This file written with the Avid Caption plugin, version 1\n\n<begin subtitles>\n00:00:01:00 00:00:03:00\nFirst line\nSecond line\n\n00:00:04:00 00:00:06:00\nمرحبا بالعالم\n<end subtitles>\n"
    }

    #[test]
    fn an_avid_caption_file_reads_and_writes_back() {
        let format = AvidCaption::new(false);
        assert!(format.is_mine(&lines(sample()), "a.txt"));
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(sample()), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First line\nSecond line");
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );

        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01:00 00:00:03:00"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "مرحبا بالعالم");
    }

    #[test]
    fn the_drop_frame_variant_uses_a_semicolon_and_is_not_claimed_by_the_normal_variant() {
        let source = "<begin subtitles>\n00:00:01;00 00:00:03;00\nhello\n<end subtitles>";
        let drop = AvidCaption::new(true);
        let normal = AvidCaption::new(false);
        assert!(drop.is_mine(&lines(source), "a.txt"));
        assert!(!normal.is_mine(&lines(source), "a.txt"));
        let mut subtitle = Subtitle::empty();
        drop.load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        let written = drop.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01;00 00:00:03;00"));
    }

    #[test]
    fn an_end_frame_avid_rejects_is_moved_down_one() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "hello",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0 + 2.0 * (TimeCode::BASE_UNIT / FRAME_RATE)),
        ));
        let written = AvidCaption::new(false)
            .to_text(&subtitle, String::new())
            .unwrap();
        let timing = written
            .lines()
            .find(|line| line.starts_with("00:00:01:"))
            .unwrap();
        assert_eq!(timing, "00:00:01:00 00:00:02:01");
    }

    #[test]
    fn a_file_without_both_markers_is_not_claimed() {
        let format = AvidCaption::new(false);
        assert!(!format.is_mine(&lines("00:00:01:00 00:00:02:00\nhello"), "a.txt"));
        assert!(!format.is_mine(&lines("<begin subtitles>\nhello\n<end subtitles>"), "a.txt"));
    }

    #[test]
    fn custom_frame_rate_parses_and_formats_at_that_rate() {
        let format = AvidCaption::new_with_frame_rate(false, 25.0);
        assert_eq!(
            format
                .parse_time("00:00:01:10")
                .unwrap()
                .total_milliseconds(),
            1_400.0
        );
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "hello",
            TimeCode::new(1_500.0),
            TimeCode::new(2_000.0),
        ));
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01:13 00:00:02:00"), "{written}");

        // The 23.976/24 fps bad-end-frame repair must not rewrite 12 frames at 25 fps.
        let mut subtitle12 = Subtitle::empty();
        subtitle12.paragraphs.push(Paragraph::new(
            1,
            "hello",
            TimeCode::new(1_000.0),
            TimeCode::new(2_480.0),
        ));
        let written12 = format.to_text(&subtitle12, String::new()).unwrap();
        assert!(written12.contains("00:00:01:00 00:00:02:12"), "{written12}");

        // ...while at 24 fps it still does.
        let at24 = AvidCaption::new_with_frame_rate(false, 24.0);
        let written24 = at24.to_text(&subtitle12, String::new()).unwrap();
        assert!(written24.contains("00:00:01:00 00:00:02:11"), "{written24}");
    }

    #[test]
    fn hostile_time_fields_are_rejected_instead_of_overflowing() {
        let format = AvidCaption::new(false);
        assert!(format.parse_time("99:99:99:99").is_none());
        assert!(format.parse_time("00:00:00:99").is_some());
        assert!(format.parse_time("99999999999999999999:00:00:00").is_none());
        assert!(format.parse_time("00:00:00").is_none());
    }
}
