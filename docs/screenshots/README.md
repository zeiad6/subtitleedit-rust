# Desktop shell — screenshot evidence

## Redesigned desktop shell — release build (captured 2026-12-31)

Every `desktop-shell-*.png` image listed in the table below (except the
historical 1,000-row capture in the last section) is an unedited PNG capture
of the release desktop binary — with the menu bar, command palette, update
center, spell-check panel, workspace and the Wave 24 bundled IBM Plex fonts —
running on the local arm64 Linux host under Xvfb (`1280×820`, 8-bit sRGB RGB
PNG). They come from `scripts/capture_desktop_screenshots.sh`, which launches
the real application with a clean `HOME`, opens a temporary copy of
[`fixture-bilingual.srt`](fixture-bilingual.srt) (eight cues, four English and
four Arabic), clicks the real controls with `xdotool`, and saves the window
with ImageMagick `import`. Nothing is composited or retouched.

```sh
cargo build --release -p subtitle-edit-desktop --locked
scripts/capture_desktop_screenshots.sh \
  target/release/subtitle-edit-desktop docs/screenshots
```

The script runs on Xvfb display `:96` and keeps its scratch files in
`/tmp/se-shots` (removed at the start and on exit). Each application session
gets its own `HOME` and `SUBTITLE_RUST_CONFIG_DIR`; only the AI and Arabic
sessions write a minimal `preferences.json`
(`{"dark": true, "ai_provider": "local"}` and
`{"dark": true, "language": "ar"}`), which is the same file the Preferences
panel writes. The animated walkthrough is documented in
[`docs/media/README.md`](../media/README.md).

