# Final Completion Report — 2026-12-27

Mission: **Final Product Completion & Upstream Competitive Parity** on
`zeiad6/subtitleedit-rust` (Rust Edition, version 0.1.0), compared with the
read-only C# Subtitle Edit tree at `/root/Downloads/Subtitle`.

**Final mission status: `PARTIALLY_COMPLETED`.**

The mission closed the two concrete gaps that were absent from the Rust tree
and safe to close without weakening product invariants — the spell-check
engine and the `seconv lint` parity surface — and verified them with real
tests and hosted CI. The larger gaps (desktop spell-check UI, spell-check
internals, `seconv` option breadth, AI engine long tail, accessibility,
bundled runtimes/models) and the carried external blockers remain open and
are documented with allowed statuses in `AUDIT/FINAL_RELEASE_READINESS.md`
and `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`. No claim in this report is
based on an unexecuted check, a second-model review, or a publication that
did not happen.

## 1. Repository state at handover

| Item | State |
|---|---|
| Repository | <https://github.com/zeiad6/subtitleedit-rust> |
| Branch | `main`, linear history, no force-push/reset/rewrite |
| Baseline | `f3a336e1649f8703af32f15205c230b547bf7ff7` (Wave 24 closeout) |
| Closure code commits | `cd7443f` (spell-check crate, CLI `lint` + `spellcheck`), `8f50469` (Windows-only `needless_return`), `a01e3ea` (XML nesting bound + test) |
| Final documentation commits | `114197f` (`test(desktop): raise media wait_for timeout to 20s`, D-109); `7bccae2` (`docs(audit): record final completion mission evidence and parity` — seven `FINAL_*` records + living docs); a follow-up documentation commit records the `7bccae2` hosted run IDs |
| Remote | `origin/main` matches local `main` |
| Pull requests / tags / releases | 0 open PRs; 0 tags (`git tag -l` empty); 0 releases (`gh release list` empty) |
| Workspace | 28 library crates + `apps/cli` + `apps/desktop`; version 0.1.0; MIT; `unsafe_code = "forbid"` |
| Untracked, preserved | `.opencode/state/`, `@agent-templates`, `SubtitleEdit` (untouched) |
| Upstream C# reference | `/root/Downloads/Subtitle` never modified; its 5 pre-existing dirty lines date from 2026-12-11 |
| Secrets | none added; local gitleaks at `7bccae2` scanned 547 commits (~22.14 MB) with no leaks; hosted Security run `52182576503` (5/5) on `7bccae2` succeeded |
| Paid/cloud services | none called by this mission |

## 2. Deliverables

Seven final-mission records under `AUDIT/`:

1. `AUDIT/FINAL_COMPLETION_BASELINE.md` — identity, hosted baseline runs,
   local baseline evidence, gap inventory, host tools, model orchestration,
   invariants, closure changes.
2. `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` — 49 rows (FP-001..FP-095) with
   Feature ID, upstream feature/source, Rust implementation, state, behavior
   parity, tests, gap, priority, complexity, assigned agent and acceptance
   test. States: 11 `PARITY_VERIFIED`, 2 `BETTER_THAN_UPSTREAM_VERIFIED`,
   29 `PARTIAL_PARITY`, 6 `MISSING`, 1 `BLOCKED`; 0
   `IMPLEMENTED_UNVERIFIED`, 0 `UPSTREAM_BEHAVIOR_UNCLEAR`.
3. `AUDIT/FINAL_COMPLETION_REPORT.md` — this file.
4. `AUDIT/FINAL_COMPETITIVE_SCORECARD.md` — 18 domains scored 0–5 with
   measured upstream surface, verified strengths, verified gaps and evidence.
   Highest scores (4): format interchange, lint, offline privacy/security,
   engineering evidence. Largest gaps: desktop UI breadth, AI engine long
   tail, spell-check UI, CLI option breadth, accessibility, bundled models.
5. `AUDIT/FINAL_TEST_EVIDENCE.md` — local gate runs 1/2/3, per-package test
   breakdown, real-tool/skip accounting, static/supply-chain gates, hosted
   run IDs and conclusions.
6. `AUDIT/FINAL_SECURITY_REVIEW.md` — verdict, secrets/hygiene, offline gate
   evidence, XML parser bounds (SR-01 fixed in `a01e3ea`), `IspellBackend`
   process controls, CLI input handling, audit/deny table, limits.
