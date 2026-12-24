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

/// Text writers whose C# `ToText` is a stub, so the port refuses rather than
/// writing a file that loses every cue. Each is documented in its module.
const READ_ONLY_TEXT_FORMATS: &[&str] = &[
    "Adobe Premiere PrProj Xml",
    "Final Cut Pro Image",
    "ELRStudio Closed Caption",
    "HBO GO",
    "CLQTT JSON",
    "Vid Icelandic",
    "JSON Archtime project",
    "JSON Type Only load 1",
    "JSON Type Only load 2",
    "JSON Type Only load 3",
    "JSON Type Only load 4",
    "JSON Type Only load 5",
    "JSON Type Only load 6",
    "WSB",
    "Rdf1",
    "Timed Images XML",
    "Combined xml",
    "SPU Image",
    "SE image HTML index",
    "SatBox png",
    "Timed Text Image",
    "WebVTT based thumbnails",
    "dl dd span",
    "Play Captions FreeEditor",
    "Timeline ascii",
    "Timeline footage ascii",
    "Karaoke CDG Creator text",
    "Transcriptive Json",
    "TED Caption 2.0",
    "DOST",
    "FTE",
    "Caption Inc",
    "Blu-ray TextST",
    "ARIB",
];

/// Binary writers whose C# writer never writes record content.
const READ_ONLY_BINARY_FORMATS: &[&str] = &[
    "spt",
    "sptx",
    "NCI Caption",
    "EZTitles binary",
    "CMAF Text",
    "PNS",
    "Timeline mvt",
    "Video CD DAT",
    "CHK",
    "IAI subtitle",
    "TSB4",
    "Wincaps W32",
    "CANVASs SSTG1",
];

/// Formats that legitimately read back more cues than they were written.
const GROWS_A_CUE: &[&str] = &["YouTube chapters"];

/// Formats whose C# `ToText` emits another format's document shape, so the
/// format itself cannot read its own output back (documented C# quirk).
/// The written document is read back through the named counterpart instead of
/// skipping the check.
const WRITES_COUNTERPART_SHAPE: &[(&str, &str)] = &[("NkhCuePoints", "FLVCoreCuePoints")];

/// Formats whose C#-parity reader decodes plain ASCII input through a character
/// table whose keys overlap unencoded characters, so text containing those
/// characters does not read back byte-for-byte identical.
///
/// - `DV Subtitle`: `DvSubtitle.ReadText` applies a legacy 7-bit mapping
///   (`w` -> `nj`, `y` -> `dž`, ...).
/// - `Magic Video Titler`: `MagicVideoTitler.DecodeText` maps the same kinds of
///   ASCII keys (`w` -> `nj`, `y` -> `dž`, `:` -> `Č`, ...), and `EncodeText`
///   has no escape for plain keys, so the C# writer cannot round-trip text
///   carrying them.
/// - `Smart Titler`: `SmartTitler.DecodeText` maps the same kinds of ASCII
///   keys (`w` -> `nj`, `y` -> `dž`, `@` -> `Ž`, ...), and `EncodeText` leaves
///   those plain keys alone, so the C# writer cannot round-trip text carrying
///   them.
const LEGACY_TEXT_MAPPING_FORMATS: &[&str] = &["DV Subtitle", "Magic Video Titler", "Smart Titler"];

/// Formats whose payload is a bitmap file name. The C# detector requires the
/// text to end in an image extension (`.png`, `.tif`, `.bmp`), so the prose
/// sample is given one before it is written and read back.
const BITMAP_FILENAME_FORMATS: &[&str] = &["Sonic Scenarist Bitmaps"];

/// Formats that store only cue end times. The reader reconstructs each start
/// time from the previous cue's end (0 for the first cue), exactly as the C#
/// `F4Text.LoadF4TextSubtitle` does. Text and cue count still have to survive.
const END_TIME_ONLY_FORMATS: &[&str] = &["F4 Text", "F4 Rich Text Format", "F4 Xml"];

/// Formats whose only payload is cue timing: the C# `TimeCodesOnly2.ToText`
/// writes `start<TAB>end` lines and no cue text, so the writer cannot carry
/// text through the cycle. The cue count and start times still have to survive,
/// and the read-back text must stay empty.
const TEXT_LESS_FORMATS: &[&str] = &["Time Codes Only 2"];

