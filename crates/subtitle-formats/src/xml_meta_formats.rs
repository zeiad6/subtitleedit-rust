//! XML subtitle formats ported from the C# SubtitleFormats classes
//! `TimeXml`, `TimeXml2`, `UTSubtitleXml`, `FilmEditXml`, `TimedImagesXml`,
//! `CombinedXml`, `FlashXml`, `IssXml`, `NinsightXml`, `SmilTimesheetData`,
//! `TimedText200604CData` and `TimedText200604Ooyala`.
//!
//! C# file references (all under `/root/Downloads/Subtitle/src/libse/SubtitleFormats`):
//! - `TimeXml.cs`
//! - `TimeXml2.cs`
//! - `UTSubtitleXml.cs`
//! - `FilmEditXml.cs`
//! - `TimedImagesXml.cs`
//! - `CombinedXml.cs`
//! - `FlashXml.cs`
//! - `IssXml.cs`
//! - `NinsightXml.cs`
//! - `SmilTimesheetData.cs`
//! - `TimedText200604CData.cs`
//! - `TimedText200604Ooyala.cs`
//!
//! # Documented differences
//!
//! - The ports scan the simple, non-namespaced XML shape by string search
//!   instead of using an XML DOM; malformed or non-matching documents load
//!   as empty rather than failing, matching the C# `catch` that leaves the
//!   (empty) subtitle in place.
//! - `TimedImagesXml` is read-only in C# (`ToText` returns
//!   "Not supported!"), so the port reports
//!   [`FormatError::SerializeFailed`] for writes.
//! - `CombinedXml` splits the document by string search instead of an XML
//!   DOM, and its C# `ToText` sentinel "Not implemented!" is reported as
//!   [`FormatError::SerializeFailed`].
//! - `FlashXml`, `IssXml`, `NinsightXml` and `SmilTimesheetData` scan the
//!   simple, non-namespaced XML shape by string search; C# uses an XML DOM.
//!   `IssXml` and `NinsightXml` have no C# `IsMine` override, so the port
//!   detects them by attempting a load.
//! - `IssXml`'s writer emits the C# fixed Korean styling template verbatim.
//! - `SmilTimesheetData` fills missing end times and caps cue length with the
//!   C# default settings (14.7 characters/second, 7000 ms maximum).
//! - `TimedText200604CData` and `TimedText200604Ooyala` delegate detection
//!   and loading to [`crate::formats::TimedText200604`]; Ooyala writes
//!   `xml:lang="und"` where C# auto-detects the language.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::line_format_helpers::renumber;
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, decode_html_entities, frames_to_milliseconds_at,
    frames_to_milliseconds_max_999_at, optimal_display_milliseconds, split_lines, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

fn all_text(lines: &[String]) -> String {
    lines.join(NEWLINE)
}

/// Remove a wrapping `<![CDATA[...]]>` section, returning its raw content
/// (C#'s DOM hands CDATA content back as `InnerText`).
fn strip_cdata_wrapper(text: &str) -> String {
    let text = text.trim();
    text.strip_prefix("<![CDATA[")
        .and_then(|text| text.strip_suffix("]]>"))
        .unwrap_or(text)
        .to_string()
}

/// Unwrap every `<![CDATA[...]]>` section in a document, leaving the raw
/// content in place. Markup inside a section is treated as markup once the
/// wrapper is gone (C# `InnerText` would keep it literal).
fn strip_all_cdata(all: &str) -> String {
    let mut out = String::with_capacity(all.len());
    let mut from = 0;
    while let Some(offset) = all[from..].find("<![CDATA[") {
        let at = from + offset;
        out.push_str(&all[from..at]);
        match all[at + "<![CDATA[".len()..].find("]]>") {
            Some(rel) => {
                out.push_str(&all[at + "<![CDATA[".len()..at + "<![CDATA[".len() + rel]);
                from = at + "<![CDATA[".len() + rel + "]]>".len();
            }
            None => {
                out.push_str(&all[at..]);
                from = all.len();
            }
        }
    }
    out.push_str(&all[from..]);
    out
}

/// Escape element text the way the C# `InnerText` setter does (`&`, `<`, `>`).
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Find `<name ...>...</name>` blocks whose start tag is `<name` followed by
/// a separator (so `<StItem` does not match `<StItemList`). Returns
/// (start tag, inner text); self-closing tags yield an empty inner text.
fn find_named_blocks(all: &str, name: &str) -> Vec<(String, String)> {
    let needle = format!("<{name}");
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find(&needle) {
        let start = from + offset;
        let after = start + needle.len();
        match all[after..].chars().next() {
            Some(' ') | Some('\t') | Some('\n') | Some('\r') | Some('/') | Some('>') => {}
            _ => {
                from = start + 1;
                continue;
            }
        }
        let Some(gt_rel) = all[after..].find('>') else {
            break;
        };
        let gt = after + gt_rel;
        let tag = &all[start..=gt];
        if tag.trim_end().ends_with("/>") {
            blocks.push((tag.to_string(), String::new()));
            from = gt + 1;
            continue;
        }
        let close = format!("</{name}>");
        let Some(close_rel) = all[gt + 1..].find(&close) else {
            break;
        };
        let close_at = gt + 1 + close_rel;
        blocks.push((tag.to_string(), all[gt + 1..close_at].to_string()));
        from = close_at + close.len();
    }
    blocks
}

/// The `<open>`..`</close>` blocks, as raw text.
fn find_blocks(all: &str, open: &str, close: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find(open) {
        let start = from + offset;
        let after = start + open.len();
        match all[after..].find(close) {
            Some(rel) => {
                let end = after + rel + close.len();
                blocks.push(all[start..end].to_string());
                from = end;
            }
            None => break,
        }
    }
    blocks
}

/// The inner text of a non-self-closing child element `<tag>...</tag>`.
fn element_inner(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = block.find(&open)? + open.len();
    let rel = block[start..].find(&close)?;
    Some(block[start..start + rel].to_string())
}

/// The value of `name="value"` in a start tag.
fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{}=\"", name);
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Decode a `h;mm;ss,mmm` time code.
fn decode_timecode(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text
        .split([';', '.', ':', ','])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 4 {
        return None;
    }
    let hours = parts[0].parse::<i64>().ok()?;
    let minutes = parts[1].parse::<i64>().ok()?;
    let seconds = parts[2].parse::<i64>().ok()?;
    let millis = parts[3].parse::<i64>().ok()?;
    let total = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + millis;
    Some(TimeCode::new(total as f64))
}

/// Decode an `h;mm;ss;ff` frame time code at the default frame rate.
fn decode_frame_clock(text: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = text.split(':').filter(|part| !part.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    let hours = parts[0].parse::<i64>().ok()?;
    let minutes = parts[1].parse::<i64>().ok()?;
    let seconds = parts[2].parse::<i64>().ok()?;
    let frames = parts[3].parse::<i64>().ok()?;
    let millis = frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    let total = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + millis as i64;
    Some(TimeCode::new(total as f64))
}

/// Encode a total-millisecond time code as `hh:mm:ss,mmm`.
fn format_millis(total: f64) -> String {
    let total = total.round() as i64;
    let hours = total / 3_600_000;
    let minutes = (total % 3_600_000) / 60_000;
    let seconds = (total % 60_000) / 1_000;
    let millis = total % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

/// Encode a total-millisecond time code as an `hh:mm:ss:ff` frame clock.
fn encode_frame_clock(total: f64) -> String {
    let (hours, minutes, seconds, millis) = time_parts(&TimeCode::new(total));
    let frames = milliseconds_to_frames_max_frame_rate(millis as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// Format a total-seconds value the way the C# `string.Format("{0:0.0##}")`
/// does: one decimal digit minimum, trailing zeros removed.
fn format_seconds(seconds: f64) -> String {
    let mut text = format!("{seconds:.2}");
    while text.ends_with('0') {
        text.pop();
        if text.ends_with('.') {
            break;
        }
    }
    if text.ends_with('.') {
        text.push('0');
    }
    text
}

/// `Xml` — the TimeXml class (`.xml`).
#[derive(Debug)]
pub struct TimeXml;

impl SubtitleFormat for TimeXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Xml"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("<Paragraph>") || !all.contains("<Text>") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<Paragraph>") || !all.contains("<Text>") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        for block in find_blocks(&all, "<Paragraph>", "</Paragraph>") {
            let (Some(start), Some(end), Some(text)) = (
                element_inner(&block, "StartMilliseconds"),
                element_inner(&block, "EndMilliseconds"),
                element_inner(&block, "Text"),
            ) else {
                continue;
            };
            let Ok(start_ms) = start.trim().parse::<f64>() else {
                continue;
            };
            let Ok(end_ms) = end.trim().parse::<f64>() else {
                continue;
            };
            if !start_ms.is_finite() || !end_ms.is_finite() {
                continue;
            }
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Subtitle>\n");
        for paragraph in &subtitle.paragraphs {
            out.push_str("  <Paragraph>\n");
            out.push_str(&format!("    <Number>{}</Number>\n", paragraph.number));
            out.push_str(&format!(
                "    <StartMilliseconds>{}</StartMilliseconds>\n",
                paragraph.start_time.total_milliseconds().round() as i64
            ));
            out.push_str(&format!(
                "    <EndMilliseconds>{}</EndMilliseconds>\n",
                paragraph.end_time.total_milliseconds().round() as i64
            ));
            out.push_str(&format!(
                "    <Text>{}</Text>\n",
                escape_xml_text(&strip_html_tags(&paragraph.text))
            ));
            out.push_str("  </Paragraph>\n");
        }
        out.push_str("</Subtitle>\n");
        Ok(out)
    }
}

/// `Xml 2` — the TimeXml2 class (`.xml`).
#[derive(Debug)]
pub struct TimeXml2;

impl SubtitleFormat for TimeXml2 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Xml 2"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("<Subtitles>") || !all.contains("<Text>") || !all.contains("<Duration>") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<Subtitles>") || !all.contains("<Text>") || !all.contains("<Duration>") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        for block in find_blocks(&all, "<Subtitle>", "</Subtitle>") {
            let (Some(start), Some(end), Some(text)) = (
                element_inner(&block, "Start"),
                element_inner(&block, "End"),
                element_inner(&block, "Text"),
            ) else {
                continue;
            };
            let (Some(start), Some(end)) = (decode_timecode(&start), decode_timecode(&end)) else {
                continue;
            };
            paragraphs.push(Paragraph::new(0, text, start, end));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Subtitles>\n");
        for paragraph in &subtitle.paragraphs {
            out.push_str("  <Subtitle>\n");
            out.push_str(&format!("    <Number>{}</Number>\n", paragraph.number));
            out.push_str(&format!(
                "    <Start>{}</Start>\n",
                format_millis(paragraph.start_time.total_milliseconds())
            ));
            out.push_str(&format!(
                "    <End>{}</End>\n",
                format_millis(paragraph.end_time.total_milliseconds())
            ));
            out.push_str(&format!(
                "    <Duration>{}</Duration>\n",
                format_millis(
                    paragraph.end_time.total_milliseconds()
                        - paragraph.start_time.total_milliseconds()
                )
            ));
            out.push_str(&format!(
                "    <Text>{}</Text>\n",
                escape_xml_text(&strip_html_tags(&paragraph.text))
            ));
            out.push_str("  </Subtitle>\n");
        }
        out.push_str("</Subtitles>\n");
        Ok(out)
    }
}

