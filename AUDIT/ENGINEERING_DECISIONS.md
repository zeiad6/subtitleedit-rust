# Wave 21 — Engineering Decisions

Decision records for the Wave 21 blocker-resolution and project-completion
work. Historical Wave 20 decisions remain in the repo history and prior
audit files.

## ADR-W21-01 — Wave 20 audits stay a historical snapshot; Wave 21 gets new audit files

- **Context:** `AUDIT/DEFECT_REGISTER.md`, `AUDIT/UPDATED_ROADMAP.md`,
  `AUDIT/ACCESSIBILITY_AUDIT.md` and other Wave 20 documents describe the
  `9ad5efa` snapshot. Rewriting them would lose the audit trail.
- **Decision:** leave Wave 20 audit files unchanged and add Wave 21 files
  (`WAVE21_FINAL_REPORT.md`, `WAVE21_BLOCKER_REGISTRY.md`,
  `WAVE21_PHASE25_MATRIX.md`, `INTEGRATION_STATE.md`,
  `ENGINEERING_DECISIONS.md`, `SESSION_CONTINUITY.md`) plus appendices to
  `AGENT_EXECUTION_LOG.md` and `AGENT_TASK_REGISTRY.md`. README/CHANGELOG are
  current-state files and are updated with a Wave 21 section.
- **Consequences:** history is preserved; readers must use the Wave 21
  documents for current status.

## ADR-W21-02 — Language-aware, confidence-gated forced alignment

- **Context:** prior forced alignment lacked a real engine and any Arabic
  handling; naive word-time spreading guesses on weak recognition.
- **Decision:** implement `align`/`align_with`/`align_segments`/
  `paragraphs_from_segments` with Arabic normalization (diacritics, alef
  variants, punctuation), confidence-based refusal for unrelated recognition,
  and interpolation only between measured anchors. Verify with unit tests and
  a real whisper.cpp Arabic integration test using a checked-in 99,884-byte
  fixture.
- **Alternatives rejected:** naive global distribution of recognized words
  (guesses on bad recognition); bundling a model/runtime (size/licensing);
  wiring a desktop panel in the same diff (would need UI state and GUI proof).
- **Consequences:** accurate library primitive with honest failure; no
  desktop/CLI wiring yet; hosted real-whisper workflow added but unverified.

## ADR-W21-03 — Local translation as a strict process adapter, local-first without cloud fallback on errors

- **Context:** local translation previously did not execute; the product
  privacy gate requires local execution to be default and no silent data
  leakage to cloud.
- **Decision:** add `LlamaCompletion` in `local-providers` as a process
  adapter for `llama-completion` with explicit discovery, deterministic flags,
  hard 4 KiB input / 64 KiB stdout / 8 KiB stderr caps, 120 s timeout,
  process-group cancellation and strict UTF-8/non-empty validation. Add
  `translate_subtitle_local_first`: use local per cue; fall back to cloud
  only when local is absent or returns `NotAvailable`; return `Error::Local`
  for operation errors or blank local output and never call cloud in those
  cases. Expose library-level API plus example; do not wire desktop/CLI.
- **Alternatives rejected:** cloud-first with local fallback (privacy gate);
  auto-downloading/bundling models (size/licensing); wiring unverified UI in
  this diff; adding env-gated external-tool integration tests (hosted
  media-ocr strict log guard rejects "skipping the"; an example avoids that
  and proves execution manually).
- **Consequences:** verifiable CPU-only real-model probe and unit tests; no
  desktop/CLI caller; hosted real-model CI not added (large model download).

## ADR-W21-04 — Local model probe as an example, not an integration test

- **Context:** `ci.yml` `media-ocr` runs with
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` and rejects logs containing
  "skipping the"; any new external-tool-dependent test that skips when no
  model/binary exists would fail that strict job. Bundling a 1.1 GB model is
  not acceptable.
- **Decision:** add `crates/local-providers/examples/translate_local.rs` that
  is run explicitly against a real local runtime/model; unit tests in
  `translation.rs` use fake scripts. Our real probe was run manually and its
  hashes/output recorded in `INTEGRATION_STATE.md`.
- **Consequences:** no strict-suite fixture burden; real execution evidence is
  local/manual, not automatic CI.

## ADR-W21-05 — Hosted Arabic benchmark pinned by commit and content hashes

- **Context:** GitHub-hosted runners do not ship `whisper-cli`; Wave 19
  measured Arabic ASR locally only. Reproducibility requires fixed source,
  dataset revision and model.
- **Decision:** add `.github/workflows/arabic-benchmark.yml` that builds
  whisper.cpp `v1.9.6` from source and checks HEAD equals the peeled commit
  `96ec4d9823e9d0211944172da35f9f29134af990`; downloads FLEURS `ar_eg`
  revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd` TSV and audio tarball
  and verifies SHA-256; downloads `ggml-base.bin` and verifies SHA-256; runs
  real Arabic/English whisper tests strictly (rejecting "skipping the");
  evaluates 30 clips via `evaluate_arabic`; validates report with
  `scripts/verify_arabic_benchmark.py` enforcing clip count, identity,
  non-empty hypotheses, finite rates and generous WER/CER ceilings; uploads
  artifacts and writes summary. Never commit data/models.
- **Alternatives rejected:** trusting unverified rolling "latest" artifacts;
  shipping models in git; claiming the Wave 19 local numbers as hosted proof.
- **Consequences:** workflow is implemented and locally validated against
  Wave 19 reports and a negative report; hosted run is unverified until
  GitHub is reachable and a PR/push run completes. Ceilings are regression
  floors, not accuracy targets.

## ADR-W21-06 — Unsigned Linux `.deb` as the bounded D-019 deliverable

- **Context:** no platform installers exist; no signing certificates or
  secrets; no Windows/macOS toolchain/tooling on this host.
- **Decision:** build an unsigned Debian package (desktop + CLI binaries,
  icons, desktop entry, README, LICENSE; no maintainer scripts) via
  `scripts/build_linux_deb.sh`, verify locally with `dpkg-deb`,
  `desktop-file-validate`, CLI `--version` and a bounded 15 s Xvfb smoke,
  and integrate build/upload/validation into `.github/workflows/release.yml`.
  Do not self-sign; do not add unverified Windows/macOS installer scripts;
  do not create tags or publish.
- **Alternatives rejected:** self-signed artifacts (not trusted signing);
  unverified MSI/DMG scripts; claiming installer coverage from portable
  archives.
- **Consequences:** D-019 partially resolved with real local artifact; signing
  and Windows/macOS remain blocked; hosted `.deb` job unverified due network.

## ADR-W21-07 — APP-04 application-level focus restoration; APP-05 declared blocked

- **Context:** native `rfd` dialogs are blocking and can lose focus position;
  Iced 0.14 exposes no live-region/AccessKit tree, buttons are unfocusable,
  and the host has no screen reader/AT-SPI or window manager.
- **Decision:** save the focused target before each of the nine blocking `rfd`
  dialog sites and restore it after the dialog via
  `focus_after_dialog(saved)` -> `a11y::dialog_return_target(saved, open)`
  (restore saved target only if still in the active ring, else
  `FocusTarget::Editor`); test at application level. Leave APP-05 status
  `BLOCKED_TECHNICAL` with no support claim; keep Phase 2.5 `PARTIAL`.
