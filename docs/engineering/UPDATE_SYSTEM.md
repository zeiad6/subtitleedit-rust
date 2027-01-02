# Update System

Status: engineering reference for the updater mission work on top of baseline `22ce4df` (written 2026-12-29; verified locally 2026-12-30 — see §11; updated 2026-12-31 for D-113..D-117 remediation — see §12; updated 2027-01-02 for D-121 raw-artifact remediation — see §14; commit and hosted-run evidence recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §9–§10 and §16). Sections 1–10 describe observed code/workflow behavior.

## 1. Overview

The update system is split into two layers:

- `crates/updater` — a small, no-network library that parses/verifies signed update manifests (including freshness/expiry and rotation metadata), validates/selects artifacts, verifies downloaded bytes, stages artifacts, applies/rolls back file replacements, and records/validates the pending-update launch marker.
- `apps/desktop` — the Iced desktop update center that owns network fetches, user configuration, offline gating, progress state, install/rollback actions, the post-update health window, and start-up pending-update recovery.

The updater crate performs **no network I/O**. The desktop fetches bytes, then passes them to the crate for verification and install decisions.

## 2. Crate API map (`crates/updater/src/lib.rs`)

### Constants

| Constant | Value | Meaning |
|---|---:|---|
| `SCHEMA_VERSION` | `1` | Only accepted manifest schema. |
| `MAX_MANIFEST_BYTES` | `262144` (256 KiB) | Max envelope size accepted/read. |
| `MAX_ARTIFACT_BYTES` | `536870912` (512 MiB) | Max artifact size accepted/read. |
| `MAX_SIGNATURE_BYTES` | `64` | Decoded Ed25519 signature size. |
| `MAX_MANIFEST_LIFETIME_SECS` | `31536000` (365 days) | Max allowed `expires_at - published_at`. |
| `DEFAULT_MANIFEST_LIFETIME_SECS` | `7776000` (90 days) | Release-tooling default manifest lifetime. |
| `MAX_CLOCK_SKEW_SECS` | `86400` (24 h) | Max tolerated future `published_at` vs local clock. |
| `MAX_PENDING_UPDATE_BYTES` | `4096` | Max pending-update marker read size. |
| `PENDING_UPDATE_SCHEMA` | `1` | Only accepted pending-update marker schema. |

### Core types

| Type | Purpose |
|---|---|
| `Channel` (`Stable`, `Beta`, `Nightly`) | Release channel; serde rename `snake_case`; parses case-insensitively (`parse`, `as_str`, `ALL`). |
| `Platform` (`Linux`, `Windows`, `Macos`) | Target OS; serde rename `snake_case`; `current()`, `parse()` (`macos`/`darwin` accepted), `as_str()`. |
| `Arch` (`X8664`, `Aarch64`) | Target CPU; serde renames `x86_64`, `aarch64`; `current()`, `parse()` (`amd64`/`arm64` accepted), `as_str()`. |
| `Artifact` | Manifest artifact: `platform`, `arch`, `url`, `sha256`, `size`, `archive` (reserved, default empty; a non-empty label or archive file suffix is refused by `validate_manifest` and `apply_verified_update`). Methods: `file_name()`, `has_valid_digest_shape()`. |
| `UpdateManifest` | Payload: `schema`, `version`, `channel`, `published_at` (default), `expires_at` (mandatory, non-empty after parsing), `key_id` (default empty), `next_trust_anchor` (default empty), `notes` (default), `notes_url` (default), `min_supported_version` (default; valid semver not newer than `version`), `mandatory` (default false), `artifacts`. Methods: `parsed_version()`, `artifact_for()`. |
| `VerifiedManifest` | Verified result: `manifest`, `payload_sha256`, `key_fingerprint`, `next_key_fingerprint` (set only when a valid `next_trust_anchor` differs from the signing key; surfaced for rotation diagnostics, never adopted). |
| `CheckOutcome` | `UpdateAvailable { version, artifact, mandatory }` or `UpToDate { version }`; `is_update_available()`. |
| `UpdateError` | Typed failures (manifest/signature/URL/size/digest/target/IO/package-managed/backup, plus `ManifestExpired`, `ManifestNotYetValid`, `ClientTooOld`, `PendingUpdateExists`, `InvalidPendingUpdate`). |
| `PendingUpdate` | Marker record: `schema`, `version`, `target` (path string), `backup` (path string), `installed_at_unix`, `launch_attempts` (default 0), `first_launch_at_unix` (default none). |
| `PendingUpdateLaunch` | Start-up classification: `None`, `Trial(PendingUpdate)`, `NeedsRollback(PendingUpdate)`. |

### Functions