7. `AUDIT/FINAL_RELEASE_READINESS.md` — gate table, blockers with allowed
   statuses, tagless dry-run evidence, release criteria.

Living documents updated:

- `AUDIT/DEFECT_REGISTER.md` — D-108 (desktop spell-check UI absent,
  Medium OPEN), D-109 (`wait_for` 5 s→20 s test-only fix, Low FIXED), D-110
  (spell-check parity gaps, Medium OPEN), D-111 (local yanked-crate check
  NOT VERIFIED, Low), D-112 (CLI subset of `seconv`, Medium OPEN).
- `AUDIT/FEATURE_PARITY.md` — format count reconciled to 418 of 429 with the
  11 remaining identifiers explained; spell-check rows point to the new crate
  and tests; gaps reference D-108/D-110/D-112.
- `AUDIT/AGENT_TASK_REGISTRY.md` — final table FC-01..FC-17 with the required
  eight columns and only the allowed final statuses; historical wave tables
  kept unchanged.
- `AUDIT/CURRENT_STATE.md` — final completion section inserted after the
  title; earlier snapshots kept.
- `AUDIT/DEPENDENCY_REVIEW.md` — dated addendum (§9): 28 crates, new
  `unicode-normalization 0.1.26`/`tinyvec`, audit/deny state, D-111.
- `AUDIT/RELEASE_READINESS.md` — final completion snapshot inserted at the
  top; historical sections kept.
- `README.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md` — lint/spellcheck
  commands and crate, 28-crate count, final records links, honest gaps.

Historical snapshots (`AUDIT/FINAL_ENGINEERING_REPORT.md` from 2026-12-13,
`AUDIT/WAVE21_*`..`WAVE24_*`) were not overwritten.

## 3. Model orchestration and assignment

- **Primary agent / coordinator:** `opencode/deepseek-v4.1-flash-free`
  (provider `opencode`). All analysis, implementation, test runs and
  documentation were executed and verified directly by this agent.
- **Delegation attempts:** `subagent` calls with `haiku`/`sonnet` model
  overrides failed at the provider layer; one `explore` subagent call
  completed, then a follow-up failed with "Free usage limit reached". No
  second-model implementation or independent review was obtained.
- **Consequence (recorded as a limitation, not a pass):** every claim in the
  `FINAL_*` records is backed by a local command or a hosted GitHub Actions
  run; the missing independent review is listed under limitations below and
  in `AUDIT/FINAL_COMPLETION_BASELINE.md` §5.
- **Task ownership:** the per-task table in `AUDIT/AGENT_TASK_REGISTRY.md`
  (FC-01..FC-17) assigns every task to the coordinator, names owned files,
  dependencies, allowed status, evidence and reviewer (direct verification
  or hosted CI, `—` where blocked/not implemented). FC-13 (independent
  second-model review) is `BLOCKED_EXTERNAL_RESOURCE`; FC-06 (desktop
  spell-check UI) is `NOT_IMPLEMENTED`; FC-07 (spell-check internals) is
  `PARTIALLY_COMPLETED`; FC-14..FC-17 carry the external/technical blockers.

## 4. What was built and verified

### 4.1 New `spellcheck` crate (28th library crate)

- Package `spellcheck`, `publish = false`, `crates/spellcheck`:
  - `checker.rs` — C# `SpellChecker` rules: token splitting, skip rules
    (numbers, URLs, e-mail, hashtags, tags), names, user words/phrases,
    removed words, sentence-start capitalization, abbreviations, configurable
    English `in'` rule, `find_misspelled_words`, `is_word_correct*`,
    `get_suggestions_batch`.
  - `dictionary.rs` + `xml.rs` — `<lang>_se.xml` accepted/removed words,
    name lists (`<two>_names.xml`, `<culture>_names.xml`, `names.xml`),
    abbreviation lists, user-dictionary add/remove with XML edits that keep
    unknown nodes and comments; hand-written iterative parser with 8 MiB file
    cap, 64-level nesting bound (`XmlError::TooDeep`), no DTD or external
    entity expansion, bounded entity decoding.
  - `double.rs` — duplicate word and duplicate line helpers.
  - `backend.rs` — local external dictionary backend over the ispell `-a`
    pipe protocol for `enchant-2`, `hunspell` or `aspell`: argv only (no
    shell), `DICPATH` for the dictionary folder, 30 s timeout, Unix process
    group kill, 4 MiB stdout / 8 KiB stderr caps, max 10 suggestions, rejects
    empty/newline words; missing tool or list is a typed error.
  - 28 unit tests. No network I/O; no dictionary data bundled.
