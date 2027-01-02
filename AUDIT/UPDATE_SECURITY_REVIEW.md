# Update Security Review — 2026-12-29

Scope: the mission work on top of baseline `22ce4df` (uncommitted when this review was written on 2026-12-29; committed in the mission commit on `main`, see §8 and `AUDIT/FINAL_TEST_EVIDENCE.md` §9) that adds the in-process updater crate and desktop update center. Reviewed files (read directly): `crates/updater/src/lib.rs`, `crates/updater/Cargo.toml`, `apps/desktop/Cargo.toml`, `apps/desktop/src/preferences.rs`, `apps/desktop/src/app.rs` (update paths), `crates/ui-components/src/locale.rs` (`update.*` keys), `.github/workflows/release.yml`, root `Cargo.toml`, plus `AUDIT/FINAL_SECURITY_REVIEW.md` and `AUDIT/THREAT_MODEL.md` for format only. No source/config/workflow was changed for this review. No cargo/test commands were run by this review; no network publishing was performed.

## 1. Assets and trust boundaries

| Asset | Trust boundary | Notes (observed) |
|---|---|---|
| Signed manifest envelope (`schema=1`) | Untrusted network bytes -> `updater::verify_manifest` | Desktop fetches via `fetch_manifest_bytes`; bytes are verified before use. |
| Release artifact bytes | Untrusted network bytes -> `updater::verify_artifact_bytes` / `apply_verified_update` | Desktop fetches via `fetch_artifact_bytes`; install path re-verifies digest/size. |
| Ed25519 trust anchor | User-configured preference (`Preferences.update_trust_anchor`) | Not embedded in repo; wrong/malformed key fails verification. |
| Installed desktop binary (`current_exe` target) | Local filesystem / privilege boundary | Replaced only after verification and staging; package-managed paths refused. |
| Rollback backup (`<target>.previous`) | Local filesystem | Created by `apply_staged` move; deleted only by `discard_backup` (not called by desktop). |
| Update preferences (URL/channel/anchor) | Local config (`preferences.json`) | Loaded/sanitized by `Preferences::sanitized`; URL/anchor are trimmed strings. |
| Release workflow artifacts | GitHub Actions build environment | Workflow builds/packages/validates; publish/attest gated. |

Attacker capabilities considered: metadata/feed host compromise, artifact host compromise, manifest signing-key compromise, local filesystem attacker (staging/backup races where OS permits), network MITM/downgrade, malformed/oversized inputs, and user misconfiguration of trust anchor/URL.

## 2. Enforced controls (code-mapped)

