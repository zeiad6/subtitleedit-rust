# Current State — ZeidexSoft Subtitle Edit

Snapshot: 2026-12-12, development branch `engineering/completion-wave-2`,
based on `3fc0851`. This page is the short, evidence-backed answer to "what is
actually true right now?". The deeper per-area record is
`IMPLEMENTATION_STATUS.md`; every open defect is in `DEFECT_REGISTER.md`.

Statuses: **PASS**, **FAIL**, **BLOCKED**, **NOT IMPLEMENTED**,
**NOT VERIFIED**, **IN PROGRESS**. A local pass is signal; GitHub Actions is
the authority.

## Gate results

| Gate | Status | Evidence / exact limit |
|---|---|---|
| `cargo fmt --all --check` | PASS | Local run, 2026-12-12, exit 0 |
| `cargo check --workspace --all-targets --locked` | PASS | Local run, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS | Local run after two fixes, exit 0, zero warnings |
| `cargo test --workspace --locked` | PASS | Local run, exit 0; **311 tests** summed from the result lines |
| `cargo audit --file Cargo.lock` | PASS, with warning | Exit 0. One allowed warning: `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192) with no fixed upgrade. **Deviation:** cargo-audit 0.23.0 has no `--locked` flag; naming the lockfile is the equivalent explicit form |
| `cargo deny check --locked` | NOT VERIFIED locally | cargo-deny is not installed on this host. The Security workflow installs and runs it; no result is claimed until that dispatch completes |
| GitHub Actions on this branch | NOT VERIFIED at snapshot | No push/PR yet. The previous `main` run `48932612616` was green on `3fc0851` |

## Product surface

| Area | Status | Evidence / exact limit |
|---|---|---|
| Workspace | PASS | 26 crates + CLI + desktop; edition 2024; Rust 1.100.0; `unsafe_code = "forbid"` |
| Formats | PASS for 8, **NOT IMPLEMENTED** for 421 | SRT, WebVTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC; 55 unit + 7 fixture-parity tests in the format crate. The 429-identifier matrix is `FEATURE_PARITY.md` |
| Format detection | PASS | Each new format is detected from its own shape; the MPlayer2 one-cue blank-line defect is fixed and regression-tested |
| Format identity on save | PASS | Save/Save-As writes the named format, not the registry's first match for a shared extension; WebVTT, `.ssa`, MPlayer2 `.sub`, TMPlayer `.txt`, unknown and extensionless cases tested |
| Desktop shell | PASS, limited | iced app opens a file from a dialog or `SUBTITLE_RUST_OPEN_FILE`, shows a virtualized grid, and edits text |
| Desktop workflows | PASS | Search next, replace one/all, exact timing, ±100 ms shift, insert/delete/split, bounded undo/redo; document operations have 16 tests and time parsing has 2 |
| Desktop UX completeness | **NOT IMPLEMENTED** | No video preview, waveform, timeline, AI panel, recent-files list, autosave or configurable keyboard shortcuts |
| Branding | PASS | Original SVG icon/wordmark, PNG exports, raw RGBA icon, guide; the window embeds the RGBA export |
| Release archives | IN PROGRESS | Workflow now stages CLI + desktop + README + LICENSE, plus SHA256SUMS, per-package SBOMs and provenance. A tagless dispatch is the dry run; it has not run yet |
| Installers / code signing | **NOT IMPLEMENTED** | No MSI/MSIX, dmg/pkg, AppImage/deb/rpm, or signing |
| Cloud transport | PASS for tested paths | TLS via rustls, redirects refused, 8 MiB response cap, 4 MiB request cap, 1 MiB SSE cap, incremental UTF-8; loopback tests only |
| Model store | PASS, limited | Versioned durable index, atomic write, restart/removal/corruption/tamper tests; no remote registry service |
| Downloader | PASS, limited | Bounded channel, resume, pause/cancel, 60 s stall timeout; tested against local HTTP fixtures, not a CDN |
| Local AI execution | **NOT IMPLEMENTED** | No local runtime adapter is wired; profiles are configuration |
| Live cloud providers | **NOT VERIFIED** | No paid endpoint is called in CI; the adapter is tested against the crate's loopback server |
| Arabic ASR benchmark | **NOT VERIFIED** | Figures in `ASR_ENGINE_EVALUATION.md` come from the original repository's artifacts, not this build |
| GPU inference | BLOCKED | No GPU on permitted hosted runners |
| Windows/macOS desktop runtime | **NOT VERIFIED** | CI compiles the workspace on both; only Linux launches the shell headlessly |
| Screenshot evidence | PASS, dated | `docs/screenshots/desktop-shell-1000-rows.png` is a real shell capture; it predates the search/timing rows |

## Security posture

| Item | Status | Evidence / limit |
|---|---|---|
| Gate bypass by direct adapter construction | PASS (fixed) | `3fc0851`; adapter crate-private |
| Confused-deputy approval | PASS (fixed) | `20ddc0b`; approval bound to registry entry |
| Redirect / TLS / size / UTF-8 hardening | PASS (tested) | Loopback tests; no external endpoint |
| Historical Google Lens credential | BLOCKED | Still in git history. Owner must rotate/revoke; gitleaks runs on full history |
| Secret scanning | NOT VERIFIED | `gh run list --workflow=security.yml` returns no run on any branch; gitleaks has not produced evidence yet |
| Dependency advisories | PASS with accepted warning | `cargo audit`; `ttf-parser` unmaintained, no fixed release |
| Licence policy | NOT VERIFIED | `cargo deny` not run locally |
| Installer/update signing | NOT IMPLEMENTED | No signed artifacts |

## Known blockers

1. **421 formats** have no implementation; eight do.
2. **Local ASR/OCR/TTS/translation execution** needs licensed runtimes and
   models; none is claimed.
3. **Media panels** (video, waveform, timeline) are unbuilt.
4. **Installers and signing** need per-platform toolchains and certificates.
5. **Live provider and GPU validation** need credentials and hardware the
   permitted runners do not have.
6. **The historical credential** needs owner rotation; code changes cannot
   remove it from published history.
7. **`cargo deny`** must be confirmed by the Security workflow, not inferred.
8. **Release packaging** must be confirmed by a workflow run.

## Next actions, in order

1. Commit this wave on `engineering/completion-wave-2`, push, open a PR, and
   require CI green.
2. Dispatch the Security workflow on the branch for gitleaks, audit, deny,
   CodeQL and SBOM; record the run id here.
3. Dispatch the Release workflow on the branch for its tagless packaging dry
   run, proving the CLI + desktop archives, checksums and SBOMs on a hosted
   runner without publishing a release.
4. Continue the format queue and the desktop's recent/autosave/keyboard work.
