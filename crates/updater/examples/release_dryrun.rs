//! Release-pipeline dry run for the signed update manifest.
//!
//! Given the archives the release workflow just built, this example builds a
//! manifest in memory, signs it with a fresh ephemeral Ed25519 key, verifies
//! the envelope, checks each artifact against its digest, and proves that
//! tampered bytes and a wrong trust anchor are rejected. The private key is
//! discarded; nothing is published and no file is modified.
//!
//! Usage:
//!   cargo run -p updater --example release_dryrun -- \
//!     --version 0.1.0 \
//!     --artifact linux/x86_64=dist/subtitle-edit-linux-x64.tar.gz \
//!     --artifact windows/x86_64=dist/subtitle-edit-windows-x64.zip \
//!     --artifact macos/aarch64=dist/subtitle-edit-macos-arm64.tar.gz \
//!     --artifact macos/x86_64=dist/subtitle-edit-macos-x64.tar.gz

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use updater::{
    Arch, Artifact, Channel, CheckOutcome, DEFAULT_MANIFEST_LIFETIME_SECS, MAX_ARTIFACT_BYTES,
    Platform, SCHEMA_VERSION, UpdateError, UpdateManifest, check_for_update, format_utc_timestamp,
    generate_key_pair, is_safe_file_name, now_unix_seconds, parse_utc_timestamp, sha256_hex,
    sign_envelope, trust_anchor_fingerprint, validate_manifest, verify_artifact_bytes,
    verify_manifest,
};

const DEFAULT_BASE_URL: &str = "https://github.com/zeiad6/subtitleedit-rust/releases/download";

const USAGE: &str = "\
release_dryrun - sign, verify and self-test an update manifest without publishing

USAGE:
  release_dryrun --version <semver> --artifact <platform/arch>=<path> [OPTIONS]

REQUIRED:
  --version <semver>            Release version recorded in the manifest
  --artifact <platform/arch>=<path>
                                Built archive to list; repeat per target.
                                platform: linux | windows | macos
                                arch: x86_64 | amd64 | aarch64 | arm64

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
    let (pkcs8, public_key) = generate_key_pair().map_err(stringify)?;
    let fingerprint = trust_anchor_fingerprint(&public_key).map_err(stringify)?;
    let envelope = sign_envelope(&payload, &pkcs8).map_err(stringify)?;
    drop(pkcs8);

    println!(
        "release_dryrun: version {} channel {}",
        options.version, manifest.channel
    );
    println!("trust anchor (ephemeral) fingerprint: {fingerprint}");
    println!(
        "signed envelope: {} bytes, payload sha256 {}",
        envelope.len(),
        sha256_hex(&payload)
    );

    verify_signature(&payload, &envelope, &public_key, &fingerprint, &manifest)?;
    reject_wrong_anchor(&envelope, &public_key)?;
    verify_artifacts(&manifest, &built, &options.current, options.channel)?;

    println!("release_dryrun: PASS (ephemeral key discarded; nothing was published)");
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
            CheckOutcome::UpdateAvailable { version, artifact } => {
                if artifact != entry.artifact {
                    return Err(format!(
                        "check_for_update returned a different artifact for {}/{}",
                        entry.platform, entry.arch
                    ));
                }
                println!(
                    "✓ {}/{}: update available ({current} -> {version})",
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
                "{} has a file name the updater would sanitize; use a plain archive name",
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
            archive: archive_label(file_name),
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

fn archive_label(file_name: &str) -> String {
    const SUFFIXES: [(&str, &str); 6] = [
        (".tar.gz", "tar.gz"),
        (".tar.xz", "tar.xz"),
        (".zip", "zip"),
        (".dmg", "dmg"),
        (".deb", "deb"),
        (".rpm", "rpm"),
    ];
    for (suffix, label) in SUFFIXES {
        if file_name.to_ascii_lowercase().ends_with(suffix) {
            return label.to_string();
        }
    }
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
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
    };
    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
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
