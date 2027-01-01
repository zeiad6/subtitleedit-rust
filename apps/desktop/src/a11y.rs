//! Keyboard accessibility helpers for the desktop shell.
//!
//! This module provides utilities for:
//! - Panel dismissal order (Escape key)
//! - Focus/traversal helpers for keyboard-only navigation
//! - Shortcut capture guards to prevent firing while text inputs are active

use iced::keyboard::{Key, Modifiers};
use iced::widget::Id;

use crate::preferences::ACTIONS;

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
    /// Whether the combined AI workspace panel is open.
    pub workspace: bool,
    /// Whether the update center panel is open.
    pub update_center: bool,
    /// Whether the spell-check panel is open.
    pub spellcheck: bool,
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
            workspace: false,
            update_center: false,
            spellcheck: false,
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
            || self.workspace
            || self.update_center
            || self.spellcheck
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
    /// Dismiss the combined AI workspace panel.
    Workspace,
    /// Dismiss the update center panel.
    UpdateCenter,
    /// Dismiss the spell-check panel.
    Spellcheck,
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
/// preferences > batch > workspace > update center > spell-check > ai > speech
/// > ocr > media > issues > none
///
/// This matches the `view()` function's conditional rendering order.
pub fn dismissal_target(panels: PanelStates) -> WhichPanel {
    // The order of checks determines priority (first match wins)
    // All returns Some(ClosePanel) - priority order is intentional
    if panels.preferences {
        WhichPanel::Preferences
    } else if panels.batch {
        WhichPanel::Batch
    } else if panels.workspace {
        WhichPanel::Workspace
    } else if panels.update_center {
        WhichPanel::UpdateCenter
    } else if panels.spellcheck {
        WhichPanel::Spellcheck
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

/// A text input in the explicit keyboard focus ring.
///
/// Iced 0.14 only makes text inputs focusable (buttons have no `Id` and no
/// focus state), so the ring names inputs and gives each one a stable
/// [`Id`] that `widget::operation::focus` can target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusTarget {
    /// The find field.
    Search,
    /// The replace field.
    Replacement,
    /// The cue text editor.
    Editor,
    /// The selected cue's start time field.
    TimingStart,
    /// The selected cue's end time field.
    TimingEnd,
    /// The preferences autosave field.
    PreferencesAutosave,
    /// The validation characters-per-second field.
    ValidationCps,
    /// The validation line-length field.
    ValidationLineLength,
    /// The validation maximum-lines field.
    ValidationLines,
    /// The validation minimum-duration field.
    ValidationMinDuration,
    /// The validation maximum-duration field.
    ValidationMaxDuration,
    /// The validation gap field.
    ValidationGap,
    /// One configurable shortcut field, by its index in [`ACTIONS`].
    Shortcut(usize),
    /// The batch output folder field.
    BatchOutputDir,
    /// The batch target format field.
    BatchTarget,
    /// The AI endpoint field.
    AiEndpoint,
    /// The AI model field.
    AiModel,
    /// The local llama-completion path field.
    AiLlamaBinary,
    /// The local GGUF model path field.
    AiLlamaModel,
    /// The AI credential variable field.
    AiCredential,
    /// The AI source language field.
    AiSource,
    /// The AI target language field.
    AiTarget,
    /// The AI token field.
    AiToken,
    /// The speech transcription model field.
    AsrModel,
    /// The speech transcription language field.
    AsrLanguage,
    /// The speech cue gap field.
    AsrGap,
    /// The synthesis text field.
    TtsText,
    /// The synthesis output path field.
    TtsOutput,
    /// The OCR language field.
    OcrLanguage,
    /// The OCR first-cue start field.
    OcrStart,
    /// The OCR per-line duration field.
    OcrDuration,
    /// The command palette search field.
    PaletteQuery,
    /// The update manifest URL field.
    UpdateUrl,
    /// The update trust-anchor field.
    UpdateTrustAnchor,
    /// The spell-check language field.
    SpellLanguage,
    /// The dictionary folder field.
    SpellFolder,
    /// The spell-checker binary field.
    SpellBinary,
    /// The misspelled word field for a new use-always pair.
    SpellUseAlwaysFrom,
    /// The replacement field for a new use-always pair.
    SpellUseAlwaysTo,
}

impl FocusTarget {
    /// The stable widget id this target is rendered with.
    pub fn id(self) -> Id {
        match self {
            Self::Search => Id::new("focus.search"),
            Self::Replacement => Id::new("focus.replace"),
            Self::Editor => Id::new("focus.editor"),
            Self::TimingStart => Id::new("focus.timing_start"),
            Self::TimingEnd => Id::new("focus.timing_end"),
            Self::PreferencesAutosave => Id::new("focus.preferences.autosave"),
            Self::ValidationCps => Id::new("focus.preferences.validation_cps"),
            Self::ValidationLineLength => Id::new("focus.preferences.validation_line_length"),
            Self::ValidationLines => Id::new("focus.preferences.validation_lines"),
            Self::ValidationMinDuration => Id::new("focus.preferences.validation_min_duration"),
            Self::ValidationMaxDuration => Id::new("focus.preferences.validation_max_duration"),
            Self::ValidationGap => Id::new("focus.preferences.validation_gap"),
            Self::Shortcut(index) => Id::from(format!("focus.preferences.shortcut.{index}")),
            Self::BatchOutputDir => Id::new("focus.batch.output_dir"),
            Self::BatchTarget => Id::new("focus.batch.target"),
            Self::AiEndpoint => Id::new("focus.ai.endpoint"),
            Self::AiModel => Id::new("focus.ai.model"),
            Self::AiLlamaBinary => Id::new("focus.ai.llama_binary"),
            Self::AiLlamaModel => Id::new("focus.ai.llama_model"),
            Self::AiCredential => Id::new("focus.ai.credential"),
            Self::AiSource => Id::new("focus.ai.source"),
            Self::AiTarget => Id::new("focus.ai.target"),
            Self::AiToken => Id::new("focus.ai.token"),
            Self::AsrModel => Id::new("focus.speech.model"),
            Self::AsrLanguage => Id::new("focus.speech.language"),
            Self::AsrGap => Id::new("focus.speech.gap"),
            Self::TtsText => Id::new("focus.speech.tts_text"),
            Self::TtsOutput => Id::new("focus.speech.tts_output"),
            Self::OcrLanguage => Id::new("focus.ocr.language"),
            Self::OcrStart => Id::new("focus.ocr.start"),
            Self::OcrDuration => Id::new("focus.ocr.cue_ms"),
            Self::PaletteQuery => Id::new("focus.palette.query"),
            Self::UpdateUrl => Id::new("focus.update.url"),
            Self::UpdateTrustAnchor => Id::new("focus.update.trust_anchor"),
            Self::SpellLanguage => Id::new("focus.spell.language"),
            Self::SpellFolder => Id::new("focus.spell.folder"),
            Self::SpellBinary => Id::new("focus.spell.binary"),
            Self::SpellUseAlwaysFrom => Id::new("focus.spell.use_always.from"),
            Self::SpellUseAlwaysTo => Id::new("focus.spell.use_always.to"),
        }
    }
}

/// The focus ring for the current layout, in reading order.
///
/// The base inputs are visible in every layout: the two search fields, the
/// cue editor, and the timing fields. A right-hand panel adds its own inputs
/// in top-to-bottom order; panels with no text inputs (media, workspace,
/// issues) add none.
pub fn focus_ring(open: WhichPanel) -> Vec<FocusTarget> {
    let mut ring = vec![
        FocusTarget::Search,
        FocusTarget::Replacement,
        FocusTarget::Editor,
        FocusTarget::TimingStart,
        FocusTarget::TimingEnd,
    ];
    match open {
        WhichPanel::Preferences => {
            ring.extend([
                FocusTarget::PreferencesAutosave,
                FocusTarget::ValidationCps,
                FocusTarget::ValidationLineLength,
                FocusTarget::ValidationLines,
                FocusTarget::ValidationMinDuration,
                FocusTarget::ValidationMaxDuration,
                FocusTarget::ValidationGap,
            ]);
            ring.extend((0..ACTIONS.len()).map(FocusTarget::Shortcut));
        }
        WhichPanel::Batch => {
            ring.extend([FocusTarget::BatchOutputDir, FocusTarget::BatchTarget]);
        }
        WhichPanel::Ai => {
            ring.extend([
                FocusTarget::AiEndpoint,
                FocusTarget::AiModel,
                FocusTarget::AiLlamaBinary,
                FocusTarget::AiLlamaModel,
                FocusTarget::AiCredential,
                FocusTarget::AiSource,
                FocusTarget::AiTarget,
                FocusTarget::AiToken,
            ]);
        }
        WhichPanel::Speech => {
            ring.extend([
                FocusTarget::AsrModel,
                FocusTarget::AsrLanguage,
                FocusTarget::AsrGap,
                FocusTarget::TtsText,
                FocusTarget::TtsOutput,
            ]);
        }
        WhichPanel::Ocr => {
            ring.extend([
                FocusTarget::OcrLanguage,
                FocusTarget::OcrStart,
                FocusTarget::OcrDuration,
            ]);
        }
        WhichPanel::UpdateCenter => {
            ring.extend([FocusTarget::UpdateUrl, FocusTarget::UpdateTrustAnchor]);
        }
        WhichPanel::Spellcheck => {
            ring.extend([
                FocusTarget::SpellLanguage,
                FocusTarget::SpellFolder,
                FocusTarget::SpellBinary,
                FocusTarget::SpellUseAlwaysFrom,
                FocusTarget::SpellUseAlwaysTo,
            ]);
        }
        WhichPanel::Workspace | WhichPanel::Media | WhichPanel::Issues | WhichPanel::None => {}
    }
    ring
}

/// Reverse the ring for right-to-left reading order.
///
/// The panel rows are laid out right-to-left, so the visual start is the
/// logical end. Keyboard traversal follows the same reading order.
pub fn ordered_focus_ring(ring: Vec<FocusTarget>, rtl: bool) -> Vec<FocusTarget> {
    if rtl {
        ring.into_iter().rev().collect()
    } else {
        ring
    }
}

/// The next target in the ring for Tab (`backwards` false) or Shift-Tab.
///
/// A target that is not in the ring (for example a field of a panel that was
/// just closed) starts traversal from the first target forward, or the last
/// target backward.
pub fn adjacent_target(
    ring: &[FocusTarget],
    current: Option<FocusTarget>,
    backwards: bool,
) -> Option<FocusTarget> {
    if ring.is_empty() {
        return None;
    }
    let index = current.and_then(|target| ring.iter().position(|item| *item == target));
    let next = match (index, backwards) {
        (Some(0), true) => ring.len() - 1,
        (Some(index), true) => index - 1,
        (Some(index), false) => (index + 1) % ring.len(),
        (None, false) => 0,
        (None, true) => ring.len() - 1,
    };
    ring.get(next).copied()
}

/// Where focus moves when a panel opens.
///
/// Panels with no text inputs return `None`; the shell leaves focus where it
/// was instead of moving it to a control that cannot receive it.
pub fn panel_entry_target(panel: WhichPanel) -> Option<FocusTarget> {
    match panel {
        WhichPanel::Preferences => Some(FocusTarget::PreferencesAutosave),
        WhichPanel::Batch => Some(FocusTarget::BatchOutputDir),
        WhichPanel::Ai => Some(FocusTarget::AiEndpoint),
        WhichPanel::Speech => Some(FocusTarget::AsrModel),
        WhichPanel::Ocr => Some(FocusTarget::OcrLanguage),
        WhichPanel::UpdateCenter => Some(FocusTarget::UpdateUrl),
        WhichPanel::Spellcheck => Some(FocusTarget::SpellLanguage),
        WhichPanel::Workspace | WhichPanel::Media | WhichPanel::Issues | WhichPanel::None => None,
    }
}

/// Whether a key press is Tab or Shift-Tab for the focus ring.
///
/// Returns `Some(false)` for forward Tab, `Some(true)` for backwards
/// Shift-Tab, and `None` for any modified key that belongs to a shortcut.
pub fn tab_direction(key: &Key, modifiers: Modifiers) -> Option<bool> {
    if !matches!(key, Key::Named(iced::keyboard::key::Named::Tab)) {
        return None;
    }
    if modifiers == Modifiers::empty() {
        Some(false)
    } else if modifiers == Modifiers::SHIFT {
        Some(true)
    } else {
        None
    }
}

/// Where focus returns after a blocking native picker closes.
///
/// The target that held focus before the dialog is restored when it is still
/// part of the active ring. A hidden target (or no target) falls back to the
/// cue editor, mirroring the panel-close landing.
pub fn dialog_return_target(saved: Option<FocusTarget>, open: WhichPanel) -> FocusTarget {
    let ring = focus_ring(open);
    match saved {
        Some(target) if ring.contains(&target) => target,
        _ => FocusTarget::Editor,
    }
}

/// Whether a key press is the skip-to-editor shortcut.
///
/// Bare F6 moves focus straight to the cue editor from anywhere in the
/// window, so keyboard and screen-reader users can bypass the controls above
/// the grid.
pub fn is_editor_skip_shortcut(key: &Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Named(iced::keyboard::key::Named::F6)) && modifiers.is_empty()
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
            workspace: true,
            update_center: true,
            spellcheck: true,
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
            workspace: true,
            update_center: true,
            spellcheck: true,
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
            workspace: false,
            update_center: false,
            spellcheck: false,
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
            workspace: true,
            update_center: true,
            spellcheck: true,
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

        let workspace = PanelStates {
            workspace: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(workspace), WhichPanel::Workspace);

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

        let update_center = PanelStates {
            update_center: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(update_center), WhichPanel::UpdateCenter);

        let spellcheck = PanelStates {
            spellcheck: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(spellcheck), WhichPanel::Spellcheck);
    }

    #[test]
    fn which_panel_none_is_not_dismissal() {
        let closed = PanelStates::closed();
        assert_eq!(dismissal_target(closed), WhichPanel::None);
    }

    #[test]
    fn workspace_sits_between_batch_and_ai_in_dismissal_order() {
        let panels = PanelStates {
            workspace: true,
            ai: true,
            speech: true,
            ..PanelStates::closed()
        };
        assert_eq!(dismissal_target(panels), WhichPanel::Workspace);
        assert!(
            PanelStates {
                workspace: true,
                ..PanelStates::closed()
            }
            .any_open()
        );
    }

    #[test]
    fn focus_ids_are_distinct_for_every_target() {
        let mut targets = vec![
            FocusTarget::Search,
            FocusTarget::Replacement,
            FocusTarget::Editor,
            FocusTarget::TimingStart,
            FocusTarget::TimingEnd,
            FocusTarget::PreferencesAutosave,
            FocusTarget::ValidationCps,
            FocusTarget::ValidationLineLength,
            FocusTarget::ValidationLines,
            FocusTarget::ValidationMinDuration,
            FocusTarget::ValidationMaxDuration,
            FocusTarget::ValidationGap,
            FocusTarget::BatchOutputDir,
            FocusTarget::BatchTarget,
            FocusTarget::AiEndpoint,
            FocusTarget::AiModel,
            FocusTarget::AiLlamaBinary,
            FocusTarget::AiLlamaModel,
            FocusTarget::AiCredential,
            FocusTarget::AiSource,
            FocusTarget::AiTarget,
            FocusTarget::AiToken,
            FocusTarget::AsrModel,
            FocusTarget::AsrLanguage,
            FocusTarget::AsrGap,
            FocusTarget::TtsText,
            FocusTarget::TtsOutput,
            FocusTarget::OcrLanguage,
            FocusTarget::OcrStart,
            FocusTarget::OcrDuration,
            FocusTarget::PaletteQuery,
            FocusTarget::UpdateUrl,
            FocusTarget::UpdateTrustAnchor,
            FocusTarget::SpellLanguage,
            FocusTarget::SpellFolder,
            FocusTarget::SpellBinary,
            FocusTarget::SpellUseAlwaysFrom,
            FocusTarget::SpellUseAlwaysTo,
        ];
        targets.extend((0..ACTIONS.len()).map(FocusTarget::Shortcut));
        let ids: std::collections::BTreeSet<String> = targets
            .iter()
            .map(|target| format!("{:?}", target.id()))
            .collect();
        assert_eq!(ids.len(), targets.len());
    }

    #[test]
    fn focus_ring_adds_only_the_open_panels_inputs() {
        let base = focus_ring(WhichPanel::None);
        assert_eq!(base.len(), 5);
        assert_eq!(focus_ring(WhichPanel::Media), base);
        assert_eq!(focus_ring(WhichPanel::Workspace), base);
        let prefs = focus_ring(WhichPanel::Preferences);
        assert!(prefs.contains(&FocusTarget::PreferencesAutosave));
        assert!(prefs.contains(&FocusTarget::Shortcut(0)));
        assert!(prefs.contains(&FocusTarget::Shortcut(ACTIONS.len() - 1)));
        let ai = focus_ring(WhichPanel::Ai);
        assert_eq!(
            &ai[base.len()..],
            &[
                FocusTarget::AiEndpoint,
                FocusTarget::AiModel,
                FocusTarget::AiLlamaBinary,
                FocusTarget::AiLlamaModel,
                FocusTarget::AiCredential,
                FocusTarget::AiSource,
                FocusTarget::AiTarget,
                FocusTarget::AiToken,
            ]
        );
        let speech = focus_ring(WhichPanel::Speech);
        assert!(speech.contains(&FocusTarget::TtsOutput));
        let ocr = focus_ring(WhichPanel::Ocr);
        assert_eq!(
            &ocr[base.len()..],
            &[
                FocusTarget::OcrLanguage,
                FocusTarget::OcrStart,
                FocusTarget::OcrDuration,
            ]
        );
        let update_center = focus_ring(WhichPanel::UpdateCenter);
        assert_eq!(
            &update_center[base.len()..],
            &[FocusTarget::UpdateUrl, FocusTarget::UpdateTrustAnchor]
        );
        let spellcheck = focus_ring(WhichPanel::Spellcheck);
        assert_eq!(
            &spellcheck[base.len()..],
            &[
                FocusTarget::SpellLanguage,
                FocusTarget::SpellFolder,
                FocusTarget::SpellBinary,
                FocusTarget::SpellUseAlwaysFrom,
                FocusTarget::SpellUseAlwaysTo,
            ]
        );
    }

    #[test]
    fn rtl_reverses_the_focus_ring() {
        let ltr = ordered_focus_ring(focus_ring(WhichPanel::Batch), false);
        let rtl = ordered_focus_ring(focus_ring(WhichPanel::Batch), true);
        let mut expected = ltr.clone();
        expected.reverse();
        assert_eq!(rtl, expected);
        assert_eq!(rtl.first(), ltr.last());
    }

    #[test]
    fn adjacent_target_wraps_forward_and_backward() {
        let ring = vec![
            FocusTarget::Search,
            FocusTarget::Editor,
            FocusTarget::TimingEnd,
        ];
        assert_eq!(
            adjacent_target(&ring, None, false),
            Some(FocusTarget::Search)
        );
        assert_eq!(
            adjacent_target(&ring, None, true),
            Some(FocusTarget::TimingEnd)
        );
        assert_eq!(
            adjacent_target(&ring, Some(FocusTarget::Search), false),
            Some(FocusTarget::Editor)
        );
        assert_eq!(
            adjacent_target(&ring, Some(FocusTarget::TimingEnd), false),
            Some(FocusTarget::Search)
        );
        assert_eq!(
            adjacent_target(&ring, Some(FocusTarget::Search), true),
            Some(FocusTarget::TimingEnd)
        );
        assert_eq!(
            adjacent_target(&ring, Some(FocusTarget::AiModel), false),
            Some(FocusTarget::Search),
            "a hidden target restarts at the first ring item"
        );
        assert_eq!(adjacent_target(&[], None, false), None);
    }

    #[test]
    fn tab_direction_accepts_only_bare_tab_and_shift_tab() {
        let tab = Key::Named(iced::keyboard::key::Named::Tab);
        assert_eq!(tab_direction(&tab, Modifiers::empty()), Some(false));
        assert_eq!(tab_direction(&tab, Modifiers::SHIFT), Some(true));
        assert_eq!(tab_direction(&tab, Modifiers::COMMAND), None);
        assert_eq!(tab_direction(&tab, Modifiers::ALT), None);
        assert_eq!(
            tab_direction(&Key::Character("a".into()), Modifiers::empty()),
            None
        );
    }

    #[test]
    fn editor_skip_shortcut_is_bare_f6() {
        let f6 = Key::Named(iced::keyboard::key::Named::F6);
        assert!(is_editor_skip_shortcut(&f6, Modifiers::empty()));
        assert!(!is_editor_skip_shortcut(&f6, Modifiers::COMMAND));
        assert!(!is_editor_skip_shortcut(
            &Key::Named(iced::keyboard::key::Named::F5),
            Modifiers::empty()
        ));
    }

    #[test]
    fn dialog_return_restores_a_visible_target_and_falls_back_to_the_editor() {
        assert_eq!(
            dialog_return_target(Some(FocusTarget::Search), WhichPanel::None),
            FocusTarget::Search
        );
        assert_eq!(
            dialog_return_target(Some(FocusTarget::AiEndpoint), WhichPanel::Ai),
            FocusTarget::AiEndpoint
        );
        assert_eq!(
            dialog_return_target(Some(FocusTarget::AiEndpoint), WhichPanel::None),
            FocusTarget::Editor,
            "a field of a closed panel is no longer focusable"
        );
        assert_eq!(
            dialog_return_target(None, WhichPanel::None),
            FocusTarget::Editor
        );
    }

    #[test]
    fn panel_entry_targets_exist_only_for_panels_with_inputs() {
        assert_eq!(
            panel_entry_target(WhichPanel::Preferences),
            Some(FocusTarget::PreferencesAutosave)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::Batch),
            Some(FocusTarget::BatchOutputDir)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::Ai),
            Some(FocusTarget::AiEndpoint)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::Speech),
            Some(FocusTarget::AsrModel)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::Ocr),
            Some(FocusTarget::OcrLanguage)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::UpdateCenter),
            Some(FocusTarget::UpdateUrl)
        );
        assert_eq!(
            panel_entry_target(WhichPanel::Spellcheck),
            Some(FocusTarget::SpellLanguage)
        );
        assert_eq!(panel_entry_target(WhichPanel::Workspace), None);
        assert_eq!(panel_entry_target(WhichPanel::Media), None);
        assert_eq!(panel_entry_target(WhichPanel::Issues), None);
    }
}