| Requirement | Control / symbol (observed) | Evidence |
|---|---|---|
| HTTPS-only manifest/artifact URLs | `validate_artifact_url` rejects empty/whitespace/control chars, non-`https://`, missing host, embedded credentials (`@`). Desktop pre-checks URL before check/download (`start_update_check`, `download_update`) and validates manifest `notes_url` / artifact URLs in `validate_manifest`. | `crates/updater/src/lib.rs`: `validate_artifact_url`, `validate_manifest`, `check_for_update`; `apps/desktop/src/app.rs`: `start_update_check`, `download_update`. |
| Signed manifest envelope | `Envelope {payload, signature}` JSON; `verify_manifest` decodes base64 payload/signature, enforces signature length 64, verifies Ed25519 with `ring::signature::UnparsedPublicKey::new(&ED25519, public).verify(payload, signature)`. Payload is the exact decoded bytes (no JSON canonicalization). | `crates/updater/src/lib.rs`: `Envelope`, `verify_manifest`, `sign_envelope`. |
| Trust anchor handling | `decode_public_key` requires 32-byte base64 Ed25519 public key; `trust_anchor_fingerprint` is SHA-256 hex. Desktop rejects invalid anchor before network fetch. No private key embedded. | `crates/updater/src/lib.rs`: `decode_public_key`, `trust_anchor_fingerprint`; `apps/desktop/src/app.rs`: `start_update_check`. |
| SHA-256 + exact size | `Artifact.has_valid_digest_shape` requires 64 lowercase hex chars. `verify_artifact_bytes` checks digest shape, exact size equality, `MAX_ARTIFACT_BYTES`, then SHA-256 (`sha256_hex`). `apply_verified_update` re-verifies before staging/install. | `crates/updater/src/lib.rs`: `has_valid_digest_shape`, `verify_artifact_bytes`, `apply_verified_update`. |
| Schema/version/channel/platform/arch matching | `validate_manifest` requires `schema == SCHEMA_VERSION` (1), parseable semver `version`, non-empty artifacts, valid notes_url/min_supported_version when present, valid digest/size/URL, unique `(platform, arch)`. `check_for_update` enforces channel equality, parseable current version, candidate `>` current, and artifact for requested target. | `crates/updater/src/lib.rs`: constants, `validate_manifest`, `check_for_update`. |
| No downgrade / replay limits | Downgrade/older-version install is blocked by `candidate <= current -> UpToDate`. Same-version replay does not install (also `UpToDate`). **Not prevented:** replay of a legitimately signed newer (or current) manifest/artifact by a host that can serve it; compromise of signing key; rollback to an older signed release is not a manifest path but local backup restore is user-initiated. No manifest expiry/timestamp freshness enforcement beyond informational `published_at`. | `crates/updater/src/lib.rs`: `check_for_update`; no expiry fields checked. |
| Bounded sizes | `MAX_MANIFEST_BYTES` (256 KiB), `MAX_ARTIFACT_BYTES` (512 MiB), `MAX_SIGNATURE_BYTES` (64). Manifest read capped (`read_bounded`); artifact read capped by declared size and absolute ceiling; `Content-Length` prechecked where present. | `crates/updater/src/lib.rs` constants; `apps/desktop/src/app.rs`: `fetch_manifest_bytes`, `fetch_artifact_bytes`, `read_bounded`. |
| Staging/apply/rollback atomicity | `stage_artifact` creates dir, rejects unsafe file name, uses `create_new(true)` (no symlink pre-plant overwrite), writes+`sync_all`. `apply_staged` requires staged file exists, refuses existing backup, renames target->backup then staged->target; on second-rename failure restores backup. `apply_verified_update` verifies, refuses package-managed target and existing backup, stages under temp name next to target, copies Unix mode bits from existing target, removes staged temp on failure. `rollback` requires backup file, moves current target aside to `*.rollback-failed` then restores backup. `discard_backup` removes backup or ignores missing. | `crates/updater/src/lib.rs`: `stage_artifact`, `apply_staged`, `apply_verified_update`, `rollback`, `discard_backup`. |
| Package-managed install guard | `is_package_managed_path` refuses `/usr/bin/`, `/usr/sbin/`, `/usr/lib/`, `/usr/libexec/`, `/snap/`, `/nix/store/`, Windows `Program Files` path segments, macOS `.app/Contents/` under `/Applications/`. `apply_verified_update` refuses before touching files. | `crates/updater/src/lib.rs`: `is_package_managed_path`, `apply_verified_update`. |
| No execution of unverified artifacts | Desktop never executes downloaded bytes; it verifies, stages, renames into place, and reports restart needed (`update.installed` / `restart_hint`). Rollback is file rename only. | `apps/desktop/src/app.rs`: `download_update`, `update_download_finished`, `rollback_update`; no `Command` spawn on artifact. |
| Fail-safe behavior | Invalid URL/anchor/manifest/signature/digest/size/channel/target => typed error, UI error state, no install. Stale async results ignored by generation counter (`update_generation`). Busy/offer checks prevent conflicting operations. Missing backup => rollback error. | `crates/updater/src/lib.rs` errors; `apps/desktop/src/app.rs`: `update_operation_refusal`, generation checks. |
| No updater signing key in repo | Repo grep for `BEGIN PRIVATE KEY` / `PRIVATE KEY` / `ED25519 PRIVATE` (excluding `target`, `.git`) found only unrelated existing `crates/model-manager/tests/fixtures/test-key.pem` and a canary mention in `crates/security/WAVE8_SECURITY_REVIEW.md`; no updater key material. | `grep -R -n` evidence captured during review. |

## 3. Desktop flow review

| Item | Observation | Risk / note |
|---|---|---|
| HTTP client | `https_client()` uses `reqwest::Client::builder().https_only(true).redirect(Policy::limited(3)).timeout(60s).connect_timeout(10s)`. Reqwest features are `json,rustls-tls` with `default-features = false` (`apps/desktop/Cargo.toml`). | Good baseline. No explicit proxy disabling/forcing; reqwest defaults apply. Redirects remain HTTPS-only by client setting; still cross-host redirects possible within 3 hops (accepted by policy, but URL validity is rechecked for artifact before download/install request). |
| Fetch bounds | Manifest: content-length precheck + bounded read to 256 KiB. Artifact: expected size must be <= 512 MiB, content-length precheck <= expected size, bounded read to expected size. | Protects memory/disk abuse from oversized reads; does not protect against slowloris beyond reqwest timeout. |
| Offline mode | `update_operation_refusal` blocks check/download when `offline_mode` is true or update busy. Periodic check also requires not offline and URL+anchor present. Update center UI shows offline notice and disables actions. | `offline_mode` default is true (`Preferences::default`). Trust boundary is consistent with existing desktop offline gate. |
| Trust anchor / URL configuration | Both are editable strings in preferences and UI; no built-in pinned key/URL. Invalid values are rejected at use time. | Operationally flexible but risky: a user can paste a wrong/malicious anchor+feed pair. No key pinning/rotation metadata. |
| Session-only history / no persistence of snooze | `update_history` is in-memory `Vec<String>`, capped by `UPDATE_HISTORY_CAP=8` (`record_update_history`). `RemindUpdateLater` only clears `update_available` and sets status; no persisted snooze timestamp. | Acceptable for low-risk UX state; no durable audit log. |
| Rollback UX | Manual only (`RollbackUpdate` calls `updater::rollback` on backup path). Desktop does not call `discard_backup` after successful launch; backup remains until overwritten by next install attempt (which refuses existing backup). | Residual: old backup can block next install until user removes/rolls back manually; no automatic health-check rollback. |
| Concurrency/staleness | `update_generation` prevents stale async check/download results from applying. `update_busy` gates operations. | Single in-flight operation model; no persisted lock across processes. |
| Privilege / filesystem | Install writes next to current executable; inherits Unix mode bits when target metadata exists. No elevation flow. | Package-managed/system locations are intentionally refused; portable installs only. |