- **Alternatives rejected:** claiming screen-reader support without a
  mechanism/test; fabricating a live-region wrapper over plain Iced text
  without framework announcement support; claiming GUI verification from
  unit tests.
- **Consequences:** improved keyboard focus restoration in code; per-platform
  native dialog behavior and screen-reader behavior remain unverified.

## ADR-W21-08 — Honest network-outage classification for push/CI and dependency audits

- **Context:** GitHub was unreachable throughout the final part of the
  session (`curl` timeout, `git ls-remote` timeout, `gh auth status` timeout).
- **Decision:** commit and record everything locally; report push/PR/hosted
  CI/Arabic benchmark/release dry run as NOT RUN / BLOCKED_EXTERNAL_RESOURCE;
  record the cargo audit/RustSec fetch failure and cargo deny timeout as
  BLOCKED, not pass; add three rows to error memory with explicit columns and
  verify them. Do not retry indefinitely, do not fake run URLs, do not claim
  local tests substitute for hosted runs.
- **Alternatives rejected:** waiting/polling without progress; marking audit
  as clean when advisory DB could not be fetched; pushing pages of docs-only
  commits later just to trigger CI.
- **Consequences:** final state is complete locally and honestly blocked on
  external network; next session resumes at push/PR/CI verification.
- **Follow-up:** offline cached supply-chain verification later passed for
  both audit and deny while online refresh remained blocked; see ADR-W21-10.
  GitHub connectivity returned later on 2026-12-26: the branch was pushed, PR
  #48 opened, hosted CI/benchmark/Security/Release runs executed, the online
  advisory refresh passed, and the outage wording in this record is preserved
  as history only; see ADR-W21-11 and ADR-W21-12.

## ADR-W21-09 — Status vocabulary and approvals

- **Decision:** use only the mandated status vocabulary in Wave 21 audit
  tables; preserve original D-ID meanings (D-015 = upstream credential leak,
  not visual search; D-018 = media panel/transport with audible residual).
  No tag/release/publication, no paid inference, no secrets exposed, no
  force-push or destructive git; no signing keys invented; D-033 stays
  `BLOCKED_EXTERNAL_AUTHORIZATION`.
- **Consequences:** all Wave 21 claims are evidence-bounded; owner approval
  remains required for publication, paid calls, signing and upstream actions.

## ADR-W21-10 — Offline cached supply-chain verification while online refresh stays blocked

- **Context:** GitHub remained unreachable on 2026-12-26 (18:21Z, 18:24Z,
  18:30Z probes), so online `cargo audit --file Cargo.lock` and `cargo deny
  check` could not fetch fresh advisory data. Local caches existed:
  `/root/.cargo/advisory-db` and the cargo-deny advisory DB cache, both at
  commit `6c06395c4661f1b5e775137d274fe4a5b7bab578` dated 2026-12-23.
- **Decision:** run and record offline verification with
  `cargo audit --file Cargo.lock --no-fetch` and `cargo deny --offline check`
  as cached-DB evidence, clearly labelled with the cache commit/date; keep
  online refresh `BLOCKED` and D-030/D-055 `BLOCKED_EXTERNAL_RESOURCE` for
  upstream fixed releases. Do not present the offline pass as a fresh online
  audit or as resolving either advisory.
- **Results:** audit exit 0 (1,689 advisories, 451 dependencies, 2 allowed
  warnings: `ttf-parser 0.25.1` RUSTSEC-2026-0192, `lru 0.16.4`
  RUSTSEC-2026-0253); deny `--offline check` exit 0 (`advisories ok, bans ok,
  licenses ok, sources ok`; warnings only for 21 duplicate versions and 2
  unmatched license allowances). Offline advisories run gathered 340 crates
  with 0 findings and filtered the optional `iced_wgpu`/`cryoglyph`/`lru`
  branch from the checked graph.
- **Operational notes:** cargo-deny 0.22.3 global flags (`--offline`, `-L`)
  must precede the subcommand (`cargo deny check advisories -L debug` exits 2;
  `CARGO_NET_OFFLINE=true` alone still attempted advisory fetch and timed
  out). Both failures were recorded in error memory; total 415 rows at that
  point (423 after later hosted-fix rows; see ADR-W21-15 and ADR-W21-16).
- **Consequences:** local supply-chain evidence is present and reproducible;
  it remains supporting cached-DB evidence after connectivity returned (see
  ADR-W21-12 for the online refresh PASS); D-030/D-055 remain
  `BLOCKED_EXTERNAL_RESOURCE` pending upstream fixed releases.

## ADR-W21-11 — Hosted verification restored; hosted failures repaired in two fix commits

- **Context:** GitHub connectivity returned during the session; branch
  `engineering/wave21-integration` was pushed and PR #48 opened (head
  `56ff2d6`, base `main@d412c9a`). Hosted CI, Arabic benchmark, Security and
  Release (`dry_run=true`) runs exposed real defects: Windows compile of Unix
  test helpers, a stdout-cap/SIGPIPE exit-141 race in the `LlamaCompletion`
  test, the strict media-ocr step missing `forced-alignment` exclusion/loud
  rerun, a Python validator invoking path-unsafe direct file args, HTTPS
  curl warnings, and finally a Windows-only unused `File` test import.
- **Decision:** fix each observed failure at the root, verify locally, push,
  and re-run hosted workflows; record every new hosted failure in error
  memory with explicit columns; update stale "network outage / NOT RUN"
  statements in audit docs to the actual run history instead of deleting the
  outage history. Dispatch `release.yml -f dry_run=true` and `security.yml`
  only for the code head (never a tag or publication).
- **Fixes:** `dd30c0abfd3db6651a8ce07a4b013d64dd9ba6b1` (forced-alignment
  `#[cfg(unix)]` helpers; `translation.rs` checks `stdout_exceeded` before
  non-zero status; `ci.yml` strict-step exclusion plus loud ungated rerun for
  `asr-engine` + `forced-alignment`; validator reads JSON from stdin;
  `arabic-benchmark.yml` curls pin `--proto '=https' --proto-redir '=https'`;
  USER_GUIDE accuracy rows); `6c9bd4cfe46666d68ba2070818961acb5219e961`
  (drop Windows-unused `File` import in `translation.rs` tests).
- **Observed outcomes:** see `AUDIT/INTEGRATION_STATE.md` for run IDs, job
  matrices and timestamps. `56ff2d6`: CI failed (6 failed jobs: `clippy`,
  `check`, `test` on Windows, `test` on Ubuntu, `macos`, `media-ocr`), Arabic
  benchmark passed, Security 5/5 passed, Release failed only because
  `build (aarch64-apple-darwin)` was cancelled. `dd30c0a`: CI 10/11 success
  (only Windows clippy unused `File`), Arabic benchmark passed, macOS job
  passed (confirming the SIGPIPE race fix), media-ocr passed; Security
  completed `cancelled` with `audit`/`deny`/`gitleaks`/`sbom` success and
  `codeql` cancelled; Release again failed only at cancelled
  `build (aarch64-apple-darwin)` while Linux/Windows/x86_64 macOS builds
  succeeded and uploaded `subtitle-edit_0.1.0_amd64.deb`; SonarCloud external
  check still reports "last analysis has failed" (not a required gate; fixes
  from its `56ff2d6` annotations are in `dd30c0a`). `6c9bd4c`: Arabic benchmark
  passed; CI `51996018694` completed failure with 10/11 jobs success (all
  Windows/Linux jobs incl. Windows clippy, plus desktop, media-ocr and
  benchmark; `macos` cancelled 19:34:09Z by runner scarcity); Security
  `51996064890` completed success 5/5 (`codeql` finished 19:38:20Z); Release
  `51996055721` completed failure after all four target builds and `sbom`
  succeeded, solely because aggregate `release` validation hit the `.deb`
  content-check SIGPIPE bug (fixed in `cd4bfdf`; ADR-W21-15). `cd4bfdf`:
  CI `51998569786` completed success 11/11 (including `macos` 19:42:25Z);
  Arabic benchmark `51998569771` success; Release `51998580954` completed
  success 6/6 (all four builds, `sbom`, `release` validation 19:49:49Z);
  Security `51998589677` completed success 5/5 (`codeql` 19:53:33Z).
