Implementation Status — ZeidexSoft Subtitle Edit

Supersedes the earlier `IMPLEMENTATION_STATUS.md`, which described the original
C# tree (its "current head" commit does not exist in this repository) and is
retained as a historical baseline. This file describes the Rust workspace.

**Evidence key:** **Done** means the cited command or CI run passed.
**Partial** means a tested subset exists and the gap is named. **Blocked** means
an external authorization, credential, or hardware is required. **Not run**
means no measurement exists and none is inferred.

Snapshot 2026-12-12: branch `engineering/completion-wave-2` based on `3fc0851`.
Local gates are recorded in `CURRENT_STATE.md`; GitHub Actions on the branch is
pending, so no new remote pass is claimed here.

## Workspace

| Area | Status | Evidence and exact limit |
|---|---|---|
| Crate count | Done | 26 crates + CLI + desktop, `cargo check --workspace --all-targets --locked` clean |
| Tests | Done | **311 tests**, 0 failed (`cargo test --workspace --locked`, local run) |
| Gates | Done | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo check` clean locally |
| Dependency advisories | Done, with warning | `cargo audit --file Cargo.lock` exits 0; one allowed unmaintained warning (`ttf-parser`, RUSTSEC-2026-0192, no fixed release). cargo-audit has no `--locked` flag |
| Licence policy | **Not verified** | `cargo deny check --locked` requires the Security workflow; cargo-deny is absent locally |
| Remote CI | Previous head only | `main` at `3fc0851` was green (run `48932612616`); this branch's run is pending |
| unsafe code | Done | `unsafe_code = "forbid"` workspace-wide |

## Subtitle formats

| Area | Status | Evidence and exact limit |
|---|---|---|
| SRT | Done, verified | fixture round-trip against the original's own fixtures; parser and detection tests |
| WebVTT | Done, verified | header/cue-settings round-trip; 8 module tests |
| ASS/SSA | Done, verified | byte-stable round-trip on the original's `test.ass`; 7 module tests |
| YouTube SBV | Done, verified | timestamp-and-blank-line round-trip; 4 module tests |
| MicroDVD | Done, verified | frame codes, style tags, JRT2 rejection, header repair; 5 module tests |
| MPlayer2 | Done, verified | centiseconds, italic markers, one-cue detection; 4 module tests |
| TMPlayer | Done, verified | derived end times, zero-time repair; 5 module tests |
| LRC | Done, verified | offset tags, repeated timestamps, end marker; 8 module tests |
| Format crate total | Done | 55 unit tests + 7 fixture-parity tests; all pass |
| Remaining 421 formats | **Not started** | 8 of 429 implemented; counted from `AUDIT/FEATURE_PARITY.md` |
| Parity matrix | Partial | 429 identifiers listed; per-row machine-readable status is still missing |

## AI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Provider traits | Done | all eight, dyn-compatible, contract-tested |
| Privacy gate and modes | Done | local-only/cloud-only/hybrid, typed denials; the direct-call bypass is closed in `3fc0851` and the approval is bound to the registry adapter in `20ddc0b` |
| Gated invoker | Done, limited | a denial never reaches the provider; the executing adapter is the approved one. 9 tests |
| Router | Partial | failure classes and denial walk tested; `call_timeout` is still unread, negotiation is unbounded, and retry jitter is not applied |
| OpenAI-compatible adapter | Done for tested paths | translate + generate + stream against a loopback server; TLS via rustls, redirects refused, request/response/SSE caps, incremental UTF-8. No commercial endpoint tested |
| Model lifecycle | Done, limited | durable versioned index, SHA-256 verify, atomic install, resume/pause/cancel, HTTP Range; restart and tamper tests. No registry service |
| Local inference | **Not run** | no adapter talks to a local runtime; FAST/BALANCED/MAXIMUM are configured, not executed |
| Cloud inference against a real provider | **Not run** | loopback server only |
| Arabic ASR quality | **Not run** | measured figures in `ASR_ENGINE_EVALUATION.md` are from the original repo's artifacts |
| GPU inference | Blocked | no GPU on the permitted runners |

## Desktop

| Area | Status | Evidence and exact limit |
|---|---|---|
| Framework decision | Done | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers; scroll latency and Slint remain unmeasured (see blockers) |
| Desktop shell | Done, limited | iced app; `app.rs` 780 lines, `document.rs` 836, `main.rs` 55. Opens a file, virtualized grid, text editor, status bar |
| Editing workflows | Done | search next, replace one/all, exact and relative timing, insert/delete/split, undo/redo with a 256-snapshot bound; covered by document tests |
| Save/load | Done | format chosen by detected identity; Save-As by extension; shared-extension collision and MPlayer2 regression tested |
| Screens | Partial | main editor only; no video, waveform, timeline, AI panel, recent files, autosave or configurable shortcuts |
| Arabic RTL | Partial | Arabic rows render in the 1,000-row screenshot and CI smoke test; no RTL editing controls or translation UI |
| Branding | Done | icon/wordmark sources, exports, raw RGBA window icon, `assets/branding/BRAND.md` |

## Media, OCR, TTS

| Area | Status | Evidence and exact limit |
|---|---|---|
| Waveform / video preview / burn-in | **Not started** | design docs only |
| OCR | **Not started** | design docs only |
| TTS | **Not started** | design docs only |
| Translation | Partial | provider mapping done (32 entries); no execution wired to the editor |

## Security

| Area | Status | Evidence and exact limit |
|---|---|---|
| Dependency advisories | Done, with warning | cargo audit clean of vulnerabilities; one unmaintained transitive crate |
| Licence compliance | **Not run** | `cargo deny` is not installed locally; Security workflow is the authority |
| Secret in history | Open | the historical Google Lens credential is in git history; rotation is the owner's action and the finding is not suppressed |
| Input policy | Done | `clippy.toml` disallows unbounded `fs::read`/`read_to_string`; the store and desktop read capped |
| Transport policy | Done for tested paths | TLS, no redirects, size caps, typed errors; external endpoints not tested |
| Release signing | **Not started** | no signed installers or update channel |

## Branding, docs, packaging

| Area | Status | Evidence and exact limit |
|---|---|---|
| README | Done | product name, real counts, screenshot, honest gap list |
| Brand identity | Done | `assets/branding/` with sources, exports and guide |
| Release archives | Partial | workflow stages CLI + desktop + README + LICENSE; checksums, per-package SBOMs and provenance. The tagless dry run has not completed on a hosted runner |
| Installers | **Not started** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm |
| Benchmarks | **Not started** | no Criterion benches |
