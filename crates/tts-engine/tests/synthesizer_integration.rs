//! Real-synthesizer integration test.
//!
//! The test skips (with a printed reason) when neither `piper` nor
//! `espeak-ng` is installed. CI's `media-ocr` job installs `espeak-ng` and
//! sets `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, which turns that missing
//! tool into a failure, so the hosted job proves the real process runs. A
//! developer machine without either tool skips loudly instead of pretending.
//!
//! Every other synthesizer test uses a fake script; this one is the only
//! place that asserts a real engine writes playable WAV audio for both
//! English and Arabic text.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use tts_engine::tts::Synthesizer;

const ENGLISH_TEXT: &str = "Hello from Subtitle Edit Rust.";
const ARABIC_TEXT: &str = "مرحبا بكم في عالم الترجمة";

/// Every synthesizer WAV starts with a RIFF/WAVE header. Checking it (rather
/// than only a non-zero file length) proves the child wrote an audio file
/// instead of an error message or an empty placeholder.
fn assert_wave_file(path: &Path) {
    let length = fs::metadata(path)
        .expect("the synthesized WAV has metadata")
        .len();
    assert!(
        length > 1_000,
        "a synthesized clip should hold audio, got {length} bytes"
    );
    let mut header = [0u8; 12];
    File::open(path)
        .expect("the synthesized WAV opens")
        .read_exact(&mut header)
        .expect("the WAV header reads");
    assert_eq!(&header[0..4], b"RIFF", "missing RIFF marker");
    assert_eq!(&header[8..12], b"WAVE", "missing WAVE marker");
}

#[test]
fn real_synthesizer_writes_english_and_arabic_wav() {
    let synthesizer = match Synthesizer::discover() {
        Ok(synthesizer) => synthesizer,
        Err(error) => {
            test_support::external_tool_unavailable(&format!("real synthesizer test: {error}"));
            return;
        }
    };

    let version = synthesizer
        .version()
        .expect("the discovered synthesizer answers --version");
    assert!(
        !version.trim().is_empty(),
        "the synthesizer reported an empty version"
    );

    let directory = tempfile::tempdir().expect("temp dir");
    let english = directory.path().join("english.wav");
    synthesizer
        .synthesize_file(ENGLISH_TEXT, &english, None)
        .expect("the real synthesizer writes English audio");
    assert_wave_file(&english);

    let arabic = directory.path().join("arabic.wav");
    synthesizer
        .synthesize_file(ARABIC_TEXT, &arabic, None)
        .expect("the real synthesizer writes Arabic audio");
    assert_wave_file(&arabic);
}
