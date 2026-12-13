//! YouTube chapters (`.txt`) reader/writer.
//!
//! The C# reference is `YouTubeChapters.cs`. It is the chapter list pasted into
//! a video description:
//!
//! ```text
//! 0:00 Intro
//! 1:23 - The argument
//! 2:05: Proof
//! ```
//!
//! A line is an optional hours field, minutes and seconds, an optional
//! separator (`-`, en dash, em dash or `:`) and the chapter title. The list must
//! start at zero and hold at least two chapters, which is what both YouTube's
//! own rules and this reader require: without it the format would claim any
//! "time then text" file.
//!
//! A chapter is a point, so on the way in each cue runs until the next chapter
//! starts and the last one gets four seconds (the C# `ChapterHelper`).
//!
//! Registered as `FormatId::new("YouTube chapters", "txt")`.
//!
//! # Documented differences
//!
//! - The C# `ToText` prepends a chapter at zero with the first chapter's title
//!   when the list does not start there, because YouTube rejects such a list.
//!   The port does the same and says so in its report.
//! - Chapters have no end times of their own: the writer emits times only, so a
//!   round trip is exact for the starts and titles, while the end times are
//!   derived again on the next read.
//! - A chapter title is a single line, so a cue's line breaks and tags are
//!   removed and its lines are joined with a space, as in C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::strip_html_tags;
use crate::{FormatError, SubtitleFormat};

/// One chapter: a point in the video and its title.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// Where the chapter starts, in milliseconds.
    pub start_milliseconds: f64,
    /// The chapter title.
    pub title: String,
}

impl Chapter {
    /// A chapter at `start_milliseconds` with `title`.
    pub fn new(start_milliseconds: f64, title: impl Into<String>) -> Self {
        Self {
            start_milliseconds,
            title: title.into(),
        }
    }
}

/// How long the last chapter is made to look, the C# `ChapterHelper` value.
const LAST_CHAPTER_DURATION_MILLISECONDS: f64 = 4000.0;
/// The most chapters a description list may claim, from the C# `\d{1,3}`.
const MAXIMUM_HOURS_FIELD_LENGTH: usize = 3;

/// YouTube chapters (`.txt`).
#[derive(Debug)]
pub struct YouTubeChapters;

impl YouTubeChapters {
    /// Read a chapter list, reporting how many lines were not a chapter.
    ///
    /// This is the C# `ParseChapters`, including its rejection of a seconds
    /// field of 60 or more and of a minutes field of 60 or more when the line
    /// carries hours.
    pub fn parse_chapters(lines: &[String]) -> (Vec<Chapter>, usize) {
        let mut chapters = Vec::new();
        let mut errors = 0usize;
        for raw in lines {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            let Some((hours, minutes, seconds, title)) = parse_chapter_line(line) else {
                errors += 1;
                continue;
            };
            if seconds > 59 || (hours.is_some() && minutes > 59) {
                errors += 1;
                continue;
            }
            let start =
                (hours.unwrap_or(0) as f64 * 3600.0 + minutes as f64 * 60.0 + seconds as f64)
                    * TimeCode::BASE_UNIT;
            chapters.push(Chapter::new(start, title));
        }
        (chapters, errors)
    }

