//! Generate a reproducible, unmistakably TEST-ONLY signed update feed.
//!
//! This example exists for integration testing and documentation. It derives
//! deterministic Ed25519 test keys from a documented test seed, builds a
//! multi-signature trust root (`root-v1`), signs an update manifest, and
//! verifies the result through the real client trust APIs. With `--rotation`
//! it also emits a cross-signed `root-v2` that rotates root and online keys
//! and revokes the old online key, then verifies the rotated manifest and
//! proves the old online key is rejected.
//!
//! Every output file is prefixed `TEST-ONLY-`, every payload carries a
//! TEST-ONLY note, and the tool refuses to run without `--test-only`. It never
//! writes private keys. Production trust material and feeds are owner-operated
//! using `trust_root_tool` and `release_dryrun`; see `docs/engineering/
//! UPDATE_TRUST_AND_FEED.md`.
//!
//! Usage:
//!   cargo run -p updater --example feed_generator -- --test-only \
//!     --version 0.2.0 --artifact linux/x86_64=dist/subtitle-edit-desktop-linux-x64 \
//!     --output-dir target/test-feed --rotation

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use semver::Version;

use updater::download::{sha256_file_hex, verify_file_against_artifact};
use updater::trust::{
    KeyRole, TrustRootMetadata, TrustedKey, bootstrap_trust_root, observe_manifest_for_replay,
    sign_root_metadata, verify_manifest_with_root, verify_root_transition,
};
use updater::{
    Arch, Artifact, Channel, CheckOutcome, MAX_ARTIFACT_BYTES, Platform, SCHEMA_VERSION,
    UpdateError, UpdateManifest, check_for_update_at, format_utc_timestamp, is_safe_file_name,
    now_unix_seconds, parse_utc_timestamp, sign_envelope, trust_anchor_fingerprint,
    validate_manifest, verify_manifest,
};

/// Public, documented test-only seed. It is intentionally committed so the
/// test feed is reproducible; it must never be used outside TEST-ONLY feeds.
const TEST_ONLY_DEFAULT_SEED_HEX: &str =
    "544553542d4f4e4c592d746573742d666565642d736565642d646f2d6e6f7465";
const TEST_ONLY_NOTE: &str =
    "TEST ONLY - synthetic update feed for tests and documentation; NEVER use in production";
const TEST_ONLY_BASE_URL: &str = "https://updates.test.invalid/subtitle-edit";
const ROOT_LIFETIME_SECS: i64 = 180 * 24 * 60 * 60;
const ONLINE_KEY_LIFETIME_SECS: i64 = 90 * 24 * 60 * 60;
const MANIFEST_LIFETIME_SECS: i64 = 30 * 24 * 60 * 60;

const USAGE: &str = "\
feed_generator - build and verify a clearly marked TEST-ONLY signed update feed

USAGE:
  feed_generator --test-only --version <semver> --output-dir <dir> \
    --artifact <platform/arch>=<raw-executable> [OPTIONS]

REQUIRED:
  --test-only                 Required acknowledgement that all output is test-only
  --version <semver>          Version for the first signed manifest
  --output-dir <dir>          Empty/new directory to receive TEST-ONLY-* files
  --artifact <platform/arch>=<path>
                              Raw executable to list (repeatable); platforms:
                              linux|windows|macos; arches: x86_64|amd64|aarch64|arm64

OPTIONS:
  --rotation                  Also emit cross-signed root-v2 and a rotated manifest
  --next-version <semver>     Version for the rotated manifest
                              (default: next patch version)
  --channel <stable|beta|nightly>  Channel (default: stable)
  --base-url <https-url>      Base URL for artifact links
                              (default: https://updates.test.invalid/subtitle-edit)
  --seed-hex <64 hex chars>   Override the TEST-ONLY deterministic key seed
  --now <UTC time>            Fix issued/published time (YYYY-MM-DDTHH:MM:SSZ)
  -h, --help                  Print this help

OUTPUT (all TEST-ONLY):
  TEST-ONLY-DO-NOT-PUBLISH.txt, TEST-ONLY-public-keys.json,
  TEST-ONLY-trust-root-v1.json, TEST-ONLY-update-manifest-v1.json and, with
  --rotation, TEST-ONLY-trust-root-v2.json, TEST-ONLY-update-manifest-v2.json";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("feed_generator: {message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug)]
