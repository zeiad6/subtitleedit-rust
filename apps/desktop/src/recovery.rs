//! Autosave and crash recovery for the desktop shell.
//!
//! A dirty document is snapshotted into the user's recovery directory in its
//! own format. The writer is the same one a save uses, so styles, timings and
//! binary fields survive; a JSON sidecar records the original path and the
//! format name so a restore picks the same reader. A snapshot is deleted when
//! its document is saved, opened from disk again or explicitly discarded.
//!
//! Documented limits:
//!
//! - a source path that is not valid UTF-8 cannot be written to the JSON
//!   sidecar; the content, format and extension still recover, as an unnamed
//!   document;
//! - the snapshot is best-effort: a failure is reported in the status bar but
//!   never blocks editing or saving;
//! - the directory is not encrypted. It lives in the user's configuration
//!   directory with the same permissions as the editor's other state, which is
//!   the same trust boundary as the source subtitle files themselves.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::fsutil::{
    MAX_SIDECAR_BYTES, MAX_STATE_BYTES, read_capped, remove_if_exists, write_atomic,
};
use crate::recent::config_dir;

/// How often a dirty document is snapshotted.
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(5);

/// The metadata sidecar of one recovery snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryMeta {
    /// The file the document came from, when its path is valid UTF-8.
    pub original: Option<String>,
    /// The registered format name, so restore picks the same reader.
    pub format: String,
    /// The format's extension, used for the payload file name.
    pub extension: String,
    /// Whether the payload is binary.
    pub binary: bool,
}

impl RecoveryMeta {
    /// The original path, when it was representable.
    pub fn original_path(&self) -> Option<PathBuf> {
        self.original.as_deref().map(PathBuf::from)
    }
}

/// One recovery snapshot found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryEntry {
    pub meta_path: PathBuf,
    pub payload_path: PathBuf,
    pub modified: SystemTime,
}

/// The recovery directory and the snapshots in it.
#[derive(Clone, Debug)]
pub struct RecoveryStore {
    dir: PathBuf,
}

