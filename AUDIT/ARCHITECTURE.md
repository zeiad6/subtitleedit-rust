# Architecture Audit — Subtitle Edit (upstream snapshot)

Audited snapshot: `772d63c044f57680aae3cdfb8fa336f1eeba6faf` (2026-12-06, `main`),
UI string version `v5.5.0-beta21`.

> This document records what the code actually contains, measured from the tree, not
> from the README. Anything not executed on this host is marked **not re-verified here**.

## 1. Premise correction

The original brief assumed a Windows-only WinForms application that would need an
Avalonia rewrite. That premise is stale. The audited snapshot is already:

- **Avalonia 12.2.1**, `net10.0`, `OutputType=WinExe`, single UI codebase for
  Windows, macOS and Linux (`src/ui/UI.csproj`).
- **MIT licensed** (`LICENSE`, "Copyright (c) 2026 Nikolaj Olsson").
- Shipping cross-platform release jobs: `build-windows`, `build-macos`,
  `build-linux`, `build-linux-flatpak`, `build-linux-flathub`, plus `seconv` and a
  NuGet package (`src/libse`).
- Already containing a large local-AI stack (see FEATURE_MATRIX.md).

Consequently, a full rewrite, a WinForms→Avalonia migration, or a new UI shell would
duplicate working, tested code. The real gaps are narrower and are listed in
IMPLEMENTATION_PLAN.md.

## 2. Solution layout

| Project | Path | TFM | Output | Role |
|---|---|---|---|---|
| UI | `src/ui/UI.csproj` | net10.0 | WinExe | Avalonia desktop app (`AssemblyName=SubtitleEdit`) |
| LibUiLogic | `src/libuilogic/LibUiLogic.csproj` | net10.0 | Library | UI-free logic: translation engines, audio/ASR helpers, HTTP |
| LibSE | `src/libse/LibSE.csproj` | netstandard2.1; net10.0 | Library `libse` | Subtitle formats, parsing, timing, ASSA, OCR pixels |
| SeConv | `src/seconv/SeConv.csproj` | net10.0 | Exe `seconv` | CLI converter (Spectre.Console) |

Dependency direction (measured from `ProjectReference`):

```
UI ──► LibUiLogic ──► LibSE
 │          ▲
 └──────────┘
SeConv ──► LibUiLogic ──► LibSE
```

Test projects: `tests/libse`, `tests/libuilogic`, `tests/seconv`, `tests/UI`
(Avalonia.Headless.XUnit), `tests/benchmarks` (BenchmarkDotNet).

## 3. Size and surface (measured)

| Metric | Value |
|---|---|
| C# files under `src` + `tests` | 4,548 |
| C# lines under `src` + `tests` | 1,020,103 |
| `src/` size | 56 MB |
| Subtitle format handlers (`src/libse/SubtitleFormats/*.cs`) | 429 |
| Translation engine classes (`src/libuilogic/AutoTranslate/*Translate.cs`) | 22 |
| Speech-to-text engine classes (`.../SpeechToText/Engines/*Engine*.cs`) | 20 |
| TTS engine files (`.../TextToSpeech/Engines/*.cs`) | 60 |
| OCR engine files (`src/ui/Features/Ocr/Engines/*.cs`) | 21 |
| UI localisation files (`src/ui/Assets/Languages/*.json`) | 36 |
| English UI leaf strings | 5,450 |
| Test cases (`[Fact]`/`[Theory]` attributes) | 7,577 |
| Direct NuGet references (all csproj) | 54 |
| Distinct NuGet packages | 35 |

## 4. UI composition

`src/ui/Features/` is the feature-first Avalonia layout: `Main`, `Translate`,
`Video/SpeechToText`, `Video/TextToSpeech`, `Ocr`, `Options`, `Tools`, `Assa`,
`Files`, `Shared`, `Help`.

- MVVM via `CommunityToolkit.Mvvm`; compiled bindings enabled
  (`AvaloniaUseCompiledBindingsByDefault`).
