# Previous Prompts Recovery — 2026-12-28

This record reconstructs the prior mission state from repository evidence
before the current "ZEIDEXSOFT SUBTITLE EDIT — COMPLETE PRODUCT ENGINEERING,
UI/UX TRANSFORMATION, TOOLCHAIN MODERNIZATION & SECURE AUTO-UPDATES" mission
changed any file. Sources: `.opencode/state/handoff.md`, the seven
`AUDIT/FINAL_*` records, `AUDIT/DEFECT_REGISTER.md`,
`AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`, `AUDIT/AGENT_TASK_REGISTRY.md`,
`skills-lock.json`, and git history.

## 1. Repository recovery

- Branch: `main`, `HEAD` = `origin/main` = `22ce4df279113b993a00d46a25077db871a5458f`
  ("docs(audit): record hosted run IDs for final commit 7bccae2"), 362 commits.
- Working tree: clean except three preserved untracked entries
  (`.opencode/state/`, `@agent-templates`, `SubtitleEdit`). They were not
  touched.
- No open pull requests, no tags, no releases. `D-033` (release publication)
  and `D-019` (signing/notarization) remain owner-gated.
- Closure code commit of the prior mission: `7bccae2`; spell-check closure
  commits: `cd7443f`, `8f50469`, `a01e3ea`, `114197f`.

## 2. Prior mission status

The prior "Final Product Completion & Upstream Competitive Parity" mission
ended `PARTIALLY_COMPLETED` (`AUDIT/FINAL_COMPLETION_REPORT.md` §9):

- 28 library crates + 2 apps; workspace version `0.1.0`; Iced 0.14 retained;
  `unsafe_code = "forbid"`; offline mode on by default.
- Local gates on the prior baseline: fmt, check, clippy `-D warnings`, rustdoc
  `-D warnings`, workspace tests 2948 passed / 0 failed / 0 ignored; cargo
  deny clean; gitleaks clean; cargo audit clean with documented exceptions
  (D-030, D-055, D-111 local yanked-crate query timeout).
- Hosted runs recorded on `22ce4df`: CI `52185157368` (success), Arabic ASR
  benchmark `52185157382` (success). On `7bccae2`: CI `52182560142`, Arabic
  `52182560065`, Security `52182576503`, Fuzz `52182587709`, Release dry run
  `52182603301` (all success; publish/attest skipped by design).

## 3. Open gaps inherited by this mission

From `AUDIT/FINAL_RELEASE_READINESS.md` and `AUDIT/DEFECT_REGISTER.md`:

| Id | Gap | Inherited status | This mission's target |
|---|---|---|---|
| D-108 | No desktop spell-check window/manager/undo/UseAlways | `NOT_IMPLEMENTED` | Desktop spell-check panel with navigation, change, ignore, add-to-user-dictionary, undo and tests |
| D-110 | Spell-check internals gaps (ChangeAll rewrite, UseAlways, NoBreakAfterList, bundled dictionaries, Voikko/Hunspell, UTF-16 indices) | `PARTIALLY_COMPLETED` | Not fully closable here; keep documented and avoid overclaiming |
| D-111 | Local yanked-crate audit query | `IMPLEMENTED_UNVERIFIED` | Recheck if network permits; hosted audit is the compensating check |
| D-112 | CLI subset of `seconv` | `PARTIALLY_COMPLETED` | Keep documented; no scope pretending full parity |
| — | No updater / update channel / rollback (`AUDIT/RELEASE_READINESS.md` "Update path: NOT READY", roadmap P3.3) | Missing | New `updater` crate with signed manifest verification, SHA-256 artifact checks, semver/channel/platform selection, staging/rollback; desktop update center behind explicit offline-safe action |
| — | Menu bar is a flat button strip; no dropdown menus or command palette | Missing | Command registry + dropdown menu bar + command palette mapped only to real `Message` handlers with EN/AR labels |
| D-033 / D-019 | Release tag/publication and signing/notarization | `BLOCKED_EXTERNAL_AUTHORIZATION` | Not performed; release workflow stays dry-run-safe and secret-gated |
| D-030 / D-055 / D-015 / D-018 / D-105 / D-022 / APP-05 | External advisories, upstream rotation, audio hardware, macOS/Windows GUI, screen reader | `BLOCKED_EXTERNAL_*` / `BLOCKED_TECHNICAL` | Not fabricated; remain documented with evidence limits |

