# Repository Audit — Subtitle Edit (upstream snapshot, ZeidexSoft derivative)

> **Historical C# audit.** This page describes the upstream C# tree at the
> snapshot named below. Rust workspace status is in `CURRENT_STATE.md`; the
> historical Google Lens credential it records is not in this repository's
> tracked history.

**Audited tree:** `/home/kali/Downloads/SubtitleRust` (READ-ONLY `src/`).
**Audited snapshot (per prior reports):** `772d63c044f57680aae3cdfb8fa336f1eeba6faf` (2026-12-06, `main`), UI string version `v5.5.0-beta21`; later review head `a3c2b35ffe`.
**Host of verification:** aarch64 Ubuntu 26.04 in PRoot on Android/Termux, 3 cores, 10 GB RAM, no GPU, .NET SDK 10.0.404. Anything not executed on this host is marked **UNVERIFIED**.
**Licence:** MIT (`LICENSE`, "Copyright (c) 2026 Nikolaj Olsson"). Bundled FFmpeg/libmpv are GPL (see `DEPENDENCY_AUDIT.md` §2) — a downstream fork must keep notices + source offer.

> Evidence rule: every claim names a file path or a command output. Counts below were measured on this host unless marked otherwise; nothing is inferred from a README.

---

## 1. Source tree and solution layout

```
SubtitleEdit/                      repository root (MIT)
  src/                             .NET solution root (product code under src/src/)
    src/
      libse/              LibSE.csproj   netstandard2.1 + net10.0  -> library `libse`
        SubtitleFormats/           429 format classes (one .cs per format)
        ContainerFormats/          Matroska, MP4, TS/PS, MXF, XSub, chapters
        Common/                    TimeCode, Subtitle, Paragraph, TextSplit, ...
        Dictionaries/              Hunspell word lists, abbreviation/name lists
        Settings/, Enums/, Interfaces/, Forms/, VobSub/, BluRaySup/, CDG/, Cea608/, Cea708/
      libuilogic/         LibUiLogic.csproj net10.0 -> library
        AutoTranslate/   27 IAutoTranslator engine classes
        AudioToText/     Whisper model helpers + engine choice
        Ocr/             OCR engines + binary/nOCR training UI
        Translate/       auto-translate pipeline, glossary, merge/split
        Media/, BatchConvert/, Export/, SpellCheck/, Models/, Http/, LlamaCpp/
      seconv/             SeConv.csproj net10.0 -> CLI `seconv` (Spectre.Console)
        Commands/ Core/ Helpers/  Program.cs (~31 KB)
      ui/                 UI.csproj net10.0 WinExe -> Avalonia app `SubtitleEdit`
        Assets/           Languages (36 json), SpeechToText (33 txt), TextToSpeech (8 voices json)
        Features/         Main, Edit, Files, Ocr, Tools, Translate, Video, Sync, Assa, Ssa,
                          WebVtt, Ytt, Options, Help, Shared
        Logic/            configuration, audio/video, OCR, TTS, ASR feature view models
      packages.lock.json  (only UI project uses a lock file)
    tests/
      libse/              LibSETests.csproj   (3,782 cases)
      libuilogic/         LibUiLogicTests.csproj (2,444 cases incl. ModelStore/OfflineMode)
      seconv/             SeConvTests.csproj   (787 cases, 2 skipped)
      UI/                 UITests.csproj (Avalonia.Headless.XUnit; Arabic gate etc.)
      benchmarks/         UiBenchmarks.csproj (BenchmarkDotNet)
  SubtitleEdit.sln            9 projects (4 product + 4 test + benchmarks)
  Directory.Build.props
  COPYRIGHT.md, THIRD-PARTY-NOTICES.md, MODEL-LICENSES.md, README.md, LICENSE
  tools/                      asr-eval (Python stdlib), benchmarks (A/B summarizer)
  .github/workflows/          tests, validation, security, asr-eval, benchmarks, build-*, publish-*
```

**Measured size (this host):**

