# Wave 21 — Integration State

- Recorded: 2026-12-26 (UTC)
- Repository: `zeiad6/subtitleedit-rust`, remote
  `https://github.com/zeiad6/subtitleedit-rust.git`
- Active worktree: `/tmp/opencode/subtitleedit-wave21`
- Active branch: `engineering/wave21-integration`
- Root checkout: `/root/Downloads/subtitleedit-rust` (untouched; untracked
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit` not staged or
  committed)

## Heads and snapshots

| Ref | Commit | Note |
| --- | --- | --- |
| Wave 20 audit snapshot | `9ad5efa` | Historical audit documents left unchanged |
| `main` / `origin/main` (pre-Wave-21) | `d412c9a1b3123a8b862d513dd4f1bd9131cc2398` | PR #44 (`chardetng` 1.0.0 + API migration); zero open PRs |
| Wave 21 branch base | `d412c9a` | `engineering/wave21-integration` |
| Wave 21 content commit | `358fd2bc44d5ff4729385eb4a92c1407a20377df` | All Wave 21 code, tests, scripts, workflows, README/CHANGELOG and new audit docs |
| Wave 21 state-recording commits | `4a6b46b7d272c825d573ccc3f01741c87b28b0d8`, `70f81be4e9e0feedb333f4ca4fb829c255cc8884`, plus the docs-only offline supply-chain evidence follow-up | Docs-only; final HEAD recorded in the session handoff |
| Remote `origin/main` at session end | `d412c9a` | Push/PR blocked by GitHub network outage |

Post-Wave-20 `main` commits before Wave 21: `5468733` (merge Wave 12–20,
PR #43), `728b747` (`taiki-e/install-action` 2.91.5, PR #36), `92640aa`
(`sha2` 0.11.3, PR #38), `fda93be` (`tracing` 0.1.45, PR #40), `cafe907`
(`tracing-subscriber` 0.3.24, PR #41), `f3ad590` (`tokio` 1.55.0, PR #39),
`d412c9a` (`chardetng` 1.0.0 + migration, PR #44, closes #37).

Historical hosted runs on `main@d412c9a` (before Wave 21): CI
`51496071423` success 11/11 jobs; Security `51496177818` success 5/5 jobs
(`audit`, `codeql`, `deny`, `gitleaks`, `sbom`).

## Approvals and prohibitions observed

- Owner authorized Wave 21 blocker resolution, local commits, and
  push/PR/hosted verification when network is available.
- No approval for tags, GitHub releases, publication, paid inference,
  force-push, destructive reset, credential disclosure, or signing keys.
  None performed. D-033 stays `BLOCKED_EXTERNAL_AUTHORIZATION`.
- Primary model `opencode/deepseek-v4.1-flash-free`; no paid inference;
  no Kimi/Moonshot or GLM/Zhipu subagents used.

## Changed and added files

Modified tracked files (12, +1,347 / −83 before the audit additions):

- `.github/workflows/release.yml` (+35): build unsigned Linux `.deb` on
  `ubuntu-latest`, upload artifact `subtitle-edit-linux-deb`, validate in the
  release validation job (single `.deb`, `dpkg-deb` info, desktop+CLI
  binaries, version match).
- `README.md` (+54/−…): Wave 21 status, forced alignment, local translation
  library-level, unsigned `.deb`, 2851 tests.
- `CHANGELOG.md` (+64): Wave 21 section.
- `Cargo.lock` (+2): `forced-alignment` dev-dependencies `tempfile`,
  `test-support`.
- `apps/desktop/src/a11y.rs` (+34): `dialog_return_target`.
- `apps/desktop/src/app.rs` (+104): `focus_after_dialog` + save/restore at
  all 9 blocking `rfd::FileDialog` sites.
- `apps/desktop/src/media.rs` (+76): real ffmpeg→player-child PCM loopback
  test.
- `crates/audio-engine/src/playback.rs` (+74): default-sink selection and
  process-sink pause/resume child tests.
- `crates/forced-alignment/Cargo.toml` (+6/−1): `tempfile` and
  `test-support` dev-dependencies.
- `crates/forced-alignment/src/lib.rs` (+698/−…): language-aware forced
  alignment rewrite.
- `crates/local-providers/src/lib.rs` (+5): translation module re-exports.
- `crates/translation-engine/src/lib.rs` (+278/−…):
  `translate_subtitle_local_first`, `Error::Local`, 7 new tests.

New files:

- `.github/workflows/arabic-benchmark.yml` (6,490 bytes): hosted Arabic
  ASR benchmark (pinned whisper.cpp v1.9.6 + FLEURS `ar_eg` + base model
  hashes, strict real tests, 30-clip evaluation, validator, artifacts).
- `AUDIT/WAVE21_BLOCKER_REGISTRY.md` (31,580 bytes): full Wave 21 blocker
  registry (original description, root cause, evidence, dependencies,
  alternatives, selected solution, implementation, tests, limits, status).
- `AUDIT/WAVE21_PHASE25_MATRIX.md` (6,272 bytes): APP-01..APP-06 matrix,
  Phase 2.5 overall `PARTIAL`.
- `AUDIT/WAVE21_FINAL_REPORT.md` (39,971 bytes): per-D-ID/APP-ID report.
- `AUDIT/SESSION_CONTINUITY.md` (10,186 bytes): session checkpoint.
- `AUDIT/ENGINEERING_DECISIONS.md` (9,158 bytes): ADR-W21-01..09.
- `AUDIT/INTEGRATION_STATE.md` (this file).
- `crates/forced-alignment/tests/fixtures/arabic.wav` (99,884 bytes): real
  Arabic audio fixture, SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`.
- `crates/forced-alignment/tests/real_whisper_arabic.rs` (4,679 bytes):
  real whisper.cpp Arabic forced-alignment test (requires external
  whisper-cli + model env; does not print the strict-run guard phrase).
- `crates/local-providers/examples/translate_local.rs` (2,851 bytes):
  manual real-runtime translation probe.
- `crates/local-providers/src/translation.rs` (35,368 bytes): 1,031 lines,
  `LlamaCompletion` adapter + 13 unit tests.
- `packaging/linux/subtitle-edit.desktop` (412 bytes): desktop entry;
  `desktop-file-validate` PASSED.
- `scripts/build_linux_deb.sh` (5,050 bytes): unsigned `.deb` builder.
- `scripts/verify_linux_deb.sh` (3,422 bytes): `.deb` verifier.
- `scripts/verify_arabic_benchmark.py` (4,261 bytes): report validator.

No changes to Wave 20 tracked audit files (`AUDIT/DEFECT_REGISTER.md`,
`AUDIT/UPDATED_ROADMAP.md`, `AUDIT/ACCESSIBILITY_AUDIT.md`, historical
Wave reports, `AUDIT/results/` Wave 19 reports). `README.md` and
`CHANGELOG.md` updated for current state.

## Test-count delta (Wave 20 → Wave 21)

Wave 20 baseline 2817 passed / 0 failed (67 result lines) at `50a15d0`.
Wave 21: **2851 passed, 0 failed, 0 ignored, 68 result lines** — delta +34:

| Area | New tests |
| --- | --- |
| `forced-alignment` crate unit tests | +8 (15 total) |
| `forced-alignment` real whisper Arabic integration test | +1 |
| `local-providers` translation adapter tests (`translation.rs`) | +13 |
| `translation-engine` local-first tests | +7 (19 total incl. 8 migration) |
| `apps/desktop` dialog focus restoration (a11y/app/media files) | +3 (301 total) |
| `audio-engine` playback process-sink tests | +2 |

## Local verification results

All local commands serialized with
`flock -w 7200 /tmp/opencode/w13-cargo.lock env CARGO_TARGET_DIR=/tmp/opencode/w13-integration-target CARGO_BUILD_JOBS=2`
(Rust 1.100.0, edition 2024, `unsafe_code = "forbid"`).

- **Final gate** (`/tmp/opencode/wave21-final-gates.log`, exit 0,
  `2026-12-26T18:08:24Z` → `2026-12-26T18:10:23Z`):
  - `cargo fmt --all -- --check` — PASSED
  - `cargo clippy --workspace --all-targets --locked -- -D warnings` — PASSED
  - `cargo check --workspace --locked` — PASSED
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` — PASSED
  - `cargo build --locked -p subtitle-edit-cli -p subtitle-edit-desktop` — PASSED
  - `scripts/build_linux_deb.sh` + `scripts/verify_linux_deb.sh` — PASSED
  - `cargo test --workspace --locked` — **2851 passed, 0 failed, 0 ignored
    over 68 result lines**, with
    `SUBTITLE_RUST_WHISPER_CLI=/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli`
    and `SUBTITLE_RUST_WHISPER_MODEL=/tmp/opencode/models/ggml-base.bin`
    - `forced-alignment` crate: 15 passed; `real_whisper_arabic`:
      `real_whisper_cli_aligns_an_arabic_transcript` passed in 7.73 s
      (`/tmp/opencode/wave21-real-arabic-final.log`)
    - `asr-engine`: 57 lib passed; `real_whisper_integration`:
      `real_whisper_cli_transcribes_speech_into_aligned_words` passed in
      3.05 s (`/tmp/opencode/wave21-real-asr-final.log`)
    - `local-providers`: 15 passed (13 new translation tests)
    - `translation-engine`: 19 passed (11 lib incl. 7 new + 8 migration)
    - `apps/desktop`: 301 passed
    - `crates/audio-engine`: passed incl. 2 new playback tests
- **Scripts/static checks** (`/tmp/opencode/wave21-validator-final.log`):
  - `bash -n scripts/build_linux_deb.sh scripts/verify_linux_deb.sh` — PASSED
  - `python3 -m py_compile scripts/verify_arabic_benchmark.py` — PASSED
    (`scripts/__pycache__` removed after check)
  - YAML parse — PASSED: `arabic-benchmark.yml` 1 job, `release.yml`
    3 jobs, `ci.yml` 8 jobs
  - `desktop-file-validate packaging/linux/subtitle-edit.desktop` — PASSED
  - `python3 scripts/verify_arabic_benchmark.py
    AUDIT/results/fleurs-ar_eg-whisper-cpp-30/base/report.json` — PASSED
    (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
    normalized_cer=0.1372 language='ar' model='ggml-base.bin'`)
  - `python3 scripts/verify_arabic_benchmark.py
    AUDIT/results/fleurs-ar_eg-whisper-cpp-30/tiny/report.json` — PASSED
    (`0.6441 / 0.5702 / 0.2333 / 0.1961 model='ggml-tiny.bin'`)
  - Negative validator test (`/tmp/opencode/wave21-bad-report.json`,
    29 clips) — exit 1, `FAIL: dataset clips 29 != 30`
  - `git diff --check` — PASSED
