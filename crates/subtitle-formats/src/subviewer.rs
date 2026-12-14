//! SubViewer 2.0 (`.sub`) reader/writer.
//!
//! The format is an `[INFORMATION]` header, a `[SUBTITLE]` section marker, one
//! optional style line, then cues of the shape
//! `hh:mm:ss.cc,hh:mm:ss.cc` followed by one text line. SubViewer has no real
//! line-break character in a cue: `[br]` marks one, and `<i>`/`<b>`/`<u>` are
//! written as SSA override tags.
//!
//! The C# implementation is `SubViewer20`. This port keeps its header
//! carry-over and `[br]` handling, with two documented repairs:
//!
//! - a fraction is scaled by its own digit count (`.5` is 500 ms, `.500` is
//!   500 ms), where the C# multiplies whatever it parsed by ten;
//! - the writer rounds the whole time code to hundredths and carries into the
//!   next second, where the C# can emit `.100` for 999 ms.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// The ceiling a parsed time must stay under.
const MAX_TOTAL_MILLIS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// The header written when the loaded file did not carry one.
const DEFAULT_HEADER: &str = "[INFORMATION]
[TITLE]{title}
[AUTHOR]
[SOURCE]
[PRG]
[FILEPATH]
[DELAY]0
[CD TRACK]0
[COMMENT]
[END INFORMATION]
[SUBTITLE]
[COLF]&H000000,[STYLE]bd,[SIZE]25,[FONT]Arial
";

/// SubViewer 2.0.
#[derive(Debug)]
pub struct SubViewer2;

impl SubViewer2 {
    /// Parse `hh:mm:ss.cc` or `hh:mm:ss,cc` into whole milliseconds.
    fn parse_clock(text: &str) -> Option<i64> {
        let text = text.trim();
        let mut fields = text.split(':');
        let hours = fields.next()?.trim();
        let minutes = fields.next()?.trim();
        let seconds_and_fraction = fields.next()?.trim();
        if fields.next().is_some() {
            return None;
        }
        let (seconds, fraction) = seconds_and_fraction
            .split_once(['.', ','])
            .map(|(seconds, fraction)| (seconds, Some(fraction)))
            .unwrap_or((seconds_and_fraction, None));

        let hours = parse_digits(hours)?;
        let minutes = parse_digits(minutes)?;
        let seconds = parse_digits(seconds)?;
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        let milliseconds = match fraction {
            None => 0,
            Some(fraction) => {
                let digits = fraction.len();
                if digits == 0 || digits > 9 {
                    return None;
                }
                let value = parse_digits(fraction)?;
                let scale = 10_i64.checked_pow(digits as u32)?;
                ((value as f64 / scale as f64) * 1000.0)
                    .round_ties_even()
                    .clamp(0.0, 999.0) as i64
            }
        };
        let total = hours
            .checked_mul(3_600)?
            .checked_add(minutes.checked_mul(60)?)?
            .checked_add(seconds)?
            .checked_mul(1000)?
            .checked_add(milliseconds)?;
        if total < 0 || total as f64 > MAX_TOTAL_MILLIS {
            return None;
        }
        Some(total)
    }

    /// Parse one cue timing line.
    fn parse_range(line: &str) -> Option<(i64, i64)> {
        let line = line.trim();
        let (start, end) = line.split_once(',')?;
        let start = Self::parse_clock(start)?;
        let end = Self::parse_clock(end)?;
        if end < start {
            return None;
        }
        Some((start, end))
    }

    /// The C# style-tag conversion, applied to one cue text line.
    fn normalize_text(text: &str) -> String {
        text.replace("[br]", "\n")
            .replace("{\\i1}", "<i>")
            .replace("{\\i0}", "</i>")
            .replace("{\\i}", "</i>")
            .replace("{\\b1}", "<b>")
            .replace("{\\b0}", "</b>")
            .replace("{\\b}", "</b>")
            .replace("{\\u1}", "<u>")
            .replace("{\\u0}", "</u>")
            .replace("{\\u}", "</u>")
    }

