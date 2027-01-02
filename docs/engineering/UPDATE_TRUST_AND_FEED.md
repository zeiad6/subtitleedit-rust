# Update Trust Architecture and Feed Operations

Status: **production trust root and feed are NOT activated**. This document
defines the architecture implemented in `crates/updater`, the test-only feed
infrastructure, and the owner-operated process for production activation
(D-117, D-122, D-126). Production keys, public trust anchors, feed URLs and
release secrets live only with the owner; nothing in this repository is or
may be treated as production trust material.

Related documents:

- `AUDIT/UPDATE_SECURITY_REVIEW.md` - security review and residual risks.
- `AUDIT/FINAL_TEST_EVIDENCE.md` - local and hosted test evidence.
- `docs/engineering/OWNER_ACTIONS.md` - owner-only activation and signing steps.
- `docs/engineering/RELEASE_DRY_RUN_AND_APPROVAL.md` - release dry run and tag gate.
- `packaging/feed/README.md` - template inventory.
- `packaging/keys/README.md` - existing release signing policy/secrets.

## 1. Trust model

The updater follows a TUF-style split between offline root keys and online
manifest-signing keys, using only reviewed primitives from `ring 0.17.14`
(Ed25519) and `sha2`. No custom cryptography is implemented.

| Layer | Artifact | Signed by | Verified against |
| --- | --- | --- | --- |
| Bootstrap trust root | `RootEnvelope` (base64 payload + signatures) | root keys (threshold) | owner-pinned root public key(s) |
| Root rotation | new `RootEnvelope` | previous root threshold **and** new root threshold (cross-signing) | previously accepted root + pinned root |
| Release manifest | `update-manifest.json` signed envelope | online key(s) (threshold) | verified root metadata in force |
| Artifact bytes | raw desktop executable | manifest SHA-256/size | signed manifest, streamed during download |
| Transport | HTTPS only | TLS (existing `reqwest`/rustls stack) | system/webpki trust store, no plain HTTP |

Properties enforced by `crates/updater/src/trust.rs` and
`crates/updater/src/lib.rs`:

- **Key identifiers and roles.** Every `TrustedKey` has a `key_id`, a 32-byte
  base64 Ed25519 `public_key`, a `role` (`root` or `online`) and strict UTC
  `not_before`/`not_after` validity bounds. `key_id` labels are informational;
  authorization is by public-key fingerprint (`trust_anchor_fingerprint`, hex
  SHA-256 of the 32-byte key).
- **Threshold signatures.** `TrustRootMetadata.threshold` (>= 1) counts
  distinct valid root-role signatures; `online_threshold` counts distinct
  valid online-role signatures on manifests. Duplicate signatures from one key
  are rejected; role is checked, so an online key can never sign root metadata
  and a root key cannot sign a release manifest.
- **Validity and expiry.** Root metadata has strict UTC `issued_at` and
  `expires_at` with a maximum lifetime of 365 days. Keys have exclusive
  `not_after`. Manifests carry `published_at` and `expires_at` (maximum 365
  days); `check_for_update_at` rejects expired (`ManifestExpired`) and
  more-than-24h future-dated (`ManifestNotYetValid`) manifests.
- **Revocation.** `revoked_key_ids` and `revoked_fingerprints` in root
  metadata reject a key even if it is still listed; an online key revoked by
  a verified root transition is rejected with `KeyRevoked` and an E2E test
  proves the old online key can no longer sign accepted manifests.
- **Rotation and cross-signing.** `verify_root_transition` requires
  `root_version == previous + 1`, a strictly later `issued_at`, signatures
  meeting both the previous root's threshold and the new root's threshold, and
  rejects an unapproved or downgraded root. `verify_root_transition` never
  accepts a new root signed only by the new keys.
- **No implicit anchor adoption.** A manifest may announce
  `next_trust_anchor`, which is validated and surfaced as
  `VerifiedManifest.next_key_fingerprint`, but clients never adopt it without
  a separately verified cross-signed root envelope. `bootstrap_trust_root`
  requires an explicit owner pin.
