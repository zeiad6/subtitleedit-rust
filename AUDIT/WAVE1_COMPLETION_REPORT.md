# Wave 1 completion report — critical defects, CI stabilization, branch reconciliation

Mission §12 record. Every claim references the commit, test or workflow run that
proves it; a run is cited only for its own head.

## Completed tasks

| # | Task | Evidence |
|---|---|---|
| 1 | PR #12 repaired: the ETXBUSY fake-tool-script flake (rename-publish + classified retry) and merged | commit `384a54c`; CI `49682222719` 12/12 on `384a54c`; merged `85330d6`; main CI `49683863538` success |
| 2 | PR #14 integrated after resolving the D-081–D-085 id collision (rows renumbered D-086–D-088) | commit `bd83b98`; CI `49685241512` 12/12; merged `00ce28f`; main CI `49685715535` success |
| 3 | Fuzz run on the merged head (the new MatroskaChaptersXml loader) | run `49685638906` success on `85330d6` |
| 4 | Agent 08 security documents delivered and merged | commits in `c8ec90d`; CI `49689691527` success; merged `b03ad66` |
| 5 | D-086 fixed and merged (W1-A) | commits `708e7c8`/`fffad23` via `c95d744`; CI `49691988950` 12/12; merged `b351eca` |
| 6 | D-088 fixed and merged (W1-B) | commits `5a00955`–`8b14e72` via `ee9ce3a`; CI `49696479358` 12/12; merged `69d4fd8` |
| 7 | D-089 (the four remaining flattening sites) fixed and merged (coordinator) | commit `1549955`; CI 12/12 on `1549955`; merged `5bc1361` |

## Changed files (merged, net versus `4233a40`)

- `crates/video-engine/src/lib.rs`, `crates/video-engine/src/tracks.rs`,
  `crates/audio-engine/src/lib.rs`, `crates/test-support/src/external_tools.rs` (+lib.rs):
  the flake repair and the retry helper (384a54c).
- `crates/ai-orchestrator/src/privacy.rs`: the D-086 message + regression test.
- `apps/desktop/src/app.rs`: the `blocking_task_error` helper, nine converted sites,
  three tests.
- `AUDIT/`: PR #14's rows, PR #18's three documents, wave-0 records, this report.
- `crates/subtitle-formats/`, `crates/audio-engine/src/sync.rs`,
  `crates/media-pipeline/src/lib.rs`, `apps/desktop/...`: the merged PR #12 content.

## NVIDIA models used (all hosted by NVIDIA; no prohibited family invoked)

| Role | Model | Work |
|---|---|---|
| Coordinator | `nvidia/stepfun-ai/step-5-preview` | Wave-0 records, PR #12 repair, PR #14/#18 integration, D-089 fix, all reviews of record |
| W1-A implementer | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | D-086 (PR #16) |
| W1-B implementer | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | D-088 (PR #17) |
| Agent 08 auditor | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | PR #18 documents |
| PR #16 reviewer | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | verdict: approve |
| PR #17 reviewer | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | verdict: approve |

The prior registry's prohibited assignments (Kimi/GLM/MiniMax) were revoked by PR #14.

## Test results

Every merged head ran the full hosted gate (fmt, clippy, check, test on
ubuntu/windows/macos, desktop, media-ocr) green on its own commit — cited per task
above. The only failing runs in this wave were the pre-repair PR #12 heads
(`49628175451`, `49631406412`) and W1-B's two in-progress heads, each fixed on its
own successor and never merged.

## Security findings (from PR #18, cross-checked by the coordinator)

- Release-blocking: **none**. Verified clean: zero `unsafe`, path-traversal guards,
  kill-and-reap on every child, credential isolation, bounded I/O, digest-verified
  installs.
- Open, non-blocking: SA-001 (closed as D-086 in this wave), SA-002 (no disk-space
  preflight for lengthless downloads — recorded, scheduled), SA-003 (archive
  extraction not applicable: models are placed directly), SA-004 (closed as D-088).

## Remaining defects and blocked tasks

- Open: D-025 (ASR quality, blocked — hardware), D-026/D-087 (parity machine-
  readability — Wave 2, agent relaunched after an output-limit crash), D-030, D-033
  (release publication, not implemented), D-046–D-048, D-051, D-052, D-060–D-062,
  D-055 (blocked upstream), plus SA-002 as a candidate row.
- Blocked: none of this wave's tasks remain blocked.
- Unresolved cause (recorded, not hidden): the macOS cancellation in run
  `49625540717` (L-103) — cause NOT VERIFIED, no workflow edit made.

## Estimates for the next waves

- Wave 2 (parity + core audits): the parity agent is running; the 429-identifier
  reconciliation is the long pole and stays scoped to `subtitle-formats` with
  generated evidence per format.
- Waves 3–6 re-planned after Wave 2's results; no schedule claims are made here.