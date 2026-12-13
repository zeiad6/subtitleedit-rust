# Changelog

All notable changes to the Rust Edition are recorded here. The format follows
Keep a Changelog; the project is pre-1.0, so nothing is guaranteed stable yet.

## [Unreleased]

### Completion wave — 2026-12-13

#### Added

- Five formats: YouTube SBV, MicroDVD, MPlayer2, TMPlayer and LRC. The build
  now registers eight formats with round-trip and detection tests (55 unit and
  7 parity tests).
- Desktop merge and whole-document timing shift, both undoable; the desktop
  suite is now 20 tests.
- Hosted release dry runs for Linux x86_64, Windows x86_64, macOS arm64 and
  macOS x64, with both binaries, README, LICENSE, 28 per-package CycloneDX
  SBOMs and published SHA-256 values for the dry-run archives.
- CodeQL, gitleaks, cargo-audit, cargo-deny and SBOM results on GitHub-hosted
  runners, plus a fuzz smoke job that fails on a finding, bounds itself with
  libFuzzer and runs on the nightly toolchain `cargo-fuzz` requires.

#### Fixed

- The model downloader counted a buffered chunk before it reached the file,
  which could corrupt a resumed download; each chunk is flushed first.
- The desktop could not merge rows or retime the whole document.
- LRC/TMPlayer/SBV arithmetic is checked and offsets must be finite; hostile
  input cannot overflow a debug build or poison a timestamp.
- A one-cue MPlayer2 file is detected; blank trailing lines are not errors.
- The undo stack is bounded at 256 snapshots and ignores no-op edits.
- The fuzz job built with the wrong toolchain, swallowed failures and asserted
  a time-code round-trip outside its display range. It now runs on a pinned
  nightly, fails on a finding, and its first genuinely executed run passed in
  `49062981219`.

#### Known limits

- 421 of the 429 C# format identifiers are still unimplemented.
- No local ASR/OCR/TTS/translation runtime, video preview, waveform or AI panel
  executes.
- No installer or signed artifact exists, and tag-triggered publication has not
  run.
- Windows and macOS compile and test, but their desktop windows are not
  launched in CI.

### Added (earlier wave — counts and format list are historical)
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

### Fixed (earlier wave)
- Workspace passes `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` (173 tests) locally and on
  all three CI operating systems.