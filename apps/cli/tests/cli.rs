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

/// Read a written file as text, stripping a leading UTF-8 BOM (text
/// writers following the C# `SaveTextFormat` policy emit one by default).
fn text(path: &Path) -> String {
    let text =
        String::from_utf8(read_capped(path).expect("the file reads")).expect("the text is UTF-8");
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

fn raw_bytes(path: &Path) -> Vec<u8> {
    read_capped(path).expect("the file reads")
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

#[cfg(unix)]
fn write_script(path: &Path, contents: &str) {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;

    let staged = path.with_extension("staged");
    let mut file = std::fs::File::create(&staged).expect("the fake script stages");
    file.write_all(contents.as_bytes())
        .expect("the fake script writes");
    file.sync_all().expect("the fake script reaches storage");
    drop(file);
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
        .expect("the fake script is executable");
    std::fs::rename(&staged, path).expect("the fake script publishes");
}

/// Run the CLI, retrying only when a fake script was refused with the hosted
/// filesystem's text-busy transient (`ADR-W21-16`).
#[cfg(unix)]
fn run_retrying(arguments: &[&str]) -> Output {
    test_support::retry_while_text_busy(
        || {
            let output = run(arguments);
            if !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("Text file busy")
            {
                Err(output)
            } else {
                Ok(output)
            }
        },
        |_| true,
    )
    .unwrap_or_else(|output| output)
}

#[cfg(unix)]
#[test]
fn align_writes_a_timed_vtt_beside_the_audio_with_a_fake_whisper_cli() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let audio = directory.path().join("speech.wav");
    let transcript = directory.path().join("script.txt");
    let model = directory.path().join("ggml-base.bin");
    let tool = directory.path().join("whisper-cli");
    write(&audio, "audio");
    write(&transcript, "Hello world");
    write(&model, "a model");
    write_script(
        &tool,
        r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in
    -f) shift; out="$1.json"; printf '%s\n' '{"transcription":[{"offsets":{"from":0,"to":600},"text":" hello"},{"offsets":{"from":600,"to":1200},"text":" world"}]}' > "$out";;
  esac
  shift
done
exit 0
"#,
    );

    let output = run_retrying(&[
        "align",
        audio.to_str().expect("a UTF-8 path"),
        transcript.to_str().expect("a UTF-8 path"),
        "--language",
        "en",
        "--to",
        "vtt",
        "--whisper-cli",
        tool.to_str().expect("a UTF-8 path"),
        "--whisper-model",
        model.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("language: en"), "{stdout}");
    assert!(stdout.contains("cues: 1"), "{stdout}");
    let aligned = text(&directory.path().join("speech.aligned.vtt"));
    assert!(aligned.starts_with("WEBVTT"), "{aligned}");
    assert!(aligned.contains("Hello world"), "{aligned}");
    assert!(aligned.contains("-->"), "{aligned}");
}

#[cfg(unix)]
#[test]
fn align_requires_whisper_cli_and_model_together() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let audio = directory.path().join("speech.wav");
    let transcript = directory.path().join("script.txt");
    let tool = directory.path().join("whisper-cli");
    write(&audio, "audio");
    write(&transcript, "Hello world");

    let output = run(&[
        "align",
        audio.to_str().expect("a UTF-8 path"),
        transcript.to_str().expect("a UTF-8 path"),
        "--language",
        "en",
        "--whisper-cli",
        tool.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--whisper-model"), "{stderr}");
    assert!(!directory.path().join("speech.aligned.srt").exists());
}

#[cfg(unix)]
#[test]
fn align_with_a_missing_whisper_cli_exits_two_and_writes_nothing() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let audio = directory.path().join("speech.wav");
    let transcript = directory.path().join("script.txt");
    let model = directory.path().join("ggml-base.bin");
    write(&audio, "audio");
    write(&transcript, "Hello world");
    write(&model, "a model");

    let output = run(&[
        "align",
        audio.to_str().expect("a UTF-8 path"),
        transcript.to_str().expect("a UTF-8 path"),
        "--language",
        "en",
        "--whisper-cli",
        directory
            .path()
            .join("missing-whisper-cli")
            .to_str()
            .expect("a UTF-8 path"),
        "--whisper-model",
        model.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("alignment failed"), "{stderr}");
    assert!(!directory.path().join("speech.aligned.srt").exists());
}

#[cfg(unix)]
#[test]
fn translate_in_place_writes_arabic_through_a_fake_llama_completion() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("movie.srt");
    let model = directory.path().join("model.gguf");
    let tool = directory.path().join("llama-completion");
    write(&input, SRT);
    write(&model, "GGUF");
    write_script(&tool, "#!/bin/sh\nprintf 'مرحبا [end of text]\\n\\n\\n'\n");

    let result = run_retrying(&[
        "translate",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "ar",
        "--llama-completion",
        tool.to_str().expect("a UTF-8 path"),
        "--llama-model",
        model.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        stdout.contains("target: ar via llama-completion"),
        "{stdout}"
    );
    assert!(stdout.contains("cues: 1 (1 translated)"), "{stdout}");
    let translated = text(&input);
    assert!(translated.contains("مرحبا"), "{translated}");
    assert!(!translated.contains("[end of text]"), "{translated}");
    assert!(
        translated.contains("00:00:00,500 --> 00:00:02,000"),
        "{translated}"
    );
}

#[cfg(unix)]
#[test]
fn translate_with_a_missing_local_runtime_exits_two_and_keeps_the_input() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("movie.srt");
    let model = directory.path().join("model.gguf");
    write(&input, SRT);
    write(&model, "GGUF");

    let output = run(&[
        "translate",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "ar",
        "--llama-completion",
        directory
            .path()
            .join("missing-llama-completion")
            .to_str()
            .expect("a UTF-8 path"),
        "--llama-model",
        model.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no cloud provider is configured"),
        "{stderr}"
    );
    assert_eq!(text(&input), SRT, "the input is unchanged");
}

const LINT_ISSUES: &str = "1\n00:00:00,000 --> 00:00:00,500\nOne\nTwo\nThree\n\n2\n00:00:01,500 --> 00:00:01,600\n<i>Bad</b>\n";

#[test]
fn lint_of_a_clean_file_reports_clean_and_exits_zero() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("clean.srt");
    write(&input, SRT);

    let output = run(&["lint", input.to_str().expect("a UTF-8 path")]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("(clean)"), "{stdout}");
    assert!(stdout.contains("All 1 file(s) clean."), "{stdout}");
}

#[test]
fn lint_settings_overrides_thresholds_and_warns_on_unknown_keys() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("long-line.srt");
    let long_line = "x".repeat(45);
    write(
        &input,
        &format!("1\n00:00:00,500 --> 00:00:02,000\n{long_line}\n"),
    );

    let default_output = run(&["lint", input.to_str().expect("a UTF-8 path"), "--json"]);
    assert_eq!(default_output.status.code(), Some(1));
    let default_json: serde_json::Value =
        serde_json::from_slice(&default_output.stdout).expect("the lint JSON parses");
    assert_eq!(
        default_json["files"][0]["issues"][0]["type"],
        "line-too-long"
    );

    let settings = directory.path().join("settings.json");
    write(
        &settings,
        r#"{"general": {"subtitleLineMaximumLength": 50}, "typo": 1}"#,
    );
    let output = run(&[
        "lint",
        input.to_str().expect("a UTF-8 path"),
        "--settings",
        settings.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("warning: Ignoring unknown key(s) in --settings file: typo."),
        "{stderr}"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("All 1 file(s) clean."), "{stdout}");

    let bad_settings = directory.path().join("bad.json");
    write(
        &bad_settings,
        r#"{"general": {"subtitleLineMaximumLength": 0}}"#,
    );
    let bad = run(&[
        "lint",
        input.to_str().expect("a UTF-8 path"),
        "--settings",
        bad_settings.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("must be an integer >= 1"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
}

#[test]
fn lint_json_reports_findings_with_upstream_messages_and_exits_one() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("issues.srt");
    write(&input, LINT_ISSUES);

    let output = run(&["lint", input.to_str().expect("a UTF-8 path"), "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the lint JSON parses");
    assert_eq!(json["totalFiles"], 1);
    assert_eq!(json["cleanFiles"], 0);
    assert_eq!(json["totalIssues"], 5);
    let issues = json["files"][0]["issues"].as_array().expect("issues array");
    let types: Vec<&str> = issues
        .iter()
        .map(|issue| issue["type"].as_str().expect("a type"))
        .collect();
    assert_eq!(
        types,
        vec![
            "too-many-lines",
            "display-time-too-short",
            "mismatched-italic",
            "mismatched-bold",
            "display-time-too-short"
        ]
    );
    assert_eq!(issues[0]["paragraphNumber"], 1);
    assert_eq!(issues[0]["message"], "3 lines (max 2).");
    assert_eq!(issues[1]["message"], "Duration 500 ms (min 1000 ms).");
    assert_eq!(issues[2]["message"], "1 '<i>' vs 0 '</i>' tags.");
    assert_eq!(issues[3]["message"], "0 '<b>' vs 1 '</b>' tags.");
    assert_eq!(issues[4]["paragraphNumber"], 2);
    assert_eq!(issues[4]["message"], "Duration 100 ms (min 1000 ms).");
}

#[test]
fn lint_reports_a_load_error_for_an_undetected_file() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("garbage.bin");
    write(&input, "this is not a subtitle");

    let output = run(&["lint", input.to_str().expect("a UTF-8 path"), "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the lint JSON parses");
    assert_eq!(json["files"][0]["issues"][0]["type"], "load-error");
    assert_eq!(json["files"][0]["issues"][0]["paragraphNumber"], 0);
    let message = json["files"][0]["issues"][0]["message"]
        .as_str()
        .expect("a message");
    assert!(message.contains("not detected"), "{message}");
}

#[test]
fn lint_without_patterns_or_matches_exits_one() {
    let output = run(&["lint"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("requires at least one file or pattern"),
        "{stderr}"
    );

    let directory = tempfile::tempdir().expect("a temp directory");
    let pattern = format!("{}/*.nope", directory.path().display());
    let output = run(&["lint", &pattern]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No files matched."), "{stderr}");
}

#[test]
fn lint_expands_quoted_globs_into_one_report_per_file() {
    let directory = tempfile::tempdir().expect("a temp directory");
    write(&directory.path().join("a.srt"), SRT);
    write(&directory.path().join("b.srt"), LINT_ISSUES);
    write(
        &directory.path().join("c.vtt"),
        "WEBVTT\n\n00:00.500 --> 00:02.000\nHello\n",
    );

    let pattern = format!("{}/*.srt", directory.path().display());
    let output = run(&["lint", &pattern, "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the lint JSON parses");
    assert_eq!(json["totalFiles"], 2);
    assert_eq!(json["cleanFiles"], 1);
    assert_eq!(json["totalIssues"], 5);
}

#[cfg(unix)]
const FAKE_ISPELL: &str = r#"#!/bin/sh
echo '@(#) fake ispell'
while IFS= read -r line; do
  case "$line" in
    ^hello|^world) echo '*' ;;
    ^Helo) echo '& Helo 2 0: Hello, Help' ;;
    ^*) word=${line#^}; echo "& $word 0 0: Hello" ;;
  esac
done
"#;

#[cfg(unix)]
#[test]
fn spellcheck_reports_misspellings_through_a_fake_ispell_backend() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(
        &input,
        "1\n00:00:00,500 --> 00:00:02,000\nHelo world\n\n2\n00:00:03,000 --> 00:00:04,000\nHello\n",
    );
    let tool = directory.path().join("fake-enchant");
    write_script(&tool, FAKE_ISPELL);

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--spell-binary",
        tool.to_str().expect("a UTF-8 path"),
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the spell-check JSON parses");
    assert_eq!(json["totalFiles"], 1);
    assert_eq!(json["cleanFiles"], 0);
    assert_eq!(json["totalIssues"], 1);
    let issue = &json["files"][0]["issues"][0];
    assert_eq!(issue["paragraphNumber"], 1);
    assert_eq!(issue["word"], "Helo");
    assert_eq!(issue["index"], 0);
    assert_eq!(issue["suggestions"][0], "Hello");
    assert_eq!(issue["suggestions"][1], "Help");
}

#[cfg(unix)]
#[test]
fn spellcheck_accepts_words_from_the_dictionary_folder() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(&input, "1\n00:00:00,500 --> 00:00:02,000\nZorblax\n");
    let dictionary = directory.path().join("dict");
    write(
        &dictionary.join("en_US_se.xml"),
        "<words>\n\t<word>Zorblax</word>\n</words>\n",
    );
    let tool = directory.path().join("fake-enchant");
    write_script(&tool, FAKE_ISPELL);

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--dictionary-folder",
        dictionary.to_str().expect("a UTF-8 path"),
        "--spell-binary",
        tool.to_str().expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("All 1 file(s) clean."), "{stdout}");
}

#[cfg(unix)]
#[test]
fn spellcheck_with_an_unusable_dictionary_exits_two() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(&input, SRT);
    let tool = directory.path().join("broken-enchant");
    write_script(&tool, "#!/bin/sh\necho '@(#) fake ispell'\nexit 0\n");

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "zz_ZZ",
        "--spell-binary",
        tool.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("returned 0 response(s)"), "{stderr}");
}