| Function | Role |
|---|---|
| `trust_anchor_fingerprint(public_key_base64)` | Decodes 32-byte Ed25519 public key and returns SHA-256 hex fingerprint. |
| `verify_manifest(bytes, public_key_base64)` | Validates envelope size, decodes JSON/base64, verifies Ed25519 signature over exact payload bytes, parses/validates manifest, returns `VerifiedManifest`. |
| `sign_envelope(payload, pkcs8_der)` | Release-tooling helper: signs payload bytes with PKCS#8 Ed25519 key and returns pretty JSON envelope. |
| `generate_key_pair()` | Release-tooling/test helper: generates Ed25519 PKCS#8 key + base64 public key. |
| `validate_manifest(manifest)` | Enforces schema/version/artifact/URL/digest/size/target-uniqueness/min-supported rules (`min_supported_version` must be valid semver and not newer than the release `version`) and refuses archive artifacts (raw executables only). |
| `validate_artifact_url(url)` | Accepts only `https://` URLs with host, no whitespace/control chars, no embedded credentials. |
| `check_for_update(manifest, current_version, channel, platform, arch)` | Freshness check against the local clock, then [`check_for_update_at`]. |
| `check_for_update_at(manifest, current_version, channel, platform, arch, now_unix)` | Validates manifest, refuses `now >= expires_at` (`ManifestExpired`) and `now + MAX_CLOCK_SKEW_SECS < published_at` (`ManifestNotYetValid`), enforces channel match and semver comparison, refuses a client older than `min_supported_version` (`ClientTooOld`), selects the target artifact and carries `mandatory` in `CheckOutcome::UpdateAvailable`. |
| `parse_utc_timestamp` / `format_utc_timestamp` | Strict `YYYY-MM-DDTHH:MM:SSZ` UTC timestamp helpers. |
| `sha256_hex(bytes)` | Lowercase SHA-256 hex. |
| `verify_artifact_bytes(artifact, bytes)` | Enforces digest shape, exact size, max size, SHA-256 match. |
| `is_safe_file_name(name)` | Allows single path component `[A-Za-z0-9._-]`, len 1..=128, no leading `.`/`-`, no `..`. |
| `stage_artifact(directory, file_name, artifact, bytes)` | Verifies bytes, validates file name, creates dir, writes with `create_new(true)`, syncs. |
| `apply_staged(staged, target, backup)` | Replaces target atomically-ish via renames; keeps backup; restores old target if final rename fails. |
| `is_package_managed_path(target)` | Heuristic refusal for system/package-manager/installer-owned locations. |
| `apply_verified_update(artifact, bytes, target, backup)` | Full local install: refuse archive artifacts before touching files, refuse package-managed/existing backup, verify bytes, stage temp file next to target, copy Unix mode bits, apply staged, cleanup temp on failure. |
| `rollback(target, backup)` | Restores backup; moves failing target aside as `*.rollback-failed` during swap. |
| `discard_backup(backup)` | Removes backup; missing backup is OK. |
| `rollback_backup_path(target)` / `pending_update_path(target)` | Sibling paths `<name>.previous` and `<name>.pending-update`. |
| `write_pending_update[_at](target, version[, installed_at_unix])` | Creates the marker with `create_new` (refuses overwrite as `PendingUpdateExists`), records target/backup paths and `launch_attempts = 0`. |
| `read_pending_update(target)` | Bounded read, JSON parse and strict validation (schema, semver version, target/backup match, non-negative timestamps); missing marker returns `Ok(None)`. |
| `clear_pending_update(target)` | Removes the marker; missing marker is OK. |
| `begin_pending_update_launch[_at](target[, now_unix])` | Classifies start-up: no marker -> `None`; `launch_attempts == 0` -> rewrites atomically with `launch_attempts = 1` and `first_launch_at_unix = now` -> `Trial`; `launch_attempts >= 1` -> `NeedsRollback` without modifying the tree. |
| `confirm_pending_update(target)` | Healthy-launch confirmation: discards `<target>.previous` and clears the marker; returns `false` when no marker existed. |
| `rollback_pending_update(target)` | Restores `<target>.previous` over `target` via [`rollback`] and clears the marker; no marker is a no-op. |
| `install_verified_update(artifact, bytes, target, version)` | Refuses an existing marker (`PendingUpdateExists`), runs [`apply_verified_update`], writes the pending marker, and rolls the install back (removing the marker) if writing the marker fails. Returns the backup path. |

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
  "expires_at": "2027-03-28T00:00:00Z",
  "key_id": "release-2026q4",
  "next_trust_anchor": "<optional base64 32-byte Ed25519 public key>",
  "notes": "Release notes",
  "notes_url": "https://example.com/releases/v0.2.0",
  "min_supported_version": "0.1.0",
  "mandatory": false,
  "artifacts": [
    {
      "platform": "linux",
      "arch": "x86_64",
      "url": "https://github.com/.../subtitle-edit-desktop-linux-x64",
      "sha256": "<64 lowercase hex chars>",
      "size": 123456,
      "archive": ""
    }
  ]
}
```

Observed serialized names:
- `channel`: `stable` | `beta` | `nightly`
- `platform`: `linux` | `windows` | `macos`
- `arch`: `x86_64` | `aarch64`
- `published_at`/`expires_at`: strict `YYYY-MM-DDTHH:MM:SSZ`; `expires_at` must be after `published_at` and within `MAX_MANIFEST_LIFETIME_SECS`
- `key_id`: optional rotation-diagnostic label, `1..=64` characters of `[A-Za-z0-9._-]` (empty allowed)
- `next_trust_anchor`: optional base64 32-byte Ed25519 public key, must differ from the signing key

## 4. Signing and verification model

- Algorithm: Ed25519 via `ring`.
- Trust anchor: base64 32-byte public key supplied by caller (`verify_manifest`, `trust_anchor_fingerprint`). The desktop stores it in `Preferences.update_trust_anchor` (user-editable).
- Private key: never embedded in repo; `sign_envelope` / `generate_key_pair` are tooling helpers that take/generate keys outside application state.
- Verification checks: envelope size, base64 decoding, signature length/value, schema, semver, channel/target selection rules, HTTPS URLs, digest shape, artifact size, mandatory strict UTC `published_at`/`expires_at` (expiry after publish, lifetime <= 365 days), optional `key_id` shape, optional `next_trust_anchor` (32-byte base64 key, different from the signing key).
- Freshness at check time (`check_for_update[_at]`): refuses `now >= expires_at` as `ManifestExpired` and `published_at` more than 24 h in the local future as `ManifestNotYetValid`.
- Client policy at check time: a release is offered only when it is newer than the running client and the client is at or above the manifest's `min_supported_version` (when declared). A client below the floor gets `ClientTooOld` instead of a direct update and is told to install the latest release manually. `validate_manifest` rejects a floor newer than the release version. `mandatory` is carried into `CheckOutcome::UpdateAvailable` and cannot be postponed in the update center.
- Rotation metadata is diagnostic only: `VerifiedManifest.next_key_fingerprint` is surfaced when a valid next anchor is present, but the envelope is still verified only by the configured trust anchor; the next anchor is never adopted automatically.
- Not present: transparency log, pinned production feed/anchor, automated key-rotation workflow.

## 5. Check -> download -> verify -> stage -> apply -> rollback

1. **Check** (`DesktopApp::start_update_check`): refuse if offline/busy; validate URL and trust anchor; detect current platform/arch; fetch manifest bytes over HTTPS (`fetch_manifest_bytes`); `verify_manifest`; `check_for_update` (expiry/clock-skew and `min_supported_version` policy against current time) against current `CARGO_PKG_VERSION` and selected channel; the returned `mandatory` flag is stored on the offer.
2. **Download** (`DesktopApp::download_update`): refuse if offline/busy/no offer; validate artifact URL; fetch artifact bytes bounded by declared size (`fetch_artifact_bytes`) with progress counter; resolve `current_exe` on the blocking worker.
3. **Verify + stage + apply + marker** (`updater::install_verified_update`): refuses an existing pending marker, then `apply_verified_update` refuses archive artifacts (non-empty `archive` label or `.tar.gz`/`.zip`/`.tar`/`.7z`/etc. URL or file-name suffix) before touching any file, re-verifies artifact bytes, refuses package-managed target or existing backup, stages temp file beside target (`subtitle-edit-update-<pid>.tmp`), copies Unix mode bits, atomically replaces target and keeps `<name>.previous`, then writes the `<name>.pending-update` marker; if the marker write fails the replacement is rolled back and the marker removed. Returns the backup path.
4. **UI result**: success stores the backup path, clears the offer, sets restart hint/status; failure surfaces a localized error (D-115).
5. **Start-up classification** (`main.rs` -> `updater::begin_pending_update_launch(current_exe)`):
   - no marker -> normal boot;
   - marker with `launch_attempts == 0` -> atomically rewritten with `launch_attempts = 1` and `first_launch_at_unix`, returned as `Trial`; the app adopts the trial and starts a health window;
   - marker with `launch_attempts >= 1` -> `NeedsRollback`; `rollback_and_relaunch` calls `rollback_pending_update` (restores backup, clears marker) and spawns the restored binary with the original arguments, then exits. If rollback or spawn fails the current process keeps running degraded and prints a diagnostic to stderr.
6. **Health confirmation** (`DesktopApp::adopt_pending_update_launch`, `UpdateHealthTick`): the app polls once per second while a trial is pending; after `UPDATE_HEALTH_WINDOW` (30 s) it calls `confirm_pending_update` (discard backup, clear marker), records a confirmed-history entry, and stops polling. A failure is shown through the localized `update.health_error` wrapper and retried after `UPDATE_HEALTH_RETRY_INTERVAL` (60 s).
7. **Manual rollback** (`DesktopApp::rollback_update`): restores `rollback` over current target and clears the pending marker; also clears the in-memory health state.
8. **Residual limit**: a binary that crashes or is killed before `main` runs cannot be recovered by the marker alone — there is no external watchdog/launcher. An operator launches the app again; the next `main` start sees `launch_attempts >= 1` and rolls back/relaunches.

### Package-managed guard

`apply_verified_update` refuses targets under common managed locations: `/usr/bin/`, `/usr/sbin/`, `/usr/lib/`, `/usr/libexec/`, `/snap/`, `/nix/store/`, paths containing `/Program Files/` (case-insensitive normalized), and macOS app bundle paths containing `/Applications/` and `.app/Contents/`. The error tells users to use the system package manager or platform installer.

## 6. Desktop update center behavior

Observed UI/state behavior (`apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs`):

- **Entry points / actions**: `ToggleUpdateCenter`, `UpdateUrlChanged`, `UpdateTrustAnchorChanged`, `UpdateChannelPicked`, `CheckForUpdate`, `DownloadUpdate`, `RollbackUpdate`, `RemindUpdateLater`, periodic `PeriodicUpdateCheck`, progress tick `UpdateProgressTick`, health tick `UpdateHealthTick`.
- **Configuration fields** (persisted in preferences): `update_manifest_url`, `update_channel` (parsed to `updater::Channel`, default stable), `update_trust_anchor`.
- **Check now**: validates inputs, fetches/verifies manifest, shows available/up-to-date/error state.
- **Periodic check**: every 6 hours (`Duration::from_secs(6 * 60 * 60)`) when update center is not open, no update is busy, offline mode is off, and URL+trust anchor are both non-empty.
- **Progress**: shared atomic counters/phase (`UPDATE_PHASE_DOWNLOAD` / `UPDATE_PHASE_INSTALL`), periodic UI refresh; status includes download percent and verifying/installing text.
- **Install/Rollback**: install available only when offer exists and not busy/offline; rollback available when a backup path is known (including a trial launch adopted at start-up).
- **Pending trial**: a `Trial` start-up sets status `update.health_trial`, shows `update.health_hint`, and enables the rollback action until the health confirmation succeeds.
- **Remind later**: clears a non-mandatory current offer (`update_available.take()`), sets reminded status; session-only (not persisted). A mandatory offer is kept, the handler sets `update.mandatory_required`, and the panel omits the button.
- **Mandatory updates**: `UpdateOffer` carries `mandatory`; check completion uses `update.available_mandatory` / `update.history_available_mandatory`, the panel shows an `update.mandatory_notice` warning callout, and the collapsed badge label uses `update.badge_mandatory` (warning style).
- **Minimum supported client**: `UpdateError::ClientTooOld` maps to `UpdateProblem::ClientTooOld` and the localized `update.error.client_too_old` message; no offer or download is produced and the user is told to install the release manually.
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
- Build matrix packages Linux x64 and Windows x64 portable archives, platform packages and the **raw desktop executables** (`subtitle-edit-desktop-linux-x64`, `subtitle-edit-desktop-windows-x64.exe`) that the signed update manifest lists; portable archives stay manual downloads and are never update artifacts. The release validation job checks the raw binaries are ELF/PE executables and byte-identical to the archive members, and runs the raw Linux binary's `--version`. macOS packages are intentionally not built (owner decision, 2026-12-31; macOS still compiles/tests in `ci.yml`). SBOM job generates CycloneDX files.
- Cloud emulator jobs run after the build: `emulator-windows` verifies the Windows portable zip and NSIS installer under Wine (`scripts/verify_windows_wine.sh`), and `emulator-linux` installs the `.deb` in a clean `ubuntu:26.04` container and the `.rpm` in a clean `fedora:44` container. The Linux binaries are built on Ubuntu 26.04 and require glibc 2.43 or newer (D-120).
- Release job collects artifacts, generates `SHA256SUMS`, validates artifacts/versions, then runs the project signing/verification step (`scripts/release_sign.sh` when the owner policy and secrets are present; otherwise tagless dry runs call `scripts/release_verify.sh --allow-unsigned` and label artifacts `UNSIGNED`; a tag run fails closed). `scripts/release_signing_selftest.sh` proves the tooling with throwaway keys first.
- The dry-run manifest step still runs with an ephemeral key inside the example after signing/verification:
  - `cargo run --locked -p updater --example release_dryrun -- --version $WORKSPACE_VERSION --artifact linux/x86_64=dist/subtitle-edit-desktop-linux-x64 --artifact windows/x86_64=dist/subtitle-edit-desktop-windows-x64.exe` (`release_dryrun` refuses archive paths; `release_sign.sh` builds the same mapping)
- Publishing/attestation are gated: provenance attestation runs only when `github.event.inputs.dry_run != 'true'`; GitHub Release publish runs only for tag refs.
- No workflow step creates tags. No private signing key is stored in the workflow or repository: owner secrets (`RELEASE_GPG_PRIVATE_KEY`, optional `RELEASE_GPG_PASSPHRASE`, `RELEASE_MANIFEST_SIGNING_KEY_BASE64`) are owner-provisioned; dry run uses an ephemeral key inside the example.

Local repo observation: `crates/updater/examples/release_dryrun.rs` exists.

## 9. Framework evaluation (requirements-fit, unverified live)

External options considered by name: **shipup**, **release-hub**, **surge**, **libupdate**.

A live comparison/compilation was **not** run in this environment (crates.io access blocked/unreliable for this task). No versions, URLs, feature matrices, or current maintenance claims are asserted.

| Option | Requirements-fit assessment (code/mission requirements only) | Decision |
|---|---|---|
| Native `crates/updater` | Matches current constraints: no network in crate, exact-byte Ed25519 signature verification, SHA-256+size checks, explicit HTTPS URL policy, bounded reads, atomic local install/rollback primitives, package-managed guard, offline-gated desktop flow, no embedded keys. Small API surface auditable in-repo. | Selected/implemented. |
| shipup / release-hub / surge / libupdate | Could not be verified live for current version, Rust/MSRV compatibility, security model, signature format, offline behavior, or package-managed install safeguards. Adopting without verification would add supply-chain and behavior risk. | Not adopted; revisit only with live source/license/API/security review. |

## 10. Known limitations and maintenance notes

- Trust anchor provisioning is manual; desktop accepts user-pasted base64 public key. `next_trust_anchor`/`key_id` are validated and surfaced (`next_key_fingerprint`) but rotation is not automated and the next anchor is not adopted.
- Manifest URL is manual; no baked-in pinned production feed or trust anchor.
- Post-install health check and automatic rollback cover a process that reaches `main`, fails to confirm within 30 s, and is started again; a binary that never reaches `main`, or whose restored binary cannot be spawned, is not recovered by an external watchdog (start-up prints a diagnostic and continues degraded).
- Pending marker fields are not covered by a signature; they are local state in the user-writable executable directory, validated against the active executable path and bounded in size (4096 bytes).
- Session update history and "remind later" are not persisted (so a mandatory offer reappears after restart and survives dismissal within the session, but is not enforced across launches by a separate daemon).
- Minimum-supported and mandatory policy are enforced for direct in-app updates from a verified manifest; the desktop manifest URL/trust anchor remain user-configured until owner provisioning (D-122), and the `ClientTooOld` path tells the user to install manually because the manifest has no dedicated download-page field.
- Package-managed detection is heuristic (common paths only).
- Update applies to current executable path model; it does not install OS packages/store updates. It installs downloaded **raw executable bytes** verbatim over `current_exe()` and does not extract archives; a manifest artifact with a non-empty `archive` label or an archive file-name suffix is refused by `validate_manifest` and `apply_verified_update` (D-121). Portable `.tar.gz`/`.zip` archives remain manual-download assets and are not feed artifacts.
- OS code signing/notarization and independent external audit remain external blockers (D-019).
- Release workflow validates packaging and dry-run manifest generation; it does not publish a real signed update feed. Project-owned signing is fail-closed and unprovisioned (empty policy), so tagless dry runs report `UNSIGNED` and tag runs would fail until the owner provisions keys/secrets.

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

## 12. Remediation record — 2026-12-31 (D-113..D-117)

- **D-117 (manifest freshness and rotation metadata):** `UpdateManifest` gained `expires_at` (mandatory), `key_id` and `next_trust_anchor`; `validate_manifest` enforces strict UTC timestamps, `expires_at > published_at`, a 365-day maximum lifetime, the optional `key_id` shape and a valid 32-byte base64 `next_trust_anchor` that differs from the signing key. `check_for_update_at` refuses expired (`ManifestExpired`) and >24 h future-dated (`ManifestNotYetValid`) manifests; `VerifiedManifest.next_key_fingerprint` surfaces a valid next anchor without adopting it. `release_dryrun` defaults to `published_at = now`, `expires_at = published_at + 90 days` and accepts `--expires-at`, `--key-id`, `--next-trust-anchor`.
- **D-116 (pending-update health check and auto-rollback):** `install_verified_update` writes a `<target>.pending-update` marker after a verified replace; `begin_pending_update_launch` counts the first launch as `Trial` and a second unconfirmed launch as `NeedsRollback`; `confirm_pending_update` discards the backup and clears the marker; `rollback_pending_update` restores the backup and clears the marker. `main.rs` classifies at start-up and rolls back + relaunches the restored binary with the original arguments when needed; `DesktopApp` adopts a trial, polls a 30 s health window, confirms, and retries a failed confirmation after 60 s with localized errors. Manual rollback clears the marker too.
- **D-113/D-114/D-115:** spell-check token-boundary change-all, typed/localized spell errors, and typed/localized updater errors; all new strings are in EN and AR catalogues.
- **Residual limits (unchanged verdict for the release goal):** no pinned production feed/anchor, no automated rotation workflow, no transparency log, no external watchdog for binaries that never reach `main`, and no live signed-feed GUI upgrade/relaunch test on Windows/macOS or a Linux desktop session. The Linux `main.rs` start-up path and restored-binary relaunch are covered by unit tests using script fixtures; the desktop app's trial/confirmation logic is covered by `app.rs` tests with a temporary target directory. Verification counts are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §10 and defect statuses in `AUDIT/DEFECT_REGISTER.md`.

## 14. Raw-artifact remediation and updater audit — 2027-01-02 (D-121..D-126)

- **D-121 (F-01, FIXED locally):** the audit found the release manifest listed portable archives (`subtitle-edit-linux-x64.tar.gz`, `subtitle-edit-windows-x64.zip`) while the desktop passes downloaded bytes to `install_verified_update` → `apply_verified_update` → rename over `current_exe()` with no extraction. A real signed update would have overwritten the executable with an archive and bricked the binary before `main` (so the pending-update marker rollback could not run). Remediation:
  - `crates/updater/src/lib.rs`: `ensure_raw_executable_artifact` refuses a non-empty `archive` label, or a URL/file-name ending in `.tar.gz`, `.tgz`, `.tar.xz`, `.txz`, `.tar.bz2`, `.tbz2`, `.tar`, `.zip`, `.7z`, `.rar`, `.dmg`, `.deb` or `.rpm`. It runs in `validate_manifest` (so `verify_manifest`, `check_for_update` and `verify_update_manifest` reject such manifests) and at the top of `apply_verified_update` before any file touch. New test `archive_artifacts_are_rejected_before_any_file_is_touched` proves the target, backup and temp paths are untouched; fixture URLs/labels were changed to raw names. Updater tests: 23 passed, 0 failed, 0 ignored.
  - `.github/workflows/release.yml`: build matrix stages the raw desktop binary (`cp target/release/subtitle-edit-desktop* ...`) and uploads it with the portable archive; the release validation requires the raw files, checks ELF/PE magic, `cmp`s each against the portable archive member, and runs the raw Linux binary's `--version`; the ephemeral manifest dry run lists the raw files.
  - `scripts/release_sign.sh`: manifest artifact mapping changed from `ARCHIVE_NAMES` to `UPDATE_BINARY_NAMES` (`subtitle-edit-desktop-linux-x64`, `subtitle-edit-desktop-windows-x64.exe`); `scripts/release_signing_selftest.sh` fixtures/`SHA256SUMS` include the raw files alongside the portable archives, packages and detached signatures.
  - `crates/updater/examples/release_dryrun.rs`: describes raw executables, refuses archive paths with an explicit error, and writes `archive: ""`; desktop update test fixtures use raw artifact URLs and empty labels; `packaging/README.md` and this document describe the raw-artifact contract.
- **D-122 (F-02, owner-blocked):** no pinned production feed/trust anchor; desktop defaults empty and fails closed; preference still lets users paste URL + anchor; policy public fields empty (`D-117` continues).
- **D-123 (F-03 cluster, PARTIAL/OPEN):** (a) a non-starting binary has no external watchdog (`D-116` residual); (b) a healthy update quit inside the 30 s health window is auto-rolled back on the next launch; (c) no single-instance lock, so concurrent launches can race rollback; (d) a crash between the two renames or before the marker write can leave an unrecoverable state; (e) the health check is liveness-only.
- **D-124 (F-04/F-05/F-09, PARTIAL):** update download has no cancel/resume and buffers up to 512 MiB in memory in the desktop request path; stale generation drops the UI callback while the install still commits; package-managed heuristic misses `/usr/local`, `/opt`, `~/.local`, Linuxbrew and per-user Windows, and NSIS installs per-machine under `Program Files` with no installer handoff. The `mandatory`/`min_supported_version` policy gap was fixed on 2027-01-02: `validate_manifest` rejects a floor newer than the release, `check_for_update_at` returns `ClientTooOld` below the floor, `CheckOutcome::UpdateAvailable` carries `mandatory`, and the desktop refuses to postpone mandatory offers and localizes the floor error (EN/AR).
- **D-125 (F-06, owner-blocked):** no Authenticode/notarization; Windows verifier asserts `NotSigned`; macOS packages are not built; no tags/releases (`D-019`, `D-033`, `D-118`).
- **D-126 (F-07/F-08, OPEN):** updater tests lack a loopback/mock HTTP feed, real-archive end-to-end case, pinned-key vector, network-interruption/rename-failure cases, explicit downgrade test and real Windows process test; workflow has no visible environment approval/tag protection or reproducible-build comparison; `security.yml` gitleaks is not PR-triggered.
- **Verification:** local updater tests 23 passed; `cargo clippy -p updater --all-targets --locked --offline -- -D warnings` PASS; `scripts/release_signing_selftest.sh` local PASS (see `AUDIT/FINAL_TEST_EVIDENCE.md` §17); hosted dry run pending push. No tag, release, signed feed or publish was performed.

## 13. Project-owned release signing and cloud emulator checks — 2026-12-31

- **Public trust policy** (`packaging/keys/release-signing-policy.env`): pinned OpenPGP fingerprint, Ed25519 manifest trust anchor and key id. Public fields are empty until the owner provisions keys; `packaging/keys/README.md` documents the owner secrets and rotation. No private key is committed.
- **Signing** (`scripts/release_sign.sh`): imports the owner OpenPGP key into a temporary `GNUPGHOME`, embeds a `debsigs` origin signature in each `.deb`, signs each `.rpm` with `rpmsign`, regenerates `SHA256SUMS` over the signed artifacts (excluding `SHA256SUMS.asc` and the manifest), writes detached `SHA256SUMS.asc`, signs the update manifest with the owner Ed25519 PKCS#8 key via `release_dryrun --signing-key-file --trust-anchor --output`, then self-verifies. It never touches network/publish.
- **Verification** (`scripts/release_verify.sh`, `verify_update_manifest` example): fail-closed checks of `SHA256SUMS` coverage/bytes, detached `SHA256SUMS.asc` by the pinned primary fingerprint, `.deb` `_gpgorigin` over the reconstructed signed stream (`ar p deb debian-binary <control.tar.*> <data.tar.*>`), `.rpm` `rpmkeys --checksig` with the pinned fingerprint, and the manifest envelope + artifact bytes against the pinned Ed25519 anchor. `--allow-unsigned` exists only for a tagless dry run with an empty policy and prints `UNSIGNED`.
- **Key helpers**: `crates/updater/examples/manifest_keygen.rs` (writes a mode-600 base64 PKCS#8 Ed25519 key without overwriting) and `verify_update_manifest.rs` (standalone envelope/artifact verification); `public_key_from_pkcs8` in `crates/updater` with a unit test.
- **Proof**: `scripts/release_signing_selftest.sh` builds throwaway `.deb`/`.rpm`/archives with temporary keys, signs/verifies, and confirms rejection of unsigned artifacts, tampered `.deb`/`.rpm`/`SHA256SUMS.asc`/manifest, and wrong pinned/public keys (including a passphrase-protected OpenPGP key path). Local updater tests: 22 passed, 0 failed, 0 ignored.
- **Cloud emulator scope**: Linux container installs prove clean-distro installation and binary/entry/icon presence; Wine proves the Windows archive/installer non-GUI paths. Neither replaces native Windows GUI behaviour, Authenticode or a real Windows host; those remain D-019/D-022. No release packages are built on the development host; release artifacts are built only by GitHub Actions.

## 15. Client policy enforcement — 2027-01-02 (D-124 policy part)

- **Manifest validation:** `min_supported_version` must be valid semver and must not be newer than the release `version`; a self-inconsistent manifest is refused by `validate_manifest`.
- **Check outcome:** a newer release is offered only to clients at or above any declared `min_supported_version`; older clients get `UpdateError::ClientTooOld { current, min_supported }`. `CheckOutcome::UpdateAvailable` now carries `mandatory: bool` from the manifest.
- **Desktop:** `UpdateOffer.mandatory` drives `update.available_mandatory`, `update.badge_mandatory`, `update.mandatory_notice` and `update.history_available_mandatory`; `RemindUpdateLater` keeps a mandatory offer and sets `update.mandatory_required`; `UpdateProblem::ClientTooOld` is mapped and localized through `update.error.client_too_old` in English and Arabic.
- **Release tooling:** `release_dryrun` reports `mandatory update available` for mandatory manifests and fails verification when `--current` is below the declared floor.
- **Tests added:** updater `mandatory_flag_and_min_supported_version_are_enforced`; desktop `mandatory_updates_cannot_be_postponed_and_client_floor_is_localized`; existing EN/AR catalogue parity and placeholder-parity tests cover the new locale keys.
- **Remaining D-124 scope:** download cancellation/resume and streaming instead of the 512 MiB in-memory buffer, stale-generation install race, and package-managed detection/installer handoff.

## 16. Streaming download, cancellation, pause/resume, memory budget and package handoff - 2027-01-02 (D-124)

The legacy 512 MiB ceiling was a whole-artifact in-memory buffering limit,
not a streaming requirement. The download path now streams every artifact to
a `.part` file with incremental SHA-256 and bounded buffers; the artifact
sanity limit is separate from memory use.

- **Resource limits (`crates/updater/src/download.rs`):**
  - `ResourceLimits { max_artifact_bytes, io_buffer_bytes, memory_budget_bytes }`
    with `validate()`: `max_artifact_bytes` in `1..=MAX_ARTIFACT_BYTES`
    (`MAX_ARTIFACT_BYTES = 2 GiB`), `io_buffer_bytes` in
    `4 KiB..=1 MiB`, `memory_budget_bytes >= io_buffer_bytes`.
  - `UPDATE_MEMORY_BUDGET_BYTES = 8 MiB` per update operation,
    `DOWNLOAD_BUFFER_BYTES = 64 KiB` streaming buffer, plus a 64 KiB bounded
    verification buffer (`verify_file_against_artifact_with_limits`).
  - Extraction memory is 0: the updater never extracts archives; archive
    labels and archive-style URLs/file names are rejected.
  - `sha256_file_hex`, `verify_file_against_artifact`, examples
    `verify_update_manifest.rs`, `release_dryrun.rs`, `feed_generator.rs`
    and `trust_root_tool.rs` hash/verify in bounded chunks.
- **Streaming stress evidence (`crates/updater/tests/streaming_stress.rs`):**
  - Fast 8 MiB non-ignored test runs in every workspace suite; asserts peak
    RSS stays within the budget and the artifact can be installed.
  - Heavy 576 MiB test is `#[ignore]`d for normal suites and run in the
    dedicated `updater-stress` CI job in `--release`. Local Windows release
    measurement: 576 MiB written, finished, verified and cleaned in 5.73 s;
    peak RSS delta 136 KiB (baseline 5972 KiB, current 6064 KiB); buffer use
    128 KiB; extraction memory 0; write 850.3 MiB/s; verify 1120.8 MiB/s;
    cleanup 0.082 s. OS peak-RSS is measured without a custom global
    allocator (workspace `unsafe_code = "forbid"`).
