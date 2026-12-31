# Update System

Status: engineering reference for the updater mission work on top of baseline `22ce4df` (written 2026-12-29; verified locally 2026-12-30 — see §11; commit and hosted-run evidence recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §9). Sections 1–10 describe observed code/workflow behavior.

## 1. Overview

The update system is split into two layers:

- `crates/updater` — a small, no-network library that parses/verifies signed update manifests, validates/selects artifacts, verifies downloaded bytes, stages artifacts, and applies/rolls back file replacements.
- `apps/desktop` — the Iced desktop update center that owns network fetches, user configuration, offline gating, progress state, and install/rollback actions.

The updater crate performs **no network I/O**. The desktop fetches bytes, then passes them to the crate for verification and install decisions.

## 2. Crate API map (`crates/updater/src/lib.rs`)

### Constants

| Constant | Value | Meaning |
|---|---:|---|
| `SCHEMA_VERSION` | `1` | Only accepted manifest schema. |
| `MAX_MANIFEST_BYTES` | `262144` (256 KiB) | Max envelope size accepted/read. |
| `MAX_ARTIFACT_BYTES` | `536870912` (512 MiB) | Max artifact size accepted/read. |
| `MAX_SIGNATURE_BYTES` | `64` | Decoded Ed25519 signature size. |

### Core types

| Type | Purpose |
|---|---|
| `Channel` (`Stable`, `Beta`, `Nightly`) | Release channel; serde rename `snake_case`; parses case-insensitively (`parse`, `as_str`, `ALL`). |
| `Platform` (`Linux`, `Windows`, `Macos`) | Target OS; serde rename `snake_case`; `current()`, `parse()` (`macos`/`darwin` accepted), `as_str()`. |
| `Arch` (`X8664`, `Aarch64`) | Target CPU; serde renames `x86_64`, `aarch64`; `current()`, `parse()` (`amd64`/`arm64` accepted), `as_str()`. |
| `Artifact` | Manifest artifact: `platform`, `arch`, `url`, `sha256`, `size`, `archive` (default empty). Methods: `file_name()`, `has_valid_digest_shape()`. |
| `UpdateManifest` | Payload: `schema`, `version`, `channel`, `published_at` (default), `notes` (default), `notes_url` (default), `min_supported_version` (default), `mandatory` (default false), `artifacts`. Methods: `parsed_version()`, `artifact_for()`. |
| `VerifiedManifest` | Verified result: `manifest`, `payload_sha256`, `key_fingerprint`. |
| `CheckOutcome` | `UpdateAvailable { version, artifact }` or `UpToDate { version }`; `is_update_available()`. |
| `UpdateError` | Typed failures (manifest/signature/URL/size/digest/target/IO/package-managed/backup). |

### Functions

| Function | Role |
|---|---|
| `trust_anchor_fingerprint(public_key_base64)` | Decodes 32-byte Ed25519 public key and returns SHA-256 hex fingerprint. |
| `verify_manifest(bytes, public_key_base64)` | Validates envelope size, decodes JSON/base64, verifies Ed25519 signature over exact payload bytes, parses/validates manifest, returns `VerifiedManifest`. |
| `sign_envelope(payload, pkcs8_der)` | Release-tooling helper: signs payload bytes with PKCS#8 Ed25519 key and returns pretty JSON envelope. |
| `generate_key_pair()` | Release-tooling/test helper: generates Ed25519 PKCS#8 key + base64 public key. |
| `validate_manifest(manifest)` | Enforces schema/version/artifact/URL/digest/size/target-uniqueness/min-supported rules. |
| `validate_artifact_url(url)` | Accepts only `https://` URLs with host, no whitespace/control chars, no embedded credentials. |
| `check_for_update(manifest, current_version, channel, platform, arch)` | Validates manifest, enforces channel match and semver comparison, selects target artifact. |
| `sha256_hex(bytes)` | Lowercase SHA-256 hex. |
| `verify_artifact_bytes(artifact, bytes)` | Enforces digest shape, exact size, max size, SHA-256 match. |
| `is_safe_file_name(name)` | Allows single path component `[A-Za-z0-9._-]`, len 1..=128, no leading `.`/`-`, no `..`. |
| `stage_artifact(directory, file_name, artifact, bytes)` | Verifies bytes, validates file name, creates dir, writes with `create_new(true)`, syncs. |
| `apply_staged(staged, target, backup)` | Replaces target atomically-ish via renames; keeps backup; restores old target if final rename fails. |
| `is_package_managed_path(target)` | Heuristic refusal for system/package-manager/installer-owned locations. |
| `apply_verified_update(artifact, bytes, target, backup)` | Full local install: refuse package-managed/existing backup, verify bytes, stage temp file next to target, copy Unix mode bits, apply staged, cleanup temp on failure. |
| `rollback(target, backup)` | Restores backup; moves failing target aside as `*.rollback-failed` during swap. |
| `discard_backup(backup)` | Removes backup; missing backup is OK. |