- `crates/subtitle-formats/src/text.rs` gained the public
  `remove_html_tags(input, also_ssa_tags)` wrapper shared with the linter.

### 4.2 CLI `lint` (upstream `seconv lint` parity)

- `apps/cli/src/lint.rs` reproduces the C# rule set, messages (including
  signed negative duration and `{x:0}` half-away-from-zero rounding), rule
  order, UTF-16 length after HTML removal, JSON shape
  (`totalFiles`/`cleanFiles`/`totalIssues`/`files[...]`), wildcard
  expansion, case-insensitive dedupe and exit codes (0 clean, 1 issues or
  load error, 2 usage). Fixed `GeneralSettings` defaults 43 chars / 2 lines /
  1000–8000 ms / 24 ms; no `--settings` overlay (D-112).
- 13 unit + 5 integration tests.

### 4.3 CLI `spellcheck` (new local-only verb)

- `apps/cli/src/spell_check.rs`: `--language` required, `--dictionary-folder`,
  `--spell-binary`, `--treat-in-apostrophe-as-ing`, `--json`; exit 0 clean,
  1 findings, 2 error (missing tool, dictionary, list, unmatched pattern, or
  unreadable file). Reports misspellings with paragraph number, word, index
  and capped suggestions; duplicate helpers are library-only.
- 2 unit + 5 integration tests (fake ispell backend).
- CLI now has 12 subcommands and 23 long flags (baseline: 10 and 20).

### 4.4 Fixes found during verification

- `8f50469`: Windows-only clippy `needless_return` in the `#[cfg(windows)]`
  wildcard branch that Linux-local clippy could not see; found by hosted CI
  run `52178100488`, fixed, Windows clippy green on `a01e3ea`. Rule stored in
  error memory (`platform-cfg-clippy`).
- `a01e3ea`: XML list nesting bound (`MAX_DEPTH = 64`) from self-review
  (SR-01) with a boundary test.
- `apps/desktop/src/media.rs`: test helper `wait_for` 5 s → 20 s (D-109,
  test-only, commit `114197f`; the first full-suite rerun hit the 5 s
  timeout under load, isolated passes 3/3, fix verified with 328 desktop
  tests and the full workspace run).

## 5. Verification summary

- **Local final tree:** fmt, `git diff --check`, `cargo check --workspace
  --all-targets`, clippy `-D warnings`, rustdoc `-D warnings` all exit 0;
  workspace tests **2948 passed / 0 failed / 0 ignored** across 70 result
  lines (40 test suites with tests + 30 doc-test suites with 0 tests);
  `cargo audit` exit 0 with 5 allowed warnings and a local yanked-crate
  timeout (D-111); `cargo deny check` exit 0 (`advisories ok, bans ok,
  licenses ok, sources ok`); gitleaks at `a01e3ea` (545 commits) and
  `7bccae2` (547 commits, ~22.14 MB): no leaks, exit 0.
- **Hosted on baseline `f3a336e`:** CI `52136327393` 11/11, Arabic
  `52136327420`, Security `52136371187` 5/5, Fuzz `52136378195`, tagless
  Release `52136385095` 6/6 — all success.
- **Hosted on `a01e3ea`:** CI `52179214717` **11/11 success**; Arabic ASR
  benchmark `52179214715` success. Earlier `cd7443f` CI `52178100488` had the
  Windows clippy failure fixed in `8f50469`; runs on `8f50469` were
  superseded/cancelled and are not used as evidence.
- **Hosted on the final documentation commit `7bccae2`:** CI `52182560142`
  **11/11 success**; Arabic ASR benchmark `52182560065` success; Security
  `52182576503` **5/5 success** (`gitleaks`, `audit`, `deny`, `codeql`,
  `sbom`); Fuzz `52182587709` success; tagless Release dry run `52182603301`
  **6/6 success** (4 builds, `sbom`, `release`). The Security `audit` job log
  shows 1,695 advisories, 514 dependencies, 5 allowed warnings and no
  yanked-crate timeout error (D-111 compensating check). A follow-up
  documentation commit records these IDs and triggers CI/Arabic on its own
  push; those final run IDs are in the handover
  (`AUDIT/FINAL_TEST_EVIDENCE.md` §6.3, `AUDIT/FINAL_RELEASE_READINESS.md` §5).
