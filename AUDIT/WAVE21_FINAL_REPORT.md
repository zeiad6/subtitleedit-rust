# Wave 21 — Final Blocker-Resolution and Project-Completion Report

- Date: 2026-12-26 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust`
- Worktree: `/tmp/opencode/subtitleedit-wave21`
- Branch: `engineering/wave21-integration`
- Base / pre-Wave-21 `main`: `d412c9a1b3123a8b862d513dd4f1bd9131cc2398`
- Wave 20 historical audit snapshot: `9ad5efa` (tracked audit documents
  unchanged)
- Local Wave 21 commit: content + audit commit
  `358fd2bc44d5ff4729385eb4a92c1407a20377df` on
  `engineering/wave21-integration` (base `d412c9a`), plus a docs-only
  follow-up recording the hash; final HEAD is in the session handoff and
  `AUDIT/INTEGRATION_STATE.md`
- Historical Wave 20 reports: `AUDIT/FINAL_ENGINEERING_REPORT.md`,
  `AUDIT/WAVE1_*` .. Wave 20 entries in `AUDIT/AGENT_EXECUTION_LOG.md`,
  `AUDIT/DEFECT_REGISTER.md`, `AUDIT/UPDATED_ROADMAP.md`,
  `AUDIT/ACCESSIBILITY_AUDIT.md`.
- Wave 21 companion records:
  `AUDIT/WAVE21_BLOCKER_REGISTRY.md` (full blocker registry),
  `AUDIT/WAVE21_PHASE25_MATRIX.md` (APP-01..APP-06),
  `AUDIT/INTEGRATION_STATE.md` (commands/results/hashes),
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
| D-015 | Upstream Google Lens credential published in upstream C# repository (not visual search) | `BLOCKED_EXTERNAL_AUTHORIZATION` | Rust tracked history and worktree scans clean; upstream rotation owned upstream; no secret values reproduced |
| D-017 | Local OCR/ASR/TTS execution not fully wired to editor | `PARTIALLY_RESOLVED` | Engine-level forced alignment + local translation added and tested; no desktop/CLI caller for either |
| D-018 | Desktop shell had no video preview, waveform, timeline or AI panel (Wave 20 row was `FIXED` for media panel/transport) | `RESOLVED_VERIFIED` (panel/transport; hardware audibility unverified residual) | 301 desktop tests pass incl. real ffmpeg→player-child PCM loopback; no `/dev/snd` on host, so audible output not claimed |
| D-019 | No platform installers or code-signed artifacts | `PARTIALLY_RESOLVED` | Unsigned Linux `.deb` built/verified locally and wired into release workflow; no signing certs; no Windows/macOS installers; hosted job not run |
| D-022 | Windows and macOS desktop behaviour unmeasured | `BLOCKED_EXTERNAL_RESOURCE` | Only Linux desktop tests + Xvfb smoke executed; no Windows/macOS GUI run available |
| D-023 | iced scroll latency and Slint alternative unmeasured | `BLOCKED_TECHNICAL` | No WM/latency harness or verified Slint toolchain; no latency claim |
| D-024 | Live paid-provider calls and GPU inference untested | `BLOCKED_EXTERNAL_AUTHORIZATION` (secondary `BLOCKED_EXTERNAL_RESOURCE`) | Paid inference prohibited; no GPU; CPU-only local `llama-completion` probe is separate and does not satisfy live paid/GPU claims |
| D-030 | `ttf-parser 0.25.1` unmaintained (RUSTSEC-2026-0192), no fixed release | `BLOCKED_EXTERNAL_RESOURCE` | No dependency change; offline cached `cargo audit` exit 0 with allowed advisory warning and `cargo deny --offline check` exit 0; online refresh blocked by GitHub network outage |
| D-032 | SonarCloud external check failed on complexity | `PARTIALLY_RESOLVED` | Code-side refactors complete from earlier waves; no fresh SonarCloud scan (external service unreachable, not a required gate) |
| D-033 | Tag-gated release publication (`SHA256SUMS`, provenance) never run | `BLOCKED_EXTERNAL_AUTHORIZATION` | No tag/release/publication created; release workflow `.deb` build/validation added; dry run not dispatched due network |
| D-055 | `lru 0.16.4` unsound (RUSTSEC-2026-0253) via optional `iced_wgpu`/`cryoglyph` | `BLOCKED_EXTERNAL_RESOURCE` | Default resolved `tiny-skia` graph excludes the optional branch; no patched compatible upstream; no dependency change; offline cached `cargo audit` allows warning and `cargo deny --offline` passes; online refresh blocked |
| D-094 | Local ASR/TTS/diarization execution gap; forced alignment absent | `PARTIALLY_RESOLVED` | Library-level language-aware alignment + real whisper.cpp Arabic test pass locally; runtime/model not bundled; desktop not wired |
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
- Wave 21 local branch `engineering/wave21-integration` starts at `d412c9a`.
  Wave 21 commits are local to the worktree; push, PR, and hosted CI/benchmark
  runs are blocked by a GitHub network outage during this session (see §9).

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
- **Commits:** Wave 21 audit commit (local; see `AUDIT/INTEGRATION_STATE.md`).
- **Test commands / results:** `gitleaks git --no-banner --redact .` —
  PASSED (503 commits, 20,332,507 bytes, no leaks; log
  `/tmp/opencode/wave21-gitleaks-git.log`); `gitleaks dir --no-banner --redact .`
  — PASSED (11,185,325 bytes, no leaks; log
  `/tmp/opencode/wave21-gitleaks-dir.log`; re-run after docs finalization in
  `AUDIT/INTEGRATION_STATE.md`).
- **CI links:** hosted gitleaks was green on prior Wave 20 Security runs;
  Wave 21 hosted CI not run (network outage).
- **Limitations:** upstream credential remains exposed; only upstream owner
  can rotate/revoke it.
- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION`.

