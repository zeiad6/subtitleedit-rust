//! YouTube SBV (`.sbv`) reader/writer.
//!
//! The format is what YouTube exports for "SubViewer" downloads: a time range
//! line (`0:00:07.500,0:00:13.500`) followed by the cue text and a blank line.
//! The C# implementation is `YouTubeSbv`; this port keeps its tolerance for
//! missing blank lines and its habit of reading the millisecond field as an
//! integer rather than reinterpreting it.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// YouTube's own export format.
#[derive(Debug)]
pub struct Sbv;

impl Sbv {
    /// Parse one `h:mm:ss.fff,h:mm:ss.fff` line.
    fn parse_range(line: &str) -> Option<(TimeCode, TimeCode)> {
        let line = line.trim().replace('،', ",");
        let (start, end) = line.split_once(',')?;
        Some((parse_time(start)?, parse_time(end)?))
    }

    fn is_range(line: &str) -> bool {
        Self::parse_range(line).is_some()
    }
}

/// Parse `h:mm:ss.fff`, accepting `.` or `,` before the fraction.
fn parse_time(text: &str) -> Option<TimeCode> {
    let text = text.trim();
    let mut parts = text.split(':');
    let hours: i64 = parts.next()?.trim().parse().ok()?;
    let minutes: i64 = parts.next()?.trim().parse().ok()?;
    let seconds_and_ms = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }
    let (seconds, millis) = seconds_and_ms
        .split_once(['.', ','])
        .map(|(seconds, millis)| (seconds, Some(millis)))
        .unwrap_or((seconds_and_ms, None));
    let seconds: i64 = seconds.parse().ok()?;
    let millis: i64 = match millis {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if hours < 0
        || !(0..60).contains(&minutes)
        || !(0..60).contains(&seconds)
        || !(0..1000).contains(&millis)
    {
        return None;
    }
    let total_seconds = hours
        .checked_mul(3_600)?
        .checked_add(minutes * 60)?
        .checked_add(seconds)?;
    let milliseconds = total_seconds as f64 * 1000.0 + millis as f64;
    if !milliseconds.is_finite() || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(milliseconds))
}

impl SubtitleFormat for Sbv {
    fn extension(&self) -> &str {
        "sbv"
    }

    fn name(&self) -> &str {
        "YouTube sbv"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if lines.first().is_some_and(|line| {
            line.get(..6)
                .is_some_and(|head| head.eq_ignore_ascii_case("WEBVTT"))
        }) {
            return false;
        }
        let cues = lines.iter().filter(|line| Self::is_range(line)).count();
        let extension_matches = file_name.to_ascii_lowercase().ends_with(".sbv");
        cues > 0
            && (extension_matches
                || cues * 2 >= lines.iter().filter(|l| !l.trim().is_empty()).count())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut current: Option<(TimeCode, TimeCode)> = None;
        let mut text = String::new();
        let mut errors = 0usize;

        let flush = |current: &mut Option<(TimeCode, TimeCode)>,
                     text: &mut String,
                     subtitle: &mut Subtitle| {
            if let Some((start, end)) = current.take() {
                let trimmed = text.trim().to_string();
                if !trimmed.is_empty() {
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, trimmed, start, end));
                }
            }
            text.clear();
        };

        for line in lines {
            if let Some((start, end)) = Self::parse_range(line) {
                flush(&mut current, &mut text, subtitle);
                current = Some((start, end));
            } else if current.is_some() {
                if line.trim().is_empty() {
                    flush(&mut current, &mut text, subtitle);
                } else {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(line.trim_end().replace('\0', " ").trim_end());
                }
            } else if !line.trim().is_empty() {
                errors += 1;
            }
        }
        flush(&mut current, &mut text, subtitle);
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an SBV cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            body.push_str(&format_time(&paragraph.start_time));
            body.push(',');
            body.push_str(&format_time(&paragraph.end_time));
            body.push_str(NEWLINE);
            body.push_str(&paragraph.text);
            body.push_str(NEWLINE);
            body.push_str(NEWLINE);
        }
        Ok(body.trim_end().to_string())
    }
}

fn format_time(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).round() as i64;
    let millis = total % 1000;
    let seconds = total / 1000 % 60;
    let minutes = total / 60_000 % 60;
    let hours = total / 3_600_000;
    format!("{hours}:{minutes:02}:{seconds:02}.{millis:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn an_sbv_fixture_reads_and_writes_back() {
        let source = "0:00:07.500,0:00:13.500\nIn the mountains above Musanze.\n\n0:00:14.000,0:00:17.000\nمرحبا بالعالم\n";
        let mut subtitle = Subtitle::empty();
        Sbv.load_subtitle(&mut subtitle, &lines(source), "test.sbv")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            7500.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");

        let written = Sbv.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        Sbv.load_subtitle(&mut reread, &lines(&written), "test.sbv")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "مرحبا بالعالم");
    }

    #[test]
    fn a_missing_blank_line_between_cues_is_tolerated() {
        let source = "0:00:01.000,0:00:02.000\nfirst\n0:00:03.000,0:00:04.000\nsecond";
        let mut subtitle = Subtitle::empty();
        Sbv.load_subtitle(&mut subtitle, &lines(source), "a.sbv")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "first");
        assert_eq!(subtitle.paragraphs[1].text, "second");
    }

    #[test]
    fn a_broken_time_code_is_not_claimed() {
        assert!(!Sbv.is_mine(&lines("0:99:01.000,0:00:02.000\nno"), "a.sbv"));
        assert!(!Sbv.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nno"), "a.srt"));
    }

    #[test]
    fn an_absurd_hour_field_is_refused_instead_of_overflowing() {
        assert!(parse_time("9223372036854775807:00:00.000").is_none());
        assert!(parse_time("-1:00:00.000").is_none());
        assert!(parse_time("0:00:01.000").is_some());
    }
}
