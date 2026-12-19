//! Pure right-to-left layout helpers for the desktop interface.
//!
//! These functions carry no widget state and touch no GUI framework: they
//! decide *what* the layout should be (direction, row order, alignment, which
//! glyphs mirror) so the rendering shell can apply the answer. Every decision
//! is a pure function of its inputs, which is what makes them testable without
//! a window.
//!
//! The mirror policy follows the common editor convention: glyphs whose meaning
//! is a direction in reading order (arrows, back/forward, undo/redo curves)
//! flip in RTL, while glyphs whose meaning is absolute (play, save, check,
//! cross, magnifier) do not.

use crate::locale::Language;

/// The writing direction a layout runs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDirection {
    /// Left-to-right (English and most scripts).
    #[default]
    Ltr,
    /// Right-to-left (Arabic).
    Rtl,
}

impl TextDirection {
    /// The direction this language's interface runs in.
    pub fn for_language(language: Language) -> Self {
        if language.is_rtl() {
            Self::Rtl
        } else {
            Self::Ltr
        }
    }

    /// Whether the layout runs right-to-left.
    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }

    /// Whether the layout runs left-to-right.
    pub fn is_ltr(self) -> bool {
        !self.is_rtl()
    }
}

impl From<Language> for TextDirection {
    fn from(language: Language) -> Self {
        Self::for_language(language)
    }
}

/// The visual order of logical row indices for a layout.
///
/// A grid stores rows in logical (document) order. In LTR the visual order is
/// the identity; in RTL the first visual column holds the last logical row, so
/// the visual order is reversed. Row *numbers* (the cue numbers) travel with
/// the row and are never renumbered by this function.
///
/// Returns a vector of logical indices in visual order.
pub fn row_order(row_count: usize, direction: TextDirection) -> Vec<usize> {
    match direction {
        TextDirection::Ltr => (0..row_count).collect(),
        TextDirection::Rtl => (0..row_count).rev().collect(),
    }
}

/// The logical index shown at visual position `position`, or `None` when the
/// position is outside the list.
///
/// This is the single-index form of [`row_order`], for shells that draw one
/// row per paint call instead of materialising the whole order.
pub fn logical_index_at(
    position: usize,
    row_count: usize,
    direction: TextDirection,
) -> Option<usize> {
    if position >= row_count {
        return None;
    }
    Some(match direction {
        TextDirection::Ltr => position,
        TextDirection::Rtl => row_count - 1 - position,
    })
}

/// Text alignment inside a container, expressed in reading-order terms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlignment {
    /// Aligned to the start of the writing direction (left in LTR, right in
    /// RTL).
    #[default]
    Start,
    /// Aligned to the end of the writing direction (right in LTR, left in
    /// RTL).
    End,
    /// Centred; direction-independent.
    Center,
}

/// The alignment body text takes in a direction.
///
/// Body text follows the writing direction: `Start`. Numbers and time codes
/// stay LTR inside RTL text (handled by the renderer's bidi isolation), but
/// the paragraph anchor itself is `Start`.
pub fn body_text_alignment(direction: TextDirection) -> TextAlignment {
    let _ = direction;
    TextAlignment::Start
}

/// The alignment a directional control label takes in a direction.
///
/// A control whose action moves "forward" in reading order (next, redo) aligns
/// `Start`; one that moves "back" aligns `End`. Callers that only need one
/// answer for every label in a row use this, which keeps the row consistent.
pub fn control_label_alignment(direction: TextDirection) -> TextAlignment {
    let _ = direction;
    TextAlignment::Start
}

/// The alignment of a numeric field (time code, millisecond count).
///
/// Numbers are written left-to-right in every supported language, so their
/// container aligns `End` in both directions: in RTL the field sits at the
/// visual left (the reading "end"), matching the convention Arabic UIs use for
/// numerals embedded in RTL text.
pub fn numeric_field_alignment(direction: TextDirection) -> TextAlignment {
    match direction {
        TextDirection::Ltr => TextAlignment::End,
        TextDirection::Rtl => TextAlignment::End,
    }
}

