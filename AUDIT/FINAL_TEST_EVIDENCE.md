# Final Test Evidence — 2026-12-27

Evidence for the "Final Product Completion & Upstream Competitive Parity"
mission on `zeiad6/subtitleedit-rust`. Every number here was produced by a
command on this host or by a hosted GitHub Actions run; no test, benchmark or
workflow result is inferred. Where a test skipped internally or a check did
not run, this record says so instead of counting it as proof.

Baseline commit: `f3a336e1649f8703af32f15205c230b547bf7ff7`.
Closure code commits: `cd7443f033c4a785c548c5a78d9047eb8f438f69`
(spell-check crate, CLI `lint`/`spellcheck`), `8f50469`
(Windows-only `needless_return` fix), `a01e3eaf72397d26d7af1b217f7bbf38c2cdfc0c`
(XML nesting bound + test). This report and the other records are committed on
`main` after `a01e3ea`; the hosted runs on that final documentation commit are
listed in §6.

## 1. Local full-gate runs

Commands were run from `/root/Downloads/subtitleedit-rust` on Linux aarch64
with Rust 1.100.0. Output logs were kept outside the repository at
`/tmp/opencode/final-gates.log`, `final-gates-2.log`, `final-gates-3.log`
(UTC timestamps 2026-12-27 21:53, 22:16, 22:34).

