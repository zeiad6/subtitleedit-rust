# Technical Debt Register — ZeidexSoft Subtitle Edit (Rust)

Snapshot 2026-12-14 on branch `engineering/wave5-ocr-timeline`, Wave 5 head
`bfe260c` with docs at `cfae46c`; the Wave 6 code is `3878499` with the
cancellation-test fix at `7c769d8`, and its docs are in the commit that contains
this page. Every row names the defect number in
`AUDIT/DEFECT_REGISTER.md` where one exists, the measured evidence, and the
cost of leaving it. Debt is ranked by what it blocks, not by line count.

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

## 1. Format coverage debt — 337 of 429 identifiers

| Item | Severity | Measured state | Cost | Exit |
|---|---|---|---|---|
| Unported C# handlers | BLOCKER | 94 registrations cover 92 distinct C# identifiers; 337 of the 429 have no reader (Wave 11, `45dcf76`; 90 writable, 4 read-only). Counts are generated from `AUDIT/FORMAT_CAPABILITY_MATRIX.json` (the anti-drift test `the_committed_matrix_matches_the_registries` fails if a published count drifts). The live per-identifier priority column is `AUDIT/FEATURE_PARITY.md` | Files the original opens are refused or forced to plain text | A reader with a detection and round-trip test per family |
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
| D-018 no playback engine | HIGH | waveform, still frame, timeline and burn-in only | a user cannot watch the video inside the editor | a playback path that never blocks the render thread |
| D-018 no audio output | HIGH | `audio-engine` decodes peaks only | no listening to the source or to TTS | an output sink per platform |
| D-017 no word-level alignment or keyframe sweep | LOW | cue-midpoint sampling now reads up to 500 eligible cues in document order and replaces their text (`ocr_embedded_subtitles`, real burn/read-back test); constant-offset audio sync now suggests one shift with coverage and a uniqueness margin and applies it in one undo step, and a two-point linear drift correction (`detect_drift` / `analyze_drift_waveform`) suggests an undoable per-cue interpolation only when both halves have a clear peak and beat the constant shift by 2% (`detect_sync_offset`, real WAV tests); the panel inserts image text at an entered start and never assigns times from a picture | keyframe OCR that discovers new cues still needs manual timing; word timings need a real aligner and the drift model is linear; ASR/TTS remain the larger part of D-017; the sync and drift scores count cue time on any speech, so a short loud block that matches the cue spans can outscore the real dialogue and no guard can tell the content apart | detect subtitle keyframes and propose times, then diff text; add a licensed forced aligner |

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
| No benchmarks | MEDIUM | W10 NOT STARTED | scroll latency and parse throughput are unmeasured | Criterion benches in `benches/` |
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