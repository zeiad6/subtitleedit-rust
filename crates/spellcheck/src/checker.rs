//! The spell-checking rules on top of the word lists and dictionary backend.
//!
//! Ports `SpellChecker` / `SpellCheckWordLists`: token splitting, skip rules
//! (numbers, URLs, e-mail, hashtags, tags), names, user words and phrases,
//! removed words, sentence-start capitalization, abbreviations and the
//! configurable English `in'` rule.
//!
//! Positions and lengths are Unicode scalar (`char`) indices, while the C#
//! reference counts UTF-16 code units. For text outside the supplementary
//! planes (most subtitle text) both agree; for emoji and other astral
//! characters the Rust positions stay consistent with [`HardBreak`](crate::split_words).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};

use crate::backend::DictionaryBackend;
use crate::dictionary::{
    NameList, SpellCheckWord, add_to_user_dictionary, load_abbreviations,
    normalize_user_dictionary_word, read_document, read_removed_words, read_use_always_list,
    read_words, remove_from_user_dictionary, split_words, use_always_list_path,
    write_use_always_list,
};
use crate::{SpellCheckConfig, SpellCheckError};

/// Maximum dictionary answers cached before the cache is cleared.
pub const MAX_DICTIONARY_ANSWERS: usize = 200_000;

const TYPOGRAPHIC_APOSTROPHE: char = '\u{2019}';

const ALLOWED_TOKENS: [&str; 4] = ["&", "—", "–", "…"];

fn email_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").expect("email regex")
    })
}

fn url_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        RegexBuilder::new(
            r"^(http://www\.|https://www\.|http://|https://)?[a-z0-9]+([\-.][a-z0-9]+)*\.[a-z]{2,5}(:[0-9]{1,5})?(/.*)?$",
        )
        .case_insensitive(true)
        .build()
        .expect("url regex")
    })
}

fn hashtag_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"^#[a-zA-Z0-9_]+$").expect("hashtag regex"))
}

fn number_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^-?(?:\d+|\d{1,3}(?:,\d{3})+)?(?:\.\d+)?$").expect("number regex")
    })
}

fn percentage_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^-?(?:\d+|\d{1,3}(?:,\d{3})+)?(?:\.\d+)?%$").expect("percentage regex")
    })
}

fn currency_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^[$£€]?-?(?:\d+|\d{1,3}(?:,\d{3})+)?(?:\.\d+)?$").expect("currency regex")
    })
}

fn to_straight_apostrophe(word: &str) -> String {
    word.replace(TYPOGRAPHIC_APOSTROPHE, "'")
}

/// True when `word` looks like an e-mail address, URL or hashtag.
pub fn is_email_url_or_hash_tag(word: &str) -> bool {
    (word.contains('@') && email_regex().is_match(word))
        || (word.contains('.') && url_regex().is_match(word))
        || (word.starts_with('#') && hashtag_regex().is_match(word))
}

/// True when `word` is a plain number, percentage or currency amount.
pub fn is_number(word: &str) -> bool {
    if let Some(first) = word.chars().next()
        && !first.is_numeric()
        && !matches!(first, '-' | '.' | '%' | '$' | '£' | '€')
    {
        return false;
    }
    number_regex().is_match(word)
        || percentage_regex().is_match(word)
        || currency_regex().is_match(word)
}

fn abbreviations_contains(abbreviations: Option<&HashSet<String>>, token: &str) -> bool {
    let Some(set) = abbreviations else {
        return false;
    };
    if set.contains(token) {
        return true;
    }
    let lower = token.to_lowercase();
    if set.contains(&lower) {
        return true;
    }
    set.iter().any(|item| item.to_lowercase() == lower)
}

/// True when the period at `period_index` ends an abbreviation ("bijv.", "o.a.")
/// rather than a sentence.
fn ends_with_abbreviation(
    chars: &[char],
    period_index: usize,
    abbreviations: Option<&HashSet<String>>,
) -> bool {
    let mut start = period_index;
    while start > 0 && (chars[start - 1].is_alphabetic() || chars[start - 1] == '.') {
        start -= 1;
    }
    let token: String = chars[start..=period_index].iter().collect();
    if token.chars().count() < 2 || token.ends_with("..") {
        return false;
    }
    let has_inner_period = chars[start..period_index].contains(&'.');
    has_inner_period || abbreviations_contains(abbreviations, &token)
}

/// True when the character at `index` begins a sentence: looking backwards over
/// whitespace, quotes, brackets and completed markup, the first text character
/// is a sentence terminator that is not merely the period of an abbreviation.
pub fn is_at_sentence_start(
    index: usize,
    text: &str,
    abbreviations: Option<&HashSet<String>>,
) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = index.min(chars.len()) as isize - 1;
    while i >= 0 {
        let ch = chars[i as usize];
        if ch == '>' || ch == '}' {
            let opener = if ch == '>' { '<' } else { '{' };
            let Some(start) = chars[..=i as usize].iter().rposition(|c| *c == opener) else {
                return false;
            };
            i = start as isize - 1;
        } else if ch.is_whitespace() || "-‐–—'\"“”‘’„«»¿¡([♪♫#".contains(ch)
        {
            i -= 1;
        } else {
            return ".!?…:".contains(ch)
                && !(ch == '.' && ends_with_abbreviation(&chars, i as usize, abbreviations));
        }
    }
    true
}

/// True when the token lies between an opening `<`/`{` and its closing `>`/`}`.
pub fn is_part_of_html_or_assa_tag(word: &SpellCheckWord, text: &str) -> bool {
    if !text.contains('<') && !text.contains('{') {
        return false;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut index = word.index as isize;
    while index >= 0 {
        let i = index as usize;
        let c = chars[i];
        if c == '<' {
            return chars[i + 1..].contains(&'>');
        }
        if c == '{' {
            return chars[i + 1..].contains(&'}');
        }
        if c == '>' || c == '}' {
            break;
        }
        index -= 1;
    }
    false
}

/// Do not let a change-all replacement turn `lookin'` into `lokin'`.
pub fn not_same_special_ending(
    spell_check_word: &SpellCheckWord,
    replace_word: &str,
    text: &str,
) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if spell_check_word.index + spell_check_word.length + 1 >= chars.len() {
        return true;
    }
    let slice: String = chars
        [spell_check_word.index..spell_check_word.index + spell_check_word.length + 1]
        .iter()
        .collect();
    let word_plus_one = slice.trim_start();
    if replace_word.ends_with('\'')
        && !replace_word.ends_with("''")
        && word_plus_one == replace_word
    {
        return false;
    }
    if replace_word.ends_with('"')
        && !replace_word.ends_with("\"\"")
        && word_plus_one == replace_word
    {
        return false;
    }
    true
}

/// Replace one token by character offsets, refusing a stale token.
fn replace_token(text: &str, token: &SpellCheckWord, replacement: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let end = token.index.checked_add(token.length)?;
    if end > chars.len() {
        return None;
    }
    let slice: String = chars[token.index..end].iter().collect();
    if slice != token.text {
        return None;
    }
    let mut result = String::with_capacity(text.len() + replacement.len());
    result.extend(&chars[..token.index]);
    result.push_str(replacement);
    result.extend(&chars[end..]);
    Some(result)
}

/// The word lists loaded for one language.
#[derive(Debug)]
pub struct WordLists {
    name_list: NameList,
    names: HashSet<String>,
    names_upper: HashSet<String>,
    names_with_apostrophe: HashSet<String>,
    words_with_dashes_or_periods: HashSet<String>,
    words_by_part: HashMap<String, Vec<String>>,
    user_words: HashSet<String>,
    user_phrases: HashSet<String>,
    removed_words: HashSet<String>,
    use_always_list: HashMap<String, String>,
    remember_use_always_list: bool,
    folder: PathBuf,
    language_name: String,
}

impl WordLists {
    /// Load the word, name and removed-word lists for `language_name`.
    pub fn load(folder: &Path, language_name: &str) -> Result<Self, SpellCheckError> {
        Self::load_with_remember(folder, language_name, true)
    }

