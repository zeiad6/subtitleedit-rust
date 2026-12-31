//! Design system tokens and Iced 0.14 styling helpers for ZeidexSoft Subtitle Edit.
//!
//! Built directly from the brand guide (`assets/branding/BRAND.md`):
//! - Deep navy canvas (`#0B1F33`)
//! - Panel navy surface (`#102A43`)
//! - Teal precision accent (`#14B8A6`)
//! - Amber highlight / playhead / warning (`#F59E0B`)
//! - Off-white ink (`#F8FAFC`)
//!
//! Both dark and light themes share the same spatial tokens, border weights,
//! radii and button hierarchy so every screen feels like one cohesive
//! post-production tool instead of a stack of default framework widgets.

use iced::font::Weight;
use iced::theme::Palette;
use iced::widget::{button, checkbox, container, pick_list, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme};

/// Consistent spacing scale (px).
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 6.0;
pub const SPACE_MD: f32 = 10.0;

/// Type scale (px) shared by every panel and control.
pub const TEXT_PANEL_TITLE: f32 = 15.0;
pub const TEXT_SECTION: f32 = 12.0;
pub const TEXT_BODY: f32 = 12.0;
pub const TEXT_SMALL: f32 = 11.0;
pub const TEXT_HINT: f32 = 11.0;

/// Shared control paddings so buttons, inputs and pick lists line up.
pub const CONTROL_PAD_Y: f32 = 5.0;
pub const CONTROL_PAD_X: f32 = 10.0;
pub const INPUT_PAD_Y: f32 = 5.0;
pub const INPUT_PAD_X: f32 = 8.0;

/// Focused input border weight, heavier than the resting hairline so keyboard
/// focus reads as a visible state rather than a subtle color shift.
pub const FOCUS_BORDER_WIDTH: f32 = 1.5;

/// The bundled interface family (SIL OFL 1.1, see `assets/fonts/OFL.txt`).
/// Arabic glyphs fall back to the bundled IBM Plex Sans Arabic faces.
pub fn ui_font() -> Font {
    Font::with_name("IBM Plex Sans")
}

/// Medium-weight UI text for controls and labels that need a touch more weight.
pub fn ui_medium_font() -> Font {
    Font {
        weight: Weight::Medium,
        ..ui_font()
    }
}

/// Semibold UI text for panel and section headings.
pub fn ui_semibold_font() -> Font {
    Font {
        weight: Weight::Semibold,
        ..ui_font()
    }
}

/// Tabular monospace family for timecodes and numeric metadata.
pub fn mono_font() -> Font {
    Font::with_name("IBM Plex Mono")
}

/// Consistent corner radii (px).
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_PILL: f32 = 10.0;

/// Subtitle grid column widths (px) keeping numeric data tabular and BiDi-safe.
pub const COL_NUMBER_W: f32 = 46.0;
pub const COL_TIME_W: f32 = 102.0;
pub const COL_DURATION_W: f32 = 58.0;

/// Side panel fixed width (px).
pub const SIDE_PANEL_W: f32 = 380.0;

/// Fixed label column width inside side-panel forms (px).
pub const FORM_LABEL_W: f32 = 110.0;

/// Semantic palette for the active theme.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub is_dark: bool,
    /// Window backdrop.
    pub canvas: Color,
    /// Primary elevated panel (grid, editor, side panel).
    pub surface: Color,
    /// Alternate subtle surface (menu bar, header strip, zebra row).
    pub surface_alt: Color,
    /// Hover fill on neutral controls.
    pub surface_hover: Color,
    /// Subtle hairline border separating chrome from content.
    pub border: Color,
    /// Stronger border for focused inputs or active panels.
    pub border_strong: Color,
    /// Primary text.
    pub text: Color,
    /// Secondary metadata text (timecodes, labels, captions).
    pub text_muted: Color,
    /// Subtle disabled/dimmed text.
    pub text_subtle: Color,
    /// Primary brand accent (teal).
    pub accent: Color,
    /// Text sitting on top of `accent`.
    pub on_accent: Color,
    /// Soft translucent-looking fill derived from `accent`.
    pub accent_soft: Color,
    /// Secondary highlight (amber: playhead, warnings, dirty state).
    pub amber: Color,
    /// Soft fill for warnings / amber callouts.
    pub amber_soft: Color,
    /// Error / destructive color.
    pub danger: Color,
    /// Soft fill for errors / destructive hover.
    pub danger_soft: Color,
    /// Success / saved color.
    pub success: Color,
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb(
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    )
}

