//! Translation Memory eXchange 1.4 (`.tmx`) reader/writer.
//!
//! C# reference: `Tmx14`. The format stores each subtitle as a `<tu>` with
//! `start`/`end` properties and a `<seg>` text node.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// TMX 1.4 subtitle format.
#[derive(Debug)]
pub struct Tmx14;

fn decode_timecode(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value
        .trim()
        .split([':', '.', ',', ';'])
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let ms: i64 = parts[3].parse().ok()?;
    let total = (hours * 3_600 + minutes * 60 + seconds) as f64 * 1000.0 + ms as f64;
    Some(TimeCode::new(total))
}

fn format_timecode(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).round() as i64;
    let ms = total % 1000;
    let total_seconds = total / 1000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{ms:03}")
}

fn find_prop(xml: &str, prop_type: &str) -> Option<String> {
    // <prop type="start">VALUE</prop>
    let needle = format!("type=\"{prop_type}\"");
    let mut pos = 0usize;
    while let Some(i) = xml[pos..].find("<prop") {
        let i = pos + i;
        let gt = xml[i..].find('>')?;
        let tag = &xml[i..i + gt];
        if tag.contains(&needle) {
            let inner_start = i + gt + 1;
            let end_rel = xml[inner_start..].find("</prop>")?;
            return Some(xml[inner_start..inner_start + end_rel].to_string());
        }
        pos = i + 1;
    }
    None
}

fn extract_seg_text(seg_inner: &str) -> String {
    // Walk-like approximation: convert <br ...> to newlines, strip other tags, decode basic entities.
    let mut out = String::new();
    let mut i = 0usize;
    let bytes = seg_inner.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // tag
            if let Some(gt) = seg_inner[i..].find('>') {
                let tag = seg_inner[i + 1..i + gt].trim().to_ascii_lowercase();
                let tag_name = tag.split_whitespace().next().unwrap_or("");
                if tag_name == "br" || tag_name == "br/" || tag_name.starts_with("br/") {
                    out.push('\n');
                }
                i += gt + 1;
                continue;
            } else {
                break;
            }
        } else if bytes[i] == b'&'
            && let Some(semi) = seg_inner[i..].find(';')
        {
            let ent = &seg_inner[i..i + semi + 1];
            let decoded = match ent {
                "&amp;" => "&",
                "&lt;" => "<",
                "&gt;" => ">",
                "&quot;" => "\"",
                "&apos;" => "'",
                _ => ent,
            };
            out.push_str(decoded);
            i += semi + 1;
            continue;
        }
        let ch = seg_inner[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

impl SubtitleFormat for Tmx14 {
    fn extension(&self) -> &str {
        "tmx"
    }

    fn name(&self) -> &str {
        "Translation Memory xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml = lines.join("\n");
        let lower = xml.to_ascii_lowercase();
        lower.contains("<tmx") && lower.contains("<seg")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = lines.join("\n");
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<tmx") || !lower.contains("<seg") {
            return Err(FormatError::LoadFailed(
                "not a TMX 1.4 subtitle".to_string(),
            ));
        }

        let mut errors = 0usize;
        let mut search_from = 0usize;
        while let Some(tu_rel) = xml[search_from..].to_ascii_lowercase().find("<tu") {
            let tu_start = search_from + tu_rel;
            let lower_rest = xml[tu_start..].to_ascii_lowercase();
            let Some(tu_end_rel) = lower_rest.find("</tu>") else {
                break;
            };
            let tu_end = tu_start + tu_end_rel + 5;
            let tu = &xml[tu_start..tu_end];
            search_from = tu_end;

            let start = find_prop(tu, "start")
                .and_then(|s| decode_timecode(&s))
                .unwrap_or_else(|| TimeCode::new(0.0));
            let end = find_prop(tu, "end")
                .and_then(|s| decode_timecode(&s))
                .unwrap_or_else(|| TimeCode::new(0.0));
            // find seg
            let tu_lower = tu.to_ascii_lowercase();
            if let Some(seg_pos) = tu_lower.find("<seg") {
                let seg_slice = &tu[seg_pos..];
                if let Some(gt) = seg_slice.find('>') {
                    let inner_start = seg_pos + gt + 1;
                    let seg_lower = tu[inner_start..].to_ascii_lowercase();
                    if let Some(end_rel) = seg_lower.find("</seg>") {
                        let inner = &tu[inner_start..inner_start + end_rel];
                        let text = extract_seg_text(inner);
                        subtitle
                            .paragraphs
                            .push(Paragraph::new(0, text, start, end));
                        continue;
                    }
                }
            }
            errors += 1;
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} tu nodes were not readable"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        body.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>");
        body.push_str(NEWLINE);
        body.push_str("<tmx version=\"1.4\">");
        body.push_str(NEWLINE);
        body.push_str("  <header creationtool=\"Subtitle Edit\" creationtoolversion=\"4.0\" datatype=\"html\" segtype=\"sentence\" adminlang=\"en-us\" srclang=\"EN\" o-encoding=\"utf-8\">");
        body.push_str(NEWLINE);
        body.push_str("    <note>This is a subtitle</note>");
        body.push_str(NEWLINE);
        body.push_str("  </header>");
        body.push_str(NEWLINE);
        body.push_str("  <body>");
        body.push_str(NEWLINE);
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let count = i + 1;
            body.push_str(&format!("    <tu tuid=\"{count:04}\" datatype=\"html\">"));
            body.push_str(NEWLINE);
            body.push_str(&format!(
                "  <prop type=\"start\">{}</prop>",
                format_timecode(&p.start_time)
            ));
            body.push_str(NEWLINE);
            body.push_str(&format!(
                "  <prop type=\"end\">{}</prop>",
                format_timecode(&p.end_time)
            ));
            body.push_str(NEWLINE);
            body.push_str("  <tuv xml:lang=\"EN\">");
            body.push_str(NEWLINE);
            let mut text = p.text.clone();
            // C# removes html tags then replaces newlines with <br />
            text = strip_simple_tags(&text);
            let text = xml_escape(&text).replace('\n', "<br />").replace("\r", "");
            body.push_str(&format!("    <seg>{text}</seg>"));
            body.push_str(NEWLINE);
            body.push_str("  </tuv>");
            body.push_str(NEWLINE);
            body.push_str("    </tu>");
            body.push_str(NEWLINE);
        }
        body.push_str("  </body>");
        body.push_str(NEWLINE);
        body.push_str("</tmx>");
        Ok(body)
    }
}

fn strip_simple_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn tmx14_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Line one\nLine two".to_string(),
            TimeCode::new(3000.0),
            TimeCode::new(4000.0),
        ));
        let written = Tmx14.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        Tmx14
            .load_subtitle(&mut reread, &lines(&written), "a.tmx")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(reread.paragraphs[1].text, "Line one\nLine two");
        assert!(Tmx14.is_mine(&lines(&written), "a.tmx"));
    }

    #[test]
    fn tmx14_detects() {
        assert!(Tmx14.is_mine(
            &lines("<tmx version=\"1.4\"><body><tu><tuv><seg>x</seg></tuv></tu></body></tmx>"),
            "a.tmx"
        ));
        assert!(!Tmx14.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nhi"), "a.srt"));
    }
}
