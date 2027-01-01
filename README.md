<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/wordmark-light.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/branding/wordmark-dark.png">
    <img src="assets/branding/wordmark-dark.png" alt="ZeidexSoft Subtitle Edit" width="440">
  </picture>
</p>

<p align="center">
  A cross-platform subtitle editor written from scratch in Rust, with a local-first AI stack
  for speech, OCR, translation and synthesis.
</p>

<p align="center">
  <a href="https://github.com/zeiad6/subtitleedit-rust/actions/workflows/ci.yml">
    <img alt="CI" src="https://github.com/zeiad6/subtitleedit-rust/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/zeiad6/subtitleedit-rust/actions/workflows/security.yml">
    <img alt="Security" src="https://github.com/zeiad6/subtitleedit-rust/actions/workflows/security.yml/badge.svg?branch=main"></a>
  <img alt="Rust 1.100.0" src="https://img.shields.io/badge/rust-1.100.0-orange.svg">
  <img alt="Version 0.1.0" src="https://img.shields.io/badge/version-0.1.0-blue.svg">
  <img alt="License MIT" src="https://img.shields.io/badge/license-MIT-green.svg">
  <img alt="Windows, macOS and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg">
</p>

> **Project status: pre-1.0 engineering preview.**
> The workspace builds, the test suite passes, and the desktop app edits real
> subtitle files in English and Arabic; it has a menu bar, command palette,
> spell-check panel and a signed-update center that needs a user-supplied feed
> and trust anchor. Local AI features run installed tools (whisper.cpp,
> llama.cpp, Tesseract, espeak-ng) that are **not bundled**; owner release
> signing keys are **not provisioned** yet, so artifacts remain unsigned, no
> update feed is published, and no version tag or GitHub release exists. Every
> measured result and open gap is recorded under [`AUDIT/`](AUDIT/).

![The running desktop app with an eight-cue Arabic/English subtitle open and the checks panel showing a real warning](docs/screenshots/desktop-shell-bilingual-checks.png)

*The running Linux desktop build under Xvfb (not a mock-up): ZeidexSoft navy,
teal and amber theme, structured BiDi-safe columns, an eight-cue
Arabic/English SubRip file, and the checks panel reporting a real line-length
warning. More captures (including the light theme) and the exact commands are
in [`docs/screenshots/`](docs/screenshots/README.md).*

<p align="center">
  <img src="docs/screenshots/desktop-shell-bilingual-light.png" alt="Light theme with Arabic row 2 selected" width="900">
</p>

*Light theme with cue 2 (Arabic) selected, showing tabular timecodes alongside
shaped right-to-left subtitle text.*

## Demo

<p align="center">
  <a href="docs/media/desktop-shell-tour.gif"><img src="docs/media/desktop-shell-tour-poster.png" alt="Running desktop shell with the checks panel open on the real line-length warning" width="900"></a>
</p>

*A 14-second silent tour of the running release build under Xvfb:
[GIF](docs/media/desktop-shell-tour.gif),
[MP4](docs/media/desktop-shell-tour.mp4),
[WebM](docs/media/desktop-shell-tour.webm). It selects an Arabic row, opens
the checks panel with its real line-length warning, opens the Local AI
translation panel, and toggles the light theme. The recording recipe and
measured file details are in [`docs/media/README.md`](docs/media/README.md);
captures of every side panel and the Arabic interface are in
[`docs/screenshots/`](docs/screenshots/README.md).*

## What it does

- **418 subtitle formats** — 394 text and 24 binary registrations, 371 writable
  and 47 read-only, covering 418 of the 429 C# identifiers in the upstream
  matrix. The 11 remaining are eight C# helper/base identifiers and three
  formats the original leaves unregistered; see [`AUDIT/FEATURE_PARITY.md`](AUDIT/FEATURE_PARITY.md).
  Every registered writer is round-trip tested, with format-inherent exceptions
  named in the test. Documented parity work in the current wave covers Adobe
  Encore auto-break/tag handling, frame-rate-aware Scenarist and Final Cut Pro
  writers, EBU-TT style chains and colour spellings, and Netflix Timed Text
  loader cleanups; remaining per-format divergences are listed in
  [`AUDIT/DEFECT_REGISTER.md`](AUDIT/DEFECT_REGISTER.md).
- **Desktop editor** — opens through native dialogs, drag-and-drop, a recent
  list or a command-line file argument; saves with the format chosen by
  extension; virtualized grid; text editor; search and replace; exact timing;
  per-row and whole-document shifts; insert, delete, split, merge, sort by
  start; bounded undo/redo; configurable shortcuts; light and dark themes;
  autosave and recovery; English and Arabic UI with RTL layout.
