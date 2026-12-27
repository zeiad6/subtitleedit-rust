# Design & UX Skills Inventory

Scope: project-scoped agent skills installed under `.agents/skills/` and pinned
by [`skills-lock.json`](../../skills-lock.json). Reviewed and installed on
2026-12-27 for the desktop visual design, UX, and README work on ZeidexSoft
Subtitle Edit. Installed files are Markdown instructions and reference notes
only; no scripts, hooks, or executable code were added by these skills.

## Installed project skills

Installed with the project-scoped OpenCode target:
`npx --yes skills add <source> -s <skill> ... -p -a opencode -y --no-telemetry --no-gitignore`
(`-s` must be repeated once per skill; a comma-separated list failed with
`[SKILLS_NO_MATCHING_SKILLS]`).

| Skill | Source | Pinned commit | Lockfile computedHash | Files | License |
|---|---|---|---|---|---|
| `ui-visual-composition` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `27259da5eaebd2782e07d25c187cebd7d5dd9ef07232727e27a3b59a489e6f49` | `SKILL.md` (25,792 B) + 4 reference notes | MIT |
| `ux-usability-foundations` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `909629b75e9f3e95c4c99c8bf7c4783be797cae64afbd4db1d095c05e67bd8b8` | `SKILL.md` (16,609 B) + 4 reference notes | MIT |
| `ux-writing-content-design` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `bbd3e3f5497559be89749da50f130be350900d5346d8c4ead2acf7c5166797c8` | `SKILL.md` (26,137 B) + 4 reference notes | MIT |
| `accessibility-inclusive-design` | `hueyexe/frontend-agent-skills` | `2841c079dd8a9c634882227194dc42e25227710d` | `83b4897fc99ce6cfa95831f4f44c810afa631beeffdbdd1877b9b7b565e1eb38` | `SKILL.md` (23,464 B) + 4 reference notes | MIT |
| `emil-design-eng` | `emilkowalski/skills` | `3ee2f065beba5b627beba0217d79d17b9c2a8423` | `cfc88d582afa9fc5bce16699a4f7c1cee1728e278cd433e6852f8164650e57ba` | `SKILL.md` (14,242 B), `RECIPES.md` (9,904 B), `TECHNIQUES.md` (6,029 B) | MIT |

Security review:
- `hueyexe/frontend-agent-skills`: `skills` CLI assessment Gen Safe, Socket 0
  alerts, Snyk Low; upstream API reports `LICENSE` SPDX `MIT`.
- `emilkowalski/skills` (`emil-design-eng`): `skills` CLI assessment Gen Safe,
  Socket 0 alerts, Snyk Medium; manually reviewed as Markdown motion guidance
  with small illustrative JS/CSS snippets only, no install or network hooks.
  Upstream API reports `LICENSE` SPDX `MIT`.
- No skill contains shell execution, credential access, or network instructions.

Verification:
```bash
npx --yes skills list -a opencode
```
lists all five under `Project Skills ~/Downloads/subtitleedit-rust/.agents/skills`
with their sources. `skills-lock.json` version 2 records every skill's source,
commit, path, and computed hash for reproducible reinstallation.

## Discovered but intentionally not installed

| Candidate | Why skipped |
|---|---|
| `anthropics/skills/frontend-design` (Apache-2.0) | The upstream `SKILL.md` (9,390 B, sha256 `d9197063…`) is byte-identical to the already available global skill at `/root/.agents/skills/frontend-design/SKILL.md`. Installing a project copy would duplicate an existing skill, so the global copy is used and no duplicate was added. |
| `github/awesome-copilot/create-readme` (MIT) | Byte-identical (sha256 `a93f9161…`, 1,331 B) to the already available global `/root/.agents/skills/create-readme/SKILL.md`; skipped to avoid a duplicate. |
| `github/awesome-copilot/readme-blueprint-generator` (MIT) | Requires a `.github/copilot/` documentation tree and `copilot-instructions.md`, which this repository does not use; its Copilot-specific workflow does not apply. |

No third-party skill is vendored outside `.agents/skills/`, and no global
skills were modified by this project.
