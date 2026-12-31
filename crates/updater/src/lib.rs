//! Signed update manifests, verified artifacts and staged installation.
//!
//! The update feed is a JSON envelope:
//!
//! ```json
//! { "payload": "<base64 of the manifest JSON>", "signature": "<base64 Ed25519 signature>" }
//! ```
//!
//! The signature covers the exact decoded payload bytes, so there is no JSON
//! canonicalisation step that two implementations could disagree about. The
//! trust anchor is an Ed25519 public key supplied by the caller (never a
//! private key; this crate contains no embedded key and no signing secret).
//!
//! Security properties enforced before any update is considered usable:
//!
//! - the envelope is capped at [`MAX_MANIFEST_BYTES`] before it is parsed;
//! - the Ed25519 signature is verified with `ring` against the trust anchor;
//! - the payload must match [`SCHEMA_VERSION`], carry a valid semantic version
//!   and channel, and list at least one artifact;
//! - artifact URLs must be `https://` without embedded credentials;
//! - SHA-256 values are exactly 64 lowercase hexadecimal characters;
//! - artifact platform/architecture pairs are unique;
//! - downloaded bytes must match the declared size and SHA-256 before staging.
//!
//! The crate performs no network I/O. Fetching the envelope and artifact is
//! the caller's job (the desktop shell does it behind the explicit update
//! action and the offline gate), and every byte is re-verified here before it
//! can be staged.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// The only manifest schema this crate accepts.
pub const SCHEMA_VERSION: u32 = 1;
/// Maximum envelope size accepted for parsing, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
/// Maximum artifact size accepted, in bytes.
pub const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum decoded signature size, in bytes.
pub const MAX_SIGNATURE_BYTES: usize = 64;

/// A release channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Stable releases only.
    Stable,
    /// Preview releases.
    Beta,
    /// Development builds.
    Nightly,
}

impl Channel {
    /// Every channel, in display order.
    pub const ALL: [Channel; 3] = [Channel::Stable, Channel::Beta, Channel::Nightly];

    /// The canonical lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Nightly => "nightly",
        }
    }

    /// Parse a channel name case-insensitively.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|channel| channel.as_str().eq_ignore_ascii_case(value.trim()))
    }
}

impl std::fmt::Display for Channel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A supported operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Linux.
    Linux,
    /// Windows.
    Windows,
    /// macOS.
    Macos,
}

impl Platform {
    /// The platform this binary was compiled for, if recognised.
    pub fn current() -> Option<Self> {
        if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else if cfg!(target_os = "windows") {
            Some(Self::Windows)
        } else if cfg!(target_os = "macos") {
            Some(Self::Macos)
        } else {
            None
        }
    }

    /// The canonical name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Macos => "macos",
        }
    }

    /// Parse a platform name.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "linux" => Some(Self::Linux),
            "windows" => Some(Self::Windows),
            "macos" | "darwin" => Some(Self::Macos),
            _ => None,
        }
    }
}

impl std::fmt::Display for Platform {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A supported CPU architecture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Arch {
    /// 64-bit x86, serialized as `x86_64`.
    #[serde(rename = "x86_64")]
    X8664,
    /// 64-bit ARM, serialized as `aarch64`.
    #[serde(rename = "aarch64")]
    Aarch64,
}

impl Arch {
    /// The architecture this binary was compiled for, if recognised.
    pub fn current() -> Option<Self> {
        if cfg!(target_arch = "x86_64") {
            Some(Self::X8664)
        } else if cfg!(target_arch = "aarch64") {
            Some(Self::Aarch64)
        } else {
            None
        }
    }

    /// The canonical name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X8664 => "x86_64",
            Self::Aarch64 => "aarch64",
        }
    }

    /// Parse an architecture name.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "x86_64" | "amd64" => Some(Self::X8664),
            "aarch64" | "arm64" => Some(Self::Aarch64),
            _ => None,
        }
    }
}

impl std::fmt::Display for Arch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One downloadable artifact listed in a manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Operating system.
    pub platform: Platform,
    /// CPU architecture.
    pub arch: Arch,
    /// HTTPS download URL.
    pub url: String,
    /// Lowercase hexadecimal SHA-256 digest of the artifact bytes.
    pub sha256: String,
    /// Exact artifact size in bytes.
    pub size: u64,
    /// Short format label, for example `tar.gz` or `zip`.
    #[serde(default)]
    pub archive: String,
}

impl Artifact {
    /// A safe local file name for this artifact, derived from the URL's last
    /// path segment and the target triple.
    pub fn file_name(&self) -> String {
        let candidate = self
            .url
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .split(['?', '#'])
            .next()
            .unwrap_or_default();
        if is_safe_file_name(candidate) {
            candidate.to_string()
        } else {
            format!(
                "subtitle-edit-{}-{}.bin",
                self.platform.as_str(),
                self.arch.as_str()
            )
        }
    }

    /// True when `sha256` is 64 lowercase hexadecimal characters.
    pub fn has_valid_digest_shape(&self) -> bool {
        self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }
}

