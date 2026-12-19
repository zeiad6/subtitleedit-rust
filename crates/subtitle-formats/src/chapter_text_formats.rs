//! Chapter and label text formats: Audacity labels, FFmpeg metadata chapters
//! and OGM chapters.
//!
//! The C# references are `SubtitleFormats/AudacityLabels.cs`,
//! `SubtitleFormats/FfmpegMetadataChapters.cs` and
//! `SubtitleFormats/OgmChapters.cs`. The chapter model they share is
//! `ContainerFormats/Chapters/Chapter.cs` and the conversions are
//! `ContainerFormats/Chapters/ChapterHelper.cs`; this module reuses
//! [`crate::matroska_chapters::Chapter`] as that model.
//!
//! A chapter is a point, not a cue: none of these formats stores an end time
//! that means anything. On the way in each chapter runs until the next one
//! starts and the last one gets four seconds, exactly as
//! `ChapterHelper.ToSubtitle` does (see
//! `subtitle_from_chapters` and `LAST_CHAPTER_DURATION_MILLISECONDS`).
//!
//! | format | C# `Name` | C# `Extension` | detected by |
//! | --- | --- | --- | --- |
//! | [`AudacityLabels`] | `Audacity labels` | `.txt` | three tab-separated fields, the first two numeric |
//! | [`FfmpegMetadataChapters`] | `FFmpeg metadata chapters` | `.ffmeta` | line 0 starts with `;FFMETADATA1` |
//! | [`OgmChapters`] | `OGM Chapters` | `.txt` | `CHAPTERn=hh:mm:ss.mmm` lines |
//!
//! The Rust [`SubtitleFormat`] trait reports one extension, so the C#
//! `AlternateExtensions` of the FFmpeg format (`.txt` and `.ini`) have no
//! counterpart here: [`FfmpegMetadataChapters`] reports `ffmeta`, and the two
//! `.txt` formats are told apart by content.
//!
//! # Compatibility notes
//!
//! - Detection is the C# base `SubtitleFormat.IsMine`, which loads the file and
//!   answers `subtitle.Paragraphs.Count > _errorCount`. The Rust trait carries
//!   no error count, so each parser here returns its unusable-line count next
//!   to the paragraphs and [`is_mine`](SubtitleFormat::is_mine) applies the
//!   same comparison. A file therefore has to yield *more* usable lines than
//!   unusable ones, not merely one usable line.
//! - [`load_subtitle`](SubtitleFormat::load_subtitle) returns
//!   [`FormatError::LoadFailed`] when the file yields no paragraph at all. The
//!   C# only raises `_errorCount`, which the trait cannot carry; a partly
//!   readable file still loads, as in C#.
//! - The C# `AudacityLabels.LoadSubtitle` appends to the subtitle it is handed;
//!   all three loaders here clear `paragraphs` first, so a load is idempotent.
//! - Audacity: a file ending in a line break produces a final empty line in C#
//!   `SplitToLines` and in [`crate::text::split_lines`]. That empty line counts
//!   as one more error, which matters only to detection: `n` labels followed by
//!   the empty line are detected only when `n > 1`.
//! - Audacity: the C# numeric test is
//!   `double.TryParse(..., NumberStyles.AllowDecimalPoint, InvariantCulture)`,
//!   which accepts `1`, `.5` and `5.` and rejects signs, white space, exponents
//!   and overflow. `parse_decimal_with_point_only` implements that grammar
//!   instead of `f64::from_str`, which would also accept `inf`, `NaN` and
//!   `1e3`.
//! - Audacity writer: the C# replaces only `Environment.NewLine` with a space;
//!   the port folds CRLF, LF and CR, so a cue with mixed line breaks cannot
//!   write a second label line. Seconds are written with `{:.6}`, the same
//!   fixed six-decimal form as the C# `"0.000000"` format.
//! - FFmpeg: `TIMEBASE` is kept as a numerator/denominator pair and `START` is
//!   converted with `ticks * numerator * 1000 / denominator`, as in C#. A
//!   non-finite `START` is dropped, leaving the chapter incomplete, because an
//!   infinite start has no integer `START=` to be written back.
//! - FFmpeg: the header check strips a leading U+FEFF and surrounding white
//!   space from line 0 and then compares case-insensitively as a *prefix*, so
//!   `;FFMETADATA1` with trailing text still matches, as in C#.
//! - FFmpeg writer: `START`/`END` are `(long)Math.Round(Math.Max(0, value))` -
//!   ties to even, negative clamped to zero. The Rust cast saturates at
//!   `i64::MAX`, where the C# cast of an out-of-range double is undefined.
//! - OGM: the C# regexes use `\d`, which matches Unicode decimal digits, and
//!   `int.Parse` accepts them; [`OgmChapters`] matches ASCII digits only.
//! - OGM: a name line applies to the most recently created paragraph, not to
//!   the paragraph above it, so a `CHAPTER01NAME=` line after a second time
//!   line renames the second chapter. A name line before any time line is an
//!   error.
//! - OGM writer: the C# `TimeCode.ToString()` prefixes one sign to a negative
//!   time (`-00:00:05.500`) and returns `00:00:00,000` past
//!   `TimeCode.MaxSupportedTotalMilliseconds` (`9999:59:59.999`). The port
//!   clamps a negative start to zero, zeroes times past that same limit, and
//!   also zeroes a non-finite start where C# would throw. Hours up to 9999
//!   keep the C# `TimeSpan` rendering.
//! - OGM writer: `Environment.NewLine` is replaced with a space; the port also
//!   folds CR and CRLF, as in Audacity above.
//! - The three formats are registered after the existing `.txt` cue readers so
//!   those keep the writer that Save As and CLI extension lookup resolve to.
//!   [`FfmpegMetadataChapters`] reports its own `.ffmeta` extension.

use core::{Paragraph, Subtitle, TimeCode};

use crate::scc_html::remove_html_tags;
use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

pub use crate::matroska_chapters::Chapter;

/// How long the final chapter is made to look when nothing says where it ends -
/// the C# `ChapterHelper.LastChapterDurationMilliseconds`.
const LAST_CHAPTER_DURATION_MILLISECONDS: f64 = 4000.0;

