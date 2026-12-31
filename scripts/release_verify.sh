#!/usr/bin/env bash
# Verify project-owned release signatures against the committed public policy.
#
# Fail-closed checks:
#   - SHA256SUMS covers every artifact in the directory and matches the bytes;
#   - SHA256SUMS.asc is a valid detached OpenPGP signature by the pinned key;
#   - every .deb carries a _gpgorigin signature by the pinned key;
#   - every .rpm carries an OpenPGP header signature by the pinned key;
#   - the update manifest envelope verifies with the pinned Ed25519 trust
#     anchor and its listed artifact files match the bytes in the directory.
#
# The private keys are never needed or read here. The pinned fingerprints and
# public keys come from packaging/keys/ (public files in version control).
#
# --allow-unsigned exists only for a tagless dry run before the owner has
# provisioned keys: it verifies SHA256SUMS and reports the artifacts as
# UNSIGNED. It never claims signatures passed.
set -euo pipefail

RELEASE_LOG_PREFIX="release_verify"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release_signing_common.sh
source "$SCRIPT_DIR/release_signing_common.sh"

REPO_ROOT="$(release_signing_repo_root)"
DEFAULT_POLICY="$REPO_ROOT/packaging/keys/release-signing-policy.env"
DEFAULT_PUBLIC_KEY="$REPO_ROOT/packaging/keys/release-signing.asc"

DIST_DIR=""
POLICY="$DEFAULT_POLICY"
GPG_PUBLIC_KEY="$DEFAULT_PUBLIC_KEY"
MANIFEST=""
REQUIRE_MANIFEST=0
ALLOW_UNSIGNED=0
EXPECTED_VERSION=""

