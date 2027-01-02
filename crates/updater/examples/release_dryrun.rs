//! Release-pipeline dry run and project-key signing for the update manifest.
//!
//! Given the raw desktop executables the release workflow just built, this
//! example builds a manifest in memory, signs it, verifies the envelope,
//! checks each artifact against its digest, and proves that tampered bytes and
//! a wrong trust anchor are rejected. The updater replaces the current binary
//! with the downloaded bytes verbatim, so archives are refused as manifest
//! artifacts. By default it signs with a fresh ephemeral Ed25519 key and
//! writes nothing; release signing passes `--signing-key-file` (an owner-held
//! PKCS#8 key) and the pinned `--trust-anchor`, and writes the verified
//! envelope to `--output`. Signing never publishes anything.
//!
//! Usage:
//!   cargo run -p updater --example release_dryrun -- \
//!     --version 0.1.0 \
//!     --artifact linux/x86_64=dist/subtitle-edit-desktop-linux-x64 \
//!     --artifact windows/x86_64=dist/subtitle-edit-desktop-windows-x64.exe

use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use updater::{
    Arch, Artifact, Channel, CheckOutcome, DEFAULT_MANIFEST_LIFETIME_SECS, MAX_ARTIFACT_BYTES,
    Platform, SCHEMA_VERSION, UpdateError, UpdateManifest, check_for_update, format_utc_timestamp,
    generate_key_pair, is_safe_file_name, now_unix_seconds, parse_utc_timestamp,
    public_key_from_pkcs8, sha256_hex, sign_envelope, trust_anchor_fingerprint, validate_manifest,
    verify_artifact_bytes, verify_manifest,
};

/// A PKCS#8 Ed25519 private key is 48 bytes; allow headroom but cap the read.
const MAX_SIGNING_KEY_FILE_BYTES: u64 = 4096;
/// A base64 Ed25519 public key is 44 characters plus whitespace.
const MAX_TRUST_ANCHOR_BYTES: u64 = 1024;

const DEFAULT_BASE_URL: &str = "https://github.com/zeiad6/subtitleedit-rust/releases/download";

const USAGE: &str = "\
release_dryrun - sign, verify and self-test an update manifest without publishing

USAGE:
  release_dryrun --version <semver> --artifact <platform/arch>=<path> [OPTIONS]

REQUIRED:
  --version <semver>            Release version recorded in the manifest
  --artifact <platform/arch>=<path>
                                Raw desktop executable to list; repeat per
                                target. Archives (tar.gz, zip, ...) are
                                refused because the client installs bytes
                                verbatim and never extracts.
                                platform: linux | windows | macos
                                arch: x86_64 | amd64 | aarch64 | arm64

PROJECT-KEY SIGNING (release pipeline; no publish):
  --signing-key-file <path>     Owner-held PKCS#8 Ed25519 private key (mode 600).
                                Without it the dry run uses an ephemeral key.
  --trust-anchor <base64>       Pinned Ed25519 public key; required with
                                --signing-key-file; must match the private key.
  --trust-anchor-file <path>    Read the pinned public key from a file.
  --output <path>               Write the signed JSON envelope (required with
                                --signing-key-file; never written for an
                                ephemeral dry run).

OPTIONS:
  --channel <stable|beta|nightly>  Manifest channel (default: stable)
  --base-url <https-url>          Download base URL; defaults to the GitHub
                                  release for --version
  --published-at <UTC time>       Strict UTC timestamp (YYYY-MM-DDTHH:MM:SSZ);
                                  defaults to now
  --expires-at <UTC time>         Strict UTC expiry after published-at;
                                  defaults to published-at + 90 days
  --key-id <label>                Optional signing-key label (1..=64 of
                                  [A-Za-z0-9._-])
  --next-trust-anchor <base64>    Optional future Ed25519 public key announced
                                  for key rotation
  --notes <text>                  Release notes
  --notes-url <https-url>         Full release notes URL
  --min-supported-version <semver>
  --mandatory                     Mark the release as mandatory
  --current <semver>              Client version to compare against
                                  (default: 0.0.0)
  -h, --help                      Print this help";

#[derive(Clone, Debug)]
struct ArtifactSpec {
    platform: Platform,
    arch: Arch,
    path: PathBuf,
}

#[derive(Debug)]
struct Options {
    version: String,
    channel: Channel,
    base_url: Option<String>,
    published_at: String,
    expires_at: Option<String>,
    key_id: String,
    next_trust_anchor: String,
    notes: String,
    notes_url: String,
    min_supported_version: String,
    mandatory: bool,
    current: String,
    artifacts: Vec<ArtifactSpec>,
    signing_key_file: Option<PathBuf>,
    trust_anchor: Option<String>,
    trust_anchor_file: Option<PathBuf>,
    output: Option<PathBuf>,
}