- **Checks** — timing and text validation with all eleven upstream character
  counters, editable thresholds, overlap/out-of-range/repeat/fast-reading
  findings that open their row, and a "Fix all" action applied as one undo step.
- **Batch conversion** — a desktop batch panel and a CLI batch mode share the
  same format registry; both refuse collisions and overwrite unless allowed.
- **Media tools** — `ffprobe`/`ffmpeg` stream info, waveform peaks, still
  frames, burned-in subtitle export, cue markers on a timeline, bounded
  keyframe cue proposals, constant-offset detection and linear drift
  measurement/correction, and a playback transport that streams decoded PCM to
  an installed `aplay`, `paplay` or `pw-play`.
- **AI workspace, local first** — OCR (Tesseract), speech recognition and
  forced alignment (whisper.cpp), synthesis (`piper`/`espeak-ng`), local
  translation (`llama-completion` with a GGUF model) and an OpenAI-compatible
  cloud adapter behind one privacy gate. Remote endpoints need explicit
  consent and cloud fallback is never automatic; the token is read at call
  time from a named environment variable or the OS credential store.
- **Arabic-first work** — Arabic-aware forced alignment (diacritics, alef
  variants, punctuation), Windows-1256 decoding, RTL desktop layout, and a
  reproducible hosted Arabic benchmark workflow. Arabic ASR quality is
  measured on 30 FLEURS `ar_eg` clips: normalized WER 44.33% with
  `ggml-base.bin` and 57.02% with `ggml-tiny.bin` (see
  [`AUDIT/ASR_BENCHMARKS.md`](AUDIT/ASR_BENCHMARKS.md) and
  [`AUDIT/ASR_ENGINE_EVALUATION.md`](AUDIT/ASR_ENGINE_EVALUATION.md)).
- **Menus and command palette** — a menu bar with File, Edit, Subtitle, Video,
  Audio, Tools, AI, View, Window and Help dropdowns and a searchable command
  palette (`Ctrl/Cmd+Shift+P`, or the palette button) driven by one command
  registry (`apps/desktop/src/commands.rs`, 66 commands in 10 categories).
  Every registry command maps to an existing shell action, with stable ids,
  state-based enabled/disabled availability (disabled entries stay visible in
  menus and are hidden from the palette), and English and Arabic labels and
  keywords from the locale catalogue.
- **Lint and spell-check** — `lint` reproduces the upstream `seconv lint`
  rules, messages, JSON report and exit codes; the `spellcheck` crate and CLI
  verb check subtitles against local name, abbreviation and word lists with an
  installed `enchant-2`, `hunspell` or `aspell` dictionary. The desktop
  spell-check panel scans the document in a background task, lists findings
  with suggestions, replaces one or all exact occurrences as one undo step,
  ignores one or all occurrences, adds a word to the user dictionary or adds a
  name, and keeps a Use always replacement list persisted as
  `<language>_UseAlways.xml` when **Remember use-always list** is on
  (session-only otherwise, with per-word undo for text and list edits). The
  CLI applies the persisted Use always list by default and accepts repeatable
  `--change-all FROM=TO` and `--no-use-always`, reporting automatic
  replacements. No dictionary data is bundled (D-110 tracks remaining
  upstream internals).
- **Signed updates** — the `updater` crate verifies a base64 Ed25519-signed
  JSON manifest over the exact payload bytes, requires HTTPS URLs, checks
  SHA-256 and exact artifact size, validates schema/version/channel/platform,
  stages the artifact next to the executable and replaces it only after
  verification, refusing package-managed paths; a manual rollback restores the
  previous file. The desktop **Update center** runs the same path and is gated
  by offline mode (on by default). No production feed or trusted key is
  embedded: you set an HTTPS manifest URL, channel and Ed25519 public-key trust
  anchor in the panel or `preferences.json`. Project-owned release signing
  tooling (`scripts/release_sign.sh`, `scripts/release_verify.sh`,
  `packaging/keys/`) can sign packages, `SHA256SUMS` and the manifest once the
  owner provisions keys; the policy is currently empty, no signed feed is
  published and no end-to-end signed-feed update has been exercised (D-019,
  D-033).
- **Command-line tool** — `formats`, `info`, `convert`, `streams`, `extract`,
  `compare`, `edit`, `repair`, `align`, `translate`, `lint`, `spellcheck`.

## Install

There is **no published release or tag yet** (tagging awaits owner
authorization, D-033 in [`AUDIT/WAVE21_BLOCKER_REGISTRY.md`](AUDIT/WAVE21_BLOCKER_REGISTRY.md)).
The `Release` workflow builds and verifies the Linux and Windows artifacts
below in the cloud in a tagless dry run, and the same builders can run locally
from a checkout:

