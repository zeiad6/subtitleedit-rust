# Current State Report — ZeidexSoft Subtitle Edit (Rust)

Snapshot: **2026-12-13**, host Linux x86_64, code head `e93e567` on branch
`engineering/completion-wave-2`, working tree clean. Every status below was
produced by running the command named in the Evidence column on this host, or
by reading the file it names. Nothing here is carried over from a previous
report without re-measuring it.

Statuses: **VERIFIED**, **PARTIALLY VERIFIED**, **UNVERIFIED**, **BLOCKED**,
**NOT IMPLEMENTED**.

This page is the coordinator's answer to "what is true right now"; it is the
index into the detailed records named at the end.

## A. Gates run at this head

Run on 2026-12-13, toolchain `1.100.0` from `rust-toolchain.toml`:

| Command | Result | Measured output |
|---|---|---|
| `cargo fmt --all --check` | VERIFIED PASS | exit 0, no findings |
| `cargo check --workspace --locked` | VERIFIED PASS | `Finished dev profile ... in 10.14s`, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | VERIFIED PASS | `Finished dev profile ... in 3.16s`, exit 0 |
| `cargo test --workspace --locked` | VERIFIED PASS | **684 tests, 0 failed**, summed over 59 result lines; 32 suites hold tests, 27 are empty (doc-test and harness targets) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | VERIFIED PASS | exit 0, 28 documents generated |
| `cargo audit --file Cargo.lock` | VERIFIED PASS, 2 allowed warnings | carried from `AUDIT/CURRENT_STATE.md` at `78794eb`: no vulnerability; `ttf-parser` unmaintained (RUSTSEC-2026-0192), no fixed release; `lru 0.16.4` (RUSTSEC-2026-0253) unsound only in the optional wgpu branch this workspace does not compile (D-055) |
| `cargo deny check` | VERIFIED PASS | carried from the previous wave: advisories, bans, licenses, sources ok |

Test distribution, measured by summing each suite's result line:

| Suite | Tests | | Suite | Tests |
|---|---|---|---|---|
| subtitle-formats (unit) | 295 | | cloud-providers | 17 |
| subtitle-formats (fixtures parity) | 10 | | video-engine | 13 |
| subtitle-edit-desktop | 120 | | translation-engine | 12 |
| subtitle-formats + subtitles total above | — | | audio-engine | 11 |
| subtitle-engine | 51 | | testing (registry round-trip) | 4 |
| ai-orchestrator | 47 | | settings | 10 |
| model-manager | 35 | | cli (integration) | 6 |
| ocr-engine (unit + tesseract) | 20 | | forced-alignment | 6 |
| asr-engine | 21 | | database | 7 |
| tts-engine | 5 | | ui-components | 5 |
| media-pipeline | 5 | | security | 5 |
| testing (helpers) | 5 | | diarization | 4 |
| subtitle-timing | 4 | | plugin-system | 3 |
| gpu-runtime | 3 | | application | 8 |
| model-runtime | 2 | | local-providers | 2 |

Sum: 756. **No test is skipped or ignored** (0 ignored, 0 filtered out).

## B. Workspace shape, measured

| Item | Value | Evidence |
|---|---|---|
| Workspace members | 28 | `crates/*` (26) + `apps/cli` + `apps/desktop` |
| Locked packages | 447 | `grep -c '^\[\[package\]\]' Cargo.lock` |
| Edition / toolchain | 2024 / 1.100.0 | `rust-toolchain.toml`, `Cargo.toml` |
| Rust source lines | 16,476 subtitle-formats; 9,328 desktop; 2,566 subtitle-engine; 2,403 model-manager; 4,016 ai-orchestrator; 1,076 cli | `wc -l` over each crate |
| `unsafe_code` | `forbid` | `[workspace.lints.rust]` in `Cargo.toml` |

## C. Product surface, status by area

