//! Desktop spell-check helpers.
//!
//! The checker engine lives in the `spellcheck` crate and the CLI already uses
//! it. This module adapts it to the desktop panel: resolve a local backend,
//! prove it answers before trusting a scan, turn subtitle paragraphs into
//! cursor-addressable findings, and apply the small edits the panel exposes.

use std::path::Path;

use spellcheck::{
    IspellBackend, SpellCheckConfig, SpellCheckError, SpellChecker, find_system_backend,
};

/// One misspelled word occurrence in the open document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellIssue {
    /// Zero-based paragraph index.
    pub paragraph_index: usize,
    /// The word as it appears in the text.
    pub word: String,
    /// Zero-based character index in the paragraph text.
    pub char_index: usize,
    /// Dictionary suggestions, already filtered by the engine.
    pub suggestions: Vec<String>,
}

/// Build a checker for one scan.
///
/// A missing backend, a binary that cannot answer, a missing dictionary folder
/// or unreadable word lists are errors; the panel never presents a failed scan
/// as a clean document.
pub fn scan_texts(
    language: &str,
    dictionary_folder: &str,
    spell_binary: &str,
    texts: &[String],
) -> Result<Vec<SpellIssue>, String> {
    let checker = build_checker(language, dictionary_folder, spell_binary)?;
    scan_texts_with_checker(&checker, texts).map_err(|error| error.to_string())
}

fn build_checker(
    language: &str,
    dictionary_folder: &str,
    spell_binary: &str,
) -> Result<SpellChecker, String> {
    let language = language.trim();
    if language.is_empty() {
        return Err("spell checking requires a language code (for example en_US)".to_string());
    }
    let binary = if spell_binary.trim().is_empty() {
        find_system_backend().ok_or_else(|| {
            "no spell checker found on PATH (looked for enchant-2, hunspell, aspell); enter a backend path"
                .to_string()
        })?
    } else {
        std::path::PathBuf::from(spell_binary.trim())
    };
    if !binary.is_file() {
        return Err(format!("spell checker {} is not a file", binary.display()));
    }
    let folder = dictionary_folder.trim();
    let mut backend = IspellBackend::new(&binary, language.to_string());
    if !folder.is_empty() {
        backend = backend.with_dictionary_folder(folder);
    }
    // Prove the dictionary can answer one known word before trusting a scan.
    backend
        .check_words(&["hello".to_string()])
        .map_err(|error| error.to_string())?;
    let mut checker = SpellChecker::with_config(Box::new(backend), SpellCheckConfig::new());
    if folder.is_empty() {
        checker.set_language_name(language);
    } else {
        let folder = Path::new(folder);
        if !folder.is_dir() {
            return Err(format!(
                "dictionary folder {} is not a directory",
                folder.display()
            ));
        }
        checker
            .load_language(folder, language)
            .map_err(|error| error.to_string())?;
    }
    Ok(checker)
}

/// Find misspellings in paragraph texts using an already-built checker.
pub fn scan_texts_with_checker(
    checker: &SpellChecker,
    texts: &[String],
) -> Result<Vec<SpellIssue>, SpellCheckError> {
    let borrowed: Vec<&str> = texts.iter().map(String::as_str).collect();
    checker.prefetch_texts(&borrowed)?;
    let mut issues = Vec::new();
    for (paragraph_index, text) in texts.iter().enumerate() {
        let misspelled = checker.find_misspelled_words(text)?;
        for word in misspelled {
            issues.push(SpellIssue {
                paragraph_index,
                word: word.text,
                char_index: word.index,
                suggestions: Vec::new(),
            });
        }
    }
    if !issues.is_empty() {
        let words: Vec<String> = issues.iter().map(|issue| issue.word.clone()).collect();
        let suggestions = checker.get_suggestions_batch(&words)?;
        for (issue, list) in issues.iter_mut().zip(suggestions) {
            issue.suggestions = list;
        }
    }
    Ok(issues)
}