- Declarative UI helpers via `Avalonia.Markup.Declarative`.
- Fluent2 theme + Inter font; icons through `Optris.Icons.Avalonia`.
- SkiaSharp 3.119.4 + HarfBuzzSharp 8.3.1.5, with Linux natives pinned explicitly
  (ABI-mismatch fix documented in `UI.csproj`, issues #11864/#11931).
- Video uses `FFmpeg.AutoGen` and libmpv (Linux/macOS instructions in README).
- Localisation JSON is case-insensitive (`SeLanguageJsonContext`,
  `PropertyNameCaseInsensitive = true`), which is why some files use PascalCase
  top-level keys.

## 5. Local-AI stack (already present)

- **ASR**: Crisp ASR family (20+ model wrappers: Qwen3, Parakeet, Canary, SenseVoice,
  Voxtral, Granite, Kyutai, GLM, Cohere, FireRed, FunASR, GigaAM, Jais, MADLAD,
  Mega, MOSS diarize, IndexEcho, Ark), Whisper.cpp (CPU/CuBLAS/Vulkan), CTranslate2,
  Purfview faster-whisper XXL, WhisperX, plus online engines (OpenAI,
  OpenAI-compatible, OpenRouter, DashScope, Google).
- **Forced alignment/sync**: `ForcedAligner`, `ForcedAlignPlanner`,
  `CrispAsrAlignOnlyRunner`, `ScriptSyncService`, VAD model, diarization models,
  `SpeechToTextTimingFixer`, `SpeechToTextQualityReport`.
- **Translation**: Ollama, LM Studio, llama.cpp, LibreTranslate, NLLB (API + serve),
  Crisp ASR MADLAD, plus commercial/online engines (DeepL, Google, Gemini, Claude,
  ChatGPT, DeepSeek, Groq, Mistral, OpenRouter, Baidu, Papago, Microsoft, MyMemory,
  Nvidia, Opper, Perplexity, Lara, API route).
- **TTS**: Piper, Chatterbox, IndexTTS, Confucius, DotsTTS, ElevenLabs, Google.
- **OCR**: CrispEmbed (local llama.cpp), PaddleOCR, Tesseract, NOcr, Google Lens.
- **Model downloads**: per-feature download windows under
  `src/ui/Features/**/Download*`; SHA-256 is computed and written to a
  `.installed.sha256` sidecar (e.g. `DownloadSpeechToTextEngineViewModel`), used to
  detect installed changes — not to verify against a published expected digest.

## 6. Data and model locations

Models are not in Git and not in `Assets`; engines resolve their own folders:

- Whisper: `~/.cache/whisper` (`WhisperModel.ModelFolder`).
- CTranslate2 / faster-whisper: `~/.cache/huggingface/hub`
  (`WhisperCTranslate2Model.ModelFolder`).
- Per-engine model roots via `ISpeechToTextEngine.GetAndCreateWhisperModelFolder`.
- Deletion of installed STT models is centralised in
  `src/ui/Features/Video/SpeechToText/SpeechToTextModelFiles.cs` (issue #17313).

There is **no unified model registry, no cross-engine disk-usage view, and no
central licence metadata** for downloaded models. See IMPLEMENTATION_PLAN.md.

## 7. CI/CD topology

7 workflows in `.github/workflows/`:

| Workflow | Trigger | Scope |
|---|---|---|
| `tests.yml` | PR, push to main | Restores/builds solution; 4-way sharded test matrix on `ubuntu-latest` |
| `build-ui.yml` | workflow_dispatch | Windows, macOS, Linux, Flatpak, Flathub builds + release |
| `build-seconv.yml` | workflow_dispatch | CLI binaries per RID + release assets |
| `build-flatpak.yml` | workflow_dispatch | Flatpak bundle |
| `publish-nuget.yml` | workflow_dispatch | `libse` package |
| `deploy-docs.yml` | workflow_dispatch | Jekyll docs to GitHub Pages |
| `stale.yml` | schedule | Issue/PR housekeeping |

`tests.yml` is the only automatic gate; release workflows are manual and do not
enforce that the test workflow passed for the same commit. See SECURITY_AUDIT.md
and IMPLEMENTATION_PLAN.md.

## 8. Assets and packaging

- `installer/WindowsInno` (Inno Setup), `installer/Product.wxs` (WiX),
  `installer/macBundle`, `installer/flatpak` (+ `flathub` manifest variant).
- Icons/branding live in `src/ui/Assets` and `Themes/`.
- No native binaries or model weights are committed.

## 9. Verification status on this host

Host: Ubuntu 26.04 PRoot, **aarch64**, 10 GB RAM, .NET SDK 10.0.404 installed by
this audit. `dotnet restore SubtitleEdit.sln` completed; solution build and test
results are recorded in PERFORMANCE_BASELINE.md. Windows/macOS runtime behaviour
and packaging were **not** executed here and are marked accordingly everywhere.

## 10. Derivative architecture and measured CI topology (current)

The original project boundaries remain unchanged. The derivative adds narrow gates rather than a second application shell. English and Arabic now have 5,452 leaf UI strings; the 14-entry Arabic ASR/aligner manifest is a verified subset, not a universal model registry.

There are 11 workflows: `tests.yml`, `validation.yml`, `security.yml`, `asr-eval.yml`, `benchmarks.yml`, `build-ui.yml`, `build-seconv.yml`, `build-flatpak.yml`, `publish-nuget.yml`, `deploy-docs.yml` and `stale.yml`. Release workflows are manual and now require exact-commit checks; validation and ASR scoring run automatically on the engineering branch and pull requests.

### System and project dependencies

```mermaid
flowchart LR
    User[User / Arabic RTL UI] --> UI[src/ui / Avalonia]
    CLIUser[Batch user] --> CLI[src/seconv]
    UI --> Logic[src/libuilogic]
    CLI --> Logic
    Logic --> Core[src/libse / 429 formats]
    UI --> Models[Model manifests + verified downloads]
    CLI --> Models
    Logic --> Offline[Offline HTTP handler / loopback exemption]
    Models --> Offline
```

### Configurable ASR pipeline (existing engines plus evaluation)

```mermaid
flowchart TD
    Audio[Audio input] --> Analyze[Decode and audio analysis]
    Analyze --> Choice{Engine and model selected}
    Choice --> Local[Local ASR / loopback server]
    Choice --> Cloud[Optional cloud ASR — offline mode must be disabled]
    Local --> Hypothesis[Raw transcript + timings]
    Cloud --> Hypothesis
    Hypothesis --> Align[Alignment / diarization / subtitle cues]
    Align --> Review[User review and edit]
    Hypothesis --> Eval[Reference/hypothesis JSON]
    Eval --> Metrics[Strict + normalized WER/CER, timestamps, DER]
    Metrics --> Artifacts[Canonical JSON evidence — not a model claim by itself]
```

### Model management

```mermaid
flowchart TD
    Manifest[Publisher URL + SHA-256 + size + license] --> Resume[Resume .part with Range]
    Resume --> Gate{200/206, Content-Range and free space valid?}
    Gate -->|no| Restart[Clean restart or explicit failure]
    Gate -->|yes| Download[Write partial bytes]
    Download --> Verify{Hash and declared size match?}
    Verify -->|no| Delete[Delete partial file / report integrity failure]
    Verify -->|yes| Publish[Atomic publication + metadata]
    Publish --> Recheck[Installed-file revalidation detects later tampering]
```

### Audio preprocessing and review boundaries

```mermaid
flowchart LR
    Input[Original media] --> Optional{Optional preprocessing enabled?}
    Optional -->|no| Clean[Clean-audio control]
    Optional -->|yes| Pre[VAD / normalization / separation as configured]
    Clean --> ASR[Same pinned ASR configuration]
    Pre --> ASR
    ASR --> Raw[Preserve raw hypotheses]
    Raw --> Quality[Quality comparison only with an explicit rule]
    Quality --> Manual[Manual correction remains authoritative]
```

### Build and release pipeline

```mermaid
flowchart TD
    Commit[Exact commit] --> Tests[Four Tests shards]
    Commit --> Security[CodeQL, dependency, lint, NuGet, Trivy, OSV, Gitleaks]
    Commit --> Validation[Cross-platform build, smoke, packages]
    Commit --> ASR[ASR scoring tests]
    Tests --> Gate{All required checks green?}
    Security --> Gate
    Validation --> Gate
    Gate -->|no| Stop[No release]
    Gate -->|yes| Package[Release packages + SHA256SUMS + SBOM]
    Package --> Provenance[Build provenance attestation]
    Provenance --> Owner[Human release-owner decision]
```

The current execution status and run links are maintained in `IMPLEMENTATION_STATUS.md`, not inferred from these diagrams.
