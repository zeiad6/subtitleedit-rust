# CI Pipeline

Documents `.github/` as built and as executed. Actions are pinned to immutable
release-tag or branch-head SHAs resolved via the GitHub API on 2026-12-11.
Hosted evidence is cited by run id; a workflow existing is not evidence that it
passed.

## Workflows

| Workflow | Triggers | Jobs |
|---|---|---|
| `ci.yml` | pull request, push to `main` | fmt; check, clippy and test on Ubuntu, Windows and macOS; documentation build on Ubuntu; desktop smoke test |
| `security.yml` | weekly (Mon 04:00 UTC), manual | gitleaks full history, cargo-audit, cargo-deny, CodeQL (Rust, `build-mode: none`), SBOM |
| `fuzz.yml` | weekly (Sat 03:00 UTC), manual | fuzz smoke: each `[[bin]]` in `fuzz/Cargo.toml`; libFuzzer stops itself after 150 s, and a crash or build error fails the job |
| `release.yml` | tag `v*`, manual | build matrix (linux-x64, windows-x64, macos-arm64, macos-x64), SBOM, tag-gated `SHA256SUMS` + provenance + GitHub release |

A manual Release dispatch is a **packaging dry run**: build and SBOM run, but
the `release` job is skipped because no tag exists. That is why a green dry run
proves archives and SBOMs, not publication.

## Hosted evidence

| Workflow | Run | Commit | Result |
|---|---|---|---|
| CI | `49136578242` | `e11e96b` | 11/11 jobs green; Ubuntu check job builds docs; headless desktop smoke test passes |
| Security | `49136663258` | `e11e96b` | PASS, 5/5 jobs (gitleaks, CodeQL, audit, deny, SBOM) |
| Release | `49136674811` | `e11e96b` | four builds + SBOM green; `release` skipped |
| Fuzz | `49136669136` | `e11e96b` | PASS, `fuzz-smoke` with both targets |
| CI | `49128017078` | `ff7d84c` | 11/11 jobs green; Ubuntu check job builds docs |
| Security | `49128049884` | `ff7d84c` | PASS, 5/5 jobs |
| Release | `49128087404` | `ff7d84c` | four builds + SBOM green; `release` skipped |
| Fuzz | `49128072783` | `ff7d84c` | PASS with both targets; probes detection under every registered extension |

The media/OCR/format head `e11e96b` retains CI `49136578242`, Security
`49136663258`, Fuzz `49136669136` and Release `49136674811`. The validation head
`09d406d` retains CI `49126394929`, Security `49126560752`, Fuzz `49126572508`
and Release `49126583204`. The desktop/format wave head
`aec6987` retains CI `49102082233`, Security
`49122999067`, Fuzz `49123024289` and Release `49123039443`. The Adobe Encore
head `2197c00` retains CI `49085653022`, Security
`49085718915`, Fuzz `49085718211` and Release `49085718407`. Earlier heads
retain their own evidence: EBU STL at `32cc053` (CI
`49083172507`, Security `49083174937`, Fuzz `49083177610`, Release
`49083180378`), `e9ff353` (CI
`49081419760`, Security `49081518628`, Fuzz `49081521613`, Release
`49081525292`), its writer corrections at `159842a` (CI `49082307014`, Security
`49082310819`, Fuzz `49082314322`, Release `49082317718`), SCC at `174372a`
(CI `49078111808`, Security `49078119911`, Fuzz `49078122366`, Release
`49078124977`), Avid STL at `851aeed` (CI `49076318065`, Security
`49076326194`, Fuzz `49076328565`, Release `49076331172`) and EBU-TT-D at
`45ca6d6` (CI `49074294291`, Security `49074299908`, Fuzz `49074302261`,
Release `49074304841`). The fuzz job only
became real earlier in this wave: `49062297987` and `49062492843` failed once
the swallowed failure was removed, `49062619778` was the first run to build and
execute the target, and `49062981219` is the first green run.

## Pinned actions (SHA → version)

| Action | SHA | Version |
|---|---|---|
| actions/checkout | 3d3c42e5aac5ba805825da76410c181273ba90b1 | v7.0.1 |
| actions/cache | 55cc8345863c7cc4c66a329aec7e433d2d1c52a9 | v6.1.0 (available; Swatinem/rust-cache used instead) |
| actions/upload-artifact | cf430e030ddbb5b0abf93d22962f4752f3646cd9 | v7.0.2 |
| actions/download-artifact | 9000827ccba6bdab643e8b6fd33ac0654aef8333 | v8.0.2 |
| Swatinem/rust-cache | 2201cc584a476d1b508be977bbe4b7d1c7a52e9c | v2.9.3 |
| github/codeql-action (init/analyze) | ffc7fcb0bf2af26a8781c331b5da2f3c9cbe7a2e | v4.39.6 |
| gitleaks/gitleaks-action | e0c47f4f8be36e29cdc102c57e68cb5cbf0e8d1e | v3.0.0 |
| taiki-e/install-action | 6b1983e84476c97f6b18dcdbcd440e2c7b9cb579 | v2.91.0 |
| ncipollo/release-action | 339a81892b84b4eeb0f6e744e4574d79d0d9b8dd | v1.21.0 |
| actions/attest-build-provenance | 4d101475d8b20a2381f78447822ac1eab6504dd8 | v4.2.2 |
| dtolnay/rust-toolchain | e3de266d830a87de7ef0d2a8fd0427848d6e58f1 | `stable` branch pin 2026-12-11 (branch action; re-pin on updates) |

Note: `dtolnay/rust-toolchain` publishes branch refs, not release tags; the SHA
pins the branch head as of the date above. `rust-toolchain.toml` (1.100.0) is
the authoritative toolchain pin for the workspace and overrides whatever the
action installs. The fuzz job is the exception: it sets
`RUSTUP_TOOLCHAIN=nightly-2026-12-11` at job level, which takes precedence over
the file and gives `cargo-fuzz` the nightly it requires.

## Permissions model

- Top-level `permissions: contents: read` in every workflow.
- `codeql` adds `security-events: write`; `release` adds `id-token: write` and
  `attestations: write` for provenance.
- No workflow uses `pull_request_target`; no secrets are referenced except the
  automatic `GITHUB_TOKEN`.

## Security scans

gitleaks → secrets (config in `.gitleaks.toml`); cargo-audit → RUSTSEC
advisories; cargo-deny → licences/bans/sources (config in `deny.toml`); CodeQL
→ static analysis; cargo-cyclonedx → SBOM.

`cargo audit --locked` and `cargo deny check --locked` from the original brief
are not valid invocations: cargo-audit 0.23 and cargo-deny reject `--locked`.
The workflows run `cargo audit --file Cargo.lock` and `cargo deny check`, both
reading the checked-in lockfile.

## Packaging

Windows uses PowerShell `Compress-Archive` because the image has no `zip`
binary. Linux and macOS produce `.tar.gz`. Both binaries, README, LICENSE and
28 per-package SBOMs were verified from run `49061756112`; run `49136674811`
at `e11e96b` rebuilt all four targets and the SBOM set, with `49128087404` on
`ff7d84c`, `49126583204`, `49123039443`, `49085718407`, `49083180378`,
`49082317718`, `49081525292` and `49078124977` as earlier proof.

## Not verified

- Tag-triggered publication: the `release` job has never run.
- Fuzz duration and coverage: the smoke run is a bounded check, not a campaign.
- macOS x64 uses `macos-15-intel`; availability at a future release date is not
  guaranteed.
- No installer (MSI/MSIX, dmg/pkg, AppImage/deb/rpm) is built.
