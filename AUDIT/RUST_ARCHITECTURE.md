# Target Rust Architecture — Subtitle Edit Reengineering

**Status:** design document (no Rust code written yet in this workspace). Agent 02 will create the workspace skeleton per this design.
**Evidence base:** `AUDIT/REPOSITORY_AUDIT.md` and `AUDIT/FEATURE_PARITY.md` (measured from `src/`). Crate names, traits, and data flows are a proposed design; nothing here is measured from Rust code.

## Guiding principles (from the audit)

1. **No UI rewrite for the sake of it.** The C# UI is already Avalonia cross-platform. The Rust port keeps the same project→crate separation: `ui` → `libuilogic` → `libse`, plus `seconv` CLI. Whether the Rust desktop shell is Avalonia (via a binding), Slint, egui, or iced is an open UI-framework evaluation (Agent 06, task 6.1); this document assumes a thin desktop crate over shared logic.
2. **Preserve the 429 formats one-for-one.** The format object model (`Subtitle`, `Paragraph`, `TimeCode`) is ported first; each format crate exposes `parse`/`emit` + `detect`.
3. **Offline-by-default.** Network is gated at a single handler factory; only true loopback is exempt. This is a security requirement, not an option (see `SECURITY_AUDIT.md` SEC-2).
4. **Evidence-first.** Every crate keeps its own unit tests; the C# test suites (3,782 / 787 / 2,444 cases) are the regression baseline to match.

---

## 1. Crate list (target workspace)

```
subtitle-edit/                  workspace root (Cargo.toml, workspace)
  crates/
    subtitle-core           libse equivalent: Subtitle, Paragraph, TimeCode, text utils
    subtitle-timing         TimeCode, frame/SMPTE conversion, 1.001 NTSC, Concurrent parser
    subtitle-formats        429 format parsers/emitters (generated/module per format family)
    subtitle-engine         edit script: split/merge, casing, styles, ASSA conversion, limits
    audio-engine            decode/resample (ffmpeg bindings), waveform, VAD
    video-engine            libmpv/ffmpeg video, burn-in, frame extraction
    media-pipeline          container mux/demux (MKV/MP4/TS/PS/MXF), embedded subs, chapters
    asr-engine              STT trait + local/cloud backends (whisper.cpp, Qwen3-ASR, Crisp, ...)
    forced-alignment        ForcedAligner, timing fixer, script sync, quality report
    diarization             speaker diarization (pyannote-equivalent)
    ai-orchestrator         local vs cloud vs hybrid routing, offline gate, provider selection
    model-manager           ModelManifest + ModelStore (SHA-256, resume, atomic install)
    cloud-providers         online ASR/MT/TTS/OCR providers (user key, gated by offline)
    local-providers         local ASR/MT/TTS/OCR backends
    translation-engine      IAutoTranslator equivalent: 27 engines, glossary, guards
    tts-engine              ITtsEngine equivalent: 34 engines, voice cloning
    ocr-engine              IOcrEngine equivalent: 17 engine types, nOCR/tesseract/paddle
    database                SQLite (rusqlite) settings + OCR/nOCR training DB + model metadata
    settings                typed settings (General incl. OfflineMode), JSON persistence
    plugin-system           zip-based plugin loader with hardened extractor (ZipUnpacker equiv)
    ui-components           shared widgets (time-code editor, waveform preview)
    desktop                 app shell (Avalonia-or-evaluated), MVVM, localisation
    cli                     seconv equivalent (clap), convert/info/lint/formats/optimize-nocr
```

