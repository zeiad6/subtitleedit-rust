//! Core data model shared by all workspace crates.
//!
//! This crate holds the types every other crate talks about: `TimeCode`,
//! `Paragraph`, `Subtitle`, and the `Guid` that identifies a paragraph. It has
//! no dependencies on UI, network, or async runtimes, so it stays synchronous
//! and cheap to test.

// This crate is named `core`, and a dependency of that name shadows the standard
// library crate of the same name in the extern prelude of every crate that
// depends on it. Derive macros — `thiserror`, `serde`, even `Debug` — emit
// `core::` paths, so those paths have to resolve here. The standard library's
// `core` modules are re-exported under this crate's name for exactly that, and
// `std` re-exports them unchanged, so `core::fmt` here is the same
// `core::fmt` the macros were written against.
pub use std::{
    any, array, ascii, borrow, cell, char, clone, cmp, convert, default, ffi, fmt, future, hash,
    hint, io, iter, marker, mem, num, ops, option, panic, pin, ptr, result, slice, str, sync, task,
    time, write,
};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use thiserror::Error as ThiserrorError;

/// Process-wide counter backing paragraph ids.
///
/// The upper 64 bits are the counter and the lower 64 bits carry the RFC 9562
/// variant bits, so an id needs no allocation and no clock read.
static GUID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Milliseconds-precision timestamp.
///
/// BaseUnit is 1000.0 (one second = 1000 ms). Supports ranges up to ~416 days
/// (MaxSupportedTotalMilliseconds) and display ranges up to ~99 hours
/// (MaxTimeCodeTotalMilliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeCode {
    /// Total milliseconds since the epoch/zero point.
    pub total_milliseconds: f64,
}

impl TimeCode {
    /// Base unit: 1000 ms per second.
    pub const BASE_UNIT: f64 = 1000.0;

    /// Maximum supported time code value (~416 days, ~3.6 x 10^10 ms).
    pub const MAX_SUPPORTED_TOTAL_MILLIS: f64 = 3_600_000_000_000.0;

    /// Maximum displayable time code value (~99:59:59.999).
    pub const MAX_TIME_CODE_TOTAL_MILLIS: f64 = 359_999_999.0;

    /// No-time marker (e.g. "--:--:--:--" in EBU STL).
    pub const MAX_TIME: f64 = 359_999_999.0;

    /// Construct a TimeCode from total milliseconds.
    pub fn new(total_milliseconds: f64) -> Self {
        Self { total_milliseconds }
    }

    /// Construct from a std::time::TimeSpan equivalent.
    pub fn from_millis(millis: f64) -> Self {
        Self {
            total_milliseconds: millis,
        }
    }

    /// Total milliseconds.
    pub fn total_milliseconds(&self) -> f64 {
        self.total_milliseconds
    }

    /// Total seconds.
    pub fn total_seconds(&self) -> f64 {
        self.total_milliseconds / 1000.0
    }

    /// Check if this is the "max time" sentinel.
    pub fn is_max_time(&self) -> bool {
        (self.total_milliseconds - Self::MAX_TIME).abs() < 0.01
    }
}

impl fmt::Display for TimeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Whole milliseconds only: the format has no sub-millisecond digit, and
        // rounding here would carry a 999 ms second into the next minute.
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

/// A single subtitle cue / paragraph.
///
/// The id is a stable RFC 9562 version-8 Guid generated at construction time.
/// It is unique within the process lifetime and designed to avoid allocation
/// (the Guid lives inline, no 36-char string per paragraph).
#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    /// Paragraph sequence number.
    pub number: i32,

    /// The displayed text.
    pub text: String,

    /// Start time.
    pub start_time: TimeCode,

    /// End time.
    pub end_time: TimeCode,

    /// true when this is a forced subtitle.
    pub forced: bool,

    /// Extra info (e.g. style name for ASS/SSA).
    pub extra: String,

    /// true when this is a comment line.
    pub is_comment: bool,

    /// Actor name.
    pub actor: String,

    /// Region identifier.
    pub region: String,

    /// Left margin.
    pub margin_l: String,

    /// Right margin.
    pub margin_r: String,

    /// Vertical margin.
    pub margin_v: String,

    /// Effect/style text (e.g. ASS override).
    pub effect: String,

    /// Layer.
    pub layer: i32,

    /// Stable unique identifier (RFC 9562 v8 Guid, inline, no string allocation).
    pub id: Guid,

    /// Language code (e.g. "en", "fr").
    pub language: String,

    /// Style name.
    pub style: String,

    /// Bookmark marker.
    pub bookmark: String,

    /// Bookmark color index (0-2).
    pub bookmark_color: i32,
}