| File | Bytes | SHA-256 | What the capture shows |
|---|---:|---|---|
| `desktop-shell-bilingual.png` | 105,845 | `bec5dff038ec637101f997830eb01b9b86121724ae667434f1ca356c44051825` | Default dark workspace with the top menu bar (`File`, `Edit`, `View`, `Tools`, `Help`, `Command palette`, theme toggle), toolbar, search/replace bar and grid. The Media preview side panel opens by default; the eight-cue fixture is loaded, row 1 is selected, and the status bar reads `Opened /tmp/se-shots/sample.srt`. The grid shows the structured `#`, `Start`, `End`, `Dur`, `Text` columns with BiDi-safe metadata. |
| `desktop-shell-bilingual-checks.png` | 121,511 | `1887695e099571dd77028cae73ee4d868fffcd1d304d3f71390857f1cad05774` | Same workspace with the **Timing and text checks** bottom panel open and the `Checks: 1 warning` toolbar pill active, showing the real amber finding `Warning: Cue 8 line 1 has 46 characters (maximum 43)` from the fixture plus the `1 warning` badge, `Fix all` and `Close` controls. |
| `desktop-shell-bilingual-light.png` | 105,425 | `5a3ddf3581cf46db4423f014094af9c63103308b0321f3448ab1d0b9b2a9d3ce` | Light theme with Arabic cue 2 selected. The menu-bar theme toggle reads `Dark theme`; cue numbers and timecodes stay left-to-right while the Arabic subtitle text shapes right-to-left. |
| `desktop-shell-media.png` | 105,048 | `be460818a23b4b776548b1d2e34be2baa365aeac2f49e1732911d1e45c262b88` | Dark workspace with the **Media preview** panel open on its empty state (`No media loaded. Open a video or audio file to see a still frame…`) with a single `Open media…` primary action, row 2 selected. No media file is loaded. |
| `desktop-shell-ocr.png` | 117,543 | `3d6069291b83a2faf2fc765999fc33c9fa4cf840abcac9ea51d463491bff966b` | **OCR — Tesseract** panel open with `No image selected`, the loaded-video section, and the local-only explanation. No OCR run was started. |
| `desktop-shell-workspace.png` | 116,846 | `ac2468851192d79dc8a1a523d55279cc256f7a4ea63c7e166381521bab94b2e5` | **AI workspace** panel open with `8 cue(s) in the document`, source-stage options, and the Translate/Synthesize actions. No pipeline stage was run. |
| `desktop-shell-speech.png` | 148,184 | `40d256be9aaf486c76fedca592323c476be7dbbdcd8a5c70a5e59e2d3ea4a4d6` | **Speech — whisper.cpp and local TTS** panel open with the empty transcribe/align/speak sections and the local-only note. No audio was loaded or transcribed. |
| `desktop-shell-batch.png` | 114,261 | `06fa4cc391c73519dd81a8c917d41dc19ba962305fed362aadca3f4ffdd3e9b1` | **Batch converter** panel open with an empty input list, output-folder selector, and target-format field. No conversion was run. |
| `desktop-shell-preferences.png` | 137,773 | `47ff9900a4eccb7e048154a3134c3b72000516029b92ae8d54eca376763ca872` | **Preferences** panel open showing the theme control (`Use light theme`), `en` language, 60-second autosave, timing/text check thresholds, and the shortcut list (including `Cmd+B` batch converter, `Alt+P` preferences, `Cmd+W` collapse panel). |
| `desktop-shell-menu-view.png` | 107,309 | `db575f0d55edc8acab8d2583a6959e6a7d643f0890c0d18519cb7e5db5ce8456` | **View** menu open from the menu bar, listing the real entries: Toggle theme, Media panel, OCR panel, AI panel, AI workspace, Speech panel, Batch panel (`Cmd+B`), Preferences (`Alt+P`), Spell check, Update center. No item was activated. |
| `desktop-shell-command-palette.png` | 87,655 | `b0f27470ab4e409025ccd1d94d5acb0d99d7fae5b20eb6da1aee8cd5de0ce39b` | **Command palette** opened from the menu-bar `Command palette` button, unfiltered, with the input placeholder `Type a command…`, the first result highlighted, category labels (`File`, `Edit`) and shortcut hints (`Cmd+N`, `Cmd+O`, `Cmd+S`, …), plus the keyboard hint `Arrow Up/Down navigate · Enter runs · Esc closes`. |
| `desktop-shell-command-palette-filtered.png` | 73,485 | `afcccfefd23b9fc12ef00643bbe3e857d5125edb59ba0351e63083af9ddfa219` | The same palette after typing `spell`, filtered to the single `Spell check` command (category `View`). |
| `desktop-shell-spellcheck.png` | 112,045 | `e021010da9571bdec10d1c4951c1e5f6984b7ff396cd6e5bee444af62e00faee` | **Spell check** side panel opened by running the palette result (`Spell check`): language `en_US`, dictionary-folder and spell-backend fields, `Scan document` primary button, and the note `Spell check runs locally and never uploads your text.` No scan was run — no dictionary folder or backend is configured in this clean profile. |
| `desktop-shell-update-center.png` | 120,012 | `997a8bd4a94b7b32037471fd6d191accdf1fe0c8871a2a892577f07cdc87a01c` | **Update center** side panel opened by running `update` in the palette: installed version `0.1.0`, the amber offline notice `Offline mode is on — Turn off offline mode in Preferences to check for updates.`, manifest URL, trust anchor, channel `Stable`, and the update verification note. No update check was run; the app stays offline by default. |
| `desktop-shell-ai-local.png` | 144,664 | `9d084f6a55714d227a90d9b4a5a09a938095ee076f51ae8eb44dd598d442a246` | **AI translation** panel configured with the **Local** provider (`llama-completion`), cue 1 selected (`Selection: cue 1`), and the action rows `Translate document` / `Translate selected` and `Save AI settings` / `Cancel`. Its local-only GGUF and loopback hints are visible. No translation was run. |
| `desktop-shell-arabic-ui.png` | 99,941 | `9c58214564f9cff19736fd1c0cde3c47e55a61226f8ba20acc886b60bc1ad945` | Arabic interface (`language: ar`) in the dark theme with bundled IBM Plex Sans Arabic. Menu-bar and toolbar labels are Arabic, the grid paints rows in RTL visual order (cue 8 at the top), and the top visual row — Arabic cue 8 — is selected; timecode metadata stays LTR. |
| `desktop-shell-arabic-palette.png` | 99,490 | `dd2c5e73b4209c0bf52939fbb7421e2078fc36afce0205a4d7f1f34c4c764366` | The Arabic interface with the **command palette** opened through the global `Ctrl/Cmd+Shift+P` shortcut (not the button): Arabic title `لوحة الأوامر`, close control, input placeholder `اكتب أمراً…`, Arabic command labels and categories, and the Arabic keyboard hint. No command was run. |

