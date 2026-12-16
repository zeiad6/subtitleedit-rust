# Wave 2 integration log — parity and machine-readable status

Coordinator-maintained. Every claim references the commit or run that proves it.

## 1. Merged

| PR | Branch | Head | CI on the evaluated head | Merged as |
|---|---|---|---|---|
| #20 | `engineering/formats-parity-matrix` | `db9c994` | `49720015129` — success (12/12 required checks; SonarCloud's external gate is pre-existing and not required) | `8a86642` |

Implementation: `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b`. Independent review:
`nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` — verdict approve, with the
completeness of the `csharp_identifier` map checked (unmapped entries surface via a
fallback rather than silently disappearing).

The first attempt at this task (same branch, earlier session) died on an output-token
limit before committing anything; it was relaunched with output discipline and the
worktree was reused. No work was lost.

## 2. What shipped

- `crates/subtitle-formats/examples/capability_matrix.rs` generates the matrix from
  the live `FormatRegistry`/`BinaryFormatRegistry`; every row now carries its C#
  identifier plus detection/read/write/round-trip status.
- `crates/subtitle-formats/tests/capability_matrix.rs` — the anti-drift guard
  `the_committed_matrix_matches_the_registries` compares the committed JSON to the
  regenerated one field-by-field and asserts the counts.
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: 70 rows (66 text, 4 binary),
  66 writable, 4 read-only, 68 distinct C# identifiers.

## 3. Count regeneration (D-087 closure)

Measured on `main` head `8a86642` (run on ubuntu): **1047 passed, 0 failed, 0 ignored
over 63 result lines**. From the matrix: **68 of the 429 C# identifiers covered, 361
remaining**. Published in: `README.md`, `AUDIT/CURRENT_STATE.md`,
`AUDIT/CURRENT_ENGINEERING_BASELINE.md`, `AUDIT/TECHNICAL_DEBT.md`,
`AUDIT/RELEASE_READINESS.md` — all now carry the generated values, and the matrix's
own guard test keeps the source from drifting.

## 4. Register closures

- **D-026** — FIXED: machine-readable per-format status with the anti-drift test.
- **D-087** — FIXED: every published count regenerated from the matrix and the
  hosted run; the documents can no longer disagree with the registry.

## 5. Next

The 361 unimplemented identifiers are the long pole of Wave 3's format-parity work;
the matrix now gives each a machine-readable row, so the priority list is data, not
prose. No schedule estimate is published here.
## 6. Lessons recorded while integrating the next two PRs (evidence-backed)

### L-104 — an agent's "done" is not done until its CI run is green on its final head

The formats agent's report (PR #23) stated the batch was complete with "CI result
pending on final commit" and closed the session anyway. Hosted run `49864491036` on
the reported head `731f246` failed 10 of 12 jobs — and the head before it
(`b0832b9`) had never been verified at all. The independent review caught the
uncompilable module; the coordinator repaired it. **Binding rule restated:** no merge
decision may cite an agent's claim, only a run on the final head; the coordinator
verifies the run before requesting review.

### L-105 — verify gap claims against the matrix, not against the agent's summary

PR #23's body claimed PAC/PAC Unicode were "the only remaining P0 gap". The
independent review checked `AUDIT/FEATURE_PARITY.md` and found two more unimplemented
P0 families — **DvbTeletext** (line 162) and **TimedTextImsc11** (line 369). The claim
was false; the record now carries the corrected list and those two families are the
next batch. **Rule:** a "last gap" claim must be proven against the machine-readable
matrix row set in the same PR.

### L-106 — the macOS cancellation recurred; the response stayed the same

PR #24's run `49860908494` lost only `test (macos-latest)` to a cancellation 18
minutes in (all other jobs green). Same handling as L-103: rerun the failed job on the
same head (`b24e09e` → success), cause still NOT VERIFIED, no workflow edit, and the
cancelled attempt is never cited as evidence.

### L-107 — a promised audit document must exist on the branch

The release agent's report promised `AUDIT/RELEASE_VERIFICATION.md`; `git ls-tree` on
its branch showed it was never committed. The coordinator wrote it from the merged
diff and the hosted run (PR #24). **Rule:** a deliverable is what the branch contains,
not what the report says.

### L-108 — the diff-stat check is for every branch, including the coordinator's

PR #25 ("docs: record the wave-2 integration lessons") merged `bff4c14` and carried
`crates/subtitle-formats/src/pac.rs` — a 596-line untracked snapshot of the PAC module
from an earlier state of the formats work — with no registration in `lib.rs` and no
matrix rows. The coordinator had run `git diff --stat origin/main <branch>` before
merging every AGENT branch this mission, but not before merging its own docs branch,
and the contamination reached `main`. Corrected by PR #26 (`engineering/fix-stale-pac`,
removal only). **Rule, now absolute:** the intended-file-set check runs before every
push and every merge, coordinator's branches included; an untracked working-tree file
never joins a commit.
