Implementation Status — ZeidexSoft Subtitle Edit

Supersedes the earlier `IMPLEMENTATION_STATUS.md`, which described the original
C# tree (its "current head" commit does not exist in this repository) and is
retained as a historical baseline. This file describes the Rust workspace.

**Evidence key:** **Done** means the cited command or CI run passed.
**Partial** means a tested subset exists and the gap is named. **Blocked** means
an external authorization, credential, or hardware is required. **Not run**
means no measurement exists and none is inferred.

Snapshot 2026-12-15 UTC: branch `engineering/wave5-ocr-timeline`, pushed as
draft PR #12. The wave-7 code head is `b1804f1` (the merge that brought
`main` after #10/#11 into the branch), with the test-integrity, capability
matrix and Matroska changes below. The five local gates,
`cargo audit` and `cargo deny` pass with **1040 tests**, 0 failed, 0 ignored
over 63 result lines. Hosted CI `49444685067` is 11/11 green, Security
`49445073771` is 5/5 green, Fuzz `49445079485` passes and Release
`49445084889` builds four targets plus the SBOM at `90edeba`; the wave-7 head
is re-run before hand-off. The `6dcf5de` and `78794eb` sets named below remain
earlier evidence, and the `cd19f99` set failed in the desktop release build and
is retained as history.

> **Later waves.** Wave 10 (2026-12-18) adds DVB Teletext at `891d480`:
> **76 registrations (69 text, 7 binary), 72 writable, 4 read-only, covering
> 74 of the 429 C# identifiers (355 remain)**. W10-02 desktop localization is
> merged at `0b2ce33` (478 message IDs per language, 49 new). The local
> workspace gate passes after the `.dvbttx` dialog fix `221d2f7`: 1375 tests
> (strict media-ocr-equivalent 1301), fmt/clippy/rustdoc clean, audit/deny
> exit 0, gitleaks no leaks. Hosted CI, push and PR are pending; the snapshot
> below remains the wave-7 record except where a row says otherwise.

> **Wave 11 (2026-12-19).** `engineering/wave11-integration` at `45dcf76`
> merges the chapter text formats (`75371c6`), Sony DVD Architect variants
> (`f5b45b0`) and CSV/TSV formats (`76abfc0`) and passes the local workspace
> gate: **94 registrations (87 text, 7 binary), 90 writable, 4 read-only,
> 92 distinct C# identifiers of 429 (337 remain)**; 1484 tests (strict
> media-ocr-equivalent 1410), fmt/clippy/rustdoc clean, `cargo audit` exit 0
> with 2 allowed warnings, `cargo deny check` exit 0, gitleaks 308 commits /
> 7.07 MB no leaks. The branch is local and not pushed; draft PR #42 is the
> separate playback slice at `62761e4`.

