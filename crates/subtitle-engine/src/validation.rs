//! Timing and text checks over a subtitle document.
//!
//! The rules mirror the defaults of the C# application's rule profile: 25
//! characters per second, 43 characters per line, two lines, a one-second
//! minimum display time and an eight-second maximum. They are a validation
//! surface, not an auto-fixer: nothing here changes the subtitle.
//!
//! Documented limits:
//!
//! - characters are counted as Unicode grapheme clusters after tags are
//!   removed, so a base letter and its diacritics count once; the C# calculator
//!   has selectable strategies (no-space, CJK, Arabic diacritics ignored) and
//!   this port implements the default `CalcAll` shape only;
//! - the gap check compares neighbouring paragraphs in document order, not
//!   cues sorted by start time, because a document whose order is wrong is
//!   itself a defect a reader should see;
//! - the rules are a fixed default set; the desktop shell does not yet expose
//!   a preferences editor for them.

use std::collections::HashMap;

use core::Subtitle;
use subtitle_formats::text::{remove_ssa_tags, strip_html_tags};
use unicode_segmentation::UnicodeSegmentation;

/// The thresholds a document is checked against.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationRules {
    /// The most characters a viewer should read per second.
    pub max_characters_per_second: f64,
    /// The most grapheme clusters one line should hold.
    pub max_line_length: usize,
    /// The most lines one cue should hold.
    pub max_lines: usize,
    /// The shortest acceptable display time, in milliseconds.
    pub min_duration_ms: f64,
    /// The longest acceptable display time, in milliseconds.
    pub max_duration_ms: f64,
    /// The smallest acceptable gap between neighbouring cues, in milliseconds.
    pub min_gap_ms: f64,
}

impl Default for ValidationRules {
    fn default() -> Self {
        Self {
            max_characters_per_second: 25.0,
            max_line_length: 43,
            max_lines: 2,
            min_duration_ms: 1_000.0,
            max_duration_ms: 8_000.0,
            min_gap_ms: 0.0,
        }
    }
}

/// How serious one finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationSeverity {
    /// A timing conflict or a cue that cannot be displayed as written.
    Error,
    /// A quality rule that the editor reports but does not block.
    Warning,
}

/// What one finding is about.
#[derive(Clone, Debug, PartialEq)]
pub enum ValidationIssueKind {
    /// The cue has no visible text after tags are removed.
    EmptyText,
    /// The end time is before the start time.
    NegativeDuration { milliseconds: f64 },
    /// The cue is shorter than the configured minimum.
    TooShort { milliseconds: f64, minimum: f64 },
    /// The cue is longer than the configured maximum.
    TooLong { milliseconds: f64, maximum: f64 },
    /// The cue starts before the previous cue ends.
    Overlap { milliseconds: f64 },
    /// The cue starts too soon after the previous cue ends.
    GapTooSmall { milliseconds: f64, minimum: f64 },
    /// The cue has more lines than the configured maximum.
    TooManyLines { lines: usize, maximum: usize },
    /// One line has more grapheme clusters than the configured maximum.
    LineTooLong {
        line: usize,
        length: usize,
        maximum: usize,
    },
    /// The reading speed is above the configured maximum.
    ReadingSpeed {
        characters_per_second: f64,
        maximum: f64,
    },
    /// The visible text repeats an earlier cue.
    DuplicateText { earlier_number: i32 },
}

impl ValidationIssueKind {
    /// The severity this kind always carries.
    pub const fn severity(&self) -> ValidationSeverity {
        match self {
            Self::NegativeDuration { .. } | Self::Overlap { .. } => ValidationSeverity::Error,
            Self::EmptyText
            | Self::TooShort { .. }
            | Self::TooLong { .. }
            | Self::GapTooSmall { .. }
            | Self::TooManyLines { .. }
            | Self::LineTooLong { .. }
            | Self::ReadingSpeed { .. }
            | Self::DuplicateText { .. } => ValidationSeverity::Warning,
        }
    }
}

/// One finding, tied to the cue that produced it.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationIssue {
    /// Zero-based index into [`Subtitle::paragraphs`].
    pub paragraph_index: usize,
    /// The cue's own number, which is what the user sees.
    pub paragraph_number: i32,
    /// What is wrong.
    pub kind: ValidationIssueKind,
}