#[test]
fn spellcheck_with_a_missing_binary_exits_two() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(&input, SRT);

    let output = run(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--spell-binary",
        directory
            .path()
            .join("missing-enchant")
            .to_str()
            .expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("is not a file"), "{stderr}");
}

#[test]
fn spellcheck_without_patterns_exits_two() {
    let output = run(&["spellcheck", "--language", "en_US"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("requires at least one file or pattern"),
        "{stderr}"
    );
}

#[test]
fn spellcheck_with_an_invalid_change_all_pair_exits_two() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(&input, SRT);

    let output = run(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--change-all",
        "nope",
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("expected FROM=TO"), "{stderr}");
}

/// A UseAlways fixture: `teh` is replaced with `hello`, which the fake
/// backend accepts, so the file ends up clean with one replacement.
#[cfg(unix)]
fn write_use_always_fixture(
    directory: &std::path::Path,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let input = directory.join("spell.srt");
    write(&input, "1\n00:00:00,500 --> 00:00:02,000\nteh world\n");
    let dictionary = directory.join("dict");
    write(
        &dictionary.join("en_US_UseAlways.xml"),
        "<UseAlways>\n\t<Pair from=\"teh\" to=\"hello\" />\n</UseAlways>\n",
    );
    let tool = directory.join("fake-enchant");
    write_script(&tool, FAKE_ISPELL);
    (input, dictionary)
}