- **Real-tool caveats:** `real_whisper_*` tests took the documented skip
  branch on this host (no `whisper-cli`/model); Tesseract, ffmpeg/ffprobe and
  espeak-ng were really exercised; `piper`, audible output, cloud/GPU
  inference and interactive Windows/macOS GUI were not run or claimed.

## 6. Completion status by area

| Area | Status | Evidence / reason |
|---|---|---|
| Spell-check engine library (`crates/spellcheck`) | COMPLETED_VERIFIED | 28 tests; commit `cd7443f` + `a01e3ea`; `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` FP-020..FP-023 |
| Lint CLI parity (`apps/cli lint`) | COMPLETED_VERIFIED | 13 unit + 5 integration tests; commit `cd7443f` + `8f50469` |
| Local spell-check CLI verb | COMPLETED_VERIFIED | 2 unit + 5 integration tests; commit `cd7443f` |
| Format registry reconciliation | COMPLETED_VERIFIED | 418/429 identifiers, 11 remaining explained; capability matrix 2 passed |
| XML list parser hardening | COMPLETED_VERIFIED | `a01e3ea`; depth test; security review SR-01 |
| Desktop media test stabilization | COMPLETED_VERIFIED | D-109; desktop 328 passed; full workspace 2948 passed |
| Hosted CI/Arabic/Security/Fuzz/Release dry run on final commit | COMPLETED_VERIFIED | `7bccae2`: CI `52182560142` 11/11, Arabic `52182560065`, Security `52182576503` 5/5, Fuzz `52182587709`, tagless Release `52182603301` 6/6 — all success; follow-up docs commit CI IDs in handover |
| Audit, matrix, scorecard, living docs | COMPLETED_VERIFIED | 7 `FINAL_*` files; D-108..D-112; task registry FC-01..FC-17 |
| Spell-check internals parity (change-all rewrite, UseAlways, NoBreakAfterList, Voikko, UTF-16 indices) | PARTIALLY_COMPLETED | D-110; FP-020..FP-023 `PARTIAL_PARITY` |
| CLI `seconv` breadth and `--settings` overlay | PARTIALLY_COMPLETED | D-112; 12 subcommands / 23 long flags vs 10 / 121 options (131 `ShowParameter` entries) |
| Desktop spell-check window / manager / undo / UseAlways | NOT_IMPLEMENTED | D-108; FP-025 `MISSING` |
| Release tag and publication (D-033) | BLOCKED_EXTERNAL_AUTHORIZATION | Owner-held authorization; `git tag -l` and `gh release list` empty |
| Code signing / notarization (D-019) | BLOCKED_EXTERNAL_AUTHORIZATION | Certificates/credentials not available to the mission |
| Independent second-model review | BLOCKED_EXTERNAL_RESOURCE | Subagent provider errors / free usage limit; baseline §5 |
| Upstream C# credential rotation (D-015) | BLOCKED_EXTERNAL_RESOURCE | Outside this repository (upstream action) |
| Audible audio verification (D-018) | BLOCKED_EXTERNAL_RESOURCE | No audio device on host |
| `ttf-parser 0.25.1` (D-030), `lru 0.16.4` (D-055) advisories | BLOCKED_EXTERNAL_RESOURCE | No fixed upstream release; tracked and allowed in `deny.toml`/audit config |
| Local yanked-crate audit query (D-111) | IMPLEMENTED_UNVERIFIED | Local registry timeout; hosted Security workflow is the check |
| Windows/macOS interactive GUI (D-022), macOS Finder open (D-105) | BLOCKED_TECHNICAL | Linux Xvfb/headless host; `unsafe_code = "forbid"` for Apple events |
| Scroll latency/Slint (D-023), paid/GPU inference (D-024) | BLOCKED_TECHNICAL | Not reproducible/authorized on this host |
| Screen-reader live regions / motion (APP-05, W23-L1/L2) | BLOCKED_TECHNICAL | iced 0.14 lacks AccessKit support |
| Format long tail, AI engine long tail, UI breadth, accessibility, models | PARTIALLY_COMPLETED | Matrix rows `PARTIAL_PARITY` / `MISSING`; scorecard rows |

