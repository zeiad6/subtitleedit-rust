# Defect Register — ZeidexSoft Subtitle Edit

This is the authoritative list of known defects and gaps. A defect is
**FIXED** only when the cited test or CI run passes on the commit named; a
mitigation without a test is **PARTIAL**. Nothing here is closed because it
was reported by an agent.

States: `OPEN`, `IN_PROGRESS`, `FIXED`, `PARTIAL`, `BLOCKED`, `NOT VERIFIED`.

| ID | Defect | Severity | State | Evidence / remaining action |
|---|---|---|---|---|
| D-001 | `OpenAiCompatibleProvider` was publicly constructible, so callers could bypass the privacy gate | Critical | FIXED | `3fc0851` makes the adapter crate-private and exposes it only through `registry_entry`; bypass regression tests pass |
| D-002 | The invoker approved a caller-supplied closure, not the provider that executed it (confused deputy) | Critical | FIXED | `20ddc0b` binds the registry entry's adapter to the approval; 9 invoker tests pass |
| D-003 | Discovery treated an unrecognised endpoint as local and treated `localhost`/`127.` without verification | Critical | FIXED | `cbcf1a1`; classifier tests cover unknown schemes, names and address forms |
| D-004 | Redirects were followed without a second gate decision; no TLS backend was enabled | High | FIXED | `Policy::none()` and `rustls-tls`; a redirect test proves the target is never contacted |
| D-005 | HTTP bodies, SSE lines and request sizes were unbounded | High | FIXED | 8 MiB response, 4 MiB request, 1 MiB SSE buffer; oversized-input tests pass |
| D-006 | Streaming decoded each chunk with lossy UTF-8, corrupting split multibyte characters | High | FIXED | `Utf8StreamDecoder`; split-Arabic and malformed-UTF-8 tests pass |
| D-007 | The model-store index lived only in memory | High | FIXED | Versioned `index.json`, atomic replace plus fsync; restart/removal/corrupt-index/tampered-path tests pass |
| D-008 | The downloader used an unbounded channel and could not wake a stalled read on cancel | High | FIXED | Bounded channel (4), 60 s chunk timeout, `DownloadError::Stalled`; downloader tests pass |
| D-009 | Model paths could escape the store directory | High | FIXED | `cbcf1a1`; validated id/version paths and traversal tests |
| D-010 | A desktop Save-As ignored the chosen extension and wrote the previous format | High | FIXED | `save_as` resolves the writer by extension, writes first, then commits path/format; tests cover WebVTT, `.ssa`, unknown and extensionless paths |
| D-011 | Formats sharing `.sub`/`.txt` were written back with the registry's first match (MPlayer2 or TMPlayer could become MicroDVD or MPlayer2) | High | FIXED | Writer identity is name plus extension; a Save-As that keeps the document's own extension keeps its format. MPlayer2 `.sub` and TMPlayer `.txt` tests pass |
| D-012 | A one-cue MPlayer2 file was never detected because the trailing blank line counted as an error | Medium | FIXED | Blank lines are skipped; desktop integration test loads and saves the fixture |
| D-013 | The undo stack grew without limit and recorded no-op edits | Medium | FIXED | 256-snapshot cap and no-op guard; bounded-stack test passes |
| D-014 | Status documents disagreed on test count, format count and desktop size | Medium | FIXED | README, this register, `CURRENT_STATE.md`, `IMPLEMENTATION_STATUS.md`, `AGENT_TASK_REGISTRY.md` and `MASTER_COMPLETION_PLAN.md` now report 311 tests, 8 formats and 1,671 desktop lines from the tree |
| D-015 | Historical Google Lens credential remains in git history | Critical | BLOCKED | The owner must rotate/revoke it; deleting the file does not remediate history. The finding is not suppressed and gitleaks runs on the full history |
| D-016 | 421 of 429 C# format identifiers are unimplemented | High | OPEN | Eight formats ship with round-trip tests; the parity matrix remains the work queue |
| D-017 | Local ASR/OCR/TTS execution is not wired to any editor surface | High | OPEN | Traits, profiles and design documents exist; no local runtime is claimed to run |
| D-018 | No video preview, waveform, timeline or AI panel in the desktop shell | High | OPEN | The shell reserves layout space; these are workstreams W5–W7, not present features |
| D-019 | No platform installers or code-signed artifacts | High | OPEN | Release archives are portable directories with checksums/SBOM; installers and signing are W9 |
| D-020 | `cargo deny` and the licence policy have not run on this change locally | Medium | NOT VERIFIED | The tool is absent locally; the Security workflow installs it. CI is the authority |
| D-021 | Release packaging of both binaries has not run on GitHub-hosted runners | Medium | NOT VERIFIED | The workflow now has a tagless `workflow_dispatch` dry run; it is still unproven until that run completes |
| D-022 | Windows and macOS desktop behaviour (not just compilation) is unmeasured | Medium | NOT VERIFIED | CI compiles the workspace there; only Linux has a launch smoke test |
| D-023 | iced scroll latency and the Slint alternative are unmeasured on permitted runners | Medium | BLOCKED | No window manager under Xvfb; no C++ toolchain for Slint. The iced choice remains provisional on those axes |
| D-024 | Live paid-provider calls and GPU inference are untested | High | BLOCKED | Require credentials and GPU hardware; kept out of PR validation by policy |
| D-025 | Arabic ASR quality is not measured on this Rust build | High | BLOCKED | The figures in `ASR_ENGINE_EVALUATION.md` come from the original repository's artifacts |
| D-026 | The per-format parity matrix is not machine-readable status per row | Medium | OPEN | `FEATURE_PARITY.md` lists 429 identifiers; only implemented rows are verified |
| D-027 | New LRC/TMPlayer/SBV parsers did arithmetic on unbounded integers and accepted `NaN` offsets, so hostile input could panic a debug build or poison timestamps | High | FIXED | Checked arithmetic, non-negative/non-finite rejection and the supported-time ceiling; overflow/NaN regression tests pass |
| D-028 | The model downloader's HTTP client had no TLS backend, so real `https://` model URLs could not work | High | PARTIAL | `rustls-tls` is now enabled; the feature compiles, but no external HTTPS download is exercised. A live HTTPS fixture is the remaining proof |
| D-029 | The CLI advertised convert/inspect commands it did not implement, plus a `--verbose` flag that did nothing | Medium | FIXED | Help and module docs now describe only the format list; the dead flag is removed |
| D-030 | `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192) and no fixed release exists | Low | OPEN | Recorded by `cargo audit`; it is a transitive dependency of the renderer, and the audit exits 0 with the allowed warning until an upstream replacement lands |

## Rules for closing a row

1. Name the commit and the command that passed, or leave the row open.
2. A test that asserts the old bug cannot recur is required; a comment is not.
3. A blocker is not a pass. Rotation, credentials, hardware and installers stay
   listed until the external action is done.
4. If CI has not run the check, the row is at most `NOT VERIFIED`.
