//! WebVTT with a cue ordinal before every timing line — the C# `WebVTTFileWithLineNumber`.
//!
//! The on-disk difference from plain WebVTT is the magic line (`WEBVTT FILE`)
//! and the ordinal above each cue. Plain WebVTT also allows an identifier
//! there, so the magic line is what decides which reader owns the file.
//!
//! Faithful to `src/src/libse/SubtitleFormats/WebVTTFileWithLineNumber.cs` for
//! the practical subset: `HH:MM:SS.mmm` and `MM:SS.mmm` timestamps, cue
//! settings after the end time, multi-line cue text, and the ordinals on write.
//! Divergence: the C# regexes also accept negative fields (`-?` in every
//! component); a negative timestamp is refused here rather than parsed into a
//! time before zero, which `TimeCode` cannot represent.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// WebVTT with numbered cues (`WEBVTT FILE`).
#[derive(Debug)]
pub struct VttWithLineNumber;

/// The magic line that distinguishes this format from plain WebVTT.
const MAGIC: &str = "WEBVTT FILE";

impl VttWithLineNumber {
    /// True when the file is declared as `WEBVTT FILE` and carries a cue.
    pub fn detects(lines: &[String], _file_name: &str) -> bool {
        let magic = lines
            .iter()
            .find(|line| !line.trim().is_empty())
            .is_some_and(|line| line.trim_start().starts_with(MAGIC));
        magic && lines.iter().any(|line| line.contains("-->"))
    }

    /// One cue ordinal: decimal digits only, no sign, no spaces.
    fn is_ordinal(line: &str) -> bool {
        let line = line.trim();
        !line.is_empty() && line.bytes().all(|byte| byte.is_ascii_digit())
    }
}

/// Parse `MM:SS.mmm` or `HH:MM:SS.mmm`; a comma before the milliseconds is
/// accepted because SRT-shaped files are renamed to `.vtt` in the wild.
fn parse_time(token: &str) -> Option<TimeCode> {
    let token = token.trim();
    if token.starts_with('-') {
        return None;
    }
    let mut fields: Vec<&str> = token.split(':').collect();
    if fields.len() < 2 || fields.len() > 3 {
        return None;
    }
    let tail = fields.pop()?;
    let (seconds, millis) = match tail.split_once(['.', ',']) {
        Some((seconds, millis)) => (seconds, millis),
        None => (tail, "0"),
    };
    let millis: u64 = match millis.len() {
        0 => return None,
        1 => millis.parse::<u64>().ok()? * 100,
        2 => millis.parse::<u64>().ok()? * 10,
        _ => millis.get(..3)?.parse().ok()?,
    };
    let seconds: u64 = seconds.parse().ok()?;
    let (hours, minutes) = if fields.len() == 2 {
        (
            fields[0].parse::<u64>().ok()?,
            fields[1].parse::<u64>().ok()?,
        )
    } else {
        (0, fields[0].parse::<u64>().ok()?)
    };
    if millis > 999 || seconds >= 60 || minutes >= 60 || hours > 99 {
        return None;
    }
    let total = ((hours * 60 + minutes) * 60 + seconds) as f64 * 1000.0 + millis as f64;
    Some(TimeCode::new(total))
}

/// `HH:MM:SS.mmm` — the C# `timeCodeFormatHours`.
fn format_time(tc: TimeCode) -> String {
    let total = tc.total_milliseconds().trunc();
    let ms = total.rem_euclid(1000.0) as i64;
    let seconds = (total / 1000.0).rem_euclid(60.0) as i64;
    let minutes = (total / 60_000.0).rem_euclid(60.0) as i64;
    let hours = (total / 3_600_000.0).min(99.0) as i64;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{ms:03}")
}

impl SubtitleFormat for VttWithLineNumber {
    fn extension(&self) -> &str {
        "vtt"
    }