`fixture-bilingual.srt` (868 bytes, SHA-256
`ce1da6c925f75b3829ef40e98d43a2bef84cb563bdfa67512d7798c6a0eba1d8`) is the
SubRip fixture opened in every capture.

What these captures do **not** show, so they are not read as more than they are:

- no video or audio is loaded: no video still frame, decoded waveform,
  timeline transport in use, or audible playback;
- no OCR, speech, AI, spell-check, or batch job was executed, and no update
  check was performed (the app runs offline by default) — those panels show
  their real empty/default states, and only the Checks panel carries a finding
  (the real line-length warning from the fixture);
- no network request was made by the update center, no signature was verified
  in the UI, and no update was installed in these captures;
- no screen-reader output, live-region announcement, or GPU rendering is
  claimed; this is X11/Xvfb software rendering on Linux;
- no Windows or macOS window and no mock-ups.

The historical `desktop-shell-1000-rows.png` below predates this redesign and is
kept unchanged as a record of the earlier wave.

## Earlier capture — 1,000-row smoke test

`desktop-shell-1000-rows.png` is a screenshot of the shell itself, captured
under a virtual display with the 1,000-row Arabic fixture open. It is not a
mock-up and it is not a rendering of a design: it is the running binary.

What it shows, and how it was produced:

```sh
# the fixture: 1,000 rows, every third one Arabic
python3 -c "..." > fixture.srt

Xvfb :99 -screen 0 1280x820x24 &
SUBTITLE_RUST_OPEN_FILE=fixture.srt DISPLAY=:99 ./target/release/subtitle-edit-desktop &
xdotool search --pid $! | tail -1   # the shell's own window
import -window <id> desktop-shell-1000-rows.png
```

The visible evidence:

- the toolbar reads **"1000 paragraphs"** — the file loaded through format
  detection, and the count is the document's, not a hard-coded label;
- the grid's rows carry real timecodes (`00:00:00,002 --> 00:00:04,000`) and
  real text, so the virtualized list is painting the document's paragraphs;
- the Arabic rows are present and shaped (right-to-left glyphs in every third
  row). OCR of this screenshot reads the English rows cleanly and the Arabic
  rows as noise, because no Arabic language data is installed for `tesseract`
  — that is the OCR's limit, not the shell's: the glyphs are rendered.

The capture predates the search/replace bar and the timing fields added in the
current wave, so those controls are absent from the picture even though they
ship. The grid, file loading and Arabic rendering it demonstrates are unchanged.

What is *not* shown, so the picture is not read as more than it is:

- no media panel, video still frame, waveform or timeline in this capture; the
  media panel arrived after the screenshot, and no AI panel is built yet;
- no light theme, and no menu beyond the shell's File/Edit/View rows;
- the peak RSS of this run was 21.5 MiB, and the shell stayed alive for the
  whole 12-second window without logging a panic.

The same run is a CI job: `.github/workflows/ci.yml` builds the shell, opens
the 1,000-row fixture under `xvfb-run`, and fails if the shell exits early or
logs a panic. The screenshot is the human-readable version of that check.

That job caught a real environment gap on its first run: winit's X11 backend
loads `libxkbcommon-x11.so` at *run* time, and installing `libxkbcommon-dev`
alone does not provide it. The shell panicked with the library's name, the job
reported the early exit, and the package list now includes
`libxkbcommon-x11-dev` plus the font stack. The lesson is the one this
repository keeps teaching: a screenshot from one machine is not evidence about
another machine, and the job that re-runs it is what makes it evidence.
