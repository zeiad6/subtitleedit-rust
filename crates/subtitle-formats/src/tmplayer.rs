//! TMPlayer (`.txt`) reader/writer.
//!
//! TMPlayer has one line per cue: `HH:MM:SS:text`, with `|` between the lines
//! of one cue and a space accepted where the fourth separator would be. It
//! carries no end time, so the reader derives one from reading speed and
//! clamps it before the next cue, as the C# `TMPlayer` does.
//!
//! The extension is `.txt`, shared with MPlayer2; detection looks at the line
//! shape and leaves an ambiguous file to the registry order.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, optimal_display_milliseconds, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

/// TMPlayer's one-line-per-cue text format.
#[derive(Debug)]
pub struct TmPlayer;

impl TmPlayer {
    /// Parse `HH:MM:SS:text` or `HH:MM:SS text`.
    fn parse_line(line: &str) -> Option<(f64, String)> {
        let mut parts = line.splitn(4, ':');
        let hours = parts.next()?;
        let minutes = parts.next()?;
        let third = parts.next()?;
        let (seconds, text) = match parts.next() {
            Some(text) => (third, text.to_string()),
            // A space may stand in for the separator before the text.
            None => {
                let (seconds, text) = third.split_once(' ')?;
                (seconds, text.to_string())
            }
        };
        if hours.is_empty()
            || !hours.chars().all(|c| c.is_ascii_digit())
            || minutes.len() != 2
            || !minutes.chars().all(|c| c.is_ascii_digit())
            || seconds.len() != 2
            || !seconds.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let hours: i64 = hours.parse().ok()?;
        let minutes: i64 = minutes.parse().ok()?;
        let seconds: i64 = seconds.parse().ok()?;
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        let total_seconds = hours
            .checked_mul(3600)?
            .checked_add(minutes * 60)?
            .checked_add(seconds)?;
        let milliseconds = total_seconds as f64 * 1000.0;
        if !milliseconds.is_finite() || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return None;
        }
        Some((milliseconds, text.replace('|', NEWLINE)))
    }

    fn parse_lines(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            match Self::parse_line(line) {
                Some((start, text)) => {
                    let end = start + optimal_display_milliseconds(&text, OPTIMAL_CPS);
                    paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start),
                        TimeCode::new(end),
                    ));
                }
                None => errors += 1,
            }
        }
        for index in 0..paragraphs.len() {
            if let Some(next_start) = paragraphs
                .get(index + 1)
                .map(|next| next.start_time.total_milliseconds())
                && next_start <= paragraphs[index].end_time.total_milliseconds()
            {
                paragraphs[index].end_time = TimeCode::new(next_start - 1.0);
            }
            paragraphs[index].number = index as i32 + 1;
        }
        (paragraphs, errors)
    }
}

impl SubtitleFormat for TmPlayer {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "TMPlayer"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = Self::parse_lines(lines);
        if paragraphs.len() > 4 {
            let all_start_with_number = paragraphs.iter().all(|paragraph| {
                let mut chars = paragraph.text.chars();
                matches!((chars.next(), chars.next()), (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit())
            });
            if all_start_with_number {
                return false;
            }
        }
        paragraphs.len() > errors && (errors == 0 || paragraphs.len() > 4)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, errors) = Self::parse_lines(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a TMPlayer cue"
            )));
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            let total = paragraph.start_time.total_milliseconds().max(0.0).round() as i64;
            let hours = total / 3_600_000;
            let minutes = total / 60_000 % 60;
            let seconds = total / 1000 % 60;
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "|")
                .replace(['\r', '\n'], "|");
            body.push_str(&format!("{hours:02}:{minutes:02}:{seconds:02}:{text}"));
            body.push_str(NEWLINE);
        }
        Ok(body.trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_tmplayer_fixture_reads_and_writes_back() {
        let source = "00:00:07:In the mountains|above Musanze.\n00:00:14:مرحبا بالعالم\n";
        let mut subtitle = Subtitle::empty();
        TmPlayer
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            7000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].text,
            "In the mountains\nabove Musanze."
        );
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() > 7000.0);
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");

        let written = TmPlayer.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, source.trim_end());
    }

    #[test]
    fn a_space_can_stand_in_for_the_last_separator() {
        let mut subtitle = Subtitle::empty();
        TmPlayer
            .load_subtitle(&mut subtitle, &lines("0:00:50:America\n"), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "America");

        let mut subtitle = Subtitle::empty();
        TmPlayer
            .load_subtitle(&mut subtitle, &lines("00:00:50 America\n"), "a.txt")
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            50_000.0
        );
    }

    #[test]
    fn an_end_time_is_clamped_before_the_next_cue() {
        let source = "00:00:01:first\n00:00:01:second\n";
        let mut subtitle = Subtitle::empty();
        TmPlayer
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 999.0);
    }

    #[test]
    fn a_file_of_prose_is_not_claimed() {
        assert!(!TmPlayer.is_mine(&lines("no timing here\n"), "a.txt"));
        assert!(TmPlayer.is_mine(&lines("00:00:01:one\n"), "a.txt"));
    }

    #[test]
    fn an_absurd_hour_field_is_refused_instead_of_overflowing() {
        assert!(TmPlayer::parse_line("9223372036854775807:00:00:x").is_none());
        assert!(TmPlayer::parse_line("00:00:01:still valid").is_some());
    }
}
