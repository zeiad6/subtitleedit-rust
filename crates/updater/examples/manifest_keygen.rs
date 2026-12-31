//! Generate an owner-held Ed25519 PKCS#8 v2 key for signing update manifests.
//!
//! This is a one-time provisioning helper for the repository owner. It writes
//! the private key (base64 PKCS#8 DER) to an owner-chosen file outside the
//! repository with mode 600, refuses to overwrite an existing file, and prints
//! only the public trust anchor and its fingerprint. The private key is never
//! printed, committed, or published; see packaging/keys/README.md.
//!
//! Usage:
//!   cargo run -p updater --example manifest_keygen -- \
//!     --key-file ~/subtitle-edit-release/manifest-signing-key.b64

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use updater::{generate_key_pair, public_key_from_pkcs8, trust_anchor_fingerprint};

const USAGE: &str = "\
manifest_keygen - create an owner-held PKCS#8 v2 Ed25519 manifest signing key

USAGE:
  manifest_keygen --key-file <path>

OPTIONS:
  --key-file <path>   Where to write the base64 PKCS#8 DER private key.
                      The file must not already exist; it is created with mode
                      600 on Unix. Store it in the owner's secret manager and
                      provide its base64 contents as the GitHub Actions secret
                      RELEASE_MANIFEST_SIGNING_KEY_BASE64.
  -h, --help          Print this help

OUTPUT:
  trust_anchor=<base64>   The public key to pin in
                          packaging/keys/release-signing-policy.env
  fingerprint=<hex>       SHA-256 fingerprint of that public key for records";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("manifest_keygen: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let Some(key_file) = parse_args(args)? else {
        println!("{USAGE}");
        return Ok(());
    };
    let (pkcs8, public_key) = generate_key_pair().map_err(|error| error.to_string())?;
    let derived = public_key_from_pkcs8(&pkcs8).map_err(|error| error.to_string())?;
    if derived != public_key {
        return Err("generated key pair failed its consistency check".to_string());
    }
    let fingerprint = trust_anchor_fingerprint(&public_key).map_err(|error| error.to_string())?;
    write_secret_file(&key_file, STANDARD.encode(&pkcs8).as_bytes())?;
    println!("trust_anchor={public_key}");
    println!("fingerprint={fingerprint}");
    println!("key_file={}", key_file.display());
    Ok(())
}

fn parse_args(args: Vec<String>) -> Result<Option<PathBuf>, String> {
    let mut iter = args.into_iter();
    let mut key_file = None;
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--key-file" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--key-file needs a value".to_string())?;
                if value.is_empty() {
                    return Err("--key-file must not be empty".to_string());
                }
                key_file = Some(PathBuf::from(value));
            }
            other => return Err(format!("unknown argument '{other}'\n\n{USAGE}")),
        }
    }
    key_file
        .map(Some)
        .ok_or_else(|| format!("--key-file is required\n\n{USAGE}"))
}

fn write_secret_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|error| {
        format!(
            "cannot create {}: {error} (refusing to overwrite)",
            path.display()
        )
    })?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(path);
        return Err(format!("cannot write {}: {error}", path.display()));
    }
    Ok(())
}
