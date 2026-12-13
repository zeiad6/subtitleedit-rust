//! # CLI binary
//!
//! Lists the subtitle formats this build registers. Conversion and inspection
//! are not implemented; the desktop is the editing surface. When a CLI
//! converter lands, it belongs here as a thin wrapper over the format crate,
//! not as a second implementation.

use clap::Command;
use subtitle_formats::FormatRegistry;

fn main() {
    let matches = Command::new("subtitle-edit-cli")
        .version(env!("CARGO_PKG_VERSION"))
        .about("List the subtitle formats this build registers")
        .arg_required_else_help(true)
        .subcommand(Command::new("formats").about("List registered subtitle formats"))
        .get_matches();

    if let Some(("formats", _)) = matches.subcommand() {
        print_formats();
    }
}

/// Print the formats this build registered, one per line.
fn print_formats() {
    println!("Registered subtitle formats:");
    for format in FormatRegistry::format_ids() {
        println!("  {format}");
    }
    println!("{} formats registered", FormatRegistry::format_ids().len());
}