Rationale for split: `subtitle-core`/`timing`/`formats` form the hermetic core (no network, no UI) — directly testable and the first migration target. `ai-orchestrator` sits between `asr-engine`/`translation-engine`/`tts-engine`/`ocr-engine` and the `cloud-providers`/`local-providers` backends, enforcing the offline gate. `model-manager` is a single download/integrity service used by all AI crates (addresses the C# "partial ModelStore migration" debt). `plugin-system` mirrors the C# zip-installed plugins.

---

## 2. Module boundaries

| Crate | Depends on | Forbidden deps | Public surface |
|---|---|---|---|
| `subtitle-core` | none | `audio-engine`, `video-engine`, `desktop`, `cli`, `tokio` (keep sync) | `Subtitle`, `Paragraph`, `TimeCode`, `SubtitleFormatLimits` |
| `subtitle-timing` | `subtitle-core` | UI, network | frame↔ms, SMPTE, `ConcurrentSubtitleParser` |
| `subtitle-formats` | `subtitle-core`, `subtitle-timing` | UI, network, `tokio` | `FormatRegistry`, `parse(lines) -> Result<Subtitle>`, `emit(&Subtitle) -> Result<String>`, `detect(lines) -> bool` |
| `subtitle-engine` | `subtitle-core`, `subtitle-formats` | UI | edit operations, style/ASSA helpers |
| `audio-engine` | `subtitle-core` | ffmpeg-native (isolated behind trait) | `decode_audio(path) -> Samples`, waveform |
| `video-engine` | `subtitle-core`, `audio-engine` | ffmpeg/libmpv native (isolated) | `VideoPlayer`, frame extraction, burn-in |
| `media-pipeline` | `subtitle-core`, `audio-engine`, `video-engine`, `subtitle-formats` | UI | MKV/MP4/TS/PS/MXF read/write, embedded subs, chapters |
| `asr-engine` | `subtitle-core`, `audio-engine` | `cloud-providers` (depends on US, not vice versa) | `AsrEngine` trait, `Transcript` |
| `translation-engine` | `subtitle-core` | `cloud-providers` | `Translator` trait |
| `tts-engine` | `subtitle-core`, `audio-engine` | `cloud-providers` | `TtsEngine` trait, `Synthesized` |
| `ocr-engine` | `subtitle-core`, `image` (isolated) | `cloud-providers` | `OcrEngine` trait |
| `ai-orchestrator` | all engine crates + `model-manager` + `settings` | UI | `run_asr(...)`, `run_translate(...)`, offline-gate decisions |
| `cloud-providers` | `model-manager`, `settings`, engine traits | none (leaf providers) | HTTP clients behind guarded handler |
| `local-providers` | `model-manager`, `settings` | network by default (loopback exempt) | local process/GGUF backends |
| `model-manager` | `settings` | UI | `ModelStore`, `ModelManifest`, install/verify/delete/disk-usage |
| `database` | `settings` | UI | rusqlite connection, schema migrations |
| `settings` | `database` | UI | typed settings, JSON load/save, `OfflineMode` |
| `plugin-system` | `settings` | UI | hardened zip extractor, plugin lifecycle |
| `ui-components` | `subtitle-core`, `subtitle-engine` | `desktop` | widgets only, no business logic |
| `desktop` | all UI-facing crates + `ai-orchestrator` | — | shell, view models, localisation |
| `cli` | `subtitle-formats`, `subtitle-engine`, `media-pipeline`, `ai-orchestrator`, `settings` | `desktop` | clap-based `seconv` equiv |

**Key boundary rule:** UI crates (`desktop`, `ui-components`) depend on logic crates, never the reverse. Engine crates never depend on `desktop` or `cli`. `cloud-providers` and `local-providers` are leaves that implement engine traits; `ai-orchestrator` orchestrates them. This mirrors and strictens the C# direction `UI → LibUiLogic → LibSE`, `SeConv → LibUiLogic → LibSE`.

---

## 3. Interface contracts (trait sketches)

```rust
// --- subtitle-core ---
pub struct TimeCode { /* ms internally */ }
pub struct Paragraph { pub start: TimeCode, pub end: TimeCode, pub text: String, ... }
pub struct Subtitle { pub paragraphs: Vec<Paragraph>, ... }
pub struct SubtitleFormatLimits { /* e.g. CEA-608 32 cols x 4 rows */ }

// --- subtitle-formats (the 429) ---
pub trait SubtitleFormat: Send + Sync {
    fn extension(&self) -> &str;
    fn name(&self) -> &str;
    fn detect(&self, lines: &[String], file_name: &str) -> bool;          // IsMine
    fn parse(&self, lines: &[String], file_name: &str) -> Result<Subtitle, FormatError>;   // LoadSubtitle
    fn emit(&self, subtitle: &Subtitle, title: &str) -> Result<String, FormatError>;       // ToText
    fn limits(&self) -> Option<SubtitleFormatLimits>;
    fn is_text_based(&self) -> bool { true }
    fn is_frame_based(&self) -> bool { false }
}
pub struct FormatRegistry;
impl FormatRegistry {
    pub fn all() -> Vec<Box<dyn SubtitleFormat>>;     // ~330 instances, built once
    pub fn detect_best(lines, file_name) -> Option<&dyn SubtitleFormat>;
    pub fn warm_up();                                  // off critical path
}

// --- engines (ASR / MT / TTS / OCR) ---
pub trait AsrEngine: Send + Sync {
    fn id(&self) -> &str;
    fn languages(&self) -> Vec<Language>;
    fn transcribe(&self, audio: &Samples, opts: &AsrOpts) -> Result<Transcript, AsrError>;
}
pub trait Translator: Send + Sync {
    fn id(&self) -> &str;
    fn translate(&self, text: &str, src: Option<Lang>, dst: Lang) -> Result<String, TranslateError>;
}
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> &str;
    fn synthesize(&self, text: &str, voice: &Voice) -> Result<Audio, TtsError>;
}
pub trait OcrEngine: Send + Sync {
    fn id(&self) -> &str;
    fn ocr_image(&self, image: &Image) -> Result<OcrResult, OcrError>;
}

// --- offline gate (single enforcement point) ---
pub trait HttpHandler: Send + Sync {
    fn send(&self, req: Request) -> Result<Response, OfflineModeError>;
}
pub struct OfflineModeHttpHandler { inner: ..., offline: bool }
impl OfflineModeHttpHandler {
    // rejects non-loopback destinations when offline_mode == true;
    // follows redirects itself so every hop is gated;
    // wildcard binds 0.0.0.0/[::] rejected; 127.0.0.0/8, ::1, localhost exempt.
}

// --- model manager ---
pub struct ModelManifestEntry { pub id: String, pub url: Url, pub sha256: [u8;32], pub size: u64, pub license: License, pub non_commercial: bool }
pub struct ModelStore;
impl ModelStore {
    pub fn install(&self, entry: &ModelManifestEntry) -> Result<ModelPath, InstallError>;   // .part resume, Range, atomic rename, hash+size verify
    pub fn verify_installed(&self, id: &str) -> Result<(), TamperError>;                   // installed-file revalidation incl. same-size tampering
    pub fn disk_usage(&self) -> Result<Usage, Error>;
    pub fn refuse_symlinks(&self, path: &Path) -> Result<(), Error>;
}
```

Error strategy: each crate defines its own error enum (`FormatError`, `AsrError`, `InstallError`, `OfflineModeError`, ...) derived from `thiserror`/`anyhow` at crate boundaries, with `#[return]`-style conversion into a top-level `subtitle_edit::Error`. No silent failures: offline violations raise `OfflineModeError` naming the host (not a silent timeout); hash mismatch fails before unpacking; missing model key fails closed (Google Lens pattern).

---

## 4. Data flow — main workflows

### 4.1 Open file → edit → export
```
User picks file
  → desktop::FileDialog
  → subtitle-formats::FormatRegistry::detect_best(lines, file_name)   // auto-detect (~60 claim ".xml")
  → format.parse(lines) → Subtitle            // per-instance declared frame rate kept local (concurrent safe)
  → subtitle-core::Subtitle in memory (Paragraph list)
  → user edits via desktop widgets (subtitle-engine operations)
  → format.emit(&subtitle, title) → String    // write, honoring FormatLimits / MaxTimeCode
  → desktop writes file (JSON settings remember last format)
```
Parsing is linear in cue count with no shared mutable state in the parse path (`subtitle-formats` is sync, no `tokio`), so batch convert parallelises by file (Rayon over files, not within a parse).

### 4.2 ASR → subtitles
```
media/audio file
  → audio-engine::decode_audio → Samples
  → ai-orchestrator selects AsrEngine (local default; cloud only if offline_mode off + user key)
  → asr-engine::transcribe → Transcript (raw + timings)
  → forced-alignment::ForcedAligner / timing-fixer → cues
  → desktop review (user correction authoritative; raw hypotheses preserved)
  → subtitle-formats::emit → subtitles
```
Clean-audio control + optional preprocessing (VAD/normalization/separation) are explicit flags; quality comparison only with an explicit rule; manual correction remains authoritative (from C# preprocessing/review boundaries diagram).

### 4.3 OCR → subtitles
```
image/video source (sup, idx, MKV PGS, MP4 VobSub, TS DVB-sub, avi XSub)
  → media-pipeline extracts subpictures/frames
  → ocr-engine::ocr_image per engine (tesseract/paddle/crispembed/llamacpp/ollama/applevision; cloud lens/vision gated)
  → OcrSubtitle* container readers → OcrResult
  → OCR line fixer + alignment tags ({\an8} from frame position)
  → subtitle-formats::emit (text or time-codes-only with --time-codes-only equivalent)
```

### 4.4 Batch convert (seconv equiv)
```
cli::convert(patterns, format, opts)
  → Rayon over files: detect + parse + optional transform (speed/adjust-duration/forced-only/OCR/translate/burn-in)
  → per-file Result; --json emits per-file results; final summary
  → --burn-in-video invokes video-engine burn-in (ffmpeg)
```
Measured C# baseline: 50,000-cue SRT → ASS 0.72 s / 162 MB; the Rust port must match within noise on the same hardware (regression gate, see MIGRATION_PLAN).

---

## 5. Async / threading model

- **Format parsing:** synchronous, CPU-bound, no shared mutable state. Parallelised across files with Rayon; within a file, no `tokio`.
- **AI/engine work:** async (`tokio`) behind engine traits; each engine runs its own process/thread; model loading is a background task with progress (`IProgress<_>` equivalent).
- **Downloads:** `ModelStore::install` is async with resumable `.part`, HTTP `Range`, cancellation-aware redirect buffering; disk-space precheck with safety margin; atomic rename publication.
- **UI:** desktop shell owns the event loop; view-model commands dispatch to async engine tasks; results marshalled back to UI thread. No blocking the UI thread on parse/download/inference.
- **Thread safety:** `Subtitle` edited under a single UI-thread ownership model with `Arc<Mutex<_>>` or `RwLock` only where multiple engine threads read; format instances are stateless (`Send + Sync`) so `FormatRegistry` can share them.

---

## 6. Storage

| Concern | Mechanism | Rationale |
|---|---|---|
| User settings | JSON file in settings directory (no relocation), typed via `settings` crate | Matches C#; backward-compatible |
| Subtitle documents | native format files (SRT/ASS/...); no database for subtitles themselves | C# keeps subtitles as files |
| OCR/nOCR training DB | SQLite via `rusqlite` (`database` crate) | C# BinaryOcr/NOcr use DB files |
| Model metadata/installed models | SQLite + `model.json` sidecar per model + `.installed.sha256` | C# ModelStore pattern (atomic publish + metadata) |
| Model weights | files under per-engine model roots (`~/.cache/whisper`, `~/.cache/huggingface/hub`), not in Git | not committed; downloaded at runtime |

Settings format: JSON (mirrors C# `Settings.cs`/`GeneralSettings` incl. `OfflineMode` default `true`). Schema drift guarded by a localisation-style parity test for settings keys (optional but recommended).

---

## 7. Error handling strategy

- Crate-local `thiserror` enums with rich context (host name for offline errors, path for tamper errors, cue index for format errors).
- `anyhow` only at application boundaries (`desktop`, `cli`).
- No `unwrap` on untrusted input in product code; `expect` only in tests/invariants.
- Fail-closed: offline gate rejects before socket opens; missing API key → error, no request; hash/size mismatch → delete partial, report integrity failure; symlink model folders refused; zip-slip containment for plugins.
- `Result` propagated with `?`; engine traits return `Result<T, EngineError>`.

---

## 8. Mapping: C# project → Rust crate

| C# project | Path | Role | Rust crate(s) |
|---|---|---|---|
| LibSE | `src/src/libse/LibSE.csproj` | formats, timing, object model | `subtitle-core`, `subtitle-timing`, `subtitle-formats`, `subtitle-engine` |
| LibUiLogic | `src/src/libuilogic/LibUiLogic.csproj` | UI-free logic, engines, HTTP, model store | `audio-engine`, `video-engine`, `media-pipeline`, `asr-engine`, `translation-engine`, `tts-engine`, `ocr-engine`, `forced-alignment`, `diarization`, `ai-orchestrator`, `cloud-providers`, `local-providers`, `model-manager`, `database`, `settings`, `plugin-system` |
| UI | `src/src/ui/UI.csproj` | Avalonia shell | `desktop`, `ui-components` |
| SeConv | `src/src/seconv/SeConv.csproj` | CLI converter | `cli` |
| Tests | `src/tests/*` | regression | unit tests co-located with each crate (`#[cfg(test)]` + integration tests) |

**Netstandard2.1 concern:** LibSE targets netstandard2.1 + net10.0 in C#. The Rust port targets a single MSRV (e.g. Rust 1.82+) for all crates; no split TFM needed.