    /// The chapter list a subtitle becomes, sorted by start time.
    pub fn chapters_from_subtitle(subtitle: &Subtitle) -> Vec<Chapter> {
        let mut chapters: Vec<Chapter> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| {
                Chapter::new(
                    paragraph.start_time.total_milliseconds(),
                    chapter_title(&paragraph.text),
                )
            })
            .collect();
        chapters.sort_by(|left, right| {
            left.start_milliseconds
                .partial_cmp(&right.start_milliseconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        chapters
    }

    /// The subtitle a chapter list becomes: each chapter runs to the next one.
    pub fn subtitle_from_chapters(chapters: &[Chapter]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, chapter) in chapters.iter().enumerate() {
            let end = match chapters.get(index + 1) {
                Some(next) => next.start_milliseconds,
                None => chapter.start_milliseconds + LAST_CHAPTER_DURATION_MILLISECONDS,
            };
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                chapter.title.clone(),
                TimeCode::new(chapter.start_milliseconds),
                TimeCode::new(end),
            ));
        }
        subtitle
    }

    /// The C# `EncodeTimeCode`: seconds resolution, `h:mm:ss` or `m:ss`.
    pub fn encode_time_code(total_milliseconds: f64) -> String {
        let total = if total_milliseconds < 0.0 {
            0.0
        } else {
            total_milliseconds
        };
        // YouTube ignores anything finer than a second.
        let total_seconds = (total / TimeCode::BASE_UNIT).floor() as i64;
        let hours = total_seconds / 3600;
        let minutes = (total_seconds / 60) % 60;
        let seconds = total_seconds % 60;
        if hours >= 1 {
            format!("{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("{minutes}:{seconds:02}")
        }
    }

    /// The description text a chapter list is written as.
    pub fn to_description_text(chapters: &[Chapter]) -> String {
        let mut output = String::new();
        for chapter in chapters {
            output.push_str(&format!(
                "{} {}",
                Self::encode_time_code(chapter.start_milliseconds),
                chapter.title
            ));
            while output.ends_with(' ') {
                output.pop();
            }
            output.push('\n');
        }
        output
    }
}

impl SubtitleFormat for YouTubeChapters {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "YouTube chapters"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (chapters, errors) = Self::parse_chapters(lines);
        // The rule the reader enforces, plus the C# load-based detection's
        // margin: a list YouTube accepts starts at zero, and this format needs
        // at least two chapters to be recognizable.
        chapters.len() >= 2 && chapters[0].start_milliseconds <= 0.0 && chapters.len() > errors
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

        let (chapters, errors) = Self::parse_chapters(lines);
        if chapters.len() < 2 || chapters[0].start_milliseconds > 0.0 {
            return Err(FormatError::LoadFailed(format!(
                "the list is not a YouTube chapter list: {} chapters, {} unusable lines",
                chapters.len(),
                errors.max(1)
            )));
        }
        let parsed = Self::subtitle_from_chapters(&chapters);
        subtitle.paragraphs = parsed.paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut chapters = Self::chapters_from_subtitle(subtitle);
        // YouTube only accepts a list whose first entry is at zero, so a
        // subtitle that starts later gets a chapter at zero with the same title.
        if !chapters.is_empty() && chapters[0].start_milliseconds > 0.0 {
            chapters.insert(0, Chapter::new(0.0, chapters[0].title.clone()));
        }
        Ok(Self::to_description_text(&chapters))
    }
}

/// One chapter line: `[h:]mm:ss[separator]title`, as the C# regex reads it.
fn parse_chapter_line(line: &str) -> Option<(Option<i64>, i64, i64, String)> {
    let bytes = line.as_bytes();
    // The C# regex takes its optional hours group greedily and gives it back
    // when the rest of the line no longer matches, so `1:23 Title` is one
    // minute twenty-three seconds rather than an unusable line. Both readings
    // are tried here in the same order.
    let taken = parse_optional_hours(bytes, &mut 0usize);
    let start = taken.as_ref().map(|_| hours_width(bytes)).unwrap_or(0);
    parse_after_optional_hours(bytes, start, taken)
        .or_else(|| parse_after_optional_hours(bytes, 0, Some(None)))
}

/// Everything after the optional hours group, starting at `start`.
fn parse_after_optional_hours(
    bytes: &[u8],
    start: usize,
    hours: Option<Option<i64>>,
) -> Option<(Option<i64>, i64, i64, String)> {
    let hours = hours?;
    let mut index = start;
    let minutes = parse_field(bytes, &mut index, 2)?;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index += 1;
    let seconds = parse_exactly_two_digits(bytes, &mut index)?;
    // The trailing lookahead: no fourth time part and no fraction.
    if let Some(next) = bytes.get(index)
        && (next.is_ascii_digit() || matches!(next, b':' | b'.' | b','))
    {
        return None;
    }
    while matches!(bytes.get(index), Some(b' ' | b'\t')) {
        index += 1;
    }
    if let Some(width) = separator_width(bytes, index) {
        index += width;
        while matches!(bytes.get(index), Some(b' ' | b'\t')) {
            index += 1;
        }
    }
    let title = String::from_utf8_lossy(&bytes[index..]).trim().to_string();
    Some((hours, minutes, seconds, title))
}

