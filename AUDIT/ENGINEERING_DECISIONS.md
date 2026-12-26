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
  out). Both failures were recorded in error memory; total 415 rows.
- **Consequences:** local supply-chain evidence is present and reproducible;
  online freshness, hosted Security workflow, push/PR and all hosted runs
  remain blocked by the network outage until connectivity returns.
