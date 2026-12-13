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
//!   modifiers. Function keys and multi-key chords are not supported.
//! - The autosave interval is bounded to 10..=3600 seconds.
//! - Only the actions in [`ACTIONS`] are configurable.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    /// OpenAI-compatible base URL for the AI panel.
    pub ai_endpoint: String,
    /// Chat model used by the AI panel.
    pub ai_model: String,
    /// Environment variable that holds the bearer token, never the token.
    pub ai_credential_env: String,
    /// Source language, or `auto`.
    pub ai_source: String,
    /// Target language.
    pub ai_target: String,
    /// Whether the user allows a remote endpoint.
    pub ai_cloud_consent: bool,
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
            ai_endpoint: String::new(),
            ai_model: "gpt-4o-mini".to_string(),
            ai_credential_env: "SUBTITLE_RUST_AI_API_KEY".to_string(),
            ai_source: "auto".to_string(),
            ai_target: "ar".to_string(),
            ai_cloud_consent: false,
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
        self.ai_endpoint = self.ai_endpoint.trim().to_string();
        if !self.ai_endpoint.is_empty() && !valid_endpoint(&self.ai_endpoint) {
            self.ai_endpoint.clear();
        }
        self.ai_model = self.ai_model.trim().to_string();
        if self.ai_model.is_empty() {
            self.ai_model = "gpt-4o-mini".to_string();
        }
        self.ai_credential_env = self.ai_credential_env.trim().to_string();
        self.ai_source = self.ai_source.trim().to_string();
        if self.ai_source.is_empty() {
            self.ai_source = "auto".to_string();
        }
        self.ai_target = self.ai_target.trim().to_string();
        if self.ai_target.is_empty() {
            self.ai_target = "ar".to_string();
        }
        self
    }

    /// Build and validate a complete preference set from panel fields.
    ///
    /// Every configurable action must have a spec; the interval must be in
    /// range; and no two actions may share a binding. All checks happen before
    /// anything is written, so a rejected panel leaves the active set alone.
    pub fn build(
        dark: bool,
        autosave_secs: u64,
        specs: &BTreeMap<String, String>,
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
            ai_endpoint: String::new(),
            ai_model: "gpt-4o-mini".to_string(),
            ai_credential_env: "SUBTITLE_RUST_AI_API_KEY".to_string(),
            ai_source: "auto".to_string(),
            ai_target: "ar".to_string(),
            ai_cloud_consent: false,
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
    let (command, shift, key) = match action {
        "new" => (true, false, 'n'),
        "open" => (true, false, 'o'),
        "save" => (true, false, 's'),
        "save-as" => (true, true, 's'),
        "undo" => (true, false, 'z'),
        "redo" => (true, true, 'z'),
        "find" => (true, false, 'f'),
        _ => return None,
    };
    Some(Shortcut {
        command,
        shift,
        alt: false,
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
    fn ai_settings_are_trimmed_and_an_invalid_endpoint_is_cleared() {
        let preferences = Preferences {
            ai_endpoint: "  not a url  ".to_string(),
            ai_model: "   ".to_string(),
            ai_credential_env: "  KEY  ".to_string(),
            ai_source: String::new(),
            ai_target: "  ".to_string(),
            ..Preferences::default()
        };
        let preferences = preferences.sanitized();

        assert!(preferences.ai_endpoint.is_empty());
        assert_eq!(preferences.ai_model, "gpt-4o-mini");
        assert_eq!(preferences.ai_credential_env, "KEY");
        assert_eq!(preferences.ai_source, "auto");
        assert_eq!(preferences.ai_target, "ar");
        assert!(!preferences.ai_cloud_consent);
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