/// Collect the `<ut ...>inner</ut>` blocks as (start tag, inner text).
fn find_ut_blocks(all: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find("<ut") {
        let start = from + offset;
        let after = start + "<ut".len();
        if !matches!(all[after..].chars().next(), Some(' ') | Some('>')) {
            from = start + 4;
            continue;
        }
        let Some(gt_rel) = all[after..].find('>') else {
            break;
        };
        let gt = after + gt_rel;
        let tag = &all[start..=gt];
        let Some(close_rel) = all[gt + 1..].find("</ut>") else {
            break;
        };
        let close = gt + 1 + close_rel;
        let inner = &all[gt + 1..close];
        blocks.push((tag.to_string(), inner.to_string()));
        from = close + "</ut>".len();
    }
    blocks
}

/// The inner text of a `<ut>` block: `<br>` variants become line breaks and
/// CDATA markers are removed.
fn ut_inner_text(inner: &str) -> String {
    let text = inner.replace("<br />", "\n").replace("<br>", "\n");
    text.strip_prefix("<![CDATA[")
        .and_then(|text| text.strip_suffix("]]>"))
        .unwrap_or(&text)
        .to_string()
}

/// `UT Subtitle xml` — the UTSubtitleXml class (`.xml`).
#[derive(Debug)]
pub struct UTSubtitleXml;

impl SubtitleFormat for UTSubtitleXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "UT Subtitle xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("<uts") || !all.contains("secOut=") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<uts") || !all.contains("secOut=") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        for (tag, inner) in find_ut_blocks(&all) {
            let (Some(sec_in), Some(sec_out)) = (tag_attr(&tag, "secIn"), tag_attr(&tag, "secOut"))
            else {
                continue;
            };
            let Ok(start_sec) = sec_in.trim().parse::<f64>() else {
                continue;
            };
            let Ok(end_sec) = sec_out.trim().parse::<f64>() else {
                continue;
            };
            let text = ut_inner_text(&inner);
            paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_sec * 1000.0),
                TimeCode::new(end_sec * 1000.0),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<uts>\n");
        for paragraph in &subtitle.paragraphs {
            let start = format_seconds(paragraph.start_time.total_seconds());
            let end = format_seconds(paragraph.end_time.total_seconds());
            let cdata_text = paragraph.text.replace('\n', "<br>");
            let inner = if cdata_text.contains("]]>") {
                // C# falls back to `ut.InnerText`, which escapes the text.
                escape_xml_text(&cdata_text)
            } else {
                format!("<![CDATA[{}]]>", cdata_text)
            };
            out.push_str(&format!(
                "<ut secOut=\"{}\" secIn=\"{}\">{}</ut>\n",
                end, start, inner
            ));
        }
        out.push_str("</uts>\n");
        Ok(out)
    }
}

/// `Film Edit xml` — the FilmEditXml class (`.xml`).
#[derive(Debug)]
pub struct FilmEditXml;

impl SubtitleFormat for FilmEditXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Film Edit xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("</filmeditxml>") || !all.contains("</subtitle>") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("</filmeditxml>") || !all.contains("</subtitle>") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        for block in find_blocks(&all, "<subtitle>", "</subtitle>") {
            let (Some(text), Some(in_text), Some(out_text)) = (
                element_inner(&block, "text"),
                element_inner(&block, "in"),
                element_inner(&block, "out"),
            ) else {
                continue;
            };
            let text = text.replace("\\N", "\n");
            let (Some(start), Some(end)) = (
                decode_frame_clock(in_text.trim()),
                decode_frame_clock(out_text.trim()),
            ) else {
                continue;
            };
            let end_ms = end.total_milliseconds();
            if !end_ms.is_finite() || end_ms <= 0.0 || text.is_empty() {
                continue;
            }
            paragraphs.push(Paragraph::new(0, text, start, end));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<filmeditxml>\n",
            "<font>Arial</font>\n",
            "<points>22</points>\n",
            "<width>720</width>\n",
            "<height>576</height>\n",
            "<virtualwidth>586</virtualwidth>\n",
            "<virtualheight>330</virtualheight>\n",
            "<par>1420</par>\n",
            "<fps>25</fps>\n",
            "<dropped>False</dropped>\n",
        ));
        for paragraph in &subtitle.paragraphs {
            let duration_ms =
                paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
            let seconds = (duration_ms / 1000.0).round() as i64;
            let dur_frames = milliseconds_to_frames_max_frame_rate(duration_ms);
            let text = escape_xml_text(&strip_html_tags(&paragraph.text).replace('\n', "\\N"));
            out.push_str("<subtitle>\n");
            out.push_str(&format!("<num>{}</num>\n", paragraph.number));
            out.push_str(&format!("<dur>{}:{:02}</dur>\n", seconds, dur_frames));
            out.push_str(&format!("<text>{}</text>\n", text));
            out.push_str(&format!(
                "<in>{}</in>\n",
                encode_frame_clock(paragraph.start_time.total_milliseconds())
            ));
            out.push_str(&format!(
                "<out>{}</out>\n",
                encode_frame_clock(paragraph.end_time.total_milliseconds())
            ));
            out.push_str("<align>C</align>\n");
            out.push_str("<posx>0</posx>\n");
            out.push_str("<posy>308</posy>\n");
            out.push_str("<memo></memo>\n");
            out.push_str("</subtitle>\n");
        }
        out.push_str("</filmeditxml>\n");
        Ok(out)
    }
}

/// `Timed Images XML` — the TimedImagesXml class (`.xml`).
///
/// Read-only: C# `ToText` returns "Not supported!".
#[derive(Debug)]
pub struct TimedImagesXml;

impl SubtitleFormat for TimedImagesXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Images XML"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !all.contains("<TimedImages") || !all.contains(" i=\"") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<TimedImages") || !all.contains(" i=\"") {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        let mut from = 0;
        while let Some(offset) = all[from..].find("<I ") {
            let start = from + offset;
            let Some(gt_rel) = all[start..].find('>') else {
                break;
            };
            let gt = start + gt_rel;
            let tag = &all[start..=gt];
            if !tag.trim_end().ends_with("/>") {
                from = gt + 1;
                continue;
            }
            let (Some(image), Some(start_s), Some(end_s)) =
                (tag_attr(tag, "i"), tag_attr(tag, "s"), tag_attr(tag, "e"))
            else {
                continue;
            };
            let (Ok(start_s), Ok(end_s)) =
                (start_s.trim().parse::<f64>(), end_s.trim().parse::<f64>())
            else {
                continue;
            };
            if image.trim().is_empty() || !start_s.is_finite() || !end_s.is_finite() {
                continue;
            }
            let mut paragraph = Paragraph::new(
                0,
                image.trim().to_string(),
                TimeCode::new(start_s * 1000.0),
                TimeCode::new(end_s * 1000.0),
            );
            if let Some(extra) = tag_attr(tag, "x")
                .zip(tag_attr(tag, "y"))
                .and_then(|(x, y)| {
                    Some(format!(
                        "{},{}",
                        x.trim().parse::<i64>().ok()?,
                        y.trim().parse::<i64>().ok()?
                    ))
                })
            {
                paragraph.extra = extra;
            }
            paragraphs.push(paragraph);
            from = gt + 1;
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // C# returns "Not supported!" for TimedImagesXml.
        Err(FormatError::SerializeFailed(
            "C# returns \"Not supported!\"".to_string(),
        ))
    }
}