/// Dark theme tokens grounded in the ZeidexSoft deep-navy brand palette.
pub const DARK: Tokens = Tokens {
    is_dark: true,
    canvas: rgb(0x071522),
    surface: rgb(0x0B1F33),
    surface_alt: rgb(0x102A43),
    surface_hover: rgb(0x1A3856),
    border: rgb(0x1F3B57),
    border_strong: rgb(0x2E5377),
    text: rgb(0xF1F5F9),
    text_muted: rgb(0x9FB3C8),
    text_subtle: rgb(0x8FA6BB),
    accent: rgb(0x14B8A6),
    on_accent: rgb(0x06201D),
    accent_soft: rgb(0x0F3A42),
    amber: rgb(0xF59E0B),
    amber_soft: rgb(0x3B2B11),
    danger: rgb(0xEF4444),
    danger_soft: rgb(0x3C1821),
    success: rgb(0x2DD4BF),
};

/// Light theme tokens preserving the ZeidexSoft navy/teal/amber identity.
pub const LIGHT: Tokens = Tokens {
    is_dark: false,
    canvas: rgb(0xEEF2F6),
    surface: rgb(0xFFFFFF),
    surface_alt: rgb(0xF8FAFC),
    surface_hover: rgb(0xE2E8F0),
    border: rgb(0xCBD5E1),
    border_strong: rgb(0x94A3B8),
    text: rgb(0x0B1F33),
    text_muted: rgb(0x475569),
    text_subtle: rgb(0x566679),
    accent: rgb(0x0F766E),
    on_accent: rgb(0xF8FAFC),
    accent_soft: rgb(0xCCFBF1),
    amber: rgb(0xB45309),
    amber_soft: rgb(0xFEF3C7),
    danger: rgb(0xDC2626),
    danger_soft: rgb(0xFEE2E2),
    success: rgb(0x0D9488),
};

/// Returns the design tokens matching an Iced `Theme`.
pub fn tokens(theme: &Theme) -> Tokens {
    if is_dark(theme) { DARK } else { LIGHT }
}

/// Whether `theme` is the dark variant.
pub fn is_dark(theme: &Theme) -> bool {
    let bg = theme.palette().background;
    luminance(bg) < 0.5
}

/// Builds the custom Iced `Theme` for the desktop shell.
pub fn build_theme(dark: bool) -> Theme {
    let t = if dark { DARK } else { LIGHT };
    let name = if dark {
        "ZeidexSoft Dark"
    } else {
        "ZeidexSoft Light"
    };
    Theme::custom(
        name.to_string(),
        Palette {
            background: t.canvas,
            text: t.text,
            primary: t.accent,
            success: t.success,
            warning: t.amber,
            danger: t.danger,
        },
    )
}

/// Relative luminance (WCAG 2.1 formula).
pub fn luminance(c: Color) -> f32 {
    fn channel(v: f32) -> f32 {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// WCAG contrast ratio between two colors (1.0 ..= 21.0).
#[cfg(test)]
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Accessible semantic error text color on panel and canvas surfaces.
pub fn danger_text(theme: &Theme) -> Color {
    let t = tokens(theme);
    if t.is_dark {
        mix(t.danger, Color::WHITE, 0.25)
    } else {
        rgb(0xB91C1C)
    }
}

/// Linear color blend.
pub fn mix(from: Color, to: Color, amount: f32) -> Color {
    let k = amount.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * k,
        g: from.g + (to.g - from.g) * k,
        b: from.b + (to.b - from.b) * k,
        a: 1.0,
    }
}

/// Surface for the top menu bar.
pub fn menu_bar(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface)),
        text_color: Some(t.text),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Surface for the secondary toolbar / recent strip / search bar.
pub fn strip_bar(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface_alt)),
        text_color: Some(t.text),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Surface for main editing panels (grid, editor, checks, side panels).
pub fn panel(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface)),
        text_color: Some(t.text),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Danger-tinted callout for error messages inside panels.
pub fn callout_danger(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.danger_soft)),
        text_color: Some(t.text),
        border: Border {
            color: mix(t.danger, t.border, 0.25),
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Amber-tinted callout for warnings and pending actions inside panels.
pub fn callout_warning(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.amber_soft)),
        text_color: Some(t.text),
        border: Border {
            color: mix(t.amber, t.border, 0.3),
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Subtle inset card (empty media state, section card inside side panels).
pub fn subpanel(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface_alt)),
        text_color: Some(t.text),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Quiet inset for empty and placeholder states: a soft fill with no border
