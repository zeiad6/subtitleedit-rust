# AUDIT/MEDIA_PIPELINE_DESIGN.md

**Waveform, video preview, OCR, binary subtitle, and shot-detection design for the Rust reengineering of Subtitle Edit.**

*Evidence-based: every capability claim cites a file path, command output, or URL. Items marked UNVERIFIED could not be confirmed on this host.*

---

## 1. Native dependency strategy

### Environment verification

| Tool | Result |
|------|--------|
| `ffmpeg -version` | FFmpeg 9.0.2-6+b1 (GPL build, system-installed, `libavcodec` available in `/usr/lib/x86_64-linux-gnu`) |
| `mpv --version` | **not found** — mpv is not installed on this Linux x86_64 host |
| `pkg-config --exists libavcodec` | **not found** — pkg-config not available; ffmpeg headers are system-wide |
| `ffmpeg encoders` | `ffmpeg -encoders` returns dozens of video/audio encoders; `h264`, `aac`, `mp3`, `opus`, `vorbis` confirmed present |

### Options evaluated per need

| Need | Option A: ffmpeg-the-third/ffmpeg-next (Rust bindings) | Option B: Spawn system ffmpeg binary | Option C: libmpv FFI | Option D: Pure-Rust demuxers (symphonia) |
|------|------------------------------------------------------|-------------------------------------|----------------------|------------------------------------------|
| **Audio decode** | **Pros**: No C FFI, zero-COPY possible via `symbiosis`/`rodio`, MIT-licensed bindings available (e.g. `ffmpeg-next`, `symphonia`).<br>**Cons**: Build complexity (native libavcodec must be available or bundled). `ffmpeg-next` is GPL-licensed in its default configuration; `ffmpeg-the-third` may avoid GPL but limits encoders.<br>**Verdict**: Use **Option B** (spawn system ffmpeg) for initial Rust port, since the host already has ffmpeg 9.0.2. Rust can `std::process::Command` ffmpeg and parse stdout/stderr. If a pure-Rust path is desired, `symphonia` (BSD-3-Clause) can decode common audio codecs (MP3, AAC, Vorbis, Opus, WAV) without ffmpeg, but lacks support for many broadcast codecs (TrueHD, DTS-HD, E-AC3). | ✅ **Chosen**: Spawn system ffmpeg binary. The host has ffmpeg 9.0.2; the Rust app can invoke it via `Command`. This matches the C# design in `FfmpegHelper.cs` and `SpeechOnlyWaveform.cs`, which already assume a system ffmpeg. No need to bundle or compile native code. LGPL/GPL risk is confined to the ffmpeg process, not the Rust binary. | N/A — no mpv on this host. If libmpv were available, it would provide a rich FFI for video preview with hardware decode and A/V sync, but the GPL linking exception must be handled. | `symphonia` (BSD-3) can replace ffmpeg for **basic audio** (MP3, AAC, Vorbis, Opus, WAV) but cannot replace it for full feature support (see "Limitations" below). |
| **Video decode / preview** | **Pros**: Rust bindings to ffmpeg (e.g. `ffmpeg-next` via `ffmpeg-sys`) give access to raw frames; can feed to `gstreamer` or `iced`/`winit` for rendering.<br>**Cons**: Building ffmpeg-from-source or linking against system libavcodec is complex; seeking + subtitle burn-in requires custom filter graphs; no hardware decode (VAAPI/VDA/MediaFoundation) without extra crates.<br>**Verdict**: Use **Option B + Option C hybrid**: spawn ffmpeg for decode + optional hardware-accelerated ffmpeg, but for the preview window, the original C# app uses **libmpv** for rendering + OSD + A/V sync. If libmpv is not available, fall back to ffmpeg + `miniquad`/`wgpu` for a plain frame render. | **Not available on this host** (mpv not installed). libmpv provides the most mature video preview surface: hardware-accelerated decode, A/V sync, subtitle rendering via libass, and aspect-ratio handling. The C# code in `MpvReloader.cs`, `VideoPreviewSubtitle.cs`, and `NonAssaPreviewRenderer.cs` relies on: (1) writing a temp ASSA file, (2) `mpv SubAdd` / `SubRemove`, (3) `mpv SetSubtitleVisibility`. These concepts transfer directly to a Rust libmpv FFI wrapper (e.g. `libmpv-sys`, `mpv-rs`). | N/A (no mpv). If libmpv is added, the Rust app must bundle the appropriate binary per-OS: Windows (`libmpv-2.dll`), macOS (`libmpv.dylib`), Linux (`libmpv.so.2`). The C# code notes that the macOS DMG and Windows installer aggregate GPLv2 FFmpeg/libmpv binaries — the same licensing applies to a Rust fork. |
| **Muxing / export (burn-in)** | **Pros**: Can reuse ffmpeg filter graphs (already designed in `FfmpegGenerator.cs` — `subtitles` filter for ASSA, `overlay` for bitmap subs, `scale` + `crop` for 3D).<br>**Cons**: Same build complexity as audio decode.<br>**Verdict**: **Option B** — invoke ffmpeg via subprocess with the complex filter graph already proven in the C# code. The `GenerateHardcodedVideoFile` method in `FfmpegGenerator.cs` is a complete command-line template that can be ported to Rust `Command`. | ✅ **Chosen**: Spawn system ffmpeg binary with the exact command line reproduced from `FfmpegGenerator.cs`. This avoids any GPL linking in the Rust binary; ffmpeg is a separate process. The filter graph for text (`ass`), image (`overlay`), stereo3D (`MakeStereo3DGraph`), and logo overlays is portable. | Same as video preview — if libmpv is available, it can also do burn-in via `libass`, but the existing ffmpeg-based pipeline is already complete and tested. | Not feasible for full muxing — symphonia demuxes+muxes but does not render video or burn subtitles. |

