//! Rhozet Harmonic (`.xml`) reader/writers.
//!
//! The C# references are `RhozetHarmonic.cs` and `RhozetHarmonicImage.cs`. Both
//! share the same `<TitlerData>` container with `<Data .../>` records carrying
//! `StartTimecode`/`EndTimecode` as `HH:MM:SS:FF` (the C# `ToHHMMSSFF` form;
//! `:` or `;` is accepted on load). The variants differ in the payload
//! attribute:
//!
//! | C# class | name | payload attribute |
//! |---|---|---|
//! | `RhozetHarmonic` | Rhozet Harmonic | `Title` (plain text, HTML stripped on write) |
//! | `RhozetHarmonicImage` | Rhozet Harmonic Image | `Image` (path, `filepath\` prefix stripped on load) |
//!
//! The text writer emits a leading style `<Data .../>` record (no timecodes, no
//! title) that the C# writer produces; the image writer emits a leading empty
//! `<Data/>`. Neither record is a subtitle on load.
//!
//! # Documented differences
//!
//! - Time is formatted with the C# `ToHHMMSSFF` carry rule at the default
//!   23.976 frame rate, and read with the C# `DecodeTimeCodeFrames` frame
//!   conversion at the same rate, matching the rest of this crate.
//! - Output is built as UTF-8 XML with single-quoted attributes and no
//!   per-line indentation, matching the C# post-processing (single quotes,
//!   `/>`, leading spaces stripped).
//! - The C# loader silently ignores a missing `<TitlerData`/`<Data` marker;
//!   the Rust port reports it as [`FormatError::LoadFailed`] so malformed input
//!   is never mistaken for a successful empty load.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::text::{
    DEFAULT_FRAME_RATE, NEWLINE, frames_to_milliseconds_max_999_at, strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// Rhozet Harmonic text captions (`.xml`).
#[derive(Debug)]
pub struct RhozetHarmonic;

/// Rhozet Harmonic image captions (`.xml`).
#[derive(Debug)]
pub struct RhozetHarmonicImage;

/// Which payload attribute a variant reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Text,
    Image,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Text => "Rhozet Harmonic",
            Self::Image => "Rhozet Harmonic Image",
        }
    }

    fn payload_attribute(self) -> &'static str {
        match self {
            Self::Text => "Title",
            Self::Image => "Image",
        }
    }
}

impl SubtitleFormat for RhozetHarmonic {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        Variant::Text.name()
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine(lines, Variant::Text)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_subtitle(subtitle, lines, Variant::Text)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(subtitle, Variant::Text)
    }
}

impl SubtitleFormat for RhozetHarmonicImage {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        Variant::Image.name()
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        is_mine(lines, Variant::Image)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_subtitle(subtitle, lines, Variant::Image)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(subtitle, Variant::Image)
    }
}

fn is_mine(lines: &[String], variant: Variant) -> bool {
    let joined = lines.join(NEWLINE);
    let lower = joined.to_ascii_lowercase();
    if !lower.contains("<titlerdata") || !lower.contains("<data") {
        return false;
    }
    match variant {
        Variant::Text => has_data_attribute(&joined, "Title") && !is_image_only(&joined),
        Variant::Image => {
            has_data_attribute(&joined, "Image") && !has_data_attribute(&joined, "Title")
        }
    }
}

/// True when a Data element carries the given attribute.
fn has_data_attribute(text: &str, name: &str) -> bool {
    for tag in data_tags(text) {
        if attribute(&tag, name).is_some() {
            return true;
        }
    }
    false
}

/// True when the file carries Image payload data but no Title payload data.
fn is_image_only(text: &str) -> bool {
    has_data_attribute(text, "Image") && !has_data_attribute(text, "Title")
}