- **Gitleaks** (2026-12-26T18:09Z):
  - `gitleaks git --no-banner --redact .` — PASSED, 503 commits,
    20,325,707 bytes (20.33 MB), no leaks
    (`/tmp/opencode/wave21-gitleaks-git.log`)
  - `gitleaks dir --no-banner --redact .` — PASSED, 11,185,325 bytes
    (11.19 MB), no leaks (`/tmp/opencode/wave21-gitleaks-dir.log`)
  - Final re-run after Wave 21 commits: `gitleaks git` — PASSED, 505
    commits, 20,570,753 bytes (20.57 MB), no leaks
    (`/tmp/opencode/wave21-gitleaks-git-final.log`); `gitleaks dir` — PASSED,
    11,305,125 bytes (11.31 MB), no leaks
    (`/tmp/opencode/wave21-gitleaks-dir-final.log`)
- **Supply-chain audit/deny** — offline PASSED against cached DB; online
  refresh BLOCKED:
  - `cargo audit --file Cargo.lock --no-fetch` — PASSED exit 0 against 1,689
    advisories / 451 dependencies; 2 allowed warnings: `ttf-parser 0.25.1`
    RUSTSEC-2026-0192 ("No fixed upgrade is available!") and `lru 0.16.4`
    RUSTSEC-2026-0253 ("Upgrade to >=0.18.2 (patched)") from
    `/root/.cargo/advisory-db` commit
    `6c06395c4661f1b5e775137d274fe4a5b7bab578` dated
    2026-12-23T11:09:34+01:00 (`/tmp/opencode/wave21-audit-offline-final.log`,
    721 bytes, SHA-256
    `219a5c3fc060de48fc148a8e57bf320b18bec1595d2c016d82b86ff4e44368c1`;
    first run `/tmp/opencode/wave21-audit-offline.log`).
  - `cargo deny --offline check` — PASSED exit 0 (`advisories ok, bans ok,
    licenses ok, sources ok`; warnings only: 21 duplicate crate entries and 2
    unmatched license allowances `CC0-1.0` / `MIT-0`;
    `/tmp/opencode/wave21-deny-offline-final.log`, 112,867 bytes, SHA-256
    `bfe47a141f58866d6e03402e32ef848f13266cf2457106cfb5c7349ebb1ea8df`;
    cargo-deny cache `/root/.cargo/advisory-dbs/advisory-db-3157b0e258782691`
    at same commit). `cargo deny --offline -L info check advisories` gathered
    340 crates, `advisories ok: 0 errors, 0 warnings, 0 notes`
    (`/tmp/opencode/wave21-deny-offline2.log`); offline debug log filtered
    optional `iced_wgpu 0.14.0`, `cryoglyph 0.1.0`, `lru 0.16.4` from the
    checked graph.
  - Online refresh — BLOCKED (not passes): `cargo audit --file Cargo.lock`
    exit 1, could not fetch RustSec advisory DB (`Transport handshake failed
    ... operation timed out`; `/tmp/opencode/wave21-audit.log`);
    `cargo deny check` exit 124 after 90 s timeout, empty log
    (`/tmp/opencode/wave21-deny.log`, 0 bytes). Cached DB is from 2026-12-23;
    online freshness is not claimed.
