//! # iTunes Timed Text
//!
//! Port of the C# `ItunesTimedText` class in
//! `libse/SubtitleFormats/ItunesTimedText.cs` (C# name "iTunes Timed Text",
//! extension `.itt`).
//!
//! ## What is ported
//!
//! - detection: the `.itt` file name gate, the Netflix exclusion, and the
//!   `TimedText10` base markers (the pre-TTML `xmlns:tts` draft namespace,
//!   the rosetta/imsc-rosetta marker and the IMSC 1.1 profile marker) plus
//!   the requirement of a TTML namespace and a `<p>` tag;
//! - loading, which the C# inherits from `TimedText10` (the class does not
//!   override `Load`), delegated to the TTML loader in [`crate::ttml`];
//! - the writer: the built-in iTunes header (the `normal`/`bold`/`italic`
//!   default styles and the `top`/`bottom` layout regions) and one `<p>`
//!   per paragraph with `begin`/`end`, the region the C# assigns (`top`
//!   for `{\an7}`-style forced cues, `bottom` for the rest) and a
//!   `style` attribute when the paragraph carries one.
//!
//! ## Deliberate deviations
//!
//! - typed errors: a load that finds no cue fails with
//!   [`FormatError::LoadFailed`] instead of the C# writing a corrupt file;
//! - `\n` line endings: the C# writes `Environment.NewLine`; this port
//!   always writes `\n`;
//! - no process-wide settings: the C# reads `Configuration.Settings`
//!   (frame rate, language, default color/style/region, header template,
//!   time code format). This port uses the C# default values as constants.
//! - bounded input: every scan is over the already-decoded lines and does
//!   not parse XML; hostile input is skipped or rejected, never panicked on;
//! - styling/subset limits: the source header is ignored, the SSA
//!   `[V4+ Styles]` conversion is not ported, old-style `<i>`, `<b>`, `<u>`
//!   and `<font>` tags in cue text are not converted to spans, and the
//!   `useTemplate` path (the header template setting) is not ported.

use core::{Paragraph, Subtitle, TimeCode};

use crate::ttml::Ttml;
use crate::{FormatError, SubtitleFormat};

/// The TTML namespace, which the `TimedText10` base check requires.
const TTML_NAMESPACE: &str = "http://www.w3.org/ns/ttml";
/// The pre-TTML `xmlns:tts` draft namespace marker.
const OLD_TTLS_NAMESPACE: &str = "xmlns:tts=\"http://www.w3.org/2006/04";
/// The rosetta/imsc-rosetta marker.
const IMSC_ROSETTA_MARKER: &str = "<rosetta:format>imsc-rosetta</rosetta:format>";
/// The IMSC 1.1 profile marker.
const IMSC_PROFILE_MARKER: &str = "profile/imsc1";
/// The Netflix subtitle marker.
const NETFLIX_MARKER: &str = ">Netflix Subtitle";
/// The C# default frame rate (`GeneralSettings.DefaultFrameRate`).
const DEFAULT_FRAME_RATE: f64 = 23.976;
/// The language the C# settings would leave when auto-detection is off.
const DEFAULT_LANGUAGE: &str = "en";
/// The default color of the built-in styles.
const DEFAULT_COLOR: &str = "white";

/// iTunes Timed Text — the C# `ItunesTimedText`.
#[derive(Debug)]
pub struct ItunesTimedText;

impl ItunesTimedText {
    /// The `TimedText10` base check, bounded to the markers the C# base
    /// applies before its XML parse.
    fn base_is_mine(lines: &[String]) -> bool {
        let all = lines.join("\n");
        if all.contains(OLD_TTLS_NAMESPACE) {
            return false;
        }
        if all.contains(IMSC_ROSETTA_MARKER) {
            return false;
        }
        if all.contains(IMSC_PROFILE_MARKER) {
            return false;
        }
        if !all.contains(TTML_NAMESPACE) {
            return false;
        }
        has_paragraph_tag(&all)
    }

