# Keyboard Accessibility Audit — Subtitle Edit Rust

## Scope

Time-boxed audit on base `5de3c5b`, branch `w14/a11y-audit`, worktree `/tmp/opencode/w14-a11y`.

- Read for evidence: `crates/ui-components/src/lib.rs`, `crates/ui-components/src/locale.rs`, `crates/ui-components/src/rtl.rs`, `apps/desktop/src/preferences.rs`, `apps/desktop/src/app.rs`.
- Editable in this audit: `crates/ui-components/**`, `apps/desktop/src/preferences.rs`, and this new file only.
- Read-only evidence: `apps/desktop/src/app.rs` and all other files. No other audit doc, README, CHANGELOG, Cargo file or dependency was changed.

## Method

Code inspection only. No GUI was launched, no screen reader or keyboard-only session was run, and no browser-based tool (axe/Lighthouse) applies to this native Iced application. Findings are grounded in concrete source locations. Runtime behaviour that cannot be proven from source is listed under **Unverified items**.

## Finding table

| ID | file:line | Severity | WCAG 2.2 | Evidence |
| --- | --- | --- | --- | --- |
| A-01 | `apps/desktop/src/preferences.rs:496-522` (fixed `sanitized`), `:552-561` (duplicate helper), `:603-633` (panel builder), `:670-700` (`action_for`) | Medium | 2.1.1 Keyboard (A), 3.2.3 Consistent Navigation (AA) | Before the fix, `sanitized()` kept every parseable stored binding and filled missing actions with defaults, but did **not** reject duplicate bindings. `build_with_validation()` already rejected duplicates (now `:616-632`), so the load path was weaker than the panel path. `action_for()` resolves a duplicate by returning the first action in `ACTIONS` order (`:680-687`), so a crafted `preferences.json` could silently shadow a command. **Fixed here:** `sanitized()` now falls back to the complete default shortcut set when any two actions resolve to the same binding; two regression tests added at `:979-1015`. |
| A-02 | `crates/ui-components/src/locale.rs:59-75`; direction consequence at `crates/ui-components/src/rtl.rs:28-34`, `:61-85` | Low | 3.1.1 Language of Page (A), 1.3.2 Meaningful Sequence (A) | `Language::parse()` used `code.starts_with("ar")`, so a non-Arabic primary language such as `arn` was classified as Arabic. That drives `TextDirection::for_language()` and therefore reversed row order / mirrored icons. **Fixed here:** parse the primary subtag only; regression test added at `locale.rs:5484-5495`. Read-only consumer evidence: `apps/desktop/src/app.rs:641`. |
| APP-01 | `apps/desktop/src/app.rs:810`, `:4188-4209`, `:4211-4295`, `:4297-4323`, `:4415-4489`, `:4491-4545` | High | 2.4.1 Bypass Blocks (A), 2.4.3 Focus Order (A) | The source states “Iced 0.14 has no container direction and no widget focus API”. Menu, toolbar, search, grid and editor are assembled from `button`, `text_input`, `checkbox` and `pick_list` with no `id()`, `focus`, `Tab` or skip-link handling anywhere in `app.rs`. Focus order is whatever the widget insertion order yields; there is no bypass mechanism. |
| APP-02 | `apps/desktop/src/app.rs:5835-5878`, `:5881-5896`, `:4097-4111`, `:4138-4165` | High | 2.4.3 Focus Order (A), 2.1.2 No Keyboard Trap (A) | Preferences/Batch/AI/OCR/Media/Issues are side panels, not true modals. Escape maps to a state change (`DismissPanel`) through `message_for_action()`; no code moves focus into a newly opened panel, keeps it there, or restores it to the invoking control on close. |
| APP-03 | `apps/desktop/src/app.rs:5803-5820`, `:5826-5833`, `:4426-4465` | High | 2.4.3 Focus Order (A), 1.3.2 Meaningful Sequence (A) | In RTL, `rtl_row()` reverses the `children` vector before pushing into an Iced `Row`, and `grid_window_indices()` reverses painted rows. Widget-tree/traversal order therefore follows the reversed vector, while the visual reading order is right-to-left. Unless Iced's runtime focus order is explicitly overridden, keyboard traversal can start at the visual left (last logical item) instead of the RTL reading start. Runtime tab order is unverified; owner must fix with explicit focus order. |
| APP-04 | `apps/desktop/src/app.rs:1675-1683`, `:1699-1707`, `:2254-2279`, `:2915-2924`, `:3274-3280`, `:3656-3660` | Medium | 2.1.2 No Keyboard Trap (A), 2.4.3 Focus Order (A) | File open/save, batch input/output, media, OCR image and burn dialogs are blocking `rfd` native modal pickers. No application-level Tab trap or post-dismissal focus restoration can be verified from this code. Owner must validate each supported platform and restore focus after the modal closes. |
| APP-05 | `apps/desktop/src/app.rs:5585-5605`; status writes e.g. `:1693`, `:1840`, `:2206` | Medium | 4.1.3 Status Messages (AA) | The status line is rendered as plain `text(&self.status)`; there is no live-region/ARIA announcement mechanism. Keyboard-originated results (saved, found, repaired, validation errors) may be visually present but not announced. |
| APP-06 | `apps/desktop/src/app.rs:4104-4110`, `:5881-5896` | Low | 2.1.1 Keyboard (A), 3.2.2 On Input (A) | The keyboard subscription only forwards `KeyPressed` into `action_for()`. There is no handling of `Key::Named(Enter)` or `Key::Named(Tab)` at application level. Widget-local Enter activation is assumed from Iced; explicit submit behaviour for search/panels is absent. |

