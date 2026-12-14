//! The model store: download verification, atomic installation and storage
//! accounting - mission section 9's core.
//!
//! The rules the section names are enforced here rather than promised:
//!
//! - **A model is installed only after its digest matches.** Verification
//!   streams the file, so a 3 GB model is never held in memory to be hashed,
//!   and a mismatch leaves the previous install untouched.
//! - **Installation is atomic.** The staged file is verified and *then* moved
//!   into place, so an interrupted install cannot leave a half-written model
//!   where a working one used to be.
//! - **A digest change is refused, not overwritten.** Two files claiming one
//!   model id is a supply-chain signal, so the store refuses rather than
//!   picking one.
//! - **Storage and hardware are checked before a download starts**, and a
//!   licence restriction is surfaced with the model rather than discovered
//!   after it is on disk. The ceiling a download may transfer under is checked
//!   the same way, by [`ModelStore::can_transfer`], so a model too large for it
//!   never spends the user's bandwidth to be refused.
//!
//! The store never downloads anything itself: it verifies and installs what a
//! caller hands it, so the network path stays behind [`DownloadControl`] and
//! the rules above are testable without a network.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The file the installed index is persisted in, under the store root.
const INDEX_FILE: &str = "index.json";

/// The index schema this build writes and reads.
const INDEX_VERSION: u32 = 1;

/// The largest index this build will read.
///
/// An index is metadata for a few dozen models; a file above this bound is not
/// one this build wrote, and reading it would be an unbounded read.
const MAX_INDEX_BYTES: u64 = 4 * 1024 * 1024;

/// What one model is, before it is on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelDescriptor {
    /// Stable id (e.g. "whisper-large-v3", "qwen3-asr-0.6b-q4").
    pub id: String,
    /// The version or tag this descriptor pins.
    pub version: String,
    /// The size in bytes, as the publisher states it.
    pub size_bytes: u64,
    /// The lowercase hex SHA-256 the publisher states. Empty means the
    /// publisher states none, and the model cannot be installed.
    pub sha256: String,
    /// The licence, as the publisher states it.
    pub license: String,
    /// True when the licence restricts commercial use.
    pub commercial_use_restricted: bool,
    /// Where the model comes from, for the UI and for the audit trail.
    pub source_url: String,
    /// The quantization, when the model is offered in more than one.
    pub quantization: Option<String>,
    /// What the model needs to run, for the hardware check.
    pub requirements: HardwareRequirements,
    /// How the model is categorised, for catalog browsing.
    pub category: String,
}

/// What a model needs from the machine it runs on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HardwareRequirements {
    /// Peak RAM in bytes, when the publisher states one.
    pub ram_bytes: Option<u64>,
    /// VRAM in bytes for GPU inference, when the publisher states one.
    pub vram_bytes: Option<u64>,
    /// True when a GPU is required rather than merely useful.
    pub requires_gpu: bool,
}

impl ModelDescriptor {
    /// The licence restriction the UI must show before use.
    pub fn license_restricted(&self) -> bool {
        self.commercial_use_restricted
    }
}

/// One model that is installed and verified on this machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledModel {
    pub id: String,
    pub version: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
    pub commercial_use_restricted: bool,
}

/// The persisted form of the installed index.
#[derive(Serialize, Deserialize)]
struct StoreIndex {
    version: u32,
    models: Vec<InstalledModel>,
}

/// What went wrong with a store operation.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("the staged file does not match the published digest")]
    DigestMismatch { expected: String, actual: String },

    #[error("a different file is already installed as {id}")]
    DigestConflict { id: String },

    #[error("{id} is already installed with this digest")]
    AlreadyInstalled { id: String },

    #[error("the model's {label} cannot be used in a path: {value:?}")]
    InvalidPath { label: String, value: String },

    #[error("the installed index is not readable: {0}")]
    CorruptIndex(String),

    #[error("the installed index version {found} is newer than this build supports ({supported})")]
    UnsupportedIndex { found: u32, supported: u32 },

    #[error("the publisher states no digest for {id}, so it cannot be installed")]
    NoDigest { id: String },

    #[error("installing {id} needs {needed} bytes but only {available} are free")]
    InsufficientSpace {
        id: String,
        needed: u64,
        available: u64,
    },

    #[error("the machine does not meet the requirements for {id}: {reason}")]
    HardwareMismatch { id: String, reason: String },

    #[error("{id} states {found} bytes, over the {limit} byte transfer ceiling")]
    TransferTooLarge { id: String, limit: u64, found: u64 },

    #[error("{0}")]
    Io(String),
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        StoreError::Io(error.to_string())
    }
}

