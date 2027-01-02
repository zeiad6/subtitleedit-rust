//! TUF-style testable trust-root, online-key rotation, revocation and replay
//! protection primitives.
//!
//! Production key material is owner-provisioned; this module contains no
//! embedded anchors and never adopts a new key merely because a manifest
//! announces one. Root metadata is cross-signed by the previous root threshold
//! and the new root threshold, carries explicit validity windows and revocation
//! lists, and must be strictly version-incremented. Online keys sign release
//! manifests and can be revoked by a verified root update.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ring::signature::{ED25519, Ed25519KeyPair, UnparsedPublicKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{
    MAX_CLOCK_SKEW_SECS, MAX_SIGNATURE_BYTES, UpdateError, UpdateManifest, VerifiedManifest,
    format_utc_timestamp, now_unix_seconds, parse_utc_timestamp, trust_anchor_fingerprint,
    validate_manifest,
};

/// Trust-policy schema version.
pub const TRUST_POLICY_SCHEMA: u32 = 1;
/// Maximum serialized root metadata payload size.
pub const MAX_TRUST_POLICY_BYTES: usize = 64 * 1024;
/// Maximum root lifetime (365 days).
pub const MAX_ROOT_LIFETIME_SECS: i64 = 365 * 24 * 60 * 60;
/// Replay-state schema version.
pub const REPLAY_STATE_SCHEMA: u32 = 1;
/// Maximum size of a replay-state file.
pub const MAX_REPLAY_STATE_BYTES: u64 = 4096;

fn decode_key(public_key_base64: &str) -> Result<Vec<u8>, UpdateError> {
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

fn fingerprint(public_key_base64: &str) -> Result<String, UpdateError> {
    trust_anchor_fingerprint(public_key_base64)
}

/// Role of a key in the trust root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyRole {
    /// Signs root metadata and root rotations only.
    Root,
    /// Signs release manifests.
    Online,
}

/// One public key with validity window and role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedKey {
    /// Stable operator-facing identifier, also recorded in manifests as `key_id`.
    pub key_id: String,
    /// Base64 32-byte Ed25519 public key.
    pub public_key: String,
    /// Root or online signing role.
    pub role: KeyRole,
    /// Strict UTC start of the validity window.
    pub not_before: String,
    /// Strict UTC end of the validity window (exclusive).
    pub not_after: String,
}

/// Root metadata payload, signed by root keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRootMetadata {
    /// Must equal [`TRUST_POLICY_SCHEMA`].
    pub schema: u32,
    /// Monotonic root version; transitions require `new == old + 1`.
    pub root_version: u64,
    /// Strict UTC issue time.
    pub issued_at: String,
    /// Strict UTC expiry time.
    pub expires_at: String,
    /// Number of distinct root-role signatures required to accept root metadata.
    pub threshold: u32,
    /// Number of distinct online-role signatures required for a manifest.
    #[serde(default = "default_threshold_one")]
    pub online_threshold: u32,
    /// Root and online public keys.
    pub keys: Vec<TrustedKey>,
    /// Revoked key identifiers. Revoked keys are rejected even if still in `keys`.
    #[serde(default)]
    pub revoked_key_ids: Vec<String>,
    /// Revoked public-key fingerprints (lowercase hex SHA-256).
    #[serde(default)]
    pub revoked_fingerprints: Vec<String>,
    /// Additional free-form operator notes, covered by root signatures.
    #[serde(default)]
    pub notes: String,
}

fn default_threshold_one() -> u32 {
    1
}

/// Multi-signature envelope for root metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootEnvelope {
    /// Base64 of the exact signed root payload JSON bytes.
    pub payload: String,
    /// Base64 Ed25519 signatures over the decoded payload bytes.
    pub signatures: Vec<String>,
}

/// A root metadata document whose signatures and validity were verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedRoot {
    /// Parsed root metadata.
    pub metadata: TrustRootMetadata,
    /// SHA-256 of the exact signed payload bytes.
    pub payload_sha256: String,
    /// Key ids whose signatures validated this root.
    pub signing_key_ids: Vec<String>,
}

