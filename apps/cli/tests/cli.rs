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

#[test]
fn compare_prints_rows_summary_and_json() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let left = directory.path().join("left.srt");
    let right = directory.path().join("right.srt");
    write(&left, SRT);
    write(&right, &SRT.replace("Hello", "Hallo"));

    let output = run(&[
        "compare",
        left.to_str().expect("a UTF-8 path"),
        right.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[changed]"), "{stdout}");
    assert!(stdout.contains("differs: text"), "{stdout}");
    assert!(
        stdout.contains("1 aligned rows, 1 difference(s), 1 text difference(s)"),
        "{stdout}"
    );

    let json_output = run(&[
        "compare",
        left.to_str().expect("a UTF-8 path"),
        right.to_str().expect("a UTF-8 path"),
        "--json",
    ]);
    assert!(json_output.status.success());
    let json: serde_json::Value =
        serde_json::from_slice(&json_output.stdout).expect("the JSON output parses");
    assert_eq!(json["all_count"], 1);
    assert_eq!(json["difference_count"], 1);
    assert_eq!(json["text_difference_count"], 1);
    assert_eq!(json["rows"][0]["kind"], "changed");
    assert_eq!(json["rows"][0]["left"]["text"], "Hello");
    assert_eq!(json["rows"][0]["right"]["text"], "Hallo");
    assert_eq!(json["rows"][0]["differs"]["text"], true);
}

#[test]
fn compare_honours_the_ignore_and_show_flags() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let left = directory.path().join("left.srt");
    let right = directory.path().join("right.srt");
    write(&left, "1\n00:00:00,500 --> 00:00:02,000\nHello world\n");
    write(&right, "1\n00:00:00,500 --> 00:00:02,000\nHello   world\n");

    let strict = run(&[
        "compare",
        left.to_str().expect("a UTF-8 path"),
        right.to_str().expect("a UTF-8 path"),
        "--show",
        "differences",
    ]);
    assert!(strict.status.success());
    let stdout = String::from_utf8_lossy(&strict.stdout);
    assert!(stdout.contains("[changed]"), "{stdout}");
    assert!(stdout.contains("1 difference(s)"), "{stdout}");

    let ignored = run(&[
        "compare",
        left.to_str().expect("a UTF-8 path"),
        right.to_str().expect("a UTF-8 path"),
        "--ignore-whitespace",
    ]);
    assert!(ignored.status.success());
    let stdout = String::from_utf8_lossy(&ignored.stdout);
    assert!(stdout.contains("[same]"), "{stdout}");
    assert!(stdout.contains("0 difference(s)"), "{stdout}");
}

#[test]
fn compare_reports_a_missing_file_as_an_error() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let left = directory.path().join("left.srt");
    write(&left, SRT);
    let missing = directory.path().join("missing.srt");
    let output = run(&[
        "compare",
        left.to_str().expect("a UTF-8 path"),
        missing.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cannot read"), "{stderr}");
}

#[test]
fn edit_applies_casing_and_a_shift_and_writes_the_output() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("input.srt");
    let output = directory.path().join("edited.srt");
    write(&input, SRT);

    let result = run(&[
        "edit",
        input.to_str().expect("a UTF-8 path"),
        "--casing",
        "upper",
        "--shift-ms",
        "1000",
        "-o",
        output.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("casing: upper"), "{stdout}");
    assert!(stdout.contains("time shift: +1000 ms"), "{stdout}");
    let edited = text(&output);
    assert!(edited.contains("HELLO"), "{edited}");
    assert!(edited.contains("00:00:01,500 --> 00:00:03,000"), "{edited}");
}

#[test]
fn edit_without_an_operation_is_a_usage_error() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("input.srt");
    write(&input, SRT);

    let output = run(&["edit", input.to_str().expect("a UTF-8 path")]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("required"), "{stderr}");
}

#[test]
fn repair_fixes_a_short_cue_and_writes_the_output() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("short.srt");
    let output = directory.path().join("repaired.srt");
    write(&input, "1\n00:00:00,000 --> 00:00:00,100\nToo short\n");

    let result = run(&[
        "repair",
        input.to_str().expect("a UTF-8 path"),
        "-o",
        output.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("repairs applied: 1"), "{stdout}");
    let repaired = text(&output);
    assert!(
        repaired.contains("00:00:00,000 --> 00:00:01,000"),
        "{repaired}"
    );
}

#[test]
fn repair_check_exits_one_with_findings_and_writes_nothing() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("short.srt");
    write(&input, "1\n00:00:00,000 --> 00:00:00,100\nToo short\n");

    let output = run(&["repair", input.to_str().expect("a UTF-8 path"), "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("findings before: 2"), "{stdout}");
    assert!(stdout.contains("--check: nothing written"), "{stdout}");
}

#[test]
fn repair_check_of_a_clean_file_exits_zero() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("clean.srt");
    write(&input, "1\n00:00:00,000 --> 00:00:02,000\nClean cue\n");

    let output = run(&["repair", input.to_str().expect("a UTF-8 path"), "--check"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("findings before: 0"), "{stdout}");
}

#[test]
fn repair_of_an_undetected_input_exits_two() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("garbage.bin");
    write(&input, "this is not a subtitle");

    let output = run(&["repair", input.to_str().expect("a UTF-8 path")]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not detected"), "{stderr}");
}
