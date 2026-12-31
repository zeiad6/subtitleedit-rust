# Installed Skills — documentation & licence inspection (2026-12-29)

Scope: the five skills pinned by [`skills-lock.json`](../../skills-lock.json)
(version 2), plus one global skill that must not be confused with them.

**Method and limits:** this is a *documentation and licence inspection only*.
Files were read, hashed with `sha256sum`, and checked for licence statements.
**No skill was executed, invoked, or evaluated for output quality** — no usage
records exist or are implied here. Hash comparison against the lockfile is exact
byte comparison only (see §3); no canonicalisation scheme was reverse-engineered.

## 1. Primary table — the 5 pinned project skills

All five are installed **project-locally** under `.agents/skills/`, are
git-tracked, and entered the repository in commit `7ebca61`
(`feat(desktop): redesign shell with documented design system`).

| Skill | Source repo (lock) | Pinned commit (lock) | Installed path |
|---|---|---|---|
| `accessibility-inclusive-design` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `.agents/skills/accessibility-inclusive-design/` (SKILL.md + `references/` ×4) |
| `ui-visual-composition` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `.agents/skills/ui-visual-composition/` (SKILL.md + `references/` ×4) |
| `ux-usability-foundations` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `.agents/skills/ux-usability-foundations/` (SKILL.md + `references/` ×4) |
| `ux-writing-content-design` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `.agents/skills/ux-writing-content-design/` (SKILL.md + `references/` ×4) |
| `emil-design-eng` | `emilkowalski/skills` | `3ee2f065beba5b627beba0217d79d17b9c2a8423` | `.agents/skills/emil-design-eng/` (SKILL.md, `RECIPES.md`, `TECHNIQUES.md`) |

## 2. Lock hashes vs measured hashes

`computedHash` from the lock, and the actual `sha256sum` of the installed
`SKILL.md` measured on 2026-12-29:

| Skill | Lock `computedHash` | Measured sha256 of installed `SKILL.md` | Exact match? |
|---|---|---|---|
| `accessibility-inclusive-design` | `83b4897fc99ce6cfa95831f4f44c810afa631beeffdbdd1877b9b7b565e1eb38` | `45ecf11651d10a2e7dca0974f9232759e416f675564b133205f08a174af76632` | **No** |
| `ui-visual-composition` | `27259da5eaebd2782e07d25c187cebd7d5dd9ef07232727e27a3b59a489e6f49` | `4e1e517ce92309cb1395279e0c15734790d09dce0750bddbcca686371234730e` | **No** |
| `ux-usability-foundations` | `909629b75e9f3e95c4c99c8bf7c4783be797cae64afbd4db1d095c05e67bd8b8` | `74bca0fdefa7ea8ce503ccb52ff64a7c85bda278d5e7828c8423f9f4db6cfcd7` | **No** |
| `ux-writing-content-design` | `bbd3e3f5497559be89749da50f130be350900d5346d8c4ead2acf7c5166797c8` | `0b20705a66c7b5533157c81305f362c60face03a52ab095ec03811611eec64b7` | **No** |
| `emil-design-eng` | `cfc88d582afa9fc5bce16699a4f7c1cee1728e278cd433e6852f8164650e57ba` | `b610a2eb62875aecd5197d32b4922c80117b8ea9d4dc0a0291314a67d9ce8ebb` | **No** |

Interpretation, stated conservatively: the lock's `computedHash` is **not** the
raw sha256 of the installed `SKILL.md` for any of the five — it presumably uses
a different canonicalisation (or covers a file set), which was **not**
reproduced here. Byte-level integrity of the installed copies against the pinned
commits is therefore **not confirmed by this inspection**. Additionally, the
pinned commits are objects of the *upstream* repositories and are **not present
in this repository** (`git cat-file -t <commit>` → `could not get object info`),
and no upstream clone was found on disk (searched `.agents`, `~/.agents`,
`~/.claude`, `.claude`, `.opencode/skills` for project copies; no
`frontend-agent-skills*` / `emilkowalski*` directories under `/root` or
`/tmp`; no `upstream*` directory in the repo). Offline commit verification was
therefore impossible.

## 3. Licence evidence per skill

