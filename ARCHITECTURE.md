# Architecture

See [`AUDIT/RUST_ARCHITECTURE.md`](AUDIT/RUST_ARCHITECTURE.md) for the full design.
This is the short version.

## Workspace layout

```
apps/desktop      iced 0.14 editor shell (open, edit, save, media preview, OCR, AI translation, checks)
apps/cli          `subtitle-edit-cli` — batch convert/inspect CLI (clap)
crates/
  core            Subtitle / Paragraph / TimeCode data model (sync, no deps)
  subtitle-timing frame↔ms conversion, SMPTE, NTSC 1.001 rates
  subtitle-formats format parsers/emitters behind one `SubtitleFormat` trait
                  + a `FormatRegistry` (25 families, 35 C# identifiers)
  subtitle-engine  edit operations and validation over the data model
  audio-engine     ffmpeg waveform decode (display peaks; see AUDIT/MEDIA_PIPELINE_DESIGN.md)
  video-engine     ffprobe metadata and still RGBA frame extraction
  media-pipeline   container mux/demux, embedded subtitles, chapters
  asr-engine       speech recognition trait + backends
  forced-alignment word-level timing
  diarization      speaker diarization
  ai-orchestrator  the privacy gate and provider routing (local/cloud/hybrid)
  model-manager    model catalog, SHA-256-verified downloads
  model-runtime    local inference runtime abstraction
  cloud-providers  cloud adapters (user-configured credentials)
  local-providers  local adapters (whisper.cpp, llama.cpp, ONNX)
  translation-engine  translation trait + engines
  tts-engine          text-to-speech trait + engines
  ocr-engine          OCR trait + engines (real Tesseract CLI adapter, desktop panel)
  database            SQLite settings/metadata (rusqlite)
  settings            typed settings, JSON persistence, offline-by-default
  plugin-system       plugin loading (hardened extractor)
  ui-components       shared widgets
  security            security helpers shared by the app
  testing             shared test helpers
fuzz/              cargo-fuzz targets (separate workspace)
```

## Rules

- `core` is synchronous and dependency-free; everything else may depend on it.
- `ai-orchestrator` holds the single privacy gate: every AI request is
  classified `local_process` / `loopback` / `remote` before it runs; offline
  mode blocks all remote destinations; user content is never inspected by a
  health check. The desktop's AI panel calls translation only through this
  invoker: a loopback endpoint runs under Local Only, while a remote endpoint
  needs both the translation category opt-in and the user's consent checkbox.
  The bearer token is resolved per call from the environment variable the
  preference names; only that name is stored.
- One `ModelStore` serves every AI feature: SHA-256 + size verification, resumable
  downloads, atomic install.
- Format parsers never trust input length; the fuzzing plan targets the binary
  formats first (`AUDIT/FUZZING_PLAN.md`).