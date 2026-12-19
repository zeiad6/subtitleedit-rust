//! TitleExchange Pro (`.txt`):
//! `hh:mm:ss:ff,\thh:mm:ss:ff,\ttext` cue lines.
//!
//! C# reference: `SubtitleEdit/src/libse/SubtitleFormats/TitleExchangePro.cs`.
//!
//! # Documented differences
//!
//! - The C# `IsMine` rejects files whose joined text contains
//!   `\nSP_NUMBER\tSTART\tEND\tFILE_NAME` (a SON header); the port keeps that
//!   guard.
//! - `@Italic@` is decoded as an alternating `<i>` / `</i>` pair; the C#
//!   `HtmlUtil.FixInvalidItalicTags` repair pass is not ported.
//! - Runs of seven spaces are normalised to a tab before parsing, as in C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::line_format_helpers::{encode_clock, parse_clock, renumber};
use crate::text::{NEWLINE, split_lines, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

const SON_HEADER: &str = "\nSP_NUMBER\tSTART\tEND\tFILE_NAME";

fn parse_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let normalized = line.replace("       ", "\t");
    let bytes = normalized.as_bytes();
    if bytes.len() < 28 || bytes.get(11) != Some(&b',') || bytes.get(12) != Some(&b'\t') {
        return None;
    }
    let start = parse_clock(normalized.get(0..11)?)?;
    let mut at = if bytes.get(13) == Some(&b' ') { 14 } else { 13 };
    if bytes.len() < at + 12 {
        return None;
    }
    let end = parse_clock(normalized.get(at..at + 11)?)?;
    at += 11;
    if bytes.get(at) != Some(&b',') || bytes.get(at + 1) != Some(&b'\t') {
        return None;
    }
    at += 2;
    if bytes.get(at) == Some(&b' ') {
        at += 1;
    }
    let text = decode_italics(&normalized[at..].trim().replace("//", NEWLINE));
    Some((start, end, text))
}

fn decode_italics(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut italic_on = false;
    let mut rest = text;
    while let Some(at) = rest.find("@Italic@") {
        output.push_str(&rest[..at]);
        output.push_str(if italic_on { "</i>" } else { "<i>" });
        italic_on = !italic_on;
        rest = &rest[at + "@Italic@".len()..];
    }
    output.push_str(rest);
    output
}

/// TitleExchange Pro cue list.
#[derive(Debug)]
pub struct TitleExchangePro;

impl SubtitleFormat for TitleExchangePro {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "TitleExchange Pro"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let joined = lines.join(NEWLINE);
        if joined.contains(SON_HEADER) {
            return false;
        }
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
            if let Some((start, end, text)) = parse_line(&line) {
                paragraphs.push(Paragraph::new(0, text, start, end));
            }
        }
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no TitleExchange cue found".to_string(),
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
            let marked = paragraph
                .text
                .replace("<i>", "@Italic@")
                .replace("</i>", "@Italic@");
            let text = strip_html_tags(&marked).replace(NEWLINE, "//");
            output.push_str(&encode_clock(paragraph.start_time));
            output.push_str(",\t");
            output.push_str(&encode_clock(paragraph.end_time));
            output.push_str(",\t");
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
        TitleExchangePro
            .load_subtitle(&mut subtitle, &lines(text), "a.txt")
            .unwrap();
        subtitle
    }

    const FIXTURE: &str = "00:01:48:22,\t00:01:52:17,\t- I need those samples, fast!//- Yes, professor.\n\
00:01:53:00,\t00:01:56:00,\t@Italic@italic line@Italic@\n";

    #[test]
    fn detects_and_loads_its_own_shape() {
        assert!(TitleExchangePro.is_mine(&lines(FIXTURE), "a.txt"));
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "- I need those samples, fast!\n- Yes, professor."
        );
        assert_eq!(subtitle.paragraphs[1].text, "<i>italic line</i>");
    }

    #[test]
    fn rejects_son_header_and_other_shapes() {
        assert!(!TitleExchangePro.is_mine(
            &lines("\nSP_NUMBER\tSTART\tEND\tFILE_NAME\n00:01:48:22,\t00:01:52:17,\tx\n"),
            "a.txt"
        ));
        assert!(!TitleExchangePro.is_mine(&lines("00:00:01:00 hello"), "a.txt"));
        assert!(!TitleExchangePro.is_mine(&[], "a.txt"));
    }

    #[test]
    fn writes_and_round_trips() {
        let subtitle = load(FIXTURE);
        let written = TitleExchangePro.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("00:01:48:22,\t00:01:52:17,\t"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, subtitle.paragraphs[0].text);
        assert_eq!(reloaded.paragraphs[1].text, "<i>italic line</i>");
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "00:00:01:00,\n",
            "00:00:01:00,\t00:00:02:00,\t\n",
            "99:99:99:99,\t99:99:99:99,\ttext\n",
            "00:00:01:00,       00:00:02:00,       text\n",
        ] {
            let source = lines(input);
            let _ = TitleExchangePro.is_mine(&source, "a.txt");
            let mut subtitle = Subtitle::empty();
            if TitleExchangePro
                .load_subtitle(&mut subtitle, &source, "a.txt")
                .is_ok()
            {
                let _ = TitleExchangePro.to_text(&subtitle, String::new()).unwrap();
            }
        }
    }
}
