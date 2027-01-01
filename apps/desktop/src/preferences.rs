//! Persisted editor preferences: theme, autosave cadence and shortcuts.
//!
//! The file is a small JSON sidecar in the platform configuration directory.
//! A missing or corrupt file yields the defaults; an unreadable shortcut or an
//! autosave interval out of range is repaired on load rather than disabling
//! the editor.
//!
//! # Limits
//!
//! - Shortcuts are one key with the platform command, shift and alt
//!   modifiers. Function keys and multi-key chords are not supported. Bare
//!   Escape is a fixed dismiss alias, not an editable shortcut.
//! - The autosave interval is bounded to 10..=3600 seconds.
//! - Only the actions in [`ACTIONS`] are configurable.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use subtitle_engine::validation::{CharacterCountStrategy, ValidationRules};

use crate::fsutil::{MAX_SIDECAR_BYTES, read_capped, write_atomic};
use crate::recent::config_dir;

/// The shortest accepted autosave interval.
pub const MIN_AUTOSAVE_SECS: u64 = 10;
/// The longest accepted autosave interval.
pub const MAX_AUTOSAVE_SECS: u64 = 3600;
/// The default autosave interval.
pub const DEFAULT_AUTOSAVE_SECS: u64 = 60;

/// Every action whose key binding can be changed, with its panel label.
pub const ACTIONS: &[(&str, &str)] = &[
    ("new", "New document"),
    ("open", "Open"),
    ("save", "Save"),
    ("save-as", "Save as"),
    ("undo", "Undo"),
    ("redo", "Redo"),
    ("find", "Find next"),
    ("batch", "Batch converter"),
    ("preferences", "Preferences"),
    ("close-panel", "Close panel"),
];

/// One parsed key binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shortcut {
    /// The platform command modifier (`Ctrl` or `⌘`).
    pub command: bool,
    /// Shift.
    pub shift: bool,
    /// Alt/Option.
    pub alt: bool,
    /// One ASCII letter or digit, lower-cased.
    pub key: char,
}

impl Shortcut {
    /// Whether a key press is exactly this binding.
    pub fn matches(&self, modifiers: iced::keyboard::Modifiers, key: &iced::keyboard::Key) -> bool {
        let iced::keyboard::Key::Character(character) = key.as_ref() else {
            return false;
        };
        let mut characters = character.chars();
        let Some(pressed) = characters.next() else {
            return false;
        };
        if characters.next().is_some() || !pressed.is_ascii_alphanumeric() {
            return false;
        }
        pressed.eq_ignore_ascii_case(&self.key)
            && modifiers.command() == self.command
            && modifiers.shift() == self.shift
            && modifiers.alt() == self.alt
    }

    /// The canonical text form, for the panel and the JSON file.
    pub fn to_spec(self) -> String {
        let mut parts = Vec::new();
        if self.command {
            parts.push("Cmd".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        parts.push(self.key.to_ascii_uppercase().to_string());
        parts.join("+")
    }
}

/// Parse a binding such as `Cmd+Shift+S`, `Ctrl+S` or `Alt+1`.
///
/// Modifier names are case-insensitive; `Cmd`, `Command` and `Ctrl` all mean
/// the platform command modifier. A binding needs at least the command or alt
/// modifier so a plain letter cannot become a global shortcut. The key must be
/// one ASCII letter or digit.
pub fn parse_shortcut(spec: &str) -> Result<Shortcut, String> {
    let mut command = false;
    let mut shift = false;
    let mut alt = false;
    let mut key = None;
    let tokens: Vec<&str> = spec
        .split('+')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err("enter a shortcut such as Cmd+Shift+S".to_string());
    }
    for (index, token) in tokens.iter().enumerate() {
        let lower = token.to_ascii_lowercase();
        if index + 1 == tokens.len() {
            let mut characters = token.chars();
            let Some(character) = characters.next() else {
                return Err("the shortcut has no key".to_string());
            };
            if characters.next().is_some() || !character.is_ascii_alphanumeric() {
                return Err(format!(
                    "\"{token}\" must be one letter or digit, not a key name"
                ));
            }
            key = Some(character.to_ascii_lowercase());
        } else {
            match lower.as_str() {
                "cmd" | "command" | "ctrl" | "control" => {
                    if command {
                        return Err("the command modifier is repeated".to_string());
                    }
                    command = true;
                }
                "shift" => {
                    if shift {
                        return Err("Shift is repeated".to_string());
                    }
                    shift = true;
                }
                "alt" | "option" => {
                    if alt {
                        return Err("Alt is repeated".to_string());
                    }
                    alt = true;
                }
                _ => return Err(format!("\"{token}\" is not a modifier")),
            }
        }
    }
    let key = key.ok_or_else(|| "the shortcut has no key".to_string())?;
    if !command && !alt {
        return Err("include Cmd or Alt so a plain letter never triggers an action".to_string());
    }
    Ok(Shortcut {
        command,
        shift,
        alt,
        key,
    })
}

/// Whether a key press is the fixed "dismiss the open panel" alias.
///
/// Escape cannot be stored in [`Shortcut`]: that grammar accepts exactly one
/// ASCII letter or digit, so a named key would be rejected. Escape is therefore
/// a fixed alias for the configurable `close-panel` action. A modifier-held
/// Escape is not a dismiss, so it cannot steal another binding by accident.
pub fn is_dismiss_key(modifiers: iced::keyboard::Modifiers, key: &iced::keyboard::Key) -> bool {
    matches!(
        key.as_ref(),
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
    ) && !modifiers.command()
        && !modifiers.shift()
        && !modifiers.alt()
}

/// The timing and text thresholds stored with the editor preferences.
///
/// Integers keep the JSON readable and the panel honest; the engine converts
/// them to its floating-point rules. The strategy is stored under its C#
/// class name, so the same file can be understood by the original application.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ValidationSettings {
    /// The C# character-count strategy class name.
    pub character_count: String,
    /// Maximum reading speed in characters per second.
    pub max_characters_per_second: u32,
    /// Maximum counted characters on one line.
    pub max_line_length: u32,
    /// Maximum lines in one cue.
    pub max_lines: u32,
    /// Minimum cue duration in milliseconds.
    pub min_duration_ms: u64,
    /// Maximum cue duration in milliseconds.
    pub max_duration_ms: u64,
    /// Minimum gap between cues in milliseconds.
    pub min_gap_ms: u64,
}