/// Replace the word at `char_index` only when it still matches `word`.
///
/// A stale finding (the cue changed while the scan ran) returns `None` instead
/// of replacing whatever now occupies those characters.
pub fn replace_word_at(
    text: &str,
    char_index: usize,
    word: &str,
    replacement: &str,
) -> Option<String> {
    if word.is_empty() {
        return None;
    }
    let (byte_start, _) = text.char_indices().nth(char_index)?;
    let byte_end = byte_start.checked_add(word.len())?;
    if byte_end > text.len() || !text.is_char_boundary(byte_end) {
        return None;
    }
    if &text[byte_start..byte_end] != word {
        return None;
    }
    let mut result = String::with_capacity(text.len() + replacement.len());
    result.push_str(&text[..byte_start]);
    result.push_str(replacement);
    result.push_str(&text[byte_end..]);
    Some(result)
}

/// Replace every exact occurrence of `word` in `text`.
pub fn replace_all_word(text: &str, word: &str, replacement: &str) -> Option<String> {
    if word.is_empty() || !text.contains(word) {
        return None;
    }
    Some(text.replace(word, replacement))
}

/// Persist a word in the language's user dictionary under `folder`.
pub fn add_user_word(folder: &str, language: &str, word: &str) -> Result<(), String> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(
            "set a dictionary folder before adding words to the user dictionary".to_string(),
        );
    }
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(format!(
            "dictionary folder {} is not a directory",
            path.display()
        ));
    }
    let language = language.trim();
    if language.is_empty() {
        return Err("enter a language code before adding a word".to_string());
    }
    spellcheck::add_to_user_dictionary(path, language, word).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use spellcheck::MemoryBackend;

    #[test]
    fn scanner_finds_words_and_keeps_suggestions() {
        let mut backend = MemoryBackend::from_words(["the", "cat", "sat"]);
        backend.set_suggestions("teh", ["the", "ten"]);
        let mut checker = SpellChecker::with_config(Box::new(backend), SpellCheckConfig::new());
        checker.set_language_name("en_US");
        let texts = vec!["teh cat sat".to_string(), "sat teh".to_string()];
        let issues = scan_texts_with_checker(&checker, &texts).expect("scan succeeds");
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].paragraph_index, 0);
        assert_eq!(issues[0].word, "teh");
        assert_eq!(issues[0].char_index, 0);
        assert_eq!(issues[0].suggestions, vec!["the", "ten"]);
        assert_eq!(issues[1].paragraph_index, 1);
        assert_eq!(issues[1].char_index, 4);
    }

    #[test]
    fn scanner_reports_clean_text() {
        let backend = MemoryBackend::from_words(["hello", "world"]);
        let mut checker = SpellChecker::with_config(Box::new(backend), SpellCheckConfig::new());
        checker.set_language_name("en_US");
        let issues = scan_texts_with_checker(&checker, &["hello world".to_string()]).expect("scan");
        assert!(issues.is_empty());
    }

    #[test]
    fn replace_word_at_checks_index_and_current_text() {
        let text = "teh cat";
        assert_eq!(
            replace_word_at(text, 0, "teh", "the").as_deref(),
            Some("the cat")
        );
        assert_eq!(replace_word_at(text, 4, "teh", "the"), None);
        assert_eq!(replace_word_at(text, 0, "other", "x"), None);
        assert_eq!(replace_word_at(text, 99, "teh", "x"), None);
        // Multibyte text uses character indices, not byte offsets.
        let arabic = "مرحبا يا";
        assert_eq!(
            replace_word_at(arabic, 6, "يا", "هلا").as_deref(),
            Some("مرحبا هلا")
        );
    }

    #[test]
    fn replace_all_word_replaces_only_when_present() {
        assert_eq!(
            replace_all_word("teh cat and teh dog", "teh", "the").as_deref(),
            Some("the cat and the dog")
        );
        assert_eq!(replace_all_word("clean", "teh", "the"), None);
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Tests re-read the tiny user dictionary they just wrote.
    fn add_user_word_requires_an_existing_folder_and_writes_xml() {
        let missing = add_user_word("", "en_US", "zeidex");
        assert!(missing.is_err());
        let directory = tempfile::tempdir().expect("temp dir");
        let folder = directory.path().display().to_string();
        add_user_word(&folder, "en_US", "Zeidex").expect("word is stored");
        let saved = std::fs::read_to_string(directory.path().join("en_US_user.xml"))
            .expect("user dictionary exists");
        assert!(saved.contains("zeidex"), "{saved}");
    }
}