// ========================================================================
// Combined xml — the C# `CombinedXml` class
// ========================================================================

/// The XML declaration CombinedXml splits on.
const COMBINED_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>";

/// Split the document at every occurrence of the declaration; each part
/// starts with one (C# `CombinedXml.LoadSubtitle`).
fn combined_parts(all: &str) -> Vec<String> {
    let mut positions = Vec::new();
    let mut from = 0;
    while let Some(offset) = all[from..].find(COMBINED_DECLARATION) {
        positions.push(from + offset);
        from += offset + COMBINED_DECLARATION.len();
    }
    let mut parts = Vec::new();
    for (index, position) in positions.iter().enumerate() {
        let end = positions.get(index + 1).copied().unwrap_or(all.len());
        parts.push(all[*position..end].to_string());
    }
    parts
}

/// C# `MergeLinesSameTextUtils.MergeLinesWithSameTextInSubtitle(..., false,
/// 250)`: consecutive cues with identical text closer than 250 ms merge into
/// one whose end is the later of the two.
fn merge_same_text(paragraphs: Vec<Paragraph>, max_ms_between: f64) -> Vec<Paragraph> {
    let mut merged: Vec<Paragraph> = Vec::with_capacity(paragraphs.len());
    for paragraph in paragraphs {
        match merged.last_mut() {
            Some(last)
                if last.text == paragraph.text
                    && paragraph.start_time.total_milliseconds()
                        - last.end_time.total_milliseconds()
                        <= max_ms_between =>
            {
                if paragraph.end_time.total_milliseconds() > last.end_time.total_milliseconds() {
                    last.end_time = paragraph.end_time;
                }
            }
            _ => merged.push(paragraph),
        }
    }
    merged
}

/// `Combined xml` — the CombinedXml class (`.xml`).
///
/// C# splits the document at every `<?xml version="1.0" encoding="utf-8"?>`
/// declaration, loads each part with TimedText10, NetflixTimedText and
/// ItunesTimedText, and merges consecutive same-text cues within 250 ms. The
/// C# `ToText` returns the literal string "Not implemented!"; the port
/// reports [`FormatError::SerializeFailed`] instead of writing that sentinel.
#[derive(Debug)]
pub struct CombinedXml;

impl SubtitleFormat for CombinedXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Combined xml"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !all_text(lines).contains(COMBINED_DECLARATION) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self.load_subtitle(&mut subtitle, lines, file_name).is_err() {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains(COMBINED_DECLARATION) {
            return Ok(());
        }
        let delegates: [&dyn SubtitleFormat; 3] = [
            &crate::formats::Ttml,
            &crate::formats::NetflixTimedText,
            &crate::formats::ItunesTimedText,
        ];
        let mut paragraphs = Vec::new();
        for part in combined_parts(&all) {
            let part_lines: Vec<String> = part.lines().map(str::to_string).collect();
            for delegate in delegates {
                if delegate.is_mine(&part_lines, file_name) {
                    let mut sub = Subtitle::empty();
                    if delegate
                        .load_subtitle(&mut sub, &part_lines, file_name)
                        .is_ok()
                    {
                        paragraphs.extend(sub.paragraphs);
                    }
                }
            }
        }
        subtitle.paragraphs = merge_same_text(paragraphs, 250.0);
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "C# returns \"Not implemented!\"".to_string(),
        ))
    }
}

// ========================================================================
// Flash Xml — the C# `FlashXml` class
// ========================================================================

/// Parse a Flash Xml time: `1.5s` seconds, or `hh:mm:ss.ms` split on `:`,
/// `.` and `,` (C# `FlashXml.GetTimeCode`).
fn parse_flash_time(text: &str) -> Option<TimeCode> {
    let text = text.trim();
    if let Some(value) = text.strip_suffix('s') {
        let seconds: f64 = value.trim().parse().ok()?;
        if !seconds.is_finite() {
            return None;
        }
        return Some(TimeCode::new(seconds * 1000.0));
    }
    let parts: Vec<&str> = text
        .split([':', '.', ','])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let millis: i64 = parts[3].parse().ok()?;
    let total = (hours * 3600 + minutes * 60 + seconds) as f64 * 1000.0 + millis as f64;
    Some(TimeCode::new(total))
}

/// Format total milliseconds as `hh:mm:ss.mm` (the C# `{Milliseconds:00}`
/// pads to two digits but never truncates).
fn format_flash_time(time: &TimeCode) -> String {
    let (hours, minutes, seconds, millis) = time_parts(time);
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:02}")
}

/// `Flash Xml` — the FlashXml class (`.xml`).
///
/// C# selects `div/p` nodes with an XML DOM; the port scans `<p>` start tags
/// anywhere in the document (Flash Xml only places them under `<div>`).
#[derive(Debug)]
pub struct FlashXml;

impl SubtitleFormat for FlashXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Flash Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = all_text(lines);
        if !((all.contains("<tt>") || all.contains("<tt "))
            && all.contains("<sub>")
            && all.contains("<div"))
        {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !((all.contains("<tt>") || all.contains("<tt "))
            && all.contains("<sub>")
            && all.contains("<div"))
        {
            return Ok(());
        }
        let mut paragraphs = Vec::new();
        let mut start_seconds = 0.0f64;
        for (tag, inner) in find_named_blocks(&all, "p") {
            let start = match tag_attr(&tag, "begin") {
                Some(raw) => match parse_flash_time(&raw) {
                    Some(code) => code,
                    None => continue, // C# catch: the node is skipped
                },
                None => TimeCode::new(start_seconds * 1000.0),
            };
            let end = if let Some(raw) = tag_attr(&tag, "end") {
                match parse_flash_time(&raw) {
                    Some(code) => code,
                    None => continue,
                }
            } else if let Some(raw) = tag_attr(&tag, "dur") {
                match parse_flash_time(&raw) {
                    Some(duration) => {
                        TimeCode::new(start.total_milliseconds() + duration.total_milliseconds())
                    }
                    None => continue,
                }
            } else {
                TimeCode::new(start.total_milliseconds() + 3000.0)
            };
            // C#'s DOM hands back a CDATA section's raw content; the port
            // strips the wrapper by string search.
            let inner = strip_cdata_wrapper(&inner);
            let text = inner
                .replace("<sub>", "")
                .replace("</sub>", "")
                .replace("<br />", NEWLINE)
                .replace("<br/>", NEWLINE)
                .replace("<br>", NEWLINE);
            paragraphs.push(Paragraph::new(0, text, start, end));
            start_seconds = end.total_seconds();
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<tt>\n   <div>\n");
        for paragraph in &subtitle.paragraphs {
            let text = strip_html_tags(&paragraph.text).replace('\n', "<br />");
            let body = if text.contains("]]>") {
                // C# falls back to InnerText (which escapes) when the text
                // cannot be expressed in one CDATA section.
                escape_xml_text(&text)
            } else {
                format!("<![CDATA[<sub>{text}</sub>]]>")
            };
            out.push_str(&format!(
                "      <p begin=\"{}\" end=\"{}\">{}</p>\n",
                format_flash_time(&paragraph.start_time),
                format_flash_time(&paragraph.end_time),
                body
            ));
        }
        out.push_str("   </div>\n</tt>");
        Ok(out)
    }
}

// ========================================================================
// ATS ISS — the C# `IssXml` class
// ========================================================================

/// C# `RegexTimeCodes`: `^\d\d:\d\d:\d\d:\d\d$`.
fn is_iss_frame_clock(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 11
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes[8] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 2 | 5 | 8) || byte.is_ascii_digit())
}