    /// Load the lists, choosing whether `<language>_UseAlways.xml` is read
    /// and written (`ToolsSettings.RememberUseAlwaysList`).
    pub fn load_with_remember(
        folder: &Path,
        language_name: &str,
        remember_use_always_list: bool,
    ) -> Result<Self, SpellCheckError> {
        let name_list = NameList::load(folder, language_name)?;
        let names = name_list.names().clone();
        let mut list = Self {
            name_list,
            names_upper: names.iter().map(|name| name.to_uppercase()).collect(),
            names,
            names_with_apostrophe: HashSet::new(),
            words_with_dashes_or_periods: HashSet::new(),
            words_by_part: HashMap::new(),
            user_words: HashSet::new(),
            user_phrases: HashSet::new(),
            removed_words: HashSet::new(),
            use_always_list: HashMap::new(),
            remember_use_always_list,
            folder: folder.to_path_buf(),
            language_name: language_name.to_string(),
        };
        let mut apostrophes = HashSet::new();
        if language_name.to_ascii_lowercase().starts_with("en_") {
            for name in &list.names {
                if !name.ends_with('s') {
                    apostrophes.insert(format!("{name}'s"));
                    apostrophes.insert(format!("{name}{TYPOGRAPHIC_APOSTROPHE}s"));
                } else if !name.ends_with('\'') {
                    apostrophes.insert(format!("{name}'"));
                }
            }
        }
        list.names_with_apostrophe = apostrophes;

        let two_letter: String = language_name
            .chars()
            .take(2)
            .collect::<String>()
            .to_lowercase();
        let mut paths = Vec::new();
        for name in [
            format!("{language_name}_user.xml"),
            format!("{language_name}_se.xml"),
            format!("{two_letter}_user.xml"),
            format!("{two_letter}_se.xml"),
        ] {
            let path = folder.join(name);
            if !paths.contains(&path) {
                paths.push(path);
            }
        }

        let mut user_file_words = HashSet::new();
        let mut shipped_removed = HashSet::new();
        let mut user_removed = HashSet::new();
        for path in &paths {
            if !path.is_file() {
                continue;
            }
            let document = read_document(path)?;
            let is_user_file = path
                .file_name()
                .map(|name| {
                    name.to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with("_user.xml")
                })
                .unwrap_or(false);
            for word in read_words(&document) {
                if word.contains(' ') {
                    list.user_phrases.insert(word);
                } else {
                    if is_user_file {
                        user_file_words.insert(word.clone());
                    }
                    list.user_words.insert(word);
                }
            }
            let target = if is_user_file {
                &mut user_removed
            } else {
                &mut shipped_removed
            };
            target.extend(read_removed_words(&document));
        }
        shipped_removed.retain(|word| !user_file_words.contains(word));
        list.removed_words.extend(user_removed);
        list.removed_words.extend(shipped_removed);
        list.user_words
            .retain(|word| !list.removed_words.contains(word));
        list.rebuild_dash_index();
        list.reload_use_always_list()?;
        Ok(list)
    }

    /// Re-read `<language>_UseAlways.xml`, dropping any prior pairs.
    pub fn reload_use_always_list(&mut self) -> Result<(), SpellCheckError> {
        self.use_always_list.clear();
        if !self.remember_use_always_list {
            return Ok(());
        }
        let path = use_always_list_path(&self.folder, &self.language_name);
        for (from, to) in read_use_always_list(&path)? {
            self.use_always_list.entry(from).or_insert(to);
        }
        Ok(())
    }

    /// The loaded "use always" pairs.
    pub fn use_always_list(&self) -> &HashMap<String, String> {
        &self.use_always_list
    }

    /// Persist a "use always" pair (`UseAlwaysListAdd`).
    pub fn use_always_list_add(&mut self, key: &str, value: &str) -> Result<(), SpellCheckError> {
        self.save_use_always_list(Some((key, value)), None)
    }

    /// Remove a "use always" pair (`UseAlwaysListRemove`).
    pub fn use_always_list_remove(&mut self, key: &str) -> Result<(), SpellCheckError> {
        self.save_use_always_list(None, Some(key))
    }

    fn save_use_always_list(
        &mut self,
        new_pair: Option<(&str, &str)>,
        old_key: Option<&str>,
    ) -> Result<(), SpellCheckError> {
        if !self.remember_use_always_list {
            return Ok(());
        }
        if let Some((key, value)) = new_pair {
            let key = key.trim();
            if !self.use_always_list.contains_key(key) {
                self.use_always_list
                    .insert(key.to_string(), value.trim().to_string());
            }
        }
        if let Some(old_key) = old_key {
            let old_key = old_key.trim();
            if self.use_always_list.contains_key(old_key) {
                self.use_always_list.remove(old_key);
            }
        }
        write_use_always_list(
            &use_always_list_path(&self.folder, &self.language_name),
            &self.use_always_list,
        )
    }

    fn rebuild_dash_index(&mut self) {
        self.words_with_dashes_or_periods.clear();
        self.words_by_part.clear();
        let mut unified: Vec<String> = self.names.iter().cloned().collect();
        unified.extend(self.name_list.multi_names().iter().cloned());
        unified.extend(self.user_words.iter().cloned());
        unified.extend(self.user_phrases.iter().cloned());
        for word in unified {
            if word.contains('.') || word.contains('-') {
                self.add_word_with_dashes_or_periods(&word);
            }
        }
    }

    fn add_word_with_dashes_or_periods(&mut self, word: &str) {
        if !self.words_with_dashes_or_periods.insert(word.to_string()) {
            return;
        }
        for part in word.split(['.', '-']).filter(|part| !part.is_empty()) {
            self.words_by_part
                .entry(part.to_string())
                .or_default()
                .push(word.to_string());
        }
    }

    fn remove_word_with_dashes_or_periods(&mut self, word: &str) {
        if !self.words_with_dashes_or_periods.remove(word) {
            return;
        }
        for part in word.split(['.', '-']).filter(|part| !part.is_empty()) {
            if let Some(words) = self.words_by_part.get_mut(part) {
                words.retain(|candidate| candidate != word);
                if words.is_empty() {
                    self.words_by_part.remove(part);
                }
            }
        }
    }

    /// True when the token is a known single-word name (with optional straight quotes).
    pub fn has_name(&self, word: &str) -> bool {
        self.names.contains(word)
            || ((word.starts_with('\'') || word.ends_with('\''))
                && self.names.contains(word.trim_matches('\'')))
    }

    fn is_part_of_known_dash_or_period_name(&self, word: &str, text: &str) -> bool {
        if word.is_empty() {
            return false;
        }
        let Some(combined_words) = self.words_by_part.get(word) else {
            return false;
        };
        combined_words
            .iter()
            .any(|combined| text.contains(combined.as_str()))
    }

    /// Extended name match: uppercase names, apostrophe forms, multi-word names
    /// and parts of known hyphenated/dotted names occurring in the text.
    pub fn has_name_extended(&self, word: &str, text: &str) -> bool {
        self.names_upper.contains(word)
            || self.names_with_apostrophe.contains(word)
            || self.name_list.is_in_names_multi_word_list(text, word)
            || self.is_part_of_known_dash_or_period_name(word, text)
    }

    /// True when the token is in the user word list.
    pub fn has_user_word(&self, word: &str) -> bool {
        if self.user_words.is_empty() {
            return false;
        }
        let normalized = normalize_user_dictionary_word(word);
        self.user_words.contains(&normalized)
            || ((normalized.starts_with('\'') || normalized.ends_with('\''))
                && self.user_words.contains(normalized.trim_matches('\'')))
    }

    /// True when the word was removed from the dictionary.
    pub fn is_removed_word(&self, word: &str) -> bool {
        if self.removed_words.is_empty() || word.is_empty() {
            return false;
        }
        self.removed_words
            .contains(&normalize_user_dictionary_word(word))
    }

