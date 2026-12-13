# Current State — ZeidexSoft Subtitle Edit

Snapshot: 2026-12-13 UTC. Code head `ff7d84c` on branch
`engineering/completion-wave-2` (base `3fc0851`), PR #4. A documentation-only
commit may sit above that head; it changes no Rust code, and its CI result is
visible on the PR. This page is the short,
evidence-backed answer to "what is actually true right now?". The deeper
per-area record is `IMPLEMENTATION_STATUS.md`; every open defect is in
`DEFECT_REGISTER.md`.

Statuses: **PASS**, **FAIL**, **BLOCKED**, **NOT IMPLEMENTED**,
**NOT VERIFIED**, **IN PROGRESS**. A local pass is signal; GitHub Actions is
the authority.

## Gate results

| Gate | Status | Evidence / exact limit |
|---|---|---|
| `cargo fmt --all --check` | PASS | Local run, exit 0; hosted CI `49128017078` `fmt` job green |
| `cargo check --workspace --all-targets --locked` | PASS | Local run, exit 0; hosted `check` jobs green on Ubuntu, Windows and macOS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS | Local run, exit 0, zero warnings; hosted `clippy` jobs green on three operating systems |
| `cargo test --workspace --locked` | PASS | Local run, exit 0; **510 tests** summed from 55 result lines. Hosted CI runs the same workspace on Ubuntu, Windows and macOS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | PASS | Local run, exit 0 after backticking a generic in `core`; the Ubuntu CI check job now runs this build |
| `cargo audit --file Cargo.lock` | PASS, with warning | Exit 0 over 408 dependencies. One allowed warning: `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192), no fixed release. **Deviation:** cargo-audit 0.23.0 has no `--locked` flag; naming the lockfile is the explicit equivalent. Hosted Security `audit` job green |
| `cargo deny check` | PASS | Local cargo-deny 0.22.3: `advisories ok, bans ok, licenses ok, sources ok`; hosted Security `deny` job green. **Deviation:** cargo-deny rejects `--locked`; `cargo deny check` reads the checked-in `Cargo.lock` |
| GitHub CI on this branch | PASS | CI `49128017078` on `ff7d84c`: **11/11 jobs** green on Ubuntu, Windows and macOS; the Ubuntu check job includes the documentation build |
| GitHub Security on this code | PASS | Security `49128049884` on `ff7d84c`: **5/5 jobs** green (gitleaks, CodeQL, audit, deny, SBOM) |
| Release dry run | PASS for builds and SBOMs | Release `49128087404` on `ff7d84c`: four target builds and SBOM green; `release` skipped because the dispatch is tagless |
| Fuzz smoke | PASS | Fuzz `49128072783` on `ff7d84c`: `fuzz-smoke` green after running both `timecode_parse` and `subtitle_parse`, including `detect_best` under each registered extension. Fuzz `49066141694` found D-041, now fixed and regression-tested. The job fails on a finding (D-035), forces nightly past the workspace toolchain pin (D-036), and bounds the time-code properties (D-037) |
| Tag-gated publication | **NOT VERIFIED** | The `release` job has never run; no GitHub Release, `SHA256SUMS` or provenance attestation exists |
| SonarCloud external check | **FAIL / UNVERIFIED** | Check run `150914112783` on `4b18d7e` is `cancelled` with "last analysis has failed". Its issues API reports 0 open issues on PR #4, including the two complexity findings. No token is available to inspect the quality gate, so it is not reported as green. It is not one of the required gates |
| Independent repository review | BLOCKED | Two delegated read-only review attempts returned no report: the first exhausted its model quota, the second hit the provider's free usage limit. Kimi K3.1 Pro was unavailable. No independent pass is claimed |

### Hosted run record

| Workflow | Run | Code | Result |
|---|---|---|---|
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
| Formats | PASS for 22 families (31 identifiers), **NOT IMPLEMENTED** for 398 | SRT, WebVTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI, TTML 1.0, EBU-TT-D, EBU-TT Part 1, RealText, SubViewer 1.0, SubViewer 2.0, Avid STL (binary), EBU STL (binary), SCC (pop-on), Avid Caption and Drop Frame, Spruce and Spruce With Space, JACOsub, and the six Adobe Encore line layouts; 202 unit + 10 fixture-parity tests in the format crate. The 429-identifier matrix is `FEATURE_PARITY.md` |
| Legacy encodings | PASS | UTF-8 and UTF-16 BOM paths unchanged; `chardetng` + `encoding_rs` decode windows-1251, windows-1250/1252 and windows-1256; the original Cyrillic fixture and a new Arabic fixture assert their text |
| Format detection | PASS | Each shipped format is detected from its own shape; Avid STL and SCC have their own detection tests and the MPlayer2 one-cue blank-line defect is fixed |
| Format identity on save | PASS | Save/Save-As writes the named format, not the registry's first match for a shared extension; WebVTT, `.ssa`, MPlayer2 `.sub`, TMPlayer `.txt`, Avid STL and EBU STL binaries on the shared `.stl`, SCC text, unknown and extensionless cases tested |
| Desktop shell | PASS, limited | iced app opens a file from a dialog, `SUBTITLE_RUST_OPEN_FILE` or the recent list, shows a virtualized grid, and edits text; 3,789 lines, 51 tests |
| Desktop workflows | PASS, limited | Search next, replace one/all, exact timing, per-row and whole-document ±100 ms shifts, insert/delete/split/**merge**, bounded undo/redo, Save-As through every shipped extension, a bounded recent list, command-key new/open/save/save-as/undo/redo, and autosave recovery in the document's own format. Shortcuts are fixed, not user-configurable |
| Timing and text checks | PASS, limited | The engine reports overlaps, negative/short/long durations, a configurable minimum gap, empty cues, line count and length, reading speed and duplicate text from grapheme clusters after tags; 15 engine tests. The desktop toolbar counts findings and a panel opens their rows. Default `CalcAll` counting only, document-order spacing, fixed thresholds, no source-format tracking for ASSA brace comments, no auto-fix (D-053, D-054) |
| Desktop UX completeness | **PARTIAL** | The recent strip, recovery bar, status-bar autosave state and command shortcuts exist. No video preview, waveform, timeline, AI panel, preferences surface or shortcut manager |
| Branding | PASS | Original SVG icon/wordmark, PNG exports, raw RGBA icon, guide; the window embeds the RGBA export |
| Release archives | PASS for dry-run builds | Both binaries, README, LICENSE and 28 per-package SBOMs built on four targets. Tagless dispatches skip the publication job |
| Installers / code signing | **NOT IMPLEMENTED** | No MSI/MSIX, dmg/pkg, AppImage/deb/rpm, or signing |
| Cloud transport | PASS for tested paths | TLS via rustls, redirects refused, 8 MiB response cap, 4 MiB request cap, 1 MiB SSE cap, incremental UTF-8; loopback tests only |
| Model store | PASS, limited | Versioned durable index, atomic write, restart/removal/corruption/tamper tests; no remote registry service |
| Downloader | PASS, limited | Bounded channel, resume, pause/cancel, 60 s stall timeout, per-chunk flush (D-031); tested against local HTTP fixtures, not a CDN |
| Local AI execution | **NOT IMPLEMENTED** | No local runtime adapter is wired; profiles are configuration |
| Live cloud providers | **NOT VERIFIED** | No paid endpoint is called in CI; the adapter is tested against the crate's loopback server |
| Arabic ASR benchmark | **NOT VERIFIED** | Figures in `ASR_ENGINE_EVALUATION.md` come from the original repository's artifacts, not this build |
| GPU inference | BLOCKED | No GPU on permitted hosted runners |
| Windows/macOS desktop runtime | **NOT VERIFIED** | CI compiles and tests the workspace on both; only Linux launches the shell headlessly |
| Screenshot evidence | PASS, dated | `docs/screenshots/desktop-shell-1000-rows.png` is a real shell capture; it predates search/timing/merge controls |

## Security posture

| Item | Status | Evidence / limit |
|---|---|---|
| Gate bypass by direct adapter construction | PASS (fixed) | `3fc0851`; adapter crate-private |
| Confused-deputy approval | PASS (fixed) | `20ddc0b`; approval bound to registry entry |
| Redirect / TLS / size / UTF-8 hardening | PASS (tested) | Loopback tests; no external endpoint |
| Google Lens credential | BLOCKED, scope corrected | It is in the **upstream C# repository history and the ignored local `src/` tree**, not this repository's tracked history. A local scan across the local refs found no leaks, and hosted gitleaks is green. The upstream owner must rotate/revoke the published key |
| Secret scanning | PASS | Hosted gitleaks `49058762052`, `49061749269`, and the `gitleaks` jobs of `49128049884`, `49083174937`, `49078119911`, `49076326194` and `49074299908`; local `gitleaks detect` over the local refs, "no leaks found" |
| Dependency advisories | PASS with allowed warning | `cargo audit`; `ttf-parser` unmaintained, no fixed release |
| Licence policy | PASS | cargo-deny local and hosted |
| Installer/update signing | NOT IMPLEMENTED | No signed artifacts |

## Known blockers

1. **398 C# format identifiers** have no implementation; twenty-two Rust
   families cover thirty-one of the 429 identifiers. SCC is pop-on only
   (D-046), EBU STL has the writer and character-table limits in D-047,
   Adobe Encore has the line-break and fixed-clock limits in D-048, the
   Avid/Spruce/JACOsub clock limits are D-051, and EBU-TT Part 1 is a
   documented subset (D-052).
2. **Local ASR/OCR/TTS/translation execution** needs licensed runtimes and
   models; none is claimed.
3. **Media panels** (video, waveform, timeline) are unbuilt.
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
    uses 24 ms); the other C# counting strategies, a preferences editor,
    auto-fix, source-format tracking for ASSA brace comments and a measured
    render cost are unbuilt (D-053, D-054).

## Next actions, in order

1. Commit this documentation update and let CI validate it.
2. Take the text formats with the widest C# fixture coverage, then the
   remaining P0 broadcast rows.
3. Add drag-and-drop, a preferences surface (including the validation
   thresholds and counting strategy) and configurable shortcuts to the
   desktop shell; wire a real local ASR runtime and a media panel only when
   their models and panel surfaces can be tested on a hosted runner.
4. Produce installers and signing when certificates and platform packaging
   toolchains are available.
5. Obtain an independent review with a model/credential that can finish it.
