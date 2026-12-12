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
- `ai-orchestrator`: the gated invoker (a denial never reaches the provider),
  the router (the failure classes of the design's §10.2, with a privacy denial
  ending the walk), and an OpenAI-compatible cloud adapter - translation,
  generation and streaming - tested against a loopback server this repo starts
  itself.
- `model-manager`: the model store - SHA-256 verification streamed against the
  published vector, verified-then-rename installation, digest-conflict refusal,
  free-space/RAM/VRAM checks against caller-supplied measurements - plus the
  download path with resume, pause, cancel and truncation refused in flight,
  and the HTTP `Range` source a real download takes.
- `asr-engine`: the FAST/BALANCED/MAXIMUM ACCURACY profiles as code, carrying
  the Arabic evidence measured in this repository rather than a model card.
- Migration mappings for the original's providers: the 32 translation entries
  and the 35 STT identifiers, each fact read from the C# sources.
- Desktop application: the production shell on iced, with open/save/new,
  insert/delete/split, undo/redo, a virtualized 10,000-row grid and a text
  editor, all driving a document model that is tested without a window.

### Fixed
- Workspace passes `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` (173 tests) locally and on
  all three CI operating systems.