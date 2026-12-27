# Agent Execution Log — 2026-12-14 (wave 7)

This is the execution record for the wave-7 engineering batch. It names the
model, session, worktree and scope of every agent, and the orchestrator's
verification of each submission. A row is not `DONE` until its commit is
integrated and the named command passes at the integrated head.

## Orchestrator and runtime

- Orchestrator session: the OpenCode session that owns this repository
  checkout. The session model is `opencode/deepseek-v4.1-flash-free`; the
  runtime does not permit an agent to replace its own orchestrator model.
- `nvidia/stepfun-ai/step-5-preview` was used as requested for delegated
  architecture/documentation work (Agent D) and as the architecture reviewer
  where named below.
- The NVIDIA provider is available through OpenCode. All identifiers used here
  were read from `tools.opencode.models` at 2026-12-14 and were `active`; this
  is a provider integration, not a direct `NVIDIA_API_KEY` call, and the
  earlier `AUDIT/MODEL_AVAILABILITY.md` measurement of the public catalogue
  still stands.

## Baseline at batch start

| Measure | Value |
|---|---|
| Branch | `engineering/wave5-ocr-timeline` |
| Head | `90edeba` (pushed; draft PR #12) |
| Base | `main` @ `169f38c`; branch stacks on PR #10 |
| `cargo fmt --all -- --check` | PASS, exit 0 |
| `cargo check --workspace --all-targets --locked` | PASS, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS, exit 0 |
| `cargo test --workspace --locked` | **994 passed, 0 failed, 0 ignored over 62 result lines** |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | PASS, exit 0 |
| `cargo audit --file Cargo.lock` | PASS, exit 0, 2 allowed warnings (D-030, D-055) |
| `cargo deny check` | PASS, `advisories ok, bans ok, licenses ok, sources ok` |
| `gitleaks git --log-opts=HEAD` | PASS, 201 commits / 5.18 MB, no leaks |
| Hosted CI at this head | run `49444685067`: **11/11 required jobs green** on Ubuntu, Windows and macOS (fmt, check, clippy, test, desktop, media-ocr); SonarCloud check cancelled, not a required gate |
| Hosted Security at this head | run `49445073771`: **5/5 green** (gitleaks, CodeQL, audit, deny, SBOM) |
| Hosted Fuzz at this head | run `49445079485`: **`fuzz-smoke` green** (both targets) |
| Hosted Release dry run at this head | run `49445084889`: **four target builds and SBOM green**; `release` skipped because the dispatch is tagless, as designed |

## Agents

| ID | Role | Model | Session | Worktree | Scope | State |
|---|---|---|---|---|---|---|
| A | Security, privacy and credentials reviewer | `nvidia/nvidia/nemotron-3-ultra-550b-a55b#high` | `ses_d88868f23ffeYiPUWni2twbxaB` | read-only, main checkout | verify D-003/D-004/D-065..D-079 in code; hunt regressions in privacy gate, keyring, downloader, cancellation, forced alignment | **DONE — ACCEPTED**, no Critical/High/Medium finding |
| B | QA, CI and test-integrity engineer | `nvidia/z-ai/glm-5.3-flash#thinking` | `ses_d88868f1fffekQE98MV4CXwPAs` | `agent-qa` | make external-tool integration tests fail rather than skip under a strict env flag; audit skipped/ignored tests; wire the flag into the `media-ocr` CI job | **PROVIDER FAILURE, TAKEN OVER BY ORCHESTRATOR**, twice `ECONNRESET` before any file was written |
| C | Subtitle formats engineer | `nvidia/minimaxai/minimax-m3.1-flash#thinking` | `ses_d88868f15ffeT0LLL4SYKdWRW7` | `agent-format` | implement the missing P0 Matroska Chapters XML reader/writer with detection, round-trip, malformed-input tests and documented deviations | **DONE — ACCEPTED**, commit `87720fd`, integrated as `bb28108` |
| D | Documentation and capability-matrix engineer | `nvidia/stepfun-ai/step-5-preview#high` | `ses_d88868f00ffePPfmEgQImYJY10` | `agent-docs` | machine-readable format capability matrix generated from the registry, drift test, stale-stat audit (D-026) | **DONE — ACCEPTED**, commit `e3cdce4`, integrated as `4af3089` |

## Rules given to every agent

- Work only in the assigned worktree; do not touch `main`, do not push, do not
  merge, do not rewrite history.
- No secrets, no new dependencies without justification, no weakened tests,
  no silenced warnings.
- Report exact commands and exit status; a skipped test is not a pass.
- Commit on the worktree branch with a descriptive message.

## Integration policy

The orchestrator reviews each commit, runs the full local gate set on the
integrated tree, and cherry-picks only verified work onto
`engineering/wave5-ocr-timeline`. A submission that fails a gate or changes a
file outside its scope is sent back, not merged. No pull request is merged and
no release is published by this batch.

## Dispositions

### Agent B — QA — PROVIDER FAILURE, COMPLETED BY ORCHESTRATOR

- Both delegated runs ended in a provider `ECONNRESET` before any file was
  written; `git status` in `agent-qa` was clean at `90edeba` after each.
  No work from the failed runs exists to review or integrate.
- The orchestrator completed the bounded task in the main checkout under the
  orchestrator model (`opencode/deepseek-v4.1-flash-free`); it is therefore not
  attributed to GLM-5.3-Flash.
- What was built:
  - `crates/test-support/src/external_tools.rs` adds
    `REQUIRE_EXTERNAL_TOOLS_ENV`, a pure `missing_tool_decision()` and
    `external_tool_unavailable()`, which prints the established
    `skipping the ...` line normally and panics in strict mode. One unit test
    pins that only the exact value `1` opts in.
  - `media-pipeline`, `ocr-engine`, `video-engine` and `audio-engine` take
    `test-support` as a dev-dependency and route every external-tool skip
    through the helper: 5, 4, 16 and 3 sites respectively. The OCR test
    previously printed uppercase `SKIP real Tesseract test`, which the CI log
    guard could not see; it now prints the guarded lowercase phrase when it
    skips.
  - The `media-ocr` job sets `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` and
    keeps the log grep, so the desktop tests that still skip on a missing tool
    are caught by the grep.
- Evidence:
  - `cargo test -p test-support --lib --locked` → 1 passed.
  - Default and strict runs of the four crates with ffmpeg/ffprobe/Tesseract
    installed → 34 + 17 + 21 + 1 + 31 passed, 0 skipped.
  - The decisive behavioral check ran the compiled `audio-engine` test binary
    with `PATH=/nonexistent`: without the flag the test printed
    `skipping the ffmpeg waveform test: ffmpeg is not installed` and exited 0;
    with `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` it panicked with
    `external-tool test cannot run: ...` and exited 101.
  - `#[ignore]` audit: no ignored test exists in the workspace at this head.
- Commit: `bde6f39`, `tests: fail external-tool tests instead of skipping in CI`
  (integrated directly on `engineering/wave5-ocr-timeline`; no push yet).

### Agent A — security review — ACCEPTED

- Report: `/tmp/opencode/agent-a-security-review.md` (working note; not committed).
- Verdict: no Critical, High or Medium finding. `cargo test -p ai-orchestrator -p cloud-providers -p model-manager -p forced-alignment -p core --locked` → **139 passed, 0 failed**.
- Orchestrator spot checks confirmed the highest-blast-radius claims in code:
  `RegistryEntry::new` sets `disclosure_acknowledged: false` and only
  `acknowledged()` flips it (`invoker.rs:152-165`); the loopback pin promotes
  only the request's own host (`privacy.rs:299-307`); the stated-length ceiling
  is refused before transfer and an over-ceiling partial is discarded
  (`download.rs:207-241`); the keyring read uses `block_in_place` only on a
  multi-thread runtime and runs inline on a current-thread runtime by a
  documented choice (`keyring_source.rs:282-301`).
- Residual risks accepted as already-recorded limits: live HTTPS model
  download unexercised (D-028), paid-provider and GPU inference untested
  (D-024), Windows/macOS desktop runtime unmeasured (D-022), no disk-space
  preflight for a lengthless transfer (D-065), tag-gated publication and
  signing unrun (D-033/D-019).
- No repository change; nothing to integrate.

### Agent D — capability matrix — ACCEPTED

- Report: returned in-session; commit `e3cdce4` on
  `docs/format-capability-matrix`, integrated as `4af3089`.
- Delivered `crates/subtitle-formats/examples/capability_matrix.rs`,
  `crates/subtitle-formats/tests/capability_matrix.rs` and the generated
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json`; changed `README.md` and
  `CHANGELOG.md`.
- The drift test parses the committed JSON with a small local parser and
  compares name, extensions, kind, writability, writer identity, row order,
  every count, schema name and schema version against
  `FormatRegistry::all()` and `BinaryFormatRegistry::all()`. It is a real
  exact comparison, not a count-only check; it does not invoke Cargo and
  cannot deadlock on the build lock.
- Measured at its isolated head: **66 registrations, 62 text, 4 binary, 62
  writable, 4 read-only**; `cargo test -p subtitle-formats --locked` →
  398 + 2 + 10 passed. The matrix was re-generated at the integrated head and
  is **byte-identical** to the committed file (`cmp` exit 0).
- The README test count was corrected from 994 to 996 at the isolated head.
  The integration adds the QA test, so the final measured count is reconciled
  in the closing documentation commit; the README figure must not be read as
  a count for the integrated head until then.
- One stray **zero-byte** file, `crates/subtitle-formats/tests/capability_matrix.rs`,
  appeared in the main checkout at 13:07 during the agent's run. It was
  untracked and empty; the real 561-line test is in the agent worktree and in
  `4af3089`. The empty file was removed after `stat` confirmed size 0, because
  it was the only `cargo fmt --check` failure. No tracked file was touched.
- Integration check at `4af3089`: `cargo fmt`, `check`, `clippy -D warnings`
  and rustdoc all exit 0; `cargo test --workspace --locked` →
  **997 passed, 0 failed, 0 ignored over 63 result lines, 0 skips**. The
  extra test over the agent's 996 is the QA helper test from `bde6f39`; the
  README's 996 is therefore one behind at this head and is corrected in the
  closing documentation commit, not left as a claim.

### Agent C — Matroska chapters — ACCEPTED

- Commit `87720fd` on `feat/matroska-chapters-xml`, integrated as `bb28108`.
  Four files: the new `matroska_chapters` module, the registry/export change,
  a fixture and the fixture-parity test.
- C# facts the agent verified against `MatroskaChaptersXml.cs` and
  `ChapterHelper.cs`: format name `Matroska chapters`, `.xml`; the reader
  selects `ChapterAtom` elements, reads a direct `ChapterTimeStart`, and
  ignores end times, UIDs and language metadata; ends are derived (next start,
  last +4 s); the writer emits sequential UIDs, `HH:MM:SS.mmm000000`, escaped
  titles and `und`; `ToText` flattens nested atoms.
- Targeted evidence at the agent commit: `cargo fmt --all` passed and
  `cargo test -p subtitle-formats --locked` → 407 unit + 11 fixture-parity
  tests, 0 failed.
- Integration evidence: the capability-matrix drift test failed immediately
  with the new registration named, which is the guard working; the matrix was
  regenerated in `d19a677` to **67 registrations (63 text, 4 binary)** and
  `cargo test -p subtitle-formats --locked` then passed 420 tests.
- Documented deviations: the parser is a bounded XML subset (16 MiB, depth
  256, 200,000 elements, 100,000 atoms) that refuses DTDs and external
  entities and requires the real `Chapters` root; `ChapterTimeEnd` is ignored;
  display languages, UIDs beyond sequential regeneration and edition metadata
  are not preserved. These are stated in the module docs, not claimed as
  parity.
- Residual risk: the C# `XmlDocument` accepts internal DTD entities and
  chapter atoms under arbitrary roots; this port deliberately does not. A
  hostile document that the C# would expand is refused here.

### Integration after the upstream merges — `b1804f1`

- #10 and #11 were squash-merged into `main` after this branch was cut. PR
  #12 then reported `CONFLICTING`, and GitHub created no `pull_request` CI run
  at `96e8218`.
- The orchestrator merged `origin/main` with a merge commit (`b1804f1`), not a
  rebase or a force-push. Six overlapping code files kept the branch version:
  the #10 squash tree is identical to `3748444`, and the branch carries waves
  5-7 on top. Main's #11 CLI `streams` and `extract` commands arrived
  unchanged.
- Post-merge gates: fmt, check, clippy `-D warnings` and rustdoc `-D warnings`
  pass; `cargo test --workspace --locked` measures **1011 passed, 0 failed, 0
  ignored over 63 result lines** in both plain and
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` modes, with no skip line. The four
  tests over the previous 1007 are the CLI library tests #11 added.
- The Security, Fuzz and Release dispatches at `96e8218` were superseded by
  runs at `b1804f1`; the earlier run IDs remain as history, not as the final
  evidence.

See `AGENT_REPORTS.md` for the historical wave record this file extends.

### Wave 9 — linear drift correction, coordinator-executed, 2026-12-18

- Model: `opencode/deepseek-v4.1-flash-free` (OpenCode Zen free, verified in
  `opencode models`; no subagent or paid model called). Worktree
  `/tmp/opencode/subtitleedit-w9-drift`, branch `engineering/wave9-drift-sync`
  from Wave 8 head `0be178b`.
- Implementation: `audio-engine` two-point linear drift analysis
  (`detect_drift`, `detect_drift_cancellable`, `analyze_drift_waveform`,
  `analyze_drift_waveform_cancellable`, `DriftAnalysis`) reusing the waveform
  validation, speech mask, guard and lift rules; desktop `Document::shift_drift`
  and parallel media-panel drift task state/handlers/UI, mutually exclusive
  with constant-offset sync. Tests: 8 new `sync.rs` drift tests (including a
  real ffmpeg-decoded WAV with early and late bursts), 2 document drift tests
  and 7 desktop wiring tests. All workspace gates and the audit/deny/gitleaks
  results are recorded in `AUDIT/CURRENT_STATE.md` and the final hand-off.
- Hosted follow-up (D-095): CI `50332067280` at `6c796c4` hung in the
  `media-ocr` job (`155262053686`) inside
  `playback::tests::decode_pcm_stream_cancellation_stops_ffmpeg`. The old code
  deadlocked because `PcmQueue::push`/`pop` used bare condvar waits while
  `Cancel` is only an atomic flag; a deterministic full-queue repro failed the
  2 s wake assertion. Fixed in `ae3ee52` with a 20 ms `wait_timeout` loop on
  waits that carry `Cancel`, plus blocked push/pop tests and a pre-filled
  queue in the decoder test. Full gate after the fix: fmt, clippy workspace
  `-D warnings`, rustdoc `-D warnings`, workspace 1334 passed / 0 failed / 0
  ignored over 65 result lines, strict media-ocr-equivalent 1260 passed / 0
  failed / 0 ignored over 61 lines with no skip, audit (2 allowed warnings)
  and deny clean; hosted results are recorded in the final report.
- Hosted follow-up (D-096): CI `50339647173` at `d941c5b` hung in the
  `test (windows-latest)` and `test (macos-latest)` jobs (`155288465714` /
  `155288465845`) inside `playback::tests::fake_frame_decoder_respects_cancel`.
  `FrameQueue::push`/`pop` had the same bare-condvar bug; fixed in `dc4c430`
  with a 20 ms `wait_timeout` loop for waits carrying `Cancel`, blocked
  push/pop cancellation tests, and a pre-filled queue in the decoder test.
  Full gate after the fix: fmt, clippy workspace `-D warnings`, rustdoc
  `-D warnings`, workspace 1336 passed / 0 failed / 0 ignored over 65 result
  lines, strict media-ocr-equivalent 1262 passed / 0 failed / 0 ignored over
  61 lines with no skip; hosted results are recorded in the final report.
- No merge to `main`, no tag, no release publication.

### Wave 10 — DVB Teletext and desktop localization, 2026-12-18

- Prior baseline unchanged: Wave 9 on `engineering/wave9-drift-sync` at
  `06deee8`, draft PR #34 open, not merged.
- W10-01 — DVB Teletext, committed at `891d480` on
  `engineering/wave10-teletext-l10n` (from the Wave 9 head `06deee8`):
  `crates/subtitle-formats/src/dvb_teletext/` (`hamming`, `tables`,
  `tables_data`, `teletext`, `parser`, `writer`, `mod`), three fixtures,
  registered `DvbTeletext` / `DVB Teletext` (`.dvbttx`), read and write.
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json` updated to 76 total registrations
  (69 text, 7 binary), 72 writable, 4 read-only (Adobe Premiere PrProj Xml,
  Final Cut Pro Image, `spt`, `sptx`); 74 of 429 C# identifiers covered, 355
  remain (previously 73 of 429, 356 remaining).
- Verification at `891d480` is crate-scoped and local only: `cargo fmt`
  check OK;
  `cargo clippy -p subtitle-formats --all-targets --locked -- -D warnings`
  OK; `cargo test -p subtitle-formats --locked` passed 549 unit + 28 + 11
  fixture + 2 matrix tests; `cargo test -p testing --locked` passed 5 + 4;
  rustdoc with `-D warnings` clean.
- W10-02 — desktop Arabic/English localization, committed at `7a07ba2` on
  `engineering/wave10-l10n` and merged into `engineering/wave10-teletext-l10n`
  at `0b2ce33`: `crates/ui-components/src/locale.rs` expands from 429 to 478
  message IDs per language (49 new); all desktop panels and the status/error
  boundaries are wired through the localization helpers and the language
  switch persists. Crate-scoped checks pass locally on `7a07ba2` (fmt, 39
  `ui-components` tests, desktop clippy `-D warnings`, 194 desktop tests).
- Integration fix at `221d2f7`: the first workspace test run failed
  `app::tests::the_dialogs_offer_every_extension_the_registry_answers_for`
  because `.dvbttx` was missing from `DIALOG_SUBTITLE_EXTENSIONS` in
  `apps/desktop/src/app.rs`; the filter now offers it and the root cause was
  saved to the error-memory database.
- Full local workspace gate after `221d2f7` (integration branch):
  `cargo fmt --all -- --check` OK; workspace clippy `-D warnings` OK; rustdoc
  `-D warnings` OK; `cargo test --workspace --locked` 1375 passed / 0 failed /
  0 ignored over 65 result lines; strict media-ocr-equivalent run
  (`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, excluding `asr-engine` and
  `tts-engine`) 1301 passed / 0 failed / 0 ignored over 61 lines with no skip;
  `cargo audit --file Cargo.lock` exit 0 with 2 allowed warnings
  (`ttf-parser`, `lru 0.16.4`); `cargo deny check` exit 0; gitleaks 301
  commits / 6.81 MB, no leaks.
