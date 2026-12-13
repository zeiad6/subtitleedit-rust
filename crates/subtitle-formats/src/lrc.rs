//! LRC lyrics (`.lrc`) reader/writer.
//!
//! LRC places a time code at the start of each lyric line:
//! `[mm:ss.xx]text`. A line may carry more than one code (the same words at
//! several times), and an empty cue marks the end of the previous line. Header
//! tags (`[ti:]`, `[ar:]`, ...) are carried through, and `[offset:]` is applied
//! to every time on load, as the C# `Lrc` does.
//!
//! LRC has no duration field, so the writer emits an end marker only when the
//! next cue starts more than 100 ms after this one ends.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, optimal_display_milliseconds, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The gap the C# writer leaves before adding an explicit end marker.
const END_MARKER_GAP: f64 = 100.0;

/// The C# `MinimumMillisecondsBetweenLines` default.
const MINIMUM_GAP: f64 = 24.0;

/// The C# `SubtitleMaximumDisplayMilliseconds` default.
const MAXIMUM_DISPLAY: f64 = 8000.0;

/// Who wrote the file, when the loaded file had no header of its own.
const SOFTWARE: &str = "ZeidexSoft Subtitle Edit";

/// LRC lyrics.
#[derive(Debug)]
pub struct Lrc;

struct Parsed {
    paragraphs: Vec<Paragraph>,
    header: String,
    errors: usize,
}

