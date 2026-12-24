//! Unknown 100 (`.vid`) reader/writer.
//!
//! C# reference: `UnknownSubtitle100`. Each cue is a `#` line containing an
//! 8-digit start millisecond field followed by a 6-digit duration field, then
//! one or more `DG @015 A ` text lines.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// Unknown 100 (`.vid`).
#[derive(Debug)]
pub struct UnknownSubtitle100;

fn parse_time_line(line: &str) -> Option<(i64, i64)> {
    let s = line.trim().strip_prefix('#')?;
    if s.len() != 14 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let start: i64 = s.get(0..8)?.parse().ok()?;
    let duration: i64 = s.get(8..14)?.parse().ok()?;
    Some((start, duration))
}

impl SubtitleFormat for UnknownSubtitle100 {
    fn extension(&self) -> &str {
        "vid"
    }

    fn name(&self) -> &str {
        "Unknown 100"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut has_text = false;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if parse_time_line(trimmed).is_some() {
                cues += 1;
            } else if trimmed.starts_with("DG @015 A") {
                has_text = true;
            }
        }
        cues > 0 && has_text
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

        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if let Some((start_ms, duration_ms)) = parse_time_line(s) {
                if let Some(p) = current.take() {
                    subtitle.paragraphs.push(p);
                }
                let end_ms = start_ms.saturating_add(duration_ms);
                current = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(start_ms as f64),
                    TimeCode::new(end_ms as f64),
                ));
            } else if let Some(text) = s.strip_prefix("DG @015 A") {
                if let Some(p) = current.as_mut() {
                    let text = text.trim();
                    if p.text.is_empty() {
                        p.text = text.to_string();
                    } else {
                        p.text.push('\n');
                        p.text.push_str(text);
                    }
                } else {
                    errors += 1;
                }
            } else {
                errors += 1;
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
                "{errors} lines were not an Unknown 100 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        body.push_str(NEWLINE);
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds().max(0.0).round() as i64;
            let duration = (paragraph.end_time.total_milliseconds()
                - paragraph.start_time.total_milliseconds())
            .max(0.0)
            .round() as i64;
            body.push_str(&format!("#{start:08}{duration:06}"));
            body.push_str(NEWLINE);
            for line in paragraph.text.replace("\r\n", "\n").split('\n') {
                body.push_str("DG @015 A ");
                body.push_str(line);
                body.push_str(NEWLINE);
            }
        }
        body.push_str("\u{001a}\u{001a}");
        Ok(body.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn unknown_100_round_trips() {
        let source = "\n#00001000002000\nDG @015 A Hello world\nDG @015 A Second line\n#00004000001500\nDG @015 A Bye\n";
        let mut subtitle = Subtitle::empty();
        UnknownSubtitle100
            .load_subtitle(&mut subtitle, &lines(source), "a.vid")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world\nSecond line");
        assert_eq!(subtitle.paragraphs[1].text, "Bye");

        let written = UnknownSubtitle100
            .to_text(&subtitle, String::new())
            .unwrap();
        let mut reread = Subtitle::empty();
        UnknownSubtitle100
            .load_subtitle(&mut reread, &lines(&written), "a.vid")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world\nSecond line");
    }

    #[test]
    fn unknown_100_detection_requires_time_and_text_prefix() {
        assert!(UnknownSubtitle100.is_mine(&lines("#00001000002000\nDG @015 A hi"), "a.vid"));
        assert!(!UnknownSubtitle100.is_mine(&lines("DG @015 A hi"), "a.vid"));
    }
}
