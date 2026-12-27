# Wave 21 + Post-Wave-21 — Session Continuity

- Saved: 2026-12-27 (UTC)
- Repository: `zeiad6/subtitleedit-rust`
- Active worktree: `/tmp/opencode/local-translation-docs`
- Branch: `docs/post-local-translation` @ `40a6c1d` (PR #56 merged as
  `40a6c1d` on 2026-12-27T01:29:56Z; PR #54 merged as `a713925`, PR #55 docs
  merged as `5491ff9`)
- Root checkout: `/root/Downloads/subtitleedit-rust` — on `main` @ `40a6c1d`
  (synced via `git fetch origin`, `git checkout main`, `git merge --ff-only
  origin/main`); untracked `.opencode/state/`, `@agent-templates`,
  `SubtitleEdit` preserved; do not commit root untracked files
- Handoff: `/root/Downloads/subtitleedit-rust/.opencode/state/handoff.md`
  and `/tmp/opencode/subtitleedit-wave21/.opencode/state/handoff.md`
  (updated atomically with pre-update backups; identical copies)

## State at Wave 21 start (from Wave 20 closeout)

- `main` and `origin/main` at
  `d412c9a1b3123a8b862d513dd4f1bd9131cc2398` (PR #44 chardetng 1.0.0).
- Wave 20 historical snapshot: `9ad5efa` (kept unchanged as historical audit
  snapshot; merged to main by squash `5468733`).
- Post-Wave-20 `main` commits: `5468733` (PR #43 merge), `728b747`,
  `92640aa`, `fda93be`, `cafe907`, `f3ad590`, `d412c9a` (dependency updates).
- Open PRs: 0. Hosted CI `51496071423` on `d412c9a`: 11/11 success; Security
  `51496177818`: 5/5 success.
- Wave 20 local gate at `50a15d0`: 2817 tests (67 result lines); desktop 298.

## Wave 21 work completed in this session

1. Forced-alignment rewrite in `crates/forced-alignment/src/lib.rs`:
   language-aware `align`, `align_with`, `align_segments`,
   `paragraphs_from_segments`; Arabic normalization (diacritics, alef
   variants, punctuation); confidence refusal; interpolation between measured
   anchors; 15 crate tests (8 new). Added real whisper.cpp Arabic integration
   test `tests/real_whisper_arabic.rs` + fixture `tests/fixtures/arabic.wav`
   (99,884 bytes, SHA-256
   `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`);
   dev-deps `tempfile` and `test-support` (Cargo.lock +2 lines).
2. Local translation adapter in `crates/local-providers/src/translation.rs`
   (1,037 lines after fixes, 13 tests): `LlamaCompletion` process adapter
   with strict caps (4 KiB input / 64 KiB stdout / 8 KiB stderr), 120 s
   timeout, process-group cancellation, deterministic flags, strict
   UTF-8/non-empty output, `NotAvailable`/`Operation` errors; exported from
   `crates/local-providers/src/lib.rs`. Added example
   `crates/local-providers/examples/translate_local.rs`.
   `crates/translation-engine/src/lib.rs`: `translate_subtitle_local_first`
   (local-first, blank cues preserved, no cloud fallback on operation errors,
   `Error::Local`, 7 new tests). Both were library-level only at this step;
   CLI callers were added later in `1892565` (item 8).
3. Real local probe PASSED with `/usr/bin/llama-completion` 8681 (SHA-256
   `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`) and
   Qwen2.5-1.5B-Instruct Q4_K_M GGUF (1,117,320,736 bytes, SHA-256
   `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`):
   `translate_local 'Hello, my friend.' ar` → `مرحبا، صديقي.`, elapsed 8 s
   including 3.07 s cargo build step
   (`/tmp/opencode/wave21-llama-probe.{stdout,stderr}`,
   `/tmp/opencode/wave21-llama-probe-time.log`). CPU-only; no paid inference.
4. Unsigned Linux `.deb` packaging: `scripts/build_linux_deb.sh`,
   `scripts/verify_linux_deb.sh`, `packaging/linux/subtitle-edit.desktop`,
   integrated into `.github/workflows/release.yml` (build, upload artifact
   `subtitle-edit-linux-deb`, validation: single `.deb`, `dpkg-deb` info,
   desktop+CLI binaries, version match). Local arm64 artifact
   `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb` 57,425,608 bytes
   SHA-256 `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`;
   `dpkg-deb` metadata/contents, `desktop-file-validate`, extracted CLI
   `0.1.0`, 15 s Xvfb launch smoke PASSED. Hosted Release dry runs built and
   uploaded `subtitle-edit_0.1.0_amd64.deb` (9,352,350 bytes, SHA-256
   `c027b56d179621bffbf76729b19f93e7e3b57242938beb7f8a400ed45e57bd16`);
   metadata/content checks PASSED on this arm64 host, execution fails with
   `cannot execute: required file not found` (no x86_64 loader). No signing
   certs; no Windows/macOS installers.
5. APP-04 dialog focus restoration: `apps/desktop/src/a11y.rs`
   (`dialog_return_target`) and `apps/desktop/src/app.rs`
   (`focus_after_dialog`), applied at all 9 blocking `rfd` dialog sites; 2 new
   tests. APP-05 remains blocked (no live-region/AccessKit in Iced 0.14, no
   screen reader/AT-SPI on host). Phase 2.5 matrix created at
   `AUDIT/WAVE21_PHASE25_MATRIX.md` (overall `PARTIAL`).
6. Real playback loopback in `apps/desktop/src/media.rs`
   (`the_playback_transport_streams_decoded_pcm_to_a_real_player_child`:
   ffmpeg decode → `ProcessAudioSink` → shell player child script) plus
   audio-engine playback tests
   (`the_default_sink_selects_the_first_installed_player_or_none`,
   `a_started_process_sink_pauses_and_resumes_its_child`). Desktop 301 tests.
   No `/dev/snd` on host, so hardware audibility unverified.
7. Hosted Arabic benchmark workflow `.github/workflows/arabic-benchmark.yml`
   + validator `scripts/verify_arabic_benchmark.py`: builds pinned whisper.cpp
   v1.9.6 (peeled commit `96ec4d9823e9d0211944172da35f9f29134af990`), verifies
   FLEURS `ar_eg` TSV/audio hashes and `ggml-base.bin` hash, runs real
   whisper tests strictly, evaluates 30 clips, validates report
   (`30 clips`, ceilings strict WER ≤ 0.70 / normalized WER ≤ 0.60 /
   normalized CER ≤ 0.25), uploads report/logs. Validator passed locally on
   Wave 19 base/tiny reports and rejected a 29-clip report (exit 1). Hosted
   workflow **executed and PASSED** in runs `51992279769` (`56ff2d6`),
   `51995257163` (`dd30c0a`), `51996018626` (`6c9bd4c`) and `51998569771`
   (`cd4bfdf`).
8. CLI wiring in `1892565` (`feat(cli): wire local forced alignment and
   local-first translation`; 5 files: `Cargo.lock`, `apps/cli/Cargo.toml`,
   `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`;
   +1127/−6): `align <AUDIO> <TRANSCRIPT> --language <LANG>` (local
   whisper.cpp forced alignment, keeps transcript wording, takes only
   timings, default `<audio stem>.aligned.srt`, paired
   `--whisper-cli`/`--whisper-model` with env/`PATH` fallback, blank
   transcript refused, exit 0/2) and `translate <FILE> --to <LANG>`
   (local-first through a `NoCloud` wrapper that refuses cloud fallback,
   in-place default, `--format` requires `--output`, explicit error when
   local runtime/model missing, exit 0/2). Local gate PASSED: fmt, workspace
   clippy `-D warnings`, check, rustdoc `-D warnings`,
   `cargo test --workspace --locked` **2867 passed, 0 failed, 0 ignored, 68
   result lines** (`/tmp/opencode/wave21-cli-workspace-test.log`; CLI library
   35 + `apps/cli/tests/cli.rs` 20, +16 net new). Real-tool smoke PASSED
   (`/tmp/opencode/wave21-cli-smoke/`): `align` with whisper.cpp v1.9.6 +
   `ggml-base.bin` wrote `aligned.srt` 85 bytes SHA-256
   `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b` (cue
   `00:00:00,040 --> 00:00:02,000`, `كَيْفَ حَالُكَ يَا صَدِيقِي`); `translate`
   with `/usr/bin/llama-completion` + Qwen2.5-1.5B-Instruct Q4_K_M wrote
   `translated.srt` 58 bytes SHA-256
   `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb` (cue
   `00:00:00,500 --> 00:00:02,000`, `مرحبا، صديقي.`). ADR-W21-17.
9. Audit documents updated: `AUDIT/WAVE21_FINAL_REPORT.md`,
   `AUDIT/WAVE21_BLOCKER_REGISTRY.md`, `AUDIT/WAVE21_PHASE25_MATRIX.md`,
   `AUDIT/INTEGRATION_STATE.md`, `AUDIT/ENGINEERING_DECISIONS.md`,
   `AUDIT/SESSION_CONTINUITY.md`; `AUDIT/AGENT_EXECUTION_LOG.md` and
   `AUDIT/AGENT_TASK_REGISTRY.md` appended; README.md, CHANGELOG.md and
   docs/USER_GUIDE.md updated. Wave 20 audit files remain unchanged.

## Wave 21 commits (all pushed on `engineering/wave21-integration`)

- `358fd2b` feat(wave21): content — alignment, local translation, `.deb`,
  a11y, Arabic benchmark, docs
- `4a6b46b`, `70f81be`, `56ff2d6`: docs-only state records (integration state,
  offline supply-chain evidence, error memory)
- `dd30c0a` fix(wave21): repair hosted CI failures, SonarCloud findings and
  user guide (6 files: `arabic-benchmark.yml`, `ci.yml`,
  `forced-alignment/src/lib.rs`, `translation.rs`, `docs/USER_GUIDE.md`,
  `verify_arabic_benchmark.py`)
- `6c9bd4c` fix(local-providers): drop Windows-unused `File` import in
  translation test
- `cd4bfdf` fix(release): avoid SIGPIPE when checking `.deb` contents in
  validation
- `322a635` docs(wave21): finalize audit records, hosted results and error
  memory state (9 files: 7 `AUDIT/*.md`, `CHANGELOG.md`, `README.md`)
- `5e8f408` test(local-providers): serialize fake-script tests to prevent
  ETXTBSY (`#[cfg(unix)]` mutex around 10 script tests; ADR-W21-16/final
  report updated)
- `1892565` feat(cli): wire local forced alignment and local-first
  translation (`align`/`translate` subcommands; 5 files, +1127/−6; ADR-W21-17)
- final docs-only commit: refreshed Wave 21 audit docs and handoff (HEAD of
  branch after push; exact hash in git log and session handoff)

## Hosted runs observed (GitHub API, 2026-12-26)

| Head | Workflow | Run | Conclusion | Key facts |
| --- | --- | --- | --- | --- |
| `56ff2d6` | CI | `51992279664` | failure | 6 failed jobs: clippy/check/test Windows, test Ubuntu, `macos`, `media-ocr` |
| `56ff2d6` | Arabic ASR benchmark | `51992279769` | success | `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 model='ggml-base.bin'` |
| `56ff2d6` | Security | `51992502957` | success | 5/5 jobs |
| `56ff2d6` | Release | `51992493492` | failure | only `build (aarch64-apple-darwin)` cancelled; `sbom`/`release` skipped |
| `dd30c0a` | CI | `51995257243` | failure | 10/11 success; only `clippy (windows-latest)` (unused `File` import); `macos` passed |
| `dd30c0a` | Arabic ASR benchmark | `51995257163` | success | passed |
| `dd30c0a` | Security | `51995280103` | cancelled | `audit`/`deny`/`gitleaks`/`sbom` success; `codeql` cancelled |
| `dd30c0a` | Release | `51995270477` | failure | 3 builds success; `build (aarch64-apple-darwin)` cancelled 19:27:52Z; `sbom`/`release` skipped; uploaded amd64 `.deb` |
| `6c9bd4c` | Arabic ASR benchmark | `51996018626` | success | passed |
| `6c9bd4c` | CI | `51996018694` | failure | 10/11 success incl. Windows clippy; only `macos` cancelled 19:34:09Z |
| `6c9bd4c` | Security | `51996064890` | success | 5/5 jobs (`codeql` finished 19:38:20Z) |
| `6c9bd4c` | Release | `51996055721` | failure | all four builds + `sbom` success; `release` validation failed 19:36:13Z on `.deb` content-check SIGPIPE bug (fixed `cd4bfdf`) |
| `cd4bfdf` | CI | `51998569786` | success | 11/11 incl. `macos` 19:42:25Z and Windows clippy/check/test |
| `cd4bfdf` | Arabic ASR benchmark | `51998569771` | success | passed |
| `cd4bfdf` | Security | `51998589677` | success | 5/5 jobs (`codeql` finished 19:53:33Z) |
| `cd4bfdf` | Release | `51998580954` | success | 6/6 jobs: all four builds + `sbom` + `release` validation (19:49:49Z) |
| `322a635` | Arabic ASR benchmark | `52000536118` | success | docs-only head; passed 20:00:59Z |
| `322a635` | CI | `52000536122` | cancelled | 9 jobs success; `media-ocr` failed 19:59:07Z on flaky `ETXTBSY` script-test race (`translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt`); `macos` never ran, cancelled 20:05:14Z |
| `5e8f408` | CI | `52001463964` | success | 11/11 jobs; `media-ocr` success 20:06:48Z, `macos` 20:07:31Z |
| `5e8f408` | Arabic ASR benchmark | `52001463968` | success | passed 20:08:54Z |
| `1892565` | Arabic ASR benchmark | `52005209072` | success | CLI-wiring head; passed 20:41:48Z: `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `1892565` | CI | `52005209069` | failure (runner availability) | 10/11 jobs success by 20:39:07Z (fmt, check/clippy/test Ubuntu+Windows, desktop, benchmark, media-ocr); `macos` cancelled 20:51:33Z after 15m01s with zero steps ("not acquired by Runner of type hosted"; error memory `6e79cf9e-505b-4827-afab-3bcb38722890`, total 425) |
| `902424f` | CI | `52007674651` | success | PR #48 final docs head; 11/11 jobs incl. `macos` 21:00:59Z |
| `902424f` | Arabic ASR benchmark | `52007674685` | success | 21:01:40Z; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'` |
| `d811e41` | Arabic ASR benchmark | `52008242064` | success | PR #48 merge commit on `main`; 21:07:06Z |
| `d811e41` | CI | `52008242083` | failure (runner availability) | 10/11 jobs success; `macos` (arm64) cancelled 21:17:49Z after 15m01s with zero steps, rerun cancelled 21:35:59Z; arm64 capacity annotation; error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`, total 429 |
| `f301717` | CI | `52012493285` | success | PR #49 head, `macos` pinned to `macos-15-intel`; 11/11 jobs, `macos` 21:39:12Z–21:52:03Z (10 steps) |
| `f301717` | Arabic ASR benchmark | `52012493310` | success | 21:41:46Z; same 30-clip metrics; SonarCloud passed |
| `333714e` | CI | `52014124777` | success | PR #49 merge commit on `main`; 11/11 jobs, `macos` 21:55:57Z–22:10:15Z |
| `333714e` | Arabic ASR benchmark | `52014124719` | success | 21:56:23Z; same 30-clip metrics |
| `8ed0487` | CI | `52020592843` | success | PR #51 head (`test(audio-engine): retry ETXTBSY when playback tests spawn script`); checks passed before merge |
| `8ed0487` | Arabic ASR benchmark | `52020592869` | success | PR #51 head; benchmark passed |
| `49b8b1b` | CI | `52021824398` | success | PR #51 merge commit on `main`; 11/11 jobs success 23:07:50Z |
| `49b8b1b` | Arabic ASR benchmark | `52021824412` | success | 23:04:48Z |
| `d49abe8` | CI | `52021953256` | success | PR #47 head (`rustls` 0.23.49); checks passed before merge |
| `d49abe8` | Arabic ASR benchmark | `52021953238` | success | PR #47 head; benchmark passed |
| `38b3f0d` | CI | `52022963080` | success | PR #47 merge commit on `main`; 11/11 jobs success 23:17:31Z |
| `38b3f0d` | Arabic ASR benchmark | `52022963012` | success | 23:13:08Z |
| `5069d02` | CI | `52023067840` | success | PR #46 head (`keyring` 4.2.0) after merging `main`; 11/11 jobs success including `macos`; SonarCloud pass |
| `5069d02` | Arabic ASR benchmark | `52023067822` | success | PR #46 head; benchmark passed |
| `305d59c` | CI | `52024022712` | cancelled | PR #46 merge commit on `main`; 10/11 jobs success, `macos` cancelled 23:29:12Z when `main@2befea7` started (`ci-${{ github.ref }}` `cancel-in-progress: true`); no job failed |
| `305d59c` | Arabic ASR benchmark | `52024022803` | success | 23:22:32Z |
| `4af0b6d` | CI | `52024184510` | success | PR #52 head (`fix(media-pipeline): stop presenting and writing while paused`); 11/11 jobs success, `macos` 6m44s; SonarCloud pass |
| `4af0b6d` | Arabic ASR benchmark | `52024184531` | success | PR #52 head; benchmark passed 3m3s |

SonarCloud external checks `160753306546` (`56ff2d6`) and `160762734105`
(`dd30c0a`) concluded `cancelled` ("last analysis has failed"); not a
required gate; no token. The `56ff2d6` annotations (2 path-traversal + 3 curl
warnings) were fixed in `dd30c0a`.

Fix head `5e8f408` ran CI `52001463964` **success 11/11** (including
`media-ocr` 20:06:48Z and `macos` 20:07:31Z) and Arabic benchmark
`52001463968` **success** 20:08:54Z. CLI-wiring head `1892565` ran Arabic
benchmark `52005209072` **success** 20:41:48Z and CI `52005209069` with
10/11 jobs success by 20:39:07Z; `macos` was cancelled 20:51:33Z after
15m01s with zero steps (runner not acquired; recorded in error memory as
`ci-runner`, total 425 rows). Final docs-only head `902424f` ran CI `52007674651` **success 11/11**
(`macos` 21:00:59Z) and Arabic benchmark `52007674685` **success**
21:01:40Z; PR #48 merged into `main` as `d811e41` at 21:02:45Z. The
`main@d811e41` Arabic benchmark `52008242064` passed 21:07:06Z; CI
`52008242083` had 10/11 jobs success and `macos` cancelled 21:17:49Z
(zero steps, arm64 capacity), and the `--failed` rerun was cancelled
21:35:59Z (error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`, total
429). PR #49 (`f301717`, ADR-W21-18) pinned CI's `macos` job to
`macos-15-intel` keeping the job name and commands; CI `52012493285`
passed 11/11 with `macos` 10 steps 21:39:12Z–21:52:03Z, Arabic benchmark
`52012493310` passed, SonarCloud passed. PR #49 merged as `333714e` at
21:53:16Z; `main@333714e` CI `52014124777` (11/11, `macos` 22:10:15Z) and
Arabic benchmark `52014124719` passed. Root synced to `main@333714e`.

Post-Wave-21 maintenance merged PR #51 (`49b8b1b`, head `8ed0487`: playback
tests retry `ETXTBSY` when spawning scripts), PR #47 (`38b3f0d`, head
`d49abe8`: `rustls` 0.23.49), PR #46 (`305d59c`, head `5069d02`: `keyring`
4.2.0, API unchanged, no source edit) and PR #52 (`2befea7`, head `4af0b6d`:
`wait_until` waits while the clock is paused instead of treating it as
reached, so presenters no longer present or write one more block after pause;
the pause test waits for the supervisor to join its workers and asserts
`!engine.is_running()`). Zero open PRs remain. `main@2befea7` Arabic benchmark
`52025016323` passed; its CI run `52025016273` is recorded in
`AUDIT/INTEGRATION_STATE.md`. PR #46's merge-commit CI `52024022712` was
cancelled only because `main` advanced to `2befea7` mid-run (workflow
`cancel-in-progress`); no job failed. Error-memory row
`465aa528-da57-47ca-b96d-b7e032968495` was updated with the pause-bug root
cause and permanent fix (total 431 rows). The active worktree
`/tmp/opencode/subtitleedit-wave21` was fast-forwarded to `main@2befea7`.
SCC parity (`fix/scc-608-styles`, PR #31 closed 2026-12-18) was verified as
already present in `main`: `scc_html.rs`, `scc_letters.rs`, `scc_style.rs`
and `tests/scc_csharp_parity.rs` are byte-identical to `b6fda92`, and
`main`'s `scc.rs` additionally carries the roll-up loader (D-046 remains
`PARTIAL` for the documented writer/pop-on and fallback divergences). The
older `scc-claim-*` worktrees hold obsolete scratch copies and need no
merge.

