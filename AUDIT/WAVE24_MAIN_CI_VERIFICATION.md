# Wave 24 — Post-Merge Hosted Verification on `main@e661374`

- Date: 2026-12-27 (UTC)
- Repository: `zeiad6/subtitleedit-rust`, checkout
  `/root/Downloads/subtitleedit-rust`
- Verified commit: `main` = `origin/main` =
  `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953` — merge of PR #65
  (`feat/design-polish-wave24`, docs record `c9ee5ef`)
- Scope: hosted workflow matrix executed against the merged `main` HEAD after
  PR #65; no code, asset, workflow, Cargo or skill change in this record.
- Previous record: [`AUDIT/WAVE24_DESIGN_POLISH.md`](WAVE24_DESIGN_POLISH.md)
  (PR-head runs `587a0c3` / `46df5ce`).

Status vocabulary: `PASSED`, `FAILED`, `CANCELLED`, `SKIPPED`, `NOT_RUN`.
A cancelled job with zero steps means GitHub never acquired a runner for it;
it is not a test failure.

## 1. Result summary

| Workflow | Run | Trigger | Attempt | Conclusion | Jobs |
| --- | --- | --- | ---: | --- | --- |
| CI (`ci.yml`) | [52127747553](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52127747553) | `push` to `main` | 2 | `PASSED` | 11 / 11 `success` |
| Arabic ASR benchmark (`arabic-benchmark.yml`) | [52127747500](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52127747500) | `push` to `main` | 1 | `PASSED` | 1 / 1 `success` |
| Security (`security.yml`) | [52132544633](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52132544633) | `workflow_dispatch` | 1 | `PASSED` | 5 / 5 `success` |
| Fuzz (`fuzz.yml`) | [52132553207](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52132553207) | `workflow_dispatch` | 1 | `PASSED` | 1 / 1 `success` |
| Release (`release.yml`, `dry_run=true`) | [52132561500](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52132561500) | `workflow_dispatch` | 2 | `PASSED` | 6 / 6 `success`; publish/attest `SKIPPED` by design |

All five runs report `head_sha = e6613747b74aa241eb6ee1fdd063e5f8dc3ee953`,
`head_branch = main`.

## 2. Job timings (UTC, 2026-12-27)

### CI `52127747553` attempt 2

| Job | Result | Started → completed |
| --- | --- | --- |
| `macos` | `success` | 15:36:46 → 15:44:27 |
| `benchmark` | `success` | 15:08:36 → 15:09:45 |
| `clippy (ubuntu-latest)` | `success` | 15:08:51 → 15:09:29 |
| `test (windows-latest)` | `success` | 15:08:32 → 15:10:45 |
| `check (ubuntu-latest)` | `success` | 15:08:37 → 15:09:20 |
| `desktop` | `success` | 15:08:44 → 15:11:13 |
| `media-ocr` | `success` | 15:08:48 → 15:10:46 |
| `test (ubuntu-latest)` | `success` | 15:08:36 → 15:09:50 |
| `fmt` | `success` | 15:08:37 → 15:08:54 |
| `check (windows-latest)` | `success` | 15:08:32 → 15:09:47 |
| `clippy (windows-latest)` | `success` | 15:08:32 → 15:09:51 |

Attempt 1 (15:08:29Z): 10 / 11 jobs `success`; `macos` was `cancelled`
(15:08:30 → 15:23:31, `runner_name` empty, zero steps recorded — runner not
acquired; infra). `gh run rerun 52127747553 --failed` ran only `macos`; it
passed in 7m 41s. Attempt 2 updated 15:44:28Z.

### Arabic ASR benchmark `52127747500`

- `arabic-benchmark`: `success`, 15:08:36 → 15:12:08.
- Measured output: `clips=30 strict_wer=0.5390 normalized_wer=0.4433
  strict_cer=0.1721 normalized_cer=0.1372 language='ar'
  model='ggml-base.bin'`.

### Security `52132544633`

| Job | Result | Started → completed |
| --- | --- | --- |
| `gitleaks` | `success` | 15:47:01 → 15:47:11 |
| `audit` | `success` | 15:47:01 → 15:47:18 |
| `deny` | `success` | 15:47:02 → 15:47:22 |
| `sbom` | `success` | 15:47:02 → 15:47:22 |
| `codeql` | `success` | 15:47:00 → 16:02:14 |

### Fuzz `52132553207`

- `fuzz-smoke`: `success`, 15:47:04 → 15:51:42.

### Release dry run `52132561500` attempt 2

| Job | Result | Started → completed |
| --- | --- | --- |
| `build (x86_64-unknown-linux-gnu)` | `success` | 15:47:20 → 15:50:14 |
| `build (x86_64-pc-windows-msvc)` | `success` | 15:47:05 → 15:51:06 |
| `build (x86_64-apple-darwin)` | `success` | 15:47:19 → 15:54:32 |
| `build (aarch64-apple-darwin)` | `success` | 16:04:09 → 16:07:36 |
| `sbom` | `success` | 16:07:44 → 16:08:05 |
| `release` | `success` | 16:08:12 → 16:08:29 |