#[cfg(unix)]
fn contains_file_named(root: &Path, name: &str) -> bool {
    for entry in std::fs::read_dir(root).expect("the temp dir reads") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            if contains_file_named(&path, name) {
                return true;
            }
        } else if path.ends_with(name) {
            return true;
        }
    }
    false
}

#[cfg(unix)]
#[test]
fn spellcheck_applies_the_persisted_use_always_list() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (input, dictionary) = write_use_always_fixture(directory.path());

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--dictionary-folder",
        dictionary.to_str().expect("a UTF-8 path"),
        "--spell-binary",
        directory
            .path()
            .join("fake-enchant")
            .to_str()
            .expect("a UTF-8 path"),
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the spell-check JSON parses");
    assert_eq!(json["totalIssues"], 0);
    assert_eq!(json["cleanFiles"], 1);
    assert_eq!(json["totalReplacements"], 1);
    assert_eq!(json["files"][0]["issueCount"], 0);
    assert_eq!(json["files"][0]["replacements"], 1);
}

#[cfg(unix)]
#[test]
fn spellcheck_no_use_always_ignores_the_persisted_list() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (input, dictionary) = write_use_always_fixture(directory.path());

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--dictionary-folder",
        dictionary.to_str().expect("a UTF-8 path"),
        "--spell-binary",
        directory
            .path()
            .join("fake-enchant")
            .to_str()
            .expect("a UTF-8 path"),
        "--no-use-always",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the spell-check JSON parses");
    assert_eq!(json["totalIssues"], 1);
    assert_eq!(json["files"][0]["issues"][0]["word"], "teh");
    assert_eq!(json["totalReplacements"], 0);
    assert_eq!(json["files"][0]["replacements"], 0);
}