- **Error memory:** total **415** rows after Wave 21 additions
  (`$HOME/.local/share/opencode/errors.db`):
  - 3 rows from Wave 21 development (2026-12-26): clippy
    `unwrap_or_default`, clippy disallowed `std::fs::read`, rustdoc private
    intra-doc link
  - 5 rows from checks/offline attempts: `cargo audit` network failure,
    `cargo deny` timeout, GitHub network outage (deployment /
    `network-outage`), `cargo deny check advisories -L debug` unexpected
    argument `-L` (exit 2; global flags must precede the subcommand), and
    `CARGO_NET_OFFLINE=true` cargo-deny advisories timeout (exit 124; use
    `--offline` before the subcommand)
  - Each inserted with explicit column names and verified by `SELECT`.
- **Real local model probe** (CPU-only, no paid inference):
  - `/usr/bin/llama-completion` version 8681 (Debian), SHA-256
    `dd30f101203140135b3e6845966ecc3ed46f32f67950c5ba854f826bb562d31d`
    (2,297,600 bytes)
  - Qwen2.5-1.5B-Instruct Q4_K_M GGUF 1,117,320,736 bytes, SHA-256
    `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`
  - Input `Hello, my friend.` target `ar` → stdout `مرحبا، صديقي.`;
    `elapsed_seconds=8` including ~3.07 s cargo build step
    (`/tmp/opencode/wave21-llama-probe.stdout`,
    `/tmp/opencode/wave21-llama-probe.stderr`,
    `/tmp/opencode/wave21-llama-probe-time.log`)