> **Wave 12 (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
> merges 24 local branches and adds **56 format registrations in 21 new
> modules**, the desktop batch converter and settings, RTL layout wiring with
> 537 message IDs per language, a bounded keyframe sweep, measured CLI
> benchmarks and `docs/USER_GUIDE.md`. The capability matrix now has **150
> registrations (137 text, 13 binary), 142 writable, 8 read-only, 148 distinct
> C# identifiers of 429 (281 remain)**. Local gate at `e22c2eb`: 1847 tests
> (strict media-ocr-equivalent 1773; `subtitle-formats` 1016), fmt/clippy/
> rustdoc clean, `cargo audit` exit 0 with 2 allowed warnings, `cargo deny`
> check exit 0, gitleaks 343 commits / 8.23 MB no leaks. The branch is local
> and not pushed; no hosted run exists for Wave 12.

> **Wave 14/15 (2026-12-20).** `engineering/wave12-integration` continues from
> `6db464c` through 60 commits to code head `afaf8fa`: Wave 13b format batches
> (JSON family, heavy, XML/image, unknown, transcript), Wave 14 line-oriented
> text formats, playback transport (`0f515f0`), accessibility helpers
> (`10812e2`, `4ee1fd3`), engine sort criteria (`81a4f7e`), gated OCR/TTS
> invoker paths and workspace pipelines (`fb3e58f`), Wave 15 format packs A, B,
> C and E2 (`afaf8fa`, `8d8c8d8`, `926013a`, `3a50ef8`), an ASR workflow stage
> (`50e8c6d`) and the desktop speech panel (`b616a86`). Pack D (14 formats) was
> rejected and not merged. The capability matrix at `afaf8fa` now has **319
> registrations (299 text, 20 binary), 282 writable, 37 read-only, covering 317
> distinct C# identifiers of 429 (112 remain)**. Local gate at `afaf8fa`: 2394
> tests (strict media-ocr-equivalent 2319; `subtitle-formats` 1442; desktop
> 268; CLI 39), fmt/clippy/rustdoc clean, `cargo audit` exit 0 with 2 allowed
> warnings, `cargo deny check` exit 0, gitleaks 389 commits / 10.33 MB no
> leaks. The branch is pushed as draft PR #43 at `c3cc6a6` (CI `50628542062`
> 13/13); `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green.

> **Wave 17/18 (2026-12-21).** `engineering/wave12-integration` reaches **418
> format registrations (394 text, 24 binary; 371 writable, 47 read-only; 418
> distinct C# identifiers of 429, 11 remaining** — 8 C# helper/base identifiers
> and 3 formats C# itself leaves unregistered; D-016 closed). Wave 17 added
> ARIB B-36 with its B24 decoder and Unknown 103–108, passing the local gate at
> `b5c573e` with 2782 tests; hosted CI `50916316218` is 13/13 green. Wave 18
> passes the local gate at `b740641` with 2783 tests and re-runs `cargo audit
> --file Cargo.lock` (exit 0, 2 allowed warnings), `cargo deny check`
> (advisories, bans, licenses, sources ok) and gitleaks (no leaks over 424
> commits / 12.03 MB plus a worktree directory scan). Wave 18
> proves a real local TTS engine for the first time: a new `tts-engine`
> integration test synthesizes English and Arabic WAV through espeak-ng 1.52.0,
> passes locally under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, and the hosted
> `media-ocr` job now installs `espeak-ng` and runs `tts-engine` in its strict
> suite. Hosted CI `50952354809` at `b740641` is 13/13 green (the strict
> `media-ocr` suite reported 2728 passed, 0 failed, 0 ignored and
> `asr-engine` 55 passed); the earlier run `50935339004` at `7aaaed2` failed
> only on a flaky macOS blocking-task cancellation test fixed at `b740641`.
> ASR (`whisper-cli`) and forced alignment remain unverified/absent.
>
> **Wave 18 follow-up (2026-12-23).** `engineering/wave12-integration` at
> `32b75e7` fixes the `asr-engine` runtime contract against real
> `whisper-cli` v1.9.6 (`<audio>.json` sidecar, `-sow` word splitting,
> `transcription[]` offsets in ms — D-104) and adds an env-gated real
> integration test over a committed speech fixture that passes locally with
> tiny/base models. Local gate: fmt/check/clippy/rustdoc exit 0 and **2786
> passed, 0 failed, 0 ignored over 67 result lines** (strict
> media-ocr-equivalent 2728 plus `asr-engine` 58); audit/deny exit 0,
> gitleaks 428 commits / 12.13 MB no leaks. Hosted CI `51425099897` at
> `32b75e7`: 13/13 green in attempt 2 (attempt 1 cancelled `clippy
> (macos-latest)` without acquiring a macOS runner; only that job was rerun).
> Arabic ASR quality (D-025) was BLOCKED at that head (closed by Wave 19
> `22fb52f`) and forced
> alignment is absent.
>
> **Later head (2026-12-23).** `d32898f` fixes the Windows parallel-test
> temp-name collision exposed by hosted run `51430781003` (AtomicUsize
> counters in `word_document_reader`, `tts-engine` and `named_formats_w17_b`
> test helpers); local gate remains **2786 passed, 0 failed, 0 ignored over 67
> result lines**, security gates unchanged, hosted CI `51435388222` is 11/13
> success with 2 `macos-latest` check/clippy jobs cancelled for runner
> non-acquisition (0 failed).

> **Wave 19 head (2026-12-23).** `e2e10c9` consolidates the three macOS matrix
> legs into one `macos` job (8 job definitions / 11 job instances; required
> contexts on `main` updated from 12 to 10); hosted run `51455590624` at
> `e2e10c9` was 10/11 jobs success with `macos` cancelled unacquired and 0
> failed. Hosted run `51462583003` at `1ba9a51` proved the consolidated
> `macos` job green (10/11 jobs success; only `media-ocr` failed because its
> `skipping the` log guard caught the opt-in D-028 test's unconfigured
> message). `67cb620` rewrites that message to `external HTTPS model download
> test not run: ...`; model-manager offline tests pass 45 and the live HTTPS
> proof passes 1 test in 6.02 s. Hosted run `51466631745` at `376580d`
> (code `67cb620`) passed **11/11 jobs** (0 failed, 0 cancelled), including
> `macos` (2m54s) and `media-ocr`; all required PR contexts are green
> (external SonarCloud check remains D-032 PARTIAL). `5a1e738` adds an opt-in external HTTPS
> download + Range-resume test that passed against a public GitHub raw URL
> (D-028 FIXED). `22fb52f` measures the Rust `asr-engine` adapter on 30 pinned
> FLEURS `ar_eg` clips with whisper.cpp `1.9.6-dev`: `ggml-base.bin`
> normalized WER 44.3316% / strict 53.8983%, `ggml-tiny.bin` 57.0220% /
> 64.4068% (30/30 clips each; D-025 FIXED; evidence in
> `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`). Local gate at `67cb620`:
> **2787 passed, 0 failed, 0 ignored over 67 result lines**, fmt/check/clippy/
> rustdoc clean; gitleaks no leaks over 434 commits / 12.32 MB and 1.02 GB
> worktree. Larger whisper models, other dialects, forced alignment, a
> bundled runtime/model and audible playback remain open.

> **Wave 13 (2026-12-19).** `engineering/wave12-integration` continues from
> `e22c2eb` to code head `6db464c`: SCC roll-up caption loading and EBU STL
> header-only detection rejection (`9c90160`, merged `0a738bf`), AWS
> Transcribe JSON and CCExtractor Timed Transcript formats (`9408a3f`, merged
> `2723808`), playback RGBA frame streaming (`406eac3`, merged `4e51b02`), CLI
> `edit`/`repair` commands and benchmark harness (`3e3d922`, merged `afb379f`),
> and the HTTPS range loopback TLS test (`7a8cb5d`). The capability matrix at
> `62ea45e` now has **152 registrations (139 text, 13 binary), 144 writable,
> 8 read-only, covering 150 distinct C# identifiers of 429 (279 remain)**.
> Local gate at `6db464c`: 1890 tests (strict media-ocr-equivalent 1816;
> `subtitle-formats` 1033; desktop 233; CLI 39), fmt/clippy/rustdoc clean,
> `cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
> gitleaks 352 commits / 8.44 MB no leaks. Pushed as draft PR #43; hosted runs
> at `6db464c` are recorded in `CURRENT_STATE.md`.

>
> **Wave 24 (2026-12-27, branch `feat/design-polish-wave24` from
> `main@798a5ec`).** The desktop binary embeds IBM Plex Sans, IBM Plex Sans
> Arabic and IBM Plex Mono (8 TTFs + SIL OFL 1.1 `OFL.txt` under
> `assets/fonts/`) with `theme::ui_font()` as the default font; `theme.rs`
> adds the type scale, control/input padding, `FOCUS_BORDER_WIDTH`,
> `FORM_LABEL_W`, borderless `empty_state` style and four tests; `app.rs`
> rebuilds all seven side panels and media subviews on shared
> `panel_header`/`section_title`/`empty_state`/`form_label` helpers with
> `rtl_row` bars and one primary action per state; 11 release screenshots
> recaptured (bytes/SHA-256 in `docs/screenshots/README.md`); capture script
> `AI_X` fixed 967→947. Local gate: fmt check clean, `git diff --check`
> clean, desktop tests 328 passed, workspace tests 2895 passed / 0 failed /
> 0 ignored over 68 result lines, clippy desktop `--all-targets -- -D
> warnings` exit 0 (after inline-`const` fix for `assertions_on_constants`),
> locale 675/675 identical keys, 39 relative links valid, error memory 449
> rows. Hosted runs and independent review recorded in
> `AUDIT/WAVE24_DESIGN_POLISH.md` and the handoff once pushed. Tag/release
> and signing remain owner-gated (D-033, D-019).