- Documentation reconciliation for this wave is on
  `engineering/wave10-docs` (merged into the integration branch before the
  final doc update). The branch is pushed as draft PR #35
  (https://github.com/zeiad6/subtitleedit-rust/pull/35).
- Hosted runs at `0eacbcc`: CI `50382251883` 12/12 green; Security
  `50382444113` 5/5 green; Fuzz `50382457550` green; Release dry run
  `50382473724` four target builds + SBOM + dry-run release green after a
  rerun (first attempt cancelled `aarch64-apple-darwin` before any step while
  no runner was assigned). No tag, release publication or merge to `main`.

### Wave 11 — format integration (CSV/TSV, chapter text formats, Sony DVD Architect), 2026-12-19

- Coordinator model: `opencode/deepseek-v4.1-flash-free`; the three feature
  branches were merged into the local integration branch
  `engineering/wave11-integration` without touching `main`.
- W11-01 — chapter text formats, `crates/subtitle-formats/src/chapter_text_formats.rs`:
  `AudacityLabels` (`.txt`), `FfmpegMetadataChapters` (`.ffmeta`) and
  `OgmChapters` (`.txt`), 25 tests; branch `75371c6`, merged at `9dbcd12`.
- W11-02 — Sony DVD Architect variants in `sony_dvd_architect.rs`:
  `SonyDvdArchitectExplicitDuration`, `SonyDvdArchitectTabs`,
  `SonyDvdArchitectWithLineNumbers`, `SonyDvdArchitectLineAndDuration` and
  `SonyDvdArchitectLineDurationLength` join `SonyDvdArchitect` (29 tests);
  branch `f5b45b0`, merged at `df5e89a`.
- W11-03 — CSV family in `csv_family.rs` (`Csv`, `Csv2`, `Csv3`, `Csv4`,
  `Csv5`, `Csv DaVinci`, `Csv Excel`, `CsvNuendo`, 45 tests) and TSV in
  `tsv.rs` (`Tsv1`, `Tsv2`, 16 tests); branch `76abfc0`, merged at `45dcf76`.
  Module headers document the deliberate differences from the C# readers and
  writers.
- Integration fixes: registered the CSV family and TSV before the chapter text
  formats so `AudacityLabels` does not claim integer tab-separated rows such as
  `Tsv2`'s sample (error-memory row saved); updated
  `the_registry_lists_the_shipped_formats`; added `"tsv"` and `"ffmeta"` to
  `DIALOG_SUBTITLE_EXTENSIONS` in `apps/desktop/src/app.rs` for
  `the_dialogs_offer_every_extension_the_registry_answers_for`; regenerated
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json` at every integration point.
- Matrix at `45dcf76`: 94 registrations (87 text, 7 binary), 90 writable, 4
  read-only, covering 92 distinct C# identifiers of 429 (337 remain; the two
  duplicate identifiers — Netflix Timed Text and Scenarist Closed Captions Drop
  Frame — are pre-existing).
- Verification at `45dcf76` (Linux aarch64, toolchain 1.100.0): fmt,
  workspace clippy `-D warnings` and rustdoc `-D warnings` clean;
  `cargo test -p subtitle-formats --locked` 658 unit + 2 capability-matrix + 11
  fixture-parity + 28 SCC-parity, matrix example byte-identical;
  `cargo test --workspace --locked` 1484 passed / 0 failed / 0 ignored over 65
  result lines; strict media-ocr-equivalent run 1410 passed / 0 failed / 0
  ignored over 61 lines with no skip; `cargo audit --file Cargo.lock` exit 0
  with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 308 commits /
  7.07 MB, no leaks.
- Documentation reconciliation updated existing audit docs only (no new
  auto-generated summary files). The branch is local and not pushed; draft PR
  #42 is the separate playback slice at `62761e4`. No merge to `main`, no tag,
  no release publication.

### Wave 12 — format long tail, batch/settings, RTL, keyframe sweep, benchmarks, user guide (2026-12-19)

- Branch `engineering/wave12-integration` based on Wave 11 at `37675b2`, head
  `e22c2eb`; 24 local branches merged (no push, no merge to `main`, no tag).
  Delegated work used non-DeepSeek free models; the coordinator integrated,
  fixed writer parity and reconciled docs.
- **21 format modules, 56 registrations, 317 module tests**:
  `misc_p2_formats` (AQTitle, BDN Xml, Bilibili json, Caraoke Xml; 13 tests),
  `dvd_subtitle` (DVDSubtitle, DVD Subtitle System, DV Subtitle; 17),
  `dvd_studio_pro` (five variants; 11), `swift_text` (Swift text, line#,
  line# +dur, Swift Interchange File V2; 21), `capmaker_captionate` (CapMaker
  Plus binary, Captionate, Captionate MS; 26), `edius_markers` (six formats;
  19), `cheetah` (Cheetah Caption, Cheetah Caption Old binary, Cheetah Caption
  ASC; 22), `maccaption_nci` (MacCaption 1.0, NCI Caption binary read-only, NCI
  Timed Roll Up Captions; 24), `f4_text` (F4 Text, F4 Rich Text Format, F4 Xml;
  18), `elr_studio` (ELR Studio print, ELR Studio Closed Caption read-only;
  12), `rhozet_harmonic` (Rhozet Harmonic, Rhozet Harmonic Image; 14),
  `eztitles` (EZT XML, EZTitles binary read-only; 21), `dfxp_ismt` (DFXP
  Basic, HBO GO read-only; 12), `dcinema_xml` (D-Cinema interop and SMPTE
  2007/2010/2014; 28), `cavena890` (Cavena 890 binary; 11),
  `itunes_timed_text` (iTunes Timed Text; 7), `lrc_variants` (LRC Lyrics ms,
  LRC Lyrics no end time; 9), `softni` (SoftNi sub, SoftNi colon sub; 8),
  `tmpegenc_xml` (TMPGEnc VME; 8), `smpte_tt2052` (SMPTE-TT 2052; 6),
  `rtf_legacy` (RTF 1, RTF 2; 10). Module headers record the C# reference and
  deliberate differences.
- **Desktop batch converter and settings** (`engineering/wave12-batch-settings`,
  merge `c95e105`): `apps/desktop/src/batch.rs` (16 tests) plans and runs
  batches with atomic writes, collision/missing-input refusals, overwrite
  opt-in and one outcome per file; panel and persisted
  `batch_output_dir`/`batch_target`/`batch_overwrite` preferences.
- **Accessibility, shortcuts and RTL wiring** (`engineering/wave12-a11y`, merge
  `e30b675`): `crates/ui-components/src/rtl.rs` adds `logical_index_at`,
  `aligns_right`, `row_order`, `TextDirection` and `is_dismiss_key`; desktop
  follows the persisted language direction for window/row ordering and control
  alignment; both catalogues carry 537 message IDs; new default shortcuts
  Batch Cmd/Ctrl+B, Preferences Alt+P, Close panel Cmd/Ctrl+W.
- **Bounded keyframe sweep** (`engineering/wave12-keyframes`, merge `4bcedbf`):
  `sweep_keyframe_times` with `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500` in
  `video-engine/src/tracks.rs`; desktop Propose/Accept/Dismiss accepts
  proposals as empty-text cues in one undo step, refuses a stale sweep and
  extracts no frame.
- **CLI benchmarks** (`engineering/wave12-benchmarks`, merge `b6c5d95`):
  `scripts/benchmark_cli.py` and `AUDIT/BENCHMARK_RESULTS.md` record measured
  debug CLI `info`/`convert` runs at 100/1,000/10,000 cues (5 runs each) on
  `37675b2`.
- **User guide** (`engineering/wave12-user-guide`, merge `42ad902`):
  `docs/USER_GUIDE.md` (304 lines) covers desktop workflow, panels,
  preferences, localization/RTL, shortcuts, CLI and formats.
- **Integration fixes**: corrected `crates/subtitle-formats/src/swift_text.rs`
  writer parity (frame-quantized duration helpers, `TotalSeconds` vs 0-59 s
  fields, blank line between cue blocks, `# ALIGN`/`# ROW` line handling);
  documented format-inherent exceptions in
  `crates/testing/tests/registry_round_trip.rs` (`READ_ONLY_TEXT_FORMATS`,
  `READ_ONLY_BINARY_FORMATS`, `LEGACY_TEXT_MAPPING_FORMATS`,
  `END_TIME_ONLY_FORMATS`, `DETECTOR_SIZE_MINIMUM_FORMATS`); registered formats
  at registry tails and relaxed tail-order assertions.
- **Matrix at `e22c2eb`**: 150 registrations (137 text, 13 binary), 142
  writable, 8 read-only, covering 148 distinct C# identifiers of 429 (281
  remain; the two duplicate identifiers are pre-existing).
- **Verification at `e22c2eb`** (Linux aarch64, toolchain 1.100.0): fmt,
  workspace clippy `-D warnings` and rustdoc `-D warnings` clean;
  `cargo test -p subtitle-formats --locked` 1016 tests (975 unit + 28 SCC
  parity + 11 fixture-parity + 2 capability-matrix); `cargo test --workspace
  --locked` 1847 passed / 0 failed / 0 ignored over 65 result lines; strict
  media-ocr-equivalent run 1773 passed / 0 failed / 0 ignored over 61 lines
  with no skip; `cargo audit --file Cargo.lock` exit 0 with 2 allowed
  warnings; `cargo deny check` exit 0; gitleaks 343 commits / 8.23 MB, no
  leaks.
- Documentation reconciliation updated existing audit docs only (no new
  auto-generated summary files). The branch is local and not pushed; no hosted
  run exists for Wave 12. No merge to `main`, no tag, no release publication.

### Wave 13 — playback frames, CLI edit/repair, HTTPS test, broadcast fixes, transcript formats (2026-12-19)

- Branch `engineering/wave12-integration` continues from the Wave 12 code head
  `e22c2eb` through the Wave 12 docs reconcile `8f2b33f`, the HTTPS range
  test `7a8cb5d`, the integration commit `62ea45e`, the allowlist commit
  `f8e6237` and the cross-platform test fix `6db464c` to code head `6db464c`;
  no merge to `main`, no tag, no release publication. The branch is pushed as
  draft PR #43.
- **Playback RGBA frame streaming** (`engineering/wave13-playback` at
  `406eac3`, merged `4e51b02`): `video-engine/src/playback.rs` adds
  `decode_frame_stream` / `decode_frame_stream_with`, decoding media through
  the installed ffmpeg to raw RGBA frames with presentation timestamps from the
  `showinfo` filter into the bounded `FrameQueue` (backpressure; a full queue
  unblocks on cancellation; a changed generation stops the stream). Nine
  playback tests include a real ffmpeg decode with timestamps, a missing-tool
  error, the duration cap/EOS and the source-width cap; `media-pipeline` gains
  the matching sink/stream plumbing.
- **CLI edit/repair and benchmark harness** (`engineering/wave13-benchmarks` at
  `3e3d922`, merged `afb379f`): `edit` (`--casing
  normal|upper|lower|title`, `--shift-ms`, `-o/--output`, `--to`, `--force`) and
  `repair` (`-o/--output`, `--to`, `--force`, `--check`) subcommands with unit
  and integration tests; `scripts/benchmark_cli.py` benchmarks
  info/edit/repair/convert at 100/1,000/10,000 cues with a median threshold;
  thin LTO in the release profile; a `benchmark` CI job.
- **HTTPS range download test** (`7a8cb5d`): an embedded test CA, loopback
  rustls range server and reqwest tests verify ranged bytes and that the
  default client refuses the untrusted certificate; production validation is
  unchanged. `.gitleaks.toml` allowlists the synthetic loopback-only key
  fixture by exact path (`f8e6237`); gitleaks scans 352 commits / 8.44 MB with
  no leaks.
- **Cross-platform test fix** (`6db464c`): the loopback TLS test server now
  calls `set_nonblocking(false)` on each accepted stream before the blocking
  rustls handler reads it. macOS/BSD and Windows inherit the listener's
  non-blocking flag on accepted sockets (Linux does not), so the first pushed
  head `f8e6237` failed only the two HTTPS tests in `model-manager` on the
  macOS and Windows jobs of CI run `50510560832` (11/13 jobs green, Ubuntu
  green); the fixed head `6db464c` is green on all three operating systems.
- **Broadcast quality fixes** (`engineering/wave13-quality-broadcast` at
  `9c90160`, merged `0a738bf`): SCC assembles roll-up captions (`9425`/`9426`/
  `9427` parity form plus carriage return): each return commits the visible
  rolling window (2/3/4 rows) as timed cues, a pragmatic subset rather than a
  full CEA-608 state machine, writer pop-on only; three SCC tests. EBU STL
  detection rejects 1,024-byte header-only files as the C# detector does while
  direct loading still reads them; one test added/replaced. D-046 and D-047
  updated.
- **Transcript formats** (`engineering/wave13-formats-transcript` at `9408a3f`,
  merged `2723808`): `aws_transcribe_json` (`AWS Transcribe`, `.json`,
  dependency-free JSON parser, seven tests) and
  `cc_extractor_timed_transcript` (`CCExtractor Timed Transcript`, `.ttxt`,
  exact CCExtractor cue merging, seven tests), registered at the registry
  tails.
- **Integration** (`62ea45e`, `f8e6237`, `6db464c`): regenerated
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json` (152 registrations: 139 text, 13
  binary, 144 writable, 8 read-only; 150 distinct C# identifiers of 429, 279
  remain; the two duplicate identifiers remain Netflix Timed Text and
  Scenarist Closed Captions Drop Frame), updated the anti-drift asserted counts
  in `crates/subtitle-formats/tests/capability_matrix.rs`, added `ttxt` to
  `DIALOG_SUBTITLE_EXTENSIONS` in `apps/desktop/src/app.rs`, and allowlisted
  the synthetic TLS key fixture in `.gitleaks.toml`.
- **Verification at `6db464c`** (Linux aarch64, toolchain 1.100.0): fmt,
  workspace clippy `-D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` clean; `cargo test --workspace --locked`
  1890 passed / 0 failed / 0 ignored over 65 result lines; strict
  media-ocr-equivalent run (`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1 cargo test
  --workspace --locked --exclude asr-engine --exclude tts-engine --
  --nocapture`) 1816 passed / 0 failed / 0 ignored over 61 lines with no skip;
  `cargo test -p subtitle-formats --locked` 1033 tests; `cargo audit --file
  Cargo.lock` exit 0 with 2 allowed warnings (ttf-parser RUSTSEC-2026-0192,
  lru 0.16.4 RUSTSEC-2026-0253); `cargo deny check` exit 0 (`advisories ok,
  bans ok, licenses ok, sources ok`); gitleaks 352 commits / 8.44 MB, no leaks.
- Documentation reconciliation updated existing audit docs only (no new
  auto-generated summary files). Hosted runs at `6db464c` (draft PR #43):
  CI `50511684488` 13/13 jobs green on Ubuntu, Windows and macOS (check,
  test and clippy per OS, fmt, desktop, media-ocr, benchmark); Security
  `50511692724` 5/5 green (audit, gitleaks, sbom, deny, CodeQL); Fuzz
  `50511699137` green; Release `50511705361` green (four target
  builds, SBOM, dry-run release validation; publish and attestation
  skipped because the dispatch set `dry_run=true`).

### Wave 14/15 — format batches, playback transport, accessibility, sorting, AI workflow, speech panel (2026-12-20)

- Branch `engineering/wave12-integration` continues from the Wave 13 code head
  `6db464c` through 60 commits to code head `afaf8fa`; no merge to `main`, no
  tag, no release publication. Draft PR #43 remote head `c3cc6a6` passes CI
  `50628542062` 13/13; `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green.
- **Wave 13b format batches** (`b6d8d8b`, `09dc75e`, `3fcdd42`, `f99de9b`,
  `f8ebd13`, `06014e3`, `3296341`, `e46b6c3`, `8407724`, merged through
  `afaf8fa`): 167 new registrations in 21 new modules — the JSON family (34
  types with detection, loading and write refusal for load-only variants, 100
  tests), heavy formats A/B/B2 (UTX, VidIcelandic, XMP, PListCaption,
  StructuredTitles, USF, XIF, LambdaCap, Tmpeg, MS Office, PhoenixSubtitle,
  PinnacleImpression, PlayCaptionsFreeEditor, 40 tests), XML metadata and
  image formats (23 + 12 tests), `Unknown 1`–`36` (36 tests), transcript
  formats (17 tests), binary PNS (19 tests), CMAFT/DlDd/DigiBeta (14 tests).