    /// True when the token lies inside a user phrase occurring in `text`.
    pub fn is_word_in_user_phrases(&self, word: &SpellCheckWord, text: &str) -> bool {
        if self.user_phrases.is_empty() || text.is_empty() {
            return false;
        }
        let text_chars: Vec<char> = text.chars().collect();
        for phrase in &self.user_phrases {
            let phrase_chars: Vec<char> = phrase.chars().collect();
            if phrase_chars.is_empty() || phrase_chars.len() > text_chars.len() {
                continue;
            }
            for start in 0..=text_chars.len() - phrase_chars.len() {
                let matches = text_chars[start..start + phrase_chars.len()]
                    .iter()
                    .zip(&phrase_chars)
                    .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()));
                if matches
                    && word.index >= start
                    && word.index + word.length <= start + phrase_chars.len()
                {
                    return true;
                }
            }
        }
        false
    }

    /// Neighbour-based phrase lookup used by the interactive checker.
    pub fn is_word_in_user_phrases_at(&self, index: usize, words: &[SpellCheckWord]) -> bool {
        if self.user_phrases.is_empty() || index >= words.len() {
            return false;
        }
        let current = normalize_user_dictionary_word(&words[index].text);
        let prev = if index > 0 {
            normalize_user_dictionary_word(&words[index - 1].text)
        } else {
            "-".to_string()
        };
        let next = if index < words.len() - 1 {
            normalize_user_dictionary_word(&words[index + 1].text)
        } else {
            "-".to_string()
        };
        self.user_phrases.contains(&format!("{current} {next}"))
            || self.user_phrases.contains(&format!("{prev} {current}"))
    }

    /// Add a name to the in-memory lists and persist it.
    pub fn add_name(&mut self, word: &str) -> Result<bool, SpellCheckError> {
        if word.is_empty() || self.names.contains(word) {
            return Ok(false);
        }
        self.names.insert(word.to_string());
        self.names_upper.insert(word.to_uppercase());
        if self.language_name.starts_with("en_") && !word.ends_with('s') {
            self.names.insert(format!("{word}s"));
            self.names_upper.insert(format!("{}S", word.to_uppercase()));
        }
        if !word.ends_with('s') {
            self.names_with_apostrophe.insert(format!("{word}'s"));
            self.names_upper
                .insert(format!("{}'S", word.to_uppercase()));
        }
        if !word.ends_with('\'') {
            self.names_with_apostrophe.insert(format!("{word}'"));
        }
        if word.contains('.') || word.contains('-') {
            self.add_word_with_dashes_or_periods(word);
        }
        self.name_list.add(word)?;
        Ok(true)
    }

    /// Remove a name from the in-memory lists and persist it.
    pub fn remove_name(&mut self, word: &str) -> Result<(), SpellCheckError> {
        let known = self.names.contains(word) || self.name_list.multi_names().contains(word);
        if word.chars().count() <= 1 || !known {
            return Ok(());
        }
        self.name_list.remove(word)?;
        self.names.remove(word);
        self.names_upper.remove(&word.to_uppercase());
        if self.language_name.starts_with("en_") && !word.ends_with('s') {
            self.names.remove(&format!("{word}s"));
            self.names_upper
                .remove(&format!("{}S", word.to_uppercase()));
        }
        if !word.ends_with('s') {
            self.names_with_apostrophe.remove(&format!("{word}'s"));
            self.names_upper
                .remove(&format!("{}'S", word.to_uppercase()));
        }
        if !word.ends_with('\'') {
            self.names_with_apostrophe.remove(&format!("{word}'"));
        }
        if !self.user_words.contains(word) && !self.user_phrases.contains(word) {
            self.remove_word_with_dashes_or_periods(word);
        }
        Ok(())
    }

    /// Add a word or phrase to the user list and persist it.
    pub fn add_user_word(&mut self, word: &str) -> Result<bool, SpellCheckError> {
        let normalized = normalize_user_dictionary_word(word);
        if normalized.is_empty() || self.user_words.contains(&normalized) {
            return Ok(false);
        }
        if normalized.contains(' ') {
            self.user_phrases.insert(normalized.clone());
        } else {
            self.user_words.insert(normalized.clone());
        }
        self.removed_words.remove(&normalized);
        add_to_user_dictionary(&self.folder, &self.language_name, &normalized)?;
        Ok(true)
    }

    /// Remove a word or phrase from the user list and persist it.
    pub fn remove_user_word(&mut self, word: &str) -> Result<(), SpellCheckError> {
        let normalized = normalize_user_dictionary_word(word);
        self.user_words.remove(&normalized);
        self.user_phrases.remove(&normalized);
        remove_from_user_dictionary(&self.folder, &self.language_name, &normalized)?;
        Ok(())
    }

    /// The language name the lists were loaded for.
    pub fn language_name(&self) -> &str {
        &self.language_name
    }

    /// The dictionary folder the lists were loaded from.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// Counters a scan reports, matching upstream `SpellChecker.NoOfSkippedWords`,
/// `SpellCheckManager.NoOfCorrectWords` and `SpellCheckManager.NoOfNames`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpellCheckCounters {
    /// Tokens accepted because they are on the session ignore list.
    pub skipped_words: usize,
    /// Tokens accepted as correctly spelled.
    pub correct_words: usize,
    /// Tokens accepted because they are names.
    pub names: usize,
}

/// The verdict for one token checked with the interactive-checker rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordVerdict {
    /// Whether the token is accepted.
    pub correct: bool,
    /// Change-all replacement for a rejected token, when one applies.
    pub replacement: Option<String>,
}

/// The first rejected token found while scanning a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanMatch {
    /// Index of the token in the paragraph's token list.
    pub word_index: usize,
    /// The rejected token; index and length are character offsets.
    pub word: SpellCheckWord,
    /// Change-all replacement, when one applies. Suggestions are then empty.
    pub replacement: Option<String>,
    /// Dictionary suggestions when no change-all replacement applies.
    pub suggestions: Vec<String>,
}

/// A paragraph scanned with automatic change-all replacements applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParagraphScan {
    /// The paragraph text after automatic replacements.
    pub text: String,
    /// How many automatic replacements were applied.
    pub replaced: usize,
    /// The first issue that still needs the user, if any.
    pub issue: Option<ScanMatch>,
}

/// The framework-independent spell checker.
///
/// Holds a [`DictionaryBackend`], the optional word/name lists for one
/// language, the per-session skip list and the dictionary answer cache.
pub struct SpellChecker {
    backend: Box<dyn DictionaryBackend>,
    word_lists: Option<WordLists>,
    language_name: String,
    abbreviations: HashSet<String>,
    skip_all_list: HashSet<String>,
    change_all_dictionary: HashMap<String, String>,
    dictionary_answers: RefCell<HashMap<String, bool>>,
    no_of_skipped_words: Cell<usize>,
    no_of_correct_words: Cell<usize>,
    no_of_names: Cell<usize>,
    treat_in_apostrophe_as_ing: bool,
    remember_use_always_list: bool,
}

impl SpellChecker {
    /// A checker with no word lists and the default settings.
    pub fn new(backend: Box<dyn DictionaryBackend>) -> Self {
        Self::with_config(backend, SpellCheckConfig::default())
    }

    /// A checker configured with [`SpellCheckConfig`].
    pub fn with_config(backend: Box<dyn DictionaryBackend>, config: SpellCheckConfig) -> Self {
        Self {
            backend,
            word_lists: None,
            language_name: String::new(),
            abbreviations: HashSet::new(),
            skip_all_list: HashSet::new(),
            change_all_dictionary: HashMap::new(),
            dictionary_answers: RefCell::new(HashMap::new()),
            no_of_skipped_words: Cell::new(0),
            no_of_correct_words: Cell::new(0),
            no_of_names: Cell::new(0),
            treat_in_apostrophe_as_ing: config.treat_in_apostrophe_as_ing,
            remember_use_always_list: config.remember_use_always_list,
        }
    }

    /// Load the word, name, removed-word and abbreviation lists for a language.
    ///
    /// An empty `language_name` clears the word lists, matching upstream
    /// `Initialize` with an empty language code. Persisted "use always" pairs
    /// from `<language>_UseAlways.xml` are applied to the change-all map, like
    /// upstream `SpellChecker.LoadWordLists`.
    pub fn load_language(
        &mut self,
        folder: &Path,
        language_name: &str,
    ) -> Result<(), SpellCheckError> {
        self.skip_all_list.clear();
        self.change_all_dictionary.clear();
        self.dictionary_answers.get_mut().clear();
        self.abbreviations = load_abbreviations(folder, language_name);
        self.language_name = language_name.to_string();
        self.word_lists = if language_name.is_empty() {
            None
        } else {
            Some(WordLists::load_with_remember(
                folder,
                language_name,
                self.remember_use_always_list,
            )?)
        };
        self.apply_use_always_pairs();
        Ok(())
    }

    fn apply_use_always_pairs(&mut self) {
        let Some(lists) = &self.word_lists else {
            return;
        };
        for (from, to) in lists.use_always_list() {
            self.change_all_dictionary.insert(from.clone(), to.clone());
        }
    }

    /// Re-read `<language>_UseAlways.xml` and replace the change-all map with
    /// the persisted pairs (`SpellChecker.ReloadUseAlwaysList`).
    ///
    /// Session-only pairs are dropped, like upstream.
    pub fn reload_use_always_list(&mut self) -> Result<(), SpellCheckError> {
        self.change_all_dictionary.clear();
        if let Some(lists) = &mut self.word_lists {
            lists.reload_use_always_list()?;
        }
        self.apply_use_always_pairs();
        Ok(())
    }

    /// The loaded word lists, if any.
    pub fn word_lists(&self) -> Option<&WordLists> {
        self.word_lists.as_ref()
    }

    /// Mutable access to the loaded word lists, if any.
    pub fn word_lists_mut(&mut self) -> Option<&mut WordLists> {
        self.word_lists.as_mut()
    }

    /// The language whose lists were loaded.
    pub fn language_name(&self) -> &str {
        &self.language_name
    }

    /// Record the language code without loading word lists from a folder.
    ///
    /// The language controls the English `in'` rule and nothing else; a caller
    /// with no dictionary folder (dictionary backend only) sets it here.
    pub fn set_language_name(&mut self, language_name: impl Into<String>) {
        self.language_name = language_name.into();
    }

    /// How many tokens were skipped because they were on the ignore list.
    pub fn no_of_skipped_words(&self) -> usize {
        self.no_of_skipped_words.get()
    }

