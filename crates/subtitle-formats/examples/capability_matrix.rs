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
//!   different one from this row. The binary registries are asked first, then
//!   the text registries in registration order, which is the desktop's
//!   `writer_for_extension` rule; `null` when this row is that writer itself.
//!   Several registrations share an extension, and a shared extension is only
//!   reachable through the format's own name.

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
    writable: bool,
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
                writable,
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
                writable,
                writer: None,
            }
        })
        .collect()
}

/// Name the registration each extension resolves to, in the order the desktop's
/// `writer_for_extension` applies: the binary registries first, then the text
/// registries in registration order.
fn resolve_writers(registrations: &mut [Registration]) {
    let owners: Vec<(String, String)> = registrations
        .iter()
        .map(|row| (row.extensions[0].to_ascii_lowercase(), row.name.clone()))
        .collect();
    for row in registrations.iter_mut() {
        let extension = row.extensions[0].to_ascii_lowercase();
        let owner = owners
            .iter()
            .find(|(candidate, _)| *candidate == extension)
            .map(|(_, name)| name.clone());
        if let Some(name) = owner
            && name != row.name
        {
            row.writer = Some(name);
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
        println!("      \"writable\": {},", row.writable);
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