- **Real whisper.cpp** pinned v1.9.6, `whisper-cli` at
  `/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli`,
  `ggml-base.bin` 147,951,465 bytes SHA-256
  `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`.

## Packaging deliverable

- Artifact: `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb`
- Size: **57,425,608 bytes**
- SHA-256:
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`
- Metadata verified: Package `subtitle-edit`, Version `0.1.0`, Architecture
  `arm64`, Maintainer `ZeidexSoft`, Installed-Size 386,904 KiB, unsigned.
- Contents: desktop binary `subtitle-edit`, CLI `subtitle-edit-cli`, hicolor
  icons (32/64/128/512), `subtitle-edit.desktop`, README, LICENSE under
  `/usr/share/doc/subtitle-edit/`; no maintainer scripts.
- Checks PASSED: `dpkg-deb --info` / `--contents`, `desktop-file-validate`,
  extracted CLI `--version` → `subtitle-edit-cli 0.1.0`, 15 s `xvfb-run`
  launch smoke (process stayed alive for the window).
- Build/verify logs: `/tmp/opencode/wave21-deb-build.log`,
  `/tmp/opencode/wave21-deb-verify.log`; combined in
  `/tmp/opencode/wave21-final-gates.log`.

## Arabic benchmark inputs and validation

Pinned hosted-workflow inputs:

| Input | Pinning | Size | SHA-256 |
| --- | --- | --- | --- |
| whisper.cpp | tag `v1.9.6`; tag object `00c1630c14fc8fc187aa4c5ae3975d81ac2e6517`; peeled commit `96ec4d9823e9d0211944172da35f9f29134af990` | built from source | n/a |
| FLEURS `ar_eg` TSV (`data/ar_eg/test.tsv`) | revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd` | 324,236 bytes | `af9b9aa3f99c39f90e7f8417f10f2f45a7f783441c6a27abfc2c1bededed4af1` |
| FLEURS `ar_eg` audio (`data/ar_eg/audio/test.tar.gz`) | same revision | 243,532,527 bytes | `787dc348725c0924ff58c8e379d4ef41a7e488dc2ab2990a0eba4a063856edb1` |
| `ggml-base.bin` | Hugging Face `ggerganov/whisper.cpp` | 147,951,465 bytes | `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe` |