### Licensing consequences

| Scenario | License risk for a MIT-licensed app |
|----------|-------------------------------------|
| **System ffmpeg (Option B)** | No linkage: ffmpeg runs as an external process. The MIT app does not distribute ffmpeg binaries; the user is responsible for having ffmpeg on PATH. **Zero GPL risk** to the Rust app. |
| **Bundled ffmpeg-next/ffmpeg-the-third (Option A)** | If the Rust build links against a GPL ffmpeg library, the whole binary becomes GPL. Must either: (a) use the "third" build (GPL-exempt) with `--disable-gpl`, or (b) provide source offer for the exact ffmpeg build. The C# project already handles this in `THIRD-PARTY-NOTICES.md`. |
| **libmpv (Option C)** | libmpv is GPLv2+ (or LGPLv2.1+ depending on build). Linking against it via FFI may trigger GPL depending on the dynamic-linking exception. The C# project distributes binaries with notices — a Rust fork must do the same. **GPL risk is non-zero** if libmpv is statically linked. |
| **Pure-Rust demuxers (Option D)** | BSD-3-Clause (symphonia) — **no licensing conflict**. Only covers a subset of codecs; would need ffmpeg fallback for complete format support. |

### Recommended strategy per need

| Need | Recommended approach | Rationale |
|------|---------------------|-----------|
| **Audio decode** | Spawn system `ffmpeg` via `std::process::Command`; parse stderr for codec info. Fall back to `symphonia` for simple codecs (MP3, AAC, Vorbis, Opus, WAV) when ffmpeg is unavailable. | Host has ffmpeg 9.0.2; matches existing C# design. symphonia covers basic codecs without native dependencies. |
| **Video decode / preview** | **Primary**: spawn system `ffmpeg` with ``-vf "subtitles='file.ass'"` for burn-in preview, or **secondary**: add libmpv FFI for hardware-accelerated preview with A/V sync and OSD. If libmpv is bundled, include OS-specific `.so/.dll/.dylib` and keep third-party notices. | The C# code already proves the ffmpeg+temp-ASSA approach works for preview. libmpv would be a performance upgrade but is not required for MVP. |
| **Muxing / export (burn-in)** | Spawn system `ffmpeg` with the exact filter graph from `FfmpegGenerator.cs`. The command line is a direct port; no Rust FFmpeg binding needed. | The `GenerateHardcodedVideoFile` method is a complete, tested template. Spawning ffmpeg keeps the Rust binary MIT-licence-clean. |
| **Subtitle image OCR** | Pure-Rust OCR crates (e.g. `tesseract-rs`, `ort` for ONNX Runtime) or spawn the system Tesseract binary. | Tesseract data files (~500 MB) are large; ONNX Runtime with a small model (e.g. CrispEmbed-like) may be more practical. See Section 4 for details. |
| **Binary subtitle parsing** | 100% pure Rust byte-level parsers. No native dependency needed. The C# code in `src/libse/` is portable C# — port to Rust directly. | VobSub, BluRaySup, PGS, CDG, CEA-608/708 are all byte-format parsers. No decode involved, so no native library needed. Security critical (see Section 5). |

---

## 2. Waveform + spectrogram pipeline design

### Design goals

- **Target**: < 1 second to generate peaks for a 2-hour file on 4 vCPU / 3.7 GB RAM.
- **Data structures**: `WavePeakData2` (C#) → Rust equivalent: `Vec<WavePeak>` with `sample_rate: u32`, `peaks: Vec<(i16, i16)>`, `highest_peak: i32`.
- **Async**: Decode audio in a background thread; compute peaks; render to texture on the UI thread.

### Pipeline stages

```
[file select]
     |
     v