/// The largest time the C# `TimeCode.TimeSpan` keeps before it returns an
/// empty span - `TimeCode.MaxSupportedTotalMilliseconds` (9999:59:59.999).
const MAX_SUPPORTED_TOTAL_MILLISECONDS: f64 = 35_999_999_999.0;

/// The plain single-line title form `ChapterHelper.ToTitle` writes.
///
/// `HtmlUtil.RemoveHtmlTags(text, true)` strips HTML and SSA tags, then CRLF,
/// LF and CR each become a space and the result is trimmed. The C# returns an
/// empty string for an empty input; a whitespace-only input trims to empty the
/// same way.
pub(crate) fn to_title(text: &str) -> String {
    remove_html_tags(text, true)
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .trim()
        .to_string()
}
/// Sort chapters by start time, stable like the C# `OrderBy`.
///
/// A non-finite start compares equal to everything, so it keeps its place
/// instead of panicking the way `partial_cmp().unwrap()` would.
pub(crate) fn sort_chapters(chapters: &mut [Chapter]) {
    chapters.sort_by(|left, right| {
        left.start_milliseconds
            .partial_cmp(&right.start_milliseconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// The end time of the chapter at `index`: the next start, or four seconds
/// after the last chapter - the C# `ChapterHelper.GetEndMilliseconds`.
pub(crate) fn chapter_end_milliseconds(chapters: &[Chapter], index: usize) -> f64 {
    chapters.get(index + 1).map_or(
        chapters[index].start_milliseconds + LAST_CHAPTER_DURATION_MILLISECONDS,
        |next| next.start_milliseconds,
    )
}

/// The chapter list a subtitle becomes, sorted by start time - the C#
/// `ChapterHelper.FromSubtitle`.
pub(crate) fn chapters_from_subtitle(subtitle: &Subtitle) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = subtitle
        .paragraphs
        .iter()
        .map(|paragraph| {
            Chapter::new(
                paragraph.start_time.total_milliseconds(),
                to_title(&paragraph.text),
            )
        })
        .collect();
    sort_chapters(&mut chapters);
    chapters
}

/// The subtitle a chapter list becomes - the C# `ChapterHelper.ToSubtitle`.
fn subtitle_from_chapters(chapters: &[Chapter]) -> Subtitle {
    let mut chapters = chapters.to_vec();
    sort_chapters(&mut chapters);
    let mut subtitle = Subtitle::empty();
    for (index, chapter) in chapters.iter().enumerate() {
        subtitle.paragraphs.push(Paragraph::new(
            index as i32 + 1,
            chapter.title.clone(),
            TimeCode::new(chapter.start_milliseconds),
            TimeCode::new(chapter_end_milliseconds(&chapters, index)),
        ));
    }
    subtitle
}

/// Renumber paragraphs from one, the C# `Subtitle.Renumber`.
pub(crate) fn renumber(paragraphs: &mut [Paragraph]) {
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// Parse a number with the C# `NumberStyles.AllowDecimalPoint` grammar.
/// That style allows digits and at most one decimal point, so `1`, `.5` and
/// `5.` are numbers while `+1`, ` 1`, `1e3`, `1,5` and an overflowing literal
/// are not. `f64::from_str` alone is too permissive (`NaN`, `inf`, `1e3`), so
/// the grammar is checked first and the result must be finite.
pub(crate) fn parse_decimal_with_point_only(value: &str) -> Option<f64> {
    let mut digits = 0usize;
    let mut points = 0usize;
    for character in value.chars() {
        match character {
            '0'..='9' => digits += 1,
            '.' => {
                points += 1;
                if points > 1 {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if digits == 0 {
        return None;
    }
    let parsed = value.parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

/// Audacity labels (`.txt`).
///
/// Each line is a start time in seconds, an end time in seconds and a label,
/// separated by tab characters (shown as `\t` here):
///
/// ```text
/// 0.000000\t2.500000\tIntro
/// 2.500000\t9.000000\tThe argument
/// ```
///
/// The C# reference is `SubtitleFormats/AudacityLabels.cs`.
#[derive(Debug)]
pub struct AudacityLabels;

impl AudacityLabels {
    /// Parse every line, reporting how many were not a label - the C#
    /// `_errorCount`.
    ///
    /// A line is a label only when it has exactly three tab-separated fields
    /// and the first two are numbers in the C# `AllowDecimalPoint` style.
    /// Seconds become milliseconds with `TimeCode.BaseUnit`; the third field is
    /// the text verbatim, tags and all, because the C# reader keeps it.
    pub fn parse_lines(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        for line in lines {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                [start, end, text] => match (
                    parse_decimal_with_point_only(start),
                    parse_decimal_with_point_only(end),
                ) {
                    (Some(start), Some(end)) => paragraphs.push(Paragraph::new(
                        0,
                        *text,
                        TimeCode::new(start * TimeCode::BASE_UNIT),
                        TimeCode::new(end * TimeCode::BASE_UNIT),
                    )),
                    _ => errors += 1,
                },
                _ => errors += 1,
            }
        }
        renumber(&mut paragraphs);
        (paragraphs, errors)
    }

    /// The C# `EncodeTimeCode`: total seconds with six decimals.
    fn encode_time_code(time: TimeCode) -> String {
        format!("{:.6}", time.total_seconds())
    }
}

impl SubtitleFormat for AudacityLabels {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Audacity labels"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = Self::parse_lines(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = Self::parse_lines(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Audacity label line: {errors} unusable line(s)"
            )));
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for paragraph in &subtitle.paragraphs {
            let text = remove_html_tags(&paragraph.text, true)
                .replace("\r\n", " ")
                .replace(['\n', '\r'], " ")
                .replace('\t', " ");
            output.push_str(&Self::encode_time_code(paragraph.start_time));
            output.push('\t');
            output.push_str(&Self::encode_time_code(paragraph.end_time));
            output.push('\t');
            output.push_str(&text);
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// FFmpeg metadata chapters (`.ffmeta`).
///
/// This is the `;FFMETADATA1` document `ffmpeg -i video -f ffmetadata` writes
/// and `-map_metadata` reads back:
///
/// ```text
/// ;FFMETADATA1
///
/// [CHAPTER]
/// TIMEBASE=1/1000
/// START=0
/// END=5000
/// title=Intro
/// ```
///
/// The C# reference is `SubtitleFormats/FfmpegMetadataChapters.cs`.
#[derive(Debug)]
pub struct FfmpegMetadataChapters;

impl FfmpegMetadataChapters {
    /// The magic first line of an ffmetadata file - the C# `Header`.
    pub const HEADER: &str = ";FFMETADATA1";

    /// The time base the writer emits, so `START`/`END` are plain
    /// milliseconds - the C# `TimeBase`.
    const TIME_BASE: &str = "1/1000";

    /// Parse the `[CHAPTER]` sections of an ffmetadata file - the C#
    /// `ParseChapters`.
    ///
    /// `[CHAPTER]` starts a chapter (case-insensitively), any other `[...]`
    /// section ends the current one, and `;`/`#` lines are comments. A
    /// `key=value` pair sets `TIMEBASE`, `START` or `title`; a chapter is kept
    /// only when it has a `START`, and it takes its title from the last
    /// `title=` line before the section ends.
    ///
    /// `TIMEBASE=num/den` is kept as a fraction: `START` ticks become
    /// `ticks * num * 1000 / den` milliseconds. Folding the fraction into one
    /// multiplier first would turn a whole number of milliseconds into
    /// `12500.000000000002`, which is why the C# keeps the two halves.
    pub fn parse_chapters(lines: &[String]) -> Vec<Chapter> {
        let mut chapters = Vec::new();
        let mut in_chapter = false;
        let mut time_base_numerator = 1.0_f64;
        let mut time_base_denominator = 1.0_f64;
        let mut start: Option<f64> = None;
        let mut title = String::new();

        for raw_line in lines {
            let line = raw_line.trim();

            if line.eq_ignore_ascii_case("[CHAPTER]") {
                add_if_complete(&mut chapters, start, &title);
                in_chapter = true;
                time_base_numerator = 1.0;
                time_base_denominator = 1.0;
                start = None;
                title.clear();
                continue;
            }

            if line.starts_with('[') {
                // Any other section ([STREAM], [FORMAT], ...) ends the chapter
                // being read, exactly as in the C#.
                add_if_complete(&mut chapters, start, &title);
                in_chapter = false;
                start = None;
                title.clear();
                continue;
            }

            if !in_chapter || line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }

            let Some(index) = line.find('=') else {
                continue;
            };
            if index < 1 {
                continue;
            }

            let key = line[..index].trim();
            let value = line[index + 1..].trim();

            if key.eq_ignore_ascii_case("TIMEBASE") {
                parse_time_base(value, &mut time_base_numerator, &mut time_base_denominator);
            } else if key.eq_ignore_ascii_case("START") {
                if let Some(ticks) = parse_ffmpeg_float(value) {
                    let milliseconds =
                        ticks * time_base_numerator * TimeCode::BASE_UNIT / time_base_denominator;
                    // Hardening: a non-finite chapter time has no integer
                    // START to be written back, so the chapter stays
                    // incomplete instead of carrying NaN or infinity.
                    if milliseconds.is_finite() {
                        start = Some(milliseconds);
                    }
                }
            } else if key.eq_ignore_ascii_case("title") {
                title = Self::unescape(value);
            }
        }

        add_if_complete(&mut chapters, start, &title);
        chapters
    }

    /// Write chapters as an ffmetadata document - the C#
    /// `ToFfmpegMetadata(IList<Chapter>)`.
    pub fn to_ffmpeg_metadata(chapters: &[Chapter]) -> String {
        Self::to_ffmpeg_metadata_with_duration(chapters, 0.0)
    }

    /// Write chapters for a video `duration_milliseconds` long - the C#
    /// `ToFfmpegMetadata(IList<Chapter>, double)`.
    ///
    /// A duration of zero or less means "unknown" and is ignored. With a known
    /// duration, chapters starting at or after the end are left out and the
    /// last chapter ends at the video's end, so no chapter claims time past the
    /// file - older ffmpeg versions stretched the container to such an end.
    pub fn to_ffmpeg_metadata_with_duration(
        chapters: &[Chapter],
        duration_milliseconds: f64,
    ) -> String {
        let filtered: Vec<Chapter>;
        let chapters: &[Chapter] = if duration_milliseconds > 0.0 {
            filtered = chapters
                .iter()
                .filter(|chapter| chapter.start_milliseconds < duration_milliseconds)
                .cloned()
                .collect();
            &filtered
        } else {
            chapters
        };

        let mut output = String::new();
        output.push_str(Self::HEADER);
        output.push_str(NEWLINE);

        for (index, chapter) in chapters.iter().enumerate() {
            let mut end = chapter_end_milliseconds(chapters, index);
            if duration_milliseconds > 0.0
                && (index == chapters.len() - 1 || end > duration_milliseconds)
            {
                end = duration_milliseconds;
            }

            // The C# AppendLine() before "[CHAPTER]" is the blank line that
            // separates the blocks.
            output.push_str(NEWLINE);
            output.push_str("[CHAPTER]");
            output.push_str(NEWLINE);
            output.push_str("TIMEBASE=");
            output.push_str(Self::TIME_BASE);
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "START={}",
                round_milliseconds(chapter.start_milliseconds)
            ));
            output.push_str(NEWLINE);
            output.push_str(&format!("END={}", round_milliseconds(end)));
            output.push_str(NEWLINE);
            output.push_str("title=");
            output.push_str(&Self::escape(&chapter.title));
            output.push_str(NEWLINE);
        }

        output
    }

    /// Escape a title for an ffmetadata value - the C# `Escape`.
    ///
    /// `=`, `;`, `#` and `\` are special and get a backslash; LF becomes a
    /// space and CR is dropped because the LF of a CRLF carries the escape on
    /// its own.
    pub(crate) fn escape(text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut output = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                '=' | ';' | '#' | '\\' => {
                    output.push('\\');
                    output.push(character);
                }
                '\r' => {}
                '\n' => output.push(' '),
                _ => output.push(character),
            }
        }
        output
    }

    /// Undo [`escape`](Self::escape) - the C# `Unescape`.
    ///
    /// A backslash escapes the next character, whatever it is; a trailing
    /// backslash with nothing after it stays as it is, as in C#.
    pub(crate) fn unescape(text: &str) -> String {
        if text.is_empty() || !text.contains('\\') {
            return text.to_string();
        }
        let mut output = String::with_capacity(text.len());
        let mut characters = text.chars();
        while let Some(character) = characters.next() {
            if character == '\\' {
                match characters.next() {
                    Some(escaped) => output.push(escaped),
                    None => output.push('\\'),
                }
            } else {
                output.push(character);
            }
        }
        output
    }

    /// Whether line 0 is the `;FFMETADATA1` header.
    ///
    /// A leading U+FEFF and surrounding white space are stripped first, then
    /// the comparison is case-insensitive and prefix-only, as in C#.
    fn has_header(lines: &[String]) -> bool {
        let Some(first) = lines.first() else {
            return false;
        };
        let first = first.trim_start_matches('\u{feff}').trim();
        first
            .get(..Self::HEADER.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(Self::HEADER))
    }
}

impl SubtitleFormat for FfmpegMetadataChapters {
    fn extension(&self) -> &str {
        "ffmeta"
    }

    fn name(&self) -> &str {
        "FFmpeg metadata chapters"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        Self::has_header(lines) && !Self::parse_chapters(lines).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        if !Self::has_header(lines) {
            return Err(FormatError::LoadFailed(format!(
                "the file does not start with the {} header",
                Self::HEADER
            )));
        }
        let chapters = Self::parse_chapters(lines);
        if chapters.is_empty() {
            return Err(FormatError::LoadFailed(
                "no [CHAPTER] block has a START time".to_string(),
            ));
        }
        subtitle.paragraphs = subtitle_from_chapters(&chapters).paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(Self::to_ffmpeg_metadata(&chapters_from_subtitle(subtitle)))
    }
}

/// Add a chapter when its `START` was seen - the C# `AddIfComplete`.
fn add_if_complete(chapters: &mut Vec<Chapter>, start: Option<f64>, title: &str) {
    if let Some(start) = start {
        chapters.push(Chapter::new(start, title));
    }
}

/// Parse a number the way the C# `double.TryParse(..., NumberStyles.Float,
/// InvariantCulture)` does, minus the non-finite values.
fn parse_ffmpeg_float(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|parsed| parsed.is_finite())
}

/// Read a `TIMEBASE=num/den` value, leaving the fraction unevaluated - the C#
/// `ParseTimeBase`.
///
/// A single positive number is a numerator over one. An unusable value leaves
/// the previous time base in place, which starts at `1/1`.
fn parse_time_base(value: &str, numerator: &mut f64, denominator: &mut f64) {
    let parts: Vec<&str> = value.split('/').collect();
    if parts.len() == 2
        && let (Some(num), Some(den)) = (parse_ffmpeg_float(parts[0]), parse_ffmpeg_float(parts[1]))
        && num > 0.0
        && den > 0.0
    {
        *numerator = num;
        *denominator = den;
        return;
    }
    if let Some(single) = parse_ffmpeg_float(value)
        && single > 0.0
    {
        *numerator = single;
        *denominator = 1.0;
    }
}

/// `(long)Math.Round(Math.Max(0, value))`: clamp negatives to zero, round ties
/// to even, and saturate instead of the C# cast's undefined overflow.
fn round_milliseconds(value: f64) -> i64 {
    let clamped = if value > 0.0 { value } else { 0.0 };
    clamped.round_ties_even() as i64
}

/// OGM chapters (`.txt`).
///
/// A chapter is a time line and an optional name line:
///
/// ```text
/// CHAPTER01=00:00:00.000
/// CHAPTER01NAME=Intro
/// ```
///
/// The C# reference is `SubtitleFormats/OgmChapters.cs`.
#[derive(Debug)]
pub struct OgmChapters;

impl OgmChapters {
    /// Parse every line, reporting how many `CHAPTER*` lines were unusable -
    /// the C# `_errorCount`.
    ///
    /// Lines that do not start with `CHAPTER` are ignored without counting as
    /// errors, as in C#. A time line creates a paragraph that runs four seconds
    /// from its start; a name line renames the most recently created paragraph.
    /// A `CHAPTER*` line that is neither is an error.
    pub fn parse_lines(lines: &[String]) -> (Vec<Paragraph>, usize) {
        let mut paragraphs = Vec::new();
        let mut errors = 0usize;
        let mut current: Option<usize> = None;

        for raw_line in lines {
            let line = raw_line.trim();
            if !line.starts_with("CHAPTER") {
                continue;
            }

            if is_time_code_line(line) {
                // The C# splits the *raw* line, so trailing white space lands
                // in the last time field and is trimmed away by int.Parse.
                let mut fields = raw_line.split('=');
                let (Some(_), Some(time)) = (fields.next(), fields.next()) else {
                    continue;
                };
                if fields.next().is_some() {
                    continue;
                }
                if let Some(start) = decode_time_code(time) {
                    paragraphs.push(Paragraph::new(
                        0,
                        String::new(),
                        TimeCode::new(start),
                        TimeCode::new(start + LAST_CHAPTER_DURATION_MILLISECONDS),
                    ));
                    current = Some(paragraphs.len() - 1);
                }
            } else if is_name_line(line) {
                match current {
                    Some(index) => {
                        if let Some((_, text)) = line.split_once('=') {
                            paragraphs[index].text = text.trim().to_string();
                        }
                    }
                    None => errors += 1,
                }
            } else {
                errors += 1;
            }
        }

        renumber(&mut paragraphs);
        (paragraphs, errors)
    }

    /// The C# `EncodeTimeCode`: `hh:mm:ss.mmm`, the `TimeCode.ToString()` form
    /// with the comma replaced by a dot.
    ///
    /// Only whole milliseconds are kept, as in the C# `TimeSpan` components. A
    /// non-positive, non-finite or past-limit time becomes zero (see the module
    /// notes); hours up to 9999 are not clamped, matching the C# `TimeSpan`.
    pub fn encode_time_code(total_milliseconds: f64) -> String {
        let total = if total_milliseconds.is_finite()
            && total_milliseconds > 0.0
            && total_milliseconds <= MAX_SUPPORTED_TOTAL_MILLISECONDS
        {
            total_milliseconds.trunc()
        } else {
            0.0
        };
        let total = total as i64;
        let hours = total / 3_600_000;
        let minutes = total / 60_000 % 60;
        let seconds = total / 1000 % 60;
        let milliseconds = total % 1000;
        format!("{hours:02}:{minutes:02}:{seconds:02}.{milliseconds:03}")
    }
}

impl SubtitleFormat for OgmChapters {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "OGM Chapters"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let (paragraphs, errors) = Self::parse_lines(lines);
        paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let (paragraphs, errors) = Self::parse_lines(lines);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no OGM chapter time line: {errors} unusable line(s)"
            )));
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = index + 1;
            let text = remove_html_tags(&paragraph.text, true)
                .replace("\r\n", " ")
                .replace(['\n', '\r'], " ");
            output.push_str(&format!(
                "CHAPTER{number:02}={}",
                Self::encode_time_code(paragraph.start_time.total_milliseconds())
            ));
            output.push_str(NEWLINE);
            output.push_str(&format!("CHAPTER{number:02}NAME={text}"));
            output.push_str(NEWLINE);
        }
        Ok(output)
    }
}

