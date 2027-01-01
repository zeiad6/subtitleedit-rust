# Toolchain Evaluation — 2026-12-29

Scope: read-only evaluation of the Rust workspace toolchain, CI gates,
supply-chain tooling, developer experience, and the native updater framework
choice. Baseline commit `22ce4df` (`docs(audit): record hosted run IDs for final
commit 7bccae2`). When this evaluation was written, the working tree carried
mission work not yet committed (`crates/updater`, desktop
command/menu/spell/update UI, modified `Cargo.lock` and
`.github/workflows/release.yml`); it is now part of the mission commit, and
its gates are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §8–§9.

Method: configuration files were read, version commands were executed on
2026-12-29, and every gate result below is **cited from an existing document or
hosted run record**. This evaluation did **not** run `cargo build`, `cargo test`,
`cargo clippy`, `cargo fmt` or any other gate; nothing is claimed as pass/fail
on the basis of this session alone.

Status legend used in the gate table:

| Label | Meaning |
|---|---|
| `COMPLETE_VERIFIED` | Gate command ran to exit 0 locally **and** a hosted run succeeded; both cited |
| `HOSTED_VERIFIED` | Only hosted GitHub Actions evidence exists (no local equivalent claimed) |
| `MISSING_LOCAL` | Tool is not installed on this host (per `AUDIT/DEVELOPMENT_TOOLCHAIN.md`) |
| `UNEVIDENCED_CURRENT_TREE` | No existing record covers the current uncommitted working tree |

## 1. Toolchain versions observed (2026-12-29, this host)

Exact command output, exit codes as printed:

| Command | Output | rc |
|---|---|---|
| `rustc --version` | `rustc 1.100.0 (0ef1bc386 2026-11-09)` | 0 |
| `cargo --version` | `cargo 1.100.0 (3acc79c0c 2026-11-05)` | 0 |
| `cargo fmt --version` | `rustfmt 1.11.0-stable (0ef1bc3860 2026-11-09)` | 0 |
| `cargo clippy --version` | `clippy 0.1.100 (0ef1bc3860 2026-11-09)` | 0 |
| `cargo audit --version` | `cargo-audit-audit 0.23.0` | 0 |
| `cargo deny --version` | `cargo-deny 0.22.3` | 0 |
| `gitleaks version` | `8.30.1` | 0 |

Cross-check: `rustc`/`cargo`/`cargo-audit 0.23.0`/`cargo-deny 0.22.3` match
`AUDIT/DEVELOPMENT_TOOLCHAIN.md` (verified 2026-12-13); `gitleaks 8.30.1`
matches `AUDIT/FINAL_TEST_EVIDENCE.md` §7.

## 2. Pinned configuration (files read on 2026-12-29)