## Workspace

| Area | Status | Evidence and exact limit |
|---|---|---|
| Crate count | Done | 28 workspace members: 26 crates plus the CLI and desktop apps; `cargo check --workspace --all-targets --locked` clean |
| Toolchain | Done | Rust 1.100.0, edition 2024, `unsafe_code = "forbid"` |
| Tests | Done | **1040 tests**, 0 failed, 0 ignored, summed from 63 result lines in `cargo test --workspace --locked` at `1eecbfd`; the same suite passes with `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` and prints no skip line. The desktop suite is 176, the format crate 436 unit plus 11 fixture-parity and 2 capability-matrix tests, the CLI 14 library plus 6 spawned-binary tests, subtitle-engine 51, audio-engine 34, ocr-engine 21 unit plus 1 integration test, video-engine 31, media-pipeline 17, model-manager 41 and the rest of the workspace 195; hosted CI runs the same workspace on Ubuntu, Windows and macOS |
| Gates | Done | `cargo fmt --all --check`, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `cargo audit --file Cargo.lock` and `cargo deny check` all exit 0 locally at `b1804f1`; `cargo test` is 1040 passed with no skip in both plain and strict modes. `cargo build --release -p subtitle-edit-desktop --locked` last ran at `78794eb`; the tagless release workflow builds the release artifacts in CI. The Ubuntu CI check job runs the documentation build |
| Dependency advisories | Done, with warnings | 447 locked dependencies; no vulnerability. `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192, no fixed release). `lru 0.16.4` carries RUSTSEC-2026-0253 but is outside the resolved feature graph: the desktop uses iced's `tiny-skia` renderer, and `cargo tree -i lru` prints nothing (D-055). cargo-audit 0.23 has no `--locked` flag; naming the lockfile is the explicit equivalent |
| Licence policy | Done | cargo-deny 0.22.3 local: `advisories ok, bans ok, licenses ok, sources ok`; the hosted `deny` job also passes. cargo-deny has no `--locked` flag; it reads the checked-in lockfile |
| Remote CI | Done | CI `49153219352` at `78794eb`: 11/11 jobs green (fmt, check, clippy and test on three operating systems, plus the desktop smoke test); the Ubuntu check job also builds documentation with warnings denied. CI `49146658591` at `6dcf5de` is the previous green set. CI `49144055728` at `cd19f99` failed in the desktop release build and is recorded in D-057 |
| GitHub Security | Done | Security `49153293097` at `78794eb`: 5/5 jobs green (gitleaks, CodeQL, audit, deny, SBOM). Security `49146697196` at `6dcf5de` is the previous green set |
| Fuzz smoke | Done | Fuzz `49153295310` at `78794eb` passed `fuzz-smoke` with both targets. Fuzz `49146706987` at `6dcf5de` and `49139957744` at `811a75e` are the previous green runs, and `49066141694` found D-041, fixed at `99fa9e2` |
| Release dry run | Done | Release `49153295890` at `78794eb`: four target archives and the SBOM green; the tag-gated `release` job skipped. Release `49146713304` at `6dcf5de` is the previous green set; Release `49144093279` at `cd19f99` failed with the same release-only subscription error and is recorded in D-057 |
| Review independence | Blocked | Two delegated read-only reviews produced no report: one ran out of model quota, the other hit a provider usage limit. Kimi K3.1 Pro was unavailable. No independent pass is claimed |

### CLI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Format list | Done | `formats` prints all 418 registrations (394 text, 24 binary) with a split count after the Wave 16 reconciliation, M2, U3/U4/Belle batch and Wave 17 named formats A, named batch B, CANVASs SSTG1, Blu-ray TextST, Unknown 37–47, ARIB B-36/B24 and Unknown 103–108 |
| Inspection | Done | `info` reports detected format/extension, cue and comment counts, first-to-last range, span and encoding (`binary` for STL); one file or several |
| Batch conversion | Done | `convert` accepts one input and a file output, or many inputs and a directory; each output takes the input stem. Writer resolution checks exact name, then extension, with `ssa`/`dfxp` aliases. Including binary Avid/EBU STL input and output |
| Write safety | Done | batch planned before writing; collisions, missing inputs, same-file and output-extension mismatches refused; atomic sibling-temp rename; existing outputs need `--force`; a failed input leaves the other outputs intact |
| Media tracks | Done | `streams` lists every track a container holds (index, kind, codec, language, title, dimensions, channels) through ffprobe, and `extract --track N` writes one subtitle track as text through the same engine the desktop panel uses, converting the codec for a `.srt` output and refusing a non-subtitle track with its index and kind named |
| Compare | Done, limited | `compare LEFT RIGHT` prints aligned rows with kinds (`same`, `changed`, `number-only`, `only-left`, `only-right`) and differing cells, then the aligned/difference/text-difference totals and changed-word count, or `--json`; flags `--ignore-whitespace`, `--ignore-formatting`, `--ignore-numbering`, `--ignore-time-ms MS`, `--show all/differences/text`, `--letters`. Exit 0 when the comparison completes; sync points and the desktop compare window are not exposed (CHANGELOG 2026-12-17) |
| Tests | Done | 17 library tests and 9 spawned-binary tests, including SRT→VTT, SRT→Avid STL→SRT, overwrite refusal, collision planning, partial-batch failure, a missing-file listing refusal, an ffmpeg-gated container listing and extraction (skipped when the tools are absent), and the compare report/JSON/flags/missing-file paths |

## Subtitle formats

| Area | Status | Evidence and exact limit |
|---|---|---|
| SRT | Done, verified | fixture round-trip against the original's own fixtures; parser and detection tests |
| WebVTT | Done, verified | header/cue-settings round-trip; module tests |
| ASS/SSA | Done, verified | byte-stable round-trip on the original's `test.ass`; module tests |
| YouTube SBV | Done, verified | timestamp-and-blank-line round-trip; module tests |
| MicroDVD | Done, verified | frame codes, style tags, JRT2 rejection, header repair; module tests |
| MPlayer2 | Done, verified | centiseconds, italic markers, one-cue detection; module tests |
| TMPlayer | Done, verified | derived end times, zero-time repair; module tests |
| LRC | Done, verified | offset tags, repeated timestamps, end marker; parser split into helpers without behaviour change |
| SAMI | Done, verified | classic open and closed forms, STYLE header carry-over, next-sync and estimated ends, entities and malformed tags |
| TTML 1.0 | Done, verified | namespace detection, clock/offset/frame times, frame-rate multiplier, `dur`, language/region/style, round trip; document and per-cue language preserved, untagged cues inherit the root language, hostile language values dropped; styling and regions are not interpreted (documented) |
| EBU-TT-D | Done, verified | distribution-profile detection that excludes EBU-TT Part 1 and Netflix IMSC 1.1 Japanese; prefixed or unprefixed TTML, clock/offset/`dur` times, nested spans, referential and inline italic/bold/colour, root-language inheritance, top/bottom regions, round trip. The original `EbuTtDTest` sample is a committed parity fixture |
| RealText | Done, verified | short timestamp forms, explicit/implicit ends, 8 s ceiling, static timed Window, round trip |
| SubViewer 2.0 | Done, verified | INFORMATION header carry-over, `[br]`, SSA style tags, digit-count fractions, hundredths carry |
| Avid STL | Done, verified | binary 1,024-byte header and 128-byte TTI blocks, Windows-1252 text, C#-compatible first-block detection, empty blocks skipped; refuses overlong or non-CP1252 text instead of truncating it |
| EBU STL | Done, verified | binary GSI header and 128-byte TTI blocks, ISO 6937 with combining accents, ISO 8859-5/-6/-7/-8 tables, open-subtitle italics/underline/box tags, teletext colour/style codes, header preservation, frame-rate conversion and TTI splitting; refuses text the character table cannot represent and does not implement the Chinese 16-bit Unicode headers (D-047) |
| DVB Teletext | Done, verified locally | binary `.dvbttx` reader and writer; registered as `DvbTeletext` with the name `DVB Teletext`; the `dvb_teletext` module family holds the Hamming, table, parser and writer code, with three fixtures for X/26 enhancements and X/28 colour-map and national-option pages |
| Scenarist Closed Captions | Done for pop-on, verified; roll-up loading is a documented subset | CEA-608 pop-on timing, redundancy handling, PAC row breaks, the C# style table's colours/italics/alignment, basic/special/extended character sets, C# centering PACs and transliteration, and 29.97 drop-frame arithmetic on the drop-frame clock; roll-up captions load through the pragmatic CEA-608 RU2/RU3/RU4 plus carriage-return subset at `9c90160` (not a full state machine; the writer emits pop-on only; C# truncation/unknown-character fallback stays a documented refusal) (D-046) |
| Adobe Encore | Done, verified | six line layouts (plain, line#/tabs/newline, line/tabs with `//`, tabs with carriage-return breaks, line-numbered, and NTSC semicolon time codes); 23.976 fps frame clock with writer carry, `@Italic@` restoration, detection exclusions and shared `.txt` Save-As. `LineTabNewLine` keeps author line breaks and italic repair closes a dangling tag (D-048) |
| Avid Caption | Done, verified | normal and drop-frame variants; marker block, `hh:mm:ss:ff` frame times at the C# default 23.976 rate, C# bad-end-frame repair, and a documented label-only drop-frame model (D-051) |
| Spruce | Done, verified | `Spruce` and `SpruceWithSpace`; header directives, frame times, `^I`/`^B`/`^U` toggles, `|` line breaks and alignment directives; fixed 23.976 clock (D-051) |
| JACOsub | Done, verified | comment commands, frame times through the non-clamping C# conversion, and round trip; fixed 23.976 clock (D-051) |
| SubViewer 1.0 | Done, verified | header directives, hundredths carry, blank-line cue separation and round trip |
| EBU-TT Part 1 | Done for the documented subset | `documentEbuttVersion`, TTML clock/offset/frame times, spans to box/font/italic/bold/underline, cell-grid regions, `{\anX}` mapping, referential style writer; teletext global settings, images, fonts, animation, span timing and deep inheritance are not interpreted (D-052) |
| Scenarist | Done, verified | `hh:mm:ss:ff` cue lines at the C# default 23.976 rate, the C# 24 ms end-time adjustment, blank-line separation and round trip; shape-based detection ordered ahead of the `.txt` readers (D-051) |
| Sony DVD Architect | Done, verified | `SonyDvdArchitect` (`hh:mm:ss:cs` cue pairs, `|` line breaks, continuation lines and round trip) plus the five variants `SonyDvdArchitectExplicitDuration`, `SonyDvdArchitectTabs`, `SonyDvdArchitectWithLineNumbers`, `SonyDvdArchitectLineAndDuration` and `SonyDvdArchitectLineDurationLength`; 29 tests in `sony_dvd_architect.rs` |
| CSV family | Done, verified | `Csv`, `Csv2`, `Csv3`, `Csv4`, `Csv5`, `Csv DaVinci`, `Csv Excel` and `Csv Nuendo` in `crates/subtitle-formats/src/csv_family.rs` (`.csv`, 45 tests); the module header documents the deliberate differences from the C# readers and writers |
| TSV | Done, verified | `Tsv1` and `Tsv2` in `crates/subtitle-formats/src/tsv.rs` (`.tsv`, 16 tests); registered before the chapter text formats so `AudacityLabels` does not claim integer tab-separated rows |
| Chapter text formats | Done, verified | `AudacityLabels` (`.txt`), `FfmpegMetadataChapters` (`.ffmeta`) and `OgmChapters` (`.txt`) in `crates/subtitle-formats/src/chapter_text_formats.rs`, 25 tests |
| Timed Text drafts | Done, verified | 2006-04 and 2006-10 namespaces, `<br>`, italic spans, style references and XML entities; each draft is its own registered identifier and detection shape |
| Matroska chapters | Done, verified | the `Chapters`/`ChapterAtom` document `mkvmerge --chapters` reads and `mkvextract` writes: next-start derived ends, last chapter +4 s, first display title, ignored `ChapterTimeEnd`/UID/language, sequential UIDs and `HH:MM:SS.mmm000000` on write, nested atoms flattened as the C# `ToText` does; bounded XML subset with DTDs refused (D-085) |
| Legacy encodings | Done, verified | `chardetng` + `encoding_rs` detect and decode windows-1251 Cyrillic and windows-1256 Arabic fixtures; UTF-8/UTF-16 BOM paths unchanged |
| Misc Wave 12 formats | Done, verified | `misc_p2_formats` (13 tests): AQTitle, BDN Xml, Bilibili json, Caraoke Xml |
| DVD subtitle family | Done, verified | `dvd_subtitle` (17 tests): DVDSubtitle, DVD Subtitle System, DV Subtitle (the ASCII-to-Serbian-Latin legacy mapping matches the C# reader); `dvd_studio_pro` (11 tests): five DVD Studio Pro text variants |
| Swift text | Done, verified | `swift_text` (21 tests): Swift text, Swift text line#, Swift text line# +dur, Swift Interchange File V2; durations quantized to the declared frame clock, seconds within 0–59, blank line between cue blocks, `# ALIGN`/`# ROW` written separately and paragraphs reset on load |
| Caption and marker formats | Done, verified | `capmaker_captionate` (26 tests): CapMaker Plus binary, Captionate, Captionate MS; `edius_markers` (19 tests): six Edius marker formats; `cheetah` (22 tests): Cheetah Caption and Old (binary), Cheetah Caption ASC (the 200-byte `IsMine` floor asserted against its `EA 22` header) |
| Broadcast caption formats | Done, verified | `maccaption_nci` (24 tests): MacCaption 1.0, NCI Caption (binary read-only), NCI Timed Roll Up Captions; `cavena890` (11 tests): Cavena 890 binary; `dcinema_xml` (28 tests): D-Cinema interop and SMPTE 2007/2010/2014 |
| F4 / ELR / Rhozet / EZTitles | Done, verified | `f4_text` (18 tests): F4 Text, F4 Rich Text Format, F4 Xml (the F4 family stores end times only); `elr_studio` (12 tests): ELR Studio print and ELRStudio Closed Caption (read-only); `rhozet_harmonic` (14 tests): Rhozet Harmonic and Image; `eztitles` (21 tests): EZT XML and EZTitles binary (read-only) |
| DFXP / iTunes / LRC / SoftNi | Done, verified | `dfxp_ismt` (12 tests): DFXP Basic and HBO GO (read-only `.ismt`); `itunes_timed_text` (7 tests); `lrc_variants` (9 tests): LRC Lyrics ms and LRC Lyrics, no end time; `softni` (8 tests): SoftNi sub and SoftNi colon sub |
| TMPGEnc / SMPTE-TT / RTF | Done, verified | `tmpegenc_xml` (8 tests): TMPGEnc VME (`.xsubtitle`); `smpte_tt2052` (6 tests): SMPTE-TT 2052; `rtf_legacy` (10 tests): RTF 1 and RTF 2 |
| Format crate total | Done | 407 unit tests + 11 fixture-parity tests + 2 capability-matrix tests at the wave-7 head; 549 unit + 28 SCC parity + 11 fixture-parity + 2 capability-matrix tests at the Wave 10 head `891d480`; 658 unit + 28 SCC parity + 11 fixture-parity + 2 capability-matrix tests at the Wave 11 integration head `45dcf76`; 975 unit + 28 SCC parity + 11 fixture-parity + 2 capability-matrix = 1016 tests at the Wave 12 integration head `e22c2eb`; **1442 tests at the Wave 14/15 integration head `afaf8fa`** |
| Remaining formats | Done | 418 distinct of the 429 C# identifiers are implemented, so 11 remain; counted from `AUDIT/FORMAT_CAPABILITY_MATRIX.json` (418 rows, 418 distinct identifiers, no duplicates). The 11 are the 8 C# helper/base identifiers (`AribB24Decoder`, `AribB24Tables`, `DCinemaEditRate`, `FormatLanguage`, `SubtitleFormat`, `SubtitleFormatLimits`, `TtmlHeadIndex`, `WebVttAutoCaptionsCleaner`) and 3 formats C# itself leaves out of its registry (`FinalDraftTemplate2`, `Idx`, `Smil30`, implemented in `legacy_misc_formats_e2.rs` but intentionally unregistered); no registered C# format remains (D-016 closed). Wave 16 merged E3b (IaiSub, OpenDVT, Oresme Docx document), U2 (Unknown 48–58), U6 (Unknown 93–99/101), U5 (Unknown 81/83–92), M2 (Grid 608, InqScribe 1.1, nVivo transcript, Otter AI transcription, PE2, Smart Titler, TED Caption 2.0, TSB4, Titra, Wincaps W32 and Zero G), U3 (Unknown 59–69), U4 (Unknown 70–80) and Belle Nuit Subtitler (`.stp`), and added `SamiYouTube` while correcting the `SAMI`, `Netflix IMSC 1.1 Japanese` and `Scenarist Closed Captions` identifiers; pack D (14 formats) was rejected and is not counted as landed. Wave 17 merged named formats A (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant` and read-only `CaptionsInc`), named batch B (`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte`), the read-only binary CANVASs SSTG1 (`.sdb`), the read-only Blu-ray TextST reader (`.m2ts`), Unknown 37–47 (11 writable text formats), the ARIB B-36 reader with its B24 decoder and Unknown 103–108 (6 writable text formats) |
| Parity matrix | Done | 429 identifiers listed; the 418 shipped registrations (394 text, 24 binary; 371 writable, 47 read-only) are also a committed machine-readable matrix (`AUDIT/FORMAT_CAPABILITY_MATRIX.json`) compared field by field with both registries (D-026) |

## Engine

| Area | Status | Evidence and exact limit |
|---|---|---|
| Edit operations | Done, verified | split/merge with proportional and joined spans, casing, ASSA placement; 6 module tests |
| Subtitle comparison | Done, limited | `subtitle-engine::compare` ports the comparison core of C# `CompareAligner`/`CompareViewModel`: unique-text (weight 2) and unique-timing (weight 1) patience anchors through a Fenwick heaviest increasing chain, scored dynamic programming between anchors (250,000-cell cap with a time-overlap fallback), per-cell difference flags, row kinds, sync-point forced pairs, difference counts and C# word statistics; 14 module tests. Limits: no in-cell character highlighting, merge actions, cue-id sync picker or `HH:MM:SS:FF` display-equality mode; an empty side is reported as one-file-only rows instead of the C# early return (CHANGELOG 2026-12-17) |
| Timing and text validation | Done | 51 tests over overlaps, negative, short and long durations, a configurable minimum gap, empty and comment cues, line count and length, reading speed, duplicate text, a literal brace block, a configured threshold in its message, every character counter, and their repairs. All eleven C# strategies are ported by class name, with CJK half/full-width weights, composition counts, Arabic diacritics and the zero-width/BiDi skip list. An ASSA brace block is a comment only when the open document is ASSA/SSA. Spacing is measured against the previous cue in start-time order and the minimum gap defaults to the C# profile's 24 ms (D-053, D-054) |
| Validation desktop surface | Done, limited | the toolbar count and an issue panel whose findings select their row and whose Fix all action repairs them as one undo step; checks use the configured counters and thresholds and are recomputed per render. The preferences panel persists the strategy, CPS, line length, line count, duration bounds and gap, and refuses an out-of-range field by name. The render cost is unmeasured |
| Character-count strategies | Done | `CalcAll`, `CalcNoSpace`, `CalcNoSpaceCpsOnly`, `CalcCjk`, `CalcCjkNoSpace`, both composition variants, both no-space-or-punctuation variants and both Arabic-diacritic variants, stored under their C# class names |
| Sorted-order repair | **Not implemented** | spacing is checked and repaired against the previous cue in start-time order, so an out-of-order document reports and repairs the right pair; a fixer that reorders the document itself and retimes it is unbuilt (D-053). Overlap, duration, gap, line-shape and empty-cue repairs are implemented |

## AI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Provider traits | Done | all eight, dyn-compatible, contract-tested |
| Privacy gate and modes | Done | local-only/cloud-only/hybrid, typed denials; the direct-call bypass is closed in `3fc0851` and approval is bound to the registry adapter |
| Gated invoker | Done, limited | a denial never reaches the provider; the executing adapter is the approved one; 9 tests |
| Router | Done, limited | failure classes and denial walk tested; `call_timeout` bounds negotiation and every provider call with `FailureClass::Timeout`, and retry sleeps use a bounded `[0.5, 1.5] × retry_backoff` jitter. A zero backoff disables the wait. Retry-after is not parsed and the caller still supplies the candidate order |
| OpenAI-compatible adapter | Done for tested paths | translate + generate + stream against a loopback server; TLS via rustls, redirects refused, request/response/SSE caps, incremental UTF-8. No commercial endpoint tested |
| Desktop translation | Done, limited | the AI panel translates the whole document or one selected cue through the invoker, one request per non-empty cue in document order; loopback runs under Local Only and a remote endpoint needs the consent checkbox. Capped at 200 cues of 20,000 characters; one failure applies nothing; a success is one undo step. Edits made during a run win, and a new document or Cancel invalidates the generation. The credential source is either a named environment variable or the OS keyring (D-058 fixed): only the reference is saved, and the value is read when a call is made. Six engine tests and the desktop panel tests run against the crate's loopback server |
| Model lifecycle | Done, limited | durable versioned index, SHA-256 verify, atomic install, resume/pause/cancel, HTTP Range; restart and tamper tests. The downloader now flushes each chunk before counting it (D-031) |
| Local OCR | Done, limited | `ocr-engine` executes the installed Tesseract CLI with a real 5.5.4 integration test. The desktop OCR panel runs it as a background task and inserts one timed cue per recognised line or replaces the selected cue. `media-pipeline::ocr_embedded_subtitles` samples the loaded video at the midpoint of up to 500 eligible cues in document order, recognises each frame and replaces that cue's text while preserving its timing; invalid or out-of-range cues are skipped. The panel exposes it as "Read cues from video", one undo step, bounded at 500 cues and 4,000 characters per cue. A real burn-and-read-back test covers two cues. Wave 6 adds a constant-offset audio sync in the media panel, and Wave 12 adds a bounded keyframe sweep in the media panel. TTS runs a real local espeak-ng (Wave 18), ASR still executes no real local runtime here, and there is no word-level forced alignment (D-017) |
| Local inference (ASR/TTS) | Partial | **TTS runs locally**: `tts-engine` discovers `piper` or `espeak-ng`; Wave 18's real-binary test (`crates/tts-engine/tests/synthesizer_integration.rs`) synthesizes English and Arabic text through espeak-ng 1.52.0 and asserts RIFF/WAVE clips. It passed locally under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, and the hosted `media-ocr` job installs `espeak-ng` and runs `tts-engine` in its strict suite. **ASR runs a real local runtime in an env-gated test**: `asr-engine::WhisperCli` matches `whisper.cpp` v1.9.6 (sidecar `.json`, `-sow`, `transcription[]` offsets; D-104 fixed at `32b75e7`) and `crates/asr-engine/tests/real_whisper_integration.rs` transcribes a committed speech clip with tiny/base models; hosted CI cannot install `whisper-cli`, so its separate `asr-engine` step skips that test loudly while unit/fake tests run. Forced alignment is absent; Arabic quality is measured on 30 FLEURS `ar_eg` clips with whisper.cpp base/tiny at Wave 19 `22fb52f` (normalized WER 44.3316% / 57.0220%, D-025 FIXED). FAST/BALANCED/MAXIMUM remain configuration |
| Cloud inference against a real provider | **Not run** | loopback server only |
| Arabic ASR quality | Done, limited | Wave 19 `22fb52f` measures the Rust `WhisperCli` adapter on 30 FLEURS `ar_eg` clips (341.5 s) with whisper.cpp `1.9.6-dev`: `ggml-base.bin` normalized WER 44.3316% / strict 53.8983% / normalized CER 13.7168%; `ggml-tiny.bin` normalized WER 57.0220% / strict 64.4068% / normalized CER 19.6052%; 30/30 clips each, independently recomputed in Python (`AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`). Two smallest whisper models only, one dialect, 30 of 428 clips; both trail the CrispASR baselines (14.1156% / 19.8980% normalized WER). Hosted CI cannot install `whisper-cli` |
| GPU inference | Blocked | no GPU on the permitted runners |

## Desktop

| Area | Status | Evidence and exact limit |
|---|---|---|
| Framework decision | Done | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers; scroll latency and Slint remain unmeasured (see blockers) |
| Desktop shell | Done, limited | iced app; `app.rs`, `batch.rs`, `burn.rs`, `document.rs`, `main.rs`, `media.rs`, `ocr.rs`, `preferences.rs`, `recent.rs`, `recovery.rs`, `speech.rs`, `translate.rs` and `fsutil.rs`. Opens a file from a dialog, a drop, the environment or the recent list, virtualized grid, text editor, media panel (still preview, waveform, timeline, playback controls), OCR panel, speech (ASR/TTS) panel, AI panel, preferences panel, batch converter panel, timing and text checks, status bar; 268 tests |
| Editing workflows | Done, limited | search next, replace one/all, exact and relative timing, per-row and whole-document shifts, insert/delete/split/merge, undo/redo with a 256-snapshot bound, configurable command shortcuts (ten defaults: new, open, save, save-as, undo, redo, find, batch, preferences, close-panel), drag-and-drop routing, and a checks panel that opens a finding's row; every C# counter and threshold is editable, and the checks panel repairs its findings as one undo step. The batch converter (`batch.rs`, 16 tests) plans and runs a whole batch, refuses collisions and missing inputs, skips existing outputs unless overwrite is enabled, writes atomically and reports one outcome per file plus a total; 268 tests in the desktop suite |
| Media panel | Done, limited | open a video or audio file; `ffprobe` metadata, `ffmpeg` display waveform, still RGBA frame at the seek position or selected cue, cue markers and playhead on a canvas timeline, and a slider. Exports a hard-subtitled copy through ffmpeg's real `subtitles` filter from a private temporary workspace; the source is never replaced. "Sync from audio" scores every constant shift from -30 s to +30 s against the decoded waveform, shows coverage, baseline and margin, and applies the chosen offset through one undo snapshot or none for zero. "Measure drift" searches the early and late cue halves independently and suggests a linear correction between their anchors only when it clearly beats that constant shift, showing linear coverage, constant coverage and the improvement; "Correct drift" applies `Document::shift_drift` in one undo step, interpolating between the anchors and clamping outside them. A timing-change fingerprint refuses a stale result, and a new document or media file cancels the run. Analysis, extraction and export run as iced tasks with generation guards. The keyframe sweep (Propose / Accept / Dismiss) takes the listed keyframe positions through `sweep_keyframe_times` with `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500`, proposes ascending cue starts, accepts them as empty-text cues in one undo step, refuses a sweep from media that changed or closed, and extracts no frame. There is a playback transport: `MediaPlayback` opens `media_pipeline::PlaybackEngine` with the default sink and the panel's play/pause, stop and seek controls drive it; audio goes to a discovered `aplay`/`paplay`/`pw-play` process or a null sink, so audible output on a real device is unverified. Sync and drift are global aids, not word-level alignment (D-018) |
| Save/load | Done | format chosen by detected identity; Save-As by extension; shared-extension collision and MPlayer2 regression tested |
| Recovery | Done, limited | dirty documents snapshot in their own format once per 5 s interval, with a JSON sidecar naming the source and format; stale payloads are replaced, saved/opened documents drop their snapshot, and a corrupt sidecar or missing payload is skipped. Non-UTF-8 source paths restore as unnamed documents, and the directory is not encrypted beyond the user's config-directory permissions |
| Recent files | Done, limited | bounded and de-duplicated, persisted beside the recovery store, tolerant of a corrupt cache, with a clear action and missing-file pruning |
| Screens | Partial | main editor, media panel (still preview, waveform, timeline, playback controls, keyframe sweep, sync/drift, hard-subtitle export), OCR panel, speech (ASR/TTS) panel, AI panel, preferences panel, batch converter panel, recent strip and recovery actions; no keyboard-only accessibility audit has been run |
| Preferences | Done, limited | `preferences.json` holds the theme, autosave interval, ten command bindings (new, open, save, save-as, undo, redo, find, batch `Cmd/Ctrl+B`, preferences `Alt+P`, close-panel `Cmd/Ctrl+W`), batch defaults (output directory, target, overwrite) and the AI endpoint, model, token variable name, source/target languages and consent flag. The whole panel is validated before an atomic write: each binding is one letter or digit plus Cmd/Ctrl or Alt, no two actions may share one, and the interval is 10–3600 seconds. Load repairs unknown actions, invalid specs and out-of-range intervals and clears an invalid AI endpoint; Restore defaults rewrites the file and the live theme. The validation counting strategy, CPS, line-length, line-count, duration bounds and gap are editable, validated and persisted |
| Arabic RTL | Partial | RTL layout wiring is merged (`crates/ui-components/src/rtl.rs`: `logical_index_at`, `aligns_right`, `row_order`, `TextDirection`, `is_dismiss_key`); the desktop follows the persisted language direction for window/row ordering and control alignment, and a bare `Escape` dismisses the topmost panel. Both catalogues carry 537 message IDs per language. Arabic rows render in the 1,000-row screenshot and CI smoke test, and Arabic text round-trips through the translation panel; no keyboard-only accessibility audit has been run |
| Branding | Done | icon/wordmark sources, exports, raw RGBA window icon, `assets/branding/BRAND.md` |

## Media, OCR, TTS

| Area | Status | Evidence and exact limit |
|---|---|---|
| Waveform / still frame / timeline | Done, limited | `audio-engine` decodes an 8 kHz mono peak waveform through ffmpeg, capped at twelve hours, and resamples to display columns. `video-engine` probes the first video stream, extracts a raw RGBA still through ffmpeg at a supplied timestamp, lists the video's keyframe positions, capped at 32 MiB for the still, and burns a subtitle through libass into a new file. `tracks::sweep_keyframe_times` with `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500` proposes bounded cue starts from listed keyframes (malformed times skipped, unusable bounds returned as typed errors, no frame extracted), and the desktop accepts them as one undo step. The desktop draws the waveform, still, timeline and cue starts. The playback transport and panel controls are wired (`0f515f0`); audible output on real hardware is unverified (D-018) |
| Constant-offset sync | Done, limited | `audio_engine::detect_sync_offset` / `_cancellable` decode through the same bounded waveform path; `analyze_sync_waveform` / `_cancellable` reuse a waveform the caller already holds. Each scores every shift from -30 s to +30 s in waveform-bucket steps against an adaptive speech mask (P5 floor, P99 signal level, 150 ms gap closing, 50 ms minimum run) and returns coverage, baseline, margin, compared/ignored cues, speech duration, analysed duration and truncation. The ffmpeg decoder produces 10 ms buckets; a caller-built waveform uses its own width, floored at 1 ms and capped at 5,000,000 buckets. Typed errors refuse no audio, no contrast, too few timed cues, too few cues overlapping the audio, less than five seconds of cue time, a margin below 0.10 over the best shift more than 500 ms away (capped at the attainable difference for long cues), less than 0.03 lift over the range average, no unique peak or cancellation; at most 5,000 cues are compared. The desktop applies a nonzero result as one undo step. It does not correct drift, retime individual cues or produce word timings; `align_to_audio` remains a stub |
| Linear drift correction | Done, limited | `audio_engine::detect_drift` / `_cancellable` and `analyze_drift_waveform` / `_cancellable` split the scored cues by cue time at their midpoint and search each half independently for its own best shift (within -30 s to +30 s), using the same waveform validation, speech mask and guard/lift rules as constant-offset sync. Both halves need at least two cues and five seconds of cue time; the result is refused unless both halves show a clear peak, the anchor drift is at least 100 ms, and linear coverage beats the best constant shift by at least 2% of compared cue time. `DriftAnalysis::offset_at_ms` and `offsets_for_span` interpolate linearly between the weighted anchor midpoints and clamp outside them. Errors: `InsufficientDriftEvidence`, `NoClearDrift`, plus the shared typed refusals and cancellation. The desktop "Measure drift" action runs on the blocking pool with generation and timing fingerprints; "Correct drift" applies `Document::shift_drift` as one all-or-nothing undo step. 8 drift tests in `sync.rs`, 2 document tests and 7 desktop wiring tests; a real ffmpeg-decoded WAV with early and late tone bursts verifies the linear correction. It corrects a linear model only; no forced alignment or word timings |
| OCR | Done, limited | `ocr-engine` runs the installed Tesseract CLI over stdin, validates language codes, caps input/output/stderr, kills the child after a deadline, and parses TSV word rows into line-level regions. A real 5.5.4 test recognises `SUBTITLERUST OCR`. The desktop panel previews the text and inserts sequential cues from an entered start and per-line duration, or replaces the selected cue; insertion is one undo step and is bounded at 500 lines. The embedded-subtitle pass samples the midpoint of up to 500 eligible cues in document order from the loaded video, replaces only their text, skips invalid or out-of-range cues, caps the document at 500 cues and 4,000 characters per cue, and writes all-or-nothing under cancellation. Empty reads clear the cue and are counted; no time is estimated from the image (D-017) |
| TTS | Done, limited | `tts-engine::tts::Synthesizer` discovers `piper` (preferred) or `espeak-ng` from `SUBTITLE_RUST_PIPER`/`SUBTITLE_RUST_ESPEAK` or `PATH`, validates inputs and output paths, bounds the run with a timeout and writes WAV through the child's argument shape. The desktop speech panel calls it in a background task (`apps/desktop/src/speech.rs` `synthesize`). Wave 18 adds the first real-engine proof: `crates/tts-engine/tests/synthesizer_integration.rs` ran under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` against espeak-ng 1.52.0, writing valid RIFF/WAVE clips for English and Arabic text, and the hosted `media-ocr` job installs `espeak-ng` and includes `tts-engine` in its strict run. Limits: the piper path and voice/model selection are not exercised with a real piper install; other TTS providers listed in the matrix are unimplemented |
| Translation | Partial | the provider mapping covers 32 entries; the desktop AI panel executes the OpenAI-compatible path through the gate. No other provider is wired to the editor |

## Security

| Area | Status | Evidence and exact limit |
|---|---|---|
| Dependency advisories | Done, with warnings | cargo audit reports no vulnerability. `ttf-parser 0.25.1` is unmaintained and `lru 0.16.4` is unsound only through the optional wgpu renderer branch, which this build does not enable (D-030, D-055) |
| Licence compliance | Done | local and hosted cargo-deny pass with the documented flag deviation |
| Secret scanning | Done for this tree | hosted gitleaks green on `6ad321a`, `4b18d7e`, and the gitleaks jobs of `49136663258`, `49128049884`, `49078119911`, `49076326194` and `49074299908`. Local `gitleaks git --log-opts=HEAD` reports 0 findings in 198 commits at `3878499` and 199 commits at `ca72dcc`; a tracked-tree export scan also reports 0 findings. A scan of every local ref reports 21 matches only in `upstream/*` refs; a working-directory scan reports 15 only in the ignored `src/` C# checkout (D-015) |
| Upstream credential | Blocked | the upstream owner must rotate/revoke the published key; this repository cannot remove it from upstream history |
| Input policy | Done | `clippy.toml` disallows unbounded `fs::read`/`read_to_string`; the store and desktop read capped |
| Transport policy | Done for tested paths | TLS, no redirects, size caps, typed errors; external HTTPS download and Range resume proven against a public `raw.githubusercontent.com` fixture through the opt-in test at `5a1e738` (D-028), default suite stays offline |
| Release signing | **Not started** | no signed installers or update channel |
| External quality check | Failed / unverified | SonarCloud's check is `cancelled` with "last analysis has failed"; its issues API shows 0 open issues on PR #4. No token is available to inspect the quality gate. It is not one of the required gates and is not reported as green |

## Branding, docs, packaging

| Area | Status | Evidence and exact limit |
|---|---|---|
| README | Done | product name, real counts, screenshot, honest gap list |
| Brand identity | Done | `assets/branding/` with sources, exports and guide |
| Release archives | Done for dry run | Linux x86_64, Windows x86_64, macOS arm64 and macOS x64 archives contain both binaries, README and LICENSE; 28 per-package CycloneDX SBOMs; Release `49141670561` at `0a9bfe2`, with `49139968959`, `49136674811`, `49128087404` and earlier runs as proof |
| Release publication | **Not verified** | the `release` job is tag-gated and was skipped on every dispatch; no GitHub Release, `SHA256SUMS` manifest or provenance attestation exists |
| Installers | **Not started** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm |
| Benchmarks | Done, limited | `scripts/benchmark_cli.py` (stdlib-only) and `AUDIT/BENCHMARK_RESULTS.md` record measured `info` and `convert` runs at 100/1,000/10,000 cues (5 runs each) on commit `37675b2`: wall-clock seconds and per-child peak RSS for the debug CLI. No Criterion benches, no regression threshold, and no edit/repair/lint command benchmark (none exists in the CLI) |
| User guide | Done | `docs/USER_GUIDE.md`: desktop workflow, side panels (media, OCR, AI, batch), preferences and on-disk files, localization/RTL, default shortcuts, CLI commands, supported-format counts and troubleshooting |
