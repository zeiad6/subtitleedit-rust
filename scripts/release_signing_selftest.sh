#!/usr/bin/env bash
# Local self-test for the project-owned release signing tooling.
#
# Generates throwaway OpenPGP and Ed25519 keys in a private temporary
# directory (never committed, deleted on exit), builds a tiny .deb and .rpm,
# signs a fake dist directory through scripts/release_sign.sh, and proves:
#   - an unprovisioned policy fails closed and --allow-unsigned is explicit;
#   - valid signatures verify against the pinned public policy;
#   - no key material appears in script output;
#   - tampered .deb, .rpm, SHA256SUMS.asc and manifest signatures are rejected;
#   - a different key is rejected.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

for tool in gpg sha256sum base64 awk sed ar dpkg-deb debsigs rpmsign rpmkeys rpmbuild cargo python3; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "release_signing_selftest: required tool missing: $tool" >&2
        exit 1
    fi
done

umask 077
WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-signing-selftest.XXXXXX")"
cleanup() {
    if command -v shred >/dev/null 2>&1; then
        find "$WORK" -type f -name '*.asc' -o -name '*.b64' -o -name '*.der' 2>/dev/null |
            while IFS= read -r file; do
                shred -u "$file" 2>/dev/null || rm -f "$file"
            done
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

log() { echo "selftest: $*"; }
fail() {
    echo "selftest: FAIL: $*" >&2
    exit 1
}
expect_fail() {
    local description="$1"
    shift
    if "$@" > "$WORK/expected-fail.log" 2>&1; then
        cat "$WORK/expected-fail.log" >&2
        fail "expected failure but command passed: $description"
    fi
    log "rejected: $description"
}

generate_gpg_key() {
    local homedir="$1" name="$2"
    install -d -m 700 "$homedir"
    GNUPGHOME="$homedir" gpg --batch --pinentry-mode loopback --passphrase '' \
        --quick-generate-key "$name <selftest@example.invalid>" ed25519 sign 1d \
        >/dev/null 2>&1
    GNUPGHOME="$homedir" gpg --batch --with-colons --list-secret-keys |
        awk -F: '$1 == "fpr" {print $10; exit}'
}

OWNER_HOME="$WORK/owner-gnupg"
OTHER_HOME="$WORK/other-gnupg"
OWNER_FPR="$(generate_gpg_key "$OWNER_HOME" "Subtitle Edit Selftest Owner")"
OTHER_FPR="$(generate_gpg_key "$OTHER_HOME" "Subtitle Edit Selftest Other")"
[[ -n "$OWNER_FPR" && -n "$OTHER_FPR" && "$OWNER_FPR" != "$OTHER_FPR" ]] ||
    fail "could not generate two distinct OpenPGP test keys"

GNUPGHOME="$OWNER_HOME" gpg --batch --armor --export "$OWNER_FPR" > "$WORK/owner-public.asc"
GNUPGHOME="$OWNER_HOME" gpg --batch --armor --export-secret-keys "$OWNER_FPR" > "$WORK/owner-private.asc"
GNUPGHOME="$OTHER_HOME" gpg --batch --armor --export "$OTHER_FPR" > "$WORK/other-public.asc"
GNUPGHOME="$OWNER_HOME" gpg --batch --armor --export-secret-keys "$OWNER_FPR" > "$WORK/owner-private-pass.asc"
chmod 600 "$WORK/owner-private.asc"

# Owner manifest key via the shipped provisioning helper.
(cd "$REPO_ROOT" && cargo build --locked --quiet -p updater --examples)
"$REPO_ROOT/target/debug/examples/manifest_keygen" --key-file "$WORK/manifest-key.b64" \
    > "$WORK/keygen.out"
ANCHOR="$(sed -n 's/^trust_anchor=//p' "$WORK/keygen.out")"
[[ -n "$ANCHOR" ]] || fail "manifest_keygen did not print a trust anchor"
OTHER_ANCHOR_OUT="$(mktemp "$WORK/other-keygen.XXXXXX")"
rm -f "$OTHER_ANCHOR_OUT"
"$REPO_ROOT/target/debug/examples/manifest_keygen" --key-file "$OTHER_ANCHOR_OUT" \
    > "$WORK/other-keygen.out"
OTHER_ANCHOR="$(sed -n 's/^trust_anchor=//p' "$WORK/other-keygen.out")"
[[ -n "$OTHER_ANCHOR" && "$OTHER_ANCHOR" != "$ANCHOR" ]] ||
    fail "manifest_keygen produced an invalid second anchor"

cat > "$WORK/policy.env" <<EOF
RELEASE_GPG_FINGERPRINT=$OWNER_FPR
RELEASE_MANIFEST_TRUST_ANCHOR=$ANCHOR
RELEASE_MANIFEST_KEY_ID=selftest-2026
EOF
: > "$WORK/empty-policy.env"

write_dist() {
    local dist="$1"
    mkdir -p "$dist"
    printf 'linux portable archive selftest\n' > "$dist/subtitle-edit-linux-x64.tar.gz"
    printf 'windows portable archive selftest\n' > "$dist/subtitle-edit-windows-x64.zip"
    printf 'linux raw desktop executable selftest\n' > "$dist/subtitle-edit-desktop-linux-x64"
    printf 'windows raw desktop executable selftest\n' > "$dist/subtitle-edit-desktop-windows-x64.exe"
    cp "$WORK/subtitle-edit_0.1.0_all.deb" "$dist/"
    cp "$WORK/subtitle-edit-0.1.0-1.noarch.rpm" "$dist/"
    (
        cd "$dist"
        sha256sum \
            subtitle-edit-linux-x64.tar.gz \
            subtitle-edit-windows-x64.zip \
            subtitle-edit-desktop-linux-x64 \
            subtitle-edit-desktop-windows-x64.exe \
            subtitle-edit_0.1.0_all.deb \
            subtitle-edit-0.1.0-1.noarch.rpm > SHA256SUMS
    )
}

# --- Build tiny unsigned packages -----------------------------------------
DEB_ROOT="$WORK/debroot"
mkdir -p "$DEB_ROOT/DEBIAN" "$DEB_ROOT/usr/bin"
chmod 755 "$DEB_ROOT" "$DEB_ROOT/DEBIAN" "$DEB_ROOT/usr" "$DEB_ROOT/usr/bin"
printf '#!/bin/sh\necho selftest\n' > "$DEB_ROOT/usr/bin/subtitle-edit-selftest"
chmod 755 "$DEB_ROOT/usr/bin/subtitle-edit-selftest"
cat > "$DEB_ROOT/DEBIAN/control" <<'EOF'
Package: subtitle-edit-selftest
Version: 0.1.0
Architecture: all
Maintainer: Selftest <selftest@example.invalid>
Description: release signing selftest
EOF
dpkg-deb --root-owner-group --build "$DEB_ROOT" "$WORK/subtitle-edit_0.1.0_all.deb" >/dev/null

RPM_TOP="$WORK/rpmbuild"
mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
cat > "$RPM_TOP/SPECS/selftest.spec" <<'EOF'
Name: subtitle-edit-selftest
Version: 0.1.0
Release: 1
Summary: Release signing selftest
License: MIT
BuildArch: noarch
%description
Release signing selftest.
%install
mkdir -p %{buildroot}/usr/bin
printf '#!/bin/sh\necho selftest\n' > %{buildroot}/usr/bin/subtitle-edit-selftest
chmod 755 %{buildroot}/usr/bin/subtitle-edit-selftest
%files
/usr/bin/subtitle-edit-selftest
EOF
rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/selftest.spec" > "$WORK/rpmbuild.log" 2>&1 ||
    { cat "$WORK/rpmbuild.log" >&2; fail "rpmbuild failed"; }
RPM_BUILT="$(find "$RPM_TOP/RPMS" -name '*.rpm' | head -1)"
[[ -n "$RPM_BUILT" ]] || fail "rpmbuild produced no .rpm"
cp "$RPM_BUILT" "$WORK/subtitle-edit-0.1.0-1.noarch.rpm"

DIST="$WORK/dist"
write_dist "$DIST"

VERIFY="$REPO_ROOT/scripts/release_verify.sh"
SIGN="$REPO_ROOT/scripts/release_sign.sh"

# --- Unprovisioned policy is fail-closed, with explicit unsigned dry run ---
expect_fail "unprovisioned policy without --allow-unsigned" \
    "$VERIFY" --dist-dir "$DIST" --policy "$WORK/empty-policy.env" --gpg-public-key "$WORK/owner-public.asc"
"$VERIFY" --dist-dir "$DIST" --policy "$WORK/empty-policy.env" \
    --gpg-public-key "$WORK/owner-public.asc" --allow-unsigned > "$WORK/unsigned.log" 2>&1 ||
    fail "--allow-unsigned should accept the unsigned dry-run tree"
grep -q "UNSIGNED" "$WORK/unsigned.log" || fail "--allow-unsigned did not report UNSIGNED"
log "unprovisioned dry-run reports artifacts UNSIGNED"

expect_fail "provisioned policy rejects unsigned packages" \
    "$VERIFY" --dist-dir "$DIST" --policy "$WORK/policy.env" --gpg-public-key "$WORK/owner-public.asc"

# --- Sign with ephemeral owner keys via environment secrets ----------------
sign_output="$(
    RELEASE_GPG_PRIVATE_KEY="$(cat "$WORK/owner-private.asc")" \
    RELEASE_MANIFEST_SIGNING_KEY_BASE64="$(cat "$WORK/manifest-key.b64")" \
    "$SIGN" --dist-dir "$DIST" --version 0.1.0 --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/owner-public.asc" \
        --manifest-output "$DIST/update-manifest.json" 2>&1
)"
grep -q "PASS: signed and verified" <<<"$sign_output" || {
    printf '%s\n' "$sign_output" >&2
    fail "release_sign did not report PASS"
}
if grep -qF "PRIVATE KEY BLOCK" <<<"$sign_output"; then
    fail "private key text leaked into release_sign output"
