//! Real whisper.cpp integration test.
//!
//! The test skips (with a printed reason) when `whisper-cli` is not installed
//! or `SUBTITLE_RUST_WHISPER_MODEL` is not set to a model file. CI's
//! `media-ocr` job cannot install `whisper-cli`, so the separate `asr-engine`
//! step reports the skip; a developer machine with both runs the real child
//! and proves the JSON sidecar and its schema match upstream. Strict mode
//! (`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`) turns a missing prerequisite
//! into a failure.
//!
//! Every other runtime test uses a fake script; this one is the only place
//! that asserts a real whisper-cli recognizes speech and returns word-level
//! timestamps from the committed espeak-ng generated clip.

use std::fs;
use std::path::{Path, PathBuf};

use asr_engine::runtime::WhisperCli;

const MODEL_ENV: &str = "SUBTITLE_RUST_WHISPER_MODEL";
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/speech.wav");

#[test]
fn real_whisper_cli_transcribes_speech_into_aligned_words() {
    let provider = match WhisperCli::discover() {
        Ok(provider) => provider,
        Err(error) => {
            test_support::external_tool_unavailable(&format!("real whisper.cpp ASR test: {error}"));
            return;
        }
    };
    let Some(model) = std::env::var_os(MODEL_ENV).map(PathBuf::from) else {
        test_support::external_tool_unavailable(&format!(
            "real whisper.cpp ASR test: {MODEL_ENV} is not set to a whisper.cpp model file"
        ));
        return;
    };
    if !model.is_file() {
        test_support::external_tool_unavailable(&format!(
            "real whisper.cpp ASR test: {MODEL_ENV} does not name a file: {}",
            model.display()
        ));
        return;
    }

    let directory = tempfile::tempdir().expect("temp dir");
    let audio = directory.path().join("speech.wav");
    fs::copy(FIXTURE, &audio).expect("the speech fixture copies");

    let segments = provider
        .with_model(&model)
        .expect("the model path is accepted")
        .with_language("en")
        .expect("the language is accepted")
        .transcribe_file(&audio, None, None, None)
        .expect("the real whisper-cli transcribes the fixture");

    assert!(
        segments.len() >= 3,
        "a spoken sentence should yield word segments, got {segments:?}"
    );
    let mut last_end: f64 = 0.0;
    for segment in &segments {
        assert!(!segment.word.trim().is_empty(), "blank word: {segment:?}");
        assert!(
            segment.start_ms >= 0.0 && segment.end_ms >= segment.start_ms,
            "invalid timing: {segment:?}"
        );
        last_end = last_end.max(segment.end_ms);
    }
    assert!(last_end > 0.0, "timestamps should advance past zero");
    let joined = segments
        .iter()
        .map(|segment| segment.word.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    assert!(
        joined.contains("speech") && joined.contains("recognition"),
        "unexpected transcript: {joined}"
    );

    let subtitle = asr_engine::align_to_subtitle(&segments, 800.0).expect("words align");
    assert!(
        !subtitle.paragraphs.is_empty(),
        "aligned cues should not be empty"
    );
    assert!(
        subtitle
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.text.to_lowercase().contains("speech")),
        "the aligned cue lost the transcript: {subtitle:?}"
    );

    let mut sidecar = audio.as_os_str().to_os_string();
    sidecar.push(".json");
    assert!(
        !Path::new(&sidecar).exists(),
        "the adapter removes the sidecar transcript after parsing"
    );
}
