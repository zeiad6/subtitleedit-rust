# Wave 21 — Final Blocker-Resolution and Project-Completion Report

- Date: 2026-12-26 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust`
- Worktree: `/tmp/opencode/subtitleedit-wave21`
- Branch: `engineering/wave21-integration` @ `902424f`; PR #48 MERGED into
  `main` as `d811e41` at 2026-12-26T21:02:45Z
  (https://github.com/zeiad6/subtitleedit-rust/pull/48, base `main`);
  follow-up PR #49 (`f301717`) MERGED as `333714e` at 21:53:16Z
- Base / pre-Wave-21 `main`: `d412c9a1b3123a8b862d513dd4f1bd9131cc2398`
- Wave 20 historical audit snapshot: `9ad5efa` (tracked audit documents
  unchanged)
- Wave 21 commits on the branch (`d412c9a` → pushed head `1892565`, plus
  final docs-only head):
  - `358fd2bc44d5ff4729385eb4a92c1407a20377df` — Wave 21 content, tests,
    scripts, workflows, README/CHANGELOG and new audit documents
  - `4a6b46b7d272c825d573ccc3f01741c87b28b0d8`, `70f81be4e9e0feedb333f4ca4fb829c255cc8884` — state-recording docs
  - `56ff2d6e9265b921b24c25a979e6ed3489e0dba8` — offline supply-chain
    evidence and error-memory record (pre-dispatch head)
  - `dd30c0abfd3db6651a8ce07a4b013d64dd9ba6b1` — fixes for the first hosted CI
    failures, SonarCloud annotations, strict `ci.yml` exclusion, validator and
    HTTPS-pinned workflow downloads, USER_GUIDE
  - `6c9bd4cfe46666d68ba2070818961acb5219e961` — drop the Windows-unused
    `File` import in the `local-providers` translation test (fixes hosted
    `clippy (windows-latest)`)
  - `cd4bfdf17b638d206fba19dd98adbe04d1941dc4` — fix the release validation
    `.deb` content check SIGPIPE bug (capture listing once, grep a here-string)
  - `322a63507afa0c2c333dd9bb5c52a719d347cf23` — docs-only final audit state
    after hosted verification
  - `5e8f408a6bed3b281e1c88f2a55d4b63cc5ede4f` — serialize the 10
    fake-script translation tests with a `#[cfg(unix)]` mutex to remove the
    hosted `ETXTBSY` race (and update ADR-W21-16/final report)
  - `1892565` — wire local forced alignment and local-first translation into
    the CLI as `align` and `translate` subcommands (5 files: `Cargo.lock`,
    `apps/cli/Cargo.toml`, `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`,
    `apps/cli/tests/cli.rs`; +16 CLI tests → 2867 workspace tests)
  - `9410129`, `902424f` — docs-only audit state commits; `902424f` was the
    PR #48 head (CI `52007674651` success 11/11, Arabic benchmark
    `52007674685` success)
  - `f301717` — CI fix: pin the `macos` job to `macos-15-intel` (PR #49, job
    name/commands unchanged; ADR-W21-18)
  - `d811e41e8fc3f252f4376bd5c8d54c904de95311` — merge commit of PR #48 on
    `main` (21:02:45Z)
  - `333714e96113e5a4be31e8489e5a98c1e30cbab1` — merge commit of PR #49 on
    `main` (21:53:16Z)
- Remote `origin/main`: `333714e` (current; root checkout synced to it)
- Historical Wave 20 reports: `AUDIT/FINAL_ENGINEERING_REPORT.md`,
  `AUDIT/WAVE1_*` .. Wave 20 entries in `AUDIT/AGENT_EXECUTION_LOG.md`,
  `AUDIT/DEFECT_REGISTER.md`, `AUDIT/UPDATED_ROADMAP.md`,
  `AUDIT/ACCESSIBILITY_AUDIT.md`.
- Wave 21 companion records:
  `AUDIT/WAVE21_BLOCKER_REGISTRY.md` (full blocker registry),
  `AUDIT/WAVE21_PHASE25_MATRIX.md` (APP-01..APP-06),
  `AUDIT/INTEGRATION_STATE.md` (commands/results/hashes/run matrices),
  `AUDIT/SESSION_CONTINUITY.md`, `AUDIT/ENGINEERING_DECISIONS.md`.

Status vocabulary: `RESOLVED_VERIFIED`, `RESOLVED_WITH_ALTERNATIVE`,
`IMPLEMENTED_UNVERIFIED`, `PARTIALLY_RESOLVED`,
`BLOCKED_EXTERNAL_AUTHORIZATION`, `BLOCKED_EXTERNAL_RESOURCE`,
`BLOCKED_TECHNICAL`, `NOT_REPRODUCED`, `NEEDS_REVIEW`.
Test-result vocabulary: `PASSED`, `FAILED`, `BLOCKED`, `SKIPPED`,
`NOT RUN`, `NOT APPLICABLE`.

## 1. Headline status

| ID | Meaning preserved from original register | Wave 21 final status | One-line evidence / limit |
| --- | --- | --- | --- |
| D-015 | Upstream Google Lens credential published in upstream C# repository (not visual search) | `BLOCKED_EXTERNAL_AUTHORIZATION` | Rust tracked history and worktree scans clean; upstream rotation owned upstream; no secret values reproduced; hosted `gitleaks` passed on Wave 21 Security runs |
| D-017 | Local OCR/ASR/TTS execution not fully wired to editor | `PARTIALLY_RESOLVED` | Engine-level forced alignment + local translation added and tested locally and in hosted CI; CLI `align`/`translate` wired in `1892565`; desktop forced alignment in PR #54 (`a713925`) and desktop local translation in PR #56 (`40a6c1d`); real local smoke; runtime/model not bundled |
| D-018 | Desktop shell had no video preview, waveform, timeline or AI panel (Wave 20 row was `FIXED` for media panel/transport) | `RESOLVED_VERIFIED` (panel/transport; hardware audibility unverified residual) | 301 desktop tests pass incl. real ffmpeg→player-child PCM loopback, locally and in hosted `desktop`/`media-ocr` CI; no `/dev/snd` on host, so audible output not claimed |
| D-019 | No platform installers or code-signed artifacts | `PARTIALLY_RESOLVED` | Unsigned Linux `.deb` built/verified locally; hosted Release dry runs built/uploaded `subtitle-edit_0.1.0_amd64.deb`; `51996055721` exposed a SIGPIPE `.deb`-check bug fixed in `cd4bfdf`, and patched dry run `51998580954` completed **success** (4 builds + `sbom` + validation); no signing certs; no Windows/macOS installers; hosted amd64 binary execution unverified on arm64 host |
| D-022 | Windows and macOS desktop behaviour unmeasured | `BLOCKED_EXTERNAL_RESOURCE` | Only Linux desktop tests + Xvfb smoke executed; hosted Windows/macOS CI compiles/tests but no Windows/macOS GUI session available |
| D-023 | iced scroll latency and Slint alternative unmeasured | `BLOCKED_TECHNICAL` | No WM/latency harness or verified Slint toolchain; no latency claim |
| D-024 | Live paid-provider calls and GPU inference untested | `BLOCKED_EXTERNAL_AUTHORIZATION` (secondary `BLOCKED_EXTERNAL_RESOURCE`) | Paid inference prohibited; no GPU; CPU-only local `llama-completion` probe is separate and does not satisfy live paid/GPU claims |
| D-030 | `ttf-parser 0.25.1` unmaintained (RUSTSEC-2026-0192), no fixed release | `BLOCKED_EXTERNAL_RESOURCE` | No dependency change; offline cached and online refreshed `cargo audit`/`cargo deny` exit 0 with the advisory as an allowed warning (online advisory DB dated 2026-12-24); hosted `audit`/`deny` green; upstream has no fixed release |
| D-032 | SonarCloud external check failed on complexity | `PARTIALLY_RESOLVED` | Code-side refactors complete from earlier waves and `56ff2d6` SonarCloud annotations fixed in `dd30c0a`; external SonarCloud check still reports "last analysis has failed" (cancelled), no token/API access; not a required gate |
| D-033 | Tag-gated release publication (`SHA256SUMS`, provenance) never run | `BLOCKED_EXTERNAL_AUTHORIZATION` | No tag/release/publication created; tagless Release dry runs dispatched at `56ff2d6`, `dd30c0a`, `6c9bd4c` and `cd4bfdf`: first two lost a macOS runner leg, the third exposed the validation SIGPIPE bug fixed in `cd4bfdf`, and patched `51998580954` passed all jobs incl. validation; owner approval still required |
| D-055 | `lru 0.16.4` unsound (RUSTSEC-2026-0253) via optional `iced_wgpu`/`cryoglyph` | `BLOCKED_EXTERNAL_RESOURCE` | Default resolved `tiny-skia` graph excludes the optional branch; no patched compatible upstream release; no dependency change; offline and online `cargo audit`/`cargo deny` exit 0 with allowed warnings |
| D-094 | Local ASR/TTS/diarization execution gap; forced alignment absent | `PARTIALLY_RESOLVED` | Language-aware alignment + real whisper.cpp Arabic test pass locally and in hosted Arabic benchmark; CLI `align` wired in `1892565` and desktop speech panel in PR #54 (`a713925`); runtime/model not bundled; desktop local translation in PR #56 (`40a6c1d`) |
| APP-01 | Bypass blocks / focus order | `IMPLEMENTED_UNVERIFIED` | Explicit focus ring + F6 SkipToEditor tests; no keyboard-only GUI/AT session |
| APP-02 | Side-panel focus entry/return | `PARTIALLY_RESOLVED` | Application-level focus return; Iced 0.14 buttons unfocusable |
| APP-03 | RTL focus traversal | `IMPLEMENTED_UNVERIFIED` | RTL ring reversal unit-tested; no GUI observation |
| APP-04 | Native dialog focus restoration | `IMPLEMENTED_UNVERIFIED` | App-level save/restore around all 9 blocking `rfd` dialog sites; per-platform native dialog behavior unverified |
| APP-05 | Status message announcement | `BLOCKED_TECHNICAL` | No live-region/AccessKit tree in Iced 0.14 and no screen reader/AT-SPI on host; no support claimed |
| APP-06 | Explicit Enter/Tab handling | `PARTIALLY_RESOLVED` | Bare Tab/Shift-Tab/F6 application handlers + tests; Enter relies on Iced defaults |
| Phase 2.5 | Accessibility and responsive behaviour roadmap row | `PARTIAL` | Matrix in `AUDIT/WAVE21_PHASE25_MATRIX.md`; no conformance claim |

