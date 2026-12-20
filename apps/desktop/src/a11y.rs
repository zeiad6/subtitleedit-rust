//! Keyboard accessibility helpers for the desktop shell.
//!
//! This module provides utilities for:
//! - Panel dismissal order (Escape key)
//! - Focus/traversal helpers for keyboard-only navigation
//! - Shortcut capture guards to prevent firing while text inputs are active

use iced::keyboard::{Key, Modifiers};

/// The open panels that can receive keyboard dismissal via Escape.
///
/// Panels are dismissed in view priority order (right-hand panels first,
/// then the issues strip, then none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PanelStates {
    /// Whether the preferences panel is open.
    pub preferences: bool,
    /// Whether the batch converter panel is open.
    pub batch: bool,
    /// Whether the issues strip is open.
    pub issues: bool,
    /// Whether the AI panel is open.
    pub ai: bool,
    /// Whether the speech panel is open.
    pub speech: bool,
    /// Whether the OCR panel is open.
    pub ocr: bool,
    /// Whether the media panel is open.
    pub media: bool,
}

impl PanelStates {
    /// Create a new set of panel states (all closed).
    #[allow(dead_code)]
    pub const fn closed() -> Self {
        Self {
            preferences: false,
            batch: false,
            issues: false,
            ai: false,
            speech: false,
            ocr: false,
            media: false,
        }
    }

    /// Returns true if any panel is open.
    #[allow(dead_code)]
    pub fn any_open(&self) -> bool {
        self.preferences
            || self.batch
            || self.issues
            || self.ai
            || self.speech
            || self.ocr
            || self.media
    }
}

/// Which panel should be dismissed.
///
/// This is the result of evaluating which panels are open and determining
/// the topmost one by view priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhichPanel {
    /// Dismiss the preferences panel.
    Preferences,
    /// Dismiss the batch converter panel.
    Batch,
    /// Dismiss the AI panel.
    Ai,
    /// Dismiss the speech panel.
    Speech,
    /// Dismiss the OCR panel.
    Ocr,
    /// Dismiss the media panel.
    Media,
    /// Dismiss the issues strip.
    Issues,
    /// No panel to dismiss (all closed).
    None,
}

/// Determines which panel Escape should dismiss, if any.
///
/// The order is based on visual layer priority:
/// preferences > batch > ai > speech > ocr > media > issues > none
///
/// This matches the `view()` function's conditional rendering order.
pub fn dismissal_target(panels: PanelStates) -> WhichPanel {
    // The order of checks determines priority (first match wins)
    // All returns Some(ClosePanel) - priority order is intentional
    if panels.preferences {
        WhichPanel::Preferences
    } else if panels.batch {
        WhichPanel::Batch
    } else if panels.ai {
        WhichPanel::Ai
    } else if panels.speech {
        WhichPanel::Speech
    } else if panels.ocr {
        WhichPanel::Ocr
    } else if panels.media {
        WhichPanel::Media
    } else if panels.issues {
        WhichPanel::Issues
    } else {
        WhichPanel::None
    }
}

/// Whether a key press represents the Escape key.
///
/// Escape is a named key, not a character, and it dismisses the topmost panel
/// regardless of modifier state (bare Escape only, no modifiers allowed).
#[allow(dead_code)]
pub fn is_escape(key: &Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Named(iced::keyboard::key::Named::Escape)) && modifiers.is_empty()
}

/// Whether the given key and modifiers match a dismissal shortcut (Escape).
#[allow(dead_code)]
pub fn is_dismiss_shortcut(key: &Key, modifiers: Modifiers) -> bool {
    is_escape(key, modifiers)
}

