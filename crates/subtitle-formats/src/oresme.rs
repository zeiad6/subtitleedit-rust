//! Oresme (`.txt`): `hh:mm:ss:ff{tags}text` start-only cue lines.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/Oresme.cs`.
//!
//! The file starts with a `00:00:00:00{BC}{W2710}` header. Each cue carries a
//! start time and style blocks in braces; end times are derived from the next
//! cue's start (24 ms gap) and, for the last cue, from the reading speed of
//! its text. `{N}` is a line break.
//!
//! # Documented differences
//!
//! - The C# default `MinimumMillisecondsBetweenLines` (24 ms) and
//!   `SubtitleOptimalCharactersPerSeconds` (15) are used as constants; there
//!   is no process-wide settings object.
//! - Extracting the text drops every `{...}` block, including ones the writer
//!   did not emit, matching the C# brace scan.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_carried, parse_clock, renumber};
use crate::text::{NEWLINE, optimal_display_milliseconds, split_lines, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

const HEADER: &str = "00:00:00:00{BC}{W2710}";
const TAGS: &str = "{Bottom}{Open Caption}{Center}{White}{Font Arial GVP Bold}";
const GAP_MS: f64 = 24.0;
const CHARACTERS_PER_SECOND: f64 = 15.0;

/// Split a cue line into its clock and the text outside the brace blocks.
fn parse_cue(line: &str) -> Option<(TimeCode, String)> {
    if line.len() < 12
        || line.as_bytes()[11] != b'{'
        || !line.as_bytes()[..11]
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b':')
    {
        return None;
    }
    let time = parse_clock(line.get(0..11)?)?;
    let text = text_after_tags(&line[11..]);
    if text.is_empty() {
        return None;
    }
    Some((time, text))
}

/// Remove every `{...}` block and turn `{N}` into a line break first.
fn text_after_tags(text: &str) -> String {
    let expanded = text.replace("{N}", NEWLINE);
    let mut output = String::with_capacity(expanded.len());
    let mut in_tag = false;
    for c in expanded.chars() {
        match c {
            '{' => in_tag = true,
            '}' => in_tag = false,
            _ if !in_tag => output.push(c),
            _ => {}
        }
    }
    output.trim().to_string()
}

/// Oresme start-only cue list.
#[derive(Debug)]
pub struct Oresme;

impl SubtitleFormat for Oresme {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Oresme"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let cues = lines
            .iter()
            .filter(|line| parse_cue(line.trim_end_matches('\r')).is_some())
            .count();
        let has_header = lines.iter().any(|line| line.trim() == HEADER);
        cues >= 2 || (has_header && cues >= 1)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut paragraphs: Vec<Paragraph> = split_lines(&lines.join(NEWLINE))
            .iter()
            .filter_map(|line| parse_cue(line.trim()))
            .map(|(start, text)| Paragraph::new(0, text, start, start))
            .collect();
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed("no Oresme cue found".to_string()));
        }
        for index in 0..paragraphs.len() {
            let end = if index + 1 < paragraphs.len() {
                (paragraphs[index + 1].start_time.total_milliseconds() - GAP_MS).max(0.0)
            } else {
                paragraphs[index].start_time.total_milliseconds()
                    + optimal_display_milliseconds(&paragraphs[index].text, CHARACTERS_PER_SECOND)
            };
            paragraphs[index].end_time = TimeCode::new(end);
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(HEADER);
        output.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text).replace(NEWLINE, "{N}");
            output.push_str(&encode_clock_carried(paragraph.start_time));
            output.push_str(TAGS);
            output.push_str(&text);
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
        Oresme
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "00:00:00:00{BC}{W2710}\n\
10:00:00:15{Bottom}{Open Caption}{Center}{White}{Font Arial GVP Bold}We view\n\
10:00:17:06{Bottom}{Open Caption}{Center}{White}{Font Arial GVP Bold}Lufa Farms as{N}an agrotechnology business\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(Oresme.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "We view");
        assert_eq!(
            subtitle.paragraphs[1].text,
            "Lufa Farms as\nan agrotechnology business"
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            36_017_250.0 - GAP_MS
        );
        assert!(subtitle.paragraphs[1].end_time.total_milliseconds() > 36_017_250.0);
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!Oresme.is_mine(&lines("00:00:01:00 hello\n00:00:02:00 world"), "a.txt"));
        assert!(!Oresme.is_mine(&lines("00:00:00:00{BC}{W2710}"), "a.txt"));
        assert!(!Oresme.is_mine(&[], "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = Oresme.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with(HEADER));
        assert!(written.contains("10:00:17:06{Bottom}"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[1].text, subtitle.paragraphs[1].text);
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            ":::::::::::{tags}x\n",
            "99:99:99:99{tag}x\n",
            "00:00:01:00{N}\n",
            "00:00:01:00{tag}<b>x</b>\n00:00:02:00{tag}y\n",
        ] {
            let source = lines(input);
            let _ = Oresme.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if Oresme
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = Oresme.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
