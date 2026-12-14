//! SubViewer 1.0 (`.sub`) reader/writer.
//!
//! The document is a `[TITLE]`/`[AUTHOR]`/`[BEGIN]` header, then one cue per
//! pair of second-precision brackets:
//!
//! ```text
//! [TITLE]
//! Example
//! ...
//! [BEGIN]
//! ******** START SCRIPT ********
//! [00:00:01]
//! First line|Second line
//! [00:00:03]
//!
//! [end]
//! ******** END SCRIPT ********
//! ```
//!
//! The C# reference is `SubViewer10`. A cue's text is one line; `|` is the line
//! break. The port joins additional text lines with a newline rather than
//! dropping them, so a hand-edited file keeps its second line.
//!
//! Documented limits:
//!
//! - times have whole-second precision, so the writer truncates milliseconds;
//! - the reader does not validate the `[AUTHOR]`/`[SOURCE]`/`[DELAY]` values;
//! - an unmatched start bracket at the end of the file is dropped, as in C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// SubViewer 1.0.
#[derive(Debug)]
pub struct SubViewer1;

impl SubViewer1 {
    /// Parse one `[hh:mm:ss]` bracket.
    fn parse_bracket(line: &str) -> Option<TimeCode> {
        let line = line.trim();
        let inner = line.strip_prefix('[')?.strip_suffix(']')?;
        let mut fields = inner.split(':');
        let hours: i64 = fields.next()?.parse().ok()?;
        let minutes: i64 = fields.next()?.parse().ok()?;
        let seconds: i64 = fields.next()?.parse().ok()?;
        if fields.next().is_some() || minutes >= 60 || seconds >= 60 {
            return None;
        }
        let milliseconds = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1000)?)?;
        if (0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS as i64).contains(&milliseconds) {
            Some(TimeCode::new(milliseconds as f64))
        } else {
            None
        }
    }

    fn is_bracket(line: &str) -> bool {
        Self::parse_bracket(line).is_some()
    }

    fn format_bracket(time: &TimeCode) -> String {
        let total = time.total_milliseconds().max(0.0) as i64;
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        format!("[{hours:02}:{minutes:02}:{seconds:02}]")
    }
}

/// Push the cue being accumulated, dropping an empty one.
fn push_cue(subtitle: &mut Subtitle, start: TimeCode, end: TimeCode, text: &mut String) {
    let trimmed = text.trim_end().to_string();
    if !trimmed.is_empty() {
        subtitle
            .paragraphs
            .push(Paragraph::new(0, trimmed, start, end));
    }
    text.clear();
}

impl SubtitleFormat for SubViewer1 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "SubViewer 1.0"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let brackets = lines.iter().filter(|line| Self::is_bracket(line)).count();
        brackets >= 2
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        #[derive(PartialEq)]
        enum Expect {
            Start,
            Text,
            End,
        }
        let mut expecting = Expect::Start;
        let mut start = TimeCode::new(0.0);
        let mut text = String::new();
        let mut errors = 0usize;
        for line in lines {
            if let Some(time) = Self::parse_bracket(line) {
                match expecting {
                    Expect::Start => {
                        start = time;
                        expecting = Expect::Text;
                    }
                    Expect::End => {
                        push_cue(subtitle, start, time, &mut text);
                        expecting = Expect::Start;
                    }
                    Expect::Text => errors += 1,
                }
                continue;
            }
            match expecting {
                Expect::Text => {
                    if !line.trim().is_empty() {
                        text = line.trim_end().replace('|', "\n");
                        expecting = Expect::End;
                    }
                }
                Expect::End => {
                    if !line.trim().is_empty() {
                        // Hand-edited files sometimes put a second line here even
                        // though the format has `|`; keep it.
                        text.push('\n');
                        text.push_str(line.trim_end());
                    }
                }
                Expect::Start => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() && !trimmed.starts_with('[') && !trimmed.starts_with('*')
                    {
                        errors += 1;
                    }
                }
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a SubViewer 1.0 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = format!(
            "[TITLE]\n{title}\n[AUTHOR]\n[SOURCE]\n[PRG]\n[FILEPATH]\n[DELAY]\n0\n[CD TRACK]\n0\n[BEGIN]\n******** START SCRIPT ********\n"
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str(&Self::format_bracket(&paragraph.start_time));
            output.push('\n');
            output.push_str(
                &paragraph
                    .text
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .replace('\n', "|"),
            );
            output.push('\n');
            output.push_str(&Self::format_bracket(&paragraph.end_time));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        output.push_str("[end]\n******** END SCRIPT ********\n");
        Ok(output.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> &'static str {
        "[TITLE]\nExample\n[AUTHOR]\n[SOURCE]\n[PRG]\n[FILEPATH]\n[DELAY]\n0\n[CD TRACK]\n0\n[BEGIN]\n******** START SCRIPT ********\n[00:00:01]\nFirst|Second\n[00:00:03]\n\n[end]\n******** END SCRIPT ********"
    }

    #[test]
    fn a_subviewer_1_file_reads_and_writes_back() {
        let format = SubViewer1;
        assert!(format.is_mine(&lines(sample()), "a.sub"));
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(sample()), "a.sub")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "First\nSecond");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);

        let written = format.to_text(&subtitle, "Example".to_string()).unwrap();
        assert!(written.contains("[00:00:01]\nFirst|Second\n[00:00:03]"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.sub")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "First\nSecond");
    }

    #[test]
    fn a_second_text_line_is_kept_instead_of_dropped() {
        let source = "[BEGIN]\n[00:00:01]\nfirst\nsecond\n[00:00:02]";
        let mut subtitle = Subtitle::empty();
        SubViewer1
            .load_subtitle(&mut subtitle, &lines(source), "a.sub")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "first\nsecond");
    }

    #[test]
    fn malformed_brackets_are_not_claimed() {
        assert!(!SubViewer1.is_mine(&lines("[00:99:01]\ntext\n[00:00:02]"), "a.sub"));
        assert!(!SubViewer1.is_mine(&lines("00:00:01.00,00:00:02.00\nhello"), "a.sub"));
        assert!(!SubViewer1.is_mine(&lines("[00:00:01]\nhello"), "a.sub"));
        assert!(SubViewer1.is_mine(&lines("[00:00:01]\nhello\n[00:00:02]"), "a.sub"));
    }

    #[test]
    fn unicode_text_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "مرحبا|بالعالم",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = SubViewer1.to_text(&subtitle, "عنوان".to_string()).unwrap();
        let mut reread = Subtitle::empty();
        SubViewer1
            .load_subtitle(&mut reread, &lines(&written), "a.sub")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "مرحبا\nبالعالم");
    }

    #[test]
    fn hostile_time_fields_do_not_overflow() {
        assert!(SubViewer1::parse_bracket("[9223372036854775807:00:00]").is_none());
        assert!(SubViewer1::parse_bracket("[00:00:60]").is_none());
        assert!(SubViewer1::parse_bracket("[00:00:59]").is_some());
    }
}
