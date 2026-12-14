//! JACOsub (`.jss`) reader/writer.
//!
//! A cue is one line with two `H:MM:SS.FF` frame times, a directive and the
//! text:
//!
//! ```text
//! 0:30:57.22 0:30:59.46 vm {opening credit} A Film By Akira Kurosawa
//! ```
//!
//! The writer emits the `D` directive. Backslash escapes carry styles and line
//! breaks: `\I`/`\i`, `\B`/`\b`, `\U`/`\u`, `\n`, `\N`, `\{`, `\~` and `\\`.
//! `{...}` is a comment; `~` is a hard space; a trailing `\` continues the cue
//! on the next line.
//!
//! Documented limits:
//!
//! - `\D` and `\T`, which the C# reader replaces with the current date and
//!   time, are dropped rather than read from the wall clock, so parsing stays
//!   deterministic;
//! - a literal backslash in cue text is not escaped on write, matching the C#
//!   writer;
//! - the reader accepts a one- or two-digit hour field, while the C# regular
//!   expression accepts one digit;
//! - styles are kept as the editor's `<i>`/`<b>`/`<u>` tags and are not
//!   otherwise interpreted.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_at};
use crate::{FormatError, SubtitleFormat};

/// The C# default frame rate.
const FRAME_RATE: f64 = 23.976;

/// JACOsub.
#[derive(Debug)]
pub struct JacoSub;

impl JacoSub {
    /// Parse a timing token `H:MM:SS.FF`.
    fn parse_time(token: &str) -> Option<TimeCode> {
        let mut parts = token.split(':');
        let hours: i64 = parts.next()?.parse().ok()?;
        let minutes: i64 = parts.next()?.parse().ok()?;
        let seconds_and_frames = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        let (seconds, frames) = seconds_and_frames.split_once('.')?;
        let seconds: i64 = seconds.parse().ok()?;
        let frames: i64 = frames.parse().ok()?;
        if hours < 0 || minutes >= 60 || seconds >= 60 || frames >= 100 {
            return None;
        }
        let base = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1000)?)?;
        let milliseconds = base as f64 + frames_to_milliseconds_at(frames as f64, FRAME_RATE);
        if milliseconds.is_finite()
            && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
        {
            Some(TimeCode::new(milliseconds))
        } else {
            None
        }
    }

    /// Split a cue line into times and the raw text after the directive.
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, &str)> {
        let line = line.trim_end();
        let first_space = line.find(' ')?;
        let start_text = line.get(..first_space)?;
        if !start_text.contains(':') || !start_text.contains('.') {
            return None;
        }
        let rest = line.get(first_space + 1..)?;
        let second_space = rest.find(' ')?;
        let end_text = rest.get(..second_space)?;
        let start = Self::parse_time(start_text)?;
        let end = Self::parse_time(end_text)?;
        let rest = rest.get(second_space + 1..)?;
        Some((start, end, rest))
    }

    /// The C# `DecodeText` escape parser.
    fn decode_text(input: &str) -> String {
        let input = input.trim();
        let mut output = String::with_capacity(input.len());
        let mut directive_on = true;
        let mut end_tags = String::new();
        let chars: Vec<char> = input.chars().collect();
        let mut index = 0;
        while index < chars.len() {
            let c = chars[index];
            if directive_on {
                if c == ' ' {
                    directive_on = false;
                }
            } else if c == '\\' && index + 1 < chars.len() {
                let next = chars[index + 1];
                match next {
                    'n' => {
                        output.push('\n');
                        index += 1;
                    }
                    '{' => {
                        output.push('{');
                        index += 1;
                    }
                    '~' => {
                        output.push('~');
                        index += 1;
                    }
                    '\\' => {
                        output.push('\\');
                        index += 1;
                    }
                    'N' => {
                        output.push_str(&end_tags);
                        end_tags.clear();
                        index += 1;
                    }
                    'I' => {
                        end_tags.insert_str(0, "</i>");
                        output.push_str("<i>");
                        index += 1;
                    }
                    'i' => {
                        if end_tags.starts_with("</i>") {
                            end_tags.drain(..4);
                        }
                        output.push_str("</i>");
                        index += 1;
                    }
                    'B' => {
                        end_tags.insert_str(0, "</b>");
                        output.push_str("<b>");
                        index += 1;
                    }
                    'b' => {
                        if end_tags.starts_with("</b>") {
                            end_tags.drain(..4);
                        }
                        output.push_str("</b>");
                        index += 1;
                    }
                    'U' => {
                        end_tags.insert_str(0, "</u>");
                        output.push_str("<u>");
                        index += 1;
                    }
                    'u' => {
                        if end_tags.starts_with("</u>") {
                            end_tags.drain(..4);
                        }
                        output.push_str("</u>");
                        index += 1;
                    }
                    // \D and \T are clock-derived in C#; dropping them keeps
                    // parsing deterministic (documented limit).
                    'D' | 'T' => index += 1,
                    _ => {}
                }
            } else if c == '{' {
                if let Some(offset) = chars.iter().skip(index + 1).position(|c| *c == '}') {
                    index += 1 + offset;
                } else {
                    break;
                }
            } else if c == '~' {
                output.push(' ');
            } else {
                output.push(c);
            }
            index += 1;
        }
        output.push_str(&end_tags);
        output
    }

    /// The C# `EncodeTime`: `H:MM:SS.FF`, with the hour unpadded.
    fn format_time(time: &TimeCode) -> String {
        let total = time.total_milliseconds().max(0.0).round() as i64;
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        let frame_ms = total % 1000;
        let frames = (frame_ms as f64 / (TimeCode::BASE_UNIT / FRAME_RATE)).round() as i64;
        format!("{hours}:{minutes:02}:{seconds:02}.{frames:02}")
    }

    fn encode_text(text: &str) -> String {
        const MARKER: char = '\u{0001}';
        let text = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace("<i>", "\u{0001}I")
            .replace("</i>", "\u{0001}i")
            .replace("<b>", "\u{0001}B")
            .replace("</b>", "\u{0001}b")
            .replace("<u>", "\u{0001}U")
            .replace("</u>", "\u{0001}u");
        let text = crate::text::strip_html_tags(&text);
        text.replace('\n', "\u{0001}n").replace(MARKER, "\\")
    }
}