#[cfg(unix)]
#[test]
fn spellcheck_change_all_pair_is_session_only() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("spell.srt");
    write(&input, "1\n00:00:00,500 --> 00:00:02,000\nteh world\n");
    let tool = directory.path().join("fake-enchant");
    write_script(&tool, FAKE_ISPELL);

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--spell-binary",
        tool.to_str().expect("a UTF-8 path"),
        "--change-all",
        "teh=hello",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("the spell-check JSON parses");
    assert_eq!(json["totalIssues"], 0);
    assert_eq!(json["cleanFiles"], 1);
    assert_eq!(json["totalReplacements"], 1);
    assert_eq!(json["files"][0]["replacements"], 1);
    assert!(
        !contains_file_named(directory.path(), "en_US_UseAlways.xml"),
        "a session pair must not be persisted"
    );
}

#[cfg(unix)]
#[test]
fn spellcheck_text_output_reports_automatic_replacements() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (input, dictionary) = write_use_always_fixture(directory.path());

    let output = run_retrying(&[
        "spellcheck",
        input.to_str().expect("a UTF-8 path"),
        "--language",
        "en_US",
        "--dictionary-folder",
        dictionary.to_str().expect("a UTF-8 path"),
        "--spell-binary",
        directory
            .path()
            .join("fake-enchant")
            .to_str()
            .expect("a UTF-8 path"),
    ]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("(clean)"), "{stdout}");
    assert!(
        stdout.contains("  1 automatic use-always replacement(s)\n"),
        "{stdout}"
    );
    assert!(stdout.contains("All 1 file(s) clean."), "{stdout}");
    assert!(
        stdout.contains("1 automatic use-always replacement(s) applied.\n"),
        "{stdout}"
    );
}

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Run one convert and return its raw output bytes, asserting success.
fn convert_bytes(args: &[&str], output: &Path) -> Vec<u8> {
    let output_args: Vec<String> = args
        .iter()
        .map(|arg| {
            if *arg == "{OUT}" {
                output.to_str().expect("a UTF-8 path").to_string()
            } else {
                (*arg).to_string()
            }
        })
        .collect();
    let references: Vec<&str> = output_args.iter().map(String::as_str).collect();
    let result = run(&references);
    assert!(
        result.status.success(),
        "args: {args:?}\nstderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    raw_bytes(output)
}

#[test]
fn convert_defaults_to_a_utf8_bom() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let output = directory.path().join("out.srt");
    let bytes = convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
        ],
        &output,
    );
    assert!(bytes.starts_with(&UTF8_BOM), "{bytes:?}");
}

