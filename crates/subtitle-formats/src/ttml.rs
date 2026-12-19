//! TTML 1.0 / DFXP (`.ttml`, `.dfxp`, `.xml`) reader/writer — a practical
//! subset of the W3C Timed Text Markup Language.
//!
//! The reader handles the document shape subtitle tools actually exchange:
//! `<tt>` in the `http://www.w3.org/ns/ttml` namespace, optional
//! `ttp:frameRate` and `ttp:frameRateMultiplier`, and `<p>` elements with
//! `begin` plus `end` or `dur`. Clock times (`hh:mm:ss.mmm` and
//! `hh:mm:ss:frames`) and offset times (`500ms`, `1.5s`, `2m`, `1h`, `12f`)
//! are accepted. Text keeps `<br>` as a line break, drops other inline markup,
//! and decodes XML character and entity references. `xml:lang`, `region` and
//! `style` are carried onto the paragraph.
//!
//! Deliberate limits, so support is not overstated:
//!
//! - styling, regions, images, embedded fonts, animation and timed metadata
//!   are not interpreted or round-tripped; the writer emits one default style;
//! - the older `http://www.w3.org/2006/04` draft namespace is not claimed —
//!   it belongs to the C# `TimedText` draft format, which is not ported;
//! - layout whitespace between tags is normalized: cue text is line-trimmed
//!   and blank lines are dropped, while `xml:space="preserve"` is written so
//!   spaces inside a line survive other tools' readers.
//!
//! The C# reference is `TimedText10.cs`. This is a subset of it, not a port of
//! its style inheritance and head-index model.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::{FormatError, SubtitleFormat};

/// The namespace that identifies TTML 1.0.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The draft namespace handled by the separate C# `TimedText` format.
const OLD_NAMESPACE: &str = "http://www.w3.org/2006/04";
/// The ceiling every parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
/// TTML's default frame rate when `ttp:frameRate` is absent.
const DEFAULT_FRAME_RATE: f64 = 30.0;

/// TTML 1.0.
#[derive(Debug)]
pub struct Ttml;

/// A `<p>` element: tag bounds and the content range that follows it.
pub(crate) struct ParagraphRange {
    pub(crate) tag_start: usize,
    pub(crate) tag_end: usize,
    pub(crate) content_end: usize,
    pub(crate) self_closing: bool,
}