- **Consequences:** hosted verification is real and evidence-linked; Windows
  clippy was the last code defect fixed in `6c9bd4c`; the only remaining
  release-pipeline defect was the validation SIGPIPE bug fixed in `cd4bfdf`.
  Residual external failures (SonarCloud status) are reported as external
  statuses, not hidden.

## ADR-W21-12 — Online refreshed supply-chain audit supersedes offline-only freshness

- **Context:** once GitHub was reachable, online `cargo audit --file
  Cargo.lock` and `cargo deny check` succeeded at 2026-12-26T18:48:46Z,
  fetching advisory DB commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`
  dated 2026-12-24T13:07:25+01:00.
- **Decision:** record the online PASS as the current freshness evidence
  (`/tmp/opencode/wave21-audit-online.log` 831 bytes SHA-256
  `aa5935b1f01f41ec2a6bf481ab182deba4331a1e321074374302d66767cdb7e1`;
  `/tmp/opencode/wave21-deny-online.log` 112,867 bytes SHA-256
  `bfe47a141f58866d6e03402e32ef848f13266cf2457106cfb5c7349ebb1ea8df`
  — same hash as the offline log), keep offline logs as supporting evidence,
  and still keep D-030/D-055 `BLOCKED_EXTERNAL_RESOURCE` because upstream
  fixed releases do not exist.
- **Results:** online `cargo audit` loaded 1,691 advisories, scanned 451
  dependencies, exit 0 with the same 2 allowed warnings (`ttf-parser 0.25.1`
  RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253); online `cargo deny
  check` exit 0 with only 21 duplicate-entry and 2 unmatched-license
  allowances. Hosted Security `audit` and `deny` jobs also pass.
- **Consequences:** online freshness is verified; only upstream fixed
  releases (and the optional `cryoglyph` compatibility) keep D-030/D-055
  open. No dependency change was made.

## ADR-W21-13 — Hosted runner scarcity classified external; no partial green claimed

- **Context:** two hosted Release dry runs (`51992493492` at `56ff2d6`,
  `51995270477` at `dd30c0a`) built the Linux `.deb`, Windows archive and
  both macOS archives except `build (aarch64-apple-darwin)`, which was
  cancelled without a log after waiting for a hosted runner; because that
  matrix leg did not succeed, the dependent `sbom` and `release` validation
  jobs were skipped and both runs concluded `failure` (the `dd30c0a` run also
  listed `build (x86_64-apple-darwin)` success). On `6c9bd4c` the CI `macos`
  job stayed `queued` while all ten other CI jobs completed success
  (including the fixed Windows `clippy`), and Security `codeql` stayed
  `in_progress` after `audit`/`gitleaks`/`deny`/`sbom` passed.
- **Decision:** classify these cancellations/queues as external hosted-runner
  availability, not code failures and not a green run. Record the exact job
  states; keep D-019 `PARTIALLY_RESOLVED`, D-033
  `BLOCKED_EXTERNAL_AUTHORIZATION`, and D-022 `BLOCKED_EXTERNAL_RESOURCE`.
  Do not re-run destroyed/cancelled runs indefinitely or mark cancelled jobs
  as passes.
- **Consequences:** hosted evidence is complete for `56ff2d6` and `dd30c0a`
  and later runs confirmed these were external runner-availability states; on
  `6c9bd4c` CI `macos` was eventually cancelled 19:34:09Z while Security
  `codeql` finished success 19:38:20Z, and all four Release builds plus `sbom`
  succeeded. On `cd4bfdf` runners were available: CI `51998569786` success
  11/11 (`macos` 19:42:25Z), Arabic benchmark `51998569771` success, Release
  `51998580954` success 6/6 (final validation of the `.deb` check patch),
  Security `51998589677` success 5/5 (`codeql` 19:53:33Z), and recorded in
  `AUDIT/INTEGRATION_STATE.md`.

## ADR-W21-14 — Windows clippy unused import fixed; error memory extended

- **Context:** hosted `clippy (windows-latest)` at `dd30c0a` failed with
  `error: unused import: File` at `crates/local-providers/src/translation.rs:707`
  while Linux clippy passed because the test's file-reading branch is
  `cfg(unix)`-gated. The earlier hosted-fix commits already handled the first
  wave of failures (`dd30c0a`); this was the last code defect.
- **Decision:** replace `use std::fs::{self, File};` with `use std::fs;` and
  call `fs::File::open(&log)` in commit
  `6c9bd4cfe46666d68ba2070818961acb5219e961`; record the root cause and fix in
  error memory with explicit columns; re-run hosted CI/Arabic benchmark and
  re-dispatch Security/Release. Also record the arm64-host inability to
  execute the hosted amd64 `.deb` (no x86_64 dynamic loader) as a verification
  limitation, not a package failure.
- **Results:** local `cargo fmt --all -- --check`, `cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` and `cargo test -p
  local-providers --lib --locked` (15 passed) passed; hosted CI run
  `51996018694` `clippy (windows-latest)`, `check (windows-latest)` and
  `test (windows-latest)` completed success, and CI run `51998569786` at
  `cd4bfdf` completed success 11/11 including `macos`; error-memory total
  423 rows after the release validation SIGPIPE row (ADR-W21-15) and the
  flaky script-test row (ADR-W21-16).
- **Consequences:** Windows compile/clippy/test evidence is green at `6c9bd4c`
  and `cd4bfdf` CI is fully green 11/11; earlier pending jobs were
  runner-queue items, not known code defects.

## ADR-W21-15 — Release validation `.deb` content check failed on SIGPIPE; fixed in `cd4bfdf`

- **Context:** Release dry run `51996055721` (`6c9bd4c`) completed every build
  (`aarch64-apple-darwin` 19:30:50Z, Linux 19:30:12Z, Windows 19:31:29Z,
  `x86_64-apple-darwin` 19:35:30Z) and `sbom` 19:35:55Z, then its `release`
  validation job failed 19:36:13Z with "The .deb is missing the desktop
  binary" although the artifact contained it. Root cause in
  `.github/workflows/release.yml` under `set -euo pipefail`:
  `dpkg-deb --contents "$DEB" | grep -q './usr/bin/subtitle-edit-desktop$'`
  lets `grep -q` exit on first match and close the pipe; `dpkg-deb` then dies
  with SIGPIPE (exit 2; log `/tmp/opencode/w21-logs/release-6c9bd4c-failed.log`),
  which `pipefail` turned into a step failure. The same capture-then-grep
  pattern was already used in `scripts/verify_linux_deb.sh`.
- **Decision:** capture the listing once (`DEB_CONTENTS="$(dpkg-deb --contents
  "$DEB")"`) and test both binary paths with here-strings (`grep -q ...`
  <<<"$DEB_CONTENTS"`), avoiding an early-closing pipe; commit `cd4bfdf`
  (`fix(release)`), re-dispatch tagless dry run `dry_run=true` only (never a
  tag or publication), and record the root cause/fix in error memory with
  explicit columns (row `22005ab4-8323-446b-a8f4-e6aea7a59a97`, category
  `ci-validation`).
- **Results:** local YAML parse and `bash -n` of the extracted validation
  step PASSED; patched check re-run locally on the hosted amd64 `.deb`
  PASSED; hosted re-run `51998580954` at `cd4bfdf` completed **success 6/6**:
  all four builds succeeded (Linux 19:42:36Z, `aarch64-apple-darwin`
  19:42:55Z, Windows 19:43:49Z, `x86_64-apple-darwin` 19:49:06Z), `sbom`
  19:49:33Z and aggregate `release` validation 19:49:49Z; error memory total
  422 rows at that point (423 after the later flaky script-test row,
  ADR-W21-16).
- **Consequences:** the workflow bug is fixed and verified on hosted runners;
  the release dry-run pipeline now completes end-to-end including aggregate
  artifact validation. D-019/D-033 remain bounded by the actual remaining
  limits (unsigned package, no Windows/macOS installers, no
  tag/publication approval).

## ADR-W21-16 — Docs-only head CI exposed an `ETXTBSY` race in translation tests; serialized

- **Context:** docs-only head `322a635` ran CI `52000536122` and Arabic
  benchmark `52000536118`. Arabic benchmark `52000536118` completed
  **success** 20:00:59Z. CI `52000536122` at 20:02:26Z had 9 jobs success,
  `media-ocr` failed 19:59:07Z, and `macos` stayed queued (runner
  availability); the run later concluded **cancelled** because `macos` never
  ran. Job `media-ocr` (job `160779496734`, log saved at
  `/tmp/opencode/w21-logs/ci-322a635-media-ocr-job.log`) failed
  `local-providers` 14 passed / 1 failed:
  `translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt`
  panicked at `crates/local-providers/src/translation.rs:833` because the
  spawned fake script returned `Text file busy (os error 26)` instead of
  exiting 3. Root cause: tests run in parallel threads, and `fake_binary`
  writes an executable `#!/bin/sh` script with `fs::write` while other tests
  fork/exec; a forked child inherits the open write descriptor, so `execve`
  of that script returns `ETXTBSY`. The same test passed on the previous five
  hosted runs; the failure is a real test race, not a code-product defect and
  not an external outage.
