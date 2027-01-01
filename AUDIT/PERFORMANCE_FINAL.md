# Performance and Gate Timing — Final (2026-12-30)

Mission: "ZEIDEXSOFT SUBTITLE EDIT — COMPLETE PRODUCT ENGINEERING, UI/UX
TRANSFORMATION, TOOLCHAIN MODERNIZATION & SECURE AUTO-UPDATES".

This record contains only measurements taken on this host on 2026-12-30.
Build/test wall times are reported as observed and are **not** performance
benchmarks; this mission added no micro-benchmark suite and ran no ASR/TTS or
audio playback measurement. The first-mission `AUDIT/PERFORMANCE_BASELINE.md`
and `AUDIT/PERFORMANCE_REPORT.md` are unchanged historical records.

## 1. Host

| Item | Value |
|---|---|
| CPU | Linux aarch64, `nproc` = 6 |
| RAM | 10 GiB total |
| GPU | none present/tested |
| Audio | no audio device |
| OS | Ubuntu 26.04 (PRoot on Android/Termux) |
| Rust | 1.100.0, edition 2024, `unsafe_code = "forbid"` |
| Display for screenshots | Xvfb 1280×820×24, software rendering (no GPU) |

## 2. Gate timings on the 2026-12-30 tree

Cargo commands are incremental unless noted; source files did not change
between the pre-lockfile gate run and the final-tree run except
`Cargo.lock`/`deny.toml` and documentation, so compile caches were warm for
the final reruns. Logs stayed in `/tmp/opencode/` (not committed).

