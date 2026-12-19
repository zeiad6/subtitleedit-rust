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
| 1.7 | P2 long tail (337 identifiers remain in total) | **PARTIAL** — Wave 11 adds the CSV family, TSV, chapter text formats and the five Sony DVD Architect variants at `45dcf76`; 92 distinct identifiers of 429 are covered | per-family tests; the priority column of `AUDIT/FEATURE_PARITY.md` is the work queue |
| 1.8 | Validation spacing in start-time order and the 24 ms default gap (D-053) | **DONE** at `023dd5f` | the spacing walk is a stable sort by start time, the short-gap repair walks the same order, `min_gap_ms` defaults to 24 ms, and 51 engine tests plus the desktop suite pass; the render cost is still unmeasured and no fixer reorders the document |

Ordering rule inside this phase: P0 before P1 before P2; within a tier, the
family with the most C# identifiers per module first, because one module and
one test set covers the most identifiers.

## Phase 2 — Desktop application — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 2.1 | Editing shell, panels, undo/redo, preferences, recovery, drag-and-drop, burn-in, OCR, translation and audio sync | DONE | 194 desktop tests; the `desktop` job is green in CI `49444685067` at `90edeba`; the wave-7 test and format changes are local until the final head is pushed |
| 2.2 | Media playback and audio output (D-018) | NOT STARTED | a play path that does not block the render thread |
| 2.3 | Combined AI workspace (ASR, OCR, translation, TTS in one flow) | NOT STARTED | one panel drives all four |
| 2.4 | Arabic RTL and localization | PARTIAL | the shell renders Arabic subtitles; no locale switch |
| 2.5 | Accessibility and responsive behaviour | NOT STARTED | keyboard-only operation verified |

## Phase 3 — Media pipeline — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 3.1 | ffprobe metadata, ffmpeg waveform, RGBA still, timeline, burn-in | DONE | real ffmpeg tests; hosted media tests pass |
| 3.2 | Playback and audio output | NOT STARTED | see 2.2 |
| 3.3 | Embedded subtitle extraction and container handling | DONE | track listing, selection and text extraction landed in wave 3; a bitmap track is refused with the OCR reason; a real end-to-end test extracts and re-reads a track |
| 3.4 | Keyframe extraction | DONE | `keyframe_times` lists every keyframe and `extract_frame_png` returns a validated frame at any timestamp; the embedded OCR pass samples one frame at the midpoint of up to 500 eligible cues in document order |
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
diarization, forced alignment, word-level
timestamps and TTS remain blocked until a licensed runtime and model are
available; `AUDIT/ASR_ENGINE_EVALUATION.md` carries the figures from the
original repository's artifacts, which are not this build's results.

## Phase 6 — Professional quality and release — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 6.1 | Cross-platform gates on Ubuntu, Windows, macOS | DONE for compile and test | 11/11 CI jobs in `49444685067` at `90edeba`; the wave-7 head is re-run before hand-off |
| 6.2 | Dependency and licence review | DONE | cargo-audit and cargo-deny |
| 6.3 | Benchmark evidence | NOT STARTED | `AUDIT/BENCHMARK_RESULTS.md` filled with measured numbers |
| 6.4 | Installers and signing | NOT STARTED | a hosted artifact verified end to end |
| 6.5 | Tag-gated publication | NOT STARTED | SHA256SUMS and an attestation exist |
| 6.6 | User and developer documentation | PARTIAL | README and AUDIT/ reconcile at this head; no user guide |

## Prioritized remaining work — P0 to P3

This is the live queue after Wave 6. Every item names the evidence that keeps
it open; an item moves only when its acceptance check passes at a named head.

### P0 — release blockers

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P0.1 | Push the branch and run hosted CI, Security, Fuzz and Release at the new head — **DONE at `90edeba`** | CI `49444685067` is 11/11 green; Security `49445073771` is 5/5 green; Fuzz `49445079485` passes; Release `49445084889` builds all four targets plus the SBOM and correctly skips the tag-gated publication. The wave-7 commits after `90edeba` are local and need the same run at the final head | No release can be called green from local evidence alone | push authorization, GitHub Actions | Low | all four workflows green at the pushed head, run IDs recorded | maintainer |
| P0.2 | Rotate the exposed Google Lens credential (D-015) | documented in `DEFECT_REGISTER.md`; the secret is not in this tree | an exposed credential remains valid until rotated | account owner | Low | old credential revoked, new one stored only in the approved secret store | owner |
| P0.3 | Produce a signed installer with provenance (D-019) | no installer, signature or attestation exists; the `release` job is tag-gated | users cannot verify what they install | signing identity, packaging work, P0.1 | High | a clean machine installs the signed artifact and verifies its provenance | release engineer |