## Pass / fail checklist

- [x] PASS — Shortcuts require a modifier; bare letters remain available to text fields (`preferences.rs:95-161`, test `:851-865`; `app.rs:6221-6224`).
- [x] PASS — Invalid, unknown and parseable-but-conflicting bindings are repaired on load after A-01 (`preferences.rs:496-522`, tests `:979-1015`).
- [x] PASS — The panel builder rejects duplicate bindings before save (`preferences.rs:616-632`, test `:889-905`).
- [x] PASS — Bare Escape is a fixed dismiss alias and modified Escape cannot trigger it (`preferences.rs:163-176`, `:675-679`, test `:837-849`).
- [x] PASS — RTL pure helpers are deterministic and round-trip (`rtl.rs:28-34`, `:61-85`, `:188-208`, tests `:223-299`, `:331-416`); A-02 closes the prefix-classification hole.
- [x] PASS — All menu/toolbar/search/grid/panel controls are native interactive widgets with handlers (`app.rs:4188-4209`, `:4211-4295`, `:4297-4323`, `:4415-4489`, `:4491-4545`).
- [ ] FAIL — Explicit focus order, skip link and focus management (APP-01).
- [ ] FAIL — Focus into/restoration from side panels; no modal focus containment for in-app panels (APP-02).
- [ ] FAIL — RTL tab order aligned with RTL visual reading order (APP-03).
- [ ] FAIL — Native modal dialog focus restoration verified (APP-04).
- [ ] FAIL — Status messages announced to assistive technology (APP-05).
- [ ] FAIL — Explicit Enter/Tab handling where widget defaults are insufficient (APP-06).

## Findings outside owner scope (app.rs/other)

The desktop owner must fix all APP-* findings above. Concretely:

1. Add explicit focus order / skip link and an Iced-compatible focus identifier strategy; do not rely on widget insertion order (`app.rs:810`, view builders at `:4188-4545`).
2. On opening a side panel, move focus into its first control; on Escape/close, return focus to the invoking toolbar/menu button (`app.rs:5835-5896`, view composition `:4138-4165`).
3. Reverse widget-tree order (or set explicit focus order) for RTL rows/grids so traversal starts at the visual/reading start (`app.rs:5803-5820`, `:5826-5833`, `:4426-4465`).
4. Validate `rfd` dialogs per platform and restore focus after every dismiss (`app.rs:1675-1707`, `:2254-2279`, `:2915-2924`, `:3274-3280`, `:3656-3660`).
5. Wrap status text in whatever live-region/announcement mechanism the chosen Iced shell supports (`app.rs:5585-5605`).
6. Add explicit Enter/Tab handling for search and panel forms if the widget defaults do not provide operable submit/advance behaviour (`app.rs:4104-4110`).

## Validation

All commands ran in `/tmp/opencode/w14-a11y` with `CARGO_TARGET_DIR=/tmp/opencode/subtitleedit-w12-integration/target` and a 600000 ms timeout. Cargo was allowed to wait on the shared build lock; no other cargo process was killed and no test was skipped or weakened.

