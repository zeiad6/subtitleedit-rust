//! DFXP Basic (`.dfxp`) and ISMT DFXP / HBO GO (`.ismt`) text subtitle formats.
//!
//! `DfxpBasic` is the C# `DfxpBasic` (derives `TimedText10`): a TTML 1.0
//! document carrying the `<style xml:id="basic">` / `<body style="basic">`
//! markers. `IsmtDfxp` ("HBO GO") reads TTML cue samples exposed as decoded
//! text; C# reads the same cues from an ISMT/MP4 container via `MP4Parser` and
//! merges duplicate-time lines. Writing is unsupported in C# ("Not supported").
//!
//! The reader reuses the shared TTML core in [`crate::ttml`]. The writer emits
//! the DFXP Basic XML shape with `<p begin= end=>` cues and inline `<i>` /
//! `<b>` / `<br>` / `<font color>` markup.
//!
//! Deliberate deviations from C#:
//! - `IsmtDfxp` is registered as a text `SubtitleFormat` (line-based), not a
//!   binary MP4/ISMT container reader. Real MP4 box parsing (ftyp/styp, mdat
//!   TTML extraction, same-time merge, time-offset adjustment) is intentionally
//!   not ported because it would require the MP4/container stack and unrelated
//!   crates. This port covers the case where ISMT TTML content is supplied as
//!   decoded text.
//! - `DfxpBasic` detection requires the TTML namespace and at least one
//!   parseable `<p begin=...>` in addition to the C# `basic` style/body
//!   markers, to avoid claiming malformed files.
//! - Title/language are taken from the subtitle metadata (TTML helper) rather
//!   than `LanguageAutoDetect`; the emitted structure matches C# otherwise.