- **Decision:** record the failure in error memory with explicit columns and
  fix the test race in `crates/local-providers/src/translation.rs`: add a
  module-level `static SCRIPT_TEST_LOCK: Mutex<()>` with
  `exclusive_script_test()` (poison-tolerant) and acquire it at the start of
  every test that creates or executes fake scripts (10 `unix` tests), so
  script creation and spawning never overlap within the test process; the
  lock, guard function and `Mutex`/`MutexGuard` imports are `#[cfg(unix)]` so
  Windows builds do not see dead-code or unused-import warnings. Commit as a
  fix commit `5e8f408a6bed3b281e1c88f2a55d4b63cc5ede4f` on top of `322a635`
  with audit-doc updates; do not weaken the test, skip it, or disable strict
  CI.
- **Results:** `cargo fmt --all -- --check` PASSED; `cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` PASSED; `cargo test
  -p local-providers --lib --locked -- --test-threads=16` PASSED 15/15 five
  times in a row (each ~0.44 s; `/tmp/opencode/wave21-local-providers-lock-tests.log`,
  exit 0); `cargo test --workspace --locked` at `5e8f408` PASSED exit 0
  with 2,851 tests passed, 0 failed, 0 ignored over 68 result lines
  (`/tmp/opencode/wave21-5e8f408-tests.log`; no new test and no production
  code change). Error-memory row category `ci-flaky-test`, total **423**
  rows. Hosted CI run `52001463964` at `5e8f408` completed **success 11/11**
  at 20:07:49Z (`media-ocr` 20:06:48Z, `macos` 20:07:31Z) and Arabic
  benchmark `52001463968` completed **success** 20:08:54Z. These results and
  the final docs-only head runs are recorded in the session handoff and
  `AUDIT/INTEGRATION_STATE.md`.
- **Consequences:** the `ETXTBSY` race is removed deterministically for the
  translation test module without changing production adapter behavior
  (spawn failure still maps to `NotAvailable` with the OS error text). CI
  strictness is unchanged. The docs-only `322a635` CI run `52000536122`
  remains recorded as `cancelled` (10th job `media-ocr` failed on the flaky
  test; `macos` never ran) and is not claimed green.

## ADR-W21-17 — CLI `align`/`translate` subcommands wired local-only; desktop stays out of scope

- **Context:** D-017 and D-094 remained `PARTIALLY_RESOLVED` because the
  forced-alignment engine and the `LlamaCompletion` local translation adapter
  had no product caller. The Wave 21 diff was kept bounded; desktop panels
  would need new UI state, localized strings, cancellation/undo and GUI
  verification that cannot be exercised on this headless arm64 host.
- **Decision:** wire both capabilities into `apps/cli` as new subcommands in
  commit `1892565` (`feat(cli): wire local forced alignment and local-first
  translation`; 5 files, +1127/−6):
  - `align <AUDIO> <TRANSCRIPT> --language <LANG>` with optional
    `-o/--output` (default `<audio stem>.aligned.srt` beside the audio),
    `--to` (default `srt`), paired `--whisper-cli`/`--whisper-model`
    (falling back to `SUBTITLE_RUST_WHISPER_CLI`/`SUBTITLE_RUST_WHISPER_MODEL`
    and `PATH`), `--force`. The transcript wording is kept and only timings
    come from `whisper-cli`; a blank transcript is refused before running;
    exit 0 written, 2 nothing written.
  - `translate <FILE> --to <LANG>` with optional `-o/--output` (default
    in-place), `--format` (requires `--output`), `--llama-completion`,
    `--llama-model` (env/`PATH` discovery), `--force`. The CLI configures no
    cloud provider — a `NoCloud` wrapper refuses cloud fallback, so a
    missing local runtime/model is an explicit error; exit 0 written, 2
    nothing written.
- **Rejected alternatives:** cloud fallback for `translate` (violates the
  `LOCAL DATA NEVER LEAVES THIS DEVICE` gate); adding desktop panels without
  GUI verification; bundling a runtime or model (size/licensing).
