# Competitive Feature Matrix — Subtitle Edit (C# Upstream) vs Rust Port

- Date: 2026-12-29 (verification update 2026-12-30; screenshots and hosted runs 2026-12-31)
- Baseline: `22ce4df279113b993a00d46a25077db871a5458f` (`main` = `origin/main`, recorded in `AUDIT/FINAL_PROJECT_BASELINE.md`)
- Scope: this matrix compares the upstream C# Subtitle Edit source tree at `/root/Downloads/Subtitle/src` (read-only, present on this host) with this Rust workspace (`subtitleedit-rust`, workspace version `0.1.0`, Rust 1.100.0, edition 2024, 29 library crates under `crates/` + 2 apps under `apps/`, counted from filesystem on 2026-12-29). It includes the 2026-12-29/30 mission additions (command registry/palette, desktop spell-check panel, updater crate + desktop update center + release dry-run workflow step), which were uncommitted when this matrix was first written and are now in the mission commit on `main` (see `AUDIT/FINAL_TEST_EVIDENCE.md` §8–§9 for gates and hosted runs). It does **not** evaluate third-party subtitle tools.
- Method: source inspection in this workspace and in `/root/Downloads/Subtitle/src`, plus reuse of prior measured audit records already in repo (`AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`, `AUDIT/FINAL_COMPETITIVE_SCORECARD.md`, `AUDIT/FEATURE_PARITY.md`, `AUDIT/FEATURE_MATRIX.md`, `AUDIT/FINAL_TEST_EVIDENCE.md`, `AUDIT/FINAL_PROJECT_BASELINE.md`, `AUDIT/DEFECT_REGISTER.md`, `AUDIT/UPDATE_SECURITY_REVIEW.md`, `docs/engineering/UPDATE_SYSTEM.md`). Static counts in this doc were obtained by direct source reads/grep/python one-liners on 2026-12-29 (noted per row where used).
- NOT run/measured in this doc: this matrix is source inspection; it ran no build, test, lint, benchmark, runtime/GUI or network/update end-to-end check itself, and no signing/notarization or third-party product evaluation. Runtime gate results were produced separately and are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §8 (local, 2026-12-30) and §9 (hosted, mission commit); screenshots are in `docs/screenshots/README.md` (captured 2026-12-31).

## Status vocabulary (only these labels)

| Status | Meaning in this matrix |
|---|---|
| `COMPLETE_VERIFIED` | Implemented and backed by existing audit/test citation in this repo (not newly claimed by this doc). |
| `IMPLEMENTED_UNVERIFIED` | Implemented in source; used for rows that have no completed runtime/CI verification recorded in this repo yet. |
| `PARTIALLY_COMPLETE` | Real implementation exists, but material gaps remain versus upstream or release expectations. |
| `BLOCKED_EXTERNAL` | Cannot be completed from this repo/host alone (external service/tool/hardware/owner action). |
| `BLOCKED_AUTHORIZATION` | Requires owner authorization/policy decision (e.g., tag/release publication). |
| `BLOCKED_TECHNICAL` | Blocked by a technical limitation/platform dependency not resolved in this tree. |
| `NOT_IMPLEMENTED` | No real implementation found. |

Rule applied: on 2026-12-29 the brand-new uncommitted mission additions (command registry/palette, desktop spell-check panel, updater crate + desktop update center) were marked `IMPLEMENTED_UNVERIFIED` because no gate evidence existed in the repo yet. Following the 2026-12-30 local gates (`AUDIT/FINAL_TEST_EVIDENCE.md` §8: fmt/check/clippy/rustdoc/deny/audit/gitleaks exit 0, workspace tests 2990 passed / 0 failed / 0 ignored, updater 15, desktop 355, `release_dryrun` PASS) and the 2026-12-31 release build + 17 inspected Xvfb screenshots, those rows are updated to `COMPLETE_VERIFIED` for the verified scope. Parity gaps in the right-hand columns and D-108/D-110/D-113..D-117 remain. The release-workflow dry-run row is updated to `COMPLETE_VERIFIED` for the verified scope after the hosted tagless dry run on mission commit `d1f36ab` (run `52870519156` attempt 2) succeeded 6/6 on 2026-12-31, including the `Dry-run signed update manifest (ephemeral key, no publish)` step; attempt 1 lost the macOS arm64 build job to GitHub runner capacity and was rerun. See `AUDIT/FINAL_TEST_EVIDENCE.md` §9.

## 2026-12-29 mission additions (dedicated section)