| Skill | Licence statement found | Where |
|---|---|---|
| `accessibility-inclusive-design` | `license: MIT`, `metadata.author: hueyexe` | SKILL.md frontmatter (installed copy) |
| `ui-visual-composition` | `license: MIT`, `metadata.author: hueyexe` | SKILL.md frontmatter (installed copy) |
| `ux-usability-foundations` | `license: MIT`, `metadata.author: hueyexe` | SKILL.md frontmatter (installed copy) |
| `ux-writing-content-design` | `license: MIT`, `metadata.author: hueyexe` | SKILL.md frontmatter (installed copy) |
| `emil-design-eng` | **none in the installed copy** — no `license:` frontmatter field, and no `LICENSE`/`NOTICE`/`COPYING` file anywhere under `.agents/skills/` (checked with `find`) | — |

For `emil-design-eng`, `docs/design/SKILLS_INVENTORY.md` (2026-12-27) records
that the upstream API reported SPDX `MIT` for `emilkowalski/skills` and that a
manual review found Markdown-only guidance with illustrative snippets. That is
a **prior documented claim, not re-verified in this inspection** (no network
fetch of the upstream repository was performed).

## 4. Why these five are installed, and how agents discover them

- **Reason (documented):** `docs/design/SKILLS_INVENTORY.md` states they were
  installed on 2026-12-27 "for the desktop visual design, UX, and README work"
  on this project, with the project-scoped command
  `npx --yes skills add <source> -s <skill> ... -p -a opencode -y --no-telemetry --no-gitignore`.
  Per-skill trigger (from each SKILL.md `description`): accessibility/inclusion
  review; UI motion & polish (`emil-design-eng`); visual composition/critique;
  usability foundations; UX copy & microcopy.
- **Discoverability:** each installed copy carries SKILL.md YAML frontmatter
  with `name` and a `description`, which is what skill catalogues index; all
  five descriptions are present in the agent session's available-skills
  catalogue for this project. The inventory additionally records
  `npx --yes skills list -a opencode` listing all five under
  `Project Skills ~/Downloads/subtitleedit-rust/.agents/skills` (documented
  2026-12-27; **not re-run in this inspection**).
- Installed files are Markdown instructions and reference notes only — no
  scripts, hooks, or executables (observed in the directory listing; matches
  the inventory's security note).

## 5. Global skill: `frontend-design` (NOT project-pinned)

| Field | Value |
|---|---|
| Path | `/root/.agents/skills/frontend-design/` — **global**, outside the repository, **not** in `skills-lock.json`, not in `.agents/skills/` |
| Files | `SKILL.md`, `LICENSE.txt` |
| Frontmatter | `name: frontend-design`; `description: Guidance for distinctive, intentional visual design…`; `license: Complete terms in LICENSE.txt` |
| Licence file | `LICENSE.txt` begins "Apache License Version 2.0, January 2004" (Apache-2.0), sha256 `0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594` |
| Measured sha256 of `SKILL.md` | `d91970639e9f5c37682ac7ab60094d35f1c7c1f38d731bd56396563aee10c1d3` |
| Source/version | `docs/design/SKILLS_INVENTORY.md` records this as byte-identical to `anthropics/skills/frontend-design` (`sha256 d9197063…`) and deliberately **not** installed as a project copy to avoid duplication. No commit/version marker exists inside the files themselves; the mtime on disk is 2026-10-23 |
| Licence | Apache-2.0 per `LICENSE.txt` (read directly); frontmatter defers to that file |

## 6. Other project-local skills

None. The only project skill directory is `.agents/skills/` containing exactly
the five pinned skills. There is no `.opencode/skills/`, no `.claude/skills/`,
and no root-level `skills/` directory; `~/.claude/skills/` exists but contains
none of the five names. The workspace also has no `@agent-templates` skill
tree under any skills path (checked, absent from all skills directories).

## 7. Status

`DOCUMENTATION_INSPECTION_ONLY` — licence statements, paths, hashes and
frontmatter were read as text; nothing was executed; no upstream repository was
fetched; lock-hash canonicalisation and pinned-commit byte-identity remain
**unverified**. Related record: `docs/design/SKILLS_INVENTORY.md` (install-time
review, 2026-12-27).

## 8. Status update — 2026-12-30

No change: this inspection was not repeated and the five installed skills
were not modified by the 2026-12-30 mission. The lock-hash comparison stays
`exact match: No` for all five and upstream commit byte-identity remains
**unverified** exactly as recorded in §2 and §7; this document makes no new
integrity claim.