/// Whether a trimmed line matches the C# `^CHAPTER\d+=\d\d:\d\d:\d\d[.,]\d\d\d$`.
///
/// The digits are ASCII only; the C# `\d` would also take Unicode decimal
/// digits (see the module notes).
fn is_time_code_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("CHAPTER") else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return false;
    }
    let Some(time) = rest.get(digits..).and_then(|rest| rest.strip_prefix('=')) else {
        return false;
    };
    let bytes = time.as_bytes();
    bytes.len() == 12
        && bytes[2] == b':'
        && bytes[5] == b':'
        && matches!(bytes[8], b'.' | b',')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 2 | 5 | 8) || byte.is_ascii_digit())
}

/// Whether a trimmed line matches the C# `^CHAPTER\d+NAME=[^\r\n]+$`.
fn is_name_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("CHAPTER") else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0
        && rest
            .get(digits..)
            .and_then(|rest| rest.strip_prefix("NAME="))
            .is_some_and(|name| !name.is_empty())
}

/// Decode the `hh:mm:ss.mmm` field of an OGM time line - the C#
/// `DecodeTimeCodeMsFourParts`.
///
/// The C# does no range checking: `00:99:99.999` is accepted and carries into
/// the next minute, second and millisecond.
fn decode_time_code(time: &str) -> Option<f64> {
    let parts: Vec<&str> = time
        .split([':', '.', ','])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours = parts[0].trim().parse::<i32>().ok()?;
    let minutes = parts[1].trim().parse::<i32>().ok()?;
    let seconds = parts[2].trim().parse::<i32>().ok()?;
    let milliseconds = parts[3].trim().parse::<i32>().ok()?;
    Some(
        hours as f64 * 3_600_000.0
            + minutes as f64 * 60_000.0
            + seconds as f64 * TimeCode::BASE_UNIT
            + milliseconds as f64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines a caller gets from [`crate::text::split_lines`], including the
    /// trailing empty line a final line break produces.
    fn lines(text: &str) -> Vec<String> {
        crate::text::split_lines(text)
    }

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

    #[test]
    fn audacity_labels_are_detected_by_three_numeric_columns() {
        let format = AudacityLabels;
        assert_eq!(format.extension(), "txt");
        assert_eq!(format.name(), "Audacity labels");

        let source = lines("0.000000\t2.500000\tIntro\n5.000000\t7.250000\tSecond\n");
        assert!(format.is_mine(&source, "labels.txt"));

        let mut parsed = Subtitle::empty();
        format
            .load_subtitle(&mut parsed, &source, "labels.txt")
            .expect("the labels load");
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(parsed.paragraphs[1].start_time.total_milliseconds(), 5000.0);
        assert_eq!(parsed.paragraphs[1].end_time.total_milliseconds(), 7250.0);
        assert_eq!(parsed.paragraphs[1].text, "Second");

        assert!(!format.is_mine(&lines("1\t2\n"), "two-fields.txt"));
        assert!(!format.is_mine(&lines("1,5\t2,5\tComma decimals\n"), "comma.txt"));
        assert!(!format.is_mine(&lines("Just prose without columns\n"), "prose.txt"));
    }

    #[test]
    fn audacity_detection_needs_more_labels_than_errors() {
        // The C# detection is `paragraphs.Count > _errorCount`, and a file
        // ending in a line break leaves one empty line behind, which Audacity
        // counts as an error.
        let one_with_trailing_blank = lines("1.0\t2.0\tOnly label\n");
        assert_eq!(one_with_trailing_blank.len(), 2);
        let (paragraphs, errors) = AudacityLabels::parse_lines(&one_with_trailing_blank);
        assert_eq!((paragraphs.len(), errors), (1, 1));
        assert!(!AudacityLabels.is_mine(&one_with_trailing_blank, "one.txt"));

        let two_with_trailing_blank = lines("1.0\t2.0\tOne\n3.0\t4.0\tTwo\n");
        let (paragraphs, errors) = AudacityLabels::parse_lines(&two_with_trailing_blank);
        assert_eq!((paragraphs.len(), errors), (2, 1));
        assert!(AudacityLabels.is_mine(&two_with_trailing_blank, "two.txt"));
    }

    #[test]
    fn audacity_reads_fractional_seconds_and_keeps_the_text() {
        let source: Vec<String> = [
            "0.5\t2.\tA B",
            ".25\t1\tC",
            "1.2.3\t4\tbad",
            "-1\t2\tbad",
            "1e3\t2\tbad",
            " 1\t2\tbad",
        ]
        .iter()
        .map(|line| line.to_string())
        .collect();

        let (paragraphs, errors) = AudacityLabels::parse_lines(&source);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(errors, 4);
        assert_eq!(paragraphs[0].start_time.total_milliseconds(), 500.0);
        assert_eq!(paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(paragraphs[1].start_time.total_milliseconds(), 250.0);
        assert_eq!(paragraphs[1].end_time.total_milliseconds(), 1000.0);
        assert_eq!(paragraphs[0].text, "A B");
        assert_eq!(paragraphs[1].number, 2);
    }

    #[test]
    fn audacity_writes_six_decimals_and_a_single_line_of_plain_text() {
        let subtitle = subtitle(&[("<i>Hello</i>\nWorld\tAgain", 1500.0, 2500.5)]);
        let written = AudacityLabels
            .to_text(&subtitle, String::new())
            .expect("the labels write");
        assert_eq!(written, "1.500000\t2.500500\tHello World Again\n");
    }

    #[test]
    fn audacity_round_trip_keeps_times_and_text() {
        let original = subtitle(&[
            ("Intro", 0.0, 2500.5),
            ("Second part", 3_600_000.0, 3_725_500.25),
        ]);
        let written = AudacityLabels
            .to_text(&original, String::new())
            .expect("the labels write");

        let mut reread = Subtitle::empty();
        AudacityLabels
            .load_subtitle(&mut reread, &lines(&written), "labels.txt")
            .expect("the written labels load");
        assert_eq!(reread.paragraphs.len(), 2);
        assert!((reread.paragraphs[0].end_time.total_milliseconds() - 2500.5).abs() < 1e-6);
        assert!((reread.paragraphs[1].start_time.total_milliseconds() - 3_600_000.0).abs() < 1e-6);
        assert!((reread.paragraphs[1].end_time.total_milliseconds() - 3_725_500.25).abs() < 1e-6);
        assert_eq!(reread.paragraphs[1].text, "Second part");
    }

    #[test]
    fn audacity_refuses_a_file_with_no_label_line() {
        let mut subtitle = Subtitle::empty();
        assert!(
            AudacityLabels
                .load_subtitle(&mut subtitle, &lines("no tabs here\n"), "labels.txt")
                .is_err()
        );
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn ffmpeg_requires_the_header_and_a_chapter() {
        let format = FfmpegMetadataChapters;
        assert_eq!(format.extension(), "ffmeta");
        assert_eq!(format.name(), "FFmpeg metadata chapters");
        assert_eq!(FfmpegMetadataChapters::HEADER, ";FFMETADATA1");

        let good = lines(";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\ntitle=Intro\n");
        assert!(format.is_mine(&good, "chapters.ffmeta"));

        // Without the header an ini-shaped file is not this format.
        let no_header = lines("[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\ntitle=Intro\n");
        assert!(!format.is_mine(&no_header, "chapters.ini"));

        let header_only = lines(";FFMETADATA1\n");
        assert!(!format.is_mine(&header_only, "header-only.ffmeta"));

        // A BOM and white space before the header are stripped, and the header
        // match is a case-insensitive prefix.
        let bom_header = lines("\u{feff}  ;ffmetadata1 extra\n[CHAPTER]\nSTART=0\n");
        assert!(format.is_mine(&bom_header, "bom.ffmeta"));
    }

    #[test]
    fn ffmpeg_reads_timebase_start_and_escaped_title() {
        let source = lines(
            ";FFMETADATA1\n\
             [CHAPTER]\n\
             TIMEBASE=1/90000\n\
             START=1125000\n\
             title=Part\\=1\\; \\#2\n\
             [CHAPTER]\n\
             TIMEBASE=1/1000\n\
             START=2000\n\
             title=Second\n",
        );

        let chapters = FfmpegMetadataChapters::parse_chapters(&source);
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].start_milliseconds, 12_500.0);
        assert_eq!(chapters[0].title, "Part=1; #2");
        assert_eq!(chapters[1].start_milliseconds, 2000.0);
        assert_eq!(chapters[1].title, "Second");
        assert!(!chapters[0].nested);
    }

    #[test]
    fn ffmpeg_keeps_the_timebase_fraction_unevaluated() {
        // Folding 1/1000 into one multiplier first turns 12500 into
        // 12500.000000000002; the C# keeps the fraction for this reason.
        let source = lines(
            ";FFMETADATA1\n\
             [CHAPTER]\n\
             TIMEBASE=1/1000\n\
             START=12500\n\
             title=A\n\
             [CHAPTER]\n\
             TIMEBASE=1/1000000000\n\
             START=12500000\n\
             title=B\n",
        );
        let chapters = FfmpegMetadataChapters::parse_chapters(&source);
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].start_milliseconds, 12_500.0);
        assert_eq!(chapters[1].start_milliseconds, 12.5);
    }

    #[test]
    fn ffmpeg_sections_comments_and_junk_are_ignored() {
        let source = lines(
            ";FFMETADATA1\n\
             [STREAM]\n\
             START=9999\n\
             [CHAPTER]\n\
             ; comment\n\
             # comment\n\
             no equals here\n\
             =empty key\n\
             TIMEBASE=1/1000\n\
             START=1000\n\
             title=Kept\n\
             [FORMAT]\n",
        );
        let chapters = FfmpegMetadataChapters::parse_chapters(&source);
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].start_milliseconds, 1000.0);
        assert_eq!(chapters[0].title, "Kept");

        // A [CHAPTER] with no START of its own adds nothing.
        let empty_chapter = lines(
            ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\ntitle=Empty\n[CHAPTER]\nSTART=1000\ntitle=Full\n",
        );
        let chapters = FfmpegMetadataChapters::parse_chapters(&empty_chapter);
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "Full");
    }

    #[test]
    fn ffmpeg_writes_one_blank_line_before_each_chapter() {
        let subtitle = subtitle(&[("Intro", 0.0, 4000.0), ("Second", 5000.0, 9000.0)]);
        let written = FfmpegMetadataChapters
            .to_text(&subtitle, String::new())
            .expect("the chapters write");
        assert_eq!(
            written,
            ";FFMETADATA1\n\
             \n\
             [CHAPTER]\n\
             TIMEBASE=1/1000\n\
             START=0\n\
             END=5000\n\
             title=Intro\n\
             \n\
             [CHAPTER]\n\
             TIMEBASE=1/1000\n\
             START=5000\n\
             END=9000\n\
             title=Second\n"
        );
    }

    #[test]
    fn ffmpeg_duration_bounds_the_last_chapter() {
        let chapters = [
            Chapter::new(0.0, "A"),
            Chapter::new(5000.0, "B"),
            Chapter::new(11_000.0, "C"),
            Chapter::new(12_000.0, "D"),
        ];

        let written = FfmpegMetadataChapters::to_ffmpeg_metadata_with_duration(&chapters, 12_000.0);
        assert!(written.contains("START=0\nEND=5000\n"));
        assert!(written.contains("START=5000\nEND=11000\n"));
        assert!(written.contains("START=11000\nEND=12000\n"));
        // The chapter that starts at the end of the video is left out.
        assert!(!written.contains("START=12000\n"));
        assert!(!written.contains("title=D\n"));

        // An unknown duration keeps the derived four-second last chapter.
        let written = FfmpegMetadataChapters::to_ffmpeg_metadata(&chapters);
        assert!(written.contains("START=12000\nEND=16000\n"));
        assert!(written.contains("title=D\n"));
    }

    #[test]
    fn ffmpeg_escape_and_unescape_follow_the_csharp_rules() {
        assert_eq!(FfmpegMetadataChapters::escape(""), "");
        assert_eq!(FfmpegMetadataChapters::escape("plain"), "plain");
        assert_eq!(FfmpegMetadataChapters::escape(r"a=b"), r"a\=b");
        assert_eq!(FfmpegMetadataChapters::escape(r"x;y#z\w"), r"x\;y\#z\\w");
        assert_eq!(
            FfmpegMetadataChapters::escape("line1\nline2"),
            "line1 line2"
        );
        assert_eq!(FfmpegMetadataChapters::escape("crlf\r\nend"), "crlf end");
        assert_eq!(FfmpegMetadataChapters::escape("lone\rcr"), "lonecr");

        assert_eq!(FfmpegMetadataChapters::unescape(r"a\=b"), "a=b");
        assert_eq!(FfmpegMetadataChapters::unescape(r"x\;y\#z\\w"), r"x;y#z\w");
        assert_eq!(FfmpegMetadataChapters::unescape("no escapes"), "no escapes");
        // A trailing backslash has nothing to escape and stays.
        assert_eq!(FfmpegMetadataChapters::unescape("trailing\\"), "trailing\\");
        assert_eq!(FfmpegMetadataChapters::unescape(r"\\"), r"\");

        let original = r"a=b;c#d\e f";
        assert_eq!(
            FfmpegMetadataChapters::unescape(&FfmpegMetadataChapters::escape(original)),
            original
        );
    }

    #[test]
    fn ffmpeg_chapters_come_from_a_sorted_subtitle() {
        let subtitle = subtitle(&[
            ("<i>Third</i>", 3000.0, 0.0),
            ("Second", 1000.0, 0.0),
            ("{\\i1}First\nLine", 0.0, 0.0),
        ]);

        let chapters = chapters_from_subtitle(&subtitle);
        assert_eq!(chapters.len(), 3);
        assert_eq!(chapters[0].start_milliseconds, 0.0);
        assert_eq!(chapters[0].title, "First Line");
        assert_eq!(chapters[1].start_milliseconds, 1000.0);
        assert_eq!(chapters[1].title, "Second");
        assert_eq!(chapters[2].start_milliseconds, 3000.0);
        assert_eq!(chapters[2].title, "Third");

        let converted = subtitle_from_chapters(&chapters);
        assert_eq!(converted.paragraphs.len(), 3);
        assert_eq!(converted.paragraphs[0].number, 1);
        assert_eq!(
            converted.paragraphs[0].end_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(
            converted.paragraphs[1].end_time.total_milliseconds(),
            3000.0
        );
        assert_eq!(
            converted.paragraphs[2].end_time.total_milliseconds(),
            7000.0
        );
    }

    #[test]
    fn ffmpeg_round_trip_keeps_starts_and_titles() {
        let original = subtitle(&[("Intro", 0.0, 0.0), ("Finale", 5000.0, 0.0)]);
        let written = FfmpegMetadataChapters
            .to_text(&original, String::new())
            .expect("the chapters write");

        let mut reread = Subtitle::empty();
        FfmpegMetadataChapters
            .load_subtitle(&mut reread, &lines(&written), "chapters.ffmeta")
            .expect("the written chapters load");
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Intro");
        assert_eq!(reread.paragraphs[1].text, "Finale");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 5000.0);
        // Chapter ends are derived again: the next start, then four seconds.
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 5000.0);
        assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 9000.0);
    }

    #[test]
    fn ffmpeg_rounds_times_to_even_milliseconds() {
        // Math.Round(0.5) is 0 and Math.Round(1.5) is 2 in .NET (ties to even).
        let chapters = [Chapter::new(0.5, "A"), Chapter::new(1.5, "B")];
        let written = FfmpegMetadataChapters::to_ffmpeg_metadata(&chapters);
        assert!(written.contains("START=0\nEND=2\n"), "{written}");
        assert!(written.contains("START=2\nEND=4002\n"), "{written}");
    }

    #[test]
    fn ffmpeg_drops_a_non_finite_start() {
        let source = lines(
            ";FFMETADATA1\n\
             [CHAPTER]\n\
             TIMEBASE=1/1000\n\
             START=NaN\n\
             title=Bad\n\
             [CHAPTER]\n\
             START=1000\n\
             title=Good\n",
        );
        let chapters = FfmpegMetadataChapters::parse_chapters(&source);
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "Good");

        let only_bad = lines(";FFMETADATA1\n[CHAPTER]\nSTART=Infinity\ntitle=Bad\n");
        assert!(!FfmpegMetadataChapters.is_mine(&only_bad, "bad.ffmeta"));
        let mut subtitle = Subtitle::empty();
        assert!(
            FfmpegMetadataChapters
                .load_subtitle(&mut subtitle, &only_bad, "bad.ffmeta")
                .is_err()
        );
    }

    #[test]
    fn ogm_chapters_are_detected_by_chapter_lines() {
        let format = OgmChapters;
        assert_eq!(format.extension(), "txt");
        assert_eq!(format.name(), "OGM Chapters");

        let good = lines("CHAPTER01=00:00:05,500\nCHAPTER01NAME=Intro\n");
        assert!(format.is_mine(&good, "chapters.txt"));

        // A time line alone is enough, as in the C#.
        assert!(format.is_mine(&lines("CHAPTER01=00:00:05.500\n"), "one.txt"));
        assert!(!format.is_mine(&lines("just prose\nand more prose\n"), "prose.txt"));
        assert!(!format.is_mine(&lines("CHAPTER01=bogus\n"), "bogus.txt"));
        assert!(!format.is_mine(&lines("CHAPTER01NAME=Orphan\n"), "orphan.txt"));
    }

    #[test]
    fn ogm_reads_comma_or_dot_and_adds_four_seconds() {
        let source = lines(
            "CHAPTER01=00:00:05,500\nCHAPTER01NAME=Intro\nCHAPTER02=01:02:03.004\nCHAPTER02NAME=Later\n",
        );
        let mut subtitle = Subtitle::empty();
        OgmChapters
            .load_subtitle(&mut subtitle, &source, "chapters.txt")
            .expect("the chapters load");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Intro");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            5500.0
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 9500.0);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3_723_004.0
        );
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
    }

    #[test]
    fn ogm_name_lines_attach_to_the_latest_chapter() {
        // A name line renames the most recently created paragraph, so the
        // second CHAPTER02NAME overwrites the first and the first chapter keeps
        // its own name.
        let source = lines(
            "CHAPTER01=00:00:01.000\n\
             CHAPTER01NAME=One\n\
             CHAPTER02=00:00:02.000\n\
             CHAPTER02NAME=Two\n\
             CHAPTER02NAME=Two again\n",
        );
        let (paragraphs, errors) = OgmChapters::parse_lines(&source);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(errors, 0);
        assert_eq!(paragraphs[0].text, "One");
        assert_eq!(paragraphs[1].text, "Two again");

        // The quirk: a CHAPTER01NAME after a second time line renames the
        // second chapter, because that is the current paragraph in C#.
        let source = lines(
            "CHAPTER01=00:00:01.000\n\
             CHAPTER02=00:00:02.000\n\
             CHAPTER01NAME=Late\n",
        );
        let (paragraphs, errors) = OgmChapters::parse_lines(&source);
        assert_eq!(errors, 0);
        assert_eq!(paragraphs[0].text, "");
        assert_eq!(paragraphs[1].text, "Late");
    }

    #[test]
    fn ogm_unknown_chapter_lines_are_errors() {
        let source = lines(
            "CHAPTER01\n\
             CHAPTER01=00:00:01.000 extra\n\
             CHAPTER02NAME=Orphan\n\
             CHAPTER03=bogus\n\
             not a chapter line\n",
        );
        let (paragraphs, errors) = OgmChapters::parse_lines(&source);
        assert!(paragraphs.is_empty());
        // CHAPTER01, the extra text, the orphan name and CHAPTER03=bogus; the
        // prose line is ignored without counting.
        assert_eq!(errors, 4);
        assert!(!OgmChapters.is_mine(&source, "bad.txt"));
    }

    #[test]
    fn ogm_writes_two_digit_index_and_dotted_milliseconds() {
        let subtitle = subtitle(&[("<i>Hi</i>\nThere", 5500.0, 9500.0)]);
        let written = OgmChapters
            .to_text(&subtitle, String::new())
            .expect("the chapters write");
        assert_eq!(written, "CHAPTER01=00:00:05.500\nCHAPTER01NAME=Hi There\n");

        let mut many = Subtitle::empty();
        for index in 0..10 {
            many.paragraphs.push(Paragraph::new(
                index + 1,
                format!("C{index}"),
                TimeCode::new(index as f64 * 1000.0),
                TimeCode::new(index as f64 * 1000.0 + 4000.0),
            ));
        }
        let written = OgmChapters
            .to_text(&many, String::new())
            .expect("the chapters write");
        assert!(written.contains("CHAPTER10=00:00:09.000\n"));
        assert!(written.contains("CHAPTER10NAME=C9\n"));

        assert_eq!(OgmChapters::encode_time_code(3_723_004.0), "01:02:03.004");
        assert_eq!(OgmChapters::encode_time_code(3_723_004.999), "01:02:03.004");
        assert_eq!(OgmChapters::encode_time_code(0.0), "00:00:00.000");
        assert_eq!(OgmChapters::encode_time_code(-500.0), "00:00:00.000");
        assert_eq!(OgmChapters::encode_time_code(f64::NAN), "00:00:00.000");
        // TimeCode.TimeSpan keeps times up to 9999:59:59.999 and returns zero
        // past that.
        assert_eq!(
            OgmChapters::encode_time_code(35_999_999_999.0),
            "9999:59:59.999"
        );
        assert_eq!(
            OgmChapters::encode_time_code(36_000_000_000.0),
            "00:00:00.000"
        );
    }

    #[test]
    fn ogm_round_trip_keeps_start_and_text() {
        let original = subtitle(&[("Intro", 5500.0, 9500.0)]);
        let written = OgmChapters
            .to_text(&original, String::new())
            .expect("the chapters write");

        let mut reread = Subtitle::empty();
        OgmChapters
            .load_subtitle(&mut reread, &lines(&written), "chapters.txt")
            .expect("the written chapters load");
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Intro");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 5500.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 9500.0);
    }

    #[test]
    fn ogm_name_keeps_equals_signs_after_the_first() {
        let source = lines("CHAPTER01=00:00:01.000\nCHAPTER01NAME=Part=2\n");
        let (paragraphs, errors) = OgmChapters::parse_lines(&source);
        assert_eq!(errors, 0);
        assert_eq!(paragraphs[0].text, "Part=2");
    }

    #[test]
    fn the_three_text_chapter_formats_do_not_claim_each_other() {
        let subtitle = subtitle(&[("Intro", 0.0, 4000.0), ("Second", 5000.0, 9000.0)]);
        let audacity = AudacityLabels
            .to_text(&subtitle, String::new())
            .expect("the labels write");
        let ogm = OgmChapters
            .to_text(&subtitle, String::new())
            .expect("the chapters write");
        let ffmpeg = FfmpegMetadataChapters
            .to_text(&subtitle, String::new())
            .expect("the chapters write");

        let audacity_lines = lines(&audacity);
        let ogm_lines = lines(&ogm);
        let ffmpeg_lines = lines(&ffmpeg);

        assert!(AudacityLabels.is_mine(&audacity_lines, "labels.txt"));
        assert!(OgmChapters.is_mine(&ogm_lines, "chapters.txt"));
        assert!(FfmpegMetadataChapters.is_mine(&ffmpeg_lines, "chapters.ffmeta"));

        assert!(!OgmChapters.is_mine(&audacity_lines, "labels.txt"));
        assert!(!AudacityLabels.is_mine(&ogm_lines, "chapters.txt"));
        assert!(!AudacityLabels.is_mine(&ffmpeg_lines, "chapters.ffmeta"));
        assert!(!OgmChapters.is_mine(&ffmpeg_lines, "chapters.ffmeta"));
        assert!(!FfmpegMetadataChapters.is_mine(&audacity_lines, "labels.txt"));
        assert!(!FfmpegMetadataChapters.is_mine(&ogm_lines, "chapters.txt"));
    }
}
