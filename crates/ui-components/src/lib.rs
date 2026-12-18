//! # UI components
//!
//! Cross-platform UI widgets and components for the subtitle editor interface.
//!
//! ## Interface contract
//! - Reusable UI building blocks (tables, forms, file browsers)
//! - No GUI framework dependency at this level (the `desktop` or `cli` binaries
//!   choose the framework: e.g. `eframe`, `iced`, `slint`)
//! - Accessible design (high contrast, keyboard navigation)
//!
//! These types carry data, not behaviour: they hold what a grid or a dialog
//! shows, and never touch the subtitle editing workflows themselves.

use core::{FormatId, Paragraph, TimeCode};
use std::fmt;

/// Longest text a grid row keeps before it is truncated for display.
pub const ROW_TEXT_TRUNCATE_AT: usize = 100;

/// A table row representing a subtitle paragraph in a UI grid.
///
/// This is a data-carrying struct; the actual rendering is handled by the chosen
/// GUI framework.
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphTableRow {
    /// Paragraph number (1-based display number).
    pub number: i32,
    /// Start time code.
    pub start_time: TimeCodeDisplay,
    /// End time code.
    pub end_time: TimeCodeDisplay,
    /// Displayed text (truncated if too long for column).
    pub text: String,
    /// Style/actor hints.
    pub extra: String,
}

impl ParagraphTableRow {
    /// Build a row from a `core::Paragraph`, truncating the text for display.
    pub fn from_paragraph(paragraph: &Paragraph) -> Self {
        Self {
            number: paragraph.number,
            start_time: TimeCodeDisplay::from_time_code(&paragraph.start_time),
            end_time: TimeCodeDisplay::from_time_code(&paragraph.end_time),
            text: truncate(&paragraph.text, ROW_TEXT_TRUNCATE_AT),
            extra: paragraph.style.clone(),
        }
    }
}

/// Truncate text to at most `limit` characters, marking the cut with an ellipsis.
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{kept}...")
}

/// A human-readable time code display, matching the C# `TimeCode.ToString()` format.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeCodeDisplay {
    /// Internal milliseconds value.
    pub total_milliseconds: f64,
}

impl TimeCodeDisplay {
    /// Create a `TimeCodeDisplay` from a `core::TimeCode`.
    pub fn from_time_code(time_code: &TimeCode) -> Self {
        Self {
            total_milliseconds: time_code.total_milliseconds,
        }
    }
}

impl fmt::Display for TimeCodeDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Same format as core::TimeCode Display: HH:MM:SS,ms
        let total = self.total_milliseconds.trunc();
        let ms = total.rem_euclid(1000.0);
        let sec = (total / 1000.0).rem_euclid(60.0);
        let min = (total / 60000.0).rem_euclid(60.0);
        let hours = (total / 3600000.0).min(9999.0);

        write!(
            f,
            "{:02}:{:02}:{:02},{:03}",
            hours as i64, min as i64, sec as i64, ms as i64
        )
    }
}

pub mod locale;
pub mod rtl;

/// A file filter for subtitle format selection in file open/save dialogs.
#[derive(Clone, Debug)]
pub struct SubtitleFormatFilter {
    /// Human-readable filter name (e.g. "SubRip (*.srt)").
    pub name: String,
    /// File extensions, without leading dots, separated by spaces (e.g. "srt").
    pub extensions: String,
}

impl SubtitleFormatFilter {
    /// Create a filter from a `core::FormatId`.
    pub fn from_format_id(format: &FormatId) -> Self {
        Self {
            name: format!("{} (*.{})", format.name, format.extension),
            extensions: format.extension.clone(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::{FormatId, Paragraph, TimeCode};

    fn row() -> ParagraphTableRow {
        ParagraphTableRow::from_paragraph(&Paragraph::new(
            1,
            "Hello",
            TimeCode::new(1000.0),
            TimeCode::new(4000.0),
        ))
    }

    #[test]
    fn a_row_carries_the_paragraph_it_was_built_from() {
        let row = row();
        assert_eq!(row.number, 1);
        assert_eq!(row.text, "Hello");
        assert_eq!(row.start_time.total_milliseconds, 1000.0);
        assert_eq!(row.end_time.total_milliseconds, 4000.0);
    }

    #[test]
    fn a_time_code_display_matches_the_core_format() {
        let display = TimeCodeDisplay::from_time_code(&TimeCode::new(3_599_999.0));
        assert_eq!(display.to_string(), "00:59:59,999");
        assert_eq!(
            TimeCodeDisplay::from_time_code(&TimeCode::new(1000.0)).to_string(),
            "00:00:01,000"
        );
    }

    #[test]
    fn a_long_text_is_truncated_for_the_row() {
        let long: String = "a".repeat(ROW_TEXT_TRUNCATE_AT + 10);
        let row = ParagraphTableRow::from_paragraph(&Paragraph::new(
            1,
            long,
            TimeCode::new(0.0),
            TimeCode::new(0.0),
        ));

        assert_eq!(row.text.chars().count(), ROW_TEXT_TRUNCATE_AT + 3);
        assert!(row.text.ends_with("..."));
    }

    #[test]
    fn a_short_text_is_left_alone() {
        assert_eq!(row().text, "Hello");
    }

    #[test]
    fn a_file_filter_names_the_format_and_its_extension() {
        let filter = SubtitleFormatFilter::from_format_id(&FormatId::new(
            "SubRip".to_string(),
            "srt".to_string(),
        ));
        assert_eq!(filter.name, "SubRip (*.srt)");
        assert_eq!(filter.extensions, "srt");
    }
}