struct Options {
    test_only: bool,
    rotation: bool,
    version: String,
    next_version: Option<String>,
    channel: Channel,
    base_url: String,
    output_dir: PathBuf,
    seed_hex: String,
    now: Option<i64>,
    artifacts: Vec<ArtifactSpec>,
}

#[derive(Debug)]
struct ArtifactSpec {
    platform: Platform,
    arch: Arch,
    path: PathBuf,
}

struct TestKey {
    key_id: String,
    pkcs8: Vec<u8>,
    public_key: String,
    fingerprint: String,
}

fn run(args: Vec<String>) -> Result<(), String> {
    let Some(options) = parse_args(args)? else {
        println!("{USAGE}");
        return Ok(());
    };
    if !options.test_only {
        return Err(
            "refusing to run without --test-only: feed_generator only produces TEST-ONLY material; \
             use trust_root_tool and release_dryrun with owner-held keys for production"
                .to_string(),
        );
    }
    if options.artifacts.is_empty() {
        return Err(format!("at least one --artifact is required\n\n{USAGE}"));
    }
    let now = options.now.unwrap_or_else(now_unix_seconds);
    let channel = options.channel;
    let base_url = options.base_url.trim_end_matches('/').to_string();
    let seed = decode_seed(&options.seed_hex)?;

    let root_a = test_key("test-root-a", &seed)?;
    let root_b = test_key("test-root-b", &seed)?;
    let root_c = test_key("test-root-c", &seed)?;
    let online_a = test_key("test-online-a", &seed)?;
    let online_b = test_key("test-online-b", &seed)?;

    let root_v1 = build_root_v1(&root_a, &root_b, &online_a, now)?;
    let manifest_v1 = build_manifest(
        &options,
        &channel,
        &base_url,
        &options.version,
        &online_a,
        now,
    )?;
    let root_v1_envelope =
        sign_root_metadata(&root_v1, &[&root_a.pkcs8, &root_b.pkcs8]).map_err(stringify)?;
    let manifest_v1_envelope = sign_manifest(&manifest_v1, &online_a)?;

    // Self-verify through the real client trust API before writing anything.
    let pinned = vec![root_a.fingerprint.clone(), root_b.fingerprint.clone()];
    let verified_root_v1 =
        bootstrap_trust_root(&root_v1_envelope, &pinned, now).map_err(stringify)?;
    let verified_v1 = verify_manifest_with_root(&manifest_v1_envelope, &verified_root_v1, now)
        .map_err(stringify)?;
    if verified_v1.manifest != manifest_v1 {
        return Err("verified manifest v1 differs from the generated manifest".to_string());
    }
    let replay_v1 = observe_manifest_for_replay(None, &verified_v1).map_err(stringify)?;
    verify_outcome(&manifest_v1, &options, channel, now)?;

    // Also prove validity through the pinned single-anchor API so the test
    // feed works with both trust-root and legacy pinned-key verification.
    let legacy = verify_manifest(&manifest_v1_envelope, &online_a.public_key).map_err(stringify)?;
    if legacy.manifest != manifest_v1 {
        return Err("legacy pinned-anchor verification differed".to_string());
    }

    let rotation = if options.rotation {
        Some(build_rotation(
            &root_a,
            &root_b,
            &root_c,
            &online_b,
            &verified_root_v1,
            &manifest_v1_envelope,
            &options,
            channel,
            &base_url,
            now,
        )?)
    } else {
        None
    };

    create_empty_output_dir(&options.output_dir)?;
    let warning = "TEST-ONLY UPDATE FEED\n\
         =====================\n\
         These files are synthetic test material generated by feed_generator.\n\
         The Ed25519 keys are derived from a public test seed and offer NO security.\n\
         Do not publish, mirror, or configure these files as a production feed or trust anchor.\n";
    write_new(
        &options.output_dir.join("TEST-ONLY-DO-NOT-PUBLISH.txt"),
        warning.as_bytes(),
    )?;
    write_new(
        &options.output_dir.join("TEST-ONLY-trust-root-v1.json"),
        &root_v1_envelope,
    )?;
    write_new(
        &options.output_dir.join("TEST-ONLY-update-manifest-v1.json"),
        &manifest_v1_envelope,
    )?;

    let mut public_keys = serde_json::json!({
        "test_only": true,
        "warning": TEST_ONLY_NOTE,
        "seed_hex": options.seed_hex,
        "root_v1": {
            "root_version": root_v1.root_version,
            "threshold": root_v1.threshold,
            "online_threshold": root_v1.online_threshold,
            "pinned_root_fingerprints": [root_a.fingerprint, root_b.fingerprint],
        },
        "keys": [
            public_entry(&root_a),
            public_entry(&root_b),
            public_entry(&root_c),
            public_entry(&online_a),
            public_entry(&online_b),
        ],
    });
    if let Some(rotation) = &rotation {
        write_new(
            &options.output_dir.join("TEST-ONLY-trust-root-v2.json"),
            &rotation.root_v2_envelope,
        )?;
        write_new(
            &options.output_dir.join("TEST-ONLY-update-manifest-v2.json"),
            &rotation.manifest_v2_envelope,
        )?;
        public_keys["root_v2"] = serde_json::json!({
            "root_version": rotation.root_version,
            "threshold": rotation.threshold,
            "online_threshold": rotation.online_threshold,
            "revoked_key_ids": rotation.revoked_key_ids,
            "pinned_root_fingerprints": [root_b.fingerprint, root_c.fingerprint],
        });
    }
    let public_keys_bytes = serde_json::to_vec_pretty(&public_keys)
        .map_err(|error| format!("cannot serialize public keys: {error}"))?;
    write_new(
        &options.output_dir.join("TEST-ONLY-public-keys.json"),
        &public_keys_bytes,
    )?;

    println!("TEST-ONLY feed written to {}", options.output_dir.display());
    println!(
        "v1: root_version={} manifest_version={} key_id={} payload_sha256={} replay_version={}",
        verified_root_v1.metadata.root_version,
        verified_v1.manifest.version,
        verified_v1.verified_key_id,
        verified_v1.payload_sha256,
        replay_v1.version
    );
    println!(
        "v1 pinned root fingerprints: {} , {}",
        public_keys["root_v1"]["pinned_root_fingerprints"][0],
        public_keys["root_v1"]["pinned_root_fingerprints"][1]
    );
    if let Some(rotation) = &rotation {
        println!(
            "v2: root_version={} manifest_version={} key_id={} payload_sha256={}",
            rotation.root_version,
            rotation.manifest_version,
            rotation.verified_key_id,
            rotation.payload_sha256
        );
        println!(
            "rotation verified: old online key rejected with {}, revoked_key_ids={:?}",
            rotation.revoked_error, rotation.revoked_key_ids
        );
    }
    Ok(())
}

