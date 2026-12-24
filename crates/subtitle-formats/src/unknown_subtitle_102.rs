//! Unknown 102 (`.txt`) reader/writer.
//!
//! C# reference: `UnknownSubtitle102`. Fixed-layout lines with a line number,
//! the cue text, and an `HH:MM:SS` start time near the end of the line. The
//! end time is recalculated on load (C# calls `RecalculateDisplayTimes`).

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// Unknown 102 (`.txt`).
#[derive(Debug)]
pub struct UnknownSubtitle102;

fn parse_time_hms(text: &str) -> Option<TimeCode> {
    let mut parts = text.trim().split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if hours < 0 || !(0..60).contains(&minutes) || !(0..60).contains(&seconds) {
        return None;
    }
    let total_ms = (hours * 3_600 + minutes * 60 + seconds) as f64 * 1000.0;
    Some(TimeCode::new(total_ms))
}

fn is_time_code_line(line: &str) -> bool {
    if line.chars().count() < 70 {
        return false;
    }
    let bytes = line.as_bytes();
    // ^\s{9,10}\d+\s+.+\s+\d\d:\d\d:\d\d\s*
    let mut i = 0usize;
    let mut spaces = 0usize;
    while i < bytes.len() && bytes[i] == b' ' {
        spaces += 1;
        i += 1;
    }
    if !(9..=10).contains(&spaces) {
        return false;
    }
    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digit_start || i >= bytes.len() || bytes[i] != b' ' {
        return false;
    }
    // must end-ish with a timecode
    find_hms_timecode(line).is_some()
}

fn find_hms_timecode(line: &str) -> Option<(usize, String)> {
    let bytes = line.as_bytes();
    if bytes.len() < 8 {
        return None;
    }
    for i in 0..=bytes.len() - 8 {
        let slice = &bytes[i..i + 8];
        let is_tc = slice[0].is_ascii_digit()
            && slice[1].is_ascii_digit()
            && slice[2] == b':'
            && slice[3].is_ascii_digit()
            && slice[4].is_ascii_digit()
            && slice[5] == b':'
            && slice[6].is_ascii_digit()
            && slice[7].is_ascii_digit();
        if is_tc {
            // ensure it's the kind we expect (not part of longer token) - good enough
            return Some((i, line[i..i + 8].to_string()));
        }
    }
    None
}

impl SubtitleFormat for UnknownSubtitle102 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 102"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut matches = 0usize;
        for line in lines {
            if is_time_code_line(line) {
                matches += 1;
            }
        }
        matches > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0usize;
        for line in lines {
            if line.chars().count() >= 70 && is_time_code_line(line) {
                if let Some((idx, start_str)) = find_hms_timecode(line) {
                    if idx < 14 {
                        errors += 1;
                        continue;
                    }
                    let text = line
                        .chars()
                        .skip(14)
                        .take(idx.saturating_sub(14))
                        .collect::<String>()
                        .trim()
                        .to_string();
                    if let Some(tc) = parse_time_hms(&start_str) {
                        let end = tc;
                        subtitle.paragraphs.push(Paragraph::new(0, text, tc, end));
                    } else {
                        errors += 1;
                    }
                }
            } else if !subtitle.paragraphs.is_empty() && !line.trim().is_empty() {
                errors += 1;
            }
        }

        // C# recalculates display times. We do a simple approximation: set end = next start - 1ms or start+3000ms.
        for i in 0..subtitle.paragraphs.len() {
            let start_ms = subtitle.paragraphs[i].start_time.total_milliseconds();
            let end_ms = if i + 1 < subtitle.paragraphs.len() {
                let next = subtitle.paragraphs[i + 1].start_time.total_milliseconds();
                (next - 1.0).max(start_ms + 500.0)
            } else {
                start_ms + 3000.0
            };
            subtitle.paragraphs[i].end_time = TimeCode::new(end_ms);
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Unknown 102 cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        body.push_str(NEWLINE);
        body.push_str(NEWLINE);
        body.push_str(NEWLINE);
        body.push_str(NEWLINE);
        body.push_str(NEWLINE);
        let mut page_number: i32 = 1;
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            let count = ((index % 25) + 1) as i32;
            let count_str = format!("{count:>2}");
            let start_ms = p.start_time.total_milliseconds().max(0.0).round() as i64;
            let total_seconds = start_ms / 1000;
            let hours = total_seconds / 3600;
            let minutes = (total_seconds % 3600) / 60;
            let seconds = total_seconds % 60;
            let start = format!("{hours:02}:{minutes:02}:{seconds:02}");
            let mut text = p.text.replace("\r\n", " ").replace('\n', " ");
            // strip html tags minimally
            text = strip_simple_tags(&text);
            while text.chars().count() < (73 - 17) {
                text.push(' ');
            }
            body.push_str(&format!("         {count_str}    {text}{start}"));
            body.push_str(NEWLINE);
            body.push_str(NEWLINE);
            if count == 25 {
                body.push_str(NEWLINE);
                body.push_str(&format!("{:>67}", page_number));
                body.push_str(NEWLINE);
                body.push('\u{000C}');
                body.push_str(NEWLINE);
                body.push_str(NEWLINE);
                body.push_str(NEWLINE);
                body.push_str(NEWLINE);
                page_number += 1;
            }
        }
        body.push_str(NEWLINE);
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

    #[test]
    fn unknown_102_round_trips_basic() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello world".to_string(),
            TimeCode::new(61_000.0),
            TimeCode::new(64_000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Second line".to_string(),
            TimeCode::new(65_000.0),
            TimeCode::new(68_000.0),
        ));
        let written = UnknownSubtitle102
            .to_text(&subtitle, String::new())
            .unwrap();
        let lines: Vec<String> = written.lines().map(str::to_string).collect();
        let mut reread = Subtitle::empty();
        UnknownSubtitle102
            .load_subtitle(&mut reread, &lines, "a.txt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello world");
        assert_eq!(
            reread.paragraphs[0].start_time.total_milliseconds(),
            61_000.0
        );
        assert_eq!(
            reread.paragraphs[1].start_time.total_milliseconds(),
            65_000.0
        );
    }

    #[test]
    fn unknown_102_detection() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = UnknownSubtitle102
            .to_text(&subtitle, String::new())
            .unwrap();
        let lines: Vec<String> = written.lines().map(str::to_string).collect();
        assert!(UnknownSubtitle102.is_mine(&lines, "a.txt"));
    }
}