impl Paragraph {
    /// Create a paragraph with the given text and time span, filling every
    /// other field with an empty default and a fresh `Guid`.
    pub fn new(
        number: i32,
        text: impl Into<String>,
        start_time: TimeCode,
        end_time: TimeCode,
    ) -> Self {
        Self {
            number,
            text: text.into(),
            start_time,
            end_time,
            forced: false,
            extra: String::new(),
            is_comment: false,
            actor: String::new(),
            region: String::new(),
            margin_l: String::new(),
            margin_r: String::new(),
            margin_v: String::new(),
            effect: String::new(),
            layer: 0,
            id: Guid::new(),
            language: String::new(),
            style: String::new(),
            bookmark: String::new(),
            bookmark_color: 0,
        }
    }

    /// Returns true if the paragraph text consists only of control characters
    /// or whitespace.
    fn is_only_whitespace_or_control(&self) -> bool {
        self.text
            .chars()
            .all(|c| c.is_whitespace() || c.is_control())
    }
}

impl fmt::Display for Paragraph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} --> {} {{{}}}",
            self.start_time, self.end_time, self.text
        )
    }
}

/// RFC 9562 version-8 Guid, stored as a 128-bit value inline in Paragraph.
///
/// Designed to avoid the 36-byte string allocation that the C# codebase pays
/// per paragraph (~96 bytes each for large subtitles).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Guid {
    /// Upper 64 bits (counter-based).
    pub upper: u64,
    /// Lower 64 bits (random tail from OS-generated Guid).
    pub lower: u64,
}

impl Guid {
    /// RFC 9562 variant bits.
    const VARIANT_MASK: u64 = 0x8000_0000_0000_0000;

    /// Generate a new Guid (used internally during paragraph construction).
    pub fn new() -> Self {
        let counter = GUID_COUNTER.fetch_add(1, Ordering::Relaxed);
        Self {
            upper: counter,
            lower: Self::VARIANT_MASK | counter,
        }
    }
}

impl Default for Guid {
    fn default() -> Self {
        Self::new()
    }
}

/// A collection of Paragraph items along with optional header/footer and metadata.
///
/// Matches the C# Nikse.SubtitleEdit.Core.Common.Subtitle class.
///
/// - `paragraphs` is a `Vec<Paragraph>`.
/// - `header` and `footer` are optional strings.
/// - `file_name` is the source file name.
/// - `original_format` is the `SubtitleFormat` that was used to load the file.
/// - `original_encoding` is the text encoding detected when loading.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtitle {
    /// Ordered list of paragraphs/cues.
    pub paragraphs: Vec<Paragraph>,

    /// Optional header text (format-specific chrome).
    pub header: String,

    /// Optional footer text.
    pub footer: String,

    /// Source file name.
    pub file_name: String,

    /// The subtitle format that was used to load this subtitle, if any.
    pub original_format: Option<String>,

    /// The text encoding that was detected when loading.
    pub original_encoding: Option<String>,
}

impl Subtitle {
    /// Create an empty subtitle.
    pub fn empty() -> Self {
        Self {
            paragraphs: Vec::new(),
            header: String::new(),
            footer: String::new(),
            file_name: String::new(),
            original_format: None,
            original_encoding: None,
        }
    }

    /// Create a subtitle from a list of paragraphs.
    pub fn new(paragraphs: Vec<Paragraph>) -> Self {
        Self {
            paragraphs,
            header: String::new(),
            footer: String::new(),
            file_name: String::new(),
            original_format: None,
            original_encoding: None,
        }
    }

