//! OCR results and cue planning for the editor's image-to-subtitle surface.
//!
//! The inference lives in `ocr-engine`, which runs the locally installed
//! Tesseract over one image. This module turns its line-level regions into
//! timed cues without guessing above the media: the user supplies the first
//! cue's start and the duration each line receives.
//!
//! [`recognize_timeline`] is the second surface: it hands an already-timed
//! document to `media-pipeline`, which samples the loaded video at each cue's
//! own midpoint and replaces that cue's text. The image flow invents times;
//! this flow keeps the times the document already has.
//!
//! # Limits
//!
//! - One image at a time for [`recognize`]; the video pass samples at most
//!   [`media_pipeline::MAX_EMBEDDED_OCR_CUES`] cues.
//! - At most [`MAX_CUES`] lines become cues, each capped at
//!   [`MAX_CUE_CHARS`] characters.
//! - Text is ordered top to bottom and then left to right by the OCR crate.
//! - Tesseract and the matching `traineddata` must already be installed; this
//!   module downloads nothing.

use std::path::{Path, PathBuf};

use core::{Cancel, Subtitle, TimeCode};
use media_pipeline::OcrTimelineSummary;
use ocr_engine::{OcrResult, regions_to_subtitle};

/// The default duration given to one recognised line.
pub const DEFAULT_CUE_DURATION_MS: f64 = 2_500.0;
/// The shortest accepted per-line duration.
pub const MIN_CUE_DURATION_MS: f64 = 500.0;
/// The longest accepted per-line duration.
pub const MAX_CUE_DURATION_MS: f64 = 60_000.0;
/// The most lines one image may insert.
pub const MAX_CUES: usize = 500;
/// The most characters kept from one recognised line.
pub const MAX_CUE_CHARS: usize = 2_000;
/// The most characters shown in the panel preview.
pub const MAX_PREVIEW_CHARS: usize = 4_000;
/// The most lines joined when replacing one selected cue.
pub const MAX_REPLACE_LINES: usize = 20;
/// The most characters written into one replaced cue.
pub const MAX_REPLACE_CHARS: usize = 4_000;

/// A completed recognition run and the image it came from.
#[derive(Clone, Debug)]
pub struct OcrAsset {
    /// The image that was read.
    pub path: PathBuf,
    /// The Tesseract language argument used, for example `eng` or `eng+ara`.
    pub language: String,
    /// The regions and image dimensions Tesseract reported.
    pub result: OcrResult,
}

impl OcrAsset {
    /// The image's file name for the panel heading.
    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    /// The panel's one-line result summary.
    pub fn summary(&self) -> String {
        format!(
            "{}x{} · {} line(s) · {}",
            self.result.image_width,
            self.result.image_height,
            self.line_count(),
            self.language
        )
    }

    /// Every non-empty recognised line, in reading order.
    ///
    /// Lines are capped at [`MAX_CUES`] entries and [`MAX_CUE_CHARS`]
    /// characters each, so an unexpectedly large TSV cannot become an
    /// unbounded document edit.
    pub fn lines(&self) -> Vec<String> {
        let subtitle = regions_to_subtitle(&self.result.regions);
        subtitle
            .paragraphs
            .into_iter()
            .filter_map(|paragraph| {
                let text = paragraph.text.trim();
                if text.is_empty() {
                    None
                } else {
                    Some(truncate_chars(text, MAX_CUE_CHARS).0)
                }
            })
            .take(MAX_CUES)
            .collect()
    }

    /// The number of non-empty recognised lines, before the insertion cap.
    pub fn line_count(&self) -> usize {
        self.result
            .regions
            .iter()
            .filter(|region| !region.text.trim().is_empty())
            .count()
    }

    /// The first [`MAX_PREVIEW_CHARS`] characters of the recognised text,
    /// one line per row.
    pub fn preview(&self) -> String {
        let subtitle = regions_to_subtitle(&self.result.regions);
        let mut preview = String::new();
        let mut used = 0usize;
        for paragraph in &subtitle.paragraphs {
            let text = paragraph.text.trim();
            if text.is_empty() {
                continue;
            }
            if used >= MAX_PREVIEW_CHARS {
                break;
            }
            if !preview.is_empty() {
                preview.push('\n');
                used += 1;
            }
            let remaining = MAX_PREVIEW_CHARS.saturating_sub(used);
            let (piece, _) = truncate_chars(text, remaining);
            used += piece.chars().count();
            preview.push_str(&piece);
            if used >= MAX_PREVIEW_CHARS {
                break;
            }
        }
        preview
    }

