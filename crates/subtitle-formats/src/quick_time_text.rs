//! QuickTime text (`.txt`): a `{QTtext}` header followed by
//! `[hh:mm:ss.ff]` start/end stamps.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/QuickTimeText.cs`.
//!
//! # Documented differences
//!
//! - The C# `IsMine` also rejects files claimed by `UnknownSubtitle80`; that
//!   format is not ported, so the port relies on the `{QTtext}` /
//!   `{timeScale:` header and a complete start/end pair instead.
//! - A blank line between cues is preserved as a cue line break in C#; the
//!   port ignores blank lines, as the writer never emits them.
//! - A load that finds no complete cue returns [`FormatError::LoadFailed`].

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock, parse_clock, renumber, visible_text};
use crate::text::{NEWLINE, split_lines};
use crate::{FormatError, SubtitleFormat};

/// The header lines a QuickTime text file carries.
fn is_header(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("{QTtext}")
        || trimmed.starts_with("{plain}")
        || trimmed.starts_with("{timeScale:")
        || trimmed.starts_with("{width:")
        || trimmed.starts_with("{timestamps:")
}

/// Split a `[hh:mm:ss.ff]` stamp into its time and any text after it.
fn parse_stamp(line: &str) -> Option<(TimeCode, String)> {
    let close = line.find(']')?;
    let clock = line.get(1..close)?.replace('.', ":");
    let time = parse_clock(&clock)?;
    let text = line.get(close + 1..).unwrap_or_default().trim().to_string();
    Some((time, text))
}

fn is_stamp(line: &str) -> bool {
    line.trim_start().starts_with('[') && parse_stamp(line.trim_start()).is_some()
}

/// `[hh:mm:ss.ff]` — the writer's frame separator is a dot, the clock's is a colon.
fn encode_stamp(time: TimeCode) -> String {
    let clock = encode_clock(time);
    let (whole, frames) = clock.rsplit_once(':').unwrap_or((&clock, "00"));
    format!("[{whole}.{frames}]")
}

/// QuickTime text cue list.
#[derive(Debug)]
pub struct QuickTimeText;

impl SubtitleFormat for QuickTimeText {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "QuickTime text"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if lines.is_empty() || lines[0].starts_with("{\\rtf") {
            return false;
        }
        if !lines.iter().any(|line| is_header(line)) {
            return false;
        }
        let stamps = lines.iter().filter(|line| is_stamp(line)).count();
        stamps >= 2
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut paragraphs = Vec::new();
        let mut current: Option<Paragraph> = None;
        for line in split_lines(&lines.join(NEWLINE)) {
            if line.trim().is_empty() || is_header(&line) {
                continue;
            }
            if let Some((time, trailing)) = parse_stamp(&line) {
                match current.take() {
                    Some(mut paragraph) if !paragraph.text.is_empty() => {
                        paragraph.end_time = time;
                        paragraphs.push(paragraph);
                        current = Some(Paragraph::new(0, trailing, time, time));
                    }
                    Some(mut paragraph) => {
                        paragraph.end_time = time;
                        if !trailing.is_empty() {
                            paragraph.text = trailing;
                        }
                        current = Some(paragraph);
                    }
                    None => current = Some(Paragraph::new(0, trailing, time, time)),
                }
            } else if let Some(paragraph) = current.as_mut() {
                if paragraph.text.is_empty() {
                    paragraph.text = line.clone();
                } else {
                    paragraph.text.push_str(NEWLINE);
                    paragraph.text.push_str(&line);
                }
            } else {
                return Err(FormatError::LoadFailed(
                    "text before the first QuickTime stamp".to_string(),
                ));
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no complete QuickTime cue found".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(concat!(
            "{QTtext} {font:Tahoma}\n",
            "{plain} {size:20}\n",
            "{timeScale:30}\n",
            "{width:160} {height:32}\n",
            "{timestamps:absolute} {language:0}\n",
        ));
        for paragraph in &subtitle.paragraphs {
            output.push_str(&encode_stamp(paragraph.start_time));
            output.push_str(NEWLINE);
            output.push_str(&visible_text(&paragraph.text));
            output.push_str(NEWLINE);
            output.push_str(&encode_stamp(paragraph.end_time));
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
        QuickTimeText
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "{QTtext} {font:Tahoma}\n\
{plain} {size:20}\n\
{timeScale:30}\n\
{timestamps:absolute} {language:0}\n\
[00:00:07.12]\n\
d'etre perdu\n\
[00:00:17.06]\n\
[00:00:26.26]\n\
tout le temps,\n\
[00:00:35.08]\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(QuickTimeText.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "d'etre perdu");
        assert_eq!(subtitle.paragraphs[1].text, "tout le temps,");
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!QuickTimeText.is_mine(&lines("00:00:01:00 hello"), "a.txt"));
        assert!(!QuickTimeText.is_mine(
            &lines("{\\rtf stuff\n[00:00:01.00]\n[00:00:02.00]"),
            "a.txt"
        ));
        assert!(!QuickTimeText.is_mine(&[], "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = QuickTimeText.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("[00:00:07.12]\nd'etre perdu\n[00:00:17.06]\n"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, subtitle.paragraphs[0].text);
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "{QTtext}\n",
            "{QTtext}\n[bad]\n[00:00:02.00]\n",
            "{QTtext}\n[99:99:99.99]\n[99:99:99.99]\n",
            "{QTtext}\n[00:00:01.00]\n",
        ] {
            let source = lines(input);
            let _ = QuickTimeText.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if QuickTimeText
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = QuickTimeText.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
