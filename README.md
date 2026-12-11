# Subtitle Edit — Rust Edition

A ground-up Rust reengineering of [Subtitle Edit](https://github.com/SubtitleEdit/subtitleedit)
by **ZeidexSoft**: the full professional subtitle editor, rebuilt as a Rust-only, cross-platform
desktop application with an integrated local/cloud/hybrid AI ecosystem.

## Status: engineering in progress

This repository is under active multi-agent engineering. What exists today:

- `AUDIT/` — the engineering record: repository audit, feature parity matrix, target architecture,
  migration plan, provider/AI design documents, and the benchmark evidence carried over from the
  original tree. Start with `AUDIT/REPOSITORY_AUDIT.md`.
- `src/` — the original C# implementation, kept as the read-only functional specification.
- `crates/`, `apps/` — the Rust workspace (being built).

Nothing in this README claims parity or performance that is not backed by measured results in
`AUDIT/`. See `AUDIT/IMPLEMENTATION_STATUS.md` for what is verified and what is not.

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