    fn name(&self) -> &str {
        "WebVTT File with line numbers"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Self::detects(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header = MAGIC.to_string();

        let mut index = 0;
        // The magic line and the rest of the header block.
        let mut header: Vec<String> = Vec::new();
        while index < lines.len() {
            let line = lines[index].trim();
            if line.is_empty() {
                index += 1;
                continue;
            }
            if line.contains("-->") {
                break;
            }
            header.push(line.to_string());
            index += 1;
        }
        if header.first().is_none_or(|first| !first.starts_with(MAGIC)) {
            return Err(FormatError::NotDetected);
        }
        if header.len() > 1 {
            subtitle.header.push_str(NEWLINE);
            subtitle.header.push_str(&header[1..].join(NEWLINE));
        }

        let mut cues = 0usize;
        while index < lines.len() {
            let line = lines[index].trim();
            if line.is_empty() {
                index += 1;
                continue;
            }
            // An ordinal, the C# `numbers` counter, or a cue identifier.
            if Self::is_ordinal(line) || !line.contains("-->") {
                index += 1;
                continue;
            }
            let Some((start, end, settings)) = timing(line) else {
                return Err(FormatError::LoadFailed(format!(
                    "Line {} - the timing line is malformed: {line}",
                    index + 1
                )));
            };
            index += 1;

            let mut text: Vec<String> = Vec::new();
            while index < lines.len() && !lines[index].trim().is_empty() {
                text.push(lines[index].trim_end().to_string());
                index += 1;
            }
            if text.is_empty() {
                return Err(FormatError::LoadFailed(format!(
                    "Line {} - the cue has no text",
                    index
                )));
            }

            let mut paragraph = Paragraph::new(
                subtitle.paragraphs.len() as i32 + 1,
                text.join(NEWLINE),
                start,
                end,
            );
            paragraph.extra = settings;
            subtitle.paragraphs.push(paragraph);
            cues += 1;
        }

        if cues == 0 {
            return Err(FormatError::LoadFailed(
                "no numbered cue was found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::from(MAGIC);
        out.push_str(&NEWLINE.repeat(2));
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            out.push_str(&(index + 1).to_string());
            out.push_str(NEWLINE);
            out.push_str(&format_time(paragraph.start_time));
            out.push_str(" --> ");
            out.push_str(&format_time(paragraph.end_time));
            if !paragraph.extra.trim().is_empty() {
                out.push(' ');
                out.push_str(paragraph.extra.trim());
            }
            out.push_str(NEWLINE);
            out.push_str(&paragraph.text.replace('\n', NEWLINE));
            out.push_str(&NEWLINE.repeat(2));
        }
        Ok(out.trim_end().to_string())
    }
}

/// Split `start --> end [settings]`.
fn timing(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let (left, right) = line.split_once("-->")?;
    let right = right.trim();
    let mut parts = right.splitn(2, char::is_whitespace);
    let end = parts.next()?;
    let settings = parts.next().unwrap_or("").trim().to_string();
    Some((parse_time(left)?, parse_time(end)?, settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> String {
        text.to_string()
    }

    fn load(text: &str) -> Subtitle {
        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut subtitle = Subtitle::empty();
        VttWithLineNumber
            .load_subtitle(&mut subtitle, &lines, "test.vtt")
            .unwrap();
        subtitle
    }

    const SAMPLE: &str = "WEBVTT FILE\n\n1\n00:00:01.000 --> 00:00:02.500\nHello\n\n2\n00:00:03.000 --> 00:00:04.000 line:0 position:20%\nSecond line\nstill second\n";

    #[test]
    fn a_numbered_file_loads_with_ordinals_and_settings() {
        let subtitle = load(SAMPLE);
        assert_eq!(subtitle.len(), 2);
        let first = subtitle.get_paragraph(0).unwrap();
        assert_eq!(first.text, "Hello");
        assert_eq!(first.start_time.total_milliseconds(), 1_000.0);
        assert_eq!(first.end_time.total_milliseconds(), 2_500.0);
        let second = subtitle.get_paragraph(1).unwrap();
        assert_eq!(second.text, "Second line\nstill second");
        assert_eq!(second.extra, "line:0 position:20%");
        assert_eq!(second.end_time.total_milliseconds(), 4_000.0);
    }

    #[test]
    fn a_short_timestamp_without_hours_is_read() {
        let subtitle = load("WEBVTT FILE\n\n1\n01:02.500 --> 01:04.000\nShort form\n");
        let paragraph = subtitle.get_paragraph(0).unwrap();
        assert_eq!(paragraph.start_time.total_milliseconds(), 62_500.0);
        assert_eq!(paragraph.end_time.total_milliseconds(), 64_000.0);
    }

    #[test]
    fn the_written_file_carries_ascending_ordinals_and_round_trips() {
        let subtitle = load(SAMPLE);
        let text = VttWithLineNumber
            .to_text(&subtitle, "test".to_string())
            .unwrap();
        assert!(text.starts_with("WEBVTT FILE"), "{text}");
        assert!(
            text.contains("\n1\n00:00:01.000 --> 00:00:02.500"),
            "{text}"
        );
        assert!(
            text.contains("\n2\n00:00:03.000 --> 00:00:04.000"),
            "{text}"
        );

        let reloaded = load(&text);
        assert_eq!(reloaded.len(), subtitle.len());
        for (before, after) in subtitle.paragraphs.iter().zip(&reloaded.paragraphs) {
            assert_eq!(before.text, after.text);
            assert_eq!(
                before.start_time.total_milliseconds(),
                after.start_time.total_milliseconds()
            );
            assert_eq!(
                before.end_time.total_milliseconds(),
                after.end_time.total_milliseconds()
            );
        }
    }

    #[test]
    fn plain_web_vtt_is_not_claimed() {
        let plain = vec![
            line("WEBVTT"),
            line(""),
            line("00:00:01.000 --> 00:00:02.000"),
            line("Hello"),
        ];
        assert!(!VttWithLineNumber.is_mine(&plain, "plain.vtt"));
    }

    #[test]
    fn the_file_magic_alone_is_not_enough_without_a_cue() {
        let lines = vec![line("WEBVTT FILE"), line("")];
        assert!(!VttWithLineNumber.is_mine(&lines, "empty.vtt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            VttWithLineNumber
                .load_subtitle(&mut subtitle, &lines, "empty.vtt")
                .is_err()
        );
    }

    #[test]
    fn an_absent_magic_line_is_refused_by_the_loader() {
        let lines: Vec<String> = "WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.000\nHello\n"
            .lines()
            .map(|l| l.to_string())
            .collect();
        let mut subtitle = Subtitle::empty();
        assert!(
            VttWithLineNumber
                .load_subtitle(&mut subtitle, &lines, "x.vtt")
                .is_err()
        );
    }

    #[test]
    fn a_malformed_timing_line_is_reported_not_skipped() {
        let lines: Vec<String> = "WEBVTT FILE\n\n1\nnot a time --> also not\nHello\n"
            .lines()
            .map(|l| l.to_string())
            .collect();
        let mut subtitle = Subtitle::empty();
        let error = VttWithLineNumber
            .load_subtitle(&mut subtitle, &lines, "x.vtt")
            .unwrap_err();
        assert!(error.to_string().contains("malformed"), "{error}");
    }

    #[test]
    fn a_negative_timestamp_is_refused() {
        assert!(parse_time("-00:00:01.000").is_none());
    }

    #[test]
    fn the_time_boundaries_round_trip() {
        for (text, millis) in [
            ("00:00:00.000", 0.0),
            ("00:00:00.001", 1.0),
            (
                "99:59:59.999",
                99.0 * 3_600_000.0 + 59.0 * 60_000.0 + 59_999.0,
            ),
        ] {
            let parsed = parse_time(text).expect(text);
            assert_eq!(parsed.total_milliseconds(), millis, "{text}");
            assert_eq!(format_time(parsed), text);
        }
    }
}
