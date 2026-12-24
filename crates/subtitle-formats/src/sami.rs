//! SAMI (`.smi`) reader/writer.
//!
//! SAMI is Microsoft's Synchronized Accessible Media Interchange: an HTML-like
//! document whose captions are a sequence of
//! `<SYNC Start="milliseconds"><P Class="...">text` tags. A blank sync
//! (`&nbsp;` or an empty paragraph) clears the screen. The C# project splits
//! the family into `Sami`, `SamiModern`, `SamiAvDicPlayer` and `SamiYouTube`;
//! all share one reader/writer, because the on-disk difference is only
//! whether the tags are closed:
//!
//! - classic open form: `<SYNC Start=1000><P>text`
//! - closed form: `<SYNC Start="1000"><P>text</P></SYNC>`
//!
//! The writer emits the classic open form. Cue end times are taken from the
//! next sync (the point SAMI replaces or clears the caption) or estimated from
//! the text when no later sync exists, as the C# reader does.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::text::{decode_html_entities, optimal_display_milliseconds};
use crate::{FormatError, SubtitleFormat};

/// The highest time SAMI can carry in this engine.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// One `<SYNC>` tag and where its caption text starts.
struct Sync {
    start: i64,
    tag_start: usize,
    text_start: usize,
}

/// SAMI.
#[derive(Debug)]
pub struct Sami;

impl Sami {
    /// Parse a sync start: SAMI stores integer milliseconds.
    fn parse_start(text: &str) -> Option<i64> {
        let text = text.trim();
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let value: i64 = text.parse().ok()?;
        if !(0..=MAX_TOTAL_MILLIS as i64).contains(&value) {
            return None;
        }
        Some(value)
    }