- **Cancellation (`CancellationToken` + `UpdateStateMachine`):** cooperative
  checks run before manifest retrieval, during streaming download (each
  chunk), verification, staging, install precheck and health polling.
  `UpdateError::Cancelled`/`CancelledDeferred` are distinct idempotent
  outcomes; cancellation removes incomplete `.part`/metadata safely, closes
  the network response/stream, and preserves the current installation.
  Cancellation requested while the non-interruptible atomic replace is in
  progress is deferred (`cancelled_deferred`) and applied at the next safe
  checkpoint instead of corrupting the swap.
- **Pause/resume (`DownloadWriter`, `DownloadMetadata` schema 1):** the
  desktop streams `reqwest` bytes into `DownloadWriter` (resume-aware) and
  sends HTTP `Range` + `If-Range` with the persisted `ETag` or
  `Last-Modified`. Metadata records URL, version, artifact identity
  (SHA-256/size), platform/arch, validator, downloaded bytes and timestamp;
  `load_download_metadata` validates it strictly (size cap 16 KiB, schema,
  exact artifact match, on-disk partial length, plausible validators). If
  the server ignores or rejects Range, reports a mismatched total/length,
  the validator changed, or the partial is corrupt, the client discards and
  safely restarts from zero rather than faking a resume. Cancel removes the
  partial and metadata and allows a clean restart.