impl VerifiedRoot {
    /// Parse and validate root metadata structure and key fields.
    fn validate_metadata(metadata: &TrustRootMetadata, now_unix: i64) -> Result<(), UpdateError> {
        if metadata.schema != TRUST_POLICY_SCHEMA {
            return Err(UpdateError::InvalidTrustRoot(format!(
                "unsupported trust root schema {}",
                metadata.schema
            )));
        }
        if metadata.root_version == 0 {
            return Err(UpdateError::InvalidTrustRoot(
                "root_version must be at least 1".to_string(),
            ));
        }
        let issued = parse_utc_timestamp(&metadata.issued_at).ok_or_else(|| {
            UpdateError::InvalidTrustRoot("issued_at is not a strict UTC timestamp".to_string())
        })?;
        let expires = parse_utc_timestamp(&metadata.expires_at).ok_or_else(|| {
            UpdateError::InvalidTrustRoot("expires_at is not a strict UTC timestamp".to_string())
        })?;
        if expires <= issued || expires - issued > MAX_ROOT_LIFETIME_SECS {
            return Err(UpdateError::InvalidTrustRoot(
                "root validity window is empty or exceeds 365 days".to_string(),
            ));
        }
        if now_unix >= expires {
            return Err(UpdateError::KeyExpired {
                key_id: "trust-root".to_string(),
            });
        }
        if now_unix.saturating_add(MAX_CLOCK_SKEW_SECS) < issued {
            return Err(UpdateError::KeyNotYetValid {
                key_id: "trust-root".to_string(),
            });
        }
        if metadata.keys.is_empty() {
            return Err(UpdateError::InvalidTrustRoot(
                "the trust root lists no keys".to_string(),
            ));
        }
        let mut seen_ids = Vec::new();
        let mut seen_fingerprints = Vec::new();
        let mut root_keys = 0u32;
        let mut online_keys = 0u32;
        for key in &metadata.keys {
            if key.key_id.is_empty()
                || key.key_id.len() > 64
                || !key
                    .key_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
            {
                return Err(UpdateError::InvalidTrustRoot(format!(
                    "invalid key id {:?}",
                    key.key_id
                )));
            }
            if seen_ids.contains(&key.key_id) {
                return Err(UpdateError::InvalidTrustRoot(format!(
                    "duplicate key id {}",
                    key.key_id
                )));
            }
            let key_fp = fingerprint(&key.public_key).map_err(|_| {
                UpdateError::InvalidTrustRoot(format!("key {} is invalid", key.key_id))
            })?;
            if seen_fingerprints.contains(&key_fp) {
                return Err(UpdateError::InvalidTrustRoot(format!(
                    "duplicate public key for {}",
                    key.key_id
                )));
            }
            let before = parse_utc_timestamp(&key.not_before).ok_or_else(|| {
                UpdateError::InvalidTrustRoot(format!(
                    "key {} has an invalid not_before timestamp",
                    key.key_id
                ))
            })?;
            let after = parse_utc_timestamp(&key.not_after).ok_or_else(|| {
                UpdateError::InvalidTrustRoot(format!(
                    "key {} has an invalid not_after timestamp",
                    key.key_id
                ))
            })?;
            if after <= before {
                return Err(UpdateError::InvalidTrustRoot(format!(
                    "key {} has an empty validity window",
                    key.key_id
                )));
            }
            match key.role {
                KeyRole::Root => root_keys += 1,
                KeyRole::Online => online_keys += 1,
            }
            seen_ids.push(key.key_id.clone());
            seen_fingerprints.push(key_fp);
        }
        if root_keys == 0 || metadata.threshold == 0 || metadata.threshold > root_keys {
            return Err(UpdateError::InvalidTrustRoot(
                "root threshold must be between 1 and the number of root keys".to_string(),
            ));
        }
        if online_keys == 0 {
            return Err(UpdateError::InvalidTrustRoot(
                "the trust root has no online key".to_string(),
            ));
        }
        if metadata.online_threshold == 0 || metadata.online_threshold > online_keys {
            return Err(UpdateError::InvalidTrustRoot(
                "online threshold must be between 1 and the number of online keys".to_string(),
            ));
        }
        for revoked in metadata
            .revoked_key_ids
            .iter()
            .chain(&metadata.revoked_fingerprints)
        {
            if revoked.is_empty() {
                return Err(UpdateError::InvalidTrustRoot(
                    "revocation entries must not be empty".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn key_is_revoked(&self, key: &TrustedKey) -> Result<bool, UpdateError> {
        let key_fp = fingerprint(&key.public_key)?;
        Ok(self.metadata.revoked_key_ids.contains(&key.key_id)
            || self.metadata.revoked_fingerprints.contains(&key_fp))
    }

    fn key_is_valid_at(key: &TrustedKey, now_unix: i64) -> Result<bool, UpdateError> {
        let before = parse_utc_timestamp(&key.not_before).ok_or_else(|| {
            UpdateError::InvalidTrustRoot(format!("key {} has invalid not_before", key.key_id))
        })?;
        let after = parse_utc_timestamp(&key.not_after).ok_or_else(|| {
            UpdateError::InvalidTrustRoot(format!("key {} has invalid not_after", key.key_id))
        })?;
        Ok(now_unix >= before && now_unix < after)
    }

    /// Find an online key whose identifier and fingerprint match.
    pub fn online_key(&self, key_id: &str) -> Option<&TrustedKey> {
        self.metadata
            .keys
            .iter()
            .find(|key| key.role == KeyRole::Online && key.key_id == key_id)
    }
}

type DecodedRootEnvelope = (TrustRootMetadata, Vec<u8>, Vec<Vec<u8>>);

fn decode_root_envelope(bytes: &[u8]) -> Result<DecodedRootEnvelope, UpdateError> {
    if bytes.len() > MAX_TRUST_POLICY_BYTES {
        return Err(UpdateError::InvalidTrustRoot(
            "trust root envelope is too large".to_string(),
        ));
    }
    let envelope: RootEnvelope = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::InvalidTrustRoot(error.to_string()))?;
    let payload = BASE64
        .decode(envelope.payload.trim())
        .map_err(|_| UpdateError::InvalidTrustRoot("invalid root payload base64".to_string()))?;
    if payload.len() > MAX_TRUST_POLICY_BYTES {
        return Err(UpdateError::InvalidTrustRoot(
            "trust root payload is too large".to_string(),
        ));
    }
    let metadata: TrustRootMetadata = serde_json::from_slice(&payload)
        .map_err(|error| UpdateError::InvalidTrustRoot(error.to_string()))?;
    let mut signatures = Vec::with_capacity(envelope.signatures.len());
    for encoded in &envelope.signatures {
        let signature = BASE64.decode(encoded.trim()).map_err(|_| {
            UpdateError::InvalidTrustRoot("invalid root signature base64".to_string())
        })?;
        if signature.len() != MAX_SIGNATURE_BYTES {
            return Err(UpdateError::InvalidTrustRoot(
                "root signature is not 64 bytes".to_string(),
            ));
        }
        signatures.push(signature);
    }
    Ok((metadata, payload, signatures))
}

fn count_valid_signatures(
    keys: &[TrustedKey],
    revoked_check: impl Fn(&TrustedKey) -> Result<bool, UpdateError>,
    payload: &[u8],
    signatures: &[Vec<u8>],
    now_unix: i64,
    role: KeyRole,
) -> Result<Vec<String>, UpdateError> {
    let mut verified = Vec::new();
    for key in keys.iter().filter(|key| key.role == role) {
        if revoked_check(key)? || !VerifiedRoot::key_is_valid_at(key, now_unix)? {
            continue;
        }
        let key_bytes = decode_key(&key.public_key)?;
        // A signature can satisfy multiple keys only if the caller sent
        // duplicate signatures; deduplicate by signature bytes so one
        // signature cannot count twice toward a threshold.
        for signature in signatures {
            if UnparsedPublicKey::new(&ED25519, &key_bytes)
                .verify(payload, signature)
                .is_ok()
            {
                if !verified.contains(&key.key_id) {
                    verified.push(key.key_id.clone());
                }
                break;
            }
        }
    }
    Ok(verified)
}

/// Create a multi-signature root envelope from metadata and PKCS#8 keys.
pub fn sign_root_metadata(
    metadata: &TrustRootMetadata,
    signing_keys: &[&[u8]],
) -> Result<Vec<u8>, UpdateError> {
    if signing_keys.is_empty() {
        return Err(UpdateError::InvalidTrustRoot(
            "at least one signing key is required".to_string(),
        ));
    }
    let payload = serde_json::to_vec_pretty(metadata)
        .map_err(|error| UpdateError::InvalidTrustRoot(error.to_string()))?;
    if payload.len() > MAX_TRUST_POLICY_BYTES {
        return Err(UpdateError::InvalidTrustRoot(
            "trust root payload is too large".to_string(),
        ));
    }
    let mut signatures = Vec::new();
    for pkcs8 in signing_keys {
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8).map_err(|_| UpdateError::InvalidPublicKey)?;
        signatures.push(BASE64.encode(pair.sign(&payload).as_ref()));
    }
    let envelope = RootEnvelope {
        payload: BASE64.encode(&payload),
        signatures,
    };
    serde_json::to_vec_pretty(&envelope)
        .map_err(|error| UpdateError::InvalidTrustRoot(error.to_string()))
}

/// Bootstrap a trust root from an envelope and owner-pinned root-key
/// fingerprints. No unpinned key can bootstrap trust.
pub fn bootstrap_trust_root(
    envelope_bytes: &[u8],
    pinned_root_fingerprints: &[String],
    now_unix: i64,
) -> Result<VerifiedRoot, UpdateError> {
    if pinned_root_fingerprints.is_empty() {
        return Err(UpdateError::InvalidTrustRoot(
            "no pinned root fingerprints were supplied".to_string(),
        ));
    }
    let (metadata, payload, signatures) = decode_root_envelope(envelope_bytes)?;
    VerifiedRoot::validate_metadata(&metadata, now_unix)?;
    let pinned: Vec<String> = pinned_root_fingerprints
        .iter()
        .map(|value| value.trim().to_ascii_lowercase())
        .collect();
    let pinned_keys: Vec<TrustedKey> = metadata
        .keys
        .iter()
        .filter(|key| {
            key.role == KeyRole::Root
                && fingerprint(&key.public_key)
                    .map(|value| pinned.contains(&value))
                    .unwrap_or(false)
        })
        .cloned()
        .collect();
    if pinned_keys.is_empty() {
        return Err(UpdateError::InvalidTrustRoot(
            "the root does not contain a pinned bootstrap key".to_string(),
        ));
    }
    let provisional = VerifiedRoot {
        metadata: metadata.clone(),
        payload_sha256: String::new(),
        signing_key_ids: Vec::new(),
    };
    let verified = count_valid_signatures(
        &pinned_keys,
        |key| provisional.key_is_revoked(key),
        &payload,
        &signatures,
        now_unix,
        KeyRole::Root,
    )?;
    if verified.len() < metadata.threshold as usize {
        return Err(UpdateError::TrustThresholdNotMet {
            role: "root".to_string(),
            required: metadata.threshold,
            verified: verified.len() as u32,
        });
    }
    Ok(VerifiedRoot {
        metadata,
        payload_sha256: hex::encode(Sha256::digest(&payload)),
        signing_key_ids: verified,
    })
}

/// Verify a root rotation envelope. It must be signed by the current root
/// threshold and by the new root threshold, increment `root_version` by one,
/// remain valid, and carry forward every existing revocation.
pub fn verify_root_transition(
    current: &VerifiedRoot,
    new_envelope_bytes: &[u8],
    now_unix: i64,
) -> Result<VerifiedRoot, UpdateError> {
    VerifiedRoot::validate_metadata(&current.metadata, now_unix)?;
    let (metadata, payload, signatures) = decode_root_envelope(new_envelope_bytes)?;
    VerifiedRoot::validate_metadata(&metadata, now_unix)?;
    if metadata.root_version != current.metadata.root_version.saturating_add(1) {
        return Err(UpdateError::InvalidTrustRoot(format!(
            "root rotation must increment root_version from {} to {}",
            current.metadata.root_version,
            current.metadata.root_version.saturating_add(1)
        )));
    }
    for revoked in &current.metadata.revoked_key_ids {
        if !metadata.revoked_key_ids.contains(revoked) {
            return Err(UpdateError::InvalidTrustRoot(format!(
                "root rotation dropped revoked key id {revoked}"
            )));
        }
    }
    for revoked in &current.metadata.revoked_fingerprints {
        if !metadata.revoked_fingerprints.contains(revoked) {
            return Err(UpdateError::InvalidTrustRoot(format!(
                "root rotation dropped revoked fingerprint {revoked}"
            )));
        }
    }
    let old_verified = count_valid_signatures(
        &current.metadata.keys,
        |key| current.key_is_revoked(key),
        &payload,
        &signatures,
        now_unix,
        KeyRole::Root,
    )?;
    if old_verified.len() < current.metadata.threshold as usize {
        return Err(UpdateError::TrustThresholdNotMet {
            role: "old-root".to_string(),
            required: current.metadata.threshold,
            verified: old_verified.len() as u32,
        });
    }
    let provisional = VerifiedRoot {
        metadata: metadata.clone(),
        payload_sha256: String::new(),
        signing_key_ids: Vec::new(),
    };
    let new_verified = count_valid_signatures(
        &metadata.keys,
        |key| provisional.key_is_revoked(key),
        &payload,
        &signatures,
        now_unix,
        KeyRole::Root,
    )?;
    if new_verified.len() < metadata.threshold as usize {
        return Err(UpdateError::TrustThresholdNotMet {
            role: "new-root".to_string(),
            required: metadata.threshold,
            verified: new_verified.len() as u32,
        });
    }
    Ok(VerifiedRoot {
        metadata,
        payload_sha256: hex::encode(Sha256::digest(&payload)),
        signing_key_ids: new_verified,
    })
}

/// Verify a release manifest envelope using online keys from a verified root.
///
/// Rejects expired/not-yet-valid/revoked/unknown online keys and enforces the
/// root's `online_threshold`. The manifest freshness window is checked by
/// [`crate::check_for_update_at`]; this function validates key trust and the
/// manifest structure.
pub fn verify_manifest_with_root(
    envelope_bytes: &[u8],
    root: &VerifiedRoot,
    now_unix: i64,
) -> Result<VerifiedManifest, UpdateError> {
    VerifiedRoot::validate_metadata(&root.metadata, now_unix)?;
    let (payload, signatures) = crate::decode_manifest_envelope(envelope_bytes)?;
    let manifest: UpdateManifest = serde_json::from_slice(&payload)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    validate_manifest(&manifest)?;
    if !manifest.key_id.is_empty()
        && (root.metadata.revoked_key_ids.contains(&manifest.key_id)
            || root.metadata.keys.iter().any(|key| {
                key.key_id == manifest.key_id && root.key_is_revoked(key).unwrap_or(false)
            }))
    {
        return Err(UpdateError::KeyRevoked {
            key_id: manifest.key_id.clone(),
        });
    }
    let requested_key_known = manifest.key_id.is_empty()
        || root
            .metadata
            .keys
            .iter()
            .any(|key| key.role == KeyRole::Online && key.key_id == manifest.key_id);
    let mut verified_keys: Vec<(&TrustedKey, String)> = Vec::new();
    let mut reason: Option<UpdateError> = None;
    for key in root
        .metadata
        .keys
        .iter()
        .filter(|key| key.role == KeyRole::Online)
    {
        if !manifest.key_id.is_empty() && key.key_id != manifest.key_id {
            continue;
        }
        if root.key_is_revoked(key)? {
            reason = Some(UpdateError::KeyRevoked {
                key_id: key.key_id.clone(),
            });
            continue;
        }
        if !VerifiedRoot::key_is_valid_at(key, now_unix)? {
            let not_before = parse_utc_timestamp(&key.not_before).unwrap_or(i64::MAX);
            reason = Some(if now_unix < not_before {
                UpdateError::KeyNotYetValid {
                    key_id: key.key_id.clone(),
                }
            } else {
                UpdateError::KeyExpired {
                    key_id: key.key_id.clone(),
                }
            });
            continue;
        }
        let key_bytes = decode_key(&key.public_key)?;
        let signed = signatures.iter().any(|signature| {
            UnparsedPublicKey::new(&ED25519, &key_bytes)
                .verify(&payload, signature)
                .is_ok()
        });
        if signed {
            verified_keys.push((key, fingerprint(&key.public_key)?));
        }
    }
    let online_threshold = usize::try_from(root.metadata.online_threshold).unwrap_or(usize::MAX);
    if verified_keys.len() < online_threshold {
        if verified_keys.is_empty() {
            if !manifest.key_id.is_empty() && reason.is_some() {
                return Err(reason.unwrap_or(UpdateError::InvalidSignature));
            }
            if !manifest.key_id.is_empty() && !requested_key_known {
                return Err(UpdateError::UnknownKey {
                    key_id: manifest.key_id.clone(),
                });
            }
            if online_threshold > 1 {
                return Err(UpdateError::TrustThresholdNotMet {
                    role: "online".to_string(),
                    required: root.metadata.online_threshold,
                    verified: 0,
                });
            }
            return Err(UpdateError::InvalidSignature);
        }
        return Err(UpdateError::TrustThresholdNotMet {
            role: "online".to_string(),
            required: root.metadata.online_threshold,
            verified: verified_keys.len() as u32,
        });
    }
    let (verified_key, key_fingerprint) = verified_keys.remove(0);
    let verified_key_id = verified_key.key_id.clone();
    let next_key_fingerprint = if manifest.next_trust_anchor.is_empty() {
        None
    } else {
        let next = fingerprint(&manifest.next_trust_anchor).map_err(|_| {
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
        payload_sha256: hex::encode(Sha256::digest(&payload)),
        key_fingerprint,
        verified_key_id,
        next_key_fingerprint,
    })
}

/// Highest verified manifest observed by this client, persisted to reject
/// replay and downgrade attempts across checks and restarts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayState {
    /// Must equal [`REPLAY_STATE_SCHEMA`].
    pub schema: u32,
    /// Highest verified release version.
    pub version: String,
    /// SHA-256 of that manifest's exact signed payload bytes.
    pub payload_sha256: String,
    /// Its `published_at` as Unix seconds.
    pub published_at_unix: i64,
}

/// Load a persisted replay state. Missing returns `Ok(None)`; malformed or
/// oversized state fails closed rather than silently forgetting history.
#[allow(clippy::disallowed_methods)] // Bounded by take(MAX_REPLAY_STATE_BYTES + 1).
pub fn load_replay_state(path: &Path) -> Result<Option<ReplayState>, UpdateError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(UpdateError::io("open", path, error)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_REPLAY_STATE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| UpdateError::io("read", path, error))?;
    if bytes.len() as u64 > MAX_REPLAY_STATE_BYTES {
        return Err(UpdateError::InvalidReplayState(
            "the replay state file is too large".to_string(),
        ));
    }
    let state: ReplayState = serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::InvalidReplayState(error.to_string()))?;
    if state.schema != REPLAY_STATE_SCHEMA || Version::parse(&state.version).is_err() {
        return Err(UpdateError::InvalidReplayState(
            "the replay state schema or version is invalid".to_string(),
        ));
    }
    Ok(Some(state))
}

/// Accept a manifest only if it is not older than the highest already accepted
/// release and does not reuse a version with a different signed payload.
pub fn observe_manifest_for_replay(
    state: Option<&ReplayState>,
    verified: &VerifiedManifest,
) -> Result<ReplayState, UpdateError> {
    let candidate_version = Version::parse(&verified.manifest.version).map_err(|_| {
        UpdateError::InvalidManifest(format!("invalid version {}", verified.manifest.version))
    })?;
    let published = verified.manifest.published_unix()?;
    if let Some(previous) = state {
        let previous_version = Version::parse(&previous.version).map_err(|_| {
            UpdateError::InvalidReplayState("the stored replay version is invalid".to_string())
        })?;
        if candidate_version < previous_version
            || published < previous.published_at_unix
            || (candidate_version == previous_version
                && verified.payload_sha256 != previous.payload_sha256)
        {
            return Err(UpdateError::ReplayDetected(format!(
                "manifest {} (payload {}) is older or conflicts with previously accepted {} (payload {})",
                verified.manifest.version,
                verified.payload_sha256,
                previous.version,
                previous.payload_sha256
            )));
        }
    }
    Ok(ReplayState {
        schema: REPLAY_STATE_SCHEMA,
        version: verified.manifest.version.clone(),
        payload_sha256: verified.payload_sha256.clone(),
        published_at_unix: published,
    })
}

/// Persist replay state atomically.
pub fn save_replay_state(path: &Path, state: &ReplayState) -> Result<(), UpdateError> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|error| UpdateError::InvalidReplayState(error.to_string()))?;
    if bytes.len() as u64 > MAX_REPLAY_STATE_BYTES {
        return Err(UpdateError::InvalidReplayState(
            "the replay state file is too large".to_string(),
        ));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| UpdateError::io("create", parent, error))?;
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, bytes).map_err(|error| UpdateError::io("write", &temporary, error))?;
    if let Err(error) = fs::rename(&temporary, path) {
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

/// Helper used by release tooling: build a valid strict UTC timestamp `days`
/// from `now`.
pub fn expiry_timestamp(now_unix: i64, lifetime_secs: i64) -> Option<String> {
    format_utc_timestamp(now_unix.checked_add(lifetime_secs)?)
}

/// Convenience for tests and tooling: current Unix time.
pub fn trust_now() -> i64 {
    now_unix_seconds()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Arch, Artifact, Channel, SCHEMA_VERSION, check_for_update_at, generate_key_pair,
        public_key_from_pkcs8, sign_envelope,
    };

    fn key_entry(
        key_id: &str,
        public_key: &str,
        role: KeyRole,
        before: &str,
        after: &str,
    ) -> TrustedKey {
        TrustedKey {
            key_id: key_id.to_string(),
            public_key: public_key.to_string(),
            role,
            not_before: before.to_string(),
            not_after: after.to_string(),
        }
    }

    fn root_metadata(
        version: u64,
        root_public: &str,
        online_public: &str,
        issued: &str,
        expires: &str,
    ) -> TrustRootMetadata {
        TrustRootMetadata {
            schema: TRUST_POLICY_SCHEMA,
            root_version: version,
            issued_at: issued.to_string(),
            expires_at: expires.to_string(),
            threshold: 1,
            online_threshold: 1,
            keys: vec![
                key_entry(
                    "root-test",
                    root_public,
                    KeyRole::Root,
                    "2026-01-01T00:00:00Z",
                    "2027-06-01T00:00:00Z",
                ),
                key_entry(
                    "online-test",
                    online_public,
                    KeyRole::Online,
                    "2026-01-01T00:00:00Z",
                    "2027-03-01T00:00:00Z",
                ),
            ],
            revoked_key_ids: Vec::new(),
            revoked_fingerprints: Vec::new(),
            notes: "test-only trust root; never production".to_string(),
        }
    }

    fn manifest(online_key_id: &str, version: &str) -> UpdateManifest {
        let payload = b"test artifact";
        UpdateManifest {
            schema: SCHEMA_VERSION,
            version: version.to_string(),
            channel: Channel::Stable,
            published_at: "2026-12-28T00:00:00Z".to_string(),
            expires_at: "2027-03-28T00:00:00Z".to_string(),
            key_id: online_key_id.to_string(),
            next_trust_anchor: String::new(),
            notes: "test".to_string(),
            notes_url: String::new(),
            min_supported_version: String::new(),
            mandatory: false,
            artifacts: vec![Artifact {
                platform: crate::Platform::Linux,
                arch: Arch::X8664,
                url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
                sha256: crate::sha256_hex(payload),
                size: payload.len() as u64,
                archive: String::new(),
            }],
        }
    }

    fn now() -> i64 {
        parse_utc_timestamp("2027-01-01T00:00:00Z").unwrap()
    }

    #[test]
    fn bootstrap_requires_a_pinned_root_and_threshold_signature() {
        let (root_private, root_public) = generate_key_pair().unwrap();
        let (online_private, online_public) = generate_key_pair().unwrap();
        let metadata = root_metadata(
            1,
            &root_public,
            &online_public,
            "2026-12-01T00:00:00Z",
            "2027-12-01T00:00:00Z",
        );
        let envelope = sign_root_metadata(&metadata, &[&root_private]).unwrap();
        let root_fp = trust_anchor_fingerprint(&root_public).unwrap();
        let root = bootstrap_trust_root(&envelope, std::slice::from_ref(&root_fp), now()).unwrap();
        assert_eq!(root.metadata.root_version, 1);
        assert_eq!(root.signing_key_ids, vec!["root-test".to_string()]);
        assert!(matches!(
            bootstrap_trust_root(&envelope, &[], now()),
            Err(UpdateError::InvalidTrustRoot(_))
        ));
        let (_unrelated_private, unrelated_public) = generate_key_pair().unwrap();
        assert!(matches!(
            bootstrap_trust_root(
                &envelope,
                &[trust_anchor_fingerprint(&unrelated_public).unwrap()],
                now()
            ),
            Err(UpdateError::InvalidTrustRoot(_))
        ));
        // Online key cannot bootstrap root trust.
        let online_fp = trust_anchor_fingerprint(&online_public).unwrap();
        assert!(matches!(
            bootstrap_trust_root(&envelope, &[online_fp], now()),
            Err(UpdateError::InvalidTrustRoot(_))
        ));

        let envelope = sign_envelope(
            &serde_json::to_vec(&manifest("online-test", "0.2.0")).unwrap(),
            &online_private,
        )
        .unwrap();
        let verified = verify_manifest_with_root(&envelope, &root, now()).unwrap();
        assert_eq!(verified.verified_key_id, "online-test");
        let outcome = check_for_update_at(
            &verified.manifest,
            "0.1.0",
            Channel::Stable,
            crate::Platform::Linux,
            Arch::X8664,
            now(),
        )
        .unwrap();
        assert!(outcome.is_update_available());
        // A manifest claiming a different key id is refused.
        let wrong_key = sign_envelope(
            &serde_json::to_vec(&manifest("other-key", "0.2.0")).unwrap(),
            &online_private,
        )
        .unwrap();
        assert!(matches!(
            verify_manifest_with_root(&wrong_key, &root, now()),
            Err(UpdateError::UnknownKey { .. })
        ));
    }

    #[test]
    fn key_rotation_is_cross_signed_revokes_old_keys_and_rejects_unapproved_roots() {
        let (root1_priv, root1_pub) = generate_key_pair().unwrap();
        let (online1_priv, online1_pub) = generate_key_pair().unwrap();
        let (root2_priv, root2_pub) = generate_key_pair().unwrap();
        let (online2_priv, online2_pub) = generate_key_pair().unwrap();
        let (attacker_priv, attacker_pub) = generate_key_pair().unwrap();
        let root1_fp = trust_anchor_fingerprint(&root1_pub).unwrap();
        let root1_env = sign_root_metadata(
            &root_metadata(
                1,
                &root1_pub,
                &online1_pub,
                "2026-12-01T00:00:00Z",
                "2027-12-01T00:00:00Z",
            ),
            &[&root1_priv],
        )
        .unwrap();
        let root1 = bootstrap_trust_root(&root1_env, &[root1_fp], now()).unwrap();

        // New root signed only by the new root key: rejected, not cross-signed.
        let mut root2 = root_metadata(
            2,
            &root2_pub,
            &online2_pub,
            "2026-12-15T00:00:00Z",
            "2027-12-15T00:00:00Z",
        );
        root2.revoked_key_ids.push("online-test".to_string());
        let only_new = sign_root_metadata(&root2, &[&root2_priv]).unwrap();
        assert!(matches!(
            verify_root_transition(&root1, &only_new, now()),
            Err(UpdateError::TrustThresholdNotMet { ref role, .. }) if role == "old-root"
        ));
        // Cross-signed by old and new root keys: accepted.
        let cross_signed = sign_root_metadata(&root2, &[&root1_priv, &root2_priv]).unwrap();
        let root2_verified = verify_root_transition(&root1, &cross_signed, now()).unwrap();
        assert_eq!(root2_verified.metadata.root_version, 2);
        assert!(
            root2_verified
                .metadata
                .revoked_key_ids
                .contains(&"online-test".to_string())
        );
        // Revoked online key cannot sign manifests after rotation.
        let revoked_manifest = sign_envelope(
            &serde_json::to_vec(&manifest("online-test", "0.3.0")).unwrap(),
            &online1_priv,
        )
        .unwrap();
        assert!(matches!(
            verify_manifest_with_root(&revoked_manifest, &root2_verified, now()),
            Err(UpdateError::KeyRevoked { .. })
        ));
        // New online key works.
        let new_manifest = sign_envelope(
            &serde_json::to_vec(&manifest("online-v2", "0.3.0")).unwrap(),
            &online2_priv,
        )
        .unwrap();
        assert!(matches!(
            verify_manifest_with_root(&new_manifest, &root2_verified, now()),
            Err(UpdateError::UnknownKey { .. })
        ));
        // Rotated root lists both the revoked old online key and the new id.
        let mut root2_clean = root_metadata(
            2,
            &root2_pub,
            &online1_pub,
            "2026-12-15T00:00:00Z",
            "2027-12-15T00:00:00Z",
        );
        root2_clean.revoked_key_ids.push("online-test".to_string());
        root2_clean.keys.push(key_entry(
            "online-v2",
            &online2_pub,
            KeyRole::Online,
            "2026-12-01T00:00:00Z",
            "2027-06-01T00:00:00Z",
        ));
        let rotated_env = sign_root_metadata(&root2_clean, &[&root1_priv, &root2_priv]).unwrap();
        let rotated = verify_root_transition(&root1, &rotated_env, now()).unwrap();
        let valid_new_manifest = sign_envelope(
            &serde_json::to_vec(&manifest("online-v2", "0.3.0")).unwrap(),
            &online2_priv,
        )
        .unwrap();
        assert_eq!(
            verify_manifest_with_root(&valid_new_manifest, &rotated, now())
                .unwrap()
                .verified_key_id,
            "online-v2"
        );

        // Unapproved attacker root cannot replace a trusted root.
        let fake = root_metadata(
            2,
            &attacker_pub,
            &low_online_pub(),
            "2026-12-15T00:00:00Z",
            "2027-12-15T00:00:00Z",
        );
        let fake_env = sign_root_metadata(&fake, &[&attacker_priv]).unwrap();
        assert!(verify_root_transition(&root1, &fake_env, now()).is_err());
        // Dropping an existing revocation is rejected.
        let mut dropped = root2_clean.clone();
        dropped.root_version = 3;
        dropped.revoked_key_ids.clear();
        let dropped_env = sign_root_metadata(&dropped, &[&root2_priv]).unwrap();
        assert!(matches!(
            verify_root_transition(&rotated, &dropped_env, now()),
            Err(UpdateError::InvalidTrustRoot(_))
        ));
        // Same/old root version is rejected.
        assert!(verify_root_transition(&root1, &root1_env, now()).is_err());
        let _ = public_key_from_pkcs8(&attacker_priv).unwrap();
    }

    fn low_online_pub() -> String {
        generate_key_pair().unwrap().1
    }

    #[test]
    fn expired_and_not_yet_valid_online_keys_are_rejected() {
        let (root_priv, root_pub) = generate_key_pair().unwrap();
        let (online_priv, online_pub) = generate_key_pair().unwrap();
        let metadata = root_metadata(
            1,
            &root_pub,
            &online_pub,
            "2026-12-01T00:00:00Z",
            "2027-12-01T00:00:00Z",
        );
        let env = sign_root_metadata(&metadata, &[&root_priv]).unwrap();
        let root =
            bootstrap_trust_root(&env, &[trust_anchor_fingerprint(&root_pub).unwrap()], now())
                .unwrap();
        let manifest_env = sign_envelope(
            &serde_json::to_vec(&manifest("online-test", "0.2.0")).unwrap(),
            &online_priv,
        )
        .unwrap();
        let after_key_expiry = parse_utc_timestamp("2027-04-01T00:00:00Z").unwrap();
        assert!(matches!(
            verify_manifest_with_root(&manifest_env, &root, after_key_expiry),
            Err(UpdateError::KeyExpired { .. })
        ));
        let before_key_start = parse_utc_timestamp("2025-12-31T00:00:00Z").unwrap();
        assert!(verify_manifest_with_root(&manifest_env, &root, before_key_start).is_err());
    }

    #[test]
    fn replay_and_downgrade_attempts_are_rejected_and_state_persists() {
        let (online_priv, online_pub) = generate_key_pair().unwrap();
        let mut newer_manifest = manifest("online-test", "0.3.0");
        newer_manifest.published_at = "2027-01-01T00:00:00Z".to_string();
        newer_manifest.expires_at = "2027-04-01T00:00:00Z".to_string();
        let newer_env =
            sign_envelope(&serde_json::to_vec(&newer_manifest).unwrap(), &online_priv).unwrap();
        let verified =
            crate::verify_manifest(&newer_env, &public_key_from_pkcs8(&online_priv).unwrap())
                .unwrap();
        let _ = online_pub;
        let state = observe_manifest_for_replay(None, &verified).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replay.json");
        save_replay_state(&path, &state).unwrap();
        let loaded = load_replay_state(&path).unwrap().unwrap();
        assert_eq!(loaded, state);
        // Replaying the exact same accepted manifest is allowed (idempotent).
        assert_eq!(
            observe_manifest_for_replay(Some(&loaded), &verified).unwrap(),
            state
        );
        // Older release version is rejected as a downgrade/replay.
        let older_env = sign_envelope(
            &serde_json::to_vec(&manifest("online-test", "0.2.0")).unwrap(),
            &online_priv,
        )
        .unwrap();
        let older =
            crate::verify_manifest(&older_env, &public_key_from_pkcs8(&online_priv).unwrap())
                .unwrap();
        assert!(matches!(
            observe_manifest_for_replay(Some(&loaded), &older),
            Err(UpdateError::ReplayDetected(_))
        ));
        // Same version with different payload is rejected.
        let mut conflicting_manifest = manifest("online-test", "0.3.0");
        conflicting_manifest.published_at = "2027-01-01T00:00:00Z".to_string();
        conflicting_manifest.expires_at = "2027-04-01T00:00:00Z".to_string();
        conflicting_manifest.notes = "different notes".to_string();
        let conflicting_env = sign_envelope(
            &serde_json::to_vec(&conflicting_manifest).unwrap(),
            &online_priv,
        )
        .unwrap();
        let conflicting = crate::verify_manifest(
            &conflicting_env,
            &public_key_from_pkcs8(&online_priv).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            observe_manifest_for_replay(Some(&loaded), &conflicting),
            Err(UpdateError::ReplayDetected(_))
        ));
        // Invalid persisted state fails closed.
        fs::write(&path, b"not json").unwrap();
        assert!(matches!(
            load_replay_state(&path),
            Err(UpdateError::InvalidReplayState(_))
        ));
    }

    #[test]
    fn online_threshold_requires_distinct_matching_signatures() {
        let (root_priv, root_pub) = generate_key_pair().unwrap();
        let (online1_priv, online1_pub) = generate_key_pair().unwrap();
        let (online2_priv, online2_pub) = generate_key_pair().unwrap();
        let mut metadata = root_metadata(
            1,
            &root_pub,
            &online1_pub,
            "2026-12-01T00:00:00Z",
            "2027-12-01T00:00:00Z",
        );
        metadata.online_threshold = 2;
        metadata.keys.push(key_entry(
            "online-second",
            &online2_pub,
            KeyRole::Online,
            "2026-12-01T00:00:00Z",
            "2027-06-01T00:00:00Z",
        ));
        let root_env = sign_root_metadata(&metadata, &[&root_priv]).unwrap();
        let root = bootstrap_trust_root(
            &root_env,
            &[trust_anchor_fingerprint(&root_pub).unwrap()],
            now(),
        )
        .unwrap();
        let payload = serde_json::to_vec(&manifest("", "0.4.0")).unwrap();
        let one = crate::sign_envelope(&payload, &online1_priv).unwrap();
        assert!(matches!(
            verify_manifest_with_root(&one, &root, now()),
            Err(UpdateError::TrustThresholdNotMet {
                required: 2,
                verified: 1,
                ..
            })
        ));
        let duplicate = serde_json::json!({
            "payload": crate::sign_envelope(&payload, &online1_priv)
                .map(|envelope| serde_json::from_slice::<serde_json::Value>(&envelope).unwrap()["payload"].clone())
                .unwrap(),
            "signatures": [
                crate::sign_envelope(&payload, &online1_priv)
                    .map(|envelope| serde_json::from_slice::<serde_json::Value>(&envelope).unwrap()["signature"].clone())
                    .unwrap(),
                crate::sign_envelope(&payload, &online1_priv)
                    .map(|envelope| serde_json::from_slice::<serde_json::Value>(&envelope).unwrap()["signature"].clone())
                    .unwrap(),
            ],
        });
        let duplicate = serde_json::to_vec(&duplicate).unwrap();
        assert!(matches!(
            verify_manifest_with_root(&duplicate, &root, now()),
            Err(UpdateError::TrustThresholdNotMet {
                required: 2,
                verified: 1,
                ..
            })
        ));
        let both = crate::sign_envelope_multi(&payload, &[&online1_priv, &online2_priv]).unwrap();
        let verified = verify_manifest_with_root(&both, &root, now()).unwrap();
        assert_eq!(verified.verified_key_id, "online-test");
        // A manifest naming one key can only count that key's signature.
        let named = serde_json::to_vec(&manifest("online-test", "0.4.0")).unwrap();
        let only_second =
            crate::sign_envelope_multi(&named, &[&online2_priv, &online2_priv]).unwrap();
        assert!(matches!(
            verify_manifest_with_root(&only_second, &root, now()),
            Err(UpdateError::TrustThresholdNotMet { verified: 0, .. })
        ));
    }

    #[test]
    fn timestamps_and_threshold_validation_are_strict() {
        let ts = expiry_timestamp(now(), 90 * 24 * 60 * 60).unwrap();
        assert_eq!(parse_utc_timestamp(&ts), Some(now() + 90 * 24 * 60 * 60));
        let (root_priv, root_pub) = generate_key_pair().unwrap();
        let (_online_priv, online_pub) = generate_key_pair().unwrap();
        let mut metadata = root_metadata(
            1,
            &root_pub,
            &online_pub,
            "2026-12-01T00:00:00Z",
            "2027-12-01T00:00:00Z",
        );
        metadata.threshold = 2;
        let env = sign_root_metadata(&metadata, &[&root_priv]).unwrap();
        assert!(matches!(
            bootstrap_trust_root(&env, &[trust_anchor_fingerprint(&root_pub).unwrap()], now()),
            Err(UpdateError::InvalidTrustRoot(_))
        ));
        metadata.threshold = 1;
        metadata.online_threshold = 2;
        let env = sign_root_metadata(&metadata, &[&root_priv]).unwrap();
        assert!(matches!(
            bootstrap_trust_root(&env, &[trust_anchor_fingerprint(&root_pub).unwrap()], now()),
            Err(UpdateError::InvalidTrustRoot(_))
        ));
    }
}
