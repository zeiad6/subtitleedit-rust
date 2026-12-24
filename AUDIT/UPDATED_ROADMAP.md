# Updated Roadmap — ZeidexSoft Subtitle Edit (Rust)

Snapshot 2026-12-15 at the wave-7 code `bb28108` on branch
`engineering/wave5-ocr-timeline`; the QA strictness commit is `bde6f39`, the
capability matrix is `4af3089`, the Matroska chapters port is `bb28108` and the
documentation is in the commit that contains this page. The branch is pushed
as draft PR #12; CI, Security, Fuzz and the tagless Release dry run are green
at `90edeba`, and the wave-7 head is re-run before hand-off. This supersedes
`MASTER_COMPLETION_PLAN.md` as the live ordering of work; that page remains as
the wave-2 record. The state of every row is measured, not asserted: the
evidence column names the command or file.

**Wave 10 update (2026-12-18).** DVB Teletext is implemented at `891d480` on
`engineering/wave10-teletext-l10n`: 76 registrations (69 text, 7 binary), 72
writable, 4 read-only, 74 of 429 identifiers (355 remain). The integration
branch passes the local workspace gate after `221d2f7` (1375 tests; strict
media-ocr-equivalent 1301; fmt/clippy/rustdoc clean; audit/deny exit 0;
gitleaks no leaks); hosted CI, push and PR are pending. Desktop localization
W10-02 is merged at `0b2ce33` (from `7a07ba2`, 478 message IDs per language,
49 new). Rows 1.5, 1.7, P1.1, P2.3 and P3.1 carry the updated state below.

**Wave 11 update (2026-12-19).** CSV family, TSV, chapter text formats and
five Sony DVD Architect variants are merged into
`engineering/wave11-integration` at `45dcf76` (chapter formats `75371c6` /
merge `9dbcd12`, Sony `f5b45b0` / merge `df5e89a`, CSV/TSV `76abfc0` / merge
`45dcf76`): 94 registrations (87 text, 7 binary), 90 writable, 4 read-only,
92 distinct of 429 identifiers (337 remain). The local workspace gate passes
(1484 tests; strict media-ocr-equivalent 1410; fmt/clippy/rustdoc clean;
`cargo audit` exit 0 with 2 allowed warnings; `cargo deny check` exit 0;
gitleaks 308 commits / 7.07 MB no leaks). The branch is local and not pushed;
draft PR #42 is the separate playback slice at `62761e4`. Rows 1.5, 1.7,
P1.1 and P3.1 carry the updated state below.

