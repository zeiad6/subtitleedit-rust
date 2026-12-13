# Current State — ZeidexSoft Subtitle Edit

Snapshot: 2026-12-13 UTC. Code head `a5a0694` on branch
`engineering/completion-wave-2` (base `3fc0851`), PR #4. The most recent
complete hosted set ran on the documentation head `0a9bfe2`; it predates the
drag-and-drop, burn-in and preferences code. Hosted runs for `a5a0694` are
recorded here once they complete. This page is the short, evidence-backed
answer to "what is actually true right now?". The deeper per-area record is
`IMPLEMENTATION_STATUS.md`; every open defect is in `DEFECT_REGISTER.md`.

The desktop now opens files dropped on the window, exports a hard-subtitled
copy through ffmpeg's real `subtitles` filter, and persists the theme,
autosave interval and every command shortcut in a validated
`preferences.json`. The OCR wave before it wired the real Tesseract adapter
to an editor panel, and the batch CLI wave before that made `convert` and
`info` real. Local gates pass at `a5a0694` with **621 tests** over 59 result
lines.

Statuses: **PASS**, **FAIL**, **PARTIAL**, **BLOCKED**, **NOT IMPLEMENTED**,
**NOT VERIFIED**, **IN PROGRESS**. A local pass is signal; GitHub Actions is
the authority.

## Gate results