/// What this machine can offer a model, as the caller measured it.
///
/// The store does not probe the machine: free space and GPU presence are the
/// caller's measurement (a `statvfs` and a runtime query), so the check is
/// testable and the measurement stays honest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineCapabilities {
    pub free_bytes: u64,
    pub available_ram_bytes: Option<u64>,
    pub available_vram_bytes: Option<u64>,
    pub has_gpu: bool,
}

/// A searchable list of models the user may install.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    entries: Vec<ModelDescriptor>,
}

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a descriptor. An id collision replaces the earlier entry: a stale
    /// descriptor must not answer for a new version.
    pub fn insert(&mut self, descriptor: ModelDescriptor) {
        self.entries.retain(|entry| entry.id != descriptor.id);
        self.entries.push(descriptor);
    }

    pub fn all(&self) -> &[ModelDescriptor] {
        &self.entries
    }

    /// Entries whose id or category contains the query, case-insensitively.
    pub fn search(&self, query: &str) -> Vec<&ModelDescriptor> {
        let query = query.to_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                entry.id.to_lowercase().contains(&query)
                    || entry.category.to_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn by_category(&self, category: &str) -> Vec<&ModelDescriptor> {
        self.entries
            .iter()
            .filter(|entry| entry.category == category)
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<&ModelDescriptor> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}

/// The state of a download the store is not performing itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadState {
    /// Running.
    #[default]
    Running,
    /// Paused by the user; the partial file is kept for a resume.
    Paused,
    /// Cancelled by the user; the partial file is discarded.
    Cancelled,
    /// Finished and handed to the store for verification.
    Finished,
}

/// A handle the UI holds to steer one download.
///
/// The network path is a later increment; this is the seam it implements, so
/// pause, resume and cancel have defined semantics now.
#[derive(Clone, Debug, Default)]
pub struct DownloadControl {
    state: std::sync::Arc<std::sync::Mutex<DownloadState>>,
}

impl DownloadControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> DownloadState {
        *self
            .state
            .lock()
            .expect("the download state is not poisoned")
    }

    /// Ask for a pause. Returns the state the download is now in.
    pub fn pause(&self) -> DownloadState {
        self.set(DownloadState::Paused)
    }

    /// Ask for a resume after a pause.
    pub fn resume(&self) -> DownloadState {
        self.set(DownloadState::Running)
    }

    /// Cancel: the partial file is discarded.
    pub fn cancel(&self) -> DownloadState {
        self.set(DownloadState::Cancelled)
    }

    /// Mark the transfer finished, so verification may begin.
    pub fn finish(&self) -> DownloadState {
        self.set(DownloadState::Finished)
    }

    fn set(&self, state: DownloadState) -> DownloadState {
        let mut current = self
            .state
            .lock()
            .expect("the download state is not poisoned");
        // A cancelled or finished download is final: a straggler progress
        // callback must not resurrect it.
        if !matches!(*current, DownloadState::Cancelled | DownloadState::Finished) {
            *current = state;
        }
        *current
    }
}

/// The model store: a root directory, a catalog, and the installed index.
pub struct ModelStore {
    root: PathBuf,
    catalog: Catalog,
    installed: HashMap<String, InstalledModel>,
}