### D-017 — Local OCR/ASR/TTS execution not fully wired to editor

- **Issue:** local OCR/ASR/TTS execution is not fully wired to the editor.
- **Root cause:** engine crates existed for OCR/TTS/ASR, but forced alignment
  and local translation lacked executable engines, and neither new capability
  has a desktop or CLI caller.
- **Research:** inspected desktop media/AI panels, `ai-orchestrator`,
  `translation-engine`, `local-providers`, `forced-alignment`, and CLI
  commands; confirmed no existing UI state/undo/cancellation integration point
  for the new steps, so GUI wiring would need new panels, localized strings,
  state machines and GUI verification.
- **Solution / alternatives:** implement and verify engine-level forced
  alignment and local translation (library + example) and record the wiring
  gap; rejected adding unverified desktop panels/CLI commands in this safe
  diff.
- **Files:** `crates/forced-alignment/src/lib.rs`,
  `crates/forced-alignment/Cargo.toml`,
  `crates/forced-alignment/tests/real_whisper_arabic.rs`,
  `crates/forced-alignment/tests/fixtures/arabic.wav`,
  `crates/local-providers/src/translation.rs`,
  `crates/local-providers/src/lib.rs`,
  `crates/local-providers/examples/translate_local.rs`,
  `crates/translation-engine/src/lib.rs`.
- **Commits:** Wave 21 content commit (local; see `AUDIT/INTEGRATION_STATE.md`).
- **Test commands / results:** `cargo test --workspace --locked` — PASSED
  2851 passed, 0 failed, 0 ignored, 68 result lines
  (`/tmp/opencode/wave21-final-gates.log`), including forced-alignment 15
  crate tests, `real_whisper_arabic` 1 passed in 7.73 s,
  `real_whisper_integration` 1 passed in 3.05 s, local-providers translation
  13 tests, translation-engine 7 new tests. Repository-wide grep confirms no
  desktop/CLI caller for forced alignment or `LlamaCompletion`.
- **CI links:** hosted Wave 21 CI not run; new `arabic-benchmark` workflow
  implemented but unverified.