fi
if grep -qF "$(cat "$WORK/manifest-key.b64")" <<<"$sign_output"; then
    fail "manifest private key leaked into release_sign output"
fi
log "signed with throwaway owner keys and verified (no key material printed)"

ar t "$DIST/subtitle-edit_0.1.0_all.deb" | grep -qx '_gpgorigin' ||
    fail "signed .deb has no _gpgorigin member"
[[ -f "$DIST/SHA256SUMS.asc" && -f "$DIST/update-manifest.json" ]] ||
    fail "signed artifacts missing"

"$VERIFY" --dist-dir "$DIST" --policy "$WORK/policy.env" \
    --gpg-public-key "$WORK/owner-public.asc" \
    --manifest "$DIST/update-manifest.json" --version 0.1.0 --require-manifest > "$WORK/verified.log" 2>&1 ||
    { cat "$WORK/verified.log" >&2; fail "valid signed artifacts were rejected"; }
log "standalone verification passes"

# --- Tampering and wrong-key rejection -------------------------------------
copy_signed_dist() {
    local dest="$1"
    cp -a "$DIST" "$dest"
}

rechecksum_and_sign() {
    local dir="$1" manifest_name="$2"
    (
        cd "$dir"
        files=()
        for file in *; do
            [[ -f "$file" ]] || continue
            case "$file" in
                SHA256SUMS | SHA256SUMS.asc | "$manifest_name") continue ;;
            esac
            files+=("$file")
        done
        LC_ALL=C sha256sum "${files[@]}" > SHA256SUMS
        GNUPGHOME="$OWNER_HOME" gpg --batch --yes --armor --detach-sign \
            --local-user "$OWNER_FPR" --output SHA256SUMS.asc SHA256SUMS
    )
}

