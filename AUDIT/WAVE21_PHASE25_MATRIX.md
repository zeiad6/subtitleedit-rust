# Wave 21 — Phase 2.5 Accessibility and Responsive Behaviour Matrix

- Date: 2026-12-26 (UTC)
- Branch / base: `engineering/wave21-integration` based on `d412c9a`
- Historical baseline: `AUDIT/ACCESSIBILITY_AUDIT.md` and
  `AUDIT/UPDATED_ROADMAP.md` (Wave 20 snapshot at `9ad5efa`) remain unchanged
- Phase 2.5 roadmap state after Wave 21: **PARTIAL**
- Status vocabulary: `RESOLVED_VERIFIED`, `RESOLVED_WITH_ALTERNATIVE`,
  `IMPLEMENTED_UNVERIFIED`, `PARTIALLY_RESOLVED`,
  `BLOCKED_EXTERNAL_AUTHORIZATION`, `BLOCKED_EXTERNAL_RESOURCE`,
  `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`, `NEEDS_REVIEW`

## Environment and method limits

- Host: Linux arm64 container/Termux environment; no Windows or macOS
  desktop; no real display session with a window manager (only
  `xvfb-run` with no WM for a 15 s launch smoke).
- No screen reader or AT-SPI bridge is installed (`pyatspi` is absent), and
  the Iced 0.14 desktop source does not expose an AccessKit/live-region widget
  tree; announcement behaviour cannot be observed or claimed from this host.
- Verification is therefore source inspection plus `DesktopApp::update`/unit
  tests for application-level logic, and a process-alive Xvfb smoke for
  launch. No real keyboard-only GUI session or assistive-technology session
  was run. This is not a conformance certification.

## APP matrix

| ID | WCAG 2.2 | Wave 20 state | Wave 21 status | Evidence and remaining limitation |
| --- | --- | --- | --- | --- |
| APP-01 — Bypass blocks / focus order | 2.4.1 (A), 2.4.3 (A) | ADDRESSED IN CODE (GUI unverified) | `IMPLEMENTED_UNVERIFIED` | Retained explicit `FocusTarget` ids (`focus.*`, 29 `.id(...)` input sites), `focus_ring`, `ordered_focus_ring`, `adjacent_target`, `tab_direction`, F6 `SkipToEditor`. Tests in `apps/desktop/src/a11y.rs` and `app.rs`; no running-Window tab-order observation. Buttons remain unfocusable in Iced 0.14. |
| APP-02 — Side-panel focus entry/return | 2.4.3 (A), 2.1.2 (A) | PARTIALLY ADDRESSED | `PARTIALLY_RESOLVED` | `focus_panel_entry` moves focus into a newly opened panel's first input; Escape/DismissPanel returns focus to the cue editor when the panel owned focus. Iced 0.14 buttons have no focus state, so focus cannot return to the invoking toolbar/menu button; side panels are non-modal without a focus trap. |
| APP-03 — RTL focus traversal | 2.4.3 (A), 1.3.2 (A) | ADDRESSED IN CODE | `IMPLEMENTED_UNVERIFIED` | `ordered_focus_ring` reverses the explicit ring for Arabic (`direction().is_rtl()`); unit tests `rtl_reverses_the_focus_ring` and `rtl_reverses_the_focus_ring_order`. Real RTL keyboard traversal was not observed in a GUI session. |
| APP-04 — Native dialog focus restoration | 2.1.2 (A), 2.4.3 (A) | UNVERIFIED | `IMPLEMENTED_UNVERIFIED` | Wave 21 adds `a11y::dialog_return_target(saved, open)` (restore saved target when still in the active ring, otherwise `FocusTarget::Editor`) and `app.rs::focus_after_dialog(saved)`, applied at all **9** blocking `rfd` dialog call sites (file open/save, batch input/output, media, OCR image, burn export and related pickers; `saved = self.focused_target` is captured before each dialog blocks and restored after its early-return/continuation paths). Tests: `a11y::tests::dialog_return_restores_a_visible_target_and_falls_back_to_the_editor`, `app::tests::closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor`. **Not verified:** how each platform's native `rfd` modal behaves while open (focus trap, screen-reader exposure) and whether the OS restores focus itself on Linux/macOS/Windows; no GUI/AT session was run. |
| APP-05 — Status message announcement | 4.1.3 (AA) | UNVERIFIED / PARTIAL | `BLOCKED_TECHNICAL` | The status line remains plain `text(&self.status)`; the Iced 0.14 shell exposes no live-region/announcement widget tree wired to status changes. No AT-SPI/screen reader exists on this host to test an alternative. No claim of screen-reader announcement support is made; keyboard-originated results are visual-only as far as verified. |
| APP-06 — Explicit Enter/Tab handling | 2.1.1 (A), 3.2.2 (A) | PARTIALLY ADDRESSED | `PARTIALLY_RESOLVED` | Bare Tab / Shift-Tab and F6 are handled explicitly at application level; Enter activation still relies on Iced widget defaults and was not audited in a running window. |

## What changed in Wave 21 for Phase 2.5

1. `apps/desktop/src/a11y.rs`: added `dialog_return_target` and its test.
2. `apps/desktop/src/app.rs`: added `focus_after_dialog`, captured/restored
   focus around all 9 `rfd` blocking dialog call sites, and added
   `closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor`.
3. No change to APP-05: no framework live-region API and no screen-reader
   bridge exists; the limitation is recorded instead of faking support.
4. No responsive-layout measurement was added; responsive behaviour remains
   unmeasured beyond existing layout helpers/tests.

## Verification run

- `cargo fmt --all -- --check` — PASSED
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — PASSED
- `cargo check --workspace --locked` — PASSED
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` —
  PASSED
- `cargo test --workspace --locked` — PASSED: **2851 passed, 0 failed,
  0 ignored** over 68 result lines (`/tmp/opencode/wave21-final-gates.log`);
  `subtitle-edit-desktop` 301 passed, 0 failed. Later CLI-wiring head
  `1892565` passed the same workspace gate with **2867 passed, 0 failed,
  0 ignored** over 68 result lines (CLI 35 library + 20 end-to-end tests;
  `/tmp/opencode/wave21-cli-workspace-test.log`).
- Desktop launch smoke — `scripts/verify_linux_deb.sh` extracted the unsigned
  `.deb` and `xvfb-run` kept the desktop process alive for 15 s (no WM; this is
  a launch smoke, not a keyboard/screen-reader session).
- Real GUI keyboard-only session — `NOT RUN` (no WM/display and no AT-SPI).
- Screen-reader announcement session — `NOT RUN` / `BLOCKED_TECHNICAL`.

## Phase 2.5 conclusion

Phase 2.5 remains **PARTIAL**. APP-01 and APP-03 are implemented in code and
unit-tested but unverified in a running GUI; APP-02 and APP-06 are partial;
APP-04 now has application-level restoration and tests but per-platform native
dialog behaviour is unverified; APP-05 is blocked by the absence of a
live-region/accessibility bridge in the current Iced shell and by the absence
of a screen reader on this host. No statement here claims screen-reader
support or GUI accessibility conformance.