| File | Observed content |
|---|---|
| `rust-toolchain.toml` | `channel = "1.100.0"` |
| `Cargo.toml` (workspace) | `resolver = "3"`; `members = ["crates/*", "apps/*"]`; `edition = "2024"`; `rust-version = "1.100.0"`; `license = "MIT"`; `[workspace.lints.rust] unsafe_code = "forbid"`; `[profile.release] lto = "thin"` (comment: thin LTO trims cross-crate call overhead in parse/format paths; benchmark with `python3 scripts/benchmark_cli.py --release`) |
| `clippy.toml` | `msrv = "1.100.0"`; unwrap/expect/print/dbg allowed in tests only; `too-many-arguments-threshold = 7`; `too-many-lines-threshold = 100`; `disallowed-methods` = 9 entries, each with a written reason: `core::mem::transmute`, `alloc::vec::Vec::set_len`, `std::fs::read`, `std::fs::read_to_string`, `std::io::Read::read_to_end`, `std::env::set_var`, `std::env::remove_var`, `std::process::exit`, `std::panic::panic_any` |
| `.rustfmt.toml` | single key: `max_width = 100`. No `rustfmt.toml` at the root (checked; absent) |
| `deny.toml` | 4 target triples (`x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, `aarch64-apple-darwin`), `all-features = true`; permissive-only licence allowlist (MIT, MIT-0, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, Unicode-3.0, Zlib, ISC, CC0-1.0, 0BSD, BSL-1.0, CDLA-Permissive-2.0); copyleft denied by omission; `confidence-threshold = 0.8` |
| `.gitleaks.toml` | present (secret-scan allowlist); content not re-audited line-by-line in this evaluation |
| `.github/dependabot.yml` | `package-ecosystem: cargo` and `github-actions`, both weekly, `open-pull-requests-limit: 5` |

### Lint policy — observed vs documented

- `clippy::disallowed-methods` defaults to **warn** (confirmed today via
  `clippy-driver -W help`), so CI's `-D warnings` enforces the `clippy.toml`
  `disallowed-methods` list. The nine entries are active gates.
- `clippy::undocumented-unsafe-blocks` defaults to **allow** (restriction
  group; same `-W help` output). The richer `[workspace.lints.clippy]` block
  proposed in `AUDIT/SECURITY_BASELINE.md` §7 (`pedantic = "deny"`,
  `unwrap_used`, `expect_used`, `panic`, `arithmetic_side_effects`,
  `missing_docs`, `undocumented_unsafe_blocks`, …) is **not present** in the
  root `Cargo.toml` read today; only `[workspace.lints.rust] unsafe_code =
  "forbid"` is configured. Under `unsafe_code = "forbid"` the undocumented-unsafe
  lint is moot, but the proposed pedantic/restriction denials are simply not
  active — a documented-intent vs actual-config gap.
- Comment drift: the `clippy.toml` header says CI runs
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
  `.github/workflows/ci.yml` actually runs
  `cargo clippy --workspace --all-targets --locked -- -D warnings` (no
  `--all-features`, adds `--locked`). The CI file is the operative gate.

## 3. Gate table

| Gate | Command (exact, as in CI or docs) | Where verified | Status |
|---|---|---|---|
| Formatting | CI: `cargo fmt --check --all` (`.github/workflows/ci.yml` job `fmt`); local docs: `cargo fmt --all -- --check` | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 runs 1–3 exit 0; hosted CI `52182560142` (11/11, §6.3) | `COMPLETE_VERIFIED` (committed baseline; not the dirty tree) |
| Whitespace | `git diff --check` | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 runs 1–3 exit 0 | `COMPLETE_VERIFIED` (same caveat) |
| Type check | `cargo check --workspace --all-targets --locked` (CI `check` job); local adds `--offline` | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 run 3 exit 0 | `COMPLETE_VERIFIED` (same caveat) |
| Lints | `cargo clippy --workspace --all-targets --locked -- -D warnings` (CI `clippy` + `macos` jobs, Ubuntu/Windows/macOS) | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 run 3 exit 0 on Linux; hosted `52182560142` Windows+macOS green; Windows-only `needless_return` found by hosted `52178100488` and fixed in `8f50469` | `COMPLETE_VERIFIED` (same caveat) |
| Tests | `cargo test --workspace --locked --no-fail-fast` (CI `test` job); local adds `--offline` | `AUDIT/FINAL_TEST_EVIDENCE.md` §1 run 3: **2948 passed, 0 failed, 0 ignored**, 70 result lines, exit 0; hosted `52182560142` | `COMPLETE_VERIFIED` (same caveat) |
| Rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` (CI `check` job, Ubuntu only) | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 run 3 exit 0 | `COMPLETE_VERIFIED` (same caveat) |
| Advisories | `cargo audit --file Cargo.lock` (CI `security.yml` job `audit`); local `cargo audit` | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 run 1 exit 0, 1,695 advisories, 514 crates, **5 allowed warnings**; hosted Security `52182576503` 5/5 (no yanked timeout there) | `COMPLETE_VERIFIED` with caveat D-111 (local yanked-crate check timed out) |
| Dependency policy | `cargo deny check` (CI `security.yml` job `deny`) | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 run 1 exit 0: `advisories ok, bans ok, licenses ok, sources ok`; 22 duplicate-version warnings (pre-existing) | `COMPLETE_VERIFIED` |
| Secrets (local) | `gitleaks detect --no-banner --redact` | `AUDIT/FINAL_TEST_EVIDENCE.md` §5 at `7bccae2`: 547 commits, no leaks found, exit 0 | `COMPLETE_VERIFIED` |
| Secrets (hosted) | `gitleaks/gitleaks-action@e0c47f4…` full-history scan (`security.yml` job `gitleaks`) | `AUDIT/FINAL_TEST_EVIDENCE.md` §6.4: `no leaks found` | `HOSTED_VERIFIED` |
| SAST | `github/codeql-action` init+analyze, `languages: rust`, `build-mode: none` (`security.yml` job `codeql`) | `AUDIT/FINAL_TEST_EVIDENCE.md` §6.3/§6.4, run `52182576503` 5/5 | `HOSTED_VERIFIED`; `MISSING_LOCAL` |
| SBOM | `cargo cyclonedx --format json` → `**/*.cdx.json` artifact (`security.yml` job `sbom`) | `AUDIT/FINAL_TEST_EVIDENCE.md` §6.3/§6.4, run `52182576503` 5/5 | `HOSTED_VERIFIED`; `MISSING_LOCAL` (cargo-cyclonedx not installed) |
| Perf regression | `python3 scripts/benchmark_cli.py --release --sizes 100,1000,10000 --runs 3 --max-median-ms 1000 --json benchmark-cli.json` (CI `benchmark` job, after `cargo build --release -p subtitle-edit-cli --locked`) | `.github/workflows/ci.yml` (ceiling comment: generous on purpose; numbers go to the job summary, none committed); hosted `52182560142` | `HOSTED_VERIFIED` |
| Desktop smoke | `cargo build --release -p subtitle-edit-desktop --locked` + Xvfb/xdotool open-a-1000-row-file check (CI `desktop` job) | `.github/workflows/ci.yml`; hosted `52182560142` | `HOSTED_VERIFIED` |
| Media/OCR strict | `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1 cargo test --workspace --locked --exclude asr-engine --exclude forced-alignment -- --nocapture`, plus ungated runs of the excluded crates (CI `media-ocr` job) | `.github/workflows/ci.yml`; hosted `52182560142` | `HOSTED_VERIFIED` |
| Fuzz smoke | `cargo fuzz run <target> -- -runs=100000 -max_len=4096 -max_total_time=150` under `RUSTUP_TOOLCHAIN=nightly-2026-12-11` (`fuzz.yml` job `fuzz-smoke`) | `.github/workflows/fuzz.yml`; hosted run `52182587709` (§6.3) | `HOSTED_VERIFIED`; `MISSING_LOCAL` (cargo-fuzz absent, per `AUDIT/DEVELOPMENT_TOOLCHAIN.md`) |
| Arabic ASR benchmark | `arabic-benchmark.yml`: builds whisper.cpp `v1.9.6` (`96ec4d9…`), verifies FLEURS/model SHA-256s, runs 30 `ar_eg` clips | hosted run `52182560065` (§6.3); figures in `AUDIT/ASR_BENCHMARKS.md` | `HOSTED_VERIFIED` |
| Release packaging | `release.yml`: 4 build targets (linux-x64, windows-x64, macos-arm64, macos-x64) + `sbom` + `release`, tagless `dry_run=true` | hosted run `52182603301` 6/6 (§6.3) | `HOSTED_VERIFIED` |

**Caveat that applies to every `COMPLETE_VERIFIED` row:** those runs were made
at code state `cd7443f`/`7bccae2` (records in `AUDIT/FINAL_TEST_EVIDENCE.md`,
2026-12-27), which is an ancestor of the baseline commit `22ce4df`. At
evaluation time the working tree had mission changes (`Cargo.lock`,
`apps/desktop/*`, `crates/updater/`, `.github/workflows/release.yml`) that no
existing record covered — status `UNEVIDENCED_CURRENT_TREE` then. The gates
were re-run on 2026-12-30 (`AUDIT/FINAL_TEST_EVIDENCE.md` §8,
`AUDIT/PERFORMANCE_FINAL.md`) and the mission commit's hosted runs are
recorded in §9.

## 4. CI workflow coverage (read from `.github/workflows/`)

| Workflow file | Trigger | Jobs (as written) | Notes observed |
|---|---|---|---|
| `ci.yml` | `pull_request`, `push` to `main`, `workflow_dispatch` | `fmt`, `clippy` (ubuntu+windows matrix), `test` (ubuntu+windows), `check` (+ rustdoc step), `macos` (`macos-15-intel`), `benchmark`, `desktop`, `media-ocr` | 11 job instances in a full hosted run; `permissions: contents: read`; concurrency cancels in-progress; toolchain pinned to `1.100.0` everywhere; comment documents the Intel-macOS pin (runner capacity issues) |
| `security.yml` | weekly (Mon 04:00 UTC) + `workflow_dispatch` | `gitleaks`, `audit`, `deny`, `codeql`, `sbom` | `cargo-audit`/`cargo-deny`/`cargo-cyclonedx` installed via `taiki-e/install-action` pinned to a commit SHA |
| `fuzz.yml` | weekly (Sat 03:00 UTC) + `workflow_dispatch` | `fuzz-smoke` | nightly pinned by date (`nightly-2026-12-11`) via `RUSTUP_TOOLCHAIN`, workspace stays on 1.100.0; libFuzzer self-stops at 150 s |
| `arabic-benchmark.yml` | `pull_request`, `push` to `main`, `workflow_dispatch` | `arabic-benchmark` | pins whisper.cpp tag/commit and FLEURS revision + three SHA-256s in `env` |
| `release.yml` | tags `v*` + `workflow_dispatch` (`dry_run` input, default true) | `build` (4-target matrix) + `sbom` + `release` | **modified at evaluation time; in the mission commit** (Rust 1.100.0 pin + signed-manifest dry-run step; gates in `AUDIT/FINAL_TEST_EVIDENCE.md` §8–§9) |

Observed hardening in the workflow files: every third-party action is pinned to
a full commit SHA with a version comment (`actions/checkout@3d3c42e…` v7.0.1,
`dtolnay/rust-toolchain@e3de266…`, `Swatinem/rust-cache@2201cc5…` v2.9.3,
`gitleaks/gitleaks-action@e0c47f4…` v3.0.0, `github/codeql-action@ffc7fcb…`
v4.39.6, `taiki-e/install-action@4fead11…` v2.91.7,
`actions/upload-artifact@cf430e0…` v7.0.2); `persist-credentials: false` on
checkouts; `permissions: contents: read` at workflow level (CodeQL job adds
`security-events: write`).

Hosted-run evidence for the workflow set as a whole: `AUDIT/FINAL_TEST_EVIDENCE.md`
§6.3 — CI `52182560142` (11/11 success), Security `52182576503` (5/5),
Fuzz `52182587709` (1/1), Release dry run `52182603301` (6/6), Arabic benchmark
`52182560065` (1/1).

## 5. Security / supply-chain tooling: configured vs locally available

| Tool | Configured in CI | Locally present (measured or cited) | Note |
|---|---|---|---|
| cargo-audit 0.23.0 | `security.yml` `audit` job (`cargo audit --file Cargo.lock`) | yes — `cargo-audit-audit 0.23.0` (measured 2026-12-29) | Local run exit 0 with 5 allowed RUSTSEC warnings: RUSTSEC-2026-0192 `ttf-parser 0.25.1` (unmaintained), RUSTSEC-2026-0371 `zbus_names`, RUSTSEC-2026-0370 `zvariant`, RUSTSEC-2026-0372 `zvariant_derive`, RUSTSEC-2026-0253 `lru 0.16.4` (unsound) — `AUDIT/FINAL_TEST_EVIDENCE.md` §5. Local yanked-crate queries time out (D-111); hosted run is the compensating check |
| cargo-deny 0.22.3 | `security.yml` `deny` job (`cargo deny check`) | yes — `cargo-deny 0.22.3` (measured) | Policy in `deny.toml` (§2 above) |
| gitleaks 8.30.1 | `security.yml` `gitleaks` job (action v3.0.0, `fetch-depth: 0`) | yes — `8.30.1` (measured) | Local full-history detect exit 0 at `7bccae2` |
| CodeQL (Rust) | `security.yml` `codeql` job | no — `MISSING_LOCAL` per `AUDIT/DEVELOPMENT_TOOLCHAIN.md` | Hosted-only |
| CycloneDX SBOM (`cargo-cyclonedx`) | `security.yml` `sbom` job | no — `MISSING_LOCAL` (listed among absent tools) | Hosted-only |
| cargo-fuzz | `fuzz.yml` | no — `MISSING_LOCAL` | Hosted nightly job only |
| Dependabot | `.github/dependabot.yml` (cargo + github-actions, weekly, 5 PRs) | n/a | Config present; no evidence reviewed of its PR history |
| shellcheck, semgrep, trivy, syft | not referenced in any workflow file (checked by reading all five workflows) | no — `MISSING_LOCAL` | Shell scripts are reviewed by reading (`AUDIT/DEVELOPMENT_TOOLCHAIN.md`) |

## 6. Developer experience

- **Locked + offline is the documented local loop.** `AUDIT/DEVELOPMENT_TOOLCHAIN.md`
  gives `cargo fetch --locked`, `cargo build --workspace --locked`,
  `cargo test --workspace --locked`; `AUDIT/FINAL_TEST_EVIDENCE.md` §7 records
  that the local gate runs additionally passed `--offline` (crates pre-fetched).
  Both `--locked` variants of every CI cargo command match that story.
- **Crate count:** the `crates/*` + `apps/*` globs match **31** member
  directories on today's working tree = 28 `crates/*` + 2 `apps/*` committed at
  `22ce4df` (verified with `git ls-tree`) plus `crates/updater`, which was
  uncommitted at evaluation time and is now committed in `d1f36ab`.
  Not workspace members (own `Cargo.toml`, outside the globs): `fuzz/`,
  `prototypes/ui-eval/egui/`, `prototypes/ui-eval/iced/`,
  `prototypes/ui-eval/slint/`.
- **Resource notes** (from `AUDIT/DEVELOPMENT_TOOLCHAIN.md`, 2026-12-13):
  `target/` ≈ 5.3 GB (4.5 GB debug); parallel agents share one
  `CARGO_TARGET_DIR`; `/tmp` is a 1.9 GB tmpfs; worktrees live under
  `/tmp/opencode/`; no GPU, no display server, no `NVIDIA_API_KEY`.
- **Scripts** in `scripts/` (listing read): `benchmark_cli.py`,
  `verify_arabic_benchmark.py`, `build_linux_deb.sh`, `build_linux_rpm.sh`,
  `verify_linux_deb.sh`, `build_macos_dmg.sh`, `build_windows_installer.ps1`,
  `verify_windows_installer.ps1`, `capture_desktop_demo.sh`,
  `capture_desktop_screenshots.sh`. Packaging/verification for deb/rpm/dmg/NSIS
  lives here; the `release.yml` workflow calls into the build side of this set.

## 7. Performance baseline (carried forward — no new numbers measured)

From `AUDIT/PERFORMANCE_BASELINE.md` (measured on this host, **upstream .NET
SubtitleEdit**, not the Rust workspace):

- Host: Ubuntu 26.04 in PRoot on Android/Termux, aarch64, 3 cores, 10 GB RAM,
  no GPU.
- `seconv big.srt ass` on 50,000 cues (6.9 MiB SRT): median **0.72 s** of 3
  runs (0.80 / 0.71 / 0.72), ~69,000 cues/s, ~9.6 MiB/s, peak RSS **162 MB**;
  packaged-tarball re-run: **0.75 s** median, **151 MB** RSS, byte-identical
  8.05 MB ASS output.
- UI startup (software OpenGL): window mapped 10.2 / 12.3 / 14.3 s (multi-file
  build); tarball single-file: 1.4 s (Arabic, pre-seeded settings), 2.3 s
  (default settings), 3.4 s (first run).
- Explicitly *not* measured there: UI frame rate, STT WER/latency, MT quality,
  TTS latency, OCR accuracy, Windows/macOS performance.

Rust-workspace performance is recorded separately in `AUDIT/BENCHMARK_RESULTS.md`
(harness `scripts/benchmark_cli.py`, debug profile, commit `37675b2`,
measurement 2026-12-19) and gated in CI by the `benchmark` job with a median
ceiling of 1000 ms at sizes 100/1000/10000 — deliberately generous per the
`ci.yml` comment, i.e. it catches order-of-magnitude regressions only. **No new
benchmark number is introduced by this document.**

## 8. Updater framework evaluation

**Decision:** the mission uses a native in-tree crate, `crates/updater`, chosen
over the external candidates named in the mission brief — **shipup, release-hub,
surge, libupdate**.

**Evidence boundary, stated plainly:**

- crates.io access during crate selection was **offline / HTTP 403** (mission
  brief). Re-checked on 2026-12-29 from this host:
  `https://index.crates.io/config.json` → **HTTP 200**;
  `https://crates.io/api/v1/crates/shipup` → **HTTP 403**;
  `cargo search shipup --limit 3` → returned `shipup = "0.5.1"` (the search
  endpoint did answer). So the network state is mixed, not uniformly down.
- Regardless, **no external updater crate was downloaded into this workspace,
  added to `Cargo.lock`, or diffed against the native crate** in this
  evaluation. There is no in-repo comparison record either (a repository grep
  for `shipup|release-hub|libupdate|self-update` found no matches).
- Therefore the comparison below is **requirements-fit only**. **No versions,
  feature sets, maturity or quality claims are made about shipup, release-hub,
  surge or libupdate.**

**Requirements fit of the native crate (observed in `crates/updater/src/lib.rs`
header docs, `Cargo.toml`, and file listing):**

| Requirement | Evidence in the native crate |
|---|---|
| Authenticity of the update feed | Ed25519 signature over the exact decoded payload bytes (verified with `ring` against a caller-supplied trust anchor; no key embedded in the crate) |
| Artifact integrity | SHA-256 (exactly 64 lowercase hex) + exact declared size checked before staging |
| Transport policy | artifact URLs must be `https://` without embedded credentials |
| Bounded parsing | `MAX_MANIFEST_BYTES` cap before parsing the envelope |
| Versioning | `semver` version + channel + `SCHEMA_VERSION` validation; unique platform/arch pairs |
| Network separation | crate performs **no network I/O**; fetch is the caller's job — fits the desktop shell's explicit-update-action + offline gate design |
| Workspace compliance | `[lints] workspace = true` (inherits `unsafe_code = "forbid"`); `publish = false`; standard workspace versioning |
| Testability | `mod tests` in `lib.rs` (15 `#[test]` functions, static count 2026-12-30) and `examples/release_dryrun.rs` |

**Status:** at evaluation time `UNEVIDENCED_CURRENT_TREE` (`crates/updater`
was uncommitted and this evaluation ran no gates). Since 2026-12-30 the crate
is part of the mission commit and is covered by the recorded gates: 15
updater unit tests and 355 desktop tests inside the 2990-test workspace run,
`release_dryrun` PASS, and fmt/check/clippy/rustdoc/deny/audit/gitleaks exit 0
(`AUDIT/FINAL_TEST_EVIDENCE.md` §8, `AUDIT/PERFORMANCE_FINAL.md`,
`AUDIT/UPDATE_SECURITY_REVIEW.md` §8); the companion documents
`AUDIT/UPDATE_SECURITY_REVIEW.md` and `docs/engineering/UPDATE_SYSTEM.md`
exist in the repo. Hosted runs on the mission commit: `AUDIT/FINAL_TEST_EVIDENCE.md` §9.

## 9. Remaining gaps and toolchain risks

| # | Gap / risk | Status |
|---|---|---|
| 1 | Current dirty tree (updater crate, desktop UI, `Cargo.lock`, `release.yml`) had **no** fmt/check/clippy/test/doc/audit evidence in any existing record | `RESOLVED_LOCALLY` (2026-12-30) — rerun on the mission tree: `cargo fmt --check` exit 0 (11 s), `cargo check --workspace --all-targets --locked` exit 0 (19 s warm), `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` exit 0 (2 m 34 s), `cargo test --workspace --locked --no-fail-fast` exit 0 (**2990 passed, 0 failed, 0 ignored**, 72 result lines, 246 s warm), `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` exit 0 (29.53 s), `cargo deny check` exit 0 (`advisories ok, bans ok, licenses ok, sources ok`), `cargo audit` exit 0 (5 allowed warnings), `gitleaks git` exit 0, `release_dryrun` example PASS; hosted runs on mission commit `d1f36ab` all passed 2026-12-31 (CI `52870483397` 11/11, Arabic `52870483426` 1/1, Security `52870503191` 5/5, Fuzz `52870511110` 1/1, Release dry run `52870519156` attempt 2 6/6). Evidence: `AUDIT/PERFORMANCE_FINAL.md` §2, `AUDIT/FINAL_TEST_EVIDENCE.md` §8–§9 |
| 2 | Local `cargo audit` could not verify yanked crates on 2026-12-27 (registry timeouts) | D-111; the 2026-12-30 local rerun exited 0 in 35 s with no yanked-check timeout message (1,712 advisories, 515 dependencies, 5 allowed warnings), still not claimed as a formal yanked audit result; hosted `security.yml` audit job remains the documented compensating control |
| 3 | 5 allowed RUSTSEC warnings (ttf-parser, zbus_names, zvariant, zvariant_derive, lru) | Accepted in `FINAL_TEST_EVIDENCE` §5; each is a known, recorded exception — re-review needed on upgrade |
| 4 | `[workspace.lints.clippy]` block proposed in `AUDIT/SECURITY_BASELINE.md` §7 is absent from the root `Cargo.toml` (only `unsafe_code = "forbid"` is configured) | Documented-intent vs actual-config gap; pedantic/restriction denials not active |
| 5 | `clippy.toml` header documents `--all-features`; CI runs without it | Comment drift; CI file is authoritative |
| 6 | `cargo-cyclonedx`, CodeQL, cargo-fuzz, shellcheck, semgrep, trivy, syft unavailable locally | `MISSING_LOCAL` — those gates are hosted-only or not configured at all (shellcheck/semgrep/trivy/syft: neither) |
| 7 | Real `whisper-cli` ASR/forced-alignment tests skip on every environment that lacks the binary (no hosted image ships it) | Loud, documented skip in `ci.yml` + `media-ocr`; compensated by `arabic-benchmark.yml` which builds whisper.cpp from source |
| 8 | Windows/macOS gate results exist only as hosted runs; no local cross-platform verification on this Linux host | `HOSTED_VERIFIED` only |
| 9 | `release.yml` was modified in the working tree after the last recorded release dry run `52182603301` | `RESOLVED_HOSTED` (2026-12-31) — workflow edits (pinned Rust 1.100.0 in the release job + signed-manifest dry-run step) are committed in `d1f36ab`; tagless dispatch `52870519156` attempt 2 succeeded 6/6 (all four target builds, `sbom`, `release` job with `Validate release artifacts`, `Dry-run signed update manifest (ephemeral key, no publish)` and `Upload validation artifacts` success; publish/attest skipped by `dry_run=true`). Attempt 1 had its `build (aarch64-apple-darwin)` job cancelled in queue by GitHub hosted-runner capacity (0 steps, no failure) and was rerun. Evidence: `AUDIT/FINAL_TEST_EVIDENCE.md` §9 |
| 10 | Benchmark ceiling (1000 ms median) catches only order-of-magnitude regressions | By design (comment in `ci.yml`); fine-grained perf regressions rely on `AUDIT/BENCHMARK_RESULTS.md` re-measurement, not CI |

Nothing in this document was executed as a build, test or lint by this
evaluation; every pass/fail cited comes from `AUDIT/FINAL_TEST_EVIDENCE.md`,
`AUDIT/DEVELOPMENT_TOOLCHAIN.md`, or the workflow files themselves as read on
2026-12-29.

## 10. Continuation re-evaluation — ten-menu surface (2027-01-01, base `aa67b99`)

- **Toolchain unchanged; one lockfile advisory patch:** the continuation
  keeps Rust 1.100.0, `edition = "2024"`, Iced 0.14, `unsafe_code =
  "forbid"`, workspace version `0.1.0`, no new crate names and no workflow
  toolchain change. After the first hosted Security run exposed RUSTSEC-2026-0752
  (zbus 5.19.2, published 2026-12-31), commit `0cc9665` bumps the existing
  `zbus`/`zbus_macros` to 5.19.3 (`cargo update -p zbus --precise 5.19.3`);
  the same lockfile solve re-selected the already-present `windows-sys 0.59.0`
  for five transitive crates (`errno`, `mio`, `rustix`, `tempfile`,
  `winapi-util`), with no `Cargo.toml` change. `deny.toml` is comment-only
  (`ignore = []`). The earlier evaluations in this document (Iced over
  web/Electron, Rust over .NET for the desktop shell, update crates,
  clippy/deny/audit/gitleaks gates) remain the applicable decisions; nothing
  in the menu expansion or the patch bump changes their trade-offs.
- **Gate re-run:** `cargo fmt --all -- --check`, `git diff --check`, `bash -n`
  over `scripts/*.sh`, `cargo check --workspace --all-targets --locked`,
  `cargo clippy --workspace --all-targets --all-features --locked --offline --
  -D warnings`, `cargo test --workspace --locked --no-fail-fast` (with fresh
  totals), `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked` and `gitleaks git` are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md`
  §12. After the lockfile patch, `cargo deny check` (`advisories ok, bans ok,
  licenses ok, sources ok`), `cargo audit --file Cargo.lock` (exit 0, 5
  allowed warnings) and the full gate block were re-run on the updated tree
  (§12.5). No local package/installer build was run (cloud-only rule); hosted
  CI, Arabic ASR, Security, Fuzz and tagless Release dry-run runs on the
  pushed commits are recorded in §12.4 and §12.6. On `0cc9665` all five
  passed: CI `53071303251` 11/11, Arabic ASR `53071303190` 1/1, Security
  `53071320205` 5/5, Fuzz `53071326642` 1/1, Release dry run `53071313898`
  6/6.
- **Static checks:** registry 66 commands / 10 categories; locale EN and AR
  catalogues each 870 unique identical IDs; screenshot capture script
  `bash -n` clean and 19 PNGs recaptured on 2027-01-01 (see
  `docs/screenshots/README.md`).