struct Rotation {
    root_version: u64,
    threshold: u32,
    online_threshold: u32,
    revoked_key_ids: Vec<String>,
    manifest_version: String,
    verified_key_id: String,
    payload_sha256: String,
    revoked_error: String,
    root_v2_envelope: Vec<u8>,
    manifest_v2_envelope: Vec<u8>,
}

#[allow(clippy::too_many_arguments)]
fn build_rotation(
    root_a: &TestKey,
    root_b: &TestKey,
    root_c: &TestKey,
    online_b: &TestKey,
    verified_root_v1: &updater::trust::VerifiedRoot,
    manifest_v1_envelope: &[u8],
    options: &Options,
    channel: Channel,
    base_url: &str,
    now: i64,
) -> Result<Rotation, String> {
    let root_v2 = build_root_v2(root_a, root_b, root_c, online_b, now)?;
    // Envelope carries signatures from old root keys (a, b) and new root keys
    // (b, c); the verifier counts distinct valid root signatures on each side.
    let root_v2_envelope =
        sign_root_metadata(&root_v2, &[&root_a.pkcs8, &root_b.pkcs8, &root_c.pkcs8])
            .map_err(stringify)?;
    let verified_root_v2 =
        verify_root_transition(verified_root_v1, &root_v2_envelope, now).map_err(stringify)?;

    let next_version = match &options.next_version {
        Some(version) => version.clone(),
        None => next_patch(&options.version)?,
    };
    let manifest_v2 = build_manifest(options, &channel, base_url, &next_version, online_b, now)?;
    let manifest_v2_envelope = sign_manifest(&manifest_v2, online_b)?;
    let verified_v2 = verify_manifest_with_root(&manifest_v2_envelope, &verified_root_v2, now)
        .map_err(stringify)?;
    if verified_v2.manifest != manifest_v2 {
        return Err("verified manifest v2 differs from the generated manifest".to_string());
    }
    verify_outcome(&manifest_v2, options, channel, now)?;

    // The old online key is revoked in root-v2: both the old manifest and a
    // newly signed manifest under that key must be rejected.
    let rejected_old_manifest =
        verify_manifest_with_root(manifest_v1_envelope, &verified_root_v2, now);
    if !matches!(rejected_old_manifest, Err(UpdateError::KeyRevoked { .. })) {
        return Err(format!(
            "root-v2 did not reject the old online key with KeyRevoked: {:?}",
            rejected_old_manifest.err().map(|error| error.to_string())
        ));
    }
    let revoked_error = rejected_old_manifest
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();

    // A rotated root must increment root_version; verify the rejection path
    // too without writing it.
    let mut stale_metadata = root_v2.clone();
    stale_metadata.root_version = 1;
    let stale_envelope = sign_root_metadata(
        &stale_metadata,
        &[&root_a.pkcs8, &root_b.pkcs8, &root_c.pkcs8],
    )
    .map_err(stringify)?;
    if verify_root_transition(verified_root_v1, &stale_envelope, now).is_ok() {
        return Err("a root transition without a version increment was accepted".to_string());
    }

    let replay_v2 = observe_manifest_for_replay(None, &verified_v2).map_err(stringify)?;
    if replay_v2.version != next_version {
        return Err("rotated replay state version mismatch".to_string());
    }
    Ok(Rotation {
        root_version: verified_root_v2.metadata.root_version,
        threshold: verified_root_v2.metadata.threshold,
        online_threshold: verified_root_v2.metadata.online_threshold,
        revoked_key_ids: verified_root_v2.metadata.revoked_key_ids.clone(),
        manifest_version: verified_v2.manifest.version.clone(),
        verified_key_id: verified_v2.verified_key_id.clone(),
        payload_sha256: verified_v2.payload_sha256,
        revoked_error,
        root_v2_envelope,
        manifest_v2_envelope,
    })
}

