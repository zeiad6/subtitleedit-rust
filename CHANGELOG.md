# Changelog

All notable changes to the Rust Edition are recorded here. The format follows
Keep a Changelog; the project is pre-1.0, so nothing is guaranteed stable yet.

## [Unreleased]

### Added
- Cargo workspace: 26 crates + CLI + desktop stub, toolchain pinned to 1.100.0,
  workspace lints (clippy `-D warnings`), rustfmt config.
- GitHub CI: fmt/clippy/test/check across ubuntu+windows+macos; security scans
  (gitleaks, cargo-audit, cargo-deny, CodeQL, SBOM); fuzz smoke; release
  automation with provenance attestation and SHA-256 checksums. All actions
  pinned to verified SHAs.
- Security policy and tooling: `deny.toml` (GPL/LGPL/CC-BY-NC deny-by-default),
  `.gitleaks.toml`, `clippy.toml` (untrusted-input rules), `SECURITY.md`.
- `subtitle-formats`: SubRip (.srt), WebVTT (.vtt) and SubStation Alpha
  (.ass/.ssa) parsers and writers, ported from the C# implementation and
  verified against the original repository's own fixture files.
- `ai-orchestrator`: the eight provider traits from
  `AUDIT/AI_PROVIDER_ARCHITECTURE.md` §5 with contract tests, plus the privacy
  gate (destination classification, offline hard-block, loopback exemption).
- `database`, `settings`, `gpu-runtime`, `subtitle-engine`, `application`
  crate skeletons.

### Fixed
- Workspace passes `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` (173 tests) locally and on
  all three CI operating systems.