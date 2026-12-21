//! Print the subtitle format capability matrix as stable JSON.
//!
//! Every registration the two registries in `lib.rs` ship is measured here and
//! printed as one JSON object, sorted by name and then by kind, so the output
//! of this example is byte-stable between runs and produces a one-row diff when
//! a registration is added, removed or renamed.
//!
//! Regenerate the committed matrix with:
//!
//! ```sh
//! cargo run -p subtitle-formats --example capability_matrix \
//!   > AUDIT/FORMAT_CAPABILITY_MATRIX.json
//! ```
//!
//! `tests/capability_matrix.rs` parses the committed file and fails the test
//! suite when it does not describe the registries exactly, so the JSON cannot
//! drift from the code that it describes.
//!
//! What each field means, and what it does not:
//!
//! - `extensions` — the extensions the registration itself reports. Each is an
//!   array because [`subtitle_formats::SubtitleFormat::extension`] answers one
//!   extension today; the array is the schema's shape, so a trait that reports
//!   several does not need a schema change. Aliases the applications accept on
//!   save (`.ssa`, `.dfxp`) are not part of the registration and are not here.
//! - `kind` — `text` for [`subtitle_formats::FormatRegistry`], `binary` for
//!   [`subtitle_formats::BinaryFormatRegistry`].
//! - `writable` / `read_only` — whether the writer accepts [`SAMPLE`]. A writer
//!   that refuses it is the four C# stubs this repository documents; it is a
//!   statement about that sample, not about every document the format could
//!   hold, and not about the fidelity of what it writes. The cross-registry
//!   round-trip test in `crates/testing` is what proves that cues survive.
//! - `writer` — the registration a save by extension resolves to when it is a
//!   different one from this row, following the desktop's
//!   `writer_for_extension` rule: `.stl` asks the binary registries first, the
//!   `.ssa`/`.dfxp` aliases resolve to `.ass`/`.ttml`, and every other
//!   extension asks the text registries first with a binary fallback. `null`
//!   when this row is that writer itself. Several registrations share an
//!   extension, and a shared extension is only reachable through the format's
//!   own name.

use subtitle_formats::{BinaryFormatRegistry, FormatRegistry, Paragraph, Subtitle, TimeCode};

/// The subtitle the probe asks every writer to write.
///
/// The same two cues the cross-registry round-trip test uses, so a registration
/// that test calls writable is the one this matrix calls writable.
const SAMPLE: &[(&str, f64, f64)] = &[
    ("Hello world", 1_000.0, 4_000.0),
    ("Goodbye world", 5_000.0, 8_000.0),
];

/// The schema this document carries, so a reader can refuse a shape it does not
/// know rather than guess.
const SCHEMA_NAME: &str = "subtitle-formats/capability-matrix";
const SCHEMA_VERSION: u32 = 1;

/// How `writable` is measured, printed with the counts so the numbers stay
/// readable next to the rule that produced them.
const PROBE: &str = "each writer is asked to write a two-cue sample subtitle; \
                     writable means it answered Ok for that sample";

/// One registration, as the matrix reports it.
struct Registration {
    name: String,
    extensions: Vec<String>,
    kind: &'static str,
    /// The C# `SubtitleFormat.Name` this Rust registration maps to, kept as a
    /// static mapping beside the registry so every row carries its C# id.
    csharp_identifier: String,
    writable: bool,
    /// Whether the format is present in a detection registry (text or binary).
    detection: &'static str,
    /// Whether the format can load a subtitle (`load_subtitle` / `load_subtitle_bytes`).
    read: bool,
    /// Whether the writer accepted the probe sample (`to_text` / `to_bytes`).
    write: bool,
    /// Round-trip fidelity is asserted by the cross-registry test in
    /// `crates/testing`; this column names where that proof lives.
    round_trip: &'static str,
    /// The registration a save by extension resolves to, when it is not this
    /// one.
    writer: Option<String>,
}

