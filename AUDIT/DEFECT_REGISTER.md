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
| D-014 | Status documents disagreed on test count, format count and desktop size | Medium | FIXED | README, this register, `CURRENT_STATE.md`, `IMPLEMENTATION_STATUS.md`, `AGENT_TASK_REGISTRY.md` and `MASTER_COMPLETION_PLAN.md` now report **314 tests**, 8 formats and **1,859 desktop lines** from the tree at `1add578`; hosted CI `49062984208` runs the same workspace |
| D-015 | Google Lens credential was published in the upstream C# repository and exists in the ignored local `src/` tree | Critical | BLOCKED | Scope corrected: this Rust repository's tracked history is **not** the source. `gitleaks` scanned 76 commits across the local refs and found no leaks, and hosted gitleaks passed in `49058762052` and `49061749269`. The upstream credential is still exposed in the upstream project's history; only its owner can rotate/revoke it. It is not suppressed |
| D-016 | 421 of 429 C# format identifiers are unimplemented | High | OPEN | Eight formats ship with round-trip tests; the parity matrix remains the work queue |
| D-017 | Local ASR/OCR/TTS execution is not wired to any editor surface | High | OPEN | Traits, profiles and design documents exist; no local runtime is claimed to run |
| D-018 | No video preview, waveform, timeline or AI panel in the desktop shell | High | OPEN | The shell reserves layout space; these are workstreams W5–W7, not present features |
| D-019 | No platform installers or code-signed artifacts | High | OPEN | Release archives are portable directories with checksums/SBOM; installers and signing are W9 |
| D-020 | `cargo deny` and the licence policy had not run on this change | Medium | FIXED | Local cargo-deny 0.22.3 reports `advisories ok, bans ok, licenses ok, sources ok`; the hosted Security `deny` job passed in `49058762052` and `49061749269`. Deviation: cargo-deny has no `--locked` flag, so `cargo deny check` reads the checked-in `Cargo.lock` |
| D-021 | Release packaging of both binaries had not run on GitHub-hosted runners | Medium | FIXED | Tagless Release `49061756112` on `4b18d7e` built Linux x86_64, Windows x86_64, macOS arm64 and macOS x64, plus 28 per-package CycloneDX SBOMs; `49057353098` and `49058764864` are earlier proof. The archives contain both binaries, `README.md` and `LICENSE`; SHA-256 values are recorded in `FINAL_ENGINEERING_REPORT.md`. Tag-gated publication remains D-033 |
| D-022 | Windows and macOS desktop behaviour (not just compilation) is unmeasured | Medium | NOT VERIFIED | CI compiles the workspace there; only Linux has a launch smoke test |
| D-023 | iced scroll latency and the Slint alternative are unmeasured on permitted runners | Medium | BLOCKED | No window manager under Xvfb; no C++ toolchain for Slint. The iced choice remains provisional on those axes |
| D-024 | Live paid-provider calls and GPU inference are untested | High | BLOCKED | Require credentials and GPU hardware; kept out of PR validation by policy |
| D-025 | Arabic ASR quality is not measured on this Rust build | High | BLOCKED | The figures in `ASR_ENGINE_EVALUATION.md` come from the original repository's artifacts |
| D-026 | The per-format parity matrix is not machine-readable status per row | Medium | OPEN | `FEATURE_PARITY.md` lists 429 identifiers; only implemented rows are verified |
| D-027 | New LRC/TMPlayer/SBV parsers did arithmetic on unbounded integers and accepted `NaN` offsets, so hostile input could panic a debug build or poison timestamps | High | FIXED | Checked arithmetic, non-negative/non-finite rejection and the supported-time ceiling; overflow/NaN regression tests pass |
| D-028 | The model downloader's HTTP client had no TLS backend, so real `https://` model URLs could not work | High | PARTIAL | `rustls-tls` is now enabled; the feature compiles, but no external HTTPS download is exercised. A live HTTPS fixture is the remaining proof |
| D-029 | The CLI advertised convert/inspect commands it did not implement, plus a `--verbose` flag that did nothing | Medium | FIXED | Help and module docs now describe only the format list; the dead flag is removed |
| D-030 | `ttf-parser 0.25.1` is unmaintained (RUSTSEC-2026-0192) and no fixed release exists | Low | OPEN | Recorded by `cargo audit`; it is a transitive dependency of the renderer, and the audit exits 0 with the allowed warning until an upstream replacement lands |
| D-031 | The model downloader counted a chunk after `write_all` resolved but before the blocking write reached the file, so progress could be one chunk ahead of the partial file and a resumed range could duplicate bytes | High | FIXED | `e67232d` flushes each chunk before counting it; `a_pause_mid_download_keeps_the_partial_and_a_resume_completes_it` failed in hosted CI `49057354644` before the fix and passed 300 consecutive local runs, then in hosted CI `49058734977` and `49061539958` |
| D-032 | SonarCloud's external quality check failed on cognitive complexity 35 and 50 against a 30 threshold in `lrc.rs` and `app.rs` | Low | PARTIAL | `c43e74e` split LRC parsing into line/timing helpers and `4b18d7e` moved one `update` arm per method; unit and parity tests pass. The SonarCloud issues API reports **0 open issues** on PR #4, but its check run on `4b18d7e` is `cancelled` with "last analysis has failed" and no token is available to inspect the gate. Not one of the six required gates; it is not reported as green |
| D-033 | Release publication on a version tag, including `SHA256SUMS` and build provenance, has never run | Medium | NOT VERIFIED | Both Release runs were tagless dispatches; the `release` job is tag-gated and was skipped. No GitHub Release or checksum manifest has been produced. The dry-run archives are not published |
| D-034 | The desktop editor could split a row but could not merge rows or shift every cue's timing | Medium | FIXED | `4b18d7e` adds `Document::merge_with_next` and `shift_all_timing`, the Merge and All ±100 ms controls, and undo coverage; `merging_joins_the_next_row_and_undo_restores_it` and `shifting_every_row_is_all_or_nothing` pass, as does the 20-test desktop suite |
| D-035 | The fuzz smoke step ended with `\|\| true`, so a libFuzzer crash, build failure or timeout all counted as success | Medium | FIXED | `1978dae` removed `\|\| true`; `cfb745a` replaced the external 180 s `timeout` with libFuzzer's `-max_total_time=150`, which exits 0 on the time limit but stays non-zero on a crash or build error. Fuzz `49062297987` exposed D-036 immediately; the corrected job passed in `49062981219` |
| D-036 | The fuzz job could never build: the action installed stable Rust, `cargo-fuzz` needs nightly, and `rust-toolchain.toml` then overrode the nightly attempt | Medium | FIXED | `bc4d6c7` set the action to `nightly-2026-12-11`, but the repository toolchain file still won and `49062492843` failed. `9e442b7` sets job-level `RUSTUP_TOOLCHAIN=nightly-2026-12-11`, which takes precedence; the rest of CI stays on 1.100.0. Fuzz `49062619778` built and ran the target, exposing D-037; `49062981219` passed |
| D-037 | The fuzz target asserted the `Display` round-trip for every finite f64, but the printed hour field is bounded, so a negative value failed the assertion | Low | FIXED | `1add578` limits the round-trip assertion to `0..=MAX_TIME_CODE_TOTAL_MILLIS`, requires only no panic outside it, and adds `time_code_display_round_trips_only_within_its_documented_range`. This was a test-contract defect, not a crash in the parser. Fuzz `49062981219` passed with the bounded property |

## Rules for closing a row

1. Name the commit and the command that passed, or leave the row open.
2. A test that asserts the old bug cannot recur is required; a comment is not.
3. A blocker is not a pass. Rotation, credentials, hardware and installers stay
   listed until the external action is done.
4. If CI has not run the check, the row is at most `NOT VERIFIED`.
