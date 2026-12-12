//! # CLI binary
//!
//! The `seconv` equivalent: convert, inspect and list subtitle formats from the
//! command line. Subcommands are thin wrappers over the crates that own the
//! behaviour — this file only decides what to call and what to print.

use clap::{Arg, Command};
use subtitle_formats::FormatRegistry;

fn main() {
    let matches = Command::new("subtitle-edit-cli")
        .version(env!("CARGO_PKG_VERSION"))
        .about("SubtitleRust command line")
        .arg(
            Arg::new("verbose")
                .long("verbose")
                .short('v')
                .action(clap::ArgAction::Count)
                .help("Report what the command is doing"),
        )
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
