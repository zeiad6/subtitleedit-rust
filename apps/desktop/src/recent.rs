//! The recent-files list, persisted as JSON in the user's configuration
//! directory.
//!
//! The list is bounded and de-duplicated: the file the user just opened is
//! first and older files fall off the end. The file on disk is a cache, not a
//! source of truth; a missing, unreadable or corrupt list yields an empty one
//! rather than an error, because losing the recent list must never stop the
//! editor from opening.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fsutil::{MAX_SIDECAR_BYTES, read_capped, write_atomic};

/// How many files the list remembers.
pub const MAX_RECENT: usize = 10;

/// The bounded most-recently-opened list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentFiles {
    paths: Vec<PathBuf>,
}

impl RecentFiles {
    /// Read the list, dropping entries past the bound and duplicates.
    ///
    /// Any failure is an empty list: the caller cannot act on a broken cache,
    /// and the next successful open rewrites it.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = read_capped(path, MAX_SIDECAR_BYTES) else {
            return Self::default();
        };
        let Ok(stored) = serde_json::from_slice::<Self>(&bytes) else {
            return Self::default();
        };
        let mut recent = Self::default();
        for path in stored.paths {
            if recent.paths.len() == MAX_RECENT {
                break;
            }
            if !path.as_os_str().is_empty() && !recent.paths.contains(&path) {
                recent.paths.push(path);
            }
        }
        recent
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Move `path` to the front, dropping an older occurrence and the entry
    /// that falls off the end. Returns whether the list changed.
    pub fn record(&mut self, path: &Path) -> bool {
        if self.paths.first().is_some_and(|first| first == path) {
            return false;
        }
        self.paths.retain(|existing| existing != path);
        self.paths.insert(0, path.to_path_buf());
        self.paths.truncate(MAX_RECENT);
        true
    }

    /// Forget one file. Returns whether it was present.
    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.paths.len();
        self.paths.retain(|existing| existing != path);
        self.paths.len() != before
    }

    /// Forget every file. Returns whether the list changed.
    pub fn clear(&mut self) -> bool {
        let changed = !self.paths.is_empty();
        self.paths.clear();
        changed
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        write_atomic(path, &bytes)
    }
}

/// `recent.json` inside the configuration directory.
pub fn recent_path() -> Option<PathBuf> {
    config_dir().map(|directory| directory.join("recent.json"))
}

/// The per-user configuration directory, or `None` when the environment does
/// not say where one belongs.
///
/// `SUBTITLE_RUST_CONFIG_DIR` overrides the platform location, which is what a
/// portable install and a test both need. `%APPDATA%` is the Windows location;
/// macOS uses `Application Support`; every other platform follows
/// `$XDG_CONFIG_HOME` and falls back to `~/.config`.
pub fn config_dir() -> Option<PathBuf> {
    config_dir_in(std::env::consts::OS, |name| std::env::var_os(name))
}

fn config_dir_in(platform: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(directory) = var("SUBTITLE_RUST_CONFIG_DIR") {
        return (!directory.is_empty()).then(|| PathBuf::from(directory));
    }
    match platform {
        "windows" => var("APPDATA").map(|directory| {
            PathBuf::from(directory)
                .join("ZeidexSoft")
                .join("Subtitle Edit Rust")
        }),
        "macos" => home(&var).map(|home| {
            home.join("Library")
                .join("Application Support")
                .join("ZeidexSoft")
                .join("Subtitle Edit Rust")
        }),
        _ => var("XDG_CONFIG_HOME")
            .filter(|directory| !directory.is_empty())
            .map(PathBuf::from)
            .or_else(|| home(&var).map(|home| home.join(".config")))
            .map(|directory| directory.join("subtitle-edit-rust")),
    }
}

