//! # Settings
//!
//! Typed application settings, persisted as JSON in the user's settings
//! directory. Mirrors the C# `Settings.cs` / `GeneralSettings`, including the
//! `OfflineMode` flag that gates every network request.
//!
//! The settings type is a plain `serde` struct: it is loaded once at start-up,
//! handed to the crates that need a value, and written back on change. Nothing
//! here knows about SQLite — that lives in `database`.

use core::SubtitleFormatLimits;
use serde::{Deserialize, Serialize};

/// File name the settings are stored under.
pub const SETTINGS_FILE_NAME: &str = "subtitle-rust.json";

/// Settings version, bumped when a field changes meaning rather than name.
pub const SETTINGS_VERSION: u32 = 1;

/// Limits the export pipeline enforces on generated subtitles.
///
/// The limits live here rather than being borrowed from `core` so the settings
/// file keeps its own schema: a `core::SubtitleFormatLimits` change then does
/// not silently rewrite an existing settings file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleLimits {
    /// Maximum number of characters per line.
    pub max_characters_per_line: usize,
    /// Maximum number of lines per paragraph.
    pub max_lines: usize,
}

impl Default for SubtitleLimits {
    fn default() -> Self {
        Self {
            max_characters_per_line: usize::MAX,
            max_lines: usize::MAX,
        }
    }
}

impl From<SubtitleFormatLimits> for SubtitleLimits {
    fn from(limits: SubtitleFormatLimits) -> Self {
        Self {
            max_characters_per_line: limits.max_characters_per_line,
            max_lines: limits.max_lines,
        }
    }
}

impl From<SubtitleLimits> for SubtitleFormatLimits {
    fn from(limits: SubtitleLimits) -> Self {
        Self {
            max_characters_per_line: limits.max_characters_per_line,
            max_lines: limits.max_lines,
        }
    }
}

/// Export defaults the user chose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubtitleProfile {
    /// Name of the format exports go to by default.
    pub format_name: String,
    /// Frame rate the export assumes, e.g. 23.976 or 25.0.
    pub frame_rate: f64,
    /// Character and line limits the exporter enforces.
    pub limits: SubtitleLimits,
}

impl Default for SubtitleProfile {
    fn default() -> Self {
        Self {
            format_name: "SubRip".to_string(),
            frame_rate: 25.0,
            limits: SubtitleLimits::default(),
        }
    }
}

/// The application's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Settings schema version, so a newer file can be migrated.
    pub version: u32,
    /// When true, no request leaves the machine except to loopback.
    ///
    /// The offline gate reads this value, never a per-provider copy of it.
    pub offline_mode: bool,
    /// UI language, BCP-47.
    pub language: String,
    /// Export defaults.
    pub profile: SubtitleProfile,
    /// Files opened most recently, newest first.
    pub recent_files: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            offline_mode: true,
            language: "en".to_string(),
            profile: SubtitleProfile::default(),
            recent_files: Vec::new(),
        }
    }
}

impl Settings {
    /// Default settings: offline, English, SubRip export.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the offline gate must refuse outbound requests.
    pub fn is_offline(&self) -> bool {
        self.offline_mode
    }

    /// Turn the offline gate on or off.
    ///
    /// Turning it off is a deliberate act by the user; nothing turns it back on
    /// by itself, so a provider that failed offline keeps failing.
    pub fn set_offline_mode(&mut self, offline_mode: bool) {
        self.offline_mode = offline_mode;
    }

    /// The limits the exporter enforces, as the core type.
    pub fn limits(&self) -> SubtitleFormatLimits {
        self.profile.limits.into()
    }

    /// Serialize the settings to a JSON string.
    pub fn to_json(&self) -> Result<String, SettingsError> {
        serde_json::to_string_pretty(self).map_err(SettingsError::Serialize)
    }

    /// Read settings back from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, SettingsError> {
        let settings: Self = serde_json::from_str(json).map_err(SettingsError::Parse)?;
        settings.check_version()?;
        Ok(settings)
    }

    /// Write the settings to `path`, creating the parent directory when missing.
    pub fn save(&self, path: &std::path::Path) -> Result<(), SettingsError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| SettingsError::Io(e.to_string()))?;
        }
        std::fs::write(path, self.to_json()?).map_err(|e| SettingsError::Io(e.to_string()))
    }

    /// Read the settings from `path`, falling back to the defaults when the file
    /// does not exist yet.
    ///
    /// A file that exists but cannot be parsed is an error: silently resetting
    /// would throw away the user's configuration.
    pub fn load(path: &std::path::Path) -> Result<Self, SettingsError> {
        // Settings are user-owned, but the read is still capped: a corrupt or
        // oversized config file must not exhaust memory (see deny/clippy input
        // policy). Unbounded fs::read_to_string is disallowed by clippy.toml.
        const MAX_SETTINGS_BYTES: u64 = 4 * 1024 * 1024;
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(SettingsError::Io(e.to_string())),
        };
        use std::io::Read;
        let mut json = String::new();
        file.take(MAX_SETTINGS_BYTES)
            .read_to_string(&mut json)
            .map_err(|e| SettingsError::Io(e.to_string()))?;
        Self::from_json(&json)
    }

    /// Read the settings from `path`, falling back to the defaults on any error.
    ///
    /// Use at start-up, where a broken settings file must not stop the editor
    /// from opening; the error is still reported by `Settings::load`.
    pub fn load_or_default(path: &std::path::Path) -> Self {
        Self::load(path).unwrap_or_default()
    }

    /// Remember an opened file, keeping the list unique and at ten entries.
    pub fn push_recent_file(&mut self, path: impl Into<String>) {
        let path = path.into();
        self.recent_files.retain(|existing| *existing != path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(10);
    }

    /// Report a settings file written by a newer build.
    fn check_version(&self) -> Result<(), SettingsError> {
        if self.version > SETTINGS_VERSION {
            return Err(SettingsError::Version(self.version));
        }
        Ok(())
    }
}

