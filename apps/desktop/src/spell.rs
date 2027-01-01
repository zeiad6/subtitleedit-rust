//! Desktop spell-check helpers.
//!
//! The checker engine lives in the `spellcheck` crate and the CLI already uses
//! it. This module adapts it to the desktop panel: resolve a local backend,
//! prove it answers before trusting a scan, turn subtitle paragraphs into
//! cursor-addressable findings, and apply the small edits the panel exposes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use spellcheck::{
    IspellBackend, SpellCheckConfig, SpellCheckError, SpellChecker, WordLists, find_system_backend,
    split_words,
};

/// A spell-check failure that the desktop panel can localize.
#[derive(Debug, thiserror::Error)]
pub enum SpellError {
    /// No language code was entered for a scan.
    #[error("spell checking requires a language code (for example en_US)")]
    MissingLanguage,
    /// No enchant, hunspell or aspell binary was found on `PATH`.
    #[error("no spell checker found on PATH")]
    BackendNotFound,
    /// A configured backend path is missing or is a directory.
    #[error("spell checker {} is not a file", .0.display())]
    BinaryNotFile(PathBuf),
    /// The backend could not answer the probe word.
    #[error("spell-check backend probe failed: {0}")]
    ProbeBackend(#[source] SpellCheckError),
    /// A dictionary folder path is not a directory.
    #[error("dictionary folder {} is not a directory", .0.display())]
    FolderNotDirectory(PathBuf),
    /// The language word lists could not be loaded.
    #[error("could not load language dictionaries: {0}")]
    LoadLanguage(#[source] SpellCheckError),
    /// Adding a word needs a dictionary folder first.
    #[error("set a dictionary folder before adding words to the user dictionary")]
    AddMissingFolder,
    /// Adding a word needs a language code first.
    #[error("enter a language code before adding a word")]
    AddMissingLanguage,
    /// The user dictionary could not be updated.
    #[error("could not add the word to the user dictionary: {0}")]
    AddDictionary(#[source] SpellCheckError),
    /// The user dictionary word could not be removed when undoing.
    #[error("could not remove the word from the user dictionary: {0}")]
    RemoveDictionary(#[source] SpellCheckError),
    /// The names list could not be updated.
    #[error("could not update the names list: {0}")]
    Names(#[source] SpellCheckError),
    /// The "use always" list could not be updated.
    #[error("could not update the use-always list: {0}")]
    UseAlways(#[source] SpellCheckError),
    /// A scan failed after the backend was built.
    #[error("spell check failed: {0}")]
    Scan(#[source] SpellCheckError),
}

/// A cloneable snapshot of a [`SpellError`] carried through the UI message
/// loop.
///
/// The underlying spell-check errors wrap I/O and backend detail that cannot
/// be cloned; the panel only needs the failure kind and the path it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpellFailure {
    /// No language code was entered for a scan.
    MissingLanguage,
    /// No spell-checker binary was found on `PATH`.
    BackendNotFound,
    /// A configured backend path is missing or is a directory.
    BinaryNotFile(PathBuf),
    /// The backend could not answer the probe word.
    ProbeBackend,
    /// A dictionary folder path is not a directory.
    FolderNotDirectory(PathBuf),
    /// The language word lists could not be loaded.
    LoadLanguage,
    /// Adding a word needs a dictionary folder first.
    AddMissingFolder,
    /// Adding a word needs a language code first.
    AddMissingLanguage,
    /// The user dictionary could not be updated.
    AddDictionary,
    /// The user dictionary word could not be removed when undoing.
    RemoveDictionary,
    /// The names list could not be updated.
    Names,
    /// The "use always" list could not be updated.
    UseAlways,
    /// A scan failed after the backend was built.
    Scan,
    /// A blocking task failed before it could return a structured error.
    Internal(String),
}

impl From<SpellError> for SpellFailure {
    fn from(error: SpellError) -> Self {
        match error {
            SpellError::MissingLanguage => Self::MissingLanguage,
            SpellError::BackendNotFound => Self::BackendNotFound,
            SpellError::BinaryNotFile(path) => Self::BinaryNotFile(path),
            SpellError::ProbeBackend(_) => Self::ProbeBackend,
            SpellError::FolderNotDirectory(path) => Self::FolderNotDirectory(path),
            SpellError::LoadLanguage(_) => Self::LoadLanguage,
            SpellError::AddMissingFolder => Self::AddMissingFolder,
            SpellError::AddMissingLanguage => Self::AddMissingLanguage,
            SpellError::AddDictionary(_) => Self::AddDictionary,
            SpellError::RemoveDictionary(_) => Self::RemoveDictionary,
            SpellError::Names(_) => Self::Names,
            SpellError::UseAlways(_) => Self::UseAlways,
            SpellError::Scan(_) => Self::Scan,
        }
    }
}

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

/// One "use always" replacement pair (`<lang>_UseAlways.xml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UseAlwaysPair {
    /// The misspelled word to replace.
    pub from: String,
    /// The replacement written wherever `from` is misspelled.
    pub to: String,
}

/// One paragraph automatically rewritten by a use-always pair during a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellRewrite {
    /// Zero-based paragraph index.
    pub paragraph_index: usize,
    /// The paragraph text as it was before the scan.
    pub before: String,
    /// The paragraph text after automatic replacements.
    pub after: String,
}

/// The outcome of one scan over the document.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SpellScan {
    /// Remaining findings that still need a user decision.
    pub issues: Vec<SpellIssue>,
    /// Paragraphs whose text changed because a use-always pair matched.
    pub rewrites: Vec<SpellRewrite>,
    /// How many automatic use-always replacements were applied.
    pub replacements: usize,
    /// The active use-always pairs, persisted and session-only, in display order.
    pub use_always: Vec<UseAlwaysPair>,
}

/// Sort use-always pairs the way the upstream list editor displays them.
pub fn sort_use_always(pairs: &mut [UseAlwaysPair]) {
    pairs.sort_by(|left, right| {
        left.from
            .to_lowercase()
            .cmp(&right.from.to_lowercase())
            .then_with(|| left.from.cmp(&right.from))
    });
}

fn use_always_from_map(map: &HashMap<String, String>) -> Vec<UseAlwaysPair> {
    let mut pairs: Vec<UseAlwaysPair> = map
        .iter()
        .map(|(from, to)| UseAlwaysPair {
            from: from.clone(),
            to: to.clone(),
        })
        .collect();
    sort_use_always(&mut pairs);
    pairs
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
    ignored_words: &[String],
    session_pairs: &[UseAlwaysPair],
    remember_use_always: bool,
) -> Result<SpellScan, SpellError> {
    let mut checker = build_checker(
        language,
        dictionary_folder,
        spell_binary,
        remember_use_always,
    )?;
    for word in ignored_words {
        checker.add_ignore_word(word);
    }
    for pair in session_pairs {
        checker.add_session_change_all_word(&pair.from, &pair.to);
    }
    scan_texts_with_checker(&checker, texts).map_err(SpellError::Scan)
}

fn build_checker(
    language: &str,
    dictionary_folder: &str,
    spell_binary: &str,
    remember_use_always: bool,
) -> Result<SpellChecker, SpellError> {
    let language = language.trim();
    if language.is_empty() {
        return Err(SpellError::MissingLanguage);
    }
    let binary = if spell_binary.trim().is_empty() {
        find_system_backend().ok_or(SpellError::BackendNotFound)?
    } else {
        PathBuf::from(spell_binary.trim())
    };
    if !binary.is_file() {
        return Err(SpellError::BinaryNotFile(binary));
    }
    let folder = dictionary_folder.trim();
    if !folder.is_empty() && !Path::new(folder).is_dir() {
        return Err(SpellError::FolderNotDirectory(PathBuf::from(folder)));
    }
    let mut backend = IspellBackend::new(&binary, language.to_string());
    if !folder.is_empty() {
        backend = backend.with_dictionary_folder(folder);
    }
    // Prove the dictionary can answer one known word before trusting a scan.
    backend
        .check_words(&["hello".to_string()])
        .map_err(SpellError::ProbeBackend)?;
    let mut checker = SpellChecker::with_config(
        Box::new(backend),
        SpellCheckConfig::new().with_remember_use_always_list(remember_use_always),
    );
    if folder.is_empty() {
        checker.set_language_name(language);
    } else {
        checker
            .load_language(Path::new(folder), language)
            .map_err(SpellError::LoadLanguage)?;
    }
    Ok(checker)
}

/// Find misspellings in paragraph texts using an already-built checker.
///
/// Uses the interactive-checker rules: use-always pairs replace misspelled
/// tokens automatically while the paragraph is scanned, and the rewritten
/// paragraph text is returned with the remaining findings. Findings that still
/// need a decision carry dictionary suggestions.
pub fn scan_texts_with_checker(
    checker: &SpellChecker,
    texts: &[String],
) -> Result<SpellScan, SpellCheckError> {
    let borrowed: Vec<&str> = texts.iter().map(String::as_str).collect();
    checker.prefetch_texts(&borrowed)?;
    let mut issues = Vec::new();
    let mut rewrites = Vec::new();
    let mut replacements = 0usize;
    for (paragraph_index, text) in texts.iter().enumerate() {
        let mut current = text.clone();
        let mut cursor = 0usize;
        loop {
            let scan = checker.scan_paragraph(&current, cursor)?;
            replacements += scan.replaced;
            current = scan.text;
            let Some(issue) = scan.issue else {
                break;
            };
            issues.push(SpellIssue {
                paragraph_index,
                word: issue.word.text,
                char_index: issue.word.index,
                suggestions: issue.suggestions,
            });
            cursor = issue.word_index + 1;
        }
        if current != *text {
            rewrites.push(SpellRewrite {
                paragraph_index,
                before: text.clone(),
                after: current,
            });
        }
    }
    Ok(SpellScan {
        issues,
        rewrites,
        replacements,
        use_always: use_always_from_map(checker.change_all_pairs()),
    })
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

/// Replace every whole-token occurrence of `word` in `text`.
///
/// Tokens come from the same splitter the checker uses, so changing `teh` to
/// `the` never rewrites the `teh` inside `tehran` and punctuation around a
/// match is preserved. The comparison stays case-sensitive, matching the
/// findings the checker reports and the previous exact-match behaviour.
pub fn replace_all_word(text: &str, word: &str, replacement: &str) -> Option<String> {
    if word.is_empty() {
        return None;
    }
    let matches: Vec<_> = split_words(text)
        .into_iter()
        .filter(|token| token.text == word)
        .collect();
    if matches.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len() + replacement.len());
    let mut cursor = 0usize;
    for token in matches {
        let end = token.index.checked_add(token.length)?;
        if token.index < cursor || end > chars.len() {
            continue;
        }
        result.extend(&chars[cursor..token.index]);
        result.push_str(replacement);
        cursor = end;
    }
    result.extend(&chars[cursor..]);
    Some(result)
}

fn checked_folder_and_language<'a>(
    folder: &'a str,
    language: &'a str,
) -> Result<(&'a Path, &'a str), SpellError> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(SpellError::AddMissingFolder);
    }
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(SpellError::FolderNotDirectory(path.to_path_buf()));
    }
    let language = language.trim();
    if language.is_empty() {
        return Err(SpellError::AddMissingLanguage);
    }
    Ok((path, language))
}

