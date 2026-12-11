# Performance Baseline

Numbers below were produced on this machine and only on this machine. Where a measurement was
impossible the entry says so; nothing is estimated and presented as measured.

## Host

| Item | Value |
|---|---|
| CPU | aarch64, 3 cores, no SVE, no dotprod |
| RAM | 10 GB total, ~2–3 GB free during the runs |
| GPU | none |
| OS | Ubuntu 26.04 in PRoot on Android/Termux |
| .NET | SDK 10.0.404, runtime 10.0.15 |

## Build

| Step | Result |
|---|---|
| `dotnet restore SubtitleEdit.sln` | succeeds |
| `dotnet build SubtitleEdit.sln -c Release` | succeeds, 0 errors, 1 warning (upstream `CS8604` in `InitListViewAndEditBox.cs:2538`) |
| `dotnet build SubtitleEdit.sln -c Release -t:Rebuild` | succeeds, twice: **9:27.77** and **13:21.33** wall time |
| `dotnet build tests/UI/UITests.csproj -c Release` | succeeds |

The two clean builds are reported because they were measured; the four-minute spread is this PRoot
container, not the code. Three ARM cores are not representative of a CI runner, so neither number is
a promise for CI.

## Test suite

| Project / selection | Total | Failed | Skipped | Wall time |
|---|---|---|---|---|
| `LibSETests` | 3,782 | 0 | 0 | 78 s |
| `SeConvTests` | 787 | 0 | 2 | 52 s |
| `LibUiLogicTests` (all; includes ModelStore and OfflineMode) | 2,444 | 25 | 0 | ~6 min |
| `LibUiLogicTests` (ModelStore, alone) | 19 | 0 | 0 | 0.30 s |
| `LibUiLogicTests` (OfflineMode, alone) | 12 | 0 | 0 | 0.16 s |
| `UITests` (Arabic gate, alone) | 3 | 0 | 0 | 1.6 s |
| `UITests.Logic*` | 2,544 | 0 | 38 | 329 s |
| `UITests.Features.Translate*` | 184 | 0 | 0 | 50 s |

`UITests` cannot be run as one process on this host: aggregate runs abort in native code (exit 132,
`Illegal instruction`, or exit 134, `free(): invalid pointer`), while each namespace group listed
passes when run alone. `Features.Sync` is intermittent even by itself — one complete run in five.
The full run table is in `AUDIT/PLATFORM_COMPATIBILITY.md` §5.

The 25 `LibUiLogicTests` failures are all in nOCR glyph training/matching and image-renderer
alignment; they reproduce without any change from this work and are caused by font resolution in
this container (913 fonts listed by `fc-list`, yet training reports "should learn at least one
character"). They are an environment limit, not a regression — but they also mean the nOCR suite is
not a usable gate on this host.

## Core engine throughput (measured)

Input: 50,000 cues, 6.9 MiB, UTF-8 SRT with Arabic + English lines. Operation: `seconv big.srt ass`.
Three runs, fresh output folder each time.

| Metric | Value |
|---|---|
| Wall time, median of 3 | **0.72 s** (0.80 / 0.71 / 0.72) |
| Throughput | ~69,000 cues/s, ~9.6 MiB/s |
| Peak RSS (whole child process) | **162 MB** |
| Output | 8.05 MB ASS |

Re-measured later from the **packaged** `SeConv-Linux-ARM64.tar.gz`, same input and procedure:
**0.75 s** median (0.80 / 0.73 / 0.75), **151 MB** peak RSS, same 8.05 MB output. The 4% wall-time
difference is run-to-run variation on this container — the output is byte-identical, so the writer
and parser are unchanged.

The figure includes .NET startup, JIT and assembly load, so the marginal parse+write cost is lower
than 0.72 s. On a normal x64 desktop this should be faster, but that was not measured here.

## UI startup (measured, software OpenGL)

The UI starts here only with `GALLIUM_DRIVER=softpipe`; the default llvmpipe path dies with SIGILL
before a window appears (`AUDIT/PLATFORM_COMPATIBILITY.md` §4). Three launches against a 1440×900
Xvfb server:

| Metric | Value |
|---|---|
| Window mapped (polled with `xdotool`) | **10.2 s / 12.3 s / 14.3 s** after launch |
| First painted frame | between 5 s and 10 s after the window (PNG 221 B blank → 38–39 KB painted) |
| Frame rate | not measured — no frame-time instrumentation, and the rasteriser is a CPU interpreter |

Those three launches ran the **multi-file, framework-dependent** `src/ui` build output. The
**self-contained single-file** publish in the release tarball starts faster on the same host, same
display, same driver:

| Launch | Build | Time to window |
|---|---|---|
| Arabic, `Settings.json` pre-seeded | tarball (single-file) | **1.4 s** |
| Default settings | tarball (single-file) | 2.3 s |
| First run, config directory empty | tarball (single-file) | 3.4 s |
| Arabic, config present | `src/ui` build output (multi-file) | 10.2–14.3 s |

Two build shapes, two sets of numbers; the reason for the gap is not established here and is not
claimed. An empty config directory costs about 1 s (the app copies its language and theme files on
first run). Both are upper bounds for a desktop: three ARM cores, PRoot, no GPU, no LLVM JIT. They
show that the UI runs and how long it takes here; they are not a claim about a normal machine.

## What could not be measured

| Area | Why | Consequence |
|---|---|---|
| UI frame time | no frame-time instrumentation, and the only working rasteriser here is a CPU interpreter | startup is measured (above); frame rate is not |
| UI rendering (not timing) | the default GL path SIGILLs; headless Skia and the `softpipe` path both render | visual RTL **is** checked: `docs/screenshots/arabic-main.png`, `arabic-settings.png` (headless renders), `arabic-main-x11.png` (real X11 window) and `arabic-main-tarball.png` (the same window from the extracted release tarball) |
| STT latency / WER | no model fits in the free RAM; no GPU | no Arabic WER claim is made |
| MT quality and latency | NLLB-600M / MADLAD-3B / 8B GGUF do not fit | model choice by measured quality is **not done**; see IMPLEMENTATION_PLAN.md |
| TTS latency | same | no claim |
| OCR accuracy | nOCR tests fail on this host's fonts; model-based engines need downloads | no claim |
| Model download throughput | the network path was not exercised with a real multi-GB model | resume is tested with an in-memory server, not at scale |
| Windows / macOS performance | wrong OS | no claim |

## Scaling expectations that are safe to state

- Parsing is linear in cue count; the measured 50k run used 162 MB, and memory is dominated by the
  subtitle list (two strings per cue) rather than by the file.
- The 429 parsers each handle one file at a time; there is no shared mutable state in the parse path,
  so batch conversion across files can be parallelised by the caller.
- Waveform and spectrogram peaks are the memory-heavy feature, not subtitle parsing; they were not
  benchmarked here because they need ffmpeg and a real audio file.
