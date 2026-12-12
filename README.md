# Subtitle Edit — Rust Edition

A ground-up Rust reengineering of [Subtitle Edit](https://github.com/SubtitleEdit/subtitleedit)
by **ZeidexSoft**: the full professional subtitle editor, rebuilt as a Rust-only, cross-platform
desktop application with an integrated local/cloud/hybrid AI ecosystem.

## Status: engineering in progress

What exists today, verified by CI (ubuntu + windows + macos, all jobs green):

- **Rust workspace** — 26 crates + CLI + desktop stub, toolchain pinned, 173 tests green.
  `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass.
- **Subtitle formats** — SubRip (.srt), WebVTT (.vtt) and SubStation Alpha (.ass/.ssa)
  parse + emit, ported from the C# implementation and round-tripped against the original
  repository's own fixtures. 423 of 429 formats remain (see `AUDIT/FEATURE_PARITY.md`).
- **AI runtime** — the eight provider traits and the privacy gate (local-only / cloud-only /
  hybrid routing with a hard offline block) exist with contract tests; no inference runtime
  is wired yet.
- **CI/CD** — fmt/clippy/test/check on three OSes, security scans (gitleaks, cargo-audit,
  cargo-deny, CodeQL, SBOM), fuzz smoke, release automation; actions pinned to verified SHAs.
- `AUDIT/` — the engineering record. Start with `AUDIT/REPOSITORY_AUDIT.md`; the honest
  status of what is *not* done is in `AUDIT/FINAL_ENGINEERING_REPORT.md`.
- `src/` — the original C# implementation, kept as the read-only functional specification.

No benchmark or accuracy claim is made that is not backed by a measured result in `AUDIT/`.

## What the finished product must be

- The complete subtitle editing capability of the original, including its 400+ format parsers
  (see `AUDIT/FEATURE_PARITY.md` for the tracked matrix).
- Three AI execution modes — local only, cloud only, and hybrid — under one provider
  abstraction, with a hard privacy gate: `LOCAL DATA NEVER LEAVES THIS DEVICE`.
- Arabic-first speech recognition with reproducible benchmarks, plus VAD, diarization, forced
  alignment, word-level timestamps, OCR of image-based subtitles, translation, and TTS.
- Cross-platform: Windows, Linux, macOS.

## License

MIT, like the upstream project — see `LICENSE` and the third-party/model license notes.