/// Persist a word in the language's user dictionary under `folder`.
pub fn add_user_word(folder: &str, language: &str, word: &str) -> Result<(), SpellError> {
    let (path, language) = checked_folder_and_language(folder, language)?;
    spellcheck::add_to_user_dictionary(path, language, word).map_err(SpellError::AddDictionary)
}

/// Remove a word from the language's user dictionary under `folder`.
pub fn remove_user_word(folder: &str, language: &str, word: &str) -> Result<(), SpellError> {
    let (path, language) = checked_folder_and_language(folder, language)?;
    spellcheck::remove_from_user_dictionary(path, language, word)
        .map_err(SpellError::RemoveDictionary)
}

/// Add a name to the language's names list under `folder`.
pub fn add_name_word(folder: &str, language: &str, word: &str) -> Result<(), SpellError> {
    let (path, language) = checked_folder_and_language(folder, language)?;
    let mut lists = WordLists::load(path, language).map_err(SpellError::Names)?;
    lists.add_name(word).map(|_| ()).map_err(SpellError::Names)
}

/// Remove a name from the language's names list under `folder`.
pub fn remove_name_word(folder: &str, language: &str, word: &str) -> Result<(), SpellError> {
    let (path, language) = checked_folder_and_language(folder, language)?;
    let mut lists = WordLists::load(path, language).map_err(SpellError::Names)?;
    lists.remove_name(word).map_err(SpellError::Names)
}

