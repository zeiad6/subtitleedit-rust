Implementation Status — ZeidexSoft Subtitle Edit

Supersedes the earlier `IMPLEMENTATION_STATUS.md`, which described the original
C# tree (its "current head" commit does not exist in this repository) and is
retained as a historical baseline. This file describes the Rust workspace.

**Evidence key:** **Done** means the cited command or CI run passed.
**Partial** means a tested subset exists and the gap is named. **Blocked** means
an external authorization, credential, or hardware is required. **Not run**
means no measurement exists and none is inferred.

Snapshot 2026-12-13 UTC: code head `a5a0694`; evidence commit `0a9bfe2` on
branch `engineering/completion-wave-2` (base `3fc0851`), PR #4. The hosted runs
below ran on `0a9bfe2`, which changes Markdown only above the previous code
head. The local seven-gate run was executed against `a5a0694`; a local pass is
signal, and GitHub Actions is the authority.

## Workspace

| Area | Status | Evidence and exact limit |
|---|---|---|
| Crate count | Done | 28 workspace members: 26 crates plus the CLI and desktop apps; `cargo check --workspace --all-targets --locked` clean |
| Toolchain | Done | Rust 1.100.0, edition 2024, `unsafe_code = "forbid"` |
| Tests | Done | **621 tests**, 0 failed, summed from 59 test-binary result lines in `cargo test --workspace --locked`; hosted CI runs the same workspace on Ubuntu, Windows and macOS |
| Gates | Done | `cargo fmt --all --check`, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `cargo audit --file Cargo.lock` and `cargo deny check` all exit 0 locally at `a5a0694`. The Ubuntu CI check job runs the documentation build |
| Dependency advisories | Done, with warnings | 447 locked dependencies; no vulnerability. `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192, no fixed release). `lru 0.16.4` carries RUSTSEC-2026-0253 but is outside the resolved feature graph: the desktop uses iced's `tiny-skia` renderer, and `cargo tree -i lru` prints nothing (D-055). cargo-audit 0.23 has no `--locked` flag; naming the lockfile is the explicit equivalent |
| Licence policy | Done | cargo-deny 0.22.3 local: `advisories ok, bans ok, licenses ok, sources ok`; the hosted `deny` job also passes. cargo-deny has no `--locked` flag; it reads the checked-in lockfile |
| Remote CI | Done | CI `49141628291` at `0a9bfe2`: 11/11 jobs green (fmt, check, clippy and test on three operating systems, plus the desktop smoke test); the Ubuntu check job also builds documentation with warnings denied |
| GitHub Security | Done | Security `49141657379` at `0a9bfe2`: 5/5 jobs green (gitleaks, CodeQL, audit, deny, SBOM) |
| Fuzz smoke | Done | Fuzz `49141663844` at `0a9bfe2` passed `fuzz-smoke` with both targets; `49139957744` at `811a75e` was the previous green run, and `49066141694` found D-041, fixed at `99fa9e2` |
| Release dry run | Done | Release `49141670561` at `0a9bfe2`: four target archives and SBOMs green; the tag-gated `release` job skipped |
| Review independence | Blocked | Two delegated read-only reviews produced no report: one ran out of model quota, the other hit a provider usage limit. Kimi K3.1 Pro was unavailable. No independent pass is claimed |

### CLI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Format list | Done | `formats` prints the 31 text and 2 binary readers with a split count |
| Inspection | Done | `info` reports detected format/extension, cue and comment counts, first-to-last range, span and encoding (`binary` for STL); one file or several |
| Batch conversion | Done | `convert` accepts one input and a file output, or many inputs and a directory; each output takes the input stem. Writer resolution checks exact name, then extension, with `ssa`/`dfxp` aliases. Including binary Avid/EBU STL input and output |
| Write safety | Done | batch planned before writing; collisions, missing inputs, same-file and output-extension mismatches refused; atomic sibling-temp rename; existing outputs need `--force`; a failed input leaves the other outputs intact |
| Tests | Done | 10 library tests and 6 spawned-binary tests, including SRT→VTT, SRT→Avid STL→SRT, overwrite refusal, collision planning and partial-batch failure |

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
| Scenarist Closed Captions | Done for pop-on, verified | CEA-608 pop-on timing, redundancy handling, PAC row breaks, basic/special/extended character sets, C# centering PACs and transliteration; roll-up captions, 608 colour/italic/alignment markup and drop-frame label arithmetic are documented limits |
| Adobe Encore | Done, verified | six line layouts (plain, line#/tabs/newline, line/tabs with `//`, tabs with carriage-return breaks, line-numbered, and NTSC semicolon time codes); 23.976 fps frame clock with writer carry, `@Italic@` restoration, detection exclusions and shared `.txt` Save-As. `LineTabNewLine` keeps author line breaks and italic repair closes a dangling tag (D-048) |
| Avid Caption | Done, verified | normal and drop-frame variants; marker block, `hh:mm:ss:ff` frame times at the C# default 23.976 rate, C# bad-end-frame repair, and a documented label-only drop-frame model (D-051) |
| Spruce | Done, verified | `Spruce` and `SpruceWithSpace`; header directives, frame times, `^I`/`^B`/`^U` toggles, `|` line breaks and alignment directives; fixed 23.976 clock (D-051) |
| JACOsub | Done, verified | comment commands, frame times through the non-clamping C# conversion, and round trip; fixed 23.976 clock (D-051) |
| SubViewer 1.0 | Done, verified | header directives, hundredths carry, blank-line cue separation and round trip |
| EBU-TT Part 1 | Done for the documented subset | `documentEbuttVersion`, TTML clock/offset/frame times, spans to box/font/italic/bold/underline, cell-grid regions, `{\anX}` mapping, referential style writer; teletext global settings, images, fonts, animation, span timing and deep inheritance are not interpreted (D-052) |
| Scenarist | Done, verified | `hh:mm:ss:ff` cue lines at the C# default 23.976 rate, the C# 24 ms end-time adjustment, blank-line separation and round trip; shape-based detection ordered ahead of the `.txt` readers (D-051) |
| Sony DVD Architect | Done, verified | `hh:mm:ss:cs` cue pairs, `|` line breaks, continuation lines and round trip; covers the primary `SonyDVDArchitect` identifier, not the explicit-duration, tabs or line-number variants |
| Timed Text drafts | Done, verified | 2006-04 and 2006-10 namespaces, `<br>`, italic spans, style references and XML entities; each draft is its own registered identifier and detection shape |
| Legacy encodings | Done, verified | `chardetng` + `encoding_rs` detect and decode windows-1251 Cyrillic and windows-1256 Arabic fixtures; UTF-8/UTF-16 BOM paths unchanged |
| Format crate total | Done | 223 unit tests + 10 fixture-parity tests; all pass locally and the doctests pass |
| Remaining formats | **Not started** | Twenty-five families cover 35 of the 429 C# identifiers, so 394 remain; counted from `AUDIT/FEATURE_PARITY.md` |
| Parity matrix | Partial | 429 identifiers listed; per-row machine-readable status is still missing |

