Master Completion Plan — ZeidexSoft Subtitle Edit

Continuation mission. This plan supersedes `IMPLEMENTATION_PLAN.md`, which
described the original C# tree and is retained as a historical baseline. It was
last reconciled against the repository on 2026-12-13 UTC, on branch
`engineering/completion-wave-2` (base `3fc0851`, code head `a5a0694`). Every
state below was checked by reading the code or running the cited command; the
gate record is `AUDIT/CURRENT_STATE.md`.

## 1. Verified baseline

| Claim in the brief | Verified state |
|---|---|
| ~26-crate Rust workspace | **28 members**: 26 crates plus CLI and desktop; `cargo check --workspace --all-targets --locked` clean |
| SRT, WebVTT, ASS/SSA implemented | **25 format families** now: those three plus SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI, TTML 1.0, EBU-TT-D, EBU-TT Part 1, Timed Text drafts 2006-04 and 2006-10, RealText, SubViewer 1.0, SubViewer 2.0, Avid STL, EBU STL, SCC, Scenarist, Sony DVD Architect, Avid Caption, Spruce, JACOsub and the six Adobe Encore layouts |
| Original C# kept as read-only reference | `src/`, gitignored, present |
| AI provider abstractions and privacy contracts exist | Done: 8 traits, gate, invoker, router, durable model store, one real adapter, and a real local Tesseract OCR adapter |
| Desktop application incomplete | Shell exists and edits; **7,163 lines** across `apps/desktop/src/`. Merge, whole-document timing, Save-As through every shipped format, recent files, autosave recovery, configurable shortcuts, drag-and-drop, a timing/text checks panel, a media panel with a still frame/waveform/timeline/burn-in, an OCR panel that inserts timed cues, and a validated preferences panel are real operations. No playback, AI workspace or audio output |
| Format parity backlog | **394 of 429 C# identifiers unported**; the twenty-five shipped families cover thirty-five identifiers and have round-trip tests |
| Inference implementations not integrated | Local OCR executes and is wired to a desktop panel; no local ASR/TTS runtime adapter executes, and the OpenAI-compatible adapter is tested only against a loopback server |
| Kimi architecture review performed | **Not obtained.** Kimi K3.1 Pro was unavailable, and the delegated read-only review exhausted its quota. No independent pass is claimed |
| UI framework selection not made | Made — iced, on measured numbers; scroll latency and Slint remain blocked axes |

Tests: **621** registered and passing locally across 59 result lines. CI
`49141628291` is 11/11 at `0a9bfe2`; Fuzz `49141663844` and Release
`49141670561` also pass there. Security `49141657379` is 5/5 green at
`0a9bfe2`, after the CLI, OCR, drag-and-drop, burn-in and preferences slices.
Hosted runs for the code head `a5a0694` are recorded when complete. Dependency
audit: no vulnerabilities, one unmaintained warning (`ttf-parser`) and one
unsound warning confined to the optional wgpu renderer branch (`lru`, D-055).
Licence policy and branch CI are verified.

## 2. Dependency graph for the remaining work

```text
format engine (35/429) ─────────────┐
                                    ├──> desktop shell ──> editor workflows ──> screens
desktop framework (decided: iced) ──┤
                                    │
AI runtime (traits done, local OCR) ┼──> AI studio ───────┐
model store (durable) ──────────────┘                     ├──> release
media engine (waveform/still) ──────── waveform/video preview ┘
```

The desktop shell depends on the framework decision and the subtitle engine's
public API. It does **not** depend on the remaining 394 C# format identifiers,
the local AI
runtime or the media engine; those plug into the shell's panels as they land.

## 3. Workstreams, owners and acceptance

A workstream is done when its acceptance command passes on GitHub Actions, not
when an agent reports it. File scopes are non-overlapping.