- **Generation-safe state machine (`crates/updater/src/state.rs`):**
  `UpdateStateMachine` holds `state`, `generation`, active operation and
  cancellation; explicit transitions cover check/download/pause/resume/
  install/confirm/rollback/fail/cancel. `begin` admits one operation at a
  time and increments `generation`; every late result is checked with
  `is_current(generation)` so stale generations cannot mutate state or
  install. Invalid outcomes leave the active operation intact. Deterministic
  concurrency/cancellation unit tests include
  `full_check_pause_resume_install_and_rollback_lifecycle`,
  `stale_generations_are_rejected_without_mutating_state`,
  `cancellation_only_applies_to_an_active_operation_and_can_be_retried`,
  `invalid_outcomes_leave_the_operation_active`,
  `trial_health_transitions_are_explicit` and
  `concurrent_begins_admit_exactly_one_operation`.
- **Package-manager detection and handoff (`crates/updater/src/package.rs`):**
  `detect_package_manager[_with]` explicitly detects apt/dpkg, dnf/yum/rpm,
  pacman, flatpak, snap, Homebrew/Linuxbrew, macOS app bundles, Windows NSIS
  per-machine/per-user installer trees and container/package-managed
  locations (including `/usr`, `/usr/local`, `/opt`, `~/.local`, `/snap`,
  `/var/lib/flatpak`, Homebrew prefixes and Windows Program Files/NSIS
  uninstall registry markers) using path and `/etc/os-release` signals.
  `PackageHandoff` gives the explicit package-manager command/handoff for
  each detected manager; `install_transactional` fails closed with
  `UpdateError::PackageManaged` instead of overwriting managed files.
  Portable user-directory installs with writable parent and sufficient disk
  space proceed transactionally with rollback. `package.rs` unit tests cover
  every managed family and the handoff guidance; transaction tests cover the
  `PackageManaged` refusal at install time.
