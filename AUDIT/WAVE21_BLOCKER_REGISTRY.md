# Wave 21 Blocker Resolution Registry

- Audit date: 2026-12-26 (UTC)
- Historical Wave 20 snapshot: `9ad5efa` (tracked audit documents left unchanged)
- Branch base / pre-Wave-21 `main` HEAD: `d412c9a`
- Post-Wave-20 `main` commits before Wave 21: `5468733` (PR #43 merge),
  `f3ad590`, `cafe907`, `fda93be`, `92640aa`, `728b747`, `d412c9a`
  (dependency updates; no Wave 21 functional code)
- Worktree: `/tmp/opencode/subtitleedit-wave21`
- Wave 21 branch: `engineering/wave21-integration`
- Status vocabulary: `RESOLVED_VERIFIED`, `RESOLVED_WITH_ALTERNATIVE`,
  `IMPLEMENTED_UNVERIFIED`, `PARTIALLY_RESOLVED`,
  `BLOCKED_EXTERNAL_AUTHORIZATION`, `BLOCKED_EXTERNAL_RESOURCE`,
  `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`, `NEEDS_REVIEW`

Wave 20 audit rows remain the historical record. This registry records the
Wave 21 status of every blocker in the Wave 21 mission plus the two code-level
items that were directly affected by Wave 21 work (D-017 and D-094).

---

## D-015 — Upstream Google Lens credential published in the upstream C# repository

- **Original description:** Google Lens credential was published in the
  upstream C# repository and exists in the ignored local `src/` tree.
- **Root cause:** The credential belongs to the upstream C# project and is
  present in local refs that are not part of this Rust repository's tracked
  history (`upstream/*` refs, commits `c33acdf`, `7d680fc`, `7a4659c`) and in
  the ignored `src/` checkout; it is not in tracked Rust history or HEAD tree.
- **Evidence:** Wave 20 scans reported 0 findings for `gitleaks git` over the
  tracked Rust history and for a `git archive HEAD` tree scan; local all-ref
  and working-directory scans found only the upstream refs / ignored `src/`
  checkout. Wave 21 re-scans are recorded in `AUDIT/INTEGRATION_STATE.md`
  (gitleaks git and directory, with no Wave 21 tracked findings); hosted
  gitleaks passed on prior runs and in Wave 21 Security runs at `56ff2d6`,
  `dd30c0a`, `6c9bd4c` and `cd4bfdf`. The upstream credential remains exposed
  upstream.
- **Dependencies:** Upstream project owner must rotate/revoke the credential at
  the upstream provider; this repository cannot revoke a leaked credential.
- **Alternatives considered:** (a) Untrack/remove `src/` and upstream refs in
  this repository — rejected: `src/` is the read-only functional specification
  and local refs are not published by this repository; deleting them would
  destroy required evidence without revoking the credential. (b) Suppress the
  gitleaks finding — rejected: it would hide an upstream exposure.
- **Selected solution:** Keep the credential finding visible as an upstream
  blocker, keep the Rust repository history clean, and record exact scope and
  evidence; do not touch or suppress the upstream credential.
- **Implementation:** No credential values were copied or printed. Wave 21
  audit files record only the scope and scan results.
- **Tests / scans:** `gitleaks git` and `gitleaks dir` on the Wave 21 worktree
  (results in `AUDIT/INTEGRATION_STATE.md`); hosted gitleaks passed on prior
  runs recorded in Wave 20.
- **Remaining limitation:** The upstream credential is still exposed and only
  the upstream owner can rotate/revoke it. It has never been present in the
  tracked Rust history (verified scope).
- **Final status:** `BLOCKED_EXTERNAL_AUTHORIZATION` (technical Rust-side
  verification complete; upstream owner action outstanding).

---

## D-017 — Local OCR/ASR/TTS execution is not fully wired to the editor

- **Original description:** Local OCR/ASR/TTS execution is not fully wired to
  the editor.
- **Root cause:** These local execution paths were implemented in the engine
  crates earlier (OCR, local TTS, whisper.cpp adapter, workflow stage and
  desktop panels), while forced alignment and local translation still lacked
  executable engines and desktop/CLI wiring.
- **Evidence:** Wave 21 adds the forced-alignment engine and local translation
  adapter (see D-094 and the local-translation entry below), and commit
  `1892565` wires both into the CLI as `align` and `translate` subcommands
  (local-only: `align` calls installed `whisper-cli`, `translate` calls
  installed `llama-completion` through a `NoCloud` provider and refuses
  cloud fallback; 35 CLI library tests + 20 `apps/cli/tests/cli.rs` tests;
  real local smoke passed for one cue each). Existing OCR/TTS/ASR panels
  remain. At Wave 21 no desktop caller wired forced alignment or
  `LlamaCompletion` into the desktop editing workflow (verified by grep: the
  only product callers were the CLI commands). Post-Wave-21 closes the
  desktop gap: PR #54 (`9f9ba22`, merged `a713925`) wires forced alignment
  into the desktop speech panel, and PR #56 (`0233b36`, merged `40a6c1d`)
  wires local translation into the desktop AI panel (Cloud/Local provider
  picker, local `llama-completion` + GGUF, 4096-byte cue limit, no cloud
  fallback, independent cancellation; 8 new desktop tests, 316 desktop and
  43 ui-components).
- **Dependencies:** Desktop UI state, cancellation and undo integration for
  forced alignment and local translation (done in PR #54/#56); local model
  discovery in the app (preference paths/env done in PR #56; bundled
  runtime/model still open).
- **Alternatives considered:** (a) Wire both features into the desktop in Wave
  21 — not selected: needs new panels, localized strings, state machines and
  GUI verification, which would expand scope beyond the blocker-resolution
  mission's safe diff. (b) Keep engine-level only and document the gap —
  superseded: CLI wiring was added in `1892565` and verified with tests and
  a real-tool smoke; desktop panels were later wired in PR #54 (forced
  alignment) and PR #56 (local translation).
- **Selected solution:** Implement and verify the engine-level forced-alignment
  and local-translation capabilities, expose an executable example, wire the
  CLI `align`/`translate` subcommands (`1892565`), then wire forced alignment
  into the desktop speech panel (PR #54, `a713925`) and local translation into
  the desktop AI panel (PR #56, `40a6c1d`); runtime/model bundling remains
  explicitly open.
- **Implementation:** `crates/forced-alignment/src/lib.rs`,
  `crates/local-providers/src/translation.rs`,
  `crates/translation-engine/src/lib.rs`,
  `crates/local-providers/examples/translate_local.rs`, `apps/cli/Cargo.toml`,
  `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`,
  `Cargo.lock`; post-Wave-21 desktop wiring in `apps/desktop/src/app.rs`,
  `apps/desktop/src/speech.rs`, `apps/desktop/src/translate.rs`,
  `apps/desktop/src/preferences.rs`, `apps/desktop/src/a11y.rs` and
  `crates/ui-components/src/locale.rs`.
- **Tests:** Forced-alignment 15 crate tests plus real whisper Arabic test;
  local translation 13 unit tests, 7 translation-engine tests, and the
  `translate_local` example probe against a real llama.cpp runtime and GGUF;
  CLI 35 library tests + 20 end-to-end tests; workspace total 2867 passed
  (`1892565`); real-tool CLI smoke passed (`align` with whisper.cpp v1.9.6 +
  `ggml-base.bin`; `translate` with `llama-completion` + Qwen2.5-1.5B
  Instruct Q4_K_M). Post-Wave-21 desktop gate at `0233b36`: workspace 2883
  passed (desktop 316, ui-components 43); PR #56 head CI `52037404401` 11/11
  and Arabic `52037404335` success; `main@40a6c1d` Arabic `52038262690`
  success.
- **Remaining limitation:** Local ASR/alignment/translation still require a
  user-supplied runtime/model; no runtime or model ships with the app.
  Desktop wiring is present for forced alignment (PR #54) and local
  translation (PR #56).
- **Final status:** `PARTIALLY_RESOLVED`.

---

## D-018 — Desktop shell had no video preview, waveform, timeline or AI panel

- **Original description:** The desktop shell had no video preview, waveform,
  timeline or AI panel.
- **Root cause:** The Wave 7 desktop shell had no media panel or playback
  transport; Wave 18/20 added the panel, transport, frame queue and sink
  selection, leaving only audible hardware proof and a real child-process
  loopback test open.
- **Evidence:** Wave 20 marked the defect FIXED for media panel/playback
  transport; Wave 21 adds desktop test
  `media::tests::the_playback_transport_streams_decoded_pcm_to_a_real_player_child`
  (real ffmpeg decode of a generated WAV, `ProcessAudioSink` streaming whole
  f32 samples to a shell player child script, ≥90% of the expected 57,600
  bytes delivered, finite non-silent samples) and audio-engine tests
  `the_default_sink_selects_the_first_installed_player_or_none`,
  `a_started_process_sink_pauses_and_resumes_its_child` (plus existing sink
  tests). Wave 21 desktop suite: 301 tests passed locally.
- **Dependencies:** Real audio output device (`/dev/snd`) for audibility;
  installed player (`aplay`, `paplay` or `pw-play`) for hardware playback.
- **Alternatives considered:** (a) Use a null sink only — rejected as the only
  proof because it cannot show decoded PCM reaches a player child; (b) claim
  audible output from decode success — rejected: `ProcessAudioSink` writes
  PCM to a child's stdin and does not prove hardware audibility without a
  sound device.
- **Selected solution:** Keep the process sink plus null fallback, add a real
  ffmpeg-to-player-child PCM loopback test, and classify hardware audibility
  as unverified on this headless/no-`/dev/snd` host.
- **Implementation:** `apps/desktop/src/media.rs`,
  `crates/audio-engine/src/playback.rs`; existing desktop media panel and
  transport code unchanged otherwise.
- **Tests:** Real-player loopback test (requires `ffmpeg`; skips loudly or
  fails under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` when absent); audio
  engine sink tests; full desktop suite 301 passed locally.
- **Remaining limitation:** No audio device exists in this environment
  (`/dev/snd` denied), so audible output on real hardware is not verified;
  nothing in Wave 21 claims audibility from a successful decode/loopback.
- **Final status:** `RESOLVED_VERIFIED` for the original media panel/playback
  transport defect, with the documented unverified hardware-audibility
  residual (not a claim of audible playback).

---

## D-019 — No platform installers or code-signed artifacts

- **Original description:** No platform installers or code-signed artifacts.
- **Root cause:** No packaging scripts existed and no signing certificates or
  secrets are available; the release workflow only produced portable archives.
- **Evidence:** Wave 21 adds `scripts/build_linux_deb.sh`,
  `scripts/verify_linux_deb.sh`, `packaging/linux/subtitle-edit.desktop`, and
  wires an unsigned `.deb` build/upload/validation into
  `.github/workflows/release.yml` for `ubuntu-latest`. A local debug-binary
  package was built and verified with `dpkg-deb --info/--contents`,
  `desktop-file-validate`, extracted CLI `--version` and a 15 s Xvfb launch
  smoke (`/tmp/opencode/wave21-deb/`; hash recorded in
  `AUDIT/INTEGRATION_STATE.md`). Hosted Release dry runs `51992493492`
  (`56ff2d6`) and `51995270477` (`dd30c0a`) built and uploaded the unsigned
  Linux artifact `subtitle-edit-linux-deb` (`subtitle-edit_0.1.0_amd64.deb`,
  9,352,350 bytes, SHA-256
  `c027b56d179621bffbf76729b19f93e7e3b57242938beb7f8a400ed45e57bd16`);
  metadata/content checks pass on this host, while executing the amd64
  binaries is not possible on the arm64 host (no x86_64 dynamic loader; the
  local arm64 package passed CLI + Xvfb execution). The first two dry runs
  (`51992493492`, `51995270477`) skipped aggregate validation because
  `build (aarch64-apple-darwin)` was cancelled (runner scarcity). Dry run
  `51996055721` at `6c9bd4c` built all four targets, generated the SBOM and
  ran aggregate validation, which failed only at the `.deb` content check
  because `dpkg-deb --contents "$DEB" | grep -q` closed the pipe early under
  `set -euo pipefail` (SIGPIPE; log
  `/tmp/opencode/w21-logs/release-6c9bd4c-failed.log`); the check was fixed in
  `cd4bfdf` (capture contents once, grep a here-string) and re-run as
  `51998580954`, which completed **success** 6/6 (all four builds, `sbom`,
  and aggregate `release` validation 19:49:49Z). No signing key exists and no
  Windows/macOS installer is built.
- **Dependencies:** Code-signing certificates/keys and release secrets;
  Windows/macOS installer toolchains; hosted aarch64 Apple runner availability
  for the aggregate release validation.
- **Alternatives considered:** (a) Sign with a self-signed certificate —
  rejected: not a trusted code-signed artifact and would misrepresent trust;
  (b) add Windows MSI/macOS `.dmg` scripts without a toolchain to verify them
  — rejected: unverified scripts add risk without evidence; (c) ship an
  unsigned, locally verified `.deb` and keep signing/other platforms blocked —
  chosen.
- **Selected solution:** Add the unsigned Linux `.deb` as a verified partial
  deliverable, integrate it into the release workflow's build and validation
  stages, and leave signing, Windows and macOS installers explicitly blocked.
- **Implementation:** `scripts/build_linux_deb.sh` (deb payload: desktop and
  CLI binaries, icons 32/64/128/512, desktop entry, README, LICENSE; no
  maintainer scripts), `scripts/verify_linux_deb.sh`,
  `packaging/linux/subtitle-edit.desktop`, `.github/workflows/release.yml`
  (build step, artifact upload, validation checks: single `.deb`, `dpkg-deb
  --info`, both binaries present, version match).
- **Tests:** `bash -n` on both scripts, `desktop-file-validate`,
  `dpkg-deb --info/--contents`, extracted CLI `--version` contains `0.1.0`,
  15 s `xvfb-run` launch smoke stayed alive, artifact size/hash recorded;
  workflow YAML parsed locally. Hosted Release dry runs built/uploaded the
  Linux `.deb` artifact (`51992493492`, `51995270477`, `51996055721`); the
  first two skipped aggregate `release` validation because
  `build (aarch64-apple-darwin)` was cancelled; on `51996055721` validation
  ran and failed at the `.deb` content check, caused by the pipeline SIGPIPE
  bug fixed in `cd4bfdf`, and patched validation was re-run as `51998580954`
  and passed.
- **Remaining limitation:** No code signing; no Windows or macOS installers;
  aggregate release validation passed in dry run `51998580954` after the
  SIGPIPE bug fix, but tag-gated publication/SBOM publication remains unrun;
  the hosted amd64 `.deb` binaries could not execute on this arm64 host; real
  system installation was not tested.
- **Final status:** `PARTIALLY_RESOLVED`.

---

## D-022 — Windows and macOS desktop behaviour (not just compilation) is unmeasured

- **Original description:** Windows and macOS desktop behaviour (not just
  compilation) is unmeasured.
- **Root cause:** This host is Linux/aarch64 with no Windows or macOS runner or
  GUI session; hosted CI has previously compiled those targets but actual
  desktop launch/interaction is unmeasured.
- **Evidence:** Wave 21 ran desktop tests only on Linux (301 passed) and the
  `.deb` launch smoke under Xvfb on Linux; no Windows/macOS GUI test was run.
  Wave 21 did not add a platform GUI harness. Hosted CI compiled and ran
  tests on macOS and Windows at `56ff2d6` (Windows compilation failed on Unix
  test helpers until fixed), and at `dd30c0a`/`6c9bd4c` the Windows and macOS
  jobs compile/test (Windows `check`, `test`, `clippy`; macOS job) pass, which
  is compilation/unit-test evidence only — not GUI behaviour.
- **Dependencies:** Hosted Windows/macOS GUI runners or real machines;
  platform-specific automation/screenshot tooling.
- **Alternatives considered:** (a) Treat hosted compilation/tests as behaviour
  proof — rejected: compilation is not a GUI behavioural measurement;
  (b) add speculative platform tests without executing them — rejected
  (unverified code); (c) classify as blocked and keep Linux evidence separate —
  chosen.
- **Selected solution:** Do not claim cross-platform desktop behaviour; mark
  D-022 blocked on platform resources and record what was measured (Linux
  desktop tests, Xvfb launch smoke) versus unmeasured.
- **Implementation:** None for D-022; related GUI-adjacent changes are covered
  by APP-04 (app-level dialog focus restoration) and documented in the Phase
  2.5 matrix.
- **Tests:** Linux desktop suite 301 passed; `.deb` 15 s Xvfb launch smoke
  passed. Windows/macOS: `NOT RUN`.
- **Remaining limitation:** Real Windows/macOS desktop behaviour, native
  dialogs and screen-reader integration remain unmeasured.
- **Final status:** `BLOCKED_EXTERNAL_RESOURCE`.

---

## D-023 — iced scroll latency and the Slint alternative are unmeasured on permitted runners

- **Original description:** iced scroll latency and the Slint alternative are
  unmeasured on permitted runners.
- **Root cause:** This host has no window manager under Xvfb, no measured input
  latency harness, and no verified Slint toolchain/licensing evaluation; the
  project remains provisionally on iced.
- **Evidence:** No Wave 21 performance measurement or Slint evaluation was
  run; existing desktop tests do not measure frame timing. Wave 21 changes
  (dialog focus restoration, media PCM loopback test) do not claim scroll
  latency or introduce a GUI renderer.
- **Dependencies:** Display server/window manager, input latency harness,
  Slint dependency/toolchain and license review.
- **Alternatives considered:** (a) Swap renderer to Slint without measurements
  — rejected: no verified toolchain, would invalidate existing desktop code
  and is unsupported by evidence; (b) claim iced latency acceptable from unit
  tests — rejected: not measured; (c) keep iced provisionally and mark
  unmeasured — chosen.
- **Selected solution:** Retain provisional iced shell, record that scroll
  latency and Slint comparison remain unmeasured, and make no performance
  claim.
- **Implementation:** None (status classification only).
- **Tests:** `NOT RUN` for scroll latency and Slint comparison.
- **Remaining limitation:** No quantitative latency data, no Slint prototype.
- **Final status:** `BLOCKED_TECHNICAL`.

---

## D-024 — Live paid-provider calls and GPU inference are untested

- **Original description:** Live paid-provider calls and GPU inference are
  untested.
- **Root cause:** Wave 21 policy forbids paid inference, this host has no GPU,
  and provider credentials/cost approvals are absent; cloud-provider behaviour
  is exercised only through loopback/fake servers.
- **Evidence:** Existing architecture/capability documents describe local,
  cloud and hybrid modes; Wave 21 adds no live network provider call and no
  GPU run (no GPU present; paid inference prohibited). The new local
  translation probe runs CPU-only `llama-completion` with `-t 2`, which is
  local inference and does not satisfy live paid-provider or GPU testing.
- **Dependencies:** Owner authorization/budget for paid provider calls, live
  provider credentials/network, GPU hardware and CUDA/ROCm runtime.
- **Alternatives considered:** (a) Use free endpoints or fake servers —
  loopback tests already cover transport framing, but not live provider
  behaviour; (b) run paid calls without approval — prohibited; (c) run CPU
  local model as a GPU/live-provider substitute — rejected for those specific
  claims; (d) classify blocked with documented architecture — chosen.
- **Selected solution:** Keep live paid-provider and GPU execution explicitly
  blocked; record the CPU-only local translation probe as separate evidence
  only; ensure architecture documents distinguish tested local CPU paths from
  untested live paid/GPU paths.
- **Implementation:** No paid/GPU provider code introduced; Wave 21 audit
  documents record the distinction.
- **Tests:** Live paid provider: `NOT RUN`; GPU inference: `NOT RUN`; local
  CPU `llama-completion` probe: passed (8 s including compile; output
  `مرحبا، صديقي.`).
- **Remaining limitation:** Neither live paid-provider responses nor GPU
  acceleration has any execution evidence. Any claim of cloud/GPU support is
  capability documentation only.
- **Final status:** `BLOCKED_EXTERNAL_AUTHORIZATION` (paid-call approval
  required; GPU hardware also unavailable — `BLOCKED_EXTERNAL_RESOURCE`
  secondary).

---

## D-030 — `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192) and no fixed release exists

- **Original description:** `ttf-parser 0.25.1` is unmaintained
  (RUSTSEC-2026-0192) and no fixed release exists.
- **Root cause:** The dependency is pulled transitively through the font
  stack; the upstream crate has no newer release that clears the advisory.
- **Evidence:** `Cargo.lock` still resolves `ttf-parser 0.25.1`; crates.io has
  no fixed release beyond it. Offline `cargo audit --file Cargo.lock
  --no-fetch` exit 0 against the cached advisory DB (1,689 advisories, 451
  dependencies; `/root/.cargo/advisory-db` commit
  `6c06395c4661f1b5e775137d274fe4a5b7bab578`, dated 2026-12-23) reports
  `ttf-parser 0.25.1` RUSTSEC-2026-0192 as an allowed unmaintained warning
  ("No fixed upgrade is available!") alongside D-055's allowed `lru` warning
  (`/tmp/opencode/wave21-audit-offline-final.log`). `cargo deny --offline
  check` exit 0 (`advisories ok, bans ok, licenses ok, sources ok`;
  `/tmp/opencode/wave21-deny-offline-final.log`). Once GitHub connectivity
  returned, the **online refreshed** run at 2026-12-26T18:48:46Z also passed:
  `cargo audit --file Cargo.lock` exit 0 (online advisory DB commit
  `bc59f0e1a3b483937cc168f612e1fee83e0216ec` dated 2026-12-24T13:07:25+01:00,
  1,691 advisories, 451 dependencies, same 2 allowed warnings;
  `/tmp/opencode/wave21-audit-online.log`) and `cargo deny check` exit 0
  (`/tmp/opencode/wave21-deny-online.log`; 0 errors). Hosted Security `audit`
  and `deny` jobs passed at `56ff2d6`, `dd30c0a` and `6c9bd4c`; details in
  `AUDIT/INTEGRATION_STATE.md`.
- **Dependencies:** Upstream `ttf-parser` maintainer release; font stack
  consumers accepting a replacement version.
- **Alternatives considered:** (a) Force a patched fork or downgrade — no
  fixed version exists; a fork would be an unreviewed supply-chain change;
  (b) remove the font parsing feature — not viable for subtitle font
  rendering; (c) replace the font stack — disproportionate and unverified
  without a maintained target; (d) document and keep under audit visibility —
  chosen.
- **Selected solution:** Do not patch or hide; keep the dependency under
  `cargo audit` visibility and classify blocked on upstream.
- **Implementation:** None (no dependency change in Wave 21).
- **Tests:** Offline `cargo audit --file Cargo.lock --no-fetch` and
  `cargo deny --offline check` PASSED (exit 0) with the advisory documented
  as an allowed warning; the online refreshed run at 18:48:46Z also PASSED
  (exit 0) against the 2026-12-24 advisory DB (see
  `AUDIT/INTEGRATION_STATE.md`); no functional test can clear an
  unmaintained-crate advisory.
- **Remaining limitation:** Advisory remains open until upstream publishes a
  fixed release; online freshness is now verified, but the advisory itself
  stays (allowed warning) in the dependency graph.
- **Final status:** `BLOCKED_EXTERNAL_RESOURCE`.

---

## D-032 — SonarCloud external quality check failed on complexity

- **Original description:** SonarCloud's external quality check failed on
  cognitive complexity 35 and 50 against a 30 threshold in `lrc.rs` and
  `app.rs`.
- **Root cause:** The refactors that reduced the two functions' complexity
  were completed in earlier waves; the hosted SonarCloud check is an external
  service and is not a required branch-protection gate.
- **Evidence:** Wave 21 did not change `lrc.rs`; `app.rs` additions in Wave 21
  are small (`dialog_return_target`/`focus_after_dialog` and dialog call-site
  restoration) and covered by clippy/rustfmt/tests. Hosted SonarCloud
  analysis on the PR did run:
  - at `56ff2d6` annotations flagged 2 path-traversal findings in
    `scripts/verify_arabic_benchmark.py` (direct CLI file path) and 3 HTTP
    curl warnings in `.github/workflows/arabic-benchmark.yml`; all were
    addressed in `dd30c0a` by reading the report JSON from stdin and pinning
    `--proto '=https' --proto-redir '=https'`;
  - check runs on `dd30c0a` (`160762734105`) and `56ff2d6`
    (`160753306546`) completed with "The last analysis has failed" /
    `cancelled`; no token is available to inspect the external gate, and the
    issues API reports no readable open issues through the public endpoint.
- **Dependencies:** External SonarCloud project/token and a successful hosted
  scan.
- **Alternatives considered:** (a) Add a Sonar workflow without token/
  verification — rejected as unverifiable; (b) treat complexity refactors as
  full closure — rejected while the external check reports failure;
  (c) classify partial with code-side work done and annotations addressed —
  chosen.
- **Selected solution:** Keep local complexity/clippy gates green, address
  every readable SonarCloud annotation (stdin validator, HTTPS curls), do not
  add an unverified Sonar workflow, and record hosted check as failed
  external service.
- **Implementation:** `scripts/verify_arabic_benchmark.py` and
  `.github/workflows/arabic-benchmark.yml` in `dd30c0a`; no Sonar-specific
  config.
- **Tests:** Local clippy `-D warnings` passes; hosted SonarCloud check:
  FAILED external (`cancelled`, "last analysis has failed") on `56ff2d6`,
  `dd30c0a` (external service state; no token to inspect or re-trigger).
- **Remaining limitation:** External SonarCloud status is red/unreadable; D-032
  is low severity and not a required gate.
- **Final status:** `PARTIALLY_RESOLVED`.

---

## D-033 — Release publication on a version tag, including `SHA256SUMS` and build provenance, has never run

- **Original description:** Release publication on a version tag, including
  `SHA256SUMS` and build provenance, has never run.
- **Root cause:** Release publication is gated on a version tag and requires
  explicit owner approval; only tagless dispatch dry runs were permitted.
  Wave 21 adds an unsigned `.deb` to the release pipeline but does not create
  a tag or publish a release.
- **Evidence:** `.github/workflows/release.yml` has tag-gated publication with
  `ncipollo/release-action`, and a dispatch `dry_run=true` path that builds,
  generates SBOMs, validates artifacts and uploads `release-validation`
  without publishing. Wave 21 extends build/validation for the `.deb`; local
  scripts/YAML validated. Tagless hosted dry runs were dispatched and executed
  (`51992493492` at `56ff2d6`, `51995270477` at `dd30c0a`, `51996055721` at
  `6c9bd4c`, `51998580954` at `cd4bfdf`): the first two built
  Linux/Windows/macOS artifacts but skipped `sbom` and `release` because
  `build (aarch64-apple-darwin)` was cancelled by runner unavailability;
  `51996055721` built all four targets (including `aarch64-apple-darwin`) and
  its `sbom`, then failed only in `release` validation at the SIGPIPE `.deb`
  content check (fixed in `cd4bfdf`); `51998580954` re-ran the full matrix
  with the patched workflow and completed **success** 6/6 (all builds, `sbom`
  and `release` validation 19:49:49Z). No tag, release or publication exists
  from Wave 21.
- **Dependencies:** Explicit owner approval to tag and publish; available
  `aarch64-apple-darwin` runner for the completed dry-run matrix; signing
  still separate (D-019).
- **Alternatives considered:** (a) Create a tag and publish without approval —
  prohibited; (b) publish a draft release — still requires approval and was
  not authorized; (c) keep tag/publication blocked and verify the pipeline
  pieces locally — chosen.
- **Selected solution:** Add the `.deb` to dry-run/release artifact validation,
  keep tag-gated publication untouched and record that publication remains
  blocked on explicit owner authorization.
- **Implementation:** `.github/workflows/release.yml` edits only for `.deb`
  build/upload/validation; no tag or publication command executed.
- **Tests:** Local `.deb` build/verify passed; YAML parse passed; tagless
  hosted release dispatch `dry_run=true` executed four times (`51992493492`,
  `51995270477`, `51996055721`, `51998580954`); the first two failed at the
  cancelled `build (aarch64-apple-darwin)` job (validation skipped), the third
  at the SIGPIPE `.deb` content check (fixed in `cd4bfdf`), the fourth re-ran
  the full matrix with the patch and completed success 6/6; no tag or
  publication.
- **Remaining limitation:** Tag-gated publication, `SHA256SUMS` publication
  path and build provenance on a real tag remain unproven; the tagless dry-run
  validation passed in `51998580954`; no tag exists.
- **Final status:** `BLOCKED_EXTERNAL_AUTHORIZATION`.

---

## D-055 — `lru 0.16.4` unsound under RUSTSEC-2026-0253

- **Original description:** `cargo audit` reports `lru 0.16.4` as unsound
  under RUSTSEC-2026-0253 (panic safety in `LruCache::pop`), reached through
  the optional `iced_wgpu`/`cryoglyph` renderer branch.
- **Root cause:** `lru 0.16.4` is unsound under the advisory; patched `lru`
  starts at `0.18.2`, while `cryoglyph 0.1.0` (optional `iced_wgpu` branch)
  requires `^0.16`; no patched `cryoglyph` release is available, and the
  optional branch is absent from the default resolved `tiny-skia` graph.
- **Evidence:** `Cargo.lock` still carries the optional graph entries;
  crates.io newest `lru` is `0.19.2` with patched `>=0.18.2`, no compatible
  patched `cryoglyph`; Wave 20 recorded BLOCKED. Wave 21 adds no renderer
  dependency change. Offline `cargo audit --file Cargo.lock --no-fetch` exit 0
  reports `lru 0.16.4` RUSTSEC-2026-0253 as an allowed unsound warning against
  the 2026-12-23 cached DB; `cargo deny --offline check` exit 0 and the
  offline advisories run gathered 340 crates with 0 errors/warnings/notes
  (optional `iced_wgpu 0.14.0`, `cryoglyph 0.1.0`, `lru 0.16.4` filtered from
  the checked graph; details in `AUDIT/INTEGRATION_STATE.md`). The online
  refreshed audit/deny at 18:48:46Z also PASSED (exit 0) against advisory DB
  commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec` dated 2026-12-24, with
  `lru 0.16.4` RUSTSEC-2026-0253 still an allowed unsound warning.
- **Dependencies:** Upstream `cryoglyph` release compatible with patched
  `lru`, or removal/replacement of the optional `iced_wgpu` branch.
- **Alternatives considered:** (a) Force `lru >=0.18.2` via patch/override —
  breaks `cryoglyph 0.1.0`'s `^0.16` requirement and changes the renderer
  dependency graph without an upstream build; rejected as unverified and a
  potential supply-chain/broken-build risk; (b) disable the optional feature —
  already absent from the default resolved renderer graph; document that
  mitigation; (c) wait for upstream patched release — chosen.
- **Selected solution:** Keep default `tiny-skia` path without the optional
  branch in its resolved graph, avoid adding the optional `iced_wgpu` feature,
  and record D-055 as blocked on upstream; keep audit visibility.
- **Implementation:** None (no dependency change in Wave 21).
- **Tests:** Offline `cargo audit --file Cargo.lock --no-fetch` and
  `cargo deny --offline check` PASSED (exit 0) with the advisory as an allowed
  warning; the online refreshed run at 18:48:46Z also PASSED (exit 0);
  default workspace checks/tests pass without the optional branch.
- **Remaining limitation:** Advisory remains in `Cargo.lock`'s optional graph
  until upstream publishes a patched compatible release; online freshness is
  verified, but no fixed compatible upstream release exists.
- **Final status:** `BLOCKED_EXTERNAL_RESOURCE`.

---

## D-094 — Local ASR/TTS/diarization execution gap; forced alignment absent

- **Original description:** Local ASR/TTS/diarization execution gap: the
  whisper.cpp-compatible runtime spawns a real external binary with bounded
  output, timeout, cancellation and an Arabic-first language choice, but no
  runtime or model ships with the app and word-level forced alignment is
  absent.
- **Root cause:** The engine wrappers existed, but no accuracy-safe forced
  alignment implementation existed; nothing is bundled with the app and the
  desktop does not wire forced alignment.
- **Evidence:** Wave 21 rewrote `crates/forced-alignment/src/lib.rs` with
  language-aware `align`/`align_with`/`align_segments`/
  `paragraphs_from_segments`, Arabic normalization (diacritics, alef variants,
  punctuation), confidence gating and interpolation between measured anchors;
  15 crate tests pass, including Arabic normalization and refusal tests, and
  the real `whisper-cli` Arabic test passes locally with `ggml-base.bin`
  (`real_whisper_cli_aligns_an_arabic_transcript`, 1 passed in ~7 s).
  Fixture `crates/forced-alignment/tests/fixtures/arabic.wav` is 99,884
  bytes, SHA-256 `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`.
  Commit `1892565` wires the CLI `align` subcommand (`<AUDIO> <TRANSCRIPT>
  --language <LANG>`, paired `--whisper-cli`/`--whisper-model` or
  env/PATH discovery, default `<audio stem>.aligned.srt`, keeps transcript
  wording and takes only timings from whisper.cpp, refuses a blank transcript
  before running, exit 0/2; 35 CLI library + 20 end-to-end tests; real local
  smoke with whisper.cpp v1.9.6 + `ggml-base.bin` wrote `aligned.srt` 85 bytes
  SHA-256 `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`).
  No runtime/model ships with the app; the desktop forced-alignment caller was
  added post-Wave-21 in PR #54 (`9f9ba22`, merged `a713925`: `align_with_cancel`,
  `speech::Alignment`/`align_transcript`, insert/replace, English/Arabic
  locale keys); PR #56 (`0233b36`, merged `40a6c1d`) wires local translation
  into the desktop AI panel's Local provider. Existing real whisper test
  `real_whisper_cli_transcribes_speech_into_aligned_words` passes locally.
- **Dependencies:** Desktop wiring (PR #54), user-supplied whisper.cpp
  runtime/model, hosted real-whisper job (PASSES in `arabic-benchmark.yml` on
  GitHub).
- **Alternatives considered:** (a) Naive global word spread across the clip —
  rejected: guesses when recognition is poor; new implementation refuses low
  confidence and interpolates only between measured anchors; (b) bundle a
  model/runtime — rejected: licensing/size and no download in Wave 21;
  (c) wire into desktop — deferred in Wave 21 to keep the diff bounded and
  avoid unverified UI claims, later done in PR #54 (forced alignment) and
  PR #56 (local translation); (d) wire into the CLI — selected in `1892565`
  (local-only subcommand, tested and smoke-verified).
- **Selected solution:** Implement language-aware alignment with Arabic
  normalization and real whisper.cpp proof at library level, wire the CLI
  `align` subcommand (`1892565`), then wire the desktop speech panel (PR #54,
  `a713925`); runtime/model bundling remains open.
- **Implementation:** `crates/forced-alignment/src/lib.rs`,
  `crates/forced-alignment/Cargo.toml`,
  `crates/forced-alignment/tests/real_whisper_arabic.rs`,
  `crates/forced-alignment/tests/fixtures/arabic.wav`, `apps/cli/Cargo.toml`,
  `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`;
  post-Wave-21 desktop wiring in `apps/desktop/src/speech.rs`,
  `apps/desktop/src/app.rs`, `apps/desktop/Cargo.toml` and
  `crates/ui-components/src/locale.rs`.
- **Tests:** 15 forced-alignment crate tests; real whisper Arabic integration
  (strict mode ready; passed locally with whisper.cpp v1.9.6 `ggml-base.bin`,
  and PASSED on hosted runners in the Arabic benchmark workflow at `56ff2d6`,
  `dd30c0a`, `6c9bd4c`, `cd4bfdf` and `1892565`); existing real whisper ASR
  test passed locally and hosted with the same binary/model; CLI 35 library +
  20 end-to-end tests and real local CLI smoke passed at `1892565`;
  post-Wave-21 desktop wiring added in PR #54 (`9f9ba22`, merged `a713925`);
  workspace 2883 passed at PR #56 head `0233b36` (desktop 316).
- **Remaining limitation:** No bundled runtime/model; forced alignment is
  wired into the CLI (`align`, `1892565`) and the desktop speech panel
  (PR #54, `a713925`); hosted real-whisper job now PASSES (30 FLEURS `ar_eg`
  clips, pinned whisper.cpp v1.9.6 + `ggml-base.bin`).
- **Final status:** `PARTIALLY_RESOLVED` (library-level engine, CLI `align`
  and desktop forced-alignment wiring `RESOLVED_VERIFIED`; runtime/model
  bundling unresolved).

---

## Cross-cutting Wave 21 items

### Local translation adapter and local-first translation

- **Original requirement:** Complete local translation using a local
  `llama-completion` runtime and GGUF model without paid/cloud inference, and
  verify actual execution.
- **Root cause / gap before Wave 21:** The repo had no executable local
  translation adapter; translation ran through a cloud or stub provider only.
- **Implementation:** `crates/local-providers/src/translation.rs`
  (`LocalTranslation` trait, `LlamaCompletion` with `discover`, `new`,
  `with_model`, `with_timeout`, `translate_text_cancellable`, 13 tests; 4 KiB
  input, 64 KiB stdout, 8 KiB stderr caps, 120 s timeout, process-group
  cancellation, deterministic flags, strict UTF-8/non-empty output),
  `crates/local-providers/examples/translate_local.rs`,
  `crates/translation-engine/src/lib.rs` (`translate_subtitle_local_first`,
  7 new tests: local-first success preserving timings and blank cues,
  `NotAvailable` fallback only, local operation error never falls back to
  cloud, blank local answer reported as a local error, missing local provider
  uses the cloud, blank-only subtitles call neither provider, and
  empty/missing-target validation matches the cloud function).
- **Evidence:** Unit tests pass; `translate_local` probe with
  `/usr/bin/llama-completion` (version 8681, SHA-256
  `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`) and
  `/tmp/opencode/models/qwen2.5-1.5b-instruct-q4_k_m.gguf` (1,117,320,736
  bytes, SHA-256 `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`)
  returned `مرحبا، صديقي.` for "Hello, my friend." with `ar` in 8 s including
  compilation (~5 s inference). Commit `1892565` wires the CLI `translate`
  subcommand (`<FILE> --to <LANG>`, `-o/--output` default in place, `--format`
  requires `--output`, `--llama-completion`/`--llama-model` overrides and
  env/PATH discovery, `--force`; local `NoCloud` provider only so a missing
  local runtime/model is an explicit usage error and cloud fallback is
  refused; exit 0/2; 35 CLI library + 20 end-to-end tests). Real local CLI
  smoke with `/usr/bin/llama-completion` + Qwen2.5-1.5B-Instruct Q4_K_M
  wrote `translated.srt` 58 bytes SHA-256
  `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`
  (cue `00:00:00,500 --> 00:00:02,000`, `مرحبا، صديقي.`, ~7.4 s). PR #56
  (`0233b36`, merged `40a6c1d`) wires local translation into the desktop AI
  panel: Cloud/Local provider picker, `ai_llama_binary`/`ai_llama_model`
  preferences, `translate_cues_local` via `translate_subtitle_local_first`
  with `CancellableLocal` and `NoCloud` (no cloud fallback), 4096-byte per-cue
  limit, blocking-pool run with independent cancellation, 8 new desktop tests
  (316 desktop, 43 ui-components), 11 English/Arabic locale keys.
- **Alternatives considered:** cloud-first with local fallback — rejected by
  the privacy gate (`LOCAL DATA NEVER LEAVES THIS DEVICE`); bundling a model —
  rejected (size/licensing); wiring desktop UI — deferred in Wave 21, done in
  PR #56; wiring CLI `translate` — selected in `1892565`.
- **Selected solution:** Local-only adapter with explicit `NotAvailable`
  fallback only before a local run starts; `Operation` errors never fall back
  to cloud; library-level exposure plus example; CLI `translate` subcommand
  and desktop AI panel Local provider (PR #56, `40a6c1d`) with no cloud
  provider configured or fallback.
- **Remaining limitation:** Desktop wiring complete (CLI `1892565`, desktop
  PR #56 `40a6c1d`); no model/runtime bundled; no hosted real-model CI (large
  model download/CPU time).
- **Final status:** `RESOLVED_VERIFIED` at library level, CLI `translate` and
  desktop AI panel Local provider; runtime/model not bundled (D-017/D-094
  remain `PARTIALLY_RESOLVED`).

### Forced-alignment engine (standalone)

- **Implementation / tests / limitations:** As in D-094 above.
- **Final status:** `RESOLVED_VERIFIED` at library level and CLI `align`
  (`1892565`) against real whisper.cpp Arabic locally; desktop speech-panel
  wiring in PR #54 (`a713925`); runtime/model bundling `PARTIALLY_RESOLVED`
  (D-094).

### Hosted Whisper/Arabic benchmark workflow

- **Implementation:** `.github/workflows/arabic-benchmark.yml` builds pinned
  whisper.cpp `v1.9.6` (annotated tag object
  `00c1630c14fc8fc187aa4c5ae3975d81ac2e6517`, peeled commit
  `96ec4d9823e9d0211944172da35f9f29134af990`), verifies FLEURS `ar_eg`
  TSV/audio SHA-256 and `ggml-base.bin` SHA-256
  (`60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`),
  runs `real_whisper_arabic` and `real_whisper_integration` under strict
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, evaluates 30 FLEURS clips with
  `evaluate_arabic`, validates with
  `scripts/verify_arabic_benchmark.py` (30 clips; ceilings strict WER ≤0.70,
  normalized WER ≤0.60, normalized CER ≤0.25; dataset/revision/aggregate
  checks; finite rates; per-utterance consistency), writes a job summary and
  uploads report/logs.
- **Evidence:** Local validator passed on both Wave 19 reports
  (`AUDIT/results/fleurs-ar_eg-whisper-cpp-30/{base,tiny}/report.json`) and
  rejected an edited 29-clip report with exit 1; workflow YAML parsed
  locally. The workflow **ran and PASSED on GitHub** at five heads:
  `51992279769` (`56ff2d6`), `51995257163` (`dd30c0a`),
  `51996018626` (`6c9bd4c`), `51998569771` (`cd4bfdf`) and `52005209072`
  (`1892565`, 20:41:48Z, `clips=30 strict_wer=0.5390 normalized_wer=0.4433
  strict_cer=0.1721 normalized_cer=0.1372 language='ar'
  model='ggml-base.bin'`), each completing the pinned build/hash/real-test/
  30-clip evaluation/validation chain. The validator was changed in `dd30c0a`
  to read JSON from stdin (`< arabic-benchmark-report.json`) after SonarCloud
  flagged the direct path argument, and hosted passed again at
  `dd30c0a`/`6c9bd4c`/`cd4bfdf`/`1892565`.
- **Remaining limitation:** Workflow does not use a GPU; only 30 clips/one
  dialect (`ar_eg`).
- **Final status:** `RESOLVED_VERIFIED` for the hosted Arabic benchmark
  workflow (pinned whisper.cpp v1.9.6 + FLEURS `ar_eg` + base model).

### APP-04 / APP-05 and Phase 2.5

See `AUDIT/WAVE21_PHASE25_MATRIX.md` for the full APP-01..APP-06 matrix.
APP-04: application-level dialog focus restoration added at all nine `rfd`
dialog call sites with unit tests; per-platform native dialog focus remains
unverified (`IMPLEMENTED_UNVERIFIED`). APP-05: status-line announcement has no
live-region mechanism in Iced 0.14 and no screen reader/AT-SPI tooling exists
on this host (`BLOCKED_TECHNICAL`, no claim of announcement support).
Phase 2.5 overall remains `PARTIAL`.

### Packaging / release pipeline

See D-019 and D-033. Unsigned Linux `.deb` build/validation added and proven
locally (`PARTIALLY_RESOLVED`); hosted release dry runs were dispatched
(`51992493492` at `56ff2d6`, `51995270477` at `dd30c0a`, `51996055721` at
`6c9bd4c`, `51998580954` at `cd4bfdf`): every Linux build job (including
`scripts/build_linux_deb.sh`) succeeded and uploaded `subtitle-edit-linux-deb`;
`51996055721` lifted the aarch64 Apple runner block and reached aggregate
validation, exposing the SIGPIPE `.deb` content-check bug fixed in `cd4bfdf`;
patched dry run `51998580954` completed **success** 6/6 (all four builds,
`sbom`, `release` validation 19:49:49Z). Signing, Windows and macOS installers
absent; publication/tag remains blocked on explicit owner approval
(`BLOCKED_EXTERNAL_AUTHORIZATION`).
