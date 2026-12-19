//! Transcriber XML (`.trs`) reader/writer.
//!
//! C# reference: `TranscriberXml`. Cues are `<Turn startTime="..." endTime="...">`
//! elements (seconds, dot decimal). The writer emits a simple document with one
//! Section/Turn per paragraph.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// Transcriber XML subtitle format.
#[derive(Debug)]
pub struct TranscriberXml;

fn parse_seconds(value: &str) -> Option<f64> {
    value.trim().replace(',', ".").parse::<f64>().ok()
}

fn format_seconds(time: &TimeCode) -> String {
    format!("{:.3}", time.total_milliseconds() / 1000.0)
}

fn get_attr(tag: &str, name: &str) -> Option<String> {
    // looks for name="value" or name='value'
    let needle1 = format!("{name}=\"");
    let needle2 = format!("{name}='");
    if let Some(pos) = tag.find(&needle1) {
        let rest = &tag[pos + needle1.len()..];
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(pos) = tag.find(&needle2) {
        let rest = &tag[pos + needle2.len()..];
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn strip_xml_tags(text: &str) -> String {
    // keep text nodes, convert <br/> to newline
    let mut out = String::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(gt) = text[i..].find('>') {
                let tag = text[i + 1..i + gt].trim().to_ascii_lowercase();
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
            && let Some(semi) = text[i..].find(';')
        {
            let ent = &text[i..i + semi + 1];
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
        let ch = text[i..].chars().next().unwrap();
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

impl SubtitleFormat for TranscriberXml {
    fn extension(&self) -> &str {
        "trs"
    }

    fn name(&self) -> &str {
        "Transcriber Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml = lines.join("\n");
        let lower = xml.to_ascii_lowercase();
        lower.contains("<trans") && lower.contains("<turn")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut xml = lines.join("\n");
        // Remove DOCTYPE like C#
        if let Some(start) = xml.find("<!DOCTYPE")
            && let Some(end_rel) = xml[start..].find('>')
        {
            xml.replace_range(start..start + end_rel + 1, "");
        }
        let lower = xml.to_ascii_lowercase();
        if !lower.contains("<trans") || !lower.contains("<turn") {
            return Err(FormatError::LoadFailed(
                "not a Transcriber XML file".to_string(),
            ));
        }

        let mut errors = 0usize;
        let mut search = 0usize;
        while let Some(turn_rel) = xml[search..].to_ascii_lowercase().find("<turn") {
            let turn_start = search + turn_rel;
            let Some(gt_rel) = xml[turn_start..].find('>') else {
                break;
            };
            let tag = &xml[turn_start..turn_start + gt_rel + 1];
            let inner_start = turn_start + gt_rel + 1;
            let lower_rest = xml[inner_start..].to_ascii_lowercase();
            let Some(end_rel) = lower_rest.find("</turn>") else {
                break;
            };
            let inner = &xml[inner_start..inner_start + end_rel];
            search = inner_start + end_rel + "</turn>".len();

            let start_attr = get_attr(tag, "startTime");
            let end_attr = get_attr(tag, "endTime");
            if let (Some(s), Some(e)) = (start_attr, end_attr)
                && let (Some(start_s), Some(end_s)) = (parse_seconds(&s), parse_seconds(&e))
            {
                let text = strip_xml_tags(inner).trim().to_string();
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(start_s * 1000.0),
                    TimeCode::new(end_s * 1000.0),
                ));
                continue;
            }
            errors += 1;
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} Turn nodes were not readable"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        body.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        body.push_str(NEWLINE);
        body.push_str("<!DOCTYPE Trans SYSTEM \"trans-14.dtd\">");
        body.push_str(NEWLINE);
        body.push_str("<Trans version=\"1\" version_date=\"981211\">");
        body.push_str(NEWLINE);
        body.push_str("   <Episode>");
        body.push_str(NEWLINE);
        for p in &subtitle.paragraphs {
            let start = format_seconds(&p.start_time);
            let end = format_seconds(&p.end_time);
            body.push_str("      <Section type=\"filler\" endTime=\"");
            body.push_str(&end);
            body.push_str("\" startTime=\"");
            body.push_str(&start);
            body.push_str("\">");
            body.push_str(NEWLINE);
            body.push_str("         <Turn endTime=\"");
            body.push_str(&end);
            body.push_str("\" startTime=\"");
            body.push_str(&start);
            body.push_str("\">");
            let text = xml_escape(&p.text).replace('\n', "<br />");
            body.push_str(&text);
            body.push_str("</Turn>");
            body.push_str(NEWLINE);
            body.push_str("      </Section>");
            body.push_str(NEWLINE);
        }
        body.push_str("   </Episode>");
        body.push_str(NEWLINE);
        body.push_str("</Trans>");
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn transcriber_xml_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(9609.0),
            TimeCode::new(10790.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "World".to_string(),
            TimeCode::new(11000.0),
            TimeCode::new(12500.0),
        ));
        let written = TranscriberXml.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        TranscriberXml
            .load_subtitle(&mut reread, &lines(&written), "a.trs")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello");
        assert!((reread.paragraphs[0].start_time.total_milliseconds() - 9609.0).abs() < 1.0);
        assert!(TranscriberXml.is_mine(&lines(&written), "a.trs"));
    }

    #[test]
    fn transcriber_xml_rejects_plain_text() {
        assert!(!TranscriberXml.is_mine(&lines("hello"), "a.txt"));
    }
}