DEB_TAMPER="$WORK/tampered-deb"
copy_signed_dist "$DEB_TAMPER"
python3 - "$DEB_TAMPER/subtitle-edit_0.1.0_all.deb" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
data[-32] ^= 0xFF
open(path, "wb").write(data)
PY
rechecksum_and_sign "$DEB_TAMPER" update-manifest.json
expect_fail "tampered .deb payload (valid outer checksums)" \
    "$VERIFY" --dist-dir "$DEB_TAMPER" --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/owner-public.asc" --manifest "$DIST/update-manifest.json"

RPM_TAMPER="$WORK/tampered-rpm"
copy_signed_dist "$RPM_TAMPER"
python3 - "$RPM_TAMPER/subtitle-edit-0.1.0-1.noarch.rpm" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
data[-64] ^= 0xFF
open(path, "wb").write(data)
PY
rechecksum_and_sign "$RPM_TAMPER" update-manifest.json
expect_fail "tampered .rpm payload (valid outer checksums)" \
    "$VERIFY" --dist-dir "$RPM_TAMPER" --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/owner-public.asc" --manifest "$DIST/update-manifest.json"

DETACHED_TAMPER="$WORK/tampered-detached"
copy_signed_dist "$DETACHED_TAMPER"
python3 - "$DETACHED_TAMPER/SHA256SUMS.asc" <<'PY'
import sys
path = sys.argv[1]
text = open(path, "r", encoding="utf-8").read()
lines = text.splitlines()
for i, line in enumerate(lines):
    if line and line != "-----BEGIN PGP SIGNATURE-----" and not line.startswith("-----"):
        replacement = ("A" if line[0] != "A" else "B") + line[1:]
        lines[i] = replacement
        break