## Engine

| Area | Status | Evidence and exact limit |
|---|---|---|
| Edit operations | Done, verified | split/merge with proportional and joined spans, casing, ASSA placement; 6 module tests |
| Timing and text validation | Done, limited | 15 tests over overlaps, negative, short and long durations, a configurable minimum gap, empty and comment cues, line count and length, reading speed, duplicate text, a literal brace block, and an explicitly configured threshold appearing in its message. Characters are grapheme clusters after SSA/HTML tags; only the default `CalcAll` shape is ported, the minimum gap defaults to 0 rather than the C# profile's 24 ms, and the source format is not retained, so an ASSA brace comment counts as text (D-053, D-054) |
| Validation desktop surface | Done, limited | the toolbar count and an issue panel whose findings select their row; checks are recomputed per render and never change the document. The preferences panel persists the theme, autosave interval and shortcuts, but it does not expose validation thresholds or the counting strategy, and there is no auto-fix |
| Character-count strategies | **Not implemented** | C# also offers no-space, CJK, Arabic-diacritic and composition calculators, selected by user setting |
| Sorted-order and overlap auto-repair | **Not implemented** | spacing is checked against the previous cue in document order; a fixer would reorder and retime, which this wave does not do |

## AI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Provider traits | Done | all eight, dyn-compatible, contract-tested |
| Privacy gate and modes | Done | local-only/cloud-only/hybrid, typed denials; the direct-call bypass is closed in `3fc0851` and approval is bound to the registry adapter |
| Gated invoker | Done, limited | a denial never reaches the provider; the executing adapter is the approved one; 9 tests |
| Router | Partial | failure classes and denial walk tested; `call_timeout` is still unread, negotiation is unbounded, and retry jitter is not applied |
| OpenAI-compatible adapter | Done for tested paths | translate + generate + stream against a loopback server; TLS via rustls, redirects refused, request/response/SSE caps, incremental UTF-8. No commercial endpoint tested |
| Model lifecycle | Done, limited | durable versioned index, SHA-256 verify, atomic install, resume/pause/cancel, HTTP Range; restart and tamper tests. The downloader now flushes each chunk before counting it (D-031) |
| Local OCR | Done, limited | `ocr-engine` executes the installed Tesseract CLI with a real 5.5.4 integration test. The desktop OCR panel runs it as a background task and inserts one timed cue per recognised line or replaces the selected cue; no video-frame sampling or automatic sync (D-017) |
| Local inference (ASR/TTS) | **Not run** | no local ASR or TTS adapter talks to a runtime; FAST/BALANCED/MAXIMUM remain configuration |
| Cloud inference against a real provider | **Not run** | loopback server only |
| Arabic ASR quality | **Not run** | measured figures in `ASR_ENGINE_EVALUATION.md` are from the original repository's artifacts |
| GPU inference | Blocked | no GPU on the permitted runners |

## Desktop

