//! Time Codes Only 2 (`.txt`): a cue list of `h:mm:ss:ff<TAB>h:mm:ss:ff`
//! lines with no text.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/TimeCodesOnly2.cs`.
//!
//! # Documented differences
//!
//! - Line endings are `\n`, not `Environment.NewLine`.
//! - Only ASCII digits are accepted in the clock (the C# `\d` also matches
//!   non-ASCII decimal digits that its own parser rejects).
//! - A load that finds no cue returns [`FormatError::LoadFailed`] instead of
//!   silently producing an empty subtitle.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_unpadded_hours, parse_clock, renumber};
use crate::text::{NEWLINE, split_lines};
use crate::{FormatError, SubtitleFormat};

/// The two clock fields a cue line carries.
fn parse_line(line: &str) -> Option<(TimeCode, TimeCode)> {
    let mut fields = line.split('\t');
    let start = parse_clock(fields.next()?)?;
    let end = parse_clock(fields.next()?)?;
    if fields.next().is_some() {
        return None;
    }
    Some((start, end))
}

/// Time Codes Only 2 — `h:mm:ss:ff<TAB>h:mm:ss:ff` cue lines.
#[derive(Debug)]
pub struct TimeCodesOnly2;

impl SubtitleFormat for TimeCodesOnly2 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Time Codes Only 2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if parse_line(line.trim_end_matches('\r')).is_some() {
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
        let mut paragraphs = Vec::new();
        for line in split_lines(&lines.join(NEWLINE)) {
            if let Some((start, end)) = parse_line(&line) {
                paragraphs.push(Paragraph::new(0, String::new(), start, end));
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no time-code-only cue line found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&encode_clock_unpadded_hours(paragraph.start_time));
            output.push('\t');
            output.push_str(&encode_clock_unpadded_hours(paragraph.end_time));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        TimeCodesOnly2
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "1:01:08:05\t1:01:10:21\n00:01:12:04\t00:01:15:00\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(TimeCodesOnly2.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            3_668_209.0
        );
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].text, "");
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!TimeCodesOnly2.is_mine(&lines("00:00:01:00\t00:00:02:00 hello"), "a.txt"));
        assert!(!TimeCodesOnly2.is_mine(&lines("hello world"), "a.txt"));
        assert!(!TimeCodesOnly2.is_mine(&[], "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = TimeCodesOnly2.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, "1:01:08:05\t1:01:10:21\n0:01:12:04\t0:01:15:00\n");
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[1].end_time,
            subtitle.paragraphs[1].end_time
        );
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "\t\n",
            "::\t::\n",
            "9999999999999999999:00:00:00\t00:00:00:00\n",
            "00:00:00:00\t00:00:00:00\nnot a cue at all\n",
        ] {
            let source = lines(input);
            let _ = TimeCodesOnly2.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if TimeCodesOnly2
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = TimeCodesOnly2.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
