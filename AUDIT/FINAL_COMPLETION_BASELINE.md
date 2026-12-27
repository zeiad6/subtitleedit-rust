# Final Completion Baseline — 2026-12-27

This is the starting point for the "Final Product Completion & Upstream
Competitive Parity" mission. It records what was actually verified before any
closure work began, what gaps were open, and how the work was executed. Every
number comes from a command run on this host unless marked otherwise.

## 1. Repository identity at baseline

| Item | Value |
|---|---|
| Repository | <https://github.com/zeiad6/subtitleedit-rust> |
| Branch | `main` |
| Baseline commit | `f3a336e1649f8703af32f15205c230b547bf7ff7` |
| Remote state | `main` == `origin/main`; 0 open pull requests; 0 tags; 0 releases |
| Library crates | 27 (`crates/`), plus `apps/cli` and `apps/desktop` (workspace members `crates/*`, `apps/*`) |
| CLI | 10 subcommands and 20 long flags (measured from `git show f3a336e:apps/cli/src/main.rs`) |
| Format registry | 418 of 429 C# identifiers: 394 text, 24 binary, 371 writable, 47 read-only (`AUDIT/FORMAT_CAPABILITY_MATRIX.json`) |
| Upstream reference | read-only C# tree at `/root/Downloads/Subtitle/src` (never modified) |

Untracked items present in the working tree (`git status --short`) and
deliberately preserved: `.opencode/state/`, `@agent-templates`, `SubtitleEdit`.

## 2. Baseline hosted CI (all green on `f3a336e`)

| Workflow | Run ID | Trigger | Conclusion |
|---|---:|---|---|
| CI | 52136327393 | push | success |
| Arabic ASR benchmark | 52136327420 | push | success |
| Security | 52136371187 | workflow_dispatch | success |
| Fuzz | 52136378195 | workflow_dispatch | success |
| Release (tagless dry run) | 52136385095 | workflow_dispatch | success |

Confirmed with `gh run list --commit f3a336e1649f8703af32f15205c230b547bf7ff7
--json databaseId,workflowName,conclusion,status,event`.

## 3. Baseline local evidence