impl Ttml {
    /// The document frame rate from the `<tt>` element.
    pub(crate) fn frame_rate(all: &str, lowercased: &str) -> f64 {
        let mut rate = DEFAULT_FRAME_RATE;
        let Some(position) = find_ascii_case_insensitive(lowercased, "<tt", 0) else {
            return rate;
        };
        if !matches!(
            all.as_bytes().get(position + 3),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
        ) {
            return rate;
        }
        let Some(end) = find_tag_end(all, position) else {
            return rate;
        };
        let tag = &all[position..=end];
        if let Some(value) = attribute(tag, "ttp:frameRate")
            .or_else(|| attribute(tag, "frameRate"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            && (0.1..=1_000.0).contains(&value)
        {
            rate = value;
        }
        if let Some(multiplier) = attribute(tag, "ttp:frameRateMultiplier")
            .or_else(|| attribute(tag, "frameRateMultiplier"))
        {
            let parts: Vec<&str> = multiplier.split_whitespace().collect();
            if let [numerator, denominator] = parts.as_slice()
                && let (Ok(numerator), Ok(denominator)) =
                    (numerator.parse::<f64>(), denominator.parse::<f64>())
                && numerator.is_finite()
                && denominator.is_finite()
                && numerator > 0.0
                && denominator > 0.0
            {
                let scaled = rate * numerator / denominator;
                if (0.1..=1_000.0).contains(&scaled) {
                    rate = scaled;
                }
            }
        }
        rate
    }

    /// Parse a TTML time expression into milliseconds.
    pub(crate) fn parse_time(text: &str, frame_rate: f64) -> Option<f64> {
        let text = text.trim();
        if text.is_empty() || !frame_rate.is_finite() || frame_rate <= 0.0 {
            return None;
        }
        let total = if text.contains(':') {
            Self::parse_clock_time(text, frame_rate)?
        } else {
            Self::parse_offset_time(text, frame_rate)?
        };
        if total.is_finite() && (0.0..=MAX_TOTAL_MILLIS).contains(&total) {
            Some(total)
        } else {
            None
        }
    }

    /// `hh:mm:ss.mmm` or `hh:mm:ss:frames`.
    pub(crate) fn parse_clock_time(text: &str, frame_rate: f64) -> Option<f64> {
        let fields: Vec<&str> = text.split(':').collect();
        if !(3..=4).contains(&fields.len()) {
            return None;
        }
        let hours = parse_unsigned(fields[0])?;
        let minutes = parse_unsigned(fields[1])?;
        if minutes >= 60 {
            return None;
        }
        let (seconds_text, fraction) = fields[2]
            .split_once('.')
            .map(|(seconds, fraction)| (seconds, Some(fraction)))
            .unwrap_or((fields[2], None));
        let seconds = parse_unsigned(seconds_text)?;
        if seconds >= 60 {
            return None;
        }
        let mut milliseconds = match fraction {
            Some(fraction) => parse_fraction(fraction)?,
            None => 0.0,
        };
        if fields.len() == 4 {
            let frames = parse_unsigned(fields[3])? as f64;
            milliseconds += frames / frame_rate * 1000.0;
        }
        Some(
            hours as f64 * 3_600_000.0
                + minutes as f64 * 60_000.0
                + seconds as f64 * 1000.0
                + milliseconds,
        )
    }

    /// `1.5s`, `500ms`, `2m`, `1h`, `12f` and the like.
    pub(crate) fn parse_offset_time(text: &str, frame_rate: f64) -> Option<f64> {
        let split = text
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(text.len());
        let (number, unit) = text.split_at(split);
        if number.is_empty() || unit.is_empty() {
            return None;
        }
        let value: f64 = number.parse().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        let factor = match unit {
            "h" => 3_600_000.0,
            "m" => 60_000.0,
            "s" => 1000.0,
            "ms" => 1.0,
            "f" => 1000.0 / frame_rate,
            _ => return None,
        };
        Some(value * factor)
    }

    /// All non-self-closing and self-closing `<p>` elements in the document.
    pub(crate) fn paragraph_ranges(all: &str, lowercased: &str) -> Vec<ParagraphRange> {
        let mut ranges = Vec::new();
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(lowercased, "<p", search) {
            let after_name = position + 2;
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
            let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
            if self_closing {
                ranges.push(ParagraphRange {
                    tag_start: position,
                    tag_end,
                    content_end: tag_end + 1,
                    self_closing: true,
                });
                search = tag_end + 1;
                continue;
            }
            let content_start = tag_end + 1;
            let mut closing = find_ascii_case_insensitive(lowercased, "</p", content_start);
            while let Some(candidate) = closing {
                if matches!(
                    all.as_bytes().get(candidate + 3),
                    Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')
                ) {
                    break;
                }
                closing = find_ascii_case_insensitive(lowercased, "</p", candidate + 3);
            }
            match closing {
                Some(closing_start) => {
                    let closing_end = find_tag_end(all, closing_start).unwrap_or(all.len());
                    ranges.push(ParagraphRange {
                        tag_start: position,
                        tag_end,
                        content_end: closing_start,
                        self_closing: false,
                    });
                    search = closing_end.saturating_add(1);
                }
                None => {
                    ranges.push(ParagraphRange {
                        tag_start: position,
                        tag_end,
                        content_end: all.len(),
                        self_closing: false,
                    });
                    break;
                }
            }
        }
        ranges
    }

    /// Whether a tag has a usable `begin`.
    fn has_begin(tag: &str, frame_rate: f64) -> bool {
        attribute(tag, "begin")
            .and_then(|value| Self::parse_time(value, frame_rate))
            .is_some()
    }

    /// The visible cue text: `<br>` becomes a newline and other tags disappear.
    pub(crate) fn clean_text(raw: &str) -> String {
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
            let element = tag_element_name(&raw[tag_start + 1..tag_end]);
            if element == "br" {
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

    /// Serialize a time code as a TTML clock time.
    pub(crate) fn format_time(time: &TimeCode) -> String {
        let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS) as i64;
        let millis = total % 1000;
        let seconds = total / 1000 % 60;
        let minutes = total / 60_000 % 60;
        let hours = total / 3_600_000;
        format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
    }

    /// A language tag safe to write into an attribute.
    ///
    /// TTML carries BCP-47 tags: letters, digits and hyphens. Anything else
    /// came from a hostile or malformed attribute and is dropped rather than
    /// copied into the output, where a quote would end the attribute early.
    pub(crate) fn valid_language(code: &str) -> Option<&str> {
        (!code.is_empty()
            && code.len() <= 35
            && code
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'))
        .then_some(code)
    }

    /// The language declared on the root `<tt>` element, if any.
    ///
    /// Cues inherit this value when their own tag carries no `xml:lang`, which
    /// is how TTML documents normally declare one language for the whole file.
    pub(crate) fn root_language<'a>(all: &'a str, lowercased: &str) -> Option<&'a str> {
        let position = find_ascii_case_insensitive(lowercased, "<tt", 0)?;
        let after_name = position + "<tt".len();
        if !matches!(
            all.as_bytes().get(after_name),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
        ) {
            return None;
        }
        let end = find_tag_end(all, position)?;
        let tag = &all[position..=end];
        attribute(tag, "xml:lang").or_else(|| attribute(tag, "lang"))
    }

    /// The first usable cue language, or `en` when the document carries none.
    pub(crate) fn document_language(subtitle: &Subtitle) -> &str {
        subtitle
            .paragraphs
            .iter()
            .find_map(|paragraph| Ttml::valid_language(&paragraph.language))
            .unwrap_or("en")
    }

    /// Escape text and turn line breaks into `<br/>`.
    fn to_markup(text: &str) -> String {
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\n', "<br/>")
    }
}

/// Digits with no sign, space or decimal point.
fn parse_unsigned(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A decimal fraction of a second, scaled by its own digit count.
fn parse_fraction(text: &str) -> Option<f64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    let scale = 10.0f64.powi(text.len() as i32);
    Some(value / scale * 1000.0)
}

/// The lowercased element name from the inside of a tag.
fn tag_element_name(inside: &str) -> String {
    let inside = inside.trim_start();
    let inside = inside.strip_prefix('/').unwrap_or(inside);
    inside
        .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl SubtitleFormat for Ttml {
    fn extension(&self) -> &str {
        "ttml"
    }

    fn name(&self) -> &str {
        "Timed Text 1.0"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        if lowercased.contains(OLD_NAMESPACE) || !lowercased.contains(TTML_NAMESPACE) {
            return false;
        }
        // EBU-TT Part 1 is a profile with its own loader; the distribution
        // profile marker is checked there too. The generic handler must not
        // claim either, or detection order would silently decide.
        if lowercased.contains("documentebutversion") {
            return false;
        }
        let frame_rate = Ttml::frame_rate(&all, &lowercased);
        Ttml::paragraph_ranges(&all, &lowercased)
            .iter()
            .any(|range| Ttml::has_begin(&all[range.tag_start..=range.tag_end], frame_rate))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        let frame_rate = Ttml::frame_rate(&all, &lowercased);
        let document_language = Ttml::root_language(&all, &lowercased).unwrap_or("");
        subtitle.paragraphs.clear();

        let mut errors = 0usize;
        for range in Ttml::paragraph_ranges(&all, &lowercased) {
            let tag = &all[range.tag_start..=range.tag_end];
            let Some(begin) =
                attribute(tag, "begin").and_then(|value| Ttml::parse_time(value, frame_rate))
            else {
                errors += 1;
                continue;
            };
            let end = attribute(tag, "end")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .filter(|end| *end > begin)
                .or_else(|| {
                    attribute(tag, "dur")
                        .and_then(|value| Ttml::parse_time(value, frame_rate))
                        .filter(|duration| *duration > 0.0)
                        .map(|duration| begin + duration)
                });
            let content = if range.self_closing {
                ""
            } else {
                &all[range.tag_end + 1..range.content_end.min(all.len())]
            };
            let text = Ttml::clean_text(content);
            if text.is_empty() {
                continue;
            }
            let end = match end {
                Some(end) => end,
                None => begin + optimal_display_milliseconds(&text, 14.7),
            }
            .min(MAX_TOTAL_MILLIS)
            .max((begin + 1.0).min(MAX_TOTAL_MILLIS));

            let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));
            paragraph.language = attribute(tag, "xml:lang")
                .or_else(|| attribute(tag, "lang"))
                .unwrap_or(document_language)
                .to_string();
            paragraph.region = attribute(tag, "region")
                .or_else(|| attribute(tag, "xml:region"))
                .unwrap_or("")
                .to_string();
            paragraph.style = attribute(tag, "style").unwrap_or("").to_string();
            subtitle.paragraphs.push(paragraph);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no TTML <p> carried a begin time and text ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let language = Ttml::document_language(subtitle);
        let mut output = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <tt xmlns=\"http://www.w3.org/ns/ttml\" \
             xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" \
             xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" \
             ttp:timeBase=\"media\" xml:lang=\"{language}\">\n\
             \x20 <head>\n\
             \x20   <styling>\n\
             \x20     <style xml:id=\"s0\" tts:color=\"white\" tts:backgroundColor=\"black\" \
             tts:fontFamily=\"sansSerif\" tts:fontSize=\"100%\" tts:textAlign=\"center\"/>\n\
             \x20   </styling>\n\
             \x20 </head>\n\
             \x20 <body style=\"s0\">\n\
             \x20   <div>\n"
        );
        for paragraph in &subtitle.paragraphs {
            output.push_str("      <p begin=\"");
            output.push_str(&Ttml::format_time(&paragraph.start_time));
            output.push_str("\" end=\"");
            output.push_str(&Ttml::format_time(&paragraph.end_time));
            output.push('"');
            if let Some(language) = Ttml::valid_language(&paragraph.language) {
                output.push_str(" xml:lang=\"");
                output.push_str(language);
                output.push('"');
            }
            output.push_str(" xml:space=\"preserve\">");
            output.push_str(&Ttml::to_markup(&paragraph.text));
            output.push_str("</p>\n");
        }
        output.push_str("    </div>\n  </body>\n</tt>");
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xmlns="http://www.w3.org/ns/ttml"
    xmlns:ttp="http://www.w3.org/ns/ttml#parameter"
    xmlns:tts="http://www.w3.org/ns/ttml#styling"
    ttp:frameRate="25" xml:lang="ar">
  <head>
    <styling><style xml:id="s0" tts:color="white"/></styling>
  </head>
  <body style="s0">
    <div>
      <p begin="00:00:01.000" end="00:00:04.500" region="bottom" style="s0" xml:lang="ar">Hello<br/>مرحبا &amp; goodbye</p>
      <p begin="00:00:02:12" end="00:00:03:00">Second</p>
      <p begin="00:00:05.000" dur="2s" xml:space="preserve">Third</p>
    </div>
  </body>
</tt>"#;

    #[test]
    fn a_ttml_fixture_reads_clock_frame_and_dur_times() {
        let mut subtitle = Subtitle::empty();
        Ttml.load_subtitle(&mut subtitle, &lines(FIXTURE), "test.ttml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nمرحبا & goodbye");
        assert_eq!(subtitle.paragraphs[0].language, "ar");
        assert_eq!(
            subtitle.paragraphs[1].language, "ar",
            "an untagged cue inherits the root language"
        );
        assert_eq!(subtitle.paragraphs[2].language, "ar");
        assert_eq!(subtitle.paragraphs[0].region, "bottom");
        assert_eq!(subtitle.paragraphs[0].style, "s0");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            2480.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 3000.0);
        assert_eq!(subtitle.paragraphs[2].end_time.total_milliseconds(), 7000.0);
    }

    #[test]
    fn offset_times_and_a_frame_rate_multiplier_are_understood() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" ttp:frameRate="30" ttp:frameRateMultiplier="1000 1001">
<body><div><p begin="1.5s" dur="500ms">A</p><p begin="00:00:00:30" end="2s">B</p></div></body></tt>"#;
        let mut subtitle = Subtitle::empty();
        Ttml.load_subtitle(&mut subtitle, &lines(source), "test.ttml")
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert!((subtitle.paragraphs[1].start_time.total_milliseconds() - 1001.0).abs() < 0.01);
    }