- **Limitations:** desktop/CLI wiring for forced alignment and local
  translation absent; local ASR still needs user-supplied whisper.cpp runtime
  and model; no model/runtime bundled.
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
- **Commits:** Wave 21 content commit (local).
- **Test commands / results:** `cargo test --workspace --locked` — PASSED;
  desktop suite 301 passed, 0 failed; `media::tests::the_playback_transport_streams_decoded_pcm_to_a_real_player_child`
  PASSED (real ffmpeg decode of generated WAV, `ProcessAudioSink` streaming
  whole f32 samples to a shell player child, ≥90% of 57,600 expected bytes
  delivered, finite non-silent samples);
  `playback::tests::the_default_sink_selects_the_first_installed_player_or_none`
  and `playback::tests::a_started_process_sink_pauses_and_resumes_its_child`
  PASSED.
- **CI links:** hosted CI not run for Wave 21; media-ocr job requires
  external tools when run.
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
- **Commits:** Wave 21 content commit (local).
- **Test commands / results:** `bash -n` both scripts PASSED;
  `desktop-file-validate packaging/linux/subtitle-edit.desktop` PASSED;
  `scripts/build_linux_deb.sh --binary-dir "$CARGO_TARGET_DIR/debug" --output-dir /tmp/opencode/wave21-deb`
  → 57,425,608 bytes, SHA-256
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`;
  `scripts/verify_linux_deb.sh .../subtitle-edit_0.1.0_arm64.deb` PASSED:
  `dpkg-deb --info`/`--contents`, extracted CLI `subtitle-edit-cli 0.1.0`,
  `desktop-file-validate`, 15 s Xvfb launch survived the smoke window;
  workflow YAML parse PASSED (3 jobs in release.yml); logs
  `/tmp/opencode/wave21-final-gates.log`,
  `/tmp/opencode/wave21-validator-final.log`.
- **CI links:** release workflow tagless dry run not dispatched (GitHub
  unreachable); hosted Linux job not verified.
- **Limitations:** package is unsigned; no Windows or macOS installers; no
  signing certificates; hosted release build/validation not executed; real
  system installation not tested.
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
- **Commits:** none specific; Wave 21 content commit carries related tests.
- **Test commands / results:** Linux desktop suite — PASSED (301 passed);
  `.deb` 15 s Xvfb smoke — PASSED; Windows/macOS desktop behaviour — NOT RUN.
- **CI links:** Wave 21 hosted CI not run; historical CI compiled/tested on
  macOS/Windows but does not measure interactive desktop behaviour.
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
- **Commits:** Wave 21 content commit (local).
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
- **Commits:** none for D-030; Wave 21 audit records state.
- **Test commands / results:** `cargo audit --file Cargo.lock --no-fetch` —
  PASSED (exit 0) against the cached advisory DB (1,689 advisories, 451
  dependencies, `/root/.cargo/advisory-db` commit
  `6c06395c4661f1b5e775137d274fe4a5b7bab578`, 2026-12-23), with
  `ttf-parser 0.25.1` RUSTSEC-2026-0192 as an allowed warning ("No fixed
  upgrade is available!") plus D-055's `lru` warning
  (`/tmp/opencode/wave21-audit-offline-final.log`). `cargo deny --offline
  check` — PASSED (exit 0, `advisories ok, bans ok, licenses ok, sources ok`;
  `/tmp/opencode/wave21-deny-offline-final.log`). No functional test can clear
  an unmaintained advisory. Online `cargo audit --file Cargo.lock` (exit 1)
  and `cargo deny check` (exit 124 timeout) remain BLOCKED by GitHub network
  outage (`/tmp/opencode/wave21-audit.log`, `/tmp/opencode/wave21-deny.log`).
- **CI links:** hosted Security workflow previously ran `audit`/`deny`;
  Wave 21 hosted run not available (network outage).
- **Limitations:** advisory open until upstream release; offline audit/deny
  evidence uses the 2026-12-23 cached advisory DB, so online freshness remains
  unverified until GitHub is reachable.
- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.

### D-032 — SonarCloud external quality check

- **Issue:** SonarCloud external check failed on cognitive complexity 35 and
  50 against a 30 threshold in `lrc.rs` and `app.rs`.
- **Root cause:** earlier waves refactored the functions; the hosted
  SonarCloud check is an external service and no fresh scan/token action was
  possible; the check is not a required branch-protection gate.
- **Research:** inspected `lrc.rs` (unchanged in Wave 21), reviewed Wave 21
  `app.rs` diff (small focus helpers and nine dialog sites), and confirmed
  local clippy/rustfmt gates pass.
- **Solution / alternatives:** keep local static gates green and mark
  external check partial/pending; rejected adding an unverifiable Sonar
  workflow without token/hosted verification.
- **Files:** `apps/desktop/src/app.rs` (Wave 21 additions), no Sonar-specific
  file.
- **Commits:** Wave 21 content commit (local).
- **Test commands / results:** `cargo clippy --workspace --all-targets --locked -- -D warnings`
  PASSED; hosted SonarCloud scan — NOT RUN.
- **CI links:** historical PR SonarCloud checks green; Wave 21 hosted checks
  unavailable (network outage).
- **Limitations:** external SonarCloud status not re-observed.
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
- **Commits:** Wave 21 content commit (local).
- **Test commands / results:** YAML parse PASSED (3 jobs); local `.deb`
  build/verify PASSED; release workflow dispatch dry run — NOT RUN (network
  outage). No tag, release or publication exists.
- **CI links:** none from Wave 21.
- **Limitations:** tag-gated publication, `SHA256SUMS` publication path and
  provenance on a real tag remain unproven; hosted dry run not verified.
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
- **Commits:** Wave 21 audit docs only.
- **Test commands / results:** default workspace tests PASSED (2851);
  offline `cargo audit --file Cargo.lock --no-fetch` PASSED (exit 0) with
  `lru 0.16.4` RUSTSEC-2026-0253 as an allowed unsound warning against the
  2026-12-23 cached DB; `cargo deny --offline check` PASSED (exit 0), offline
  advisories run gathered 340 crates with 0 errors/warnings/notes and
  filtered the optional `iced_wgpu`/`cryoglyph`/`lru` branch from the checked
  graph (`/tmp/opencode/wave21-deny-offline2.log`,
  `/tmp/opencode/wave21-deny-offline-final.log`). Online refresh BLOCKED by
  network timeout (see D-030). No patched upstream release known.
- **CI links:** prior hosted Security runs green with documented advisories;
  Wave 21 hosted run unavailable.
- **Limitations:** advisory remains in `Cargo.lock`'s optional graph until
  upstream fixes it; offline evidence uses the 2026-12-23 cached advisory DB.
- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.

### D-094 — Local ASR/TTS/diarization gap; forced alignment absent

- **Issue:** local ASR/TTS/diarization execution gap; word-level forced
  alignment absent; runtime/model not bundled; desktop not wired.
- **Root cause:** no accuracy-safe forced-alignment implementation existed;
  runtime/model are user-supplied; desktop has no alignment workflow.
- **Research:** inspected whisper.cpp `whisper-cli` timing/word output schema,
  existing forced-alignment module and fixtures; designed language-aware
  normalization for Arabic (diacritics, alef variants, punctuation), refusal
  on low-confidence/unrelated recognition, and interpolation only between
  measured anchors; inspected real Arabic audio fixture and model requirements.
- **Solution / alternatives:** rewrite forced alignment at library level,
  add real whisper.cpp Arabic integration test, keep accuracy-safe refusal;
  rejected naive global word spreading and rejected bundling a large model
  or adding unverified desktop UI.
- **Files:** `crates/forced-alignment/src/lib.rs`,
  `crates/forced-alignment/Cargo.toml`,
  `crates/forced-alignment/tests/real_whisper_arabic.rs`,
  `crates/forced-alignment/tests/fixtures/arabic.wav`.
- **Commits:** Wave 21 content commit (local).
- **Test commands / results:** `cargo test --workspace --locked` PASSED;
  forced-alignment crate 15 passed; `real_whisper_cli_aligns_an_arabic_transcript`
  PASSED in 7.73 s with whisper.cpp v1.9.6 `ggml-base.bin`; existing
  `real_whisper_cli_transcribes_speech_into_aligned_words` PASSED in 3.05 s;
  fixture 99,884 bytes SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`.