- `cargo fmt -p subtitle-edit-desktop -p ui-components` → exit 0, no files changed.
- `cargo fmt -p subtitle-edit-desktop -p ui-components -- --check` → exit 0, no diff.
- `cargo clippy -p subtitle-edit-desktop -p ui-components --all-targets -- -D warnings` → exit 0, no warnings.
- `cargo test -p subtitle-edit-desktop -p ui-components` → exit 0, with:
  - `subtitle-edit-desktop` unittests (`src/main.rs`): 235 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out.
  - `ui-components` unittests (`src/lib.rs`): 43 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out; doc-tests: 0 passed, 0 failed.
  - All three regression tests added here ran and passed: `load_repairs_duplicate_shortcut_bindings`, `sanitized_drops_a_rebinding_that_collides_with_a_default`, `language_parsing_uses_the_primary_subtag_only`.

No real `preferences.json` in `/root/.config/subtitle-edit-rust/` was created or modified by the test run (checked before and after).

## Unverified items

- No GUI/screen-reader/keyboard-only run: actual Iced tab order, native `rfd` focus behaviour, and Enter/Tab widget defaults are inferred from source only.
- Colour contrast, focus indicator visibility, dark-mode contrast and target sizes were not measured.
- Arabic shaping/bidi rendering and the Arabic catalogue text were not visually checked.
- Whether a platform's native file dialog already returns focus correctly was not confirmed on Linux/macOS/Windows.
- `AUDIT/ACCESSIBILITY_AUDIT.md` is inspection evidence only; it is not a conformance certification.

## Wave 20 remediation (2026-12-24, `engineering/wave12-integration` @ `50a15d0`)

Code changes are in `apps/desktop/src/a11y.rs` and `apps/desktop/src/app.rs`.
No GUI, keyboard-only or screen-reader session was run; the original audit's
source-inspection limitation still applies.

| ID | Status after Wave 20 | Evidence |
| --- | --- | --- |
| APP-01 | **ADDRESSED IN CODE** (GUI run unverified) | `FocusTarget` gives every accessible text input a stable `Id` (`focus.search` … `focus.ocr.cue_ms`, 29 `.id(...)` call sites in `app.rs`); `focus_ring()` lists the base fields plus the open panel's inputs; `tab_direction()` handles bare Tab / Shift-Tab; `is_editor_skip_shortcut()` handles F6 to the cue editor (`Message::SkipToEditor`); the subscription listens with `iced::keyboard::listen()`. Tests: `focus_ids_are_distinct_for_every_target`, `focus_ring_adds_only_the_open_panels_inputs`, `tab_and_shift_tab_move_along_the_explicit_focus_ring`, `editor_skip_shortcut_is_bare_f6`. Buttons remain unfocusable in Iced 0.14. |
| APP-02 | **PARTIALLY ADDRESSED** | `focus_panel_entry()` moves focus to a newly opened panel's first input (`panel_entry_target`); `DismissPanel`/Escape calls `focus_after_close()`, which moves focus to the cue editor when the closed panel owned the focused input and leaves unrelated focus alone. Iced 0.14 buttons have no focus state, so focus cannot return to the invoking toolbar/menu button, and in-app panels are still non-modal with no focus trap. Tests: `closing_a_panel_returns_focus_to_the_cue_editor`, `dismissing_chooses_the_topmost_open_panel`, `panel_entry_targets_exist_only_for_panels_with_inputs`. |
| APP-03 | **ADDRESSED IN CODE** | `ordered_focus_ring()` reverses the explicit ring when `direction().is_rtl()` and `move_focus()` uses it; tests `rtl_reverses_the_focus_ring` (a11y) and `rtl_reverses_the_focus_ring_order` (app). |
| APP-04 | **UNVERIFIED** | `rfd` native dialogs are unchanged; per-platform focus restoration cannot be tested on this headless host. |
| APP-05 | **UNVERIFIED / PARTIAL** | The status line remains plain `text`; Iced 0.14 offers no screen-reader live-region tree. |
| APP-06 | **PARTIALLY ADDRESSED** | Bare Tab / Shift-Tab and F6 are handled explicitly at application level; Enter activation still relies on Iced widget defaults and was not audited in a running window. |

Checklist impact: APP-01 and APP-03 move from FAIL to addressed in code;
APP-02 and APP-06 move from FAIL to partial; APP-04 and APP-05 remain open.
The keyboard accessibility work is therefore **PARTIAL**, not a conformance
pass. Verification at `50a15d0`: `subtitle-edit-desktop` 298 tests passed
(including 8 a11y tests, 8 workspace tests and 14 new app tests),
`ui-components` 43 tests passed, `cargo fmt --check`, workspace `clippy
--all-targets -- -D warnings` and `rustdoc -D warnings` exited 0; full
workspace gate 2817 passed, 0 failed, 0 ignored over 67 result lines.
