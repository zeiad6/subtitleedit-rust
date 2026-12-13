# Development Toolchain — verified 2026-12-13

Everything below was measured on the engineering host (Linux x86_64) at
`1786c8a`. A tool marked **MISSING** is absent from `PATH`; nothing here was
assumed from a previous report.

## Core toolchain

| Tool | Version / state | Evidence |
|---|---|---|
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | `cargo --version` |
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | `rustc --version` |
| Pinned toolchain | `1.100.0` (active) | `rust-toolchain.toml`; `rustup toolchain list` shows `1.100.0-x86_64-unknown-linux-gnu (active)` with `stable` also installed |
| Components installed | cargo, clippy-driver, rust-std, rustc, rustdoc, rustfmt | `rustup component list --installed` |
| git | 2.53.0 | `git --version` |
| rust-analyzer | present (via rustup) | `~/.cargo/bin/rust-analyzer` |

## In-tree lints and formatting

| File | Purpose |
|---|---|
| `.rustfmt.toml` | formatting rules; `cargo fmt --all --check` exits 0 at this head |
| `clippy.toml` | clippy configuration; `cargo clippy --workspace --all-targets -- -D warnings` exits 0 |
| `deny.toml` | cargo-deny bans, advisories, licences and sources |
| `.gitleaks.toml` | secret-scanning allowlist |
| `[workspace.lints.rust] unsafe_code = "forbid"` | no unsafe anywhere in the workspace |

## Security and supply-chain tools

| Tool | State | Note |
|---|---|---|
| gitleaks | present (`/usr/bin/gitleaks`) | local `gitleaks git --log-opts=HEAD` is clean for this tree; the upstream credential lives in the `upstream/*` refs and the ignored `src/` checkout only |
| cargo-audit 0.23.0 | present | **deviation:** it has no `--locked`; the equivalent run is `cargo audit --file Cargo.lock` |
| cargo-deny 0.22.3 | present | **deviation:** it rejects `--locked`; `cargo deny check` reads the checked-in lockfile |

## Test, fuzz and quality tools — **MISSING in this environment**

cargo-nextest, cargo-fuzz, cargo-mutants, cargo-llvm-cov, proptest, criterion,
insta, shellcheck, codeql, semgrep, trivy, syft, cyclonedx. None of these is on
`PATH` and none is a workspace dependency.

Consequences, stated rather than hidden:

- Fuzzing runs hosted through `.github/workflows/fuzz.yml`, which forces the
  nightly toolchain cargo-fuzz needs (`RUSTUP_TOOLCHAIN`); it cannot be run
  locally here.
- Coverage, mutation testing and Criterion benchmarks are therefore
  **not measured** on this host; `AUDIT/BENCHMARK_RESULTS.md` records that
  rather than inventing numbers.
- shellcheck is absent, so shell scripts are reviewed by reading them; CI has
  no shellcheck job to be red.

## Media tools (present, and used by real tests)

| Tool | State | Used by |
|---|---|---|
| ffmpeg | `/usr/bin/ffmpeg` | waveform decode, hard-subtitle export, test clip generation |
| ffprobe | `/usr/bin/ffprobe` | stream metadata probe |
| tesseract | `/usr/bin/tesseract` | the OCR integration test recognises a committed PNG |
| node / npm | present | `npx skills` for the agent skill ecosystem |

## Environment notes

- Disk: 3.7 GB free on `/`; `target/` is 5.3 GB (4.5 GB debug). Parallel agents
  share one `CARGO_TARGET_DIR` rather than each building its own.
- `/tmp` is a tmpfs of 1.9 GB; git worktrees for parallel work live under
  `/tmp/opencode/`.
- No `NVIDIA_API_KEY` is present in the environment. Hosted inference returns
  HTTP 401 without one; see `AUDIT/MODEL_AVAILABILITY.md`.
- No GPU is available.
- No display manager is available under the session, so the desktop shell is
  exercised headlessly by its tests rather than by a screenshot session.

## Setup, reproducible

```sh
rustup toolchain install 1.100.0          # the pin in rust-toolchain.toml
cargo fetch --locked
cargo build --workspace --locked
cargo test --workspace --locked
```