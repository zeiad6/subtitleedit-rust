//! Speechmatics (`.txt`): transcript cues delimited by
//! `<time=SECONDS>` markers.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/Speechmatics.cs`.
//!
//! # Documented differences
//!
//! - Lines are joined with `\n` before scanning so a cue's own line break is
//!   preserved (the C# reader uses `AppendLine` for the same reason).
//! - Seconds are formatted with Rust's shortest-round-trip decimal instead of
//!   .NET's `double.ToString(InvariantCulture)`; integral seconds are written
//!   without a decimal point in both.
//! - A load that finds no well-formed time pair returns
//!   [`FormatError::LoadFailed`] instead of an empty subtitle.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

const MARKER: &str = "<time=";

/// Scan all complete `<time=start>text<time=end>` triples in a document.
fn parse(document: &str) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut search_from = 0usize;
    while let Some(relative) = document[search_from..].find(MARKER) {
        let start_at = search_from + relative;
        let Some(start_close) = document[start_at..].find('>') else {
            break;
        };
        let start_close = start_at + start_close;
        let start_value = document[start_at + MARKER.len()..start_close].trim();
        let Some(next_at_relative) = document[start_close..].find(MARKER) else {
            break;
        };
        let next_at = start_close + next_at_relative;
        let text = document[start_close + 1..next_at].trim();
        let Some(end_close_relative) = document[next_at..].find('>') else {
            break;
        };
        let end_close = next_at + end_close_relative;
        let end_value = document[next_at + MARKER.len()..end_close].trim();
        if let (Ok(start_seconds), Ok(end_seconds)) =
            (start_value.parse::<f64>(), end_value.parse::<f64>())
            && start_seconds.is_finite()
            && end_seconds.is_finite()
            && start_seconds >= 0.0
            && end_seconds >= 0.0
        {
            paragraphs.push(Paragraph::new(
                0,
                text.to_string(),
                TimeCode::new(start_seconds * 1_000.0),
                TimeCode::new(end_seconds * 1_000.0),
            ));
        }
        search_from = end_close + 1;
    }
    paragraphs
}

/// Speechmatics transcript.
#[derive(Debug)]
pub struct Speechmatics;

impl SubtitleFormat for Speechmatics {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Speechmatics"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = lines.join(NEWLINE);
        if joined.matches(MARKER).count() < 2 {
            return false;
        }
        let paragraphs = parse(&joined);
        !paragraphs.is_empty()
            && paragraphs
                .iter()
                .any(|paragraph| !paragraph.text.is_empty())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs: Vec<Paragraph> = parse(&lines.join(NEWLINE))
            .into_iter()
            .filter(|paragraph| !paragraph.text.is_empty())
            .collect();
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Speechmatics time pair found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.header.clear();
        subtitle.footer.clear();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(MARKER);
            output.push_str(&paragraph.start_time.total_seconds().to_string());
            output.push('>');
            output.push_str(&paragraph.text.replace(NEWLINE, " "));
            output.push_str(MARKER);
            output.push_str(&paragraph.end_time.total_seconds().to_string());
            output.push_str("> ");
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::visible_character_count;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        Speechmatics
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "<time=1.5>Hello world <time=4.25> <time=5>Here,with a line\n\
break. <time=8> ";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(Speechmatics.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_500.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Here,with a line\nbreak.");
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!Speechmatics.is_mine(&lines("00:00:01:00 hello"), "a.txt"));
        assert!(!Speechmatics.is_mine(&lines("<time=x>hello<time=4>"), "a.txt"));
        assert!(!Speechmatics.is_mine(&[], "a.txt"));
        // One marker is a truncated pair, not a transcript.
        assert!(!Speechmatics.is_mine(&lines("<time=1>hello"), "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = Speechmatics.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("<time=1.5>Hello world<time=4.25> "));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].start_time,
            subtitle.paragraphs[0].start_time
        );
        assert!(visible_character_count(&reloaded.paragraphs[1].text) > 0);
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "<time=",
            "<time=>x<time=>",
            "<time=1>x",
            "<time=NaN>x<time=4>",
            "<time=1e300>x<time=4>",
            "<time=1>text<time=2>tail<time=3>more<time=4>",
        ] {
            let source = lines(input);
            let _ = Speechmatics.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if Speechmatics
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = Speechmatics.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