struct BuiltArtifact {
    platform: Platform,
    arch: Arch,
    artifact: Artifact,
    bytes: Vec<u8>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("release_dryrun: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let Some(options) = parse_args(args)? else {
        println!("{USAGE}");
        return Ok(());
    };
    validate_manifest_inputs(&options)?;
    let published_at = resolve_published_at(&options.published_at)?;
    let expires_at = resolve_expires_at(&published_at, options.expires_at.as_deref())?;

    let base_url = options
        .base_url
        .clone()
        .unwrap_or_else(|| format!("{DEFAULT_BASE_URL}/v{}", options.version));
    let built = build_artifacts(&options.artifacts, &base_url)?;
    let manifest = UpdateManifest {
        schema: SCHEMA_VERSION,
        version: options.version.clone(),
        channel: options.channel,
        published_at,
        expires_at,
        key_id: options.key_id.clone(),
        next_trust_anchor: options.next_trust_anchor.clone(),
        notes: options.notes.clone(),
        notes_url: options.notes_url.clone(),
        min_supported_version: options.min_supported_version.clone(),
        mandatory: options.mandatory,
        artifacts: built.iter().map(|entry| entry.artifact.clone()).collect(),
    };
    validate_manifest(&manifest).map_err(stringify)?;

    let payload = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| format!("cannot serialize manifest: {error}"))?;
    let material = resolve_signing_material(&options)?;
    let envelope = sign_envelope(&payload, &material.pkcs8).map_err(stringify)?;

    println!(
        "release_dryrun: version {} channel {}",
        options.version, manifest.channel
    );
    if material.ephemeral {
        println!(
            "trust anchor (ephemeral) fingerprint: {}",
            material.fingerprint
        );
    } else {
        println!(
            "trust anchor (project) fingerprint: {}",
            material.fingerprint
        );
    }
    println!(
        "signed envelope: {} bytes, payload sha256 {}",
        envelope.len(),
        sha256_hex(&payload)
    );

    verify_signature(
        &payload,
        &envelope,
        &material.public_key,
        &material.fingerprint,
        &manifest,
    )?;
    reject_wrong_anchor(&envelope, &material.public_key)?;
    verify_artifacts(&manifest, &built, &options.current, options.channel)?;

    if let Some(output) = &options.output {
        write_envelope(output, &envelope)?;
        println!("✓ signed envelope written to {}", output.display());
        println!("release_dryrun: PASS (project key; manifest written; nothing was published)");
    } else {
        println!("release_dryrun: PASS (ephemeral key discarded; nothing was published)");
    }
    Ok(())
}

struct SigningMaterial {
    pkcs8: Vec<u8>,
    public_key: String,
    fingerprint: String,
    ephemeral: bool,
}

fn resolve_signing_material(options: &Options) -> Result<SigningMaterial, String> {
    let Some(key_path) = &options.signing_key_file else {
        if options.trust_anchor.is_some() || options.trust_anchor_file.is_some() {
            return Err(
                "--trust-anchor/--trust-anchor-file requires --signing-key-file".to_string(),
            );
        }
        if options.output.is_some() {
            return Err(
                "--output requires --signing-key-file; ephemeral dry runs write no manifest"
                    .to_string(),
            );
        }
        let (pkcs8, public_key) = generate_key_pair().map_err(stringify)?;
        let fingerprint = trust_anchor_fingerprint(&public_key).map_err(stringify)?;
        return Ok(SigningMaterial {
            pkcs8,
            public_key,
            fingerprint,
            ephemeral: true,
        });
    };

    if options.trust_anchor.is_some() && options.trust_anchor_file.is_some() {
        return Err(
            "pass only one of --trust-anchor and --trust-anchor-file; the pinned public key is checked against the signing key"
                .to_string(),
        );
    }
    let anchor = match (&options.trust_anchor, &options.trust_anchor_file) {
        (Some(value), None) => value.trim().to_string(),
        (None, Some(path)) => read_trust_anchor_file(path)?,
        (None, None) => {
            return Err(
                "--signing-key-file requires --trust-anchor or --trust-anchor-file to verify the key against the pinned trust policy"
                    .to_string(),
            );
        }
        (Some(_), Some(_)) => unreachable!("mutually exclusive flags checked above"),
    };
    if options.output.is_none() {
        return Err("--signing-key-file requires --output".to_string());
    }
    let pkcs8 = read_signing_key(key_path)?;
    let public_key = public_key_from_pkcs8(&pkcs8).map_err(stringify)?;
    if public_key != anchor {
        return Err(format!(
            "signing key {} does not match the pinned trust anchor (key fingerprint {})",
            key_path.display(),
            trust_anchor_fingerprint(&public_key).map_err(stringify)?
        ));
    }
    let fingerprint = trust_anchor_fingerprint(&public_key).map_err(stringify)?;
    Ok(SigningMaterial {
        pkcs8,
        public_key,
        fingerprint,
        ephemeral: false,
    })
}