- **Desktop integration (`apps/desktop/src/update_task.rs`, `app.rs`):**
  update work runs off the UI thread with generation-tagged messages; the UI
  exposes pause/resume/cancel/retry and renders localized status/error
  strings (EN/AR). The existing offline/network gate remains intact; the
  production client uses `reqwest` with rustls and HTTPS-only validation.

## 17. Transactional install, recovery, health checks and diagnostics - 2027-01-02 (D-123)

Implemented in `crates/updater/src/transaction.rs`:

- **Atomic persistent journal (`UpdateJournal`, schema 1, max 16 KiB):**
  records target, version, artifact hash/size, generation, phase, timestamps
  and up to 32 bounded transitions (`MAX_JOURNAL_TRANSITIONS`); writes are
  atomic (temp + rename) and validated on read. Phases cover
  planned/staging/staged/replacing/replaced/awaiting-health/committed/
  rolling-back/rolled-back/failed/cancelled. A rollback backup
  (`.previous`) is created and its digest recorded before replacement.
- **Single-install state machine and locks:** per-target update lock plus
  `acquire_instance_lock`; stale lock recovery is bounded/safe, concurrent
  installs fail closed (`LockHeld`), and `recover_interrupted_update` repairs
  crashes between renames or before marker creation using the journal.