impl RecoveryStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The default recovery directory, beside the recent-files list.
    pub fn default_store() -> Option<Self> {
        config_dir().map(|directory| Self::new(directory.join("recovery")))
    }

    /// Write `bytes` as the snapshot of `source` (or of an unnamed document).
    ///
    /// The payload is written before its metadata, so an interrupted snapshot
    /// leaves an orphan payload that [`Self::list`] ignores rather than a
    /// sidecar that points at missing bytes.
    pub fn snapshot(
        &self,
        source: Option<&Path>,
        bytes: &[u8],
        meta: &RecoveryMeta,
    ) -> io::Result<RecoveryEntry> {
        fs::create_dir_all(&self.dir)?;
        let key = key_for(source);
        let extension = sanitize_extension(&meta.extension);
        let payload_path = self.dir.join(format!("{key}.{extension}"));
        let meta_path = self.dir.join(format!("{key}.json"));

        // The format can change between snapshots of the same document (a
        // Save As to another extension). Drop the old payload rather than
        // leaving a stale second copy behind.
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            if path == payload_path || path == meta_path || !path.is_file() {
                continue;
            }
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{key}."))
            {
                let _ = fs::remove_file(&path);
            }
        }

        write_atomic(&payload_path, bytes)?;
        let json = serde_json::to_vec_pretty(meta)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_atomic(&meta_path, &json)?;

        let modified = fs::metadata(&payload_path)
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        Ok(RecoveryEntry {
            meta_path,
            payload_path,
            modified,
        })
    }

    /// Every complete snapshot, newest first.
    ///
    /// A sidecar that does not parse, or whose payload is gone or unreadable,
    /// is skipped and left on disk; it is evidence, not something to delete
    /// silently.
    pub fn list(&self) -> Vec<RecoveryEntry> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut recoveries = Vec::new();
        for entry in entries.flatten() {
            let meta_path = entry.path();
            if meta_path
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("json")
                || !meta_path.is_file()
            {
                continue;
            }
            let Ok(bytes) = read_capped(&meta_path, MAX_SIDECAR_BYTES) else {
                continue;
            };
            let Ok(meta) = serde_json::from_slice::<RecoveryMeta>(&bytes) else {
                continue;
            };
            let Some(stem) = meta_path.file_stem() else {
                continue;
            };
            let payload_path = self.dir.join(format!(
                "{}.{}",
                stem.to_string_lossy(),
                sanitize_extension(&meta.extension)
            ));
            let Ok(metadata) = fs::metadata(&payload_path) else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            recoveries.push(RecoveryEntry {
                meta_path,
                payload_path,
                modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
        recoveries.sort_by_key(|entry| std::cmp::Reverse(entry.modified));
        recoveries
    }

    /// Read one snapshot's metadata without its payload.
    pub fn metadata(&self, entry: &RecoveryEntry) -> io::Result<RecoveryMeta> {
        let bytes = read_capped(&entry.meta_path, MAX_SIDECAR_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Read one snapshot back.
    pub fn read(&self, entry: &RecoveryEntry) -> io::Result<(RecoveryMeta, Vec<u8>)> {
        let meta = self.metadata(entry)?;
        let payload = read_capped(&entry.payload_path, MAX_STATE_BYTES)?;
        Ok((meta, payload))
    }

    /// Delete one snapshot.
    pub fn remove(&self, entry: &RecoveryEntry) -> io::Result<()> {
        remove_if_exists(&entry.meta_path)?;
        remove_if_exists(&entry.payload_path)
    }

    /// Delete every snapshot. Returns how many metadata files were removed.
    pub fn clear(&self) -> io::Result<usize> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(0);
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                remove_if_exists(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// The autosave clock: at most one snapshot per interval.
#[derive(Clone, Debug)]
pub struct Autosave {
    interval: Duration,
    last: Option<Instant>,
}

impl Autosave {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
        }
    }

    /// True when no snapshot has been written yet or the interval elapsed.
    pub fn due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.duration_since(last) >= self.interval)
    }

    /// Record that a snapshot was attempted, so a failing write is retried
    /// once per interval rather than on every tick.
    pub fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }
}

impl Default for Autosave {
    fn default() -> Self {
        Self::new(DEFAULT_INTERVAL)
    }
}

