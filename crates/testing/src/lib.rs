//! # Testing
//!
//! Test infrastructure for the subtitle-rust workspace: unit tests, CI-checks, and
//! end-to-end test helpers.
//!
//! ## Interface contract
//! - Test utilities for subtitle format round-tripping
//! - Test fixtures (sample subtitle data)
//! - Harness integration for `cargo test` and `cargo run`

use core::{Guid, Paragraph, Subtitle, TimeCode, error};
use std::path::Path;

/// A minimal subtitle file in SRT format for use in tests.
pub const SAMPLE_SRT: &str = "1\n00:00:01,000 --> 00:00:04,000\nHello world\n\n2\n00:00:05,000 --> 00:00:08,000\nGoodbye world\n";

/// A test fixture directory path relative to the workspace root.
pub const FIXTURES_DIR: &str = "crates/testing/fixtures";

/// Install a tracing subscriber for the workspace's tests.
///
/// Ignores a subscriber that is already installed, so a test binary can call it
/// in more than one test module.
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
}

/// Parse the sample SRT string into a `core::Subtitle`.
pub fn sample_subtitle() -> Subtitle {
    let mut subtitle = Subtitle::empty();
    subtitle.add_paragraph(Paragraph::new(
        1,
        "Hello world",
        TimeCode::new(1000.0),
        TimeCode::new(4000.0),
    ));
    subtitle.add_paragraph(Paragraph::new(
        2,
        "Goodbye world",
        TimeCode::new(5000.0),
        TimeCode::new(8000.0),
    ));
    subtitle
}

/// Report that a format round-trip has not been implemented yet.
///
/// Concrete format tests belong beside the format crate that implements them.
pub fn test_format_round_trip() {
    tracing::info!("Format round-trip test placeholder");
}

/// Load a subtitle from the given path, useful for integration tests.
///
/// No format registry is wired into this helper yet, so the call reports that
/// instead of returning an empty subtitle that would read as a valid file.
pub fn load_subtitle_from_path(_path: &Path) -> Result<Subtitle, error::Error> {
    Err(error::Error::InvalidFormat(
        "no format registry is wired into the testing helpers".to_string(),
    ))
}

/// Assert that two `core::Subtitle` values match, allowing minor
/// floating-point differences in time codes.
///
/// The ids are not compared: a paragraph id is generated when the paragraph is
/// built, so a second load of the same file produces different ids for the same
/// content. Comparing them would fail on every round-trip test.
pub fn assert_subtitles_eq(expected: &Subtitle, actual: &Subtitle) {
    assert_eq!(
        expected.paragraphs.len(),
        actual.paragraphs.len(),
        "paragraph count mismatch"
    );
    for (exp, act) in expected.paragraphs.iter().zip(actual.paragraphs.iter()) {
        assert_eq!(exp.number, act.number, "number mismatch");
        assert_eq!(exp.text, act.text, "text mismatch");
        assert!(
            (exp.start_time.total_milliseconds - act.start_time.total_milliseconds).abs() < 1.0,
            "start time mismatch: expected {:?}, got {:?}",
            exp.start_time,
            act.start_time
        );
        assert!(
            (exp.end_time.total_milliseconds - act.end_time.total_milliseconds).abs() < 1.0,
            "end time mismatch: expected {:?}, got {:?}",
            exp.end_time,
            act.end_time
        );
    }
}

/// A paragraph whose id is fixed, so a fixture can compare ids across runs.
pub fn paragraph_with_id(number: i32, text: &str, id: Guid) -> Paragraph {
    let mut paragraph = Paragraph::new(number, text, TimeCode::new(0.0), TimeCode::new(0.0));
    paragraph.id = id;
    paragraph
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_subtitle_matches_the_sample_file() {
        let subtitle = sample_subtitle();
        assert_eq!(subtitle.len(), 2);
        assert!(SAMPLE_SRT.contains("Hello world"));
        assert!(SAMPLE_SRT.contains("Goodbye world"));
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
    }

    #[test]
    fn the_comparison_accepts_a_sub_second_difference() {
        let expected = sample_subtitle();
        let mut actual = sample_subtitle();
        actual.paragraphs[0].start_time.total_milliseconds = 1000.5;
        actual.paragraphs[1].end_time.total_milliseconds = 7999.5;

        assert_subtitles_eq(&expected, &actual);
    }

    #[test]
    fn the_comparison_reports_a_real_difference() {
        let expected = sample_subtitle();
        let mut actual = sample_subtitle();
        actual.paragraphs[0].text = "Changed".to_string();

        let message = std::panic::catch_unwind(|| assert_subtitles_eq(&expected, &actual))
            .expect_err("the texts differ");
        let _ = message;
    }

    #[test]
    fn a_paragraph_with_a_fixed_id_is_reproducible() {
        let id = Guid::new();
        let paragraph = paragraph_with_id(1, "text", id);
        assert_eq!(paragraph.id, id);
        assert_eq!(paragraph.text, "text");
    }

    #[test]
    fn loading_without_a_registry_is_reported() {
        let error = load_subtitle_from_path(Path::new("a.srt")).expect_err("no registry");
        assert!(matches!(error, error::Error::InvalidFormat(_)));
    }
}
