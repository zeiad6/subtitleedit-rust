# Project-owned release signing keys

Release artifacts are signed with keys that belong to the repository owner,
not to a third party and not to the repository. The **private** keys live only
in the owner's password manager and GitHub Actions secrets. The **public**
trust policy and public keys live here and are committed.

| File | Committed? | Contents |
| --- | --- | --- |
| `release-signing-policy.env` | yes | Pinned OpenPGP fingerprint, manifest Ed25519 trust anchor and key label. Public. |
| `release-signing.asc` | yes, once the owner creates it | Armored public OpenPGP key matching the pinned fingerprint. Public. |
| `scripts/release_sign.sh` | yes | Signs `.deb`, `.rpm`, `SHA256SUMS` and the update manifest with owner-held private keys. |
| `scripts/release_verify.sh` | yes | Verifies every signature against this policy (fail closed). |

An empty policy (`RELEASE_*=` with no values) means signing has not been
provisioned yet. In that state a `v*` tag push fails closed and a tagless
`dry_run=true` dispatch verifies `SHA256SUMS` and reports the artifacts as
`UNSIGNED`; it never claims signatures were checked.

## What gets signed

- **Update manifest** (`dist/update-manifest.json`): Ed25519 detached envelope
  signed by the owner PKCS#8 v2 key. The public trust anchor is pinned in
  `RELEASE_MANIFEST_TRUST_ANCHOR`.
- **`SHA256SUMS`**: detached armored OpenPGP signature `dist/SHA256SUMS.asc`
  made by the owner OpenPGP key pinned in `RELEASE_GPG_FINGERPRINT`.
- **`.deb`**: embedded `debsigs` origin signature (`_gpgorigin`) over the
  package's `debian-binary`, `control.tar.*` and `data.tar.*` members.
- **`.rpm`**: embedded `rpmsign` OpenPGP header signature over the package
  header and payload.

`SHA256SUMS` is regenerated after the `.deb`/`.rpm` signatures are embedded,
because embedding changes those files. The Linux and Windows portable
archives keep their original bytes. `SHA256SUMS.asc` and the manifest are not
listed in `SHA256SUMS`.

Windows Authenticode and macOS Developer ID signing/notarization are separate
owner-held certificates and remain D-019.

## One-time owner provisioning

Run these steps on the owner's machine, outside the repository working tree,
and keep every private file at mode `600`. Never paste a private key into an
issue, commit, PR, log or shell transcript.

### 1. OpenPGP release key (`.deb`, `.rpm`, `SHA256SUMS.asc`)

Use a dedicated Ed25519 signing-only key so the fingerprint used for all three
formats is the primary fingerprint. A passphrase is recommended.

```bash
export OWNER_DIR="$HOME/subtitle-edit-release"
install -d -m 700 "$OWNER_DIR"

gpg --quick-generate-key \
  "Subtitle Edit Release Signing <owner@example.invalid>" ed25519 sign 2y
gpg --list-secret-keys --keyid-format=long
FPR=<the 40-hex primary fingerprint from the previous command>
gpg --batch --armor --export "$FPR" > packaging/keys/release-signing.asc
gpg --batch --armor --export-secret-keys "$FPR" > "$OWNER_DIR/release-gpg-private.asc"
chmod 600 "$OWNER_DIR/release-gpg-private.asc"
```

If the key has a passphrase, store it as a separate secret (below) or expect
the CI signing step to fail. A dedicated primary key with no signing subkey is
required; the scripts check that the imported key contains the pinned
fingerprint and fail if it does not.

### 2. Ed25519 manifest key (`update-manifest.json`)

The shipped helper generates a PKCS#8 v2 key, writes the base64 private key
without overwriting an existing file, and prints only the public values:

```bash
cd /path/to/subtitleedit-rust
cargo run --locked -p updater --example manifest_keygen -- \
  --key-file "$OWNER_DIR/manifest-signing-key.b64"
```