## 3. Signed envelope and manifest format

The envelope is JSON:

```json
{
  "payload": "<base64 of manifest JSON bytes>",
  "signature": "<base64 Ed25519 signature over decoded payload bytes>"
}
```

The signature covers the exact decoded payload bytes (no canonicalization). Manifest payload (schema 1) example with real field names:

```json
{
  "schema": 1,
  "version": "0.2.0",
  "channel": "stable",
  "published_at": "2026-12-28T00:00:00Z",
  "notes": "Release notes",
  "notes_url": "https://example.com/releases/v0.2.0",
  "min_supported_version": "0.1.0",
  "mandatory": false,
  "artifacts": [
    {
      "platform": "linux",
      "arch": "x86_64",
      "url": "https://github.com/.../subtitle-edit-linux-x64.tar.gz",
      "sha256": "<64 lowercase hex chars>",
      "size": 123456,
      "archive": "tar.gz"
    }
  ]
}
```

Observed serialized names:
- `channel`: `stable` | `beta` | `nightly`
- `platform`: `linux` | `windows` | `macos`
- `arch`: `x86_64` | `aarch64`

## 4. Signing and verification model

- Algorithm: Ed25519 via `ring`.
- Trust anchor: base64 32-byte public key supplied by caller (`verify_manifest`, `trust_anchor_fingerprint`). The desktop stores it in `Preferences.update_trust_anchor` (user-editable).
- Private key: never embedded in repo; `sign_envelope` / `generate_key_pair` are tooling helpers that take/generate keys outside application state.
- Verification checks: envelope size, base64 decoding, signature length/value, schema, semver, channel/target selection rules, HTTPS URLs, digest shape, artifact size.
- Not present: key rotation metadata, manifest expiry/freshness signature timestamp enforcement, transparency log.

## 5. Check -> download -> verify -> stage -> apply -> rollback

1. **Check** (`DesktopApp::start_update_check`): refuse if offline/busy; validate URL and trust anchor; detect current platform/arch; fetch manifest bytes over HTTPS (`fetch_manifest_bytes`); `verify_manifest`; `check_for_update` against current `CARGO_PKG_VERSION` and selected channel.
2. **Download** (`DesktopApp::download_update`): refuse if offline/busy/no offer; validate artifact URL; resolve `current_exe` and backup path (`<name>.previous`); fetch artifact bytes bounded by declared size (`fetch_artifact_bytes`) with progress counter.
3. **Verify + stage + apply** (`updater::apply_verified_update`): re-verify artifact bytes, refuse package-managed target or existing backup, stage temp file beside target (`subtitle-edit-update-<pid>.tmp`), copy Unix mode bits, atomically replace target and keep backup.
4. **UI result**: success stores backup path, clears offer, sets restart hint/status; failure surfaces error.
5. **Rollback** (`DesktopApp::rollback_update` -> `updater::rollback`): manual user action; restores backup over current target. No automatic post-launch health check.
6. **Backup discard**: `updater::discard_backup` exists but desktop does not call it in the inspected code paths.

