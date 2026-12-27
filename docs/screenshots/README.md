Desktop shell — smoke-test evidence

## Bilingual desktop shell (captured 2026-12-27)

`desktop-shell-bilingual.png` and `desktop-shell-bilingual-checks.png` are
captures of the debug desktop binary built from this tree on the local arm64
Linux development host, not mock-ups. They show the current shell after Wave 21
and the packaging/CLI work, with a temporary copy of `fixture-bilingual.srt`
(eight cues, four English and four Arabic) open through the positional `FILE`
argument:

```sh
mkdir -p /tmp/opencode/screenshots
cp docs/screenshots/fixture-bilingual.srt /tmp/opencode/screenshots/sample.srt
Xvfb :97 -screen 0 1280x820x24 -nolisten tcp &
# The capture used a local Cargo target directory; substitute your own debug build path.
DISPLAY=:97 LANG=C.UTF-8 \
  /tmp/opencode/w13-integration-target/debug/subtitle-edit-desktop \
  /tmp/opencode/screenshots/sample.srt &
WID=$(DISPLAY=:97 xdotool search --name 'ZeidexSoft Subtitle Edit' | tail -1)
DISPLAY=:97 import -window "$WID" initial.png
DISPLAY=:97 xdotool mousemove --sync 400 237 && DISPLAY=:97 xdotool click 1   # select row 2
DISPLAY=:97 import -window "$WID" desktop-shell-bilingual.png
DISPLAY=:97 xdotool mousemove --sync 325 118 && DISPLAY=:97 xdotool click 1   # Checks button
DISPLAY=:97 import -window "$WID" desktop-shell-bilingual-checks.png
```

The two committed images remain unedited `import` output at 1280×820, 8-bit
sRGB:

- `desktop-shell-bilingual.png` (125,777 bytes, SHA-256
  `c46e3e4986d4876413761d1fa88b88d1abc25c451e939efc28025632566e0dc9`): the
  toolbar reports **"8 paragraphs"**, the recent strip holds `sample.srt`, row 2
  is selected (Arabic, with shaped right-to-left glyphs and reversed visual
  order of the timecode arrows), the editor shows its text and timing fields,
  and the status bar reads `Opened …/sample.srt` and `saved`.
- `desktop-shell-bilingual-checks.png` (122,042 bytes, SHA-256
  `462b4ebfd17a48bb431beca6236aab76e519edc5d956c17b7402a47f6ed915b7`): the
  same document with the **Timing and text checks** panel open, showing one
  real warning produced by the validation engine — `Cue 8 line 1 has 46
  characters (maximum 43)` — and its **Fix all** / **Close** buttons.
- `fixture-bilingual.srt` (868 bytes, SHA-256
  `ce1da6c925f75b3829ef40e98d43a2bef84cb563bdfa67512d7798c6a0eba1d8`) is the
  SubRip fixture, not a screenshot input; open it to reproduce the state.

Neither image shows a loaded video, waveform, OCR/AI panel output, light theme,
or an audible playback run. The status bar path records the temporary sample
location because the capture opened a copy of `fixture-bilingual.srt` outside
the repository; the checks panel is real output for the opened file.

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