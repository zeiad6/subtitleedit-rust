//! Sony DVD Architect (`.sub`) reader/writer.
//!
//! The C# reference is `SonyDVDArchitect.cs`. A cue is one line:
//!
//! ```text
//! 00:04:10:92 - 00:04:13:32  \tRaise Yourself To Help Mankind
//! ```
//!
//! The clocks are `hh:mm:ss:cs` (centiseconds), the hyphen is surrounded by at
//! least one space on each side, and whitespace before the text is skipped. A
//! `|` inside the text is a line break; the writer instead puts a carriage
//! return in the line, which the shared line splitter reads back as a break.
//! Additional physical lines after a cue are appended to it while it has fewer
//! than five lines, matching the C# reader.
//!
//! Documented limits:
//!
//! - centiseconds are the format's resolution, so the writer truncates the
//!   millisecond field to a multiple of 10 ms;
//! - the C# reader never validates minute/second ranges; this port rejects a
//!   clock field of 60 or more rather than constructing a bogus time;
//! - HTML tags are removed on write, as the C# `HtmlUtil.RemoveHtmlTags` call
//!   does.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The most lines a cue may grow to through continuation lines.
const MAX_CUE_LINES: usize = 5;

/// Sony DVD Architect (`.sub`).
#[derive(Debug)]
pub struct SonyDvdArchitect;

impl SonyDvdArchitect {
    /// Parse one `hh:mm:ss:cs` clock token.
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
        let centiseconds: i64 = text.get(9..11)?.parse().ok()?;
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        let milliseconds = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(centiseconds.checked_mul(10)?)?;
        if (0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS as i64).contains(&milliseconds) {
            Some(TimeCode::new(milliseconds as f64))
        } else {
            None
        }
    }

    /// Parse one complete cue line.
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let bytes = line.as_bytes();
        if bytes.len() < 26 {
            return None;
        }
        let start = Self::parse_clock(line.get(0..11)?)?;
        // The separator is one or more spaces, a hyphen and one or more spaces.
        let mut index = 11usize;
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        if index == 11 || bytes.get(index) != Some(&b'-') {
            return None;
        }
        index += 1;
        let spaces = index;
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        if index == spaces {
            return None;
        }
        let end = Self::parse_clock(line.get(index..index + 11)?)?;
        let text = line.get(index + 11..).unwrap_or_default().trim_start();
        Some((start, end, text.replace('|', NEWLINE)))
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

    /// The C# writer's `hh:mm:ss:cs` clock.
    fn format_clock(time: &TimeCode) -> String {
        let (hours, minutes, seconds, milliseconds) = Self::split_clock(time);
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            milliseconds / 10
        )
    }
}

/// Count the lines in a cue; an empty text has no line.
fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

