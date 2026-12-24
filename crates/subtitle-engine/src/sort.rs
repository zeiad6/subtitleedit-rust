//! Paragraph ordering, ported from the C# `SubtitleSortCriteria` enum and
//! `Subtitle.Sort(SubtitleSortCriteria)`.
//!
//! # C# behaviour reproduced here
//!
//! - `SubtitleSortCriteria` has the same thirteen members, in the same order,
//!   and [`SubtitleSortCriteria::name`] returns the C# identifier so a stored
//!   setting reads the same in both editions.
//! - Every criterion uses the C# tie-break: `.ThenBy(p => p.Number)` except
//!   `Number`, whose tie-break is `.ThenBy(p => p.StartTime.TotalMilliseconds)`
//!   (`src/libse/Common/Subtitle.cs:912-976`).
//! - The sort is stable (`OrderBy` in C# and Rust's stable `sort_by` both keep
//!   the original order of entries that compare equal on both keys).
//! - String keys use ordinal comparison (`.NET StringComparer.Ordinal`), which
//!   compares UTF-16 code units (`String::encode_utf16`), not Rust's UTF-8 byte
//!   order. `Text` with `null` never occurs in Rust, where text is a `String`.
//! - `Gap` computes each cue's gap against the next cue in the original order;
//!   the last cue gets `100_000` ms (`Subtitle.cs:928-946`). The C# dictionary
//!   is keyed by paragraph id; here the gap is attached to the original index,
//!   which is the same mapping for unique ids and does not throw on a clone.
//! - `TextMaxLineLength` uses `Utilities.GetMaxLineLength`
//!   (`src/libse/Common/Utilities.cs:1184`): HTML and SSA tags removed, lines
//!   split on `\r`, `\n` and U+2028, longest line in UTF-16 code units.
//! - `TextTotalLength` is `p.Text.Length` in C#, i.e. UTF-16 code units
//!   including tags.
//! - `TextNumberOfLines` is `Utilities.GetNumberOfLines`
//!   (`src/libse/Common/Utilities.cs:2880`): empty text has 0 lines, otherwise
//!   one line per `\n` plus one.
//! - `TextCharactersPerSeconds` is `Paragraph.GetCharactersPerSecond()`
//!   (`src/libse/Common/Paragraph.cs:177-190`): the C# default `CalcAll`
//!   counter over tag-free text, and `999` when the duration is under 1 ms.
//! - `WordsPerMinute` is `Paragraph.WordsPerMinute`
//!   (`src/libse/Common/Paragraph.cs:156-175`) with `StringExtensions.CountWords`
//!   (`src/libse/Common/StringExtensions.cs:256-278`): empty text is `0`, a
//!   duration under 1 ms is `999`, otherwise words are runs separated by
//!   space, `\n` or `\r` after tag removal.
//! - `Style` sorts by `Extra` and `Actor` by `Actor`, both ordinal.
//!
//! Documented limit: the editor's configurable `CpsLineLengthStrategy` is not
//! wired here. The C# property has no default initializer and
//! `CalcFactory.MakeCalculator` falls back to `CalcAll` for an unknown or empty
//! strategy (`src/libse/Common/TextLengthCalculator/CalcFactory.cs:106-129`),
//! so the default result matches C#.

use std::cmp::Ordering;

use core::{Paragraph, Subtitle};

use crate::validation::{CharacterCountStrategy, visible_text};

/// Criteria for sorting a subtitle, matching the C# `SubtitleSortCriteria`
/// enum (`src/libse/Enums/SubtitleSortCriteria.cs:3-18`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubtitleSortCriteria {
    /// By paragraph number, then start time.
    Number,
    /// By start time, then number.
    #[default]
    StartTime,
    /// By end time, then number.
    EndTime,
    /// By duration (end - start), then number.
    Duration,
    /// By gap to the next cue in the original order, then number.
    Gap,
    /// By text, ordinal.
    Text,
    /// By the longest line's length in the text, then number.
    TextMaxLineLength,
    /// By the text's total length, then number.
    TextTotalLength,
    /// By the number of lines in the text, then number.
    TextNumberOfLines,
    /// By characters per second, then number.
    TextCharactersPerSeconds,
    /// By words per minute, then number.
    WordsPerMinute,
    /// By actor, ordinal.
    Actor,
    /// By extra/style name, ordinal.
    Style,
}