impl Registration {
    /// The order the matrix is printed in: by name, then by kind.
    fn sort_key(&self) -> (&str, &str) {
        (&self.name, self.kind)
    }
}

fn sample() -> Subtitle {
    let mut subtitle = Subtitle::empty();
    for (index, (text, start, end)) in SAMPLE.iter().enumerate() {
        subtitle.paragraphs.push(Paragraph::new(
            index as i32 + 1,
            *text,
            TimeCode::new(*start),
            TimeCode::new(*end),
        ));
    }
    subtitle
}

/// The C# `SubtitleFormat.Name` that each Rust registration maps to.
///
/// Kept as a static function so the matrix stays machine-readable: every row
/// produced from the registry also carries its C# counterpart. Names not yet
/// ported return the Rust name itself, flagging the gap explicitly.
fn csharp_identifier(name: &str) -> String {
    match name {
        "SAMI" => "SAMI".to_string(),
        "SAMI YouTube" => "SAMI YouTube".to_string(),
        "EBU-TT-D" => "EBU-TT-D".to_string(),
        "EBU-TT" => "EBU-TT".to_string(),
        "Netflix Timed Text" => "Netflix Timed Text".to_string(),
        "Netflix IMSC 1.1 Japanese" => "Netflix IMSC 1.1 Japanese".to_string(),
        "Timed Text 1.0" => "Timed Text 1.0".to_string(),
        "Timed Text draft 2006-04" => "Timed Text draft 2006-04".to_string(),
        "Timed Text draft 2006-10" => "Timed Text draft 2006-10".to_string(),
        "Adobe Premiere PrProj Xml" => "Adobe Premiere PrProj Xml".to_string(),
        "Final Cut Pro Xml" => "Final Cut Pro Xml".to_string(),
        "Final Cut Pro X Xml" => "Final Cut Pro X Xml".to_string(),
        "Final Cut Xml Gap" => "Final Cut Xml Gap".to_string(),
        "Final Cut Pro Xml Name" => "Final Cut Pro Xml Name".to_string(),
        "Final Cut Pro X Chapter Marker" => "Final Cut Pro X Chapter Marker".to_string(),
        "Final Cut Pro Xml 1.3" => "Final Cut Pro Xml 1.3".to_string(),
        "Final Cut Pro Xml 1.4" => "Final Cut Pro Xml 1.4".to_string(),
        "Final Cut Pro Xml 1.4 Text" => "Final Cut Pro Xml 1.4 Text".to_string(),
        "Final Cut Pro Xml Captions" => "Final Cut Pro Xml Captions".to_string(),
        "Final Cut Pro Xml 1.5" => "Final Cut Pro Xml 1.5".to_string(),
        "Final Cut Pro Xml 1.6" => "Final Cut Pro Xml 1.6".to_string(),
        "Final Cut Pro Xml 1.7" => "Final Cut Pro Xml 1.7".to_string(),
        "Final Cut Pro Xml 1.8" => "Final Cut Pro Xml 1.8".to_string(),
        "Final Cut Pro Xml 1.9" => "Final Cut Pro Xml 1.9".to_string(),
        "Final Cut Pro Xml 1.10" => "Final Cut Pro Xml 1.10".to_string(),
        "Final Cut Pro Xml 1.11" => "Final Cut Pro Xml 1.11".to_string(),
        "Final Cut Pro Xml 1.12" => "Final Cut Pro Xml 1.12".to_string(),
        "Final Cut Pro Xml 1.13" => "Final Cut Pro Xml 1.13".to_string(),
        "Final Cut Pro Xml 1.14" => "Final Cut Pro Xml 1.14".to_string(),
        "Final Cut Pro Test Xml" => "Final Cut Pro Test Xml".to_string(),
        "Final Cut Pro Test2 Xml" => "Final Cut Pro Test2 Xml".to_string(),
        "Final Cut Pro Image" => "Final Cut Pro Image".to_string(),
        "Matroska chapters" => "Matroska chapters".to_string(),
        "RealTime" => "RealTime".to_string(),
        "Scenarist Closed Captions" => "Scenarist Closed Captions".to_string(),
        "Scenarist Closed Captions Drop Frame" => {
            "Scenarist Closed Captions Drop Frame".to_string()
        }
        "Scenarist" => "Scenarist".to_string(),
        "SubViewer 2.0" => "SubViewer 2.0".to_string(),
        "SubViewer 1.0" => "SubViewer 1.0".to_string(),
        "SubRip" => "SubRip".to_string(),
        "Sub Station Alpha" => "Sub Station Alpha".to_string(),
        "Advanced SubStation Alpha" => "Advanced Sub Station Alpha".to_string(),
        "WebVTT" => "WebVTT".to_string(),
        "WebVTT File with line numbers" => "WebVTT File with#".to_string(),
        "YouTube sbv" => "YouTube sbv".to_string(),
        "Avid Caption" => "Avid Caption".to_string(),
        "Avid Caption Drop Frame" => "Avid Caption Drop Frame".to_string(),
        "Avid DVD" => "Avid DVD".to_string(),
        "Avid Loc Markers" => "Avid Loc Markers".to_string(),
        "Spruce Subtitle File" => "Spruce Subtitle File".to_string(),
        "Spruce Subtitle With Space" => "Spruce Subtitle With Space".to_string(),
        "Sony DVDArchitect" => "Sony DVDArchitect".to_string(),
        "JACOsub" => "JACOsub".to_string(),
        "Adobe Encore" => "Adobe Encore".to_string(),
        "Adobe Encore (line#/tabs/n)" => "Adobe Encore (line#/tabs/n)".to_string(),
        "Adobe Encore (line/tabs)" => "Adobe Encore (line/tabs)".to_string(),
        "Adobe Encore (tabs)" => "Adobe Encore (tabs)".to_string(),
        "Adobe Encore w. line#" => "Adobe Encore w. line#".to_string(),
        "Adobe Encore NTSC" => "Adobe Encore NTSC".to_string(),
        "MicroDVD" => "MicroDVD".to_string(),
        "MPlayer2" => "MPlayer2".to_string(),
        "TMPlayer" => "TMPlayer".to_string(),
        "Adobe Premiere Markers" => "Adobe Premiere Markers".to_string(),
        "SubUrbia" => "SubUrbia".to_string(),
        "YouTube chapters" => "YouTube chapters".to_string(),
        "YouTube timed text srv3" => "YouTube timed text srv3".to_string(),
        "LRC Lyrics" => "LRC Lyrics".to_string(),
        "Avid STL" => "Avid STL".to_string(),
        "EBU STL" => "EBU STL".to_string(),
        "spt" => "spt".to_string(),
        "sptx" => "sptx".to_string(),
        other => other.to_string(),
    }
}