| Run | Tree | Gates run | Result |
|---|---|---|---|
| 1 | `cd7443f` | `cargo fmt --all -- --check`; `git diff --check`; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`; `cargo test --workspace --locked --offline --no-fail-fast`; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --offline`; `cargo audit`; `cargo deny check` | **All exit 0.** Tests: **2947 passed, 0 failed, 0 ignored** across 70 result lines. Audit: exit 0 with 5 allowed warnings, yanked-crate check timed out (D-111). Deny: `advisories ok, bans ok, licenses ok, sources ok`, exit 0. |
| 2 | `a01e3ea` (+ uncommitted `media.rs` test fix, before it was verified) | `cargo fmt --all -- --check`; `git diff --check`; clippy; workspace tests; rustdoc; `cargo deny check` | fmt, diff, clippy, doc, deny exit 0. **Tests exit 101:** pre-existing desktop timing flake `media::tests::the_playback_transport_streams_decoded_pcm_to_a_real_player_child` failed (`55296 of at most 57600 bytes, ended=false`; desktop 327 passed, 1 failed). The suite stopped at that failure (27 result lines logged before abort). The test then passed 3/3 in isolation; D-109 raised the helper timeout (`wait_for` 5 s → 20 s, test-only) and is verified in run 3. |
| 3 | Final tree: `a01e3ea` + `apps/desktop/src/media.rs` fix + documentation edits | `cargo fmt --all -- --check`; `git diff --check`; `cargo check --workspace --all-targets --locked --offline`; clippy `-D warnings`; `cargo test --workspace --locked --offline --no-fail-fast`; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --offline` | **All exit 0.** `fmt_rc=0`, `diff_rc=0`, `check_rc=0`, `clippy_rc=0`, `test_rc=0`, `doc_rc=0`. Tests: **2948 passed, 0 failed, 0 ignored** across **70 result lines** (40 test binaries/suites with tests + 30 doc-test suites with 0 tests). |

`cargo audit` and `cargo deny check` were run in run 1. Between `cd7443f`
and `a01e3ea` only `apps/cli/src/lint.rs` and `crates/spellcheck/src/xml.rs`
changed; `Cargo.toml`, crate manifests and `Cargo.lock` are unchanged
(`git diff --stat cd7443f..a01e3ea`). The hosted Security workflow (§6) reruns
`cargo audit --file Cargo.lock`, `cargo deny check`, gitleaks, CodeQL and SBOM
on the final commit.

## 2. Workspace test breakdown (run 3)

Sum of `test result:` lines from `cargo test --workspace --locked --offline
--no-fail-fast`: 2948 passed, 0 failed, 0 ignored. Grouped by package:

| Package | Passed | Suites (test binary → count) |
|---|---:|---|
| `ai_orchestrator` | 65 | lib 65 |
| `application` | 8 | lib 8 |
| `asr_engine` | 58 | lib 57 + `tests/real_whisper_integration` 1 (skip branch, see §4) |
| `audio_engine` | 83 | lib 83 |
| `cloud_providers` | 26 | lib 26 |
| `core` | 12 | lib 12 |
| `database` | 7 | lib 7 |
| `diarization` | 10 | lib 10 |
| `forced_alignment` | 17 | lib 16 + `tests/real_whisper_arabic` 1 (skip branch, §4) |
| `gpu_runtime` | 3 | lib 3 |
| `local_providers` | 15 | lib 15 |
| `media_pipeline` | 28 | lib 28 |
| `model_manager` | 45 | lib 45 |
| `model_runtime` | 2 | lib 2 |
| `ocr_engine` | 37 | lib 29 + `tests/fake_tesseract` 5 + `tests/tesseract_integration` 3 |
| `plugin_system` | 3 | lib 3 |
| `security` | 5 | lib 5 |
| `settings` | 10 | lib 10 |
| `spellcheck` (new) | 28 | lib 28 |
| `subtitle_edit_cli` | 80 | lib 50 + `tests/cli` 30 |
| `subtitle_edit_desktop` | 328 | main 328 |
| `subtitle_engine` | 85 | lib 85 |
| `subtitle_formats` | 1830 | lib 1789 + `tests/capability_matrix` 2 + `tests/fixtures_parity` 11 + `tests/scc_csharp_parity` 28 |
| `subtitle_timing` | 4 | lib 4 |
| `test_support` | 4 | lib 4 |
| `testing` | 9 | lib 5 + `tests/registry_round_trip` 4 |
| `translation_engine` | 19 | lib 19 |
| `tts_engine` | 21 | lib 20 + `tests/synthesizer_integration` 1 |
| `ui_components` | 43 | lib 43 |
| `video_engine` | 63 | lib 63 |
| **Total** | **2948** | 40 suites with tests; 30 doc-test suites report 0 tests |

Test-count integrity: baseline 2895 → final 2948 is **+53**: +28
`spellcheck` tests (27 in `cd7443f` plus the XML depth test in `a01e3ea`),
+13 `lint` unit tests, +2 `spell_check` unit tests, +10 CLI integration tests
(5 lint + 5 spellcheck). No test was removed, renamed out of the count, or
ignored; the run reports 0 ignored.

## 3. Acceptance tests for the closure work

| Area | Tests (all passed in run 3) | Evidence location |
|---|---|---|
| Spell-check rules, lists, XML, duplicates, backend | 28 tests in `crates/spellcheck/src/lib.rs` (9 checker, 5 dictionary, 5 double, 5 xml, 2 backend, 2 lib integration-style) | `cargo test -p spellcheck --locked --offline` |
| XML nesting bound (SR-01) | `xml::tests::refuses_documents_nested_deeper_than_the_limit` accepts 64 and refuses 65 with `XmlError::TooDeep` | `crates/spellcheck/src/xml.rs`, commit `a01e3ea` |
| CLI `lint` rules and JSON | `lint::tests::*` 13 tests (incl. `counts_utf16_units_like_csharp`, `json_payload_matches_upstream_shape`, `reports_duration_problems_in_upstream_order`, `tag_count_is_case_insensitive_like_upstream`, `expand_patterns_handles_bare_files_and_globs`) | `apps/cli/src/lint.rs` |
| CLI `lint` end to end | `lint_json_reports_findings_with_upstream_messages_and_exits_one`, `lint_expands_quoted_globs_into_one_report_per_file`, `lint_of_a_clean_file_reports_clean_and_exits_zero`, `lint_reports_a_load_error_for_an_undetected_file`, `lint_without_patterns_or_matches_exits_one` | `apps/cli/tests/cli.rs` |
| CLI `spellcheck` end to end | `spellcheck_reports_misspellings_through_a_fake_ispell_backend`, `spellcheck_accepts_words_from_the_dictionary_folder`, `spellcheck_with_a_missing_binary_exits_two`, `spellcheck_with_an_unusable_dictionary_exits_two`, `spellcheck_without_patterns_exits_two`; 2 unit tests in `spell_check.rs` | `apps/cli/tests/cli.rs`, `apps/cli/src/spell_check.rs` |
| Format registry + anti-drift | `cargo test -p subtitle-formats --test capability_matrix`: 2 passed (418 rows / 418 distinct, counts 394 text / 24 binary / 371 writable / 47 read-only) | `AUDIT/FORMAT_CAPABILITY_MATRIX.json`, `crates/subtitle-formats/tests/capability_matrix.rs` |
| Privacy/offline gate (unchanged, re-verified) | `cloud_providers` 26 tests incl. `the_offline_switch_denies_every_destination_that_leaves_the_machine`, `offline_keeps_local_work_and_refuses_every_remote_shape`, `a_request_only_reaches_an_adapter_the_gate_approved`, `a_loopback_endpoint_is_gate_approved_and_reaches_the_adapter`; `settings` 10, `application` 8 | run 3 log lines 39–43 and crate totals |
| Desktop stability fix (D-109) | `cargo test -p subtitle-edit-desktop --locked --offline`: 328 passed, 0 failed, 0 ignored (21.97 s at the time of the fix; full-workspace run 3 also green) | `apps/desktop/src/media.rs` |

## 4. Real-tool tests and what "passed" means for them

The workspace uses `test_support::external_tool_unavailable()`: when a real
external tool/model is missing, the test prints `skipping the ...` and returns
without failing, unless `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` is set
(strict mode, used by the hosted `media-ocr` job).

| Package/tool | Host state | What run 3 actually did |
|---|---|---|
| `ocr_engine` `tests/tesseract_integration.rs` (3 tests) | `tesseract` 5.5.0 installed | Ran against the real binary (3 passed; 5 more tests use a fake Tesseract) |
| `tts_engine` `tests/synthesizer_integration.rs` (1 test) | `espeak-ng` 1.52.0 installed, `piper` absent | Passed using the available local synthesizer; no `piper` voice |
| `asr_engine` `tests/real_whisper_integration.rs` (1 test) | no `whisper-cli`, no `SUBTITLE_RUST_WHISPER_MODEL` | **Skip branch**: printed the skip reason (captured by cargo) and returned ok; counted as 1 passed but did not run whisper inference |
| `forced_alignment` `tests/real_whisper_arabic.rs` (1 test) | same | **Skip branch**: same as above; did not run Arabic alignment |
| `media_pipeline` / `video_engine` / `audio_engine` real-tool paths | `ffmpeg` 8.0.1 and `ffprobe` installed | Ran against the installed tools; audible output was not verified (headless host, D-018) |

Not executed in this mission (and therefore not claimed): real
`whisper-cli` inference, `piper` synthesis, live cloud/paid-provider calls,
GPU inference, interactive Windows/macOS GUI, audible playback, macOS Finder
open, and a local yanked-crate audit query (D-111). No benchmark or hardware
model-quality claim is made here; Arabic ASR figures remain the hosted
benchmark results in `AUDIT/ASR_BENCHMARKS.md`.

## 5. Static and supply-chain gates

| Gate | Command | Result |
|---|---|---|
| Formatting | `cargo fmt --all -- --check` | exit 0 (run 1, 2, 3) |
| Whitespace | `git diff --check` | exit 0 (run 1, 2, 3) |
| Type check | `cargo check --workspace --all-targets --locked --offline` | exit 0 (run 3) |
| Lints | `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0 on Linux (run 1, 2, 3); Windows-only `needless_return` found by hosted CI `52178100488` and fixed in `8f50469`; Windows clippy job green on `a01e3ea` |
| Rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --offline` | exit 0 (run 1, 2, 3) |
| Advisories | `cargo audit` (cargo-audit 0.23.0) | exit 0; 1,695 advisories loaded; 514 crate dependencies; **5 allowed warnings** — RUSTSEC-2026-0192 `ttf-parser 0.25.1` unmaintained, RUSTSEC-2026-0371 `zbus_names`, RUSTSEC-2026-0370 `zvariant`, RUSTSEC-2026-0372 `zvariant_derive`, RUSTSEC-2026-0253 `lru 0.16.4` unsound |
| Yanked crates | same `cargo audit` run | **NOT VERIFIED locally:** `couldn't check if the package is yanked: registry: request could not be completed in the allotted timeframe` (repeated per dependency). Recorded as D-111; hosted Security workflow is the compensating check (§6) |
| Dependency policy | `cargo deny check` (cargo-deny 0.22.3) | exit 0: `advisories ok, bans ok, licenses ok, sources ok`; 22 duplicate-version warnings (pre-existing) |
| New dependency | `cargo tree -p spellcheck --locked --offline` | `unicode-normalization 0.1.26` → `tinyvec`; `regex 1.13.2` was already locked; licence MIT/Apache-2.0/Unicode-3.0, all on the `deny.toml` allowlist |
| Secrets (local) | `gitleaks detect --no-banner --redact` (gitleaks 8.30.1) | at `a01e3ea`: **545 commits, ~22,001,928 bytes, no leaks found**, exit 0; rerun after the documentation commit recorded in §6 |
| No telemetry | recursive grep `telemetry|sentry|mixpanel|posthog|bugsnag|crash.?report|google.analytics` over `crates/` and `apps/` | no product hits (only comments asserting absence and audio "amplitude") — see `AUDIT/FINAL_SECURITY_REVIEW.md` §3 |