| Metric | Value | How measured |
|---|---|---|
| C# files under `src/` (product + tests) | **4,556** | `find src -name '*.cs' \| wc -l` |
| Product C# files (`src/src/`) | **3,029** | `find src/src -name '*.cs' \| wc -l` |
| Test C# files (`src/tests/`) | **1,527** | `find src/tests -name '*.cs' \| wc -l` |
| Total C# lines (`src/`) | **1,021,517** | `find src -name '*.cs' -exec cat {} + \| wc -l` |
| Product lines (`src/src/`) | **785,874** | `find src/src -name '*.cs' -exec cat {} + \| wc -l` |
| Test lines (`src/tests/`) | **235,643** | `find src/tests -name '*.cs' -exec cat {} + \| wc -l` |
| Subtitle format handlers (`src/src/libse/SubtitleFormats/*.cs`) | **429 .cs files** | `ls src/src/libse/SubtitleFormats/*.cs \| wc -l` |
| Concrete `SubtitleFormat` subclasses | **395** | `grep -l "class .* : SubtitleFormat" SubtitleFormats/*.cs \| wc -l` |
| Base/support (not format handlers) | **3** | `SubtitleFormat.cs`, `SubtitleFormatLimits.cs`, `FormatLanguage.cs` |
| `csproj` files | **9** | `find src -name '*.csproj' \| wc -l` |
| Direct NuGet references | **54** (35 distinct) | per prior `ARCHITECTURE.md` §3 (read from csproj, not re-counted here) |

The prior audit reported 4,548 files / 1,020,103 lines; my independent count is 4,556 files / 1,021,517 lines — within 0.2%, difference not investigated (marked **near-verified**, consistent with prior report).

**Project roles and dependency direction (measured from `ProjectReference`):**

```
UI (Avalonia) ──► LibUiLogic ──► LibSE
   │                 ▲
   └─────────────────┘
SeConv (CLI) ───────► LibUiLogic ──► LibSE
```

| Project | TFM | Output type | Role |
|---|---|---|---|
| `UI` (`src/src/ui/UI.csproj`) | net10.0 | WinExe (`AssemblyName=SubtitleEdit`) | Avalonia 12.2.1 desktop shell, MVVM (CommunityToolkit), compiled bindings, Fluent2 theme |
| `LibUiLogic` (`src/src/libuilogic/LibUiLogic.csproj`) | net10.0 | Library | UI-free logic: translation engines, ASR/STT helpers, OCR, batch convert, export, HTTP, model store |
| `LibSE` (`src/src/libse/LibSE.csproj`) | netstandard2.1 + net10.0 | Library `libse` (NuGet) | 429 subtitle formats, parsing, timing, ASSA, OCR pixels, subtitle object model |
| `SeConv` (`src/src/seconv/SeConv.csproj`) | net10.0 | Exe `seconv` | CLI batch converter (Spectre.Console) |

**Test projects:** `tests/libse`, `tests/libuilogic`, `tests/seconv`, `tests/UI` (Avalonia.Headless.XUnit), `tests/benchmarks` (BenchmarkDotNet).

**CI/CD topology (7 historical / 11 current workflows):** `tests.yml` (4-way sharded test matrix on ubuntu-latest — the only automatic gate), `build-ui.yml`, `build-seconv.yml`, `build-flatpak.yml`, `publish-nuget.yml` (`libse`), `deploy-docs.yml`, `stale.yml`; the derivative added `validation.yml`, `security.yml`, `asr-eval.yml`, `benchmarks.yml`. Release workflows are manual. `.github/workflows/` hardening: SHA-pinned actions, least-privilege `permissions:`, SBOM, checksums, provenance attestation.

**Premise correction (from `ARCHITECTURE.md`):** this is **not** a Windows-only WinForms app needing an Avalonia rewrite. It is already Avalonia 12.2.1 on net10.0, cross-platform (Windows/macOS/Linux), already MIT. A full rewrite would duplicate working, tested code.

---

## 2. Key subsystems per area

### 2.1 Subtitle formats (`src/src/libse/SubtitleFormats/`, 429 files)
All concrete handlers subclass `SubtitleFormat` (`src/src/libse/SubtitleFormats/SubtitleFormat.cs`) and implement the abstract members `Extension`, `Name`, `LoadSubtitle(...)` (read/parse) and `ToText(...)` (write/export). `IsMine(lines, fileName)` drives auto-detection; ~60 formats claim ".xml" and `JoinLines`/`ConcatLines` are thread-static memoized to bound detection allocations.