| Gate | Command | Result | Wall time | Evidence |
|---|---|---|---:|---|
| Format | `cargo fmt --all -- --check` | exit 0 | 11 s | `/tmp/opencode/mission-fmt2.log` (final tree); pre-lockfile `/tmp/opencode/mission-fmt.log` |
| Diff hygiene | `git diff --check` | exit 0 | — | final tree |
| Check | `cargo check --workspace --all-targets --locked` | exit 0 | 19 s warm / 4 m 42 s first run | `/tmp/opencode/mission-check2.log`, `mission-check.log` |
| Clippy | `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0 | 2 m 34 s | `/tmp/opencode/mission-clippy.log` (source unchanged since; see `FINAL_TEST_EVIDENCE.md`) |
| Workspace tests | `cargo test --workspace --locked --no-fail-fast` | exit 0 — **2990 passed, 0 failed, 0 ignored**, 72 result lines | 246 s warm / 552 s first run | `/tmp/opencode/mission-test2.log`, `mission-test.log` |
| Rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | exit 0 | 29.53 s | `/tmp/opencode/mission-doc.log` |
| Advisories/licenses/bans/sources | `cargo deny check` | exit 0 — `advisories ok, bans ok, licenses ok, sources ok` | 20 s | `/tmp/opencode/mission-deny3.log` (after removing the stale `RUSTSEC-2026-0724` ignore) |
| Crate advisories | `cargo audit` | exit 0 — 5 allowed warnings; no yanked-check timeout message | 35 s | `/tmp/opencode/mission-audit3.log` (1,712 advisories, 515 crate dependencies) |
| Secrets | `gitleaks git --config .gitleaks.toml` | exit 0 — no leaks found | — | `/tmp/opencode/mission-gitleaks.log` (548 commits / 22.16 MB) |
| Release manifest dry run | `cargo run --locked -p updater --example release_dryrun -- …` (4 dummy artifacts) | exit 0 — PASS | — | `/tmp/opencode/mission-dryrun.log` |
| Release build (for screenshots) | `cargo build --release -p subtitle-edit-desktop --locked` | exit 0 | 947 s (15 m 46 s, cold; finished 2026-12-31 00:03 UTC) | `/tmp/opencode/mission-release-build.log`; binary 33,724,704 bytes |

## 3. Test-suite counts (final-tree run)

- 72 `test result:` lines (test binaries plus doc-test suites with 0 tests);
  **2990 passed / 0 failed / 0 ignored**.
- Desktop crate: **355 passed** (up from 328 at the 2026-12-27 final record;
  includes `commands.rs` 4 tests, `spell.rs` 5 tests, new menu/palette/
  spell-check/update tests in `app.rs`).
- `crates/updater`: **15 passed** (`lib.rs` unit tests).
- New library crate count: 29 (`crates/updater`), up from 28.

## 4. Comparison with the 2026-12-27 final record

| Metric | 2026-12-27 (`7bccae2`) | 2026-12-30 |
|---|---:|---:|
| Workspace tests passed | 2948 | **2990** (+42) |
| Result lines | 70 | **72** (+2) |
| Library crates | 28 | **29** |
| Desktop tests | 328 | **355** |
| `cargo test --workspace` wall time | 552 s first run (cold) | 552 s first run / 246 s warm rerun |
| `cargo clippy` exit | 0 | 0 (2 m 34 s) |
| `cargo deny check` exit | 0 | 0 (after lockfile fix) |
| `cargo audit` exit | 0 (5 allowed warnings; yanked query timed out) | 0 (5 allowed warnings; no yanked timeout message) |

## 5. What is not measured (stated explicitly)

- No runtime latency, throughput, memory or GPU benchmark of the new desktop
  panels, updater network path or signed-feed download was measured; the
  updater dry run uses in-memory dummy artifacts.
- No audio playback, ASR, TTS or OCR job was executed in this mission.
- Screenshots are software-rendered under Xvfb; they make no GPU/frame-rate
  claim.
- Hosted CI timings are recorded by GitHub Actions, not here.

## 6. Continuation gate timings — ten-menu surface (2027-01-01, base `aa67b99`)

Host unchanged: Linux arm64 aarch64 Android/Termux container, warm `target/`
cache from the release-hardening phase. All timings come from
`/tmp/opencode/final-gates.log` (01:19:40 → 01:23:58 UTC) and
`/tmp/opencode/final-workspace-tests.log`.

| Gate | Command | Result | Wall time |
|---|---|---|---:|
| Format | `cargo fmt --all -- --check` | exit 0 | — |
| Whitespace | `git diff --check` | exit 0 | — |
| Script syntax | `bash -n scripts/*.sh` | exit 0 | — |
| Compile | `cargo check --workspace --all-targets --locked` | exit 0 | 5.21 s |
| Lint | `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | exit 0 | 4.78 s |
| Tests | `cargo test --workspace --locked --no-fail-fast` | exit 0 — **3014 passed / 0 failed / 0 ignored**, 72 result lines | ~181 s |
| Rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | exit 0 | 24.78 s |
| Secrets | `gitleaks git --config .gitleaks.toml` | exit 0 — no leaks found (22.92 MB) | 37.5 s |
| Whole gate block | — | — | 4 m 18 s |

Test-suite counts in the 2027-01-01 run:

- Total: **3014 passed / 0 failed / 0 ignored**, 72 `test result:` lines
  (was 3006 after release hardening, 2990 at the 2026-12-30 mission baseline).
- Desktop crate (`apps/desktop`): **372 passed** (was 355 at the 2026-12-30
  baseline; the continuation adds 2 registry tests in `commands.rs` and 6
  shell tests/rewrites in `app.rs`, while the release-hardening phase added
  the remaining delta).
- `crates/ui-components`: **43 passed** (locale EN/AR parity, 870 unique IDs
  each).
- `crates/updater`: **22 passed** (unchanged from release hardening).
- `crates/subtitle-formats`: **1789** unit + 2 + 11 + 28 integration passed.
- No package/installer build was run locally (cloud-only rule); the desktop
  release binary was rebuilt for screenshot capture before this gate run
  (release build finished in 4 m 23 s from warm cache, outside the gate block).

Not measured (unchanged from §5): runtime latency/throughput/memory/GPU
benchmarks, audible audio playback, hosted CI wall times (recorded by GitHub
Actions), and software-rendered Xvfb screenshots make no GPU/frame-rate claim.
