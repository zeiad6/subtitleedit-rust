//! Verify a signed update manifest envelope against a pinned trust anchor.
//!
//! Release verification uses this after signing: the envelope must verify with
//! the pinned Ed25519 public key, match the expected release version when
//! supplied, and (with `--dist-dir`) list artifacts whose bytes in the release
//! directory match their declared size and SHA-256.
//!
//! Usage:
//!   verify_update_manifest --envelope dist/update-manifest.json \
//!     --trust-anchor <base64> --dist-dir dist --version 0.1.0

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use updater::download::verify_file_against_artifact;
use updater::{MAX_MANIFEST_BYTES, UpdateError, verify_manifest};

const USAGE: &str = "\
verify_update_manifest - verify a signed update manifest envelope (no network)

USAGE:
  verify_update_manifest --envelope <path> (--trust-anchor <base64> | --trust-anchor-file <path>) [OPTIONS]

REQUIRED:
  --envelope <path>          Signed JSON envelope to verify
  --trust-anchor <base64>    Pinned base64 Ed25519 public key
  --trust-anchor-file <path> Read the pinned base64 public key from a file
                             (mutually exclusive with --trust-anchor)

OPTIONS:
  --version <semver>         Require the manifest version to equal this
  --dist-dir <dir>           Verify every listed artifact file in this directory
                             exists and matches its declared size and SHA-256
  -h, --help                 Print this help";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("verify_update_manifest: {message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug)]
struct Options {
    envelope: PathBuf,
    trust_anchor: String,
    expected_version: Option<String>,
    dist_dir: Option<PathBuf>,
}

fn run(args: Vec<String>) -> Result<(), String> {
    let Some(options) = parse_args(args)? else {
        println!("{USAGE}");
        return Ok(());
    };
    let bytes = read_bounded(&options.envelope, MAX_MANIFEST_BYTES, "manifest envelope")?;
    let verified = verify_manifest(&bytes, &options.trust_anchor).map_err(stringify)?;
    if let Some(expected) = &options.expected_version
        && &verified.manifest.version != expected
    {
        return Err(format!(
            "manifest version {} does not equal expected {expected}",
            verified.manifest.version
        ));
    }
    if let Some(dist_dir) = &options.dist_dir {
        verify_artifacts_in_dir(&verified.manifest, dist_dir)?;
    }

    let manifest = &verified.manifest;
    println!(
        "verify_update_manifest: version {} channel {} key_id {:?}",
        manifest.version, manifest.channel, manifest.key_id
    );
    println!("trust anchor fingerprint: {}", verified.key_fingerprint);
    println!("payload sha256: {}", verified.payload_sha256);
    if let Some(next) = &verified.next_key_fingerprint {
        println!("announced next trust anchor fingerprint: {next}");
    }
    if options.dist_dir.is_some() {
        println!(
            "✓ manifest signature and {} artifact(s) verified",
            manifest.artifacts.len()
        );
    } else {
        println!("✓ manifest signature verified");
    }
    Ok(())
}

fn verify_artifacts_in_dir(
    manifest: &updater::UpdateManifest,
    dist_dir: &Path,
) -> Result<(), String> {
    for artifact in &manifest.artifacts {
        let file_name = artifact.file_name();
        let path = dist_dir.join(&file_name);
        let metadata = std::fs::metadata(&path)
            .map_err(|error| format!("listed artifact missing {}: {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!("listed artifact is not a file: {}", path.display()));
        }
        if metadata.len() != artifact.size {
            return Err(format!(
                "listed artifact {} is {} bytes, manifest declares {}",
                path.display(),
                metadata.len(),
                artifact.size
            ));
        }
        // Hash the file with a bounded streaming buffer so verification memory
        // does not grow with artifact size (D-124).
        verify_file_against_artifact(&path, artifact)
            .map_err(|error| format!("artifact {} failed verification: {error}", path.display()))?;
    }
    Ok(())
}

fn parse_args(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut envelope = None;
    let mut trust_anchor = None;
    let mut trust_anchor_file = None;
    let mut expected_version = None;
    let mut dist_dir = None;

    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--envelope" => {
                envelope = Some(PathBuf::from(next_value(&mut iter, "--envelope")?));
            }
            "--trust-anchor" => {
                trust_anchor = Some(next_value(&mut iter, "--trust-anchor")?);
            }
            "--trust-anchor-file" => {
                trust_anchor_file =
                    Some(PathBuf::from(next_value(&mut iter, "--trust-anchor-file")?));
            }
            "--version" => {
                expected_version = Some(next_value(&mut iter, "--version")?);
            }
            "--dist-dir" => {
                dist_dir = Some(PathBuf::from(next_value(&mut iter, "--dist-dir")?));
            }
            other => return Err(format!("unknown argument '{other}'\n\n{USAGE}")),
        }
    }

    let envelope = envelope.ok_or_else(|| format!("--envelope is required\n\n{USAGE}"))?;
    let trust_anchor = match (trust_anchor, trust_anchor_file) {
        (Some(value), None) => value.trim().to_string(),
        (None, Some(path)) => {
            let bytes = read_bounded(&path, 1024, "trust anchor file")?;
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("trust anchor file {} is not UTF-8", path.display()))?;
            text.trim().to_string()
        }
        (Some(_), Some(_)) => {
            return Err("pass only one of --trust-anchor and --trust-anchor-file".to_string());
        }
        (None, None) => {
            return Err(format!(
                "--trust-anchor or --trust-anchor-file is required\n\n{USAGE}"
            ));
        }
    };
    if trust_anchor.is_empty() {
        return Err("the trust anchor must not be empty".to_string());
    }
    Ok(Some(Options {
        envelope,
        trust_anchor,
        expected_version,
        dist_dir,
    }))
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} needs a value"))
}

#[allow(clippy::disallowed_methods)] // Bounded local file read for release verification.
fn read_bounded(path: &Path, limit: usize, label: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path)
        .map_err(|error| format!("cannot open {label} {}: {error}", path.display()))?;
    let declared = file
        .metadata()
        .map_err(|error| format!("cannot stat {label} {}: {error}", path.display()))?
        .len();
    if declared > limit as u64 {
        return Err(format!(
            "{label} {} is {declared} bytes, above the {limit}-byte limit",
            path.display()
        ));
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {label} {}: {error}", path.display()))?;
    if bytes.len() > limit {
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
