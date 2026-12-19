//! CCExtractor Timed Transcript (`.ttxt`) reader/writer.
//!
//! The C# implementation is `CcExtractorTimedTranscript`. Each cue is one line
//! of the shape:
//!
//! `hh:mm:ss,mmm|hh:mm:ss,mmm|POP|text`
//!
//! with the CEA-608 caption mode (`POP`, `PAINT` or `ROLL-UP`) in the third
//! field and the caption text in the rest of the line. The writer always emits
//! `POP`. Text pipes are kept in the caption text. A multi-line caption is
//! written as consecutive lines carrying the same time codes, and those lines
//! are merged back into one paragraph with line breaks on load.
//!
//! Documented differences from the C# implementation:
//!
//! - Lines that do not match the cue shape are counted and skipped; when no
//!   cue parses, the loader reports `FormatError::LoadFailed` rather than
//!   returning an empty subtitle. The C# loader only raises `_errorCount`.
//! - The writer splits cue text with the shared `SplitToLines` rule (which
//!   handles `\r\n`, lone `\r` and U+2028) and truncates fractional
//!   milliseconds to whole milliseconds, as the C# `TimeCode` components do.
//! - Detection accepts a file with one cue line matching the two time fields
//!   and three pipes; it does not require the `.ttxt` extension.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, split_lines};
use crate::{FormatError, SubtitleFormat};

/// The largest time code the loader accepts.
const MAX_TOTAL_MS: f64 = TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;

/// The caption mode the C# writer always emits.
const DEFAULT_CAPTION_MODE: &str = "POP";

/// The C# `CcExtractorTimedTranscript` format.
#[derive(Debug)]
pub struct CcExtractorTimedTranscript;

impl CcExtractorTimedTranscript {
    /// Parse `hh:mm:ss,mmm` or `hh:mm:ss.mmm` into total milliseconds.
    fn parse_timecode_ms(text: &str) -> Option<f64> {
        let bytes = text.as_bytes();
        if bytes.len() != 12 {
            return None;
        }
        if bytes[2] != b':' || bytes[5] != b':' || !matches!(bytes[8], b',' | b'.') {
            return None;
        }
        for index in [0, 1, 3, 4, 6, 7, 9, 10, 11] {
            if !bytes[index].is_ascii_digit() {
                return None;
            }
        }
        let hours = (bytes[0] - b'0') as i64 * 10 + (bytes[1] - b'0') as i64;
        let minutes = (bytes[3] - b'0') as i64 * 10 + (bytes[4] - b'0') as i64;
        let seconds = (bytes[6] - b'0') as i64 * 10 + (bytes[7] - b'0') as i64;
        let millis = (bytes[9] - b'0') as i64 * 100
            + (bytes[10] - b'0') as i64 * 10
            + (bytes[11] - b'0') as i64;
        let total = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + millis;
        let total = total as f64;
        if total > MAX_TOTAL_MS {
            return None;
        }
        Some(total)
    }

    /// Parse one cue line into `(start_ms, end_ms, text)`.
    ///
    /// The shape is the C# regex:
    /// `^\d\d:\d\d:\d\d[,.]\d\d\d\|\d\d:\d\d:\d\d[,.]\d\d\d\|[^|]*\|`.
    /// The text after the third pipe may itself contain pipes.
    fn parse_cue_line(line: &str) -> Option<(f64, f64, String)> {
        let line = line.strip_prefix('\u{FEFF}').unwrap_or(line);
        let mut parts = line.splitn(4, '|');
        let start_field = parts.next()?;
        let end_field = parts.next()?;
        let _mode = parts.next()?;
        let text = parts.next()?;
        let start = Self::parse_timecode_ms(start_field)?;
        let end = Self::parse_timecode_ms(end_field)?;
        Some((start, end, text.trim().to_string()))
    }

    /// Format a time code as `hh:mm:ss,mmm`, the C# `EncodeTimeCode` shape.
    fn encode_timecode(time: &TimeCode) -> String {
        let total_ms = time.total_milliseconds();
        let total_ms = if total_ms.is_finite() {
            total_ms.max(0.0).trunc() as i64
        } else {
            0
        };
        let millis = total_ms % 1_000;
        let seconds = (total_ms / 1_000) % 60;
        let minutes = (total_ms / 60_000) % 60;
        let hours = total_ms / 3_600_000;
        format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
    }
}

impl SubtitleFormat for CcExtractorTimedTranscript {
    fn extension(&self) -> &str {
        "ttxt"
    }