/// The C# `TimeCode.ParseHHMMSSFFToMilliseconds` at the given frame rate.
fn parse_iss_frame_clock(text: &str, frame_rate: f64) -> Option<TimeCode> {
    if !is_iss_frame_clock(text) {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: f64 = parts[3].parse().ok()?;
    let millis = frames_to_milliseconds_max_999_at(frames, frame_rate);
    Some(TimeCode::new(
        hours as f64 * 3_600_000.0 + minutes as f64 * 60_000.0 + seconds as f64 * 1000.0 + millis,
    ))
}

/// `ATS ISS` — the IssXml class (`.ats`).
///
/// C# has no `IsMine` override, so detection loads the file: a document with
/// `<StTextList` whose `<StItem>` entries parse. The port mirrors that. Every
/// paragraph ends where the next one starts (C# post-pass), and cues without
/// text are dropped by C# `RemoveEmptyLines`.
#[derive(Debug)]
pub struct IssXml;

impl SubtitleFormat for IssXml {
    fn extension(&self) -> &str {
        "ats"
    }

    fn name(&self) -> &str {
        "ATS ISS"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !all_text(lines).contains("<StTextList") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains("<StTextList") {
            return Ok(());
        }
        let frame_rate = if all.contains("Use2997DropFrame=\"1\"") {
            29.97
        } else {
            DEFAULT_FRAME_RATE
        };
        let mut paragraphs = Vec::new();
        for (tag, inner) in find_named_blocks(&all, "StItem") {
            let Some(tc) = tag_attr(&tag, "TC") else {
                continue;
            };
            let Ok(start_ms) = tc.trim().parse::<f64>() else {
                continue;
            };
            if !start_ms.is_finite() {
                continue;
            }
            let mut texts = Vec::new();
            for (_st_tag, st_inner) in find_named_blocks(&inner, "StText") {
                texts.push(st_inner);
            }
            let mut start = TimeCode::new(start_ms);
            let text = if texts.len() > 1 {
                format!("{}{NEWLINE}{}", texts[0], texts[1])
                    .trim()
                    .to_string()
            } else if texts.len() == 1 {
                texts[0].trim().to_string()
            } else {
                String::new()
            };
            let iss_code = if texts.len() == 3 && is_iss_frame_clock(texts[2].trim()) {
                parse_iss_frame_clock(texts[2].trim(), frame_rate)
            } else {
                None
            };
            if let Some(code) = iss_code {
                start = code;
            }
            paragraphs.push(Paragraph::new(0, text, start, TimeCode::new(0.0)));
        }
        // C#: every paragraph ends where the next one starts; the last keeps 0.
        let mut with_ends = Vec::with_capacity(paragraphs.len());
        for (index, paragraph) in paragraphs.iter().enumerate() {
            let end = paragraphs
                .get(index + 1)
                .map(|next| next.start_time)
                .unwrap_or(TimeCode::new(0.0));
            with_ends.push(Paragraph::new(
                paragraph.number,
                paragraph.text.clone(),
                paragraph.start_time,
                end,
            ));
        }
        // C# RemoveEmptyLines(): cues without text are dropped.
        with_ends.retain(|paragraph| !paragraph.text.trim().is_empty());
        subtitle.paragraphs = with_ends;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // The C# structure verbatim (its fixed Korean styling template); the
        // StItem list the C# appends inside <StItemList>.
        let mut out = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
            "<ISS>\n",
            "   <Project ScreenHeight=\"480\" ScreenWidth=\"720\" OffsetTc=\"0\" TcMemo=\"\" TcEnd=\"\" TcStart=\"\" TcUser=\"\" TransMemo=\"\" TransEnd=\"\" TransStart=\"\" TransUser=\"\" CreateMemo=\"\" CreateDate=\"2012-06-30\" CreateUser=\"\" MovieFile=\"C:\\Documents and Settings\\Imac\\My Documents\\밀레니엄3부_1.5.mpg\" Title=\"프로젝트명\"/>\n",
            "   <StyleList CurStyle=\"\">\n",
            "       <Style Name=\"해설자\">\n",
            "           <FontAttr BoxGradientType=\"0\" BoxGradient=\"0\" BoxOpacity2=\"100\" BoxColor2=\"0,0,0\" BoxOpacity=\"100\" BoxColor=\"0,255,0\" BoxMargin=\"(0,0)\" Box=\"0\" ShadowDepth=\"(2,2)\" ShadowOpacity=\"10\" ShadowAntiAlias=\"1\" ShadowColor=\"128,128,128\" Shadow=\"0\" OutlineHardness2=\"50\" OutlineWidth2=\"3\" OutlineAntiAlias2=\"1\" OutlineColor2=\"0,0,0\" Outline2=\"0\" OutlineHardness=\"50\" OutlineWidth=\"2\" OutlineAntiAlias=\"1\" OutlineColor=\"0,0,0\" Outline=\"0\" GradientType=\"0\" Gradient=\"0\" Opacity2=\"100\" AntiAlias2=\"1\" Color2=\"255,255,255\" Opacity=\"100\" AntiAlias=\"1\" Color=\"255,0,255\" StrikeOut=\"0\" Underline=\"0\" Italic=\"0\" Bold=\"1\" CharSet=\"129\" Width=\"12\" Height=\"14\" FaceName=\"굴림\"/>\n",
            "           <ParaAttr ORDER=\"LEFT\" ALIGN=\"MIDDLE\" JUSTIFY=\"CENTER\"/>\n",
            "       </Style>\n",
            "       <Style Name=\"보통\">\n",
            "           <FontAttr BoxGradientType=\"0\" BoxGradient=\"0\" BoxOpacity2=\"100\" BoxColor2=\"0,0,0\" BoxOpacity=\"100\" BoxColor=\"0,255,0\" BoxMargin=\"(0,0)\" Box=\"0\" ShadowDepth=\"(2,2)\" ShadowOpacity=\"10\" ShadowAntiAlias=\"1\" ShadowColor=\"128,128,128\" Shadow=\"0\" OutlineHardness2=\"50\" OutlineWidth2=\"3\" OutlineAntiAlias2=\"1\" OutlineColor2=\"0,0,0\" Outline2=\"0\" OutlineHardness=\"50\" OutlineWidth=\"2\" OutlineAntiAlias=\"1\" OutlineColor=\"0,0,0\" Outline=\"1\" GradientType=\"0\" Gradient=\"0\" Opacity2=\"100\" AntiAlias2=\"1\" Color2=\"255,255,255\" Opacity=\"100\" AntiAlias=\"1\" Color=\"255,255,255\" StrikeOut=\"0\" Underline=\"0\" Italic=\"0\" Bold=\"0\" CharSet=\"129\" Width=\"12\" Height=\"12\" FaceName=\"굴림체\"/>\n",
            "           <ParaAttr ORDER=\"CENTER\" ALIGN=\"MIDDLE\" JUSTIFY=\"CENTER\"/>\n",
            "       </Style>\n",
            "   </StyleList>\n",
            "   <Environment DefaultStyle=\"해설자\"/>\n",
            "   <VoiceCheckInOut VoiceOutCheckFrame=\"3\" VoiceOutCheckPoint=\"4\" VoiceInCheckFrame=\"3\" VoiceInCheckPoint=\"8\"/><MoveUserTcFrame Value=\"3\"/>\n",
            "   <AutoSave DurationMin=\"10\" Use=\"1\"/>\n",
            "   <AutoMoveByEnter Use=\"1\"/>\n",
            "   <AutoMoveByCharCount Use=\"0\"/>\n",
            "   <TrackList>\n",
            "       <Track Name=\"기본 트랙\" DisplayChannel=\"0\" Display=\"1\" RowCount=\"280\" Bottom=\"470\" Right=\"710\" Top=\"320\" Left=\"10\" StyleName=\"해설자\">\n",
            "           <FcpProperty Use2997DropFrame=\"1\" LineColor=\"0,0,0\" UseLineColor=\"0\" TextColor=\"255,255,255\" UseTextColor=\"0\" CenterY=\"0\" CenterX=\"0\" UseCenter=\"0\" TextOpacity=\"100\" LineWidth=\"50\" UseLineWidth=\"0\" Aspect=\"1.000000\" FontSize=\"26\" UseFontSize=\"0\" Alignment=\"2\" UseAlignment=\"0\" Style=\"1\" UseStyle=\"0\" FontName=\"Stone Sans ITC TT\" UseFontName=\"0\" Tracking=\"0.800000\" LineSoftness=\"15\" Leading=\"-10.000000\"/>\n",
            "           <ChannelDefineList>\n",
            "               <ChannelDefine Name=\"기본 채널\" Bottom=\"470\" Right=\"710\" Top=\"320\" Left=\"10\" StyleName=\"해설자\"/>\n",
            "               <ChannelDefine Name=\"영어\" Bottom=\"470\" Right=\"710\" Top=\"320\" Left=\"10\" StyleName=\"해설자\"/>\n",
            "               <ChannelDefine Name=\"시간\" Bottom=\"470\" Right=\"710\" Top=\"320\" Left=\"10\" StyleName=\"해설자\"/>\n",
            "           </ChannelDefineList>\n",
            "           <StItemList>",
        ));
        let mut number = 1i64;
        for paragraph in &subtitle.paragraphs {
            let start_tc = paragraph.start_time.total_milliseconds().round() as i64;
            let end_tc = paragraph.end_time.total_milliseconds().round() as i64;
            out.push_str(&format!(
                "<StItem Memo=\"\" TC=\"{start_tc}\" Row=\"{number}\"><StTextList><StText StyleName=\"해설자\" Mark=\"0\">{}</StText><StText StyleName=\"해설자\" Mark=\"0\"/><StText StyleName=\"해설자\" Mark=\"0\">{}</StText></StTextList></StItem>",
                escape_xml_text(&paragraph.text),
                encode_frame_clock(paragraph.start_time.total_milliseconds())
            ));
            number += 1;
            out.push_str(&format!(
                "<StItem Memo=\"\" TC=\"{end_tc}\" Row=\"{number}\"><StTextList><StText StyleName=\"해설자\" Mark=\"0\"></StText><StText StyleName=\"해설자\" Mark=\"0\"/><StText StyleName=\"해설자\" Mark=\"0\">{}</StText></StTextList></StItem>",
                format_millis(paragraph.end_time.total_milliseconds())
            ));
            number += 1;
        }
        out.push_str("</StItemList>\n       </Track>\n   </TrackList>\n</ISS>");
        Ok(out)
    }
}

