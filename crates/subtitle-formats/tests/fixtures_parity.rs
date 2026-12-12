//! Fixture parity tests: the original repository's own sample files, parsed and
//! round-tripped by the Rust engine. These are the first end of the C#-suite
//! conversion described in `AUDIT/TESTING_PLAN.md`.
//!
//! `clippy.toml` disallows unbounded `std::fs::read` for untrusted input. The
//! fixtures here are trusted, repo-committed, and bounded (largest is ~41 KB),
//! so the test-only read is allowed explicitly.

#![allow(clippy::disallowed_methods)]

use std::fs;

use subtitle_formats::formats::{Ass, Srt, Vtt};
use subtitle_formats::text::decode;
use subtitle_formats::{Subtitle, SubtitleFormat};

fn read(name: &str) -> (String, Vec<String>) {
    let bytes = fs::read(format!(
        "{}/tests/fixtures/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .unwrap();
    let (text, _encoding) = decode(&bytes);
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    (text, lines)
}

#[test]
fn seconv_fixture_test_srt_round_trips() {
    let (text, lines) = read("test.srt");
    let srt = Srt;
    let mut subtitle = Subtitle::empty();
    srt.load_subtitle(&mut subtitle, &lines, "test.srt")
        .unwrap();
    assert_eq!(subtitle.len(), 3, "three cues in test.srt");
    assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Hello, World!");
    assert_eq!(
        subtitle.get_paragraph(2).unwrap().text,
        "Testing SeConv subtitle converter."
    );
    let rendered = srt.to_text(&subtitle, String::new()).unwrap();
    // The fixture's own bytes, modulo line-ending and BOM normalization.
    let normalized: String = text.replace("\r\n", "\n").replace('\u{FEFF}', "");
    assert_eq!(rendered.trim(), normalized.trim());
}

#[test]
fn seconv_fixture_test2_srt_parses() {
    let (_text, lines) = read("test2.srt");
    let srt = Srt;
    let mut subtitle = Subtitle::empty();
    srt.load_subtitle(&mut subtitle, &lines, "test2.srt")
        .unwrap();
    assert!(!subtitle.is_empty(), "test2.srt has at least one cue");
}

#[test]
fn cp1251_sample_survives_decoding_with_a_known_gap() {
    // KNOWN GAP (tracked in AUDIT/SUBTITLE_FORMATS_PROGRESS.md): the fixture is
    // windows-1251. The current decoder handles UTF-8/UTF-16 only, so the
    // high bytes become replacement characters; structure must still survive.
    // The C# builds this via libse/DetectEncoding — porting it is a wave-3 item.
    let (text, _encoding) = decode(
        &fs::read(format!(
            "{}/tests/fixtures/auto_detect_windows-1251.srt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    );
    assert!(text.contains("-->"), "time code lines survive decoding");
    assert!(
        text.contains("www.titlovi.com"),
        "ASCII content survives decoding"
    );
}

#[test]
fn detection_claims_the_right_family_for_each_fixture() {
    let (_t, srt_lines) = read("test.srt");
    assert!(Srt.is_mine(&srt_lines, "test.srt"));
    assert!(!Ass.is_mine(&srt_lines, "test.srt"));
    assert!(!Vtt.is_mine(&srt_lines, "test.srt"));
}

#[test]
fn seconv_fixture_test_vtt_round_trips() {
    let (_text, lines) = read("test.vtt");
    let vtt = Vtt;
    let mut subtitle = Subtitle::empty();
    vtt.load_subtitle(&mut subtitle, &lines, "test.vtt")
        .unwrap();
    assert_eq!(subtitle.len(), 3, "three cues in test.vtt");
    assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Hello, World!");
    let rendered = vtt.to_text(&subtitle, String::new()).unwrap();
    assert_eq!(
        rendered,
        "WEBVTT\n\n00:00:01.000 --> 00:00:04.000\nHello, World!\n\n00:00:05.000 --> 00:00:08.000\nThis is a test subtitle.\n\n00:00:10.000 --> 00:00:13.000\nTesting SeConv subtitle converter."
    );
}

#[test]
fn seconv_fixture_test2_vtt_parses() {
    let (_text, lines) = read("test2.vtt");
    let vtt = Vtt;
    let mut subtitle = Subtitle::empty();
    vtt.load_subtitle(&mut subtitle, &lines, "test2.vtt")
        .unwrap();
    assert_eq!(subtitle.len(), 2, "two cues in test2.vtt");
    assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Second test file");
}

#[test]
fn seconv_fixture_test_ass_round_trips() {
    let (text, lines) = read("test.ass");
    let ass = Ass;
    let mut subtitle = Subtitle::empty();
    ass.load_subtitle(&mut subtitle, &lines, "test.ass")
        .unwrap();
    assert_eq!(subtitle.len(), 3, "three cues in test.ass");
    assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Hello, World!");
    assert_eq!(subtitle.get_paragraph(0).unwrap().extra, "Default");
    let rendered = ass.to_text(&subtitle, "test".to_string()).unwrap();
    // The header (styles included) survives; the dialogue lines re-emit in the
    // standard field order.
    assert!(rendered.contains("[V4+ Styles]"), "{rendered}");
    assert!(rendered.contains("Style: Default,Arial,20,&H00FFFFFF"));
    assert!(
        rendered.contains("Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,Hello, World!"),
        "{rendered}"
    );
    let normalized: String = text.replace("\r\n", "\n").replace('\u{FEFF}', "");
    assert_eq!(rendered.trim(), normalized.trim());
}