    /// Extract the visible caption from the markup between two sync tags.
    ///
    /// `<br>` and paragraph boundaries become line breaks, every other tag is
    /// dropped, entities are decoded, and blank lines are removed. An
    /// unterminated `<` is text, not a reason to discard the caption.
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
            if matches!(
                element.as_str(),
                "br" | "p" | "/p" | "div" | "/div" | "/sync" | "clear"
            ) {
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

    /// Whether any `<SYNC Start=...>` tag carries an integer start.
    ///
    /// Detection must stay lighter than a load, so this scans the tags and
    /// rejects the `<sync>` shapes that cannot carry a caption time.
    pub(crate) fn has_usable_sync(all: &str, lowercased: &str) -> bool {
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(lowercased, "<sync", search) {
            let after_name = position + "<sync".len();
            if !matches!(
                all.as_bytes().get(after_name),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            ) {
                search = after_name;
                continue;
            }
            let Some(tag_end) = find_tag_end(all, position) else {
                return false;
            };
            let tag = &all[position..=tag_end];
            if attribute(tag, "start")
                .and_then(Sami::parse_start)
                .is_some()
            {
                return true;
            }
            search = tag_end + 1;
        }
        false
    }

    /// Whether any SAMI form (open or `</SYNC>`-closed) carries a usable sync.
    ///
    /// C# `Sami.TryLoadAndDetect` rejects the closed form only when
    /// `Name == "SAMI"`; its subclasses (`SamiModern`, `SamiYouTube`,
    /// `SamiAvDicPlayer`) accept both forms. This is their shared detection.
    pub(crate) fn detects_any_form(lines: &[String]) -> bool {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        Sami::has_usable_sync(&all, &lowercased)
    }

    /// The `<STYLE>` block the C# reader carries as the subtitle header.
    fn header_from(all: &str, lowercased: &str) -> String {
        let Some(start) = lowercased.find("<style") else {
            return String::new();
        };
        let Some(relative_end) = lowercased[start..].find("</style>") else {
            return String::new();
        };
        all[start..start + relative_end + "</style>".len()].to_string()
    }

    /// Escape paragraph text and turn line breaks into `<br />`.
    fn to_markup(text: &str) -> String {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        normalized
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\n', "<br />")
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

impl SubtitleFormat for Sami {
    fn extension(&self) -> &str {
        "smi"
    }

    fn name(&self) -> &str {
        "SAMI"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // C# `Sami.TryLoadAndDetect` returns false for the base `Sami` when
        // any line carries the exact closed marker `</SYNC>`, letting the
        // subclass variants claim the document.
        if lines.iter().any(|line| line.contains("</SYNC>")) {
            return false;
        }
        Sami::detects_any_form(lines)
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
        subtitle.header = Sami::header_from(&all, &lowercased);

        let mut syncs = Vec::new();
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(&lowercased, "<sync", search) {
            let after_name = position + "<sync".len();
            if !matches!(
                all.as_bytes().get(after_name),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
            ) {
                search = after_name;
                continue;
            }
            let Some(tag_end) = find_tag_end(&all, position) else {
                break;
            };
            let tag = &all[position..=tag_end];
            if let Some(start) = attribute(tag, "start").and_then(Sami::parse_start) {
                syncs.push(Sync {
                    start,
                    tag_start: position,
                    text_start: tag_end + 1,
                });
            }
            search = tag_end + 1;
        }

        if syncs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no <SYNC Start=...> tags were found".to_string(),
            ));
        }

        for index in 0..syncs.len() {
            let sync = &syncs[index];
            let text_end = syncs
                .get(index + 1)
                .map(|next| next.tag_start)
                .unwrap_or(all.len());
            if sync.text_start >= text_end {
                continue;
            }
            let text = Sami::clean_text(&all[sync.text_start..text_end]);
            if text.is_empty() {
                continue;
            }
            let start = sync.start as f64;
            let end = match syncs.get(index + 1) {
                Some(next) if (next.start as f64) > start => next.start as f64,
                _ => start + optimal_display_milliseconds(&text, 14.7),
            };
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start),
                TimeCode::new(end.min(MAX_TOTAL_MILLIS)),
            ));
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "the <SYNC> tags carried no caption text".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        output.push_str("<SAMI>\n<HEAD>\n<TITLE>");
        output.push_str(&title.replace('&', "&amp;").replace('<', "&lt;"));
        output.push_str(
            "</TITLE>\n<SAMIParam>\n  Metrics {time:ms;}\n  Spec {MSFT:1.0;}\n</SAMIParam>\n\
             <STYLE TYPE=\"text/css\">\n<!--\n  \
             P { font-family: Arial; font-weight: normal; color: white; background-color: black; text-align: center; }\n  \
             .ENCC { name: English; lang: en-US; SAMIType: CC; }\n-->\n</STYLE>\n</HEAD>\n<BODY>\n",
        );
        for paragraph in &subtitle.paragraphs {
            let start = paragraph
                .start_time
                .total_milliseconds()
                .clamp(0.0, MAX_TOTAL_MILLIS)
                .round() as i64;
            let end = (paragraph
                .end_time
                .total_milliseconds()
                .clamp(0.0, MAX_TOTAL_MILLIS)
                .round() as i64)
                .max(start);
            output.push_str(&format!(
                "<SYNC Start={start}><P Class=ENCC>{}",
                Sami::to_markup(&paragraph.text)
            ));
            output.push('\n');
            output.push_str(&format!("<SYNC Start={end}><P Class=ENCC>&nbsp;\n"));
        }
        output.push_str("</BODY>\n</SAMI>");
        Ok(output)
    }
}

/// SAMI YouTube (`.smi`) — "SAMI YouTube".
///
/// The C# `SamiYouTube` subclasses `Sami` and only changes `Name`. It shares
/// [`Sami`]'s load/write path and accepts both the open and the closed
/// (`</SYNC>`) form; the base [`Sami`] rejects the closed form so this variant
/// can claim it.
#[derive(Debug, Default)]
pub struct SamiYouTube;

impl SubtitleFormat for SamiYouTube {
    fn extension(&self) -> &str {
        "smi"
    }