#[test]
fn convert_encoding_variants_control_the_bom() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);

    // The output file names avoid the colon in the colon-form flag: Windows
    // rejects `:` in file names (os error 87).
    for (index, (flag, encoded)) in [
        ("--encoding=utf-8", true),
        ("--encoding:utf-8-bom", true),
        ("--encoding", false),
    ]
    .into_iter()
    .enumerate()
    {
        let output = directory.path().join(format!("out-{index}.srt"));
        let mut args = vec![
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
        ];
        let expects_bom = encoded;
        if flag == "--encoding" {
            args.push("--encoding");
            args.push("utf-8-no-bom");
        } else {
            args.push(flag);
        }
        let bytes = convert_bytes(&args, &output);
        assert_eq!(bytes.starts_with(&UTF8_BOM), expects_bom, "{flag}");
    }
}

#[test]
fn convert_empty_encoding_and_fallback_are_skipped() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let output = directory.path().join("out.srt");
    // Empty/whitespace values must not fail validation and must leave the
    // default (UTF-8 BOM) policy in place.
    let bytes = convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--encoding:",
            "--input-encoding-fallback=  ",
        ],
        &output,
    );
    assert!(bytes.starts_with(&UTF8_BOM), "{bytes:?}");
}

#[test]
fn convert_unknown_encoding_fails_fast_with_a_hint() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let output = directory.path().join("out.srt");
    let result = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        output.to_str().expect("a UTF-8 path"),
        "--encoding",
        "bogus-encoding",
    ]);
    assert_eq!(result.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("Unknown encoding 'bogus-encoding' for --encoding"),
        "{stderr}"
    );
    assert!(!output.exists());
}

#[test]
fn convert_source_encoding_preserves_input_bom_state() {
    let directory = tempfile::tempdir().expect("a temp directory");

    let plain = directory.path().join("plain.srt");
    write(&plain, SRT);
    let plain_out = directory.path().join("plain-out.srt");
    let bytes = convert_bytes(
        &[
            "convert",
            plain.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--encoding:source",
        ],
        &plain_out,
    );
    assert!(!bytes.starts_with(&UTF8_BOM), "{bytes:?}");

    let bommed = directory.path().join("bom.srt");
    let mut contents = UTF8_BOM.to_vec();
    contents.extend_from_slice(SRT.as_bytes());
    std::fs::write(&bommed, &contents).expect("the fixture writes");
    let bom_out = directory.path().join("bom-out.srt");
    let bytes = convert_bytes(
        &[
            "convert",
            bommed.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--encoding",
            "source",
        ],
        &bom_out,
    );
    assert!(bytes.starts_with(&UTF8_BOM), "{bytes:?}");
}

#[test]
fn convert_input_encoding_fallback_decodes_legacy_bytes() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("legacy.srt");
    // "café" in windows-1252: é is the single byte 0xE9, invalid UTF-8.
    let mut contents: Vec<u8> = b"1\n00:00:00,500 --> 00:00:02,000\ncaf".to_vec();
    contents.push(0xE9);
    contents.extend_from_slice(b"\n");
    std::fs::write(&input, &contents).expect("the fixture writes");
    let output = directory.path().join("out.srt");
    convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--inputencodingfallback:windows-1252",
        ],
        &output,
    );
    assert!(text(&output).contains("café"), "{}", text(&output));
}

#[test]
fn convert_webvtt_forces_bom_and_itunes_forces_no_bom() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);

    let vtt = directory.path().join("out.vtt");
    let bytes = convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "vtt",
            "--output",
            "{OUT}",
            "--encoding",
            "utf-8-no-bom",
        ],
        &vtt,
    );
    assert!(bytes.starts_with(&UTF8_BOM), "{bytes:?}");

    let itt = directory.path().join("out.itt");
    let bytes = convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "iTunes Timed Text",
            "--output",
            "{OUT}",
            "--encoding",
            "utf-8-bom",
        ],
        &itt,
    );
    assert!(!bytes.starts_with(&UTF8_BOM), "{bytes:?}");
}