usage() {
    cat <<'EOF'
Verify release package signatures and the signed update manifest (fail closed).

USAGE:
  scripts/release_verify.sh --dist-dir <dir> [OPTIONS]

REQUIRED:
  --dist-dir <dir>               Directory with the release artifacts,
                                 SHA256SUMS and signatures.

OPTIONS:
  --policy <file>                Public trust policy
                                 (default: packaging/keys/release-signing-policy.env)
  --gpg-public-key <file>        Public OpenPGP key
                                 (default: packaging/keys/release-signing.asc)
  --manifest <file>              Signed update manifest envelope
                                 (default: <dist-dir>/update-manifest.json if
                                 present)
  --require-manifest             Fail when no signed update manifest exists.
  --version <semver>             Require the manifest version to equal this.
  --allow-unsigned               Only before key provisioning: verify
                                 SHA256SUMS and report artifacts UNSIGNED.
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
        --manifest)
            [[ $# -ge 2 ]] || release_die "--manifest needs a value"
            MANIFEST="$2"
            shift 2
            ;;
        --require-manifest)
            REQUIRE_MANIFEST=1
            shift
            ;;
        --allow-unsigned)
            ALLOW_UNSIGNED=1
            shift
            ;;
        --version)
            [[ $# -ge 2 ]] || release_die "--version needs a value"
            EXPECTED_VERSION="$2"
            shift 2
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
if [[ -z "$MANIFEST" && -f "$DIST_DIR/update-manifest.json" ]]; then
    MANIFEST="$DIST_DIR/update-manifest.json"
fi
if [[ -n "$MANIFEST" ]]; then
    [[ -f "$MANIFEST" ]] || release_die "manifest not found: $MANIFEST"
    MANIFEST="$(cd "$(dirname "$MANIFEST")" && pwd)/$(basename "$MANIFEST")"
fi

load_release_signing_policy "$POLICY"

umask 077
TMP_WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-verify.XXXXXX")"
cleanup() {
    rm -rf "$TMP_WORK"
}
trap cleanup EXIT

# --- SHA256SUMS covers every artifact and matches the bytes ----------------
verify_checksums() {
    local file listed
    [[ -f "$DIST_DIR/SHA256SUMS" ]] || release_die "missing $DIST_DIR/SHA256SUMS"
    if ! (cd "$DIST_DIR" && sha256sum --check --strict SHA256SUMS > "$TMP_WORK/checksums.log" 2>&1); then
        cat "$TMP_WORK/checksums.log" >&2
        release_die "SHA256SUMS verification failed"
    fi

    local manifest_name=""
    if [[ -n "$MANIFEST" ]]; then
        manifest_name="$(basename "$MANIFEST")"
    fi
    for file in "$DIST_DIR"/*; do
        [[ -f "$file" ]] || continue
        file="$(basename "$file")"
        case "$file" in
            SHA256SUMS | SHA256SUMS.asc) continue ;;
        esac
        [[ -n "$manifest_name" && "$file" == "$manifest_name" ]] && continue
        awk -v want="$file" '
            length($0) >= 67 && substr($0, 65, 2) == "  " && substr($0, 67) == want {
                hash = substr($0, 1, 64)
                if (hash ~ /^[0-9a-f]+$/ && length(hash) == 64) { found = 1 }
            }
            END { exit !found }
        ' "$DIST_DIR/SHA256SUMS" ||
            release_die "SHA256SUMS does not list artifact: $file"
    done
    while IFS= read -r listed; do
        [[ -n "$listed" ]] || continue
        [[ -f "$DIST_DIR/$listed" ]] || release_die "SHA256SUMS lists a missing file: $listed"
    done < <(awk '{print $2}' "$DIST_DIR/SHA256SUMS")
    release_log "checksums verified"
}

if release_policy_is_empty; then
    if [[ "$ALLOW_UNSIGNED" -eq 0 ]]; then
        release_die "owner release signing is not provisioned: trust policy has no keys (see packaging/keys/README.md); use --allow-unsigned only for a pre-provisioning dry run"
    fi
    verify_checksums
    release_log "WARNING: UNSIGNED: owner release signing keys are not provisioned; no package or manifest signature was verified"
    exit 0
fi
release_require_provisioned_policy

for tool in gpg ar sha256sum awk sed rpmkeys; do
    command -v "$tool" >/dev/null 2>&1 || release_die "required tool missing: $tool"
done
[[ -s "$GPG_PUBLIC_KEY" ]] ||
    release_die "public OpenPGP key not found: $GPG_PUBLIC_KEY (the owner must commit it with the trust policy)"

if [[ "$REQUIRE_MANIFEST" -eq 1 && -z "$MANIFEST" ]]; then
    release_die "no signed update manifest found (use --manifest <file>)"
fi

export GNUPGHOME="$TMP_WORK/gnupg"
install -d -m 700 "$GNUPGHOME"
gpg --batch --quiet --import "$GPG_PUBLIC_KEY" >/dev/null 2>&1 ||
    release_die "failed to import public OpenPGP key: $GPG_PUBLIC_KEY"
if ! gpg --batch --with-colons --list-keys "$RELEASE_POLICY_GPG_FINGERPRINT" 2>/dev/null |
    awk -F: -v want="$RELEASE_POLICY_GPG_FINGERPRINT" '$1 == "fpr" && toupper($10) == want {found=1} END {exit !found}'; then
    release_die "public key $GPG_PUBLIC_KEY does not contain the pinned fingerprint $RELEASE_POLICY_GPG_FINGERPRINT"
fi

# --- Detached OpenPGP signature check by explicit fingerprint --------------
verify_detached_gpg() {
    local signature="$1" data="$2" label="$3"
    local status="$TMP_WORK/gpg-status.txt" errors="$TMP_WORK/gpg-errors.txt"
    local rc=0 signing_fpr primary_fpr

    gpg --batch --no-tty --status-fd 3 --verify "$signature" "$data" \
        3> "$status" > /dev/null 2> "$errors" || rc=$?
    if [[ "$rc" -ne 0 ]]; then
        cat "$errors" >&2 || true
        release_die "OpenPGP signature verification failed for $label"
    fi
    if grep -Eq '^\[GNUPG:\] (BADSIG|ERRSIG|EXPSIG|EXPKEYSIG|REVKEYSIG|NO_PUBKEY|NODATA) ' "$status"; then
        cat "$status" >&2
        release_die "OpenPGP signature for $label is not a valid signature by a live pinned key"
    fi
    grep -q '^\[GNUPG:\] GOODSIG ' "$status" ||
        release_die "no GOODSIG status for $label"
    signing_fpr="$(awk '/^\[GNUPG:\] VALIDSIG / {print $3; exit}' "$status")"
    primary_fpr="$(awk '/^\[GNUPG:\] VALIDSIG / {print $NF; exit}' "$status")"
    signing_fpr="${signing_fpr^^}"
    primary_fpr="${primary_fpr^^}"
    if [[ -z "$primary_fpr" || "$primary_fpr" != "$RELEASE_POLICY_GPG_FINGERPRINT" ]]; then
        release_die "OpenPGP signature for $label is by $primary_fpr, not the pinned fingerprint $RELEASE_POLICY_GPG_FINGERPRINT"
    fi
    [[ -n "$signing_fpr" ]] || release_die "missing signing fingerprint for $label"
}

# --- Embedded .deb signature (debsigs _gpgorigin) --------------------------
verify_deb() {
    local deb="$1"
    local members ctrl data signature="$TMP_WORK/deb.sig" payload="$TMP_WORK/deb.payload"
    members="$(ar t "$deb" 2>/dev/null)" || release_die "cannot list .deb archive: $deb"
    grep -qx '_gpgorigin' <<<"$members" ||
        release_die ".deb is not signed (no _gpgorigin member): $deb"
    ctrl="$(grep -m1 -E '^control\.tar(\.(gz|xz|zst|bz2|lzma))?$' <<<"$members" || true)"
    data="$(grep -m1 -E '^data\.tar(\.(gz|xz|zst|bz2|lzma))?$' <<<"$members" || true)"
    [[ -n "$ctrl" && -n "$data" ]] ||
        release_die "unexpected .deb archive members in $deb"

    rm -f "$signature" "$payload"
    ar p "$deb" _gpgorigin > "$signature" ||
        release_die "cannot extract _gpgorigin from $deb"
    ar p "$deb" debian-binary "$ctrl" "$data" > "$payload" ||
        release_die "cannot read signed payload from $deb"
    verify_detached_gpg "$signature" "$payload" "$(basename "$deb")"
    release_log "verified .deb signature: $(basename "$deb")"
}

# --- Embedded .rpm signature (rpmsign OpenPGP header) ----------------------
RPM_DB="$TMP_WORK/rpmdb"
prepare_rpm_db() {
    install -d -m 700 "$RPM_DB"
    rpmkeys --dbpath "$RPM_DB" --import "$GPG_PUBLIC_KEY" >/dev/null 2>&1 ||
        release_die "rpmkeys failed to import the public OpenPGP key"
}

verify_rpm() {
    local rpm="$1" output normalized lower
    lower="${RELEASE_POLICY_GPG_FINGERPRINT,,}"
    output="$(rpmkeys --dbpath "$RPM_DB" --checksig -v "$rpm" 2>&1)" || {
        printf '%s\n' "$output" >&2
        release_die ".rpm signature verification failed: $rpm"
    }
    normalized="$(printf '%s\n' "$output" | tr '[:upper:]' '[:lower:]')"
    grep -Eq "openpgp.*key fingerprint: ${lower}: ok" <<<"$normalized" || {
        printf '%s\n' "$output" >&2
        release_die ".rpm is not signed by the pinned key $RELEASE_POLICY_GPG_FINGERPRINT: $rpm"
    }
    if grep -Eq '(: bad|not ok|nokey|unknown|missing)' <<<"$normalized"; then
        printf '%s\n' "$output" >&2
        release_die ".rpm contains a failed signature or digest check: $rpm"
    fi
    release_log "verified .rpm signature: $(basename "$rpm")"
}

verify_checksums

shopt -s nullglob
DEBS=("$DIST_DIR"/*.deb)
RPMS=("$DIST_DIR"/*.rpm)
if [[ ${#DEBS[@]} -eq 0 && ${#RPMS[@]} -eq 0 ]]; then
    release_die "no .deb or .rpm artifacts found in $DIST_DIR"
fi

[[ -f "$DIST_DIR/SHA256SUMS.asc" ]] ||
    release_die "missing detached signature: $DIST_DIR/SHA256SUMS.asc"
verify_detached_gpg "$DIST_DIR/SHA256SUMS.asc" "$DIST_DIR/SHA256SUMS" "SHA256SUMS"
release_log "verified detached signature: SHA256SUMS.asc"

for deb in "${DEBS[@]}"; do
    verify_deb "$deb"
done
if [[ ${#RPMS[@]} -gt 0 ]]; then
    prepare_rpm_db
    for rpm in "${RPMS[@]}"; do
        verify_rpm "$rpm"
    done
fi

if [[ -n "$MANIFEST" ]]; then
    command -v cargo >/dev/null 2>&1 || release_die "required tool missing: cargo"
    manifest_args=(--envelope "$MANIFEST" --trust-anchor "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" --dist-dir "$DIST_DIR")
    if [[ -n "$EXPECTED_VERSION" ]]; then
        manifest_args+=(--version "$EXPECTED_VERSION")
    fi
    (cd "$REPO_ROOT" && cargo run --locked --quiet -p updater --example verify_update_manifest -- "${manifest_args[@]}") ||
        release_die "signed update manifest verification failed"
else
    release_log "no update manifest present; manifest signature not checked"
fi

release_log "PASS: package and manifest signatures verified against the pinned policy"