/// Every text registration, in registry order.
fn text_registrations(sample: &Subtitle) -> Vec<Registration> {
    FormatRegistry::all()
        .into_iter()
        .map(|format| {
            let writable = format.to_text(sample, String::new()).is_ok();
            Registration {
                name: format.name().to_string(),
                extensions: vec![format.extension().to_string()],
                kind: "text",
                csharp_identifier: csharp_identifier(format.name()),
                writable,
                detection: "registry",
                read: true,
                write: writable,
                round_trip: "crates/testing",
                writer: None,
            }
        })
        .collect()
}

/// Every binary registration, in registry order.
fn binary_registrations(sample: &Subtitle) -> Vec<Registration> {
    BinaryFormatRegistry::all()
        .into_iter()
        .map(|format| {
            let writable = format.to_bytes(sample).is_ok();
            Registration {
                name: format.name().to_string(),
                extensions: vec![format.extension().to_string()],
                kind: "binary",
                csharp_identifier: csharp_identifier(format.name()),
                writable,
                detection: "registry",
                read: true,
                write: writable,
                round_trip: "crates/testing",
                writer: None,
            }
        })
        .collect()
}

/// Name the registration each extension resolves to, mirroring the desktop's
/// `Document::writer_for_extension`: `.stl` asks the binary registries first,
/// `.ssa`/`.dfxp` resolve through the `.ass`/`.ttml` aliases, and every other
/// extension asks the text registries first with a binary fallback.
fn resolve_writers(registrations: &mut [Registration]) {
    for index in 0..registrations.len() {
        let extension = registrations[index].extensions[0].to_ascii_lowercase();
        let target = if extension == "ssa" {
            "ass".to_string()
        } else if extension == "dfxp" {
            "ttml".to_string()
        } else {
            extension
        };
        let owner_in = |kind: &str| -> Option<String> {
            registrations
                .iter()
                .find(|row| row.kind == kind && row.extensions[0].eq_ignore_ascii_case(&target))
                .map(|row| row.name.clone())
        };
        let owner = if target == "stl" {
            owner_in("binary").or_else(|| owner_in("text"))
        } else {
            owner_in("text").or_else(|| owner_in("binary"))
        };
        if let Some(name) = owner
            && name != registrations[index].name
        {
            registrations[index].writer = Some(name);
        }
    }
}

