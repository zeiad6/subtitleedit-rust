//! Real Tesseract inference test.
//!
//! The test skips (with a printed reason) when the `tesseract` binary or its
//! English traineddata is not installed. When both are present it OCRs the
//! committed PNG fixture and asserts that Tesseract actually recognised the
//! expected word. CI sets `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, which turns
//! the same missing-tool condition into a failure instead of a skip.

use ocr_engine::TesseractOcr;
use std::path::PathBuf;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ocr_sample.png")
}

#[test]
fn tesseract_reads_the_fixture_image() {
    let provider = match TesseractOcr::discover() {
        Ok(provider) => provider,
        Err(error) => {
            test_support::external_tool_unavailable(&format!("real Tesseract test: {error}"));
            return;
        }
    };

    let version = match provider.version() {
        Ok(version) => version,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real Tesseract test: version probe failed: {error}"
            ));
            return;
        }
    };

    let languages = match provider.installed_languages() {
        Ok(languages) => languages,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real Tesseract test: language probe failed: {error}"
            ));
            return;
        }
    };
    if !languages.iter().any(|language| language == "eng") {
        test_support::external_tool_unavailable(&format!(
            "real Tesseract test: eng.traineddata is not installed; found {languages:?}"
        ));
        return;
    }

    eprintln!("RUN real Tesseract test with {version} (languages: {languages:?})");
    let result = provider
        .ocr_file(&fixture_path(), Some("eng"), None)
        .expect("real Tesseract OCR of the committed fixture should succeed");

    for region in &result.regions {
        eprintln!(
            "region {:?} confidence {:.3} text {:?}",
            region.bounding_box, region.confidence, region.text
        );
    }
    let text = result
        .regions
        .iter()
        .map(|region| region.text.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    eprintln!(
        "recognised text: {text:?}; image {}x{}; {} regions",
        result.image_width,
        result.image_height,
        result.regions.len()
    );

    assert_eq!(result.image_width, 720);
    assert_eq!(result.image_height, 180);
    assert!(!result.regions.is_empty(), "expected at least one region");
    assert!(
        text.to_uppercase().contains("SUBTITLERUST"),
        "Tesseract did not recognise the fixture word; got {text:?}"
    );
    assert!(
        result
            .regions
            .iter()
            .all(|region| (0.0..=1.0).contains(&region.confidence)),
        "confidence outside [0.0, 1.0]"
    );
}
