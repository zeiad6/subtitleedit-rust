# Wave 23 — Final Master Execution Report

- Date: 2026-12-27 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust` (owner `zeiad6`)
- Checkout: `/root/Downloads/subtitleedit-rust`
- `main` / `origin/main`: `bf910d35bf2bdaa4298f8f0ff0d3323e67f18858` — merge commit
  of PR #62, 2026-12-27T08:14:50Z
- Pre-Wave-23 `main` base: `ffb4540` (PR #61 closeout, Wave 22 final docs)
- Wave 23 merged PR:
  - #62 `bf910d35bf2bdaa4298f8f0ff0d3323e67f18858` — desktop visual design,
    UX, branding/docs and demo overhaul (branch `feat/visual-design-ux-overhaul`,
    head `7ebca61020b4015a30959be8a2345b2c0eb1c235`, 58 files, +10568/−644,
    merged 2026-12-27T08:14:50Z)
  - Closeout documentation PR on branch `docs/wave23-closeout` (this report,
    blocker registry and continuity updates); its own CI is not part of the
    evidence snapshot below.
- Historical Wave 22 and earlier audit documents (`AUDIT/WAVE22_*.md`,
  `AUDIT/WAVE21_*.md`, Wave 20 audits) are preserved unchanged. Wave 23
  companion records: `AUDIT/WAVE23_BLOCKER_REGISTRY.md`,
  `AUDIT/CURRENT_STATE.md`, `AUDIT/INTEGRATION_STATE.md`,
  `AUDIT/SESSION_CONTINUITY.md`, `AUDIT/ENGINEERING_DECISIONS.md`
  (ADR-W23-01..07), `AUDIT/DEFECT_REGISTER.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/AGENT_EXECUTION_LOG.md`, `AUDIT/AGENT_TASK_REGISTRY.md`,
  `docs/design/DESIGN_SYSTEM.md`, `docs/design/SKILLS_INVENTORY.md`,
  `docs/screenshots/README.md`, `docs/media/README.md`, `README.md`,
  `docs/USER_GUIDE.md`, `CHANGELOG.md`.

Status vocabulary: `RESOLVED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`,
`PARTIALLY_RESOLVED`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
`BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`,
`NEEDS_REVIEW`.
Test / CI vocabulary: `PASSED`, `FAILED`, `CANCELLED`, `SKIPPED`, `NOT_RUN`.

## 1. Headline status

| Mission task | Status | Evidence / limit |
| --- | --- | --- |
| Desktop visual system and redesign across all panels | `RESOLVED_VERIFIED` | `apps/desktop/src/theme.rs` (`DARK`/`LIGHT` tokens, geometry constants, reusable styles, `danger_text`, WCAG 2.1 AA contrast unit tests); menu bar, toolbar, grid header, editor, checks callout, status bar and all seven side panels restyled on shared tokens at 380 px; docs in `docs/design/DESIGN_SYSTEM.md`. Local gate 2891 passed; hosted Linux `desktop` job re-captured the redesigned shell on Xvfb. Interactive Windows/macOS GUI rendering remains unmeasured (D-022). |
| Grid readability and Arabic/RTL refinement | `RESOLVED_VERIFIED` | Structured `# / Start / End / Dur / Text` header cells with fixed column widths (`COL_NUMBER_W=46`, `COL_TIME_W=102`, `COL_DURATION_W=58`) on the existing `app::ROW_HEIGHT=28`, LTR timecode cells, per-row text direction; new `grid.col_duration`/`grid.col_text` en+ar keys (675 IDs per catalogue, key parity tests). Real captures: `desktop-shell-bilingual*.png`, `desktop-shell-arabic-ui.png`. |
| Branding and README/docs engineering | `RESOLVED_VERIFIED` | Wordmark masters use a centered 680×240 viewBox, rendered 1020×360 with `rsvg-convert` preference (`render-icons.sh`); README rebuilt with `## Demo` section, badges, hero wordmark `<picture>`, installer matrix, measured limits; `docs/USER_GUIDE.md` updated for Wave 23; 42 relative links checked, 0 broken; CHANGELOG Wave 23 entry. |
| Skills evaluation and project-scoped installation | `RESOLVED_VERIFIED` for install/audit/discovery; duplicates/Copilot-only candidates documented as skipped | Five skills under `.agents/skills/` (23 files, 411K) + `skills-lock.json` (5 entries, version 2): `hueyexe/frontend-agent-skills` (`ui-visual-composition`, `ux-usability-foundations`, `ux-writing-content-design`, `accessibility-inclusive-design` @ `2841c079…`, MIT) and `emilkowalski/skills` (`emil-design-eng` @ `3ee2f065…`, MIT); Markdown-only, no scripts/hooks/symlinks; `npx skills list -a opencode` lists all five; inventory in `docs/design/SKILLS_INVENTORY.md`. Skipped: `anthropics/skills/frontend-design` and `github/awesome-copilot/create-readme` (byte-identical to installed global skills), `readme-blueprint-generator` (Copilot-only). |
| Real screenshots for all implemented panels | `RESOLVED_VERIFIED` | 11 real unedited 1280×820 8-bit sRGB release-build captures in `docs/screenshots/` (default shell with menu/toolbar + grid + editor, light theme, checks warning, Arabic UI, media/video, OCR, AI Local, workspace, speech, batch, preferences) with recipe, bytes and SHA-256 in `docs/screenshots/README.md`; historical `desktop-shell-1000-rows.png` preserved. |
| Animated demo with static poster | `RESOLVED_VERIFIED` | Silent 14.2 s walkthrough in `docs/media/`: GIF 249,337 B (960×615, 14 frames, 14.2 s), MP4 279,223 B (h264 yuv420p 1280×820 12 fps, 170 frames, 14.166667 s), WebM 245,609 B (vp9, 170 frames, 14.166 s), poster 140,662 B (3.4 s, Checks warning OCR-confirmed); timeline, ffprobe/gifsicle evidence and hashes in `docs/media/README.md`; capture scripts in `scripts/`. |
| Purposeful motion | `BLOCKED_TECHNICAL` (documented scope) | Active iced 0.14 feature set has no enabled transition/animation layer; state/hover/focus transitions implemented, no time-based motion claimed or faked, no animation dependency added (ADR-W23-04, DESIGN_SYSTEM §8, W23-L1). |
| Screenshot/demo capture automation | `RESOLVED_VERIFIED` | `scripts/capture_desktop_screenshots.sh` (clean per-session HOME/config under `/tmp/se-shots`, preferences only for AI/Arabic sessions) and `scripts/capture_desktop_demo.sh`; `xdotool mousemove` without `--sync` fixes a ~16 s stall (error memory `c22b54b5…`); scratch cleaned on exit. |
| All GitHub Actions workflows green on final `main` | see §2 | CI `52079992364`, Arabic `52079992401`, Security `52080091451`, Fuzz `52080098531`, tagless Release dry run `52080105051` all on `main@bf910d3`. |
| Release publication / version tag / signing | `BLOCKED_EXTERNAL_AUTHORIZATION` (D-033, D-019) | No tag (`git tag -l` empty), no GitHub Release; dry run skips `Attest build provenance` and `Publish GitHub release` by design; installers remain unsigned. |
| Residual capability gaps (bundled ASR/TTS/translation runtime, hardware audio, screen readers, real Windows/macOS GUI, paid providers/GPU, `.rpm` on RPM distro, Finder document open) | `PARTIALLY_RESOLVED` / `BLOCKED_EXTERNAL_RESOURCE` / `BLOCKED_TECHNICAL` / `IMPLEMENTED_UNVERIFIED` | Listed in §6 and `AUDIT/WAVE23_BLOCKER_REGISTRY.md`; no claim without evidence. |
| Continuity docs, handoff, error memory | `RESOLVED_VERIFIED` | This report, `AUDIT/WAVE23_BLOCKER_REGISTRY.md`, updated continuity files, handoff (untracked, atomic update with backup), error DB 444 rows with five Wave 23 entries verified by SELECT. |

