//! RealText (`.rt`) reader/writer.
//!
//! RealPlayer captions are an HTML-like document with a `<Window>` block and a
//! sequence of `<Time begin="..." end="..." />` tags; the text after a tag is
//! shown until the next tag. Real-world files use lowercase tags, omit `end`,
//! and write timestamps in every short form the RealText specification allows
//! (`3`, `3.5`, `.5`, `1:20`, `1:20s`, `0:03:24.8`), so the reader is
//! permissive like the C# `RealTime` format.
//!
//! A file with a `<Window duration="...">` and no `<Time>` tags is a static
//! caption; the window duration (or an estimate from the text) is its end.
//! The writer emits the C# document shape, including its tenth-of-a-second
//! timestamps.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::{FormatError, SubtitleFormat};

/// The C# `SubtitleMaximumDisplayMilliseconds` default used to cap an
/// implicit end taken from the next tag.
const MAXIMUM_DISPLAY: f64 = 8_000.0;
/// The highest time this engine carries.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// One `<Time ...>` tag.
struct TimeTag {
    begin: f64,
    end: Option<f64>,
    tag_start: usize,
    text_start: usize,
}

/// RealText.
#[derive(Debug)]
pub struct RealTime;

impl RealTime {
    /// Parse a RealText timestamp.
    ///
    /// `dd:hh:mm:ss.xy` with every leading component optional, an optional
    /// trailing `s`, and `ms` for an explicit millisecond offset.
    fn parse_time(text: &str) -> Option<f64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Some(milliseconds) = text.strip_suffix("ms") {
            let value: f64 = milliseconds.parse().ok()?;
            return valid_time(value);
        }
        let text = text
            .strip_suffix('s')
            .or_else(|| text.strip_suffix('S'))
            .unwrap_or(text);
        let fields: Vec<&str> = text.split(':').collect();
        if fields.len() > 4 {
            return None;
        }
        let mut factor = 1000.0;
        let mut total = 0.0;
        for index in (0..fields.len()).rev() {
            let field = fields[index].trim();
            let field = if field.is_empty() { "0" } else { field };
            let value: f64 = field.parse().ok()?;
            if !value.is_finite() || value < 0.0 {
                return None;
            }
            total += value * factor;
            factor *= if index >= fields.len().saturating_sub(2) {
                60.0
            } else {
                24.0
            };
        }
        valid_time(total)
    }

    /// Every `<Time>` tag whose `begin` parses.
    fn time_tags(all: &str, lowercased: &str) -> Vec<TimeTag> {
        let mut tags = Vec::new();
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(lowercased, "<time", search) {
            let after_name = position + "<time".len();
            if !matches!(
                all.as_bytes().get(after_name),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            ) {
                search = after_name;
                continue;
            }
            let Some(tag_end) = find_tag_end(all, position) else {
                break;
            };
            let tag = &all[position..=tag_end];
            if let Some(begin) = attribute(tag, "begin").and_then(RealTime::parse_time) {
                tags.push(TimeTag {
                    begin,
                    end: attribute(tag, "end").and_then(RealTime::parse_time),
                    tag_start: position,
                    text_start: tag_end + 1,
                });
            }
            search = tag_end + 1;
        }
        tags
    }

    /// The visible text: breaks become newlines, other tags disappear and
    /// entities are decoded.
    fn clean_text(raw: &str) -> String {
        let mut output = String::with_capacity(raw.len());
        let mut index = 0;
        while let Some(relative) = raw[index..].find('<') {
            let tag_start = index + relative;
            output.push_str(&raw[index..tag_start]);
            let Some(tag_end) = find_tag_end(raw, tag_start) else {
                output.push_str(&raw[tag_start..]);
                index = raw.len();
                break;
            };
            let element = element_name(&raw[tag_start + 1..tag_end]);
            if matches!(element.as_str(), "br" | "p" | "/p" | "clear") {
                output.push('\n');
            }
            index = tag_end + 1;
        }
        if index < raw.len() {
            output.push_str(&raw[index..]);
        }

        let decoded = decode_html_entities(&output).replace('\u{00A0}', " ");
        let mut text = String::new();
        for line in decoded.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(trimmed);
        }
        text
    }

    /// The static caption after a `<Window duration="...">`.
    fn static_caption(all: &str, lowercased: &str) -> Option<Paragraph> {
        let position = find_ascii_case_insensitive(lowercased, "<window", 0)?;
        let tag_end = find_tag_end(all, position)?;
        let tag = &all[position..=tag_end];
        let text = RealTime::clean_text(&all[tag_end + 1..]);
        if text.is_empty() {
            return None;
        }
        let duration = attribute(tag, "duration")
            .and_then(RealTime::parse_time)
            .filter(|duration| *duration > 0.0)
            .unwrap_or_else(|| optimal_display_milliseconds(&text, 14.7));
        Some(Paragraph::new(
            1,
            text,
            TimeCode::new(0.0),
            TimeCode::new(duration.min(MAX_TOTAL_MILLIS)),
        ))
    }

    /// The C# writer's timestamp: `h:mm:ss.t` with one tenth.
    fn format_time(time: &TimeCode) -> String {
        let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS) as i64;
        let tenths = (total % 1000) / 100;
        let seconds = total / 1000 % 60;
        let minutes = total / 60_000 % 60;
        let hours = total / 3_600_000;
        format!("{hours}:{minutes:02}:{seconds:02}.{tenths}")
    }

    /// Escape text; the format has no cue line breaks, so they become spaces.
    fn to_markup(text: &str) -> String {
        text.replace("\r\n", " ")
            .replace(['\r', '\n'], " ")
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
}

