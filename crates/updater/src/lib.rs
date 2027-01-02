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

pub mod download;
pub mod package;
pub mod state;
pub mod transaction;
pub mod trust;

/// The only manifest schema this crate accepts.
pub const SCHEMA_VERSION: u32 = 1;
/// Maximum envelope size accepted for parsing, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
/// Maximum artifact size accepted, in bytes (2 GiB).
///
/// The historical 512 MiB cap came from buffering the whole artifact in memory
/// during verification and release tooling (D-124). Downloads, hashing,
/// staging and installation are now streamed with fixed-size I/O buffers, so
/// artifact size no longer determines memory use. This limit is therefore a
/// sanity ceiling on a single executable payload, independent of the
/// per-operation memory budget in `download::UPDATE_MEMORY_BUDGET_BYTES`.
pub const MAX_ARTIFACT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Maximum decoded signature size, in bytes.
pub const MAX_SIGNATURE_BYTES: usize = 64;
/// Maximum lifetime a manifest may declare between `published_at` and
/// `expires_at`, in seconds (365 days).
///
/// This caps the replay window of a legitimately signed manifest served by a
/// hostile or stale mirror.
pub const MAX_MANIFEST_LIFETIME_SECS: i64 = 365 * 24 * 60 * 60;
/// Default manifest lifetime used by release tooling, in seconds (90 days).
pub const DEFAULT_MANIFEST_LIFETIME_SECS: i64 = 90 * 24 * 60 * 60;
/// Maximum accepted clock skew when checking `published_at` against the local
/// clock, in seconds (24 hours).
pub const MAX_CLOCK_SKEW_SECS: i64 = 24 * 60 * 60;
/// Maximum size of a pending-update marker file, in bytes.
pub const MAX_PENDING_UPDATE_BYTES: usize = 4096;
/// Version of the pending-update marker format.
pub const PENDING_UPDATE_SCHEMA: u32 = 1;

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
    /// Reserved archive-format label; must be empty.
    ///
    /// The updater installs raw executable bytes over the current binary and
    /// does not extract archives. A non-empty label or an archive file name is
    /// refused by [`validate_manifest`] and [`apply_verified_update`] so a
    /// signed archive cannot be written verbatim over the executable.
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
    /// Publication timestamp, RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
    #[serde(default)]
    pub published_at: String,
    /// Expiry timestamp, RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
    ///
    /// A verified manifest at or past this instant is refused by
    /// [`check_for_update`], which bounds replay of an old signed manifest.
    #[serde(default)]
    pub expires_at: String,
    /// Optional label identifying the signing key for operators and rotation
    /// diagnostics. The cryptographic identity is still the verified key
    /// fingerprint; this value is not trusted for authorization.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key_id: String,
    /// Optional base64 Ed25519 public key announced for a future key rotation.
    ///
    /// Validated when present and surfaced as
    /// [`VerifiedManifest::next_key_fingerprint`]; clients never adopt it
    /// automatically.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next_trust_anchor: String,
    /// Release notes, informational.
    #[serde(default)]
    pub notes: String,
    /// HTTPS URL of the full release notes, when the release publishes one.
    #[serde(default)]
    pub notes_url: String,
    /// Oldest client version this release supports directly, when declared.
    ///
    /// Must be a valid semver not newer than the manifest's `version`.
    /// [`check_for_update_at`] refuses to offer the release to a client older
    /// than this floor with [`UpdateError::ClientTooOld`].
    #[serde(default)]
    pub min_supported_version: String,
    /// True when the release carries a security fix that should not wait.
    ///
    /// Surfaced in [`CheckOutcome::UpdateAvailable`] so the UI can refuse to
    /// postpone the offer.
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

    /// The parsed `published_at` timestamp as Unix seconds.
    pub fn published_unix(&self) -> Result<i64, UpdateError> {
        parse_utc_timestamp(&self.published_at).ok_or_else(|| {
            UpdateError::InvalidManifest(format!(
                "published_at is not a UTC RFC 3339 timestamp: {}",
                self.published_at
            ))
        })
    }

    /// The parsed `expires_at` timestamp as Unix seconds.
    pub fn expires_unix(&self) -> Result<i64, UpdateError> {
        parse_utc_timestamp(&self.expires_at).ok_or_else(|| {
            UpdateError::InvalidManifest(format!(
                "expires_at is not a UTC RFC 3339 timestamp: {}",
                self.expires_at
            ))
        })
    }
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` into Unix seconds.
///
/// The format is a strict UTC subset of RFC 3339 so release tooling and
/// clients agree on one unambiguous representation without a date crate.
pub fn parse_utc_timestamp(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return None;
    }
    let digits = |start: usize, end: usize| -> Option<i64> {
        let slice = &bytes[start..end];
        if slice.iter().any(|byte| !byte.is_ascii_digit()) {
            return None;
        }
        let mut value = 0i64;
        for byte in slice {
            value = value * 10 + i64::from(byte - b'0');
        }
        Some(value)
    };
    let year = digits(0, 4)?;
    let month = digits(5, 7)?;
    let day = digits(8, 10)?;
    let hour = digits(11, 13)?;
    let minute = digits(14, 16)?;
    let second = digits(17, 19)?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let max_day = days_in_month(year, month as u32);
    if day > i64::from(max_day) {
        return None;
    }
    let days = days_from_civil(year, month as u32, day as u32);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Format Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (UTC).
///
/// Returns `None` outside years 1970..=9999.
pub fn format_utc_timestamp(unix_seconds: i64) -> Option<String> {
    if unix_seconds < 0 {
        return None;
    }
    let days = unix_seconds.div_euclid(86_400);
    let seconds_of_day = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    if !(1970..=9999).contains(&year) {
        return None;
    }
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    ))
}

/// Current wall-clock time as Unix seconds (0 if the clock is before 1970).
pub fn now_unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u64;
    let month_index = if month > 2 { month - 3 } else { month + 9 } as u64;
    let day_of_year = (153 * month_index + 2) / 5 + u64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era as i64 - 719_468
}

/// Proleptic Gregorian `(year, month, day)` for days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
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
    /// Verified root-registry key identifier that signed the manifest.
    ///
    /// Empty when verified through the single-anchor [`verify_manifest`] path,
    /// which has no key registry. Set by [`trust::verify_manifest_with_root`].
    pub verified_key_id: String,
    /// Fingerprint of the manifest's announced next trust anchor, when it
    /// carries a valid `next_trust_anchor` key.
    pub next_key_fingerprint: Option<String>,
}

/// The outcome of checking a verified manifest for a running client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    /// The listed release is newer, supported for this client, and has an
    /// artifact for this target.
    UpdateAvailable {
        /// The release version.
        version: String,
        /// The matching artifact.
        artifact: Artifact,
        /// True when the manifest marks the release mandatory.
        mandatory: bool,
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

/// Metadata recorded next to the executable after a verified install, until
/// a later launch confirms the new binary starts cleanly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingUpdate {
    /// Must equal [`PENDING_UPDATE_SCHEMA`].
    pub schema: u32,
    /// The version that was installed and is awaiting a healthy launch.
    pub version: String,
    /// The executable this marker belongs to, as a UTF-8-lossy path string.
    pub target: String,
    /// The rollback backup path holding the previous binary.
    pub backup: String,
    /// Unix seconds when the install completed.
    pub installed_at_unix: i64,
    /// How many launches have started for this pending update.
    #[serde(default)]
    pub launch_attempts: u32,
    /// Unix seconds when the first trial launch began, if one has.
    #[serde(default)]
    pub first_launch_at_unix: Option<i64>,
}

/// What the start-up check found beside the running executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingUpdateLaunch {
    /// No pending-update record is present.
    None,
    /// First launch of an installed update; confirm once the app is healthy.
    Trial(PendingUpdate),
    /// A prior trial launch never confirmed; restore the rollback backup.
    NeedsRollback(PendingUpdate),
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
    /// The manifest's declared validity window has ended.
    #[error("the update manifest expired at {expires_at}")]
    ManifestExpired {
        /// The declared expiry timestamp.
        expires_at: String,
    },
    /// The manifest is dated further in the future than clock skew allows.
    #[error("the update manifest is not valid before {published_at}")]
    ManifestNotYetValid {
        /// The declared publication timestamp.
        published_at: String,
    },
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
    /// The running client is older than the manifest's `min_supported_version`.
    #[error(
        "the release requires version {min_supported} or newer, but the running version is {current}"
    )]
    ClientTooOld {
        /// The running client version.
        current: String,
        /// The manifest's declared minimum supported client version.
        min_supported: String,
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
    /// A pending-update marker already exists at this path.
    #[error("a previous update is still awaiting confirmation at {0}")]
    PendingUpdateExists(PathBuf),
    /// The pending-update marker could not be understood.
    #[error("the pending update record is invalid: {0}")]
    InvalidPendingUpdate(String),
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
    /// Cancellation was requested; no further work was done.
    #[error("the update operation was cancelled")]
    Cancelled,
    /// Persisted partial-download metadata was malformed or belonged to a
    /// different manifest/artifact.
    #[error("invalid partial download metadata: {0}")]
    InvalidDownloadMetadata(String),
    /// A partial file did not match its persisted metadata.
    #[error("the partial download is corrupt: {0}")]
    CorruptPartial(String),
    /// Configured updater resource limits are inconsistent or out of range.
    #[error("invalid updater resource limits: {0}")]
    InvalidResourceLimits(String),
    /// A durable update journal could not be parsed or failed validation.
    #[error("invalid update journal: {0}")]
    InvalidJournal(String),
    /// Another install or recovery holds the exclusive update lock.
    #[error("another update is already in progress ({0})")]
    UpdateInProgress(PathBuf),
    /// The rollback backup did not match its recorded digest.
    #[error("the rollback backup at {0} is corrupt")]
    BackupCorrupt(PathBuf),
    /// The rollback backup required by the journal is missing.
    #[error("the required rollback backup is missing at {0}")]
    BackupMissing(PathBuf),
    /// Crash recovery could not restore a consistent installation.
    #[error("update recovery failed: {0}")]
    RecoveryFailed(String),
    /// The installed executable failed its post-install health check.
    #[error("installed update health check failed: {0}")]
    HealthCheckFailed(String),
    /// The target filesystem lacks room for the update artifacts.
    #[error("insufficient disk space: {required} bytes required, {available} available")]
    InsufficientDiskSpace {
        /// Bytes needed for the operation.
        required: u64,
        /// Bytes reported free.
        available: u64,
    },
    /// Trust-root metadata or signatures failed validation.
    #[error("invalid trust root: {0}")]
    InvalidTrustRoot(String),
    /// A signing key is outside its validity window.
    #[error("signing key {key_id} has expired")]
    KeyExpired {
        /// Key identifier.
        key_id: String,
    },
    /// A signing key is not yet valid.
    #[error("signing key {key_id} is not yet valid")]
    KeyNotYetValid {
        /// Key identifier.
        key_id: String,
    },
    /// Not enough distinct trusted signatures satisfied the threshold.
    #[error("{role} threshold not met: {verified} of {required} required signatures verified")]
    TrustThresholdNotMet {
        /// Which role/threshold was checked.
        role: String,
        /// Required distinct signatures.
        required: u32,
        /// Verified distinct signatures.
        verified: u32,
    },
    /// The signing key was explicitly revoked by verified root metadata.
    #[error("signing key {key_id} was revoked")]
    KeyRevoked {
        /// Key identifier.
        key_id: String,
    },
    /// The signing key identifier is not present in the verified trust root.
    #[error("signing key {key_id} is not in the verified trust root")]
    UnknownKey {
        /// Key identifier.
        key_id: String,
    },
    /// Persisted replay-protection state was malformed.
    #[error("invalid replay state: {0}")]
    InvalidReplayState(String),
    /// A manifest older than or conflicting with an accepted one was served.
    #[error("update replay or downgrade detected: {0}")]
    ReplayDetected(String),
    /// The version failed its health check recently and automatic retries are
    /// suppressed until the recorded retry time.
    #[error("version {version} is blocked from retry until unix time {retry_after_unix}")]
    RetryBlocked {
        /// Version that recently failed.
        version: String,
        /// Unix seconds when a retry becomes allowed again.
        retry_after_unix: i64,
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

/// A manifest envelope that may carry either the legacy single `signature`
/// field or a `signatures` array for threshold online signing.
#[derive(Debug, Serialize, Deserialize)]
struct MultiEnvelope {
    payload: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signature: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    signatures: Vec<String>,
}

/// Decode a manifest envelope into its exact payload bytes and raw signatures.
pub(crate) fn decode_manifest_envelope(
    bytes: &[u8],
) -> Result<(Vec<u8>, Vec<Vec<u8>>), UpdateError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    let envelope: MultiEnvelope = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::MalformedEnvelope(error.to_string()))?;
    let payload = BASE64
        .decode(envelope.payload.trim())
        .map_err(|_| UpdateError::InvalidEncoding { field: "payload" })?;
    if payload.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    let encoded_signatures = envelope
        .signature
        .into_iter()
        .chain(envelope.signatures)
        .collect::<Vec<_>>();
    if encoded_signatures.is_empty() {
        return Err(UpdateError::MalformedEnvelope(
            "the envelope carries no signature".to_string(),
        ));
    }
    let mut signatures = Vec::with_capacity(encoded_signatures.len());
    for encoded in encoded_signatures {
        let signature = BASE64
            .decode(encoded.trim())
            .map_err(|_| UpdateError::InvalidEncoding { field: "signature" })?;
        if signature.len() != MAX_SIGNATURE_BYTES {
            return Err(UpdateError::InvalidSignature);
        }
        signatures.push(signature);
    }
    Ok((payload, signatures))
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
    let public_key = decode_public_key(public_key_base64)?;
    let (payload, signatures) = decode_manifest_envelope(bytes)?;
    if !signatures.iter().any(|signature| {
        UnparsedPublicKey::new(&ED25519, &public_key)
            .verify(&payload, signature)
            .is_ok()
    }) {
        return Err(UpdateError::InvalidSignature);
    }
    let manifest: UpdateManifest = serde_json::from_slice(&payload)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    validate_manifest(&manifest)?;
    let payload_sha256 = hex::encode(Sha256::digest(&payload));
    let key_fingerprint = hex::encode(Sha256::digest(&public_key));
    let next_key_fingerprint = if manifest.next_trust_anchor.is_empty() {
        None
    } else {
        let next = trust_anchor_fingerprint(&manifest.next_trust_anchor).map_err(|_| {
            UpdateError::InvalidManifest(
                "next_trust_anchor is not a 32-byte base64 Ed25519 public key".to_string(),
            )
        })?;
        if next == key_fingerprint {
            return Err(UpdateError::InvalidManifest(
                "next_trust_anchor must differ from the signing key".to_string(),
            ));
        }
        Some(next)
    };
    Ok(VerifiedManifest {
        manifest,
        payload_sha256,
        key_fingerprint,
        verified_key_id: String::new(),
        next_key_fingerprint,
    })
}

/// Derive the base64 public key (trust anchor) for a PKCS#8 Ed25519 private key.
///
/// Release tooling uses this to check that a supplied signing key matches the
/// pinned trust anchor before signing; it never exposes the private key.
pub fn public_key_from_pkcs8(pkcs8_der: &[u8]) -> Result<String, UpdateError> {
    let key_pair =
        Ed25519KeyPair::from_pkcs8(pkcs8_der).map_err(|_| UpdateError::InvalidPublicKey)?;
    Ok(BASE64.encode(key_pair.public_key().as_ref()))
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

/// Create a multi-signature envelope over one payload from several PKCS#8
/// Ed25519 keys, for threshold online signing and tests.
pub fn sign_envelope_multi(
    payload: &[u8],
    pkcs8_der_keys: &[&[u8]],
) -> Result<Vec<u8>, UpdateError> {
    if payload.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }
    if pkcs8_der_keys.is_empty() {
        return Err(UpdateError::MalformedEnvelope(
            "at least one signing key is required".to_string(),
        ));
    }
    let mut signatures = Vec::with_capacity(pkcs8_der_keys.len());
    for pkcs8_der in pkcs8_der_keys {
        let key_pair =
            Ed25519KeyPair::from_pkcs8(pkcs8_der).map_err(|_| UpdateError::InvalidPublicKey)?;
        let signature = key_pair.sign(payload);
        signatures.push(BASE64.encode(signature.as_ref()));
    }
    let envelope = MultiEnvelope {
        payload: BASE64.encode(payload),
        signature: None,
        signatures,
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
///
/// Freshness policy: `published_at` and `expires_at` are mandatory strict UTC
/// timestamps (`YYYY-MM-DDTHH:MM:SSZ`), `expires_at` must be after
/// `published_at`, and the declared lifetime may not exceed
/// [`MAX_MANIFEST_LIFETIME_SECS`]. [`check_for_update`] additionally refuses a
/// manifest at or past `expires_at`, or one published more than
/// [`MAX_CLOCK_SKEW_SECS`] in the local future.
///
/// Rotation metadata: `key_id` is an optional safe label (`[A-Za-z0-9._-]`,
/// at most 64 characters) and `next_trust_anchor` is an optional base64
/// 32-byte Ed25519 public key. Neither changes which anchor signed the
/// manifest; the announced key is only surfaced as
/// [`VerifiedManifest::next_key_fingerprint`] and is never adopted
/// automatically.
pub fn validate_manifest(manifest: &UpdateManifest) -> Result<(), UpdateError> {
    if manifest.schema != SCHEMA_VERSION {
        return Err(UpdateError::UnsupportedSchema(manifest.schema));
    }
    manifest.parsed_version()?;
    let published = manifest.published_unix()?;
    let expires = manifest.expires_unix()?;
    if expires <= published {
        return Err(UpdateError::InvalidManifest(
            "expires_at must be after published_at".to_string(),
        ));
    }
    if expires - published > MAX_MANIFEST_LIFETIME_SECS {
        return Err(UpdateError::InvalidManifest(format!(
            "manifest lifetime exceeds the {} second maximum",
            MAX_MANIFEST_LIFETIME_SECS
        )));
    }
    if !manifest.key_id.is_empty() && !is_valid_key_id(&manifest.key_id) {
        return Err(UpdateError::InvalidManifest(
            "key_id must be 1..=64 characters of [A-Za-z0-9._-]".to_string(),
        ));
    }
    if !manifest.next_trust_anchor.is_empty()
        && decode_public_key(&manifest.next_trust_anchor).is_err()
    {
        return Err(UpdateError::InvalidManifest(
            "next_trust_anchor is not a 32-byte base64 Ed25519 public key".to_string(),
        ));
    }
    if manifest.artifacts.is_empty() {
        return Err(UpdateError::InvalidManifest(
            "the manifest lists no artifacts".to_string(),
        ));
    }
    if !manifest.notes_url.is_empty() {
        validate_artifact_url(&manifest.notes_url)?;
    }
    if !manifest.min_supported_version.trim().is_empty() {
        let min_supported =
            Version::parse(manifest.min_supported_version.trim()).map_err(|_| {
                UpdateError::InvalidManifest(format!(
                    "invalid minimum supported version {}",
                    manifest.min_supported_version
                ))
            })?;
        let release = manifest.parsed_version()?;
        if min_supported > release {
            return Err(UpdateError::InvalidManifest(format!(
                "min_supported_version {} is newer than release version {}",
                manifest.min_supported_version, manifest.version
            )));
        }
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
        ensure_raw_executable_artifact(artifact)?;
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

/// True when a file name carries a known archive container suffix.
///
/// The updater replaces `current_exe()` with the downloaded bytes verbatim;
/// it has no extraction step. Archive-shaped artifacts are therefore refused
/// rather than written over the executable (D-121).
fn has_archive_suffix(name: &str) -> bool {
    const SUFFIXES: [&str; 13] = [
        ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar", ".zip", ".7z", ".rar",
        ".dmg", ".deb", ".rpm",
    ];
    let lower = name.to_ascii_lowercase();
    SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

fn ensure_raw_executable_artifact(artifact: &Artifact) -> Result<(), UpdateError> {
    let url_name = artifact
        .url
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    if !artifact.archive.trim().is_empty()
        || has_archive_suffix(&artifact.file_name())
        || has_archive_suffix(url_name)
    {
        return Err(UpdateError::InvalidManifest(format!(
            "{} is an archive artifact; the updater installs raw executable bytes and does not extract archives",
            artifact.url
        )));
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

/// True when `key_id` is a safe rotation-diagnostic label.
fn is_valid_key_id(key_id: &str) -> bool {
    !key_id.is_empty()
        && key_id.len() <= 64
        && key_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Decide whether a verified manifest offers a newer release for `current`.
///
/// The manifest channel must match `channel`; a stable client never accepts a
/// beta manifest and vice versa. A missing artifact for the target is an error
/// rather than silently falling back to another platform. A client older than
/// the manifest's `min_supported_version` is refused with
/// [`UpdateError::ClientTooOld`] instead of being offered an unsupported direct
/// update. Freshness is checked against the system clock; use
/// [`check_for_update_at`] for a deterministic clock.
pub fn check_for_update(
    manifest: &UpdateManifest,
    current_version: &str,
    channel: Channel,
    platform: Platform,
    arch: Arch,
) -> Result<CheckOutcome, UpdateError> {
    check_for_update_at(
        manifest,
        current_version,
        channel,
        platform,
        arch,
        now_unix_seconds(),
    )
}

/// [`check_for_update`] with an explicit Unix clock, for deterministic tests.
pub fn check_for_update_at(
    manifest: &UpdateManifest,
    current_version: &str,
    channel: Channel,
    platform: Platform,
    arch: Arch,
    now_unix: i64,
) -> Result<CheckOutcome, UpdateError> {
    validate_manifest(manifest)?;
    let published = manifest.published_unix()?;
    let expires = manifest.expires_unix()?;
    if now_unix >= expires {
        return Err(UpdateError::ManifestExpired {
            expires_at: manifest.expires_at.clone(),
        });
    }
    if now_unix.saturating_add(MAX_CLOCK_SKEW_SECS) < published {
        return Err(UpdateError::ManifestNotYetValid {
            published_at: manifest.published_at.clone(),
        });
    }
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
    let min_supported = manifest.min_supported_version.trim();
    if !min_supported.is_empty() {
        let floor = Version::parse(min_supported).map_err(|_| {
            UpdateError::InvalidManifest(format!(
                "invalid minimum supported version {}",
                manifest.min_supported_version
            ))
        })?;
        if current < floor {
            return Err(UpdateError::ClientTooOld {
                current: current_version.trim().to_string(),
                min_supported: min_supported.to_string(),
            });
        }
    }
    let artifact = manifest
        .artifact_for(platform, arch)
        .ok_or(UpdateError::NoArtifactForTarget { platform, arch })?;
    Ok(CheckOutcome::UpdateAvailable {
        version: manifest.version.clone(),
        artifact: artifact.clone(),
        mandatory: manifest.mandatory,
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
    ensure_raw_executable_artifact(artifact)?;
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

pub(crate) fn sibling_with_suffix(target: &Path, suffix: &str) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "subtitle-edit-desktop".to_string());
    target.with_file_name(format!("{name}{suffix}"))
}

/// The rollback backup path kept beside `target` after an install.
pub fn rollback_backup_path(target: &Path) -> PathBuf {
    sibling_with_suffix(target, ".previous")
}

/// The pending-update marker path kept beside `target` after an install.
pub fn pending_update_path(target: &Path) -> PathBuf {
    sibling_with_suffix(target, ".pending-update")
}

fn encode_pending_update(record: &PendingUpdate) -> Result<Vec<u8>, UpdateError> {
    let bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| UpdateError::InvalidPendingUpdate(error.to_string()))?;
    if bytes.len() > MAX_PENDING_UPDATE_BYTES {
        return Err(UpdateError::InvalidPendingUpdate(format!(
            "the pending update record exceeds {MAX_PENDING_UPDATE_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

fn validate_pending_update(record: &PendingUpdate, target: &Path) -> Result<(), UpdateError> {
    if record.schema != PENDING_UPDATE_SCHEMA {
        return Err(UpdateError::InvalidPendingUpdate(format!(
            "unsupported pending update schema {}",
            record.schema
        )));
    }
    if record.version.trim().is_empty()
        || record.version.trim() != record.version
        || Version::parse(&record.version).is_err()
    {
        return Err(UpdateError::InvalidPendingUpdate(format!(
            "invalid pending update version {}",
            record.version
        )));
    }
    if record.target != target.to_string_lossy() {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update marker names a different executable".to_string(),
        ));
    }
    if record.backup != rollback_backup_path(target).to_string_lossy() {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update marker names an unexpected backup path".to_string(),
        ));
    }
    if record.installed_at_unix < 0 {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update install timestamp is negative".to_string(),
        ));
    }
    if record.first_launch_at_unix.is_some_and(|value| value < 0) {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update launch timestamp is negative".to_string(),
        ));
    }
    Ok(())
}

fn validated_pending_version(version: &str) -> Result<String, UpdateError> {
    let trimmed = version.trim();
    if trimmed.is_empty() || Version::parse(trimmed).is_err() {
        return Err(UpdateError::InvalidPendingUpdate(format!(
            "invalid pending update version {version}"
        )));
    }
    Ok(trimmed.to_string())
}

/// Record that `version` was installed next to `target` and awaits a launch
/// health check.
///
/// The marker is created with `create_new(true)` so an existing pending update
/// is refused as [`UpdateError::PendingUpdateExists`] instead of overwritten.
pub fn write_pending_update(target: &Path, version: &str) -> Result<PendingUpdate, UpdateError> {
    write_pending_update_at(target, version, now_unix_seconds())
}

/// [`write_pending_update`] with an explicit installation timestamp.
pub fn write_pending_update_at(
    target: &Path,
    version: &str,
    installed_at_unix: i64,
) -> Result<PendingUpdate, UpdateError> {
    if installed_at_unix < 0 {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update install timestamp is negative".to_string(),
        ));
    }
    let record = PendingUpdate {
        schema: PENDING_UPDATE_SCHEMA,
        version: validated_pending_version(version)?,
        target: target.to_string_lossy().into_owned(),
        backup: rollback_backup_path(target).to_string_lossy().into_owned(),
        installed_at_unix,
        launch_attempts: 0,
        first_launch_at_unix: None,
    };
    let bytes = encode_pending_update(&record)?;
    let marker = pending_update_path(target);
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(UpdateError::PendingUpdateExists(marker));
        }
        Err(error) => return Err(UpdateError::io("create", &marker, error)),
    };
    use std::io::Write as _;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&marker);
        return Err(UpdateError::io("write", &marker, error));
    }
    Ok(record)
}

fn read_pending_bytes(marker: &Path) -> Result<Option<Vec<u8>>, UpdateError> {
    let file = match fs::File::open(marker) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(UpdateError::io("read", marker, error)),
    };
    let declared = file
        .metadata()
        .map_err(|error| UpdateError::io("stat", marker, error))?
        .len();
    if declared > MAX_PENDING_UPDATE_BYTES as u64 {
        return Err(UpdateError::InvalidPendingUpdate(format!(
            "the pending update record exceeds {MAX_PENDING_UPDATE_BYTES} bytes"
        )));
    }
    use std::io::Read as _;
    let mut limited = file.take(MAX_PENDING_UPDATE_BYTES as u64 + 1);
    let mut bytes = Vec::with_capacity(declared as usize);
    let mut buffer = [0u8; 256];
    loop {
        let read = limited
            .read(&mut buffer)
            .map_err(|error| UpdateError::io("read", marker, error))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.len() > MAX_PENDING_UPDATE_BYTES {
            return Err(UpdateError::InvalidPendingUpdate(format!(
                "the pending update record exceeds {MAX_PENDING_UPDATE_BYTES} bytes"
            )));
        }
    }
    Ok(Some(bytes))
}

/// Read the pending-update marker beside `target`, if one exists.
pub fn read_pending_update(target: &Path) -> Result<Option<PendingUpdate>, UpdateError> {
    let marker = pending_update_path(target);
    let Some(bytes) = read_pending_bytes(&marker)? else {
        return Ok(None);
    };
    let record: PendingUpdate = serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::InvalidPendingUpdate(error.to_string()))?;
    validate_pending_update(&record, target)?;
    Ok(Some(record))
}

fn replace_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), UpdateError> {
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, bytes).map_err(|error| UpdateError::io("write", &temporary, error))?;
    if let Err(error) = fs::rename(&temporary, path) {
        if fs::remove_file(path).is_err() && path.exists() {
            let _ = fs::remove_file(&temporary);
            return Err(UpdateError::io("replace", path, error));
        }
        if let Err(second) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(UpdateError::io("replace", path, second));
        }
    }
    Ok(())
}

/// Classify the pending-update marker at start-up and count the launch attempt.
///
/// A marker with no recorded launch is a first trial: it is rewritten with
/// `launch_attempts = 1` and returned as [`PendingUpdateLaunch::Trial`]. A
/// marker that already recorded a launch means the prior process never reached
/// health confirmation and is returned as [`PendingUpdateLaunch::NeedsRollback`]
/// without modifying the tree.
pub fn begin_pending_update_launch(target: &Path) -> Result<PendingUpdateLaunch, UpdateError> {
    begin_pending_update_launch_at(target, now_unix_seconds())
}

/// [`begin_pending_update_launch`] with an explicit trial-start clock.
pub fn begin_pending_update_launch_at(
    target: &Path,
    now_unix: i64,
) -> Result<PendingUpdateLaunch, UpdateError> {
    if now_unix < 0 {
        return Err(UpdateError::InvalidPendingUpdate(
            "the pending update launch timestamp is negative".to_string(),
        ));
    }
    let Some(mut record) = read_pending_update(target)? else {
        return Ok(PendingUpdateLaunch::None);
    };
    if record.launch_attempts >= 1 {
        return Ok(PendingUpdateLaunch::NeedsRollback(record));
    }
    record.launch_attempts = 1;
    record.first_launch_at_unix = Some(now_unix);
    let bytes = encode_pending_update(&record)?;
    replace_file_atomic(&pending_update_path(target), &bytes)?;
    Ok(PendingUpdateLaunch::Trial(record))
}

/// Remove the pending-update marker; an already-missing marker is a no-op.
pub fn clear_pending_update(target: &Path) -> Result<(), UpdateError> {
    let marker = pending_update_path(target);
    match fs::remove_file(&marker) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(UpdateError::io("remove", &marker, error)),
    }
}

/// Confirm a healthy launch: discard the rollback backup and clear the marker.
///
/// Returns `false` when no pending-update marker existed.
pub fn confirm_pending_update(target: &Path) -> Result<bool, UpdateError> {
    if read_pending_update(target)?.is_none() {
        return Ok(false);
    }
    discard_backup(&rollback_backup_path(target))?;
    clear_pending_update(target)?;
    Ok(true)
}

/// Restore the rollback backup for a pending update and clear its marker.
pub fn rollback_pending_update(target: &Path) -> Result<(), UpdateError> {
    if read_pending_update(target)?.is_none() {
        return Ok(());
    }
    rollback(target, &rollback_backup_path(target))?;
    clear_pending_update(target)
}

/// Install a verified update and record the pending-launch marker.
///
/// Verifies and replaces `target` through [`apply_verified_update`] using
/// [`rollback_backup_path`], then writes the pending-update marker. If the
/// marker cannot be written, the replacement is rolled back before returning
/// the error so a later launch cannot mistake an untracked binary for a
/// confirmed install. A pre-existing marker is refused before touching files.
pub fn install_verified_update(
    artifact: &Artifact,
    bytes: &[u8],
    target: &Path,
    version: &str,
) -> Result<PathBuf, UpdateError> {
    validated_pending_version(version)?;
    let backup = rollback_backup_path(target);
    let marker = pending_update_path(target);
    if marker.exists() {
        return Err(UpdateError::PendingUpdateExists(marker));
    }
    apply_verified_update(artifact, bytes, target, &backup)?;
    if let Err(error) = write_pending_update(target, version) {
        let _ = rollback(target, &backup);
        let _ = fs::remove_file(&marker);
        return Err(error);
    }
    Ok(backup)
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
            url: "https://github.com/zeiad6/subtitleedit-rust/releases/download/v0.2.0/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: sha256_hex(payload),
            size: payload.len() as u64,
            archive: String::new(),
        }
    }

    fn test_now() -> i64 {
        parse_utc_timestamp("2026-12-29T00:00:00Z").expect("a valid test timestamp")
    }

    fn manifest(payload: &[u8]) -> UpdateManifest {
        UpdateManifest {
            schema: SCHEMA_VERSION,
            version: "0.2.0".to_string(),
            channel: Channel::Stable,
            published_at: "2026-12-28T00:00:00Z".to_string(),
            expires_at: "2027-03-28T00:00:00Z".to_string(),
            key_id: "release-test".to_string(),
            next_trust_anchor: String::new(),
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
    fn public_key_is_derived_from_the_generated_private_key() {
        let (pkcs8, public) = generate_key_pair().expect("a generated key pair");
        assert_eq!(
            public_key_from_pkcs8(&pkcs8).expect("the public key derives"),
            public
        );
        assert!(matches!(
            public_key_from_pkcs8(b"not a pkcs8 key"),
            Err(UpdateError::InvalidPublicKey)
        ));
    }

    #[test]
    fn round_trip_verify_and_select_update() {
        let payload = b"new binary bytes";
        let (public, _pkcs8, envelope) = signed(payload);
        let verified = verify_manifest(&envelope, &public).expect("verification succeeds");
        assert_eq!(verified.manifest.version, "0.2.0");
        assert_eq!(verified.payload_sha256.len(), 64);
        assert_eq!(verified.key_fingerprint.len(), 64);
        let outcome = check_for_update_at(
            &verified.manifest,
            CURRENT,
            Channel::Stable,
            Platform::Linux,
            Arch::X8664,
            test_now(),
        )
        .expect("a supported check");
        match outcome {
            CheckOutcome::UpdateAvailable {
                version,
                artifact,
                mandatory,
            } => {
                assert_eq!(version, "0.2.0");
                assert_eq!(artifact.sha256, sha256_hex(payload));
                assert_eq!(artifact.size, payload.len() as u64);
                assert!(!mandatory);
            }
            other => panic!("expected an available update, got {other:?}"),
        }
        let up_to_date = check_for_update_at(
            &verified.manifest,
            "0.2.0",
            Channel::Stable,
            Platform::Linux,
            Arch::X8664,
            test_now(),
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
    fn mandatory_flag_and_min_supported_version_are_enforced() {
        let payload = b"new binary bytes";
        let check = |manifest: &UpdateManifest, current: &str| {
            check_for_update_at(
                manifest,
                current,
                Channel::Stable,
                Platform::Linux,
                Arch::X8664,
                test_now(),
            )
        };

        let mut strict = manifest(payload);
        strict.min_supported_version = "0.1.5".to_string();
        strict.mandatory = true;
        validate_manifest(&strict).expect("a floor below the release version is valid");
        assert!(matches!(
            check(&strict, "0.1.4"),
            Err(UpdateError::ClientTooOld {
                ref current,
                ref min_supported,
            }) if current == "0.1.4" && min_supported == "0.1.5"
        ));
        match check(&strict, "0.1.5").expect("a client at the floor is supported") {
            CheckOutcome::UpdateAvailable {
                version, mandatory, ..
            } => {
                assert_eq!(version, "0.2.0");
                assert!(mandatory);
            }
            other => panic!("expected a mandatory update, got {other:?}"),
        }
        assert!(matches!(
            check(&strict, "0.2.0"),
            Ok(CheckOutcome::UpToDate { .. })
        ));

        let mut self_floor = manifest(payload);
        self_floor.min_supported_version = "0.2.0".to_string();
        validate_manifest(&self_floor).expect("a floor equal to the release version is valid");
        assert!(matches!(
            check(&self_floor, "0.1.9"),
            Err(UpdateError::ClientTooOld { .. })
        ));
        assert!(matches!(
            check(&self_floor, "0.2.0"),
            Ok(CheckOutcome::UpToDate { .. })
        ));

        let mut future_floor = manifest(payload);
        future_floor.min_supported_version = "0.2.1".to_string();
        assert!(matches!(
            validate_manifest(&future_floor),
            Err(UpdateError::InvalidManifest(message)) if message.contains("newer than release")
        ));

        let mut optional = manifest(payload);
        optional.min_supported_version.clear();
        match check(&optional, "0.1.0").expect("no declared floor") {
            CheckOutcome::UpdateAvailable { mandatory, .. } => assert!(!mandatory),
            other => panic!("expected an available update, got {other:?}"),
        }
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
            check_for_update_at(
                &beta,
                CURRENT,
                Channel::Stable,
                Platform::Linux,
                Arch::X8664,
                test_now()
            ),
            Err(UpdateError::ChannelMismatch { .. })
        ));
        let stable = manifest(payload);
        assert!(matches!(
            check_for_update_at(
                &stable,
                CURRENT,
                Channel::Stable,
                Platform::Windows,
                Arch::X8664,
                test_now()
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
        let minimal = r#"{
            "schema": 1,
            "version": "0.2.0",
            "channel": "stable",
            "published_at": "2026-12-28T00:00:00Z",
            "expires_at": "2027-03-28T00:00:00Z",
            "artifacts": [{
                "platform": "linux",
                "arch": "x86_64",
                "url": "https://example.com/subtitle-edit-desktop-linux-x64",
                "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "size": 1024
            }]
        }"#;
        let parsed: UpdateManifest = serde_json::from_str(minimal).expect("minimal manifest");
        assert!(parsed.notes.is_empty());
        assert!(parsed.notes_url.is_empty());
        assert!(parsed.min_supported_version.is_empty());
        assert!(parsed.key_id.is_empty());
        assert!(parsed.next_trust_anchor.is_empty());
        assert!(!parsed.mandatory);
        validate_manifest(&parsed).expect("minimal manifest remains valid");
    }

    #[test]
    fn archive_artifacts_are_rejected_before_any_file_is_touched() {
        let payload = b"archive bytes that must never be installed verbatim";
        let mut labeled = artifact(payload);
        labeled.archive = "tar.gz".to_string();
        let mut labeled_manifest = manifest(payload);
        labeled_manifest.artifacts[0] = labeled.clone();
        assert!(matches!(
            validate_manifest(&labeled_manifest),
            Err(UpdateError::InvalidManifest(_))
        ));

        let mut zip_named = artifact(payload);
        zip_named.url =
            "https://github.com/zeiad6/subtitleedit-rust/releases/download/v0.2.0/subtitle-edit-windows-x64.zip"
                .to_string();
        let mut zip_manifest = manifest(payload);
        zip_manifest.artifacts[0] = zip_named.clone();
        assert!(matches!(
            validate_manifest(&zip_manifest),
            Err(UpdateError::InvalidManifest(_))
        ));

        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("subtitle-edit-desktop");
        let backup = directory.path().join("subtitle-edit-desktop.old");
        fs::write(&target, b"old binary").unwrap();
        for bad in [&labeled, &zip_named] {
            assert!(matches!(
                apply_verified_update(bad, payload, &target, &backup),
                Err(UpdateError::InvalidManifest(_))
            ));
            assert_eq!(fs::read(&target).unwrap(), b"old binary");
            assert!(!backup.exists());
            assert!(
                !directory
                    .path()
                    .join(format!("subtitle-edit-update-{}.tmp", std::process::id()))
                    .exists()
            );
        }

        let mut windows = artifact(payload);
        windows.platform = Platform::Windows;
        windows.url = "https://github.com/zeiad6/subtitleedit-rust/releases/download/v0.2.0/subtitle-edit-desktop-windows-x64.exe".to_string();
        let mut windows_manifest = manifest(payload);
        windows_manifest.artifacts[0] = windows;
        validate_manifest(&windows_manifest).expect("a raw Windows executable is accepted");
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
        assert_eq!(entry.file_name(), "subtitle-edit-desktop-linux-x64");
        entry.url = "https://example.com/path/..%2Fevil".to_string();
        assert_eq!(entry.file_name(), "subtitle-edit-linux-x86_64.bin");
        assert!(!is_safe_file_name("../escape"));
        assert!(!is_safe_file_name(".hidden"));
        assert!(!is_safe_file_name("a/b"));
        assert!(is_safe_file_name("subtitle-edit_0.2.0-linux"));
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
    #[test]
    fn utc_timestamps_round_trip_and_reject_invalid_shapes() {
        for text in [
            "1970-01-01T00:00:00Z",
            "2024-02-29T23:59:59Z",
            "2026-12-28T00:00:00Z",
            "2027-03-28T00:00:00Z",
            "9999-12-31T23:59:59Z",
        ] {
            let parsed = parse_utc_timestamp(text).expect("valid timestamp");
            assert_eq!(format_utc_timestamp(parsed).as_deref(), Some(text));
        }
        assert_eq!(parse_utc_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(format_utc_timestamp(-1), None);
        for bad in [
            "",
            "2026-12-28T00:00:00",
            "2026-12-28 00:00:00Z",
            "2026-12-28T00:00:00+00:00",
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-12-32T00:00:00Z",
            "2026-12-28T24:00:00Z",
            "2026-12-28T00:60:00Z",
            "2026-12-28T00:00:60Z",
        ] {
            assert_eq!(parse_utc_timestamp(bad), None, "should reject {bad:?}");
        }
    }

    #[test]
    fn manifest_freshness_is_mandatory_and_enforced_at_check_time() {
        let payload = b"new binary bytes";
        let mut missing_expiry = manifest(payload);
        missing_expiry.expires_at = String::new();
        assert!(matches!(
            validate_manifest(&missing_expiry),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut bad_published = manifest(payload);
        bad_published.published_at = "2026-12-28T00:00:00+00:00".to_string();
        assert!(matches!(
            validate_manifest(&bad_published),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut reversed = manifest(payload);
        reversed.expires_at = reversed.published_at.clone();
        assert!(matches!(
            validate_manifest(&reversed),
            Err(UpdateError::InvalidManifest(_))
        ));
        let published = parse_utc_timestamp("2026-12-28T00:00:00Z").unwrap();
        let expires = parse_utc_timestamp("2027-03-28T00:00:00Z").unwrap();
        let mut too_long = manifest(payload);
        too_long.expires_at =
            format_utc_timestamp(published + MAX_MANIFEST_LIFETIME_SECS + 1).unwrap();
        assert!(matches!(
            validate_manifest(&too_long),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut at_limit = manifest(payload);
        at_limit.expires_at = format_utc_timestamp(published + MAX_MANIFEST_LIFETIME_SECS).unwrap();
        validate_manifest(&at_limit).expect("the maximum lifetime itself is allowed");

        let valid = manifest(payload);
        let check = |now: i64| {
            check_for_update_at(
                &valid,
                CURRENT,
                Channel::Stable,
                Platform::Linux,
                Arch::X8664,
                now,
            )
        };
        assert!(
            check(published)
                .expect("published instant is valid")
                .is_update_available()
        );
        assert!(
            check(expires - 1)
                .expect("one second before expiry is valid")
                .is_update_available()
        );
        assert!(matches!(
            check(expires),
            Err(UpdateError::ManifestExpired { .. })
        ));
        assert!(matches!(
            check(expires + 1),
            Err(UpdateError::ManifestExpired { .. })
        ));
        assert!(check(published - MAX_CLOCK_SKEW_SECS).is_ok());
        assert!(matches!(
            check(published - MAX_CLOCK_SKEW_SECS - 1),
            Err(UpdateError::ManifestNotYetValid { .. })
        ));
    }

    #[test]
    fn key_metadata_and_next_anchor_rotation_are_validated_and_not_adopted() {
        let payload = b"new binary bytes";
        let (_next_private, next_public) = generate_key_pair().unwrap();
        let mut bad_key = manifest(payload);
        bad_key.key_id = "bad key id".to_string();
        assert!(matches!(
            validate_manifest(&bad_key),
            Err(UpdateError::InvalidManifest(_))
        ));
        bad_key.key_id = "a".repeat(65);
        assert!(matches!(
            validate_manifest(&bad_key),
            Err(UpdateError::InvalidManifest(_))
        ));
        let mut bad_anchor = manifest(payload);
        bad_anchor.next_trust_anchor = "not-a-key".to_string();
        assert!(matches!(
            validate_manifest(&bad_anchor),
            Err(UpdateError::InvalidManifest(_))
        ));

        let (pkcs8, public) = generate_key_pair().unwrap();
        let mut self_anchor = manifest(payload);
        self_anchor.key_id = "release-2026q4".to_string();
        self_anchor.next_trust_anchor = public.clone();
        let bytes = serde_json::to_vec(&self_anchor).unwrap();
        let envelope = sign_envelope(&bytes, &pkcs8).unwrap();
        assert!(matches!(
            verify_manifest(&envelope, &public),
            Err(UpdateError::InvalidManifest(_))
        ));

        let mut rotating = manifest(payload);
        rotating.key_id = "release-2026q4".to_string();
        rotating.next_trust_anchor = next_public.clone();
        let bytes = serde_json::to_vec(&rotating).unwrap();
        let envelope = sign_envelope(&bytes, &pkcs8).unwrap();
        let verified = verify_manifest(&envelope, &public).unwrap();
        assert_eq!(verified.manifest.key_id, "release-2026q4");
        assert_eq!(
            verified.next_key_fingerprint,
            Some(trust_anchor_fingerprint(&next_public).unwrap())
        );
        assert_eq!(
            verified.key_fingerprint,
            trust_anchor_fingerprint(&public).unwrap()
        );
        // The announced anchor is surfaced only; verification still uses the
        // pinned anchor, so the future key cannot verify this envelope yet.
        assert!(matches!(
            verify_manifest(&envelope, &next_public),
            Err(UpdateError::InvalidSignature)
        ));
    }

    #[test]
    fn pending_update_install_launches_and_confirms() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("subtitle-edit-desktop");
        let payload = b"new binary bytes";
        let entry = artifact(payload);
        fs::write(&target, b"old binary").unwrap();
        let backup = install_verified_update(&entry, payload, &target, "0.2.0").unwrap();
        assert_eq!(backup, rollback_backup_path(&target));
        assert_eq!(fs::read(&target).unwrap(), payload);
        assert_eq!(fs::read(&backup).unwrap(), b"old binary");
        let record = read_pending_update(&target).unwrap().unwrap();
        assert_eq!(record.schema, PENDING_UPDATE_SCHEMA);
        assert_eq!(record.version, "0.2.0");
        assert_eq!(record.launch_attempts, 0);
        assert!(matches!(
            install_verified_update(&entry, payload, &target, "0.2.1"),
            Err(UpdateError::PendingUpdateExists(_))
        ));
        let mut expected_trial = record.clone();
        expected_trial.launch_attempts = 1;
        expected_trial.first_launch_at_unix = Some(200);
        assert_eq!(
            begin_pending_update_launch_at(&target, 200).unwrap(),
            PendingUpdateLaunch::Trial(expected_trial)
        );
        let stored = read_pending_update(&target).unwrap().unwrap();
        assert_eq!(stored.launch_attempts, 1);
        assert_eq!(stored.first_launch_at_unix, Some(200));
        assert!(confirm_pending_update(&target).unwrap());
        assert!(!backup.exists());
        assert_eq!(read_pending_update(&target).unwrap(), None);
        assert!(!confirm_pending_update(&target).unwrap());
        assert_eq!(
            begin_pending_update_launch(&target).unwrap(),
            PendingUpdateLaunch::None
        );
    }

    #[test]
    fn abandoned_pending_update_rolls_back_to_backup() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("subtitle-edit-desktop");
        let payload = b"new binary bytes";
        let entry = artifact(payload);
        fs::write(&target, b"old binary").unwrap();
        install_verified_update(&entry, payload, &target, "0.2.0").unwrap();
        assert!(matches!(
            begin_pending_update_launch_at(&target, 200).unwrap(),
            PendingUpdateLaunch::Trial(_)
        ));
        assert!(matches!(
            begin_pending_update_launch_at(&target, 300).unwrap(),
            PendingUpdateLaunch::NeedsRollback(record) if record.version == "0.2.0" && record.launch_attempts == 1
        ));
        assert!(read_pending_update(&target).unwrap().is_some());
        rollback_pending_update(&target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old binary");
        assert!(!rollback_backup_path(&target).exists());
        assert_eq!(read_pending_update(&target).unwrap(), None);
        assert_eq!(
            begin_pending_update_launch(&target).unwrap(),
            PendingUpdateLaunch::None
        );
    }

    #[test]
    fn pending_update_markers_are_validated_and_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let marker = pending_update_path(&target);
        assert_eq!(marker, directory.path().join("app.pending-update"));
        assert_eq!(
            rollback_backup_path(&target),
            directory.path().join("app.previous")
        );
        fs::write(&marker, b"not json").unwrap();
        assert!(matches!(
            read_pending_update(&target),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        fs::write(
            &marker,
            format!(
                r#"{{"schema":{},"version":"bad","installed_at_unix":1,"launch_attempts":0}}"#,
                PENDING_UPDATE_SCHEMA
            ),
        )
        .unwrap();
        assert!(matches!(
            read_pending_update(&target),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        fs::write(
            &marker,
            format!(
                r#"{{"schema":{},"version":"0.2.0","installed_at_unix":1,"launch_attempts":0}}"#,
                PENDING_UPDATE_SCHEMA + 1
            ),
        )
        .unwrap();
        assert!(matches!(
            read_pending_update(&target),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        fs::write(&marker, vec![b' '; MAX_PENDING_UPDATE_BYTES + 1]).unwrap();
        assert!(matches!(
            read_pending_update(&target),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        clear_pending_update(&target).unwrap();
        let record = write_pending_update_at(&target, "0.2.0", 100).unwrap();
        assert_eq!(record.installed_at_unix, 100);
        assert_eq!(record.launch_attempts, 0);
        assert_eq!(record.first_launch_at_unix, None);
        assert_eq!(record.target, target.to_string_lossy());
        assert_eq!(
            record.backup,
            rollback_backup_path(&target).to_string_lossy()
        );
        assert!(matches!(
            write_pending_update(&target, "0.2.1"),
            Err(UpdateError::PendingUpdateExists(_))
        ));
        // A marker copied beside another executable is refused.
        let other = directory.path().join("other");
        fs::copy(&marker, pending_update_path(&other)).unwrap();
        assert!(matches!(
            read_pending_update(&other),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        fs::remove_file(pending_update_path(&other)).unwrap();
        clear_pending_update(&target).unwrap();
        assert!(matches!(
            write_pending_update(&target, "not-a-version"),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        assert!(matches!(
            write_pending_update_at(&target, "0.2.0", -1),
            Err(UpdateError::InvalidPendingUpdate(_))
        ));
        rollback_pending_update(&target).expect("no marker means nothing to roll back");
    }
}