## 7. Limitations and honest gaps

- **Not full upstream parity.** The C# application has a much larger desktop
  window set, 27 translation engines, ~35 STT identifiers, 17 OCR engines
  and 34 TTS engines; the Rust tree keeps its verified core and documented
  gaps (scorecard rows 2–16).
- **Spell-check UI absent.** The engine and CLI exist, but no desktop window,
  manager, per-word undo or UseAlways persistence (D-108). Internals gaps in
  D-110 are real: no C# `SpellCheckManager` change-all rewrite, no
  `<lang>_UseAlways.xml` load, no `NoBreakAfterList`, no bundled dictionaries,
  no Voikko or in-process Hunspell, and Unicode scalar indices instead of
  UTF-16 code units.
- **No dictionary data bundled.** The user supplies `--dictionary-folder`
  (for example the C# `Dictionaries/` folder) or their own files; a missing
  backend, dictionary or list is exit 2, never a silent pass.
- **CLI is a subset.** 12 subcommands and 23 long flags versus `seconv`'s
  10 subcommands and 121 options/flags; no `--settings` overlay (D-112).
- **No independent review.** The provider-layer failures are recorded; the
  review is direct self-verification against executable gates.
- **Local yanked-crate check unverified** (D-111); the hosted Security
  workflow compensates and its result is recorded in
  `AUDIT/FINAL_TEST_EVIDENCE.md`.
- **Pre-existing external blockers** (D-033, D-019, D-015, D-018, D-030,
  D-055, D-023, D-024, D-105, D-022, APP-05, D-032) are unchanged.
- **No fabricated proof:** no screenshots, benchmarks, signing, release or
  paid-service claims are made; skipped real-tool tests are named as skipped
  in `AUDIT/FINAL_TEST_EVIDENCE.md` §4.

## 8. Invariants kept

- Offline mode stays on by default; loopback exemption intact; no new HTTP
  client or network dependency; no local→cloud fallback added.
- No telemetry SDK or endpoint; source grep recorded.
- Arabic catalogue and UI untouched in this mission; `ui-components` 43 tests
  pass.
- IBM Plex fonts, ZeideSoft branding, iced desktop shell and virtualized grid
  untouched.
- No secrets added; no history rewrite/force-push/reset; no tag, release, or
  artifact upload; no paid service or model download called.
- Historical `AUDIT/` documents preserved; untracked `.opencode/state/`,
  `@agent-templates`, `SubtitleEdit` preserved; C# reference tree untouched.

## 9. Why the final status is `PARTIALLY_COMPLETED`

The mission's own closure deliverables are complete and verified: the
spell-check crate, the `lint` and `spellcheck` CLI verbs, the XML parser
hardening, the regression-test fix, the seven `FINAL_*` records, the updated
living docs/task registry, local gates and hosted CI on the code commit. It
is not `COMPLETED_VERIFIED` because the mission's scope explicitly included
competitive parity with the C# product, and verified gaps remain: no
desktop spell-check UI or full spell-check internals (D-108, D-110), a CLI
subset (D-112), the wider desktop/AI/accessibility long tail, and
owner-authorized release/signing (D-033, D-019) plus the carried
external/technical blockers. It is not `BLOCKED_*` because the work that
could be done and verified without external authorization was completed and
evidenced.

## 10. Mission follow-on — UI/UX, toolchain and secure auto-updates (2026-12-29 … 2026-12-31)

Mission: "ZEIDEXSOFT SUBTITLE EDIT — COMPLETE PRODUCT ENGINEERING, UI/UX
TRANSFORMATION, TOOLCHAIN MODERNIZATION & SECURE AUTO-UPDATES", base
`main@22ce4df`. This section is the 2026-12-31 snapshot; the command surface
was expanded on 2027-01-01 (ten menus / 66 commands, §11).

### 10.1 What was added and verified locally

- **Command surface:** `apps/desktop/src/commands.rs` (35 commands in 5
  categories) plus a five-menu bar with dropdowns and a searchable command
  palette in `app.rs`; labels/keywords in EN and AR (locale now 788 identical
  keys, 113 added). 4 registry tests, palette/menu/key tests in `app.rs`,
  screenshots `menu-view`, `command-palette`, `command-palette-filtered`,
  `arabic-palette`.
- **Secure updater:** `crates/updater` (no network I/O; Ed25519 signature over
  exact payload bytes, HTTPS-only artifact policy, SHA-256 + exact size
  checks, semver/channel/platform selection, bounded parsing, staged install
  and rollback primitives, package-managed path refusal) with 15 unit tests;
  the desktop **Update center** panel (offline-safe default; explicit check,
  download, manual rollback, progress state) with shell tests and the
  `desktop-shell-update-center.png` capture; the release workflow pins Rust
  1.100.0 and adds an ephemeral-key signed-manifest dry-run step; the local
  `release_dryrun` example passes (2042-byte envelope, 4 targets, tamper and
  wrong-anchor rejection).
- **Desktop spell-check panel:** `apps/desktop/src/spell.rs` helpers (5 tests)
  over the existing `spellcheck` crate, panel state and handlers in `app.rs`,
  preferences persistence (`preferences.rs`), screenshot
  `desktop-shell-spellcheck.png` (empty configuration; no live scan run).
  D-108 moves from `MISSING` to `PARTIAL`; D-113 (substring change-all) and
  D-114 (English-only helper errors) are recorded.
- **Supply chain:** `cargo update -p zbus --precise 5.19.2` resolves
  RUSTSEC-2026-0740/-0741 (zbus 5.19.2, zbus_macros 5.19.2, zvariant 5.15.2,
  zvariant_utils 4.2.1); stale `RUSTSEC-2026-0724` ignore removed from
  `deny.toml`; `cargo deny check` and `cargo audit` exit 0 (5 pre-existing
  allowed warnings), `gitleaks git` clean.
- **Gates:** `cargo test --workspace --locked --no-fail-fast` **2990 passed,
  0 failed, 0 ignored** (72 result lines; desktop 355, updater 15); fmt,
  check, clippy `-D warnings`, rustdoc `-D warnings` exit 0. Release build of
  the desktop took 947 s (binary 33,724,704 bytes); 17 Xvfb 1280×820
  screenshots (11 recaptured + 6 new) were inspected and hashed in
  `docs/screenshots/README.md`. Evidence: `AUDIT/FINAL_TEST_EVIDENCE.md` §8,
  `AUDIT/PERFORMANCE_FINAL.md`.
- **Docs:** `AUDIT/COMPETITIVE_FEATURE_MATRIX.md`,
  `AUDIT/TOOLCHAIN_EVALUATION.md`, `AUDIT/UPDATE_SECURITY_REVIEW.md`,
  `docs/engineering/UPDATE_SYSTEM.md`, `docs/engineering/INSTALLED_SKILLS.md`,
  `README.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md`, and updates to the defect
  register, feature parity, security review, test evidence and task registry.

### 10.2 Remaining gaps and status

- `PARTIALLY_COMPLETED`. Post-mission remediation on 2026-12-31 fixed
  D-113/D-114/D-115 in code, D-116 with a pre-`main`-failure residual, and
  D-117 to `PARTIAL` (expiry/rotation metadata implemented; no pinned
  production feed/trust anchor or automated rotation adoption). Remaining:
  D-117 pinned production anchor/feed and rotation workflow, D-108/D-110
  (spell-check parity), D-112 (CLI subset), and carried blockers D-015,
  D-018, D-030, D-055, D-105, D-022, APP-05, D-032.
- Not claimed: live signed-feed download/stage/relaunch in a real GUI session,
  Windows/macOS rename/spawn semantics, real dictionary scan, audio playback,
  OCR/AI/speech runs, GPU rendering, screen-reader output, independent
  second-model review, tag/release/signing (D-033/D-019).
- Hosted runs on mission commit `d1f36ab` all succeeded on 2026-12-31: CI
  `52870483397` (11/11), Arabic ASR `52870483426` (1/1), Security
  `52870503191` (5/5), Fuzz `52870511110` (1/1), tagless Release dry run
  `52870519156` attempt 2 (6/6 including the signed-manifest dry-run step;
  attempt 1 lost the macOS arm64 build job to runner capacity and was
  rerun, publish/attest skipped by design) — `AUDIT/FINAL_TEST_EVIDENCE.md`
  §9. `git tag -l` and `gh release list` remain empty.
- Hosted runs on the follow-up commit `78b3b2e` all succeeded on 2026-12-31:
  CI `52884008076` 11/11 (including macOS and Windows test jobs), Arabic ASR
  `52884007981` 1/1, Security `52884018574` 5/5, Fuzz `52884025524` 1/1 and
  tagless Release dry run `52884033424` 6/6 with the signed-manifest dry-run
  step succeeded. The first follow-up commit `fd4023f` had CI run
  `52882720611` fail 9/11 because a new test used `/bin/true`, fixed in
  `78b3b2e` — `AUDIT/FINAL_TEST_EVIDENCE.md` §10.4.

## 11. Continuation — ten-menu / 66-command command surface (2027-01-01, base `aa67b99`)

- **Baseline:** `aa67b99ed0cc52f00b0b979a47b05498cb09988a` (`main` =
  `origin/main`), release-hardening complete and pushed. Untracked
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit` preserved.
- **Command registry:** `apps/desktop/src/commands.rs` now holds **66
  commands in 10 categories** in menu order File, Edit, Subtitle, Video,
  Audio, Tools, AI, View, Window, Help. All 35 prior IDs are preserved; the
  31 new entries resolve only to existing `Message` handlers in `app.rs`
  (timing apply/shift, spell scan, playback/preview, keyframe sweep, OCR,
  ASR/align/TTS, sync/drift, translation, panel dismissal, update check,
  undo/redo). No placeholder or dead command was added.
- **Availability and locale:** `DesktopApp::command_available` gates commands
  by shell state (recovery list, undo/redo, selected cue, paragraph count,
  busy flags, media/audio/result presence, offline mode);
  `menu_bar()` renders all ten menus and disables unavailable entries, the
  palette hides them. EN+AR catalogues both carry **870 identical keys**
  (five menu headings and 31 command labels added).
- **Tests:** 6 registry tests and new/updated `app.rs` tests for availability,
  EN/AR label coverage, independent menu toggling, Subtitle timing commands,
  direct-loop handlers and palette ordering. Full local gates and hosted
  results on the commit are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §12.
- **UI evidence:** release desktop binary rebuilt; screenshot capture script
  recalibrated for the ten-menu bar and all captures retaken, adding
  `desktop-shell-menu-subtitle.png` and `desktop-shell-menu-audio.png`
  (`docs/screenshots/README.md`).
- **Docs:** `README.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md`, living audit
  records updated; history kept as dated snapshots.
- **Residual gaps:** D-108/D-110 spell-check parity (per-word undo/UseAlways,
  ChangeAll rewrite, UseAlways XML, NoBreakAfterList, bundled dictionaries)
  was evaluated for this mission and left unimplemented (no safely scoped
  change without porting the manager internals); D-117 pinned production
  anchor/feed/rotation, D-118/D-019 signing keys/secrets, D-033 tag/release
  and D-120 glibc floor are unchanged owner/external gates. No tag, release,
  signing, package build or publication was performed.
- **Post-push advisory response (2027-01-01):** on `92302ff`, CI
  `53069084787` (11/11), Arabic ASR `53069084785` (1/1), Fuzz `53069161422`
  (1/1) and the tagless Release dry run `53069149366` (6/6) all passed, while
  Security `53069155566` failed `deny`/`audit` on RUSTSEC-2026-0752
  (published 2026-12-31, affecting zbus 5.19.2). Commit `0cc9665` bumps
  `zbus`/`zbus_macros` to 5.19.3 (`Cargo.lock` only; `deny.toml` comment
  updated); local deny/audit and the full gate block pass on the updated
  tree (`AUDIT/FINAL_TEST_EVIDENCE.md` §12.5). Hosted re-runs on `0cc9665`
  all passed: CI `53071303251` (11/11), Arabic ASR `53071303190` (1/1),
  Fuzz `53071326642` (1/1), Security `53071320205` (5/5) and the tagless
  Release dry run `53071313898` (6/6; artifact 36/36 checksums verified) —
  §12.6.
- **Status:** `COMPLETED_VERIFIED` for the menu/command expansion scope
  (local gates + hosted runs recorded in §12 of the evidence file);
  overall product remains `PARTIALLY_COMPLETED` with the documented owner and
  external blockers.
