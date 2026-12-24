# Wave 8 Baseline — 2026-12-17

**Baseline commit:** `2daf8af38fbbe7f38479ca8341ad50498669200d`  
**Working branch:** `engineering/wave8-master` created by coordinator  
**Inspection tree:** `/tmp/opencode/subtitleedit-wave8`  
**Shared repo:** `/root/Downloads/subtitleedit-rust`  
**Parent baseline:** `engineering/wave4-integration` at `2daf8af`  
**Origin/main:** `54361ae27f21deae8704af7ee69898578a92261e`

This file records locally reproduced evidence, not prior audit claims.

## Environment

- OS: Linux `aarch64`, PRoot environment.
- Toolchain: `cargo 1.99.1` and `rustc 1.99.1` from default stable; project gates were executed with `RUSTUP_TOOLCHAIN=1.100.0`, matching `rust-version = "1.100.0"`.
- Available toolchains include `1.100.0-aarch64-unknown-linux-gnu`.
- `cargo-audit`, `cargo-deny`, and gitleaks are installed locally.
- A fresh official gitleaks binary was installed at `/root/.local/bin/gitleaks`; the pre-existing `/usr/local/bin/gitleaks` was a zero-byte non-executable local artifact and was not treated as a repository failure.
- Official gitleaks artifact: `gitleaks_8.30.1_linux_arm64.tar.gz`, SHA-256 `e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080`, published from `https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1`.
- FFmpeg `8.0.1` and Tesseract `5.5.0` were available when the local gate was run.

## Local gate results at `2daf8af`

Evidence directory: `/tmp/opencode/subtitleedit-baseline/`.

| Gate | Command | Result | Measured evidence |
|---|---:|---|---|
| Formatting | `cargo fmt --all -- --check` | PASS | exit 0, no findings |
| Type/compile | `cargo check --workspace --all-targets --locked` | PASS | exit 0 |
| Lint | `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS | exit 0, zero warnings |
| Tests | `cargo test --workspace --locked --no-fail-fast` | PASS | exit 0; parsed from 63 `test result:` lines: **1124 passed, 0 failed, 0 ignored** |
| Documentation | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | FAIL | two broken intra-doc links: `crates/diarization/src/lib.rs:14` and `crates/asr-engine/src/vad.rs:3` |
| Advisory DB | `cargo audit --file Cargo.lock` | PASS with 2 allowed warnings | scanned 449 crate dependencies; RUSTSEC-2026-0192 `ttf-parser 0.25.1` unmaintained, no fixed release; RUSTSEC-2026-0253 `lru 0.16.4` unsound, upgrade `>=0.18.2` |
| Licenses/bans/sources | `cargo deny check` | PASS | `advisories ok, bans ok, licenses ok, sources ok` |
| Secret scan | `gitleaks git --log-opts=HEAD` | UNAVAILABLE at first run | `/usr/local/bin/gitleaks` was zero-byte. With official `8.30.1`, re-run scanned **261 commits**, ~5.93 MB, **no leaks found** |

The documentation failure was reproduced locally after the initial baseline and fixed in `d8e1d91`.

## Wave 8 documentation-gate repair

`d8e1d91` changed two doc comments only:

- `crates/diarization/src/lib.rs`: linked `audio_engine::decode_waveform` instead of a nonexistent `Waveform` item.
- `crates/asr-engine/src/vad.rs`: linked `audio_engine::Waveform` instead of invalid `crate::audio_engine::Waveform`.

Local verification after the fix: `cargo doc -p diarization --no-deps --locked` exit 0, then `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` exit 0.

Test totals after the doc-only repair remain expected to match `2daf8af`; the coordinator re-runs the requested gate matrix on final integration rather than claiming a fresh test count for a documentation-only diff.

## Repository state

- Original shared worktree moved from `619b0dc` to `2daf8af` during the baseline run. The diff is `AUDIT/CURRENT_STATE.md` and `AUDIT/DEFECT_REGISTER.md` only; no source code changed. The baseline therefore remains representative of the tested code.
- `2daf8af` is `25` commits ahead of `origin/main` on `engineering/wave4-integration`.
- `origin/engineering/wave4-integration` equals local `2daf8af`.
- Local worktree list includes 24 existing worktrees. New work avoids those and uses `/tmp/opencode/subtitleedit-wave8`.
- GitHub HTTP git access works (`git ls-remote` resolves `HEAD` and `refs/heads/main` to `54361ae`), but GitHub REST/GraphQL repository lookup returned 404 in this environment. PR and hosted run metadata are not claimed from GitHub API.

## Model policy record

- Coordinator primary model: `nvidia/stepfun-ai/step-5-preview`.
- Initial architecture audit delegated model: `nvidia/nvidia/nemotron-3-ultra-550b-a55b`.
- Partition planner delegated model: `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`.
- Prohibited families `moonshotai/*` and `z-ai/*` were not assigned.
- The local model catalog exposed zero listed cost for NVIDIA-hosted models but did not expose context-window or rate-limit metadata; those capacities remain UNKNOWN rather than inferred.

## Unresolved limitations

- Hosted GitHub Actions results cannot be fetched through GitHub REST/GraphQL in this environment and are not claimed as Wave 8 evidence.
- Physical Windows/macOS runtime, physical GPU, live provider endpoints, release publication, and signers requiring credentials remain UNVERIFIED.
- V8 model catalog has no published context/rate metadata in this environment.