fn verify_outcome(
    manifest: &UpdateManifest,
    options: &Options,
    channel: Channel,
    now: i64,
) -> Result<(), String> {
    let first = options
        .artifacts
        .first()
        .ok_or_else(|| "no artifacts were supplied".to_string())?;
    let outcome = check_for_update_at(manifest, "0.0.1", channel, first.platform, first.arch, now)
        .map_err(stringify)?;
    match outcome {
        CheckOutcome::UpdateAvailable { artifact, .. } => {
            if artifact != manifest.artifacts[0]
                && manifest.artifact_for(first.platform, first.arch) != Some(&artifact)
            {
                return Err("check_for_update_at returned an unexpected artifact".to_string());
            }
        }
        CheckOutcome::UpToDate { version } => {
            return Err(format!(
                "test manifest {version} was not offered as an update to 0.0.1"
            ));
        }
    }
    Ok(())
}

fn build_root_v1(
    root_a: &TestKey,
    root_b: &TestKey,
    online_a: &TestKey,
    now: i64,
) -> Result<TrustRootMetadata, String> {
    let not_before = format_utc_timestamp(now - 60).ok_or("now is out of range")?;
    let root_not_after =
        format_utc_timestamp(now + ROOT_LIFETIME_SECS).ok_or("root expiry is out of range")?;
    let online_not_after = format_utc_timestamp(now + ONLINE_KEY_LIFETIME_SECS)
        .ok_or("online expiry is out of range")?;
    let issued_at = format_utc_timestamp(now).ok_or("issued_at is out of range")?;
    let expires_at =
        format_utc_timestamp(now + ROOT_LIFETIME_SECS).ok_or("root expiry is out of range")?;
    Ok(TrustRootMetadata {
        schema: updater::trust::TRUST_POLICY_SCHEMA,
        root_version: 1,
        issued_at,
        expires_at,
        threshold: 2,
        online_threshold: 1,
        keys: vec![
            TrustedKey {
                key_id: root_a.key_id.clone(),
                public_key: root_a.public_key.clone(),
                role: KeyRole::Root,
                not_before: not_before.clone(),
                not_after: root_not_after.clone(),
            },
            TrustedKey {
                key_id: root_b.key_id.clone(),
                public_key: root_b.public_key.clone(),
                role: KeyRole::Root,
                not_before: not_before.clone(),
                not_after: root_not_after,
            },
            TrustedKey {
                key_id: online_a.key_id.clone(),
                public_key: online_a.public_key.clone(),
                role: KeyRole::Online,
                not_before,
                not_after: online_not_after,
            },
        ],
        revoked_key_ids: Vec::new(),
        revoked_fingerprints: Vec::new(),
        notes: TEST_ONLY_NOTE.to_string(),
    })
}

