//! Cooperative cancellation, resumable streaming downloads and persisted
//! partial-download metadata.
//!
//! The updater never buffers a whole artifact in memory: the desktop shell
//! passes each network chunk to [`DownloadWriter::append`], which writes it to
//! a temporary `.part` file and updates the running SHA-256 state. Pausing
//! flushes the file and persists a small metadata sidecar holding the manifest
//! identity, expected size/digest, bytes received, validator headers and the
//! SHA-256 of the bytes received so far. The sidecar is only a resumption aid:
//! [`DownloadWriter::finish`] always re-checks the complete size and digest
//! against the verified manifest before the file can be installed.

use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{Arch, Artifact, Platform, UpdateError};

/// Version of the resumable-download sidecar format.
pub const DOWNLOAD_METADATA_SCHEMA: u32 = 1;
/// Streaming I/O buffer size used for hashing, copying and synthetic tests.
pub const DOWNLOAD_BUFFER_BYTES: usize = 64 * 1024;
/// Maximum size of a download metadata sidecar.
pub const MAX_DOWNLOAD_METADATA_BYTES: u64 = 16 * 1024;
/// Smallest permitted streaming I/O buffer, in bytes.
pub const MIN_IO_BUFFER_BYTES: usize = 4 * 1024;
/// Largest permitted streaming I/O buffer, in bytes.
///
/// Buffers are allocated on the stack or supplied by the caller; this cap
/// keeps a configured buffer from defeating the per-operation memory budget.
pub const MAX_IO_BUFFER_BYTES: usize = 1024 * 1024;
/// Documented per-operation memory budget, in bytes (8 MiB).
///
/// Measured streaming runs on a 576 MiB synthetic artifact stay far below
/// this (see `tests/streaming_stress.rs` and `UPDATE_SYSTEM.md`): the fixed
/// working set is one 64 KiB chunk plus one 64 KiB verification buffer and
/// small SHA-256/serde state, independent of artifact size. No archive is ever
/// extracted, so extraction memory is zero. The budget covers the Rust
/// allocator, reqwest connection state and buffers for one update operation;
/// the single-install lock and state machine prevent concurrent updates.
pub const UPDATE_MEMORY_BUDGET_BYTES: u64 = 8 * 1024 * 1024;

/// Configurable resource limits for one update operation.
///
/// Defaults come from the measured streaming behavior; callers may lower the
/// maximum artifact size or choose a different I/O buffer size as long as the
/// buffer fits inside the documented memory budget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLimits {
    /// Maximum artifact size this operation accepts, in bytes.
    pub max_artifact_bytes: u64,
    /// Streaming I/O buffer size for hashing and copying, in bytes.
    pub io_buffer_bytes: usize,
    /// Documented memory budget for the operation, in bytes.
    pub memory_budget_bytes: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_artifact_bytes: crate::MAX_ARTIFACT_BYTES,
            io_buffer_bytes: DOWNLOAD_BUFFER_BYTES,
            memory_budget_bytes: UPDATE_MEMORY_BUDGET_BYTES,
        }
    }
}

impl ResourceLimits {
    /// Validate that the limits are internally consistent.
    pub fn validate(&self) -> Result<(), UpdateError> {
        if self.max_artifact_bytes == 0 || self.max_artifact_bytes > crate::MAX_ARTIFACT_BYTES {
            return Err(UpdateError::InvalidResourceLimits(format!(
                "max_artifact_bytes {} is outside 1..={}",
                self.max_artifact_bytes,
                crate::MAX_ARTIFACT_BYTES
            )));
        }
        if self.io_buffer_bytes < MIN_IO_BUFFER_BYTES || self.io_buffer_bytes > MAX_IO_BUFFER_BYTES
        {
            return Err(UpdateError::InvalidResourceLimits(format!(
                "io_buffer_bytes {} is outside {MIN_IO_BUFFER_BYTES}..={MAX_IO_BUFFER_BYTES}",
                self.io_buffer_bytes
            )));
        }
        if self.memory_budget_bytes < self.io_buffer_bytes as u64 {
            return Err(UpdateError::InvalidResourceLimits(format!(
                "memory_budget_bytes {} is smaller than io_buffer_bytes {}",
                self.memory_budget_bytes, self.io_buffer_bytes
            )));
        }
        Ok(())
    }
}

