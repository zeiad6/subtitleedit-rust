//! # Subtitle engine
//!
//! Edit operations over the `core` data model: splitting and merging paragraphs,
//! changing casing, and the ASSA helpers that place a cue on screen.
//!
//! Every function takes a `core::Subtitle` (or a single `core::Paragraph`) and
//! returns the edited value, so the CLI, the desktop shell and the tests share
//! one implementation. Nothing here touches a file, a network, or a UI toolkit.

pub mod compare;
pub mod repair;
pub mod sort;
pub mod validation;

use core::{Paragraph, Subtitle};
use subtitle_formats::{FormatError, FormatRegistry, SubtitleFormat};

/// Split a paragraph in two at `char_index`.
///
/// The two halves share the original time span in proportion to the text each
/// one holds. `None` when the index falls outside the text, because a split at
/// the very start or the very end would produce an empty half.
pub fn split_paragraph(paragraph: &Paragraph, char_index: usize) -> Option<(Paragraph, Paragraph)> {
    let chars: Vec<char> = paragraph.text.chars().collect();
    if char_index == 0 || char_index >= chars.len() {
        return None;
    }

    let left: String = chars[..char_index].iter().collect();
    let right: String = chars[char_index..].iter().collect();
    let total =
        (paragraph.end_time.total_milliseconds - paragraph.start_time.total_milliseconds).max(0.0);
    let share = if left.is_empty() || right.is_empty() {
        0.0
    } else {
        (left.chars().count() as f64 / chars.len() as f64) * total
    };

    let middle = paragraph.start_time.total_milliseconds + share;
    let first = Paragraph {
        text: left,
        end_time: core::TimeCode::new(middle),
        ..paragraph.clone()
    };
    let second = Paragraph {
        text: right,
        start_time: core::TimeCode::new(middle),
        ..paragraph.clone()
    };

    Some((first, second))
}

/// Merge two paragraphs into one that spans both time ranges.
///
/// The text is joined with a line break, which is how every text-based subtitle
/// format renders a two-line cue.
pub fn merge_paragraphs(first: &Paragraph, second: &Paragraph) -> Paragraph {
    let mut merged = first.clone();
    merged.text = if second.text.is_empty() {
        first.text.clone()
    } else if first.text.is_empty() {
        second.text.clone()
    } else {
        format!("{}\n{}", first.text, second.text)
    };
    merged.end_time = second.end_time;
    merged.number = first.number;
    merged
}

/// Casing applied to subtitle text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Casing {
    /// Text is left as it was typed.
    Normal,
    /// Every letter is upper case.
    Upper,
    /// Every letter is lower case.
    Lower,
    /// The first letter of every word is upper case.
    Title,
}

/// Apply a casing rule to a text, leaving punctuation, digits and existing
/// capitals inside a word alone.
pub fn apply_casing(text: &str, casing: Casing) -> String {
    match casing {
        Casing::Normal => text.to_string(),
        Casing::Upper => text.to_uppercase(),
        Casing::Lower => text.to_lowercase(),
        Casing::Title => text
            .split_inclusive(' ')
            .map(capitalize_word)
            .collect::<Vec<_>>()
            .join(""),
    }
}

/// Capitalize the first letter of one word.
fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Apply a casing rule to every paragraph of a subtitle.
pub fn apply_casing_to_subtitle(subtitle: &mut Subtitle, casing: Casing) {
    for paragraph in &mut subtitle.paragraphs {
        paragraph.text = apply_casing(&paragraph.text, casing);
    }
}

/// The ASSA alignment tag for a paragraph.
///
/// A zero vertical margin means "pinned to the top of the frame" (`\an8`); every
/// other paragraph sits in the bottom band (`\an2`).
pub fn alignment_tag(paragraph: &Paragraph) -> &'static str {
    if paragraph.margin_v.trim() == "0" {
        r"{\an8}"
    } else {
        r"{\an2}"
    }
}