| # | Workstream | File scope | State | Acceptance / evidence |
|---|---|---|---|---|
| W1 | Desktop shell on iced | `apps/desktop/`, `crates/ui-components/` | **PASS (shell)** | window opens; grid renders 1,000 rows; open/save round-trips; hosted CI `49136578242` desktop job green at `e11e96b` |
| W2 | Core editing workflows | `apps/desktop/src/`, `crates/subtitle-engine/` | **PASS, limited** | search/replace, exact and whole-document timing, insert/delete/split/**merge**, bounded undo/redo, recent files, autosave, timing/text checks, drag-and-drop and validated configurable shortcuts are tested. Media playback/audio output and validation-threshold preferences remain |
| W3 | Format parity batch | `crates/subtitle-formats/src/` | **PARTIAL (35/429)** | twenty-five families cover thirty-five identifiers; each has a round-trip and detection test, and a detection/parser/writer fuzz target runs hosted; 394 identifiers remain |
| W4 | Local ASR adapter | `crates/local-providers/`, `crates/asr-engine/` | **BLOCKED** | needs a licensed runtime/model; no execution claimed |
| W5 | Media engine | `crates/media-pipeline/`, `crates/audio-engine/`, `crates/video-engine/` | **PASS, limited** | `293b3b4`: ffmpeg display waveform, ffprobe metadata, RGBA still at a seek time, desktop cue timeline and slider; `ee4586d`: hard-subtitle export through libass in a private workspace; no playback, audio output or keyframe extraction (D-018) |
| W6 | OCR pipeline | `crates/ocr-engine/`, `apps/desktop/src/ocr.rs` | **PASS, limited** | `bf56007` real Tesseract CLI, `b42db98` desktop panel. A committed PNG is recognised by Tesseract 5.5.4 in the integration test; the panel inserts one timed cue per line as one undo step or replaces the selected cue, bounded at 500 lines. No video-frame sampling or automatic sync (D-017) |
| W7 | Translation/TTS execution | `crates/translation-engine/`, `crates/tts-engine/` | **NOT STARTED** | provider mapping exists; no editor execution |
| W8 | Brand identity | `assets/branding/` | **PASS** | SVG sources, PNG exports, raw RGBA icon, guide; window icon embedded |
| W9 | Installers and packaging | `packaging/`, `.github/workflows/release.yml` | **PARTIAL** | portable CLI + desktop archives and 28 SBOMs proven on four hosted targets in `49141670561` at `0a9bfe2`; tag publication and installers remain |
| W10 | Performance evidence | `benches/` (Criterion) | **NOT STARTED** | no benches; scroll latency unmeasured |
| W11 | Security and supply chain | `.github/workflows/security.yml`, `deny.toml`, `AUDIT/SECURITY_*` | **PASS for required gates** | Security `49141657379` on `0a9bfe2`: 5/5 jobs (gitleaks, CodeQL, audit, deny, SBOM); `49139951315` on `811a75e`, `49136663258` on `e11e96b`, `49128049884` on `ff7d84c` and earlier heads also passed. Fuzz `49141663844` passed, with `49139957744`, `49136669136`, `49128072783`, `49126572508`, `49085718211`, `49083177610` and `49082314322` as earlier proof, after it was made to fail on a finding, force nightly and narrow its property (`1978dae`, `cfb745a`, `9e442b7`, `1add578`); SonarCloud is external and red |
| W12 | Audit and release documentation | `README.md`, `AUDIT/` | **PASS** | counts reconciled to 621 tests / 25 format families / 7,163 desktop lines; hosted run IDs recorded |
| W13 | Batch CLI conversion and inspection | `apps/cli/` | **PASS, limited** | `347c765`: one or many inputs, text and binary formats, atomic writes, overwrite and collision safety, partial-batch reporting; 16 tests. No editing, timing or AI subcommands |

## 4. Security work that gates the AI surface

Closed by `cbcf1a1`, `20ddc0b` and `3fc0851`: fail-open classification,
unverified loopback names, path traversal, cancel-discard, desktop lints,
confused-deputy approval and direct adapter construction.

Hardened in this wave: TLS, refused redirects, bounded request/response/SSE
sizes, incremental UTF-8, durable model index, bounded download channel, a
stall timeout, and a downloader that flushes each chunk before reporting it.

Still open or unverified: router `call_timeout` is unread, negotiation is
unbounded, retry jitter is absent; the upstream Google Lens credential needs
its owner's rotation; Windows/macOS desktop runtime behaviour is unmeasured;
SonarCloud's external check is red for a reason its dashboard will not show
without credentials.

## 5. What is explicitly NOT going to happen

- **No Avalonia.** It is C#/.NET; the mission forbids a .NET runtime.
- **No bundled model weights.** Optional downloads with SHA-256.
- **No format counted without an implementation.** 429 identifiers is not 429
  formats; a format is counted only when its fixture round-trips.
- **No mocked AI presented as inference.** An adapter either talks to something
  real or is labelled deferred.
- **No installer/signing claim** until a hosted runner produces and verifies
  the artifact.
- **No tag-release claim** until the tag-gated publication job actually runs.

## 6. Sequencing

1. Let CI validate the drag-and-drop, burn-in and preferences head; record the
   run IDs.
2. Continue W3 with the text formats that have the widest C# fixture coverage.
3. Continue W2 with media playback and audio output, an AI workspace, and
   validation-threshold preferences.
4. Extend OCR with video-frame sampling and automatic timing later; start W4
   and W7 only when their runtimes and models are ready.
5. Run a tagged release only when installers and signing are ready; until then
   the tagless dry run is the packaging proof.
6. Obtain an independent review when a model or reviewer with sufficient quota
   is available.
