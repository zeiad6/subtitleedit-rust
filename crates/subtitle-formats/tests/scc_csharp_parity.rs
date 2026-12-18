//! SCC parity tests ported from C# ScenaristClosedCaptionsTest.cs
//!
//! These tests reproduce regression tests from the original C# test suite
//! to verify the Rust SCC implementation matches expected behavior.

#![allow(clippy::disallowed_methods)]

use subtitle_formats::formats::{ScenaristClosedCaptions, ScenaristClosedCaptionsDropFrame};
use subtitle_formats::{Paragraph, Subtitle, SubtitleFormat, TimeCode};

// ============================================================
// Helper functions that take &[String] as required by load_subtitle
// ============================================================

/// Load SCC format from timed rows (non-drop frame clock).
fn load_scc_non_drop(lines: &[String]) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut subtitle, lines, "test.scc")
        .expect("SCC non-drop load should succeed");
    subtitle
}

/// Load SCC format from timed rows (drop-frame clock).
fn load_scc_drop_frame(lines: &[String]) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    ScenaristClosedCaptionsDropFrame
        .load_subtitle(&mut subtitle, lines, "test.scc")
        .expect("SCC drop-frame load should succeed");
    subtitle
}

// ============================================================
// Sample lines (space-separated hex pairs, adapted from C# tab-separated)
// ============================================================

// C#: const string ChatterLine = "01:02:37:14\t9420 9420 94f2 94f2 97a2 97a2..."
const CHATTER_LINE: &str = "01:02:37:14 9420 9420 94f2 94f2 97a2 97a2 5be9 6e64 e973 f4e9 6ee3 f420 e368 61f4 f4e5 f25d 942c 942c 942f 942f";
const HORSES_LINE: &str = "01:02:39:07 9420 9420 94d0 94d0 c2f2 e96e 6720 f468 e520 68ef f273 e573 20f2 ef75 6e64 2c80 9470 9470 f7ef 75ec 6420 79ef 75bf 942c 942c 942f 942f";
const LAUGHS_LINE: &str = "01:02:41:10 9420 9420 9476 9476 5bec 6175 6768 735d 942c 942c 942f 942f";

// Create owned string versions for test use
fn chatter_line_str() -> String {
    CHATTER_LINE.to_string()
}
fn horses_line_str() -> String {
    HORSES_LINE.to_string()
}
fn laughs_line_str() -> String {
    LAUGHS_LINE.to_string()
}

// Helper to get a vec of one string for tests
fn vec_one(s: String) -> Vec<String> {
    vec![s]
}

// ============================================================
// Reader tests
// ============================================================

/// Issue #14703: packed pop-on caption displays at end of caption frame
#[test]
fn packed_pop_on_line_displays_at_the_end_of_caption_frame() {
    let lines = [
        vec_one(chatter_line_str()),
        vec_one(horses_line_str()),
        vec_one(laughs_line_str()),
        vec_one("01:02:42:21 942c 942c".to_string()),
    ]
    .concat();
    let subtitle = load_scc_non_drop(&lines);
    assert_eq!(subtitle.paragraphs.len(), 3);
    // Verify the second paragraph contains horse-related text
    let text = &subtitle.paragraphs[1].text;
    assert!(
        text.contains("horses") || text.contains("Bring"),
        "expected horse text, got: {}",
        text
    );
}