#[test]
fn convert_rtf_output_is_ascii() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, "1\n00:00:00,500 --> 00:00:02,000\ncafé ☃\n");
    let output = directory.path().join("out.rtf");
    let bytes = convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "rtf",
            "--output",
            "{OUT}",
        ],
        &output,
    );
    assert!(bytes.iter().all(|byte| *byte < 0x80), "{bytes:?}");
    assert!(
        !bytes.windows(2).any(|pair| pair == [0xC3, 0xA9]),
        "{bytes:?}"
    );
    assert!(bytes.contains(&b'?'), "{bytes:?}");
}

#[test]
fn convert_settings_colon_and_equals_forms_load_and_warn_on_unknown_keys() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let settings = directory.path().join("cfg.json");
    write(
        &settings,
        r#"{"generall": {"subtitleLineMaximumLength": 30}}"#,
    );

    for (label, form) in [
        ("colon", format!("--settings:{}", settings.display())),
        ("equals", format!("--settings={}", settings.display())),
    ] {
        let output = directory.path().join(format!("out-{label}.srt"));
        let result = run(&[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            output.to_str().expect("a UTF-8 path"),
            &form,
        ]);
        assert!(
            result.status.success(),
            "{label}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let stderr = String::from_utf8_lossy(&result.stderr);
        let expected = "warning: Ignoring unknown key(s) in --settings file: generall. Check for typos, or update seconv if the key was added in a newer version.";
        assert!(stderr.contains(expected), "{label}: {stderr}");
    }
}

#[test]
fn convert_empty_settings_path_is_skipped() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    // Every empty-valued --settings form is ignored (no settings loaded,
    // no clap empty-value error) and conversion proceeds with defaults.
    for (label, form_args) in [
        ("colon", vec!["--settings:"]),
        ("equals", vec!["--settings="]),
        ("space", vec!["--settings", ""]),
        ("space-whitespace", vec!["--settings", "  "]),
    ] {
        let output = directory.path().join(format!("out-{label}.srt"));
        let mut args: Vec<&str> = vec![
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
        ];
        args.extend(form_args);
        let bytes = convert_bytes(&args, &output);
        assert!(bytes.starts_with(&UTF8_BOM), "{label}: {bytes:?}");
    }
}

#[test]
fn convert_profile_without_settings_is_an_error() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let output = directory.path().join("out.srt");
    let result = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        output.to_str().expect("a UTF-8 path"),
        "--profile",
        "demo",
    ]);
    assert_eq!(result.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("--profile requires --settings:<path.json>"),
        "{stderr}"
    );
    assert!(!output.exists());
}

#[test]
fn convert_profile_selects_an_overlay_and_rejects_unknown_names() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let settings = directory.path().join("profiles.json");
    write(&settings, r#"{"profiles": {"demo": {}, "other": null}}"#);

    let output = directory.path().join("out.srt");
    let selected = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        output.to_str().expect("a UTF-8 path"),
        "--settings",
        settings.to_str().expect("a UTF-8 path"),
        "--profile",
        "demo",
    ]);
    assert!(
        selected.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&selected.stderr)
    );
    assert!(output.exists());

    let missing_output = directory.path().join("missing.srt");
    let missing = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        missing_output.to_str().expect("a UTF-8 path"),
        "--settings",
        settings.to_str().expect("a UTF-8 path"),
        "--profile",
        "absent",
    ]);
    assert_eq!(missing.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        stderr.contains(
            "error: Loading --settings file: Profile 'absent' not found in settings. Available: demo, other"
        ),
        "{stderr}"
    );
    assert!(!missing_output.exists());
}

const FPS_FIXTURE: &str = "1\n00:00:01,000 --> 00:00:04,000\nHello, World!\n\n2\n00:00:05,000 --> 00:00:08,000\nThis is a test subtitle.\n";

const CUE_FIXTURE: &str = "1\n00:00:00,000 --> 00:00:01,000\nfirst\n\n2\n00:00:01,000 --> 00:00:02,000\n- drop me\n\n3\n00:00:02,000 --> 00:00:03,000\nkeep one\n\n4\n00:00:03,000 --> 00:00:04,000\nkeep two\n\n5\n00:00:04,000 --> 00:00:05,000\nlast\n";