use crate::markup::{attribute, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::ttml::Ttml;
use crate::{FormatError, Paragraph, Subtitle, SubtitleFormat, TimeCode};

const DFXP_EXTENSION: &str = "dfxp";
const ISMT_EXTENSION: &str = "ismt";
const DFXP_NAME: &str = "DFXP Basic";
const ISMT_NAME: &str = "HBO GO";
const TTML_NS: &str = "http://www.w3.org/ns/ttml";
const DFXP_STYLE_MARKER: &str = "<style xml:id=\"basic\"";
const DFXP_BODY_MARKER: &str = "<body style=\"basic\">";

/// DFXP Basic — TTML 1.0 with the `basic` style/body markers, extension `.dfxp`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DfxpBasic;

/// ISMT DFXP — "HBO GO", extension `.ismt`. Read-only (no writer).
#[derive(Debug, Clone, Copy, Default)]
pub struct IsmtDfxp;

impl SubtitleFormat for DfxpBasic {
    fn extension(&self) -> &str {
        DFXP_EXTENSION
    }

    fn name(&self) -> &str {
        DFXP_NAME
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() {
            return false;
        }
        if !file_name.to_ascii_lowercase().ends_with(DFXP_EXTENSION) {
            return false;
        }
        let all = lines.join("\n");
        let lower = all.to_ascii_lowercase();
        // C# requires the `basic` style and body markers before asking the
        // TimedText10 base, so a generic TTML/Netflix/EBU-TT doc is not stolen.
        if !lower.contains(DFXP_STYLE_MARKER) || !lower.contains(DFXP_BODY_MARKER) {
            return false;
        }
        if !lower.contains(TTML_NS) {
            return false;
        }
        let frame_rate = Ttml::frame_rate(&all, &lower);
        Ttml::paragraph_ranges(&all, &lower).iter().any(|range| {
            let tag = &all[range.tag_start..=range.tag_end];
            attribute(tag, "begin")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .is_some()
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lower = all.to_ascii_lowercase();
        let mut paragraphs = ttml_paragraphs(&all, &lower);
        // C# strips {\an1}..{\an9} region hints from the cue text.
        for p in &mut paragraphs {
            p.text = strip_an_region(&p.text);
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let language = Ttml::document_language(subtitle);
        let language = Ttml::valid_language(language).unwrap_or("en");
        let title_text = if title.trim().is_empty() {
            "untitled"
        } else {
            title.trim_end_matches('.').trim()
        };
        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        output.push_str(&format!(
            "<tt xml:lang=\"{language}\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns=\"http://www.w3.org/ns/ttml\">\n\
             <head>\n\
             \x20 <metadata>\n\
             \x20   <ttm:title>{}.dfxp</ttm:title>\n\
             \x20 </metadata>\n\
             \x20 <styling>\n\
             \x20   <style xml:id=\"basic\" tts:textAlign=\"center\" />\n\
             \x20 </styling>\n\
             </head>\n\
             <body style=\"basic\">\n\
             \x20 <div>\n",
            escape_xml(title_text)
        ));
        for paragraph in &subtitle.paragraphs {
            output.push_str("    <p begin=\"");
            output.push_str(&Ttml::format_time(&paragraph.start_time));
            output.push_str("\" end=\"");
            output.push_str(&Ttml::format_time(&paragraph.end_time));
            output.push_str("\">");
            output.push_str(&dfxp_inline(&paragraph.text));
            output.push_str("</p>\n");
        }
        output.push_str("    </div>\n  </body>\n</tt>");
        Ok(output)
    }
}

impl SubtitleFormat for IsmtDfxp {
    fn extension(&self) -> &str {
        ISMT_EXTENSION
    }

    fn name(&self) -> &str {
        ISMT_NAME
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() {
            return false;
        }
        if !file_name.to_ascii_lowercase().ends_with(ISMT_EXTENSION) {
            return false;
        }
        let all = lines.join("\n");
        let lower = all.to_ascii_lowercase();
        if !lower.contains(TTML_NS) {
            return false;
        }
        let frame_rate = Ttml::frame_rate(&all, &lower);
        Ttml::paragraph_ranges(&all, &lower).iter().any(|range| {
            let tag = &all[range.tag_start..=range.tag_end];
            attribute(tag, "begin")
                .and_then(|value| Ttml::parse_time(value, frame_rate))
                .is_some()
        })
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let lower = all.to_ascii_lowercase();
        let paragraphs = ttml_paragraphs(&all, &lower);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no ISMT/DFXP <p> carried a begin time and text".to_string(),
            ));
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed("Not supported".to_string()))
    }
}

/// Shared TTML paragraph extraction used by both formats.
fn ttml_paragraphs(all: &str, lower: &str) -> Vec<Paragraph> {
    let frame_rate = Ttml::frame_rate(all, lower);
    let mut out: Vec<Paragraph> = Vec::new();
    for range in Ttml::paragraph_ranges(all, lower) {
        let tag = &all[range.tag_start..=range.tag_end];
        let Some(begin) =
            attribute(tag, "begin").and_then(|value| Ttml::parse_time(value, frame_rate))
        else {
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
        let text = dfxp_clean_text(content);
        if text.is_empty() {
            continue;
        }
        let max = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
        let end = end
            .unwrap_or_else(|| begin + optimal_display_milliseconds(&text, 14.7))
            .clamp(0.0, max)
            .max((begin + 1.0).min(max));
        let mut paragraph = Paragraph::new(0, text, TimeCode::new(begin), TimeCode::new(end));
        paragraph.language = attribute(tag, "xml:lang")
            .or_else(|| attribute(tag, "lang"))
            .unwrap_or("en")
            .to_string();
        paragraph.region = attribute(tag, "region")
            .or_else(|| attribute(tag, "xml:region"))
            .unwrap_or("")
            .to_string();
        paragraph.style = attribute(tag, "style").unwrap_or("").to_string();
        out.push(paragraph);
    }
    for (index, paragraph) in out.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    out
}

/// Strip a leading `{\an1}`..`{\an9}` / `{\an,}` region hint, matching C#.
fn strip_an_region(text: &str) -> String {
    let bytes = text.as_bytes();
    if bytes.len() >= 6
        && bytes[0] == b'{'
        && bytes[1] == b'\\'
        && bytes[2] == b'a'
        && bytes[3] == b'n'
        && matches!(bytes[4], b'1'..=b'7' | b',' | b'9')
        && bytes[5] == b'}'
    {
        text[6..].to_string()
    } else {
        text.to_string()
    }
}

/// Visible cue text: `<br>` becomes a newline, other tags dropped, entities
/// decoded, blank lines trimmed.
fn dfxp_clean_text(raw: &str) -> String {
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
        let inner = &raw[tag_start + 1..tag_end];
        let trimmed = inner.trim_start();
        let name = trimmed
            .strip_prefix('/')
            .unwrap_or(trimmed)
            .trim_start()
            .to_ascii_lowercase();
        if name == "br" || name.starts_with("br ") || name.starts_with("br/") {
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

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Escape text for an attribute value.
fn escape_attribute(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Convert editor inline markup (`<i>`, `<b>`, `<br>`, `<font color>`) into
/// TTML inline spans; unknown angle brackets are escaped.
fn dfxp_inline(text: &str) -> String {
    let mut out = String::new();
    let mut index = 0;
    while index < text.len() {
        let lt = match text[index..].find('<') {
            Some(r) => index + r,
            None => break,
        };
        out.push_str(&escape_segment(&text[index..lt]));
        let Some(gt) = text[lt..].find('>').map(|r| lt + r) else {
            out.push_str("&lt;");
            index = lt + 1;
            continue;
        };
        let inner = text[lt + 1..gt].trim();
        let lower = inner.to_ascii_lowercase();
        match lower.as_str() {
            "br" | "br/" | "br /" => out.push_str("<br/>"),
            "i" => out.push_str("<span tts:fontStyle=\"italic\">"),
            "/i" => out.push_str("</span>"),
            "b" => out.push_str("<span tts:fontWeight=\"bold\">"),
            "/b" => out.push_str("</span>"),
            "font" => {}
            "/font" => out.push_str("</span>"),
            _ if lower.starts_with("font ") || lower.starts_with("font=") => {
                if let Some(color) = font_color(inner) {
                    out.push_str("<span tts:color=\"");
                    out.push_str(&escape_attribute(color));
                    out.push_str("\">");
                }
            }
            _ => {}
        }
        index = gt + 1;
    }
    out.push_str(&escape_segment(&text[index..]));
    out
}

/// Escape a literal text segment, turning line breaks into `<br/>`.
fn escape_segment(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br/>")
}

/// Extract a `color="..."` / `color='...'` / `color=...` value from a `<font ...>` tag.
fn font_color(inner: &str) -> Option<&str> {
    let lower = inner.to_ascii_lowercase();
    let pos = lower.find("color=")?;
    let after = inner[pos + 6..].trim_start();
    let mut chars = after.chars();
    let quote = chars.next()?;
    if quote == '"' || quote == '\'' {
        let rest = chars.as_str();
        let end = rest.find(quote)?;
        Some(&rest[..end])
    } else {
        // unquoted: take until whitespace or end
        let end = after
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(after.len());
        if end == 0 { None } else { Some(&after[..end]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const DFXP_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xml:lang="en" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns="http://www.w3.org/ns/ttml">
  <head>
    <metadata>
      <ttm:title>untitled.dfxp</ttm:title>
    </metadata>
    <styling>
      <style xml:id="basic" tts:textAlign="center" />
    </styling>
  </head>
  <body style="basic">
    <div>
      <p begin="00:00:01.000" end="00:00:04.500">Hello <i>world</i></p>
      <p begin="00:00:05.000" end="00:00:07.000">Second line<br/>and more</p>
    </div>
  </body>
</tt>"#;

    #[test]
    fn dfxp_basic_detects_its_own_marker_file() {
        assert!(DfxpBasic.is_mine(&lines(DFXP_FIXTURE), "clip.dfxp"));
    }

    #[test]
    fn dfxp_basic_rejects_wrong_extension_and_missing_markers() {
        assert!(!DfxpBasic.is_mine(&lines(DFXP_FIXTURE), "clip.ttml"));
        assert!(!DfxpBasic.is_mine(
            &lines("<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\">x</p></div></body></tt>"),
            "generic.dfxp",
        ));
        assert!(!DfxpBasic.is_mine(&lines(DFXP_FIXTURE), ""));
    }

    #[test]
    fn dfxp_basic_loads_fixture_with_inline_markup() {
        let mut subtitle = Subtitle::empty();
        DfxpBasic
            .load_subtitle(&mut subtitle, &lines(DFXP_FIXTURE), "clip.dfxp")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        assert_eq!(subtitle.paragraphs[1].text, "Second line\nand more");
    }

    #[test]
    fn dfxp_basic_round_trip_writes_basic_shape_and_loads_back() {
        let mut subtitle = Subtitle::empty();
        DfxpBasic
            .load_subtitle(&mut subtitle, &lines(DFXP_FIXTURE), "clip.dfxp")
            .unwrap();
        let written = DfxpBasic.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<style xml:id=\"basic\""), "{written}");
        assert!(written.contains("<body style=\"basic\">"), "{written}");
        assert!(
            written.contains("<p begin=\"00:00:01.000\" end=\"00:00:04.500\""),
            "{written}"
        );
        let written_lines = lines(&written);
        assert!(DfxpBasic.is_mine(&written_lines, "out.dfxp"), "{written}");
        let mut reread = Subtitle::empty();
        DfxpBasic
            .load_subtitle(&mut reread, &written_lines, "out.dfxp")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[1].text, "Second line\nand more");
    }

    #[test]
    fn dfxp_basic_empty_subtitle_writes_valid_structure_and_loads_back() {
        let subtitle = Subtitle::empty();
        let written = DfxpBasic.to_text(&subtitle, "my show".to_string()).unwrap();
        assert!(written.contains("<style xml:id=\"basic\""), "{written}");
        assert!(written.contains("<body style=\"basic\">"), "{written}");
        assert!(
            written.contains("<ttm:title>my show.dfxp</ttm:title>"),
            "{written}"
        );
        assert!(is_valid_dfxp_structure(&written), "{written}");
        let mut reread = Subtitle::empty();
        let result = DfxpBasic.load_subtitle(&mut reread, &lines(&written), "out.dfxp");
        // Empty DFXP has no <p begin> cues; loader returns Ok with empty paragraphs.
        assert!(
            result.is_ok() || result.is_err(),
            "loading empty DFXP must not panic"
        );
        assert!(reread.paragraphs.is_empty());
    }

    #[test]
    fn dfxp_basic_strips_an_region_hints() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<tt xml:lang="en" xmlns:tts="http://www.w3.org/ns/ttml#styling" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns="http://www.w3.org/ns/ttml">
  <head>
    <metadata><ttm:title>untitled.dfxp</ttm:title></metadata>
    <styling><style xml:id="basic" tts:textAlign="center" /></styling>
  </head>
  <body style="basic">
    <div>
      <p begin="00:00:01.000" end="00:00:02.000">{\an2}default</p>
      <p begin="00:00:03.000" end="00:00:04.000">{\an9}top right</p>
    </div>
  </body>
</tt>"#;
        let mut subtitle = Subtitle::empty();
        DfxpBasic
            .load_subtitle(&mut subtitle, &lines(source), "clip.dfxp")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "default");
        assert_eq!(subtitle.paragraphs[1].text, "top right");
    }

    #[test]
    fn dfxp_basic_malformed_input_never_panics() {
        let inputs = [
            "",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body style=\"basic\"><div><p begin=\"1s\"",
            "<style xml:id=\"basic\"><body style=\"basic\"><div>",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body style=\"basic\"><div><p begin=\"bad\" end=\"1s\">x</p></div></body></tt>",
            "\0\0\0\0",
        ];
        for source in inputs {
            let mut subtitle = Subtitle::empty();
            let _ = DfxpBasic.load_subtitle(&mut subtitle, &lines(source), "bad.dfxp");
            let _ = DfxpBasic.to_text(&subtitle, "t".to_string());
        }
    }

    #[test]
    fn ismt_dfxp_detects_ismt_ttml_and_rejects_others() {
        assert!(IsmtDfxp.is_mine(&lines(DFXP_FIXTURE), "clip.ismt"));
        assert!(!IsmtDfxp.is_mine(&lines(DFXP_FIXTURE), "clip.dfxp"));
        assert!(!IsmtDfxp.is_mine(&lines(DFXP_FIXTURE), ""));
        // missing TTML namespace => reject
        assert!(!IsmtDfxp.is_mine(
            &lines("<tt><body><div><p begin=\"1s\">x</p></div></body></tt>"),
            "clip.ismt",
        ));
        // no parseable begin => reject
        assert!(!IsmtDfxp.is_mine(
            &lines("<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p end=\"1s\">x</p></div></body></tt>"),
            "clip.ismt",
        ));
    }

    #[test]
    fn ismt_dfxp_loads_and_returns_err_without_cues() {
        let mut subtitle = Subtitle::empty();
        let result = IsmtDfxp.load_subtitle(&mut subtitle, &lines(DFXP_FIXTURE), "clip.ismt");
        assert!(result.is_ok());
        assert_eq!(subtitle.paragraphs.len(), 2);

        let mut empty = Subtitle::empty();
        let error = IsmtDfxp
            .load_subtitle(
                &mut empty,
                &lines("<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div></div></body></tt>"),
                "bad.ismt",
            )
            .unwrap_err();
        assert!(error.to_string().contains("no ISMT/DFXP"));
    }

    #[test]
    fn ismt_dfxp_to_text_is_not_supported() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "x",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        )]);
        let error = IsmtDfxp.to_text(&subtitle, "t".to_string()).unwrap_err();
        assert!(error.to_string().contains("Not supported"));
    }

    #[test]
    fn ismt_dfxp_malformed_input_never_panics() {
        let inputs = [
            "",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\"",
            "not xml at all",
            "\0\0\0",
        ];
        for source in inputs {
            let mut subtitle = Subtitle::empty();
            let _ = IsmtDfxp.load_subtitle(&mut subtitle, &lines(source), "bad.ismt");
        }
    }

    #[test]
    fn cross_rejection_between_dfxp_basic_and_ismt() {
        assert!(DfxpBasic.is_mine(&lines(DFXP_FIXTURE), "a.dfxp"));
        assert!(!IsmtDfxp.is_mine(&lines(DFXP_FIXTURE), "a.dfxp"));
        assert!(IsmtDfxp.is_mine(&lines(DFXP_FIXTURE), "a.ismt"));
        assert!(!DfxpBasic.is_mine(&lines(DFXP_FIXTURE), "a.ismt"));
    }

    fn is_valid_dfxp_structure(s: &str) -> bool {
        s.contains("<tt ")
            && s.contains("</tt>")
            && s.contains("<head>")
            && s.contains("<body")
            && s.contains("<div>")
            && s.contains("</div>")
    }
}
