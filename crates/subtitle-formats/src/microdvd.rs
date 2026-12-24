//! MicroDVD (`.sub`) reader/writer.
//!
//! The format counts frames rather than time: a cue is `{start}{end}text`,
//! with `|` between the lines of one cue. The C# implementation is
//! `MicroDvd`; this port keeps its frame arithmetic at the default 23.976
//! frame rate, its repair of hand-edited `{}` and spaces, and the inline
//! `{y:i}`/`{y:b}`/`{y:u}` styles (lowercase closes with the line, uppercase
//! with the cue).
//!
//! Frame-carried timing means the loaded times are rounded to the frame grid.
//! That is the format, not a loss in this port: the writer rounds the same way.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// The default frame rate the C# configuration uses for MicroDVD.
const FRAME_RATE: f64 = 23.976;

/// The style that is active when a line begins.
#[derive(Clone, Copy, Default)]
struct LineStyle {
    italic: bool,
    bold: bool,
    underline: bool,
}

/// The rate the frame/time conversion actually counts at: the C# time-code
/// clock rounds 23.976 to 24.
const TIME_CODE_RATE: f64 = 24.0;

/// MicroDVD's frame-based subtitle format.
#[derive(Debug)]
pub struct MicroDvd;

impl MicroDvd {
    /// Milliseconds to a frame number, rounding half away from zero as the C#
    /// `MillisecondsToFrames` does.
    pub(crate) fn to_frames(milliseconds: f64) -> i64 {
        (milliseconds / (TimeCode::BASE_UNIT / TIME_CODE_RATE)).round() as i64
    }

    /// A frame number back to milliseconds on the same grid.
    pub(crate) fn from_frames(frames: i64) -> f64 {
        frames as f64 * (TimeCode::BASE_UNIT / TIME_CODE_RATE)
    }