## 4. Residual risks and gaps (verified)

| Gap / risk | Status | Why it matters |
|---|---|---|
| No OS code signing / notarization / installer trust chain | External blocker (D-019) | Verified artifact protects against tampering after signing, not OS trust/smart-screen/Gatekeeper reputation. |
| No independent third-party security audit | External blocker (D-018 context) | Review is internal and code-read only. |
| Trust anchor and manifest URL are user-editable, not pinned | Present by design | Users can misconfigure; compromised endpoint + matching malicious key would be trusted by that client. |
| No manifest freshness/expiry/key-rotation metadata | Present | Signed old-but-valid manifest replay is bounded by version comparison, but key compromise response/rotation is manual. |
| Rollback is manual; no post-launch health check; `discard_backup` unused in desktop | Present | Failed new binary requires user action; stale backup may block future updates (`BackupExists`). |
| Package-managed path heuristic is prefix/substring based | Present | Heuristic covers common cases (`/usr/bin`, `/usr/lib`, `/snap`, `/nix/store`, Program Files, macOS `.app/Contents`); unusual managed locations may not be detected. |
| No persisted update history/snooze/audit trail | Present | Session-only state; cannot prove prior update decisions after restart. |
| Release workflow dry-run does not publish signed manifest | Present | CI proves packaging/validation and runs ephemeral-key manifest dry-run; no real signed feed publication. |
| Cargo tests / desktop runtime not executed in this review | Unverified here | Code-level review only; runtime behavior and platform-specific rename semantics not exercised. |

## 5. Release workflow gating review (`.github/workflows/release.yml`)

Observed controls:
- Triggers: tag push `v*` and `workflow_dispatch` with `dry_run` boolean default `true` (required).
- Top-level permissions `contents: read`; release job elevates to `contents: write`, `id-token: write`, `attestations: write` only where needed.
- Build job runs on 4 targets, builds locked release binaries, packages archives, builds/verifies unsigned Linux .deb/.rpm, Windows NSIS installer, macOS dmg; uploads artifacts.
- `release` job condition: `startsWith(github.ref, 'refs/tags/') || github.event.inputs.dry_run == 'true'` but publish/attest steps are separately gated: `Attest build provenance` only when `github.event.inputs.dry_run != 'true'`; `Publish GitHub release` only when `startsWith(github.ref, 'refs/tags/')`. Manual dry-run therefore validates and uploads validation artifacts (retention 30 days) without publishing a GitHub release.
- No tag creation step exists. No signing key material is used; dry-run manifest step generates an ephemeral key (`cargo run --locked -p updater --example release_dryrun -- ...`).
- Artifact validation checks expected files, checksums, binary versions, package metadata/contents, and fails on mismatch.

## 6. Test / evidence pointers

| Evidence | Status |
|---|---|
| `crates/updater/src/lib.rs` unit tests | 15 `#[test]` functions counted by static grep (`rg -n "#\\[test\\]"`). Not executed in this review. |
| Desktop update tests in `apps/desktop/src/app.rs` | Update-related tests exist (e.g. `update_actions_refuse_while_offline_and_validate_inputs`, periodic-check/remind/history/progress tests visible by grep). Not executed in this review. |
| Full `cargo test --workspace` / clippy / fmt | Not executed by this review (doc-only task). Prior mission evidence must be consulted separately. |
| Release dry-run workflow | Workflow definition reviewed; no hosted run evidence cited here. |

## 7. Verdict

**Verdict: PARTIALLY_COMPLETE / IMPLEMENTED_UNVERIFIED (internal code review only).**

The updater implementation enforces the core mission controls in code: HTTPS URL validation, Ed25519-signed manifest verification over exact payload bytes, SHA-256+size artifact verification before staging/install, schema/channel/target/semver checks, bounded reads, atomic staged replacement with backup/rollback primitives, package-managed-path refusal, offline gating, and no committed updater signing key. The design is fail-safe on invalid inputs.

Confidence is limited because this review did not execute tests/builds, did not perform a live end-to-end update against a real signed feed, and external trust/distribution controls remain incomplete (no OS signing/notarization, no pinned production trust anchor distribution/rotation workflow, no independent audit). Highest-value next steps: run updater+desktop tests in CI, run a signed end-to-end dry-run on a disposable portable install, define trust-anchor provisioning/rotation, and add post-install health-check/backup cleanup policy.