    /// How many tokens the interactive checker accepted as correct.
    pub fn no_of_correct_words(&self) -> usize {
        self.no_of_correct_words.get()
    }

    /// How many tokens the interactive checker accepted as names.
    pub fn no_of_names(&self) -> usize {
        self.no_of_names.get()
    }

    /// A snapshot of the scan counters.
    pub fn counters(&self) -> SpellCheckCounters {
        SpellCheckCounters {
            skipped_words: self.no_of_skipped_words.get(),
            correct_words: self.no_of_correct_words.get(),
            names: self.no_of_names.get(),
        }
    }

    /// Restore a counter snapshot, e.g. when a spell-check undo step runs.
    pub fn restore_counters(&self, counters: SpellCheckCounters) {
        self.no_of_skipped_words.set(counters.skipped_words);
        self.no_of_correct_words.set(counters.correct_words);
        self.no_of_names.set(counters.names);
    }

    /// The loaded change-all pairs.
    pub fn change_all_pairs(&self) -> &HashMap<String, String> {
        &self.change_all_dictionary
    }

    /// True when the word is on the session ignore list (case-insensitive).
    pub fn is_ignored_word(&self, word: &str) -> bool {
        self.skip_contains(word)
    }

    fn skip_contains(&self, word: &str) -> bool {
        self.skip_all_list.contains(&word.to_lowercase())
    }

    fn insert_skip(&mut self, word: &str) {
        self.skip_all_list.insert(word.to_lowercase());
    }

    /// The case variants upstream stores for an ignore-list word: the word
    /// itself, lowercase, uppercase and, for words longer than one character,
    /// title case.
    fn ignore_variants(word: &str) -> Vec<String> {
        let mut variants = vec![word.to_string(), word.to_lowercase(), word.to_uppercase()];
        let mut chars = word.chars();
        if let Some(first) = chars.next()
            && word.chars().count() > 1
        {
            let mut title = first.to_uppercase().collect::<String>();
            title.push_str(&chars.as_str().to_lowercase());
            variants.push(title);
        }
        variants
    }

    /// Ignore `word` for the rest of the session (all case variants).
    pub fn add_ignore_word(&mut self, word: &str) {
        if word.trim().is_empty() {
            return;
        }
        self.no_of_skipped_words
            .set(self.no_of_skipped_words.get() + 1);
        for variant in Self::ignore_variants(word) {
            self.insert_skip(&variant);
        }
    }

    /// Reverse [`Self::add_ignore_word`] for one word. The skipped-word counter is
    /// left alone, like upstream (the caller restores counters from a snapshot).
    pub fn remove_ignore_word(&mut self, word: &str) {
        if word.trim().is_empty() {
            return;
        }
        for variant in Self::ignore_variants(word) {
            self.skip_all_list.remove(&variant.to_lowercase());
        }
    }

    /// Add a change-all pair and persist it in `<language>_UseAlways.xml`.
    ///
    /// Matches upstream `SpellCheckManager.ChangeAllWord`: whitespace-only or
    /// equal pairs are ignored, an existing key keeps its first value, and the
    /// pair is written to the "use always" list only when the key is new.
    /// Returns whether the pair was added to the in-memory map.
    pub fn add_change_all_word(
        &mut self,
        from_word: &str,
        to_word: &str,
    ) -> Result<bool, SpellCheckError> {
        if from_word.trim().is_empty() || to_word.trim().is_empty() {
            return Ok(false);
        }
        let from = from_word.trim();
        let to = to_word.trim();
        if from == to {
            return Ok(false);
        }
        if self.change_all_dictionary.contains_key(from) {
            return Ok(false);
        }
        self.change_all_dictionary
            .insert(from.to_string(), to.to_string());
        if let Some(lists) = &mut self.word_lists {
            lists.use_always_list_add(from, to)?;
        }
        Ok(true)
    }

    /// Add a change-all pair for this session only, without touching
    /// `<language>_UseAlways.xml`.
    ///
    /// Applies the same whitespace, equal-pair and first-key-wins guards as
    /// [`Self::add_change_all_word`] and returns whether the pair was added.
    pub fn add_session_change_all_word(&mut self, from_word: &str, to_word: &str) -> bool {
        if from_word.trim().is_empty() || to_word.trim().is_empty() {
            return false;
        }
        let from = from_word.trim();
        let to = to_word.trim();
        if from == to || self.change_all_dictionary.contains_key(from) {
            return false;
        }
        self.change_all_dictionary
            .insert(from.to_string(), to.to_string());
        true
    }

    /// Remove a change-all pair and drop it from `<language>_UseAlways.xml`.
    ///
    /// Matches upstream `SpellChecker.RemoveChangeAllWord`: the in-memory key
    /// is removed exactly as given, while the save helper trims the key.
    pub fn remove_change_all_word(&mut self, from_word: &str) -> Result<(), SpellCheckError> {
        if from_word.is_empty() {
            return Ok(());
        }
        self.change_all_dictionary.remove(from_word);
        if let Some(lists) = &mut self.word_lists {
            lists.use_always_list_remove(from_word)?;
        }
        Ok(())
    }

    /// Add a name to the names list and persist it.
    pub fn add_to_names(&mut self, word: &str) -> Result<bool, SpellCheckError> {
        match &mut self.word_lists {
            Some(lists) => lists.add_name(word),
            None => Ok(false),
        }
    }

    /// Remove a name from the names list and persist the removal.
    pub fn remove_from_names(&mut self, word: &str) -> Result<(), SpellCheckError> {
        if let Some(lists) = &mut self.word_lists {
            lists.remove_name(word)?;
        }
        Ok(())
    }

    /// Add a word to the user dictionary and persist it.
    pub fn add_user_word(&mut self, word: &str) -> Result<bool, SpellCheckError> {
        match &mut self.word_lists {
            Some(lists) => lists.add_user_word(word),
            None => Ok(false),
        }
    }

    /// Remove a word from the user dictionary and persist it.
    pub fn remove_user_word(&mut self, word: &str) -> Result<(), SpellCheckError> {
        if let Some(lists) = &mut self.word_lists {
            lists.remove_user_word(word)?;
        }
        Ok(())
    }

    /// True when the word was removed from the dictionary (`<removed>` list).
    pub fn is_removed_word(&self, word: &str) -> bool {
        self.word_lists
            .as_ref()
            .is_some_and(|lists| lists.is_removed_word(word))
    }

    fn check_with_dictionary_engine(&self, word: &str) -> Result<bool, SpellCheckError> {
        let verdicts = self.backend.check_words(&[word.to_string()])?;
        match verdicts.as_slice() {
            [verdict] => Ok(verdict.correct),
            other => Err(SpellCheckError::Backend(format!(
                "spell-check backend returned {} verdict(s) for one word",
                other.len()
            ))),
        }
    }

    fn check_with_dictionary(&self, word: &str) -> Result<bool, SpellCheckError> {
        let cached = self.dictionary_answers.borrow().get(word).copied();
        if let Some(correct) = cached {
            return Ok(correct);
        }
        let mut correct = self.check_with_dictionary_engine(word)?;
        if !correct && word.contains(TYPOGRAPHIC_APOSTROPHE) {
            correct = self.check_with_dictionary_engine(&to_straight_apostrophe(word))?;
        }
        self.store_dictionary_answer(word, correct);
        Ok(correct)
    }

    fn store_dictionary_answer(&self, word: &str, correct: bool) {
        let mut cache = self.dictionary_answers.borrow_mut();
        if cache.len() >= MAX_DICTIONARY_ANSWERS {
            cache.clear();
        }
        cache.insert(word.to_string(), correct);
    }

