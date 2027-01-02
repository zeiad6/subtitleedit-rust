//! Localization catalogue for the desktop application.
//!
//! This module provides a dependency-free localization system with Arabic (`ar`)
//! and English (`en`) message catalogues. All user-visible strings are referenced
//! by message ID with optional placeholders (e.g., `{count}`).
//!
//! Arabic plural forms follow CLDR rules: zero, one, two, few, many, other.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Supported UI languages.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// English (default, LTR)
    #[default]
    En,
    /// Arabic (RTL)
    Ar,
}

impl Language {
    /// All supported languages.
    pub const ALL: &[Language] = &[Language::En, Language::Ar];

    /// Language code for file names and serialization.
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Ar => "ar",
        }
    }

    /// Human-readable name in the language itself.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Ar => "العربية",
        }
    }

    /// Human-readable name in English.
    pub fn english_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Ar => "Arabic",
        }
    }

    /// Whether this language uses right-to-left layout.
    pub fn is_rtl(self) -> bool {
        matches!(self, Language::Ar)
    }

    /// Parse a language code (e.g., "en", "ar", "en-US").
    ///
    /// Only the primary subtag is compared: a longer code such as `arn`
    /// (Mapudungun) must not be mistaken for Arabic because it starts with
    /// the same two letters.
    pub fn parse(code: &str) -> Option<Self> {
        let primary = code
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match primary.as_str() {
            "ar" => Some(Language::Ar),
            "en" => Some(Language::En),
            _ => None,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

/// A message ID with optional parameter names for compile-time checking.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageId(String);

impl MessageId {
    /// Create a new message ID from a static string (preferred for compile-time constants).
    pub fn new(id: &'static str) -> Self {
        Self(id.to_string())
    }

    /// Create a new message ID from an owned string (for runtime keys).
    pub fn from_string(id: String) -> Self {
        Self(id)
    }

    /// Get the underlying string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl<'a> From<&'a str> for MessageId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

impl From<String> for MessageId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// A localized message with optional plural forms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalizedMessage {
    /// Simple message without plural variants.
    Simple(String),
    /// Message with plural variants for languages that need them.
    Plural {
        zero: Option<String>,
        one: String,
        two: Option<String>,
        few: Option<String>,
        many: Option<String>,
        other: String,
    },
}

impl LocalizedMessage {
    /// Format this message with the given parameters.
    ///
    /// For simple messages, this replaces `{key}` placeholders.
    /// For plural messages, `count` determines which form to use.
    pub fn format(&self, params: &[(&str, &str)]) -> String {
        match self {
            LocalizedMessage::Simple(template) => {
                let mut result = template.clone();
                for (key, value) in params {
                    result = result.replace(&format!("{{{key}}}"), value);
                }
                result
            }
            LocalizedMessage::Plural {
                zero,
                one,
                two,
                few,
                many,
                other,
            } => {
                // Find the count parameter
                let count: i64 = params
                    .iter()
                    .find(|(k, _)| *k == "count")
                    .and_then(|(_, v)| v.parse().ok())
                    .unwrap_or(0);

                let template = Self::select_plural_form(count, zero, one, two, few, many, other);
                let mut result = template.clone();
                for (key, value) in params {
                    result = result.replace(&format!("{{{key}}}"), value);
                }
                result
            }
        }
    }

    /// The placeholder names every template of this message uses, sorted and
    /// deduplicated.
    ///
    /// Parity between languages is the property this supports: for one message
    /// ID, every language catalogue must list the same placeholder names, so a
    /// translation can never silently drop or rename a parameter.
    pub fn placeholders(&self) -> Vec<String> {
        let mut names = Vec::new();
        match self {
            LocalizedMessage::Simple(template) => collect_placeholders(template, &mut names),
            LocalizedMessage::Plural {
                zero,
                one,
                two,
                few,
                many,
                other,
            } => {
                for template in [
                    zero.as_ref(),
                    Some(one),
                    two.as_ref(),
                    few.as_ref(),
                    many.as_ref(),
                    Some(other),
                ]
                .into_iter()
                .flatten()
                {
                    collect_placeholders(template, &mut names);
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Select the appropriate plural form for a count.
    ///
    /// Follows CLDR plural rules for Arabic and English.
    fn select_plural_form<'a>(
        count: i64,
        zero: &'a Option<String>,
        one: &'a String,
        two: &'a Option<String>,
        few: &'a Option<String>,
        many: &'a Option<String>,
        other: &'a String,
    ) -> &'a String {
        // English: one (1), other (everything else)
        // Arabic: zero (0), one (1), two (2), few (3-10), many (11-99), other (100+)
        if count == 0 {
            zero.as_ref().unwrap_or(other)
        } else if count == 1 {
            one
        } else if count == 2 {
            two.as_ref().unwrap_or(other)
        } else if (3..=10).contains(&count) {
            few.as_ref().unwrap_or(other)
        } else if (11..=99).contains(&count) {
            many.as_ref().unwrap_or(other)
        } else {
            other
        }
    }
}

/// Collect every `{name}` placeholder token in `template` into `names`.
///
/// An unterminated brace is not a placeholder and is ignored.
fn collect_placeholders(template: &str, names: &mut Vec<String>) {
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if close > 0 => {
                names.push(after[..close].to_string());
                rest = &after[close + 1..];
            }
            _ => break,
        }
    }
}

/// The complete message catalogue for one language.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MessageCatalogue {
    messages: BTreeMap<String, LocalizedMessage>,
}

impl MessageCatalogue {
    /// Create an empty catalogue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Get a message by ID, returning None if not found.
    pub fn get(&self, id: &MessageId) -> Option<&LocalizedMessage> {
        self.messages.get(id.as_str())
    }

    /// Get a message by ID, panicking in test builds if missing.
    ///
    /// In test builds (debug assertions enabled), this panics on missing keys
    /// to catch incomplete localization during development. In release builds,
    /// it returns the English fallback.
    pub fn get_or_panic<'a>(
        &'a self,
        id: &MessageId,
        fallback: Option<&'a MessageCatalogue>,
    ) -> &'a LocalizedMessage {
        if let Some(msg) = self.messages.get(id.as_str()) {
            msg
        } else if cfg!(debug_assertions) {
            panic!("Missing localization for message ID: {}", id.as_str());
        } else if let Some(fallback_cat) = fallback {
            fallback_cat
                .get(id)
                .expect("Fallback catalogue also missing message")
        } else {
            panic!(
                "Missing localization for message ID: {} (no fallback)",
                id.as_str()
            );
        }
    }

    /// Insert a message.
    pub fn insert(&mut self, id: MessageId, message: LocalizedMessage) {
        self.messages.insert(id.0.clone(), message);
    }

    /// Every message ID this catalogue holds, sorted (BTreeMap order).
    pub fn ids(&self) -> Vec<MessageId> {
        self.messages
            .keys()
            .map(|key| MessageId::from_string(key.clone()))
            .collect()
    }

    /// Check if all required message IDs are present.
    pub fn validate_completeness(&self, required_ids: &[MessageId]) -> Vec<MessageId> {
        required_ids
            .iter()
            .filter(|id| !self.messages.contains_key(id.as_str()))
            .cloned()
            .collect()
    }
}

/// The localization manager that holds catalogues for all languages.
#[derive(Clone, Debug)]
pub struct Localization {
    catalogues: BTreeMap<Language, MessageCatalogue>,
    current: Language,
}

impl Localization {
    /// Create a new localization manager with built-in catalogues.
    pub fn new() -> Self {
        let mut loc = Self {
            catalogues: BTreeMap::new(),
            current: Language::En,
        };
        loc.catalogues
            .insert(Language::En, Self::english_catalogue());
        loc.catalogues
            .insert(Language::Ar, Self::arabic_catalogue());
        loc
    }

    /// Get the current language.
    pub fn current_language(&self) -> Language {
        self.current
    }

    /// Set the current language.
    pub fn set_language(&mut self, lang: Language) {
        self.current = lang;
    }

    /// Get a localized message for the current language.
    pub fn t(&self, id: &MessageId) -> String {
        self.t_with(id, &[])
    }

    /// Get a localized message with parameters.
    pub fn t_with(&self, id: &MessageId, params: &[(&str, &str)]) -> String {
        let catalogue = self
            .catalogues
            .get(&self.current)
            .expect("current language catalogue");
        catalogue
            .get_or_panic(id, self.catalogues.get(&Language::En))
            .format(params)
    }

    /// Get a localized message for a specific language (for testing).
    pub fn t_for(&self, lang: Language, id: &MessageId, params: &[(&str, &str)]) -> String {
        let catalogue = self.catalogues.get(&lang).expect("language catalogue");
        catalogue
            .get_or_panic(id, self.catalogues.get(&Language::En))
            .format(params)
    }

    /// The catalogue for one language, when this manager holds one.
    pub fn catalogue(&self, language: Language) -> Option<&MessageCatalogue> {
        self.catalogues.get(&language)
    }

    /// Check if all languages have all required message IDs.
    pub fn validate_all_languages(
        &self,
        required_ids: &[MessageId],
    ) -> BTreeMap<Language, Vec<MessageId>> {
        let mut result = BTreeMap::new();
        for lang in Language::ALL {
            let catalogue = self.catalogues.get(lang).unwrap();
            let missing = catalogue.validate_completeness(required_ids);
            if !missing.is_empty() {
                result.insert(*lang, missing);
            }
        }
        result
    }

    /// Check if any message IDs are unused (present in catalogue but not in required_ids).
    pub fn find_unused_ids(
        &self,
        required_ids: &[MessageId],
    ) -> BTreeMap<Language, Vec<MessageId>> {
        let required_set: std::collections::HashSet<&str> =
            required_ids.iter().map(|id| id.as_str()).collect();
        let mut result = BTreeMap::new();
        for lang in Language::ALL {
            let catalogue = self.catalogues.get(lang).unwrap();
            let unused: Vec<_> = catalogue
                .messages
                .keys()
                .filter(|k| !required_set.contains(k.as_str()))
                .map(|k| MessageId::from_string(k.clone()))
                .collect();
            if !unused.is_empty() {
                result.insert(*lang, unused);
            }
        }
        result
    }

