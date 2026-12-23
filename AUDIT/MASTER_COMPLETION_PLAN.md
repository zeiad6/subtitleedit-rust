Master Completion Plan — ZeidexSoft Subtitle Edit

**Historical record.** This plan was the wave-2 completion sequence, last
reconciled on 2026-12-13 at `fdf512c`; it is retained for history. The live
roadmap is `AUDIT/UPDATED_ROADMAP.md`, and the gate record is
`AUDIT/CURRENT_STATE.md`.

Continuation mission. This plan supersedes `IMPLEMENTATION_PLAN.md`, which
described the original C# tree and is retained as a historical baseline. It was
last reconciled against the repository on 2026-12-13 UTC, on branch
`engineering/completion-wave-2` (base `3fc0851`), code head `fdf512c`. Every
state below was checked by reading the code or running the cited command; the
gate record is `AUDIT/CURRENT_STATE.md`.

## 1. Verified baseline

| Claim in the brief | Verified state |
|---|---|
| ~26-crate Rust workspace | **28 members**: 26 crates plus CLI and desktop; `cargo check --workspace --all-targets --locked` clean |
| SRT, WebVTT, ASS/SSA implemented | **25 format families** now: those three plus SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI, TTML 1.0, EBU-TT-D, EBU-TT Part 1, Timed Text drafts 2006-04 and 2006-10, RealText, SubViewer 1.0, SubViewer 2.0, Avid STL, EBU STL, SCC, Scenarist, Sony DVD Architect, Avid Caption, Spruce, JACOsub and the six Adobe Encore layouts |
| Original C# kept as read-only reference | `src/`, gitignored, present |
| AI provider abstractions and privacy contracts exist | Done: 8 traits, gate, invoker, router, durable model store, one real adapter, and a real local Tesseract OCR adapter |
| Desktop application incomplete | Shell exists and edits; **9,328 lines** across `apps/desktop/src/`. Merge, whole-document timing, Save-As through every shipped format, recent files, autosave recovery, configurable shortcuts, drag-and-drop, a timing/text checks panel, a media panel with a still frame/waveform/timeline/burn-in, an OCR panel that inserts timed cues, a privacy-gated AI translation panel, and a validated preferences panel are real operations. No playback or audio output |
| Format parity backlog | **29 of 429 C# identifiers unported**; the shipped modules cover 400 identifiers and have round-trip tests |
| Inference implementations not integrated | Local OCR executes and is wired to a desktop panel; translation executes through the gated invoker against the loopback test server; no local ASR/TTS runtime adapter executes, and no commercial endpoint is exercised |
| Kimi architecture review performed | **Not obtained.** Kimi K3.1 Pro was unavailable, and the delegated read-only review exhausted its quota. No independent pass is claimed |
| UI framework selection not made | Made — iced, on measured numbers; scroll latency and Slint remain blocked axes |