/// The signed release manifest payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    /// Must equal [`SCHEMA_VERSION`].
    pub schema: u32,
    /// The release version, for example `0.2.0`.
    pub version: String,
    /// The channel this release belongs to.
    pub channel: Channel,
    /// Publication timestamp, informational.
    #[serde(default)]
    pub published_at: String,
    /// Release notes, informational.
    #[serde(default)]
    pub notes: String,
    /// HTTPS URL of the full release notes, when the release publishes one.
    #[serde(default)]
    pub notes_url: String,
    /// Oldest client version this release supports directly, when declared.
    #[serde(default)]
    pub min_supported_version: String,
    /// True when the release carries a security fix that should not wait.
    #[serde(default)]
    pub mandatory: bool,
    /// Downloadable artifacts.
    pub artifacts: Vec<Artifact>,
}

impl UpdateManifest {
    /// The parsed semantic version.
    pub fn parsed_version(&self) -> Result<Version, UpdateError> {
        Version::parse(&self.version)
            .map_err(|_| UpdateError::InvalidManifest(format!("invalid version {}", self.version)))
    }

    /// The artifact for one platform and architecture, if listed.
    pub fn artifact_for(&self, platform: Platform, arch: Arch) -> Option<&Artifact> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.platform == platform && artifact.arch == arch)
    }
}

/// A manifest whose signature and structure have been verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedManifest {
    /// The verified payload.
    pub manifest: UpdateManifest,
    /// SHA-256 of the exact signed payload bytes, as lowercase hex.
    pub payload_sha256: String,
    /// SHA-256 of the trust anchor bytes, as lowercase hex.
    pub key_fingerprint: String,
}

/// The outcome of checking a verified manifest for a running client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    /// The listed release is newer and has an artifact for this target.
    UpdateAvailable {
        /// The release version.
        version: String,
        /// The matching artifact.
        artifact: Artifact,
    },
    /// The client is already at or above the listed version.
    UpToDate {
        /// The release version from the manifest.
        version: String,
    },
}

impl CheckOutcome {
    /// True when [`Self::UpdateAvailable`].
    pub fn is_update_available(&self) -> bool {
        matches!(self, Self::UpdateAvailable { .. })
    }
}

/// Why an update operation was refused.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// The envelope exceeded [`MAX_MANIFEST_BYTES`].
    #[error("the update manifest is larger than {MAX_MANIFEST_BYTES} bytes")]
    ManifestTooLarge,
    /// The envelope was not the expected JSON shape.
    #[error("the update envelope is malformed: {0}")]
    MalformedEnvelope(String),
    /// A base64 field could not be decoded.
    #[error("the update {field} is not valid base64")]
    InvalidEncoding {
        /// Which field failed.
        field: &'static str,
    },
    /// The trust anchor is not a 32-byte Ed25519 public key.
    #[error("the update trust anchor is not a 32-byte Ed25519 public key")]
    InvalidPublicKey,
    /// The signature did not verify against the trust anchor.
    #[error("the update manifest signature is invalid")]
    InvalidSignature,
    /// The payload failed structural validation.
    #[error("the update manifest is invalid: {0}")]
    InvalidManifest(String),
    /// The payload used a schema this crate does not understand.
    #[error("unsupported update manifest schema {0}")]
    UnsupportedSchema(u32),
    /// The manifest belongs to another channel.
    #[error("the update manifest is for the {found} channel, not {expected}")]
    ChannelMismatch {
        /// The channel the client follows.
        expected: Channel,
        /// The channel named by the manifest.
        found: Channel,
    },
    /// No artifact matches this platform and architecture.
    #[error("no update artifact for {platform}/{arch}")]
    NoArtifactForTarget {
        /// The wanted platform.
        platform: Platform,
        /// The wanted architecture.
        arch: Arch,
    },
    /// A URL was not an acceptable HTTPS URL.
    #[error("the update URL is not acceptable: {0}")]
    InsecureUrl(String),
    /// Downloaded bytes did not match the declared size.
    #[error("the artifact is {actual} bytes, expected {expected}")]
    SizeMismatch {
        /// Declared size.
        expected: u64,
        /// Actual size.
        actual: u64,
    },
    /// Downloaded bytes did not match the declared digest.
    #[error("the artifact digest is {actual}, expected {expected}")]
    DigestMismatch {
        /// Declared digest.
        expected: String,
        /// Actual digest.
        actual: String,
    },
    /// A supplied file name could escape the staging directory.
    #[error("the artifact file name is unsafe: {0}")]
    UnsafeFileName(String),
    /// A generated recovery path already exists.
    #[error("the rollback path already exists: {0}")]
    BackupExists(PathBuf),
    /// No backup exists to roll back to.
    #[error("no rollback backup exists at {0}")]
    NoBackup(PathBuf),
    /// The target lives in a system-managed installation that must be updated
    /// through its package manager or installer, not overwritten in place.
    #[error(
        "the update cannot replace the package-managed installation at {0}; use the system package manager or the platform installer"
    )]
    PackageManaged(PathBuf),
    /// A filesystem operation failed.
    #[error("failed to {operation} {path}: {source}")]
    Io {
        /// What was attempted.
        operation: &'static str,
        /// The affected path.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
}