    /// Repair the two hand edits the C# reader accepts before matching: empty
    /// time codes become zero, and spaces between the braces are dropped.
    ///
    /// The repair is bounded to the header: spaces in the cue text are text.
    pub(crate) fn normalize(line: &str) -> String {
        if line.len() > 2000 {
            return line.to_string();
        }
        let mut text = line.to_string();
        let Some(first_close) = text.find('}') else {
            return text;
        };
        if first_close + 1 >= text.len() {
            return text;
        }
        let Some(second_offset) = text[first_close + 1..].find('}') else {
            return text;
        };
        let mut header_end = first_close + 1 + second_offset;
        // Include the closing brace, so a pair that ends exactly at the second
        // header brace is repaired too.
        while let Some(empty) = text[..=header_end.min(text.len() - 1)].find("{}") {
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

    /// Parse one normalized cue line.
    pub(crate) fn parse_cue(line: &str) -> Option<(i64, i64, String)> {
        let text = Self::normalize(line);
        let rest = text.strip_prefix('{')?;
        let (start, rest) = rest.split_once('}')?;
        let start: i64 = start.trim().parse().ok()?;
        let rest = rest.strip_prefix('{')?;
        let (end, cue_text) = rest.split_once('}')?;
        let end: i64 = end.trim().parse().ok()?;
        Some((start, end, cue_text.to_string()))
    }

    /// The HTML a MicroDVD style tag stands for, and whether it covers the
    /// whole cue rather than one line.
    fn style_html(tag: &str) -> Option<(String, String, bool)> {
        let all_lines = tag
            .as_bytes()
            .get(1)
            .is_some_and(|byte| b"YCFS".contains(byte));
        match tag {
            "{y:i}" | "{Y:i}" => Some(("<i>".to_string(), "</i>".to_string(), all_lines)),
            "{y:b}" | "{Y:b}" => Some(("<b>".to_string(), "</b>".to_string(), all_lines)),
            "{y:u}" | "{Y:u}" => Some(("<u>".to_string(), "</u>".to_string(), all_lines)),
            _ if tag.starts_with("{c:$") || tag.starts_with("{C:$") => {
                let color = tag.get(4..tag.len().checked_sub(1)?)?;
                if color.len() != 6 || !color.chars().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                // MicroDVD stores colours BGR; the internal text is RGB.
                let red = &color[4..6];
                let green = &color[2..4];
                let blue = &color[0..2];
                Some((
                    format!("<font color=\"#{red}{green}{blue}\">"),
                    "</font>".to_string(),
                    all_lines,
                ))
            }
            _ if tag.starts_with("{f:") || tag.starts_with("{F:") => {
                let face = tag.get(3..tag.len().checked_sub(1)?)?.trim();
                if face.is_empty() {
                    return None;
                }
                let face = face.replace('&', "&amp;").replace('"', "&quot;");
                Some((
                    format!("<font face=\"{face}\">"),
                    "</font>".to_string(),
                    all_lines,
                ))
            }
            _ if tag.starts_with("{s:") || tag.starts_with("{S:") => {
                let size = tag.get(3..tag.len().checked_sub(1)?)?.trim();
                if size.is_empty() {
                    return None;
                }
                let size = size.replace('&', "&amp;").replace('"', "&quot;");
                Some((
                    format!("<font size=\"{size}\">"),
                    "</font>".to_string(),
                    all_lines,
                ))
            }
            _ => None,
        }
    }

    /// Turn one MicroDVD cue text into the internal HTML-tagged text.
    pub(crate) fn decode_text(text: &str) -> String {
        let mut cue_close = String::new();
        let mut cue_lines = Vec::new();
        for part in text.split('|') {
            let mut remaining = part.trim();
            let mut prefix = String::new();
            let mut line_close = String::new();
            while let Some(tag_close) = remaining.find('}') {
                let tag = &remaining[..=tag_close];
                let Some((open, close, whole_cue)) = Self::style_html(tag) else {
                    break;
                };
                prefix.push_str(&open);
                if whole_cue {
                    // Closes accumulate in reverse order, as the C# builds them.
                    cue_close.insert_str(0, &close);
                } else {
                    line_close.push_str(&close);
                }
                remaining = remaining[tag_close + 1..].trim_start();
            }
            cue_lines.push(format!("{prefix}{remaining}{line_close}"));
        }
        let mut decoded = cue_lines.join(NEWLINE);
        decoded.push_str(&cue_close);
        decoded
    }

    /// Split one line into its leading MicroDVD style tags and its text.
    ///
    /// Only the style active at the start of the line is emitted, matching the
    /// C# writer: a mid-line `<i>` changes the next line's tag, not this one's.
    fn encode_line(line: &str, style: &mut LineStyle) -> (String, String) {
        // The style a line opens with is what MicroDVD can record; a tag that
        // opens before the first visible character counts as the line's style.
        let mut leading = *style;
        let mut body = String::new();
        let mut rest = line;
        while let Some(open) = rest.find('<') {
            body.push_str(&rest[..open]);
            let Some(close) = rest[open + 1..].find('>') else {
                rest = &rest[open..];
                body.push_str(rest);
                rest = "";
                break;
            };
            let tag = rest[open + 1..open + 1 + close].trim().to_ascii_lowercase();
            match tag.as_str() {
                "i" => style.italic = true,
                "/i" => style.italic = false,
                "b" => style.bold = true,
                "/b" => style.bold = false,
                "u" => style.underline = true,
                "/u" => style.underline = false,
                // Formatting that MicroDVD cannot carry is dropped with its tag.
                _ => {}
            }
            if body.is_empty() {
                leading = *style;
            }
            rest = &rest[open + 1 + close + 1..];
        }
        body.push_str(rest);
        let mut tags = String::new();
        if leading.italic {
            tags.push_str("{y:i}");
        }
        if leading.bold {
            tags.push_str("{y:b}");
        }
        if leading.underline {
            tags.push_str("{y:u}");
        }
        (tags, body)
    }

    /// Encode the internal text as MicroDVD cue text.
    fn encode_text(text: &str) -> String {
        let normalized = text.replace("\r\n", NEWLINE).replace('\r', NEWLINE);
        let mut style = LineStyle::default();
        let mut lines = Vec::new();
        for line in normalized.split('\n') {
            lines.push(Self::encode_line(line, &mut style));
        }

        // When every line carries the same single style, the cue-level
        // uppercase tag says it once - the C# `{Y:i}` promotion.
        let first = lines
            .first()
            .map(|(tags, _)| tags.clone())
            .unwrap_or_default();
        let promote = matches!(first.as_str(), "{y:i}" | "{y:b}" | "{y:u}")
            && lines.iter().all(|(tags, _)| *tags == first);
        if promote {
            let mut body = String::new();
            body.push_str(&first.replace("{y:", "{Y:"));
            body.push_str(&join_bodies(&lines));
            body
        } else {
            let mut body = String::new();
            for (index, (tags, line)) in lines.iter().enumerate() {
                if index > 0 {
                    body.push('|');
                }
                body.push_str(tags);
                body.push_str(line);
            }
            body
        }
    }
}

/// Join the text of encoded lines with the MicroDVD line separator.
fn join_bodies(lines: &[(String, String)]) -> String {
    let mut joined = String::new();
    for (index, (_, line)) in lines.iter().enumerate() {
        if index > 0 {
            joined.push('|');
        }
        joined.push_str(line);
    }
    joined
}

impl SubtitleFormat for MicroDvd {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "MicroDVD"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut valid = 0usize;
        let mut errors = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if line.trim_start().starts_with("[JRT2:") {
                return false;
            }
            if line.contains('{') && Self::parse_cue(line).is_some() {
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
            if line.trim().is_empty() {
                continue;
            }
            let Some((start, end, text)) = Self::parse_cue(line) else {
                errors += 1;
                continue;
            };
            if text.is_empty() {
                // A cue with no text is not shown; the C# reader skips it too.
                continue;
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                Self::decode_text(&text),
                TimeCode::new(Self::from_frames(start)),
                TimeCode::new(Self::from_frames(end)),
            ));
        }

        // A zero start after the first cue means "follow the previous cue";
        // a zero end means "no duration". Both are C# reader repairs.
        for index in 0..subtitle.paragraphs.len() {
            let previous_end = index
                .checked_sub(1)
                .map(|previous| subtitle.paragraphs[previous].end_time.total_milliseconds());
            let paragraph = &mut subtitle.paragraphs[index];
            if paragraph.start_time.total_milliseconds().abs() < 0.01
                && let Some(previous_end) = previous_end
            {
                paragraph.start_time = TimeCode::new(previous_end + 1.0);
            }
            if paragraph.end_time.total_milliseconds().abs() < 0.01 {
                paragraph.end_time = paragraph.start_time;
            }
            paragraph.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a MicroDVD cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            body.push('{');
            body.push_str(&Self::to_frames(paragraph.start_time.total_milliseconds()).to_string());
            body.push_str("}{");
            body.push_str(&Self::to_frames(paragraph.end_time.total_milliseconds()).to_string());
            body.push('}');
            body.push_str(&Self::encode_text(&paragraph.text));
            body.push_str(NEWLINE);
        }
        Ok(body.trim_end().to_string())
    }
}

