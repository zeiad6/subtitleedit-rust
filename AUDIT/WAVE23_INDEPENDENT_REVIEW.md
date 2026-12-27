# Wave 23 — Independent Final Review

- Date: 2026-12-27 (UTC)
- Repository: `zeiad6/subtitleedit-rust`, checkout `/root/Downloads/subtitleedit-rust`
- Reviewed state: `main` / `origin/main` at
  `9b4dc9297ac859fbc123a6b638657374c9fb891c` (Wave 23 product merge
  `bf910d35bf2bdaa4298f8f0ff0d3323e67f18858`, PR #62 head
  `7ebca61020b4015a30959be8a2345b2c0eb1c235`)
- Reviewer: independent read-only child session
  `ses_d49150d6cffezhXr15VSSvp8i7`, model
  `opencode/nemotron-3.5-super-vl-free` (free OpenCode model, cost
  `[0,0,0]` verified from the live model catalogue; no paid provider, no
  Kimi/Moonshot, no GLM/Zhipu).
- Follow-up verification: same reviewer session after the README correction.
- Coordinator: main session (implementation owner, not the reviewer).

## Verdict

- Initial: **APPROVE_WITH_FIXES** — no Critical, Major or Minor findings; one
  Nit (README benchmark cross-reference).
- Final after fix: **APPROVE** — Nit closed; "Wave 23 review stands as
  reported."

## Findings

| Severity | Finding | Resolution |
| --- | --- | --- |
| Critical | None | — |
| Major | None | — |
| Minor | None | — |
| Nit | `README.md` cited `AUDIT/BENCHMARK_RESULTS.md` for the Arabic ASR WER figures, while that file states ASR accuracy is "NOT MEASURED on this build" and the measured values live in `AUDIT/ASR_BENCHMARKS.md` / `AUDIT/ASR_ENGINE_EVALUATION.md` | Corrected in this follow-up branch: README now cites `AUDIT/ASR_BENCHMARKS.md` and `AUDIT/ASR_ENGINE_EVALUATION.md`. Same reviewer re-read the lines and confirmed both files exist and contain `44.3316%` (base) and `57.0220%` (tiny). Recorded as D-106 in `AUDIT/DEFECT_REGISTER.md`. |

## Claims independently verified from code and artefacts

| Claim | Evidence inspected | Result |
| --- | --- | --- |
| Locale parity: 675 IDs per English/Arabic catalogue | `crates/ui-components/src/locale.rs` — 675 `cat.insert(` / `MessageId::new(` entries per catalogue | Verified |
| Five project-scoped skills match lockfile | `.agents/skills/` contains exactly the five directories; `skills-lock.json` has 5 entries, version 2; `docs/design/SKILLS_INVENTORY.md` matches | Verified |
| All seven side panels restyled at 380 px | `theme.rs:34` `SIDE_PANEL_W = 380.0`; seven `.width(Length::Fixed(theme::SIDE_PANEL_W))` sites in `apps/desktop/src/app.rs`; seven panel toggles | Verified |
| Screenshots are 1280×820 8-bit sRGB | `identify` over all 12 PNGs in `docs/screenshots/`; bytes match `docs/screenshots/README.md` | Verified |
| Screenshot/demo hashes and media dimensions | `docs/screenshots/README.md`, `docs/media/README.md`, `identify` | Verified per records |
| README relative targets exist and badges use real workflows | 17 spot-checked targets present; `.github/workflows/ci.yml` and `security.yml` exist | Verified |
| Arabic ASR values 44.33% / 57.02% | `AUDIT/ASR_BENCHMARKS.md`, `AUDIT/ASR_ENGINE_EVALUATION.md`, hosted Arabic CI records | Verified |
| Honest limitations: iced 0.14 motion and screen-reader gaps, unsigned installers, no tag/release, unbundled local AI | `DESIGN_SYSTEM.md` §8, `app.rs`, `WAVE23_FINAL_REPORT.md` §6, README limitations | Verified; no overstatement found |
| Workspace has 27 crates; theme module wired | `ls crates/ \| wc -l` = 27; `main.rs` adds `mod theme;` | Verified |
| RTL implementation is real code, not a docs claim | `crates/ui-components/src/rtl.rs`; `direction()` / `aligns_right` / `logical_index_at` used across grid and panels in `app.rs` | Verified |
| Local gate figures | `AUDIT/WAVE23_FINAL_REPORT.md` §3 (2891 passed, clippy/fmt clean, `Cargo.lock` unchanged vs `ffb4540`) | Accepted from recorded evidence; not re-run by reviewer |

## Reviewer limitation and supplementary checks

