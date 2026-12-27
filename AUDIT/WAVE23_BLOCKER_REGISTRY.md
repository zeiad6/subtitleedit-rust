# Wave 23 Blocker Resolution Registry

- Audit date: 2026-12-27 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust`
- Historical Wave 22 registry: `AUDIT/WAVE22_BLOCKER_REGISTRY.md` (tracked file
  left unchanged); earlier Wave 20/21 audits are also unchanged
- Pre-Wave-23 `main` base: `ffb4540` (PR #61 closeout)
- Code / merge HEAD covered: `main@bf910d3` (PR #62 merge, 2026-12-27T08:14:50Z)
- Closeout documentation branch: `docs/wave23-closeout`
- Hosted evidence baseline: see `AUDIT/WAVE23_FINAL_REPORT.md` §2 (PR #62 head
  CI `52079135314` 11/11, Arabic `52079135265` PASS; `main@bf910d3` CI
  `52079992364`, Arabic `52079992401`, Security `52080091451`, Fuzz
  `52080098531`, Release dry run `52080105051`)
- Status vocabulary: `RESOLVED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`,
  `PARTIALLY_RESOLVED`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
  `BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`,
  `NEEDS_REVIEW`

Wave 22 registry rows remain the historical record. This registry records the
Wave 23 status of every blocker that Wave 23 touched or re-checked, plus new
residual items found in Wave 23 and the cross-cutting verification notes.

## Summary table

| ID | Blocker (short) | Wave 23 status | One-line evidence / limit |
| --- | --- | --- | --- |
| D-015 | Upstream Google Lens credential in upstream C# repo | `BLOCKED_EXTERNAL_RESOURCE` | Rust history/tree clean; hosted Security `gitleaks` passed on `main@bf910d3`; rotation is the upstream owner's action; nothing suppressed |
| D-017 | Local OCR/ASR/TTS execution not fully wired | `PARTIALLY_RESOLVED` | Unchanged by Wave 23: alignment and local translation wiring from PR #54/#56 remain in the tree; local runtimes/models are not bundled; OCR/TTS/diarization gaps remain |
| D-018 | Desktop panels/transport; hardware audibility residual | `RESOLVED_VERIFIED` panels; audibility `BLOCKED_EXTERNAL_RESOURCE` | Media panel restyled with real still frame, waveform and timeline in the release capture (`desktop-shell-media.png`); no `/dev/snd` on host, so audible output is not claimed |
| D-019 | No code-signed artifacts | `PARTIALLY_RESOLVED`; signing `BLOCKED_EXTERNAL_AUTHORIZATION` | Wave 22 unsigned installers unchanged; Wave 23 touched no packaging scripts; hosted tagless Release dry run on `main@bf910d3` re-validated the artifacts; certificates remain owner-held |
| D-022 | Windows/macOS desktop behaviour unmeasured | `PARTIALLY_RESOLVED` | Hosted Linux `desktop` CI re-captured the shell on Xvfb after the redesign; interactive Windows/macOS GUI still NOT VERIFIED |
| D-023 | iced scroll latency / Slint alternative unmeasured | `BLOCKED_TECHNICAL` | No latency harness or GPU measurement; `UI_FRAMEWORK_DECISION.md` stays PROVISIONAL; Wave 23 claims no latency improvement |
| D-024 | Paid-provider calls and GPU inference untested | `BLOCKED_EXTERNAL_AUTHORIZATION` / `BLOCKED_EXTERNAL_RESOURCE` | No paid inference or GPU run; Wave 23 made no dependency or provider change |
| D-030 | `ttf-parser 0.25.1` unmaintained (RUSTSEC-2026-0192) | `BLOCKED_EXTERNAL_RESOURCE` | Hosted `audit`/`deny` on `main@bf910d3`; no fixed upstream release; no dependency change in Wave 23 (`Cargo.lock` unchanged) |
| D-032 | SonarCloud external quality check | `PARTIAL` | Cancelled/failed on PR #62 head `7ebca61` (external, not required — no green claim); not part of required checks |
| D-033 | Release publication on a version tag incl. `SHA256SUMS` and provenance | `BLOCKED_EXTERNAL_AUTHORIZATION` | Tagless dry run on `main@bf910d3` green; `Attest build provenance` and `Publish GitHub release` SKIPPED; `git tag -l` and `gh release list` empty |
| D-055 | `lru 0.16.4` unsound (RUSTSEC-2026-0253) | `BLOCKED_EXTERNAL_RESOURCE` | Hosted `audit`/`deny` passed with allowed warning; no patched release; no dependency bypass |
| D-094 | Local ASR/TTS/diarization runtime/model gap | `PARTIALLY_RESOLVED` | Unchanged by Wave 23; hosted Arabic benchmark re-run on `main@bf910d3`; runtimes/models still not bundled |
| APP-05 | Screen-reader support | `BLOCKED_TECHNICAL` | Iced 0.14 has no live-region/AccessKit mechanism; documented in `docs/design/DESIGN_SYSTEM.md` §8; no announcement claim |
| D-105 | macOS Finder double-click document open not handled | `OPEN` | Unchanged; positional `FILE` / `SUBTITLE_RUST_OPEN_FILE` work; documented in `packaging/README.md` |

## D-015 — Upstream Google Lens credential in the upstream C# repository

- **Status:** `BLOCKED_EXTERNAL_RESOURCE` (unchanged ownership).
- **Wave 23 evidence:** no secret or credential file was read, edited or
  committed; hosted Security `gitleaks` passed on `main@bf910d3` (see
  `WAVE23_FINAL_REPORT.md` §2). `.gitleaks.toml` gained no suppression.
- **Remaining action:** upstream C# repository owner rotates/revokes the
  credential.

## D-017 / D-094 — Local OCR/ASR/TTS/alignment/translation execution gap

- **Status:** `PARTIALLY_RESOLVED`.
- **Wave 23 note:** no runtime/model work was done; the desktop speech panel
  (forced alignment) and AI panel Local provider (local translation) were only
  restyled on the shared tokens, with message/key sets verified identical to the
  previous panels. Hosted Arabic ASR benchmark was re-run on `main@bf910d3`.
- **Remaining limitation:** local whisper/llama/piper/Tesseract runtimes and
  models are still not bundled or auto-downloaded; OCR/TTS/diarization desktop
  gaps and alignment/translation quality limits remain.

## D-018 — Desktop panels and hardware audibility

- **Status:** panels `RESOLVED_VERIFIED`; hardware audibility
  `BLOCKED_EXTERNAL_RESOURCE`.
- **Wave 23 evidence:** release-build captures in `docs/screenshots/` show the
  restyled media panel with a real still frame, waveform and timeline
  (`desktop-shell-media.png`); existing playback/transport tests remain in the
  2891-test local gate. No `/dev/snd` on this host.
- **Remaining limitation:** audible output on real hardware is not claimed.

## D-019 / D-033 — Installers, signing and tag-gated release

- **Status:** D-019 `PARTIALLY_RESOLVED` (signing
  `BLOCKED_EXTERNAL_AUTHORIZATION`); D-033
  `BLOCKED_EXTERNAL_AUTHORIZATION`.
- **Wave 23 changes:** none to packaging or release workflows; Wave 23 changed
  no dependency (`Cargo.lock` unchanged) and made no tag/release/publication.
  Wordmark PNGs that packaging consumes were re-rendered (centered 680×240
  viewBox, 1020×360), and the hosted tagless Release dry run on `main@bf910d3`
  re-built and re-validated the installers with those assets.
- **Remaining limits:** unsigned installers (`NotSigned`), no
  Authenticode/Developer ID/notarization, `.rpm` not installed on an RPM distro,
  AppImage not shipped, Finder document open unsupported (D-105); tag-gated
  publish/attestation path never executed.

## D-022 — Windows/macOS desktop behaviour unmeasured

- **Status:** `PARTIALLY_RESOLVED`.
- **Wave 23 evidence:** hosted CI `desktop` job on Ubuntu starts the redesigned
  release shell on `Xvfb :99` (1280×820), opens the Arabic/English fixture and
  uploads `desktop-shell-screenshots`; Windows and macOS jobs compile and test
  the workspace (including the new theme tests) but do not open a GUI session.
- **Remaining limitation:** interactive Windows/macOS GUI behaviour remains
  NOT VERIFIED.

## D-023 / D-024 — Unmeasured framework latency and paid/GPU inference

- **Status:** `BLOCKED_TECHNICAL` (D-023); `BLOCKED_EXTERNAL_AUTHORIZATION` /
  `BLOCKED_EXTERNAL_RESOURCE` (D-024).
- **Wave 23 note:** motion scope is documented in
  `docs/design/DESIGN_SYSTEM.md` §8 and ADR-W23-04: state/hover/focus
  transitions only; no time-based animation is claimed or faked because the
  active iced 0.14 feature set has no enabled transition layer and adding one
  would need a measured dependency/repaint decision. No latency, GPU or paid
  provider claim is made.

## APP-05 — Screen-reader support

- **Status:** `BLOCKED_TECHNICAL`.
- **Wave 23 note:** focus ring and keyboard targets remain; iced 0.14 lacks
  live-region/AccessKit, and no screen reader/AT-SPI exists on this host. No
  announcement or screen-reader verification is claimed; documented in
  `docs/design/DESIGN_SYSTEM.md` §8.

## D-105 — macOS Finder double-click document opening

- **Status:** `OPEN` (unchanged).
- **Wave 23 note:** no Apple-event/FFI change; opening via positional `FILE` or
  `SUBTITLE_RUST_OPEN_FILE` remains the supported path.

## New Wave 23 residual items

| ID | Item | Status | Evidence / limit |
| --- | --- | --- | --- |
| W23-L1 | Time-based UI motion (transitions/animations) | `BLOCKED_TECHNICAL` (documented scope) | Active iced 0.14 feature set has no enabled transition layer; no animation dependency added; state/hover/focus transitions implemented; documented in ADR-W23-04 / DESIGN_SYSTEM §8 |
| W23-L2 | Screen-reader live regions | `BLOCKED_TECHNICAL` (APP-05) | Same constraint as APP-05; no claim |
| W23-L3 | Skill candidates not installable/extractable | `PARTIALLY_RESOLVED` | `anthropics/skills frontend-design` and `github/awesome-copilot create-readme` skipped as byte-identical to already-installed global skills; `readme-blueprint-generator` rejected as Copilot-specific; skipped in `docs/design/SKILLS_INVENTORY.md` |
| W23-L4 | Interactive Windows/macOS GUI rendering of the redesign | `NOT_VERIFIED` | Hosted Linux Xvfb captures are real release-build evidence; Windows/macOS GUI rendering unmeasured (D-022) |
