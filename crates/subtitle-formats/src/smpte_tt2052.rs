//! SMPTE-TT 2052 (`.xml`, `.dfxp`) — a port of C# `SmpteTt2052`.
//!
//! ## Detection
//!
//! A file is claimed when:
//! - the file name ends in `.xml` or `.dfxp` (case-insensitive);
//! - the joined lines contain the marker `http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt#cea608`;
//! - the document has a non-recursive TTML shape (has `<p>` with a `begin` time).
//!
//! ## Loading
//!
//! Paragraph timing is parsed directly with the `ttml` helpers
//! (`parse_time`, `parse_clock_time`, `parse_offset_time`). No process-wide
//! `TimedText10TimeCodeFormat` mutation is performed; the frame rate is derived
//! from the `<tt ttp:frameRate="...">` element or defaults to 30.0 fps.
//!
//! ## Writing
//!
//! The writer emits a minimal TTML document with `ttp:frameRate` and
//! `ttp:frameRateMultiplier`, and maps `{\an7/8/9}` (or existing region) to
//! layout regions (bottom / centerCenter / topCenter).

use crate::markup::attribute;
use crate::text::optimal_display_milliseconds;
use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};
use core::{Paragraph, Subtitle, TimeCode};

/// The SMPTE-TT 2052 marker string.
const SMPTE_TT2052_MARKER: &str = "http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt#cea608";

/// Ceiling every parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = 1_000_000.0;

/// Whether the file name ends in `.xml` or `.dfxp`.
fn has_smpte_tt2052_extension(file_name: &str) -> bool {
    let lowered = file_name.to_ascii_lowercase();
    lowered.ends_with(".xml") || lowered.ends_with(".dfxp")
}

/// Check that the joined lines contain the SMPTE-TT 2052 marker.
fn has_smpte_tt2052_marker(lines: &[String]) -> bool {
    let all = lines.join("\n");
    all.to_ascii_lowercase().contains(SMPTE_TT2052_MARKER)
}

/// Check that the document has a non-recursive TTML shape (at least one `<p>` with a `begin` time).
fn has_ttml_paragraph_with_begin(lines: &[String], frame_rate: f64) -> bool {
    let all = lines.join("\n");
    let lowercased = all.to_ascii_lowercase();
    if !lowercased.contains("http://www.w3.org/ns/ttml") {
        return false;
    }
    Ttml::paragraph_ranges(&all, &lowercased)
        .iter()
        .any(|range| {
            let tag = &all[range.tag_start..=range.tag_end];
            attribute(tag, "begin")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .is_some()
        })
}

fn region_from_text(text: &str) -> &'static str {
    let trimmed = text.trim_start();
    if trimmed.starts_with("{\\an7}")
        || trimmed.starts_with("{\\an8}")
        || trimmed.starts_with("{\\an9}")
    {
        if trimmed.starts_with("{\\an8}") {
            return "topCenter";
        }
        if trimmed.starts_with("{\\an9}") {
            return "topCenter";
        }
        return "bottom";
    }
    if trimmed.starts_with("{\\an4}")
        || trimmed.starts_with("{\\an5}")
        || trimmed.starts_with("{\\an6}")
    {
        return "centerCenter";
    }
    "bottom"
}

fn to_markup(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br/>")
}

pub struct SmpteTt2052;