/// Binary formats whose C#-parity detector enforces a minimum file size the
/// two-cue sample is below. `CheetahCaption.IsMine` requires >= 200 bytes; the
/// sample encodes to 188 bytes, which its own reader still accepts. The written
/// header marker is asserted directly instead.
const DETECTOR_SIZE_MINIMUM_FORMATS: &[&str] = &["Cheetah Caption"];

/// The text a viewer reads, with the format's own decoration removed.
///
/// A format that stores an alignment in a header writes it back as an ASSA
/// alignment tag, and the frame formats round their times, so the cycle is
/// compared on what survives rather than on the bytes.
fn visible(text: &str) -> String {
    subtitle_formats::text::strip_html_tags(&subtitle_formats::text::remove_ssa_tags(
        text, false, false,
    ))
    .trim()
    .to_string()
}

/// The `DvSubtitle.ReadText` legacy mapping (C# parity) for plain text input.
fn legacy_mapped_text(text: &str) -> String {
    text.replace('\\', "Đ")
        .replace('|', "đ")
        .replace('@', "Ž")
        .replace('`', "ž")
        .replace('Q', "Lj")
        .replace('q', "lj")
        .replace('W', "Nj")
        .replace('w', "nj")
        .replace(']', "Ć")
        .replace('}', "ć")
        .replace('^', "Č")
        .replace('~', "č")
        .replace('Y', "Dž")
        .replace('y', "dž")
        .replace('[', "Š")
        .replace('{', "š")
}

/// The `MagicVideoTitler.DecodeText` mapping (C# parity) for plain text input.
fn magic_video_titler_mapped_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'Q' => out.push_str("Lj"),
            'q' => out.push_str("lj"),
            'W' => out.push_str("Nj"),
            'w' => out.push_str("nj"),
            '|' => out.push('Ž'),
            '\\' => out.push('ž'),
            '}' => out.push('Đ'),
            ']' => out.push('đ'),
            '{' => out.push('Š'),
            '[' => out.push('š'),
            '"' => out.push('Ć'),
            '\'' => out.push('ć'),
            ':' => out.push('Č'),
            ';' => out.push('č'),
            'Y' => out.push_str("Dž"),
            'y' => out.push_str("dž"),
            '@' => out.push('"'),
            '>' => out.push(':'),
            '`' => out.push('\''),
            _ => out.push(ch),
        }
    }
    out
}

/// The `SmartTitler.DecodeText` mapping (C# parity) for plain text input.
fn smart_titler_mapped_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'Q' => out.push_str("Lj"),
            'q' => out.push_str("lj"),
            'W' => out.push_str("Nj"),
            'w' => out.push_str("nj"),
            '@' => out.push('Ž'),
            '`' => out.push('ž'),
            '\\' => out.push('Đ'),
            '|' => out.push('đ'),
            '[' => out.push('Š'),
            '{' => out.push('š'),
            ']' => out.push('Ć'),
            '}' => out.push('ć'),
            '^' => out.push('Č'),
            '~' => out.push('č'),
            'Y' => out.push_str("Dž"),
            'y' => out.push_str("dž"),
            _ => out.push(ch),
        }
    }
    out
}

/// Whether every cue written survives the cycle, by text and by start time.
fn cues_survive(
    written: &FormatSubtitle,
    read_back: &FormatSubtitle,
    name: &str,
    failures: &mut Vec<String>,
) -> bool {
    let mut ok = true;
    let mapped = LEGACY_TEXT_MAPPING_FORMATS.contains(&name);
    let end_time_only = END_TIME_ONLY_FORMATS.contains(&name);
    let text_less = TEXT_LESS_FORMATS.contains(&name);
    for (index, cue) in written.paragraphs.iter().enumerate() {
        let wanted = visible(&cue.text);
        let wanted = if mapped {
            match name {
                "DV Subtitle" => legacy_mapped_text(&wanted),
                "Magic Video Titler" => magic_video_titler_mapped_text(&wanted),
                "Smart Titler" => smart_titler_mapped_text(&wanted),
                _ => wanted,
            }
        } else {
            wanted
        };
        let expected_start = if end_time_only {
            if index == 0 {
                0.0
            } else {
                written.paragraphs[index - 1].end_time.total_milliseconds()
            }
        } else {
            cue.start_time.total_milliseconds()
        };
        let found = read_back.paragraphs.iter().any(|read| {
            let read_text = visible(&read.text);
            (if text_less {
                read_text.is_empty()
            } else {
                read_text == wanted
            }) && (read.start_time.total_milliseconds() - expected_start).abs() < 1_000.0
        });
        if !found {
            failures.push(format!(
                "{name}: cue {} ({:?}) did not survive",
                cue.number, cue.text
            ));
            ok = false;
        }
    }
    ok
}

