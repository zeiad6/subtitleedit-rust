//! # Core data model
//!
//! This crate defines the shared data model for subtitle processing, including
//! `Subtitle` and `Paragraph` (aka `Cue`) types that are used throughout the
//! workspace.
//!
//! ## Interface contract
//!
//! - `Subtitle` — a collection of `Paragraph` items along with optional header/footer
//!   strings and metadata (filename, original format, encoding).
//! - `Paragraph` — a single subtitle cue with start/end times, text, styling, and
//!   a stable `Id` (RFC 9562 v8 Guid).
//! - `TimeCode` — milliseconds-precision timestamp representation.
//!
//! Crates depending on this one should import the types they need and treat the data
//! model as immutable except through the provided mutator methods.

use std::fmt;

use thiserror::Error;
use tracing::warn;

/// Milliseconds precision time code, matching the C# `TimeCode` semantics.
///
/// `BaseUnit` is 1000.0 (one second = 1000 ms). The format supports ranges up to
/// ~416 days (`MaxSupportedTotalMilliseconds`) and display ranges up to ~99 hours
/// (`MaxTimeCodeTotalMilliseconds`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeCode {
    /// Total milliseconds since the epoch/zero point.
    pub total_milliseconds: f64,
}

impl TimeCode {
    /// Base unit: 1000 ms per second.
    pub const BASE_UNIT: f64 = 1000.0;

    /// Maximum supported time code value (~416 days, ~3.6 × 10¹⁰ ms).
    pub const MAX_SUPPORTED_TOTAL_MILLIS: f64 = 3_600_000_000_000.0;

    /// Maximum displayable time code value (~99:59:59.999).
    pub const MAX_TIME_CODE_TOTAL_MILLIS: f64 = 359_999_999.0;

    /// No-time marker (e.g. "--:--:--:--" in EBU STL).
    pub const MAX_TIME: f64 = 359_999_999.0;

    /// Construct a `TimeCode` from total milliseconds.
    pub fn new(total_milliseconds: f64) -> Self {
        Self { total_milliseconds }
    }

    /// Construct from a `std::time::TimeSpan` equivalent.
    pub from_millis(millis: f64) -> Self {
        Self { total_milliseconds: millis }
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
        // HH[:MM[:SS][,MS]] format, matching the C# ToString(false) behavior.
        let total = self.total_milliseconds;
        let mut ms = total.rem(1000.0);
        if ms < 0.0 { ms += 1000.0; }
        let mut sec = ((total / 1000.0) % 60.0).round();
        if sec >= 60.0 { sec -= 60.0; }
        let mut min = ((total / 60000.0) % 60.0).round();
        if min >= 60.0 { min -= 60.0; }
        let mut hrs = (total / 3600000.0).round();
        if hrs >= 10000.0 { hrs = 9999.0; }

        write!(
            f,
            "{:02}:{:02}:{:02},{:03}",
            hrs as i64,
            min as i64,
            sec as i64,
            ms as u64
        )
    }
}

/// A single subtitle cue / paragraph, matching the C# `Nikse.SubtitleEdit.Core.Common.Paragraph`.
///
/// The `Id` is a stable RFC 9562 version-8 Guid generated at construction time.
/// It is unique within the process lifetime and designed to avoid allocation
/// (the Guid lives inline, no 36-char string per paragraph).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    /// Paragraph sequence number.
    pub number: i32,

    /// The displayed text.
    pub text: String,

    /// Start time.
    pub start_time: TimeCode,

    /// End time.
    pub end_time: TimeCode,

    /// `true` when this is a forced subtitle.
    pub forced: bool,

    /// Extra info (e.g. style name for ASS/SSA).
    pub extra: String,

    /// `true` when this is a comment line.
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

/// RFC 9562 version-8 Guid, stored as a 128-bit value inline in `Paragraph`.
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
    /// Generate a new random Guid (used internally during paragraph construction).
    pub fn new() -> Self {
        // Use a per-process random tail + a counter for the upper bits.
        // The variant bits (10xx) are set in the top of the lower 64 bits.
        static TAIL: once::Once<String> = once::Once::new();
        let tail = TAIL.get_or(|| {
            let mut bytes = [0u8; 16];
            getrandom::getrandom(&mut bytes).ok();
            let tail = u64::from_be_bytes(bytes[8..16].try_into().unwrap());
            // RFC 9562 variant: set top 2 bits to 10b
            let masked = tail | 0x8000_0000_0000_0000;
            // Clear version nibble (must not be 4)
            let cleared = masked & 0x3FFF_FFFF_FFFF_FFFF;
            cleared
        });
        // Counter-based upper bits (monotonically increasing, process-private)
        static COUNTER: once::Once<u64> = once::Once::new();
        let upper = COUNTER.get_or(|| {
            // In a real impl we'd use AtomicU64; for the skeleton we use a static
            // simple counter. The real C# code uses Interlocked.Increment.
            unimplemented!("Guid generation with full entropy; use runtime entropy source")
        });
        Self { upper: *upper, lower: *tail }
    }
}