| Addition | Upstream C# surface (measured) | Rust implementation (source evidence) | Status | Verified gaps / not verified | Better / parity / partial / missing |
|---|---|---|---|---|---|
| Central command registry + menu/palette | C# Avalonia UI has full menu/command surfaces across `src/ui/Features/*` and `src/ui/Features/Main/*` (measured by source tree presence; no one-to-one count extracted here). | `apps/desktop/src/commands.rs`: `CommandCategory` (10: File/Edit/Subtitle/Video/Audio/Tools/AI/View/Window/Help, `ALL` order) and 66 commands (`id` entries counted by static scan 2027-01-01, up from 35/5). `filter_commands()` matches id/keywords/label case-insensitively. `apps/desktop/src/app.rs` wires `ToggleCommandPalette`/`show_palette`/`PaletteQueryChanged`/palette overlay and menu bar (`menu_bar`/`menu_dropdown`), command execution maps to existing `Message` handlers (`handle_palette_command`), and `command_available` gates availability by shell state. Shortcut capture in `a11y.rs` (`shortcut_for_key`) + preferences actions. | `COMPLETE_VERIFIED` | Local gates 2027-01-01: 6 command-registry tests plus menu/palette/key/availability tests in `app.rs`; workspace tests in `AUDIT/FINAL_TEST_EVIDENCE.md` §12; hosted runs on the exact commit recorded there. Screenshots 2027-01-01: `menu-subtitle`, `menu-audio`, `menu-view`, `command-palette`, `command-palette-filtered`, `arabic-palette` (`docs/screenshots/README.md`). Gaps remain vs full upstream command/window surface (compare, ASSA styles, many Tools windows not exposed). No claim of full menu parity. | **Partial** vs upstream menu/command breadth; **better than prior baseline** (baseline had no command registry/palette, per `AUDIT/FINAL_PROJECT_BASELINE.md`); locally verified by tests and screenshots. |
| Desktop spell-check panel | C# has spell-check UI/manager flow (`src/ui/Features/SpellCheck/*`, `SpellCheckManager`, `SpellCheckWindow`, `SpellCheckViewModel`, `UseAlwaysList`; referenced by `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` FP-025). | `apps/desktop/src/spell.rs`: desktop adapter over `spellcheck` crate (`scan_texts`, `apply_suggestion`, `change_all`, `ignore_word`, `add_to_user_dictionary`, issue model with paragraph/char index/suggestions). `apps/desktop/src/app.rs`: panel state/messages (`ToggleSpellcheck`, `RunSpellcheck`, `SpellApplySuggestion`, `SpellChangeAll`, `SpellIgnore`, `SpellAddWord`, language/folder/binary fields) and panel visibility in `PanelStates`. `apps/desktop/src/preferences.rs` persists `spell_language`, `spell_dictionary_folder`, `spell_binary`. Locale keys present (`spell.*` = 62 matches in `crates/ui-components/src/locale.rs` by static count 2026-12-29). Uses existing `spellcheck` engine (`crates/spellcheck`, 28 unit tests counted by static scan 2026-12-29; prior evidence in `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` FP-020..024 / `AUDIT/FINAL_TEST_EVIDENCE.md`). | `COMPLETE_VERIFIED` | Local gates 2026-12-30: 5 helper tests in `spell.rs` plus panel tests; 2990 workspace tests passed; screenshot `desktop-shell-spellcheck.png` shows the panel; no live dictionary scan was run. Hosted runs in `AUDIT/FINAL_TEST_EVIDENCE.md` §9. Remaining gaps (must not be overclaimed): D-108 tracks full upstream spell-check UX parity (per-word undo/UseAlways flow), D-113 substring change-all, D-114 English-only helper errors, D-110 internals gaps (no ChangeAll rewrite, no UseAlways list load, no NoBreakAfterList, no bundled dictionaries, no Voikko/Hunspell in-process backend, Unicode scalar indices not UTF-16). External/local tool dependency for backend. | **Partial** (engine + desktop panel present and locally verified) vs upstream full spell-check window/manager/use-always flow (**missing** parity for D-110 behaviors). |
| Secure updater crate + desktop update center | No direct C# Subtitle Edit in-app updater equivalent measured in this audit; C# distribution is outside this matrix. | `crates/updater/src/lib.rs` (2 .rs files in crate incl. example; 15 `#[test]` functions counted by static scan 2026-12-29): Ed25519-signed manifest envelope (exact payload bytes), SHA-256 + size verification, HTTPS-only URL validation (`validate_artifact_url`), schema/channel/semver/platform/arch selection, staging/apply/rollback primitives, package-managed path guard, bounded sizes (`MAX_MANIFEST_BYTES` 262144, `MAX_ARTIFACT_BYTES` 536870912, `MAX_SIGNATURE_BYTES` 64). Desktop UI: `apps/desktop/src/app.rs` update center/messages (`ToggleUpdateCenter`, check/download/rollback/remind/progress, offline/busy guards, generation counters), `preferences.rs` update fields, `crates/ui-components/src/locale.rs` `update.*` keys (104 matches static 2026-12-29). Release dry-run: `.github/workflows/release.yml` has `dry_run` input and "Dry-run signed update manifest (ephemeral key, no publish)" step running `cargo run --locked -p updater --example release_dryrun -- ...` (lines around 400-414). | `COMPLETE_VERIFIED` | Local gates 2026-12-30: 15 updater unit tests and desktop update-panel tests pass; `release_dryrun` example PASS (2042-byte signed envelope, 4 targets, SHA-256/size match, tamper and wrong-anchor rejection); `cargo deny check` and `cargo audit` exit 0; screenshot `desktop-shell-update-center.png` shows the offline default. Hosted runs in `AUDIT/FINAL_TEST_EVIDENCE.md` §9. `AUDIT/UPDATE_SECURITY_REVIEW.md` §8 moves the verdict to verified by local unit tests and in-memory signed-manifest dry run, still PARTIALLY_COMPLETE. External/authorization blockers remain: D-019 signing/notarization, D-033 tag/release authorization/publication, D-030/D-055 advisories, D-015 upstream credential rotation, D-018 audible playback unverified, D-022 Windows/macOS interactive GUI unverified, D-105 macOS Finder open, D-110 spell internals, D-111 local yanked-crate audit query, D-112 CLI subset of seconv, APP-05 screen reader. No pinned production trust anchor distribution/rotation workflow (D-117), no live end-to-end signed-feed download/stage/relaunch test (D-116), no expiry metadata. | **Partial/new capability** (no measured upstream in-app updater equivalent in this matrix); implementation locally verified, release-trust chain incomplete. |

References for this section: `apps/desktop/src/commands.rs`, `apps/desktop/src/app.rs`, `apps/desktop/src/spell.rs`, `apps/desktop/src/preferences.rs`, `apps/desktop/src/a11y.rs`, `crates/updater/src/lib.rs`, `crates/updater/examples/release_dryrun.rs`, `.github/workflows/release.yml`, `crates/ui-components/src/locale.rs`, `AUDIT/UPDATE_SECURITY_REVIEW.md`, `docs/engineering/UPDATE_SYSTEM.md`, `AUDIT/FINAL_TEST_EVIDENCE.md`.

## Verification update — 2026-12-30/31

Everything below was executed on this host on 2026-12-30 (or 2026-12-31 for
the release build and screenshots) and is recorded in full in
`AUDIT/FINAL_TEST_EVIDENCE.md` §8 and `AUDIT/PERFORMANCE_FINAL.md`:

- Local gates on the mission tree: `cargo fmt --check`, `cargo check
  --workspace --all-targets --locked`, `cargo clippy --workspace
  --all-targets --locked --offline -- -D warnings`, `RUSTDOCFLAGS="-D
  warnings" cargo doc --workspace --no-deps --locked`, `cargo deny check`,
  `cargo audit` (5 pre-existing allowed warnings) and `gitleaks git` all exit
  0. `cargo test --workspace --locked --no-fail-fast`: **2990 passed, 0
  failed, 0 ignored** across 72 result lines (desktop 355, updater 15,
  ui-components locale 15 with 788 identical EN/AR IDs at that mission; the
  release-hardening phase raised them to 834 and the 2027-01-01 menu expansion
  to 870 keys and the 2027-01-01 spell-check parity slice to 895 keys; the
  2027-01-01 format-parity wave ran **3068 passed, 0 failed, 0 ignored**
  across 72 result lines, subtitle-formats 1812).
- `cargo run --locked -p updater --example release_dryrun` with four dummy
  artifacts: exit 0 — 2042-byte signed envelope verified against an ephemeral
  Ed25519 key, all four targets offered 0.0.1→0.1.0 with SHA-256 and size
  checked, tampered bytes rejected, wrong trust anchor rejected.
- Release build `cargo build --release -p subtitle-edit-desktop --locked`:
  exit 0 in 947 s (15 m 46 s cold), binary 33,724,704 bytes.
- 17 screenshots (11 recaptured + 6 new) captured 2026-12-31 under Xvfb
  1280×820 with the release binary, each inspected, bytes/SHA-256 checked
  17/17 in `docs/screenshots/README.md`.