## 6. Hosted GitHub Actions evidence

All runs were verified with `gh run list --limit ... --json
databaseId,workflowName,headSha,status,conclusion,event,createdAt` and
`gh run view <id> --json jobs`. "success" means GitHub reports the workflow
conclusion `success`; job counts were read from the jobs list.

### 6.1 Baseline on `f3a336e`

| Workflow | Run ID | Trigger | Conclusion | Jobs |
|---|---:|---|---|---|
| CI | 52136327393 | push | success | 11/11 |
| Arabic ASR benchmark | 52136327420 | push | success | 1/1 |
| Security | 52136371187 | workflow_dispatch | success | 5/5 |
| Fuzz | 52136378195 | workflow_dispatch | success | 1/1 |
| Release (tagless dry run) | 52136385095 | workflow_dispatch | success | 6/6 |

### 6.2 Closure commits

| Commit | Workflow | Run ID | Conclusion | Notes |
|---|---|---:|---|---|
| `cd7443f` | CI | 52178100488 | cancelled (1 failure) | 8 jobs success; `clippy (windows-latest)` **failure** (`needless_return` in the `#[cfg(windows)]` branch of `apps/cli/src/lint.rs`), `macos` and `media-ocr` cancelled; fixed in `8f50469` |
| `cd7443f` | Arabic ASR benchmark | 52178100480 | success | 1/1 |
| `8f50469` | CI | 52179049550 | cancelled | superseded by the next push while running; 3 jobs success, others cancelled; not used as evidence |
| `8f50469` | Arabic ASR benchmark | 52179049531 | cancelled | superseded; not used as evidence |
| `a01e3ea` | CI | 52179214717 | **success** | **11/11 jobs**: fmt, clippy and test on Ubuntu, Windows and macOS, desktop, media-ocr (strict external-tool mode), benchmark |
| `a01e3ea` | Arabic ASR benchmark | 52179214715 | **success** | 1/1 (30 FLEURS `ar_eg` clips; figures in `AUDIT/ASR_BENCHMARKS.md`) |