    /// All recognised text joined into one bounded multi-line cue.
    ///
    /// Used by "Replace selected": at most [`MAX_REPLACE_LINES`] lines and
    /// [`MAX_REPLACE_CHARS`] characters are written, so one cue cannot swallow
    /// a whole page of OCR noise.
    pub fn replacement_text(&self) -> String {
        let mut text = String::new();
        let mut used = 0usize;
        for (index, line) in self.lines().iter().take(MAX_REPLACE_LINES).enumerate() {
            if used >= MAX_REPLACE_CHARS {
                break;
            }
            if index > 0 {
                text.push('\n');
                used += 1;
            }
            let remaining = MAX_REPLACE_CHARS.saturating_sub(used);
            if remaining == 0 {
                break;
            }
            let (piece, _) = truncate_chars(line, remaining);
            used += piece.chars().count();
            text.push_str(&piece);
        }
        text
    }
}

/// One cue produced from a recognised line.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    /// The recognised text.
    pub text: String,
    /// The cue's start in milliseconds.
    pub start_ms: f64,
    /// The cue's end in milliseconds.
    pub end_ms: f64,
}

/// Run Tesseract over `path` and keep the result for the panel.
///
/// An empty language is refused before the process starts. Everything else,
/// including a missing binary and a malformed language, is reported by the OCR
/// crate as a typed error.
pub fn recognize(path: &Path, language: &str, cancel: &Cancel) -> Result<OcrAsset, String> {
    let language = language.trim();
    if language.is_empty() {
        return Err("enter a Tesseract language code such as eng or ara".to_string());
    }
    let result = ocr_engine::ocr_image_cancellable(path, Some(language), cancel)
        .map_err(|error| error.to_string())?;
    Ok(OcrAsset {
        path: path.to_path_buf(),
        language: language.to_string(),
        result,
    })
}

/// Turn the recognised lines into sequential, non-overlapping cues.
///
/// The first cue starts at `start_ms`; each following cue starts where the
/// previous one ended. A non-finite or negative start becomes zero, and a
/// duration outside [`MIN_CUE_DURATION_MS`]..=[`MAX_CUE_DURATION_MS`] is
/// clamped, so the fields can never create a negative or zero-length cue.
pub fn cue_plan(asset: &OcrAsset, start_ms: f64, duration_ms: f64) -> Vec<Cue> {
    let start = sanitize_start(start_ms);
    let duration = sanitize_duration(duration_ms);
    let mut cues = Vec::new();
    let mut cursor = start;
    for text in asset.lines() {
        if cursor >= TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            break;
        }
        let end = (cursor + duration).min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
        if end <= cursor {
            break;
        }
        cues.push(Cue {
            text,
            start_ms: cursor,
            end_ms: end,
        });
        cursor = end;
    }
    cues
}

fn sanitize_start(start_ms: f64) -> f64 {
    if !start_ms.is_finite() || start_ms < 0.0 {
        0.0
    } else {
        start_ms.min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
    }
}

fn sanitize_duration(duration_ms: f64) -> f64 {
    if !duration_ms.is_finite() {
        DEFAULT_CUE_DURATION_MS
    } else {
        duration_ms.clamp(MIN_CUE_DURATION_MS, MAX_CUE_DURATION_MS)
    }
}

fn truncate_chars(text: &str, max: usize) -> (String, bool) {
    let mut output = String::new();
    for (index, character) in text.chars().enumerate() {
        if index >= max {
            return (output, true);
        }
        output.push(character);
    }
    (output, false)
}

/// A completed pass over the loaded video: the document with the recognised
/// text and what the pass did.
#[derive(Clone, Debug)]
pub struct TimelineOcr {
    /// The document with each sampled cue's text replaced.
    pub subtitle: Subtitle,
    /// How many cues were sampled, recognised, left empty and skipped.
    pub summary: OcrTimelineSummary,
}