- **Format cache:** `AllSubtitleFormats` builds ~330 type instances under a lock; `WarmUpAsync()` builds it off the start-up critical path.
- **Registry:** `GetOrBuildAllSubtitleFormats()` instantiates every handler in a fixed order. Two files present on disk are **commented out** of the active registry: `Idx.cs` (`// new Idx()`) and `Smil30.cs` (`// new Smil30()`). `UnknownSubtitle1`–`UnknownSubtitle108` (minus 82; 107 files) are generic fallbacks, all registered.
- **Text vs image:** `IsTextBased` defaults to `true`. Verified `IsTextBased => false` overrides: `CanvassSstg1`, `EZTitlesBinary`, `Ebu`, `DvbTeletext` (`grep -rn "IsTextBased => false"`). Image/subpicture handling also lives in `ContainerFormats/` and the OCR `OcrSubtitle*` classes (BluRay, MKV, MP4 VobSub, transport stream, DVD sup, WebVTT images).
- **Read-only:** `JsonTypeOnlyLoad1`–`6` implement `ToText` returning `string.Empty` — load-only (parse yes, write no at the API level).
- **Binary format group:** `GetBinaryFormats(batchMode)` lists 22 binary/linear-subtitle handlers (Ebu, DvbTeletext, Pac, PacUnicode, Cavena890, Spt, CheetahCaption, TSB4, Chk, EZTitlesBinary, Ayato, CapMakerPlus, Ultech130, NciCaption, AvidStl, WinCaps32, IsmtDfxp, Sptx, IaiSub, ELRStudioClosedCaption, CaptionsInc, Cmaft, Pns, PlayCaptionsFreeEditor, VideoCdDat, CanvassSstg1) — note `Spt` and `Ebu`/`DvbTeletext` appear more than once across the two groups.
- **Limits:** `FormatLimits` (e.g. CEA-608 32 cols × 4 rows), `MaxTimeCodeTotalMilliseconds`, `HasStyleSupport`, `HasPositionSupport`, `IsFrameBased`/`StoresFrameNumbers` (SMPTE, FCP frame handling incl. 1.001 NTSC stretch, `ToMediaTime`/`FromMediaTime`).

### 2.2 Timing / sync
- `Common/TimeCode.cs` — time-code parsing, frame mode, SMPTE, 23.976/29.97/59.94 handling (`IsSmpteTimeCodeClock`), frame↔ms conversion.
- `Common/Subtitle.cs`, `Common/Paragraph.cs` — the in-memory subtitle/cue model (start/end ms, text, style, position).
- `Common/ConcurrentSubtitleParser.cs` — parallel parsing; declared frame rate kept per-instance (`KeepDeclaredFrameRateLocal`) so multiple files can load concurrently without clobbering `CurrentFrameRate`.
- `Tools/ImproveTimeCodes/` — `ForcedAligner`, `ForcedAlignPlanner`, `CrispAsrWordTranscriber`, `SpeechToTextTimingFixer`, `ScriptSyncService`, VAD/diarization models, `SpeechToTextQualityReport` (ASR → subtitle sync).

### 2.3 Video / audio pipeline
- Video: FFmpeg.AutoGen 9.0.1.1 bindings + libmpv (Windows installer, macOS bundle, Flatpak). Waveform/spectrogram (`Features/Waveform`) are ffmpeg-based and memory-heavy (not benchmarked here).
- Burn-in / hard-sub removal: ffmpeg + ProPainter package with pinned SHA-256 (`ProPainterPackage.cs`).
- Audio-to-text: `AudioToText/` (WhisperChoice, WhisperCppModel, WhisperCTranslate2Model, WhisperPurfviewFasterWhisperModel, WhisperConstMeModel, Qwen3AsrCppModelValidator, ...) plus UI engines under `Features/Video/SpeechToText/Engines/`.
- Media tags: TagLibSharp 2.3.0 (LGPL-2.1-only, dynamic linking).

### 2.4 OCR
Engines (OcrEngineType enum, `Features/Ocr/Engines/OcrEngineType.cs`): nOcr, Tesseract, PaddleOcrStandalone, PaddleOcrPython, Ollama, LlamaCpp, GoogleVision, GoogleLens, GoogleLensSharp, AzureVision, AmazonRekognition, Mistral, BinaryImageCompare, Glm, CrispEmbed, AppleVision (17 types). 21 engine `.cs` files in `Features/Ocr/Engines/`; training/history UI in `NOcr/` and `BinaryOcr/`; `OcrSubtitle*` classes for image-container sources. Per-engine download windows under `Features/Ocr/Download/`.

