# Final Engineering Report

> **Historical report (2026-12-13, `engineering/completion-wave-2`).** This
> snapshot predates Waves 3–18. Current verified state lives in
> `AUDIT/CURRENT_STATE.md` (Wave 18 section), `AUDIT/IMPLEMENTATION_STATUS.md`
> and `AUDIT/RELEASE_READINESS.md`; where this page disagrees with them, they
> are authoritative (418 of 429 format identifiers, real espeak-ng TTS and
> whisper.cpp v1.9.6 ASR verification, desktop playback transport wiring). A
> later test-only head `d32898f` fixes a Windows parallel-test temp-name
> collision exposed by hosted run `51430781003`; latest CI status is in
> `AUDIT/CURRENT_STATE.md`.

Project: **ZeidexSoft Subtitle Edit — Rust Edition**
Repository: <https://github.com/zeiad6/subtitleedit-rust>
Pull request: [#4](https://github.com/zeiad6/subtitleedit-rust/pull/4)
Branch: `engineering/completion-wave-2`
Code head at verification: `fdf512c`
Base: `main` at `3fc0851`
Date: 2026-12-13 UTC
Integration authority: the OpenCode integration agent. Kimi K3.1 Pro was
unavailable; two delegated independent reviews produced no report (one
exhausted its model quota, the other hit a provider usage limit). That review
is **BLOCKED**, not passed.

> **Wave 3 addendum (2026-12-13, later).** This report is the record at code
> head `1add578`. After it, four more formats (SAMI, TTML 1.0, RealText,
> SubViewer 2.0), legacy code-page detection, desktop file-dialog coverage and
> a detection/parser/writer fuzz target landed. The fuzzer then found an ASS
> panic, fixed at `99fa9e2`; `805edb2` added format detection to the target,
> `53fbc87` locked its dependency resolution, `fdf18bc` stopped the TTML writer
> from replacing the document language with English, `286e0c3` made untagged
> cues inherit the root language, and `e9421d7` probes detection under every
> registered extension. The workspace now has **355 tests**, twelve format
> families covering fourteen of the 429 C# identifiers (**415 remain**), and
> 1,891 desktop lines with 21 tests. At `8731d19`, CI `49068426999` is 11/11,
> Security `49068433206` is 5/5, Fuzz `49068429140` passes both targets, and
> Release `49068436201` builds four targets plus SBOMs; `CURRENT_STATE.md` and
> `DEFECT_REGISTER.md` carry the record. The current gate set also builds
> documentation with warnings denied (`cargo doc`), after that gate exposed an
> unescaped generic at `8731d19`.
> Counts below describe the `1add578` snapshot and must not be quoted as
> current.

> **Wave 4 addendum (2026-12-13, later still).** EBU-TT-D landed at `45ca6d6`
> as the thirteenth family and fifteenth C# identifier, with 11 module tests
> and the original `EbuTtDTest` external sample as a committed parity fixture.
> The format crate now has 104 unit and 10 parity tests, and the workspace 367
> tests. Two implementation-review defects were fixed before the hosted run: a
> multibyte colour value could split a UTF-8 boundary, and a real space between
> two spans was dropped. Detection follows the C# markers and excludes EBU-TT
> Part 1 and Netflix IMSC 1.1 Japanese. **414 of the 429 identifiers remain.**
> The gate and hosted-run record at this head is `CURRENT_STATE.md`.
>
> **Wave 4 addendum, part two (2026-12-13).** Avid STL landed at `851aeed` as
> the fourteenth family and sixteenth identifier: a binary reader/writer with a
> 1,024-byte header, 128-byte TTI blocks and Windows-1252 text, plus the
> `BinarySubtitleFormat` registry the desktop now uses for `.stl`. At that head,
> CI `49076318065` is 11/11, Security `49076326194` is 5/5, Fuzz `49076328565`
> passes both targets, and Release `49076331172` builds four targets plus SBOMs.
> Scenarist Closed Captions landed at `174372a` as the fifteenth family and
> seventeenth identifier: a pop-on CEA-608 reader/writer with the C# timing
> model, PAC tables, extended character sets and transliteration. At that head,
> CI `49078111808` is 11/11, Security `49078119911` is 5/5, Fuzz `49078122366`
> passes both targets, and Release `49078124977` builds four targets plus SBOMs.
> The format crate now has **130 unit and 10 parity tests**, and the workspace
> **395 tests**. **412 of the 429 identifiers remain.** SCC documentably does
> not assemble roll-up captions, discard 608 colour/italic/alignment markup it
> cannot represent, or apply drop-frame label arithmetic; the writer emits
> pop-on captions only. Avid STL refuses overlong or non-CP1252 text instead of
> truncating it.
>
> **Wave 4 addendum, part three (2026-12-13).** EBU STL landed at `e9ff353` as
> the sixteenth family and eighteenth identifier: a GSI/TTI binary reader/writer
> with ISO 6937 combining accents, the ISO 8859-5/-6/-7/-8 tables, open-subtitle
> tags, teletext colours, header preservation and frame conversion. Two writer
> corrections follow at `40532a3` and `159842a`, and a comment-only commit at
> `32cc053` separates shared limits from the port's divergences. At `32cc053`,
> CI `49083172507` is 11/11, Security `49083174937` is 5/5, Fuzz `49083177610`
> passes both targets, and Release `49083180378` builds four targets plus SBOMs.
> The format crate now has **157 unit and 10 parity tests**, and the workspace
> **423 tests**. **411 of the 429 identifiers remain.** The writer refuses text a
> character table cannot represent, does not implement the Chinese 16-bit
> Unicode headers, never splits an accent across TTI blocks, and refuses a cue
> that rounds past 99:59:59; D-047 records the differences, and the Đ/Ð code,
> open-subtitle colour tags and en dash readback are shared limits.
>
> **Wave 5 addendum (2026-12-13).** Adobe Encore landed at `2197c00` as the
> seventeenth family and identifiers nineteen through twenty-four: one module
> for the six line layouts, with a 23.976 fps frame clock and the writer's
> carry into the next second, the NTSC semicolon clock, `@Italic@` restoration,
> `//` and carriage-return line breaks, the SON/RTF/Pinnacle/UnknownSubtitle66
> detection exclusions, and a desktop `.txt` Save-As round trip. At `2197c00`,
> CI `49085653022` is 11/11, Security `49085718915` is 5/5, Fuzz `49085718211`
> passes both targets, and Release `49085718407` builds four targets plus SBOMs.
> The format crate now has **174 unit and 10 parity tests**, and the workspace
> **441 tests**. **405 of the 429 identifiers remain.** `LineTabNewLine` keeps
> the author's line breaks instead of rebalancing through editor settings, and
> italic repair closes a dangling tag rather than running the full C# repair;
> D-048 records these limits. Counts below describe the `1add578` snapshot and
> must not be quoted as current.
>
> **Wave 6 addendum (2026-12-13, latest).** Five more format families landed at
> `577f5b5`: Avid Caption and Drop Frame, Spruce and Spruce With Space,
> SubViewer 1.0, JACOsub and EBU-TT Part 1. The registry now asks the
> frame-based families before TMPlayer, and generic TTML rejects the EBU-TT
> marker. The desktop shell gained recent files, autosave/recovery in the
> document's own format, command-key shortcuts, and a fix for `insert_after`
> panicking on an empty document, at `aec6987`. The format crate has **202 unit
> and 10 parity tests**; the desktop suite **48 tests**; the workspace **492
> tests**. **398 of the 429 identifiers remain.** Hosted runs on `aec6987`:
> CI [`49102082233`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49102082233)
> 11/11, Security
> [`49122999067`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49122999067)
> 5/5, Fuzz
> [`49123024289`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49123024289)
> both targets, Release
> [`49123039443`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49123039443)
> four builds plus SBOMs with `release` skipped. D-051 records the fixed
> 23.976 clock and label-only drop frame; D-052 records the EBU-TT subset.
> There is still no local inference, media panel, installer, signed artifact
> or tag-published release, and Windows/macOS runtime remains NOT VERIFIED.
>
> **Wave 7 addendum (2026-12-13, latest).** `subtitle-engine` gained timing and
> text validation at `0739b91`: overlaps, negative, short and long durations, a
> configurable minimum gap, empty cues, line count and length, reading speed and
> repeated visible text, counted in grapheme clusters after SSA and HTML tags,
> with 15 tests; `ff7d84c` keeps a literal `{hello}` as text while an
> override-only cue is still empty. The desktop reports the finding count and a
> panel whose findings select their cue, at `09d406d`, with three more desktop
> tests. The workspace is **510 tests** over 55 result lines; the desktop suite
> is **51** and the engine **21**. Hosted on the fix head `ff7d84c`: CI
> [`49128017078`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128017078)
> 11/11, Security
> [`49128049884`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128049884)
> 5/5, Fuzz
> [`49128072783`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128072783)
> both targets, and Release
> [`49128087404`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128087404)
> four builds plus SBOMs with `release` skipped. The default `CalcAll` count,
> document-order spacing, a 0 ms default gap where the C# profile uses 24 ms,
> fixed thresholds, no source-format tracking for ASSA brace comments and the
> missing auto-fix are D-053 and D-054. There is still no local
> inference, media panel, installer, signed artifact or tag-published release,
> and Windows/macOS runtime remains NOT VERIFIED.

> **Wave 8 addendum (2026-12-13).** The media/OCR/format wave adds
> ffmpeg waveform and still-frame preview (`293b3b4`), a real local Tesseract
> adapter with a committed-PNG integration test (`bf56007`), and Scenarist,
> Sony DVD Architect and both early Timed Text drafts (`9672464`). The
> workspace is **572 tests** over 56 result lines; the desktop suite is **63**
> and the format crate **223 unit + 10 fixture-parity** tests. Twenty-five
> families cover 35 of the 429 C# identifiers, so 394 remain. Local gates at
> `9672464` pass; CI `49136578242`, Security `49136663258`, Fuzz
> `49136669136` and Release `49136674811` all pass at `e11e96b`. The end-to-end
> media test
> found and fixed D-056: a 320x240 RGBA frame is 307,200 bytes, above the
> 256 KiB text cap, so frame extraction now has its own 32 MiB stdout budget.
> There is still no media playback, audio output or burn-in, no desktop OCR
> surface, no local ASR/TTS runtime, no installer, no signed artifact and no
> tag-published release. Windows/macOS runtime remains NOT VERIFIED.

> **Wave 9 addendum (2026-12-13).** The batch CLI wave replaces the
> formats-only binary with a real converter and inspector (`347c765`).
> `convert` handles one input or a batch through the same registries as the
> desktop, including binary Avid and EBU STL input and output; it plans the
> batch before writing, rejects collisions and output-extension mismatches,
> writes atomically, refuses to overwrite without `--force`, and keeps good
> outputs when another input fails. `info` reports the detected format, cue and
> comment counts, time range, span and encoding. `formats` now includes the
> binary readers. The workspace is **588 tests** over 59 result lines, with 16
> CLI tests. All seven local gates pass at `347c765`; the hosted set recorded
> in `CURRENT_STATE.md` for `e11e96b` predates this head. No editing, timing or
> AI subcommands exist, and the previously listed blockers are unchanged.

> **Wave 10 addendum (2026-12-13).** The desktop OCR wave wires the
> real Tesseract adapter to an editor panel (`b42db98`). An image picker and a
> language field start a background recognition run; the panel previews the
> recognised text and inserts one cue per line from an entered start and
> per-line duration, as one undo step, or replaces the selected cue. A stale
> run cannot overwrite a newer image, and text is bounded at 500 lines,
> 2,000 characters per line, 4,000 preview characters and 4,000 characters on
> replacement. Thirteen tests include a real Tesseract 5.5.4 run over the
> committed PNG. The workspace is **601 tests** over 59 result lines; the
> desktop suite is **76** and the desktop source **5,817 lines**. All seven local
> gates pass at `b42db98`; CI `49139879293`, Security `49139951315`, Fuzz
> `49139957744` and Release `49139968959` are green at `811a75e`, before this
> slice, and the runs for the OCR head are recorded when complete. OCR still
> samples no video frames and assigns no times from the picture; there is no local ASR/TTS runtime, media
> playback, installer, signed artifact or tag-published release. Windows and
> macOS runtime behaviour remains NOT VERIFIED.

> **Wave 12 addendum (2026-12-13).** `6dcf5de` adds the desktop AI
> panel. It translates the whole document or the selected cue through the
> existing OpenAI-compatible adapter and the privacy-gated invoker, never by
> calling the provider directly. A loopback endpoint runs under Local Only; a
> remote endpoint needs the translation category opt-in and the panel's
> explicit consent checkbox. A run sends one request per non-empty cue in
> document order, is capped at 200 cues of 20,000 characters, and applies
> nothing unless every cue succeeds; a success replaces the texts as one undo
> step. A cue edited while the run is in flight keeps the user's text, and a new
> document, a restored draft or Cancel invalidates the generation, with Cancel
> also setting a stop flag checked before the next provider call. The endpoint,
> model, token variable *name*, languages and consent persist; the token value
> is read from that environment variable per call and never stored (keyring
> storage is D-058). The same commit fixes the release-only build failure at
> `cd19f99`: the shortcut subscription captured `preferences` inside
> `filter_map`, which iced's zero-sized-closure check rejects in release
> codegen, so CI `49144055728` and Release `49144093279` failed while debug
> tests passed (D-057). The workspace is **639 tests** over 59 result lines; the
> desktop suite is **112** and the desktop source **8,532 lines**. All seven
> local gates and the release build pass at `6dcf5de`. There is still no media
> playback or audio output, no local ASR/TTS runtime, no installer, signed
> artifact or tag-published release, and Windows/macOS runtime remains NOT
> VERIFIED.

> **Wave 14 addendum (2026-12-13, current).** The validation-repair wave
> adds `subtitle-engine::repair`, which answers the findings the validator
> reports by porting the C# fix-common-errors rules the checks are named after:
> negative display times, overlapping display times, short display times
> including the reading-speed case, long display times, short gaps against the
> configured minimum, empty lines at the top or bottom of a cue, doubled line
> breaks inside one, and cues whose visible text is empty. A repair no
> neighbouring cue leaves room for is reported unfixed with its reason instead
> of forced, so a document that cannot be repaired says which findings stayed.
> The line-shape repair is this port's own: the longest line is split at the
> space nearest its middle, surplus lines are merged onto the last kept one, and
> a tagged cue is left alone rather than losing its styling, because the C#
> `AutoBreakLine` needs a language for dialog detection and was not ported. The
> desktop's checks panel gains a **Fix all** action that repairs the document
> against the same rules the panel reports, recomputes the checks, renumbers
> after an empty cue is removed, and names the outcome in the status line;
> `Document::repair_issues` snapshots before it writes, so one undo restores the
> whole result. The workspace is **678 tests** over 59 result lines; the engine
> suite is **49** and the desktop suite **120** over **9,328 lines**. All seven
> local gates and the desktop release build pass at `fdf512c`. Sorted-order
> spacing, the C# profile's 24 ms default gap and a measured validation render
> cost remain open (D-053). There is still no media playback or audio output, no
> local ASR/TTS runtime, no installer, signed artifact or tag-published release,
> and Windows/macOS runtime remains NOT VERIFIED.

> **Wave 13 addendum (2026-12-13).** The validation/router wave ports
> all eleven C# `TextLengthCalculator` strategies into `subtitle-engine` under
> their C# class names, including the CJK half/full-width weights, composition
> counts, Arabic-diacritic filters and the shared zero-width/BiDi skip list.
> The desktop preferences panel persists and strictly validates the strategy,
> CPS, line length, line count, duration bounds and gap; Save refuses a bad
> field by name, and live checks use the saved rules. An ASSA/SSA source now
> ignores brace comments while other formats keep them as text (D-054 fixed).
> The router enforces `call_timeout` on negotiation and every provider call,
> maps a stall to `FailureClass::Timeout`, and uses bounded
> `[0.5, 1.5] × retry_backoff` jitter, with zero disabling the wait. The
> workspace is **653 tests** over 59 result lines; the desktop suite is **116**
> and the desktop source **9,115 lines**. All seven local gates and the desktop
> release build pass at `78794eb`. Hosted at this head: CI
> [`49153219352`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153219352)
> 11/11, Fuzz
> [`49153295310`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153295310)
> both targets, and Release
> [`49153295890`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153295890)
> four builds plus SBOM with `release` skipped, and Security
> [`49153293097`](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49153293097)
> 5/5. `6dcf5de` retains the previous green set. Auto-fix, sorted-order spacing, the C# profile's 24 ms default
> gap and a measured validation render cost remain open (D-053). There is still
> no media playback or audio output, no local ASR/TTS runtime, no installer,
> signed artifact or tag-published release, and Windows/macOS runtime remains
> NOT VERIFIED.

## 1. What this report covers

This is an engineering continuation, not a greenfield rewrite. It starts from
the existing Rust workspace, keeps the original C# tree under `src/` as a
read-only reference, and reports only what was executed or measured. The
product is **not finished**: at the `1add578` snapshot described below eight of
the 429 subtitle formats had real readers/writers, and the addenda above bring
that to twenty-five families covering thirty-five identifiers. The desktop shell
supports the core editing workflow, a still-frame media panel and waveform, an
OCR panel and a privacy-gated AI translation panel, but not playback; local
ASR/TTS inference is not wired, and no installer or signed release exists.
Those gaps are listed below rather than hidden.

## 2. Verified outcomes

| Outcome | Status | Evidence |
|---|---|---|
| Workspace compiles | PASS | Local `cargo check --workspace --all-targets --locked`; hosted CI `49062984208` check jobs on Ubuntu, Windows and macOS |
| Formatting and lint | PASS | Local fmt and clippy with `-D warnings`; hosted fmt/clippy jobs |
| Tests | PASS | **314 tests**, 0 failed, local `cargo test --workspace --locked`; hosted test jobs on three operating systems |
| Dependency audit | PASS with allowed warning | `cargo audit --file Cargo.lock`; no vulnerability, one unmaintained `ttf-parser` warning with no fixed release |
| Licence/dependency policy | PASS | `cargo deny check` local and hosted; `advisories ok, bans ok, licenses ok, sources ok` |
| Secret scan | PASS for this repository | Hosted gitleaks green; local scan across the local refs found no leaks |
| Hosted CI | PASS | CI `49062984208` on `1add578`: 11/11 jobs |
| Hosted Security | PASS | Security `49061749269` on `4b18d7e`: 5/5 jobs (gitleaks, audit, deny, CodeQL, SBOM); earlier `49058762052` on `6ad321a` was also 5/5 |
| Hosted Release dry run | PASS for builds/SBOM | Release `49061756112` on `4b18d7e`: four target builds and SBOM green; `release` skipped as tagless |
| Hosted fuzz smoke | PASS | Fuzz `49062981219` on `1add578`: `fuzz-smoke` green, the first run that built and executed the target |
| Tag-gated publication | NOT VERIFIED | The `release` job has never run; no `SHA256SUMS` or provenance attestation |
| SonarCloud external check | FAIL / UNVERIFIED | Check is `cancelled` with "last analysis has failed"; issues API shows 0 open issues on PR #4; no token to inspect the gate |
| Independent review | BLOCKED | No report produced |
| Installers/signing | NOT IMPLEMENTED | No MSI/MSIX, dmg/pkg, AppImage/deb/rpm, or signed artifacts |
| Local AI / media / OCR / TTS | NOT IMPLEMENTED | Design and provider contracts only; no runtime executes |

## 3. Architecture and implementation changes in this wave

### Cloud transport and model lifecycle

- TLS through rustls; redirects refused; request capped at 4 MiB, response at
  8 MiB, SSE buffer at 1 MiB; incremental UTF-8 decoding so split multibyte
  characters survive.
- Durable versioned model index written with fsync and atomic rename; reload,
  verification, rollback and removal; path traversal and tamper defences.
- Downloader: bounded channel, 60 s stall timeout, HTTP Range resume, pause and
  cancel, and a per-chunk flush before progress is counted. The last item fixed
  a real corruption window: tokio's `write_all` could complete before the
  blocking write landed, leaving progress one chunk ahead of the partial file
  and making a resumed range duplicate bytes.

### Subtitle formats

Eight real implementations: SubRip (`.srt`), WebVTT (`.vtt`), SubStation
Alpha (`.ass`/`.ssa`), YouTube SBV (`.sbv`), MicroDVD (`.sub`), MPlayer2
(`.sub`/`.txt`), TMPlayer (`.txt`) and LRC (`.lrc`). Each has parsing,
serialization, detection and fixture round-trip coverage. The format crate has
55 unit tests and 7 parity tests.

Hostile-input hardening: checked arithmetic and supported-time ceilings in
LRC/TMPlayer/SBV, non-finite LRC offsets rejected, and the MPlayer2 one-cue
blank-line defect fixed. LRC parsing was split into line/timing helpers with no
behaviour change.

### Desktop editor

The iced shell is 1,859 lines across `app.rs`, `document.rs` and `main.rs`, with
20 tests. It opens a file from a native dialog or `SUBTITLE_RUST_OPEN_FILE`,
shows a virtualized grid, edits text, searches and replaces, sets exact timing,
shifts one row or the whole document, inserts, deletes, splits, merges, and
undoes/redoes with a 256-snapshot bound. Save-As resolves the writer by
extension, and shared `.sub`/`.txt` extensions keep the document's own format.

The update loop and LRC parser were also split into focused methods to clear
the two cognitive-complexity annotations from SonarCloud. The code change is
covered by the existing tests; the external quality gate itself remains red and
is not claimed as passing.

### Branding and packaging

Original SVG icon and wordmark sources, PNG exports, a verified 64×64 RGBA
icon embedded in the window, and `assets/branding/BRAND.md`. The Release
workflow builds both binaries for Linux x86_64, Windows x86_64, macOS arm64 and
macOS x64; stages README, LICENSE, per-package CycloneDX SBOMs; and gates
publication on a version tag.

## 4. Defects found and corrected

The full evidence is in `DEFECT_REGISTER.md`. The critical/high items closed in
this continuation:

| ID | Defect | Fix | Regression evidence |
|---|---|---|---|
| D-001 | Provider adapter publicly constructible, bypassing the privacy gate | Adapter crate-private, exposed only through `registry_entry` | Bypass tests pass |
| D-002 | Approval bound to a caller closure, not the executing provider | Registry entry bound to the approval | 9 invoker tests |
| D-003 | Unknown/localhost endpoints classified as local without verification | Strict address classification | Classifier tests |
| D-004 | Redirects followed without a second gate decision; no TLS backend | Redirects refused; rustls enabled | Redirect target never contacted |
| D-005 | Unbounded request/response/SSE bodies | 4/8/1 MiB caps | Oversized-input tests |
| D-006 | Lossy per-chunk UTF-8 corrupted split characters | Incremental `Utf8StreamDecoder` | Split-Arabic and malformed-UTF-8 tests |
| D-007 | Model index lived only in memory | Versioned durable index, fsync + rename | Restart/corruption/tamper tests |
| D-008 | Unbounded download channel; cancel could not wake a stalled read | Bounded channel and 60 s timeout | Downloader tests |
| D-009 | Model paths could escape the store | Validated id/version paths | Traversal tests |
| D-010 | Save-As ignored the chosen extension | Write by extension, then commit path/format | WebVTT, `.ssa`, unknown, extensionless tests |
| D-011 | Shared `.sub`/`.txt` formats written as the wrong format | Writer identity is name + extension | MPlayer2 and TMPlayer tests |
| D-012 | One-cue MPlayer2 file never detected | Blank lines skipped | Desktop integration test |
| D-013 | Unbounded undo stack, no-op snapshots | 256-snapshot cap and no-op guard | Bounded-stack test |
| D-027 | Unbounded integer arithmetic and `NaN` offsets in new parsers | Checked arithmetic and supported-time ceiling | Overflow/NaN tests |
| D-029 | CLI advertised unimplemented commands and a dead flag | Help/docs reduced to implemented behaviour | CLI tests |
| D-031 | Downloader counted a buffered chunk before it reached the file | Flush each chunk before counting | Hosted CI failed before, passed after; 300 local pause/resume runs |
| D-034 | No merge or whole-document retiming in the desktop | Tested document operations and toolbar controls | 20-test desktop suite |

D-035 and D-036 are also fixed. The fuzz smoke step previously ended in
`|| true`, so a crash, build failure or timeout counted as success. `1978dae`
removed that cover, and `cfb745a` lets libFuzzer stop itself with
`-max_total_time=150`, so a build error cannot masquerade as a successful
time-bounded run. Removing the cover exposed D-036: the job installed stable
Rust while `cargo-fuzz` needs nightly, and `rust-toolchain.toml` overrode the
nightly the action installed (`49062492843` still failed). `9e442b7` sets
`RUSTUP_TOOLCHAIN=nightly-2026-12-11` at job level, which wins over the file.

Fuzz `49062619778` then built and executed the target for the first time, and
it immediately exposed D-037: the target asserted a Display round-trip for
every finite f64, but the printed hour field is bounded, so a negative value
cannot round-trip. `1add578` narrows the assertion to
`0..=MAX_TIME_CODE_TOTAL_MILLIS`, requires only that formatting does not panic
outside that range, and adds a core test at both boundaries. This was a defect
in the test contract, not a parser crash. Fuzz `49062981219` passed on
`1add578`: the first hosted run that built, executed and completed the target.

D-014 (stale counts) is fixed. D-015's scope was corrected: the Google Lens
credential belongs to the upstream C# repository's history and the ignored
local `src/` tree, not this repository's tracked history; it remains BLOCKED
until the upstream owner rotates it. D-020 and D-021 are fixed by the hosted
Security and Release runs. D-032 (SonarCloud complexity) is fixed in code but
the external gate is not verified green. D-033 (tag publication) is NOT
VERIFIED. D-030 (`ttf-parser` unmaintained) remains an allowed warning.

## 5. Verification runs

| Workflow | Run | Commit | Result |
|---|---|---|---|
| CI | [49062984208](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062984208) | `1add578` | **PASS**, 11/11 jobs |
| Security | [49061749269](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061749269) | `4b18d7e` | **PASS**, 5/5 jobs, CodeQL included |
| Release | [49061756112](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061756112) | `4b18d7e` | **PASS** for four builds and SBOM; `release` skipped |
| Fuzz | [49062981219](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062981219) | `1add578` | **PASS**, `fuzz-smoke` green; the previous run exposed D-037 |

Older runs kept for the record: CI `49058734977` on `6ad321a` (11/11),
Security `49058762052` on `6ad321a` (5/5), Security `49057350395` on `4014433`
(5/5), Release `49058764864` on `6ad321a` and `49057353098` on `4014433` (four
builds and SBOM each). CI `49057354644` failed only the downloader pause test;
that failure is the evidence for D-031.

Local six-gate runs on `4b18d7e`, and again on `1add578` after the fuzz-harness
fix: fmt, check, clippy, test, audit and deny all exited 0. The later run
reports **314 tests, 0 failed**; logs `/tmp/opencode/gates-wave2-final.log` and
`/tmp/opencode/gates-wave2-fuzzfix.log` (not committed).

`cargo audit --locked` and `cargo deny check --locked` cannot be invoked as the
brief states: cargo-audit 0.23 and cargo-deny both reject `--locked`. The
equivalents actually run were `cargo audit --file Cargo.lock` and
`cargo deny check`, both reading the checked-in `Cargo.lock`.

## 6. Release artifacts

Downloaded from Release `49061756112` on `4b18d7e` and hashed on 2026-12-13:

| Artifact | Bytes | SHA-256 |
|---|---:|---|
| `subtitle-edit-linux-x64.tar.gz` | 4,329,890 | `55290c7722230d77b6e24c8e85a240c22e3eb33736523f57f9f7fcd3abd739ea` |
| `subtitle-edit-windows-x64.zip` | 2,282,997 | `4a6a84bf9efa83b88a53804803b0e3fcb246feadaec266d16d1cd87d0d3b6f8f` |
| `subtitle-edit-macos-arm64.tar.gz` | 2,587,080 | `de492ab4db2be74e7ae73b2064f2e26b49a1ac8e1defccaf85e4bcd5ce53d652` |
| `subtitle-edit-macos-x64.tar.gz` | 2,674,682 | `37ad431168608ae30c628f887267a70bd77cd0e41002690aacd5b732cafc5087` |

Contents verified: the Windows archive holds `LICENSE`, `README.md`,
`subtitle-edit-cli.exe` and `subtitle-edit-desktop.exe`; the Linux and macOS
archives hold both binaries plus README and LICENSE. The SBOM artifact holds 28
`*.cdx.json` files. The packaged Linux CLI was extracted and run:
`subtitle-edit-cli formats` printed the eight registered formats and exited 0.
These are **unpublished dry-run artifacts**; their retention is GitHub's
default and they carry no signature or attestation.

## 7. Security posture

Resolved: privacy-gate bypass, confused deputy, fail-open classification,
path traversal, unbounded bodies, lossy streaming, in-memory model index,
unbounded download channel, redirect following and missing TLS.

Verified in CI: gitleaks over full history, cargo-audit, cargo-deny, CodeQL and
SBOM. Local gitleaks additionally scanned the local refs with no leaks.

Residual risks:

- The upstream Google Lens credential remains published in the upstream C#
  project's history; only its owner can rotate or revoke it. This repository's
  history is clean.
- `ttf-parser 0.25.1` is unmaintained with no fixed release; accepted as an
  audit warning until an upstream replacement lands.
- The OpenAI-compatible adapter has not been exercised against a commercial
  endpoint; only loopback tests exist.
- No installer or update artifact is signed.
- Windows and macOS desktop runtime behaviour is unmeasured; those platforms
  compile and test, but no window is launched there.
- SonarCloud's external quality check is red/cancelled. The two complexity
  findings are refactored and its issue list is empty, but the gate cannot be
  inspected without credentials and is not called green.

## 8. Remaining incomplete features

- **421 of 429 format identifiers** have no implementation.
- **Desktop screens**: video playback and audio output, batch converter,
  settings, installers. The AI panel, recent files, autosave/recovery,
  shortcut manager and drag-and-drop now exist.
- **Local AI**: ASR, TTS, forced alignment, diarization and GPU inference are
  designs/contracts, not executing features; OCR runs Tesseract, and
  translation runs through the gated OpenAI-compatible path.
- **Media pipeline**: no decode, preview, waveform, burn-in or mux/demux.
- **Installers and signing**: none.
- **Benchmarks**: no Criterion suite; only the 1,000-row smoke test.
- **Tag release publication**: never run.

## 9. Acceptance matrix

| Criterion | Status | Reason |
|---|---|---|
| Workspace compiles on supported targets | PASS | Hosted check/test on Ubuntu, Windows, macOS |
| Formatting and Clippy pass | PASS | Local and hosted |
| Required automated tests pass | PASS | 314 tests, hosted on three OSes |
| Desktop launches and opens a real subtitle file | PASS on Linux | Headless smoke test; Windows/macOS NOT VERIFIED |
| Core editing operations work | PASS | Insert/delete/split/merge, timing, search/replace, undo/redo tested |
| Arabic RTL works correctly | PARTIAL | Arabic rows render in the smoke fixture; no RTL editing/translation UI |
| Implemented formats pass fixture/round-trip tests | PASS for 8 | 55 unit + 7 parity tests |
| AI modes enforce privacy policies | PASS for tested path | Gate/invoker/loopback tests; live providers NOT VERIFIED |
| Real inference distinguished from mocks | PASS as documentation | No local inference claimed; loopback adapter labelled |
| Media workflows work where declared supported | NOT IMPLEMENTED | No media engine |
| High-severity security findings resolved or documented | PASS / BLOCKED | Fixed code findings; upstream credential remains BLOCKED |
| Dependency licences reviewed | PASS | cargo-deny |
| GitHub Actions validates the project | PASS | CI, Security, fuzz and Release dry runs |
| Desktop release packages generated and smoke-tested | PARTIAL | Archives built; no installer, signing or tag publication |
| README/audit docs match implementation | PASS | Reconciled to 314 tests / 8 formats / 1,859 lines |
| Independent final review | BLOCKED | Model quota unavailable |

## 10. Links and provenance

- Repository: <https://github.com/zeiad6/subtitleedit-rust>
- Pull request: <https://github.com/zeiad6/subtitleedit-rust/pull/4>
- Head: `1add578` (fuzz property bounded to the display range, with a core
  boundary test); the desktop work is at `4b18d7e`
- Documentation commit: the commit that contains this report; it changes
  Markdown only.
- CI: <https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062984208>
- Fuzz: <https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062981219>
- Security: <https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061749269>
- Release: <https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061756112>

The PR remains open. No force-push, history rewrite, remote change, secret,
model weight or build output was committed. The C# `src/` tree was not modified.

> **Wave 5 addendum (2026-12-14).** Branch
> `engineering/wave5-ocr-timeline`, based on `3748444`, code head `bfe260c`
> (`ab626d5` plus the review fixes). This supersedes the
> earlier statement that OCR samples no video frames. The loaded video is now
> probed once and sampled at each existing cue's midpoint; the recognised text
> replaces only that cue's text, so timing is preserved rather than inferred.
> The pass is bounded at 500 cues, 1,280 sample pixels and 4,000 characters per
> cue, skips cues outside the declared duration, counts empty reads, writes the
> document all-or-nothing and leaves it unchanged when cancelled. A real test
> burns two cues with ffmpeg 9.0.2 and reads them back with Tesseract 5.5.4.
> The desktop panel exposes it as "Read cues from video", applies the result as
> one undo step and keeps a cue the user edited while the pass ran. The
> workspace measures **956 tests, 0 failed, 0 ignored over 62 result lines**;
> fmt, check, clippy `-D warnings` and the documentation build pass locally.
> No hosted run exists at this head. D-017 remains PARTIAL because local ASR
> and TTS runtimes still execute nothing and there is no automatic sync or
> keyframe-driven cue discovery.
>
> **Wave 6 audio-sync addendum (2026-12-14, branch `engineering/wave5-ocr-timeline`).**
> This is a different Wave 6 from the format addendum earlier in this file. Code
> head `3878499`. It adds `audio_engine::detect_sync_offset` and
> `_cancellable`, `analyze_sync_waveform` and `_cancellable`: one constant
> shift from -30 s to +30 s that puts the most cue time on speech detected in
> the decoded waveform. The speech mask uses the quiet fifth percentile as its
> floor and the loud ninety-ninth as its signal level, closes gaps of 150 ms or
> less, drops runs shorter than 50 ms, and scores with a prefix sum that counts
> out-of-audio cue time as silence. A result is refused with a typed error when
> there is no audio, no contrast, fewer than two scoreable cues, less than five
> seconds of cue time, no clear unique peak, no 0.03 lift over the range
> average or no 0.10 margin over the best shift more than 500 ms away; the
> margin is capped at the sum over cues of `min(guard + 1, cue length)`. At
> most 5,000 cues are compared. A caller-built waveform is refused below a
> 1 ms bucket, above 5,000,000 buckets or when it is too coarse to leave a lag
> outside the guard; the decoder's twelve-hour cap is unchanged.
>
> The desktop media panel exposes this as "Sync from audio". The analysis runs
> on the blocking pool over a cloned document and the already decoded waveform
> (or decodes it in the task), offers Cancel while it runs, drops a stale
> generation, and shows the suggested shift with coverage, baseline and margin.
> "Shift all cues" applies a nonzero offset through `Document::shift_all_timing`
> as one undo step, all-or-nothing; a zero offset takes no snapshot and a range
> refusal leaves the valid suggestion in place. Cue times are fingerprinted
> with their exact `f64::to_bits()` values at run start and compared on arrival
> and on apply, so a timing edit during the run wins while a text-only edit
> does not invalidate the suggestion. A new document, opened file, restored
> draft or media switch cancels the run. The Detect button sits above the
> suggestion so applying a shift cannot move another control under a
> double-click.
>
> **Reviews.** The orchestration review (Step 5 Preview) returned CLEAN with 2
> Medium and 7 Low findings, all fixed. A second pass by four independent
> reviewers returned 6 Medium and 15 Low: algorithm (1 Medium, 2 Low),
> security (3 Medium, 5 Low), UX (5 Low) and documentation (2 Medium, 3 Low).
> All are fixed or documented; D-081–D-083 record the algorithm findings with
> their regression tests, and `SECURITY_REVIEW.md` records the security pass.
> The detector remains a heuristic measured on synthetic bursts and one
> generated WAV, not a corpus of real films; no desktop test drives the async
> decode branch; and there is no drift correction, forced alignment or word
> timing. `align_to_audio` stays an honest `Decode` refusal rather than a
> synthetic aligner.
>
> **Verification.** The workspace measures **994 tests, 0 failed, 0 ignored
> over 62 result lines**; `audio-engine` is 34 with 22 sync tests, the desktop
> suite is 176, and the format crate is 398 unit plus 10 fixture-parity tests.
> `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`,
> `cargo clippy --workspace --all-targets -- -D warnings` and
> `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` exit 0.
> `cargo audit --file Cargo.lock` exits 0 with the two allowed warnings (D-030,
> D-055), `cargo deny check` passes all four checks, and gitleaks is clean at
> the code head and over the 199 commits of the documentation commit `ca72dcc`. The release build and hosted workflows are older-head
> evidence at `78794eb`; no hosted run exists at this head.