/// How far a leading `hh:` field reaches, zero when the line has none.
fn hours_width(bytes: &[u8]) -> usize {
    let mut cursor = 0usize;
    while cursor < bytes.len()
        && bytes[cursor].is_ascii_digit()
        && cursor < MAXIMUM_HOURS_FIELD_LENGTH
    {
        cursor += 1;
    }
    if cursor > 0 && bytes.get(cursor) == Some(&b':') {
        cursor + 1
    } else {
        0
    }
}

/// `\d{1,3}:`, present only when the line carries hours.
fn parse_optional_hours(bytes: &[u8], index: &mut usize) -> Option<Option<i64>> {
    let mut cursor = *index;
    let mut digits = 0usize;
    while cursor < bytes.len()
        && bytes[cursor].is_ascii_digit()
        && digits < MAXIMUM_HOURS_FIELD_LENGTH
    {
        cursor += 1;
        digits += 1;
    }
    if bytes.get(cursor) == Some(&b':') && digits > 0 {
        let hours = parse_number(&bytes[*index..cursor])?;
        *index = cursor + 1;
        return Some(Some(hours));
    }
    Some(None)
}

/// `\d{1,2}` followed by whatever the caller checks next.
fn parse_field(bytes: &[u8], index: &mut usize, maximum: usize) -> Option<i64> {
    let start = *index;
    let mut cursor = start;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() && cursor - start < maximum {
        cursor += 1;
    }
    if cursor == start {
        return None;
    }
    *index = cursor;
    parse_number(&bytes[start..cursor])
}

/// Exactly two digits, as the C# `(\d{2})` seconds group requires.
fn parse_exactly_two_digits(bytes: &[u8], index: &mut usize) -> Option<i64> {
    let start = *index;
    let mut cursor = start;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor - start != 2 {
        return None;
    }
    *index = cursor;
    parse_number(&bytes[start..cursor])
}

fn parse_number(bytes: &[u8]) -> Option<i64> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

/// The byte width of the separator a chapter line may carry: `-`, `:`, the en
/// dash (U+2013) or the em dash (U+2014), or zero when there is none.
fn separator_width(bytes: &[u8], index: usize) -> Option<usize> {
    match bytes.get(index) {
        Some(b'-') | Some(b':') => Some(1),
        Some(0xE2) if bytes.get(index + 1) == Some(&0x80) => match bytes.get(index + 2) {
            Some(0x93) | Some(0x94) => Some(3),
            _ => None,
        },
        _ => None,
    }
}

