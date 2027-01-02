# Native GUI Validation (D-022)

Status: **native interactive Windows/macOS GUI validation NOT RUN in this
environment**. Automated software checks and headless Linux Xvfb checks exist
and are listed below; they do not prove interactive Windows/macOS GUI
behaviour. Nothing in this document claims results that were not observed.

## 1. Verification levels

| Level | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Compile/build | Hosted `windows-latest` builds release binaries | Hosted macOS builds (when configured) | Hosted `ubuntu-latest` builds + tests |
| Non-interactive executable checks | Hosted installer silent install/shortcuts/registry/versions/uninstall; `verify_windows_installer.ps1`; Wine emulator script | DMG build/mount, ad-hoc sign, `hdiutil verify`, bundled binaries `--version` | Portable archive, `.deb`/`.rpm` validation, clean Ubuntu 26.04 / Fedora 44 containers |
| Headless GUI smoke | **NOT RUN** (Wine covers non-GUI installer/portable paths only) | **NOT RUN** | Hosted `desktop` job: Xvfb :99 1280x820, opens 1,000-row Arabic/English fixture, checks window exists/no panic, captures screenshots, clicks a row |
| Native interactive GUI (menus/dialogs/RTL/DPI/input/focus/shutdown) | **NOT RUN** (no interactive Windows runner) | **NOT RUN** (no interactive macOS runner) | Xvfb partial only; no physical display/DPI matrix |
| Screenshots/logs | Installer log only | Build logs | `desktop-shell-ci.png`, `desktop-shell-ci-selected.png` uploaded as `desktop-shell-screenshots` |

Existing unit tests cover the shell's pure state transitions (document open,
editing, shortcuts, Arabic/RTL layout state, error texts, shutdown paths) but
are **software tests**, not native window-system validation.

## 2. Why native validation is not run here

- The development host and hosted Linux runners have no interactive Windows or
  macOS desktop session accessible to an automation driver.
- GitHub-hosted macOS runners are non-interactive/sandboxed for UI scripting;
  GitHub-hosted Windows runners can launch processes but have no interactive
  user desktop/display-scaling control suitable for UI Automation.
- No external interactive VM/self-hosted machine with a real display (and
  Arabic font/RTL support) is attached to this workspace. This is an external
  environment gap, not a software failure.

## 3. Windows native validation procedure (UI Automation)

Recommended maintained framework: Windows UI Automation (UIA) via the built-in
`UIAutomationClient`/`UIAutomationTypes` .NET assemblies (PowerShell), or a
maintained wrapper such as FlaUI. Run on a self-hosted Windows 11 runner or
disposable VM with an interactive logged-in desktop session.

Preconditions:

- Release build from the exact commit (`cargo build --locked --release -p
  subtitle-edit-desktop -p subtitle-edit-cli`), with Arabic fonts installed
  (e.g., Noto Naskh Arabic/Segoe UI).
- Display scaling tested at 100%, 150% and 200% (separate VM snapshots or
  `Set-DisplayResolution`/settings), at least one 1920x1080 and one 1366x768
  display.
- Enable UI Automation access (no elevation needed for the app; run the test
  driver in the same session).
- Start the app with a fixture SRT containing multilingual/Arabic RTL cues and
  an empty document for the open/save journey.

Test cases and evidence (capture UIA tree dumps and screenshots per step):

1. **Launch and window creation:** process starts, main window exists with the
   `ZeidexSoft Subtitle Edit` title, renders within 10 s, no crash dialog.
2. **Resize and maximize/restore:** resize to minimum, 1366x768, 1920x1080,
   maximize, restore; layout remains usable, no clipped primary controls.
3. **DPI/display scaling:** repeat launch at 150% and 200%; text remains
   legible, controls hit-test at their visual positions, screenshot evidence.
4. **Menus:** open each top-level menu by mouse and keyboard (`Alt` access
   keys), verify items exist/enable/disable correctly, Escape closes.
5. **Dialogs:** open file dialog (Open), save dialog (Save As), preferences,
   update center, error dialog for missing file; verify focus trap/Escape/
   confirm/cancel.
6. **File open/save:** open fixture SRT via dialog and via
   `SUBTITLE_RUST_OPEN_FILE` (if supported); edit a cue; Save As new file;
   reopen and verify content/encoding/line endings preserved.
7. **Subtitle editing:** add/delete/edit cue text and timings; undo/redo;
   verify grid/list updates and dirty marker.
8. **Arabic RTL:** open Arabic fixture, select an Arabic cue; verify shaped
   connected glyphs, right-to-left alignment, mixed Latin/digit handling,
   no tofu boxes; capture screenshot.
9. **Keyboard shortcuts:** exercise documented shortcuts (open/save, undo/
   redo, play/pause if media loaded, command palette, find/replace, escape);
   verify only focused context reacts.
