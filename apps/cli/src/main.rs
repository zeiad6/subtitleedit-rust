//! # CLI binary
//!
//! Batch conversion, inspection and the format list. The work lives in the
//! library beside this file, so the command line stays a thin clap wrapper and
//! the same functions are unit-tested without spawning a process.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, Command, value_parser};
use subtitle_edit_cli::{convert, format_time, inspect, plan_jobs, writer_for};
use subtitle_formats::{BinaryFormatRegistry, FormatRegistry};

// The workspace lint forbids `process::exit` in libraries and parsers. The CLI
// binary's `main` is the documented exception in `clippy.toml`/SECURITY_BASELINE.
#[allow(clippy::disallowed_methods)]
fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let matches = Command::new("subtitle-edit-cli")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Convert, inspect and list subtitle formats")
        .arg_required_else_help(true)
        .subcommand_required(true)
        .subcommand(Command::new("formats").about("List registered subtitle formats"))
        .subcommand(
            Command::new("info")
                .about("Report the format, cue count and time range of subtitle files")
                .arg(
                    Arg::new("files")
                        .value_name("FILE")
                        .num_args(1..)
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
        .subcommand(
            Command::new("convert")
                .about("Convert one or more subtitle files to another format")
                .arg(
                    Arg::new("inputs")
                        .value_name("FILE")
                        .num_args(1..)
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("FORMAT")
                        .required(true)
                        .help("Writer name (\"SubRip\") or extension (srt); names win for shared extensions"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file for one input, or a directory for a batch"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace an existing output file"),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli convert movie.srt --to vtt -o movie.vtt\n  subtitle-edit-cli convert *.srt --to \"Avid STL\" -o converted/",
                ),
        )
        .get_matches();

    match matches.subcommand() {
        Some(("formats", _)) => {
            print_formats();
            0
        }
        Some(("info", submatches)) => {
            let files: Vec<PathBuf> = submatches
                .get_many::<PathBuf>("files")
                .expect("clap requires one file")
                .cloned()
                .collect();
            let mut failed = 0;
            for file in files {
                match inspect(&file) {
                    Ok(info) => {
                        println!("{}", file.display());
                        println!("  format: {} (.{})", info.format_name, info.extension);
                        println!("  cues: {} ({} comments)", info.cues, info.comments);
                        println!(
                            "  range: {} -> {}",
                            format_time(info.first_start_ms),
                            format_time(info.last_end_ms)
                        );
                        println!("  span: {}", format_time(info.duration_ms));
                        match &info.encoding {
                            Some(encoding) => println!("  encoding: {encoding}"),
                            None => println!("  encoding: binary"),
                        }
                    }
                    Err(error) => {
                        eprintln!("error: {error}");
                        failed += 1;
                    }
                }
            }
            i32::from(failed > 0)
        }
        Some(("convert", submatches)) => {
            let inputs: Vec<PathBuf> = submatches
                .get_many::<PathBuf>("inputs")
                .expect("clap requires one input")
                .cloned()
                .collect();
            let to = submatches
                .get_one::<String>("to")
                .expect("clap requires --to");
            let output = submatches
                .get_one::<PathBuf>("output")
                .expect("clap requires --output");
            let force = submatches.get_flag("force");
            convert_files(&inputs, to, output, force)
        }
        _ => 2,
    }
}

/// Print every text reader and every binary reader this build registers.
fn print_formats() {
    let text = FormatRegistry::format_ids();
    let binary = BinaryFormatRegistry::format_ids();
    println!("Registered subtitle formats:");
    for format in &text {
        println!("  {format}");
    }
    for format in &binary {
        println!("  {format} [binary]");
    }
    println!(
        "{} formats registered ({} text, {} binary)",
        text.len() + binary.len(),
        text.len(),
        binary.len()
    );
}

/// Convert the inputs, reporting each failure and returning a nonzero status.
fn convert_files(inputs: &[PathBuf], to: &str, output: &Path, force: bool) -> i32 {
    let writer = match writer_for(to) {
        Ok(writer) => writer,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let jobs = match plan_jobs(inputs, output, writer.extension()) {
        Ok(jobs) => jobs,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };

    let total = jobs.len();
    let mut failed = 0;
    let mut cues = 0;
    for job in jobs {
        match convert(&job.input, &writer, &job.output, force) {
            Ok(conversion) => {
                cues += conversion.cues;
                println!(
                    "{} -> {} ({} cues, {} bytes)",
                    job.input.display(),
                    job.output.display(),
                    conversion.cues,
                    conversion.bytes
                );
            }
            Err(error) => {
                eprintln!("error: {error}");
                failed += 1;
            }
        }
    }

    if failed == 0 {
        println!(
            "Converted {total} file(s) with {}; {cues} cue(s) written.",
            writer.name()
        );
        0
    } else {
        eprintln!("{failed} of {total} file(s) failed");
        1
    }
}