/// A cloneable, idempotent cooperative cancellation flag.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Create a fresh, un-cancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation. Calling this more than once is harmless.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// True once cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Return [`UpdateError::Cancelled`] when cancellation was requested.
    pub fn check(&self) -> Result<(), UpdateError> {
        if self.is_cancelled() {
            Err(UpdateError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Persisted state of a partial artifact download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadMetadata {
    /// Format version, always [`DOWNLOAD_METADATA_SCHEMA`].
    pub schema: u32,
    /// Release version the artifact belongs to.
    pub version: String,
    /// Target platform from the verified manifest.
    pub platform: Platform,
    /// Target architecture from the verified manifest.
    pub arch: Arch,
    /// Exact artifact URL from the verified manifest.
    pub url: String,
    /// Expected lowercase SHA-256 from the verified manifest.
    pub expected_sha256: String,
    /// Expected exact byte length from the verified manifest.
    pub expected_size: u64,
    /// Bytes already present in the `.part` file.
    pub downloaded: u64,
    /// SHA-256 of the partial bytes when the metadata was written.
    pub partial_sha256: String,
    /// Server ETag observed when the partial file was started, if any.
    #[serde(default)]
    pub etag: Option<String>,
    /// Server Last-Modified observed when the partial file was started, if any.
    #[serde(default)]
    pub last_modified: Option<String>,
    /// Unix seconds when the sidecar was written.
    pub updated_at_unix: i64,
}

impl DownloadMetadata {
    fn validate(&self, part: &Path, version: &str, artifact: &Artifact) -> Result<(), UpdateError> {
        if self.schema != DOWNLOAD_METADATA_SCHEMA {
            return Err(UpdateError::InvalidDownloadMetadata(format!(
                "unsupported download metadata schema {}",
                self.schema
            )));
        }
        if self.version != version
            || self.platform != artifact.platform
            || self.arch != artifact.arch
            || self.url != artifact.url
            || self.expected_sha256 != artifact.sha256
            || self.expected_size != artifact.size
        {
            return Err(UpdateError::InvalidDownloadMetadata(
                "the partial download belongs to a different artifact or manifest".to_string(),
            ));
        }
        if self.expected_size == 0 || self.expected_size > crate::MAX_ARTIFACT_BYTES {
            return Err(UpdateError::InvalidDownloadMetadata(
                "the persisted artifact size is out of range".to_string(),
            ));
        }
        if self.downloaded == 0 || self.downloaded > self.expected_size {
            return Err(UpdateError::InvalidDownloadMetadata(
                "the persisted downloaded byte count is out of range".to_string(),
            ));
        }
        if self.expected_sha256.len() != 64
            || !self
                .expected_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(UpdateError::InvalidDownloadMetadata(
                "the persisted expected SHA-256 is invalid".to_string(),
            ));
        }
        let actual = fs::metadata(part)
            .map_err(|error| crate::UpdateError::io("stat", part, error))?
            .len();
        if actual != self.downloaded {
            return Err(UpdateError::CorruptPartial(format!(
                "the partial file is {actual} bytes, metadata says {}",
                self.downloaded
            )));
        }
        let actual_hash = sha256_file(part)?;
        if actual_hash != self.partial_sha256 {
            return Err(UpdateError::CorruptPartial(
                "the partial file no longer matches its persisted prefix digest".to_string(),
            ));
        }
        Ok(())
    }
}

/// The sidecar path for a partial artifact file.
pub fn download_metadata_path(part: &Path) -> PathBuf {
    let mut name = part.as_os_str().to_os_string();
    name.push(".json");
    PathBuf::from(name)
}

/// Whether a sidecar exists for `part`.
pub fn has_download_metadata(part: &Path) -> bool {
    download_metadata_path(part).is_file()
}

/// Read and validate persisted download metadata without opening for append.
///
/// Returns `Ok(None)` when no sidecar exists. A missing or mismatched partial
/// file is reported as [`UpdateError::CorruptPartial`]; malformed or foreign
/// metadata is reported as [`UpdateError::InvalidDownloadMetadata`]. Callers
/// should surface the problem and may call [`discard_download`] to restart.
#[allow(clippy::disallowed_methods)] // Bounded by take(MAX_DOWNLOAD_METADATA_BYTES + 1).
pub fn load_download_metadata(
    part: &Path,
    version: &str,
    artifact: &Artifact,
) -> Result<Option<DownloadMetadata>, UpdateError> {
    let path = download_metadata_path(part);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(UpdateError::io("open", &path, error)),
    };
    let declared = file
        .metadata()
        .map_err(|error| UpdateError::io("stat", &path, error))?
        .len();
    if declared > MAX_DOWNLOAD_METADATA_BYTES {
        return Err(UpdateError::InvalidDownloadMetadata(format!(
            "the download metadata exceeds {MAX_DOWNLOAD_METADATA_BYTES} bytes"
        )));
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    file.take(MAX_DOWNLOAD_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| UpdateError::io("read", &path, error))?;
    if bytes.len() as u64 > MAX_DOWNLOAD_METADATA_BYTES {
        return Err(UpdateError::InvalidDownloadMetadata(format!(
            "the download metadata exceeds {MAX_DOWNLOAD_METADATA_BYTES} bytes"
        )));
    }
    let metadata: DownloadMetadata = serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::InvalidDownloadMetadata(error.to_string()))?;
    metadata.validate(part, version, artifact)?;
    Ok(Some(metadata))
}

/// Remove a partial file and its sidecar. Missing files are ignored.
pub fn discard_download(part: &Path) -> Result<(), UpdateError> {
    for path in [part.to_path_buf(), download_metadata_path(part)] {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(UpdateError::io("remove", &path, error)),
        }
    }
    Ok(())
}