impl UpdateError {
    fn io(operation: &'static str, path: &Path, source: io::Error) -> Self {
        Self::Io {
            operation,
            path: path.to_path_buf(),
            source,
        }
    }
}

/// The JSON envelope carrying the signed payload.
#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

fn decode_public_key(public_key_base64: &str) -> Result<Vec<u8>, UpdateError> {
    let key =
        BASE64
            .decode(public_key_base64.trim())
            .map_err(|_| UpdateError::InvalidEncoding {
                field: "public key",
            })?;
    if key.len() != 32 {
        return Err(UpdateError::InvalidPublicKey);
    }
    Ok(key)
}

/// The SHA-256 fingerprint of a base64 Ed25519 trust anchor, as lowercase hex.
pub fn trust_anchor_fingerprint(public_key_base64: &str) -> Result<String, UpdateError> {
    let key = decode_public_key(public_key_base64)?;
    Ok(hex::encode(Sha256::digest(&key)))
}

/// Verify an envelope against a base64 Ed25519 public key.
///
/// `bytes` is the complete JSON envelope; the signature covers the decoded
/// payload bytes.
pub fn verify_manifest(
    bytes: &[u8],
    public_key_base64: &str,
) -> Result<VerifiedManifest, UpdateError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    let public_key = decode_public_key(public_key_base64)?;
    let envelope: Envelope = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::MalformedEnvelope(error.to_string()))?;
    let payload = BASE64
        .decode(envelope.payload.trim())
        .map_err(|_| UpdateError::InvalidEncoding { field: "payload" })?;
    let signature = BASE64
        .decode(envelope.signature.trim())
        .map_err(|_| UpdateError::InvalidEncoding { field: "signature" })?;
    if signature.len() != MAX_SIGNATURE_BYTES {
        return Err(UpdateError::InvalidSignature);
    }
    if payload.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    UnparsedPublicKey::new(&ED25519, &public_key)
        .verify(&payload, &signature)
        .map_err(|_| UpdateError::InvalidSignature)?;
    let manifest: UpdateManifest = serde_json::from_slice(&payload)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    validate_manifest(&manifest)?;
    let payload_sha256 = hex::encode(Sha256::digest(&payload));
    let key_fingerprint = hex::encode(Sha256::digest(&public_key));
    Ok(VerifiedManifest {
        manifest,
        payload_sha256,
        key_fingerprint,
    })
}

/// Create a signed envelope from payload JSON bytes and a PKCS#8 Ed25519 key.
///
/// This is release-tooling support: the caller supplies the private key from
/// its own secret store. Nothing in this repository embeds a key.
pub fn sign_envelope(payload: &[u8], pkcs8_der: &[u8]) -> Result<Vec<u8>, UpdateError> {
    if payload.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    let key_pair =
        Ed25519KeyPair::from_pkcs8(pkcs8_der).map_err(|_| UpdateError::InvalidPublicKey)?;
    let signature = key_pair.sign(payload);
    let envelope = Envelope {
        payload: BASE64.encode(payload),
        signature: BASE64.encode(signature.as_ref()),
    };
    serde_json::to_vec_pretty(&envelope)
        .map_err(|error| UpdateError::MalformedEnvelope(error.to_string()))
}

/// Generate a fresh Ed25519 key pair as PKCS#8 DER; returns `(pkcs8, public_base64)`.
///
/// Intended for first-time trust-anchor setup and tests, never for automatic
/// key rotation inside the application.
pub fn generate_key_pair() -> Result<(Vec<u8>, String), UpdateError> {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).map_err(|_| UpdateError::InvalidPublicKey)?;
    let key_pair =
        Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).map_err(|_| UpdateError::InvalidPublicKey)?;
    Ok((
        pkcs8.as_ref().to_vec(),
        BASE64.encode(key_pair.public_key().as_ref()),
    ))
}

/// Validate a manifest payload's structure and policies.
pub fn validate_manifest(manifest: &UpdateManifest) -> Result<(), UpdateError> {
    if manifest.schema != SCHEMA_VERSION {
        return Err(UpdateError::UnsupportedSchema(manifest.schema));
    }
    manifest.parsed_version()?;
    if manifest.artifacts.is_empty() {
        return Err(UpdateError::InvalidManifest(
            "the manifest lists no artifacts".to_string(),
        ));
    }
    if !manifest.notes_url.is_empty() {
        validate_artifact_url(&manifest.notes_url)?;
    }
    if !manifest.min_supported_version.trim().is_empty() {
        Version::parse(manifest.min_supported_version.trim()).map_err(|_| {
            UpdateError::InvalidManifest(format!(
                "invalid minimum supported version {}",
                manifest.min_supported_version
            ))
        })?;
    }
    let mut seen = Vec::with_capacity(manifest.artifacts.len());
    for artifact in &manifest.artifacts {
        if !artifact.has_valid_digest_shape() {
            return Err(UpdateError::InvalidManifest(format!(
                "{} has an invalid SHA-256 digest",
                artifact.url
            )));
        }
        if artifact.size == 0 || artifact.size > MAX_ARTIFACT_BYTES {
            return Err(UpdateError::InvalidManifest(format!(
                "{} has an invalid size",
                artifact.url
            )));
        }
        validate_artifact_url(&artifact.url)?;
        let target = (artifact.platform, artifact.arch);
        if seen.contains(&target) {
            return Err(UpdateError::InvalidManifest(format!(
                "duplicate artifact for {}/{}",
                artifact.platform.as_str(),
                artifact.arch.as_str()
            )));
        }
        seen.push(target);
    }
    Ok(())
}

