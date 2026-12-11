//! # Subtitle formats
//!
//! This crate defines the subtitle format system: the `SubtitleFormat` trait that
//! every format implementation must satisfy, and the `FormatRegistry` callers use
//! to discover the formats a build ships.
//!
//! The crate builds on `core` for its data model (`Subtitle`, `Paragraph`,
//! `TimeCode`) so a parsed subtitle can be handed to the edit engine without a
//! conversion step.

pub use core::{Paragraph, Subtitle, TimeCode};

use std::fmt;

/// A format identifier, matching the C# SubtitleFormat.Name and SubtitleFormat.Extension.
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
/// Instances are stateless and `Send + Sync`, so one registry can be shared by
/// every file of a batch conversion (see the threading model in
/// `AUDIT/RUST_ARCHITECTURE.md`).
pub trait SubtitleFormat: Send + Sync + 'static {
    /// The file extension associated with this format, without leading dot.
    ///
    /// E.g. "srt", "ass", "vtt", "sub".
    fn extension(&self) -> &str;

    /// Human-readable format name.
    ///
    /// E.g. "SubRip", "Advanced SubStation Alpha".
    fn name(&self) -> &str;

    /// Whether the given lines belong to this format.
    ///
    /// Detection must be lightweight — it must not fully parse the file.
    fn is_mine(&self, lines: &[String], file_name: &str) -> bool;

    /// Parse the given lines into a subtitle instance.
    ///
    /// The caller is responsible for ensuring the subtitle type matches the
    /// expected format model.
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError>;

    /// Serialize the subtitle back into the format's native text representation.
    ///
    /// This is the Rust equivalent of the C# ToText(Subtitle subtitle, string title).
    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError>;
}

/// A module containing the format skeletons that ship with this build.
pub mod formats {
    use crate::{FormatError, Subtitle, SubtitleFormat};

    /// SubRip (SRT) format skeleton.
    ///
    /// Detection typically looks for the --> arrow pattern or consecutive time
    /// code lines at the start of the file.
    #[derive(Debug)]
    pub struct Srt;

    /// Advanced SubStation Alpha (ASS) format skeleton.
    #[derive(Debug)]
    pub struct Ass;

    /// WebVTT format skeleton.
    #[derive(Debug)]
    pub struct Vtt;

    impl SubtitleFormat for Srt {
        fn extension(&self) -> &str {
            "srt"
        }

        fn name(&self) -> &str {
            "SubRip"
        }

        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines.iter().any(|line| line.contains("-->"))
        }

        fn load_subtitle(
            &self,
            _subtitle: &mut Subtitle,
            _lines: &[String],
            _file_name: &str,
        ) -> Result<(), FormatError> {
            Err(FormatError::LoadFailed(
                "SRT loading is not implemented yet".to_string(),
            ))
        }

        fn to_text(
            &self,
            _subtitle: &Subtitle,
            _title: String,
        ) -> Result<String, FormatError> {
            Err(FormatError::SerializeFailed(
                "SRT serialization is not implemented yet".to_string(),
            ))
        }
    }

    impl SubtitleFormat for Ass {
        fn extension(&self) -> &str {
            "ass"
        }

        fn name(&self) -> &str {
            "Advanced SubStation Alpha"
        }

        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines.iter().any(|line| line.starts_with("Style:"))
        }

        fn load_subtitle(
            &self,
            _subtitle: &mut Subtitle,
            _lines: &[String],
            _file_name: &str,
        ) -> Result<(), FormatError> {
            Err(FormatError::LoadFailed(
                "ASS loading is not implemented yet".to_string(),
            ))
        }

        fn to_text(
            &self,
            _subtitle: &Subtitle,
            _title: String,
        ) -> Result<String, FormatError> {
            Err(FormatError::SerializeFailed(
                "ASS serialization is not implemented yet".to_string(),
            ))
        }
    }

    impl SubtitleFormat for Vtt {
        fn extension(&self) -> &str {
            "vtt"
        }

        fn name(&self) -> &str {
            "WebVTT"
        }

        fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
            lines
                .iter()
                .any(|line| line.to_lowercase().starts_with("cue:"))
        }

        fn load_subtitle(
            &self,
            _subtitle: &mut Subtitle,
            _lines: &[String],
            _file_name: &str,
        ) -> Result<(), FormatError> {
            Err(FormatError::LoadFailed(
                "WebVTT loading is not implemented yet".to_string(),
            ))
        }

        fn to_text(
            &self,
            _subtitle: &Subtitle,
            _title: String,
        ) -> Result<String, FormatError> {
            Err(FormatError::SerializeFailed(
                "WebVTT serialization is not implemented yet".to_string(),
            ))
        }
    }
}

/// The formats that ship with the application, and the detection helpers over
/// them. Mirrors the C# `FormatRegistry` (~330 instances, built once).
pub struct FormatRegistry;

impl FormatRegistry {
    /// Build the set of formats this build knows about.
    ///
    /// Built once and shared: the instances are stateless, so a single registry
    /// can serve every file of a batch conversion.
    pub fn all() -> Vec<Box<dyn SubtitleFormat>> {
        vec![
            Box::new(formats::Srt),
            Box::new(formats::Ass),
            Box::new(formats::Vtt),
        ]
    }

    /// Format ids for every registered format, in registration order.
    pub fn format_ids() -> Vec<FormatId> {
        Self::all()
            .iter()
            .map(|format| {
                FormatId::new(format.name().to_string(), format.extension().to_string())
            })
            .collect()
    }

    /// Look up the first format that claims the given lines.
    ///
    /// Returns `None` when no registered format matches; the caller then decides
    /// whether to fall back to a plain-text dump or report `FormatError::NotDetected`.
    pub fn detect_best(lines: &[String], file_name: &str) -> Option<Box<dyn SubtitleFormat>> {
        Self::all().into_iter().find(|f| f.is_mine(lines, file_name))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> String {
        text.to_string()
    }

    #[test]
    fn the_registry_lists_the_shipped_formats() {
        let ids = FormatRegistry::format_ids();
        assert_eq!(
            ids,
            vec![
                FormatId::new("SubRip".to_string(), "srt".to_string()),
                FormatId::new("Advanced SubStation Alpha".to_string(), "ass".to_string()),
                FormatId::new("WebVTT".to_string(), "vtt".to_string()),
            ]
        );
    }

    #[test]
    fn srt_claims_a_file_with_an_arrow_line() {
        let srt = formats::Srt;
        let lines = vec![
            line("1"),
            line("00:00:01,000 --> 00:00:04,000"),
            line("Hello"),
        ];
        assert!(srt.is_mine(&lines, "a.srt"));
        assert!(!formats::Ass.is_mine(&lines, "a.srt"));
    }

    #[test]
    fn detection_picks_the_first_claiming_format() {
        let lines = vec![line("00:00:01,000 --> 00:00:04,000"), line("Hello")];
        let detected = FormatRegistry::detect_best(&lines, "a.srt").expect("a format claims the file");
        assert_eq!(detected.name(), "SubRip");
    }

    #[test]
    fn a_format_without_a_backend_reports_instead_of_returning_nothing() {
        let srt = formats::Srt;
        let subtitle = Subtitle::empty();
        let error = srt.to_text(&subtitle, "title".to_string()).unwrap_err();
        assert!(matches!(error, FormatError::SerializeFailed(_)));
    }
}
