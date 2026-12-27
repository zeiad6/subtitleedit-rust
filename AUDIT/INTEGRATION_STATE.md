# Wave 21 — Integration State

- Recorded: 2026-12-27 (UTC)
- Repository: `zeiad6/subtitleedit-rust`, remote
  `https://github.com/zeiad6/subtitleedit-rust.git`
- Active worktree: `/tmp/opencode/local-translation-docs`
- Current docs branch: `docs/post-local-translation` @ `40a6c1d` (PR #56 merged as `40a6c1d`)
- Root checkout: `/root/Downloads/subtitleedit-rust` — synced to `main` @
  `40a6c1d` (`git fetch origin`, `git checkout main`, `git merge --ff-only
  origin/main`); untracked `.opencode/state/`, `@agent-templates`,
  `SubtitleEdit` preserved and not staged or committed

## Heads and snapshots

| Ref | Commit | Note |
| --- | --- | --- |
| Wave 20 audit snapshot | `9ad5efa` | Historical audit documents left unchanged |
| `main` / `origin/main` (pre-Wave-21) | `d412c9a1b3123a8b862d513dd4f1bd9131cc2398` | PR #44 (`chardetng` 1.0.0 + API migration); zero open PRs before Wave 21 |
| Wave 21 branch base | `d412c9a` | `engineering/wave21-integration` |
| Wave 21 content commit | `358fd2bc44d5ff4729385eb4a92c1407a20377df` | All Wave 21 code, tests, scripts, workflows, README/CHANGELOG and new audit docs |
| Wave 21 state-recording commits | `4a6b46b7d272c825d573ccc3f01741c87b28b0d8`, `70f81be4e9e0feedb333f4ca4fb829c255cc8884`, `56ff2d6e9265b921b24c25a979e6ed3489e0dba8` | Docs-only; `56ff2d6` added offline supply-chain evidence and error-memory count |
| Wave 21 hosted-fix commit | `dd30c0abfd3db6651a8ce07a4b013d64dd9ba6b1` | Fixes for first hosted CI failures and SonarCloud annotations (6 files) |
| Wave 21 Windows-clippy fix | `6c9bd4cfe46666d68ba2070818961acb5219e961` | Drop Windows-unused `File` import in `translation.rs` test |
| Wave 21 release-validation fix | `cd4bfdf17b638d206fba19dd98adbe04d1941dc4` | Fix `.deb` content check SIGPIPE in `release.yml` validation (capture contents once, grep a here-string) |
| Wave 21 docs-only final state | `322a63507afa0c2c333dd9bb5c52a719d347cf23` | Audit docs, README/CHANGELOG and hosted results (`9 files: 7 AUDIT + CHANGELOG + README`) |
| Wave 21 test-race fix | `5e8f408a6bed3b281e1c88f2a55d4b63cc5ede4f` | Serialize fake-script translation tests with a `#[cfg(unix)]` mutex to remove hosted `ETXTBSY`; ADR-W21-16/final report updates |
| Wave 21 CLI wiring | `1892565` | Wire local forced alignment (`align`) and local-first translation (`translate`) into `apps/cli` (5 files: `Cargo.lock`, `apps/cli/Cargo.toml`, `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`; +1127/−6; +16 CLI tests → 2867 workspace tests) |
| Wave 21 final docs heads | `9410129`, `902424f` | Docs-only audit refreshes through the CLI-wiring head; `902424f` was the PR #48 head (CI `52007674651` success 11/11, Arabic `52007674685` success) |
| PR #48 merge | `d811e41e8fc3f252f4376bd5c8d54c904de95311` | `Merge pull request #48 from zeiad6/engineering/wave21-integration` at 2026-12-26T21:02:45Z |
| Wave 21 CI macOS runner fix | `f301717` | PR #49 head: `.github/workflows/ci.yml` `macos` job pinned to `runs-on: macos-15-intel` (job id/name and commands unchanged); CI `52012493285` success 11/11 with `macos` acquired and passed |
| PR #49 merge | `333714e96113e5a4be31e8489e5a98c1e30cbab1` | `Merge pull request #49 from zeiad6/fix/ci-macos-intel-runner` at 2026-12-26T21:53:16Z; CI `52014124777` success 11/11 and Arabic `52014124719` success |
| PR #51 merge | `49b8b1b` | `test(audio-engine): retry ETXTBSY when playback tests spawn script` (head `8ed0487`) merged 2026-12-26T23:00:48Z |
| PR #47 merge | `38b3f0d` | `rustls` 0.23.49 (head `d49abe8`) merged 2026-12-26T23:10:40Z |
| PR #46 merge | `305d59c` | `keyring` 4.2.0 (head `5069d02`) merged 2026-12-26T23:20:04Z |
| PR #52 merge / current `main` | `2befea7` | `fix(media-pipeline): stop presenting and writing while paused` (head `4af0b6d`) merged 2026-12-26T23:28:55Z |
| Branch on `origin` / PR #48 | `engineering/wave21-integration` @ `902424f` | PR #48 MERGED at 2026-12-26T21:02:45Z as `d811e41e8fc3f252f4376bd5c8d54c904de95311` (`base: main`); `902424f` ran CI `52007674651` success 11/11 and Arabic `52007674685` success |
| PR #49 / `fix/ci-macos-intel-runner` | `f301717` | MERGED at 2026-12-26T21:53:16Z as `333714e96113e5a4be31e8489e5a98c1e30cbab1`; fixes macOS arm64 runner acquisition stalls by pinning CI's `macos` job to `macos-15-intel` |
| Remote `origin/main` | `2befea7` | PR #48 merge `d811e41`, PR #49 merge `333714e`, PR #50 merge `1c4d145`, PR #51 merge `49b8b1b`, PR #47 merge `38b3f0d`, PR #46 merge `305d59c`, PR #52 merge `2befea7`; zero tags, releases or publications |
| Tags / releases | none | Zero tags, releases or publications created |

Post-Wave-20 `main` commits before Wave 21: `5468733` (merge Wave 12–20,
PR #43), `728b747` (`taiki-e/install-action` 2.91.5, PR #36), `92640aa`
(`sha2` 0.11.3, PR #38), `fda93be` (`tracing` 0.1.45, PR #40), `cafe907`
(`tracing-subscriber` 0.3.24, PR #41), `f3ad590` (`tokio` 1.55.0, PR #39),
`d412c9a` (`chardetng` 1.0.0 + migration, PR #44, closes #37).

Historical hosted runs on `main@d412c9a` (before Wave 21): CI
`51496071423` success 11/11 jobs; Security `51496177818` success 5/5 jobs
(`audit`, `codeql`, `deny`, `gitleaks`, `sbom`).

## Approvals and prohibitions observed

- Owner authorized Wave 21 blocker resolution, local commits, push, PR and
  hosted verification when network became available.
- No approval for tags, GitHub releases, publication, paid inference,
  force-push, destructive reset, credential disclosure, or signing keys.
  None performed. D-033 stays `BLOCKED_EXTERNAL_AUTHORIZATION`.
- Primary model `opencode/deepseek-v4.1-flash-free`; no paid inference;
  no Kimi/Moonshot or GLM/Zhipu subagents used.

## Changed and added files

Modified tracked files (relative to `d412c9a`; 12 files +1,345 / −81 in
`358fd2b`, plus follow-up fixes):

- `.github/workflows/release.yml` (+35): build unsigned Linux `.deb` on
  `ubuntu-latest`, upload artifact `subtitle-edit-linux-deb`, validate in the
  release validation job (single `.deb`, `dpkg-deb` info, desktop+CLI
  binaries, version match).
- `.github/workflows/ci.yml` (`dd30c0a`): strict media-ocr exclusion guard
  and Unix cfg helpers usage.
- `README.md` (+40/−14 + final docs refresh): Wave 21 status, forced
  alignment, local translation, CLI `align`/`translate`, unsigned `.deb`,
  2867 tests.
- `CHANGELOG.md` (+64 + CLI wiring entry): Wave 21 section.
- `Cargo.lock` (+2): `forced-alignment` dev-dependencies `tempfile`,
  `test-support`.
- `apps/desktop/src/a11y.rs` (+34): `dialog_return_target`.
- `apps/desktop/src/app.rs` (+72/−32): `focus_after_dialog` + save/restore at
  all 9 blocking `rfd::FileDialog` sites.
- `apps/desktop/src/media.rs` (+76): real ffmpeg→player-child PCM loopback
  test.
- `crates/audio-engine/src/playback.rs` (+74): default-sink selection and
  process-sink pause/resume child tests.
- `crates/forced-alignment/Cargo.toml` (+5/−1): `tempfile` and
  `test-support` dev-dependencies; `crates/forced-alignment/src/lib.rs`
  (+663/−35 in `358fd2b`; follow-up +2 in `dd30c0a`): language-aware forced
  alignment rewrite.
- `crates/local-providers/src/lib.rs` (+5): translation module re-exports.
- `crates/local-providers/src/translation.rs` (1,037 lines after
  `dd30c0a`/`6c9bd4c`, 35,578 bytes): `LlamaCompletion` adapter, strict
  process caps/timeout and 13 unit tests.
- `crates/translation-engine/src/lib.rs` (+277/−1):
  `translate_subtitle_local_first`, `Error::Local`, 7 new tests.
- `apps/cli/Cargo.toml` (`1892565`): path dependencies on `asr-engine`,
  `cloud-providers`, `forced-alignment`, `local-providers`,
  `translation-engine`; `test-support` dev-dependency.
- `apps/cli/src/lib.rs` (`1892565`): `align_audio`, `run_alignment`,
  `translate_file`, `NoCloud` no-fallback provider, option validation; 35
  library tests.
- `apps/cli/src/main.rs` (`1892565`): clap `align` and `translate`
  subcommands and exit-code mapping (0 written / 2 nothing written).
- `apps/cli/tests/cli.rs` (`1892565`): 20 end-to-end CLI tests including
  fake `whisper-cli`/`llama-completion` scripts staged via `write_script`
  and serialized with `test_support::retry_while_text_busy` for hosted
  `ETXTBSY`.

New files:

- `.github/workflows/arabic-benchmark.yml` (6,668 bytes after `dd30c0a`):
  hosted Arabic ASR benchmark (pinned whisper.cpp v1.9.6 + FLEURS `ar_eg` +
  base model hashes, strict real tests, 30-clip evaluation, validator,
  artifacts; HTTPS-pinned curl downloads).
- `AUDIT/WAVE21_BLOCKER_REGISTRY.md`: full Wave 21 blocker registry
  (original description, root cause, evidence, dependencies, alternatives,
  selected solution, implementation, tests, limits, status).
- `AUDIT/WAVE21_PHASE25_MATRIX.md`: APP-01..APP-06 matrix, Phase 2.5 overall
  `PARTIAL`.
- `AUDIT/WAVE21_FINAL_REPORT.md`: per-D-ID/APP-ID report.
- `AUDIT/SESSION_CONTINUITY.md`: session checkpoint.
- `AUDIT/ENGINEERING_DECISIONS.md`: ADR-W21-01..14.
- `AUDIT/INTEGRATION_STATE.md` (this file).
- `crates/forced-alignment/tests/fixtures/arabic.wav` (99,884 bytes): real
  Arabic audio fixture, SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`.
- `crates/forced-alignment/tests/real_whisper_arabic.rs` (4,679 bytes):
  real whisper.cpp Arabic forced-alignment test (requires external
  whisper-cli + model env; does not print the strict-run guard phrase).
- `crates/local-providers/examples/translate_local.rs` (2,851 bytes):
  manual real-runtime translation probe.
- `packaging/linux/subtitle-edit.desktop` (412 bytes): desktop entry;
  `desktop-file-validate` PASSED.
- `scripts/build_linux_deb.sh` (5,050 bytes): unsigned `.deb` builder.
- `scripts/verify_linux_deb.sh` (3,422 bytes): `.deb` verifier.
- `scripts/verify_arabic_benchmark.py` (4,902 bytes after `dd30c0a`): report
  validator (reads JSON report from stdin).

No changes to Wave 20 tracked audit files (`AUDIT/DEFECT_REGISTER.md`,
`AUDIT/UPDATED_ROADMAP.md`, `AUDIT/ACCESSIBILITY_AUDIT.md`, historical
Wave reports, `AUDIT/results/` Wave 19 reports). `README.md` and
`CHANGELOG.md` updated for current state. `docs/USER_GUIDE.md` updated in
`dd30c0a`.

## Hosted run matrix (observed via GitHub API, 2026-12-26)

| Head | Workflow | Run | Conclusion | Notes |
| --- | --- | --- | --- | --- |
| `56ff2d6` | CI | `51992279664` | failure | 6 failed jobs: `clippy (windows-latest)`, `check (windows-latest)`, `test (windows-latest)`, `test (ubuntu-latest)`, `macos`, `media-ocr`; 5 success |
| `56ff2d6` | Arabic ASR benchmark | `51992279769` | success | `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 model='ggml-base.bin'` |
| `56ff2d6` | Security | `51992502957` | success | 5/5 jobs (`audit`, `codeql`, `deny`, `gitleaks`, `sbom`) |
| `56ff2d6` | Release | `51992493492` | failure | only `build (aarch64-apple-darwin)` cancelled; `sbom`/`release` skipped |
| `dd30c0a` | CI | `51995257243` | failure | 10/11 success; only `clippy (windows-latest)` failed on unused `File` import at `crates/local-providers/src/translation.rs:707:25`; `macos` and `media-ocr` passed |
| `dd30c0a` | Arabic ASR benchmark | `51995257163` | success | hosted benchmark passed |
| `dd30c0a` | Security | `51995280103` | cancelled | `audit`/`deny`/`gitleaks`/`sbom` success; `codeql` cancelled |
| `dd30c0a` | Release | `51995270477` | failure | Linux/Windows/`x86_64-apple-darwin` builds success; `build (aarch64-apple-darwin)` cancelled 19:27:52Z; `sbom`/`release` skipped; uploaded `subtitle-edit_0.1.0_amd64.deb` |
| `6c9bd4c` | Arabic ASR benchmark | `51996018626` | success | hosted benchmark passed |
| `6c9bd4c` | CI | `51996018694` | failure | 10/11 jobs success including `clippy (windows-latest)`; only `macos` cancelled 19:34:09Z (runner availability) |
| `6c9bd4c` | Security | `51996064890` | success | 5/5 jobs (`codeql` finished 19:38:20Z) |
| `6c9bd4c` | Release | `51996055721` | failure | all four builds success (`aarch64-apple-darwin` 19:30:50Z, Linux 19:30:12Z, Windows 19:31:29Z, `x86_64-apple-darwin` 19:35:30Z) and `sbom` 19:35:55Z; `release` validation failed 19:36:13Z on the `.deb` content check SIGPIPE bug (fixed in `cd4bfdf`) |
| `cd4bfdf` | CI | `51998569786` | success | 11/11 jobs, including `macos` 19:42:25Z and Windows clippy/check/test |
| `cd4bfdf` | Arabic ASR benchmark | `51998569771` | success | hosted benchmark passed |
| `cd4bfdf` | Security | `51998589677` | success | 5/5 jobs (`codeql` finished 19:53:33Z) |
| `cd4bfdf` | Release | `51998580954` | success | 6/6 jobs: Linux 19:42:36Z, `aarch64-apple-darwin` 19:42:55Z, Windows 19:43:49Z, `x86_64-apple-darwin` 19:49:06Z builds; `sbom` 19:49:33Z; `release` validation 19:49:49Z |
| `322a635` | Arabic ASR benchmark | `52000536118` | success | docs-only head; hosted benchmark passed 20:00:59Z |
| `322a635` | CI | `52000536122` | cancelled | docs-only head; 9 jobs success (including benchmark, desktop, Windows clippy/check/test); `media-ocr` failed 19:59:07Z on flaky `translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt` (`Text file busy`, ETXTBSY); `macos` never ran and was cancelled 20:05:14Z |
| `5e8f408` | CI | `52001463964` | success | 11/11 jobs: `media-ocr` success 20:06:48Z, `macos` 20:07:31Z, all Linux/Windows fmt/check/clippy/test/desktop/benchmark jobs success |
| `5e8f408` | Arabic ASR benchmark | `52001463968` | success | hosted benchmark passed 20:08:54Z |
| `1892565` | Arabic ASR benchmark | `52005209072` | success | CLI-wiring head; hosted benchmark passed 20:41:48Z: `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `1892565` | CI | `52005209069` | failure (runner availability) | 10/11 jobs success by 20:39:07Z (fmt, check/clippy/test Ubuntu+Windows, desktop, benchmark, media-ocr); only `macos` cancelled 20:51:33Z after 15m01s with zero steps ("not acquired by Runner of type hosted even after multiple attempts"; error memory row `6e79cf9e-505b-4827-afab-3bcb38722890`, total 425) |
| `902424f` | CI | `52007674651` | success | PR #48 final docs head; 11/11 jobs: `fmt` 20:58:23Z, Ubuntu check/clippy/test 20:58:39Z–20:59:10Z, Windows check/clippy/test 20:59:03Z–21:00:21Z, `benchmark` 20:59:18Z, `media-ocr` 20:59:27Z, `desktop` 21:00:30Z, `macos` (arm64) 21:00:59Z |
| `902424f` | Arabic ASR benchmark | `52007674685` | success | 21:01:40Z; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `d811e41` | Arabic ASR benchmark | `52008242064` | success | PR #48 merge commit on `main`; passed 21:07:06Z |
| `d811e41` | CI | `52008242083` | failure (runner availability) | 10/11 jobs success (fmt, Ubuntu/Windows check/clippy/test, desktop 21:05:32Z, media-ocr 21:04:35Z, benchmark 21:04:29Z); `macos` cancelled 21:17:49Z after 15m01s with zero steps (`steps: []`) — arm64 capacity ("not acquired by Runner of type hosted"; annotation "Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times"); `gh run rerun --failed` attempt 2: `macos` cancelled 21:35:59Z after 15m00s with zero steps; error memory row `4af3f554-fd23-4958-b4c2-f721cebe8e04` (total 429) |
| `f301717` | CI | `52012493285` | success | PR #49 head with `macos` pinned to `macos-15-intel`; 11/11 jobs success, `macos` acquired, 10 steps, 21:39:12Z–21:52:03Z (12m51s) |
| `f301717` | Arabic ASR benchmark | `52012493310` | success | 21:41:46Z; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'`; SonarCloud check passed on PR #49 |
| `333714e` | CI | `52014124777` | success | PR #49 merge commit on `main`; 11/11 jobs success, `macos` on `macos-15-intel` 21:55:57Z–22:10:15Z (10 steps) |
| `333714e` | Arabic ASR benchmark | `52014124719` | success | 21:56:23Z; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `8ed0487` (PR #51 head) | CI / Arabic ASR benchmark | `52020592843` / `52020592869` | success | PR #51 (`test(audio-engine): retry ETXTBSY when playback tests spawn script`) checks passed before merge |
| `49b8b1b` | CI | `52021824398` | success | PR #51 merge commit on `main`; 11/11 jobs success (23:07:50Z) |
| `49b8b1b` | Arabic ASR benchmark | `52021824412` | success | 23:04:48Z |
| `d49abe8` (PR #47 head) | CI / Arabic ASR benchmark | `52021953256` / `52021953238` | success | PR #47 (`rustls` 0.23.49) checks passed before merge |
| `38b3f0d` | CI | `52022963080` | success | PR #47 merge commit on `main`; 11/11 jobs success (23:17:31Z) |
| `38b3f0d` | Arabic ASR benchmark | `52022963012` | success | 23:13:08Z |
| `5069d02` (PR #46 head) | CI | `52023067840` | success | PR #46 (`keyring` 4.2.0) head after merging `main`; 11/11 jobs success including `macos` (8m2s); SonarCloud pass |
| `5069d02` (PR #46 head) | Arabic ASR benchmark | `52023067822` | success | PR #46 benchmark passed |
| `305d59c` | CI | `52024022712` | cancelled | PR #46 merge commit on `main`; 10/11 jobs success, `macos` cancelled 23:29:12Z when the newer `2befea7` `main` commit started (`ci-${{ github.ref }}` `cancel-in-progress: true`); no job failed |
| `305d59c` | Arabic ASR benchmark | `52024022803` | success | 23:22:32Z |
| `4af0b6d` (PR #52 head) | CI | `52024184510` | success | PR #52 (`fix(media-pipeline): stop presenting and writing while paused`) head after merging `main`; 11/11 jobs success, `macos` 6m44s; SonarCloud pass |
| `4af0b6d` (PR #52 head) | Arabic ASR benchmark | `52024184531` | success | PR #52 benchmark passed (3m3s) |
| `2befea7` | CI | `52025016273` | success | PR #52 merge commit on `main`; 11/11 jobs success (`macos` 23:29:15Z–23:36:33Z) |
| `2befea7` | Arabic ASR benchmark | `52025016323` | success | 23:32:30Z; same 30-clip metrics |

The first two Release dry runs lost only the `aarch64-apple-darwin` runner
leg and on `dd30c0a` CodeQL was cancelled (hosted-runner availability). Run
`51996055721` at `6c9bd4c` lifted that block: all four target builds and
`sbom` succeeded, and aggregate `release` validation executed for the first
time, failing only because `dpkg-deb --contents "$DEB" | grep -q` caused a
SIGPIPE under `set -euo pipefail`; `cd4bfdf` fixed the check (capture
listing once, grep a here-string) and re-dispatched the dry run as
`51998580954`, which completed **success** 6/6 (all four builds, `sbom`,
`release` validation 19:49:49Z). The docs-only head `322a635` exposed a real
test race: Arabic benchmark `52000536118` succeeded 20:00:59Z, while CI
`52000536122` ended `cancelled` with nine jobs success, `media-ocr` failed on
`translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt`
(`ETXTBSY` from parallel script writes/forks) and `macos` cancelled 20:05:14Z
without running. Fix commit `5e8f408` serializes the 10 script tests with a
`#[cfg(unix)]` mutex (ADR-W21-16); its CI run `52001463964` completed
**success 11/11** including `media-ocr` (20:06:48Z) and `macos` (20:07:31Z);
its Arabic benchmark run `52001463968` completed **success** 20:08:54Z. The
CLI-wiring commit `1892565` then ran Arabic benchmark `52005209072`
**success** 20:41:48Z (`clips=30 strict_wer=0.5390 normalized_wer=0.4433
strict_cer=0.1721 normalized_cer=0.1372`) and CI `52005209069`, which had
10/11 jobs success by 20:39:07Z, with `macos` then cancelled 20:51:33Z after
15m01s with zero steps (runner not acquired; recorded in error memory,
total 425 rows). The final docs-only head `902424f` then ran CI `52007674651`
**success 11/11** (including `macos` 21:00:59Z) and Arabic benchmark
`52007674685` **success** 21:01:40Z; PR #48 was merged into `main` at
21:02:45Z as `d811e41`. On that merge commit Arabic benchmark
`52008242064` passed 21:07:06Z, while CI `52008242083` was `failure` only
because `macos` was cancelled 21:17:49Z after 15m01s with zero steps and
its `--failed` rerun was cancelled again 21:35:59Z (arm64 capacity
annotation; error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`, total
429). Fix PR #49 (`f301717`) pinned the `macos` job to `macos-15-intel`
(ADR-W21-18); its CI `52012493285` passed 11/11 with `macos` acquired
(21:39:12Z–21:52:03Z, 10 steps) and Arabic benchmark `52012493310` passed,
then merged as `333714e` at 21:53:16Z. The `main@333714e` runs then passed:
CI `52014124777` **success 11/11** (`macos` 22:10:15Z) and Arabic benchmark
`52014124719` **success** 21:56:23Z. Root checkout
`/root/Downloads/subtitleedit-rust` synced to `main@333714e`.

SonarCloud external check: `160753306546` on `56ff2d6` (cancelled, "last
analysis has failed"; annotations: 2 path-traversal findings in
`scripts/verify_arabic_benchmark.py` and 3 curl warnings in
`.github/workflows/arabic-benchmark.yml`), fixed in `dd30c0a`; check
`160762734105` on `dd30c0a` cancelled 19:13:17Z. Not a required gate; no
token; no public API issue list readable.

## Test-count delta (Wave 20 → Wave 21)

Wave 20 baseline 2817 passed / 0 failed (67 result lines) at `50a15d0`.
Wave 21 before CLI wiring: **2851 passed, 0 failed, 0 ignored, 68 result
lines** — delta +34. At CLI-wiring head `1892565`: **2867 passed, 0 failed,
0 ignored, 68 result lines** — delta +50:

| Area | New tests |
| --- | --- |
| `forced-alignment` crate unit tests | +8 (15 total) |
| `forced-alignment` real whisper Arabic integration test | +1 |
| `local-providers` translation adapter tests (`translation.rs`) | +13 |
| `translation-engine` local-first tests | +7 (19 total incl. 8 migration) |
| `apps/desktop` dialog focus restoration (a11y/app/media files) | +3 (301 total) |
| `audio-engine` playback process-sink tests | +2 |
| `apps/cli` `align`/`translate` wiring (`1892565`) | +16 (35 library + 20 end-to-end) |

## Local verification results

All local cargo commands serialized with
`flock -w 7200 /tmp/opencode/w13-cargo.lock env CARGO_TARGET_DIR=/tmp/opencode/w13-integration-target CARGO_BUILD_JOBS=2`
(Rust 1.100.0, edition 2024, `unsafe_code = "forbid"`).

- **Post-fix full gate** (`/tmp/opencode/wave21-postfix-gate.log` exit 0,
  `/tmp/opencode/wave21-postfix-tests.log`, `gate_tests_exit=0`, 19:11Z):
  - `cargo fmt --all -- --check` — PASSED
  - `cargo clippy --workspace --all-targets --locked -- -D warnings` — PASSED
  - `cargo check --workspace --locked` — PASSED
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` — PASSED
  - `cargo build --locked -p subtitle-edit-cli -p subtitle-edit-desktop` — PASSED
  - `scripts/build_linux_deb.sh` + `scripts/verify_linux_deb.sh` — PASSED
  - `cargo test --workspace --locked` — **2851 passed, 0 failed, 0 ignored
    over 68 result lines**, with
    `SUBTITLE_RUST_WHISPER_CLI=/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli`
    and `SUBTITLE_RUST_WHISPER_MODEL=/tmp/opencode/models/ggml-base.bin`
    - `forced-alignment` crate: 15 passed; `real_whisper_arabic`:
      `real_whisper_cli_aligns_an_arabic_transcript` passed in 7.73 s
    - `asr-engine`: 57 lib passed; `real_whisper_integration`:
      `real_whisper_cli_transcribes_speech_into_aligned_words` passed in
      3.05 s
    - `local-providers`: 15 passed (13 new translation tests)
    - `translation-engine`: 19 passed (11 lib incl. 7 new + 8 migration)
    - `apps/desktop`: 301 passed
    - `crates/audio-engine`: passed incl. 2 new playback tests
- **Checks after `6c9bd4c`:** `cargo fmt --all -- --check` PASSED;
  `CARGO_TARGET_DIR=/tmp/opencode/w13-integration-target cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` PASSED;
  `cargo test -p local-providers --lib --locked` — 15 passed.
- **Checks after `5e8f408`:** `cargo fmt --all -- --check` PASSED; `cargo
  clippy -p local-providers --all-targets --locked -- -D warnings` PASSED;
  `cargo test -p local-providers --lib --locked -- --test-threads=16` 15
  passed five consecutive times (`/tmp/opencode/wave21-local-providers-lock-tests.log`);
  full `cargo test --workspace --locked` with whisper env PASSED exit 0 —
  **2851 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-5e8f408-tests.log`).
- **Gate at CLI-wiring head `1892565`:**
  - `cargo fmt --all -- --check` — PASSED
  - workspace clippy `--all-targets --locked -- -D warnings` — PASSED
  - `cargo check --workspace --all-targets --locked` — PASSED
  - `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked` —
    PASSED (`RUSTDOC_OK`)
  - `cargo test --workspace --locked` — PASSED exit 0, **2867 passed,
    0 failed, 0 ignored, 68 result lines**
    (`/tmp/opencode/wave21-cli-workspace-test.log`), including `subtitle-edit-cli`
    library 35 tests and `apps/cli/tests/cli.rs` 20 end-to-end tests (+16 net
    new; fake `whisper-cli`/`llama-completion` scripts staged with
    `write_script` and serialized by `test_support::retry_while_text_busy`)
  - One clippy error during CLI test work (`redundant closure` in the
    `retry_text_busy` forwarding helper) was fixed before the gate and
    recorded in error memory (id `51db8196-0297-4a1c-a975-7411313216ee`,
    category `cli-tests`; total 424 rows).
  - Real-tool CLI smoke PASSED (`/tmp/opencode/wave21-cli-smoke/`; binary
    `/tmp/opencode/w13-integration-target/debug/subtitle-edit-cli`):
    - `align` with whisper.cpp v1.9.6
      `/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli` +
      `/tmp/opencode/models/ggml-base.bin`, inputs `arabic.wav`
      (99,884 bytes, SHA-256
      `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`),
      `transcript.txt` 51 bytes SHA-256
      `a7a750538e71e6aea95bf4eabdc0067eddbb7ca3366b7349ac799a7ff4952330`,
      `input.srt` 50 bytes SHA-256
      `823ae80af33c04b062e282de372bc6457f31e9bf28e6387c294c334c8b396d12`,
      language `ar` → `aligned.srt` 85 bytes SHA-256
      `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`,
      cue `00:00:00,040 --> 00:00:02,000`, text
      `كَيْفَ حَالُكَ يَا صَدِيقِي` (~4 s; transcript wording kept, timings
      from whisper.cpp).
    - `translate` with `/usr/bin/llama-completion` 8681 +
      Qwen2.5-1.5B-Instruct Q4_K_M GGUF, inputs `input.srt` above, target
      `ar` → `translated.srt` 58 bytes SHA-256
      `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`,
      cue `00:00:00,500 --> 00:00:02,000`, text `مرحبا، صديقي.` (~7.4 s;
      local-only, no cloud provider configured).
- **Scripts/static checks** (`/tmp/opencode/wave21-validator-final.log`):
  - `bash -n scripts/build_linux_deb.sh scripts/verify_linux_deb.sh` — PASSED
  - `python3 -m py_compile scripts/verify_arabic_benchmark.py` — PASSED
    (`scripts/__pycache__` removed after check)
  - YAML parse — PASSED: `arabic-benchmark.yml` 1 job, `release.yml`
    3 jobs, `ci.yml` 8 jobs
  - `desktop-file-validate packaging/linux/subtitle-edit.desktop` — PASSED
  - `python3 scripts/verify_arabic_benchmark.py` on
    `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/base/report.json` — PASSED
    (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
    normalized_cer=0.1372 language='ar' model='ggml-base.bin'`)
  - `python3 scripts/verify_arabic_benchmark.py` on the tiny report — PASSED
    (`0.6441 / 0.5702 / 0.2333 / 0.1961`)
  - Negative validator test (`/tmp/opencode/wave21-bad-report.json`,
    29 clips) — exit 1, `FAIL: dataset clips 29 != 30`
  - `git diff --check` — PASSED
- **Gitleaks** (2026-12-26T18:09Z, re-run after Wave 21 commits):
  - `gitleaks git --no-banner --redact .` — PASSED, 505 commits,
    20,570,753 bytes (20.57 MB), no leaks
    (`/tmp/opencode/wave21-gitleaks-git-final.log`)
  - `gitleaks dir --no-banner --redact .` — PASSED, 11,305,125 bytes
    (11.31 MB), no leaks (`/tmp/opencode/wave21-gitleaks-dir-final.log`)
  - Earlier runs: git 503 commits / 20.33 MB no leaks; dir 11.19 MB no leaks
    (`/tmp/opencode/wave21-gitleaks-{git,dir}.log`).
- **Supply-chain audit/deny** — offline cached AND online refreshed PASSED:
  - `cargo audit --file Cargo.lock --no-fetch` — PASSED exit 0 against 1,689
    advisories / 451 dependencies from `/root/.cargo/advisory-db` commit
    `6c06395c4661f1b5e775137d274fe4a5b7bab578` dated 2026-12-23; allowed
    warnings `ttf-parser 0.25.1` RUSTSEC-2026-0192 ("No fixed upgrade is
    available!") and `lru 0.16.4` RUSTSEC-2026-0253 ("Upgrade to >=0.18.2
    (patched)") (`/tmp/opencode/wave21-audit-offline-final.log`).
  - `cargo deny --offline check` — PASSED exit 0 (`advisories ok, bans ok,
    licenses ok, sources ok`; 21 duplicate entries + 2 unmatched license
    warnings `CC0-1.0`/`MIT-0`;
    `/tmp/opencode/wave21-deny-offline-final.log`, 112,867 bytes, SHA-256
    `bfe47a141f58866d6e03402e32ef848f13266cf2457106cfb5c7349ebb1ea8df`);
    offline advisories run gathered 340 crates, `advisories ok: 0 errors,
    0 warnings, 0 notes` (`/tmp/opencode/wave21-deny-offline2.log`).
  - Online `cargo audit --file Cargo.lock` — PASSED exit 0
    (`/tmp/opencode/wave21-audit-online.log`, 831 bytes, SHA-256
    `aa5935b1f01f41ec2a6bf481ab182deba4331a1e321074374302d66767cdb7e1`):
    1,691 advisories, 451 dependencies, advisory DB commit
    `bc59f0e1a3b483937cc168f612e1fee83e0216ec` dated 2026-12-24, same 2
    allowed warnings.
  - Online `cargo deny check` — PASSED exit 0
    (`/tmp/opencode/wave21-deny-online.log`, 112,867 bytes, SHA-256
    `bfe47a141f58866d6e03402e32ef848f13266cf2457106cfb5c7349ebb1ea8df` —
    matches offline report): `advisories ok, bans ok, licenses ok, sources ok`,
    same allowed warnings.
  - D-030/D-055 remain `BLOCKED_EXTERNAL_RESOURCE` pending upstream fixed
    releases; no dependency change was made.
- **Error memory:** total **423** rows after Wave 21 additions
  (`$HOME/.local/share/opencode/errors.db`, verified by `SELECT COUNT(*)`):
  latest row `ci-flaky-test` for the hosted `ETXTBSY` script-test race:
  id `86ae963b-7d26-4da7-80ad-82bef8a1fe4e` (`2026-12-26`,
  `crates/local-providers/src/translation.rs`);
  - earlier Wave 21 dev/check rows: 3 clippy/rustdoc fixes
    (`unwrap_or_default`, `std::fs::read`, private intra-doc link),
    `cargo audit` network failure, `cargo deny` timeout, GitHub network
    outage, cargo-deny `-L` flag-placement exit 2,
    `CARGO_NET_OFFLINE=true` cargo-deny advisories timeout;
  - hosted-fix rows: Windows clippy unused `File` import
    (`ci-windows-clippy`, id `f819bc0e-…`); foreign-architecture hosted
    `.deb` execution limit (`verification-host-arch`, id `4dc83849-…`);
    release validation SIGPIPE `.deb` check (`ci-validation`, id
    `22005ab4-8323-446b-a8f4-e6aea7a59a97`).
  - Each inserted with explicit column names and verified by `SELECT`.
- **Real local model probe** (CPU-only, no paid inference):
  - `/usr/bin/llama-completion` version 8681 (Debian), SHA-256
    `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`
    (2,297,600 bytes)
  - Qwen2.5-1.5B-Instruct Q4_K_M GGUF 1,117,320,736 bytes, SHA-256
    `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`
  - Input `Hello, my friend.` target `ar` → stdout `مرحبا، صديقي.`;
    `elapsed_seconds=8` including ~3.07 s cargo build step
    (`/tmp/opencode/wave21-llama-probe.stdout`,
    `/tmp/opencode/wave21-llama-probe.stderr`,
    `/tmp/opencode/wave21-llama-probe-time.log`)
- **Real whisper.cpp** pinned v1.9.6, `whisper-cli` at
  `/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli`,
  `ggml-base.bin` 147,951,465 bytes SHA-256
  `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`.

## Packaging deliverable

Local arm64 artifact:

- Artifact: `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb`
- Size: **57,425,608 bytes**
- SHA-256:
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`
- Metadata verified: Package `subtitle-edit`, Version `0.1.0`, Architecture
  `arm64`, Maintainer `ZeidexSoft`, Installed-Size 386,904 KiB, unsigned.
- Contents: desktop binary `subtitle-edit`, CLI `subtitle-edit-cli`, hicolor
  icons (32/64/128/512), `subtitle-edit.desktop`, README, LICENSE under
  `/usr/share/doc/subtitle-edit/`; no maintainer scripts.
- Checks PASSED: `dpkg-deb --info` / `--contents`, `desktop-file-validate`,
  extracted CLI `--version` → `subtitle-edit-cli 0.1.0`, 15 s `xvfb-run`
  launch smoke (process stayed alive for the window).
- Build/verify logs: `/tmp/opencode/wave21-deb-build.log`,
  `/tmp/opencode/wave21-deb-verify.log`.

Hosted amd64 artifact (from Release dry run `51995270477` at `dd30c0a`):

- Artifact: `/tmp/opencode/wave21-hosted-deb/subtitle-edit_0.1.0_amd64.deb`
- Size: **9,352,350 bytes**; SHA-256
  `c027b56d179621bffbf76729b19f93e7e3b57242938beb7f8a400ed45e57bd16`
- `dpkg-deb --info/--contents` and required-field checks PASSED: Package
  `subtitle-edit`, Version `0.1.0`, Architecture `amd64`, Maintainer
  `ZeidexSoft`, Installed-Size 32,844 KiB, Depends `libc6, libgcc-s1,
  libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6,
  libxcursor1, libxrandr2, libxi6, libfontconfig1`, Recommends `ffmpeg,
  alsa-utils | pulseaudio-utils | pipewire-bin`.
- Extracted binary execution cannot run on this arm64 host: `cannot execute:
  required file not found` (no `/lib64/ld-linux-x86-64.so.2`); log
  `/tmp/opencode/wave21-hosted-deb-verify.log`. Recorded in error memory as a
  host-architecture limitation, not a package defect.

## Arabic benchmark inputs and validation

Pinned hosted-workflow inputs:

| Input | Pinning | Size | SHA-256 |
| --- | --- | --- | --- |
| whisper.cpp | tag `v1.9.6`; tag object `00c1630c14fc8fc187aa4c5ae3975d81ac2e6517`; peeled commit `96ec4d9823e9d0211944172da35f9f29134af990` | built from source | n/a |
| FLEURS `ar_eg` TSV (`data/ar_eg/test.tsv`) | revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd` | 324,236 bytes | `af9b9aa3f99c39f90e7f8417f10f2f45a7f783441c6a27abfc2c1bededed4af1` |
| FLEURS `ar_eg` audio (`data/ar_eg/audio/test.tar.gz`) | same revision | 243,532,527 bytes | `787dc348725c0924ff58c8e379d4ef41a7e488dc2ab2990a0eba4a063856edb1` |
| `ggml-base.bin` | Hugging Face `ggerganov/whisper.cpp` | 147,951,465 bytes | `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe` |

- Local input hashes matched the workflow values exactly
  (`/tmp/opencode/fleurs-ar_eg-test.tsv`,
  `/tmp/opencode/fleurs-ar_eg-test.tar.gz`,
  `/tmp/opencode/models/ggml-base.bin`).
- Validator ceilings: 30 clips; strict WER ≤ 0.70; normalized WER ≤ 0.60;
  normalized CER ≤ 0.25; dataset/model identity; non-empty hypotheses;
  finite rates.
- Wave 19 measured local results (historical, FLEURS `ar_eg`, 30 clips):
  - `ggml-base.bin`: strict WER 53.8983%, normalized WER 44.3316%, strict
    CER 17.2120%, normalized CER 13.7168%
  - `ggml-tiny.bin`: 64.4068%, 57.0220%, 23.3312%, 19.6052%
- Hosted workflow `.github/workflows/arabic-benchmark.yml`: executed and
  **PASSED** in runs `51992279769` (`56ff2d6`), `51995257163` (`dd30c0a`),
  `51996018626` (`6c9bd4c`) and `51998569771` (`cd4bfdf`). Report output
  (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372 model='ggml-base.bin'`); log
  `/tmp/opencode/w21-logs/arabic-bench-56ff2d6.log`.

## Accessibility decisions and evidence

- APP-04 `IMPLEMENTED_UNVERIFIED`: `a11y::dialog_return_target(saved, open)`
  and `app.rs::focus_after_dialog(saved)` restore the saved focus target
  after each of the 9 blocking `rfd::FileDialog` sites if still in the active
  focus ring, otherwise `FocusTarget::Editor`. Tests:
  `dialog_return_restores_a_visible_target_and_falls_back_to_the_editor`,
  `closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor`.
  Per-platform native dialog behavior not measured.
- APP-05 `BLOCKED_TECHNICAL`: Iced 0.14 has no live-region/AccessKit
  announcement surface and host has no screen reader/AT-SPI (`pyatspi`
  absent); status text stays plain. No support claimed.
- No window manager under Xvfb; only bounded 15 s launch smoke and
  application-level tests. Phase 2.5 overall: `PARTIAL`
  (`AUDIT/WAVE21_PHASE25_MATRIX.md`). No WCAG conformance claim.

## Unverified residuals and blockers (never claim these)

- Audible hardware playback (no `/dev/snd`, `/dev/snd` denied); only PCM
  loopback/process-child tests.
- Native dialog behavior on Windows/macOS/Linux desktop sessions (APP-04)
  and screen-reader announcements (APP-05).
- Windows/macOS desktop behavior (D-022); scroll latency and Slint
  comparison (D-023).
- GPU inference and live paid-provider calls (D-024); paid inference
  prohibited and no GPU present.
- D-030 (`ttf-parser 0.25.1` RUSTSEC-2026-0192) and D-055 (`lru 0.16.4`
  RUSTSEC-2026-0253 optional `iced_wgpu` branch) remain open upstream
  advisories (`BLOCKED_EXTERNAL_RESOURCE`); online audit/deny against the
  2026-12-24 advisory DB passed with these as allowed warnings.
- Tag-gated release publication, `SHA256SUMS` and provenance on a real tag
  (D-033 owner approval required). Hosted dry run `51996055721` ran aggregate
  validation and exposed the `.deb` content-check SIGPIPE bug fixed in
  `cd4bfdf`; patched dry run `51998580954` completed success 6/6 (validation
  19:49:49Z).
- Hosted amd64 `.deb` binary execution on an amd64 host; local arm64 `.deb`
  metadata/CLI/Xvfb smoke passed. Signing certificates and Windows/macOS
  installers absent (D-019); `.deb` is unsigned.
- Upstream Google Lens credential rotation (D-015 belongs to upstream
  repository owner); Rust tracked history clean.
- SonarCloud fresh successful analysis (D-032 external service; last
  analysis failed/cancelled; not a required gate).
- Desktop/CLI wiring for local translation is complete: CLI `translate` in `1892565`, desktop AI panel Local provider in PR #56 (`0233b36`, merged `40a6c1d`), forced alignment wired into CLI `1892565` and desktop PR #54 `a713925`; model and runtime not bundled.
Hosted runs at `cd4bfdf` completed green (CI 11/11, Arabic benchmark,
Security 5/5, Release 6/6). The docs-only head `322a635` benchmark
`52000536118` succeeded; CI `52000536122` was cancelled after `media-ocr`
failed on an `ETXTBSY` test race and `macos` never ran. Fix commit `5e8f408`
then completed CI `52001463964` success 11/11 (including `media-ocr` and
`macos`) and Arabic benchmark `52001463968` success; `902424f` completed CI
`52007674651` success 11/11 and Arabic benchmark `52007674685` success; PR #48
merged as `d811e41`. The `main@d811e41` CI `macos` arm64 runner stall was
fixed by PR #49 (`macos-15-intel`, ADR-W21-18, merged as `333714e`);
`main@333714e` CI `52014124777` and Arabic benchmark `52014124719` both
completed **success**.

Post-Wave-21 maintenance merged PR #51 (`49b8b1b`, `8ed0487`), PR #47
(`38b3f0d`, `d49abe8`), PR #46 (`305d59c`, `5069d02`) and PR #52 (`2befea7`,
`4af0b6d`) and left zero open PRs. PR #51 retries `ETXTBSY` in playback
tests that spawn scripts; PR #47 bumps `rustls` to 0.23.49; PR #46 bumps
`keyring` to 4.2.0 (API unchanged, no source edit needed); PR #52 fixes the
pause race in `media-pipeline`: `wait_until` no longer returned `Reached` for
a `Paused` clock, so a presenter could present or write one more block after
pause, and the pause test now waits for the supervisor to join its workers
before sampling `presented_count()` and asserts `!engine.is_running()`. PR
#46's merge commit CI `52024022712` ended `cancelled` (10/11 jobs success,
`macos` cancelled) only because `main` moved to `2befea7` while it ran
(workflow `cancel-in-progress`); no job failed. Error-memory row
`465aa528-da57-47ca-b96d-b7e032968495` was updated with the pause-bug root
cause and permanent fix (total 431 rows). The active worktree
`/tmp/opencode/subtitleedit-wave21` was fast-forwarded to `main@2befea7`.
`main@2befea7` CI `52025016273` and Arabic benchmark `52025016323` both
completed **success**. SCC parity (`fix/scc-608-styles`, PR #31 closed
2026-12-18) was verified as already integrated in `main`:
`src/scc_html.rs`, `src/scc_letters.rs`, `src/scc_style.rs` and
`tests/scc_csharp_parity.rs` are byte-identical to `b6fda92`, and `main`'s
`src/scc.rs` additionally carries the roll-up loader; D-046 remains `PARTIAL`
for the documented pop-on writer and fallback refusals. The older
`scc-claim-*` worktrees hold obsolete scratch copies and need no merge.


Post-Wave-21 desktop forced alignment (PR #54): `9f9ba22`
(`feat(desktop): wire local forced alignment into the speech panel`, 6 files,
+715/−78 lines) wired forced alignment into the desktop speech panel with
`align_with_cancel`, `speech::Alignment`/`align_transcript`, background
busy/generation/cancel state, bounded preview, one-undo-step insert/replace
through the shared speech-result cue path, and English/Arabic locale keys.
Local gate passed: fmt, clippy (`-p subtitle-edit-desktop -p forced-alignment
-p ui-components --all-targets --locked -- -D warnings`) and `cargo test
--workspace --locked`; targeted desktop 308 + ui-components 43 +
forced-alignment tests passed. PR #54 head `9f9ba22` CI `52031217531` 11/11
and Arabic benchmark `52031217524` success; SonarCloud external check
failed/cancelled (D-032, not required). Merged as `a713925` at
2026-12-27T00:33:23Z; `main@a713925` CI `52032114105` 11/11 and Arabic
benchmark `52032114011` success. Root synced to `main@a713925`; the worktree
`/tmp/opencode/desktop-forced-alignment` moved to `docs/post-forced-alignment`
for this audit commit. Error-memory row
`5033c79f-644d-49b7-8ca3-6ab6dc621562` added (clippy `type_complexity`,
fixed with the `SpeechResultCues` alias; DB total 435 at record time). D-017
and D-094 remain `PARTIAL` for bundled runtime/model, desktop translation
wiring and the remaining gaps.

Post-Wave-21 desktop local translation (PR #56): `0233b36`
(`feat(desktop): wire local translation into the AI panel`, 7 files,
+804/−135) added `TranslationProviderKind` and `ai_provider`/
`ai_llama_binary`/`ai_llama_model` preferences, `translate_cues_local`
(local-first via `translate_subtitle_local_first`, `CancellableLocal`,
`NoCloud` with no cloud fallback, 4096-byte cue limit), the AI panel
Cloud/Local provider picker with blocking-pool runs and independent
cancellation, `FocusTarget::AiLlamaBinary`/`AiLlamaModel`, and 11
English/Arabic locale keys with 8 new desktop tests. Local gate passed: fmt,
clippy and `cargo test --workspace --locked` — **2883 passed, 0 failed, 0
ignored, 68 result lines** (`/tmp/opencode/wtest-local-translation.log`),
desktop 316, ui-components 43. PR #56 head `0233b36` CI `52037404401` 11/11
and Arabic benchmark `52037404335` success; SonarCloud external check failed
(D-032, not required). Merged as `40a6c1d` at 2026-12-27T01:29:56Z;
`main@40a6c1d` Arabic benchmark `52038262690` success (01:32:59Z)
and CI `52038262748` success 11/11 (01:38:22Z). Root synced to `main@40a6c1d`;
the worktree `/tmp/opencode/local-translation-docs` moved to
`docs/post-local-translation` for this audit commit. Error-memory row
`458d6310-80ca-48e1-abeb-511b27a31a95` added (clippy
`needless_borrows_for_generic_args` in a desktop test; DB total 437). D-017
and D-094 remain `PARTIAL` for bundled runtime/model and remaining gaps.

## Next commands (when runners/approvals allow)

```bash
cd /tmp/opencode/subtitleedit-wave21
gh run list --branch engineering/wave21-integration --limit 10
# Re-dispatch the dry-run release matrix (never a tag/publication) when both
# macOS runners are available, to complete sbom and release validation:
gh workflow run release.yml --ref engineering/wave21-integration -f dry_run=true
# Re-dispatch Security if CodeQL was cancelled by runner availability:
gh workflow run security.yml --ref engineering/wave21-integration
# Re-run online supply-chain freshness (change detection) when desired:
cargo audit --file Cargo.lock
cargo deny check
```

Do not create a tag, release, publication, paid inference call, secret
exposure or test disabling without explicit owner approval. Record any new
run IDs/results in this file, error memory and the session handoff.

## Wave 22 — Branding, installers, product README, screenshot CI (2026-12-27)

- **Merged sequence (merge commits):** PR #54 `a713925` (head `9f9ba22`),
  PR #55 `5491ff9` (head `cd038b0`), PR #56 `40a6c1d` (head `0233b36`),
  PR #57 `f1bbbf6` (head `a83361a`), PR #58 `1ec32eb` (head `c8fdd07`),
  PR #59 `296cb6b` (head `f87c615`), PR #60 `16fa6e2` (head `2d18d6c`);
  `main` / `origin/main` = `16fa6e2a72082b57dece67e8a0e4e33b95b0ad1a`
  (2026-12-27T04:13:46Z), 339 commits, root
  `/root/Downloads/subtitleedit-rust` synced; 0 open PRs; no tags/releases.
- **PR head runs (all success):** #54 CI `52031217531` / Arabic `52031217524`
  (SonarCloud external cancelled); #55 CI `52033286052` / Arabic `52033286099`
  (13/13 incl. SonarCloud); #56 CI `52037404401` / Arabic `52037404335`
  (SonarCloud external cancelled); #57 CI `52039484386` / Arabic `52039484270`;
  #58 CI `52051615016` / Arabic `52051614965` (13/13 after `c8fdd07`);
  #59 CI `52052848918` / Arabic `52052848929`; #60 CI `52054475027` /
  Arabic `52054475044` (all 13/13 incl. SonarCloud).
- **Intermediate `main` push runs:** `a713925` CI `52032114105` / Arabic
  `52032114011` success; `5491ff9`; `40a6c1d` CI `52038262748` / Arabic
  `52038262690` success; `f1bbbf6` CI `52045124519` / Arabic `52045124615`
  success; `1ec32eb` CI `52052415682` / Arabic `52052415743` success;
  `296cb6b` CI `52053427459` / Arabic `52053427515` success; `16fa6e2`
  CI `52055319178` / Arabic `52055319208` success.
- **Final hosted matrix on `main@16fa6e2`:** CI `52055319178` 11/11; Arabic
  benchmark `52055319208` 1/1 (`clips=30 normalized_wer=0.4433
  strict_wer=0.5390 model='ggml-base.bin'`, validator PASS); Security
  `52055404824` 5/5 (audit/deny/gitleaks/sbom/codeql); Fuzz `52055412459`
  `fuzz-smoke` success; Release dry run `52055396723` 6/6 (4 builds, sbom,
  release) with `Attest build provenance` and `Publish GitHub release`
  SKIPPED by design. Desktop job artifact `desktop-shell-screenshots`
  ID 17953674029 (206,152 B; two real 1280×820 PNGs) identical across PR #60
  and main runs.
- **Release validation evidence:** artifact `release-validation` ID
  17954961942 (98,860,803 B, sha256 `9980a20e…`) downloaded to
  `/tmp/opencode/relval-52055396723/`; `sha256sum -c SHA256SUMS` 38 OK,
  0 failed; 29 SBOMs + 9 deliverables; byte-identical (`cmp`) to individually
  downloaded artifacts. Hosted setup 8,186,272 B sha256 `6f7255a8…` verified
  install → shortcuts/registry → `--version`/`--help` → uninstall (`NotSigned`);
  DMGs arm64 11,249,620 B / x64 12,380,601 B (`hdiutil verify VALID`, mounted
  binaries 0.1.0); `.deb` 10,421,294 B sha256 `3455d8d4…`; `.rpm` 10,430,432 B
  sha256 `3623cbee…`. Local arm64 stub-package smoke is separate and not a
  substitute (`/tmp/opencode/relsim` validate.sh exit 0).
- **Local gate:** `cargo test --workspace --locked` **2888 passed, 0 failed,
  0 ignored, 68 result lines** (`/tmp/opencode/test-packaging.log`), desktop
  321, ui-components 43; fmt clean; YAML valid; 25 README relative links
  valid; `git diff --check` clean; gitleaks git 276 commits / 12.95 MB and
  archive tree 12.07 MB no leaks; error DB 439 rows, four Wave 22 rows
  (`5033c79f…` clippy type_complexity, `458d6310…` clippy needless borrows,
  `5862df07…` SonarCloud path traversal, `fc2abbac…` Xvfb readiness race).
- **Docs:** `AUDIT/WAVE22_FINAL_REPORT.md`, `AUDIT/WAVE22_BLOCKER_REGISTRY.md`,
  updated `CURRENT_STATE.md`, `CURRENT_STATE_REPORT.md`, this file,
  `AGENT_EXECUTION_LOG.md`, `AGENT_TASK_REGISTRY.md`, `ENGINEERING_DECISIONS.md`
  (ADR-W22-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md` (D-019/D-022
  PARTIAL, D-033/D-032/D-015/D-094 notes, new D-105), `SESSION_CONTINUITY.md`,
  `CHANGELOG.md`; handoff updated atomically with backups (not committed).
- **Status:** D-033 tag/publication `BLOCKED_EXTERNAL_AUTHORIZATION`; D-019
  signing blocked on owner certificates; D-017/D-094 remain PARTIAL; real
  Windows/macOS GUI, `.rpm` install on RPM distro, AppImage, hardware audio,
  screen reader, GPU/paid inference remain unverified/blocked.

### Wave 22 next commands

```bash
cd /root/Downloads/subtitleedit-rust
git fetch origin && git status --short --branch
gh run list --branch main --limit 10
# Only after explicit owner authorization for a release:
# git tag v0.1.0 && git push origin v0.1.0
# (then verify Attest build provenance + Publish GitHub release and compare
#  published SHA-256 values with AUDIT/WAVE22_FINAL_REPORT.md §3.4)
# Optional tagless re-validation (never publishes):
gh workflow run release.yml --ref main -f dry_run=true
```

Root checkout must stay on `main` @ `16fa6e2` (or a later docs-only closeout
merge) with untracked `.opencode/state/`, `@agent-templates` and `SubtitleEdit`
preserved.

## Wave 23 — Desktop visual design system, UX and skills (2026-12-27)

- **Code HEAD:** `main` / `origin/main` = `bf910d3` (PR #62 merge,
  2026-12-27T08:14:50Z; branch `feat/visual-design-ux-overhaul`, head `7ebca61`,
  58 files, +10568/−644); pre-Wave-23 base `ffb4540`; closeout branch
  `docs/wave23-closeout`. Zero open PRs; no tags or releases.
- **Design system:** `apps/desktop/src/theme.rs` (713 lines) defines `DARK`/
  `LIGHT` `Tokens` (dark canvas `#071522`, surface `#0B1F33`, surface-alt
  `#102A43`, accent `#14B8A6`, amber `#F59E0B`, primary text `#F1F5F9`; tuned
  `text_subtle` and `danger_text`), spatial/geometry constants (`SPACE_*`, `RADIUS_*`,
  `COL_*_W`, `SIDE_PANEL_W=380`; `app::ROW_HEIGHT=28`), style helpers and WCAG 2.1
  AA contrast unit tests. Shell, grid header (`# / Start / End / Dur / Text`,
  BiDi-safe timecodes), editor, status bar and all seven side panels restyled
  with shared button hierarchy, callouts, subpanels and themed inputs; AI
  panel has two action rows. Locale catalogues 675 IDs each (new
  `grid.col_number`, `grid.col_duration`, `grid.col_text` en+ar).
- **Skills:** five project-scoped skills in `.agents/skills/` (23 files, 411K)
  with `skills-lock.json` (5 entries, version 2); sources `hueyexe/
  frontend-agent-skills` @ `2841c079…` (MIT, 4 skills) and
  `emilkowalski/skills` @ `3ee2f065…` (MIT, `emil-design-eng`); duplicates
  skipped and documented in `docs/design/SKILLS_INVENTORY.md`.
- **Screenshots and demo:** 11 real 1280×820 8-bit sRGB release-build captures
  in `docs/screenshots/` (bytes/SHA-256 in `docs/screenshots/README.md`;
  fixture 868 B `ce1da6c9…`; historical `desktop-shell-1000-rows.png`
  preserved); `docs/media/` GIF 249,337 B `ec8572a3…` (14 frames, 14.2 s),
  MP4 279,223 B `6534de08…` (170 frames, 14.166667 s, 12 fps), WebM 245,609 B
  `247ee302…`, poster 140,662 B `3195f0c2…`; timeline/evidence in
  `docs/media/README.md`; capture scripts under `scripts/` (no `--sync` in
  `xdotool mousemove`; fixed `/tmp/se-shots` scratch cleaned on exit).
- **Docs:** `docs/design/DESIGN_SYSTEM.md`, `docs/design/SKILLS_INVENTORY.md`,
  README `## Demo` + links, `docs/USER_GUIDE.md`, `CHANGELOG.md`, wordmark
  re-render (centered 680×240 viewBox, 1020×360, `rsvg-convert` preferred) and
  `assets/branding/BRAND.md`; 42 relative links checked, 0 broken.
- **Hosted on PR #62 head `7ebca61`:** CI `52079135314` 11/11; Arabic
  `52079135265` PASS (30 clips, normalized WER 0.4433); desktop artifact
  `desktop-shell-screenshots` ID 17963284528 (233,991 B); SonarCloud external
  check cancelled/failed (D-032, not required).
- **Hosted on `main@bf910d3`:** CI `52079992364` 11/11;
  Arabic `52079992401` PASS; Security `52080091451`
  5/5 PASS; Fuzz `52080098531` PASS;
  tagless Release dry run `52080105051` 6/6 PASS (attest/publish SKIPPED).
  Release evidence: `release-validation` artifact ID 17964288368 (99,023,459 B;
  39 files: 9 deliverables + 29 SBOMs + `SHA256SUMS`); local
  `sha256sum -c SHA256SUMS` 38/38 OK; details in
  `AUDIT/WAVE23_FINAL_REPORT.md` §2.3.
- **Local gate:** `cargo test --workspace --locked --no-fail-fast` **2891
  passed, 0 failed, 0 ignored, 68 result lines** (`/tmp/opencode/wave23-tests.log`;
  desktop 324, ui-components 43); clippy `-D warnings` exit 0; fmt check exit
  0; `git diff --check` exit 0; `Cargo.lock` unchanged vs `ffb4540`; error DB
  444 rows with five Wave 23 entries.
- **Docs/records:** `AUDIT/WAVE23_FINAL_REPORT.md`,
  `AUDIT/WAVE23_BLOCKER_REGISTRY.md`, updated `CURRENT_STATE.md`,
  `CURRENT_STATE_REPORT.md`, this file, `AGENT_EXECUTION_LOG.md`,
  `AGENT_TASK_REGISTRY.md` (W23-01..W23-11), `ENGINEERING_DECISIONS.md`
  (ADR-W23-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md`,
  `SESSION_CONTINUITY.md`, `CHANGELOG.md`; handoff updated atomically with
  backup (untracked).
- **Status:** D-033 tag/publication `BLOCKED_EXTERNAL_AUTHORIZATION`; D-019
  signing blocked on owner certificates; D-017/D-094 remain PARTIAL; D-032
  PARTIAL; D-105 OPEN; APP-05 and time-based motion
  `BLOCKED_TECHNICAL` (documented scope); hardware audio, GPU/paid inference,
  interactive Windows/macOS GUI and `.rpm` install on an RPM distro remain
  unverified/blocked.

### Wave 23 next commands

```bash
cd /root/Downloads/subtitleedit-rust
git fetch origin && git status --short --branch
gh run list --branch main --limit 10
# Only after explicit owner authorization for a release:
# git tag v0.1.0 && git push origin v0.1.0
# (then verify Attest build provenance + Publish GitHub release and compare
#  published SHA-256 values with AUDIT/WAVE23_FINAL_REPORT.md)
# Optional tagless re-validation (never publishes):
gh workflow run release.yml --ref main -f dry_run=true
```

Root checkout must stay on `main` @ `bf910d3` (or a later docs-only closeout
merge) with untracked `.opencode/state/`, `@agent-templates` and `SubtitleEdit`
preserved.

## Wave 23 independent review follow-up (2026-12-27, `main@9b4dc92`)

- **State entering follow-up:** root checkout `main` = `origin/main` =
  `9b4dc9297ac859fbc123a6b638657374c9fb891c` (PR #63 closeout merge); clean
  tracked tree (untracked `.opencode/state/`, `@agent-templates`,
  `SubtitleEdit` preserved); 0 open PRs, 0 tags, 0 releases. CI
  `52083753592` 11/11 and Arabic `52083753584` PASS on this HEAD.
- **Independent reviewer:** child session `ses_d49150d6cffezhXr15VSSvp8i7`
  (`opencode/nemotron-3.5-super-vl-free`, free) returned
  `APPROVE_WITH_FIXES` with one Nit (README ASR citation, D-106) and no
  Critical/Major/Minor findings; after the citation fix it returned
  `APPROVE`. Full record: `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`. Reviewer
  could not view PNGs (no image input); limitation documented; coordinator
  OCR spot-check (`tesseract` eng+ara) confirmed UI text/RTL ordering in four
  captures.
- **Change:** docs-only branch `docs/wave23-independent-review` — `README.md`
  now cites `AUDIT/ASR_BENCHMARKS.md` and
  `AUDIT/ASR_ENGINE_EVALUATION.md`; `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`;
  D-106 in `DEFECT_REGISTER.md`; ADR-W23-08 in `ENGINEERING_DECISIONS.md`;
  W23-12/W23-13 in `AGENT_TASK_REGISTRY.md`; `SESSION_CONTINUITY.md`,
  `AGENT_EXECUTION_LOG.md`, `CURRENT_STATE.md` and handoff synchronized. A
  hosted `media-ocr` failure on head `8dfe13e` (CI `52097563862`) exposed the
  pre-existing timing race in `the_playback_transport_feeds_decoded_audio_to_its_sink`;
  fixed test-only in `apps/desktop/src/media.rs` (D-107, ADR-W23-09). No
  production code, Cargo manifests/lock, assets, skills or workflows changed.
- **Checks:** 33 README relative targets exist, 0 missing;
  `git diff --check` clean; hosted CI/Arabic for the branch are recorded in
  `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`, and merged-HEAD push runs plus fresh
  Security/Fuzz/tagless Release dry-run dispatches in the handoff. Historical
  `WAVE23_*` snapshots remain unchanged.
- **Blockers:** unchanged from `AUDIT/WAVE23_BLOCKER_REGISTRY.md`; this
  follow-up changes no blocker status.

## Wave 24 — Desktop typography and panel polish (2026-12-27, base `main@798a5ec`)

- **Checkout/branch:** `/root/Downloads/subtitleedit-rust` on
  `feat/design-polish-wave24` from `main@798a5ec`; untracked
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit` untouched.
- **Changes:** `apps/desktop/src/{theme.rs,main.rs,app.rs}` (bundled IBM Plex
  fonts, tokens/helpers, panel restructure and RTL rows),
  `assets/fonts/` (8 TTFs + `OFL.txt`), `scripts/capture_desktop_screenshots.sh`
  (`AI_X=947`), 11 recaptured `docs/screenshots/*.png` + README hashes,
  `docs/design/DESIGN_SYSTEM.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md`,
  `AUDIT/WAVE24_DESIGN_POLISH.md`, `AUDIT/ENGINEERING_DECISIONS.md`
  (ADR-W24-01..03), continuity docs.
- **Local verification:** fmt check PASSED; clippy desktop `--all-targets
  -- -D warnings` exit 0; desktop 328 passed/0 failed/0 ignored; workspace
  2895 passed/0 failed/0 ignored over 68 suites; reverse:
  locale 675/675 parity, 39 links valid, `git diff --check` clean; release
  build succeeded and screenshots captured from it.
- **Hosted/PR:** pending push; no tag, release, signing or workflow change.
- **Blockers:** unchanged from Wave 23 blocker registry.

## Wave 24 post-merge hosted verification (2026-12-27, `main@e661374`)

- **Base:** `main` = `origin/main` =
  `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953` (merge of PR #65); no open
  PRs; only protected untracked `.opencode/state/`, `@agent-templates`,
  `SubtitleEdit`.
- **Hosted on `main@e661374`:** CI `52127747553` 11/11 (attempt 2;
  attempt 1 `macos` cancelled before runner acquisition, rerun passed),
  Arabic benchmark `52127747500` PASS, Security `52132544633` 5/5 PASS,
  Fuzz `52132553207` PASS, tagless Release dry run `52132561500` 6/6 PASS
  (attempt 2; attempt 1 `aarch64-apple-darwin` cancelled after 15 min
  queued, rerun passed; attest/publish `SKIPPED` by design).
- **Changes:** verification-only record
  `AUDIT/WAVE24_MAIN_CI_VERIFICATION.md` and continuity updates; no code,
  asset, workflow, Cargo or skill change.
- **Blockers:** unchanged.