## 2. Repository and hosted CI baseline

### 2.1 PR #62 head (`7ebca61`) — pre-merge

| Workflow | Run ID | Result | Notes |
| --- | --- | --- | --- |
| CI | `52079135314` | `PASSED` 11/11 | benchmark 08:07:10–08:08:15; check ubuntu 08:06:59–08:07:37; check windows 08:06:54–08:08:24; clippy ubuntu 08:06:59–08:07:35; clippy windows 08:06:54–08:08:09; desktop 08:06:59–08:09:31 (`desktop-shell-screenshots` artifact ID 17963284528, 233,991 B, 2 PNGs 1280×820 8-bit sRGB, sha256 `e4c5c406…` / `4767e001…`); fmt 08:06:59–08:07:16; macos 08:06:57–08:13:13; media-ocr 08:07:09–08:08:52; test ubuntu 08:07:00–08:08:15; test windows 08:06:54–08:09:08 |
| Arabic ASR benchmark | `52079135265` | `PASSED` 1/1 | arabic-benchmark 08:06:59–08:10:41; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'`; validator `PASS` |
| SonarCloud external check | — | `CANCELLED`/failed (external, not required) | D-032; no green claim |

### 2.2 Merged `main@bf910d3` — final verification

| Workflow | Run ID | Result | Notes |
| --- | --- | --- | --- |
| CI (push) | `52079992364` | `PASSED` 11/11 | benchmark 08:14:58–08:15:54; check ubuntu 08:15:00–08:15:38; check windows 08:14:55–08:16:05; clippy ubuntu 08:15:08–08:15:44; clippy windows 08:14:55–08:16:16; desktop 08:15:00–08:18:09 (`desktop-shell-screenshots` artifact ID 17963224649, 233,991 B); fmt 08:14:59–08:15:15; macos 08:14:56–08:21:34; media-ocr 08:15:00–08:16:46; test ubuntu 08:15:07–08:16:17; test windows 08:14:55–08:17:15 |
| Arabic ASR benchmark (push) | `52079992401` | `PASSED` 1/1 | 08:14:58–08:17:25; same fixture/model: `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 model='ggml-base.bin'`; validator `PASS` |
| Security (dispatch) | `52080091451` | `PASSED` 5/5 | sbom 08:15:49–08:16:09; audit 08:15:50–08:16:11; codeql 08:15:49–08:31:47; gitleaks 08:15:49–08:15:59; deny 08:15:50–08:16:09 |
| Fuzz (dispatch) | `52080098531` | `PASSED` 1/1 | fuzz-smoke 08:15:52–08:21:03 |
| Release (dispatch, `dry_run=true`, tagless) | `52080105051` | `PASSED` 6/6 | build (x86_64-pc-windows-msvc) 08:15:52–08:19:44; build (x86_64-apple-darwin) 08:15:54–08:24:20; build (aarch64-apple-darwin) 08:15:52–08:19:05; build (x86_64-unknown-linux-gnu) 08:15:57–08:19:32; sbom 08:24:41–08:25:01; release 08:25:18–08:25:45 (Attest build provenance / Publish GitHub release `SKIPPED` by design; `release-validation` artifact ID 17964288368, 99,023,459 B) |