- **CI links:** new `.github/workflows/arabic-benchmark.yml` implements hosted
  real-whisper + Arabic benchmark proof; workflow NOT RUN (GitHub outage).
- **Limitations:** library-level only; no bundled runtime/model; no
  desktop/CLI wiring; hosted Arabic workflow unverified; single dialect /
  limited benchmark.
- **Status:** `PARTIALLY_RESOLVED` (library-level `RESOLVED_VERIFIED`).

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
- Commit: Wave 21 content commit (local).

### Local translation (`local-providers`, `translation-engine`)

- `LlamaCompletion` process adapter in
  `crates/local-providers/src/translation.rs` (1,031 lines, 13 unit tests):
  discovers `llama-completion` via explicit path/env (`LLAMA_COMPLETION_ENV`),
  model via explicit path/env (`LLAMA_MODEL_ENV`), fixed deterministic flags
  (`-m <model> -p <prompt> -n 512 -c 4096 -t 2 --single-turn
  --no-display-prompt --no-escape --temp 0 --seed 1`), 4 KiB input cap,
  64 KiB stdout cap, 8 KiB stderr cap, 120 s timeout, process-group
  cancellation, strict UTF-8/non-empty output and typed
  `NotAvailable`/`Operation` errors.
- `translate_subtitle_local_first` in `crates/translation-engine/src/lib.rs`:
  prefers local translation per non-blank cue, preserves blank cues and
  timings, falls back to cloud only on `NotAvailable`, returns `Error::Local`
  on operation errors/blank answers without cloud fallback, and preserves the
  existing cloud path when no local provider is supplied. 7 new tests PASSED.