```sh
cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
```

| Platform | Package | Build / verify |
| --- | --- | --- |
| Windows x64 | `subtitle-edit-0.1.0-windows-x64-setup.exe` (NSIS), portable zip | `scripts/build_windows_installer.ps1`, native silent install/uninstall check in `scripts/verify_windows_installer.ps1`, Wine emulator check in `scripts/verify_windows_wine.sh` |
| Linux x64 | `subtitle-edit_0.1.0_<arch>.deb`, `subtitle-edit-0.1.0-1.<arch>.rpm`, portable tar.gz | `scripts/build_linux_deb.sh`, `scripts/build_linux_rpm.sh`, `scripts/verify_linux_deb.sh`; clean `ubuntu:26.04` and `fedora:44` container installs in the workflow |

The Windows installer places both binaries, the icon and the docs under
`%ProgramFiles%\ZeidexSoft\Subtitle Edit`, adds Start Menu shortcuts and an
Add/Remove Programs entry, and offers optional file associations and a desktop
shortcut (off by default). The Linux packages install both binaries, a desktop
entry and hicolor icons from 16 to 512 px. Details and exact commands are in
[`packaging/README.md`](packaging/README.md). The in-app updater is for
portable, user-writable installs: it refuses package-managed paths such as
`/usr/bin` or `Program Files`. No update feed is published; release signing
tooling exists and is tested with throwaway keys, while a dry run without a
provisioned owner policy uses an ephemeral manifest key and reports packages
as `UNSIGNED`.

> **Linux glibc floor.** The Linux release binaries are built on the Ubuntu
> 26.04 runner and require glibc 2.43 or newer; older distributions (for
> example Ubuntu 24.04 or Fedora 43) cannot load them (D-120).
>
> **Unsigned builds and macOS packages.** No OS code-signing certificate is
> used (D-019): Windows SmartScreen and macOS Gatekeeper warn on first launch.
> **macOS packages (`.dmg`) are no longer built by the `Release` workflow**
> (owner decision, 2026-12-31); macOS is still compiled and tested in CI, and
> Finder double-click document opening remains unsupported — pass the file as
> a CLI argument or use **Open**. The `.rpm` is installed in a clean
> `fedora:44` container in the workflow's emulator job; no AppImage is shipped.

## Command line

```sh
# list formats, inspect a file, convert one or a whole directory
subtitle-edit-cli formats
subtitle-edit-cli info movie.srt
subtitle-edit-cli convert movie.srt --to vtt -o movie.vtt
subtitle-edit-cli convert *.srt --to "Avid STL" -o converted/

# media container tracks, embedded subtitle extraction, cue-by-cue comparison
subtitle-edit-cli streams movie.mkv
subtitle-edit-cli extract movie.mkv --track 2 -o arabic.srt
subtitle-edit-cli compare current.srt reference.srt --show differences --ignore-formatting

# casing / time shift / validation and auto-repair
subtitle-edit-cli edit movie.srt --shift-ms -500 -o shifted.srt
subtitle-edit-cli repair movie.srt --check

# local-only forced alignment and translation (installed runtime + model required)
subtitle-edit-cli align speech.wav transcript.txt --language ar -o aligned.srt
subtitle-edit-cli translate movie.srt --to ar -o translated.srt

# lint rules, JSON report and local spell-check (installed dictionary required)
subtitle-edit-cli lint movie.srt --json
subtitle-edit-cli spellcheck movie.srt --language en_US --dictionary-folder Dictionaries
subtitle-edit-cli spellcheck movie.srt --language en_US --dictionary-folder Dictionaries --change-all teh=the --no-use-always
```

`align` needs an installed `whisper-cli` and whisper model (or
`SUBTITLE_RUST_WHISPER_CLI` / `SUBTITLE_RUST_WHISPER_MODEL`); `translate`
needs an installed `llama-completion` and GGUF model. Neither runtime nor
model is bundled, and the CLI never falls back to a cloud provider. Existing
outputs are kept unless `--force` is passed; `--json` is available on
`compare`, `lint` and `spellcheck`. `spellcheck` needs an installed
`enchant-2`, `hunspell` or `aspell` (or `--spell-binary`) and does no network
I/O; a missing tool, dictionary or list is an error (exit 2), never a silent
pass. It applies `<language>_UseAlways.xml` pairs from the dictionary folder
unless `--no-use-always` is passed; `--change-all FROM=TO` adds a repeatable
session-only pair and an invalid pair exits 2.