- **Wave 14 line-oriented text formats** (`73942a2`, `eafee1b`, `ea9088c`):
  Midway Inscriber CG-X, Oresme, QuickTime text, SON, Projection Subtitle
  List, Speechmatics, Time Codes Only 2, TitleExchange Pro, FAB Subtitler,
  Translation Memory xml, Transcriber Xml, TurboTitler, TwentyThree
  json/embed, Ulead subtitle format, Unknown 100/102; matrix and dialog
  extensions updated.
- **Playback transport** (`0f515f0`, D-018): `crates/media-pipeline/src/player.rs`
  (9 tests) adds the transport with sink pre-checks and clock re-anchor; the
  desktop still has no play path and no audio output.
- **Accessibility** (`10812e2`, `4ee1fd3`): `apps/desktop/src/a11y.rs` (14
  tests) panel-state and Escape-dismissal helpers; duplicate shortcut bindings
  and language subtag parsing fixed; `AUDIT/ACCESSIBILITY_AUDIT.md` written.
- **Engine sorting** (`81a4f7e`, `a663ad3`): C# `SubtitleSortCriteria` and
  `Document::sort` as one undo step (`crates/subtitle-engine/src/sort.rs`, 15
  tests), localized desktop Sort by start command, `validation_cost` release
  example, spacing-validation sort skip.
- **AI runtime paths** (`fb3e58f`, `50e8c6d`, `b616a86`, `2686bb3`): gated OCR
  and TTS invoker paths and combined workspace pipelines (`workflow.rs`, 11
  tests); an ASR stage and `asr_translation_pipeline` (D-094); desktop speech
  panel `apps/desktop/src/speech.rs` (8 tests) for local
  whisper.cpp/piper/espeak-ng with word alignment, gap-based cue splitting,
  undoable cue insert/replace and panel mutual exclusion; missing-audio refusal
  and Arabic passthrough tests.
- **Format quality fixes** (`9d09c5a`, `5b9602c`, `bff7b3b`, `58e30e7`):
  frame-rate-aware constructors for AdobeEncore/AvidCaption/Spruce/JacoSub
  (D-048/D-051), EBU-TT metadata and Netflix style/text fallbacks
  (D-052/D-060), Wave 14 F2 cue round-trips, dialog extensions for new formats.
- **Wave 15 format packs**: pack A `legacy_xml_json_formats.rs` (35 tests,
  `afaf8fa`): 10 text formats including ESUB-XF, FLVCoreCuePoints,
  NkhCuePoints (documented C# FLV-shape writer quirk), Vocapia Split, Video
  Indexer Transcript, Transcriptive Json (read-only), Wistia json,
  PodcastIndexer, Gremots json, TwentyThree json embed srt, plus binary Ayato
  and CHK (read-only); Whisper Raw writer fixed to `HH:MM:SS,mmm` and reads
  both `.` and `,`. Pack B `transcript_text_formats.rs` (7 tests, `8d8c8d8` /
  `2b5fa68`): YouTube Transcript, YouTube Transcript one line, Whisper Raw,
  Whisper Raw 2. Pack C `timeline_edl_formats.rs` (23 tests, `926013a` /
  `038949c`): Timeline ascii/footage/mvt, DaVinci Resolve Marker EDL, EDL,
  QubeMasterPro Import, MediaTransData, Image Logic Autocaption, Kanopy Html,
  MacSub, Karaoke CDG Creator text, Ultech 1.30 Caption. Pack E2
  `legacy_misc_formats_e2.rs` (20 tests, `3a50ef8` / `c57ade2`):
  FinalDraftTemplate2, VideoCdDat, SamiModern, SamiAvDicPlayer, Idx, Smil30.
- **Pack D rejected** (not merged): 14 formats (AbcIViewer,
  AdobeAfterEffectsFTME, Eeg708, Grid608, GpacTtxt, Dost, Drtic, Fte, Footage,
  PE2, TSB4, Ted20, WinCaps32, ZeroG) rejected for a `#!` doc opener, a TODO
  TSB4 loader returning `LoadFailed`, failed Ted20/WinCaps32 serializers,
  mis-modeled Drtic and no-op tests; worktree `/tmp/opencode/w15-formats-d`
  cleaned at `513f3de`; source quarantined at
  `/tmp/opencode/quarantine/w15-formats-d-legacy_misc_formats.rs`.
- **Integration** (`513f3de`, `c3cc6a6`, `afaf8fa`): matrix regenerated to
  319 registrations (299 text, 20 binary), 282 writable, 37 read-only, 317
  distinct C# identifiers of 429 (112 remain; duplicates Netflix Timed Text
  and Scenarist Closed Captions Drop Frame); anti-drift constants updated;
  round-trip gate read-only list and `NkhCuePoints`→`FLVCoreCuePoints` reader
  fallback documented; dialog extensions add `aya`, `chk`, `gst`.
- **Verification at `afaf8fa`** (Linux aarch64, toolchain 1.100.0): fmt,
  workspace clippy `-D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --offline` clean; `cargo test --workspace --offline`
  2394 passed / 0 failed / 0 ignored over 65 result lines; strict
  media-ocr-equivalent run (`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1 cargo test
  --workspace --offline --exclude asr-engine --exclude tts-engine --
  --nocapture`) 2319 passed / 0 failed / 0 ignored over 61 lines with no skip;
  `subtitle-formats` 1442 tests; desktop 268; CLI 39; `cargo audit --file
  Cargo.lock` exit 0 with 2 allowed warnings (ttf-parser RUSTSEC-2026-0192, lru
  0.16.4 RUSTSEC-2026-0253); `cargo deny check` exit 0 (`advisories ok, bans
  ok, licenses ok, sources ok`); gitleaks 389 commits / 10.33 MB, no leaks.
- Documentation reconciliation updated existing audit docs only (no new
  auto-generated summary files). Model probes re-run and recorded in
  `AUDIT/MODEL_AVAILABILITY.md`; the pack D subagent session failed on a free
  usage limit, so Wave 16 dispatch waits for re-probe.

### Wave 16 — hosted runs at `e804fd0` and format pack E3b (2026-12-20)

- Pushed `e804fd0` fast-forward to `origin/engineering/wave12-integration`
  (draft PR #43; no merge to `main`, no tag, no release). Hosted runs at
  `e804fd0` all green: CI `50671632258` 13/13 jobs (check/test/clippy on
  Ubuntu, Windows and macOS plus fmt, desktop, media-ocr, benchmark), Security
  `50671978368` 5/5 (deny, sbom, audit, gitleaks, codeql), Fuzz `50671984727`
  and Release `50671994762` 6/6 (four target builds, SBOM, dry-run validation;
  publish and attestation skipped by design).
- Model probes 2026-12-20b (`/tmp/opencode/free-probes-2026-12-20b.log`):
  `opencode/muse-ember-1.1-free` and `opencode/subq-savant-1.4-free` answered
  `PONG` (exit 0); `nvidia/stepfun-ai/step-5-preview` and
  `nvidia/nvidia/nemotron-3.5-bolt-e4b` timed out (exit 124, no output). No
  Kimi/Moonshot, GLM/Zhipu or paid provider was used.
- Wave 16 dispatch: E3a (`ses_d6afcf5b0ffeLcO4rroXAXFQvc`) and U1
  (`ses_d6afcf54affeZjRB6yiPa4wru2`) on `opencode/muse-ember-1.1-free` failed
  immediately with "Free usage limit reached"; E3b
  (`ses_d6afcf5abffeukypJc4wbJL45M`) and U2
  (`ses_d6afcf52fffeCnfh7pGCZAHfpU`) ran on `opencode/subq-savant-1.4-free`.
- **E3b merged** (`2db9e12`): `heavy_formats_e3b.rs` (1555 lines, 16 tests)
  ports `IaiSub` (binary, read-only, write refuses like the C#
  `NotImplementedException`), `OpenDvt` and `OresmeDocXDocument` (text XML
  with a dependency-free depth-bounded XML scanner). Registered at the
  registry tails; `lib.rs` expected-ID vectors updated. Coordinator regenerated
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json`: **322 registrations (301 text, 21
  binary), 284 writable, 38 read-only**, 320 distinct of 429 (109 remain);
  updated `capability_matrix.rs` (`READ_ONLY` adds `IAI subtitle`, constants
  322/301/21/284/38) and `registry_round_trip.rs` (`IAI subtitle` in
  `READ_ONLY_BINARY_FORMATS`). Verified: `subtitle-formats` lib 1417 passed,
  capability matrix 2 passed, `registry_round_trip` 4 passed.

- **U2 merged** (`f0f174e` on `w16/formats-u2`, merged `702fb71`):
  `unknown_subtitle_batch_u2.rs` (2962 lines, 33 tests) ports Unknown 48–58
  as 11 writable text formats (`.txt` for 48–54/56/57, `.rtf` for 55/58),
  appended after `TwentyThreeJsonEmbedWebSrt` in C# order; merge conflict in
  `lib.rs` resolved by keeping E3b then U2 appends and both expected-ID
  vectors. Coordinator regenerated `AUDIT/FORMAT_CAPABILITY_MATRIX.json`:
  **333 registrations (312 text, 21 binary), 295 writable, 38 read-only**,
  331 distinct of 429 (98 remain); `capability_matrix.rs` constants updated
  (333/312/21/295/38). Verified: `subtitle-formats` lib 1450 passed,
  capability matrix 2 passed, `registry_round_trip` 4 passed.

- **U6 merged** (`fd9321d` on `w16/formats-u6`, merged `aaca1eb`):
  `unknown_subtitle_batch_u6.rs` (1843 lines, 32 tests) ports Unknown 93–99
  and Unknown 101 (8 writable text formats; `.rtf` for 98/99/101), appended
  after U2. Coordinator regenerated `AUDIT/FORMAT_CAPABILITY_MATRIX.json`:
  **341 registrations (320 text, 21 binary), 303 writable, 38 read-only**,
  339 distinct of 429 (90 remain). `capability_matrix.rs` constants
  341/320/21/303/38. Verified: `subtitle-formats` lib 1482 passed,
  capability matrix 2 passed, `registry_round_trip` 4 passed.

### Wave 16 — U5 merge, hosted red recovery and desktop Save As (2026-12-20/21)

- Hosted run `50677108233` at `45cfb12` was red in `media-ocr`
  (`156374130224`) and the three `test` jobs (`156374130262`,
  `156374130440`, `156374130468`); all other jobs green. The `media-ocr` log
  showed desktop test `document::tests::save_as_reaches_the_new_formats_and_the_dfxp_alias`
  failing because Save As `.sub` resolved to read-only binary `IaiSub`.
- **U5 merged** (`0b2a107` on `w16/formats-u5`, merged into `aaca1eb`):
  `unknown_subtitle_batch_u5.rs` (2798 lines, 24 tests) ports Unknown 81 and
  Unknown 83–92 (11 writable text formats), appended after U6; `lib.rs`
  conflict resolved keeping E3b/U2/U6/U5 appends. Coordinator repairs before
  merge: Unknown 85 trims time fields and zero-pads with `:02`; Unknown 87
  writes `{ms:03}0` and the ` – ` separator; Unknown 89 slices time/actor on
  the matched regex prefix (`scan_89_prefix`); Unknown 92 unwraps CDATA;
  Unknown 83/85/86 test expectations corrected to C# frame/clock values
  (8083/10417 ms, 391000 ms, 470000 ms). Local `unknown_subtitle_batch_u5`
  tests: 24 passed.
- Coordinator fixes: desktop `writer_for_extension` now resolves `.stl`
  binary-first, maps `.ssa`/`.dfxp` aliases, and otherwise asks the text
  registry first with a binary fallback, so `.sub` Save As reaches
  `SubViewer 2.0`; `DIALOG_SUBTITLE_EXTENSIONS` gains `ctm` (Unknown 90).
  Capability matrix regenerated: **352 registrations (331 text, 21 binary),
  314 writable, 38 read-only**, 350 distinct of 429 (79 remain); example and
  test resolvers mirror the desktop rule; constants 352/331/21/314/38.
  Unknown 87 writer's missing space before the en dash was fixed after
  `registry_round_trip::every_text_writer_round_trips_its_own_output` failed
  with cues lost; the test now reloads the written document. Lint gate
  repairs: 20 clippy findings in U5, one in a U6 test, one collapsible-if in
  desktop `writer_for_extension`, and a private intra-doc link to
  `visible_text` in the U5 module docs were fixed.
- Local gate (`/tmp/opencode/w12_local_gate3.log`, Linux aarch64, toolchain
  1.100.0): `cargo fmt --all -- --check` clean; `cargo check --workspace
  --all-targets --locked` exit 0; `cargo clippy --workspace --all-targets
  --locked -- -D warnings` exit 0; `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` exit 0; `cargo test -p subtitle-formats
  -p testing -p subtitle-edit-desktop` exit 0 — desktop 268, subtitle-formats
  lib 1506, capability matrix 2, streaming 11, scc 28, document 5,
  `registry_round_trip` 4, doc-tests 0 (1824 passed, 0 failed).
  `cargo test -p subtitle-formats --lib unknown_subtitle_batch_u5` 24 passed.
- **Hosted gate at `b42b2cd`** (pushed fast-forward to
  `origin/engineering/wave12-integration`, draft PR #43; no merge to `main`,
  no tag, no release): CI run `50705152796` completed `success` with **13/13
  jobs green** — `fmt`, `check`/`clippy`/`test` on Ubuntu, Windows and macOS,
  `desktop`, `media-ocr` and `benchmark` (verified with
  `gh run view 50705152796 --json`). This closes the red jobs of run
  `50677108233` (`media-ocr` and the three `test` jobs). Security/Fuzz/Release
  workflows did not run for this push (they list at `e804fd0`).
  New root causes recorded in `~/.local/share/opencode/errors.db`
  (10 entries: desktop extension precedence, four U5 parity bugs, wrong U5
  test expectations, `ctm` dialog, matrix resolver drift, Unknown 87
  separator, lint/doc gate failures). Global
  `/root/.config/opencode/opencode.jsonc` compaction aligned to
  `keep.tokens: 15000`, `buffer: "15%"` (backup
  `opencode.jsonc.bak.pre-compaction-align-20261221-005205`, JSONC validated,
  `opencode v2.5.1`).

## Wave 16 reconciliation — 2026-12-21 (`2755b17`)

- `SamiYouTube` added in `crates/subtitle-formats/src/sami.rs` (`SAMI YouTube`,
  `.smi`) and registered after `SamiModern`/`SamiAvDicPlayer`. Base `Sami`
  now rejects lines carrying the exact closed marker `</SYNC>`;
  `Sami::detects_any_form` is shared by `SamiModern`, `SamiAvDicPlayer` and
  `SamiYouTube` so all three accept open and closed forms. The base registry
  position still wins for plain `.smi` files.
- `capability_matrix.rs` example and `tests/capability_matrix.rs` resolve
  `SAMI` → `SAMI`, `Netflix IMSC 1.1 Japanese` → itself, and
  `Scenarist Closed Captions` → itself (previously three mismatched
  identifiers produced duplicate matrix rows). `SAMI YouTube` added; the
  example and test mirror the desktop extension rule.
- `AUDIT/FEATURE_PARITY.md`: 35 names reconciled with the C# `Name` /
  `NameOfFormat` values (`FinalCutProXml110`–`114`/`16`–`19` → their real
  `Final Cut Pro Xml 1.x` names, `FinalCutProTestXml` → `Final Cut Pro Test
  Xml`, etc.); the 8 rows still showing `<see Name property>` are helper
  classes only (`AribB24Decoder`, `AribB24Tables`, `DCinemaEditRate`,
  `FormatLanguage`, `SubtitleFormat`, `SubtitleFormatLimits`,
  `TtmlHeadIndex`, `WebVttAutoCaptionsCleaner`), where the class name is
  authoritative.
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: **353 registrations
  (332 text, 21 binary), 315 writable, 38 read-only**, covering **353 distinct
  C# identifiers of 429 (76 remain; 0 duplicate identifiers)**.
  `FormatId` vector in `lib.rs` updated; `registry_round_trip` adds
  `IAI subtitle` to the read-only binary list.
- Present-tense counts updated to 353/332/21/315/38 and 353 distinct / 76
  remain in `README.md`, `CHANGELOG.md`, `docs/USER_GUIDE.md`,
  `AUDIT/FEATURE_PARITY.md`, `AUDIT/CURRENT_STATE.md`,
  `AUDIT/CURRENT_STATE_REPORT.md`, `AUDIT/CURRENT_ENGINEERING_BASELINE.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`; historical wave snapshots that name
  their own head keep their historical counts.
- Local gate on the reconciliation tree (Linux aarch64, toolchain 1.100.0):
  `cargo fmt --all -- --check` clean, `cargo check --workspace --all-targets
  --locked` exit 0, `cargo clippy --workspace --all-targets --locked -- -D
  warnings` exit 0, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked` exit 0, and `cargo test --workspace --locked` **2500
  passed, 0 failed, 0 ignored over 65 result lines** (desktop 268,
  subtitle-formats lib 1507, capability matrix 2, fixtures parity 11, scc
  parity 28, `registry_round_trip` 4; log
  `/tmp/opencode/w12_local_gate4_tests_full.log`). Committed as `2755b17`
  on `engineering/wave12-integration`; no merge to `main`, no tag/release.

## Wave 16 M2 — misc formats batch — 2026-12-21 (`4d6a29a`, merged `93bccab`)

- `crates/subtitle-formats/src/misc_formats_m2.rs` (2870 lines, 22 tests)
  ports 11 C# handlers: text `Grid 608` (`.g608`), `InqScribe 1.1`
  (`.inqscr`), `nVivo transcript` (`.txt`), `Otter AI transcription` (`.txt`),
  `PE2` (`.txt`), `Smart Titler` (`.tek`), `TED Caption 2.0` (`.ted`,
  read-only), `Titra` (`.txt`) and `Zero G` (`.zeg`); binary `TSB4` (`.sub`,
  read-only) and `Wincaps W32` (`.w32`, read-only). The module header records
  the deliberate C# divergences (ASCII-only scanners instead of regex, no
  `AutoBreakLine`/`RemoveUnneededSpaces` reflow, Grid 608 character counting,
  InqScribe per-load frame rate, NVivo hour-width quirk, OtterAi negative-time
  formatting, PE2 trailing cue, SmartTitler font scanner, Ted20 8 KiB chunked
  reader, TSB4 code-page mapping/clamping).