    #[test]
    fn a_round_trip_keeps_text_times_and_detects_the_output() {
        let mut subtitle = Subtitle::empty();
        Ttml.load_subtitle(&mut subtitle, &lines(FIXTURE), "test.ttml")
            .unwrap();
        let written = Ttml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("xmlns=\"http://www.w3.org/ns/ttml\""));
        assert!(written.contains("xml:lang=\"ar\""), "{written}");
        assert!(written.contains("<p begin=\"00:00:01.000\" end=\"00:00:04.500\""));
        assert!(written.contains("مرحبا &amp; goodbye"));
        let written_lines = lines(&written);
        assert!(Ttml.is_mine(&written_lines, "out.ttml"));
        let mut reread = Subtitle::empty();
        Ttml.load_subtitle(&mut reread, &written_lines, "out.ttml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 3);
        assert_eq!(reread.paragraphs[0].text, "Hello\nمرحبا & goodbye");
        for paragraph in &reread.paragraphs {
            assert_eq!(paragraph.language, "ar");
        }
        assert_eq!(
            reread.paragraphs[2].end_time.total_milliseconds()
                - reread.paragraphs[2].start_time.total_milliseconds(),
            2000.0
        );
    }

    #[test]
    fn detection_rejects_other_xml_and_the_old_draft_namespace() {
        assert!(Ttml.is_mine(&lines(FIXTURE), "test.ttml"));
        assert!(!Ttml.is_mine(&lines("<root><p begin=\"1s\">text</p></root>"), "file.xml"));
        assert!(!Ttml.is_mine(
            &lines("<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\"><body><p begin=\"1s\">x</p></body></tt>"),
            "old.xml"
        ));
    }