## 8. Post-review verification update — 2026-12-30

The scope note above describes the review as written on 2026-12-29 against
the then-uncommitted working tree. On 2026-12-30 the same code was executed
and its local gates verified (commit SHA and hosted run results are recorded
in `AUDIT/FINAL_TEST_EVIDENCE.md` §9):

- `cargo test --workspace --locked --no-fail-fast`: **2990 passed, 0 failed,
  0 ignored** across 72 result lines, including **15** `crates/updater` unit
  tests and **355** desktop tests (`apps/desktop`, including the update
  panel tests) — `AUDIT/FINAL_TEST_EVIDENCE.md` §8.
- `cargo run --locked -p updater --example release_dryrun` with four dummy
  artifacts: exit 0, PASS — signed envelope verified against the ephemeral
  key, all four targets offered 0.0.1→0.1.0, SHA-256 match verified,
  tampered bytes rejected, wrong-anchor envelope rejected
  (`/tmp/opencode/mission-dryrun.log`).
- `cargo fmt --check`, `cargo check --workspace --all-targets --locked`,
  `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo deny check`, `cargo audit` and `gitleaks git` all exited 0 on the
  final tree; the lockfile bump to `zbus` 5.19.2 / `zvariant` 5.15.2 cleared
  RUSTSEC-2026-0740 and RUSTSEC-2026-0741 and the stale
  `RUSTSEC-2026-0724` ignore was removed (`AUDIT/FINAL_SECURITY_REVIEW.md`
  §10, `AUDIT/FINAL_TEST_EVIDENCE.md` §8).

Accordingly the verdict for the implemented scope moves from
`IMPLEMENTED_UNVERIFIED` to **verified by local unit tests and an in-memory
signed-manifest dry run**, while remaining **PARTIALLY_COMPLETE** against the
full release goal: no live signed-feed download/stage/relaunch was exercised,
no Windows/macOS rename behavior was tested, and the residual risks in §4
remain open and tracked as D-113..D-117 in `AUDIT/DEFECT_REGISTER.md`
(notably manual rollback/unused `discard_backup`, no expiry/key-rotation
metadata, and a user-supplied rather than pinned trust anchor). OS
code-signing/notarization (D-019) and release publication (D-033) remain
owner-gated.

On 2026-12-31 the mission commit `d1f36ab` was pushed and the hosted runs on
that commit all succeeded: Security workflow `52870503191` 5/5 (`audit`,
`codeql`, `deny`, `gitleaks`, `sbom`) and tagless Release dry run
`52870519156` attempt 2 6/6 (all four target builds, `sbom`, and the
`release` job's `Dry-run signed update manifest (ephemeral key, no publish)`
step succeeded; publish/attest skipped by `dry_run=true`). Attempt 1 of the
Release run had its macOS arm64 build job cancelled in the queue by GitHub
runner capacity with zero steps and was rerun. Details and run IDs are in
`AUDIT/FINAL_TEST_EVIDENCE.md` §9. This does not change the
`PARTIALLY_COMPLETE` verdict or the remaining D-113..D-117 / D-019 / D-033
gaps.

## 9. Remediation update — 2026-12-31 (D-113..D-117)

This section supersedes the corresponding rows in §2–§4 and §6 for the
mission follow-up commit on `main`. The original review text above is kept
as the 2026-12-29 record.

### 9.1 Changed controls (code-mapped)