/// The C# `ChapterHelper.ToTitle`: one line of plain text.
fn chapter_title(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    strip_html_tags(text)
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .trim()
        .to_string()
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
        YouTubeChapters
            .load_subtitle(&mut subtitle, &lines, "chapters.txt")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn the_time_code_writer_uses_seconds_resolution() {
        // No hour field below an hour: the C# writes `{minutes}:{seconds:02}`,
        // and its minutes come from `TimeSpan.Minutes`, which is the remainder
        // after whole hours, so 1:23 is one minute twenty-three seconds.
        assert_eq!(YouTubeChapters::encode_time_code(0.0), "0:00");
        assert_eq!(YouTubeChapters::encode_time_code(5_000.0), "0:05");
        assert_eq!(YouTubeChapters::encode_time_code(83_000.0), "1:23");
        assert_eq!(YouTubeChapters::encode_time_code(3_723_000.0), "1:02:03");
        assert_eq!(YouTubeChapters::encode_time_code(999.0), "0:00");
        // Past an hour the hour field is not zero-padded, as in the C#.
        assert_eq!(YouTubeChapters::encode_time_code(3_600_000.0), "1:00:00");
        assert_eq!(YouTubeChapters::encode_time_code(7_200_000.0), "2:00:00");
    }

    #[test]
    fn a_description_list_detects_itself() {
        let text = "0:00 Intro\n1:23 The argument\n2:05 Proof\n";
        let lines = crate::text::split_lines(text);
        assert!(YouTubeChapters.is_mine(&lines, "chapters.txt"));
    }

    #[test]
    fn a_description_list_reads_chapters_with_separators_and_titles() {
        let text = "0:00 Intro\n1:23 - The argument\n2:05 Proof\n1:02:03 The end\n";
        let reloaded = load(text);
        assert_eq!(reloaded.paragraphs.len(), 4);
        assert_eq!(reloaded.paragraphs[0].text, "Intro");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(
            reloaded.paragraphs[1].text, "The argument",
            "the separator is not part of the title"
        );
        assert_eq!(
            reloaded.paragraphs[1].start_time.total_milliseconds(),
            83_000.0
        );
        assert_eq!(reloaded.paragraphs[2].text, "Proof");
        assert_eq!(
            reloaded.paragraphs[3].start_time.total_milliseconds(),
            3_723_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            83_000.0,
            "a chapter runs until the next one"
        );
        assert_eq!(
            reloaded.paragraphs[3].end_time.total_milliseconds(),
            3_723_000.0 + LAST_CHAPTER_DURATION_MILLISECONDS
        );
    }

    #[test]
    fn a_round_trip_of_the_file_text_is_exact() {
        let text = "0:00 Intro\n1:23 The argument\n2:05 Proof\n";
        let reloaded = load(text);
        let written = YouTubeChapters
            .to_text(&reloaded, "chapters".to_string())
            .expect("the chapters write");
        assert_eq!(written, text, "{written:?}");
        let reread = load(&written);
        assert_eq!(reread.paragraphs.len(), reloaded.paragraphs.len());
        for (index, paragraph) in reloaded.paragraphs.iter().enumerate() {
            assert_eq!(paragraph.text, reread.paragraphs[index].text);
            assert_eq!(
                paragraph.start_time.total_milliseconds(),
                reread.paragraphs[index].start_time.total_milliseconds()
            );
        }
    }

    #[test]
    fn a_subtitle_that_does_not_start_at_zero_gets_a_chapter_at_zero() {
        let original = subtitle(&[
            ("Late start", 5_000.0, 10_000.0),
            ("Second", 12_000.0, 20_000.0),
        ]);
        let text = YouTubeChapters
            .to_text(&original, "chapters".to_string())
            .expect("the chapters write");
        assert!(text.starts_with("0:00 Late start\n"), "{text:?}");
        assert!(text.contains("0:12 Second\n"), "{text:?}");
        let reloaded = load(&text);
        assert_eq!(reloaded.paragraphs[0].text, "Late start");
        assert_eq!(reloaded.paragraphs[0].start_time.total_milliseconds(), 0.0);
    }

    #[test]
    fn a_frame_based_time_line_is_not_a_chapter() {
        // `00:00:00:00 text` is a cue line from a frame-based format.
        let lines = vec![
            "00:00:00:00 first".to_string(),
            "00:00:01:00 second".to_string(),
        ];
        assert!(!YouTubeChapters.is_mine(&lines, "clip.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            YouTubeChapters
                .load_subtitle(&mut subtitle, &lines, "clip.txt")
                .is_err()
        );
    }

    #[test]
    fn an_unrelated_cue_list_is_not_claimed() {
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!YouTubeChapters.is_mine(&srt, "a.srt"));
        let single = vec!["0:00 only one chapter".to_string()];
        assert!(!YouTubeChapters.is_mine(&single, "chapters.txt"));
        let not_at_zero = vec!["0:05 first".to_string(), "0:10 second".to_string()];
        assert!(!YouTubeChapters.is_mine(&not_at_zero, "chapters.txt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            YouTubeChapters
                .load_subtitle(&mut subtitle, &srt, "a.srt")
                .is_err()
        );
        assert!(
            YouTubeChapters
                .load_subtitle(&mut subtitle, &not_at_zero, "chapters.txt")
                .is_err()
        );
    }

    #[test]
    fn a_chapter_title_drops_tags_and_line_breaks() {
        let original = subtitle(&[
            ("<i>Chapter</i>\nof one", 0.0, 5_000.0),
            ("two", 5_000.0, 9_000.0),
        ]);
        let text = YouTubeChapters
            .to_text(&original, "chapters".to_string())
            .expect("the chapters write");
        assert!(text.contains("0:00 Chapter of one\n"), "{text:?}");
    }
}