Release job steps: `Attest build provenance` and `Publish GitHub release`
are `SKIPPED` by design in a dry run; no tag or release exists.

### 2.3 Release dry-run artifact validation (`main@bf910d3`)

- `release-validation` artifact ID `17964288368` (99,023,459 B) uploaded by
  the `release` job of run `52080105051`; `release` job 08:25:18–08:25:45Z.
- Hosted validation log (`Validate release artifacts` step, 08:25:38Z):
  38 `: OK` checksum entries (9 deliverables + 29 SBOMs — 27 crates plus
  `subtitle-edit-cli` and `subtitle-edit-desktop`), the 9 expected deliverable
  size checks, version checks (`Release CLI/desktop version matches: 0.1.0`,
  `.deb version matches: 0.1.0`, `.deb binaries report 0.1.0`) and
  `✓ All checksums verified` / `✓ All artifact validation passed`.
- Downloaded the artifact locally on 2026-12-27 (extracted 39 files, 101,349,485
  bytes): `sha256sum -c SHA256SUMS` exit 0 with **38/38 OK** and zero
  mismatches; hosted `: OK` names identical to local `SHA256SUMS` names
  (`diff` empty); `SHA256SUMS` sha256
  `b538195b13b41c0732bbbeb557d01e76171df444a5632b74de2a07a0fa946eac`.
  Deliverable sizes match the hosted size checks: Linux `tar.gz` 14,040,369 B
  (`83954f7a5a027544…`), `.deb` 10,439,444 B (`f5f11b347344b734…`), `.rpm`
  10,445,553 B (`a84ea1f09099574f…`), Windows `.zip` 11,216,558 B
  (`1d67a8d08b4d9818…`), `setup.exe` 8,198,501 B (`fd66075de6a759aa…`), macOS
  arm64 `.tar.gz` 10,325,291 B (`83b5abfb34ee7471…`) / `.dmg` 11,266,730 B
  (`0ab7213a67fdc677…`), macOS x64 `.tar.gz` 10,934,270 B
  (`c4a8bd286fe120c5…`) / `.dmg` 12,401,018 B (`c5a3ef47a8fb5007…`).