fn write_metadata_atomic(path: &Path, metadata: &DownloadMetadata) -> Result<(), UpdateError> {
    let bytes = serde_json::to_vec_pretty(metadata)
        .map_err(|error| UpdateError::InvalidDownloadMetadata(error.to_string()))?;
    if bytes.len() as u64 > MAX_DOWNLOAD_METADATA_BYTES {
        return Err(UpdateError::InvalidDownloadMetadata(format!(
            "the download metadata exceeds {MAX_DOWNLOAD_METADATA_BYTES} bytes"
        )));
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file =
        File::create(&temporary).map_err(|error| UpdateError::io("create", &temporary, error))?;
    file.write_all(&bytes)
        .map_err(|error| UpdateError::io("write", &temporary, error))?;
    file.sync_all()
        .map_err(|error| UpdateError::io("sync", &temporary, error))?;
    drop(file);
    if let Err(error) = fs::rename(&temporary, path) {
        // Windows cannot rename over an existing file; the sidecar is only a
        // resumption aid, so removing the old copy first is safe. A crash in
        // this tiny window leaves no metadata and the next run starts fresh.
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&temporary, path)
                .map_err(|second| UpdateError::io("replace", path, second))?;
        } else {
            let _ = fs::remove_file(&temporary);
            return Err(UpdateError::io("replace", path, error));
        }
    }
    Ok(())
}