/// Whether a reading-order alignment lands on the visual right edge.
///
/// Shells that expose only physical alignment (for example a container that
/// takes "left"/"right") can use this to translate [`TextAlignment`] without
/// duplicating the direction rules. `Center` never lands on the right.
pub fn aligns_right(alignment: TextAlignment, direction: TextDirection) -> bool {
    match alignment {
        TextAlignment::Start => direction.is_rtl(),
        TextAlignment::End => direction.is_ltr(),
        TextAlignment::Center => false,
    }
}

/// Icons whose glyph encodes a direction in reading order and must mirror in
/// RTL.
///
/// The list is intentionally small and explicit: a glyph is only mirrored when
/// its meaning is "toward the reading direction" or "away from it". Symbols
/// with an absolute meaning (play, save, check, close, magnifier, gear) are
/// never mirrored, because flipping them would change what they say.
const DIRECTIONAL_ICONS: &[&str] = &[
    "arrow-left",
    "arrow-right",
    "arrow-up",
    "arrow-down",
    "chevron-left",
    "chevron-right",
    "caret-left",
    "caret-right",
    "back",
    "forward",
    "undo",
    "redo",
    "skip-previous",
    "skip-next",
    "collapse-sidebar-left",
    "collapse-sidebar-right",
];

/// Whether the named icon mirrors in the given direction.
///
/// Unknown names never mirror: the policy is opt-in, so a new glyph defaults
/// to the safe (unmirrored) behaviour until it is reviewed and listed.
pub fn should_mirror_icon(icon: &str, direction: TextDirection) -> bool {
    direction.is_rtl() && DIRECTIONAL_ICONS.contains(&icon)
}

/// The icon name to draw in a direction: the mirrored counterpart when the
/// policy says to mirror, the name itself otherwise.
///
/// Counterparts are derived by swapping the directional half of the name
/// (`left` ↔ `right`, `back` ↔ `forward`, `undo` ↔ `redo`, `previous` ↔
/// `next`). A name without a derivable counterpart returns its own name, so
/// mirroring degrades to "draw the same glyph" instead of failing.
pub fn mirrored_icon(icon: &str, direction: TextDirection) -> String {
    if !should_mirror_icon(icon, direction) {
        return icon.to_string();
    }
    let swapped = icon
        .replace("left", "\u{0}RIGHT\u{0}")
        .replace("right", "left")
        .replace("\u{0}RIGHT\u{0}", "right");
    let swapped = swapped
        .replace("back", "\u{0}FWD\u{0}")
        .replace("forward", "back")
        .replace("\u{0}FWD\u{0}", "forward");
    let swapped = swapped
        .replace("undo", "\u{0}REDOD\u{0}")
        .replace("redo", "undo")
        .replace("\u{0}REDOD\u{0}", "redo");
    swapped
        .replace("previous", "\u{0}NEXTX\u{0}")
        .replace("next", "previous")
        .replace("\u{0}NEXTX\u{0}", "next")
}