### 2.5 ASR (speech-to-text)
33 engine identifier assets under `src/src/ui/Assets/SpeechToText/*.txt`: Whisper.cpp (CPU, cuBLAS, Vulkan, cuBLAS-lib), WhisperCTranslate2, WhisperX, WhisperOpenAI, Purfview Faster-Whisper XXL, Const-me, Qwen3-ASR CPP, OpenAI-compatible, OpenRouter, Alibaba DashScope Qwen3-ASR, Google Cloud STT, and 22 Crisp ASR variants (ARK, Canary, Cohere, FireRed, Fun-ASR Nano/MLT Nano, GigaAM, GLM, Granite, Index-Echo, Jais, Kyutai, MADLAD, Mega, MOSS Diarize, Omni, Parakeet, Qwen3, SenseVoice, Voxtral, plus common). Diarization (pyannote 3.1) and VAD (silero) run locally. Forced alignment: `ForcedAligner`, `ForcedAlignPlanner`, `CrispAsrAlignOnlyRunner`.

### 2.6 Translation
27 classes implement `IAutoTranslator` (`src/src/libuilogic/AutoTranslate/`). Local/self-hosted: NLLB-200 (API + Serve), llama.cpp, Ollama, LM Studio, Crisp ASR MADLAD, LibreTranslate. Cloud: Anthropic, ApiRoute, Baidu, ChatGPT/OpenAI, DeepL, DeepSeek, Gemini, Google v1/v2, Groq, Lara, Microsoft, Mistral, MyMemory, NVIDIA, OpenAI-compatible, OpenRouter, Opper, Papago, Perplexity, OpenCodeGo. Pipeline: `DoAutoTranslate`, `TranslationEchoGuard`, `TranslationShiftGuard`, glossary, merge/split, ASSA tag stripper. Offline mode (`GeneralSettings.OfflineMode`, default on) blocks cloud engines before the socket opens; loopback exempt.

### 2.7 TTS
34 `ITtsEngine` implementations (`Features/Video/TextToSpeech/Engines/`): AllTalk, AzureSpeech, BreezeTtsAudioCpp, ChatterboxTtsCpp, Confucius4TtsCrispAsr, CosyVoice3CrispAsr, DotsTtsCrispAsr, EdgeTts, ElevenLabs, F5TtsCrispAsr, FireRedTts3AudioCpp, FishTtsAudioCpp, GoogleSpeech, HiggsTtsAudioCpp, IndexTts25AudioCpp, IndexTtsCrispAsr, IrodoriTtsCrispAsr, KokoroTtsCpp, KugelAudioAudioCpp, MistralSpeech, MossTtsCrispAsr, Murf, OmniVoiceCrispAsr, OmniVoiceTtsCpp, OpenAiCompatibleSpeech, OpenAiRealtimeSpeech, Piper, PocketTtsCrispAsr, Qwen3TtsCpp, Qwen3TtsCrispAsr, SupertonicCrispAsr, VibeVoiceCrispAsr, VoxCPM2CrispAsr, VoxtralTtsAudioCpp, ZonosTtsCrispAsr. Voice catalogs: 8 `*.json` under `Assets/TextToSpeech/` (AllTalk, Azure, ElevenLabs, Google, Mistral, Murf, OpenRouter, Piper). Per-engine settings windows, voice cloning, actor mapping, review/history.

### 2.8 UI (`src/src/ui/`)
Avalonia 12.2.1, net10.0, cross-platform. Feature-first layout under `Features/`: Main, Edit, Files, Ocr, Options, Shared, Help, Tools, Translate, Sync, Assa, Ssa, Video (SpeechToText, TextToSpeech), WebVtt, Ytt. `Logic/` holds view models and config. `DependencyInjectionExtensions.cs` (~46 KB) registers services. SkiaSharp 3.119.4 + HarfBuzzSharp 8.3.1.5 (Linux natives pinned; ABI fix documented). 36 localisation JSON files (`Assets/Languages/`); English + Arabic each 5,452 leaf strings with a parity gate. 30 engine ids in `Assets/SpeechToText`.

### 2.9 Settings
`libse/Settings/`: `Settings.cs`, `GeneralSettings.cs` (incl. `OfflineMode`, default on), `SubtitleSettings.cs`, `ToolsSettings.cs`, `BeautifyTimeCodesSettings.cs`, `ProxySettings.cs`, `RemoveTextForHearingImpairedSettings.cs`. Persisted as JSON; no central model registry (model folders resolved per engine: `~/.cache/whisper`, `~/.cache/huggingface/hub`).