- `lib.rs` registers `Grid 608` before `SubRip`, `PE2` before `TmPlayer`, the
  remaining text formats appended last, and binary `Tsb4`/`WinCaps32` appended
  last; the expected `FormatId` vectors are updated.
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated after merging: **364
  registrations (341 text, 23 binary), 323 writable, 41 read-only**, covering
  **364 distinct C# identifiers of 429 (65 remain; 0 duplicate identifiers)**.
  `capability_matrix.rs` `READ_ONLY` gains `TED Caption 2.0`, `TSB4` and
  `Wincaps W32`; the anti-drift constants become 364/341/23/323/41.
- Present-tense counts updated to 364/341/23/323/41 and 364 distinct / 65
  remain in `README.md`, `CHANGELOG.md`, `docs/USER_GUIDE.md`,
  `AUDIT/FEATURE_PARITY.md`, `AUDIT/CURRENT_STATE.md`,
  `AUDIT/CURRENT_STATE_REPORT.md`, `AUDIT/CURRENT_ENGINEERING_BASELINE.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`, `AUDIT/UPDATED_ROADMAP.md`,
  `AUDIT/AGENT_TASK_REGISTRY.md`, `AUDIT/TECHNICAL_DEBT.md` and
  `AUDIT/DEFECT_REGISTER.md`; historical wave snapshots that name their own
  head keep their historical counts.
- `AUDIT/CURRENT_STATE.md` records hosted CI `50709610755` at `aee9465`
  green 13/13 before the M2 merge.
- Gate fixes after the first local full run (`test=101`, 2 failures in
  `crates/testing/tests/registry_round_trip.rs`): `TSB4` and `Wincaps W32`
  are added to `READ_ONLY_BINARY_FORMATS`, and `Smart Titler` joins
  `LEGACY_TEXT_MAPPING_FORMATS` with the same `DecodeText` mapping check as
  `DV Subtitle`/`Magic Video Titler`; `apps/desktop/src/app.rs`
  `DIALOG_SUBTITLE_EXTENSIONS` gains `g608`, `inqscr`, `ted`, `tek`, `zeg`
  and `w32` for the dialog-extension test; clippy `useless_vec` and the
  rustdoc `crate::binary_formats` link are fixed.
- Second full local gate on the M2 tree (Linux aarch64, toolchain 1.100.0):
  `cargo fmt --all -- --check`, `cargo check --workspace --all-targets
  --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`
  and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`
  exit 0; `cargo test --workspace --locked` **2522 passed, 0 failed, 0
  ignored over 65 result lines** (desktop 268, subtitle-formats lib 1529,
  capability matrix 2, fixtures parity 11, scc parity 28,
  `registry_round_trip` 4; logs `/tmp/opencode/m2_gate2_{fmt,check,clippy,doc,test}.log`).
- Hosted CI `50722051548` at `5a98c00` (M2 + docs reconciliation) is green
  13/13 jobs: fmt, benchmark, desktop, media-ocr, and check/clippy/test on
  Ubuntu, Windows and macOS.

## Wave 16 U3/U4/Belle closeout — 2026-12-21 (`engineering/wave12-integration`)

- Merged `3700ba8` (`bfe83af`), `1f37c73` (`37b38f5`) and `fe2fd3c`
  (`2726d81`): U3 `Unknown 59`–`Unknown 69` (11 writable text formats,
  `unknown_subtitle_batch_u3.rs`, 2446 lines, 35 tests), U4 `Unknown 70`–
  `Unknown 80` (11 writable text formats, `unknown_subtitle_batch_u4.rs`,
  2804 lines, 11 tests) and Belle Nuit Subtitler (`.stp`, writable text,
  `belle_nuit.rs`, 1257 lines, 20 tests). `lib.rs` conflicts were resolved
  keeping U3, U4 then Belle at the registry tail after the M2/earlier entries.
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: **387 registrations (364
  text, 23 binary), 346 writable, 41 read-only**, covering **387 distinct C#
  identifiers of 429 (42 remain; 0 duplicate identifiers)**.
  `capability_matrix.rs` anti-drift constants become 387/364/23/346/41;
  `apps/desktop/src/app.rs` `DIALOG_SUBTITLE_EXTENSIONS` gains `stp`.
- Closeout docs reconciled to 387/364/23/346/41 and 42 remain in `README.md`,
  `CHANGELOG.md`, `docs/USER_GUIDE.md`, `AUDIT/CURRENT_STATE.md`,
  `AUDIT/CURRENT_STATE_REPORT.md`, `AUDIT/CURRENT_ENGINEERING_BASELINE.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`, `AUDIT/UPDATED_ROADMAP.md`,
  `AUDIT/FEATURE_PARITY.md`, `AUDIT/TECHNICAL_DEBT.md`,
  `AUDIT/DEFECT_REGISTER.md` and `AUDIT/AGENT_TASK_REGISTRY.md`; historical
  wave snapshots keep their own counts.
- First closeout local full gate passed **2588 tests** (`0` failed, `0`
  ignored, 65 result lines) but rustdoc exit 101 rejected a public doc link to
  private `fix_invalid_italic_tags` in `belle_nuit.rs`; changed the link to
  plain code (recorded in error memory) and fixed `belle_nuit.rs`. Full rerun
  on the final tree (Linux aarch64, toolchain 1.100.0): `cargo fmt --all --
  --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy
  --workspace --all-targets --locked -- -D warnings` and `RUSTDOCFLAGS="-D
  warnings" cargo doc --workspace --no-deps --locked` exit 0; `cargo test
  --workspace --locked` **2588 passed, 0 failed, 0 ignored over 65 result
  lines** (desktop 268, subtitle-formats lib 1595, capability matrix 2,
  fixtures parity 11, scc parity 28, `registry_round_trip` 4; logs
  `/tmp/opencode/w16_closeout_{fmt,check,clippy,doc,test}.log`).
- Hosted CI `50833445302` at the pre-merge base `0cb1763` is 13/13 green
  after rerunning two macOS runner-acquisition failures; Security
  `50833498488` at `0cb1763` is 5/5 green. Closeout committed on
  `engineering/wave12-integration`; no merge to `main`, no tag.

## Wave 17 batch B — named formats GpacTtxt … Fte — 2026-12-21 (`engineering/wave12-integration`)

- Agent D (`opencode/big-pickle`, session `ses_d666e89a8ffevbIeMDpDmczBTR`, after
  an earlier `opencode/flint-v1.1-free` run exhausted its step budget on
  research) produced `named_formats_w17_b.rs` (1444 lines, 11 tests) and the
  visibility-only `microdvd.rs` helper changes; coordinator fixed the remaining
  clippy lints, formatted, reverted the temporary `lib.rs` wiring, verified
  clean tests/clippy and committed it as `ebf13a3` on `w17/formats-named-b`.
- Coordinator cherry-picked `ebf13a3` onto `engineering/wave12-integration`
  as `342832e` and registered the six formats at the registry tail in C# order:
  `GpacTtxt` (`GPAC TTXT`/`.ttxt`), `Dost` (`DOST`/`.dost`, read-only),
  `Drtic` (`Drtic`/`.dtc`), `Eeg708` (`EEG 708`/`.xml`), `Footage`
  (`Footage`/`.txt`), `Fte` (`FTE`/`.fte`, read-only).
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: **393 registrations (370
  text, 23 binary), 350 writable, 43 read-only**, covering **393 distinct C#
  identifiers of 429 (36 remain; 0 duplicate identifiers)**.
  `capability_matrix.rs` anti-drift constants become 393/370/23/350/43 and
  `READ_ONLY` gains `DOST`, `FTE`; `crates/testing/tests/registry_round_trip.rs`
  `READ_ONLY_TEXT_FORMATS` gains `DOST`, `FTE`; `DIALOG_SUBTITLE_EXTENSIONS`
  gains `dost`, `dtc`, `fte` (`ttxt`, `txt`, `xml` were already present).
- Local checks on the integration tree: `cargo test -p subtitle-formats --lib`
  **1606 passed, 0 failed**; `cargo test -p subtitle-formats --test
  capability_matrix` 2 passed; `cargo test -p testing --test
  registry_round_trip` 4 passed; `cargo test -p subtitle-edit-desktop
  the_dialogs_offer` passed.

## Wave 17 — CANVASs SSTG1 and Jet database reader — 2026-12-21 (`engineering/wave12-integration`)

- Agent E1 (`opencode/muse-ember-1.1-free`, session
  `ses_d665bdb43ffejtStD4fX4fBlBo`) implemented `jet_database.rs` (930 lines,
  7 tests), `canvass_sstg1.rs` (748 lines, 9 tests) and fixture
  `crates/subtitle-formats/tests/fixtures/sample_SSTG1.sdb` (405504 bytes) from
  C# `SubtitleFormats/CanvassSstg1.cs` and its Jet 4 dependency; committed as
  `ac20bfd5ade893c624a28aff8f466e800c5f5bbb` on `w17/formats-canvass` after
  `jet_database` 7 tests and `canvass_sstg1` 9 tests passed and clippy
  `-D warnings` was clean. Documented divergences: C# silent empty becomes
  Rust `LoadFailed` (also empty Track/cues); unknown `Globals.iFrameType`
  fallback 29.97 (C# current setting); `to_bytes` returns `SerializeFailed`;
  char-index token positions vs UTF-16; `\n` joins;
  `frames_to_milliseconds_at` rounds ties away from zero (`AwayFromZero`).
- Coordinator cherry-picked `ac20bfd` onto `engineering/wave12-integration` as
  `0aedd82` and wired `CanvassSstg1` at the tail of
  `BinaryFormatRegistry::all()` with module exports and the binary-ids test row
  (`CANVASs SSTG1`, `sdb`), keeping the existing registry order intact.
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: **394 registrations (370
  text, 24 binary), 350 writable, 44 read-only**, covering **394 distinct C#
  identifiers of 429 (35 remain; 0 duplicate identifiers)**.
  `capability_matrix.rs` anti-drift constants become 394/370/24/350/44 and
  `READ_ONLY` gains `CANVASs SSTG1`; `crates/testing/tests/registry_round_trip.rs`
  `READ_ONLY_BINARY_FORMATS` gains `CANVASs SSTG1`; `DIALOG_SUBTITLE_EXTENSIONS`
  gains `sdb`.
- Local checks on the integration tree: `cargo test -p subtitle-formats --lib
  canvass_sstg1` **9 passed**, `jet_database` **7 passed**; `capability_matrix`
  2 passed; `registry_round_trip` 4 passed; registry format-list tests 2 passed.
- Docs reconciled across `README.md`, `CHANGELOG.md`, `docs/USER_GUIDE.md`,
  `AUDIT/CURRENT_STATE.md`, `AUDIT/CURRENT_STATE_REPORT.md`,
  `AUDIT/CURRENT_ENGINEERING_BASELINE.md`, `AUDIT/FEATURE_PARITY.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`, `AUDIT/TECHNICAL_DEBT.md`,
  `AUDIT/UPDATED_ROADMAP.md`, `AUDIT/DEFECT_REGISTER.md` and
  `AUDIT/AGENT_TASK_REGISTRY.md` for the 394/370/24/350/44 counts and 35
  remaining identifiers; historical wave snapshots keep their own counts.

## Wave 17 — named formats A — 2026-12-21 (`engineering/wave12-integration`)

- A delegated agent (`opencode/muse-ember-1.1-free`) ported C#
  `AbcIViewer`, `AdobeAfterEffectsFTME`, `Cappella`, `CaptionAssistant` and
  `CaptionsInc` into `crates/subtitle-formats/src/named_formats_w17_a.rs`
  (1949 lines, 25 tests) and committed it as
  `134685f7e49ba93d3bb5800f0889473439889d58` on `w17/formats-named-a`; the
  provider later errored on a final tool-choice call, so the coordinator
  verified the file, ran the module tests (25 passed), clippy `-D warnings`
  and rustfmt, and reverted the temporary `lib.rs` edits before the commit.
- Coordinator cherry-picked `134685f` onto `engineering/wave12-integration` as
  `7c07022` and registered the five formats at the registry tail in C# order:
  `AbcIViewer` (`ABC iView`/`.xml`), `AdobeAfterEffectsFtme` (`Adobe After
  Effects ft-MarkerExporter`/`.xml`), `Cappella` (`Cappella`/`.detx`),
  `CaptionAssistant` (`Caption Assistant`/`.cac`) and `CaptionsInc` (`Caption
  Inc`/`.cin`, read-only text trait; `to_text` returns `SerializeFailed` as
  C# `ToText` returns `"Not supported!"`).
- `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated: **399 registrations (375
  text, 24 binary), 354 writable, 45 read-only**, covering **399 distinct C#
  identifiers of 429 (30 remain; 0 duplicate identifiers)**.
  `capability_matrix.rs` anti-drift constants become 399/375/24/354/45 and
  `READ_ONLY` gains `Caption Inc`; `crates/testing/tests/registry_round_trip.rs`
  `READ_ONLY_TEXT_FORMATS` gains `Caption Inc`; `DIALOG_SUBTITLE_EXTENSIONS`
  gains `cac`, `cin` and `detx`.
- Local checks on the integration tree: `capability_matrix` 2 passed;
  `registry_round_trip` 4 passed; workspace gate results recorded in
  `AUDIT/CURRENT_STATE.md`.
- Docs reconciled across `README.md`, `CHANGELOG.md`, `docs/USER_GUIDE.md`,
  `AUDIT/CURRENT_STATE.md`, `AUDIT/CURRENT_STATE_REPORT.md`,
  `AUDIT/CURRENT_ENGINEERING_BASELINE.md`, `AUDIT/FEATURE_PARITY.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`, `AUDIT/TECHNICAL_DEBT.md`,
  `AUDIT/UPDATED_ROADMAP.md`, `AUDIT/DEFECT_REGISTER.md`,
  `AUDIT/MASTER_COMPLETION_PLAN.md` and `AUDIT/AGENT_TASK_REGISTRY.md` for
  the 399/375/24/354/45 counts and 30 remaining identifiers; historical wave
  snapshots keep their own counts.

## Wave 17 — Word document readers — 2026-12-21 (`engineering/wave12-integration`)

- A delegated agent (`opencode/muse-ember-1.1-free`) ported C#
  `WordDocumentReader.cs` (OLE2 compound file, FIB checks, CLX piece table,
  Cp1252/UTF-16 pieces, `ToLines` table flattening) and `WordDocxReader.cs`
  (ZIP central directory, stored/deflate entries, bounds-checked XML
  tokenizer, paragraphs, tables, deletions and fields) into
  `crates/subtitle-formats/src/word_document_reader.rs` (2246 lines, 19
  tests) and committed it as `624b2d5` on `w17/word-reader`; the provider
  later errored on a final tool-choice call, so the coordinator verified the
  file against the C# sources, ran the module tests (19 passed), clippy
  `-D warnings` and rustfmt, and reverted the temporary `lib.rs` edit before
  the commit. The first attempt (a smaller NVIDIA model) had produced a
  rejected stub and was discarded before launch.
- Coordinator cherry-picked `624b2d5` onto `engineering/wave12-integration`
  and declared `pub mod word_document_reader;` in
  `crates/subtitle-formats/src/lib.rs`. The port adds `miniz_oxide 0.9.1`
  (`adler2 2.0.1`) to `crates/subtitle-formats/Cargo.toml` and
  `Cargo.lock` for raw-deflate ZIP entries; no new external dependencies
  beyond that. No format registration or capability-matrix count changes —
  the module is a helper for `UnknownSubtitle108`'s Word branch.
- Local gate on the integration tree: `cargo fmt --all -- --check`,
  `cargo check --workspace --all-targets --locked`, `cargo clippy
  --workspace --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D
  warnings" cargo doc --workspace --no-deps --locked` all exit 0; `cargo
  test --workspace --locked` passes **2659 tests, 0 failed, 0 ignored over
  65 result lines** (2640 from `3aa931f` plus the 19
  `word_document_reader` tests). Docs updated in `AUDIT/CURRENT_STATE.md`,
  this log and `AUDIT/AGENT_TASK_REGISTRY.md` (W17-04).

## Wave 17 — Blu-ray TextST reader — 2026-12-21 (`engineering/wave12-integration`)