| Gate | Result | Source |
|---|---|---|
| Workspace tests | 2895 passed, 0 failed, 0 ignored (68 result lines) on the Wave 24 closeout tree | `AUDIT/AGENT_TASK_REGISTRY.md` W24-06; final tree measured 2948 (+53 new tests, 70 result lines) |
| Format capability matrix | 418 total / 394 text / 24 binary / 371 writable / 47 read-only | `AUDIT/FORMAT_CAPABILITY_MATRIX.json` |
| Format anti-drift test | `cargo test -p subtitle-formats --test capability_matrix` 2 passed | closure re-run |
| Arabic ASR benchmark | 30 FLEURS `ar_eg` clips, normalized WER 0.4433, tiny/base whisper models | prior Wave 22–24 hosted runs; model/runtime not bundled |
| Rust history secrets scan | 542 commits, ~21.83 MB, no leaks (pre-closure gitleaks history scan) | local gitleaks 8.30.1 run |
| Advisory state | `cargo audit` 5 allowed warnings (ttf-parser 0.25.1 unmaintained; zbus_names, zvariant, zvariant_derive unmaintained; lru 0.16.4 unsound); `cargo deny check` ok with duplicate-version warnings | local gate; closure re-run recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` |

## 4. Gaps identified for closure at baseline

1. **Spell-check engine absent.** The C# tree implements spell-checking in
   `src/libuilogic/SpellCheck/` (`SpellChecker`, `SpellCheckWordLists`,
   `ISpellChecker`, `IWordSpellChecker`, `SpellCheckConfig`, `SpellCheckWord`,
   `VoikkoSpellChecker`, `UseAlwaysListFile`) and `src/libse/Dictionaries/`
   (`NameList`, `AbbreviationList`, `NoBreakAfterListFile`,
   `UserDictionaryXml`, `StringWithoutSpaceSplitToWords`); the Rust workspace
   had no corresponding crate or module.
2. **`seconv lint` absent.** C# `src/seconv/Core/SubtitleLinter.cs`,
   `Helpers/InfoLintReporter.cs` and `Program.cs` `RunLintCommand` /
   `ExpandPatterns` implement a lint verb with fixed `GeneralSettings`
   defaults (43 chars / 2 lines / 1000–8000 ms / 24 ms gap), exact messages,
   JSON shape, glob expansion and exit codes. The Rust CLI had no `lint`
   command.
3. **Local spell-check CLI absent.** C# `seconv` has no spell-check verb; a
   local-only, dictionary-backed CLI spell-check command would close the
   missing CLI surface for the ported engine without weakening the
   offline/privacy invariants.
4. **Desktop spell-check UI absent.** `src/ui/Features/SpellCheck/` has the
   full window/manager/undo/use-always flow; the iced desktop has no
   spell-check module.
5. **CLI breadth.** C# `seconv` exposes 10 subcommands and 121
   options/flags (`src/seconv/Helpers/HelpDisplay.cs` measured 131
   `ShowParameter` entries). Rust had 10 subcommands and 20 long flags.
6. **Format registry.** 11 of 429 C# identifiers remain unregistered: 8 are
   base/helper identifiers (`AribB24Decoder`, `AribB24Tables`,
   `DCinemaEditRate`, `FormatLanguage`, `SubtitleFormat`,
   `SubtitleFormatLimits`, `TtmlHeadIndex`, `WebVttAutoCaptionsCleaner`) and
   3 are formats C# itself comments out of its active registry
   (`FinalDraftTemplate2`, `Idx`, `Smil30`).
7. **Carried blockers** (verified unchanged by this mission):
   - D-033 tag/release publication and D-019 signing/notarization:
     `BLOCKED_EXTERNAL_AUTHORIZATION` (owner-held credentials/authorization).
   - D-015 upstream C# credential rotation, D-018 audible audio,
     D-030 `ttf-parser 0.25.1`, D-055 `lru 0.16.4`:
     `BLOCKED_EXTERNAL_RESOURCE`.
   - D-023 scroll latency/Slint, D-024 paid-provider/GPU inference, D-105
     macOS Finder open, APP-05/W23-L1/W23-L2 screen-reader live
     regions/motion: `BLOCKED_TECHNICAL` or PARTIAL as recorded in
     `AUDIT/DEFECT_REGISTER.md`.
   - D-022 Windows/macOS interactive GUI unverified (Linux Xvfb only);
     D-032 SonarCloud non-required job.

## 5. Host environment and model orchestration

### Host

- Linux aarch64, no display server attached by default; Rust 1.100.0,
  edition 2024, `unsafe_code = "forbid"`.
- Installed tools measured: `tesseract` 5.5.0, `ffmpeg` 8.0.1, `ffprobe`,
  `espeak-ng` 1.52.0, `llama-completion`, `enchant-2` 2.8.2, `aspell`
  0.60.8.2, `cargo-audit` 0.23.0, `cargo-deny` 0.22.3, `gitleaks` 8.30.1.
- Not installed: `whisper-cli`, `piper`, an audio output device, a GPU, a
  whisper/translation model.
- C# dictionaries present for reference testing in
  `/root/Downloads/Subtitle/Dictionaries/` (`en_US.aff`, `en_US.dic`,
  `en_US_se.xml`, `en_GB_se.xml`, `en_names.xml`, `en_abbreviations.xml`,
  `en_NoBreakAfterList.xml`); the Rust workspace bundles none of them.

### Model orchestration

- Primary agent: the default coordinator (model
  `opencode/deepseek-v4.1-flash-free`, provider `opencode`). All analysis,
  implementation, test runs and documentation in this mission were executed
  and independently verified by this primary agent.
- Delegation attempts were made and failed at the provider layer:
  - `subagent` calls using `haiku`/`sonnet` model overrides returned
    provider errors.
  - One `explore` subagent call completed, then a follow-up failed with
    "Free usage limit reached".
  - No second-model independent review was obtained. This is recorded as a
    limitation, not as a passed review; every claim in the `FINAL_*` reports
    is backed by a local command or a hosted GitHub Actions run.
- Because delegation was unavailable, the coordinator executed the work
  directly and verified it with the local gate set and hosted CI.

## 6. Invariants kept during closure

- `GeneralSettings`-style offline behavior preserved: the new spell-check
  code never opens a network connection; it only spawns a locally installed
  dictionary process with bounded output and timeout, and a missing backend,
  dictionary or word list is a typed error, never a silent pass.
- No bare `HttpClient`/reqwest client was added; no new HTTP dependency.
- No secrets, credentials or tokens were added to the tree; the C# tree was
  never modified.
- No git history rewrite, force-push, reset, tag or release was performed.
- Historical `AUDIT/` snapshots and untracked `.opencode/state/`,
  `@agent-templates`, `SubtitleEdit` were left untouched.
- No paid service, cloud provider or model download was called by this
  mission.

## 7. Closure changes

- New crate `crates/spellcheck` (package `spellcheck`, `publish = false`):
  `lib.rs`, `xml.rs`, `dictionary.rs`, `checker.rs`, `backend.rs`, `double.rs`;
  dependencies `subtitle-formats`, `unicode-normalization 0.1.26`,
  `thiserror`, `regex`; dev-dependencies `tempfile`, `test-support`;
  28 unit tests (27 in `cd7443f`, plus the XML nesting-bound test in
  `a01e3ea`).
- `crates/subtitle-formats/src/text.rs`: public wrapper
  `remove_html_tags(input, also_ssa_tags)` over `scc_html::remove_html_tags`
  so the linter counts visible text with the shared helper.
- `apps/cli`: new `lint.rs` (13 tests) and `spell_check.rs` (2 tests),
  `main.rs` wiring for `lint` and `spellcheck`, `lib.rs` exports and error
  variant, `Cargo.toml` dependency; 5 + 5 new integration tests in
  `apps/cli/tests/cli.rs` (30 total).
- Three closure code commits on `main`:
  - `cd7443f033c4a785c548c5a78d9047eb8f438f69` — spell-check crate, CLI
    `lint` and `spellcheck`;
  - `8f50469` — drop a `needless_return` in the `#[cfg(windows)]` wildcard
    branch of `apps/cli/src/lint.rs` (found by hosted CI `52178100488`);
  - `a01e3eaf72397d26d7af1b217f7bbf38c2cdfc0c` — bound XML list nesting at
    `MAX_DEPTH = 64` with a boundary test (self-review, SR-01).
- One test-only change: `apps/desktop/src/media.rs` helper `wait_for` waits
  up to 20 s instead of 5 s for the ffmpeg child output (D-109); the first
  full-suite local rerun hit that 5 s timeout under load, the fix brought the
  desktop suite to 328 passed.
- Final tree result on `a01e3ea` (+ this mission's docs and the `wait_for`
  change): workspace 2948 passed / 0 failed / 0 ignored across 70 result
  lines (+53 tests over the 2895 baseline), fmt and `git diff --check`
  clean, clippy `-D warnings` clean, rustdoc `-D warnings` clean,
  `cargo audit` rc 0 with 5 allowed warnings, `cargo deny check` rc 0.
  Exact commands and outputs are in `AUDIT/FINAL_TEST_EVIDENCE.md`.