### Package-managed guard

`apply_verified_update` refuses targets under common managed locations: `/usr/bin/`, `/usr/sbin/`, `/usr/lib/`, `/usr/libexec/`, `/snap/`, `/nix/store/`, paths containing `/Program Files/` (case-insensitive normalized), and macOS app bundle paths containing `/Applications/` and `.app/Contents/`. The error tells users to use the system package manager or platform installer.

## 6. Desktop update center behavior

Observed UI/state behavior (`apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs`):

- **Entry points / actions**: `ToggleUpdateCenter`, `UpdateUrlChanged`, `UpdateTrustAnchorChanged`, `UpdateChannelPicked`, `CheckForUpdate`, `DownloadUpdate`, `RollbackUpdate`, `RemindUpdateLater`, periodic `PeriodicUpdateCheck`, progress tick `UpdateProgressTick`.
- **Configuration fields** (persisted in preferences): `update_manifest_url`, `update_channel` (parsed to `updater::Channel`, default stable), `update_trust_anchor`.
- **Check now**: validates inputs, fetches/verifies manifest, shows available/up-to-date/error state.
- **Periodic check**: every 6 hours (`Duration::from_secs(6 * 60 * 60)`) when update center is not open, no update is busy, offline mode is off, and URL+trust anchor are both non-empty.
- **Progress**: shared atomic counters/phase (`UPDATE_PHASE_DOWNLOAD` / `UPDATE_PHASE_INSTALL`), periodic UI refresh; status includes download percent and verifying/installing text.
- **Install/Rollback**: install available only when offer exists and not busy/offline; rollback available when backup exists.
- **Remind later**: clears current offer (`update_available.take()`), sets reminded status; session-only (not persisted).
- **Session history**: in-memory `update_history`, capped to 8 entries (`UPDATE_HISTORY_CAP`), newest retained.
- **Badge/state**: `has_update_available()` drives update badge; update center is a right-side panel (`show_update_center`).
- **Localization**: EN/AR keys exist for update center labels/status/errors (`update.*`).

## 7. Offline mode and network boundary

- Global offline gate defaults on (`Preferences.offline_mode` default true) and is surfaced in UI.
- Update operations refuse while offline (`update.offline_refused`) or while busy.
- Desktop HTTP client is HTTPS-only (`https_only(true)`), redirect-limited (`Policy::limited(3)`), timeout-bounded (60s request, 10s connect).
- Manifest/artifact reads are size-bounded; response `Content-Length` is prechecked when present.

## 8. Release pipeline integration

Observed from `.github/workflows/release.yml` on disk:

- Triggers: tag `v*` push and manual `workflow_dispatch` with `dry_run` boolean default `true`.
- Permissions: top-level `contents: read`; release job elevates to `contents: write`, `id-token: write`, `attestations: write`.
- Build matrix packages Linux/Windows/macOS archives and platform installers/packages; SBOM job generates CycloneDX files.
- Release job collects artifacts, generates `SHA256SUMS`, validates artifacts/versions, runs dry-run signed manifest command:
  - `cargo run --locked -p updater --example release_dryrun -- --version $WORKSPACE_VERSION --artifact linux/x86_64=dist/subtitle-edit-linux-x64.tar.gz --artifact windows/x86_64=dist/subtitle-edit-windows-x64.zip --artifact macos/aarch64=dist/subtitle-edit-macos-arm64.tar.gz --artifact macos/x86_64=dist/subtitle-edit-macos-x64.tar.gz`
- Publishing/attestation are gated: provenance attestation runs only when `github.event.inputs.dry_run != 'true'`; GitHub Release publish runs only for tag refs.
- No workflow step creates tags. No real signing key is stored in workflow; dry-run uses ephemeral key inside example.