- **Health checks (`verify_installed_update`, `run_binary_health_check`,
  `parse_health_report`):** not process-creation-only. A bounded-timeout
  (10 s default, 20 ms polling in E2E) probe verifies the executable exists
  and is runnable, launches it with the health flag, requires exit success
  within timeout, kills on timeout, parses stdout JSON with
  `{status:"ok", version:<exact version>, config_loaded:true}` and rejects
  wrong status/version/config/malformed JSON. Failure modes covered by E2E:
  non-starting, wrong version, config load false, non-zero exit, invalid
  JSON, hang/timeout.
- **Automatic idempotent rollback:** an installation stays in
  `AwaitingHealth` with a pending marker; on health failure or unconfirmed
  trial shutdown, rollback restores the backup, clears the marker, records
  `RollingBack`/`Failed`, `rollback_result`, error category and sets a retry
  block (`failed_version`, `retry_after_unix = now + 3600`,
  `FAILED_INSTALL_RETRY_SECS`). Repeated installs of the failed version fail
  with `RetryBlocked` without downloading/installing until the retry window
  passes. Rolling back is idempotent; a corrupt/missing backup blocks
  rollback with `ROLLBACK_FAILED`, preserves the backup and marker as
  evidence, and never deletes the corrupt backup.
- **Backup retention/stale handling:** successful confirmation removes the
  backup and pending marker and leaves a `Committed` journal; stale or
  unrecognized backup files are not deleted and fail closed; corrupt backup
  digests block rollback. Stale journals/locks are safely recovered or
  rejected per tests.