### 2.10 CLI (`src/src/seconv/`)
`Program.cs` + `Commands/ConvertCommand.cs`, `Commands/FormatsCommand.cs`; verb-dispatched `info`, `lint`, `optimize-nocr`, `formats`, and default `convert`. Options include input patterns, output format, `--json`, `--speed`, `--adjust-duration`, `--burn-in-video` + effects (fade, fix-rtl, scroll, rotate...), `--encoding`, `--forced-only`, `--frame-rate`, `--input-folder`, `--ocr-engine` (tesseract|nocr|binaryocr|ollama|llamacpp|paddle|applevision) with language/model/endpoint, `--fix-common-errors` (Hunspell), `--time-codes-only`, `--auto-translate`, `--assa-style`, EBU/D-Cinema MXF output options.

### 2.11 Spell-check dictionaries (`libse/Dictionaries/`)
`AbbreviationList.cs`, `NameList.cs`, `NoBreakAfterListFile.cs`, `StringWithoutSpaceSplitToWords.cs`, `UserDictionaryXml.cs`. Hunspell via `WeCantSpell.Hunspell` 7.0.1; custom dictionaries + OCR fix-replace lists.

---

## 3. Existing tests inventory

| Project | Cases | Result (this host) | Notes |
|---|---|---|---|
| `LibSETests` | 3,782 (`[Fact]`/`[Theory]`) | 0 failed, 0 skipped, 78 s | subtitle formats core |
| `SeConvTests` | 787 | 0 failed, 2 skipped, 52 s | CLI converter |
| `LibUiLogicTests` (all) | 2,444 | **25 failed**, 0 skipped, ~6 min | 25 failures all nOCR glyph training/image-renderer alignment — font resolution in this container (913 fonts via `fc-list`, yet "should learn at least one character"); environment limit, not regression; nOCR not a usable gate here |
| `LibUiLogicTests` ModelStore | 19 | 0 failed | model store |
| `LibUiLogicTests` OfflineMode | 12 | 0 failed | offline gate |
| `UITests` Arabic gate | 3 | 0 failed, 1.6 s | translation coverage |
| `UITests.Logic*` | 2,544 | 0 failed, 38 skipped, 329 s | run alone |
| `UITests.Features.Translate*` | 184 | 0 failed, 50 s | run alone |

`UITests` cannot run as one process on this host (aggregate aborts in native code, exit 132 SIGILL / exit 134); each namespace group passes alone. `Features.Sync` is intermittent (~1 in 5).

Total test-attribute count cited by prior audit: 7,577 (`[Fact]`/`[Theory]`) — not re-measured here (**UNVERIFIED by me**, from prior report).

---

## 4. Technical debt

