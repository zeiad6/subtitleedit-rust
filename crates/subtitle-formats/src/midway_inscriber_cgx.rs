//! Midway Inscriber CG-X (`.txt`): text followed by
//! `<hh:mm:ss:ff> <hh:mm:ss:ff>` at the end of a line.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/MidwayInscriberCGX.cs`.
//!
//! # Documented differences
//!
//! - The C# reader concatenates all lines into one string and then slices a
//!   fixed 11/15-character offset from the matching time code. The port scans
//!   each line for the trailing time-code pair, which accepts both the C#
//!   `text <start> <end>` shape and the writer's text-on-previous-line shape.
//! - A load that abandons a file with more than 1000 buffered text characters
//!   (the C# guard) returns a [`FormatError::LoadFailed`] instead of silently
//!   keeping the cues read so far.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_carried, parse_clock, renumber, visible_text};
use crate::text::{NEWLINE, split_lines};
use crate::{FormatError, SubtitleFormat};

/// Length of `<hh:mm:ss:ff> <hh:mm:ss:ff>`.
const TIME_SUFFIX_LEN: usize = 27;

/// Find the trailing time pair of a cue line and return its prefix and times.
fn parse_line(line: &str) -> Option<(&str, TimeCode, TimeCode)> {
    if !line.ends_with('>') || line.len() < TIME_SUFFIX_LEN {
        return None;
    }
    let at = line.len() - TIME_SUFFIX_LEN;
    let bytes = line.as_bytes();
    if bytes[at] != b'<'
        || bytes[at + 12] != b'>'
        || bytes[at + 13] != b' '
        || bytes[at + 14] != b'<'
        || bytes[at + 26] != b'>'
    {
        return None;
    }
    let start = parse_clock(line.get(at + 1..at + 12)?)?;
    let end = parse_clock(line.get(at + 15..at + 26)?)?;
    Some((&line[..at], start, end))
}

/// Midway Inscriber CG-X cue list.
#[derive(Debug)]
pub struct MidwayInscriberCGX;

impl SubtitleFormat for MidwayInscriberCGX {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Midway Inscriber CG-X"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !lines.iter().any(|line| line.contains("> <")) {
            return false;
        }
        lines
            .iter()
            .any(|line| parse_line(line.trim_end_matches('\r')).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut paragraphs = Vec::new();
        let mut pending: Vec<String> = Vec::new();
        let mut buffered = 0usize;
        for line in split_lines(&lines.join(NEWLINE)) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((prefix, start, end)) = parse_line(trimmed) {
                if !prefix.trim().is_empty() {
                    pending.push(prefix.trim().to_string());
                }
                if !pending.is_empty() {
                    paragraphs.push(Paragraph::new(0, pending.join(NEWLINE), start, end));
                }
                pending.clear();
                buffered = 0;
            } else {
                pending.push(trimmed.to_string());
                buffered += trimmed.len();
                if buffered > 1_000 {
                    return Err(FormatError::LoadFailed(
                        "too many unmatched text lines before a time code".to_string(),
                    ));
                }
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed("no Midway cue found".to_string()));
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
            output.push_str(&visible_text(&paragraph.text));
            output.push_str(NEWLINE);
            output.push('<');
            output.push_str(&encode_clock_carried(paragraph.start_time));
            output.push_str("> <");
            output.push_str(&encode_clock_carried(paragraph.end_time));
            output.push('>');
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
        MidwayInscriberCGX
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "Var vi bedre end japanerne\n\
eller bare mere heldige? <12:03:29:03> <12:03:35:06>\n\
Second cue line <12:03:36:00> <12:03:40:00>\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(MidwayInscriberCGX.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "Var vi bedre end japanerne\neller bare mere heldige?"
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second cue line");
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!MidwayInscriberCGX.is_mine(&lines("00:00:01:00 hello"), "a.txt"));
        assert!(!MidwayInscriberCGX.is_mine(&lines("a > b"), "a.txt"));
        assert!(!MidwayInscriberCGX.is_mine(&[], "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = MidwayInscriberCGX
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.contains("<12:03:29:03> <12:03:35:06>\n"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, subtitle.paragraphs[0].text);
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "<> <>\n",
            "<99:99:99:99> <99:99:99:99>\n",
            "text <00:00:01:00> <00:00:02:00\nextra\n",
            &"a".repeat(2_000)[..],
        ] {
            let source = lines(input);
            let _ = MidwayInscriberCGX.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if MidwayInscriberCGX
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = MidwayInscriberCGX
                    .to_text(&subtitle, String::new())
                    .unwrap();
            }
        }
    }
}