    fn name(&self) -> &str {
        "CCExtractor Timed Transcript"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| Self::parse_cue_line(line).is_some())
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut errors = 0usize;
        let mut last_index: Option<usize> = None;
        for raw in lines {
            let line = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
            if line.trim().is_empty() {
                continue;
            }
            let Some((start, end, text)) = Self::parse_cue_line(line) else {
                errors += 1;
                continue;
            };
            if let Some(index) = last_index {
                let last = &mut subtitle.paragraphs[index];
                let same_start = (last.start_time.total_milliseconds() - start).abs() < 0.01;
                let same_end = (last.end_time.total_milliseconds() - end).abs() < 0.01;
                if same_start && same_end {
                    // Consecutive lines with identical time codes are one
                    // multi-line caption.
                    last.text = format!("{}{}{}", last.text, NEWLINE, text)
                        .trim()
                        .to_string();
                    continue;
                }
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
            last_index = Some(subtitle.paragraphs.len() - 1);
        }

        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no CCExtractor timed transcript cues were parsed ({errors} unusable lines)"
            )));
        }
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for paragraph in &subtitle.paragraphs {
            let start = Self::encode_timecode(&paragraph.start_time);
            let end = Self::encode_timecode(&paragraph.end_time);
            for line in split_lines(&paragraph.text) {
                out.push_str(&format!(
                    "{start}|{end}|{DEFAULT_CAPTION_MODE}|{line}{NEWLINE}"
                ));
            }
        }
        Ok(out.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const FIXTURE: &str = concat!(
        "00:00:01,886|00:00:03,820|POP|e guests of Bunny Saunders.\n",
        "00:00:03,820|00:00:05,120|ROLL-UP|second line\n",
        "00:00:07,000|00:00:09,500|PAINT|hello|with|pipes"
    );

    #[test]
    fn detection_requires_the_ttxt_cue_shape() {
        assert!(CcExtractorTimedTranscript.is_mine(&lines(FIXTURE), "a.ttxt"));
        assert!(
            !CcExtractorTimedTranscript
                .is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), "a.srt")
        );
        assert!(
            !CcExtractorTimedTranscript.is_mine(&lines("00:00:01,886|00:00:03,820|POP"), "a.ttxt")
        );
    }

    #[test]
    fn a_fixture_loads_cues_modes_and_pipes() {
        let mut subtitle = Subtitle::empty();
        CcExtractorTimedTranscript
            .load_subtitle(&mut subtitle, &lines(FIXTURE), "a.ttxt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 3);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1886.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3820.0);
        assert_eq!(subtitle.paragraphs[0].text, "e guests of Bunny Saunders.");
        assert_eq!(subtitle.paragraphs[1].text, "second line");
        assert_eq!(subtitle.paragraphs[2].text, "hello|with|pipes");
    }

    #[test]
    fn consecutive_lines_with_the_same_time_codes_merge() {
        let source = concat!(
            "00:00:01,000|00:00:03,000|POP|first\n",
            "00:00:01,000|00:00:03,000|POP|second\n",
            "00:00:01,000|00:00:03,000|POP|third\n",
            "00:00:04,000|00:00:05,000|POP|next"
        );
        let mut subtitle = Subtitle::empty();
        CcExtractorTimedTranscript
            .load_subtitle(&mut subtitle, &lines(source), "a.ttxt")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "first\nsecond\nthird");
        assert_eq!(subtitle.paragraphs[1].text, "next");
    }

    #[test]
    fn dot_millisecond_separators_and_fractional_values_parse() {
        assert_eq!(
            CcExtractorTimedTranscript::parse_timecode_ms("01:02:03.004"),
            Some(3_723_004.0)
        );
        assert_eq!(
            CcExtractorTimedTranscript::parse_timecode_ms("00:00:00,999"),
            Some(999.0)
        );
        assert_eq!(
            CcExtractorTimedTranscript::parse_timecode_ms("00:00:00;999"),
            None
        );
        assert_eq!(
            CcExtractorTimedTranscript::parse_timecode_ms("0:00:00,999"),
            None
        );
        assert_eq!(
            CcExtractorTimedTranscript::parse_timecode_ms("100:00:00,000"),
            None
        );
    }

    #[test]
    fn invalid_lines_are_counted_and_a_file_with_no_cues_is_an_error() {
        let mut subtitle = Subtitle::empty();
        let error = CcExtractorTimedTranscript
            .load_subtitle(&mut subtitle, &lines("not a cue\nstill not"), "bad.ttxt")
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("no CCExtractor timed transcript cues")
        );
        assert!(error.to_string().contains("2 unusable lines"));

        let mut mixed = Subtitle::empty();
        CcExtractorTimedTranscript
            .load_subtitle(
                &mut mixed,
                &lines("garbage\n00:00:01,000|00:00:02,000|POP|kept"),
                "mixed.ttxt",
            )
            .unwrap();
        assert_eq!(mixed.paragraphs.len(), 1);
        assert_eq!(mixed.paragraphs[0].text, "kept");
    }

    #[test]
    fn the_writer_emits_one_pop_line_per_text_line_and_trims() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "first line\nsecond line",
            TimeCode::new(1_886.0),
            TimeCode::new(3_820.0),
        )]);
        let written = CcExtractorTimedTranscript
            .to_text(&subtitle, "Title".to_string())
            .unwrap();
        assert_eq!(
            written,
            "00:00:01,886|00:00:03,820|POP|first line\n00:00:01,886|00:00:03,820|POP|second line"
        );
    }

    #[test]
    fn a_round_trip_keeps_paragraphs_and_text() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "Hello | world\nSecond",
                TimeCode::new(1_000.0),
                TimeCode::new(2_500.0),
            ),
            Paragraph::new(2, "Next", TimeCode::new(60_000.0), TimeCode::new(61_250.0)),
        ]);
        let written = CcExtractorTimedTranscript
            .to_text(&subtitle, String::new())
            .unwrap();
        let mut reread = Subtitle::empty();
        CcExtractorTimedTranscript
            .load_subtitle(&mut reread, &lines(&written), "rt.ttxt")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello | world\nSecond");
        assert_eq!(
            reread.paragraphs[1].start_time.total_milliseconds(),
            60_000.0
        );
        assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 61_250.0);
        assert_eq!(reread.paragraphs[1].number, 2);
    }
}
