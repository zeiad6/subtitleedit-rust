//! # OCR engine
//!
//! Optical Character Recognition for rendering burned-in subtitles, creating
//! subtitles from images, and extracting text from video frames.
//!
//! ## Interface contract
//! - Extract text from an image file, returning text with spatial bounds
//! - OCR on video frames (keyframe extraction + OCR)
//! - Language selection and script detection

use core::{Paragraph, Subtitle, TimeCode};
use std::path::Path;

/// A text region detected by OCR, with its position and confidence.
#[derive(Clone, Debug, PartialEq)]
pub struct OcrRegion {
    /// The detected text.
    pub text: String,
    /// Bounding box: (x, y, width, height) in pixel coordinates relative to the image.
    pub bounding_box: (i32, i32, u32, u32),
    /// Confidence score in [0.0, 1.0].
    pub confidence: f32,
}

/// Result of an OCR operation on an image.
#[derive(Clone, Debug)]
pub struct OcrResult {
    /// Image width in pixels.
    pub image_width: u32,
    /// Image height in pixels.
    pub image_height: u32,
    /// Detected text regions.
    pub regions: Vec<OcrRegion>,
}

impl OcrResult {
    /// An empty result for an image that holds no detectable text.
    pub fn empty(image_width: u32, image_height: u32) -> Self {
        Self {
            image_width,
            image_height,
            regions: Vec::new(),
        }
    }
}

/// Join the detected regions into one subtitle, reading top to bottom and then
/// left to right.
///
/// The paragraphs carry no times: the timing fixer fills them in afterwards, so
/// they start at zero rather than guessing.
pub fn regions_to_subtitle(regions: &[OcrRegion]) -> Subtitle {
    let mut ordered: Vec<&OcrRegion> = regions.iter().collect();
    ordered.sort_by_key(|region| (region.bounding_box.1, region.bounding_box.0));

    let mut subtitle = Subtitle::empty();
    for (index, region) in ordered.iter().enumerate() {
        subtitle.add_paragraph(Paragraph::new(
            index as i32 + 1,
            region.text.clone(),
            TimeCode::new(0.0),
            TimeCode::new(0.0),
        ));
    }
    subtitle
}

/// Perform OCR on an image file, returning detected text regions.
///
/// # Arguments
/// - `image_path`: path to the image file (PNG, JPEG, BMP, etc.)
/// - `language`: optional BCP-47 language code (e.g. "en", "zh", "fr"). If `None`,
///   the engine uses its default language.
///
/// No OCR backend is registered in this build, so the call reports that instead
/// of returning an empty result that would read as "the image holds no text".
pub fn ocr_image(
    _image_path: &Path,
    _language: Option<&str>,
) -> Result<OcrResult, ocr_error::Error> {
    Err(ocr_error::Error::Ocr(
        "no OCR engine is registered in this build".to_string(),
    ))
}

/// Error type for OCR engine operations.
pub mod ocr_error {
    /// The image file could not be read or is unsupported.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The image file could not be read or is unsupported.
        #[error("Image error: {0}")]
        Image(String),
        /// The OCR engine could not extract text from the image.
        #[error("OCR failed: {0}")]
        Ocr(String),
        /// The specified language is not supported by the OCR engine.
        #[error("Unsupported language: {0}")]
        UnsupportedLanguage(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn region(text: &str, x: i32, y: i32) -> OcrRegion {
        OcrRegion {
            text: text.to_string(),
            bounding_box: (x, y, 10, 10),
            confidence: 0.9,
        }
    }

    #[test]
    fn regions_are_read_top_to_bottom_then_left_to_right() {
        let regions = vec![
            region("second line", 0, 50),
            region("third line", 0, 100),
            region("first line", 0, 0),
        ];

        let subtitle = regions_to_subtitle(&regions);
        assert_eq!(subtitle.len(), 3);
        assert_eq!(subtitle.paragraphs[0].text, "first line");
        assert_eq!(subtitle.paragraphs[1].text, "second line");
        assert_eq!(subtitle.paragraphs[2].text, "third line");
    }

    #[test]
    fn paragraphs_start_untimed_and_are_numbered_in_order() {
        let regions = vec![region("a", 10, 0), region("b", 0, 0)];

        let subtitle = regions_to_subtitle(&regions);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 0.0);
    }

    #[test]
    fn no_regions_make_an_empty_subtitle() {
        assert!(regions_to_subtitle(&[]).is_empty());
        assert_eq!(OcrResult::empty(10, 10).regions.len(), 0);
    }

    #[test]
    fn ocr_reports_a_missing_engine() {
        let error = ocr_image(Path::new("a.png"), None).expect_err("no engine");
        assert!(matches!(error, ocr_error::Error::Ocr(_)));
    }
}