impl ModelStore {
    /// Open a store rooted at `root`, creating it if it does not exist.
    ///
    /// The index is read from disk, so an installed model survives a restart.
    /// Each record's path is recomputed from its validated id and version -
    /// the stored path is not trusted - and a record whose file is missing or
    /// the wrong size is dropped. The digest is not re-read here (that would
    /// hash every model at start-up); [`ModelStore::verify`] does that on
    /// demand.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let mut store = Self {
            root,
            catalog: Catalog::new(),
            installed: HashMap::new(),
        };
        store.load_index()?;
        Ok(store)
    }

    fn index_path(&self) -> PathBuf {
        self.root.join(INDEX_FILE)
    }

    fn load_index(&mut self) -> Result<(), StoreError> {
        let path = self.index_path();
        if !path.exists() {
            return Ok(());
        }
        let bytes = read_capped(&path, MAX_INDEX_BYTES)?;
        let index: StoreIndex = serde_json::from_slice(&bytes)
            .map_err(|error| StoreError::CorruptIndex(error.to_string()))?;
        if index.version > INDEX_VERSION {
            return Err(StoreError::UnsupportedIndex {
                found: index.version,
                supported: INDEX_VERSION,
            });
        }
        if index.version != INDEX_VERSION {
            return Err(StoreError::CorruptIndex(format!(
                "index version {} is not readable by this build",
                index.version
            )));
        }

        let mut changed = false;
        for mut model in index.models {
            // A record is data on disk; a tampered path must never address a
            // file outside the store. Recompute it from the validated pair.
            let expected = match self.model_path(&model.id, &model.version) {
                Ok(path) => path,
                Err(_) => {
                    changed = true;
                    continue;
                }
            };
            if model.path != expected {
                changed = true;
                model.path = expected;
            }
            let usable = fs::metadata(&model.path)
                .map(|metadata| metadata.is_file() && metadata.len() == model.size_bytes)
                .unwrap_or(false)
                && model.sha256.len() == 64;
            if !usable {
                changed = true;
                continue;
            }
            // A duplicated id in a hand-edited index must not let a stale
            // record shadow the one that is actually installed.
            if self.installed.insert(model.id.clone(), model).is_some() {
                changed = true;
            }
        }
        if changed {
            self.persist_index()?;
        }
        Ok(())
    }

    fn persist_index(&self) -> Result<(), StoreError> {
        let mut models: Vec<InstalledModel> = self.installed.values().cloned().collect();
        models.sort_by(|left, right| left.id.cmp(&right.id));
        let index = StoreIndex {
            version: INDEX_VERSION,
            models,
        };
        let encoded =
            serde_json::to_vec_pretty(&index).map_err(|error| StoreError::Io(error.to_string()))?;
        let destination = self.index_path();
        let temporary = self.root.join(format!("{INDEX_FILE}.tmp"));
        {
            let mut file = File::create(&temporary)?;
            file.write_all(&encoded)?;
            // A crash after the rename must leave a complete index; syncing
            // the bytes before the rename is what makes that true.
            file.sync_all()?;
        }
        fs::rename(&temporary, &destination)?;
        Ok(())
    }

    /// Re-hash an installed model and report whether its bytes still match the
    /// digest recorded at install time.
    ///
    /// `None` means no model with that id is installed. Hashing a multi-GB
    /// model is deliberately explicit rather than part of `open`.
    pub fn verify(&self, id: &str) -> Result<Option<bool>, StoreError> {
        let Some(model) = self.installed.get(id) else {
            return Ok(None);
        };
        if !model.path.is_file() {
            return Ok(Some(false));
        }
        let actual = Self::digest_of(&model.path)?;
        Ok(Some(actual.eq_ignore_ascii_case(&model.sha256)))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn catalog_mut(&mut self) -> &mut Catalog {
        &mut self.catalog
    }

    /// The installed models, by id.
    pub fn installed(&self) -> &HashMap<String, InstalledModel> {
        &self.installed
    }

    /// The bytes the installed models occupy.
    pub fn storage_used(&self) -> u64 {
        self.installed.values().map(|model| model.size_bytes).sum()
    }

    /// The digest of a file, streamed so a large model is never buffered.
    pub fn digest_of(path: &Path) -> Result<String, StoreError> {
        let file = File::open(path)?;
        let mut reader = BufReader::new(file);
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(hex::encode(hasher.finalize()))
    }

    /// Whether the machine can take this model.
    ///
    /// This is the check a UI calls *before* a download starts, so every
    /// refusal that is knowable in advance belongs here: a model with no
    /// published digest can never be installed, and downloading it would
    /// spend the user's bandwidth on a file the store will refuse.
    pub fn can_install(
        descriptor: &ModelDescriptor,
        machine: &MachineCapabilities,
    ) -> Result<(), StoreError> {
        if descriptor.sha256.is_empty() {
            return Err(StoreError::NoDigest {
                id: descriptor.id.clone(),
            });
        }
        if descriptor.size_bytes > machine.free_bytes {
            return Err(StoreError::InsufficientSpace {
                id: descriptor.id.clone(),
                needed: descriptor.size_bytes,
                available: machine.free_bytes,
            });
        }
        if descriptor.requirements.requires_gpu && !machine.has_gpu {
            return Err(StoreError::HardwareMismatch {
                id: descriptor.id.clone(),
                reason: "the model requires a GPU".to_string(),
            });
        }
        if let (Some(needed), Some(available)) = (
            descriptor.requirements.vram_bytes,
            machine.available_vram_bytes,
        ) && needed > available
        {
            return Err(StoreError::HardwareMismatch {
                id: descriptor.id.clone(),
                reason: format!("needs {needed} bytes of VRAM, {available} available"),
            });
        }
        if let (Some(needed), Some(available)) = (
            descriptor.requirements.ram_bytes,
            machine.available_ram_bytes,
        ) && needed > available
        {
            return Err(StoreError::HardwareMismatch {
                id: descriptor.id.clone(),
                reason: format!("needs {needed} bytes of RAM, {available} available"),
            });
        }
        Ok(())
    }

    /// Whether a download of this model may start under `ceiling`.
    ///
    /// This is the pre-flight the downloader's own ceiling makes stateable
    /// before the transfer: a stated length above it is refused by the
    /// downloader after one request, and the user would rather read that from
    /// the model's row than watch the refusal happen. It is stated apart from
    /// [`ModelStore::can_install`] because it governs a *transfer*, not an
    /// install: a file sideloaded onto the disk and staged is not bounded by
    /// any download ceiling, and refusing it here would close the escape hatch
    /// [`crate::http_source`] documents.
    ///
    /// The ceiling is the caller's, because it is the caller's download: pass
    /// [`crate::download::DEFAULT_MAX_DOWNLOAD_BYTES`] for the default one, or
    /// the user's own bound.
    pub fn can_transfer(descriptor: &ModelDescriptor, ceiling: u64) -> Result<(), StoreError> {
        if descriptor.size_bytes > ceiling {
            return Err(StoreError::TransferTooLarge {
                id: descriptor.id.clone(),
                limit: ceiling,
                found: descriptor.size_bytes,
            });
        }
        Ok(())
    }

    /// Install a staged file, verifying its digest first.
    ///
    /// The staged file is left where it is on failure, and the installed model
    /// is replaced only by a file with the same digest.
    pub fn install_staged(
        &mut self,
        descriptor: &ModelDescriptor,
        staged: &Path,
        machine: &MachineCapabilities,
    ) -> Result<InstalledModel, StoreError> {
        // The digest is checked here as well as in `can_install`, because an
        // install must not depend on the caller having run the pre-flight
        // check first.
        if descriptor.sha256.is_empty() {
            return Err(StoreError::NoDigest {
                id: descriptor.id.clone(),
            });
        }
        Self::can_install(descriptor, machine)?;

        let actual = Self::digest_of(staged)?;
        if !actual.eq_ignore_ascii_case(&descriptor.sha256) {
            return Err(StoreError::DigestMismatch {
                expected: descriptor.sha256.clone(),
                actual,
            });
        }

        if let Some(existing) = self.installed.get(&descriptor.id) {
            if existing.sha256.eq_ignore_ascii_case(&descriptor.sha256) {
                return Err(StoreError::AlreadyInstalled {
                    id: descriptor.id.clone(),
                });
            }
            return Err(StoreError::DigestConflict {
                id: descriptor.id.clone(),
            });
        }

        let target = self.model_path(&descriptor.id, &descriptor.version)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // Atomic: the verified file is moved into place, so an interrupted
        // install cannot leave a partial model where a working one sits.
        fs::rename(staged, &target)?;

        let installed = InstalledModel {
            id: descriptor.id.clone(),
            version: descriptor.version.clone(),
            size_bytes: fs::metadata(&target)?.len(),
            sha256: actual,
            path: target,
            license: descriptor.license.clone(),
            commercial_use_restricted: descriptor.commercial_use_restricted,
        };
        self.installed
            .insert(installed.id.clone(), installed.clone());
        if let Err(error) = self.persist_index() {
            // The index is the durable record. If it cannot be written, the
            // install is not complete: remove the file rather than leave a
            // model the next start-up cannot see.
            self.installed.remove(&installed.id);
            let _ = fs::remove_file(&installed.path);
            return Err(error);
        }
        Ok(installed)
    }

    /// Remove an installed model and its bytes.
    pub fn remove(&mut self, id: &str) -> Result<(), StoreError> {
        let Some(installed) = self.installed.remove(id) else {
            return Ok(());
        };
        if installed.path.exists() {
            fs::remove_file(&installed.path)?;
        }
        self.persist_index()?;
        Ok(())
    }

    /// Where a model's file lives under the root.
    ///
    /// An id or version carrying a path separator or a parent component would
    /// escape the store root - a catalog entry is data, and a publisher's id
    /// is not to be trusted with a path. Both are validated, and an invalid
    /// pair is refused rather than sanitised into something the publisher did
    /// not say.
    pub fn model_path(&self, id: &str, version: &str) -> Result<PathBuf, StoreError> {
        for (label, component) in [("id", id), ("version", version)] {
            if component.is_empty()
                || component == "."
                || component == ".."
                || component.contains('/')
                || component.contains('\\')
                || component.contains('\0')
                || Path::new(component).is_absolute()
            {
                return Err(StoreError::InvalidPath {
                    label: label.to_string(),
                    value: component.to_string(),
                });
            }
        }
        Ok(self.root.join(format!("{id}-{version}")))
    }
}