impl Default for ValidationSettings {
    fn default() -> Self {
        let rules = ValidationRules::default();
        Self {
            character_count: rules.character_count.name().to_string(),
            max_characters_per_second: rules.max_characters_per_second as u32,
            max_line_length: rules.max_line_length as u32,
            max_lines: rules.max_lines as u32,
            min_duration_ms: rules.min_duration_ms as u64,
            max_duration_ms: rules.max_duration_ms as u64,
            min_gap_ms: rules.min_gap_ms as u64,
        }
    }
}

/// The raw validation panel fields, before they are parsed.
///
/// Keeping the six text fields together gives [`ValidationSettings::parse`]
/// one argument to validate instead of a row of indistinguishable strings.
#[derive(Clone, Copy, Debug)]
pub struct ValidationFields<'a> {
    /// Maximum reading speed in characters per second.
    pub max_characters_per_second: &'a str,
    /// Maximum counted characters on one line.
    pub max_line_length: &'a str,
    /// Maximum lines in one cue.
    pub max_lines: &'a str,
    /// Minimum cue duration in milliseconds.
    pub min_duration_ms: &'a str,
    /// Maximum cue duration in milliseconds.
    pub max_duration_ms: &'a str,
    /// Minimum gap between cues in milliseconds.
    pub min_gap_ms: &'a str,
}

impl ValidationSettings {
    /// The selected strategy.
    pub fn strategy(&self) -> CharacterCountStrategy {
        CharacterCountStrategy::from_name(&self.character_count)
    }

    /// Convert the stored integers into engine rules.
    pub fn rules(&self, ignore_assa_comment_blocks: bool) -> ValidationRules {
        ValidationRules {
            max_characters_per_second: self.max_characters_per_second as f64,
            max_line_length: self.max_line_length as f64,
            max_lines: self.max_lines as usize,
            min_duration_ms: self.min_duration_ms as f64,
            max_duration_ms: self.max_duration_ms as f64,
            min_gap_ms: self.min_gap_ms as f64,
            character_count: self.strategy(),
            ignore_assa_comment_blocks,
        }
    }

    /// Repair a stored set: clamp ranges, canonicalize the strategy and put the
    /// duration bounds in order. A malformed file must not break validation.
    pub fn sanitized(mut self) -> Self {
        self.character_count = self.strategy().name().to_string();
        self.max_characters_per_second = self
            .max_characters_per_second
            .clamp(1, MAX_CHARACTERS_PER_SECOND);
        self.max_line_length = self.max_line_length.clamp(1, MAX_LINE_LENGTH);
        self.max_lines = self.max_lines.clamp(1, MAX_LINES);
        self.min_duration_ms = self.min_duration_ms.clamp(MIN_DURATION_MS, MAX_DURATION_MS);
        self.max_duration_ms = self.max_duration_ms.clamp(MIN_DURATION_MS, MAX_DURATION_MS);
        if self.max_duration_ms < self.min_duration_ms {
            self.max_duration_ms = self.min_duration_ms;
        }
        self.min_gap_ms = self.min_gap_ms.min(MAX_GAP_MS);
        self
    }

    /// Build a complete set from panel fields, rejecting anything out of range.
    ///
    /// Unlike [`Self::sanitized`], this returns an error so a typo in the panel
    /// is reported instead of silently clamped.
    pub fn parse(
        strategy: CharacterCountStrategy,
        fields: &ValidationFields<'_>,
    ) -> Result<Self, String> {
        let max_characters_per_second = parse_bounded(
            fields.max_characters_per_second,
            "characters per second",
            1,
            MAX_CHARACTERS_PER_SECOND as u64,
        )? as u32;
        let max_line_length = parse_bounded(
            fields.max_line_length,
            "characters per line",
            1,
            MAX_LINE_LENGTH as u64,
        )? as u32;
        let max_lines =
            parse_bounded(fields.max_lines, "lines per cue", 1, MAX_LINES as u64)? as u32;
        let min_duration_ms = parse_bounded(
            fields.min_duration_ms,
            "minimum duration",
            MIN_DURATION_MS,
            MAX_DURATION_MS,
        )?;
        let max_duration_ms = parse_bounded(
            fields.max_duration_ms,
            "maximum duration",
            MIN_DURATION_MS,
            MAX_DURATION_MS,
        )?;
        if max_duration_ms < min_duration_ms {
            return Err("the maximum duration must not be shorter than the minimum".to_string());
        }
        let min_gap_ms = parse_bounded(fields.min_gap_ms, "minimum gap", 0, MAX_GAP_MS)?;
        Ok(Self {
            character_count: strategy.name().to_string(),
            max_characters_per_second,
            max_line_length,
            max_lines,
            min_duration_ms,
            max_duration_ms,
            min_gap_ms,
        })
    }
}

/// The largest accepted reading speed.
pub const MAX_CHARACTERS_PER_SECOND: u32 = 200;
/// The largest accepted line length.
pub const MAX_LINE_LENGTH: u32 = 500;
/// The largest accepted line count for one cue.
pub const MAX_LINES: u32 = 10;
/// The shortest accepted cue duration.
pub const MIN_DURATION_MS: u64 = 100;
/// The longest accepted cue duration.
pub const MAX_DURATION_MS: u64 = 60_000;
/// The largest accepted gap between cues.
pub const MAX_GAP_MS: u64 = 10_000;