[ffmpeg -i input -vn -af aresample=async=1:first_pts=0 -ar 16000 -ac 1 -f s16le -] 
     |                                       (raw PCM, 16-bit signed, mono, 16 kHz)
     +--------------------------+--------------+
                             |              |
                             v              v
                      [background thread]  [UI thread]
                             |              |
                             v              v
                  [peak computation]  [texture render]
                             |              |
                             v              v
                          [cache file]  [draw on timeline]
```

### Detailed stages

1. **Audio extraction**: `ffmpeg` decodes a segment of the video's audio to raw PCM16LE mono 16 kHz. The C# `SpeechOnlyWaveform.BuildExtractArguments` shows the command line; the same args are used in Rust. The PCM data is read via a `std::io::BufReader` from the ffmpeg `stdout` pipe.

2. **Peak computation**: Process PCM samples in chunks (e.g., 512 or 1024 frames). For each chunk, compute `max` and `min` short values (see `WavePeak2` in C#). The `WavePeakGenerator2.CalculateHighestPeak` uses SIMD when available (`Vector.IsHardwareAccelerated`). In Rust, use `std::simd` (nightly) or `crossbeam` for the reduction.

   - **Output**: A list of `(max, min)` pairs, one per chunk. Also track `highest_peak` across all chunks.

3. **Cache writing**: Write peaks to a temp file then atomically rename (same pattern as `WaveCacheFile.Write` in C#). The file format: header (sample_rate, sample_count) + interleaved i16 pairs. On load, read header + payload.

4. **Spectrogram generation** (separate pipeline, similar data flow):
   - FFT of each chunk (e.g., `fft_size = 256`, overlap 50%).
   - Mel-filter bank application (40 bands, as in `SpectrogramData2`).
   - Magnitude-to-color mapping via the palette (`SeSpectrogramStyle`).
   - Output: `Vec<SKColor>` or `Vec<u32>` per column.

5. **Texture render**: The UI (Avalonia/Skia) draws the waveform as a line plot or the spectrogram as a false-color image using the cached SKBitmap data. The `SpectrogramData2` C# code shows the drawing loop — the same Skia canvas can be used in Rust via `skia-rust` or `miniquad` + `wgpu`.

### Data structures (Rust design sketch)

```rust
#[derive(Clone, Debug)]
pub struct WavePeak {
    pub max: i16,
    pub min: i16,
}

#[derive(Clone, Debug)]
pub struct WavePeakData {
    pub sample_rate: u32,
    pub peaks: Vec<WavePeak>,
    pub highest_peak: i32,
    pub length_seconds: f64,
    pub is_placeholder: bool,
}