## 4. Skills and tooling already present

- `skills-lock.json` pins five project-local skills under `.agents/skills/`:
  `accessibility-inclusive-design`, `emil-design-eng`,
  `ui-visual-composition`, `ux-usability-foundations`,
  `ux-writing-content-design`. `frontend-design` is global and listed in
  `docs/engineering/INSTALLED_SKILLS.md`.
- Toolchain on host: `rustc 1.100.0`, `cargo 1.100.0`, `cargo-deny 0.22.3`,
  `cargo-audit 0.23.0`, `gitleaks 8.30.1`; Xvfb/xdotool/scrot/ffmpeg present;
  no audio device, no GPU, no `whisper-cli`, no piper.

## 5. Baseline verification (before edits)

Run on 2026-12-28 from `/root/Downloads/subtitleedit-rust`:

- `git diff --check` → exit 0.
- `cargo fmt --all -- --check` → exit 0.
- `cargo check --workspace --all-targets --locked --offline` → exit 0
  (finished in 11.09 s using the existing target cache).

## 6. Mission continuation recovery — ten-menu surface (2027-01-01)

The release-hardening phase of the same master mission completed at
`aa67b99ed0cc52f00b0b979a47b05498cb09988a` (`main` = `origin/main`, release
dry run `52897539106` 6/6 and push CI `52899061307` 11/11). The remaining
product-breadth requirements recovered from the master prompt and earlier
handoff/audit records for the continuation are:

| Requirement | Baseline state at `aa67b99` | Continuation target | Final state |
|---|---|---|---|
| Menu surface covers the required product domains | 5 categories / 35 commands: File, Edit, View, Tools, Help | 10 categories in order File, Edit, Subtitle, Video, Audio, Tools, AI, View, Window, Help generated from the central registry, with real handlers and no placeholders | Implemented: 66 commands across 10 categories, all resolvable to existing `Message` handlers |
| Command palette and keyboard/test integration | Palette filters 35 commands; no state-based enabled/disabled gating | Preserve palette/keyboard behavior, add shell-state availability gating (disabled in menus, hidden in palette), tests for availability, labels, menus and ordering | Implemented and tested (`command_available`; registry 6 tests; desktop 372 tests) |
| Arabic/English parity | 834 identical EN+AR IDs at `aa67b99` (788 at the 2026-12-30 mission baseline before the release-hardening locale additions) | Labels for every new menu and command in both languages, no duplicate IDs, parity tests | Implemented: 870 identical IDs each |
| UI evidence | 17 captures (5-menu bar) | Recalibrate the capture script for the wider bar, recapture the set and add menu captures | Implemented: 19 PNGs recaptured 2027-01-01 including `desktop-shell-menu-subtitle.png` and `desktop-shell-menu-audio.png` |
| Spell-check parity residual (D-108/D-110) | `PARTIAL` | Evaluate a safe per-word undo/UseAlways increment or record the honest residual | Re-evaluated; remains `PARTIAL` with the recorded reason (no safely scoped drop-in without porting manager internals) |
| Release signing/feed/tag (D-019/D-033/D-117/D-118/D-120) | Owner/external gated | Do not fabricate or expand scope; keep fail-closed gates | Unchanged; no tag, release, signing, package build or publish performed |
| Preserved untracked paths | `.opencode/state/`, `@agent-templates`, `SubtitleEdit` | Leave untouched | Untouched |

Skills, toolchain and dependency set were not changed by this continuation:
the five pinned `.agents/skills/` entries, Rust 1.100.0 and the locked
dependency graph remain as recorded in §4 and `AUDIT/TOOLCHAIN_EVALUATION.md`.
