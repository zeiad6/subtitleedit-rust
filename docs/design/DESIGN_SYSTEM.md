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
| `theme::FORM_LABEL_W` | `110.0 px` | Fixed label column in side-panel forms |
| `theme::CONTROL_PAD_Y` / `INPUT_PAD_Y` | `5.0 px` | Shared vertical padding for buttons and inputs |
| `theme::CONTROL_PAD_X` | `10.0 px` | Button horizontal padding |
| `theme::INPUT_PAD_X` | `8.0 px` | Input horizontal padding |
| `theme::FOCUS_BORDER_WIDTH` | `1.5 px` | Focused input border weight |

## 3. Typography & bundled fonts

The desktop shell embeds its typefaces in the binary instead of relying on
system fonts, so the interface carries the same type scale in every build.
The eight TTFs live in `assets/fonts/` under the SIL Open
Font License 1.1 (`assets/fonts/OFL.txt`, Reserved Font Name "Plex") and are
registered through `iced::Application::font` in `apps/desktop/src/main.rs`;
`theme::ui_font()` is set as the application default font.

| Family | Faces bundled | `theme.rs` helper | Role |
|---|---|---|---|
| IBM Plex Sans | Regular, Medium, SemiBold | `ui_font`, `ui_medium_font`, `ui_semibold_font` | Interface text, buttons, labels, headings |
| IBM Plex Sans Arabic | Regular, Medium, SemiBold | falls back from IBM Plex Sans | Arabic interface and subtitle text |
| IBM Plex Mono | Regular, Medium | `mono_font` | Timecodes, grid metadata, waveform timeline |

| Token | Value | Role |
|---|---|---|
| `theme::TEXT_PANEL_TITLE` | `15.0 px` | Side-panel header (`panel_header`, SemiBold) |
| `theme::TEXT_SECTION` | `12.0 px` | Section heading (`section_title`, SemiBold) |
| `theme::TEXT_BODY` | `12.0 px` | Default labels, button text, inputs, list text |
| `theme::TEXT_SMALL` | `11.0 px` | Metadata, pills, compact buttons, form labels |
| `theme::TEXT_HINT` | `11.0 px` | Descriptive hints and fine print (`subtle_text_style`) |

Iced's `text::Style` carries only a color, so weight is applied per widget via
`.font(theme::ui_medium_font())` or `.font(theme::ui_semibold_font())`. The
type scale is guarded by `theme::tests::the_type_scale_keeps_a_readable_hierarchy`
and the family/weight helpers by `font_helpers_target_the_bundled_plex_families`.

## 4. Surfaces, buttons & controls

Every surface and control uses a style helper from `theme.rs` instead of
Iced's default palette:

- **Containers & chrome** — `menu_bar`, `strip_bar`, `panel`, `status_bar`,
  `grid_header`, `subpanel`, `empty_state`, `divider_style`.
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
  pair them with `form_label` (`TEXT_SMALL`, Medium weight, `muted_text_style`),
  `subtle_text_style` hints, and `section_title` headings. Focused inputs draw
  `FOCUS_BORDER_WIDTH` (`1.5 px`) in `accent` (`theme::tests::control_padding_lines_up_with_input_padding`).
- **`empty_state`** — Borderless `surface_alt` inset (`RADIUS_MD`, `Fill`
  width, `12 px` padding) for empty lists, placeholders, and missing-media
  states. It intentionally has no border or shadow so it never reads as a card
  nested inside an already bordered panel.
- **`accent_text_style`** — Reserved for positive completion confirmations
  (exported video path, finished synthesis). Headings use `section_title`
  instead.

## 5. Subtitle grid & BiDi separation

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

## 6. Side panels (OCR, AI, Speech, Workspace, Batch, Preferences, Media)

- All seven panels use the same `theme::panel` container at `SIDE_PANEL_W`
  (`380 px`) with `theme::SPACE_MD` padding and `panel_header`: a SemiBold
  `TEXT_PANEL_TITLE` (`15 px`) title with a `TEXT_SMALL` `btn_ghost` close or
  hide control, aligned through `rtl_row`.
- `section_title` (SemiBold `TEXT_SECTION`) replaces the older accent-colored
  headings for ASR/TTS, OCR video, media sweep/tracks/sync, Batch inputs and
  report, and Preferences timing/shortcuts sections.
- Form labels use `form_label` (fixed `FORM_LABEL_W`) or aligned label stacks
  with `TEXT_SMALL`/`TEXT_BODY`; primary action buttons use `btn_primary`
  (one per context, Medium weight), secondary actions `btn_secondary`,
  cancellation and close actions `btn_ghost`, and destructive actions
  `btn_danger`. Buttons and inputs share `CONTROL_PAD_Y`/`CONTROL_PAD_X` and
  `INPUT_PAD_Y`/`INPUT_PAD_X` so controls line up on a row.
- Inline errors use `callout_danger`; busy states use `pill_accent`; the
  remote-endpoint disclosure acknowledgement uses `callout_warning`.
- Empty states use the borderless `empty_state` inset; preview boxes, waveform
  and loaded-media blocks keep the bordered `subpanel`.
- Every panel lays out labels and action rows through `rtl_row` so they follow
  the selected writing direction.

## 7. Waveform canvas

`WaveformCanvas` paints directly with the active theme tokens:
- Background: `canvas`
- Center rule: `border`
- Audio peaks: `accent` (teal)
- Cue markers: translucent `text_muted`
- Playhead: `amber` (`2 px` vertical line)

## 8. Wordmark rendering

`assets/branding/wordmark-dark.svg` and `wordmark-light.svg` use a centered
`680 × 240` `viewBox` with `Inter, IBM Plex Sans, Segoe UI, Helvetica, Arial,
sans-serif`. `assets/branding/render-icons.sh` prefers `rsvg-convert`
(Pango/Cairo) for PNG exports so letter spacing and kerning render accurately.

## 9. Motion & accessibility constraints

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