- The reviewer model had no image-input support and could not open the PNGs
  directly. All visual-quality judgments (hierarchy, typography, contrast,
  Arabic shaping/RTL appearance, absence of overflow) therefore rest on the
  documented capture method, file dimensions/hashes, the CI desktop artifact,
  and direct inspection of the UI source — not on the reviewer's own eyes. This
  limitation remains recorded; no visual claim is attributed to the reviewer
  beyond what it could inspect.
- Coordinator supplementary evidence for the committed captures:
  `tesseract` 5 (`ara`, `eng`) OCR of `desktop-shell-workspace.png`,
  `desktop-shell-arabic-ui.png`, `desktop-shell-ai-local.png` and
  `desktop-shell-preferences.png` extracts real rendered menu, toolbar, grid
  header, timecodes and bilingual cue text; the Arabic UI capture places cue 8
  at the top with timecodes still LTR, matching the documented RTL layout.
  This is supporting evidence only, not a substitute for human visual review.
- README relative link scan after the fix: 33 targets checked, 0 missing;
  `git diff --check` clean.

## Scope limits of this review

- No application behaviour changed in the review follow-up: beyond the README
  citation correction, the only source change is a test-only determinism fix
  in `apps/desktop/src/media.rs` (D-107, `#[cfg(test)]` module) after the
  PR #64 head `8dfe13e` `media-ocr` failure; `Cargo.lock`, production
  application code, assets, skills and workflow files are unchanged from
  `main@9b4dc92`.
- Existing external blockers remain as recorded in
  `AUDIT/WAVE23_BLOCKER_REGISTRY.md` (D-033 publication, D-019 signing,
  D-017/D-094 local runtimes, APP-05/W23-L1/W23-L2 iced limits, D-018 hardware
  audio, D-022/W23-L4 Windows/macOS interactive GUI, D-032 SonarCloud,
  D-105 Finder open). This review does not change their status.
- Hosted CI for the follow-up branch is recorded in the "Hosted verification"
  section below and the final merged-commit push runs in the session handoff
  (`.opencode/state/handoff.md`); the green runs listed in
  `AUDIT/WAVE23_FINAL_REPORT.md` §2 remain the code-head evidence for
  `bf910d3`.

## Hosted verification

- **Follow-up PR #64 head `7690641`** (`docs/wave23-independent-review`):
  CI `52091992962` **PASSED 11/11** (10:02:39–10:09:50Z; `test`, `check`
  ubuntu + windows, `fmt`, `clippy` ubuntu + windows, `desktop`, `macos`,
  `media-ocr`, `benchmark`), Arabic ASR benchmark `52091992966` **PASSED**
  (10:02:39–10:06:17Z).
- **PR #64 head `8dfe13e`** (review record): CI `52097563862` **FAILED** —
  10 of 11 jobs passed; `media-ocr` failed in the desktop crate with
  `media::tests::the_playback_transport_feeds_decoded_audio_to_its_sink`
  panicking at `apps/desktop/src/media.rs:853` (`assertion failed:
  sink.written_count() > 0`; 323 passed, 1 failed); Arabic `52097563801`
  PASSED. Root cause: a pre-existing test race (logged as D-107) — the test
  waited for `written_count() > 0`, called `player.stop()`, then asserted
  `written_count() > 0` again; `stop()` asynchronously dispatches
  `EngineCommand::Stop` → `reset_sinks()` → `FakeAudioSink::reset()` →
  `clear()`, zeroing the counter. Fixed test-only in
  `apps/desktop/src/media.rs`: verify nonzero written samples before stop,
  then `wait_for(|| sink.written_count() == 0)` after stop. No production
  code changed. Error memory: `59faf7aa-…` (`test-race`).
- **Dispatched on `main@9b4dc92` while the follow-up was prepared:**
  Security `52090943986` **PASSED 5/5** (sbom, deny, audit, gitleaks, codeql;
  09:53:20–10:08:07Z); Fuzz `52090950110` **PASSED** (fuzz-smoke;
  09:53:23–09:58:43Z); tagless Release dry run `52090955512` **FAILED as
  run** — `build (x86_64-unknown-linux-gnu)`, `build (x86_64-apple-darwin)`
  and `build (x86_64-pc-windows-msvc)` succeeded, but
  `build (aarch64-apple-darwin)` was **cancelled** after ~15 min with
  check-run annotations "The job was not acquired by Runner of type hosted
  even after multiple attempts" and "Due to capacity constraints, jobs
  targeting macOS arm64 runners may experience longer queue times"; `sbom`
  and `release` were skipped. No build or test failed; this is GitHub-hosted
  runner capacity, logged in error memory (`7598e3aa-…`, `ci-infra`), and a
  tagless dry run was re-dispatched on the merged HEAD (result in
  `.opencode/state/handoff.md`).
- **Final merged HEAD:** push runs (CI, Arabic) and the re-dispatched
  tagless Release dry run are tracked in `.opencode/state/handoff.md`
  (uncommitted state record); this file lists only runs observed before the
  branch was merged.
