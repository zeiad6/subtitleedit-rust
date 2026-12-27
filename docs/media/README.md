# Desktop shell — animated demo

## Release walkthrough (recorded 2026-12-27)

`desktop-shell-tour.*` is a short, silent screen recording of the release
desktop binary running on the local arm64 Linux host under Xvfb. It is
recorded with `scripts/capture_desktop_demo.sh`, which launches the real
application with a clean `HOME` and config directory, opens a temporary copy
of [`docs/screenshots/fixture-bilingual.srt`](../screenshots/fixture-bilingual.srt),
records the Xvfb display with `ffmpeg` (`x11grab`), and performs real
interactions with `xdotool`. Nothing is composited, mocked up, or retouched.

```sh
cargo build --release -p subtitle-edit-desktop --locked
scripts/capture_desktop_demo.sh \
  target/release/subtitle-edit-desktop docs/media
```

The script runs on Xvfb display `:97` at `1280×820`, keeps its scratch files in
`/tmp/se-shots` (removed at the start and on exit), and writes only a minimal
`preferences.json` (`{"dark": true, "ai_provider": "local"}`) so the Local AI
provider is selected when the AI panel opens.

### What the recording shows

The source recording is `14.17 s` at `12 fps` (`170` frames). In order:

1. The dark default workspace: eight-cue Arabic/English fixture loaded, the
   Media preview side panel open, row 1 selected.
2. Selection of row 2 (Arabic cue), showing shaped right-to-left text beside
   left-to-right timecodes.
3. The **Timing and text checks** panel opened, showing the real finding
   `Warning: Cue 8 line 1 has 46 characters (maximum 43)`.
4. The **AI translation** panel opened with the Local provider
   (`llama-completion`), `Selection: cue 2` (the selected Arabic cue), and the
   rearranged action rows `Translate document` / `Translate selected` and
   `Save AI settings` / `Cancel`.
5. The theme toggled to light, row 1 selected, then back to dark.

The poster frame is taken from the recording at `3.4 s`, while the checks
panel is open on the warning.

### Output files

| File | Bytes | SHA-256 | Details |
|---|---:|---|---|
| `desktop-shell-tour.gif` | 249,337 | `ec8572a36ffa8b6c893729d22307203dc4e4d56b5096a022313662339cbe9cef` | `960×615`, 14 frames, 14.2 s total delay, 128-colour palette, loops forever; optimized with `gifsicle -O3 --lossy=80 --colors 128` |
| `desktop-shell-tour.mp4` | 279,223 | `6534de08c037419c23ec47269b27805b5f089ca025dfad9fdde36defdc44fc96` | H.264 (`yuv420p`), `1280×820`, `12 fps`, 170 frames, 14.167 s, faststart |
| `desktop-shell-tour.webm` | 245,609 | `247ee30235a104d6e8d2c06b652d5f31f903a62d429dc32ec2d61bc23ebe0439` | VP9 (`yuv420p`), `1280×820`, `12 fps`, 170 decoded frames, 14.166 s |
| `desktop-shell-tour-poster.png` | 140,662 | `3195f0c2986441331bd141067046dff1dd7158950b2dcf11e702e3462968091b` | `1280×820` 8-bit sRGB PNG poster frame at `3.4 s` |

Measured with `ffprobe 8.0.1`, `gifsicle 1.96`, and `identify`; the raw
intermediate file is not committed.

### Scope and limits

- **Silent:** no audio track is present or claimed; the recording exercises
  visual state changes only.
- **Software-rendered:** capture is X11/Xvfb software rendering on Linux, not a
  GPU or a compositor with effects.
- **No media loaded:** no video or audio file is opened, so no video frame,
  waveform, timeline transport, or audible playback appears.
- **No background jobs run:** no translation, OCR, speech, or batch operation
  is executed; the Local AI panel is shown in its configured empty state and
  only the checks panel carries a finding (the real fixture warning).
- **No accessibility output or mock-ups:** no screen-reader announcement is
  claimed, and the frames are the real application window.
- The GIF has a reduced 128-colour palette and 10 fps sampling; use the MP4 or
  WebM for full-resolution frames. The capture host's `gifsicle` prints a
  `trivial adaptive palette` warning for the small colour range, which does
  not affect the exported file.
- Static captures of every side panel and the Arabic interface are in
  [`docs/screenshots/`](../screenshots/README.md).