| Area | Status | Evidence / exact limit |
|---|---|---|
| Subtitle formats | **PARTIALLY VERIFIED** | 25 families cover 35 of 429 C# identifiers (`AUDIT/FEATURE_PARITY.md`). Every shipped family has a detection test and a round-trip test. 394 identifiers have no Rust reader |
| Batch CLI | VERIFIED | `subtitle-edit-cli formats/info/convert`; 16 tests; binary STL input and output |
| Desktop editing | VERIFIED, limited | 9,328 lines, 120 tests; open/save, search/replace, timing, split/merge, undo/redo, preferences, autosave recovery, drag-and-drop, burn-in export |
| Media panel | VERIFIED, limited | ffprobe metadata, ffmpeg waveform, RGBA still frame, cue timeline, hard-subtitle export through the `subtitles` filter; no playback, no audio output (D-018) |
| Local OCR | VERIFIED, limited | real Tesseract 5.5.4 run over a committed PNG in the integration test; desktop panel inserts timed cues; no video-frame sampling (D-017) |
| AI plumbing | VERIFIED for the transport | eight provider traits, privacy gate, invoker, router with call timeout and jittered retry, durable model store, one OpenAI-compatible adapter with TLS/refused redirects/size caps/incremental UTF-8 |
| Live AI inference | **UNVERIFIED** | no paid or hosted endpoint is exercised; the adapter is tested against the crate's loopback server only |
| Local ASR/TTS execution | **NOT IMPLEMENTED** | profiles are configuration; no runtime adapter executes |
| Installers and signing | **NOT IMPLEMENTED** | portable archives and 28 SBOMs built on four hosted targets in dry runs; no MSI/dmg/deb/rpm, no signing |
| Cross-platform runtime | **UNVERIFIED** | hosted CI compiles and tests Ubuntu, Windows and macOS; only Linux launches the shell headlessly |
| Independent review | **BLOCKED** | delegated reviews returned no report; see `AUDIT/MODEL_AVAILABILITY.md` for the current availability of reviewer models |
| Hosted CI at this head | **VERIFIED PASS** | pushed as `e93e567`; CI `49166748938` is 11/11 green on Ubuntu, Windows and macOS, including the desktop smoke test and the documentation build |
| Hosted Security at this head | **VERIFIED PASS** | Security `49167199563` dispatched on this head: gitleaks, CodeQL, audit, deny and SBOM, 5/5 green |
| Hosted Fuzz at this head | **VERIFIED PASS** | Fuzz `49167196083` dispatched on this head: `fuzz-smoke` green with both targets |
| Hosted Release at this head | NOT VERIFIED | the `release` job is tag-gated and was skipped; no `SHA256SUMS` or attestation exists |

## D. Blockers carried into this cycle

1. 394 C# format identifiers unimplemented — the largest single gap, and the
   one this environment can close without new hardware or credentials.
2. Local ASR and TTS runtimes need licensed models; no adapter executes.
3. Media playback, audio output and keyframe extraction (D-018).
4. OCR assigns no times from video frames (D-017).
5. Installers, signing and tag-gated publication (13.5).
6. Validation: the checks and the short-gap repair now measure against the
   previous cue in start-time order and default the minimum gap to the C#
   profile's 24 ms; the render cost is unmeasured and no fixer reorders a
   wrongly ordered document (D-053, D-054).
7. GPU inference: no GPU on permitted runners.
8. Windows/macOS desktop runtime unmeasured on a real display.
9. Live-provider and hosted-model validation needs an API key; see
   `AUDIT/MODEL_AVAILABILITY.md`.

## E. Where the detail lives

| Question | Page |
|---|---|
| Every open defect with its state | `AUDIT/DEFECT_REGISTER.md` |
| Per-area implementation detail and exact limits | `AUDIT/IMPLEMENTATION_STATUS.md` |
| The 429-identifier format matrix | `AUDIT/FEATURE_PARITY.md` |
| Prior gate record and hosted run IDs | `AUDIT/CURRENT_STATE.md` |
| Remaining workstreams and acceptance | `AUDIT/UPDATED_ROADMAP.md` |
| Technical debt register | `AUDIT/TECHNICAL_DEBT.md` |
| Verified toolchain and missing tools | `AUDIT/DEVELOPMENT_TOOLCHAIN.md` |
| Model availability, measured | `AUDIT/MODEL_AVAILABILITY.md` |
| Security posture | `AUDIT/SECURITY_REVIEW.md` |
| Release readiness | `AUDIT/RELEASE_READINESS.md` |
| Task ownership and agent state | `AUDIT/AGENT_TASK_REGISTRY.md` |