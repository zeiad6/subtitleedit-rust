//! Parser fuzz target for every registered subtitle format.
//!
//! Arbitrary bytes are decoded the way an opened file is decoded, split into
//! lines, and handed to every loader. An accepted document is written back, so
//! the writer is exercised on whatever the reader accepted as well. The same
//! bytes also go to the binary registry, whose readers see the file before any
//! text decoding. A crash, hang or panic in either direction is a finding; the
//! target asserts nothing about how a hostile file should be rejected.

#![no_main]

use libfuzzer_sys::fuzz_target;
use subtitle_formats::text::decode;
use subtitle_formats::{BinaryFormatRegistry, FormatRegistry, Subtitle};

fuzz_target!(|data: &[u8]| {
    let (text, _encoding) = decode(data);
    let lines: Vec<String> = text.lines().map(str::to_string).collect();

    // Detection calls every format's `is_mine`, which is a separate input
    // surface from loading: a file that only claims to be a format still
    // reaches its scanner. Probe under each format's own extension as well as
    // an extensionless name, because several scanners branch on the suffix.
    let _ = FormatRegistry::detect_best(&lines, "fuzz");
    for format in FormatRegistry::all() {
        let file_name = format!("fuzz.{}", format.extension());
        let _ = FormatRegistry::detect_best(&lines, &file_name);
    }

    for format in FormatRegistry::all() {
        let mut subtitle = Subtitle::empty();
        if format
            .load_subtitle(&mut subtitle, &lines, "fuzz.srt")
            .is_ok()
        {
            let _ = format.to_text(&subtitle, String::new());
        }
    }

    // A binary format receives the raw bytes and is detected before the text
    // decoder, so its parser and writer are separate entry points.
    let _ = BinaryFormatRegistry::detect_best(data, "fuzz.stl");
    for format in BinaryFormatRegistry::all() {
        let file_name = format!("fuzz.{}", format.extension());
        let _ = BinaryFormatRegistry::detect_best(data, &file_name);
        let mut subtitle = Subtitle::empty();
        if format
            .load_subtitle_bytes(&mut subtitle, data, &file_name)
            .is_ok()
        {
            let _ = format.to_bytes(&subtitle);
        }
    }
});
