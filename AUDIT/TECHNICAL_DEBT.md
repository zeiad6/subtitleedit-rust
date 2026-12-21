# Technical Debt Register — ZeidexSoft Subtitle Edit (Rust)

Snapshot 2026-12-14 on branch `engineering/wave5-ocr-timeline`, Wave 5 head
`bfe260c` with docs at `cfae46c`; the Wave 6 code is `3878499` with the
cancellation-test fix at `7c769d8`, and its docs are in the commit that contains
this page. Every row names the defect number in
`AUDIT/DEFECT_REGISTER.md` where one exists, the measured evidence, and the
cost of leaving it. Debt is ranked by what it blocks, not by line count.

**Wave 14/15 update (2026-12-20).** `engineering/wave12-integration` at code
head `afaf8fa` passes the local workspace gate: 319 registrations (299 text, 20
binary), 282 writable, 37 read-only, covering 317 distinct C# identifiers of
429 (112 remain); 2394 tests (strict media-ocr-equivalent 2319;
`subtitle-formats` 1442; desktop 268; CLI 39), fmt/clippy/rustdoc clean,
`cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
gitleaks 389 commits / 10.33 MB no leaks. Wave 14/15 add 167 registrations in
21 new modules, playback transport (`0f515f0`), accessibility helpers
(`10812e2`, `4ee1fd3`), engine sort criteria (`81a4f7e`), gated OCR/TTS
invoker paths and workspace pipelines (`fb3e58f`), the ASR workflow stage
(`50e8c6d`) and the desktop speech panel (`b616a86`). Pack D (14 formats) was
rejected and not merged. Pushed as draft PR #43 at `c3cc6a6` (CI `50628542062`
13/13); `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green.

