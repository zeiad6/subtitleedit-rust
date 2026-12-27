# ZeidexSoft Subtitle Edit — brand guide

This is the visual identity used by the desktop build. It is original artwork for
this repository; it is not the official mark of the upstream Subtitle Edit
project, and it does not imply endorsement by it.

## Name

- Product name: **ZeidexSoft Subtitle Edit**
- Short form in running text: **Subtitle Edit**
- Repository and binary names stay `subtitle-edit-rust`,
  `subtitle-edit-desktop` and `subtitle-edit-cli`; the brand name is what a user
  sees.
- Do not write "Subtitle Edit Rust" in the window title, documentation headings
  or release notes.

## Palette

| Role | Hex | Use |
|---|---|---|
| Deep navy | `#0B1F33` | Icon background, dark wordmark, dark UI surface |
| Panel navy | `#102A43` | Subtitle frame inside the icon |
| Teal | `#14B8A6` | Frame stroke, accent rule, selected state |
| Amber | `#F59E0B` | Play mark, focus accent, call to action |
| Off-white | `#F8FAFC` | Caption lines, light wordmark |
| Ink | `#0B1F33` | Text on light surfaces |

The desktop shell applies this palette in both dark and light modes through
`apps/desktop/src/theme.rs`, with WCAG 2.1 AA contrast unit tests for primary,
muted, accent, and warning pairs.

## Typography

- Latin: Inter if installed, then Segoe UI, Helvetica, Arial, sans-serif.
- Arabic: Noto Sans Arabic or the platform's Arabic UI font. Arabic text must be
  set right-to-left, with the punctuation handled by the shaping engine.
- The wordmark's letterforms are converted to outlines only if a future export
  needs to be font-independent; the SVG sources above use live text.

## Logo files

| File | Purpose |
|---|---|
| `logo.svg` | Master icon, 512 × 512 |
| `logo-16.png` … `logo-1024.png` | Raster exports at 16, 24, 32, 48, 64, 128, 256, 512 and 1024 px |
| `logo.ico` | Windows multi-resolution icon (7 frames, 16–256 px) |
| `logo.icns` | macOS icon container (11 PNG slots, 16–1024 px) |
| `logo-64.rgba` | Raw 64 × 64 RGBA pixels embedded as the desktop window icon |
| `wordmark-dark.svg` | Wordmark on light surfaces |
| `wordmark-light.svg` | Wordmark on dark surfaces |
| `wordmark-dark.png`, `wordmark-light.png` | 1020 × 360 PNG exports of the centered 680 × 240 wordmarks |
| `installer/wizard-banner.svg` | NSIS welcome/finish page artwork (164 × 314) |
| `installer/header.svg` | NSIS header strip (150 × 57) |
| `installer/wizard-banner.bmp`, `installer/header.bmp` | 24-bit BMP exports for NSIS, with PNG previews beside them |

Every export is generated from the SVG masters by `render-icons.sh`
(ImageMagick 7 for icons/BMPs, `rsvg-convert` when available for crisp
wordmark kerning, and Python 3 standard library for the `.icns` container)
and written at 8-bit depth. Do not edit an export by hand: change the
SVG master and run:

```sh
sh assets/branding/render-icons.sh
```

Platform packaging consumes these files directly:

- Windows: `logo.ico` is the installer icon and the shortcut icon; the NSIS
  script reads the two BMPs from `installer/`.
- macOS: `logo.icns` becomes `Contents/Resources/AppIcon.icns` in the `.app`
  bundle.
- Linux: the hicolor PNGs (16–512 px) are installed by the `.deb` and `.rpm`
  packages under `/usr/share/icons/hicolor/<size>x<size>/apps/subtitle-edit.png`.
- Desktop window: `logo-64.rgba` is embedded at compile time (`include_bytes!`
  in `apps/desktop/src/main.rs`).

## Clear space and minimum size

- Keep clear space of at least one quarter of the icon's width on every side.
- The icon is legible to 24 px; below that, use the 32 px export rather than
  scaling the 512 px master down in the interface.
- The wordmark's minimum width is 320 px. Do not stack the icon above the
  wordmark without redrawing the spacing.

## Misuse

- Do not recolour the play mark to teal or the frame to amber.
- Do not place the dark wordmark on the deep navy background, or the light
  wordmark on white.
- Do not stretch, rotate, outline, or add a drop shadow to either mark.
- Do not use the mark to imply that an unmodified upstream build is this
  product, or that this product is endorsed by the upstream authors.