- **Verification:** local gate at `1892565`: `cargo fmt --all -- --check`,
  workspace clippy `--all-targets --locked -- -D warnings`, `cargo check
  --workspace --all-targets --locked`, `RUSTDOCFLAGS='-D warnings' cargo doc
  --workspace --no-deps --locked` PASSED; `cargo test --workspace --locked`
  PASSED **2867 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-cli-workspace-test.log`) — CLI library 35 tests and
  `apps/cli/tests/cli.rs` 20 end-to-end tests (+16 net new; fake
  `whisper-cli`/`llama-completion` scripts staged with `write_script` and
  serialized via `test_support::retry_while_text_busy` for hosted `ETXTBSY`).
  Real-tool CLI smoke PASSED locally (`/tmp/opencode/wave21-cli-smoke/`):
  `align` with whisper.cpp v1.9.6 `whisper-cli` + `ggml-base.bin` wrote
  `aligned.srt` (85 bytes, SHA-256
  `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`, cue
  `00:00:00,040 --> 00:00:02,000`, `كَيْفَ حَالُكَ يَا صَدِيقِي`); `translate`
  with `/usr/bin/llama-completion` + Qwen2.5-1.5B-Instruct Q4_K_M wrote
  `translated.srt` (58 bytes, SHA-256
  `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`, cue
  `00:00:00,500 --> 00:00:02,000`, `مرحبا، صديقي.`).
- **Hosted results:** Arabic benchmark `52005209072` **success** 20:41:48Z
  (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372`). CI `52005209069`: 10/11 jobs success by 20:39:07Z;
  `macos` cancelled 20:51:33Z after 15m01s with zero steps ("not acquired by
  Runner of type hosted"; runner availability, recorded in error memory
  `6e79cf9e-505b-4827-afab-3bcb38722890`, total 425). No code/workflow
  change was made for the runner stall; a new docs-only head triggers fresh
  runs and `gh run rerun --failed` is the fallback.
- **Consequences:** D-017 and D-094 remain `PARTIALLY_RESOLVED`: engine and
  CLI `align`/`translate` verified; desktop wiring and runtime/model bundling
  remain open. No cloud provider is reachable from the CLI `translate` path.

## ADR-W21-18 — CI macOS job pinned to `macos-15-intel` after arm64 runner acquisition stalls