    /// The built-in iTunes header: the default styling, the top/bottom
    /// layout, and the open body with its (emptied) div.
    fn built_in_header(
        frame_rate_text: &str,
        frame_rate_multiplier: &str,
        drop_mode: &str,
    ) -> String {
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n");
        xml.push_str("<tt xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ");
        xml.push_str("xmlns=\"http://www.w3.org/ns/ttml\" ");
        xml.push_str("xmlns:tt=\"http://www.w3.org/ns/ttml\" ");
        xml.push_str("xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" ");
        xml.push_str("xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" ");
        xml.push_str(&format!("xml:lang=\"{DEFAULT_LANGUAGE}\" "));
        xml.push_str("ttp:timeBase=\"smpte\" ");
        xml.push_str(&format!("ttp:frameRate=\"{frame_rate_text}\" "));
        xml.push_str(&format!(
            "ttp:frameRateMultiplier=\"{frame_rate_multiplier}\" "
        ));
        xml.push_str(&format!("ttp:dropMode=\"{drop_mode}\""));
        xml.push_str(">\n");
        xml.push_str("   <head>\n");
        xml.push_str("       <styling>\n");
        xml.push_str(&format!(
            "         <style tts:fontSize=\"100%\" tts:color=\"{DEFAULT_COLOR}\" tts:fontStyle=\"normal\" tts:fontWeight=\"normal\" tts:fontFamily=\"sansSerif\" xml:id=\"normal\"/>\n"
        ));
        xml.push_str(&format!(
            "         <style tts:fontSize=\"100%\" tts:color=\"{DEFAULT_COLOR}\" tts:fontStyle=\"normal\" tts:fontWeight=\"bold\" tts:fontFamily=\"sansSerif\" xml:id=\"bold\"/>\n"
        ));
        xml.push_str(&format!(
            "         <style tts:fontSize=\"100%\" tts:color=\"{DEFAULT_COLOR}\" tts:fontStyle=\"italic\" tts:fontWeight=\"normal\" tts:fontFamily=\"sansSerif\" xml:id=\"italic\"/>\n"
        ));
        xml.push_str("      </styling>\n");
        xml.push_str("      <layout>\n");
        xml.push_str("        <region xml:id=\"top\" tts:origin=\"0% 0%\" tts:extent=\"100% 15%\" tts:textAlign=\"center\" tts:displayAlign=\"before\"/>\n");
        xml.push_str("        <region xml:id=\"bottom\" tts:origin=\"0% 85%\" tts:extent=\"100% 15%\" tts:textAlign=\"center\" tts:displayAlign=\"after\"/>\n");
        xml.push_str("      </layout>\n");
        xml.push_str("   </head>\n");
        xml.push_str("   <body>\n");
        xml.push_str("       <div>\n");
        xml
    }

    /// One `<p>` for a paragraph: `begin`/`end` in the frame time code
    /// format, the region the C# assigns, and the text with `<br/>`
    /// between its lines.
    fn paragraph_markup(paragraph: &Paragraph) -> String {
        let raw = paragraph.text.as_str();
        // The built-in layout defines a top and a bottom region, and the
        // C# gives a cue the bottom region unless its text starts with
        // a "{\\an7}"/"{\\an8}"/"{\\an9}" forced cue prefix, in
        // which case the cue is top-aligned.
        let wanted_region = if raw.starts_with("{\\an7}")
            || raw.starts_with("{\\an8}")
            || raw.starts_with("{\\an9}")
        {
            "top"
        } else {
            "bottom"
        };
        let text = strip_region_prefix(raw);
        let mut open = String::from("         <p");
        open.push_str(&format!(
            " begin=\"{}\" end=\"{}\"",
            Self::format_frame_time(&paragraph.start_time),
            Self::format_frame_time(&paragraph.end_time)
        ));
        open.push_str(&format!(" region=\"{wanted_region}\""));
        if !paragraph.style.is_empty() {
            open.push_str(&format!(
                " style=\"{}\"",
                escape_attribute(&paragraph.style)
            ));
        }
        open.push('>');
        let lines: Vec<&str> = text.split('\n').collect();
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                open.push_str("<br/>");
            }
            open.push_str(&escape_xml_text(line));
        }
        open.push_str("</p>\n");
        open
    }

