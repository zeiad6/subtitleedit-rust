# Wave 8 Task Registry — 2026-12-17

**Baseline:** `2daf8af`  
**Coordinator branch:** `engineering/wave8-master`  
**Coordinator active head before agent work:** `02df48f`  
**Local baseline:** fmt/check/clippy/test/audit/deny PASS; test totals **1124 passed, 0 failed, 0 ignored over 63 lines**; rustdoc failure fixed at `d8e1d91`; gitleaks locally PASS with official 8.30.1.  
**Model policy:** NVIDIA-hosted models only; `moonshotai/*` and `z-ai/*` prohibited. Catalog cost listing alone is not treated as verified context/rate information.

## State legend

`NOT_STARTED`, `IN_PROGRESS`, `BLOCKED`, `REVIEW_REQUIRED`, `TESTING`, `COMPLETED`, `SUPERSEDED`.

## Completed by coordinator

| ID | Task | State | Evidence |
|---|---|---|---|
| W8-00 | Fresh local baseline | COMPLETED | `AUDIT/WAVE8_BASELINE.md`; `/tmp/opencode/subtitleedit-baseline/summary.txt` |
| W8-01 | Restore rustdoc gate | COMPLETED | `d8e1d91`; full `cargo doc --workspace --no-deps --locked` exit 0 |

### Final coordinator gate on `engineering/wave8-master`

Authoritative logs:
- `/tmp/opencode/final-integration-gate3/all-output.log` — stage exits: `fmt=0`, `clippy=0`, `test=0`, `doc=0`, `audit=0`, `deny=0`, `gitleaks=0`.
- `/tmp/opencode/final-integration-gate3-fixed/full-test-rerun.log` — full rerun after the final process-group fix.

Final test totals: **1176 passed, 0 failed, 0 ignored across 64 `test result:` lines**. The panic messages in the log are intentional `boom in the media pool` regression payloads used by `a_panicking_blocking_task_carries_its_payload_into_the_error`; the suites report `ok`.

Legitimate environment skips (not passed silently, not counted as coverage):
- `skipping the whisper.cpp test: whisper-cli is not installed`.
- Real audio/video playback hardware was not exercised.

## Implementation wave A