- **Date:** 2026-12-26
- **Status:** accepted
- **Context:** PR #48 merged into `main` as `d811e41`. The merge-commit CI
  run `52008242083` passed 10/11 jobs, but its `macos` job
  (`runs-on: macos-latest`, a GitHub-hosted macOS arm64 runner) was cancelled
  at 21:17:49Z after 15m01s with zero steps (`steps: []`); the check-run
  annotation read "The job was not acquired by Runner of type hosted even
  after multiple attempts" and "Due to capacity constraints, jobs targeting
  macOS arm64 runners may experience longer queue times." `gh run rerun
  52008242083 --failed` was cancelled again at 21:35:59Z after 15m00s with
  zero steps. Earlier PR head `902424f` had passed `macos` on the arm64
  runner at 21:00:59Z, so this was intermittent external capacity, not a
  code failure; rows `6e79cf9e-505b-4827-afab-3bcb38722890` and
  `4af3f554-fd23-4958-b4c2-f721cebe8e04` record the occurrences.
- **Decision:** pin CI's `macos` job to `runs-on: macos-15-intel` (Intel
  image already used by `release.yml` for the x64 macOS build). Keep job
  id/name `macos` so the required branch-protection context is unchanged,
  and keep the exact clippy/check/test commands with `-D warnings`.
- **Alternatives rejected:** keeping `macos-latest` and rerunning
  indefinitely (stalls block CI and required checks); removing the macOS job
  or adding `continue-on-error` (would disable real macOS coverage);
  switching to `macos-26-intel` without need (newer image not required by
  the workspace); moving macOS coverage only to `release.yml` (loses PR
  signal).
- **Verification:** PR #49 (`f301717`) CI `52012493285` passed 11/11, with
  `macos` acquired for 10 steps from 21:39:12Z and completed success
  21:52:03Z (12m51s); Arabic benchmark `52012493310` passed; SonarCloud
  passed. Merged as `333714e` at 21:53:16Z. `main@333714e` CI
  `52014124777` passed 11/11 with `macos` 21:55:57Z–22:10:15Z and Arabic
  benchmark `52014124719` passed 21:56:23Z.
- **Consequences:** CI's required `macos` context validates macOS x64
  compilation/tests reliably; arm64 macOS remains covered only by the
  release workflow's `macos-latest` build. If `macos-15-intel` capacity also
  stalls, revisit labels without changing the required check name.

## ADR-W21-19 — Desktop local translation as an explicit provider choice, no cloud fallback

- **Date:** 2026-12-27
- **Status:** accepted
- **Context:** Wave 21 added the `LlamaCompletion` local adapter and
  `translate_subtitle_local_first` and wired them into the CLI `translate`
  subcommand (`1892565`), leaving the desktop AI panel cloud-only (D-017,
  D-094; blocker registry local-translation entry "No desktop caller yet").
  The panel already had endpoint/consent/privacy-gate state, a 200-cue /
  20,000-character cap, cancellation and single-undo application.
- **Decision:** add an explicit `TranslationProviderKind` (`Cloud` default,
  `Local`, `snake_case` serde) with `ai_provider`/`ai_llama_binary`/
  `ai_llama_model` preferences (old files load as Cloud; paths trimmed in
  `sanitized()`). The Local path runs `translate_subtitle_local_first` with
  a `CancellableLocal` adapter and a `NoCloud` wrapper so no cloud provider
  is configured or called — no fallback from the desktop Local provider.
  Local needs no endpoint, consent or disclosure, enforces the provider's
  4096-byte per-cue limit before a task starts, runs on the blocking pool
  with its own `ai_local_cancel` token (shared `cancel_ai_run()` stops
  either run), and applies results as one undo step. Cloud behavior is
  unchanged. Runtime and model are not bundled; a missing binary/model is an
  explicit error.
- **Alternatives rejected:** a single "AI" toggle that silently falls back
  to cloud (violates the local-only intent and would bypass the privacy
  gate); reusing the cloud cap of 20,000 characters for local cues (the
  provider enforces 4096 bytes); bundling `llama-completion` and a GGUF
  model (size/licensing, deferred as before); running the local process on
  the UI thread (blocks the iced event loop during model load).
- **Verification:** PR #56 (`0233b36`) local gate: fmt, workspace clippy
  `-D warnings`, `cargo test --workspace --locked` — 2883 passed, 0 failed,
  0 ignored, 68 result lines (desktop 316, ui-components 43), including 8 new
  desktop tests (preferences round-trip/trim, local run without endpoint or
  consent, per-cue order, cancellation applying nothing, missing model with
  no cloud fallback, >4096-byte cue refused before a task starts, workspace
  local run). PR #56 head CI `52037404401` 11/11 and Arabic
  `52037404335` success; merged as `40a6c1d` at 2026-12-27T01:29:56Z;
  `main@40a6c1d` Arabic `52038262690` success. English/Arabic locale keys
  added (11 keys); accessibility focus ring covers the two new fields.
- **Consequences:** both forced alignment (PR #54) and local translation
  (PR #56) now have desktop callers; D-017/D-094 remain `PARTIALLY_RESOLVED`
  for runtime/model bundling and the remaining OCR/ASR/TTS gaps. The desktop
  Local provider never reaches the network even when a cloud endpoint is
  configured.

## ADR-W22-01 — Windows installer built with NSIS 3 Unicode, unsigned, optional associations off by default

- **Context:** D-019 required platform installers; no Authenticode certificate
  is available (owner-held), and `makensis` on Linux enables syntax/smoke
  checks while the same script runs on the hosted Windows runner.
- **Decision:** `packaging/windows/subtitle-edit.nsi` (NSIS 3 Unicode, LZMA
  solid) installs desktop + CLI, README and LICENSE under
  `%ProgramFiles%\ZeidexSoft\Subtitle Edit`, registers Add/Remove Programs and
  Start Menu always, and makes the desktop shortcut and 12 file associations
  opt-in (`/o`, unchecked by default). The uninstaller removes only
  associations still pointing at this install, preserving later user changes.
  `scripts/verify_windows_installer.ps1` asserts `NotSigned`, runs silent
  install, checks files/shortcuts/registry, runs installed `--version`/`--help`
  and silent uninstall.
- **Alternatives rejected:** Inno Setup (different syntax; no local lint/compile
  on Linux), WiX/MSI (heavier; more moving parts), MSIX (signing/certificate
  requirement), signing (no certificate).
- **Verification:** local `makensis` smoke (stub setup 532,114 B, `MZ`, 7z
  members); hosted Windows runner setup 8,186,272 B sha256 `6f7255a8…`,
  `NotSigned`, install/verify/uninstall log line `windows installer verified`.
- **Consequences:** SmartScreen warns on unknown publisher; only headless CLI
  and installer mechanics are verified on Windows, not GUI interaction.

## ADR-W22-02 — macOS DMG built natively with ad-hoc signing; no notarization

- **Context:** no macOS host locally and no Developer ID identity; hosted
  `macos-15` (arm64) and `macos-15-intel` (x64) runners have `codesign` and
  `hdiutil`.
- **Decision:** `scripts/build_macos_dmg.sh` assembles `Subtitle Edit.app`
  (`com.zeidexsoft.subtitle-edit`, min 11.0, both binaries, `AppIcon.icns`
  from `assets/branding/logo.icns`, document type declarations), signs ad-hoc
  (`codesign --sign -`), verifies with `codesign --verify`, builds a UDZO
  `.dmg` with an `/Applications` symlink, verifies with `hdiutil verify`,
  mounts it and runs both binaries.
- **Alternatives rejected:** third-party DMG tools (extra unpinned
  dependency), Developer ID signing + notarization (no credentials; D-019),
  a raw `.app` zip only (worse install ergonomics).
- **Verification:** hosted arm64/x64 logs: ad-hoc signing, `hdiutil: verify
  ... VALID`, mounted binaries report `0.1.0`; `SHA256SUMS` 38/38 locally.
- **Consequences:** Gatekeeper warns; Finder double-click document opening is
  not handled without Apple-event FFI (D-105); GUI interaction unverified.

## ADR-W22-03 — Linux ships unsigned `.deb` and `.rpm`; AppImage evaluated and skipped

- **Context:** the desktop shell is iced and loads X11/Wayland client libraries
  at runtime; `.deb` existed from Wave 21, RPM distros need an RPM package, and
  AppImage runtime/FUSE behavior cannot be verified on this arm64 host.
- **Decision:** keep `dpkg-deb` `.deb` (now all 8 hicolor icon sizes 16–512),
  add `rpmbuild` `.rpm` with `AutoReqProv: no` and explicit `Requires`
  mirroring the `.deb`, both containing both binaries, desktop entry, icons and
  docs. Skip AppImage/Flatpak/Snap: bundling and validating runtime X11/Wayland
  and FUSE requirements is not possible here, and an unverified packaging claim
  is worse than none.
- **Alternatives rejected:** AppImage (unverifiable runtime bundling),
  Flatpak/Snap (extra runtimes/registries unverified), static linking (GTK/
  system libraries not static in this workspace).
- **Verification:** hosted Ubuntu release build produced `.deb` 10,421,294 B and
  `.rpm` 10,430,432 B, validated metadata/contents/icons/extracted CLI version
  0.1.0; local arm64 stub packages inspected; `release-validation` SHA256SUMS
  38/38.
- **Consequences:** `.rpm` is `IMPLEMENTED_UNVERIFIED` for installation on
  Fedora/RHEL/openSUSE; packages are unsigned; no AppImage is shipped.

## ADR-W22-04 — Deterministic dependency-free brand asset pipeline

- **Context:** the project needed a real logo/icon set and installer artwork
  without adding Node/sharp, Rust image crates, or macOS-only `iconutil`.
- **Decision:** `assets/branding/render-icons.sh` uses ImageMagick 7 to render
  stripped 8-bit PNG sizes 16–1024, the `.ico`, `.rgba`, wordmark PNGs and NSIS
  BMPs from SVG masters; `assets/branding/make_icns.py` (Python stdlib only)
  assembles the 11-slot `.icns` from fixed inputs derived from the script
  directory (after SonarCloud flagged argv-backed paths as path traversal).
  Committed binary exports are the packaging source of truth; `BRAND.md`
  documents palette, files and consumers.
- **Alternatives rejected:** Node `sharp`/icon toolchains (extra ecosystem),
  Rust image/ico crates (extra dependency for a build-time task), `iconutil`
  (macOS-only), hand-edited binaries (non-reproducible).
- **Verification:** `render-icons.sh` run twice produced identical SHA-256 for
  every export; `logo.ico` 7 frames 352,878 B; `logo.icns` 11 slots 78,780 B;
  PR #58 SonarCloud green after `c8fdd07`.
- **Consequences:** pixel rasterization depends on the host ImageMagick/FreeType
  SVG delegate; committed outputs keep builds independent of that delegate.

## ADR-W22-05 — README as product page and real screenshot CI on Xvfb

- **Context:** README described an early skeleton; screenshots had to be real
  (no mockups) and reproducible by CI.
- **Decision:** rebuild README as the product page (`<picture>` light/dark
  wordmark, badges, committed real bilingual screenshots, installer matrix,
  CLI reference, architecture, measured limits, evidence links). CI desktop job
  installs `imagemagick` and `xdotool`, starts an explicit `Xvfb :99` at
  1280×820, waits for `xdotool getdisplaygeometry` readiness before launching
  the shell (fixing an `XOpenDisplayFailed` race), fails on early exit/panic
  logs, captures initial and row-2-selected windows with `import`, and uploads
  `desktop-shell-screenshots` via pinned
  `actions/upload-artifact@cf430e03…` (v7.0.2).
- **Alternatives rejected:** no screenshots (less honest product surface),
  generated/mock screenshots (fabrication), unpinned upload action (supply
  chain), hard-coded sleep (flaky).
- **Verification:** hosted PR #60 and `main` desktop jobs uploaded artifact ID
  17953674029 (206,152 B) with identical hashes for the two 1280×820 PNGs;
  README relative links 25/25 valid.
- **Consequences:** screenshots are Linux/Xvfb only; Windows/macOS GUI
  screenshots remain unverified.

## ADR-W22-06 — Desktop CLI flags for file opening and headless version/help

- **Context:** installers and smoke tests need a way to launch the desktop on a
  specific file and to query version/help without an X server or display.
- **Decision:** `apps/desktop/src/main.rs` accepts a positional `FILE`
  (falling back to `SUBTITLE_RUST_OPEN_FILE`), and `--version`/`-V` plus
  `--help`/`-h` print and exit before any window/display initialization; five
  unit tests cover the parser and fallbacks.
- **Alternatives rejected:** environment-only file opening (less discoverable),
  window-required version/help (breaks headless verification on Windows/macOS
  runners).
- **Verification:** hosted installer checks run installed `subtitle-edit-cli` and
  `subtitle-edit-desktop` `--version`/`--help`; local workspace tests 2888
  passed.
- **Consequences:** Finder/Explorer double-click document delivery still
  depends on OS file arguments; Finder Apple events remain unsupported (D-105).

## ADR-W22-07 — Release dry run remains tagless; publication stays owner-gated

- **Context:** D-033 requires proving the release pipeline without publishing.
- **Decision:** keep `release.yml` dispatchable with `dry_run=true`; the publish
  and provenance attestation steps stay gated on version tags and were skipped
  in the dry run. No tag was created and no GitHub Release was published.
- **Verification:** hosted dry run `52055396723` 6/6 on `main@16fa6e2` with
  `release-validation` artifact verified 38/38 locally; `git tag -l` and
  `gh release list` empty.
- **Consequences:** D-033 remains `BLOCKED_EXTERNAL_AUTHORIZATION` until the
  owner explicitly authorizes a version tag push.

## ADR-W23-01 — Desktop visual system lives in `theme.rs` with token pairs and WCAG tests

- **Context:** the iced shell rendered panels with ad-hoc colours, spacing and
  button styles; Wave 22 had a brand palette but no implemented UI token set.
- **Decision:** add `apps/desktop/src/theme.rs` with `DARK` and `LIGHT`
  `Tokens` (canvas, surface, alt, border, text, muted, subtle, accent, amber,
  danger, success, soft variants, on-accent variants), geometry constants
  (`SPACE_XS=4`, `SPACE_SM=6`, `SPACE_MD=10`, `RADIUS_SM=4`, `RADIUS_MD=6`,
  `RADIUS_PILL=10`, `COL_NUMBER_W=46`, `COL_TIME_W=102`, `COL_DURATION_W=58`,
  `SIDE_PANEL_W=380`; grid `app::ROW_HEIGHT=28` unchanged), style helpers (`menu_bar`, `strip_bar`,
  `panel`, `subpanel`, `grid_header`, `status_bar`, pill/button/input/pick_list/
  checkbox/callout/divider styles, `grid_row`) and `danger_text()`. `Theme`
  maps iced palette roles onto the tokens; unit tests assert WCAG 2.1 AA
  contrast (`>= 4.5:1`) for text, muted, subtle, accent, warning, danger and
  on-accent pairs on canvas/surface/alt in both themes.
- **Alternatives rejected:** moving tokens into `crates/ui-components` (would
  couple a framework-neutral crate to iced types); keeping per-panel colour
  literals (the inconsistency this wave removes).
- **Verification:** `cargo test -p subtitle-edit-desktop` theme tests pass;
  desktop crate total 324 passed; release captures confirm rendering.

## ADR-W23-02 — Structured grid header columns and BiDi-safe metadata

- **Context:** the grid header was a single joined string mixing `#`, times and
  text; RTL row text could reorder timecodes in mixed content.
