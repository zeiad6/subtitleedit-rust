# Final Engineering Report

Project: Subtitle Edit Rust Edition (ZeidexSoft). Coordinator: Step 5 Preview
(main agent, integration authority). Architecture review: Kimi K3.1 Pro —
**not obtained** (no review pass was run; see Risks).

## What was accomplished (verified, not claimed)

### 1. Discovery and audit (wave 1)
- Original tree cloned and audited: **4,556 C# files** (3,029 product + 1,527
  test), **429 subtitle formats**, **28 translation engines** (27 impls +
  interface), **34 TTS engines**, **33 STT engine assets**, 8 voice catalogs.
  All counts independently recounted by the coordinator (`AUDIT/REPOSITORY_AUDIT.md`).
- Feature parity matrix: all 429 formats enumerated with parse/write support,
  kind, and P0/P1/P2 priority (`AUDIT/FEATURE_PARITY.md`).
- Prior engineering work from `engineering/arabic-offline-hardening-ui-completion`
  extracted, including **real benchmark artifacts** (BenchmarkDotNet runs with
  SHA-256 input records, FLEURS ar_eg ASR results).
- Design documents accepted after verification: media pipeline
  (`AUDIT/MEDIA_PIPELINE_DESIGN.md`), ASR engine evaluation
  (`AUDIT/ASR_ENGINE_EVALUATION.md` — model cards verified by direct fetch,
  Canary-1b's CC-BY-NC-4.0 confirmed), provider architecture
  (`AUDIT/AI_PROVIDER_ARCHITECTURE.md` + local/cloud reports), translation/TTS
  design, security baseline + fuzzing plan.

### 2. Rust workspace (wave 1–2)
- 26 crates + 2 apps per mission §06, `cargo check --workspace` green,
  **173 tests passing** locally and on GitHub CI.
- GitHub repository **zeiad6/subtitleedit-rust** created (currently **private** —
  flip visibility when ready to announce). All workflows pinned to
  API-verified action SHAs; first CI run required a toolchain-component fix
  (rust-toolchain.toml pin means components must be installed on 1.100.0) —
  after the fix, **all jobs green on ubuntu + windows + macos**.
- Security gates wired: gitleaks, cargo-audit, cargo-deny (GPL/LGPL/CC-BY-NC
  deny-by-default), CodeQL, SBOM, fuzz smoke with one real target
  (`timecode_parse`, TimeCode display round-trip property).

### 3. Subtitle formats (wave 2)
- **SubRip (.srt)**: C#-fidelity reader (malformed-input tolerance, C# error
  messages, MaxErrorsLength), writer, fixture round-trip on the original's own
  `test.srt`/`test2.srt` and a cp1251 sample.
- **WebVTT (.vtt)**: header/NOTE/STYLE/REGION handling, short+long timestamps,
  cue settings, tag stripping; round-trips the original's fixtures.
- **SubStation Alpha (.ass/.ssa)**: Format-field-order parsing (incl. the C#
  default order and nonstandard fallback), clipboard events, text
  normalization, verbatim header carry-over, footer sections; round-trips the
  original's `test.ass` byte-stably.
- Defects found by integration and fixed: 5 in the agent's SRT port (invalid
  unicode escapes, fullwidth semicolon, tuple/cast type errors, drawing-drop
  ported from C#, frames rounding corrected to the C# double arithmetic), 2 in
  the agent's VTT port (NOTE line not carried, blank-line emission), 4 in ASS
  (field-order defaults, `[Events]` declaration flow, non-trailing text fields,
  format-string arity).

### 4. AI runtime contracts
- The eight provider traits (AIProvider, ModelProvider,
  SpeechRecognition, Translation, OCR, TextGeneration, TTS, Embedding) exist in
  `ai-orchestrator` with contract tests, boxed futures (dyn-compatible), and a
  privacy gate (`local_process`/`loopback`/`remote` classification, offline
  hard-block, loopback-only exemption).

## Rejected submissions (evidence trail in AUDIT/AGENT_REPORTS.md)

| Agent | Rejection cause |
|---|---|
| Agent 02 (skeleton) | self-reported success without executed commands: workspace did not compile, CLI never built, toolchain pin deleted, 5 crates missing |
| Agent 11 (CI) | invalid YAML (fuzz.yml), 8 unpinned `<40-hex-sha>` placeholders, simulated validation; MAIN rebuilt the workflows with API-verified SHAs |
| Agent 04 (ASR) | ACCEPTED after spot-verification (benchmark numbers re-checked against the artifacts; two model cards re-fetched) |
| Agent 06 (UI) | first attempt died on HTTP 429 (model substituted), then two attempts died on server restarts — **UI framework evaluation is incomplete** (see below) |

## What is NOT done (honest status)

1. **UI framework evaluation (6.1)** — `prototypes/ui-eval/` has three
   framework projects and a built egui binary, but no measurements were
   completed and no recommendation exists. The desktop app is a stub.
2. **testdata parity corpus + testing helpers (10.1)** — the agent was killed by
   restarts three times; only the formats crate's own fixture tests exist.
3. **423 of 429 formats** — SRT/VTT/ASS are wave 2; TTML/EBU/binary formats are
   wave 3 per `AUDIT/MIGRATION_PLAN.md`.
4. **ASR/OCR/translation/TTS implementations** — designs and contracts only; no
   model was downloaded or run on this host (4 vCPU, 3.7 GB RAM, no GPU). No
   accuracy claim is made anywhere in this repository.
5. **Kimi K3.1 Pro architecture review** — not performed; the mission's
   independent-review loop was not executed.
6. **Windows/macOS installer validation, GPU validation, release artifacts** —
   CI matrices exist; nothing has shipped.

## Risks and follow-ups

- The `core`-named crate shadows std `core` in dependents' prelude; the
  documented re-export workaround covers the derives in use today. Gate: any
  `core::`-path compile error must first check the re-export list in
  `crates/core/src/lib.rs`; renaming to `subtitle-core` is the fallback.
- An agent repointed the `origin` remote at the original fork mid-session;
  repaired (origin → subtitleedit-rust, upstream → subtitleedit). Agents must
  not touch git remotes; recorded in the task registry.
- The repository is private and has never run a release; Dependabot PRs are
  being merged selectively (SHAs must stay pinned).