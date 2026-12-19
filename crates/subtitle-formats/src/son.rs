//! SON (`.son`): a numbered image-cue list.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/Son.cs`.
//!
//! A cue line looks like
//! `0001<TAB>00:00:19:13<TAB>00:00:22:10<TAB>a_0001.tif`. The C# writer
//! replaces a cue's line breaks with tabs and the reader takes the text after
//! the last tab. The port keeps the whole field after the end time so a
//! multi-line cue survives a round-trip (documented difference). Header lines,
//! blank lines, `#` comments and `Display_Area` / `Color` declarations are
//! skipped on load, as in C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock_carried, parse_clock, renumber, visible_text};
use crate::text::{NEWLINE, split_lines};
use crate::{FormatError, SubtitleFormat};

/// The image suffixes the C# detection regex accepts (case-insensitive).
const IMAGE_SUFFIXES: [&str; 4] = ["tif", "tiff", "png", "bmp"];

fn is_image_name(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    IMAGE_SUFFIXES.iter().any(|suffix| lower.ends_with(*suffix))
}

/// The skippable header/comment lines the C# reader ignores.
fn is_header_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("Display_Area")
        || trimmed.starts_with("Color")
}

/// Parse one SON cue line into its number, times and text.
fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let bytes = line.as_bytes();
    if bytes.len() < 4 || !bytes[..4].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut at = 4;
    while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
        at += 1;
    }
    let start_text = line.get(at..at + 11)?;
    at += 11;
    if !bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
        return None;
    }
    at += 1;
    let end_text = line.get(at..at + 11)?;
    at += 11;
    if !bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
        return None;
    }
    at += 1;
    let start = parse_clock(start_text)?;
    let end = parse_clock(end_text)?;
    let text = line[at..].trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some((start, end, text))
}

/// SON image cue list.
#[derive(Debug)]
pub struct Son;

impl SubtitleFormat for Son {
    fn extension(&self) -> &str {
        "son"
    }

    fn name(&self) -> &str {
        "SON"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if lines.is_empty() {
            return false;
        }
        let by_extension = file_name.to_ascii_lowercase().ends_with(".son");
        let mut cues = 0usize;
        for (index, line) in lines.iter().enumerate() {
            match parse_cue(line) {
                Some((_, _, text)) => {
                    if index >= 10 || by_extension || is_image_name(&text) {
                        cues += 1;
                    }
                }
                None if index < 10 || is_header_line(line) => {}
                None => return false,
            }
        }
        cues > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut paragraphs = Vec::new();
        for (index, line) in split_lines(&lines.join(NEWLINE)).iter().enumerate() {
            if let Some((start, end, text)) = parse_cue(line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            } else if index >= 10 && !is_header_line(line) {
                return Err(FormatError::LoadFailed(format!(
                    "line {index} was not a SON cue"
                )));
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed("no SON cue found".to_string()));
        }
        subtitle.paragraphs = paragraphs;
        subtitle.header.clear();
        subtitle.footer.clear();
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = visible_text(&paragraph.text).replace(NEWLINE, "\t");
            output.push_str(&format!(
                "{:04}\t{}\t{}\t{}{}",
                index + 1,
                encode_clock_carried(paragraph.start_time),
                encode_clock_carried(paragraph.end_time),
                text,
                NEWLINE
            ));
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
        Son.load_subtitle(&mut subtitle, &lines(text), "a.son")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "Display_Area 0 0 1 1\n\
# a comment\n\
0001\t00:00:19:13\t00:00:22:10\ta_0001.tif\n\
0002\t00:00:23:00\t00:00:26:00\tb_0002.png\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(Son.is_mine(&lines(FIXTURE), "a.son"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "a_0001.tif");
        assert!(subtitle.paragraphs[0].start_time.total_milliseconds() > 19_000.0);
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn rejects_other_cue_shapes() {
        assert!(!Son.is_mine(&lines("00:00:01:00 hello"), "a.txt"));
        assert!(!Son.is_mine(&lines("0001 00:00:19:13 00:00:22:10 no-image"), "a.txt"));
        assert!(!Son.is_mine(&[], "a.son"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = Son.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("0001\t00:00:19:13\t00:00:22:10\ta_0001.tif\n"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "a_0001.tif");
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "1234\n",
            "0001\t::\t::\tx.tif\n",
            "9999\t99:99:99:99\t99:99:99:99\tx.tif\n",
            "0001\t00:00:01:00\t00:00:02:00\tx.tif\nextra\n",
        ] {
            let source = lines(input);
            let _ = Son.is_mine(&source, "a.son");
            let mut subtitle = Subtitle::empty();
            if Son.load_subtitle(&mut subtitle, &source, "a.son").is_ok() {
                let _ = Son.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
