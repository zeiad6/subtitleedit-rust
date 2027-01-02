# Final Competitive Scorecard — 2026-12-27

This scorecard compares the Rust Edition (`zeiad6/subtitleedit-rust`, version
0.1.0) with the read-only C# Subtitle Edit tree at
`/root/Downloads/Subtitle` as of this mission. It is an engineering judgment
grounded in the evidence named in each row, **not** a benchmark and **not** a
user study. Upstream was not scored numerically; the "upstream" column records
only what the C# tree ships, measured from its source.

## Scoring scale

| Score | Meaning |
|---:|---|
| 0 | Missing |
| 1 | Descriptor/stub or a single narrow adapter only |
| 2 | Working core with major upstream features absent |
| 3 | Working core with meaningful breadth and documented gaps |
| 4 | Broad parity verified for the domain |
| 5 | Verified better than upstream in the domain |

A score is never evidence by itself. The "verified evidence" column names the
test, matrix or audit document behind it.

## Scorecard

| # | Domain | Rust score (0–5) | Upstream C# surface (measured) | Rust strengths verified | Verified gaps | Evidence |
|---|---|---:|---|---|---|---|
| 1 | Format interchange | 4 | 429 `SubtitleFormats` identifiers; mature per-format readers/writers | 418 of 429 registered (394 text, 24 binary; 371 writable, 47 read-only); every registered C# format has a Rust counterpart; 1,830 format tests; committed capability matrix with anti-drift test (no upstream equivalent) | 11 identifiers absent (8 base/helper, 3 formats C# itself leaves unregistered); long-tail behavioral differences documented per module; no per-format diff against the running C# executable | `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` FP-001..005; `AUDIT/FORMAT_CAPABILITY_MATRIX.json`; `cargo test -p subtitle-formats` |
| 2 | Editing engine (timing, split/merge, casing, sort, validation/repair) | 3 | Full editing shell, Tools windows and `FixCommonErrors` family | Cue model, frame-rate/time-code arithmetic, split/merge, casing, sort, validation and repair with 11 reading-speed strategies; all fix rules except a sorted-order retime | No per-rule enable/disable list; many C# Tools windows have no desktop counterpart; not every timeline command exists | FP-010, FP-011, FP-015, FP-016; `subtitle-timing` 4, `subtitle-engine` 85 tests |
| 3 | Lint (`seconv lint`) | 4 | `SubtitleLinter`, `InfoLintReporter`, `ExpandPatterns`: 11 rule types, exact messages, JSON shape, exit codes | New `lint` CLI verb reproduces rule order, UTF-16 length semantics, exact C# messages, JSON contract, wildcard expansion, dedupe and exit codes; 13 unit + 5 integration tests | No `--settings:<json>` overlay; fixed `GeneralSettings` defaults (43 chars / 2 lines / 1000–8000 ms / 24 ms) | FP-012, FP-014; `cargo test -p subtitle-edit-cli` |
| 4 | Spell-check | 2 | Engine, dictionaries/name/abbreviation lists, Hunspell binding, `SpellCheckWindow` + manager + undo + UseAlways + Voikko | New 28th crate: rules, skip lists, names, user phrases, removed words, abbreviations, sentence start, user dictionary XML edits preserving unknown nodes, duplicate word/line detection; external local `enchant-2`/`hunspell`/`aspell` backend; new `spellcheck` CLI verb; 28 crate tests | No desktop spell-check window, manager, per-word undo or UseAlways flow; no `UseAlways.xml` load or C# `ChangeAllDictionary` post-check rewrite; no `NoBreakAfterList`; no bundled dictionary data; positions use Unicode scalar indices not UTF-16 units; no Voikko backend | FP-020..025; `cargo test -p spellcheck -p subtitle-edit-cli`; D-108, D-110 |
| 5 | OCR | 2 | 17 OCR engine types (`OcrEngineType`), preprocessing, fix-common-errors, OCR→ASSA alignment | Local Tesseract adapter with TSV parsing, confidence bounds, Arabic shaping/bidi handling, bounded output/timeout; desktop OCR panel | 16 other engine types absent; no OCR text fix pass, preprocessing pipeline or OCR→ASSA alignment; no bundled Tesseract/traineddata | FP-030..032; `cargo test -p ocr-engine`; D-017 |
| 6 | Speech-to-text / alignment | 2 | ~35 STT identifiers, silero VAD, pyannote diarization, timing fixer, quality report | `whisper-cli` adapter with word segments, bounded output/timeout/cancel, Arabic-first choice; energy VAD and diarization; forced alignment wired in CLI and desktop | Only whisper.cpp has a runtime adapter; 34 other engines absent; neural VAD/diarization absent; timing fixer absent; runtimes/models not bundled; real inference not re-run on this host | FP-040..044; `cargo test -p asr-engine -p forced-alignment -p diarization`; D-094 |
| 7 | Translation | 2 | 27 `IAutoTranslator` implementers | Local `llama-completion` translation (CLI + desktop Local provider), one OpenAI-compatible adapter behind the offline gate, no local→cloud fallback; 15 local-provider, 26 cloud-provider, 19 translation-engine tests | NLLB, Ollama, LM Studio, LibreTranslate, DeepL, Google and other engines absent; no model bundled; paid/GPU inference untested | FP-050..052; `cargo test -p local-providers -p cloud-providers -p translation-engine`; D-024 |
| 8 | Text-to-speech | 2 | 34 `ITtsEngine` implementations, voice cloning, actor voices, review/history | Local piper/espeak-ng child-process adapter, argv-only, bounded WAV/timeout, never overwrites output; 21 tests | 33 other engines absent; no voice cloning, actor voices, review/history; models/voices not bundled; no `piper` on host; Arabic TTS quality unmeasured | FP-060, FP-061; `cargo test -p tts-engine` |
| 9 | Audio/video playback and burn-in | 2 | Integrated player, waveform, audio sync, video preview, burn-in effects library, container parsers | ffmpeg decode/encode, bounded cancel-aware PCM/frame queues, waveform, audio sync, stream probing/extraction, desktop burn-in via ffmpeg libass; 83 audio + 63 video + 3 burn tests | Audible output unverified (D-018); no GPU compositing; no effect library (fade/rotate/scroll/font-size/RTL fix); no native container parsers (ffprobe/ffmpeg required); Windows/macOS interactive GUI unverified | FP-070..073; `cargo test -p audio-engine -p video-engine -p subtitle-edit-desktop` |
| 10 | Desktop UI | 2 | Full Avalonia editor with many windows (Tools, Compare, SpellCheck, ASSA styles, Waveform, etc.) | Real iced 0.14 editing shell: virtualized grid, editor, menus, recent files, recovery, batch, seven side panels, bundled IBM Plex, design tokens, RTL, English/Arabic catalogues; 328 desktop tests; 11 real screenshots from release binary | Far smaller window/feature surface; no spell-check, compare or ASSA-style windows; no AccessKit/screen-reader live regions; Windows/macOS interactive GUI not run in this mission; macOS Finder open missing | FP-080..085; `cargo test -p subtitle-edit-desktop`; D-022, D-105, APP-05 |
| 11 | Command-line interface | 2 | `seconv`: 10 subcommands and 121 options/flags (131 `ShowParameter` entries) | 12 subcommands and 38 long flags (2027-01-02; 23 at 2026-12-29); covers formats, info, streams, extract, compare, convert, edit, repair, align, translate, plus new lint and a spellcheck verb upstream lacks; convert adds timing/cleanup transforms, encoding options and settings/profile overlay | Rust CLI is a subset/alternative, not a `seconv` port: burn-in, OCR options, translation providers, styling, FCE/RF fix flags, replace rules and many others absent | FP-012..016, FP-024; `AUDIT/FINAL_COMPLETION_BASELINE.md` §4; `apps/cli/src/main.rs` inventory |
| 12 | Localisation | 2 | 36 language files (~5,452 leaf strings for en/ar) | English and Arabic catalogues with 675 identical keys each (gate test), full RTL layout and rendering verified in screenshots | Only two languages vs 36; string count is for the Rust UI surface, not a translation of all 5,452 upstream strings | FP-084, FP-085; `cargo test -p ui-components` |
| 13 | Offline privacy and security | 4 | Offline mode setting plus HTTP call sites; no upstream equivalent of the Rust capability matrix | Offline mode defaults on, loopback exemption, every request passes gate incl. redirects, rustls TLS, body/SSE limits, provider constructible only through gate; no telemetry (source scan); new spell-check code creates no network path; XML parser depth/entity bounds; `cargo audit` rc 0 with 5 allowed warnings; `cargo deny check` all ok | Allowed advisories carried (`ttf-parser 0.25.1`, `lru 0.16.4`, zbus/zvariant unmaintained warnings); local yanked-crate check timed out; no paid endpoint tested by design; no code signing | FP-052, FP-090..092; `AUDIT/FINAL_SECURITY_REVIEW.md`; `cargo test -p cloud-providers`; D-030, D-055 |
| 14 | Packaging and release | 2 | Windows/macOS/Linux installers and releases | Tagless dry run builds 9 artifacts + 29 CycloneDX SBOMs, verifies 38/38 `SHA256SUMS` entries and 0.1.0 versions; reproducible scripts | Unsigned (D-019); no AppImage; no published tag or GitHub Release (D-033, owner authorization); dry run on this mission's final commit recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` | FP-093, FP-094; `AUDIT/RELEASE_READINESS.md`; `packaging/README.md` |
| 15 | Accessibility | 1 | Avalonia automation and accessibility options | Keyboard navigation, focus ring, labels, contrast tests, Arabic RTL; 23 a11y tests | No AccessKit tree, no screen-reader live regions; screen-reader use unsupported and not claimed (APP-05, W23-L1/L2) | FP-083; `apps/desktop/src/a11y.rs` |
| 16 | Local AI runtime/model provisioning | 1 | Bundled/downloaded models for OCR/ASR/TTS/translation | Model store with atomic replace/fsync, bounded cancel-aware downloader; 45 model-manager tests | No runtime or model is bundled or downloaded by default; user must install whisper.cpp, llama.cpp, Tesseract, piper/espeak-ng and fetch models; no download UI | FP-095; `AUDIT/DEFECT_REGISTER.md` D-017, D-094; `cargo test -p model-manager` |
| 17 | Engineering evidence and audit trail | 4 | No equivalent audit corpus in upstream tree | 7 `FINAL_*` records, 49-row parity matrix, capability matrix with anti-drift test, defect register D-001..D-112, task registry, historical waves preserved, reproducible local gates and hosted workflows | No independent second-model review this mission (subagent provider failures, recorded); `AUDIT/DEPENDENCY_REVIEW.md` was stale and receives a dated addendum; yanked-crate check timed out | `AUDIT/FINAL_TEST_EVIDENCE.md`; `AUDIT/FINAL_COMPLETION_BASELINE.md` §5; `AUDIT/FEATURE_PARITY.md` |
| 18 | Test and build gates | 4 | Upstream has its own test suite (not measured here) | Workspace tests green (see `FINAL_TEST_EVIDENCE.md` for exact total), fmt, clippy `-D warnings`, rustdoc `-D warnings`, `cargo deny check` in local gates and hosted CI on Linux/Windows/macOS | Some real-tool tests skip loudly where tools/models are absent or gated; no independent review; hosted results for the final commit are recorded in `FINAL_TEST_EVIDENCE.md` | `AUDIT/FINAL_TEST_EVIDENCE.md`; `.github/workflows/` |