fn parse_bounded(value: &str, label: &str, minimum: u64, maximum: u64) -> Result<u64, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("enter the {label}"));
    }
    let parsed = trimmed
        .parse::<u64>()
        .map_err(|_| format!("{label} must be a whole number"))?;
    if parsed < minimum || parsed > maximum {
        return Err(format!(
            "the {label} must be between {minimum} and {maximum}"
        ));
    }
    Ok(parsed)
}

/// The disclosure policy version the current acknowledgement carries.
///
/// Bump it when the disclosure text or the data-handling rules change: an
/// acknowledgement recorded under an older version no longer counts, so the
/// user is asked again rather than sending cue text on a decision they made
/// about a different policy.
pub const DISCLOSURE_POLICY_VERSION: u32 = 1;

/// The editor preferences stored in `preferences.json`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Use the dark theme.
    pub dark: bool,
    /// Seconds between autosave snapshots.
    pub autosave_secs: u64,
    /// Action id to shortcut text. Unknown actions and invalid specs are
    /// dropped on load.
    pub shortcuts: BTreeMap<String, String>,
    /// UI language (en or ar).
    pub language: String,
    /// Which translation backend the AI panel runs.
    pub ai_provider: TranslationProviderKind,
    /// OpenAI-compatible base URL for the AI panel.
    pub ai_endpoint: String,
    /// Chat model used by the AI panel.
    pub ai_model: String,
    /// `llama-completion` executable or command name for local translation;
    /// empty resolves the environment variable and `PATH`.
    pub ai_llama_binary: String,
    /// Local GGUF model path; empty resolves `SUBTITLE_RUST_LLAMA_MODEL`.
    pub ai_llama_model: String,
    /// Environment variable that holds the bearer token, never the token.
    pub ai_credential_env: String,
    /// Source language, or `auto`.
    pub ai_source: String,
    /// Target language.
    pub ai_target: String,
    /// Whether the user allows a remote endpoint.
    pub ai_cloud_consent: bool,
    /// Whether the user acknowledged the remote provider's data-handling
    /// disclosure. Separate from the consent above and persisted separately:
    /// the consent says the translation category may use a remote provider,
    /// and the acknowledgement says the user read what that provider does
    /// with cue text.
    pub ai_disclosure_acknowledged: bool,
    /// The provider identity the acknowledgement named.
    ///
    /// An acknowledgement belongs to one provider: pointing the panel at a
    /// different endpoint needs a new one, because the disclosure that was
    /// read described a different recipient.
    pub ai_disclosure_provider: String,
    /// The policy version the acknowledgement carried. A version older than
    /// [`DISCLOSURE_POLICY_VERSION`] no longer counts.
    pub ai_disclosure_policy_version: u32,
    /// Whether the offline gate refuses every outbound request.
    ///
    /// Defaults on and is stronger than the consent above: with it on nothing
    /// leaves the machine, whatever the consent checkbox says.
    pub offline_mode: bool,
    /// Where a bearer token is resolved from.
    pub credential_source: CredentialSourceKind,
    /// Timing and text thresholds and the character-count strategy.
    pub validation: ValidationSettings,
    /// The batch converter's last output folder, as typed.
    pub batch_output_dir: String,
    /// The batch converter's last target format spec; empty keeps each file's
    /// format.
    pub batch_target: String,
    /// Whether a batch run may replace existing outputs.
    pub batch_overwrite: bool,
    /// The signed update manifest URL, as typed.
    pub update_manifest_url: String,
    /// The release channel the update center accepts (stable, beta or nightly).
    pub update_channel: String,
    /// The base64 Ed25519 public key used as the update trust anchor.
    pub update_trust_anchor: String,
    /// Spell-check language code (for example en_US).
    pub spell_language: String,
    /// Spell-check dictionary folder; empty uses the backend default.
    pub spell_dictionary_folder: String,
    /// Spell-check backend binary; empty resolves one on PATH.
    pub spell_binary: String,
    /// Whether "change all" pairs are written to `<language>_UseAlways.xml`.
    pub spell_remember_use_always: bool,
}

/// Where the AI panel runs its translation.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TranslationProviderKind {
    /// An OpenAI-compatible endpoint behind the privacy gate.
    #[default]
    Cloud,
    /// A local `llama-completion` process with a local GGUF model.
    Local,
}

/// Where the AI panel resolves a bearer token from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialSourceKind {
    /// The named environment variable, read per call.
    Environment,
    /// The OS credential store, under the reference name.
    Keyring,
}

impl std::fmt::Display for CredentialSourceKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Environment => write!(formatter, "Environment variable"),
            Self::Keyring => write!(formatter, "OS credential store"),
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: true,
            autosave_secs: DEFAULT_AUTOSAVE_SECS,
            shortcuts: ACTIONS
                .iter()
                .filter_map(|(action, _)| {
                    default_shortcut(action)
                        .map(|shortcut| (action.to_string(), shortcut.to_spec()))
                })
                .collect(),
            language: "en".to_string(),
            ai_provider: TranslationProviderKind::Cloud,
            ai_endpoint: String::new(),
            ai_model: "gpt-4o-mini".to_string(),
            ai_llama_binary: String::new(),
            ai_llama_model: String::new(),
            ai_credential_env: "SUBTITLE_RUST_AI_API_KEY".to_string(),
            ai_source: "auto".to_string(),
            ai_target: "ar".to_string(),
            ai_cloud_consent: false,
            ai_disclosure_acknowledged: false,
            ai_disclosure_provider: String::new(),
            ai_disclosure_policy_version: 0,
            offline_mode: true,
            credential_source: CredentialSourceKind::Environment,
            validation: ValidationSettings::default(),
            batch_output_dir: String::new(),
            batch_target: String::new(),
            batch_overwrite: false,
            update_manifest_url: String::new(),
            update_channel: "stable".to_string(),
            update_trust_anchor: String::new(),
            spell_language: "en_US".to_string(),
            spell_dictionary_folder: String::new(),
            spell_binary: String::new(),
            spell_remember_use_always: true,
        }
    }
}