open(path, "w", encoding="utf-8").write("\n".join(lines) + "\n")
PY
expect_fail "tampered SHA256SUMS.asc" \
    "$VERIFY" --dist-dir "$DETACHED_TAMPER" --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/owner-public.asc" --manifest "$DIST/update-manifest.json"

MANIFEST_TAMPER="$WORK/tampered-manifest"
copy_signed_dist "$MANIFEST_TAMPER"
python3 - "$MANIFEST_TAMPER/update-manifest.json" <<'PY'
import json, sys
path = sys.argv[1]
data = json.load(open(path, "r", encoding="utf-8"))
sig = data["signature"]
data["signature"] = ("A" if sig[0] != "A" else "B") + sig[1:]
open(path, "w", encoding="utf-8").write(json.dumps(data))
PY
expect_fail "tampered manifest signature" \
    "$VERIFY" --dist-dir "$DIST" --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/owner-public.asc" \
        --manifest "$MANIFEST_TAMPER/update-manifest.json" --require-manifest

WRONG_POLICY="$WORK/wrong-policy.env"
cat > "$WRONG_POLICY" <<EOF
RELEASE_GPG_FINGERPRINT=$OTHER_FPR
RELEASE_MANIFEST_TRUST_ANCHOR=$OTHER_ANCHOR
RELEASE_MANIFEST_KEY_ID=selftest-other
EOF
expect_fail "different pinned keys reject owner-signed artifacts" \
    "$VERIFY" --dist-dir "$DIST" --policy "$WRONG_POLICY" \
        --gpg-public-key "$WORK/other-public.asc" --manifest "$DIST/update-manifest.json"

expect_fail "wrong public key file for the pinned fingerprint" \
    "$VERIFY" --dist-dir "$DIST" --policy "$WORK/policy.env" \
        --gpg-public-key "$WORK/other-public.asc" --manifest "$DIST/update-manifest.json"

# --- Optional passphrase-protected OpenPGP key -----------------------------
PASS_HOME="$WORK/pass-gnupg"
install -d -m 700 "$PASS_HOME"
printf 'selftest-passphrase' > "$WORK/gpg-passphrase"
chmod 600 "$WORK/gpg-passphrase"
GNUPGHOME="$PASS_HOME" gpg --batch --pinentry-mode loopback \
    --passphrase-file "$WORK/gpg-passphrase" \
    --quick-generate-key "Subtitle Edit Selftest Passphrase <selftest@example.invalid>" \
    ed25519 sign 1d >/dev/null 2>&1
PASS_FPR="$(GNUPGHOME="$PASS_HOME" gpg --batch --with-colons --list-secret-keys |
    awk -F: '$1 == "fpr" {print $10; exit}')"
[[ -n "$PASS_FPR" ]] || fail "could not generate passphrase-protected test key"
GNUPGHOME="$PASS_HOME" gpg --batch --pinentry-mode loopback --passphrase-file "$WORK/gpg-passphrase" \
    --armor --export "$PASS_FPR" > "$WORK/pass-public.asc"
GNUPGHOME="$PASS_HOME" gpg --batch --pinentry-mode loopback --passphrase-file "$WORK/gpg-passphrase" \
    --armor --export-secret-keys "$PASS_FPR" > "$WORK/pass-private.asc"
cat > "$WORK/pass-policy.env" <<EOF
RELEASE_GPG_FINGERPRINT=$PASS_FPR
RELEASE_MANIFEST_TRUST_ANCHOR=$ANCHOR
RELEASE_MANIFEST_KEY_ID=selftest-passphrase
EOF
PASS_DIST="$WORK/pass-dist"
write_dist "$PASS_DIST"
RELEASE_GPG_PRIVATE_KEY="$(cat "$WORK/pass-private.asc")" \
RELEASE_GPG_PASSPHRASE="selftest-passphrase" \
RELEASE_MANIFEST_SIGNING_KEY_BASE64="$(cat "$WORK/manifest-key.b64")" \
"$SIGN" --dist-dir "$PASS_DIST" --version 0.1.0 --policy "$WORK/pass-policy.env" \
    --gpg-public-key "$WORK/pass-public.asc" \
    --manifest-output "$PASS_DIST/update-manifest.json" > "$WORK/pass-sign.log" 2>&1 ||
    { cat "$WORK/pass-sign.log" >&2; fail "signing with a passphrase-protected key failed"; }
log "passphrase-protected OpenPGP key path verified"

log "PASS: signing tooling verified with throwaway owner keys"