fn read_signing_key(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("cannot stat signing key {}: {error}", path.display()))?;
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
                "signing key {} must not be group- or world-accessible; chmod 600 the key file",
                path.display()
            ));
        }
    }
    let bytes = read_file_bounded(path, MAX_SIGNING_KEY_FILE_BYTES, "signing key")?;
    if bytes.is_empty() {
        return Err(format!("signing key {} is empty", path.display()));
    }
    Ok(bytes)
}

fn read_trust_anchor_file(path: &Path) -> Result<String, String> {
    let bytes = read_file_bounded(path, MAX_TRUST_ANCHOR_BYTES, "trust anchor file")?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("trust anchor file {} is not UTF-8", path.display()))?;
    let anchor = text.trim().to_string();
    if anchor.is_empty() {
        return Err(format!("trust anchor file {} is empty", path.display()));
    }
    Ok(anchor)
}

#[allow(clippy::disallowed_methods)] // Bounded read of a local owner-supplied key or trust-anchor file.
fn read_file_bounded(path: &Path, limit: u64, label: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path)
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

fn write_envelope(path: &Path, envelope: &[u8]) -> Result<(), String> {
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
    if let Err(error) = file.write_all(envelope).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {error}", temporary.display()));
    }
    drop(file);
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!(
            "cannot rename envelope to {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

fn validate_manifest_inputs(options: &Options) -> Result<(), String> {
    if options.version.trim().is_empty() {
        return Err("--version must not be empty".to_string());
    }
    if options.artifacts.is_empty() {
        return Err("at least one --artifact <platform/arch>=<path> is required".to_string());
    }
    Ok(())
}

fn resolve_published_at(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return format_utc_timestamp(now_unix_seconds())
            .ok_or_else(|| "the system clock is not representable as a UTC timestamp".to_string());
    }
    let parsed = parse_utc_timestamp(value)
        .ok_or_else(|| format!("--published-at must be YYYY-MM-DDTHH:MM:SSZ, got '{value}'"))?;
    format_utc_timestamp(parsed).ok_or_else(|| format!("--published-at is out of range: '{value}'"))
}

fn resolve_expires_at(published_at: &str, value: Option<&str>) -> Result<String, String> {
    let Some(value) = value else {
        let published = parse_utc_timestamp(published_at)
            .ok_or_else(|| format!("invalid published timestamp '{published_at}'"))?;
        return format_utc_timestamp(published.saturating_add(DEFAULT_MANIFEST_LIFETIME_SECS))
            .ok_or_else(|| "the default manifest expiry is out of range".to_string());
    };
    let parsed = parse_utc_timestamp(value)
        .ok_or_else(|| format!("--expires-at must be YYYY-MM-DDTHH:MM:SSZ, got '{value}'"))?;
    format_utc_timestamp(parsed).ok_or_else(|| format!("--expires-at is out of range: '{value}'"))
}

fn verify_signature(
    payload: &[u8],
    envelope: &[u8],
    public_key: &str,
    fingerprint: &str,
    expected: &UpdateManifest,
) -> Result<(), String> {
    let verified = verify_manifest(envelope, public_key).map_err(stringify)?;
    if verified.manifest != *expected {
        return Err("verified manifest differs from the signed manifest".to_string());
    }
    if verified.payload_sha256 != sha256_hex(payload) {
        return Err("verified payload digest differs from the signed payload".to_string());
    }
    if verified.key_fingerprint != fingerprint {
        return Err("verified key fingerprint differs from the trust anchor".to_string());
    }
    println!("✓ signature verified against the ephemeral trust anchor");
    Ok(())
}

