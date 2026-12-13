# Feature Matrix

> **Historical C# snapshot.** This matrix measures the upstream C# tree, not the
> Rust workspace. Current Rust status is in `CURRENT_STATE.md`.

What the snapshot actually contains, measured from source on 2026-12-07, and where the Arabic-first
and offline-first work changes it. "Verified" means a test or a command was run on this host;
"read" means the code was read but not executed (no model, no GPU, or the wrong OS).

## 1. Core editing

| Capability | State | Evidence |
|---|---|---|
| Subtitle formats | 429 handlers in `src/libse/SubtitleFormats` | counted from source |
| Time-code editing, frame mode, SMPTE | present | `src/libse/Common/TimeCode.cs`, UI tests |
| Spell check, names list, dictionaries | present, Hunspell + custom | `WeCantSpell.Hunspell`, `Dictionaries/` |
| Waveform / spectrogram | present; ffmpeg-based | `src/ui/Features/Waveform`, `AUDIT/ARCHITECTURE.md` |
| Video player with mpv | present | `src/libmpv`, `LibMpv` services |
| Burn-in / hard-sub removal | present (ffmpeg, ProPainter package with pinned SHA-256) | `ProPainterPackage.cs` |
| Command-line converter | `seconv`, Spectre.Console | measured below |
| Plugins | present, zip-installed through a hardened extractor | `ZipUnpacker.cs` |

## 2. Translation engines (`src/libuilogic/AutoTranslate`)

27 classes implement `IAutoTranslator`. Grouped by where the text goes:

**Local / self-hosted — work with offline mode on (loopback is exempt)**

| Engine | Transport |
|---|---|
| NLLB-200 (API) | HTTP, user-supplied server |
| NLLB-200 (Serve) | HTTP, user-supplied server |
| llama.cpp | HTTP, spawned loopback server |
| Ollama | HTTP, default `localhost:11434` |
| LM Studio | HTTP, default loopback |
| Crisp ASR MADLAD | in-process / local server |
| LibreTranslate | self-hostable, URL is user setting |

**Cloud — blocked by offline mode until the user turns it off**

Anthropic, ApiRoute, Baidu, ChatGPT/OpenAI, DeepL, DeepSeek, Gemini, Google (v1 and v2), Groq, Lara,
Microsoft Translator, Mistral, MyMemory, NVIDIA, OpenAI-compatible, OpenRouter, Opper, Papago,
Perplexity.

There is no hidden default that uploads a file: every cloud engine needs a key or a URL entered by
the user, and `OfflineMode` now refuses the request before the socket opens.

## 3. Speech to text (`WhisperChoice` + `src/libuilogic/AudioToText`)

Measured engine identifiers: OpenAI Whisper API, whisper.cpp (CPU, cuBLAS, Vulkan, cuBLAS-lib),
WhisperX, Const-me, CTranslate2/faster-whisper, stable-ts, Purfview Faster-Whisper-XXL, Qwen3 ASR
CPP, and 23 Crisp ASR variants (Parakeet, Canary, Cohere, Qwen3, GigaAM, GLM, FireRed, Fun-ASR Nano
and MLT Nano, Granite, Index-Echo, Jais, Omni, Kyutai, MADLAD, Mega, MOSS Diarize, SenseVoice, ARK,
Voxtral), plus OpenAI-compatible, OpenRouter, Alibaba DashScope Qwen3-ASR and Google Cloud STT.

Arabic coverage: Cohere-transcribe (Crisp) and Whisper large-v3 are the two local options with
published Arabic performance; both are downloadable per engine. Diarization (pyannote 3.1) and VAD
(silero) run locally.

## 4. Text to speech

Piper, Chatterbox, AudioCpp, Confucius4, Dots, F5, IndexTTS 2.5, VibeVoice and Qwen3-TTS, each with
its own settings page and download flow. Arabic quality was **not** measured: no model could be run
on this host (see PERFORMANCE_BASELINE.md), so no claim is made.

## 5. OCR

| Engine | Notes |
|---|---|
| Tesseract | bundled binaries, language packs |
| PaddleOCR | via downloaded model |
| CrispEmbed | local embedding model |
| llama.cpp vision | local GGUF |
| Ollama vision | local or remote host (now gated) |
| Google Lens | online; blocked by offline mode; requires the user's own API key, never a compiled-in key |
| Binary OCR + nOCR | built-in, training-based |

## 6. Arabic

| Item | Before this work | After |
|---|---|---|
| UI strings in `Arabic.json` | 5,316 / 5,450 at the original audit | **5,452 / 5,452** |
| Placeholder parity | several `{0}` mismatches | **0 mismatches** |
| Automated gate | none | `tests/UI/.../ArabicTranslationCoverageTests.cs`, 3 tests, passing |
| RTL layout | present upstream (`RightToLeftMode`, `fix-rtl` burn-in effect) | unchanged; verified visually in a real X11 session (`docs/screenshots/arabic-main-x11.png`) and in the headless render |

The gate fails the build when a key is added to `English.json` and not to Arabic, when a `{0}`-style
placeholder differs, or when the version field is stale. That is what stops the file from silently
drifting back to 98%.

## 7. Offline mode (new)

| Item | State |
|---|---|
| Setting | `GeneralSettings.OfflineMode`, default **on** |
| UI | Options → Settings → General → "Offline mode (block internet access)" |
| Enforcement | `OfflineModeHttpClientHandler` wraps the single handler factory every `HttpClient` in the app and every DI-registered download/translate/update client uses; `LegacyDownloader` checks explicitly because WebRequest bypasses handlers; `seconv` Ollama OCR, `seconv` `--ocr-url` and the UI llama.cpp OCR client use the guarded handler; the embedded CrispEmbed client is guarded too even though it is loopback-only |
| Loopback | exempt only for actual loopback destinations (127.0.0.0/8, ::1, localhost) so local model servers keep working; wildcard bind addresses `0.0.0.0` and `[::]` are not exempt |
| Failure mode | `OfflineModeException` naming the host, not a silent timeout |
| Tests | `tests/libuilogic/Http/OfflineModeTests.cs` plus redirect, guarded-client and wildcard-address suites; run in the four-shard Tests workflow |

## 8. Model management (new)

| Item | State |
|---|---|
| Manifest format | `ModelManifest` / `ModelManifestEntry`: id charset + path containment, mandatory 64-hex SHA-256, https-only (loopback allowed), duplicate ids rejected, non-commercial licence flagged |
| Installer | `ModelStore`: resumable `download.part`, `Range` request, restart when the server answers 200, SHA-256 verification, atomic rename, `model.json` metadata, verify/delete/disk-usage |
| Tests | `ModelStoreTests`, manifest and disk-space suites in `tests/libuilogic`; controlled engine-archive rejection tests in `tests/UI/Logic/Download` |
| Wired into the existing per-engine downloaders | **partial** — 14 verified ASR/aligner manifest entries; CrispASR, CrispEmbed and Qwen3 ASR.cpp archives verify pinned hashes. Universal `ModelStore` migration is not claimed |

## 9. Not present, and not claimed

- No telemetry, and no plan to add any.
- No cloud sync, no accounts.
- No Arabic dialect-specific translation model was benchmarked; only licences and availability were
  verified.
- Windows and macOS artifacts were not built or launched on this host.