- A delegated agent (`opencode/muse-ember-1.1-free`) ported C# `TextST.cs`
  into `crates/subtitle-formats/src/textst.rs` (1574 lines, 27 tests) on
  branch `w17/formats-textst` as `7976d18`: palette and standard styles,
  region and user styles, the `0x81` style segment and `0x82` presentation
  segment (style parser order `id,Y,Cr,Cb,T`), MPEG-2 PES (`00 00 01 BF`)
  and M2TS `.m2ts` loaders, and a 50 MiB capped reader. The writer is
  read-only in Rust (`SerializeFailed`) because the C# `ToText` throws
  `NotImplementedException`. The palette-update offset fix from C# is
  documented in the module header; `is_mine` requires at least one cue.
  Module tests passed (27 passed, 0 failed, 0 ignored, 1647 filtered out),
  clippy `-D warnings` and rustfmt clean.
- Coordinator cherry-picked `7976d18` onto `engineering/wave12-integration`
  and wired the format: `pub mod textst;` in `crates/subtitle-formats/src/lib.rs`,
  `pub use crate::textst::TextSt;` in `formats`, `Box::new(formats::TextSt)`
  appended after `CaptionsInc` in `FormatRegistry::all()`, `"m2ts"` added
  to `DIALOG_SUBTITLE_EXTENSIONS` in `apps/desktop/src/app.rs`, and
  `"Blu-ray TextST"` added to `READ_ONLY_TEXT_FORMATS` in
  `crates/testing/tests/registry_round_trip.rs`.
- Capability matrix regenerated to **400 registrations (376 text, 24 binary),
  354 writable, 46 read-only**, covering **400 distinct C# identifiers of
  429 (29 remain; no duplicate identifiers)**; `capability_matrix.rs`
  constants updated to 400/376/24/354/46 and `READ_ONLY` gains
  `Blu-ray TextST`. Targeted checks: `textst::tests` 27 passed,
  `capability_matrix` 2 passed, desktop dialog-extension test 1 passed,
  `registry_round_trip` 4 passed. Docs updated in `AUDIT/CURRENT_STATE.md`,
  this log, `AUDIT/AGENT_TASK_REGISTRY.md` (W17-05) and the Wave 17 count
  summaries in README/CHANGELOG/USER_GUIDE/AUDIT.

## Wave 17 — Unknown 37–47 (U1) — 2026-12-21 (`engineering/wave12-integration`)

- Coordinator ported C# `UnknownSubtitle37.cs` … `UnknownSubtitle47.cs` into
  `crates/subtitle-formats/src/unknown_subtitle_batch_u1.rs` (2276 lines, 25
  tests) and committed it as `4b2b55c` on `engineering/wave12-integration`:
  RTF-wrapped Unknown 37/39/45, 24 fps footage/rest Unknown 41,
  `SUB[<n> N/I ...]` Unknown 42, XML Unknown 43, suffix-index Unknown 44, PST
  Unknown 46 and tab-separated Unknown 47. All 11 are writable text formats.
  The shared RTF and line-joining helpers in `unknown_subtitles_a.rs` were
  widened to `pub(crate)` in the same commit. Module tests: 25 passed, 0
  failed; clippy `-D warnings` and rustfmt clean.
- Coordinator wired the batch: `pub mod unknown_subtitle_batch_u1;`,
  re-exports and 11 `FormatRegistry::all()` entries appended after `TextSt`
  in C# order, the in-lib registry list extended by the 11 `FormatId`s, and
  `"pst"` added to `DIALOG_SUBTITLE_EXTENSIONS` in `apps/desktop/src/app.rs`.
  `capability_matrix.rs` constants updated to 411/387/24/365/46.
- Capability matrix regenerated to **411 registrations (387 text, 24 binary),
  365 writable, 46 read-only**, covering **411 distinct C# identifiers of
  429 (18 remain; no duplicate identifiers)**. Targeted checks:
  `the_registry_lists_the_shipped_formats` passed (1718 lib tests total),
  `capability_matrix` 2 passed, `registry_round_trip` 4 passed. The delegated
  U7 and ARIB agents produced no implementation; coordinator proceeds on
  those directly after this closeout.


## Wave 17 — ARIB B-36/B24 and Unknown 103–108 closeout — 2026-12-21 (`engineering/wave12-integration`)

- Coordinator added the read-only `ARIB` B-36 reader with its B24 decoder in
  `fe47fee` (`arib_b24.rs`, `arib_b36.rs`) and Unknown 103–108 (U7) in
  `a6b5b7d` (`unknown_subtitle_batch_u7.rs`, 1902 lines, 28 tests), then wired
  both in `b5c573e`: registry entries in C# order, `READ_ONLY` gain of
  `ARIB`, `DIALOG_SUBTITLE_EXTENSIONS` gain of `1HD`, and the capability matrix
  regenerated to **418 registrations (394 text, 24 binary), 371 writable, 47
  read-only**, covering **418 distinct C# identifiers of 429 (11 remain: 8
  C# helper/base identifiers and 3 implemented-but-intentionally-unregistered
  formats; no duplicate identifiers)**. The local gate at `b5c573e` passed
  with **2782 tests**, 0 failed, 0 ignored.

## Wave 18 — audit reconciliation and real TTS verification — 2026-12-21/22 (`engineering/wave12-integration`)

- Coordinator added `crates/tts-engine/tests/synthesizer_integration.rs`: it
  discovers the local synthesizer (`piper` or `espeak-ng`), runs `--version`,
  then synthesizes English and Arabic text and asserts both outputs are
  RIFF/WAVE clips with audio data. It passed locally under
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` against `espeak-ng 1.52.0`.
- `.github/workflows/ci.yml` now installs `espeak-ng` in the `media-ocr` job,
  records its version, requires it on `PATH`, and runs the strict suite with
  only `asr-engine` excluded (`whisper-cli` is not installable on hosted
  images); the next step runs `cargo test -p asr-engine --locked` and
  publishes its skip count.
- Missing-backend tests were made deterministic with private seams:
  `tts_engine::synthesize_with` / `synthesize_subtitle_with`, desktop
  `speech::synthesize_with`, and `asr_engine::transcribe_with`.
- Audit reconciliation: D-016 is FIXED (418 of 429; no registered C# format
  remains), D-053's sort item is closed (desktop Sort by start time via
  `subtitle_engine::sort`, one undo step, no retiming), and D-018 records the
  wired desktop play/pause/stop/seek transport over the `0f515f0` playback
  engine with a discovered `aplay`/`paplay`/`pw-play` sink or `NullAudioSink`
  fallback (audible output on real hardware unverified). `AUDIT/CURRENT_STATE.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/DEFECT_REGISTER.md`,
  `AUDIT/RELEASE_READINESS.md`, `AUDIT/TECHNICAL_DEBT.md`,
  `AUDIT/UPDATED_ROADMAP.md`, `AUDIT/FEATURE_PARITY.md`,
  `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`, `AUDIT/CURRENT_ENGINEERING_BASELINE.md`,
  `AUDIT/CURRENT_STATE_REPORT.md`, `AUDIT/MASTER_COMPLETION_PLAN.md`,
  `docs/USER_GUIDE.md`, `README.md` and `CHANGELOG.md` were reconciled with
  Wave 18 superseding notes.
- Local gate on the Wave 18 tree on top of `b5c573e`: fmt, check, clippy
  `-D warnings` and rustdoc `-D warnings` exit 0; `cargo test --workspace
  --locked` **2783 passed, 0 failed, 0 ignored** over 66 result lines (strict
  media-ocr-equivalent 2728 plus `asr-engine` 55); `cargo audit --file
  Cargo.lock` exit 0 with 2 allowed warnings; `cargo deny check` exit 0;
  `gitleaks git --log-opts=HEAD` no leaks over 424 commits / 12.03 MB;
  `gitleaks dir .` no leaks over 1.01 GB.
- Wave 18 was committed at `7aaaed2` and pushed to
  `origin/engineering/wave12-integration`; hosted CI run `50935339004` at
  `7aaaed2` finished 12/13, with only `test (macos-latest)` failing on
  `app::tests::a_cancelled_blocking_task_keeps_the_generic_message` (`unwrap_err`
  saw `Ok(())` because the empty closure finished before the abort landed).
- `b740641` makes that test deterministic: current-thread runtime with
  `max_blocking_threads(1)`, a channel-gated blocker, abort of the queued
  task, and release of the blocker before awaiting the join handle (awaiting
  while the sole blocking thread is held would deadlock). The error and the
  verification method were recorded in the error-memory database
  (category `tokio-testing`).
- Hosted CI run `50952354809` at `b740641` completed **13/13 success**
  (`fmt`, `check`/`clippy`/`test` on Ubuntu, Windows and macOS, `desktop`,
  `benchmark`, `media-ocr`). The `media-ocr` job installed `espeak-ng`,
  recorded its version and proved it answers, the strict suite reported 2728
  passed, 0 failed, 0 ignored over 64 result lines (including
  `real_synthesizer_writes_english_and_arabic_wav`), and
  `cargo test -p asr-engine --locked` reported 55 passed. Security, Fuzz and
  Release workflows did not run at `b740641`.
- Local re-gate at `b740641`: fmt/check/clippy/rustdoc/test all exit 0;
  `cargo test --workspace --locked` **2783 passed, 0 failed, 0 ignored** over
  66 result lines; both the real TTS integration test and the deterministic
  cancellation test pass. Docs (`AUDIT/CURRENT_STATE.md`,
  `IMPLEMENTATION_STATUS.md`, `RELEASE_READINESS.md`,
  `CURRENT_ENGINEERING_BASELINE.md`, `CURRENT_STATE_REPORT.md`, `README.md`,
  `CHANGELOG.md`, registry and this log) now record the hosted result.

## Wave 18 follow-up — real whisper.cpp ASR contract repair — 2026-12-23 (`engineering/wave12-integration`)

- Built upstream `whisper.cpp` v1.9.6 locally at
  `/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli` with
  `ggml-tiny.bin` and `ggml-base.bin` models and generated
  `crates/asr-engine/tests/fixtures/speech.wav` (125,646 bytes, SHA-256
  `9beb9eff2916458ac8044fc52573902faead27f3e3e8c5a128ef68329f26e897`) with
  espeak-ng.
- The first real run failed: `WhisperCli` opened `speech.json` while real
  `whisper-cli` writes `speech.wav.json`; it also omitted `-sow` (`-ml 1`
  alone yields token segments) and the fake scripts encoded a simplified JSON
  schema. Commit `32b75e7` fixes the sidecar path, adds `-sow`, parses
  `transcription[].{text, offsets:{from,to}}` (f64 ms) with `serde_json`,
  skips blank/offset-less entries, treats malformed JSON as empty, updates the
  fake tests and adds
  `fake_whisper_gets_word_split_flags_and_whisper_sidecar_name` (D-104 FIXED).
- Added `crates/asr-engine/tests/real_whisper_integration.rs` gated on
  discovered `whisper-cli` and `SUBTITLE_RUST_WHISPER_MODEL`; it asserts word
  segments/timings, the words "speech"/"recognition", aligned cues and
  sidecar cleanup. It passes against the built v1.9.6 binary with tiny
  (6.91 s, `/tmp/opencode/w18-asr-green-tiny.log`) and base (3.01 s,
  `/tmp/opencode/w18-asr-green-base.log`) models, skips loudly when the
  binary/model is absent, and strict mode exits 101 with the missing-tool
  message (`/tmp/opencode/w18-asr-strict-guard.log`).
- Local gate at `32b75e7`: fmt/check/clippy/rustdoc exit 0;
  `cargo test --workspace --locked` **2786 passed, 0 failed, 0 ignored over
  67 result lines** (strict media-ocr-equivalent 2728 plus `asr-engine` 58 =
  57 unit tests + 1 integration test); `cargo audit --file Cargo.lock` exit 0
  with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 428 commits /
  12.13 MB no leaks and a ~1.02 GB worktree scan no leaks.
- Hosted CI run `51425099897` at `32b75e7`: **completed success, 13/13 jobs
  green** in attempt 2. Attempt 1 passed 12/13 but `clippy (macos-latest)` was
  cancelled after ~15 min because no macOS runner was acquired (annotation:
  "The job was not acquired by Runner of type hosted even after multiple
  attempts"); `gh run rerun 51425099897 --failed` reran only that job and it
  passed. `media-ocr` log: strict suite 2728 passed, 0 failed, 0 ignored over
  64 result lines; the separate `asr-engine` step 58 passed (57 unit + 1
  integration) and printed the published skip "skipping the real whisper.cpp
  ASR test: whisper.cpp is unavailable: whisper-cli was not found on PATH
  ..." (`/tmp/opencode/w18f-ci-media-ocr.log`).
- D-104 recorded FIXED; D-094/D-017 updated with real whisper-cli evidence;
  D-025 remained BLOCKED at that head (closed by Wave 19 `22fb52f`). Docs reconciled in
  `AUDIT/DEFECT_REGISTER.md`, `TECHNICAL_DEBT.md`, `CURRENT_STATE.md`,
  `IMPLEMENTATION_STATUS.md`, `RELEASE_READINESS.md`,
  `CURRENT_ENGINEERING_BASELINE.md`, `CURRENT_STATE_REPORT.md`,
  `UPDATED_ROADMAP.md`, `MASTER_COMPLETION_PLAN.md`, README, USER_GUIDE and
  CHANGELOG.

## Wave 18 follow-up — Windows CI temp-name collision fix — 2026-12-23

- Docs commit `10216d6` triggered hosted CI run `51430781003`; `test
  (windows-latest)` failed `word_document_reader::tests::binary_doc_encrypted_or_bad_fib_returns_none`
  at `word_document_reader.rs:1944` with the cp1252 text fixture instead of
  `None` (`/tmp/opencode/w18f-ci-docs-win-test.log`). Root cause: `write_temp`
  named fixtures from `SystemTime::now().as_nanos()` plus the process id only;
  parallel tests on Windows can read the same clock value, so two tests shared
  one path and the cp1252 text fixture overwrote the encrypted fixture.
- `d32898f` ("test(ci): make temp fixture names unique across parallel tests")
  replaces that naming with a function-local static `AtomicUsize` counter and
  applies the same counter hardening to `tts-engine::tests::tmp_dir` and
  `named_formats_w17_b::tests::tmp_path` (3 files, +14/-15).
- Local gate at `d32898f`: fmt/check/clippy/rustdoc exit 0;
  `cargo test --workspace --locked` **2786 passed, 0 failed, 0 ignored over 67
  result lines** (`/tmp/opencode/w18g-gate.log`); `cargo audit --file
  Cargo.lock` exit 0 (2 allowed warnings), `cargo deny check` exit 0, gitleaks
  git 430 commits / 12.17 MB no leaks and `gitleaks dir .` 1.02 GB no leaks
  (`/tmp/opencode/w18g-{audit,deny,gitleaks-git,gitleaks-dir}.log`).
- Hosted CI run `51435388222` at `d32898f`: attempt 1 passed 10/13; `check`,
  `clippy` and `test` on `macos-latest` were cancelled after ~15 min with
  "The job was not acquired by Runner of type hosted even after multiple
  attempts" (macOS arm64 capacity notice), while `test (windows-latest)`
  passed including `binary_doc_encrypted_or_bad_fib_returns_none`
  (`/tmp/opencode/w18g-win.log`) and `media-ocr` passed publishing the
  real-whisper skip (`/tmp/opencode/w18g-media.log`). Attempt 2 passed `test
  (macos-latest)` and attempts 2–3 again cancelled `check (macos-latest)` and
  `clippy (macos-latest)` unacquired. Final state: **11/13 jobs success, 2
  cancelled, 0 failed** (run concluded failure).
- Error memory recorded: Windows test temp-name collision (`testing`,
  `test-determinism`) and macOS runner non-acquisition (`deployment`,
  `ci-infrastructure`) for runs `51425099897` and `51435388222`; DB total
  398. Docs updated in
  `CHANGELOG.md`, `README.md`, `AUDIT/CURRENT_STATE.md`,
  `CURRENT_ENGINEERING_BASELINE.md`, `CURRENT_STATE_REPORT.md`,
  `RELEASE_READINESS.md`, `IMPLEMENTATION_STATUS.md`, `TECHNICAL_DEBT.md`,
  `UPDATED_ROADMAP.md`, `MASTER_COMPLETION_PLAN.md`,
  `AGENT_TASK_REGISTRY.md` and this log.

## Wave 19 — 2026-12-23 (`engineering/wave12-integration` @ `67cb620`)

- **CI macOS consolidation (`e2e10c9`)**: `.github/workflows/ci.yml` replaces
  the three `macos-latest` matrix legs with one `macos` job running clippy
  `-D warnings`, check and the workspace test suite, cutting macOS runner
  demand from three jobs to one after unacquired-runner cancellations
  (`actions/runner-images#15291`, `actions/runner#4833`). Required contexts on
  `main` protection were updated from 12 to 10 (`macos` replaces the three
  per-command macOS contexts; app_id 15368); pre-change payload at
  `/tmp/opencode/w19-protection-before.json`. Hosted run `51455590624` at
  `e2e10c9`: **10/11 jobs success, 0 failed, `macos` cancelled unacquired**
  after ~15 minutes (22:40:59Z → 22:56:00Z); the error was recorded in error
  memory (`deployment`, `ci-infrastructure`).
