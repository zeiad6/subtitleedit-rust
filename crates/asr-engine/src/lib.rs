//! # ASR engine
//!
! Automatic Speech Recognition integration for aligning audio with subtitles.
//!
//! ## Interface contract
//!
//! - Transcribe audio to text via an ASR provider
//! - Output segments compatible with `core::Subtitle` / `core::Paragraph`
//! - Diarization support (speaker separation)

//use crate::core::{Subtitle, Paragraph, TimeCode, error};
//use std::path::Path;

//! Transcribe an audio file returning word-level timestamps.
//! 
//! # Arguments
//! - `audio_path`: path to the audio file
//! - `language`: BCP-47 language code (e.g. "en", "fr", "de")
//!
//! Returns a vector of segments with word-level start/end times and text.
 //pub fn transcribe(audio_path: &Path, language: &str) -> Result<Vec<WordSegment>, error::Error> {
 //    todo!("ASR transcription not yet implemented")
 //    Ok(vec![])
//}
//
//! A word-level segment returned by an ASR system.
 #[derive(Clone, Debug, PartialEq)]
pub struct WordSegment {
    /// Start time in milliseconds.
    pub start_ms: f64,
    /// End time in milliseconds.
    pub end_ms: f64,
    /// Recognized word text.
    pub word: String,
}

//! Align ASR segments to a `core::Subtitle` by snapping/sub-sampling.
//! 
//! # Arguments
//! - `subtitle`: the target subtitle to align into
//! - `segments`: ASR segments with word timestamps
//!
//! Returns a new `Subtitle` with paragraphs built from the aligned segments.
 //pub fn align_to_subtitle(subtitle: &mut Subtitle, segments: &[WordSegment]) -> Result<Subtitle, error::Error> {
 //    todo!("ASR-to-subtitle alignment not yet implemented")
 //    Ok(subtitle.clone())
 //}