/// A file-name key: a readable stem plus a hash of the full path, so two files
/// with the same name in different directories cannot share a snapshot.
fn key_for(source: Option<&Path>) -> String {
    let Some(source) = source else {
        return "untitled".to_string();
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let stem: String = stem
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(32)
        .collect();
    let stem = if stem.is_empty() {
        "document".to_string()
    } else {
        stem
    };
    format!("{stem}-{hash:016x}")
}

/// A payload extension that cannot escape the recovery directory or collide
/// with the metadata suffix.
fn sanitize_extension(extension: &str) -> String {
    let extension: String = extension
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .take(10)
        .collect::<String>()
        .to_ascii_lowercase();
    if extension.is_empty() {
        "bin".to_string()
    } else {
        extension
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(original: &str, extension: &str) -> RecoveryMeta {
        RecoveryMeta {
            original: Some(original.to_string()),
            format: "SubRip".to_string(),
            extension: extension.to_string(),
            binary: false,
        }
    }

    #[test]
    fn a_snapshot_round_trips_through_the_store() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        let source = Path::new("/media/فيلم.srt");
        let written = meta("/media/فيلم.srt", "srt");

        let entry = store
            .snapshot(
                Some(source),
                b"1\n00:00:01,000 --> 00:00:02,000\nHi\n",
                &written,
            )
            .expect("the snapshot writes");
        let listed = store.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].payload_path, entry.payload_path);

        let (read_meta, bytes) = store.read(&listed[0]).expect("the snapshot reads");
        assert_eq!(read_meta, written);
        assert_eq!(read_meta.original_path(), Some(source.to_path_buf()));
        assert!(String::from_utf8_lossy(&bytes).contains("Hi"));
    }

    #[test]
    fn an_unnamed_document_gets_one_untitled_snapshot() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        let written = RecoveryMeta {
            original: None,
            format: "SubRip".to_string(),
            extension: "srt".to_string(),
            binary: false,
        };

        store
            .snapshot(None, b"first", &written)
            .expect("the first snapshot");
        store
            .snapshot(None, b"second", &written)
            .expect("the replacement snapshot");

        let listed = store.list();
        assert_eq!(listed.len(), 1, "an unnamed document has one slot");
        let (_, bytes) = store.read(&listed[0]).expect("the snapshot reads");
        assert_eq!(bytes, b"second");
    }

    #[test]
    fn changing_the_format_replaces_the_stale_payload() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        let source = Some(Path::new("/media/clip.txt"));

        store
            .snapshot(source, b"srt bytes", &meta("/media/clip.txt", "srt"))
            .expect("the first snapshot");
        store
            .snapshot(source, b"vtt bytes", &meta("/media/clip.txt", "vtt"))
            .expect("the second snapshot");

        let listed = store.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0]
                .payload_path
                .extension()
                .and_then(|value| value.to_str()),
            Some("vtt")
        );
        let payloads = fs::read_dir(directory.path())
            .expect("the directory reads")
            .filter(|entry| {
                entry.as_ref().is_ok_and(|entry| {
                    entry.path().extension().and_then(|value| value.to_str()) != Some("json")
                })
            })
            .count();
        assert_eq!(payloads, 1, "the old .srt payload is gone");
    }

    #[test]
    fn a_corrupt_sidecar_and_a_missing_payload_are_not_listed() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        store
            .snapshot(None, b"x", &meta("/media/a.srt", "srt"))
            .expect("the snapshot writes");

        fs::write(directory.path().join("broken.json"), b"{not json")
            .expect("the corrupt sidecar is written");
        let listed = store.list();
        assert_eq!(listed.len(), 1);

        fs::remove_file(&listed[0].payload_path).expect("the payload is removed");
        assert!(
            store.list().is_empty(),
            "a sidecar without bytes is skipped"
        );
    }

    #[test]
    fn remove_and_clear_delete_snapshots() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        let first = store
            .snapshot(None, b"one", &meta("/media/a.srt", "srt"))
            .expect("the first snapshot");
        store
            .snapshot(
                Some(Path::new("/media/b.srt")),
                b"two",
                &meta("/media/b.srt", "srt"),
            )
            .expect("the second snapshot");
        assert_eq!(store.list().len(), 2);

        store.remove(&first).expect("one snapshot removes");
        assert_eq!(store.list().len(), 1);

        assert_eq!(store.clear().expect("the rest clear"), 2);
        assert!(store.list().is_empty());
    }

    #[test]
    fn two_files_with_the_same_name_get_different_slots() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path());
        store
            .snapshot(
                Some(Path::new("/first/clip.srt")),
                b"one",
                &meta("/first/clip.srt", "srt"),
            )
            .expect("the first snapshot");
        store
            .snapshot(
                Some(Path::new("/second/clip.srt")),
                b"two",
                &meta("/second/clip.srt", "srt"),
            )
            .expect("the second snapshot");
        assert_eq!(store.list().len(), 2);
    }

    #[test]
    fn the_autosave_clock_waits_out_its_interval() {
        let mut autosave = Autosave::new(Duration::from_secs(5));
        let start = Instant::now();
        assert!(autosave.due(start), "a fresh clock is due");
        autosave.mark(start);
        assert!(!autosave.due(start));
        assert!(!autosave.due(start + Duration::from_secs(4)));
        assert!(autosave.due(start + Duration::from_secs(5)));
    }

    #[test]
    fn a_hostile_extension_cannot_leave_the_directory() {
        assert_eq!(sanitize_extension("../../etc/passwd"), "etcpasswd");
        assert_eq!(sanitize_extension(""), "bin");
        assert_eq!(sanitize_extension("SRT"), "srt");
    }
}