- **Hosted run `51462583003` at `1ba9a51`**: **10/11 jobs success, 1 failed
  (`media-ocr`), 0 cancelled**. `macos` started 23:31:55Z after a ~10-minute
  queue and completed **success** at 23:36:55Z, proving the consolidated
  macOS job (`clippy -D warnings`, check, workspace tests). All suites in
  `media-ocr` passed, but its post-test `grep -q "skipping the"` guard caught
  the opt-in D-028 test's default message (`skipping the external HTTPS model
  download test: ...`) and exited 1; no required media/OCR test skipped.
  `67cb620` changes the message to `external HTTPS model download test not
  run: ...`; default `cargo test -p model-manager --locked` passes 45 tests
  (0.21 s) with no `skipping the` line, and the live HTTPS proof re-passes (1
  passed, 6.02 s). Error memory row 402 records the root cause and prevention.
- **Hosted run `51466631745` at `376580d` (code `67cb620`)**: **11/11 jobs
  success, 0 failed, 0 cancelled** (23:46:36Z → 23:54:36Z), closing Wave 19.
  `media-ocr` passed 23:46:43Z → 23:48:09Z with the log line `external HTTPS
  model download test not run: ...` and no `skipping the` line; `macos`
  passed 23:51:41Z → 23:54:35Z (2m54s); all Ubuntu/Windows check/clippy/test,
  `fmt`, `benchmark` and `desktop` passed. All 11 required contexts on PR #43
  are green; non-required external `SonarCloud Code Analysis` still fails
  (D-032 PARTIAL). Evidence:
  `/tmp/opencode/w19-run-51466631745-final.json`,
  `/tmp/opencode/w19-run-51466631745.log`.
- **D-028 live proof (`5a1e738`)**: `crates/model-manager/src/http_source.rs`
  adds the opt-in test `an_external_https_download_works_when_configured`
  (`SUBTITLE_RUST_EXTERNAL_HTTPS_URL`), which downloads a public HTTPS fixture
  via `HttpRangeSource`/`Downloader` and resumes from the midpoint. Passed
  against a raw.githubusercontent.com README (26,666 bytes): 1 passed, 0
  failed in 0.90 s (`/tmp/opencode/w19-d028-external-https.log`); re-confirmed
  at `22fb52f` (1 passed, 5.86 s,
  `/tmp/opencode/w19-d028-external-https-final.log`) and again at `67cb620`
  after the guard-safe message change (1 passed, 6.02 s,
  `/tmp/opencode/w19-d028-external-https-final2.log`); offline `cargo test -p
  model-manager --locked` 45 passed (`/tmp/opencode/w19-model-manager-gate.log`,
  re-run at `67cb620` in `/tmp/opencode/w19-model-manager-after-msg.log`).
  D-028 marked FIXED.
- **D-025 Arabic ASR measurement (`22fb52f`)**: added
  `crates/asr-engine/examples/evaluate_arabic.rs` and committed results in
  `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`. Pinned FLEURS `ar_eg` test
  split (revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC-BY-4.0),
  first 30 clips (341.5 s), adapted through `WhisperCli` to locally built
  whisper.cpp `1.9.6-dev` `whisper-cli` (`-l ar -sow -ml 1 -t 4`):
  `ggml-base.bin` strict WER 53.8983% / normalized WER 44.3316% / strict CER
  17.2120% / normalized CER 13.7168% (259.73 s); `ggml-tiny.bin` 64.4068% /
  57.0220% / 23.3312% / 19.6052% (298.06 s); 30/30 clips and 0 empty
  hypotheses per model. An independent Python Levenshtein recomputation
  matched every Rust aggregate edit count; strict denominators match the
  CrispASR benchmark (590 words / 3,056 chars) and normalized chars match
  (2,938), normalized words 591 vs 588 (separator rule difference). Both
  models trail the CrispASR baselines; only two smallest whisper models on one
  dialect/30 clips measured. D-025 marked FIXED; D-094 stays PARTIAL.
- **Local gate at `67cb620`**: fmt, check, clippy `-D warnings`, rustdoc
  `-D warnings` and `cargo test --workspace --locked` exit 0;
  **2787 passed, 0 failed, 0 ignored over 67 result lines**
  (`/tmp/opencode/w19-gate-67cb620.log`; identical count at `22fb52f` in
  `/tmp/opencode/w19-gate.log`); no `skipping the` line in the default run.
  Gitleaks at `22fb52f`: git 434 commits / 12.32 MB and `gitleaks dir .`
  1.02 GB, no leaks (`/tmp/opencode/w19-gitleaks-{git,dir}.log`); re-scan at
  `376580d`: git 437 commits / 12.37 MB, no leaks
  (`/tmp/opencode/w19-gitleaks-git-final.log`).
- Docs updated: `README.md`, `CHANGELOG.md`, `docs/USER_GUIDE.md`,
  `AUDIT/DEFECT_REGISTER.md`, `AUDIT/ASR_BENCHMARKS.md`,
  `AUDIT/ASR_ENGINE_EVALUATION.md`, `AUDIT/CURRENT_STATE.md`,
  `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/TECHNICAL_DEBT.md`, `AUDIT/MASTER_COMPLETION_PLAN.md` and this log.

## Wave 21 — Blocker resolution and project completion — 2026-12-26 (`engineering/wave21-integration` from `d412c9a`)

- **Baseline:** branch `engineering/wave21-integration` created from
  `main@d412c9a1b3123a8b862d513dd4f1bd9131cc2398` (PR #44). Wave 20 historical
  audit snapshot `9ad5efa` left unchanged; new Wave 21 audit files added. No
  open PRs at start. Historical hosted runs on `d412c9a`: CI `51496071423`
  11/11 success, Security `51496177818` 5/5 success.
- **Forced alignment rewrite (`crates/forced-alignment/src/lib.rs`):**
  language-aware `align`, `align_with`, `align_segments`,
  `paragraphs_from_segments` with Arabic normalization (diacritics, alef
  variants, punctuation), confidence-based refusal on unrelated recognition,
  interpolation only between measured anchors; 15 crate unit tests (8 new).
  Added real whisper.cpp Arabic integration test
  `crates/forced-alignment/tests/real_whisper_arabic.rs` and fixture
  `tests/fixtures/arabic.wav` (99,884 bytes, SHA-256
  `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`);
  `tempfile` and `test-support` dev-dependencies (Cargo.lock +2). Local
  `real_whisper_cli_aligns_an_arabic_transcript` passed in 7.73 s with pinned
  whisper.cpp v1.9.6 and `ggml-base.bin` (`/tmp/opencode/wave21-real-arabic-final.log`).
- **Local translation (`local-providers`/`translation-engine`):**
  `crates/local-providers/src/translation.rs` (1,031 lines, 13 tests) adds
  `LlamaCompletion` process adapter for `llama-completion` with explicit
  discovery, deterministic flags, 4 KiB input / 64 KiB stdout / 8 KiB stderr
  caps, 120 s timeout, process-group cancellation, strict UTF-8/non-empty
  output and `NotAvailable`/`Operation` errors; re-exported from
  `crates/local-providers/src/lib.rs`. `translate_subtitle_local_first` in
  `crates/translation-engine/src/lib.rs` translates non-blank cues local-first,
  preserves blank cues, falls back to cloud only on absence/`NotAvailable`,
  returns `Error::Local` on operation errors or blank local answers (never
  cloud fallback), and adds 7 tests (translation-engine 19 total incl. 8
  migration). Library-level only; repo-wide grep confirms no desktop/CLI
  caller. Example `crates/local-providers/examples/translate_local.rs` real
  probe passed with `/usr/bin/llama-completion` 8681 and Qwen2.5-1.5B-Instruct
  Q4_K_M GGUF (1,117,320,736 bytes): `Hello, my friend.` → `مرحبا، صديقي.`
  in `elapsed_seconds=8` (incl. 3.07 s build), CPU-only, no paid inference.
- **Unsigned Linux `.deb` packaging (D-019):** added
  `scripts/build_linux_deb.sh`, `scripts/verify_linux_deb.sh`,
  `packaging/linux/subtitle-edit.desktop`; integrated into
  `.github/workflows/release.yml` (build on `ubuntu-latest`, upload artifact
  `subtitle-edit-linux-deb`, validate single `.deb`/`dpkg-deb` info/desktop+CLI
  binaries/version match). Final local artifact
  `/tmp/opencode/wave21-deb/subtitle-edit_0.1.0_arm64.deb` **57,425,608 bytes**
  SHA-256
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`;
  `dpkg-deb --info/--contents`, `desktop-file-validate`, extracted CLI
  `subtitle-edit-cli 0.1.0` and 15 s Xvfb launch smoke passed. Unsigned; no
  Windows/macOS installers.
- **APP-04 / APP-05 / Phase 2.5:** `a11y::dialog_return_target(saved, open)` and
  `app.rs::focus_after_dialog(saved)` save/restore focus around all 9 blocking
  `rfd::FileDialog` sites (restore saved target if still in active ring else
  `FocusTarget::Editor`); 2 new desktop tests (desktop suite 301). APP-05
  remains `BLOCKED_TECHNICAL`: no live region/AccessKit tree in Iced 0.14 and
  no screen reader/AT-SPI on host; status text stays plain. Phase 2.5 matrix
  recorded in `AUDIT/WAVE21_PHASE25_MATRIX.md` (APP-01..APP-06; overall
  `PARTIAL`). Per-platform dialog behavior and screen-reader announcements
  unverified.
- **Playback evidence (D-018):** added
  `the_playback_transport_streams_decoded_pcm_to_a_real_player_child` in
  `apps/desktop/src/media.rs` (real ffmpeg decode → `ProcessAudioSink` → shell
  player child; ≥90% of expected bytes, non-silent) plus
  `a_started_process_sink_pauses_and_resumes_its_child` and
  `the_default_sink_selects_the_first_installed_player_or_none` in
  `crates/audio-engine/src/playback.rs` (+3 tests total). No `/dev/snd` on
  host, so audible hardware output unverified.
- **Hosted Arabic benchmark workflow:** added
  `.github/workflows/arabic-benchmark.yml` (1 job) + validator
  `scripts/verify_arabic_benchmark.py`: builds pinned whisper.cpp `v1.9.6`
  (peeled commit `96ec4d9823e9d0211944172da35f9f29134af990`), verifies FLEURS
  `ar_eg` TSV (324,236 bytes, SHA-256
  `af9b9aa3f99c39f90e7f8417f10f2f45a7f783441c6a27abfc2c1bededed4af1`) and
  audio (243,532,527 bytes, SHA-256
  `787dc348725c0924ff58c8e379d4ef41a7e488dc2ab2990a0eba4a063856edb1`) and
  `ggml-base.bin` (147,951,465 bytes, SHA-256
  `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`), runs
  real whisper tests strictly, evaluates 30 clips and validates report with
  ceilings (strict WER ≤ 0.70, normalized WER ≤ 0.60, normalized CER ≤ 0.25).
  Validator passed locally on Wave 19 base/tiny reports and rejected a
  29-clip negative report (exit 1). **Hosted workflow NOT RUN** due GitHub
  network outage → `IMPLEMENTED_UNVERIFIED`.
- **Final local gate (`/tmp/opencode/wave21-final-gates.log`, exit 0,
  18:08:24Z→18:10:23Z):** fmt, workspace clippy `--all-targets --locked --
  -D warnings`, `cargo check --workspace --locked`, rustdoc `-D warnings`,
  debug build of CLI+desktop, `.deb` build+verify, `cargo test --workspace
  --locked` → **2851 passed, 0 failed, 0 ignored, 68 result lines** (+34 over
  Wave 20's 2817). Script checks passed (`bash -n`, `py_compile`, YAML parse:
  arabic-benchmark 1 job, release 3 jobs, ci 8 jobs; `desktop-file-validate`;
  `git diff --check`). Gitleaks at 18:09Z: git 503 commits / 20.33 MB no
  leaks; dir 11.19 MB no leaks.
- **Supply-chain checks (online BLOCKED; offline cached PASSED):** online
  `cargo audit --file Cargo.lock` exit 1 (RustSec advisory DB fetch timeout,
  GitHub unreachable; `/tmp/opencode/wave21-audit.log`); online `cargo deny
  check` exit 124 (90 s timeout, empty log `/tmp/opencode/wave21-deny.log`).
  Offline cached reruns at 18:30Z: `cargo audit --file Cargo.lock --no-fetch`
  exit 0 (1,689 advisories, 451 dependencies; allowed warnings `ttf-parser
  0.25.1` RUSTSEC-2026-0192 and `lru 0.16.4` RUSTSEC-2026-0253; cached
  `/root/.cargo/advisory-db` commit
  `6c06395c4661f1b5e775137d274fe4a5b7bab578` dated 2026-12-23;
  `/tmp/opencode/wave21-audit-offline-final.log`); `cargo deny --offline
  check` exit 0 (`advisories ok, bans ok, licenses ok, sources ok`; warnings
  only 21 duplicate crate entries and 2 unmatched license allowances;
  `/tmp/opencode/wave21-deny-offline-final.log`); offline advisories run
  gathered 340 crates with 0 findings and filtered the optional
  `iced_wgpu`/`cryoglyph`/`lru` branch. No dependency changes to
  `ttf-parser`, `lru`, `cryoglyph`, `iced_wgpu`; D-030/D-055 remain
  `BLOCKED_EXTERNAL_RESOURCE`; cached DB freshness (2026-12-23) not claimed
  as online-fresh.
- **GitHub network outage:** `curl -m 15 https://api.github.com` exit 28;
  `git ls-remote origin HEAD` exit 124; `gh auth status` timeout; re-probed
  at 18:21Z, 18:24Z and 18:30:04Z with identical failures. Push, PR, hosted
  CI, Arabic benchmark, release dry-run and remote hash sync are
  `BLOCKED_EXTERNAL_RESOURCE` / `NOT RUN`; branch is committed locally only
  and remote `origin/main` stays `d412c9a`.
- **Error memory:** 8 new rows on 2026-12-26: 3 root-cause dev fixes (clippy
  `unwrap_or_default`, clippy disallowed `std::fs::read`, rustdoc private
  intra-doc link); `cargo audit` network failure, `cargo deny` timeout,
  GitHub network outage; cargo-deny `-L` misplaced after subcommand (exit 2)
  and `CARGO_NET_OFFLINE=true` cargo-deny advisories timeout (exit 124); total
  415 rows.
- **Audit outputs:** `AUDIT/WAVE21_BLOCKER_REGISTRY.md`,
  `AUDIT/WAVE21_PHASE25_MATRIX.md`, `AUDIT/WAVE21_FINAL_REPORT.md`,
  `AUDIT/SESSION_CONTINUITY.md`, `AUDIT/ENGINEERING_DECISIONS.md`,
  `AUDIT/INTEGRATION_STATE.md`; README/CHANGELOG updated; this log and
  `AGENT_TASK_REGISTRY.md` appended. Wave 20 audits unchanged. No tag, release,
  force-push, paid inference, secret exposure or test disabling.

### Wave 21 — hosted verification, fixes and final state (2026-12-26, 18:48Z–19:51Z)

The earlier entries above record the state while GitHub was unreachable. After
connectivity returned, the branch was pushed and hosted verification ran:

- **Pushed:** `engineering/wave21-integration` (`358fd2b`, `4a6b46b`,
  `70f81be`, `56ff2d6`, `dd30c0a`, `6c9bd4c`, `cd4bfdf`) to `origin`; PR #48
  opened (base `main@d412c9a`). No tag, release or publication.
- **Hosted-fix commits:** `dd30c0a` fixed the first hosted CI failures and
  SonarCloud annotations (Unix `cfg` helpers, stdout-cap ordering, strict
  `ci.yml` media-ocr exclusion, stdin JSON validator, HTTPS-pinned workflow
  downloads, USER_GUIDE); `6c9bd4c` dropped the Windows-unused `File` import
  in the translation test; `cd4bfdf` fixed the release validation `.deb`
  content check SIGPIPE (capture `dpkg-deb --contents` once, grep a
  here-string). Each new hosted failure was recorded in
  `$HOME/.local/share/opencode/errors.db` with explicit column names
  (`ci-windows-clippy`, `verification-host-arch`, `ci-validation`); total
  **422** rows.
- **Hosted outcomes:** CI `51992279664` failure (6 jobs, fixed `dd30c0a`);
  `51995257243` failure (Windows clippy, fixed `6c9bd4c`); `51996018694`
  failure (10/11, only `macos` cancelled 19:34:09Z); `51998569786` (`cd4bfdf`)
  **success 11/11**. Arabic benchmark **success** in `51992279769`,
  `51995257163`, `51996018626`, `51998569771`. Security: `51992502957`
  success 5/5; `51995280103` cancelled at `codeql`; `51996064890` **success
  5/5** (`codeql` 19:38:20Z); `51998589677` (`cd4bfdf`) **success 5/5**
  (`codeql` 19:53:33Z). Release dry runs (`dry_run=true`):
  `51992493492` and `51995270477` failure only at cancelled
  `build (aarch64-apple-darwin)` (validation skipped); `51996055721`
  (`6c9bd4c`) failure only at the validation SIGPIPE `.deb` check;
  `51998580954` (`cd4bfdf`) **success 6/6** (Linux 19:42:36Z,
  `aarch64-apple-darwin` 19:42:55Z, Windows 19:43:49Z, `x86_64-apple-darwin`
  19:49:06Z, `sbom` 19:49:33Z, `release` validation 19:49:49Z).
- **Offline/online supply-chain:** online `cargo audit --file Cargo.lock`
  exit 0 (`bc59f0e1…`, 2026-12-24 DB, 1,691 advisories, 451 dependencies) and
  online `cargo deny check` exit 0 with allowed warnings `ttf-parser 0.25.1`
  RUSTSEC-2026-0192 and `lru 0.16.4` RUSTSEC-2026-0253; D-030/D-055 remain
  `BLOCKED_EXTERNAL_RESOURCE`.
