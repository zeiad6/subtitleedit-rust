# Updated Roadmap — ZeidexSoft Subtitle Edit (Rust)

Snapshot 2026-12-13 at `1786c8a`. This supersedes `MASTER_COMPLETION_PLAN.md`
as the live ordering of work; that page remains as the wave-2 record. The state
of every row is measured, not asserted: the evidence column names the command
or file.

Phases are the mission's phases. A phase is closed when its acceptance command
passes on GitHub Actions, not when an agent reports it.

## Phase 0 — Audit and engineering preparation — **CLOSED, re-run at each wave**

| Item | State | Evidence |
|---|---|---|
| Repository state verified | DONE | `1786c8a`, clean tree, branch `engineering/completion-wave-2` |
| Build and tests verified | DONE | 913 tests, 0 failed at the wave-3 head; fmt/check/clippy/test/doc all exit 0 (`AUDIT/CURRENT_STATE.md`) |
| Documentation drift reconciled | DONE | `CURRENT_STATE_REPORT.md`, `TECHNICAL_DEBT.md`, `IMPLEMENTATION_STATUS.md`, `AGENT_TASK_REGISTRY.md` rewritten at this head |
| Toolchain documented | DONE | `AUDIT/DEVELOPMENT_TOOLCHAIN.md` |
| Model availability measured | DONE | `AUDIT/MODEL_AVAILABILITY.md`; 33 catalog models read, inference needs a key |
| Baseline established | DONE | 678 tests / 35 of 429 identifiers / 9,328 desktop lines |

## Phase 1 — Core reliability and format parity — **IN PROGRESS**

| # | Work | State at this head | Acceptance |
|---|---|---|---|
| 1.1 | Final Cut Pro XML family (24 C# identifiers) | IN PROGRESS (`feature/format-fcp-xml`); the agent produced no module, so the branch is empty and the identifiers remain in the backlog | every variant detected and round-tripped |
| 1.2 | NLE and web marker formats: AvidDvd, AvidLocationMarkers, AdobePremiereMarkersCsv, AdobePremierePrProj, Spt, Sptx, SubUrbia, YouTubeChapters, YouTubeTimedText (9) | **DONE** at `3812463` | each has a detection test, a parse test, a round trip and a negative test; 295 module tests. The coordinator removed the module declaration while integrating, before the module arrived; it is registered again and the CLI opens and converts a `.ytt` file |
| 1.3 | Netflix TTML profiles: NetflixTimedText, NetflixImsc11Japanese (2) | **DONE** at `4421189` | same, and no theft from the generic TTML family; the two registrations sit behind the EBU-TT readers so `.xml` still writes EBU-TT-D |
| 1.4 | Registry integration, ordering and shared-extension identity | PENDING, owned by MAIN | `FormatRegistry::all()` order asserted by its unit test; desktop Save-As by extension still passes |
| 1.5 | Remaining P1 broadcast rows (38 identifiers, minus 1.2/1.3) | NOT STARTED | per-family tests |
| 1.6 | Remaining 20 P0 identifiers | NOT STARTED | per-family tests |
| 1.7 | Long tail: 358 P2 identifiers | NOT STARTED | per-family tests |
| 1.8 | Validation spacing in start-time order and the 24 ms default gap (D-053) | **DONE** at `023dd5f` | the spacing walk is a stable sort by start time, the short-gap repair walks the same order, `min_gap_ms` defaults to 24 ms, and 51 engine tests plus the desktop suite pass; the render cost is still unmeasured and no fixer reorders the document |

Ordering rule inside this phase: P0 before P1 before P2; within a tier, the
family with the most C# identifiers per module first, because one module and
one test set covers the most identifiers.

## Phase 2 — Desktop application — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 2.1 | Editing shell, panels, undo/redo, preferences, recovery, drag-and-drop, burn-in, OCR and translation | DONE | 158 desktop tests; hosted desktop job green at `e11e96b`; the OCR timing pass is local-only until CI runs the new head |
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
| 3.4 | Keyframe extraction | DONE | `keyframe_times` lists every keyframe and `extract_frame_png` returns a validated frame at any timestamp; the OCR pass samples one frame per cue |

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
translation, TTS. Image OCR and per-cue video OCR run now; the rest is blocked
until a runtime and model are available; `AUDIT/ASR_ENGINE_EVALUATION.md`
carries the figures from the original repository's artifacts, which are not
this build's results.

## Phase 6 — Professional quality and release — **PARTIAL**

| # | Work | State | Acceptance |
|---|---|---|---|
| 6.1 | Cross-platform gates on Ubuntu, Windows, macOS | DONE for compile and test | 11/11 CI jobs at `78794eb` |
| 6.2 | Dependency and licence review | DONE | cargo-audit and cargo-deny |
| 6.3 | Benchmark evidence | NOT STARTED | `AUDIT/BENCHMARK_RESULTS.md` filled with measured numbers |
| 6.4 | Installers and signing | NOT STARTED | a hosted artifact verified end to end |
| 6.5 | Tag-gated publication | NOT STARTED | SHA256SUMS and an attestation exist |
| 6.6 | User and developer documentation | PARTIAL | README and AUDIT/ reconcile at this head; no user guide |

## Sequencing for the next execution batch

1. Integrate 1.1–1.3 into `main`'s branch, with registry order, the
   shared-extension identity tests, and desktop Save-As tests for each new
   extension.
2. Re-run the seven gates, push, and record the hosted CI, Security, Fuzz and
   Release run IDs.
3. Update `FEATURE_PARITY.md`, `IMPLEMENTATION_STATUS.md`, `README.md`,
   `CHANGELOG.md` and this page to the new identifier count.
4. Then take 1.5 (remaining P1) with the same agent pattern.
5. Phase 2 and Phase 4 items that need no new credentials: 1.8, 2.3, 4.3.