/// Read the persisted use-always pairs for `language` under `folder`.
///
/// An empty folder or language yields an empty list; a folder that is not a
/// directory is an error.
pub fn load_use_always(folder: &str, language: &str) -> Result<Vec<UseAlwaysPair>, SpellError> {
    let folder = folder.trim();
    let language = language.trim();
    if folder.is_empty() || language.is_empty() {
        return Ok(Vec::new());
    }
    let path = Path::new(folder);
    if !path.is_dir() {
        return Err(SpellError::FolderNotDirectory(path.to_path_buf()));
    }
    let map = spellcheck::read_use_always_list(&spellcheck::use_always_list_path(path, language))
        .map_err(SpellError::UseAlways)?;
    Ok(use_always_from_map(&map))
}

/// Write the full use-always list for `language` under `folder`.
pub fn save_use_always(
    folder: &str,
    language: &str,
    pairs: &[UseAlwaysPair],
) -> Result<(), SpellError> {
    let (path, language) = checked_folder_and_language(folder, language)?;
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|pair| (pair.from.clone(), pair.to.clone()))
        .collect();
    spellcheck::write_use_always_list(&spellcheck::use_always_list_path(path, language), &map)
        .map_err(SpellError::UseAlways)
}

/// Insert or update a pair in a use-always list and keep it sorted.
///
/// Returns true when `from` was already present, so callers can tell an update
/// from a new pair.
pub fn upsert_use_always(pairs: &mut Vec<UseAlwaysPair>, from: &str, to: &str) -> bool {
    if let Some(existing) = pairs.iter_mut().find(|pair| pair.from == from) {
        existing.to = to.to_string();
        sort_use_always(pairs);
        return true;
    }
    pairs.push(UseAlwaysPair {
        from: from.to_string(),
        to: to.to_string(),
    });
    sort_use_always(pairs);
    false
}