    /// Serialize a time code as `hh:mm:ss:ff`, the frame time code
    /// format the iTunes settings select.
    fn format_frame_time(time: &TimeCode) -> String {
        let total_milliseconds = time.total_milliseconds().max(0.0);
        let frames = (total_milliseconds * DEFAULT_FRAME_RATE / 1000.0).round();
        let frames = frames.clamp(0.0, DEFAULT_FRAME_RATE - 0.01) as i64;
        let total_seconds = (total_milliseconds / 1000.0).floor() as i64;
        let hours = total_seconds / 3600;
        let minutes = (total_seconds % 3600) / 60;
        let seconds = total_seconds % 60;
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
    }

    /// The writer: the built-in header, one `<p>` per paragraph, and the
    /// closing tags of the div and body.
    fn write(subtitle: &Subtitle) -> String {
        let frame_rate_text = DEFAULT_FRAME_RATE.round().to_string();
        let frame_rate_multiplier = if (DEFAULT_FRAME_RATE % 1.0) < 0.01 {
            "1 1"
        } else {
            "999 1000"
        };
        let drop_mode = if (DEFAULT_FRAME_RATE - 29.97).abs() < 0.01 {
            "dropNTSC"
        } else {
            "nonDrop"
        };
        let mut xml = Self::built_in_header(&frame_rate_text, frame_rate_multiplier, drop_mode);
        for paragraph in &subtitle.paragraphs {
            xml.push_str(&Self::paragraph_markup(paragraph));
        }
        xml.push_str("       </div>\n");
        xml.push_str("   </body>\n");
        xml.push_str("</tt>");
        xml
    }
}

/// A bounded approximation of the base check's XML parse: the document
/// must carry a `<p` tag.
fn has_paragraph_tag(all: &str) -> bool {
    all.match_indices("<p").any(|(position, _)| {
        matches!(
            all.as_bytes().get(position + 2),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
        )
    })
}

/// Strip a leading `"{\an7}"`-style forced cue prefix from the text.
fn strip_region_prefix(text: &str) -> &str {
    if text.starts_with("{\\an") && text.len() > 6 && text.as_bytes()[5] == b'}' {
        &text[6..]
    } else {
        text
    }
}

