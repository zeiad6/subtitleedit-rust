//! Offline trust-root signing and verification tool (owner-operated, no network).
//!
//! Production root private keys are owner-held secret material supplied only
//! through `--signing-key-file` (base64 PKCS#8 DER, mode 600 on Unix). The tool
//! never prints or copies private keys, signs the exact `TrustRootMetadata`
//! policy with every supplied key, then verifies the resulting multi-signature
//! envelope either by bootstrapping from owner-pinned root keys (initial root)
//! or by verifying a cross-signed transition from the previous root.
//!
//! It is also usable for test roots with test keys; it contains no embedded
//! keys and no production defaults.
//!
//! Usage (sign a root):
//!   trust_root_tool --policy trust-root-policy.json \
//!     --signing-key-file ~/keys/root-a.b64 --signing-key-file ~/keys/root-b.b64 \
//!     --root-pin <base64-public-key-or-fingerprint> \
//!     --output trust-root-v1.json
//!
//! Usage (authenticate a rotation against the previous root):
//!   trust_root_tool --policy trust-root-v2.json \
//!     --signing-key-file ~/keys/root-a.b64 --signing-key-file ~/keys/root-b.b64 \
//!     --signing-key-file ~/keys/root-c.b64 \
//!     --previous-root trust-root-v1.json \
//!     --previous-root-pin <base64-public-key-or-fingerprint> \
//!     --output trust-root-v2.json
//!
//! Usage (verify an existing envelope offline):
//!   trust_root_tool --verify-envelope trust-root-v1.json \
//!     --root-pin <base64-public-key-or-fingerprint>

use std::fs::{self, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use updater::trust::{
    MAX_TRUST_POLICY_BYTES, TRUST_POLICY_SCHEMA, TrustRootMetadata, VerifiedRoot,
    bootstrap_trust_root, sign_root_metadata, verify_root_transition,
};
use updater::{UpdateError, trust_anchor_fingerprint};

const MAX_KEY_FILE_BYTES: u64 = 4096;
const MAX_ENVELOPE_BYTES: u64 = 128 * 1024;

const USAGE: &str = "\
trust_root_tool - sign or verify trust-root metadata offline (no network)

USAGE:
  trust_root_tool --policy <json> --signing-key-file <path>... \
    ( --root-pin <key-or-fingerprint>... | \
      --previous-root <envelope> --previous-root-pin <key-or-fingerprint>... ) \
    --output <path> [--force] [--now <UTC>]
  trust_root_tool --verify-envelope <envelope> \
    ( --root-pin <key-or-fingerprint>... | \
      --previous-root <envelope> --previous-root-pin <key-or-fingerprint>... ) \
    [--now <UTC>]

OPTIONS:
  --policy <json>            TrustRootMetadata policy JSON to sign
  --signing-key-file <path>  Owner-held base64 PKCS#8 Ed25519 private key
                             (repeatable; mode 600 on Unix; never printed)
  --root-pin <value>         Owner-pinned root public key (base64) or its
                             lowercase SHA-256 fingerprint (repeatable)
  --previous-root <path>     Previous root envelope for a rotation transition
  --previous-root-pin <value> Owner-pinned key/fingerprint for the previous root
  --verify-envelope <path>   Only verify an existing envelope; no signing
  --output <path>            Write the signed envelope (refuses existing unless --force)
  --force                    Replace an existing --output file
  --now <UTC time>           Deterministic clock for verification (YYYY-MM-DDTHH:MM:SSZ)
  -h, --help                 Print this help";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("trust_root_tool: {message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, Default)]
struct Options {
    policy: Option<PathBuf>,
    signing_key_files: Vec<PathBuf>,
    root_pins: Vec<String>,
    previous_root: Option<PathBuf>,
    previous_root_pins: Vec<String>,
    verify_envelope: Option<PathBuf>,
    output: Option<PathBuf>,
    force: bool,
    now: Option<i64>,
}