#[test]
fn convert_offset_accepts_space_colon_and_negative_forms() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(
        &input,
        "1\n00:00:01,000 --> 00:00:03,000\nHello\n\n2\n00:00:05,000 --> 00:00:07,000\nWorld\n",
    );

    // Colon seconv form with hh:mm:ss:ms parts.
    let shifted = directory.path().join("shifted.srt");
    let output = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        shifted.to_str().expect("a UTF-8 path"),
        "--offset:00:00:01:500",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let contents = text(&shifted).replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:02,500 --> 00:00:04,500"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:06,500 --> 00:00:08,500"),
        "{contents}"
    );

    // Space form with a negative value: allow_hyphen_values must take -500.
    let earlier = directory.path().join("earlier.srt");
    let output = run(&[
        "convert",
        input.to_str().expect("a UTF-8 path"),
        "--to",
        "srt",
        "--output",
        earlier.to_str().expect("a UTF-8 path"),
        "--offset",
        "-500",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let contents = text(&earlier).replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:00,500 --> 00:00:02,500"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:04,500 --> 00:00:06,500"),
        "{contents}"
    );
}

#[test]
fn convert_frame_rate_rounds_to_whole_milliseconds_like_upstream() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, FPS_FIXTURE);
    let output_path = directory.path().join("out.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--fps:25",
            "--targetfps:23.976",
        ],
        &output_path,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");

    // The exact timestamps asserted by upstream FrameRateConversionTest.
    assert!(
        contents.contains("00:00:01,043 --> 00:00:04,171"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:05,214 --> 00:00:08,342"),
        "{contents}"
    );
}

#[test]
fn convert_target_fps_uses_settings_rate_and_profile_overlay() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, "1\n00:00:01,000 --> 00:00:03,000\nHello\n");
    let settings = directory.path().join("settings.json");
    write(
        &settings,
        r#"{
            "general": {"currentFrameRate": 25},
            "profiles": {"film": {"general": {"currentFrameRate": 50}}}
        }"#,
    );

    // No --fps: the source rate is general.currentFrameRate (25), so 25 -> 50 halves.
    let base_out = directory.path().join("base.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--settings",
            settings.to_str().expect("a UTF-8 path"),
            "--target-fps",
            "50",
        ],
        &base_out,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:00,500 --> 00:00:01,500"),
        "{contents}"
    );

    // The selected profile overlays currentFrameRate 50, so 50 -> 50 is unchanged.
    let profile_out = directory.path().join("profile.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--settings",
            settings.to_str().expect("a UTF-8 path"),
            "--profile",
            "film",
            "--target-fps:50",
        ],
        &profile_out,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:01,000 --> 00:00:03,000"),
        "{contents}"
    );
}

#[test]
fn convert_target_fps_without_settings_uses_default_23_976() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, "1\n00:00:01,000 --> 00:00:03,000\nHello\n");
    let output_path = directory.path().join("out.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--targetfps=25",
        ],
        &output_path,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    // Source 23.976 -> target 25 multiplies by 23.976/25: 1000 ms becomes
    // 959.04 (959) and 3000 ms becomes 2877.12 (2877).
    assert!(
        contents.contains("00:00:00,959 --> 00:00:02,877"),
        "{contents}"
    );
}

#[test]
fn convert_batch_applies_timing_transforms_to_every_file() {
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
        "srt",
        "--output",
        output_dir.to_str().expect("a UTF-8 path"),
        "--offset:00:00:00:500",
        "--renumber:7",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    for (name, body) in [("first.srt", "Hello"), ("second.srt", "World")] {
        let contents = text(&output_dir.join(name)).replace("\r\n", "\n");
        let contents = contents.trim_start_matches('\u{feff}');
        assert!(
            contents.starts_with(&format!("7\n00:00:01,000 --> 00:00:02,500\n{body}")),
            "{name}: {contents}"
        );
    }
}

#[test]
fn convert_change_speed_rounds_each_time_away_from_zero() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(
        &input,
        "1\n00:00:01,500 --> 00:00:03,500\nFirst.\n\n2\n00:00:03,500 --> 00:00:05,000\nSecond.\n",
    );
    let output_path = directory.path().join("out.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--change-speed",
            "100.1001",
        ],
        &output_path,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");

    // The exact timestamps asserted by upstream ChangeSpeedTest.
    assert!(
        contents.contains("00:00:01,499 --> 00:00:03,497"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:03,497 --> 00:00:04,995"),
        "{contents}"
    );
}

#[test]
fn convert_adjust_duration_honours_gap_and_settings_limits() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(
        &input,
        "1\n00:00:00,000 --> 00:00:01,000\nFirst\n\n2\n00:00:02,000 --> 00:00:03,000\nSecond\n",
    );

    // Defaults: cue 1 stops 24 ms before cue 2 (1976); cue 2 extends to 4500.
    let default_out = directory.path().join("default.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--adjust-duration:1500",
        ],
        &default_out,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:00,000 --> 00:00:01,976"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:02,000 --> 00:00:04,500"),
        "{contents}"
    );

    // --settings minimum gap 100 ms and maximum display 2000 ms:
    // cue 1 stops at 1900, cue 2 is capped at 2000 ms of display time (4000).
    let settings = directory.path().join("limits.json");
    write(
        &settings,
        r#"{"general": {"minimumMillisecondsBetweenLines": 100, "subtitleMaximumDisplayMilliseconds": 2000}}"#,
    );
    let settings_out = directory.path().join("settings.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--settings",
            settings.to_str().expect("a UTF-8 path"),
            "--adjustduration:1500",
        ],
        &settings_out,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:00,000 --> 00:00:01,900"),
        "{contents}"
    );
    assert!(
        contents.contains("00:00:02,000 --> 00:00:04,000"),
        "{contents}"
    );
}

