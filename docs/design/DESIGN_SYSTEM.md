# ZeidexSoft Subtitle Edit — Design System

This document describes the design system **actually implemented** in
`apps/desktop/src/theme.rs` and applied across the Iced 0.14 desktop shell
(`apps/desktop/src/app.rs`). It is grounded in the brand guide at
[`assets/branding/BRAND.md`](../../assets/branding/BRAND.md).

## 1. Brand palette & theme tokens

Both themes share identical spatial tokens, border weights, corner radii, and
control hierarchy. Contrast ratios for primary, muted, subtle, accent, warning,
and error pairs are unit-tested against WCAG 2.1 AA (`>= 4.5:1`) inside
`theme::tests` (`dark_theme_text_meets_wcag_aa_on_surfaces`,
`light_theme_text_meets_wcag_aa_on_surfaces`).

| Token | Dark (`DARK`) | Light (`LIGHT`) | Role |
|---|---|---|---|
| `canvas` | `#071522` | `#EEF2F6` | Window backdrop and input inset |
| `surface` | `#0B1F33` | `#FFFFFF` | Elevated panels (grid, editor, checks, side panels), menu bar, status bar |
| `surface_alt` | `#102A43` | `#F8FAFC` | Toolbar strip, recent strip, search bar, grid column header, subpanels, zebra rows |
| `surface_hover` | `#1A3856` | `#E2E8F0` | Hover state for neutral controls and rows |
| `border` | `#1F3B57` | `#CBD5E1` | Hairline separators and default panel/control borders |
| `border_strong` | `#2E5377` | `#94A3B8` | Hovered borders |
| `text` | `#F1F5F9` | `#0B1F33` | Primary readable text |
| `text_muted` | `#9FB3C8` | `#475569` | Secondary metadata (timecodes, status text, empty states) |
| `text_subtle` | `#8FA6BB` | `#566679` | Column headers, cue numbers, durations, placeholders (AA on canvas, surface, and surface_alt) |
| `accent` | `#14B8A6` | `#0F766E` | Brand teal: primary CTA, selected row border, active tab, waveform peaks |
| `on_accent` | `#06201D` | `#F8FAFC` | Text on filled teal buttons and checked checkboxes |
| `accent_soft` | `#0F3A42` | `#CCFBF1` | Selected row fill, active tab fill, saved status pill |
| `amber` | `#F59E0B` | `#B45309` | Brand amber: playhead, warnings, unsaved state, recovery notice |
| `amber_soft` | `#3B2B11` | `#FEF3C7` | Warning row fill and amber status pills |
| `danger` | `#EF4444` | `#DC2626` | Errors and destructive actions (Delete, Discard draft) |
| `danger_soft` | `#3C1821` | `#FEE2E2` | Error row fill and destructive hover |
| `success` | `#2DD4BF` | `#0D9488` | Saved / healthy accents |

Inline error text placed directly on a panel surface uses `danger_text()`
instead of raw `danger`, because `danger` is tuned for borders and filled
controls: `danger_text` resolves to `#F37272` in dark (mix of `danger` with 25%
white) and `#B91C1C` in light, both AA on `surface` and `danger_soft`.

## 2. Spacing & geometry

| Constant | Value | Use |
|---|---|---|
| `theme::SPACE_XS` | `4.0 px` | Tight button groups, compact metadata rows |
| `theme::SPACE_SM` | `6.0 px` | Bar/panel gaps, row element gaps |
| `theme::SPACE_MD` | `10.0 px` | Workspace outer padding, grid column gutters |
| `theme::RADIUS_SM` | `4.0 px` | Buttons, inputs, grid rows, column header |
| `theme::RADIUS_MD` | `6.0 px` | Main panels and inset subpanels |
| `theme::RADIUS_PILL` | `10.0 px` | Status, format, count, and duration pills |
| `app::ROW_HEIGHT` | `28.0 px` | Virtualized subtitle grid row |
| `theme::SIDE_PANEL_W` | `380.0 px` | Fixed width for Media, OCR, AI, Speech, Workspace, Batch, Preferences |
| `theme::COL_NUMBER_W` | `46.0 px` | Grid cue-number column |
| `theme::COL_TIME_W` | `102.0 px` | Grid start/end timecode columns |
| `theme::COL_DURATION_W` | `58.0 px` | Grid duration column |

## 3. Surfaces, buttons & controls

Every surface and control uses a style helper from `theme.rs` instead of
Iced's default palette:

