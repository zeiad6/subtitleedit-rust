//! Spruce Subtitle File (`.stl`, text) reader/writer.
//!
//! Two C# identifiers share the format and differ in one separator space:
//!
//! ```text
//! $FontName       = Arial
//! ...
//! $VertAlign      = Bottom
//! $HorzAlign      = Center
//! 00:00:01:00,00:00:03:00,First line|Second line
//! ```
//!
//! `Spruce` writes `start,end,text`; `SpruceWithSpace` writes
//! `start, end, text`. Times are frames. The default rate is C#
//! `GeneralSettings.DefaultFrameRate` (23.976); other frame rates are
//! supported via `Spruce::new_with_frame_rate`.
//! `^I`, `^B` and `^U` are style toggles; `|` is a line break; a cue's
//! `{\anX}` alignment prefix becomes `$VertAlign`/`$HorzAlign` directives before
//! the cue, and is restored on load.
//!
//! Documented limits:
//!
//! - the frame rate is the default 23.976 rather than a project setting, so a
//!   25 fps master is not auto-detected; use `Spruce::new_with_frame_rate(fps)` to override;
//! - a malformed cue line is skipped, not repaired, and the format is claimed
//!   only when at least one cue parses;
//! - a style toggle this writer did not emit (an unpaired `^I`) is treated as
//!   opening a tag, then closed at the end of the cue, matching the C#
//!   `DecodeStyleToggles` fallback.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by both variants as default.
const FRAME_RATE: f64 = 23.976;

/// Spruce and Spruce With Space.
#[derive(Debug)]
pub struct Spruce {
    with_space: bool,
    frame_rate: f64,
}

impl Spruce {
    /// Construct the compact (`false`) or spaced (`true`) variant with the C# default 23.976 fps.
    pub const fn new(with_space: bool) -> Self {
        Self {
            with_space,
            frame_rate: FRAME_RATE,
        }
    }

    /// Construct with a custom frame rate (e.g. 25.0, 29.97).
    pub fn new_with_frame_rate(with_space: bool, frame_rate: f64) -> Self {
        Self {
            with_space,
            frame_rate,
        }
    }