// ========================================================================
// Ninsight Xml — the C# `NinsightXml` class
// ========================================================================

/// `Ninsight Xml` — the NinsightXml class (`.xml`).
///
/// C# has no `IsMine` override, so detection loads the file: a document with
/// `<TEXT_TRACK` whose `<TEXT_CLIP>` entries carry `TIMECODEIN`/`TIMECODEOUT`
/// frame counts (decoded at the default frame rate). C# reads the whole clip
/// InnerText; the port takes the `<TEXT>` element, the only text node the C#
/// template carries.
#[derive(Debug)]
pub struct NinsightXml;

impl SubtitleFormat for NinsightXml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Ninsight Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !all_text(lines).contains("<TEXT_TRACK") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut all = all_text(lines);
        if !all.contains("<TEXT_TRACK") {
            return Ok(());
        }
        // C# strips a DOCTYPE before parsing.
        if let Some((start, cut)) = all
            .find("<!DOCTYPE")
            .and_then(|start| all[start..].find('>').map(|end| (start, start + end + 1)))
        {
            all = format!("{}{}", &all[..start], &all[cut..]);
        }
        let mut paragraphs = Vec::new();
        for (tag, inner) in find_named_blocks(&all, "TEXT_CLIP") {
            let (Some(start_raw), Some(end_raw)) =
                (tag_attr(&tag, "TIMECODEIN"), tag_attr(&tag, "TIMECODEOUT"))
            else {
                continue;
            };
            let (Ok(start_frames), Ok(end_frames)) = (
                start_raw.trim().parse::<f64>(),
                end_raw.trim().parse::<f64>(),
            ) else {
                continue;
            };
            if !start_frames.is_finite() || !end_frames.is_finite() {
                continue;
            }
            let text = element_inner(&inner, "TEXT").unwrap_or_default();
            paragraphs.push(Paragraph::new(
                0,
                decode_html_entities(&text),
                TimeCode::new(frames_to_milliseconds_at(start_frames, DEFAULT_FRAME_RATE)),
                TimeCode::new(frames_to_milliseconds_at(end_frames, DEFAULT_FRAME_RATE)),
            ));
        }
        subtitle.paragraphs = paragraphs;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><FILE xmlns=\"http://www.ninsight.com/Subtitle\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" Title=\"TAKEN\" Version=\"1.8\" Type=\"Protitle\"><TRACKS><TEXT_TRACK Name=\"Subtitle\"><TEXT_VERSION Lang=\"FRE\"><TEXT_HEAD><DATE>2018-05-11</DATE><MODEL BoxActive=\"true\" BoxType=\"0\" Bordered=\"true\" RowMax=\"23\" InterLine=\"4\" FontName=\"Microsoft Sans Serif\" FontSizeFull=\"31\" TopAreaSave=\"1000\" BottomAreaSave=\"1000\" LeftAreaSave=\"1000\" RightAreaSave=\"1000\" FramePerSec=\"25\" FramePerSecDivisor=\"1\" UseDropFrames=\"false\"/></TEXT_HEAD>",
        );
        for paragraph in &subtitle.paragraphs {
            let start_frames =
                (paragraph.start_time.total_milliseconds() / 1000.0 * DEFAULT_FRAME_RATE).round();
            let end_frames =
                (paragraph.end_time.total_milliseconds() / 1000.0 * DEFAULT_FRAME_RATE).round();
            out.push_str(&format!(
                concat!(
                    "<TEXT_CLIP TIMECODEIN=\"{start}\" TIMECODEOUT=\"{end}\">",
                    "<IMG sizeX=\"720\" sizeY=\"576\" sizeYVisible=\"576\" BitCount=\"32\" Compression=\"png\"/>",
                    "<LIGNES><LIGNE Align=\"center\" Interline=\"4\" Position=\"519\"><SECTIONS>",
                    "<SECTION_TEXT TimecodeIn=\"90804\" TimecodeOut=\"90822\">",
                    "<TEXT>{text}</TEXT>",
                    "<FONT Name=\"Microsoft Sans Serif\" Size=\"31\" Color=\"$FFFFFFFF\">",
                    "<EDGE Color=\"$FF000000\" Size=\"2\" Active=\"true\"/>",
                    "<STYLE Italic=\"false\" Bold=\"false\" Underline=\"false\" Strikeout=\"false\"/>",
                    "<SHADOW Active=\"false\"/></FONT><LIVE/><BACKGROUND Color=\"$FF000000\"/>",
                    "</SECTION_TEXT></SECTIONS></LIGNE></LIGNES>",
                    "<POSITION POS_X=\"72\" POS_Y=\"484\" WIDTH=\"576\" HEIGHT=\"39\"/></TEXT_CLIP>"
                ),
                start = start_frames as i64,
                end = end_frames as i64,
                text = escape_xml_text(&paragraph.text)
            ));
        }
        out.push_str("</TEXT_VERSION></TEXT_TRACK></TRACKS></FILE>");
        Ok(out)
    }
}

// ========================================================================
// SMIL Timesheet — the C# `SmilTimesheetData` class
// ========================================================================

/// The C# default `SubtitleMaximumDisplayMilliseconds` setting.
const SMIL_MAXIMUM_DISPLAY_MILLISECONDS: f64 = 7000.0;
/// The C# default `SubtitleOptimalCharactersPerSeconds` setting.
const SMIL_CHARACTERS_PER_SECOND: f64 = 14.7;

/// Encode total milliseconds the way the C# `EncodeTime` does.
fn encode_smil_time(time: &TimeCode) -> String {
    let (hours, minutes, seconds, millis) = time_parts(time);
    let centis = millis / 10;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}.{centis:02}")
    } else if minutes > 9 {
        format!("{minutes:02}:{seconds:02}.{centis:02}")
    } else {
        format!("{minutes}:{seconds:02}.{centis:02}")
    }
}

/// Split a SMIL time string on `.` and `:`, dropping empty parts.
fn split_smil_time(value: &str) -> Vec<&str> {
    value
        .split(['.', ':'])
        .filter(|part| !part.is_empty())
        .collect()
}

/// Decode the C# `DecodeTimeCode`: `m:ss.cs` or `h:mm:ss.cs`, cs * 10 = ms.
fn decode_smil_time(parts: &[&str]) -> Option<TimeCode> {
    let (hours, minutes, seconds, centis): (i64, i64, i64, i64) = if parts.len() == 3 {
        (
            0i64,
            parts[0].parse().ok()?,
            parts[1].parse().ok()?,
            parts[2].parse().ok()?,
        )
    } else if parts.len() == 4 {
        (
            parts[0].parse().ok()?,
            parts[1].parse().ok()?,
            parts[2].parse().ok()?,
            parts[3].parse().ok()?,
        )
    } else {
        return None;
    };
    Some(TimeCode::new(
        hours as f64 * 3_600_000.0
            + minutes as f64 * 60_000.0
            + seconds as f64 * 1000.0
            + centis as f64 * 10.0,
    ))
}

/// Take the time characters C# reads: the first eleven characters of the
/// attribute value, keeping only `0-9`, `:` and `.`.
fn smil_time_chars(text: &str) -> String {
    text.chars()
        .take(11)
        .filter(|c| "0123456789:.".contains(*c))
        .collect()
}

/// `SMIL Timesheet` — the SmilTimesheetData class (`.html`).
///
/// Cues are `<p data-begin="..." data-end="...">text</p>` blocks. Missing end
/// times are filled (next cue's start, or the optimal display time), and
/// over-long cues are shortened; the port uses the C# default settings for
/// those two values. The C# writer separates paragraphs with `\r\n`; the port
/// writes `\n`.
#[derive(Debug)]
pub struct SmilTimesheetData;

impl SubtitleFormat for SmilTimesheetData {
    fn extension(&self) -> &str {
        "html"
    }