- Not claimed: live signed-feed download/stage/relaunch, real dictionary
  scan, audio/OCR/AI/speech runs, GPU rendering, Windows/macOS GUI,
  screen-reader output, independent second-model review, tag/release/signing.
  Hosted runs on mission commit `d1f36ab` all succeeded and are recorded in
  `AUDIT/FINAL_TEST_EVIDENCE.md` §9.


## Domain-by-domain matrix

### 1) Subtitle formats / interchange

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Format registry breadth | `/root/Downloads/Subtitle/src/libse/SubtitleFormats/*.cs` (429 handler-identifier files measured in prior audit; static rough count 2026-12-29: 395 classes inheriting `SubtitleFormat` under `/root/Downloads/Subtitle/src/libse`, method differs from audit's identifier count). | `crates/subtitle-formats` registries + `AUDIT/FORMAT_CAPABILITY_MATRIX.json`; FP-001 says 418/429 identifiers registered (394 text, 24 binary; 371 writable, 47 read-only). | `PARTIALLY_COMPLETE` | 11 identifiers not registered (8 base/helper + 3 C# leaves unregistered) per FP-001. | **Partial** (418/429) — evidence: `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` FP-001, `AUDIT/FORMAT_CAPABILITY_MATRIX.json`. |
| Text read/write round-trip | C# text `SubtitleFormat` subclasses. | `crates/subtitle-formats`; FP-002 cites registry round-trip probe and 1830 format tests. | `PARTIALLY_COMPLETE` | No byte-for-byte diff against running C#; documented per-format inherent loss remains. | **Partial/parity-leaning for registered formats** — evidence: FP-002/FP-003, `AUDIT/FINAL_TEST_EVIDENCE.md` (2948 workspace tests passed on prior mission baseline run record). |
| Binary/container subtitle readers | C# binary formats and container parsers (`ContainerFormats/*`, binary subtitle formats). | `crates/subtitle-formats` binary registry (24) + `crates/video-engine`/CLI streams-extract via ffprobe/ffmpeg. | `PARTIALLY_COMPLETE` | No Rust-native MKV/MP4/TS/PS parsers for embedded image/caption formats; depends on ffprobe/ffmpeg; no live C# binary diff per format. | **Partial** — FP-003/FP-006/FP-073. |
| Long-tail format behavior divergences | Per-format C# source modules. | Module docs in `crates/subtitle-formats/src/*.rs`, `AUDIT/FEATURE_PARITY.md`. | `PARTIALLY_COMPLETE` | Known deviations (e.g., SCC roll-up/color/italic limitations, Avid STL strictness) documented; no per-format golden-output C# runtime comparison in this mission. | **Partial** — FP-004. |
| Machine-readable capability matrix | No committed equivalent measured upstream. | `AUDIT/FORMAT_CAPABILITY_MATRIX.json` + `crates/subtitle-formats/tests/capability_matrix.rs`. | `COMPLETE_VERIFIED` | Matrix is only as good as its probe definition; still not a C# runtime diff. | **Better (repo evidence artifact)** than upstream's lack of committed matrix — evidence: FP-005, `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`. |

### 2) Timing / editing engine

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Core model / timecode arithmetic | `libse/Common/TimeCode.cs`, `Paragraph.cs`, `Subtitle.cs`. | `crates/core`, `crates/subtitle-timing`. | `COMPLETE_VERIFIED` | Covers time-code/frame helpers, not every timeline command. | **Parity (measured scope)** — FP-010, prior `cargo test -p core -p subtitle-timing` recorded in FP-010/FINAL_TEST_EVIDENCE. |
| Split/merge/casing/sort/validation/repair | `libse` + `Features/Tools/*` fix/repair families. | `crates/subtitle-engine` (split/merge/casing/sort/validation/repair). | `PARTIALLY_COMPLETE` | No per-tool enable/disable list; not all C# Tools windows/commands exposed; FixCommonErrors family not 1:1. | **Partial** — FP-011/FP-016. |
| Compare core | `src/ui/Features/Files/Compare/*`. | `subtitle-engine::compare`, CLI `compare`. | `PARTIALLY_COMPLETE` | No desktop compare window, no in-cell char highlighting/merge actions/display-equality mode. | **Partial** — FP-015. |

### 3) Validation / repair / lint

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| `seconv lint` rules/messages/order | `/root/Downloads/Subtitle/src/seconv/Core/SubtitleLinter.cs`, `/root/Downloads/Subtitle/src/seconv/Helpers/InfoLintReporter.cs`. | `apps/cli/src/lint.rs` + CLI integration tests. | `COMPLETE_VERIFIED` | No `--settings` overlay; fixed GeneralSettings defaults. | **Parity (measured scope)** — FP-012/FP-014, `cargo test -p subtitle-edit-cli` (80 passed) cited in FP-012. |
| Lint settings overlay | `seconv --settings:<path.json>`. | Not implemented. | `NOT_IMPLEMENTED` | Missing settings overlay/threshold overrides. | **Missing** — FP-013. |
| Validation/repair engine | C# fix/validation behaviors across tools. | `crates/subtitle-engine` validation/repair; desktop issues panel. | `PARTIALLY_COMPLETE` | Not full C# FixCommonErrors/UI parity. | **Partial** — FP-011. |

### 4) Spell-check (engine + UI)

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Spell-check engine/rules | `/root/Downloads/Subtitle/src/libuilogic/SpellCheck/SpellChecker.cs`, `/root/Downloads/Subtitle/src/libuilogic/SpellCheck/SpellCheckWordLists.cs`, dictionaries. | `crates/spellcheck` (`checker.rs`, `dictionary.rs`, `backend.rs`, `double.rs`, `no_break_after.rs`, `xml.rs`); 71 crate tests at 2027-01-02 (static scan `#[test]` count; cargo run recorded in `AUDIT/FINAL_TEST_EVIDENCE.md`). | `PARTIALLY_COMPLETE` | D-110: no bundled dictionaries, no Voikko/Hunspell in-process, UTF-16 index differences, no auto-break consumer; 2027-01-01/02 ports ChangeAll rewrite, UseAlways list, `NoBreakAfterListFile`/`CanBreak` with documented regex/cache approximations. | **Partial** — FP-020..023, D-110. |
| Spell-check backend | C# Hunspell/Voikko/other integrations. | External local `enchant-2`/`hunspell`/`aspell` backend (`crates/spellcheck/src/backend.rs`). | `PARTIALLY_COMPLETE` | Alternative mechanism, not in-process Hunspell/Voikko; depends on host tool/dictionaries. | **Partial/alternative** — FP-022. |
| CLI spellcheck verb | `seconv` has no spell-check subcommand (measured). | `apps/cli/src/main.rs` subcommand `spellcheck`; `apps/cli/src/spell_check.rs`. | `COMPLETE_VERIFIED` | Desktop/UI richness absent; depends on external backend/dicts. | **Better (CLI capability vs seconv absence)** for this narrow feature — FP-024. |
| Desktop spell-check panel (2026-12-29) | C# `SpellCheckWindow`/manager/undo/UseAlways flow. | `apps/desktop/src/spell.rs`, `apps/desktop/src/app.rs`, `apps/desktop/src/preferences.rs`, locale keys. | `COMPLETE_VERIFIED` | Locally verified 2026-12-30 (5 helper tests, panel tests, 2990 workspace tests, screenshot `desktop-shell-spellcheck.png`; no live dictionary scan). D-108/D-110/D-113/D-114 remain for full upstream parity (per-word undo/UseAlways, ChangeAll rewrite, NoBreakAfterList, bundled dicts, Voikko/Hunspell, substring change-all, English-only helper errors). `AUDIT/FINAL_TEST_EVIDENCE.md` §8. | **Partial** — implemented panel over engine, not full C# manager parity. |

### 5) OCR

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Tesseract OCR adapter | C# Tesseract engine in OCR features (`Features/Ocr/Engines/*`). | `crates/ocr-engine` (`tesseract.rs`, `tsv.rs`) + desktop OCR panel. | `PARTIALLY_COMPLETE` | No bundled Tesseract/traineddata; user installs tools. | **Partial** — FP-030. |
| OCR engine breadth / preprocessing / fix pipeline | 17 C# `OcrEngineType` entries and OCR fix/preprocess/ASSA alignment flows. | Only Tesseract adapter + region grouping/panel. | `PARTIALLY_COMPLETE` | 16 other engines absent; no OCR text-fix pass, preprocessing pipeline, OCR->ASSA alignment. | **Missing/partial** — FP-031/FP-032. |

### 6) Speech-to-text / forced alignment / diarization

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| whisper.cpp ASR adapter | C# whisper.cpp engine + speech-to-text flows. | `crates/asr-engine/src/runtime.rs` (`WhisperCli`), desktop speech panel, CLI/runtime integration tests (some tool-gated). | `PARTIALLY_COMPLETE` | Runtime/model not bundled; real inference not rerun in this doc/host context; only tiny/base previously measured (per FP-040). | **Partial** — FP-040, D-017/D-094. |
| STT/ASR engine breadth | ~35 STT identifiers in upstream. | Only whisper.cpp runtime adapter; other descriptors/migration mappings only. | `PARTIALLY_COMPLETE` | 34 other adapters absent. | **Missing breadth / partial overall** — FP-041. |
| Forced alignment | C# forced align flows (e.g., Crisp align-only / sync features). | `crates/forced-alignment`, CLI `align` (subcommand present; static CLI inventory 2026-12-29), desktop speech alignment. | `PARTIALLY_COMPLETE` | No bundled models; cannot complete real alignment on this host; depends on whisper-cli/model. | **Partial** — FP-042. |
| VAD / diarization | silero VAD / pyannote paths in upstream. | `crates/asr-engine/src/vad.rs`, `crates/diarization` (energy-based). | `PARTIALLY_COMPLETE` | No neural VAD/diarization models. | **Partial** — FP-043. |
| Speech-to-text timing fixer / quality report | `SpeechToTextTimingFixer`, `SpeechToTextQualityReport`, quality report UI. | `crates/asr-engine/src/timing_fix.rs` (`shorten_via_wave_peaks`, `sort_and_remove_overlaps`, `shorten_long_duration`, `find_percentage`), `crates/asr-engine/src/quality.rs` (`SpeechToTextQualityReport::analyze`, issue types/counts/log string); 20 module tests (2027-01-02). | `PARTIALLY_COMPLETE` | Engine ported and unit-tested; no CLI/desktop wiring or quality-report UI; real audio inference not re-run on this host. | **Partial** — FP-044. |

### 7) Translation

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Local translation | C# LlamaCppTranslate and other local/cloud options. | `crates/local-providers/src/translation.rs` (`LlamaCompletion`), CLI `translate`, desktop local provider. | `PARTIALLY_COMPLETE` | Runtime/model not bundled; no real model run in this doc. | **Partial** — FP-050. |
| Translation provider breadth | 27 `IAutoTranslator` implementers. | One OpenAI-compatible cloud adapter (gate-controlled) + local llama-completion. | `PARTIALLY_COMPLETE` | NLLB/Ollama/LM Studio/LibreTranslate/DeepL/Google/others absent; paid/GPU inference untested (D-024). | **Partial** — FP-051, D-024. |
| Offline-by-default gate | C# offline setting exists; Rust adds explicit gate architecture. | `crates/cloud-providers`, `crates/security`/policy gate, default offline in desktop prefs. | `COMPLETE_VERIFIED` | Paid endpoints untested by design; no live cloud test. | **Parity on policy, stronger explicit gate evidence** — FP-052/FP-090, prior cloud-provider tests cited. |

### 8) Text-to-speech

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Local TTS adapter | C# TTS engines include piper/espeak paths among many. | `crates/tts-engine` (piper/espeak-ng child-process adapter). | `PARTIALLY_COMPLETE` | piper absent on host historically; no models/voices bundled; no voice selection UI. | **Partial** — FP-060. |
| TTS engine breadth / voice cloning | 34 `ITtsEngine` implementations, voice cloning/actor voices/review. | Not implemented beyond local adapter. | `NOT_IMPLEMENTED` | 33 other engines and cloning/actor/review flows absent. | **Missing** — FP-061. |

### 9) Media playback / waveform / audio sync / burn-in

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Audio decode/playback/waveform/sync | C# player/waveform/sync features. | `crates/audio-engine` (playback/sync/waveform), `crates/media-pipeline`, desktop `media.rs`. | `PARTIALLY_COMPLETE` | Audible output unverified on headless host (D-018); no real audio-device verification in this doc. | **Partial** — FP-070, D-018. |
| Video frame preview/streaming | C# video preview/frame decode. | `crates/video-engine` (RGBA frame stream), desktop media panel. | `PARTIALLY_COMPLETE` | No GPU compositing; Windows/macOS interactive GUI unverified (D-022). | **Partial** — FP-071, D-022. |
| Burn-in subtitles | C#/seconv burn-in + effects. | `apps/desktop/src/burn.rs` (ffmpeg `subtitles` filter, temp workspace). | `PARTIALLY_COMPLETE` | No CLI burn-in verb; effect library absent; depends on ffmpeg/libass. | **Partial** — FP-072. |
| Media track list/extract | C# container/media handling. | CLI `streams`/`extract` via ffprobe/ffmpeg (`apps/cli/src/main.rs` subcommands present). | `PARTIALLY_COMPLETE` | Depends on installed ffprobe/ffmpeg; no native container parsers. | **Partial** — FP-073. |

### 10) Desktop UI shell (menus/commands/palette, panels, grid/editor, recovery, batch)

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Shell/grid/editor/recovery/batch | Full Avalonia Main/Tools windows (`src/ui/Features/Main/*`, many windows). | `apps/desktop` (Iced 0.14): `app.rs` (~15271 lines, static count 2026-12-29), `document.rs`, `recovery.rs`, `recent.rs`, `workspace.rs`, `batch.rs`, `preferences.rs`. Prior evidence: 328 desktop tests (FP-080). | `PARTIALLY_COMPLETE` | Smaller feature/window surface than C#; Windows/macOS interactive GUI unverified (D-022); macOS Finder open missing (D-105). | **Partial** — FP-080/FP-081, D-022/D-105. |
| Menu bar + command registry + palette (2026-12-29; expanded 2027-01-01) | C# menus/commands across UI. | `apps/desktop/src/commands.rs` (66 commands, 10 categories), `apps/desktop/src/app.rs` menu bar/dropdown + command palette (`ToggleCommandPalette`, query/filter/run) + `command_available` gating, `a11y.rs` dismissal/focus helpers. | `COMPLETE_VERIFIED` | Locally verified 2027-01-01 (6 registry tests + menu/palette/key/availability tests + workspace tests in `AUDIT/FINAL_TEST_EVIDENCE.md` §12) and recaptured screenshots (`menu-subtitle`, `menu-audio`, `menu-view`, `command-palette`, `command-palette-filtered`, `arabic-palette`). No full upstream command coverage (66 commands; compare/ASSA/Tools windows still absent). | **Partial** — locally verified by tests and screenshots. |
| Side panels | Many C# tool windows. | Media/OCR/AI/Speech/Workspace/Batch/Preferences/Issues/Spellcheck/Update center panels in desktop code. | `PARTIALLY_COMPLETE` | Compare, ASSA style, spell-check manager parity, and many C# windows absent. | **Partial** — FP-081. |

### 11) CLI (`seconv` vs Rust CLI)

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| CLI command/flag surface | C# `seconv`: 10 subcommands and 121 options/flags (131 `ShowParameter` entries) per `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`/scorecard; source at `/root/Downloads/Subtitle/src/seconv/Program.cs`. | Rust CLI (`apps/cli/src/main.rs`): 12 subcommands (`formats, info, streams, extract, compare, convert, edit, repair, align, translate, lint, spellcheck`) and 38 long flags, static count 2027-01-02 (23 at 2026-12-29; wave 25 added settings/profile/encoding flags, wave 26 added convert timing/cleanup transforms). | `PARTIALLY_COMPLETE` | D-112: subset/alternative, not seconv port; timing transforms, encoding options and `--settings`/`--profile` overlays are ported; still missing burn-in/effects, OCR options, translation-provider flags, ASSA styling, replace rules, plain-text/image options and FCE/RF fix flags. | **Partial** — FP-012/FP-013/FP-024/scorecard #11, D-112. |
| Lint parity | `seconv lint` behavior/messages/JSON/exit codes. | `lint` subcommand + tests. | `COMPLETE_VERIFIED` | Settings overlay missing. | **Parity (measured scope)** — FP-012/FP-014. |
| Spellcheck CLI | No `seconv` spellcheck subcommand. | `spellcheck` subcommand. | `COMPLETE_VERIFIED` | External backend/dictionaries required. | **Better (narrow capability)** — FP-024. |

### 12) Localization (EN/AR, RTL/bidi)

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Locale catalogues | C# ships 36 language files (~5452 leaf strings for en/ar context in audit). | `crates/ui-components/src/locale.rs` English+Arabic catalogues; 675 identical keys gate (FP-084). | `PARTIALLY_COMPLETE` | Only 2 languages vs 36; not a translation of all upstream strings. | **Partial** — FP-084, scorecard #12. |
| RTL/bidi layout | C# RTL support. | Desktop RTL layout/wiring and Arabic locale; `a11y.rs`/theme/panel layout code paths exist. | `COMPLETE_VERIFIED` | No live screen-reader verification; bidi edge behavior not fully audited here. | **Parity (measured scope)** — FP-085. |

### 13) Accessibility

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Keyboard/focus/labels | Avalonia automation/accessibility options (upstream surface). | `apps/desktop/src/a11y.rs` keyboard dismissal/focus/shortcut guards; desktop tests (23 a11y tests cited by FP-083). | `PARTIALLY_COMPLETE` | No AccessKit tree or live-region announcements (APP-05); screen-reader use unsupported/not claimed. | **Partial** — FP-083, D-022 context, APP-05. |
| Screen-reader/accessibility tree | Upstream has richer desktop platform integration. | No AccessKit/live-region integration evidenced. | `BLOCKED_TECHNICAL` | APP-05 / iced/AccessKit limitation noted in audits; no screen-reader verification. | **Missing/blocked** — APP-05, scorecard #15. |

### 14) Offline/privacy/security

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Offline-by-default + no silent local->cloud fallback | C# offline setting exists. | `cloud-providers` gate, loopback exemption, default offline; local translation has no cloud provider. | `COMPLETE_VERIFIED` | Paid endpoints untested by design. | **Parity+ (explicit gate evidence)** — FP-052/FP-090. |
| No telemetry | No analytics SDK requirement stated. | Source/dependency scan evidence recorded in prior audit. | `COMPLETE_VERIFIED` | Scan is point-in-time. | **Parity (verified by scan evidence)** — FP-091. |
| Dependency/advisory policy | NuGet ecosystem differs. | `deny.toml`, cargo-audit/deny evidence; D-030/D-055/D-111 tracked. | `PARTIALLY_COMPLETE` | D-030 unmaintained `ttf-parser`, D-055 `lru` unsound transitive warning context, D-111 local yanked-crate check timeout (hosted audit compensating per defect). | **Partial** — FP-092, D-030/D-055/D-111. |
| Secret hygiene (repo) | Upstream history contains exposed Google Lens credential (outside this repo's tracked history) per D-015. | D-015 records gitleaks clean for this repo's tracked HEAD; updater review found no updater private key. | `BLOCKED_EXTERNAL` | Upstream credential rotation/revocation remains upstream-owner action (D-015). | **Partial for this repo / blocked for upstream** — D-015, `AUDIT/UPDATE_SECURITY_REVIEW.md`. |

### 15) Secure auto-updates and update center

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Signed manifest + verified artifact updater (2026-12-29) | No in-app secure updater equivalent measured in C# source for this matrix. | `crates/updater` + desktop update center + docs/review (`crates/updater/src/lib.rs`, `apps/desktop/src/app.rs`, `AUDIT/UPDATE_SECURITY_REVIEW.md`, `docs/engineering/UPDATE_SYSTEM.md`). | `COMPLETE_VERIFIED` | Locally verified 2026-12-30 (15 updater unit tests, desktop update-panel tests, `release_dryrun` PASS, `AUDIT/UPDATE_SECURITY_REVIEW.md` §8; screenshot `desktop-shell-update-center.png` offline default). No live signed-feed download/stage/relaunch E2E (D-116); no pinned production trust anchor distribution/rotation workflow (D-117); no OS signing/notarization (D-019); no published signed feed (D-033); manual rollback, backup discard not wired, no health check (D-116). `AUDIT/FINAL_TEST_EVIDENCE.md` §8. | **Partial/new capability** (implemented and locally verified; release-trust chain incomplete). |
| Release workflow update-manifest dry run (2026-12-29) | N/A in C# source. | `.github/workflows/release.yml` includes `dry_run` and ephemeral-key manifest dry-run step (`release_dryrun` example). | `COMPLETE_VERIFIED` | Local 2026-12-30: YAML parses, release job pinned to Rust 1.100.0, `release_dryrun` example exit 0. Hosted 2026-12-31: tagless `dry_run=true` dispatch on mission commit `d1f36ab` (run `52870519156`) attempt 2 succeeded 6/6 — all four target builds, `sbom`, and `release` job; `Validate release artifacts`, `Dry-run signed update manifest (ephemeral key, no publish)` and `Upload validation artifacts` succeeded while provenance attest and publish were skipped by design. Attempt 1 had its macOS arm64 build job cancelled in queue by GitHub runner capacity (0 steps) and was rerun; `AUDIT/FINAL_TEST_EVIDENCE.md` §9. No real publish/attest was exercised; D-019/D-033 still block signed/public release. | **Partial toward full release** (local + hosted dry run verified; publish/signing still blocked). |

### 16) Packaging / release / signing

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Unsigned packaging artifacts / dry-run validation | Upstream has its own release process (not measured here). | `packaging/` scripts, `.github/workflows/release.yml`, prior dry-run evidence in D-033/FP-093/094 and release docs. | `PARTIALLY_COMPLETE` | Unsigned; no AppImage; Windows/macOS GUI interaction not fully verified; rpm install on Fedora/RHEL unverified (per D-019/D-022 context). | **Partial** — FP-093/FP-094, D-019/D-022. |
| Signing / notarization | Upstream distribution trust differs. | No signing/notarization implemented; workflow secret-gated/no key material. | `BLOCKED_EXTERNAL` | D-019 requires owner-held certificates/credentials. | **Missing/blocked** — D-019. |
| Tag / GitHub Release publication | Upstream release publication outside scope. | No tags/releases in repo (FINAL_PROJECT_BASELINE). | `BLOCKED_AUTHORIZATION` | D-033 owner authorization required; publish steps gated. | **Missing/blocked** — D-033. |

### 17) Local AI runtime / model provisioning

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Model/runtime provisioning | Upstream integrates/downloads/runs various tools/models (feature-specific). | `crates/model-manager` (store/download/atomic replace), runtime descriptors/adapters in asr/tts/local-providers/ocr. | `PARTIALLY_COMPLETE` | No runtime or model bundled/downloaded by default; no download UI; user must install tools/models (D-017/D-094). | **Partial** — FP-095, D-017. |

### 18) Testing / engineering evidence

| Domain | Upstream C# surface (measured) | Rust implementation + evidence | Status | Verified gap(s) | Better / parity / partial / missing (evidence) |
|---|---|---|---|---|---|
| Automated tests/gates | Upstream has tests (not measured in this matrix). | Prior mission records: 2948 workspace tests passed; 2026-12-30 mission: **2990 passed / 0 failed / 0 ignored** (72 result lines), fmt/check/clippy/rustdoc/deny/audit/gitleaks exit 0 (`AUDIT/FINAL_TEST_EVIDENCE.md` §8). | `COMPLETE_VERIFIED` | Some real-tool tests skip loudly when tools/models absent; local yanked-crate audit query timeout (D-111). Not rerun by this doc. | **Verified evidence exists** (for cited baseline/gates) — `AUDIT/FINAL_TEST_EVIDENCE.md`, FP-092/scorecard #18. |
| Audit trail | No equivalent in-repo audit corpus measured. | `AUDIT/*` records, parity matrix, capability matrix, defect register, update security review. | `COMPLETE_VERIFIED` | Documentation can drift; this doc is static source-inspection only. | **Better (evidence corpus)** — scorecard #17. |
| 2026-12-29/30 additions final gates | N/A. | Local gates executed 2026-12-30: fmt/check/clippy/rustdoc/deny/audit/gitleaks exit 0; workspace tests 2990 passed / 0 failed / 0 ignored (desktop 355, updater 15); `release_dryrun` PASS; release build 947 s; 17 screenshots 2026-12-31; `AUDIT/FINAL_TEST_EVIDENCE.md` §8. Hosted on mission commit `d1f36ab` (2026-12-31): CI `52870483397` 11/11, Arabic `52870483426` 1/1, Security `52870503191` 5/5, Fuzz `52870511110` 1/1, Release dry run `52870519156` attempt 2 6/6 all success. | `COMPLETE_VERIFIED` | Hosted runs recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §9; no live updater E2E or real dictionary scan was run. | **Verified locally and hosted** (all five workflows green on `d1f36ab`). |

## Comparison vs other tools (scope control)

- Measured in this document: **Subtitle Edit (C# upstream at `/root/Downloads/Subtitle/src`) only**.
- **Not evaluated:** Aegisub, Jubler, Gaupol, Subtitle Composer, Amara, CaptionHub, Descript, Whisper GUI apps, FFmpeg-only workflows, or any other subtitle editor/tool. No claims about them are made.

## Summary table (counts by status per domain)

Counts reflect rows in the domain tables above (including 2026-12-29 addition rows in that dedicated section). They are documentation row counts, not test counts.

| Domain | COMPLETE_VERIFIED | IMPLEMENTED_UNVERIFIED | PARTIALLY_COMPLETE | BLOCKED_EXTERNAL | BLOCKED_AUTHORIZATION | BLOCKED_TECHNICAL | NOT_IMPLEMENTED | Row total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 2026-12-29 additions (dedicated) | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 3 |
| Formats / interchange | 1 | 0 | 4 | 0 | 0 | 0 | 0 | 5 |
| Timing / editing engine | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 3 |
| Validation / repair / lint | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 3 |
| Spell-check (engine + UI) | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 4 |
| OCR | 0 | 0 | 2 | 0 | 0 | 0 | 0 | 2 |
| Speech/ASR/alignment/diarization | 0 | 0 | 4 | 0 | 0 | 0 | 1 | 5 |
| Translation | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 3 |
| Text-to-speech | 0 | 0 | 1 | 0 | 0 | 0 | 1 | 2 |
| Media playback/waveform/audio sync/burn-in | 0 | 0 | 4 | 0 | 0 | 0 | 0 | 4 |
| Desktop UI shell | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 3 |
| CLI (seconv vs Rust CLI) | 2 | 0 | 1 | 0 | 0 | 0 | 0 | 3 |
| Localization (EN/AR, RTL/bidi) | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 2 |
| Accessibility | 0 | 0 | 1 | 0 | 0 | 1 | 0 | 2 |
| Offline/privacy/security | 2 | 0 | 1 | 1 | 0 | 0 | 0 | 4 |
| Secure auto-updates / update center | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 2 |
| Packaging / release / signing | 0 | 0 | 1 | 1 | 1 | 0 | 0 | 3 |
| Local AI runtime / model provisioning | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 1 |
| Testing / engineering evidence | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 3 |
| **Total** | **20** | **0** | **30** | **2** | **1** | **1** | **3** | **57** |

## Largest remaining gaps

1. **CLI parity with `seconv` is still a subset** (D-112): Rust CLI has 12 subcommands / 38 long flags (static count 2027-01-02, `apps/cli/src/main.rs`; 23 at 2026-12-29) vs C# seconv 10 subcommands / 121 options/flags (131 `ShowParameter` entries) per `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`/scorecard. Ported since: `lint`/`spellcheck` verbs (the latter CLI-only), encoding/fallback options, `--settings`/`--profile` overlay, and `convert` timing/cleanup transforms (offset, frame rate, speed, duration adjust, deletions, renumber). Still missing burn-in/effects, OCR options, translation-provider flags, ASSA styling, replace rules, image/plain-text options, FCE/RF fix flags.
2. **AI breadth/runtime provisioning remains limited** (D-017/D-094/FP-041/051/061): only whisper.cpp ASR adapter, local llama-completion translation, one OpenAI-compatible cloud provider, piper/espeak-ng TTS; no bundled runtimes/models; 34 other STT engines and most C# translation/TTS/OCR engines absent.
3. **Desktop feature breadth vs C#** (FP-080/081/083, D-108/D-110): no compare/ASSA-style/spell-manager-parity windows; command registry/palette expanded to 10 menus/66 commands and locally verified by tests and screenshots (2027-01-01).
4. **Accessibility is keyboard-focused but not screen-reader complete** (APP-05): no AccessKit/live regions; screen-reader use unsupported.
5. **Release trust chain incomplete** (D-019/D-033): unsigned/unnotarized artifacts, no authorized tag/public release, updater is locally unit-tested and dry-run verified, but has no pinned production key distribution/rotation workflow (D-117), no end-to-end signed-feed verification (D-116) and no published feed (D-033).
6. **Platform verification gaps** (D-018/D-022/D-105): audible playback unverified on headless host; Windows/macOS interactive GUI unverified; macOS Finder Apple-event open missing.
7. **Spell-check internals** (D-110): no UseAlways load/ChangeAll rewrite/NoBreakAfterList/bundled dictionaries/Voikko/Hunspell; UTF-16 index mismatch.

## What would move each domain

| Domain | What would move it |
|---|---|
| Formats / interchange | Add missing 11 identifier mappings where appropriate, run golden-output diffs against C# outputs for high-risk formats, and document/close SCC/Avid STL divergences with fixture evidence. |
| Timing / editing engine | Map/implement remaining high-value Tools commands, add per-rule controls where product requires, and add parity fixtures for timeline operations. |
| Validation / repair / lint | Implement `--settings` overlay for lint thresholds and expand repair parity against C# FixCommonErrors with per-rule tests. |
| Spell-check | Close D-110/D-113/D-114 (UseAlways load, ChangeAll rewrite, NoBreakAfterList, dictionary packaging/download policy, Hunspell/Voikko decision, substring change-all, localized helper errors), and run the new desktop panel against a configured dictionary folder (local tests/screenshots already recorded). |
| OCR | Add preprocessing/fix pass/OCR->ASSA alignment and decide/provider additional engines; bundle or document Tesseract/traineddata provisioning. |
| Speech/ASR/alignment/diarization | Bundle/provision whisper/ffmpeg/model flow, run real alignment/ASR smoke on target platforms, add neural VAD/diarization or clearly scope non-goal. |
| Translation | Add provider/model provisioning UX, expand providers only with gate tests, and run real local model smoke (no cloud fallback). |
| Text-to-speech | Add model/voice provisioning, selectable voices, and real synthesis smoke on supported hosts. |
| Media playback/waveform/audio sync/burn-in | Verify audible playback on real audio devices (D-018), verify Windows/macOS GUI media behavior (D-022), add CLI burn-in only if scoped. |
| Desktop UI shell | Desktop smoke for command palette/menu/spell/update panels is locally verified (tests + screenshots); expand command coverage toward high-value C# workflows and verify on Windows/macOS. |
| CLI (seconv vs Rust CLI) | Prioritize a compatibility subset (`--settings`, encoding, burn-in, OCR/translate options) with tests; keep honest subset labeling until parity is measured. |
| Localization (EN/AR, RTL/bidi) | Add more locales with key-parity gates and run bidi/RTL visual checks for new panels. |
| Accessibility | Add AccessKit/live-region support when feasible; perform screen-reader smoke on Windows/macOS/Linux (closes APP-05 path). |
| Offline/privacy/security | Re-run cargo audit/yanked checks (D-111), resolve/track D-030/D-055 upstream upgrades, keep no-telemetry/gate tests in CI. |
| Secure auto-updates / update center | Add end-to-end signed-feed dry-run on disposable install, define trust-anchor provisioning/rotation, add manifest expiry metadata, add post-install health check/backup cleanup policy (local gates and in-memory dry run are already recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §8). |
| Packaging / release / signing | Obtain owner authorization (D-033), configure signing/notarization (D-019), publish signed/tagged release with checksums/provenance. |
| Local AI runtime / model provisioning | Ship a bounded model/runtime manager UX with explicit download consent, checksums, and offline-safe defaults. |
| Testing / engineering evidence | Keep `AUDIT/FINAL_TEST_EVIDENCE.md` updated with exact commands/results for new mission work; rerun hosted gates on final commit. |

## Evidence sources read (this audit)

Primary source files inspected: `README.md`, `docs/USER_GUIDE.md`, `Cargo.toml`, `apps/cli/src/main.rs`, `apps/desktop/src/commands.rs`, `apps/desktop/src/spell.rs`, `apps/desktop/src/preferences.rs`, `apps/desktop/src/a11y.rs`, `apps/desktop/src/app.rs` (targeted rg/sed ranges), `crates/updater/src/lib.rs`, `crates/updater/examples/release_dryrun.rs`, `crates/ui-components/src/locale.rs` (targeted rg), `.github/workflows/release.yml` (targeted range), `docs/engineering/UPDATE_SYSTEM.md`, `AUDIT/UPDATE_SECURITY_REVIEW.md`.

Audit records consulted: `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`, `AUDIT/FINAL_COMPETITIVE_SCORECARD.md`, `AUDIT/FEATURE_PARITY.md`, `AUDIT/FEATURE_MATRIX.md`, `AUDIT/FINAL_PROJECT_BASELINE.md`, `AUDIT/PREVIOUS_PROMPTS_RECOVERY.md`, `AUDIT/DEFECT_REGISTER.md`, `AUDIT/FINAL_TEST_EVIDENCE.md`, `AUDIT/PERFORMANCE_FINAL.md`, `docs/screenshots/README.md`, `scripts/capture_desktop_screenshots.sh`.

Upstream presence check: `/root/Downloads/Subtitle/src` exists (contains `libse`, `ui`, `seconv`, etc.); static rough count command used: `classes inheriting SubtitleFormat = 395` (Python scan 2026-12-29; method differs from FP-001 identifier count).

Static counts produced in this audit (2026-12-29): desktop command IDs 35 (5 categories); updater `#[test]` count 15; updater `.rs` files 2; spellcheck crate `#[test]` count 28; Rust CLI 12 named subcommands / 23 long flags; workspace crates/apps 29/2 (filesystem); locale `update.*` key matches 104 and `spell.*` 62 (rg count, includes EN/AR entries). These counts are source-static and not runtime proof.

## Remediation note — 2026-12-31 (D-113..D-117)

- **D-113/D-114/D-115 fixed:** spell-check change-all is token-boundary;
  spell and update-center errors are typed and localized through EN+AR keys.
- **D-116 fixed with residual:** pending-update marker, 30 s health
  confirmation, backup discard on confirm, start-up rollback and relaunch with
  original arguments; a binary that never reaches `main` still needs a later
  launch or external watchdog. No end-to-end signed-feed download/restart
  cycle on a real desktop OS was run.
- **D-117 `PARTIAL`:** mandatory `expires_at`/max 365-day lifetime, 24 h
  future clock-skew rejection, validated `key_id`/`next_trust_anchor` surfaced
  as `next_key_fingerprint` without adoption; no pinned production feed/trust
  anchor, automated rotation adoption, or transparency log.
- Local evidence: workspace tests 3005 passed / 0 failed / 0 ignored (desktop
  364, ui-components 43, updater 21); fmt/check/clippy/rustdoc/deny/audit/
  gitleaks/release dry run pass — `AUDIT/FINAL_TEST_EVIDENCE.md` §10.

## Menu surface expansion — 2027-01-01

- Desktop command surface expanded from 35 commands in 5 categories to
  **66 commands in 10 categories** (File, Edit, Subtitle, Video, Audio, Tools,
  AI, View, Window, Help), all mapped to existing real `Message` handlers and
  gated by shell state. EN+AR locale catalogues now carry **870 identical
  keys** (834 at `aa67b99`, after the release-hardening additions). Local evidence and hosted runs: `AUDIT/FINAL_TEST_EVIDENCE.md`
  §12; screenshots: `docs/screenshots/README.md` (including new
  `desktop-shell-menu-subtitle.png` and `desktop-shell-menu-audio.png`).
- Static counts refreshed 2027-01-01: desktop command IDs **66** (10
  categories); locale EN+AR **870** message IDs each; desktop tests **372**.
  Earlier static counts in this document remain as the dated 2026-12-29
  snapshot.

## Spell-check parity slice — 2027-01-01

- Engine (`crates/spellcheck`): `SpellCheckManager` change-all rewrite (applied
  during paragraph scanning, exact-case map lookup, trailing-apostrophe suffix
  fallback, bounded replacement budget) and `<language>_UseAlways.xml` list
  persistence with `SpellCheckConfig::remember_use_always_list` (default on);
  session-only change-all pairs via `add_session_change_all_word`; 43 crate
  tests.
- Desktop (`apps/desktop/src/{spell,app,preferences,a11y}.rs`): per-word undo,
  Ignore all, Add to names, Use always editor (add/remove/invalid refusal),
  `spell_remember_use_always` toggle, localized EN/AR status and error keys;
  desktop tests 381 (11 spell-helper tests, 5 new app tests). D-108 is
  `FIXED`; D-110 stays `PARTIAL` (no `NoBreakAfterList`, bundled dictionaries,
  Voikko/in-process Hunspell, UTF-16 indices).
- CLI (`apps/cli`): `spellcheck --change-all FROM=TO` (repeatable, session
  only) and `--no-use-always`, applies persisted UseAlways by default and
  reports automatic `replacements` / `totalReplacements`; 25 long flags total.
  D-112 remains `OPEN` for the rest of the `seconv` surface.
- Locale catalogues: **895 identical EN/AR message IDs** (870 + 25 spell keys);
  desktop tests 381; workspace local gates 3045 passed / 0 failed / 0 ignored
  (`AUDIT/FINAL_TEST_EVIDENCE.md` §13).

## Format-parity wave — 2027-01-01

- Adobe Encore (`crates/subtitle-formats/src/adobe_encore.rs`): the
  `LineTabNewLine` writer ports the C# 3+ line auto-break DP (43/33 defaults,
  continuation indent), all six writers strip tags with
  `RemoveHtmlTags(text, true)` semantics, readers convert `//` and alternate
  `@Italic@` then run `FixInvalidItalicTags`, `FixUpperTags` ported and the
  UTF-16 200-character continuation guard applied; 27 module tests.
- Frame clocks (`scenarist.rs`, `fcp_xmeml.rs`, `fcp_fcpxml.rs`,
  `adobe_encore.rs`): frame-rate-aware constructors with the pinned C#
  `FinalCutProXml15.cs` mapping and 23.976 fallback for invalid values; no
  project-wide frame-rate setting (D-051 stays OPEN).
- EBU-TT (`crates/subtitle-formats/src/ebu_tt.rs`): bounded `<style>` chain
  resolution (depth 3, cycle guard) and `#RGB`/named colour normalization;
  13 module tests.
- Netflix Timed Text (`crates/subtitle-formats/src/netflix_tt.rs`): base
  loader trim/blank-line/`{\an2}` cleanups and the C# alignment-strip guard;
  21 module tests; documented style-index/div-timing subset remains.
- Module tests current: `adobe_encore` 27, `ebu_tt` 13, `fcp_fcpxml` 83,
  `fcp_xmeml` 21, `netflix_tt` 21, `scenarist` 8; workspace local gates
  **3068 passed / 0 failed / 0 ignored** across 72 result lines
  (`AUDIT/FINAL_TEST_EVIDENCE.md` §14). Hosted on wave commit `2935717`:
  CI `53101686108` 11/11, Arabic ASR `53101686088` 1/1, Security
  `53101730451` 5/5, Fuzz `53101736471` 1/1, tagless Release dry run
  `53101742660` 6/6 all success (§14.2). D-047 remains documented OPEN; D-048
  is `PARTIAL`, D-051/D-052 stay `OPEN` with documented limits, D-060 stays
  `PARTIAL`.