Statuses below are the 2026-12-14 baseline table; **Wave 18 (2026-12-21/22) supersedes the counts and states it touched**: format parity is **418 of 429 identifiers** (418 registrations, 371 writable, 47 read-only; the 11 remaining are 8 C# helper/base identifiers and 3 formats C# itself leaves unregistered, D-016 closed); the desktop has a playback transport (play/pause/stop/seek) wired to a discovered `aplay`/`paplay`/`pw-play` sink or null fallback (audible output on real hardware unverified); TTS runs locally through a discovered `piper`/`espeak-ng` and is proven with a real `espeak-ng 1.52.0` English/Arabic WAV integration test locally and in hosted `media-ocr`; the local gate on the Wave 18 tree on top of `b5c573e` is **2783 tests** (strict media-ocr-equivalent 2728 plus `asr-engine` 55). Wave 18 follow-up `32b75e7` fixes the `asr-engine` contract against real `whisper-cli` v1.9.6 (D-104) and passes an env-gated local integration test with tiny/base models on a committed speech fixture; the local gate there is **2786 tests** (strict media-ocr-equivalent 2728 plus `asr-engine` 58), hosted CI `51425099897`: 13/13 green in attempt 2 (attempt 1 cancelled `clippy (macos-latest)` unacquired; only that job was rerun), and hosted CI skips the real ASR test loudly because `whisper-cli` is not installable. Later head `d32898f` fixes the Windows parallel-test temp-name collision exposed by run `51430781003` (AtomicUsize counters in `word_document_reader`, `tts-engine` and `named_formats_w17_b` test helpers); local gate remains **2786 tests**, hosted CI `51435388222` is 11/13 success with 2 `macos-latest` check/clippy jobs cancelled for runner non-acquisition (0 failed). See `AUDIT/CURRENT_STATE.md` (Wave 18 section) and `AUDIT/IMPLEMENTATION_STATUS.md` for authoritative counts.

Historical Wave 12 baseline: tests: **678** registered and passing locally across 59 result lines. At
`78794eb`: CI `49153219352` is 11/11 green, Security `49153293097` is 5/5 green,
Fuzz `49153295310` passes and Release `49153295890` builds four targets plus
the SBOM. The previous green set is `49146658591`, `49146697196`,
`49146706987` and `49146713304` at `6dcf5de`. The `cd19f99` desktop release
build failed (D-057) and is fixed at `6dcf5de`. Dependency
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
public API. It does **not** depend on the remaining 30 C# format identifiers,
the local AI
runtime or the media engine; those plug into the shell's panels as they land.

## 3. Workstreams, owners and acceptance

A workstream is done when its acceptance command passes on GitHub Actions, not
when an agent reports it. File scopes are non-overlapping.

| # | Workstream | File scope | State | Acceptance / evidence |
|---|---|---|---|---|
| W1 | Desktop shell on iced | `apps/desktop/`, `crates/ui-components/` | **PASS (shell)** | window opens; grid renders 1,000 rows; open/save round-trips; hosted CI `49136578242` desktop job green at `e11e96b` |
| W2 | Core editing workflows | `apps/desktop/src/`, `crates/subtitle-engine/` | **PASS, limited** | search/replace, exact and whole-document timing, insert/delete/split/**merge**, bounded undo/redo, recent files, autosave, timing/text checks with every C# counter and editable thresholds and a one-undo-step repair action, drag-and-drop and validated configurable shortcuts are tested; Wave 18 records the desktop sort-by-start-time item (D-053, one undo step). Media playback is wired through play/pause/stop/seek to the `0f515f0` transport with a discovered `aplay`/`paplay`/`pw-play` sink or null fallback (audible output on real hardware unverified, D-018) |
| W3 | Format parity batch | `crates/subtitle-formats/src/` | **DONE for registered formats (418/429)** | 418 identifiers are covered (418 registrations: 394 text, 24 binary; 371 writable, 47 read-only); each family has a round-trip and detection test, and a detection/parser/writer fuzz target runs hosted; the 11 remaining are 8 C# helper/base identifiers and 3 formats C# itself leaves unregistered (D-016 closed) |
| W4 | Local ASR adapter | `crates/local-providers/`, `crates/asr-engine/` | **PARTIAL** (bundled runtime/model absent) | Wave 18 `32b75e7` runs the adapter against a developer-built `whisper.cpp` v1.9.6 (D-104 fixed); Wave 19 `22fb52f` measures 30 FLEURS `ar_eg` clips (D-025 FIXED: normalized WER 44.3316% base / 57.0220% tiny, strict 53.8983% / 64.4068%, results in `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`); no runtime/model ships with the app, hosted CI skips the real test loudly, larger models/other dialects are unmeasured |
| W5 | Media engine | `crates/media-pipeline/`, `crates/audio-engine/`, `crates/video-engine/` | **PASS, limited** | `293b3b4`: ffmpeg display waveform, ffprobe metadata, RGBA still at a seek time, desktop cue timeline and slider; `ee4586d`: hard-subtitle export through libass in a private workspace; playback transport (`0f515f0`, `crates/media-pipeline/src/player.rs`) decodes frames and audio and is wired to the desktop play/pause/stop/seek controls with a discovered process audio sink or null fallback; audible output on real hardware and keyframe-driven cue discovery remain (D-018) |
| W6 | OCR pipeline | `crates/ocr-engine/`, `crates/media-pipeline/`, `apps/desktop/src/ocr.rs` | **PASS, limited** | `bf56007` real Tesseract CLI, `b42db98` desktop panel. A committed PNG is recognised by Tesseract 5.5.4 in the integration test; the panel inserts one timed cue per line as one undo step or replaces the selected cue, bounded at 500 lines. Wave 5 adds the missing timing path: `ocr_embedded_subtitles` samples the loaded video at each cue's midpoint, recognises the frame and replaces only the text, with a real two-cue burn-and-read-back test, 500-cue and 4,000-character caps, cancellation and an all-or-nothing write; the panel exposes it as "Read cues from video". Wave 6 adds a constant-offset audio sync: `detect_sync_offset` and `analyze_sync_waveform` score ±30 s in waveform-bucket steps against an adaptive speech mask (the ffmpeg decoder supplies 10 ms buckets; a caller-built waveform uses its own width, floored at 1 ms and capped at 5,000,000 buckets), return coverage and a uniqueness margin, and the media panel applies the suggestion as one undo step or refuses it if a cue time changed. ASR/TTS runtimes, keyframe-driven cue discovery and word-level forced alignment remain (D-017) |
| W7 | Translation/TTS execution | `crates/translation-engine/`, `crates/tts-engine/`, `apps/desktop/src/translate.rs` | **PARTIAL** | `6dcf5de`: the desktop AI panel translates the document or selected cue through the gated invoker and the OpenAI-compatible adapter, with consent for remote endpoints, 200-cue/20,000-character caps, all-or-nothing application, one-undo batches and stale-generation protection; Wave 18 proves real TTS through a discovered `piper`/`espeak-ng` (`crates/tts-engine/tests/synthesizer_integration.rs` synthesizes English and Arabic WAV through `espeak-ng 1.52.0`, hosted `media-ocr` installs it); no other translation provider is wired to the editor |
| W8 | Brand identity | `assets/branding/` | **PASS** | SVG sources, PNG exports, raw RGBA icon, guide; window icon embedded |
| W9 | Installers and packaging | `packaging/`, `.github/workflows/release.yml` | **PARTIAL** | portable CLI + desktop archives and 28 SBOMs proven on four hosted targets in `49141670561` at `0a9bfe2`; tag publication and installers remain |
| W10 | Performance evidence | `benches/` (Criterion) | **NOT STARTED** | no benches; scroll latency unmeasured |
| W11 | Security and supply chain | `.github/workflows/security.yml`, `deny.toml`, `AUDIT/SECURITY_*` | **PASS for required gates** | Security `49141657379` on `0a9bfe2`: 5/5 jobs (gitleaks, CodeQL, audit, deny, SBOM); `49139951315` on `811a75e`, `49136663258` on `e11e96b`, `49128049884` on `ff7d84c` and earlier heads also passed. Fuzz `49141663844` passed, with `49139957744`, `49136669136`, `49128072783`, `49126572508`, `49085718211`, `49083177610` and `49082314322` as earlier proof, after it was made to fail on a finding, force nightly and narrow its property (`1978dae`, `cfb745a`, `9e442b7`, `1add578`); SonarCloud is external and red |
| W12 | Audit and release documentation | `README.md`, `AUDIT/` | **PASS** | counts reconciled to 678 tests / 25 format families / 9,328 desktop lines; hosted run IDs recorded |
| W13 | Batch CLI conversion and inspection | `apps/cli/` | **PASS, limited** | `347c765`: one or many inputs, text and binary formats, atomic writes, overwrite and collision safety, partial-batch reporting; 16 tests. No editing, timing or AI subcommands |

## 4. Security work that gates the AI surface

Closed by `cbcf1a1`, `20ddc0b` and `3fc0851`: fail-open classification,
unverified loopback names, path traversal, cancel-discard, desktop lints,
confused-deputy approval and direct adapter construction.

Hardened in this wave: TLS, refused redirects, bounded request/response/SSE
sizes, incremental UTF-8, durable model index, bounded download channel, a
stall timeout, and a downloader that flushes each chunk before reporting it.

Still open or unverified: the upstream Google Lens credential needs its
owner's rotation; Windows/macOS desktop runtime behaviour is unmeasured;
SonarCloud's external check is red for a reason its dashboard will not show
without credentials. Router `call_timeout`, bounded negotiation and jittered
retry are now implemented and tested.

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

1. Push `78794eb` and record its CI, Security, Fuzz and
   Release run IDs.
2. Continue W3 with the text formats that have the widest C# fixture coverage.
3. Continue W2 with media playback, audio output, a combined AI workspace and
   validation auto-fix.
4. Video-frame OCR sampling landed in wave 5 (the midpoint of up to 500
   eligible cues in document order); a constant-offset audio sync landed in
   wave 6. Keyframe-driven cue discovery and word-level forced alignment are
   still open. Start W4 and W7 only when their runtimes and models are ready.
5. Run a tagged release only when installers and signing are ready; until then
   the tagless dry run is the packaging proof.
6. Schedule a whole-repository independent review; the named security
   boundaries were re-reviewed CLEAN on 2026-12-14 (`AUDIT/SECURITY_REVIEW.md`).
