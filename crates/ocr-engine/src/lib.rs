//! # OCR engine
//!
//! Optical Character Recognition for rendering burned-in subtitles, creating
//! subtitles from images, and extracting text from video frames.
//!
//! ## Interface contract
//! - Extract text from an image file, returning text with spatial bounds
//! - OCR on video frames (keyframe extraction + OCR)
//! - Language selection and script detection
//!
//! ## Backend and exact limits
//!
//! The backend is the locally installed `tesseract` command-line tool. There is
//! no linked OCR library, no bundled model, no network access and no
//! simulation: [`ocr_image`] runs real inference and parses the tool's TSV.
//!
//! - **Tesseract version dependency:** developed and tested against Tesseract
//!   5.5.4; any locally installed Tesseract 4.x or 5.x that emits the standard
//!   TSV rows can be used. Newer or older output formats are not parsed.
//! - **TSV only:** the `tsv` config is requested and only word-level TSV rows
//!   are consumed. Plain text, hOCR, ALTO and page-image outputs are not
//!   requested or understood.
//! - **Line grouping:** word rows are grouped by page, block, paragraph and
//!   line. Non-empty words with confidence `>= 0` are joined with single
//!   spaces; the bounding box is the union of the word boxes; confidence is
//!   the mean word confidence divided by 100 and clamped to `[0.0, 1.0]`.
//!   Invisible bidi marks that Tesseract emits around mixed-script words
//!   (measured: U+200E after an Arabic word in an `eng+ara` run) are removed;
//!   Arabic shaping, diacritics and ligatures are preserved byte for byte.
//!   Tesseract's TSV carries Arabic words in logical reading order, so the
//!   join reproduces the logical sentence, not its visual mirror.
//! - **Size limits:** images are capped at 64 MiB, TSV stdout at 16 MiB and
//!   stderr excerpts at 8 KiB. A normal OCR run is killed and reaped after 120
//!   seconds; runtime probes have a 10 second deadline.
//! - **Languages:** language arguments must be Tesseract codes (`eng`, `ara`,
//!   `chi_sim`, or `+`-joined combinations such as `eng+ara`). The matching
//!   `traineddata` files must already be installed where the local Tesseract
//!   finds them; this crate does not download models. [`TesseractOcr::has_language`]
//!   answers true for a `+`-joined argument only when every segment is
//!   installed, matching what recognition accepts.
//! - **Image formats:** PNG, JPEG, TIFF, BMP, WebP and the other formats the
//!   installed Tesseract/Leptonica build supports. This crate does not decode
//!   images itself.
//! - **Video:** frame extraction, keyframes and subtitle timing remain a
//!   separate pipeline. This crate performs one image at a time and assigns no
//!   times; [`regions_to_subtitle`] leaves paragraphs untimed.
//!
//! The executable is resolved from `SUBTITLE_RUST_TESSERACT`, then `PATH`.
//! [`TesseractOcr`] can also be built from an explicit binary path.

mod tesseract;
mod tsv;

use core::{Cancel, Paragraph, Subtitle, TimeCode};
use std::path::Path;

pub use tesseract::{
    DEFAULT_TIMEOUT, MAX_IMAGE_BYTES, MAX_STDERR_BYTES, MAX_TSV_BYTES, TESSERACT_ENV, TesseractOcr,
};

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

/// Join the detected regions into one block of text, reading top to bottom and
/// then left to right, one region per line.
///
/// This is the same ordering [`regions_to_subtitle`] builds paragraphs with, but
/// without the timing a backend supplies. A caller that already holds a timed
/// document — the embedded-subtitle OCR pass — uses this to replace a cue's text
/// with what the picture showed at that cue's own time. Empty regions are
/// dropped rather than becoming blank lines.
pub fn regions_to_text(regions: &[OcrRegion]) -> String {
    let mut ordered: Vec<&OcrRegion> = regions.iter().collect();
    ordered.sort_by_key(|region| (region.bounding_box.1, region.bounding_box.0));

    let mut lines: Vec<&str> = Vec::with_capacity(ordered.len());
    for region in &ordered {
        let text = region.text.trim();
        if !text.is_empty() {
            lines.push(text);
        }
    }
    lines.join("\n")
}