impl SubtitleFormat for SmpteTt2052 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "SMPTE-TT 2052"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !has_smpte_tt2052_extension(file_name) {
            return false;
        }
        if !has_smpte_tt2052_marker(lines) {
            return false;
        }
        let frame_rate =
            Ttml::frame_rate(&lines.join("\n"), &lines.join("\n").to_ascii_lowercase());
        has_ttml_paragraph_with_begin(lines, frame_rate)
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
            "<?xml version='1.0' encoding='utf-8'?>\n\
             <tt xml:lang='{language}' xmlns=\"http://www.w3.org/ns/ttml\" \
              xmlns:ttp='http://www.w3.org/ns/ttml#parameter' \
              xmlns:tts='http://www.w3.org/ns/ttml#styling' \
              xmlns:ttm='http://www.w3.org/ns/ttml#metadata' \
              xmlns:smpte='http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt' \
              xmlns:m608='http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt#cea608' \
              ttp:timeBase='media' ttp:frameRate='24' ttp:frameRateMultiplier='1000 1001'>\n\
              <head>\n\
               <metadata>\n\
                <ttm:title>SMPTE-TT 2052 subtitle</ttm:title>\n\
                <ttm:desc>SMPTE Timed Text document created by Subtitle Edit</ttm:desc>\n\
               </metadata>\n\
               <styling>\n\
                <style xml:id='basic' tts:color='white' tts:backgroundColor='transparent' \
                       tts:fontFamily='Arial' tts:fontSize='100%' tts:textAlign='center' \
                       tts:fontWeight='normal' tts:fontStyle='normal' />\n\
               </styling>\n\
               <layout>\n\
                <region xml:id='bottom' tts:backgroundColor='transparent' \
                        tts:showBackground='whenActive' tts:origin='10% 55%' \
                        tts:extent='80% 80%' tts:displayAlign='after' />\n\
                <region xml:id='centerCenter' tts:backgroundColor='transparent' \
                        tts:showBackground='whenActive' tts:origin='10% 32%' \
                        tts:extent='80% 80%' tts:displayAlign='center' />\n\
                <region xml:id='top' tts:backgroundColor='transparent' \
                        tts:showBackground='whenActive' tts:origin='10% 10%' \
                        tts:extent='80% 80%' tts:displayAlign='before' />\n\
               </layout>\n\
              </head>\n\
              <body>\n\
              <div>\n"
        );
        for paragraph in &subtitle.paragraphs {
            let region = if !paragraph.region.is_empty() {
                paragraph.region.as_str()
            } else {
                region_from_text(&paragraph.text)
            };
            let text = to_markup(&paragraph.text);
            output.push_str(&format!(
                "      <p begin='{start}' end='{end}' region='{region}' style='basic' tts:textAlign='center'>{text}</p>\n",
                start = Ttml::format_time(&paragraph.start_time),
                end = Ttml::format_time(&paragraph.end_time),
            ));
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

    const FIXTURE_MARKER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xml:lang="en" xmlns="http://www.w3.org/ns/ttml"
    xmlns:ttp="http://www.w3.org/ns/ttml#parameter"
    xmlns:tts="http://www.w3.org/ns/ttml#styling"
    xmlns:smpte="http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt"
    xmlns:m608="http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt#cea608"
    ttp:timeBase="media" ttp:frameRate="24" ttp:frameRateMultiplier="1000 1001">
  <head>
    <metadata>
      <ttm:title>SMPTE-TT 2052 subtitle</ttm:title>
      <ttm:desc>SMPTE Timed Text document created by Subtitle Edit</ttm:desc>
    </metadata>
    <styling>
      <style xml:id="basic" tts:color="white" tts:backgroundColor="transparent"
             tts:fontFamily="Arial" tts:fontSize="100%" tts:textAlign="center"
             tts:fontWeight="normal" tts:fontStyle="normal" />
    </styling>
    <layout>
      <region xml:id="bottom" tts:backgroundColor="transparent"
              tts:showBackground="whenActive" tts:origin="10% 55%"
              tts:extent="80% 80%" tts:displayAlign="after" />
      <region xml:id="centerCenter" tts:backgroundColor="transparent"
              tts:showBackground="whenActive" tts:origin="10% 32%"
              tts:extent="80% 80%" tts:displayAlign="center" />
      <region xml:id="top" tts:backgroundColor="transparent"
              tts:showBackground="whenActive" tts:origin="10% 10%"
              tts:extent="80% 80%" tts:displayAlign="before" />
    </layout>
  </head>
  <body>
  <div>
    <p begin="00:00:01:00" end="00:00:04:00" region="bottom" style="basic" tts:textAlign="center">{\an7}Hello world</p>
    <p begin="00:00:02:00" end="00:00:05:00" region="centerCenter" style="basic" tts:textAlign="center">{\an5}Center</p>
    <p begin="00:00:03:00" end="00:00:06:00" region="topCenter" style="basic" tts:textAlign="center">{\an8}Top center</p>
  </div>
  </body>
</tt>"#;

    #[test]
    fn detection_positive_has_marker_and_extension() {
        let format = SmpteTt2052;
        let fixture_lines = lines(FIXTURE_MARKER);
        // Should detect with .xml extension
        assert!(format.is_mine(&fixture_lines, "file.xml"));
        // Should detect with .dfxp extension
        assert!(format.is_mine(&fixture_lines, "file.dfxp"));
        // Should reject .srt extension
        assert!(!format.is_mine(&fixture_lines, "file.srt"));
        // Should reject without marker
        let no_marker =
            lines("<tt xmlns='http://www.w3.org/ns/ttml'><body><p begin='1s'>x</p></body></tt>");
        assert!(!format.is_mine(&no_marker, "file.xml"));
    }

    #[test]
    fn detection_negative_no_marker() {
        let format = SmpteTt2052;
        let lines =
            lines("<tt xmlns='http://www.w3.org/ns/ttml'><body><p begin='1s'>x</p></body></tt>");
        assert!(!format.is_mine(&lines, "file.xml"));
    }

    #[test]
    fn load_fixture_parses_paragraphs() {
        let mut subtitle = crate::Subtitle::empty();
        let format = SmpteTt2052;
        format
            .load_subtitle(&mut subtitle, &lines(FIXTURE_MARKER), "file.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0 // 00:00:01:00 at 24fps
        );
        // {\an7} is rendered as literal text by the RTF-to-plain-text decoder
        assert_eq!(subtitle.paragraphs[0].text, r"{\an7}Hello world");
        assert_eq!(subtitle.paragraphs[1].text, r"{\an5}Center");
        assert_eq!(subtitle.paragraphs[2].text, r"{\an8}Top center");
    }

    #[test]
    fn load_round_trip_writes_and_reads_back() {
        let mut subtitle = crate::Subtitle::empty();
        let format = SmpteTt2052;
        format
            .load_subtitle(&mut subtitle, &lines(FIXTURE_MARKER), "file.xml")
            .unwrap();
        let written = format.to_text(&subtitle, "Test Title".to_string()).unwrap();
        assert!(written.contains("xmlns=\"http://www.w3.org/ns/ttml\""));
        assert!(written.contains("ttp:frameRate='24'"));
        assert!(written.contains("xml:id='bottom'"));
        assert!(written.contains("xml:id='centerCenter'"));
        assert!(written.contains("xml:id='top'"));
        // Round-trip: re-parse the written output
        let re_written_lines = lines(&written);
        let mut reread = crate::Subtitle::empty();
        format
            .load_subtitle(&mut reread, &re_written_lines, "out.xml")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 3);
    }

    #[test]
    fn detection_negative_wrong_extension() {
        let format = SmpteTt2052;
        let lines = lines(FIXTURE_MARKER);
        assert!(!format.is_mine(&lines, "file.srt"));
        assert!(!format.is_mine(&lines, "file.ass"));
    }

    #[test]
    fn hostile_input_never_panics() {
        let format = SmpteTt2052;
        // Malformed TTML that should not panic
        let hostile = "<tt xmlns='http://www.w3.org/ns/ttml'><body><p begin='999999999999999999999h' end='1h'>Nope</p></body></tt>";
        let lines = lines(hostile);
        let mut subtitle = crate::Subtitle::empty();
        let result = format.load_subtitle(&mut subtitle, &lines, "bad.xml");
        assert!(result.is_err() || subtitle.paragraphs.is_empty());
        // Writer should also not panic
        let _ = format.to_text(&subtitle, "title".to_string());
    }
}
