//! # Local providers
//!
//! Local (on-device) AI and media processing providers.
//!
//! ## Interface contract
//! - Local ASR transcription
//! - Local TTS synthesis
//! - Local translation ([`LocalTranslation`], with the process-backed
//!   [`LlamaCompletion`] adapter in [`translation`])
//! - Local model inference (ONNX, etc.)
//! - File-based storage operations
//!
//! Local providers run in-process or as a child process; they are the default
//! choice because they need no network and no user API key.

pub mod translation;
pub use translation::{LLAMA_COMPLETION_ENV, LLAMA_MODEL_ENV, LlamaCompletion, LocalTranslation};

use core::{Paragraph, Subtitle};
use std::path::Path;

/// A local ASR (Automatic Speech Recognition) provider.
pub trait LocalAsr: Send + Sync + 'static {
    /// Transcribe audio at the given path, returning word-level segments.
    fn transcribe(&self, audio_path: &Path) -> Result<Vec<Paragraph>, local_error::Error>;

    /// Detect diarization (speaker changes) in audio.
    ///
    /// Returns (start_ms, end_ms, speaker_label) triples.
    fn diarize(&self, audio_path: &Path) -> Result<Vec<(f64, f64, String)>, local_error::Error>;
}

/// A local TTS (Text-to-Speech) provider.
pub trait LocalTts: Send + Sync + 'static {
    /// Synthesize text to audio, writing to the given output path.
    fn synthesize(&self, text: &str, output_path: &Path) -> Result<(), local_error::Error>;

    /// List available voices/languages.
    fn list_voices(&self) -> Vec<String>;
}

/// Turn word-level paragraphs into one continuous subtitle, keeping the
/// paragraph numbers in order.
pub fn to_subtitle(segments: &[Paragraph]) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    for (index, segment) in segments.iter().enumerate() {
        let mut paragraph = segment.clone();
        paragraph.number = index as i32 + 1;
        subtitle.add_paragraph(paragraph);
    }
    subtitle
}

/// Error type for local provider operations.
pub mod local_error {
    /// The requested model or resource is not available locally.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The requested model or resource is not available locally.
        #[error("Not available: {0}")]
        NotAvailable(String),
        /// The local operation failed.
        #[error("Operation failed: {0}")]
        Operation(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::TimeCode;

    fn segment(number: i32, text: &str) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(0.0), TimeCode::new(0.0))
    }

    #[test]
    fn segments_become_one_subtitle_in_order() {
        let segments = vec![segment(7, "one"), segment(3, "two")];
        let subtitle = to_subtitle(&segments);

        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[0].text, "one");
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(subtitle.paragraphs[1].text, "two");
    }

    #[test]
    fn no_segments_make_an_empty_subtitle() {
        assert!(to_subtitle(&[]).is_empty());
    }
}