#[test]
fn convert_delete_transforms_renumber_and_renumber_runs_last() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, CUE_FIXTURE);

    // --delete-contains:-  passes a hyphen-leading text value through the colon
    // form; --renumber runs after all deletions so start 10 is preserved.
    let output_path = directory.path().join("out.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--delete-first:1",
            "--delete-last",
            "1",
            "--delete-contains:- ",
            "--renumber=10",
        ],
        &output_path,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("10\n00:00:02,000 --> 00:00:03,000\nkeep one"),
        "{contents}"
    );
    assert!(
        contents.contains("11\n00:00:03,000 --> 00:00:04,000\nkeep two"),
        "{contents}"
    );
    assert!(!contents.contains("drop me"), "{contents}");
    assert!(!contents.contains("first"), "{contents}");
    assert!(!contents.contains("last"), "{contents}");

    // Without --renumber, a deletion renumbers the survivors from 1.
    let renumbered_out = directory.path().join("renumbered.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--delete-first",
            "2",
        ],
        &renumbered_out,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    // Default SRT output carries a UTF-8 BOM; drop it before prefix checks.
    let contents = contents.trim_start_matches('\u{feff}');
    assert!(
        contents.starts_with("1\n00:00:02,000 --> 00:00:03,000\nkeep one"),
        "{contents}"
    );
    assert!(
        contents.contains("2\n00:00:03,000 --> 00:00:04,000\nkeep two"),
        "{contents}"
    );
    assert!(
        contents.contains("3\n00:00:04,000 --> 00:00:05,000\nlast"),
        "{contents}"
    );
}

#[test]
fn convert_blank_offset_and_empty_delete_contains_are_no_ops() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);
    let output_path = directory.path().join("out.srt");
    let contents = String::from_utf8(convert_bytes(
        &[
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            "{OUT}",
            "--offset",
            "   ",
            "--delete-contains",
            "",
        ],
        &output_path,
    ))
    .expect("UTF-8")
    .replace("\r\n", "\n");
    assert!(
        contents.contains("00:00:00,500 --> 00:00:02,000\nHello"),
        "{contents}"
    );
}

#[test]
fn convert_invalid_timing_transform_flags_fail_fast_without_writing() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let input = directory.path().join("in.srt");
    write(&input, SRT);

    let cases: &[(&[&str], &str)] = &[
        (
            &["--change-speed", "0"],
            "--change-speed must be greater than 0 (got 0).",
        ),
        (
            &["--change-speed", "-5"],
            "--change-speed must be greater than 0 (got -5).",
        ),
        (&["--offset:abc"], "The offset value 'abc' is invalid."),
        (
            &["--offset", "1:2:3:4:5"],
            "The offset value '1:2:3:4:5' is invalid.",
        ),
        (
            &["--fps", "0", "--target-fps", "25"],
            "must be a finite number greater than 0 (got 0)",
        ),
        (
            &["--target-fps", "0"],
            "must be a finite number greater than 0 (got 0)",
        ),
        (
            &["--target-fps", "NaN"],
            "must be a finite number greater than 0",
        ),
        (&["--fps", "25"], "--target-fps"),
    ];

    for (index, (flags, expected)) in cases.iter().enumerate() {
        let output_path = directory.path().join(format!("existing-{index}.srt"));
        // Pre-existing output with --force: a rejected option must leave the
        // file untouched, not truncate or replace it.
        write(&output_path, "SENTINEL");
        let mut args: Vec<&str> = vec![
            "convert",
            input.to_str().expect("a UTF-8 path"),
            "--to",
            "srt",
            "--output",
            output_path.to_str().expect("a UTF-8 path"),
            "--force",
        ];
        args.extend(flags.iter().copied());
        let result = run(&args);
        assert_eq!(result.status.code(), Some(2), "flags {flags:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains(expected),
            "flags {flags:?}: expected {expected:?} in {stderr:?}"
        );
        assert_eq!(
            text(&output_path),
            "SENTINEL",
            "flags {flags:?} must not touch the existing output"
        );
    }
}