#[test]
fn every_text_writer_round_trips_its_own_output() {
    let mut failures = Vec::new();
    let mut read_only = Vec::new();
    for format in FormatRegistry::all() {
        let name = format.name().to_string();
        let mut original = sample();
        if BITMAP_FILENAME_FORMATS.contains(&name.as_str()) {
            for cue in &mut original.paragraphs {
                cue.text.push_str(".png");
            }
        }
        let Ok(text) = format.to_text(&original, String::new()) else {
            read_only.push(name);
            continue;
        };
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut read_back = FormatSubtitle::empty();
        let reader = WRITES_COUNTERPART_SHAPE
            .iter()
            .find(|(writer, _)| *writer == name)
            .map(|(_, reader_name)| {
                FormatRegistry::all()
                    .into_iter()
                    .find(|candidate| candidate.name() == *reader_name)
                    .unwrap_or_else(|| panic!("counterpart reader {reader_name} is registered"))
            })
            .unwrap_or(format);
        if let Err(error) = reader.load_subtitle(&mut read_back, &lines, "round-trip.srt") {
            failures.push(report(&name, &error));
            continue;
        }
        if !cues_survive(&original, &read_back, &name, &mut failures) {
            continue;
        }
        let preserved = read_back.paragraphs.len() == original.paragraphs.len();
        if !preserved && !GROWS_A_CUE.contains(&name.as_str()) {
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
    // A reader that refuses to write is a decision, not a defect, but it has to
    // be a decision that is written down: an unlisted writer that starts
    // refusing fails this assertion.
    assert_eq!(
        read_only,
        READ_ONLY_TEXT_FORMATS
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>(),
        "the writers that refused are not the ones this repository documents"
    );
}

#[test]
fn every_binary_writer_round_trips_its_own_output() {
    let original = sample();
    let mut failures = Vec::new();
    let mut read_only = Vec::new();
    for format in BinaryFormatRegistry::all() {
        let name = format.name().to_string();
        let probe_name = format!("round-trip.{}", format.extension());
        let Ok(bytes) = format.to_bytes(&original) else {
            read_only.push(name);
            continue;
        };
        // The probe carries the format's own extension: several binary
        // detectors (PAC's 21-byte header, the C# `Pac.IsMine` it mirrors)
        // are extension-gated by design, and a foreign extension would test a
        // deviation no shipped format claims rather than the property under
        // test — that a writer's own output is claimed by its own detector.
        if DETECTOR_SIZE_MINIMUM_FORMATS.contains(&name.as_str()) {
            // The C# detector's size floor rejects this short sample; prove the
            // header marker it scans for is still present.
            assert!(
                bytes.len() < 200
                    && bytes.first() == Some(&0xEA)
                    && bytes.get(1) == Some(&0x22)
                    && bytes.get(2).is_some_and(|byte| *byte <= 3),
                "{name}: expected the Cheetah EA 22 header below the 200-byte detector floor"
            );
        } else if !format.is_mine_bytes(&bytes, &probe_name) {
            failures.push(format!("{name}: its own bytes are not detected as its own"));
            continue;
        }
        let mut read_back = FormatSubtitle::empty();
        if let Err(error) = format.load_subtitle_bytes(&mut read_back, &bytes, &probe_name) {
            failures.push(report(&name, &error));
            continue;
        }
        if !cues_survive(&original, &read_back, &name, &mut failures) {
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
    assert_eq!(
        read_only,
        READ_ONLY_BINARY_FORMATS
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>(),
        "the writers that refused are not the ones this repository documents"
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