/// Accept only `https://` URLs with a host and no whitespace, control
/// characters or embedded credentials.
pub fn validate_artifact_url(url: &str) -> Result<(), UpdateError> {
    let trimmed = url.trim();
    if trimmed != url || url.is_empty() {
        return Err(UpdateError::InsecureUrl(
            "the URL is empty or has surrounding whitespace".to_string(),
        ));
    }
    if url.chars().any(char::is_whitespace) || url.chars().any(char::is_control) {
        return Err(UpdateError::InsecureUrl(
            "the URL contains whitespace or control characters".to_string(),
        ));
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(UpdateError::InsecureUrl(
            "only https:// URLs are allowed".to_string(),
        ));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() {
        return Err(UpdateError::InsecureUrl("the URL has no host".to_string()));
    }
    if authority.contains('@') {
        return Err(UpdateError::InsecureUrl(
            "the URL must not carry embedded credentials".to_string(),
        ));
    }
    Ok(())
}

/// Decide whether a verified manifest offers a newer release for `current`.
///
/// The manifest channel must match `channel`; a stable client never accepts a
/// beta manifest and vice versa. A missing artifact for the target is an error
/// rather than silently falling back to another platform.
pub fn check_for_update(
    manifest: &UpdateManifest,
    current_version: &str,
    channel: Channel,
    platform: Platform,
    arch: Arch,
) -> Result<CheckOutcome, UpdateError> {
    validate_manifest(manifest)?;
    if manifest.channel != channel {
        return Err(UpdateError::ChannelMismatch {
            expected: channel,
            found: manifest.channel,
        });
    }
    let current = Version::parse(current_version.trim()).map_err(|_| {
        UpdateError::InvalidManifest(format!("invalid current version {current_version}"))
    })?;
    let candidate = manifest.parsed_version()?;
    if candidate <= current {
        return Ok(CheckOutcome::UpToDate {
            version: manifest.version.clone(),
        });
    }
    let artifact = manifest
        .artifact_for(platform, arch)
        .ok_or(UpdateError::NoArtifactForTarget { platform, arch })?;
    Ok(CheckOutcome::UpdateAvailable {
        version: manifest.version.clone(),
        artifact: artifact.clone(),
    })
}

/// Compute lowercase hexadecimal SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Verify downloaded artifact bytes against the manifest entry.
pub fn verify_artifact_bytes(artifact: &Artifact, bytes: &[u8]) -> Result<(), UpdateError> {
    if !artifact.has_valid_digest_shape() {
        return Err(UpdateError::InvalidManifest(format!(
            "{} has an invalid SHA-256 digest",
            artifact.url
        )));
    }
    let actual_size = bytes.len() as u64;
    if actual_size != artifact.size {
        return Err(UpdateError::SizeMismatch {
            expected: artifact.size,
            actual: actual_size,
        });
    }
    if actual_size > MAX_ARTIFACT_BYTES {
        return Err(UpdateError::InvalidManifest(
            "the artifact is larger than the allowed maximum".to_string(),
        ));
    }
    let actual = sha256_hex(bytes);
    if actual != artifact.sha256 {
        return Err(UpdateError::DigestMismatch {
            expected: artifact.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

/// Whether `name` is a single path component made of ASCII letters, digits,
/// `.`, `_` and `-`, without leading `-` or a `..` sequence.
pub fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.starts_with('-')
        && !name.contains("..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Write verified artifact bytes into `directory` under `file_name`.
///
/// The directory is created if missing. The file is written with
/// `create_new(true)` so an attacker cannot pre-plant a symlink or file at the
/// staging path; an existing path is refused as an I/O error.
pub fn stage_artifact(
    directory: &Path,
    file_name: &str,
    artifact: &Artifact,
    bytes: &[u8],
) -> Result<PathBuf, UpdateError> {
    verify_artifact_bytes(artifact, bytes)?;
    if !is_safe_file_name(file_name) {
        return Err(UpdateError::UnsafeFileName(file_name.to_string()));
    }
    fs::create_dir_all(directory).map_err(|error| UpdateError::io("create", directory, error))?;
    let path = directory.join(file_name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| UpdateError::io("create", &path, error))?;
    use std::io::Write as _;
    file.write_all(bytes)
        .map_err(|error| UpdateError::io("write", &path, error))?;
    file.sync_all()
        .map_err(|error| UpdateError::io("sync", &path, error))?;
    Ok(path)
}

/// Replace `target` with `staged`, keeping the old file at `backup`.
///
/// `staged` must be on the same filesystem as `target` so the replacement is
/// an atomic rename. A pre-existing `backup` is refused rather than silently
/// overwritten. If the second rename fails the old file is restored.
pub fn apply_staged(staged: &Path, target: &Path, backup: &Path) -> Result<(), UpdateError> {
    if !staged.is_file() {
        return Err(UpdateError::io(
            "find staged file",
            staged,
            io::Error::new(io::ErrorKind::NotFound, "the staged file does not exist"),
        ));
    }
    if backup.exists() {
        return Err(UpdateError::BackupExists(backup.to_path_buf()));
    }
    let target_existed = target.exists();
    if target_existed {
        fs::rename(target, backup).map_err(|error| UpdateError::io("move", target, error))?;
    }
    if let Err(error) = fs::rename(staged, target) {
        if target_existed {
            let _ = fs::rename(backup, target);
        }
        return Err(UpdateError::io("install", target, error));
    }
    Ok(())
}

/// Whether `target` is inside an installation owned by a package manager or
/// platform installer rather than a portable user-controlled directory.
///
/// In-app replacement of these locations is either impossible without
/// elevation or would bypass the package database, so the updater refuses it.
pub fn is_package_managed_path(target: &Path) -> bool {
    let raw = target.to_string_lossy();
    let normalized = raw.replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    normalized.starts_with("/usr/bin/")
        || normalized.starts_with("/usr/sbin/")
        || normalized.starts_with("/usr/lib/")
        || normalized.starts_with("/usr/libexec/")
        || normalized.starts_with("/snap/")
        || normalized.starts_with("/nix/store/")
        || lower.contains("/program files/")
        || (lower.contains("/applications/") && lower.contains(".app/contents/"))
}

/// Verify, stage next to `target`, then atomically install an update.
///
/// The old file is kept at `backup` for [`rollback`]. The staged file inherits
/// the old target's permissions when one exists, so replacing an executable
/// does not leave a non-executable file behind on Unix. Package-managed and
/// installer-owned paths are refused before any file is touched.
pub fn apply_verified_update(
    artifact: &Artifact,
    bytes: &[u8],
    target: &Path,
    backup: &Path,
) -> Result<(), UpdateError> {
    if is_package_managed_path(target) {
        return Err(UpdateError::PackageManaged(target.to_path_buf()));
    }
    verify_artifact_bytes(artifact, bytes)?;
    if backup.exists() {
        return Err(UpdateError::BackupExists(backup.to_path_buf()));
    }
    let parent = target.parent().ok_or_else(|| {
        UpdateError::io(
            "resolve parent of",
            target,
            io::Error::new(io::ErrorKind::InvalidInput, "target has no parent"),
        )
    })?;
    let staged_name = format!("subtitle-edit-update-{}.tmp", std::process::id());
    if !is_safe_file_name(&staged_name) {
        return Err(UpdateError::UnsafeFileName(staged_name));
    }
    let staged = parent.join(&staged_name);
    if staged.exists() {
        fs::remove_file(&staged).map_err(|error| UpdateError::io("remove", &staged, error))?;
    }
    stage_artifact(parent, &staged_name, artifact, bytes)?;
    #[cfg(unix)]
    if let Ok(metadata) = fs::metadata(target) {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = metadata.permissions().mode();
        let _ = fs::set_permissions(&staged, fs::Permissions::from_mode(mode));
    }
    let applied = apply_staged(&staged, target, backup);
    if applied.is_err() {
        let _ = fs::remove_file(&staged);
    }
    applied
}

/// Restore `target` from `backup` after a failed launch or verification.
pub fn rollback(target: &Path, backup: &Path) -> Result<(), UpdateError> {
    if !backup.is_file() {
        return Err(UpdateError::NoBackup(backup.to_path_buf()));
    }
    let failed = target.with_extension("rollback-failed");
    if failed.exists() {
        fs::remove_file(&failed).map_err(|error| UpdateError::io("remove", &failed, error))?;
    }
    let had_target = target.exists();
    if had_target {
        fs::rename(target, &failed).map_err(|error| UpdateError::io("move", target, error))?;
    }
    if let Err(error) = fs::rename(backup, target) {
        if had_target {
            let _ = fs::rename(&failed, target);
        }
        return Err(UpdateError::io("restore", target, error));
    }
    if had_target {
        let _ = fs::remove_file(&failed);
    }
    Ok(())
}

/// Delete the rollback backup after a successful update launch.
pub fn discard_backup(backup: &Path) -> Result<(), UpdateError> {
    match fs::remove_file(backup) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(UpdateError::io("remove", backup, error)),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Tests write and re-read small fixture files they create.
mod tests {
    use super::*;

    const CURRENT: &str = "0.1.0";

    fn artifact(payload: &[u8]) -> Artifact {
        Artifact {
            platform: Platform::Linux,
            arch: Arch::X8664,
            url: "https://github.com/zeiad6/subtitleedit-rust/releases/download/v0.2.0/subtitle-edit-linux-x64.tar.gz".to_string(),
            sha256: sha256_hex(payload),
            size: payload.len() as u64,
            archive: "tar.gz".to_string(),
        }
    }

    fn manifest(payload: &[u8]) -> UpdateManifest {
        UpdateManifest {
            schema: SCHEMA_VERSION,
            version: "0.2.0".to_string(),
            channel: Channel::Stable,
            published_at: "2026-12-28T00:00:00Z".to_string(),
            notes: "Test release".to_string(),
            notes_url: "https://example.com/releases/v0.2.0".to_string(),
            min_supported_version: "0.1.0".to_string(),
            mandatory: false,
            artifacts: vec![artifact(payload)],
        }
    }

    fn signed(payload: &[u8]) -> (String, Vec<u8>, Vec<u8>) {
        let (pkcs8, public) = generate_key_pair().expect("a generated key pair");
        let manifest_bytes = serde_json::to_vec(&manifest(payload)).expect("manifest JSON");
        let envelope = sign_envelope(&manifest_bytes, &pkcs8).expect("a signed envelope");
        (public, pkcs8, envelope)
    }

    #[test]
    fn round_trip_verify_and_select_update() {
        let payload = b"new binary bytes";
        let (public, _pkcs8, envelope) = signed(payload);
        let verified = verify_manifest(&envelope, &public).expect("verification succeeds");
        assert_eq!(verified.manifest.version, "0.2.0");
        assert_eq!(verified.payload_sha256.len(), 64);
        assert_eq!(verified.key_fingerprint.len(), 64);
        let outcome = check_for_update(
            &verified.manifest,
            CURRENT,
            Channel::Stable,
            Platform::Linux,
            Arch::X8664,
        )
        .expect("a supported check");
        match outcome {
            CheckOutcome::UpdateAvailable { version, artifact } => {
                assert_eq!(version, "0.2.0");
                assert_eq!(artifact.sha256, sha256_hex(payload));
                assert_eq!(artifact.size, payload.len() as u64);
            }
            other => panic!("expected an available update, got {other:?}"),
        }
        let up_to_date = check_for_update(
            &verified.manifest,
            "0.2.0",
            Channel::Stable,
            Platform::Linux,
            Arch::X8664,
        )
        .expect("a supported check");
        assert_eq!(
            up_to_date,
            CheckOutcome::UpToDate {
                version: "0.2.0".to_string()
            }
        );
    }

    #[test]
    fn tampered_payload_and_signature_are_rejected() {
        let payload = b"new binary bytes";
        let (public, _pkcs8, envelope) = signed(payload);
        let mut value: serde_json::Value = serde_json::from_slice(&envelope).unwrap();
        let original = base64::engine::general_purpose::STANDARD
            .decode(value["payload"].as_str().unwrap())
            .unwrap();
        let mut tampered = original.clone();
        let position = tampered.iter().position(|byte| *byte == b'0').unwrap();
        tampered[position] = b'1';
        value["payload"] = serde_json::Value::String(BASE64.encode(&tampered));
        let tampered_bytes = serde_json::to_vec(&value).unwrap();
        assert!(matches!(
            verify_manifest(&tampered_bytes, &public),
            Err(UpdateError::InvalidSignature)
        ));

        let mut bad_signature: serde_json::Value = serde_json::from_slice(&envelope).unwrap();
        let mut signature = base64::engine::general_purpose::STANDARD
            .decode(bad_signature["signature"].as_str().unwrap())
            .unwrap();
        signature[0] ^= 0x01;
        bad_signature["signature"] = serde_json::Value::String(BASE64.encode(&signature));
        assert!(matches!(
            verify_manifest(&serde_json::to_vec(&bad_signature).unwrap(), &public),
            Err(UpdateError::InvalidSignature)
        ));
    }

    #[test]
    fn a_different_trust_anchor_is_rejected() {
        let payload = b"new binary bytes";
        let (_public, _pkcs8, envelope) = signed(payload);
        let (_other_private, other_public) = generate_key_pair().unwrap();
        assert!(matches!(
            verify_manifest(&envelope, &other_public),
            Err(UpdateError::InvalidSignature)
        ));
    }

    #[test]
    fn malformed_inputs_are_rejected_without_panicking() {
        let (public, _pkcs8, envelope) = signed(b"new binary bytes");
        assert!(matches!(
            verify_manifest(b"not json", &public),
            Err(UpdateError::MalformedEnvelope(_))
        ));
        assert!(matches!(
            verify_manifest(&vec![b' '; MAX_MANIFEST_BYTES + 1], &public),
            Err(UpdateError::ManifestTooLarge)
        ));
        assert!(matches!(
            verify_manifest(&envelope, "not base64!"),
            Err(UpdateError::InvalidEncoding { .. })
        ));
        assert!(matches!(
            verify_manifest(&envelope, &BASE64.encode([0u8; 31])),
            Err(UpdateError::InvalidPublicKey)
        ));
        assert!(matches!(
            verify_manifest(b"{\"payload\":\"!!!\",\"signature\":\"x\"}", &public),
            Err(UpdateError::InvalidEncoding { .. })
        ));
    }

    #[test]
    fn schema_version_channel_and_target_are_enforced() {
        let payload = b"new binary bytes";
        let mut future = manifest(payload);
        future.schema = SCHEMA_VERSION + 1;
        assert!(matches!(
            validate_manifest(&future),
            Err(UpdateError::UnsupportedSchema(_))
        ));
        let mut beta = manifest(payload);
        beta.channel = Channel::Beta;
        assert!(matches!(
            check_for_update(
                &beta,
                CURRENT,
                Channel::Stable,
                Platform::Linux,
                Arch::X8664
            ),
            Err(UpdateError::ChannelMismatch { .. })
        ));
        let stable = manifest(payload);
        assert!(matches!(
            check_for_update(
                &stable,
                CURRENT,
                Channel::Stable,
                Platform::Windows,
                Arch::X8664
            ),
            Err(UpdateError::NoArtifactForTarget { .. })
        ));
        let mut invalid_version = manifest(payload);
        invalid_version.version = "not-a-version".to_string();
        assert!(matches!(
            validate_manifest(&invalid_version),
            Err(UpdateError::InvalidManifest(_))
        ));
    }

    #[test]
    fn manifest_optional_metadata_is_validated_and_defaults_when_absent() {
        let payload = b"new binary bytes";
        let mut bad_notes = manifest(payload);
        bad_notes.notes_url = "http://example.com/notes".to_string();
        assert!(matches!(
            validate_manifest(&bad_notes),
            Err(UpdateError::InsecureUrl(_))
        ));
        let mut bad_min = manifest(payload);
        bad_min.min_supported_version = "not-a-version".to_string();
        assert!(matches!(
            validate_manifest(&bad_min),
            Err(UpdateError::InvalidManifest(_))
        ));
        let legacy = r#"{
            "schema": 1,
            "version": "0.2.0",
            "channel": "stable",
            "published_at": "2026-12-28T00:00:00Z",
            "artifacts": [{
                "platform": "linux",
                "arch": "x86_64",
                "url": "https://example.com/a.tar.gz",
                "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "size": 1024,
                "archive": "tar.gz"
            }]
        }"#;
        let parsed: UpdateManifest = serde_json::from_str(legacy).expect("legacy manifest");
        assert!(parsed.notes.is_empty());
        assert!(parsed.notes_url.is_empty());
        assert!(parsed.min_supported_version.is_empty());
        assert!(!parsed.mandatory);
        validate_manifest(&parsed).expect("legacy manifest remains valid");
    }

    #[test]
    fn package_managed_targets_are_refused_before_any_file_is_touched() {
        let payload = b"new executable";
        let entry = artifact(payload);
        let directory = tempfile::tempdir().unwrap();
        let backup = directory.path().join("backup");
        for path in [
            "/usr/bin/subtitle-edit-desktop",
            "/usr/lib/subtitle-edit/app",
            "/snap/subtitle-edit/current/app",
            "C:\\Program Files\\Subtitle Edit\\app.exe",
            "/Applications/Subtitle Edit.app/Contents/MacOS/app",
        ] {
            assert!(is_package_managed_path(Path::new(path)), "{path}");
        }
        assert!(!is_package_managed_path(&directory.path().join("app")));
        assert!(matches!(
            apply_verified_update(
                &entry,
                payload,
                Path::new("/usr/bin/subtitle-edit-desktop"),
                &backup
            ),
            Err(UpdateError::PackageManaged(_))
        ));
        assert!(!backup.exists());
        assert!(!directory.path().join("app").exists());
    }

    #[test]
    fn artifact_policy_rejects_bad_urls_digests_duplicates_and_sizes() {
        let payload = b"new binary bytes";
        let mut insecure = manifest(payload);
        insecure.artifacts[0].url = "http://example.com/update.tar.gz".to_string();
        assert!(matches!(
            validate_manifest(&insecure),
            Err(UpdateError::InsecureUrl(_))
        ));
        for url in [
            "https://user:pass@example.com/a.tar.gz",
            "https:///a.tar.gz",
            "https://example.com/a b.tar.gz",
            "file:///etc/passwd",
        ] {
            assert!(
                validate_artifact_url(url).is_err(),
                "URL should be rejected: {url}"
            );
        }
        let mut bad_digest = manifest(payload);
        bad_digest.artifacts[0].sha256 = "ABC".to_string();
        assert!(matches!(
            validate_manifest(&bad_digest),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut duplicate = manifest(payload);
        duplicate.artifacts.push(duplicate.artifacts[0].clone());
        assert!(matches!(
            validate_manifest(&duplicate),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut empty = manifest(payload);
        empty.artifacts.clear();
        assert!(matches!(
            validate_manifest(&empty),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut zero = manifest(payload);
        zero.artifacts[0].size = 0;
        assert!(matches!(
            validate_manifest(&zero),
            Err(UpdateError::InvalidManifest(_))
        ));
    }

    #[test]
    fn artifact_bytes_must_match_size_and_digest() {
        let payload = b"new binary bytes";
        let entry = artifact(payload);
        assert!(verify_artifact_bytes(&entry, payload).is_ok());
        assert!(matches!(
            verify_artifact_bytes(&entry, b"short"),
            Err(UpdateError::SizeMismatch { .. })
        ));
        let mut wrong = payload.to_vec();
        wrong[0] ^= 0xff;
        assert!(matches!(
            verify_artifact_bytes(&entry, &wrong),
            Err(UpdateError::DigestMismatch { expected, actual })
                if expected == entry.sha256 && actual != expected
        ));
    }

    #[test]
    fn file_names_are_derived_safely() {
        let payload = b"new binary bytes";
        let mut entry = artifact(payload);
        assert_eq!(entry.file_name(), "subtitle-edit-linux-x64.tar.gz");
        entry.url = "https://example.com/path/..%2Fevil".to_string();
        assert_eq!(entry.file_name(), "subtitle-edit-linux-x86_64.bin");
        assert!(!is_safe_file_name("../escape"));
        assert!(!is_safe_file_name(".hidden"));
        assert!(!is_safe_file_name("a/b"));
        assert!(is_safe_file_name("subtitle-edit_0.2.0-linux.tar.gz"));
    }

    #[test]
    fn stage_apply_and_rollback_replace_and_restore_the_target() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("subtitle-edit-desktop");
        let backup = directory.path().join("subtitle-edit-desktop.old");
        fs::write(&target, b"old binary").unwrap();
        let bytes = b"new binary bytes";
        let entry = artifact(bytes);
        apply_verified_update(&entry, bytes, &target, &backup).expect("install succeeds");
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert_eq!(fs::read(&backup).unwrap(), b"old binary");
        rollback(&target, &backup).expect("rollback succeeds");
        assert_eq!(fs::read(&target).unwrap(), b"old binary");
        assert!(!backup.exists());
        discard_backup(&backup).expect("discarding a missing backup is a no-op");
    }

    #[test]
    fn staging_refuses_existing_paths_and_unsafe_names() {
        let directory = tempfile::tempdir().unwrap();
        let payload = b"new binary bytes";
        let entry = artifact(payload);
        let staged = stage_artifact(directory.path(), "artifact.bin", &entry, payload).unwrap();
        assert_eq!(fs::read(&staged).unwrap(), payload);
        assert!(
            stage_artifact(directory.path(), "artifact.bin", &entry, payload).is_err(),
            "the second write must not overwrite an existing staged file"
        );
        assert!(matches!(
            stage_artifact(directory.path(), "../escape", &entry, payload),
            Err(UpdateError::UnsafeFileName(_))
        ));
        assert!(matches!(
            stage_artifact(directory.path(), "bad.bin", &entry, b"tampered"),
            Err(UpdateError::SizeMismatch { .. })
        ));
    }

    #[test]
    fn apply_refuses_to_overwrite_an_existing_backup_and_rollback_without_backup() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let staged = directory.path().join("staged");
        let backup = directory.path().join("app.old");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        fs::write(&backup, b"previous backup").unwrap();
        assert!(matches!(
            apply_staged(&staged, &target, &backup),
            Err(UpdateError::BackupExists(_))
        ));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&staged).unwrap(), b"new");
        let missing = directory.path().join("missing-backup");
        assert!(matches!(
            rollback(&target, &missing),
            Err(UpdateError::NoBackup(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn installed_file_keeps_the_executable_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let backup = directory.path().join("app.old");
        fs::write(&target, b"old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
        let bytes = b"new executable";
        let entry = artifact(bytes);
        apply_verified_update(&entry, bytes, &target, &backup).unwrap();
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);
    }

    #[test]
    fn channels_platforms_and_architectures_parse_canonically() {
        for channel in Channel::ALL {
            assert_eq!(Channel::parse(channel.as_str()), Some(channel));
            assert_eq!(channel.to_string(), channel.as_str());
        }
        assert_eq!(Channel::parse("STABLE"), Some(Channel::Stable));
        assert_eq!(Channel::parse("unknown"), None);
        assert_eq!(Platform::parse("darwin"), Some(Platform::Macos));
        assert_eq!(Platform::parse("LINUX"), Some(Platform::Linux));
        assert_eq!(Platform::parse("solaris"), None);
        assert_eq!(Arch::parse("x86_64"), Some(Arch::X8664));
        assert_eq!(Arch::parse("arm64"), Some(Arch::Aarch64));
        assert_eq!(Arch::parse("riscv64"), None);
        assert!(Platform::current().is_some());
        assert!(Arch::current().is_some());
    }
}
