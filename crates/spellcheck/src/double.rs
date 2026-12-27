//! Double-word and double-line detection.
//!
//! Ports the two interactive checks the C# UI keeps in
//! `FindDoubleWordsViewModel.GetDoubleWordMatch` and
//! `FindDoubleLinesViewModel.Initialize`. Both strip formatting with
//! `HtmlUtil.RemoveHtmlTags(text, true)` before comparing.

use std::collections::HashSet;

use subtitle_formats::text::remove_html_tags;

fn strip_formatting(input: &str) -> String {
    remove_html_tags(input, true)
}

fn is_all_letters(word: &str) -> bool {
    word.chars().all(|c| c.is_alphabetic())
}

fn eq_ordinal_ignore_case(first: &str, second: &str) -> bool {
    first.to_lowercase() == second.to_lowercase()
}

fn double_word_matches(input: &str) -> Vec<String> {
    if input.trim().is_empty() {
        return Vec::new();
    }
    let text = strip_formatting(input);
    let mut matches = Vec::new();
    let mut prev: Option<String> = None;
    for word in text
        .split([' ', '\t', '\r', '\n'])
        .filter(|word| !word.is_empty())
    {
        if word.trim().is_empty() {
            prev = Some(word.to_string());
            continue;
        }
        if let Some(previous) = &prev
            && !is_all_letters(previous)
        {
            prev = Some(word.to_string());
            continue;
        }
        let trimmed = word.trim_end_matches(['.', ',', '!', '?']);
        if let Some(previous) = &prev
            && eq_ordinal_ignore_case(previous, trimmed)
        {
            matches.push(trimmed.to_string());
        }
        prev = Some(word.to_string());
    }
    matches
}

/// The comma-separated duplicate words C# `GetDoubleWordMatch` returns, or `""`.
pub fn double_word_match(input: &str) -> String {
    double_word_matches(input).join(", ")
}

/// Every duplicate word in `input`, one entry per repeated pair in match order.
pub fn find_double_words(input: &str) -> Vec<String> {
    double_word_matches(input)
}

/// Indices of subtitle lines whose text equals an adjacent line's text
/// (case-insensitive, formatting removed), in the order the C# dialog adds them.
pub fn double_line_indices<S: AsRef<str>>(texts: &[S]) -> Vec<usize> {
    let mut added: HashSet<usize> = HashSet::new();
    let mut ordered = Vec::new();
    for index in 0..texts.len().saturating_sub(1) {
        let current = strip_formatting(texts[index].as_ref());
        let next = strip_formatting(texts[index + 1].as_ref());
        if current.trim().is_empty() || next.trim().is_empty() {
            continue;
        }
        if eq_ordinal_ignore_case(&current, &next) {
            if added.insert(index) {
                ordered.push(index);
            }
            if added.insert(index + 1) {
                ordered.push(index + 1);
            }
        }
    }
    ordered
}

/// The duplicate lines as `(line_index, original_text)` pairs, ready for display.
pub fn double_lines<S: AsRef<str>>(texts: &[S]) -> Vec<(usize, String)> {
    double_line_indices(texts)
        .into_iter()
        .map(|index| (index, texts[index].as_ref().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_adjacent_double_words() {
        assert_eq!(double_word_match("This is is a test"), "is");
        assert_eq!(double_word_match("the the the"), "the, the");
        assert_eq!(find_double_words("one two three"), Vec::<String>::new());
        assert_eq!(double_word_match("   "), "");
        assert_eq!(double_word_match("Hello world!"), "");
    }

    #[test]
    fn strips_markup_before_comparing() {
        assert_eq!(double_word_match("<i>the</i> <i>the</i> end"), "the");
        assert_eq!(double_word_match("{\\i1}very{\\i0} very good"), "very");
        assert_eq!(
            double_word_match("<font color=\"red\">same</font> same"),
            "same"
        );
    }

    #[test]
    fn matches_case_insensitively_and_skips_non_letter_previous() {
        assert_eq!(double_word_match("The the end"), "the");
        assert_eq!(double_word_match("123 the the"), "the");
        assert_eq!(double_word_match("the, the"), "");
        assert_eq!(double_word_match("go go!"), "go");
    }

    #[test]
    fn finds_adjacent_duplicate_lines_without_duplicates() {
        let lines = vec![
            "Same line".to_string(),
            "<i>same line</i>".to_string(),
            "Different".to_string(),
            "Again".to_string(),
            "again".to_string(),
            "again".to_string(),
        ];
        assert_eq!(double_line_indices(&lines), vec![0, 1, 3, 4, 5]);
        let pairs = double_lines(&lines);
        assert_eq!(pairs[0], (0, "Same line".to_string()));
        assert_eq!(pairs.len(), 5);
    }

    #[test]
    fn ignores_empty_duplicate_lines() {
        let lines = vec!["".to_string(), "".to_string(), " ".to_string()];
        assert!(double_line_indices(&lines).is_empty());
        let single = vec!["Only".to_string()];
        assert!(double_line_indices(&single).is_empty());
    }
}
