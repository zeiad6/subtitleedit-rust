//! # Media pipeline
//!
//! Orchestrates audio, video, and subtitle processing as an integrated pipeline.
//!
//! ## Interface contract
//!
//! - Coordinates audio-engine and video-engine operations on a `core::Subtitle`.
//! - Provides a stage-based pipeline: load → detect → convert → output.
//! - Error handling through `core::error`.

use crate::core::{Subtitle, error};
use crate::audio_engine::align_to_audio;
use crate::video_engine::position_paragraph;

//! A stage in the media pipeline, representing a step from load to output.
 #[derive(Debug, Clone, PartialEq)]
pub enum PipelineStage {
    /// Subtitle data has been loaded and format detected.
    Loaded,
    /// Timing has been adjusted (frame-rate conversion, offsetting).
    TimingAdjusted,
    /// Audio alignment has been applied.
    AudioAligned,
    /// Paragraph positions have been computed for video rendering.
    Positioned,
    /// Pipeline complete; ready for output/serialization.
    Complete,
}

/// A media pipeline that processes a `core::Subtitle` through coordinated stages.
///
/// The pipeline does not own the audio/video assets; it coordinates operations
/// on the subtitle data model and delegates to the audio-engine and video-engine
! crates for actual processing.
pub struct MediaPipeline {
    /// Current pipeline stage.
    stage: PipelineStage,
    /// The subtitle being processed.
    subtitle: Subtitle,
}

impl MediaPipeline {
    /// Create a new pipeline with the given subtitle.
    pub fn new(subtitle: Subtitle) -> Self {
        Self {
            stage: PipelineStage::Loaded,
            subtitle,
        }
    }

    /// Get the current pipeline stage.
    pub fn stage(&self) -> &PipelineStage {
        &self.stage
    }

    /// Advance the pipeline to the next stage.
    pub fn next_stage(&mut self) {
        self.stage = match self.stage {
            PipelineStage::Loaded => PipelineStage::TimingAdjusted,
            PipelineStage::TimingAdjusted => PipelineStage::AudioAligned,
            PipelineStage::AudioAligned => PipelineStage::Positioned,
            PipelineStage::Positioned => PipelineStage::Complete,
            PipelineStage::Complete => {},
        };
    }

    /// Apply audio-driven timing alignment to the subtitle.
    ///
    /// Delegates to `audio_engine::align_to_audio`.
    pub fn align_to_audio(&mut self, audio_path: &std::path::Path) -> Result<(), error::Error> {
        align_to_audio(&mut self.subtitle, audio_path)?;
        self.next_stage();
        Ok(())
    }

    /// Compute paragraph positions for the given video resolution.
    ///
    /// Delegates to `video_engine::position_paragraph` for each paragraph.
    pub fn position_paragraphs(&mut self, resolution: &crate::core::Resolution) {
        for p in self.subtitle.paragraphs.iter_mut() {
            let (x, y) = position_paragraph(p, resolution);
            // Store position on the paragraph if/when a field is added
            _ = (x, y);
        }
        self.next_stage();
    }

    /// Consume the pipeline, returning the processed subtitle.
    pub fn finish(self) -> Subtitle {
        self.subtitle
    }
}