| ID | Task | Owner/model | State | Exact write ownership | Acceptance |
|---|---|---|---|---|---|
| W8-02 | Format parity batch: implement selected unimplemented C# families with detection, parse, serialize, round-trip, negative tests | Agent 02 / `nvidia/nemotron-3-ultra-550b-a55b` | COMPLETED for merged slice; full 429-identifier parity remains open | branch `engineering/wave8-formats`; commit `bc51651` merged; `crates/subtitle-formats/**` only | `cargo fmt --all --check`, `cargo clippy -p subtitle-formats -- -D warnings`, `cargo test -p subtitle-formats --locked`, capability matrix regenerated if registrations change; no registry drift test bypass |
| W8-03 | Wire and verify local ASR/TTS adapters at engine/local-provider level, with real fake-tool tests and typed failures | Agent 03 / `nvidia/nemotron-3.5-super-vl-120b-a12b` | COMPLETED | Worktree `/tmp/opencode/subtitleedit-w8-asr-tts`; branch `engineering/wave8-asr-tts`; `crates/asr-engine/**`, `crates/tts-engine/**`, `crates/local-providers/**` only | `cargo test -p asr-engine -p tts-engine -p local-providers --locked`, `cargo clippy` owned crates `-D warnings`; no shell injection; no fabricated runtime claims; external tools unavailable must fail/skip only through the repo's existing external-tool helper |
| W8-04 | Arabic/English localization and RTL desktop shell for existing controls | Agent 04 / `nvidia/qwen/qwen4-35b-a3b` | PARTIAL: catalogue/RTL foundation merged `0d33268`; desktop status/view wiring remains open | branch `engineering/wave8-ui-rtl`; `apps/desktop/**`, `crates/ui-components/**` only | locale parity tests for EN/AR, new UI message tests, desktop suite passes, clippy `-D warnings`; RTL verified by component/state tests and screenshot evidence where feasible; no hidden hardcoded strings |
| W8-05 | Feasibility and implementation of media playback/audio output engine | Agent 05 / `nvidia/stepfun-ai/step-5-preview` | COMPLETED for merged fake-sink/engine slice; real hardware playback and continuous video decode remain UNVERIFIED/not implemented | branch `engineering/wave8-media-playback`; commit `d005c93` merged; `crates/audio-engine/**`, `crates/video-engine/**`, `crates/media-pipeline/**` only | buffer/seek/decode tests with fake ffmpeg seams already used by repo; no UI edits; dependency additions must be justified and reported before coordinator approval; real hardware playback must be explicitly marked UNVERIFIED if unavailable |
| W8-06 | OCR engine hardening and reproducible benchmark gaps | Agent 06 / `nvidia/qwen/qwen4-35b-a3b` | COMPLETED for merged slice; mixed-script quality remains host/model-dependent | branch `engineering/wave8-ocr`; commit `9d39f5d` merged; `crates/ocr-engine/**` only | OCR tests pass, timeout/cancel/caps preserved; Arabic and mixed-language tests with licensed/fake or clearly-sourced fixtures; no claims from unavailable models |
| W8-07 | Performance benchmark suite and measurements | Agent 07 / `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | REVIEW_REQUIRED; do not integrate uncommitted harness without coordinator reproduction | Own worktree `engineering/wave8-benchmarks`; new `benches/**` only | `cargo test --workspace --locked` unaffected; benchmarks compile/run locally or are explicitly marked UNAVAILABLE; measured hardware and dataset recorded; no unmeasured speed claims |
| W8-08 | Fresh security and dependency review | Agent 08 / `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | COMPLETED for merged slice; `lru` advisory remains reported/open outside resolved feature graph | branch `engineering/wave8-security`; report `crates/security/WAVE8_SECURITY_REVIEW.md`; ffmpeg process-group fix merged | `cargo audit --file Cargo.lock`, `cargo deny check`, gitleaks with official local binary; any new dependency reviewed for advisories/license/source; no hidden findings |
| W8-09 | Testing, CI and packaging readiness without paid runners or publication | Agent 09 / `nvidia/minimaxai/minimax-m3.1-flash` | COMPLETED for local validator/workflow hardening; packaging readiness remains unverified | branch `engineering/wave8-ci`; commit `14433c2` merged; `.github/workflows/**`, NEW `scripts/validation/**` only | workflows parse; local dry-run script distinguishes pass/fail/skip/unavailable; no GitHub Actions run is required for local completion; no release publication or merge to main |

## Integration

| ID | Task | Owner | State |
|---|---|---|---|
| W8-10 | Central integration, conflict resolution, full local gate, documentation reconciliation | Coordinator `nvidia/stepfun-ai/step-5-preview` | COMPLETED locally; hosted CI remains UNVERIFIED |

## Deliberate exclusions and blockers

- No merge to `main`, no tag push, no GitHub Release, no production deployment without explicit user authorization.
- Hosted GitHub Actions results cannot be fetched via GitHub API in this environment; hosted CI is not claimed as Wave 8 evidence.
- Live paid providers, GPU hardware, Windows/macOS runtime, and Arabic ASR model downloads requiring licenses remain BLOCKED/UNVERIFIED unless credibly available locally.
- No agent may modify another agent's owned paths or shared coordinator files (`Cargo.toml`, `Cargo.lock`, `AUDIT/WAVE8_*`, root `AGENTS.md`, workflows except W8-09).

## Resource rule

Each agent uses its own Git worktree and own default Cargo target directory. Concurrent Cargo commands are limited by the coordinator. Agents must not run `cargo` in `/root/Downloads/subtitleedit-rust` or another agent's worktree.