- **Replay and rollback protection.** `ReplayState` (schema 1, bounded to
  4096 bytes, persisted atomically) records accepted channel/manifest
  versions and hashes. `observe_manifest_for_replay` rejects an older version,
  a same-version manifest with different content, and a conflicting channel
  replay. The desktop persists this file via
  `update_task::ReplayContext` and updates it only after every trust,
  freshness, channel and binding check succeeds.
- **Channel, platform and architecture binding.** A client requests one
  channel (`stable`, `beta` or `nightly`/development builds); manifests for a
  different channel are rejected. A manifest must contain an artifact for
  the host platform/architecture with matching HTTPS URL, SHA-256 and exact
  size. Downgrades (version <= current) are rejected.
- **Raw executables only.** The updater replaces the current executable
  verbatim and never extracts archives. A non-empty `archive` label or an
  archive-style URL/file name is rejected by `validate_manifest` and
  `apply_verified_update` (`ensure_raw_executable_artifact`).
- **Fail closed.** Missing signature, unknown key, wrong role, expired or
  not-yet-valid key, invalid root schema, oversized manifest/root/state,
  signature decoding failure, plain HTTP and TLS failures are all typed
  errors (`UpdateError`) and never offer or touch the installation.

## 2. Feed layout and manifest schema

Production feed URLs are strictly `https://`. The manifests are signed
envelopes (same envelope format as `release_dryrun`/`release_sign.sh`):

```json
{
  "schema": 1,
  "version": "0.2.0",
  "channel": "stable",
  "published_at": "2027-01-02T00:00:00Z",
  "expires_at": "2027-04-02T00:00:00Z",
  "key_id": "online-2027-q1",
  "next_trust_anchor": "",
  "notes": "Release notes summary",
  "notes_url": "https://example.invalid/releases/0.2.0",
  "min_supported_version": "0.1.0",
  "mandatory": false,
  "artifacts": [
    {
      "platform": "linux",
      "arch": "x86_64",
      "url": "https://example.invalid/subtitle-edit-desktop-linux-x64",
      "sha256": "<64 lowercase hex>",
      "size": 123456789,
      "archive": ""
    }
  ]
}
```

`mandatory: true` is surfaced in `CheckOutcome::UpdateAvailable`; the desktop
refuses to postpone mandatory offers. `min_supported_version` is validated to
be a valid semver not newer than the release; clients below it receive
`UpdateError::ClientTooOld`.

Channel/platform/architecture matrix for a production feed:

| Channel | Platform | Architectures | Artifact form |
| --- | --- | --- | --- |
| `stable` | `linux`, `windows`, `macos` | `x86_64`, `aarch64` (as published) | raw desktop executable, no archive |
| `beta` | `linux`, `windows`, `macos` | `x86_64`, `aarch64` | raw desktop executable, no archive |
| `nightly` (development builds) | `linux`, `windows`, `macos` | `x86_64`, `aarch64` | raw desktop executable, no archive |

Only platforms/architectures actually shipped in a release should be listed.
Each channel gets its own marker path and manifest so a client cannot mix
channels. `packaging/feed/production-feed-config.template.json` records the
proposed layout (`base_url`, `root_metadata_path`,
`manifest_path_template`, lifetimes, resource limits) but is
`NOT_ACTIVATED_TEMPLATE_ONLY`.

Recommended paths (owner fills the real HTTPS host):

- `/trust/root-v1.json`, `/trust/root-v2.json`, ... - cross-signed
  `RootEnvelope` files.
- `/channels/<stable|beta|nightly>/<platform>/<arch>/update-manifest.json` -
  signed manifest envelope per channel/target.
- `/artifacts/<version>/<platform>/<arch>/<raw-executable>` - raw artifacts
  matching the manifest `url`, `sha256` and `size`.