/// The reading-order edge a "first" item anchors to.
///
/// `Ltr` → the left edge; `Rtl` → the right edge. Numeric form for shells
/// that map onto coordinate systems: 0 = left/start, 1 = right/end.
pub fn start_edge(direction: TextDirection) -> u8 {
    if direction.is_rtl() { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_follows_the_language() {
        assert_eq!(
            TextDirection::for_language(Language::En),
            TextDirection::Ltr
        );
        assert_eq!(
            TextDirection::for_language(Language::Ar),
            TextDirection::Rtl
        );
        assert!(TextDirection::for_language(Language::Ar).is_rtl());
        assert!(TextDirection::for_language(Language::En).is_ltr());
        assert!(!TextDirection::for_language(Language::En).is_rtl());
    }

    #[test]
    fn direction_defaults_to_ltr() {
        assert_eq!(TextDirection::default(), TextDirection::Ltr);
    }

    #[test]
    fn direction_converts_from_language() {
        assert_eq!(TextDirection::from(Language::Ar), TextDirection::Rtl);
        assert_eq!(TextDirection::from(Language::En), TextDirection::Ltr);
    }

    #[test]
    fn ltr_row_order_is_the_identity() {
        assert_eq!(
            row_order(4, TextDirection::Ltr),
            vec![0, 1, 2, 3],
            "LTR keeps document order"
        );
        assert!(row_order(0, TextDirection::Ltr).is_empty());
    }

    #[test]
    fn rtl_row_order_is_reversed() {
        assert_eq!(
            row_order(4, TextDirection::Rtl),
            vec![3, 2, 1, 0],
            "RTL shows the last logical row first"
        );
        assert!(row_order(0, TextDirection::Rtl).is_empty());
        assert_eq!(row_order(1, TextDirection::Rtl), vec![0]);
    }

    #[test]
    fn row_order_is_a_permutation_for_every_length() {
        for count in 0..12 {
            for direction in [TextDirection::Ltr, TextDirection::Rtl] {
                let mut order = row_order(count, direction);
                order.sort_unstable();
                assert_eq!(order, (0..count).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn logical_index_matches_row_order() {
        for count in 0..8 {
            for direction in [TextDirection::Ltr, TextDirection::Rtl] {
                let order = row_order(count, direction);
                for (position, logical) in order.iter().enumerate() {
                    assert_eq!(logical_index_at(position, count, direction), Some(*logical));
                }
                assert_eq!(logical_index_at(count, count, direction), None);
            }
        }
    }

    #[test]
    fn rtl_logical_index_mirrors_positions() {
        assert_eq!(logical_index_at(0, 3, TextDirection::Rtl), Some(2));
        assert_eq!(logical_index_at(1, 3, TextDirection::Rtl), Some(1));
        assert_eq!(logical_index_at(2, 3, TextDirection::Rtl), Some(0));
        assert_eq!(logical_index_at(3, 3, TextDirection::Rtl), None);
    }

    #[test]
    fn body_text_anchors_to_the_reading_start() {
        assert_eq!(
            body_text_alignment(TextDirection::Ltr),
            TextAlignment::Start
        );
        assert_eq!(
            body_text_alignment(TextDirection::Rtl),
            TextAlignment::Start
        );
    }

    #[test]
    fn numeric_fields_align_to_the_end_in_both_directions() {
        assert_eq!(
            numeric_field_alignment(TextDirection::Ltr),
            TextAlignment::End
        );
        assert_eq!(
            numeric_field_alignment(TextDirection::Rtl),
            TextAlignment::End
        );
    }

    #[test]
    fn alignment_default_is_start() {
        assert_eq!(TextAlignment::default(), TextAlignment::Start);
    }

    #[test]
    fn directional_icons_mirror_in_rtl_only() {
        assert!(should_mirror_icon("arrow-right", TextDirection::Rtl));
        assert!(should_mirror_icon("undo", TextDirection::Rtl));
        assert!(should_mirror_icon("skip-next", TextDirection::Rtl));
        assert!(
            !should_mirror_icon("arrow-right", TextDirection::Ltr),
            "LTR never mirrors"
        );
    }

    #[test]
    fn absolute_icons_never_mirror() {
        for icon in [
            "play", "pause", "save", "check", "close", "search", "gear", "ocr",
        ] {
            assert!(
                !should_mirror_icon(icon, TextDirection::Rtl),
                "{icon} has an absolute meaning and must not mirror"
            );
        }
    }

    #[test]
    fn unknown_icons_do_not_mirror() {
        assert!(
            !should_mirror_icon("a-glyph-nobody-listed", TextDirection::Rtl),
            "the mirror policy is opt-in"
        );
    }

    #[test]
    fn mirroring_swaps_directional_pairs() {
        assert_eq!(
            mirrored_icon("arrow-left", TextDirection::Rtl),
            "arrow-right"
        );
        assert_eq!(
            mirrored_icon("chevron-right", TextDirection::Rtl),
            "chevron-left"
        );
        assert_eq!(mirrored_icon("back", TextDirection::Rtl), "forward");
        assert_eq!(mirrored_icon("undo", TextDirection::Rtl), "redo");
        assert_eq!(mirrored_icon("redo", TextDirection::Rtl), "undo");
        assert_eq!(
            mirrored_icon("skip-previous", TextDirection::Rtl),
            "skip-next"
        );
        assert_eq!(
            mirrored_icon("collapse-sidebar-left", TextDirection::Rtl),
            "collapse-sidebar-right"
        );
    }

    #[test]
    fn mirroring_is_identity_in_ltr() {
        assert_eq!(
            mirrored_icon("arrow-left", TextDirection::Ltr),
            "arrow-left"
        );
        assert_eq!(mirrored_icon("undo", TextDirection::Ltr), "undo");
    }

    #[test]
    fn mirroring_a_non_directional_icon_keeps_it() {
        assert_eq!(mirrored_icon("play", TextDirection::Rtl), "play");
    }

    #[test]
    fn mirroring_twice_returns_the_original() {
        for icon in DIRECTIONAL_ICONS {
            let once = mirrored_icon(icon, TextDirection::Rtl);
            let twice = mirrored_icon(&once, TextDirection::Rtl);
            assert_eq!(&twice, icon, "{icon} does not round-trip");
        }
    }

    #[test]
    fn every_listed_icon_mirrors_to_a_listed_icon() {
        for icon in DIRECTIONAL_ICONS {
            let mirrored = mirrored_icon(icon, TextDirection::Rtl);
            assert!(
                DIRECTIONAL_ICONS.contains(&mirrored.as_str()),
                "{icon} mirrors to unlisted {mirrored}"
            );
        }
    }

    #[test]
    fn start_edge_anchors_to_the_reading_direction() {
        assert_eq!(
            start_edge(TextDirection::Ltr),
            0,
            "LTR anchors the first item to the left edge"
        );
        assert_eq!(
            start_edge(TextDirection::Rtl),
            1,
            "RTL anchors the first item to the right edge"
        );
    }

    #[test]
    fn reading_order_alignment_maps_to_a_visual_edge() {
        // Body text follows the reading direction: right in RTL, left in LTR.
        assert!(aligns_right(
            body_text_alignment(TextDirection::Rtl),
            TextDirection::Rtl
        ));
        assert!(!aligns_right(
            body_text_alignment(TextDirection::Ltr),
            TextDirection::Ltr
        ));
        // Numerals stay LTR inside RTL text, so an "end" field sits at the
        // visual left in RTL but at the visual right in LTR.
        assert!(!aligns_right(
            numeric_field_alignment(TextDirection::Rtl),
            TextDirection::Rtl
        ));
        assert!(aligns_right(
            numeric_field_alignment(TextDirection::Ltr),
            TextDirection::Ltr
        ));
        assert!(!aligns_right(TextAlignment::Center, TextDirection::Rtl));
        assert!(!aligns_right(TextAlignment::Center, TextDirection::Ltr));
    }

    #[test]
    fn reading_order_alignment_is_involutive_across_directions() {
        for alignment in [TextAlignment::Start, TextAlignment::End] {
            for direction in [TextDirection::Ltr, TextDirection::Rtl] {
                let other = if direction.is_rtl() {
                    TextDirection::Ltr
                } else {
                    TextDirection::Rtl
                };
                assert_ne!(
                    aligns_right(alignment, direction),
                    aligns_right(alignment, other),
                    "{alignment:?} must land on opposite edges in opposite directions"
                );
            }
        }
    }

    #[test]
    fn control_labels_align_to_the_reading_start() {
        assert_eq!(
            control_label_alignment(TextDirection::Rtl),
            TextAlignment::Start
        );
    }
}