fn load_subtitle(
    subtitle: &mut Subtitle,
    lines: &[String],
    variant: Variant,
) -> Result<(), FormatError> {
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    subtitle.footer.clear();

    let joined = lines.join(NEWLINE);
    let lower = joined.to_ascii_lowercase();
    if !lower.contains("<titlerdata") || !lower.contains("<data") {
        return Err(FormatError::LoadFailed(
            "Rhozet Harmonic XML is missing <TitlerData> or <Data>".to_string(),
        ));
    }

    let payload = variant.payload_attribute();
    let mut errors: usize = 0;
    let mut saw_payload = false;

    for tag in data_tags(&joined) {
        let Some(text) = attribute(&tag, payload) else {
            continue;
        };
        saw_payload = true;
        let start = attribute(&tag, "StartTimecode");
        let end = attribute(&tag, "EndTimecode");
        let (Some(start), Some(end)) = (start, end) else {
            errors += 1;
            continue;
        };
        let (Some(start_ms), Some(end_ms)) =
            (decode_timecode_frames(start), decode_timecode_frames(end))
        else {
            errors += 1;
            continue;
        };
        let mut value = decode_xml(text).trim().to_string();
        if variant == Variant::Image {
            if let Some(stripped) = value.strip_prefix("filepath\\") {
                value = stripped.to_string();
            } else if let Some(stripped) = value.strip_prefix("filepath/") {
                value = stripped.to_string();
            }
        }
        subtitle.paragraphs.push(Paragraph::new(
            0,
            value,
            TimeCode::new(start_ms),
            TimeCode::new(end_ms),
        ));
    }

    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }

    if !saw_payload {
        return Err(FormatError::LoadFailed(format!(
            "Rhozet Harmonic XML has no {} data records",
            payload
        )));
    }
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no {} Rhozet Harmonic cue could be parsed ({errors} errors)",
            variant.name()
        )));
    }

    Ok(())
}

fn to_text(subtitle: &Subtitle, variant: Variant) -> Result<String, FormatError> {
    // Match C# post-processing: single-quoted attributes, "/>" closing, no
    // leading spaces per line, and "<?xml version='1.0'?>" header.
    let mut out = String::new();
    out.push_str("<?xml version='1.0'?>");
    out.push_str(NEWLINE);
    out.push_str("<TitlerData>");
    out.push_str(NEWLINE);

    match variant {
        Variant::Text => {
            // C# emits a style/template Data node first.
            out.push_str("<Data CharSize='0.2' PosX='0.5' PosY='0.75' ColorR='245' ColorG='245' ColorB='245' Transparency='0.0' ShadowSize='0.5' BkgEnable='1' BkgExtraWidth='0.02' BkgExtraHeight='0.02'/>");
            out.push_str(NEWLINE);
            for p in &subtitle.paragraphs {
                let start = to_hhmmssff(p.start_time.total_milliseconds());
                let end = to_hhmmssff(p.end_time.total_milliseconds());
                let text = escape_xml_attr(&strip_html_tags(&p.text));
                out.push_str("<Data StartTimecode='");
                out.push_str(&start);
                out.push_str("' EndTimecode='");
                out.push_str(&end);
                out.push_str("' Title='");
                out.push_str(&text);
                out.push_str("'/>");
                out.push_str(NEWLINE);
            }
        }
        Variant::Image => {
            // C# emits an empty Data node before the records.
            out.push_str("<Data/>");
            out.push_str(NEWLINE);
            for p in &subtitle.paragraphs {
                let start = to_hhmmssff(p.start_time.total_milliseconds());
                let end = to_hhmmssff(p.end_time.total_milliseconds());
                let text = escape_xml_attr(&strip_html_tags(&p.text));
                out.push_str("<Data StartTimecode='");
                out.push_str(&start);
                out.push_str("' EndTimecode='");
                out.push_str(&end);
                out.push_str("' Image='");
                out.push_str(&text);
                out.push_str("'/>");
                out.push_str(NEWLINE);
            }
        }
    }

    out.push_str("</TitlerData>");
    out.push_str(NEWLINE);
    Ok(out)
}

/// Iterate `<Data ...>` start/self-closing tags.
fn data_tags(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut tags = Vec::new();
    let mut from = 0usize;
    while let Some(pos) = lower[from..].find("<data") {
        let start = from + pos;
        // Ensure it's a tag name boundary.
        let next = lower.as_bytes().get(start + 5).copied();
        if matches!(next, Some(b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>'))
            && let Some(end) = find_tag_end(text, start)
        {
            tags.push(text[start..=end].to_string());
            from = end + 1;
            continue;
        }
        from = start + 5;
    }
    tags
}

fn decode_timecode_frames(value: &str) -> Option<f64> {
    let parts: Vec<&str> = value
        .trim()
        .split([':', ';'])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let millis = frames_to_milliseconds_max_999_at(frames as f64, DEFAULT_FRAME_RATE);
    let total = hours
        .checked_mul(3_600_000)?
        .checked_add(minutes.checked_mul(60_000)?)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis.round() as i64)?;
    let total = total as f64;
    if (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// The C# `TimeCode.ToHHMMSSFF()` behavior at the default frame rate.
fn to_hhmmssff(total_milliseconds: f64) -> String {
    if !total_milliseconds.is_finite() || total_milliseconds < 0.0 {
        return "00:00:00:00".to_string();
    }
    let total_milliseconds = total_milliseconds.min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
    let total_seconds_floor = (total_milliseconds / 1000.0).floor() as i64;
    let hours = total_seconds_floor / 3600;
    let minutes = (total_seconds_floor % 3600) / 60;
    let seconds = total_seconds_floor % 60;
    let millis = total_milliseconds - (total_seconds_floor as f64) * 1000.0;
    let frame_ms = TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE;
    let frames = (millis / frame_ms).round();
    if frames >= DEFAULT_FRAME_RATE - 0.001 {
        // C# carries into the next second.
        let ts = total_seconds_floor + 1;
        let h = ts / 3600;
        let m = (ts % 3600) / 60;
        let s = ts % 60;
        format!("{h:02}:{m:02}:{s:02}:00")
    } else {
        let frame_count = milliseconds_to_frames_max_frame_rate(millis);
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frame_count:02}")
    }
}

fn milliseconds_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / DEFAULT_FRAME_RATE)).floor() as i64;
    if frames as f64 >= DEFAULT_FRAME_RATE {
        (DEFAULT_FRAME_RATE - 0.01).floor() as i64
    } else {
        frames
    }
}

fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn decode_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        let mut closed = false;
        for c in chars.by_ref() {
            if c == ';' {
                closed = true;
                break;
            }
            entity.push(c);
            if entity.len() > 12 {
                break;
            }
        }
        if !closed {
            out.push('&');
            out.push_str(&entity);
            continue;
        }
        match entity.as_str() {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "apos" => out.push('\''),
            "quot" => out.push('"'),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                if let Ok(n) = u32::from_str_radix(&entity[2..], 16) {
                    if let Some(c) = char::from_u32(n) {
                        out.push(c);
                    } else {
                        out.push('&');
                        out.push_str(&entity);
                        out.push(';');
                    }
                } else {
                    out.push('&');
                    out.push_str(&entity);
                    out.push(';');
                }
            }
            _ if entity.starts_with('#') => {
                if let Ok(n) = entity[1..].parse::<u32>() {
                    if let Some(c) = char::from_u32(n) {
                        out.push(c);
                    } else {
                        out.push('&');
                        out.push_str(&entity);
                        out.push(';');
                    }
                } else {
                    out.push('&');
                    out.push_str(&entity);
                    out.push(';');
                }
            }
            _ => {
                out.push('&');
                out.push_str(&entity);
                out.push(';');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;

    const TEXT_FIXTURE: &str = "\
<?xml version='1.0'?>
<TitlerData>
<Data CharSize='0.2' PosX='0.5' PosY='0.75' ColorR='245' ColorG='245' ColorB='245' Transparency='0.0' ShadowSize='0.5' BkgEnable='1' BkgExtraWidth='0.02' BkgExtraHeight='0.02'/>
<Data StartTimecode='00:00:01:00' EndTimecode='00:00:03:00' Title='Hello world'/>
<Data StartTimecode='00:00:04:00' EndTimecode='00:00:06:00' Title='Second line'/>
</TitlerData>
";

    const IMAGE_FIXTURE: &str = "\
<?xml version='1.0'?>
<TitlerData>
<Data/>
<Data StartTimecode='00:00:55:02' EndTimecode='00:00:56:19' Image='filepath\\shHD_jpn0001.png'/>
</TitlerData>
";

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    #[test]
    fn text_is_mine_positive() {
        let format = RhozetHarmonic;
        assert!(format.is_mine(&lines(TEXT_FIXTURE), "sub.xml"));
    }

    #[test]
    fn image_is_mine_positive() {
        let format = RhozetHarmonicImage;
        assert!(format.is_mine(&lines(IMAGE_FIXTURE), "sub.xml"));
    }

    #[test]
    fn text_rejects_image_variant() {
        let format = RhozetHarmonic;
        assert!(!format.is_mine(&lines(IMAGE_FIXTURE), "sub.xml"));
    }

    #[test]
    fn image_rejects_text_variant() {
        let format = RhozetHarmonicImage;
        assert!(!format.is_mine(&lines(TEXT_FIXTURE), "sub.xml"));
    }

    #[test]
    fn rejects_unrelated_xml() {
        let format = RhozetHarmonic;
        let other = "<?xml version='1.0'?><root><item>hello</item></root>";
        assert!(!format.is_mine(&lines(other), "sub.xml"));
        let format2 = RhozetHarmonicImage;
        assert!(!format2.is_mine(&lines(other), "sub.xml"));
    }

    #[test]
    fn load_text_fixture() {
        let format = RhozetHarmonic;
        let mut sub = Subtitle::empty();
        format
            .load_subtitle(&mut sub, &lines(TEXT_FIXTURE), "sub.xml")
            .expect("load");
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert_eq!(sub.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(sub.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(sub.paragraphs[1].text, "Second line");
        assert_eq!(sub.paragraphs[1].start_time.total_milliseconds(), 4000.0);
        assert_eq!(sub.paragraphs[1].end_time.total_milliseconds(), 6000.0);
    }

    #[test]
    fn load_image_fixture_strips_filepath_prefix() {
        let format = RhozetHarmonicImage;
        let mut sub = Subtitle::empty();
        format
            .load_subtitle(&mut sub, &lines(IMAGE_FIXTURE), "sub.xml")
            .expect("load");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "shHD_jpn0001.png");
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds(),
            55083.0_f64.max(0.0)
        ); // 55s + 2 frames @23.976
        // 00:00:55:02 => 55000 + frames_to_ms(2)
        let expected_start =
            55_000.0 + crate::text::frames_to_milliseconds_max_999_at(2.0, 23.976).round();
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds(),
            expected_start
        );
    }

    #[test]
    fn load_accepts_semicolon_timecode() {
        let format = RhozetHarmonic;
        let xml = "<?xml version='1.0'?>\n<TitlerData>\n<Data StartTimecode='00:00:02;21' EndTimecode='00:00:05;21' Title='Hi'/>\n</TitlerData>\n";
        let mut sub = Subtitle::empty();
        format
            .load_subtitle(&mut sub, &lines(xml), "a.xml")
            .expect("load");
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hi");
    }

    #[test]
    fn write_then_load_round_trip_text() {
        let format = RhozetHarmonic;
        let mut sub = Subtitle::empty();
        sub.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        sub.paragraphs.push(Paragraph::new(
            2,
            "World".to_string(),
            TimeCode::new(3000.0),
            TimeCode::new(4500.0),
        ));
        let text = format.to_text(&sub, "t".to_string()).expect("write");
        assert!(text.contains("<?xml version='1.0'?>"));
        assert!(text.contains("<TitlerData>"));
        assert!(text.contains("Title='Hello'"));
        let mut loaded = Subtitle::empty();
        format
            .load_subtitle(&mut loaded, &lines(&text), "a.xml")
            .expect("reload");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello");
        assert_eq!(loaded.paragraphs[1].text, "World");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn write_then_load_round_trip_image() {
        let format = RhozetHarmonicImage;
        let mut sub = Subtitle::empty();
        sub.paragraphs.push(Paragraph::new(
            1,
            "img0001.png".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let text = format.to_text(&sub, "t".to_string()).expect("write");
        assert!(text.contains("Image='img0001.png'"));
        let mut loaded = Subtitle::empty();
        format
            .load_subtitle(&mut loaded, &lines(&text), "a.xml")
            .expect("reload");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "img0001.png");
    }

    #[test]
    fn empty_subtitle_writes_valid_and_loads_empty_fails_gracefully() {
        let format = RhozetHarmonic;
        let sub = Subtitle::empty();
        let text = format.to_text(&sub, "t".to_string()).expect("write");
        assert!(text.contains("<TitlerData>"));
        // C#-style empty: has template node but no Title records; loading yields no payload -> Err
        let mut loaded = Subtitle::empty();
        let res = format.load_subtitle(&mut loaded, &lines(&text), "a.xml");
        assert!(res.is_err());
    }

    #[test]
    fn empty_image_subtitle_writes_valid_structure() {
        let format = RhozetHarmonicImage;
        let sub = Subtitle::empty();
        let text = format.to_text(&sub, "t".to_string()).expect("write");
        assert!(text.contains("<Data/>"));
        assert!(text.contains("</TitlerData>"));
    }

    #[test]
    fn malformed_xml_no_panic() {
        let format = RhozetHarmonic;
        let mut sub = Subtitle::empty();
        let bad = "<?xml version='1.0'?><TitlerData><Data StartTimecode='00:00:01:00' EndTimecode='00:00:02:00' Title='oops'";
        let res = format.load_subtitle(&mut sub, &lines(bad), "a.xml");
        // missing closing tags / truncated but has markers; should not panic. may err or load partial.
        // It has Title and times so it may actually parse the tag; either Ok or Err is fine, no panic.
        let _ = res;
    }

    #[test]
    fn malformed_missing_markers_returns_err() {
        let format = RhozetHarmonic;
        let mut sub = Subtitle::empty();
        let res = format.load_subtitle(&mut sub, &lines("<html><body>nope</body></html>"), "a.xml");
        assert!(res.is_err());
    }
}