impl Preferences {
    /// Read the file, repairing anything that would break the editor.
    ///
    /// A missing, oversized or malformed file returns the defaults. Known
    /// actions missing from the file regain their default binding; unknown
    /// actions and invalid specs are discarded.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = read_capped(path, MAX_SIDECAR_BYTES) else {
            return Self::default();
        };
        let Ok(stored) = serde_json::from_slice::<Self>(&bytes) else {
            return Self::default();
        };
        stored.sanitized()
    }

    /// Write the preferences through an atomic rename.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        write_atomic(path, &bytes)
    }

    /// Clamp the interval, keep only known actions with valid specs, and fill
    /// in defaults for actions the file omitted.
    pub fn sanitized(mut self) -> Self {
        self.autosave_secs = self
            .autosave_secs
            .clamp(MIN_AUTOSAVE_SECS, MAX_AUTOSAVE_SECS);
        let known: BTreeMap<&str, &str> = ACTIONS.iter().copied().collect();
        self.shortcuts.retain(|action, spec| {
            known.contains_key(action.as_str()) && parse_shortcut(spec).is_ok()
        });
        for (action, _) in ACTIONS {
            self.shortcuts.entry(action.to_string()).or_insert_with(|| {
                default_shortcut(action)
                    .expect("every action has a default")
                    .to_spec()
            });
        }
        if Self::has_duplicate_bindings(&self.shortcuts) {
            // `action_for` resolves a collision by taking the first action in
            // ACTIONS order, which would silently shadow an edited command.
            // A corrupt file falls back to the complete unique default set.
            self.shortcuts = ACTIONS
                .iter()
                .filter_map(|(action, _)| {
                    default_shortcut(action)
                        .map(|shortcut| (action.to_string(), shortcut.to_spec()))
                })
                .collect();
        }
        // Language: validate it's a supported code, default to English
        self.language = self.language.trim().to_ascii_lowercase();
        if self.language != "en" && self.language != "ar" {
            self.language = "en".to_string();
        }
        self.ai_endpoint = self.ai_endpoint.trim().to_string();
        if !self.ai_endpoint.is_empty() && !valid_endpoint(&self.ai_endpoint) {
            self.ai_endpoint.clear();
        }
        self.ai_model = self.ai_model.trim().to_string();
        if self.ai_model.is_empty() {
            self.ai_model = "gpt-4o-mini".to_string();
        }
        self.ai_llama_binary = self.ai_llama_binary.trim().to_string();
        self.ai_llama_model = self.ai_llama_model.trim().to_string();
        self.ai_credential_env = self.ai_credential_env.trim().to_string();
        self.ai_source = self.ai_source.trim().to_string();
        if self.ai_source.is_empty() {
            self.ai_source = "auto".to_string();
        }
        self.ai_target = self.ai_target.trim().to_string();
        if self.ai_target.is_empty() {
            self.ai_target = "ar".to_string();
        }
        self.ai_disclosure_provider = self.ai_disclosure_provider.trim().to_string();
        self.validation = self.validation.sanitized();
        self.batch_output_dir = self.batch_output_dir.trim().to_string();
        self.batch_target = self.batch_target.trim().to_string();
        self.update_manifest_url = self.update_manifest_url.trim().to_string();
        self.update_channel = updater::Channel::parse(&self.update_channel)
            .unwrap_or(updater::Channel::Stable)
            .as_str()
            .to_string();
        self.update_trust_anchor = self.update_trust_anchor.trim().to_string();
        self.spell_language = self.spell_language.trim().to_string();
        if self.spell_language.is_empty() {
            self.spell_language = "en_US".to_string();
        }
        self.spell_dictionary_folder = self.spell_dictionary_folder.trim().to_string();
        self.spell_binary = self.spell_binary.trim().to_string();
        self
    }

    /// Whether two actions ended up with the same parsed binding.
    fn has_duplicate_bindings(shortcuts: &BTreeMap<String, String>) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        ACTIONS.iter().any(|(action, _)| {
            shortcuts
                .get(*action)
                .and_then(|spec| parse_shortcut(spec).ok())
                .is_some_and(|shortcut| !seen.insert(shortcut))
        })
    }

    /// Whether the stored disclosure acknowledgement counts for `endpoint`.
    ///
    /// Three things have to hold: the user acknowledged it, the
    /// acknowledgement named this provider, and it carried the current
    /// policy version. A change in any one of them asks the user again,
    /// which is the point: an acknowledgement is a record of a decision,
    /// not a boolean that survives its subject.
    pub fn disclosure_acknowledged_for(&self, endpoint: &str) -> bool {
        let endpoint = endpoint.trim();
        self.ai_disclosure_acknowledged
            && self.ai_disclosure_provider == endpoint
            && self.ai_disclosure_policy_version == DISCLOSURE_POLICY_VERSION
    }

    /// Record the acknowledgement of the provider's data-handling disclosure.
    ///
    /// The acknowledgement names the provider it was made about and the
    /// policy version it was made under, so either a different endpoint or a
    /// newer policy invalidates it.
    pub fn acknowledge_disclosure(&mut self, endpoint: &str) {
        self.ai_disclosure_acknowledged = true;
        self.ai_disclosure_provider = endpoint.trim().to_string();
        self.ai_disclosure_policy_version = DISCLOSURE_POLICY_VERSION;
    }

    /// Build a complete preference set from panel fields, using the default
    /// validation rules.
    ///
    /// This is the test convenience form; the desktop panel calls
    /// [`Self::build_with_validation`] so its edited thresholds are kept.
    #[cfg(test)]
    pub fn build(
        dark: bool,
        autosave_secs: u64,
        specs: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        Self::build_with_validation(dark, autosave_secs, specs, ValidationSettings::default())
    }

    /// Build a complete preference set with explicit validation settings.
    pub fn build_with_validation(
        dark: bool,
        autosave_secs: u64,
        specs: &BTreeMap<String, String>,
        validation: ValidationSettings,
    ) -> Result<Self, String> {
        if !(MIN_AUTOSAVE_SECS..=MAX_AUTOSAVE_SECS).contains(&autosave_secs) {
            return Err(format!(
                "the autosave interval must be between {MIN_AUTOSAVE_SECS} and {MAX_AUTOSAVE_SECS} seconds"
            ));
        }
        let mut shortcuts = BTreeMap::new();
        let mut used: BTreeMap<Shortcut, &str> = BTreeMap::new();
        for (action, label) in ACTIONS {
            let spec = specs
                .get(*action)
                .ok_or_else(|| format!("{label} has no shortcut"))?;
            let parsed = parse_shortcut(spec)?;
            if let Some(other) = used.insert(parsed, action) {
                return Err(format!(
                    "{label} and {} both use {}",
                    ACTIONS
                        .iter()
                        .find(|(known, _)| known == &other)
                        .map(|(_, label)| *label)
                        .unwrap_or(other),
                    parsed.to_spec()
                ));
            }
            shortcuts.insert((*action).to_string(), parsed.to_spec());
        }
        Ok(Self {
            dark,
            autosave_secs,
            shortcuts,
            language: "en".to_string(),
            ai_provider: TranslationProviderKind::Cloud,
            ai_endpoint: String::new(),
            ai_model: "gpt-4o-mini".to_string(),
            ai_llama_binary: String::new(),
            ai_llama_model: String::new(),
            ai_credential_env: "SUBTITLE_RUST_AI_API_KEY".to_string(),
            ai_source: "auto".to_string(),
            ai_target: "ar".to_string(),
            ai_cloud_consent: false,
            ai_disclosure_acknowledged: false,
            ai_disclosure_provider: String::new(),
            ai_disclosure_policy_version: 0,
            offline_mode: true,
            credential_source: CredentialSourceKind::Environment,
            validation: validation.sanitized(),
            batch_output_dir: String::new(),
            batch_target: String::new(),
            batch_overwrite: false,
            update_manifest_url: String::new(),
            update_channel: "stable".to_string(),
            update_trust_anchor: String::new(),
            spell_language: "en_US".to_string(),
            spell_dictionary_folder: String::new(),
            spell_binary: String::new(),
            spell_remember_use_always: true,
        })
    }

    /// The binding for an action, or its default when the stored text is not
    /// valid (which `sanitized` should already have prevented).
    pub fn shortcut(&self, action: &str) -> Option<Shortcut> {
        self.shortcuts
            .get(action)
            .and_then(|spec| parse_shortcut(spec).ok())
            .or_else(|| default_shortcut(action))
    }

    /// The action that a key press triggers.
    ///
    /// `Cmd+Y` stays a redo alias even when redo is rebound, because Windows
    /// editors teach it; every other binding is exactly what is configured.
    pub fn action_for(
        &self,
        modifiers: iced::keyboard::Modifiers,
        key: iced::keyboard::Key,
    ) -> Option<&'static str> {
        // Escape is checked before the configurable bindings: it is a named
        // key and can never collide with one of the alphanumeric specs.
        if is_dismiss_key(modifiers, &key) {
            return Some("close-panel");
        }
        for (action, _) in ACTIONS {
            if self
                .shortcut(action)
                .is_some_and(|shortcut| shortcut.matches(modifiers, &key))
            {
                return Some(action);
            }
        }
        if let iced::keyboard::Key::Character(character) = key.as_ref()
            && character.eq_ignore_ascii_case("y")
            && modifiers.command()
            && !modifiers.shift()
            && !modifiers.alt()
            && self
                .shortcut("redo")
                .is_some_and(|redo| redo.to_spec() != "Cmd+Y")
        {
            return Some("redo");
        }
        None
    }
}