    /// Judge a batch of words, filling the answer cache with one backend call.
    ///
    /// Equivalent to calling [`Self::is_word_correct`] for each word, but an
    /// external ispell backend is started once for the whole batch instead of
    /// once per word. Words already cached are not sent again.
    pub fn prefetch_dictionary(&self, words: &[String]) -> Result<(), SpellCheckError> {
        let mut seen = HashSet::new();
        let mut pending: Vec<String> = Vec::new();
        {
            let cache = self.dictionary_answers.borrow();
            for word in words {
                if !cache.contains_key(word) && seen.insert(word.clone()) {
                    pending.push(word.clone());
                }
            }
        }
        if pending.is_empty() {
            return Ok(());
        }
        let verdicts = self.backend.check_words(&pending)?;
        if verdicts.len() != pending.len() {
            return Err(SpellCheckError::Backend(format!(
                "spell-check backend returned {} verdict(s) for {} word(s)",
                verdicts.len(),
                pending.len()
            )));
        }
        let mut correct_results = vec![false; pending.len()];
        let mut straight_pending: Vec<String> = Vec::new();
        let mut needs_straight: Vec<usize> = Vec::new();
        for (index, (word, verdict)) in pending.iter().zip(&verdicts).enumerate() {
            if verdict.correct {
                correct_results[index] = true;
            } else if word.contains(TYPOGRAPHIC_APOSTROPHE) {
                needs_straight.push(index);
                let straight = to_straight_apostrophe(word);
                if !straight_pending.contains(&straight) {
                    straight_pending.push(straight);
                }
            }
        }
        let straight_verdicts = if straight_pending.is_empty() {
            Vec::new()
        } else {
            let results = self.backend.check_words(&straight_pending)?;
            if results.len() != straight_pending.len() {
                return Err(SpellCheckError::Backend(format!(
                    "spell-check backend returned {} verdict(s) for {} word(s)",
                    results.len(),
                    straight_pending.len()
                )));
            }
            results
        };
        for index in needs_straight {
            let straight = to_straight_apostrophe(&pending[index]);
            if let Some(position) = straight_pending.iter().position(|word| word == &straight) {
                correct_results[index] = straight_verdicts[position].correct;
            }
        }
        for (word, correct) in pending.iter().zip(correct_results) {
            self.store_dictionary_answer(word, correct);
        }
        for (word, verdict) in straight_pending.iter().zip(&straight_verdicts) {
            self.store_dictionary_answer(word, verdict.correct);
        }
        Ok(())
    }

    /// Pre-populate the dictionary cache for every word variant that checking
    /// `texts` can ask the dictionary about, so the following context checks run
    /// without starting a new backend process per word.
    pub fn prefetch_texts(&self, texts: &[&str]) -> Result<(), SpellCheckError> {
        let mut candidates: Vec<String> = Vec::new();
        for text in texts {
            for token in split_words(text) {
                candidates.push(token.text.clone());
                let trimmed = token.text.trim_matches('\'');
                if !trimmed.is_empty() && trimmed != token.text {
                    candidates.push(trimmed.to_string());
                }
                let chars: Vec<char> = trimmed.chars().collect();
                if chars.len() >= 2 && chars[0].is_uppercase() && !chars[1].is_uppercase() {
                    let mut lower = String::new();
                    lower.extend(chars[0].to_lowercase());
                    lower.extend(&chars[1..]);
                    candidates.push(lower);
                }
                if self.treat_in_apostrophe_as_ing
                    && self.language_name.to_ascii_lowercase().starts_with("en")
                {
                    let chars: Vec<char> = token.text.chars().collect();
                    if chars.len() > 3 {
                        let tail: String = chars[chars.len() - 3..].iter().collect();
                        if tail.eq_ignore_ascii_case("in'")
                            && chars[chars.len() - 4].is_alphabetic()
                        {
                            let mut stem: String = chars[..chars.len() - 1].iter().collect();
                            stem.push('g');
                            candidates.push(stem);
                        }
                    }
                }
            }
        }
        self.prefetch_dictionary(&candidates)
    }

    fn is_english_in_apostrophe_actually_ing(&self, word: &str) -> Result<bool, SpellCheckError> {
        if !self.treat_in_apostrophe_as_ing {
            return Ok(false);
        }
        if !self.language_name.to_ascii_lowercase().starts_with("en") {
            return Ok(false);
        }
        let chars: Vec<char> = word.chars().collect();
        if chars.len() <= 3 {
            return Ok(false);
        }
        let tail: String = chars[chars.len() - 3..].iter().collect();
        if !tail.eq_ignore_ascii_case("in'") || !chars[chars.len() - 4].is_alphabetic() {
            return Ok(false);
        }
        let mut stem: String = chars[..chars.len() - 1].iter().collect();
        stem.push('g');
        self.do_spell(&stem)
    }

    /// Spell-check one word against the dictionary, removed-word list and
    /// configured `in'` rule (no token/context skip rules).
    pub fn is_word_correct(&self, word: &str) -> Result<bool, SpellCheckError> {
        if word.trim().is_empty() {
            return Ok(true);
        }
        if ALLOWED_TOKENS.contains(&word) {
            return Ok(true);
        }
        if self.is_removed_word(word) {
            return Ok(false);
        }
        if self.check_with_dictionary(word)? {
            return Ok(true);
        }
        self.is_english_in_apostrophe_actually_ing(word)
    }

    /// Check the word against the dictionary only (the `DoSpell` entry point).
    pub fn do_spell(&self, word: &str) -> Result<bool, SpellCheckError> {
        if self.is_removed_word(word) {
            return Ok(false);
        }
        self.check_with_dictionary(word)
    }

    fn is_name(&self, word: &str, text: &str) -> bool {
        let Some(lists) = &self.word_lists else {
            return false;
        };
        if lists.has_name(word) {
            return true;
        }
        lists.has_name_extended(word, text)
    }

    fn has_user_word(&self, word: &str) -> bool {
        self.word_lists
            .as_ref()
            .is_some_and(|lists| lists.has_user_word(word))
    }

    fn is_lowercase_only_word_at_sentence_start(
        &self,
        spell_check_word: &SpellCheckWord,
        text: &str,
    ) -> Result<bool, SpellCheckError> {
        let word = spell_check_word.text.trim_matches('\'');
        let chars: Vec<char> = word.chars().collect();
        if chars.len() < 2 || !chars[0].is_uppercase() || chars[1].is_uppercase() {
            return Ok(false);
        }
        if !is_at_sentence_start(spell_check_word.index, text, Some(&self.abbreviations)) {
            return Ok(false);
        }
        let mut lower = String::new();
        lower.extend(chars[0].to_lowercase());
        lower.extend(&chars[1..]);
        self.do_spell(&lower)
    }

    /// Context rules shared by both check paths, in upstream order: ignore
    /// list, e-mail/URL/hashtag, number, names, markup, user words and user
    /// phrases.
    ///
    /// `words` is `Some((tokens, index))` for the interactive checker, which
    /// counts names and looks up user phrases by neighbouring tokens; `None`
    /// for the text-based check used by find-misspelled callers.
    fn token_accepted_by_context_rules(
        &self,
        spell_check_word: &SpellCheckWord,
        text: &str,
        words: Option<(&[SpellCheckWord], usize)>,
    ) -> bool {
        let word = spell_check_word.text.as_str();
        if self.skip_contains(word)
            || ((word.starts_with('\'') || word.ends_with('\''))
                && self.skip_contains(word.trim_matches('\'')))
        {
            self.no_of_skipped_words
                .set(self.no_of_skipped_words.get() + 1);
            return true;
        }
        if is_email_url_or_hash_tag(word) {
            return true;
        }
        if is_number(word) {
            return true;
        }
        if self.is_name(word, text) {
            if words.is_some() {
                self.no_of_names.set(self.no_of_names.get() + 1);
            }
            return true;
        }
        if is_part_of_html_or_assa_tag(spell_check_word, text) {
            return true;
        }
        if self.has_user_word(word) {
            return true;
        }
        if let Some((tokens, index)) = words {
            if self
                .word_lists
                .as_ref()
                .is_some_and(|lists| lists.is_word_in_user_phrases_at(index, tokens))
            {
                return true;
            }
        } else if self
            .word_lists
            .as_ref()
            .is_some_and(|lists| lists.is_word_in_user_phrases(spell_check_word, text))
        {
            return true;
        }
        false
    }

    /// Check one token in the context of the full paragraph `text`.
    ///
    /// Applies, in upstream order: ignore list, e-mail/URL/hashtag, number,
    /// names, markup, user words, user phrases, dictionary, quote-wrapped retry,
    /// then the lowercase-word-at-sentence-start rule. This is the base
    /// `SpellChecker.IsWordCorrect(SpellCheckWord, text)` path: it neither
    /// counts names/correct words nor applies change-all replacements.
    pub fn is_word_correct_in_text(
        &self,
        spell_check_word: &SpellCheckWord,
        text: &str,
    ) -> Result<bool, SpellCheckError> {
        if self.token_accepted_by_context_rules(spell_check_word, text, None) {
            return Ok(true);
        }
        let word = spell_check_word.text.as_str();
        let mut is_correct = self.is_word_correct(word)?;
        if !is_correct {
            let trimmed = word.trim_matches('\'');
            if !trimmed.is_empty()
                && trimmed != word
                && (self.is_word_correct(trimmed)?
                    || self.is_name(trimmed, text)
                    || self.has_user_word(trimmed))
            {
                is_correct = true;
            }
        }
        if is_correct {
            return Ok(true);
        }
        self.is_lowercase_only_word_at_sentence_start(spell_check_word, text)
    }

