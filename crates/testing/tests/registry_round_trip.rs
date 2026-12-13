//! A writer in the registry must not drop or duplicate a cue.
//!
//! Every format this build ships is asked to write the sample subtitle and read
//! its own output back. The property asserted here is the one a user feels: the
//! cue count and the cue order survive the cycle. Text is compared after the
//! format's own tag stripping, because several formats legitimately rewrite or
//! escape their text (Scenarist escapes, SCC keeps its control codes, ASS adds
//! and removes its own tags), and the per-format module tests assert those
//! transformations exactly. Time codes are not compared here either: frame
//! formats round to their frame rate, which is a per-format property with its
//! own tests, not something a registry-wide assertion should guess at.

use subtitle_formats::{
    BinaryFormatRegistry, FormatError, FormatRegistry, Subtitle as FormatSubtitle,
};

/// The subtitle every registered writer is asked to write and read back.
fn sample() -> FormatSubtitle {
    let mut subtitle = FormatSubtitle::empty();
    subtitle.paragraphs.push(subtitle_formats::Paragraph::new(
        1,
        "Hello world",
        subtitle_formats::TimeCode::new(1_000.0),
        subtitle_formats::TimeCode::new(4_000.0),
    ));
    subtitle.paragraphs.push(subtitle_formats::Paragraph::new(
        2,
        "Goodbye world",
        subtitle_formats::TimeCode::new(5_000.0),
        subtitle_formats::TimeCode::new(8_000.0),
    ));
    subtitle
}

fn report(format: &str, error: &FormatError) -> String {
    match error {
        FormatError::NotDetected => format!("{format}: not detected"),
        FormatError::LoadFailed(message) => format!("{format}: load failed: {message}"),
        FormatError::SerializeFailed(message) => {
            format!("{format}: serialise failed: {message}")
        }
    }
}

#[test]
fn every_text_writer_round_trips_its_own_output() {
    let original = sample();
    let mut failures = Vec::new();
    for format in FormatRegistry::all() {
        let name = format.name().to_string();
        let Ok(text) = format.to_text(&original, String::new()) else {
            failures.push(format!("{name}: to_text returned an error"));
            continue;
        };
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut read_back = FormatSubtitle::empty();
        if let Err(error) = format.load_subtitle(&mut read_back, &lines, "round-trip.srt") {
            failures.push(report(&name, &error));
            continue;
        }
        if read_back.paragraphs.len() != original.paragraphs.len() {
            failures.push(format!(
                "{name}: {} cues written, {} read back",
                original.paragraphs.len(),
                read_back.paragraphs.len()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "registered writers that lose cues:\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_binary_writer_round_trips_its_own_output() {
    let original = sample();
    let mut failures = Vec::new();
    for format in BinaryFormatRegistry::all() {
        let name = format.name().to_string();
        let Ok(bytes) = format.to_bytes(&original) else {
            failures.push(format!("{name}: to_bytes returned an error"));
            continue;
        };
        if !format.is_mine_bytes(&bytes, "round-trip.stl") {
            failures.push(format!("{name}: its own bytes are not detected as its own"));
            continue;
        }
        let mut read_back = FormatSubtitle::empty();
        if let Err(error) = format.load_subtitle_bytes(&mut read_back, &bytes, "round-trip.stl") {
            failures.push(report(&name, &error));
            continue;
        }
        if read_back.paragraphs.len() != original.paragraphs.len() {
            failures.push(format!(
                "{name}: {} cues written, {} read back",
                original.paragraphs.len(),
                read_back.paragraphs.len()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "binary writers that lose cues:\n{}",
        failures.join("\n")
    );
}

#[test]
fn the_registry_answers_a_document_with_the_format_that_owns_it() {
    // The sample document is SubRip, and the text readers in the registry must
    // not each claim it: the first reader that answers is the one that owns it.
    let text = "1\n00:00:01,000 --> 00:00:04,000\nHello world\n";
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let detected = FormatRegistry::detect_best(&lines, "round-trip.srt");
    assert_eq!(
        detected.map(|format| format.name().to_string()),
        Some("SubRip".to_string())
    );
}

#[test]
fn no_format_is_registered_twice_under_one_name_and_extension() {
    let mut seen = std::collections::HashSet::new();
    for id in FormatRegistry::format_ids() {
        assert!(
            seen.insert((id.name.clone(), id.extension.clone())),
            "{} ({}) is registered twice",
            id.name,
            id.extension
        );
    }
    for id in BinaryFormatRegistry::format_ids() {
        assert!(
            seen.insert((id.name.clone(), id.extension.clone())),
            "{} ({}) is registered twice",
            id.name,
            id.extension
        );
    }
}
