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

/// Arabic fixture. Provenance: rendered on the development host with Pillow
/// 12.1.1 (libraqm shaping) and Noto Naskh Arabic (SIL OFL 1.1), text
/// `مرحبا بالعالم`. No external dataset or model was downloaded.
fn arabic_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arabic_sample.png")
}

/// Mixed-script fixture. Same provenance as the Arabic fixture; visual layout
/// is `Hello` + `مرحبا` + `world` rendered per run with DejaVu Sans and Noto
/// Naskh Arabic.
fn mixed_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mixed_sample.png")
}

/// Invisible directional marks the parser strips from word text.
const INVISIBLE_MARKS: [char; 8] = [
    '\u{061C}', '\u{200E}', '\u{200F}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{FEFF}',
];

fn has_invisible_mark(text: &str) -> bool {
    text.chars()
        .any(|character| INVISIBLE_MARKS.contains(&character))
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

#[test]
fn tesseract_reads_the_arabic_fixture() {
    let provider = match TesseractOcr::discover() {
        Ok(provider) => provider,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real Arabic Tesseract test: {error}"
            ));
            return;
        }
    };

    let version = match provider.version() {
        Ok(version) => version,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real Arabic Tesseract test: version probe failed: {error}"
            ));
            return;
        }
    };

    let languages = match provider.installed_languages() {
        Ok(languages) => languages,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real Arabic Tesseract test: language probe failed: {error}"
            ));
            return;
        }
    };
    if !languages.iter().any(|language| language == "ara") {
        test_support::external_tool_unavailable(&format!(
            "real Arabic Tesseract test: ara.traineddata is not installed; found {languages:?}"
        ));
        return;
    }

    eprintln!("RUN real Arabic Tesseract test with {version} (languages: {languages:?})");
    let result = provider
        .ocr_file(&arabic_fixture_path(), Some("ara"), None)
        .expect("real Tesseract OCR of the committed Arabic fixture should succeed");

    for region in &result.regions {
        eprintln!(
            "arabic region {:?} confidence {:.3} text {:?}",
            region.bounding_box, region.confidence, region.text
        );
    }

    assert_eq!((result.image_width, result.image_height), (900, 220));
    assert!(!result.regions.is_empty(), "expected at least one region");
    for region in &result.regions {
        assert!(
            (0.0..=1.0).contains(&region.confidence),
            "confidence outside [0.0, 1.0]"
        );
        assert!(
            !has_invisible_mark(&region.text),
            "an invisible bidi mark leaked into {:?}",
            region.text
        );
    }

    // Tesseract 5.5.0 on the development host reads both words of this clean
    // print line above 90% confidence, in logical order (rightmost word
    // first). The assertion is version-bound like the English fixture's.
    let text = result
        .regions
        .iter()
        .map(|region| region.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("recognised arabic text: {text:?}");
    assert!(
        text.contains("مرحبا") && text.contains("بالعالم"),
        "Tesseract did not recognise the Arabic fixture words; got {text:?}"
    );
}

#[test]
fn the_mixed_script_fixture_keeps_the_crate_invariants() {
    let provider = match TesseractOcr::discover() {
        Ok(provider) => provider,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real mixed-script Tesseract test: {error}"
            ));
            return;
        }
    };

    let version = match provider.version() {
        Ok(version) => version,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real mixed-script Tesseract test: version probe failed: {error}"
            ));
            return;
        }
    };

    let languages = match provider.installed_languages() {
        Ok(languages) => languages,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real mixed-script Tesseract test: language probe failed: {error}"
            ));
            return;
        }
    };
    for required in ["eng", "ara"] {
        if !languages.iter().any(|language| language == required) {
            test_support::external_tool_unavailable(&format!(
                "real mixed-script Tesseract test: {required}.traineddata is not installed; found {languages:?}"
            ));
            return;
        }
    }

    eprintln!("RUN real mixed-script Tesseract test with {version}");
    let result = provider
        .ocr_file(&mixed_fixture_path(), Some("eng+ara"), None)
        .expect("real Tesseract OCR of the committed mixed fixture should succeed");

    for region in &result.regions {
        eprintln!(
            "mixed region {:?} confidence {:.3} text {:?}",
            region.bounding_box, region.confidence, region.text
        );
    }

    // Structural invariants only. Tesseract's mixed-script accuracy is model
    // and host dependent (measured on 5.5.0: the Arabic run between English
    // words was only partially recognised), so this test pins the crate's
    // contract — bounded confidence and stripped invisible marks — and not
    // recognition quality.
    assert!(!result.regions.is_empty(), "expected at least one region");
    for region in &result.regions {
        assert!(
            (0.0..=1.0).contains(&region.confidence),
            "confidence outside [0.0, 1.0]"
        );
        assert!(
            !has_invisible_mark(&region.text),
            "an invisible bidi mark leaked into {:?}",
            region.text
        );
    }
}