    fn name(&self) -> &str {
        "SMIL Timesheet"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !all_text(lines).contains(" data-begin") {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        if self
            .load_subtitle(&mut subtitle, lines, _file_name)
            .is_err()
        {
            return false;
        }
        !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let all = all_text(lines);
        if !all.contains(" data-begin") {
            return Ok(());
        }
        let lowercased = all.to_lowercase();
        let mut paragraphs = Vec::new();
        let mut search = 0;
        while let Some(offset) = lowercased[search..].find("<p ") {
            let start = search + offset;
            let Some(rel) = lowercased[start + 2..].find("</p>") else {
                break;
            };
            let end = start + 2 + rel;
            let block = &all[start + 2..end];
            if let (Some(index_of_begin), Some(index_of_attributes_end)) =
                (block.find(" data-begin="), block.find('>'))
                && index_of_attributes_end > index_of_begin
            {
                let mut text = block[index_of_attributes_end + 1..].trim().to_string();
                for variant in ["<br>", "<br/>", "<br />"] {
                    text = text.replace(variant, NEWLINE);
                }
                text = text.replace('\t', " ");
                while text.contains("  ") {
                    text = text.replace("  ", " ");
                }
                let new_line_space = format!("{NEWLINE} ");
                while text.contains(&new_line_space) {
                    text = text.replace(&new_line_space, NEWLINE);
                }
                let new_line_new_line = format!("{NEWLINE}{NEWLINE}");
                while text.contains(&new_line_new_line) {
                    text = text.replace(&new_line_new_line, NEWLINE);
                }
                let begin = smil_time_chars(&block[index_of_begin + " data-begin=".len()..]);
                let mut end_raw = String::new();
                if let Some(index_of_end) = block.find(" data-end=") {
                    end_raw = smil_time_chars(&block[index_of_end + " data-end=".len()..]);
                }
                let begin_parts = split_smil_time(&begin);
                if (begin_parts.len() == 3 || begin_parts.len() == 4)
                    && let Some(start) = decode_smil_time(&begin_parts)
                {
                    let mut end = TimeCode::new(0.0);
                    if !end_raw.is_empty() {
                        let end_parts = split_smil_time(&end_raw);
                        if let Some(decoded) = decode_smil_time(&end_parts) {
                            end = decoded;
                        }
                    }
                    paragraphs.push(Paragraph::new(0, text, start, end));
                }
            }
            search = end + "</p>".len();
        }
        // C# fill pass: only missing end times are filled, and over-long cues
        // are shortened to the optimal display time.
        let count = paragraphs.len();
        let mut filled = Vec::with_capacity(count);
        for index in 0..count {
            let paragraph = &paragraphs[index];
            let mut end = paragraph.end_time.total_milliseconds();
            let next = paragraphs.get(index + 1);
            if end < 50.0 {
                end = match next {
                    Some(next) => next.start_time.total_milliseconds() - 1.0,
                    None => {
                        paragraph.start_time.total_milliseconds()
                            + optimal_display_milliseconds(
                                &paragraph.text,
                                SMIL_CHARACTERS_PER_SECOND,
                            )
                    }
                };
            }
            if end - paragraph.start_time.total_milliseconds() > SMIL_MAXIMUM_DISPLAY_MILLISECONDS {
                end = paragraph.start_time.total_milliseconds()
                    + optimal_display_milliseconds(&paragraph.text, SMIL_CHARACTERS_PER_SECOND);
            }
            filled.push(Paragraph::new(
                paragraph.number,
                decode_html_entities(&paragraph.text),
                paragraph.start_time,
                TimeCode::new(end),
            ));
        }
        subtitle.paragraphs = filled;
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::from(
            "<!DOCTYPE html>\n<html>\n<head>\n\t<meta charset=\"utf-8\">\n\t<title>SMIL Timesheet</title>\n</head>\n<body>\n\t<div id=\"media\" data-timecontainer=\"excl\" data-timeaction=\"display\">\n\t\t<video data-syncmaster=\"true\" data-timeaction=\"none\" controls=\"true\" preload=\"auto\">\n",
        );
        for (extension, kind) in [
            ("webm", "video/webm"),
            ("ogv", "video/ogg"),
            ("mp4", "video/mp4"),
        ] {
            out.push_str(&format!(
                "\t\t\t<source type=\"{kind}\" src=\"{title}.{extension}\"/>\n"
            ));
        }
        out.push_str(
            "\t\t\tYour browser does not support the HTML5 &lt;video&gt; tag\n\t\t</video>\n",
        );
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let next = subtitle.paragraphs.get(index + 1);
            let open_ended = next.is_some_and(|next| {
                (next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds())
                    .abs()
                    < 100.0
            });
            if open_ended {
                out.push_str(&format!(
                    "\t\t<p data-begin=\"{}\">\n{}\n</p>\n",
                    encode_smil_time(&paragraph.start_time),
                    paragraph.text
                ));
            } else {
                out.push_str(&format!(
                    "\t\t<p data-begin=\"{}\" data-end=\"{}\">\n{}\n</p>\n",
                    encode_smil_time(&paragraph.start_time),
                    encode_smil_time(&paragraph.end_time),
                    paragraph.text
                ));
            }
        }
        out.push_str("\t</div>\n</body>\n</html>");
        Ok(out.trim().to_string())
    }
}

// ========================================================================
// Timed Text draft 2006-04 CDATA / Ooyala — C# `TimedText200604CData` and
// `TimedText200604Ooyala`
// ========================================================================

/// Load a 2006-04 draft document through the shared implementation. A
/// document carrying CDATA sections is unwrapped first: the Rust base loader
/// scans for `<` and swallows `<![CDATA[...]]>` content, while C# `InnerText`
/// returns the section's raw text.
fn load_draft_200604(
    subtitle: &mut Subtitle,
    lines: &[String],
    file_name: &str,
) -> Result<(), FormatError> {
    let all = all_text(lines);
    if all.contains("<![CDATA[") {
        let stripped = strip_all_cdata(&all);
        let stripped_lines: Vec<String> = stripped.lines().map(str::to_string).collect();
        return crate::formats::TimedText200604.load_subtitle(subtitle, &stripped_lines, file_name);
    }
    crate::formats::TimedText200604.load_subtitle(subtitle, lines, file_name)
}

/// Format total milliseconds as `hh:mm:ss.mmm` (the C# draft writers).
fn format_draft_time(total: f64) -> String {
    let (hours, minutes, seconds, millis) = time_parts(&TimeCode::new(total));
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// `Timed Text draft 2006-04 CDATA` — the TimedText200604CData class (`.xml`).
///
/// C# subclasses [`crate::formats::TimedText200604`] with `UseCDataForParagraphText = true`;
/// the port delegates detection and loading to the same implementation and
/// writes paragraph text as a CDATA section. The Rust base detector accepts
/// CDATA documents already, which matches this variant's C# behaviour.
#[derive(Debug)]
pub struct TimedText200604CData;

impl SubtitleFormat for TimedText200604CData {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Timed Text draft 2006-04 CDATA"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        crate::formats::TimedText200604.is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        load_draft_200604(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
            "<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\" xmlns:tts=\"http://www.w3.org/2006/04/ttaf1#styling\">\n",
            "  <head>\n    <styling>\n",
            "      <style id=\"defaultSpeaker\" tts:fontSize=\"12px\" tts:fontFamily=\"SansSerif\" tts:fontWeight=\"normal\" tts:fontStyle=\"normal\" tts:textDecoration=\"none\" tts:color=\"white\" tts:backgroundColor=\"black\" tts:textAlign=\"center\"/>\n",
            "    </styling>\n  </head>\n",
            "  <body id=\"thebody\" style=\"defaultCaption\">\n    <div>\n",
        ));
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = if paragraph.text.contains("]]>") {
                // C# creates the CDATA section unconditionally, which produces
                // invalid XML; the port escapes instead.
                escape_xml_text(&paragraph.text)
            } else {
                format!("<![CDATA[{}]]>", paragraph.text)
            };
            out.push_str(&format!(
                "      <p begin=\"{}\" id=\"p{index}\" end=\"{}\">{}</p>\n",
                format_draft_time(paragraph.start_time.total_milliseconds()),
                format_draft_time(paragraph.end_time.total_milliseconds()),
                text
            ));
        }
        out.push_str("    </div>\n  </body>\n</tt>");
        Ok(out)
    }
}

/// `Timed Text draft 2006-04 Ooyala` — the TimedText200604Ooyala class
/// (`.dfxp`).
///
/// Detection and loading delegate to [`crate::formats::TimedText200604`]; the writer uses the
/// Ooyala skeleton with a `ttm:metadata` title. C# auto-detects the language
/// for `div xml:lang`; the port writes "und" (undetermined).
#[derive(Debug)]
pub struct TimedText200604Ooyala;

impl SubtitleFormat for TimedText200604Ooyala {
    fn extension(&self) -> &str {
        "dfxp"
    }

    fn name(&self) -> &str {
        "Timed Text draft 2006-04 Ooyala"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        crate::formats::TimedText200604.is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        load_draft_200604(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n",
            "<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\" xmlns:tts=\"http://www.w3.org/2006/04/ttaf1#styling\" xmlns:ttm=\"https://www.w3.org/2006/04/ttaf1#metadata\">\n",
            "<head>\n",
            "   <styling>\n",
            "      <style xml:id=\"basic\" tts:textAlign=\"center\" />\n",
            "      <style xml:id=\"italic\" tts:fontStyle=\"italic\" />\n",
            "   </styling>\n",
            "   </head>\n",
            "   <ttm:metadata>\n",
            "      <ttm:title>",
        ));
        out.push_str(&escape_xml_text(&title));
        out.push_str(
            "</ttm:title>\n   </ttm:metadata>\n   <body id=\"thebody\" style=\"basic\">\n       <div xml:lang=\"und\">",
        );
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let body = split_lines(&strip_html_tags(&paragraph.text))
                .iter()
                .map(|line| escape_xml_text(line))
                .collect::<Vec<String>>()
                .join("<br/>");
            out.push_str(&format!(
                "\n       <p begin=\"{}\" id=\"p{index}\" end=\"{}\">{}</p>",
                format_draft_time(paragraph.start_time.total_milliseconds()),
                format_draft_time(paragraph.end_time.total_milliseconds()),
                body
            ));
        }
        out.push_str("\n    </div>\n   </body>\n</tt>");
        Ok(out)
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
        TimeXml
            .load_subtitle(&mut subtitle, &lines(text), "a.xml")
            .unwrap();
        subtitle
    }

    const TIME_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<Subtitle>\n\
  <Paragraph>\n\
    <Number>1</Number>\n\
    <StartMilliseconds>0</StartMilliseconds>\n\
    <EndMilliseconds>4000</EndMilliseconds>\n\
    <Text>Hello</Text>\n\
  </Paragraph>\n\