    /// The built-in English catalogue.
    fn english_catalogue() -> MessageCatalogue {
        let mut cat = MessageCatalogue::new();

        // Menu bar
        cat.insert(
            MessageId::new("menu.file"),
            LocalizedMessage::Simple("File".to_string()),
        );
        cat.insert(
            MessageId::new("menu.edit"),
            LocalizedMessage::Simple("Edit".to_string()),
        );
        cat.insert(
            MessageId::new("menu.view"),
            LocalizedMessage::Simple("View".to_string()),
        );

        // File menu
        cat.insert(
            MessageId::new("file.open"),
            LocalizedMessage::Simple("Open".to_string()),
        );
        cat.insert(
            MessageId::new("file.save"),
            LocalizedMessage::Simple("Save".to_string()),
        );
        cat.insert(
            MessageId::new("file.save_as"),
            LocalizedMessage::Simple("Save as".to_string()),
        );
        cat.insert(
            MessageId::new("file.new"),
            LocalizedMessage::Simple("New".to_string()),
        );
        cat.insert(
            MessageId::new("file.burn"),
            LocalizedMessage::Simple("Burn subtitles…".to_string()),
        );
        cat.insert(
            MessageId::new("file.restore_draft"),
            LocalizedMessage::Simple("Restore draft".to_string()),
        );
        cat.insert(
            MessageId::new("file.discard_draft"),
            LocalizedMessage::Simple("Discard draft".to_string()),
        );

        // Edit menu
        cat.insert(
            MessageId::new("edit.undo"),
            LocalizedMessage::Simple("Undo".to_string()),
        );
        cat.insert(
            MessageId::new("edit.redo"),
            LocalizedMessage::Simple("Redo".to_string()),
        );
        cat.insert(
            MessageId::new("edit.insert"),
            LocalizedMessage::Simple("Insert".to_string()),
        );
        cat.insert(
            MessageId::new("edit.delete"),
            LocalizedMessage::Simple("Delete".to_string()),
        );
        cat.insert(
            MessageId::new("edit.split"),
            LocalizedMessage::Simple("Split".to_string()),
        );
        cat.insert(
            MessageId::new("edit.merge"),
            LocalizedMessage::Simple("Merge".to_string()),
        );
        cat.insert(
            MessageId::new("edit.sort"),
            LocalizedMessage::Simple("Sort by start".to_string()),
        );

        // View menu
        cat.insert(
            MessageId::new("view.toggle_theme"),
            LocalizedMessage::Simple("Toggle theme".to_string()),
        );
        cat.insert(
            MessageId::new("view.light_theme"),
            LocalizedMessage::Simple("Light theme".to_string()),
        );
        cat.insert(
            MessageId::new("view.dark_theme"),
            LocalizedMessage::Simple("Dark theme".to_string()),
        );
        cat.insert(
            MessageId::new("view.show_media"),
            LocalizedMessage::Simple("Show media".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_media"),
            LocalizedMessage::Simple("Hide media".to_string()),
        );
        cat.insert(
            MessageId::new("view.ocr_panel"),
            LocalizedMessage::Simple("OCR panel".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_ocr"),
            LocalizedMessage::Simple("Hide OCR".to_string()),
        );
        cat.insert(
            MessageId::new("view.preferences"),
            LocalizedMessage::Simple("Preferences".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_preferences"),
            LocalizedMessage::Simple("Hide preferences".to_string()),
        );
        cat.insert(
            MessageId::new("view.ai_panel"),
            LocalizedMessage::Simple("AI panel".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_ai"),
            LocalizedMessage::Simple("Hide AI".to_string()),
        );

        // Toolbar
        cat.insert(
            MessageId::new("toolbar.paragraphs"),
            LocalizedMessage::Plural {
                zero: Some("0 paragraphs".to_string()),
                one: "1 paragraph".to_string(),
                two: Some("2 paragraphs".to_string()),
                few: Some("{count} paragraphs".to_string()),
                many: Some("{count} paragraphs".to_string()),
                other: "{count} paragraphs".to_string(),
            },
        );
        cat.insert(
            MessageId::new("toolbar.checks"),
            LocalizedMessage::Simple("Checks: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.ocr"),
            LocalizedMessage::Simple("OCR".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.ai"),
            LocalizedMessage::Simple("AI".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.preferences"),
            LocalizedMessage::Simple("Preferences".to_string()),
        );

        // Search bar
        cat.insert(
            MessageId::new("search.find_placeholder"),
            LocalizedMessage::Simple("Find text (case-sensitive)…".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace_placeholder"),
            LocalizedMessage::Simple("Replace with…".to_string()),
        );
        cat.insert(
            MessageId::new("search.find_next"),
            LocalizedMessage::Simple("Find next".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace"),
            LocalizedMessage::Simple("Replace".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace_all"),
            LocalizedMessage::Simple("Replace all".to_string()),
        );

        // Grid
        cat.insert(
            MessageId::new("grid.arabic_sample"),
            LocalizedMessage::Simple("Arabic sample (shaping and direction):".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_number"),
            LocalizedMessage::Simple("#".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_duration"),
            LocalizedMessage::Simple("Dur".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_text"),
            LocalizedMessage::Simple("Text".to_string()),
        );

        // Editor panel
        cat.insert(
            MessageId::new("editor.row_label"),
            LocalizedMessage::Simple("Row {number}".to_string()),
        );
        cat.insert(
            MessageId::new("editor.no_row_selected"),
            LocalizedMessage::Simple("No row selected".to_string()),
        );
        cat.insert(
            MessageId::new("editor.char_count"),
            LocalizedMessage::Plural {
                zero: Some("0 characters".to_string()),
                one: "1 character".to_string(),
                two: Some("2 characters".to_string()),
                few: Some("{count} characters".to_string()),
                many: Some("{count} characters".to_string()),
                other: "{count} characters".to_string(),
            },
        );
        cat.insert(
            MessageId::new("editor.start"),
            LocalizedMessage::Simple("Start".to_string()),
        );
        cat.insert(
            MessageId::new("editor.end"),
            LocalizedMessage::Simple("End".to_string()),
        );
        cat.insert(
            MessageId::new("editor.apply_timing"),
            LocalizedMessage::Simple("Apply timing".to_string()),
        );
        cat.insert(
            MessageId::new("editor.minus_100ms"),
            LocalizedMessage::Simple("-100 ms".to_string()),
        );
        cat.insert(
            MessageId::new("editor.plus_100ms"),
            LocalizedMessage::Simple("+100 ms".to_string()),
        );
        cat.insert(
            MessageId::new("editor.all_minus_100ms"),
            LocalizedMessage::Simple("All -100 ms".to_string()),
        );
        cat.insert(
            MessageId::new("editor.all_plus_100ms"),
            LocalizedMessage::Simple("All +100 ms".to_string()),
        );
        cat.insert(
            MessageId::new("editor.text_placeholder"),
            LocalizedMessage::Simple("Type the subtitle text here…".to_string()),
        );
        cat.insert(
            MessageId::new("editor.time_placeholder"),
            LocalizedMessage::Simple("hh:mm:ss,fff".to_string()),
        );

        // Issues panel
        cat.insert(
            MessageId::new("issues.title"),
            LocalizedMessage::Simple("Timing and text checks".to_string()),
        );
        cat.insert(MessageId::new("issues.no_findings"), LocalizedMessage::Simple("No overlaps, negative or out-of-range durations, long lines, extra lines, empty cues, repeats or fast reading speeds with the default rules.".to_string()));
        cat.insert(
            MessageId::new("issues.select_finding"),
            LocalizedMessage::Simple("Select a finding to open its row.".to_string()),
        );
        cat.insert(
            MessageId::new("issues.fix_all"),
            LocalizedMessage::Simple("Fix all".to_string()),
        );
        cat.insert(
            MessageId::new("issues.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("issues.error"),
            LocalizedMessage::Simple("Error".to_string()),
        );
        cat.insert(
            MessageId::new("issues.warning"),
            LocalizedMessage::Simple("Warning".to_string()),
        );
        cat.insert(
            MessageId::new("issues.and_more"),
            LocalizedMessage::Simple("… and {count} more".to_string()),
        );

        // Validation summary
        cat.insert(MessageId::new("validation.summary"), LocalizedMessage::Simple("{strategy}: {cps} cps, {line} per line, {lines} lines, {min}–{max} ms, {gap} ms gap, overlaps and repeats.".to_string()));

        // Status bar
        cat.insert(
            MessageId::new("status.ready"),
            LocalizedMessage::Simple("Ready — open a subtitle file to begin".to_string()),
        );
        cat.insert(
            MessageId::new("status.opened"),
            LocalizedMessage::Simple("Opened {path} — {count} paragraphs, {format}".to_string()),
        );
        cat.insert(
            MessageId::new("status.saved"),
            LocalizedMessage::Simple("Saved".to_string()),
        );
        cat.insert(
            MessageId::new("status.saved_as"),
            LocalizedMessage::Simple("Saved {path}".to_string()),
        );
        cat.insert(
            MessageId::new("status.new_document"),
            LocalizedMessage::Simple("New document".to_string()),
        );
        cat.insert(
            MessageId::new("status.edited_row"),
            LocalizedMessage::Simple("Edited row {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted_first"),
            LocalizedMessage::Simple("Inserted the first paragraph".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted"),
            LocalizedMessage::Simple("Inserted a paragraph".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted_end"),
            LocalizedMessage::Simple("Inserted a paragraph at the end".to_string()),
        );
        cat.insert(
            MessageId::new("status.deleted"),
            LocalizedMessage::Simple("Deleted a paragraph".to_string()),
        );
        cat.insert(
            MessageId::new("status.select_row"),
            LocalizedMessage::Simple("Select a row first".to_string()),
        );
        cat.insert(
            MessageId::new("status.split"),
            LocalizedMessage::Simple("Split the paragraph".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_split"),
            LocalizedMessage::Simple("The row has nothing to split".to_string()),
        );
        cat.insert(
            MessageId::new("status.merged"),
            LocalizedMessage::Simple("Merged row {number} into the next row".to_string()),
        );
        cat.insert(
            MessageId::new("status.last_row_no_merge"),
            LocalizedMessage::Simple("The last row has nothing below it to merge".to_string()),
        );
        cat.insert(
            MessageId::new("status.sorted"),
            LocalizedMessage::Simple("Sorted {count} paragraphs by start time".to_string()),
        );
        cat.insert(
            MessageId::new("status.already_sorted"),
            LocalizedMessage::Simple("The document is already sorted by start time".to_string()),
        );
        cat.insert(
            MessageId::new("status.undid"),
            LocalizedMessage::Simple("Undid the last edit".to_string()),
        );
        cat.insert(
            MessageId::new("status.redid"),
            LocalizedMessage::Simple("Redid the edit".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_undo"),
            LocalizedMessage::Simple("Nothing to undo".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_redo"),
            LocalizedMessage::Simple("Nothing to redo".to_string()),
        );
        cat.insert(
            MessageId::new("status.find_enter_text"),
            LocalizedMessage::Simple("Type something to find".to_string()),
        );
        cat.insert(
            MessageId::new("status.found_in_row"),
            LocalizedMessage::Simple("Found in row {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match"),
            LocalizedMessage::Simple("No match for {search}".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_in_row"),
            LocalizedMessage::Simple("Replaced in row {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match_in_row"),
            LocalizedMessage::Simple("The selected row has no match".to_string()),
        );
        cat.insert(
            MessageId::new("status.replace_enter_text"),
            LocalizedMessage::Simple("Type something to replace".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_count"),
            LocalizedMessage::Plural {
                zero: Some("No match to replace".to_string()),
                one: "Replaced 1 occurrence".to_string(),
                two: Some("Replaced 2 occurrences".to_string()),
                few: Some("Replaced {count} occurrences".to_string()),
                many: Some("Replaced {count} occurrences".to_string()),
                other: "Replaced {count} occurrences".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.time_format"),
            LocalizedMessage::Simple(
                "The time must read hh:mm:ss,fff, mm:ss.fff or milliseconds".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.timing_set"),
            LocalizedMessage::Simple("Set the times of row {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.shifted_row"),
            LocalizedMessage::Simple("Shifted row {number} by {delta} ms".to_string()),
        );
        cat.insert(
            MessageId::new("status.shift_out_of_range"),
            LocalizedMessage::Simple("The shift would leave the supported time range".to_string()),
        );
        cat.insert(
            MessageId::new("status.shifted_all"),
            LocalizedMessage::Simple("Shifted every row by {delta} ms".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_rows_to_shift"),
            LocalizedMessage::Simple("There are no rows to shift".to_string()),
        );
        cat.insert(
            MessageId::new("status.open_cancelled"),
            LocalizedMessage::Simple("Open cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("status.could_not_open"),
            LocalizedMessage::Simple("Could not open {path}: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.recent_cleared"),
            LocalizedMessage::Simple("Cleared the recent list".to_string()),
        );
        cat.insert(
            MessageId::new("status.recent_removed"),
            LocalizedMessage::Simple(
                "{path} no longer exists — removed from the recent list".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.draft_available"),
            LocalizedMessage::Plural {
                zero: Some("No autosaved drafts available".to_string()),
                one: "A recovered draft is available (1). File → Restore draft opens it."
                    .to_string(),
                two: Some(
                    "A recovered draft is available (2). File → Restore draft opens it."
                        .to_string(),
                ),
                few: Some(
                    "A recovered draft is available ({count}). File → Restore draft opens it."
                        .to_string(),
                ),
                many: Some(
                    "A recovered draft is available ({count}). File → Restore draft opens it."
                        .to_string(),
                ),
                other: "A recovered draft is available ({count}). File → Restore draft opens it."
                    .to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.draft_restored"),
            LocalizedMessage::Simple(
                "Restored the autosaved draft of {name} — save it to keep the changes".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.no_draft"),
            LocalizedMessage::Simple("There is no autosaved draft to restore".to_string()),
        );
        cat.insert(
            MessageId::new("status.draft_read_error"),
            LocalizedMessage::Simple("The autosaved draft could not be read: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.draft_restore_error"),
            LocalizedMessage::Simple(
                "The autosaved draft could not be restored: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.drafts_discarded"),
            LocalizedMessage::Plural {
                zero: Some("No recovery files to discard".to_string()),
                one: "Discarded 1 recovery file".to_string(),
                two: Some("Discarded 2 recovery files".to_string()),
                few: Some("Discarded {count} recovery files".to_string()),
                many: Some("Discarded {count} recovery files".to_string()),
                other: "Discarded {count} recovery files".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.draft_discard_error"),
            LocalizedMessage::Simple(
                "The recovery drafts could not be discarded: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.autosave_draft"),
            LocalizedMessage::Simple("draft autosaved".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_failed"),
            LocalizedMessage::Simple("draft not saved".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_error"),
            LocalizedMessage::Simple("Could not autosave a recovery draft: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.issues_repaired"),
            LocalizedMessage::Plural {
                zero: Some("No findings to repair".to_string()),
                one: "Repaired 1 finding".to_string(),
                two: Some("Repaired 2 findings".to_string()),
                few: Some("Repaired {count} findings".to_string()),
                many: Some("Repaired {count} findings".to_string()),
                other: "Repaired {count} findings".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.issues_unrepaired"),
            LocalizedMessage::Simple(
                "{unresolved} could not be repaired automatically".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.issues_nothing_repairable"),
            LocalizedMessage::Simple(
                "{count} finding(s) stayed: nothing could be repaired".to_string(),
            ),
        );

        // Media panel
        cat.insert(
            MessageId::new("media.title"),
            LocalizedMessage::Simple("Media preview".to_string()),
        );
        cat.insert(
            MessageId::new("media.open"),
            LocalizedMessage::Simple("Open…".to_string()),
        );
        cat.insert(
            MessageId::new("media.burn"),
            LocalizedMessage::Simple("Burn…".to_string()),
        );
        cat.insert(
            MessageId::new("media.hide"),
            LocalizedMessage::Simple("Hide".to_string()),
        );
        cat.insert(
            MessageId::new("media.analysing"),
            LocalizedMessage::Simple("Analysing media…".to_string()),
        );
        cat.insert(
            MessageId::new("media.analysing_path"),
            LocalizedMessage::Simple("Analysing {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("media.error"),
            LocalizedMessage::Simple("Could not open media: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.choose_another"),
            LocalizedMessage::Simple("Choose another…".to_string()),
        );
        cat.insert(MessageId::new("media.no_media"), LocalizedMessage::Simple("No media loaded. Open a video or audio file to see a still frame at the selected cue and its waveform.".to_string()));
        cat.insert(
            MessageId::new("media.open_media"),
            LocalizedMessage::Simple("Open media…".to_string()),
        );
        cat.insert(
            MessageId::new("media.audio_only"),
            LocalizedMessage::Simple("Audio only — no video stream to preview".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_frame"),
            LocalizedMessage::Simple("No still frame yet".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_error"),
            LocalizedMessage::Simple("Preview failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.waveform"),
            LocalizedMessage::Simple("Waveform and cue starts".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_waveform"),
            LocalizedMessage::Simple("No waveform was decoded".to_string()),
        );
        cat.insert(
            MessageId::new("media.tracks"),
            LocalizedMessage::Simple("Tracks".to_string()),
        );
        cat.insert(
            MessageId::new("media.tracks_error"),
            LocalizedMessage::Simple("Tracks: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.keyframes"),
            LocalizedMessage::Simple("{count} keyframe(s) — seeking lands on these".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_title"),
            LocalizedMessage::Simple("Cue discovery from keyframes".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_propose"),
            LocalizedMessage::Simple("Propose cue starts".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_count"),
            LocalizedMessage::Simple(
                "{count} proposed start(s) — accepting is one undo step".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("media.sweep_accept"),
            LocalizedMessage::Simple("Accept all".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_dismiss"),
            LocalizedMessage::Simple("Dismiss".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.needs_media"),
            LocalizedMessage::Simple("Open a media file first".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.no_keyframes"),
            LocalizedMessage::Simple("No keyframes are listed for this media yet".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.no_proposals"),
            LocalizedMessage::Simple("The keyframe sweep proposed nothing".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.failed"),
            LocalizedMessage::Simple("Keyframe sweep: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.proposed"),
            LocalizedMessage::Simple("{count} cue start(s) proposed from keyframes".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.dismissed"),
            LocalizedMessage::Simple("Proposals dismissed".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.nothing_to_accept"),
            LocalizedMessage::Simple("There is no proposal to accept".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.stale"),
            LocalizedMessage::Simple("The media changed; sweep again before accepting".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.accepted"),
            LocalizedMessage::Simple("Inserted {count} cue(s) as one undo step".to_string()),
        );
        cat.insert(
            MessageId::new("media.extract"),
            LocalizedMessage::Simple("Extract".to_string()),
        );
        cat.insert(
            MessageId::new("media.extract_status"),
            LocalizedMessage::Simple("Extracted to {path}".to_string()),
        );
        cat.insert(
            MessageId::new("media.extraction_failed"),
            LocalizedMessage::Simple("Extraction failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.note"),
            LocalizedMessage::Simple("Note: {note}".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.title"),
            LocalizedMessage::Simple("Sync from audio".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.detect"),
            LocalizedMessage::Simple("Detect sync offset".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.analysing"),
            LocalizedMessage::Simple("Comparing cue times with detected speech…".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.cancel"),
            LocalizedMessage::Simple("Cancel".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.error"),
            LocalizedMessage::Simple("Sync analysis: {error}".to_string()),
        );
        cat.insert(MessageId::new("media.sync.suggestion"), LocalizedMessage::Simple("Suggested shift {offset} — {coverage}% of cue time on speech (baseline {baseline}%, margin {margin}%)".to_string()));
        cat.insert(
            MessageId::new("media.sync.shift_all"),
            LocalizedMessage::Simple("Shift all cues".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.changed_reanalyse"),
            LocalizedMessage::Simple(
                "The cue times changed; analyse again before shifting.".to_string(),
            ),
        );
        cat.insert(MessageId::new("media.sync.description"), LocalizedMessage::Simple("Finds one constant shift that puts the most cue time on speech. It is a global offset, not a word-level alignment.".to_string()));
        cat.insert(
            MessageId::new("media.sync.already_aligned"),
            LocalizedMessage::Simple("The cues are already aligned with the audio".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.shift_out_of_range"),
            LocalizedMessage::Simple(
                "Sync analysis: the shift would move a cue outside the supported time range"
                    .to_string(),
            ),
        );
        cat.insert(MessageId::new("media.sync.result_details"), LocalizedMessage::Simple("One undo step. {cues} cue(s) compared, {ignored} ignored.{ignored_note}{truncated_note}".to_string()));
        // The two notes are appended verbatim after "ignored." in
        // `media.sync.result_details`, so each carries its own leading space.
        cat.insert(
            MessageId::new("media.sync.ignored_note"),
            LocalizedMessage::Simple(
                " Ignored cues are invalid, outside the audio, or past the 5,000-cue cap."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("media.sync.truncated_note"),
            LocalizedMessage::Simple(
                " The audio was decoded only up to its 12-hour cap.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("media.frame_here"),
            LocalizedMessage::Simple("Frame here".to_string()),
        );
        cat.insert(
            MessageId::new("media.play"),
            LocalizedMessage::Simple("Play".to_string()),
        );
        cat.insert(
            MessageId::new("media.pause"),
            LocalizedMessage::Simple("Pause".to_string()),
        );
        cat.insert(
            MessageId::new("media.stop"),
            LocalizedMessage::Simple("Stop".to_string()),
        );
        cat.insert(
            MessageId::new("media.frame_at_cue"),
            LocalizedMessage::Simple("Frame at selected cue".to_string()),
        );
        cat.insert(
            MessageId::new("media.seek_to_cue"),
            LocalizedMessage::Simple("Seek to selected cue".to_string()),
        );

        // Burn panel
        cat.insert(
            MessageId::new("burn.exporting"),
            LocalizedMessage::Simple("Burning subtitles into a new video…".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exporting_path"),
            LocalizedMessage::Simple("Burning subtitles into {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exported"),
            LocalizedMessage::Simple("Burned {count} cue(s) into {path}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.failed"),
            LocalizedMessage::Simple("Burn failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.cancelled"),
            LocalizedMessage::Simple("Burn cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("burn.needs_video"),
            LocalizedMessage::Simple(
                "open a video in the media panel before burning subtitles".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("burn.needs_video_stream"),
            LocalizedMessage::Simple(
                "the loaded media has no video stream to burn into".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("burn.needs_cues"),
            LocalizedMessage::Simple("the document has no cues to burn".to_string()),
        );

        // OCR panel
        cat.insert(
            MessageId::new("ocr.title"),
            LocalizedMessage::Simple("OCR — Tesseract".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_image"),
            LocalizedMessage::Simple("No image selected".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.image_loaded"),
            LocalizedMessage::Simple("OCR image: {path}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.open_image"),
            LocalizedMessage::Simple("Open image…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.language"),
            LocalizedMessage::Simple("Language".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.language_placeholder"),
            LocalizedMessage::Simple("eng or ara".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.recognise"),
            LocalizedMessage::Simple("Recognise".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.running"),
            LocalizedMessage::Simple("Running Tesseract…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.recognising_path"),
            LocalizedMessage::Simple("Recognising {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.error"),
            LocalizedMessage::Simple("OCR failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.summary"),
            LocalizedMessage::Simple("{summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_text"),
            LocalizedMessage::Simple("No text was recognised in this image.".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.result"),
            LocalizedMessage::Simple("OCR: {name} — {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.result_no_text"),
            LocalizedMessage::Simple(
                "OCR: {name} — {summary}; the image has no recognised text".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.recognised_text"),
            LocalizedMessage::Simple("Recognised text".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.start"),
            LocalizedMessage::Simple("Start".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.start_placeholder"),
            LocalizedMessage::Simple("00:00:00,000".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.cue_ms"),
            LocalizedMessage::Simple("Cue ms".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.cue_ms_placeholder"),
            LocalizedMessage::Simple("2500".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.insert_cues"),
            LocalizedMessage::Simple("Insert cues".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.replace_selected"),
            LocalizedMessage::Simple("Replace selected".to_string()),
        );
        cat.insert(MessageId::new("ocr.description"), LocalizedMessage::Simple("One cue per recognised line; at most {max_cues} lines and {max_chars} characters per line. Nothing is written to the document until you press Insert or Replace.".to_string()));
        cat.insert(
            MessageId::new("ocr.panel_hint"),
            LocalizedMessage::Simple(
                "Open an image with burned-in subtitles, set the Tesseract language, then recognise. The image and text stay on this machine."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.needs_image"),
            LocalizedMessage::Simple("choose an image first".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.needs_language"),
            LocalizedMessage::Simple(
                "enter a Tesseract language code such as eng or ara".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.invalid_start"),
            LocalizedMessage::Simple(
                "The OCR start must be a time such as 00:00:05,000".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.invalid_duration"),
            LocalizedMessage::Simple(
                "The OCR cue duration must be a positive number of milliseconds".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.no_text_to_insert"),
            LocalizedMessage::Simple("The OCR result has no text to insert".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.inserted_some"),
            LocalizedMessage::Simple(
                "Inserted the first {inserted} of {total} OCR line(s) at {time}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.inserted_all"),
            LocalizedMessage::Simple("Inserted {count} OCR cue(s) at {time}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.select_row"),
            LocalizedMessage::Simple("Select a row before replacing its text".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.run_first"),
            LocalizedMessage::Simple("Run OCR before replacing text".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.run_first_insert"),
            LocalizedMessage::Simple("Run OCR before inserting cues".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_text_to_use"),
            LocalizedMessage::Simple("The OCR result has no text to use".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.replaced"),
            LocalizedMessage::Simple("Replaced row {number} with {lines} OCR line(s)".to_string()),
        );

        // Video OCR
        cat.insert(
            MessageId::new("ocr.video.title"),
            LocalizedMessage::Simple("Loaded video".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.sampling"),
            LocalizedMessage::Simple("Sampling one frame per cue…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.reading_path"),
            LocalizedMessage::Simple("Reading captions from {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.error"),
            LocalizedMessage::Simple("Video OCR failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.result"),
            LocalizedMessage::Simple("{summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.read_cues"),
            LocalizedMessage::Simple("Read cues from video".to_string()),
        );
        cat.insert(MessageId::new("ocr.video.description"), LocalizedMessage::Simple("Samples the loaded video at each cue's midpoint and replaces that cue's text, at most {max_cues} cues and {max_chars} characters per cue. One undo step; an empty read clears that cue's text.".to_string()));
        cat.insert(
            MessageId::new("ocr.video.panel_hint"),
            LocalizedMessage::Simple(
                "Open a video in the media panel to read its burned-in captions at the document's cue times."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_video"),
            LocalizedMessage::Simple(
                "open a video in the media panel before reading its captions".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_video_stream"),
            LocalizedMessage::Simple(
                "the loaded media has no video stream to read captions from".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_cues"),
            LocalizedMessage::Simple(
                "the document has no timed cues to sample from the video".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.already_running"),
            LocalizedMessage::Simple("A video OCR pass is already in progress".to_string()),
        );

        // AI panel
        cat.insert(
            MessageId::new("ai.title"),
            LocalizedMessage::Simple("AI translation".to_string()),
        );
        cat.insert(
            MessageId::new("ai.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider"),
            LocalizedMessage::Simple("Provider".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider_cloud"),
            LocalizedMessage::Simple("Cloud endpoint (OpenAI-compatible)".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider_local"),
            LocalizedMessage::Simple("Local llama-completion".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_binary"),
            LocalizedMessage::Simple("llama-completion".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_binary_placeholder"),
            LocalizedMessage::Simple("llama-completion or /path/to/llama-completion".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_model"),
            LocalizedMessage::Simple("GGUF model".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_model_placeholder"),
            LocalizedMessage::Simple("/path/to/model.gguf".to_string()),
        );
        cat.insert(
            MessageId::new("ai.local_description"),
            LocalizedMessage::Simple(
                "Local translation runs an installed llama-completion on this machine with a local GGUF model; no cue text leaves the device. Leave the paths empty to use SUBTITLE_RUST_LLAMA_COMPLETION, PATH and SUBTITLE_RUST_LLAMA_MODEL. Each cue is limited to 4096 bytes."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.local_cue_too_long"),
            LocalizedMessage::Simple(
                "cue {cue} is {bytes} bytes; the local translation limit is 4096 bytes".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.local_unavailable"),
            LocalizedMessage::Simple("the local translator is unavailable: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.local_failed"),
            LocalizedMessage::Simple("local translation failed: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint"),
            LocalizedMessage::Simple("Endpoint".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint_placeholder"),
            LocalizedMessage::Simple("http://127.0.0.1:8080/v1".to_string()),
        );
        cat.insert(
            MessageId::new("ai.model"),
            LocalizedMessage::Simple("Model".to_string()),
        );
        cat.insert(
            MessageId::new("ai.model_placeholder"),
            LocalizedMessage::Simple("gpt-4o-mini".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token_variable"),
            LocalizedMessage::Simple("Token variable".to_string()),
        );
        cat.insert(
            MessageId::new("ai.languages"),
            LocalizedMessage::Simple("Languages".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_placeholder"),
            LocalizedMessage::Simple("auto".to_string()),
        );
        cat.insert(
            MessageId::new("ai.target_placeholder"),
            LocalizedMessage::Simple("ar".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cloud_consent"),
            LocalizedMessage::Simple(
                "This endpoint is remote; I allow cue text to leave this machine".to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.disclosure"), LocalizedMessage::Simple("I have read this provider's data-handling disclosure: it may send cue text and its metadata outside this machine".to_string()));
        cat.insert(
            MessageId::new("ai.offline_mode"),
            LocalizedMessage::Simple("Stay offline: no cue text leaves this machine".to_string()),
        );
        cat.insert(
            MessageId::new("ai.credential_source"),
            LocalizedMessage::Simple("Credential source".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token"),
            LocalizedMessage::Simple("Token".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token_placeholder"),
            LocalizedMessage::Simple("paste the token".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_token"),
            LocalizedMessage::Simple("Save token".to_string()),
        );
        cat.insert(
            MessageId::new("ai.remove_token"),
            LocalizedMessage::Simple("Remove token".to_string()),
        );
        cat.insert(
            MessageId::new("ai.env_description"),
            LocalizedMessage::Simple(
                "The token is read from the {env} environment variable when a call is made."
                    .to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.keyring_description"), LocalizedMessage::Simple("The token is read from this machine's OS credential store under the \"{env}\" account.".to_string()));
        cat.insert(
            MessageId::new("ai.translate_document"),
            LocalizedMessage::Simple("Translate document".to_string()),
        );
        cat.insert(
            MessageId::new("ai.translate_selected"),
            LocalizedMessage::Simple("Translate selected".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cancel"),
            LocalizedMessage::Simple("Cancel".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_settings"),
            LocalizedMessage::Simple("Save AI settings".to_string()),
        );
        cat.insert(
            MessageId::new("ai.selection"),
            LocalizedMessage::Simple("Selection: {selection}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.no_selection"),
            LocalizedMessage::Simple("no cue selected".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cue_selection"),
            LocalizedMessage::Simple("cue {number}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.running"),
            LocalizedMessage::Simple("A translation run is in progress…".to_string()),
        );
        cat.insert(
            MessageId::new("ai.already_running"),
            LocalizedMessage::Simple("A translation run is already in progress".to_string()),
        );
        cat.insert(
            MessageId::new("ai.credential_status"),
            LocalizedMessage::Simple("{status}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.last_run_changed"),
            LocalizedMessage::Plural {
                zero: Some("The last run changed no cues.".to_string()),
                one: "The last run changed 1 cue.".to_string(),
                two: Some("The last run changed 2 cues.".to_string()),
                few: Some("The last run changed {count} cues.".to_string()),
                many: Some("The last run changed {count} cues.".to_string()),
                other: "The last run changed {count} cues.".to_string(),
            },
        );
        cat.insert(MessageId::new("ai.description"), LocalizedMessage::Simple("A loopback endpoint such as 127.0.0.1 runs under Local Only and sends nothing off this machine. A remote endpoint needs the box above. The token variable is a name, never a token: its value is read when a call is made and is not stored. Leave it empty for a local server that needs no token. One run translates at most 200 non-empty cues, and a failed run applies nothing.".to_string()));
        cat.insert(
            MessageId::new("ai.needs_selection"),
            LocalizedMessage::Simple("select a cue before translating one".to_string()),
        );
        cat.insert(
            MessageId::new("ai.needs_endpoint"),
            LocalizedMessage::Simple(
                "enter an OpenAI-compatible endpoint such as http://127.0.0.1:8080/v1".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.no_cues"),
            LocalizedMessage::Simple("the document has no cues to translate".to_string()),
        );
        cat.insert(
            MessageId::new("ai.too_many_cues"),
            LocalizedMessage::Simple(
                "this run would translate {count} cues; select a cue or use at most 200"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.cue_too_long"),
            LocalizedMessage::Simple("cue {cue} is longer than 20000 characters".to_string()),
        );
        cat.insert(
            MessageId::new("ai.consent_required"),
            LocalizedMessage::Simple(
                "a remote endpoint needs the consent checkbox in the AI panel".to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.disclosure_required"), LocalizedMessage::Simple("acknowledge the provider's data-handling disclosure in the AI panel before cue text leaves this machine".to_string()));
        cat.insert(
            MessageId::new("ai.provider_refused"),
            LocalizedMessage::Simple("the provider cannot be used: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cancelled"),
            LocalizedMessage::Simple(
                "Translation cancelled; the in-flight result will be ignored".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.saved"),
            LocalizedMessage::Simple("AI settings saved to {path}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_error"),
            LocalizedMessage::Simple("the AI settings could not be saved: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.config_dir_unknown"),
            LocalizedMessage::Simple(
                "the configuration directory is unknown, so AI settings cannot be saved"
                    .to_string(),
            ),
        );

        // Preferences panel
        cat.insert(
            MessageId::new("prefs.title"),
            LocalizedMessage::Simple("Preferences".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.theme"),
            LocalizedMessage::Simple("Theme".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.use_light"),
            LocalizedMessage::Simple("Use light theme".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.use_dark"),
            LocalizedMessage::Simple("Use dark theme".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_seconds"),
            LocalizedMessage::Simple("Autosave seconds".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_placeholder"),
            LocalizedMessage::Simple("60".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.timing_text_checks"),
            LocalizedMessage::Simple("Timing and text checks".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.counting"),
            LocalizedMessage::Simple("Counting".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.cps"),
            LocalizedMessage::Simple("CPS".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.cps_placeholder"),
            LocalizedMessage::Simple("25".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.line"),
            LocalizedMessage::Simple("Line".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.line_placeholder"),
            LocalizedMessage::Simple("43".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.lines"),
            LocalizedMessage::Simple("Lines".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.lines_placeholder"),
            LocalizedMessage::Simple("2".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.min_ms"),
            LocalizedMessage::Simple("Min ms".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.min_ms_placeholder"),
            LocalizedMessage::Simple("1000".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_ms"),
            LocalizedMessage::Simple("Max ms".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_ms_placeholder"),
            LocalizedMessage::Simple("8000".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.gap"),
            LocalizedMessage::Simple("Gap".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.gap_placeholder"),
            LocalizedMessage::Simple("0".to_string()),
        );
        cat.insert(MessageId::new("prefs.validation_note"), LocalizedMessage::Simple("The counting strategy applies to line length and reading speed. A CJK character weighs one and other characters a half. Every field is checked before anything is written.".to_string()));
        cat.insert(
            MessageId::new("prefs.shortcuts"),
            LocalizedMessage::Simple("Shortcuts".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.save"),
            LocalizedMessage::Simple("Save preferences".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.reset"),
            LocalizedMessage::Simple("Restore defaults".to_string()),
        );
        cat.insert(MessageId::new("prefs.shortcut_note"), LocalizedMessage::Simple("Each binding is Cmd/Ctrl, Shift and Alt in any order plus one letter or digit, for example Cmd+Shift+S. Cmd+Y stays a redo alias. Nothing is written until you press Save preferences.".to_string()));
        cat.insert(
            MessageId::new("prefs.shortcut_placeholder"),
            LocalizedMessage::Simple("Cmd+S".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.saved"),
            LocalizedMessage::Simple("Preferences saved to {path}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.defaults_restored"),
            LocalizedMessage::Simple("Preferences restored to their defaults".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.defaults_session_only"),
            LocalizedMessage::Simple(
                "Preferences restored for this session; the configuration directory is unknown"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.save_error"),
            LocalizedMessage::Simple("the preferences could not be saved: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_range"),
            LocalizedMessage::Simple(
                "the autosave interval must be between 10 and 3600 seconds".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.autosave_whole_number"),
            LocalizedMessage::Simple(
                "the autosave interval must be a whole number of seconds".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.validation_error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_format"),
            LocalizedMessage::Simple("enter a shortcut such as Cmd+Shift+S".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_no_key"),
            LocalizedMessage::Simple("the shortcut has no key".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_one_key"),
            LocalizedMessage::Simple(
                "\"{token}\" must be one letter or digit, not a key name".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_mod"),
            LocalizedMessage::Simple("the command modifier is repeated".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_shift"),
            LocalizedMessage::Simple("Shift is repeated".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_alt"),
            LocalizedMessage::Simple("Alt is repeated".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_invalid_mod"),
            LocalizedMessage::Simple("\"{token}\" is not a modifier".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_needs_mod"),
            LocalizedMessage::Simple(
                "include Cmd or Alt so a plain letter never triggers an action".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.duplicate_shortcut"),
            LocalizedMessage::Simple("{label1} and {label2} both use {shortcut}".to_string()),
        );

        // Batch converter
        cat.insert(
            MessageId::new("batch.title"),
            LocalizedMessage::Simple("Batch converter".to_string()),
        );
        cat.insert(
            MessageId::new("batch.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("batch.inputs"),
            LocalizedMessage::Simple("Input files".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_inputs"),
            LocalizedMessage::Simple("No files added yet".to_string()),
        );
        cat.insert(
            MessageId::new("batch.remove"),
            LocalizedMessage::Simple("Remove".to_string()),
        );
        cat.insert(
            MessageId::new("batch.add_files"),
            LocalizedMessage::Simple("Add files…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.clear_inputs"),
            LocalizedMessage::Simple("Clear list".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_dir"),
            LocalizedMessage::Simple("Output folder".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_placeholder"),
            LocalizedMessage::Simple("Choose a folder".to_string()),
        );
        cat.insert(
            MessageId::new("batch.choose_dir"),
            LocalizedMessage::Simple("Choose…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target"),
            LocalizedMessage::Simple("Target format".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target_placeholder"),
            LocalizedMessage::Simple("e.g. srt or vtt".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target_note"),
            LocalizedMessage::Simple(
                "Leave the format empty to keep each file's own format.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.overwrite"),
            LocalizedMessage::Simple("Overwrite existing files".to_string()),
        );
        cat.insert(
            MessageId::new("batch.run"),
            LocalizedMessage::Simple("Convert".to_string()),
        );
        cat.insert(
            MessageId::new("batch.busy"),
            LocalizedMessage::Simple("Converting…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.report_title"),
            LocalizedMessage::Simple("Last run".to_string()),
        );
        cat.insert(
            MessageId::new("batch.report_summary"),
            LocalizedMessage::Simple(
                "{converted} converted, {skipped} skipped, {failed} failed".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.running"),
            LocalizedMessage::Simple("Converting {count} file(s)…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.cancelled"),
            LocalizedMessage::Simple("The file choice was cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_inputs_error"),
            LocalizedMessage::Simple("add at least one input file".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_output"),
            LocalizedMessage::Simple("Choose an output folder first".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_converted"),
            LocalizedMessage::Simple("{input} → {output} ({cues} cues)".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_skipped_exists"),
            LocalizedMessage::Simple("{input}: skipped, {output} already exists".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_skipped_same_file"),
            LocalizedMessage::Simple("{input}: skipped, the output is the input".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_read"),
            LocalizedMessage::Simple("{input}: could not be read: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_not_detected"),
            LocalizedMessage::Simple("{input}: no registered format recognises it".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_load"),
            LocalizedMessage::Simple("{input}: {format} could not load it: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_save"),
            LocalizedMessage::Simple("{input}: {format} could not write it: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_write"),
            LocalizedMessage::Simple("{input}: could not be written: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.not_a_file"),
            LocalizedMessage::Simple("{path} is not a file".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_extension"),
            LocalizedMessage::Simple(
                "{path} has no extension to keep; choose a target format instead".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.unknown_format"),
            LocalizedMessage::Simple("\"{format}\" is not a known format".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_not_directory"),
            LocalizedMessage::Simple("{path} is not a directory".to_string()),
        );
        cat.insert(
            MessageId::new("batch.collision"),
            LocalizedMessage::Simple(
                "{output} would be written twice, from {first} and from {second}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.task_error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.batch_inputs"),
            LocalizedMessage::Simple("Add subtitle files".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.batch_output"),
            LocalizedMessage::Simple("Batch output folder".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_batch"),
            LocalizedMessage::Simple("the batch task could not run".to_string()),
        );
        cat.insert(
            MessageId::new("view.batch"),
            LocalizedMessage::Simple("Batch converter".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_batch"),
            LocalizedMessage::Simple("Hide batch converter".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.batch"),
            LocalizedMessage::Simple("Batch".to_string()),
        );

        // Credential status messages
        cat.insert(
            MessageId::new("credential.stored"),
            LocalizedMessage::Simple(
                "The token is stored in the OS credential store under this account.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.removed"),
            LocalizedMessage::Simple(
                "The stored token was removed from the OS credential store.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.missing_reference"),
            LocalizedMessage::Simple(
                "Name the credential reference before storing a token in the OS store.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.missing_token"),
            LocalizedMessage::Simple("Type the token before storing it.".to_string()),
        );
        cat.insert(MessageId::new("credential.unavailable"), LocalizedMessage::Simple("The OS credential store is unavailable on this machine, so the token was not stored.".to_string()));

        // Error messages
        cat.insert(
            MessageId::new("error.save_failed"),
            LocalizedMessage::Simple("the file could not be written: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.load_failed"),
            LocalizedMessage::Simple("the file could not be read: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.format_not_detected"),
            LocalizedMessage::Simple("no registered format recognises this file".to_string()),
        );
        cat.insert(
            MessageId::new("error.load_format_failed"),
            LocalizedMessage::Simple("{format} could not load the file: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("error.save_format_failed"),
            LocalizedMessage::Simple("{format} could not write the file: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("error.recovery_unavailable"),
            LocalizedMessage::Simple(
                "Recovery is unavailable: the configuration directory is unknown".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.preferences_unknown_dir"),
            LocalizedMessage::Simple(
                "the configuration directory is unknown, so preferences cannot be saved"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.disclosure_unknown_dir"),
            LocalizedMessage::Simple(
                "the configuration directory is unknown, so the acknowledgement cannot be saved"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.drop_folder"),
            LocalizedMessage::Simple(
                "Drop a subtitle, image or media file, not a folder".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.ocr_image_cancelled"),
            LocalizedMessage::Simple("OCR image open cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("error.media_cancelled"),
            LocalizedMessage::Simple("Media open cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("error.burn_cancelled"),
            LocalizedMessage::Simple("Burn cancelled".to_string()),
        );

        // Status bar
        cat.insert(
            MessageId::new("statusbar.unsaved"),
            LocalizedMessage::Simple("unsaved changes".to_string()),
        );
        cat.insert(
            MessageId::new("statusbar.saved"),
            LocalizedMessage::Simple("saved".to_string()),
        );
        cat.insert(
            MessageId::new("statusbar.recovery_files"),
            LocalizedMessage::Plural {
                zero: Some("0 recovery file(s)".to_string()),
                one: "1 recovery file(s)".to_string(),
                two: Some("2 recovery file(s)".to_string()),
                few: Some("{count} recovery file(s)".to_string()),
                many: Some("{count} recovery file(s)".to_string()),
                other: "{count} recovery file(s)".to_string(),
            },
        );
        cat.insert(
            MessageId::new("statusbar.autosave_status"),
            LocalizedMessage::Simple("{status}".to_string()),
        );

        // Issue summary
        cat.insert(
            MessageId::new("issues.no_issues"),
            LocalizedMessage::Simple("no issues".to_string()),
        );
        cat.insert(
            MessageId::new("issues.warnings"),
            LocalizedMessage::Plural {
                zero: Some("0 warnings".to_string()),
                one: "1 warning".to_string(),
                two: Some("2 warnings".to_string()),
                few: Some("{count} warnings".to_string()),
                many: Some("{count} warnings".to_string()),
                other: "{count} warnings".to_string(),
            },
        );
        cat.insert(
            MessageId::new("issues.errors"),
            LocalizedMessage::Plural {
                zero: Some("0 errors".to_string()),
                one: "1 error".to_string(),
                two: Some("2 errors".to_string()),
                few: Some("{count} errors".to_string()),
                many: Some("{count} errors".to_string()),
                other: "{count} errors".to_string(),
            },
        );
        cat.insert(
            MessageId::new("issues.errors_warnings"),
            LocalizedMessage::Simple("{errors}, {warnings}".to_string()),
        );

        // Time formatting
        cat.insert(
            MessageId::new("time.format"),
            LocalizedMessage::Simple("{time}".to_string()),
        );
        cat.insert(
            MessageId::new("time.format_offset"),
            LocalizedMessage::Simple("{offset}".to_string()),
        );

        // Shortcut action labels
        cat.insert(
            MessageId::new("shortcut.new"),
            LocalizedMessage::Simple("New document".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.open"),
            LocalizedMessage::Simple("Open".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.save"),
            LocalizedMessage::Simple("Save".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.save_as"),
            LocalizedMessage::Simple("Save as".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.undo"),
            LocalizedMessage::Simple("Undo".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.redo"),
            LocalizedMessage::Simple("Redo".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.find"),
            LocalizedMessage::Simple("Find next".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.batch"),
            LocalizedMessage::Simple("Batch converter".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.preferences"),
            LocalizedMessage::Simple("Preferences".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.close_panel"),
            LocalizedMessage::Simple("Close panel".to_string()),
        );

        // Validation strategies
        cat.insert(
            MessageId::new("validation.strategy.all"),
            LocalizedMessage::Simple("All characters".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk"),
            LocalizedMessage::Simple("CJK (no space)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space"),
            LocalizedMessage::Simple("No space (CPS only)".to_string()),
        );

        // Recent bar
        cat.insert(
            MessageId::new("recent.label"),
            LocalizedMessage::Simple("Recent".to_string()),
        );
        cat.insert(
            MessageId::new("recent.clear"),
            LocalizedMessage::Simple("Clear".to_string()),
        );

        // Document title
        cat.insert(
            MessageId::new("app.title"),
            LocalizedMessage::Simple("ZeidexSoft Subtitle Edit — {name}{dirty}".to_string()),
        );
        cat.insert(
            MessageId::new("app.untitled"),
            LocalizedMessage::Simple("untitled".to_string()),
        );
        cat.insert(
            MessageId::new("app.dirty_marker"),
            LocalizedMessage::Simple(" •".to_string()),
        );

        // History label
        cat.insert(
            MessageId::new("history.undo_redo"),
            LocalizedMessage::Simple("undo and redo available".to_string()),
        );
        cat.insert(
            MessageId::new("history.undo"),
            LocalizedMessage::Simple("undo available".to_string()),
        );
        cat.insert(
            MessageId::new("history.redo"),
            LocalizedMessage::Simple("redo available".to_string()),
        );

        // Format time code in grid
        cat.insert(
            MessageId::new("grid.time_format"),
            LocalizedMessage::Simple("{start} --> {end}".to_string()),
        );
        cat.insert(
            MessageId::new("grid.row_text"),
            LocalizedMessage::Simple("{number}  {timing}  {text}".to_string()),
        );

        // Video OCR summary details
        cat.insert(
            MessageId::new("ocr.video.summary_line"),
            LocalizedMessage::Simple("{sampled}: {with_text}, {empty}, {skipped}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.sampled"),
            LocalizedMessage::Plural {
                zero: Some("0 of {total} cue(s) sampled".to_string()),
                one: "1 of {total} cue(s) sampled".to_string(),
                two: Some("2 of {total} cue(s) sampled".to_string()),
                few: Some("{sampled} of {total} cue(s) sampled".to_string()),
                many: Some("{sampled} of {total} cue(s) sampled".to_string()),
                other: "{sampled} of {total} cue(s) sampled".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.with_text"),
            LocalizedMessage::Plural {
                zero: Some("{count} with text".to_string()),
                one: "1 with text".to_string(),
                two: Some("2 with text".to_string()),
                few: Some("{count} with text".to_string()),
                many: Some("{count} with text".to_string()),
                other: "{count} with text".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.empty"),
            LocalizedMessage::Plural {
                zero: Some("{count} empty".to_string()),
                one: "1 empty".to_string(),
                two: Some("2 empty".to_string()),
                few: Some("{count} empty".to_string()),
                many: Some("{count} empty".to_string()),
                other: "{count} empty".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.skipped"),
            LocalizedMessage::Plural {
                zero: Some("{count} skipped".to_string()),
                one: "1 skipped".to_string(),
                two: Some("2 skipped".to_string()),
                few: Some("{count} skipped".to_string()),
                many: Some("{count} skipped".to_string()),
                other: "{count} skipped".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.no_cue_in_video"),
            LocalizedMessage::Simple("Video OCR: {text}; no cue fell inside the video".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.edited_during_run"),
            LocalizedMessage::Simple(
                "Video OCR: {text}; {edited} cue(s) changed during the run, so nothing was applied"
                    .to_string(),
            ),
        );
        cat.insert(MessageId::new("ocr.video.replaced_with_edits"), LocalizedMessage::Simple("Video OCR: {text}; {changed} cue text(s) replaced, {edited} edited during the run kept its text".to_string()));
        cat.insert(
            MessageId::new("ocr.video.already_matched"),
            LocalizedMessage::Simple("Video OCR: {text}; the document already matched".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.replaced_all"),
            LocalizedMessage::Simple(
                "Video OCR: {text}; {changed} cue text(s) replaced as one undo step".to_string(),
            ),
        );

        // Sync analysis status
        cat.insert(
            MessageId::new("sync.running"),
            LocalizedMessage::Simple("Comparing the cue times with the audio…".to_string()),
        );
        cat.insert(
            MessageId::new("sync.cancelled"),
            LocalizedMessage::Simple(
                "Sync analysis cancelled; the in-flight result will be ignored".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.failed"),
            LocalizedMessage::Simple("Sync analysis failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("sync.suggestion"),
            LocalizedMessage::Simple("Audio suggests shifting every cue by {offset}".to_string()),
        );
        cat.insert(
            MessageId::new("sync.needs_media"),
            LocalizedMessage::Simple(
                "open a video or audio file before detecting a sync offset".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.needs_cues"),
            LocalizedMessage::Simple(
                "at least two timed cues are needed to detect an offset".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.already_running"),
            LocalizedMessage::Simple("A sync analysis is already running".to_string()),
        );
        cat.insert(
            MessageId::new("sync.wait_for_finish"),
            LocalizedMessage::Simple("Wait for the sync analysis to finish".to_string()),
        );
        cat.insert(
            MessageId::new("sync.run_first"),
            LocalizedMessage::Simple(
                "Run an audio sync analysis before applying a shift".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.cues_changed"),
            LocalizedMessage::Simple(
                "the cue times changed since the analysis; run it again before applying a shift"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.already_aligned"),
            LocalizedMessage::Simple("The cues are already aligned with the audio".to_string()),
        );
        cat.insert(
            MessageId::new("sync.shift_applied"),
            LocalizedMessage::Simple(
                "Shifted every cue by {offset} to match the audio".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.shift_out_of_range"),
            LocalizedMessage::Simple(
                "the shift would move a cue outside the supported time range".to_string(),
            ),
        );

        // Burn report
        cat.insert(
            MessageId::new("burn.report"),
            LocalizedMessage::Simple("Burned {cues} cue(s) into {output}".to_string()),
        );

        // Translation report
        cat.insert(
            MessageId::new("translation.report"),
            LocalizedMessage::Simple("Translated {changed} cue(s) with {model}".to_string()),
        );
        cat.insert(
            MessageId::new("translation.no_changes"),
            LocalizedMessage::Simple("The provider returned no changed text".to_string()),
        );
        cat.insert(MessageId::new("translation.edited_during_run"), LocalizedMessage::Simple("Translated {changed} cue(s) with {model}; {skipped} edited during the run kept its text".to_string()));
        cat.insert(
            MessageId::new("translation.changed_during_run"),
            LocalizedMessage::Plural {
                zero: Some(
                    "{skipped} cue(s) changed during the run, so nothing was applied".to_string(),
                ),
                one: "1 cue changed during the run, so nothing was applied".to_string(),
                two: Some("2 cues changed during the run, so nothing was applied".to_string()),
                few: Some(
                    "{skipped} cues changed during the run, so nothing was applied".to_string(),
                ),
                many: Some(
                    "{skipped} cues changed during the run, so nothing was applied".to_string(),
                ),
                other: "{skipped} cues changed during the run, so nothing was applied".to_string(),
            },
        );
        cat.insert(
            MessageId::new("translation.running"),
            LocalizedMessage::Simple("Translating {scope} to {target}…".to_string()),
        );
        cat.insert(
            MessageId::new("translation.failed"),
            LocalizedMessage::Simple("Translation failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("translation.not_started"),
            LocalizedMessage::Simple("Translation not started: {error}".to_string()),
        );

        // Media loaded status
        cat.insert(
            MessageId::new("media.loaded"),
            LocalizedMessage::Simple("Media: {name} — {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("media.loaded_with_note"),
            LocalizedMessage::Simple("Media: {name} — {summary} ({note})".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_at"),
            LocalizedMessage::Simple("Preview at {time}".to_string()),
        );

        // Open recent
        cat.insert(
            MessageId::new("recent.open_failed"),
            LocalizedMessage::Simple("Could not open {path}: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("recent.save_failed"),
            LocalizedMessage::Simple("the recent list could not be saved: {error}".to_string()),
        );

        // Media track extraction
        cat.insert(
            MessageId::new("media.extracting"),
            LocalizedMessage::Simple("Extracting track #{index}…".to_string()),
        );

        // Time formatting (h:mm:ss.mmm for media panel)
        cat.insert(
            MessageId::new("media.time.zero"),
            LocalizedMessage::Simple("00:00.000".to_string()),
        );

        // File dialog titles
        cat.insert(
            MessageId::new("dialog.open_subtitle"),
            LocalizedMessage::Simple("Open a subtitle file".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.save_as"),
            LocalizedMessage::Simple("Save as".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_media"),
            LocalizedMessage::Simple("Open a video or audio file".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_ocr_image"),
            LocalizedMessage::Simple("Open an image with burned-in subtitles".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.burn_subtitles"),
            LocalizedMessage::Simple("Export video with burned-in subtitles".to_string()),
        );

        // File filter names
        cat.insert(
            MessageId::new("filter.subtitles"),
            LocalizedMessage::Simple("Subtitles".to_string()),
        );
        cat.insert(
            MessageId::new("filter.media"),
            LocalizedMessage::Simple("Media".to_string()),
        );
        cat.insert(
            MessageId::new("filter.images"),
            LocalizedMessage::Simple("Images".to_string()),
        );
        cat.insert(
            MessageId::new("filter.video"),
            LocalizedMessage::Simple("Video".to_string()),
        );

        // Wave-10 localization: panel statuses, drift analysis and task failures.
        cat.insert(
            MessageId::new("status.opened_path"),
            LocalizedMessage::Simple("Opened {path}".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_occurrences"),
            LocalizedMessage::Simple("Replaced {count} occurrence(s)".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match_to_replace"),
            LocalizedMessage::Simple("No match to replace".to_string()),
        );
        cat.insert(
            MessageId::new("status.repaired"),
            LocalizedMessage::Simple("Repaired {count} finding(s)".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_repair"),
            LocalizedMessage::Simple("No findings to repair".to_string()),
        );
        cat.insert(
            MessageId::new("status.discarded_drafts"),
            LocalizedMessage::Simple("Discarded {count} recovery file(s)".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_failed_error"),
            LocalizedMessage::Simple("draft not saved: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("recent.save_failed_status"),
            LocalizedMessage::Simple(
                "{status} — the recent list could not be saved: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.defaults_save_error"),
            LocalizedMessage::Simple("the defaults could not be saved: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.credential_store"),
            LocalizedMessage::Simple(
                "the credential store could not be reached: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.disclosure_save_error"),
            LocalizedMessage::Simple("the acknowledgement could not be saved: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.scope_selection"),
            LocalizedMessage::Simple("the selected cue".to_string()),
        );
        cat.insert(
            MessageId::new("ai.scope_cues"),
            LocalizedMessage::Simple("{count} cue(s)".to_string()),
        );
        cat.insert(
            MessageId::new("ai.last_run_changed_cues"),
            LocalizedMessage::Simple("The last run changed {count} cue(s).".to_string()),
        );
        cat.insert(
            MessageId::new("ai.language_arrow"),
            LocalizedMessage::Simple("→".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_incomplete"),
            LocalizedMessage::Simple("the preview tool returned an incomplete frame".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exported_path"),
            LocalizedMessage::Simple("Exported {path}".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync_drift_title"),
            LocalizedMessage::Simple("Sync and drift from audio".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_detect"),
            LocalizedMessage::Simple("Measure drift".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_correct"),
            LocalizedMessage::Simple("Correct drift".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_changed_reanalyse"),
            LocalizedMessage::Simple("The cue times changed; measure drift again.".to_string()),
        );
        cat.insert(
            MessageId::new("drift.already_running"),
            LocalizedMessage::Simple("A drift analysis is already running".to_string()),
        );
        cat.insert(
            MessageId::new("drift.needs_media"),
            LocalizedMessage::Simple(
                "open a video or audio file before measuring drift".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.needs_cues"),
            LocalizedMessage::Simple(
                "at least four timed cues are needed to measure drift".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.running"),
            LocalizedMessage::Simple("Measuring whether the sync offset drifts…".to_string()),
        );
        cat.insert(
            MessageId::new("drift.cancelled"),
            LocalizedMessage::Simple(
                "Drift analysis cancelled; the in-flight result will be ignored".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.error"),
            LocalizedMessage::Simple("Drift analysis: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("drift.failed"),
            LocalizedMessage::Simple("Drift analysis failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("drift.suggestion"),
            LocalizedMessage::Simple(
                "Audio suggests correcting drift from {start} to {end}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.run_first"),
            LocalizedMessage::Simple("Measure drift before applying a correction".to_string()),
        );
        cat.insert(
            MessageId::new("drift.cues_changed"),
            LocalizedMessage::Simple("the cue times changed since the analysis; run it again before applying a correction".to_string()),
        );
        cat.insert(
            MessageId::new("drift.corrected"),
            LocalizedMessage::Simple(
                "Corrected drift from {start} to {end} in one undo step".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.wait_for_finish"),
            LocalizedMessage::Simple("Wait for the drift analysis to finish".to_string()),
        );
        cat.insert(
            MessageId::new("translation.cues_changed_now"),
            LocalizedMessage::Simple(
                "{skipped} cue(s) changed during the run, so nothing was applied".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.task_media_analysis"),
            LocalizedMessage::Simple("the media analysis did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_track_listing"),
            LocalizedMessage::Simple("the track listing did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_keyframe_listing"),
            LocalizedMessage::Simple("the keyframe listing did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_extraction"),
            LocalizedMessage::Simple("the extraction did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_frame_extraction"),
            LocalizedMessage::Simple("the frame extraction did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_recognition"),
            LocalizedMessage::Simple("the recognition did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_video_ocr"),
            LocalizedMessage::Simple("the video OCR pass did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_export"),
            LocalizedMessage::Simple("the export did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_sync"),
            LocalizedMessage::Simple("the sync analysis did not finish".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_drift"),
            LocalizedMessage::Simple("the drift analysis did not finish".to_string()),
        );

        cat.insert(
            MessageId::new("prefs.language"),
            LocalizedMessage::Simple("Language".to_string()),
        );
        cat.insert(
            MessageId::new("issues.finding_line"),
            LocalizedMessage::Simple("{severity}: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_cps_only"),
            LocalizedMessage::Simple("No spaces (CPS only)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_plain"),
            LocalizedMessage::Simple("No spaces".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk_weighted"),
            LocalizedMessage::Simple("CJK weighted".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk_weighted_no_space"),
            LocalizedMessage::Simple("CJK weighted, no spaces".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.include_composition"),
            LocalizedMessage::Simple("Include combining marks".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.include_composition_no_space"),
            LocalizedMessage::Simple("Combining marks, no spaces".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_or_punctuation"),
            LocalizedMessage::Simple("No spaces or punctuation".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_or_punctuation_cps_only"),
            LocalizedMessage::Simple("No spaces/punctuation (CPS only)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.ignore_arabic_diacritics"),
            LocalizedMessage::Simple("Ignore Arabic diacritics".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.ignore_arabic_diacritics_no_space"),
            LocalizedMessage::Simple("Arabic diacritics, no spaces".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync_drift_description"),
            LocalizedMessage::Simple("Detect finds one constant shift that puts the most cue time on speech. Measure drift compares the early and late halves and suggests a linear correction only when it clearly beats that constant shift. These are aids, not word-level alignments.".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_suggestion"),
            LocalizedMessage::Simple("Suggested drift correction {start} at {start_at} s → {end} at {end_at} s — {coverage}% of cue time on speech (constant {constant}%, improvement +{improvement}%)".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_result_details"),
            LocalizedMessage::Simple("One undo step; shifts interpolate between the anchors and clamp outside them. {cues} cue(s) compared, {ignored} ignored.{ignored_note}{truncated_note}".to_string()),
        );
        cat.insert(
            MessageId::new("media.audio_only_short"),
            LocalizedMessage::Simple("audio only".to_string()),
        );
        cat.insert(
            MessageId::new("media.waveform_truncated"),
            LocalizedMessage::Simple("waveform truncated".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_samples"),
            LocalizedMessage::Simple("no audio samples were decoded".to_string()),
        );
        cat.insert(
            MessageId::new("media.nothing_read"),
            LocalizedMessage::Simple("nothing in {path} could be read:\n{notes}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.image_summary"),
            LocalizedMessage::Simple("{width}x{height} · {lines} line(s) · {language}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_environment"),
            LocalizedMessage::Simple("Environment variable".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_keyring"),
            LocalizedMessage::Simple("OS credential store".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint_invalid"),
            LocalizedMessage::Simple(
                "the endpoint must start with http:// or https:// and contain no spaces"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.target_invalid"),
            LocalizedMessage::Simple("enter a target language such as ar or en".to_string()),
        );
        cat.insert(
            MessageId::new("ai.no_non_empty_cues"),
            LocalizedMessage::Simple("the document has no non-empty cue to translate".to_string()),
        );
        cat.insert(
            MessageId::new("ai.run_cancelled"),
            LocalizedMessage::Simple("the translation run was cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cue_error"),
            LocalizedMessage::Simple("cue {cue}: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.same_output"),
            LocalizedMessage::Simple(
                "choose an output file other than the source video".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("burn.srt_write_error"),
            LocalizedMessage::Simple("the cues could not be written as SRT: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.no_text"),
            LocalizedMessage::Simple("the document produced no subtitle text".to_string()),
        );
        cat.insert(
            MessageId::new("burn.temp_srt_error"),
            LocalizedMessage::Simple("the temporary SRT: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.export_dir_error"),
            LocalizedMessage::Simple("could not create an export directory: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.export_dir_exhausted"),
            LocalizedMessage::Simple(
                "could not create an export directory after 16 attempts".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.shift_out_of_range"),
            LocalizedMessage::Simple(
                "the correction would move a cue outside the supported time range".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.no_rows"),
            LocalizedMessage::Simple("there are no rows to shift".to_string()),
        );
        cat.insert(
            MessageId::new("drift.not_finite"),
            LocalizedMessage::Simple("the correction is not finite".to_string()),
        );
        cat.insert(
            MessageId::new("drift.end_before_start"),
            LocalizedMessage::Simple("the correction would end a cue before it starts".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_duration_min"),
            LocalizedMessage::Simple(
                "the maximum duration must not be shorter than the minimum".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.field_empty"),
            LocalizedMessage::Simple("enter the {label}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.field_whole_number"),
            LocalizedMessage::Simple("{label} must be a whole number".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.field_range"),
            LocalizedMessage::Simple(
                "the {label} must be between {minimum} and {maximum}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.label_cps"),
            LocalizedMessage::Simple("characters per second".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_line_length"),
            LocalizedMessage::Simple("characters per line".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_lines"),
            LocalizedMessage::Simple("lines per cue".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_min_duration"),
            LocalizedMessage::Simple("minimum duration".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_max_duration"),
            LocalizedMessage::Simple("maximum duration".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_gap"),
            LocalizedMessage::Simple("minimum gap".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_missing_action"),
            LocalizedMessage::Simple("{label} has no shortcut".to_string()),
        );

        // Speech panel (ASR and TTS)
        cat.insert(
            MessageId::new("speech.title"),
            LocalizedMessage::Simple("Speech — whisper.cpp and local TTS".to_string()),
        );
        cat.insert(
            MessageId::new("speech.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("speech.asr.title"),
            LocalizedMessage::Simple("Transcribe audio".to_string()),
        );
        cat.insert(
            MessageId::new("speech.audio_none"),
            LocalizedMessage::Simple("No audio selected".to_string()),
        );
        cat.insert(
            MessageId::new("speech.open_audio"),
            LocalizedMessage::Simple("Choose audio or video…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.model"),
            LocalizedMessage::Simple("Model".to_string()),
        );
        cat.insert(
            MessageId::new("speech.model_placeholder"),
            LocalizedMessage::Simple("path to a whisper.cpp model file".to_string()),
        );
        cat.insert(
            MessageId::new("speech.language"),
            LocalizedMessage::Simple("Language".to_string()),
        );
        cat.insert(
            MessageId::new("speech.language_placeholder"),
            LocalizedMessage::Simple("en".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap"),
            LocalizedMessage::Simple("Cue gap (ms)".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap_placeholder"),
            LocalizedMessage::Simple("800".to_string()),
        );
        cat.insert(
            MessageId::new("speech.transcribe"),
            LocalizedMessage::Simple("Transcribe".to_string()),
        );
        cat.insert(
            MessageId::new("speech.cancel"),
            LocalizedMessage::Simple("Cancel".to_string()),
        );
        cat.insert(
            MessageId::new("speech.running"),
            LocalizedMessage::Simple("Transcribing…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.no_text"),
            LocalizedMessage::Simple("The transcript has no text".to_string()),
        );
        cat.insert(
            MessageId::new("speech.preview"),
            LocalizedMessage::Simple("Transcript".to_string()),
        );
        cat.insert(
            MessageId::new("speech.insert_cues"),
            LocalizedMessage::Simple("Insert cues".to_string()),
        );
        cat.insert(
            MessageId::new("speech.replace_document"),
            LocalizedMessage::Simple("Replace document".to_string()),
        );
        cat.insert(
            MessageId::new("speech.replaced_document"),
            LocalizedMessage::Simple("Replaced the document with {count} cue(s)".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap_used"),
            LocalizedMessage::Simple("Cue gap used: {gap} ms".to_string()),
        );
        cat.insert(MessageId::new("speech.description"), LocalizedMessage::Simple("One cue per run of words closer than the gap; at most {max_cues} cues and {max_chars} characters per cue. Nothing is written to the document until you press Insert cues.".to_string()));
        cat.insert(
            MessageId::new("speech.panel_hint"),
            LocalizedMessage::Simple("Transcription runs the locally installed whisper-cli over the chosen file. Nothing is uploaded; a missing binary or model is reported here.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.title"),
            LocalizedMessage::Simple("Speak text".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.text_placeholder"),
            LocalizedMessage::Simple("text to speak".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.from_selected"),
            LocalizedMessage::Simple("Use selected cue".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.output"),
            LocalizedMessage::Simple("Output WAV".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.output_placeholder"),
            LocalizedMessage::Simple("path to a new .wav file".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.choose_output"),
            LocalizedMessage::Simple("Choose…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.speak"),
            LocalizedMessage::Simple("Synthesise".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cancel"),
            LocalizedMessage::Simple("Cancel".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.running"),
            LocalizedMessage::Simple("Synthesising…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.done"),
            LocalizedMessage::Simple("Wrote {path}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.error"),
            LocalizedMessage::Simple("Synthesis failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.select_row"),
            LocalizedMessage::Simple("select a cue first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.selected_empty"),
            LocalizedMessage::Simple("the selected cue has no text".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cue_loaded"),
            LocalizedMessage::Simple("Loaded cue {number} into the text field".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.needs_text"),
            LocalizedMessage::Simple("type the text to speak first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.needs_output"),
            LocalizedMessage::Simple("choose an output file first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.already_running"),
            LocalizedMessage::Simple("a synthesis run is already in flight".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.writing_path"),
            LocalizedMessage::Simple("Writing {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cancelled"),
            LocalizedMessage::Simple("Synthesis cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("speech.backend_hint"),
            LocalizedMessage::Simple("The engine is found through SUBTITLE_RUST_WHISPER_CLI, SUBTITLE_RUST_PIPER and SUBTITLE_RUST_ESPEAK, or PATH. An existing WAV is never overwritten.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.audio_loaded"),
            LocalizedMessage::Simple("Chosen audio: {path}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.already_running"),
            LocalizedMessage::Simple("a transcription run is already in flight".to_string()),
        );
        cat.insert(
            MessageId::new("speech.busy"),
            LocalizedMessage::Simple("a speech run is already in flight".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_audio"),
            LocalizedMessage::Simple("choose an audio or video file first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_model"),
            LocalizedMessage::Simple("set the whisper.cpp model file first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_language"),
            LocalizedMessage::Simple("set a language code such as en or ar first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.invalid_gap"),
            LocalizedMessage::Simple("the cue gap must be between 0 and 60000 ms".to_string()),
        );
        cat.insert(
            MessageId::new("speech.transcribing_path"),
            LocalizedMessage::Simple("Transcribing {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.error"),
            LocalizedMessage::Simple("Transcription failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.result"),
            LocalizedMessage::Simple("Transcribed {name}: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.result_no_cues"),
            LocalizedMessage::Simple(
                "Transcribed {name}: {summary} — no cues to insert".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("speech.cancelled"),
            LocalizedMessage::Simple("Transcription cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("speech.run_first"),
            LocalizedMessage::Simple("run a transcription or alignment first".to_string()),
        );
        cat.insert(
            MessageId::new("speech.no_text_to_insert"),
            LocalizedMessage::Simple("the result has no cues to insert".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.title"),
            LocalizedMessage::Simple("Align document to audio".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.button"),
            LocalizedMessage::Simple("Align document to audio".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.cancel"),
            LocalizedMessage::Simple("Cancel alignment".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.running"),
            LocalizedMessage::Simple("Aligning the document text against the audio…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.running_path"),
            LocalizedMessage::Simple("Aligning document text against {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.needs_transcript"),
            LocalizedMessage::Simple("the document has no text to align".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.result"),
            LocalizedMessage::Simple("Aligned {name}: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.result_no_cues"),
            LocalizedMessage::Simple("Aligned {name}: {summary} — no cues to insert".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.error"),
            LocalizedMessage::Simple("Alignment failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.cancelled"),
            LocalizedMessage::Simple("Alignment cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.hint"),
            LocalizedMessage::Simple("Keeps the document's wording and measures only the timings. Set the audio, model and language above; the whole document is the reference transcript.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.description"),
            LocalizedMessage::Simple("The wording stays as written in the document; only the timings come from the audio. Nothing is written until you press Insert cues or Replace document.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.inserted_some"),
            LocalizedMessage::Simple(
                "Inserted {inserted} of {total} cue(s), first at {time}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("speech.inserted_all"),
            LocalizedMessage::Simple("Inserted {count} cue(s), first at {time}".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_speech_audio"),
            LocalizedMessage::Simple("Choose audio or video".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.save_speech"),
            LocalizedMessage::Simple("Save speech".to_string()),
        );
        cat.insert(
            MessageId::new("filter.wav"),
            LocalizedMessage::Simple("WAV audio".to_string()),
        );
        cat.insert(
            MessageId::new("error.speech_audio_cancelled"),
            LocalizedMessage::Simple("audio choice cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("error.speech_output_cancelled"),
            LocalizedMessage::Simple("output choice cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_transcription"),
            LocalizedMessage::Simple("the transcription task failed".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_alignment"),
            LocalizedMessage::Simple("the alignment task failed".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_synthesis"),
            LocalizedMessage::Simple("the synthesis task failed".to_string()),
        );
        cat.insert(
            MessageId::new("view.speech_panel"),
            LocalizedMessage::Simple("Speech".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_speech"),
            LocalizedMessage::Simple("Hide speech".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.speech"),
            LocalizedMessage::Simple("Speech".to_string()),
        );

        // Combined AI workspace panel
        cat.insert(
            MessageId::new("workspace.title"),
            LocalizedMessage::Simple("AI workspace".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.hint"),
            LocalizedMessage::Simple(
                "Run a source stage, then optionally translate and synthesize speech. Stage settings live in the Speech, OCR and AI panels.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.source"),
            LocalizedMessage::Simple("Source".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.document"),
            LocalizedMessage::Simple("Document".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.speech"),
            LocalizedMessage::Simple("Speech".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.ocr"),
            LocalizedMessage::Simple("OCR".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.not_set"),
            LocalizedMessage::Simple("not set".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.document_count"),
            LocalizedMessage::Simple("{count} cue(s) in the document".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.speech_source"),
            LocalizedMessage::Simple("Audio: {file}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.ocr_source"),
            LocalizedMessage::Simple("Image: {file}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_speech_settings"),
            LocalizedMessage::Simple("Speech settings".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_ocr_settings"),
            LocalizedMessage::Simple("OCR settings".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_ai_settings"),
            LocalizedMessage::Simple("AI settings".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.translate"),
            LocalizedMessage::Simple("Translate with the AI provider".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.translate_summary"),
            LocalizedMessage::Simple("Endpoint: {endpoint}; model: {model}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.tts"),
            LocalizedMessage::Simple("Synthesize speech to a WAV file".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.tts_summary"),
            LocalizedMessage::Simple("Output: {output}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.run"),
            LocalizedMessage::Simple("Run".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.cancel"),
            LocalizedMessage::Simple("Cancel".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.running"),
            LocalizedMessage::Simple("Running: {stage}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.remaining"),
            LocalizedMessage::Simple("{count} stage(s) remaining".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.done"),
            LocalizedMessage::Simple("Workspace run finished".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.cancelled"),
            LocalizedMessage::Simple("Workspace run cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.failed"),
            LocalizedMessage::Simple("Workspace run failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.failed_generic"),
            LocalizedMessage::Simple("the stage could not start".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.already_running"),
            LocalizedMessage::Simple("a workspace run is already in progress".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage_busy"),
            LocalizedMessage::Simple(
                "that stage is already running; wait for it or cancel it first".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.text_too_long"),
            LocalizedMessage::Simple(
                "the document text is {chars} characters, over the {limit}-character synthesis limit"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.nothing_to_do"),
            LocalizedMessage::Simple(
                "choose a source stage or enable translation or speech synthesis".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.stage.asr"),
            LocalizedMessage::Simple("Transcribe speech".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.ocr"),
            LocalizedMessage::Simple("Recognize text".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.translate"),
            LocalizedMessage::Simple("Translate".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.tts"),
            LocalizedMessage::Simple("Synthesize speech".to_string()),
        );
        cat.insert(
            MessageId::new("view.workspace_panel"),
            LocalizedMessage::Simple("AI workspace".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_workspace"),
            LocalizedMessage::Simple("Hide AI workspace".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.workspace"),
            LocalizedMessage::Simple("Workspace".to_string()),
        );
        cat.insert(
            MessageId::new("menu.subtitle"),
            LocalizedMessage::Simple("Subtitle".to_string()),
        );
        cat.insert(
            MessageId::new("menu.video"),
            LocalizedMessage::Simple("Video".to_string()),
        );
        cat.insert(
            MessageId::new("menu.audio"),
            LocalizedMessage::Simple("Audio".to_string()),
        );
        cat.insert(
            MessageId::new("menu.ai"),
            LocalizedMessage::Simple("AI".to_string()),
        );
        cat.insert(
            MessageId::new("menu.window"),
            LocalizedMessage::Simple("Window".to_string()),
        );
        cat.insert(
            MessageId::new("menu.tools"),
            LocalizedMessage::Simple("Tools".to_string()),
        );
        cat.insert(
            MessageId::new("menu.help"),
            LocalizedMessage::Simple("Help".to_string()),
        );
        cat.insert(
            MessageId::new("menu.command_palette"),
            LocalizedMessage::Simple("Command palette".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_theme"),
            LocalizedMessage::Simple("Toggle theme".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_media"),
            LocalizedMessage::Simple("Media panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_ocr"),
            LocalizedMessage::Simple("OCR panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_ai"),
            LocalizedMessage::Simple("AI panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_workspace"),
            LocalizedMessage::Simple("AI workspace".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_speech"),
            LocalizedMessage::Simple("Speech panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_batch"),
            LocalizedMessage::Simple("Batch panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_preferences"),
            LocalizedMessage::Simple("Preferences".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_spellcheck"),
            LocalizedMessage::Simple("Spell check".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_update_center"),
            LocalizedMessage::Simple("Update center".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_issues"),
            LocalizedMessage::Simple("Issues panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_media"),
            LocalizedMessage::Simple("Open media…".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_speech_audio"),
            LocalizedMessage::Simple("Open speech audio…".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_ocr_image"),
            LocalizedMessage::Simple("Open OCR image…".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_editor"),
            LocalizedMessage::Simple("Focus cue editor".to_string()),
        );
        cat.insert(
            MessageId::new("command.keyboard_shortcuts"),
            LocalizedMessage::Simple("Keyboard shortcuts".to_string()),
        );
        cat.insert(
            MessageId::new("command.apply_timing"),
            LocalizedMessage::Simple("Apply timing".to_string()),
        );
        cat.insert(
            MessageId::new("command.shift_earlier"),
            LocalizedMessage::Simple("Shift all earlier by 1 second".to_string()),
        );
        cat.insert(
            MessageId::new("command.shift_later"),
            LocalizedMessage::Simple("Shift all later by 1 second".to_string()),
        );
        cat.insert(
            MessageId::new("command.run_spellcheck"),
            LocalizedMessage::Simple("Run spell check".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_play_pause"),
            LocalizedMessage::Simple("Play / pause".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_stop"),
            LocalizedMessage::Simple("Stop playback".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_preview_position"),
            LocalizedMessage::Simple("Preview at playhead".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_preview_cue"),
            LocalizedMessage::Simple("Preview selected cue".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_sweep"),
            LocalizedMessage::Simple("Sweep keyframes".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_accept_sweep"),
            LocalizedMessage::Simple("Accept sweep proposals".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_dismiss_sweep"),
            LocalizedMessage::Simple("Dismiss sweep proposals".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_ocr"),
            LocalizedMessage::Simple("Read cues from video (OCR)".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_transcribe"),
            LocalizedMessage::Simple("Transcribe speech".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_transcribe"),
            LocalizedMessage::Simple("Cancel transcription".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_align"),
            LocalizedMessage::Simple("Align subtitles to speech".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_align"),
            LocalizedMessage::Simple("Cancel alignment".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_synthesize"),
            LocalizedMessage::Simple("Synthesize speech".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_synthesize"),
            LocalizedMessage::Simple("Cancel speech synthesis".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_detect_sync"),
            LocalizedMessage::Simple("Detect sync offset".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_sync"),
            LocalizedMessage::Simple("Cancel sync detection".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_apply_sync"),
            LocalizedMessage::Simple("Apply sync offset".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_detect_drift"),
            LocalizedMessage::Simple("Detect timing drift".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_drift"),
            LocalizedMessage::Simple("Cancel drift detection".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_apply_drift"),
            LocalizedMessage::Simple("Apply drift correction".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_translate_document"),
            LocalizedMessage::Simple("Translate document".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_translate_selected"),
            LocalizedMessage::Simple("Translate selected cue".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_cancel"),
            LocalizedMessage::Simple("Cancel translation".to_string()),
        );
        cat.insert(
            MessageId::new("command.dismiss_panel"),
            LocalizedMessage::Simple("Close active panel".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_next"),
            LocalizedMessage::Simple("Focus next control".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_previous"),
            LocalizedMessage::Simple("Focus previous control".to_string()),
        );
        cat.insert(
            MessageId::new("command.check_for_updates"),
            LocalizedMessage::Simple("Check for updates".to_string()),
        );
        cat.insert(
            MessageId::new("status.unknown_command"),
            LocalizedMessage::Simple("Unknown command: {id}".to_string()),
        );
        cat.insert(
            MessageId::new("palette.title"),
            LocalizedMessage::Simple("Command palette".to_string()),
        );
        cat.insert(
            MessageId::new("palette.placeholder"),
            LocalizedMessage::Simple("Type a command…".to_string()),
        );
        cat.insert(
            MessageId::new("palette.empty"),
            LocalizedMessage::Simple("No matching commands".to_string()),
        );
        cat.insert(
            MessageId::new("palette.hint"),
            LocalizedMessage::Simple(
                "Arrow Up/Down navigate · Enter runs · Esc closes".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("palette.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("update.title"),
            LocalizedMessage::Simple("Update center".to_string()),
        );
        cat.insert(
            MessageId::new("update.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("update.version_label"),
            LocalizedMessage::Simple("Installed version {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_label"),
            LocalizedMessage::Simple("Channel".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_stable"),
            LocalizedMessage::Simple("Stable".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_beta"),
            LocalizedMessage::Simple("Beta".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_nightly"),
            LocalizedMessage::Simple("Nightly".to_string()),
        );
        cat.insert(
            MessageId::new("update.url_label"),
            LocalizedMessage::Simple("Manifest URL".to_string()),
        );
        cat.insert(
            MessageId::new("update.url_placeholder"),
            LocalizedMessage::Simple("https://…/manifest.json".to_string()),
        );
        cat.insert(
            MessageId::new("update.trust_anchor_label"),
            LocalizedMessage::Simple("Trust anchor".to_string()),
        );
        cat.insert(
            MessageId::new("update.trust_anchor_placeholder"),
            LocalizedMessage::Simple("Ed25519 public key".to_string()),
        );
        cat.insert(
            MessageId::new("update.check"),
            LocalizedMessage::Simple("Check for updates".to_string()),
        );
        cat.insert(
            MessageId::new("update.checking"),
            LocalizedMessage::Simple("Checking for updates…".to_string()),
        );
        cat.insert(
            MessageId::new("update.working"),
            LocalizedMessage::Simple("Working…".to_string()),
        );
        cat.insert(
            MessageId::new("update.offline_title"),
            LocalizedMessage::Simple("Offline mode is on".to_string()),
        );
        cat.insert(
            MessageId::new("update.offline_notice"),
            LocalizedMessage::Simple(
                "Turn off offline mode in Preferences to check for updates.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.offline_refused"),
            LocalizedMessage::Simple("Updates are disabled while offline mode is on".to_string()),
        );
        cat.insert(
            MessageId::new("update.already_busy"),
            LocalizedMessage::Simple("An update task is already running".to_string()),
        );
        cat.insert(
            MessageId::new("update.invalid_url"),
            LocalizedMessage::Simple("Invalid manifest URL: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.invalid_trust_anchor"),
            LocalizedMessage::Simple("Invalid trust anchor: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.unsupported_platform"),
            LocalizedMessage::Simple(
                "This platform or architecture is not supported by the updater".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error"),
            LocalizedMessage::Simple("Update check failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.resource.manifest"),
            LocalizedMessage::Simple("manifest".to_string()),
        );
        cat.insert(
            MessageId::new("update.resource.artifact"),
            LocalizedMessage::Simple("artifact".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.fetch"),
            LocalizedMessage::Simple("The network request failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.request"),
            LocalizedMessage::Simple("The {resource} request returned status {status}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.too_large"),
            LocalizedMessage::Simple(
                "The {resource} is {size} bytes, larger than the {limit} byte limit".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.body_too_large"),
            LocalizedMessage::Simple("The {resource} exceeds the {limit} byte limit".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.artifact_length"),
            LocalizedMessage::Simple(
                "The artifact response declares {declared} bytes, expected {expected}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.current_exe"),
            LocalizedMessage::Simple(
                "Could not locate the running application binary: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.task"),
            LocalizedMessage::Simple("The background update task stopped: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.manifest_too_large"),
            LocalizedMessage::Simple(
                "The update manifest is larger than the allowed limit".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.malformed_envelope"),
            LocalizedMessage::Simple("The update envelope is malformed".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_encoding"),
            LocalizedMessage::Simple("The update response is not valid base64".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.public_key"),
            LocalizedMessage::Simple(
                "The update trust anchor is not a valid Ed25519 public key".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.signature"),
            LocalizedMessage::Simple("The update manifest signature is invalid".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_manifest"),
            LocalizedMessage::Simple("The update manifest is invalid".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.unsupported_schema"),
            LocalizedMessage::Simple(
                "The update manifest uses unsupported schema {schema}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.manifest_expired"),
            LocalizedMessage::Simple("The update manifest expired at {expires_at}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.manifest_not_yet_valid"),
            LocalizedMessage::Simple(
                "The update manifest is not valid until {published_at}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.channel_mismatch"),
            LocalizedMessage::Simple(
                "The update manifest is for the {found} channel, not {expected}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.no_artifact"),
            LocalizedMessage::Simple("No update artifact for {platform}/{arch}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.client_too_old"),
            LocalizedMessage::Simple(
                "This release requires version {min_supported} or newer (running {current}); install the latest release manually".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.insecure_url"),
            LocalizedMessage::Simple(
                "The update URL must be an https URL without embedded credentials".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.size"),
            LocalizedMessage::Simple(
                "The downloaded artifact is {actual} bytes, expected {expected}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.digest"),
            LocalizedMessage::Simple(
                "The downloaded artifact digest does not match the manifest".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.unsafe_file_name"),
            LocalizedMessage::Simple("The artifact file name is unsafe: {name}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_exists"),
            LocalizedMessage::Simple("A rollback backup already exists at {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.pending_update_exists"),
            LocalizedMessage::Simple(
                "A pending update marker already exists at {path}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_pending_update"),
            LocalizedMessage::Simple("The pending update marker is invalid".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.no_backup"),
            LocalizedMessage::Simple("No rollback backup exists at {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.package_managed"),
            LocalizedMessage::Simple(
                "The installation at {path} is managed by a package manager; update it through the system package manager or installer".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.io"),
            LocalizedMessage::Simple(
                "Could not complete the file operation on {path}: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.cancelled"),
            LocalizedMessage::Simple("The update operation was cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_download_metadata"),
            LocalizedMessage::Simple(
                "The saved partial download metadata is invalid: {detail}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.corrupt_partial"),
            LocalizedMessage::Simple("The partial download is corrupt: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_journal"),
            LocalizedMessage::Simple("The update journal is invalid: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.update_in_progress"),
            LocalizedMessage::Simple("Another update is already in progress ({path})".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_corrupt"),
            LocalizedMessage::Simple("The rollback backup at {path} is corrupt".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_missing"),
            LocalizedMessage::Simple("The rollback backup at {path} is missing".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.recovery_failed"),
            LocalizedMessage::Simple("Update recovery failed: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.health_check_failed"),
            LocalizedMessage::Simple(
                "The installed update failed its health check: {detail}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.insufficient_disk_space"),
            LocalizedMessage::Simple(
                "Insufficient disk space: {required} bytes required, {available} available"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_resource_limits"),
            LocalizedMessage::Simple(
                "The update resource limits are invalid: {detail}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_trust_root"),
            LocalizedMessage::Simple("The update trust root is invalid: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.key_expired"),
            LocalizedMessage::Simple("The signing key {key_id} has expired".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.key_not_yet_valid"),
            LocalizedMessage::Simple("The signing key {key_id} is not yet valid".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.trust_threshold"),
            LocalizedMessage::Simple(
                "The {role} signature threshold is not met: {verified} of {required} verified"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.key_revoked"),
            LocalizedMessage::Simple("The signing key {key_id} has been revoked".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.unknown_key"),
            LocalizedMessage::Simple(
                "The signing key {key_id} is not in the verified trust root".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_replay_state"),
            LocalizedMessage::Simple("The update replay state is invalid: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.replay"),
            LocalizedMessage::Simple("Update replay or downgrade detected: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.retry_blocked"),
            LocalizedMessage::Simple(
                "Version {version} failed its health check recently; try again after {retry_after}"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.up_to_date"),
            LocalizedMessage::Simple("Version {version} is up to date".to_string()),
        );
        cat.insert(
            MessageId::new("update.available"),
            LocalizedMessage::Simple("Version {version} is available".to_string()),
        );
        cat.insert(
            MessageId::new("update.available_mandatory"),
            LocalizedMessage::Simple("Version {version} is available and required".to_string()),
        );
        cat.insert(
            MessageId::new("update.mandatory_notice"),
            LocalizedMessage::Simple(
                "This update includes an important fix and is required; it cannot be postponed."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.offer_title"),
            LocalizedMessage::Simple("Available update".to_string()),
        );
        cat.insert(
            MessageId::new("update.notes"),
            LocalizedMessage::Simple("Release notes".to_string()),
        );
        cat.insert(
            MessageId::new("update.notes_empty"),
            LocalizedMessage::Simple("No release notes were provided.".to_string()),
        );
        cat.insert(
            MessageId::new("update.artifact_info"),
            LocalizedMessage::Simple(
                "Version {version} · {platform} {arch} · {size} bytes".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.digest_info"),
            LocalizedMessage::Simple("SHA-256: {sha256}".to_string()),
        );
        cat.insert(
            MessageId::new("update.download"),
            LocalizedMessage::Simple("Download and install".to_string()),
        );
        cat.insert(
            MessageId::new("update.downloading"),
            LocalizedMessage::Simple("Downloading {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.pause"),
            LocalizedMessage::Simple("Pause download".to_string()),
        );
        cat.insert(
            MessageId::new("update.resume"),
            LocalizedMessage::Simple("Resume download".to_string()),
        );
        cat.insert(
            MessageId::new("update.discard"),
            LocalizedMessage::Simple("Discard paused download".to_string()),
        );
        cat.insert(
            MessageId::new("update.cancel"),
            LocalizedMessage::Simple("Cancel update".to_string()),
        );
        cat.insert(
            MessageId::new("update.pausing"),
            LocalizedMessage::Simple(
                "Pausing {version} after saving the downloaded part…".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.resuming"),
            LocalizedMessage::Simple("Resuming {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.paused"),
            LocalizedMessage::Simple(
                "Paused {version} at {downloaded} bytes; resume when ready".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.cancelled"),
            LocalizedMessage::Simple("Update cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_cancelled"),
            LocalizedMessage::Simple("Update cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_paused"),
            LocalizedMessage::Simple("Paused update {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.package_handoff_title"),
            LocalizedMessage::Simple(
                "Update this installation with its package manager".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.diagnostics_title"),
            LocalizedMessage::Simple("Last update transaction".to_string()),
        );
        cat.insert(
            MessageId::new("update.installed"),
            LocalizedMessage::Simple("Version {version} installed".to_string()),
        );
        cat.insert(
            MessageId::new("update.restart_hint"),
            LocalizedMessage::Simple("Restart the app to run the new version.".to_string()),
        );
        cat.insert(
            MessageId::new("update.health_trial"),
            LocalizedMessage::Simple(
                "Version {version} is on trial; it is confirmed automatically after the health check".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.health_confirmed"),
            LocalizedMessage::Simple("Version {version} confirmed healthy".to_string()),
        );
        cat.insert(
            MessageId::new("update.health_hint"),
            LocalizedMessage::Simple(
                "This version is on trial. It is confirmed automatically once the health check passes.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.health_error"),
            LocalizedMessage::Simple("Could not confirm the update: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.install_error"),
            LocalizedMessage::Simple("Could not install the update: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.nothing_to_install"),
            LocalizedMessage::Simple("Check for an update first".to_string()),
        );
        cat.insert(
            MessageId::new("update.rollback"),
            LocalizedMessage::Simple("Roll back update".to_string()),
        );
        cat.insert(
            MessageId::new("update.rolling_back"),
            LocalizedMessage::Simple("Rolling back…".to_string()),
        );
        cat.insert(
            MessageId::new("update.rolled_back"),
            LocalizedMessage::Simple("The previous version was restored".to_string()),
        );
        cat.insert(
            MessageId::new("update.no_backup"),
            LocalizedMessage::Simple("There is no update backup to roll back to".to_string()),
        );
        cat.insert(
            MessageId::new("update.rollback_error"),
            LocalizedMessage::Simple("Could not roll back the update: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.footer"),
            LocalizedMessage::Simple("Updates require a signed manifest over HTTPS and verify SHA-256 before installing.".to_string()),
        );
        cat.insert(
            MessageId::new("update.badge"),
            LocalizedMessage::Simple("Update {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.badge_mandatory"),
            LocalizedMessage::Simple("Required update {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.remind_later"),
            LocalizedMessage::Simple("Remind later".to_string()),
        );
        cat.insert(
            MessageId::new("update.reminded"),
            LocalizedMessage::Simple(
                "Update reminder dismissed. Check again whenever you like.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.mandatory_required"),
            LocalizedMessage::Simple(
                "This update is required and cannot be postponed.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.progress"),
            LocalizedMessage::Simple("Downloading {version} — {percent}%".to_string()),
        );
        cat.insert(
            MessageId::new("update.verifying"),
            LocalizedMessage::Simple("Verifying and installing {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_title"),
            LocalizedMessage::Simple("Update history".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_available"),
            LocalizedMessage::Simple("{version} offered".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_available_mandatory"),
            LocalizedMessage::Simple("{version} offered (required)".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_installed"),
            LocalizedMessage::Simple("{version} installed".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_rollback"),
            LocalizedMessage::Simple("Update rolled back".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_up_to_date"),
            LocalizedMessage::Simple("Checked: {version} is up to date".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_error"),
            LocalizedMessage::Simple("Update check failed".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_confirmed"),
            LocalizedMessage::Simple("{version} confirmed healthy".to_string()),
        );
        cat.insert(
            MessageId::new("spell.title"),
            LocalizedMessage::Simple("Spell check".to_string()),
        );
        cat.insert(
            MessageId::new("spell.close"),
            LocalizedMessage::Simple("Close".to_string()),
        );
        cat.insert(
            MessageId::new("spell.language_label"),
            LocalizedMessage::Simple("Language".to_string()),
        );
        cat.insert(
            MessageId::new("spell.language_placeholder"),
            LocalizedMessage::Simple("en_US".to_string()),
        );
        cat.insert(
            MessageId::new("spell.folder_label"),
            LocalizedMessage::Simple("Dictionary folder".to_string()),
        );
        cat.insert(
            MessageId::new("spell.folder_placeholder"),
            LocalizedMessage::Simple("Path to dictionaries".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_label"),
            LocalizedMessage::Simple("Spell backend".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_placeholder"),
            LocalizedMessage::Simple("Path to hunspell".to_string()),
        );
        cat.insert(
            MessageId::new("spell.browse"),
            LocalizedMessage::Simple("Browse…".to_string()),
        );
        cat.insert(
            MessageId::new("spell.scan"),
            LocalizedMessage::Simple("Scan document".to_string()),
        );
        cat.insert(
            MessageId::new("spell.running"),
            LocalizedMessage::Simple("Scanning…".to_string()),
        );
        cat.insert(
            MessageId::new("spell.already_running"),
            LocalizedMessage::Simple("A spell check is already running".to_string()),
        );
        cat.insert(
            MessageId::new("spell.needs_document"),
            LocalizedMessage::Simple("Open or write a document before scanning".to_string()),
        );
        cat.insert(
            MessageId::new("spell.clean"),
            LocalizedMessage::Simple("No spelling issues found".to_string()),
        );
        cat.insert(
            MessageId::new("spell.found"),
            LocalizedMessage::Simple("Found spelling issues: {count}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error"),
            LocalizedMessage::Simple("Spell check failed: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.missing_language"),
            LocalizedMessage::Simple(
                "Enter a language code before scanning (for example en_US)".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.backend_not_found"),
            LocalizedMessage::Simple(
                "No spell checker was found on PATH; install enchant, hunspell or aspell"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.binary_not_file"),
            LocalizedMessage::Simple("The spell-checker path {path} is not a file".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.probe_backend"),
            LocalizedMessage::Simple(
                "The spell checker could not answer the test word".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.folder_not_directory"),
            LocalizedMessage::Simple("The dictionary folder {path} is not a directory".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.load_language"),
            LocalizedMessage::Simple("The language dictionaries could not be loaded".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_missing_folder"),
            LocalizedMessage::Simple("Set a dictionary folder before adding words".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_missing_language"),
            LocalizedMessage::Simple("Enter a language code before adding a word".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_dictionary"),
            LocalizedMessage::Simple("The user dictionary could not be updated".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.scan"),
            LocalizedMessage::Simple("The scan could not finish".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.internal"),
            LocalizedMessage::Simple(
                "The background task stopped unexpectedly: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.stale"),
            LocalizedMessage::Simple(
                "The document changed since the last scan; scan again.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.applied"),
            LocalizedMessage::Simple("Replaced {word} with {replacement}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.changed_all"),
            LocalizedMessage::Simple("Replaced all occurrences of {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignored"),
            LocalizedMessage::Simple("Ignored {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.added_word"),
            LocalizedMessage::Simple("Added {word} to the user dictionary".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_word_error"),
            LocalizedMessage::Simple("Could not add the word: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.paragraph"),
            LocalizedMessage::Simple("Paragraph {index}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.apply"),
            LocalizedMessage::Simple("Apply".to_string()),
        );
        cat.insert(
            MessageId::new("spell.change_all_hint"),
            LocalizedMessage::Simple("Change all to {replacement}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignore"),
            LocalizedMessage::Simple("Ignore".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_word"),
            LocalizedMessage::Simple("Add to dictionary".to_string()),
        );
        cat.insert(
            MessageId::new("spell.no_suggestions"),
            LocalizedMessage::Simple("No suggestions".to_string()),
        );
        cat.insert(
            MessageId::new("spell.footer"),
            LocalizedMessage::Simple(
                "Spell check runs locally and never uploads your text.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.folder_cancelled"),
            LocalizedMessage::Simple("Folder selection cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_cancelled"),
            LocalizedMessage::Simple("File selection cancelled".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignore_all"),
            LocalizedMessage::Simple("Ignore all".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_name"),
            LocalizedMessage::Simple("Add to names".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undo"),
            LocalizedMessage::Simple("Undo".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undone"),
            LocalizedMessage::Simple("Undone: {action}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.nothing_to_undo"),
            LocalizedMessage::Simple("Nothing to undo".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undo_error"),
            LocalizedMessage::Simple("Could not undo: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignored_all"),
            LocalizedMessage::Simple("Ignored all occurrences of {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.added_name"),
            LocalizedMessage::Simple("Added {word} to the names list".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_name_error"),
            LocalizedMessage::Simple("Could not add the name: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.remember_use_always"),
            LocalizedMessage::Simple("Remember use-always list".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_title"),
            LocalizedMessage::Simple("Use always".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_empty"),
            LocalizedMessage::Simple("No use-always pairs".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_from_placeholder"),
            LocalizedMessage::Simple("Misspelled word".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_to_placeholder"),
            LocalizedMessage::Simple("Replacement".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_add"),
            LocalizedMessage::Simple("Add pair".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_remove"),
            LocalizedMessage::Simple("Remove".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_added"),
            LocalizedMessage::Simple("Added use-always pair {from} -> {to}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_removed"),
            LocalizedMessage::Simple("Removed use-always pair {from}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_invalid"),
            LocalizedMessage::Simple(
                "Enter both the misspelled word and its replacement".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.use_always_error"),
            LocalizedMessage::Simple("Could not update the use-always list: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.clean_after_replacements"),
            LocalizedMessage::Simple(
                "No spelling issues left; applied {count} use-always replacement(s)".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.found_after_replacements"),
            LocalizedMessage::Simple(
                "Found spelling issues: {count} (applied {replacements} use-always replacement(s))"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.remove_dictionary"),
            LocalizedMessage::Simple("The user dictionary word could not be removed".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.names"),
            LocalizedMessage::Simple("The names list could not be updated".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.use_always"),
            LocalizedMessage::Simple("The use-always list could not be updated".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.spell_folder"),
            LocalizedMessage::Simple("Choose dictionary folder".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.spell_binary"),
            LocalizedMessage::Simple("Choose spell backend binary".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_spell"),
            LocalizedMessage::Simple("the spell check task could not run".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_update"),
            LocalizedMessage::Simple("the update check task could not run".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_update_download"),
            LocalizedMessage::Simple("the update download task could not run".to_string()),
        );

        cat
    }

    /// The built-in Arabic catalogue.
    fn arabic_catalogue() -> MessageCatalogue {
        let mut cat = MessageCatalogue::new();

        // Menu bar
        cat.insert(
            MessageId::new("menu.file"),
            LocalizedMessage::Simple("ملف".to_string()),
        );
        cat.insert(
            MessageId::new("menu.edit"),
            LocalizedMessage::Simple("تحرير".to_string()),
        );
        cat.insert(
            MessageId::new("menu.view"),
            LocalizedMessage::Simple("عرض".to_string()),
        );

        // File menu
        cat.insert(
            MessageId::new("file.open"),
            LocalizedMessage::Simple("فتح".to_string()),
        );
        cat.insert(
            MessageId::new("file.save"),
            LocalizedMessage::Simple("حفظ".to_string()),
        );
        cat.insert(
            MessageId::new("file.save_as"),
            LocalizedMessage::Simple("حفظ باسم".to_string()),
        );
        cat.insert(
            MessageId::new("file.new"),
            LocalizedMessage::Simple("جديد".to_string()),
        );
        cat.insert(
            MessageId::new("file.burn"),
            LocalizedMessage::Simple("حرق الترجمة…".to_string()),
        );
        cat.insert(
            MessageId::new("file.restore_draft"),
            LocalizedMessage::Simple("استعادة المسودة".to_string()),
        );
        cat.insert(
            MessageId::new("file.discard_draft"),
            LocalizedMessage::Simple("التخلص من المسودة".to_string()),
        );

        // Edit menu
        cat.insert(
            MessageId::new("edit.undo"),
            LocalizedMessage::Simple("تراجع".to_string()),
        );
        cat.insert(
            MessageId::new("edit.redo"),
            LocalizedMessage::Simple("إعادة".to_string()),
        );
        cat.insert(
            MessageId::new("edit.insert"),
            LocalizedMessage::Simple("إدراج".to_string()),
        );
        cat.insert(
            MessageId::new("edit.delete"),
            LocalizedMessage::Simple("حذف".to_string()),
        );
        cat.insert(
            MessageId::new("edit.split"),
            LocalizedMessage::Simple("تقسيم".to_string()),
        );
        cat.insert(
            MessageId::new("edit.merge"),
            LocalizedMessage::Simple("دمج".to_string()),
        );
        cat.insert(
            MessageId::new("edit.sort"),
            LocalizedMessage::Simple("ترتيب حسب البداية".to_string()),
        );

        // View menu
        cat.insert(
            MessageId::new("view.toggle_theme"),
            LocalizedMessage::Simple("تبديل المظهر".to_string()),
        );
        cat.insert(
            MessageId::new("view.light_theme"),
            LocalizedMessage::Simple("مظهر فاتح".to_string()),
        );
        cat.insert(
            MessageId::new("view.dark_theme"),
            LocalizedMessage::Simple("مظهر داكن".to_string()),
        );
        cat.insert(
            MessageId::new("view.show_media"),
            LocalizedMessage::Simple("إظهار الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_media"),
            LocalizedMessage::Simple("إخفاء الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("view.ocr_panel"),
            LocalizedMessage::Simple("لوحة OCR".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_ocr"),
            LocalizedMessage::Simple("إخفاء OCR".to_string()),
        );
        cat.insert(
            MessageId::new("view.preferences"),
            LocalizedMessage::Simple("التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_preferences"),
            LocalizedMessage::Simple("إخفاء التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("view.ai_panel"),
            LocalizedMessage::Simple("لوحة الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_ai"),
            LocalizedMessage::Simple("إخفاء الذكاء الاصطناعي".to_string()),
        );

        // Toolbar
        cat.insert(
            MessageId::new("toolbar.paragraphs"),
            LocalizedMessage::Plural {
                zero: Some("0 فقرات".to_string()),
                one: "فقرة واحدة".to_string(),
                two: Some("فقراتان".to_string()),
                few: Some("{count} فقرات".to_string()),
                many: Some("{count} فقرة".to_string()),
                other: "{count} فقرة".to_string(),
            },
        );
        cat.insert(
            MessageId::new("toolbar.checks"),
            LocalizedMessage::Simple("التدقيق: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.ocr"),
            LocalizedMessage::Simple("OCR".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.ai"),
            LocalizedMessage::Simple("الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.preferences"),
            LocalizedMessage::Simple("التفضيلات".to_string()),
        );

        // Search bar
        cat.insert(
            MessageId::new("search.find_placeholder"),
            LocalizedMessage::Simple("نص البحث (حساس لحالة الحروف)…".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace_placeholder"),
            LocalizedMessage::Simple("استبدال بـ…".to_string()),
        );
        cat.insert(
            MessageId::new("search.find_next"),
            LocalizedMessage::Simple("البحث التالي".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace"),
            LocalizedMessage::Simple("استبدال".to_string()),
        );
        cat.insert(
            MessageId::new("search.replace_all"),
            LocalizedMessage::Simple("استبدال الكل".to_string()),
        );

        // Grid
        cat.insert(
            MessageId::new("grid.arabic_sample"),
            LocalizedMessage::Simple("نموذج عربي (التشكيل والاتجاه):".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_number"),
            LocalizedMessage::Simple("#".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_duration"),
            LocalizedMessage::Simple("المدة".to_string()),
        );
        cat.insert(
            MessageId::new("grid.col_text"),
            LocalizedMessage::Simple("النص".to_string()),
        );

        // Editor panel
        cat.insert(
            MessageId::new("editor.row_label"),
            LocalizedMessage::Simple("الصف {number}".to_string()),
        );
        cat.insert(
            MessageId::new("editor.no_row_selected"),
            LocalizedMessage::Simple("لم يتم تحديد صف".to_string()),
        );
        cat.insert(
            MessageId::new("editor.char_count"),
            LocalizedMessage::Plural {
                zero: Some("0 أحرف".to_string()),
                one: "حرف واحد".to_string(),
                two: Some("حرفان".to_string()),
                few: Some("{count} أحرف".to_string()),
                many: Some("{count} حرفاً".to_string()),
                other: "{count} حرفاً".to_string(),
            },
        );
        cat.insert(
            MessageId::new("editor.start"),
            LocalizedMessage::Simple("البداية".to_string()),
        );
        cat.insert(
            MessageId::new("editor.end"),
            LocalizedMessage::Simple("النهاية".to_string()),
        );
        cat.insert(
            MessageId::new("editor.apply_timing"),
            LocalizedMessage::Simple("تطبيق التوقيت".to_string()),
        );
        cat.insert(
            MessageId::new("editor.minus_100ms"),
            LocalizedMessage::Simple("-100 ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("editor.plus_100ms"),
            LocalizedMessage::Simple("+100 ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("editor.all_minus_100ms"),
            LocalizedMessage::Simple("الكل -100 ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("editor.all_plus_100ms"),
            LocalizedMessage::Simple("الكل +100 ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("editor.text_placeholder"),
            LocalizedMessage::Simple("اكتب نص الترجمة هنا…".to_string()),
        );
        cat.insert(
            MessageId::new("editor.time_placeholder"),
            LocalizedMessage::Simple("hh:mm:ss,fff".to_string()),
        );

        // Issues panel
        cat.insert(
            MessageId::new("issues.title"),
            LocalizedMessage::Simple("تدقيق التوقيت والنص".to_string()),
        );
        cat.insert(MessageId::new("issues.no_findings"), LocalizedMessage::Simple("لا توجد تداخلات، أو مدد سالبة أو خارج النطاق، أو أسطر طويلة، أو أسطر إضافية، أو إشارات فارغة، أو تكرارات، أو سرعات قراءة سريعة مع القواعد الافتراضية.".to_string()));
        cat.insert(
            MessageId::new("issues.select_finding"),
            LocalizedMessage::Simple("اختر نتيجة لفتح صفها.".to_string()),
        );
        cat.insert(
            MessageId::new("issues.fix_all"),
            LocalizedMessage::Simple("إصلاح الكل".to_string()),
        );
        cat.insert(
            MessageId::new("issues.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("issues.error"),
            LocalizedMessage::Simple("خطأ".to_string()),
        );
        cat.insert(
            MessageId::new("issues.warning"),
            LocalizedMessage::Simple("تحذير".to_string()),
        );
        cat.insert(
            MessageId::new("issues.and_more"),
            LocalizedMessage::Simple("… و {count} المزيد".to_string()),
        );

        // Validation summary
        cat.insert(MessageId::new("validation.summary"), LocalizedMessage::Simple("{strategy}: {cps} حرف/ث، {line} حرف/سطر، {lines} أسطر، {min}–{max} ميللي، {gap} ميللي فاصل، تداخلات وتكرارات.".to_string()));

        // Status bar
        cat.insert(
            MessageId::new("status.ready"),
            LocalizedMessage::Simple("جاهز — افتح ملف ترجمة للبدء".to_string()),
        );
        cat.insert(
            MessageId::new("status.opened"),
            LocalizedMessage::Simple("تم فتح {path} — {count} فقرة، {format}".to_string()),
        );
        cat.insert(
            MessageId::new("status.saved"),
            LocalizedMessage::Simple("تم الحفظ".to_string()),
        );
        cat.insert(
            MessageId::new("status.saved_as"),
            LocalizedMessage::Simple("تم الحفظ في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("status.new_document"),
            LocalizedMessage::Simple("مستند جديد".to_string()),
        );
        cat.insert(
            MessageId::new("status.edited_row"),
            LocalizedMessage::Simple("تم تعديل الصف {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted_first"),
            LocalizedMessage::Simple("تم إدراج الفقرة الأولى".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted"),
            LocalizedMessage::Simple("تم إدراج فقرة".to_string()),
        );
        cat.insert(
            MessageId::new("status.inserted_end"),
            LocalizedMessage::Simple("تم إدراج فقرة في النهاية".to_string()),
        );
        cat.insert(
            MessageId::new("status.deleted"),
            LocalizedMessage::Simple("تم حذف فقرة".to_string()),
        );
        cat.insert(
            MessageId::new("status.select_row"),
            LocalizedMessage::Simple("اختر صفاً أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("status.split"),
            LocalizedMessage::Simple("تم تقسيم الفقرة".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_split"),
            LocalizedMessage::Simple("الصف لا يحتوي على ما يمكن تقسيمه".to_string()),
        );
        cat.insert(
            MessageId::new("status.merged"),
            LocalizedMessage::Simple("تم دمج الصف {number} في الصف التالي".to_string()),
        );
        cat.insert(
            MessageId::new("status.last_row_no_merge"),
            LocalizedMessage::Simple("الصف الأخير لا يوجد تحته صف للدمج".to_string()),
        );
        cat.insert(
            MessageId::new("status.sorted"),
            LocalizedMessage::Simple("تم ترتيب {count} فقرة حسب وقت البداية".to_string()),
        );
        cat.insert(
            MessageId::new("status.already_sorted"),
            LocalizedMessage::Simple("المستند مرتب بالفعل حسب وقت البداية".to_string()),
        );
        cat.insert(
            MessageId::new("status.undid"),
            LocalizedMessage::Simple("تم التراجع عن آخر تعديل".to_string()),
        );
        cat.insert(
            MessageId::new("status.redid"),
            LocalizedMessage::Simple("تم إعادة التعديل".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_undo"),
            LocalizedMessage::Simple("لا يوجد ما يمكن التراجع عنه".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_redo"),
            LocalizedMessage::Simple("لا يوجد ما يمكن إعادة تنفيذه".to_string()),
        );
        cat.insert(
            MessageId::new("status.find_enter_text"),
            LocalizedMessage::Simple("اكتب نصاً للبحث".to_string()),
        );
        cat.insert(
            MessageId::new("status.found_in_row"),
            LocalizedMessage::Simple("تم العثور عليه في الصف {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match"),
            LocalizedMessage::Simple("لا يوجد تطابق لـ {search}".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_in_row"),
            LocalizedMessage::Simple("تم الاستبدال في الصف {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match_in_row"),
            LocalizedMessage::Simple("الصف المحدد لا يحتوي على تطابق".to_string()),
        );
        cat.insert(
            MessageId::new("status.replace_enter_text"),
            LocalizedMessage::Simple("اكتب نصاً للاستبدال".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_count"),
            LocalizedMessage::Plural {
                zero: Some("لا يوجد تطابق للاستبدال".to_string()),
                one: "تم استبدال تطابق واحد".to_string(),
                two: Some("تم استبدال تطابقين".to_string()),
                few: Some("تم استبدال {count} تطابقات".to_string()),
                many: Some("تم استبدال {count} تطابقاً".to_string()),
                other: "تم استبدال {count} تطابقاً".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.time_format"),
            LocalizedMessage::Simple(
                "يجب أن يكون الوقت بالصيغة hh:mm:ss,fff أو mm:ss.fff أو بالمللي ثانية".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.timing_set"),
            LocalizedMessage::Simple("تم تعيين أوقات الصف {number}".to_string()),
        );
        cat.insert(
            MessageId::new("status.shifted_row"),
            LocalizedMessage::Simple("تم إزاحة الصف {number} بـ {delta} ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("status.shift_out_of_range"),
            LocalizedMessage::Simple("الإزاحة ستخرج عن النطاق الزمني المدعوم".to_string()),
        );
        cat.insert(
            MessageId::new("status.shifted_all"),
            LocalizedMessage::Simple("تم إزاحة كل الصفوف بـ {delta} ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_rows_to_shift"),
            LocalizedMessage::Simple("لا توجد صفوف لإزاحتها".to_string()),
        );
        cat.insert(
            MessageId::new("status.open_cancelled"),
            LocalizedMessage::Simple("تم إلغاء الفتح".to_string()),
        );
        cat.insert(
            MessageId::new("status.could_not_open"),
            LocalizedMessage::Simple("تعذر فتح {path}: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.recent_cleared"),
            LocalizedMessage::Simple("تم مسح قائمة الملفات الأخيرة".to_string()),
        );
        cat.insert(
            MessageId::new("status.recent_removed"),
            LocalizedMessage::Simple(
                "{path} لم يعد موجوداً — تمت إزالته من القائمة الأخيرة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.draft_available"),
            LocalizedMessage::Plural {
                zero: Some("لا توجد مسودات مستردة".to_string()),
                one: "مسودة مستردة متاحة (1). ملف → استعادة المسودة يفتحها.".to_string(),
                two: Some("مسودة مستردة متاحة (2). ملف → استعادة المسودة يفتحها.".to_string()),
                few: Some(
                    "مسودة مستردة متاحة ({count}). ملف → استعادة المسودة يفتحها.".to_string(),
                ),
                many: Some(
                    "مسودة مستردة متاحة ({count}). ملف → استعادة المسودة يفتحها.".to_string(),
                ),
                other: "مسودة مستردة متاحة ({count}). ملف → استعادة المسودة يفتحها.".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.draft_restored"),
            LocalizedMessage::Simple(
                "تم استعادة المسودة المستردة لـ {name} — احفظها للاحتفاظ بالتغييرات".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("status.no_draft"),
            LocalizedMessage::Simple("لا توجد مسودة مستردة للاستعادة".to_string()),
        );
        cat.insert(
            MessageId::new("status.draft_read_error"),
            LocalizedMessage::Simple("تعذر قراءة المسودة المستردة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.draft_restore_error"),
            LocalizedMessage::Simple("تعذر استعادة المسودة المستردة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.drafts_discarded"),
            LocalizedMessage::Plural {
                zero: Some("لا توجد ملفات استرداد للمسح".to_string()),
                one: "تم مسح ملف استرداد واحد".to_string(),
                two: Some("تم مسح ملفين للاسترداد".to_string()),
                few: Some("تم مسح {count} ملفات استرداد".to_string()),
                many: Some("تم مسح {count} ملف استرداد".to_string()),
                other: "تم مسح {count} ملف استرداد".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.draft_discard_error"),
            LocalizedMessage::Simple("تعذر مسح مسودات الاسترداد: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_draft"),
            LocalizedMessage::Simple("تم حفظ المسودة تلقائياً".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_failed"),
            LocalizedMessage::Simple("فشل حفظ المسودة".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_error"),
            LocalizedMessage::Simple("تعذر الحفظ التلقائي لمسودة الاسترداد: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("status.issues_repaired"),
            LocalizedMessage::Plural {
                zero: Some("لا توجد نتائج لإصلاحها".to_string()),
                one: "تم إصلاح نتيجة واحدة".to_string(),
                two: Some("تم إصلاح نتيجتين".to_string()),
                few: Some("تم إصلاح {count} نتائج".to_string()),
                many: Some("تم إصلاح {count} نتيجة".to_string()),
                other: "تم إصلاح {count} نتيجة".to_string(),
            },
        );
        cat.insert(
            MessageId::new("status.issues_unrepaired"),
            LocalizedMessage::Simple("{unresolved} لم يمكن إصلاحها تلقائياً".to_string()),
        );
        cat.insert(
            MessageId::new("status.issues_nothing_repairable"),
            LocalizedMessage::Simple("{count} نتيجة بقيت: لا يمكن إصلاح أي منها".to_string()),
        );

        // Media panel
        cat.insert(
            MessageId::new("media.title"),
            LocalizedMessage::Simple("معاينة الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("media.open"),
            LocalizedMessage::Simple("فتح…".to_string()),
        );
        cat.insert(
            MessageId::new("media.burn"),
            LocalizedMessage::Simple("حرق…".to_string()),
        );
        cat.insert(
            MessageId::new("media.hide"),
            LocalizedMessage::Simple("إخفاء".to_string()),
        );
        cat.insert(
            MessageId::new("media.analysing"),
            LocalizedMessage::Simple("جاري تحليل الوسائط…".to_string()),
        );
        cat.insert(
            MessageId::new("media.analysing_path"),
            LocalizedMessage::Simple("جاري تحليل {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("media.error"),
            LocalizedMessage::Simple("تعذر فتح الوسائط: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.choose_another"),
            LocalizedMessage::Simple("اختر ملفاً آخر…".to_string()),
        );
        cat.insert(MessageId::new("media.no_media"), LocalizedMessage::Simple("لم يتم تحميل وسائط. افتح ملف فيديو أو صوت لرؤية إطار ثابت عند الإشارة المحددة وموجته.".to_string()));
        cat.insert(
            MessageId::new("media.open_media"),
            LocalizedMessage::Simple("فتح وسائط…".to_string()),
        );
        cat.insert(
            MessageId::new("media.audio_only"),
            LocalizedMessage::Simple("صوت فقط — لا يوجد دفق فيديو للمعاينة".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_frame"),
            LocalizedMessage::Simple("لا يوجد إطار ثابت بعد".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_error"),
            LocalizedMessage::Simple("فشلت المعاينة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.waveform"),
            LocalizedMessage::Simple("الموجة والإشارات".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_waveform"),
            LocalizedMessage::Simple("لم يتم فك ترميز موجة".to_string()),
        );
        cat.insert(
            MessageId::new("media.tracks"),
            LocalizedMessage::Simple("المسارات".to_string()),
        );
        cat.insert(
            MessageId::new("media.tracks_error"),
            LocalizedMessage::Simple("المسارات: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.keyframes"),
            LocalizedMessage::Simple("{count} إطار(ات) مفتاحية — البحث يهبط عليها".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_title"),
            LocalizedMessage::Simple("اكتشاف الإشارات من الإطارات المفتاحية".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_propose"),
            LocalizedMessage::Simple("اقترح بدايات الإشارات".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_count"),
            LocalizedMessage::Simple("{count} بداية مقترحة — القبول خطوة تراجع واحدة".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_accept"),
            LocalizedMessage::Simple("قبول الكل".to_string()),
        );
        cat.insert(
            MessageId::new("media.sweep_dismiss"),
            LocalizedMessage::Simple("تجاهل".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.needs_media"),
            LocalizedMessage::Simple("افتح ملف وسائط أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.no_keyframes"),
            LocalizedMessage::Simple("لا توجد إطارات مفتاحية مدرجة لهذه الوسائط بعد".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.no_proposals"),
            LocalizedMessage::Simple("لم يقترح مسح الإطارات المفتاحية شيئاً".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.failed"),
            LocalizedMessage::Simple("مسح الإطارات المفتاحية: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.proposed"),
            LocalizedMessage::Simple(
                "تم اقتراح {count} بداية إشارة من الإطارات المفتاحية".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sweep.dismissed"),
            LocalizedMessage::Simple("تم تجاهل الاقتراحات".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.nothing_to_accept"),
            LocalizedMessage::Simple("لا يوجد اقتراح للقبول".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.stale"),
            LocalizedMessage::Simple("تغيرت الوسائط؛ امسح مرة أخرى قبل القبول".to_string()),
        );
        cat.insert(
            MessageId::new("sweep.accepted"),
            LocalizedMessage::Simple("تم إدراج {count} إشارة كخطوة تراجع واحدة".to_string()),
        );
        cat.insert(
            MessageId::new("media.extract"),
            LocalizedMessage::Simple("استخراج".to_string()),
        );
        cat.insert(
            MessageId::new("media.extract_status"),
            LocalizedMessage::Simple("تم الاستخراج إلى {path}".to_string()),
        );
        cat.insert(
            MessageId::new("media.extraction_failed"),
            LocalizedMessage::Simple("فشل الاستخراج: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("media.note"),
            LocalizedMessage::Simple("ملاحظة: {note}".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.title"),
            LocalizedMessage::Simple("المزامنة من الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.detect"),
            LocalizedMessage::Simple("اكتشاف إزاحة المزامنة".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.analysing"),
            LocalizedMessage::Simple("جاري مقارنة أوقات الإشارات مع الكلام المكتشف…".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.cancel"),
            LocalizedMessage::Simple("إلغاء".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.error"),
            LocalizedMessage::Simple("تحليل المزامنة: {error}".to_string()),
        );
        cat.insert(MessageId::new("media.sync.suggestion"), LocalizedMessage::Simple("إزاحة مقترحة {offset} — {coverage}% من وقت الإشارة على الكلام (الأساس {baseline}%، الهامش {margin}%)".to_string()));
        cat.insert(
            MessageId::new("media.sync.shift_all"),
            LocalizedMessage::Simple("إزاحة كل الإشارات".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.changed_reanalyse"),
            LocalizedMessage::Simple("أوقات الإشارات تغيرت؛ حلل مرة أخرى قبل الإزاحة.".to_string()),
        );
        cat.insert(MessageId::new("media.sync.description"), LocalizedMessage::Simple("يجد إزاحة ثابتة واحدة تضع أكبر وقت إشارة على الكلام. إنها إزاحة شاملة، ليست محاذاة لكل كلمة.".to_string()));
        cat.insert(
            MessageId::new("media.sync.already_aligned"),
            LocalizedMessage::Simple("الإشارات متزامنة بالفعل مع الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync.shift_out_of_range"),
            LocalizedMessage::Simple(
                "تحليل المزامنة: الإزاحة ستحرك إشارة خارج النطاق الزمني المدعوم".to_string(),
            ),
        );
        cat.insert(MessageId::new("media.sync.result_details"), LocalizedMessage::Simple("خطوة تراجع واحدة. تم مقارنة {cues} إشارة، تم تجاهل {ignored}.{ignored_note}{truncated_note}".to_string()));
        // Each note is appended verbatim after "ignored." in
        // `media.sync.result_details`, so each carries its own leading space.
        cat.insert(
            MessageId::new("media.sync.ignored_note"),
            LocalizedMessage::Simple(
                " الإشارات المتجاهلة غير صالحة أو خارج الصوت أو تجاوزت حد 5,000 إشارة.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("media.sync.truncated_note"),
            LocalizedMessage::Simple(" تم فك ترميز الصوت حتى حد 12 ساعة فقط.".to_string()),
        );
        cat.insert(
            MessageId::new("media.frame_here"),
            LocalizedMessage::Simple("إطار هنا".to_string()),
        );
        cat.insert(
            MessageId::new("media.play"),
            LocalizedMessage::Simple("تشغيل".to_string()),
        );
        cat.insert(
            MessageId::new("media.pause"),
            LocalizedMessage::Simple("إيقاف مؤقت".to_string()),
        );
        cat.insert(
            MessageId::new("media.stop"),
            LocalizedMessage::Simple("إيقاف".to_string()),
        );
        cat.insert(
            MessageId::new("media.frame_at_cue"),
            LocalizedMessage::Simple("إطار عند الإشارة المحددة".to_string()),
        );
        cat.insert(
            MessageId::new("media.seek_to_cue"),
            LocalizedMessage::Simple("البحث إلى الإشارة المحددة".to_string()),
        );

        // Burn panel
        cat.insert(
            MessageId::new("burn.exporting"),
            LocalizedMessage::Simple("جاري حرق الترجمة في فيديو جديد…".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exporting_path"),
            LocalizedMessage::Simple("جاري حرق الترجمة في {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exported"),
            LocalizedMessage::Simple("تم حرق {count} إشارة في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.failed"),
            LocalizedMessage::Simple("فشل الحرق: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.cancelled"),
            LocalizedMessage::Simple("تم إلغاء الحرق".to_string()),
        );
        cat.insert(
            MessageId::new("burn.needs_video"),
            LocalizedMessage::Simple("افتح فيديو في لوحة الوسائط قبل حرق الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("burn.needs_video_stream"),
            LocalizedMessage::Simple("الوسائط المحملة لا تحتوي على دفق فيديو للحرق".to_string()),
        );
        cat.insert(
            MessageId::new("burn.needs_cues"),
            LocalizedMessage::Simple("المستند لا يحتوي على إشارات للحرق".to_string()),
        );

        // OCR panel
        cat.insert(
            MessageId::new("ocr.title"),
            LocalizedMessage::Simple("OCR — Tesseract".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_image"),
            LocalizedMessage::Simple("لم يتم اختيار صورة".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.image_loaded"),
            LocalizedMessage::Simple("صورة OCR: {path}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.open_image"),
            LocalizedMessage::Simple("فتح صورة…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.language"),
            LocalizedMessage::Simple("اللغة".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.language_placeholder"),
            LocalizedMessage::Simple("eng أو ara".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.recognise"),
            LocalizedMessage::Simple("التعرف".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.running"),
            LocalizedMessage::Simple("جاري تشغيل Tesseract…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.recognising_path"),
            LocalizedMessage::Simple("جاري التعرف على {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.error"),
            LocalizedMessage::Simple("فشل OCR: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.summary"),
            LocalizedMessage::Simple("{summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_text"),
            LocalizedMessage::Simple("لم يتم التعرف على نص في هذه الصورة.".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.result"),
            LocalizedMessage::Simple("OCR: {name} — {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.result_no_text"),
            LocalizedMessage::Simple(
                "OCR: {name} — {summary}; لم يتم التعرف على نص في هذه الصورة.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.recognised_text"),
            LocalizedMessage::Simple("النص المتعرف عليه".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.start"),
            LocalizedMessage::Simple("البداية".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.start_placeholder"),
            LocalizedMessage::Simple("00:00:00,000".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.cue_ms"),
            LocalizedMessage::Simple("ميللي الإشارة".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.cue_ms_placeholder"),
            LocalizedMessage::Simple("2500".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.insert_cues"),
            LocalizedMessage::Simple("إدراج إشارات".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.replace_selected"),
            LocalizedMessage::Simple("استبدال المحدد".to_string()),
        );
        cat.insert(MessageId::new("ocr.description"), LocalizedMessage::Simple("إشارة واحدة لكل سطر متعرف عليه؛ بحد أقصى {max_cues} سطر و {max_chars} حرف لكل سطر. لا يتم كتابة أي شيء للمستند حتى تضغط إدراج أو استبدال.".to_string()));
        cat.insert(
            MessageId::new("ocr.panel_hint"),
            LocalizedMessage::Simple(
                "افتح صورة عليها ترجمات محروقة، ثم اضبط لغة Tesseract وشغّل التعرف. تبقى الصورة والنص على هذا الجهاز."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.needs_image"),
            LocalizedMessage::Simple("اختر صورة أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.needs_language"),
            LocalizedMessage::Simple("أدخل رمز لغة Tesseract مثل eng أو ara".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.invalid_start"),
            LocalizedMessage::Simple("يجب أن يكون بداية OCR وقتاً مثل 00:00:05,000".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.invalid_duration"),
            LocalizedMessage::Simple(
                "مدة إشارة OCR يجب أن تكون عدداً موجباً من المللي ثانية".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.no_text_to_insert"),
            LocalizedMessage::Simple("نتيجة OCR لا تحتوي على نص للإدراج".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.inserted_some"),
            LocalizedMessage::Simple(
                "تم إدراج أول {inserted} من {total} سطر OCR عند {time}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.inserted_all"),
            LocalizedMessage::Simple("تم إدراج {count} إشارة OCR عند {time}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.select_row"),
            LocalizedMessage::Simple("اختر صفاً قبل استبدال نصه".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.run_first"),
            LocalizedMessage::Simple("شغل OCR قبل استبدال النص".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.run_first_insert"),
            LocalizedMessage::Simple("شغل OCR قبل إدراج إشارات".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.no_text_to_use"),
            LocalizedMessage::Simple("نتيجة OCR لا تحتوي على نص للاستخدام".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.replaced"),
            LocalizedMessage::Simple("تم استبدال الصف {number} بـ {lines} سطر OCR".to_string()),
        );

        // Video OCR
        cat.insert(
            MessageId::new("ocr.video.title"),
            LocalizedMessage::Simple("الفيديو المحمل".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.sampling"),
            LocalizedMessage::Simple("جاري أخذ عينة إطار لكل إشارة…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.reading_path"),
            LocalizedMessage::Simple("جاري قراءة الترجمات من {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.error"),
            LocalizedMessage::Simple("فشل OCR الفيديو: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.result"),
            LocalizedMessage::Simple("{summary}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.read_cues"),
            LocalizedMessage::Simple("قراءة الإشارات من الفيديو".to_string()),
        );
        cat.insert(MessageId::new("ocr.video.description"), LocalizedMessage::Simple("يأخذ عينات من الفيديو المحمل في منتصف كل إشارة ويستبدل نص تلك الإشارة، بحد أقصى {max_cues} إشارة و {max_chars} حرف لكل إشارة. خطوة تراجع واحدة؛ القراءة الفارغة تمسح نص تلك الإشارة.".to_string()));
        cat.insert(
            MessageId::new("ocr.video.panel_hint"),
            LocalizedMessage::Simple(
                "افتح فيديو في لوحة الوسائط لقراءة ترجماته المحروقة في أوقات إشارات المستند."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_video"),
            LocalizedMessage::Simple("افتح فيديو في لوحة الوسائط قبل قراءة ترجماته".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_video_stream"),
            LocalizedMessage::Simple(
                "الوسائط المحملة لا تحتوي على دفق فيديو لقراءة الترجمات منه".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.needs_cues"),
            LocalizedMessage::Simple(
                "المستند لا يحتوي على إشارات مؤقتة لأخذ عينات من الفيديو".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.already_running"),
            LocalizedMessage::Simple("تمريرة OCR فيديو قيد التشغيل بالفعل".to_string()),
        );

        // AI panel
        cat.insert(
            MessageId::new("ai.title"),
            LocalizedMessage::Simple("الترجمة بالذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("ai.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider"),
            LocalizedMessage::Simple("المزود".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider_cloud"),
            LocalizedMessage::Simple("نقطة نهاية سحابية (متوافقة مع OpenAI)".to_string()),
        );
        cat.insert(
            MessageId::new("ai.provider_local"),
            LocalizedMessage::Simple("llama-completion محلي".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_binary"),
            LocalizedMessage::Simple("llama-completion".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_binary_placeholder"),
            LocalizedMessage::Simple("llama-completion أو /path/to/llama-completion".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_model"),
            LocalizedMessage::Simple("نموذج GGUF".to_string()),
        );
        cat.insert(
            MessageId::new("ai.llama_model_placeholder"),
            LocalizedMessage::Simple("/path/to/model.gguf".to_string()),
        );
        cat.insert(
            MessageId::new("ai.local_description"),
            LocalizedMessage::Simple(
                "الترجمة المحلية تشغّل llama-completion المثبت على هذا الجهاز مع نموذج GGUF محلي؛ لا يغادر أي نص الإشارة الجهاز. اترك المسارين فارغين لاستخدام SUBTITLE_RUST_LLAMA_COMPLETION وPATH وSUBTITLE_RUST_LLAMA_MODEL. كل إشارة محدودة بـ 4096 بايت."
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.local_cue_too_long"),
            LocalizedMessage::Simple(
                "الإشارة {cue} بحجم {bytes} بايت؛ حد الترجمة المحلية 4096 بايت".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.local_unavailable"),
            LocalizedMessage::Simple("المترجم المحلي غير متاح: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.local_failed"),
            LocalizedMessage::Simple("فشلت الترجمة المحلية: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint"),
            LocalizedMessage::Simple("نقطة النهاية".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint_placeholder"),
            LocalizedMessage::Simple("http://127.0.0.1:8080/v1".to_string()),
        );
        cat.insert(
            MessageId::new("ai.model"),
            LocalizedMessage::Simple("النموذج".to_string()),
        );
        cat.insert(
            MessageId::new("ai.model_placeholder"),
            LocalizedMessage::Simple("gpt-4o-mini".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token_variable"),
            LocalizedMessage::Simple("متغير الرمز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.languages"),
            LocalizedMessage::Simple("اللغات".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_placeholder"),
            LocalizedMessage::Simple("auto".to_string()),
        );
        cat.insert(
            MessageId::new("ai.target_placeholder"),
            LocalizedMessage::Simple("ar".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cloud_consent"),
            LocalizedMessage::Simple(
                "نقطة النهاية هذه بعيدة؛ أسمح بنص الإشارة بمغادرة هذا الجهاز".to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.disclosure"), LocalizedMessage::Simple("قرأت إفصاح مزود الخدمة عن معالجة البيانات: قد يرسل نص الإشارة وبياناته الوصفية خارج هذا الجهاز".to_string()));
        cat.insert(
            MessageId::new("ai.offline_mode"),
            LocalizedMessage::Simple("البقاء دون اتصال: لا يغادر نص الإشارة هذا الجهاز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.credential_source"),
            LocalizedMessage::Simple("مصدر بيانات الاعتماد".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token"),
            LocalizedMessage::Simple("الرمز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.token_placeholder"),
            LocalizedMessage::Simple("الصق الرمز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_token"),
            LocalizedMessage::Simple("حفظ الرمز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.remove_token"),
            LocalizedMessage::Simple("إزالة الرمز".to_string()),
        );
        cat.insert(
            MessageId::new("ai.env_description"),
            LocalizedMessage::Simple(
                "يتم قراءة الرمز من متغير البيئة {env} عند إجراء المكالمة.".to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.keyring_description"), LocalizedMessage::Simple("يتم قراءة الرمز من مخزن بيانات اعتماد نظام التشغيل لهذا الجهاز تحت حساب \"{env}\".".to_string()));
        cat.insert(
            MessageId::new("ai.translate_document"),
            LocalizedMessage::Simple("ترجمة المستند".to_string()),
        );
        cat.insert(
            MessageId::new("ai.translate_selected"),
            LocalizedMessage::Simple("ترجمة المحدد".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cancel"),
            LocalizedMessage::Simple("إلغاء".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_settings"),
            LocalizedMessage::Simple("حفظ إعدادات الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("ai.selection"),
            LocalizedMessage::Simple("التحديد: {selection}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.no_selection"),
            LocalizedMessage::Simple("لم يتم تحديد إشارة".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cue_selection"),
            LocalizedMessage::Simple("إشارة {number}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.running"),
            LocalizedMessage::Simple("عملية ترجمة قيد التقدم…".to_string()),
        );
        cat.insert(
            MessageId::new("ai.already_running"),
            LocalizedMessage::Simple("عملية ترجمة قيد التقدم بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("ai.credential_status"),
            LocalizedMessage::Simple("{status}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.last_run_changed"),
            LocalizedMessage::Plural {
                zero: Some("آخر عملية لم تغير أي إشارة.".to_string()),
                one: "آخر عملية غيّرت إشارة واحدة.".to_string(),
                two: Some("آخر عملية غيّرت إشارتين.".to_string()),
                few: Some("آخر عملية غيّرت {count} إشارات.".to_string()),
                many: Some("آخر عملية غيّرت {count} إشارة.".to_string()),
                other: "آخر عملية غيّرت {count} إشارة.".to_string(),
            },
        );
        cat.insert(MessageId::new("ai.description"), LocalizedMessage::Simple("نقطة نهاية محلية مثل 127.0.0.1 تعمل تحت \"محلي فقط\" ولا ترسل شيئاً خارج هذا الجهاز. نقطة نهاية بعيدة تحتاج للمربع أعلاه. متغير الرمز هو اسم، وليس رمزاً أبداً: تتم قراءة قيمته عند إجراء مكالمة ولا يتم تخزينها. اتركه فارغاً لخادم محلي لا يحتاج لرمز. عملية واحدة تترجم 200 إشارة غير فارغة كحد أقصى، وعملية فاشلة لا تطبق شيئاً.".to_string()));
        cat.insert(
            MessageId::new("ai.needs_selection"),
            LocalizedMessage::Simple("اختر إشارة قبل ترجمتها".to_string()),
        );
        cat.insert(
            MessageId::new("ai.needs_endpoint"),
            LocalizedMessage::Simple(
                "أدخل نقطة نهاية متوافقة مع OpenAI مثل http://127.0.0.1:8080/v1".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.no_cues"),
            LocalizedMessage::Simple("المستند لا يحتوي على إشارات للترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("ai.too_many_cues"),
            LocalizedMessage::Simple(
                "هذه العملية ستترجم {count} إشارة؛ اختر إشارة أو استخدم 200 كحد أقصى".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.cue_too_long"),
            LocalizedMessage::Simple("الإشارة {cue} أطول من 20000 حرف".to_string()),
        );
        cat.insert(
            MessageId::new("ai.consent_required"),
            LocalizedMessage::Simple(
                "نقطة نهاية بعيدة تحتاج لمربع الموافقة في لوحة الذكاء الاصطناعي".to_string(),
            ),
        );
        cat.insert(MessageId::new("ai.disclosure_required"), LocalizedMessage::Simple("أقر إفصاح مزود الخدمة عن معالجة البيانات في لوحة الذكاء الاصطناعي قبل مغادرة نص الإشارة للجهاز".to_string()));
        cat.insert(
            MessageId::new("ai.provider_refused"),
            LocalizedMessage::Simple("لا يمكن استخدام المزود: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cancelled"),
            LocalizedMessage::Simple(
                "تم إلغاء الترجمة؛ سيتم تجاهل النتيجة قيد التنفيذ".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.saved"),
            LocalizedMessage::Simple("تم حفظ إعدادات الذكاء الاصطناعي في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.save_error"),
            LocalizedMessage::Simple("تعذر حفظ إعدادات الذكاء الاصطناعي: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.config_dir_unknown"),
            LocalizedMessage::Simple(
                "مجلد الإعدادات غير معروف، لذا لا يمكن حفظ إعدادات الذكاء الاصطناعي".to_string(),
            ),
        );

        // Preferences panel
        cat.insert(
            MessageId::new("prefs.title"),
            LocalizedMessage::Simple("التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.theme"),
            LocalizedMessage::Simple("المظهر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.use_light"),
            LocalizedMessage::Simple("استخدام المظهر الفاتح".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.use_dark"),
            LocalizedMessage::Simple("استخدام المظهر الداكن".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_seconds"),
            LocalizedMessage::Simple("ثواني الحفظ التلقائي".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_placeholder"),
            LocalizedMessage::Simple("60".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.timing_text_checks"),
            LocalizedMessage::Simple("تدقيق التوقيت والنص".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.counting"),
            LocalizedMessage::Simple("العد".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.cps"),
            LocalizedMessage::Simple("حرف/ث".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.cps_placeholder"),
            LocalizedMessage::Simple("25".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.line"),
            LocalizedMessage::Simple("السطر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.line_placeholder"),
            LocalizedMessage::Simple("43".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.lines"),
            LocalizedMessage::Simple("الأسطر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.lines_placeholder"),
            LocalizedMessage::Simple("2".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.min_ms"),
            LocalizedMessage::Simple("أدنى ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.min_ms_placeholder"),
            LocalizedMessage::Simple("1000".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_ms"),
            LocalizedMessage::Simple("أقصى ميللي".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_ms_placeholder"),
            LocalizedMessage::Simple("8000".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.gap"),
            LocalizedMessage::Simple("الفاصل".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.gap_placeholder"),
            LocalizedMessage::Simple("0".to_string()),
        );
        cat.insert(MessageId::new("prefs.validation_note"), LocalizedMessage::Simple("استراتيجية العد تنطبق على طول السطر وسرعة القراءة. الحرف الصيني/الياباني/الكوري يزن واحد وباقي الأحرف نصف. كل حقل يتم التحقق منه قبل الكتابة.".to_string()));
        cat.insert(
            MessageId::new("prefs.shortcuts"),
            LocalizedMessage::Simple("اختصارات".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.save"),
            LocalizedMessage::Simple("حفظ التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.reset"),
            LocalizedMessage::Simple("استعادة الافتراضيات".to_string()),
        );
        cat.insert(MessageId::new("prefs.shortcut_note"), LocalizedMessage::Simple("كل ربط هو Cmd/Ctrl، Shift و Alt بأي ترتيب بالإضافة لحرف أو رقم، مثال Cmd+Shift+S. Cmd+Y يبقى اختصاراً بديلاً للإعادة. لا شيء يُكتب حتى تضغط حفظ التفضيلات.".to_string()));
        cat.insert(
            MessageId::new("prefs.shortcut_placeholder"),
            LocalizedMessage::Simple("Cmd+S".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.saved"),
            LocalizedMessage::Simple("تم حفظ التفضيلات في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.defaults_restored"),
            LocalizedMessage::Simple("تم استعادة التفضيلات لقيمها الافتراضية".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.defaults_session_only"),
            LocalizedMessage::Simple(
                "تم استعادة التفضيلات لهذه الجلسة فقط؛ مجلد الإعدادات غير معروف".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.save_error"),
            LocalizedMessage::Simple("تعذر حفظ التفضيلات: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.autosave_range"),
            LocalizedMessage::Simple(
                "فاصل الحفظ التلقائي يجب أن يكون بين 10 و 3600 ثانية".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.autosave_whole_number"),
            LocalizedMessage::Simple(
                "فاصل الحفظ التلقائي يجب أن يكون عدداً صحيحاً من الثواني".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.validation_error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_format"),
            LocalizedMessage::Simple("أدخل اختصاراً مثل Cmd+Shift+S".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_no_key"),
            LocalizedMessage::Simple("الاختصار لا يحتوي على مفتاح".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_one_key"),
            LocalizedMessage::Simple(
                "\"{token}\" يجب أن يكون حرفاً أو رقماً واحداً، وليس اسماً لمفتاح".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_mod"),
            LocalizedMessage::Simple("معدّل الأمر مكرر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_shift"),
            LocalizedMessage::Simple("Shift مكرر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_duplicate_alt"),
            LocalizedMessage::Simple("Alt مكرر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_invalid_mod"),
            LocalizedMessage::Simple("\"{token}\" ليس معدّلاً".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_needs_mod"),
            LocalizedMessage::Simple("تضمن Cmd أو Alt حتى لا يُشغّل حرف عادي إجراء".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.duplicate_shortcut"),
            LocalizedMessage::Simple("{label1} و {label2} يستخدمان {shortcut}".to_string()),
        );

        // Batch converter
        cat.insert(
            MessageId::new("batch.title"),
            LocalizedMessage::Simple("محوّل الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("batch.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("batch.inputs"),
            LocalizedMessage::Simple("ملفات الإدخال".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_inputs"),
            LocalizedMessage::Simple("لم تُضف أي ملفات بعد".to_string()),
        );
        cat.insert(
            MessageId::new("batch.remove"),
            LocalizedMessage::Simple("إزالة".to_string()),
        );
        cat.insert(
            MessageId::new("batch.add_files"),
            LocalizedMessage::Simple("إضافة ملفات…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.clear_inputs"),
            LocalizedMessage::Simple("مسح القائمة".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_dir"),
            LocalizedMessage::Simple("مجلد الإخراج".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_placeholder"),
            LocalizedMessage::Simple("اختر مجلداً".to_string()),
        );
        cat.insert(
            MessageId::new("batch.choose_dir"),
            LocalizedMessage::Simple("اختيار…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target"),
            LocalizedMessage::Simple("صيغة الهدف".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target_placeholder"),
            LocalizedMessage::Simple("مثل srt أو vtt".to_string()),
        );
        cat.insert(
            MessageId::new("batch.target_note"),
            LocalizedMessage::Simple("اترك الصيغة فارغة لإبقاء صيغة كل ملف.".to_string()),
        );
        cat.insert(
            MessageId::new("batch.overwrite"),
            LocalizedMessage::Simple("الكتابة فوق الملفات الموجودة".to_string()),
        );
        cat.insert(
            MessageId::new("batch.run"),
            LocalizedMessage::Simple("تحويل".to_string()),
        );
        cat.insert(
            MessageId::new("batch.busy"),
            LocalizedMessage::Simple("جارٍ التحويل…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.report_title"),
            LocalizedMessage::Simple("آخر تشغيل".to_string()),
        );
        cat.insert(
            MessageId::new("batch.report_summary"),
            LocalizedMessage::Simple(
                "تم التحويل: {converted} · تم التخطي: {skipped} · فشل: {failed}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.running"),
            LocalizedMessage::Simple("جارٍ تحويل {count} ملفاً…".to_string()),
        );
        cat.insert(
            MessageId::new("batch.cancelled"),
            LocalizedMessage::Simple("أُلغي اختيار الملفات".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_inputs_error"),
            LocalizedMessage::Simple("أضف ملف إدخال واحداً على الأقل".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_output"),
            LocalizedMessage::Simple("اختر مجلد الإخراج أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_converted"),
            LocalizedMessage::Simple("{input} → {output} ({cues} مقطعاً)".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_skipped_exists"),
            LocalizedMessage::Simple("{input}: تم التخطي، {output} موجود مسبقاً".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_skipped_same_file"),
            LocalizedMessage::Simple(
                "{input}: تم التخطي، ملف الإخراج هو ملف الإدخال نفسه".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_read"),
            LocalizedMessage::Simple("{input}: تعذّرت قراءته: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_not_detected"),
            LocalizedMessage::Simple("{input}: لا توجد صيغة مسجّلة تتعرّف عليه".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_load"),
            LocalizedMessage::Simple("{input}: تعذّر على {format} تحميله: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_save"),
            LocalizedMessage::Simple("{input}: تعذّر على {format} كتابته: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.outcome_failed_write"),
            LocalizedMessage::Simple("{input}: تعذّرت كتابته: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.not_a_file"),
            LocalizedMessage::Simple("{path} ليس ملفاً".to_string()),
        );
        cat.insert(
            MessageId::new("batch.no_extension"),
            LocalizedMessage::Simple(
                "{path} بلا امتداد يمكن إبقاؤه؛ اختر صيغة هدف بدلاً من ذلك".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("batch.unknown_format"),
            LocalizedMessage::Simple("\"{format}\" صيغة غير معروفة".to_string()),
        );
        cat.insert(
            MessageId::new("batch.output_not_directory"),
            LocalizedMessage::Simple("{path} ليس مجلداً".to_string()),
        );
        cat.insert(
            MessageId::new("batch.collision"),
            LocalizedMessage::Simple("{output} سيُكتب مرتين، من {first} ومن {second}".to_string()),
        );
        cat.insert(
            MessageId::new("batch.task_error"),
            LocalizedMessage::Simple("{error}".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.batch_inputs"),
            LocalizedMessage::Simple("إضافة ملفات ترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.batch_output"),
            LocalizedMessage::Simple("مجلد إخراج الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_batch"),
            LocalizedMessage::Simple("تعذّر تشغيل مهمة الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("view.batch"),
            LocalizedMessage::Simple("محوّل الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_batch"),
            LocalizedMessage::Simple("إخفاء محوّل الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.batch"),
            LocalizedMessage::Simple("الدفعات".to_string()),
        );

        // Credential status messages
        cat.insert(
            MessageId::new("credential.stored"),
            LocalizedMessage::Simple(
                "تم تخزين الرمز في مخزن بيانات اعتماد نظام التشغيل تحت هذا الحساب.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.removed"),
            LocalizedMessage::Simple(
                "تمت إزالة الرمز المخزن من مخزن بيانات اعتماد نظام التشغيل.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.missing_reference"),
            LocalizedMessage::Simple(
                "سمّ مرجع بيانات الاعتماد قبل تخزين رمز في مخزن نظام التشغيل.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("credential.missing_token"),
            LocalizedMessage::Simple("اكتب الرمز قبل تخزينه.".to_string()),
        );
        cat.insert(
            MessageId::new("credential.unavailable"),
            LocalizedMessage::Simple(
                "مخزن بيانات اعتماد نظام التشغيل غير متاح على هذا الجهاز، لذا لم يتم تخزين الرمز."
                    .to_string(),
            ),
        );

        // Error messages
        cat.insert(
            MessageId::new("error.save_failed"),
            LocalizedMessage::Simple("تعذر كتابة الملف: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.load_failed"),
            LocalizedMessage::Simple("تعذر قراءة الملف: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.format_not_detected"),
            LocalizedMessage::Simple("لا يوجد تنسيق مسجل يتعرف على هذا الملف".to_string()),
        );
        cat.insert(
            MessageId::new("error.load_format_failed"),
            LocalizedMessage::Simple("{format} تعذر تحميل الملف: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("error.save_format_failed"),
            LocalizedMessage::Simple("{format} تعذر كتابة الملف: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("error.recovery_unavailable"),
            LocalizedMessage::Simple("الاسترداد غير متاح: مجلد الإعدادات غير معروف".to_string()),
        );
        cat.insert(
            MessageId::new("error.preferences_unknown_dir"),
            LocalizedMessage::Simple(
                "مجلد الإعدادات غير معروف، لذا لا يمكن حفظ التفضيلات".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.disclosure_unknown_dir"),
            LocalizedMessage::Simple("مجلد الإعدادات غير معروف، لذا لا يمكن حفظ الإقرار".to_string()),
        );
        cat.insert(
            MessageId::new("error.drop_folder"),
            LocalizedMessage::Simple("أفلِت ملف ترجمة أو صورة أو وسائط، ليس مجلداً".to_string()),
        );
        cat.insert(
            MessageId::new("error.ocr_image_cancelled"),
            LocalizedMessage::Simple("تم إلغاء فتح صورة OCR".to_string()),
        );
        cat.insert(
            MessageId::new("error.media_cancelled"),
            LocalizedMessage::Simple("تم إلغاء فتح الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("error.burn_cancelled"),
            LocalizedMessage::Simple("تم إلغاء الحرق".to_string()),
        );

        // Status bar
        cat.insert(
            MessageId::new("statusbar.unsaved"),
            LocalizedMessage::Simple("تغييرات غير محفوظة".to_string()),
        );
        cat.insert(
            MessageId::new("statusbar.saved"),
            LocalizedMessage::Simple("محفوظ".to_string()),
        );
        cat.insert(
            MessageId::new("statusbar.recovery_files"),
            LocalizedMessage::Plural {
                zero: Some("0 ملف(ات) استرداد".to_string()),
                one: "ملف استرداد واحد".to_string(),
                two: Some("ملفا استرداد".to_string()),
                few: Some("{count} ملفات استرداد".to_string()),
                many: Some("{count} ملف استرداد".to_string()),
                other: "{count} ملف استرداد".to_string(),
            },
        );
        cat.insert(
            MessageId::new("statusbar.autosave_status"),
            LocalizedMessage::Simple("{status}".to_string()),
        );

        // Issue summary
        cat.insert(
            MessageId::new("issues.no_issues"),
            LocalizedMessage::Simple("لا مشاكل".to_string()),
        );
        cat.insert(
            MessageId::new("issues.warnings"),
            LocalizedMessage::Plural {
                zero: Some("0 تحذيرات".to_string()),
                one: "تحذير واحد".to_string(),
                two: Some("تحذيران".to_string()),
                few: Some("{count} تحذيرات".to_string()),
                many: Some("{count} تحذيراً".to_string()),
                other: "{count} تحذيراً".to_string(),
            },
        );
        cat.insert(
            MessageId::new("issues.errors"),
            LocalizedMessage::Plural {
                zero: Some("0 أخطاء".to_string()),
                one: "خطأ واحد".to_string(),
                two: Some("خطآن".to_string()),
                few: Some("{count} أخطاء".to_string()),
                many: Some("{count} خطأ".to_string()),
                other: "{count} خطأ".to_string(),
            },
        );
        cat.insert(
            MessageId::new("issues.errors_warnings"),
            LocalizedMessage::Simple("{errors}, {warnings}".to_string()),
        );

        // Time formatting
        cat.insert(
            MessageId::new("time.format"),
            LocalizedMessage::Simple("{time}".to_string()),
        );
        cat.insert(
            MessageId::new("time.format_offset"),
            LocalizedMessage::Simple("{offset}".to_string()),
        );

        // Shortcut action labels
        cat.insert(
            MessageId::new("shortcut.new"),
            LocalizedMessage::Simple("مستند جديد".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.open"),
            LocalizedMessage::Simple("فتح".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.save"),
            LocalizedMessage::Simple("حفظ".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.save_as"),
            LocalizedMessage::Simple("حفظ باسم".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.undo"),
            LocalizedMessage::Simple("تراجع".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.redo"),
            LocalizedMessage::Simple("إعادة".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.find"),
            LocalizedMessage::Simple("البحث التالي".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.batch"),
            LocalizedMessage::Simple("محول الدفعات".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.preferences"),
            LocalizedMessage::Simple("التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("shortcut.close_panel"),
            LocalizedMessage::Simple("إغلاق اللوحة".to_string()),
        );

        // Validation strategies
        cat.insert(
            MessageId::new("validation.strategy.all"),
            LocalizedMessage::Simple("جميع الأحرف".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk"),
            LocalizedMessage::Simple("صيني/ياباني/كوري (بدون مسافات)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space"),
            LocalizedMessage::Simple("بدون مسافات (حرف/ث فقط)".to_string()),
        );

        // Recent bar
        cat.insert(
            MessageId::new("recent.label"),
            LocalizedMessage::Simple("الأخيرة".to_string()),
        );
        cat.insert(
            MessageId::new("recent.clear"),
            LocalizedMessage::Simple("مسح".to_string()),
        );

        // Document title
        cat.insert(
            MessageId::new("app.title"),
            LocalizedMessage::Simple("ZeidexSoft Subtitle Edit — {name}{dirty}".to_string()),
        );
        cat.insert(
            MessageId::new("app.untitled"),
            LocalizedMessage::Simple("بدون عنوان".to_string()),
        );
        cat.insert(
            MessageId::new("app.dirty_marker"),
            LocalizedMessage::Simple(" •".to_string()),
        );

        // History label
        cat.insert(
            MessageId::new("history.undo_redo"),
            LocalizedMessage::Simple("تراجع وإعادة متاحان".to_string()),
        );
        cat.insert(
            MessageId::new("history.undo"),
            LocalizedMessage::Simple("تراجع متاح".to_string()),
        );
        cat.insert(
            MessageId::new("history.redo"),
            LocalizedMessage::Simple("إعادة متاحة".to_string()),
        );

        // Format time code in grid
        cat.insert(
            MessageId::new("grid.time_format"),
            LocalizedMessage::Simple("{start} --> {end}".to_string()),
        );
        cat.insert(
            MessageId::new("grid.row_text"),
            LocalizedMessage::Simple("{number}  {timing}  {text}".to_string()),
        );

        // Video OCR summary details
        cat.insert(
            MessageId::new("ocr.video.summary_line"),
            LocalizedMessage::Simple("{sampled}: {with_text}، {empty}، {skipped}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.sampled"),
            LocalizedMessage::Plural {
                zero: Some("0 من {total} إشارة(ات) تم أخذ عينة منها".to_string()),
                one: "1 من {total} إشارة(ات) تم أخذ عينة منها".to_string(),
                two: Some("2 من {total} إشارة(ات) تم أخذ عينة منها".to_string()),
                few: Some("{sampled} من {total} إشارة(ات) تم أخذ عينة منها".to_string()),
                many: Some("{sampled} من {total} إشارة(ات) تم أخذ عينة منها".to_string()),
                other: "{sampled} من {total} إشارة(ات) تم أخذ عينة منها".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.with_text"),
            LocalizedMessage::Plural {
                zero: Some("{count} بنص".to_string()),
                one: "1 بنص".to_string(),
                two: Some("2 بنص".to_string()),
                few: Some("{count} بنص".to_string()),
                many: Some("{count} بنصاً".to_string()),
                other: "{count} بنصاً".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.empty"),
            LocalizedMessage::Plural {
                zero: Some("{count} فارغة".to_string()),
                one: "1 فارغة".to_string(),
                two: Some("2 فارغتين".to_string()),
                few: Some("{count} فارغات".to_string()),
                many: Some("{count} فارغة".to_string()),
                other: "{count} فارغة".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.skipped"),
            LocalizedMessage::Plural {
                zero: Some("{count} متخطاة".to_string()),
                one: "1 متخطاة".to_string(),
                two: Some("2 متخطاتين".to_string()),
                few: Some("{count} متخطيات".to_string()),
                many: Some("{count} متخطاة".to_string()),
                other: "{count} متخطاة".to_string(),
            },
        );
        cat.insert(
            MessageId::new("ocr.video.no_cue_in_video"),
            LocalizedMessage::Simple(
                "OCR الفيديو: {text}; لم تقع أي إشارة داخل الفيديو".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ocr.video.edited_during_run"),
            LocalizedMessage::Simple(
                "OCR الفيديو: {text}; {edited} إشارة(ات) تغيرت أثناء التشغيل، لذا لم يُطبق شيء"
                    .to_string(),
            ),
        );
        cat.insert(MessageId::new("ocr.video.replaced_with_edits"), LocalizedMessage::Simple("OCR الفيديو: {text}; تم استبدال {changed} نص إشارة، {edited} تحرير أثناء التشغيل احتفظ بنصه".to_string()));
        cat.insert(
            MessageId::new("ocr.video.already_matched"),
            LocalizedMessage::Simple("OCR الفيديو: {text}; المستند متطابق بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.video.replaced_all"),
            LocalizedMessage::Simple(
                "OCR الفيديو: {text}; تم استبدال {changed} نص(نصوص) إشارة كخطوة تراجع واحدة"
                    .to_string(),
            ),
        );

        // Sync analysis status
        cat.insert(
            MessageId::new("sync.running"),
            LocalizedMessage::Simple("جاري مقارنة أوقات الإشارات مع الصوت…".to_string()),
        );
        cat.insert(
            MessageId::new("sync.cancelled"),
            LocalizedMessage::Simple(
                "تم إلغاء تحليل المزامنة؛ سيتم تجاهل النتيجة قيد التنفيذ".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.failed"),
            LocalizedMessage::Simple("فشل تحليل المزامنة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("sync.suggestion"),
            LocalizedMessage::Simple("الصوت يقترح إزاحة كل إشارة بـ {offset}".to_string()),
        );
        cat.insert(
            MessageId::new("sync.needs_media"),
            LocalizedMessage::Simple("افتح ملف فيديو أو صوت قبل اكتشاف إزاحة المزامنة".to_string()),
        );
        cat.insert(
            MessageId::new("sync.needs_cues"),
            LocalizedMessage::Simple("هناك حاجة لإشارتين مؤقتتين على الأقل لاكتشاف إزاحة".to_string()),
        );
        cat.insert(
            MessageId::new("sync.already_running"),
            LocalizedMessage::Simple("تحليل مزامنة قيد التشغيل بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("sync.wait_for_finish"),
            LocalizedMessage::Simple("انتظر انتهاء تحليل المزامنة".to_string()),
        );
        cat.insert(
            MessageId::new("sync.run_first"),
            LocalizedMessage::Simple("أجرِ تحليل مزامنة صوتي قبل تطبيق إزاحة".to_string()),
        );
        cat.insert(
            MessageId::new("sync.cues_changed"),
            LocalizedMessage::Simple(
                "أوقات الإشارات تغيرت منذ التحليل؛ أجرِه مرة أخرى قبل تطبيق إزاحة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("sync.already_aligned"),
            LocalizedMessage::Simple("الإشارات متزامنة بالفعل مع الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("sync.shift_applied"),
            LocalizedMessage::Simple("تم إزاحة كل إشارة بـ {offset} لمطابقة الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("sync.shift_out_of_range"),
            LocalizedMessage::Simple("الإزاحة ستحرك إشارة خارج النطاق الزمني المدعوم".to_string()),
        );

        // Burn report
        cat.insert(
            MessageId::new("burn.report"),
            LocalizedMessage::Simple("تم حرق {cues} إشارة(ات) في {output}".to_string()),
        );

        // Translation report
        cat.insert(
            MessageId::new("translation.report"),
            LocalizedMessage::Simple("تم ترجمة {changed} إشارة(ات) بـ {model}".to_string()),
        );
        cat.insert(
            MessageId::new("translation.no_changes"),
            LocalizedMessage::Simple("المزود لم يُرجع نصاً معدلاً".to_string()),
        );
        cat.insert(
            MessageId::new("translation.edited_during_run"),
            LocalizedMessage::Simple(
                "تم ترجمة {changed} إشارة(ات) بـ {model}; {skipped} تحرير أثناء التشغيل احتفظ بنصه"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("translation.changed_during_run"),
            LocalizedMessage::Plural {
                zero: Some("{skipped} إشارة(ات) تغيرت أثناء التشغيل، لذا لم يُطبق شيء".to_string()),
                one: "إشارة واحدة تغيرت أثناء التشغيل، لذا لم يُطبق شيء".to_string(),
                two: Some("إشارتان تغيرتا أثناء التشغيل، لذا لم يُطبق شيء".to_string()),
                few: Some("{skipped} إشارات تغيرت أثناء التشغيل، لذا لم يُطبق شيء".to_string()),
                many: Some("{skipped} إشارة تغيرت أثناء التشغيل، لذا لم يُطبق شيء".to_string()),
                other: "{skipped} إشارة تغيرت أثناء التشغيل، لذا لم يُطبق شيء".to_string(),
            },
        );
        cat.insert(
            MessageId::new("translation.running"),
            LocalizedMessage::Simple("جاري ترجمة {scope} إلى {target}…".to_string()),
        );
        cat.insert(
            MessageId::new("translation.failed"),
            LocalizedMessage::Simple("فشل الترجمة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("translation.not_started"),
            LocalizedMessage::Simple("لم تبدأ الترجمة: {error}".to_string()),
        );

        // Media loaded status
        cat.insert(
            MessageId::new("media.loaded"),
            LocalizedMessage::Simple("الوسائط: {name} — {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("media.loaded_with_note"),
            LocalizedMessage::Simple("الوسائط: {name} — {summary} ({note})".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_at"),
            LocalizedMessage::Simple("معاينة في {time}".to_string()),
        );

        // Open recent
        cat.insert(
            MessageId::new("recent.open_failed"),
            LocalizedMessage::Simple("تعذر فتح {path}: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("recent.save_failed"),
            LocalizedMessage::Simple("تعذر حفظ القائمة الأخيرة: {error}".to_string()),
        );

        // Media track extraction
        cat.insert(
            MessageId::new("media.extracting"),
            LocalizedMessage::Simple("جاري استخراج المسار #{index}…".to_string()),
        );

        // Time formatting (h:mm:ss.mmm for media panel)
        cat.insert(
            MessageId::new("media.time.zero"),
            LocalizedMessage::Simple("00:00.000".to_string()),
        );

        // File dialog titles
        cat.insert(
            MessageId::new("dialog.open_subtitle"),
            LocalizedMessage::Simple("افتح ملف ترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.save_as"),
            LocalizedMessage::Simple("احفظ باسم".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_media"),
            LocalizedMessage::Simple("افتح ملف فيديو أو صوت".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_ocr_image"),
            LocalizedMessage::Simple("افتح صورة بها ترجمة محروقة".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.burn_subtitles"),
            LocalizedMessage::Simple("تصدير فيديو مع ترجمة محروقة".to_string()),
        );

        // File filter names
        cat.insert(
            MessageId::new("filter.subtitles"),
            LocalizedMessage::Simple("الترجمات".to_string()),
        );
        cat.insert(
            MessageId::new("filter.media"),
            LocalizedMessage::Simple("الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("filter.images"),
            LocalizedMessage::Simple("الصور".to_string()),
        );
        cat.insert(
            MessageId::new("filter.video"),
            LocalizedMessage::Simple("فيديو".to_string()),
        );

        // Wave-10 localization: panel statuses, drift analysis and task failures.
        cat.insert(
            MessageId::new("status.opened_path"),
            LocalizedMessage::Simple("فُتح {path}".to_string()),
        );
        cat.insert(
            MessageId::new("status.replaced_occurrences"),
            LocalizedMessage::Simple("استُبدل {count} من التطابقات".to_string()),
        );
        cat.insert(
            MessageId::new("status.no_match_to_replace"),
            LocalizedMessage::Simple("لا يوجد تطابق للاستبدال".to_string()),
        );
        cat.insert(
            MessageId::new("status.repaired"),
            LocalizedMessage::Simple("أُصلح {count} من النتائج".to_string()),
        );
        cat.insert(
            MessageId::new("status.nothing_to_repair"),
            LocalizedMessage::Simple("لا نتائج لإصلاحها".to_string()),
        );
        cat.insert(
            MessageId::new("status.discarded_drafts"),
            LocalizedMessage::Simple("طُرحت {count} من ملفات الاسترداد".to_string()),
        );
        cat.insert(
            MessageId::new("status.autosave_failed_error"),
            LocalizedMessage::Simple("لم تُحفظ المسودة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("recent.save_failed_status"),
            LocalizedMessage::Simple(
                "{status} — تعذّر حفظ قائمة الملفات الأخيرة: {error}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("prefs.defaults_save_error"),
            LocalizedMessage::Simple("تعذّر حفظ الإعدادات الافتراضية: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("error.credential_store"),
            LocalizedMessage::Simple("تعذّر الوصول إلى مخزن بيانات الاعتماد: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.disclosure_save_error"),
            LocalizedMessage::Simple("تعذّر حفظ الإقرار: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.scope_selection"),
            LocalizedMessage::Simple("المقطع المحدد".to_string()),
        );
        cat.insert(
            MessageId::new("ai.scope_cues"),
            LocalizedMessage::Simple("{count} مقطع".to_string()),
        );
        cat.insert(
            MessageId::new("ai.last_run_changed_cues"),
            LocalizedMessage::Simple("غيّر التشغيل الأخير {count} من المقاطع.".to_string()),
        );
        cat.insert(
            MessageId::new("ai.language_arrow"),
            LocalizedMessage::Simple("→".to_string()),
        );
        cat.insert(
            MessageId::new("media.preview_incomplete"),
            LocalizedMessage::Simple("أعادت أداة المعاينة إطاراً ناقصاً".to_string()),
        );
        cat.insert(
            MessageId::new("burn.exported_path"),
            LocalizedMessage::Simple("صُدّر إلى {path}".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync_drift_title"),
            LocalizedMessage::Simple("المزامنة والانحراف من الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_detect"),
            LocalizedMessage::Simple("قياس الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_correct"),
            LocalizedMessage::Simple("تصحيح الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_changed_reanalyse"),
            LocalizedMessage::Simple("تغيّرت أوقات المقاطع؛ قِس الانحراف مرة أخرى.".to_string()),
        );
        cat.insert(
            MessageId::new("drift.already_running"),
            LocalizedMessage::Simple("يوجد تحليل انحراف قيد التشغيل".to_string()),
        );
        cat.insert(
            MessageId::new("drift.needs_media"),
            LocalizedMessage::Simple("افتح ملف فيديو أو صوت قبل قياس الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("drift.needs_cues"),
            LocalizedMessage::Simple("يلزم أربعة مقاطع موقوتة على الأقل لقياس الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("drift.running"),
            LocalizedMessage::Simple("جارٍ قياس انحراف إزاحة المزامنة…".to_string()),
        );
        cat.insert(
            MessageId::new("drift.cancelled"),
            LocalizedMessage::Simple(
                "أُلغي تحليل الانحراف؛ سيُتجاهل النتيجة قيد المعالجة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.error"),
            LocalizedMessage::Simple("تحليل الانحراف: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("drift.failed"),
            LocalizedMessage::Simple("فشل تحليل الانحراف: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("drift.suggestion"),
            LocalizedMessage::Simple("يقترح الصوت تصحيح الانحراف من {start} إلى {end}".to_string()),
        );
        cat.insert(
            MessageId::new("drift.run_first"),
            LocalizedMessage::Simple("قِس الانحراف قبل تطبيق التصحيح".to_string()),
        );
        cat.insert(
            MessageId::new("drift.cues_changed"),
            LocalizedMessage::Simple(
                "تغيّرت أوقات المقاطع منذ التحليل؛ شغّله مجدداً قبل تطبيق التصحيح".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.corrected"),
            LocalizedMessage::Simple(
                "صُحّح الانحراف من {start} إلى {end} بخطوة تراجع واحدة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("drift.wait_for_finish"),
            LocalizedMessage::Simple("انتظر انتهاء تحليل الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("translation.cues_changed_now"),
            LocalizedMessage::Simple(
                "تغيّر {skipped} من المقاطع أثناء التشغيل، فلم يُطبَّق شيء".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("error.task_media_analysis"),
            LocalizedMessage::Simple("لم يكتمل تحليل الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_track_listing"),
            LocalizedMessage::Simple("لم يكتمل سرد المسارات".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_keyframe_listing"),
            LocalizedMessage::Simple("لم يكتمل سرد الإطارات المفتاحية".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_extraction"),
            LocalizedMessage::Simple("لم يكتمل الاستخراج".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_frame_extraction"),
            LocalizedMessage::Simple("لم يكتمل استخراج الإطارات".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_recognition"),
            LocalizedMessage::Simple("لم يكتمل التعرّف الضوئي".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_video_ocr"),
            LocalizedMessage::Simple("لم يكتمل مرور القراءة الضوئية من الفيديو".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_export"),
            LocalizedMessage::Simple("لم يكتمل التصدير".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_sync"),
            LocalizedMessage::Simple("لم يكتمل تحليل المزامنة".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_drift"),
            LocalizedMessage::Simple("لم يكتمل تحليل الانحراف".to_string()),
        );

        cat.insert(
            MessageId::new("prefs.language"),
            LocalizedMessage::Simple("اللغة".to_string()),
        );
        cat.insert(
            MessageId::new("issues.finding_line"),
            LocalizedMessage::Simple("{severity}: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_cps_only"),
            LocalizedMessage::Simple("بلا مسافات (CPS فقط)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_plain"),
            LocalizedMessage::Simple("بلا مسافات".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk_weighted"),
            LocalizedMessage::Simple("CJK مرجّحة".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.cjk_weighted_no_space"),
            LocalizedMessage::Simple("CJK مرجّحة، بلا مسافات".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.include_composition"),
            LocalizedMessage::Simple("احتساب علامات التركيب".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.include_composition_no_space"),
            LocalizedMessage::Simple("علامات التركيب، بلا مسافات".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_or_punctuation"),
            LocalizedMessage::Simple("بلا مسافات أو ترقيم".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.no_space_or_punctuation_cps_only"),
            LocalizedMessage::Simple("بلا مسافات/ترقيم (CPS فقط)".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.ignore_arabic_diacritics"),
            LocalizedMessage::Simple("تجاهل التشكيل العربي".to_string()),
        );
        cat.insert(
            MessageId::new("validation.strategy.ignore_arabic_diacritics_no_space"),
            LocalizedMessage::Simple("التشكيل العربي، بلا مسافات".to_string()),
        );
        cat.insert(
            MessageId::new("media.sync_drift_description"),
            LocalizedMessage::Simple("يكتشف الخيار الأول إزاحة ثابتة واحدة تضع أكبر قدر من زمن الإشارات على الكلام. ويقارن قياس الانحراف النصفين المبكر والمتأخر ويقترح تصحيحاً خطياً فقط عندما يتفوق بوضوح على تلك الإزاحة الثابتة. هذه أدوات مساعدة وليست محاذاة على مستوى الكلمة.".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_suggestion"),
            LocalizedMessage::Simple("تصحيح الانحراف المقترح {start} عند {start_at} ث → {end} عند {end_at} ث — {coverage}% من زمن الإشارات على الكلام (ثابت {constant}%، تحسّن +{improvement}%)".to_string()),
        );
        cat.insert(
            MessageId::new("media.drift_result_details"),
            LocalizedMessage::Simple("خطوة تراجع واحدة؛ تُستوفى الإزاحات بين نقطتي الارتساء وتُقيَّد خارجها. تمت مقارنة {cues} إشارة، وتم تجاهل {ignored}.{ignored_note}{truncated_note}".to_string()),
        );
        cat.insert(
            MessageId::new("media.audio_only_short"),
            LocalizedMessage::Simple("صوت فقط".to_string()),
        );
        cat.insert(
            MessageId::new("media.waveform_truncated"),
            LocalizedMessage::Simple("الموجة الصوتية مقتطعة".to_string()),
        );
        cat.insert(
            MessageId::new("media.no_samples"),
            LocalizedMessage::Simple("لم تُفكّك أي عينات صوتية".to_string()),
        );
        cat.insert(
            MessageId::new("media.nothing_read"),
            LocalizedMessage::Simple("تعذّرت قراءة أي شيء من {path}:\n{notes}".to_string()),
        );
        cat.insert(
            MessageId::new("ocr.image_summary"),
            LocalizedMessage::Simple("{width}x{height} · {lines} سطر · {language}".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_environment"),
            LocalizedMessage::Simple("متغير البيئة".to_string()),
        );
        cat.insert(
            MessageId::new("ai.source_keyring"),
            LocalizedMessage::Simple("مخزن بيانات اعتماد النظام".to_string()),
        );
        cat.insert(
            MessageId::new("ai.endpoint_invalid"),
            LocalizedMessage::Simple(
                "يجب أن يبدأ العنوان بـ http:// أو https:// وألا يحوي مسافات".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("ai.target_invalid"),
            LocalizedMessage::Simple("أدخل لغة هدف مثل ar أو en".to_string()),
        );
        cat.insert(
            MessageId::new("ai.no_non_empty_cues"),
            LocalizedMessage::Simple("لا توجد إشارة غير فارغة في المستند للترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("ai.run_cancelled"),
            LocalizedMessage::Simple("أُلغيت جولة الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("ai.cue_error"),
            LocalizedMessage::Simple("الإشارة {cue}: {message}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.same_output"),
            LocalizedMessage::Simple("اختر ملف إخراج مختلفاً عن فيديو المصدر".to_string()),
        );
        cat.insert(
            MessageId::new("burn.srt_write_error"),
            LocalizedMessage::Simple("تعذّرت كتابة الإشارات كملف SRT: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.no_text"),
            LocalizedMessage::Simple("لم ينتج المستند أي نص ترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("burn.temp_srt_error"),
            LocalizedMessage::Simple("ملف SRT المؤقت: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.export_dir_error"),
            LocalizedMessage::Simple("تعذّر إنشاء مجلد تصدير: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("burn.export_dir_exhausted"),
            LocalizedMessage::Simple("تعذّر إنشاء مجلد تصدير بعد 16 محاولة".to_string()),
        );
        cat.insert(
            MessageId::new("drift.shift_out_of_range"),
            LocalizedMessage::Simple("سيُخرج التصحيح إشارة من نطاق الوقت المدعوم".to_string()),
        );
        cat.insert(
            MessageId::new("drift.no_rows"),
            LocalizedMessage::Simple("لا توجد صفوف للإزاحة".to_string()),
        );
        cat.insert(
            MessageId::new("drift.not_finite"),
            LocalizedMessage::Simple("التصحيح غير منتهٍ".to_string()),
        );
        cat.insert(
            MessageId::new("drift.end_before_start"),
            LocalizedMessage::Simple("سيُنهي التصحيح إشارة قبل بدايتها".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.max_duration_min"),
            LocalizedMessage::Simple("يجب ألا يكون الحد الأقصى للمدة أقصر من الحد الأدنى".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.field_empty"),
            LocalizedMessage::Simple("أدخل {label}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.field_whole_number"),
            LocalizedMessage::Simple("يجب أن يكون {label} عدداً صحيحاً".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.field_range"),
            LocalizedMessage::Simple("يجب أن يكون {label} بين {minimum} و{maximum}".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_cps"),
            LocalizedMessage::Simple("حرف/ثانية".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_line_length"),
            LocalizedMessage::Simple("حرف/سطر".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_lines"),
            LocalizedMessage::Simple("أسطر/إشارة".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_min_duration"),
            LocalizedMessage::Simple("أدنى مدة".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_max_duration"),
            LocalizedMessage::Simple("أقصى مدة".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.label_gap"),
            LocalizedMessage::Simple("أدنى فاصل".to_string()),
        );
        cat.insert(
            MessageId::new("prefs.shortcut_missing_action"),
            LocalizedMessage::Simple("لا اختصار لـ {label}".to_string()),
        );

        // لوحة الكلام (النسخ وتوليد الصوت)
        cat.insert(
            MessageId::new("speech.title"),
            LocalizedMessage::Simple("الكلام — whisper.cpp وتحويل النص إلى كلام محلي".to_string()),
        );
        cat.insert(
            MessageId::new("speech.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("speech.asr.title"),
            LocalizedMessage::Simple("نسخ الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.audio_none"),
            LocalizedMessage::Simple("لم يُختر صوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.open_audio"),
            LocalizedMessage::Simple("اختر صوتاً أو فيديو…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.model"),
            LocalizedMessage::Simple("النموذج".to_string()),
        );
        cat.insert(
            MessageId::new("speech.model_placeholder"),
            LocalizedMessage::Simple("مسار ملف نموذج whisper.cpp".to_string()),
        );
        cat.insert(
            MessageId::new("speech.language"),
            LocalizedMessage::Simple("اللغة".to_string()),
        );
        cat.insert(
            MessageId::new("speech.language_placeholder"),
            LocalizedMessage::Simple("en".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap"),
            LocalizedMessage::Simple("فاصل الكيو (ms)".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap_placeholder"),
            LocalizedMessage::Simple("800".to_string()),
        );
        cat.insert(
            MessageId::new("speech.transcribe"),
            LocalizedMessage::Simple("انسخ".to_string()),
        );
        cat.insert(
            MessageId::new("speech.cancel"),
            LocalizedMessage::Simple("إلغاء".to_string()),
        );
        cat.insert(
            MessageId::new("speech.running"),
            LocalizedMessage::Simple("جارٍ النسخ…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.no_text"),
            LocalizedMessage::Simple("لا نص في التفريغ".to_string()),
        );
        cat.insert(
            MessageId::new("speech.preview"),
            LocalizedMessage::Simple("التفريغ".to_string()),
        );
        cat.insert(
            MessageId::new("speech.insert_cues"),
            LocalizedMessage::Simple("أدرج الكيوهات".to_string()),
        );
        cat.insert(
            MessageId::new("speech.replace_document"),
            LocalizedMessage::Simple("استبدل المستند".to_string()),
        );
        cat.insert(
            MessageId::new("speech.replaced_document"),
            LocalizedMessage::Simple("استُبدل المستند بـ {count} كيو".to_string()),
        );
        cat.insert(
            MessageId::new("speech.gap_used"),
            LocalizedMessage::Simple("فاصل الكيو المستخدم: {gap} ms".to_string()),
        );
        cat.insert(MessageId::new("speech.description"), LocalizedMessage::Simple("كيو واحد لكل سلسلة كلمات أقرب من الفاصل؛ بحد أقصى {max_cues} كيو و{max_chars} حرفاً لكل كيو. لا يُكتب شيء في المستند حتى تضغط «أدرج الكيوهات».".to_string()));
        cat.insert(
            MessageId::new("speech.panel_hint"),
            LocalizedMessage::Simple("يشغّل النسخ أداة whisper-cli المثبتة محلياً على الملف المختار. لا يُرفع شيء؛ ويُبلَّغ هنا عن أي برنامج أو نموذج مفقود.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.title"),
            LocalizedMessage::Simple("انطق النص".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.text_placeholder"),
            LocalizedMessage::Simple("النص المراد نطقه".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.from_selected"),
            LocalizedMessage::Simple("استخدم الكيو المحدد".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.output"),
            LocalizedMessage::Simple("ملف WAV الناتج".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.output_placeholder"),
            LocalizedMessage::Simple("مسار ملف .wav جديد".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.choose_output"),
            LocalizedMessage::Simple("اختر…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.speak"),
            LocalizedMessage::Simple("ولّد الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cancel"),
            LocalizedMessage::Simple("إلغاء".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.running"),
            LocalizedMessage::Simple("جارٍ توليد الصوت…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.done"),
            LocalizedMessage::Simple("كُتب {path}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.error"),
            LocalizedMessage::Simple("فشل توليد الصوت: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.select_row"),
            LocalizedMessage::Simple("اختر كيو أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.selected_empty"),
            LocalizedMessage::Simple("الكيو المحدد بلا نص".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cue_loaded"),
            LocalizedMessage::Simple("حُمّل الكيو {number} في حقل النص".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.needs_text"),
            LocalizedMessage::Simple("اكتب النص المراد نطقه أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.needs_output"),
            LocalizedMessage::Simple("اختر ملفاً ناتجاً أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.already_running"),
            LocalizedMessage::Simple("هناك عملية توليد صوت جارية بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.writing_path"),
            LocalizedMessage::Simple("جارٍ كتابة {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.tts.cancelled"),
            LocalizedMessage::Simple("أُلغي توليد الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.backend_hint"),
            LocalizedMessage::Simple("يُعثر على المحرك عبر SUBTITLE_RUST_WHISPER_CLI وSUBTITLE_RUST_PIPER وSUBTITLE_RUST_ESPEAK أو PATH. لا يُستبدل ملف WAV موجود أبداً.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.audio_loaded"),
            LocalizedMessage::Simple("الصوت المختار: {path}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.already_running"),
            LocalizedMessage::Simple("هناك عملية نسخ جارية بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("speech.busy"),
            LocalizedMessage::Simple("هناك عملية صوت جارية بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_audio"),
            LocalizedMessage::Simple("اختر ملف صوت أو فيديو أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_model"),
            LocalizedMessage::Simple("حدد ملف نموذج whisper.cpp أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.needs_language"),
            LocalizedMessage::Simple("حدد رمز لغة مثل en أو ar أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.invalid_gap"),
            LocalizedMessage::Simple("يجب أن يكون فاصل الكيو بين 0 و60000 ms".to_string()),
        );
        cat.insert(
            MessageId::new("speech.transcribing_path"),
            LocalizedMessage::Simple("جارٍ نسخ {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.error"),
            LocalizedMessage::Simple("فشل النسخ: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.result"),
            LocalizedMessage::Simple("نُسخ {name}: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.result_no_cues"),
            LocalizedMessage::Simple("نُسخ {name}: {summary} — لا كيوهات للإدراج".to_string()),
        );
        cat.insert(
            MessageId::new("speech.cancelled"),
            LocalizedMessage::Simple("أُلغي النسخ".to_string()),
        );
        cat.insert(
            MessageId::new("speech.run_first"),
            LocalizedMessage::Simple("شغّل النسخ أو المحاذاة أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("speech.no_text_to_insert"),
            LocalizedMessage::Simple("لا كيوهات في النتيجة للإدراج".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.title"),
            LocalizedMessage::Simple("محاذاة المستند مع الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.button"),
            LocalizedMessage::Simple("حاذِ المستند مع الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.cancel"),
            LocalizedMessage::Simple("إلغاء المحاذاة".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.running"),
            LocalizedMessage::Simple("جارٍ محاذاة نص المستند مع الصوت…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.running_path"),
            LocalizedMessage::Simple("جارٍ محاذاة نص المستند مع {path}…".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.needs_transcript"),
            LocalizedMessage::Simple("لا نص في المستند لمحاذاته".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.result"),
            LocalizedMessage::Simple("حُوذي {name}: {summary}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.result_no_cues"),
            LocalizedMessage::Simple("حُوذي {name}: {summary} — لا كيوهات للإدراج".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.error"),
            LocalizedMessage::Simple("فشلت المحاذاة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.cancelled"),
            LocalizedMessage::Simple("أُلغيت المحاذاة".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.hint"),
            LocalizedMessage::Simple("يحافظ على صياغة المستند ويقيس التوقيتات فقط. حدد الصوت والنموذج واللغة أعلاه؛ المستند كله هو النص المرجعي.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.align.description"),
            LocalizedMessage::Simple("تبقى الصياغة كما في المستند؛ التوقيتات فقط من الصوت. لا شيء يُكتب حتى تضغط إدراج الكيوهات أو استبدال المستند.".to_string()),
        );
        cat.insert(
            MessageId::new("speech.inserted_some"),
            LocalizedMessage::Simple("أُدرج {inserted} من {total} كيو، الأول عند {time}".to_string()),
        );
        cat.insert(
            MessageId::new("speech.inserted_all"),
            LocalizedMessage::Simple("أُدرج {count} كيو، الأول عند {time}".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.open_speech_audio"),
            LocalizedMessage::Simple("اختر صوتاً أو فيديو".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.save_speech"),
            LocalizedMessage::Simple("حفظ الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("filter.wav"),
            LocalizedMessage::Simple("صوت WAV".to_string()),
        );
        cat.insert(
            MessageId::new("error.speech_audio_cancelled"),
            LocalizedMessage::Simple("أُلغي اختيار الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("error.speech_output_cancelled"),
            LocalizedMessage::Simple("أُلغي اختيار الملف الناتج".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_transcription"),
            LocalizedMessage::Simple("فشلت مهمة النسخ".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_alignment"),
            LocalizedMessage::Simple("فشلت مهمة المحاذاة".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_synthesis"),
            LocalizedMessage::Simple("فشلت مهمة توليد الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("view.speech_panel"),
            LocalizedMessage::Simple("الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_speech"),
            LocalizedMessage::Simple("إخفاء الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.speech"),
            LocalizedMessage::Simple("الكلام".to_string()),
        );

        // لوحة مساحة العمل الموحّدة
        cat.insert(
            MessageId::new("workspace.title"),
            LocalizedMessage::Simple("مساحة العمل بالذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.hint"),
            LocalizedMessage::Simple(
                "شغّل مرحلة المصدر ثم اختر الترجمة وتوليد الصوت. إعدادات المراحل في لوحات الكلام وOCR والذكاء الاصطناعي.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.source"),
            LocalizedMessage::Simple("المصدر".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.document"),
            LocalizedMessage::Simple("المستند".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.speech"),
            LocalizedMessage::Simple("الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.source.ocr"),
            LocalizedMessage::Simple("OCR".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.not_set"),
            LocalizedMessage::Simple("غير محدد".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.document_count"),
            LocalizedMessage::Simple("{count} كيو في المستند".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.speech_source"),
            LocalizedMessage::Simple("الصوت: {file}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.ocr_source"),
            LocalizedMessage::Simple("الصورة: {file}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_speech_settings"),
            LocalizedMessage::Simple("إعدادات الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_ocr_settings"),
            LocalizedMessage::Simple("إعدادات OCR".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.open_ai_settings"),
            LocalizedMessage::Simple("إعدادات الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.translate"),
            LocalizedMessage::Simple("ترجم عبر مزوّد الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.translate_summary"),
            LocalizedMessage::Simple("الطرف: {endpoint}؛ النموذج: {model}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.tts"),
            LocalizedMessage::Simple("ولّد الكلام إلى ملف WAV".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.tts_summary"),
            LocalizedMessage::Simple("المخرجات: {output}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.run"),
            LocalizedMessage::Simple("تشغيل".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.cancel"),
            LocalizedMessage::Simple("إلغاء".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.running"),
            LocalizedMessage::Simple("قيد التشغيل: {stage}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.remaining"),
            LocalizedMessage::Simple("باقي {count} مرحلة".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.done"),
            LocalizedMessage::Simple("اكتمل تشغيل مساحة العمل".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.cancelled"),
            LocalizedMessage::Simple("أُلغي تشغيل مساحة العمل".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.failed"),
            LocalizedMessage::Simple("فشل تشغيل مساحة العمل: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.failed_generic"),
            LocalizedMessage::Simple("تعذّر بدء المرحلة".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.already_running"),
            LocalizedMessage::Simple("هناك تشغيل لمساحة العمل قيد التنفيذ".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage_busy"),
            LocalizedMessage::Simple(
                "تلك المرحلة قيد التشغيل بالفعل؛ انتظرها أو ألغِها أولاً".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.text_too_long"),
            LocalizedMessage::Simple(
                "نص المستند {chars} حرفاً، يتجاوز حد التوليد {limit} حرفاً".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("workspace.nothing_to_do"),
            LocalizedMessage::Simple("اختر مرحلة مصدر أو فعّل الترجمة أو توليد الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.asr"),
            LocalizedMessage::Simple("نسخ الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.ocr"),
            LocalizedMessage::Simple("التعرّف على النص".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.translate"),
            LocalizedMessage::Simple("الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("workspace.stage.tts"),
            LocalizedMessage::Simple("توليد الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("view.workspace_panel"),
            LocalizedMessage::Simple("مساحة العمل".to_string()),
        );
        cat.insert(
            MessageId::new("view.hide_workspace"),
            LocalizedMessage::Simple("إخفاء مساحة العمل".to_string()),
        );
        cat.insert(
            MessageId::new("toolbar.workspace"),
            LocalizedMessage::Simple("مساحة العمل".to_string()),
        );
        cat.insert(
            MessageId::new("menu.subtitle"),
            LocalizedMessage::Simple("الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("menu.video"),
            LocalizedMessage::Simple("الفيديو".to_string()),
        );
        cat.insert(
            MessageId::new("menu.audio"),
            LocalizedMessage::Simple("الصوت".to_string()),
        );
        cat.insert(
            MessageId::new("menu.ai"),
            LocalizedMessage::Simple("الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("menu.window"),
            LocalizedMessage::Simple("النافذة".to_string()),
        );
        cat.insert(
            MessageId::new("menu.tools"),
            LocalizedMessage::Simple("أدوات".to_string()),
        );
        cat.insert(
            MessageId::new("menu.help"),
            LocalizedMessage::Simple("مساعدة".to_string()),
        );
        cat.insert(
            MessageId::new("menu.command_palette"),
            LocalizedMessage::Simple("لوحة الأوامر".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_theme"),
            LocalizedMessage::Simple("تبديل المظهر".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_media"),
            LocalizedMessage::Simple("لوحة الوسائط".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_ocr"),
            LocalizedMessage::Simple("لوحة OCR".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_ai"),
            LocalizedMessage::Simple("لوحة الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_workspace"),
            LocalizedMessage::Simple("مساحة عمل الذكاء الاصطناعي".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_speech"),
            LocalizedMessage::Simple("لوحة النطق".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_batch"),
            LocalizedMessage::Simple("لوحة المعالجة الجماعية".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_preferences"),
            LocalizedMessage::Simple("التفضيلات".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_spellcheck"),
            LocalizedMessage::Simple("التدقيق الإملائي".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_update_center"),
            LocalizedMessage::Simple("مركز التحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("command.toggle_issues"),
            LocalizedMessage::Simple("لوحة الملاحظات".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_media"),
            LocalizedMessage::Simple("فتح وسائط…".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_speech_audio"),
            LocalizedMessage::Simple("فتح صوت النطق…".to_string()),
        );
        cat.insert(
            MessageId::new("command.open_ocr_image"),
            LocalizedMessage::Simple("فتح صورة OCR…".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_editor"),
            LocalizedMessage::Simple("الانتقال إلى محرر الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("command.keyboard_shortcuts"),
            LocalizedMessage::Simple("اختصارات لوحة المفاتيح".to_string()),
        );
        cat.insert(
            MessageId::new("command.apply_timing"),
            LocalizedMessage::Simple("تطبيق التوقيت".to_string()),
        );
        cat.insert(
            MessageId::new("command.shift_earlier"),
            LocalizedMessage::Simple("تقديم الكل ثانية واحدة".to_string()),
        );
        cat.insert(
            MessageId::new("command.shift_later"),
            LocalizedMessage::Simple("تأخير الكل ثانية واحدة".to_string()),
        );
        cat.insert(
            MessageId::new("command.run_spellcheck"),
            LocalizedMessage::Simple("تشغيل التدقيق الإملائي".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_play_pause"),
            LocalizedMessage::Simple("تشغيل / إيقاف مؤقت".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_stop"),
            LocalizedMessage::Simple("إيقاف التشغيل".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_preview_position"),
            LocalizedMessage::Simple("معاينة عند المؤشر".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_preview_cue"),
            LocalizedMessage::Simple("معاينة الترجمة المحددة".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_sweep"),
            LocalizedMessage::Simple("استخراج اللقطات المفتاحية".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_accept_sweep"),
            LocalizedMessage::Simple("قبول مقترحات اللقطات".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_dismiss_sweep"),
            LocalizedMessage::Simple("تجاهل مقترحات اللقطات".to_string()),
        );
        cat.insert(
            MessageId::new("command.video_ocr"),
            LocalizedMessage::Simple("قراءة الترجمات من الفيديو (OCR)".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_transcribe"),
            LocalizedMessage::Simple("تفريغ الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_transcribe"),
            LocalizedMessage::Simple("إلغاء التفريغ".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_align"),
            LocalizedMessage::Simple("مزامنة الترجمة مع الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_align"),
            LocalizedMessage::Simple("إلغاء المزامنة".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_synthesize"),
            LocalizedMessage::Simple("توليد الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_synthesize"),
            LocalizedMessage::Simple("إلغاء توليد الكلام".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_detect_sync"),
            LocalizedMessage::Simple("كشف إزاحة التزامن".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_sync"),
            LocalizedMessage::Simple("إلغاء كشف التزامن".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_apply_sync"),
            LocalizedMessage::Simple("تطبيق إزاحة التزامن".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_detect_drift"),
            LocalizedMessage::Simple("كشف انحراف التوقيت".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_cancel_drift"),
            LocalizedMessage::Simple("إلغاء كشف الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("command.audio_apply_drift"),
            LocalizedMessage::Simple("تطبيق تصحيح الانحراف".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_translate_document"),
            LocalizedMessage::Simple("ترجمة المستند".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_translate_selected"),
            LocalizedMessage::Simple("ترجمة الترجمة المحددة".to_string()),
        );
        cat.insert(
            MessageId::new("command.ai_cancel"),
            LocalizedMessage::Simple("إلغاء الترجمة".to_string()),
        );
        cat.insert(
            MessageId::new("command.dismiss_panel"),
            LocalizedMessage::Simple("إغلاق اللوحة النشطة".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_next"),
            LocalizedMessage::Simple("الانتقال إلى العنصر التالي".to_string()),
        );
        cat.insert(
            MessageId::new("command.focus_previous"),
            LocalizedMessage::Simple("الانتقال إلى العنصر السابق".to_string()),
        );
        cat.insert(
            MessageId::new("command.check_for_updates"),
            LocalizedMessage::Simple("البحث عن تحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("status.unknown_command"),
            LocalizedMessage::Simple("أمر غير معروف: {id}".to_string()),
        );
        cat.insert(
            MessageId::new("palette.title"),
            LocalizedMessage::Simple("لوحة الأوامر".to_string()),
        );
        cat.insert(
            MessageId::new("palette.placeholder"),
            LocalizedMessage::Simple("اكتب أمراً…".to_string()),
        );
        cat.insert(
            MessageId::new("palette.empty"),
            LocalizedMessage::Simple("لا توجد أوامر مطابقة".to_string()),
        );
        cat.insert(
            MessageId::new("palette.hint"),
            LocalizedMessage::Simple(
                "الأسهم أعلى/أسفل للتنقل · Enter للتشغيل · Esc للإغلاق".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("palette.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("update.title"),
            LocalizedMessage::Simple("مركز التحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("update.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("update.version_label"),
            LocalizedMessage::Simple("الإصدار المثبّت {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_label"),
            LocalizedMessage::Simple("القناة".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_stable"),
            LocalizedMessage::Simple("مستقر".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_beta"),
            LocalizedMessage::Simple("تجريبي".to_string()),
        );
        cat.insert(
            MessageId::new("update.channel_nightly"),
            LocalizedMessage::Simple("ليلي".to_string()),
        );
        cat.insert(
            MessageId::new("update.url_label"),
            LocalizedMessage::Simple("رابط البيان".to_string()),
        );
        cat.insert(
            MessageId::new("update.url_placeholder"),
            LocalizedMessage::Simple("https://…/manifest.json".to_string()),
        );
        cat.insert(
            MessageId::new("update.trust_anchor_label"),
            LocalizedMessage::Simple("مرساة الثقة".to_string()),
        );
        cat.insert(
            MessageId::new("update.trust_anchor_placeholder"),
            LocalizedMessage::Simple("مفتاح Ed25519 العام".to_string()),
        );
        cat.insert(
            MessageId::new("update.check"),
            LocalizedMessage::Simple("التحقق من التحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("update.checking"),
            LocalizedMessage::Simple("جارٍ التحقق من التحديثات…".to_string()),
        );
        cat.insert(
            MessageId::new("update.working"),
            LocalizedMessage::Simple("جارٍ التنفيذ…".to_string()),
        );
        cat.insert(
            MessageId::new("update.offline_title"),
            LocalizedMessage::Simple("الوضع غير المتصل مفعّل".to_string()),
        );
        cat.insert(
            MessageId::new("update.offline_notice"),
            LocalizedMessage::Simple(
                "أوقف الوضع غير المتصل من التفضيلات للتحقق من التحديثات.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.offline_refused"),
            LocalizedMessage::Simple("التحديثات معطّلة أثناء تفعيل الوضع غير المتصل".to_string()),
        );
        cat.insert(
            MessageId::new("update.already_busy"),
            LocalizedMessage::Simple("مهمة تحديث قيد التنفيذ بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("update.invalid_url"),
            LocalizedMessage::Simple("رابط البيان غير صالح: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.invalid_trust_anchor"),
            LocalizedMessage::Simple("مرساة الثقة غير صالحة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.unsupported_platform"),
            LocalizedMessage::Simple("هذا النظام أو المعمار غير مدعوم في المحدّث".to_string()),
        );
        cat.insert(
            MessageId::new("update.error"),
            LocalizedMessage::Simple("فشل التحقق من التحديث: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.resource.manifest"),
            LocalizedMessage::Simple("البيان".to_string()),
        );
        cat.insert(
            MessageId::new("update.resource.artifact"),
            LocalizedMessage::Simple("الحزمة".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.fetch"),
            LocalizedMessage::Simple("فشل طلب الشبكة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.request"),
            LocalizedMessage::Simple("طلب {resource} أعاد الحالة {status}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.too_large"),
            LocalizedMessage::Simple(
                "حجم {resource} هو {size} بايت، أكبر من الحد {limit} بايت".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.body_too_large"),
            LocalizedMessage::Simple("{resource} يتجاوز الحد {limit} بايت".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.artifact_length"),
            LocalizedMessage::Simple(
                "استجابة الحزمة تعلن {declared} بايت، والمتوقع {expected}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.current_exe"),
            LocalizedMessage::Simple("تعذّر تحديد مسار التطبيق الجاري: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.task"),
            LocalizedMessage::Simple("توقفت مهمة التحديث الخلفية: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.manifest_too_large"),
            LocalizedMessage::Simple("بيان التحديث أكبر من الحد المسموح".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.malformed_envelope"),
            LocalizedMessage::Simple("مغلّف التحديث غير صالح".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_encoding"),
            LocalizedMessage::Simple("استجابة التحديث ليست Base64 صالحة".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.public_key"),
            LocalizedMessage::Simple("مرساة الثقة ليست مفتاح Ed25519 عاماً صالحاً".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.signature"),
            LocalizedMessage::Simple("توقيع بيان التحديث غير صالح".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_manifest"),
            LocalizedMessage::Simple("بيان التحديث غير صالح".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.unsupported_schema"),
            LocalizedMessage::Simple("بيان التحديث يستخدم مخططاً غير مدعوم {schema}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.manifest_expired"),
            LocalizedMessage::Simple("انتهت صلاحية بيان التحديث في {expires_at}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.manifest_not_yet_valid"),
            LocalizedMessage::Simple("بيان التحديث غير صالح قبل {published_at}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.channel_mismatch"),
            LocalizedMessage::Simple("بيان التحديث لقناة {found} وليس {expected}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.no_artifact"),
            LocalizedMessage::Simple("لا توجد حزمة تحديث لـ {platform}/{arch}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.client_too_old"),
            LocalizedMessage::Simple(
                "يتطلب هذا الإصدار النسخة {min_supported} أو أحدث (النسخة الحالية {current})؛ ثبّت أحدث إصدار يدوياً".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.insecure_url"),
            LocalizedMessage::Simple(
                "يجب أن يكون رابط التحديث https دون بيانات اعتماد مضمّنة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.size"),
            LocalizedMessage::Simple(
                "حجم الحزمة المنزّلة {actual} بايت، والمتوقع {expected}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.digest"),
            LocalizedMessage::Simple("بصمة الحزمة المنزّلة لا تطابق البيان".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.unsafe_file_name"),
            LocalizedMessage::Simple("اسم ملف الحزمة غير آمن: {name}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_exists"),
            LocalizedMessage::Simple("توجد نسخة احتياطية للاسترجاع بالفعل في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.pending_update_exists"),
            LocalizedMessage::Simple("توجد علامة تحديث معلّق بالفعل في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_pending_update"),
            LocalizedMessage::Simple("علامة التحديث المعلّق غير صالحة".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.no_backup"),
            LocalizedMessage::Simple("لا توجد نسخة احتياطية للاسترجاع في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.package_managed"),
            LocalizedMessage::Simple(
                "التثبيت في {path} تديره حزمة النظام؛ حدّثه عبر مدير الحزم أو المثبّت".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.io"),
            LocalizedMessage::Simple("تعذّر إكمال عملية الملف على {path}: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.cancelled"),
            LocalizedMessage::Simple("تم إلغاء عملية التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_download_metadata"),
            LocalizedMessage::Simple(
                "بيانات التنزيل الجزئي المحفوظة غير صالحة: {detail}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.corrupt_partial"),
            LocalizedMessage::Simple("التنزيل الجزئي تالف: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_journal"),
            LocalizedMessage::Simple("سجل التحديث غير صالح: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.update_in_progress"),
            LocalizedMessage::Simple("هناك تحديث آخر قيد التنفيذ بالفعل ({path})".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_corrupt"),
            LocalizedMessage::Simple("النسخة الاحتياطية للاسترجاع في {path} تالفة".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.backup_missing"),
            LocalizedMessage::Simple("النسخة الاحتياطية للاسترجاع مفقودة في {path}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.recovery_failed"),
            LocalizedMessage::Simple("فشل استرجاع التحديث: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.health_check_failed"),
            LocalizedMessage::Simple("فشل فحص سلامة التحديث المثبّت: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.insufficient_disk_space"),
            LocalizedMessage::Simple(
                "مساحة القرص غير كافية: المطلوب {required} بايت والمتاح {available}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_resource_limits"),
            LocalizedMessage::Simple("حدود موارد التحديث غير صالحة: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.invalid_trust_root"),
            LocalizedMessage::Simple("جذر الثقة للتحديث غير صالح: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.key_expired"),
            LocalizedMessage::Simple("انتهت صلاحية مفتاح التوقيع {key_id}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.key_not_yet_valid"),
            LocalizedMessage::Simple("مفتاح التوقيع {key_id} غير صالح بعد".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.trust_threshold"),
            LocalizedMessage::Simple(
                "لم تتحقق عتبة توقيع {role}: تم التحقق من {verified} من {required}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.key_revoked"),
            LocalizedMessage::Simple("تم إبطال مفتاح التوقيع {key_id}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.unknown_key"),
            LocalizedMessage::Simple(
                "مفتاح التوقيع {key_id} غير موجود في جذر الثقة المتحقق منه".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.invalid_replay_state"),
            LocalizedMessage::Simple("حالة إعادة التشغيل للتحديث غير صالحة: {detail}".to_string()),
        );
        cat.insert(
            MessageId::new("update.error.replay"),
            LocalizedMessage::Simple(
                "تم اكتشاف إعادة تشغيل أو تخفيض للتحديث: {detail}".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.error.retry_blocked"),
            LocalizedMessage::Simple(
                "فشل الإصدار {version} في فحص السلامة مؤخرًا؛ أعد المحاولة بعد {retry_after}"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.up_to_date"),
            LocalizedMessage::Simple("الإصدار {version} محدّث".to_string()),
        );
        cat.insert(
            MessageId::new("update.available"),
            LocalizedMessage::Simple("الإصدار {version} متاح".to_string()),
        );
        cat.insert(
            MessageId::new("update.available_mandatory"),
            LocalizedMessage::Simple("الإصدار {version} متاح وإلزامي".to_string()),
        );
        cat.insert(
            MessageId::new("update.mandatory_notice"),
            LocalizedMessage::Simple(
                "يتضمن هذا التحديث إصلاحاً مهماً وهو إلزامي؛ لا يمكن تأجيله.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.offer_title"),
            LocalizedMessage::Simple("تحديث متاح".to_string()),
        );
        cat.insert(
            MessageId::new("update.notes"),
            LocalizedMessage::Simple("ملاحظات الإصدار".to_string()),
        );
        cat.insert(
            MessageId::new("update.notes_empty"),
            LocalizedMessage::Simple("لا توجد ملاحظات إصدار.".to_string()),
        );
        cat.insert(
            MessageId::new("update.artifact_info"),
            LocalizedMessage::Simple(
                "الإصدار {version} · {platform} {arch} · {size} بايت".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.digest_info"),
            LocalizedMessage::Simple("SHA-256: {sha256}".to_string()),
        );
        cat.insert(
            MessageId::new("update.download"),
            LocalizedMessage::Simple("تنزيل وتثبيت".to_string()),
        );
        cat.insert(
            MessageId::new("update.downloading"),
            LocalizedMessage::Simple("جارٍ تنزيل {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.pause"),
            LocalizedMessage::Simple("إيقاف التنزيل مؤقتاً".to_string()),
        );
        cat.insert(
            MessageId::new("update.resume"),
            LocalizedMessage::Simple("استئناف التنزيل".to_string()),
        );
        cat.insert(
            MessageId::new("update.discard"),
            LocalizedMessage::Simple("التخلص من التنزيل الموقوف".to_string()),
        );
        cat.insert(
            MessageId::new("update.cancel"),
            LocalizedMessage::Simple("إلغاء التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.pausing"),
            LocalizedMessage::Simple(
                "جارٍ إيقاف تنزيل {version} مؤقتاً بعد حفظ الجزء المنزَّل…".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.resuming"),
            LocalizedMessage::Simple("جارٍ استئناف تنزيل {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.paused"),
            LocalizedMessage::Simple(
                "تم إيقاف تنزيل {version} مؤقتاً عند {downloaded} بايت؛ استأنف عند الجاهزية"
                    .to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.cancelled"),
            LocalizedMessage::Simple("تم إلغاء التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_cancelled"),
            LocalizedMessage::Simple("تم إلغاء التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_paused"),
            LocalizedMessage::Simple("تم إيقاف تحديث {version} مؤقتاً".to_string()),
        );
        cat.insert(
            MessageId::new("update.package_handoff_title"),
            LocalizedMessage::Simple("حدّث هذا التثبيت عبر مدير الحزم الخاص به".to_string()),
        );
        cat.insert(
            MessageId::new("update.diagnostics_title"),
            LocalizedMessage::Simple("آخر عملية تحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.installed"),
            LocalizedMessage::Simple("تم تثبيت الإصدار {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.restart_hint"),
            LocalizedMessage::Simple("أعد تشغيل التطبيق لتشغيل الإصدار الجديد.".to_string()),
        );
        cat.insert(
            MessageId::new("update.health_trial"),
            LocalizedMessage::Simple(
                "الإصدار {version} تحت التجربة؛ سيُثبَّت تلقائياً بعد فحص السلامة".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.health_confirmed"),
            LocalizedMessage::Simple("تم تأكيد سلامة الإصدار {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.health_hint"),
            LocalizedMessage::Simple(
                "هذا الإصدار تحت التجربة. سيُثبَّت تلقائياً بعد نجاح فحص السلامة.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.health_error"),
            LocalizedMessage::Simple("تعذّر تأكيد التحديث: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.install_error"),
            LocalizedMessage::Simple("تعذّر تثبيت التحديث: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.nothing_to_install"),
            LocalizedMessage::Simple("تحقق من وجود تحديث أولاً".to_string()),
        );
        cat.insert(
            MessageId::new("update.rollback"),
            LocalizedMessage::Simple("التراجع عن التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.rolling_back"),
            LocalizedMessage::Simple("جارٍ التراجع…".to_string()),
        );
        cat.insert(
            MessageId::new("update.rolled_back"),
            LocalizedMessage::Simple("تمت استعادة الإصدار السابق".to_string()),
        );
        cat.insert(
            MessageId::new("update.no_backup"),
            LocalizedMessage::Simple("لا يوجد نسخ احتياطي للتحديث للتراجع إليه".to_string()),
        );
        cat.insert(
            MessageId::new("update.rollback_error"),
            LocalizedMessage::Simple("تعذّر التراجع عن التحديث: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("update.footer"),
            LocalizedMessage::Simple(
                "تتطلب التحديثات بياناً موقّعاً عبر HTTPS وتتحقق من SHA-256 قبل التثبيت.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.badge"),
            LocalizedMessage::Simple("تحديث {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.badge_mandatory"),
            LocalizedMessage::Simple("تحديث إلزامي {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.remind_later"),
            LocalizedMessage::Simple("ذكّرني لاحقاً".to_string()),
        );
        cat.insert(
            MessageId::new("update.reminded"),
            LocalizedMessage::Simple(
                "تم تأجيل التذكير بالتحديث. يمكنك التحقق مجدداً في أي وقت.".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("update.mandatory_required"),
            LocalizedMessage::Simple("هذا التحديث إلزامي ولا يمكن تأجيله.".to_string()),
        );
        cat.insert(
            MessageId::new("update.progress"),
            LocalizedMessage::Simple("جارٍ تنزيل {version} — {percent}%".to_string()),
        );
        cat.insert(
            MessageId::new("update.verifying"),
            LocalizedMessage::Simple("جارٍ التحقق والتثبيت {version}…".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_title"),
            LocalizedMessage::Simple("سجل التحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_available"),
            LocalizedMessage::Simple("عُرض الإصدار {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_available_mandatory"),
            LocalizedMessage::Simple("عُرض الإصدار {version} (إلزامي)".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_installed"),
            LocalizedMessage::Simple("تم تثبيت {version}".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_rollback"),
            LocalizedMessage::Simple("تم التراجع عن التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_up_to_date"),
            LocalizedMessage::Simple("تم الفحص: {version} هو أحدث إصدار".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_error"),
            LocalizedMessage::Simple("فشل فحص التحديثات".to_string()),
        );
        cat.insert(
            MessageId::new("update.history_confirmed"),
            LocalizedMessage::Simple("تم تأكيد سلامة {version}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.title"),
            LocalizedMessage::Simple("التدقيق الإملائي".to_string()),
        );
        cat.insert(
            MessageId::new("spell.close"),
            LocalizedMessage::Simple("إغلاق".to_string()),
        );
        cat.insert(
            MessageId::new("spell.language_label"),
            LocalizedMessage::Simple("اللغة".to_string()),
        );
        cat.insert(
            MessageId::new("spell.language_placeholder"),
            LocalizedMessage::Simple("en_US".to_string()),
        );
        cat.insert(
            MessageId::new("spell.folder_label"),
            LocalizedMessage::Simple("مجلد القاموس".to_string()),
        );
        cat.insert(
            MessageId::new("spell.folder_placeholder"),
            LocalizedMessage::Simple("مسار القواميس".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_label"),
            LocalizedMessage::Simple("خلفية التدقيق".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_placeholder"),
            LocalizedMessage::Simple("مسار hunspell".to_string()),
        );
        cat.insert(
            MessageId::new("spell.browse"),
            LocalizedMessage::Simple("استعراض…".to_string()),
        );
        cat.insert(
            MessageId::new("spell.scan"),
            LocalizedMessage::Simple("فحص المستند".to_string()),
        );
        cat.insert(
            MessageId::new("spell.running"),
            LocalizedMessage::Simple("جارٍ الفحص…".to_string()),
        );
        cat.insert(
            MessageId::new("spell.already_running"),
            LocalizedMessage::Simple("فحص إملائي قيد التنفيذ بالفعل".to_string()),
        );
        cat.insert(
            MessageId::new("spell.needs_document"),
            LocalizedMessage::Simple("افتح مستنداً أو اكتب واحداً قبل الفحص".to_string()),
        );
        cat.insert(
            MessageId::new("spell.clean"),
            LocalizedMessage::Simple("لا توجد أخطاء إملائية".to_string()),
        );
        cat.insert(
            MessageId::new("spell.found"),
            LocalizedMessage::Simple("عدد مشكلات الإملاء: {count}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error"),
            LocalizedMessage::Simple("فشل التدقيق الإملائي: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.missing_language"),
            LocalizedMessage::Simple("أدخل رمز لغة قبل الفحص (مثل en_US)".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.backend_not_found"),
            LocalizedMessage::Simple(
                "لم يُعثر على مدقق إملائي في PATH؛ ثبّت enchant أو hunspell أو aspell".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.binary_not_file"),
            LocalizedMessage::Simple("مسار المدقق الإملائي {path} ليس ملفاً".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.probe_backend"),
            LocalizedMessage::Simple("تعذّر على المدقق الإملائي اختبار الكلمة التجريبية".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.folder_not_directory"),
            LocalizedMessage::Simple("مجلد القاموس {path} ليس مجلداً".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.load_language"),
            LocalizedMessage::Simple("تعذّر تحميل قواميس اللغة".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_missing_folder"),
            LocalizedMessage::Simple("حدّد مجلد قاموس قبل إضافة الكلمات".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_missing_language"),
            LocalizedMessage::Simple("أدخل رمز لغة قبل إضافة كلمة".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.add_dictionary"),
            LocalizedMessage::Simple("تعذّر تحديث قاموس المستخدم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.scan"),
            LocalizedMessage::Simple("تعذّر إكمال الفحص".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.internal"),
            LocalizedMessage::Simple("توقفت المهمة الخلفية بشكل غير متوقع: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.stale"),
            LocalizedMessage::Simple("تغيّر المستند منذ آخر فحص؛ أعد الفحص.".to_string()),
        );
        cat.insert(
            MessageId::new("spell.applied"),
            LocalizedMessage::Simple("استُبدلت {word} بـ {replacement}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.changed_all"),
            LocalizedMessage::Simple("استُبدلت جميع ظهور {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignored"),
            LocalizedMessage::Simple("تم تجاهل {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.added_word"),
            LocalizedMessage::Simple("أُضيفت {word} إلى قاموس المستخدم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_word_error"),
            LocalizedMessage::Simple("تعذّرت إضافة الكلمة: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.paragraph"),
            LocalizedMessage::Simple("الفقرة {index}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.apply"),
            LocalizedMessage::Simple("تطبيق".to_string()),
        );
        cat.insert(
            MessageId::new("spell.change_all_hint"),
            LocalizedMessage::Simple("تغيير الكل إلى {replacement}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignore"),
            LocalizedMessage::Simple("تجاهل".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_word"),
            LocalizedMessage::Simple("إضافة إلى القاموس".to_string()),
        );
        cat.insert(
            MessageId::new("spell.no_suggestions"),
            LocalizedMessage::Simple("لا توجد اقتراحات".to_string()),
        );
        cat.insert(
            MessageId::new("spell.footer"),
            LocalizedMessage::Simple("يعمل التدقيق الإملائي محلياً ولا يرفع نصك أبداً.".to_string()),
        );
        cat.insert(
            MessageId::new("spell.folder_cancelled"),
            LocalizedMessage::Simple("أُلغي اختيار المجلد".to_string()),
        );
        cat.insert(
            MessageId::new("spell.binary_cancelled"),
            LocalizedMessage::Simple("أُلغي اختيار الملف".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignore_all"),
            LocalizedMessage::Simple("تجاهل الكل".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_name"),
            LocalizedMessage::Simple("إضافة إلى الأسماء".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undo"),
            LocalizedMessage::Simple("تراجع".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undone"),
            LocalizedMessage::Simple("تم التراجع: {action}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.nothing_to_undo"),
            LocalizedMessage::Simple("لا يوجد ما يمكن التراجع عنه".to_string()),
        );
        cat.insert(
            MessageId::new("spell.undo_error"),
            LocalizedMessage::Simple("تعذّر التراجع: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.ignored_all"),
            LocalizedMessage::Simple("تم تجاهل جميع ظهور {word}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.added_name"),
            LocalizedMessage::Simple("أُضيفت {word} إلى قائمة الأسماء".to_string()),
        );
        cat.insert(
            MessageId::new("spell.add_name_error"),
            LocalizedMessage::Simple("تعذّرت إضافة الاسم: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.remember_use_always"),
            LocalizedMessage::Simple("تذكّر قائمة الاستخدام الدائم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_title"),
            LocalizedMessage::Simple("الاستخدام الدائم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_empty"),
            LocalizedMessage::Simple("لا توجد أزواج استخدام دائم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_from_placeholder"),
            LocalizedMessage::Simple("الكلمة الخاطئة".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_to_placeholder"),
            LocalizedMessage::Simple("البديل".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_add"),
            LocalizedMessage::Simple("إضافة زوج".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_remove"),
            LocalizedMessage::Simple("إزالة".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_added"),
            LocalizedMessage::Simple("أُضيف زوج الاستخدام الدائم {from} -> {to}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_removed"),
            LocalizedMessage::Simple("أُزيل زوج الاستخدام الدائم {from}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_invalid"),
            LocalizedMessage::Simple("أدخل الكلمة الخاطئة والبديل معاً".to_string()),
        );
        cat.insert(
            MessageId::new("spell.use_always_error"),
            LocalizedMessage::Simple("تعذّر تحديث قائمة الاستخدام الدائم: {error}".to_string()),
        );
        cat.insert(
            MessageId::new("spell.clean_after_replacements"),
            LocalizedMessage::Simple(
                "لا توجد أخطاء إملائية متبقية؛ طُبّقت {count} عملية استبدال دائم".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.found_after_replacements"),
            LocalizedMessage::Simple(
                "عدد مشكلات الإملاء: {count} (طُبّقت {replacements} عملية استبدال دائم)".to_string(),
            ),
        );
        cat.insert(
            MessageId::new("spell.error.remove_dictionary"),
            LocalizedMessage::Simple("تعذّرت إزالة كلمة قاموس المستخدم".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.names"),
            LocalizedMessage::Simple("تعذّر تحديث قائمة الأسماء".to_string()),
        );
        cat.insert(
            MessageId::new("spell.error.use_always"),
            LocalizedMessage::Simple("تعذّر تحديث قائمة الاستخدام الدائم".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.spell_folder"),
            LocalizedMessage::Simple("اختر مجلد القاموس".to_string()),
        );
        cat.insert(
            MessageId::new("dialog.spell_binary"),
            LocalizedMessage::Simple("اختر ملف خلفية التدقيق".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_spell"),
            LocalizedMessage::Simple("تعذّر تشغيل مهمة التدقيق الإملائي".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_update"),
            LocalizedMessage::Simple("تعذّر تشغيل مهمة التحقق من التحديث".to_string()),
        );
        cat.insert(
            MessageId::new("error.task_update_download"),
            LocalizedMessage::Simple("تعذّر تشغيل مهمة تنزيل التحديث".to_string()),
        );

        cat
    }
}

impl Default for Localization {
    fn default() -> Self {
        Self::new()
    }
}

/// A convenience macro for getting localized messages.
///
/// Usage: `t!("message.id")` or `t!("message.id", ("key", "value"))`
#[macro_export]
macro_rules! t {
    ($id:expr) => {
        $crate::locale::Localization::new().t(&$crate::locale::MessageId::new($id))
    };
    ($id:expr, $($key:expr => $value:expr),+ $(,)?) => {
        $crate::locale::Localization::new().t_with(&$crate::locale::MessageId::new($id), &[$(($key, $value)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_catalogue_has_all_required_messages() {
        let loc = Localization::new();
        let required = vec![
            MessageId::new("menu.file"),
            MessageId::new("status.ready"),
            MessageId::new("toolbar.paragraphs"),
        ];
        let missing = loc
            .catalogues
            .get(&Language::En)
            .unwrap()
            .validate_completeness(&required);
        assert!(
            missing.is_empty(),
            "Missing English messages: {:?}",
            missing
        );
    }

    #[test]
    fn arabic_catalogue_has_all_required_messages() {
        let loc = Localization::new();
        let required = vec![
            MessageId::new("menu.file"),
            MessageId::new("status.ready"),
            MessageId::new("toolbar.paragraphs"),
        ];
        let missing = loc
            .catalogues
            .get(&Language::Ar)
            .unwrap()
            .validate_completeness(&required);
        assert!(missing.is_empty(), "Missing Arabic messages: {:?}", missing);
    }

    #[test]
    fn english_plural_forms_work() {
        let loc = Localization::new();
        // zero
        assert_eq!(
            loc.t_for(
                Language::En,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "0")]
            ),
            "0 paragraphs"
        );
        // one
        assert_eq!(
            loc.t_for(
                Language::En,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "1")]
            ),
            "1 paragraph"
        );
        // other
        assert_eq!(
            loc.t_for(
                Language::En,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "5")]
            ),
            "5 paragraphs"
        );
    }

    #[test]
    fn arabic_plural_forms_work() {
        let loc = Localization::new();
        // zero
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "0")]
            ),
            "0 فقرات"
        );
        // one
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "1")]
            ),
            "فقرة واحدة"
        );
        // two
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "2")]
            ),
            "فقراتان"
        );
        // few (3-10)
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "3")]
            ),
            "3 فقرات"
        );
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "10")]
            ),
            "10 فقرات"
        );
        // many (11-99)
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "11")]
            ),
            "11 فقرة"
        );
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "99")]
            ),
            "99 فقرة"
        );
        // other (100+)
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("toolbar.paragraphs"),
                &[("count", "100")]
            ),
            "100 فقرة"
        );
    }

    #[test]
    fn parameter_substitution_works() {
        let loc = Localization::new();
        let result = loc.t_for(
            Language::En,
            &MessageId::new("status.opened"),
            &[
                ("path", "/test/file.srt"),
                ("count", "42"),
                ("format", "SubRip"),
            ],
        );
        assert_eq!(result, "Opened /test/file.srt — 42 paragraphs, SubRip");
    }

    #[test]
    fn language_is_rtl() {
        assert!(Language::Ar.is_rtl());
        assert!(!Language::En.is_rtl());
    }

    #[test]
    fn language_parsing() {
        assert_eq!(Language::parse("en"), Some(Language::En));
        assert_eq!(Language::parse("en-US"), Some(Language::En));
        assert_eq!(Language::parse("ar"), Some(Language::Ar));
        assert_eq!(Language::parse("ar-SA"), Some(Language::Ar));
        assert_eq!(Language::parse("fr"), None);
    }

    #[test]
    fn language_parsing_uses_the_primary_subtag_only() {
        assert_eq!(Language::parse("EN_gb"), Some(Language::En));
        assert_eq!(Language::parse("ar_EG"), Some(Language::Ar));
        assert_eq!(
            Language::parse("arn"),
            None,
            "Mapudungun is not Arabic despite the ar prefix"
        );
        assert_eq!(Language::parse("arp"), None, "Arapaho is not Arabic");
        assert_eq!(Language::parse("english"), None);
    }

    #[test]
    fn validation_strategies_translated() {
        let loc = Localization::new();
        assert_eq!(
            loc.t_for(
                Language::En,
                &MessageId::new("validation.strategy.all"),
                &[]
            ),
            "All characters"
        );
        assert_eq!(
            loc.t_for(
                Language::Ar,
                &MessageId::new("validation.strategy.all"),
                &[]
            ),
            "جميع الأحرف"
        );
    }

    #[test]
    fn no_unused_message_ids() {
        let loc = Localization::new();
        // Every id either catalogue defines must be reachable from the other,
        // and neither may define an id the other leaves out.
        let english: Vec<MessageId> = {
            let catalogue = loc.catalogues.get(&Language::En).unwrap();
            catalogue
                .messages
                .keys()
                .map(|k| MessageId::from_string(k.clone()))
                .collect()
        };
        let arabic: Vec<MessageId> = {
            let catalogue = loc.catalogues.get(&Language::Ar).unwrap();
            catalogue
                .messages
                .keys()
                .map(|k| MessageId::from_string(k.clone()))
                .collect()
        };
        // `validate_all_languages` only reports a language when it is missing
        // an id, so an empty result means both catalogues are complete.
        assert!(
            loc.validate_all_languages(&english).is_empty(),
            "Arabic is missing an English id: {:?}",
            loc.validate_all_languages(&english)
        );
        assert!(
            loc.validate_all_languages(&arabic).is_empty(),
            "English is missing an Arabic id: {:?}",
            loc.validate_all_languages(&arabic)
        );
        // Nothing is defined without a caller referencing it.
        assert!(loc.find_unused_ids(&english).is_empty());
    }

    /// A message added to one language but not the other is a localization
    /// hole: the fallback hides it in release builds and panics in tests. This
    /// asserts the key sets before either can happen.
    #[test]
    fn english_and_arabic_catalogues_have_identical_key_sets() {
        let loc = Localization::new();
        let english = loc.catalogue(Language::En).unwrap().ids();
        let arabic = loc.catalogue(Language::Ar).unwrap().ids();
        assert_eq!(
            english, arabic,
            "every message id must be translated in both languages"
        );

        // The keyboard-only pass added panel actions; their labels must be
        // localized in both languages, not just present as identical keys.
        for id in [
            "shortcut.batch",
            "shortcut.preferences",
            "shortcut.close_panel",
        ] {
            let id = MessageId::new(id);
            assert!(english.contains(&id), "{id} is missing from English");
            assert!(
                !loc.t_for(Language::Ar, &id, &[]).is_empty(),
                "{id} renders empty in Arabic"
            );
        }
    }

    /// The message IDs the wave-8 catalogue slice adds.
    fn wave8_message_ids() -> Vec<MessageId> {
        [
            "editor.text_placeholder",
            "editor.time_placeholder",
            "media.analysing_path",
            "media.sync.ignored_note",
            "media.sync.truncated_note",
            "burn.exporting_path",
            "ocr.image_loaded",
            "ocr.recognising_path",
            "ocr.result",
            "ocr.result_no_text",
            "ocr.panel_hint",
            "ocr.run_first_insert",
            "ocr.video.reading_path",
            "ocr.video.panel_hint",
            "ai.already_running",
            "prefs.shortcut_placeholder",
            "sync.failed",
            "translation.running",
            "translation.failed",
            "translation.not_started",
            "recent.save_failed",
        ]
        .into_iter()
        .map(MessageId::new)
        .collect()
    }

    #[test]
    fn wave8_messages_render_in_both_languages() {
        let loc = Localization::new();
        // A superset of every placeholder the wave-8 templates reference;
        // `format` ignores parameters a template does not use.
        let params = [
            ("path", "media/video.mp4"),
            ("error", "device busy"),
            ("name", "clip"),
            ("summary", "12 cues"),
            ("scope", "selection"),
            ("target", "ar"),
        ];
        for id in wave8_message_ids() {
            for lang in Language::ALL {
                let rendered = loc.t_for(*lang, &id, &params);
                assert!(!rendered.is_empty(), "{id} renders empty in {lang}");
                assert!(
                    !rendered.contains('{') && !rendered.contains('}'),
                    "{id} left a placeholder unsubstituted in {lang}: {rendered}"
                );
            }
        }
    }

    #[test]
    fn every_message_keeps_placeholder_parity_across_languages() {
        let loc = Localization::new();
        let english = loc.catalogue(Language::En).unwrap();
        let arabic = loc.catalogue(Language::Ar).unwrap();
        for id in english.ids() {
            let english_message = english.get(&id).expect("id came from this catalogue");
            let arabic_message = arabic
                .get(&id)
                .unwrap_or_else(|| panic!("the arabic catalogue is missing {id}"));
            assert_eq!(
                english_message.placeholders(),
                arabic_message.placeholders(),
                "placeholder mismatch for {id}"
            );
        }
    }

    #[test]
    fn sync_result_notes_keep_their_leading_space() {
        let loc = Localization::new();
        for lang in Language::ALL {
            for id in ["media.sync.ignored_note", "media.sync.truncated_note"] {
                let message = loc
                    .catalogue(*lang)
                    .unwrap()
                    .get(&MessageId::new(id))
                    .unwrap_or_else(|| panic!("{lang} is missing {id}"));
                match message {
                    LocalizedMessage::Simple(template) => assert!(
                        template.starts_with(' '),
                        "{id} must carry its own leading space in {lang}"
                    ),
                    LocalizedMessage::Plural { .. } => {
                        panic!("{id} must stay a simple message in {lang}")
                    }
                }
            }
        }
        // `media.sync.result_details` appends both notes verbatim after
        // "ignored.", so the composed line must join them with single spaces.
        let ignored_note = loc.t_for(
            Language::En,
            &MessageId::new("media.sync.ignored_note"),
            &[],
        );
        let truncated_note = loc.t_for(
            Language::En,
            &MessageId::new("media.sync.truncated_note"),
            &[],
        );
        let details = loc.t_for(
            Language::En,
            &MessageId::new("media.sync.result_details"),
            &[
                ("cues", "3"),
                ("ignored", "1"),
                ("ignored_note", ignored_note.as_str()),
                ("truncated_note", truncated_note.as_str()),
            ],
        );
        assert!(details.contains("1 ignored. Ignored cues are invalid"));
        assert!(details.ends_with("only up to its 12-hour cap."));
    }

    #[test]
    fn catalogue_source_defines_no_duplicate_ids() {
        let source = include_str!("locale.rs");
        // Only the two catalogue constructors are scanned: this test module
        // spells MessageId::new itself, and counting those occurrences would
        // be a false positive.
        let english_start = source
            .find("fn english_catalogue()")
            .expect("english_catalogue in source");
        let arabic_start = source
            .find("fn arabic_catalogue()")
            .expect("arabic_catalogue in source");
        let catalogue_end = source
            .find("impl Default for Localization")
            .expect("Default impl after the catalogues");
        assert!(english_start < arabic_start && arabic_start < catalogue_end);

        for (language, region) in [
            ("english", &source[english_start..arabic_start]),
            ("arabic", &source[arabic_start..catalogue_end]),
        ] {
            let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
            let needle = "MessageId::new(\"";
            let mut rest = region;
            while let Some(hit) = rest.find(needle) {
                rest = &rest[hit + needle.len()..];
                let end = rest.find('"').expect("closed id literal");
                let id = &rest[..end];
                assert!(
                    seen.insert(id),
                    "the {language} catalogue source defines {id} twice"
                );
                rest = &rest[end + 1..];
            }
        }
    }
}