fn build_root_v2(
    root_a: &TestKey,
    root_b: &TestKey,
    root_c: &TestKey,
    online_b: &TestKey,
    now: i64,
) -> Result<TrustRootMetadata, String> {
    let not_before = format_utc_timestamp(now - 60).ok_or("now is out of range")?;
    let root_not_after =
        format_utc_timestamp(now + ROOT_LIFETIME_SECS).ok_or("root expiry is out of range")?;
    let online_not_after = format_utc_timestamp(now + ONLINE_KEY_LIFETIME_SECS)
        .ok_or("online expiry is out of range")?;
    let issued_at = format_utc_timestamp(now).ok_or("issued_at is out of range")?;
    let expires_at =
        format_utc_timestamp(now + ROOT_LIFETIME_SECS).ok_or("root expiry is out of range")?;
    Ok(TrustRootMetadata {
        schema: updater::trust::TRUST_POLICY_SCHEMA,
        root_version: 2,
        issued_at,
        expires_at,
        threshold: 2,
        online_threshold: 1,
        keys: vec![
            TrustedKey {
                key_id: root_b.key_id.clone(),
                public_key: root_b.public_key.clone(),
                role: KeyRole::Root,
                not_before: not_before.clone(),
                not_after: root_not_after.clone(),
            },
            TrustedKey {
                key_id: root_c.key_id.clone(),
                public_key: root_c.public_key.clone(),
                role: KeyRole::Root,
                not_before: not_before.clone(),
                not_after: root_not_after,
            },
            TrustedKey {
                key_id: online_b.key_id.clone(),
                public_key: online_b.public_key.clone(),
                role: KeyRole::Online,
                not_before,
                not_after: online_not_after,
            },
        ],
        revoked_key_ids: vec![root_a.key_id.clone(), "test-online-a".to_string()],
        revoked_fingerprints: vec![root_a.fingerprint.clone()],
        notes: format!("{TEST_ONLY_NOTE}; rotated root v2"),
    })
}