fn reject_wrong_anchor(envelope: &[u8], public_key: &str) -> Result<(), String> {
    let (_, other_public_key) = generate_key_pair().map_err(stringify)?;
    if other_public_key == public_key {
        return Err("ephemeral key generation repeated a key".to_string());
    }
    match verify_manifest(envelope, &other_public_key) {
        Err(UpdateError::InvalidSignature) => {
            println!("✓ envelope rejected under a different trust anchor");
            Ok(())
        }
        Err(other) => Err(format!(
            "wrong trust anchor produced an unexpected error: {other}"
        )),
        Ok(_) => Err("wrong trust anchor accepted the envelope".to_string()),
    }
}

fn verify_artifacts(
    manifest: &UpdateManifest,
    built: &[BuiltArtifact],
    current: &str,
    channel: Channel,
) -> Result<(), String> {
    for entry in built {
        let outcome = check_for_update(manifest, current, channel, entry.platform, entry.arch)
            .map_err(stringify)?;
        match outcome {
            CheckOutcome::UpdateAvailable {
                version,
                artifact,
                mandatory,
            } => {
                if artifact != entry.artifact {
                    return Err(format!(
                        "check_for_update returned a different artifact for {}/{}",
                        entry.platform, entry.arch
                    ));
                }
                let kind = if mandatory {
                    "mandatory update"
                } else {
                    "update"
                };
                println!(
                    "✓ {}/{}: {kind} available ({current} -> {version})",
                    entry.platform, entry.arch
                );
            }
            CheckOutcome::UpToDate { version } => {
                println!(
                    "✓ {}/{}: client {current} is up to date with {version}",
                    entry.platform, entry.arch
                );
            }
        }
        verify_artifact_bytes(&entry.artifact, &entry.bytes).map_err(stringify)?;
        reject_tampered_bytes(&entry.artifact, &entry.bytes)?;
        println!(
            "✓ {}/{}: {} ({} bytes) matches manifest SHA-256; tampered bytes rejected",
            entry.platform,
            entry.arch,
            entry.artifact.file_name(),
            entry.bytes.len()
        );
    }
    Ok(())
}

fn reject_tampered_bytes(artifact: &Artifact, bytes: &[u8]) -> Result<(), String> {
    let mut tampered = bytes.to_vec();
    let index = tampered.len() / 2;
    tampered[index] ^= 0xFF;
    match verify_artifact_bytes(artifact, &tampered) {
        Err(UpdateError::DigestMismatch { .. }) => Ok(()),
        Err(other) => Err(format!(
            "tampered artifact produced an unexpected error: {other}"
        )),
        Ok(()) => Err("tampered artifact bytes were accepted".to_string()),
    }
}

fn build_artifacts(specs: &[ArtifactSpec], base_url: &str) -> Result<Vec<BuiltArtifact>, String> {
    let base = base_url.trim_end_matches('/');
    let mut built = Vec::with_capacity(specs.len());
    for spec in specs {
        let file_name = spec
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("{} has no UTF-8 file name", spec.path.display()))?;
        if !is_safe_file_name(file_name) {
            return Err(format!(
                "{} has a file name the updater would sanitize; use a plain executable file name",
                spec.path.display()
            ));
        }
        let archive = archive_label(file_name);
        if !archive.is_empty() {
            return Err(format!(
                "{} is a {archive} archive; update manifest artifacts must be raw executable binaries because the client installs downloaded bytes verbatim",
                spec.path.display()
            ));
        }
        let bytes = read_bounded(&spec.path)?;
        let size = bytes.len();
        let artifact = Artifact {
            platform: spec.platform,
            arch: spec.arch,
            url: format!("{base}/{file_name}"),
            sha256: sha256_hex(&bytes),
            size: size as u64,
            archive: String::new(),
        };
        built.push(BuiltArtifact {
            platform: spec.platform,
            arch: spec.arch,
            artifact,
            bytes,
        });
        println!(
            "• {}: {size} bytes for {}/{}",
            file_name, spec.platform, spec.arch
        );
    }
    Ok(built)
}

/// Read a local release archive, bounding the read by [`MAX_ARTIFACT_BYTES`].
///
/// `Read::read_to_end` is disallowed workspace-wide for untrusted input. Here
/// the input is a local archive the release job just built, and the size is
/// checked before and after the capped read so an oversized file is refused.
#[allow(clippy::disallowed_methods)]
fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let file =
        File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let declared = file
        .metadata()
        .map_err(|error| format!("cannot stat {}: {error}", path.display()))?
        .len();
    if declared == 0 {
        return Err(format!("{} is empty", path.display()));
    }
    if declared > MAX_ARTIFACT_BYTES {
        return Err(format!(
            "{} is {declared} bytes, above the {MAX_ARTIFACT_BYTES}-byte artifact limit",
            path.display()
        ));
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    file.take(MAX_ARTIFACT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
        return Err(format!(
            "{} grew beyond the {MAX_ARTIFACT_BYTES}-byte artifact limit while reading",
            path.display()
        ));
    }
    if bytes.len() as u64 != declared {
        return Err(format!(
            "{} changed size while reading ({} then {})",
            path.display(),
            declared,
            bytes.len()
        ));
    }
    Ok(bytes)
}