## 3. Local gate (final committed diff at `7ebca61`)

| Gate | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace --locked --no-fail-fast` | `PASSED` — 68 suites, 2891 passed, 0 failed, 0 ignored, exit 0 | `/tmp/opencode/wave23-tests.log`; desktop crate 324 passed including new theme WCAG tests; ui-components 43 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | `PASSED` — exit 0, 0 errors | `/tmp/opencode/clippy-workspace-final.log` |
| `cargo fmt --all -- --check` | `PASSED` — exit 0 | — |
| `git diff --check` | `PASSED` — exit 0 | — |
| `bash -n` on both capture scripts | `PASSED` | — |
| Relative markdown links | `PASSED` — 42 checked, 0 broken across README, USER_GUIDE, design/media/screenshot READMEs, BRAND.md | Python link check |
| Screenshot integrity | `PASSED` — 11/11 PNGs 1280×820 8-bit sRGB; per-file bytes/SHA-256 in `docs/screenshots/README.md`; fixture 868 B sha256 `ce1da6c9…` | `identify`, `sha256sum` |
| Demo integrity | `PASSED` — GIF 14 frames 14.2 s; MP4/WebM 170 frames ≈14.167 s at 12 fps; poster from 3.4 s frame | `ffprobe`, `gifsicle`, `identify` in `docs/media/README.md` |
| Dependency/resolution | no dependency change — `Cargo.lock` identical between `ffb4540` and `7ebca61` | `git diff ffb4540 7ebca61 -- Cargo.lock` empty |
| Error memory | 444 rows; five Wave 23 rows SELECT-verified (`f7b457e0…`, `79fd917d…`, `0705d217…`, `cc7339f7…`, `c22b54b5…`) | `sqlite3 errors.db` |

## 4. What Wave 23 delivered

### 4.1 Design system (`apps/desktop/src/theme.rs`, 713 lines)

- `DARK`/`LIGHT` `Tokens` built on the brand palette: dark canvas `#071522`,
  surface `#0B1F33`, surface-alt `#102A43`, teal accent `#14B8A6`, amber
  `#F59E0B`, primary text `#F1F5F9`; light surface `#FFFFFF` / surface-alt
  `#F8FAFC` with navy text `#0B1F33`; all soft/on-accent variants defined. Contrast-tuned `text_subtle` (`#8FA6BB` dark,
  `#566679` light) and `danger_text()` (dark `#F37272`, light `#B91C1C`).
