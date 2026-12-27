# Desktop shell — screenshot evidence

## Redesigned desktop shell — release build (captured 2026-12-27)

Every `desktop-shell-*.png` image listed in the table below (except the
historical 1,000-row capture in the last section) is an unedited PNG capture
of the release desktop binary — with the Wave 24 bundled IBM Plex fonts and
panel-header/empty-state polish — running on the local arm64 Linux host under
Xvfb (`1280×820`, 8-bit sRGB RGB PNG). They come from
`scripts/capture_desktop_screenshots.sh`, which launches the real application
with a clean `HOME`, opens a temporary copy of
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
| `desktop-shell-bilingual.png` | 110,329 | `77d7b77a3216c36a203f3ba3fc082e961866225d589fd2ede76dfdfbf9acd87e` | Default dark workspace with bundled IBM Plex typography: the Media preview side panel opens by default; the eight-cue fixture is loaded, row 1 is selected, and the status bar reads `Opened /tmp/se-shots/sample.srt`. The grid shows the structured `#`, `Start`, `End`, `Dur`, `Text` columns with BiDi-safe metadata. |
| `desktop-shell-bilingual-checks.png` | 126,045 | `1a429954f8db89c26e13fd69eb989eb1f5b27f9c363f1e1daf67929903b4da5d` | Same workspace with the **Timing and text checks** panel open, showing the real amber finding `Warning: Cue 8 line 1 has 46 characters (maximum 43)` from the fixture. |
| `desktop-shell-bilingual-light.png` | 109,784 | `7e5abd7b726b078bec70a3ead64c803ca8c2cde9e2dab845dbb152f14747065a` | Light theme with Arabic cue 2 selected. The menu bar offers `Dark theme`; cue numbers and timecodes stay left-to-right while the Arabic subtitle text shapes right-to-left. |
| `desktop-shell-media.png` | 109,537 | `fe1eb7f1311dec65eb45ff30ca53e9142b18d2b26326c5e3eb724bca7d7661ed` | Dark workspace with the **Media preview** panel open on its empty state (`No media loaded. Open a video or audio file…`) with a single `Open media…` primary action, row 2 selected. No media file is loaded. |
| `desktop-shell-ocr.png` | 121,935 | `848373dc71d28b2c220781bef1f9fc491b1393d38187155204e762c4dc9a4293` | **OCR — Tesseract** panel open with `No image selected`, the loaded-video section, and the local-only explanation. No OCR run was started. |
| `desktop-shell-workspace.png` | 121,208 | `a2d3a42cea6821ece71d2a5661301621887ff73e8a3284771be7909f4603cf28` | **AI workspace** panel open with `8 cue(s) in the document`, source-stage options, and the Translate/Synthesize actions. No pipeline stage was run. |
| `desktop-shell-speech.png` | 152,500 | `a1b8a960e3b84187ca00c8f7904d0398d323d353497050bd987cd577f82643a4` | **Speech — whisper.cpp and local TTS** panel open with the empty transcribe/align/speak sections and the local-only note. No audio was loaded or transcribed. |
| `desktop-shell-batch.png` | 118,688 | `a220e9a9b43c7a0a8fd227caf3daeb17d029f79b6bd5a663070e1e314670ed21` | **Batch converter** panel open with an empty input list, output-folder selector, and target-format field. No conversion was run. |
| `desktop-shell-preferences.png` | 142,150 | `30610c53973c561032d7e6e433bd56f3123f784e83ba2f0c8d71fd5ca313d939` | **Preferences** panel open showing the default light-theme toggle, `en` language, 60-second autosave, timing/text check thresholds, and the shortcut list. |
| `desktop-shell-ai-local.png` | 149,198 | `724b0781a77d5483132583523fd142bc77a89d2e29661f226ea43c4976bb4e8e` | **AI translation** panel configured with the **Local** provider (`llama-completion`), cue 1 selected (`Selection: cue 1`), and the action rows `Translate document` / `Translate selected` and `Save AI settings` / `Cancel`. Its local-only GGUF and loopback hints are visible. No translation was run. |
| `desktop-shell-arabic-ui.png` | 104,716 | `6b0347020cfaff0c01e33b7a0962f2a1d794d9814d1d99a5b6b6dce3ac821098` | Arabic interface (`language: ar`) in the dark theme with bundled IBM Plex Sans Arabic. Toolbar labels are Arabic, the grid paints rows in RTL visual order (cue 8 at the top), and the top visual row — Arabic cue 8 — is selected; timecode metadata stays LTR. |

`fixture-bilingual.srt` (868 bytes, SHA-256
`ce1da6c925f75b3829ef40e98d43a2bef84cb563bdfa67512d7798c6a0eba1d8`) is the
SubRip fixture opened in every capture.

What these captures do **not** show, so they are not read as more than they are:

- no video or audio is loaded: no video still frame, decoded waveform,
  timeline transport in use, or audible playback;
- no OCR, speech, AI, or batch job was executed — those panels show their real
  empty/default states, and only the Checks panel carries a finding (the real
  line-length warning from the fixture);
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