/// Reject negatives, non-finite values and times past the engine ceiling.
fn valid_time(milliseconds: f64) -> Option<f64> {
    if milliseconds.is_finite() && (0.0..=MAX_TOTAL_MILLIS).contains(&milliseconds) {
        Some(milliseconds)
    } else {
        None
    }
}

/// The lowercased element name from the inside of a tag.
fn element_name(inside: &str) -> String {
    let inside = inside.trim_start();
    let inside = inside.strip_prefix('/').unwrap_or(inside);
    inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl SubtitleFormat for RealTime {
    fn extension(&self) -> &str {
        "rt"
    }

    fn name(&self) -> &str {
        "RealTime"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = lines.join("\n").to_ascii_lowercase();
        let has_window = all.contains("<window");
        let has_time = all.contains("<time") && all.contains("begin");
        let extension_matches = file_name.to_ascii_lowercase().ends_with(".rt");
        (has_window || extension_matches) && (has_time || has_window)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        subtitle.paragraphs.clear();

        let tags = RealTime::time_tags(&all, &lowercased);
        if tags.is_empty() {
            if let Some(paragraph) = RealTime::static_caption(&all, &lowercased) {
                subtitle.paragraphs.push(paragraph);
                return Ok(());
            }
            return Err(FormatError::LoadFailed(
                "no <Time> or timed <Window> caption was found".to_string(),
            ));
        }

        for index in 0..tags.len() {
            let tag = &tags[index];
            let text_end = tags
                .get(index + 1)
                .map(|next| next.tag_start)
                .unwrap_or(all.len());
            if tag.text_start >= text_end {
                continue;
            }
            let text = RealTime::clean_text(&all[tag.text_start..text_end]);
            if text.is_empty() {
                continue;
            }
            let end = match tag.end.filter(|end| *end > tag.begin) {
                Some(end) => end,
                None => {
                    let from_next = tags.get(index + 1).and_then(|next| {
                        (next.begin > tag.begin && next.begin - tag.begin <= MAXIMUM_DISPLAY)
                            .then_some(next.begin)
                    });
                    from_next
                        .unwrap_or_else(|| tag.begin + optimal_display_milliseconds(&text, 14.7))
                }
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(tag.begin),
                TimeCode::new(end.min(MAX_TOTAL_MILLIS)),
            ));
        }

        // Text before the first <Time> tag is shown from the start.
        if let Some(first) = tags.first()
            && first.tag_start > 0
        {
            let intro = RealTime::clean_text(&all[..first.tag_start]);
            if !intro.is_empty() {
                let end = if first.begin > 0.0 {
                    first.begin.min(optimal_display_milliseconds(&intro, 14.7))
                } else {
                    optimal_display_milliseconds(&intro, 14.7)
                };
                subtitle.paragraphs.insert(
                    0,
                    Paragraph::new(0, intro, TimeCode::new(0.0), TimeCode::new(end)),
                );
            }
        }

        subtitle.paragraphs.sort_by(|left, right| {
            left.start_time
                .total_milliseconds()
                .total_cmp(&right.start_time.total_milliseconds())
        });
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "the <Time> tags carried no caption text".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(
            "<Window\n  Width    = \"640\"\n  Height   = \"480\"\n  WordWrap = \"true\"\n\
             \x20 Loop     = \"true\"\n  bgcolor  = \"black\"\n>\n\
             <Font\n  Color = \"white\"\n  Face  = \"Arial\"\n  Size  = \"+2\"\n>\n\
             <center>\n<b>\n",
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str(&format!(
                "<Time begin=\"{}\" end=\"{}\" /><clear/>{}",
                RealTime::format_time(&paragraph.start_time),
                RealTime::format_time(&paragraph.end_time),
                RealTime::to_markup(&paragraph.text)
            ));
            output.push('\n');
        }
        output.push_str("</b>\n</center>");
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = "<Window\n  Width = \"640\"\n  Height = \"480\"\n  bgcolor = \"black\"\n>\n\
<Font Color = \"white\" Face = \"Arial\">\n<center>\n<b>\n\
<Time begin=\"0:00:01.0\" end=\"0:00:04.5\" /><clear/>Hello<br>مرحبا\n\
<Time begin=\"0:00:05.0\" /><clear/>Second &amp; last\n\
<Time begin=\"0:00:10.0\" /><clear/>Third\n\
</b>\n</center>\n";

    #[test]
    fn a_realtime_fixture_reads_explicit_and_implicit_ends() {
        let mut subtitle = Subtitle::empty();
        RealTime
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "test.rt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nمرحبا");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
        // The next tag is inside the 8 s display ceiling, so it supplies the
        // implicit end; a later tag would leave the end to the text estimate.
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            10000.0
        );
        assert_eq!(subtitle.paragraphs[1].text, "Second & last");
        assert!(subtitle.paragraphs[2].end_time.total_milliseconds() > 10000.0);
    }

    #[test]
    fn a_static_window_caption_uses_its_duration() {
        let source = "<Window duration=\"3.5\">A static caption</Window>";
        let mut subtitle = Subtitle::empty();
        RealTime
            .load_subtitle(&mut subtitle, &lines(source), "static.rt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3500.0);
        assert_eq!(subtitle.paragraphs[0].text, "A static caption");
    }

    #[test]
    fn every_short_timestamp_form_is_understood() {
        assert_eq!(RealTime::parse_time("3"), Some(3000.0));
        assert_eq!(RealTime::parse_time("3.5"), Some(3500.0));
        assert_eq!(RealTime::parse_time(".5"), Some(500.0));
        assert_eq!(RealTime::parse_time("1:20"), Some(80_000.0));
        assert_eq!(RealTime::parse_time("1:20s"), Some(80_000.0));
        assert_eq!(RealTime::parse_time("0:03:24.8"), Some(204_800.0));
        assert_eq!(RealTime::parse_time("500ms"), Some(500.0));
        assert_eq!(RealTime::parse_time("1:2:3:4"), Some(93_784_000.0));
        assert_eq!(RealTime::parse_time("-1"), None);
        assert_eq!(RealTime::parse_time("nope"), None);
    }

    #[test]
    fn a_round_trip_keeps_cues_text_and_detection() {
        let mut subtitle = Subtitle::empty();
        RealTime
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "test.rt")
            .unwrap();
        let written = RealTime.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("<Window"));
        assert!(written.contains("<Time begin=\"0:00:01.0\" end=\"0:00:04.5\" />"));
        let written_lines = lines(&written);
        assert!(RealTime.is_mine(&written_lines, "out.rt"));
        let mut reread = Subtitle::empty();
        RealTime
            .load_subtitle(&mut reread, &written_lines, "out.rt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 3);
        // The C# writer replaces a cue's line break with a space, so the
        // round trip keeps the words but not the break.
        assert_eq!(reread.paragraphs[0].text, "Hello مرحبا");
        assert_eq!(reread.paragraphs[1].text, "Second & last");
    }

    #[test]
    fn detection_needs_a_window_or_the_extension_and_a_time_or_window() {
        assert!(RealTime.is_mine(&lines(FIXTURE), "anything.txt"));
        assert!(RealTime.is_mine(&lines("<Window duration=\"2\">x</Window>"), "anything.txt"));
        assert!(RealTime.is_mine(&lines("<Time begin=\"1\" />x"), "movie.rt"));
        assert!(!RealTime.is_mine(&lines("<Time begin=\"1\" />x"), "page.html"));
        assert!(!RealTime.is_mine(&lines("<html>plain</html>"), "page.rt"));
    }

    #[test]
    fn an_unterminated_tag_and_no_caption_is_an_error_not_a_panic() {
        let source = "<Window><b><Time begin=\"1\" /><clear/>Hello<unclosed";
        let mut subtitle = Subtitle::empty();
        RealTime
            .load_subtitle(&mut subtitle, &lines(source), "broken.rt")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Hello<unclosed");

        let mut empty = Subtitle::empty();
        let error = RealTime
            .load_subtitle(&mut empty, &lines("<Window></Window>"), "empty.rt")
            .unwrap_err();
        assert!(error.to_string().contains("no <Time>"));
    }

    #[test]
    fn an_intro_before_the_first_time_tag_is_shown_from_zero() {
        let source = "<Window>Intro<Time begin=\"5s\" /><clear/>First";
        let mut subtitle = Subtitle::empty();
        RealTime
            .load_subtitle(&mut subtitle, &lines(source), "intro.rt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() > 0.0);
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() <= 5000.0);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
    }
}
