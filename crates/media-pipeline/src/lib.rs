//! # Media pipeline
//!
//! Orchestrates audio, video, and subtitle processing as an integrated pipeline.
//!
//! ## Interface contract
//! - Coordinates audio-engine and video-engine operations on a `core::Subtitle`.
//! - Provides a stage-based pipeline: load → detect → convert → output.
//! - Error handling through `core::error`.

use audio_engine::align_to_audio;
use core::{Subtitle, error};
use video_engine::{Resolution, position_paragraph};

/// A stage in the media pipeline, representing a step from load to output.
#[derive(Debug, Clone, PartialEq, Eq)]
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
/// crates for actual processing.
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
            PipelineStage::Positioned | PipelineStage::Complete => PipelineStage::Complete,
        };
    }

    /// Borrow the subtitle being processed.
    pub fn subtitle(&self) -> &Subtitle {
        &self.subtitle
    }

    /// Apply audio-driven timing alignment to the subtitle.
    ///
    /// Delegates to `audio_engine::align_to_audio`.
    pub fn align_to_audio(&mut self, audio_path: &std::path::Path) -> Result<(), error::Error> {
        align_to_audio(&mut self.subtitle, audio_path)
            .map_err(|e| error::Error::Io(e.to_string()))?;
        self.next_stage();
        Ok(())
    }

    /// Compute paragraph positions for the given video resolution.
    ///
    /// Delegates to `video_engine::position_paragraph` for each paragraph. The
    /// positions are returned because `core::Paragraph` carries no position
    /// field; a later wave adds one when burn-in lands.
    pub fn paragraph_positions(&self, resolution: &Resolution) -> Vec<(i32, i32)> {
        self.subtitle
            .paragraphs
            .iter()
            .map(|p| position_paragraph(p, resolution))
            .collect()
    }

    /// Consume the pipeline, returning the processed subtitle.
    pub fn finish(self) -> Subtitle {
        self.subtitle
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    fn subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(1, "one", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(2, "two", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ])
    }

    #[test]
    fn a_pipeline_starts_with_a_loaded_subtitle() {
        let pipeline = MediaPipeline::new(subtitle());
        assert_eq!(pipeline.stage(), &PipelineStage::Loaded);
        assert_eq!(pipeline.subtitle().len(), 2);
    }

    #[test]
    fn the_stages_run_in_order_and_stop_at_complete() {
        let mut pipeline = MediaPipeline::new(subtitle());
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::TimingAdjusted);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::AudioAligned);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Positioned);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Complete);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Complete);
    }

    #[test]
    fn audio_alignment_reports_a_missing_decoder() {
        let mut pipeline = MediaPipeline::new(subtitle());
        let error = pipeline
            .align_to_audio(std::path::Path::new("a.wav"))
            .expect_err("no decoder");

        assert!(matches!(error, error::Error::Io(_)));
        assert_eq!(pipeline.stage(), &PipelineStage::Loaded);
    }

    #[test]
    fn paragraph_positions_are_positions_for_every_paragraph() {
        let pipeline = MediaPipeline::new(subtitle());
        let resolution = Resolution::new(1920, 1080);

        let positions = pipeline.paragraph_positions(&resolution);
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0], (960, 972));
    }

    #[test]
    fn finishing_gives_the_subtitle_back() {
        let pipeline = MediaPipeline::new(subtitle());
        assert_eq!(pipeline.finish().len(), 2);
    }
}
