# Branch and PR reconciliation

Snapshot taken 2026-12-16 at the start of the master engineering mission, before any
implementation task was assigned. Method: `gh api` against `zeiad6/subtitleedit-rust`
plus local `git` inspection of every clone and worktree. Nothing in this record is
assumed: each row names the commit or run that proves it.

## 1. Remote branches

| Branch | Head | State |
|---|---|---|
| `main` | `00ce28f` — "Merge pull request #14 from zeiad6/docs/wave7-defect-register-v2" | Protected; PRs #12 and #14 merged into it this mission (see §3–§4) |
| `engineering/wave5-ocr-timeline` | `384a54c` — merged as `85330d6`, branch deleted | PR #12 (see §3) |
| `docs/wave7-defect-register-v2` | `bd83b98` — merged as `00ce28f`, branch deleted | PR #14 (see §4) |
| `wave7/p0-formats` | `e3082c7` | Merged into `main` by PR #13 (`4233a40`); retained |
| `engineering/completion-wave-2` | — | Merged by PR #4; retained |
| `feat/media-tracks`, `feat/media-playback-evaluation`, `fix/privacy-offline-disclosure` | — | Merged by PR #8, #9, #6; retained |
| `docs/record-wave1-merge`, `docs/wave-4-test-count` | — | Merged by PR #7, #5; retained |
| `dependabot/github_actions/*` (2) | — | PRs #1–#3 closed unmerged; retained |
| `feat/cli-media-tracks`, `fix/tool-cancellation` | — | Deleted on the remote during the 2026-12-15 fetch, after PRs #11 and #10 merged their work |

Local clones hold stale copies of two merged branches (`pr10` at `3748444`, `pr12` at
`90edeba`); the live PR #12 head is `384a54c`, not `90edeba`. Local branches
`docs/wave7-defect-register` (v1) and its `-v2` successor differ only by the v2 rows.

## 2. Worktrees on this machine

| Worktree | HEAD | Meaning |
|---|---|---|
| `/root/Downloads/subtitleedit-rust` | `75e238a` (docs/wave7-defect-register-v2) | Primary clone, clean |
| `/root/Downloads/se-rust-formats` | `e3082c7` (wave7/p0-formats, merged) | Wave-7 formats worktree; keep until the branch is pruned |
| `/root/Downloads/se-rust-pr12-integrate` | `907326e` (detached) | Integration copy of PR #12's pre-fix head; stale, prune after PR #12 merges |
| `/root/Downloads/se-rust-review12` | `90edeba` (detached) | Review copy of the same PR; stale, prune after PR #12 merges |
| `/root/Downloads/se-rust-fix-txtbsy` | `384a54c` (detached) | Wave-1 ETXTBSY fix worktree |
| `/root/Downloads/se-rust-wave0` | `engineering/wave0-audit` | This record's branch |

## 3. PR #12 — "engineering: wave 5/6 OCR timing and audio sync" (OPEN)