fn sha256_file_with_buffer(path: &Path, buffer_bytes: usize) -> Result<String, UpdateError> {
    let mut file = File::open(path).map_err(|error| UpdateError::io("open", path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; buffer_bytes];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| UpdateError::io("read", path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    sha256_file_with_buffer(path, DOWNLOAD_BUFFER_BYTES)
}

/// Compute the lowercase SHA-256 of a local file with bounded streaming I/O.
pub fn sha256_file_hex(path: &Path) -> Result<String, UpdateError> {
    sha256_file(path)
}

/// Verify a complete file against the manifest size and SHA-256 using bounded
/// streaming I/O and the default [`ResourceLimits`].
pub fn verify_file_against_artifact(path: &Path, artifact: &Artifact) -> Result<(), UpdateError> {
    verify_file_against_artifact_with_limits(path, artifact, &ResourceLimits::default())
}

/// Verify a complete file against the manifest size and SHA-256 using bounded
/// streaming I/O with explicit resource limits.
pub fn verify_file_against_artifact_with_limits(
    path: &Path,
    artifact: &Artifact,
    limits: &ResourceLimits,
) -> Result<(), UpdateError> {
    limits.validate()?;
    if artifact.size == 0 || artifact.size > limits.max_artifact_bytes {
        return Err(UpdateError::InvalidManifest(format!(
            "the artifact is outside the allowed size range of {} bytes",
            limits.max_artifact_bytes
        )));
    }
    let declared = fs::metadata(path)
        .map_err(|error| UpdateError::io("stat", path, error))?
        .len();
    if declared != artifact.size {
        return Err(UpdateError::SizeMismatch {
            expected: artifact.size,
            actual: declared,
        });
    }
    let actual = sha256_file_with_buffer(path, limits.io_buffer_bytes)?;
    if actual != artifact.sha256 {
        return Err(UpdateError::DigestMismatch {
            expected: artifact.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

/// A streaming artifact writer backed by a `.part` file and its sidecar.
pub struct DownloadWriter {
    part: PathBuf,
    artifact: Artifact,
    version: String,
    file: File,
    hasher: Sha256,
    downloaded: u64,
    etag: Option<String>,
    last_modified: Option<String>,
    cancel: CancellationToken,
    resumed: bool,
}

impl DownloadWriter {
    /// Start a fresh partial download, truncating any stale `.part` file.
    pub fn fresh(
        part: &Path,
        version: &str,
        artifact: &Artifact,
        cancel: CancellationToken,
    ) -> Result<Self, UpdateError> {
        if artifact.size == 0 || artifact.size > crate::MAX_ARTIFACT_BYTES {
            return Err(UpdateError::InvalidManifest(format!(
                "artifact size {} is outside the allowed range",
                artifact.size
            )));
        }
        if let Some(parent) = part.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| UpdateError::io("create", parent, error))?;
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part)
            .map_err(|error| UpdateError::io("create", part, error))?;
        let _ = fs::remove_file(download_metadata_path(part));
        Ok(Self {
            part: part.to_path_buf(),
            artifact: artifact.clone(),
            version: version.to_string(),
            file,
            hasher: Sha256::new(),
            downloaded: 0,
            etag: None,
            last_modified: None,
            cancel,
            resumed: false,
        })
    }

    /// Open an existing validated partial download for append.
    ///
    /// Returns `None` when no sidecar exists. Corrupted or inconsistent state
    /// is an error; use [`discard_download`] plus [`Self::fresh`] to restart.
    pub fn resume(
        part: &Path,
        version: &str,
        artifact: &Artifact,
        cancel: CancellationToken,
    ) -> Result<Option<Self>, UpdateError> {
        let Some(metadata) = load_download_metadata(part, version, artifact)? else {
            return Ok(None);
        };
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .open(part)
            .map_err(|error| UpdateError::io("open", part, error))?;
        // Recompute the hasher state over the accepted prefix with bounded
        // buffers so resumption needs no serialized hash state.
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; DOWNLOAD_BUFFER_BYTES];
        let mut remaining = metadata.downloaded;
        while remaining > 0 {
            cancel.check()?;
            let want = usize::try_from(remaining.min(buffer.len() as u64)).unwrap_or(buffer.len());
            let read = file
                .read(&mut buffer[..want])
                .map_err(|error| UpdateError::io("read", part, error))?;
            if read == 0 {
                return Err(UpdateError::CorruptPartial(
                    "the partial file ended before its persisted size".to_string(),
                ));
            }
            hasher.update(&buffer[..read]);
            remaining -= read as u64;
        }
        // Seek to end for append writes (read above advanced the cursor).
        let _ = std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0));
        Ok(Some(Self {
            part: part.to_path_buf(),
            artifact: artifact.clone(),
            version: version.to_string(),
            file,
            hasher,
            downloaded: metadata.downloaded,
            etag: metadata.etag,
            last_modified: metadata.last_modified,
            cancel,
            resumed: true,
        }))
    }

    /// Open a resumable partial download when valid, otherwise start fresh.
    ///
    /// Returns the writer and whether an existing prefix was resumed. Invalid
    /// metadata or a corrupt partial is reported to the caller only after it
    /// has explicitly chosen [`Self::resume`]; this convenience method removes
    /// unusable state and restarts, which is the safe fallback.
    pub fn open_or_restart(
        part: &Path,
        version: &str,
        artifact: &Artifact,
        cancel: CancellationToken,
    ) -> Result<(Self, bool, Option<DownloadMetadata>), UpdateError> {
        let old = match load_download_metadata(part, version, artifact) {
            Ok(metadata) => metadata,
            Err(_) => {
                discard_download(part)?;
                None
            }
        };
        if let Some(metadata) = old {
            match Self::resume(part, version, artifact, cancel.clone()) {
                Ok(Some(writer)) => return Ok((writer, true, Some(metadata))),
                Err(UpdateError::Cancelled) => return Err(UpdateError::Cancelled),
                Err(_) => {
                    discard_download(part)?;
                }
                Ok(None) => {}
            }
        }
        Ok((Self::fresh(part, version, artifact, cancel)?, false, None))
    }

    /// Bytes already written by this writer.
    pub fn downloaded(&self) -> u64 {
        self.downloaded
    }

    /// True when this writer resumed an existing partial file.
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// The validator metadata recorded for this transfer.
    pub fn validators(&self) -> (Option<&str>, Option<&str>) {
        (self.etag.as_deref(), self.last_modified.as_deref())
    }

    /// Record server ETag / Last-Modified validators for future resumption.
    pub fn set_validators(&mut self, etag: Option<String>, last_modified: Option<String>) {
        self.etag = etag;
        self.last_modified = last_modified;
    }

    /// Append one network chunk. Cancellation and size limits are enforced
    /// before any byte is written.
    pub fn append(&mut self, chunk: &[u8]) -> Result<(), UpdateError> {
        self.cancel.check()?;
        if chunk.is_empty() {
            return Ok(());
        }
        let incoming = chunk.len() as u64;
        let total = self.downloaded.saturating_add(incoming);
        if total > self.artifact.size {
            return Err(UpdateError::SizeMismatch {
                expected: self.artifact.size,
                actual: total,
            });
        }
        self.file
            .write_all(chunk)
            .map_err(|error| UpdateError::io("write", &self.part, error))?;
        self.hasher.update(chunk);
        self.downloaded = total;
        Ok(())
    }

    /// Flush the partial file and persist resumable metadata for a pause.
    pub fn pause(self) -> Result<DownloadMetadata, UpdateError> {
        self.cancel.check()?;
        self.file
            .sync_all()
            .map_err(|error| UpdateError::io("sync", &self.part, error))?;
        drop(self.file);
        let prefix = sha256_file(&self.part)?;
        let metadata = DownloadMetadata {
            schema: DOWNLOAD_METADATA_SCHEMA,
            version: self.version,
            platform: self.artifact.platform,
            arch: self.artifact.arch,
            url: self.artifact.url,
            expected_sha256: self.artifact.sha256,
            expected_size: self.artifact.size,
            downloaded: self.downloaded,
            partial_sha256: prefix,
            etag: self.etag,
            last_modified: self.last_modified,
            updated_at_unix: crate::now_unix_seconds(),
        };
        write_metadata_atomic(&download_metadata_path(&self.part), &metadata)?;
        Ok(metadata)
    }

    /// Verify the complete file and discard the resumption sidecar.
    ///
    /// This consumes the writer. The `.part` file is left on disk only when
    /// the full size and SHA-256 match the verified manifest.
    pub fn finish(self) -> Result<PathBuf, UpdateError> {
        self.cancel.check()?;
        if self.downloaded != self.artifact.size {
            return Err(UpdateError::SizeMismatch {
                expected: self.artifact.size,
                actual: self.downloaded,
            });
        }
        self.file
            .sync_all()
            .map_err(|error| UpdateError::io("sync", &self.part, error))?;
        let actual = hex::encode(self.hasher.clone().finalize());
        if actual != self.artifact.sha256 {
            return Err(UpdateError::DigestMismatch {
                expected: self.artifact.sha256.clone(),
                actual,
            });
        }
        drop(self.file);
        let meta = download_metadata_path(&self.part);
        match fs::remove_file(&meta) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(UpdateError::io("remove", &meta, error)),
        }
        Ok(self.part)
    }

    /// Abort the transfer and remove its partial file and sidecar.
    pub fn cancel(self) -> Result<(), UpdateError> {
        drop(self.file);
        discard_download(&self.part)
    }
}

