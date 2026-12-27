# Wave 24 — Independent Read-Only Review

- Date: 2026-12-27 (UTC)
- Reviewer: independent subagent `opencode/nemotron-3.5-super-vl-free`
  (free OpenCode model), child session `ses_d484c1ea8ffewGeDo7Jpcmkqlt`
- Repository: `/root/Downloads/subtitleedit-rust`
- Scope reviewed: uncommitted Wave 24 working tree on branch
  `feat/design-polish-wave24` from `main@798a5ecb5e4092ed7b1d8b77509e41a771e9a3ef`
- Read-only: the reviewer made no modifications, did not commit, did not push.

## Verdict

**APPROVE** (final; the first pass returned `APPROVE_WITH_FIXES` with three
conditions, all resolved in the follow-up turn). No Critical or Major
findings. One Minor: the pre-existing untracked `@agent-templates` and
`SubtitleEdit` paths at the repo root — these are protected, outside the
diff, not staged, and intentionally preserved.

## Claims independently verified

| Claim | Reviewer result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `git diff --check` | PASS (exit 0, no whitespace errors) |
| `cargo test -p subtitle-edit-desktop --locked` | 328 passed / 0 failed / 0 ignored |
| `cargo clippy -p subtitle-edit-desktop --locked --all-targets -- -D warnings` | exit 0 |
| Locale parity | 675 English / 675 Arabic `MessageId` entries, identical key sets; parity test passes |
| Screenshot hashes and dimensions | All 12 PNGs 1280×820; every SHA-256 and byte size in `docs/screenshots/README.md` matches `sha256sum`/`stat` |
| Bundled fonts (`assets/fonts/`) | 8 TTFs + `OFL.txt` as recorded; `main.rs` registers all 8 via `include_bytes!` and sets `theme::ui_font()` as default |
| `theme.rs` tokens/helpers/tests | All tokens, `ui_*`/`mono_font` helpers, borderless `empty_state`, and four new tests match the Wave 24 record |
| `app.rs` helpers and panel structure | `panel_header`, `section_title`, `empty_state`, `form_label`, `rtl_row` match; `accent_text_style` used exactly twice for completion messages; media empty state has a single `Open media…` primary CTA; loaded state separates Open (secondary) and Burn (ghost) |
| Removed functionality / lost bindings | Follow-up read of `ocr_panel`, `speech_panel`, `workspace_panel`, `batch_panel`, `preferences_panel`, editor and media subviews: every removal is a consistent refactor with the same `Message::` bindings preserved; no `on_press`/`on_input` dropped |
| Secrets | `git diff` added lines, `assets/fonts/OFL.txt` and `AUDIT/WAVE24_DESIGN_POLISH.md` contain no keys, tokens, passwords or private keys (only UI label identifiers such as `ai.token_variable` / `StoreAiToken`) |
| Relative links | Exactly 39 relative links across the 6 changed Markdown files, all valid; the reviewer's earlier repo-wide count of 62 was a different scope and reconciles |
| Stray untracked paths | `@agent-templates` and `SubtitleEdit` are untracked, outside `git diff`, not staged; `.opencode/state/` is opencode handoff state; all intentionally untouched |

## Conditions raised in the first pass and resolution

1. **Stray untracked `@agent-templates`, `SubtitleEdit`** — pre-existing
   protected paths the task requires to preserve; not part of Wave 24, not
   staged. Reviewer confirmed outside the diff.
2. **Release build font embedding** — the coordinator built
   `subtitle-edit-desktop` in release (`cargo build --release -p
   subtitle-edit-desktop --locked`, finished release in 7m 42s) and captured
   all 11 screenshots from that binary; after the test-only inline-`const`
   edit, the release build was re-run from the final source (see
   `AUDIT/WAVE24_DESIGN_POLISH.md` §3). The reviewer's read-only scope did
   not re-execute it.
3. **Remaining panels and secrets scan** — completed in the follow-up turn
   (see the verified table above).

## Limitations (stated by the reviewer)

- No image input: PNG pixel content could not be visually inspected by the
  reviewer; dimensions, hashes and provenance were verified programmatically.
  The coordinator inspected every capture visually.
- Windows/macOS GUI rendering and native font fallback were not measured
  (D-022, W23-L4).
- Hosted CI runs were not available at review time; the coordinator records
  them once the branch is pushed.
- The release rebuild was not executed by the reviewer (read-only scope).
