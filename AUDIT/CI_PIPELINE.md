# CI Pipeline

Documents `.github/` as built. Nothing has run on GitHub yet — every claim about
workflow behavior is UNVERIFIED until the first push. Actions are pinned to
immutable release-tag SHAs resolved via the GitHub API on 2026-12-11.

## Workflows

| Workflow | Triggers | Jobs |
|---|---|---|
| `ci.yml` | pull_request, push to main | fmt (ubuntu), clippy / test / check on ubuntu + windows + macos (fail-fast: off) |
| `security.yml` | weekly (Mon 04:00 UTC), manual | gitleaks full-history, cargo-audit, cargo-deny, CodeQL (rust, manual build), SBOM (cargo cyclonedx) |
| `fuzz.yml` | weekly (Sat 03:00 UTC), manual | fuzz smoke: each `[[bin]]` in fuzz/Cargo.toml, 180 s × 100k runs |
| `release.yml` | tag `v*`, manual | build matrix (linux-x64, windows-x64, macos-arm64, macos-x64), SBOM, SHA256SUMS, build provenance attestation, GitHub release |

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
the authoritative toolchain pin and overrides whatever the action installs.

## Permissions model

- Top-level `permissions: contents: read` in every workflow.
- `codeql` job adds `security-events: write`; `release` job adds
  `id-token: write` + `attestations: write` for provenance attestation.
- No workflow uses `pull_request_target`; no secrets are referenced except the
  automatic `GITHUB_TOKEN`.

## Security scans

gitleaks → secrets (config at .gitleaks.toml); cargo-audit → RUSTSEC advisories;
cargo-deny → licenses/ban list (config at deny.toml; GPL/LGPL/CC-BY-NC deny-by-default
per AUDIT/SECURITY_BASELINE.md); CodeQL → static analysis; cargo cyclonedx → SBOM.

## UNVERIFIED

- No workflow has executed; YAML validity was checked locally with
  `python3 -c "yaml.safe_load(...)"` for all five files, but semantics (step
  correctness, runner availability, tool versions) are unproven.
- macOS x64 uses `macos-13`; whether that runner image is still offered by
  GitHub at release time is UNVERIFIED.
- Windows zip step requires `zip` on the runner (present on windows-latest images;
  not re-verified here).