impl SubtitleFormat for SonyDvdArchitect {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "Sony DVDArchitect"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        let mut current_lines: Option<usize> = None;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if Self::parse_cue(line).is_some() {
                cues += 1;
                current_lines = Some(1);
            } else if let Some(count) = current_lines.as_mut()
                && *count < MAX_CUE_LINES
            {
                *count += 1;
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
            if raw.trim().is_empty() {
                continue;
            }
            if let Some((start, end, text)) = Self::parse_cue(raw) {
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, start, end));
                continue;
            }
            match subtitle.paragraphs.last_mut() {
                Some(paragraph) if line_count(&paragraph.text) < MAX_CUE_LINES => {
                    paragraph.text.push('\n');
                    paragraph.text.push_str(raw.trim());
                }
                _ => errors += 1,
            }
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Sony DVD Architect cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r");
            output.push_str(&format!(
                "{} - {}  \t{}",
                Self::format_clock(&paragraph.start_time),
                Self::format_clock(&paragraph.end_time),
                text
            ));
            output.push_str(NEWLINE);
        }
        Ok(format!("{}\n\n\n", output.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{AdobeEncore, AdobeEncoreVariant, MicroDvd, SubViewer2, TmPlayer};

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
        SonyDvdArchitect
            .load_subtitle(&mut subtitle, &lines, "clip.sub")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn unicode_arabic_and_centisecond_times_round_trip() {
        let original = subtitle(&[
            ("Très bien\nمرحبا بالعالم", 1_050.0, 2_080.0),
            ("第二行", 3_020.0, 4_090.0),
        ]);
        let text = SonyDvdArchitect
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(
            text.starts_with("00:00:01:05 - 00:00:02:08  \tTrès bien\rمرحبا بالعالم"),
            "{text:?}"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\nمرحبا بالعالم");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_050.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            2_080.0
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            3_020.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            4_090.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "第二行");
    }

    #[test]
    fn the_fixture_from_the_csharp_comment_loads() {
        let text = "00:04:10:92 - 00:04:13:32  \tRaise Yourself To Help Mankind\n\
                    00:04:27:92 - 00:04:30:92    الجهة المتولية للمسئولية الاجتماعية لشركتنا.";
        let reloaded = load(text);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "Raise Yourself To Help Mankind"
        );
        assert_eq!(
            reloaded.paragraphs[1].text,
            "الجهة المتولية للمسئولية الاجتماعية لشركتنا."
        );
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            250_920.0
        );
    }

    #[test]
    fn continuation_lines_are_appended_until_five_lines() {
        let text = "00:00:01:00 - 00:00:02:00  \tone\ntwo\nthree\nfour\nfive\nsix";
        let reloaded = load(text);
        assert_eq!(reloaded.paragraphs[0].text, "one\ntwo\nthree\nfour\nfive");
        assert_eq!(reloaded.len(), 1);
    }

    #[test]
    fn detection_is_shape_based_and_loses_no_existing_format() {
        let sony = vec!["00:00:01:00 - 00:00:02:00  \thello".to_string()];
        assert!(SonyDvdArchitect.is_mine(&sony, "clip.sub"));

        let adobe = vec!["00:00:01:00 00:00:02:00 hello".to_string()];
        assert!(!SonyDvdArchitect.is_mine(&adobe, "clip.sub"));
        let microdvd = vec!["{0}{48}hello".to_string()];
        assert!(!SonyDvdArchitect.is_mine(&microdvd, "clip.sub"));
        let subviewer = vec![
            "[INFORMATION]".to_string(),
            "[SUBTITLE]".to_string(),
            "00:00:01.00,00:00:02.00".to_string(),
            "hello".to_string(),
        ];
        assert!(!SonyDvdArchitect.is_mine(&subviewer, "clip.sub"));
        assert!(!SonyDvdArchitect.is_mine(&["garbage".to_string()], "clip.sub"));
    }

    #[test]
    fn tmplayer_also_matches_the_shape_so_registry_order_matters() {
        let lines = vec!["00:00:01:00 - 00:00:02:00  \thello".to_string()];
        assert!(TmPlayer.is_mine(&lines, "clip.sub"));
        let detected = crate::FormatRegistry::detect_best(&lines, "clip.sub")
            .expect("a format claims the file");
        assert_eq!(detected.name(), "Sony DVDArchitect");
        assert!(!AdobeEncore::new(AdobeEncoreVariant::Standard).is_mine(&lines, "clip.sub"));
        assert!(!MicroDvd.is_mine(&lines, "clip.sub"));
        assert!(!SubViewer2.is_mine(&lines, "clip.sub"));
    }

    #[test]
    fn malformed_times_are_rejected() {
        let bad = vec![
            "00:61:01:00 - 00:00:02:00  \thello".to_string(),
            "00:00:01:00-00:00:02:00 hello".to_string(),
            "not a cue".to_string(),
        ];
        assert!(!SonyDvdArchitect.is_mine(&bad, "clip.sub"));
        let mut subtitle = Subtitle::empty();
        assert!(
            SonyDvdArchitect
                .load_subtitle(&mut subtitle, &bad, "clip.sub")
                .is_err()
        );
    }
}