- Repo-wide no desktop/CLI caller for `LlamaCompletion` or
  `translate_subtitle_local_first` (library-level only).
- Real local probe PASSED with `/usr/bin/llama-completion` 8681 (SHA-256
  `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`) and
  Qwen2.5-1.5B-Instruct Q4_K_M GGUF 1,117,320,736 bytes (SHA-256
  `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`):
  input `Hello, my friend.` target `ar`, stdout `مرحبا، صديقي.`,
  `elapsed_seconds=8` including a 3.07 s cargo build step
  (`/tmp/opencode/wave21-llama-probe.{stdout,stderr}`,
  `/tmp/opencode/wave21-llama-probe-time.log`).
- No paid inference, no cloud call, no model bundled/committed.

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
- Hosted Arabic benchmark workflow: **NOT RUN** during Wave 21 due GitHub
  network outage → `IMPLEMENTED_UNVERIFIED`; hosted verification is
  `BLOCKED_EXTERNAL_RESOURCE` until a push/PR run completes.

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
  `/tmp/opencode/wave21-gitleaks-dir-final.log`; earlier runs also in
  `AUDIT/INTEGRATION_STATE.md`). Offline `cargo audit --file Cargo.lock
  --no-fetch` PASSED (exit 0) against the 2026-12-23 cached advisory DB
  (commit `6c06395c4661f1b5e775137d274fe4a5b7bab578`, 1,689 advisories, 451
  dependencies) with 2 allowed warnings (`ttf-parser 0.25.1` RUSTSEC-2026-0192,
  `lru 0.16.4` RUSTSEC-2026-0253); offline `cargo deny check` PASSED (exit 0,
  `advisories ok, bans ok, licenses ok, sources ok`; offline advisories run
  340 crates with 0 findings and 21 duplicate / 2 unmatched-license warnings
  across full check). Logs: `/tmp/opencode/wave21-audit-offline-final.log`,
  `/tmp/opencode/wave21-deny-offline-final.log`. Online `cargo audit --file
  Cargo.lock` (exit 1, RustSec fetch timeout) and `cargo deny check` (exit
  124, 90 s timeout) remain BLOCKED by GitHub network outage. Error memory
  (`$HOME/.local/share/opencode/errors.db`) total **415** rows after Wave 21
  additions (including the offline cargo-deny flag/offline-mode failures).
  No secrets were printed or committed; no tests/gates were disabled.
- **Approvals:** owner authorized Wave 21 blocker resolution, local commits
  and (when network permits) push/PR per the mission. No approval for tags,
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
- Release workflow integration: build `.deb` on `ubuntu-latest`, upload
  artifact `subtitle-edit-linux-deb`, and validate in the release validation
  job (exactly one `.deb`, `dpkg-deb --info`, both binaries listed, version
  matches workspace version). Hosted run NOT RUN.
