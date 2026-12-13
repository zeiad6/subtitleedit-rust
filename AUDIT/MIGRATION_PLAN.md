# Migration Plan — Subtitle Edit C# → Rust

> **Historical plan.** The phases and format counts below are the original
> migration plan. Current implementation state is in `CURRENT_STATE.md` and
> `IMPLEMENTATION_STATUS.md`. In particular, this repository's gitleaks run is
> green; the Google Lens credential is in the upstream C# history and the
> ignored local `src/` tree, not this repository's tracked history.

**Owner:** Agent 01 (Repository Audit). Downstream agents per `AUDIT/AGENT_REGISTRY.md` execute the phases.
**Baseline:** `AUDIT/REPOSITORY_AUDIT.md` (architecture), `AUDIT/FEATURE_PARITY.md` (429 formats + engines + features), `AUDIT/RUST_ARCHITECTURE.md` (target crates).
**Rule:** every phase ends with an acceptance gate; a phase is "done" only when its gate passes on a clean build. No phase claims a number it did not measure.

---

## 0. Preconditions (before Phase 1)

| # | Item | Evidence needed | Status |
|---|---|---|---|
| 0.1 | Rust toolchain + workspace skeleton | `cargo` 1.100.0 verified (task 0.1); `crates/` layout per `RUST_ARCHITECTURE.md` §1 | NOT_STARTED (Agent 02, task 2.1) |
| 0.2 | MSRV + lint/clippy + deny config | security baseline (Agent 09, task 9.1) | NOT_STARTED |
| 0.3 | CI pipeline (build + test) | GitHub Actions (Agent 11, task 11.1) | NOT_STARTED |
| 0.4 | Parity-tracking artefact | `tests/parity/` or `AUDIT/parity.tsv` (see §4) | NOT_STARTED |

---

## 1. Phase 1 — Core + MVP formats (P0)

**Goal:** a headless Rust library that can open, edit in memory, and save the core subtitle formats, with a CLI (`seconv` equivalent) that matches the C# conversion baseline.

**Crates:** `subtitle-core`, `subtitle-timing`, `subtitle-formats` (P0 subset), `subtitle-engine`, `settings`, `database`, `cli`.

**P0 formats (class → file):**
`SubRip` (SubRip.cs), `SubStationAlpha` (SubStationAlpha.cs), `AdvancedSubStationAlpha` (AdvancedSubStationAlpha.cs), `WebVTT` + `WebVTTFileWithLineNumber`, `TimedText` / `TimedTextImsc11` / `TimedText200604` / `TimedText10`, `EbuTt` / `EbuTtD`, `Ebu`, `SubViewer10` / `SubViewer20`, `MicroDvd`, `Sami` / `SamiModern` / `SamiYouTube`, `Scenarist` / `ScenaristClosedCaptions` / `ScenaristClosedCaptionsDropFrame`, `AvidStl`, `Pac` / `PacUnicode`, `DvbTeletext`, `MatroskaChaptersXml`, `SonyDVDArchitect`.

**Dependencies:** Phase 1 requires 0.1–0.4.

**Acceptance criteria:**
- `subtitle-core`/`subtitle-timing` unit tests pass: TimeCode frame↔ms incl. SMPTE 23.976/29.97/59.94 and 1.001 NTSC; `ConcurrentSubtitleParser` parses N files concurrently without cross-talk on `CurrentFrameRate`.
- Each P0 format: `detect`/`parse`/`emit` round-trips a C# fixture (seeded from `LibSETests` corpus) byte-identical where deterministic; `IsMine` matches C# detection on positive/negative samples.
- CLI `seconv` equivalent: `convert big.srt ass` matches C# baseline (50,000 cues → ~0.72 s / ~162 MB on equivalent hardware is the reference; the Rust port must not regress beyond noise on this host — regression gate, not an absolute speed claim).
- `--json`, `--encoding`, `--speed`, `--adjust-duration`, `--frame-rate`, `--forced-only` options behave as C# (FEATURE_PARITY §H).

---

## 2. Phase 2 — Professional / broadcast / web formats + engines (P1)

**Goal:** cover common NLE, broadcast, and web formats; port the AI engine traits with local backends; offline gate enforced.

**Crates added:** `audio-engine`, `video-engine` (stubs behind traits), `media-pipeline` (MKV/MP4 containers), `asr-engine`, `translation-engine`, `tts-engine`, `ocr-engine`, `forced-alignment`, `ai-orchestrator`, `cloud-providers`, `local-providers`, `model-manager`.