/// Read the loaded video at each cue's midpoint and replace the cue texts.
///
/// The document is cloned so a failed or cancelled pass leaves the editor's
/// copy untouched; the caller applies the returned subtitle only on success,
/// as one undo step. An empty language or an empty document is refused before
/// ffmpeg or Tesseract starts.
pub fn recognize_timeline(
    subtitle: &Subtitle,
    video: &Path,
    language: &str,
    cancel: &Cancel,
) -> Result<TimelineOcr, String> {
    let language = language.trim();
    if language.is_empty() {
        return Err("enter a Tesseract language code such as eng or ara".to_string());
    }
    if subtitle.paragraphs.is_empty() {
        return Err("the document has no cues to sample".to_string());
    }
    let mut subtitle = subtitle.clone();
    let summary = media_pipeline::ocr_embedded_subtitles_cancellable(
        &mut subtitle,
        video,
        Some(language),
        cancel,
    )
    .map_err(|error| error.to_string())?;
    Ok(TimelineOcr { subtitle, summary })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ocr_engine::OcrRegion;

    fn region(text: &str, x: i32, y: i32) -> OcrRegion {
        OcrRegion {
            text: text.to_string(),
            bounding_box: (x, y, 20, 10),
            confidence: 0.9,
        }
    }

    fn asset(regions: Vec<OcrRegion>) -> OcrAsset {
        OcrAsset {
            path: PathBuf::from("captions.png"),
            language: "eng".to_string(),
            result: OcrResult {
                image_width: 720,
                image_height: 180,
                regions,
            },
        }
    }

    #[test]
    fn lines_and_cues_follow_reading_order_and_step_by_the_duration() {
        let asset = asset(vec![
            region("second", 0, 40),
            region("first", 0, 0),
            region("third", 0, 80),
        ]);
        assert_eq!(asset.lines(), vec!["first", "second", "third"]);

        let cues = cue_plan(&asset, 1_000.0, 2_500.0);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].text, "first");
        assert_eq!(cues[0].start_ms, 1_000.0);
        assert_eq!(cues[0].end_ms, 3_500.0);
        assert_eq!(cues[1].start_ms, 3_500.0);
        assert_eq!(cues[2].end_ms, 8_500.0);
    }

    #[test]
    fn empty_regions_are_skipped_and_summarised() {
        let asset = asset(vec![
            region("  ", 0, 0),
            region("kept", 0, 20),
            region("", 0, 40),
        ]);
        assert_eq!(asset.lines(), vec!["kept"]);
        assert_eq!(asset.line_count(), 1);
        assert_eq!(asset.summary(), "720x180 · 1 line(s) · eng");
    }

    #[test]
    fn a_cue_plan_clamps_hostile_time_fields() {
        let asset = asset(vec![region("one", 0, 0), region("two", 0, 20)]);

        let cues = cue_plan(&asset, f64::NAN, f64::NAN);
        assert_eq!(cues[0].start_ms, 0.0);
        assert_eq!(
            cues[0].end_ms, DEFAULT_CUE_DURATION_MS,
            "a non-finite duration falls back to the default"
        );

        let cues = cue_plan(&asset, -50.0, 1.0);
        assert_eq!(cues[0].start_ms, 0.0);
        assert_eq!(cues[0].end_ms, MIN_CUE_DURATION_MS);

        let cues = cue_plan(&asset, 0.0, f64::INFINITY);
        assert_eq!(cues[0].end_ms, DEFAULT_CUE_DURATION_MS);

        let cues = cue_plan(&asset, 0.0, 1_000_000.0);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].end_ms, MAX_CUE_DURATION_MS);

        let cues = cue_plan(
            &asset,
            TimeCode::MAX_SUPPORTED_TOTAL_MILLIS - 100.0,
            1_000.0,
        );
        assert_eq!(cues.len(), 1, "no cue starts beyond the supported range");
        assert_eq!(cues[0].end_ms, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
    }

    #[test]
    fn preview_and_replacement_are_character_bounded() {
        let long = "ا".repeat(MAX_CUE_CHARS + 50);
        let asset = asset(vec![
            region(&long, 0, 0),
            region(&long, 0, 20),
            region("tail", 0, 40),
        ]);
        assert_eq!(asset.preview().chars().count(), MAX_PREVIEW_CHARS);
        assert!(
            asset.replacement_text().chars().count() <= MAX_REPLACE_CHARS,
            "the replacement stays inside the cue cap"
        );
        assert!(
            asset.replacement_text().starts_with('ا'),
            "multi-byte text is truncated on a character boundary"
        );
    }

    #[test]
    fn one_image_cannot_insert_more_than_the_cue_cap() {
        let regions = (0..MAX_CUES + 25)
            .map(|index| region(&format!("line {index}"), 0, index as i32))
            .collect();
        let asset = asset(regions);
        assert_eq!(asset.lines().len(), MAX_CUES);
        assert_eq!(cue_plan(&asset, 0.0, 1_000.0).len(), MAX_CUES);
    }

    #[test]
    fn a_cancelled_recognition_refuses_before_a_tool_runs() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = recognize(Path::new("captions.png"), "eng", &cancel)
            .expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn an_empty_language_is_refused_before_tesseract_runs() {
        let error = recognize(Path::new("captions.png"), "   ", &Cancel::new())
            .expect_err("empty language");
        assert!(error.contains("language"));
    }

    #[test]
    fn a_timeline_pass_refuses_an_empty_language_and_an_empty_document() {
        let subtitle = Subtitle::new(vec![core::Paragraph::new(
            1,
            "placeholder",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        )]);

        let error = recognize_timeline(&subtitle, Path::new("clip.mp4"), "  ", &Cancel::new())
            .expect_err("empty language");
        assert!(error.contains("language"));

        let error = recognize_timeline(
            &Subtitle::empty(),
            Path::new("clip.mp4"),
            "eng",
            &Cancel::new(),
        )
        .expect_err("empty document");
        assert!(error.contains("no cues"));
    }

    #[test]
    fn a_cancelled_timeline_pass_changes_nothing_and_runs_no_tool() {
        let subtitle = Subtitle::new(vec![core::Paragraph::new(
            1,
            "placeholder",
            TimeCode::new(0.0),
            TimeCode::new(1_000.0),
        )]);
        let cancel = Cancel::new();
        cancel.cancel();

        let error = recognize_timeline(&subtitle, Path::new("missing.mp4"), "eng", &cancel)
            .expect_err("the flag was set before the pass");
        assert!(error.contains("cancelled"), "{error}");
        assert_eq!(subtitle.paragraphs[0].text, "placeholder");
    }

    #[test]
    fn a_real_tesseract_run_produces_timed_cues() {
        use ocr_engine::TesseractOcr;

        let provider = match TesseractOcr::discover() {
            Ok(provider) => provider,
            Err(error) => {
                eprintln!("skipping desktop OCR test: {error}");
                return;
            }
        };
        let languages = match provider.installed_languages() {
            Ok(languages) => languages,
            Err(error) => {
                eprintln!("skipping desktop OCR test: language probe failed: {error}");
                return;
            }
        };
        if !languages.iter().any(|language| language == "eng") {
            eprintln!("skipping desktop OCR test: eng.traineddata is not installed");
            return;
        }

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/ocr-engine/tests/fixtures/ocr_sample.png");
        let asset = recognize(&fixture, "eng", &Cancel::new())
            .expect("Tesseract reads the committed fixture");
        assert_eq!(
            (asset.result.image_width, asset.result.image_height),
            (720, 180)
        );
        assert!(
            asset.preview().to_uppercase().contains("SUBTITLERUST"),
            "recognised text: {:?}",
            asset.preview()
        );

        let cues = cue_plan(&asset, 5_000.0, 2_000.0);
        assert!(!cues.is_empty());
        assert_eq!(cues[0].start_ms, 5_000.0);
        assert!(cues.iter().all(|cue| cue.end_ms > cue.start_ms));
        assert!(
            cues.windows(2)
                .all(|pair| pair[1].start_ms == pair[0].end_ms)
        );
    }
}
