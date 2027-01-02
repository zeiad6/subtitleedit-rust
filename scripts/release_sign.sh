#!/usr/bin/env bash
# Sign release artifacts with the owner-held project keys.
#
# The private keys are owner-held secrets. They reach this script only through
# environment variables (RELEASE_GPG_PRIVATE_KEY, RELEASE_GPG_PASSPHRASE,
# RELEASE_MANIFEST_SIGNING_KEY_BASE64) or owner-held files outside the
# repository. They are imported into a temporary GNUPGHOME / temporary key file
# that is deleted on exit and are never printed.
#
# What it does:
#   1. verifies the existing SHA256SUMS before touching anything;
#   2. embeds a debsigs origin signature in every .deb and an OpenPGP signature
#      in every .rpm (the key must match the pinned policy fingerprint);
#   3. regenerates SHA256SUMS over the signed packages and writes a detached
#      armored SHA256SUMS.asc;
#   4. builds the update manifest, signs it with the owner PKCS#8 Ed25519 key
#      after checking the key matches the pinned trust anchor, and writes it;
#   5. runs scripts/release_verify.sh over the result.
#
# This script never publishes anything. See packaging/keys/README.md.
set -euo pipefail

RELEASE_LOG_PREFIX="release_sign"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release_signing_common.sh
source "$SCRIPT_DIR/release_signing_common.sh"

REPO_ROOT="$(release_signing_repo_root)"
DEFAULT_POLICY="$REPO_ROOT/packaging/keys/release-signing-policy.env"
DEFAULT_PUBLIC_KEY="$REPO_ROOT/packaging/keys/release-signing.asc"

DIST_DIR=""
VERSION=""
POLICY="$DEFAULT_POLICY"
GPG_PUBLIC_KEY="$DEFAULT_PUBLIC_KEY"
GPG_KEY_FILE=""
MANIFEST_KEY_FILE=""
MANIFEST_OUTPUT=""
SKIP_MANIFEST=0