Attempt 1 (15:47:02Z): Linux, Windows and x86_64 macOS builds `success`;
`build (aarch64-apple-darwin)` was `cancelled` (15:47:03 → 16:02:04,
`runner_name` empty, zero steps — runner not acquired after 15 minutes);
`sbom` and `release` were `skipped` downstream. `gh run rerun 52132561500
--failed` passed the aarch64 job, then `sbom` and `release`. Attempt 2
updated 16:08:29Z.

## 3. Release dry-run validation evidence (run `52132561500`)

From the `release` job log (steps: `Collect artifacts and generate
SHA256SUMS` success, `Validate release artifacts` success, `Attest build
provenance` **skipped**, `Publish GitHub release` **skipped**, `Upload
validation artifacts (dry run evidence)` success):

- Workspace version `0.1.0`; release CLI `--version` reports `0.1.0`;
  release desktop `--version` reports `0.1.0`; `.deb` version `0.1.0`;
  `.deb` binaries report `0.1.0`.
- `sha256sum -c SHA256SUMS` printed **38 `OK` entries** (9 release artifacts
  + 29 CycloneDX SBOM files); step finished `✓ All checksums verified` and
  `✓ All artifact validation passed`.
- Dist file sizes reported by the validation step:

| File | Bytes |
| --- | ---: |
| `subtitle-edit-linux-x64.tar.gz` | 14,743,860 |
| `subtitle-edit-windows-x64.zip` | 11,915,458 |
| `subtitle-edit-macos-arm64.tar.gz` | 11,041,245 |
| `subtitle-edit-macos-x64.tar.gz` | 11,636,283 |
| `subtitle-edit_0.1.0_amd64.deb` | 10,850,830 |
| `subtitle-edit-0.1.0-1.x86_64.rpm` | 10,854,292 |
| `subtitle-edit-0.1.0-windows-x64-setup.exe` | 8,553,920 |
| `subtitle-edit-0.1.0-macos-arm64.dmg` | 12,036,975 |
| `subtitle-edit-0.1.0-macos-x64.dmg` | 13,181,935 |

- Workflow artifacts (11 total, none expired):

| Artifact | Bytes | ID |
| --- | ---: | ---: |
| `subtitle-edit-linux-x64` | 14,709,091 | 17985256601 |
| `subtitle-edit-linux-deb` | 10,848,967 | 17984493783 |
| `subtitle-edit-linux-rpm` | 10,845,640 | 17984992338 |
| `subtitle-edit-windows-x64` | 11,893,173 | 17985107160 |
| `subtitle-edit-windows-x64-installer` | 8,201,081 | 17985860196 |
| `subtitle-edit-macos-x64` | 11,620,717 | 17985342046 |
| `subtitle-edit-macos-x64-dmg` | 13,151,536 | 17984898272 |
| `subtitle-edit-macos-arm64` | 11,026,147 | 17986606254 |
| `subtitle-edit-macos-arm64-dmg` | 11,997,998 | 17986193306 |
| `sbom` | 269,393 | 17986560434 |
| `release-validation` | 104,564,295 | 17986236535 |

The `release-validation` artifact bundles the dist files, `SHA256SUMS` and
the CycloneDX JSON SBOMs; the download to this workstation was not completed
(large download; workflow's own `sha256sum -c` verification recorded above
stands as the evidence). Installers remain unsigned (D-019).

## 4. Repository state

- `main` = `origin/main` = `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953`;
  working tree clean except protected untracked `.opencode/state/`,
  `@agent-templates`, `SubtitleEdit`.
- Open PRs: 0. Tags: 0. GitHub Releases: 0 (D-033).
- This verification added audit documentation only; code, assets,
  workflows, `Cargo.lock` and skills are unchanged from `e661374`.
- Run IDs for any audit-doc-only follow-up commit are recorded in the
  untracked continuity handoff (`.opencode/state/handoff.md`), following the
  Wave 23 pattern.

## 5. Non-claims and blockers

- No release tag, GitHub Release, publication, signing or notarization was
  performed (`D-033`, `D-019` — `BLOCKED_EXTERNAL_AUTHORIZATION`).
- The `Attest build provenance` and `Publish GitHub release` steps were
  `SKIPPED` by design under `dry_run=true`.
- `codeql` / `sbom` results are CI evidence; `D-030` (`ttf-parser 0.25.1`
  RUSTSEC-2026-0192) and `D-055` (`lru 0.16.4` RUSTSEC-2026-0253, not in the
  resolved feature graph) remain open/blocked upstream; `cargo deny` passes.
- Windows/macOS interactive GUI rendering (D-022/W23-L4), macOS Finder open
  (D-105), hardware audio (D-018) and APP-01/03/04 interactive accessibility
  verification remain unmeasured; APP-05/W23-L1/L2 remain
  `BLOCKED_TECHNICAL` (iced 0.14 layers absent).
- The cancelled jobs on attempt 1 of CI and Release ran zero steps (no
  runner acquired); they were rerun with `gh run rerun <id> --failed` and no
  source change.