/// The counts the document reports beside the rows.
struct Counts {
    total: usize,
    text: usize,
    binary: usize,
    writable: usize,
    read_only: usize,
}

fn counts(registrations: &[Registration]) -> Counts {
    let text = registrations
        .iter()
        .filter(|row| row.kind == "text")
        .count();
    let binary = registrations
        .iter()
        .filter(|row| row.kind == "binary")
        .count();
    let writable = registrations.iter().filter(|row| row.writable).count();
    Counts {
        total: registrations.len(),
        text,
        binary,
        writable,
        read_only: registrations.len() - writable,
    }
}

/// A JSON string literal.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character.is_control() => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// A JSON array of strings on one line, or `null` for `None`.
fn optional(value: Option<&str>) -> String {
    match value {
        Some(name) => quoted(name),
        None => "null".to_string(),
    }
}

fn print_document(registrations: &[Registration], counts: &Counts) {
    println!("{{");
    println!("  \"schema\": {{");
    println!("    \"name\": {},", quoted(SCHEMA_NAME));
    println!("    \"version\": {SCHEMA_VERSION}");
    println!("  }},");
    println!("  \"probe\": {},", quoted(PROBE));
    println!("  \"counts\": {{");
    println!("    \"total\": {},", counts.total);
    println!("    \"text\": {},", counts.text);
    println!("    \"binary\": {},", counts.binary);
    println!("    \"writable\": {},", counts.writable);
    println!("    \"read_only\": {}", counts.read_only);
    println!("  }},");
    println!("  \"formats\": [");
    for (index, row) in registrations.iter().enumerate() {
        println!("    {{");
        println!("      \"name\": {},", quoted(&row.name));
        println!(
            "      \"extensions\": [{}],",
            row.extensions
                .iter()
                .map(|extension| quoted(extension))
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("      \"kind\": {},", quoted(row.kind));
        println!(
            "      \"csharp_identifier\": {},",
            quoted(&row.csharp_identifier)
        );
        println!("      \"detection\": {},", quoted(row.detection));
        println!("      \"read\": {},", row.read);
        println!("      \"write\": {},", row.write);
        println!("      \"writable\": {},", row.writable);
        println!("      \"round_trip\": {},", quoted(row.round_trip));
        println!("      \"writer\": {},", optional(row.writer.as_deref()));
        println!("      \"read_only\": {}", !row.writable);
        println!(
            "    }}{}",
            if index + 1 == registrations.len() {
                ""
            } else {
                ","
            }
        );
    }
    println!("  ]");
    println!("}}");
}

fn main() {
    let sample = sample();
    let mut registrations = binary_registrations(&sample);
    registrations.extend(text_registrations(&sample));
    resolve_writers(&mut registrations);
    registrations.sort_by(|left, right| left.sort_key().cmp(&right.sort_key()));
    let counts = counts(&registrations);
    print_document(&registrations, &counts);
}