    /// Check one token with the interactive-checker rules
    /// (`SpellCheckManager.IsWordCorrect`).
    ///
    /// Applies the same context rules as [`Self::is_word_correct_in_text`] but
    /// counts names, correct words and skipped words, looks up user phrases by
    /// neighbouring tokens, treats a change-all pair as a replacement instead
    /// of a correct word, and falls back to a trailing-apostrophe pair.
    pub fn check_word_in_text(
        &self,
        spell_check_word: &SpellCheckWord,
        text: &str,
        words: &[SpellCheckWord],
        word_index: usize,
    ) -> Result<WordVerdict, SpellCheckError> {
        if self.token_accepted_by_context_rules(spell_check_word, text, Some((words, word_index))) {
            return Ok(WordVerdict {
                correct: true,
                replacement: None,
            });
        }
        let word = spell_check_word.text.as_str();
        let mut is_correct =
            self.do_spell(word)? || self.is_english_in_apostrophe_actually_ing(word)?;
        if !is_correct {
            let trimmed = word.trim_matches('\'');
            if !trimmed.is_empty()
                && trimmed != word
                && (self.do_spell(trimmed)?
                    || self.is_name(trimmed, text)
                    || self.has_user_word(trimmed))
            {
                is_correct = true;
            }
        }
        is_correct =
            is_correct || self.is_lowercase_only_word_at_sentence_start(spell_check_word, text)?;
        if is_correct {
            self.no_of_correct_words
                .set(self.no_of_correct_words.get() + 1);
            return Ok(WordVerdict {
                correct: true,
                replacement: None,
            });
        }
        // Change-all pairs only replace misspelled words, so a stray pair on a
        // correctly spelled word cannot rewrite it.
        if let Some(replacement) = self.change_all_dictionary.get(word)
            && not_same_special_ending(spell_check_word, replacement, text)
        {
            return Ok(WordVerdict {
                correct: false,
                replacement: Some(replacement.clone()),
            });
        }
        let stem = word.trim_end_matches('\'');
        if stem.len() < word.len()
            && let Some(replacement) = self.change_all_dictionary.get(stem)
        {
            let suffix = &word[stem.len()..];
            return Ok(WordVerdict {
                correct: false,
                replacement: Some(format!("{replacement}{suffix}")),
            });
        }
        Ok(WordVerdict {
            correct: false,
            replacement: None,
        })
    }

    /// Scan `text` from token index `start_word_index` and return the first
    /// rejected token with its change-all replacement or suggestions
    /// (`SpellCheckManager.ScanLine`).
    pub fn scan_line(
        &self,
        text: &str,
        start_word_index: usize,
    ) -> Result<Option<ScanMatch>, SpellCheckError> {
        let words = split_words(text);
        for (index, word) in words.iter().enumerate().skip(start_word_index) {
            let verdict = self.check_word_in_text(word, text, &words, index)?;
            if !verdict.correct {
                let suggestions = if verdict.replacement.is_none() {
                    self.get_suggestions(&word.text)?
                } else {
                    Vec::new()
                };
                return Ok(Some(ScanMatch {
                    word_index: index,
                    word: word.clone(),
                    replacement: verdict.replacement,
                    suggestions,
                }));
            }
        }
        Ok(None)
    }

    /// Scan `text` from token index `start_word_index`, applying change-all
    /// replacements automatically (`SpellCheckManager.CheckSpellingAsync`).
    ///
    /// Stops at the first rejected token that has no automatic replacement and
    /// returns the paragraph text with every automatic replacement applied.
    /// A pair that keeps re-introducing its own key is stopped and reported as
    /// [`SpellCheckError::ChangeAll`] instead of growing the line without bound.
    pub fn scan_paragraph(
        &self,
        text: &str,
        start_word_index: usize,
    ) -> Result<ParagraphScan, SpellCheckError> {
        let mut current = text.to_string();
        let mut index = start_word_index;
        let mut replaced = 0usize;
        let budget = split_words(text).len().saturating_mul(4).saturating_add(64);
        loop {
            let Some(found) = self.scan_line(&current, index)? else {
                return Ok(ParagraphScan {
                    text: current,
                    replaced,
                    issue: None,
                });
            };
            let Some(replacement) = found.replacement.clone() else {
                return Ok(ParagraphScan {
                    text: current,
                    replaced,
                    issue: Some(found),
                });
            };
            if replaced >= budget {
                return Err(SpellCheckError::ChangeAll(format!(
                    "\"{}\" -> \"{}\" kept rewriting the line without converging",
                    found.word.text, replacement
                )));
            }
            let Some(updated) = replace_token(&current, &found.word, &replacement) else {
                return Ok(ParagraphScan {
                    text: current,
                    replaced,
                    issue: Some(ScanMatch {
                        replacement: None,
                        suggestions: Vec::new(),
                        ..found
                    }),
                });
            };
            current = updated;
            replaced += 1;
            index = found.word_index + 1;
        }
    }

    /// Split `text` and return every token the checker rejects in context.
    pub fn find_misspelled_words(
        &self,
        text: &str,
    ) -> Result<Vec<SpellCheckWord>, SpellCheckError> {
        let mut misspelled = Vec::new();
        for word in split_words(text) {
            if !self.is_word_correct_in_text(&word, text)? {
                misspelled.push(word);
            }
        }
        Ok(misspelled)
    }

    /// Suggestions for `word`, filtered so a removed word is never suggested.
    ///
    /// A word containing the typographic apostrophe is looked up in its
    /// straight-apostrophe form and the suggestions are mapped back, matching
    /// upstream `GetSuggestions`.
    pub fn get_suggestions(&self, word: &str) -> Result<Vec<String>, SpellCheckError> {
        let mut all = self.get_suggestions_batch(&[word.to_string()])?;
        Ok(all.pop().unwrap_or_default())
    }