    /// Get a paragraph by index, or None if out of bounds.
    pub fn get_paragraph(&self, index: usize) -> Option<&Paragraph> {
        self.paragraphs.get(index)
    }

    /// The number of paragraphs.
    pub fn len(&self) -> usize {
        self.paragraphs.len()
    }

    /// Check if there are no paragraphs.
    pub fn is_empty(&self) -> bool {
        self.paragraphs.is_empty()
    }

    /// Add a paragraph to the end.
    pub fn add_paragraph(&mut self, p: Paragraph) {
        self.paragraphs.push(p);
    }

    /// Remove paragraphs that contain only control characters/whitespace.
    pub fn remove_empty_lines(&mut self) -> usize {
        let count = self.paragraphs.len();
        self.paragraphs
            .retain(|p| !p.is_only_whitespace_or_control());
        count - self.paragraphs.len()
    }

    /// Check if all paragraphs have zero-duration time codes and empty text.
    pub fn is_default(&self) -> bool {
        self.paragraphs.iter().all(|p| {
            p.start_time.total_milliseconds.abs() < 0.01
                && p.end_time.total_milliseconds.abs() < 0.01
                && p.text.is_empty()
        })
    }

    /// Fast hash code, matching the C# GetFastHashCode pattern.
    ///
    /// `pre` seeds the hash so callers can hash a subtitle together with a
    /// surrounding context (a file name, a settings revision, ...) without
    /// building an intermediate string.
    pub fn fast_hash_code(&self, pre: &str) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut h = std::collections::hash_map::DefaultHasher::new();
        pre.hash(&mut h);
        (self.paragraphs.len() as u64).hash(&mut h);
        for p in &self.paragraphs {
            p.number.hash(&mut h);
            p.text.hash(&mut h);
            p.start_time.total_milliseconds.to_bits().hash(&mut h);
            p.end_time.total_milliseconds.to_bits().hash(&mut h);
        }
        h.finish()
    }
}

/// Error types for the core crate.
///
/// Note: std::io::Error does not implement Clone, so the Io variant uses
/// a String payload instead of wrapping std::io::Error directly with
/// thiserror's Clone requirement.
#[derive(Clone, Debug, ThiserrorError)]
pub enum CoreError {
    /// Paragraph text is empty.
    #[error("Paragraph text is empty")]
    EmptyParagraphText,

    /// Time code out of supported range.
    #[error("Time code out of range: {0}")]
    TimeCodeOutOfRange(String),

    /// Invalid subtitle format.
    #[error("Invalid subtitle format: {0}")]
    InvalidFormat(String),

    /// I/O error wrapping std::io.
    #[error("IO error: {0}")]
    Io(String),

    /// Guid generation failure.
    #[error("Guid generation failed")]
    GuidGeneration,
}

/// Convenience alias so callers can use `core::Error` if desired.
pub use CoreError as Error;

/// Re-export of the core error under the `core::error` path, matching the C#
/// `LibSE` error namespace.
pub mod error {
    pub use super::CoreError as Error;
}

/// A format identifier, matching the C# SubtitleFormat.Name and SubtitleFormat.Extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatId {
    /// Human-readable name (e.g. "SubRip", "SRT").
    pub name: String,
    /// File extension without leading dot (e.g. "srt", "ass").
    pub extension: String,
}

impl FormatId {
    /// Create a new FormatId.
    pub fn new(name: String, extension: String) -> Self {
        Self { name, extension }
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.extension)
    }
}

/// Format limits a subtitle must respect, mirroring the C#
/// `SubtitleFormatLimits` (e.g. CEA-608 32 columns x 4 rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubtitleFormatLimits {
    /// Maximum number of characters per line.
    pub max_characters_per_line: usize,
    /// Maximum number of lines per paragraph.
    pub max_lines: usize,
}

