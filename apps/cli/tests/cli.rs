//! End-to-end tests for the `subtitle-edit-cli` binary.
//!
//! These invoke the built executable, so they cover the clap wiring as well as
//! the conversion library: a subcommand that is advertised must run.

use std::path::Path;
use std::process::{Command, Output};

use subtitle_edit_cli::read_capped;

const SRT: &str = "1\n00:00:00,500 --> 00:00:02,000\nHello\n";

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_subtitle-edit-cli"))
}

fn text(path: &Path) -> String {
    String::from_utf8(read_capped(path).expect("the file reads")).expect("the text is UTF-8")
}

fn run(arguments: &[&str]) -> Output {
    binary().args(arguments).output().expect("the CLI starts")
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("the fixture directory");
    }
    std::fs::write(path, contents).expect("the fixture writes");
}

#[test]
fn formats_lists_text_and_binary_readers() {
    let output = run(&["formats"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("SubRip (srt)"), "{stdout}");
    assert!(stdout.contains("Avid STL (stl)"), "{stdout}");
    assert!(stdout.contains("binary"), "{stdout}");
}

#[test]
fn convert_writes_each_file_in_a_batch() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let first = directory.path().join("first.srt");
    let second = directory.path().join("second.srt");
    write(&first, SRT);
    write(&second, &SRT.replace("Hello", "World"));
    let output_dir = directory.path().join("converted");

    let output = run(&[
        "convert",
        first.to_str().expect("a UTF-8 path"),
        second.to_str().expect("a UTF-8 path"),
        "--to",
        "vtt",
        "--output",
        output_dir.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let first_vtt = text(&output_dir.join("first.vtt"));
    let second_vtt = text(&output_dir.join("second.vtt"));
    assert!(first_vtt.starts_with("WEBVTT"));
    assert!(first_vtt.contains("Hello"));
    assert!(second_vtt.contains("World"));
}

#[test]
fn an_undetected_input_fails_with_a_clear_message() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("garbage.bin");
    write(&input, "this is not a subtitle");
    let output = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        directory
            .path()
            .join("out.srt")
            .to_str()
            .expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not detected"), "{stderr}");
}

#[test]
fn an_existing_output_needs_force() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("first.srt");
    let output_path = directory.path().join("first.vtt");
    write(&input, SRT);

    let arguments = [
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "vtt",
        "--output",
        output_path.to_str().expect("a UTF-8 path"),
    ];
    assert!(run(&arguments).status.success());
    assert_eq!(run(&arguments).status.code(), Some(1));

    let mut forced = arguments.to_vec();
    forced.push("--force");
    assert!(
        run(&forced).status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run(&forced).stderr)
    );
}

#[test]
fn a_partial_batch_failure_keeps_the_good_output_and_exits_one() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let good = directory.path().join("good.srt");
    let bad = directory.path().join("bad.bin");
    write(&good, SRT);
    write(&bad, "not a subtitle");
    let output_dir = directory.path().join("converted");

    let output = run(&[
        "convert",
        good.to_str().expect("a UTF-8 path"),
        bad.to_str().expect("a UTF-8 path"),
        "--to",
        "vtt",
        "--output",
        output_dir.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output_dir.join("good.vtt").is_file());
    assert!(!output_dir.join("bad.vtt").exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("1 of 2 file(s) failed"), "{stderr}");
}

#[test]
fn info_reports_the_detected_format_and_cues() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("first.srt");
    write(&input, SRT);

    let output = run(&["info", input.to_str().expect("a UTF-8 path")]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("format: SubRip (.srt)"), "{stdout}");
    assert!(stdout.contains("cues: 1"), "{stdout}");
    assert!(stdout.contains("encoding: utf-8"), "{stdout}");
}