fn run(args: Vec<String>) -> Result<(), String> {
    let Some(options) = parse_args(args)? else {
        println!("{USAGE}");
        return Ok(());
    };
    let now = options.now.unwrap_or_else(updater::now_unix_seconds);
    let pins: Vec<String> = options
        .root_pins
        .iter()
        .map(|value| resolve_pin(value))
        .collect::<Result<_, _>>()?;
    let previous_pins: Vec<String> = options
        .previous_root_pins
        .iter()
        .map(|value| resolve_pin(value))
        .collect::<Result<_, _>>()?;

    if let Some(envelope_path) = &options.verify_envelope {
        if options.policy.is_some() || options.output.is_some() {
            return Err(
                "--verify-envelope cannot be combined with --policy or --output".to_string(),
            );
        }
        let envelope = read_bounded(envelope_path, MAX_ENVELOPE_BYTES, "trust root envelope")?;
        let verified = verify_envelope(&envelope, &options, &pins, &previous_pins, now)?;
        print_verified(&verified, None);
        return Ok(());
    }

    let policy_path = options
        .policy
        .as_ref()
        .ok_or_else(|| format!("--policy or --verify-envelope is required\n\n{USAGE}"))?;
    let output = options
        .output
        .as_ref()
        .ok_or_else(|| format!("--output is required when signing\n\n{USAGE}"))?;
    if options.signing_key_files.is_empty() {
        return Err("at least one --signing-key-file is required when signing".to_string());
    }
    if options.signing_key_files.len() > 32 {
        return Err("too many signing key files".to_string());
    }

    let policy_bytes = read_bounded(policy_path, MAX_TRUST_POLICY_BYTES as u64, "trust policy")?;
    let policy_json = policy_bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&policy_bytes);
    let metadata: TrustRootMetadata = serde_json::from_slice(policy_json).map_err(|error| {
        format!(
            "cannot parse trust policy {}: {error}",
            policy_path.display()
        )
    })?;
    if metadata.schema != TRUST_POLICY_SCHEMA {
        return Err(format!(
            "policy schema {} is not supported (expected {TRUST_POLICY_SCHEMA})",
            metadata.schema
        ));
    }
    let mut keys = Vec::with_capacity(options.signing_key_files.len());
    for path in &options.signing_key_files {
        keys.push(read_private_key(path)?);
    }
    let key_refs: Vec<&[u8]> = keys.iter().map(Vec::as_slice).collect();
    let envelope = sign_root_metadata(&metadata, &key_refs).map_err(stringify)?;
    let verified = verify_envelope(&envelope, &options, &pins, &previous_pins, now)?;
    write_output(output, &envelope, options.force)?;
    print_verified(&verified, Some(output));
    Ok(())
}

fn verify_envelope(
    envelope: &[u8],
    options: &Options,
    pins: &[String],
    previous_pins: &[String],
    now: i64,
) -> Result<VerifiedRoot, String> {
    if let Some(previous_path) = &options.previous_root {
        if previous_pins.is_empty() {
            return Err("--previous-root requires at least one --previous-root-pin".to_string());
        }
        let previous_bytes = read_bounded(
            previous_path,
            MAX_ENVELOPE_BYTES,
            "previous trust root envelope",
        )?;
        let current =
            bootstrap_trust_root(&previous_bytes, previous_pins, now).map_err(stringify)?;
        verify_root_transition(&current, envelope, now).map_err(stringify)
    } else {
        if pins.is_empty() {
            return Err(
                "verification requires --root-pin (initial root) or --previous-root with \
                 --previous-root-pin (rotation)"
                    .to_string(),
            );
        }
        bootstrap_trust_root(envelope, pins, now).map_err(stringify)
    }
}

fn print_verified(verified: &VerifiedRoot, output: Option<&Path>) {
    println!(
        "verified trust root: root_version={}",
        verified.metadata.root_version
    );
    println!("payload_sha256={}", verified.payload_sha256);
    println!("signing_key_ids={}", verified.signing_key_ids.join(","));
    println!("threshold={}", verified.metadata.threshold);
    println!("online_threshold={}", verified.metadata.online_threshold);
    println!("issued_at={}", verified.metadata.issued_at);
    println!("expires_at={}", verified.metadata.expires_at);
    if !verified.metadata.revoked_key_ids.is_empty() {
        println!(
            "revoked_key_ids={}",
            verified.metadata.revoked_key_ids.join(",")
        );
    }
    println!(
        "online_key_ids={}",
        verified
            .metadata
            .keys
            .iter()
            .filter(|key| key.role == updater::trust::KeyRole::Online)
            .map(|key| key.key_id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    );
    if let Some(path) = output {
        println!("written={}", path.display());
    }
}

fn resolve_pin(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("empty root pin".to_string());
    }
    if trimmed.len() == 64
        && trimmed
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Ok(trimmed.to_string());
    }
    trust_anchor_fingerprint(trimmed).map_err(|_| {
        format!(
            "root pin '{}' is neither a 64-character lowercase hex fingerprint nor a base64 Ed25519 public key",
            trimmed.chars().take(16).collect::<String>()
        )
    })
}