fn home(var: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    var("HOME")
        .or_else(|| var("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn recording_moves_a_repeat_to_the_front_and_keeps_the_bound() {
        let mut recent = RecentFiles::default();
        for index in 0..MAX_RECENT {
            assert!(recent.record(Path::new(&format!("/clips/{index}.srt"))));
        }
        assert_eq!(recent.paths().len(), MAX_RECENT);

        // The oldest file falls off when one more arrives, and re-recording a
        // file that is already in the list reorders rather than duplicates.
        assert!(recent.record(Path::new("/clips/new.srt")));
        assert_eq!(recent.paths().len(), MAX_RECENT);
        assert!(recent.record(Path::new("/clips/5.srt")));
        assert_eq!(recent.paths()[0], Path::new("/clips/5.srt"));
        assert_eq!(
            recent
                .paths()
                .iter()
                .filter(|path| *path == Path::new("/clips/5.srt"))
                .count(),
            1
        );
        assert!(!recent.record(Path::new("/clips/5.srt")));
    }

    #[test]
    fn removing_and_clearing_report_whether_the_list_changed() {
        let mut recent = RecentFiles::default();
        recent.record(Path::new("/a.srt"));
        recent.record(Path::new("/b.srt"));

        assert!(recent.remove(Path::new("/a.srt")));
        assert!(!recent.remove(Path::new("/a.srt")));
        assert_eq!(recent.paths(), paths(&["/b.srt"]));
        assert!(recent.clear());
        assert!(!recent.clear());
        assert!(recent.is_empty());
    }

    #[test]
    fn the_list_round_trips_through_a_file_and_creates_its_directory() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("nested").join("recent.json");
        let mut recent = RecentFiles::default();
        recent.record(Path::new("/media/فيلم.srt"));
        recent.record(Path::new("/media/clip.vtt"));

        recent.save(&path).expect("the list saves");

        let loaded = RecentFiles::load(&path);
        assert_eq!(loaded, recent);
        assert_eq!(loaded.paths()[0], Path::new("/media/clip.vtt"));
    }

    #[test]
    fn a_missing_corrupt_or_oversized_cache_loads_as_an_empty_or_bounded_list() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let missing = directory.path().join("missing.json");
        assert!(RecentFiles::load(&missing).is_empty());

        let corrupt = directory.path().join("corrupt.json");
        fs::write(&corrupt, b"not json").expect("the fixture is written");
        assert!(RecentFiles::load(&corrupt).is_empty());

        let oversized = directory.path().join("oversized.json");
        let stored = RecentFiles {
            paths: (0..MAX_RECENT + 7)
                .map(|index| PathBuf::from(format!("/clips/{index}.srt")))
                .collect(),
        };
        fs::write(
            &oversized,
            serde_json::to_vec(&stored).expect("the fixture serializes"),
        )
        .expect("the fixture is written");
        let loaded = RecentFiles::load(&oversized);
        assert_eq!(loaded.paths().len(), MAX_RECENT);
        assert_eq!(loaded.paths()[0], Path::new("/clips/0.srt"));
    }

    #[test]
    fn the_configuration_directory_follows_each_platform_and_the_override() {
        let with = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };

        assert_eq!(
            config_dir_in("linux", with(&[("XDG_CONFIG_HOME", "/xdg")])),
            Some(PathBuf::from("/xdg/subtitle-edit-rust"))
        );
        assert_eq!(
            config_dir_in("linux", with(&[("HOME", "/home/user")])),
            Some(PathBuf::from("/home/user/.config/subtitle-edit-rust"))
        );
        assert_eq!(
            config_dir_in(
                "windows",
                with(&[("APPDATA", "C:/Users/me/AppData/Roaming")])
            ),
            Some(
                PathBuf::from("C:/Users/me/AppData/Roaming/ZeidexSoft").join("Subtitle Edit Rust")
            )
        );
        assert_eq!(
            config_dir_in("macos", with(&[("HOME", "/Users/me")])),
            Some(
                PathBuf::from("/Users/me/Library/Application Support/ZeidexSoft")
                    .join("Subtitle Edit Rust")
            )
        );
        assert_eq!(
            config_dir_in("linux", with(&[("SUBTITLE_RUST_CONFIG_DIR", "/portable")])),
            Some(PathBuf::from("/portable"))
        );
        assert_eq!(config_dir_in("linux", with(&[])), None);
    }
}