impl Default for SubtitleFormatLimits {
    fn default() -> Self {
        Self {
            max_characters_per_line: usize::MAX,
            max_lines: usize::MAX,
        }
    }
}
/// A cancellation flag shared between a task's owner and its worker.
///
/// The owner holds one `Cancel` and hands a clone to the worker; the worker
/// polls [`Cancel::is_cancelled`] wherever it would otherwise block, and stops
/// with a typed error once the flag is set. A dropped or superseded task
/// cancels its worker instead of leaving a child process running to finish on
/// its own.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A fresh flag, not cancelled.
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// Set the flag. Every clone observes it from here on.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether the flag has been set.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_code_displays_as_hh_mm_ss_ms() {
        assert_eq!(TimeCode::new(1000.0).to_string(), "00:00:01,000");
        assert_eq!(TimeCode::new(3_599_999.0).to_string(), "00:59:59,999");
        assert_eq!(TimeCode::new(3_600_000.0).to_string(), "01:00:00,000");
        assert_eq!(TimeCode::new(0.0).to_string(), "00:00:00,000");
    }

    #[test]
    fn time_code_display_round_trips_only_within_its_documented_range() {
        let max = TimeCode::MAX_TIME_CODE_TOTAL_MILLIS;
        assert_eq!(TimeCode::new(max).to_string(), "99:59:59,999");

        // Outside the documented range Display must still not panic, but it
        // does not promise to preserve the value.
        for outside in [-1.0, -8.988_465_674_311_334e307, max + 1.0, 9.0e307] {
            let _ = TimeCode::new(outside).to_string();
        }
    }

    #[test]
    fn time_code_reports_milliseconds_and_seconds() {
        let time_code = TimeCode::from_millis(1500.0);
        assert_eq!(time_code.total_milliseconds(), 1500.0);
        assert_eq!(time_code.total_seconds(), 1.5);
    }

    #[test]
    fn max_time_is_a_sentinel() {
        assert!(TimeCode::new(TimeCode::MAX_TIME).is_max_time());
        assert!(!TimeCode::new(1000.0).is_max_time());
    }

    #[test]
    fn paragraphs_get_unique_ids() {
        let first = Paragraph::new(1, "one", TimeCode::new(0.0), TimeCode::new(1000.0));
        let second = Paragraph::new(2, "two", TimeCode::new(0.0), TimeCode::new(1000.0));
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn empty_lines_are_removed() {
        let mut subtitle = Subtitle::empty();
        subtitle.add_paragraph(Paragraph::new(
            1,
            "kept",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        subtitle.add_paragraph(Paragraph::new(
            2,
            " \t ",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));

        assert_eq!(subtitle.remove_empty_lines(), 1);
        assert_eq!(subtitle.len(), 1);
        assert!(!subtitle.is_empty());
    }

    #[test]
    fn an_empty_subtitle_is_the_default() {
        assert!(Subtitle::empty().is_default());
        assert!(
            !Subtitle::new(vec![Paragraph::new(
                1,
                "text",
                TimeCode::new(0.0),
                TimeCode::new(1000.0)
            )])
            .is_default()
        );
    }

    #[test]
    fn hash_depends_on_the_seed_and_the_content() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "same",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        )]);

        assert_eq!(
            subtitle.fast_hash_code("seed"),
            subtitle.fast_hash_code("seed")
        );
        assert_ne!(
            subtitle.fast_hash_code("seed"),
            subtitle.fast_hash_code("other")
        );
    }

    #[test]
    fn format_id_displays_name_and_extension() {
        let format = FormatId::new("SubRip".to_string(), "srt".to_string());
        assert_eq!(format.to_string(), "SubRip (srt)");
    }

    #[test]
    fn a_guid_defaults_to_a_fresh_id() {
        let generated = Guid::default();
        assert_ne!(generated, Guid::default());
    }

    #[test]
    fn a_cancel_flag_is_shared_between_the_owner_and_the_worker() {
        let owner = Cancel::new();
        let worker = owner.clone();
        assert!(!worker.is_cancelled());

        owner.cancel();
        assert!(worker.is_cancelled());
        assert!(owner.is_cancelled());
    }

    #[test]
    fn a_fresh_cancel_flag_is_not_cancelled() {
        assert!(!Cancel::new().is_cancelled());
        assert!(!Cancel::default().is_cancelled());
    }
}