## Reading the result

- **Strongest verified areas:** format breadth (score 4), lint parity
  (score 4), offline privacy/security posture (score 4), and engineering
  evidence (score 4). These have executable acceptance tests and, where
  applicable, hosted runs on this mission's commits.
- **Largest competitive distance:** desktop feature breadth, the AI engine
  long tail (OCR/ASR/translation/TTS), spell-check UI, CLI option breadth,
  accessibility, and bundled models. These are the rows where the C# product
  remains materially ahead, and the mission does not claim otherwise.
- **Release posture:** the product is a pre-1.0 preview. A tagless release dry
  run succeeds, but no signed release exists and none may be published without
  the owner's authorization (D-033/D-019).

## What would move the score

| Domain | Highest-value next step |
|---|---|
| Desktop UI | Wire the new `spellcheck` crate into a desktop spell-check window with per-word change/undo and UseAlways persistence; add compare and ASSA-style views |
| Spell-check | Load `<lang>_UseAlways.xml`, port the `SpellCheckManager` change-all rewrite, load `NoBreakAfterList`, bundle or download dictionaries |
| AI stack | Bundle/provision runtimes and models; add OCR text-fix and preprocessing; add neural VAD/diarization; measure larger whisper models and more Arabic dialects |
| CLI | Port the remaining `seconv` options as a compatibility mode, including `--settings`, burn-in and OCR options |
| Accessibility | Adopt AccessKit and live-region announcements when iced supports them |
| Release | Owner-authorized signing, tag and publication after the remaining P0/P1 gaps are accepted |
