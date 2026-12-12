Agent Task Registry — Subtitle Edit Rust Edition

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED,
SUPERSEDED.

Owners are the mission's model assignments where a specialist is available, and
MAIN (Step 5 Preview, this session) otherwise. Every state below was verified by
reading the code or running a command, not by reading a report.

## Completed and verified

| # | Task | Owner | State | Evidence |
|---|---|---|---|---|
| 0.1 | Repository baseline verification | MAIN | COMPLETED | 26 crates, 249 tests green, 3 formats, apps/desktop 43 lines |
| 0.2 | UI framework evaluation | Agent 06 → MAIN | COMPLETED | `UI_FRAMEWORK_EVALUATION.md`; egui + iced measured, Slint blocked |
| 0.3 | UI framework selection | Kimi (review) + MAIN | COMPLETED | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers |
| 5.1 | Provider traits, gate, invoker, router | MAIN | COMPLETED | `ee6d7e3`–`4e9e7df`, 42 tests |
| 5.2 | Provider migration mappings (§15 criteria 7+8) | MAIN | COMPLETED | 32 translation entries, 35 STT identifiers |
| 5.3 | Model store + download + HTTP Range | MAIN | COMPLETED | `2da7fff`–`3a6fb81`, 27 tests, digest-verified |
| 5.4 | First real adapter (OpenAI-compatible) | MAIN | COMPLETED | `2edb043`, 10 tests against a loopback server |
| 5.5 | FAST/BALANCED/MAXIMUM profiles | MAIN | COMPLETED | `41616a5`, 7 tests |

## In progress

| # | Task | Owner | State | Blocking note |
|---|---|---|---|---|
| F | Independent architecture review (Kimi K3.1 Pro) | Kimi | COMPLETED | `AUDIT/ARCHITECTURE_REVIEW.md`: 8 defects found and FIXED (fail-open classifier, localhost, 127.-prefix parsing, CloudOnly category opt-in, Remote+InProcess, store path traversal, cancel discard, desktop lints); 9 findings accepted as the next workstreams, in the reviewer's priority order |
| W1 | Desktop shell on iced | MAIN | COMPLETED (shell) | opens a 1,000-row Arabic SRT headless, paints the grid with real timecodes and text, 21.5 MiB RSS; screenshot in `docs/screenshots/`. The AI panel is BLOCKED on the invoker fix (review §9-§11) |
| W1b | Invoker: bind the adapter to the approval | MAIN | NOT_STARTED | the reviewer's highest priority: the gate currently approves a caller-supplied closure rather than the provider that runs |
| 9.1 | CI-06 security gates | Agent 09 | IN_PROGRESS | cargo-audit green; cargo-deny not installed; the input policy (capped reads) is enforced and caught two of this session's own unbounded reads |
| W2 | Core editing workflows | MAIN | NOT_STARTED | the document model's edit operations are done and tested (insert/delete/split/undo/redo); search/replace and bulk retiming are next |
| 2.1 | Format parity, P0 batch | Agent 03 | NOT_STARTED | 426 of 429 unported; the parallel session owns this crate |

## Not started, with what unblocks each

| # | Task | Owner | Unblocked by |
|---|---|---|---|
| W4 | Local ASR adapter (whisper.cpp / Crisp ASR) | Agent 04 | a licensed model download; the traits and profiles are ready |
| W5 | Media engine (ffmpeg/mpv, waveform, preview) | Agent 07 | W1's panel surface |
| W6 | OCR pipeline | Agent 07 | W1's OCR workspace |
| W7 | Translation/TTS execution | Agent 08 | W1's panels; the 32-entry mapping is done |
| W8 | Brand identity and logo | Agent 09 (brand) | nothing — can start immediately |
| W9 | Installers and packaging | Agent 11 | W1 at minimum |
| W10 | Performance baselines (Criterion) | Agent 07 (perf) | W3/W5 for the parsing and waveform axes |
| 11.1 | Test-data parity corpus | Agent 11 | the original's fixture permissions |

## Blocked, and why

| # | Task | Blocking cause | Owner action |
|---|---|---|---|
| B1 | GPU validation | no GPU on the GitHub-hosted runners the mission permits | authorize a cloud GPU runner |
| B2 | Slint measurement | no C++ toolchain confirmed; disk at 2.9 GB | provide a runner with a toolchain |
| B3 | Scroll-latency measurement | no window manager under Xvfb; synthetic events undelivered | run with a WM or on real hardware |
| B4 | Live-provider CI tests | paid API availability | keep them out of PR validation, per §7 CI-05 |
| B5 | Historical Google Lens credential | rotation is the credential owner's action | owner rotates; the finding is not suppressed |