</Subtitle>";

    const TIME_XML2: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<Subtitles>\n\
  <Subtitle>\n\
    <Number>1</Number>\n\
    <Start>00:00:01,000</Start>\n\
    <End>00:00:02,000</End>\n\
    <Duration>00:00:01,000</Duration>\n\
    <Text>Hello</Text>\n\
  </Subtitle>\n\
</Subtitles>";

    const UT_SUBTITLE_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<uts>\n\
<ut secOut=\"2.5\" secIn=\"1.0\"><![CDATA[Pozdrav<br>u drugi dio]]></ut>\n\
</uts>";

    const FILM_EDIT_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<filmeditxml>\n\
<subtitle>\n\
  <num>0</num>\n\
  <dur>05:00</dur>\n\
  <text>Line one\\NLine two</text>\n\
  <in>00:00:01:00</in>\n\
  <out>00:00:03:00</out>\n\
  <align>C</align>\n\
  <posx>0</posx>\n\
  <posy>308</posy>\n\
  <memo></memo>\n\
</subtitle>\n\
</filmeditxml>";

    const TIMED_IMAGES_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<TimedImages targetWidth=\"720\" targetHeight=\"576\" aspectRatio=\"16:9\">\n\
<I s=\"0.600\" e=\"3.720\" x=\"268\" y=\"458\" i=\"AYZ-1.png\" />\n\
</TimedImages>";

    fn combined_document() -> String {
        let part = |begin: &str, end: &str, text: &str| {
            format!(
                "{}\n<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\">\n\
                 <body><div><p begin=\"{begin}\" end=\"{end}\">{text}</p></div></body>\n</tt>",
                COMBINED_DECLARATION
            )
        };
        format!(
            "{}\n{}\n{}",
            part("00:00:01.000", "00:00:02.000", "Hello"),
            part("00:00:02.100", "00:00:03.000", "Hello"),
            part("00:00:05.000", "00:00:06.000", "World"),
        )
    }

    #[test]
    fn combined_xml_detects_loads_and_merges() {
        let source = lines(&combined_document());
        assert!(CombinedXml.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        CombinedXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        // The two "Hello" cues are 100 ms apart, so they merge into one.
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(subtitle.paragraphs[1].text, "World");
        assert!(CombinedXml.to_text(&subtitle, String::new()).is_err());
        assert!(!CombinedXml.is_mine(&lines("<tt>nothing</tt>"), "a.xml"));
    }

    const FLASH_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<tt>\n\
    <div>\n\
      <p begin=\"00:00:00.700\" end=\"00:00:05.000\"><![CDATA[<sub>This is skinnable<br/>via XML</sub>]]></p>\n\
      <p begin=\"00:00:05.200\" end=\"00:00:10.000\"><![CDATA[<sub>Second cue</sub>]]></p>\n\
    </div>\n\
</tt>";

    #[test]
    fn flash_xml_detects_loads_and_round_trips() {
        let source = lines(FLASH_XML);
        assert!(FlashXml.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        FlashXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "This is skinnable\nvia XML");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            700.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            10000.0
        );
        let written = FlashXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<![CDATA[<sub>This is skinnable<br />via XML</sub>]]>"));
        let mut reloaded = Subtitle::empty();
        FlashXml
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "This is skinnable\nvia XML");
        // Negative: a <tt> without <sub> is not Flash Xml.
        assert!(!FlashXml.is_mine(&lines("<tt><div><p begin=\"0s\">x</p></div></tt>"), "a.xml"));
    }

    #[test]
    fn flash_xml_parses_seconds_and_defaults() {
        let source = lines(
            "<tt><div><p begin=\"1.5s\"><![CDATA[<sub>a</sub>]]></p><p begin=\"00:00:02.000\"><![CDATA[<sub>b</sub>]]></p></div></tt>",
        );
        let mut subtitle = Subtitle::empty();
        FlashXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        // No end and no dur: C# adds 3000 ms.
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4500.0);
        // The next begin overrides the carried start seconds.
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            2000.0
        );
    }

    const ISS_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n\
<ISS>\n\
   <TrackList>\n\
       <Track>\n\
           <FcpProperty Use2997DropFrame=\"0\"/>\n\
           <StItemList>\n\
               <StItem Memo=\"\" TC=\"1000\" Row=\"1\"><StTextList><StText StyleName=\"x\" Mark=\"0\">Hello</StText><StText StyleName=\"x\" Mark=\"0\"/><StText StyleName=\"x\" Mark=\"0\">00:00:02:00</StText></StTextList></StItem>\n\
               <StItem Memo=\"\" TC=\"5000\" Row=\"2\"><StTextList><StText StyleName=\"x\" Mark=\"0\">World</StText><StText StyleName=\"x\" Mark=\"0\"/><StText StyleName=\"x\" Mark=\"0\">00:00:06,000</StText></StTextList></StItem>\n\
           </StItemList>\n\
       </Track>\n\
   </TrackList>\n\
</ISS>";

    #[test]
    fn iss_xml_detects_loads_and_round_trips() {
        let source = lines(ISS_XML);
        assert!(IssXml.is_mine(&source, "a.ats"));
        let mut subtitle = Subtitle::empty();
        IssXml
            .load_subtitle(&mut subtitle, &source, "a.ats")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        // The frame clock in StText[2] (00:00:02:00 = 2 s + 0 frames)
        // overrides the TC attribute (1000 ms).
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            2000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 5000.0);
        assert_eq!(subtitle.paragraphs[1].text, "World");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5000.0
        );
        let written = IssXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<StItem Memo=\"\" TC=\""));
        let mut reloaded = Subtitle::empty();
        IssXml
            .load_subtitle(&mut reloaded, &lines(&written), "a.ats")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        assert_eq!(reloaded.paragraphs[1].text, "World");
        // Negative: no <StTextList>.
        assert!(!IssXml.is_mine(&lines("<ISS></ISS>"), "a.ats"));
    }

    const NINSIGHT_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE FILE>\n\