/// Escape text for XML content.
fn escape_xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escape a value for use inside a double-quoted XML attribute.
fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl SubtitleFormat for ItunesTimedText {
    fn extension(&self) -> &str {
        "itt"
    }

    fn name(&self) -> &str {
        "iTunes Timed Text"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        // C# ItunesTimedText.IsMine: the file name must end with ".itt"
        // (a null file name skips the check), a Netflix document is left
        // to the Netflix format, then the TimedText10 base check runs.
        if !file_name.is_empty() && !file_name.to_ascii_lowercase().ends_with(".itt") {
            return false;
        }
        let all = lines.join("\n");
        if all.contains(NETFLIX_MARKER) {
            return false;
        }
        ItunesTimedText::base_is_mine(lines)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        // The C# ItunesTimedText does not override Load; it inherits
        // the TimedText10 load, which is the TTML cue reader.
        Ttml.load_subtitle(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(ItunesTimedText::write(subtitle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttp="http://www.w3.org/ns/ttml#parameter" xml:lang="en">
  <head>
    <styling>
      <style xml:id="s1" tts:fontSize="100%"/>
    </styling>
  </head>
  <body>
    <div>
      <p begin="00:00:01.000" end="00:00:02.000">Hello<br/>World</p>
    </div>
  </body>
</tt>"#;

    #[test]
    fn itunes_detects_by_extension_and_base_marker() {
        assert!(ItunesTimedText.is_mine(&lines(FIXTURE), "movie.itt"));
        assert!(!ItunesTimedText.is_mine(&lines(FIXTURE), "movie.srt"));
        // no TTML namespace, no `<p>` tag
        assert!(!ItunesTimedText.is_mine(&lines("<p>hello</p>"), "x.itt"));
        assert!(!ItunesTimedText.is_mine(&lines("1\n2\n3"), "x.itt"));
    }

    #[test]
    fn itunes_rejects_the_netflix_document_and_the_other_ttml_markers() {
        let mut netflix = FIXTURE.to_string();
        netflix = netflix.replace("<body>", ">Netflix Subtitle\n<body>");
        assert!(!ItunesTimedText.is_mine(&lines(&netflix), "movie.itt"));
        let old = "<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\"><body><p>x</p></body></tt>";
        assert!(!ItunesTimedText.is_mine(&lines(old), "x.itt"));
        let rosetta = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><rosetta:format>imsc-rosetta</rosetta:format><body><p>x</p></body></tt>";
        assert!(!ItunesTimedText.is_mine(&lines(rosetta), "x.itt"));
    }

    #[test]
    fn itunes_parses_a_valid_fixture() {
        let mut subtitle = Subtitle::empty();
        ItunesTimedText
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "movie.itt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn itunes_writes_the_builtin_header_and_cues() {
        let mut subtitle = Subtitle::empty();
        ItunesTimedText
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "movie.itt")
            .unwrap();
        let written = ItunesTimedText.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>"));
        assert!(written.contains("<tt "));
        assert!(written.contains("ttp:timeBase=\"smpte\""));
        assert!(written.contains("ttp:dropMode=\"nonDrop\""));
        assert!(written.contains("xml:id=\"normal\""));
        assert!(written.contains("xml:id=\"bold\""));
        assert!(written.contains("xml:id=\"italic\""));
        assert!(written.contains("<region xml:id=\"top\""));
        assert!(written.contains("<region xml:id=\"bottom\""));
        assert!(written.contains("<p begin=\"00:00:01:23\""));
        assert!(written.contains("Hello<br/>World"));
        // the C# assigns the bottom region to a cue that is not a
        // top-forced one
        assert!(written.contains("region=\"bottom\""));
    }

    #[test]
    fn itunes_writes_top_region_for_forced_cues() {
        let paragraph = Paragraph::new(
            1,
            "{\\an7}Forced cue".to_string(),
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        );
        let subtitle = Subtitle::new(vec![paragraph]);
        let written = ItunesTimedText.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("region=\"top\""));
        assert!(written.contains("Forced cue"));
        assert!(!written.contains("{\\an7}"));
    }

    #[test]
    fn itunes_round_trips_a_loaded_subtitle() {
        let mut subtitle = Subtitle::empty();
        ItunesTimedText
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "movie.itt")
            .unwrap();
        let written = ItunesTimedText.to_text(&subtitle, String::new()).unwrap();
        assert!(ItunesTimedText.is_mine(&lines(&written), "out.itt"));
        let mut reread = Subtitle::empty();
        ItunesTimedText
            .load_subtitle(&mut reread, &lines(&written), "out.itt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Hello\nWorld");
        let duration = reread.paragraphs[0].end_time.total_milliseconds()
            - reread.paragraphs[0].start_time.total_milliseconds();
        assert!((duration - 1000.0).abs() < 50.0, "duration {duration} ms");
    }

    #[test]
    fn itunes_malformed_input_never_panics() {
        let hostile = [
            "",
            "<p",
            "]]><",
            "<tt",
            "a<b>c</p",
            "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p",
        ];
        for text in hostile {
            let input = lines(text);
            let _ = ItunesTimedText.is_mine(&input, "x.itt");
            let mut subtitle = Subtitle::empty();
            let _ = ItunesTimedText.load_subtitle(&mut subtitle, &input, "x.itt");
        }
        let paragraph = Paragraph::new(
            1,
            "a<b>&\"c".to_string(),
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        );
        let subtitle = Subtitle::new(vec![paragraph]);
        let written = ItunesTimedText.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("&lt;b&gt;"), "{written}");
    }
}
