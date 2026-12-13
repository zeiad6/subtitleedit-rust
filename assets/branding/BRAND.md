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

Teal and amber are accents, not equal halves: use one per composition. The
palette has not been contrast-tested against every theme; the desktop shell uses
iced's theme colours for controls and this palette only for brand artwork.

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
| `logo-512.png`, `logo-128.png`, `logo-64.png`, `logo-32.png` | Raster exports from the master |
| `logo-64.rgba` | Raw 64 × 64 RGBA pixels embedded as the desktop window icon |
| `wordmark-dark.svg` | Wordmark on light surfaces |
| `wordmark-light.svg` | Wordmark on dark surfaces |

The PNG exports and the raw RGBA file are generated from `logo.svg` by
`render-icons.sh` (ImageMagick 7, 8-bit output). Do not edit an export by hand.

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