### P1 — core product and stability

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P1.1 | Remaining P0/P1 format families (337 of 429 identifiers) | `FEATURE_PARITY.md` priority column; 92 distinct identifiers are covered after Wave 11 | common formats still convert through another tool or not at all | per-family fixtures and tests | High, incremental | each claimed family has detection, read, write and round-trip tests | format engineer |
| P1.2 | Video playback and audio output (D-018) | the media panel has a still, waveform and timeline but no play path | the editor cannot review timing against the picture | a decoder/render design that does not block the UI | High | play, pause, seek and audio output work without freezing the render thread | desktop engineer |
| P1.3 | Real ASR, TTS and forced alignment | `align_to_audio` returns an honest `Decode` refusal; ASR/TTS report no backend | the AI workspace is translation and OCR only | licensed runtimes, model provenance, hardware | High | a real backend transcribes/synthesises/aligns a known fixture and the result is reproducible | AI runtime engineer |
| P1.4 | Windows and macOS desktop runtime verification | both targets compile and test in CI; no window is launched there | platform behaviour is unmeasured | hosted runners with a display or a documented headless smoke path | Medium | startup and open/save verified on each platform, recorded with the run | QA engineer |

### P2 — compatibility, UX and performance

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P2.1 | Drift correction and word-level timing | Wave 9 adds two-point linear drift measurement (`detect_drift` / `analyze_drift_waveform`) and an undoable desktop "Measure drift" / "Correct drift" flow, proven on a real ffmpeg-decoded WAV; word-level timing remains unbuilt | long films whose subtitle drift changes over time stay misaligned without a correction; word timing is still missing | P1.3 for word timing | High | a two-point drift correction is undoable and a measured fixture improves (met for linear drift); word timing remains | algorithm engineer |
| P2.2 | Large-file and conversion benchmarks | `BENCHMARK_RESULTS.md` has no measured run | no regression threshold for large subtitles | a benchmark fixture set | Medium | repeatable numbers for open, edit, save and convert, with a threshold | performance engineer |
| P2.3 | Arabic RTL UI, localization and accessibility | the shell resolves strings through the Arabic/English catalogue with a persisted language switch; W10-02 wires all desktop panels and the status/error boundaries through the localization helpers (merged at `0b2ce33`); no keyboard-only audit | non-English and keyboard users are underserved | translation review | Medium | locale switch, RTL layout and a keyboard-only pass | UX engineer |
| P2.4 | Batch converter and settings screens | the CLI has batch conversion; the desktop has no batch or settings screen | desktop users fall back to the CLI | none | Medium | a batch run reports per-file outcomes and settings persist | desktop engineer |
| P2.5 | Keyframe sweep and keyframe-driven cue discovery | keyframes are listed, but no sweep proposes times and no keyframe pass creates cues | manual timing work remains | none | Medium | a bounded sweep proposes times and a user accepts them as one undo step | media engineer |

### P3 — optional and future

| # | Work | Evidence | Impact | Dependencies | Complexity | Acceptance | Owner |
|---|---|---|---|---|---|---|---|
| P3.1 | Format long tail beyond the P0/P1 rows | 337 identifiers remain; the tail is rare formats | completeness, not daily use | the per-family pattern | High, incremental | each family meets the same test bar | format engineer |
| P3.2 | GPU inference and diarization | GPU descriptors exist; no executing GPU backend or diarization model | faster local AI and speaker labels | licensed models, GPU access | High | a measured GPU run and a diarization fixture | AI runtime engineer |
| P3.3 | Auto-update and rollback | no updater exists | manual upgrades only | signed artifacts, P0.3 | Medium | update and rollback verified from a clean install | release engineer |
| P3.4 | SonarCloud quality-gate access | the check is cancelled and cannot be inspected without a token | external quality signal is missing | account access | Low | the gate is green or its exact findings are recorded | maintainer |

## Sequencing for the next execution batch

1. The wave-5/6 branch was pushed as draft PR #12. CI `49444685067` is 11/11,
   Security `49445073771` is 5/5, Fuzz `49445079485` passes and Release
   `49445084889` builds four targets plus the SBOM at `90edeba`. The wave-7
   batch (strict external-tool failures, the machine-readable capability
   matrix, Matroska chapters) is then pushed and the same four workflows run
   at the final head; no merge happens without maintainer authorization.
2. Take the remaining P0/P1 format rows with the same agent pattern. DVB
   Teletext (`891d480`) and PAC/UniPac (PR #23) are the worked examples; the
   priority column ranks what comes next.
3. Keep `FEATURE_PARITY.md`, `IMPLEMENTATION_STATUS.md`, `README.md`,
   `CHANGELOG.md` and this page at the measured identifier and test counts;
   `AUDIT/FORMAT_CAPABILITY_MATRIX.json` now fails the suite when it drifts.
4. Phase 2 and Phase 4 items that need no new credentials: 2.3, 4.4's local
   harness work, and the media playback design.
5. When a licensed runtime and model arrive, replace the `align_to_audio` stub
   with a real forced aligner and add the Arabic ASR benchmark.
6. P0.2 (rotate the exposed Google Lens credential) remains an account-owner
   action and cannot be closed from this repository.