### 6.3 Final documentation commit (this report's commit)

The documentation commit that carries this file cannot contain its own run
IDs (a commit cannot name the CI run it triggers). The runs on the final
commit were dispatched from `main` after the push and their actual IDs and
conclusions are recorded in the follow-up documentation commit and in the
mission handover report. The workflow set is the same as on `a01e3ea`:
`ci.yml` and `arabic-benchmark.yml` trigger on push; `security.yml`,
`fuzz.yml` and `release.yml -f dry_run=true` are dispatched on `main` with
`gh workflow run`. No tag or release is created by any of them (the release
workflow is tag-gated for publication and its dry run skips
attest/publish by design).

### 6.4 Hosted Security workflow details

On `f3a336e` (run `52136371187`, 5/5 success): gitleaks full-history scan,
`cargo audit --file Cargo.lock`, `cargo deny check`, CodeQL (Rust,
`build-mode: none`), CycloneDX SBOM job. The same workflow was dispatched on
the final commit; the run ID and conclusion are recorded in the follow-up
commit. That hosted `cargo audit` is the check for yanked crates that timed
out locally (D-111).

## 7. Reproducibility notes

- Local commands are the same as `.github/workflows/ci.yml` except that the
  local runs added `--offline` and `--locked` (crates were already fetched)
  and `--no-fail-fast` on run 3 so a failure would not hide later crates.
- Logs are not committed (they exceed 200 KB each and contain machine paths);
  the commands, counts and file paths above are the durable record.
- Host: Linux aarch64, Rust 1.100.0 (`edition = "2024"`, `unsafe_code =
  "forbid"`), no display server, no GPU, no audio device. Tools present:
  `tesseract` 5.5.0, `ffmpeg` 8.0.1, `ffprobe`, `espeak-ng` 1.52.0,
  `llama-completion`, `enchant-2` 2.8.2, `aspell` 0.60.8.2, `cargo-audit`
  0.23.0, `cargo-deny` 0.22.3, `gitleaks` 8.30.1.
- An independent second-model verification pass was attempted and could not
  be obtained (subagent provider errors and then "Free usage limit reached");
  it is **not** claimed. See `AUDIT/FINAL_COMPLETION_BASELINE.md` §5.