usage() {
    cat <<'EOF'
Sign release artifacts with the owner-held project keys (never publishes).

USAGE:
  scripts/release_sign.sh --dist-dir <dir> [OPTIONS]

REQUIRED:
  --dist-dir <dir>               Directory containing the built release files
                                 and SHA256SUMS (the Linux and Windows raw
                                 desktop update binaries, portable archives,
                                 one .deb and one .rpm in the release
                                 pipeline).

KEYS (owner-held; never committed):
  RELEASE_GPG_PRIVATE_KEY        ASCII-armored OpenPGP private key (env), OR
  --gpg-key-file <file>          Owner-held private key file (mode 600).
  RELEASE_GPG_PASSPHRASE         Optional OpenPGP key passphrase (env).
  RELEASE_MANIFEST_SIGNING_KEY_BASE64
                                 Base64 PKCS#8 v2 Ed25519 private key (env), OR
  --manifest-key-file <file>     Owner-held base64 PKCS#8 v2 key file (mode 600).

OPTIONS:
  --version <semver>             Release version (default: workspace version
                                 from the root Cargo.toml)
  --policy <file>                Public trust policy
                                 (default: packaging/keys/release-signing-policy.env)
  --gpg-public-key <file>        Public OpenPGP key used for the closing
                                 verification (default:
                                 packaging/keys/release-signing.asc)
  --manifest-output <file>       Signed update envelope
                                 (default: <dist-dir>/update-manifest.json)
  --skip-manifest                Sign packages and SHA256SUMS.asc only.
  -h, --help                     Show this help.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dist-dir)
            [[ $# -ge 2 ]] || release_die "--dist-dir needs a value"
            DIST_DIR="$2"
            shift 2
            ;;
        --version)
            [[ $# -ge 2 ]] || release_die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --policy)
            [[ $# -ge 2 ]] || release_die "--policy needs a value"
            POLICY="$2"
            shift 2
            ;;
        --gpg-public-key)
            [[ $# -ge 2 ]] || release_die "--gpg-public-key needs a value"
            GPG_PUBLIC_KEY="$2"
            shift 2
            ;;
        --gpg-key-file)
            [[ $# -ge 2 ]] || release_die "--gpg-key-file needs a value"
            GPG_KEY_FILE="$2"
            shift 2
            ;;
        --manifest-key-file)
            [[ $# -ge 2 ]] || release_die "--manifest-key-file needs a value"
            MANIFEST_KEY_FILE="$2"
            shift 2
            ;;
        --manifest-output)
            [[ $# -ge 2 ]] || release_die "--manifest-output needs a value"
            MANIFEST_OUTPUT="$2"
            shift 2
            ;;
        --skip-manifest)
            SKIP_MANIFEST=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            release_die "unknown argument: $1 (use --help)"
            ;;
    esac
done

[[ -n "$DIST_DIR" ]] || release_die "--dist-dir is required"
[[ -d "$DIST_DIR" ]] || release_die "dist directory not found: $DIST_DIR"
DIST_DIR="$(cd "$DIST_DIR" && pwd)"
[[ -n "$MANIFEST_OUTPUT" ]] || MANIFEST_OUTPUT="$DIST_DIR/update-manifest.json"
case "$MANIFEST_OUTPUT" in
    /*) ;;
    *) MANIFEST_OUTPUT="$PWD/$MANIFEST_OUTPUT" ;;
esac

load_release_signing_policy "$POLICY"
release_require_provisioned_policy

for tool in gpg sha256sum base64 awk sed; do
    command -v "$tool" >/dev/null 2>&1 || release_die "required tool missing: $tool"
done
if [[ "$SKIP_MANIFEST" -eq 0 ]]; then
    command -v cargo >/dev/null 2>&1 || release_die "required tool missing: cargo"
fi

if [[ -z "$VERSION" ]]; then
    VERSION="$(awk -F'"' '/^version = "/ {print $2; exit}' "$REPO_ROOT/Cargo.toml")"
fi
[[ -n "$VERSION" ]] || release_die "cannot determine the workspace version; pass --version"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
    release_die "invalid release version: $VERSION"
fi

umask 077
TMP_WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-sign.XXXXXX")"
cleanup() {
    if command -v shred >/dev/null 2>&1; then
        while IFS= read -r -d '' file; do
            shred -u "$file" 2>/dev/null || rm -f "$file"
        done < <(find "$TMP_WORK" -type f -print0 2>/dev/null)
    fi
    rm -rf "$TMP_WORK"
}
trap cleanup EXIT

export GNUPGHOME="$TMP_WORK/gnupg"
install -d -m 700 "$GNUPGHOME"

check_private_file_mode() {
    local file="$1" label="$2" mode
    [[ -f "$file" ]] || release_die "$label not found: $file"
    mode="$(stat -c '%a' "$file" 2>/dev/null || true)"
    if [[ -n "$mode" ]]; then
        mode="${mode: -2}"
        if [[ "$mode" != "00" ]]; then
            release_die "$label $file must not be group- or world-accessible; run chmod 600"
        fi
    fi
}

# --- Import the owner OpenPGP key into the temporary home -----------------
if [[ -n "$GPG_KEY_FILE" ]]; then
    check_private_file_mode "$GPG_KEY_FILE" "OpenPGP private key"
    gpg --batch --quiet --import < "$GPG_KEY_FILE" >/dev/null 2>&1 ||
        release_die "failed to import OpenPGP private key from $GPG_KEY_FILE"
else
    [[ -n "${RELEASE_GPG_PRIVATE_KEY:-}" ]] ||
        release_die "no OpenPGP private key: set RELEASE_GPG_PRIVATE_KEY or pass --gpg-key-file"
    printf '%s\n' "$RELEASE_GPG_PRIVATE_KEY" | gpg --batch --quiet --import >/dev/null 2>&1 ||
        release_die "failed to import RELEASE_GPG_PRIVATE_KEY"
fi
unset RELEASE_GPG_PRIVATE_KEY || true

if ! gpg --batch --with-colons --list-secret-keys "$RELEASE_POLICY_GPG_FINGERPRINT" >/dev/null 2>&1; then
    release_die "the supplied OpenPGP private key does not contain the pinned fingerprint $RELEASE_POLICY_GPG_FINGERPRINT"
fi

GPG_PASS_ARGS=()
if [[ -n "${RELEASE_GPG_PASSPHRASE:-}" ]]; then
    printf '%s' "$RELEASE_GPG_PASSPHRASE" > "$TMP_WORK/passphrase"
    chmod 600 "$TMP_WORK/passphrase"
    GPG_PASS_ARGS=(--batch --pinentry-mode loopback --passphrase-file "$TMP_WORK/passphrase")
fi

# --- Verify the pre-signing checksums --------------------------------------
[[ -f "$DIST_DIR/SHA256SUMS" ]] || release_die "missing $DIST_DIR/SHA256SUMS; refusing to sign unverified artifacts"
if ! (cd "$DIST_DIR" && sha256sum --check --strict SHA256SUMS > "$TMP_WORK/checksums.log" 2>&1); then
    cat "$TMP_WORK/checksums.log" >&2
    release_die "existing SHA256SUMS does not match the artifacts in $DIST_DIR"
fi

shopt -s nullglob
DEBS=("$DIST_DIR"/*.deb)
RPMS=("$DIST_DIR"/*.rpm)
if [[ ${#DEBS[@]} -eq 0 && ${#RPMS[@]} -eq 0 ]]; then
    release_die "no .deb or .rpm artifacts found in $DIST_DIR"
fi

# --- Sign packages ---------------------------------------------------------
if [[ ${#DEBS[@]} -gt 0 ]]; then
    command -v debsigs >/dev/null 2>&1 || release_die "debsigs is required to sign .deb packages"
    for deb in "${DEBS[@]}"; do
        debsigs_args=(--sign=origin --default-key "$RELEASE_POLICY_GPG_FINGERPRINT")
        if [[ ${#GPG_PASS_ARGS[@]} -gt 0 ]]; then
            debsigs_args+=(--gpgopts "--batch --yes --pinentry-mode loopback --passphrase-file $TMP_WORK/passphrase")
        else
            debsigs_args+=(--gpgopts "--batch --yes")
        fi
        debsigs "${debsigs_args[@]}" "$deb" >/dev/null 2>&1 ||
            release_die "debsigs failed to sign $deb"
        release_log "signed .deb (debsigs origin): $(basename "$deb")"
    done
fi

if [[ ${#RPMS[@]} -gt 0 ]]; then
    command -v rpmsign >/dev/null 2>&1 || release_die "rpmsign is required to sign .rpm packages"
    for rpm in "${RPMS[@]}"; do
        rpm_args=(
            --define "_gpg_name $RELEASE_POLICY_GPG_FINGERPRINT"
            --define "_gpg_path $GNUPGHOME"
        )
        if [[ ${#GPG_PASS_ARGS[@]} -gt 0 ]]; then
            rpm_args+=(--define "_gpg_sign_cmd_extra_args --batch --yes --pinentry-mode loopback --passphrase-file $TMP_WORK/passphrase")
        else
            rpm_args+=(--define "_gpg_sign_cmd_extra_args --batch --yes")
        fi
        rpmsign "${rpm_args[@]}" --addsign "$rpm" >/dev/null 2>&1 ||
            release_die "rpmsign failed to sign $rpm"
        release_log "signed .rpm (OpenPGP header): $(basename "$rpm")"
    done
fi

# --- Regenerate SHA256SUMS and detach-sign it ------------------------------
rm -f "$DIST_DIR/SHA256SUMS.asc"
rm -f "$MANIFEST_OUTPUT"
MANIFEST_NAME="$(basename "$MANIFEST_OUTPUT")"
(
    cd "$DIST_DIR"
    files=()
    for file in *; do
        [[ -f "$file" ]] || continue
        case "$file" in
            SHA256SUMS | SHA256SUMS.asc | "$MANIFEST_NAME") continue ;;
        esac
        files+=("$file")
    done
    [[ ${#files[@]} -gt 0 ]] || release_die "no artifacts to checksum in $DIST_DIR"
    LC_ALL=C sha256sum "${files[@]}" > "$TMP_WORK/SHA256SUMS"
    mv "$TMP_WORK/SHA256SUMS" SHA256SUMS
)
release_log "regenerated SHA256SUMS over signed artifacts"

gpg --batch --yes --armor --detach-sign \
    --local-user "$RELEASE_POLICY_GPG_FINGERPRINT" \
    "${GPG_PASS_ARGS[@]}" \
    --output "$DIST_DIR/SHA256SUMS.asc" "$DIST_DIR/SHA256SUMS" >/dev/null 2>&1 ||
    release_die "failed to detach-sign SHA256SUMS"
release_log "signed SHA256SUMS.asc (OpenPGP $RELEASE_POLICY_GPG_FINGERPRINT)"

# --- Sign the update manifest with the owner Ed25519 key -------------------
if [[ "$SKIP_MANIFEST" -eq 0 ]]; then
    MANIFEST_KEY_PATH="$TMP_WORK/manifest-key.der"
    if [[ -n "$MANIFEST_KEY_FILE" ]]; then
        check_private_file_mode "$MANIFEST_KEY_FILE" "manifest signing key"
        base64 --decode < "$MANIFEST_KEY_FILE" > "$MANIFEST_KEY_PATH" 2>/dev/null ||
            release_die "manifest signing key file is not valid base64: $MANIFEST_KEY_FILE"
    else
        [[ -n "${RELEASE_MANIFEST_SIGNING_KEY_BASE64:-}" ]] ||
            release_die "no manifest signing key: set RELEASE_MANIFEST_SIGNING_KEY_BASE64 or pass --manifest-key-file"
        printf '%s' "$RELEASE_MANIFEST_SIGNING_KEY_BASE64" | base64 --decode > "$MANIFEST_KEY_PATH" 2>/dev/null ||
            release_die "RELEASE_MANIFEST_SIGNING_KEY_BASE64 is not valid base64"
    fi
    unset RELEASE_MANIFEST_SIGNING_KEY_BASE64 || true
    chmod 600 "$MANIFEST_KEY_PATH"
    [[ -s "$MANIFEST_KEY_PATH" ]] || release_die "manifest signing key is empty"

    # macOS packages are not built by the release workflow (owner decision
    # 2026-12-31), so only the Linux and Windows raw desktop executables enter
    # the manifest. The updater writes the downloaded bytes over current_exe()
    # verbatim and never extracts archives, so the manifest must list the raw
    # desktop binary (not the portable .tar.gz/.zip, which stay manual assets).
    declare -A UPDATE_BINARY_NAMES=(
        [linux/x86_64]="subtitle-edit-desktop-linux-x64"
        [windows/x86_64]="subtitle-edit-desktop-windows-x64.exe"
    )
    artifact_args=()
    for target in linux/x86_64 windows/x86_64; do
        binary="$DIST_DIR/${UPDATE_BINARY_NAMES[$target]}"
        [[ -f "$binary" ]] || release_die "required update desktop binary missing: $binary"
        artifact_args+=(--artifact "$target=$binary")
    done

    mkdir -p "$(dirname "$MANIFEST_OUTPUT")"
    (cd "$REPO_ROOT" && cargo run --locked --quiet -p updater --example release_dryrun -- \
        --version "$VERSION" \
        "${artifact_args[@]}" \
        --key-id "$RELEASE_POLICY_MANIFEST_KEY_ID" \
        --signing-key-file "$MANIFEST_KEY_PATH" \
        --trust-anchor "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" \
        --output "$MANIFEST_OUTPUT") ||
        release_die "release_dryrun failed to build and sign the update manifest"
    release_log "signed update manifest: $MANIFEST_OUTPUT"
fi

# --- Verify everything just produced ---------------------------------------
verify_args=(--dist-dir "$DIST_DIR" --policy "$POLICY" --gpg-public-key "$GPG_PUBLIC_KEY")
if [[ "$SKIP_MANIFEST" -eq 0 ]]; then
    verify_args+=(--manifest "$MANIFEST_OUTPUT" --version "$VERSION" --require-manifest)
fi
"$SCRIPT_DIR/release_verify.sh" "${verify_args[@]}" ||
    release_die "signing finished but verification failed"

release_log "PASS: signed and verified (nothing was published)"