fn read_private_key(path: &Path) -> Result<Vec<u8>, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("cannot stat {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "signing key {} is not a regular file",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "signing key {} must not be group- or world-accessible; chmod 600 it",
                path.display()
            ));
        }
    }
    let text = String::from_utf8(read_bounded(path, MAX_KEY_FILE_BYTES, "signing key")?)
        .map_err(|_| format!("signing key {} is not UTF-8", path.display()))?;
    let decoded = BASE64
        .decode(text.trim().trim_start_matches('\u{feff}'))
        .map_err(|_| format!("signing key {} is not valid base64", path.display()))?;
    if decoded.is_empty() {
        return Err(format!("signing key {} is empty", path.display()));
    }
    Ok(decoded)
}

fn write_output(path: &Path, bytes: &[u8], force: bool) -> Result<(), String> {
    if path.exists() && !force {
        return Err(format!(
            "{} already exists; pass --force to replace it deliberately",
            path.display()
        ));
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("output path {} has no UTF-8 file name", path.display()))?;
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temporary = parent.join(format!(".{file_name}.tmp-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("cannot create {}: {error}", temporary.display()))?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {error}", temporary.display()));
    }
    drop(file);
    #[cfg(windows)]
    if force && path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("cannot replace {}: {error}", path.display()))?;
    }
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("cannot finalize {}: {error}", path.display())
    })
}

fn parse_args(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--policy" => options.policy = Some(PathBuf::from(next_value(&mut iter, "--policy")?)),
            "--signing-key-file" => options
                .signing_key_files
                .push(PathBuf::from(next_value(&mut iter, "--signing-key-file")?)),
            "--root-pin" => options.root_pins.push(next_value(&mut iter, "--root-pin")?),
            "--previous-root" => {
                options.previous_root =
                    Some(PathBuf::from(next_value(&mut iter, "--previous-root")?))
            }
            "--previous-root-pin" => options
                .previous_root_pins
                .push(next_value(&mut iter, "--previous-root-pin")?),
            "--verify-envelope" => {
                options.verify_envelope =
                    Some(PathBuf::from(next_value(&mut iter, "--verify-envelope")?))
            }
            "--output" => options.output = Some(PathBuf::from(next_value(&mut iter, "--output")?)),
            "--force" => options.force = true,
            "--now" => {
                let value = next_value(&mut iter, "--now")?;
                options.now = Some(
                    updater::parse_utc_timestamp(&value)
                        .ok_or_else(|| format!("--now '{value}' is not YYYY-MM-DDTHH:MM:SSZ"))?,
                );
            }
            other => return Err(format!("unknown argument '{other}'\n\n{USAGE}")),
        }
    }
    if options.policy.is_some() == options.verify_envelope.is_some() {
        return Err("pass exactly one of --policy or --verify-envelope".to_string());
    }
    Ok(Some(options))
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} needs a value"))
}

#[allow(clippy::disallowed_methods)] // Bounded local file read of owner-provided policy or key material.
fn read_bounded(path: &Path, limit: u64, label: &str) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path)
        .map_err(|error| format!("cannot open {label} {}: {error}", path.display()))?;
    let declared = file
        .metadata()
        .map_err(|error| format!("cannot stat {label} {}: {error}", path.display()))?
        .len();
    if declared > limit {
        return Err(format!(
            "{label} {} is {declared} bytes, above the {limit}-byte limit",
            path.display()
        ));
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {label} {}: {error}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "{label} {} grew beyond the {limit}-byte limit while reading",
            path.display()
        ));
    }
    Ok(bytes)
}

fn stringify(error: UpdateError) -> String {
    error.to_string()
}