/// Render a paragraph the way ASSA carries it: the paragraph's own override
/// block, then the visible text on its own line.
pub fn assa_text(paragraph: &Paragraph) -> String {
    let overrides = if paragraph.effect.trim().is_empty() {
        alignment_tag(paragraph).to_string()
    } else {
        format!("{}{}", alignment_tag(paragraph), paragraph.effect)
    };

    format!(
        "{overrides}{paragraph_text}",
        paragraph_text = paragraph.text
    )
}

/// The format that claims the given lines, if any registered format does.
pub fn detect_format(lines: &[String], file_name: &str) -> Option<Box<dyn SubtitleFormat>> {
    FormatRegistry::detect_best(lines, file_name)
}

/// Emit a subtitle in a registered format's native text representation.
pub fn emit(
    subtitle: &Subtitle,
    format: &dyn SubtitleFormat,
    title: &str,
) -> Result<String, FormatError> {
    format.to_text(subtitle, title.to_string())
}

/// Convert a subtitle into another format's text.
///
/// The source format is not needed once the subtitle is parsed: detection and
/// parsing belong to the caller, so conversion is the emit half alone.
pub fn convert(
    subtitle: &Subtitle,
    target: &dyn SubtitleFormat,
    title: &str,
) -> Result<String, FormatError> {
    emit(subtitle, target, title)
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::TimeCode;

    fn paragraph() -> Paragraph {
        let mut paragraph = Paragraph::new(
            1,
            "Hello there",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        );
        paragraph.style = "Default".to_string();
        paragraph
    }

    #[test]
    fn casing_changes_only_what_it_names() {
        assert_eq!(apply_casing("hello world", Casing::Upper), "HELLO WORLD");
        assert_eq!(apply_casing("HELLO world", Casing::Lower), "hello world");
        assert_eq!(apply_casing("hello world", Casing::Title), "Hello World");
        assert_eq!(apply_casing("Hello world", Casing::Normal), "Hello world");
    }

    #[test]
    fn casing_applies_to_a_whole_subtitle() {
        let mut subtitle = Subtitle::new(vec![paragraph()]);
        apply_casing_to_subtitle(&mut subtitle, Casing::Upper);
        assert_eq!(subtitle.paragraphs[0].text, "HELLO THERE");
    }

    #[test]
    fn a_split_refuses_the_text_edges() {
        let source = paragraph();
        assert!(split_paragraph(&source, 0).is_none());
        assert!(split_paragraph(&source, source.text.chars().count()).is_none());
    }

    #[test]
    fn a_split_keeps_the_time_span() {
        let source = Paragraph::new(1, "abcdefghij", TimeCode::new(0.0), TimeCode::new(10_000.0));
        let (first, second) = split_paragraph(&source, 5).expect("the middle of the text splits");

        assert_eq!(first.text, "abcde");
        assert_eq!(second.text, "fghij");
        assert_eq!(
            first.end_time.total_milliseconds,
            second.start_time.total_milliseconds
        );
        assert_eq!(second.end_time.total_milliseconds, 10_000.0);
    }

    #[test]
    fn merging_joins_the_texts_and_the_span() {
        let first = Paragraph::new(1, "one", TimeCode::new(0.0), TimeCode::new(1000.0));
        let second = Paragraph::new(2, "two", TimeCode::new(1000.0), TimeCode::new(2000.0));
        let merged = merge_paragraphs(&first, &second);

        assert_eq!(merged.text, "one\ntwo");
        assert_eq!(merged.end_time.total_milliseconds, 2000.0);
        assert_eq!(merged.number, 1);
    }

    #[test]
    fn assa_text_carries_the_alignment_tag() {
        assert_eq!(alignment_tag(&paragraph()), r"{\an2}");
        let mut pinned = paragraph();
        pinned.margin_v = "0".to_string();
        assert_eq!(alignment_tag(&pinned), r"{\an8}");
        assert_eq!(assa_text(&pinned), r"{\an8}Hello there");
    }
}
