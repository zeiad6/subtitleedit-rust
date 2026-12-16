# Initial CI baseline (mission start)

Measured 2026-12-16 with `gh run list` / `gh run view` against
`zeiad6/subtitleedit-rust`. This is the state the mission inherited; it is not a
claim that any of it is green now.

## 1. Pipeline inventory

| Workflow | State | Notes |
|---|---|---|
| `CI` | active | The gate: 12 jobs |
| `Fuzz` | active | Two libFuzzer targets, nightly toolchain override (`D-036`'s fix) |
| `Security` | active | Audit / CodeQL / secret scanning |
| `Release` | active | Tag-gated; never fired on a tag (`D-033`) |
| `Dependabot Updates` | active | Two closed PRs, one open branch pin |

**Branch protection on `main`** (verified via the API): 12 required status checks —
`desktop`, `check`/`clippy`/`test` on `ubuntu-latest`, `windows-latest`,
`macos-latest`, `fmt`, `media-ocr` — in `strict` mode (branch must be up to date),
with `required_linear_history`, no force pushes and no deletions. Required
signatures are off; `enforce_admins` is off.

**Releases: none.** `gh api .../releases` returns 0 — consistent with `D-033`
(NOT VERIFIED): both Release runs were tagless dispatches and the `release` job is
tag-gated, so no GitHub Release or checksum manifest exists.

## 2. Runs at mission start

| Run | Event / ref | Conclusion | Detail |
|---|---|---|---|
| `49634096449` | PR #14 (`docs/wave7-defect-register-v2`) | **success** | 12/12 jobs green |
| `49631406412` | PR #12 (`engineering/wave5-ocr-timeline` @ `907326e`) | **failure** | `test (ubuntu-latest)` + `media-ocr` fail on the ETXTBSY flake; `check (macos-latest)` cancelled |
| `49628175451` | PR #12 (same branch) | **failure** | Same failing test |
| `49625540717` | push `main` (`4233a40`) | **failure** | Every executed job succeeded; `check`/`test` (`macos-latest`) **cancelled** |
| `49622483426` | PR #13 (`wave7/p0-formats`) | **success** | Merged |
| `49619639211` / `…6638` / `…4908` | dispatch on PR #12 branch (Release / Fuzz / Security) | failure / success / success | Release failed; Fuzz and Security green |
| `49619606744` | PR #12 | **failure** | Earlier occurrence of the same test failure |

## 3. The `main` push run (`49625540717`) — failure with no failing job

`clippy (macos-latest)` succeeded (19:18:23 → 19:18:56). `check (macos-latest)` and
`test (macos-latest)` started with the run (19:18:20) and were **cancelled at
19:33:21–22**, one to two minutes after PR #12's run `49631406412` started (19:31:08).
The workflow's concurrency group is `ci-${{ github.ref }}`, and the two runs carry
different refs (`refs/heads/main` versus `refs/pull/12/merge`), so the documented
configuration does not explain the cancellation; the cause is recorded as **NOT
VERIFIED**. The consequence is recorded: two required checks cancelled, so the run's
conclusion is `failure` although every job that executed passed. `main` therefore
shows red for a reason no failed assertion supports.

**Wave-1 handling:** no workflow edit is made to force this green. The next real push
to `main` (the PR #14 merge) re-runs the full gate on a fresh commit, and that run —
not this one — is the evidence that counts.

## 4. The PR #12 failures — root cause and repair

Full analysis in `AUDIT/BRANCH_AND_PR_RECONCILIATION.md` §3. Summary:

- One test fails in both affected jobs: `tests::a_cancelled_probe_stops_the_tool_and_kills_it`
  (`crates/video-engine/src/lib.rs`), with `Error::Spawn { tool: "ffprobe",
  message: "Text file busy (os error 26)" }` — a just-written fake tool script
  answered `ETXTBSY` on the hosted runner's overlay filesystem. Known transient:
  mitigated once in `370cdb6`, not eliminated; passes on `main` in the same day's run.
- The `crates/testing` test `the_comparison_reports_a_real_difference` prints a panic
  line in the log but **passes**: it deliberately `catch_unwind`s the comparison
  assertion. It is not a failure.
- Repair: commit `384a54c` on the PR branch (rename-published scripts +
  bounded, classification-gated retry). **Verification pending**: the next CI runs on
  `384a54c` must show `test (ubuntu-latest)` and `media-ocr` green on that exact
  commit.

## 5. Verification standard for this mission

A check counts only when the run's head is the commit under evaluation. Old green
runs (`49622483426` for PR #13, `490…` IDs cited inside defect rows) prove their own
commits and nothing later. Re-runs triggered by pushes to the evaluated branch are
the only accepted evidence, and a cancelled required check is recorded as cancelled,
never as passed.

## 6. Runs that followed this baseline (still each on its own head)

| Run | Head | Event | Conclusion |
|---|---|---|---|
| `49682222719` | `384a54c` (PR #12 branch, after the Wave-1 repair) | pull_request | **success** — 12/12, closing the ETXTBSY failure |
| `49683863538` | `85330d6` (merge of PR #12) | push `main` | **success** |
| `49685241512` | `bd83b98` (PR #14 conflict resolution) | pull_request | **success** — 12/12 |
| `49685638906` | `85330d6` (dispatch) | Fuzz on `main` | in progress at the time of writing; result recorded when it completes |

The Fuzz dispatch is deliberate: PR #12 registered the new
`MatroskaChaptersXml` parser (`crates/subtitle-formats/src/matroska_chapters.rs`), and
the existing `subtitle_parse` fuzz target runs detection plus every registered loader
— mission §7.3 requires the new high-risk XML parser to be fuzzed, and the target
covers it once the loader is registered.