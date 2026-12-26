//! Real whisper.cpp Arabic forced-alignment integration test.
//!
//! The test skips (with a printed reason) when `whisper-cli` is not installed
//! or `SUBTITLE_RUST_WHISPER_MODEL` is not set to a model file.
//! `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` turns a missing prerequisite into
//! a failure, so the hosted Arabic benchmark job proves the real child runs.
//!
//! The fixture `tests/fixtures/arabic.wav` is espeak-ng Arabic speech for the
//! vocalized transcript below (99,884 bytes, 22,050 Hz mono 16-bit PCM). The
//! reference keeps its diacritics; whisper.cpp recognizes mostly unvocalized
//! words, so alignment has to match across diacritics and interpolate the word
//! the recognizer did not quite hear.

use std::fs;
use std::path::PathBuf;

use asr_engine::runtime::WhisperCli;
use forced_alignment::{align_segments, align_with};

const MODEL_ENV: &str = "SUBTITLE_RUST_WHISPER_MODEL";
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/arabic.wav");
const ARABIC_TRANSCRIPT: &str = "كَيْفَ حَالُكَ يَا صَدِيقِي";

#[test]
fn real_whisper_cli_aligns_an_arabic_transcript() {
    let provider = match WhisperCli::discover() {
        Ok(provider) => provider,
        Err(error) => {
            test_support::external_tool_unavailable(&format!(
                "real whisper.cpp Arabic alignment test: {error}"
            ));
            return;
        }
    };
    let Some(model) = std::env::var_os(MODEL_ENV).map(PathBuf::from) else {
        test_support::external_tool_unavailable(&format!(
            "real whisper.cpp Arabic alignment test: {MODEL_ENV} is not set to a whisper.cpp model file"
        ));
        return;
    };
    if !model.is_file() {
        test_support::external_tool_unavailable(&format!(
            "real whisper.cpp Arabic alignment test: {MODEL_ENV} does not name a file: {}",
            model.display()
        ));
        return;
    }

    let directory = tempfile::tempdir().expect("temp dir");
    let audio = directory.path().join("arabic.wav");
    fs::copy(FIXTURE, &audio).expect("the Arabic fixture copies");

    let subtitle = align_with(&provider, &model, &audio, ARABIC_TRANSCRIPT, "ar")
        .expect("the real whisper-cli aligns the Arabic fixture");
    assert_eq!(
        subtitle.paragraphs.len(),
        1,
        "the short transcript fits on one line: {subtitle:?}"
    );
    assert_eq!(
        subtitle.paragraphs[0].text, ARABIC_TRANSCRIPT,
        "the aligned text must keep the reference wording and diacritics"
    );
    let start = subtitle.paragraphs[0].start_time.total_milliseconds;
    let end = subtitle.paragraphs[0].end_time.total_milliseconds;
    assert!(start >= 0.0, "negative start: {start}");
    assert!(end > start, "timestamps did not advance: {start}..{end}");
    assert!(
        end <= 5_000.0,
        "aligned end {end} ms is outside the 2.3 s fixture"
    );

    let mut sidecar = audio.as_os_str().to_os_string();
    sidecar.push(".json");
    assert!(
        !std::path::Path::new(&sidecar).exists(),
        "the adapter removes the transcript sidecar after parsing"
    );

    let recognized = provider
        .with_model(&model)
        .expect("the model path is accepted")
        .with_language("ar")
        .expect("the language is accepted")
        .transcribe_file(&audio, None, None, None)
        .expect("the real whisper-cli recognizes the Arabic fixture");
    let recognized_words: Vec<String> = recognized
        .iter()
        .map(|segment| {
            segment
                .word
                .chars()
                .filter(|ch| ch.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect();
    let anchors = ["كيف", "يا", "صديقي"];
    let matched = anchors
        .iter()
        .filter(|anchor| recognized_words.iter().any(|word| word == *anchor))
        .count();
    assert!(
        matched >= 2,
        "expected at least two exact anchors in {recognized_words:?}"
    );

    let aligned = align_segments(ARABIC_TRANSCRIPT, &recognized)
        .expect("the recognized tokens align to the reference transcript");
    assert_eq!(aligned.len(), 4, "one segment per reference word");
    let mut previous_end = 0.0;
    for segment in &aligned {
        assert!(
            segment.start_ms >= 0.0 && segment.end_ms >= segment.start_ms,
            "invalid word timing: {segment:?}"
        );
        assert!(
            segment.start_ms >= previous_end - 1e-6,
            "word timings are not monotonic: {aligned:?}"
        );
        previous_end = segment.end_ms;
    }
}