| Gate | Status | Evidence / exact limit |
|---|---|---|
| `cargo fmt --all --check` | PASS | Local run at `a5a0694`, exit 0; hosted CI `49141628291` at `0a9bfe2` green |
| `cargo check --workspace --all-targets --locked` | PASS | Local run at `a5a0694`, exit 0; hosted `check` jobs at `0a9bfe2` green |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS | Local run at `a5a0694`, exit 0, zero warnings; hosted `clippy` jobs at `0a9bfe2` green |
| `cargo test --workspace --locked` | PASS | Local run at `a5a0694`, exit 0; **621 tests** summed from 59 result lines. Hosted `test` jobs at `0a9bfe2` green on Ubuntu, Windows and macOS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | PASS | Local run at `a5a0694`, exit 0; hosted Ubuntu check job at `0a9bfe2` green |
| `cargo audit --file Cargo.lock` | PASS, with 2 allowed warnings | Exit 0 over 447 locked dependencies; no vulnerability. `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192), no fixed release. `lru 0.16.4` carries RUSTSEC-2026-0253 (unsound panic safety in `LruCache::pop`); it is reachable only through the optional `iced_wgpu`/`cryoglyph` branch, which this workspace does not enable or compile (`cargo tree -i lru` prints nothing and the desktop build contains no `lru`). No patched `cryoglyph` release exists for `lru >= 0.18` (D-055). **Deviation:** cargo-audit 0.23.0 has no `--locked` flag; naming the lockfile is the explicit equivalent |
| `cargo deny check` | PASS | Local cargo-deny 0.22.3 at `347c765`: `advisories ok, bans ok, licenses ok, sources ok`; the dependency graph is unchanged by the desktop OCR slice. **Deviation:** cargo-deny rejects `--locked`; `cargo deny check` reads the checked-in `Cargo.lock` |
| GitHub CI on this branch | PASS | CI [49141628291](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141628291) at `0a9bfe2`: **11/11 jobs** green on Ubuntu, Windows and macOS, including the desktop smoke test and documentation build. CI [49139879293](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139879293) at `811a75e` is the earlier OCR/docs set |
| GitHub Security on this code | PASS | Security [49141657379](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141657379) at `0a9bfe2`: **5/5 jobs green** (gitleaks, CodeQL, audit, deny, SBOM). Security [49139951315](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139951315) at `811a75e` is the earlier set |
| Release dry run | PASS for builds and SBOMs | Release [49141670561](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141670561) at `0a9bfe2`: four target builds and SBOM green; `release` skipped because the dispatch is tagless |
| Fuzz smoke | PASS | Fuzz [49141663844](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141663844) at `0a9bfe2`: `fuzz-smoke` green with both targets |
| Tag-gated publication | **NOT VERIFIED** | The `release` job has never run; no GitHub Release, `SHA256SUMS` or provenance attestation exists |
| SonarCloud external check | **FAIL / UNVERIFIED** | Check run `150914112783` on `4b18d7e` is `cancelled` with "last analysis has failed". Its issues API reports 0 open issues on PR #4, including the two complexity findings. No token is available to inspect the quality gate, so it is not reported as green. It is not one of the required gates |
| Independent repository review | BLOCKED | Two delegated read-only review attempts returned no report: the first exhausted its model quota, the second hit the provider's free usage limit. Kimi K3.1 Pro was unavailable. No independent pass is claimed |

### Hosted run record

| Workflow | Run | Code | Result |
|---|---|---|---|
| CI | [49141628291](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141628291) | `0a9bfe2` | PASS, 11/11 jobs |
| Security | [49141657379](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141657379) | `0a9bfe2` | PASS, 5/5 jobs |
| Fuzz | [49141663844](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141663844) | `0a9bfe2` | PASS, `fuzz-smoke` green |
| Release | [49141670561](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49141670561) | `0a9bfe2` | PASS for four builds and SBOM; `release` skipped |
| CI | [49139879293](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139879293) | `811a75e` | PASS, 11/11 jobs |
| Security | [49139951315](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139951315) | `811a75e` | PASS, 5/5 jobs |
| Fuzz | [49139957744](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139957744) | `811a75e` | PASS, `fuzz-smoke` green |
| Release | [49139968959](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49139968959) | `811a75e` | PASS for four builds and SBOM; `release` skipped |
| CI | [49136578242](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136578242) | `e11e96b` | PASS, 11/11 jobs |
| Release | [49136674811](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136674811) | `e11e96b` | PASS for four builds and SBOM; `release` skipped |
| Fuzz | [49136669136](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136669136) | `e11e96b` | PASS, `fuzz-smoke` green |
| Security | [49136663258](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49136663258) | `e11e96b` | PASS, 5/5 jobs |
| CI | [49128017078](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128017078) | `ff7d84c` | PASS, 11/11 jobs |
| Release | [49128087404](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128087404) | `ff7d84c` | PASS for four builds and SBOM; `release` skipped |
| Fuzz | [49128072783](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128072783) | `ff7d84c` | PASS, `timecode_parse` and `subtitle_parse`; previous run `49066141694` found D-041 |
| Security | [49128049884](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49128049884) | `ff7d84c` | PASS, 5/5 jobs |

The Adobe Encore head `2197c00` retains CI `49085653022`, Security
`49085718915`, Fuzz `49085718211` and Release `49085718407`; the desktop/format
wave head `aec6987` retains CI `49102082233`, Security `49122999067`, Fuzz
`49123024289` and Release `49123039443`. The EBU STL head
`32cc053` (CI `49083172507`, Security `49083174937`, Fuzz
`49083177610`, Release `49083180378`), its writer head `159842a`, the SCC head
`174372a` and the Avid STL head `851aeed` retain their own green runs, recorded
in `CI_PIPELINE.md`. The EBU-TT-D head `45ca6d6` does too.

## Product surface

| Area | Status | Evidence / exact limit |
|---|---|---|
| Workspace | PASS | 28 members: 26 crates + CLI + desktop; edition 2024; Rust 1.100.0; `unsafe_code = "forbid"` |
| Formats | PASS for 25 families (35 identifiers), **NOT IMPLEMENTED** for 394 | SRT, WebVTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI, TTML 1.0, EBU-TT-D, EBU-TT Part 1, Timed Text drafts 2006-04 and 2006-10, RealText, SubViewer 1.0, SubViewer 2.0, Avid STL (binary), EBU STL (binary), SCC (pop-on), Scenarist, Sony DVD Architect, Avid Caption and Drop Frame, Spruce and Spruce With Space, JACOsub, and the six Adobe Encore line layouts; 223 unit + 10 fixture-parity tests in the format crate. The 429-identifier matrix is `FEATURE_PARITY.md` |
| Legacy encodings | PASS | UTF-8 and UTF-16 BOM paths unchanged; `chardetng` + `encoding_rs` decode windows-1251, windows-1250/1252 and windows-1256; the original Cyrillic fixture and a new Arabic fixture assert their text |
| Format detection | PASS | Each shipped format is detected from its own shape; Avid STL and SCC have their own detection tests and the MPlayer2 one-cue blank-line defect is fixed |
| Format identity on save | PASS | Save/Save-As writes the named format, not the registry's first match for a shared extension; WebVTT, `.ssa`, MPlayer2 `.sub`, TMPlayer `.txt`, Avid STL and EBU STL binaries on the shared `.stl`, SCC text, unknown and extensionless cases tested |
| Batch CLI | PASS, limited | `subtitle-edit-cli formats` lists text and binary readers; `info` reports detected format, cue/comment counts, range, span and encoding; `convert` handles one file or a batch through the same registries as the desktop, including binary Avid/EBU STL input and output. Plans the batch before writing, rejects collisions and extension mismatches, writes atomically, respects `--force`, and keeps good outputs when another input fails. Inputs capped at 64 MiB. No subtitle editing, sync, or AI subcommands |
| Desktop shell | PASS, limited | iced app opens a file from a dialog, a drop, `SUBTITLE_RUST_OPEN_FILE` or the recent list, shows a virtualized grid, and edits text; 7,163 lines, 94 tests. Preferences persist the theme, autosave interval and shortcuts |
| Desktop workflows | PASS, limited | Search next, replace one/all, exact timing, per-row and whole-document ±100 ms shifts, insert/delete/split/**merge**, bounded undo/redo, Save-As through every shipped extension, drag-and-drop routed by extension, a bounded recent list, configurable command shortcuts, and autosave recovery in the document's own format. A live timing/text checks panel opens findings, and the preferences panel validates the whole set before writing |
| Media panels | PASS, limited | Open a video or audio file; probe the first video stream, decode a display waveform, extract a still RGBA frame at the seek position or selected cue, draw the waveform, cue starts and playhead on a canvas timeline, and export a new hard-subtitled video through ffmpeg's real `subtitles` filter. The source is never replaced and filter metacharacters in the path cannot reach the graph. Analysis, extraction and export run as iced tasks with generation guards. No playback, audio output or keyframe extraction (D-018) |
| Timing and text checks | PASS, limited | The engine reports overlaps, negative/short/long durations, a configurable minimum gap, empty cues, line count and length, reading speed and duplicate text from grapheme clusters after tags; 15 engine tests. The desktop toolbar counts findings and a panel opens their rows. Default `CalcAll` counting only, document-order spacing, fixed thresholds, no source-format tracking for ASSA brace comments, no auto-fix (D-053, D-054) |
| Desktop UX completeness | **PARTIAL** | Drag-and-drop, the media and OCR panels, a preferences panel with configurable shortcuts, the recent strip, recovery bar, status-bar autosave state and right-side panel exclusivity exist. No AI workspace and no media playback or audio output |
| Branding | PASS | Original SVG icon/wordmark, PNG exports, raw RGBA icon, guide; the window embeds the RGBA export |
| Release archives | PASS for dry-run builds | Both binaries, README, LICENSE and 28 per-package SBOMs built on four targets. Tagless dispatches skip the publication job |
| Installers / code signing | **NOT IMPLEMENTED** | No MSI/MSIX, dmg/pkg, AppImage/deb/rpm, or signing |
| Cloud transport | PASS for tested paths | TLS via rustls, redirects refused, 8 MiB response cap, 4 MiB request cap, 1 MiB SSE cap, incremental UTF-8; loopback tests only |
| Model store | PASS, limited | Versioned durable index, atomic write, restart/removal/corruption/tamper tests; no remote registry service |
| Downloader | PASS, limited | Bounded channel, resume, pause/cancel, 60 s stall timeout, per-chunk flush (D-031); tested against local HTTP fixtures, not a CDN |
| Local OCR | PASS, limited | `ocr-engine` executes the installed Tesseract CLI over stdin, parses TSV word rows into line-level regions, validates languages, caps image/output sizes and kills the child on a deadline. A real Tesseract 5.5.4 integration test recognises `SUBTITLERUST OCR` from a committed PNG. The desktop OCR panel chooses an image, runs inference as a background task, previews the text, inserts one timed cue per line as one undo step, or replaces the selected cue. Bounded at 500 lines / 2,000 characters per line. No video-frame sampling, keyframe sweep or automatic sync (D-017) |
| Local ASR/TTS execution | **NOT IMPLEMENTED** | No local ASR or TTS runtime adapter is wired; profiles are configuration |
| Live cloud providers | **NOT VERIFIED** | No paid endpoint is called in CI; the adapter is tested against the crate's loopback server |
| Arabic ASR benchmark | **NOT VERIFIED** | Figures in `ASR_ENGINE_EVALUATION.md` come from the original repository's artifacts, not this build |
| GPU inference | BLOCKED | No GPU on permitted hosted runners |
| Windows/macOS desktop runtime | **NOT VERIFIED** | CI compiles and tests the workspace on both; only Linux launches the shell headlessly |
| Screenshot evidence | PASS, dated | `docs/screenshots/desktop-shell-1000-rows.png` is a real shell capture; it predates search/timing/merge controls and the media, OCR and preferences panels |

## Security posture

| Item | Status | Evidence / limit |
|---|---|---|
| Gate bypass by direct adapter construction | PASS (fixed) | `3fc0851`; adapter crate-private |
| Confused-deputy approval | PASS (fixed) | `20ddc0b`; approval bound to registry entry |
| Redirect / TLS / size / UTF-8 hardening | PASS (tested) | Loopback tests; no external endpoint |
| Google Lens credential | BLOCKED, scope corrected | It is in the **upstream C# repository history and the ignored local `src/` tree**, not this repository's tracked history. `gitleaks git --log-opts=HEAD` and a `git archive HEAD` tree scan both report 0 findings; a scan of every local ref reports 21 matches, all in commits reachable only from `upstream/*` refs, and a working-directory scan reports 15 inside the ignored `src/` checkout. The upstream owner must rotate/revoke the published key |
| Secret scanning | PASS for this tree | Hosted gitleaks jobs passed in `49139951315`, `49136663258`, `49058762052`, `49061749269`, `49128049884`, `49083174937`, `49078119911`, `49076326194` and `49074299908`. Local `gitleaks git --log-opts=HEAD` and a tracked-tree export scan are clean; the only local matches are the upstream refs and the ignored reference checkout named above |
| Dependency advisories | PASS with allowed warnings | `cargo audit`; `ttf-parser` is unmaintained with no fixed release, and `lru 0.16.4` is unsound only in the optional wgpu renderer branch this workspace does not enable (D-055) |
| Licence policy | PASS | cargo-deny local and hosted |
| Installer/update signing | NOT IMPLEMENTED | No signed artifacts |

## Known blockers

1. **394 C# format identifiers** have no implementation; twenty-five Rust
   families cover thirty-five of the 429 identifiers. SCC is pop-on only
   (D-046), EBU STL has the writer and character-table limits in D-047,
   Adobe Encore has the line-break and fixed-clock limits in D-048, the
   Avid/Spruce/JACOsub/Scenarist clock limits are D-051, EBU-TT Part 1 is a
   documented subset (D-052), and the Sony DVD Architect and Timed Text
   families cover their primary identifiers, not every C# variant.
2. **Local ASR and TTS execution** still needs licensed runtimes and models;
   local OCR now runs Tesseract and is wired to a desktop panel for timed cue
   insertion, but it assigns no times from video frames (D-017).
3. **Media playback, audio output and keyframes** are unbuilt. The desktop has
   a still frame, waveform, timeline and hard-subtitle export (D-018).
4. **Installers and signing** need per-platform toolchains and certificates.
5. **Live provider and GPU validation** need credentials and hardware the
   permitted runners do not have.
6. **The upstream credential** needs its owner's rotation; this repository
   cannot remove it from upstream history.
7. **Windows/macOS desktop runtime** behaviour is unmeasured.
8. **Tag-gated release publication** has never run; dry runs prove builds and
   SBOMs only.
9. **SonarCloud's check** is red/cancelled for a reason its dashboard will not
   show without credentials; the two known complexity findings are fixed and
   its issue list is empty, but the gate is not called green.
10. **Independent review** could not be obtained in this environment.
11. **Validation depth** is the default `CalcAll` count over document-order
    neighbours with fixed thresholds and a 0 ms default gap (the C# profile
    uses 24 ms); the other C# counting strategies, auto-fix, source-format
    tracking for ASSA brace comments and a measured render cost are unbuilt
    (D-053, D-054). The preferences panel does not expose the validation
    thresholds or counting strategy.

## Next actions, in order

1. Seek review and merge PR #4.
2. Add a real local ASR runtime with a measured Arabic benchmark once a
   licensed runtime and model are available.
3. Add media playback and audio output, an AI workspace, and validation
   threshold/counting-strategy preferences to the desktop shell.
4. Take the text formats with the widest C# fixture coverage, then the
   remaining P0 broadcast rows.
5. Produce installers and signing when certificates and platform packaging
   toolchains are available.
6. Obtain an independent review with a model/credential that can finish it.