| Requirement | Change / symbol (observed) | Evidence |
|---|---|---|
| Manifest freshness / expiry | `UpdateManifest.expires_at` is mandatory in `validate_manifest`: strict UTC `YYYY-MM-DDTHH:MM:SSZ` for `published_at`/`expires_at`, `expires_at > published_at`, lifetime <= `MAX_MANIFEST_LIFETIME_SECS` (365 days). `check_for_update_at` refuses `now >= expires_at` as `ManifestExpired` and `now + MAX_CLOCK_SKEW_SECS < published_at` as `ManifestNotYetValid`; `check_for_update` calls it with the local clock. | `crates/updater/src/lib.rs`: `MAX_MANIFEST_LIFETIME_SECS`, `MAX_CLOCK_SKEW_SECS`, `validate_manifest`, `check_for_update_at`, tests `utc_timestamps_round_trip_and_reject_invalid_shapes`, `manifest_freshness_is_mandatory_and_enforced_at_check_time`. |
| Key-rotation metadata | `UpdateManifest.key_id` (optional 1..=64 chars `[A-Za-z0-9._-]`) and `UpdateManifest.next_trust_anchor` (optional 32-byte base64 Ed25519 key, must differ from signing key). `VerifiedManifest.next_key_fingerprint` surfaces the next anchor fingerprint; verification still uses only the configured trust anchor and never adopts the next anchor. | `crates/updater/src/lib.rs`: `is_valid_key_id`, `verify_manifest`; test `key_metadata_and_next_anchor_rotation_are_validated_and_not_adopted`. |
| Pending-update health / auto-rollback / backup cleanup | `install_verified_update` refuses an existing marker, applies the verified update, writes `<target>.pending-update` (rolls back if marker write fails). `begin_pending_update_launch` classifies start-up: `Trial` (first launch, rewrites `launch_attempts: 0 -> 1` atomically with `first_launch_at_unix`) or `NeedsRollback` (second unconfirmed launch). `confirm_pending_update` discards `<target>.previous` and clears the marker; `rollback_pending_update` restores the backup and clears the marker. Desktop `main.rs` rolls back and respawns the restored binary with original arguments on `NeedsRollback`; the app adopts `Trial`, polls a 30 s health window (`UpdateHealthTick`), confirms via `confirm_pending_update`, retries a failed confirmation after 60 s with localized error, and manual rollback also clears the marker. | `crates/updater/src/lib.rs`: `PendingUpdate`, `PendingUpdateLaunch`, `write_pending_update[_at]`, `read_pending_update`, `clear_pending_update`, `begin_pending_update_launch[_at]`, `confirm_pending_update`, `rollback_pending_update`, `install_verified_update`; tests `pending_update_markers_are_validated_and_bounded`, `pending_update_install_launches_and_confirms`, `abandoned_pending_update_rolls_back_to_backup`. `apps/desktop/src/main.rs`: `startup_state`, `rollback_and_relaunch[_with]`, tests incl. script-fixture relaunch. `apps/desktop/src/app.rs`: `adopt_pending_update_launch[_at]`, `update_health_tick_at`, tests `pending_update_trial_is_confirmed_after_the_health_window`, `failed_pending_confirmation_keeps_the_trial_and_retries`. |
| Localized spell/update errors (D-114/D-115) | `SpellError`/`SpellFailure` and `UpdateProblem`/`UpdateFlowError`/`UpdateResource` snapshots carry typed variants to the UI; `spell_error_text` / `update_problem_text` / `update_flow_error_text` map variants to EN+AR locale keys; raw transport/I/O detail remains only as fallback text. | `apps/desktop/src/spell.rs`, `apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs`; desktop tests `spell_errors_are_localized_in_arabic`, `update_actions_refuse_while_offline_and_validate_inputs`; EN/AR key parity tests. |
| Spell change-all token boundary (D-113) | `replace_all_word` replaces only whole token occurrences, so changing `teh` does not rewrite `tehran`. | `apps/desktop/src/spell.rs`; tests `replace_all_word_respects_token_boundaries_and_punctuation`, `helper_errors_are_structured`. |

### 9.2 Residual risks after remediation

| Gap / risk | Status | Why it matters |
|---|---|---|
| Trust anchor and manifest URL still user-editable, no pinned production feed/anchor | Open (D-117 `PARTIAL`) | Users can misconfigure; a malicious endpoint plus matching key would be trusted by that client. Freshness now bounds replay to the manifest lifetime (<=365 days); default release tooling uses 90 days. |
| Key rotation is metadata only; no automated adoption workflow | Open (D-117) | `next_key_fingerprint` helps operators stage rotation manually; the old anchor remains authoritative until a new binary/config is shipped. |
| Binaries that fail before `main` runs cannot self-trigger rollback | Open (D-116 residual) | Marker counting happens in `main`; a binary that never reaches `main` needs the user to start the app woken/retried or external installer/watchdog recovery. Documented in `docs/engineering/UPDATE_SYSTEM.md` §5/§10. |
| Rollback-and-relaunch path not exercised in a real GUI desktop session | Unverified on host | Linux unit tests spawn a restored script fixture with arguments; no Windows/macOS rename/spawn test and no full signed-feed download -> restart -> confirm/rollback GUI cycle. |
| Pending marker is unsigned local state | Accepted residual | Located beside the user-writable executable, bounded to 4096 bytes, JSON-validated with schema/version/target/backup/timestamp checks; an attacker who can write there can already replace the binary. |
| No manifest transparency log | Open (D-117 residual) | No external append-only record of published manifests. |
| OS code signing/notarization (D-019), independent audit, release tag/publication (D-033) | External blockers | Unchanged. |

### 9.3 Test evidence

See `AUDIT/FINAL_TEST_EVIDENCE.md` §10 for exact local command results
(updater 21 tests, desktop 364 tests, ui-components 43 tests, workspace
totals, fmt/clippy/rustdoc/deny/audit/gitleaks/dry-run). Hosted workflow
results for the follow-up commit are recorded there after push.

## 10. Release hardening — project-owned signing, cloud emulators, macOS package stop (2026-12-31)

Reviewed files (read directly): `scripts/release_signing_common.sh`,
`scripts/release_sign.sh`, `scripts/release_verify.sh`,
`scripts/release_signing_selftest.sh`, `scripts/verify_windows_wine.sh`,
`crates/updater/src/lib.rs` (`public_key_from_pkcs8`),
`crates/updater/examples/{release_dryrun,manifest_keygen,verify_update_manifest}.rs`,
`packaging/keys/release-signing-policy.env`, `packaging/keys/README.md`,
`.github/workflows/release.yml`, and the updated packaging/update docs. This
section supplements §2–§9; the earlier review text is kept as the historical
record.