    fn name(&self) -> &str {
        "SAMI YouTube"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        Sami::detects_any_form(lines)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        Sami.load_subtitle(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Sami.to_text(subtitle, title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = "<SAMI>\n<HEAD>\n<TITLE>Example</TITLE>\n\
<STYLE TYPE=\"text/css\">\n<!--\nP { color: white; }\n-->\n</STYLE>\n</HEAD>\n<BODY>\n\
<SYNC Start=1000><P Class=ENCC>Hello<br>مرحبا\n\
<SYNC Start=4000><P Class=ENCC>&nbsp;\n\
<SYNC Start=5000><P Class=ENCC>Second &amp; last\n\
<SYNC Start=7000><P Class=ENCC>&nbsp;\n\
</BODY>\n</SAMI>\n";

    #[test]
    fn a_classic_sami_fixture_reads_text_header_and_sync_ends() {
        let mut subtitle = Subtitle::empty();
        Sami.load_subtitle(&mut subtitle, &lines(FIXTURE), "test.smi")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert!(subtitle.header.starts_with("<STYLE"));
        assert!(subtitle.header.contains("P { color: white; }"));
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nمرحبا");
        assert_eq!(subtitle.paragraphs[1].text, "Second & last");
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 7000.0);
    }

    #[test]
    fn the_closed_sami_form_is_read_by_the_same_reader() {
        let source = "<SAMI><BODY>\n\
<SYNC Start=\"1000\"><P Class=\"ENCC\">One</P></SYNC>\n\
<SYNC Start=\"2500\"><P Class=\"ENCC\">&nbsp;</P></SYNC>\n\
</BODY></SAMI>";
        let mut subtitle = Subtitle::empty();
        Sami.load_subtitle(&mut subtitle, &lines(source), "closed.smi")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "One");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
    }

    #[test]
    fn a_round_trip_keeps_the_cues_and_their_ends() {
        let mut subtitle = Subtitle::empty();
        Sami.load_subtitle(&mut subtitle, &lines(FIXTURE), "test.smi")
            .unwrap();
        let written = Sami.to_text(&subtitle, "Example".to_string()).unwrap();
        assert!(written.contains("<TITLE>Example</TITLE>"));
        assert!(written.contains("<SYNC Start=1000><P Class=ENCC>Hello<br />مرحبا"));
        let mut reread = Subtitle::empty();
        Sami.load_subtitle(&mut reread, &lines(&written), "test.smi")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello\nمرحبا");
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(reread.paragraphs[1].text, "Second & last");
    }

    #[test]
    fn detection_requires_a_start_carrying_sync() {
        assert!(Sami.is_mine(&lines(FIXTURE), "anything.txt"));
        assert!(!Sami.is_mine(
            &lines("<html><body><sync>text</sync></body></html>"),
            "page.smi"
        ));
        assert!(!Sami.is_mine(&lines("<html><body>plain</body></html>"), "page.smi"));
    }

    #[test]
    fn the_base_sami_rejects_closed_form_and_sami_youtube_claims_it() {
        let closed = "<SAMI><BODY>\n\
<SYNC Start=\"1000\"><P Class=\"ENCC\">One</P></SYNC>\n\
<SYNC Start=\"2500\"><P Class=\"ENCC\">&nbsp;</P></SYNC>\n\
</BODY></SAMI>";
        assert!(!Sami.is_mine(&lines(closed), "closed.smi"));
        assert!(SamiYouTube.is_mine(&lines(closed), "closed.smi"));
        assert!(SamiYouTube.is_mine(&lines(FIXTURE), "open.smi"));
        assert_eq!(SamiYouTube.name(), "SAMI YouTube");
        assert_eq!(SamiYouTube.extension(), "smi");
        let mut subtitle = Subtitle::empty();
        SamiYouTube
            .load_subtitle(&mut subtitle, &lines(closed), "closed.smi")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "One");
    }

    #[test]
    fn entities_and_escaped_tags_stay_text() {
        let source = "<SAMI><BODY>\n<SYNC Start=0><P>Tom &amp; Jerry &lt;i&gt;x&lt;/i&gt;\n\
<SYNC Start=1000><P>&nbsp;\n</BODY></SAMI>";
        let mut subtitle = Subtitle::empty();
        Sami.load_subtitle(&mut subtitle, &lines(source), "entities.smi")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Tom & Jerry <i>x</i>");
    }

    #[test]
    fn an_unterminated_tag_does_not_lose_the_caption_or_panic() {
        let source = "<SAMI><BODY><SYNC Start=1000><P>Hello<unclosed";
        let mut subtitle = Subtitle::empty();
        Sami.load_subtitle(&mut subtitle, &lines(source), "broken.smi")
            .unwrap();
        assert_eq!(subtitle.paragraphs[0].text, "Hello<unclosed");
        assert!(subtitle.paragraphs[0].end_time.total_milliseconds() > 1000.0);
    }

    #[test]
    fn a_file_with_no_usable_start_is_an_error() {
        let mut subtitle = Subtitle::empty();
        let error = Sami
            .load_subtitle(
                &mut subtitle,
                &lines("<SAMI><BODY><SYNC Start=lots>text</SYNC></BODY></SAMI>"),
                "bad.smi",
            )
            .unwrap_err();
        assert!(error.to_string().contains("no <SYNC"));
    }
}