10. **Focus behavior:** Tab order through toolbar/panel/grid; no lost focus
    after dialogs close; keyboard-only operation of one complete edit+save.
11. **Error dialogs:** open unsupported/corrupt file and trigger a refused
    action; error text is localized/readable, app remains responsive.
12. **Shutdown:** close via window close button and menu exit; no hang/crash;
    clean exit code; unsaved-changes prompt if applicable.

Record: Windows build, scaling, locale, pass/fail, UIA logs/screenshots and any
defect IDs.

## 4. macOS native validation procedure (accessibility automation)

Use official Apple tooling: `osascript` with System Events UI scripting or a
Swift/Objective-C `AXUIElement` accessibility driver (grant Accessibility
permission to the test runner in System Settings -> Privacy & Security ->
Accessibility), `screencapture` for screenshots, and `xcrun notarytool`/`spctl`
for bundle distribution checks (see OWNER_ACTIONS.md OA-5). Do not disable SIP
or Gatekeeper.

Preconditions:

- Release `.app` bundle from the exact commit (ad-hoc for internal test or
  Developer ID + notarized per OA-5 for distribution), macOS 13+ on Apple
  Silicon and Intel if available, Retina and external non-Retina display if
  available, Arabic fonts present.
- Launch via `open -a` or bundled executable; grant Accessibility to runner.

Test cases and evidence (AX tree dumps + `screencapture` files):

1. **Bundle launch:** `open "Subtitle Edit.app"` creates a window owned by the
   app; process stays alive; no crash report.
2. **Window behavior:** resize/minimize/zoom/restore; layout remains usable.
3. **Menus:** open each menu bar menu, verify standard items (Quit, Open,
   Save, Edit, View) and app-specific items; keyboard shortcuts shown.
4. **Dialogs:** native open/save panels, preferences, update center, error
   alert for missing file; confirm/cancel/Escape work.
5. **Open/save:** open fixture SRT via panel and command-line/env if
   supported; edit; Save As; reopen and verify bytes/encoding preserved.
6. **Shortcuts:** Cmd-based shortcuts (Cmd+O/S/Z/Shift+Z/W/Q, command
   palette); menu equivalents work.
7. **Accessibility:** VoiceOver/AX roles and labels present for main controls;
   keyboard-only edit and save journey succeeds.
8. **Retina scaling:** screenshot at 2x backing scale; text/icons crisp, no
   layout mismatch; compare on non-Retina if available.
9. **Arabic RTL:** open Arabic fixture; verify shaped RTL glyphs, alignment,
   mixed-direction text; screenshot evidence.
10. **Shutdown:** Cmd+Q and menu Quit exit cleanly with no leftover process;
    window red-button close behaves per macOS convention.

Record macOS version, model/display scale, pass/fail, AX logs/screenshots and
defect IDs. Distribution validation additionally requires a quarantined
download copy passing Gatekeeper (`spctl --assess`) and launching from Finder.

## 5. Linux Xvfb status and extensions

The hosted `desktop` job already launches the real binary under Xvfb, verifies
window creation via `xdotool`, captures screenshots, and exercises a row
selection click with a 1,000-row Arabic fixture. Recommended extensions on the
same headless runner:

- resize the window with `xdotool windowsize` and capture at 1366x768 /
  1920x1080; at least one high-DPI (`Xvfb -dpi 192` or GDK/Wayland scale if
  supported) smoke run;
- open menu bar via keyboard (`Alt`/F10) and capture; verify dialog open/save
  with `zenity`/native picker if applicable;
- assert no panic in log and clean SIGTERM shutdown.

Xvfb results still do **not** prove Windows or macOS native GUI behaviour.

## 6. Runner options investigated

- **GitHub-hosted runners:** adequate for build, non-interactive exe checks and
  Linux Xvfb; not for interactive Windows/macOS UIA/AX.
- **Self-hosted runners:** recommended path. Windows 11 with interactive
  session and display scaling snapshots; macOS machine with Accessibility
  permission and real display; register with least-privilege ephemeral labels
  and do not expose signing secrets to PR-triggered jobs.
- **Disposable VM:** Windows 11 VM + QEMU/Hyper-V with interactive session via
  autologon and a UIA script; macOS VM only where permitted by Apple license
  on Apple hardware. Keep scripts/checklists in `scripts/validation/` (owner
  or validation-environment addition; not run here).
- **Manual validation:** reproducible checklist with the same test cases,
  screenshots and logs, performed by a person on real hardware; record
  operator/date/host details.

## 7. Exit criteria for D-022

D-022 cannot be marked fully verified until interactive native runs on both
Windows and macOS cover the cases above with screenshots/logs and zero
blocking defects. Until then it remains `PARTIAL` / native GUI `NOT_RUN`
(hardware/runner gap), clearly distinct from the automated software evidence.