### 10.1 Added controls

| Control | Implementation (observed) | Evidence |
|---|---|---|
| Pinned public trust policy | `packaging/keys/release-signing-policy.env` holds only public values (`RELEASE_GPG_FINGERPRINT`, `RELEASE_MANIFEST_TRUST_ANCHOR`, `RELEASE_MANIFEST_KEY_ID`); parser in `release_signing_common.sh` accepts only fixed `KEY=VALUE` lines without sourcing/eval, validates 40/64-hex fingerprints, base64 32-byte Ed25519 anchors and `[A-Za-z0-9._-]{1,64}` key ids. Fields are empty until owner provisioning; no private key is committed. | `packaging/keys/README.md`, `scripts/release_signing_common.sh`; `git grep` shows no private key material. |
| Package/checksum signing | `scripts/release_sign.sh` imports the owner OpenPGP private key into a temporary `GNUPGHOME`, embeds `.deb` `debsigs origin` signatures, signs `.rpm` with `rpmsign`, regenerates `SHA256SUMS` over the signed artifacts, writes detached `SHA256SUMS.asc`, and signs the update manifest with the owner Ed25519 PKCS#8 key through `release_dryrun --signing-key-file --trust-anchor --output`; it then self-verifies. | Local throwaway-key selftest PASS; `scripts/release_signing_selftest.sh` checks rejection of unsigned packages and tampered artifacts. |
| Fail-closed verification | `scripts/release_verify.sh` verifies `SHA256SUMS` coverage/bytes, detached `SHA256SUMS.asc` against the pinned primary fingerprint, `.deb` `_gpgorigin` over the reconstructed signed stream, `.rpm` `rpmkeys --checksig` for the pinned key, and the manifest envelope and artifact bytes against the pinned Ed25519 anchor; `verify_update_manifest` provides a standalone manifest/artifact check. `--allow-unsigned` exists only for an unprovisioned tagless dry run and reports `UNSIGNED`; it never claims signature verification. | Selftest rejects tampered `.deb`/`.rpm`/`SHA256SUMS.asc`/manifest and wrong pinned/public keys. |
| Key provisioning helper | `manifest_keygen` writes base64 PKCS#8 Ed25519 DER to an owner-chosen path with mode 600, refuses to overwrite, and prints only the public anchor/fingerprint. | `crates/updater/examples/manifest_keygen.rs`; no key file in the repository. |
| Release workflow gate | Release job installs `debsigs`/`gnupg`, runs `release_signing_selftest.sh`, then: signs+verifies when the public policy and `RELEASE_GPG_PRIVATE_KEY`/`RELEASE_MANIFEST_SIGNING_KEY_BASE64` are present; for an empty policy on a non-tag ref runs `release_verify.sh --allow-unsigned` and emits an explicit `UNSIGNED` warning; otherwise (tag or inconsistent policy/secrets) fails closed. Secrets are passed only to the signing step env. | `.github/workflows/release.yml`; YAML parses; hosted dry-run result in `AUDIT/FINAL_TEST_EVIDENCE.md` §11.3. |
| Cloud emulator coverage | `emulator-windows` runs the Windows x64 portable zip and NSIS installer under Wine in a throwaway prefix (`scripts/verify_windows_wine.sh`); `emulator-linux` installs the `.deb` in a clean pinned `ubuntu:26.04` container and the `.rpm` in a clean pinned `fedora:44` container, checking binaries, desktop entry and icons. Both are required by `release`. | Workflow jobs; hosted result in `AUDIT/FINAL_TEST_EVIDENCE.md` §11.3. |
| macOS release packages stopped | macOS build matrix entries, DMG build/upload, DMG validation and macOS manifest mappings removed from `release.yml` and signing scripts; macOS remains in `ci.yml`. | `.github/workflows/release.yml`; `scripts/release_sign.sh`; `scripts/release_signing_selftest.sh`. |

### 10.2 Residual risks (honest)