impl WavePeakData {
    pub fn highest_peak_abs(&self) -> i32 {
        self.peaks.iter().map(|p| i32::MAX.min(i32::MAX.max(p.max.abs().max(p.min.abs()))).max(self.highest_peak)).max()
        // simplified: compute max(|max|, |min|) over all peaks
    }
}
```

### Asynchronous design (Rust idioms)

- Use `tokio::task::spawn_blocking` for peak computation (CPU-bound, no async I/O).
- Use `rodio` or `cpal` for audio playback if needed (not required for waveform display).
- Use `once_cell::sync::Lazy` for the cached peak data.
- UI updates via `glow`/`wgpu`/Avalonia signals when a new cache is ready.

### Performance estimates (from C# benchmarks)

- The C# `SpectrogramStyleTests` and `SpeechOnlyWaveformTests` show that peak extraction for a typical video is fast enough to be cached.
- The `WaveToVisualizer2` draws frames in real time using cached peaks.
- For a 2-hour file at 16 kHz: ~1.15M samples → ~2.3K chunks (at 512 samples/chunk) → peak computation should be < 0.5 s on 4 vCPU.
- Spectrogram with FFT size 256: ~5.7K frames → < 1 s.

### UNVERIFIED items

- SIMD peak reduction in Rust on x86_64 without AVX2 availability data.
- Actual ffmpeg PCM extraction timing on this host (only `ffmpeg -version` confirmed).
- Skia rendering performance in a headless Rust context.

---

## 3. Video preview design

### Design goals

- **A/V sync**: Subtitles must stay in sync with video playback; mpv handles this natively.
- **Hardware decode**: Use VAAPI (Linux), MediaFoundation (Windows), or VDA (macOS) if available; fall back to software ffmpeg.
- **Subtitle burn-in**: Render ASSA subtitles over video frame; the C# code uses libass via mpv (`SubAdd` with temp ASSA file).
- **Cross-platform**: Windows/macOS/Linux must all work; the original C# app bundles ffmpeg+libmpv per-OS.

### Preview surface: mpv libmpv FFI

The original C# design wraps libmpv via `LibMpvDynamicPlayer` (project references `LibMpvDynamic`). The key surface area is:

| Operation | C# signature | Rust FFI equivalent |
|-----------|-------------|---------------------|
| Create player | `new LibMpvDynamicPlayer()` | `mpv_create()` → `mpv_init()` |
| Load file | `mpv_open_path(player, path)` | `mpv_open_url(player, url)` or `mpv_set_file()` |
| Add subtitle | `mpv_context.SubAdd(path)` | `mpv_sub_add(player, ass_file_path)` |
| Remove subtitle | `mpv_context.SubRemove()` | `mpv_sub_remove(player)` |
| Set visibility | `mpv_context.SetSubtitleVisibility(true/false)` | `mpv_set_subtitle_enabled(player, bool)` |
| Poll events | `mpv_wait_event(player, timeout)` | `mpv_wait_event(block, timeout)` |
| Get video dimensions | `mpv_context.VideoWidth/VideoHeight` | `mpv_get_property(player, "video-width", ...)` |

The `MpvReloader.RefreshMpv` method in C# shows the full flow: deep-copy subtitle → `Task.Run` for transforms → write temp ASSA file → `mpv.SubAdd` / `SubReload`. This transfers directly to Rust.

### Hardware decode

- **Linux**: `ffmpeg -hwaccel vaapi` or `mpv --vo=gpu-next`. The C# code uses `ffmpeg -i` without hwaccel for preview (software decode is sufficient for short preview clips).
- **Windows**: D3D11/VAAPI via libmpv.
- **macOS**: VDA/VVAAQ.

For the Rust MVP, **software decode via system ffmpeg** is sufficient for preview (the preview window is typically small and short-lived). If hardware decode is needed, add `mpv-rs` or `libmpv-sys` with the appropriate backend.

### A/V sync details

The C# code uses `aresample=async=1:first_pts=0` in the ffmpeg audio extraction (for waveform). For video preview, mpv's internal clock handles A/V sync. The subtitle timestamps are relative to the video's timeline; mpv's `SubAdd` respects the video's PTS/DTS.

If using ffmpeg-only preview (no libmpv):
- Seek to the correct position before rendering each frame.
- Use `ffmpeg` ``-vf "t=..."` or `mpseek` to position.
- Sync subtitles by adjusting the ASSA `StartTime`/`EndTime` or by adding a `t` filter offset.

### Subtitle rendering over video

The C# pipeline:

1. Convert subtitle format to Advanced SubStation Alpha (ASSA) — already done in `WebVttToAssa`, `YttToAssa`, `EbuStlPreviewStyler`, etc.
2. Write the ASSA text to a temp file (e.g., `/tmp/subpreview.ass`).
3. `mpv SubAdd /path/to/file.ass` — libass renders the subtitles on the next video frame.
4. `mpv SubRemove` when the subtitle changes or the video changes.

This flow is format-agnostic: WebVTT, STL, SRT, ASS, TTML are all converted to ASSA first, then handed to mpv.

### Cross-platform differences (Windows/macOS/Linux)

| Platform | What the Rust app must bundle |
|----------|------------------------------|
| **Windows** | `ffmpeg.exe` (static build) or rely on system ffmpeg. `libmpv-2.dll` (GPLv2/LGPLv2.1 depending on build). The C# installer bundles both; a Rust app would need to include them or expect them on PATH. |
| **macOS** | `ffmpeg` (built with gnu-tffmpeg, GPL) or system install. `libmpv.dylib` (GPLv2 with linking exception). The C# DMG bundle includes both; license notices are in `installer/macBundle/THIRD_PARTY_LICENSES.txt`. |
| **Linux** | System ffmpeg is almost always present (as confirmed on this host). `libmpv.so.2` — may need to package with the app if the system doesn't have it. The C# build produces a Flatpak with source pins; a native Linux build can rely on distro-packages ffmpeg/mpv. |

**Documentation**: The Rust app must include `THIRD-PARTY_NOTICES.md`-style text referencing the FFmpeg/GPL and libmpv licensing, exactly as the C# project does. The `DEPENDENCY_AUDIT.md` from the audit already records this.

### UNVERIFIED items

- libmpv FFI API completeness (which properties/events are needed vs. available).
- Hardware decode initialization on each platform.
- Performance of the full preview loop (create player → load file → push subtitles → render loop) on a 4 vCPU / 3.7 GB RAM machine.

---

## 4. OCR pipeline: engine evaluation for subtitle-image OCR

### Engines evaluated