- **Hosted artifact note:** hosted amd64 `.deb` from `51995270477` is
  9,352,350 bytes SHA-256 `c027b56d…`; the `51996055721` build is 9,352,316
  bytes SHA-256 `30a92b06…` (package timestamps differ between builds); both
  pass `dpkg-deb` metadata/content checks. The amd64 binaries cannot execute
  on this arm64 host (no x86_64 loader).
- **Final state:** all audit files and README/CHANGELOG refreshed; local
  final gate PASSED (2851 tests, 68 result lines); handoff files updated
  atomically; remaining blockers are external authorization/resource items
  (D-015 upstream rotation, D-019 signing + Windows/macOS installers, D-030/
  D-055 upstream fixed releases, D-032 SonarCloud external analysis, D-033
  tag/publication approval) and unverified residuals (audio hardware, GUI/
  screen reader, Windows/macOS GUI, GPU/paid inference, desktop/CLI wiring
  for forced alignment/local translation, amd64 `.deb` execution).

### Wave 21 — docs-head observations, flaky-test repair and final hosted runs (2026-12-26, 20:00Z–20:09Z)

- **Docs-only head `322a635`:** Arabic ASR benchmark `52000536118` completed
  **success** 20:00:59Z. CI `52000536122` ended **cancelled**: 9 jobs success
  (fmt, check/clippy/test Ubuntu+Windows, desktop, benchmark), `media-ocr`
  failed 19:59:07Z, and `macos` never acquired a runner (cancelled 20:05:14Z).
- **Failure root cause:** `media-ocr` job `160779496734` failed
  `local-providers` 14 passed / 1 failed at
  `crates/local-providers/src/translation.rs:833`:
  `translation::tests::a_failed_run_is_an_operation_error_with_the_stderr_excerpt`
  panicked because the fake `llama-completion` script could not start:
  `Text file busy (os error 26)`. Test helper `fake_binary` writes an
  executable `#!/bin/sh` script with `fs::write`; parallel test threads fork
  while another test still holds the write fd, the child inherits it until
  `exec`, and `execve` returns `ETXTBSY`. The same test passed on five prior
  hosted runs; this was a real test race, not a product defect or outage.
  Log saved at `/tmp/opencode/w21-logs/ci-322a635-media-ocr-job.log`.
- **Error memory:** row `86ae963b-7d26-4da7-80ad-82bef8a1fe4e`, type `test`,
  category `ci-flaky-test`, explicit columns and SELECT-verified; total
  **423** rows.
- **Fix commit `5e8f408`:** added a `#[cfg(unix)]` module-level
  `static SCRIPT_TEST_LOCK: Mutex<()>` and poison-tolerant guard acquired at
  the start of all 10 tests that create or execute fake scripts (imports and
  lock also `#[cfg(unix)]` so Windows builds see no dead code). No production
  code changed, no test skipped/weakened, strict CI unchanged.
- **Local verification at `5e8f408`:** `cargo fmt --all -- --check` PASSED;
  `cargo clippy -p local-providers --all-targets --locked -- -D warnings`
  PASSED; `cargo test -p local-providers --lib --locked --
  --test-threads=16` 15 passed five times in a row
  (`/tmp/opencode/wave21-local-providers-lock-tests.log`, exit 0); full
  `cargo test --workspace --locked` PASSED exit 0, **2851 passed, 0 failed,
  0 ignored, 68 result lines** (`/tmp/opencode/wave21-5e8f408-tests.log`).
- **Hosted runs at `5e8f408`:** CI `52001463964` **success 11/11** at
  20:07:49Z (`media-ocr` success 20:06:48Z, `macos` success 20:07:31Z,
  Linux/Windows jobs all success); Arabic ASR benchmark `52001463968`
  **success** 20:08:54Z.
- **State:** final docs-only commit refreshes the Wave 21 audit files and
  handoff with these results; its own triggered CI/benchmark runs are noted
  in the handoff. No tag, release, publication, force-push, secret exposure
  or test disabling occurred.

### Wave 21 — CLI wiring for forced alignment and local-first translation (2026-12-26, 20:10Z–20:53Z)

