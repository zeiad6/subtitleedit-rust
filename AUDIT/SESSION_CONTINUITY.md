# Wave 21 — Session Continuity

- Saved: 2026-12-26 (UTC)
- Repository: `zeiad6/subtitleedit-rust`
- Active worktree: `/tmp/opencode/subtitleedit-wave21`
- Active branch: `engineering/wave21-integration` (base `d412c9a`)
- Root checkout: `/root/Downloads/subtitleedit-rust` (branch
  `engineering/wave11-integration`, untouched; do not commit root
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit`)
- Handoff: `/root/Downloads/subtitleedit-rust/.opencode/state/handoff.md`
  (updated atomically with pre-update backup)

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
   (1,031 lines, 13 tests): `LlamaCompletion` process adapter with strict caps
   (4 KiB input / 64 KiB stdout / 8 KiB stderr), 120 s timeout, process-group
   cancellation, deterministic flags, strict UTF-8/non-empty output,
   `NotAvailable`/`Operation` errors; exported from
   `crates/local-providers/src/lib.rs`. Added example
   `crates/local-providers/examples/translate_local.rs`.
   `crates/translation-engine/src/lib.rs`: `translate_subtitle_local_first`
   (local-first, blank cues preserved, no cloud fallback on operation errors,
   `Error::Local`, 7 new tests). Both library-level only; no desktop/CLI call
   sites.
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
   desktop+CLI binaries, version match). Final local artifact
   `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb` 57,425,608 bytes
   SHA-256 `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`;
   `dpkg-deb` metadata/contents, `desktop-file-validate`, extracted CLI
   `0.1.0`, 15 s Xvfb launch smoke PASSED. No signing certs; no Windows/macOS
   installers.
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
   normalized CER ≤ 0.25), uploads report/logs. Local validator PASSED on
   Wave 19 base/tiny reports and rejected a 29-clip report (exit 1). Hosted
   workflow **NOT RUN** (GitHub network outage).
8. Audit documents created: `AUDIT/WAVE21_FINAL_REPORT.md`,
   `AUDIT/WAVE21_BLOCKER_REGISTRY.md`, `AUDIT/WAVE21_PHASE25_MATRIX.md`,
   `AUDIT/INTEGRATION_STATE.md`, `AUDIT/ENGINEERING_DECISIONS.md`,
   `AUDIT/SESSION_CONTINUITY.md`; `AUDIT/AGENT_EXECUTION_LOG.md` and
   `AUDIT/AGENT_TASK_REGISTRY.md` appended; README.md and CHANGELOG.md
   updated. Wave 20 audit files remain unchanged historical snapshot.

## Local verification (final)

- Final gate command (serialized with flock, env `SUBTITLE_RUST_WHISPER_CLI`
  and `SUBTITLE_RUST_WHISPER_MODEL`) PASSED exit 0 at
  2026-12-26T18:08:24Z–18:10:23Z: fmt, workspace clippy `-D warnings`,
  `cargo check`, rustdoc `-D warnings`, debug build of CLI+desktop, `.deb`
  build + verify, `cargo test --workspace --locked`. Log:
  `/tmp/opencode/wave21-final-gates.log`.
- Tests: **2851 passed, 0 failed, 0 ignored, 68 result lines** (+34 over Wave
  20's 2817: forced-alignment +8, real Arabic integration +1, translation
  adapter +13, translation-engine +7, desktop +3, audio-engine playback +2).
  Desktop 301; forced-alignment 15 + real Arabic 1 (7.73 s); asr-engine real
  whisper 1 (3.05 s); local-providers 15 (13 translation); translation-engine
  19 (11 tests + 8 migration; 7 new).
- Script checks PASSED (`/tmp/opencode/wave21-validator-final.log`):
  `bash -n` both scripts, `py_compile`, YAML parse (`arabic-benchmark.yml` 1
  job, `release.yml` 3 jobs, `ci.yml` 8 jobs), `desktop-file-validate`,
  benchmark validator base/tiny PASS + negative 29-clip exit 1,
  `git diff --check`.
- Gitleaks: git 503 commits / 20.33 MB no leaks; dir 11.19 MB no leaks
  (`/tmp/opencode/wave21-gitleaks-{git,dir}.log`); final rerun after Wave 21
  commits: git 505 commits / 20.57 MB no leaks, dir 11.31 MB no leaks
  (`/tmp/opencode/wave21-gitleaks-{git,dir}-final.log`).
- Offline supply-chain checks PASSED against the 2026-12-23 cached advisory
  DB: `cargo audit --file Cargo.lock --no-fetch` exit 0, 1,689 advisories /
  451 dependencies, 2 allowed warnings (`ttf-parser 0.25.1`
  RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253;
  `/tmp/opencode/wave21-audit-offline-final.log`); `cargo deny --offline
  check` exit 0 (`advisories ok, bans ok, licenses ok, sources ok`; 21
  duplicate and 2 unmatched-license warnings; offline advisories run gathered
  340 crates, 0 findings; `/tmp/opencode/wave21-deny-offline-final.log`).
  Online refresh BLOCKED: `cargo audit --file Cargo.lock` exit 1 (RustSec
  fetch timeout), `cargo deny check` exit 124 (90 s timeout, empty log).
  Cached DB commit `6c06395c4661f1b5e775137d274fe4a5b7bab578` dated
  2026-12-23; online freshness not claimed.
- Error memory `$HOME/.local/share/opencode/errors.db`: total **415** rows
  (Wave 21 added 8 rows: 3 clippy/rustdoc fixes, `cargo audit`/`cargo deny`/
  GitHub network failures, cargo-deny `-L` flag-placement exit 2, and
  `CARGO_NET_OFFLINE=true` cargo-deny advisories hang exit 124).

## Blockers and unverified items

- **GitHub network outage:** `curl -m 15 https://api.github.com` exit 28;
  `git ls-remote origin HEAD` exit 124; `gh auth status` timeout (re-probed
  at 2026-12-26T18:21:01Z and 18:30:04Z with identical failures). Local
  commits exist in `/tmp/opencode/subtitleedit-wave21` (`358fd2b` content,
  `4a6b46b`, `70f81be`, plus docs-only offline supply-chain evidence
  follow-up); push, PR creation, hosted CI, Arabic benchmark workflow,
  release dry run and remote sync are blocked. Do not claim hosted success.
  Remote `origin/main` remains `d412c9a`.
- No audio device (`/dev/snd` denied) → audible playback not verified.
- No screen reader/AT-SPI (`pyatspi` absent) and no AccessKit/live-region in
  Iced 0.14 → APP-05 blocked; APP-04 native per-platform dialog behavior
  unverified; no real WM/keyboard-only GUI session (only 15 s Xvfb smoke).
- No Windows/macOS runner/GUI → D-022 blocked; Linux-only desktop tests.
- No Slint toolchain/no WM → D-023 blocked.
- No GPU / paid inference prohibited → D-024 blocked.
- D-015 upstream credential rotation requires upstream owner.
- D-030 (`ttf-parser`), D-055 (`lru` optional branch) require upstream fixed
  releases; offline cargo audit/deny passed against the 2026-12-23 cached DB,
  but online refresh is blocked by network.
- D-032 SonarCloud scan blocked (external service; not required gate).
- D-033 tag/publication requires explicit owner approval; no tag/release made.
- D-019 signing certs, Windows/macOS installers absent; `.deb` hosted job
  unverified.
- Forced alignment and local translation not wired into desktop/CLI;
  runtime/model not bundled.
- Hosted Arabic benchmark workflow implemented but unverified.
- Flaky timing test `media-pipeline::player::tests::a_pause_freezes_presentation_and_a_resume_continues_it`
  can fail under load; if it recurs rerun isolated.

## Next action on resume

1. Read `/root/Downloads/subtitleedit-rust/.opencode/state/handoff.md` and
   `AUDIT/INTEGRATION_STATE.md`; verify local branch HEAD and status.
2. Test connectivity (`timeout 15 curl -sS -o /dev/null -w '%{http_code}'
   https://api.github.com`). If reachable:
   - `git push -u origin engineering/wave21-integration`
   - `gh pr create --base main --head engineering/wave21-integration ...`
   - watch CI, `Arabic ASR benchmark` workflow, and dispatch Release
     `dry_run=true` (never a tag/release); rerun cancelled macOS jobs if any;
     record run URLs, job results and any failures in error memory.
3. Re-run `cargo audit --file Cargo.lock` and `cargo deny check` when network
   permits to refresh the 2026-12-23 cached advisory DB; update
   D-030/D-055 evidence and `AUDIT/INTEGRATION_STATE.md`.
4. Do not tag, publish, force-push, or request/reveal secrets without explicit
   owner approval. Do not commit `.opencode/state/`, `@agent-templates`,
   `SubtitleEdit`, `scripts/__pycache__`, or target artifacts.
5. Keep local and root handoff synchronized atomically with timestamped
   backups; redact secrets; never rewrite historical Wave 20 audits.