| Gap | Status | Why it matters |
|---|---|---|
| Owner signing keys/secrets not provisioned; public policy empty | Open (`D-118`, `D-019`, `D-033`) | No real OpenPGP/Ed25519 signatures exist; hosted dry run reports `UNSIGNED`. A tag run fails closed until the owner provisions keys and secrets. |
| Signed release feed and end-to-end signed update | Not implemented / not run | Signing tooling can sign the manifest, but no feed is published and no desktop download → verify → restart → confirm/rollback cycle with production keys was exercised (`D-117` residual). |
| Trust anchor remains user-configurable in the desktop app | Open (`D-117` `PARTIAL`) | The release policy pins a manifest anchor for release verification, but the desktop preference still asks users for a URL + anchor. |
| Wine/container emulation is not native GUI/OS trust verification | Open (`D-022`, `D-019`) | Wine does not prove window behaviour, DirectWrite fonts or SmartScreen; containers are x64 emulated/limited environments and start only CLI/GUI version/help checks, not an interactive desktop session. |
| Selftest and release signing depend on `debsigs`, `rpmsign`, `gpg` in the runner image | Operational | The workflow installs `debsigs`/`gnupg`; Ubuntu runner `rpm` provides `rpmsign`/`rpmkeys`. Hosted dry run verifies tool availability. |
| macOS `.dmg` no longer produced by releases | Owner decision | Users on macOS have no release package from this workflow; macOS build/test remains in CI and `scripts/build_macos_dmg.sh` is available manually. Documented in README/USER_GUIDE/packaging README. |
| Linux binaries require glibc 2.43 | Documented (`D-120`, `PARTIAL`) | Built on the Ubuntu 26.04 runner; packages install but the desktop binary fails to start on Fedora 43/Ubuntu 24.04 (`GLIBC_2.43 not found`). Fedora emulator is pinned to `fedora:44` (glibc 2.43). |

### 10.3 Verdict

The project now has a fail-closed, test-covered path for owner-held release
signing and cloud emulator checks, with macOS release packaging stopped per
owner direction. The design avoids committed secrets and keeps the public
policy non-secret. Confidence is limited by the unprovisioned owner keys,
the absence of a live signed feed, and emulator coverage that excludes native
GUI interaction; these remain tracked as `D-019`, `D-022`, `D-033`, `D-117`,
`D-118` and `D-120` (`D-119` is FIXED after hosted run `52897539106` on
`e03afad` passed 6/6). Local throwaway-key selftest and unit gates pass; hosted
workflow behavior is recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §11.

## 11. Continuation — ten-menu surface (2027-01-01, base `aa67b99`)

The ten-menu / 66-command expansion did not modify `crates/updater`, the
desktop update flow, `.github/workflows/release.yml`, signing scripts or the
release policy, and introduced no dependency, secret, network endpoint or
filesystem path. The 31 new menu commands dispatch only to existing validated
`Message` handlers, and `DesktopApp::command_available` only restricts when a
command can run (disabled in menus, hidden in palette) — it cannot widen
reach. The trust-boundary analysis in §1–§4 and the residual risks in §10.2
(signing keys/secrets, live signed feed, user-configurable anchor, emulator
scope, glibc 2.43 floor) remain unchanged. UI/security notes for the new
surface are in `AUDIT/FINAL_SECURITY_REVIEW.md` §11; local gate results are in
`AUDIT/FINAL_TEST_EVIDENCE.md` §12.

### 11.1 Advisory response — RUSTSEC-2026-0752 (2027-01-01)

The hosted Security run `53069155566` on the continuation commit `92302ff`
failed its `deny` and `audit` jobs on RUSTSEC-2026-0752 (zbus 5.19.2 D-Bus
service deadlock, patched `^5.19.3` / `>= 6.12.0`), published 2026-12-31.
Commit `0cc9665` bumps `zbus`/`zbus_macros` to 5.19.3 in `Cargo.lock` (and
re-selects the existing `windows-sys 0.59.0` for five transitive crates);
`deny.toml` comment updated, `ignore` still empty. This touches only the
credential-store dependency chain (`cloud-providers → keyring → secret-service
→ zbus`), not `crates/updater`, the desktop update flow, release signing or
the update manifest trust chain, so the update-system trust-boundary analysis
in §1–§5 and residual risks in §10.2 stand unchanged. Local `cargo deny
check`, `cargo audit --file Cargo.lock`, and the full gate block pass on the
updated lockfile; hosted re-run results are recorded in
`AUDIT/FINAL_TEST_EVIDENCE.md` §12.5–§12.6. All hosted workflows on `0cc9665`
passed: Security `53071320205` 5/5 (audit 5 allowed warnings, deny all ok),
CI `53071303251` 11/11, Arabic ASR `53071303190` 1/1, Fuzz `53071326642` 1/1,
and the tagless Release dry run `53071313898` 6/6 (still `UNSIGNED` dry-run,
no publish).


## 12. Updater audit and D-121 raw-artifact remediation (2027-01-02, base `acc3d13`)

An independent code-auditor review of `crates/updater`, the desktop update
flow, signing scripts and `.github/workflows/release.yml` produced
`/tmp/opencode/audit-updater-20270102.md` (findings F-01..F-09). The
cryptographic core, fail-closed trust-anchor policy, redirect/privacy gates
and package-managed refusal remain sound; the audit found one T1 defect plus
owner-blocked and follow-up gaps.