- Limitations: unsigned; no Windows/macOS installers; no hosted proof yet.

## 9. Verification, local vs hosted, and blockers

- Local final gate PASSED (`/tmp/opencode/wave21-final-gates.log`):
  `cargo fmt --all -- --check`; workspace clippy `--all-targets --locked -- -D warnings`;
  `cargo check --workspace --locked`;
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`;
  `cargo build --locked -p subtitle-edit-cli -p subtitle-edit-desktop`;
  `.deb` build + verification; `cargo test --workspace --locked` — 2851
  passed, 0 failed, 0 ignored, 68 result lines. Desktop 301,
  forced-alignment 15 (+ real Arabic 1), asr-engine real whisper 1,
  local-providers 15 (13 translation), translation-engine 19 (7 new).
- Script/static checks PASSED
  (`/tmp/opencode/wave21-validator-final.log`): `bash -n` both scripts,
  `py_compile`, YAML parse for `arabic-benchmark.yml` (1 job), `release.yml`
  (3 jobs), `ci.yml` (8 jobs), `desktop-file-validate`, benchmark validator
  base/tiny/negative cases, `git diff --check`.
- Hosted CI/PR/release/Arabic benchmark: **NOT RUN / BLOCKED** by GitHub
  network outage. Latest re-probe 2026-12-26T18:30:04Z: `curl -m 12
  https://api.github.com` exit 28 (`http=000`); `git ls-remote origin HEAD`
  exit 124; `gh auth status` printed login timeout. Earlier 18:21Z and 18:24Z
  probes matched. Consequently branch `engineering/wave21-integration` is not
  pushed; no PR created; no hosted run URLs exist for Wave 21; remote
  `origin/main` remains `d412c9a`. Recorded in error memory (row category
  `network-outage`) and `AUDIT/INTEGRATION_STATE.md`.
- Offline supply-chain checks PASSED (cached 2026-12-23 advisory DB):
  `cargo audit --file Cargo.lock --no-fetch` exit 0 with 2 allowed warnings
  (D-030/D-055); `cargo deny --offline check` exit 0 (`advisories ok, bans ok,
  licenses ok, sources ok`). Online `cargo audit --file Cargo.lock` and
  `cargo deny check` remain BLOCKED by the network outage; local gitleaks
  scans PASSED; hosted Security workflow not run for Wave 21.
- Local vs remote state: local branch HEAD = Wave 21 commit (recorded in
  `AUDIT/INTEGRATION_STATE.md` after commit); remote `origin/main` `d412c9a`;
  local `main` `d412c9a`; no remote branch push possible as of final check.
- Unverified residuals: audible hardware playback, native dialog behavior per
  platform, screen-reader announcements, Windows/macOS desktop behavior, GPU
  and live paid-provider calls, hosted `.deb`/release dry run, hosted Arabic
  benchmark, signed artifacts, scroll latency/Slint comparison.

## 10. Next actions when authorized/network available

1. `git push -u origin engineering/wave21-integration`, open PR to `main`
   (`gh pr create --base main --head engineering/wave21-integration`), watch
   CI, the new `Arabic ASR benchmark` workflow, and rerun any cancelled macOS
   jobs (`gh run rerun <id> --failed`); record run URLs and any failures in
   `$HOME/.local/share/opencode/errors.db`.
2. Dispatch release `dry_run=true` (never a tag/publication) to verify the
   unsigned Linux `.deb` job and validation; raise D-019 hosted evidence.
3. Re-run `cargo audit --file Cargo.lock` and `cargo deny check` once GitHub
   is reachable to refresh the 2026-12-23 cached advisory DB; verify
   D-030/D-055 advisories remain as recorded and update evidence/logs.
4. Owner decisions still needed: D-033 tag/publication approval; D-024 paid
   inference budget/credentials and GPU hardware; D-019 code-signing certs
   and Windows/macOS installers; D-015 upstream credential rotation; D-032
   SonarCloud token/scan; GUI/AT/screen-reader and Windows/macOS test
   sessions; desktop/CLI wiring for forced alignment and local translation.
