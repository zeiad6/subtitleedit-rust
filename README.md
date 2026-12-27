# ZeidexSoft Subtitle Edit

A ground-up Rust reengineering of [Subtitle Edit](https://github.com/SubtitleEdit/subtitleedit)
by **ZeidexSoft**: a cross-platform subtitle editor with an integrated
local/cloud/hybrid AI architecture. It is an independent project, not an
official build of the upstream application.

![The desktop shell with a 1,000-row Arabic subtitle open](docs/screenshots/desktop-shell-1000-rows.png)

*The running iced shell, loaded through format detection. The screenshot
predates the search/replace, timing and media panels added in the current wave;
the format and editing behaviour it shows is still current.*

## Status: engineering in progress

The workspace builds, its tests pass, and the desktop shell performs real
editing. It is not a finished product: local forced alignment and local
translation run from the CLI (`align`, `translate`) and from the desktop
speech and AI panels, but runtime and model are not bundled, signed platform
installers are absent (an unsigned Linux `.deb` is built), audible playback
is unverified on a host without an audio device, and the pages under `AUDIT/`
name every gap rather than rounding it up.

What exists today:

- **Rust workspace** — 27 crates plus a CLI and an iced desktop application,
  edition 2024, toolchain 1.100.0. The Wave 21 work merged to
  `main@40a6c1d` passes the local workspace gate at PR #56 head `0233b36`
  with **2883 tests** (0 failed, 0 ignored; 68 result lines), `cargo fmt
  --check`, `cargo check`, workspace clippy (`-D warnings`) and rustdoc
  clean; it rewrites forced alignment with language-aware Arabic
  normalization and a real whisper.cpp Arabic test, adds a
  `llama-completion` local translation adapter (verified locally on a real
  Qwen2.5-1.5B GGUF) and a local-first translation helper wired into the CLI
  `align` and `translate` subcommands and into the desktop speech and AI
  panels (forced alignment PR #54, local translation PR #56), an unsigned
  Linux `.deb` build in the release workflow, application-level focus
  restoration around native file dialogs, a real-player PCM loopback test,
  and the hosted Arabic benchmark workflow.
  `AUDIT/WAVE21_FINAL_REPORT.md` records evidence and limits. The
  latest Wave 20 head `50a15d0` passes
  the local workspace gate with **2817 tests** (0 failed, 0 ignored; 67 result
  lines), `cargo fmt --check`, `cargo check`, workspace clippy (`-D warnings`)
  and rustdoc clean; it adds the combined AI workspace panel (Document/
  Speech/OCR source stage → optional translation → optional speech synthesis,
  with cancellation and localized errors) and the explicit keyboard focus ring
  (stable focus ids, Tab/Shift-Tab in RTL order, F6 skip-to-editor, focus
  entry/restore), covered by 30 new tests. The preceding Wave 19 head
  `67cb620` passes the local workspace gate with **2787 tests** (0 failed, 0
  ignored; 67 result lines), `cargo fmt --check`, `cargo check`, workspace
  clippy (`-D warnings`) and rustdoc clean; gitleaks found no leaks over 434
  commits / 12.32 MB and a 1.02 GB worktree scan. `e2e10c9` consolidates the three macOS matrix legs
  into one `macos` job (8 job definitions / 11 job instances; required
  contexts on `main` updated from 12 to 10); hosted run `51455590624` at
  `e2e10c9` ended 10/11 jobs success with `macos` cancelled unacquired and 0
  failed. Hosted run `51462583003` at `1ba9a51` then proved the consolidated
  `macos` job green and passed 10/11 jobs, with only `media-ocr` failing
  because its `skipping the` log guard caught the opt-in D-028 test's
  unconfigured message; `67cb620` rewrites that message to
  `external HTTPS model download test not run: ...` while keeping the default
  suite offline. Hosted run `51466631745` at `376580d` (code `67cb620`) then
  passed **11/11 jobs** (0 failed, 0 cancelled), including the consolidated
  `macos` job and `media-ocr`. `5a1e738` adds an opt-in external HTTPS download +
  Range-resume test that passed against a public `raw.githubusercontent.com`
  README (D-028 FIXED; re-confirmed at `67cb620`, 1 passed in 6.02 s), and
  `22fb52f` measures the Rust `asr-engine` adapter on 30 FLEURS `ar_eg` clips
  with whisper.cpp `1.9.6-dev` (`ggml-base.bin` normalized WER 44.3316% /
  strict 53.8983%; `ggml-tiny.bin` 57.0220% / 64.4068%; D-025 FIXED; evidence
  under `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`). The preceding Wave 18 head
  `d32898f` passes the local workspace gate with **2786 tests** (0 failed, 0
  ignored; 67 result lines), `cargo fmt --check`, `cargo check`, workspace
  clippy (`-D warnings`) and rustdoc clean; `cargo audit --file Cargo.lock`
  exited 0 with its 2 allowed warnings, `cargo deny check` reported advisories,
  bans, licenses and sources all ok, and gitleaks found no leaks over 430
  commits / 12.17 MB plus a 1.02 GB worktree directory scan. `d32898f` makes parallel-test temp names
  unique after hosted run `51430781003` exposed a Windows collision (`test
  (windows-latest)` passed at `d32898f`). The branch is pushed as draft PR
  #43; no merge to `main` and no tag. Hosted CI run `51435388222` at
  `d32898f` is **11/13 jobs green, 2 cancelled, 0 failed**: all Ubuntu and
  Windows jobs plus `test (macos-latest)`, `fmt`, `desktop`, `benchmark` and
  `media-ocr` passed, while `check (macos-latest)` and `clippy
  (macos-latest)` were cancelled without a hosted macOS arm64 runner being
  acquired across attempts 1–3. Earlier head `32b75e7` run `51425099897` was
  13/13 green (attempt 1's `clippy (macos-latest)` was cancelled unacquired
  and attempt 2 reran only that job; `media-ocr` passed the strict suite with
  2728 tests and `asr-engine` passed 58, publishing the real-whisper skip);
  the Wave 18 head `b740641` run `50952354809` was 13/13 green (`media-ocr`
  installed and version-proved `espeak-ng`, passed the strict suite with 2728
  tests including the real English/Arabic TTS test, and `asr-engine` passed
  55 tests). Run `50935339004` at `7aaaed2` failed only on a flaky macOS
  cancellation test fixed in `b740641`; hosted runs are recorded in
  `AUDIT/CURRENT_STATE.md`.
- **Subtitle formats** — 418 registrations (394 text, 24 binary), 371
  writable and 47 read-only, covering 418 distinct C# identifiers with no
  duplicate matrix rows (11 remain; Wave 17 adds `ABC iView`, `Adobe After
  Effects ft-MarkerExporter`, `Cappella`, `Caption Assistant` and the
  read-only `Caption Inc` at `7c07022`, `GPAC TTXT`, `DOST`, `Drtic`,
  `EEG 708`, `Footage` and `FTE` at `99c9967`, the read-only binary
  CANVASs SSTG1 (`.sdb`) at `0aedd82`, the read-only `Blu-ray TextST` reader
  (`.m2ts`) at `7976d18`, `Unknown 37`–`Unknown 47` at `4b2b55c`, the Word
  `.doc`/`.docx` readers, the read-only ARIB B-36/B24 reader (`.1HD`) and
  `Unknown 103`–`Unknown 108`; Wave 16 adds `IaiSub`, `OpenDVT` and
  `Oresme Docx document` at `2db9e12`, `Unknown 48`–`Unknown 58` at
  `702fb71`, `Unknown 93`–`Unknown 99`/`101` at `aaca1eb`, `Unknown 81`/`83`–`92`
  via `0b2a107` merged into `aaca1eb`, `SamiYouTube` with the `SAMI`,
  `Netflix IMSC 1.1 Japanese` and `Scenarist Closed Captions` identifiers
  corrected, the M2 batch at `4d6a29a`: `Grid 608`, `InqScribe 1.1`,
  `nVivo transcript`, `Otter AI transcription`, `PE2`, `Smart Titler`,
  `TED Caption 2.0` (read-only), `TSB4` (binary, read-only), `Titra`,
  `Wincaps W32` (binary, read-only) and `Zero G`, and the U3/U4/Belle batch
  at `bfe83af`, `37b38f5` and `2726d81`: `Unknown 59`–`Unknown 80` (22
  writable text formats) and `Belle Nuit Subtitler` (`.stp`, writable text)):
  SubRip
  (`.srt`), WebVTT (`.vtt`), SubStation Alpha (`.ass`/`.ssa`), YouTube SBV
  (`.sbv`), MicroDVD (`.sub`), MPlayer2 (`.txt`), TMPlayer (`.txt`), LRC
  (`.lrc`), SAMI (`.smi`), TTML 1.0 (`.ttml`/`.dfxp`), EBU-TT-D (`.xml`),
  EBU-TT Part 1 (`.xml`), Timed Text draft 2006-04 and 2006-10 (`.xml`),
  Netflix Timed Text (`.dfxp`) and Netflix IMSC 1.1 Japanese (`.xml`),
  RealText (`.rt`), SubViewer 1.0 and 2.0 (`.sub`), Avid STL (`.stl`,
  binary), EBU STL (`.stl`, binary, open and teletext subtitles), DVB
  Teletext (`.dvbttx`, binary), Scenarist Closed Captions (`.scc`, pop-on
  and roll-up captions), Scenarist (`.txt`, frame clocks), the six Sony DVD Architect
  variants (`.sub`/`.txt`, centisecond, millisecond and frame clocks), Avid
  Caption and Avid Caption Drop Frame (`.txt`), Avid DVD (`.txt`), Avid
  location markers (`.txt`), Adobe Premiere Markers (`.csv`), the eight
  CSV-family formats — `Csv`, `Csv2`, `Csv3`, `Csv4`, `Csv5`, `Csv DaVinci`,
  `Csv Excel` and `Csv Nuendo` (`.csv`) — the TSV pair `Tsv1` and `Tsv2`
  (`.tsv`), Adobe Premiere PrProj (`.xml`, read-only), Softiture/DVD Studio
  Pro `spt` and `sptx` (`.spt`/`.sptx`, read-only), Spruce and Spruce With
  Space (`.stl`, text), JACOsub (`.jss`), SubUrbia (`.json`), YouTube
  chapters (`.txt`), YouTube timed text srv3 (`.ytt`), the six Adobe Encore
  `.txt` line layouts, the chapter text formats Audacity labels (`.txt`),
  FFmpeg metadata chapters (`.ffmeta`) and OGM Chapters (`.txt`), the Final
  Cut Pro XML family — the xmeml v5 base with its Test, Test2 and Image
  variants (`.xml`) and the FCPXML 1.2–1.14 readers and writers with the X,
  Name, Gap, Captions and chapter-marker shapes (`.fcpxml`) — and the
  Matroska chapter XML document (`.xml`) that `mkvmerge --chapters` reads.
  Wave 12 adds 56 registrations in 21 modules: AQTitle, BDN Xml, Bilibili
  json and Caraoke Xml; DVDSubtitle, DVD Subtitle System and DV Subtitle;
  the five DVD Studio Pro text variants; the four Swift text formats;
  CapMaker Plus, Captionate and Captionate MS; the six Edius marker formats;
  Cheetah Caption, Cheetah Caption Old and Cheetah Caption ASC; MacCaption
  1.0, NCI Caption (binary, read-only) and NCI Timed Roll Up Captions; F4
  Text, F4 Rich Text Format and F4 Xml; ELR Studio print and ELRStudio
  Closed Caption (read-only); Rhozet Harmonic and Rhozet Harmonic Image; EZT
  XML and EZTitles binary (read-only); DFXP Basic and HBO GO (read-only);
  D-Cinema interop and SMPTE 2007/2010/2014; Cavena 890 (binary); iTunes
  Timed Text; LRC Lyrics ms and LRC Lyrics, no end time; SoftNi sub and
  SoftNi colon sub; TMPGEnc VME; SMPTE-TT 2052; and RTF 1 and RTF 2.
  Wave 13 adds AWS Transcribe (`.json`) and CCExtractor Timed Transcript
  (`.ttxt`), loads SCC roll-up captions and rejects header-only EBU STL in
  detection. Wave 14/15 add 167 registrations in 21 new modules: the JSON
  family (34 types), heavy format batches, XML metadata and image formats,
  `Unknown 1`–`36`, transcript formats, binary PNS, line-oriented text
  formats, and packs A (XML/JSON legacy formats plus binary Ayato and CHK),
  B (YouTube/Whisper transcripts), C (Timeline/EDL family) and E2 (SAMI
  variants, Idx, Smil30 and more). A pack D batch was rejected and is not
  merged.
  Each is detection- and round-trip-tested, and a registry-wide test asserts
  that every registered writer keeps its cues across a write-and-read cycle
  (format-inherent limits are named in that test);
  **11 of the 429 C# identifiers remain** (8 C# helper/base identifiers and 3
  implemented-but-intentionally-unregistered formats; see
  `AUDIT/FEATURE_PARITY.md`).
- **Batch CLI** — `subtitle-edit-cli` lists every text and binary reader,
  reports a file's detected format, cue count, time range and encoding, and
  converts one file or a batch through the same registry as the desktop.
  Conversion plans the whole batch first, refuses output collisions and
  overwrites without `--force`, writes atomically, and handles binary STL
  input and output. It also lists a media container's tracks and extracts an
  embedded subtitle track out of one as text, and compares two subtitle files
  cue by cue (`compare`), reporting aligned rows, difference counts and word
  statistics as text or JSON. It also applies `edit` (casing and millisecond
  shift) and `repair` (validate and auto-fix, with `--check`) through the same
  registry.
- **Encodings** — BOM-selected UTF-8/UTF-16 plus detected Windows-1251
  Cyrillic, Windows-1250/1252 Western/Central European, and Windows-1256
  Arabic, decoded through `encoding_rs` rather than replacement characters.
- **Desktop editor** — open through native dialogs, drag-and-drop, the recent
  list or `SUBTITLE_RUST_OPEN_FILE`; save/save-as with the format chosen by
  extension, virtualized grid, text editor, search and replace, exact timing,
  per-row and whole-document shifts, insert/delete/split/merge, bounded
  undo/redo, configurable command shortcuts, light/dark themes, and a brand
  window icon. The shell resolves through an English/Arabic catalogue with a
  persisted language switch; Wave 10's wiring of all desktop panels and the
  status/error boundaries through that catalogue (W10-02) is merged on
  `engineering/wave10-teletext-l10n` at `0b2ce33`. A preferences panel persists the
  theme, the autosave interval and every shortcut in `preferences.json`,
  validating the whole panel before writing. Dirty documents are autosaved
  to a recovery store in their own format and can be restored or discarded.
  Timing and text checks report overlaps, out-of-range durations, long or too
  many lines, empty cues, repeated text and fast reading speeds, and a finding
  opens its row. All
  eleven C# character counters are selectable, every threshold is editable, an
  ASSA/SSA brace comment is ignored only in that format, and the panel repairs
  its findings as one undo step, saying which ones stayed unfixed. A batch
  converter panel queues files, writes them to a chosen output directory
  (keeping each format or converting to one chosen format), skips existing
  outputs unless overwrite is enabled, and reports one outcome per file plus a
  total; the batch defaults persist in `preferences.json`. New default
  shortcuts cover Batch converter (`Cmd/Ctrl+B`), Preferences (`Alt+P`) and
  Close panel (`Cmd/Ctrl+W`), and a bare `Escape` closes the topmost panel.
  The shell applies the RTL layout helpers when the UI language is Arabic; the
  English/Arabic catalogues each carry 537 message IDs.
- **Media panel** — open or drop a video or audio file, read its first video
  stream through `ffprobe`, decode a peak waveform through `ffmpeg`, extract a
  still RGBA frame at the seek position or the selected cue, and see cue starts
  on a canvas timeline. "Detect sync offset" compares the document's cue times
  with speech detected in the decoded audio and suggests one constant shift
  between -30 s and +30 s, with coverage, baseline and margin figures;
  "Shift all cues" applies it as one undo step. "Measure drift" searches the
  early and late cue halves independently and suggests a linear correction
  between their anchors only when it clearly beats that constant shift,
  showing linear coverage, constant coverage and the improvement; "Correct
  drift" applies it in one undo step, interpolating between the anchors and
  clamping outside them. A suggestion is refused if a cue time changed after
  the analysis, a Cancel button stops a running analysis, and a new document
  or media file cancels the run. At most 5,000 cues are compared; drift needs
  two cues and five seconds of cue time in each half. Both are aids, not
  word-level alignment. Export writes a new video with the document burned in
  through ffmpeg's real
  `subtitles` filter; the source is never replaced and the subtitle is copied
  to a neutral temporary name. Missing tools are reported by name; no codec is
  bundled. A bounded keyframe sweep (at most 500 proposals, optional window
  and minimum separation) proposes cue starts from the listed keyframes;
  accepting inserts empty-text cues as one undo step, and a sweep from media
  that is no longer open is refused. No frame is extracted during the sweep.
  `decode_frame_stream` / `decode_frame_stream_with` decode raw RGBA frames
  through the installed ffmpeg with `showinfo` timestamps into a bounded
  `FrameQueue` with cancellation (`406eac3`). The playback transport
  (`0f515f0`, `crates/media-pipeline/src/player.rs`) drives the desktop's
  play/pause/stop and seek controls: it decodes audio into a bounded PCM
  queue and streams it to the first installed player process (`aplay`,
  `paplay` or `pw-play`), presents video frames to the panel, and falls back
  to a null sink when no player is on `PATH`. Tests use a fake sink plus a
  real ffmpeg-decode-to-player-child PCM loopback test added in Wave 21
  (`ProcessAudioSink` streams whole f32 samples to a shell player script);
  nothing audible is verified on a host without an audio device (D-018).
- **Local OCR** — `ocr-engine` runs a locally installed Tesseract through its
  command line, sends image bytes over stdin, parses TSV word rows into
  line-level regions. The desktop has an OCR panel: choose an image, set a
  Tesseract language, run inference as a background task, review the
  recognised text, then insert one cue per line at an entered start and
  duration, or replace the selected cue. Inserts are one undo step, and the
  text is capped at 500 lines of 2,000 characters. With a video loaded, the
  panel's "Read cues from video" action instead samples the picture at the
  midpoint of up to 500 eligible cues in document order and replaces that
  cue's text, leaving its timing untouched; the pass is one undo step, is
  capped at 500 cues of 4,000
  characters, and a cue you edit while it runs keeps your text. Opening a new
  document or media file cancels the pass. The integration tests OCR a
  committed PNG and burn two cues into a real video, then read them back with
  Tesseract 5.5.4. Languages must already be installed; no model is downloaded
  and no image leaves the machine. Word-level forced alignment is implemented
  in the `forced-alignment` crate (language-aware alignment, Arabic
  normalization over diacritics, alef variants and punctuation, confidence
  refusal and interpolation between measured anchors; 15 crate tests plus a
  real `whisper-cli` Arabic integration test) and runs from the CLI `align`
  subcommand (keeps the transcript wording, writes whisper.cpp timings; a
  local smoke with whisper.cpp v1.9.6 and `ggml-base.bin` passed) and from
  the desktop speech panel (reuses the ASR audio/model/language fields,
  previews the aligned cues, and inserts or replaces them as one undo step;
  runtime and model are not bundled); keyframe-based cue discovery is the
  bounded proposal sweep in
  the media panel, which extracts no frames; the local TTS adapter is verified
  against espeak-ng 1.52.0 (valid RIFF/WAVE output for English and Arabic
  input text, with Arabic passed through unchanged) by a real-binary test
  that the hosted media-ocr job runs. The whisper.cpp ASR adapter matches
  real `whisper-cli` v1.9.6 (sidecar `<audio-filename>.json`, `-sow` with
  `-ml 1`, and `transcription[]` offsets in milliseconds) and has an
  env-gated integration test over a committed speech clip that passed locally
  with tiny/base models; it skips loudly in hosted CI, which cannot install
  `whisper-cli` (D-104 fixed). Arabic quality is measured on 30 FLEURS
  `ar_eg` clips with whisper.cpp `ggml-base.bin` (normalized WER 44.33%,
  strict 53.90%) and `ggml-tiny.bin` (normalized WER 57.02%, strict 64.41%)
  under `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/` (D-025 FIXED; larger
  models, other dialects and the remaining clips are unmeasured).
- **AI plumbing and translation panel** — the eight provider traits, privacy
  gate and gated invoker, provider router, durable model store, bounded
  downloader, and one real OpenAI-compatible adapter with TLS, refused
  redirects, request/response caps and incremental UTF-8 streaming. The
  desktop AI panel translates the whole document or the selected cue through
  that adapter and the invoker when its provider is Cloud: a loopback endpoint
  runs under Local Only, a remote endpoint needs the panel's explicit consent
  checkbox, and every cue is one gated call. A cloud run is capped at 200
  non-empty cues of 20,000 characters, applies as one undo step only after
  every cue succeeds, and never overwrites text the user edited while it ran;
  a new document or a Cancel discards the result. Only the name of the
  environment variable that holds the token is saved, and the value is read
  when a call is made. Local
  ASR adapters invoke an installed `whisper-cli` at engine level and parse
  its real JSON sidecar (proven locally against `whisper.cpp` v1.9.6 with
  tiny/base models; hosted CI skips the real-binary test loudly because
  `whisper-cli` is not installable there); the TTS adapter runs a real
  `espeak-ng` in the hosted media-ocr job (valid WAV output for English and
  Arabic input text);
  local translation executes an installed `llama-completion` with a local GGUF
  (`local-providers` adapter, 13 unit tests with a fake script, and the
  `translate_local` example) and runs from the CLI `translate` subcommand
  (local only: the CLI configures no cloud provider, so a missing local
  runtime/model is an explicit error; a local smoke with Qwen2.5-1.5B
  Instruct Q4_K_M translated a cue in about 7 s including model load) and
  from the desktop AI panel, whose provider picker selects either the cloud
  endpoint or Local `llama-completion` with a GGUF model (no endpoint,
  consent or disclosure needed locally; each cue is capped at 4096 bytes; no
  cloud fallback; runs off the UI thread and cancels independently); runtime
  and model are not bundled; the token can come from the OS
  keyring or a named environment variable (D-058 is fixed), and no commercial
  endpoint is exercised by CI.
- **Release packaging** — tagless dry runs have built and uploaded portable
  archives for Linux x86_64, Windows x86_64, macOS arm64 and macOS x64 on
  GitHub-hosted runners, each with both binaries, plus 28 per-package
  CycloneDX SBOMs. The Linux job also builds and validates an unsigned
  `.deb` (desktop and CLI binaries, icons, desktop entry, README and LICENSE);
  it was built and validated locally with `dpkg-deb` plus a 15 s Xvfb launch
  smoke; hosted Release dry runs built and uploaded `subtitle-edit_0.1.0_amd64.deb`
  (9,352,316 bytes at `6c9bd4c`), and a pipe-SIGPIPE bug in the `.deb` content
  check exposed by dry run `51996055721` was fixed in `cd4bfdf`; patched dry
  run `51998580954` completed success 6/6 including aggregate validation. The
  tag-gated publication step that adds `SHA256SUMS` and build provenance has
  not run; publication and
  signing remain unproven. There are no signed installers and no Windows or
  macOS installers. Artifact SHA-256 values are recorded in
  `AUDIT/FINAL_ENGINEERING_REPORT.md` and the Wave 21 audit files.
- **Branding** — original icon and wordmark sources, raster exports, the
  embedded window-icon pixels, and a guide in `assets/branding/BRAND.md`.
- `src/` — the original C# implementation, kept as the read-only functional
  specification.

No benchmark, accuracy or "production ready" claim is made that is not backed
by a measured result in `AUDIT/`.

## What the finished product must be

- The complete subtitle editing capability of the original, including its
  format catalogue (tracked in `AUDIT/FEATURE_PARITY.md`).
- Three AI execution modes — local only, cloud only, and hybrid — under one
  provider abstraction, with a hard privacy gate: `LOCAL DATA NEVER LEAVES
  THIS DEVICE`.
- Arabic-first speech recognition with reproducible benchmarks, plus VAD,
  diarization, forced alignment, word-level timestamps, OCR of image-based
  subtitles, translation and TTS.
- Cross-platform builds for Windows, Linux and macOS, with installers and
  signed release artifacts.

## Building

```sh
cargo build --workspace --locked
cargo test --workspace --locked
cargo run -p subtitle-edit-desktop            # or -p subtitle-edit-cli -- --help
```

The CLI converts and inspects without the desktop:

```sh
cargo run -p subtitle-edit-cli -- formats
cargo run -p subtitle-edit-cli -- info movie.srt
cargo run -p subtitle-edit-cli -- convert movie.srt --to vtt -o movie.vtt
cargo run -p subtitle-edit-cli -- convert *.srt --to "Avid STL" -o converted/
```

The media commands list a container's tracks and take an embedded subtitle
track out of one as text:

```sh
cargo run -p subtitle-edit-cli -- streams movie.mkv
cargo run -p subtitle-edit-cli -- extract movie.mkv --track 2 -o arabic.srt
```

Two subtitle files compare cue by cue, with optional ignore flags, a row view
and JSON output:

```sh
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt --show differences --ignore-formatting
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt --json
```

Text and timing edits apply in place by default or to an output file, and
repair can report without writing:

```sh
cargo run -p subtitle-edit-cli -- edit movie.srt --casing upper -o upper.srt
cargo run -p subtitle-edit-cli -- edit movie.srt --shift-ms -500 -o shifted.srt
cargo run -p subtitle-edit-cli -- repair movie.srt --check
```

Local forced alignment and local-first translation need an installed
whisper.cpp or llama.cpp runtime and a local model; neither the CLI nor the
desktop bundles either, and the CLI configures no cloud translation provider
(the desktop AI panel also offers the local provider with no cloud fallback):

```sh
cargo run -p subtitle-edit-cli -- align speech.wav transcript.txt --language ar -o aligned.srt
cargo run -p subtitle-edit-cli -- translate movie.srt --to ar -o translated.srt
```

`align` needs `--whisper-cli` and `--whisper-model` together (or neither, to
use `SUBTITLE_RUST_WHISPER_CLI`/`SUBTITLE_RUST_WHISPER_MODEL`/`PATH`) and
defaults to `<audio stem>.aligned.srt` beside the audio; `translate` defaults
to editing in place, and `--format` requires `--output`.

A batch needs a directory, and its outputs are named after each input stem.
`--to` accepts an exact writer name or an extension; the name wins when
formats share `.sub`, `.txt` or `.stl`. `ssa` and `dfxp` are accepted as
aliases for the ASSA and TTML writers. Existing outputs are kept unless
`--force` is passed.

On Linux the desktop needs winit's X11/Wayland development libraries; the CI
workflow lists the exact package set. The shell can be launched with a file:

```sh
SUBTITLE_RUST_OPEN_FILE=fixture.srt cargo run -p subtitle-edit-desktop
```

The media tests generate and probe a clip with `ffmpeg`/`ffprobe`, the burn
test renders a subtitle into a black clip and counts the white text pixels,
the sync test writes a WAV with tone bursts and runs the real ffmpeg analysis
against shifted cues, the drift test writes a WAV with early and late tone
bursts and runs the same real decoder, and the OCR integration test runs an installed
`tesseract` with `eng.traineddata`. Each prints a skip and passes when the tool
is absent, so the full suite needs no external binaries; install those tools
to exercise the real paths. `SUBTITLE_RUST_FFMPEG`, `SUBTITLE_RUST_FFPROBE` and
`SUBTITLE_RUST_TESSERACT` override the PATH lookup; the named binary runs with
the application's privileges, so point them only at trusted tools.

## Verification

`3812463` passed the seven required local gates with **756 tests**; the wave-4 integration head passed them with **857**. The Wave 14/15 integration head `afaf8fa` passed the local gates with **2394 tests** (strict media-ocr-equivalent **2319**; `subtitle-formats` 1442) and 319 format registrations; the branch is pushed as draft PR #43 at `c3cc6a6` (CI `50628542062` 13/13 green), and `afaf8fa` was pushed with docs at `e804fd0`. The Wave 18 head `b740641` passes the local gate with **2783 tests** (0 failed, 0 ignored; 66 result lines), with fmt, check, workspace clippy `-D warnings` and rustdoc all exit 0, 418 format registrations (D-016 closed), and audit/deny/gitleaks clean (424 commits / 12.03 MB, plus directory scan); the `media-ocr` job installs and proves `espeak-ng` and runs the real TTS test. Hosted CI `50952354809` at `b740641` is 13/13 green (the strict `media-ocr` suite passed 2728 tests and `asr-engine` passed 55; the earlier run `50935339004` at `7aaaed2` failed only on a flaky macOS cancellation test fixed in `b740641`). Hosted runs at `6db464c` are recorded in `AUDIT/CURRENT_STATE.md` (CI `50511684488` 13/13; Security `50511692724` 5/5 green; Fuzz `50511699137`; Release `50511705361`). The hosted
runs attributed to heads in this section are recorded at the head that produced
them, not at the head reading about them: the last full green set is at
`78794eb` — CI
[49153219352](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153219352)
(11/11), Security
[49153293097](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153293097)
(5/5), Fuzz
[49153295310](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153295310)
and Release
[49153295890](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153295890)
(four builds plus SBOM; `release` skipped as tagless). `CURRENT_STATE.md` is the
running record, including the failure at `fdf512c` recorded there and the commit
that fixed it. The previous full set at `6dcf5de` remains
[49146658591](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49146658591)
/ [49146697196](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49146697196)
/ [49146706987](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49146706987)
/ [49146713304](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49146713304).
The media/OCR evidence set on `e11e96b` remains:

- CI [49136578242](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136578242)
  — 11/11 jobs on Ubuntu, Windows and macOS. The Ubuntu check job also builds
  the documentation with warnings denied.
- Security [49136663258](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136663258)
  — gitleaks, cargo-audit, cargo-deny, CodeQL and SBOM, 5/5 jobs.
- Release [49136674811](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136674811)
  — four target builds and SBOMs; publication skipped because the dispatch had
  no tag.
- Fuzz [49136669136](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136669136)
  — both `timecode_parse` and `subtitle_parse` pass. The parser target probes
  detection under every registered extension, fails on a finding, and forces
  the nightly toolchain `cargo-fuzz` needs past the workspace pin.
- The CLI/docs head `811a75e` also passed CI
  [49139879293](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139879293)
  (11/11), Security
  [49139951315](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139951315)
  (5/5), Fuzz
  [49139957744](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139957744)
  and Release
  [49139968959](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139968959),
  and the desktop-OCR head `b42db98` passed the seven local gates.
  `CURRENT_STATE.md` is the running record.

`cargo audit --locked` and `cargo deny check --locked` from the original brief
cannot be invoked as written: cargo-audit 0.23 and cargo-deny both reject
`--locked`. The equivalents actually run are `cargo audit --file Cargo.lock` and
`cargo deny check`, which read the checked-in lockfile. SonarCloud's external
check is red/cancelled and is not reported as passing; details are in
`AUDIT/CURRENT_STATE.md`.

## Documentation

- `AUDIT/CURRENT_STATE_REPORT.md` — the coordinator's snapshot: gates run,
  counts measured, what is verified, blocked and not implemented.
- `AUDIT/CURRENT_STATE.md` — the hosted run record the snapshot points at.
- `AUDIT/DEFECT_REGISTER.md` — every known defect and its state.
- `AUDIT/TECHNICAL_DEBT.md` — the debt register, ranked by what it blocks.
- `AUDIT/UPDATED_ROADMAP.md` — the live phase ordering; supersedes
  `MASTER_COMPLETION_PLAN.md`, which is kept as the wave-2 record.
- `AUDIT/IMPLEMENTATION_STATUS.md` — per-area status with exact limits.
- `AUDIT/AGENT_TASK_REGISTRY.md` — task ownership and agent state, including
  the wave-3 format batch.
- `AUDIT/DEVELOPMENT_TOOLCHAIN.md` — the verified toolchain, and the tools this
  environment does not have.
- `AUDIT/MODEL_AVAILABILITY.md` — the NVIDIA catalogue measured live, and which
  identifiers the earlier documentation spelled wrong.
- `AUDIT/BENCHMARK_RESULTS.md` — what was measured, and what is deliberately
  not claimed.
- `AUDIT/SECURITY_REVIEW.md` — posture, advisories, privacy enforcement.
- `AUDIT/RELEASE_READINESS.md` — the readiness matrix and the blockers.
- `AUDIT/FEATURE_PARITY.md` — the 429-identifier format matrix.
- `docs/USER_GUIDE.md` — the desktop and CLI user guide, shortcuts, supported
  formats and troubleshooting.
- `docs/screenshots/` — how the desktop evidence was captured.

## License

MIT, like the upstream project — see `LICENSE` and the third-party/model
license notes. The brand artwork is original to this repository and gives no
endorsement by the upstream authors.