fn build_manifest(
    options: &Options,
    channel: &Channel,
    base_url: &str,
    version: &str,
    online: &TestKey,
    now: i64,
) -> Result<UpdateManifest, String> {
    let mut seen = Vec::new();
    let mut artifacts = Vec::with_capacity(options.artifacts.len());
    for spec in &options.artifacts {
        if seen.contains(&(spec.platform, spec.arch)) {
            return Err(format!(
                "duplicate artifact for {}/{}",
                spec.platform.as_str(),
                spec.arch.as_str()
            ));
        }
        seen.push((spec.platform, spec.arch));
        let file_name = spec
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("{} has no UTF-8 file name", spec.path.display()))?;
        if !is_safe_file_name(file_name) {
            return Err(format!(
                "{} has a file name the updater would sanitize",
                spec.path.display()
            ));
        }
        let size = fs::metadata(&spec.path)
            .map_err(|error| format!("cannot stat {}: {error}", spec.path.display()))?
            .len();
        if size == 0 || size > MAX_ARTIFACT_BYTES {
            return Err(format!(
                "{} is {size} bytes, outside the allowed artifact size range",
                spec.path.display()
            ));
        }
        let sha256 = sha256_file_hex(&spec.path).map_err(stringify)?;
        let artifact = Artifact {
            platform: spec.platform,
            arch: spec.arch,
            url: format!("{base_url}/{file_name}"),
            sha256,
            size,
            archive: String::new(),
        };
        // Ensure the local artifact really matches what we are about to sign.
        verify_file_against_artifact(&spec.path, &artifact).map_err(stringify)?;
        artifacts.push(artifact);
    }
    let manifest = UpdateManifest {
        schema: SCHEMA_VERSION,
        version: version.to_string(),
        channel: *channel,
        published_at: format_utc_timestamp(now).ok_or("published_at is out of range")?,
        expires_at: format_utc_timestamp(now + MANIFEST_LIFETIME_SECS)
            .ok_or("manifest expiry is out of range")?,
        key_id: online.key_id.clone(),
        next_trust_anchor: String::new(),
        notes: TEST_ONLY_NOTE.to_string(),
        notes_url: String::new(),
        min_supported_version: String::new(),
        mandatory: false,
        artifacts,
    };
    validate_manifest(&manifest).map_err(stringify)?;
    Ok(manifest)
}

fn sign_manifest(manifest: &UpdateManifest, online: &TestKey) -> Result<Vec<u8>, String> {
    let payload = serde_json::to_vec_pretty(manifest)
        .map_err(|error| format!("cannot serialize manifest: {error}"))?;
    sign_envelope(&payload, &online.pkcs8).map_err(stringify)
}

fn next_patch(version: &str) -> Result<String, String> {
    let mut parsed =
        Version::parse(version).map_err(|error| format!("invalid --version {version}: {error}"))?;
    parsed.patch += 1;
    parsed.pre = semver::Prerelease::EMPTY;
    parsed.build = semver::BuildMetadata::EMPTY;
    Ok(parsed.to_string())
}