- **Structured diagnostics (`UpdateDiagnostics`, `collect_diagnostics`,
  `to_log_line`):** operation ID, generation, version, target, platform,
  current phase, timestamps, bounded transition history, error category
  (`cancelled`, `cancelled_deferred`, `verification`, `stage_failed`,
  `install_failed`, `health_check_failed`, `rollback_failed`,
  `rollback_requested`), recovery action/rollback result. No secrets,
  signatures or private paths are logged.
- **Failure injection:** unit/E2E tests inject failures at verification,
  staging, replacement, health check, confirm, shutdown and rollback stages;
  E2E names include `every_health_check_failure_mode_rolls_back_to_the_previous_executable`,
  `failed_health_check_rolls_back_and_blocks_repeat_installation`,
  `installed_trial_rolls_back_on_unconfirmed_shutdown`,
  `corrupt_backup_blocks_rollback_and_preserves_evidence`,
  `concurrent_attempt_and_unrecognised_backup_fail_closed`,
  `insufficient_disk_space_is_reported_by_the_install_precheck`,
  `unsafe_names_and_archive_vectors_stay_out_of_the_install_directory`.
  Note: real insufficient disk space has no E2E injection point
  (`InstallOptions::default()` probes the real volume); the precheck is
  covered by unit tests and the E2E path uses a `u64::MAX` requirement to
  exercise the structured refusal without filling a disk.

