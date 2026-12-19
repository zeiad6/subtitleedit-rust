//! Ulead subtitle format (`.txt`) reader/writer.
//!
//! C# reference: `UleadSubtitleFormat`. Cues look like:
//! `#3 00;04;26;04 00;04;27;05` followed by one or more text lines. Times are
//! `HH;MM;SS;FF` at 25 fps.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// Ulead subtitle format.
#[derive(Debug)]
pub struct UleadSubtitleFormat;

fn parse_timecode(value: &str) -> Option<TimeCode> {
    // 00;04;26;04
    let parts: Vec<&str> = value.trim().split(';').collect();
    if parts.len() != 4 {
        return None;
    }
    let hour: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    if hour < 0 || !(0..60).contains(&minutes) || !(0..60).contains(&seconds) || frames < 0 {
        return None;
    }
    let mut milliseconds = ((1000.0 / 25.0) * frames as f64).round() as i64;
    if milliseconds > 999 {
        milliseconds = 999;
    }
    let total = (hour * 3_600 + minutes * 60 + seconds) as f64 * 1000.0 + milliseconds as f64;
    Some(TimeCode::new(total))
}

fn format_timecode(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).round() as i64;
    let ms = total % 1000;
    let total_seconds = total / 1000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    let frames = (ms as f64 / (1000.0 / 25.0)).floor() as i64;
    format!("{hours:02};{minutes:02};{seconds:02};{frames:02}")
}

fn parse_time_line(line: &str) -> Option<(TimeCode, TimeCode)> {
    let line = line.trim();
    if !line.starts_with('#') {
        return None;
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    // parts[0] like #3
    if !parts[0].starts_with('#') {
        return None;
    }
    let start = parse_timecode(parts[1])?;
    let end = parse_timecode(parts[2])?;
    Some((start, end))
}

impl SubtitleFormat for UleadSubtitleFormat {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Ulead subtitle format"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut has_header = false;
        for line in lines {
            let trimmed = line.trim();
            if trimmed == "#Ulead subtitle format" {
                has_header = true;
            }
            if parse_time_line(trimmed).is_some() {
                cues += 1;
            }
        }
        cues > 0 && (has_header || cues >= 2)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        let mut current: Option<Paragraph> = None;

        for l2 in lines {
            let line = l2.trim_end_matches('\u{0D00}').trim_end().to_string();
            let trimmed = line.trim();
            if let Some((start, end)) = parse_time_line(trimmed) {
                if let Some(p) = current.take() {
                    subtitle.paragraphs.push(p);
                }
                current = Some(Paragraph::new(0, String::new(), start, end));
            } else if trimmed.is_empty() || trimmed.starts_with('#') {
                // skip
            } else if let Some(p) = current.as_mut() {
                let t = line.trim_end().to_string();
                if p.text.is_empty() {
                    p.text = t;
                } else {
                    p.text.push('\n');
                    p.text.push_str(&t);
                }
            } else {
                if !trimmed.is_empty() {
                    errors += 1;
                }
            }
        }
        if let Some(p) = current.take() {
            subtitle.paragraphs.push(p);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a Ulead subtitle cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let header = "#Ulead subtitle format\n\n#Subtitle stream attribute begin\n#FR:25.00\n#Subtitle stream attribute end\n\n#Subtitle text begin";
        let mut body = String::new();
        body.push_str(header);
        body.push_str(NEWLINE);
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            body.push_str(&format!(
                "#{} {} {}",
                index,
                format_timecode(&p.start_time),
                format_timecode(&p.end_time)
            ));
            body.push_str(NEWLINE);
            let text = strip_simple_tags(&p.text);
            body.push_str(&text);
            body.push_str(NEWLINE);
        }
        body.push_str(&format!(
            "#Subtitle text end\n#Subtitle text attribute begin\n#/R:1,{} /FP:8  /FS:24\n#Subtitle text attribute end",
            subtitle.paragraphs.len()
        ));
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
    fn ulead_round_trips() {
        let source = "#Ulead subtitle format\n\n#Subtitle stream attribute begin\n#FR:25.00\n#Subtitle stream attribute end\n\n#Subtitle text begin\n#0 00;04;26;04 00;04;27;05\nHow much in there? -\nThree...\n#1 00;04;28;00 00;04;29;00\nHello\n#Subtitle text end\n#Subtitle text attribute begin\n#/R:1,2 /FP:8  /FS:24\n#Subtitle text attribute end";
        let mut subtitle = Subtitle::empty();
        UleadSubtitleFormat
            .load_subtitle(&mut subtitle, &lines(source), "a.txt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "How much in there? -\nThree..."
        );
        assert_eq!(subtitle.paragraphs[1].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            266160.0
        );

        let written = UleadSubtitleFormat
            .to_text(&subtitle, String::new())
            .unwrap();
        let mut reread = Subtitle::empty();
        UleadSubtitleFormat
            .load_subtitle(&mut reread, &lines(&written), "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "How much in there? -\nThree...");
    }

    #[test]
    fn ulead_detection() {
        let source = "#Ulead subtitle format\n#0 00;00;01;00 00;00;02;00\nHi";
        assert!(UleadSubtitleFormat.is_mine(&lines(source), "a.txt"));
    }
}