impl Lrc {
    /// Parse the time code at the start of `text`, returning the milliseconds
    /// and what follows the closing bracket.
    fn leading_timecode(text: &str) -> Option<(f64, &str)> {
        let rest = text.strip_prefix('[')?;
        let close = rest.find(']')?;
        let inside = &rest[..close];
        let (minutes, after_minutes) = inside.split_once(':')?;
        let (seconds, fraction) = after_minutes.split_once('.')?;
        if minutes.is_empty()
            || !minutes.chars().all(|c| c.is_ascii_digit())
            || seconds.len() != 2
            || !seconds.chars().all(|c| c.is_ascii_digit())
            || fraction.len() != 2
            || !fraction.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let minutes: i64 = minutes.parse().ok()?;
        let seconds: i64 = seconds.parse().ok()?;
        let fraction: i64 = fraction.parse().ok()?;
        if seconds >= 60 {
            return None;
        }
        // Untrusted minutes can be arbitrarily large. Checked arithmetic keeps
        // a hostile line from panicking in a debug build, and the time-code
        // ceiling keeps the result in the range the editor supports.
        let total_seconds = minutes.checked_mul(60)?.checked_add(seconds)?;
        let milliseconds = (total_seconds as f64 * 1000.0) + fraction as f64 * 10.0;
        if !milliseconds.is_finite() || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return None;
        }
        Some((milliseconds, &rest[close + 1..]))
    }

    fn is_header_tag(line: &str) -> bool {
        let line = line.trim();
        let Some(inside) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
            return false;
        };
        let Some((key, _)) = inside.split_once(':') else {
            return false;
        };
        !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic())
    }

    fn parse(lines: &[String]) -> Parsed {
        let mut paragraphs = Vec::new();
        let mut header = String::new();
        let mut errors = 0usize;
        let mut offset = 0.0f64;

        for raw in lines {
            let line = raw.trim_start_matches('\u{FEFF}');
            Self::parse_line(line, &mut paragraphs, &mut header, &mut offset, &mut errors);
        }

        paragraphs.sort_by(|left, right| {
            left.start_time
                .total_milliseconds()
                .total_cmp(&right.start_time.total_milliseconds())
        });
        Self::assign_end_times(&mut paragraphs);
        Self::retain_and_shift(&mut paragraphs, offset);

        Parsed {
            paragraphs,
            header,
            errors,
        }
    }

    /// Read one line into cues, the header, the offset or the error count.
    fn parse_line(
        line: &str,
        paragraphs: &mut Vec<Paragraph>,
        header: &mut String,
        offset: &mut f64,
        errors: &mut usize,
    ) {
        let mut rest = line;
        let mut times = Vec::new();
        while let Some((milliseconds, tail)) = Self::leading_timecode(rest) {
            times.push(milliseconds);
            rest = tail;
        }
        if !times.is_empty() {
            let text = rest.trim();
            for milliseconds in times {
                paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(milliseconds),
                    TimeCode::new(0.0),
                ));
            }
        } else if line.starts_with("[offset:") {
            let value = line
                .trim_start_matches("[offset:")
                .trim_end_matches(']')
                .replace(['\'', ' ', ','], "");
            match value.parse::<f64>() {
                Ok(parsed) if parsed.is_finite() => *offset = parsed,
                _ => *errors += 1,
            }
        } else if Self::is_header_tag(line) {
            if paragraphs.is_empty() {
                Self::push_header(header, line);
            }
        } else if !line.trim().is_empty() {
            if paragraphs.is_empty() {
                Self::push_header(header, line);
            }
            *errors += 1;
        } else if paragraphs.is_empty() {
            header.push_str(NEWLINE);
        }
    }

    fn push_header(header: &mut String, line: &str) {
        header.push_str(line.trim());
        header.push_str(NEWLINE);
    }

    /// LRC has no duration, so a cue ends just before the next one, with the
    /// C# display ceiling; the last cue gets an estimated display time.
    fn assign_end_times(paragraphs: &mut [Paragraph]) {
        for index in 0..paragraphs.len() {
            let start = paragraphs[index].start_time.total_milliseconds();
            let end = match paragraphs.get(index + 1) {
                Some(next) => {
                    let next_start = next.start_time.total_milliseconds();
                    let mut end = if next.text.is_empty() {
                        next_start
                    } else {
                        next_start - MINIMUM_GAP
                    };
                    if end - start > MAXIMUM_DISPLAY {
                        end = start + MAXIMUM_DISPLAY;
                    }
                    end.max(start)
                }
                None => {
                    start + optimal_display_milliseconds(&paragraphs[index].text, 16.0) + 1500.0
                }
            };
            paragraphs[index].end_time = TimeCode::new(end);
        }
    }

    /// Drop empty cues, number the rest and apply `[offset:]` inside the
    /// supported range. A hostile offset must not push a cue outside that
    /// range, and a large negative one must not make it negative.
    fn retain_and_shift(paragraphs: &mut Vec<Paragraph>, offset: f64) {
        paragraphs.retain(|paragraph| !paragraph.text.is_empty());
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
            if offset.abs() > 0.01 {
                let shift = |time: TimeCode| {
                    TimeCode::new(
                        (time.total_milliseconds() + offset)
                            .clamp(0.0, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS),
                    )
                };
                paragraph.start_time = shift(paragraph.start_time);
                paragraph.end_time = shift(paragraph.end_time);
            }
        }
    }

    /// The header to write: the tag lines already in the subtitle, except
    /// `[offset:]` because the reader has already applied it.
    fn header_text(header: &str, title: &str) -> String {
        let mut output = String::new();
        for line in header.lines() {
            let trimmed = line.trim();
            if Self::is_header_tag(trimmed) && !trimmed.starts_with("[offset:") {
                output.push_str(trimmed);
                output.push_str(NEWLINE);
            }
        }
        if output.is_empty() {
            if !title.is_empty() {
                output.push_str(&format!("[ti:{}]{NEWLINE}", title.replace(['[', ']'], "")));
            }
            output.push_str(&format!("[re: {SOFTWARE}]{NEWLINE}"));
            output.push_str(&format!("[ve: {}]{NEWLINE}", env!("CARGO_PKG_VERSION")));
        }
        output
    }

    /// One LRC time-code line, carrying the millisecond fraction correctly
    /// when it rounds to 100 hundredths.
    fn time_line(mut total: f64) -> String {
        total = total.max(0.0).round();
        let mut fraction = ((total % 1000.0) / 10.0).round() as i64;
        if fraction >= 100 {
            total += 1000.0;
            fraction = 0;
        }
        let total = total as i64;
        let total_minutes = total / 60_000;
        let seconds = total / 1000 % 60;
        format!("[{total_minutes:02}:{seconds:02}.{fraction:02}]")
    }
}

impl SubtitleFormat for Lrc {
    fn extension(&self) -> &str {
        "lrc"
    }

