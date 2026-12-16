# Wave 1 — integration log

Coordinator-maintained evidence record for every merge, branch reconciliation and
lesson in Wave 1. Each entry names the commit or run that proves it. Nothing here is
a claim without evidence.

## 1. Merges performed

| PR | Branch | Head | CI on the evaluated head | Merged as | Post-merge `main` CI |
|---|---|---|---|---|---|
| #12 | `engineering/wave5-ocr-timeline` | `384a54c` | `49682222719` — 12/12 success | `85330d6` (merge commit) | `49683863538` — success |
| #14 | `docs/wave7-defect-register-v2` | `bd83b98` | `49685241512` — 12/12 success | `00ce28f` (merge commit) | `49685715535` on `00ce28f` — success |
| #16 | `engineering/ai-loopback-pin` | `c95d744` | `49691988950` — 12/12 success (an earlier run `49690125503` on `5e10951` was also 12/12; the branch was re-based onto `main` twice as L-101 requires) | `b351eca` (merge commit) | — |
| #18 | `engineering/security-audit` | `c8ec90d` | `49689691527` — success | `b03ad66` (merge commit) | — |

Fuzz dispatched on the merged head: `49685638906` on `85330d6` — success (covers the
new `MatroskaChaptersXml` loader through the existing `subtitle_parse` target).

Register updates made by this log: **D-086 is FIXED** — commits `708e7c8`/`fffad23`
merged as `b351eca` through PR #16; CI `49691988950` (12/12 on `c95d744`); independent
review approved by `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` (a different model
from the implementer's `nemotron-3.5-super-vl-120b-a12b`). The security assessment's
SA-001 was the same finding and now closes with it.

## 2. Agent declarations for Wave 1

| Agent | Task | NVIDIA model (pinned) | Branch | Reviewer |
|---|---|---|---|---|
| W1-A | D-086 privacy loopback pinning | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | `engineering/ai-loopback-pin` (PR #16) | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` |
| W1-B | D-088 blocking-task panic payload | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | `engineering/desktop-panic-payload` | to be assigned before merge |
| 08 | SECURITY_ASSESSMENT / DEPENDENCY_REVIEW / THREAT_MODEL | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | `engineering/security-audit` | coordinator review of the documents |

Prohibited families (Kimi, GLM, MiniMax) and non-NVIDIA providers are not used.
The prior registry's prohibited assignments were revoked by PR #14's rewrite.

## 3. Integration lessons (evidence-backed)

### L-101 — a stale base silently reverts another agent's work

**What happened.** W1-A branched from `origin/main` at `85330d6` (correct at launch).
While it worked, PR #14 merged `main` to `00ce28f`, rewriting `AUDIT/AGENT_REGISTRY.md`
(revoking the prohibited models) and adding rows D-086–D-088. `git diff main
engineering/ai-loopback-pin` then showed the branch **reverting the registry to the
2026-12-11 text — restoring the prohibited Kimi/GLM/MiniMax assignments — and deleting
the three defect rows**. Merging as-is would have undone PR #14 with a green privacy
fix on top.

**Correction.** The coordinator merged `origin/main` into the agent's branch (merge
commit `5e10951`, no force push); `git diff origin/main` now shows only
`crates/ai-orchestrator/src/privacy.rs` (+43/−1). CI re-ran on the new head.

**Prevention rule (binding for the rest of the mission):** before merging any agent
branch, `git fetch origin && git diff --stat origin/main <branch>` must show exactly
the intended file set; if `main` moved, merge `main` into the branch first and re-run
CI on the result. This is the same defect class as register row D-064 (an integration
acting on a mid-flight state).

### L-102 — defect ids must be allocated by one owner

**What happened.** PR #14 and the wave-7 docs work already on `main` both allocated
ids D-081–D-085 for different defects. The collision surfaced as a merge conflict in
`AUDIT/DEFECT_REGISTER.md`.

**Correction.** Renumbered the later rows to D-086–D-088 with a note per row, merged
`00ce28f`.

**Prevention rule:** only the coordinator allocates new register ids; agents report
findings and receive ids in their task assignment.

### L-103 — a cancelled required check is not a green `main`

**What happened.** Run `49625540717` on `main` concluded `failure` while every executed
job succeeded, because `check (macos-latest)` and `test (macos-latest)` were cancelled
15 minutes in. The workflow's concurrency group is per-ref and the runs that started
around that minute carry different refs, so the cancellation cause is **NOT VERIFIED**.

**Correction.** No workflow edit was made to force it green; the next real push to
`main` re-ran the full gate, and `49683863538`/`49685715535` are green on their own
heads.

**Prevention rule:** a cancelled check is recorded as cancelled, never as passed; the
only accepted evidence is a run on the evaluated head.

## 4. Status

- Wave 0: complete (PR #15).
- Wave 1: PRs #12/#14 merged and verified; PR #16 (D-086) awaiting CI on `5e10951` and
  the independent review verdict; W1-B (D-088) and Agent 08 in flight.