/// so it never reads as a card nested inside an already bordered panel.
pub fn empty_state(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface_alt)),
        text_color: Some(t.text_muted),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Header strip at the top of the subtitle grid.
pub fn grid_header(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface_alt)),
        text_color: Some(t.text_muted),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Bottom status bar surface.
pub fn status_bar(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface)),
        text_color: Some(t.text_muted),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Quiet metadata pill (format badge, cue count, char count).
pub fn pill(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface_alt)),
        text_color: Some(t.text_muted),
        border: Border {
            color: t.border,
            width: 1.0,
            radius: RADIUS_PILL.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Teal accent pill (saved state, active indicator).
pub fn pill_accent(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.accent_soft)),
        text_color: Some(if t.is_dark { t.success } else { t.accent }),
        border: Border {
            color: mix(t.accent, t.border, 0.45),
            width: 1.0,
            radius: RADIUS_PILL.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Amber warning pill (unsaved state, warning count, recovery notice).
pub fn pill_warning(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.amber_soft)),
        text_color: Some(t.amber),
        border: Border {
            color: mix(t.amber, t.border, 0.45),
            width: 1.0,
            radius: RADIUS_PILL.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Primary call-to-action button (one per context: Apply timing, Open media, Fix all).
pub fn btn_primary(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let bg = match status {
        button::Status::Hovered => mix(t.accent, Color::WHITE, if t.is_dark { 0.14 } else { 0.08 }),
        button::Status::Pressed => mix(t.accent, Color::BLACK, 0.16),
        button::Status::Disabled => t.surface_alt,
        button::Status::Active => t.accent,
    };
    let text_color = if matches!(status, button::Status::Disabled) {
        t.text_subtle
    } else {
        t.on_accent
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: if matches!(status, button::Status::Disabled) {
                t.border
            } else {
                bg
            },
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Secondary bordered surface button (default action weight).
pub fn btn_secondary(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let (bg, border_color, text_color) = match status {
        button::Status::Hovered => (t.surface_hover, t.border_strong, t.text),
        button::Status::Pressed => (mix(t.surface_hover, t.accent, 0.18), t.accent, t.text),
        button::Status::Disabled => (t.surface, t.border, t.text_subtle),
        button::Status::Active => (t.surface_alt, t.border, t.text),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Quiet borderless ghost button (menu items, compact toolbar actions, recent chips).
pub fn btn_ghost(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let (bg, text_color) = match status {
        button::Status::Hovered => (t.surface_hover, t.text),
        button::Status::Pressed => (t.accent_soft, t.text),
        button::Status::Disabled => (Color::TRANSPARENT, t.text_subtle),
        button::Status::Active => (Color::TRANSPARENT, t.text_muted),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Toggled-on workspace panel tab button.
pub fn btn_active(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let bg = match status {
        button::Status::Hovered => mix(t.accent_soft, t.accent, 0.18),
        button::Status::Pressed => mix(t.accent_soft, t.accent, 0.28),
        button::Status::Disabled => t.surface_alt,
        button::Status::Active => t.accent_soft,
    };
    let text_color = if t.is_dark { t.success } else { t.accent };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: t.accent,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Subtle destructive button (Delete, Discard drafts).
pub fn btn_danger(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let (bg, border_color, text_color) = match status {
        button::Status::Hovered => (t.danger_soft, t.danger, t.danger),
        button::Status::Pressed => (mix(t.danger_soft, t.danger, 0.25), t.danger, t.danger),
        button::Status::Disabled => (Color::TRANSPARENT, t.border, t.text_subtle),
        button::Status::Active => (Color::TRANSPARENT, mix(t.danger, t.border, 0.6), t.danger),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Warning-tinted button (e.g. Checks button when warnings exist, warning rows).
pub fn btn_warning(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let bg = match status {
        button::Status::Hovered => mix(t.amber_soft, t.amber, 0.20),
        button::Status::Pressed => mix(t.amber_soft, t.amber, 0.30),
        button::Status::Disabled => t.surface_alt,
        button::Status::Active => t.amber_soft,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: t.amber,
        border: Border {
            color: mix(t.amber, t.border, 0.35),
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Error-tinted row button (e.g. Error findings in Checks panel).
pub fn btn_error_row(theme: &Theme, status: button::Status) -> button::Style {
    let t = tokens(theme);
    let bg = match status {
        button::Status::Hovered => mix(t.danger_soft, t.danger, 0.20),
        button::Status::Pressed => mix(t.danger_soft, t.danger, 0.30),
        button::Status::Disabled => t.surface_alt,
        button::Status::Active => t.danger_soft,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: t.danger,
        border: Border {
            color: mix(t.danger, t.border, 0.35),
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Subtitle grid row button with subtle zebra striping, smooth hover,
/// and a crisp teal-accented selection state.
pub fn grid_row(
    theme: &Theme,
    status: button::Status,
    selected: bool,
    zebra: bool,
) -> button::Style {
    let t = tokens(theme);
    let (bg, border_color, border_width) = if selected {
        (t.accent_soft, t.accent, 1.0)
    } else {
        let base = if zebra {
            mix(t.surface, t.surface_alt, 0.55)
        } else {
            Color::TRANSPARENT
        };
        match status {
            button::Status::Hovered => (t.surface_hover, t.border, 0.0),
            button::Status::Pressed => (mix(t.accent_soft, t.surface_hover, 0.4), t.accent, 0.0),
            _ => (base, Color::TRANSPARENT, 0.0),
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: t.text,
        border: Border {
            color: border_color,
            width: border_width,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Text input styling aligned with the navy/teal brand system.
pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let t = tokens(theme);
    let (bg, border_color, border_width) = match status {
        text_input::Status::Active => (t.canvas, t.border, 1.0),
        text_input::Status::Hovered => (t.canvas, t.border_strong, 1.0),
        text_input::Status::Focused { .. } => (t.canvas, t.accent, FOCUS_BORDER_WIDTH),
        text_input::Status::Disabled => (t.surface_alt, t.border, 1.0),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: border_width,
            radius: RADIUS_SM.into(),
        },
        icon: t.text_muted,
        placeholder: t.text_subtle,
        value: t.text,
        selection: t.accent_soft,
    }
}

/// Pick-list field styling aligned with the text input system.
pub fn pick_list_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let t = tokens(theme);
    let (bg, border_color) = match status {
        pick_list::Status::Active => (t.surface_alt, t.border),
        pick_list::Status::Hovered => (t.surface_hover, t.border_strong),
        pick_list::Status::Opened { is_hovered } => (
            if is_hovered {
                t.surface_hover
            } else {
                t.surface_alt
            },
            t.accent,
        ),
    };
    pick_list::Style {
        text_color: t.text,
        placeholder_color: t.text_subtle,
        handle_color: t.text_muted,
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
    }
}

/// Checkbox styling using the brand accent for the checked state.
pub fn checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let t = tokens(theme);
    let (is_checked, is_hovered, is_disabled) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
        checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
    };
    let background = if is_disabled {
        t.surface_alt
    } else if is_checked {
        t.accent
    } else {
        t.canvas
    };
    let border_color = if is_disabled {
        t.border
    } else if is_checked || is_hovered {
        t.accent
    } else {
        t.border_strong
    };
    checkbox::Style {
        background: Background::Color(background),
        icon_color: t.on_accent,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: RADIUS_SM.into(),
        },
        text_color: Some(if is_disabled { t.text_subtle } else { t.text }),
    }
}

/// Subtle vertical separator bar for toolbars.
pub fn divider_style(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.border)),
        ..container::Style::default()
    }
}

/// Elevated popup surface for top-level menu dropdowns.
pub fn menu_popup(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface)),
        text_color: Some(t.text),
        border: Border {
            color: t.border_strong,
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.55 } else { 0.22 }),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        },
        snap: false,
    }
}

/// Card surface for the command palette overlay, lifted above the dim layer.
/// Uses a flat elevation (no blur shadow): the tiny-skia shadow pass is a
/// per-pixel SDF that stalls software rendering on large cards, and the accent
/// border plus the dim scrim already separate the palette from the shell.
pub fn palette_card(theme: &Theme) -> container::Style {
    let t = tokens(theme);
    container::Style {
        background: Some(Background::Color(t.surface)),
        text_color: Some(t.text),
        border: Border {
            color: t.accent,
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Translucent scrim behind modal overlays such as the command palette.
pub fn modal_dim(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.45,
        })),
        text_color: None,
        border: Border::default(),
        shadow: Shadow::default(),
        snap: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_theme_text_meets_wcag_aa_on_surfaces() {
        assert!(contrast_ratio(DARK.text, DARK.canvas) >= 4.5);
        assert!(contrast_ratio(DARK.text, DARK.surface) >= 4.5);
        assert!(contrast_ratio(DARK.text, DARK.surface_alt) >= 4.5);
        assert!(contrast_ratio(DARK.text_muted, DARK.surface) >= 4.5);
        assert!(contrast_ratio(DARK.on_accent, DARK.accent) >= 4.5);
        assert!(contrast_ratio(DARK.text, DARK.accent_soft) >= 4.5);
        assert!(contrast_ratio(DARK.amber, DARK.amber_soft) >= 4.5);
        assert!(contrast_ratio(DARK.text_subtle, DARK.canvas) >= 4.5);
        assert!(contrast_ratio(DARK.text_subtle, DARK.surface) >= 4.5);
        assert!(contrast_ratio(DARK.text_subtle, DARK.surface_alt) >= 4.5);
        assert!(contrast_ratio(danger_text(&build_theme(true)), DARK.surface) >= 4.5);
        assert!(contrast_ratio(danger_text(&build_theme(true)), DARK.danger_soft) >= 4.5);
    }

    #[test]
    fn light_theme_text_meets_wcag_aa_on_surfaces() {
        assert!(contrast_ratio(LIGHT.text, LIGHT.canvas) >= 4.5);
        assert!(contrast_ratio(LIGHT.text, LIGHT.surface) >= 4.5);
        assert!(contrast_ratio(LIGHT.text, LIGHT.surface_alt) >= 4.5);
        assert!(contrast_ratio(LIGHT.text_muted, LIGHT.surface) >= 4.5);
        assert!(contrast_ratio(LIGHT.on_accent, LIGHT.accent) >= 4.5);
        assert!(contrast_ratio(LIGHT.text, LIGHT.accent_soft) >= 4.5);
        assert!(contrast_ratio(LIGHT.amber, LIGHT.amber_soft) >= 4.5);
        assert!(contrast_ratio(LIGHT.text_subtle, LIGHT.canvas) >= 4.5);
        assert!(contrast_ratio(LIGHT.text_subtle, LIGHT.surface) >= 4.5);
        assert!(contrast_ratio(LIGHT.text_subtle, LIGHT.surface_alt) >= 4.5);
        assert!(contrast_ratio(danger_text(&build_theme(false)), LIGHT.surface) >= 4.5);
        assert!(contrast_ratio(danger_text(&build_theme(false)), LIGHT.danger_soft) >= 4.5);
    }

    #[test]
    fn tokens_follow_theme_polarity() {
        assert!(is_dark(&build_theme(true)));
        assert!(!is_dark(&build_theme(false)));
    }

    #[test]
    fn the_type_scale_keeps_a_readable_hierarchy() {
        const {
            assert!(TEXT_PANEL_TITLE > TEXT_SECTION);
            assert!(TEXT_SECTION >= TEXT_BODY);
            assert!(TEXT_BODY > TEXT_SMALL);
            assert!(TEXT_SMALL >= TEXT_HINT);
            assert!(TEXT_HINT >= 11.0, "hints stay legible at 11px or more");
        }
    }

    #[test]
    fn control_padding_lines_up_with_input_padding() {
        assert_eq!(CONTROL_PAD_Y, INPUT_PAD_Y);
        const {
            assert!(CONTROL_PAD_X > INPUT_PAD_X);
            assert!(FOCUS_BORDER_WIDTH > 1.0);
        }
    }

    #[test]
    fn font_helpers_target_the_bundled_plex_families() {
        assert_eq!(ui_font().family, iced::font::Family::Name("IBM Plex Sans"));
        assert_eq!(
            mono_font().family,
            iced::font::Family::Name("IBM Plex Mono")
        );
        assert_eq!(ui_medium_font().weight, Weight::Medium);
        assert_eq!(ui_semibold_font().weight, Weight::Semibold);
        assert_eq!(ui_medium_font().family, ui_font().family);
        assert_eq!(ui_semibold_font().family, ui_font().family);
    }

    #[test]
    fn empty_state_is_a_borderless_inset() {
        let style = empty_state(&build_theme(true));
        assert_eq!(style.border.width, 0.0);
        assert!(style.background.is_some());
    }
}
