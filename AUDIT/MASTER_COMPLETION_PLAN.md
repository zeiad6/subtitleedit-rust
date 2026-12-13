Master Completion Plan — ZeidexSoft Subtitle Edit

Continuation mission. This plan supersedes `IMPLEMENTATION_PLAN.md`, which
described the original C# tree and is retained as a historical baseline. It was
last reconciled against the repository on 2026-12-13 UTC, on branch
`engineering/completion-wave-2` (base `3fc0851`, code head `ff7d84c`). Every
state below was checked by reading the code or running the cited command; the
gate record is `AUDIT/CURRENT_STATE.md`.

## 1. Verified baseline

| Claim in the brief | Verified state |
|---|---|
| ~26-crate Rust workspace | **28 members**: 26 crates plus CLI and desktop; `cargo check --workspace --all-targets --locked` clean |
| SRT, WebVTT, ASS/SSA implemented | **22 format families** now: those three plus SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI, TTML 1.0, EBU-TT-D, EBU-TT Part 1, RealText, SubViewer 1.0, SubViewer 2.0, Avid STL, EBU STL, SCC, Avid Caption, Spruce, JACOsub and the six Adobe Encore layouts |
| Original C# kept as read-only reference | `src/`, gitignored, present |
| AI provider abstractions and privacy contracts exist | Done: 8 traits, gate, invoker, router, durable model store, one real adapter |
| Desktop application incomplete | Shell exists and edits; **3,789 lines** across `apps/desktop/src/`. Merge, whole-document timing, Save-As through every shipped format, recent files, autosave recovery, command shortcuts and a timing/text checks panel are real operations. No video, waveform, timeline, AI panel, preferences screen or configurable shortcuts |
| Format parity backlog | **398 of 429 C# identifiers unported**; the twenty-two shipped families cover thirty-one identifiers and have round-trip tests |
| Inference implementations not integrated | No local runtime adapter; the OpenAI-compatible adapter is tested only against a loopback server |
| Kimi architecture review performed | **Not obtained.** Kimi K3.1 Pro was unavailable, and the delegated read-only review exhausted its quota. No independent pass is claimed |
| UI framework selection not made | Made — iced, on measured numbers; scroll latency and Slint remain blocked axes |

Tests: **510** registered and passing locally; the same workspace passed hosted
CI `49128017078` on Ubuntu, Windows and macOS. Dependency audit: clean of
vulnerabilities, one unmaintained transitive warning (`ttf-parser`). Licence
policy and branch CI are now verified.

## 2. Dependency graph for the remaining work

```text
format engine (24/429) ─────────────┐
                                    ├──> desktop shell ──> editor workflows ──> screens
desktop framework (decided: iced) ──┤
                                    │
AI runtime (traits done) ───────────┼──> AI studio ───────┐
model store (durable) ──────────────┘                     ├──> release
media engine (not started) ──── waveform/video preview ───┘
```

The desktop shell depends on the framework decision and the subtitle engine's
public API. It does **not** depend on the remaining 398 C# format identifiers,
the local AI
runtime or the media engine; those plug into the shell's panels as they land.

## 3. Workstreams, owners and acceptance

A workstream is done when its acceptance command passes on GitHub Actions, not
when an agent reports it. File scopes are non-overlapping.

| # | Workstream | File scope | State | Acceptance / evidence |
|---|---|---|---|---|
| W1 | Desktop shell on iced | `apps/desktop/`, `crates/ui-components/` | **PASS (shell)** | window opens; grid renders 1,000 rows; open/save round-trips; hosted CI `49128017078` desktop job green |
| W2 | Core editing workflows | `apps/desktop/src/`, `crates/subtitle-engine/` | **PARTIAL** | search/replace, exact and whole-document timing, insert/delete/split/**merge**, bounded undo/redo, recent files, autosave and timing/text checks tested; configurable shortcuts and a preferences screen remain |
| W3 | Format parity batch | `crates/subtitle-formats/src/` | **PARTIAL (31/429)** | twenty-two families cover thirty-one identifiers; each has a round-trip and detection test, and a detection/parser/writer fuzz target runs hosted; 398 identifiers remain |
| W4 | Local ASR adapter | `crates/local-providers/`, `crates/asr-engine/` | **BLOCKED** | needs a licensed runtime/model; no execution claimed |
| W5 | Media engine | `crates/media-pipeline/`, `crates/audio-engine/`, `crates/video-engine/` | **NOT STARTED** | no waveform or preview |
| W6 | OCR pipeline | `crates/ocr-engine/` | **NOT STARTED** | no recogniser wired |
| W7 | Translation/TTS execution | `crates/translation-engine/`, `crates/tts-engine/` | **NOT STARTED** | provider mapping exists; no editor execution |
| W8 | Brand identity | `assets/branding/` | **PASS** | SVG sources, PNG exports, raw RGBA icon, guide; window icon embedded |
| W9 | Installers and packaging | `packaging/`, `.github/workflows/release.yml` | **PARTIAL** | portable CLI + desktop archives and 28 SBOMs proven on four hosted targets in `49128087404`; tag publication and installers remain |
| W10 | Performance evidence | `benches/` (Criterion) | **NOT STARTED** | no benches; scroll latency unmeasured |
| W11 | Security and supply chain | `.github/workflows/security.yml`, `deny.toml`, `AUDIT/SECURITY_*` | **PASS for required gates** | Security `49128049884` on `ff7d84c`: 5/5 jobs (gitleaks, CodeQL, audit, deny, SBOM). Earlier heads `49085718915`, `49083174937`, `49082310819`, `49074299908` and `49067168144` on `fdf18bc` also passed. Fuzz `49128072783` passed, with `49126572508`, `49085718211`, `49083177610` and `49082314322` as earlier proof, after it was made to fail on a finding, force nightly and narrow its property (`1978dae`, `cfb745a`, `9e442b7`, `1add578`); SonarCloud is external and red |
| W12 | Audit and release documentation | `README.md`, `AUDIT/` | **PASS** | counts reconciled to 510 tests / 22 format families / 3,789 desktop lines; hosted run IDs recorded |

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

1. Finish the documentation commit and keep branch CI green.
2. Continue W3 with TTML, EBU STL, SAMI and SCC.
3. Continue W2 with recent files, autosave/recovery, drag-and-drop and
   configurable shortcuts.
4. Start W4–W7 only when their runtimes, models and panel surfaces are ready.
5. Run a tagged release only when installers and signing are ready; until then
   the tagless dry run is the packaging proof.
6. Obtain an independent review when a model or reviewer with sufficient quota
   is available.
