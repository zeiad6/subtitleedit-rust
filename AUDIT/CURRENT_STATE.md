# Current State — ZeidexSoft Subtitle Edit

Snapshot: 2026-12-13 UTC. Code head `1add578` on branch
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
| `cargo fmt --all --check` | PASS | Local run, exit 0; hosted CI `49062984208` `fmt` job green |
| `cargo check --workspace --all-targets --locked` | PASS | Local run, exit 0; hosted `check` jobs green on Ubuntu, Windows and macOS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS | Local run, exit 0, zero warnings; hosted `clippy` jobs green on three operating systems |
| `cargo test --workspace --locked` | PASS | Local run, exit 0; **314 tests** summed from 55 result lines. Hosted CI `49062984208` test jobs green on three operating systems |
| `cargo audit --file Cargo.lock` | PASS, with warning | Exit 0 over 404 dependencies. One allowed warning: `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192), no fixed release. **Deviation:** cargo-audit 0.23.0 has no `--locked` flag; naming the lockfile is the explicit equivalent. Hosted Security `audit` job green |
| `cargo deny check` | PASS | Local cargo-deny 0.22.3: `advisories ok, bans ok, licenses ok, sources ok`; hosted Security `deny` job green. **Deviation:** cargo-deny rejects `--locked`; `cargo deny check` reads the checked-in `Cargo.lock` |
| GitHub CI on this branch | PASS | CI `49062984208` on `1add578`: **11/11 jobs** green |
| GitHub Security on this code | PASS | Security `49061749269` on `4b18d7e`: 5/5 jobs green (gitleaks, audit, deny, CodeQL, SBOM); earlier run `49058762052` on `6ad321a` also 5/5 |
| Release dry run | PASS for builds and SBOMs | Release `49061756112` on `4b18d7e`: four target builds and SBOM green; `release` skipped because the dispatch is tagless |
| Fuzz smoke | PASS | Fuzz `49062981219` on `1add578`: `fuzz-smoke` green. The job fails on a finding (D-035), forces nightly past the workspace toolchain pin (D-036), and tests only the display range it documents (D-037) |
| Tag-gated publication | **NOT VERIFIED** | The `release` job has never run; no GitHub Release, `SHA256SUMS` or provenance attestation exists |
| SonarCloud external check | **FAIL / UNVERIFIED** | Check run `150914112783` on `4b18d7e` is `cancelled` with "last analysis has failed". Its issues API reports 0 open issues on PR #4, including the two complexity findings. No token is available to inspect the quality gate, so it is not reported as green. It is not one of the six required gates |
| Independent repository review | BLOCKED | The delegated read-only review exhausted its model quota and returned no report; Kimi K3.1 Pro was unavailable. No independent pass is claimed |

### Hosted run record

| Workflow | Run | Code | Result |
|---|---|---|---|
| CI | [49062984208](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062984208) | `1add578` | PASS, 11/11 jobs |
| Release | [49061756112](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061756112) | `4b18d7e` | PASS for four builds and SBOM; `release` skipped |
| Security | [49061749269](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49061749269) | `4b18d7e` | PASS, 5/5 jobs green (gitleaks, audit, deny, CodeQL, SBOM) |
| Fuzz | [49062981219](https://github.com/zeiad6/subtitleedit-rust/actions/runs/49062981219) | `1add578` | PASS, `fuzz-smoke` green: the first run that built and executed the target |

## Product surface

| Area | Status | Evidence / exact limit |
|---|---|---|
| Workspace | PASS | 28 members: 26 crates + CLI + desktop; edition 2024; Rust 1.100.0; `unsafe_code = "forbid"` |
| Formats | PASS for 8, **NOT IMPLEMENTED** for 421 | SRT, WebVTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC; 55 unit + 7 fixture-parity tests. The 429-identifier matrix is `FEATURE_PARITY.md` |
| Format detection | PASS | Each new format is detected from its own shape; the MPlayer2 one-cue blank-line defect is fixed and regression-tested |
| Format identity on save | PASS | Save/Save-As writes the named format, not the registry's first match for a shared extension; WebVTT, `.ssa`, MPlayer2 `.sub`, TMPlayer `.txt`, unknown and extensionless cases tested |
| Desktop shell | PASS, limited | iced app opens a file from a dialog or `SUBTITLE_RUST_OPEN_FILE`, shows a virtualized grid, and edits text; 1,859 lines, 20 tests |
| Desktop workflows | PASS, limited | Search next, replace one/all, exact timing, per-row and whole-document ±100 ms shifts, insert/delete/split/**merge**, bounded undo/redo. No recent files, autosave or configurable shortcuts |
| Desktop UX completeness | **NOT IMPLEMENTED** | No video preview, waveform, timeline, AI panel, recent-files list, autosave or keyboard-shortcut manager |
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
| Google Lens credential | BLOCKED, scope corrected | It is in the **upstream C# repository history and the ignored local `src/` tree**, not this repository's tracked history. A local scan of 76 commits across the local refs found no leaks, and hosted gitleaks is green. The upstream owner must rotate/revoke the published key |
| Secret scanning | PASS | Hosted gitleaks `49058762052` and `49061749269`; local `gitleaks detect` over 76 commits across the local refs, "no leaks found" |
| Dependency advisories | PASS with allowed warning | `cargo audit`; `ttf-parser` unmaintained, no fixed release |
| Licence policy | PASS | cargo-deny local and hosted |
| Installer/update signing | NOT IMPLEMENTED | No signed artifacts |

## Known blockers

1. **421 formats** have no implementation; eight do.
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

## Next actions, in order

1. Commit this documentation update on the branch and let CI validate it.
2. Choose the next format batch (TTML, EBU STL, SAMI, SCC are the highest-value
   remaining rows) and continue W3.
3. Add recent files, autosave/recovery, drag-and-drop and configurable keyboard
   shortcuts to the desktop shell.
4. Wire a real local ASR runtime and a media panel only when their models and
   panel surfaces can be tested on a hosted runner.
5. Produce installers and signing when certificates and platform packaging
   toolchains are available.
6. Obtain an independent review with a model/credential that can finish it.