## 18. Signed-feed end-to-end tests and rotation - 2027-01-02 (D-126)

`apps/desktop/src/update_e2e.rs` is compiled into the desktop unit-test
binary (20 tests), so existing workspace test jobs on Ubuntu/Windows/macOS
execute it automatically. It uses:

- ephemeral in-memory Ed25519 test keys and a loopback TLS HTTP server
  (`rustls` dev-dependency) with isolated loopback-only test certificates in
  `apps/desktop/tests/fixtures/`; untrusted-client tests reject the test TLS
  certificate/plain HTTP;
- disposable install directories with platform script executables and
  per-test replay-state files; never production keys or credentials;
- relative timestamps via `now_unix_seconds()`/`format_utc_timestamp()`, so
  tests do not rot.

Coverage includes: full signed-feed disposable-install update (download,
verify, transactional install, health, confirm); manifest/trust rejections
(invalid/unknown/revoked key, expired/future/modified manifest, wrong
channel/platform/arch, downgrade, missing artifact, replay/conflict); tampered
artifact SHA/size; TLS/plain HTTP/oversized manifest failure; interrupted
downloads with Range/If-Range, server ignoring/rejecting/misreporting Range,
changed validator, corrupt partial, Last-Modified fallback, pause metadata
persistence and resume to installed, cancel cleanup and clean restart; all
health failure modes rolling back; failed health retry block; trial rollback
on unconfirmed shutdown; corrupt backup evidence preservation; concurrent
attempt/unrecognized backup failure; insufficient disk precheck; key rotation
E2E (cross-signed root v2 authorizes new key and revokes old key);
replay/conflict across clients; unsafe names/archive vectors rejection.
Staging/install failure, symlink/path-traversal and invalid archive vectors
are additionally exercised by updater unit tests and artifact validation.

`updater-stress` CI job runs the ignored 576 MiB release stress test and
writes metrics to the job step summary. Test-only feed generation is
documented in `docs/engineering/UPDATE_TRUST_AND_FEED.md`.

## 19. Trust roots, key rotation and feed tooling - 2027-01-02 (D-117, D-122)

See `docs/engineering/UPDATE_TRUST_AND_FEED.md` for the full architecture,
manifest/feed layout, rotation/revocation runbook, test-only generator
(`feed_generator`, requires `--test-only`, `TEST-ONLY-*` outputs) and
owner-operated signing tool (`trust_root_tool`, offline, no embedded keys,
cross-signed root transitions). Production templates in `packaging/feed/`
are `NOT_ACTIVATED_TEMPLATE_ONLY`; production anchor/feed remain owner-gated
(D-122 `BLOCKED`, D-117 implementation complete but production activation
pending).

## 20. Signing, notarization, release gate and supporting evidence - 2027-01-02

- **D-019/D-118/D-033:** `scripts/sign_windows_installer.ps1` (owner
  thumbprint/PFX or ephemeral `-TestCertificate`, SHA-256, RFC 3161
  timestamp, fail-closed verification; test cert is not production trust),
  `scripts/verify_windows_installer.ps1` optional `-SignatureMode
  NotSigned|Signed|TestCertificate` (default unchanged `NotSigned`),
  `packaging/macos/entitlements.plist` (reviewed empty hardened-runtime
  exceptions), `scripts/build_macos_dmg.sh` owner mode (`--sign-identity`,
  hardened runtime + timestamp + entitlements, DMG signing) and `--notarize`
  (notarytool submit --wait, stapler staple/validate, spctl Gatekeeper
  assessment; default remains ad-hoc and clearly non-distributable).
  `.github/workflows/release.yml` splits read-only `release` validation from
  the tag-only protected-environment `publish` job (signing secrets only in
  `publish`, fail closed, provenance and publication only there).
- **D-033:** `docs/engineering/RELEASE_DRY_RUN_AND_APPROVAL.md` records the
  proposed metadata, checklist, dry-run evidence and empty owner approval;
  no tag/publication performed.
- **D-022:** `docs/engineering/NATIVE_GUI_VALIDATION.md` distinguishes
  automated/non-interactive/Linux Xvfb from native Windows UIA/macOS
  accessibility validation (native interactive NOT RUN, manual/runner
  procedures documented).
- **D-018:** `docs/engineering/AUDIO_VALIDATION.md` gives the L1-L6
  evidence matrix, virtual-audio investigation and physical-hardware manual
  plan (physical output NOT RUN).
- **D-015:** `docs/engineering/GOOGLE_LENS_CREDENTIAL_ROTATION.md` documents
  the upstream credential, owner, consumers and rotation/disable procedure
  without secret values (remains BLOCKED upstream).
- **D-030/D-055:** `docs/engineering/DEPENDENCY_ADVISORIES.md` records the
  advisory details, dependency paths, actual use and exception fields.
- **Owner actions:** `docs/engineering/OWNER_ACTIONS.md` is the single
  owner-gated checklist (OA-1..OA-7).