    /// The inverse of [`Self::normalize_text`], plus the line-break marker.
    fn denormalize_text(text: &str) -> String {
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "[br]")
            .replace("<i>", "{\\i1}")
            .replace("</i>", "{\\i0}")
            .replace("<b>", "{\\b1}")
            .replace("</b>", "{\\b0}")
            .replace("<u>", "{\\u1}")
            .replace("</u>", "{\\u0}")
    }

    /// Serialize a time code on the format's hundredths grid.
    fn format_time(time: &TimeCode) -> String {
        let total = time.total_milliseconds().clamp(0.0, MAX_TOTAL_MILLIS);
        let centiseconds = (total / 10.0).round_ties_even() as i64;
        let total = centiseconds * 10;
        let fraction = centiseconds % 100;
        let seconds = (total / 1000) % 60;
        let minutes = (total / 60_000) % 60;
        let hours = total / 3_600_000;
        format!("{hours:02}:{minutes:02}:{seconds:02}.{fraction:02}")
    }
}

/// Exactly one or more ASCII digits, with no sign or space.
fn parse_digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

impl SubtitleFormat for SubViewer2 {
    fn extension(&self) -> &str {
        "sub"
    }

    fn name(&self) -> &str {
        "SubViewer 2.0"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let cues = lines
            .iter()
            .filter(|line| Self::parse_range(line).is_some())
            .count();
        if cues == 0 {
            return false;
        }
        let has_header = lines.iter().any(|line| {
            let line = line.trim();
            line.eq_ignore_ascii_case("[INFORMATION]") || line.eq_ignore_ascii_case("[SUBTITLE]")
        });
        has_header || file_name.to_ascii_lowercase().ends_with(".sub")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        let mut header = String::new();
        let mut seen_cue = false;
        let mut current: Option<(i64, i64, String)> = None;
        let mut errors = 0usize;

        let flush = |current: &mut Option<(i64, i64, String)>, subtitle: &mut Subtitle| {
            if let Some((start, end, text)) = current.take() {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        TimeCode::new(start as f64),
                        TimeCode::new(end as f64),
                    ));
                }
            }
        };

        for raw in lines {
            let line = raw.trim_start_matches('\u{FEFF}');
            if !seen_cue && line.trim_start().starts_with('[') {
                header.push_str(line.trim_end());
                header.push_str(NEWLINE);
                continue;
            }
            if let Some((start, end)) = Self::parse_range(line) {
                flush(&mut current, subtitle);
                seen_cue = true;
                current = Some((start, end, String::new()));
                continue;
            }
            if let Some((_, _, text)) = current.as_mut() {
                if line.trim().is_empty() {
                    flush(&mut current, subtitle);
                } else {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&Self::normalize_text(line.trim_end()));
                }
            } else if seen_cue && !line.trim().is_empty() {
                errors += 1;
            }
        }
        flush(&mut current, subtitle);

        subtitle
            .paragraphs
            .retain(|paragraph| !paragraph.text.is_empty());
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a SubViewer cue"
            )));
        }
        subtitle.header = header.trim_end().to_string();
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        let stored_header = subtitle.header.trim_end();
        if stored_header.contains("[INFORMATION]") && stored_header.contains("[SUBTITLE]") {
            output.push_str(stored_header);
            output.push_str(NEWLINE);
        } else {
            output.push_str(&DEFAULT_HEADER.replace("{title}", &title));
        }
        for paragraph in &subtitle.paragraphs {
            output.push_str(&Self::format_time(&paragraph.start_time));
            output.push(',');
            output.push_str(&Self::format_time(&paragraph.end_time));
            output.push_str(NEWLINE);
            output.push_str(&Self::denormalize_text(&paragraph.text));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        Ok(output.trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = "[INFORMATION]
[TITLE]Example
[AUTHOR]
[END INFORMATION]
[SUBTITLE]
[COLF]&HFFFFFF,[STYLE]bd,[SIZE]24,[FONT]Arial
00:00:01.50,00:00:04.25
Hello[br]مرحبا
00:00:05.00,00:00:07.75
{\\i1}Second{\\i0}
";

    #[test]
    fn a_subviewer_fixture_reads_its_header_cues_and_styles() {
        let mut subtitle = Subtitle::empty();
        SubViewer2
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "test.sub")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert!(subtitle.header.contains("[INFORMATION]"));
        assert!(subtitle.header.contains("[SUBTITLE]"));
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 4250.0);
        assert_eq!(subtitle.paragraphs[0].text, "Hello\nمرحبا");
        assert_eq!(subtitle.paragraphs[1].text, "<i>Second</i>");
    }

    #[test]
    fn a_round_trip_keeps_cues_and_header() {
        let mut subtitle = Subtitle::empty();
        SubViewer2
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "test.sub")
            .unwrap();
        let written = SubViewer2
            .to_text(&subtitle, "Example".to_string())
            .unwrap();
        assert!(written.starts_with("[INFORMATION]"));
        assert!(written.contains("00:00:01.50,00:00:04.25"));
        assert!(written.contains("Hello[br]مرحبا"));
        assert!(written.contains("{\\i1}Second{\\i0}"));
        let mut reread = Subtitle::empty();
        SubViewer2
            .load_subtitle(&mut reread, &lines(&written), "test.sub")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello\nمرحبا");
        assert_eq!(reread.paragraphs[1].text, "<i>Second</i>");
    }

    #[test]
    fn detection_needs_a_header_or_the_sub_extension_and_a_cue() {
        assert!(SubViewer2.is_mine(&lines(FIXTURE), "any.txt"));
        assert!(SubViewer2.is_mine(&lines("00:00:01.00,00:00:02.00\nHi"), "movie.sub"));
        assert!(!SubViewer2.is_mine(&lines("{0}{48}Hi"), "movie.sub"));
        assert!(!SubViewer2.is_mine(&lines("00:00:01.00,00:00:02.00\nHi"), "movie.srt"));
        assert!(!SubViewer2.is_mine(&lines("not a cue"), "movie.sub"));
    }

    #[test]
    fn fractions_are_scaled_by_their_digit_count() {
        assert_eq!(SubViewer2::parse_clock("00:00:01.5"), Some(1500));
        assert_eq!(SubViewer2::parse_clock("00:00:01.50"), Some(1500));
        assert_eq!(SubViewer2::parse_clock("00:00:01.500"), Some(1500));
        assert_eq!(SubViewer2::parse_clock("0:0:1,050"), Some(1050));
        assert_eq!(SubViewer2::parse_clock("00:00:01."), None);
        assert_eq!(SubViewer2::parse_clock("00:00:60.00"), None);
        assert_eq!(SubViewer2::parse_clock("00:60:00.00"), None);
        assert_eq!(SubViewer2::parse_clock("-1:00:00.00"), None);
    }

    #[test]
    fn the_writer_carries_999_milliseconds_into_the_next_second() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Hi",
            TimeCode::new(999.0),
            TimeCode::new(1_999.0),
        )]);
        let written = SubViewer2.to_text(&subtitle, String::new()).unwrap();
        assert!(written.contains("00:00:01.00,00:00:02.00"), "{written}");
        assert!(!written.contains(".100"), "{written}");
    }

    #[test]
    fn an_empty_body_is_an_error_not_a_silent_empty_document() {
        let mut subtitle = Subtitle::empty();
        let error = SubViewer2
            .load_subtitle(
                &mut subtitle,
                &lines("[INFORMATION]\n[SUBTITLE]\n"),
                "empty.sub",
            )
            .unwrap_err();
        assert!(error.to_string().contains("not a SubViewer cue"));
    }
}