- **F-01 / D-121 — FIXED locally in `59be04d`.** The manifest previously listed
  portable `.tar.gz`/`.zip` archives while `apply_verified_update` writes the
  downloaded bytes verbatim over `current_exe()` and has no extractor; a
  signed update would have overwritten the desktop binary with archive bytes
  before any pending-marker rollback could run. The library now refuses a
  non-empty `archive` label or known archive URL/file suffix in
  `validate_manifest` and at the entry of `apply_verified_update`
  (`InvalidManifest`, before any file is touched), with regression test
  `archive_artifacts_are_rejected_before_any_file_is_touched`. The release
  workflow stages/uploads raw per-target desktop executables
  (`subtitle-edit-desktop-linux-x64`, `subtitle-edit-desktop-windows-x64.exe`),
  validates ELF/PE magic, byte-compares each raw file with its portable
  archive member and runs the raw Linux `--version`; `release_sign.sh`,
  `release_signing_selftest.sh`, `release_dryrun.rs`, desktop fixtures and
  docs now use the raw contract. Portable archives remain manual downloads and
  are never update-feed artifacts.
- **F-02 / D-122 — owner-blocked.** No production feed URL or pinned trust
  anchor is embedded; policy keys are unprovisioned. The client continues to
  fail closed.
- **F-03 / D-123 — OPEN.** Non-starting-binary watchdog, quick-exit false
  rollback, single-instance rollback race, rename/marker crash window and
  liveness-only health check remain unfixed; the existing `D-116` residual is
  extended by these findings.
- **F-04/F-05/F-09 / D-124 — PARTIAL.** No cancel/resume (512 MiB in-memory
  cap), stale-generation callback race, incomplete package-managed detection
  and no installer handoff for per-machine NSIS/deb/rpm installs remain open.
  The `mandatory`/`min_supported_version` policy gap is fixed in §13.
- **F-06 / D-125 — owner-blocked.** No Authenticode/notarization keys,
  Windows verifier asserts `NotSigned`, macOS packages stopped, no tag/release.
- **F-07/F-08 / D-126 — OPEN.** Missing loopback/mock-feed, pinned-key vector,
  interruption/rename-failure, downgrade and real-Windows tests; workflow
  hardening (tag protection/environment reviewers, reproducible-build
  comparison, PR gitleaks) remains.

Local verification is recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §16. The
update feature remains **NOT READY TO ENABLE** until F-02 owner provisioning
and the F-03/F-04/F-05 fixes land; no tag, release or feed publication
was performed.

## 13. Client policy enforcement — D-124 policy part (2027-01-02, wave 27)

Reviewed files (read directly before editing): `crates/updater/src/lib.rs`,
`crates/updater/examples/release_dryrun.rs`, `apps/desktop/src/app.rs`,
`crates/ui-components/src/locale.rs`.

| Control | Implementation | Evidence |
|---|---|---|
| Consistent manifest policy | `validate_manifest` parses `min_supported_version` and rejects a value newer than the release `version` (`min_supported_version ... is newer than release version ...`). | `crates/updater/src/lib.rs`; updater test `mandatory_flag_and_min_supported_version_are_enforced`. |
| Minimum supported client floor | `check_for_update_at` compares the running version with the declared floor after `candidate > current`; a client below the floor is refused with `UpdateError::ClientTooOld { current, min_supported }` instead of being offered a direct update. | `crates/updater/src/lib.rs`; updater test `mandatory_flag_and_min_supported_version_are_enforced` (below floor, at floor, equal-to-release floor, unset floor). |
| Mandatory release flag | `check_for_update_at` copies `manifest.mandatory` into `CheckOutcome::UpdateAvailable { version, artifact, mandatory }`. `release_dryrun` reports `mandatory update available`. | `crates/updater/src/lib.rs`; `crates/updater/examples/release_dryrun.rs`. |
| Desktop enforcement | `UpdateOffer` carries `mandatory`; `UpdateCheckFinished` selects `update.available_mandatory` and `update.history_available_mandatory`; `RemindUpdateLater` keeps a mandatory offer and sets `update.mandatory_required`; the panel omits the remind button and shows `update.mandatory_notice`; the collapsed badge uses `update.badge_mandatory`; `UpdateProblem::ClientTooOld` is localized via `update.error.client_too_old`. | `apps/desktop/src/app.rs`; `crates/ui-components/src/locale.rs`; desktop test `mandatory_updates_cannot_be_postponed_and_client_floor_is_localized`; EN/AR key and placeholder parity tests. |

Residual risks after this change: the policy applies to direct in-app updates
only and does not force installation on a user (closing the app or staying
offline is not blocked); `ClientTooOld` directs the user to install manually
because the manifest has no download-page field; D-124's download cancellation,
in-memory buffering, stale-generation install race and package-managed
detection/handoff gaps remain open; D-122 owner provisioning is still required
before a production feed can be enabled. Local gate results are recorded in
`AUDIT/FINAL_TEST_EVIDENCE.md` §19; hosted runs on `72f5eca` (code `a56b9e6`
plus docs) passed, including Security `53258035087` 5/5 (`audit`, `codeql`,
`deny`, `gitleaks`, `sbom`). Wave 27 was fast-forward merged into `main` and
hosted verification on `fb087fb` also passed Security `53260197256` 5/5
(`AUDIT/FINAL_TEST_EVIDENCE.md` §20).
