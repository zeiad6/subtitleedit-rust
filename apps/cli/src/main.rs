//! # CLI binary
//!
//! Batch conversion, inspection and the format list. The work lives in the
//! library beside this file, so the command line stays a thin clap wrapper and
//! the same functions are unit-tested without spawning a process.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, ArgGroup, Command, value_parser};
use subtitle_edit_cli::encoding::{self, ConvertOptions};
use subtitle_edit_cli::settings::{self};
use subtitle_edit_cli::spell_check::SpellCheckOptions;
use subtitle_edit_cli::transform::{self, ConvertTiming, ConvertTransforms};
use subtitle_edit_cli::{
    AlignOptions, EditOptions, TranslateOptions, align_audio, compare_files,
    convert_with_transforms, edit_file, extract_subtitle_track, format_time, inspect, lint,
    plan_jobs, repair_file, spell_check, stream_list, translate_file, writer_for,
};
use subtitle_engine::Casing;
use subtitle_engine::compare::{CompareOptions, CompareVisual};
use subtitle_formats::{BinaryFormatRegistry, FormatRegistry};
use subtitle_timing::DisplayTimeLimits;

// The workspace lint forbids `process::exit` in libraries and parsers. The CLI
// binary's `main` is the documented exception in `clippy.toml`/SECURITY_BASELINE.
#[allow(clippy::disallowed_methods)]
fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().collect();
    let preprocessed = preprocess_settings_args(&args);
    let matches = Command::new("subtitle-edit-cli")
        .version(env!("CARGO_PKG_VERSION"))
        .about(
            "Convert, inspect, edit, translate, align and repair subtitle files; list and extract media tracks",
        )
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
            Command::new("streams")
                .about("List the tracks a media container holds")
                .arg(
                    Arg::new("files")
                        .value_name("FILE")
                        .num_args(1..)
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli streams movie.mkv",
                ),
        )
        .subcommand(
            Command::new("extract")
                .about("Extract one embedded subtitle track from a media container as text")
                .arg(
                    Arg::new("input")
                        .value_name("FILE")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("track")
                        .long("track")
                        .value_name("INDEX")
                        .required(true)
                        .value_parser(value_parser!(u32))
                        .help("The container's stream index, as the 'streams' listing reports it"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file; defaults to the input name with a .track<index>.srt suffix"),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli extract movie.mkv --track 2\n  subtitle-edit-cli extract movie.mkv --track 2 -o arabic.srt",
                ),
        )
        .subcommand(
            Command::new("compare")
                .about("Compare two subtitle files cue by cue")
                .arg(
                    Arg::new("left")
                        .value_name("LEFT")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("right")
                        .value_name("RIGHT")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("ignore-whitespace")
                        .long("ignore-whitespace")
                        .action(ArgAction::SetTrue)
                        .help("Ignore all whitespace when comparing text"),
                )
                .arg(
                    Arg::new("ignore-formatting")
                        .long("ignore-formatting")
                        .action(ArgAction::SetTrue)
                        .help("Ignore HTML and ASSA formatting tags"),
                )
                .arg(
                    Arg::new("ignore-numbering")
                        .long("ignore-numbering")
                        .action(ArgAction::SetTrue)
                        .help("Ignore cue numbers"),
                )
                .arg(
                    Arg::new("ignore-time-ms")
                        .long("ignore-time-ms")
                        .value_name("MS")
                        .value_parser(value_parser!(u32))
                        .default_value("0")
                        .help("Treat start and end times within MS milliseconds as equal"),
                )
                .arg(
                    Arg::new("show")
                        .long("show")
                        .value_name("VIEW")
                        .value_parser(["all", "differences", "text"])
                        .default_value("all")
                        .help("Rows to show: all, differences (any difference), or text"),
                )
                .arg(
                    Arg::new("letters")
                        .long("letters")
                        .action(ArgAction::SetTrue)
                        .help("Count changed words letter by letter (Japanese, Chinese)"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the comparison as JSON"),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli compare current.srt reference.srt\n  subtitle-edit-cli compare current.srt reference.srt --show differences --ignore-formatting\n  subtitle-edit-cli compare current.srt reference.srt --json",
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
                .arg(
                    Arg::new("settings")
                        .long("settings")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Path to a JSON settings file (loaded before conversion; unknown keys warn)"),
                )
                .arg(
                    Arg::new("profile")
                        .long("profile")
                        .value_name("NAME")
                        .value_parser(value_parser!(String))
                        .help("Profile name from the --settings file (requires --settings)"),
                )
                .arg(
                    Arg::new("encoding")
                        .long("encoding")
                        .value_name("NAME")
                        .value_parser(value_parser!(String))
                        .help("Output encoding: utf-8, utf-8-bom, utf-8-no-bom, integer code page, or encoding name. Use 'source' to keep the input encoding."),
                )
                .arg(
                    Arg::new("input-encoding-fallback")
                        .long("input-encoding-fallback")
                        .value_name("NAME")
                        .alias("inputencodingfallback")
                        .value_parser(value_parser!(String))
                        .help("Encoding to assume when input is not UTF-8 / has no BOM. Ignored when --encoding is set."),
                )
                .arg(
                    Arg::new("offset")
                        .long("offset")
                        .value_name("OFFSET")
                        .allow_hyphen_values(true)
                        .help("Shift every cue by OFFSET: milliseconds, or ':', ',' or '.' separated parts (ss:ms, mm:ss:ms or hh:mm:ss:ms); repeated leading +/- toggle the sign"),
                )
                .arg(
                    Arg::new("fps")
                        .long("fps")
                        .value_name("FPS")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(f64))
                        .requires("target-fps")
                        .help("Source frame rate for --target-fps (defaults to general.currentFrameRate from --settings, or 23.976)"),
                )
                .arg(
                    Arg::new("target-fps")
                        .long("target-fps")
                        .value_name("FPS")
                        .alias("targetfps")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(f64))
                        .help("Convert all cue times from the source frame rate to FPS, rounding to whole milliseconds"),
                )
                .arg(
                    Arg::new("change-speed")
                        .long("change-speed")
                        .value_name("PERCENT")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(f64))
                        .help("Scale all cue times by 100/PERCENT (125 makes cues faster/shorter; must be greater than 0)"),
                )
                .arg(
                    Arg::new("adjust-duration")
                        .long("adjust-duration")
                        .value_name("MS")
                        .alias("adjustduration")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(i32))
                        .help("Add MS milliseconds to every cue's end time (negative shortens), keeping duration limits and the gap to the next cue"),
                )
                .arg(
                    Arg::new("delete-first")
                        .long("delete-first")
                        .value_name("COUNT")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(i32))
                        .help("Remove the first COUNT cues, then renumber from 1 (ignored when COUNT is 0 or less)"),
                )
                .arg(
                    Arg::new("delete-last")
                        .long("delete-last")
                        .value_name("COUNT")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(i32))
                        .help("Remove the last COUNT cues, then renumber from 1 (ignored when COUNT is 0 or less)"),
                )
                .arg(
                    Arg::new("delete-contains")
                        .long("delete-contains")
                        .value_name("TEXT")
                        .allow_hyphen_values(true)
                        .help("Remove every cue whose text contains TEXT (case-sensitive), then renumber from 1"),
                )
                .arg(
                    Arg::new("renumber")
                        .long("renumber")
                        .value_name("START")
                        .allow_hyphen_values(true)
                        .value_parser(value_parser!(i32))
                        .help("Number the cues sequentially from START; applied after every transform that deletes or renumbers"),
                )
                .after_help(
                    "Timing transforms run in seconv order: --offset, --target-fps, --change-speed, --adjust-duration, then deletions, then --renumber.\n\nExamples:\n  subtitle-edit-cli convert movie.srt --to vtt -o movie.vtt\n  subtitle-edit-cli convert *.srt --to \"Avid STL\" -o converted/\n  subtitle-edit-cli convert movie.srt --to srt -o out.srt --encoding utf-8\n  subtitle-edit-cli convert movie.srt --to srt -o out.srt --input-encoding-fallback windows-1252\n  subtitle-edit-cli convert in.srt --to srt -o out.srt --offset:00:00:01:500 --renumber:10\n  subtitle-edit-cli convert in.srt --to srt -o out.srt --fps 25 --target-fps 23.976\n  subtitle-edit-cli convert in.srt --to srt -o out.srt --change-speed 125 --adjust-duration:-100\n  subtitle-edit-cli convert in.srt --to srt -o out.srt --delete-first 1 --delete-contains:\"drop me\"\n\nExit codes: 0 written, 1 partial failure, 2 nothing written.",
                ),
        )
        .subcommand(
            Command::new("edit")
                .about("Apply text and timing edits to a subtitle file, in place by default")
                .arg(
                    Arg::new("input")
                        .value_name("FILE")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("casing")
                        .long("casing")
                        .value_name("RULE")
                        .value_parser(["normal", "upper", "lower", "title"])
                        .help("Casing applied to every cue's text"),
                )
                .arg(
                    Arg::new("shift-ms")
                        .long("shift-ms")
                        .value_name("MS")
                        .value_parser(value_parser!(i64))
                        .allow_hyphen_values(true)
                        .help("Move every cue earlier (negative) or later (positive) by MS milliseconds"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file or directory; defaults to editing the input in place"),
                )
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("FORMAT")
                        .requires("output")
                        .help("Writer name or extension; defaults to the detected input format"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace an existing output file"),
                )
                .group(
                    ArgGroup::new("edit-operation")
                        .required(true)
                        .multiple(true)
                        .args(["casing", "shift-ms"]),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli edit movie.srt --casing upper\n  subtitle-edit-cli edit movie.srt --shift-ms -500 -o shifted.srt\n\nExit codes: 0 written, 2 nothing written.",
                ),
        )
        .subcommand(
            Command::new("repair")
                .about("Validate and auto-fix a subtitle file, in place by default")
                .arg(
                    Arg::new("input")
                        .value_name("FILE")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file or directory; defaults to repairing the input in place"),
                )
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("FORMAT")
                        .requires("output")
                        .help("Writer name or extension; defaults to the detected input format"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace an existing output file"),
                )
                .arg(
                    Arg::new("check")
                        .long("check")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["output", "to", "force"])
                        .help("Report findings and would-be repairs without writing"),
                )
                .after_help(
                    "Examples:\n  subtitle-edit-cli repair movie.srt -o fixed.srt\n  subtitle-edit-cli repair movie.srt --check\n\nExit codes: 0 done (or --check clean), 1 --check found findings, 2 nothing written.",
                ),
        )
        .subcommand(
            Command::new("align")
                .about("Align a transcript to an audio file with whisper.cpp word timings")
                .arg(
                    Arg::new("audio")
                        .value_name("AUDIO")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("transcript")
                        .value_name("TRANSCRIPT")
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("UTF-8 text file holding the reference transcript"),
                )
                .arg(
                    Arg::new("language")
                        .long("language")
                        .value_name("LANG")
                        .required(true)
                        .help("BCP-47 language of the transcript (for example en or ar)"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file or directory; defaults to <audio stem>.aligned.srt beside the audio"),
                )
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("FORMAT")
                        .help("Writer name or extension for the output; defaults to srt"),
                )
                .arg(
                    Arg::new("whisper-cli")
                        .long("whisper-cli")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .requires("whisper-model")
                        .help("whisper.cpp whisper-cli executable; overrides SUBTITLE_RUST_WHISPER_CLI and PATH"),
                )
                .arg(
                    Arg::new("whisper-model")
                        .long("whisper-model")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .requires("whisper-cli")
                        .help("whisper.cpp GGML/GGUF model file; overrides SUBTITLE_RUST_WHISPER_MODEL"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace an existing output file"),
                )
                .after_help(
                    "The transcript's wording is kept; only the timings come from whisper.cpp.\n\nExamples:\n  subtitle-edit-cli align speech.wav transcript.txt --language en\n  subtitle-edit-cli align speech.wav transcript.txt --language ar -o timed.srt --whisper-cli whisper-cli --whisper-model ggml-base.bin\n\nExit codes: 0 written, 2 nothing written.",
                ),
        )
        .subcommand(
            Command::new("translate")
                .about("Translate a subtitle with a local llama.cpp model (local only)")
                .arg(
                    Arg::new("input")
                        .value_name("FILE")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("to")
                        .long("to")
                        .value_name("LANG")
                        .required(true)
                        .help("Target language BCP-47 code (for example ar, ar-EG or en)"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output file or directory; defaults to translating the input in place"),
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .requires("output")
                        .help("Writer name or extension; defaults to the detected input format"),
                )
                .arg(
                    Arg::new("llama-completion")
                        .long("llama-completion")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("llama.cpp llama-completion executable; overrides SUBTITLE_RUST_LLAMA_COMPLETION and PATH"),
                )
                .arg(
                    Arg::new("llama-model")
                        .long("llama-model")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("GGUF model file; overrides SUBTITLE_RUST_LLAMA_MODEL"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace an existing output file"),
                )
                .after_help(
                    "Each non-blank cue is sent to the local model one at a time; no text leaves the machine.\nThe CLI configures no cloud provider, so a missing local model is an error.\n\nExamples:\n  subtitle-edit-cli translate movie.srt --to ar\n  subtitle-edit-cli translate movie.srt --to ar -o translated.srt --llama-completion llama-completion --llama-model qwen2.5-1.5b.gguf\n\nExit codes: 0 written, 2 nothing written.",
                ),
        )
        .subcommand(
            Command::new("lint")
                .about("Validate subtitle files for timing, line, tag and overlap problems")
                .arg(
                    Arg::new("patterns")
                        .value_name("PATTERN")
                        .num_args(0..)
                        .help("Files or glob patterns; quote a glob so the CLI expands it"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the lint report as JSON"),
                )
                .arg(
                    Arg::new("settings")
                        .long("settings")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Path to a JSON settings file overriding lint thresholds (e.g. general.subtitleLineMaximumLength)"),
                )
                .after_help(
                    "Checks every paragraph for empty text, more than two lines, lines over 43 characters (after HTML removal), unbalanced <i>/<b> tags, display times outside 1000-8000 ms, and overlaps or gaps under 24 ms.\n\nExamples:\n  subtitle-edit-cli lint movie.srt\n  subtitle-edit-cli lint 'season/*.srt' --json\n  subtitle-edit-cli lint movie.srt --settings cfg.json\n\nExit codes: 0 all clean, 1 issues, a load error, no patterns or no matched files.",
                ),
        )
        .subcommand(
            Command::new("spellcheck")
                .about("Spell-check subtitle files with a local dictionary backend")
                .arg(
                    Arg::new("patterns")
                        .value_name("PATTERN")
                        .num_args(0..)
                        .help("Files or glob patterns; quote a glob so the CLI expands it"),
                )
                .arg(
                    Arg::new("language")
                        .long("language")
                        .value_name("CODE")
                        .required(true)
                        .help("Dictionary code such as en_US; also names the word and name lists"),
                )
                .arg(
                    Arg::new("dictionary-folder")
                        .long("dictionary-folder")
                        .value_name("DIR")
                        .value_parser(value_parser!(PathBuf))
                        .help("Folder holding <code>_se.xml, name, abbreviation and user lists"),
                )
                .arg(
                    Arg::new("spell-binary")
                        .long("spell-binary")
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("enchant-2, hunspell or aspell executable; defaults to a PATH lookup"),
                )
                .arg(
                    Arg::new("treat-in-apostrophe-as-ing")
                        .long("treat-in-apostrophe-as-ing")
                        .action(ArgAction::SetTrue)
                        .help("Accept English words spelled with a dropped g (runnin')"),
                )
                .arg(
                    Arg::new("change-all")
                        .long("change-all")
                        .value_name("FROM=TO")
                        .action(ArgAction::Append)
                        .num_args(1)
                        .help("Session-only replacement pair FROM=TO (repeatable); applied while scanning"),
                )
                .arg(
                    Arg::new("no-use-always")
                        .long("no-use-always")
                        .action(ArgAction::SetTrue)
                        .help("Ignore the dictionary folder's <language>_UseAlways.xml list"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the spell-check report as JSON"),
                )
                .after_help(
                    "The tool talks to a local enchant-2, hunspell or aspell dictionary over the ispell pipe protocol; no text leaves the machine and no dictionary data is bundled. A missing tool or dictionary is an error.\n\nExamples:\n  subtitle-edit-cli spellcheck movie.srt --language en_US\n  subtitle-edit-cli spellcheck movie.srt --language en_US --dictionary-folder Dictionaries --json\n  subtitle-edit-cli spellcheck movie.srt --language en_US --change-all teh=the --no-use-always\n\nExit codes: 0 clean, 1 misspellings found, 2 error.",
                ),
        )
        .get_matches_from(&preprocessed);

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
        Some(("streams", submatches)) => {
            let files: Vec<PathBuf> = submatches
                .get_many::<PathBuf>("files")
                .expect("clap requires one file")
                .cloned()
                .collect();
            let mut failed = 0;
            for file in files {
                match stream_list(&file) {
                    Ok(streams) => {
                        println!("{}", file.display());
                        for stream in &streams {
                            let mut line = format!("  {}", stream.label());
                            if let (Some(width), Some(height)) = (stream.width, stream.height) {
                                line.push_str(&format!(" {width}x{height}"));
                            }
                            if let Some(channels) = stream.channels {
                                line.push_str(&format!(" {channels}ch"));
                            }
                            println!("{line}");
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
        Some(("extract", submatches)) => {
            let input = submatches
                .get_one::<PathBuf>("input")
                .expect("clap requires the input")
                .clone();
            let track = *submatches
                .get_one::<u32>("track")
                .expect("clap requires --track");
            let output = submatches
                .get_one::<PathBuf>("output")
                .cloned()
                .unwrap_or_else(|| default_track_output(&input, track));
            match extract_subtitle_track(&input, track, &output) {
                Ok(()) => {
                    println!(
                        "{} track #{} -> {}",
                        input.display(),
                        track,
                        output.display()
                    );
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    1
                }
            }
        }
        Some(("compare", submatches)) => {
            let left = submatches
                .get_one::<PathBuf>("left")
                .expect("clap requires the left file")
                .clone();
            let right = submatches
                .get_one::<PathBuf>("right")
                .expect("clap requires the right file")
                .clone();
            let options = CompareOptions {
                ignore_whitespace: submatches.get_flag("ignore-whitespace"),
                ignore_formatting: submatches.get_flag("ignore-formatting"),
                ignore_numbering: submatches.get_flag("ignore-numbering"),
                ignore_time_difference_ms: *submatches
                    .get_one::<u32>("ignore-time-ms")
                    .expect("clap supplies the default"),
                break_to_letters: submatches.get_flag("letters"),
                visual: match submatches
                    .get_one::<String>("show")
                    .map(String::as_str)
                    .unwrap_or("all")
                {
                    "differences" => CompareVisual::ShowOnlyDifferences,
                    "text" => CompareVisual::ShowOnlyDifferencesInText,
                    _ => CompareVisual::All,
                },
            };
            match compare_files(&left, &right, &options) {
                Ok(comparison) => {
                    if submatches.get_flag("json") {
                        match comparison.json() {
                            Ok(json) => println!("{json}"),
                            Err(error) => {
                                eprintln!("error: {error}");
                                return 2;
                            }
                        }
                    } else {
                        print!("{}", comparison.render());
                    }
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    1
                }
            }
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

            // --profile selects a named overlay from the settings file, so it
            // is meaningless (and an error in seconv) without --settings.
            // A whitespace-only settings path counts as absent, matching
            // C#'s IsNullOrWhiteSpace checks.
            let settings_path = submatches
                .get_one::<PathBuf>("settings")
                .filter(|path| !path.to_string_lossy().trim().is_empty());
            let profile = submatches
                .get_one::<String>("profile")
                .filter(|profile| !profile.trim().is_empty());
            if profile.is_some() && settings_path.is_none() {
                eprintln!("error: --profile requires --settings:<path.json>");
                return 2;
            }

            // Load --settings file fail-fast before planning/writing anything.
            // Its general.* thresholds feed --adjust-duration limits and
            // general.currentFrameRate is the default source for --target-fps.
            let mut display_limits = DisplayTimeLimits::default();
            let mut settings_frame_rate = None;
            if let Some(settings_path) = settings_path {
                match settings::load_settings_for_profile(
                    settings_path,
                    profile.map(String::as_str),
                ) {
                    Ok(settings) => {
                        if !settings.unknown_keys.is_empty() {
                            let keys = settings.unknown_keys.join(", ");
                            eprintln!(
                                "warning: Ignoring unknown key(s) in --settings file: {keys}. Check for typos, or update seconv if the key was added in a newer version."
                            );
                        }
                        display_limits = DisplayTimeLimits {
                            minimum_display_ms: settings.lint_thresholds.min_display_ms as f64,
                            maximum_display_ms: settings.lint_thresholds.max_display_ms as f64,
                            minimum_gap_ms: settings.lint_thresholds.min_gap_ms as f64,
                        };
                        settings_frame_rate = settings.current_frame_rate;
                    }
                    Err(error) => {
                        eprintln!("error: Loading --settings file: {error}");
                        return 2;
                    }
                }
            }

            // Resolve encoding options fail-fast before planning/writing
            // anything. Whitespace-only values are skipped entirely (seconv
            // validates only non-whitespace values): no encoding means the
            // default UTF-8-with-BOM policy, no fallback means auto-detect.
            let mut options = ConvertOptions::default();
            if let Some(enc_name) = submatches
                .get_one::<String>("encoding")
                .filter(|name| !name.trim().is_empty())
            {
                match encoding::parse_encoding(enc_name, true, false) {
                    Ok(form) => options.encoding = Some(form),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                }
            }
            if let Some(fb_name) = submatches
                .get_one::<String>("input-encoding-fallback")
                .filter(|name| !name.trim().is_empty())
            {
                match encoding::parse_encoding(fb_name, false, true) {
                    Ok(form) => options.input_encoding_fallback = Some(form),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                }
            }

            // Build and validate the timing/cleanup transforms fail-fast before
            // planning or writing anything.
            let offset_ms = match submatches
                .get_one::<String>("offset")
                .filter(|value| !value.trim().is_empty())
            {
                Some(raw) => match transform::parse_offset(raw) {
                    Ok(offset) => Some(offset),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                },
                None => None,
            };
            let transforms = ConvertTransforms {
                offset_ms,
                source_fps: submatches.get_one::<f64>("fps").copied(),
                target_fps: submatches.get_one::<f64>("target-fps").copied(),
                change_speed_percent: submatches.get_one::<f64>("change-speed").copied(),
                adjust_duration_ms: submatches
                    .get_one::<i32>("adjust-duration")
                    .map(|value| i64::from(*value)),
                delete_first: submatches
                    .get_one::<i32>("delete-first")
                    .map(|value| i64::from(*value)),
                delete_last: submatches
                    .get_one::<i32>("delete-last")
                    .map(|value| i64::from(*value)),
                delete_contains: submatches.get_one::<String>("delete-contains").cloned(),
                renumber: submatches.get_one::<i32>("renumber").copied(),
            };
            if let Err(error) = transforms.validate(settings_frame_rate) {
                eprintln!("error: {error}");
                return 2;
            }

            let timing = ConvertTiming {
                transforms: &transforms,
                limits: &display_limits,
                settings_frame_rate,
            };
            convert_files(&inputs, to, output, force, &options, &timing)
        }
        Some(("edit", submatches)) => {
            let input = submatches
                .get_one::<PathBuf>("input")
                .expect("clap requires the input");
            let output = submatches.get_one::<PathBuf>("output");
            let to = submatches.get_one::<String>("to");
            let options = EditOptions {
                casing: submatches
                    .get_one::<String>("casing")
                    .map(|rule| match rule.as_str() {
                        "upper" => Casing::Upper,
                        "lower" => Casing::Lower,
                        "title" => Casing::Title,
                        _ => Casing::Normal,
                    }),
                shift_ms: submatches.get_one::<i64>("shift-ms").copied(),
            };
            match edit_file(
                input,
                output.map(PathBuf::as_path),
                to.map(String::as_str),
                &options,
                submatches.get_flag("force"),
            ) {
                Ok(outcome) => {
                    print!("{}", outcome.render());
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    2
                }
            }
        }
        Some(("repair", submatches)) => {
            let input = submatches
                .get_one::<PathBuf>("input")
                .expect("clap requires the input");
            let output = submatches.get_one::<PathBuf>("output");
            let to = submatches.get_one::<String>("to");
            let check = submatches.get_flag("check");
            match repair_file(
                input,
                output.map(PathBuf::as_path),
                to.map(String::as_str),
                submatches.get_flag("force"),
                check,
            ) {
                Ok(outcome) => {
                    print!("{}", outcome.render());
                    i32::from(check && outcome.had_findings())
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    2
                }
            }
        }
        Some(("align", submatches)) => {
            let audio = submatches
                .get_one::<PathBuf>("audio")
                .expect("clap requires the audio");
            let transcript = submatches
                .get_one::<PathBuf>("transcript")
                .expect("clap requires the transcript");
            let options = AlignOptions {
                language: submatches
                    .get_one::<String>("language")
                    .expect("clap requires --language"),
                whisper_cli: submatches
                    .get_one::<PathBuf>("whisper-cli")
                    .map(PathBuf::as_path),
                whisper_model: submatches
                    .get_one::<PathBuf>("whisper-model")
                    .map(PathBuf::as_path),
            };
            match align_audio(
                audio,
                transcript,
                submatches
                    .get_one::<PathBuf>("output")
                    .map(PathBuf::as_path),
                submatches.get_one::<String>("to").map(String::as_str),
                &options,
                submatches.get_flag("force"),
            ) {
                Ok(outcome) => {
                    print!("{}", outcome.render());
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    2
                }
            }
        }
        Some(("translate", submatches)) => {
            let input = submatches
                .get_one::<PathBuf>("input")
                .expect("clap requires the input");
            let options = TranslateOptions {
                target_language: submatches
                    .get_one::<String>("to")
                    .expect("clap requires --to"),
                llama_completion: submatches
                    .get_one::<PathBuf>("llama-completion")
                    .map(PathBuf::as_path),
                llama_model: submatches
                    .get_one::<PathBuf>("llama-model")
                    .map(PathBuf::as_path),
            };
            match translate_file(
                input,
                submatches
                    .get_one::<PathBuf>("output")
                    .map(PathBuf::as_path),
                submatches.get_one::<String>("format").map(String::as_str),
                &options,
                submatches.get_flag("force"),
            ) {
                Ok(outcome) => {
                    print!("{}", outcome.render());
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    2
                }
            }
        }
        Some(("lint", submatches)) => {
            let patterns: Vec<String> = submatches
                .get_many::<String>("patterns")
                .map(|values| values.cloned().collect())
                .unwrap_or_default();
            if patterns.is_empty() {
                eprintln!("error: 'lint' requires at least one file or pattern.");
                eprintln!("usage: subtitle-edit-cli lint <pattern>... [--json]");
                return 1;
            }

            // Load --settings file fail-fast before linting anything. A
            // whitespace-only path counts as absent (seconv parity).
            let thresholds = if let Some(settings_path) = submatches
                .get_one::<PathBuf>("settings")
                .filter(|path| !path.to_string_lossy().trim().is_empty())
            {
                match settings::load_settings(settings_path) {
                    Ok(settings) => {
                        if !settings.unknown_keys.is_empty() {
                            let keys = settings.unknown_keys.join(", ");
                            eprintln!(
                                "warning: Ignoring unknown key(s) in --settings file: {keys}. Check for typos, or update seconv if the key was added in a newer version."
                            );
                        }
                        settings.lint_thresholds
                    }
                    Err(error) => {
                        eprintln!("error: Loading --settings file: {error}");
                        return 2;
                    }
                }
            } else {
                lint::LintThresholds::default()
            };

            let files = lint::expand_patterns(&patterns);
            if files.is_empty() {
                eprintln!("No files matched.");
                return 1;
            }
            let mut reports = Vec::with_capacity(files.len());
            let mut has_error = false;
            for file in &files {
                match lint::lint_file(Path::new(file), &thresholds) {
                    Ok(report) => reports.push(report),
                    Err(error) => {
                        has_error = true;
                        reports.push(lint::LintReport {
                            path: file.clone(),
                            issues: vec![lint::LintIssue {
                                kind: "load-error".to_string(),
                                paragraph_number: 0,
                                message: error.to_string(),
                            }],
                        });
                    }
                }
            }
            if submatches.get_flag("json") {
                match lint::render_lint_json(&reports) {
                    Ok(json) => println!("{json}"),
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                }
            } else {
                print!("{}", lint::render_lint_text(&reports));
            }
            i32::from(has_error || reports.iter().any(|report| !report.is_clean()))
        }
        Some(("spellcheck", submatches)) => {
            let patterns: Vec<String> = submatches
                .get_many::<String>("patterns")
                .map(|values| values.cloned().collect())
                .unwrap_or_default();
            if patterns.is_empty() {
                eprintln!("error: 'spellcheck' requires at least one file or pattern.");
                eprintln!(
                    "usage: subtitle-edit-cli spellcheck <pattern>... --language <code> [--json] [--change-all FROM=TO] [--no-use-always]"
                );
                return 2;
            }
            let mut change_all = Vec::new();
            if let Some(values) = submatches.get_many::<String>("change-all") {
                for value in values {
                    match spell_check::parse_change_all_pair(value) {
                        Ok(pair) => change_all.push(pair),
                        Err(error) => {
                            eprintln!("error: {error}");
                            return 2;
                        }
                    }
                }
            }
            let options = SpellCheckOptions {
                language: submatches
                    .get_one::<String>("language")
                    .expect("clap requires --language")
                    .clone(),
                dictionary_folder: submatches.get_one::<PathBuf>("dictionary-folder").cloned(),
                spell_binary: submatches.get_one::<PathBuf>("spell-binary").cloned(),
                treat_in_apostrophe_as_ing: submatches.get_flag("treat-in-apostrophe-as-ing"),
                change_all,
                no_use_always: submatches.get_flag("no-use-always"),
            };
            match spell_check::spell_check_files(&patterns, &options) {
                Ok(summary) => {
                    if submatches.get_flag("json") {
                        match summary.render_json() {
                            Ok(json) => println!("{json}"),
                            Err(error) => {
                                eprintln!("error: {error}");
                                return 2;
                            }
                        }
                    } else {
                        print!("{}", summary.render_text());
                    }
                    i32::from(summary.has_issues())
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    2
                }
            }
        }
        _ => 2,
    }
}

/// Where an extracted track lands when the caller names nothing: beside the
/// media file, under a name that says which track it was, as SubRip.
fn default_track_output(input: &Path, track: u32) -> PathBuf {
    let stem = input
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "media".to_string());
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}.track{track}.srt"))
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
fn convert_files(
    inputs: &[PathBuf],
    to: &str,
    output: &Path,
    force: bool,
    options: &ConvertOptions,
    timing: &ConvertTiming<'_>,
) -> i32 {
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
        match convert_with_transforms(&job.input, &writer, &job.output, force, options, timing) {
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

/// Colon-syntax options rewritten into clap's `--opt value` form before
/// parsing (seconv accepts `--encoding:utf-8` and friends): the token as
/// matched, and the canonical token it is rewritten to.
const COLON_OPTIONS: &[(&str, &str)] = &[
    ("--settings:", "--settings"),
    ("--encoding:", "--encoding"),
    ("--input-encoding-fallback:", "--input-encoding-fallback"),
    ("--inputencodingfallback:", "--input-encoding-fallback"),
    ("--offset:", "--offset"),
    ("--fps:", "--fps"),
    ("--target-fps:", "--target-fps"),
    ("--targetfps:", "--target-fps"),
    ("--change-speed:", "--change-speed"),
    ("--adjust-duration:", "--adjust-duration"),
    ("--adjustduration:", "--adjust-duration"),
    ("--delete-first:", "--delete-first"),
    ("--delete-last:", "--delete-last"),
    ("--delete-contains:", "--delete-contains"),
    ("--renumber:", "--renumber"),
];

/// Rewrite colon-syntax tokens (`--settings:<path>`, `--encoding:<name>`,
/// `--input-encoding-fallback:<name>`, `--inputencodingfallback:<name>`, and
/// the convert timing/cleanup options such as `--offset:00:00:01:500`)
/// into `--opt` `<value>` pairs before clap parsing, so the seconv colon
/// syntax works anywhere on the command line. The value is everything after
/// the first colon, so paths and hh:mm:ss:ms offsets containing colons
/// survive intact.
///
/// Does not rewrite after a `--` end-of-options marker. Empty values for
/// `--encoding`/`--input-encoding-fallback` pass through as empty tokens
/// (the handlers skip whitespace-empty values, matching seconv), but
/// empty-valued `--settings` tokens are dropped entirely in every form
/// (`--settings:`, `--settings=`, `--settings ""`): clap's `PathBuf` value
/// parser rejects an empty value with "a value is required … but none was
/// supplied" before the handler could treat it as absent, unlike the
/// `String` parsers used for the encoding options. A `--settings` token
/// with no following value at all is left alone so clap still reports the
/// missing value.
fn preprocess_settings_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut after_dash_dash = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if after_dash_dash {
            out.push(arg.clone());
            continue;
        }
        if arg == "--" {
            after_dash_dash = true;
            out.push(arg.clone());
            continue;
        }
        // Drop empty-valued --settings in equals and space forms.
        if arg == "--settings=" {
            continue;
        }
        if arg == "--settings" && args.get(index).is_some_and(|next| next.is_empty()) {
            index += 1; // swallow the empty value token too
            continue;
        }
        let mut rewritten = false;
        for &(prefix, canonical) in COLON_OPTIONS {
            if let Some(rest) = arg.strip_prefix(prefix) {
                // An empty --settings: value is dropped (see above); empty
                // encoding values are preserved for the handlers to skip.
                if !(prefix == "--settings:" && rest.is_empty()) {
                    out.push(canonical.to_string());
                    out.push(rest.to_string());
                }
                rewritten = true;
                break;
            }
        }
        if !rewritten {
            out.push(arg.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::preprocess_settings_args;

    fn preprocess(args: &[&str]) -> Vec<String> {
        preprocess_settings_args(
            &args
                .iter()
                .map(|arg| (*arg).to_string())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn colon_forms_rewrite_to_separate_value_tokens() {
        assert_eq!(
            preprocess(&["convert", "--settings:cfg.json"]),
            ["convert", "--settings", "cfg.json"]
        );
        assert_eq!(
            preprocess(&["--encoding:utf-8-no-bom"]),
            ["--encoding", "utf-8-no-bom"]
        );
        assert_eq!(
            preprocess(&["--input-encoding-fallback:windows-1252"]),
            ["--input-encoding-fallback", "windows-1252"]
        );
        assert_eq!(
            preprocess(&["--inputencodingfallback:1252"]),
            ["--input-encoding-fallback", "1252"]
        );
    }

    #[test]
    fn equals_forms_and_other_tokens_pass_through_untouched() {
        assert_eq!(
            preprocess(&["--settings=cfg.json", "--encoding=utf-8", "movie.srt"]),
            ["--settings=cfg.json", "--encoding=utf-8", "movie.srt"]
        );
    }

    #[test]
    fn empty_encoding_colon_values_become_empty_tokens() {
        assert_eq!(preprocess(&["--encoding:"]), ["--encoding", ""]);
        assert_eq!(
            preprocess(&["--input-encoding-fallback:"]),
            ["--input-encoding-fallback", ""]
        );
    }

    #[test]
    fn empty_settings_tokens_are_dropped_in_every_form() {
        assert_eq!(preprocess(&["--settings:"]), Vec::<&str>::new());
        assert_eq!(
            preprocess(&["convert", "--settings=", "movie.srt"]),
            ["convert", "movie.srt"]
        );
        assert_eq!(preprocess(&["--settings", "", "movie.srt"]), ["movie.srt"]);
        // A bare --settings with no following token is left for clap to
        // report as a missing value.
        assert_eq!(preprocess(&["--settings"]), ["--settings"]);
    }

    #[test]
    fn value_keeps_embedded_colons() {
        assert_eq!(
            preprocess(&["--settings:C:\\cfg\\s.json"]),
            ["--settings", "C:\\cfg\\s.json"]
        );
    }

    #[test]
    fn nothing_rewrites_after_the_dash_dash_marker() {
        assert_eq!(
            preprocess(&["--", "--encoding:utf-8"]),
            ["--", "--encoding:utf-8"]
        );
    }

    #[test]
    fn colon_forms_cover_convert_transform_options() {
        assert_eq!(
            preprocess(&["convert", "--offset:-00:00:01:500"]),
            ["convert", "--offset", "-00:00:01:500"]
        );
        assert_eq!(preprocess(&["--fps:25"]), ["--fps", "25"]);
        assert_eq!(
            preprocess(&["--target-fps:23.976"]),
            ["--target-fps", "23.976"]
        );
        assert_eq!(
            preprocess(&["--targetfps:23.976"]),
            ["--target-fps", "23.976"]
        );
        assert_eq!(
            preprocess(&["--change-speed:125"]),
            ["--change-speed", "125"]
        );
        assert_eq!(
            preprocess(&["--adjust-duration:-500"]),
            ["--adjust-duration", "-500"]
        );
        assert_eq!(
            preprocess(&["--adjustduration:250"]),
            ["--adjust-duration", "250"]
        );
        assert_eq!(preprocess(&["--delete-first:2"]), ["--delete-first", "2"]);
        assert_eq!(preprocess(&["--delete-last:3"]), ["--delete-last", "3"]);
        assert_eq!(
            preprocess(&["--delete-contains:- "]),
            ["--delete-contains", "- "]
        );
        assert_eq!(
            preprocess(&["--delete-contains:"]),
            ["--delete-contains", ""]
        );
        assert_eq!(preprocess(&["--renumber:10"]), ["--renumber", "10"]);
    }
}