impl SubtitleSortCriteria {
    /// Every criterion, in the C# enum's order.
    pub const ALL: [Self; 13] = [
        Self::Number,
        Self::StartTime,
        Self::EndTime,
        Self::Duration,
        Self::Gap,
        Self::Text,
        Self::TextMaxLineLength,
        Self::TextTotalLength,
        Self::TextNumberOfLines,
        Self::TextCharactersPerSeconds,
        Self::WordsPerMinute,
        Self::Actor,
        Self::Style,
    ];

    /// The C# enum member name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::StartTime => "StartTime",
            Self::EndTime => "EndTime",
            Self::Duration => "Duration",
            Self::Gap => "Gap",
            Self::Text => "Text",
            Self::TextMaxLineLength => "TextMaxLineLength",
            Self::TextTotalLength => "TextTotalLength",
            Self::TextNumberOfLines => "TextNumberOfLines",
            Self::TextCharactersPerSeconds => "TextCharactersPerSeconds",
            Self::WordsPerMinute => "WordsPerMinute",
            Self::Actor => "Actor",
            Self::Style => "Style",
        }
    }

    /// A label for the editor's command and status line.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::StartTime => "start time",
            Self::EndTime => "end time",
            Self::Duration => "duration",
            Self::Gap => "gap",
            Self::Text => "text",
            Self::TextMaxLineLength => "longest line length",
            Self::TextTotalLength => "text length",
            Self::TextNumberOfLines => "number of lines",
            Self::TextCharactersPerSeconds => "characters per second",
            Self::WordsPerMinute => "words per minute",
            Self::Actor => "actor",
            Self::Style => "style",
        }
    }

    /// Parse a stored C# enum name or a label, falling back to
    /// [`SubtitleSortCriteria::StartTime`].
    pub fn from_name(name: &str) -> Self {
        let trimmed = name.trim();
        Self::ALL
            .into_iter()
            .find(|criteria| criteria.name() == trimmed || criteria.label() == trimmed)
            .unwrap_or_default()
    }
}

/// Sort the subtitle's paragraphs in place with the C# `Subtitle.Sort`
/// semantics.
///
/// The paragraphs keep their own numbers; callers that want the visible grid
/// renumbered do that themselves, as the C# UI's `SortSubtitlesBy` does
/// (`src/ui/Features/Main/MainViewModel.cs:16960-16968`).
pub fn sort_subtitle(subtitle: &mut Subtitle, criteria: SubtitleSortCriteria) {
    let count = subtitle.paragraphs.len();
    if count < 2 {
        return;
    }

    let paragraphs = &subtitle.paragraphs;
    let gaps = gaps_in_original_order(paragraphs);

    let keys: Vec<Key> = paragraphs
        .iter()
        .enumerate()
        .map(|(index, paragraph)| key_for(paragraph, criteria, gaps[index]))
        .collect();
    let mut order: Vec<usize> = (0..count).collect();

    order.sort_by(|&left, &right| {
        let ordering = keys[left].compare(&keys[right]);
        if ordering != Ordering::Equal {
            return ordering;
        }
        match criteria {
            // Number is the one criterion whose C# ThenBy is start time.
            SubtitleSortCriteria::Number => compare_f64(
                paragraphs[left].start_time.total_milliseconds(),
                paragraphs[right].start_time.total_milliseconds(),
            ),
            _ => paragraphs[left].number.cmp(&paragraphs[right].number),
        }
    });

    let sorted: Vec<Paragraph> = order
        .into_iter()
        .map(|index| subtitle.paragraphs[index].clone())
        .collect();
    subtitle.paragraphs = sorted;
}

/// Gap for each paragraph against the next paragraph in the original order;
/// the last one gets the C# sentinel of 100,000 ms.
fn gaps_in_original_order(paragraphs: &[Paragraph]) -> Vec<f64> {
    let count = paragraphs.len();
    let mut gaps = Vec::with_capacity(count);
    for (index, paragraph) in paragraphs.iter().enumerate() {
        if index + 1 < count {
            let next = &paragraphs[index + 1];
            gaps.push(
                next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds(),
            );
        } else {
            gaps.push(100_000.0);
        }
    }
    gaps
}

enum Key {
    Float(f64),
    Int(i64),
    Text(String),
}