/// The C# default frame rate, exposed for the parity tests and documentation.
pub const fn default_frame_rate() -> f64 {
    FRAME_RATE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_microdvd_fixture_reads_and_writes_back() {
        let source = "{0}{48}First line|second line\n{48}{96}مرحبا بالعالم\n";
        let mut subtitle = Subtitle::empty();
        MicroDvd
            .load_subtitle(&mut subtitle, &lines(source), "test.sub")
            .unwrap();

        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "First line\nsecond line");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");

        let written = MicroDvd.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, source.trim_end());
    }

    #[test]
    fn a_cue_level_italic_survives_the_round_trip_once() {
        let source = "{0}{24}{Y:i}all of it\n";
        let mut subtitle = Subtitle::empty();
        MicroDvd
            .load_subtitle(&mut subtitle, &lines(source), "a.sub")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "<i>all of it</i>");

        let written = MicroDvd.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(written, "{0}{24}{Y:i}all of it");
    }

    #[test]
    fn a_zero_start_follows_the_previous_cue() {
        let source = "{0}{24}first\n{0}{0}second\n";
        let mut subtitle = Subtitle::empty();
        MicroDvd
            .load_subtitle(&mut subtitle, &lines(source), "a.sub")
            .unwrap();
        let second = &subtitle.paragraphs[1];
        assert_eq!(second.start_time.total_milliseconds(), 1001.0);
        assert_eq!(second.end_time.total_milliseconds(), 1001.0);
    }

    #[test]
    fn empty_time_codes_and_spaces_in_the_header_are_repaired() {
        assert_eq!(MicroDvd::normalize("{}{}text"), "{0}{0}text");
        assert_eq!(MicroDvd::normalize("{ 24 } { 48 }text"), "{24}{48}text");
    }

    #[test]
    fn a_file_of_broken_lines_is_not_claimed() {
        let bad = lines("just prose\nmore prose\n");
        assert!(!MicroDvd.is_mine(&bad, "a.sub"));
        assert!(MicroDvd.is_mine(&lines("{0}{24}a\n"), "anything.txt"));
        assert!(!MicroDvd.is_mine(&lines("{0}{24}a\n[JRT2:another format]\n"), "a.sub"));
    }
}