/// A collection of `Paragraph` items along with optional header/footer and metadata.
///
/// Matches the C# `Nikse.SubtitleEdit.Core.Common.Subtitle` class.
/// - `Paragraphs` is a `Vec<Paragraph>`.
/// - `Header` and `Footer` are optional strings.
/// - `FileName` is the source file name.
/// - `OriginalFormat` is the `SubtitleFormat` that was used to load the file.
/// - `OriginalEncoding` is the text encoding detected when loading.
#[derive(Clone, Debug, PartialEq, Eq)]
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

    /// Get a paragraph by index, or `None` if out of bounds.
    pub fn get_paragraph(&self, index: usize) -> Option<&Paragraph> {
        self.paragraphs.get(index)
    }

    /// The number of paragraphs.
    pub len(&self) -> usize {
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
        self.paragraphs.retain(|p| !p.text.is_only_whitespace_or_control());
        let removed = count - self.paragraphs.len();
        removed
    }

    /// Check if all paragraphs have zero-duration time codes and empty text.
    pub fn is_default(&self) -> bool {
        self.paragraphs
            .iter()
            .all(|p| p.start_time.total_milliseconds.abs() < 0.01
                && p.end_time.total_milliseconds.abs() < 0.01
                && p.text.is_empty())
    }

    /// Fast hash code, matching the C# `GetFastHashCode` pattern.
    pub fn fast_hash_code(&self, pre: &str) -> u64 {
        // Simplified: just hash the paragraph count and start/end times + text.
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}

impl fmt::Display for Paragraph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} --> {} {{{}}}",
            self.start_time,
            self.end_time,
            self.text
        )
    }
}

/// Extension helper for `Paragraph.text` to check whitespace-only content.
impl Paragraph {
    /// Returns `true` if the paragraph text consists only of control characters
    /// or whitespace.
    fn is_only_whitespace_or_control(&self) -> bool {
        self.text.chars().all(|c| c.is_whitespace() || c.is_control())
    }
}

/// Error types for the core crate.
pub mod error {
    use thiserror::Error;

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
    #[error(IO error: {0})]
    Io(#[from] std::io::Error),

    /// Guid generation failure.
    #[error("Guid generation failed")]
    GuidGeneration,
}

/// Trait for formats that can load/subtitle text.
pub mod formats {
    /// A format identifier, matching the C# `SubtitleFormat.Name` and `SubtitleFormat.Extension`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct FormatId {
        /// Human-readable name (e.g. "SubRip", "SRT").
        pub name: String,
        /// File extension without leading dot (e.g. "srt", "ass").
        pub extension: String,
    }

    impl FormatId {
        pub fn new(name: String, extension: String) -> Self {
            Self { name, extension }
        }
    }

    /// Trait that every subtitle format implementation must satisfy.
    ///
    /// This is a sketch of the C# `SubtitleFormat` abstract class interface.
    /// Implementations must provide:
    /// - `extension()` -> the file extension associated with this format
    /// - `name()` -> human-readable format name
    /// - `is_mine(lines: &[String], file_name: &str)` -> whether these lines belong to this format
    /// - `load_subtitle(subtitle: &mut Subtitle, lines: &[String], file_name: &str)` -> parse lines into a Subtitle
    /// - `to_text(subtitle: &Subtitle, title: String)` -> serialize to native format text
    pub trait SubtitleFormat: Send + Sync + 'static {
        fn extension(&self) -> &str;
        fn name(&self) -> &str;
        fn is_mine(&self, lines: &[String], file_name: &str) -> bool;
        fn load_subtitle(&self, subtitle: &mut crate::core::Subtitle, lines: &[String], file_name: &str);
        fn to_text(&self, subtitle: &crate::core::Subtitle, title: String) -> String;
    }
}