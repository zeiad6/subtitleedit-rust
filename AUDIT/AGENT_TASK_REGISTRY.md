Agent Task Registry — ZeidexSoft Subtitle Edit

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED,
SUPERSEDED.

Owners are the mission's model assignments where a specialist is available, and
MAIN (Step 5 Preview, this session) otherwise. Every state below was verified by
reading the code or running a command, not by reading a report.

Snapshot 2026-12-12: branch `engineering/completion-wave-2`, base `3fc0851`,
311 tests passing locally, remote CI pending.

## Corrections to the earlier registry

| Earlier claim | Corrected state |
|---|---|
| 249 tests | **311 tests** registered; 311 passed in the local full run |
| 3 formats | **8 formats**: SRT, WebVTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC |
| `apps/desktop` is a 43-line stub | **1,671 lines** across three files; it is a working editor shell with 18 tests |
| W1b invoker fix NOT_STARTED | **COMPLETED** in `20ddc0b` and `3fc0851`; the adapter is bound to the approval and cannot be constructed directly |
| W8 branding NOT_STARTED | **COMPLETED**; `assets/branding/` has sources, exports, raw icon and guide |
| Remote CI green implies current branch green | The green run is on `main` at `3fc0851`; this branch must run its own CI |

## Completed and verified

| # | Task | Owner | State | Evidence |
|---|---|---|---|---|
| 0.1 | Repository baseline verification | MAIN | COMPLETED | 26 crates, 311 tests, 8 formats, desktop shell; see `CURRENT_STATE.md` |
| 0.2 | UI framework evaluation | Agent 06 → MAIN | COMPLETED | `UI_FRAMEWORK_EVALUATION.md`; egui + iced measured, Slint blocked |
| 0.3 | UI framework selection | Kimi (review) + MAIN | COMPLETED | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers |
| 5.1 | Provider traits, gate, invoker, router | MAIN | COMPLETED | `ee6d7e3`–`4e9e7df`, 42 tests |
| 5.2 | Provider migration mappings | MAIN | COMPLETED | 32 translation entries, 35 STT identifiers |
| 5.3 | Model store + download + HTTP Range | MAIN | COMPLETED | digest-verified; now with a durable index and stall timeout |
| 5.4 | First real adapter (OpenAI-compatible) | MAIN | COMPLETED | loopback tests; TLS/redirect/size/UTF-8 hardening in this wave |
| 5.5 | FAST/BALANCED/MAXIMUM profiles | MAIN | COMPLETED | `41616a5`, 7 tests |
| F | Independent architecture review | Kimi + MAIN | COMPLETED | 8 defects fixed at `cbcf1a1`; remaining findings tracked |
| W1 | Desktop shell on iced | MAIN | COMPLETED (shell) | opens a 1,000-row Arabic SRT headless; screenshot and CI smoke test |
| W1b | Bind the adapter to the approval | MAIN | COMPLETED | `20ddc0b`, `3fc0851`; 9 invoker tests |
| W2a | Document edit operations | MAIN | COMPLETED | insert/delete/split/undo/redo; 16 document tests |
| W2b | Search, replace and timing | MAIN | COMPLETED | find-next, replace one/all, exact timing, ±100 ms; tested |
| W3a | Eight P0 formats | Agent 03 → MAIN | COMPLETED | SRT, VTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC; 50 unit + 7 parity tests |
| W8 | Brand identity and logo | MAIN | COMPLETED | `assets/branding/`; window icon embedded |
| 12.1 | Transport hardening | MAIN | COMPLETED | rustls, no redirects, body/SSE caps, incremental UTF-8 |
| 12.2 | Store and downloader hardening | MAIN | COMPLETED | durable index, atomic writes, bounded channel, stall timeout |
| 12.3 | Save/format identity defects | MAIN | COMPLETED | Save-As by extension; shared-extension identity; MPlayer2 detection |

## In progress / review required

| # | Task | Owner | State | Blocking note |
|---|---|---|---|---|
| 9.1 | CI-06 security gates | Agent 09 | IN PROGRESS | cargo-audit clean with one unmaintained warning; cargo-deny must run in the Security workflow; input policy enforced |
| 2.1 | Format parity queue | Agent 03 | IN PROGRESS | 8 of 429; next batch not chosen |
| 11.1 | Test-data parity corpus | Agent 11 | BLOCKED | original fixture permission |
| 13.1 | Branch CI on `engineering/completion-wave-2` | MAIN | REVIEW_REQUIRED | push and PR must run; no remote pass claimed yet |
| 13.2 | Release packaging proof | MAIN | REVIEW_REQUIRED | workflow stages both binaries; needs a hosted run |
| 13.3 | Docs reconciliation | MAIN | IN_PROGRESS | README, status, plan, registry, current state and defect register updated in this wave |

## Not started, with what unblocks each

| # | Task | Owner | Unblocked by |
|---|---|---|---|
| W2c | Merge control, bulk retime, recent files, autosave, shortcuts | MAIN | none; next desktop slice |
| W4 | Local ASR adapter | Agent 04 | licensed model/runtime download |
| W5 | Media engine (ffmpeg/mpv, waveform, preview) | Agent 07 | panel surface and runtime design |
| W6 | OCR pipeline | Agent 07 | OCR workspace |
| W7 | Translation/TTS execution | Agent 08 | AI panels; 32-entry mapping is ready |
| W9 | Installers and signing | Agent 11 | per-platform toolchains and certificates |
| W10 | Criterion benchmarks | Agent 07 | format/media work to measure |

## Blocked, and why

| # | Task | Blocking cause | Owner action |
|---|---|---|---|
| B1 | GPU validation | no GPU on permitted GitHub runners | authorize a cloud GPU runner |
| B2 | Slint measurement | no C++ toolchain; disk pressure | provide a runner with a toolchain |
| B3 | Scroll-latency measurement | no window manager under Xvfb; synthetic events undelivered | run with a WM or real hardware |
| B4 | Live-provider tests | paid API availability | keep out of PR validation; run in a protected job |
| B5 | Historical Google Lens credential | rotation is the credential owner's action | owner rotates/revokes; finding not suppressed |
| B6 | Windows/macOS desktop runtime | hosted runners cannot show a window; no interactive session | add a platform-specific smoke test where feasible |