<FILE xmlns=\"http://www.ninsight.com/Subtitle\">\n\
<TRACKS><TEXT_TRACK Name=\"Subtitle\"><TEXT_VERSION Lang=\"FRE\"><TEXT_HEAD><DATE>2018-05-11</DATE></TEXT_HEAD>\n\
<TEXT_CLIP TIMECODEIN=\"23976\" TIMECODEOUT=\"47952\"><IMG/><LIGNES><LIGNE><SECTIONS><SECTION_TEXT><TEXT>Viens à table.</TEXT></SECTION_TEXT></SECTIONS></LIGNE></LIGNES></TEXT_CLIP>\n\
</TEXT_VERSION></TEXT_TRACK></TRACKS></FILE>";

    #[test]
    fn ninsight_xml_detects_loads_and_round_trips() {
        let source = lines(NINSIGHT_XML);
        assert!(NinsightXml.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        NinsightXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Viens à table.");
        // C# `FramesToMilliseconds` maps 23.976 to the exact NTSC rate
        // 24000/1001, so 23976 frames is 23976 * 10000 * 1001 / 24000 ms.
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            999_999.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            1_999_998.0
        );
        let written = NinsightXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("TIMECODEIN=\"23976\""));
        let mut reloaded = Subtitle::empty();
        NinsightXml
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Viens à table.");
        // Negative: no <TEXT_TRACK>.
        assert!(!NinsightXml.is_mine(&lines("<FILE></FILE>"), "a.xml"));
    }

    const SMIL_TIMESHEET: &str = "<!DOCTYPE html>\n\
<html>\n\
<body>\n\
\t<div id=\"media\">\n\
\t\t<p data-begin=\"0:01.00\">Hello</p>\n\
\t\t<p data-begin=\"1:30:02.50\" data-end=\"1:30:05.00\">World</p>\n\
\t</div>\n\
</body>\n\
</html>";

    #[test]
    fn smil_timesheet_detects_loads_and_fills_end_times() {
        let source = lines(SMIL_TIMESHEET);
        assert!(SmilTimesheetData.is_mine(&source, "a.html"));
        let mut subtitle = Subtitle::empty();
        SmilTimesheetData
            .load_subtitle(&mut subtitle, &source, "a.html")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        // The missing end time is the optimal display time (1000 ms floor).
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(subtitle.paragraphs[1].text, "World");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            5_402_500.0
        );
        assert_eq!(
            subtitle.paragraphs[1].end_time.total_milliseconds(),
            5_405_000.0
        );
        let written = SmilTimesheetData
            .to_text(&subtitle, "my movie".to_string())
            .unwrap();
        assert!(written.contains("<p data-begin=\"0:01.00\" data-end=\"0:02.00\">"));
        assert!(written.contains("src=\"my movie.mp4\""));
        let mut reloaded = Subtitle::empty();
        SmilTimesheetData
            .load_subtitle(&mut reloaded, &lines(&written), "a.html")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
        // Negative: no " data-begin".
        assert!(!SmilTimesheetData.is_mine(&lines("<html><p>Hi</p></html>"), "a.html"));
    }

    const TTAFL1_CDATA: &str = "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n\
<tt xmlns=\"http://www.w3.org/2006/04/ttaf1\" xmlns:tts=\"http://www.w3.org/2006/04/ttaf1#styling\">\n\
   <head><styling><style id=\"defaultSpeaker\"/></styling></head>\n\
   <body id=\"thebody\">\n\
       <div>\n\
           <p begin=\"00:00:01.000\" id=\"p0\" end=\"00:00:04.000\"><![CDATA[Hello]]></p>\n\
       </div>\n\
   </body>\n\
</tt>";

    #[test]
    fn timed_text_200604_cdata_delegates_and_writes_cdata() {
        let source = lines(TTAFL1_CDATA);
        assert!(TimedText200604CData.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        TimedText200604CData
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let written = TimedText200604CData
            .to_text(&subtitle, String::new())
            .unwrap();
        assert!(written.contains("<![CDATA[Hello]]>"));
        let mut reloaded = Subtitle::empty();
        TimedText200604CData
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn timed_text_200604_ooyala_delegates_and_writes_metadata() {
        let source = lines(TTAFL1_CDATA);
        assert!(TimedText200604Ooyala.is_mine(&source, "a.dfxp"));
        let mut subtitle = Subtitle::empty();
        TimedText200604Ooyala
            .load_subtitle(&mut subtitle, &source, "a.dfxp")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let written = TimedText200604Ooyala
            .to_text(&subtitle, "Tom & Jerry".to_string())
            .unwrap();
        assert!(written.contains("<ttm:title>Tom &amp; Jerry</ttm:title>"));
        assert!(written.contains("xml:lang=\"und\""));
        let mut reloaded = Subtitle::empty();
        TimedText200604Ooyala
            .load_subtitle(&mut reloaded, &lines(&written), "a.dfxp")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn writers_escape_text_like_csharp_innertext() {
        // C# strips HTML tags before assigning InnerText, so only `&`
        // survives to the escaping step; the port mirrors that order.
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Tom & Jerry",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = TimeXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<Text>Tom &amp; Jerry</Text>"));
        let written = TimeXml2.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<Text>Tom &amp; Jerry</Text>"));
        let written = FilmEditXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<text>Tom &amp; Jerry</text>"));
    }

    #[test]
    fn wave13b_formats_never_panic_on_hostile_input() {
        let formats: [&dyn SubtitleFormat; 7] = [
            &CombinedXml,
            &FlashXml,
            &IssXml,
            &NinsightXml,
            &SmilTimesheetData,
            &TimedText200604CData,
            &TimedText200604Ooyala,
        ];
        for input in [
            "",
            "<",
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
            "<p data-begin=",
            "<StItem><StTextList>",
            "<TEXT_CLIP TIMECODEIN=\"x\">",
            "<tt><div><p begin=\"\"></p></div></tt>",
        ] {
            let source = lines(input);
            for format in formats {
                let _ = format.is_mine(&source, "a.xml");
                let mut subtitle = Subtitle::empty();
                let _ = format.load_subtitle(&mut subtitle, &source, "a.xml");
                let _ = format.to_text(&subtitle, String::new());
            }
        }
    }

    #[test]
    fn time_xml_detects_and_loads() {
        let source = lines(TIME_XML);
        assert!(TimeXml.is_mine(&source, "a.xml"));
        let subtitle = load(TIME_XML);
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4000.0);
    }

    #[test]
    fn time_xml_rejects_other_shapes() {
        assert!(!TimeXml.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHello"), "a.xml"));
        assert!(!TimeXml.is_mine(&[], "a.xml"));
    }

    #[test]
    fn time_xml_round_trips() {
        let subtitle = load(TIME_XML);
        let written = TimeXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<Paragraph>"));
        assert!(written.contains("<Text>Hello</Text>"));
        let reloaded = load(&written);
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn time_xml_malformed_input_is_ignored() {
        for input in [
            "",
            "<Paragraph>",
            "<?xml version=\"1.0\"?><Subtitle><Paragraph><Number>1</Number></Paragraph></Subtitle>",
        ] {
            let source = lines(input);
            assert!(!TimeXml.is_mine(&source, "a.xml"));
            let mut subtitle = Subtitle::empty();
            assert!(
                TimeXml
                    .load_subtitle(&mut subtitle, &source, "a.xml")
                    .is_ok()
            );
            assert!(subtitle.paragraphs.is_empty());
        }
    }

    #[test]
    fn time_xml2_detects_and_loads() {
        let source = lines(TIME_XML2);
        assert!(TimeXml2.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        TimeXml2
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
    }

    #[test]
    fn time_xml2_round_trips() {
        let mut subtitle = Subtitle::empty();
        TimeXml2
            .load_subtitle(&mut subtitle, &lines(TIME_XML2), "a.xml")
            .unwrap();
        let written = TimeXml2.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<Start>00:00:01,000</Start>"));
        // The shared `load` helper reads TimeXml; this document is TimeXml2.
        let mut reloaded = Subtitle::empty();
        TimeXml2
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Hello");
    }

    #[test]
    fn ut_subtitle_xml_detects_and_loads() {
        let source = lines(UT_SUBTITLE_XML);
        assert!(UTSubtitleXml.is_mine(&source, "a.html"));
        let mut subtitle = Subtitle::empty();
        UTSubtitleXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Pozdrav\nu drugi dio");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2500.0);
    }

    #[test]
    fn ut_subtitle_xml_round_trips() {
        let mut subtitle = Subtitle::empty();
        UTSubtitleXml
            .load_subtitle(&mut subtitle, &lines(UT_SUBTITLE_XML), "a.xml")
            .unwrap();
        let written = UTSubtitleXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<![CDATA[Pozdrav<br>u drugi dio]]>"));
        let mut reloaded = Subtitle::empty();
        UTSubtitleXml
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Pozdrav\nu drugi dio");
    }

    #[test]
    fn film_edit_xml_detects_and_loads() {
        let source = lines(FILM_EDIT_XML);
        assert!(FilmEditXml.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        FilmEditXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Line one\nLine two");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn film_edit_xml_round_trips() {
        let mut subtitle = Subtitle::empty();
        FilmEditXml
            .load_subtitle(&mut subtitle, &lines(FILM_EDIT_XML), "a.xml")
            .unwrap();
        let written = FilmEditXml.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("<text>Line one\\NLine two</text>"));
        let mut reloaded = Subtitle::empty();
        FilmEditXml
            .load_subtitle(&mut reloaded, &lines(&written), "a.xml")
            .unwrap();
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "Line one\nLine two");
    }

    #[test]
    fn timed_images_xml_detects_and_loads() {
        let source = lines(TIMED_IMAGES_XML);
        assert!(TimedImagesXml.is_mine(&source, "a.xml"));
        let mut subtitle = Subtitle::empty();
        TimedImagesXml
            .load_subtitle(&mut subtitle, &source, "a.xml")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "AYZ-1.png");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            600.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3720.0);
        assert_eq!(subtitle.paragraphs[0].extra, "268,458");
    }

    #[test]
    fn timed_images_xml_is_read_only() {
        let mut subtitle = Subtitle::empty();
        TimedImagesXml
            .load_subtitle(&mut subtitle, &lines(TIMED_IMAGES_XML), "a.xml")
            .unwrap();
        assert!(TimedImagesXml.to_text(&subtitle, String::new()).is_err());
    }

    #[test]
    fn hostile_input_never_panics() {
        for input in [
            "",
            "<",
            "<?xml version=\"1.0\"?><Subtitle>",
            "text without tags",
            "<Paragraph>",
            "<Subtitle><Paragraph><StartMilliseconds>x</StartMilliseconds></Paragraph></Subtitle>",
            "<ut secIn=\"bad\">text</ut>",
        ] {
            let source = lines(input);
            let _ = TimeXml.is_mine(&source, "a.xml");
            let _ = TimeXml2.is_mine(&source, "a.xml");
            let _ = UTSubtitleXml.is_mine(&source, "a.xml");
            let _ = FilmEditXml.is_mine(&source, "a.xml");
            let _ = TimedImagesXml.is_mine(&source, "a.xml");
            let mut subtitle = Subtitle::empty();
            let _ = TimeXml.load_subtitle(&mut subtitle, &source, "a.xml");
            let mut subtitle = Subtitle::empty();
            let _ = TimeXml2.load_subtitle(&mut subtitle, &source, "a.xml");
            let mut subtitle = Subtitle::empty();
            let _ = UTSubtitleXml.load_subtitle(&mut subtitle, &source, "a.xml");
            let mut subtitle = Subtitle::empty();
            let _ = FilmEditXml.load_subtitle(&mut subtitle, &source, "a.xml");
            let mut subtitle = Subtitle::empty();
            let _ = TimedImagesXml.load_subtitle(&mut subtitle, &source, "a.xml");
        }
    }
}