- **Decision:** build the grid header from fixed-width cells (`COL_NUMBER_W`,
  `COL_TIME_W` ×2, `COL_DURATION_W`, flexible text cell) using the existing
  `grid.col_number`, `grid.col_start`, `grid.col_end` keys plus new
  `grid.col_duration` and `grid.col_text` keys in both English and Arabic
  catalogues (675 message IDs each). Timecode cells keep left-to-right
  direction and the text cell shapes per row language.
- **Verification:** locale tests pass with identical key sets; screenshots
  `desktop-shell-bilingual.png`, `desktop-shell-bilingual-light.png`,
  `desktop-shell-arabic-ui.png` and the demo show the columns.

## ADR-W23-03 — All seven side panels share 380 px width and one button hierarchy

- **Context:** panels had different widths, paddings and button sets.
- **Decision:** `media_panel`, `ocr_panel`, `ai_panel`, `workspace_panel`,
  `speech_panel`, `batch_panel`, `preferences_panel` use `theme::SIDE_PANEL_W`
  (380) with `padding(10)`, a size-14 heading with `btn_ghost` close button,
  `btn_primary` for the main action, `btn_secondary` for supporting actions,
  `btn_ghost` for dismiss/cancel, `btn_danger` for destructive actions,
  `callout_danger`/`callout_warning` for errors and warnings, `subpanel` for
  previews/empty states, and themed inputs, pick lists and checkboxes. The AI
  panel separates `Translate document` + `Translate selected` from
  `Save AI settings` + `Cancel` into two rows.
- **Verification:** desktop tests (message/key parity) pass; screenshots cover
  all seven panels.

## ADR-W23-04 — Motion scope is limited to state, hover and focus transitions

- **Context:** the mission asks for purposeful motion; the installed iced 0.14
  feature set has no enabled transition/animation layer, and adding one would
  require a dependency change and a measured repaint budget.
- **Decision:** implement immediate state transitions only (hover/active/
  selected styles on buttons, rows, tabs and checkboxes). Document in
  `docs/design/DESIGN_SYSTEM.md` §8 that no time-based animation is claimed
  or faked and that screen-reader live regions remain unavailable (APP-05,
  `BLOCKED_TECHNICAL`). No animation dependency added.
- **Alternatives rejected:** CSS-style web animations or compositing extra
  wrappers around iced widgets (fragile, risks input latency); adding a new
  dependency without a measured need.
- **Verification:** no dependency change between `f1bbbf6` and the Wave 23
  commit (`Cargo.lock` unchanged).

## ADR-W23-05 — Design/UX skills installed project-scoped with a lockfile

- **Context:** the mission requires specific skills to be evaluated and
  installed verifiably without duplicating global skills or trusting
  third-party code blindly.
- **Decision:** audit candidate sources in `/tmp/opencode/skill-audit`
  (license, size, sha256, Markdown-only, no scripts/hooks), skip skills
  byte-identical to already-installed global skills (`frontend-design`,
  `create-readme`) and Copilot-only candidates, then install five skills with
  `npx --yes skills add … -p -a opencode -y --no-telemetry --no-gitignore`:
  `hueyexe/frontend-agent-skills` (`ui-visual-composition`,
  `ux-usability-foundations`, `ux-writing-content-design`,
  `accessibility-inclusive-design` @ `2841c079…`, MIT) and
  `emilkowalski/skills` (`emil-design-eng` @ `3ee2f065…`, MIT). Commit
  `.agents/skills/` and `skills-lock.json`; record inventory in
  `docs/design/SKILLS_INVENTORY.md`.
- **Alternatives rejected:** global installs (not reproducible per project),
  duplicate copies of identical skills, untrusted skills with scripts.
- **Verification:** `npx --yes skills list -a opencode` lists all five;
  files are Markdown-only, no symlinks/executables.

## ADR-W23-06 — Screenshots and demo come from the release build over Xvfb

- **Context:** Wave 22 screenshots came from the debug CI build and only two
  surfaces; the mission requires real captures for every implemented panel
  plus an animated demonstration.
- **Decision:** `scripts/capture_desktop_screenshots.sh` (11 sessions with
  clean HOME/config under `/tmp/se-shots`, `preferences.json` written only for
  AI/Arabic sessions) and `scripts/capture_desktop_demo.sh` (record 170 frames
  at 12 fps, encode GIF/MP4/WebM + poster) drive the release binary on Xvfb
  at 1280×820. `xdotool mousemove` is called without `--sync`, because `--sync`
  stalled ~16 s when the pointer already sat at the target coordinates (error
  memory `c22b54b5…`). Both scripts clean `/tmp/se-shots` on exit.