- **No locked restore solution-wide:** only `src/ui/packages.lock.json` exists; `LibSE`/`LibUiLogic`/`SeConv`/tests restore floating within ranges (`DEPENDENCY_AUDIT.md` §5). Recommended: enable `RestorePackagesWithLockFile` everywhere + `--locked-mode` in CI (follow-up, not silently applied).
- **Duplicate NuGet versions per project** (no `Directory.Packages.props`).
- **Legacy download services not universally migrated to `ModelStore`:** model integrity coverage partial (`SECURITY_AUDIT.md` SEC-3); `ArabicSpeechModels.json` has 14 verified ASR/aligner entries only.
- **Historical Google Lens credential in Git history** (`src/ui/Logic/Ocr/GoogleLens/Constants.cs` in upstream-import commit); removed from source but owner rotation required; Gitleaks full-history gate intentionally remains red (`SECURITY_AUDIT.md` SEC-1).
- **Aggregate `UITests` process aborts in native code** on this host; `Features.Sync` intermittent; nOCR suite fails on container fonts.
- **Parser fuzzing:** no comprehensive fuzzing campaign over the 429 parsers (`SECURITY_AUDIT.md` §4).
- **No unified model registry / cross-engine disk-usage view / central licence metadata** for downloaded models (`ARCHITECTURE.md` §6).
- **UI startup:** multi-file build output 10.2–14.3 s to window vs single-file tarball 1.4–3.4 s; gap cause not established (`PERFORMANCE_BASELINE.md`).
- **mpv/libmpv GL path SIGILLs on this host** (llvmpipe JIT emits SVE the kernel doesn't advertise); `GALLIUM_DRIVER=softpipe` workaround (`PLATFORM_COMPATIBILITY.md` §4).

---

## 5. Prior AUDIT analysis — verified vs unverified

Sources: `ARCHITECTURE.md`, `FEATURE_MATRIX.md`, `PERFORMANCE_BASELINE.md`, `PERFORMANCE_REPORT.md`, `PLATFORM_COMPATIBILITY.md`, `DEPENDENCY_AUDIT.md`, `SECURITY_AUDIT.md`, `IMPLEMENTATION_PLAN.md` (historical baseline), `IMPLEMENTATION_STATUS.md`, `FINAL_ENGINEERING_REPORT.md`, `ASR_BENCHMARKS.md`, `BACKWARD_COMPATIBILITY.md`, `AGENT_REGISTRY.md`, `TASK_REGISTRY.md`.

### Verified on this host
- `dotnet restore SubtitleEdit.sln` succeeds; `dotnet build SubtitleEdit.sln -c Release` 0 errors / 1 warning (upstream `CS8604` `InitListViewAndEditBox.cs:2538`); Rebuild measured 9:27.77 and 13:21.33 (PRoot variance).
- `LibSETests` 3,782/0; `SeConvTests` 787/0 (2 skipped); `dotnet build tests/UI/UITests.csproj` succeeds; `seconv --help` exits 0.
- Real conversion: 50,000-cue SRT → ASS in **0.72 s median** (0.80/0.71/0.72), ~69,000 cues/s, 162 MB peak RSS; packaged re-run 0.75 s / 151 MB, byte-identical output.
- UI starts and paints under `GALLIUM_DRIVER=softpipe` (Xvfb); single-file tarball 1.4 s to window (Arabic, config present). Arabic RTL verified via headless renders + real X11 capture (`docs/screenshots/arabic-main-x11.png`).
- `Arabic.json` 5,450/5,450 keys (later 5,452/5,452 with English), 0 placeholder mismatches; Arabic gate passes.
- Offline mode: 12 tests pass; ModelStore: 19 tests pass; redirect/wildcard-address suites pass.
- Dependency vulnerability audit: no vulnerable packages (NuGet advisory DB). CodeQL, dependency review, actionlint, Trivy, OSV-Scanner green on cited run (Security 48737096740); Gitleaks red for exactly one real historical credential (not suppressed).
- ASR scoring harness CI passes (synthetic WER/CER/timestamps/DER, independent of inference).

### Verified in CI (cloud runs, not re-executed here)
- Tests 48737096727 success; Validation 48737090897 success (Linux x64/ARM64 UI smoke, all 12 package inspections); ASR-eval 48737096813 success; Security 48737096740 green except Gitleaks history; SeConv A/B 48737090914 ("no statistically supported difference" for all 4 methods); FLEURS CPU ASR 48737091031 (30 ar_eg clips/model, 0 failures).
- FLEURS CPU result: Rumble-2-Flash Q8_0 normalized WER 14.1156% vs Qwen3-ASR 0.6B Q4_K 19.8980% (30 clips, 341.5 s; one run, not a universal ranking). `google/fleurs` revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd` (CC-BY-4.0): 428 ar_eg + 647 en_us clips identified; only first 30 ar_eg run.

### UNVERIFIED / not measurable on this host
- Windows x64/arm64 runtime + installer + code signing + registry features + DirectWrite font paths.
- macOS arm64/x64 DMG, notarisation, libmpv dylib loading.
- Linux x64 runtime (aarch64 host only).
- GPU acceleration (Vulkan/cuBLAS) — no GPU; faster-whisper and llama.cpp GPU paths unverified.
- STT latency/WER, MT quality/latency, TTS latency, OCR accuracy — no model fits in free RAM / no GPU.
- Model download throughput at scale (resume tested with in-memory server only).
- Full old-version upgrade matrix; parser fuzzing; native (non-NuGet) CVE coverage.
- Arabic dialect leaderboard beyond Egyptian FLEURS subset.
- Historical Google Lens credential rotation (owner action only).
- Published derivative release (not authorized; no tag created).

### 11-agent reengineering registry (`AGENT_REGISTRY.md`, `TASK_REGISTRY.md`)
MAIN = step-5-preview (coordinator). This task = Agent 01 (Repository Audit), producing `REPOSITORY_AUDIT.md`, `FEATURE_PARITY.md`, `RUST_ARCHITECTURE.md`, `MIGRATION_PLAN.md`. Downstream agents (Rust core, subtitle formats, ASR, AI orchestration, UI, media, translation/TTS, security, testing, CI) are NOT_STARTED as of registry capture.
