Implementation Status — Subtitle Edit Rust Edition

Supersedes the earlier `IMPLEMENTATION_STATUS.md`, which described the original
C# tree (its "current head" commit does not exist in this repository) and is
retained as a historical baseline. This file describes the Rust workspace.

**Evidence key:** **Done** means the cited command or CI run passed.
**Partial** means a tested subset exists and the gap is named. **Blocked** means
an external authorization, credential, or hardware is required. **Not run**
means no measurement exists and none is inferred.

## Workspace

| Area | Status | Evidence and exact limit |
|---|---|---|
| Crate count | Done | 26 crates, `cargo check --workspace` clean |
| Tests | Done | **249 passed, 0 failed** (`cargo test --workspace`) |
| Gates | Done | `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` → 0 warnings |
| Dependency advisories | Done | `cargo audit` exits 0 on the 169-crate tree |
| Remote CI | Done | CI workflow: fmt, check, clippy, test × ubuntu/windows/macos — 10/10 jobs green on `800f084` |
| unsafe code | Done | `unsafe_code = "forbid"` workspace-wide |

## Subtitle formats

| Area | Status | Evidence and exact limit |
|---|---|---|
| SRT | Done, verified | fixture round-trip against the original's own fixtures; 8 tests |
| WebVTT | Done, verified | header/cue-settings round-trip; 8 tests |
| ASS/SSA | Done, verified | byte-stable round-trip on the original's `test.ass`; 7 tests |
| Remaining 426 formats | **Not started** | counted from `AUDIT/FEATURE_PARITY.md`; no format is claimed without an implementation |
| Parity matrix | Partial | `FEATURE_PARITY.md` lists 429 identifiers; the machine-readable status column is not yet per-format |

## AI

| Area | Status | Evidence and exact limit |
|---|---|---|
| Provider traits | Done | all eight, dyn-compatible, contract-tested |
| Privacy gate and modes | Done, contract open | local-only/cloud-only/hybrid; typed denials; 12 tests. **Not enforced below the invoker**: an adapter's methods can be called directly, and the profile the gate approves is not the provider the closure runs (review §9, §10) |
| Gated invoker | Done, contract open | a denial never reaches the provider; 9 tests. **The approval is of a caller-supplied closure**, not of the executing provider |
| Router | Done, contract open | §10.2 failure classes; denial ends the walk; 9 tests. **Its `call_timeout` is unread, negotiation is unbounded, and no jitter is applied** |
| OpenAI-compatible adapter | Done, contract open | translate + generate + stream, tested against a loopback server. **No TLS backend is configured and redirects are followed by default** (review §11) |
| Model lifecycle | Done, contract open | SHA-256 verify, atomic install, resume/pause/cancel, HTTP Range. **The index is in-memory and does not survive a restart**, and the downloader's channel is unbounded (review §13, §14) |
| Local inference | **Not run** | no adapter talks to a local runtime; FAST/BALANCED/MAXIMUM are configured, not executed |
| Cloud inference against a real provider | **Not run** | the adapter is tested against this crate's own loopback server, not a commercial endpoint |
| Arabic ASR quality | **Not run** | the measured figures in `ASR_ENGINE_EVALUATION.md` are from the original repo's artifacts, not from this Rust build |
| GPU inference | Blocked | no GPU on the permitted runners |

## Desktop

| Area | Status | Evidence and exact limit |
|---|---|---|
| Framework decision | Done | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers |
| Desktop shell | In progress | 43-line stub; the shell is the current workstream |
| Screens | Not started | none of the mission's screens exist |
| Arabic RTL | Not started | no UI to test it in |

## Media, OCR, TTS

| Area | Status | Evidence and exact limit |
|---|---|---|
| Waveform / video preview / burn-in | Not started | design docs only |
| OCR | Not started | design docs only |
| TTS | Not started | design docs only |
| Translation | Partial | provider mapping done (32 entries); no execution wired to the editor |

## Security

| Area | Status | Evidence and exact limit |
|---|---|---|
| Dependency advisories | Done | cargo audit clean |
| Licence compliance | **Not run** | `cargo deny` is not installed on any runner |
| Secret in history | Open | the historical Google Lens credential is in git history; rotation is the owner's action and the finding is not suppressed |
| Input policy | Done | `clippy.toml` disallows unbounded `fs::read`/`read_to_string`; the store and tests read capped |

## Branding, docs, packaging

| Area | Status | Evidence and exact limit |
|---|---|---|
| README | Partial | describes the product honestly; no logo, no screenshots |
| Brand identity | Not started | `assets/branding/` does not exist |
| Installers | Not started | no package is generated |
| Benchmarks | Not started | no Criterion benches |