/// Checks if any text input field is capturing keyboard input.
///
/// This is used to prevent global shortcuts from firing while the user
/// is typing in a text field. The desktop app has several text inputs:
/// - Search/replace fields (apps in search_bar)
/// - Timing fields (start/end in editor panel)
/// - OCR panel fields (language, start time, cue duration)
/// - AI panel fields (endpoint, model, credential, source, target)
/// - Preferences panel fields (autosave, shortcuts, validation, language)
/// - Batch panel fields (output dir, target format)
#[allow(dead_code)]
pub fn is_text_input_capturing(search_active: bool, ai_busy: bool) -> bool {
    // When the search bar has text, it captures input
    // When AI is busy, some inputs may be disabled but still capture
    search_active || ai_busy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissed_targets_none_when_all_panels_closed() {
        let panels = PanelStates::closed();
        assert_eq!(dismissal_target(panels), WhichPanel::None);
    }

    #[test]
    fn dismissed_targets_issues_when_only_issues_open() {
        let panels = PanelStates {
            issues: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Issues);
    }

    #[test]
    fn dismissed_targets_preferences_first_priority() {
        // When multiple panels are open, preferences has highest priority
        let panels = PanelStates {
            preferences: true,
            batch: true,
            ai: true,
            speech: true,
            ocr: true,
            media: true,
            issues: true,
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Preferences);
    }

    #[test]
    fn dismissed_targets_batch_over_others() {
        let panels = PanelStates {
            preferences: false,
            batch: true,
            issues: false,
            ai: true,
            speech: true,
            ocr: true,
            media: true,
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Batch);
    }

    #[test]
    fn dismissed_targets_media_before_issues() {
        let panels = PanelStates {
            preferences: false,
            batch: false,
            issues: true,
            ai: false,
            speech: false,
            ocr: false,
            media: true,
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Media);
    }

    #[test]
    fn dismissal_target_gives_issues_priority_over_none() {
        let panels = PanelStates {
            issues: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Issues);
    }

    #[test]
    fn is_escape_detects_escaping_key() {
        use iced::keyboard::Modifiers;

        let escape = Key::Named(iced::keyboard::key::Named::Escape);

        // Bare Escape is dismissal
        assert!(is_escape(&escape, Modifiers::empty()));

        // Escape with modifiers is NOT dismissal
        assert!(!is_escape(&escape, Modifiers::COMMAND));
        assert!(!is_escape(&escape, Modifiers::SHIFT));
        assert!(!is_escape(&escape, Modifiers::ALT));
        assert!(!is_escape(&escape, Modifiers::COMMAND | Modifiers::SHIFT));
    }

    #[test]
    fn is_escape_rejects_non_escape_keys() {
        use iced::keyboard::Modifiers;

        let key = Key::Character("a".into());
        assert!(!is_escape(&key, Modifiers::empty()));

        let key = Key::Character("s".into());
        assert!(!is_escape(&key, Modifiers::COMMAND));
        assert!(!is_escape(&key, Modifiers::empty()));
    }

    #[test]
    fn dismissal_target_orders_panels_by_priority() {
        // Preferences has highest priority (appears first in view)
        let all_panels = PanelStates {
            preferences: true,
            batch: true,
            ai: true,
            speech: true,
            ocr: true,
            media: true,
            issues: true,
        };

        // With all panels open, preferences should be dismissed first
        assert_eq!(dismissal_target(all_panels), WhichPanel::Preferences);
    }

    #[test]
    fn panel_states_any_open_detects_open_panels() {
        let closed = PanelStates::closed();
        assert!(!closed.any_open());

        let has_issues = PanelStates {
            issues: true,
            ..PanelStates::closed()
        };
        assert!(has_issues.any_open());

        let has_preferences = PanelStates {
            preferences: true,
            ..PanelStates::closed()
        };
        assert!(has_preferences.any_open());
    }

    #[test]
    fn is_text_input_capturing_detects_active_inputs() {
        // No inputs active
        assert!(!is_text_input_capturing(false, false));

        // Search active
        assert!(is_text_input_capturing(true, false));

        // AI busy (prevents some inputs from working)
        // Note: this helper currently assumes ai_busy implies input issues
        // which may need refinement based on actual UI state
    }

    #[test]
    fn is_dismiss_shortcut_wraps_is_escape() {
        use iced::keyboard::Modifiers;

        let escape = Key::Named(iced::keyboard::key::Named::Escape);

        assert!(is_dismiss_shortcut(&escape, Modifiers::empty()));
        assert!(!is_dismiss_shortcut(&escape, Modifiers::COMMAND));
        assert!(!is_dismiss_shortcut(
            &Key::Character("w".into()),
            Modifiers::empty()
        ));
    }

    #[test]
    fn panel_states_detects_each_panel() {
        // Test each panel can be detected as open
        let prefs = PanelStates {
            preferences: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(prefs), WhichPanel::Preferences);

        let batch = PanelStates {
            batch: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(batch), WhichPanel::Batch);

        let ai = PanelStates {
            ai: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(ai), WhichPanel::Ai);

        let ocr = PanelStates {
            ocr: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(ocr), WhichPanel::Ocr);

        let speech = PanelStates {
            speech: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(speech), WhichPanel::Speech);

        let media = PanelStates {
            media: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(media), WhichPanel::Media);

        let issues = PanelStates {
            issues: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(issues), WhichPanel::Issues);
    }

    #[test]
    fn which_panel_none_is_not_dismissal() {
        let closed = PanelStates::closed();
        assert_eq!(dismissal_target(closed), WhichPanel::None);
    }
}