## 3. Production trust key generation and root signing (owner only)

Root and online keys are generated and held by the owner outside this
repository. Never commit private keys, passphrases or CI secrets.

1. Generate root keys (recommended threshold 2-of-2 or 2-of-3, offline or
   hardware-backed, separate custodians) and an online signing key using the
   same PKCS#8 v2 base64 format as
   `cargo run --locked -p updater --example manifest_keygen -- --output <file>`
   (or an audited Ed25519 key generator). Store root private keys offline;
   only the online key is provisioned as the CI secret
   `RELEASE_MANIFEST_SIGNING_KEY_BASE64`.
2. Fill `packaging/feed/trust-root-policy.template.json` into an owner-side
   policy file: real public keys, `not_before`/`not_after` windows, thresholds,
   `root_version = 1`, strict UTC timestamps and notes. Do not commit the
   private keys. The public signed envelope and public policy may be committed
   only when the owner activates the feed.
3. Sign the root envelope offline with the root key files:

   ```sh
   cargo run --locked -p updater --example trust_root_tool -- \
     --policy /owner/trust-root-v1.policy.json \
     --signing-key-file /owner/keys/root-a.b64 \
     --signing-key-file /owner/keys/root-b.b64 \
     --root-pin <base64-root-public-key-or-fingerprint> \
     --output /owner/feed/trust-root-v1.json
   ```

   The tool refuses to overwrite output unless `--force`, enforces key-file
   permissions on Unix (mode 600), tolerates UTF-8 BOM in policy files, and
   self-verifies the produced envelope against the pinned root key(s) before
   writing. It contains no embedded keys and no production defaults.

4. Verify any envelope offline (no signing key needed):

   ```sh
   cargo run --locked -p updater --example trust_root_tool -- \
     --verify-envelope /owner/feed/trust-root-v1.json \
     --root-pin <pinned-root-key-or-fingerprint>
   ```

5. Publish the signed root envelope at the HTTPS feed path. Pin the root
   public key fingerprint in the client/owner config and in
   `packaging/feed/production-feed-config.template.json` (once activation is
   authorized). The desktop preference pair `update_feed_url` /
   `update_trust_anchor` stays empty by default so the update center fails
   closed until the owner activates them.

## 4. Key rotation and revocation runbook

Online key rotation (routine):

1. Create a new online key; add it to the root metadata as `role: online`
   with its `key_id` and validity window, bump `root_version`, keep the old
   online key valid until after the migration window (or list it in
   `revoked_key_ids` when cutting over).
2. Sign the new root with the root threshold and the previous root threshold
   (`--previous-root`, `--previous-root-pin`, and root `--signing-key-file`s
   for both old and new root roles as required by the cross-sign rule):

   ```sh
   cargo run --locked -p updater --example trust_root_tool -- \
     --policy /owner/trust-root-v2.policy.json \
     --signing-key-file /owner/keys/root-a.b64 \
     --signing-key-file /owner/keys/root-b.b64 \
     --previous-root /owner/feed/trust-root-v1.json \
     --previous-root-pin <pinned-root-key-or-fingerprint> \
     --output /owner/feed/trust-root-v2.json
   ```

3. Publish root v2 and switch release manifests to the new online key
   (`RELEASE_MANIFEST_SIGNING_KEY_BASE64` in the protected
   `release-signing` environment). Clients with root v1 verify the
   cross-signed transition and persist root v2; clients that have never
   bootstrapped require the owner-pinned root key(s) and fail closed.
4. Verify with `trust_root_tool --verify-envelope ... --previous-root ...`
   and with `verify_update_manifest` / the desktop update center against a
   test copy of the feed before publishing.

Emergency revocation:

1. Bump `root_version` and move the compromised key into
   `revoked_key_ids` and/or `revoked_fingerprints`; issue a new online key
   if the online key was compromised.