impl SubtitleFormat for JacoSub {
    fn extension(&self) -> &str {
        "jss"
    }

    fn name(&self) -> &str {
        "JACOsub"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let cues = lines
            .iter()
            .filter(|line| !line.trim_start().starts_with('#') && Self::parse_cue(line).is_some())
            .count();
        cues > 0
            && (file_name.to_ascii_lowercase().ends_with(".jss")
                || cues * 2 >= lines.iter().filter(|line| !line.trim().is_empty()).count())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut errors = 0usize;
        let mut index = 0;
        while index < lines.len() {
            let line = lines[index].trim();
            if line.is_empty() || line.starts_with('#') {
                index += 1;
                continue;
            }
            if let Some((start, end, raw_text)) = Self::parse_cue(line) {
                let mut text = raw_text.to_string();
                while text.ends_with('\\') && index + 1 < lines.len() {
                    index += 1;
                    text = format!("{}{}", text.trim_end_matches('\\'), lines[index].trim());
                }
                let text = Self::decode_text(text.trim_end_matches('\\').trim());
                let text = text.trim().to_string();
                if !text.is_empty() {
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text, start, end));
                } else {
                    errors += 1;
                }
            } else {
                errors += 1;
            }
            index += 1;
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a JACOsub cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            output.push_str(&Self::format_time(&paragraph.start_time));
            output.push(' ');
            output.push_str(&Self::format_time(&paragraph.end_time));
            output.push_str(" D ");
            output.push_str(&Self::encode_text(&paragraph.text));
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

    #[test]
    fn a_jacosub_file_reads_and_writes_back() {
        let source = "0:30:57.22 0:30:58.10 vm {opening credit} A Film By Akira Kurosawa\n";
        let format = JacoSub;
        assert!(format.is_mine(&lines(source), "a.jss"));
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(source), "a.jss")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "A Film By Akira Kurosawa");
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("0:30:57.22 0:30:58.10 D "));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.jss")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "A Film By Akira Kurosawa");
    }

    #[test]
    fn a_frame_field_past_the_rate_carries_into_the_next_second() {
        // 46 frames cannot exist at 23.976; the C# reader adds the converted
        // milliseconds to the time and the writer emits the carried time.
        let source = "0:00:59.46 0:01:01.00 D hello";
        let mut subtitle = Subtitle::empty();
        JacoSub
            .load_subtitle(&mut subtitle, &lines(source), "a.jss")
            .unwrap();
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds() - 60_919.0).abs() < 0.01);
        let written = JacoSub.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("0:01:00.22 0:01:01.00 D hello"));
    }

    #[test]
    fn escapes_decode_to_styles_breaks_and_literals() {
        let source = "0:00:01.00 0:00:02.00 D \\Ihello\\i\\nsecond \\{brace\\} a\\~b";
        let mut subtitle = Subtitle::empty();
        JacoSub
            .load_subtitle(&mut subtitle, &lines(source), "a.jss")
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].text,
            "<i>hello</i>\nsecond {brace} a~b"
        );
    }

    #[test]
    fn a_trailing_backslash_continues_the_cue() {
        let source = "0:00:01.00 0:00:02.00 D first \\\nsecond";
        let mut subtitle = Subtitle::empty();
        JacoSub
            .load_subtitle(&mut subtitle, &lines(source), "a.jss")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "first second");
    }

    #[test]
    fn styles_and_unicode_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<i>مرحبا</i>\nبالعالم",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = JacoSub.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        JacoSub
            .load_subtitle(&mut reread, &lines(&written), "a.jss")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "<i>مرحبا</i>\nبالعالم");
    }

    #[test]
    fn hostile_times_are_refused() {
        assert!(JacoSub::parse_time("999999999999999999:00:00.00").is_none());
        assert!(JacoSub::parse_time("0:60:00.00").is_none());
        assert!(JacoSub::parse_time("0:00:00.00").is_some());
        assert!(!JacoSub.is_mine(&lines("not a subtitle"), "a.jss"));
    }
}
