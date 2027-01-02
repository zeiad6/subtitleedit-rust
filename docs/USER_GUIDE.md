# User Guide — ZeidexSoft Subtitle Edit (Rust)

A cross-platform subtitle editor with an integrated local/cloud/hybrid AI
architecture: an iced desktop shell (`subtitle-edit-desktop`) and a batch CLI
(`subtitle-edit-cli`), built from one format registry. This is an independent
Rust reengineering of the C# Subtitle Edit, not an official upstream build.

> **Status.** This tree is engineering in progress (Wave 24). The workspace
> builds, its tests pass and the shell performs real editing; the format
> catalogue covers 418 of the 429 upstream identifiers, local ASR/TTS/alignment
> and translation runtimes/models are not bundled, audible playback is
> unverified on headless hosts, and the installers are unsigned. `AUDIT/` names
> every gap; this guide describes only what exists in this tree. Wave 12 added
> the desktop batch converter and preferences fields, RTL layout wiring, a
> bounded keyframe sweep and this guide; Wave 13 adds SCC roll-up caption
> loading, AWS Transcribe JSON and CCExtractor Timed Transcript formats, CLI
> `edit`/`repair` commands and playback RGBA frame streaming. Wave 21 adds the
> CLI `align` (local whisper.cpp forced alignment) and `translate` (local
> `llama-completion` only, no cloud provider) commands, an unsigned Linux
> `.deb` build and a hosted Arabic benchmark workflow; forced alignment is
> wired into the desktop speech panel (PR #54) and local translation into the
> desktop AI panel's Local provider (PR #56), with runtime and model still
> user-supplied and unbundled. Wave 22 adds the brand icon set, unsigned
> Windows (NSIS), macOS (DMG) and Linux (`.deb`/`.rpm`) installer builders
> wired into the tagless `Release` dry run, a positional `FILE` argument plus
> `--version`/`--help` on the desktop binary, and screenshot capture in the
> desktop CI job. Wave 23 applies a shared token-based design system to the
> desktop shell and all seven side panels, gives the grid fixed columns
> (`#`, `Start`, `End`, `Dur`, `Text`) with BiDi-safe metadata, and adds
> release screenshots plus a silent demo under `docs/screenshots/` and
> `docs/media/`. Wave 24 embeds IBM Plex Sans, IBM Plex Sans Arabic and IBM
> Plex Mono in the desktop binary and rebuilds every side panel with shared
> panel headers, section headings, form labels, soft inset empty states and a
> single primary action per state; `docs/design/DESIGN_SYSTEM.md` documents
> the tokens, bundled fonts and motion constraints. The final completion
> mission adds the `spellcheck` library crate (word/name/abbreviation lists,
> duplicate detection and a local `enchant-2`/`hunspell`/`aspell` backend) and
> the CLI `lint` and `spellcheck` commands. The current mission adds a menu bar
> with ten dropdown menus (File, Edit, Subtitle, Video, Audio, Tools, AI, View,
> Window, Help; 66 commands) and a searchable command palette driven by one
> command registry, a desktop spell-check panel (background scan, one/all
> replacement, ignore/ignore all, add word/name, UseAlways list persistence and
> per-word undo), and a signed-update system: the
> `updater` crate (Ed25519 manifest signature, SHA-256 and size checks, staged
> replacement, manual rollback) and a desktop **Update center** panel. No
> update feed or trust anchor is embedded; you provide an HTTPS manifest URL
> and Ed25519 public key in the panel, and offline mode (on by default) blocks
> updates. The 2026-12-31 follow-up adds project-owned release signing tooling
> (OpenPGP packages/`SHA256SUMS` plus Ed25519 manifest, keys owner-held), cloud
> emulator tests (Wine for the Windows archive/installer and clean pinned
> Ubuntu/Fedora containers for `.deb`/`.rpm`), and stops building macOS
> packages in the `Release` workflow; macOS still compiles and tests in CI.
> The 2027-01-02 updater wave adds streaming cancellable download with
> pause/resume and bounded memory, a single-install generation state machine,
> transactional install with health probe, journal, rollback and retry window,
> package-manager detection with handoff guidance, TUF-style root/online trust
> with cross-signed rotation/revocation and a signed-feed E2E suite; production
> trust keys, feed activation and OS signing certificates remain owner-gated
> (`docs/engineering/OWNER_ACTIONS.md`).

## Requirements

- **Rust 1.100.0**, pinned by `rust-toolchain.toml`; the workspace is edition
  2024. `cargo build --workspace --locked` is the supported build.
- **Linux desktop libraries** (winit's X11/Wayland backends), exactly what CI
  installs:

  ```sh
  sudo apt-get install --no-install-recommends -y \
    libxkbcommon-dev libxkbcommon-x11-dev \
    libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
    fontconfig fonts-dejavu-core
  ```

  The desktop shell embeds IBM Plex Sans, IBM Plex Sans Arabic and IBM Plex
  Mono (`assets/fonts/`, SIL OFL 1.1) for its interface and Arabic text; the
  font packages stay in the CI install list for system fallback glyphs.
- **Optional external tools** — the app never bundles a codec or model:
  `ffmpeg` + `ffprobe` (waveform, still frame, sync/drift analysis, burn-in,
  media tests), `tesseract` plus its language data (OCR). Every test that needs
  one of them prints a skip and passes when the tool is absent, so the suite
  runs green without them. `SUBTITLE_RUST_FFMPEG`, `SUBTITLE_RUST_FFPROBE` and
  `SUBTITLE_RUST_TESSERACT` override the PATH lookup — the named binary runs
  with the application's privileges, so point them only at trusted tools.

## Build and run

```sh
cargo build --workspace --locked
cargo test  --workspace --locked

cargo run -p subtitle-edit-desktop              # the editor
cargo run -p subtitle-edit-cli -- --help        # the CLI
```

The desktop opens an empty editor, or a file named at launch as a positional
argument (what a file association or launcher passes) or through
`SUBTITLE_RUST_OPEN_FILE`. `--version` and `--help` print and exit without
opening a window:

```sh
cargo run -p subtitle-edit-desktop -- fixture.srt
SUBTITLE_RUST_OPEN_FILE=fixture.srt cargo run -p subtitle-edit-desktop
cargo run -p subtitle-edit-desktop -- --version
```

Package and binary names are the ones in `Cargo.toml`: `subtitle-edit-cli` and
`subtitle-edit-desktop`, each with a `[[bin]]` of the same name.

## Desktop workflow

### Opening a file

- **Menu → Open** uses a native file dialog (filtered to every extension the
  registry answers for), or **drag and drop** onto the window, or the
  **recent-files strip** under the menu bar, or a positional `FILE` argument at
  launch, or the `SUBTITLE_RUST_OPEN_FILE` variable above.
- A dropped path is classified by extension: `png jpg jpeg tif tiff bmp webp`
  go to the OCR panel; `mp4 m4v mkv mov webm avi wmv flv m4a mp3 wav flac ogg
  opus aac` go to the media panel; **everything else is opened as a
  subtitle**, with the format detected from the content, so an unknown
  subtitle extension is still tried rather than ignored.

### The window

| Area | Contents |
|---|---|
| Menu bar | Ten dropdown menus driven by `apps/desktop/src/commands.rs` (66 commands in 10 categories): **File** (New, Open, Save, Save as, Burn subtitles, Restore draft, Discard draft), **Edit** (Undo, Redo, Insert, Delete, Split, Merge, Sort by start, Find next, Replace, Replace all), **Subtitle** (Apply timing, Shift all earlier by 1 second, Shift all later by 1 second, Run spell check), **Video** (Play / pause, Stop playback, Preview at playhead, Preview selected cue, Sweep keyframes, Accept sweep proposals, Dismiss sweep proposals, Read cues from video (OCR)), **Audio** (Transcribe speech, Cancel transcription, Align subtitles to speech, Cancel alignment, Synthesize speech, Cancel speech synthesis, Detect sync offset, Cancel sync detection, Apply sync offset, Detect timing drift, Cancel drift detection, Apply drift correction), **Tools** (Issues panel, Fix all, Open media…, Open speech audio…, Open OCR image…), **AI** (Translate document, Translate selected cue, Cancel translation), **View** (Toggle theme, Media panel, OCR panel, AI panel, AI workspace, Speech panel, Batch panel, Preferences, Spell check, Update center), **Window** (Close active panel, Focus next control, Focus previous control), **Help** (Command palette, Focus cue editor, Keyboard shortcuts, Check for updates). Commands that cannot run in the current state are shown disabled in menus and omitted from palette results; configurable shortcuts are shown beside entries. Next to the menus: **Command palette** button, an amber update badge when an offer is available, and the light/dark theme toggle. |
| Toolbar | paragraph-count pill, active-format pill, undo/redo history label, and toggle buttons for Checks, Media, OCR, AI, Workspace, Speech, Batch and Preferences. The Spell check and Update center panels open from the **View** menu, the **Command palette** or the update badge. |
| Search bar | find field, replace field, **Find next**, **Replace**, **Replace all**. |
| Grid | one row per cue with fixed columns `#`, `Start`, `End`, `Dur` and `Text`; the text cell shows `⏎` for line breaks and shapes Arabic right-to-left while timecodes stay left-to-right. Virtualized, so 10,000 rows cost only the rows on screen. Click a row to select it. |
| Editor panel | selected-row label, character count, the text field, and the timing row. |
| Status bar | the last status message and whether the document is saved or unsaved. |
| Side panels | Media, OCR, AI, Workspace, Speech, Batch and Preferences — one at a time, to the right of the editor at 380 px; the Checks panel opens across the bottom. |

### Editing and timing

- Insert, delete, split and merge act on the selected row; undo/redo is
  bounded at **256 steps** and whole operations (fix-all, burn, translation,
  shift) apply as one step.
- Timing fields accept `hh:mm:ss,fff`, `hh:mm:ss.fff`, `mm:ss.fff` or a plain
  number of milliseconds (`1500` = 1.5 s); the Arabic decimal separator `٫`
  is accepted as `.`. Malformed, negative or out-of-range values are refused.
- **Apply timing** writes the typed start/end; `−100 ms` / `+100 ms` nudge the
  selected cue, `−100 ms all` / `+100 ms all` shift the whole document. Each
  is one undo step.

### Timing and text checks

The checks panel lists findings — overlaps, out-of-range durations, long or
too many lines, empty cues, repeated text, fast reading speeds — capped at 12
rows on screen plus a "… and more" line. Clicking a finding selects its row;
**Fix all** repairs what it can in one undo step and reports what stayed
unfixed. Defaults (all editable in Preferences):

| Rule | Default |
|---|---|
| Reading speed | 25 characters per second |
| Line length | 43 characters |
| Lines per cue | 2 |
| Cue duration | 1 000 – 8 000 ms |
| Minimum gap between cues | 24 ms |

Eleven character-counting strategies are selectable (all characters, no
spaces, CJK weighting, combining marks, no punctuation, Arabic diacritics
ignored, and the CPS-only variants); an ASSA/SSA brace comment is ignored only
in that format.

### Saving

Save / Save as writes the format chosen by the extension, through the same
registry the CLI uses; `ssa` and `dfxp` are accepted as aliases for the ASSA
and TTML writers.

## Side panels

- **Media** — open or drop a video/audio file; reads the first video stream
  through `ffprobe`, decodes a peak waveform through `ffmpeg`, extracts a
  still frame at the seek position or the selected cue, and draws cue starts
  on a canvas timeline. It lists the container's tracks and can extract an
  embedded subtitle track as text (a bitmap track is refused with the OCR
  reason). *Detect sync offset* compares cue times with decoded speech and
  suggests one constant shift between −30 s and +30 s; *Shift all cues*
  applies it as one undo step. *Measure drift* suggests a linear correction
  only when it clearly beats the constant shift; *Correct drift* applies it in
  one undo step. At most 5 000 cues are compared; drift needs two cues and
  five seconds of cue time in each half. Both are aids, not word-level
  alignment. A running analysis can be cancelled, and a new document or media
  file cancels it. A **Sweep keyframes** action proposes cue starts from the
  listed keyframe positions (bounded at 500 proposals, with an optional window
  and minimum separation); accepting inserts empty-text cues as one undo step,
  dismissing discards them, a sweep from media that is no longer open is
  refused, and no frame is extracted during the sweep. **Burn subtitles**
  writes a new video through ffmpeg's `subtitles` filter — the source is never
  replaced.
- **Batch converter** — queue one or more subtitle files, choose an output
  directory, and either keep each file's format or name one target format.
  Missing inputs, a non-directory output, unknown target formats, an input
  with no extension and two inputs that would write the same output are
  refused before anything is written. Existing outputs are skipped unless
  *Overwrite* is enabled, an input is never converted onto itself, every write
  is atomic (temporary file then rename), and the run reports one outcome per
  file plus a total. The output directory, target and overwrite choice persist
  in `preferences.json`.
- **OCR** — choose an image, set a Tesseract language, run inference as a
  background task, review the text, then insert one cue per line at an entered
  start and duration, or replace the selected cue (capped at 500 lines of
  2 000 characters). With a video loaded, *Read cues from video* samples the
  picture at the midpoint of up to 500 eligible cues and replaces their text
  only (capped at 500 cues of 4 000 characters), leaving timing alone;
  text you edit while it runs is kept. Languages must already be installed —
  no model is downloaded and no image leaves the machine.
- **AI / translation** — the panel's provider picker chooses Cloud endpoint
  or Local `llama-completion`. The cloud path is an OpenAI-compatible
  endpoint behind the privacy gate: translate the whole document or the
  selected cue. A loopback endpoint runs under *Local Only*; a remote
  endpoint needs the panel's explicit consent checkbox. A cloud run is capped
  at 200 non-empty cues of 20 000 characters; the local provider runs an
  installed `llama-completion` with a local GGUF model (paths saved in
  preferences or resolved from `SUBTITLE_RUST_LLAMA_COMPLETION`, `PATH` and
  `SUBTITLE_RUST_LLAMA_MODEL`), needs no endpoint, consent or disclosure,
  caps each cue at 4096 bytes, and never falls back to cloud. Either run
  applies as one undo step only after every cue succeeds, never overwrites
  text edited while it ran, and can be cancelled independently. The panel
  stores the *name* of the environment variable holding the token (default
  `SUBTITLE_RUST_AI_API_KEY`), or keeps the token in the OS credential store;
  only the name/reference is written to `preferences.json`, never the value.
  Runtime and model are not bundled. Offline mode is on by default.
- **Spell check** — set a language (default `en_US`), a dictionary folder, an
  optional spell-backend binary (empty probes installed `enchant-2`,
  `hunspell` or `aspell` through the `spellcheck` crate) and the **Remember
  use-always list** toggle (on by default). **Scan document** runs in a
  background task over the current cue texts; results list each flagged word
  with its paragraph and suggestions, or a clean message. For a finding you
  can apply a suggestion, change all exact occurrences of the word in the
  document (one undo step; the rewrite is also recorded as a UseAlways pair),
  ignore the finding, **Ignore all** occurrences of the word, add the word to
  the user dictionary, or **Add to names**. The **Use always** section lists
  pairs for the current language, adds a pair with **Add pair**, removes one
  with **Remove**, and refuses an empty or equal pair. With **Remember
  use-always list** on and a dictionary folder and language set, pairs are
  written to `<language>_UseAlways.xml`; with it off, pairs stay session only.
  **Undo** reverses the last spell action (text edits, finding, ignored word
  and any disk or session list change); a new scan clears the spell undo
  history. Editing the document after a scan marks the results stale, and a
  second scan cannot start while one is running. No dictionary data is
  bundled and no network request is made. **Browse…** pickers fill the folder
  and binary fields (the chosen values are saved with the rest of
  preferences).
- **Update center** — shows the current version, channel, manifest URL,
  Ed25519 trust anchor, status, an offer card (version, notes, artifact size,
  SHA-256, rollback), a session history of checks and installs, **Check for
  updates**, **Download and install**, **Roll back**, and **Remind later**.
  Checks require an HTTPS manifest URL and a valid base64 Ed25519 public key
  and are refused while offline mode is on or another update task runs. The
  `updater` crate verifies the signature over the exact manifest bytes, checks
  schema/version/channel/platform and any `min_supported_version` floor,
  requires HTTPS artifact URLs, verifies the artifact's SHA-256 and exact
  size, then stages and replaces the executable; package-managed locations
  such as `/usr/bin` are refused. A client older than the manifest's declared
  minimum version is not offered a direct update and is told to install the
  latest release manually. When a verified manifest marks a release
  **mandatory**, the update center explains that it cannot be postponed and
  omits **Remind later**; a normal offer can still be dismissed for the
  session. **Roll back** restores the previous executable saved during
  install. No production feed or key is embedded and no signed feed has been
  exercised end to end (D-019, D-033). See
  [`docs/engineering/UPDATE_SYSTEM.md`](engineering/UPDATE_SYSTEM.md).

## Preferences, settings and files on disk

The preferences panel edits theme, UI language, autosave interval, the
validation thresholds above, the counting strategy, every shortcut and the
batch defaults (output directory, target format and overwrite), then saves or
resets the whole panel in one validated write. An invalid value is reported in
the panel, not written. The Update center and Spell check panels keep their
own fields (update manifest URL, channel and trust anchor; spell language,
dictionary folder, backend binary and remember-use-always toggle) and persist
them through the same preferences file when their settings are saved.

The per-user configuration directory (a JSON sidecar each) is:

| Platform | Directory |
|---|---|
| Linux/other | `$XDG_CONFIG_HOME/subtitle-edit-rust`, else `~/.config/subtitle-edit-rust` |
| Windows | `%APPDATA%\ZeidexSoft\Subtitle Edit Rust` |
| macOS | `~/Library/Application Support/ZeidexSoft/Subtitle Edit Rust` |
| override | `SUBTITLE_RUST_CONFIG_DIR=<dir>` |

| File/directory | Purpose |
|---|---|
| `preferences.json` | theme, language, autosave seconds, validation rules, shortcuts, batch output directory/target/overwrite, AI endpoint/model/token-variable/language-pair/consent, update manifest URL/channel/Ed25519 trust anchor, spell language/dictionary folder/backend binary/remember-use-always |
| `recent.json` | the recent-files list, bounded to 10 entries (the strip shows up to 6) |
| `recovery/` | autosave snapshots, one payload in the document's own format plus a JSON sidecar with the original path and format |

A missing or corrupt sidecar yields defaults instead of an error; a corrupt
list must never stop the editor from opening.

## Autosave and recovery

The UI ticks every 5 seconds and, while the document is dirty, writes a
snapshot once the configured autosave interval has elapsed (default 60 s,
bounded 10–3600 s). The snapshot uses the same writer a save uses, so styles,
timings and binary fields survive. A snapshot is deleted when its document is
saved, reopened from disk or explicitly discarded; **Restore draft** in the
File row loads the newest one, **Discard drafts** removes them. The recovery
directory is **not encrypted** — it has the same permissions and the same
trust boundary as your subtitle files. A failure is reported in the status bar
and never blocks editing or saving.

## Localization and RTL

The shell resolves every user-visible string through an English/Arabic
catalogue; the language picker in Preferences (`en` / `ar`) switches it and is
persisted immediately. Arabic plural forms follow CLDR rules. The RTL layout
helpers live in `crates/ui-components/src/rtl.rs` (`logical_index_at`,
`aligns_right`, `row_order`, `TextDirection`, and `is_dismiss_key` for the
bare-Escape panel dismiss); the desktop shell follows the persisted language
direction for window and row ordering and control alignment, while the
English layout is unchanged. Both catalogues carry 895 message IDs. No
keyboard-only accessibility audit has been run yet (roadmap P2.3).

## Keyboard shortcuts

Defaults (`Cmd` is `Ctrl` on Windows/Linux and `⌘` on macOS). All ten are
rebindable in Preferences:

| Action | Default |
|---|---|
| New document | `Cmd/Ctrl+N` |
| Open | `Cmd/Ctrl+O` |
| Save | `Cmd/Ctrl+S` |
| Save as | `Cmd/Ctrl+Shift+S` |
| Undo | `Cmd/Ctrl+Z` |
| Redo | `Cmd/Ctrl+Shift+Z` (plain `Cmd/Ctrl+Y` is always accepted as a second redo) |
| Find next | `Cmd/Ctrl+F` |
| Batch converter | `Cmd/Ctrl+B` |
| Preferences | `Alt+P` |
| Close panel | `Cmd/Ctrl+W` (a bare `Escape` always closes the topmost panel) |

A binding is one ASCII letter or digit plus `Cmd`/`Ctrl`, `Shift` and `Alt`;
function keys, key names and multi-key chords are not supported, a binding must
include the command or alt modifier, and two actions may not share a binding.
Anything else is not documented in this build.

Fixed (not rebindable) navigation keys:

| Context | Keys |
|---|---|
| Anywhere | `Cmd/Ctrl+Shift+P` toggles the command palette |
| Command palette | Type to filter by label, command id or keywords (English and Arabic); `Arrow Up`/`Arrow Down` move the selection; `Enter` runs it; `Escape` closes |
| Open menu dropdown | `Escape` or clicking elsewhere closes it; choosing an entry runs it |
| Dialogs | `Escape` closes the topmost panel |

## Command-line interface

```sh
cargo run -p subtitle-edit-cli -- formats
cargo run -p subtitle-edit-cli -- info movie.srt
cargo run -p subtitle-edit-cli -- convert movie.srt --to vtt -o movie.vtt
cargo run -p subtitle-edit-cli -- convert *.srt --to "Avid STL" -o converted/
cargo run -p subtitle-edit-cli -- streams movie.mkv
cargo run -p subtitle-edit-cli -- extract movie.mkv --track 2 -o arabic.srt
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt --show differences --ignore-formatting
cargo run -p subtitle-edit-cli -- compare current.srt reference.srt --json
cargo run -p subtitle-edit-cli -- edit movie.srt --casing upper -o upper.srt
cargo run -p subtitle-edit-cli -- repair movie.srt --check
cargo run -p subtitle-edit-cli -- align speech.wav transcript.txt --language ar -o aligned.srt
cargo run -p subtitle-edit-cli -- translate movie.srt --to ar -o translated.srt
cargo run -p subtitle-edit-cli -- lint movie.srt --json
cargo run -p subtitle-edit-cli -- spellcheck movie.srt --language en_US --dictionary-folder Dictionaries
```

| Command | Arguments and flags |
|---|---|
| `formats` | none — lists every registered text reader and binary reader, with the totals |
| `info` | `FILE...` — format, cue count and comments, first/last time, span, encoding (`binary` for binary formats) |
| `streams` | `FILE...` — the tracks a media container holds, with resolution and channel count |
| `extract` | `FILE --track INDEX` required; `-o/--output PATH` optional, defaulting to `<stem>.track<INDEX>.srt` |
| `compare` | `LEFT RIGHT`; `--ignore-whitespace`, `--ignore-formatting`, `--ignore-numbering`, `--ignore-time-ms MS` (default `0`), `--show all\|differences\|text` (default `all`), `--letters` (count changed words letter by letter), `--json` |
| `convert` | `FILE...` required; `--to FORMAT` required (writer name such as `"SubRip"`, or an extension — the name wins for shared `.sub`/`.txt`/`.stl`); `-o/--output PATH` required (a file for one input, a directory for a batch); `--force` to replace an existing output; `--encoding NAME` (`utf-8`, `utf-8-bom`, `utf-8-no-bom`, `source`, integer code page or `encoding_rs` label; exact `WebVTT` forces UTF-8 BOM, exact `iTunes Timed Text` forces UTF-8 without BOM and `.rtf` output is ASCII regardless); `--input-encoding-fallback NAME` for non-UTF-8 input without a BOM (ignored when `--encoding` is set); `--settings PATH` loads a `seconv` JSON settings file (unknown keys print a warning); `--profile NAME` overlays a `profiles.<name>` body from `--settings` and requires it. Colon forms such as `--settings:cfg.json` and `--encoding:utf-8-no-bom` are accepted too; timing/cleanup transforms `--offset OFFSET`, `--fps FPS` + `--target-fps FPS`, `--change-speed PERCENT`, `--adjust-duration MS`, `--delete-first COUNT`, `--delete-last COUNT`, `--delete-contains TEXT`, `--renumber START` (order and details below) |
| `edit` | `FILE` required; at least one of `--casing normal\|upper\|lower\|title` or `--shift-ms MS` (negative moves cues earlier, positive later); `-o/--output PATH` optional (defaults to editing in place); `--to FORMAT`; `--force` to replace an existing output. Exit codes: 0 written, 2 nothing written |
| `repair` | `FILE` required; `-o/--output PATH` optional (defaults to repairing in place); `--to FORMAT`; `--force` to replace an existing output; `--check` reports findings and would-be repairs without writing. Exit codes: 0 done (or `--check` clean), 1 `--check` found findings, 2 nothing written |
| `align` | `AUDIO TRANSCRIPT` required; `--language LANG` required (BCP-47, e.g. `en`, `ar`); `-o/--output PATH` optional (defaults to `<audio stem>.aligned.srt` beside the audio); `--to FORMAT` writer (default `srt`); `--whisper-cli PATH` and `--whisper-model PATH` must be given together or neither (neither uses `SUBTITLE_RUST_WHISPER_CLI`, `SUBTITLE_RUST_WHISPER_MODEL` and `PATH`); `--force` replaces an existing output. A blank transcript is refused before running or writing. Exit codes: 0 written, 2 nothing written |
| `translate` | `FILE` required; `--to LANG` required (target BCP-47, e.g. `ar`, `ar-EG`, `en`); `-o/--output PATH` optional (defaults to translating in place); `--format FORMAT` requires `--output` (defaults to the detected input format); `--llama-completion PATH` overrides `SUBTITLE_RUST_LLAMA_COMPLETION` and `PATH`; `--llama-model PATH` overrides `SUBTITLE_RUST_LLAMA_MODEL`; `--force` replaces an existing output other than the input. Local only: the CLI configures no cloud provider, so a missing local runtime/model is an error. Exit codes: 0 written, 2 nothing written |
| `lint` | `PATTERN...` files or glob patterns (`*`/`?` expanded per directory, case-insensitive de-duplication); `--json` prints the report as JSON (`totalFiles`, `cleanFiles`, `totalIssues`, `files[{path, issueCount, issues[{type, paragraphNumber, message}]}]`); `--settings PATH` overrides the thresholds from `general.*` keys (`subtitleLineMaximumLength`, `maxNumberOfLines`, `subtitleMinimumDisplayMilliseconds`, `subtitleMaximumDisplayMilliseconds`, `minimumMillisecondsBetweenLines`) and warns on unknown keys. Rules and messages mirror upstream `seconv lint`: empty text, more than two lines, lines over 43 characters after HTML removal (UTF-16 length), unbalanced `<i>`/`<b>`, display duration outside 1000–8000 ms, overlaps and gaps under 24 ms. Exit codes: 0 all clean, 1 issues or a load error, 2 usage error |
| `spellcheck` | `PATTERN...` files or glob patterns; `--language CODE` required (dictionary code such as `en_US`); `--dictionary-folder DIR` loads `<code>_se.xml`, name, abbreviation and user lists from there and `<code>_UseAlways.xml` pairs by default; `--spell-binary PATH` selects `enchant-2`, `hunspell` or `aspell` (defaults to a `PATH` lookup); `--treat-in-apostrophe-as-ing`; `--change-all FROM=TO` repeatable session-only change-all pair (invalid pair exits 2 with `expected FROM=TO`); `--no-use-always` ignores the persisted UseAlways list; `--json` prints `{totalFiles, cleanFiles, totalIssues, totalReplacements, files[{path, issueCount, replacements, issues[{paragraphNumber, word, index, suggestions}]}]}`. Local only: the tool talks to the local dictionary over the ispell pipe protocol and performs no network I/O. Exit codes: 0 clean, 1 misspellings found, 2 error (missing tool, dictionary or list, invalid `--change-all` pair, or no matched files) |

Batch conversion plans the whole run first: with several inputs the output
must be an existing directory, two inputs may not map to the same output path,
a single output whose extension disagrees with the writer is refused (and one
with no extension gets the writer's appended), each batch output is named
after its input stem, writes are atomic, and every file is reported with its
cue and byte counts plus a final total. Existing outputs are kept unless
`--force` is passed. Exit codes: `0` success, `1` some files failed, `2` a
usage or planning error.

`convert` applies the C# `seconv` timing and cleanup transforms in
`ApplyTransformsAndSaveAsync` order: `--offset` (milliseconds, or `:`, `,`,
`.` separated `ss:ms`, `mm:ss:ms`, `hh:mm:ss:ms` tokens; repeated leading
`+`/`-` toggle the sign), `--fps` with `--target-fps` (whole-millisecond
frame-rate conversion rounded half away from zero; without `--fps` the source
is `general.currentFrameRate` from `--settings`/`--profile`, else 23.976),
`--change-speed PERCENT` (scales times by `100/PERCENT`; must be greater than
0), `--adjust-duration MS` (adds milliseconds to each cue end while keeping
the 100 ms minimum, the gap to the next cue and the maximum display time from
`general.*`, defaults 1000/8000/24 ms), `--delete-first COUNT`, `--delete-last
COUNT`, `--delete-contains TEXT` (case-sensitive substring), and finally
`--renumber START` (the deletions renumber survivors from 1, so `--renumber`
is applied last). Colon forms (`--offset:00:00:01:500`, `--change-speed:125`)
and hyphen-leading values work. Invalid values exit `2` before planning or
writing, so existing outputs are untouched. Documented differences from C#:
`--fps` must be paired with `--target-fps`, and non-finite/non-positive frame
rates or speeds are rejected instead of silently ignored.

`align` and `translate` execute local models only. `align` calls an installed
`whisper-cli` with the given GGML/GGUF model, keeps the transcript's wording
and takes only timings from whisper.cpp; a blank transcript, low-confidence
recognition or a run that measures no words is refused and writes nothing.
`translate` calls an installed `llama-completion` with a local GGUF model one
cue at a time, keeps blank cues and timings, and never falls back to a cloud
provider from the CLI; runtime and model are not bundled, and no paid
inference is used. Both commands exit `2` without writing on errors.

`lint` follows the upstream `seconv lint` defaults (43 characters, 2 lines,
1000–8000 ms, 24 ms gap) and does not write files; `--settings PATH` loads a
`seconv` JSON settings file (comments and trailing commas accepted, keys
matched case-insensitively) and overrides those thresholds from `general.*`,
warning on unknown keys with their dotted paths. `convert --settings PATH`
loads the same file; `--profile NAME` overlays `profiles.<name>` and requires
`--settings`. `spellcheck` uses the `spellcheck` crate
with the same local-only rule as `align`/`translate`: no dictionary data is
bundled, a missing backend, list or matched file is exit `2`. The CLI applies
persisted `<language>_UseAlways.xml` pairs and any `--change-all FROM=TO`
session pairs during the scan, reports the resulting automatic `replacements`
(both per file and as `totalReplacements` in JSON, plus text lines when
nonzero), and lists remaining misspellings; duplicate word/line helpers exist
in the crate but are not wired into the command. The desktop **Spell check**
panel is a separate UI over the same crate and adds suggestions, one/all
replacement, ignore/ignore all, user-dictionary and name add, UseAlways list
editing and per-word undo (D-108 fixed 2027-01-01; D-110 still tracks
upstream-only internals such as bundled dictionaries, `NoBreakAfterList` and
UTF-16 indices).

## Supported formats

| Registrations | Text | Binary | Writable | Read-only |
|---|---|---|---|---|
| **418** | **394** | **24** | **371** | **47** |

These are the exact counts in `AUDIT/FORMAT_CAPABILITY_MATRIX.json`
(`counts`: `total 418, text 394, binary 24, writable 371, read_only 47`),
covering 418 distinct of the 429 C# identifiers (11 remain: 8 C# helper/base
identifiers and 3 formats C# itself leaves unregistered, so no registered C#
format remains; every matrix row has a unique identifier). Wave 12 added 56 registrations in 21 modules, including
DVD Studio Pro, Swift text, CapMaker/Captionate, Edius markers, Cheetah, NCI,
F4, Rhozet Harmonic, EZTitles, D-Cinema, Cavena 890, LRC variants, SoftNi,
TMPGEnc VME, SMPTE-TT 2052 and legacy RTF. Wave 13 added AWS Transcribe
(`.json`) and CCExtractor Timed Transcript (`.ttxt`). Wave 14/15 added 167
registrations in 21 modules (JSON family, heavy formats, XML metadata and
image formats, `Unknown 1`–`36`, transcripts, line-oriented text formats and
packs A/B/C/E2); pack D was rejected. Wave 16 added E3b (`IaiSub`, `OpenDVT`,
`Oresme Docx document`), U2 (`Unknown 48`–`58`), U6 (`Unknown 93`–`99`/`101`),
U5 (`Unknown 81`/`83`–`92`), `SamiYouTube`, M2 (`Grid 608`, `InqScribe
1.1`, `nVivo transcript`, `Otter AI transcription`, `PE2`, `Smart Titler`,
`TED Caption 2.0`, `TSB4`, `Titra`, `Wincaps W32` and `Zero G`), U3
(`Unknown 59`–`69`), U4 (`Unknown 70`–`80`) and Belle Nuit Subtitler
(`.stp`). Wave 17 added named formats A (`ABC iView`, `Adobe After Effects
ft-MarkerExporter`, `Cappella`, `Caption Assistant` and the read-only
`Caption Inc`), named batch B (`GPAC TTXT`, `DOST`, `Drtic`, `EEG 708`,
`Footage` and `FTE`), the read-only binary CANVASs SSTG1 (`.sdb`), the
read-only `Blu-ray TextST` reader (`.m2ts`), Unknown 37–47 (11 writable
text formats), the read-only `ARIB` B-36/B24 reader and Unknown 103–108
(6 writable text formats). The
full per-format list —
extension, reader/writer status, priority — lives in that matrix and in
`AUDIT/FEATURE_PARITY.md`, not here. Every registered writer is round-trip
tested: write then read must keep its cues; format-inherent exceptions are
named in `crates/testing/tests/registry_round_trip.rs`.

Format-parity work dated 2027-01-01 narrows four upstream gaps without
claiming byte-for-byte parity: Adobe Encore `LineTabNewLine` rebalances cues
with three or more lines through the C# auto-break defaults (43/33) and all six
Encore writers strip tags with `RemoveHtmlTags(text, true)` semantics;
Scenarist, Final Cut Pro xmeml/FCPXML and Adobe Encore accept a per-instance
frame rate (`new_with_frame_rate`, default 23.976) while no project-wide
frame-rate setting exists; EBU-TT resolves bounded `<style>` chains (depth 3)
and normalizes `#RGB`/named colours to `#rrggbb`; Netflix Timed Text trims
cues, collapses blank lines, drops the default `{\an2}` and applies the C#
alignment-strip guard. Remaining per-format approximations (Adobe Encore short
cue split heuristics, the partial EBU-TT profile, the Netflix TTML subset and
the documented EBU STL corners in D-047) are listed in
`AUDIT/DEFECT_REGISTER.md` and each module's documentation.

## Troubleshooting and known limitations

| Symptom / question | What the docs say |
|---|---|
| The desktop will not start on Linux | Install the X11/Wayland development packages and fonts listed under Requirements; winit's X11 backend needs `libxkbcommon-x11` at run time, not just the `-dev` package. |
| No sound during playback | The desktop play/pause/stop/seek transport drives the media playback engine with a discovered `aplay`, `paplay` or `pw-play` process sink and falls back to a silent null sink when none is installed. Audible output on real hardware is not verified in CI (the hosted and development hosts are headless).
| I want to convert a folder of files on the desktop | Use the desktop **Batch** screen (toolbar button or `Cmd/Ctrl+B`, or **View → Batch converter**): add files, set an output directory and optional target format, then run; the output directory, target and overwrite choice are saved in `preferences.json`. The CLI's `convert` command accepts several inputs and an output directory as well. |
| Translation does nothing | Live provider validation is **blocked** on an API key, and no commercial endpoint is exercised by CI; only the OpenAI-compatible adapter exists for cloud endpoints. Local translation runs from the CLI `translate` command and from the desktop AI panel's Local `llama-completion` provider (with a local GGUF model; no endpoint, consent or disclosure; no cloud fallback; 4096 bytes per cue; background task with independent cancel; CLI translates in place by default) — a real CLI smoke with Qwen2.5-1.5B-Instruct Q4_K_M passed. Runtime and model are not bundled, so a missing `llama-completion` or GGUF is an explicit error; the desktop AI panel's Cloud provider still calls only its configured endpoint. |
| ASR / TTS / forced alignment / word timings | TTS runs locally through a discovered `piper` or `espeak-ng`; the English and Arabic WAV test passes with `espeak-ng 1.52.0` locally and in hosted CI (`media-ocr` installs it), while `piper` is unverified. The ASR adapter matches real `whisper-cli` v1.9.6 (sidecar name, word-split flags and `transcription[]` offsets) and an env-gated integration test passes locally with a model; it skips loudly in hosted CI because `whisper-cli` is not installable there. Arabic ASR quality is measured on 30 FLEURS `ar_eg` clips through the adapter with `ggml-base.bin` (normalized WER 44.33%) and `ggml-tiny.bin` (57.02%); these two smallest whisper models are well behind the CrispASR baselines on the same subset (best 14.12%), so expect to bring a stronger model. Word-level forced alignment runs from the CLI `align` command and the desktop speech panel with an installed `whisper-cli` and model (language-aware with Arabic normalization, a real `whisper-cli` v1.9.6 Arabic integration test and a hosted Arabic benchmark workflow; a local smoke aligned an Arabic transcript with `ggml-base.bin`); the desktop panel reuses the ASR audio/model/language fields and previews aligned cues before inserting or replacing as one undo step. Runtime and model are not bundled; larger-model measurements and models shipped with the app remain absent or unmeasured (roadmap Phase 5). |
| A `.stl`, `.dvbttx` or other read-only file | The matrix and `crates/testing/tests/registry_round_trip.rs` list all 47 registrations that are read-only by design — formats whose C# writer refuses or omits the data, or which are load-only (for example Adobe Premiere PrProj Xml, Final Cut Pro Image, ELRStudio Closed Caption, HBO GO, the JSON type-only loads, `spt`/`sptx`, NCI Caption, EZTitles binary, TED Caption 2.0, TSB4 and Wincaps W32). Those readers load the data; saving them is refused so a file that looks right and holds no cues cannot replace the source. |
| Windows/macOS behaves differently | Both targets compile and test in CI. The `Release` workflow additionally runs a native Windows silent install/uninstall test and a cloud Wine emulator test of the Windows portable archive and installer. macOS packages are intentionally not built by the release workflow; no GUI window is launched on Windows or macOS runners, so window behaviour there is unmeasured (roadmap P1.4). |
| Installers | Nothing is tagged or published yet (D-033). The `Release` workflow builds and validates artifacts in a tagless dry run: a Windows x64 NSIS setup (optional file associations and desktop shortcut, off by default) and portable zip, Linux `.deb` and `.rpm` packages carrying hicolor icons 16–512 px, and a portable tar.gz. Cloud emulator jobs check the Windows artifacts under Wine (portable and installer, shortcuts/registry/uninstall) and install the `.deb` in a clean `ubuntu:26.04` container and the `.rpm` in a clean `fedora:44` container. macOS `.dmg` packaging is intentionally not built (owner decision 2026-12-31); macOS Finder double-click document opening remains unsupported — pass the file as a CLI argument or use **Open**. Linux binaries built on the Ubuntu 26.04 runner require glibc 2.43 or newer (D-120). Project release-signing tooling exists for packages, `SHA256SUMS` and the manifest, but owner keys are not provisioned, so dry-run artifacts are `UNSIGNED`; OS code signing/notarization is unused (D-019), so SmartScreen warns; no AppImage is shipped. See [`packaging/README.md`](../packaging/README.md). |
| Recent list or preferences look empty | A missing, corrupt or oversized sidecar is treated as empty/default on purpose. |

## Security notes

- **Offline by default.** Cloud features are off unless you enable them; only
  loopback destinations are exempt without consent, and every outbound request
  is meant to go through one guarded client (see `SECURITY.md`).
- **Consent for remote AI.** A remote endpoint needs the panel's explicit
  consent checkbox; a gate denial is reported, not retried around.
- **Credentials.** The token comes from a named environment variable read at
  call time, or from the OS credential store; `preferences.json` holds the
  variable name/reference, endpoint, model, language pair and consent flag —
  never the token, and never in logs or crash output.
- **Untrusted input.** Subtitle, image and media files are untrusted input by
  design; recovery snapshots are written unencrypted in your config directory.
- **Updates.** Update checks and downloads require HTTPS, a user-supplied
  Ed25519 trust anchor and offline mode off; the manifest signature is verified
  before any artifact is downloaded, artifact bytes are verified against the
  signed SHA-256 and size before staging, and the installer refuses
  package-managed paths. A failed verification leaves the current executable in
  place. No update feed is published and no production key is embedded; see
  [`AUDIT/UPDATE_SECURITY_REVIEW.md`](../AUDIT/UPDATE_SECURITY_REVIEW.md).
- **Reporting.** Report vulnerabilities privately through GitHub's "Report a
  vulnerability" (Security Advisories), never in a public issue; see
  `SECURITY.md` for scope and the acknowledgement targets.

## Where to look next

`README.md` (feature inventory), `AUDIT/UPDATED_ROADMAP.md` (live phase
ordering), `AUDIT/FEATURE_PARITY.md` and `AUDIT/FORMAT_CAPABILITY_MATRIX.json`
(formats), `AUDIT/IMPLEMENTATION_STATUS.md` (exact limits),
`AUDIT/DEFECT_REGISTER.md` (known defects), `AUDIT/BENCHMARK_RESULTS.md`
(measured CLI runs), [`docs/design/DESIGN_SYSTEM.md`](design/DESIGN_SYSTEM.md)
(desktop tokens and panels), [`docs/screenshots/README.md`](screenshots/README.md)
and [`docs/media/README.md`](media/README.md) (real captures and demo),
`SECURITY.md` (policy), `CONTRIBUTING.md` (the local gates),
[`docs/engineering/UPDATE_SYSTEM.md`](engineering/UPDATE_SYSTEM.md) and
[`AUDIT/UPDATE_SECURITY_REVIEW.md`](../AUDIT/UPDATE_SECURITY_REVIEW.md) (update
signing and verification), and [`AUDIT/FINAL_TEST_EVIDENCE.md`](../AUDIT/FINAL_TEST_EVIDENCE.md)
(gate results for the current mission).
