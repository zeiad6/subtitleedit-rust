Agent Task Registry — ZeidexSoft Subtitle Edit

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED,
SUPERSEDED.

> **Later wave.** Wave 7 (2026-12-15) is at `b1804f1` with **1011 tests**, 56
> format families covering 68 of the 429 identifiers and draft PR #12 pushed.
> See `CURRENT_STATE.md` and `AGENT_EXECUTION_LOG.md`. The snapshot and tables
> below are the wave-6 record and are not rewritten.
>
> **Wave 10 (2026-12-18).** DVB Teletext lands at `891d480`: 76 registrations
> (69 text, 7 binary), 72 writable, 4 read-only, 74 of 429 identifiers (355
> remain). Desktop localization W10-02 is merged into
> `engineering/wave10-teletext-l10n` at `0b2ce33` (from `7a07ba2`, 478 IDs per
> language, 49 new) and passes the local workspace gate after `221d2f7`
> (1375 tests; strict media-ocr-equivalent 1301; audit/deny exit 0; gitleaks
> no leaks). Pushed as draft PR #35; hosted CI `50382251883` 12/12, Security
> `50382444113` 5/5, Fuzz `50382457550` and Release dry run `50382473724`
> (after one cancelled-runner rerun) are green at `0eacbcc`.
>
> **Wave 11 (2026-12-19).** `engineering/wave11-integration` at `45dcf76`
> merges chapter text formats (`75371c6` / merge `9dbcd12`), Sony DVD Architect
> variants (`f5b45b0` / merge `df5e89a`) and CSV/TSV (`76abfc0` / merge
> `45dcf76`): 94 registrations (87 text, 7 binary), 90 writable, 4 read-only,
> covering 92 distinct C# identifiers of 429 (337 remain). The local workspace
> gate passes (1484 tests; strict media-ocr-equivalent 1410; fmt/clippy/rustdoc
> clean; audit/deny exit 0; gitleaks 308 commits / 7.07 MB no leaks). The
> branch is local and not pushed; draft PR #42 is the separate playback slice
> at `62761e4`.
>
> **Wave 12 (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
> merges 24 local branches: **56 registrations in 21 modules** (317 module
> tests), the desktop batch converter and preferences fields, RTL layout wiring
> with 537 message IDs per language, a bounded keyframe sweep, measured CLI
> benchmarks and `docs/USER_GUIDE.md`. The capability matrix measures 150
> registrations (137 text, 13 binary), 142 writable, 8 read-only, covering 148
> distinct C# identifiers of 429 (281 remain). The local workspace gate passes
> (1847 tests; strict media-ocr-equivalent 1773; `subtitle-formats` 1016;
> fmt/clippy/rustdoc clean; audit/deny exit 0; gitleaks 343 commits / 8.23 MB
> no leaks). The branch is local and not pushed; no hosted run exists for
> Wave 12.
>
> **Wave 14/15 (2026-12-20).** `engineering/wave12-integration` continues from
> `6db464c` through 60 commits to code head `afaf8fa`: Wave 13b format batches
> (JSON family, heavy, XML/image, unknown, transcript), Wave 14 line-oriented
> text formats, playback transport (`0f515f0`), accessibility helpers
> (`10812e2`, `4ee1fd3`), engine sort criteria (`81a4f7e`), gated OCR/TTS
> invoker paths and workspace pipelines (`fb3e58f`), Wave 15 format packs A, B,
> C and E2 (`afaf8fa`, `8d8c8d8`, `926013a`, `3a50ef8`), an ASR workflow stage
> (`50e8c6d`) and the desktop speech panel (`b616a86`). Pack D (14 formats) was
> rejected and not merged. The capability matrix at `afaf8fa` measures **319
> registrations (299 text, 20 binary), 282 writable, 37 read-only**, covering
> **317 distinct C# identifiers of 429 (112 remain)**. Local gate at `afaf8fa`:
> **2394 tests** (strict media-ocr-equivalent 2319; `subtitle-formats` 1442;
> desktop 268; CLI 39), fmt/clippy/rustdoc clean, `cargo audit` exit 0 with 2
> allowed warnings, `cargo deny check` exit 0, gitleaks 389 commits / 10.33 MB
> no leaks. Pushed as draft PR #43 at `c3cc6a6` (CI `50628542062` 13/13);
> `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green.
>
> **Wave 13 (2026-12-19).** `engineering/wave12-integration` continues from
> `e22c2eb` to code head `6db464c` (Wave 12 docs reconcile `8f2b33f`, HTTPS
> range test `7a8cb5d`, then four merges and three integration commits
> `62ea45e`, `f8e6237` and `6db464c`): playback
> RGBA frame streaming (`406eac3`, merged `4e51b02`), CLI `edit`/`repair`
> commands and repeatable benchmark harness (`3e3d922`, merged `afb379f`), SCC
> roll-up caption loading and EBU STL header-only detection rejection
> (`9c90160`, merged `0a738bf`), and AWS Transcribe JSON plus CCExtractor Timed
> Transcript formats (`9408a3f`, merged `2723808`). The capability matrix at
> `62ea45e` measures **152 registrations (139 text, 13 binary), 144 writable,
> 8 read-only**, covering **150 distinct C# identifiers of 429 (279 remain)**.
> Local gate at `6db464c`: **1890 tests** (strict media-ocr-equivalent 1816;
> `subtitle-formats` 1033; desktop 233; CLI 39), fmt/clippy/rustdoc clean,
> `cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
> gitleaks 352 commits / 8.44 MB no leaks. Pushed as draft PR #43; hosted runs
> at `6db464c` are recorded in `CURRENT_STATE.md` and the execution log.

Owners are the mission's model assignments where a specialist is available, and
MAIN (the integration agent) otherwise. Every state below was verified by
reading the code or running a command, not by reading a report.

Snapshot 2026-12-14 UTC: branch `engineering/wave5-ocr-timeline` (base
`3748444`), Wave 5 head `bfe260c` with docs at `cfae46c`. The Wave 6 code is
`3878499` (sync) plus `7c769d8` (cancellation-test helpers), with docs in the
commit that contains this page; **994 tests** passing locally, re-measured with
0 failed and 0 ignored over 62 result lines. Nothing is pushed. The hosted runs
named below belong to `78794eb` and earlier heads; no run exists at this head.
The previous green set is CI
`49146658591`, Security `49146697196`, Fuzz `49146706987` and Release
`49146713304` at `6dcf5de`. The
`cd19f99` set failed in the desktop release build (D-057), fixed at `6dcf5de`.

## Corrections to the earlier registry

| Earlier claim | Corrected state |
|---|---|
| Tests | **994 tests** registered and passing; summed from 62 result lines |
| Formats | **55 format families** covering 67 of the 429 C# identifiers; 66 CLI registrations (62 text, 4 binary) |
| `apps/desktop` is a 43-line stub | **11,962 lines** across eleven files; a working editor shell with drag-and-drop, media, OCR, AI translation and preferences panels, recent files, autosave recovery, configurable shortcuts, hard-subtitle export and a timing/text checks panel with editable validation rules and a one-step repair action; 176 tests |
| W1b invoker fix NOT_STARTED | **COMPLETED** in `20ddc0b` and `3fc0851`; the adapter is bound to the approval and cannot be constructed directly |
| W8 branding NOT_STARTED | **COMPLETED**; `assets/branding/` has sources, exports, raw icon and guide |
| Remote CI green implies current branch green | The `ff7d84c` run is history; CI for `a5a0694` is recorded once complete, and `0a9bfe2` is green |
| Kimi completed the architecture review | **Not obtained**; Kimi was unavailable and the delegated review exhausted its quota. No independent pass is claimed |
| Google Lens leak is in this repository's history | **Scope corrected**: the credential is in the upstream C# history and the ignored local `src/` tree; `gitleaks git --log-opts=HEAD` and a tracked-tree export scan are clean, while all-ref and working-directory scans only find the upstream refs and checkout (D-015) |

## Completed and verified

| # | Task | Owner | State | Evidence |
|---|---|---|---|---|
| 0.1 | Repository baseline verification | MAIN | COMPLETED | 28 members, 572 tests, 25 format families, desktop shell with a media panel; see `CURRENT_STATE.md` |
| 0.2 | UI framework evaluation | Agent 06 → MAIN | COMPLETED | `UI_FRAMEWORK_EVALUATION.md`; egui + iced measured, Slint blocked |
| 0.3 | UI framework selection | MAIN (Kimi unavailable) | COMPLETED | `UI_FRAMEWORK_DECISION.md`: iced, on measured numbers; independent review blocked |
| 5.1 | Provider traits, gate, invoker, router | MAIN | COMPLETED | `ee6d7e3`–`4e9e7df`, 42 tests |
| 5.2 | Provider migration mappings | MAIN | COMPLETED | 32 translation entries, 35 STT identifiers |
| 5.3 | Model store + download + HTTP Range | MAIN | COMPLETED | digest-verified; durable index, stall timeout, per-chunk flush |
| 5.4 | First real adapter (OpenAI-compatible) | MAIN | COMPLETED | loopback tests; TLS/redirect/size/UTF-8 hardening |
| 5.5 | FAST/BALANCED/MAXIMUM profiles | MAIN | COMPLETED | `41616a5`, 7 tests |
| F | Architecture review and fixes | MAIN (Kimi unavailable) | COMPLETED for local review | 8 defects fixed at `cbcf1a1`; independent pass blocked |
| W1 | Desktop shell on iced | MAIN | COMPLETED (shell) | opens a 1,000-row Arabic SRT headless; screenshot and hosted CI desktop job |
| W1b | Bind the adapter to the approval | MAIN | COMPLETED | `20ddc0b`, `3fc0851`; 9 invoker tests |
| W2a | Document edit operations | MAIN | COMPLETED | insert/delete/split/merge/undo/redo; 24 desktop tests |
| W2b | Search, replace and timing | MAIN | COMPLETED | find-next, replace one/all, exact timing, per-row and whole-document shifts |
| W2c | Timing and text validation | MAIN | COMPLETED, limited | `0739b91`, `09d406d` and `ff7d84c`; the later validation wave adds all eleven C# counters, strict threshold preferences, live rules and ASSA-only brace comments, with 49 engine tests. `c50d4ab` and `fdf512c` add the repairs the C# fix rules describe. `023dd5f` closes D-053's two parity items: spacing and its repair walk a stable sort by start time, and the minimum gap defaults to the C# profile's 24 ms; 51 engine tests. The render cost is unmeasured and no fixer reorders the document |
| W3a | Eight P0 formats | Agent 03 → MAIN | COMPLETED | SRT, VTT, ASS/SSA, SBV, MicroDVD, MPlayer2, TMPlayer, LRC; 55 unit + 7 parity tests |
| W3b | Four more formats and legacy encodings | MAIN | COMPLETED | SAMI, TTML 1.0, RealText, SubViewer 2.0; windows-1251/1256 detection |
| W3c | EBU-TT-D distribution profile | MAIN | COMPLETED | `45ca6d6`; referential/inline styles, regions, language inheritance, C#-compatible detection; 11 module tests + the original `EbuTtDTest` sample, 104 unit + 10 parity tests in the crate |
| W3d | Avid STL binary path | MAIN | COMPLETED | `851aeed`; 11 module tests, a binary-registry test and a desktop byte-path test; CI `49076318065`, Security `49076326194`, Fuzz `49076328565` and Release `49076331172` green |
| W3e | Scenarist Closed Captions | MAIN | COMPLETED in code | `174372a`; 14 module tests and a desktop Save-As round trip; CI `49078111808`, Fuzz `49078122366`, Release `49078124977` and Security `49078119911` green; roll-up/styling/drop-frame limits documented |
| W3f | EBU STL binary format | MAIN | COMPLETED in code | `e9ff353`, with writer corrections at `40532a3` and `159842a` and a comment-only limit classification at `32cc053`; GSI/TTI header-preserving reader/writer, ISO 6937 accents, four ISO 8859 tables, teletext colours and open-subtitle tags, TTI splitting and frame conversion; 27 module tests, a registry assertion and a desktop shared-`.stl` round trip; limits in D-047 |
| W3g | Adobe Encore family | MAIN | COMPLETED in code | `2197c00`; one module for the six C# identifiers, 23.976 fps frame clock with writer carry, all six line layouts, detection exclusions, `@Italic@` restoration; 17 module tests and a desktop shared-`.txt` round trip; limits in D-048 |
| W8 | Brand identity and logo | MAIN | COMPLETED | `assets/branding/`; window icon embedded |
| 9.1 | CI-06 security gates | Agent 09 | COMPLETED | gitleaks, audit, deny, CodeQL and SBOM green in `49136663258` on `e11e96b`, in `49128049884` on `ff7d84c`, and again in `49058762052` and `49061749269`; local cargo-deny also passes |
| 12.1 | Transport hardening | MAIN | COMPLETED | rustls, no redirects, body/SSE caps, incremental UTF-8 |
| 12.2 | Store and downloader hardening | MAIN | COMPLETED | durable index, atomic writes, bounded channel, stall timeout |
| 12.3 | Save/format identity defects | MAIN | COMPLETED | Save-As by extension; shared-extension identity; MPlayer2 detection |
| 12.4 | Downloader progress/file consistency | MAIN | COMPLETED | `e67232d`; failed hosted CI before the fix, then green in `49058734977` and `49061539958` |
| 12.5 | Fuzz smoke must fail on a finding and build on nightly | MAIN | COMPLETED | `1978dae` removed the swallowed failure; `cfb745a` bounds the run with libFuzzer; `9e442b7` forces nightly with `RUSTUP_TOOLCHAIN`. Fuzz `49062619778` built and ran the target, exposing D-037; `49085718211` passes both targets at 100,000 runs each, with `49083177610` and `49082314322` as earlier proof |
| 12.6 | Fuzz property must match the documented display range | MAIN | COMPLETED | `1add578`; the round-trip is asserted only in `0..=MAX_TIME_CODE_TOTAL_MILLIS`, with a core boundary test. Fuzz `49074302261` passed both targets |
| 13.1 | Branch CI on `engineering/completion-wave-2` | MAIN | COMPLETED | CI `49141628291` at `0a9bfe2`, 11/11 jobs; `49139879293` on `811a75e`, `49136578242` on `e11e96b`, `49128017078` on `ff7d84c` and earlier heads were earlier proof |
| 13.2 | Release packaging dry run | MAIN | COMPLETED | Release `49141670561` at `0a9bfe2`; four targets, both binaries and 28 SBOMs. `49139968959`, `49136674811`, `49128087404` and earlier runs are earlier proof |
| 13.3 | Docs reconciliation | MAIN | COMPLETED | README, status, plan, registry, current state and defect register updated to 621 tests / 25 families / 7,163 desktop lines |
| 13.9 | Media, OCR and format wave | MAIN | COMPLETED in code | `293b3b4` media engines and panel, `bf56007` real Tesseract adapter, `9672464` Scenarist/Sony DVD Architect/Timed Text drafts; `e11e96b` evidence docs. Local gates pass, CI `49136578242` is 11/11, Security `49136663258` is 5/5, Fuzz `49136669136` and Release `49136674811` pass |
| 13.10 | Batch CLI converter and inspector | MAIN | COMPLETED in code | `347c765`; `convert`, `info` and expanded `formats` over the same registries as the desktop, including binary STL; 16 tests. Local seven gates pass at the head; hosted runs recorded when complete |
| 13.11 | Desktop OCR surface | MAIN | COMPLETED, limited | `b42db98`; image picker, Tesseract language, background run, bounded preview, one undoable timed cue per line and selected-cue replacement; 13 tests including a real Tesseract run. No video-frame sampling (D-017) |
| 13.12 | Drag-and-drop, burn-in and preferences | MAIN | COMPLETED, limited | `ee4586d` routes dropped subtitles, images and media by extension and exports a hard-subtitled copy through ffmpeg's `subtitles` filter in a private workspace; `a5a0694` persists the theme, autosave interval and seven validated shortcuts. Twenty tests, including a real dropped-document open, a real burn with rendered-text pixels and preference save/refusal/reset |
| W5 | Media engines and panel | Agent 06 → MAIN | COMPLETED, limited | `293b3b4`; ffmpeg waveform, ffprobe metadata, RGBA still, cue timeline and seek; `ee4586d` adds hard-subtitle export. No playback or audio output (D-018) |
| W5b | Local OCR runtime | Agent 05 | COMPLETED, limited | `bf56007` engine, `b42db98` desktop panel; real Tesseract CLI over stdin, TSV parsing, caps and timeout, then timed cue insertion or cue replacement. No video-frame sampling or automatic sync (D-017) |
| 13.6 | Avid STL and SCC documentation | MAIN | COMPLETED | README, changelog, parity matrix, progress, status, CI record and this registry describe the binary path and pop-on limits at `174372a` |
| 13.7 | EBU STL documentation | MAIN | COMPLETED | README, changelog, parity matrix, progress, status, CI record and this registry describe the EBU STL layout, character tables and D-047 limits at `32cc053` |
| 13.8 | Validation documentation | MAIN | COMPLETED | README, changelog, architecture, parity, implementation status, current state, defect register and this registry describe the checks, the desktop panel and the D-053/D-054 limits. The validation commits are `0739b91` and `09d406d`; `ff7d84c` fixes literal brace handling |
| 14.1 | Complexity refactor for SonarCloud | MAIN | COMPLETED in code | `c43e74e` and `4b18d7e`; tests pass; external gate not green (see below) |
| 14.3 | Validation parity and visible thresholds | MAIN | COMPLETED | All eleven C# `TextLengthCalculator` strategies, C# class-name persistence, strict preference parsing for every threshold, live checks through `validate_with`, and ASSA/SSA format tracking; 22 engine tests and desktop preference/document/live-check tests |
| 14.5 | Validation auto-repair | MAIN | COMPLETED | `c50d4ab` and `fdf512c`; the C# fix rules for negative durations, overlaps, short and long durations, short gaps, empty lines and empty cues over the same rules the checks report, a one-undo-step desktop action, and unfixable findings reported with their reason; 21 engine tests and five desktop tests |
| 14.4 | Router timeout and retry hardening | MAIN | COMPLETED in code | `call_timeout` wraps negotiation and every provider call, timeout maps to `FailureClass::Timeout`, and retry sleeps use `[0.5, 1.5] × retry_backoff` jitter with zero disabling the wait; 3 new router tests |

## In progress / review required

| # | Task | Owner | State | Blocking note |
|---|---|---|---|---|
| 2.1 | Format parity queue | Agent 03 → MAIN | IN PROGRESS | 55 families cover 67 of 429 identifiers; 362 remain, measured from the registry at `514dffb`. This wave added Avid DVD, Avid location markers, Adobe Premiere Markers CSV, Adobe Premiere PrProj XML, spt, sptx, SubUrbia, YouTube chapters, YouTube timed text (srv3) and the two Netflix TTML profiles. Next batch: the Final Cut Pro XML family, which is a batch of its own (D-063) |
| 11.1 | Test-data parity corpus | Agent 11 | BLOCKED | original fixture permission |
| 13.4 | Independent repository review | delegated reviewer | BLOCKED | model quota exhausted; no report produced. **Update 2026-12-13:** `moonshotai/kimi-k3.1-pro` is present in the live NVIDIA catalogue (`AUDIT/MODEL_AVAILABILITY.md`); a third attempt needs an API key, which this environment does not hold |
| 14.2 | SonarCloud external quality check | external | FAILED / UNVERIFIED | check run is `cancelled` with "last analysis has failed"; issues API shows 0 open issues on PR #4; no token to inspect the gate |
| 13.5 | Tag-gated release publication | MAIN | NOT VERIFIED | `release` job is tag-gated and was skipped on both dry runs; no checksum manifest or attestation exists |

## Wave 3 — format parity batch, opened 2026-12-13 at `1786c8a`

Coordination model: three format agents ran in isolated git worktrees under
`/tmp/opencode/`, each owning a disjoint set of **new** module files and a
disjoint set of C# identifiers. MAIN owned `FormatRegistry` ordering, the
registry unit test, the desktop Save-As tests and every merge, so no two agents
edited the same region of `lib.rs`. Each agent shared one `CARGO_TARGET_DIR`,
because 3.7 GB of free disk cannot hold three debug target trees. The worktrees
and their branches are removed now that their work is merged.

What the coordination got wrong, recorded so the next wave does not repeat it:

- an agent that had written a module but not yet declared it looked, from the
  outside, exactly like an agent that had written nothing. The integration read
  one as the other and removed a declaration that was mid-flight (D-064);
- two agents ran for hours on a shared `CARGO_TARGET_DIR` that serialises on a
  lock, so neither could see the other's compile result and each re-ran the same
  dependencies. Separate target directories cost disk this host did not have,
  which is why they were shared, but a per-agent fingerprint would be better;
- the merged branch reached a state where `cargo test` passed while a module was
  declared and absent. The gate that caught it was the cross-registry
  round-trip test, which is now the first thing to run after a merge.

| # | Task | Agent / branch | File scope | C# identifiers | State |
|---|---|---|---|---|---|
| 3.1 | Final Cut Pro XML family | Agent F1 (xmeml) and Agent F2 (FCPXML), `wave4/fcp-xmeml` and `wave4/fcp-fcpxml` | `crates/subtitle-formats/src/fcp_xmeml.rs` and `fcp_fcpxml.rs` (new) | 22: `FinalCutProXml` and its version, gap, name, captions, text, image, test2, XCM and X variants | **COMPLETED** at `1e74397` and integrated in PR #4 (D-063). The earlier attempt on `feature/format-fcp-xml` was empty at `1786c8a`; the C# counts 22 classes, not the 24 an earlier count carried, so the parity matrix counts 22 |
| 3.2 | NLE and web marker formats | Agent 03b, `feature/format-nle-text` (`/tmp/opencode/wt-nle`) | new modules in `crates/subtitle-formats/src/` | 9: `AvidDvd`, `AvidLocationMarkers`, `AdobePremiereMarkersCsv`, `AdobePremierePrProj`, `Spt`, `Sptx`, `SubUrbia`, `YouTubeChapters`, `YouTubeTimedText` | **COMPLETED** at `3812463`; 295 module tests. The integration briefly removed the `youtube_timed_text` declaration before the module arrived, which is D-064, and it is registered again |
| 3.3 | Netflix TTML profiles | Agent 03c, `feature/format-netflix-tt` (`/tmp/opencode/wt-netflix`) | `crates/subtitle-formats/src/netflix_tt.rs` (new) | 2: `NetflixTimedText`, `NetflixImsc11Japanese` | **COMPLETED** at `4421189`; 19 module tests, three follow-up fixes |
| 3.4 | Registry integration, order and identity | MAIN | `crates/subtitle-formats/src/lib.rs`, desktop Save-As tests | — | PENDING on 3.1–3.3 |
| 3.5 | Independent review of the merged batch | a reviewer with quota | read-only | — | BLOCKED on an API key |

Acceptance for 3.1–3.3, per identifier: a detection test, a parse test, a
round-trip test, and a negative test that an unrelated document is not claimed.
A family is counted only when its fixture round-trips — the same rule
`FEATURE_PARITY.md` applies to the 25 families already shipped.

## Not started, with what unblocks each

| # | Task | Owner | Unblocked by |
|---|---|---|---|
| W2d | Media playback and audio output | MAIN | a playback engine that does not block the render thread |
| W4 | Local ASR adapter | Agent 04 | licensed model/runtime download |
| W7 | Translation/TTS execution | Agent 08 | AI panels; 32-entry mapping is ready |
| W9 | Installers and signing | Agent 11 | per-platform toolchains and certificates |
| W10 | Criterion benchmarks | Agent 07 | format/media work to measure |

## Blocked, and why

| # | Task | Blocking cause | Owner action |
|---|---|---|---|
| B1 | GPU validation | no GPU on permitted GitHub runners | authorize a cloud GPU runner |
| B2 | Slint measurement | no C++ toolchain; disk pressure | provide a runner with a toolchain |
| B3 | Scroll-latency measurement | no window manager under Xvfb; synthetic events undelivered | run with a WM or real hardware |
| B4 | Live-provider tests | paid API availability | keep out of PR validation; run in a protected job |
| B5 | Upstream Google Lens credential | rotation is the credential owner's action | upstream owner rotates/revokes; finding not suppressed |
| B6 | Windows/macOS desktop runtime | hosted runners cannot show a window; no interactive session | add a platform-specific smoke test where feasible |
| B7 | Independent review | the 2026-12-14 Nemotron review covers the named security boundaries only; no reviewer with quota has re-read the whole repository | keep the boundaries covered by the recorded review and schedule a whole-repository pass when a reviewer with quota is available |

## Wave 4 — opened 2026-12-13 at `4486299` (after the format batch)

Five agents run in isolated git worktrees off `4486299`, each with its own
`CARGO_TARGET_DIR`, and each owned a disjoint file set: the shared-target
serialization and the declaration-without-file mistakes of wave 3 are the two
lessons this wave is built to avoid. No agent merges or pushes; MAIN integrates.

| # | Task | Owner (model actually used) | Worktree/branch | State |
|---|---|---|---|---|
| W4a | SonarCloud quality fixes: 11 cognitive-complexity findings and 13 style warnings, behavior-preserving | Agent S (`nvidia/minimaxai/minimax-m3.1-flash`) | `wave4-sonar` / `wave4/sonar-quality` | COMPLETED — `0bc2aee`; all 24 annotations answered at the source, 756 tests unchanged as the behavior proof; hosted check not re-run |
| W4b | OS-keyring credential storage behind the existing `CredentialSource` seam (D-058) | Agent K (`nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`) | `wave4-keyring` / `wave4/keyring-credentials` | COMPLETED — `4ed3b67`; 18 cloud-providers tests with a fake store; desktop wiring in `0384d1d` |
| W4c | FCP xmeml XML family: 4 identifiers off `FinalCutProXml.cs` | Agent F1 (`nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`) | `wave4-fcp-xmeml` / `wave4/fcp-xmeml` | COMPLETED with integration corrections — the agent's first draft read an attribute-shaped format no Final Cut Pro file has; the coordinator rewrote the core against the C# and the family is integrated at `1e74397` |
| W4d | FCPXML family: 18 identifiers off `FinalCutProXml15.cs` and its siblings | Agent F2 (`nvidia/minimaxai/minimax-m3.1-flash`) | `wave4-fcp-fcpxml` / `wave4/fcp-fcpxml` | COMPLETED with integration corrections — the 2,451-line draft carried a close-tag search that ended elements at `</parameterid>`, a reverse-order traversal, definitions inside `<text>` and unfaithful caption expectations; fixed at `1e74397` |
| W4e | Independent security review of PR #4's critical boundaries | Agent R (`nvidia/z-ai/glm-5.3-flash`) | read-only, report to the coordinator | COMPLETED — 9 confirmed findings (1 High, 2 Medium, 6 Low), 23 refuted with the defense named; the High and both Mediums are fixed in `0384d1d`, the Lows are D-065–D-069 |
| W4f | Security follow-up: close the review's High and Medium findings | MAIN | — | COMPLETED — `0384d1d`; adapters private to the invoker, https enforced for remote endpoints, offline switch wired, keyring source selectable |
| W4g | Desktop dialog extensions and documentation reconciliation | MAIN | — | COMPLETED — `0c070ac`, `5529535`; registry counts measured (66 registrations, 55 families, 67 of 429 identifiers, 362 remaining, 857 tests) |

| W1a | Privacy gate: separate the disclosure from consent (D-069) | MAIN | — | COMPLETED — `514dffb`; the entry is registered unacknowledged, the acknowledgement persists with provider identity and policy version, and the run is refused before a credential is resolved |
| W1b | Privacy gate: offline keeps local work (D-070) | MAIN | — | COMPLETED — `514dffb`; in-process and verified loopback destinations pass the switch, every remote shape is refused, and the required regression matrix is covered by one gate test and one desktop test |
| W1c | Keyring credential lifecycle (D-071, D-067) | MAIN | — | COMPLETED — `514dffb`; `CredentialStore` trait with an in-memory fake, add/update/retrieve/delete/availability, missing vs unavailable distinguished, no env fallback, blocking read off the executor |
| W1d | Model downloader transfer ceiling (D-065) | Agent A (`nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`) | `fix/model-download-limits` | COMPLETED — integrated into `514dffb`; 8 GiB default ceiling enforced three ways plus a store pre-flight; 41 model-manager tests pass |
| W1e | `FakeServer` out of the public API (D-066) | MAIN | — | COMPLETED — `514dffb`; moved to the dev-dependency crate `crates/test-support` |
| W1f | Blocking media/OCR work off the async executor (D-067) | MAIN | — | COMPLETED — `514dffb`; four `Task::perform` bodies use `spawn_blocking`; child-process termination on cancel remains |
| W1g | Sptx bounded detection (D-068) | Agent B (`nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`) | `fix/sptx-detection` | COMPLETED — integrated into `514dffb`; a 17-byte structural pre-check replaces the full parse; 398 subtitle-format tests pass |

| W3a | Container track listing and selection (streams, kinds, languages, titles) | MAIN | — | COMPLETED — wave 3; `video_engine::tracks::stream_info` over `ffprobe -show_streams -of json`, typed `StreamInfo`, `nth_track` selection; ten engine tests, eight of them against real containers |
| W3b | Embedded subtitle extraction beside the media, never replacing it | MAIN | — | COMPLETED — wave 3; text codecs copied or transcoded to the output extension, bitmap subtitles refused with the OCR reason, a missing stream and a same-file output refused; proven end to end by the desktop media test, which also feeds the result to the format registry |
| W3c | Keyframe position listing and the media panel's track section | MAIN | — | COMPLETED — wave 3; `keyframe_times` over `ffprobe -skip_frame nokey`, the panel lists tracks with an Extract button per subtitle track and the keyframe count, all on the blocking pool with stale results dropped |

Acceptance per agent: `cargo fmt --all --check`, clippy `-D warnings`, the new
module's tests, and the full workspace suite (756 tests at this head, plus each
agent's additions) with 0 failed. Integration gates MAIN runs before any merge:
the cross-registry round-trip test with the read-only allowlist updated, the
registry duplicate-name test, the CLI detection path, and the desktop Save-As
extension table.

## Wave 5 — OCR timing, opened 2026-12-14 at `3748444`, head `bfe260c`

This wave was implemented by MAIN serially, not by parallel worktree agents:
the host had about 1 GB of disk free and 3.7 GB of RAM, so a second target
directory would have failed. The independent review was a genuine child
session, not a restatement by MAIN.

| # | Task | Owner (model actually used) | State |
|---|---|---|---|
| W5a | `video-engine` PNG frame extraction with cancellation, a path seam and a 16 MiB cap | MAIN | COMPLETED — `extract_frame_png`, `_with`, `_cancellable`; real ffmpeg test in the video-engine suite |
| W5b | `media-pipeline` embedded-subtitle OCR at each cue's midpoint, preserving timing, with caps, typed errors, all-or-nothing write and cancellation | MAIN | COMPLETED — 17 tests including a real ffmpeg 9.0.2 burn plus Tesseract 5.5.4 read-back of two cues |
| W5c | Desktop OCR panel "Read cues from video": background task, separate generation/cancel state, stale-result drop, one-undo-step text replacement that keeps a cue the user edited during the run, and cancellation when the document or media changes | MAIN | COMPLETED — 2 `ocr` wrapper tests and 6 app wiring tests; desktop suite 160 |
| W5d | Independent security re-review of the named boundaries, including D-017's new pass | Agent R2 (`nvidia/nvidia/nemotron-3-ultra-550b-a55b`), child session `ses_d899d8171ffeVvURlqFSSKiUpA` | COMPLETED — CLEAN, no Critical/High/Medium; recorded in `AUDIT/SECURITY_REVIEW.md`; MAIN spot-checked the two highest-blast-radius claims |
| W5e | Reconcile status, defect, debt, roadmap, README and CHANGELOG; re-run every local gate | MAIN | COMPLETED — 956 passed, 0 failed, 0 ignored over 62 result lines; fmt, check and clippy `-D warnings` pass |
| W5f | Final independent orchestration review of the committed wave, then fix what it found | Agent S5 (`nvidia/stepfun-ai/step-5-preview`), child session `ses_d8979a205ffeutaWJEC39n45Qr` | COMPLETED — CLEAN with one Medium and five Low observations; the document/media-switch invalidation, complete-PNG check, busy guard, zero-sample status, wrapper-test count and review wording are fixed at `bfe260c`; 956 tests |

The wave leaves D-017 PARTIAL as a whole: its OCR-timing gap is closed, but
local ASR and TTS runtimes still execute nothing, and automatic sync or
keyframe-driven cue discovery is unbuilt. Hosted CI at the wave head has not
run; the local record is in `AUDIT/CURRENT_STATE_REPORT.md`.

## Wave 6 — Audio-driven global sync, opened 2026-12-14 at `cfae46c`

Like Wave 5, this wave was implemented by MAIN serially because the host has
about 1 GB of free disk and 3.7 GB of RAM; a second target directory does not
fit. The independent review is a genuine child session.

| # | Task | Owner (model actually used) | State |
|---|---|---|---|
| W6a | `audio-engine` constant-offset analysis: `detect_sync_offset` / `_cancellable`, `analyze_sync_waveform` / `_cancellable`, adaptive speech mask, ±30 s bucket search, coverage/baseline/margin, typed refusal, waveform bounds and cancellation errors | MAIN | COMPLETED — 22 sync tests, including positive/negative/zero offsets, silence, uniform tone, periodic ambiguity, truncation, a straddling cue, a non-10 ms bucket, a coarse bucket with no lag outside the guard, non-finite peaks, out-of-bounds waveforms, long-cue and long-document/short-cue margins, cues before the audio, the 5,000-cue cap with the strided percentile sample, mid-scoring cancellation and a real ffmpeg-decoded WAV; audio-engine suite 34 |
| W6b | Desktop media-panel sync flow: background task over the already decoded waveform or a fresh decode, generation and timing fingerprint, busy/error state, suggestion with coverage figures, one-undo-step "Shift all cues", zero-offset no-op, cancellation on document/media switch, and a refused shift that keeps its suggestion | MAIN | COMPLETED — 15 app wiring tests and one `format_offset` test; desktop suite 176. The second review added Cancel, moved the sync section last so applying a shift cannot put another control under a double-click, and pinned open, restore and text-only-edit cancellation behaviour |
| W6c | Repair the cancellation test helpers, then re-run every local gate | MAIN | COMPLETED — four helpers wrote `echo $` instead of `echo $$`, so the PID assertion passed on an invalid argument; all four write the real PID and the audio, OCR and video suites re-ran green. The second-pass review fixes raise the final tree to **994 passed, 0 failed, 0 ignored over 62 result lines**; fmt, check, clippy `-D warnings`, rustdoc `-D warnings`, audit and deny exit 0, and the release build is older-head evidence at `78794eb` |
| W6d | Independent review of the Wave 6 tree, then fix what it found | Agent S6 (`nvidia/stepfun-ai/step-5-preview`) for orchestration; second-pass security (`nvidia/nvidia/nemotron-3-ultra-550b-a55b`), algorithm (`nvidia/stepfun-ai/step-5-preview`), UX (`nvidia/z-ai/glm-5.3-flash`) and documentation (`nvidia/minimaxai/minimax-m3.1-flash`) reviewers | COMPLETED — S6 returned CLEAN with 2 Medium and 7 Low findings, all fixed. The second pass returned 6 Medium and 15 Low findings: the three algorithm findings (margin cap, cues before the audio, percentile sample bound), the five UX findings and the five documentation findings are fixed, with regression tests for the changed behaviour; the three security Mediums and five Lows are dispositioned in `AGENT_REPORTS.md` and `SECURITY_REVIEW.md`. The fix is in `3878499`; fmt, check, clippy `-D warnings`, rustdoc `-D warnings`, 994 tests, audit, deny and gitleaks all pass at that tree |
| W6e | Reconcile README, CHANGELOG, defect, debt, status and roadmap pages with the measured wave | MAIN | COMPLETED — user-facing and audit pages updated with the 994-test measurement, the five-second cue-time floor, the waveform bounds, the two new refusal errors, the 55/67/362 format count, the corrected keyframe and AI-panel status, and the OCR 500-cue cap |

The wave leaves D-017 PARTIAL as a whole: OCR timing was already closed, a
constant-offset audio sync is now wired, but local ASR and TTS runtimes still
execute nothing, keyframe-driven cue discovery is unbuilt, and
`align_to_audio` remains an honest stub rather than a forced aligner. Hosted CI
at the wave head has not run.

## Wave 1 — master engineering mission, opened 2026-12-16 by the coordinator at `4233a40`

Coordinator: `nvidia/stepfun-ai/step-5-preview` (this session). Every agent below ran
on a pinned NVIDIA-hosted model; no prohibited family was invoked.

| Task | Owner / model | Branch | State | Evidence |
|---|---|---|---|---|
| T1 — Wave-0 records: branch reconciliation, CI baseline, verified state | coordinator | `engineering/wave0-audit` (PR #15) | merged-ready, CI green | `49690571633` on `5ea9de8` |
| T2 — PR #12 repair: the ETXBUSY fake-tool flake (rename-publish + classified retry) | coordinator | pushed to `engineering/wave5-ocr-timeline` | MERGED `85330d6` | CI `49682222719` 12/12 on `384a54c`; main `49683863538` |
| T3 — PR #14 integration: id collision resolved, rows renumbered D-086–D-088 | coordinator | `docs/wave7-defect-register-v2` | MERGED `00ce28f` | CI `49685241512` on `bd83b98`; main `49685715535` |
| T4 — Fuzz on the merged head (new MatroskaChaptersXml loader) | coordinator (dispatch) | — | VERIFIED | `49685638906` success |
| T5 — D-086: refuse unverified DNS-name loopback with the literal forms named | `nemotron-3.5-super-vl-120b-a12b` | `engineering/ai-loopback-pin` (PR #16) | MERGED `b351eca`; CI `49691988950` 12/12 on `c95d744`; independent review approved by `nemotron-3.5-lightning-30b-a3b` | privacy.rs +43/−1 |
| T6 — D-088: carry a blocking task's panic payload into the user-visible error | `nemotron-3.5-super-vl-120b-a12b` | `engineering/desktop-panic-payload` (PR #17) | MERGED `69d4fd8`; CI `49696479358` 12/12 on `ee9ce3a`; independent review approved by `nemotron-3-ultra-550b-a55b` | — |
| T7 — Agent 08: `AUDIT/SECURITY_ASSESSMENT.md`, `DEPENDENCY_REVIEW.md`, `THREAT_MODEL.md` | `nemotron-3-ultra-550b-a55b` | `engineering/security-audit` (PR #18) | MERGED `b03ad66`; CI `49689691527` success; coordinator-reviewed, docs-only diff | `c8ec90d` |

Integration rules added by this wave (see `AUDIT/WAVE1_INTEGRATION_LOG.md`):
L-101 — before merging an agent branch, `git diff --stat origin/main <branch>` must
show exactly the intended files; if `main` moved, merge it in and re-run CI.
L-102 — only the coordinator allocates register ids.
L-103 — a cancelled required check is recorded as cancelled, never as passed.

## Wave 1 — closed 2026-12-16

| Task | Owner / model | Branch | State | Evidence |
|---|---|---|---|---|
| T8 — D-089: the four remaining flattening sites + the nine-operation pinning test | coordinator `nvidia/stepfun-ai/step-5-preview` | `engineering/desktop-joinerror-rest` (PR #19) | MERGED `5bc1361`; CI 12/12 on `1549955` | commit `1549955` |
| T9 — Wave-1 completion report | coordinator | `engineering/wave0-audit` | recorded | `AUDIT/WAVE1_COMPLETION_REPORT.md` |

Wave-1 register closures: D-086 FIXED (`b351eca`), D-088 FIXED (`69d4fd8`),
D-089 FIXED (`5bc1361`).

## Wave 3 — opened 2026-12-16 by the coordinator

Baseline, re-measured, not carried forward: branch `engineering/wave3-main`
created from `main` at `54361ae` (in sync with `origin/main`).
`cargo test --workspace --locked` at that commit: **1047 passed, 0 failed,
0 ignored over 63 result lines**. Format registrations: 70 (66 text, 4 binary)
covering 68 of the 429 C# identifiers — **361 remain** (D-016). Open PR at
baseline: **#23** (`engineering/formats-high-value`, P0 PAC/UniPac).

Ownership matrix for this wave (disjoint file scopes, enforced at integration
by `git diff --stat`, rule L-101):

| Agent | Worktree / branch | Owns (write) | Must not touch |
|---|---|---|---|
| F3-FMT "format parity batch" | `se-rust-wave3-formats` / `engineering/wave3-formats` | NEW files `crates/subtitle-formats/src/<family>.rs` only | `lib.rs` registry ordering, `Cargo.toml`, `examples/capability_matrix.rs`, `tests/`, any other crate, PR #23's PAC/UniPac modules |
| F3-ASR "local AI runtimes" | `se-rust-wave3-asr` / `engineering/wave3-asr` | `crates/asr-engine/**`, `crates/tts-engine/**`, `crates/diarization/**` | desktop, formats, Cargo.toml, any new dependency |
| F3-UI "Arabic/English localization" | `se-rust-wave3-ui` / `engineering/wave3-ui` | `apps/desktop/**`, `crates/ui-components/**` | crates outside ui-components, Cargo.toml, workflows |
| F3-SEC "security wave 3" | `se-rust-wave3-sec` / `engineering/wave3-sec` | `AUDIT/SECURITY_ASSESSMENT_WAVE3.md`, `AUDIT/DEPENDENCY_REVIEW_WAVE3.md`; fixes only in `crates/security/**` or NEW module files | everything else; a finding outside its scope is reported, not patched |

Shared rules for every agent (inherited, unchanged): commits stay on the
agent's own branch — no pushes, no PRs, no merges; `CARGO_TARGET_DIR` is set
inside the agent's own worktree (5.4 GB each, 225 GB free, no sharing); no new
dependencies without a coordinator decision (shared `Cargo.toml`/`Cargo.lock`);
`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test -p <owned crate>` and
`cargo test --workspace --locked` must all pass in the agent's own worktree
before the report; external tools are invoked through
`test_support::external_tool_unavailable()` with `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS`
opting in, and spawned test scripts are published by rename (the D-001 error row
in `~/.local/share/opencode/errors.db`); `#[tokio::test]` must not be used in
this workspace (core-prelude shadowing) — use `#[test]` with
`tokio::runtime::Runtime::block_on`.

Model policy (verified against the live catalogue, 2026-12-16): only
NVIDIA-hosted models were used — `nvidia/nemotron-3-ultra-550b-a55b`,
`nvidia/nemotron-3.5-super-vl-120b-a12b`, `nvidia/nemotron-3.5-lightning-30b-a3b`.
Kimi (`moonshotai/*`) and GLM (`z-ai/*`) are prohibited by the mission directive
and were not assigned.

| Task | Owner / model | State |
|---|---|---|
| W3-FMT — next unimplemented format batch, new module files + module tests | F3-FMT `nvidia/nemotron-3-ultra-550b-a55b` | IN_PROGRESS |
| W3-ASR — real local ASR/TTS/diarization execution (D-017 half) | F3-ASR `nvidia/nemotron-3.5-super-vl-120b-a12b` | IN_PROGRESS |
| W3-UI — Arabic/English localization system with RTL layout (new capability) | F3-UI `nvidia/nemotron-3-ultra-550b-a55b` | IN_PROGRESS |
| W3-SEC — fresh security and dependency audit (D-030 follow-up) | F3-SEC `nvidia/nemotron-3.5-lightning-30b-a3b` | IN_PROGRESS |
| W3-MAIN — PR #23 review, registry ordering, matrix regeneration, integration, CI | coordinator `nvidia/stepfun-ai/step-5-preview` | IN_PROGRESS |

Carried blockers, unchanged: D-024 (paid providers, GPU), D-025 (Arabic ASR
benchmark on this build), D-011 fixtures (upstream permission), D-019/D-033
(installers and tag-gated publication — a tag push is a release publication and
stays unauthorized), D-022 (Windows/macOS behaviour unmeasured locally).

### Wave 3 — coordinator-executed integration, 2026-12-17

| Task | Owner | State | Evidence |
|---|---|---|---|
| PR #23 (`engineering/formats-high-value`, PAC/UniPac) review and repair | coordinator `nvidia/stepfun-ai/step-5-preview` | CI green at `05a6689` (fmt, clippy, check, test, desktop, media-ocr all SUCCESS on ubuntu/windows; macOS in flight; SonarCloud cancelled, not a required gate) | Defects found and fixed locally with the C# reference (`src/libse/SubtitleFormats/Pac.cs`, upstream master): (1) the writer never emitted the `0x60` header marker at byte 23 that `Pac.SaveWithCodePage` writes; (2) the UniPac detector subtracted without a lower bound (`(*b as i32 - 0x60) <= 7`), so byte 3 = 0 passed as a record introducer and any `.fpc` file of 4+ bytes was claimed; (3) the cross-registry round-trip probes every binary format under a foreign `.stl` name, which the C#-faithful extension-gated PAC detector can never satisfy — the probe now uses the format's own extension. The reader's `{\an}` anchor emission was verified correct against `Pac.LoadSubtitle` and left as is; the module header's writer/reader description was wrong and is corrected. `cargo test --workspace --locked` on the branch: 1058 passed, 0 failed, 63 result lines (baseline 1047). |

Register allocation for the re-launched agents after the 2026-12-16 host restart (child
sessions do not survive a restart, and follow-up delivery kept truncating the session id,
so each agent starts a fresh session from its worktree state on disk):

| Task | Owner / model | Worktree | State |
|---|---|---|---|
| W3-FMT — IMSC family (`TimedTextImsc11`, `TimedTextImscRosetta`, `TimedTextNoNs`) as new module files | relaunched `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | `se-rust-wave3-formats` | IN_PROGRESS |
| W3-ASR — real local ASR/TTS/diarization execution (D-017 half) | relaunched `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | `se-rust-wave3-asr` | IN_PROGRESS |
| W3-UI — Arabic/English localization; prior session left `crates/ui-components/src/locale.rs` plus desktop preferences/app edits UNCOMMITTED with Arabic plural-form compile errors | relaunched `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | `se-rust-wave3-ui` | IN_PROGRESS |
| W3-SEC — security audit; prior session left `AUDIT/SECURITY_ASSESSMENT_WAVE3.md` uncommitted and partial | relaunched `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | `se-rust-wave3-sec` | IN_PROGRESS |

### Wave 9 — linear drift correction (coordinator-executed, 2026-12-18)

Coordinator model: `opencode/deepseek-v4.1-flash-free` (verified in
`opencode models`, opencode 2.5.1; no paid model called, no subagent assigned
in this slice). Branch `engineering/wave9-drift-sync` starts at Wave 8 head
`0be178b` in worktree `/tmp/opencode/subtitleedit-w9-drift`.

| Task | Owner | State | Scope and evidence |
|---|---|---|---|
| W9-01 — two-point linear drift analysis in `audio-engine` | coordinator | DONE | `crates/audio-engine/src/sync.rs`: `DriftAnalysis`, `detect_drift` / `_cancellable`, `analyze_drift_waveform` / `_cancellable`, `InsufficientDriftEvidence` and `NoClearDrift`; shared `prepare_analysis` / `search_shifts` preserve sync behavior. Each half needs >=2 cues and >=5 s cue time; both peaks clear, drift >=100 ms, linear coverage gain >=2% over best constant shift; offsets interpolate between anchors and clamp outside them. 8 new tests in `sync.rs` (29 sync/drift module tests, 65 audio-engine tests), including a real ffmpeg-decoded WAV drift test |
| W9-02 — desktop drift correction and media-panel wiring | coordinator | DONE | `apps/desktop/src/document.rs`: `Document::shift_drift` all-or-nothing in one undo snapshot, validated finite/range/order, fractional cue times rounded for offset lookup; 2 document tests. `apps/desktop/src/app.rs`: parallel drift task state, messages and handlers with generation/cancel/timing-fingerprint guards, mutual exclusion with sync runs, clearing on apply/document/media change, and a shared `Detect sync` / `Measure drift` action row above results; 7 drift wiring tests, desktop suite 192 tests |
| W9-03 — documentation and gates | coordinator | DONE | README, CHANGELOG, `CURRENT_STATE.md`, `IMPLEMENTATION_STATUS.md`, `UPDATED_ROADMAP.md`, `DEFECT_REGISTER.md`, `TECHNICAL_DEBT.md`, `RELEASE_READINESS.md`, `CURRENT_ENGINEERING_BASELINE.md` updated truthfully. Local fmt, clippy workspace `-D warnings`, rustdoc `-D warnings`, and `cargo test --workspace --locked` (1332 passed at `6c796c4`; 1334 after W9-04 at `ae3ee52`) pass; audit/deny and hosted runs recorded in the final report |
| W9-04 — diagnose and fix the hosted `media-ocr` hang | coordinator | DONE | Hosted job `155262053686` (run `50332067280` at `6c796c4`) hung over 26 minutes in `playback::tests::decode_pcm_stream_cancellation_stops_ffmpeg`; `PcmQueue::push`/`pop` waited on bare condvars that `Cancel` cannot notify. Fixed in `ae3ee52` with 20 ms `wait_timeout` polling for waits carrying `Cancel`, deterministic blocked push/pop cancellation tests, and a pre-filled queue in the decoder cancellation test (D-095). `audio-engine` 67 tests; workspace 1334 passed, 0 failed, 0 ignored over 65 result lines; strict media-ocr-equivalent 1260 passed, 0 failed, 0 ignored over 61 lines with no skip; audit/deny clean; hosted results recorded in the final report |
| W9-05 — diagnose and fix the hosted Windows/macOS `test` hang | coordinator | DONE | Hosted jobs `155288465714` and `155288465845` (run `50339647173` at `d941c5b`) hung over 35 minutes in `playback::tests::fake_frame_decoder_respects_cancel`; `FrameQueue::push`/`pop` had the same bare-condvar wait bug. Fixed in `dc4c430` with the 20 ms `wait_timeout` polling for waits carrying `Cancel`, deterministic blocked push/pop cancellation tests, and a pre-filled queue in the decoder cancellation test (D-096). `video-engine` 47 tests; workspace 1336 passed, 0 failed, 0 ignored over 65 result lines; strict media-ocr-equivalent 1262 passed, 0 failed, 0 ignored over 61 lines with no skip; hosted results recorded in the final report |

Historical Wave 8 task records remain in `AUDIT/WAVE8_TASK_REGISTRY.md`; the
Wave 9 branch is a separate integration branch and no merge to `main` or tag
publication was performed.

### Wave 11 — format integration (2026-12-19)

Coordinator model: `opencode/deepseek-v4.1-flash-free`; branch
`engineering/wave11-integration` based on Wave 10 at `50aca8f`.

| Task | Owner | State | Evidence |
|---|---|---|---|
| W11-01 — chapter text formats | format agent branch `engineering/wave11-chapters-sony` | DONE — `75371c6`, merged `9dbcd12` | `chapter_text_formats.rs`: `AudacityLabels`, `FfmpegMetadataChapters`, `OgmChapters`, 25 tests |
| W11-02 — Sony DVD Architect variants | format agent branch `engineering/wave11-sony` | DONE — `f5b45b0`, merged `df5e89a` | five variants added to `sony_dvd_architect.rs` (29 tests) |
| W11-03 — CSV family and TSV | format agent branch `engineering/wave11-csv-tsv` | DONE — `76abfc0`, merged `45dcf76` | `csv_family.rs` 45 tests, `tsv.rs` 16 tests |
| W11-04 — integration, ordering, matrix, docs | coordinator | DONE locally at `45dcf76` | registry order puts CSV/TSV before chapter formats; `DIALOG_SUBTITLE_EXTENSIONS` adds `tsv`/`ffmeta`; matrix 94 registrations (87 text, 7 binary), 90 writable, 4 read-only, 92 distinct identifiers of 429 (337 remain); 1484 workspace tests, strict 1410, audit/deny/gitleaks clean; local branch not pushed |

### Wave 12 — format long tail, batch/settings, RTL, keyframe sweep, benchmarks, user guide (2026-12-19)

Branch `engineering/wave12-integration`, based on Wave 11 at `37675b2`, head
`e22c2eb`; 24 local branches merged (no push, no merge to `main`, no tag).

| Task | Owner | State | Evidence |
|---|---|---|---|
| W12-01 — misc P2 text formats | branch `engineering/wave12-misc-formats` | DONE — merged `43a8967` | `misc_p2_formats.rs`: AQTitle, BDN Xml, Bilibili json, Caraoke Xml; 13 tests |
| W12-02 — DVD subtitle family | branch `engineering/wave12-dvdsubtitle` | DONE — merged `3c1d047` | `dvd_subtitle.rs`: DVDSubtitle, DVD Subtitle System, DV Subtitle; 17 tests |
| W12-03 — DVD Studio Pro variants | branch `engineering/wave12-dvdstudio-pro` | DONE — merged `d727504` | `dvd_studio_pro.rs`: five DVD Studio Pro text variants; 11 tests |
| W12-04 — Swift text family | branch `engineering/wave12-swift-text` | DONE — merged `c10ba0e` | `swift_text.rs`: Swift text, line#, line# +dur, Swift Interchange File V2; 21 tests |
| W12-05 — CapMaker and Captionate | branch `engineering/wave12-formats-p5` | DONE — merged `03da3f5` | `capmaker_captionate.rs`: CapMaker Plus (binary), Captionate, Captionate MS; 26 tests |
| W12-06 — Edius markers | branch `engineering/wave12-formats-p4` | DONE — merged `bd6a42a` | `edius_markers.rs`: six Edius marker formats; 19 tests |
| W12-07 — Cheetah captions | branch `engineering/wave12-formats-p3` | DONE — merged `917a7d1` | `cheetah.rs`: Cheetah Caption, Cheetah Caption Old (binary), Cheetah Caption ASC; 22 tests |
| W12-08 — MacCaption and NCI | branch `engineering/wave12-formats-p6` | DONE — merged `b953bb5` | `maccaption_nci.rs`: MacCaption 1.0, NCI Caption (binary, read-only), NCI Timed Roll Up Captions; 24 tests |
| W12-09 — EZTitles | branch `engineering/wave12-formats-p7` | DONE — merged `7c67e8a` | `eztitles.rs`: EZT XML, EZTitles binary (read-only); 21 tests |
| W12-10 — F4 text family | branch `engineering/wave12-formats-p8` | DONE — merged `434683e` | `f4_text.rs`: F4 Text, F4 Rich Text Format, F4 Xml; 18 tests |
| W12-11 — Cavena 890 | branch `engineering/wave12-formats-p9` | DONE — merged `2d12136` | `cavena890.rs`: Cavena 890 (binary); 11 tests |
| W12-12 — D-Cinema XML | branch `engineering/wave12-formats-p10` | DONE — merged `052273c` | `dcinema_xml.rs`: D-Cinema interop and SMPTE 2007/2010/2014; 28 tests |
| W12-13 — Rhozet Harmonic | branch `engineering/wave12-formats-p11` | DONE — merged `ee02289` | `rhozet_harmonic.rs`: Rhozet Harmonic, Rhozet Harmonic Image; 14 tests |
| W12-14 — ELR Studio | branch `engineering/wave12-formats-p12` | DONE — merged `82e900a` | `elr_studio.rs`: ELR Studio print, ELR Studio Closed Caption (read-only); 12 tests |
| W12-15 — DFXP and ISMT | branch `engineering/wave12-formats-p13` | DONE — merged `8445446` | `dfxp_ismt.rs`: DFXP Basic, HBO GO (read-only); 12 tests |
| W12-16 — RTF and SMPTE-TT 2052 | branch `engineering/wave12-formats-p14` | DONE — merged `59264b2` | `rtf_legacy.rs` (RTF 1, RTF 2; 10 tests) and `smpte_tt2052.rs` (6 tests) |
| W12-17 — iTunes Timed Text | branch `engineering/wave12-formats-p15` | DONE — merged `be7686a` | `itunes_timed_text.rs`: iTunes Timed Text; 7 tests |
| W12-18 — TMPGEnc XML | branch `engineering/wave12-formats-p16` | DONE — merged `9deb960` | `tmpegenc_xml.rs`: TMPGEnc VME; 8 tests |
| W12-19 — LRC variants and SoftNi | branch `engineering/wave12-formats-p17` | DONE — merged `1df4696` | `lrc_variants.rs` (LRC Lyrics ms, LRC Lyrics, no end time; 9 tests) and `softni.rs` (SoftNi sub, SoftNi colon sub; 8 tests) |
| W12-20 — accessibility, shortcuts and RTL wiring | branch `engineering/wave12-a11y` | DONE — merged `e30b675` | `crates/ui-components/src/rtl.rs` (`logical_index_at`, `aligns_right`, `row_order`, `TextDirection`, `is_dismiss_key`); desktop direction/alignment wiring; 537 message IDs per catalogue; default shortcuts Batch Cmd/Ctrl+B, Preferences Alt+P, Close panel Cmd/Ctrl+W; 233 desktop tests |
| W12-21 — desktop batch converter and preferences | branch `engineering/wave12-batch-settings` | DONE — merged `c95e105` | `apps/desktop/src/batch.rs` planner (16 tests), batch panel and `Message` handlers, persisted `batch_output_dir`/`batch_target`/`batch_overwrite` |
| W12-22 — bounded keyframe sweep | branch `engineering/wave12-keyframes` | DONE — merged `4bcedbf` | `sweep_keyframe_times` in `video-engine/src/tracks.rs` with `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500`; desktop Propose/Accept/Dismiss inserts empty-text cues as one undo step, refuses a stale sweep and extracts no frame |
| W12-23 — CLI benchmarks | branch `engineering/wave12-benchmarks` | DONE — merged `b6c5d95` | `scripts/benchmark_cli.py` (301 lines) and `AUDIT/BENCHMARK_RESULTS.md`: measured debug CLI `info`/`convert` at 100/1,000/10,000 cues, 5 runs each, on `37675b2` |
| W12-24 — user guide | branch `engineering/wave12-user-guide` | DONE — merged `42ad902` | `docs/USER_GUIDE.md` (304 lines): opening, editing, side panels, preferences, localization/RTL, shortcuts, CLI and formats |
| W12-25 — integration, ordering, matrix, docs, Swift fixes | coordinator | DONE locally at `e22c2eb` | 56 registrations in 21 modules; Swift writer fixes (frame-quantized durations, 0-59 s lines, cue separation, ALIGN/ROW lines) with 2 new round-trip tests; `registry_round_trip.rs` exception documentation (read-only lists, legacy mapping, end-time-only, detector minimum size); matrix 150 registrations (137 text, 13 binary), 142 writable, 8 read-only, 148 distinct identifiers of 429 (281 remain); workspace 1847 tests (strict 1773; `subtitle-formats` 1016), fmt/clippy/rustdoc/audit/deny/gitleaks clean; local branch not pushed |

## Wave 13 task registry — 2026-12-19

Branch `engineering/wave12-integration`, continuing from Wave 12 at `e22c2eb`
through code head `6db464c`; four local branches merged and pushed as draft PR
#43 (no merge to `main`, no tag).

| Task | Owner | State | Evidence |
|---|---|---|---|
| W13-01 — playback RGBA frame streaming | branch `engineering/wave13-playback` | DONE — merged `4e51b02` | `video-engine/src/playback.rs`: `decode_frame_stream` / `decode_frame_stream_with` decode through ffmpeg with `showinfo` timestamps into the bounded `FrameQueue` (backpressure, cancellation, generation change); 9 tests including a real ffmpeg decode and source-width cap; `media-pipeline` sink/stream plumbing |
| W13-02 — CLI edit/repair and benchmark harness | branch `engineering/wave13-benchmarks` | DONE — merged `afb379f` | `apps/cli`: `edit` (`--casing`, `--shift-ms`, `-o`, `--to`, `--force`) and `repair` (`-o`, `--to`, `--force`, `--check`) with unit and integration tests; `scripts/benchmark_cli.py` covers info/edit/repair/convert at 100/1,000/10,000 cues with a median threshold; thin LTO release profile and `benchmark` CI job |
| W13-03 — HTTPS range loopback test | coordinator | DONE at `7a8cb5d` | embedded test CA and loopback rustls range server verify a ranged slice and refusal of the untrusted certificate; production validation unchanged; synthetic loopback-only key fixture allowlisted at `f8e6237`; accepted-socket blocking fix at `6db464c` |
| W13-04 — SCC roll-up and EBU STL detection | branch `engineering/wave13-quality-broadcast` | DONE — merged `0a738bf` | `scc.rs` assembles the RU2/RU3/RU4 plus carriage-return roll-up subset (3 tests; writer emits pop-on only, D-046); EBU STL detection rejects 1,024-byte header-only files while direct loading still works (D-047) |
| W13-05 — AWS Transcribe JSON and CCExtractor Timed Transcript | branch `engineering/wave13-formats-transcript` | DONE — merged `2723808` | `aws_transcribe_json.rs` and `cc_extractor_timed_transcript.rs` with 7 tests each, registered at the registry tails; `.ttxt` added to desktop dialog filters |
| W13-06 — integration, matrix, docs and hosted gates | coordinator | DONE at `6db464c` | matrix `62ea45e`: 152 registrations (139 text, 13 binary), 144 writable, 8 read-only, 150 distinct of 429 (279 remain); local gate 1890 tests, strict 1816, `subtitle-formats` 1033, desktop 233, CLI 39; fmt/clippy/rustdoc clean; audit 2 allowed warnings, deny exit 0; gitleaks 352 commits / 8.44 MB clean; hosted CI `50511684488` 13/13, Security `50511692724` 5/5 green, Fuzz `50511699137`, Release `50511705361`; draft PR #43 |

## Wave 14/15 task registry — 2026-12-20

Branch `engineering/wave12-integration`, continuing from Wave 13 at `6db464c`
through 60 commits to code head `afaf8fa`; draft PR #43 (no merge to `main`,
no tag). The remote PR head is `c3cc6a6` (CI `50628542062` 13/13); `afaf8fa`
was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green.

| Task | Owner | State | Evidence |
|---|---|---|---|
| W14-01 — Wave 13b format batches | delegated format agents + coordinator | DONE — merged through `afaf8fa` | 167 new registrations in 21 new modules: JSON family (34 types, 100 tests, `8407724` / `06014e3` / `3f669b7`), heavy formats A/B/B2 (`b6d8d8b`, `09dc75e`, `3fcdd42`; 40 tests), XML metadata and image (`f99de9b`, 35 tests), Unknown 1–36 (`f8ebd13`, 36 tests), transcript formats (`06014e3`, 17 tests), PNS binary (`e46b6c3`, 19 tests), CMAFT/DlDd/DigiBeta (`3296341`, 14 tests) |
| W14-02 — line-oriented text formats | delegated format agents + coordinator | DONE — merged `73942a2`, `eafee1b`, `ea9088c` | Midway Inscriber CG-X, Oresme, QuickTime text, SON, Projection Subtitle List, Speechmatics, Time Codes Only 2, TitleExchange Pro, FAB Subtitler, Translation Memory xml, Transcriber Xml, TurboTitler, TwentyThree json/embed, Ulead subtitle format, Unknown 100/102; matrix and dialog extensions updated |
| W14-03 — playback transport (D-018) | delegated agent | DONE — merged `0f515f0` | `crates/media-pipeline/src/player.rs` (9 tests): transport state with sink pre-checks and clock re-anchor |
| W14-04 — accessibility | delegated agent + coordinator | DONE — merged `10812e2`, `4ee1fd3` | `apps/desktop/src/a11y.rs` (14 tests), duplicate shortcut binding and language subtag parsing fixes, `AUDIT/ACCESSIBILITY_AUDIT.md` |
| W14-05 — engine sort criteria | delegated agent | DONE — merged `81a4f7e` | C# `SubtitleSortCriteria` and `Document::sort` as one undo step (`crates/subtitle-engine/src/sort.rs`, 15 tests), localized desktop Sort by start command, `validation_cost` release example, spacing-validation sort skip (`a663ad3`) |
| W14-06 — AI runtime paths | delegated agent | DONE — merged `fb3e58f` | gated OCR and TTS invoker paths and combined workspace pipelines (`crates/ai-orchestrator/src/workflow.rs`, 11 tests) |
| W14-07 — format quality fixes | delegated agents + coordinator | DONE — merged `9d09c5a`, `5b9602c` | frame-rate-aware constructors for AdobeEncore/AvidCaption/Spruce/JacoSub (D-048/D-051); EBU-TT metadata and Netflix style/text fallbacks (D-052/D-060); Wave 14 F2 cue round-trips (`bff7b3b`) |
| W15-01 — pack A XML/JSON formats | delegated agent | DONE — merged `afaf8fa` | `legacy_xml_json_formats.rs` (35 tests): 10 text formats including ESUB-XF, FLVCoreCuePoints, NkhCuePoints, Vocapia Split, Video Indexer Transcript, Transcriptive Json, Wistia json, PodcastIndexer, Gremots json, TwentyThree json embed srt; binary Ayato and CHK; Whisper Raw writer fix in the same commit |
| W15-02 — pack B transcript text | delegated agent | DONE — merged `8d8c8d8` / `2b5fa68` | `transcript_text_formats.rs` (7 tests): YouTube Transcript, YouTube Transcript one line, Whisper Raw, Whisper Raw 2 |
| W15-03 — pack C Timeline/EDL | delegated agent | DONE — merged `926013a` / `038949c` | `timeline_edl_formats.rs` (23 tests): Timeline ascii/footage/mvt, DaVinci Resolve Marker EDL, EDL, QubeMasterPro Import, MediaTransData, Image Logic Autocaption, Kanopy Html, MacSub, Karaoke CDG Creator text, Ultech 1.30 Caption |
| W15-04 — pack E2 legacy misc | delegated agent | DONE — merged `3a50ef8` / `c57ade2` | `legacy_misc_formats_e2.rs` (20 tests): FinalDraftTemplate2, VideoCdDat, SamiModern, SamiAvDicPlayer, Idx, Smil30 |
| W15-05 — pack D formats | delegated agent | REJECTED — not merged | 14 formats (AbcIViewer, AdobeAfterEffectsFTME, Eeg708, Grid608, GpacTtxt, Dost, Drtic, Fte, Footage, PE2, TSB4, Ted20, WinCaps32, ZeroG) rejected for `#!` doc opener, a TODO TSB4 loader returning `LoadFailed`, failed Ted20/WinCaps32 serializers, mis-modeled Drtic and no-op tests; worktree `/tmp/opencode/w15-formats-d` cleaned at `513f3de`, source quarantined at `/tmp/opencode/quarantine/w15-formats-d-legacy_misc_formats.rs` |
| W15-06 — ASR workflow stage and speech panel | delegated agents | DONE — merged `50e8c6d`, `b616a86`, `2686bb3` | `ai-orchestrator` ASR stage and `asr_translation_pipeline`; `apps/desktop/src/speech.rs` (8 tests) for local whisper.cpp/piper/espeak-ng with word alignment, gap-based cue splitting, undoable cue insert/replace and panel mutual exclusion; missing-audio refusal and Arabic passthrough tests |
| W15-07 — integration, matrix, docs and gates | coordinator | DONE locally at `afaf8fa` | matrix 319 registrations (299 text, 20 binary), 282 writable, 37 read-only, 317 distinct of 429 (112 remain); local gate 2394 tests, strict 2319, `subtitle-formats` 1442, desktop 268, CLI 39; fmt/clippy/rustdoc clean; audit 2 allowed warnings, deny exit 0; gitleaks 389 commits / 10.33 MB clean; draft PR #43 remote head `c3cc6a6` passes CI `50628542062` 13/13; `afaf8fa` pushed with docs `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727`, Release `50671994762` 6/6 |

## Wave 16 task registry — 2026-12-20

Branch `engineering/wave12-integration` continues from the pushed docs head
`e804fd0` (draft PR #43; hosted CI `50671632258` 13/13, Security
`50671978368` 5/5, Fuzz `50671984727`, Release `50671994762` 6/6). Wave 16
format agents run in worktrees `w16/formats-*` on verified-free OpenCode
models (`opencode/muse-ember-1.1-free`, `opencode/subq-savant-1.4-free`).

| Task | Owner | State | Evidence |
|---|---|---|---|
| W16-01 — E3b IaiSub, OpenDVT, Oresme Docx document | delegated agent (`opencode/subq-savant-1.4-free`, session `ses_d6afcf5abffeukypJc4wbJL45M`) + coordinator | DONE — merged `2db9e12` | `heavy_formats_e3b.rs` (16 tests): IaiSub binary read-only, OpenDvt and OresmeDocXDocument text XML; registry 322 registrations (301 text, 21 binary), 284 writable, 38 read-only, 320 distinct of 429 (109 remain); `capability_matrix.rs` anti-drift constants and `registry_round_trip.rs` read-only list updated; `subtitle-formats` lib 1417 tests, matrix 2, `registry_round_trip` 4 passed |
| W16-02 — E3a AribB36, CanvassSstg1, BelleNuitSubtitler, TextST | delegated agent (`opencode/muse-ember-1.1-free`, session `ses_d6afcf5b0ffeLcO4rroXAXFQvc`) | BLOCKED — free usage limit | subagent failed before writing with "Free usage limit reached"; worktree `/tmp/opencode/w16-formats-e3a` clean at `e804fd0`; needs re-dispatch |
| W16-03 — U1 UnknownSubtitle37–47 | delegated agent (`opencode/muse-ember-1.1-free`, session `ses_d6afcf54affeZjRB6yiPa4wru2`) | BLOCKED — free usage limit | same failure; worktree `/tmp/opencode/w16-formats-u1` clean at `e804fd0`; needs re-dispatch |
| W16-04 — U2 UnknownSubtitle48–58 | delegated agent (`opencode/subq-savant-1.4-free`, session `ses_d6afcf52fffeCnfh7pGCZAHfpU`) + coordinator | DONE — merged `702fb71` | `unknown_subtitle_batch_u2.rs` (2962 lines, 33 tests): Unknown 48–58 text formats, all writable; registry 333 registrations (312 text, 21 binary), 295 writable, 38 read-only, 331 distinct of 429 (98 remain); `capability_matrix.rs` constants 333/312/21/295/38 updated; `subtitle-formats` lib 1450, matrix 2, `registry_round_trip` 4 passed |
| W16-05 — E3a AribB36, CanvassSstg1, BelleNuitSubtitler, TextST | delegated agent (`opencode/flint-v1.1-free`, session `ses_d6ad23304ffe1OvxOvnZtcRS5m`) | IN_PROGRESS | worktree `/tmp/opencode/w16-formats-e3a`; dispatched after 2026-12-20c probe |
| W16-06 — U1 UnknownSubtitle37–47 | delegated agent (`opencode/hy4-flash-free`, session `ses_d6ad23300ffeyWPNHinaku6HDd`; retried on `opencode/iceman-free`, session `ses_d6a9ffe55ffekZQMxBp0zUjxzJ`) | RETRY IN_PROGRESS | first dispatch failed with "Free usage limit reached" before writing; worktree clean at `e804fd0`; retry running |
| W16-07 — U3 unknown batch | delegated agent (`opencode/mimo-v2.6-flash-free`, session `ses_d6ad232faffek7kNEvQDoEIg5t`; retried on `opencode/muse-ember-1.1-free`, session `ses_d6a9ffe4fffeuK6uLE7JPHg4bO`) | RETRY IN_PROGRESS | first dispatch failed with "Free usage limit reached" before writing; worktree clean at `e804fd0`; retry running |
| W16-08 — U4 unknown batch | delegated agent (`opencode/nemotron-3.5-lightning-free`, session `ses_d6ad232e4ffeSd2MdjNE2XklkS`) | IN_PROGRESS | worktree `/tmp/opencode/w16-formats-u4` |
| W16-09 — U5 unknown batch | delegated agent (`opencode/nemotron-3.5-super-vl-free`, session `ses_d6ad232e1ffeqUgHoVatSKwUAB`) + coordinator | DONE — `0b2a107` merged into `aaca1eb` | `unknown_subtitle_batch_u5.rs` (2798 lines, 24 tests): Unknown 81 and 83–92 (11 writable text formats; `.txt` for 81/84–89, `.rtf` for 83, `.ctm` for 90, `.xml` for 91/92); coordinator C# parity repairs: Unknown 85 trims time fields (`:02` zero-pad), Unknown 87 writes `{ms:03}0` and ` – ` separator, Unknown 89 slices time/actor from matched regex prefix, Unknown 92 unwraps CDATA, Unknown 83/85/86 expectations corrected (8083/10417 ms, 391000 ms, 470000 ms); `lib.rs` resolved keeping E3b/U2/U6/U5 appends |
| W16-10 — U6 UnknownSubtitle93–99 and 101 | delegated agent (`opencode/muse-ember-1.1-free`, session `ses_d6ad232daffeXvoZlYzzbfyMwQ`) + coordinator | DONE — merged `aaca1eb` | `unknown_subtitle_batch_u6.rs` (1843 lines, 32 tests): Unknown 93–99 and 101 (all writable; `.rtf` for 98/99/101); registry appended after U2; after U5 merge registry is 352 registrations (331 text, 21 binary), 314 writable, 38 read-only, 350 distinct of 429 (79 remain); `subtitle-formats` lib 1506 tests |
| W16-12 — Wave 16 merge gate and hosted red recovery | coordinator | DONE — merged `b42b2cd`, hosted CI `50705152796` 13/13 | branches: U5 `0b2a107` merged into `aaca1eb` on `engineering/wave12-integration`; desktop `writer_for_extension` (`.stl` binary-first, `.ssa`/`.dfxp` aliases, text-first then binary fallback) and `ctm` dialog filter; capability matrix regenerated (352/331/21/314/38, 350 distinct, 79 remain) with desktop-mirroring resolver; local `cargo test -p subtitle-formats -p testing -p subtitle-edit-desktop` 1824 passed, fmt/check/clippy/doc clean; hosted CI `50705152796` at `b42b2cd` 13/13 green (closes red run `50677108233` on `media-ocr` and three `test` jobs) |
| W16-11 — U7 unknown batch | delegated agent (`opencode/subq-savant-1.4-free`, session `ses_d6ad232d6ffer3QY1zYOOSzmNL`) | IN_PROGRESS | worktree `/tmp/opencode/w16-formats-u7` |

| W16-13 — SAMI YouTube and capability-matrix reconciliation | coordinator | DONE — `2755b17` | `SamiYouTube` registered after the SAMI variants (`sami.rs`, `lib.rs`); base `Sami` rejects the closed `</SYNC>` form while `SamiModern`/`SamiAvDicPlayer`/`SamiYouTube` accept open and closed forms via `detects_any_form`; matrix `csharp_identifier` map fixed (`SAMI`→`SAMI`, `Netflix IMSC 1.1 Japanese`→itself, `Scenarist Closed Captions`→itself) and 35 `AUDIT/FEATURE_PARITY.md` names reconciled; `FINALDRAFTTEMPLATE2`/`Idx`/`Smil30` remain unregistered to match the active C# `AllSubtitleFormats`; `AUDIT/FORMAT_CAPABILITY_MATRIX.json` regenerated to 353 registrations (332 text, 21 binary), 315 writable, 38 read-only, 353 distinct identifiers of 429 (76 remain; no duplicates); the eight remaining `<see Name property>` rows are helper classes only; local workspace gate 2500 passed / 0 failed over 65 result lines (subtitle-formats lib 1507, matrix 2, fixtures 11, scc 28, registry 4, desktop 268), fmt/check/clippy/rustdoc clean; 353/353/0/2500 row counts reconciled in README, CHANGELOG, docs/USER_GUIDE.md and AUDIT/* |
| W16-14 — M2 misc formats batch | delegated agent + coordinator (worktree `/tmp/opencode/w16-formats-m2`) | DONE — `4d6a29a`, merged `93bccab` | `misc_formats_m2.rs` (2870 lines, 22 tests): text Grid 608 (`.g608`), InqScribe 1.1 (`.inqscr`), nVivo transcript (`.txt`), Otter AI transcription (`.txt`), PE2 (`.txt`), Smart Titler (`.tek`), TED Caption 2.0 (`.ted`, read-only), Titra (`.txt`), Zero G (`.zeg`); binary TSB4 (`.sub`, read-only) and Wincaps W32 (`.w32`, read-only); `lib.rs` registers Grid 608 before SubRip, PE2 before TmPlayer, the rest appended, binary TSB4/WinCaps32 appended; matrix regenerated to 364 registrations (341 text, 23 binary), 323 writable, 41 read-only, 364 distinct identifiers of 429 (65 remain; no duplicates); `capability_matrix.rs` `READ_ONLY` gains `TED Caption 2.0`, `TSB4`, `Wincaps W32` and constants become 364/341/23/323/41; hosted CI `50709610755` at `aee9465` 13/13 green before the merge |
| W16-15 — U3 unknown batch | delegated agent (worktree `/tmp/opencode/w16-formats-u3`) + coordinator | DONE — `3700ba8`, merged `bfe83af` | `unknown_subtitle_batch_u3.rs` (2446 lines, 35 tests): Unknown 59–69 (11 writable text formats), appended after M2; module header records the C# divergences (no `AutoBreakLine` reflow, 23.976 frame clock, ASCII matchers, UTF-16 suffix length, clock clamping, hand-written XML reader for 67) |
| W16-16 — U4 unknown batch | delegated agent (worktree `/tmp/opencode/w16-formats-u4`) + coordinator | DONE — `1f37c73`, merged `37b38f5` | `unknown_subtitle_batch_u4.rs` (2804 lines, 11 tests): Unknown 70–80 (11 writable text formats), appended after U3; module header records the C# divergences (23.976 frame arithmetic, tag round-trip, derived end times, hand-written XML readers for 76/78, fixed-prefix alignment for 79, `//` line breaks for 80) |
| W16-17 — Belle Nuit subtitler | delegated agent (worktree `/tmp/opencode/w16-formats-belle`) + coordinator | DONE — `fe2fd3c`, merged `2726d81` | `belle_nuit.rs` (1257 lines, 20 tests): `BelleNuitSubtitler` (`Belle Nuit Subtitler`/`.stp`, writable text), appended last; plist-style `titlelist`, `/tc` clocks, style-to-ASS alignment mapping, XML entities and italic repair; conflicts in `lib.rs` resolved keeping U3, U4 then Belle at the tail; `DIALOG_SUBTITLE_EXTENSIONS` gains `stp`; matrix regenerated to 387 registrations (364 text, 23 binary), 346 writable, 41 read-only, 387 distinct identifiers of 429 (42 remain; no duplicates); `capability_matrix.rs` constants become 387/364/23/346/41 |
| W16-18 — U3/U4/Belle closeout, matrix, dialog filter and docs | coordinator | DONE — closeout commit on `engineering/wave12-integration` | merged `3700ba8` (`bfe83af`), `1f37c73` (`37b38f5`) and `fe2fd3c` (`2726d81`): U3 `Unknown 59`–`69` (2446 lines, 35 tests), U4 `Unknown 70`–`80` (2804 lines, 11 tests), Belle Nuit Subtitler `.stp` (1257 lines, 20 tests); matrix regenerated to 387 registrations (364 text, 23 binary), 346 writable, 41 read-only, 387 distinct C# identifiers of 429 (42 remain; no duplicate identifiers); `capability_matrix.rs` constants 387/364/23/346/41; `DIALOG_SUBTITLE_EXTENSIONS` gains `stp`; fixed `belle_nuit.rs` private rustdoc link; docs reconciled across README/CHANGELOG/USER_GUIDE/AUDIT; closeout local gate fmt/check/clippy/rustdoc exit 0 and `cargo test --workspace --locked` 2588 passed, 0 failed, 0 ignored over 65 result lines (desktop 268, subtitle-formats lib 1595, matrix 2, fixtures parity 11, scc parity 28, `registry_round_trip` 4; logs `/tmp/opencode/w16_closeout_*`); hosted CI `50833445302` at base `0cb1763` 13/13 and Security `50833498488` 5/5 green |
| W17-01 — Named formats B (GpacTtxt, Dost, Drtic, Eeg708, Footage, Fte) | delegated agent (`opencode/big-pickle`, session `ses_d666e89a8ffevbIeMDpDmczBTR`) + coordinator | DONE — `ebf13a3`, cherry-picked `342832e` on `engineering/wave12-integration` | `named_formats_w17_b.rs` (1444 lines, 11 tests): GPAC TTXT (`.ttxt`), DOST (`.dost`, read-only — C# `ToText` returns `"Not implemented"`), Drtic (`.dtc`, delegates MicroDvd and emits `[JRT2: n 0 ]` header), EEG 708 (`.xml`), Footage (`.txt`, rejects TimelineFootageAscii claims), FTE (`.fte`, path-reading cp1252 73-byte records, read-only — C# throws `NotImplementedException`); `microdvd.rs` helpers widened to `pub(crate)` (visibility only); appended at the registry tail in C# order; matrix regenerated to 393 registrations (370 text, 23 binary), 350 writable, 43 read-only, 393 distinct C# identifiers of 429 (36 remain; no duplicates); `capability_matrix.rs` constants 393/370/23/350/43 and `READ_ONLY` gains `DOST`, `FTE`; `registry_round_trip.rs` `READ_ONLY_TEXT_FORMATS` gains `DOST`, `FTE`; `DIALOG_SUBTITLE_EXTENSIONS` gains `dost`, `dtc`, `fte` (`ttxt`, `txt`, `xml` already present); local subtitle-formats lib 1606 passed, matrix 2 passed, registry round-trip 4 passed, desktop dialog filter test passed |
| W17-02 — CANVASs SSTG1 and read-only Jet database reader | delegated agent (`opencode/muse-ember-1.1-free`, session `ses_d665bdb43ffejtStD4fX4fBlBo`) + coordinator | DONE — `ac20bfd`, cherry-picked `0aedd82` on `engineering/wave12-integration` | `jet_database.rs` (930 lines, 7 tests) and `canvass_sstg1.rs` (748 lines, 9 tests) plus fixture `tests/fixtures/sample_SSTG1.sdb` (405504 bytes): read-only Jet 4 database reader and read-only binary CANVASs SSTG1 (`CANVASs SSTG1`/`.sdb`, `BinarySubtitleFormat`, `to_bytes` returns `SerializeFailed` as C# `ToText` returns `"Not supported!"`, `is_mine_bytes` mirrors C# filename/length/signature/trial); registered last in `BinaryFormatRegistry::all()`; matrix regenerated to 394 registrations (370 text, 24 binary), 350 writable, 44 read-only, 394 distinct C# identifiers of 429 (35 remain; no duplicates); `capability_matrix.rs` constants 394/370/24/350/44 and `READ_ONLY` gains `CANVASs SSTG1`; `registry_round_trip.rs` `READ_ONLY_BINARY_FORMATS` gains `CANVASs SSTG1`; `DIALOG_SUBTITLE_EXTENSIONS` gains `sdb` |
| W17-03 — Named formats A (AbcIViewer, AdobeAfterEffectsFtme, Cappella, CaptionAssistant, CaptionsInc) | delegated agent (`opencode/muse-ember-1.1-free`) + coordinator | DONE — `134685f`, cherry-picked `7c07022` on `engineering/wave12-integration` | `named_formats_w17_a.rs` (1949 lines, 25 tests): `AbcIViewer` (`ABC iView`/`.xml`), `AdobeAfterEffectsFtme` (`Adobe After Effects ft-MarkerExporter`/`.xml`), `Cappella` (`Cappella`/`.detx`), `CaptionAssistant` (`Caption Assistant`/`.cac`) and `CaptionsInc` (`Caption Inc`/`.cin`, read-only path-reading text format; writer returns `SerializeFailed` as C# `ToText` returns `"Not supported!"`), appended at the registry tail in C# order; module header records the C# divergences (23.976 default clock, 24 ms gap, 8000 ms cap, CPS 15.0, `\n` newlines, `LoadFailed` policy); matrix regenerated to 399 registrations (375 text, 24 binary), 354 writable, 45 read-only, 399 distinct C# identifiers of 429 (30 remain; no duplicates); `capability_matrix.rs` constants 399/375/24/354/45 and `READ_ONLY` gains `Caption Inc`; `registry_round_trip.rs` `READ_ONLY_TEXT_FORMATS` gains `Caption Inc`; `DIALOG_SUBTITLE_EXTENSIONS` gains `cac`, `cin`, `detx`; local `named_formats_w17_a` 25 passed, matrix 2 passed, registry round-trip 4 passed; clippy `-D warnings` clean and rustfmt applied |
| W17-04 — Word .doc/.docx document readers (helper module) | delegated agent (`opencode/muse-ember-1.1-free`) + coordinator | DONE — `624b2d5` on `w17/word-reader`, cherry-picked on `engineering/wave12-integration` | `word_document_reader.rs` (2246 lines, 19 tests): real OLE2 compound-file `.doc` reader (`WordDocumentReader.cs` parity: FIB checks, CLX piece table, Cp1252/UTF-16, `ToLines`) and `.docx` reader (`WordDocxReader.cs` parity: ZIP central directory stored/deflate via `miniz_oxide 0.9.1`/`adler2 2.0.1`, bounds-checked XML tokenizer, paragraphs/tables/deletions/fields); public API `is_word_document`, `is_docx`, `get_lines`, `get_docx_lines`, `get_text`, `to_lines`; helper only, no format registration; first attempt (NVIDIA small model) rejected as a stub before relaunch; local gate fmt/check/clippy/rustdoc exit 0 and `cargo test --workspace --locked` 2659 passed, 0 failed, 0 ignored over 65 result lines |
| W17-05 — Blu-ray TextST reader | delegated agent (`opencode/muse-ember-1.1-free`) + coordinator | DONE — `7976d18` on `w17/formats-textst`, cherry-picked on `engineering/wave12-integration` | `textst.rs` (1574 lines, 27 tests): `TextSt` (`Blu-ray TextST`/`.m2ts`, read-only text format; writer returns `SerializeFailed` as C# `ToText` throws `NotImplementedException`): palette/standard/region/user styles, `0x81` style segment and `0x82` presentation segment (style parser order `id,Y,Cr,Cb,T`), MPEG-2 PES and M2TS loaders with a 50 MiB cap; registered last after `CaptionsInc`; `DIALOG_SUBTITLE_EXTENSIONS` gains `m2ts`; `registry_round_trip.rs` `READ_ONLY_TEXT_FORMATS` gains `Blu-ray TextST`; matrix regenerated to 400 registrations (376 text, 24 binary), 354 writable, 46 read-only, 400 distinct C# identifiers of 429 (29 remain; no duplicates); `capability_matrix.rs` constants 400/376/24/354/46 and `READ_ONLY` gains `Blu-ray TextST`; local textst 27 passed, matrix 2 passed, desktop dialog filter 1 passed, registry round-trip 4 passed |
| W17-06 — Unknown 37–47 (U1) | coordinator (delegated U1/U7/ARIB attempts produced no usable output) | DONE — `4b2b55c` module + wiring closeout on `engineering/wave12-integration` | `unknown_subtitle_batch_u1.rs` (2276 lines, 25 tests): `Unknown 37`–`Unknown 47`, 11 writable text formats (`.rtf`, `.txt`, `.rtf`, `.txt`, `.txt`, `.txt`, `.xml`, `.txt`, `.rtf`, `.pst`, `.txt`), appended at the registry tail in C# order after `Blu-ray TextST`; shared RTF/line helpers in `unknown_subtitles_a.rs` widened to `pub(crate)`; `DIALOG_SUBTITLE_EXTENSIONS` gains `pst`; matrix regenerated to 411 registrations (387 text, 24 binary), 365 writable, 46 read-only, 411 distinct C# identifiers of 429 (18 remain; no duplicates); `capability_matrix.rs` constants 411/387/24/365/46; module 25 passed, registry test 1718 total passed, matrix 2 passed, registry round-trip 4 passed |

| W17-07 — ARIB B-36 reader with B24 decoder | coordinator | DONE — `fe47fee` module, wired in `b5c573e` on `engineering/wave12-integration` | `arib_b24.rs` (10815 lines) ports `AribB24Decoder.cs`/`AribB24Tables.cs`; `arib_b36.rs` (1253 lines) ports `AribB36.cs` as a read-only path-reading `.1HD`/`.2hd`/`.1sd`/`.2sd` text format (`SerializeFailed` as C# `ToText` throws `NotImplementedException`), registered after `Unknown 47`; matrix regenerated in the closeout commit to 418 registrations (394 text, 24 binary), 371 writable, 47 read-only, covering 418 distinct C# identifiers of 429 (11 remain; no duplicates); `READ_ONLY` gains `ARIB`; local gate at `b5c573e` 2782 passed, 0 failed, 0 ignored |
| W17-08 — Unknown 103–108 (U7) and Wave 17 closeout | coordinator | DONE — `a6b5b7d` module, wired in `b5c573e` on `engineering/wave12-integration` | `unknown_subtitle_batch_u7.rs` (1902 lines, 28 tests) ports `UnknownSubtitle103.cs` … `UnknownSubtitle108.cs`, registered at the registry tail after ARIB B-36 in C# order; `capability_matrix.rs` constants 418/394/24/371/47; `READ_ONLY` gains `ARIB`; `DIALOG_SUBTITLE_EXTENSIONS` gains `1HD` and the earlier Wave 17 extensions; docs updated in `AUDIT/CURRENT_STATE.md`, `CHANGELOG.md` and `README.md`; the 11 remaining identifiers are 8 C# helper/base identifiers and 3 implemented-but-intentionally-unregistered formats |
| W18-01 — Audit reconciliation (D-016 closed, D-053 sort item, D-018 playback wiring) | coordinator | DONE — `7aaaed2` on `engineering/wave12-integration`; hosted CI `50952354809` 13/13 green at `b740641` | `AUDIT/DEFECT_REGISTER.md` records D-016 FIXED (418 of 429; no registered C# format remains), D-053 sort item closed (desktop Sort by start time via `subtitle_engine::sort`, one undo step, no retiming, test `the_sort_command_reorders_the_document_and_undoes_in_one_step`), and D-018 playback transport wiring (`0f515f0` plus desktop play/pause/stop/seek with discovered `aplay`/`paplay`/`pw-play` sink or `NullAudioSink`; audible output on real hardware unverified); stale snapshots in `CURRENT_ENGINEERING_BASELINE.md`, `CURRENT_STATE_REPORT.md`, `SUBTITLE_FORMATS_PROGRESS.md`, `FEATURE_PARITY.md`, `RELEASE_READINESS.md`, `TECHNICAL_DEBT.md`, `UPDATED_ROADMAP.md`, `MASTER_COMPLETION_PLAN.md`, `docs/USER_GUIDE.md`, `README.md` and `CHANGELOG.md` carry Wave 18 superseding notes |
| W18-02 — Real TTS verification and hosted strict CI | coordinator | DONE — `7aaaed2` on `engineering/wave12-integration`; hosted CI `50952354809` 13/13 green at `b740641` | `crates/tts-engine/tests/synthesizer_integration.rs` discovers the local synthesizer, runs `--version`, synthesizes English and Arabic text and asserts RIFF/WAVE output (passed locally under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` against `espeak-ng 1.52.0`); `.github/workflows/ci.yml` `media-ocr` installs `espeak-ng`, records its version, requires it on `PATH`, excludes only `asr-engine` from the strict run and runs `cargo test -p asr-engine --locked` separately; hosted CI `50952354809` at `b740641` 13/13: `media-ocr` installed and version-proved `espeak-ng`, strict suite 2728 passed, 0 failed, 0 ignored over 64 result lines including `real_synthesizer_writes_english_and_arabic_wav`, `asr-engine` 55 passed |
| W18-03 — Deterministic missing-backend tests via private seams | coordinator | DONE — `7aaaed2` on `engineering/wave12-integration`; local gate re-run at `b740641` 2783 passed, 0 failed, 0 ignored; hosted CI `50952354809` 13/13 green | `tts-engine::synthesize_with`/`synthesize_subtitle_with`, desktop `speech::synthesize_with` and `asr_engine::transcribe_with` private seams make the missing-backend tests deterministic when `espeak-ng` is installed; local gate: fmt/check/clippy/rustdoc exit 0; `cargo test --workspace --locked` 2783 passed, 0 failed, 0 ignored over 66 result lines; security: `cargo audit` exit 0 (2 allowed warnings), `cargo deny check` exit 0, gitleaks 424 commits / 12.03 MB no leaks |

| W18-04 — Deterministic blocking-task cancellation test and CI verification | coordinator | DONE — `b740641` on `engineering/wave12-integration`; hosted CI `50952354809` 13/13 green | `apps/desktop/src/app.rs` `a_cancelled_blocking_task_keeps_the_generic_message` now uses a current-thread runtime with `max_blocking_threads(1)` and a channel-gated blocker; the queued task is aborted and the blocker released before the join handle is awaited, so the join always sees the cancellation error (the empty closure could finish first on macOS, failing hosted run `50935339004` at `7aaaed2`); hosted CI `50952354809` at `b740641` completed success 13/13 (`fmt`, `check`/`clippy`/`test` on Ubuntu/Windows/macOS, `desktop`, `benchmark`, `media-ocr`), after 12/13 at `7aaaed2`; local re-gate at `b740641`: fmt/check/clippy/rustdoc/test all exit 0, `cargo test --workspace --locked` 2783 passed, 0 failed, 0 ignored over 66 result lines, both the TTS integration test and the deterministic cancellation test pass; error-memory recorded (test/tokio-testing) |
| W18-05 — Real whisper.cpp v1.9.6 ASR contract repair and verification | coordinator | DONE — `32b75e7` on `engineering/wave12-integration`; hosted CI `51425099897` 13/13 green in attempt 2 after rerunning the cancelled unacquired `clippy (macos-latest)` job | Built upstream `whisper.cpp` v1.9.6 locally (`/tmp/opencode/whisper/whisper.cpp-1.9.6/build/bin/whisper-cli`, models `ggml-tiny.bin`/`ggml-base.bin`) and ran it through `asr-engine`: exposed D-104 (sidecar `speech.json` vs real `speech.wav.json`, missing `-sow`, fake-schema JSON). `32b75e7` fixes the sidecar path, adds `-sow` with `-ml 1`, parses `transcription[].{text, offsets:{from,to}}` (f64 ms) with `serde_json`, skips blank/offset-less entries, returns empty on malformed JSON, updates fake scripts and adds `fake_whisper_gets_word_split_flags_and_whisper_sidecar_name`; adds `crates/asr-engine/tests/real_whisper_integration.rs` plus fixture `speech.wav` (125,646 bytes, SHA-256 `9beb9eff...f26e897`), which passes with tiny (6.91s) and base (3.01s) models and skips loudly without env; strict mode exits 101 when missing. Local gate at `32b75e7`: fmt/check/clippy/rustdoc exit 0, `cargo test --workspace --locked` **2786 passed, 0 failed, 0 ignored over 67 result lines** (strict media-ocr-equivalent 2728 plus `asr-engine` 58), audit exit 0 (2 allowed warnings), deny exit 0, gitleaks 428 commits / 12.13 MB and ~1.02 GB worktree no leaks; D-104 FIXED, D-094/D-017 updated, D-025 remains BLOCKED |

| W18-06 — Windows parallel-test temp-name collision fix | coordinator | DONE — `d32898f` on `engineering/wave12-integration`; hosted CI `51435388222` 11/13 success, 2 cancelled, 0 failed | Hosted run `51430781003` at `10216d6` failed `test (windows-latest)` (`word_document_reader::tests::binary_doc_encrypted_or_bad_fib_returns_none`: shared temp path from `SystemTime` nanos). `d32898f` uses a process-wide `AtomicUsize` counter in `write_temp`, `tts-engine::tests::tmp_dir` and `named_formats_w17_b::tests::tmp_path` (3 files, +14/-15); the Windows job then passed including that test. Local gate at `d32898f`: fmt/check/clippy/rustdoc exit 0, `cargo test --workspace --locked` 2786 passed, 0 failed, 0 ignored over 67 result lines, audit exit 0 (2 allowed warnings), deny exit 0, gitleaks 430 commits / 12.17 MB and 1.02 GB dir no leaks. `51435388222`: attempt 1 10/13 with three macos jobs unacquired; attempts 2–3 gained `test (macos-latest)` but `check (macos-latest)` and `clippy (macos-latest)` were cancelled without runner acquisition across attempts 1–3; no job failed |

### Wave 19 — macOS CI consolidation, D-028 HTTPS proof, D-025 Arabic ASR measurement

Branch `engineering/wave12-integration` continues from `d32898f` (draft PR #43).

| Task | Owner | State | Evidence |
|---|---|---|---|
| W19-01 — macOS CI consolidation and hosted verification | coordinator | DONE — `e2e10c9`; hosted runs `51462583003` at `1ba9a51` (proved `macos` green; 10/11, `media-ocr` log guard) and `51466631745` at `376580d` (11/11 green) | `.github/workflows/ci.yml` replaces the three `macos-latest` matrix legs with one `macos` job running clippy `-D warnings`, check and the workspace test suite (8 job definitions / 11 job instances). `main` branch-protection required contexts updated from 12 to 10 (`macos` replaces `check`/`clippy`/`test (macos-latest)`, app_id 15368; pre-change payload `/tmp/opencode/w19-protection-before.json`). Run `51455590624` at `e2e10c9`: 10/11 success, `macos` cancelled unacquired after ~15 min, 0 failed. Run `51462583003` at `1ba9a51`: 10/11 success, 0 cancelled; `macos` started 23:31:55Z and succeeded 23:36:55Z (only `media-ocr` failed on its `skipping the` guard catching the opt-in D-028 message). Run `51466631745` at `376580d` (code `67cb620`): **11/11 jobs success, 0 failed, 0 cancelled**; `macos` passed 23:51:41Z → 23:54:35Z (2m54s) and `media-ocr` passed 23:46:43Z → 23:48:09Z with no `skipping the` line. |
| W19-02 — D-028 external HTTPS download and Range-resume proof | coordinator | DONE — `5a1e738`, message fix `67cb620` | `crates/model-manager/src/http_source.rs` adds opt-in `an_external_https_download_works_when_configured` (`SUBTITLE_RUST_EXTERNAL_HTTPS_URL`): downloads a public HTTPS fixture through `HttpRangeSource`/`Downloader`, resumes from midpoint, checks tail bytes. Passed against raw.githubusercontent.com README (26,666 bytes): 1 passed in 0.90 s, re-confirmed at `22fb52f` (1 passed, 5.86 s) and at `67cb620` with the guard-safe message (1 passed, 6.02 s); offline `cargo test -p model-manager --locked` 45 passed. D-028 FIXED; default suite stays offline. |
| W19-03 — D-025 Arabic ASR measurement on FLEURS `ar_eg` | coordinator | DONE — `22fb52f` | `crates/asr-engine/examples/evaluate_arabic.rs` drives `WhisperCli` over the first 30 rows of pinned FLEURS `ar_eg` test split (revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC-BY-4.0, 341.5 s) through locally built whisper.cpp `1.9.6-dev` `whisper-cli` (`-l ar -sow -ml 1 -t 4`). `ggml-base.bin`: strict WER 53.8983%, normalized WER 44.3316%, strict CER 17.2120%, normalized CER 13.7168%, 30/30 clips, 259.73 s; `ggml-tiny.bin`: 64.4068% / 57.0220% / 23.3312% / 19.6052%, 30/30 clips, 298.06 s. Independent Python Levenshtein recomputation matched all aggregate counts. Results, manifest, per-clip reports and README under `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`. D-025 FIXED; both models trail CrispASR baselines; one dialect, 30 of 428 clips, hosted CI cannot run whisper-cli. |
| W19-04 — Wave 19 local gate, docs and record | coordinator | DONE — `67cb620` + docs `1ba9a51` and follow-up | Local gate at `67cb620`: fmt, check, clippy `-D warnings`, rustdoc `-D warnings`, `cargo test --workspace --locked` exit 0, **2787 passed, 0 failed, 0 ignored over 67 result lines** (`/tmp/opencode/w19-gate-67cb620.log`; identical count at `22fb52f` in `/tmp/opencode/w19-gate.log`; one more than 2786 for the new D-028 opt-in test); gitleaks git 434 commits / 12.32 MB and dir 1.02 GB no leaks at `22fb52f`. Docs updated: README, CHANGELOG, USER_GUIDE, DEFECT_REGISTER, ASR_BENCHMARKS, ASR_ENGINE_EVALUATION, CURRENT_STATE, IMPLEMENTATION_STATUS, RELEASE_READINESS, TECHNICAL_DEBT, UPDATED_ROADMAP, MASTER_COMPLETION_PLAN, CURRENT_ENGINEERING_BASELINE, CURRENT_STATE_REPORT, AGENT_TASK_REGISTRY and AGENT_EXECUTION_LOG. |
| W19-05 — media-ocr guard-safe D-028 message | coordinator | DONE — `67cb620` | Hosted run `51462583003` failed `media-ocr` only because its strict-run log guard greps `skipping the` and the opt-in D-028 test printed that phrase when unset. `67cb620` changes the message to `external HTTPS model download test not run: ...`; default `model-manager` tests 45 pass without the phrase and the live HTTPS proof passes 1 test in 6.02 s. Error memory row 402 saved. |
| W19-06 — Wave 19 final hosted green verification | coordinator | DONE — `376580d` | Hosted run `51466631745` (PR #43) at `376580d` (code `67cb620`): **11/11 jobs success, 0 failed, 0 cancelled**; `macos` passed 23:51:41Z → 23:54:35Z (2m54s), `media-ocr` passed 23:46:43Z → 23:48:09Z with no `skipping the` line; all 11 required contexts green; non-required external SonarCloud check still fails (D-032 PARTIAL). Evidence `/tmp/opencode/w19-run-51466631745-final.json`. |

### Wave 21 — Blocker resolution and project completion (2026-12-26)

Branch `engineering/wave21-integration` from `d412c9a`; Wave 20 audit snapshot
`9ad5efa` kept unchanged. Status vocabulary in `AUDIT/WAVE21_BLOCKER_REGISTRY.md`.

| Task | Owner | State | Evidence |
|---|---|---|---|
| W21-01 — Forced-alignment rewrite + real Arabic whisper test (D-094, D-017) | coordinator | DONE local — `PARTIALLY_RESOLVED` overall | `crates/forced-alignment/src/lib.rs` language-aware alignment/Arabic normalization/confidence refusal/interpolation; 15 crate tests (8 new); real test `real_whisper_cli_aligns_an_arabic_transcript` passed 7.73 s with whisper.cpp v1.9.6 + `ggml-base.bin`; fixture `arabic.wav` 99,884 bytes SHA-256 `ff597b01c194b9f3adfab81a2e08c88ab333392aa2fef68c7c6f9066a0f2e12d`. No desktop/CLI wiring in Wave 21 (CLI `align` wired in `1892565`; desktop speech panel wired post-Wave-21 in PR #54, `a713925`). |
| W21-02 — Local translation adapter + local-first pipeline (D-024-adjacent, D-017) | coordinator | DONE local — `PARTIALLY_RESOLVED` | `crates/local-providers/src/translation.rs` (1,031 lines, 13 tests) `LlamaCompletion` strict process adapter; `translate_subtitle_local_first` 7 new tests (translation-engine 19); real CPU probe `/usr/bin/llama-completion` 8681 + Qwen2.5-1.5B GGUF → `مرحبا، صديقي.` (`elapsed_seconds=8`); library-level only, no paid inference (CLI `translate` wired in `1892565`; desktop AI panel Local provider wired post-Wave-21 in PR #56, `40a6c1d`). |
| W21-03 — Unsigned Linux `.deb` packaging + release workflow integration (D-019, D-033) | coordinator | PARTIAL — D-019 `PARTIALLY_RESOLVED`; D-033 `BLOCKED_EXTERNAL_AUTHORIZATION` | `scripts/build_linux_deb.sh`, `scripts/verify_linux_deb.sh`, `packaging/linux/subtitle-edit.desktop`, `.github/workflows/release.yml`; local arm64 artifact 57,425,608 bytes SHA-256 `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad`, dpkg/desktop/CLI/Xvfb checks passed; hosted dry runs built/uploaded `subtitle-edit-linux-deb` (`51992493492`, `51995270477`, `51996055721`, `51998580954`); `51996055721` built all four targets + SBOM then validation failed at SIGPIPE `.deb` check (fixed `cd4bfdf`); patched dry run `51998580954` completed **success 6/6** (all builds, `sbom`, validation 19:49:49Z). Unsigned; no tag/release. |
| W21-04 — APP-04 dialog focus restoration, APP-05 classification, Phase 2.5 matrix | coordinator | APP-04 `IMPLEMENTED_UNVERIFIED`; APP-05 `BLOCKED_TECHNICAL`; Phase 2.5 `PARTIAL` | `a11y::dialog_return_target` + `app.rs::focus_after_dialog` at 9 blocking `rfd` sites; 2 new desktop tests (301). No live region/AccessKit in Iced 0.14, no screen reader/AT-SPI; no platform GUI session; `AUDIT/WAVE21_PHASE25_MATRIX.md`. |
| W21-05 — Playback transport local evidence (D-018) | coordinator | `RESOLVED_VERIFIED` panel/transport; hardware audibility unverified | `media.rs` real ffmpeg→player-child PCM loopback; `playback.rs` default-sink selection + pause/resume child tests; desktop 301 passed; no `/dev/snd`. |
| W21-06 — Hosted Arabic benchmark workflow + validator (D-025 follow-on) | coordinator | `RESOLVED_VERIFIED` (hosted benchmark job; 30-clip scope) | `.github/workflows/arabic-benchmark.yml` + `scripts/verify_arabic_benchmark.py`; pinned whisper.cpp v1.9.6, FLEURS `ar_eg`, base model hashes; validator passed local Wave 19 base/tiny reports, rejected 29-clip negative (exit 1); hosted runs passed `51992279769` (`56ff2d6`), `51995257163` (`dd30c0a`), `51996018626` (`6c9bd4c`), `51998569771` (`cd4bfdf`) with `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 model='ggml-base.bin'`. Not a general Arabic accuracy certification. |
| W21-07 — Final local gate and static checks | coordinator | DONE local | Gate `/tmp/opencode/wave21-final-gates.log`: fmt/clippy/check/rustdoc/build/deb verify/workspace tests = **2851 passed, 0 failed, 0 ignored, 68 lines**; scripts `bash -n`/`py_compile`/YAML/`desktop-file-validate`/`git diff --check` passed (`/tmp/opencode/wave21-validator-final.log`); gitleaks git 503 commits / 20.33 MB and dir 11.19 MB no leaks. |
| W21-08 — Supply-chain audit/deny refresh (D-030, D-055) | coordinator | offline cached and online refreshed PASSED; D-030/D-055 `BLOCKED_EXTERNAL_RESOURCE` | Offline `cargo audit --file Cargo.lock --no-fetch` exit 0 (2026-12-23 cached DB, 2 allowed warnings) and `cargo deny --offline check` exit 0; online `cargo audit --file Cargo.lock` exit 0 (DB commit `bc59f0e1…` dated 2026-12-24, 1,691 advisories, 451 dependencies; `/tmp/opencode/wave21-audit-online.log`) and online `cargo deny check` exit 0 (`/tmp/opencode/wave21-deny-online.log`, same hash as offline log); hosted Security `audit`/`deny` jobs passed. No dependency change. |
| W21-09 — Push / PR / hosted CI / remote sync | coordinator | `RESOLVED_VERIFIED` (after connectivity returned) | GitHub connectivity recovered; branch `engineering/wave21-integration` pushed; PR #48 OPEN (base `main@d412c9a`); hosted runs executed for `56ff2d6`, `dd30c0a`, `6c9bd4c`, `cd4bfdf`: CI `51998569786` success 11/11 (incl. `macos` 19:42:25Z), Arabic benchmark `51998569771` success, Security `51998589677` success 5/5 (`codeql` 19:53:33Z), Release `51998580954` success 6/6 incl. validation. Earlier outage (`curl` exit 28, `git ls-remote` exit 124) recorded in `AUDIT/AGENT_EXECUTION_LOG.md`. |
| W21-10 — Wave 21 audit docs, handoff, error memory | coordinator | DONE local | `AUDIT/WAVE21_{BLOCKER_REGISTRY,FINAL_REPORT,PHASE25_MATRIX}.md`, `AUDIT/{SESSION_CONTINUITY,ENGINEERING_DECISIONS,INTEGRATION_STATE}.md`; README/CHANGELOG updated; Wave 20 audits unchanged; fresh `cargo audit`/`cargo deny` online evidence + ADR-W21-10..15 recorded; error DB 422 rows; root/worktree handoff updated atomically with backups. |
| W21-11 — Hosted-fix commits (`dd30c0a`, `6c9bd4c`, `cd4bfdf`, `5e8f408`) | coordinator | DONE — pushed | `dd30c0a` fixed first hosted CI failures and SonarCloud annotations (unix cfg helpers, stdout-cap ordering, `ci.yml` strict exclusion, stdin JSON validator, HTTPS curls, USER_GUIDE); `6c9bd4c` dropped Windows-unused `File` import (Windows clippy); `cd4bfdf` fixed release validation `.deb` content check SIGPIPE; `5e8f408` serialized the 10 fake-script translation tests with a `#[cfg(unix)]` mutex (`ETXTBSY` race seen on `322a635` `media-ocr`, error DB 423 rows). Hosted `cd4bfdf` re-runs: CI 11/11 success, benchmark success (`51998569771`), Release success 6/6 (`51998580954`), Security 5/5 (`51998589677`). |
| W21-12 — Docs-only head `322a635` observations and test-race repair | coordinator | DONE — pushed | `322a635` benchmark `52000536118` success 20:00:59Z; CI `52000536122` cancelled (9 success; `media-ocr` failed on `ETXTBSY`; `macos` cancelled 20:05:14Z). Root cause/fix recorded in error memory id `86ae963b-7d26-4da7-80ad-82bef8a1fe4e` (total 423) + ADR-W21-16; `5e8f408` local fmt/clippy/5× `local-providers` tests/workspace 2851 tests PASSED; hosted CI `52001463964` success 11/11 (incl. `media-ocr` 20:06:48Z) and benchmark `52001463968` success 20:08:54Z. Final docs-only commit refreshes audit files and handoff with hosted results. |
| W21-13 — CLI wiring for forced alignment and local-first translation (D-017, D-094) | coordinator | DONE — pushed (`1892565`); D-017/D-094 remain `PARTIALLY_RESOLVED` | `apps/cli` gained `align` (local whisper.cpp forced alignment, keeps transcript wording, timings from `whisper-cli`, default `<audio stem>.aligned.srt`, paired `--whisper-cli`/`--whisper-model` + env/PATH fallback, blank transcript refused, exit 0/2) and `translate` (local-first via `NoCloud` wrapper refusing cloud fallback, in-place default, `--format` requires `--output`, explicit error when runtime/model missing, exit 0/2). 5 files, +1127/−6. Local gate PASSED: fmt, workspace clippy `-D warnings`, check, rustdoc, `cargo test --workspace --locked` **2867 passed, 0 failed, 0 ignored, 68 lines** (CLI library 35 + `apps/cli/tests/cli.rs` 20, +16 net new). Real-tool smoke PASSED (`aligned.srt` 85 bytes SHA-256 `8dbb170b…a3c9b`; `translated.srt` 58 bytes SHA-256 `abe7eb8f…185bb`). Hosted: Arabic benchmark `52005209072` success 20:41:48Z; CI `52005209069` 10/11 jobs success, `macos` cancelled 20:51:33Z (runner not acquired; error memory id `6e79cf9e-505b-4827-afab-3bcb38722890`, total 425). ADR-W21-17. |
| W21-14 — PR #48 merge, root sync and merge-commit runs | coordinator | DONE — merged (`d811e41`) and synced | PR #48 merged at 21:02:45Z as `d811e41e8fc3f252f4376bd5c8d54c904de95311` after head `902424f` passed CI `52007674651` 11/11 (`macos` 21:00:59Z) and Arabic benchmark `52007674685`; root `/root/Downloads/subtitleedit-rust` checked out `main` and ff-merged `origin/main@d811e41`, preserving untracked `.opencode/state/`, `@agent-templates`, `SubtitleEdit`. `main@d811e41` Arabic benchmark `52008242064` success 21:07:06Z; CI `52008242083` failure only due to `macos` arm64 runner acquisition stall (cancelled 21:17:49Z zero steps; rerun cancelled 21:35:59Z; error memory `4af3f554-fd23-4958-b4c2-f721cebe8e04`, total 429). |
| W21-15 — CI macOS arm64 runner stall fix (PR #49) | coordinator | DONE — merged (`333714e`); `main` green | `f301717` pinned `.github/workflows/ci.yml` `macos` job to `runs-on: macos-15-intel` (job name/commands unchanged; ADR-W21-18); PR #49 checks all pass — CI `52012493285` success 11/11 with `macos` 10 steps 21:39:12Z–21:52:03Z, Arabic `52012493310` success, SonarCloud pass; merged 21:53:16Z as `333714e`; root synced to `main@333714e`; `main@333714e` CI `52014124777` success 11/11 (`macos` 22:10:15Z) and Arabic `52014124719` success 21:56:23Z. |
| W21-16 — Post-Wave-21 maintenance merges (PR #51, #47, #46) and sync | coordinator | DONE — merged (`49b8b1b`, `38b3f0d`, `305d59c`); synced | PR #51 (`8ed0487`) retries `ETXTBSY` in `audio-engine` playback tests; PR #47 (`d49abe8`) bumps `rustls` to 0.23.49; PR #46 (`5069d02`) bumps `keyring` to 4.2.0 (default `v1` feature keeps the API, no source change). Each head passed CI 11/11 + Arabic + SonarCloud; merge runs: `49b8b1b` CI `52021824398`/Arabic `52021824412` success, `38b3f0d` CI `52022963080`/Arabic `52022963012` success, `305d59c` Arabic `52024022803` success and CI `52024022712` cancelled (10/11 success; `macos` cancelled when `main@2befea7` started). Root and active worktree synced to `main@2befea7`. |
| W21-17 — Paused-playback race root fix (PR #52) | coordinator | DONE — merged (`2befea7`); error memory updated | `49c410b` (`4af0b6d` after merging `main`): `wait_until` waits while paused instead of returning `Reached`, maps `Stopped`/`EndOfStream` to `Cancelled`, and the pause test waits for `!engine.is_running()` and asserts workers stop. Local fmt/clippy OK; `media-pipeline`/`audio-engine`/`video-engine` tests 83 + 28 + 63 passed. PR checks green (CI `52024184510` 11/11, Arabic `52024184531`, SonarCloud pass); merged 23:28:55Z; `main@2befea7` CI `52025016273` success 11/11 (`macos` 23:29:15Z–23:36:33Z) and Arabic `52025016323` success. Error-memory row `465aa528-da57-47ca-b96d-b7e032968495` updated (total 431). |
| W21-18 — SCC parity verification (PR #31 / `fix/scc-608-styles`) | coordinator | DONE — already in `main`; no merge needed | `fix/scc-608-styles` commits `b6fda92` + `d85fbbb` were never merged as a PR (PR #31 closed 2026-12-18), but `main` already contains `src/scc_html.rs`, `src/scc_letters.rs`, `src/scc_style.rs` and `tests/scc_csharp_parity.rs` byte-identical to `b6fda92`, plus the roll-up loader in `src/scc.rs`; D-046 stays `PARTIAL` for the documented pop-on writer and fallback refusals. Old `/tmp/opencode/scc-claim-*` worktrees are obsolete scratch copies. |
| W21-19 — Desktop forced alignment wiring (PR #54; D-017, D-094) | coordinator | DONE — merged (`a713925`); D-017/D-094 remain `PARTIALLY_RESOLVED` | `9f9ba22` (`feat(desktop): wire local forced alignment into the speech panel`, 6 files +715/−78): `forced_alignment::align_with_cancel` + cancellation test, `speech::Alignment`/`align_transcript`, desktop alignment state/handlers/panel with shared insert/replace path, English/Arabic locale keys, `forced-alignment` desktop dependency. Local gate: fmt, clippy, `cargo test --workspace --locked` PASSED; targeted desktop 308 + ui-components 43 + forced-alignment tests. PR #54 head CI `52031217531` 11/11 + Arabic `52031217524` success; SonarCloud external failed/cancelled (D-032, not required). Merged as `a713925` 2026-12-27T00:33:23Z; `main@a713925` CI `52032114105` 11/11 + Arabic `52032114011` success. Error-memory row `5033c79f-644d-49b7-8ca3-6ab6dc621562` added. |
| W21-20 — Desktop local translation wiring (PR #56; D-017, D-094) | coordinator | DONE — merged (`40a6c1d`); D-017/D-094 remain `PARTIALLY_RESOLVED` | `0233b36` (`feat(desktop): wire local translation into the AI panel`, 7 files +804/−135): `TranslationProviderKind::{{Cloud,Local}}` + `ai_provider`/`ai_llama_binary`/`ai_llama_model` preferences (trimmed, old-file default, round-trip test); `translate_cues_local` via `translate_subtitle_local_first` with `CancellableLocal` and `NoCloud` (no cloud fallback), 4096-byte per-cue limit, typed error mapping; AI panel Cloud/Local provider picker (Local hides cloud fields, no endpoint/consent/disclosure, blocking pool, independent `ai_local_cancel`, one undo step); `FocusTarget::AiLlamaBinary`/`AiLlamaModel`; 11 English/Arabic locale keys; 8 new desktop tests. Local gate: fmt, clippy, `cargo test --workspace --locked` PASSED (**2883 passed, 0 failed, 0 ignored, 68 result lines**; desktop 316, ui-components 43). PR #56 head CI `52037404401` 11/11 + Arabic `52037404335` success; SonarCloud external failed (D-032, not required). Merged as `40a6c1d` 2026-12-27T01:29:56Z; `main@40a6c1d` Arabic `52038262690` success and CI `52038262748` success 11/11 (01:38:22Z). Error-memory row `458d6310-80ca-48e1-abeb-511b27a31a95` (`clippy::needless_borrows_for_generic_args`, DB total 437). |

### Wave 22 task rows (2026-12-27, `main@16fa6e2`)

| Task | Owner | State | Evidence |
| --- | --- | --- | --- |
| W22-01 — Desktop forced alignment wiring (PR #54) | coordinator | COMPLETED — merged `a713925`; D-017/D-094 remain PARTIAL | Head `9f9ba22` 6 files +715/−78; CI `52031217531` 11/11, Arabic `52031217524`; desktop 308; error memory `5033c79f…`. |
| W22-02 — Post-alignment docs (PR #55) | coordinator | COMPLETED — merged `5491ff9` | Head `cd038b0` 8 files +184/−31; CI `52033286052`, Arabic `52033286099`, SonarCloud pass. |
| W22-03 — Desktop local translation wiring (PR #56) | coordinator | COMPLETED — merged `40a6c1d`; D-017/D-094 remain PARTIAL | Head `0233b36` 7 files +804/−135; CI `52037404401` 11/11, Arabic `52037404335`; 8 new tests, workspace 2883; error memory `458d6310…`. |
| W22-04 — Post-translation docs (PR #57) | coordinator | COMPLETED — merged `f1bbbf6` | Head `a83361a` 12 files +435/−139; CI `52039484386`, Arabic `52039484270`, SonarCloud pass. |
| W22-05 — Branding, icon set, wordmarks, NSIS artwork (PR #58) | coordinator | COMPLETED — merged `1ec32eb` | Head `c8fdd07` 23 files +169/−9 (SonarCloud path-traversal fix included); CI `52051615016`, Arabic `52051614965`, 13/13; deterministic exports; error memory `5862df07…`; `assets/branding/BRAND.md`. |
| W22-06 — Unsigned installers + desktop CLI flags (PR #59) | coordinator | COMPLETED — merged `296cb6b`; D-019/D-022 PARTIAL | Head `f87c615` 10 files +1323/−41; NSIS/DMG/deb/rpm scripts, CLI flags +5 tests, release workflow validation; hosted dry run built and verified all; AppImage skipped; CI `52052848918`, Arabic `52052848929`. |
| W22-07 — README product page, real screenshots, screenshot CI (PR #60) | coordinator | COMPLETED — merged `16fa6e2` | Head `2d18d6c` 8 files +440/−514; host desktop job uploads real screenshots; Xvfb readiness race fixed (error memory `fc2abbac…`); CI `52054475027`, Arabic `52054475044`, 13/13. |
| W22-08 — Final local gate | coordinator | COMPLETED — PASSED | `cargo test --workspace --locked` 2888 passed, 0 failed, 0 ignored, 68 result lines; fmt clean; YAML/links/diff checks; gitleaks clean (276 commits, 12.95 MB; archive 12.07 MB). |
| W22-09 — Final hosted matrix on `main@16fa6e2` | coordinator | COMPLETED — PASSED | CI `52055319178` 11/11; Arabic `52055319208`; Security `52055404824` 5/5; Fuzz `52055412459`; Release dry run `52055396723` 6/6; validation artifact verified 38/38; screenshots artifact ID 17953674029. |
| W22-10 — Wave 22 audit records + continuity docs | coordinator | DONE — in closeout PR branch `docs/wave22-closeout` | `AUDIT/WAVE22_FINAL_REPORT.md`, `AUDIT/WAVE22_BLOCKER_REGISTRY.md`, updates to CURRENT_STATE/CURRENT_STATE_REPORT/INTEGRATION_STATE/AGENT_EXECUTION_LOG/AGENT_TASK_REGISTRY/ENGINEERING_DECISIONS (ADR-W22-01..07)/RELEASE_READINESS/DEFECT_REGISTER (D-105)/SESSION_CONTINUITY, CHANGELOG; historical Wave 21/20 audits unchanged. |
| W22-11 — Handoff + error memory | coordinator | DONE (handoff not committed) | Error DB 439 rows; four Wave 22 rows verified; handoff backups + atomic replace planned at closeout; no secrets. |
| W22-12 — Release decision (D-033 / D-019) | coordinator | BLOCKED — owner authorization required | No tag/release (`git tag -l`, `gh release list` empty); tagless dry run green; signing/notarization certificates owner-held. |
| W23-01 — Real running-app audit and design system (`theme.rs`) | coordinator | DONE — merged in PR #62 `7ebca61` | `apps/desktop/src/theme.rs` 713 lines: `DARK`/`LIGHT` tokens, geometry constants, styles, `danger_text`, WCAG 2.1 AA contrast tests; `docs/design/DESIGN_SYSTEM.md`; ADR-W23-01. |
| W23-02 — Shell, grid, editor and all seven panels restyled | coordinator | DONE — merged in PR #62 `7ebca61` | Menu bar/toolbar/status bar/grid header (`# / Start / End / Dur / Text`, BiDi-safe)/editor/checks callout and `media`, `ocr`, `ai`, `workspace`, `speech`, `batch`, `preferences` panels on tokens at 380 px; new en+ar locale keys `grid.col_number`/`grid.col_duration`/`grid.col_text` (675 IDs each); panel key parity verified; ADR-W23-02/03. |
| W23-03 — Skills evaluation and project-scoped install | coordinator | DONE — merged in PR #62 `7ebca61` | `.agents/skills/` (23 files, 411K) + `skills-lock.json` (5 entries v2): `ui-visual-composition`, `ux-usability-foundations`, `ux-writing-content-design`, `accessibility-inclusive-design` (`hueyexe/frontend-agent-skills` @ `2841c079…`, MIT) + `emil-design-eng` (`emilkowalski/skills` @ `3ee2f065…`, MIT); duplicates (`frontend-design`, `create-readme`) and Copilot-only candidate skipped; `docs/design/SKILLS_INVENTORY.md`; error memory `f7b457e0…`, `cc7339f7…`. |
| W23-04 — Real release-build screenshots for all implemented panels | coordinator | DONE — merged in PR #62 `7ebca61` | `scripts/capture_desktop_screenshots.sh`; 11 real unedited 1280×820 8-bit sRGB PNGs in `docs/screenshots/` with recipe/bytes/SHA-256; fixture 868 B `ce1da6c9…`; historical 1000-rows capture untouched; `xdotool --sync` stall fixed and logged (`c22b54b5…`). |
| W23-05 — Animated demo GIF/MP4/WebM + poster | coordinator | DONE — merged in PR #62 `7ebca61` | `scripts/capture_desktop_demo.sh`; `docs/media/`: GIF 249,337 B `ec8572a3…` (14 frames 14.2 s), MP4 279,223 B `6534de08…` (170 frames 14.166667 s), WebM 245,609 B `247ee302…`, poster 140,662 B `3195f0c2…`; `docs/media/README.md` timeline/evidence. |
| W23-06 — README, USER_GUIDE, CHANGELOG, branding wordmarks | coordinator | DONE — merged in PR #62 `7ebca61` | README `## Demo` + badge/hero/limits refresh, `docs/USER_GUIDE.md` Wave 23 status/table/675 IDs/links, `CHANGELOG.md` Wave 23 entry; wordmark masters centered 680×240 viewBox rendered 1020×360 with `rsvg-convert` preference; `assets/branding/BRAND.md`; 42 relative links valid. |
| W23-07 — Local gates | coordinator | PASSED | Workspace tests 68 suites, 2891 passed, 0 failed, 0 ignored (`/tmp/opencode/wave23-tests.log`; desktop 324); clippy `-D warnings` exit 0; fmt check exit 0; `git diff --check` exit 0; `Cargo.lock` unchanged vs `ffb4540`; error DB 444 rows (five Wave 23 entries SELECT-verified). |
| W23-08 — PR #62 hosted verification and merge | coordinator | DONE — merged `bf910d3` | Head `7ebca61`: CI `52079135314` 11/11, Arabic `52079135265` PASS, desktop artifact `desktop-shell-screenshots` ID 17963284528 (233,991 B); SonarCloud external cancelled/failed (D-032); merged 2026-12-27T08:14:50Z. |
| W23-09 — Final hosted matrix on `main@bf910d3` | coordinator | DONE — PASSED | CI `52079992364` 11/11; Arabic `52079992401` PASS; Security `52080091451` 5/5 PASS; Fuzz `52080098531` PASS; tagless Release dry run `52080105051` 6/6 PASS. |
| W23-10 — Wave 23 audit records, continuity docs and handoff | coordinator | DONE — closeout branch `docs/wave23-closeout` | `AUDIT/WAVE23_FINAL_REPORT.md`, `AUDIT/WAVE23_BLOCKER_REGISTRY.md`, updates to `CURRENT_STATE.md`, `CURRENT_STATE_REPORT.md`, `INTEGRATION_STATE.md`, `SESSION_CONTINUITY.md`, `AGENT_EXECUTION_LOG.md`, this registry, `ENGINEERING_DECISIONS.md` (ADR-W23-01..07), `RELEASE_READINESS.md`, `DEFECT_REGISTER.md`, `CHANGELOG.md`; handoff atomic update with backup (untracked); historical Wave 20–22 audits unchanged. |
| W23-11 — Release publication / signing decision (D-033 / D-019) | coordinator | BLOCKED — owner authorization required | No tag/release (`git tag -l`, `gh release list` empty); tagless dry run green; signing/notarization certificates owner-held. |
| W23-12 — Independent final review of the Wave 23 visual/UX/README result | independent reviewer `opencode/nemotron-3.5-super-vl-free`, child session `ses_d49150d6cffezhXr15VSSvp8i7` | DONE — APPROVE_WITH_FIXES, then APPROVE after Nit closed | Read-only review of `main@9b4dc92` / PR #62 `7ebca61` / `bf910d3`: code, theme/RTL, 675-ID locale parity, 5 skills + lockfile, 7 panels at 380 px, screenshot/media hashes and dimensions, README links/badges, honest limits. No Critical/Major/Minor; one Nit (README ASR citation) fixed as D-106. Reviewer could not open PNGs (no image-input support); limitation recorded in `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`; coordinator OCR spot-check (`tesseract` eng+ara) confirmed real rendered UI text and RTL row order in four captures. |
| W23-13 — Close the review Nit, record review, update continuity records, hosted re-verification | coordinator | DONE — docs-only branch `docs/wave23-independent-review` | `README.md` now cites `AUDIT/ASR_BENCHMARKS.md` + `AUDIT/ASR_ENGINE_EVALUATION.md`; new `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`; D-106 in `DEFECT_REGISTER.md`; paired continuity files and handoff updated; 33 README relative links valid, `git diff --check` clean; no production code, Cargo, asset, skill or workflow change (test-only fix in W23-14). PR-head hosted results recorded in `AUDIT/WAVE23_INDEPENDENT_REVIEW.md`; final `main` push run IDs and dispatched Security/Fuzz/Release-dry-run results in the handoff. |
| W23-14 — Fix flaky desktop playback-sink test exposed by PR #64 CI | coordinator | DONE — test-only fix | CI `52097563862` on head `8dfe13e` failed `media-ocr` in `media::tests::the_playback_transport_feeds_decoded_audio_to_its_sink` (`apps/desktop/src/media.rs:853`, 323 passed / 1 failed; other 10 jobs green; Arabic `52097563801` PASS). Root cause: post-stop assertion raced asynchronous `reset_sinks()` clearing `FakeAudioSink::written_count`. Fixed test-only (D-107, ADR-W23-09): assert nonzero written samples before stop, then `wait_for(\|\| sink.written_count() == 0)`; local test 10/10 consecutive direct runs, `cargo test -p subtitle-edit-desktop --locked` passes; error memory `59faf7aa-…`. |
| W24-01 — Bundle IBM Plex typography in the desktop binary | coordinator | DONE — branch `feat/design-polish-wave24` (uncommitted at time of writing) | `assets/fonts/`: 8 TTFs (IBM Plex Sans Regular/Medium/SemiBold, IBM Plex Sans Arabic Regular/Medium/SemiBold, IBM Plex Mono Regular/Medium) + `OFL.txt` (SIL OFL 1.1, RFN "Plex"), all SHA-256 recorded in `AUDIT/WAVE24_DESIGN_POLISH.md`; `apps/desktop/src/main.rs` registers each via `.font(&include_bytes!(...))` and sets `.default_font(theme::ui_font())`; `theme.rs` `ui_font`/`ui_medium_font`/`ui_semibold_font`/`mono_font` helpers tested by `font_helpers_target_the_bundled_plex_families`; ADR-W24-01. |
| W24-02 — Type scale, spacing/control/focus/form-label tokens and helper tests | coordinator | DONE | `apps/desktop/src/theme.rs`: `TEXT_PANEL_TITLE 15`, `TEXT_SECTION 12`, `TEXT_BODY 12`, `TEXT_SMALL 11`, `TEXT_HINT 11`, `SPACE_XS 4`, `SPACE_SM 6`, `SPACE_MD 10`, `CONTROL_PAD_Y 5`, `CONTROL_PAD_X 10`, `INPUT_PAD_Y 5`, `INPUT_PAD_X 8`, `FOCUS_BORDER_WIDTH 1.5`, `FORM_LABEL_W 110`; borderless `empty_state` style (`surface_alt`, `RADIUS_MD`, Fill); focused input border uses `FOCUS_BORDER_WIDTH`; new tests `the_type_scale_keeps_a_readable_hierarchy`, `control_padding_lines_up_with_input_padding` (inline `const` assertions after clippy fix), `empty_state_is_a_borderless_inset`; file 814 lines, 7 tests total. |
| W24-03 — Shared panel helpers and all seven side panels restructured | coordinator | DONE | `apps/desktop/src/app.rs` (12,670 lines): `panel_header`, `section_title`, `empty_state`, `form_label` helpers; media, OCR, AI, speech, workspace, batch and preferences panels plus media loaded/sweep/tracks/preview/timeline/waveform/sync subviews and menu/recent/search/status bars rebuilt on tokens and `rtl_row`; one primary CTA per state (Media empty state only `Open media…`, loaded state separates Open secondary and Burn ghost); `accent_text_style` reserved for completion messages; ADR-W24-02. |
| W24-04 — Fix capture script AI tab coordinate and recapture 11 release screenshots | coordinator | DONE | `scripts/capture_desktop_screenshots.sh` `AI_X` 967→947 (stale coordinate opened Workspace; error memory `93adabba-…`); release binary rebuilt (`cargo build --release -p subtitle-edit-desktop --locked`, 7m 42s); all 11 screenshots regenerated at 1280×820 8-bit RGB, visually inspected, copied to `docs/screenshots/`; byte sizes/SHA-256 updated in `docs/screenshots/README.md`; historical `desktop-shell-1000-rows.png` untouched; ADR-W24-03. |
| W24-05 — Documentation updates | coordinator | DONE | `docs/design/DESIGN_SYSTEM.md` (bundled fonts/type scale, spacing/control/focus rows, `empty_state`/`form_label`, panel structure); `docs/USER_GUIDE.md` Wave 24 status and bundled-font note; `docs/screenshots/README.md`; `CHANGELOG.md` Wave 24 section; `AUDIT/WAVE24_DESIGN_POLISH.md`; continuity files; 39 relative links checked, 0 missing. |
| W24-06 — Local gates (fmt, diff check, desktop tests, clippy, workspace tests, locale, links) | coordinator | PASSED | fmt check exit 0; `git diff --check` clean; desktop tests 328 passed / 0 failed / 0 ignored; clippy `-p subtitle-edit-desktop --locked --all-targets -- -D warnings` exit 0 after wrapping const assertions in inline `const` blocks (first run failed with 7 `clippy::assertions_on_constants`, error memory `2f73b50f-…`); workspace tests 68 result lines, 2895 passed / 0 failed / 0 ignored; locale 675/675 identical keys; error DB 449 rows (3 new Wave 24 entries SELECT-verified). |
| W24-07 — Independent review of Wave 24 | independent reviewer `opencode/nemotron-3.5-super-vl-free`, child session `ses_d484c1ea8ffewGeDo7Jpcmkqlt` | DONE — `APPROVE` | Read-only review: verified fmt check, `git diff --check`, desktop 328 passed, clippy `-D warnings` exit 0, locale 675/675 identical keys, 12 PNG dimensions/hashes, 8 bundled fonts, theme tokens/helpers, panel refactors with no dropped `Message::` bindings, clean secrets scan, 39 links across 6 changed docs. No Critical/Major; one Minor (pre-existing untracked `@agent-templates`/`SubtitleEdit`, outside diff and intentionally preserved). Record: `AUDIT/WAVE24_INDEPENDENT_REVIEW.md`; reviewer had no image input (coordinator visually inspected captures). |
| W24-08 — Commit, push, PR and hosted workflows on final HEAD | coordinator | DONE — PR #65 merged `e661374` | `feat/design-polish-wave24`: `cfcc99a` design, `46df5ce` scoped RUSTSEC-2026-0724 ignore, `587a0c3` test-only ETXTBSY retry, `c9ee5ef` audit CI record; PR #65 checks SUCCESS (CI `52124008355` 11/11 on `587a0c3`; Arabic `52124008352` PASS; Security `52121037440` PASS; Fuzz `52121044273` PASS; Release dry run `52121050890` PASS on `46df5ce`); SonarCloud external cancelled (D-032, not required); merged 2026-12-27T15:08:27Z, merge commit `e6613747b74a`. |
| W24-09 — Release publication / signing decision (D-033 / D-019) | coordinator | BLOCKED — owner authorization required | No tag or release; signing/notarization certificates owner-held; unchanged from Wave 23. |
| W24-10 — Post-merge hosted verification on `main@e661374` | coordinator | DONE — PASSED 5/5 workflows | CI `52127747553` attempt 2 11/11 (attempt 1 `macos` cancelled before runner acquisition; rerun `--failed` passed 15:36:46–15:44:27Z); Arabic `52127747500` PASS (`clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372`); Security `52132544633` 5/5 PASS; Fuzz `52132553207` PASS; tagless Release dry run `52132561500` attempt 2 6/6 PASS (attempt 1 `aarch64-apple-darwin` cancelled after 15 min queued; rerun passed; attest/publish `SKIPPED` by design). Record: `AUDIT/WAVE24_MAIN_CI_VERIFICATION.md`. |

---

## Final completion mission — task table (2026-12-27)

Columns: `Task ID | Objective | Assigned Model | Owned Files | Dependencies | Status | Evidence | Reviewer`.
Only the final-mission status vocabulary is used:
`COMPLETED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`, `PARTIALLY_COMPLETED`,
`BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
`BLOCKED_TECHNICAL`, `NOT_IMPLEMENTED`. The earlier wave tables above keep
their historical status words and are not rewritten.

| Task ID | Objective | Assigned Model | Owned Files | Dependencies | Status | Evidence | Reviewer |
|---|---|---|---|---|---|---|---|
| FC-01 | Capture the completion baseline: identity, hosted runs, local evidence, gap inventory, host tools | coordinator (`opencode/deepseek-v4.1-flash-free`) | `AUDIT/FINAL_COMPLETION_BASELINE.md` | none | COMPLETED_VERIFIED | Baseline `f3a336e`; hosted CI `52136327393`, Arabic `52136327420`, Security `52136371187`, Fuzz `52136378195`, Release `52136385095`; 27 crates, 418/429 identifiers, 2895 baseline tests | coordinator (direct verification) |
| FC-02 | Reconcile the format registry count and document the 11 remaining identifiers | coordinator | `AUDIT/FEATURE_PARITY.md` | FC-01 | COMPLETED_VERIFIED | `cargo test -p subtitle-formats --test capability_matrix` 2 passed; 418 total / 394 text / 24 binary / 371 writable / 47 read-only | coordinator (direct verification) |
| FC-03 | Add the `spellcheck` library crate (rules, lists, XML edits, duplicates, local ispell backend) | coordinator | `crates/spellcheck/**`, `Cargo.lock`, `crates/subtitle-formats/src/text.rs`, `crates/spellcheck/Cargo.toml` | FC-01 | COMPLETED_VERIFIED | 28 unit tests; commit `cd7443f` + `a01e3ea`; fmt/clippy/rustdoc/doc clean; no network I/O | coordinator (direct verification) |
| FC-04 | Add CLI `lint` with upstream `seconv lint` rules, messages, JSON, patterns and exit codes | coordinator | `apps/cli/src/lint.rs`, `apps/cli/src/main.rs`, `apps/cli/src/lib.rs`, `apps/cli/tests/cli.rs` | FC-01 | COMPLETED_VERIFIED | 13 unit + 5 integration tests; `cargo test -p subtitle-edit-cli` 80 passed; commit `cd7443f` + `8f50469` | coordinator (direct verification) |
| FC-05 | Add local-only CLI `spellcheck` verb | coordinator | `apps/cli/src/spell_check.rs`, `apps/cli/src/main.rs`, `apps/cli/src/lib.rs`, `apps/cli/tests/cli.rs` | FC-03 | COMPLETED_VERIFIED | 2 unit + 5 integration tests with fake ispell backend; exit codes 0/1/2; commit `cd7443f` | coordinator (direct verification) |
| FC-06 | Desktop spell-check window, manager, per-word undo and UseAlways flow | coordinator | none (no desktop files changed) | FC-03 | NOT_IMPLEMENTED | D-108, FP-025 (`MISSING`) | — |
| FC-07 | Spell-check internals parity: `ChangeAllDictionary` rewrite, `UseAlways.xml`, `NoBreakAfterListFile`, Voikko, UTF-16 indices | coordinator | `crates/spellcheck/src/checker.rs`, `dictionary.rs` | FC-03 | PARTIALLY_COMPLETED | D-110; FP-020..FP-023; deviations documented in module docs and parity matrix | coordinator (direct verification) |
| FC-08 | Harden the list XML parser against deep nesting and verify entity/size bounds | coordinator | `crates/spellcheck/src/xml.rs` | FC-03 | COMPLETED_VERIFIED | Commit `a01e3ea`; `MAX_DEPTH = 64`; test `refuses_documents_nested_deeper_than_the_limit`; 28 crate tests; `AUDIT/FINAL_SECURITY_REVIEW.md` §4 | coordinator (self-review; no second model) |
| FC-09 | Fix Windows-only clippy `needless_return` in the lint wildcard branch | coordinator | `apps/cli/src/lint.rs` | FC-04 | COMPLETED_VERIFIED | Commit `8f50469`; hosted CI `52179214717` `clippy (windows-latest)` success; error memory entry (`platform-cfg-clippy`) | coordinator (hosted CI) |
| FC-10 | Stabilize the desktop media test helper timeout (`wait_for` 5 s → 20 s) | coordinator | `apps/desktop/src/media.rs` | none | COMPLETED_VERIFIED | D-109; commit `114197f`; `cargo test -p subtitle-edit-desktop` 328 passed; full-workspace rerun 2948 passed in `AUDIT/FINAL_TEST_EVIDENCE.md` | coordinator (direct verification) |
| FC-11 | Produce the parity matrix, competitive scorecard and seven `FINAL_*` records; update living docs | coordinator | `AUDIT/FINAL_*.md`, `AUDIT/DEFECT_REGISTER.md`, `AUDIT/FEATURE_PARITY.md`, `AUDIT/DEPENDENCY_REVIEW.md`, `AUDIT/RELEASE_READINESS.md`, `AUDIT/CURRENT_STATE.md`, `AUDIT/AGENT_TASK_REGISTRY.md`, `README.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md` | FC-01..FC-10 | COMPLETED_VERIFIED | 49-row matrix (11 `PARITY_VERIFIED`, 2 `BETTER_THAN_UPSTREAM_VERIFIED`, 29 `PARTIAL_PARITY`, 6 `MISSING`, 1 `BLOCKED`); 18-domain scorecard; 7 files committed in `7bccae2` | coordinator (self; independent second-model review unavailable, baseline §5) |
| FC-12 | Run hosted CI, Arabic, Security, Fuzz and tagless Release dry run on the final commit; verify no tags/releases | coordinator | none (workflow runs) | FC-03..FC-11 | COMPLETED_VERIFIED | `7bccae2`: CI `52182560142` 11/11, Arabic `52182560065`, Security `52182576503` 5/5 (`audit` job success, no yanked timeout), Fuzz `52182587709`, tagless Release `52182603301` 6/6 — all success; `git tag -l` and `gh release list` empty; `AUDIT/FINAL_TEST_EVIDENCE.md` §6.3 | coordinator (hosted GitHub Actions) |
| FC-13 | Independent second-model review of the closure work | subagent dispatch (failed at provider layer) | none | provider availability | BLOCKED_EXTERNAL_RESOURCE | Subagent provider errors and "Free usage limit reached"; recorded in `AUDIT/FINAL_COMPLETION_BASELINE.md` §5; no review claimed | — |
| FC-14 | Release tag and publication (D-033) and code signing/notarization (D-019) | coordinator | none | owner authorization and certificates | BLOCKED_EXTERNAL_AUTHORIZATION | `git tag -l` and `gh release list` empty; installers unsigned; `AUDIT/FINAL_RELEASE_READINESS.md` | — |
| FC-15 | Port the remaining `seconv` options and `--settings` overlay | coordinator | `apps/cli` | FC-04 | PARTIALLY_COMPLETED | D-112; 12 subcommands / 23 long flags vs 10 subcommands / 121 options (131 `ShowParameter` entries) | coordinator (measured) |
| FC-16 | Resolve carried external-resource blockers: D-015 upstream credential rotation, D-018 audible audio, D-030 `ttf-parser 0.25.1`, D-055 `lru 0.16.4` | coordinator | none within this repository | external upstream/hardware/dependencies | BLOCKED_EXTERNAL_RESOURCE | `AUDIT/DEFECT_REGISTER.md`; `AUDIT/FINAL_RELEASE_READINESS.md` | — |
| FC-17 | Resolve carried technical/platform blockers: D-022 Windows/macOS interactive GUI, D-023 scroll latency/Slint, D-024 paid/GPU inference, D-105 macOS Finder open, APP-05/W23-L1/L2 screen-reader and motion | coordinator | none within this mission | platform/hardware/iced 0.14 | BLOCKED_TECHNICAL | `AUDIT/DEFECT_REGISTER.md`; `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` | — |

---

## Mission — UI/UX, toolchain and secure auto-updates (2026-12-29 … 2026-12-31)

Base: `main@22ce4df` (workspace version `0.1.0`, Rust 1.100.0, Iced 0.14,
`unsafe_code = "forbid"`). Same status vocabulary as the final completion
mission table above. The mission commit is `d1f36ab` (2026-12-31). Hosted
runs on that commit all succeeded: CI `52870483397` (11/11), Arabic ASR
`52870483426` (1/1), Security `52870503191` (5/5), Fuzz `52870511110` (1/1)
and tagless Release dry run `52870519156` attempt 2 (6/6, including the
signed-manifest dry-run step; attempt 1 lost the macOS arm64 build job to
GitHub runner capacity and was rerun). Details in
`AUDIT/FINAL_TEST_EVIDENCE.md` §9.

| Task ID | Objective | Assigned Model | Owned Files | Dependencies | Status | Evidence | Reviewer |
|---|---|---|---|---|---|---|---|
| MU-01 | Baseline identity, prior-prompt recovery and deliverables plan | coordinator (`opencode/deepseek-v4.1-flash-free`) | `AUDIT/FINAL_PROJECT_BASELINE.md`, `AUDIT/PREVIOUS_PROMPTS_RECOVERY.md` | none | COMPLETED_VERIFIED | Baseline `22ce4df`, 362 commits, 28 crates + 2 apps, 2948 tests, no tags/releases; recovery of D-108/D-110..D-112 gaps and missing updater/menu surfaces | coordinator (direct verification) |
| MU-02 | Command registry, five-menu bar, dropdowns and searchable command palette | coordinator | `apps/desktop/src/commands.rs`, `apps/desktop/src/app.rs`, `apps/desktop/src/a11y.rs`, `crates/ui-components/src/locale.rs` | MU-01 | COMPLETED_VERIFIED | 35 commands in 5 categories, 4 registry tests; menu/palette/key handling tests in `app.rs`; EN+AR locale 788 identical keys (15 locale tests); 4 new captures (`menu-view`, `command-palette`, `command-palette-filtered`, `arabic-palette`) | coordinator (direct verification) |
| MU-03 | `crates/updater` library: Ed25519 signed manifest, SHA-256+size checks, HTTPS policy, selection, staging/apply/rollback | coordinator | `crates/updater/**`, `Cargo.lock` | MU-01 | COMPLETED_VERIFIED | 15 unit tests; `cargo run --locked -p updater --example release_dryrun` PASS (2042-byte envelope, 4 targets, tamper/wrong-anchor rejection); `docs/engineering/UPDATE_SYSTEM.md`, `AUDIT/UPDATE_SECURITY_REVIEW.md`; residual D-113..D-117 | coordinator (self-review; no second model) |
| MU-04 | Desktop Update center panel and update preferences (offline-safe default) | coordinator | `apps/desktop/src/app.rs`, `apps/desktop/src/preferences.rs`, `crates/ui-components/src/locale.rs` | MU-03 | COMPLETED_VERIFIED | Panel tests + preferences round-trip/sanitize test; `docs/screenshots/desktop-shell-update-center.png` shows offline default with update check unavailable; no live download/relaunch run (D-116, D-117, D-115) | coordinator (direct verification) |
| MU-05 | Desktop spell-check panel (scan, apply, change-all, ignore, add word) and preferences | coordinator | `apps/desktop/src/spell.rs`, `apps/desktop/src/app.rs`, `apps/desktop/src/preferences.rs`, `crates/ui-components/src/locale.rs` | MU-01 | PARTIALLY_COMPLETED | 5 helper tests + panel tests; `docs/screenshots/desktop-shell-spellcheck.png` (empty config, no scan run); D-108 remains `PARTIAL` (no per-word undo/UseAlways), D-113 substring change-all, D-114 English-only helper errors, D-110 internals | coordinator (direct verification) |
| MU-06 | Supply-chain remediation: zbus/zvariant advisory bump and stale `deny.toml` ignore removal | coordinator | `Cargo.lock`, `deny.toml` | MU-01 | COMPLETED_VERIFIED | `cargo update -p zbus --precise 5.19.2` → zbus 5.19.2, zbus_macros 5.19.2, zvariant 5.15.2, zvariant_utils 4.2.1 resolves RUSTSEC-2026-0740/-0741; `deny.toml` `ignore = []`; `cargo deny check` and `cargo audit` exit 0; error-memory entry `196a8725-c26e-4d25-9891-2dc22cd4dc1d` | coordinator (direct verification) |
| MU-07 | Release workflow toolchain pin and signed-manifest dry-run step | coordinator | `.github/workflows/release.yml` | MU-03 | COMPLETED_VERIFIED | YAML parses; release job pinned to Rust 1.100.0; dry-run step runs `release_dryrun` (local exit 0); hosted tagless dispatch on mission commit `d1f36ab` (run `52870519156`) attempt 2 succeeded 6/6: all four target builds, `sbom`, and `release` job with `Validate release artifacts` and `Dry-run signed update manifest (ephemeral key, no publish)` success, `Upload validation artifacts` success, publish/attest skipped by `dry_run=true`; attempt 1's macOS arm64 job was cancelled in queue due to GitHub runner capacity (0 steps) and rerun — `AUDIT/FINAL_TEST_EVIDENCE.md` §9 | coordinator (hosted GitHub Actions) |
| MU-08 | Local gates on the final tree: fmt, diff check, check, clippy, workspace tests, rustdoc, deny, audit, gitleaks | coordinator | none (gate runs) | MU-02..MU-07 | COMPLETED_VERIFIED | `cargo check --workspace --all-targets --locked` exit 0 (19 s warm); `cargo test --workspace --locked --no-fail-fast` **2990 passed, 0 failed, 0 ignored**, 72 result lines (246 s warm); fmt/clippy/rustdoc/deny/audit/gitleaks exit 0; `AUDIT/PERFORMANCE_FINAL.md`, `AUDIT/FINAL_TEST_EVIDENCE.md` §8 | coordinator (direct verification) |
| MU-09 | Release build of the desktop and recapture of all screenshots for the new layout | coordinator | `scripts/capture_desktop_screenshots.sh`, `docs/screenshots/**` | MU-02, MU-04, MU-05 | COMPLETED_VERIFIED | `cargo build --release -p subtitle-edit-desktop --locked` exit 0 in 947 s; 17 inspected PNGs (11 recaptured + 6 new), bytes/SHA-256 verified 17/17; `docs/screenshots/README.md` | coordinator (direct verification) |
| MU-10 | Documentation updates: README, user guide, changelog, defect/parity/toolchain/performance/competitive/security/updater records, CI click coordinate | coordinator | `README.md`, `docs/USER_GUIDE.md`, `CHANGELOG.md`, `AUDIT/*.md`, `docs/engineering/*.md`, `.github/workflows/ci.yml` | MU-02..MU-09 | COMPLETED_VERIFIED | `AUDIT/FINAL_TEST_EVIDENCE.md` §8, `AUDIT/FINAL_SECURITY_REVIEW.md` §10, `AUDIT/UPDATE_SECURITY_REVIEW.md` §8, `AUDIT/COMPETITIVE_FEATURE_MATRIX.md`, `AUDIT/TOOLCHAIN_EVALUATION.md` §9, `AUDIT/DEFECT_REGISTER.md` D-108/D-113..D-117 | coordinator (direct verification) |
| MU-11 | Commit and push the mission work on `main`; verify hosted CI, Arabic, Security, Fuzz and tagless Release dry run; confirm no tag/release | coordinator | none (git/hosted runs) | MU-02..MU-10 | COMPLETED_VERIFIED | Mission commit `d1f36ab` pushed to `origin/main`; hosted CI `52870483397` 11/11, Arabic `52870483426` 1/1, Security `52870503191` 5/5, Fuzz `52870511110` 1/1, Release dry run `52870519156` attempt 2 6/6 all success (see `AUDIT/FINAL_TEST_EVIDENCE.md` §9); `git tag -l` and `gh release list` empty | coordinator (hosted GitHub Actions) |
| MU-12 | Release tag/publication (D-033) and signing/notarization (D-019) | coordinator | none | owner authorization and certificates | BLOCKED_EXTERNAL_AUTHORIZATION | No tag or release created; installers unsigned; `AUDIT/FINAL_RELEASE_READINESS.md` | — |
| MU-13 | Carried blockers: D-015, D-018, D-030, D-055, D-105, D-022, APP-05, D-032 | coordinator | none within this mission | external upstream/hardware/dependencies | BLOCKED_EXTERNAL_RESOURCE | Unchanged; recorded in `AUDIT/DEFECT_REGISTER.md`, `AUDIT/FINAL_RELEASE_READINESS.md` | — |

### Follow-up remediation — D-113..D-117 (2026-12-31, base `b1be8cc`)

| Task ID | Objective | Assigned Model | Owned Files | Dependencies | Status | Evidence | Reviewer |
|---|---|---|---|---|---|---|---|
| MU-14 | D-113/D-114: token-boundary spell change-all and typed/localized spell errors | coordinator | `apps/desktop/src/spell.rs`, `apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs` | MU-05 | COMPLETED_VERIFIED | `replace_all_word` rewrites only whole tokens; `SpellError`/`SpellFailure` map through new EN+AR `spell.error.*` keys; desktop tests `replace_all_word_respects_token_boundaries_and_punctuation`, `helper_errors_are_structured`, `spell_errors_are_localized_in_arabic` pass. | — |
| MU-15 | D-115: typed/localized update center errors | coordinator | `apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs` | MU-04 | COMPLETED_VERIFIED | `UpdateProblem`/`UpdateFlowError`/`UpdateResource` + EN+AR `update.error.*`/`update.resource.*` keys; update-action tests and locale parity pass. | — |
| MU-16 | D-116: pending-update marker, start-up recovery/rollback, health confirmation, backup discard | coordinator | `crates/updater/src/lib.rs`, `apps/desktop/src/main.rs`, `apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs` | MU-03, MU-04 | COMPLETED_VERIFIED_WITH_DOCUMENTED_RESIDUAL | Updater pending APIs + tests (21 total); desktop `main.rs` start-up classification and Linux script-fixture rollback/relaunch/relaunch-failure tests; desktop `app.rs` health-window confirm/retry tests; manual rollback clears marker. Residual: a binary that never reaches `main` needs a later launch or external watchdog. | — |
| MU-17 | D-117: manifest freshness/expiry and key-rotation metadata; release tooling defaults | coordinator | `crates/updater/src/lib.rs`, `crates/updater/examples/release_dryrun.rs`, `.github/workflows/release.yml` (unchanged, defaults) | MU-03 | PARTIALLY_COMPLETED | Mandatory `expires_at`, 365-day max lifetime, 24 h future clock-skew rejection, `key_id`/`next_trust_anchor` validation and non-adopted `next_key_fingerprint`; tests pass; `release_dryrun` defaults now/+90 days. Residual: no pinned production feed/trust anchor, no automated rotation adoption, no transparency log. | — |
| MU-18 | Local verification gates and docs/audit update for the follow-up | coordinator | `AUDIT/DEFECT_REGISTER.md`, `AUDIT/UPDATE_SECURITY_REVIEW.md`, `AUDIT/FINAL_TEST_EVIDENCE.md`, `AUDIT/FINAL_RELEASE_READINESS.md`, `AUDIT/CURRENT_STATE.md`, `docs/engineering/UPDATE_SYSTEM.md` | MU-14..MU-17 | COMPLETED_VERIFIED | Workspace tests 3005 passed / 0 failed / 0 ignored; fmt, check, clippy `-D warnings`, rustdoc, deny, audit, gitleaks, release dry run pass (details in `AUDIT/FINAL_TEST_EVIDENCE.md` §10). | — |
| MU-19 | Commit and push follow-up; verify hosted CI/Arabic/Security/Fuzz/Release dry run | coordinator | none (git/hosted runs) | MU-18, MU-20 | COMPLETED_VERIFIED | Follow-up commit `fd4023f` pushed to `origin/main`; its CI `52882720611` failed 9/11 (`macos`, `test (windows-latest)`) on the `/bin/true` fixture, fixed in `78b3b2e`; on `78b3b2e` all hosted runs succeeded: CI `52884008076` 11/11, Arabic ASR `52884007981` 1/1, Security `52884018574` 5/5, Fuzz `52884025524` 1/1, tagless Release dry run `52884033424` 6/6 (signed-manifest dry-run step success); no tag/release — `AUDIT/FINAL_TEST_EVIDENCE.md` §10.4 | — |
| MU-20 | Fix cross-platform spell helper-error test fixture (`/bin/true` missing on macOS/Windows) and re-verify hosted runs | coordinator | `apps/desktop/src/spell.rs` | MU-14, MU-19 | COMPLETED_VERIFIED | Temp-file backend fixture; local spell tests 7/7, desktop clippy exit 0, fmt exit 0, workspace `cargo test --workspace --locked --no-fail-fast` 3005 passed / 0 failed / 0 ignored; hosted CI `52884008076` 11/11 including macOS and Windows test jobs; error-memory row `9169111e-6e38-4d32-ae95-d40e7101340c` | — |