- Local input hashes matched the workflow values exactly
  (`/tmp/opencode/fleurs-ar_eg-test.tsv`,
  `/tmp/opencode/fleurs-ar_eg-test.tar.gz`,
  `/tmp/opencode/models/ggml-base.bin`).
- Validator ceilings: 30 clips; strict WER ≤ 0.70; normalized WER ≤ 0.60;
  normalized CER ≤ 0.25; dataset/model identity; non-empty hypotheses;
  finite rates.
- Wave 19 measured local results (historical, FLEURS `ar_eg`, 30 clips):
  - `ggml-base.bin`: strict WER 53.8983%, normalized WER 44.3316%, strict
    CER 17.2120%, normalized CER 13.7168%
  - `ggml-tiny.bin`: strict WER 64.4068%, normalized WER 57.0220%, strict
    CER 23.3312%, normalized CER 19.6052%
- Hosted workflow `.github/workflows/arabic-benchmark.yml`:
  `IMPLEMENTED_UNVERIFIED` / `NOT RUN` (GitHub network outage).

## Accessibility decisions and evidence

- APP-04 `IMPLEMENTED_UNVERIFIED`: `a11y::dialog_return_target(saved, open)`
  and `app.rs::focus_after_dialog(saved)` restore the saved focus target
  after each of the 9 blocking `rfd::FileDialog` sites if still in the active
  focus ring, otherwise `FocusTarget::Editor`. Tests:
  `dialog_return_restores_a_visible_target_and_falls_back_to_the_editor`,
  `closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor`.
  Per-platform native dialog behavior not measured.
- APP-05 `BLOCKED_TECHNICAL`: Iced 0.14 has no live-region/AccessKit
  announcement surface and host has no screen reader/AT-SPI (`pyatspi`
  absent); status text stays plain. No support claimed.
- No window manager under Xvfb; only bounded 15 s launch smoke and
  application-level tests. Phase 2.5 overall: `PARTIAL`
  (`AUDIT/WAVE21_PHASE25_MATRIX.md`). No WCAG conformance claim.