impl ValidationIssue {
    /// The severity of this finding.
    pub const fn severity(&self) -> ValidationSeverity {
        self.kind.severity()
    }

    /// A sentence a user can read, without a UI toolkit.
    pub fn message(&self) -> String {
        let number = self.paragraph_number;
        match &self.kind {
            ValidationIssueKind::EmptyText => format!("Cue {number} has no visible text"),
            ValidationIssueKind::NegativeDuration { milliseconds } => {
                format!("Cue {number} ends {milliseconds:.0} ms before it starts")
            }
            ValidationIssueKind::TooShort {
                milliseconds,
                minimum,
            } => format!("Cue {number} is {milliseconds:.0} ms long (minimum {minimum:.0} ms)"),
            ValidationIssueKind::TooLong {
                milliseconds,
                maximum,
            } => format!("Cue {number} is {milliseconds:.0} ms long (maximum {maximum:.0} ms)"),
            ValidationIssueKind::Overlap { milliseconds } => {
                format!("Cue {number} overlaps the previous cue by {milliseconds:.0} ms")
            }
            ValidationIssueKind::GapTooSmall {
                milliseconds,
                minimum,
            } => format!(
                "Cue {number} starts {milliseconds:.0} ms after the previous cue (minimum gap {minimum:.0} ms)"
            ),
            ValidationIssueKind::TooManyLines { lines, maximum } => {
                format!("Cue {number} has {lines} lines (maximum {maximum})")
            }
            ValidationIssueKind::LineTooLong {
                line,
                length,
                maximum,
            } => format!("Cue {number} line {line} has {length} characters (maximum {maximum})"),
            ValidationIssueKind::ReadingSpeed {
                characters_per_second,
                maximum,
            } => format!(
                "Cue {number} reads at {characters_per_second:.1} characters per second (maximum {maximum:.1})"
            ),
            ValidationIssueKind::DuplicateText { earlier_number } => {
                format!("Cue {number} repeats the text of cue {earlier_number}")
            }
        }
    }
}

/// Check a subtitle against the default rules.
pub fn validate(subtitle: &Subtitle) -> Vec<ValidationIssue> {
    validate_with(subtitle, &ValidationRules::default())
}

/// Check a subtitle against explicit rules.
///
/// Findings are ordered by paragraph, then by the order the checks run:
/// duration, spacing, emptiness, line shape, reading speed and duplication.
pub fn validate_with(subtitle: &Subtitle, rules: &ValidationRules) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut first_text: HashMap<String, i32> = HashMap::new();
    let mut previous_end: Option<f64> = None;

    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        if paragraph.is_comment {
            continue;
        }
        let number = paragraph.number;
        let start = paragraph.start_time.total_milliseconds();
        let end = paragraph.end_time.total_milliseconds();
        let duration = end - start;

        if duration < 0.0 {
            issues.push(issue(
                index,
                number,
                ValidationIssueKind::NegativeDuration {
                    milliseconds: -duration,
                },
            ));
        } else {
            if duration < rules.min_duration_ms {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::TooShort {
                        milliseconds: duration,
                        minimum: rules.min_duration_ms,
                    },
                ));
            }
            if duration > rules.max_duration_ms {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::TooLong {
                        milliseconds: duration,
                        maximum: rules.max_duration_ms,
                    },
                ));
            }
        }

        if let Some(previous_end) = previous_end {
            if start < previous_end {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::Overlap {
                        milliseconds: previous_end - start,
                    },
                ));
            } else if start - previous_end < rules.min_gap_ms {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::GapTooSmall {
                        milliseconds: start - previous_end,
                        minimum: rules.min_gap_ms,
                    },
                ));
            }
        }
        previous_end = Some(end);

        let text = visible_text(&paragraph.text);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            issues.push(issue(index, number, ValidationIssueKind::EmptyText));
            continue;
        }

        let lines: Vec<&str> = text.lines().collect();
        if lines.len() > rules.max_lines {
            issues.push(issue(
                index,
                number,
                ValidationIssueKind::TooManyLines {
                    lines: lines.len(),
                    maximum: rules.max_lines,
                },
            ));
        }
        for (line_index, line) in lines.iter().enumerate() {
            let length = grapheme_count(line);
            if length > rules.max_line_length {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::LineTooLong {
                        line: line_index + 1,
                        length,
                        maximum: rules.max_line_length,
                    },
                ));
            }
        }

        if duration > 0.0 {
            let characters = grapheme_count(trimmed);
            let characters_per_second = characters as f64 / (duration / 1_000.0);
            if characters_per_second > rules.max_characters_per_second {
                issues.push(issue(
                    index,
                    number,
                    ValidationIssueKind::ReadingSpeed {
                        characters_per_second,
                        maximum: rules.max_characters_per_second,
                    },
                ));
            }
        }

        let key = trimmed.to_string();
        if let Some(earlier_number) = first_text.get(&key) {
            issues.push(issue(
                index,
                number,
                ValidationIssueKind::DuplicateText {
                    earlier_number: *earlier_number,
                },
            ));
        } else {
            first_text.insert(key, number);
        }
    }

    issues
}