**Wave 12 update (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
merges 24 local branches: **56 new registrations in 21 modules** (capability
matrix 150 registrations: 137 text, 13 binary; 142 writable, 8 read-only; 148
distinct of 429 identifiers, 281 remain), the desktop batch converter and
settings, RTL layout wiring with 537 message IDs per language, a bounded
keyframe sweep, CLI benchmarks at `37675b2`, and `docs/USER_GUIDE.md`. Local
gates pass at `e22c2eb` (1847 tests; strict media-ocr-equivalent 1773;
fmt/clippy/rustdoc clean; `cargo audit` exit 0 with 2 allowed warnings;
`cargo deny check` exit 0; gitleaks 343 commits / 8.23 MB no leaks). The branch
is local and not pushed; no hosted run exists for Wave 12. Rows 1.7,
2.1–2.5, 3.4, 6.3, 6.6, P1.1, P2.2–P2.5 and P3.1 carry the updated state below.

**Wave 13 update (2026-12-19).** `engineering/wave12-integration` continues from
`e22c2eb` to code head `6db464c`: SCC roll-up caption loading and EBU STL
header-only detection rejection (`9c90160` / merge `0a738bf`), AWS Transcribe
JSON and CCExtractor Timed Transcript formats (`9408a3f` / merge `2723808`),
playback RGBA frame streaming (`406eac3` / merge `4e51b02`), CLI `edit`/`repair`
and repeatable benchmark harness (`3e3d922` / merge `afb379f`), and the HTTPS
range loopback TLS test (`7a8cb5d`). Capability matrix at `62ea45e`: 152
registrations (139 text, 13 binary; 144 writable, 8 read-only), 150 distinct
identifiers of 429 (279 remain). Local gates pass at `6db464c` (1890 tests;
strict media-ocr-equivalent 1816; `subtitle-formats` 1033; fmt/clippy/rustdoc
clean; `cargo audit` exit 0 with 2 allowed warnings; `cargo deny check` exit 0;
gitleaks 352 commits / 8.44 MB no leaks). Pushed as draft PR #43; hosted runs
at `6db464c` are recorded in `CURRENT_STATE.md` (CI `50511684488` 13/13,
Security `50511692724` 5/5, Fuzz `50511699137`, Release `50511705361`). Rows
1.7, 2.1, 2.2, 3.2, 6.3, 6.6, P0.1, P1.1, P1.2, P2.2 and P3.1 carry the updated
state below.

**Wave 14/15 update (2026-12-20).** `engineering/wave12-integration` continues
from `6db464c` through 60 commits to code head `afaf8fa`: Wave 13b format
batches (JSON family, heavy, XML/image, unknown, transcript), Wave 14
line-oriented text formats (`73942a2`, `eafee1b`, `ea9088c`), playback
transport (`0f515f0`), accessibility helpers (`10812e2`, `4ee1fd3`), engine sort
criteria (`81a4f7e`), gated OCR/TTS invoker paths and workspace pipelines
(`fb3e58f`), Wave 15 format packs A, B, C and E2 (`afaf8fa`, `8d8c8d8`,
`926013a`, `3a50ef8`), an ASR workflow stage (`50e8c6d`) and the desktop
speech panel (`b616a86`). Pack D (14 formats) was rejected and not merged.
Capability matrix at `afaf8fa`: **319 registrations (299 text, 20 binary; 282
writable, 37 read-only), 317 distinct identifiers of 429 (112 remain)**. Local
gates pass at `afaf8fa` (2394 tests; strict media-ocr-equivalent 2319;
`subtitle-formats` 1442; fmt/clippy/rustdoc clean; `cargo audit` exit 0 with 2
allowed warnings; `cargo deny check` exit 0; gitleaks 389 commits / 10.33 MB no
leaks). Pushed as draft PR #43 at `c3cc6a6` (CI `50628542062` 13/13);
`afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green. Rows 1.7, P0.1, P1.1, P1.2, P2.3, P3.1
and the sequencing list carry the updated state below.

**Wave 17 update (2026-12-21).** On top of the Wave 16 closeout,
`engineering/wave12-integration` adds named formats A (`AbcIViewer`,
`AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant`, read-only
`CaptionsInc`; `134685f`, cherry-picked as `7c07022`), named batch B
(`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte`; `342832e`,
integrated as `99c9967`), the read-only binary CANVASs SSTG1
(`CanvassSstg1`, `.sdb`; `jet_database.rs` and `canvass_sstg1.rs`, `ac20bfd`
cherry-picked as `0aedd82`), the read-only Blu-ray TextST reader
(`TextSt`, `.m2ts`; `textst.rs`, `7976d18`) and Unknown 37–47
(`unknown_subtitle_batch_u1.rs`, `4b2b55c`), then the Wave 17 closeout
(`fe47fee`, `a6b5b7d`, wired at `b5c573e`) adds the read-only `ARIB` B-36/B24
reader and Unknown 103–108. Capability matrix after the integration:
**418 registrations (394 text, 24 binary; 371 writable, 47 read-only), 418
distinct identifiers of 429 (11 remain: 8 helper/base and 3 intentionally
unregistered; no duplicate identifiers)**. No merge to `main`, no tag.

**Wave 18 update (2026-12-21/22).** On top of `b5c573e`, Wave 18 (`7aaaed2`,
deterministic test fix `b740641`) reconciles D-016 (closed: no registered C#
format remains), closes D-053's sort item (desktop Sort by start time, one
undo step), records the desktop playback transport wiring (D-018; audible
hardware output unverified) and proves real TTS:
`crates/tts-engine/tests/synthesizer_integration.rs` synthesizes English and
Arabic WAV through `espeak-ng 1.52.0` under
`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, and hosted `media-ocr` installs
`espeak-ng`. Local gate at `b740641`: **2783 tests** (strict
media-ocr-equivalent 2728 plus `asr-engine` 55), fmt/clippy/rustdoc clean,
`cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
gitleaks 424 commits / 12.03 MB no leaks. Hosted CI `50952354809` at `b740641`
is 13/13 green (`media-ocr` installed and version-proved `espeak-ng`, strict
suite 2728 passed including the real TTS test, `asr-engine` 55 passed); the
prior run `50935339004` at `7aaaed2` failed only on a flaky macOS cancellation
test fixed at `b740641`. Wave 18 follow-up `32b75e7` repairs the `asr-engine`
contract against real `whisper-cli` v1.9.6 (D-104) and adds an env-gated real
ASR integration test over a committed speech clip: local gate **2786 passed,
0 failed, 0 ignored over 67 result lines** (2728 strict-equivalent plus
`asr-engine` 58), gitleaks 428 commits / 12.13 MB no leaks, hosted CI
`51425099897` at `32b75e7`: 13/13 green in attempt 2 (attempt 1 cancelled
`clippy (macos-latest)` without acquiring a macOS runner; only that job was
rerun). Later head `d32898f` fixes the Windows parallel-test temp-name
collision exposed by run `51430781003` (AtomicUsize counters in the
`word_document_reader`, `tts-engine` and `named_formats_w17_b` test helpers);
local gate stays **2786 tests**, hosted CI `51435388222` is 11/13 success with
2 `macos-latest` check/clippy jobs cancelled for runner non-acquisition
(0 failed). Wave 19 head `67cb620`: `e2e10c9` consolidates the macOS legs
into one `macos` job (run `51455590624`: 10/11 success, `macos` cancelled
unacquired, 0 failed; run `51462583003` at `1ba9a51`: 10/11 success with
`macos` green, only `media-ocr` failed on its `skipping the` guard catching
the opt-in D-028 test message, fixed in `67cb620` with message `external
HTTPS model download test not run: ...`; run `51466631745` at `376580d`
(code `67cb620`): **11/11 success, 0 failed/cancelled**, including `macos`
and `media-ocr`); `5a1e738` proves external HTTPS
download/Range resume via an opt-in test (D-028 FIXED); `22fb52f` measures the Rust ASR adapter on
30 FLEURS `ar_eg` clips with whisper.cpp 1.9.6-dev (D-025 FIXED: normalized
WER 44.3316% base / 57.0220% tiny, strict 53.8983% / 64.4068%, 30/30 clips
each, independent Python recomputation matched; local gate 2787 tests,
fmt/clippy/rustdoc clean; results in `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`).
Both whisper models trail the CrispASR baselines (14.1156% / 19.8980%); only
two models, one dialect and 30 of 428 clips measured; forced alignment and a
bundled runtime/model remain open. No merge to `main`, no tag.

Wave 20 head `50a15d0` adds the combined AI workspace panel (`workspace.rs`
state machine and `workspace_panel` wiring for Document/Speech/OCR → optional
translation → TTS with cancellation and chaining) and the explicit keyboard
focus ring (`a11y.rs` `FocusTarget`/`focus_ring`, Tab/Shift-Tab with RTL
order, F6 skip-to-editor, focus entry/restore), with 30 new tests; local gate
**2817 passed, 0 failed, 0 ignored over 67 result lines**, fmt/check/clippy
`-D warnings`/rustdoc clean. No merge to `main`, no tag.

**Wave 16 update (2026-12-20/21).** On top of `e804fd0`,
`engineering/wave12-integration` merges E3b (`2db9e12`), U2 (`702fb71`), U6
and U5 (`aaca1eb`), the SAMI YouTube and matrix reconciliation (`2755b17`,
docs at `aee9465`), M2 (`4d6a29a`, merge `93bccab`), U3 (`3700ba8`, merge
`bfe83af`), U4 (`1f37c73`, merge `37b38f5`) and Belle Nuit (`fe2fd3c`, merge
`2726d81`): `misc_formats_m2.rs` adds 11 handlers (Grid 608, InqScribe 1.1,
nVivo transcript, Otter AI transcription, PE2, Smart Titler, TED Caption
2.0 read-only, TSB4 binary read-only, Titra, Wincaps W32 binary read-only
and Zero G), `unknown_subtitle_batch_u3.rs` adds `Unknown 59`–`69` (11
writable text), `unknown_subtitle_batch_u4.rs` adds `Unknown 70`–`80` (11
writable text), and `belle_nuit.rs` adds `Belle Nuit Subtitler` (`.stp`,
writable text). Capability matrix after the closeout: **387 registrations
(364 text, 23 binary; 346 writable, 41 read-only), 387 distinct identifiers
of 429 (42 remain)**. Hosted CI `50709610755` at `aee9465` and `50722051548`
at `5a98c00` are 13/13 green; no merge to `main`, no tag.

Phases are the mission's phases. A phase is closed when its acceptance command
passes on GitHub Actions, not when an agent reports it.

## Phase 0 — Audit and engineering preparation — **CLOSED, re-run at each wave**

| Item | State | Evidence |
|---|---|---|
| Repository state verified | DONE | branch `engineering/wave5-ocr-timeline`, based on `3748444`; the Wave 5 head is `bfe260c`, the Wave 6 code is `3878499` with `7c769d8` |
| Build and tests verified | DONE | **994 tests, 0 failed, 0 ignored** at `3878499`; fmt/check/clippy/doc all exit 0 (`AUDIT/CURRENT_STATE.md`) |
| Documentation drift reconciled | DONE | `CURRENT_STATE_REPORT.md`, `TECHNICAL_DEBT.md`, `IMPLEMENTATION_STATUS.md`, `AGENT_TASK_REGISTRY.md` rewritten at this head |
| Toolchain documented | DONE | `AUDIT/DEVELOPMENT_TOOLCHAIN.md` |
| Model availability measured | DONE | `AUDIT/MODEL_AVAILABILITY.md`; 33 catalog models read, inference needs a key |
| Baseline established | DONE | 678 tests / 35 of 429 identifiers / 9,328 desktop lines |

## Phase 1 — Core reliability and format parity — **IN PROGRESS**

| # | Work | State at this head | Acceptance |
|---|---|---|---|
| 1.1 | Final Cut Pro XML family (22 C# identifiers) | **DONE** — `fcp_xmeml` and `fcp_fcpxml` cover the xmeml v5 base with Test, Test2 and read-only Image, and FCPXML 1.2–1.14 with the X, Name, Gap, Captions and chapter-marker shapes; D-063 | every variant detected and round-tripped |
| 1.2 | NLE and web marker formats: AvidDvd, AvidLocationMarkers, AdobePremiereMarkersCsv, AdobePremierePrProj, Spt, Sptx, SubUrbia, YouTubeChapters, YouTubeTimedText (9) | **DONE** at `3812463` | each has a detection test, a parse test, a round trip and a negative test; 295 module tests. The coordinator removed the module declaration while integrating, before the module arrived; it is registered again and the CLI opens and converts a `.ytt` file |
| 1.3 | Netflix TTML profiles: NetflixTimedText, NetflixImsc11Japanese (2) | **DONE** at `4421189` | same, and no theft from the generic TTML family; the two registrations sit behind the EBU-TT readers so `.xml` still writes EBU-TT-D |
| 1.4 | Registry integration, ordering and shared-extension identity | **DONE** — `FormatRegistry::all()` order is asserted by the registry test, every registered writer passes the cross-registry round trip, and desktop Save-As by extension is covered by D-010/D-011. D-026 is closed at `4af3089`: a committed JSON matrix is compared field by field with both registries, and the test refuses a stale row, count or order |
| 1.5 | Remaining P0 core rows | **PARTIAL** — Matroska chapters landed at `bb28108` with detection, read, write, round-trip, malformed-input and fixture-parity tests. DVB Teletext landed at `891d480` on the Wave 10 branch; PAC/UniPac landed in PR #23. The P0 aliases and the format long tail remain | per-family tests; the live per-identifier list is `AUDIT/FEATURE_PARITY.md` |
| 1.6 | Remaining P1 broadcast and web rows | NOT STARTED | per-family tests; the live per-identifier list is `AUDIT/FEATURE_PARITY.md` |
| 1.7 | P2 long tail (11 identifiers remain in total) | **DONE** — Wave 11 added the CSV family, TSV, chapter text formats and the five Sony DVD Architect variants at `45dcf76`; Wave 12 added **56 registrations in 21 modules** at `e22c2eb`; Wave 13 adds AWS Transcribe JSON and CCExtractor Timed Transcript at `6db464c`; Wave 14/15 add **167 registrations in 21 modules** at `afaf8fa` (JSON family, heavy, XML/image, unknown, transcript, line-oriented text, packs A/B/C/E2; pack D rejected); Wave 16 adds E3b, U2, U6, U5, `SamiYouTube`, M2 (Grid 608, InqScribe 1.1, nVivo transcript, Otter AI transcription, PE2, Smart Titler, TED Caption 2.0, TSB4, Titra, Wincaps W32 and Zero G), U3 (`Unknown 59`–`69`), U4 (`Unknown 70`–`80`) and Belle Nuit Subtitler (`.stp`); Wave 17 adds named formats A (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant`, read-only `CaptionsInc`), named batch B (`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte`), CANVASs SSTG1 (`.sdb`), the read-only Blu-ray TextST reader (`.m2ts`), Unknown 37–47, the read-only `ARIB` B-36/B24 reader and Unknown 103–108; 418 registrations (394 text, 24 binary; 371 writable, 47 read-only), 418 distinct identifiers of 429 are covered (11 remain: 8 helper/base and 3 intentionally unregistered, so no registered C# format remains) | per-family tests; the priority column of `AUDIT/FEATURE_PARITY.md` is the work queue |
| 1.8 | Validation spacing in start-time order and the 24 ms default gap (D-053) | **DONE** at `023dd5f` | the spacing walk is a stable sort by start time, the short-gap repair walks the same order, `min_gap_ms` defaults to 24 ms, and 51 engine tests plus the desktop suite pass; the render cost is still unmeasured and no fixer reorders the document |

Ordering rule inside this phase: P0 before P1 before P2; within a tier, the
family with the most C# identifiers per module first, because one module and
one test set covers the most identifiers.

## Phase 2 — Desktop application — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 2.1 | Editing shell, panels, undo/redo, preferences, batch converter, recovery, drag-and-drop, burn-in, OCR, translation and audio sync | DONE | 233 desktop tests at `6db464c` (pushed as draft PR #43; hosted runs recorded in `AUDIT/CURRENT_STATE.md`); the wave-7 `desktop` job is green in CI `49444685067` at `90edeba` |
| 2.2 | Media playback and audio output (D-018) | **PARTIAL** | `video-engine` decodes RGBA frame streams through ffmpeg into a bounded `FrameQueue` with timestamps, backpressure and cancellation (`406eac3`, nine playback tests); Wave 14 adds the playback transport (`0f515f0`, `crates/media-pipeline/src/player.rs`, 9 tests) and wires it to the desktop play/pause/stop/seek controls with a discovered `aplay`/`paplay`/`pw-play` process sink or `NullAudioSink` fallback; audible output on real hardware is unverified |
| 2.3 | Combined AI workspace (ASR, OCR, translation, TTS in one flow) | **DONE** (code at `50a15d0`; hosted CI pending in `AUDIT/CURRENT_STATE.md`) | one panel drives all four: `apps/desktop/src/workspace.rs` (`Source` Document/Speech/OCR, `Stage` Transcribe/Recognize/Translate/Synthesize, `Plan::validate`, `Sequence`, `subtitle_from_cues`, `synthesis_text`, `check_synthesis_text`; 8 tests) and `apps/desktop/src/app.rs` (`workspace_panel`, `run_workspace`/`start_workspace_stage`/`advance_workspace`/`fail_workspace`/`cancel_workspace`, source stages replace the document as one undo step, completions chain only while their stage is active, a busy standalone stage is refused); TTS executes the existing real local backend (`espeak-ng` integration test and hosted `media-ocr`), the ASR adapter matches real `whisper.cpp` v1.9.6 and passes an env-gated real test locally with tiny/base models (hosted CI skips loudly); complex sequence covered by 11 workspace app tests and 8 state-machine tests; no GUI window run, but locally the stage validators and chaining are exercised through `DesktopApp::update` |
| 2.4 | Arabic RTL and localization | DONE | `en`/`ar` language picker in Preferences persists immediately; both catalogues carry 537 message IDs; RTL layout helpers in `crates/ui-components/src/rtl.rs` drive window/row ordering and control alignment at `e22c2eb`; keyboard-only accessibility is tracked under 2.5 |
| 2.5 | Accessibility and responsive behaviour | **PARTIAL** (code at `50a15d0`) | Wave 20 adds the explicit keyboard focus ring: `apps/desktop/src/a11y.rs` (`FocusTarget` stable `focus.*` ids for every accessible text input, `focus_ring`/`ordered_focus_ring`/`adjacent_target`/`panel_entry_target`, `tab_direction`, `is_editor_skip_shortcut`; 8 new tests), `app.rs` binds `.id(...)` on every text input (29 call sites including the preferences shortcut loop), handles Tab/Shift-Tab (RTL-reversed in Arabic), F6 skip-to-editor, focus-into-panel on open and focus-back-to-editor when a panel owning the focused input closes, and covers the ring with app tests; `AUDIT/ACCESSIBILITY_AUDIT.md` records APP-01/02/03/06 as addressed in code and APP-04 (native dialog focus) / APP-05 (screen-reader announcement) as unverified, because Iced 0.14 has no button focus or live-region tree. No real keyboard-only GUI session has been run on a display |

## Phase 3 — Media pipeline — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 3.1 | ffprobe metadata, ffmpeg waveform, RGBA still, timeline, burn-in | DONE | real ffmpeg tests; hosted media tests pass |
| 3.2 | Playback and audio output | **PARTIAL** | `decode_frame_stream` / `decode_frame_stream_with` decode real RGBA frames with `showinfo` timestamps at `406eac3`; the desktop play/pause/stop/seek transport (`0f515f0`) drives the playback engine with a discovered process audio sink or null fallback; audible output on real hardware is unverified (see 2.2) |
| 3.3 | Embedded subtitle extraction and container handling | DONE | track listing, selection and text extraction landed in wave 3; a bitmap track is refused with the OCR reason; a real end-to-end test extracts and re-reads a track |
| 3.4 | Keyframe extraction | DONE, limited | `keyframe_times` lists every keyframe and `extract_frame_png` returns a validated frame at any timestamp; the embedded OCR pass samples one frame at the midpoint of up to 500 eligible cues in document order. Wave 12 adds a bounded sweep (`sweep_keyframe_times`, `SweepBounds`, `MAX_SWEEP_PROPOSALS = 500`) that proposes cue starts from listed keyframes; the desktop Accept inserts empty-text cues as one undo step and extracts no frame |
| 3.5 | Constant-offset audio sync and linear drift correction | DONE, limited | `detect_sync_offset` and `analyze_sync_waveform` score ±30 s at waveform-bucket steps against an adaptive speech mask, refuse an unclear peak with typed errors, and are wired to the media panel as one undoable "Shift all cues"; `detect_drift` and `analyze_drift_waveform` search the early and late cue halves independently and suggest a linear correction only when both peaks are clear, the drift is at least 100 ms and linear coverage beats the best constant shift by at least 2%, applied as one undoable "Correct drift" with interpolation between anchors and clamping outside them. 29 sync/drift module tests (8 drift), 2 document drift tests, 7 drift wiring tests and one offset-format test; a real ffmpeg-decoded WAV verifies linear drift. No forced alignment or word timings |

## Phase 4 — AI provider runtime — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 4.1 | Traits, gate, invoker, router, model store, downloader, one adapter | DONE | 53 ai-orchestrator tests, 41 model-manager tests |
| 4.2 | Hosted NVIDIA providers wired to the same traits | BLOCKED | needs an API key; `AUDIT/MODEL_AVAILABILITY.md` records the catalog and the 401 result |
| 4.3 | OS keyring secret storage (D-058) | DONE | a token is stored, read and removed through the `CredentialSource` seam; 18 cloud-providers tests use a fake store and the desktop wiring is pinned |
| 4.4 | Live provider validation | BLOCKED | needs a throwaway key in a protected job |

## Phase 5 — Advanced AI workflows — **BLOCKED on licensed runtimes**

Arabic ASR with a reproducible benchmark, VAD, diarization, forced alignment,
word-level timestamps, OCR of already-timed video frames, context-aware
translation, TTS. Image OCR, per-cue video OCR, a global constant-offset
audio sync and a two-point linear drift correction run now; ASR, VAD,
diarization, forced alignment and word-level
timestamps remain blocked until a licensed runtime and model are available;
TTS now runs locally through a discovered `piper` or `espeak-ng` (proven with
`espeak-ng 1.52.0`), and the ASR adapter is proven locally against a built
`whisper.cpp` v1.9.6 with an English speech fixture (hosted CI skips the real
ASR test loudly); Wave 19 `22fb52f` adds a measured Arabic result on 30 FLEURS
`ar_eg` clips through the Rust adapter with whisper.cpp base/tiny
(`AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`; D-025 FIXED), while the
original repository's artifacts remain separate figures in
`AUDIT/ASR_ENGINE_EVALUATION.md`.

## Phase 6 — Professional quality and release — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 6.1 | Cross-platform gates on Ubuntu, Windows, macOS | DONE for compile and test | 13/13 CI jobs in `50511684488` at `6db464c` (check, test and clippy on Ubuntu, Windows and macOS, plus fmt, desktop, media-ocr and benchmark); the first push at `f8e6237` failed only two model-manager TLS tests on macOS/Windows, fixed at `6db464c` |
| 6.2 | Dependency and licence review | DONE | cargo-audit and cargo-deny |
| 6.3 | Benchmark evidence | DONE, limited | `scripts/benchmark_cli.py` now covers info/edit/repair/convert at 100/1,000/10,000 cues with an optional median threshold (`3e3d922`), thin LTO is in the release profile and a `benchmark` CI job publishes metrics; `AUDIT/BENCHMARK_RESULTS.md` holds Wave 12 debug info/convert measurements at `37675b2`; no Criterion benches or desktop timing |
| 6.4 | Installers and signing | NOT STARTED | a hosted artifact verified end to end |
| 6.5 | Tag-gated publication | NOT STARTED | SHA256SUMS and an attestation exist |
| 6.6 | User and developer documentation | DONE | `docs/USER_GUIDE.md` documents the desktop workflow, side panels, preferences, localization/RTL, shortcuts, CLI and formats; README, CHANGELOG and AUDIT/ reconcile at `6db464c` |

## Prioritized remaining work — P0 to P3

This is the live queue after Wave 6. Every item names the evidence that keeps
it open; an item moves only when its acceptance check passes at a named head.

### P0 — release blockers

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P0.1 | Push the branch and run hosted CI, Security, Fuzz and Release at the new head — **DONE at `90edeba`; Wave 13 pushed as draft PR #43 at `c3cc6a6`** | CI `49444685067` is 11/11 green; Security `49445073771` is 5/5 green; Fuzz `49445079485` passes; Release `49445084889` builds all four targets plus the SBOM and correctly skips the tag-gated publication, all at the wave-7 head `90edeba`. Wave 13 at `6db464c` is pushed as draft PR #43: local gates pass (1890 tests; strict media-ocr-equivalent 1816; fmt/clippy/rustdoc clean; audit/deny exit 0; gitleaks 352 commits / 8.44 MB no leaks) and hosted runs at `6db464c`: CI `50511684488` 13/13 green, Security `50511692724` 5/5 green, Fuzz `50511699137` green, Release `50511705361` green (four builds, SBOM, publish skipped by design). Wave 14/15 at `afaf8fa` passes local gates (2394 tests; strict 2319; fmt/clippy/rustdoc clean; audit/deny exit 0; gitleaks 389 commits / 10.33 MB no leaks); the remote PR #43 head `c3cc6a6` passes CI `50628542062` 13/13, and `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green | No release can be called green from local evidence alone | push authorization, GitHub Actions | Low | all four workflows green at the pushed head, run IDs recorded | maintainer |
| P0.2 | Rotate the exposed Google Lens credential (D-015) | documented in `DEFECT_REGISTER.md`; the secret is not in this tree | an exposed credential remains valid until rotated | account owner | Low | old credential revoked, new one stored only in the approved secret store | owner |
| P0.3 | Produce a signed installer with provenance (D-019) | no installer, signature or attestation exists; the `release` job is tag-gated | users cannot verify what they install | signing identity, packaging work, P0.1 | High | a clean machine installs the signed artifact and verifies its provenance | release engineer |

### P1 — core product and stability

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P1.1 | Remaining P0/P1 format families (11 of 429 identifiers remain, none a registered format) | `FEATURE_PARITY.md` priority column; 418 distinct identifiers are covered at Wave 17/18 (418 registrations); the 11 remaining are 8 helper/base identifiers and 3 formats C# leaves unregistered | no registered format remains | per-family fixtures and tests | High, incremental | each claimed family has detection, read, write and round-trip tests | format engineer |
| P1.2 | Video playback and audio output (D-018) | `406eac3` adds RGBA frame streaming in `video-engine`/`media-pipeline` (real ffmpeg decode, `showinfo` timestamps, bounded `FrameQueue`, cancellation); Wave 14 adds the playback transport (`0f515f0`, `crates/media-pipeline/src/player.rs`, 9 tests) with sink pre-checks and clock re-anchor; the desktop play/pause/stop/seek controls drive it with a discovered `aplay`/`paplay`/`pw-play` process sink or `NullAudioSink` fallback; audible output on real hardware is unverified | the editor cannot review timing against the picture | a decoder/render design that does not block the UI | High | play, pause, seek and audio output work without freezing the render thread | desktop engineer |
| P1.3 | Real ASR, TTS and forced alignment | `align_to_audio` returns an honest `Decode` refusal; TTS runs through discovered `piper`/`espeak-ng` with a real espeak-ng 1.52.0 English/Arabic integration test; the ASR adapter matches real `whisper-cli` v1.9.6, an env-gated integration test transcribes a committed speech clip locally with tiny/base models (hosted CI skips loudly; D-104 fixed at `32b75e7`), and Wave 19 `22fb52f` measures 30 FLEURS `ar_eg` clips with whisper.cpp base/tiny (normalized WER 44.3316% / 57.0220%, D-025 FIXED; larger models, other dialects and the remaining clips unmeasured) | forced alignment, larger-model/dialect quality and a bundled runtime/model are not verified | licensed runtimes, model provenance, hardware | High | a real backend transcribes/synthesises/aligns a known fixture and the result is reproducible | AI runtime engineer |
| P1.4 | Windows and macOS desktop runtime verification | both targets compile and test in CI; no window is launched there | platform behaviour is unmeasured | hosted runners with a display or a documented headless smoke path | Medium | startup and open/save verified on each platform, recorded with the run | QA engineer |

### P2 — compatibility, UX and performance

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P2.1 | Drift correction and word-level timing | Wave 9 adds two-point linear drift measurement (`detect_drift` / `analyze_drift_waveform`) and an undoable desktop "Measure drift" / "Correct drift" flow, proven on a real ffmpeg-decoded WAV; word-level timing remains unbuilt | long films whose subtitle drift changes over time stay misaligned without a correction; word timing is still missing | P1.3 for word timing | High | a two-point drift correction is undoable and a measured fixture improves (met for linear drift); word timing remains | algorithm engineer |
| P2.2 | Large-file and conversion benchmarks | Wave 12 adds `scripts/benchmark_cli.py` and `AUDIT/BENCHMARK_RESULTS.md` with debug CLI `info`/`convert` numbers at 100/1,000/10,000 cues (5 runs each) on `37675b2` and an optional `--max-median-ms` threshold; Wave 13 adds `edit`/`repair` CLI commands and extends the harness to info/edit/repair/convert at 100/1,000/10,000 cues with a median threshold, thin LTO release profile and a `benchmark` CI job (`3e3d922`); no desktop timing or Criterion benches | no CI regression threshold for large subtitles | a benchmark fixture set and CI wiring | Medium | repeatable numbers for open, edit, save and convert, with a threshold | performance engineer |
| P2.3 | Arabic RTL UI, localization and accessibility | Wave 12 adds the persisted `en`/`ar` language picker, 537 message IDs per catalogue and RTL layout wiring (`logical_index_at`, `aligns_right`, `row_order`, `TextDirection`, `is_dismiss_key`) that drives window/row ordering, control alignment and bare-Escape dismissal at `e22c2eb`; Wave 14 adds `apps/desktop/src/a11y.rs` (14 tests, `10812e2`, `4ee1fd3`) with panel-state and Escape-dismissal helpers, fixes duplicate shortcut bindings and language subtag parsing, and writes `AUDIT/ACCESSIBILITY_AUDIT.md`; Wave 20 `50a15d0` adds the explicit focus ring (`FocusTarget` stable ids, Tab/Shift-Tab with RTL order, F6 skip-to-editor, focus entry/restore) with 8 more a11y tests and 14 app tests, closing APP-01/02/03/06 in code while APP-04 (native dialog focus) and APP-05 (screen-reader announcement) remain unverified; a real keyboard-only GUI and screen-reader pass are still unrun | keyboard-only users are partially served by the explicit ring but lack button focus, native-dialog proof and live announcements | translation review, accessibility audit | Medium | locale switch, RTL layout and a keyboard-only pass | UX engineer |
| P2.4 | Batch converter and settings screens | **Done at `e22c2eb`**: `apps/desktop/src/batch.rs` (16 tests) plans and runs batches with atomic writes, collision/missing-input refusals, overwrite opt-in and one outcome per file; the panel exposes queue, target, output and overwrite; batch defaults persist in `preferences.json`; 233 desktop tests | desktop users no longer fall back to the CLI | none | Medium | a batch run reports per-file outcomes and settings persist | desktop engineer |
| P2.5 | Keyframe sweep and keyframe-driven cue discovery | **Done at `e22c2eb`**: `sweep_keyframe_times` with `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500` proposes ascending cue starts from listed keyframes; the desktop Propose/Accept/Dismiss flow accepts them as empty-text cues in one undo step, refuses a stale sweep and extracts no frame | playback transport is wired with a discovered process sink or null fallback; audible hardware output unverified (P1.2) | none | Medium | a bounded sweep proposes times and a user accepts them as one undo step | media engineer |

### P3 — optional and future

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P3.1 | Format long tail beyond the P0/P1 rows | **DONE** — no registered C# format remains: 418 of 429 identifiers (418 registrations, 418 distinct) at Wave 17/18; the remaining 11 are 8 helper/base identifiers and 3 formats C# itself leaves unregistered (D-016) | completeness closed for registered formats | — | — | no registered C# format left | format engineer |
| P3.2 | GPU inference and diarization | GPU descriptors exist; no executing GPU backend or diarization model | faster local AI and speaker labels | licensed models, GPU access | High | a measured GPU run and a diarization fixture | AI runtime engineer |
| P3.3 | Auto-update and rollback | no updater exists | manual upgrades only | signed artifacts, P0.3 | Medium | update and rollback verified from a clean install | release engineer |
| P3.4 | SonarCloud quality-gate access | the check is cancelled and cannot be inspected without a token | external quality signal is missing | account access | Low | the gate is green or its exact findings are recorded | maintainer |

## Sequencing for the next execution batch

1. Wave 14/15 on `engineering/wave12-integration` at `afaf8fa` passes the local
   gates (2394 tests; strict media-ocr-equivalent 2319; `subtitle-formats`
   1442; fmt/clippy/rustdoc clean; audit/deny exit 0; gitleaks 389 commits /
   10.33 MB no leaks) and is pushed as draft PR #43 at `c3cc6a6`; hosted CI
   `50628542062` at `c3cc6a6` is 13/13 green. `afaf8fa` was pushed with docs at `e804fd0`, where CI
   `50671632258` is 13/13 green, Security `50671978368` 5/5, Fuzz
   `50671984727` and Release `50671994762` 6/6 are green; Wave 16 format
   packs are being merged on top. The last full
   hosted-green set before it is Wave 13 at `6db464c` (CI `50511684488` 13/13,
   Security `50511692724` 5/5, Fuzz `50511699137`, Release `50511705361`). No
   merge happens without maintainer authorization.
2. Take the remaining P0/P1 format rows with the same agent pattern. Wave 14's
   line-oriented text modules (`73942a2`, `eafee1b`, `ea9088c`) and Wave 15's
   packs A/B/C/E2 (`afaf8fa`, `8d8c8d8`, `926013a`, `3a50ef8`) are the latest
   worked examples; pack D was rejected for stubs and TODO loaders; the
   priority column ranks what comes next.
3. Keep `FEATURE_PARITY.md`, `IMPLEMENTATION_STATUS.md`, `README.md`,
   `CHANGELOG.md` and this page at the measured identifier and test counts;
   `AUDIT/FORMAT_CAPABILITY_MATRIX.json` now fails the suite when it drifts.
4. Phase 4 item 4.4's local harness work and the media playback design;
   Wave 20 completes 2.3 and leaves 2.5 partial (native-dialog focus and
   screen-reader announcements need platform and display validation).
5. When a licensed runtime and model arrive, replace the `align_to_audio` stub
   with a real forced aligner and add the Arabic ASR benchmark.
6. P0.2 (rotate the exposed Google Lens credential) remains an account-owner
   action and cannot be closed from this repository.