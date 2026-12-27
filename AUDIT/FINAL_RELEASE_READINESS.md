# Final Release Readiness — 2026-12-27

Scope: the final completion mission on `zeiad6/subtitleedit-rust` (version
0.1.0, pre-1.0). This record states what is ready, what is blocked, and who
owns the remaining decision. The mission **did not** create a tag, a release,
a signed installer or an upload.

**Mission status: `PARTIALLY_COMPLETED`.**
**Release posture: NOT READY TO PUBLISH** — publishing is deliberately gated
on owner authorization and signing credentials (D-033, D-019).

## 1. Gate status on the final tree

Local gates ran on the tree that became the documentation commit after
`a01e3eaf72397d26d7af1b217f7bbf38c2cdfc0c` (details and log paths in
`AUDIT/FINAL_TEST_EVIDENCE.md`).

| Gate | Where | Result |
|---|---|---|
| `cargo fmt --all -- --check` | local | PASS (exit 0) |
| `git diff --check` | local | PASS (exit 0) |
| `cargo check --workspace --all-targets --locked --offline` | local | PASS (exit 0) |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | local Linux; hosted Ubuntu/Windows/macOS | PASS (exit 0; hosted CI `52179214717` on `a01e3ea` 11/11; Windows `needless_return` fixed in `8f50469`) |
| `cargo test --workspace --locked --offline --no-fail-fast` | local | **PASS — 2948 passed, 0 failed, 0 ignored** across 70 result lines |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --offline` | local | PASS (exit 0) |
| Hosted CI (`ci.yml`) | GitHub Actions | `a01e3ea`: run `52179214717` **success, 11/11 jobs** (fmt, check/clippy/test on Ubuntu, Windows, macOS, desktop, media-ocr strict, benchmark). Final commit: see §5 |
| Hosted Arabic benchmark (`arabic-benchmark.yml`) | GitHub Actions | `a01e3ea`: run `52179214715` success (30 FLEURS `ar_eg` clips). Final commit: see §5 |
| `cargo audit` | local | PASS with 5 allowed warnings (ttf-parser 0.25.1, zbus_names, zvariant, zvariant_derive, lru 0.16.4); local **yanked-crate check timed out — NOT VERIFIED** (D-111) |
| `cargo audit --file Cargo.lock` (hosted) | Security workflow | compensating check for D-111; baseline `52136371187` success; final commit see §5 |
| `cargo deny check` | local | PASS: `advisories ok, bans ok, licenses ok, sources ok` (22 duplicate warning lines, pre-existing) |
| gitleaks full history | local at `a01e3ea`; hosted Security | local: 545 commits, ~22,001,928 bytes, **no leaks**, exit 0; hosted baseline `52136371187` success; final commit see §5 |
| CodeQL + SBOM (hosted Security) | Security workflow | baseline `52136371187` 5/5 success (`deny`, `sbom`, `codeql`, `audit`, `gitleaks`); final commit see §5 |
| Fuzz smoke (`fuzz.yml`) | GitHub Actions | baseline `52136378195` success (`fuzz-smoke`); final commit see §5 |
| Tagless release dry run (`release.yml`, `dry_run=true`) | GitHub Actions | baseline `52136385095` success (6/6: 4 target builds + `sbom` + `release`); final commit see §5 |

## 2. Release dry-run evidence

- Workflow: `.github/workflows/release.yml`, triggered by `v*` tags or
  `workflow_dispatch` with the required boolean input `dry_run` (default
  `true`); the dispatch used `dry_run=true`.
- Jobs: `build (x86_64-pc-windows-msvc)`, `build (aarch64-apple-darwin)`,
  `build (x86_64-apple-darwin)`, `build (x86_64-unknown-linux-gnu)`, `sbom`,
  `release` — 6 jobs.
- Baseline run `52136385095` on `f3a336e`: success. Prior Wave 24 dry run
  `52132561500` recorded 9 release artifacts plus 29 CycloneDX SBOM files
  with 38/38 `SHA256SUMS` entries verified and workspace version 0.1.0
  (`AUDIT/RELEASE_READINESS.md`). The workflow was not changed in this
  mission.
- Publish/attest steps are skipped when `dry_run=true` and are tag-gated;
  the workflow uses `contents: read`, so the dry run cannot publish. No
  package registry or GitHub Release was touched.
- Unsigned: installers/artifacts have no code signature or notarization
  (D-019). The dry run verifies packaging, not signing.

## 3. Blockers and allowed statuses

Only the mission's final status vocabulary is used.

| Item | Allowed status | Detail |
|---|---|---|
| D-033 — version tag and GitHub release publication | `BLOCKED_EXTERNAL_AUTHORIZATION` | Requires the owner's explicit authorization; `git tag -l` empty and `gh release list` empty at handover |
| D-019 — code signing and notarization | `BLOCKED_EXTERNAL_AUTHORIZATION` | Signing certificates, notarization credentials and secrets are owner-held; installers remain unsigned |
| D-015 — upstream C# credential rotation | `BLOCKED_EXTERNAL_RESOURCE` | Upstream repository action, outside this workspace; the Rust history has no known leaks |
| D-018 — audible audio verification | `BLOCKED_EXTERNAL_RESOURCE` | No audio output device on the headless host; decoded PCM paths are tested, audibility is not claimed |
| D-030 — `ttf-parser 0.25.1` unmaintained (RUSTSEC-2026-0192) | `BLOCKED_EXTERNAL_RESOURCE` | No fixed upstream release; tracked and allowed with re-evaluation condition |
| D-055 — `lru 0.16.4` unsound (RUSTSEC-2026-0253) | `BLOCKED_EXTERNAL_RESOURCE` | Fixed upstream at `>=0.18.2`, not yet adopted in the dependency graph; tracked |
| D-023 — scroll latency / Slint evaluation | `BLOCKED_TECHNICAL` | Not reproducible on this host; iced 0.14 virtualized grid remains |
| D-024 — paid provider and GPU inference | `BLOCKED_TECHNICAL` | No paid calls authorized; no GPU on host; offline gate intact |
| D-105 — macOS Finder document open | `BLOCKED_TECHNICAL` | Needs an approved safe bridge or FFI/`unsafe` exception (`unsafe_code = "forbid"`) |
| D-022 — Windows/macOS interactive GUI verification | `BLOCKED_TECHNICAL` | Only Linux Xvfb/headless verification is available here |
| APP-05 / W23-L1 / W23-L2 — screen-reader live regions and motion | `BLOCKED_TECHNICAL` | iced 0.14 has no AccessKit tree/live-region API; not claimed |
| D-032 — SonarCloud non-required checks | `PARTIALLY_COMPLETED` | External quality service, not a required gate; annotations addressed in prior waves, rerun outside this mission |
| D-108 — desktop spell-check window/manager/undo/UseAlways | `NOT_IMPLEMENTED` | Engine + CLI exist; desktop integration absent (P1) |
| D-110 — spell-check internals parity | `PARTIALLY_COMPLETED` | No ChangeAllDictionary rewrite, UseAlways list, NoBreakAfterList, bundled dictionaries, Voikko/in-process Hunspell; scalar indices not UTF-16 |
| D-112 — CLI subset of `seconv` | `PARTIALLY_COMPLETED` | 12 subcommands / 23 long flags vs 10 / 121 options (131 `ShowParameter` entries); no `--settings` overlay |
| D-111 — local yanked-crate audit query | `IMPLEMENTED_UNVERIFIED` | Host registry timeout locally; hosted Security workflow runs the check (result in `AUDIT/FINAL_TEST_EVIDENCE.md`) |
| Independent second-model review | `BLOCKED_EXTERNAL_RESOURCE` | Subagent provider errors and free usage limit; direct verification only (`AUDIT/FINAL_COMPLETION_BASELINE.md` §5) |
| Format long tail / AI engine long tail / UI breadth / accessibility / bundled models | `PARTIALLY_COMPLETED` | `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` and `AUDIT/FINAL_COMPETITIVE_SCORECARD.md` list each row |

## 4. What is ready

- Build, format, lint, documentation, unit/integration tests and dependency
  policy gates pass locally and in hosted CI on Linux, Windows and macOS.
- The new `spellcheck` crate, `lint` and `spellcheck` CLI verbs are covered
  by 28 + 13 + 2 + 10 tests (total +53 over the baseline) and documented in
  `README.md`, `docs/USER_GUIDE.md` and `CHANGELOG.md`.
- Packaging is reproducible through the tagless dry run; workspace versions
  are consistent at 0.1.0; SBOM generation works.
- Offline privacy gate, no-telemetry invariant, Arabic catalogue gate and
  the C# upstream reference are intact.

## 5. Final commit hosted verification

The documentation commit that contains this file triggers `ci.yml` and
`arabic-benchmark.yml` on push. Security, Fuzz and the tagless Release dry
run must be dispatched on `main` with:

```sh
gh workflow run security.yml --ref main
gh workflow run fuzz.yml --ref main
gh workflow run release.yml --ref main -f dry_run=true
```

The actual run IDs and conclusions for that commit are recorded in the
follow-up documentation commit and in the mission handover report; they were
not known when this file was written and are not guessed here. No tag was
pushed and no release was created during this mission (verified with
`git tag -l` and `gh release list` before handover).

## 6. Criteria before a first public release

1. Owner authorization for the version tag and GitHub Release (D-033) and
   provisioning of signing/notarization credentials (D-019).
2. Decision on the open P1 gaps: desktop spell-check UI (D-108), spell-check
   internals (D-110), CLI `seconv` breadth (D-112), and the AI/accessibility
   long tail recorded in the scorecard.
3. A hosted Security run on the release commit with `cargo audit` clean (or
   documented allowances) including the yanked-crate check (D-111).
4. Re-run the tagless Release dry run and record artifact/SBOM hashes for the
   release commit.
