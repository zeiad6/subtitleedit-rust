//! MPlayer2 (`.txt`) reader/writer.
//!
//! MPlayer2 stores centiseconds in brackets and joins the lines of one cue
//! with `|`: `[123][456]first line|second line`. A `/` at the start of a line
//! or cue marks italics. The C# implementation is `MPlayer2`; this port keeps
//! its repair of an empty first bracket and its zero-time repairs.
//!
//! The extension is configurable in the C# application (`.`txt` by default); a
//! Rust build has no settings store yet, so it is `.txt` here.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// MPlayer2's centisecond-based subtitle format.
#[derive(Debug)]
pub struct MPlayer2;

impl MPlayer2 {
    /// Repair an empty first time code and spaces inside the header, the two
    /// edits the C# reader accepts before matching.
    fn normalize(line: &str) -> String {
        let mut text = line.to_string();
        let Some(first_close) = text.find(']') else {
            return text;
        };
        let Some(second_offset) = text[first_close + 1..].find(']') else {
            return text;
        };
        let mut header_end = first_close + 1 + second_offset;
        if second_offset + first_close + 2 < text.len()
            && let Some(empty) = text[..header_end].find("[]")
        {
            text.insert(empty + 1, '0');
            header_end += 1;
        }
        while let Some(space) = text.find(' ') {
            if space >= header_end {
                break;
            }
            text.remove(space);
            header_end -= 1;
        }
        text
    }

    fn parse_cue(line: &str) -> Option<(i64, i64, String)> {
        let text = Self::normalize(line);
        let rest = text.strip_prefix('[')?;
        let (start, rest) = rest.split_once(']')?;
        let start: i64 = start.trim().parse().ok()?;
        let rest = rest.strip_prefix('[')?;
        let (end, cue_text) = rest.split_once(']')?;
        let end: i64 = end.trim().parse().ok()?;
        Some((start, end, cue_text.to_string()))
    }

    /// Turn the MPlayer2 `/` and `|` markers into internal HTML and newlines.
    fn decode_text(text: &str) -> String {
        let mut decoded = text.to_string();
        if let Some(body) = decoded.strip_prefix('/') {
            if !decoded.contains('|') || decoded.contains("|/") {
                decoded = format!(
                    "<i>{}</i>",
                    body.trim_start_matches('/').replace("|/", NEWLINE)
                );
            } else if decoded.contains('|') {
                // This branch closes the italics at the line break and leaves
                // the following lines plain, so there is no closing tag here.
                decoded = format!(
                    "<i>{}",
                    body.trim_start_matches('/')
                        .replace('|', &format!("</i>{NEWLINE}"))
                );
            }
        } else if decoded.contains("|/") {
            decoded = format!("{}</i>", decoded.replace("|/", &format!("{NEWLINE}<i>")));
        }
        decoded.replace('|', NEWLINE)
    }

    /// Replace the internal tags with MPlayer2's line markers.
    fn encode_text(text: &str) -> String {
        let normalized = text.replace("\r\n", NEWLINE).replace('\r', NEWLINE);
        let mut output = String::new();
        let mut italic_on = false;
        for (index, line) in normalized.split('\n').enumerate() {
            if index > 0 {
                output.push('|');
            }
            let starts_italic = line.starts_with("<i>") || italic_on;
            if starts_italic {
                italic_on = true;
                output.push('/');
            }
            if line.contains("</i>") {
                italic_on = false;
            }
            output.push_str(&strip_html_tags(line));
        }
        output
    }
}

impl SubtitleFormat for MPlayer2 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "MPlayer2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut valid = 0usize;
        let mut errors = 0usize;
        for line in lines {
            // Every text file decodes with a trailing blank line; a blank is
            // not evidence against the format.
            if line.trim().is_empty() {
                continue;
            }
            let starts_early = line.find('[').is_some_and(|index| index < 10);
            if line.len() < 250 && starts_early && Self::parse_cue(line).is_some() {
                valid += 1;
            } else {
                errors += 1;
            }
        }
        valid > 0 && valid > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut errors = 0usize;
        for line in lines {
            let Some((start, end, text)) = Self::parse_cue(line) else {
                errors += 1;
                continue;
            };
            let mut start_seconds = start as f64 / 10.0;
            let mut end_seconds = end as f64 / 10.0;
            if start_seconds.abs() < 0.01
                && let Some(previous) = subtitle.paragraphs.last()
            {
                start_seconds = previous.end_time.total_milliseconds() / 1000.0 + 0.1;
            }
            if end_seconds.abs() < 0.01 {
                end_seconds = start_seconds;
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                Self::decode_text(&text),
                TimeCode::new(start_seconds * 1000.0),
                TimeCode::new(end_seconds * 1000.0),
            ));
        }
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an MPlayer2 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            // The C# truncates the centisecond count rather than rounding it.
            let start = (paragraph.start_time.total_milliseconds() / 100.0) as i64;
            let end = (paragraph.end_time.total_milliseconds() / 100.0) as i64;
            body.push_str(&format!(
                "[{}][{}]{}",
                start,
                end,
                Self::encode_text(&paragraph.text)
            ));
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
    fn an_mplayer2_fixture_reads_and_writes_back() {
        let source = "[0][24]First line|second line\n[24][48]مرحبا بالعالم\n";
        let mut subtitle = Subtitle::empty();
        MPlayer2
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2400.0);
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");

        let written = MPlayer2.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, source.trim_end());
    }

    #[test]
    fn the_italic_marker_covers_the_lines_it_marks() {
        let source = "[10][20]/italic first|second\n";
        let mut subtitle = Subtitle::empty();
        MPlayer2
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "<i>italic first</i>\nsecond");
    }

    #[test]
    fn an_empty_time_code_is_repaired_and_zero_start_follows_the_previous_cue() {
        let source = "[0][10]first\n[][20]second\n";
        let mut subtitle = Subtitle::empty();
        MPlayer2
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "first");
        // The empty start is repaired to 0, then follows the first cue's end.
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            1100.0
        );
    }

    #[test]
    fn a_file_of_prose_is_not_claimed() {
        assert!(!MPlayer2.is_mine(&lines("no brackets here\n"), "a.txt"));
        assert!(MPlayer2.is_mine(&lines("[0][10]a\n"), "a.txt"));
    }
}