- **Containers & chrome** — `menu_bar`, `strip_bar`, `panel`, `status_bar`,
  `grid_header`, `subpanel`, `divider_style`.
- **Pills & callouts** — `pill`, `pill_accent`, `pill_warning`,
  `callout_danger`, `callout_warning`.
- **Button hierarchy** —
  - `btn_primary` — Teal filled CTA; reserved for one primary action per
    context (`Open`, `Apply timing`, `Translate document`, `Run`).
  - `btn_secondary` — Bordered `surface_alt` control for secondary frequent
    actions (`Save`, `Find next`, `Replace`, `-100 ms`/`+100 ms`, theme toggle).
  - `btn_ghost` — Borderless low-noise control for menu actions, panel tabs,
    `All ±100 ms` nudges, `Close`, and `Clear`.
  - `btn_active` — Teal-tinted bordered toggle for currently open panels.
  - `btn_warning` / `btn_error_row` — Semantic amber/red buttons for Checks
    findings and warning badges.
  - `btn_danger` — Subtle red-outlined destructive actions (`Delete`,
    `Discard draft`, token removal).
- **Form fields** — `input` (text inputs), `pick_list_style` (drop-downs), and
  `checkbox_style` (checked state uses `accent` with `on_accent` icon). Panels
  pair them with `muted_text_style` labels, `subtle_text_style` hints, and
  `accent_text_style` section headings.

## 4. Subtitle grid & BiDi separation

The virtualized grid uses fixed-width columns so cue metadata never flips order
when mixed with Arabic RTL text:

| Column | Width | Alignment | Notes |
|---|---|---|---|
| `#` | `46 px` | Right | Cue number, `text_subtle` (`accent` when selected) |
| `Start` | `102 px` | Left | Start timecode (`HH:MM:SS,mmm`), tabular |
| `End` | `102 px` | Left | End timecode (`HH:MM:SS,mmm`), tabular |
| `Dur` | `58 px` | Right | Duration in seconds (`0.0s`) |
| `Text` | `Fill` | Direction-aware | Arabic shapes RTL; English shapes LTR |

Column header labels reuse the existing localized `editor.start` / `editor.end`
strings and add localized `grid.col_number`, `grid.col_duration`, and
`grid.col_text` entries in both English and Arabic
(`crates/ui-components/src/locale.rs`).

## 5. Side panels (OCR, AI, Speech, Workspace, Batch, Preferences, Media)

- All seven panels use the same `theme::panel` container at `SIDE_PANEL_W`
  (`380 px`), `10 px` padding, and a `14 px` title with a `btn_ghost` close
  control.
- Form labels use fixed-width columns or aligned label stacks; primary action
  buttons use `btn_primary`, secondary actions `btn_secondary`, cancellation
  and close actions `btn_ghost`, and destructive actions `btn_danger`.
- Inline errors use `callout_danger`; busy states use `pill_accent`; the
  remote-endpoint disclosure acknowledgement uses `callout_warning`.
- Empty, preview, and loaded-media states sit inside `subpanel` cards.
- Preferences and Batch panels keep their RTL-aware `rtl_row` layout so labels
  and actions follow the selected writing direction.

## 6. Waveform canvas

`WaveformCanvas` paints directly with the active theme tokens:
- Background: `canvas`
- Center rule: `border`
- Audio peaks: `accent` (teal)
- Cue markers: translucent `text_muted`
- Playhead: `amber` (`2 px` vertical line)

## 7. Wordmark rendering

`assets/branding/wordmark-dark.svg` and `wordmark-light.svg` use a centered
`680 × 240` `viewBox` with `Inter, IBM Plex Sans, Segoe UI, Helvetica, Arial,
sans-serif`. `assets/branding/render-icons.sh` prefers `rsvg-convert`
(Pango/Cairo) for PNG exports so letter spacing and kerning render accurately.

## 8. Motion & accessibility constraints

- Interaction feedback is expressed through immediate, purposeful style state
  changes (hover borders, active tab tint, selection fill, focus ring) rather
  than decorative animation. The Iced 0.14 feature set used by this app does
  not enable a declarative widget transition layer, so no time-based motion is
  claimed or faked; adding animation would require a measured dependency and
  repaint-budget decision first.
- The shell keeps its own keyboard focus ring (`a11y`) for inputs and F6/Tab
  navigation; screen-reader live regions are not available in this Iced stack
  (APP-05) and are not claimed.
- Contrast and color role decisions are guarded by unit tests in `theme.rs`;
  new token pairs must add matching assertions.