Copy the printed `trust_anchor=...` value into the policy. The private key
file stays in `$OWNER_DIR` and its contents become the
`RELEASE_MANIFEST_SIGNING_KEY_BASE64` secret.

### 3. Commit the public trust policy

Fill in `packaging/keys/release-signing-policy.env`:

```dotenv
RELEASE_GPG_FINGERPRINT=<40-hex uppercase fingerprint>
RELEASE_MANIFEST_TRUST_ANCHOR=<base64 32-byte Ed25519 public key>
RELEASE_MANIFEST_KEY_ID=release-2026
```

Add `packaging/keys/release-signing.asc`, then commit both public files. Do not
commit anything from `$OWNER_DIR`.

### 4. Configure GitHub Actions secrets

The repository needs three secrets (names only are ever visible). Store them
on the protected GitHub environment `release-signing` (recommended) or as
repository secrets only if environment restrictions are configured; never in
commit files, workflow files or PR-visible variables:

```bash
# Configure the environment first (required reviewers, tag/branch restrictions):
# GitHub repository settings -> Environments -> release-signing.
# Then store the values through the GitHub UI or CLI with environment scope.
gh secret set RELEASE_GPG_PRIVATE_KEY < "$OWNER_DIR/release-gpg-private.asc"
gh secret set RELEASE_MANIFEST_SIGNING_KEY_BASE64 < "$OWNER_DIR/manifest-signing-key.b64"
# Only if the OpenPGP key has a passphrase:
gh secret set RELEASE_GPG_PASSPHRASE
gh secret list
```

The release workflow reads them only in the tag-only `publish` job, inside
the protected `release-signing` environment (`contents: write`,
`id-token: write`, `attestations: write`). The `release` validation job is
read-only and secret-free; a tagless dispatch (`dry_run=true`) never enters
`publish`, never sees secrets and reports the artifacts as `UNSIGNED` (even
after the policy is provisioned, it only validates checksums). A `v*` tag push
without the policy or secrets fails before attestation and before publication.
Publishing a tag remains an explicit owner decision (D-033).

### 5. Local verification

With the public policy, public key and signed artifacts present:

```bash
scripts/release_verify.sh --dist-dir dist
```

To prove the tooling locally without any real key, run the self-test. It
generates throwaway keys in a temporary directory, builds a tiny `.deb` and
`.rpm`, signs, verifies, and checks tamper and wrong-key rejection, then
deletes everything:

```bash
scripts/release_signing_selftest.sh
```

## Rotation and revocation

- Generate a new OpenPGP key and/or manifest key with the steps above.
- Update `release-signing-policy.env`, `release-signing.asc` and the GitHub
  secrets in one change, with a new `RELEASE_MANIFEST_KEY_ID`.
- Sign manifest payloads can announce the next manifest anchor via
  `next_trust_anchor`; the desktop validates and surfaces it but does not adopt
  it automatically (D-117). Users update their configured trust anchor
  manually.
- The TUF-style root/online trust architecture, cross-signed root rotations,
  revocation, test-only feed generator and owner `trust_root_tool` runbook are
  documented in `docs/engineering/UPDATE_TRUST_AND_FEED.md`; owner-gated steps
  are collected in `docs/engineering/OWNER_ACTIONS.md`.
- Removing or replacing a key in the policy makes releases signed by the old
  key fail verification, which is intentional. Keep old public keys recorded
  in git history for verifying old releases; do not keep their private keys
  active after rotation.
- If a private key is exposed, rotate immediately, remove the GitHub secret,
  and do not publish artifacts signed with the exposed key.

## Limits

- No key is embedded in the application source or binaries. The desktop still
  accepts a user-configured manifest URL and trust anchor; a baked-in
  production feed/anchor and automated rotation adoption remain open (D-117).
- Windows Authenticode and macOS Developer ID signing/notarization are not
  covered by these keys (D-019).
- The scripts verify against the committed policy only; passing a different
  policy or public key is an explicit local choice for testing.