/// Perform OCR on an image file, returning detected text regions.
///
/// # Arguments
/// - `image_path`: path to the image file (PNG, JPEG, BMP, etc., as supported
///   by the installed Tesseract/Leptonica build).
/// - `language`: optional Tesseract language argument (e.g. `eng`, `ara`,
///   `chi_sim`, `eng+ara`). If `None`, the default provider uses `eng`.
///
/// This is a thin wrapper around [`TesseractOcr::discover`] followed by
/// [`TesseractOcr::ocr_file`]. It reports [`ocr_error::Error::EngineUnavailable`]
/// when Tesseract cannot be found or started, rather than returning an empty
/// result that would read as "the image holds no text".
pub fn ocr_image(image_path: &Path, language: Option<&str>) -> Result<OcrResult, ocr_error::Error> {
    TesseractOcr::discover()?.ocr_file(image_path, language, None)
}

/// Recognize an image under a cancellation flag.
///
/// The flag is refused before the binary is even discovered when it is already
/// set, and polled while Tesseract works otherwise, so a superseded recognition
/// kills the child instead of leaving it to finish.
pub fn ocr_image_cancellable(
    image_path: &Path,
    language: Option<&str>,
    cancel: &Cancel,
) -> Result<OcrResult, ocr_error::Error> {
    if cancel.is_cancelled() {
        return Err(ocr_error::Error::Cancelled);
    }
    TesseractOcr::discover()?.ocr_file(image_path, language, Some(cancel))
}

/// Error type for OCR engine operations.
pub mod ocr_error {
    use std::time::Duration;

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
        /// The Tesseract executable is missing or could not be started.
        #[error("Tesseract is unavailable: {0}")]
        EngineUnavailable(String),
        /// The OCR process exceeded its wall-clock limit and was killed.
        #[error("OCR timed out after {0:?}")]
        Timeout(Duration),
        /// The OCR process produced more output than the parser accepts.
        #[error("OCR output exceeded the {limit} byte limit")]
        OutputTooLarge {
            /// The cap that was crossed, in bytes.
            limit: usize,
        },
        /// The run was cancelled: the caller's flag was set while Tesseract
        /// was still working, and the child was killed and reaped.
        #[error("the OCR run was cancelled")]
        Cancelled,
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
    fn regions_are_joined_into_text_top_to_bottom() {
        let regions = vec![
            region("world", 40, 0),
            region("", 0, 10),
            region("hello", 0, 0),
        ];
        assert_eq!(regions_to_text(&regions), "hello\nworld");
        assert_eq!(regions_to_text(&[]), "");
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
    fn default_provider_reports_a_missing_binary_without_panicking() {
        let provider = TesseractOcr::new("/nonexistent/subtitlerust/tesseract");
        let error = provider
            .ocr_bytes(b"not an image", Some("eng"), None)
            .expect_err("missing binary must fail");
        assert!(matches!(error, ocr_error::Error::EngineUnavailable(_)));
    }

    #[test]
    fn arabic_and_mixed_regions_are_joined_top_to_bottom_without_reordering() {
        // Tesseract's TSV already carries each line in logical order (Arabic
        // words rightmost-first). The region joiners must not re-mirror or
        // re-sort the words inside a line: they only order regions.
        let regions = vec![
            OcrRegion {
                text: "سطر ثاني هنا".to_string(),
                bounding_box: (61, 170, 300, 40),
                confidence: 0.92,
            },
            OcrRegion {
                text: "Hello مرحبا world".to_string(),
                bounding_box: (65, 40, 550, 40),
                confidence: 0.9,
            },
        ];

        assert_eq!(regions_to_text(&regions), "Hello مرحبا world\nسطر ثاني هنا");
        let subtitle = regions_to_subtitle(&regions);
        assert_eq!(subtitle.paragraphs[0].text, "Hello مرحبا world");
        assert_eq!(subtitle.paragraphs[1].text, "سطر ثاني هنا");
    }
}