/// Whether a stored endpoint is a shape the AI panel can use.
fn valid_endpoint(endpoint: &str) -> bool {
    (endpoint.starts_with("http://") || endpoint.starts_with("https://"))
        && !endpoint.chars().any(char::is_whitespace)
}

/// The default binding for one action.
pub fn default_shortcut(action: &str) -> Option<Shortcut> {
    let (command, shift, alt, key) = match action {
        "new" => (true, false, false, 'n'),
        "open" => (true, false, false, 'o'),
        "save" => (true, false, false, 's'),
        "save-as" => (true, true, false, 's'),
        "undo" => (true, false, false, 'z'),
        "redo" => (true, true, false, 'z'),
        "find" => (true, false, false, 'f'),
        "batch" => (true, false, false, 'b'),
        // Alt+P rather than Cmd+P: Cmd+P is a common user rebind for Save and
        // the default set must not already occupy it.
        "preferences" => (false, false, true, 'p'),
        // `close-panel` also has a fixed bare-Escape alias (see
        // `is_dismiss_key`): the shortcut grammar only accepts one alphanumeric
        // key, so Escape cannot be stored as a user-editable binding.
        "close-panel" => (true, false, false, 'w'),
        _ => return None,
    };
    Some(Shortcut {
        command,
        shift,
        alt,
        key,
    })
}

