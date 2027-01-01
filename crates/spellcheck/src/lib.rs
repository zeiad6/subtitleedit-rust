//! Subtitle spell checking, word lists, name lists, abbreviations and double-word/lines.
//!
//! This crate ports the spell-check engine the C# product keeps in
//! `Nikse.SubtitleEdit.UiLogic.SpellCheck` and `Nikse.SubtitleEdit.Core.Dictionaries`:
//! word-list/name-list XML files, the skip rules for numbers, URLs, e-mail, hashtags
//! and markup, sentence-start capitalization with abbreviations, removed dictionary
//! words and user phrases. Dictionary lookups go through the [`DictionaryBackend`]
//! trait; [`IspellBackend`] drives a local `enchant-2`, `hunspell` or `aspell` in
//! ispell pipe mode, and [`MemoryBackend`] is an in-memory dictionary for tests and
//! embedding. No dictionary data is bundled with the crate.
//!
//! The "do not break after" list files (`<lang>_NoBreakAfterList.xml` plus
//! the `<lang>_NoBreakAfterList_User.xml` overlay) and the `Utilities.CanBreak`
//! rules live in [`no_break_after`].

pub mod backend;
pub mod checker;
pub mod dictionary;
pub mod double;
pub mod no_break_after;
pub mod xml;

use std::path::PathBuf;

pub use backend::{
    DEFAULT_TIMEOUT, DictionaryBackend, IspellBackend, MAX_SUGGESTIONS, MemoryBackend, Verdict,
    find_system_backend, parse_ispell_output,
};
pub use checker::{
    MAX_DICTIONARY_ANSWERS, ParagraphScan, ScanMatch, SpellCheckCounters, SpellChecker, WordLists,
    WordVerdict, is_at_sentence_start, is_email_url_or_hash_tag, is_number,
    is_part_of_html_or_assa_tag, not_same_special_ending,
};
pub use dictionary::{
    MAX_LIST_BYTES, NameList, REMOVED_ELEMENT_NAME, SPLIT_CHARS, SpellCheckWord,
    add_to_user_dictionary, contains_letter, fix_extra_spaces, is_split_char, load_abbreviations,
    normalize_user_dictionary_word, read_removed_words, read_use_always_list, read_words,
    remove_from_user_dictionary, split_words, use_always_list_path, write_removed_words,
    write_use_always_list, write_words,
};
pub use double::{double_line_indices, double_lines, double_word_match, find_double_words};
pub use no_break_after::{
    FILE_NAME_SUFFIX, NoBreakAfterEntry, NoBreakAfterItem, NoBreakAfterListInfo,
    USER_FILE_NAME_SUFFIX, can_break, get_user_file_name, last_detected_portuguese_region,
    load_items, load_merged, no_break_after_list_info, no_break_after_list_path,
    no_break_after_list_user_path, preserve_added_items, save_items, save_user_changes,
    set_last_detected_portuguese_region,
};
pub use subtitle_formats::text::remove_html_tags;
pub use xml::{Document, Element, Node, XmlError};

/// A spell-check data or backend failure.
#[derive(Debug, thiserror::Error)]
pub enum SpellCheckError {
    /// A word-list, name-list or user-dictionary file could not be read or written.
    #[error("failed to access {path}: {source}")]
    Io {
        /// The file that failed.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A list file was not valid XML.
    #[error("failed to parse XML in {path}: {message}")]
    Xml {
        /// The file that failed to parse.
        path: PathBuf,
        /// A description of the parse failure.
        message: String,
    },
    /// The dictionary backend could not answer, timed out or misbehaved.
    #[error("spell-check backend error: {0}")]
    Backend(String),
    /// A change-all pair kept rewriting a line without making progress.
    #[error("change-all replacement did not converge: {0}")]
    ChangeAll(String),
    /// A no-break-after list entry has a regular expression that does not
    /// compile.
    #[error("invalid regex in no-break-after list: {0}")]
    InvalidRegex(String),
}

/// Behaviour switches for [`SpellChecker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellCheckConfig {
    /// English-only rule: accept words ending in `in'` as if they ended in `ing`
    /// (`runnin'` -> `running`). Off by default, like upstream
    /// `SpellCheckConfig.TreatInApostropheAsIng`.
    pub treat_in_apostrophe_as_ing: bool,
    /// Remember "use always" (change-all) pairs in `<language>_UseAlways.xml`.
    /// On by default, like upstream `ToolsSettings.RememberUseAlwaysList`.
    pub remember_use_always_list: bool,
}

impl Default for SpellCheckConfig {
    fn default() -> Self {
        Self {
            treat_in_apostrophe_as_ing: false,
            remember_use_always_list: true,
        }
    }
}

impl SpellCheckConfig {
    /// A config with every switch at its upstream default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enable or disable the `in'` -> `ing` rule.
    pub fn with_treat_in_apostrophe_as_ing(mut self, enabled: bool) -> Self {
        self.treat_in_apostrophe_as_ing = enabled;
        self
    }

    /// Enable or disable persisting "use always" pairs.
    pub fn with_remember_use_always_list(mut self, enabled: bool) -> Self {
        self.remember_use_always_list = enabled;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_upstream() {
        let config = SpellCheckConfig::new();
        assert!(!config.treat_in_apostrophe_as_ing);
        assert!(config.remember_use_always_list);
        assert_eq!(
            config.clone().with_treat_in_apostrophe_as_ing(true),
            SpellCheckConfig {
                treat_in_apostrophe_as_ing: true,
                remember_use_always_list: true,
            }
        );
        assert_eq!(
            config.with_remember_use_always_list(false),
            SpellCheckConfig {
                treat_in_apostrophe_as_ing: false,
                remember_use_always_list: false,
            }
        );
    }

    #[test]
    fn error_messages_name_the_path_or_backend() {
        let io = SpellCheckError::Io {
            path: PathBuf::from("x.xml"),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "gone"),
        };
        assert!(io.to_string().contains("x.xml"));
        let xml = SpellCheckError::Xml {
            path: PathBuf::from("y.xml"),
            message: "bad".to_string(),
        };
        assert!(xml.to_string().contains("y.xml"));
        let backend = SpellCheckError::Backend("boom".to_string());
        assert!(backend.to_string().contains("boom"));
    }
}