- Spatial and geometry tokens: `SPACE_XS=4`, `SPACE_SM=6`, `SPACE_MD=10`,
  `RADIUS_SM=4`, `RADIUS_MD=6`, `RADIUS_PILL=10`, `COL_NUMBER_W=46`,
  `COL_TIME_W=102`, `COL_DURATION_W=58`, `SIDE_PANEL_W=380`; the grid row
  height stays `app::ROW_HEIGHT=28`.
- Style helpers used across the shell: `menu_bar`, `strip_bar`, `panel`,
  `subpanel`, `grid_header`, `status_bar`, `pill`, `pill_accent`,
  `pill_warning`, `btn_primary`, `btn_secondary`, `btn_ghost`, `btn_active`,
  `btn_danger`, `btn_warning`, `btn_error_row`, `grid_row`, `input`,
  `divider_style`, `callout_danger`, `callout_warning`, `pick_list_style`,
  `checkbox_style`, plus `build_theme`, `tokens`, `is_dark`, `mix`,
  `luminance`, `contrast_ratio`.
- Unit tests assert WCAG 2.1 AA contrast (≥ 4.5:1) for text, muted, subtle,
  danger/`danger_text`, accent, warning and on-accent pairs on canvas/surface/
  alt in both themes (desktop crate 324 tests).

### 4.2 Shell, grid and panels

- Menu bar, toolbar strips, status bar, grid header, row states (selected,
  error) and editor use the shared tokens and spacing.
- Grid header built from fixed-width cells for `#`, `Start`, `End`, `Dur`,
  `Text`; timecode cells stay LTR and row text shapes per language. New locale
  keys `grid.col_number`, `grid.col_duration`, `grid.col_text` exist in both
  English and Arabic (675 message IDs per catalogue, key-set parity tests).
- All seven side panels (`media_panel`, `ocr_panel`, `ai_panel`,
  `workspace_panel`, `speech_panel`, `batch_panel`, `preferences_panel`) use
  `SIDE_PANEL_W=380`, `padding(10)`, size-14 header + `btn_ghost` close,
  `btn_primary` main action, `btn_secondary` supporting actions, `btn_ghost`
  dismiss/cancel, `btn_danger` destructive actions, `callout_danger` errors,
  `callout_warning` warnings (remote-endpoint AI disclosure), `subpanel`
  previews/empty states, themed inputs/pick lists/checkboxes. AI panel action
  rows split: `Translate document` + `Translate selected`; `Save AI settings` +
  `Cancel`. Message/localization key sets verified identical to the previous
  panels.

### 4.3 Skills

- Installed project-scoped with `npx --yes skills add … -p -a opencode -y
  --no-telemetry --no-gitignore`; `.agents/skills/` (23 Markdown files, 411K)
  and `skills-lock.json` (5 entries, version 2) committed.
- Audited candidates in `/tmp/opencode/skill-audit`: license, size, SHA-256,
  Markdown-only/scripts/hooks. Snyk/Socket signals recorded: `hueyexe` source
  Low/0, `emil-design-eng` Medium reviewed Markdown-only.
- Skipped duplicates/rejections:
  - `anthropics/skills --skill frontend-design` (Apache-2.0, 9,390 B, sha256
    `d9197063…`) byte-identical to global
    `/root/.agents/skills/frontend-design/SKILL.md`.
  - `github/awesome-copilot --skill create-readme` (MIT, 1,331 B, sha256
    `a93f9161…`) byte-identical to global
    `/root/.agents/skills/create-readme/SKILL.md`.
  - `readme-blueprint-generator` rejected as Copilot-specific (`.github/copilot/`
    tree absent).
- Discoverability: `npx --yes skills list -a opencode` lists all five.
  Inventory: `docs/design/SKILLS_INVENTORY.md`.

### 4.4 Screenshots, demo, docs and branding