    /// Suggestions for several words in one backend round-trip, in input order.
    ///
    /// Each entry has the same filtering and typographic-apostrophe mapping as
    /// [`Self::get_suggestions`]; duplicate queries are sent to the backend once.
    pub fn get_suggestions_batch(
        &self,
        words: &[String],
    ) -> Result<Vec<Vec<String>>, SpellCheckError> {
        let mut queries: Vec<String> = Vec::new();
        let mut query_positions: Vec<usize> = Vec::with_capacity(words.len());
        let mut maps_typographic: Vec<bool> = Vec::with_capacity(words.len());
        for word in words {
            let map = word.contains(TYPOGRAPHIC_APOSTROPHE);
            let query = if map {
                to_straight_apostrophe(word)
            } else {
                word.clone()
            };
            let position = match queries.iter().position(|known| known == &query) {
                Some(position) => position,
                None => {
                    queries.push(query);
                    queries.len() - 1
                }
            };
            query_positions.push(position);
            maps_typographic.push(map);
        }
        if queries.is_empty() {
            return Ok(Vec::new());
        }
        let verdicts = self.backend.check_words(&queries)?;
        if verdicts.len() != queries.len() {
            return Err(SpellCheckError::Backend(format!(
                "spell-check backend returned {} verdict(s) for {} word(s)",
                verdicts.len(),
                queries.len()
            )));
        }
        let mut results = Vec::with_capacity(words.len());
        for (word_index, _) in words.iter().enumerate() {
            let verdict = &verdicts[query_positions[word_index]];
            let map_typographic = maps_typographic[word_index];
            let mut seen = HashSet::new();
            let mut suggestions = Vec::new();
            for suggestion in &verdict.suggestions {
                let candidate = if map_typographic {
                    suggestion.replace('\'', &TYPOGRAPHIC_APOSTROPHE.to_string())
                } else {
                    suggestion.clone()
                };
                if self.is_removed_word(&candidate) {
                    continue;
                }
                if seen.insert(candidate.clone()) {
                    suggestions.push(candidate);
                }
            }
            results.push(suggestions);
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::MemoryBackend;

    fn word(text: &str, index: usize) -> SpellCheckWord {
        SpellCheckWord::new(text, index)
    }

    #[test]
    fn skip_rules_match_upstream() {
        assert!(is_email_url_or_hash_tag("a.b@example.com"));
        assert!(is_email_url_or_hash_tag("https://example.com/path"));
        assert!(is_email_url_or_hash_tag("Example.COM"));
        assert!(is_email_url_or_hash_tag("#tag_1"));
        assert!(!is_email_url_or_hash_tag("hello"));
        assert!(!is_email_url_or_hash_tag("a@b"));
        assert!(is_number("12,345.67"));
        assert!(is_number("-3"));
        assert!(is_number("50%"));
        assert!(is_number("$4.50"));
        assert!(is_number(""));
        assert!(!is_number("12a"));
        assert!(!is_number("word"));
    }

    #[test]
    fn sentence_start_handles_abbreviations_and_tags() {
        let abbreviations: HashSet<String> = ["bijv.".to_string()].into_iter().collect();
        assert!(is_at_sentence_start(0, "Hello.", None));
        assert!(is_at_sentence_start(7, "Hello. World", None));
        assert!(!is_at_sentence_start(9, "Hello. World", None));
        assert!(!is_at_sentence_start(
            13,
            "Dat is bijv. iets",
            Some(&abbreviations)
        ));
        assert!(is_at_sentence_start(
            8,
            "Dat is. Iets",
            Some(&abbreviations)
        ));
        assert!(!is_at_sentence_start(4, "o.a. Iets", Some(&HashSet::new())));
        assert!(!is_at_sentence_start(5, "o.a. Iets", None));
        assert!(!is_at_sentence_start(13, "<i>Hello</i> World", None));
        assert!(!is_at_sentence_start(12, "<i>Hello</i>. World", None));
        assert!(is_at_sentence_start(14, "<i>Hello</i>. World", None));
        assert!(is_at_sentence_start(0, "Nobody", None));
    }

    #[test]
    fn html_and_assa_tag_tokens_are_skipped() {
        let text = "<font color=\"red\">Hello</font>{\\i1}World";
        assert!(is_part_of_html_or_assa_tag(&word("color", 6), text));
        assert!(!is_part_of_html_or_assa_tag(&word("Hello", 19), text));
        assert!(is_part_of_html_or_assa_tag(&word("i1", 30), text));
        assert!(!is_part_of_html_or_assa_tag(&word("World", 35), text));
    }

    #[test]
    fn dictionary_rules_and_removed_words() {
        let mut dictionary = MemoryBackend::from_words(["hello", "world"]);
        dictionary.set_suggestions("helo", ["hello", "help"]);
        let mut checker = SpellChecker::new(Box::new(dictionary));
        assert!(checker.is_word_correct("hello").expect("checks"));
        assert!(!checker.is_word_correct("helo").expect("checks"));
        assert!(checker.is_word_correct(" ").expect("checks"));
        assert!(checker.is_word_correct("—").expect("checks"));
        assert_eq!(
            checker.get_suggestions("helo").expect("suggestions"),
            vec!["hello", "help"]
        );
        checker.add_ignore_word("Zzz");
        assert!(checker.is_ignored_word("zzz"));
        assert!(
            checker
                .is_word_correct_in_text(&word("zzz", 0), "zzz")
                .expect("checks")
        );
        assert_eq!(checker.no_of_skipped_words(), 2);
        checker.remove_ignore_word("ZZZ");
        assert!(!checker.is_ignored_word("zzz"));
    }

    #[test]
    fn in_apostrophe_rule_is_english_only_and_configurable() {
        let dictionary = MemoryBackend::from_words(["running"]);
        let mut checker = SpellChecker::with_config(
            Box::new(dictionary),
            SpellCheckConfig::default().with_treat_in_apostrophe_as_ing(true),
        );
        assert!(!checker.is_word_correct("runnin'").expect("checks"));
        checker
            .load_language(Path::new("/nonexistent-folder-xyz"), "en_US")
            .expect("no lists");
        assert!(checker.is_word_correct("runnin'").expect("checks"));
        assert!(!checker.is_word_correct("walkin'").expect("checks"));

        let mut disabled = SpellChecker::new(Box::new(MemoryBackend::from_words(["running"])));
        disabled
            .load_language(Path::new("/nonexistent-folder-xyz"), "en_US")
            .expect("no lists");
        assert!(!disabled.is_word_correct("runnin'").expect("checks"));
    }

    #[test]
    fn typographic_apostrophe_lookup_maps_suggestions() {
        let mut dictionary = MemoryBackend::from_words(["dell'artista"]);
        dictionary.set_suggestions("dell'artsta", ["dell'artista", "dell'arte"]);
        let checker = SpellChecker::new(Box::new(dictionary));
        assert!(checker.is_word_correct("dell’artista").expect("checks"));
        let suggestions = checker.get_suggestions("dell’artsta").expect("suggestions");
        assert_eq!(suggestions, vec!["dell’artista", "dell’arte"]);
    }

    #[test]
    fn user_phrases_and_names_skip_tokens() {
        let folder = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            folder.path().join("en_user.xml"),
            "<words><word>foo bar</word><word>Custom</word></words>",
        )
        .expect("write list");
        std::fs::write(
            folder.path().join("en_names.xml"),
            "<names><name>Alice</name><name>New York</name></names>",
        )
        .expect("write names");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["is", "nice"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        let text = "foo bar is nice";
        let words = split_words(text);
        assert_eq!(words.len(), 4);
        for token in &words {
            assert!(
                checker
                    .is_word_correct_in_text(token, text)
                    .expect("checks"),
                "token {token:?}"
            );
        }
        let sentence = "Alice visits New York";
        let tokens = split_words(sentence);
        assert!(
            checker
                .is_word_correct_in_text(&tokens[0], sentence)
                .expect("checks")
        );
        let text2 = "New York";
        let tokens2 = split_words(text2);
        assert!(
            checker
                .is_word_correct_in_text(&tokens2[0], text2)
                .expect("checks")
        );
    }

    #[test]
    fn lowercase_word_at_sentence_start_is_accepted_when_lowercase_is_known() {
        let dictionary = MemoryBackend::from_words(["oktober", "is", "mooi"]);
        let mut checker = SpellChecker::new(Box::new(dictionary));
        checker
            .load_language(Path::new("/nonexistent-folder-xyz"), "nl_NL")
            .expect("no lists");
        assert!(!checker.is_word_correct("Oktober").expect("checks"));
        let sentence = "Oktober is mooi";
        let tokens = split_words(sentence);
        assert!(
            checker
                .is_word_correct_in_text(&tokens[0], sentence)
                .expect("checks")
        );
        let mid = "Het is Oktober";
        let mid_tokens = split_words(mid);
        assert!(
            !checker
                .is_word_correct_in_text(&mid_tokens[2], mid)
                .expect("checks")
        );
    }

    #[test]
    fn not_same_special_ending_blocks_apostrophe_trimming() {
        let text = "lokin' at X";
        let word = word("lokin", 0);
        assert!(!not_same_special_ending(&word, "lokin'", text));
        assert!(not_same_special_ending(&word, "looking", text));
        let trimmed = "lokin'";
        assert_eq!(trimmed.len(), 6);
        let edge = SpellCheckWord::new("lokin", 0);
        assert!(not_same_special_ending(&edge, "lokin'", trimmed));
    }

    #[test]
    fn use_always_pairs_load_apply_and_persist() {
        let folder = tempfile::tempdir().expect("tempdir");
        let path = use_always_list_path(folder.path(), "en_US");
        write_use_always_list(
            &path,
            &HashMap::from([("teh".to_string(), "the".to_string())]),
        )
        .expect("writes");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["the", "cat"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        assert_eq!(
            checker.change_all_pairs().get("teh").map(String::as_str),
            Some("the")
        );

        let scan = checker.scan_paragraph("teh cat", 0).expect("scans");
        assert_eq!(scan.text, "the cat");
        assert_eq!(scan.replaced, 1);
        assert!(scan.issue.is_none());

        assert!(checker.add_change_all_word("dog", "dot").expect("adds"));
        assert!(
            !checker
                .add_change_all_word("dog", "dot")
                .expect("duplicate")
        );
        assert!(
            !checker
                .add_change_all_word("dog", "other")
                .expect("first pair wins")
        );
        assert!(!checker.add_change_all_word(" ", "x").expect("empty"));
        assert!(!checker.add_change_all_word("same", "same").expect("equal"));
        let saved = read_use_always_list(&path).expect("reads");
        assert_eq!(saved.get("dog").map(String::as_str), Some("dot"));
        assert_eq!(saved.get("teh").map(String::as_str), Some("the"));
        assert_eq!(
            checker.change_all_pairs().get("dog").map(String::as_str),
            Some("dot")
        );

        checker.remove_change_all_word("dog").expect("removes");
        assert!(!checker.change_all_pairs().contains_key("dog"));
        let saved = read_use_always_list(&path).expect("reads");
        assert!(!saved.contains_key("dog"));
        assert_eq!(saved.get("teh").map(String::as_str), Some("the"));
    }

    #[test]
    fn use_always_gating_respects_remember_setting() {
        let folder = tempfile::tempdir().expect("tempdir");
        let path = use_always_list_path(folder.path(), "en_US");
        write_use_always_list(
            &path,
            &HashMap::from([("teh".to_string(), "the".to_string())]),
        )
        .expect("writes");
        let mut checker = SpellChecker::with_config(
            Box::new(MemoryBackend::from_words(["the"])),
            SpellCheckConfig::default().with_remember_use_always_list(false),
        );
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        assert!(checker.change_all_pairs().is_empty());

        assert!(checker.add_change_all_word("teh", "the").expect("adds"));
        assert_eq!(
            checker.change_all_pairs().get("teh").map(String::as_str),
            Some("the")
        );
        let saved = read_use_always_list(&path).expect("reads");
        assert_eq!(
            saved.get("teh").map(String::as_str),
            Some("the"),
            "disk list is not rewritten when remembering is off"
        );
        assert_eq!(saved.len(), 1);

        checker.remove_change_all_word("teh").expect("removes");
        assert!(checker.change_all_pairs().is_empty());
        assert_eq!(
            read_use_always_list(&path)
                .expect("reads")
                .get("teh")
                .map(String::as_str),
            Some("the"),
            "disk list is not rewritten when remembering is off"
        );
    }

    #[test]
    fn session_change_all_pair_rewrites_without_writing_disk() {
        let folder = tempfile::tempdir().expect("tempdir");
        let path = use_always_list_path(folder.path(), "en_US");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["the", "cat"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        assert!(checker.add_session_change_all_word("teh", "the"));
        assert!(!checker.add_session_change_all_word("teh", "other"));
        assert!(!checker.add_session_change_all_word("same", "same"));
        assert!(!checker.add_session_change_all_word(" ", "the"));
        assert!(!path.exists(), "session pairs never touch the disk list");
        let scan = checker.scan_paragraph("teh cat", 0).expect("scans");
        assert_eq!(scan.text, "the cat");
        assert_eq!(scan.replaced, 1);
        assert!(scan.issue.is_none());
    }

    #[test]
    fn reload_use_always_list_replaces_session_pairs() {
        let folder = tempfile::tempdir().expect("tempdir");
        let path = use_always_list_path(folder.path(), "en_US");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["the"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        assert!(checker.add_change_all_word("teh", "the").expect("adds"));
        assert!(
            read_use_always_list(&path)
                .expect("reads")
                .contains_key("teh")
        );

        write_use_always_list(
            &path,
            &HashMap::from([("recieve".to_string(), "receive".to_string())]),
        )
        .expect("rewrites");
        checker.reload_use_always_list().expect("reloads");
        assert!(!checker.change_all_pairs().contains_key("teh"));
        assert_eq!(
            checker
                .change_all_pairs()
                .get("recieve")
                .map(String::as_str),
            Some("receive")
        );

        let mut bare = SpellChecker::new(Box::new(MemoryBackend::from_words(["the"])));
        assert!(bare.add_change_all_word("teh", "the").expect("adds"));
        bare.reload_use_always_list().expect("reloads");
        assert!(bare.change_all_pairs().is_empty());
    }

    #[test]
    fn load_language_reapplies_persisted_pairs_per_language() {
        let folder = tempfile::tempdir().expect("tempdir");
        write_use_always_list(
            &use_always_list_path(folder.path(), "en_US"),
            &HashMap::from([("teh".to_string(), "the".to_string())]),
        )
        .expect("writes en");
        write_use_always_list(
            &use_always_list_path(folder.path(), "de_DE"),
            &HashMap::from([("das".to_string(), "der".to_string())]),
        )
        .expect("writes de");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["the"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads en");
        assert!(checker.change_all_pairs().contains_key("teh"));
        checker
            .load_language(folder.path(), "de_DE")
            .expect("loads de");
        assert!(!checker.change_all_pairs().contains_key("teh"));
        assert!(checker.change_all_pairs().contains_key("das"));
        checker.load_language(folder.path(), "").expect("clears");
        assert!(checker.change_all_pairs().is_empty());
    }

    #[test]
    fn scan_line_reports_suggestions_and_first_issue() {
        let mut dictionary = MemoryBackend::from_words(["the", "cat"]);
        dictionary.set_suggestions("teh", ["the", "ten"]);
        dictionary.set_suggestions("dog", ["dot"]);
        let checker = SpellChecker::new(Box::new(dictionary));
        let found = checker
            .scan_line("the cat teh dog", 0)
            .expect("scans")
            .expect("issue");
        assert_eq!(found.word_index, 2);
        assert_eq!(found.word.text, "teh");
        assert!(found.replacement.is_none());
        assert_eq!(found.suggestions, vec!["the", "ten"]);
    }

    #[test]
    fn change_all_skips_correct_words_and_handles_apostrophes() {
        let folder = tempfile::tempdir().expect("tempdir");
        write_use_always_list(
            &use_always_list_path(folder.path(), "en_US"),
            &HashMap::from([
                ("and".to_string(), "&".to_string()),
                ("lokin".to_string(), "looking".to_string()),
            ]),
        )
        .expect("writes");
        let mut checker =
            SpellChecker::new(Box::new(MemoryBackend::from_words(["and", "looking"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");

        let verdict = checker
            .check_word_in_text(&word("and", 0), "and", &[word("and", 0)], 0)
            .expect("checks");
        assert!(verdict.correct);
        assert!(verdict.replacement.is_none());
        assert!(checker.scan_line("and", 0).expect("scans").is_none());

        let verdict = checker
            .check_word_in_text(&word("lokin'", 0), "lokin'", &[word("lokin'", 0)], 0)
            .expect("checks");
        assert!(!verdict.correct);
        assert_eq!(verdict.replacement.as_deref(), Some("looking'"));

        let special_folder = tempfile::tempdir().expect("tempdir");
        write_use_always_list(
            &use_always_list_path(special_folder.path(), "en_US"),
            &HashMap::from([("zokin".to_string(), "zokin'".to_string())]),
        )
        .expect("writes");
        let mut special = SpellChecker::new(Box::new(MemoryBackend::from_words(["ok"])));
        special
            .load_language(special_folder.path(), "en_US")
            .expect("loads");
        let verdict = special
            .check_word_in_text(&word("zokin", 0), "zokin' at X", &[word("zokin", 0)], 0)
            .expect("checks");
        assert!(!verdict.correct);
        assert!(
            verdict.replacement.is_none(),
            "special ending guard: {verdict:?}"
        );
    }

    #[test]
    fn counters_track_skipped_correct_and_names() {
        let folder = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            folder.path().join("en_names.xml"),
            "<names><name>Alice</name></names>",
        )
        .expect("write names");
        let mut dictionary = MemoryBackend::from_words(["hello", "world"]);
        dictionary.set_suggestions("teh", ["the"]);
        let mut checker = SpellChecker::new(Box::new(dictionary));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        checker.add_ignore_word("Zzz");

        let text = "Zzz Alice hello teh world";
        let found = checker.scan_line(text, 0).expect("scans").expect("issue");
        assert_eq!(found.word_index, 3);
        assert_eq!(found.word.text, "teh");
        assert_eq!(found.suggestions, vec!["the"]);
        assert_eq!(
            checker.counters(),
            SpellCheckCounters {
                skipped_words: 2,
                correct_words: 1,
                names: 1,
            }
        );

        checker.restore_counters(SpellCheckCounters::default());
        assert_eq!(checker.counters(), SpellCheckCounters::default());
    }

    #[test]
    fn scan_paragraph_stops_at_first_real_issue_after_automatic_replacements() {
        let folder = tempfile::tempdir().expect("tempdir");
        write_use_always_list(
            &use_always_list_path(folder.path(), "en_US"),
            &HashMap::from([("teh".to_string(), "the".to_string())]),
        )
        .expect("writes");
        let mut dictionary = MemoryBackend::from_words(["the", "cat"]);
        dictionary.set_suggestions("dog", ["dot"]);
        let mut checker = SpellChecker::new(Box::new(dictionary));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");

        let scan = checker.scan_paragraph("teh cat teh dog", 0).expect("scans");
        assert_eq!(scan.text, "the cat the dog");
        assert_eq!(scan.replaced, 2);
        let issue = scan.issue.expect("issue");
        assert_eq!(issue.word_index, 3);
        assert_eq!(issue.word.text, "dog");
        assert_eq!(issue.word.index, 12);
        assert!(issue.replacement.is_none());
        assert_eq!(issue.suggestions, vec!["dot"]);
    }

    #[test]
    fn scan_paragraph_rejects_non_converging_change_all_pairs() {
        let folder = tempfile::tempdir().expect("tempdir");
        write_use_always_list(
            &use_always_list_path(folder.path(), "en_US"),
            &HashMap::from([("foo".to_string(), "foo foo".to_string())]),
        )
        .expect("writes");
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["bar"])));
        checker
            .load_language(folder.path(), "en_US")
            .expect("loads");
        assert!(matches!(
            checker.scan_paragraph("foo", 0),
            Err(SpellCheckError::ChangeAll(_))
        ));
    }

    #[test]
    fn ignore_words_cover_case_variants() {
        let mut checker = SpellChecker::new(Box::new(MemoryBackend::from_words(["ok"])));
        checker.add_ignore_word("zaz");
        for variant in ["zaz", "Zaz", "ZAZ", "zAZ"] {
            assert!(checker.is_ignored_word(variant), "{variant}");
        }
        assert_eq!(checker.no_of_skipped_words(), 1);
        checker.remove_ignore_word("Zaz");
        for variant in ["zaz", "Zaz", "ZAZ"] {
            assert!(!checker.is_ignored_word(variant), "{variant}");
        }
        assert_eq!(checker.no_of_skipped_words(), 1);
    }
}
