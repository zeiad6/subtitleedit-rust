//! End-to-end gate tests against a fake `tesseract` shell script.
//!
//! The real-binary tests live in `tesseract_integration.rs` and skip when the
//! tool is absent. These tests need no external tool at all: they install a
//! small `/bin/sh` script as the OCR binary, so the full spawn → stdin →
//! stdout/stderr → deadline path of [`TesseractOcr::ocr_bytes`] runs here for
//! the output cap, the wall-clock timeout and cancellation, which the unit
//! tests only cover helper by helper. Unix only, like the other child-process
//! tests in the crate.

#![cfg(unix)]

use ocr_engine::ocr_error::Error;
use ocr_engine::{MAX_TSV_BYTES, TesseractOcr};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Write an executable `/bin/sh` script named for this test and process.
fn fake_tool(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "subtitle-rust-ocr-fake-{name}-{}.sh",
        std::process::id()
    ));
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("the fake tool writes");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the fake tool is executable");
    path
}

/// A spawn refusal on an overlay filesystem is transient; retry it like the
/// rest of the workspace does, and pass every other error straight through.
fn is_text_busy(error: &Error) -> bool {
    error.to_string().contains("Text file busy")
}

/// Read at most 64 bytes of a file. `std::fs::read_to_string` is disallowed
/// workspace-wide (unbounded reads of untrusted files), and a pid file written
/// by `echo $$` never needs more than a handful of bytes, so the 64-byte cap
/// keeps the read bounded without changing what the test validates.
fn read_pid_bounded(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buffer = [0u8; 64];
    let mut filled = 0;
    while filled < buffer.len() {
        let read = file.read(&mut buffer[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    String::from_utf8(buffer[..filled].to_vec())
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

#[test]
fn fake_tool_output_is_parsed_including_arabic_and_stripped_marks() {
    // The heredoc keeps literal tabs. The word rows are the Tesseract 5.5.0
    // measurement of the Arabic fixture (shared `line_num` 1, sequential
    // `word_num`s, logical RTL order), plus the invisible U+200E Tesseract
    // puts after an Arabic word in a mixed-script run; the parser must strip
    // the mark.
    let script = fake_tool(
        "parse",
        "cat > /dev/null\ncat <<'TSV'\n\
level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
1\t1\t0\t0\t0\t0\t0\t0\t900\t220\t-1\t\n\
5\t1\t1\t1\t1\t1\t236\t89\t138\t63\t91.415085\tمرحبا\u{200E}\n\
5\t1\t1\t1\t1\t2\t65\t89\t146\t70\t91.415085\tبالعالم\n\
TSV\n",
    );
    let provider = TesseractOcr::new(&script);

    let result = test_support::retry_while_text_busy(
        || provider.ocr_bytes(b"tiny image bytes", Some("ara"), None),
        is_text_busy,
    )
    .expect("the fake tool answers with a valid TSV");

    assert_eq!((result.image_width, result.image_height), (900, 220));
    assert_eq!(result.regions.len(), 1);
    assert_eq!(result.regions[0].text, "مرحبا بالعالم");
    assert!(
        (0.8..=0.95).contains(&result.regions[0].confidence),
        "unexpected mean confidence: {}",
        result.regions[0].confidence
    );

    let _ = std::fs::remove_file(&script);
}

#[test]
fn oversized_stdout_is_refused_with_the_typed_cap_error() {
    let script = fake_tool(
        "oversize",
        "cat > /dev/null\nhead -c 16777300 /dev/zero | tr '\\0' 'x'\n",
    );
    let provider = TesseractOcr::new(&script);
    let started = Instant::now();

    let error = test_support::retry_while_text_busy(
        || provider.ocr_bytes(b"tiny image bytes", Some("eng"), None),
        is_text_busy,
    )
    .expect_err("output above the cap must fail");

    assert!(
        matches!(error, Error::OutputTooLarge { limit } if limit == MAX_TSV_BYTES),
        "unexpected error: {error:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the cap must stop the run promptly"
    );

    let _ = std::fs::remove_file(&script);
}

#[test]
fn slow_child_times_out_and_is_reaped() {
    let script = fake_tool("timeout", "cat > /dev/null\nsleep 30\n");
    let provider = TesseractOcr::new(&script).with_timeout(Duration::from_millis(300));
    let started = Instant::now();

    let error = test_support::retry_while_text_busy(
        || provider.ocr_bytes(b"tiny image bytes", Some("eng"), None),
        is_text_busy,
    )
    .expect_err("the child must exceed its deadline");

    assert!(
        matches!(error, Error::Timeout(limit) if limit == Duration::from_millis(300)),
        "unexpected error: {error:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the deadline must fire promptly"
    );

    let _ = std::fs::remove_file(&script);
}

#[test]
fn cancelled_run_kills_and_reaps_the_child() {
    let pid_file = std::env::temp_dir().join(format!(
        "subtitle-rust-ocr-cancel-e2e-{}.pid",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&pid_file);
    let script = fake_tool(
        "cancel",
        &format!("echo $$ > {}\nexec sleep 30\n", pid_file.display()),
    );
    let provider = TesseractOcr::new(&script);
    let cancel = core::Cancel::new();
    let worker = cancel.clone();

    let run = std::thread::spawn(move || {
        test_support::retry_while_text_busy(
            || provider.ocr_bytes(b"tiny image bytes", Some("eng"), Some(&worker)),
            is_text_busy,
        )
    });

    for _ in 0..500 {
        if pid_file.is_file() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    cancel.cancel();

    let error = run
        .join()
        .expect("the run returns")
        .expect_err("the cancelled run answers");
    assert!(matches!(error, Error::Cancelled), "{error:?}");

    let pid = read_pid_bounded(&pid_file)
        .expect("the child recorded its pid")
        .trim()
        .to_string();
    let alive = std::process::Command::new("kill")
        .arg("-0")
        .arg(&pid)
        .status()
        .is_ok_and(|status| status.success());
    let _ = std::fs::remove_file(&pid_file);
    let _ = std::fs::remove_file(&script);
    assert!(!alive, "the child {pid} is still running");
}

#[test]
fn malformed_input_and_missing_files_are_typed_without_spawning() {
    let provider = TesseractOcr::new("/nonexistent/subtitlerust/tesseract");

    let empty = provider
        .ocr_bytes(b"", Some("eng"), None)
        .expect_err("an empty image must fail before any spawn");
    assert!(matches!(empty, Error::Image(_)), "{empty:?}");

    let missing = provider
        .ocr_file(
            Path::new("/nonexistent/subtitlerust/image.png"),
            Some("eng"),
            None,
        )
        .expect_err("a missing file must fail before any spawn");
    assert!(matches!(missing, Error::Image(_)), "{missing:?}");

    let injected = provider
        .ocr_file(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ocr_sample.png"),
            Some("eng;rm -rf /"),
            None,
        )
        .expect_err("an invalid language must fail before any spawn");
    assert!(
        matches!(injected, Error::UnsupportedLanguage(_)),
        "{injected:?}"
    );
}