- **Verification:** 11 PNGs 1280×820 8-bit sRGB with sizes/SHA-256 in
  `docs/screenshots/README.md`; demo outputs with ffprobe/gifsicle evidence
  and hashes in `docs/media/README.md`; frames visually checked.

## ADR-W23-07 — Wordmark SVG uses a centered 680×240 viewBox rendered by rsvg-convert

- **Context:** `render-icons.sh` used ImageMagick for wordmarks; rasters were
  inconsistent with the master SVG scale/padding.
- **Decision:** crop wordmark masters to a centered `680×240` viewBox, render
  light/dark PNGs at 1020×360 with `rsvg-convert` (Pango/Cairo) when present
  and fall back to ImageMagick; keep icons on the deterministic existing
  pipeline. Update `assets/branding/BRAND.md` and README hero width to 440.
- **Verification:** committed PNGs are 1020×360; icon exports untouched;
  README renders wordmark in `<picture>`.

## ADR-W23-08 — Independent review follow-up corrects the ASR citation only

- **Context:** the independent Wave 23 reviewer approved the work subject to
  one documentation Nit (D-106): `README.md` cited
  `AUDIT/BENCHMARK_RESULTS.md` for the Arabic ASR WER figures while the
  measured result lives in `AUDIT/ASR_BENCHMARKS.md` (method in
  `AUDIT/ASR_ENGINE_EVALUATION.md`); the summary file says ASR is not
  measured there.
- **Decision:** change only the README citation to point at the measured
  result and method files; add `AUDIT/WAVE23_INDEPENDENT_REVIEW.md` and
  D-106; synchronize the paired continuity records and handoff. No production
  code, dependency, asset, skill, workflow or historical audit snapshot is
  modified (the later test-only D-107 fix is recorded in ADR-W23-09).
- **Alternatives rejected:** editing the historical
  `AUDIT/BENCHMARK_RESULTS.md` snapshot (would rewrite history), or adding a
  clarifying sentence there (unnecessary when the README can cite the real
  measurement directly).
- **Verification:** same reviewer session re-read the changed lines and both
  targets and returned `APPROVE`; 33 README relative targets scanned, 0
  missing; `git diff --check` clean; docs-only branch re-run through hosted CI.

## ADR-W23-09 — Fix the flaky desktop playback-sink test deterministically

- **Context:** hosted CI run `52097563862` on PR #64 head `8dfe13e` failed
  `media-ocr` in `apps/desktop/src/media.rs:853`:
  `media::tests::the_playback_transport_feeds_decoded_audio_to_its_sink`
  asserted `sink.written_count() > 0` immediately after `player.stop()`. Stop
  is asynchronous (`EngineCommand::Stop` → `cancel_run()` → `reset_sinks()`
  → `FakeAudioSink::reset()` → `clear()`), so the counter can be zeroed
  before the assertion runs; the race was introduced with the test in
  Wave 12-20 (`5468733`) and is unrelated to the docs commit.
- **Decision:** in the test only, assert nonzero written samples before stop
  and, after `player.stop()`, wait deterministically for
  `sink.written_count() == 0` ("stop resets the sink"). Do not merely re-run
  CI or delete the test.
- **Alternatives rejected:** rerunning the workflow and hoping for green
  (the race would remain on the final HEAD), removing the test (loses
  playback-transport coverage), or changing production reset semantics.
- **Verification:** local desktop test binary passed the test 10/10
  consecutive runs (0.70–1.13 s); `cargo test -p subtitle-edit-desktop
  --locked` passes; no production code changed. New entry D-107; error
  memory `59faf7aa-…`.

## ADR-W24-01 — Bundle IBM Plex typefaces in the desktop binary

- **Context:** the Wave 23 design system named IBM Plex roles but relied on
  the host's fonts. Iced resolves the default family from the system, so the
  same bundle could render differently per machine and Arabic text depended on
  whatever Arabic face the host had installed.
- **Decision:** embed eight SIL OFL 1.1 faces in `assets/fonts/` (IBM Plex
  Sans Regular/Medium/SemiBold, IBM Plex Sans Arabic Regular/Medium/SemiBold,
  IBM Plex Mono Regular/Medium) with `OFL.txt`, register them with
  `iced::Application::font` in `apps/desktop/src/main.rs`, set
  `theme::ui_font()` as the default, and apply weights per widget through
  `ui_medium_font`/`ui_semibold_font`/`mono_font` because iced's `text::Style`
  carries only a color.
- **Alternatives rejected:** keeping host-font dependence (breaks the
  cross-platform promise, implies install instructions that do not hold);
  adding a runtime font-configuration crate (no need for eight static faces).
- **Verification:** release build compiles with the embedded bytes; the 11
  recaptured release-build screenshots show Latin, Arabic and monospace text;
  `font_helpers_target_the_bundled_plex_families` and the desktop test suite
  pass. Windows/macOS rendering remains unmeasured (D-022).

## ADR-W24-02 — Side panels use shared header/heading/label/empty-state helpers; empty states are borderless insets

- **Context:** Wave 23 unified colors and buttons, but panel headers, form
  labels and empty boxes still varied per panel and some empty states looked
  like cards nested inside cards. Review also found duplicate primary CTAs in
  the Media panel.
- **Decision:** add `panel_header`, `section_title`, `empty_state` and
  `form_label` in `app.rs`; make `empty_state` a borderless soft inset
  (`theme::empty_state`, `surface_alt`, `RADIUS_MD`) instead of a nested card;
  use a fixed `FORM_LABEL_W = 110` label column; allow one primary action per
  state (Media empty state keeps only `Open media…`, loaded state separates
  Open and Burn by hierarchy); reserve `accent_text_style` for completion
  messages.
- **Alternatives rejected:** keeping per-panel one-off containers (drift
  recurs), adding borders back to empty states (nested-card look), keeping two
  equal primary buttons in Media (unclear next action).
- **Verification:** `empty_state_is_a_borderless_inset`,
  `control_padding_lines_up_with_input_padding`; all panels compile without
  dead-code warnings; release screenshots confirm the resulting hierarchy.

## ADR-W24-03 — Capture coordinates follow the current toolbar; recapture and visually inspect after typography or padding changes

- **Context:** after bundling IBM Plex and switching to `CONTROL_PAD_X = 10`,
  the toolbar tabs shifted. `scripts/capture_desktop_screenshots.sh` kept
  `AI_X=967`, which landed on the adjacent Workspace tab and produced a
  wrong-panel `desktop-shell-ai-local.png`.
- **Decision:** update `AI_X=947` to the measured centre of the AI tab. Treat
  screenshots as stale whenever typography, padding or toolbar contents
  change: rebuild, recapture all PNGs and open each one to confirm the active
  panel before accepting the set.
- **Alternatives rejected:** adding image-diff automation to the capture
  script now (the script is manual evidence tooling; visual inspection caught
  this); leaving the stale screenshot in `docs/screenshots/`.
- **Verification:** recaptured `desktop-shell-ai-local.png` shows the AI
  translation panel with Local provider; all 11 PNGs re-inspected; failure
  recorded in error memory `93adabba-…`.
