//! Fixture parity tests: the original repository's own sample files, parsed and
//! round-tripped by the Rust engine. These are the first end of the C#-suite
//! conversion described in `AUDIT/TESTING_PLAN.md`.
//!
//! `clippy.toml` disallows unbounded `std::fs::read` for untrusted input. The
//! fixtures here are trusted, repo-committed, and bounded (largest is ~41 KB),
//! so the test-only read is allowed explicitly.

#![allow(clippy::disallowed_methods)]

use std::fs;

use subtitle_formats::formats::{Ass, EbuTtD, MatroskaChaptersXml, Srt, Vtt};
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
fn cp1251_sample_keeps_its_cyrillic_text() {
    // The original repository ships this windows-1251 fixture specifically to
    // test detection. The high bytes must decode to Cyrillic, not replacement
    // characters.
    let (text, encoding) = decode(
        &fs::read(format!(
            "{}/tests/fixtures/auto_detect_windows-1251.srt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    );
    assert_eq!(encoding.to_string(), "windows-1251");
    assert!(text.contains("-->"), "time code lines survive decoding");
    assert!(text.contains("Г О Р Ш Т А К"), "Cyrillic survives: {text}");
    assert!(
        text.contains("www.titlovi.com"),
        "ASCII content survives decoding"
    );
}

#[test]
fn a_cyrillic_fixture_written_for_this_engine_is_detected() {
    let (text, encoding) = decode(
        &fs::read(format!(
            "{}/tests/fixtures/auto_detect_windows-1251-rust.srt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    );
    assert_eq!(encoding.to_string(), "windows-1251");
    assert!(text.contains("Привет, мир!"));
    assert!(text.contains("Кириллица должна читаться."));
}

#[test]
fn a_windows_1256_arabic_fixture_is_detected_and_remains_arabic() {
    let (text, encoding) = decode(
        &fs::read(format!(
            "{}/tests/fixtures/auto_detect_windows-1256.srt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    );
    assert_eq!(encoding.to_string(), "windows-1256");
    assert!(text.contains("مرحبا بالعالم، هذه ترجمة عربية."));
    assert!(text.contains("يجب أن تبقى الحروف العربية سليمة."));

    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut subtitle = Subtitle::empty();
    Srt.load_subtitle(&mut subtitle, &lines, "arabic.srt")
        .unwrap();
    assert_eq!(subtitle.len(), 2);
    assert_eq!(
        subtitle.get_paragraph(0).unwrap().text,
        "مرحبا بالعالم، هذه ترجمة عربية."
    );
}

#[test]
fn ebu_tt_d_broadcaster_fixture_matches_the_csharp_expectations() {
    // This is the prefixed, referentially styled document from the original
    // EbuTtDTest.LoadsExternalSample, not a writer-generated fixture.
    let (_text, lines) = read("ebu-tt-d.xml");
    assert!(EbuTtD.is_mine(&lines, "ebu-tt-d.xml"));
    let mut subtitle = Subtitle::empty();
    EbuTtD
        .load_subtitle(&mut subtitle, &lines, "ebu-tt-d.xml")
        .unwrap();
    assert_eq!(subtitle.len(), 1);
    let paragraph = subtitle.get_paragraph(0).unwrap();
    assert_eq!(paragraph.start_time.total_milliseconds(), 1240.0);
    assert_eq!(paragraph.end_time.total_milliseconds(), 3120.0);
    assert_eq!(paragraph.text, "Erste Zeile\n<i>kursive zweite Zeile</i>");
    assert_eq!(paragraph.language, "de");

    let written = EbuTtD.to_text(&subtitle, String::new()).unwrap();
    let written_lines: Vec<String> = written.lines().map(str::to_string).collect();
    let mut reread = Subtitle::empty();
    EbuTtD
        .load_subtitle(&mut reread, &written_lines, "round-trip.xml")
        .unwrap();
    assert_eq!(reread.get_paragraph(0).unwrap().text, paragraph.text);
    assert_eq!(
        reread
            .get_paragraph(0)
            .unwrap()
            .start_time
            .total_milliseconds(),
        1240.0
    );
    assert_eq!(
        reread
            .get_paragraph(0)
            .unwrap()
            .end_time
            .total_milliseconds(),
        3120.0
    );
}

#[test]
fn matroska_chapters_fixture_reads_the_csharp_shaped_document() {
    let (_text, lines) = read("matroska-chapters.xml");
    let format = MatroskaChaptersXml;
    assert!(format.is_mine(&lines, "matroska-chapters.xml"));

    let chapters = MatroskaChaptersXml::parse_chapters(&lines.join("\n"))
        .expect("the Matroska chapter fixture parses");
    assert_eq!(chapters.len(), 3);
    assert_eq!(chapters[0].title, "Opening & Welcome");
    assert_eq!(chapters[0].start_milliseconds, 0.0);
    assert!(!chapters[0].nested);
    assert!(chapters[1].nested);
    assert_eq!(chapters[1].title, "The Middle Bit");

    let mut subtitle = Subtitle::empty();
    format
        .load_subtitle(&mut subtitle, &lines, "matroska-chapters.xml")
        .expect("the fixture loads");
    assert_eq!(subtitle.len(), 3);
    assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Opening & Welcome");
    assert_eq!(
        subtitle
            .get_paragraph(0)
            .unwrap()
            .start_time
            .total_milliseconds(),
        0.0
    );
    assert_eq!(
        subtitle
            .get_paragraph(0)
            .unwrap()
            .end_time
            .total_milliseconds(),
        10_000.0,
        "ChapterTimeEnd is ignored just as it is in C#"
    );
    assert_eq!(
        subtitle
            .get_paragraph(1)
            .unwrap()
            .start_time
            .total_milliseconds(),
        10_000.0
    );
    assert_eq!(
        subtitle
            .get_paragraph(2)
            .unwrap()
            .start_time
            .total_milliseconds(),
        3_725_500.0
    );
    assert_eq!(subtitle.get_paragraph(2).unwrap().text, "Finale & Credits");
    assert_eq!(
        subtitle
            .get_paragraph(2)
            .unwrap()
            .end_time
            .total_milliseconds(),
        3_729_500.0
    );
    assert_eq!(
        subtitle.get_paragraph(0).unwrap().language,
        "",
        "the C# reader ignores ChapterLanguage"
    );

    let written = format
        .to_text(&subtitle, String::new())
        .expect("the fixture writes");
    assert!(written.contains("<ChapterLanguage>und</ChapterLanguage>"));
    let mut reread = Subtitle::empty();
    format
        .load_subtitle(
            &mut reread,
            &written.lines().map(str::to_string).collect::<Vec<_>>(),
            "round-trip.xml",
        )
        .expect("the written fixture loads");
    assert_eq!(reread.len(), 3);
    for (original, round_trip) in subtitle.paragraphs.iter().zip(&reread.paragraphs) {
        assert_eq!(round_trip.text, original.text);
        assert_eq!(
            round_trip.start_time.total_milliseconds(),
            original.start_time.total_milliseconds()
        );
        assert_eq!(
            round_trip.end_time.total_milliseconds(),
            original.end_time.total_milliseconds()
        );
    }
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
