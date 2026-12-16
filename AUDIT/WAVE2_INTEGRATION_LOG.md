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