Local repo observation: `crates/updater/examples/release_dryrun.rs` exists.

## 9. Framework evaluation (requirements-fit, unverified live)

External options considered by name: **shipup**, **release-hub**, **surge**, **libupdate**.

A live comparison/compilation was **not** run in this environment (crates.io access blocked/unreliable for this task). No versions, URLs, feature matrices, or current maintenance claims are asserted.

| Option | Requirements-fit assessment (code/mission requirements only) | Decision |
|---|---|---|
| Native `crates/updater` | Matches current constraints: no network in crate, exact-byte Ed25519 signature verification, SHA-256+size checks, explicit HTTPS URL policy, bounded reads, atomic local install/rollback primitives, package-managed guard, offline-gated desktop flow, no embedded keys. Small API surface auditable in-repo. | Selected/implemented. |
| shipup / release-hub / surge / libupdate | Could not be verified live for current version, Rust/MSRV compatibility, security model, signature format, offline behavior, or package-managed install safeguards. Adopting without verification would add supply-chain and behavior risk. | Not adopted; revisit only with live source/license/API/security review. |

## 10. Known limitations and maintenance notes

- Trust anchor provisioning/rotation is manual; desktop accepts user-pasted base64 public key.
- Manifest URL is manual; no baked-in pinned feed.
- No automatic post-install health check or automatic rollback.
- `discard_backup` exists in crate but desktop does not call it; backup lifecycle is manual/implicit.
- Session update history and "remind later" are not persisted.
- Package-managed detection is heuristic (common paths only).
- Update applies to current executable path model; it does not install OS packages/store updates.
- OS code signing/notarization and independent external audit remain external blockers.
- Release workflow validates packaging and dry-run manifest generation; it does not publish a real signed update feed.

## 11. Verification record (2026-12-30)

- `crypto::verify` / `ring` Ed25519 path, manifest selection, artifact
  policy, staging, apply and rollback are covered by the crate's **15 unit
  tests**, all passing in the workspace run: `cargo test --workspace --locked
  --no-fail-fast` → **2990 passed, 0 failed, 0 ignored** (72 result lines;
  `crates/updater` 15, `subtitle-edit-desktop` 355).
- `cargo run --locked -p updater --example release_dryrun -- …` with four
  dummy artifacts printed PASS: a 2042-byte signed envelope verified with the
  ephemeral key, all four targets offered 0.0.1→0.1.0, each artifact's
  SHA-256 and size matched, tampered bytes were rejected, and the envelope
  was rejected under a different trust anchor. This is an in-memory dry run
  with dummy payloads, not a live feed download or relaunch.
- `.github/workflows/release.yml` parses as YAML; the release job's toolchain
  is pinned to Rust 1.100.0 and the dry-run step invokes the example above.
  The hosted tagless dry run on mission commit `d1f36ab` (run `52870519156`)
  attempt 2 succeeded 6/6 on 2026-12-31; the `release` job's
  `Dry-run signed update manifest (ephemeral key, no publish)` and
  `Upload validation artifacts (dry run evidence)` steps succeeded while
  publish/attest were skipped by `dry_run=true`. Attempt 1 lost the macOS
  arm64 build job to GitHub hosted-runner capacity (0 steps) and was rerun.
  Details: `AUDIT/FINAL_TEST_EVIDENCE.md` §9.
- Supply chain: the crate's dependencies are `base64 0.22.1`, `hex 0.4.3`,
  `ring 0.17.14`, `semver 1.0.28`, `serde`, `serde_json`, `sha2 0.11.3`,
  `thiserror` (dev: `tempfile 3.27.0`); `cargo deny check` and `cargo audit`
  exit 0 on the locked workspace graph (5 pre-existing allowed warnings).
- Known limitations in §10 are unchanged and tracked as D-113..D-117 in
  `AUDIT/DEFECT_REGISTER.md`; `AUDIT/UPDATE_SECURITY_REVIEW.md` §8 records
  the updated verdict.