    fn separator(&self) -> &'static str {
        if self.with_space { ", " } else { "," }
    }

    /// Parse a cue line's two frame time codes and text.
    fn parse_cue(&self, line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let rest = line.trim_start();
        let (start_text, rest) = rest.split_once(self.separator())?;
        let (end_text, text) = rest.split_once(',')?;
        if start_text.len() != 11 || end_text.len() != 11 {
            return None;
        }
        let start = parse_frame_clock(start_text, self.frame_rate)?;
        let end = parse_frame_clock(end_text, self.frame_rate)?;
        Some((start, end, text.trim_start().to_string()))
    }

    fn is_cue(&self, line: &str) -> bool {
        self.parse_cue(line).is_some()
    }

    /// The alignment tag a header pair stands for.
    fn alignment_tag(vertical: &str, horizontal: &str) -> &'static str {
        let vertical = vertical.to_ascii_lowercase();
        let horizontal = horizontal.to_ascii_lowercase();
        let vertical = vertical.trim();
        let horizontal = horizontal.trim();
        let top = vertical.ends_with("top");
        let center = vertical.ends_with("center");
        let left = horizontal.ends_with("left");
        let right = horizontal.ends_with("right");
        if top {
            return if left {
                "{\\an7}"
            } else if right {
                "{\\an9}"
            } else {
                "{\\an8}"
            };
        }
        if center {
            return if left {
                "{\\an4}"
            } else if right {
                "{\\an6}"
            } else {
                "{\\an5}"
            };
        }
        if left {
            "{\\an1}"
        } else if right {
            "{\\an3}"
        } else {
            ""
        }
    }

    /// The alignment directives a cue starts with, if any.
    fn alignment_of(text: &str) -> Option<(&'static str, &'static str)> {
        const MAPPING: [(&str, &str, &str); 9] = [
            ("{\\an1}", "$VertAlign = Bottom", "$HorzAlign = Left"),
            ("{\\an2}", "$VertAlign = Bottom", "$HorzAlign = Center"),
            ("{\\an3}", "$VertAlign = Bottom", "$HorzAlign = Right"),
            ("{\\an4}", "$VertAlign = Center", "$HorzAlign = Left"),
            ("{\\an5}", "$VertAlign = Center", "$HorzAlign = Center"),
            ("{\\an6}", "$VertAlign = Center", "$HorzAlign = Right"),
            ("{\\an7}", "$VertAlign = Top", "$HorzAlign = Left"),
            ("{\\an8}", "$VertAlign = Top", "$HorzAlign = Center"),
            ("{\\an9}", "$VertAlign = Top", "$HorzAlign = Right"),
        ];
        MAPPING
            .iter()
            .find(|(tag, _, _)| text.starts_with(tag))
            .map(|(_, vertical, horizontal)| (*vertical, *horizontal))
    }

    /// The inverse of [`Self::alignment_tag`], for a `{\anX}` prefix.
    fn strip_alignment(text: &str) -> &str {
        for tag in [
            "{\\an1}", "{\\an2}", "{\\an3}", "{\\an4}", "{\\an5}", "{\\an6}", "{\\an7}", "{\\an8}",
            "{\\an9}",
        ] {
            if let Some(rest) = text.strip_prefix(tag) {
                return rest;
            }
        }
        text
    }

    fn header(&self) -> String {
        let (font_size, horz) = if self.with_space {
            (34, "Left")
        } else {
            (30, "Center")
        };
        format!(
            "$FontName       = Arial\n$FontSize       = {font_size}\n$HorzAlign      = {horz}\n$VertAlign      = Bottom\n$XOffset        = 0\n$YOffset        = 0\n$Bold           = FALSE\n$UnderLined     = FALSE\n$Italic         = FALSE\n$TextContrast   = 15\n$Outline1Contrast = 8\n$Outline2Contrast = 15\n$BackgroundContrast = 0\n$ForceDisplay   = FALSE\n$FadeIn         = 0\n$FadeOut        = 0\n$TapeOffset     = FALSE\n\n//Subtitles\n"
        )
    }

    /// Encode one cue's text. A cue that is entirely italic keeps its line
    /// break as `^I|^I`, as the C# writer does, so both lines stay italic.
    fn encode_text(text: &str) -> String {
        let all_italic =
            text.starts_with("<i>") && text.ends_with("</i>") && text.matches("<i>").count() == 1;
        let mut encoded = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace("<b>", "^B")
            .replace("</b>", "^B")
            .replace("<i>", "^I")
            .replace("</i>", "^I")
            .replace("<u>", "^U")
            .replace("</u>", "^U");
        encoded = crate::text::strip_html_tags(&encoded);
        if all_italic {
            encoded.replace('\n', "^I|^I")
        } else {
            encoded.replace('\n', "|")
        }
    }

    /// Decode the C# `DvdStudioPro.DecodeStyles` toggles.
    fn decode_text(text: &str) -> String {
        let mut output = String::with_capacity(text.len());
        let mut italic = false;
        let mut bold = false;
        let mut underline = false;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '^' {
                match chars.peek().copied() {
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
            if c == '|' {
                output.push('\n');
            } else if c == '\u{0000}' {
                output.push(' ');
            } else {
                output.push(c);
            }
        }
        if italic {
            output.push_str("</i>");
        }
        if bold {
            output.push_str("</b>");
        }
        if underline {
            output.push_str("</u>");
        }
        output
    }

    /// The frame field for a time inside its second.
    fn frame_field(time: &TimeCode, frame_rate: f64) -> i64 {
        let total = time.total_milliseconds().max(0.0).round() as i64;
        let frame_ms = total % 1000;
        let frames = (frame_ms as f64 / (TimeCode::BASE_UNIT / frame_rate)).round() as i64;
        frames.min((frame_rate - 0.01) as i64)
    }

    fn format_time(time: &TimeCode, frame_rate: f64) -> String {
        let total = time.total_milliseconds().max(0.0).round() as i64;
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        format!(
            "{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            Self::frame_field(time, frame_rate)
        )
    }
}

/// Parse one `hh:mm:ss:ff` frame clock.
fn parse_frame_clock(text: &str, frame_rate: f64) -> Option<TimeCode> {
    let bytes = text.as_bytes();
    if bytes.len() != 11 || bytes[2] != b':' || bytes[5] != b':' || bytes[8] != b':' {
        return None;
    }
    let hours: i64 = text.get(0..2)?.parse().ok()?;
    let minutes: i64 = text.get(3..5)?.parse().ok()?;
    let seconds: i64 = text.get(6..8)?.parse().ok()?;
    let frames: i64 = text.get(9..11)?.parse().ok()?;
    if minutes >= 60 || seconds >= 60 || frames >= 100 {
        return None;
    }
    let base = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1000)?)?;
    let milliseconds = base as f64 + frames_to_milliseconds_max_999_at(frames as f64, frame_rate);
    if milliseconds.is_finite()
        && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
    {
        Some(TimeCode::new(milliseconds))
    } else {
        None
    }
}

impl SubtitleFormat for Spruce {
    fn extension(&self) -> &str {
        "stl"
    }