`headRefOid` before this mission: `907326e` ("docs: record the regenerated matrix and
the measured 1040-test count"). Diff against `main` (`4233a40`), by area:

| Area | Files | Size |
|---|---|---|
| Desktop | `apps/desktop/src/app.rs` +1129, `media.rs` +26, `ocr.rs` +91/−, `document.rs` +2 | Audio-sync and OCR-timeline UI |
| Audio | `crates/audio-engine/src/sync.rs` +1216 (new), `lib.rs` +80 | Offset detection, waveform analysis |
| Media | `crates/media-pipeline/src/lib.rs` +635 | Pipeline wiring |
| Formats | `crates/subtitle-formats/src/matroska_chapters.rs` +992 (new), `lib.rs` +31, `capability_matrix.rs` examples/tests | Matroska chapters |
| Tests | `crates/test-support/src/external_tools.rs` +62 (new) | Strict external-tool policy |
| Video | `crates/video-engine/src/lib.rs` +180, `tracks.rs` +34 | PNG frame extraction, strict-mode skips |

### CI history on this PR (hosted, 2026-12-15)

| Run | Event | Conclusion |
|---|---|---|
| `49619606744` | pull_request | failure |
| `49619639211` / `49619632638` / `49619624908` | workflow_dispatch (Release / Fuzz / Security) | failure / success / success |
| `49628175451` | pull_request | failure |
| `49631406412` | pull_request | failure |

### Failure root cause (verified in the run logs, in the source, and in git history)

`test (ubuntu-latest)` and `media-ocr` both fail on one test:

```
test tests::a_cancelled_probe_stops_the_tool_and_kills_it ... FAILED
thread 'tests::a_cancelled_probe_stops_the_tool_and_kills_it' panicked at
crates/video-engine/src/lib.rs:1312:9:
Spawn { tool: "ffprobe", message: "Text file busy (os error 26)" }
test result: FAILED. 30 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

The test spawns a fake tool script the helper `write_script` has just written. The
product answers the refused exec honestly as `Error::Spawn`. Git history shows this
exact flake was hit once before and mitigated in `370cdb6` ("tests: sync a fake tool
script to storage before spawning it", 2026-12-14): the sync-and-close made it rarer
but did not remove it on the hosted overlay filesystem. The same code passes on
`main` (run `49625540717`, `test (ubuntu-latest)` success at `4233a40`), so this is an
environmental transient the test helpers must survive, not a product defect.

### Wave-1 repair (this mission, commit `384a54c`, pushed to the PR branch)

1. Each of the three `write_script` helpers (`crates/video-engine/src/lib.rs`,
   `crates/video-engine/src/tracks.rs`, `crates/audio-engine/src/lib.rs`) now stages
   the script beside its final name, syncs, closes, chmods and **renames** it into
   place, so the published inode has never been open for writing under its final name.
2. `test_support::retry_while_text_busy` (new, `crates/test-support/src/external_tools.rs`)
   re-runs only an exact text-busy spawn refusal — bounded to 8 attempts 100 ms apart
   — and passes every other error through untouched. Three unit tests pin the policy.
3. The four cancellation tests that need a real child running wrap their call with it.

Nothing in the product code, the assertions, or the quality gates changed: the
cancellation assertions (typed `Cancelled` error, child pid gone, under 3 s) still
run against a real spawned child.

**Status: MERGED.** Verification chain, every run on its own head:

- Run `49682222719` on `384a54c`: **12/12 jobs green**, including the two that failed
  before (`test (ubuntu-latest)`, `media-ocr`).
- Run `49683863538` on the merge commit `85330d6` on `main`: **success**.
- PR #12 reviewed by the coordinator: no review comments existed, no dependency
  change, zero `unsafe` in the diff, the two byte-slice sites in
  `matroska_chapters.rs` are `find('&')`/`char_indices()`-derived (char-boundary safe),
  and the assertions are unchanged. Merged with a merge commit to match the
  repository's history style (`gh pr merge 12 --merge --delete-branch`).

## 4. PR #14 — "docs: defect register rows for loopback pinning, count drift and panic payloads" (OPEN)

Docs-only: the diff touches `AUDIT/DEFECT_REGISTER.md`. CI run `49634096449` is green
(12/12 jobs). The rows record:

- **D-081** (High, OPEN): the transport never pins a resolved loopback host, so
  `verified_loopback_host` is permanently `None` and a local model configured by DNS
  name is refused. Fails closed — usability, not a leak.
- **D-082** (Medium, OPEN): four documents carry four different format-parity and test
  counts, none matching the code. Measured at `907326e`: `subtitle-edit-cli formats`
  prints **70 registered formats (66 text, 4 binary)** and the workspace suite
  reports **1040 passed, 0 failed, 0 ignored**.
- **D-083** (Low, OPEN): five `spawn_blocking(...).await.unwrap_or_else(...)` sites in
  `apps/desktop/src/app.rs` flatten a panic payload to `JoinError`'s display text.

**Recommendation: merge after coordinator review.** The rows are evidence-backed with
line numbers, the counts are machine-measured, and the file set is disjoint from
PR #12's. The count drift they describe must be re-measured after `384a54c` merges
(the fix adds test-support tests and no formats), which is a Wave-1 follow-up, not a
reason to hold the rows.

### Resolution when PR #12 landed first (ID collision found and fixed)

`main` moved to `85330d6` while PR #14 was open, and `main` already carried
**D-081–D-085** — the sync-algorithm review rows from the wave-7 docs work — for
different defects. Merging PR #14 unchanged would have duplicated the ids with two
meanings each. The coordinator resolved this by merging `main` into the PR branch and
**renumbering the PR's three rows to D-086 (loopback pinning), D-087 (count drift) and
D-088 (panic payload)**, each row carrying a note of the renumbering. No other
reference in the branch used the old ids. Verification: run `49685241512` on the
resolution commit `bd83b98` is **12/12 green**; merged as `00ce28f`.

## 5. Conflicts and preserved work

- **No overlapping modifications** between PR #12 and PR #14: code versus one audit
  document.
- **No useful work discarded**: `wave7/p0-formats` is already on `main` as PR #13;
  the two deleted branches (`feat/cli-media-tracks`, `fix/tool-cancellation`) were
  merged as PRs #11 and #10 before deletion — verified by the merge commits in
  `main`'s history (`9219296`, `2a63959`).
- **Stale-but-harmless**: the `pr12` local branch at `90edeba` is one commit behind
  the PR's live head; it is a review copy, not divergent work.