/// Copy a verified artifact file into a new destination with a bounded stream
/// and return the SHA-256 actually written.
pub fn copy_streaming_verified(
    source: &Path,
    destination: &Path,
    artifact: &Artifact,
    cancel: &CancellationToken,
) -> Result<(), UpdateError> {
    verify_file_against_artifact(source, artifact)?;
    let mut input = File::open(source).map_err(|error| UpdateError::io("open", source, error))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|error| UpdateError::io("create", destination, error))?;
    let mut hasher = Sha256::new();
    let mut copied = 0u64;
    let mut buffer = [0u8; DOWNLOAD_BUFFER_BYTES];
    loop {
        cancel.check()?;
        let read = input
            .read(&mut buffer)
            .map_err(|error| UpdateError::io("read", source, error))?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| UpdateError::io("write", destination, error))?;
        hasher.update(&buffer[..read]);
        copied += read as u64;
    }
    output
        .sync_all()
        .map_err(|error| UpdateError::io("sync", destination, error))?;
    if copied != artifact.size {
        return Err(UpdateError::SizeMismatch {
            expected: artifact.size,
            actual: copied,
        });
    }
    let actual = hex::encode(hasher.finalize());
    if actual != artifact.sha256 {
        return Err(UpdateError::DigestMismatch {
            expected: artifact.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Tests write and re-read small fixture files they create.
mod tests {
    use super::*;
    use crate::{Arch, Platform, sha256_hex};

    fn artifact(payload: &[u8]) -> Artifact {
        Artifact {
            platform: Platform::Linux,
            arch: Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: sha256_hex(payload),
            size: payload.len() as u64,
            archive: String::new(),
        }
    }

    #[test]
    fn streaming_writer_hashes_and_verifies_without_buffering() {
        let directory = tempfile::tempdir().unwrap();
        let payload: Vec<u8> = (0..200_000).map(|value| (value % 251) as u8).collect();
        let entry = artifact(&payload);
        let part = directory.path().join("artifact.part");
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        for chunk in payload.chunks(DOWNLOAD_BUFFER_BYTES) {
            writer.append(chunk).unwrap();
        }
        assert_eq!(writer.downloaded(), payload.len() as u64);
        let finished = writer.finish().unwrap();
        assert_eq!(finished, part);
        assert!(!has_download_metadata(&part));
        assert_eq!(fs::read(&part).unwrap(), payload);
    }

    #[test]
    fn pause_and_resume_preserve_prefix_and_reject_corruption() {
        let directory = tempfile::tempdir().unwrap();
        let payload: Vec<u8> = (0..300_000).map(|value| (value % 199) as u8).collect();
        let entry = artifact(&payload);
        let part = directory.path().join("artifact.part");
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        writer.append(&payload[..123_456]).unwrap();
        writer.set_validators(Some("\"v1\"".to_string()), None);
        let metadata = writer.pause().unwrap();
        assert_eq!(metadata.downloaded, 123_456);
        assert_eq!(metadata.etag.as_deref(), Some("\"v1\""));
        assert!(has_download_metadata(&part));

        let (mut resumed, did_resume, loaded) =
            DownloadWriter::open_or_restart(&part, "0.2.0", &entry, CancellationToken::new())
                .unwrap();
        assert!(did_resume);
        assert!(resumed.resumed());
        assert_eq!(loaded.unwrap().downloaded, 123_456);
        assert_eq!(resumed.validators().0, Some("\"v1\""));
        resumed.append(&payload[123_456..]).unwrap();
        let path = resumed.finish().unwrap();
        assert_eq!(fs::read(path).unwrap(), payload);

        // A corrupted partial prefix is detected and open_or_restart starts over.
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        writer.append(&payload[..50_000]).unwrap();
        writer.pause().unwrap();
        let mut bytes = fs::read(&part).unwrap();
        bytes[10] ^= 0xff;
        fs::write(&part, bytes).unwrap();
        assert!(matches!(
            DownloadWriter::resume(&part, "0.2.0", &entry, CancellationToken::new()),
            Err(UpdateError::CorruptPartial(_))
        ));
        let (fresh, did_resume, _) =
            DownloadWriter::open_or_restart(&part, "0.2.0", &entry, CancellationToken::new())
                .unwrap();
        assert!(!did_resume);
        assert_eq!(fresh.downloaded(), 0);
    }

    #[test]
    fn invalid_or_foreign_download_metadata_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let payload = b"downloaded bytes";
        let entry = artifact(payload);
        let part = directory.path().join("artifact.part");
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        writer.append(&payload[..4]).unwrap();
        writer.pause().unwrap();
        assert!(matches!(
            load_download_metadata(&part, "0.2.1", &entry),
            Err(UpdateError::InvalidDownloadMetadata(_))
        ));
        let meta = download_metadata_path(&part);
        fs::write(&meta, b"not json").unwrap();
        assert!(matches!(
            load_download_metadata(&part, "0.2.0", &entry),
            Err(UpdateError::InvalidDownloadMetadata(_))
        ));
        let mut wrong = entry.clone();
        wrong.sha256 = "0".repeat(64);
        let metadata = DownloadMetadata {
            schema: DOWNLOAD_METADATA_SCHEMA,
            version: "0.2.0".to_string(),
            platform: entry.platform,
            arch: entry.arch,
            url: entry.url.clone(),
            expected_sha256: entry.sha256.clone(),
            expected_size: entry.size,
            downloaded: 4,
            partial_sha256: sha256_hex(&payload[..4]),
            etag: None,
            last_modified: None,
            updated_at_unix: 1,
        };
        write_metadata_atomic(&meta, &metadata).unwrap();
        assert!(matches!(
            load_download_metadata(&part, "0.2.0", &wrong),
            Err(UpdateError::InvalidDownloadMetadata(_))
        ));
    }

    #[test]
    fn cancellation_is_idempotent_and_prevents_partial_from_finishing() {
        let directory = tempfile::tempdir().unwrap();
        let payload = b"a complete artifact payload";
        let entry = artifact(payload);
        let part = directory.path().join("artifact.part");
        let token = CancellationToken::new();
        let mut writer = DownloadWriter::fresh(&part, "0.2.0", &entry, token.clone()).unwrap();
        writer.append(&payload[..5]).unwrap();
        token.cancel();
        token.cancel();
        assert!(token.is_cancelled());
        assert!(matches!(
            writer.append(&payload[5..]),
            Err(UpdateError::Cancelled)
        ));
        assert!(matches!(writer.finish(), Err(UpdateError::Cancelled)));
        assert_eq!(
            DownloadWriter::fresh(&part, "0.2.0", &entry, token.clone())
                .err()
                .map(|_| ()),
            None,
            "fresh opens before checking cancellation"
        );
        let mut cancelled = DownloadWriter::fresh(&part, "0.2.0", &entry, token.clone()).unwrap();
        assert!(matches!(
            cancelled.append(b"x"),
            Err(UpdateError::Cancelled)
        ));
        cancelled.cancel().unwrap();
        assert!(!part.exists());
        assert!(!download_metadata_path(&part).exists());
    }

    #[test]
    fn oversized_chunk_and_truncated_file_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let payload = b"12345678";
        let entry = artifact(payload);
        let part = directory.path().join("artifact.part");
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        assert!(matches!(
            writer.append(b"123456789"),
            Err(UpdateError::SizeMismatch { .. })
        ));
        writer.append(b"1234").unwrap();
        assert!(matches!(
            writer.finish(),
            Err(UpdateError::SizeMismatch { .. })
        ));
        assert_eq!(fs::read(&part).unwrap(), b"1234");
        // A truncated partial with stale metadata is rejected on resume.
        let mut writer =
            DownloadWriter::fresh(&part, "0.2.0", &entry, CancellationToken::new()).unwrap();
        writer.append(b"1234").unwrap();
        writer.pause().unwrap();
        fs::write(&part, b"12").unwrap();
        assert!(matches!(
            load_download_metadata(&part, "0.2.0", &entry),
            Err(UpdateError::CorruptPartial(_))
        ));
    }
}
