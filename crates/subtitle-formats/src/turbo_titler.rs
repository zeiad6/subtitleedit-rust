//! TurboTitler (`.tts`) reader/writer.
//!
//! Each cue is one line: `h:mm:ss.cc,h:mm:ss.cc,NTP text`. The C# reference is
//! `TurboTitler`; line breaks are encoded as `|` and the centisecond field is
//! written as milliseconds / 10.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// TurboTitler subtitle format.
#[derive(Debug)]
pub struct TurboTitler;

fn parse_time(text: &str) -> Option<TimeCode> {
    let mut parts = text.trim().split([':', '.']);
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: i64 = parts.next()?.parse().ok()?;
    let centiseconds: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if hours < 0
        || !(0..60).contains(&minutes)
        || !(0..60).contains(&seconds)
        || !(0..100).contains(&centiseconds)
    {
        return None;
    }
    let total_ms =
        (hours * 3_600 + minutes * 60 + seconds) as f64 * 1000.0 + (centiseconds * 10) as f64;
    if !total_ms.is_finite() || total_ms > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(total_ms))
}

fn parse_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let line = line.trim();
    if line.len() < 25 {
        return None;
    }
    let start = parse_time(line.get(0..10)?)?;
    if line.as_bytes().get(10) != Some(&b',') {
        return None;
    }
    let end = parse_time(line.get(11..21)?)?;
    let rest = line.get(21..)?;
    let text = rest.strip_prefix(",NTP ")?.to_string();
    Some((start, end, text))
}

fn format_time(time: &TimeCode) -> String {
    let total = time.total_milliseconds().max(0.0).round() as i64;
    let centiseconds = (total % 1000) / 10;
    let seconds = total / 1000 % 60;
    let minutes = total / 60_000 % 60;
    let hours = total / 3_600_000;
    format!("{hours}:{minutes:02}:{seconds:02}.{centiseconds:02}")
}

impl SubtitleFormat for TurboTitler {
    fn extension(&self) -> &str {
        "tts"
    }

    fn name(&self) -> &str {
        "TurboTitler"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut cues = 0usize;
        let mut non_empty = 0usize;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            non_empty += 1;
            if parse_line(trimmed).is_some() {
                cues += 1;
            }
        }
        cues > 0 && cues == non_empty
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
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match parse_line(trimmed) {
                Some((start, end, text)) => {
                    let text = text.replace('|', "\n");
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text, start, end));
                }
                None => errors += 1,
            }
        }
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a TurboTitler cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut body = String::new();
        for paragraph in &subtitle.paragraphs {
            if !body.is_empty() {
                body.push_str(NEWLINE);
            }
            let text = paragraph.text.replace('\n', "|");
            body.push_str(&format!(
                "{},{},NTP {}",
                format_time(&paragraph.start_time),
                format_time(&paragraph.end_time),
                text
            ));
        }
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
    fn turbo_titler_round_trips() {
        let source = "0:01:37.89,0:01:40.52,NTP You should come to the Drama Club, too.\n0:01:40.52,0:01:43.77,NTP Yeah. The Drama Club is worried|that you haven't been coming.";
        let mut subtitle = Subtitle::empty();
        TurboTitler
            .load_subtitle(&mut subtitle, &lines(source), "a.tts")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            97890.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            100520.0
        );
        assert_eq!(
            subtitle.paragraphs[1].text,
            "Yeah. The Drama Club is worried\nthat you haven't been coming."
        );

        let written = TurboTitler.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        TurboTitler
            .load_subtitle(&mut reread, &lines(&written), "a.tts")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, subtitle.paragraphs[1].text);
    }

    #[test]
    fn turbo_titler_rejects_non_matching_lines() {
        assert!(!TurboTitler.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nhi"), "a.srt"));
    }
}