fn archive_label(file_name: &str) -> &'static str {
    const SUFFIXES: [(&str, &str); 7] = [
        (".tar.gz", "tar.gz"),
        (".tar.xz", "tar.xz"),
        (".tar.bz2", "tar.bz2"),
        (".zip", "zip"),
        (".7z", "7z"),
        (".dmg", "dmg"),
        (".rpm", "rpm"),
    ];
    let lower = file_name.to_ascii_lowercase();
    for (suffix, label) in SUFFIXES {
        if lower.ends_with(suffix) {
            return label;
        }
    }
    ""
}

fn parse_args(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        version: String::new(),
        channel: Channel::Stable,
        base_url: None,
        published_at: String::new(),
        expires_at: None,
        key_id: String::new(),
        next_trust_anchor: String::new(),
        notes: String::new(),
        notes_url: String::new(),
        min_supported_version: String::new(),
        mandatory: false,
        current: "0.0.0".to_string(),
        artifacts: Vec::new(),
        signing_key_file: None,
        trust_anchor: None,
        trust_anchor_file: None,
        output: None,
    };
    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--signing-key-file" => {
                options.signing_key_file =
                    Some(PathBuf::from(next_value(&mut iter, "--signing-key-file")?));
            }
            "--trust-anchor" => {
                options.trust_anchor = Some(next_value(&mut iter, "--trust-anchor")?);
            }
            "--trust-anchor-file" => {
                options.trust_anchor_file =
                    Some(PathBuf::from(next_value(&mut iter, "--trust-anchor-file")?));
            }
            "--output" => {
                options.output = Some(PathBuf::from(next_value(&mut iter, "--output")?));
            }
            "--version" => options.version = next_value(&mut iter, "--version")?,
            "--channel" => {
                let value = next_value(&mut iter, "--channel")?;
                options.channel =
                    Channel::parse(&value).ok_or_else(|| format!("unknown channel '{value}'"))?;
            }
            "--base-url" => options.base_url = Some(next_value(&mut iter, "--base-url")?),
            "--published-at" => {
                options.published_at = next_value(&mut iter, "--published-at")?;
            }
            "--expires-at" => {
                options.expires_at = Some(next_value(&mut iter, "--expires-at")?);
            }
            "--key-id" => options.key_id = next_value(&mut iter, "--key-id")?,
            "--next-trust-anchor" => {
                options.next_trust_anchor = next_value(&mut iter, "--next-trust-anchor")?;
            }
            "--notes" => options.notes = next_value(&mut iter, "--notes")?,
            "--notes-url" => options.notes_url = next_value(&mut iter, "--notes-url")?,
            "--min-supported-version" => {
                options.min_supported_version = next_value(&mut iter, "--min-supported-version")?;
            }
            "--mandatory" => options.mandatory = true,
            "--current" => options.current = next_value(&mut iter, "--current")?,
            "--artifact" => {
                let value = next_value(&mut iter, "--artifact")?;
                options.artifacts.push(parse_artifact_spec(&value)?);
            }
            other => return Err(format!("unknown argument '{other}'\n\n{USAGE}")),
        }
    }
    Ok(Some(options))
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn parse_artifact_spec(value: &str) -> Result<ArtifactSpec, String> {
    let Some((target, path)) = value.split_once('=') else {
        return Err(format!(
            "--artifact expects <platform/arch>=<path>, got '{value}'"
        ));
    };
    let Some((platform, arch)) = target.split_once('/') else {
        return Err(format!(
            "--artifact target expects <platform/arch>, got '{target}'"
        ));
    };
    let platform =
        Platform::parse(platform).ok_or_else(|| format!("unknown platform '{platform}'"))?;
    let arch = Arch::parse(arch).ok_or_else(|| format!("unknown architecture '{arch}'"))?;
    if path.is_empty() {
        return Err(format!("--artifact '{value}' has an empty path"));
    }
    Ok(ArtifactSpec {
        platform,
        arch,
        path: PathBuf::from(path),
    })
}

fn stringify(error: UpdateError) -> String {
    error.to_string()
}