    fn name(&self) -> &str {
        "LRC Lyrics"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let parsed = Self::parse(lines);
        if parsed.paragraphs.is_empty() || parsed.paragraphs.len() <= parsed.errors {
            return false;
        }
        // A list of cues that all begin with a two-digit number is some other
        // frame-based text format, not lyrics.
        let all_start_with_number = parsed.paragraphs.iter().all(|paragraph| {
            let mut chars = paragraph.text.chars();
            matches!((chars.next(), chars.next()), (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit())
        });
        !all_start_with_number
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let parsed = Self::parse(lines);
        if parsed.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{} lines were not an LRC cue",
                parsed.errors
            )));
        }
        subtitle.paragraphs = parsed.paragraphs;
        subtitle.header = parsed.header;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut body = Self::header_text(&subtitle.header, &title);
        body.push_str(NEWLINE);
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text)
                .replace("\r\n", " ")
                .replace(['\r', '\n'], " ");
            body.push_str(&Self::time_line(paragraph.start_time.total_milliseconds()));
            body.push_str(&text);
            body.push_str(NEWLINE);

            let next = subtitle.paragraphs.get(index + 1);
            let needs_end = next.is_none_or(|next| {
                next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds()
                    > END_MARKER_GAP
            });
            if needs_end {
                body.push_str(&Self::time_line(paragraph.end_time.total_milliseconds()));
                body.push_str(NEWLINE);
            }
        }
        Ok(body.trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn an_lrc_fixture_reads_and_writes_back() {
        let source = "[ti:Song]\n[00:07.50]In the mountains\n[00:10.00]مرحبا بالعالم\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .unwrap();

        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            7500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 9976.0);
        assert_eq!(subtitle.paragraphs[1].text, "مرحبا بالعالم");
        assert!(subtitle.header.contains("[ti:Song]"));

        let written = Lrc.to_text(&subtitle, String::new()).unwrap();
        assert!(written.starts_with("[ti:Song]\n\n[00:07.50]In the mountains"));
        let mut reread = Subtitle::empty();
        Lrc.load_subtitle(&mut reread, &lines(&written), "a.lrc")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[1].text, "مرحبا بالعالم");
    }

    #[test]
    fn one_line_with_several_time_codes_becomes_several_cues() {
        let source = "[00:01.00][00:02.00]same words\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "same words");
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            2000.0
        );
    }

    #[test]
    fn an_offset_is_applied_and_not_written_back() {
        let source = "[offset:-500]\n[00:10.00]shifted\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .unwrap();
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            9500.0
        );

        let written = Lrc.to_text(&subtitle, String::new()).unwrap();
        assert!(!written.contains("[offset:"));
        assert!(written.contains("[00:09.50]shifted"));
    }

    #[test]
    fn a_full_second_carry_is_a_valid_time_code() {
        assert_eq!(Lrc::time_line(64_999.0), "[01:05.00]");
    }

    #[test]
    fn an_absurd_time_code_is_refused_instead_of_overflowing() {
        assert!(
            Lrc::leading_timecode("[9223372036854775807:00.00]x").is_none(),
            "checked arithmetic must reject the line"
        );
        let source = "[9223372036854775807:00.00]bad\n[00:01.00]good\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .expect("the valid cue still loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
    }

    #[test]
    fn a_non_finite_offset_is_ignored() {
        let source = "[offset:NaN]\n[00:01.00]one\n[00:02.00]two\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .expect("the cues load despite the bad offset");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0
        );
        assert!(
            subtitle
                .paragraphs
                .iter()
                .all(|paragraph| paragraph.start_time.total_milliseconds().is_finite())
        );
    }

    #[test]
    fn an_enormous_offset_stays_inside_the_supported_range() {
        let source = "[offset:1e300]\n[00:01.00]one\n";
        let mut subtitle = Subtitle::empty();
        Lrc.load_subtitle(&mut subtitle, &lines(source), "a.lrc")
            .expect("the cue loads despite the huge offset");
        let start = subtitle.paragraphs[0].start_time.total_milliseconds();
        assert!(start.is_finite());
        assert_eq!(start, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
    }

    #[test]
    fn prose_is_not_claimed_as_lyrics() {
        assert!(!Lrc.is_mine(&lines("no times here\nstill prose\n"), "a.txt"));
        assert!(Lrc.is_mine(&lines("[00:01.00]a\n[00:02.00]b\n"), "a.lrc"));
    }
}
