> **Historical wave record.** The counts and states here describe an earlier
> point in the migration (for example, 173 tests when three formats existed).
> They are retained for provenance, not as current status. The current Rust
> state is `CURRENT_STATE.md` and `IMPLEMENTATION_STATUS.md`.

Main-side supersessions, uncommitted registry, component-ownership addendum

Task Registry — Subtitle Edit Rust Reengineering

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED.

| # | Task | Owner (Agent) | State | Notes |
|---|---|---|---|---|
| 0.1 | Environment & model verification | MAIN | COMPLETED | git 2.53, cargo 1.100.0, gh 2.105.0; 11/11 models verified active |
| 0.2 | Clone zeiad6/subtitleedit + AUDIT extraction | MAIN | COMPLETED | shallow main; AUDIT/ + eng branches fetched |
| 1.1 | Repository audit | Agent 01 | COMPLETED | VERIFIED: counts exact vs source tree |
| 1.2 | Feature parity matrix | Agent 01 | COMPLETED | VERIFIED: 429 formats enumerated, 27/34/33 engines confirmed |
| 1.3 | Rust architecture | Agent 01 | COMPLETED | VERIFIED: 28-crate contract; reconcile with Agent 02 skeleton |
| 1.4 | Migration plan | Agent 01 | COMPLETED | VERIFIED: 4 phases + risk register |
| 2.1 | Rust workspace skeleton | Agent 02 → 02B | COMPLETED | VERIFIED: check+tests green (121 passed), 26 crates, CLI runs, toolchain pinned; `core`-shadowing workaround documented, risk accepted |
| 2.2 | SRT/VTT/ASS format engine | Agent 03 → MAIN | COMPLETED | SRT+VTT+ASS all landed; VTT writer blank-line defect repaired; ASS/SSA complete; 173 tests green, CI green on GitHub |
| 2.3 | CI wiring | Agent 11 → MAIN | COMPLETED | action SHAs API-verified; first GitHub CI run green |
| 2.4 | Testdata corpus + testing helpers | Agent 10 | NOT_STARTED | restarts killed the agent; picked up as wave 3 |
| 5.2 | Provider contracts in ai-orchestrator | Agent 05 (cont.) | COMPLETED | 8 traits + contract tests committed by agent, verified in CI |
| 3.1 | Subtitle format engine (all families) | Agent 03 | NOT_STARTED | after wave 2: TTML/EBU/binary formats per FEATURE_PARITY priorities |
| 4.1 | ASR engine evaluation | Agent 04 | COMPLETED | VERIFIED vs benchmark JSON + model cards; CC-BY-NC Canary claim confirmed |
| 5.1 | AI provider abstraction | Agent 05 → MAIN | IN_PROGRESS | Agent 05 stream dead (no crate writes after 18:03); MAIN implemented the privacy gate and modes (`ee6d7e3`), the eight provider contracts (`9951ea6`), the gated invoker (`a9baa14`), the router with the §10.2 failure classes (`4e9e7df`), the first real adapter (`2edb043`), the 32-entry translation mapping (`42e0503`, criterion 7) and the 35-identifier STT mapping (`bd3a349`, criterion 8). Next: a local runtime adapter |
| 6.1 | UI framework evaluation | Agent 06 → MAIN | IN_PROGRESS | The three prototypes existed only as dependency builds (no binary, no report, no selection). egui now measured: 8m17s build, 20.1 MiB binary, 851 ms first frame, 136.8 MiB RSS (`185bfe5`). iced measured: 10.7 MiB, 99 ms first view, 20.1 MiB RSS, after fixing four API breaks in the prototype. Slint NOT RUN (no C++ toolchain confirmed, 2.9 GB disk). Selection stays OPEN: frame-under-scroll and custom-drawn surfaces cannot be measured headless |
| 7.1 | Media pipeline design | Agent 07 | COMPLETED | VERIFIED: spawn-ffmpeg strategy, OCR plan, UNVERIFIED lists honest |
| 8.1 | Translation/TTS design | Agent 08 | COMPLETED | VERIFIED: engine counts + cited bytes/lines exact |
| 9.1 | Security baseline | Agent 09 | COMPLETED | VERIFIED: TOMLs parse, seeds exist; lints snippet to apply at skeleton integration |
| 9.2 | Model store: digest verification, atomic install, storage | MAIN | COMPLETED (core) | `2da7fff` (store), `bcf9583` (download path), `3a6fb81` (HTTP Range source, resumed against a loopback server over a real socket). 27 tests. The whole §09 lifecycle except the catalog UI surface and signed manifests. `cargo audit` clean on the dependency tree |
| 10.1 | Test harness | Agent 10 | NOT_STARTED | after 2.1 |
| 10.2 | FAST/BALANCED/MAXIMUM ACCURACY profiles | MAIN | COMPLETED | `41616a5`: the profiles as code, carrying the measured Arabic evidence and the evaluation host's RAM constraint; `strongest_for` returns None when even FAST does not fit; a cross-crate test proves the profile and the store agree, which exposed the `can_install` digest gap (`5b068a0`) |
| 11.1 | CI/CD pipeline | Agent 11 | IN_PROGRESS | four workflows on disk (ci/fuzz/security/release) from earlier MAIN takeover; none executed locally and no git remote is configured |

## Coordination notes (MAIN, 2026-12-11)

1. **A second live session is working in this repository.** It committed
   `6314b9f` and `1e5e172` in `crates/subtitle-formats/` while this session was
   open, and was mid-edit on `vtt.rs` at 18:53–18:54. MAIN integration authority
   is not delegated to it; treat its uncommitted work as Agent 03's stream.
2. **Commit `1e5e172` records two changes under one message.** Its subject names
   only WebVTT, but it also contains MAIN's SRT `LooksLikeTimeCode` parity fix,
   which was staged when that session committed. The code is correct and tested;
   the message under-reports it. Revisit with `git notes` or a follow-up commit
   if the record matters for the audit trail.
3. **Commit `b7939cc` claimed "compiles, 4 tests green" while the tree did not
   compile.** The same repairs are recorded in `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`
   with the measured truth; keep that table as the pattern for agent claims.
4. **Remote layout (verified).** `origin` is `zeiad6/subtitleedit-rust` and local
   `main` tracks it; `upstream` is `zeiad6/subtitleedit` (the original C# tree,
   whose history shares no ancestor with ours, so a push to its `main` would be
   non-fast-forward and was not attempted). Remote CI (`CI` workflow) passed on
   `main` at `1db7c07` in 1m13s (run 48904947149).
5. **Open:** the two dependabot PRs on `origin` (rust-cache, codeql-action
   bumps) fail CI; they are not merged and do not block `main`, but their
   failure must be resolved or closed before the release gate.
6. **RESOLVED — GitHub Actions billing.** Runs `48906749942`/`48907301516`
   failed all ten jobs at start-up with a check-run annotation about failed
   payments or a spending limit; a rerun failed the same way. The block
   cleared on its own after the owner's account action, and run
   `48909374119` on `4e9e7df` then passed **all ten jobs** (fmt, check,
   clippy, test on ubuntu/windows/macos). Local and remote now agree: 191
   tests green.

## Component ownership (file-level, to prevent collisions)

| Path | Owner |
|---|---|
| `crates/subtitle-formats/**` | Agent 03 stream (live) — MAIN does not edit while it is active |
| `crates/ai-orchestrator/**`, `crates/settings/**` | MAIN (privacy/mode workstream) |
| `crates/core/**` | MAIN with Agent 02B history — coordinate before edits |
| `.github/workflows/**`, `AUDIT/TASK_REGISTRY.md` | MAIN |