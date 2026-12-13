//! Avid DVD (`.txt`) reader/writer.
//!
//! The C# reference is `AvidDvd.cs`. One cue is a single tab-separated line
//! followed by its continuation lines:
//!
//! ```text
//! 25    10:03:20:23 10:03:23:05 some text
//! I see, on my way.|New line also.
//! ```
//!
//! The cue line is `number<TAB>start<TAB>end<TAB>text`; the clocks are
//! `hh:mm:ss:ff` at the C# default 23.976 rate. A `|` inside the text is a line
//! break on the way in and on the way out. `$Italic = TRUE` / `$Italic = FALSE`
//! lines (any spacing, any case) switch the italic state, which wraps cue text
//! in `<i>`/`</i>` on load and is emitted again on save.
//!
//! Registered as `FormatId::new("Avid DVD", "txt")`.
//!
//! # Documented differences
//!
//! - The C# `IsMine` first asks `SonicScenaristBitmaps.IsMine`, which that
//!   format answers by loading the whole file. The port matches only that
//!   format's cue shape (a number, two clocks and a `.<tif|tiff|png|bmp>` file
//!   name), and only for a `.sst` file name, which is where the C# check has
//!   any effect: it rejects nothing else.
//! - The C# reader counts a cue whose text is nothing but time-code characters
//!   as an error, which its load-based detection then uses. The port detects on
//!   the cue shape and keeps such a cue, as the C# loader does.
//! - Italic state is not applied to the blank line the C# writer emits after a
//!   cue: it is layout, not text.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by both directions.
const FRAME_RATE: f64 = 23.976;

/// Avid DVD (`.txt`).
#[derive(Debug)]
pub struct AvidDvd;

impl AvidDvd {
    /// One cue line: `number<TAB>start<TAB>end<TAB>text`.
    ///
    /// Returns the two times and the cue text; `None` when the line is not the
    /// C# `^\d+\t\d\d:\d\d:\d\d:\d\d\t\d\d:\d\d:\d\d:\d\d\t.+$` shape.
    fn parse_cue(line: &str) -> Option<(TimeCode, TimeCode, String)> {
        let mut fields = line.splitn(4, '\t');
        let number = fields.next()?;
        let start = fields.next()?;
        let end = fields.next()?;
        let text = fields.next()?;
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) || text.is_empty()
        {
            return None;
        }
        Some((
            Self::parse_clock(start)?,
            Self::parse_clock(end)?,
            text.trim().to_string(),
        ))
    }

    /// One `hh:mm:ss:ff` clock at the default frame rate.
    fn parse_clock(text: &str) -> Option<TimeCode> {
        let bytes = text.as_bytes();
        if bytes.len() != 11
            || bytes[2] != b':'
            || bytes[5] != b':'
            || bytes[8] != b':'
            || !bytes[0..2].iter().all(u8::is_ascii_digit)
            || !bytes[3..5].iter().all(u8::is_ascii_digit)
            || !bytes[6..8].iter().all(u8::is_ascii_digit)
            || !bytes[9..11].iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        let hours: i64 = text.get(0..2)?.parse().ok()?;
        let minutes: i64 = text.get(3..5)?.parse().ok()?;
        let seconds: i64 = text.get(6..8)?.parse().ok()?;
        let frames: i64 = text.get(9..11)?.parse().ok()?;
        let total = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(frames_to_milliseconds_max_999(frames as f64) as i64)?;
        if (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&(total as f64)) {
            Some(TimeCode::new(total as f64))
        } else {
            None
        }
    }

    /// The C# `TimeCode.ToHHMMSSFF`, including its carry into the next second.
    fn format_clock(time: &TimeCode) -> String {
        let (mut hours, mut minutes, mut seconds, milliseconds) = split_clock(time);
        let mut frames = (milliseconds / (1_000.0 / FRAME_RATE)).round() as i64;
        if frames as f64 >= FRAME_RATE - 0.001 {
            frames = 0;
            seconds += 1;
            if seconds == 60 {
                seconds = 0;
                minutes += 1;
                if minutes == 60 {
                    minutes = 0;
                    hours += 1;
                }
            }
        }
        format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
    }

    /// The C# `RemoveChar(' ')` plus the `$italic=true` comparison.
    fn italic_marker(line: &str) -> Option<bool> {
        let compact = line.replace(' ', "");
        if compact.eq_ignore_ascii_case("$italic=true") {
            Some(true)
        } else if compact.eq_ignore_ascii_case("$italic=false") {
            Some(false)
        } else {
            None
        }
    }

    /// Whether a line is the Sonic Scenarist bitmaps cue the C# `IsMine` asks
    /// about: `number start end name.(tif|tiff|png|bmp)`.
    fn is_scenarist_bitmap_cue(line: &str) -> bool {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            return false;
        }
        let number = fields[0];
        if number.is_empty() || number.len() > 4 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if Self::parse_clock(fields[1]).is_none() || Self::parse_clock(fields[2]).is_none() {
            return false;
        }
        let name = fields[fields.len() - 1].to_ascii_lowercase();
        name.ends_with(".tif")
            || name.ends_with(".tiff")
            || name.ends_with(".png")
            || name.ends_with(".bmp")
    }
}