impl Key {
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Key::Float(left), Key::Float(right)) => compare_f64(*left, *right),
            (Key::Int(left), Key::Int(right)) => left.cmp(right),
            (Key::Text(left), Key::Text(right)) => ordinal_compare(left, right),
            _ => Ordering::Equal,
        }
    }
}

fn key_for(paragraph: &Paragraph, criteria: SubtitleSortCriteria, gap: f64) -> Key {
    match criteria {
        SubtitleSortCriteria::Number => Key::Int(i64::from(paragraph.number)),
        SubtitleSortCriteria::StartTime => Key::Float(paragraph.start_time.total_milliseconds()),
        SubtitleSortCriteria::EndTime => Key::Float(paragraph.end_time.total_milliseconds()),
        SubtitleSortCriteria::Duration => Key::Float(duration_milliseconds(paragraph)),
        SubtitleSortCriteria::Gap => Key::Float(gap),
        SubtitleSortCriteria::Text => Key::Text(paragraph.text.clone()),
        SubtitleSortCriteria::TextMaxLineLength => {
            Key::Int(max_line_length(&paragraph.text) as i64)
        }
        SubtitleSortCriteria::TextTotalLength => Key::Int(utf16_len(&paragraph.text) as i64),
        SubtitleSortCriteria::TextNumberOfLines => {
            Key::Int(number_of_lines(&paragraph.text) as i64)
        }
        SubtitleSortCriteria::TextCharactersPerSeconds => {
            Key::Float(characters_per_second(paragraph))
        }
        SubtitleSortCriteria::WordsPerMinute => Key::Float(words_per_minute(paragraph)),
        SubtitleSortCriteria::Actor => Key::Text(paragraph.actor.clone()),
        SubtitleSortCriteria::Style => Key::Text(paragraph.extra.clone()),
    }
}

/// Compare doubles the way .NET's default comparer does: NaN compares equal to
/// NaN and less than every non-NaN value.
fn compare_f64(left: f64, right: f64) -> Ordering {
    match (left.is_nan(), right.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => left.partial_cmp(&right).unwrap_or(Ordering::Equal),
    }
}