/// `preferences.json` inside the configuration directory.
pub fn preferences_path() -> Option<PathBuf> {
    config_dir().map(|directory| directory.join("preferences.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{Key, Modifiers};

    fn key(character: &str) -> Key {
        Key::Character(character.into())
    }

    fn validation_fields<'a>(
        cps: &'a str,
        line_length: &'a str,
        lines: &'a str,
        min_duration: &'a str,
        max_duration: &'a str,
        gap: &'a str,
    ) -> ValidationFields<'a> {
        ValidationFields {
            max_characters_per_second: cps,
            max_line_length: line_length,
            max_lines: lines,
            min_duration_ms: min_duration,
            max_duration_ms: max_duration,
            min_gap_ms: gap,
        }
    }

    #[test]
    fn the_defaults_parse_and_match_their_keys() {
        let preferences = Preferences::default();
        assert_eq!(preferences.autosave_secs, DEFAULT_AUTOSAVE_SECS);
        assert!(preferences.dark);
        assert_eq!(preferences.shortcut("save"), parse_shortcut("Cmd+S").ok());
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("s")),
            Some("save")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND | Modifiers::SHIFT, key("s")),
            Some("save-as")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("f")),
            Some("find")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("y")),
            Some("redo"),
            "the Windows redo alias remains"
        );
        assert_eq!(preferences.action_for(Modifiers::COMMAND, key("q")), None);
        assert_eq!(
            preferences.action_for(Modifiers::SHIFT, key("s")),
            None,
            "a bare shifted letter never triggers a command"
        );
    }

    /// The keyboard-only actions are real bindings: they have defaults, they
    /// dispatch, and the panel's duplicate check treats them like any other
    /// action.
    #[test]
    fn panel_actions_have_defaults_and_map_to_their_keys() {
        let preferences = Preferences::default();
        assert_eq!(preferences.shortcut("batch"), parse_shortcut("Cmd+B").ok());
        assert_eq!(
            preferences.shortcut("preferences"),
            parse_shortcut("Alt+P").ok()
        );
        assert_eq!(
            preferences.shortcut("close-panel"),
            parse_shortcut("Cmd+W").ok()
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("b")),
            Some("batch")
        );
        assert_eq!(
            preferences.action_for(Modifiers::ALT, key("p")),
            Some("preferences")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("w")),
            Some("close-panel")
        );

        let specs = preferences.shortcuts.clone();
        assert!(Preferences::build(true, 60, &specs).is_ok());
        let mut conflicting = specs;
        conflicting.insert("batch".to_string(), "Cmd+O".to_string());
        let error =
            Preferences::build(true, 60, &conflicting).expect_err("the duplicate is refused");
        assert!(error.contains("both use Cmd+O"), "{error}");
    }

    #[test]
    fn bare_escape_dismisses_a_panel_but_a_modified_escape_does_not() {
        let escape = Key::Named(iced::keyboard::key::Named::Escape);
        let preferences = Preferences::default();
        assert!(is_dismiss_key(Modifiers::empty(), &escape));
        assert_eq!(
            preferences.action_for(Modifiers::empty(), escape.clone()),
            Some("close-panel")
        );
        assert!(!is_dismiss_key(Modifiers::COMMAND, &escape));
        assert_eq!(preferences.action_for(Modifiers::COMMAND, escape), None);
        assert!(!is_dismiss_key(Modifiers::empty(), &key("w")));
    }

    #[test]
    fn a_binding_needs_a_modifier_and_one_key() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("S").is_err(), "a plain letter is refused");
        assert!(parse_shortcut("Shift+S").is_err());
        assert!(parse_shortcut("Ctrl+Shift+S").is_ok());
        assert!(parse_shortcut("Cmd+Alt+1").is_ok());
        assert!(parse_shortcut("Super+S").is_err());
        assert!(parse_shortcut("Ctrl+F1").is_err());
        assert!(parse_shortcut("Ctrl+SS").is_err());
        assert_eq!(
            parse_shortcut(" ctrl + shift + s ").map(Shortcut::to_spec),
            Ok("Cmd+Shift+S".to_string())
        );
    }

    #[test]
    fn a_rebound_shortcut_replaces_the_old_one() {
        let mut specs: BTreeMap<String, String> = Preferences::default().shortcuts;
        specs.insert("save".to_string(), "Ctrl+P".to_string());
        let preferences = Preferences::build(true, 60, &specs).expect("the binding is valid");
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("p")),
            Some("save")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("s")),
            None,
            "the old binding stopped working"
        );

        specs.remove("find");
        assert!(
            Preferences::build(true, 60, &specs).is_err(),
            "every action must keep a binding"
        );
    }

    #[test]
    fn a_complete_panel_is_validated_before_it_can_be_saved() {
        let mut specs: BTreeMap<String, String> = Preferences::default().shortcuts;
        let preferences = Preferences::build(false, 120, &specs).expect("the defaults are valid");
        assert!(!preferences.dark);
        assert_eq!(preferences.autosave_secs, 120);

        assert!(Preferences::build(true, 0, &specs).is_err());
        assert!(Preferences::build(true, 9999, &specs).is_err());

        specs.insert("save".to_string(), "Cmd+O".to_string());
        let error = Preferences::build(true, 120, &specs).expect_err("the duplicate is refused");
        assert!(error.contains("both use Cmd+O"));

        specs.insert("save".to_string(), "not a shortcut".to_string());
        assert!(Preferences::build(true, 120, &specs).is_err());
    }

    /// The UI language round-trips through disk, and an unknown or padded
    /// code is coerced to English rather than trusted.
    #[test]
    fn the_ui_language_round_trips_and_an_unknown_code_falls_back() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let preferences = Preferences {
            language: " AR ".to_string(),
            ..Preferences::default()
        };
        assert_eq!(preferences.clone().sanitized().language, "ar");

        preferences
            .sanitized()
            .save(&path)
            .expect("the preferences save");
        assert_eq!(Preferences::load(&path).language, "ar");

        let unknown = Preferences {
            language: "fr".to_string(),
            ..Preferences::default()
        };
        assert_eq!(unknown.sanitized().language, "en");
    }

    /// The batch converter's defaults are part of the file: a run's folder,
    /// format and overwrite choice are what the next session opens with.
    #[test]
    fn the_batch_settings_round_trip_and_are_trimmed() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let preferences = Preferences {
            batch_output_dir: "  /tmp/converted  ".to_string(),
            batch_target: " vtt ".to_string(),
            batch_overwrite: true,
            ..Preferences::default()
        }
        .sanitized();
        assert_eq!(preferences.batch_output_dir, "/tmp/converted");
        assert_eq!(preferences.batch_target, "vtt");

        preferences.save(&path).expect("the preferences save");
        let loaded = Preferences::load(&path);
        assert_eq!(loaded.batch_output_dir, "/tmp/converted");
        assert_eq!(loaded.batch_target, "vtt");
        assert!(loaded.batch_overwrite);
    }

    #[test]
    fn load_repairs_bad_intervals_unknown_actions_and_invalid_specs() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        std::fs::write(
            &path,
            br#"{"dark":false,"autosave_secs":0,"shortcuts":{"save":"nonsense","mystery":"Cmd+M","undo":"Alt+U"}}"#,
        )
        .expect("the fixture writes");
        let preferences = Preferences::load(&path);

        assert!(!preferences.dark);
        assert_eq!(preferences.autosave_secs, MIN_AUTOSAVE_SECS);
        assert!(!preferences.shortcuts.contains_key("mystery"));
        assert_eq!(
            preferences.shortcuts.get("save").map(String::as_str),
            Some("Cmd+S"),
            "the invalid stored spec was replaced by the default"
        );
        assert_eq!(preferences.shortcut("save"), default_shortcut("save"));
        assert_eq!(preferences.shortcut("undo"), parse_shortcut("Alt+U").ok());
        assert!(preferences.shortcuts.contains_key("find"));
    }

    #[test]
    fn load_repairs_duplicate_shortcut_bindings() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        std::fs::write(&path, br#"{"shortcuts":{"open":"Cmd+O","save":"Cmd+O"}}"#)
            .expect("the fixture writes");
        let preferences = Preferences::load(&path);

        assert_eq!(preferences.shortcut("open"), parse_shortcut("Cmd+O").ok());
        assert_eq!(preferences.shortcut("save"), parse_shortcut("Cmd+S").ok());
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("o")),
            Some("open")
        );
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("s")),
            Some("save")
        );
    }

    #[test]
    fn sanitized_drops_a_rebinding_that_collides_with_a_default() {
        let mut specs: BTreeMap<String, String> = Preferences::default().shortcuts;
        specs.insert("new".to_string(), "Cmd+O".to_string());
        let preferences = Preferences {
            shortcuts: specs,
            ..Preferences::default()
        }
        .sanitized();

        assert_eq!(preferences.shortcut("new"), default_shortcut("new"));
        assert_eq!(preferences.shortcut("open"), default_shortcut("open"));
        assert_eq!(
            preferences.action_for(Modifiers::COMMAND, key("o")),
            Some("open")
        );
    }

    #[test]
    fn validation_settings_default_to_the_engine_rules_and_survive_a_bad_file() {
        let defaults = ValidationSettings::default();
        assert_eq!(defaults.strategy(), CharacterCountStrategy::All);
        assert_eq!(defaults.character_count, "CalcAll");
        let rules = defaults.rules(false);
        assert_eq!(rules.max_characters_per_second, 25.0);
        assert_eq!(rules.max_line_length, 43.0);
        assert_eq!(rules.max_lines, 2);
        assert_eq!(rules.min_duration_ms, 1_000.0);
        assert_eq!(rules.max_duration_ms, 8_000.0);
        assert_eq!(rules.min_gap_ms, 24.0);
        assert!(!rules.ignore_assa_comment_blocks);

        let broken = ValidationSettings {
            character_count: "not a strategy".to_string(),
            max_characters_per_second: 0,
            max_line_length: 0,
            max_lines: 0,
            min_duration_ms: 0,
            max_duration_ms: 99,
            min_gap_ms: 99_999,
        }
        .sanitized();
        assert_eq!(
            broken.strategy(),
            CharacterCountStrategy::All,
            "an unknown class name falls back to the default"
        );
        assert_eq!(broken.character_count, "CalcAll");
        assert_eq!(broken.max_characters_per_second, 1);
        assert_eq!(broken.max_line_length, 1);
        assert_eq!(broken.max_lines, 1);
        assert_eq!(broken.min_duration_ms, MIN_DURATION_MS);
        assert_eq!(broken.max_duration_ms, MIN_DURATION_MS);
        assert_eq!(broken.min_gap_ms, MAX_GAP_MS);
    }

    #[test]
    fn the_validation_panel_refuses_out_of_range_fields_instead_of_clamping() {
        let parsed = ValidationSettings::parse(
            CharacterCountStrategy::CjkNoSpace,
            &validation_fields("50", "60", "3", "500", "6000", "100"),
        )
        .expect("every field is in range");
        assert_eq!(parsed.strategy(), CharacterCountStrategy::CjkNoSpace);
        assert_eq!(parsed.character_count, "CalcCjkNoSpace");
        assert_eq!(parsed.max_characters_per_second, 50);
        assert_eq!(parsed.max_line_length, 60);
        assert_eq!(parsed.max_lines, 3);
        assert_eq!(parsed.min_duration_ms, 500);
        assert_eq!(parsed.max_duration_ms, 6_000);
        assert_eq!(parsed.min_gap_ms, 100);

        let error = ValidationSettings::parse(
            CharacterCountStrategy::All,
            &validation_fields("0", "60", "3", "500", "6000", "100"),
        )
        .expect_err("zero cps is refused");
        assert!(error.contains("between 1 and 200"), "{error}");

        let error = ValidationSettings::parse(
            CharacterCountStrategy::All,
            &validation_fields("25", "not a number", "3", "500", "6000", "100"),
        )
        .expect_err("a word is not a line length");
        assert!(error.contains("whole number"), "{error}");

        let error = ValidationSettings::parse(
            CharacterCountStrategy::All,
            &validation_fields("25", "43", "2", "6000", "500", "100"),
        )
        .expect_err("the maximum cannot be shorter than the minimum");
        assert!(error.contains("not be shorter"), "{error}");

        let error = ValidationSettings::parse(
            CharacterCountStrategy::All,
            &validation_fields("25", "43", "2", "1000", "8000", "10001"),
        )
        .expect_err("the gap is bounded");
        assert!(error.contains("between 0 and 10000"), "{error}");
    }

    #[test]
    fn ai_settings_are_trimmed_and_an_invalid_endpoint_is_cleared() {
        let preferences = Preferences {
            ai_endpoint: "  not a url  ".to_string(),
            ai_model: "   ".to_string(),
            ai_llama_binary: "  /opt/llama-completion  ".to_string(),
            ai_llama_model: "  /models/qwen.gguf  ".to_string(),
            ai_credential_env: "  KEY  ".to_string(),
            ai_source: String::new(),
            ai_target: "  ".to_string(),
            ..Preferences::default()
        };
        let preferences = preferences.sanitized();

        assert!(preferences.ai_endpoint.is_empty());
        assert_eq!(preferences.ai_model, "gpt-4o-mini");
        assert_eq!(preferences.ai_llama_binary, "/opt/llama-completion");
        assert_eq!(preferences.ai_llama_model, "/models/qwen.gguf");
        assert_eq!(preferences.ai_credential_env, "KEY");
        assert_eq!(preferences.ai_source, "auto");
        assert_eq!(preferences.ai_target, "ar");
        assert!(!preferences.ai_cloud_consent);
        assert_eq!(
            preferences.ai_provider,
            TranslationProviderKind::Cloud,
            "the provider defaults to the cloud path"
        );
    }

    #[test]
    fn local_translation_settings_survive_a_save_and_a_load() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let preferences = Preferences {
            ai_provider: TranslationProviderKind::Local,
            ai_llama_binary: "/opt/llama.cpp/llama-completion".to_string(),
            ai_llama_model: "/models/qwen2.5.gguf".to_string(),
            ..Preferences::default()
        };
        preferences.save(&path).expect("the preferences save");

        let loaded = Preferences::load(&path);
        assert_eq!(loaded.ai_provider, TranslationProviderKind::Local);
        assert_eq!(loaded.ai_llama_binary, "/opt/llama.cpp/llama-completion");
        assert_eq!(loaded.ai_llama_model, "/models/qwen2.5.gguf");

        // An older file without the provider fields keeps the cloud default.
        let old_path = directory.path().join("old.json");
        std::fs::write(&old_path, br#"{"dark":false}"#).expect("the old file writes");
        let old = Preferences::load(&old_path);
        assert_eq!(old.ai_provider, TranslationProviderKind::Cloud);
        assert!(old.ai_llama_binary.is_empty());
        assert!(old.ai_llama_model.is_empty());
    }

    #[test]
    fn the_disclosure_acknowledgement_is_not_implied_by_anything() {
        let mut preferences = Preferences::default();
        assert!(!preferences.ai_disclosure_acknowledged);
        // Cloud consent alone is not an acknowledgement of the disclosure.
        preferences.ai_cloud_consent = true;
        assert!(!preferences.disclosure_acknowledged_for("https://api.example.com/v1"));
    }

    #[test]
    fn an_acknowledgement_names_its_provider_and_its_policy_version() {
        let mut preferences = Preferences::default();
        preferences.acknowledge_disclosure("https://api.example.com/v1");

        assert!(preferences.disclosure_acknowledged_for("https://api.example.com/v1"));
        assert_eq!(
            preferences.ai_disclosure_policy_version,
            DISCLOSURE_POLICY_VERSION
        );
        // A different recipient is a different disclosure.
        assert!(!preferences.disclosure_acknowledged_for("https://other.example.com/v1"));
        // A newer policy version needs a new acknowledgement.
        preferences.ai_disclosure_policy_version = DISCLOSURE_POLICY_VERSION - 1;
        assert!(!preferences.disclosure_acknowledged_for("https://api.example.com/v1"));
    }

    #[test]
    fn the_acknowledgement_survives_a_save_and_a_load() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut preferences = Preferences {
            ai_endpoint: "https://api.example.com/v1".to_string(),
            ..Preferences::default()
        };
        preferences.acknowledge_disclosure(&preferences.ai_endpoint.clone());
        preferences.save(&path).expect("the preferences save");

        let loaded = Preferences::load(&path);
        assert!(
            loaded.disclosure_acknowledged_for("https://api.example.com/v1"),
            "the acknowledgement is persisted with its provider and version"
        );
    }

    #[test]
    fn a_file_from_before_the_disclosure_existed_loads_without_one() {
        // An older preferences file has no disclosure fields at all: serde
        // fills the defaults, and none of them is an acknowledgement.
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        std::fs::write(
            &path,
            br#"{"dark":false,"autosave_secs":60,"ai_cloud_consent":true}"#,
        )
        .expect("the old file writes");

        let loaded = Preferences::load(&path);
        assert!(loaded.ai_cloud_consent);
        assert!(!loaded.ai_disclosure_acknowledged);
        assert!(!loaded.disclosure_acknowledged_for("https://api.example.com/v1"));
    }

    #[test]
    fn a_saved_file_round_trips_and_a_corrupt_file_falls_back() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut specs: BTreeMap<String, String> = Preferences::default().shortcuts;
        specs.insert("find".to_string(), "Alt+F".to_string());
        let preferences = Preferences::build(false, 120, &specs).expect("the set is valid");
        let mut preferences = preferences;
        preferences.ai_endpoint = "http://127.0.0.1:8080/v1".to_string();
        preferences.ai_target = "en".to_string();
        preferences.ai_cloud_consent = true;
        preferences.save(&path).expect("the preferences save");

        let loaded = Preferences::load(&path);
        assert_eq!(loaded, preferences);
        assert_eq!(loaded.shortcut("find"), parse_shortcut("Alt+F").ok());
        assert_eq!(loaded.ai_endpoint, "http://127.0.0.1:8080/v1");
        assert!(loaded.ai_cloud_consent);

        std::fs::write(&path, b"{not json").expect("the corrupt fixture writes");
        assert_eq!(Preferences::load(&path), Preferences::default());
    }
}