/// Read a file with a hard cap, so a corrupt or hostile index is not read into
/// memory without a bound.
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, StoreError> {
    let mut file = File::open(path)?;
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if bytes.len() as u64 > cap {
            return Err(StoreError::Io(format!(
                "the index is larger than {cap} bytes"
            )));
        }
        let want = (cap.saturating_add(1) - bytes.len() as u64).min(chunk.len() as u64) as usize;
        let read = file.read(&mut chunk[..want])?;
        if read == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_staged(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        let mut file = File::create(&path).expect("a staged file");
        file.write_all(bytes).expect("the staged file is written");
        path
    }

    /// The SHA-256 of "abc", a published vector, so the hashing path is
    /// validated against something other than itself.
    const ABC_DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn descriptor(id: &str, sha256: &str, size_bytes: u64) -> ModelDescriptor {
        ModelDescriptor {
            id: id.to_string(),
            version: "1".to_string(),
            size_bytes,
            sha256: sha256.to_string(),
            license: "MIT".to_string(),
            commercial_use_restricted: false,
            source_url: "https://example.invalid/model".to_string(),
            quantization: None,
            requirements: HardwareRequirements::default(),
            category: "speech".to_string(),
        }
    }

    fn roomy_machine() -> MachineCapabilities {
        MachineCapabilities {
            free_bytes: u64::MAX,
            available_ram_bytes: None,
            available_vram_bytes: None,
            has_gpu: true,
        }
    }

    #[test]
    fn the_digest_of_a_known_input_matches_the_published_vector() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let staged = write_staged(dir.path(), "abc", b"abc");
        assert_eq!(ModelStore::digest_of(&staged).expect("hashed"), ABC_DIGEST);
    }

    #[test]
    fn a_matching_digest_installs_the_model() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let staged = write_staged(dir.path(), "staged", b"abc");
        let model = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &staged,
                &roomy_machine(),
            )
            .expect("the digest matches");

        assert_eq!(model.id, "whisper-tiny");
        assert_eq!(model.sha256, ABC_DIGEST);
        assert_eq!(store.storage_used(), 3);
        assert_eq!(store.installed().len(), 1);
        assert!(model.path.exists(), "the model is in place");
        assert!(!staged.exists(), "the staged file was moved, not copied");
    }

    #[test]
    fn a_wrong_digest_is_refused_and_nothing_is_installed() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let staged = write_staged(dir.path(), "staged", b"not abc");

        let error = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 7),
                &staged,
                &roomy_machine(),
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::DigestMismatch {
                expected: ABC_DIGEST.to_string(),
                actual: ModelStore::digest_of(&staged).expect("hashed"),
            }
        );
        assert!(store.installed().is_empty(), "nothing was installed");
        assert!(store.storage_used() == 0);
    }

    #[test]
    fn a_failed_install_leaves_the_previous_model_in_place() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let good = write_staged(dir.path(), "good", b"abc");
        store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &good,
                &roomy_machine(),
            )
            .expect("the digest matches");

        // A second file claims the same id with a different digest.
        let other = write_staged(dir.path(), "other", b"abd");
        let error = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &other,
                &roomy_machine(),
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::DigestMismatch {
                expected: ABC_DIGEST.to_string(),
                actual: ModelStore::digest_of(&other).expect("hashed")
            }
        );
        assert_eq!(store.installed().len(), 1, "the working model survives");
        assert!(store.installed()["whisper-tiny"].path.exists());
    }

    #[test]
    fn a_different_digest_for_the_same_id_is_a_conflict_not_an_overwrite() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let first = write_staged(dir.path(), "first", b"abc");
        store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &first,
                &roomy_machine(),
            )
            .expect("the digest matches");

        // A genuinely different file, and a descriptor that honestly claims
        // its digest - but the id is already installed with another one.
        let again = write_staged(dir.path(), "again", b"abd");
        let other_digest = ModelStore::digest_of(&again).expect("hashed");
        assert_ne!(other_digest, ABC_DIGEST);
        let error = store
            .install_staged(
                &descriptor("whisper-tiny", &other_digest, 3),
                &again,
                &roomy_machine(),
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::DigestConflict {
                id: "whisper-tiny".to_string()
            }
        );
        // The installed model is the one that was verified, not the new file.
        assert_eq!(store.installed()["whisper-tiny"].sha256, ABC_DIGEST);
    }

    #[test]
    fn reinstalling_the_same_digest_is_a_no_op() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let first = write_staged(dir.path(), "first", b"abc");
        store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &first,
                &roomy_machine(),
            )
            .expect("the digest matches");

        let again = write_staged(dir.path(), "again", b"abc");
        let error = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &again,
                &roomy_machine(),
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::AlreadyInstalled {
                id: "whisper-tiny".to_string()
            }
        );
        assert_eq!(store.installed().len(), 1);
    }

    #[test]
    fn a_model_without_a_published_digest_cannot_be_installed() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let staged = write_staged(dir.path(), "staged", b"abc");

        let error = store
            .install_staged(
                &descriptor("unverified-model", "", 3),
                &staged,
                &roomy_machine(),
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::NoDigest {
                id: "unverified-model".to_string()
            }
        );
    }

    #[test]
    fn a_model_over_the_transfer_ceiling_is_refused_before_a_download_starts() {
        let ceiling = 1_000_000u64;

        let too_big = descriptor("huge-model", ABC_DIGEST, ceiling + 1);
        let just_right = descriptor("large-model", ABC_DIGEST, ceiling);

        assert_eq!(
            ModelStore::can_transfer(&too_big, ceiling),
            Err(StoreError::TransferTooLarge {
                id: "huge-model".to_string(),
                limit: ceiling,
                found: ceiling + 1,
            })
        );
        assert_eq!(ModelStore::can_transfer(&just_right, ceiling), Ok(()));
        // And the default ceiling holds the models this build's profiles carry.
        assert_eq!(
            ModelStore::can_transfer(&just_right, crate::download::DEFAULT_MAX_DOWNLOAD_BYTES),
            Ok(())
        );
    }

    #[test]
    fn free_space_is_checked_before_anything_is_written() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let staged = write_staged(dir.path(), "staged", b"abc");
        let machine = MachineCapabilities {
            free_bytes: 2,
            ..roomy_machine()
        };

        let error = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &staged,
                &machine,
            )
            .unwrap_err();

        assert_eq!(
            error,
            StoreError::InsufficientSpace {
                id: "whisper-tiny".to_string(),
                needed: 3,
                available: 2,
            }
        );
        assert!(staged.exists(), "the staged file is untouched");
    }

    #[test]
    fn a_gpu_only_model_is_refused_on_a_machine_without_one() {
        let mut model = descriptor("cuda-only", ABC_DIGEST, 3);
        model.requirements.requires_gpu = true;
        let machine = MachineCapabilities {
            has_gpu: false,
            ..roomy_machine()
        };

        let error = ModelStore::can_install(&model, &machine).unwrap_err();
        assert_eq!(
            error,
            StoreError::HardwareMismatch {
                id: "cuda-only".to_string(),
                reason: "the model requires a GPU".to_string(),
            }
        );

        // And VRAM is checked against what the machine has.
        let mut gpu_model = descriptor("big-vram", ABC_DIGEST, 3);
        gpu_model.requirements.vram_bytes = Some(8_000);
        let small = MachineCapabilities {
            available_vram_bytes: Some(4_000),
            ..roomy_machine()
        };
        assert!(ModelStore::can_install(&gpu_model, &small).is_err());
        assert!(ModelStore::can_install(&gpu_model, &roomy_machine()).is_ok());
    }

    #[test]
    fn removing_a_model_frees_its_bytes() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut store = ModelStore::open(dir.path().join("models")).expect("a store");
        let staged = write_staged(dir.path(), "staged", b"abc");
        let installed = store
            .install_staged(
                &descriptor("whisper-tiny", ABC_DIGEST, 3),
                &staged,
                &roomy_machine(),
            )
            .expect("the digest matches");

        store.remove("whisper-tiny").expect("removed");
        assert!(!installed.path.exists(), "the bytes are gone");
        assert_eq!(store.storage_used(), 0);
        assert!(store.installed().is_empty());

        // Removing again is not an error: the store is already in that state.
        store.remove("whisper-tiny").expect("idempotent");
    }

    #[test]
    fn a_model_id_cannot_escape_the_store_root() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let store = ModelStore::open(dir.path().join("models")).expect("a store");

        for (id, version) in [
            ("../evil", "1"),
            ("..", "1"),
            ("nested/../../evil", "1"),
            ("/absolute", "1"),
            ("ok", "../.."),
            ("ok", ""),
        ] {
            let error = store.model_path(id, version).unwrap_err();
            assert!(
                matches!(error, StoreError::InvalidPath { .. }),
                "{id}/{version} must be refused, got {error:?}"
            );
        }

        // And a well-formed pair still resolves under the root.
        let path = store.model_path("whisper-tiny", "1").expect("a valid pair");
        assert!(
            path.starts_with(store.root()),
            "the path stays under the root"
        );
    }

    #[test]
    fn the_catalog_searches_by_id_and_category() {
        let mut catalog = Catalog::new();
        catalog.insert(descriptor("whisper-large-v3", ABC_DIGEST, 3));
        let mut translation = descriptor("qwen3-asr", ABC_DIGEST, 3);
        translation.category = "translation".to_string();
        catalog.insert(translation);

        assert_eq!(catalog.search("whisper").len(), 1);
        assert_eq!(
            catalog.search("WHISPER").len(),
            1,
            "the search is case-insensitive"
        );
        assert_eq!(
            catalog.search("translation").len(),
            1,
            "a category matches too"
        );
        assert!(catalog.search("nonexistent").is_empty());
        assert_eq!(catalog.by_category("translation").len(), 1);
        assert!(catalog.get("qwen3-asr").is_some());
        assert_eq!(catalog.all().len(), 2);
    }

    #[test]
    fn a_straggler_cannot_resurrect_a_cancelled_download() {
        let control = DownloadControl::new();
        assert_eq!(control.state(), DownloadState::Running);

        assert_eq!(control.pause(), DownloadState::Paused);
        assert_eq!(control.state(), DownloadState::Paused);
        assert_eq!(control.resume(), DownloadState::Running);

        assert_eq!(control.cancel(), DownloadState::Cancelled);
        assert_eq!(
            control.finish(),
            DownloadState::Cancelled,
            "cancelled is final"
        );
        assert_eq!(control.resume(), DownloadState::Cancelled);

        let fresh = DownloadControl::new();
        assert_eq!(fresh.finish(), DownloadState::Finished);
        assert_eq!(fresh.pause(), DownloadState::Finished, "finished is final");
    }

    #[test]
    fn a_licence_restricted_model_is_flagged_with_the_descriptor() {
        let mut model = descriptor("nllb-200", ABC_DIGEST, 3);
        model.license = "CC-BY-NC-4.0".to_string();
        model.commercial_use_restricted = true;

        assert!(model.license_restricted());
        assert_eq!(model.license, "CC-BY-NC-4.0");
    }

    #[test]
    fn an_installed_model_survives_a_restart() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path().join("models");
        let staged = write_staged(dir.path(), "staged", b"abc");
        {
            let mut store = ModelStore::open(&root).expect("a store");
            store
                .install_staged(
                    &descriptor("whisper-tiny", ABC_DIGEST, 3),
                    &staged,
                    &roomy_machine(),
                )
                .expect("installed");
        }

        let reopened = ModelStore::open(&root).expect("the store reopens");
        assert_eq!(reopened.installed().len(), 1);
        let model = reopened.installed().get("whisper-tiny").expect("present");
        assert_eq!(model.sha256, ABC_DIGEST);
        assert_eq!(reopened.storage_used(), 3);
        assert_eq!(
            reopened.verify("whisper-tiny").expect("verification runs"),
            Some(true)
        );
    }

    #[test]
    fn a_removal_survives_a_restart() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path().join("models");
        let staged = write_staged(dir.path(), "staged", b"abc");
        {
            let mut store = ModelStore::open(&root).expect("a store");
            store
                .install_staged(
                    &descriptor("whisper-tiny", ABC_DIGEST, 3),
                    &staged,
                    &roomy_machine(),
                )
                .expect("installed");
            store.remove("whisper-tiny").expect("removed");
        }
        let reopened = ModelStore::open(&root).expect("the store reopens");
        assert!(reopened.installed().is_empty());
    }

    #[test]
    fn a_tampered_index_path_cannot_address_a_file_outside_the_store() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path().join("models");
        std::fs::create_dir_all(&root).expect("the root");
        let outside = write_staged(dir.path(), "outside", b"abc");
        let index = StoreIndex {
            version: INDEX_VERSION,
            models: vec![InstalledModel {
                id: "whisper-tiny".to_string(),
                version: "1".to_string(),
                path: outside.clone(),
                size_bytes: 3,
                sha256: ABC_DIGEST.to_string(),
                license: "MIT".to_string(),
                commercial_use_restricted: false,
            }],
        };
        std::fs::write(
            root.join(INDEX_FILE),
            serde_json::to_vec(&index).expect("the index serialises"),
        )
        .expect("the index is written");

        let store = ModelStore::open(&root).expect("the store opens");
        assert!(
            store.installed().is_empty(),
            "the stored path is not trusted"
        );
        assert!(outside.exists(), "the outside file is not touched");
    }

    #[test]
    fn a_corrupt_index_is_reported_rather_than_silently_ignored() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path().join("models");
        std::fs::create_dir_all(&root).expect("the root");
        std::fs::write(root.join(INDEX_FILE), b"{not json").expect("the bad index is written");

        let error = match ModelStore::open(&root) {
            Ok(_) => panic!("the corrupt index must be refused"),
            Err(error) => error,
        };
        assert!(matches!(error, StoreError::CorruptIndex(_)), "{error:?}");
    }

    #[test]
    fn an_installed_file_whose_size_changed_is_dropped_on_open() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path().join("models");
        let staged = write_staged(dir.path(), "staged", b"abc");
        let model_path = {
            let mut store = ModelStore::open(&root).expect("a store");
            let model = store
                .install_staged(
                    &descriptor("whisper-tiny", ABC_DIGEST, 3),
                    &staged,
                    &roomy_machine(),
                )
                .expect("installed");
            model.path
        };
        let mut bytes = read_capped(&model_path, 16).expect("the model is readable");
        bytes.push(0);
        std::fs::write(&model_path, bytes).expect("the model is tampered with");

        let reopened = ModelStore::open(&root).expect("the store reopens");
        assert!(
            reopened.installed().is_empty(),
            "a wrong-sized install is not reported as usable"
        );
    }
}
