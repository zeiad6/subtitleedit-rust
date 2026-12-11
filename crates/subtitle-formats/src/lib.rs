//! # Subtitle formats
//!
//! This crate defines the subtitle format system, including the `FormatId` data
//! structure and the `SubtitleFormat` trait that every subtitle format implementation
//! must satisfy.
//!
//! ## Interface contract
//!
//! The `SubtitleFormat` trait sketch mirrors the C# `Nikse.SubtitleEdit.Core.SubtitleFormat`
//! abstract class. Concrete format types (e.g. SRT, ASS, VTT) implement this trait
//! to provide detection (`is_mine`), loading (`load_subtitle`), and serialization
//! (`to_text`).
//!
//! ### Format detection
//!
//! `is_mine(lines, file_name)` should return `true` when the given text lines match
//! this format. Detection should be lightweight and not fully parse the file.
//!
//! ### Loading
//!
//! `load_subtitle` populates a `core::Subtitle` from the given lines.
//!
//! ### Serialization
//!
//! `to_text` converts a `core::Subtitle` back into the format's native text representation.
//!
//! ## Module layout
//!
//! - `lib.rs` — re-exports the `FormatId` struct and the `SubtitleFormat` trait,
//!   plus the `formats.rs` module.
//! - `formats.rs` — type stubs for a few core formats (SRT, ASS, VTT) showing the
//!   pattern for implementors.

use std::fmt;

use thiserror::Error;
use crate::core::{Subtitle, Paragraph, TimeCode, Guid, error};

/// A format identifier, matching the C# `SubtitleFormat.Name` and `SubtitleFormat.Extension`.
///
/// Used to categorize and look up subtitle formats by name or file extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatId {
    /// Human-readable name (e.g. "SubRip", "SRT", "ASS").
    pub name: String,
    /// File extension without leading dot (e.g. "srt", "ass", "vtt").
    pub extension: String,
}

impl FormatId {
    /// Create a new `FormatId`.
    pub fn new(name: String, extension: String) -> Self {
        Self { name, extension }
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.extension)
    }
}

/// Error returned when a format operation fails.
#[derive(Clone, Debug, thiserror::Error)]
pub enum FormatError {
    /// The format could not be detected from the given lines.
    #[error("Format not detected")]
    NotDetected,
    /// The format could not load the subtitle from the given lines.
    #[error("Load failed: {0}")]
    LoadFailed(String),
    /// The format could not serialize the subtitle to text.
    #[error("Serialize failed: {0}")]
    SerializeFailed(String),
}

/// Trait that every subtitle format implementation must satisfy.
///
/// This is a sketch of the C# `Nikse.SubtitleEdit.Core.SubtitleFormat` abstract class.
/// The C# type is abstract with virtual members; in Rust this is expressed as a trait.
/// Implementations must provide all five methods listed below.
///
/// The trait is `Send + Sync + 'static` because format instances are often shared
/// across threads (e.g. in the format detection cache).
pub trait SubtitleFormat: Send + Sync + 'static {
    /// The file extension associated with this format, without leading dot.
    ///
    /// E.g. `"srt"`, `"ass"`, `"vtt"`, `"sub"`.
    fn extension(&self) -> &str;

    /// Human-readable format name.
    ///
    /// E.g. `"SubRip"`, `"Advanced SubStation Alpha"`.
    fn name(&self) -> &str;

    /// Whether the given lines belong to this format.
    ///
    /// This is the Rust equivalent of the C# `IsMine(List<string> lines, string fileName)`.
    /// Detection should be lightweight — it must not fully parse the file, as it is called
    /// for every format when a subtitle file is opened (there are ~330 format types in the
    /// C# codebase).
    fn is_mine(&self, lines: &[String], file_name: &str) -> bool;

    /// Parse the given lines into a `core::Subtitle` instance.
    ///
    /// This is the Rust equivalent of the C# `LoadSubtitle(Subtitle subtitle, List<string> lines, string fileName)`.
    fn load_subtitle(&self, subtitle: &mut Subtitle, lines: &[String], file_name: &str) -> Result<(), FormatError>;

    /// Serialize the `core::Subtitle` back into the format's native text representation.
    ///
    /// This is the Rust equivalent of the C# `ToText(Subtitle subtitle, string title)`.
    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError>;
}

/// A module containing type stubs for core subtitle format implementations.
///
/// These are minimal skeletons that show the pattern for implementing the
/// `SubtitleFormat` trait. Concrete format parsers should be added to the
/// `subtitle-formats` crate or to the `subtitle-engine` crate as needed.
pub mod formats {
    /// SubRip (SRT) format skeleton.
    ///
    /// Detection typically looks for the `-->` arrow pattern or consecutive time
    /// code lines at the start of the file.
    #[derive(Debug)]
    pub struct Srt;

    impl crate::SubtitleFormat for Srt {
        fn extension(&self) -> &str { "srt" }
        fn name(&self) -> &str { "SubRip" }
        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines.iter().any(|l| l.contains("-->"))
        }
        fn load_subtitle(&self, subtitle: &mut crate::core::Subtitle, lines: &[String], _file_name: &str) -> Result<(), crate::FormatError> {
            // Minimal skeleton: delegate to a proper parser later.
            todo!("SRT loading not yet implemented")
        }
        fn to_text(&self, subtitle: &crate::core::Subtitle, title: String) -> Result<String, crate::FormatError> {
            todo!("SRT serialization not yet implemented")
        }
    }

    /// Advanced SubStation Alpha (ASS) format skeleton.
    #[derive(Debug)]
    pub struct Ass;

    impl crate::SubtitleFormat for Ass {
        fn extension(&self) -> &str { "ass" }
        fn name(&self) -> &str { "Advanced SubStation Alpha" }
        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines.iter().any(|l| l.starts_with("Style:"))
        }
        fn load_subtitle(&self, subtitle: &mut crate::core::Subtitle, lines: &[String], _file_name: &str) -> Result<(), crate::FormatError> {
            todo!("ASS loading not yet implemented")
        }
        fn to_text(&self, subtitle: &crate::core::Subtitle, title: String) -> Result<String, crate::FormatError> {
            todo!("ASS serialization not yet implemented")
        }
    }

    /// WebVTT format skeleton.
    #[derive(Debug)]
    pub struct Vtt;

    impl crate::SubtitleFormat for Vtt {
        fn extension(&self) -> &str { "vtt" }
        fn name(&self) -> &str { "WebVTT" }
        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines.iter().any(|l| l.to_lowercase().starts_with("cue:"))
        }
        fn load_subtitle(&self, subtitle: &mut crate::core::Subtitle, lines: &[String], _file_name: &str) -> Result<(), crate::FormatError> {
            todo!("VTT loading not yet implemented")
        }
        fn to_text(&self, subtitle: &crate::core::Subtitle, title: String) -> Result<String, crate::FormatError> {
            todo!("VTT serialization not yet implemented")
        }
    }
}