# Desktop shell — screenshot evidence

## Redesigned desktop shell — release build (captured 2027-01-01)

Every `desktop-shell-*.png` image listed in the table below (except the
historical 1,000-row capture in the last section) is an unedited PNG capture
of the release desktop binary — with the ten-menu bar (File, Edit, Subtitle,
Video, Audio, Tools, AI, View, Window, Help), command palette, update center,
spell-check panel, workspace and the Wave 24 bundled IBM Plex fonts — running
on the local arm64 Linux host under Xvfb (`1280×820`, 8-bit sRGB RGB PNG).
They come from `scripts/capture_desktop_screenshots.sh`, which launches the
real application with a clean `HOME`, opens a temporary copy of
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
| `desktop-shell-bilingual.png` | 107,855 | `bf309a9f2e8aea3a917ea9da1b150fbc23975e9e96a60ef359a0a41ec88eb302` | Default dark workspace with the ten-menu bar (`File`, `Edit`, `Subtitle`, `Video`, `Audio`, `Tools`, `AI`, `View`, `Window`, `Help`, `Command palette`, theme toggle), toolbar, search/replace bar and grid. The Media preview side panel opens by default; the eight-cue fixture is loaded, row 1 is selected, and the status bar reads `Opened /tmp/se-shots/sample.srt`. The grid shows the structured `#`, `Start`, `End`, `Dur`, `Text` columns with BiDi-safe metadata. |
| `desktop-shell-bilingual-checks.png` | 123,535 | `8e8116bf5f9ca48974ff362eb40b477f213acccc4d2d2e949889c21c61d56e97` | Same workspace with the **Timing and text checks** bottom panel open and the `Checks: 1 warning` toolbar pill active, showing the real amber finding `Warning: Cue 8 line 1 has 46 characters (maximum 43)` from the fixture plus the `1 warning` badge, `Fix all` and `Close` controls. |
| `desktop-shell-bilingual-light.png` | 107,477 | `bc92ba35be6a4a6bd711592435d4a0b59bb4be061d98a05f27e17f5bb8b44050` | Light theme with Arabic cue 2 selected. The menu-bar theme toggle reads `Dark theme`; cue numbers and timecodes stay left-to-right while the Arabic subtitle text shapes right-to-left. |
| `desktop-shell-media.png` | 107,061 | `65192ae67c43f2958d1d238dcd3c5566b2e462aa1db6e09b08f24ff9680f5904` | Dark workspace with the **Media preview** panel open on its empty state (`No media loaded. Open a video or audio file to see a still frame…`) with a single `Open media…` primary action, row 2 selected. No media file is loaded. |
| `desktop-shell-ocr.png` | 119,572 | `48339498be98fc1087ea5ea51318d16dfc80afde64f3b694e67eaa6e7f2f1234` | **OCR — Tesseract** panel open with `No image selected`, the loaded-video section, and the local-only explanation. No OCR run was started. |
| `desktop-shell-workspace.png` | 118,896 | `b0b56ba90725883ae30593064ea7bed86d9723c03af12705e8097405c4e95f4a` | **AI workspace** panel open with `8 cue(s) in the document`, source-stage options, and the Translate/Synthesize actions. No pipeline stage was run. |
| `desktop-shell-speech.png` | 150,210 | `a8fcccf0906fa7f7ac1b744eb66df9191ffa89ceb9704fc5521deb1641eed63c` | **Speech — whisper.cpp and local TTS** panel open with the empty transcribe/align/speak sections and the local-only note. No audio was loaded or transcribed. |
| `desktop-shell-batch.png` | 116,288 | `4b3e9a599c07afe1b8f001efce1c1a449fbfff6a84e049581c86d1b9562c1fe1` | **Batch converter** panel open with an empty input list, output-folder selector, and target-format field. No conversion was run. |
| `desktop-shell-preferences.png` | 139,805 | `1d38f45930477e3bb5c4bd4852e5b977517d8cf1c78011e0745aa01c757a145a` | **Preferences** panel open showing the theme control (`Use light theme`), `en` language, 60-second autosave, timing/text check thresholds, and the shortcut list (including `Cmd+B` batch converter, `Alt+P` preferences, `Cmd+W` collapse panel). |
| `desktop-shell-menu-subtitle.png` | 110,359 | `9f29dac6755d38ab0225e461a723fcdc78b3c7dd7f017025f0c5a9f44b14514e` | **Subtitle** menu open from the ten-menu bar, listing the real entries: `Apply timing`, `Shift all earlier by 1 second`, `Shift all later by 1 second`, `Run spell check`. No item was activated. |
| `desktop-shell-menu-audio.png` | 115,432 | `1df0961c94f134e4b8f99f60536d80ed3041e49590749e8ec22b60e65d255bf6` | **Audio** menu open from the menu bar, listing the real entries: `Transcribe speech`, `Cancel transcription`, `Align subtitles to speech`, `Cancel alignment`, `Synthesize speech`, `Cancel speech synthesis`, `Detect sync offset`, `Cancel sync detection`, `Apply sync offset`, `Detect timing drift`, `Cancel drift detection`, `Apply drift correction`. Cancel/apply entries render disabled (grayed) because no job or result exists in this session. |
| `desktop-shell-menu-view.png` | 109,417 | `74d369f567af7c7a8e8996fb147c93c99252b13fe63859ed00fd207d1ea7bbde` | **View** menu open from the menu bar, listing the real entries: Toggle theme, Media panel, OCR panel, AI panel, AI workspace, Speech panel, Batch panel (`Cmd+B`), Preferences (`Alt+P`), Spell check, Update center. No item was activated. |
| `desktop-shell-command-palette.png` | 89,153 | `6d7e8dc6e2d0eb42ea380ae71cc3eaece2d202355778e7f4a8fdbc065ed9b4d3` | **Command palette** opened from the menu-bar `Command palette` button, unfiltered, with the input placeholder `Type a command…`, the first result highlighted, category labels (`File`, `Edit`) and shortcut hints (`Cmd+N`, `Cmd+O`, `Cmd+S`, …), plus the keyboard hint `Arrow Up/Down navigate · Enter runs · Esc closes`. |
| `desktop-shell-command-palette-filtered.png` | 75,699 | `ffa5ebaeecc02ac95e53aa5d247125330288da32b8f6234648283c28140d6080` | The same palette after typing `spelling`, filtered to the single `Spell check` command (category `View`). |
| `desktop-shell-spellcheck.png` | 114,095 | `bb7c656c5714e8ff3bb073aa2859651a4b01c187e4eb7f23fb337fcadd79131b` | **Spell check** side panel opened by running the palette result (`Spell check`): language `en_US`, dictionary-folder and spell-backend fields, `Scan document` primary button, and the note `Spell check runs locally and never uploads your text.` No scan was run — no dictionary folder or backend is configured in this clean profile. |
| `desktop-shell-update-center.png` | 122,094 | `c8bf6f955e64a77615bc761ab6a986dfef5b1c3f8e9bc147c0c5fb694d1c4c7d` | **Update center** side panel opened by running `update` in the palette: installed version `0.1.0`, the amber offline notice `Offline mode is on — Turn off offline mode in Preferences to check for updates.`, manifest URL, trust anchor, channel `Stable`, and the update verification note. No update check was run; the app stays offline by default. |
| `desktop-shell-ai-local.png` | 146,737 | `02522bbe7be77cae7eddd7278ce35b199685e789f14714b3be698ae81525845d` | **AI translation** panel configured with the **Local** provider (`llama-completion`), cue 1 selected (`Selection: cue 1`), and the action rows `Translate document` / `Translate selected` and `Save AI settings` / `Cancel`. Its local-only GGUF and loopback hints are visible. No translation was run. |
| `desktop-shell-arabic-ui.png` | 102,675 | `454d9f80f1b5b16cb9e5870acb3853f71fe25071a44aaedd93ed0903d582a790` | Arabic interface (`language: ar`) in the dark theme with bundled IBM Plex Sans Arabic. All ten menu labels (`ملف`, `تحرير`, `الترجمة`, `الفيديو`, `الصوت`, `أدوات`, `الذكاء الاصطناعي`, `عرض`, `النافذة`, `مساعدة`), the toolbar labels and panels are Arabic, the grid paints rows in RTL visual order (cue 8 at the top), and the top visual row — Arabic cue 8 — is selected; timecode metadata stays LTR. |
| `desktop-shell-arabic-palette.png` | 101,335 | `d2457a31915aad4e59a0399016adc255b8479b957b4f7f5bdc2b7d7780fd7f9f` | The Arabic interface with the **command palette** opened through the global `Ctrl/Cmd+Shift+P` shortcut (not the button): Arabic title `لوحة الأوامر`, close control, input placeholder `اكتب أمراً…`, Arabic command labels and categories, and the Arabic keyboard hint. No command was run. |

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