## Local verification (final)

- Post-fix full gate command (serialized with flock, env
  `SUBTITLE_RUST_WHISPER_CLI` and `SUBTITLE_RUST_WHISPER_MODEL`) PASSED exit 0
  (`/tmp/opencode/wave21-postfix-gate.log`, `gate_tests_exit=0`;
  `/tmp/opencode/wave21-postfix-tests.log`): fmt, workspace clippy
  `-D warnings`, `cargo check`, rustdoc `-D warnings`, debug build of
  CLI+desktop, `.deb` build + verify, `cargo test --workspace --locked`.
- Tests: **2851 passed, 0 failed, 0 ignored, 68 result lines** (+34 over Wave
  20's 2817: forced-alignment +8, real Arabic integration +1, translation
  adapter +13, translation-engine +7, desktop +3, audio-engine playback +2).
  Desktop 301; forced-alignment 15 + real Arabic 1 (7.73 s); asr-engine real
  whisper 1 (3.05 s); local-providers 15 (13 translation); translation-engine
  19 (11 tests + 8 migration; 7 new).
- After `6c9bd4c`: `cargo fmt --all -- --check` PASSED; `cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` PASSED; `cargo test
  -p local-providers --lib --locked` 15 passed.
- After `5e8f408`: `cargo fmt --all -- --check` PASSED; `cargo clippy -p
  local-providers --all-targets --locked -- -D warnings` PASSED; `cargo test
  -p local-providers --lib --locked -- --test-threads=16` 15 passed five
  consecutive times; full `cargo test --workspace --locked` PASSED exit 0
  with **2851 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-local-providers-lock-tests.log`,
  `/tmp/opencode/wave21-5e8f408-tests.log`).
- Script checks PASSED (`/tmp/opencode/wave21-validator-final.log`):
  `bash -n` both scripts, `py_compile`, YAML parse (`arabic-benchmark.yml` 1
  job, `release.yml` 3 jobs, `ci.yml` 8 jobs), `desktop-file-validate`,
  benchmark validator base/tiny PASS + negative 29-clip exit 1,
  `git diff --check`.
- Gitleaks: git 505 commits / 20.57 MB no leaks; dir 11.31 MB no leaks
  (`/tmp/opencode/wave21-gitleaks-{git,dir}-final.log`); earlier runs git 503
  commits / 20.33 MB, dir 11.19 MB no leaks.
- Online supply-chain checks PASSED: `cargo audit --file Cargo.lock` exit 0
  against advisory DB commit `bc59f0e1…` dated 2026-12-24 (1,691 advisories,
  451 dependencies; allowed warnings `ttf-parser 0.25.1` RUSTSEC-2026-0192,
  `lru 0.16.4` RUSTSEC-2026-0253;
  `/tmp/opencode/wave21-audit-online.log`, 831 bytes, SHA-256
  `aa5935b1f01f41ec2a6bf481ab182deba4331a1e321074374302d66767cdb7e1`);
  `cargo deny check` exit 0 (`advisories ok, bans ok, licenses ok, sources
  ok`; `/tmp/opencode/wave21-deny-online.log`, 112,867 bytes, SHA-256
  `bfe47a141f58866d6e03402e32ef848f13266cf2457106cfb5c7349ebb1ea8df`).
  Offline cached runs also passed against the 2026-12-23 DB.
- Error memory `$HOME/.local/share/opencode/errors.db`: total **425** rows
  (earlier Wave 21 rows plus Windows clippy unused `File`, foreign-arch
  hosted `.deb` verification, release validation SIGPIPE, flaky
  translation script-test `ETXTBSY` and CLI-wiring rows: clippy
  `redundant closure` `51db8196-0297-4a1c-a975-7411313216ee` and `macos`
  runner stall `6e79cf9e-505b-4827-afab-3bcb38722890`).
- CLI-wiring local gate at `1892565`:
  `cargo test --workspace --locked` PASSED **2867 passed, 0 failed,
  0 ignored, 68 result lines** (`/tmp/opencode/wave21-cli-workspace-test.log`);
  fmt, workspace clippy `-D warnings`, check, rustdoc `-D warnings` PASSED;
  real-tool CLI smoke PASSED (`/tmp/opencode/wave21-cli-smoke/`).


## Post-Wave-21 — Desktop forced alignment (2026-12-27)

- PR #54 (`feat/desktop-forced-alignment`, code `9f9ba22`, merged `a713925`)
  wired local forced alignment into the desktop speech panel:
  `forced_alignment::align_with_cancel` + cancellation test;
  `speech::Alignment` + `align_transcript`; app alignment fields/messages/
  handlers, shared `speech_result_cues`, panel align controls/status/preview/
  insert/replace; English+Arabic locale keys; `forced-alignment` dependency
  and `Cargo.lock` line.
- Local gate: fmt OK, clippy OK, `cargo test --workspace --locked` OK;
  targeted desktop 308 + ui-components 43 + forced-alignment tests passed.
  Error-memory row `5033c79f-644d-49b7-8ca3-6ab6dc621562`
  (`clippy::type_complexity`, fixed with `SpeechResultCues` alias) added;
  DB total 435 at record time.
- Hosted: PR #54 head CI `52031217531` 11/11 and Arabic `52031217524`
  success; merged `a713925` 2026-12-27T00:33:23Z; `main@a713925` CI
  `52032114105` 11/11 and Arabic `52032114011` success. SonarCloud external
  check failed/cancelled (D-032, not required). Root synced to
  `main@a713925`; worktree moved to `docs/post-forced-alignment`.
- D-017/D-094 remain PARTIAL; local translation (`LlamaCompletion` /
  `translate_subtitle_local_first`) is wired into the CLI and the desktop AI
  panel (PR #56, `40a6c1d`); runtime/model not bundled.

## Post-Wave-21 — Desktop local translation (2026-12-27)

- PR #56 (`feat/desktop-local-translation`, code `0233b36`, 7 files
  +804/−135, merged `40a6c1d`) wired local translation into the desktop AI
  panel: `TranslationProviderKind::{Cloud,Local}` (Cloud default) and
  `ai_provider`/`ai_llama_binary`/`ai_llama_model` preferences (trimmed,
  old-file default, save/load test); `translate::translate_cues_local` uses
  `translate_subtitle_local_first` with `CancellableLocal` and `NoCloud` (no
  cloud fallback), enforces the 4096-byte cue limit before a task starts and
  maps `LocalCueTooLong`/`LocalUnavailable`/`Local` errors and cancellation;
  the AI panel provider picker shows `llama-completion`/GGUF fields for
  Local (cloud fields hidden, no endpoint/consent/disclosure), runs on the
  blocking pool with independent `ai_local_cancel` (shared `cancel_ai_run()`)
  and applies one undo step; `FocusTarget::AiLlamaBinary`/`AiLlamaModel` and
  11 English/Arabic locale keys; 8 new desktop tests.
- Local gate: fmt OK, workspace clippy `-D warnings` OK, `cargo test
  --workspace --locked` OK — **2883 passed, 0 failed, 0 ignored, 68 result
  lines** (`/tmp/opencode/wtest-local-translation.log`), desktop 316,
  ui-components 43. Error-memory row
  `458d6310-80ca-48e1-abeb-511b27a31a95` (`clippy::needless_borrows_for_generic_args`,
  fixed in a test) added; DB total 437.
- Hosted: PR #56 head `0233b36` CI `52037404401` 11/11 (including `macos`
  7m41s and `desktop` 2m10s) and Arabic `52037404335` success; SonarCloud
  external check failed (D-032, not required). Merged `40a6c1d` at
  2026-12-27T01:29:56Z; `main@40a6c1d` Arabic `52038262690` success and CI
  `52038262748` success 11/11 (01:38:22Z). Root synced
  to `main@40a6c1d`; worktree moved to `docs/post-local-translation`.
- D-017/D-094 remain PARTIAL for bundled runtime/model and remaining gaps;
  CLI wiring stays `1892565`.

## Blockers and unverified items

- Hosted runner availability caused cancellations before `cd4bfdf`: earlier
  Release dry runs lost `build (aarch64-apple-darwin)`, `6c9bd4c` CI `macos`
  was cancelled 19:34:09Z, and `dd30c0a` `codeql` was cancelled. All
  `cd4bfdf` runs (CI 11/11, benchmark, Security 5/5, Release 6/6) completed
  green; report earlier cancellations as external runner limits.
- No audio device (`/dev/snd` denied) → audible playback not verified.
- No screen reader/AT-SPI (`pyatspi` absent) and no AccessKit/live-region in
  Iced 0.14 → APP-05 blocked; APP-04 native per-platform dialog behavior
  unverified; no real WM/keyboard-only GUI session (only 15 s Xvfb smoke).
- No Windows/macOS runner/GUI → D-022 blocked; Linux-only desktop tests.
- No Slint toolchain/no WM → D-023 blocked.
- No GPU / paid inference prohibited → D-024 blocked.
- D-015 upstream credential rotation requires upstream owner.
- D-030 (`ttf-parser`), D-055 (`lru` optional branch) require upstream fixed
  releases; online audit/deny passed with allowed warnings.
- D-032 SonarCloud analysis failed/cancelled externally (not required gate).
- D-033 tag/publication requires explicit owner approval; no tag/release made.
- D-019 signing certs, Windows/macOS installers absent; hosted amd64 `.deb`
  binaries not executable on this arm64 host. Aggregate release validation
  first executed in `51996055721` and failed on the SIGPIPE `.deb`-check bug
  fixed in `cd4bfdf`; patched dry run `51998580954` completed success 6/6.
- Forced alignment is wired into the CLI (`align`, `1892565`) and desktop
  speech panel (PR #54, `a713925`); local translation is wired into the CLI
  (`translate`, `1892565`) and desktop AI panel (PR #56, `40a6c1d`) with no
  cloud fallback; runtime/model not bundled.
- The pause timing test
  `media-pipeline::player::tests::a_pause_freezes_presentation_and_a_resume_continues_it`
  was fixed at its root in PR #52 (`49c410b`, merged `2befea7`): `wait_until`
  no longer treats a paused clock as reached and the test waits for the
  supervisor to join its workers before sampling; error-memory row
  `465aa528-da57-47ca-b96d-b7e032968495` records the cause and fix.

## Next action on resume

1. Wave 21, post-Wave-21 maintenance, desktop forced alignment and desktop
   local translation are merged: `main` / `origin/main` = `40a6c1d` (PR #56;
   earlier PR #54 `a713925`, PR #55 docs `5491ff9`, PR #48 `d811e41`,
   PR #49 `333714e`, PR #50 `1c4d145`, PR #51 `49b8b1b`, PR #47 `38b3f0d`,
   PR #46 `305d59c`, PR #52 `2befea7`, PR #53 `939d7a9`); root
   `/root/Downloads/subtitleedit-rust` synced to `main@40a6c1d`; the worktree
   `/tmp/opencode/local-translation-docs` carries docs branch
   `docs/post-local-translation`.
   `main@40a6c1d` Arabic benchmark `52038262690` and CI `52038262748` (and
   earlier runs at `a713925`/`5491ff9` and before) are recorded in
   `AUDIT/INTEGRATION_STATE.md`; read the handoff and that file for the full
   run matrix.
2. Observe later `main` runs only when new commits land. If the `macos` job
   is ever moved back to an arm64 label and stalls with zero steps (~15m),
   keep `macos-15-intel` (ADR-W21-18) instead of rerunning indefinitely, and
   record any new failure in error memory.
3. Keep D-030/D-055 evidence current when upstream fixed releases appear; do
   not patch dependency resolution without review.
4. Keep D-030/D-055 evidence current when upstream fixed releases appear; do
   not patch dependency resolution without review.
5. Do not tag, publish, force-push, or request/reveal secrets without explicit
   owner approval. Do not commit `.opencode/state/`, `@agent-templates`,
   `SubtitleEdit`, `scripts/__pycache__`, or target artifacts.
6. Keep local and root handoff synchronized atomically with timestamped
   backups; redact secrets; never rewrite historical Wave 20 audits.

## Wave 22 — Branding, installers, README and screenshot CI (2026-12-27)

- `main` / `origin/main` = `16fa6e2a72082b57dece67e8a0e4e33b95b0ad1a` (PR #60
  merge, 2026-12-27T04:13:46Z); root `/root/Downloads/subtitleedit-rust` synced
  on `main` @ `16fa6e2` (339 commits); closeout docs branch
  `docs/wave22-closeout` carries the audit updates. Untracked
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit` preserved.
- Merged PRs: #54 `a713925` (desktop forced alignment), #55 `5491ff9` (docs),
  #56 `40a6c1d` (desktop local translation), #57 `f1bbbf6` (docs),
  #58 `1ec32eb` (branding, head `c8fdd07`), #59 `296cb6b` (installers + desktop
  CLI, head `f87c615`), #60 `16fa6e2` (README + screenshots + CI, head
  `2d18d6c`); 0 open PRs; no tags/releases.
