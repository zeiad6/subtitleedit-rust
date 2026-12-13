Implementation Status — ZeidexSoft Subtitle Edit

Supersedes the earlier `IMPLEMENTATION_STATUS.md`, which described the original
C# tree (its "current head" commit does not exist in this repository) and is
retained as a historical baseline. This file describes the Rust workspace.

**Evidence key:** **Done** means the cited command or CI run passed.
**Partial** means a tested subset exists and the gap is named. **Blocked** means
an external authorization, credential, or hardware is required. **Not run**
means no measurement exists and none is inferred.

Snapshot 2026-12-13 UTC: code head `45ca6d6` on branch
`engineering/completion-wave-2` (base `3fc0851`), PR #4. The local seven-gate
run and GitHub Actions runs named below were executed against this tree. A local
pass is signal; GitHub Actions is the authority.

## Workspace

| Area | Status | Evidence and exact limit |
|---|---|---|
| Crate count | Done | 28 workspace members: 26 crates plus the CLI and desktop apps; `cargo check --workspace --all-targets --locked` clean |
| Toolchain | Done | Rust 1.100.0, edition 2024, `unsafe_code = "forbid"` |
| Tests | Done | **367 tests**, 0 failed, summed from 55 test-binary result lines in `cargo test --workspace --locked`; hosted CI runs the same workspace on Ubuntu, Windows and macOS |
| Gates | Done | `cargo fmt --all --check`, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `cargo audit --file Cargo.lock` and `cargo deny check` all exit 0 locally. The Ubuntu CI check job now runs the documentation build |
| Dependency advisories | Done, with warning | 408 locked dependencies; no vulnerability. One allowed unmaintained warning: `ttf-parser 0.25.1`, RUSTSEC-2026-0192, no fixed release. cargo-audit 0.23 has no `--locked` flag; naming the lockfile is the explicit equivalent |
| Licence policy | Done | cargo-deny 0.22.3 local: `advisories ok, bans ok, licenses ok, sources ok`; the hosted `deny` job also passes. cargo-deny has no `--locked` flag; it reads the checked-in lockfile |
| Remote CI | Done | CI `49074294291` on `45ca6d6`: 11/11 jobs green (fmt, check, clippy and test on three operating systems each, plus the desktop smoke test); the Ubuntu check job also builds documentation with warnings denied |
| GitHub Security | Done | Security `49074299908` on `45ca6d6`: 5/5 jobs green (gitleaks, audit, deny, CodeQL, SBOM); Security `49067168144` on `fdf18bc` was also 5/5 |
| Fuzz smoke | Done | Fuzz `49074302261` on `45ca6d6` passed with both `timecode_parse` and `subtitle_parse`, including detection under every registered extension: the step fails on a finding, forces nightly with `RUSTUP_TOOLCHAIN`, and asserts only the documented display range. The earlier run `49066141694` found D-041, fixed at `99fa9e2` |
| Review independence | Blocked | Two delegated read-only reviews produced no report: one ran out of model quota, the other hit a provider usage limit. Kimi K3.1 Pro was unavailable. No independent pass is claimed |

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
| Legacy encodings | Done, verified | `chardetng` + `encoding_rs` detect and decode windows-1251 Cyrillic and windows-1256 Arabic fixtures; UTF-8/UTF-16 BOM paths unchanged |
| Format crate total | Done | 104 unit tests + 10 fixture-parity tests; all pass locally and in hosted CI |
| Remaining formats | **Not started** | Thirteen families cover 15 of the 429 C# identifiers, so 414 remain; counted from `AUDIT/FEATURE_PARITY.md` |
| Parity matrix | Partial | 429 identifiers listed; per-row machine-readable status is still missing |

## AI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Provider traits | Done | all eight, dyn-compatible, contract-tested |
| Privacy gate and modes | Done | local-only/cloud-only/hybrid, typed denials; the direct-call bypass is closed in `3fc0851` and approval is bound to the registry adapter |
| Gated invoker | Done, limited | a denial never reaches the provider; the executing adapter is the approved one; 9 tests |
| Router | Partial | failure classes and denial walk tested; `call_timeout` is still unread, negotiation is unbounded, and retry jitter is not applied |
| OpenAI-compatible adapter | Done for tested paths | translate + generate + stream against a loopback server; TLS via rustls, redirects refused, request/response/SSE caps, incremental UTF-8. No commercial endpoint tested |
| Model lifecycle | Done, limited | durable versioned index, SHA-256 verify, atomic install, resume/pause/cancel, HTTP Range; restart and tamper tests. The downloader now flushes each chunk before counting it (D-031) |
| Local inference | **Not run** | no adapter talks to a local runtime; FAST/BALANCED/MAXIMUM are configured, not executed |
| Cloud inference against a real provider | **Not run** | loopback server only |
| Arabic ASR quality | **Not run** | measured figures in `ASR_ENGINE_EVALUATION.md` are from the original repository's artifacts |
| GPU inference | Blocked | no GPU on the permitted runners |

## Desktop

| Area | Status | Evidence and exact limit |
|---|---|---|
| Framework decision | Done | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers; scroll latency and Slint remain unmeasured (see blockers) |
| Desktop shell | Done, limited | iced app; 1,891 lines across `app.rs` (855), `document.rs` (981) and `main.rs` (55). Opens a file, virtualized grid, text editor, status bar; 21 tests |
| Editing workflows | Done, limited | search next, replace one/all, exact and relative timing, per-row and whole-document shifts, insert/delete/split/merge, undo/redo with a 256-snapshot bound; 20 desktop tests |
| Save/load | Done | format chosen by detected identity; Save-As by extension; shared-extension collision and MPlayer2 regression tested |
| Screens | Partial | main editor only; no video, waveform, timeline, AI panel, recent files, autosave or configurable shortcuts |
| Arabic RTL | Partial | Arabic rows render in the 1,000-row screenshot and CI smoke test; no RTL editing controls or translation UI |
| Branding | Done | icon/wordmark sources, exports, raw RGBA window icon, `assets/branding/BRAND.md` |

## Media, OCR, TTS

| Area | Status | Evidence and exact limit |
|---|---|---|
| Waveform / video preview / burn-in | **Not started** | design documents only |
| OCR | **Not started** | design documents only |
| TTS | **Not started** | design documents only |
| Translation | Partial | provider mapping done (32 entries); no execution wired to the editor |

## Security

| Area | Status | Evidence and exact limit |
|---|---|---|
| Dependency advisories | Done, with warning | cargo audit clean of vulnerabilities; one unmaintained transitive crate |
| Licence compliance | Done | local and hosted cargo-deny pass with the documented flag deviation |
| Secret scanning | Done | hosted gitleaks green on `6ad321a`, `4b18d7e` and the gitleaks job of `49074299908`; a local scan across the local refs found no leaks. The Google Lens credential belongs to the upstream C# history and the ignored local `src/` tree, not this repository's tracked history |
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
| Release archives | Done for dry run | Linux x86_64, Windows x86_64, macOS arm64 and macOS x64 archives contain both binaries, README and LICENSE; 28 per-package CycloneDX SBOMs; hosted Release `49074304841` on `45ca6d6`, with `49057353098`, `49058764864` and `49061756112` as earlier proof |
| Release publication | **Not verified** | the `release` job is tag-gated and was skipped on both dispatches; no GitHub Release, `SHA256SUMS` manifest or provenance attestation exists |
| Installers | **Not started** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm |
| Benchmarks | **Not started** | no Criterion benches; only the 1,000-row launch smoke test |
