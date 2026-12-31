# Final Project Baseline — 2026-12-28

Recorded before any source, workflow or documentation edit of the
"ZEIDEXSOFT SUBTITLE EDIT — COMPLETE PRODUCT ENGINEERING, UI/UX
TRANSFORMATION, TOOLCHAIN MODERNIZATION & SECURE AUTO-UPDATES" mission.

## 1. Repository identity

| Field | Value |
|---|---|
| Remote | `https://github.com/zeiad6/subtitleedit-rust.git` |
| Branch | `main` |
| `HEAD` | `22ce4df279113b993a00d46a25077db871a5458f` |
| `origin/main` | `22ce4df279113b993a00d46a25077db871a5458f` |
| Commits on `main` | 362 |
| Open PRs / tags / releases | 0 / 0 / 0 |
| Workspace version | `0.1.0` (MIT, Rust 1.100.0, edition 2024) |
| Untracked preserved | `.opencode/state/`, `@agent-templates`, `SubtitleEdit` |

## 2. Workspace layout (28 library crates + 2 apps)

Crates: `ai-orchestrator`, `application`, `asr-engine`, `audio-engine`,
`cloud-providers`, `core`, `database`, `diarization`, `forced-alignment`,
`gpu-runtime`, `local-providers`, `media-pipeline`, `model-manager`,
`model-runtime`, `ocr-engine`, `plugin-system`, `security`, `settings`,
`spellcheck`, `subtitle-engine`, `subtitle-formats`, `subtitle-timing`,
`test-support`, `testing`, `translation-engine`, `tts-engine`,
`ui-components`, `video-engine`.
Apps: `cli` (`subtitle-edit-cli`), `desktop` (`subtitle-edit-desktop`, Iced
0.14).

## 3. Baseline gates before edits

| Check | Result | Evidence |
|---|---|---|
| `git diff --check` | PASS (exit 0) | shell run 2026-12-28 |
| `cargo fmt --all -- --check` | PASS (exit 0) | `/tmp/opencode/baseline-fmt.log` |
| `cargo check --workspace --all-targets --locked --offline` | PASS (exit 0, 11.09 s) | `/tmp/opencode/baseline-check.log` |
| Workspace tests (prior mission) | 2948 passed, 0 failed, 0 ignored | `AUDIT/FINAL_TEST_EVIDENCE.md` |
| clippy / rustdoc / deny / audit / gitleaks (prior mission) | PASS with documented exceptions | `AUDIT/FINAL_TEST_EVIDENCE.md`, `AUDIT/FINAL_SECURITY_REVIEW.md` |
| Hosted CI on baseline `22ce4df` | CI `52185157368` success; Arabic benchmark `52185157382` success | `.opencode/state/handoff.md` |

## 4. Desktop architecture baseline relevant to this mission

- `apps/desktop/src/app.rs` (~12,670 lines): `DesktopApp`, flat `Message`
  enum, `new()`, `update()`, `subscription()`, `view()`, `menu_bar()` as a
  flat button strip with File/Edit labels and theme toggle, right-hand panel
  flags (`show_preferences`, `show_batch`, `show_workspace`, `show_ai`,
  `show_speech`, `show_ocr`, `show_media`) plus bottom `show_issues`.
- `apps/desktop/src/a11y.rs`: `PanelStates`, `WhichPanel`, `dismissal_target`
  priority preferences > batch > workspace > ai > speech > ocr > media >
  issues > none; `FocusTarget` explicit ring; tests exhaustively match.
- `apps/desktop/src/preferences.rs`: JSON preferences with 10 configurable
  `ACTIONS`, shortcut grammar, validation thresholds, AI/batch/offline fields.
- Locale catalogue `crates/ui-components/src/locale.rs`: EN and AR entries,
  duplicate-id and parameter tests; desktop test rejects hardcoded
  `text("...")`/`button("...")`/`text_input("...")` literals outside tests.
- No updater crate, no update panel, no command palette, no desktop spell-check
  integration at baseline.

## 5. Toolchain baseline

`rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0`,
`cargo-deny 0.22.3`, `cargo-audit-audit 0.23.0`, `gitleaks 8.30.1`.
Cached crates available in the local registry include `ring 0.17.14`,
`sha2 0.11.3`, `semver 1.0.28`, `base64 0.22.1`, `hex 0.4.3`,
`tempfile 3.27.0`, `reqwest 0.12.28` (already in `Cargo.lock` via
`cloud-providers`), `serde 1.0.230`, `serde_json 1.0.157`,
`thiserror 2.0.21`.

## 6. Baseline limitations relevant to gates

- No audio hardware, no GPU, no `whisper-cli`, no piper binary.
- crates.io network access was unreliable in the prior session (HTTP 403);
  new dependencies must come from the existing lock/cache and are verified
  with `--offline` and then `--locked`.
- Release tag/publication (D-033) and signing/notarization (D-019) are
  owner-gated and out of scope for execution.