- `docs/screenshots/` — 11 real unedited 1280×820 8-bit sRGB captures from the
  release binary over Xvfb: `desktop-shell-bilingual.png` 117,763 B,
  `desktop-shell-bilingual-light.png` 117,129 B,
  `desktop-shell-bilingual-checks.png` 133,529 B,
  `desktop-shell-arabic-ui.png` 108,158 B, `desktop-shell-media.png` 116,559 B,
  `desktop-shell-ocr.png` 125,508 B, `desktop-shell-ai-local.png` 155,867 B,
  `desktop-shell-workspace.png` 123,831 B, `desktop-shell-speech.png` 157,779 B,
  `desktop-shell-batch.png` 122,044 B, `desktop-shell-preferences.png` 158,091 B;
  historical `desktop-shell-1000-rows.png` untouched; fixture
  `fixture-bilingual.srt` 868 B sha256 `ce1da6c9…`.
- `docs/media/` — silent walkthrough from the release binary: GIF 249,337 B
  sha256 `ec8572a3…` (960×615, 14 frames, 14.2 s); MP4 279,223 B sha256
  `6534de08…` (h264 yuv420p 1280×820 12 fps, 170 frames, 14.166667 s); WebM
  245,609 B sha256 `247ee302…` (vp9, 170 frames, 14.166 s); poster 140,662 B
  sha256 `3195f0c2…` (3.4 s frame, Checks warning, OCR-confirmed). Timeline:
  dark default → row 2 selected → Checks warning → AI Local panel
  (`Selection: cue 2`) → light theme + row 1 → dark theme + row 1.
- `scripts/capture_desktop_screenshots.sh` and
  `scripts/capture_desktop_demo.sh` reproduce both; fixed `/tmp/se-shots`
  scratch (cleaned on exit) keeps the status-bar path stable; `xdotool
  mousemove` no longer passes `--sync` (it stalled ~16 s on repeated
  coordinates; error memory `c22b54b5…`).
- `docs/design/DESIGN_SYSTEM.md` (tokens, panels, grid/BiDi rules, waveform
  colours, motion constraints); `docs/media/README.md`,
  `docs/screenshots/README.md`; README product page with `## Demo` poster +
  GIF/MP4/WebM links; `docs/USER_GUIDE.md` Wave 23 status, table, 675 IDs and
  links; `CHANGELOG.md` Wave 23 entry; wordmark SVGs/PNGs re-rendered
  (centered 680×240 viewBox, 1020×360, `rsvg-convert` preferred with
  ImageMagick fallback) and `assets/branding/BRAND.md` updated.

### 4.5 Commit hygiene

- PR #62 commit `7ebca61` contains 58 files, +10568/−644; staged list verified
  free of `.opencode/state/`, `@agent-templates`, `SubtitleEdit` (preserved
  untracked). No tag, no release, no force-push, no history rewrite, no secret
  exposure, no test disabled, no dependency change.

## 5. New error-memory entries (Wave 23)

| ID | Signature (short) | Root cause / fix |
| --- | --- | --- |
| `f7b457e0-ca74-4a4f-861e-7849c4891d57` | `[SKILLS_NO_MATCHING_SKILLS] npx skills add <repo> -s a,b,c,d` | The `-s`/`--skill` flag accepted only one skill per call or the comma list did not match; installed per skill / per package as documented in `SKILLS_INVENTORY.md` |
| `79fd917d-8b79-4a8f-b4fa-0cb98abc78d4` | `error[E0255]`: `pick_list`/`checkbox` defined multiple times | New `theme::pick_list`/`theme::checkbox` collided with iced widget imports; renamed helpers to `pick_list_style`/`checkbox_style` |
| `0705d217-cd34-4310-9286-eeca68b6c422` | `cargo build --release -p subtitle-edit-desktop` killed at 900 s shell timeout | Thin-LTO link exceeded foreground cap; run release builds in background with `CARGO_TARGET_DIR=/tmp/opencode/w13-integration-target` |
| `cc7339f7-ea5e-4eb8-9e3b-c97db61fd08d` | `[SKILLS_UNKNOWN_OPTION] Unknown option: --no-telemetry` | Installed skills CLI version lacks `--no-telemetry`; dropped the flag and used `--no-gitignore` |
| `c22b54b5-d6f4-4427-86b5-1bec1225555e` | `xdotool mousemove --sync` hangs ~16 s when the pointer is already at the target | `--sync` waits for a motion event that never fires; dropped `--sync` from `click()` in both capture scripts |