## Hosted verification and network blockers

Observed during final part of the session (2026-12-26T18:00–18:21Z):

- `curl -m 15 https://api.github.com` — exit 28, `http=000` (connect timeout)
- `git ls-remote origin HEAD` — exit 124 (timeout)
- `gh auth status` — timeout trying to log in to `github.com` account
  `zeiad6`
- Re-probed at 2026-12-26T18:21:01Z after local commits: `curl -m 15`
  still exit 28 (`api_http=000`), `git ls-remote origin HEAD` still
  `lsremote_exit=124`, `gh auth status` still `Timeout trying to log in to
  github.com account zeiad6`.
- Re-probed again at 2026-12-26T18:30:04Z: `curl -m 12
  https://api.github.com` exit 28 (`http=000`, 12.00 s); `git ls-remote
  origin HEAD` exit 124; `gh auth status` printed the same login timeout.

Consequences:

- Branch `engineering/wave21-integration` is **not pushed**; no PR created.
- Hosted Wave 21 CI, `Arabic ASR benchmark`, Security and Release
  (`dry_run=true`) workflows — **NOT RUN / BLOCKED_EXTERNAL_RESOURCE**.
  No hosted run URLs exist for Wave 21.
- Remote `origin/main` remains `d412c9a`; local `main` remains `d412c9a`.
- Local vs remote hash: local Wave 21 HEAD is ahead of remote `origin/main`
  by the local commit(s) recorded in git history and the session handoff.

## Unverified residuals (never claim these)

- Audible hardware playback (no `/dev/snd`, `/dev/snd` denied); only PCM
  loopback/process-child tests.
- Native dialog behavior on Windows/macOS/Linux desktop sessions (APP-04)
  and screen-reader announcements (APP-05).
- Windows/macOS desktop behavior (D-022); scroll latency and Slint
  comparison (D-023).
- GPU inference and live paid-provider calls (D-024); paid inference
  prohibited and no GPU present.
- Online-fresh RustSec advisory audit and `cargo deny` (network timeout) —
  do not mark D-030/D-055 as resolved/re-verified; offline checks passed
  against the 2026-12-23 cached DB and both remain open upstream advisories.
- Hosted `.deb` build/validation, tag-gated release publication and
  `SHA256SUMS`/provenance (D-033 owner approval required).
- Signing certificates and Windows/macOS installers (D-019); `.deb` is
  unsigned.
- Upstream Google Lens credential rotation (D-015 belongs to upstream
  repository owner).
- SonarCloud fresh scan (D-032 external service; not a required gate).
- Desktop/CLI wiring for forced alignment and local translation; model and
  runtime not bundled.
- Hosted Arabic benchmark workflow execution.

## Next commands when network is restored

```bash
cd /tmp/opencode/subtitleedit-wave21
timeout 15 curl -sS -o /dev/null -w '%{http_code}\n' https://api.github.com
git push -u origin engineering/wave21-integration
gh pr create --base main --head engineering/wave21-integration \
  --title "Wave 21: forced alignment, local translation, .deb, a11y, Arabic benchmark" \
  --body-file <(printf '%s\n' "Wave 21 blocker resolution and project completion. See AUDIT/WAVE21_FINAL_REPORT.md and AUDIT/WAVE21_BLOCKER_REGISTRY.md.")
gh run list --branch engineering/wave21-integration --limit 10
# Watch CI + Arabic ASR benchmark; rerun failed/cancelled macOS jobs if any:
# gh run rerun <run-id> --failed
# Tagless release dry run (never a tag/publication):
gh workflow run release.yml --ref engineering/wave21-integration -f dry_run=true
# Re-run online supply-chain checks once network allows (offline cached pass
# already recorded: cargo audit --file Cargo.lock --no-fetch; cargo deny --offline check):
cargo audit --file Cargo.lock
cargo deny check
```

Record all run IDs, job results and any new failures in
`$HOME/.local/share/opencode/errors.db` and this file; do not create a tag,
release, paid inference call or credential disclosure without explicit owner
approval.
