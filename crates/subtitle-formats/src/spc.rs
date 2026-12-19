//! DVD Junior SPC (`.spc`): `hh:mm:ss:ff&hh:mm:ss:ff#text` cue lines.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/Spc.cs`.
//!
//! It is Spruce STL with `&` and `#` instead of the two commas, so a cue also
//! uses `|` for a line break and `^I` / `^B` / `^U` style toggles. The port
//! decodes those toggles exactly as the Spruce reader does; the writer strips
//! tags and writes plain text, as the C# writer does. The C# encoder derives
//! the frame field from `TimeCode.Milliseconds` (the sub-second component),
//! so a cue whose seconds carry a frame remainder can shift by up to one
//! second on write; the port keeps that behaviour.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock, parse_clock, renumber};
use crate::text::{NEWLINE, split_lines, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let bytes = line.as_bytes();
    if bytes.len() < 24 || bytes.get(11) != Some(&b'&') || bytes.get(23) != Some(&b'#') {
        return None;
    }
    let start = parse_clock(line.get(0..11)?)?;
    let end = parse_clock(line.get(12..23)?)?;
    let text = decode_toggles(&line[24..].replace('|', NEWLINE));
    Some((start, end, text))
}

/// The `^I` / `^B` / `^U` pair toggles used by Spruce and SPC.
fn decode_toggles(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut italic = false;
    let mut bold = false;
    let mut underline = false;
    while let Some(c) = chars.next() {
        if c == '^' {
            let toggle = chars.peek().copied();
            match toggle {
                Some('I') => {
                    output.push_str(if italic { "</i>" } else { "<i>" });
                    italic = !italic;
                    chars.next();
                    continue;
                }
                Some('B') => {
                    output.push_str(if bold { "</b>" } else { "<b>" });
                    bold = !bold;
                    chars.next();
                    continue;
                }
                Some('U') => {
                    output.push_str(if underline { "</u>" } else { "<u>" });
                    underline = !underline;
                    chars.next();
                    continue;
                }
                _ => {}
            }
        }
        output.push(c);
    }
    output
}

/// DVD Junior SPC cue list.
#[derive(Debug)]
pub struct Spc;

impl SubtitleFormat for Spc {
    fn extension(&self) -> &str {
        "spc"
    }

    fn name(&self) -> &str {
        "DVD Junior SPC"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if parse_cue(line.trim_end_matches('\r')).is_some() {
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
            if let Some((start, end, text)) = parse_cue(&line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed("no SPC cue found".to_string()));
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
            let text = strip_html_tags(&paragraph.text).replace(NEWLINE, "|");
            output.push_str(&encode_clock(paragraph.start_time));
            output.push('&');
            output.push_str(&encode_clock(paragraph.end_time));
            output.push('#');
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
        Spc.load_subtitle(&mut subtitle, &lines(text), "a.spc")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "00:00:05:25&00:00:08:20#come here\n\
00:00:10:00&00:00:12:00#^Ifirst|^Isecond line\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(Spc.is_mine(&lines(FIXTURE), "a.spc"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "come here");
        assert_eq!(subtitle.paragraphs[1].text, "<i>first\n</i>second line");
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!Spc.is_mine(&lines("00:00:01:00,00:00:02:00,hello"), "a.txt"));
        assert!(!Spc.is_mine(&lines("00:00:01:00&bad#hello"), "a.spc"));
        assert!(!Spc.is_mine(&[], "a.spc"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = Spc.to_text(&subtitle, String::new()).unwrap();
        // A 25-frame field clamps to 999 ms on load (C# Max999), so the
        // writer re-derives 23 frames from that sub-second component.
        assert!(written.starts_with("00:00:05:23&00:00:08:20#come here\n"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        // The C# writer removes HTML tags (including the toggles the reader
        // produced), so only the plain text survives a round trip.
        assert_eq!(reloaded.paragraphs[0].text, "come here");
        assert_eq!(reloaded.paragraphs[1].text, "first\nsecond line");
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "&&##\n",
            "00:00:01:00&00:00:02:00#\n",
            "99:99:99:99&99:99:99:99#text\n",
            "00:00:01:00&00:00:02:00#^I^B^U^Z\n",
        ] {
            let source = lines(input);
            let _ = Spc.is_mine(&source, "a.spc");
            let mut subtitle = Subtitle::empty();
            if Spc.load_subtitle(&mut subtitle, &source, "a.spc").is_ok() {
                let _ = Spc.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