**P1 formats (subset):** `FinalCutPro*` family, `AdobePremiere*`, `AdobeEncore*`, `AvidCaption*`/`AvidDvd`/`AvidLocationMarkers`, `Matroska*` (chapters), `Netflix*`, `YouTubeChapters`/`YouTubeSbv`/`YouTubeTimedText`, `Spruce`/`SpruceWithSpace`, `Spt`/`Sptx`, `SubUrbia`, plus container readers for MKV/MP4/TS embedded subs.

**P1 engines:** ASR — Whisper.cpp (CPU), WhisperCTranslate2, Qwen3-ASR CPP, OpenAI-compatible; MT — NLLB-200 API/Serve, llama.cpp, Ollama, LM Studio, LibreTranslate, OpenAI-compatible; TTS — Piper, Chatterbox, EdgeTts, GoogleSpeech, MistralSpeech, Murf, KokoroTtsCpp, Qwen3TtsCpp/Qwen3TtsCrispAsr, IndexTtsCrispAsr, VibeVoiceCrispAsr, ZonosTtsCrispAsr; OCR — Tesseract, PaddleOCR, CrispEmbed, LlamaCpp (vision), Ollama, AppleVision, nOCR/BinaryImageCompare.

**Dependencies:** Phase 1 complete.

**Acceptance criteria:**
- Offline gate: `OfflineModeHttpHandler` rejects non-loopback destinations when offline mode is on; follows redirects so every hop is gated; wildcard `0.0.0.0`/`[::]` rejected; 127.0.0.0/8/`::1`/`localhost` exempt; error names the host (mirrors C# `OfflineModeTests`, 12 cases).
- `ModelStore`: resumable `.part`, `Range` + 200/206 handling, SHA-256 + declared-size verify before unpack, atomic rename, `model.json` metadata, installed-file revalidation incl. same-size tampering, symlink refusal, disk-space precheck (mirrors C# `ModelStoreTests`, 19 cases).
- Each P1 engine trait implemented with ≥1 local backend; cloud backends exist but are disabled by default-on offline mode; enabling one requires an explicit user key/URL and an offline-mode opt-out.
- P1 formats round-trip C# fixtures byte-identical where deterministic.
- `media-pipeline` reads MKV/MP4 embedded subtitles and chapters; write path matches C# container output for a sample file.

---

## 3. Phase 3 — Rare / legacy / image formats + long-tail engines (P2)

**Goal:** complete the 429-format parity and the remaining engine tail.

**P2 formats:** all `UnknownSubtitle1`–`108` (minus 82), `JsonTypeOnlyLoad1`–`6` (load-only: `parse` yes, `emit` returns empty/error), `JsonType2`–`24` family, `Idx`, `Smil30` (currently commented out of the C# registry — decide whether to register), image-based `CanvassSstg1`, `EZTitlesBinary`, `RhozetHarmonicImage`, `SatBoxPng`, `SonicScenaristBitmaps`, `SpuImage`, `TimedTextImage`, `TimedImagesXml`, `FinalCutProImage`, `SeImageHtmlIndex`, `WebVttThumbnail`, `TimedTextBase64Image`, `DvdStudioProSpaceGraphic`, `SonicDvdProducer`, plus `Ebu`/`DvbTeletext` binary linear formats and the full `GetBinaryFormats` group.

**P2 engines:** remaining ASR/MT/TTS/OCR/long-tail (see FEATURE_PARITY §D–F): Crisp ASR variants (Parakeet, Canary, Cohere, FireRed, Fun-ASR, GigaAM, GLM, Granite, Index-Echo, Jais, Kyutai, MADLAD, Mega, MOSS Diarize, Omni, Qwen3, SenseVoice, Voxtral, ARK), WhisperX, Purfview XXL, Const-me, WhisperOpenAI, OpenRouter, DashScope, Google Cloud STT; translation cloud engines (DeepL, Google v1/v2, Gemini, Claude/Anthropic, etc.); TTS AudioCpp family, FireRed, Fish, Higgs, Kugel, Supertonic, VoxCPM2, Voxtral, etc.; OCR Google Vision/Lens (user key, fail-closed), Azure Vision, Amazon Rekognition, Mistral OCR, Glm.

**P2 UI/feature items:** UI localisation parity gate for all 36 languages (English + Arabic 5,452 strings, 0 placeholder mismatches), spell-check dictionaries (Hunspell + custom), burn-in effects (fade, fix-rtl, scroll, rotate...), D-Cinema/EBU MXF output, plugins (hardened zip extractor), TTS voice cloning/actor mapping.

**Dependencies:** Phase 2 complete.

**Acceptance criteria:**
- 100% of the 429 `SubtitleFormats` files have a Rust counterpart registered in `FormatRegistry` (count equality: 429 files ↔ registry entries; `Idx`/`Smil30` disposition recorded explicitly).
- Every format's `parse`/`emit` behaviour is classified (Text/Image/Both, Parse/Write) and matches FEATURE_PARITY §A; deviations logged as intentional exceptions.
- Parity artefact (§4) shows every row at `verified` or `intentional-gap`.
- nOCR/BinaryOcr training DB works (C# nOCR suite failed on this host's fonts — the Rust port must pass on a normal font environment; font-resolution failure is an environment limit, not a port requirement).

---

## 4. Parity-tracking method

A single source of truth for migration progress:

**Format:** `AUDIT/parity.tsv` (or `tests/parity/parity.tsv`), one row per feature:

| area | id | csharp_file | rust_crate | rust_module | status | parity | evidence | notes |
|---|---|---|---|---|---|---|---|---|
| formats | SubRip | src/src/libse/SubtitleFormats/SubRip.cs | subtitle-formats | srt | verified | full | round-trip byte-identical vs C# fixture | |
| formats | UnknownSubtitle42 | .../UnknownSubtitle42.cs | subtitle-formats | unknown | in_progress | partial | parse only | load-only fallback |
| asr | WhisperCPP | ui/Assets/SpeechToText/WhisperCPP.txt | asr-engine | whisper_cpp | not_started | none | — | GPU path UNVERIFIED |

- **status:** `not_started` / `in_progress` / `verified`.
- **parity:** `full` / `partial` / `none`.
- **evidence:** test name or command that proves it.
- The gate: every `P0` row must be `verified/full` before Phase 1 sign-off; every `P1` row `verified` (full or documented partial) before Phase 2 sign-off; all 429 format rows accounted for before Phase 3 sign-off. `intentional-gap` rows (e.g. cloud engines requiring keys the Rust port will not ship) are recorded, not hidden.
- Each ported format/engine adds a test mirroring the C# counterpart (`LibSETests` corpus → format round-trip tests; `SeConvTests` → CLI tests; `LibUiLogicTests` → engine/offline/model-store tests).

---

## 5. Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| 429-format behavioural parity is under-specified; per-format read/write/image classification not re-verified per file | High | High | Treat FEATURE_PARITY §A classifications as "derived"; verify each ported format against C# fixtures; log deviations as intentional gaps |
| C# `netstandard2.1` LibSE has conditional compilation (`#if NET7_0_OR_GREATER` regexes, `System.Threading.Lock` absent) | Medium | Low | Rust has no TFM split; port behaviour, not preprocessor flags |
| Offline gate must be a single enforcement point; any new bare HTTP client is a review defect | High | High | One `HttpHandler` trait + clippy/custom lint forbidding `reqwest::Client`/ureq outside `cloud-providers` |
| Model downloads: partial `ModelStore` migration in C#; Rust must not repeat the debt | Medium | High | Single `ModelStore` used by all engine crates from Phase 2; no per-engine downloader |
| Historical Google Lens credential in Git history; Gitleaks gate stays red until owner rotates | Low (external) | High (release-blocking) | Do not embed any vendor key; document that rotation is owner action; port must ship fail-closed (`SeOcr.GoogleLensApiKey` empty by default) |
| UI shell choice (Avalonia binding vs Slint/egui/iced) unresolved | Medium | Medium | Keep `desktop`/`ui-components` thin; engine crates UI-free so the shell can be swapped |
| nOCR/font and aggregate-UITests native-abort failures are environment-specific (this host) | Medium | Low | Do not port the environment failure; require tests to pass on a normal desktop font/Cairo configuration |
| No GPU on this host → ASR/TTS GPU paths and WER/latency unmeasurable | High | Medium | Mark GPU paths UNVERIFIED; no performance claims; CI CPU runs only |
| Release packaging (Windows/macOS installers, notarisation, GPL FFmpeg/libmpv notices) not verifiable here | Medium | High | Keep THIRD-PARTY-NOTICES + source-offer obligations; release is a human decision after gates |

---

## 6. Phase summary & sign-off

| Phase | Scope | Exit gate |
|---|---|---|
| 0 | Workspace, lint, CI, parity artefact | clean `cargo build` + `cargo test` + clippy/deny green |
| 1 | Core + P0 formats + CLI convert baseline | P0 format round-trips + `seconv` equiv within noise of C# baseline |
| 2 | P1 formats + engine traits + offline gate + ModelStore | offline + ModelStore tests pass; P1 engines local backends; P1 formats round-trip |
| 3 | All 429 formats + P2 engines + UI parity + plugins | 429/429 registry entries; parity artefact complete; no unreported gap |

A phase is complete only when its gate passes and the parity artefact is updated. The Rust port's success criterion is behavioural parity with the C# tree (same inputs → same outputs), not a re-implementation of the UI shell.