/// Remove a pair by its `from` key; returns whether a pair was removed.
pub fn remove_use_always(pairs: &mut Vec<UseAlwaysPair>, from: &str) -> bool {
    let before = pairs.len();
    pairs.retain(|pair| pair.from != from);
    pairs.len() != before
}

/// True when a finding's word is covered by the session ignore list.
pub fn word_is_ignored(word: &str, ignored_words: &[String]) -> bool {
    let lower = word.to_lowercase();
    let trimmed = word.trim_matches('\'').to_lowercase();
    ignored_words.iter().any(|candidate| {
        let candidate = candidate.trim().to_lowercase();
        !candidate.is_empty() && (candidate == lower || candidate == trimmed)
    })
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
        let scan = scan_texts_with_checker(&checker, &texts).expect("scan succeeds");
        assert_eq!(scan.issues.len(), 2);
        assert_eq!(scan.issues[0].paragraph_index, 0);
        assert_eq!(scan.issues[0].word, "teh");
        assert_eq!(scan.issues[0].char_index, 0);
        assert_eq!(scan.issues[0].suggestions, vec!["the", "ten"]);
        assert_eq!(scan.issues[1].paragraph_index, 1);
        assert_eq!(scan.issues[1].char_index, 4);
        assert!(scan.rewrites.is_empty());
        assert_eq!(scan.replacements, 0);
    }

    #[test]
    fn scanner_reports_clean_text() {
        let backend = MemoryBackend::from_words(["hello", "world"]);
        let mut checker = SpellChecker::with_config(Box::new(backend), SpellCheckConfig::new());
        checker.set_language_name("en_US");
        let scan = scan_texts_with_checker(&checker, &["hello world".to_string()]).expect("scan");
        assert!(scan.issues.is_empty());
        assert!(scan.rewrites.is_empty());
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
    fn replace_all_word_respects_token_boundaries_and_punctuation() {
        assert_eq!(
            replace_all_word("tehran teh, teh. and teh", "teh", "the").as_deref(),
            Some("tehran the, the. and the"),
            "only whole tokens change; longer words and punctuation are kept"
        );
        assert_eq!(
            replace_all_word("مرحبا يا يا", "يا", "هلا").as_deref(),
            Some("مرحبا هلا هلا"),
            "multibyte tokens use character offsets"
        );
        assert_eq!(replace_all_word("tehran", "teh", "the"), None);
    }

    #[test]
    fn helper_errors_are_structured() {
        assert!(matches!(
            scan_texts("", "", "", &["text".to_string()], &[], &[], true),
            Err(SpellError::MissingLanguage)
        ));
        assert!(matches!(
            scan_texts(
                "en_US",
                "",
                "/no/such/backend",
                &["text".to_string()],
                &[],
                &[],
                true
            ),
            Err(SpellError::BinaryNotFile(_))
        ));
        let directory = tempfile::tempdir().expect("temp dir");
        let missing_folder = directory.path().join("missing").display().to_string();
        // Use a real temp file as the backend so the binary check passes on
        // every platform before the missing-folder check rejects the scan.
        let backend_fixture = directory.path().join("backend-fixture");
        std::fs::write(&backend_fixture, b"fixture").expect("backend fixture");
        assert!(matches!(
            scan_texts(
                "en_US",
                "/no/such/folder",
                &backend_fixture.display().to_string(),
                &["text".to_string()],
                &[],
                &[],
                true
            ),
            Err(SpellError::FolderNotDirectory(_))
        ));
        assert!(matches!(
            add_user_word("", "en_US", "zeidex"),
            Err(SpellError::AddMissingFolder)
        ));
        assert!(matches!(
            add_user_word(&missing_folder, "en_US", "zeidex"),
            Err(SpellError::FolderNotDirectory(_))
        ));
        assert!(matches!(
            add_user_word(&directory.path().display().to_string(), "", "zeidex"),
            Err(SpellError::AddMissingLanguage)
        ));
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

    #[test]
    fn scanner_applies_use_always_pairs_and_keeps_remaining_findings() {
        let folder = tempfile::tempdir().expect("temp dir");
        let path = spellcheck::use_always_list_path(folder.path(), "en_US");
        let mut pairs = HashMap::new();
        pairs.insert("teh".to_string(), "hello".to_string());
        spellcheck::write_use_always_list(&path, &pairs).expect("list written");
        let mut backend = MemoryBackend::from_words(["hello", "world"]);
        backend.set_suggestions("wrld", ["world"]);
        let mut checker = SpellChecker::with_config(Box::new(backend), SpellCheckConfig::new());
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        let scan =
            scan_texts_with_checker(&checker, &["teh wrld".to_string(), "teh world".to_string()])
                .expect("scan");
        assert_eq!(scan.replacements, 2);
        assert_eq!(
            scan.rewrites,
            vec![
                SpellRewrite {
                    paragraph_index: 0,
                    before: "teh wrld".to_string(),
                    after: "hello wrld".to_string(),
                },
                SpellRewrite {
                    paragraph_index: 1,
                    before: "teh world".to_string(),
                    after: "hello world".to_string(),
                },
            ]
        );
        assert_eq!(scan.issues.len(), 1);
        assert_eq!(scan.issues[0].paragraph_index, 0);
        assert_eq!(scan.issues[0].word, "wrld");
        assert_eq!(scan.issues[0].char_index, 6);
        assert_eq!(scan.issues[0].suggestions, vec!["world"]);
        assert_eq!(
            scan.use_always,
            vec![UseAlwaysPair {
                from: "teh".to_string(),
                to: "hello".to_string()
            }]
        );
    }

    #[test]
    fn use_always_helpers_round_trip_and_persist() {
        let folder = tempfile::tempdir().expect("temp dir");
        let folder_text = folder.path().display().to_string();
        assert!(load_use_always("", "en_US").expect("no folder").is_empty());
        assert!(
            load_use_always(&folder_text, "en_US")
                .expect("missing file")
                .is_empty()
        );

        let mut pairs = vec![UseAlwaysPair {
            from: "teh".to_string(),
            to: "the".to_string(),
        }];
        assert!(!upsert_use_always(&mut pairs, "recieve", "receive"));
        assert!(upsert_use_always(&mut pairs, "teh", "ten"));
        assert_eq!(pairs[0].from, "recieve", "pairs stay sorted by from");
        assert_eq!(pairs[1].to, "ten");
        save_use_always(&folder_text, "en_US", &pairs).expect("saves");
        let loaded = load_use_always(&folder_text, "en_US").expect("loads");
        assert_eq!(loaded, pairs);

        assert!(remove_use_always(&mut pairs, "teh"));
        assert!(!remove_use_always(&mut pairs, "missing"));
        save_use_always(&folder_text, "en_US", &pairs).expect("saves");
        assert_eq!(
            load_use_always(&folder_text, "en_US").expect("loads"),
            pairs
        );
        assert!(matches!(
            load_use_always("/no/such/folder", "en_US"),
            Err(SpellError::FolderNotDirectory(_))
        ));
        assert!(matches!(
            save_use_always("", "en_US", &pairs),
            Err(SpellError::AddMissingFolder)
        ));
        assert!(matches!(
            save_use_always(&folder_text, "", &pairs),
            Err(SpellError::AddMissingLanguage)
        ));
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Tests re-read the tiny files they just wrote.
    fn names_and_user_words_are_added_and_removed() {
        let folder = tempfile::tempdir().expect("temp dir");
        let folder_text = folder.path().display().to_string();
        add_name_word(&folder_text, "en_US", "Zeidex").expect("adds name");
        let names_file = folder.path().join("en_names_user.xml");
        let saved = std::fs::read_to_string(&names_file).expect("names file exists");
        assert!(saved.contains("Zeidex"), "{saved}");
        remove_name_word(&folder_text, "en_US", "Zeidex").expect("removes name");
        let saved = std::fs::read_to_string(&names_file).expect("names file exists");
        assert!(!saved.contains("Zeidex"), "{saved}");

        add_user_word(&folder_text, "en_US", "Zeidex").expect("adds word");
        remove_user_word(&folder_text, "en_US", "Zeidex").expect("removes word");
        let saved = std::fs::read_to_string(folder.path().join("en_US_user.xml"))
            .expect("user dictionary exists");
        assert!(!saved.contains("zeidex"), "{saved}");
    }

    #[test]
    fn ignored_words_match_case_and_straight_quotes() {
        let ignored = vec!["Teh".to_string()];
        assert!(word_is_ignored("teh", &ignored));
        assert!(word_is_ignored("TEH", &ignored));
        assert!(word_is_ignored("'teh'", &ignored));
        assert!(!word_is_ignored("the", &ignored));
        assert!(!word_is_ignored("tehran", &ignored));
    }
}