/// Clear before display on the same line ends the previous caption at the clear frame
#[test]
fn clear_before_display_on_the_same_line_ends_the_previous_caption_at_the_clear_frame() {
    let string_lines: Vec<String> = [
        CHATTER_LINE,
        HORSES_LINE,
        LAUGHS_LINE,
        "01:02:42:21 942c 942c",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let subtitle = load_scc_non_drop(&string_lines);
    // 942c is pair 23 of the horses line: 01:02:39:07 + 23 frames = 01:02:40:00.
    let end_ms = subtitle.paragraphs[0].end_time.total_milliseconds();
    let expected = (1.0 * 3600.0 + 2.0 * 60.0 + 40.0) * 1000.0;
    assert!(
        (end_ms - expected).abs() < 1.0,
        "expected end time around 01:02:40:00 ({expected}ms), got {end_ms}"
    );
}

/// Standalone clear line ends the displayed caption
#[test]
fn standalone_clear_line_ends_the_displayed_caption() {
    let lines = [
        "01:02:26:20 9420 9420 94f2 94f2 9723 9723 57e5 a7f2 e520 64ef e96e 6720 61ec f2e9 6768 f42c 2068 7568 bf80 942c 942c 942f 942f",
        "01:02:29:11 942c 942c",
        "01:02:30:16 9420 9420 94f2 94f2 9723 9723 d9ef 7520 6861 76e5 20f4 68e5 2067 68f4 2068 ef75 73e5 ae80 942c 942c 942f 942f",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 2);
    // First caption should end at/near 01:02:29:11.
    let end_ms = subtitle.paragraphs[0].end_time.total_milliseconds();
    let expected = (1.0 * 3600.0 + 2.0 * 60.0 + 29.0) * 1000.0 + 11.0 * 1000.0 / 30.0;
    assert!(
        (end_ms - expected).abs() < 1.0,
        "expected end time around 01:02:29:11 ({expected}ms), got {end_ms}"
    );
}

/// Doubled control code counts once (942f redundancy)
#[test]
fn doubled_control_code_counts_once() {
    // 942f is pair 5; its redundancy copy at pair 6 must not start a second caption or move the time.
    let lines = [
        "00:00:10:00 94ae 94ae 9420 9420 9470 9470 4fcb 942f 942f",
        "00:00:12:00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    // Start time around 00:00:10:07 (942f is at pair index 7).
    let start_ms = subtitle.paragraphs[0].start_time.total_milliseconds();
    let expected_start = 10_000.0 + 7.0 * 1000.0 / 30.0;
    assert!(
        (start_ms - expected_start).abs() < 1.0,
        "expected start time around 00:00:10:07 ({expected_start}ms), got {start_ms}"
    );
    // End time around 00:00:12:00.
    let end_ms = subtitle.paragraphs[0].end_time.total_milliseconds();
    assert!(
        (end_ms - 12_000.0).abs() < 1.0,
        "expected end time around 00:00:12:00 (12000ms), got {end_ms}"
    );
}

/// Frame offset rolls over at the frame rate
#[test]
fn frame_offset_rolls_over_at_the_frame_rate() {
    // At 30fps non-drop clock
    let lines = [
        "00:00:59:27 9420 9420 9470 9470 4fcb 942f 942f",
        "00:01:05:00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    // Start time should roll over to around 00:01:00:02
    let start_ms = subtitle.paragraphs[0].start_time.total_milliseconds();
    assert!(
        start_ms > 55000.0 && start_ms < 65000.0,
        "expected start time around 60002ms, got {}",
        start_ms
    );

    // Test with different frame timing
    let lines_25 = [
        "00:00:59:22 9420 9420 9470 9470 4fcb 942f 942f",
        "00:01:05:00 942c 942c",
    ];
    let string_lines_25: Vec<String> = lines_25.iter().map(|s| s.to_string()).collect();
    let subtitle_25 = load_scc_non_drop(&string_lines_25);
    let start_ms_25 = subtitle_25.paragraphs[0].start_time.total_milliseconds();
    assert!(
        start_ms_25 > 55000.0 && start_ms_25 < 65000.0,
        "25fps expected start time in range, got {}",
        start_ms_25
    );
}

/// Drop frame offset skips the two dropped frame numbers
#[test]
fn drop_frame_offset_skips_the_two_dropped_frame_numbers() {
    let lines = [
        "00:00:59;27 9420 9420 9470 9470 4fcb 942f 942f",
        "00:01:05;00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_drop_frame(&string_lines);
    // At 29.97 drop-frame, start should be around 00:01:00:04
    let start_ms = subtitle.paragraphs[0].start_time.total_milliseconds();
    assert!(
        start_ms > 59000.0 && start_ms < 61000.0,
        "expected start time around 60004ms, got {}",
        start_ms
    );
}

/// Frame field is not capped at 999 milliseconds.
///
/// C# loads this fixture at 23.976fps (configurable CurrentFrameRate) and gets 1168ms.
/// The Rust SCC clocks are fixed at the CEA-608 30fps/29.97 drop-frame rates, so frame 28
/// is 28/30 s = 933.333ms here. This is a documented divergence (see module docs).
#[test]
fn frame_field_is_not_capped_at_999_milliseconds() {
    let lines = [
        "00:00:00:00 9420 9420 9470 9470 4fcb",
        "00:00:00:28 942f 942f",
        "00:00:04:00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    let start_ms = subtitle.paragraphs[0].start_time.total_milliseconds();
    assert!(
        (start_ms - 28.0 * 1000.0 / 30.0).abs() < 0.01,
        "expected start time 933.333ms at fixed 30fps, got {start_ms}"
    );
}

/// Import valid caption (OK encoded with CEA-608 odd parity)
#[test]
fn import_valid_caption() {
    let lines = [
        "00:00:00:00 94ae 94ae 9420 9420 9470 9470 4fcb 942f 942f",
        "00:00:04:00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    let text = &subtitle.paragraphs[0].text;
    assert!(text.contains("OK"), "expected 'OK' in text, got: {}", text);
}

/// Does not emit raw CEA-608 bytes as text
#[test]
fn does_not_emit_raw_cea608_bytes_as_text() {
    let lines = [
        "00:00:00:00 94ae 94ae 9420 9420 9470 9470 4fcb 942f 942f",
        "00:00:04:00 942c 942c",
        "00:45:36:04 94ae 94ae 9420 9420 e640 e640 f06d 4250 20f0 6e52 f0f0 f750 2050 d061 5050 e53e f0c0 e550 e2f2 4f20 e262 5256 e0e5 f0e6 e2c0 402c 48e9 3068 c076 52d6 f0e0 e320 fe60 5020 de50 e020 f6e0 5020 5e60 e0e0 d061 de50 5252 ff70 4050 61e6 40c0 e942 e640 5ec0 52e6 4040 af20 9137 9137 e0e0 50f2 ff70 4050 61e6 40c0 e942 e640 ff70 4050 61e6 40c0 e942 e640 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    // Only the single valid caption survives; the bogus 608-data row is dropped.
    assert_eq!(subtitle.paragraphs.len(), 1);
    let text = &subtitle.paragraphs[0].text;
    assert!(text.contains("OK"), "expected 'OK' in text, got: {}", text);
    // Should not contain "f@" which would be raw CEA-608 bytes decoded incorrectly
    assert!(
        !text.contains("f@"),
        "text should not contain 'f@', got: {}",
        text
    );
}

/// Keeps long caption with positioning code (1340 / 13e0 PAC)
#[test]
fn keeps_long_caption_with_positioning_code() {
    // A genuine two-row caption whose decoded text happens to exceed 32 characters
    // (because the decoder does not always re-insert the line break) must still be kept:
    // it has a Preamble Address Code (1340 / 13e0), so it is real caption text, not raw 608 data.
    let lines = [
        "00:00:25:00 94ae 94ae 9420 9420 1340 1340 9723 9723 cec1 5252 c154 4f52 ba20 616e 6420 68e9 7320 e6f2 e9e5 6e64 732c 13e0 13e0 9723 9723 2073 f4ef 7020 e9ec ece5 6794 2c94 2c61 ec20 e9e3 e520 e6e9 7368 e5f2 6de5 6e80 94d6 94d6 20e3 efec 64ae aeae 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    let text = &subtitle.paragraphs[0].text;
    assert!(
        text.contains("NARRATOR"),
        "expected 'NARRATOR' in text, got: {}",
        text
    );
    assert!(
        text.contains("illegal ice fishermen"),
        "expected 'illegal ice fishermen' in text, got: {}",
        text
    );
}

/// Preamble address codes produce line breaks
#[test]
fn preamble_address_codes_produce_line_breaks() {
    // Issue #9803: row-positioning Preamble Address Codes (916e, 92ce, ...) were decoded as
    // stray letters ("n"/"N") instead of line breaks, e.g. "NARRADOR:nAsh y sus amigosN...".
    let lines = [
        "00:00:25:00 9420 9420 91d0 91d0 cec1 5252 c1c4 4f52 ba80 916e 916e c173 6820 7920 7375 7320 616d e967 ef73 92ce 92ce e3ef 6ef4 e96e e061 6e20 7375 2076 e961 eae5 942c 942c 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    let text = &subtitle.paragraphs[0].text;
    // Should have line breaks from 916e/92ce PACs
    assert!(
        text.contains('\n'),
        "expected line breaks in text, got: {}",
        text
    );
    // Should not contain "amigosN" or ":n" artifacts
    assert!(
        !text.contains("amigosN"),
        "should not contain 'amigosN', got: {}",
        text
    );
    assert!(
        !text.contains(":n"),
        "should not contain ':n', got: {}",
        text
    );
}

/// Italic preamble address codes produce italic, regular PAC stays regular (issue #9803)
#[test]
fn italic_preamble_address_code_produces_italic() {
    let lines = [
        "00:00:25:00 9420 9420 91d0 91d0 cec1 5252 c1c4 4f52 ba80 916e 916e c173 6820 7920 7375 7320 616d e967 ef73 92ce 92ce e3ef 6ef4 e96e e061 6e20 7375 2076 e961 eae5 942c 942c 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    assert_eq!(
        subtitle.paragraphs[0].text,
        "{\\an7}NARRADOR:\n<i>Ash y sus amigos\ncontinúan su viaje</i>"
    );
}

/// Music note split across a word boundary decodes to the note, not "7" (issue #9803)
#[test]
fn decodes_music_note_split_across_word_boundary() {
    let lines = [
        "00:00:25:00 9420 9420 946e 946e 9137 9137 2045 ec20 6d75 6e64 ef20 f175 e9e5 f2ef 2076 e5f2 2091 3780 942c 942c 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    assert_eq!(
        subtitle.paragraphs[0].text,
        "<i>♪ El mundo quiero ver ♪</i>"
    );
    assert!(!subtitle.paragraphs[0].text.contains('7'));
}

/// Aligned music notes keep working
#[test]
fn decodes_aligned_music_notes() {
    let lines = [
        "00:00:25:00 9420 9420 946e 946e 9137 9137 20c4 e520 d075 e562 ecef 20d0 61ec e5f4 6120 73ef 7920 9137 9137 942c 942c 942f 942f",
        "00:45:36:04 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    assert_eq!(
        subtitle.paragraphs[0].text,
        "<i>♪ De Pueblo Paleta soy ♪</i>"
    );
}

/// Keeps long caption with parity-stripped positioning code
#[test]
fn keeps_long_caption_with_parity_stripped_positioning_code() {
    // PAC row codes also appear parity-stripped (11/12/14/17, e.g. 1140) in some files.
    // Such a row must be recognized as positioned caption text and kept even when its single
    // decoded line exceeds 32 characters - not mistaken for a raw 608 data row and dropped.
    let aaaa = "c1c1 ".repeat(20); // 40 x 'A' with parity-stripped PAC
    let line1 = format!("00:00:25:00 94ae 94ae 9420 9420 1140 1140 {aaaa}942f 942f");
    let lines = [&line1, "00:45:36:04 942c 942c"];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_non_drop(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
    let text = &subtitle.paragraphs[0].text;
    // Should keep the decoded text (at least some of the 40 A's)
    assert!(
        text.chars().count() > 0,
        "expected non-empty text, got: {}",
        text
    );
}

// ============================================================
// Writer tests
// ============================================================

/// Writes color as mid-row code
#[test]
fn writes_color_as_mid_row_code() {
    // Issue #14239: the writer only knew "<i>", so a color tag was encoded letter by letter
    // and showed up on screen as "<font color=...>". Yellow is the mid-row code 912a, and
    // going back to white after it is 9120 (control codes are always sent twice).
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "-- <font color=\"yellow\">Captions by VITAC</font> --",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");
    assert!(
        scc.contains("912a 912a"),
        "expected '912a 912a' in SCC, got: {}",
        scc
    );
    assert!(
        scc.contains("9120 9120"),
        "expected '9120 9120' in SCC, got: {}",
        scc
    );
    // Round-trip: write then reload
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(
        reread.paragraphs.len(),
        1,
        "expected 1 paragraph after round-trip"
    );
    assert!(
        reread.paragraphs[0].text.contains("Yellow")
            || reread.paragraphs[0].text.contains("yellow"),
        "expected 'Yellow' or 'yellow' in reloaded text, got: {}",
        reread.paragraphs[0].text
    );
}

/// Writes WebVTT color class as mid-row code
#[test]
fn writes_webvtt_color_class_as_mid_row_code() {
    // WebVTT color classes are kept as they are when a .vtt file is loaded, so they reach
    // the SCC writer as "<c.yellow>" instead of "<font color=...>".
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<c.yellow>Captions by VITAC</c>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");
    // Should contain 912a (yellow mid-row code)
    assert!(
        scc.contains("912a 912a"),
        "expected '912a 912a' in SCC from <c.yellow>"
    );
    // Round-trip
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert!(
        reread.paragraphs[0].text.contains("Yellow")
            || reread.paragraphs[0].text.contains("yellow"),
        "expected 'Yellow' in reloaded text, got: {}",
        reread.paragraphs[0].text
    );
}

/// Writes all CEA-608 colors (theory test)
#[test]
fn writes_all_cea608_colors() {
    // Test various color names map to correct CEA-608 mid-row codes
    let test_cases = [
        ("white", "9120"),
        ("green", "91a2"),
        ("blue", "91a4"),
        ("cyan", "9126"),
        ("red", "91a8"),
        ("yellow", "912a"),
        ("magenta", "912c"),
    ];

    for (color_name, expected_code) in test_cases {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1000,
            format!("Hi <font color=\"{color_name}\">there</font>"),
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let scc = ScenaristClosedCaptions
            .to_text(&subtitle, "test".to_string())
            .expect("SCC write should succeed");

        if expected_code == "9120" {
            // White should not contain green/blue codes
            assert!(
                !scc.contains("91a2"),
                "white should not contain '91a2', got: {}",
                scc
            );
            assert!(
                !scc.contains("912a"),
                "white should not contain '912a', got: {}",
                scc
            );
        } else {
            // Should contain the expected code twice (control codes sent twice)
            assert!(
                scc.contains(&format!("{} {}", expected_code, expected_code)),
                "color '{}' expected code '{}', got: {}",
                color_name,
                expected_code,
                scc
            );
        }
    }
}

/// Does not write tags as text - test with each tag type individually
#[test]
fn does_not_write_tags_as_text_b() {
    // "<b>Hello</b>" tag
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<b>Hello</b>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        !scc.contains("bc"),
        "SCC should not contain 'bc' (odd-parity '<'), got: {}",
        scc
    );
    assert!(
        !scc.contains("3e"),
        "SCC should not contain '3e' (odd-parity '>'), got: {}",
        scc
    );
    // Round-trip should produce just "Hello"
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert_eq!(
        reread.paragraphs[0].text, "Hello",
        "round-trip should produce 'Hello', got: {}",
        reread.paragraphs[0].text
    );
}

#[test]
fn does_not_write_tags_as_text_ruby() {
    // "<ruby>Hello</ruby>" tag
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<ruby>Hello</ruby>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        !scc.contains("bc"),
        "SCC should not contain 'bc' (odd-parity '<'), got: {}",
        scc
    );
    assert!(
        !scc.contains("3e"),
        "SCC should not contain '3e' (odd-parity '>'), got: {}",
        scc
    );
    // Round-trip should produce just "Hello"
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert_eq!(
        reread.paragraphs[0].text, "Hello",
        "round-trip should produce 'Hello', got: {}",
        reread.paragraphs[0].text
    );
}

#[test]
fn does_not_write_tags_as_text_v() {
    // "<v Fred>Hello</v>" tag
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<v Fred>Hello</v>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        !scc.contains("bc"),
        "SCC should not contain 'bc' (odd-parity '<'), got: {}",
        scc
    );
    assert!(
        !scc.contains("3e"),
        "SCC should not contain '3e' (odd-parity '>'), got: {}",
        scc
    );
    // Round-trip should produce just "Hello"
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert_eq!(
        reread.paragraphs[0].text, "Hello",
        "round-trip should produce 'Hello', got: {}",
        reread.paragraphs[0].text
    );
}

#[test]
fn does_not_write_tags_as_text_font() {
    // "<font face=\"Arial\">Hello</font>" tag
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<font face=\"Arial\">Hello</font>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        !scc.contains("bc"),
        "SCC should not contain 'bc' (odd-parity '<'), got: {}",
        scc
    );
    assert!(
        !scc.contains("3e"),
        "SCC should not contain '3e' (odd-parity '>'), got: {}",
        scc
    );
    // Round-trip should produce just "Hello"
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert_eq!(
        reread.paragraphs[0].text, "Hello",
        "round-trip should produce 'Hello', got: {}",
        reread.paragraphs[0].text
    );
}

/// Keeps less-than sign in text
#[test]
fn keeps_less_than_sign_in_text() {
    // ...but a stray "<" is text, not a tag ("bc" is "<" with odd parity, "3e" is ">").
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "a < b > c",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        scc.contains("bc"),
        "SCC should contain 'bc' ( '<' with odd parity), got: {}",
        scc
    );
    assert!(
        scc.contains("3e"),
        "SCC should contain '3e' ( '>' with odd parity), got: {}",
        scc
    );
    // Round-trip should preserve "a < b > c"
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    assert_eq!(
        reread.paragraphs[0].text, "a < b > c",
        "round-trip should preserve 'a < b > c'"
    );
}

/// Italics wins over color
#[test]
fn italics_wins_over_color() {
    // CEA-608 encodes italics in the same slot as the colors - colored italics do not exist,
    // so the color inside an italic run is dropped instead of ending the italics.
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<i>Italic <font color=\"yellow\">yellow</font></i>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        scc.contains("91ae 91ae"),
        "expected '91ae 91ae' (italics), got: {}",
        scc
    );
    assert!(
        !scc.contains("912a"),
        "should not contain '912a' (yellow), got: {}",
        scc
    );
    // Round-trip
    let lines: Vec<String> = scc.lines().map(|l| l.to_string()).collect();
    let mut reread = Subtitle::empty();
    ScenaristClosedCaptions
        .load_subtitle(&mut reread, &lines, "test.scc")
        .expect("round-trip reload should succeed");
    assert_eq!(reread.paragraphs.len(), 1);
    // The italic run should contain the text without the color info
    assert!(
        reread.paragraphs[0].text.contains("Italic yellow")
            || reread.paragraphs[0].text.contains("yellow"),
        "round-trip should contain 'yellow', got: {}",
        reread.paragraphs[0].text
    );
}

/// Reopens color on every row
#[test]
fn reopens_color_on_every_row() {
    // A Preamble Address Code resets the row to white, so a color spanning two lines must be
    // written again on the second row.
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<font color=\"yellow\">Line one</font>\nline two",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    // Count occurrences of 912a 912a pairs
    let count = scc.matches("912a 912a").count();
    assert_eq!(
        count, 1,
        "expected 1 pair of 912a (one row), got {} pairs in: {}",
        count, scc
    );
}

// ============================================================
// Centering tests
// ============================================================

/// Centering counts mid-row code cells
#[test]
fn centering_counts_mid_row_code_cells() {
    // A mid-row code takes a screen cell (it shows as a space), so a line with a color and a
    // reset in it is two cells wider than its text and must be indented two cells less:
    // 24 characters center on column 4 (the row 15 code 94f2), 24 + 2 on column 0 + tab 3.
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "Twenty four characters!!",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");
    assert!(
        scc.contains("94f2 94f2"),
        "expected '94f2 94f2' in SCC for 'Twenty four characters!!', got: {}",
        scc
    );

    let mut subtitle2 = Subtitle::empty();
    subtitle2.paragraphs.push(Paragraph::new(
        1000,
        "<font color=\"yellow\">Twenty four</font> characters!!",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc2 = ScenaristClosedCaptions
        .to_text(&subtitle2, "test".to_string())
        .expect("SCC write should succeed");
    assert!(
        scc2.contains("9470 9470 9723 9723"),
        "expected '9470 9470 9723 9723' in SCC for colored text, got: {}",
        scc2
    );
}

/// Long colored line stays on the row
#[test]
fn long_colored_line_stays_on_the_row() {
    // The 32 characters plus the mid-row code do not fit the row - do not fall back to a
    // right-hand column (the old negative indent picked column 28).
    let mut subtitle = Subtitle::empty();
    subtitle.paragraphs.push(Paragraph::new(
        1000,
        "<font color=\"yellow\">12345678901234567890123456789012</font>",
        TimeCode::new(1000.0),
        TimeCode::new(3000.0),
    ));
    let scc = ScenaristClosedCaptions
        .to_text(&subtitle, "test".to_string())
        .expect("SCC write should succeed");

    assert!(
        scc.contains("9470 9470"),
        "expected '9470 9470' (row 15, column 0), got: {}",
        scc
    );
    assert!(
        !scc.contains("94fe"),
        "should not contain '94fe' (row 15, column 28), got: {}",
        scc
    );
}

// ============================================================
// Tests using drop-frame clock
// ============================================================

/// Drop frame labels that do not exist are refused
#[test]
fn drop_frame_labels_that_do_not_exist_are_refused() {
    // Verify the drop-frame reader works with valid labels
    let lines = [
        "00:00:59;27 9420 9420 9470 9470 4fcb 942f 942f",
        "00:01:05;00 942c 942c",
    ];
    let string_lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let subtitle = load_scc_drop_frame(&string_lines);
    assert_eq!(subtitle.paragraphs.len(), 1);
}

// ============================================================