- Hosted on `main@16fa6e2`: CI `52055319178` 11/11, Arabic `52055319208` PASS,
  Security `52055404824` 5/5, Fuzz `52055412459` PASS, Release dry run
  `52055396723` 6/6 (tagless; attest/publish SKIPPED), validation artifact
  `release-validation` ID 17954961942 (98,860,803 B, sha256 `9980a20e…`)
  verified `SHA256SUMS` 38/38 locally; desktop screenshot artifact
  `desktop-shell-screenshots` ID 17953674029 (206,152 B).
- Local gate: `cargo test --workspace --locked` 2888 passed, 0 failed,
  0 ignored, 68 result lines; fmt clean; gitleaks clean (276 commits / 12.95 MB
  and archive tree 12.07 MB); error memory 439 rows (four Wave 22 entries).
- Wave 22 records: `AUDIT/WAVE22_FINAL_REPORT.md`,
  `AUDIT/WAVE22_BLOCKER_REGISTRY.md`, updated `CURRENT_STATE.md`,
  `CURRENT_STATE_REPORT.md`, `INTEGRATION_STATE.md`, `AGENT_EXECUTION_LOG.md`,
  `AGENT_TASK_REGISTRY.md` (W22-01..W22-12), `ENGINEERING_DECISIONS.md`
  (ADR-W22-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md` (D-019/D-022 →
  PARTIAL, D-033/D-032/D-015/D-094 notes, new D-105), `CHANGELOG.md`; handoff
  updated atomically with backups (`root/.opencode/state/handoff.md` and
  `/tmp/opencode/subtitleedit-wave21/.opencode/state/handoff.md`, untracked).
- Next action: owner decides on `v0.1.0` tag/publication (D-033) and signing
  identities (D-019); otherwise continue with real-host GUI/rpm-distro smoke
  tests, local runtime/model distribution decisions (D-017/D-094), and D-030/
  D-055 upstream reviews. Never tag, publish, force-push or reveal secrets
  without explicit owner approval.

## Wave 23 — Desktop visual design system, UX and skills overhaul (2026-12-27)

- `main` / `origin/main` = `bf910d35bf2bdaa4298f8f0ff0d3323e67f18858` (PR #62
  merge, 2026-12-27T08:14:50Z); pre-Wave-23 base `ffb4540` (PR #61). Root
  `/root/Downloads/subtitleedit-rust` synced on `main` @ `bf910d3`; closeout
  docs branch `docs/wave23-closeout` carries the audit updates (this file and
  companions). Untracked `.opencode/state/`, `@agent-templates`, `SubtitleEdit`
  preserved.
- Merged PR: #62 `bf910d3` (branch `feat/visual-design-ux-overhaul`, head
  `7ebca61`, 58 files, +10568/−644); 0 open PRs; no tags/releases
  (`git tag -l` and `gh release list` empty).
- Product code: `apps/desktop/src/theme.rs` (713 lines: `DARK`/`LIGHT` tokens,
  geometry constants, styles, `danger_text`, WCAG 2.1 AA contrast unit tests);
  menu bar, toolbar, grid header (structured `# / Start / End / Dur / Text`),
  editor, checks callout, status bar and all seven side panels (380 px width,
  shared button hierarchy, callouts, subpanels, themed inputs) restyled in
  `app.rs`; new `grid.col_number`/`grid.col_duration`/`grid.col_text` en+ar
  locale keys (675 IDs per catalogue, key parity tests); all panel
  message/localization key sets verified identical to before.
- Skills: five project-scoped skills under `.agents/skills/` (23 files, 411K) +
  `skills-lock.json` (5 entries, version 2): `ui-visual-composition`,
  `ux-usability-foundations`, `ux-writing-content-design`,
  `accessibility-inclusive-design` (`hueyexe/frontend-agent-skills` @
  `2841c079…`, MIT) and `emil-design-eng` (`emilkowalski/skills` @
  `3ee2f065…`, MIT); Markdown-only; `npx skills list -a opencode` lists all
  five; skipped duplicates/rejections documented in
  `docs/design/SKILLS_INVENTORY.md`.
- Docs/media: `docs/design/DESIGN_SYSTEM.md`,
  `docs/design/SKILLS_INVENTORY.md`; 11 real release-build 1280×820 screenshots
  with bytes/SHA-256 (`docs/screenshots/README.md`); silent 14.2 s demo GIF
  (249,337 B), MP4 (279,223 B), WebM (245,609 B), poster (140,662 B) with
  timeline/evidence (`docs/media/README.md`); capture scripts
  `scripts/capture_desktop_screenshots.sh` and
  `scripts/capture_desktop_demo.sh` (no `xdotool mousemove --sync`, fixed
  `/tmp/se-shots` scratch); README `## Demo`, `docs/USER_GUIDE.md` Wave 23
  updates, `CHANGELOG.md` entry, wordmark re-render (1020×360 from centered
  680×240 viewBox, `rsvg-convert` preferred).
- Hosted on PR #62 head `7ebca61`: CI `52079135314` 11/11, Arabic
  `52079135265` PASS (30 clips, normalized WER 0.4433, strict 0.5390);
  desktop artifact `desktop-shell-screenshots` ID 17963284528 (233,991 B, two
  1280×820 PNGs); SonarCloud external check cancelled/failed (D-032, not
  required).
- Hosted on `main@bf910d3`: CI `52079992364` 11/11, Arabic
  `52079992401` PASS, Security `52080091451` 5/5 PASS, Fuzz
  `52080098531` PASS, Release dry run `52080105051`
  6/6 PASS (tagless; attest/publish SKIPPED). Details in
  `AUDIT/WAVE23_FINAL_REPORT.md` §2.2.
- Local gate: `cargo test --workspace --locked --no-fail-fast` 68 suites,
  **2891 passed, 0 failed, 0 ignored** (`/tmp/opencode/wave23-tests.log`;
  desktop 324); workspace clippy `-D warnings` exit 0
  (`/tmp/opencode/clippy-workspace-final.log`); fmt check exit 0;
  `git diff --check` exit 0; 42 relative links valid; error memory 444 rows
  (five Wave 23 rows).
- Wave 23 records: `AUDIT/WAVE23_FINAL_REPORT.md`,
  `AUDIT/WAVE23_BLOCKER_REGISTRY.md`, updated `CURRENT_STATE.md`,
  `CURRENT_STATE_REPORT.md`, `INTEGRATION_STATE.md`, `AGENT_EXECUTION_LOG.md`,
  `AGENT_TASK_REGISTRY.md` (W23-01..W23-11), `ENGINEERING_DECISIONS.md`
  (ADR-W23-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md` (D-032 note),
  `SESSION_CONTINUITY.md`, `CHANGELOG.md`; handoff updated atomically with
  backup (untracked).
- Next action: owner decides on `v0.1.0` tag/publication (D-033) and signing
  identities (D-019); otherwise continue with real-host Windows/macOS GUI
  smoke tests and RPM-distro install (D-022/W23-L4), local runtime/model
  distribution decisions (D-017/D-094), Apple-event handling (D-105) and
  D-030/D-055 upstream reviews. Never tag, publish, force-push or reveal
  secrets without explicit owner approval.

## Wave 23 independent review follow-up (2026-12-27, `main@9b4dc92`)

- **Merged closeout:** PR #63 (`docs/wave23-closeout`) merged `main` at
  `9b4dc9297ac859fbc123a6b638657374c9fb891c`; hosted CI `52083753592`
  11/11 and Arabic benchmark `52083753584` `PASSED` on that HEAD.
- **Independent final review:** read-only child session
  `ses_d49150d6cffezhXr15VSSvp8i7` (`opencode/nemotron-3.5-super-vl-free`,
  verified free) reviewed the Wave 23 code, theme/RTL helpers, 675-ID locale
  parity, 5 skills + lockfile, 7 panels at 380 px, screenshot/media metadata,
  README links/badges and honest limits. No Critical/Major/Minor findings;
  one Nit: README cited `AUDIT/BENCHMARK_RESULTS.md` for the Arabic ASR WER
  figures, which actually live in `AUDIT/ASR_BENCHMARKS.md` /
  `AUDIT/ASR_ENGINE_EVALUATION.md`. Verdict `APPROVE_WITH_FIXES`; after the
  README citation was corrected the same reviewer returned `APPROVE`.
- **Fix + records:** branch `docs/wave23-independent-review`; `README.md`
  citation corrected, `AUDIT/WAVE23_INDEPENDENT_REVIEW.md` added, D-106
  recorded in `DEFECT_REGISTER.md` (FIXED), D-106 details in
  `ENGINEERING_DECISIONS.md` ADR-W23-08, W23-12/W23-13 in
  `AGENT_TASK_REGISTRY.md`, handoff updated after hosted verification.
  Aside from that, the only source change is the test-only D-107 fix in
  `apps/desktop/src/media.rs` (CI `52097563862` on head `8dfe13e` failed
  `media-ocr` in `the_playback_transport_feeds_decoded_audio_to_its_sink`
  because the test asserted `written_count() > 0` after the asynchronous
  `stop()` sink reset; now it verifies nonzero samples before stop and waits
  for `written_count() == 0` after stop). No production code, `Cargo.lock`,
  asset, skill, workflow or historical snapshot changed. 33 README relative targets checked, 0 missing;
  `git diff --check` clean.
- **Reviewer limitation:** the reviewer model has no image input and could
  not open the PNGs; its approval of visual claims rests on capture
  methodology, dimensions/hashes, CI artifact and source inspection. The
  coordinator additionally ran `tesseract` 5 (`eng` + `ara`) on the workspace,
  Arabic-UI, AI-local and preferences captures, confirming real rendered UI
  text and RTL row order; this is supplementary, not human visual review.
- **Hosted verification:** the follow-up docs branch run results are recorded
  in `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`; the final `main` HEAD push run IDs
  are recorded in `.opencode/state/handoff.md`.

## Wave 24 — Desktop typography, panel headers and empty-state polish (2026-12-27)

- Base `main` / `origin/main` =
  `798a5ecb5e4092ed7b1d8b77509e41a771e9a3ef` (PR #64 closeout); Wave 24
  branch `feat/design-polish-wave24` in `/root/Downloads/subtitleedit-rust`.
  Untracked `.opencode/state/`, `@agent-templates`, `SubtitleEdit` preserved
  and not staged.
- Product: bundled IBM Plex typefaces (8 TTF + `OFL.txt` in `assets/fonts/`),
  registered in `apps/desktop/src/main.rs` with `theme::ui_font()` as default;
  `apps/desktop/src/theme.rs` type scale/control padding/focus/form-label
  tokens, `ui_*`/`mono_font` helpers, borderless `empty_state` style and four
  new unit tests; `apps/desktop/src/app.rs` shared `panel_header`,
  `section_title`, `empty_state` and `form_label`, all seven side panels and
  media subviews rebuilt on them, menu/recent/search/status bars tokenized and
  `rtl_row`-based, Media empty state reduced to one `Open media…` CTA.
- Capture/docs: `scripts/capture_desktop_screenshots.sh` `AI_X` fixed
  967→947; 11 release-build 1280×820 PNGs recaptured and byte sizes/SHA-256
  recorded in `docs/screenshots/README.md`; historical
  `desktop-shell-1000-rows.png` unchanged; `docs/design/DESIGN_SYSTEM.md`,
  `docs/USER_GUIDE.md`, `CHANGELOG.md` Wave 24 section,
  `AUDIT/WAVE24_DESIGN_POLISH.md`, `ENGINEERING_DECISIONS.md`
  ADR-W24-01..03.
- Local gates: `cargo fmt --all -- --check` PASSED; `git diff --check` clean;
  `cargo test -p subtitle-edit-desktop --locked` 328 passed, 0 failed, 0
  ignored; `cargo clippy -p subtitle-edit-desktop --locked --all-targets --
  -D warnings` exit 0; `cargo test --workspace --locked` 68 result lines,
  2895 passed, 0 failed, 0 ignored; locale parity 675/675 identical key sets;
  39 relative Markdown links checked, 0 missing; release build finished in
  7m 42s; error memory 449 rows (three Wave 24 entries, SELECT-verified).
- Hosted: pushed branch/PR runs pending; results recorded in
  `AUDIT/WAVE24_DESIGN_POLISH.md` §3 and `.opencode/state/handoff.md`.
- Independent review: pending child session
  `ses_d484c1ea8ffewGeDo7Jpcmkqlt` (`opencode/nemotron-3.5-super-vl-free`,
  free model); findings to be recorded when complete.
- Blockers unchanged: D-033/D-019 owner-gated release/signing;
  D-017/D-094 partial bundled runtimes; D-022/W23-L4 Windows/macOS GUI
  unmeasured; APP-05/W23-L1/L2 no screen-reader live regions or time-based
  motion; D-105 macOS Finder; D-030/D-055 upstream; D-015; D-018; D-023/D-024;
  D-032 SonarCloud not required.
- Next action: resolve any review finding, push branch and open PR, run all
  applicable hosted workflows on final HEAD, record hosted results and final
  handoff, then owner decides on release/signing.

## Wave 24 post-merge hosted verification (2026-12-27, `main@e661374`)

- **State:** `main` = `origin/main` =
  `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953` (merge of PR #65); working
  tree clean except protected untracked `.opencode/state/`,
  `@agent-templates`, `SubtitleEdit`. No open PRs.
- **Hosted on `main@e661374`:** CI `52127747553` attempt 2 `PASSED` 11/11
  (attempt 1: 10/11 success, `macos` cancelled before runner acquisition;
  `gh run rerun --failed` passed `macos` 15:36:46–15:44:27Z); Arabic ASR
  benchmark `52127747500` `PASSED` (`clips=30 strict_wer=0.5390
  normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372`);
  Security `52132544633` `PASSED` 5/5; Fuzz `52132553207` `PASSED` 1/1;
  tagless Release dry run `52132561500` attempt 2 `PASSED` 6/6 (attempt 1:
  `aarch64-apple-darwin` cancelled after 15 min queued; rerun passed
  16:04:09–16:07:36Z, then `sbom` and `release` passed; attest/publish
  `SKIPPED` by design).
- **Evidence:** `AUDIT/WAVE24_MAIN_CI_VERIFICATION.md` (job timings,
  release artifact/checksum verification, infra-cancel notes).
- **Blockers:** unchanged — D-033/D-019 `BLOCKED_EXTERNAL_AUTHORIZATION`;
  D-015/D-018/D-030/D-055 `BLOCKED_EXTERNAL_RESOURCE`; D-022/W23-L4,
  D-023/D-024, D-105 open/unverified; APP-05/W23-L1/L2 `BLOCKED_TECHNICAL`;
  D-032 SonarCloud `PARTIAL` (not required); D-017/D-094
  `PARTIALLY_RESOLVED`.