| Area | Status | Evidence and exact limit |
|---|---|---|
| Framework decision | Done | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers; scroll latency and Slint remain unmeasured (see blockers) |
| Desktop shell | Done, limited | iced app; 7,163 lines across `app.rs`, `burn.rs`, `document.rs`, `main.rs`, `media.rs`, `ocr.rs`, `preferences.rs`, `recent.rs`, `recovery.rs` and `fsutil.rs`. Opens a file from a dialog, a drop, the environment or the recent list, virtualized grid, text editor, media panel, OCR panel, preferences panel, timing and text checks, status bar; 94 tests |
| Editing workflows | Done, limited | search next, replace one/all, exact and relative timing, per-row and whole-document shifts, insert/delete/split/merge, undo/redo with a 256-snapshot bound, configurable command shortcuts, drag-and-drop routing, and a checks panel that opens a finding's row; 94 tests in the desktop suite |
| Media panel | Done, limited | open a video or audio file; `ffprobe` metadata, `ffmpeg` display waveform, still RGBA frame at the seek position or selected cue, cue markers and playhead on a canvas timeline, and a slider. Exports a hard-subtitled copy through ffmpeg's real `subtitles` filter from a private temporary workspace; the source is never replaced. Analysis, extraction and export run as iced tasks with generation guards. There is no playback, audio output or keyframe extraction (D-018) |
| Save/load | Done | format chosen by detected identity; Save-As by extension; shared-extension collision and MPlayer2 regression tested |
| Recovery | Done, limited | dirty documents snapshot in their own format once per 5 s interval, with a JSON sidecar naming the source and format; stale payloads are replaced, saved/opened documents drop their snapshot, and a corrupt sidecar or missing payload is skipped. Non-UTF-8 source paths restore as unnamed documents, and the directory is not encrypted beyond the user's config-directory permissions |
| Recent files | Done, limited | bounded and de-duplicated, persisted beside the recovery store, tolerant of a corrupt cache, with a clear action and missing-file pruning |
| Screens | Partial | main editor, media panel, OCR panel, preferences panel, recent strip and recovery actions; no AI panel or playback controls |
| Preferences | Done, limited | `preferences.json` holds the theme, autosave interval and seven command bindings. The whole panel is validated before an atomic write: each binding is one letter or digit plus Cmd/Ctrl or Alt, no two actions may share one, and the interval is 10–3600 seconds. Load repairs unknown actions, invalid specs and out-of-range intervals; Restore defaults rewrites the file and the live theme. Validation thresholds and the counting strategy are not exposed |
| Arabic RTL | Partial | Arabic rows render in the 1,000-row screenshot and CI smoke test; no RTL editing controls or translation UI |
| Branding | Done | icon/wordmark sources, exports, raw RGBA window icon, `assets/branding/BRAND.md` |

## Media, OCR, TTS

| Area | Status | Evidence and exact limit |
|---|---|---|
| Waveform / still frame / timeline | Done, limited | `audio-engine` decodes an 8 kHz mono peak waveform through ffmpeg, capped at twelve hours, and resamples to display columns. `video-engine` probes the first video stream, extracts a raw RGBA still through ffmpeg, capped at 32 MiB, and burns a subtitle through libass into a new file. The desktop draws both and marks cue starts. No playback, audio output or keyframes (D-018) |
| OCR | Done, limited | `ocr-engine` runs the installed Tesseract CLI over stdin, validates language codes, caps input/output/stderr, kills the child after a deadline, and parses TSV word rows into line-level regions. A real 5.5.4 test recognises `SUBTITLERUST OCR`. The desktop panel previews the text and inserts sequential cues from an entered start and per-line duration, or replaces the selected cue; insertion is one undo step and is bounded at 500 lines. No video frames are sampled and no times are estimated from the image (D-017) |
| TTS | **Not started** | design documents only |
| Translation | Partial | provider mapping done (32 entries); no execution wired to the editor |

## Security

| Area | Status | Evidence and exact limit |
|---|---|---|
| Dependency advisories | Done, with warnings | cargo audit reports no vulnerability. `ttf-parser 0.25.1` is unmaintained and `lru 0.16.4` is unsound only through the optional wgpu renderer branch, which this build does not enable (D-030, D-055) |
| Licence compliance | Done | local and hosted cargo-deny pass with the documented flag deviation |
| Secret scanning | Done for this tree | hosted gitleaks green on `6ad321a`, `4b18d7e`, and the gitleaks jobs of `49136663258`, `49128049884`, `49078119911`, `49076326194` and `49074299908`. Local `gitleaks git --log-opts=HEAD` and a tracked-tree export scan report 0 findings. A scan of every local ref reports 21 matches only in `upstream/*` refs; a working-directory scan reports 15 only in the ignored `src/` C# checkout (D-015) |
| Upstream credential | Blocked | the upstream owner must rotate/revoke the published key; this repository cannot remove it from upstream history |
| Input policy | Done | `clippy.toml` disallows unbounded `fs::read`/`read_to_string`; the store and desktop read capped |
| Transport policy | Done for tested paths | TLS, no redirects, size caps, typed errors; external endpoints not tested |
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
| Benchmarks | **Not started** | no Criterion benches; only the 1,000-row launch smoke test |