## Build and test

Toolchain: Rust 1.100.0, edition 2024, `unsafe_code = "forbid"`. The
workspace has 29 crates plus `apps/cli` and `apps/desktop`.

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
```

On Linux the desktop needs the X11/Wayland development libraries listed in the
CI workflow; the desktop runs on X11 or Wayland, and CI launches it headless
under Xvfb. Media and OCR tests use `ffmpeg`/`ffprobe` and `tesseract` when
installed and skip loudly when absent; the `media-ocr` CI job installs them
and fails on any skip. Set `SUBTITLE_RUST_FFMPEG`, `SUBTITLE_RUST_FFPROBE`,
`SUBTITLE_RUST_TESSERACT`, `SUBTITLE_RUST_WHISPER_CLI`,
`SUBTITLE_RUST_WHISPER_MODEL` to override PATH lookups.

To open a file directly:

```sh
subtitle-edit-desktop movie.srt          # or set SUBTITLE_RUST_OPEN_FILE=movie.srt
subtitle-edit-desktop --version
subtitle-edit-desktop --help
```

## Status, limits and what is not claimed

| Area | State |
| --- | --- |
| Workspace tests, fmt, clippy, rustdoc | Pass in the local gate and in hosted CI on Ubuntu and Windows; macOS is compiled and tested in the consolidated `macos` job. |
| Desktop shell | Launches under Xvfb on Linux, loads a real subtitle fixture, and is screenshotted by CI. No window is launched on the Windows or macOS runners. |
| Audio playback | Decoded PCM is streamed to an installed player or a silent null sink; audible output is **not verified** on hosts without an audio device (D-018). |
| Local AI | OCR, ASR, forced alignment, TTS and translation adapters are implemented and tested against real tools where available; **runtimes and models are not bundled** (D-017/D-094 partially resolved), and hosted CI cannot install `whisper-cli` (that test skips loudly). |
| Cloud AI | One OpenAI-compatible adapter exists and is exercised by loopback tests; no commercial endpoint is called by CI, and paid/GPU inference is untested (D-024). |
| Accessibility | Keyboard navigation, focus ring and English/Arabic catalogues exist; the iced 0.14 shell has no AccessKit/live-region support, so screen-reader use is not supported or claimed (APP-05). |
| Installers | Linux `.deb`/`.rpm` and Windows NSIS setup/portable zip are built in the cloud and checked in the tagless release dry run, the native Windows installer test, a Wine emulator job and clean Ubuntu/Fedora container installs; macOS `.dmg` packaging is intentionally not built. Project signing tooling exists but owner keys are not provisioned, so artifacts are unsigned (D-019) and no tag or GitHub release exists (D-033). |
| Formats | 418 of 429 upstream identifiers; 47 read-only by design; format-inherent loss is named in the round-trip test. Per-format divergences are tracked in `AUDIT/DEFECT_REGISTER.md` (D-047, D-048, D-051, D-052, D-060). |
| Arabic ASR | Measured on 30 FLEURS `ar_eg` clips with the tiny and base whisper models only; larger models and other dialects are unmeasured. |
| Security | The Rust history has no known leaked secrets; an upstream C# credential remains an upstream blocker (D-015). `cargo audit` reports allowed advisories for `ttf-parser 0.25.1` and `lru 0.16.4` with no fixed upstream release (D-030, D-055). |
| Lint and spell-check | `lint` follows the upstream `seconv lint` rules and report; `spellcheck` is a local-only CLI verb and desktop panel over the `spellcheck` crate. The panel and CLI apply `UseAlways` pairs and change-all rewrites (persisted `<language>_UseAlways.xml` or session-only) and need an installed `enchant-2`/`hunspell`/`aspell` backend; no network I/O, no dictionary data bundled, and remaining upstream internals (`NoBreakAfterList`, Voikko/in-process Hunspell, UTF-16 indices) stay in D-110. |
| Updates | The `updater` crate and desktop Update center verify signed manifests and artifacts before replacing a portable binary and support manual rollback. No production trust anchor/feed ships, no signed feed has been tested end to end, and Windows/macOS code signing remains owner-gated (D-019, D-033). |

The full blocker list and evidence are in
[`AUDIT/WAVE21_BLOCKER_REGISTRY.md`](AUDIT/WAVE21_BLOCKER_REGISTRY.md),
[`AUDIT/DEFECT_REGISTER.md`](AUDIT/DEFECT_REGISTER.md) and
[`AUDIT/RELEASE_READINESS.md`](AUDIT/RELEASE_READINESS.md).

## Repository layout

- `apps/cli`, `apps/desktop` — the command-line tool and the iced desktop
  application.
- `crates/` — 29 library crates: formats and engine (`subtitle-formats`,
  `subtitle-engine`, `subtitle-timing`, `spellcheck`, `core`), media and audio
  (`audio-engine`, `video-engine`, `media-pipeline`), AI
  (`ai-orchestrator`, `asr-engine`, `ocr-engine`, `translation-engine`,
  `tts-engine`, `forced-alignment`, `diarization`, `local-providers`,
  `cloud-providers`, `model-manager`, `model-runtime`, `gpu-runtime`),
  platform and support (`application`, `database`, `security`, `settings`,
  `plugin-system`, `ui-components`, `updater`, `testing`, `test-support`).
- `assets/branding/` — icon and wordmark masters, raster exports, the
  regeneration script and [`BRAND.md`](assets/branding/BRAND.md).
- `packaging/`, `scripts/` — installer scripts and package builders.
- `docs/` — the [user guide](docs/USER_GUIDE.md) and screenshot evidence.
- `AUDIT/` — dated engineering records: current state, decisions, feature
  parity, benchmark results, defects, release readiness, and the Wave 21/Wave 22
  reports. Historical snapshots are kept as written.
- `src/` — the original C# implementation, kept as a read-only functional
  specification (not compiled or shipped).
- `fuzz/` — the separate nightly fuzz workspace.

## Documentation

- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) — desktop workflow, panels,
  shortcuts, sidecar files, localization, CLI reference, supported formats
  and troubleshooting.
- [`packaging/README.md`](packaging/README.md) — installer formats, commands
  and verification.
- [`docs/screenshots/README.md`](docs/screenshots/README.md) — how each
  screenshot was captured.
- [`docs/design/DESIGN_SYSTEM.md`](docs/design/DESIGN_SYSTEM.md) — implemented
  desktop theme tokens, button hierarchy, grid columns and contrast checks.
- [`docs/design/SKILLS_INVENTORY.md`](docs/design/SKILLS_INVENTORY.md) — the
  project-scoped design skills, their pinned commits, licences and verification.
- [`docs/engineering/UPDATE_SYSTEM.md`](docs/engineering/UPDATE_SYSTEM.md) —
  signed manifest format, verification flow, install/rollback behavior and
  release dry run.
- [`docs/engineering/INSTALLED_SKILLS.md`](docs/engineering/INSTALLED_SKILLS.md)
  — documentation and licence inspection of the installed project skills.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — local gates and where to put changes.
- [`SECURITY.md`](SECURITY.md) — private vulnerability reporting and the
  offline-by-default security model.
- [`AUDIT/CURRENT_STATE.md`](AUDIT/CURRENT_STATE.md) and
  [`AUDIT/WAVE21_FINAL_REPORT.md`](AUDIT/WAVE21_FINAL_REPORT.md) — the running
  record of gates, hosted runs, blockers and limits.
- [`AUDIT/FEATURE_PARITY.md`](AUDIT/FEATURE_PARITY.md),
  [`AUDIT/FORMAT_CAPABILITY_MATRIX.json`](AUDIT/FORMAT_CAPABILITY_MATRIX.json)
  — the format matrix.
- [`AUDIT/ENGINEERING_DECISIONS.md`](AUDIT/ENGINEERING_DECISIONS.md) — the
  decision log (D-IDs).
- [`AUDIT/FINAL_COMPLETION_REPORT.md`](AUDIT/FINAL_COMPLETION_REPORT.md) —
  the final completion mission report and its deliverables:
  [`FINAL_COMPLETION_BASELINE.md`](AUDIT/FINAL_COMPLETION_BASELINE.md),
  [`FINAL_UPSTREAM_PARITY_MATRIX.md`](AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md),
  [`FINAL_COMPETITIVE_SCORECARD.md`](AUDIT/FINAL_COMPETITIVE_SCORECARD.md),
  [`FINAL_TEST_EVIDENCE.md`](AUDIT/FINAL_TEST_EVIDENCE.md),
  [`FINAL_SECURITY_REVIEW.md`](AUDIT/FINAL_SECURITY_REVIEW.md) and
  [`FINAL_RELEASE_READINESS.md`](AUDIT/FINAL_RELEASE_READINESS.md).

## License and brand

MIT — see [`LICENSE`](LICENSE). This is an independent Rust reengineering inspired
by the upstream [Subtitle Edit](https://github.com/SubtitleEdit/subtitleedit)
project and is not an official build of it. The name and artwork are original
to this repository and imply no endorsement by the upstream authors; see
[`assets/branding/BRAND.md`](assets/branding/BRAND.md).