impl SubtitleFormat for AvidDvd {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Avid DVD"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let lowercased = file_name.to_ascii_lowercase();
        if lowercased.ends_with(".dost") {
            return false;
        }
        if lowercased.ends_with(".sst")
            && lines.iter().any(|line| Self::is_scenarist_bitmap_cue(line))
        {
            return false;
        }
        lines.iter().any(|line| Self::parse_cue(line).is_some())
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
        let mut italic = false;
        let mut text = String::new();
        let mut cue: Option<(TimeCode, TimeCode)> = None;

        for raw in lines {
            let line = raw.trim_end();
            if let Some((start, end, cue_text)) = Self::parse_cue(line) {
                flush(&mut cue, &mut text, subtitle);
                text.clear();
                if text_is_only_time_code_characters(&cue_text) {
                    errors += 1;
                }
                let cue_text = if italic {
                    format!("<i>{cue_text}</i>")
                } else {
                    cue_text
                };
                text.push_str(&cue_text);
                text.push('\n');
                cue = Some((start, end));
            } else if let Some(marker) = Self::italic_marker(line) {
                italic = marker;
            } else if !line.trim().is_empty() {
                text.push_str(line);
                text.push('\n');
            }
        }
        flush(&mut cue, &mut text, subtitle);

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Avid DVD cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        let mut italic = false;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut text = paragraph.text.replace("\r\n", "\n").replace('\r', "\n");
            // A leading six-character override block is dropped, as in C#.
            if text.starts_with('{') && text.len() > 6 && text.as_bytes()[6] == b'}' {
                text = text[7..].to_string();
            }
            if text.starts_with("<i>") && text.ends_with("</i>") {
                if !italic {
                    italic = true;
                    output.push_str("$Italic = TRUE");
                    output.push_str(NEWLINE);
                }
            } else if italic {
                italic = false;
                output.push_str("$Italic = FALSE");
                output.push_str(NEWLINE);
            }
            output.push_str(&format!(
                "{}\t{}\t{}\t{}",
                index + 1,
                Self::format_clock(&paragraph.start_time),
                Self::format_clock(&paragraph.end_time),
                strip_html_tags(&text).replace('\n', "|")
            ));
            output.push_str(NEWLINE);
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// Move the finished cue text into the paragraph it belongs to.
///
/// The C# reader builds the text in a `StringBuilder` and only assigns it when
/// the next cue line arrives, so the trailing line break it appends is trimmed
/// away here.
fn flush(cue: &mut Option<(TimeCode, TimeCode)>, text: &mut str, subtitle: &mut Subtitle) {
    if let Some((start, end)) = cue.take() {
        let paragraph_text = text.replace('|', "\n");
        let paragraph_text = paragraph_text.trim().to_string();
        subtitle
            .paragraphs
            .push(Paragraph::new(0, paragraph_text, start, end));
    }
}

/// Split a time into whole hours, minutes, seconds and milliseconds.
fn split_clock(time: &TimeCode) -> (i64, i64, i64, f64) {
    // TimeCode.TimeSpan rounds to a tick before the components are read.
    let total = (time.total_milliseconds().max(0.0) * 10_000.0).round() / 10_000.0;
    let total = total.trunc();
    let hours = (total / 3_600_000.0) as i64;
    let minutes = ((total / 60_000.0) as i64) % 60;
    let seconds = ((total / 1_000.0) as i64) % 60;
    let milliseconds = total - ((total / 1_000.0) as i64) as f64 * 1_000.0;
    (hours, minutes, seconds, milliseconds)
}

/// The C# `IsOnlyCharsOrWhiteSpace` over the time-code character set: digits,
/// `.`, `:`, `,` and white space.
fn text_is_only_time_code_characters(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ':' || c == ',' || c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn load(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        AvidDvd
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn the_csharp_comment_fixture_loads_with_line_breaks_and_numbers() {
        let source = "1\t00:00:01:00\t00:00:03:00\tsome text\nI see, on my way.|New line also.\n\n\
                      2\t00:00:11:18\t00:00:14:00\teven more text\nPanessa, why didn't they give them\nan escape route ?\n";
        let reloaded = load(source);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "some text\nI see, on my way.\nNew line also."
        );
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            3_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].text,
            "even more text\nPanessa, why didn't they give them\nan escape route ?"
        );
        assert_eq!(reloaded.paragraphs[1].number, 2);
    }

    #[test]
    fn the_fixture_detects_itself() {
        let lines = crate::text::split_lines("1\t00:00:01:00\t00:00:03:00\thello\nworld\n");
        assert!(AvidDvd.is_mine(&lines, "clip.txt"));
    }

    #[test]
    fn a_round_trip_keeps_times_text_and_the_blank_line() {
        let original = subtitle(&[
            ("Très bien\n第二行", 1_000.0, 3_000.0),
            ("مرحبا", 4_000.0, 6_500.0),
        ]);
        let text = AvidDvd
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(
            text.starts_with("1\t00:00:01:00\t00:00:03:00\tTrès bien|第二行\n\n"),
            "{text:?}"
        );
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Très bien\n第二行");
        assert_eq!(reloaded.paragraphs[1].text, "مرحبا");
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            4_000.0
        );
        assert_eq!(
            reloaded.paragraphs[1].end_time.total_milliseconds(),
            6_500.0
        );
    }

    #[test]
    fn italic_markers_wrap_and_unwrap_the_cue_text() {
        let original = subtitle(&[
            ("<i>whispered</i>", 1_000.0, 2_000.0),
            ("plain", 3_000.0, 4_000.0),
        ]);
        let text = AvidDvd
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(text.contains("$Italic = TRUE\n1\t"), "{text:?}");
        assert!(text.contains("\n$Italic = FALSE\n2\t"), "{text:?}");
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs[0].text, "<i>whispered</i>");
        assert_eq!(reloaded.paragraphs[1].text, "plain");
    }

    #[test]
    fn the_reader_accepts_any_spacing_and_case_in_the_italic_marker() {
        let text = load("$ ITALIC = true\n1\t00:00:01:00\t00:00:02:00\tsoft\n");
        assert_eq!(text.paragraphs[0].text, "<i>soft</i>");
    }

    #[test]
    fn an_unrelated_cue_list_is_not_claimed() {
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!AvidDvd.is_mine(&srt, "a.srt"));
        assert!(!AvidDvd.is_mine(&["garbage".to_string()], "a.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(AvidDvd.load_subtitle(&mut subtitle, &srt, "a.srt").is_err());
    }

    #[test]
    fn the_dost_and_scenarist_names_are_rejected() {
        let cue = vec!["1\t00:00:01:00\t00:00:02:00\thello".to_string()];
        assert!(!AvidDvd.is_mine(&cue, "a.dost"));
        let scenarist = vec![
            "0001       00:00:01:00       00:00:02:00       t01_v001c001_22_0001.bmp".to_string(),
            "1\t00:00:03:00\t00:00:04:00\thello".to_string(),
        ];
        assert!(!AvidDvd.is_mine(&scenarist, "a.sst"));
        assert!(AvidDvd.is_mine(&cue, "a.sst"));
    }
}