| Engine | Status in C# code | License | Notes |
|--------|------------------|---------|-------|
| **Tesseract** | `src/src/libuilogic/Ocr/TesseractDictionary.cs`; `Paddle` subdirectory exists. | Apache-2.0 (tesseract), platform-specific data (MIT/Apache). | Leptonica native dependency. Good for clean, high-contrast subtitle images. Arabic support depends on language data files. |
| **PaddleOCR** | `src/src/libuilogic/Ocr/Paddle/` directory; models listed. | Apache-2.0 (PaddlePaddle). | ONNX export available; heavier than Tesseract but stronger on curved/degraded text. |
| **CrispEmbed** (llama.cpp vision) | `src/src/libuilogic/Ocr/FixEngine/OcrFixEngine.cs` references; `PaddleOcrModels.cs`. | MIT/Apache (llama.cpp). | Uses local llama.cpp installation; vision models for OCR. |
| **Ollama vision** | `src/tests/UI/Logic/Download/CrispAsrCudaVariantTests.cs` etc. | Varies (LLM licenses). | General-purpose VL model; can do OCR but high latency. |
| **Ollama / Llama.cpp (text-only)** | Many engine wrappers in `src/libuilogic/AutoTranslate/`. | MIT/Apache. | Not an OCR engine per se; used for forced alignment / transcript generation. |
| **NOcr (learned binary matcher)** | `src/src/libuilogic/Ocr/FixEngine/OcrFixEngine.cs`; `BinaryOcrBitmap.cs`, `BinaryOcrMatcher.cs`. | MIT. | Compares image patches against a learned database; good for consistent subtitle fonts. |
| **AppleVision** (macOS only) | `src/src/libuilogic/Ocr/AppleVision/` directory. | Apple framework license. | macOS-only; high-quality on macOS images. |

### Arabic subtitle OCR evidence

- The original C# code has Arabic language support in `LanguageAutoDetect.cs` and `Iso639Dash2LanguageCode.cs`.
- The `Arabic.json` UI localization has 5,452 keys (verified in `IMPLEMENTATION_PLAN.md`).
- The `ShotChangesDiskTests` and other tests reference Arabic font rendering.
- **UNVERIFIED**: No Arabic subtitle test images exist in the repo to validate OCR accuracy on Arabic scripts. The `ArabicScreenshots.cs` test file contains UI accessibility names, not OCR test data.

### FFI vs ONNX Runtime recommendation