fn issue(index: usize, number: i32, kind: ValidationIssueKind) -> ValidationIssue {
    ValidationIssue {
        paragraph_index: index,
        paragraph_number: number,
        kind,
    }
}

/// The visible text of a cue: SSA override blocks and HTML tags removed,
/// `\N`/`\h` normalized.
///
/// This is the C# default count's tag handling: only `{\...}` blocks (and Kara
/// Effector blocks) are overrides, so a literal `{hello}` stays as text, and a
/// pure ASS drawing is not dropped here. The drawing is not rendered text, but
/// the C# calculator counts it and this port does not silently diverge.
fn visible_text(text: &str) -> String {
    strip_html_tags(&remove_ssa_tags(text, false, false))
}

/// Count the text elements a reader sees, not bytes and not UTF-16 units.
fn grapheme_count(text: &str) -> usize {
    text.graphemes(true)
        .filter(|grapheme| {
            !grapheme.chars().all(|character| {
                character.is_control()
                    || matches!(
                        character,
                        '\u{200B}'
                            | '\u{200E}'
                            | '\u{200F}'
                            | '\u{202A}'..='\u{202E}'
                            | '\u{2060}'
                            | '\u{2066}'..='\u{2069}'
                            | '\u{FEFF}'
                    )
            })
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    fn paragraph(number: i32, text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start), TimeCode::new(end))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    #[test]
    fn a_clean_document_has_no_findings() {
        let document = subtitle(vec![
            paragraph(1, "Hello there", 0.0, 2_000.0),
            paragraph(2, "Second line", 2_000.0, 4_000.0),
        ]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn an_overlap_is_an_error_with_the_measured_milliseconds() {
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 1_500.0, 3_500.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity(), ValidationSeverity::Error);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::Overlap {
                milliseconds: 500.0
            }
        );
        assert!(issues[0].message().contains("overlaps"));
    }

    #[test]
    fn a_short_and_a_long_cue_are_warnings() {
        let document = subtitle(vec![
            paragraph(1, "Short", 0.0, 500.0),
            paragraph(2, "Long", 1_000.0, 10_000.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::TooShort {
                milliseconds: 500.0,
                minimum: 1_000.0
            }
        );
        assert_eq!(
            issues[1].kind,
            ValidationIssueKind::TooLong {
                milliseconds: 9_000.0,
                maximum: 8_000.0
            }
        );
        assert!(
            issues
                .iter()
                .all(|issue| issue.severity() == ValidationSeverity::Warning)
        );
    }

    #[test]
    fn a_negative_duration_is_an_error_not_a_short_cue() {
        let document = subtitle(vec![paragraph(1, "Backwards", 2_000.0, 1_000.0)]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::NegativeDuration {
                milliseconds: 1_000.0
            }
        );
        assert_eq!(issues[0].severity(), ValidationSeverity::Error);
    }

    #[test]
    fn a_configured_gap_flags_two_cues_that_are_too_close() {
        let rules = ValidationRules {
            min_gap_ms: 100.0,
            ..ValidationRules::default()
        };
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_100.0, 4_000.0),
        ]);
        assert!(validate_with(&document, &rules).is_empty());

        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_050.0, 3_900.0),
        ]);
        let closer = ValidationRules {
            min_gap_ms: 60.0,
            ..ValidationRules::default()
        };
        let issues = validate_with(&document, &closer);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::GapTooSmall {
                milliseconds: 50.0,
                minimum: 60.0
            }
        );
    }

    #[test]
    fn tags_do_not_count_toward_line_length_or_reading_speed() {
        let document = subtitle(vec![paragraph(
            1,
            "<i>Hello</i> {\\an8}there",
            0.0,
            2_000.0,
        )]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn an_override_only_cue_is_empty() {
        let document = subtitle(vec![paragraph(1, "{\\an8}", 0.0, 2_000.0)]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, ValidationIssueKind::EmptyText);
    }

    #[test]
    fn a_literal_brace_block_is_still_text() {
        // The C# default count removes ASSA override blocks, not every brace
        // block: "{hello}" is visible text in a non-ASSA document.
        let document = subtitle(vec![paragraph(1, "{hello}", 0.0, 2_000.0)]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn three_lines_and_a_long_line_are_reported() {
        let document = subtitle(vec![paragraph(1, "one\ntwo\nthree", 0.0, 3_000.0)]);
        let issues = validate(&document);
        assert!(issues.contains(&issue(
            0,
            1,
            ValidationIssueKind::TooManyLines {
                lines: 3,
                maximum: 2
            }
        )));

        let line = "x".repeat(44);
        let document = subtitle(vec![paragraph(1, &line, 0.0, 3_000.0)]);
        let issues = validate(&document);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::LineTooLong {
                line: 1,
                length: 44,
                maximum: 43
            }
        );
    }

    #[test]
    fn arabic_is_counted_in_graphemes_not_bytes_or_utf16_units() {
        // 43 Arabic letters, each two bytes in UTF-8: a byte count would call
        // this long, a grapheme count must not.
        let arabic = "ا".repeat(43);
        assert_eq!(arabic.len(), 86);
        assert_eq!(grapheme_count(&arabic), 43);
        let document = subtitle(vec![paragraph(1, &arabic, 0.0, 3_000.0)]);
        assert!(
            validate(&document).is_empty(),
            "43 letters fit the line limit"
        );

        // A base letter with a combining mark is one text element.
        let combining = "a\u{0301}".repeat(43);
        assert_eq!(combining.chars().count(), 86);
        assert_eq!(grapheme_count(&combining), 43);
        let document = subtitle(vec![paragraph(1, &combining, 0.0, 3_000.0)]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn reading_speed_uses_the_visible_graphemes_and_the_duration() {
        let text = "x".repeat(100);
        let document = subtitle(vec![paragraph(1, &text, 0.0, 2_000.0)]);
        let issues = validate(&document);
        let speed = issues
            .iter()
            .find_map(|issue| match issue.kind {
                ValidationIssueKind::ReadingSpeed {
                    characters_per_second,
                    ..
                } => Some(characters_per_second),
                _ => None,
            })
            .expect("100 characters in two seconds is above 25 per second");
        assert!((speed - 50.0).abs() < 0.001);
    }

    #[test]
    fn a_custom_rule_appears_in_its_message() {
        let rules = ValidationRules {
            max_characters_per_second: 5.0,
            ..ValidationRules::default()
        };
        let document = subtitle(vec![paragraph(1, "twelve chars", 0.0, 1_000.0)]);
        let issues = validate_with(&document, &rules);
        let reading_speed = issues
            .iter()
            .find(|issue| matches!(issue.kind, ValidationIssueKind::ReadingSpeed { .. }))
            .expect("twelve characters in one second is above five per second");
        assert!(
            reading_speed.message().contains("maximum 5.0"),
            "{}",
            reading_speed.message()
        );
    }

    #[test]
    fn duplicate_text_points_at_the_first_cue() {
        let document = subtitle(vec![
            paragraph(1, "Same words", 0.0, 2_000.0),
            paragraph(2, "Same words", 2_000.0, 4_000.0),
            paragraph(3, "Same words", 4_000.0, 6_000.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::DuplicateText { earlier_number: 1 }
        );
        assert_eq!(
            issues[1].kind,
            ValidationIssueKind::DuplicateText { earlier_number: 1 }
        );
    }

    #[test]
    fn comments_are_not_checked() {
        let mut comment = paragraph(1, "", 0.0, 0.0);
        comment.is_comment = true;
        let document = subtitle(vec![comment]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn every_message_names_the_cue_and_the_problem() {
        let document = subtitle(vec![
            paragraph(1, &"x".repeat(50), 0.0, 500.0),
            paragraph(2, &"x".repeat(50), 400.0, 900.0),
        ]);
        for finding in validate(&document) {
            let message = finding.message();
            assert!(message.contains(&format!("Cue {}", finding.paragraph_number)));
            assert!(!message.is_empty());
        }
    }
}