- **Trigger:** owner granted full authority to finish remaining Wave 21
  tasks, merge ready changes (PR #48) and sync repositories.
- **Commit `1892565`** (`feat(cli): wire local forced alignment and
  local-first translation`, 5 files: `Cargo.lock`, `apps/cli/Cargo.toml`,
  `apps/cli/src/lib.rs`, `apps/cli/src/main.rs`, `apps/cli/tests/cli.rs`,
  +1127/−6): `align` subcommand (local whisper.cpp forced alignment; keeps
  transcript wording, takes only timings; blank transcript refused; paired
  runtime/model overrides with env/`PATH` fallback; default
  `<audio stem>.aligned.srt`; exit 0/2) and `translate` subcommand
  (local-first translation through `NoCloud` provider wrapper that refuses
  cloud fallback; in-place default; `--format` requires `--output`; explicit
  error when local runtime/model missing; exit 0/2). ADR-W21-17.
- **Local verification at `1892565`:** `cargo fmt --all -- --check`,
  workspace clippy `--all-targets --locked -- -D warnings`, `cargo check
  --workspace --all-targets --locked`, `RUSTDOCFLAGS='-D warnings' cargo doc
  --workspace --no-deps --locked` PASSED; `cargo test --workspace --locked`
  PASSED **2867 passed, 0 failed, 0 ignored, 68 result lines**
  (`/tmp/opencode/wave21-cli-workspace-test.log`); CLI library 35 tests and
  `apps/cli/tests/cli.rs` 20 end-to-end tests (+16 net new). One clippy
  `redundant closure` error in the `retry_text_busy` test helper was fixed
  before the gate and recorded in error memory id
  `51db8196-0297-4a1c-a975-7411313216ee` (category `cli-tests`).
- **Real-tool CLI smoke PASSED** (`/tmp/opencode/wave21-cli-smoke/`, binary
  `/tmp/opencode/w13-integration-target/debug/subtitle-edit-cli`): `align`
  with whisper.cpp v1.9.6 `whisper-cli` + `ggml-base.bin` (~4 s) wrote
  `aligned.srt` 85 bytes SHA-256
  `8dbb170b2db25b637bbd54e75856313575874d36d317dd7bc57acd69d26a3c9b`, cue
  `00:00:00,040 --> 00:00:02,000`, text `كَيْفَ حَالُكَ يَا صَدِيقِي`;
  `translate` with `/usr/bin/llama-completion` 8681 + Qwen2.5-1.5B-Instruct
  Q4_K_M (~7.4 s) wrote `translated.srt` 58 bytes SHA-256
  `abe7eb8f9a3df7cab38c7812abba1a073b6b79c1aee08502fdaf15e53f8185bb`, cue
  `00:00:00,500 --> 00:00:02,000`, text `مرحبا، صديقي.`.
- **Hosted at `1892565`:** Arabic benchmark `52005209072` **success**
  20:41:48Z (`clips=30 strict_wer=0.5390 normalized_wer=0.4433
  strict_cer=0.1721 normalized_cer=0.1372 language='ar'
  model='ggml-base.bin'`). CI `52005209069`: 10/11 jobs success by
  20:39:07Z; `macos` job cancelled 20:51:33Z after 15m01s with zero steps
  ("The job was not acquired by Runner of type hosted even after multiple
  attempts"; macOS arm64 capacity notice). Recorded in error memory id
  `6e79cf9e-505b-4827-afab-3bcb38722890` (type `deployment`, category
  `ci-runner`, explicit columns, SELECT-verified; total **425** rows). No
  code or workflow edit for the runner stall; fix path is fresh head CI or
  `gh run rerun --failed`.
- **Audit refresh:** README, CHANGELOG, `docs/USER_GUIDE.md` and
  `AUDIT/{WAVE21_FINAL_REPORT,WAVE21_BLOCKER_REGISTRY,WAVE21_PHASE25_MATRIX,INTEGRATION_STATE,ENGINEERING_DECISIONS,AGENT_EXECUTION_LOG,AGENT_TASK_REGISTRY,SESSION_CONTINUITY}.md`
  updated for `1892565`, 2867 tests, smoke evidence and hosted runs.
- **Decisions:** D-017/D-094 remain `PARTIALLY_RESOLVED` (CLI wired;
  desktop not wired; runtime/model unbundled). No tag, release, publication,
  force-push, secret exposure or test disabling.

## Wave 21 — PR #48 merge, root sync and CI macOS runner fix — 2026-12-26 (21:02Z–22:10Z)

- **PR #48 merge:** final docs-only PR head `902424f` passed CI
  `52007674651` **success 11/11** (including `macos` 21:00:59Z) and Arabic
  benchmark `52007674685` **success** 21:01:40Z. PR #48 merged at
  21:02:45Z via `gh pr merge 48 --merge --match-head-commit 902424f...` as
  `d811e41e8fc3f252f4376bd5c8d54c904de95311`.
- **Root sync:** `/root/Downloads/subtitleedit-rust` ran `git fetch origin`,
  `git checkout main`, `git merge --ff-only origin/main` to `main@d811e41`,
  preserving untracked `.opencode/state/`, `@agent-templates`,
  `SubtitleEdit`.
- **Main merge-commit runs:** Arabic benchmark `52008242064` **success**
  21:07:06Z; CI `52008242083` **failure (runner availability)** — 10/11 jobs
  success, `macos` (arm64) cancelled 21:17:49Z after 15m01s with zero steps
  (`steps: []`), annotation "not acquired by Runner of type hosted" +
  "Due to capacity constraints, jobs targeting macOS arm64 runners may
  experience longer queue times"; `gh run rerun 52008242083 --failed` exit
  0, `macos` attempt 2 cancelled 21:35:59Z after 15m00s with zero steps.
  Recorded in error memory row `4af3f554-fd23-4958-b4c2-f721cebe8e04`
  (type `deployment`, category `ci-runner`, explicit columns,
  SELECT-verified; total 429 rows).
- **CI fix PR #49:** branch `fix/ci-macos-intel-runner` from `main`, commit
  `f301717` pinned `.github/workflows/ci.yml` `macos` job to
  `runs-on: macos-15-intel` (comment updated; job id/name and commands
  unchanged; ADR-W21-18). PR #49 checks all green: CI `52012493285`
  **success 11/11** with `macos` acquired (10 steps, 21:39:12Z–21:52:03Z,
  12m51s), Arabic benchmark `52012493310` success 21:41:46Z, SonarCloud
  pass. Merged at 21:53:16Z as `333714e96113e5a4be31e8489e5a98c1e30cbab1`.
  Root synced to `main@333714e`.
- **Main@333714e verification:** CI `52014124777` **success 11/11**
  (`macos` 21:55:57Z–22:10:15Z, 10 steps); Arabic benchmark `52014124719`
  **success** 21:56:23Z (`clips=30 strict_wer=0.5390 normalized_wer=0.4433
  strict_cer=0.1721 normalized_cer=0.1372 language='ar'
  model='ggml-base.bin'`).
- **Audit refresh:** `AUDIT/{INTEGRATION_STATE,SESSION_CONTINUITY,WAVE21_FINAL_REPORT,ENGINEERING_DECISIONS,AGENT_EXECUTION_LOG,AGENT_TASK_REGISTRY}.md`
  and `CHANGELOG.md` updated; handoff refreshed atomically in both copies.

## Post-Wave-21 maintenance — dependency PRs, paused-playback fix and SCC verification — 2026-12-26 (23:00Z–23:37Z)

- **Merged PRs:** PR #51 (`8ed0487`, merged `49b8b1b` 23:00:48Z) retries
  `ETXTBSY` in `audio-engine` playback tests that spawn scripts; PR #47
  (`d49abe8`, merged `38b3f0d` 23:10:40Z) bumps `rustls` 0.23.48 → 0.23.49;
  PR #46 (`5069d02`, merged `305d59c` 23:20:04Z) bumps `keyring`
  3.6.3 → 4.2.0, whose default `v1` feature keeps `Entry::new` and
  `keyring::Error` compatible (no source change); PR #52 (`4af0b6d`, merged
  `2befea7` 23:28:55Z) fixes the media-pipeline pause race. Zero open PRs
  remain. Each PR head passed CI 11/11, Arabic benchmark and SonarCloud:
  #51 `52020592843`/`52020592869`, #47 `52021953256`/`52021953238`, #46
  `52023067840`/`52023067822`, #52 `52024184510`/`52024184531`.
- **Pause-race root fix (PR #52, code commit `49c410b`):**
  `media-pipeline::player::wait_until` returned `WaitOutcome::Reached` when the
  clock was `Paused`, so a video or audio presenter waiting for its next
  timestamp could present or write one more block after pause. It now sleeps
  and continues while paused, and maps `Stopped`/`EndOfStream` to
  `Cancelled`; the pause test waits for `!engine.is_running()` before sampling
  `presented_count()` and asserts the pause stops the workers. Local gate:
  `cargo fmt --all -- --check` OK, clippy `-p media-pipeline --all-targets
  --locked -- -D warnings` OK, `cargo test -p media-pipeline -p audio-engine
  -p video-engine --locked` 83 + 28 + 63 passed. Error-memory row
  `465aa528-da57-47ca-b96d-b7e032968495` updated with the root cause and
  permanent fix (total 431 rows).
- **Merge-commit runs:** PR #51 merge `49b8b1b` CI `52021824398` success
  11/11, Arabic `52021824412` success; PR #47 merge `38b3f0d` CI
  `52022963080` success 11/11, Arabic `52022963012` success; PR #46 merge
  `305d59c` Arabic `52024022803` success and CI `52024022712` ended
  `cancelled` with 10/11 jobs success (`macos` cancelled 23:29:12Z when
  `main@2befea7` started, workflow `cancel-in-progress: true`; no job
  failed); PR #52 merge `2befea7` CI `52025016273` **success 11/11**
  (`macos` 23:29:15Z–23:36:33Z) and Arabic `52025016323` success 23:32:30Z.
- **Sync and SCC verification:** root `/root/Downloads/subtitleedit-rust`
  fast-forwarded to `main@2befea7`; active worktree
  `/tmp/opencode/subtitleedit-wave21` fast-forwarded to `main@2befea7`;
  root untracked `.opencode/state/`, `@agent-templates`, `SubtitleEdit`
  preserved. SCC branch `fix/scc-608-styles` (`b6fda92`, `d85fbbb`) and PR #31
  (closed 2026-12-18) were verified as already in `main`: `scc_html.rs`,
  `scc_letters.rs`, `scc_style.rs` and `tests/scc_csharp_parity.rs` match
  `b6fda92` byte-for-byte, and `main`'s `scc.rs` adds the roll-up loader;
  D-046 stays `PARTIAL` for the documented pop-out writer and fallback
  refusals. Old `/tmp/opencode/scc-claim-*` worktrees contain obsolete
  scratch copies and were left untouched.
- **Docs and handoff:** `CHANGELOG.md`,
  `AUDIT/{INTEGRATION_STATE,SESSION_CONTINUITY,CURRENT_STATE,AGENT_TASK_REGISTRY,AGENT_EXECUTION_LOG}.md`
  and both handoff copies updated. No tag, release, publication, force-push,
  secret exposure or test disabling occurred.

## Post-Wave-21 desktop forced alignment — 2026-12-27

- **Scope:** coordinator wired forced alignment into the desktop speech
  panel (`feat/desktop-forced-alignment`, base `939d7a9`, worktree
  `/tmp/opencode/desktop-forced-alignment`; code commit `9f9ba22`, 6 files
  +715/−78), closing the desktop caller gap for D-017/D-094 while keeping
  runtime/model bundling and desktop local translation wiring open.
- **Code:** `crates/forced-alignment/src/lib.rs` adds `align_with_cancel`
  plus `a_cancelled_alignment_run_is_refused_not_guessed`;
  `apps/desktop/src/speech.rs` adds `Alignment` and `align_transcript` with
  shared cue/preview helpers; `apps/desktop/src/app.rs` adds alignment
  state/messages/handlers, shared `speech_result_cues`, panel controls,
  preview, one-undo-step insert/replace, and mutual exclusion with
  transcription; `crates/ui-components/src/locale.rs` adds the English and
  Arabic alignment keys; `apps/desktop/Cargo.toml` and `Cargo.lock` add the
  path dependency.
- **Local gate:** `cargo fmt --all -- --check`, clippy (`-p
  subtitle-edit-desktop -p forced-alignment -p ui-components --all-targets
  --locked -- -D warnings`) and `cargo test --workspace --locked` PASSED;
  targeted desktop 308 + ui-components 43 + forced-alignment tests passed.
  Clippy `type_complexity` on `speech_result_cues` was fixed with the
  `SpeechResultCues` alias; error-memory row
  `5033c79f-644d-49b7-8ca3-6ab6dc621562` added (DB total 435 at record time).
- **Hosted and merge:** PR #54 head `9f9ba22` CI `52031217531` 11/11 and
  Arabic benchmark `52031217524` success; external SonarCloud check
  failed/cancelled (D-032, not a required gate). Merged as `a713925` at
  2026-12-27T00:33:23Z; `main@a713925` CI `52032114105` 11/11 and Arabic
  benchmark `52032114011` success. Root `/root/Downloads/subtitleedit-rust`
  fast-forwarded to `main@a713925`; docs branch `docs/post-forced-alignment`
  records the audit and handoff updates. No tag, release, publication,
  force-push, secret exposure or test disabling occurred.

## Post-Wave-21 desktop local translation — 2026-12-27

- **Scope:** coordinator wired local translation into the desktop AI panel
  (`feat/desktop-local-translation`, base `5491ff9`, worktree
  `/tmp/opencode/desktop-local-translation`; code commit `0233b36`, 7 files
  +804/−135), closing the desktop caller gap for local translation while
  keeping runtime/model bundling open and D-017/D-094 `PARTIALLY_RESOLVED`.
- **Code:** `apps/desktop/src/preferences.rs` adds `TranslationProviderKind`
  (`Cloud` default, `Local`; `snake_case` serde) and
  `ai_provider`/`ai_llama_binary`/`ai_llama_model` preferences (trimmed in
  `sanitized()`, old files default to Cloud). `apps/desktop/src/translate.rs`
  adds `translate_cues_local` (local-first via
  `translate_subtitle_local_first` with `CancellableLocal` and `NoCloud`, no
  cloud fallback; 4096-byte per-cue limit enforced before a task starts;
  typed error mapping including cancellation). `apps/desktop/src/app.rs`
  adds the Cloud/Local provider picker to the AI panel: Local shows the
  `llama-completion` and GGUF path fields, hides cloud fields, needs no
  endpoint/consent/disclosure, runs on the blocking pool with an independent
  cancellation token (`ai_local_cancel`, stopped by `cancel_ai_run()`), and
  applies results as one undo step; the workspace translation stage shares
  the configuration. `apps/desktop/src/a11y.rs` adds
  `FocusTarget::AiLlamaBinary`/`AiLlamaModel`; `crates/ui-components/src/locale.rs`
  adds 11 English/Arabic locale keys; 8 new desktop tests.
- **Local gate:** `cargo fmt --all -- --check`, workspace clippy (`-D
  warnings`) and `cargo test --workspace --locked` PASSED; **2883 passed, 0
  failed, 0 ignored, 68 result lines** (`/tmp/opencode/wtest-local-translation.log`),
  desktop 316 and ui-components 43. Clippy `needless_borrows_for_generic_args`
  in a desktop test was fixed; error-memory row
  `458d6310-80ca-48e1-abeb-511b27a31a95` added (DB total 437).
- **Hosted and merge:** PR #56 head `0233b36` CI `52037404401` 11/11
  (including `macos` 7m41s and `desktop` 2m10s) and Arabic benchmark
  `52037404335` success; external SonarCloud check failed (D-032, not a
  required gate). Merged as `40a6c1d` at 2026-12-27T01:29:56Z;
  `main@40a6c1d` Arabic benchmark `52038262690` success; CI `52038262748`
  recorded in `AUDIT/INTEGRATION_STATE.md`. Root `/root/Downloads/subtitleedit-rust`
  fast-forwarded to `main@40a6c1d`; docs branch
  `docs/post-local-translation` records the audit and handoff updates. No
  tag, release, publication, force-push, secret exposure or test disabling
  occurred.

## Wave 22 — Branding, installers, README, screenshot CI (2026-12-27, `main@16fa6e2`)

- **PR #54 `a713925` (head `9f9ba22`):** desktop forced alignment wired into
  the speech panel (`align_with_cancel`, `speech::Alignment`/`align_transcript`,
  shared insert/replace path with one undo step, English/Arabic locale keys,
  desktop 308). Clippy `type_complexity` fixed with a type alias; error memory
  `5033c79f-644d-49b7-8ca3-6ab6dc621562`. PR CI `52031217531` 11/11, Arabic
  `52031217524`; SonarCloud external check cancelled (D-032, not required).
- **PR #55 `5491ff9` (head `cd038b0`):** docs post-forced-alignment; CI
  `52033286052`, Arabic `52033286099`, 13/13 checks incl. SonarCloud.
- **PR #56 `40a6c1d` (head `0233b36`):** desktop local translation provider
  (`TranslationProviderKind::{Cloud,Local}`, `NoCloud`, 4096-byte cue cap,
  independent cancellation, one undo step, 11 locale keys, 8 new tests;
  workspace 2883). Clippy `needless_borrows_for_generic_args` fixed; error
  memory `458d6310-80ca-48e1-abeb-511b27a31a95`. PR CI `52037404401` 11/11,
  Arabic `52037404335`; SonarCloud external cancelled.
- **PR #57 `f1bbbf6` (head `a83361a`):** docs post-local-translation; CI
  `52039484386`, Arabic `52039484270`, 13/13 incl. SonarCloud.
- **PR #58 `1ec32eb` (head `c8fdd07`):** brand icon set, wordmarks, installer
  artwork (`render-icons.sh` deterministic; `make_icns.py` stdlib). SonarCloud
  taint analysis flagged argv paths in `make_icns.py`; fixed in `c8fdd07` by
  deriving fixed paths from the script dir, outputs byte-identical; error memory
  `5862df07-75f6-493d-938e-976a45d3fdb6`. CI `52051615016`, Arabic
  `52051614965`, 13/13 incl. SonarCloud.
- **PR #59 `296cb6b` (head `f87c615`):** NSIS 3 installer, macOS DMG script,
  `.deb`/`.rpm` scripts, desktop CLI flags (`FILE`, `--version`, `--help`),
  release workflow installer builds/validation; AppImage evaluated/skipped.
  Local NSIS/stub-deb/stub-rpm smoke and release-validation script simulation
  (`/tmp/opencode/relsim`) exit 0. CI `52052848918`, Arabic `52052848929`,
  13/13 incl. SonarCloud.
- **PR #60 `16fa6e2` (head `2d18d6c`):** README product page, committed real
  bilingual screenshots, CI desktop job explicit `Xvfb :99` + readiness wait
  (`xdotool getdisplaygeometry`) + `import` screenshots + pinned
  `upload-artifact` v7.0.2. The iced `XOpenDisplayFailed` race fixed in CI and
  recorded in error memory `fc2abbac-312d-4858-8c6e-d8c097ef5d4a`. CI
  `52054475027`, Arabic `52054475044`, 13/13 incl. SonarCloud; desktop artifact
  verified.
- **Local final gate:** `cargo test --workspace --locked` **2888 passed, 0
  failed, 0 ignored, 68 result lines** (`/tmp/opencode/test-packaging.log`);
  fmt clean; YAML valid; 25 README relative links valid; gitleaks clean (276
  commits / 12.95 MB, archive tree 12.07 MB); error DB 439 rows.
- **Hosted final matrix on `main@16fa6e2`:** CI `52055319178` 11/11; Arabic
  `52055319208` PASS (30 clips, normalized WER 0.4433); Security `52055404824`
  5/5; Fuzz `52055412459` PASS; Release dry run `52055396723` 6/6 (tagless;
  `Attest build provenance`/`Publish GitHub release` SKIPPED). Validation
  artifact ID 17954961942 (98,860,803 B, sha256 `9980a20e…`); downloaded,
  `SHA256SUMS` 38/38 OK, `cmp` identical to individual downloads. Screenshots
  artifact `desktop-shell-screenshots` ID 17953674029 (206,152 B), hashes
  identical across PR #60 and main.
- **Root sync and records:** root `/root/Downloads/subtitleedit-rust` on `main`
  @ `16fa6e2`; closeout docs branch `docs/wave22-closeout`; new records
  `AUDIT/WAVE22_FINAL_REPORT.md`, `AUDIT/WAVE22_BLOCKER_REGISTRY.md`; updated
  continuity files, `DEFECT_REGISTER.md` (D-105 new; D-019/D-022 → PARTIAL),
  `CHANGELOG.md`, and handoff (backed up before atomic replace). No tag,
  release, publication, force-push, secret exposure or test disabling.

## Wave 23 — Desktop visual design, UX and skills overhaul (2026-12-27, `main@bf910d3`)

- **PR #62 `bf910d3` (head `7ebca61`):** 58 files, +10568/−644. Added
  `apps/desktop/src/theme.rs` (713 lines: `DARK`/`LIGHT` tokens, geometry
  constants, styles, `danger_text`, WCAG 2.1 AA contrast tests); restyled menu
  bar, toolbar, grid header (`# / Start / End / Dur / Text`, BiDi-safe),
  editor, checks callout, status bar and all seven panels (380 px width,
  shared button hierarchy, callouts, subpanels, themed inputs, two-row AI
  actions); new en+ar locale keys `grid.col_number`/`grid.col_duration`/
  `grid.col_text` (675 IDs per catalogue, key parity); five project-scoped
  skills in `.agents/skills/` + `skills-lock.json` (`hueyexe/
  frontend-agent-skills` @ `2841c079…`, `emilkowalski/skills` @ `3ee2f065…`;
  duplicates/Copilot-only candidates skipped in `docs/design/
  SKILLS_INVENTORY.md`); `docs/design/DESIGN_SYSTEM.md`; 11 real release-build
  screenshots; silent 14.2 s GIF/MP4/WebM demo + poster in `docs/media/`;
  capture scripts (`xdotool mousemove` without `--sync`; fixed `/tmp/se-shots`
  scratch); README/USER_GUIDE/CHANGELOG updates; wordmark re-render.
- **Hosted on PR #62 head `7ebca61`:** CI `52079135314` 11/11 (desktop job
  uploaded `desktop-shell-screenshots` artifact ID 17963284528, 233,991 B,
  two 1280×820 8-bit sRGB PNGs verified); Arabic ASR benchmark `52079135265`
  PASS (30 clips, normalized WER 0.4433, strict 0.5390); SonarCloud external
  check cancelled/failed (D-032, not required). PR merged as `bf910d3` at
  2026-12-27T08:14:50Z.
- **Error memory:** five new rows SELECT-verified (DB 444): `f7b457e0…`
  `[SKILLS_NO_MATCHING_SKILLS]`, `79fd917d…` E0255 `pick_list`/`checkbox`
  collision, `0705d217…` release build killed at 900 s shell timeout,
  `cc7339f7…` `[SKILLS_UNKNOWN_OPTION] --no-telemetry`, `c22b54b5…` xdotool
  `mousemove --sync` ~16 s hang.
- **Local gate:** `cargo test --workspace --locked --no-fail-fast` **2891
  passed, 0 failed, 0 ignored, 68 result lines** (`/tmp/opencode/wave23-tests.log`;
  desktop crate 324); workspace clippy `-D warnings` exit 0; fmt check exit 0;
  `git diff --check` exit 0; 42 relative markdown links valid; demo/screenshot
  hashes and dimensions verified; `Cargo.lock` unchanged from `ffb4540`.
- **Hosted final matrix on `main@bf910d3`:** CI `52079992364`
  11/11; Arabic `52079992401` PASS; Security `52080091451`
  5/5 PASS; Fuzz `52080098531` PASS;
  tagless Release dry run `52080105051` 6/6 PASS
  (attest/publish SKIPPED).
- **Root sync and records:** root checkout on `main` @ `bf910d3`; closeout
  docs branch `docs/wave23-closeout`; new records
  `AUDIT/WAVE23_FINAL_REPORT.md`, `AUDIT/WAVE23_BLOCKER_REGISTRY.md`; updated
  `CURRENT_STATE.md`, `CURRENT_STATE_REPORT.md`, `INTEGRATION_STATE.md`,
  `AGENT_TASK_REGISTRY.md` (W23-01..W23-11), `ENGINEERING_DECISIONS.md`
  (ADR-W23-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md`,
  `SESSION_CONTINUITY.md`, `CHANGELOG.md`; handoff updated atomically with
  backup. No tag, release, publication, force-push, secret exposure or test
  disabling.

## Wave 23 independent review follow-up (2026-12-27, `main@9b4dc92`)

- **Baseline:** closeout PR #63 merged `main` at `9b4dc92`; CI
  `52083753592` 11/11 and Arabic `52083753584` PASS on that HEAD. Independent
  reviewer `opencode/nemotron-3.5-super-vl-free` (free; child session
  `ses_d49150d6cffezhXr15VSSvp8i7`) reviewed the Wave 23 diff, theme/RTL,
  locale parity (675/675), skills + lockfile (5), seven 380 px panels,
  screenshot/media metadata, README links/badges and limitations:
  `APPROVE_WITH_FIXES` (no Critical/Major/Minor; one Nit: README ASR
  citation pointed at `AUDIT/BENCHMARK_RESULTS.md` instead of
  `AUDIT/ASR_BENCHMARKS.md` / `AUDIT/ASR_ENGINE_EVALUATION.md`).
- **Fix:** branch `docs/wave23-independent-review` — README citation
  corrected; same reviewer re-read the lines and targets and returned
  `APPROVE`; new `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`; D-106 logged FIXED;
  ADR-W23-08; W23-12/W23-13; paired continuity records and handoff updated.
  No production code/Cargo/assets/skills/workflows changed. 33 README
  relative links valid; `git diff --check` clean.
- **Flaky test exposed on PR #64 head `8dfe13e`:** CI `52097563862` failed
  `media-ocr` — `media::tests::the_playback_transport_feeds_decoded_audio_to_its_sink`
  asserted `sink.written_count() > 0` after `player.stop()`; stop
  asynchronously resets sinks (`EngineCommand::Stop` → `reset_sinks()` →
  `FakeAudioSink::reset()` → `clear()`), so the assertion raced the reset.
  Logged D-107 and error memory `59faf7aa-…` (`test-race`, total 446 after
  the runner-capacity entry `7598e3aa-…` for Release dry run `52090955512`).
  Test-only fix in `apps/desktop/src/media.rs` (ADR-W23-09, W23-14): nonzero
  written samples before stop, then `wait_for(|| sink.written_count() == 0)`
  after stop; local test passed 10/10 consecutive direct runs and the
  desktop crate suite passed; no production code changed.
- **Limitation:** reviewer had no image input and could not open the PNGs;
  visual approval rests on capture method, hashes/dimensions, CI artifact and
  source. Coordinator OCR (`tesseract` 5, eng+ara) of four screenshots
  confirmed real UI text and RTL row order as supplementary evidence.
- **Hosted:** branch PR checks and final `main` runs (CI, Arabic,
  Security, Fuzz, tagless Release dry run) recorded in the handoff and final
  report; no tag, release, publication, force-push or secret exposure.

## Wave 24 — Desktop typography, panel headers and empty-state polish (2026-12-27, base `main@798a5ec`)

- **Scope and base:** Wave 24 branch `feat/design-polish-wave24` from
  `main@798a5ecb5e4092ed7b1d8b77509e41a771e9a3ef`; all changes uncommitted in
  `/root/Downloads/subtitleedit-rust` during execution. Untracked
  `.opencode/state/`, `@agent-templates`, `SubtitleEdit` untouched.
- **Typography:** eight IBM Plex TTFs + `OFL.txt` under `assets/fonts/`
  registered via `.font(&include_bytes!(...))` in `apps/desktop/src/main.rs`
  with `.default_font(theme::ui_font())`; `theme.rs` exposes
  `ui_font`/`ui_medium_font`/`ui_semibold_font`/`mono_font`.
- **Design tokens/helpers:** `theme.rs` type scale, spacing/control/input
  paddings, `FOCUS_BORDER_WIDTH`, `FORM_LABEL_W`, borderless `empty_state`
  style and four new tests; `app.rs` `panel_header`, `section_title`,
  `empty_state`, `form_label` applied to all seven side panels and media
  subviews; bars tokenized with `rtl_row`; one primary CTA per state;
  `accent_text_style` reserved for completion messages.
- **Evidence tooling:** `scripts/capture_desktop_screenshots.sh` `AI_X`
  967→947 after the new toolbar spacing shifted tab centres; release build
  rebuilt and 11 PNGs recaptured and visually inspected; hashes/bytes in
  `docs/screenshots/README.md`.
- **Failures recorded:** Iced mixed `[int, f32]` padding E0308
  (`32e83c9a-…`), stale `AI_X` wrong-panel capture (`93adabba-…`), clippy
  `assertions_on_constants` in the new theme tests (`2f73b50f-…`, fixed with
  inline `const {}` blocks); DB 449 rows, all SELECT-verified.
- **Local gates:** fmt check PASSED; `git diff --check` clean; desktop tests
  328 passed/0 failed/0 ignored; clippy desktop `--all-targets -- -D warnings`
  exit 0; workspace tests 68 result lines, 2895 passed/0 failed/0 ignored;
  locale 675/675 identical keys; 39 relative links valid; release build
  succeeded.
- **Docs/records:** `AUDIT/WAVE24_DESIGN_POLISH.md`, ADR-W24-01..03 in
  `ENGINEERING_DECISIONS.md`, `CHANGELOG.md`, `docs/design/DESIGN_SYSTEM.md`,
  `docs/USER_GUIDE.md`, paired continuity files.
- **Pending at record time:** independent review child session
  `ses_d484c1ea8ffewGeDo7Jpcmkqlt`; commit/push/PR and hosted workflow matrix
  on final HEAD; owner-gated D-033/D-019 unchanged.

## Wave 24 post-merge hosted verification (2026-12-27, `main@e661374`)

- **State:** `main` = `origin/main` = `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953`
  (PR #65 merge), clean except protected untracked paths; no open PRs.
- **Runs on `main@e661374`:** CI `52127747553` attempt 2 `PASSED` 11/11
  (attempt 1 cancelled `macos` before runner acquisition; rerun
  `15:36:46–15:44:27Z` success); Arabic benchmark `52127747500` `PASSED`
  (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372`); Security `52132544633` `PASSED` 5/5; Fuzz
  `52132553207` `PASSED`; tagless Release dry run `52132561500` attempt 2
  `PASSED` 6/6 (attempt 1 `aarch64-apple-darwin` cancelled after 15 min
  queued — rerun passed; `Attest build provenance` / `Publish GitHub
  release` `SKIPPED` by design).
- **Artifact validation:** recorded in `AUDIT/WAVE24_MAIN_CI_VERIFICATION.md`.
- **Blockers:** unchanged from `AUDIT/WAVE24_DESIGN_POLISH.md` §7.