**Wave 17 update (2026-12-21).** `engineering/wave12-integration` adds named
formats A (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`,
`CaptionAssistant` and read-only `CaptionsInc`, `134685f` cherry-picked as
`7c07022`), named batch B (`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`,
`Fte`, `342832e` integrated as `99c9967`), the read-only binary CANVASs
SSTG1 (`jet_database.rs`, `canvass_sstg1.rs`, `ac20bfd` cherry-picked as
`0aedd82`), the read-only Blu-ray TextST reader (`textst.rs`, `7976d18`) and
Unknown 37–47 (`unknown_subtitle_batch_u1.rs`, `4b2b55c`).
The capability matrix measures **411 registrations (387 text, 24
binary), 365 writable, 46 read-only**, covering **411 distinct C# identifiers
of 429 (18 remain; no duplicate identifiers)**. No merge to `main`, no tag.

**Wave 16 update (2026-12-20/21).** `engineering/wave12-integration` adds
E3b (`2db9e12`), U2 (`702fb71`), U6 and U5 (`aaca1eb`), the SAMI YouTube and
matrix reconciliation (`2755b17`, docs at `aee9465`), M2 (`4d6a29a`, merge
`93bccab`), U3 (`3700ba8`, merge `bfe83af`), U4 (`1f37c73`, merge `37b38f5`)
and Belle Nuit (`fe2fd3c`, merge `2726d81`). The capability matrix measures
**387 registrations (364 text, 23 binary), 346 writable, 41 read-only**,
covering **387 distinct C# identifiers of 429 (42 remain; no duplicate
identifiers)**. Hosted CI `50709610755` at `aee9465` and `50722051548` at
`5a98c00` are 13/13 green; the reconciliation gate at `2755b17` was 2500
passed / 0 failed and the M2 gate was 2522 passed / 0 failed. Wave 16 M2 adds
11 handlers in `misc_formats_m2.rs`, U3 adds `Unknown 59`–`Unknown 69` in
`unknown_subtitle_batch_u3.rs`, U4 adds `Unknown 70`–`Unknown 80` in
`unknown_subtitle_batch_u4.rs`, and Belle Nuit adds
`BelleNuitSubtitler` (`.stp`) in `belle_nuit.rs`, with the C# divergences
recorded in each module header. No merge to `main`, no tag.

**Wave 13 update (2026-12-19).** `engineering/wave12-integration` at code head
`6db464c` passes the local workspace gate: 152 registrations (139 text, 13
binary), 144 writable, 8 read-only, covering 150 distinct C# identifiers of 429
(279 remain); 1890 tests (strict media-ocr-equivalent 1816; `subtitle-formats`
1033; desktop 233; CLI 39), fmt/clippy/rustdoc clean, `cargo audit` exit 0
with 2 allowed warnings, `cargo deny check` exit 0, gitleaks 352 commits /
8.44 MB no leaks. Wave 13 adds SCC roll-up caption loading, EBU STL
header-only detection rejection, the AWS Transcribe JSON and CCExtractor Timed
Transcript formats, playback RGBA frame streaming, and CLI `edit`/`repair`
with a repeatable benchmark harness. Pushed as draft PR #43; hosted runs at
`6db464c` are recorded in `CURRENT_STATE.md`.

**Wave 12 update (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
merges 24 local branches and passes the local workspace gate: 150 registrations
(137 text, 13 binary), 142 writable, 8 read-only, covering 148 distinct C#
identifiers of 429 (281 remain); 1847 tests (strict media-ocr-equivalent 1773;
`subtitle-formats` 1016), fmt/clippy/rustdoc clean, `cargo audit` exit 0 with 2
allowed warnings, `cargo deny check` exit 0, gitleaks 343 commits / 8.23 MB no
leaks. Wave 12 adds 56 registrations in 21 modules, the desktop batch converter
and preferences fields, RTL layout wiring, a bounded keyframe sweep, CLI
benchmark measurements and `docs/USER_GUIDE.md`. The branch is local and not
pushed; no hosted run exists for Wave 12.

**Wave 11 update (2026-12-19).** `engineering/wave11-integration` at `45dcf76`
passes the local workspace gate: 94 registrations (87 text, 7 binary), 90
writable, 4 read-only, covering 92 distinct C# identifiers of 429 (337 remain);
1484 tests (strict media-ocr-equivalent 1410), fmt/clippy/rustdoc clean,
`cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
gitleaks 308 commits / 7.07 MB no leaks. The branch is local and not pushed;
draft PR #42 is the separate playback slice at `62761e4`.

Severity: **BLOCKER** (stops a roadmap phase), **HIGH** (a documented feature
that does not work), **MEDIUM** (a limit a user can hit), **LOW** (quality
cost).

## 1. Format coverage debt — 112 of 429 identifiers

| Item | Severity | Measured state | Cost | Exit |
|---|---|---|---|---|
| Unported C# handlers | BLOCKER | 319 registrations cover 317 distinct C# identifiers; 112 of the 429 have no reader (Wave 14/15, `afaf8fa`; 282 writable, 37 read-only). Wave 14/15 add 167 registrations in 21 modules, playback transport, accessibility helpers, engine sort criteria, gated OCR/TTS invoker paths, the ASR workflow stage and the desktop speech panel; pack D was rejected. Counts are generated from `AUDIT/FORMAT_CAPABILITY_MATRIX.json` (the anti-drift test `the_committed_matrix_matches_the_registries` fails if a published count drifts). The live per-identifier priority column is `AUDIT/FEATURE_PARITY.md` | Files the original opens are refused or forced to plain text | A reader with a detection and round-trip test per family |
| One module per family, one identifier each | LOW | `timed_text_drafts.rs` covers 2, `adobe_encore.rs` covers 6 | None; it is the intended shape | — |

The ported families and their documented limits are listed in
`AUDIT/FEATURE_PARITY.md` and `AUDIT/IMPLEMENTATION_STATUS.md`; the limits are
deliberate, not accidental, and each names the C# behaviour it does not
reproduce.

## 2. Engine and validation debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| D-053 spacing compared in document order | **CLOSED** at `023dd5f` | the spacing walk is now a stable sort by start time; before it the check compared neighbouring paragraphs in file order, so an out-of-order document reported the overlap its file order would give rather than the one a viewer sees | — | — |
| D-053 minimum gap defaults to 0 ms | **CLOSED** at `023dd5f` | `min_gap_ms` is now 24.0, the C# `GeneralSettings.MinimumMillisecondsBetweenLines` default, which also enables the short-gap repair by default | — | — |
| D-053 render cost unmeasured | LOW | the checks run on every desktop render with no benchmark | a large document may lag | a Criterion measurement (W10) |
| D-054 unmeasured render cost of the checks | LOW | no benchmark exists | the panel may lag on very large documents | a Criterion measurement (W10) |
| No rule enable/disable list | LOW | thresholds are editable, rules are not switchable | a user cannot silence one rule | a persisted rule set |

## 3. Media debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| D-018 no playback engine | HIGH | waveform, still frame, timeline, bounded keyframe sweep, burn-in and RGBA frame streaming (`decode_frame_stream`, `406eac3`), but no desktop play path | a user cannot watch the video inside the editor | a playback path that never blocks the render thread |
| D-018 no audio output | HIGH | `audio-engine` decodes peaks only | no listening to the source or to TTS | an output sink per platform |
| D-017 no word-level alignment; ASR/TTS runtimes absent | LOW | cue-midpoint sampling reads up to 500 eligible cues in document order and replaces their text (`ocr_embedded_subtitles`, real burn/read-back test); constant-offset audio sync suggests one shift with coverage and a uniqueness margin and applies it in one undo step, and a two-point linear drift correction (`detect_drift` / `analyze_drift_waveform`) suggests an undoable per-cue interpolation only when both halves have a clear peak and beat the constant shift by 2% (`detect_sync_offset`, real WAV tests); Wave 12 at `e22c2eb` adds a bounded keyframe sweep (`sweep_keyframe_times`, `SweepBounds`, `MAX_SWEEP_PROPOSALS = 500`) whose desktop Accept inserts empty-text cue starts as one undo step and extracts no frame; the panel inserts image text at an entered start and never assigns times from a picture | word timings need a real aligner and the drift model is linear; ASR/TTS remain the larger part of D-017; the sweep proposes empty cues without OCR text; the sync and drift scores count cue time on any speech, so a short loud block that matches the cue spans can outscore the real dialogue and no guard can tell the content apart | add a licensed forced aligner and real ASR/TTS runtimes; optionally associate frame text with accepted sweep proposals |

## 4. AI runtime debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| No local ASR runtime adapter | BLOCKER for Phase 5 | profiles are configuration | Arabic ASR cannot run | a licensed runtime and model (W4) |
| No local TTS runtime adapter | BLOCKER for Phase 5 | same | no speech synthesis | a licensed engine (W7) |
| One translation provider | MEDIUM | the OpenAI-compatible adapter only | no Riva/Argos/local translation | a second adapter through the same gate |
| No live-provider test | MEDIUM | loopback tests only | TLS and redirect behaviour on real endpoints untested | a protected hosted job with a throwaway key |

## 5. Platform, packaging and CI debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| No installers or signing | HIGH | portable archives only | a user cannot install the product | per-platform packaging toolchains and certificates |
| Tag-gated publication never ran | MEDIUM | 13.5 NOT VERIFIED | no SHA256SUMS or attestation exists | a tagged dispatch |
| Benchmarks limited to CLI | LOW | Wave 12 adds `scripts/benchmark_cli.py` and `AUDIT/BENCHMARK_RESULTS.md` with measured debug CLI `info`/`convert` runs at 100/1,000/10,000 cues (5 runs each) on `37675b2`; no Criterion benches, desktop timing, release profile or CI regression threshold | scroll latency and release-profile throughput are unmeasured | Criterion benches in `benches/` and a CI threshold |
| Windows/macOS runtime unmeasured | MEDIUM | hosted runners cannot show a window | the shell may be broken on those platforms without evidence | a platform smoke test |
| SonarCloud external check red | LOW | cancelled check run; issues API reports 0 open | a gate nobody can read | a dashboard token, or removal of the check |
| Whole-repository independent review not obtained | MEDIUM | the named security boundaries were re-reviewed CLEAN on 2026-12-14; two earlier full attempts returned no report | no second opinion on the whole architecture | a reviewer with quota re-reads the repository |

## 6. Dependency debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| `ttf-parser 0.25.1` unmaintained | LOW | RUSTSEC-2026-0192, no fixed release | reaches the icon rasteriser only | an upstream fix or a vendored fork |
| `lru 0.16.4` unsound `pop` | LOW | RUSTSEC-2026-0253; only reachable through the optional `iced_wgpu`/`cryoglyph` branch this workspace does not enable; `cargo tree -i lru` prints nothing | none today | D-055: patched `cryoglyph` for `lru >= 0.18` |
| 447 locked packages | LOW | `Cargo.lock` | supply-chain surface | cargo-deny bans already gate additions |

## 7. Documentation debt

| Item | Severity | Evidence | Cost | Exit |
|---|---|---|---|---|
| Two audit nomenclatures | LOW | this repository has both `AUDIT/CURRENT_STATE.md` (run record) and `AUDIT/CURRENT_STATE_REPORT.md` (coordinator snapshot) | a reader may not know which to trust | keep both; this report cites the other by name and neither repeats the other's tables |
| Historical plans retained | LOW | `IMPLEMENTATION_PLAN.md`, `MIGRATION_PLAN.md` describe the original tree | a reader may take them as current | each is labelled historical in place, and this register says so |