/// Error type for settings operations.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The settings file could not be read or written.
    #[error("settings IO error: {0}")]
    Io(String),
    /// The JSON could not be parsed into settings.
    #[error("settings parse error: {0}")]
    Parse(#[source] serde_json::Error),
    /// The settings could not be serialized.
    #[error("settings serialize error: {0}")]
    Serialize(#[source] serde_json::Error),
    /// The file was written by a newer build.
    #[error("settings version {0} is newer than this build supports")]
    Version(u32),
}
#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!("subtitle-rust-{}-{name}.json", std::process::id()));
        path
    }

    #[test]
    fn the_default_settings_are_offline() {
        let settings = Settings::new();
        assert!(settings.is_offline());
        assert_eq!(settings.language, "en");
        assert_eq!(settings.profile.format_name, "SubRip");
        assert_eq!(settings.version, SETTINGS_VERSION);
    }

    #[test]
    fn offline_mode_can_be_turned_off_and_on() {
        let mut settings = Settings::new();
        settings.set_offline_mode(false);
        assert!(!settings.is_offline());
        settings.set_offline_mode(true);
        assert!(settings.is_offline());
    }

    #[test]
    fn json_survives_a_round_trip() {
        let mut settings = Settings::new();
        settings.set_offline_mode(false);
        settings.push_recent_file("a.srt");

        let json = settings.to_json().expect("settings serialize");
        let restored = Settings::from_json(&json).expect("settings deserialize");

        assert_eq!(restored, settings);
        assert!(!restored.is_offline());
        assert_eq!(restored.recent_files, vec!["a.srt".to_string()]);
    }

    #[test]
    fn a_missing_file_falls_back_to_the_defaults() {
        let path = temp_path("missing");
        let _ = std::fs::remove_file(&path);

        let settings = Settings::load(&path).expect("a missing file is not an error");
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn a_broken_file_is_reported_rather_than_reset() {
        let path = temp_path("broken");
        std::fs::write(&path, "{ not json").expect("write the broken file");
        assert!(matches!(
            Settings::load(&path),
            Err(SettingsError::Parse(_))
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_file_from_a_newer_build_is_refused() {
        let path = temp_path("newer");
        let json = Settings::default()
            .to_json()
            .expect("settings serialize")
            .replace("\"version\": 1", "\"version\": 99");
        std::fs::write(&path, json).expect("write the file");

        assert!(matches!(
            Settings::load(&path),
            Err(SettingsError::Version(99))
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_incomplete_file_is_reported_rather_than_filled_in() {
        assert!(matches!(
            Settings::from_json("{}"),
            Err(SettingsError::Parse(_))
        ));
    }

    #[test]
    fn saving_writes_the_file_that_reading_finds() {
        let path = temp_path("roundtrip");
        let mut settings = Settings::new();
        settings.push_recent_file("b.srt");
        settings.save(&path).expect("settings save");

        let restored = Settings::load(&path).expect("settings load");
        assert_eq!(restored.recent_files, vec!["b.srt".to_string()]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn recent_files_stay_unique_and_short() {
        let mut settings = Settings::new();
        for index in 0..12 {
            let name = format!("{index}.srt");
            settings.push_recent_file(name.clone());
        }
        settings.push_recent_file("0.srt".to_string());

        assert_eq!(settings.recent_files.len(), 10);
        assert_eq!(settings.recent_files[0], "0.srt");
    }

    #[test]
    fn limits_convert_to_and_from_the_core_type() {
        let limits = SubtitleLimits {
            max_characters_per_line: 42,
            max_lines: 2,
        };
        let core_limits: SubtitleFormatLimits = limits.into();
        assert_eq!(core_limits.max_characters_per_line, 42);
        assert_eq!(core_limits.max_lines, 2);
        assert_eq!(SubtitleLimits::from(core_limits), limits);
    }
}