    #[test]
    fn entities_and_inline_markup_become_plain_text() {
        let source = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div>
<p begin="0s" end="1s"><span tts:fontStyle="italic">Tom &amp; Jerry</span><br/>&lt;b&gt;x&lt;/b&gt;</p>
</div></body></tt>"#;
        let mut subtitle = Subtitle::empty();
        Ttml.load_subtitle(&mut subtitle, &lines(source), "x.ttml")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Tom & Jerry\n<b>x</b>");
    }

    #[test]
    fn an_unclosed_paragraph_keeps_the_remaining_text_without_panicking() {
        let source = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\">Hello";
        let mut subtitle = Subtitle::empty();
        Ttml.load_subtitle(&mut subtitle, &lines(source), "broken.ttml")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() > 1000.0);
    }

    #[test]
    fn hostile_times_are_rejected_and_no_paragraph_means_an_error() {
        let source = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div>\
<p begin=\"999999999999999999999h\" end=\"1h\">Nope</p>\
<p begin=\"00:00:99.000\" end=\"1s\">Nope</p>\
</div></body></tt>";
        let mut subtitle = Subtitle::empty();
        let error = Ttml
            .load_subtitle(&mut subtitle, &lines(source), "bad.ttml")
            .unwrap_err();
        assert!(error.to_string().contains("no TTML <p>"));
    }

    #[test]
    fn a_hostile_language_is_not_copied_into_the_attribute() {
        let mut paragraph = Paragraph::new(1, "x", TimeCode::new(0.0), TimeCode::new(1_000.0));
        paragraph.language = "ar\" onload=\"x".to_string();
        let subtitle = Subtitle::new(vec![paragraph]);
        let written = Ttml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("xml:lang=\"en\""), "{written}");
        assert!(!written.contains("onload"), "{written}");
    }

    #[test]
    fn the_writer_truncates_fractional_milliseconds_and_never_emits_a_bad_field() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "x",
            TimeCode::new(999.9),
            TimeCode::new(1_999.9),
        )]);
        let written = Ttml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("begin=\"00:00:00.999\""), "{written}");
        assert!(written.contains("end=\"00:00:01.999\""), "{written}");
    }
}