Mission-wording correction recorded explicitly: the mission text referred to
D-015 as visual search; the original `AUDIT/DEFECT_REGISTER.md` D-015 row is
the upstream Google Lens credential exposure in the upstream C# repository.
The original D-ID meaning is preserved here. The original D-018 row is marked
`FIXED` for the media panel/playback transport with hardware audibility
unverified, and this report keeps that distinction rather than claiming
audible playback.

## 2. Repository, HEADs, and CI baseline

- Local `main` and `origin/main` before Wave 21:
  `d412c9a1b3123a8b862d513dd4f1bd9131cc2398`.
- Wave 20 snapshot: `9ad5efa` (not an ancestor of `main`; its tree was merged
  by squash as `5468733`).
- Post-Wave-20 `main` commits before Wave 21:
  - `5468733` merge: Wave 12–20 integration (PR #43)
  - `728b747` `taiki-e/install-action` 2.91.5 (PR #36)
  - `92640aa` `sha2` 0.11.3 (PR #38)
  - `fda93be` `tracing` 0.1.45 (PR #40)
  - `cafe907` `tracing-subscriber` 0.3.24 (PR #41)
  - `f3ad590` `tokio` 1.55.0 (PR #39)
  - `d412c9a` `chardetng` 1.0.0 + API migration (PR #44, closes #37)
- Open PRs before Wave 21: 0.
- Historical hosted CI on `main@d412c9a` (before Wave 21):
  - CI run `51496071423` — completed/success, 11/11 jobs (macos rerun
    succeeded).
  - Security run `51496177818` — completed/success, 5/5 jobs (`audit`,
    `codeql`, `deny`, `gitleaks`, `sbom`).
- Wave 21 branch `engineering/wave21-integration` starts at `d412c9a`,
  pushed to `origin`; PR #48 open (base `main`, head branch); zero tags,
  releases or publications created.

### Hosted Wave 21 runs (observed; GitHub API, 2026-12-26)

| Head | Workflow | Run | Conclusion | Job detail |
| --- | --- | --- | --- | --- |
| `56ff2d6` | CI | `51992279664` | failure | 5 success / 6 failed: `clippy (windows-latest)`, `check (windows-latest)`, `test (windows-latest)`, `test (ubuntu-latest)`, `macos`, `media-ocr` |
| `56ff2d6` | Arabic ASR benchmark | `51992279769` | success | 30 clips, strict WER 0.5390, normalized WER 0.4433, strict CER 0.1721, normalized CER 0.1372, `ggml-base.bin` |
| `56ff2d6` | Security | `51992502957` | success | 5/5 (`audit`, `codeql`, `deny`, `gitleaks`, `sbom`) |
| `56ff2d6` | Release | `51992493492` | failure | only `build (aarch64-apple-darwin)` cancelled; `sbom` and `release` validation skipped |
| `dd30c0a` | CI | `51995257243` | failure | 10/11 success; only `clippy (windows-latest)` failed (unused `File` import `crates/local-providers/src/translation.rs:707`); `macos` and `media-ocr` passed |
| `dd30c0a` | Arabic ASR benchmark | `51995257163` | success | hosted benchmark passed |
| `dd30c0a` | Security | `51995280103` | cancelled | `audit`, `deny`, `gitleaks`, `sbom` success; `codeql` cancelled |
| `dd30c0a` | Release | `51995270477` | failure | Linux/Windows/x86_64 macOS builds success; `build (aarch64-apple-darwin)` cancelled 19:27:52Z; `sbom` and `release` skipped |
| `6c9bd4c` | Arabic ASR benchmark | `51996018626` | success | hosted benchmark passed |
| `6c9bd4c` | CI | `51996018694` | failure | 10/11 jobs success incl. `clippy (windows-latest)`; only `macos` cancelled 19:34:09Z (runner availability) |
| `6c9bd4c` | Security | `51996064890` | success | 5/5 jobs (`codeql` finished 19:38:20Z) |
| `6c9bd4c` | Release | `51996055721` | failure | all four builds success (`aarch64-apple-darwin` 19:30:50Z, Linux 19:30:12Z, Windows 19:31:29Z, `x86_64-apple-darwin` 19:35:30Z) and `sbom` 19:35:55Z; `release` validation failed 19:36:13Z on the `.deb` content check SIGPIPE bug, fixed in `cd4bfdf` |
| `cd4bfdf` | CI | `51998569786` | success | 11/11 jobs, including `macos` 19:42:25Z and Windows clippy/check/test |
| `cd4bfdf` | Arabic ASR benchmark | `51998569771` | success | hosted benchmark passed |
| `cd4bfdf` | Security | `51998589677` | success | 5/5 jobs (`codeql` finished 19:53:33Z) |
| `cd4bfdf` | Release | `51998580954` | success | 6/6 jobs: Linux 19:42:36Z, `aarch64-apple-darwin` 19:42:55Z, Windows 19:43:49Z, `x86_64-apple-darwin` 19:49:06Z builds; `sbom` 19:49:33Z; `release` validation 19:49:49Z |
| `322a635` | Arabic ASR benchmark | `52000536118` | success | docs-only head; hosted benchmark passed 20:00:59Z |
| `322a635` | CI | `52000536122` | cancelled | docs-only head; 9 jobs success (incl. benchmark, desktop, Windows clippy/check/test), `media-ocr` failed 19:59:07Z on flaky `translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt` (`Text file busy`, ETXTBSY; fixed by serializing script tests), `macos` cancelled 20:05:14Z after never acquiring a runner |
| `5e8f408` | CI | `52001463964` | success | 11/11 jobs; `media-ocr` success 20:06:48Z (serialized script tests), `macos` 20:07:31Z, Windows clippy/check/test and Linux jobs all success |
| `5e8f408` | Arabic ASR benchmark | `52001463968` | success | hosted benchmark passed 20:08:54Z |
| `1892565` | Arabic ASR benchmark | `52005209072` | success | CLI-wiring head; benchmark passed 20:41:48Z, `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `1892565` | CI | `52005209069` | failure (runner availability) | 10/11 jobs success by 20:39:07Z (incl. `benchmark`, `desktop`, `media-ocr`, Windows/Linux fmt/check/clippy/test); only `macos` cancelled 20:51:33Z after 15m01s with zero steps ("not acquired by Runner of type hosted even after multiple attempts"; runner availability, recorded in error memory) |
| `902424f` | CI | `52007674651` | success | PR #48 final docs head; 11/11 jobs (incl. `macos` 21:00:59Z) |
| `902424f` | Arabic ASR benchmark | `52007674685` | success | 21:01:40Z; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `d811e41` | Arabic ASR benchmark | `52008242064` | success | PR #48 merge commit on `main`; passed 21:07:06Z |
| `d811e41` | CI | `52008242083` | failure (runner availability) | 10/11 jobs success; `macos` (arm64) cancelled 21:17:49Z after 15m01s with zero steps (`steps: []`, capacity annotation), `--failed` rerun cancelled 21:35:59Z; error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`, total 429 |
| `f301717` | CI | `52012493285` | success | PR #49 head with `macos` pinned to `macos-15-intel`; 11/11 jobs, `macos` 10 steps 21:39:12Z–21:52:03Z (12m51s) |
| `f301717` | Arabic ASR benchmark | `52012493310` | success | 21:41:46Z; same 30-clip metrics; SonarCloud passed |
| `333714e` | CI | `52014124777` | success | PR #49 merge commit on `main`; 11/11 jobs, `macos` 21:55:57Z–22:10:15Z |
| `333714e` | Arabic ASR benchmark | `52014124719` | success | 21:56:23Z; same 30-clip metrics |

The `56ff2d6` failures were real code/CI defects and were fixed in `dd30c0a`
(Unix cfg helpers, stdout-cap ordering, strict `ci.yml` exclusion, JSON
validator, HTTPS-pinned downloads, USER_GUIDE, clippy/rustdoc) and `6c9bd4c`
(Windows-unused `File` import); the `6c9bd4c` CI `macos` cancellation was
runner availability. The `51996055721` Release failure was the workflow
`.deb` content-check SIGPIPE bug, fixed in `cd4bfdf` (see ADR-W21-15). The
docs-only `322a635` head then exposed a real flaky test race in hosted
`media-ocr`: `fake_binary` writes executable `#!/bin/sh` scripts with
`fs::write` while parallel test threads fork/exec, so a forked child
inheriting the write descriptor makes `execve` return `ETXTBSY` ("Text file
busy"); the fix commit on top of `322a635` serializes the 10 script tests
with a module-level `Mutex` (ADR-W21-16). The 20:00:59Z Arabic benchmark and
the CI state for `322a635` (run concluded `cancelled`: nine jobs success,
`media-ocr` failure, `macos` cancelled 20:05:14Z without running) are
recorded above; the fix commit `5e8f408` then completed hosted CI
`52001463964` **success 11/11** including `media-ocr` and `macos`, and Arabic
benchmark `52001463968` **success** 20:08:54Z (also recorded in the session
handoff and `AUDIT/INTEGRATION_STATE.md`). The CLI-wiring commit `1892565`
then ran Arabic benchmark `52005209072` **success** 20:41:48Z (`clips=30
strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
normalized_cer=0.1372`); its CI run `52005209069` had 10/11 jobs success by
20:39:07Z, and `macos` was then cancelled 20:51:33Z after 15m01s with zero
steps ("not acquired by Runner of type hosted"; recorded in error memory as
runner availability). The final docs-only head `902424f` then completed CI
`52007674651` **success 11/11** (including `macos` 21:00:59Z) and Arabic
benchmark `52007674685` **success** 21:01:40Z; PR #48 merged into `main` as
`d811e41` at 21:02:45Z. On that merge commit Arabic benchmark
`52008242064` passed 21:07:06Z; CI `52008242083` had 10/11 jobs success
with `macos` (arm64) cancelled 21:17:49Z after 15m01s with zero steps
(arm64 capacity annotation) and its `--failed` rerun cancelled again
21:35:59Z; error memory row `4af3f554-fd23-4958-b4c2-f721cebe8e04`
(total 429). PR #49 (`f301717`, ADR-W21-18) pinned CI's `macos` job to
`macos-15-intel` while keeping the job id/name and exact commands; its CI
`52012493285` succeeded 11/11 with `macos` acquired for 10 steps
(21:39:12Z–21:52:03Z, 12m51s) and Arabic benchmark `52012493310` succeeded
(21:41:46Z; SonarCloud passed). PR #49 merged as `333714e` at 21:53:16Z;
`main@333714e` runs CI `52014124777` **success 11/11** (`macos`
21:55:57Z–22:10:15Z) and Arabic benchmark `52014124719` **success**
21:56:23Z (`clips=30 strict_wer=0.5390 normalized_wer=0.4433
strict_cer=0.1721 normalized_cer=0.1372 language='ar'
model='ggml-base.bin'`).

## 3. Blocker resolutions (per D-ID)

Full original description, root cause, evidence, dependencies, alternatives,
selected solution, implementation, tests, limitation and final status for
every row are in `AUDIT/WAVE21_BLOCKER_REGISTRY.md`. The report below gives
the required per-ID fields: issue, root cause, research, solution/alternatives,
files, commits, test commands/results, CI links, limitations, status.

### D-015 — Upstream Google Lens credential in upstream C# repository

- **Issue:** the upstream C# project published a Google Lens credential; the
  credential exists in ignored/upstream-only local material, not in this Rust
  repository's tracked history.
- **Root cause:** upstream repository history and the ignored local `src/`
  functional-specification checkout; upstream owner controls rotation.
- **Research:** compared tracked Rust history, all-refs/working-directory
  scan results and the ignored `src/`/upstream refs scope; found the
  credential is confined to upstream refs (`upstream/*`, commits `c33acdf`,
  `7d680fc`, `7a4659c`) and the ignored `src/` tree.
- **Solution / alternatives:** keep the upstream exposure visible and document
  scope; rejected deleting the read-only `src/` specification or suppressing
  the finding, since neither rotates the credential and deletion destroys
  evidence.
- **Files:** audit documents only (`AUDIT/WAVE21_BLOCKER_REGISTRY.md`,
  `AUDIT/INTEGRATION_STATE.md`); no credential values copied.
- **Commits:** Wave 21 audit commits (`358fd2b` content+audit; docs refreshes
  `4a6b46b`, `70f81be`, `56ff2d6`, final docs commit).
- **Test commands / results:** `gitleaks git --no-banner --redact .` —
  PASSED (503 commits, 20,332,507 bytes, no leaks; log
  `/tmp/opencode/wave21-gitleaks-git.log`); `gitleaks dir --no-banner --redact .`
  — PASSED (11,185,325 bytes, no leaks; log
  `/tmp/opencode/wave21-gitleaks-dir.log`; re-run after docs finalization in
  `AUDIT/INTEGRATION_STATE.md`).
- **CI links:** hosted `gitleaks` job passed in Wave 21 Security runs
  `51992502957` (`56ff2d6`), `51995280103` (`dd30c0a`, job success before
  overall run cancellation) and `51996064890` (`6c9bd4c`, job success).
- **Limitations:** upstream credential remains exposed; only upstream owner
  can rotate/revoke it.
- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION`.

### D-017 — Local OCR/ASR/TTS execution not fully wired to editor

- **Issue:** local OCR/ASR/TTS execution is not fully wired to the editor.
- **Root cause:** engine crates existed for OCR/TTS/ASR, but forced alignment
  and local translation lacked executable engines, and neither new capability
  had a desktop or CLI caller; the CLI wiring in `1892565` closed the CLI
  side only.
- **Research:** inspected desktop media/AI panels, `ai-orchestrator`,
  `translation-engine`, `local-providers`, `forced-alignment`, and CLI
  commands; confirmed no existing UI state/undo/cancellation integration point
  for the new steps, so GUI wiring would need new panels, localized strings,
  state machines and GUI verification; CLI wiring needed only local option
  validation, local-only provider configuration and exit-code mapping.
- **Solution / alternatives:** implemented and verified engine-level forced
  alignment and local translation (library + example), then wired both into
  the CLI as `align` and `translate` (`1892565`): local whisper.cpp forced
  alignment keeping the transcript wording and timings from `whisper-cli`,
  and local-first `llama-completion` translation with no cloud provider
  configured (a missing local runtime/model is an explicit error); rejected
  adding unverified desktop panels in this safe diff.
- **Files:** `crates/forced-alignment/src/lib.rs`,
  `crates/forced-alignment/Cargo.toml`,
  `crates/forced-alignment/tests/real_whisper_arabic.rs`,
  `crates/forced-alignment/tests/fixtures/arabic.wav`,
  `crates/local-providers/src/translation.rs`,
  `crates/local-providers/src/lib.rs`,
  `crates/local-providers/examples/translate_local.rs`,
  `crates/translation-engine/src/lib.rs`, `apps/cli/Cargo.toml`,
  `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`,
  `Cargo.lock`.
- **Commits:** `358fd2b` (engine content); fixes `dd30c0a`, `6c9bd4c`,
  `cd4bfdf`; CLI wiring `1892565` (5 files, +1127/−6).
- **Test commands / results:** at `1892565`, `cargo test --workspace
  --locked` PASSED — **2867 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-cli-workspace-test.log`), including CLI library 35
  tests and `apps/cli/tests/cli.rs` 20 tests (fake whisper/llama scripts,
  paired-option validation, blank-transcript refusal, exit codes, atomic
  outputs), forced-alignment 15 crate tests, `real_whisper_arabic` 1 passed
  in 7.73 s, `real_whisper_integration` 1 passed in 3.05 s, local-providers
  15 (13 translation tests), translation-engine 19 (7 new). Repository-wide
  grep at Wave 21 confirms no desktop caller for forced alignment or
  `LlamaCompletion` (desktop callers added post-Wave-21 in PR #54/#56); the
  CLI has no cloud translation provider. Real-tool CLI smoke PASSED
  locally: `align` on `arabic.wav` + transcript with whisper.cpp v1.9.6
  `whisper-cli` + `ggml-base.bin` wrote 85 bytes (`aligned.srt`, SHA-256
  `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`);
  `translate` on an SRT with `/usr/bin/llama-completion` + Qwen2.5-1.5B
  Instruct Q4_K_M wrote 58 bytes (`translated.srt`, SHA-256
  `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`) in
  ~7.4 s. Also `cargo fmt --all -- --check`, workspace clippy `--all-targets
  --locked -- -D warnings`, `cargo check --workspace --all-targets --locked`
  and `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked`
  PASSED at `1892565`.
- **CI links:** hosted CI runs `51995257243` (`dd30c0a`),
  `51996018694` (`6c9bd4c`) and `51998569786` (`cd4bfdf`) passed
  `test (ubuntu-latest)`, `desktop`, `media-ocr`, `benchmark`,
  `test (windows-latest)`, Windows clippy/check and all other Linux/Windows
  jobs; `cd4bfdf` CI passed 11/11 including `macos` 19:42:25Z, while the
  `6c9bd4c` CI `macos` job was cancelled 19:34:09Z (runner availability).
  Hosted Arabic benchmark `51996018626` (`6c9bd4c`), `51998569771`
  (`cd4bfdf`) and `52005209072` (`1892565`, 20:41:48Z) passed. CI
  `52005209069` at `1892565` had 10/11 jobs success (incl. `benchmark`,
  `desktop`, `media-ocr`) with `macos` cancelled 20:51:33Z after 15m01s
  with zero steps (runner not acquired).
- **Limitations:** local ASR/alignment/translation still need user-supplied
  runtime and model; no model/runtime bundled; CLI smoke covered one cue
  each.
- **Post-Wave-21:** PR #54 (`9f9ba22`, merged `a713925`) wires forced
  alignment into the desktop speech panel and PR #56 (`0233b36`, merged
  `40a6c1d`) wires local translation into the desktop AI panel (Cloud/Local
  provider picker, local `llama-completion` + GGUF, 4096-byte cue cap, no
  cloud fallback); runtime/model bundling and the remaining OCR/ASR/TTS gaps
  keep D-017 `PARTIALLY_RESOLVED`.
- **Status:** `PARTIALLY_RESOLVED`.

### D-018 — Desktop media panel, timeline, playback transport

- **Issue (original):** desktop shell had no video preview, waveform,
  timeline or AI panel. Original Wave 20 row marked `FIXED` for the media
  panel/playback transport, with audible hardware output unverified.
- **Root cause:** Wave 7 shell lacked media panel/transport; later waves added
  them. Wave 21 closes the remaining local evidence gap with a real decoded
  PCM → player-child loopback test and default-sink selection tests; hardware
  audibility cannot be tested on this host (no `/dev/snd`).
- **Research:** inspected `apps/desktop/src/media.rs`,
  `crates/audio-engine/src/playback.rs`, `ProcessAudioSink`, `NullAudioSink`,
  sink discovery (`aplay`/`paplay`/`pw-play`), and ffmpeg decode path;
  verified host has ffmpeg but no audio device.
- **Solution / alternatives:** keep process sink + null fallback; add real
  ffmpeg-decode-to-shell-player-child PCM loopback test and process-sink
  pause/resume/sample-order tests; rejected claiming audible output from
  decode success alone and rejected a null-sink-only test as insufficient.
- **Files:** `apps/desktop/src/media.rs`,
  `crates/audio-engine/src/playback.rs`.
- **Commits:** `358fd2b` (content).
- **Test commands / results:** post-fix `cargo test --workspace --locked` —
  PASSED; desktop suite 301 passed, 0 failed;
  `media::tests::the_playback_transport_streams_decoded_pcm_to_a_real_player_child`
  PASSED (real ffmpeg decode of generated WAV, `ProcessAudioSink` streaming
  whole f32 samples to a shell player child, ≥90% of 57,600 expected bytes
  delivered, finite non-silent samples);
  `playback::tests::the_default_sink_selects_the_first_installed_player_or_none`
  and `playback::tests::a_started_process_sink_pauses_and_resumes_its_child`
  PASSED. Hosted CI `desktop` and `media-ocr` jobs passed on `dd30c0a` and
  `6c9bd4c`.
- **CI links:** hosted CI `51995257243` (`desktop`, `media-ocr` success) and
  `51996018694` (`desktop`, `media-ocr` success).
- **Limitations:** no audio device on host (`/dev/snd` denied), so audible
  playback on real hardware is unverified and not claimed.
- **Status:** `RESOLVED_VERIFIED` for the original media panel/playback
  transport defect; unverified hardware-audibility residual documented.

### D-019 — No platform installers or code-signed artifacts

- **Issue:** no platform installers or code-signed artifacts existed.
- **Root cause:** no packaging scripts/desktop entry existed; no signing
  certificates or secrets available; release workflow produced portable
  archives only.
- **Research:** inspected release workflow matrix and artifact validation;
  verified `dpkg-deb`, `desktop-file-validate`, icons and `compose`-style
  payload layout; confirmed no signing keys exist; chose an unsigned `.deb`
  containing both binaries and desktop integration files.
- **Solution / alternatives:** add an unsigned Linux `.deb` with local
  verification and release-workflow build/upload/validation; rejected
  self-signing (not trusted code-signing), and rejected adding unverified
  Windows/macOS installer scripts without toolchains.
- **Files:** `scripts/build_linux_deb.sh`,
  `scripts/verify_linux_deb.sh`,
  `packaging/linux/subtitle-edit.desktop`,
  `.github/workflows/release.yml`.
- **Commits:** `358fd2b` (content); release validation `.deb`-check fix
  `cd4bfdf`.
- **Test commands / results:** `bash -n` both scripts PASSED;
  `desktop-file-validate packaging/linux/subtitle-edit.desktop` PASSED;
  `scripts/build_linux_deb.sh --binary-dir "$CARGO_TARGET_DIR/debug" --output-dir /tmp/opencode/wave21-deb`
  → 57,425,608 bytes, SHA-256
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`;
  `scripts/verify_linux_deb.sh .../subtitle-edit_0.1.0_arm64.deb` PASSED:
  `dpkg-deb --info`/`--contents`, extracted CLI `subtitle-edit-cli 0.1.0`,
  `desktop-file-validate`, 15 s Xvfb launch survived the smoke window;
  workflow YAML parse PASSED (3 jobs in release.yml); logs
  `/tmp/opencode/wave21-postfix-gate.log`,
  `/tmp/opencode/wave21-validator-final.log`.
  Hosted Release dry runs `51992493492` (`56ff2d6`), `51995270477`
  (`dd30c0a`) and `51996055721` (`6c9bd4c`) built and uploaded the Linux
  artifact `subtitle-edit-linux-deb` (`subtitle-edit_0.1.0_amd64.deb`,
  9,352,350 bytes, SHA-256
  `c027b56d179621bffbf76729b19f93e7e3b57242938beb7f8a400ed45e57bd16`);
  downloaded artifact passed `dpkg-deb --info/--contents` and required-field
  checks; executing its x86_64 binaries on this arm64 host fails
  (`cannot execute: required file not found`, no x86_64 loader;
  `/tmp/opencode/wave21-hosted-deb-verify.log`). On `51996055721` all four
  builds and `sbom` succeeded, then the aggregate validation job failed at
  the `.deb` content check because `dpkg-deb --contents "$DEB" | grep -q`
  triggered SIGPIPE under `set -euo pipefail`; fixed in `cd4bfdf` (capture
  contents once, grep a here-string; local YAML parse, `bash -n` and patched
  check re-run on the hosted `.deb` PASSED) and re-dispatched as
  `51998580954`, which completed success 6/6 (all four builds, `sbom`, and
  `release` validation 19:49:49Z).
- **CI links:** Release `51992493492`, `51995270477` (both concluded failure
  only because the macOS aarch64 leg was cancelled; validation skipped);
  Release `51996055721` (`6c9bd4c`) built all four targets and ran
  validation, failing only on the SIGPIPE check; Release `51998580954`
  (`cd4bfdf`) completed success 6/6 with the patched validation.
- **Limitations:** package is unsigned; no Windows or macOS installers; no
  signing certificates; hosted amd64 package execution on an amd64 system
  not verified; real system installation not tested.
- **Status:** `PARTIALLY_RESOLVED`.

### D-022 — Windows and macOS desktop behaviour unmeasured

- **Issue:** Windows and macOS desktop behaviour (not just compilation) is
  unmeasured.
- **Root cause:** host is Linux arm64 with no Windows/macOS runner, GUI
  session or automation; hosted CI compiles those targets but no behavioural
  measurement was performed.
- **Research:** verified available host tooling (Xvfb only, no WM; no
  Windows/macOS); reviewed desktop tests, which exercise platform-neutral
  `update` logic on Linux; reviewed the APP-04 dialog focus work.
- **Solution / alternatives:** keep status blocked and state exactly what was
  measured (Linux desktop unit tests + Xvfb launch smoke); rejected treating
  compilation or Linux tests as cross-platform GUI behaviour proof, and
  rejected adding unexecuted platform tests.
- **Files:** none specific to D-022; related evidence in
  `apps/desktop/src/a11y.rs`, `apps/desktop/src/app.rs`.
- **Commits:** none specific; `358fd2b` carries related tests.
- **Test commands / results:** Linux desktop suite — PASSED (301 passed);
  `.deb` 15 s Xvfb smoke — PASSED; Windows/macOS desktop behaviour — NOT RUN.
- **CI links:** hosted CI compiles/tests Windows and (when a runner is
  available) macOS: `51995257243` passed Windows jobs and `macos`;
  `51996018694` passed Windows jobs while `macos` was cancelled 19:34:09Z;
  `51998569786` (`cd4bfdf`) passed 11/11 incl. `macos` 19:42:25Z.
  Hosted compilation/unit tests do not measure interactive GUI behaviour.
- **Limitations:** real Windows/macOS launch, native dialogs and screen-reader
  behavior unmeasured.
- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.

### D-023 — iced scroll latency and Slint comparison unmeasured

- **Issue:** iced scroll latency and Slint alternative unmeasured on permitted
  runners.
- **Root cause:** no window manager/display latency harness on host, no
  verified Slint toolchain/licensing evaluation, and no quantitative
  measurement setup.
- **Research:** reviewed desktop shell and roadmap; confirmed no benchmark
  harness or Slint dependency present; Xvfb has no WM for realistic scroll
  timing.
- **Solution / alternatives:** retain provisional iced shell and record
  latency/comparison as unmeasured; rejected swapping renderer without
  toolchain/measurements and rejected inferring latency from unit tests.
- **Files:** none (classification/decision only).
- **Commits:** Wave 21 audit docs.
- **Test commands / results:** scroll latency measurement — NOT RUN; Slint
  comparison — NOT RUN.
- **CI links:** none; no performance workflow exists.
- **Limitations:** no quantitative latency data, no Slint prototype.
- **Status:** `BLOCKED_TECHNICAL`.

### D-024 — Live paid-provider calls and GPU inference untested

- **Issue:** live paid-provider calls and GPU inference are untested.
- **Root cause:** Wave 21 policy forbids paid inference; host has no GPU;
  paid-provider credentials/budget approvals absent; cloud transport is only
  loopback/fake tested.
- **Research:** reviewed `AUDIT/AI_PROVIDER_ARCHITECTURE.md`,
  `cloud-providers`, `local-providers`, `gpu-runtime`; confirmed no GPU
  device present; checked local `llama-completion` CPU run can only prove
  local CPU inference, not paid endpoints or GPU.
- **Solution / alternatives:** keep paid/GPU execution blocked; record the
  CPU-only local translation probe separately; rejected using free endpoints
  as live paid-provider evidence and rejected running paid calls without
  approval.
- **Files:** `crates/local-providers/src/translation.rs`,
  `crates/local-providers/examples/translate_local.rs` (CPU-only local proof,
  not a D-024 resolution).
- **Commits:** `358fd2b`.
- **Test commands / results:** local CPU `translate_local` probe PASSED
  (`elapsed_seconds=8`, stdout `مرحبا، صديقي.`, `/usr/bin/llama-completion`
  version 8681, model Qwen2.5-1.5B-Instruct Q4_K_M); live paid provider —
  NOT RUN; GPU inference — NOT RUN.
- **CI links:** none for paid/GPU; no paid credentials used.
- **Limitations:** no live paid-provider response and no GPU execution
  evidence; capability docs are not measurements.
- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION` (secondary:
  `BLOCKED_EXTERNAL_RESOURCE` for GPU).

### D-030 — `ttf-parser 0.25.1` unmaintained

- **Issue:** `ttf-parser 0.25.1` is unmaintained under RUSTSEC-2026-0192 with
  no fixed release.
- **Root cause:** transitive font-stack dependency; upstream has no newer
  fixed release.
- **Research:** inspected `Cargo.lock` and dependency graph; no patched
  release exists upstream; forcing a fork or downgrading would be an
  unreviewed supply-chain change.
- **Solution / alternatives:** keep dependency and advisory visible, do not
  hide or patch it; rejected unsupported fork/removal and rejected removing
  font parsing.
- **Files:** none (no dependency change in Wave 21).
- **Commits:** none for D-030; Wave 21 audit records state (`358fd2b` .. final docs commit).
- **Test commands / results:** offline `cargo audit --file Cargo.lock
  --no-fetch` — PASSED (exit 0) against the cached 2026-12-23 advisory DB
  (1,689 advisories, 451 dependencies, `/tmp/opencode/wave21-audit-offline-final.log`);
  online refreshed `cargo audit --file Cargo.lock` — PASSED (exit 0;
  `/tmp/opencode/wave21-audit-online.log`, 831 bytes, SHA-256
  `aa5935b1…`; advisory DB commit `bc59f0e1…` dated 2026-12-24); online
  `cargo deny check` — PASSED (exit 0;
  `/tmp/opencode/wave21-deny-online.log`, 112,867 bytes, SHA-256
  `bfe47a14…`, matching the offline log). Both check runs report
  `ttf-parser 0.25.1` RUSTSEC-2026-0192 as an allowed warning
  ("No fixed upgrade is available!") alongside D-055's `lru` warning.
  Hosted Security `audit` and `deny` jobs passed on `51992502957`,
  `51995280103` (job success), `51996064890` and `51998589677` (both full
  runs 5/5 success).
- **CI links:** hosted Security `51992502957` and `51996064890` success 5/5
  (`51996064890` `codeql` 19:38:20Z); `51998589677` success 5/5 (`codeql`
  19:53:33Z).
- **Limitations:** advisory stays open until upstream publishes a fixed
  release; freshness is verified against the 2026-12-24 advisory DB snapshot,
  not a live future database.
- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.

### D-032 — SonarCloud external quality check

- **Issue:** SonarCloud external check failed on cognitive complexity 35 and
  50 against a 30 threshold in `lrc.rs` and `app.rs`.
- **Root cause:** earlier waves refactored the functions; the hosted
  SonarCloud check is an external service with an existing "last analysis has
  failed" state and is not a required branch-protection gate.
- **Research:** inspected `lrc.rs` (unchanged in Wave 21), reviewed Wave 21
  `app.rs` diff (small focus helpers and nine dialog sites), confirmed local
  clippy/rustfmt gates pass. Hosted SonarCloud check runs are visible:
  - on `56ff2d6` check `160753306546` concluded `cancelled` ("last analysis
    has failed"); annotations flagged 2 path-traversal findings in
    `scripts/verify_arabic_benchmark.py` (direct CLI file path) and 3 HTTP
    curl warnings in `.github/workflows/arabic-benchmark.yml`; all were
    addressed in `dd30c0a` (read JSON report from stdin, HTTPS-pinned curl,
    `--fail-with-body`/retry flags);
  - on `dd30c0a` check `160762734105` concluded `cancelled` at 19:13:17Z;
  no public API issue list was readable without a token.
- **Solution / alternatives:** keep local static gates green, apply the code
  fixes for the annotations, and mark external SonarCloud status
  partial/unresolved; rejected claiming a green SonarCloud scan without a
  successful analysis or adding an unverifiable tokenless workflow.
- **Files:** `apps/desktop/src/app.rs` (Wave 21 additions),
  `scripts/verify_arabic_benchmark.py`, `.github/workflows/arabic-benchmark.yml`
  (annotation fixes in `dd30c0a`), no Sonar-specific file.
- **Commits:** `358fd2b` (content), `dd30c0a` (annotation fixes).
- **Test commands / results:** local workspace clippy
  `--all-targets --locked -- -D warnings` PASSED; hosted SonarCloud scan —
  still failed/cancelled externally.
- **CI links:** SonarCloud check runs `160753306546` (`56ff2d6`, cancelled),
  `160762734105` (`dd30c0a`, cancelled).
- **Limitations:** external SonarCloud analysis remains failed/cancelled; no
  token/API access to issues; not a required gate.
- **Status:** `PARTIALLY_RESOLVED`.

### D-033 — Tag-gated release publication never run

- **Issue:** release publication on a version tag, including `SHA256SUMS` and
  build provenance, has never run.
- **Root cause:** publication is gated on a version tag and requires explicit
  owner approval; only tagless dry runs were permitted.
- **Research:** inspected `.github/workflows/release.yml` tag triggers,
  `dry_run=true` dispatch path, validation and `ncipollo/release-action`
  publication step; confirmed Wave 21 adds `.deb` build/upload/validation
  without creating tags or release jobs otherwise.
- **Solution / alternatives:** extend the dry-run/release pipeline for the
  unsigned `.deb`, leave tag-gated publication untouched and blocked on
  owner approval; rejected creating a tag/draft release without approval.
- **Files:** `.github/workflows/release.yml`,
  `scripts/build_linux_deb.sh`, `scripts/verify_linux_deb.sh`.
- **Commits:** `358fd2b` (content); `cd4bfdf` (release validation `.deb`
  content-check SIGPIPE fix).
- **Test commands / results:** YAML parse PASSED (3 jobs); local `.deb`
  build/verify PASSED; tagless hosted release dry runs dispatched and
  executed: `51992493492` (`56ff2d6`) and `51995270477` (`dd30c0a`) built
  Linux/Windows/macOS artifacts but each concluded failure solely at a
  cancelled `build (aarch64-apple-darwin)` job, so `sbom` and `release`
  validation were skipped; `51996055721` (`6c9bd4c`) built all four target
  builds and `sbom`, then its `release` validation job failed 19:36:13Z on
  the `.deb` content-check SIGPIPE bug, fixed in `cd4bfdf`; patched re-run
  `51998580954` completed **success** 6/6 (validation 19:49:49Z). No tag,
  release or publication exists.
- **CI links:** Release `51992493492`, `51995270477`, `51996055721`,
  `51998580954` (dry runs, `dry_run=true`; never published).
- **Limitations:** tag-gated publication, `SHA256SUMS` publication path and
  provenance on a real tag remain unproven; no tag exists.
- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION`.

### D-055 — `lru 0.16.4` unsound via optional `iced_wgpu`/`cryoglyph`

- **Issue:** `lru 0.16.4` is unsound under RUSTSEC-2026-0253 in the optional
  `iced_wgpu`/`cryoglyph` graph.
- **Root cause:** no patched `cryoglyph` release compatible with patched
  `lru` (`>=0.18.2`); `cryoglyph 0.1.0` requires `^0.16`; the default
  resolved `tiny-skia` graph excludes the optional branch.
- **Research:** inspected `Cargo.lock` optional entries and upstream
  compatibility; forcing `lru >=0.18.2` would break `cryoglyph 0.1.0`;
  disabling optional `iced_wgpu` is already the effective default state.
- **Solution / alternatives:** keep default `tiny-skia` path, do not enable
  the optional feature, wait for upstream patched release, keep advisory
  visible; rejected forced patches/unsupported dependency overrides.
- **Files:** none (no dependency change).
- **Commits:** Wave 21 audit commits only.
- **Test commands / results:** default workspace tests PASSED (2851 when
  recorded; 2867 at CLI-wiring head `1892565`);
  offline `cargo audit --file Cargo.lock --no-fetch` PASSED (exit 0) with
  `lru 0.16.4` RUSTSEC-2026-0253 as an allowed unsound warning against the
  2026-12-23 cached DB; online refreshed `cargo audit --file Cargo.lock` and
  online `cargo deny check` PASSED (exit 0; advisory DB commit `bc59f0e1…`
  dated 2026-12-24, 1,691 advisories); offline `cargo deny --offline check`
  PASSED (exit 0), offline advisories run gathered 340 crates with 0
  errors/warnings/notes and filtered the optional
  `iced_wgpu`/`cryoglyph`/`lru` branch from the checked graph
  (`/tmp/opencode/wave21-deny-offline2.log`,
  `/tmp/opencode/wave21-deny-offline-final.log`). No patched upstream
  release known.
- **CI links:** hosted Security `audit`/`deny` passed in `51992502957`,
  `51995280103` and `51996064890` (job success; runs' overall statuses as in
  the table above).
- **Limitations:** advisory remains in `Cargo.lock`'s optional graph until
  upstream fixes it; the default graph excludes it; only the optional
  `iced_wgpu` feature would pull it in.
- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.

### D-094 — Local ASR/TTS/diarization gap; forced alignment absent

- **Issue:** local ASR/TTS/diarization execution gap; word-level forced
  alignment absent; runtime/model not bundled; desktop not wired at Wave 21
  (desktop speech panel wired in PR #54, `a713925`).
- **Root cause:** no accuracy-safe forced-alignment implementation existed;
  runtime/model are user-supplied; desktop has no alignment workflow; CLI had
  no `align` subcommand until `1892565`.
- **Research:** inspected whisper.cpp `whisper-cli` timing/word output schema,
  existing forced-alignment module and fixtures; designed language-aware
  normalization for Arabic (diacritics, alef variants, punctuation), refusal
  on low-confidence/unrelated recognition, and interpolation only between
  measured anchors; inspected real Arabic audio fixture and model requirements;
  inspected CLI command structure for a local-only `align` subcommand.
- **Solution / alternatives:** rewrite forced alignment at library level,
  add real whisper.cpp Arabic integration test, keep accuracy-safe refusal,
  and wire the CLI `align` subcommand (`1892565`, requires `AUDIO TRANSCRIPT`
  and `--language`, accepts paired `--whisper-cli`/`--whisper-model` or
  environment/PATH discovery, defaults to `<audio stem>.aligned.srt`, keeps
  transcript wording and takes only timings from whisper.cpp, refuses a blank
  transcript before running, exits 0 on write and 2 on failure); rejected
  naive global word spreading, bundling a large model, or adding unverified
  desktop UI.
- **Files:** `crates/forced-alignment/src/lib.rs`,
  `crates/forced-alignment/Cargo.toml`,
  `crates/forced-alignment/tests/real_whisper_arabic.rs`,
  `crates/forced-alignment/tests/fixtures/arabic.wav`,
  `apps/cli/Cargo.toml`, `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`,
  `apps/cli/tests/cli.rs`.
- **Commits:** `358fd2b` (alignment engine), `1892565` (CLI wiring).
- **Test commands / results:** at `1892565`, local `cargo test --workspace
  --locked` PASSED **2867 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-cli-workspace-test.log`); forced-alignment crate 15
  tests passed; `real_whisper_cli_aligns_an_arabic_transcript` PASSED in
  7.73 s with whisper.cpp v1.9.6 `ggml-base.bin`; existing
  `real_whisper_cli_transcribes_speech_into_aligned_words` PASSED in 3.05 s;
  fixture 99,884 bytes SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`;
  CLI library 35 tests and `apps/cli/tests/cli.rs` 20 tests passed. Real CLI
  smoke PASSED locally: `align` on `arabic.wav` + transcript with whisper.cpp
  v1.9.6 `whisper-cli` and `ggml-base.bin` (~4 s) wrote 85 bytes
  `/tmp/opencode/wave21-cli-smoke/aligned.srt`, SHA-256
  `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`,
  cue `00:00:00,040 --> 00:00:02,000`, text `كَيْفَ حَالُكَ يَا صَدِيقِي`.
- **CI links:** `.github/workflows/arabic-benchmark.yml` executed hosted runs
  `51992279769` (`56ff2d6`), `51995257163` (`dd30c0a`), `51996018626`
  (`6c9bd4c`), `51998569771` (`cd4bfdf`) and `52005209072` (`1892565`) — all
  success; each run builds pinned whisper.cpp v1.9.6, verifies pinned FLEURS
  `ar_eg` and `ggml-base.bin` hashes, runs the strict real-whisper tests,
  evaluates 30 clips and validates the report. The last run reported
  `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372 language='ar' model='ggml-base.bin'` (20:41:48Z).
- **Limitations:** no bundled runtime/model; CLI `align` relies on
  user-supplied `whisper-cli` and model; single dialect / limited benchmark;
  smoke covered one cue.
- **Post-Wave-21:** PR #54 (`9f9ba22`, merged `a713925`) wires forced
  alignment into the desktop speech panel (`align_with_cancel`,
  `speech::Alignment`/`align_transcript`, insert/replace, English/Arabic
  locale keys); PR #56 (`0233b36`, merged `40a6c1d`) wires local translation
  into the desktop AI panel's Local provider. Model/runtime bundling remains
  unresolved.
- **Status:** `PARTIALLY_RESOLVED` (library-level, CLI `align` and desktop
  forced-alignment wiring `RESOLVED_VERIFIED`; runtime/model bundling
  unresolved).

## 4. Forced alignment and local translation (new capability detail)

### Forced alignment (`crates/forced-alignment`)

- New public API: `align`, `align_with`, `align_segments`,
  `paragraphs_from_segments`; language-aware alignment with Arabic
  normalization (diacritics, alef variants, punctuation), confidence gating
  (`unrelated_recognition_is_refused_rather_than_guessed`,
  `no_recognized_words_is_refused_rather_than_guessed`) and interpolation
  only between measured anchors
  (`fake_whisper_interpolates_a_missed_word_between_measured_anchors`).
- Layout helpers retained (`a_line_breaks_at_the_character_limit`,
  `a_line_never_breaks_before_the_first_word`).
- 15 crate unit tests PASSED; real Arabic Whisper integration test PASSED
  locally with pinned whisper.cpp v1.9.6 and `ggml-base.bin`
  (SHA-256 `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`);
  fixture `arabic.wav` 99,884 bytes SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`.
- Commit: `358fd2b`.

### Local translation (`local-providers`, `translation-engine`)

- `LlamaCompletion` process adapter in
  `crates/local-providers/src/translation.rs` (1,031 lines, 13 unit tests):
  discovers `llama-completion` via explicit path/env (`LLAMA_COMPLETION_ENV`),
  model via explicit path/env (`LLAMA_MODEL_ENV`), fixed deterministic flags
  (`-m <model> -p <prompt> -n 512 -c 4096 -t 2 --single-turn
  --no-display-prompt --no-escape --temp 0 --seed 1`), 4 KiB input cap,
  64 KiB stdout cap, 8 KiB stderr cap, 120 s timeout, process-group
  cancellation, strict UTF-8/non-empty output and typed
  `NotAvailable`/`Operation` errors. The `File` import used only in a
  `cfg(unix)` test branch was removed in `6c9bd4c` to satisfy Windows clippy.
- `translate_subtitle_local_first` in `crates/translation-engine/src/lib.rs`:
  prefers local translation per non-blank cue, preserves blank cues and
  timings, falls back to cloud only on `NotAvailable`, returns `Error::Local`
  on operation errors/blank answers without cloud fallback, and preserves the
  existing cloud path when no local provider is supplied. 7 new tests PASSED.
- At Wave 21 there was no desktop caller for `LlamaCompletion` or
  `translate_subtitle_local_first`; the CLI `translate` subcommand was added
  in `1892565` (see below) and the desktop AI panel's Local provider in
  PR #56 (`0233b36`, merged `40a6c1d`).
- Real local probe PASSED with `/usr/bin/llama-completion` 8681 (SHA-256
  `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`) and
  Qwen2.5-1.5B-Instruct Q4_K_M GGUF 1,117,320,736 bytes (SHA-256
  `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`):
  input `Hello, my friend.` target `ar`, stdout `مرحبا، صديقي.`,
  `elapsed_seconds=8` including a 3.07 s cargo build step
  (`/tmp/opencode/wave21-llama-probe.{stdout,stderr}`,
  `/tmp/opencode/wave21-llama-probe-time.log`).
- No paid inference, no cloud call, no model bundled/committed.

### CLI wiring (`apps/cli`, commit `1892565`)

- `align` requires `<AUDIO> <TRANSCRIPT> --language <LANG>`; optional
  `-o/--output` (default `<audio stem>.aligned.srt` beside the audio),
  `--to FORMAT` (default `srt`), paired `--whisper-cli`/`--whisper-model`
  (environment `SUBTITLE_RUST_WHISPER_CLI`/`SUBTITLE_RUST_WHISPER_MODEL` and
  `PATH` fallback), `--force`. It keeps the transcript wording and takes
  only timings from whisper.cpp; a blank transcript is refused before running
  (`the transcript is empty; there is nothing to align`); exit 0 written,
  2 nothing written.
- `translate` requires `<FILE> --to <LANG>`; optional `-o/--output` (default
  in-place), `--format FORMAT` (requires `--output`, defaults to detected
  input format), `--llama-completion PATH` (overrides
  `SUBTITLE_RUST_LLAMA_COMPLETION` and `PATH`), `--llama-model PATH`
  (overrides `SUBTITLE_RUST_LLAMA_MODEL`), `--force`. It configures only the
  local provider through a `NoCloud` wrapper (cloud fallback is refused), so
  a missing local runtime/model is an explicit error; exit 0 written, 2
  nothing written.
- Tests: CLI library 35 tests and `apps/cli/tests/cli.rs` 20 end-to-end
  tests (16 net new; fake whisper/llama scripts with `test-support`
  retry-serialization for hosted `ETXTBSY`); workspace total **2867 passed,
  0 failed, 0 ignored, 68 result lines** (`/tmp/opencode/wave21-cli-workspace-test.log`).
- Real-tool local smoke PASSED (`/tmp/opencode/wave21-cli-smoke/`):
  - `align` with whisper.cpp v1.9.6 `whisper-cli` + `ggml-base.bin` (~4 s):
    `input.srt` 50 bytes SHA-256
    `823ae80af33c04b062e282de372bc6457f31e9bf28e6387c294c334c8b396d12`,
    `transcript.txt` 51 bytes SHA-256
    `a7a750538e71e6aea95bf4eabdc0067eddbb7ca3366b7349ac799a7ff4952330`,
    `arabic.wav` SHA-256
    `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`
    → `aligned.srt` 85 bytes SHA-256
    `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`
    with cue `00:00:00,040 --> 00:00:02,000`, text
    `كَيْفَ حَالُكَ يَا صَدِيقِي`.
  - `translate` with `/usr/bin/llama-completion` + Qwen2.5-1.5B-Instruct
    Q4_K_M (~7.4 s): `translated.srt` 58 bytes SHA-256
    `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`,
    cue `00:00:00,500 --> 00:00:02,000`, text `مرحبا، صديقي.`.
- No desktop caller at Wave 21 (CLI in `1892565`, desktop AI panel in PR #56); no runtime/model bundled; smoke covered one cue each.

## 5. Arabic benchmark (reproducible hosted workflow)

- New `.github/workflows/arabic-benchmark.yml` (1 job, triggers
  `pull_request`, push to `main`, `workflow_dispatch`; `contents: read`;
  concurrency per ref; `ubuntu-latest`, 60 min timeout).
- Pinned inputs:
  - whisper.cpp tag `v1.9.6`, annotated tag object
    `00c1630c14fc8fc187aa4c5ae3975d81ac2e6517`, peeled commit
    `96ec4d9823e9d0211944172da35f9f29134af990` (job fails if checkout HEAD
    differs).
  - FLEURS `ar_eg` revision
    `70bb2e84b976b7e960aa89f1c648e09c59f894dd`: `data/ar_eg/test.tsv`
    324,236 bytes SHA-256
    `af9b9aa3f99c39f90e7f8417f10f2f45a7f783441c6a27abfc2c1bededed4af1`;
    `data/ar_eg/audio/test.tar.gz` 243,532,527 bytes SHA-256
    `787dc348725c0924ff58c8e379d4ef41a7e488dc2ab2990a0eba4a063856edb1`;
    extracted members under `test/<file>.wav`.
  - `ggml-base.bin` 147,951,465 bytes SHA-256
    `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`.
- Job steps: build pinned whisper.cpp from source; fetch/verify FLEURS TSV and
  audio tarball hashes; fetch/verify `ggml-base.bin`; run
  `real_whisper_arabic` and `real_whisper_integration` with
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` and reject any `skipping the`
  output; run `cargo run --release --locked -p asr-engine --example evaluate_arabic`
  on 30 clips; validate with `scripts/verify_arabic_benchmark.py` enforcing
  30 clips, dataset/revision identity, non-empty hypotheses, finite rates and
  ceilings (strict WER ≤ 0.70, normalized WER ≤ 0.60, normalized CER ≤ 0.25);
  write job summary; upload report and logs (`if: always()`). No data/model
  is committed.
- Local validation of the checker and existing Wave 19 measured reports:
  base report — PASS (`clips=30 strict_wer=0.5390 normalized_wer=0.4433
  strict_cer=0.1721 normalized_cer=0.1372 language='ar'
  model='ggml-base.bin'`); tiny report — PASS (`0.6441/0.5702/0.2333/0.1961`);
  negative 29-clip report — exit 1 with `FAIL: dataset clips 29 != 30`
  (`/tmp/opencode/wave21-validator-final.log`,
  `/tmp/opencode/wave21-bad-report.json`).
- Wave 19 measured results (historical, recorded under
  `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`):
  - `ggml-base.bin`: strict WER 53.8983%, normalized WER 44.3316%, strict CER
    17.2120%, normalized CER 13.7168% (30 clips).
  - `ggml-tiny.bin`: 64.4068%, 57.0220%, 23.3312%, 19.6052% (30 clips).
- Hosted Arabic benchmark workflow: **executed and PASSED** in runs
  `51992279769` (`56ff2d6`), `51995257163` (`dd30c0a`, after validator fixes),
  `51996018626` (`6c9bd4c`) and `51998569771` (`cd4bfdf`); hosted report
  output (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372 model='ggml-base.bin'`). The validator, strict
  real-whisper tests and evaluation execute end-to-end on the hosted runner.
  Status: `RESOLVED_VERIFIED` for the hosted benchmark job; the benchmark
  itself remains one dialect / 30 clips and is not a general Arabic accuracy
  certification.

## 6. Accessibility and Phase 2.5 evidence (APP-01..APP-06)

Full matrix: `AUDIT/WAVE21_PHASE25_MATRIX.md`.

- APP-01/APP-03: existing explicit focus ring, F6 jump-to-editor, RTL ring
  reversal remain code-tested; no running-Window tab-order observation.
- APP-02: application-level panel focus entry/return tests; Iced 0.14 buttons
  unfocusable, so focus cannot return to invoking buttons; side panels
  non-modal without focus trap.
- APP-04: `a11y::dialog_return_target(saved, open)` (returns saved target when
  still in active ring, otherwise `FocusTarget::Editor`) and
  `app.rs::focus_after_dialog(saved)`; all 9 blocking `rfd` dialog call sites
  capture `saved = self.focused_target` and restore focus after the dialog on
  early-return and continuation paths. Tests:
  `dialog_return_restores_a_visible_target_and_falls_back_to_the_editor`,
  `closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor`.
  Per-platform native dialog behaviour unverified.
- APP-05: status line stays plain `text(&self.status)`; no live-region or
  AccessKit tree in Iced 0.14 and no screen reader/AT-SPI bridge on host
  (`pyatspi` absent). No announcement support claimed; `BLOCKED_TECHNICAL`.
- APP-06: explicit Tab/Shift-Tab/F6 application handling tested; Enter relies
  on Iced defaults; partial.
- Environment evidence: no WM under Xvfb, no audio device, no screen reader;
  only `xvfb-run` bounded launch smoke (15 s desktop process alive) plus
  unit/application-level tests. This is not a WCAG conformance certification.
- Phase 2.5 overall: `PARTIAL`.

## 7. Architecture, dependencies, and security changes

- **Dependencies:** only dev-dependencies added to
  `crates/forced-alignment/Cargo.toml` (`tempfile = "3.27.0"`,
  `test-support` path crate); `Cargo.lock` +2 dependency lines for
  `forced-alignment` (`tempfile`, `test-support`). No new runtime dependency,
  no renderer change, no `lru`/`cryoglyph`/`ttf-parser` change.
- **Architecture:** added `local-providers::translation` module and
  re-exports (`LLAMA_COMPLETION_ENV`, `LLAMA_MODEL_ENV`, `LlamaCompletion`,
  `LocalTranslation`); added `translate_subtitle_local_first` and
  `translation_error::Error::Local`; rewrote forced alignment; release
  workflow `.deb` build/upload/validation; desktop app dialog focus
  restoration; desktop media real-player loopback test; new Arabic benchmark
  workflow. No production desktop UI wiring for forced alignment/local
  translation.
- **Security / supply chain:** gitleaks git and directory scans PASSED with no
  leaks (`/tmp/opencode/wave21-gitleaks-git-final.log`,
  `/tmp/opencode/wave21-gitleaks-dir-final.log`, `/tmp/opencode/wave21-gitleaks-{git,dir}.log`),
  and hosted `gitleaks` passed on all four Wave 21 Security runs. Offline
  `cargo audit --file Cargo.lock --no-fetch` PASSED (exit 0; 2026-12-23
  cached DB, commit `6c06395c4661f1b5e775137d274fe4a5b7bab578`, 1,689
  advisories, 451 dependencies) and offline `cargo deny --offline check`
  PASSED (exit 0; 340 crates, 0 advisories findings). Online refreshed
  `cargo audit --file Cargo.lock` PASSED (exit 0; advisory DB commit
  `bc59f0e1…` dated 2026-12-24, 1,691 advisories, 451 dependencies;
  `/tmp/opencode/wave21-audit-online.log`) and online `cargo deny check`
  PASSED (exit 0; `/tmp/opencode/wave21-deny-online.log`, matching the
  offline log SHA-256 `bfe47a14…`), with 2 allowed warnings:
  `ttf-parser 0.25.1` RUSTSEC-2026-0192 and `lru 0.16.4` RUSTSEC-2026-0253.
  Hosted Security `audit`/`deny`/`gitleaks`/`sbom` jobs passed on `51996064890`
  (`6c9bd4c`) and `51998589677` (`cd4bfdf`; both full runs 5/5 success), while
  the `dd30c0a` Security run was cancelled at `codeql`
  after those four jobs passed. Error memory
  (`$HOME/.local/share/opencode/errors.db`) total **423** rows after Wave 21
  additions (new rows for Windows clippy unused `File`, foreign-arch hosted
  `.deb` verification limitation, the release validation SIGPIPE bug and
  the flaky translation script-test ETXTBSY race, plus the prior Wave 21
  rows). No secrets were printed or committed; no
  tests/gates were disabled.
- **SonarCloud (external):** check runs `160753306546` (`56ff2d6`) and
  `160762734105` (`dd30c0a`) concluded `cancelled` with "last analysis has
  failed"; not a required gate; no token; code fixes for the `56ff2d6`
  annotations landed in `dd30c0a`.
- **Approvals:** owner authorized Wave 21 blocker resolution, local commits,
  push, PR and hosted verification per the mission. No approval for tags,
  releases, publication, paid inference, force-push, destructive git, or
  credential disclosure; none performed.

## 8. Packaging deliverable

- `scripts/build_linux_deb.sh` builds an unsigned `.deb` for the arm64 host
  (or `--arch`) with desktop binary, CLI binary, hicolor icons (32/64/128/512),
  `subtitle-edit.desktop`, README and LICENSE under
  `/usr/share/doc/subtitle-edit/`; no maintainer scripts; unsigned.
- Local final artifact: `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb`
  57,425,608 bytes SHA-256
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`
  (Installed-Size 386,904 KiB; Package `subtitle-edit`, Version `0.1.0`,
  Architecture `arm64`, Maintainer `ZeidexSoft`, Depends/Recommends recorded
  in metadata; `desktop-file-validate` PASSED; extracted CLI prints
  `subtitle-edit-cli 0.1.0`; 15 s Xvfb smoke kept desktop alive).
- Hosted Release workflow artifact: `subtitle-edit_0.1.0_amd64.deb`
  9,352,350 bytes SHA-256
  `c027b56d179621bffbf76729b19f93e7e3b57242938beb7f8a400ed45e57bd16`
  downloaded from dry run `51995270477` (`dd30c0a`); `dpkg-deb --info` /
  `--contents` and required-field checks PASSED; execution of its x86_64
  binaries on this arm64 host fails (`cannot execute: required file not
  found`, no `/lib64/ld-linux-x86-64.so.2`;
  `/tmp/opencode/wave21-hosted-deb-verify.log`).
- Release workflow integration: build `.deb` on `ubuntu-latest`, upload
  artifact `subtitle-edit-linux-deb`, and validate in the release validation
  job (exactly one `.deb`, `dpkg-deb --info`, both binaries listed, version
  matches workspace version). Hosted dry runs `51992493492` (`56ff2d6`),
  `51995270477` (`dd30c0a`), `51996055721` (`6c9bd4c`) and `51998580954`
  (`cd4bfdf`) executed the Linux `.deb` build/upload leg; validation was
  skipped in the first two because a macOS runner job was cancelled, failed
  on the `51996055721` SIGPIPE `.deb`-check bug (fixed `cd4bfdf`), and the
  patched re-run `51998580954` completed **success** 6/6 including the
  `release` validation job (19:49:49Z).
- Limitations: unsigned; no Windows/macOS installers; hosted amd64 `.deb`
  execution not verified on an amd64 host; real system installation not
  tested.

## 9. Verification, local vs hosted, and blockers

- Local final gate PASSED (`/tmp/opencode/wave21-postfix-gate.log`,
  `/tmp/opencode/wave21-postfix-tests.log`, `gate_tests_exit=0`):
  `cargo fmt --all -- --check`; workspace clippy
  `--all-targets --locked -- -D warnings`; `cargo check --workspace --locked`;
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`;
  `cargo build --locked -p subtitle-edit-cli -p subtitle-edit-desktop`;
  `.deb` build + verification; `cargo test --workspace --locked` — 2851
  passed, 0 failed, 0 ignored, 68 result lines. Desktop 301,
  forced-alignment 15 (+ real Arabic 1), asr-engine real whisper 1,
  local-providers 15 (13 translation), translation-engine 19 (7 new). After
  `6c9bd4c` locally: `cargo fmt --all -- --check`, `cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` and
  `cargo test -p local-providers --lib --locked` (15 passed) all passed.
  After `5e8f408`, the same focused checks passed five times and full
  `cargo test --workspace --locked` PASSED 2,851 tests / 68 result lines
  (`/tmp/opencode/wave21-5e8f408-tests.log`).
- Local gate at CLI-wiring head `1892565` PASSED:
  `cargo fmt --all -- --check`; workspace clippy
  `--all-targets --locked -- -D warnings`; `cargo check --workspace
  --all-targets --locked`; `RUSTDOCFLAGS='-D warnings' cargo doc --workspace
  --no-deps --locked`; `cargo test --workspace --locked` — **2867 passed,
  0 failed, 0 ignored, 68 result lines** (`/tmp/opencode/wave21-cli-workspace-test.log`),
  adding CLI library 35 tests and `apps/cli/tests/cli.rs` 20 end-to-end
  tests (16 net new). Real-tool CLI smoke PASSED: `align` (whisper.cpp v1.9.6
  `whisper-cli` + `ggml-base.bin`) wrote `aligned.srt` 85 bytes SHA-256
  `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`;
  `translate` (`/usr/bin/llama-completion` + Qwen2.5-1.5B-Instruct Q4_K_M)
  wrote `translated.srt` 58 bytes SHA-256
  `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`
  (`/tmp/opencode/wave21-cli-smoke/`).
- Script/static checks PASSED
  (`/tmp/opencode/wave21-validator-final.log`): `bash -n` both scripts,
  `py_compile`, YAML parse for `arabic-benchmark.yml` (1 job), `release.yml`
  (3 jobs), `ci.yml` (8 jobs), `desktop-file-validate`, benchmark validator
  base/tiny/negative cases, `git diff --check`.
- Hosted matrix: see §2. Summary of substantive outcomes:
  - `56ff2d6`: CI failed with 6 failing jobs (fixed in `dd30c0a`);
    Arabic benchmark success; Security success 5/5; Release failure from
    cancelled `build (aarch64-apple-darwin)`.
  - `dd30c0a`: CI 10/11 success (only Windows clippy unused `File`, fixed in
    `6c9bd4c`); Arabic benchmark success; Security cancelled at `codeql`
    after `audit`/`deny`/`gitleaks`/`sbom` success; Release failure from
    cancelled `build (aarch64-apple-darwin)`.
  - `6c9bd4c`: Arabic benchmark success; CI 10/11 success (Windows clippy
    now success; `macos` cancelled 19:34:09Z); Security 5/5 success (`codeql`
    19:38:20Z); Release built all four targets + `sbom`, then validation
    failed only on the SIGPIPE `.deb`-check bug fixed in `cd4bfdf`.
  - `cd4bfdf`: CI 11/11 success; Arabic benchmark success; Release
    `51998580954` success 6/6 (all builds + `sbom` + validation, 19:49:49Z);
    Security `51998589677` success 5/5 (`codeql` 19:53:33Z).
  - `322a635` (docs-only): Arabic benchmark `52000536118` success 20:00:59Z;
    CI `52000536122` concluded `cancelled` with 9 jobs success, `media-ocr`
    failed 19:59:07Z on the flaky translation script-test ETXTBSY race
    (fixed in `5e8f408` serializing the 10 script tests, ADR-W21-16), and
    `macos` cancelled 20:05:14Z without running.
  - `5e8f408`: CI `52001463964` success 11/11 including `media-ocr` at
    20:06:48Z and `macos` at 20:07:31Z; Arabic benchmark `52001463968`
    success 20:08:54Z; local `fmt`, `clippy` and workspace tests (2,851
    passed, 68 result lines) passed.
  - `1892565` (CLI wiring): Arabic benchmark `52005209072` success 20:41:48Z
    (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
    normalized_cer=0.1372 model='ggml-base.bin'`); CI `52005209069` had
    10/11 jobs success by 20:39:07Z (incl. `benchmark`, `desktop`,
    `media-ocr`), and `macos` cancelled 20:51:33Z after 15m01s with zero
    steps (runner not acquired; error memory row added); local gate 2,867
    passed and real-tool CLI smoke passed.
  - `902424f` (PR #48 head, docs-only): CI `52007674651` success 11/11
    (incl. `macos` 21:00:59Z); Arabic benchmark `52007674685` success
    21:01:40Z; PR #48 merged as `d811e41` 21:02:45Z.
  - `d811e41` (`main` merge commit): Arabic benchmark `52008242064` success
    21:07:06Z; CI `52008242083` failure only due to `macos` (arm64)
    cancelled 21:17:49Z (zero steps, capacity) and rerun cancelled
    21:35:59Z; error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`.
  - `f301717` (PR #49 CI fix): CI `52012493285` success 11/11 (`macos`
    on `macos-15-intel`, 10 steps, 12m51s); Arabic benchmark `52012493310`
    success; SonarCloud pass; merged as `333714e` 21:53:16Z.
  - `333714e` (`main`): CI `52014124777` success 11/11 (`macos`
    21:55:57Z–22:10:15Z); Arabic benchmark `52014124719` success 21:56:23Z.
- Online supply-chain checks PASSED: `cargo audit --file Cargo.lock` exit 0
  (`/tmp/opencode/wave21-audit-online.log`; advisory DB commit `bc59f0e1…`,
  2026-12-24, 1,691 advisories, 451 dependencies); `cargo deny check` exit 0
  (`/tmp/opencode/wave21-deny-online.log`; allowed warnings `ttf-parser
  0.25.1` RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253). D-030/D-055
  remain `BLOCKED_EXTERNAL_RESOURCE` pending upstream fixed releases, not
  because of tooling/network.
- Unverified residuals: audible hardware playback; native dialog behavior on
  Windows/macOS/Linux; screen-reader announcements (APP-05); Windows/macOS
  desktop behavior (D-022); GPU and live paid-provider calls (D-024);
  scroll latency/Slint comparison (D-023); tag-gated publication (D-033);
  hosted amd64 `.deb` binary execution; signed artifacts and Windows/macOS
  installers (D-019); external SonarCloud status (D-032); runtime/model
  bundling for local ASR/alignment/translation (desktop forced alignment in
  PR #54 `a713925`, desktop local translation in PR #56 `40a6c1d`, CLI
  `align`/`translate` in `1892565`); upstream credential rotation (D-015).
- Owner-approval blockers: D-033 tag/publication; D-024 paid inference
  budget/credentials and GPU hardware; D-019 code-signing certificates and
  Windows/macOS installers; D-015 upstream rotation (owned upstream).

## 10. Next actions when authorized/runners available

1. Wave 21 is merged and green on `main@333714e`: PR #48 merged `d811e41`,
   PR #49 merged `333714e`; CI `52014124777` success 11/11 and Arabic
   benchmark `52014124719` success; root checkout synced to `main@333714e`.
   The macOS arm64 runner acquisition stall is mitigated by pinning CI's
   `macos` job to `macos-15-intel` (ADR-W21-18).
2. Owner decisions still needed: D-033 tag/publication approval; D-024 paid
   inference budget/credentials and GPU hardware; D-019 code-signing certs
   and Windows/macOS installers; D-015 upstream credential rotation; D-032
   SonarCloud token/scan; GUI/AT/screen-reader and Windows/macOS test
   sessions; runtime/model bundling for local ASR/alignment/translation
   (desktop forced alignment in PR #54 `a713925`, desktop local translation
   in PR #56 `40a6c1d`, CLI `align`/`translate` in `1892565`); execution of
   the hosted amd64 `.deb` on an amd64 system.
3. After any new push, watch CI and the `Arabic ASR benchmark` workflow;
   record run URLs and any failures in `$HOME/.local/share/opencode/errors.db`
   and `AUDIT/INTEGRATION_STATE.md`.

## 11. Post-Wave-21 update — desktop forced alignment (PR #54, 2026-12-27)

- `9f9ba22` (`feat(desktop): wire local forced alignment into the speech
  panel`, 6 files +715/−78) wires local forced alignment into the desktop
  speech panel: `forced_alignment::align_with_cancel` (with a cancellation
  test), `speech::Alignment`/`align_transcript`, background
  busy/generation/cancel state, bounded preview, one-undo-step cue
  insertion/replacement using the existing ASR fields, and English/Arabic
  locale keys.
- Local gate passed: fmt, clippy (`-p subtitle-edit-desktop -p
  forced-alignment -p ui-components --all-targets --locked -- -D warnings`)
  and `cargo test --workspace --locked`; targeted desktop 308 + ui-components
  43 + forced-alignment tests passed. Error-memory row
  `5033c79f-644d-49b7-8ca3-6ab6dc621562` records the clippy
  `type_complexity` fix (`SpeechResultCues` alias).
- PR #54 merged as `a713925` at 2026-12-27T00:33:23Z after head `9f9ba22`
  passed CI `52031217531` (11/11) and Arabic benchmark `52031217524`;
  `main@a713925` CI `52032114105` (11/11) and Arabic benchmark
  `52032114011` passed. SonarCloud external check failed/cancelled (D-032,
  not required).
- D-017/D-094 stay `PARTIAL` for bundled runtime/model and remaining gaps
  (desktop local translation wiring was added later in PR #56, section 12);
  the Wave 21 CLI wiring remains `1892565`.

## 12. Post-Wave-21 update — desktop local translation (PR #56, 2026-12-27)

- `0233b36` (`feat(desktop): wire local translation into the AI panel`,
  7 files, +804/−135) wires local translation into the desktop AI panel:
  `TranslationProviderKind` (Cloud default / Local) and
  `ai_provider`/`ai_llama_binary`/`ai_llama_model` preferences (trimmed,
  old-file default, save/load round trip); `translate_cues_local` runs
  `translate_subtitle_local_first` with `CancellableLocal` and `NoCloud` (no
  cloud fallback) and enforces the provider's 4096-byte per-cue limit before
  a task starts; the AI panel provider picker shows the `llama-completion`
  and GGUF path fields for Local with no endpoint/consent/disclosure, runs on
  the blocking pool with an independent cancel token, and applies results as
  one undo step; the workspace translation stage shares the configuration.
  `FocusTarget::AiLlamaBinary`/`AiLlamaModel` and 11 English/Arabic locale
  keys; 8 new desktop tests.
- Local gate passed: fmt, workspace clippy (`-D warnings`) and `cargo test
  --workspace --locked` — **2883 passed, 0 failed, 0 ignored, 68 result
  lines** (`/tmp/opencode/wtest-local-translation.log`), desktop 316,
  ui-components 43. Error-memory row
  `458d6310-80ca-48e1-abeb-511b27a31a95` records the clippy
  `needless_borrows_for_generic_args` fix in a desktop test (DB total 437).
- PR #56 head `0233b36` passed CI `52037404401` (11/11, including `macos`
  7m41s and `desktop` 2m10s) and Arabic benchmark `52037404335`; SonarCloud
  external check failed (D-032, not required). Merged as `40a6c1d` at
  2026-12-27T01:29:56Z; `main@40a6c1d` Arabic benchmark `52038262690`
  passed and CI `52038262748` passed 11/11 (01:38:22Z).
- D-017/D-094 stay `PARTIAL` for bundled runtime/model and remaining gaps;
  forced-alignment desktop wiring is PR #54 (`a713925`), local-translation
  desktop wiring is PR #56 (`40a6c1d`), CLI wiring remains `1892565`.