## 6. Blockers and limits

Full rows in `AUDIT/WAVE23_BLOCKER_REGISTRY.md`. Key carry-overs
re-verified in Wave 23:

- **D-033** tag/publication `BLOCKED_EXTERNAL_AUTHORIZATION` — no tag/release;
  tagless dry run green; publishing path never executed.
- **D-019** signing/notarization `BLOCKED_EXTERNAL_AUTHORIZATION` — installers
  stay unsigned (`NotSigned`); no certificate was available or invented.
- **D-015** upstream credential rotation `BLOCKED_EXTERNAL_RESOURCE` — Rust
  history/tree clean, hosted gitleaks green, no suppression added.
- **D-017 / D-094** `PARTIALLY_RESOLVED` — local ASR/TTS/alignment/translation
  runtimes/models not bundled; Wave 23 did not change that wiring.
- **D-030 / D-055** `BLOCKED_EXTERNAL_RESOURCE` — audit/deny green with allowed
  upstream warnings; no dependency change.
- **D-032** `PARTIAL` — SonarCloud external check cancelled/failed on PR #62
  head; not required; no green claim.
- **D-105** `OPEN` — macOS Finder document open unsupported.
- **APP-05 / W23-L1 / W23-L2** `BLOCKED_TECHNICAL` — no screen-reader live
  regions and no time-based animation layer in active iced 0.14; no claim.
- **D-018** hardware audibility `BLOCKED_EXTERNAL_RESOURCE` — no `/dev/snd`.
- **D-022** `PARTIALLY_RESOLVED` — interactive Windows/macOS GUI unmeasured;
  Linux Xvfb captures are real release-build evidence.
- **D-023 / D-024** — no scroll-latency/Slint measurement, no GPU/paid
  inference.
- **W23-L4** `NOT_VERIFIED` — Windows/macOS GUI rendering of the redesign.

## 7. Release decision

- No version tag, GitHub Release, publication, provenance attestation or
  signing claim was made; `git tag -l` is empty and `gh release list` is empty.
- Final `main@bf910d3` hosted verification: CI, Arabic benchmark, Security,
  Fuzz and tagless Release dry run are recorded in §2.2; the dry run uploading
  release artifacts is evidence only, not a published release. Publication
  remains blocked on explicit owner authorization (D-033).

## 8. Next actions (owner-gated)

1. **Authorize the release** (`v0.1.0` tag push) when ready (D-033); after
   authorization verify `Attest build provenance` and `Publish GitHub release`
   and compare published SHA-256 values with the dry-run `SHA256SUMS`.
2. **Provide signing identities** (Windows Authenticode, Apple Developer ID +
   notarization) if signed installers are wanted (D-019).
3. **Real-host GUI smoke tests** for the redesigned shell on physical Windows
   and macOS desktops and on an RPM-based Linux distro (D-022, W23-L4).
4. **Decide local runtime/model distribution** for ASR/TTS/alignment/
   translation (D-017/D-094).
5. **Rotate the upstream Google Lens credential** in the upstream C# repo
   (D-015).
6. Consider an approved safe bridge/FFI exception for macOS Finder document
   opening (D-105), and revisit motion/screen-reader support if iced gains the
   required layers or a measured dependency decision is approved (APP-05,
   W23-L1).
7. Revisit D-030/D-055 when upstream fixed releases appear.
8. Keep monitoring hosted `main` runs after future commits; record any new
   failure in error memory and continuity docs.