2. Cross-sign with the uncompromised root threshold; publish immediately.
   The compromised online key is then rejected with `KeyRevoked` even if an
   attacker still holds it.
3. If a root key itself is compromised, use the remaining root threshold to
   rotate the root; if the threshold cannot be met, recovery requires the
   owner to distribute a new pinned bootstrap root with an out-of-band
   advisory (TUF root-recovery limitation; there is no transparency log).
4. Keep old root envelopes published for verification history; never reuse a
   lower `root_version`.

Current limitation: rotation is an explicit owner-operated workflow; there is
no automated online root service or transparency log.

## 5. Test-only feed infrastructure (never production)

`crates/updater/examples/feed_generator.rs` produces a reproducible,
unmistakably **TEST-ONLY** signed feed for tests and local smoke runs. It:

- refuses to run without `--test-only`;
- uses deterministic, publicly documented Ed25519 test seeds (explicitly
  committed so the feed is reproducible) and never reads environment secrets;
- prefixes every output file with `TEST-ONLY-`, includes `TEST-ONLY` notes in
  payloads, writes `TEST-ONLY-DO-NOT-PUBLISH.txt` and defaults artifact URLs
  to `https://updates.test.invalid/subtitle-edit` (reserved invalid domain);
- emits `TEST-ONLY-public-keys.json`, `TEST-ONLY-trust-root-v1.json`,
  `TEST-ONLY-update-manifest-v1.json` and, with `--rotation`, cross-signed
  `TEST-ONLY-trust-root-v2.json` revoking the v1 test keys plus
  `TEST-ONLY-update-manifest-v2.json`;
- verifies its own output through the real trust APIs (`bootstrap_trust_root`,
  `verify_manifest_with_root`, `verify_root_transition`,
  `observe_manifest_for_replay`, legacy `verify_manifest`) and checks that the
  revoked v1 online key is rejected with `KeyRevoked`.

Example:

```sh
cargo run --locked -p updater --example feed_generator -- --test-only \
  --version 0.2.0 --output-dir target/test-feed --rotation \
  --artifact linux/x86_64=target/release/subtitle-edit-desktop
```

The desktop signed-feed end-to-end suite (`apps/desktop/src/update_e2e.rs`)
does not depend on the test-feed files: it creates ephemeral in-memory
Ed25519 test keys, serves a loopback TLS feed with isolated test certificates
under `apps/desktop/tests/fixtures/`, uses disposable install directories and
per-test replay state, and covers the full success path, rotation, replay,
downgrade, expiry, revocation, tampered bytes, TLS/HTTP failures, resumable
downloads, cancellation/pause, health-check rollback, retry blocking and
concurrency. No production key or credential is used in tests.

## 6. Activation checklist (owner authorization required)

Activation is blocked until every item is true and recorded in
`docs/engineering/OWNER_ACTIONS.md`:

- [ ] Owner generates root keys (threshold >= 2) and an online key offline;
      no private key is committed or printed.
- [ ] Owner signs `trust-root-v1.json` with `trust_root_tool`, verifies it
      offline, and pins the root fingerprint out of band.
- [ ] Production HTTPS host is chosen; root envelope, per-channel manifests
      and raw artifacts are published there; TLS is valid and HTTPS-only.
- [ ] Public feed config template is replaced with real values (only after
      authorization) and tested with `verify_update_manifest` and the E2E
      harness against a disposable install.
- [ ] Client pinned anchor/feed decision is approved; until then desktop
      defaults stay empty and fail closed.
- [ ] Protected GitHub environment `release-signing` with required reviewers
      and restricted tag creation is configured; secrets are stored only in
      that environment.
- [ ] Rotation/revocation drill with test keys or an approved staging root is
      recorded, and the owner accepts the transparency-log limitation.

No production trust anchor is fabricated or activated by this repository.
`packaging/feed/production-feed-config.template.json` explicitly carries
`activation_status: "NOT_ACTIVATED_TEMPLATE_ONLY"`.
