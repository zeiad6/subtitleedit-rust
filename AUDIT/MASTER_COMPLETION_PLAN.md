Master Completion Plan — Subtitle Edit Rust Edition

Continuation mission. This plan supersedes `IMPLEMENTATION_PLAN.md`, which
described the original C# tree and is retained as a historical baseline. Every
claim below was verified against the repository on 2026-12-11; the method for
each is `cargo test --workspace` (249 green), the CI record on
`zeiad6/subtitleedit-rust`, or the command cited.

## 1. Verified baseline

| Claim in the brief | Verified state |
|---|---|
| ~26-crate Rust workspace | **26 crates**, all compiling |
| SRT, WebVTT, ASS/SSA implemented | **3 formats**, each with tests |
| Original C# kept as read-only reference | `src/`, gitignored, present |
| AI provider abstractions and privacy contracts exist | Done: 8 traits, gate, invoker, router, one real adapter |
| Desktop application incomplete | `apps/desktop/src/main.rs` is **43 lines** |
| Format parity backlog | **426 of 429 formats unported** |
| Inference implementations not integrated | No local runtime adapter; the OpenAI-compatible adapter is the only real one |
| Kimi architecture review not performed | **Now running** (backlog item F); this plan records it as in progress |
| UI framework selection not made | **Made** — see `UI_FRAMEWORK_DECISION.md`, on measured numbers |

## 2. Dependency graph for the remaining work

```text
format engine (3/429) ──────────────┐
                                    ├──> desktop shell ──> editor workflows ──> screens
desktop framework (decided: iced) ──┤
                                    │
AI runtime (traits done) ───────────┼──> AI studio ───────┐
model store (done) ─────────────────┘                     ├──> release
media engine (not started) ──── waveform/video preview ───┘
```

The desktop shell depends on the framework decision (now made) and on the
subtitle engine's public API (now stable). It does **not** depend on the
remaining 426 formats, on the AI runtime, or on the media engine — those plug
into the shell's panels as they land. That ordering is what makes incremental
delivery possible instead of a big-bang finish.

## 3. Workstreams, owners and acceptance

Each workstream has one owner and a non-overlapping file scope. A workstream is
done when its acceptance command passes on GitHub Actions, not when its agent
reports it.

| # | Workstream | File scope | Acceptance |
|---|---|---|---|
| W1 | Desktop shell on iced | `apps/desktop/`, `crates/ui-components/` | window opens; grid renders 1,000 rows; open/save round-trips an SRT |
| W2 | Core editing workflows | `apps/desktop/src/` (editor only), `crates/subtitle-engine/` | insert/split/merge/retime/undo-redo tests green |
| W3 | Format parity P0 batch | `crates/subtitle-formats/src/` (new files only) | each format: fixture round-trip vs the C# reader, parity test green |
| W4 | Local ASR adapter | `crates/local-providers/`, `crates/asr-engine/` | transcribes a fixture; FAST profile loads; word timestamps present |
| W5 | Media engine | `crates/media-pipeline/`, `crates/audio-engine/`, `crates/video-engine/` | waveform for a 2-minute fixture under 1 s; ffmpeg spawn contract tested |
| W6 | OCR pipeline | `crates/ocr-engine/` | recognises a generated fixture; Arabic fixture green |
| W7 | Translation/TTS execution | `crates/translation-engine/`, `crates/tts-engine/` | a cloud translate through the gate; TTS writes a WAV |
| W8 | Brand identity | `assets/branding/` | SVG sources + PNG exports + brand guide + app icon wired into W1 |
| W9 | Installers and packaging | `packaging/`, `.github/workflows/release.yml` | at least one real package per declared platform, checksummed |
| W10 | Performance evidence | `benches/` (Criterion) | measured before/after, published as CI artifacts |

## 4. What is explicitly NOT going to happen

Recorded so the plan cannot quietly drift into it:

- **No Avalonia.** It is C#/.NET; the mission forbids a .NET runtime.
- **No bundled model weights.** Optional downloads with SHA-256, per §6 of
  the brief and the store already built.
- **No format counted without an implementation.** 429 identifiers in the
  registry is not 429 formats; a format is `verified` only when its fixture
  round-trips against the C# reader.
- **No mocked AI presented as inference.** The provider traits have contract
  tests; an adapter either talks to something real or is labelled deferred.

## 5. Sequencing

Phases run in the brief's order, but W1 starts now because it is the critical
path and it is unblocked. W3 (formats) and W4 (ASR) are the longest-running
streams and proceed in parallel with the desktop work; W5–W7 follow the shell,
because their panels are the integration surface.

Phase 3 (framework) is **complete**: the decision is made and recorded.
Phase 1 (inspection) is **complete**: this document is its output, and the
Kimi review is its independent check.