fn test_key(label: &str, seed: &[u8]) -> Result<TestKey, String> {
    let context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut context = context;
    context.update(b"subtitle-edit-rust test-only feed key:");
    context.update(label.as_bytes());
    context.update(b":");
    context.update(seed);
    let digest = context.finish();
    let seed_bytes: [u8; 32] = digest.as_ref()[..32]
        .try_into()
        .map_err(|_| format!("derived test seed for {label} had the wrong length"))?;
    let seed_pair = Ed25519KeyPair::from_seed_unchecked(&seed_bytes)
        .map_err(|_| format!("derived test seed for {label} was rejected by ring"))?;
    let public_bytes = seed_pair.public_key().as_ref();
    // PKCS#8 v2 OneAsymmetricKey as produced by ring::generate_pkcs8:
    // version 1, Ed25519 OID, nested OCTET STRING seed, [1] public key.
    let mut pkcs8 = vec![
        0x30, 0x51, 0x02, 0x01, 0x01, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    pkcs8.extend_from_slice(&seed_bytes);
    pkcs8.extend_from_slice(&[0x81, 0x21, 0x00]);
    pkcs8.extend_from_slice(public_bytes);
    let pair = Ed25519KeyPair::from_pkcs8(&pkcs8)
        .map_err(|_| format!("derived test key {label} was rejected by ring"))?;
    let public_key = BASE64.encode(pair.public_key().as_ref());
    let fingerprint = trust_anchor_fingerprint(&public_key).map_err(stringify)?;
    Ok(TestKey {
        key_id: label.to_string(),
        pkcs8,
        public_key,
        fingerprint,
    })
}

fn decode_seed(seed_hex: &str) -> Result<Vec<u8>, String> {
    let bytes = hex::decode(seed_hex.trim())
        .map_err(|_| "--seed-hex must be 64 hexadecimal characters".to_string())?;
    if bytes.len() != 32 {
        return Err("--seed-hex must decode to exactly 32 bytes".to_string());
    }
    Ok(bytes)
}

fn public_entry(key: &TestKey) -> serde_json::Value {
    serde_json::json!({
        "key_id": key.key_id,
        "public_key": key.public_key,
        "fingerprint": key.fingerprint,
        "test_only": true,
    })
}

fn create_empty_output_dir(path: &Path) -> Result<(), String> {
    if path.exists() {
        let mut entries = fs::read_dir(path)
            .map_err(|error| format!("cannot list {}: {error}", path.display()))?;
        if entries.next().is_some() {
            return Err(format!(
                "output directory {} is not empty; refusing to mix TEST-ONLY files with existing files",
                path.display()
            ));
        }
    } else {
        fs::create_dir_all(path)
            .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
    use std::io::Write as _;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn parse_args(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        test_only: false,
        rotation: false,
        version: String::new(),
        next_version: None,
        channel: Channel::Stable,
        base_url: TEST_ONLY_BASE_URL.to_string(),
        output_dir: PathBuf::new(),
        seed_hex: TEST_ONLY_DEFAULT_SEED_HEX.to_string(),
        now: None,
        artifacts: Vec::new(),
    };
    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--test-only" => options.test_only = true,
            "--rotation" => options.rotation = true,
            "--version" => options.version = next_value(&mut iter, "--version")?,
            "--next-version" => {
                options.next_version = Some(next_value(&mut iter, "--next-version")?)
            }
            "--channel" => {
                let value = next_value(&mut iter, "--channel")?;
                options.channel =
                    Channel::parse(&value).ok_or_else(|| format!("unknown channel '{value}'"))?;
            }
            "--base-url" => options.base_url = next_value(&mut iter, "--base-url")?,
            "--output-dir" => {
                options.output_dir = PathBuf::from(next_value(&mut iter, "--output-dir")?)
            }
            "--seed-hex" => options.seed_hex = next_value(&mut iter, "--seed-hex")?,
            "--now" => {
                let value = next_value(&mut iter, "--now")?;
                options.now = Some(
                    parse_utc_timestamp(&value)
                        .ok_or_else(|| format!("--now '{value}' is not YYYY-MM-DDTHH:MM:SSZ"))?,
                );
            }
            "--artifact" => options
                .artifacts
                .push(parse_artifact(&next_value(&mut iter, "--artifact")?)?),
            other => return Err(format!("unknown argument '{other}'\n\n{USAGE}")),
        }
    }
    if options.version.is_empty() {
        return Err(format!("--version is required\n\n{USAGE}"));
    }
    Version::parse(&options.version)
        .map_err(|error| format!("invalid --version {}: {error}", options.version))?;
    if let Some(next) = &options.next_version {
        Version::parse(next).map_err(|error| format!("invalid --next-version {next}: {error}"))?;
    }
    if options.output_dir.as_os_str().is_empty() {
        return Err(format!("--output-dir is required\n\n{USAGE}"));
    }
    if options.base_url.trim().is_empty() {
        return Err("--base-url must not be empty".to_string());
    }
    Ok(Some(options))
}

fn parse_artifact(value: &str) -> Result<ArtifactSpec, String> {
    let (target, path) = value
        .split_once('=')
        .ok_or_else(|| "--artifact must be <platform/arch>=<path>".to_string())?;
    let (platform, arch) = target
        .split_once('/')
        .ok_or_else(|| "--artifact target must be <platform>/<arch>".to_string())?;
    let platform =
        Platform::parse(platform).ok_or_else(|| format!("unknown platform '{platform}'"))?;
    let arch = Arch::parse(arch).ok_or_else(|| format!("unknown architecture '{arch}'"))?;
    if path.is_empty() {
        return Err("--artifact path must not be empty".to_string());
    }
    Ok(ArtifactSpec {
        platform,
        arch,
        path: PathBuf::from(path),
    })
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn stringify(error: UpdateError) -> String {
    error.to_string()
}