/// `.NET StringComparer.Ordinal`: compare UTF-16 code units.
fn ordinal_compare(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

fn duration_milliseconds(paragraph: &Paragraph) -> f64 {
    paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds()
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `Utilities.GetNumberOfLines` (`Utilities.cs:2880-2895`).
fn number_of_lines(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    text.bytes().filter(|byte| *byte == b'\n').count() + 1
}

/// `Utilities.GetMaxLineLength` (`Utilities.cs:1184-1220`): HTML and SSA tags
/// removed, lines split on `\r`, `\n` and U+2028, longest line in UTF-16 code
/// units.
fn max_line_length(text: &str) -> usize {
    let stripped = visible_text(text, false);
    if stripped.is_empty() {
        return 0;
    }
    let mut longest = 0;
    let mut current = 0;
    for character in stripped.chars() {
        if character == '\r' || character == '\n' || character == '\u{2028}' {
            longest = longest.max(current);
            current = 0;
        } else {
            current += character.len_utf16();
        }
    }
    longest.max(current)
}

/// `Paragraph.GetCharactersPerSecond` with the default `CalcAll` counter.
fn characters_per_second(paragraph: &Paragraph) -> f64 {
    let duration = duration_milliseconds(paragraph);
    if duration < 1.0 {
        return 999.0;
    }
    let characters = CharacterCountStrategy::All.count(&paragraph.text, true);
    characters / (duration / 1000.0)
}

/// `Paragraph.WordsPerMinute`, with the guards from `Paragraph.cs:156-175`.
fn words_per_minute(paragraph: &Paragraph) -> f64 {
    if paragraph.text.is_empty() {
        return 0.0;
    }
    let duration = duration_milliseconds(paragraph);
    if duration < 1.0 {
        return 999.0;
    }
    let words = count_words(&paragraph.text) as f64;
    60.0 / (duration / 1000.0) * words
}

/// `StringExtensions.CountWords` (`StringExtensions.cs:256-278`): after tag
/// removal, words are runs separated by ASCII space, `\n` or `\r`.
fn count_words(text: &str) -> usize {
    let stripped = visible_text(text, false);
    let mut count = 0;
    let mut in_word = false;
    for character in stripped.chars() {
        if character == ' ' || character == '\n' || character == '\r' {
            in_word = false;
        } else if !in_word {
            in_word = true;
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::TimeCode;

    fn paragraph(number: i32, start: f64, end: f64, text: &str) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start), TimeCode::new(end))
    }

    fn numbers(subtitle: &Subtitle) -> Vec<i32> {
        subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.number)
            .collect()
    }

    #[test]
    fn start_time_sorts_ascending_and_breaks_ties_by_number() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(3, 2000.0, 3000.0, "c"),
            paragraph(1, 5000.0, 6000.0, "a"),
            paragraph(2, 2000.0, 2500.0, "b"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::StartTime);
        assert_eq!(numbers(&subtitle), vec![2, 3, 1]);
    }

    #[test]
    fn number_sorts_by_number_and_breaks_ties_by_start_time() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(2, 5000.0, 6000.0, "late"),
            paragraph(1, 1000.0, 2000.0, "one"),
            paragraph(2, 1000.0, 1500.0, "early"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Number);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["one", "early", "late"]);
    }

    #[test]
    fn end_time_and_duration_sort_with_number_ties() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(3, 0.0, 5000.0, "long"),
            paragraph(1, 1000.0, 3000.0, "short"),
            paragraph(2, 2000.0, 3000.0, "short2"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::EndTime);
        assert_eq!(numbers(&subtitle), vec![1, 2, 3]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Duration);
        // Durations are 2000 (#1), 1000 (#2) and 5000 (#3).
        assert_eq!(numbers(&subtitle), vec![2, 1, 3]);
        assert_eq!(
            subtitle
                .paragraphs
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>(),
            vec!["short2", "short", "long"]
        );
    }

    #[test]
    fn gap_uses_original_order_with_a_large_sentinel_for_the_last_cue() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 1000.0, 2000.0, "a"),
            paragraph(2, 1500.0, 2500.0, "overlapping"),
            paragraph(3, 5000.0, 6000.0, "c"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Gap);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        // Gaps in original order: 1500-2000 = -500, 5000-2500 = 2500, last = 100000.
        assert_eq!(texts, vec!["a", "overlapping", "c"]);
    }

    #[test]
    fn gap_is_computed_before_sorting_and_not_from_mutated_order() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0, "a"),
            paragraph(2, 4000.0, 5000.0, "b"),
            paragraph(3, 4500.0, 6000.0, "c"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Gap);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        // Gaps in original order: #1 4000-1000 = 3000, #2 4500-5000 = -500,
        // #3 the 100000 sentinel.
        assert_eq!(texts, vec!["b", "a", "c"]);
    }

    #[test]
    fn text_uses_ordinal_utf16_comparison_and_number_tie_break() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(2, 0.0, 1000.0, "b"),
            paragraph(1, 0.0, 1000.0, "B"),
            paragraph(3, 0.0, 1000.0, "a"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Text);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["B", "a", "b"]);
    }

    #[test]
    fn utf16_ordinal_places_non_bmp_before_a_private_use_bmp_character() {
        assert_eq!(ordinal_compare("😀", "\u{E000}"), Ordering::Less);
    }

    #[test]
    fn text_total_length_counts_utf16_code_units() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0, "abc"),
            paragraph(2, 0.0, 1000.0, "😀"),
            paragraph(3, 0.0, 1000.0, "a"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::TextTotalLength);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        // "a" = 1, "😀" = 2 UTF-16 units, "abc" = 3.
        assert_eq!(texts, vec!["a", "😀", "abc"]);
    }

    #[test]
    fn text_max_line_length_strips_tags_and_breaks_on_cr_lf_and_u2028() {
        assert_eq!(max_line_length("<i>Hello</i>\nworld"), 5);
        assert_eq!(max_line_length("one\rtwo"), 3);
        assert_eq!(max_line_length("a\u{2028}bbb"), 3);
        assert_eq!(max_line_length("<i>only tags</i>"), 9);
        assert_eq!(max_line_length(""), 0);
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0, "<i>Hello</i>\nworld"),
            paragraph(2, 0.0, 1000.0, "tiny"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::TextMaxLineLength);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["tiny", "<i>Hello</i>\nworld"]);
    }

    #[test]
    fn number_of_lines_matches_csharp_line_counting() {
        assert_eq!(number_of_lines(""), 0);
        assert_eq!(number_of_lines("a"), 1);
        assert_eq!(number_of_lines("a\nb"), 2);
        assert_eq!(number_of_lines("a\rb"), 1);
        let mut subtitle = Subtitle::new(vec![
            paragraph(1, 0.0, 1000.0, "a\nb"),
            paragraph(2, 0.0, 1000.0, "a"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::TextNumberOfLines);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["a", "a\nb"]);
    }

    #[test]
    fn characters_per_second_uses_the_all_counter_and_guard_value() {
        // "Hello" = 5 characters over 1 second = 5 cps.
        let normal = paragraph(1, 0.0, 1000.0, "<i>Hello</i>");
        assert!((characters_per_second(&normal) - 5.0).abs() < f64::EPSILON);
        let zero_duration = paragraph(1, 0.0, 0.5, "Hello");
        assert_eq!(characters_per_second(&zero_duration), 999.0);

        let mut subtitle = Subtitle::new(vec![
            paragraph(2, 0.0, 2000.0, "Hello"),
            paragraph(1, 0.0, 1000.0, "World"),
        ]);
        sort_subtitle(
            &mut subtitle,
            SubtitleSortCriteria::TextCharactersPerSeconds,
        );
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        // "Hello" is 5 chars over 2 s (2.5 cps); "World" is 5 chars over 1 s.
        assert_eq!(texts, vec!["Hello", "World"]);
    }

    #[test]
    fn words_per_minute_strips_tags_and_matches_csharp_guards() {
        // "one two" over 1 second = 2 words / (1/60 minute) = 120 wpm.
        let normal = paragraph(1, 0.0, 1000.0, "<i>one two</i>");
        assert!((words_per_minute(&normal) - 120.0).abs() < f64::EPSILON);
        assert_eq!(words_per_minute(&paragraph(1, 0.0, 0.0, "one two")), 999.0);
        assert_eq!(words_per_minute(&paragraph(1, 0.0, 0.0, "")), 0.0);
        assert_eq!(count_words("a  b\r\nc"), 3);
        assert_eq!(count_words("<i>a</i> b"), 2);

        let mut subtitle = Subtitle::new(vec![
            paragraph(2, 0.0, 1000.0, "one two"),
            paragraph(1, 0.0, 1000.0, "one"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::WordsPerMinute);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["one", "one two"]);
    }

    #[test]
    fn actor_and_style_sort_ordinally_with_number_ties() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(2, 0.0, 1000.0, "x"),
            paragraph(1, 0.0, 1000.0, "y"),
            paragraph(3, 0.0, 1000.0, "z"),
        ]);
        subtitle.paragraphs[0].actor = "Bob".to_string();
        subtitle.paragraphs[1].actor = "Alice".to_string();
        subtitle.paragraphs[2].actor = "Bob".to_string();
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Actor);
        assert_eq!(numbers(&subtitle), vec![1, 2, 3]);

        subtitle.paragraphs[1].extra = "Default".to_string();
        subtitle.paragraphs[0].extra = "alpha".to_string();
        subtitle.paragraphs[2].extra = "Default".to_string();
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::Style);
        let extras: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.extra.as_str())
            .collect();
        // Ordinal: "Default" < "alpha"; tie between 2 and 3 by number.
        assert_eq!(extras, vec!["Default", "Default", "alpha"]);
        assert_eq!(numbers(&subtitle), vec![2, 3, 1]);
    }

    #[test]
    fn sort_is_stable_for_fully_equal_keys() {
        let mut subtitle = Subtitle::new(vec![
            paragraph(7, 0.0, 1000.0, "first"),
            paragraph(7, 0.0, 1000.0, "fifth"),
            paragraph(7, 0.0, 1000.0, "third"),
        ]);
        sort_subtitle(&mut subtitle, SubtitleSortCriteria::TextMaxLineLength);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["first", "fifth", "third"]);
    }

    #[test]
    fn criteria_names_round_trip() {
        for criteria in SubtitleSortCriteria::ALL {
            assert_eq!(SubtitleSortCriteria::from_name(criteria.name()), criteria);
            assert_eq!(SubtitleSortCriteria::from_name(criteria.label()), criteria);
        }
        assert_eq!(
            SubtitleSortCriteria::from_name("not a criterion"),
            SubtitleSortCriteria::StartTime
        );
    }
}