    fn name(&self) -> &str {
        if self.with_space {
            "Spruce Subtitle With Space"
        } else {
            "Spruce Subtitle File"
        }
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let has_header = lines.iter().any(|line| {
            let line = line.trim_start();
            line.starts_with("$FontName") || line.starts_with("$VertAlign")
        });
        let cues = lines.iter().filter(|line| self.is_cue(line)).count();
        let extension = file_name.to_ascii_lowercase().ends_with(".stl");
        cues > 0 && (has_header || extension)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let mut vertical = "$VertAlign=Bottom".to_string();
        let mut horizontal = "$HorzAlign=Center".to_string();
        let mut errors = 0usize;
        for line in lines {
            let trimmed = line.trim_start();
            if trimmed.starts_with("$VertAlign") {
                vertical = trimmed.replace([' ', '\t'], "");
                continue;
            }
            if trimmed.starts_with("$HorzAlign") {
                horizontal = trimmed.replace([' ', '\t'], "");
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('$') {
                continue;
            }
            match self.parse_cue(line) {
                Some((start, end, text)) => {
                    let alignment = Self::alignment_tag(&vertical, &horizontal);
                    let text = format!("{alignment}{}", Self::decode_text(&text));
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text, start, end));
                }
                None => errors += 1,
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Spruce cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = self.header();
        let mut last_vertical = "$VertAlign = Bottom".to_string();
        let mut last_horizontal = "$HorzAlign = Center".to_string();
        for paragraph in &subtitle.paragraphs {
            if let Some((vertical, horizontal)) = Self::alignment_of(&paragraph.text) {
                if vertical != last_vertical {
                    output.push_str(vertical);
                    output.push('\n');
                }
                if horizontal != last_horizontal {
                    output.push_str(horizontal);
                    output.push('\n');
                }
                last_vertical = vertical.to_string();
                last_horizontal = horizontal.to_string();
            }
            let text = Self::encode_text(Self::strip_alignment(&paragraph.text));
            output.push_str(&Self::format_time(&paragraph.start_time, self.frame_rate));
            output.push_str(self.separator());
            output.push_str(&Self::format_time(&paragraph.end_time, self.frame_rate));
            output.push_str(self.separator());
            output.push_str(&text);
            output.push_str(NEWLINE);
        }
        Ok(output.trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_spruce_file_reads_and_writes_back() {
        let source = "$FontName = Arial\n$VertAlign = Bottom\n$HorzAlign = Center\n00:00:01:00,00:00:03:00,Hello|مرحبا\n";
        let format = Spruce::new(false);
        assert!(format.is_mine(&lines(source), "a.stl"));
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(source), "a.stl")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nمرحبا");
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01:00,00:00:03:00,Hello|مرحبا"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.stl")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "Hello\nمرحبا");
    }

    #[test]
    fn the_spaced_variant_requires_a_space_after_the_first_comma() {
        let compact = "00:00:01:00,00:00:03:00,hello";
        let spaced = "00:00:01:00, 00:00:03:00, hello";
        assert!(Spruce::new(false).is_cue(compact));
        assert!(!Spruce::new(false).is_cue(spaced));
        assert!(Spruce::new(true).is_cue(spaced));
        assert!(!Spruce::new(true).is_cue(compact));
    }

    #[test]
    fn style_toggles_round_trip() {
        let source = "00:00:01:00,00:00:03:00,^Ihello^I ^Bbold^B";
        let format = Spruce::new(false);
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(source), "a.stl")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "<i>hello</i> <b>bold</b>");
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("^Ihello^I ^Bbold^B"));
    }

    #[test]
    fn alignment_directives_are_written_and_read_back() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "{\\an7}top left",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let format = Spruce::new(false);
        let written = format.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("$VertAlign = Top"));
        assert!(written.contains("$HorzAlign = Left"));
        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "a.stl")
            .unwrap();
        assert_eq!(reread.paragraphs[0].text, "{\\an7}top left");
    }

    #[test]
    fn custom_frame_rate_parses_and_writes_frames_at_that_rate() {
        let format = Spruce::new_with_frame_rate(false, 25.0);
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(
                &mut subtitle,
                &lines("00:00:01:10,00:00:02:00,Hello"),
                "a.stl",
            )
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_400.0
        );

        let default = Spruce::new(false);
        let mut parsed_default = Subtitle::empty();
        default
            .load_subtitle(
                &mut parsed_default,
                &lines("00:00:01:10,00:00:02:00,Hello"),
                "a.stl",
            )
            .unwrap();
        assert_eq!(
            parsed_default.paragraphs[0].start_time.total_milliseconds(),
            1_417.0
        );

        let mut out = Subtitle::empty();
        out.paragraphs.push(Paragraph::new(
            1,
            "Hello",
            TimeCode::new(1_500.0),
            TimeCode::new(2_000.0),
        ));
        let written = format.to_text(&out, String::new()).unwrap();
        assert!(
            written.contains("00:00:01:13,00:00:02:00,Hello"),
            "{written:?}"
        );
    }

    #[test]
    fn hostile_frame_fields_are_refused() {
        assert!(parse_frame_clock("99:99:99:99", FRAME_RATE).is_none());
        assert!(parse_frame_clock("00:00:01:99", FRAME_RATE).is_some());
        assert!(parse_frame_clock("999999999999:00:00:00", FRAME_RATE).is_none());
        assert!(parse_frame_clock("00:00:01", FRAME_RATE).is_none());
    }
}