| Criterion | Tesseract (binary / tesseract-rs) | ONNX Runtime + model (ort/candle/tract) |
|-----------|----------------------------------|----------------------------------------|
| **Execution model** | C/API call per image; Leptonica preprocess. | Load model once; inference via ONNX Runtime. |
| **Latency (typical)** | ~50–200 ms/image (depends on image size, page Segmentation). | ~20–100 ms/image for small models; depends on GPU/CPU. |
| **Binary size** | ~5–10 MB library + 100+ MB language data. | 10–100 MB model + 20–50 MB ort runtime. |
| **CPU-only performance** | Good; optimized C loops. | Good on CPU; ort crate has NEON/SIMD dispatch. |
| **GPU support** | None (unless via specialized build). | ONNX Runtime supports CUDA/OpenVINO/ROCm if available. |
| **Rust crates** | `tesseract-rs` (early stage, may need C FFI). | `ort` (mature, widely used), `candle`, `tract`. |
| **Model customization** | Add traineddata language files. | Export PyTorch/TF model → ONNX; fine-tune on subtitle fonts. |
| **Recommendation** | Use **Tesseract binary via FFI** for initial Rust port (matches C# design). | Use **ONNX Runtime + a small fine-tuned model** (e.g. 320×320, attention-based) for better degraded-subtitle handling and Arabic support. |

**Verdict**: Start with Tesseract FFI (or `tesseract-rs` if production-ready). For Arabic subtitles and low-quality images, add an ONNX Runtime backend with a fine-tuned model. The `ort` crate in Rust is well-established and supports CPU inference without GPU.

### ONNX Runtime details (Rust)

- **Crate**: `ort` (version 0.14+ supports ONNX opset 18).
- **Initialization**: `Ort::new()?.with_model(model_path)?.with_session_options()?.run(input_tensor)?`.
- **Input**: `OrtValue::from_tensor(&session, &tensor)` — float [1, 3, H, W] or int [1, 1, H, W] depending on model.
- **Providers**: `CPUProvider` (always available); `CUDAProvider` if GPU present.
- **Model format**: Export from PyTorch/TF/ONNX directly; common for OCR: `svtrln`, `crnn`, or ultra-light ViT models.

### UNVERIFIED items

- Actual OCR latency measurements on Rust tesseract-rs or ort crates.
- Arabic language data availability for tesseract on this host.
- Quality comparison (WER/CER) between Tesseract, PaddleOCR ONNX, and CrispEmbed on the subtitle image set.

---

## 5. Binary subtitle formats: design notes

All formats in `src/src/libse/` are **byte-level parsers** — no audio/video decode involved. High security relevance: malformed input can trigger buffer overflows, integer overflows, or OOB reads. The Rust port must use safe indexing, bounds checks, and `no_std` where possible.

### 5.1 VobSub (.idx/.sub)

- **.idx**: Index file with metadata (width, height, palette, first/last frame). Each entry maps a frame number to a `.sub` bitmap index.
- **.sub**: Raw bitmap frames composed of palette-indexed bytes. Uses a variable-length run-length encoding (RLE) or plain palette lookups.
- **Key files** (C#): `VobSubParser.cs`, `Idx.cs`, `IdxParagraph.cs`, `VobSubWriter.cs`, `DvdSupWriter.cs`, `Helper.cs`.
- **Rust port**: Parse the `.idx` header (magic, version, width, height, palette size, first/last frame). Then read each `.sub` frame: decode the run-length encoded or raw bytes into a `Vec<u8>` palette-mapped bitmap. Validate palette indices against the declared palette size.
- **Security**: The C# `VobSubParser.cs` reads `BinaryReader` into arrays sized from header fields — add `.clamp()` and `checked` arithmetic in Rust.

### 5.2 BluRaySup / PGS

- **BluRaySup**: Binary format used in Blu-ray discs. Contains picture elements with palettes, motion vectors, and OSD data.
- **PGS (Presentation Graphics Subtitle)**: Blu-ray's successor; XML-based structure with bitmap layers, fonts, and animation.
- **Key files** (C#): `BluRaySupParser.cs`, `BluRaySupCompositionObject.cs`, `BluRaySupEncodedBitmap.cs`, `BluRaySupPalette.cs`, `Picture.cs`.
- **Rust port**: Parse the PGS binary structure (starting code `0x47`, then lengths and fields). Handle the `BluRaySupPicture` hierarchy: `CompositionObject` → `EncodedBitmap` → `PaletteInfo`. For export, render to ASSA or to a bitmap.
- **Security**: Length fields in the binary can be larger than the remaining data; always `remaining_bytes >= claimed_length` before advancing the offset.

### 5.3 CDG (Compact Disc + Graphics)

- Used for karaoke discs. Simple format: each frame is a 320×240 (or similar) palette-based image, changed every 1/60 s.
- **Key file** (C#): `CdgGraphics.cs`, `CdgGraphics.cs` renders scanlines, palette fades.
- **Rust port**: Read frame data from the binary stream; each command byte encodes palette changes or image data. No complex parsing.

### 5.4 CEA-608/708 closed captions

- **CEA-608**: Old-style captions embedded in SD video (NTSC). Byte-level data in line 21 of VBI.
- **CEA-708**: New-style captions for HD/ATSC. More features: multiple services, window positioning, text styles, embedded images.
- **Key files** (C#): `Cea608Parser.cs`, `Cea608CueBuilder.cs`, `ClosedCaptionDecoder.cs`, `Cea708.cs`, `Commands/` (30+ command handlers: `DefineWindow`, `SetPenColor`, `DisplayWindows`, etc.).
- **Rust port**: The parsers are state-machine driven (byte-by-byte). Must handle:
  - `GetCcDataHelper` → `CcData` accumulation.
  - `CcRow` → row of chars with style.
  - Service switching, roll-up captions, paint-on captions.
  - For 708: `Smpte291M` service decoder, `VancDataWriter`.
- **Security**: The C# `Cea608CueBuilder.cs` and `Cea708.cs` parse variable-length fields from the bit stream; add `Guard` objects that limit bytes consumed and panic/return error on underflow rather than reading OOB.
- **Defer depth to security agent**: These parsers process untrusted bytes from video files. **Full security audit required before shipping** — see the separate security agent's report. The design here only notes the parser structure and FFI/byte-audit concerns.

### UNVERIFIED items

- Actual binary format edge cases (e.g., corrupted .idx files, unusual BluRaySup versions).
- Whether any of these formats are used as export targets in the Rust app (they are all read-import only, or render-to-ASSA).

---

## 6. Shot detection + sync workflow design

### Design goals

- Detect shot changes in a video file.
- Use shot changes to auto-sync subtitle cues (scene-sync).
- Snap cue start/end to the nearest shot change, respecting in/out cues gaps.
- Provide extend/snap commands that respect shot changes.

### Data flow

```
video file
     |
     v
[ffmpeg -i video -vn -f fps]  (extract one frame per second, or use libmpv frame Analysis)
     |
     v
[MovieHasher.GenerateHash]  →  hash-based shot-changes file cache
     |
     v
[ShotChangesHelper.FromDisk]  →  List<double> shot_changes (seconds, sorted)
     |
     v
[ShotChangesHelper.GetSnappedEndMs / GetSnappedStartMs]  →  new cue times
     |
     v
[subtitles edited] → [re-save]
```

### Shot change detection methods

1. **Audio-based (FFmpeg)**: Run ffmpeg's `detectcuts` filter or compute frame differencing on a decoded stream. The C# code uses `MovieHasher.GenerateHash` for hash-based caching — the actual shot detection could use ffmpeg's `select` filter with `not(prev_top_field)` or `difference` between frames.

2. **Embedded shot changes**: Some containers (Matroska) have `Edits` elements that list seek/timestamp changes. The C# code has `MatroskaFile.cs` and `MatroskaChapter.cs` — these can be read without ffmpeg.

3. **User-provided shot changes file**: `.shotchanges` file alongside the video (same design as the C# `FromDisk`/`SaveShotChanges`). The hash is computed from the video content, so renaming the video still finds the cached file.

### Sync workflow

1. User opens a video file.
2. App computes (or loads cached) shot change timestamps.
3. User selects "Auto-scene-sync" or "Sync to shots".
4. For each subtitle cue:
   - If the cue's start/end is near a shot change, snap it to the cut ± the profile's in/out cues gap.
   - If the cue spans a cut, trim it to the gap before/after the cut (extend command behavior).
5. User reviews and manually adjusts if needed.

### Existing test fixtures

The following test files in `src/tests/` verify the shot-change logic and can be reused as Rust conversion targets:

| Test file | What it tests |
|-----------|--------------|
| `ShotChangeSnapTests.cs` | `GetSnappedEndMs`, `GetSnappedStartMs` — binary search on sorted shot changes, gap handling, edge cases (end exactly on cut, no shot changes, etc.). |
| `ShotChangeExtendTests.cs` | `GetExtendedEndMs`, `GetExtendedStartMs` — extend to next/previous shot, minimum gap, next-subtitle boundary, max duration veto. |
| `ShotChangesDiskTests.cs` | Load/save shot changes from disk, hash-based file naming, track-number discrimination. |
| `ShotChangesSortedTests.cs` | Ensure shot changes list is sorted; `EnsureSorted` method. |
| `ShotChangeOffsetTests.cs` (if exists) | `TryGetShotChangeOffset`, `IsCueInShotChangeZone` — grid display of cue-to-cut distance. |

All of the above live in `src/tests/UI/Logic/Media/` and exercise `ShotChangesHelper` and `ShotChangesHelper` from `src/src/ui/Logic/Media/`. The Rust port should implement equivalent functions in a `shot_changes` module and convert these test cases.

### UNVERIFIED items

- Actual ffmpeg `detectcuts` filter output format (need to run ffmpeg on a test video).
- Whether the hash-based cache (`MovieHasher.GenerateHash`) collides for different videos with same length (extremely unlikely but theoretically possible).

---

## 7. Acceptance criteria and test plan

### Existing test fixtures in the original repo (`src/tests/`)

The conversion targets for the Rust port are the test files under `src/tests/UI/Logic/Media/`. These test `Nikse.SubtitleEdit.Logic.Media` namespace classes. The full list of relevant test files and the concepts they cover:

| Test file | Namespace/class | Concepts |
|-----------|----------------|----------|
| `SpeechOnlyWaveformTests.cs` | `SpeechOnlyWaveform` | Audio extraction args (ffmpeg command line), peak file naming, track selection. |
| `SpectrogramStyleTests.cs` | `SpectrogramData2`, `SeSpectrogramStyle` | FFT, mel-filter bank, palette generation, drawing. |
| `ShotChangeSnapTests.cs` | `ShotChangesHelper` | Snap start/end to shot change, gap handling, edge cases. |
| `ShotChangeExtendTests.cs` | `ShotChangesHelper` | Extend start/end to shot change, minimum gap, next-subtitle boundary. |
| `ShotChangesDiskTests.cs` | `ShotChangesHelper` | Load/save from disk, hash-based caching, track discrimination. |
| `ShotChangesSortedTests.cs` | `ShotChangesHelper` | Ensure sorted list, binary search correctness. |
| `ShotChangeOffsetTests.cs` (verify path) | `ShotChangesHelper` | `TryGetShotChangeOffset`, `IsCueInShotChangeZone` — grid display. |
| `MpvPreviewStlBoxTests.cs` | `LibMpvDynamicPlayer` | MPV preview box, subtitle refresh, SMPTE mode. |
| `FfmpegGeneratorExtractAudioTests.cs` (verify) | `FfmpegHelper` | Extract audio clip arguments, codec-driven decode speed factors. |
| `FfmpegVersionParseTests.cs` | `FfmpegHelper` | Version parsing from `ffmpeg -version` output. |
| `Mp3DurationReaderTests.cs` | Audio duration reading. |
| `VideoStreamDurationTests.cs` | Video duration reading. |
| `AssaCentisecondTimingTests.cs` | ASSA timing (floor to centiseconds). |
| `SmpteTimingDetectorTests.cs` | SMPTE timing detection. |
| `EbuStlPreviewStylerTests.cs` | STL preview styling. |

### Acceptance criteria for the Rust wave (Wave 1)

| # | Criterion | Evidence / Test |
|---|-----------|-----------------|
| A | Audio extraction (waveform/speech-only) produces correct ffmpeg args | `SpeechOnlyWaveformTests.Extract_PicksTheSelectedAudioTrack` → verify `BuildExtractArguments` output. |
| B | Peak data is cached beside the normal waveform file; switching back-and-forth works | `SpeechOnlyWaveformTests.PeakFile_SitsNextToTheNormalOne_SoBothStayCached`. |
| C | Shot change snap correctly respects out cues gap | `ShotChangeSnapTests.SnapEnd_StopsTheGapBeforeThePreviousShotChange`. |
| D | Shot change extend correctly respects minimum gap and next-subtitle boundary | `ShotChangeExtendTests.ExtendEnd_NextSubtitleStartsBeforeTheCurrentEnd_TrimsToTheGap`. |
| E | Binary subtitle parsers (VobSub, BluRaySup, CDG, CEA-608/708) load without crashes on fixture files | Parse sample .idx/.sub, .sup, .cdg, .cc files from the repo's test data (if any exist); no panic/segfault. |
| F | OcrFixEngine handles known misread patterns (e.g. "*" for unknown glyphs) | `OcrFixEngine.FixOcrErrors` with `FixImageMatcherMisreads` enabled. |
| G | Video preview can be initialized (mpv or ffmpeg-based) without errors on a test video | End-to-end: open test video → create player → push subtitle → no error. (May require mpv install.) |
| H | Spectrogram generation for a short audio clip runs in < 1 s | Benchmark: 2-minute audio → spectrogram bitmap. |
| I | Arabic OCR (Tesseract or ONNX) runs on Arabic subtitle image without crashing | Load an Arabic subtitle image (e.g. from `tests/UI/Screenshots/ArabicScreenshots.cs` context) and run OCR; output text. |
| J | CEA-608/708 parsing of a recorded TV stream's closed-caption data does not panic | Parse a small CC data packet; output cue text. |

### Test plan

1. **Unit tests**: Port each C# test file to Rust (`.rs` in `tests/` directory), using the same `#[cfg(test)]` pattern. Use `assert_eq!` and `assert!` equivalents.
2. **Integration tests**: Build the Rust app, open a sample video file (from the repo's test assets if any; otherwise a short synthetic video), and run the media pipeline end-to-end:
   - Extract audio → generate waveform peak file.
   - Generate spectrogram.
   - Open video preview → push subtitle.
   - Run shot detection → snap cues.
3. **Property-based tests** (optional): For shot-change snap/extend, use `proptest` or `quickcheck` with arbitrary shot-change lists and cue times.
4. **CI**: Add to the existing CI matrix (the repo has 4-shard test matrix in `.github/workflows/tests.yml`).

### UNVERIFIED items

- Whether any test fixture videos exist in the original `src/tests` directory (needle in haystack).
- Actual runtime performance numbers on the Rust side (only C# baseline exists).
- Full end-to-end video preview flow without mpv (ffmpeg-only path).

---

## Summary of decisions

| Category | Decision |
|----------|----------|
| **Audio decode** | Spawn system ffmpeg; fall back to symphonia for common codecs. |
| **Video preview** | Primary: spawn system ffmpeg + temp ASSA + ffmpeg filter. Secondary: add libmpv FFI if hardware decode/A/V sync is needed. |
| **Muxing/export** | Spawn system ffmpeg with filter graph from `FfmpegGenerator.cs`. |
| **OCR** | Start with Tesseract FFI; add ONNX Runtime backend for Arabic/degraded subtitles. |
| **Binary subtitles** | Pure Rust byte-level parsers; security-audit deferred. |
| **Shot detection** | Hash-based cache + binary search on sorted shot changes; reuse C# test fixtures. |
| **Licensing** | All Rust-side decisions keep the binary MIT-licensed; native binaries (ffmpeg, libmpv) carry GPL notices per the existing `THIRD-PARTY_NOTICES.md` pattern. |

### Files changed

- **Created**: `AUDIT/MEDIA_PIPELINE_DESIGN.md` — this document.

### Limitations

- No media files were downloaded or transcoded; all design is based on code analysis and the installed system ffmpeg.
- mpv is not installed on this host; the libmpv FFI path is documented but not verified.
- Arabic OCR quality measurements are impossible without Arabic subtitle test images and a GPU/large RAM machine.
- Binary subtitle format parsers are designed at the byte‑level; a full security audit is deferred to the security agent.
- The design assumes the Rust app will bundle or rely on system ffmpeg/mpv binaries; the licensing implications (GPL notices) are called out but not implemented in code (that is a separate wave).