//! Adapter that runs the locally installed Tesseract command-line tool.
//!
//! The image is fed through stdin and the TSV document is read from stdout, so
//! the adapter creates no temporary files. Every process has a wall-clock
//! deadline; on expiry the child is killed and reaped before the error returns.
//!
//! # Limits
//! - One image may hold at most [`MAX_IMAGE_BYTES`] (64 MiB).
//! - TSV output may hold at most [`MAX_TSV_BYTES`] (16 MiB).
//! - At most [`MAX_STDERR_BYTES`] (8 KiB) of stderr is kept and sanitised.
//! - A normal OCR run times out after [`DEFAULT_TIMEOUT`] (120 seconds); the
//!   `--version` and `--list-langs` probes time out after 10 seconds.
//! - Only TSV output is parsed. Text, hOCR, ALTO and page-image formats are not
//!   requested.
//! - Language arguments are accepted as `[A-Za-z0-9_]+` segments joined by
//!   `+` (for example `eng`, `ara`, `eng+ara`) and must correspond to
//!   traineddata installed where the local Tesseract finds it.
//! - Input formats are whatever the installed Tesseract and Leptonica builds
//!   support; this adapter does not decode images itself.
//!
//! Video frame extraction, keyframes and subtitle timing are a separate
//! pipeline; this module only turns one image into line-level regions.

use crate::OcrResult;
use crate::ocr_error::Error;
use crate::tsv::parse_tsv;
use core::Cancel;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variable that overrides the Tesseract executable path.
pub const TESSERACT_ENV: &str = "SUBTITLE_RUST_TESSERACT";

/// Largest image accepted from disk or memory (64 MiB).
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;

/// Largest TSV document accepted from Tesseract (16 MiB).
pub const MAX_TSV_BYTES: usize = 16 * 1024 * 1024;

/// Largest stderr excerpt kept in an error message (8 KiB).
pub const MAX_STDERR_BYTES: usize = 8 * 1024;

/// Default wall-clock limit for one OCR run.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for `--version` and `--list-langs` probes.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest version output accepted from a probe.
const MAX_VERSION_BYTES: usize = 16 * 1024;
/// Largest language listing accepted from a probe.
const MAX_LANGUAGE_LIST_BYTES: usize = 1024 * 1024;
/// Characters kept from a version line.
const MAX_VERSION_CHARS: usize = 200;
/// Characters kept from sanitised stderr.
const MAX_STDERR_CHARS: usize = 2_000;
/// Longest accepted language argument.
const MAX_LANGUAGE_CHARS: usize = 64;
/// How often the parent checks whether the child has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Tesseract's page segmentation mode: one uniform block of text.
const PAGE_SEGMENTATION_MODE: &str = "6";

/// OCR provider backed by the Tesseract executable.
///
/// Use [`TesseractOcr::discover`] to resolve `SUBTITLE_RUST_TESSERACT` or the
/// `PATH`, or [`TesseractOcr::new`] when the caller already has an explicit
/// binary path (useful in tests and for packaged installs).
#[derive(Clone, Debug)]
pub struct TesseractOcr {
    binary: PathBuf,
    language: String,
    timeout: Duration,
}

impl TesseractOcr {
    /// Build a provider around an explicit executable path or command name.
    ///
    /// The default language is `eng` and the default timeout is
    /// [`DEFAULT_TIMEOUT`]. The binary is not executed until an operation runs.
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            language: "eng".to_string(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Resolve the executable from [`TESSERACT_ENV`], then from `PATH`.
    ///
    /// A set but unusable [`TESSERACT_ENV`] is reported instead of silently
    /// falling back to `PATH`.
    pub fn discover() -> Result<Self, Error> {
        Ok(Self::new(locate_binary()?))
    }

    /// The executable this provider invokes.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// The language used when [`TesseractOcr::ocr_file`] receives `None`.
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Replace the default language, validating it before it becomes an
    /// argument.
    pub fn set_language(&mut self, language: &str) -> Result<(), Error> {
        validate_language(language)?;
        self.language = language.to_string();
        Ok(())
    }

    /// Builder form of [`TesseractOcr::set_language`].
    pub fn with_language(mut self, language: &str) -> Result<Self, Error> {
        self.set_language(language)?;
        Ok(self)
    }

    /// Replace the wall-clock limit for a single OCR run.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Run `tesseract --version` without an image.
    ///
    /// Returns the first non-empty version line, for example
    /// `tesseract 5.5.4`.
    pub fn version(&self) -> Result<String, Error> {
        let output = self.run(&["--version"], None, MAX_VERSION_BYTES, PROBE_TIMEOUT, None)?;
        if !output.status.success() {
            return Err(self.command_failure(
                "--version",
                &output.status,
                &output.stderr,
                output.stderr_truncated,
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stdout
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .or_else(|| stderr.lines().map(str::trim).find(|line| !line.is_empty()))
            .unwrap_or("tesseract (no version output)");
        Ok(truncate_chars(line, MAX_VERSION_CHARS))
    }

    /// Check that the configured binary answers `--version`.
    ///
    /// No image is needed. The probe has a bounded 10 second wait.
    pub fn is_available(&self) -> bool {
        self.version().is_ok()
    }

    /// List the traineddata languages the local Tesseract can load.
    ///
    /// Runs `tesseract --list-langs`; no image is needed. The list may be empty
    /// when the binary is present but no traineddata is installed.
    pub fn installed_languages(&self) -> Result<Vec<String>, Error> {
        let output = self.run(
            &["--list-langs"],
            None,
            MAX_LANGUAGE_LIST_BYTES,
            PROBE_TIMEOUT,
            None,
        )?;
        if !output.status.success() {
            return Err(self.command_failure(
                "--list-langs",
                &output.status,
                &output.stderr,
                output.stderr_truncated,
            ));
        }

        let mut languages = Vec::new();
        for chunk in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(chunk);
            for line in text.lines() {
                let candidate = line.trim();
                if candidate.is_empty() || candidate.starts_with("List of available languages") {
                    continue;
                }
                if valid_language_syntax(candidate) {
                    languages.push(candidate.to_string());
                }
            }
        }
        languages.sort_unstable();
        languages.dedup();
        Ok(languages)
    }

    /// Check whether the configured language argument is installed and loadable.
    ///
    /// A single code (`eng`, `ara`) is installed when that traineddata is
    /// listed. A `+`-joined argument (`eng+ara`) is installed only when every
    /// segment is listed, which matches what [`TesseractOcr::ocr_bytes`]
    /// accepts on the command line; comparing the whole joined argument
    /// against single installed codes would always answer false.
    pub fn has_language(&self, language: &str) -> Result<bool, Error> {
        validate_language(language)?;
        Ok(language_is_installed(
            language,
            &self.installed_languages()?,
        ))
    }

    /// OCR an image file.
    ///
    /// `language` is an optional Tesseract language argument; `None` uses the
    /// provider's default. The file is read through a 64 MiB cap and then sent
    /// to Tesseract over stdin.
    pub fn ocr_file(
        &self,
        image_path: &Path,
        language: Option<&str>,
        cancel: Option<&Cancel>,
    ) -> Result<OcrResult, Error> {
        let image = read_image(image_path)?;
        self.ocr_bytes(&image, language, cancel)
    }

    /// OCR in-memory image bytes.
    ///
    /// The bytes must be in a format the installed Tesseract/Leptonica reads.
    /// `language` is validated before it reaches the command line.
    pub fn ocr_bytes(
        &self,
        image: &[u8],
        language: Option<&str>,
        cancel: Option<&Cancel>,
    ) -> Result<OcrResult, Error> {
        if image.is_empty() {
            return Err(Error::Image("image data is empty".to_string()));
        }
        if image.len() > MAX_IMAGE_BYTES {
            return Err(Error::Image(format!(
                "image data is {} bytes, above the {MAX_IMAGE_BYTES} byte limit",
                image.len()
            )));
        }

        let language = language.unwrap_or(self.language.as_str());
        validate_language(language)?;

        // `-` as input and output base keeps the bytes in memory: `tsv` is the
        // config that selects the row-oriented output parsed below.
        let output = self.run(
            &[
                "-",
                "-",
                "-l",
                language,
                "--psm",
                PAGE_SEGMENTATION_MODE,
                "tsv",
            ],
            Some(image),
            MAX_TSV_BYTES,
            self.timeout,
            cancel,
        )?;
        if !output.status.success() {
            return Err(self.command_failure(
                "OCR",
                &output.status,
                &output.stderr,
                output.stderr_truncated,
            ));
        }

        Ok(parse_tsv(&output.stdout))
    }

    /// Start the child, stream stdin/stdout/stderr concurrently, and enforce
    /// the wall-clock deadline.
    ///
    /// With a `cancel` flag the wait polls it: a run whose owner set the flag
    /// is killed and reaped and answers [`Error::Cancelled`] instead of
    /// finishing on its own.
    fn run(
        &self,
        args: &[&str],
        stdin_data: Option<&[u8]>,
        stdout_limit: usize,
        timeout: Duration,
        cancel: Option<&Cancel>,
    ) -> Result<ProcessOutput, Error> {
        let mut command = Command::new(&self.binary);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            // Lead a private process group so [`terminate`] can signal the
            // child together with any helper it spawned: a helper that keeps
            // the inherited stdout/stderr write ends open would otherwise
            // block the reader threads past the deadline.
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| self.spawn_error(&error))?;

        let Some(stdout_pipe) = child.stdout.take() else {
            terminate(&mut child);
            return Err(Error::Ocr(
                "Tesseract stdout was not piped for reading".to_string(),
            ));
        };
        let Some(stderr_pipe) = child.stderr.take() else {
            terminate(&mut child);
            return Err(Error::Ocr(
                "Tesseract stderr was not piped for reading".to_string(),
            ));
        };
        let stdin_pipe = child.stdin.take();
        let overflow = Arc::new(AtomicBool::new(false));

        thread::scope(|scope| -> Result<ProcessOutput, Error> {
            let writer = if let Some(data) = stdin_data {
                let Some(mut pipe) = stdin_pipe else {
                    terminate(&mut child);
                    return Err(Error::Ocr(
                        "Tesseract stdin was not piped for writing".to_string(),
                    ));
                };
                Some(scope.spawn(move || -> io::Result<()> {
                    pipe.write_all(data)?;
                    pipe.flush()
                }))
            } else {
                // Close the empty stdin pipe so a probe does not wait on it.
                drop(stdin_pipe);
                None
            };

            let overflow_reader = Arc::clone(&overflow);
            let stdout_reader = scope.spawn(move || {
                let result = read_capped(stdout_pipe, stdout_limit);
                if matches!(&result, Ok(capped) if capped.exceeded) {
                    overflow_reader.store(true, Ordering::Relaxed);
                }
                result
            });
            let stderr_reader = scope.spawn(move || read_drained(stderr_pipe, MAX_STDERR_BYTES));

            let status = wait_with_timeout(&mut child, timeout, &overflow, stdout_limit, cancel)?;

            let write_error = match writer {
                Some(handle) => match handle.join() {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(error),
                    Err(_) => Some(io::Error::other("Tesseract stdin writer panicked")),
                },
                None => None,
            };
            let stdout = stdout_reader
                .join()
                .map_err(|_| Error::Ocr("Tesseract stdout reader panicked".to_string()))?
                .map_err(|error| Error::Ocr(format!("failed to read Tesseract stdout: {error}")))?;
            let (stderr, stderr_truncated) = stderr_reader
                .join()
                .map_err(|_| Error::Ocr("Tesseract stderr reader panicked".to_string()))?
                .map_err(|error| Error::Ocr(format!("failed to read Tesseract stderr: {error}")))?;

            // The reader may have crossed the limit just after the child exited,
            // so check the collected bytes as well as the live flag.
            if stdout.exceeded {
                return Err(Error::OutputTooLarge {
                    limit: stdout_limit,
                });
            }
            if let Some(error) = write_error {
                return Err(Error::Ocr(format!(
                    "failed to send image data to Tesseract: {error}"
                )));
            }

            Ok(ProcessOutput {
                status,
                stdout: stdout.data,
                stderr,
                stderr_truncated,
            })
        })
    }

    /// Build the typed error for a failed spawn.
    fn spawn_error(&self, error: &io::Error) -> Error {
        match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => Error::EngineUnavailable(
                format!("{} could not be started: {error}", self.binary.display()),
            ),
            _ => Error::Ocr(format!(
                "failed to start {}: {error}",
                self.binary.display()
            )),
        }
    }

    /// Build a sanitised error for a non-zero exit status.
    fn command_failure(
        &self,
        operation: &str,
        status: &ExitStatus,
        stderr: &[u8],
        stderr_truncated: bool,
    ) -> Error {
        let mut detail = sanitize_stderr(stderr);
        if detail.is_empty() {
            detail = "no stderr output".to_string();
        }
        if stderr_truncated {
            detail.push_str(" ...");
        }
        Error::Ocr(format!(
            "{} {operation} failed ({status}): {detail}",
            self.binary.display()
        ))
    }
}

impl Default for TesseractOcr {
    fn default() -> Self {
        Self::new("tesseract")
    }
}

/// Outcome of a bounded child process.
struct ProcessOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stderr_truncated: bool,
}

/// Bytes read from a pipe, and whether the cap was crossed.
struct CappedBytes {
    data: Vec<u8>,
    exceeded: bool,
}

/// Resolve the executable from the environment or `PATH`.
fn locate_binary() -> Result<PathBuf, Error> {
    if let Some(value) = std::env::var_os(TESSERACT_ENV)
        && !value.is_empty()
    {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(Error::EngineUnavailable(format!(
            "{} from {TESSERACT_ENV} is not a file",
            path.display()
        )));
    }

    let path_value = std::env::var_os("PATH").unwrap_or_default();
    let names: &[&str] = if cfg!(windows) {
        &["tesseract.exe", "tesseract"]
    } else {
        &["tesseract"]
    };
    for directory in std::env::split_paths(&path_value) {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    Err(Error::EngineUnavailable(format!(
        "tesseract was not found on PATH; install it or set {TESSERACT_ENV} to the executable"
    )))
}

/// Validate a Tesseract language argument before it is passed to the CLI.
///
/// Each `+`-separated segment must be non-empty ASCII letters, digits or
/// underscores. This rejects whitespace, quotes, semicolons, leading dashes and
/// every other shell/argument-injection shape.
fn validate_language(language: &str) -> Result<(), Error> {
    if valid_language_syntax(language) {
        Ok(())
    } else {
        Err(Error::UnsupportedLanguage(truncate_chars(
            language,
            MAX_LANGUAGE_CHARS,
        )))
    }
}

fn valid_language_syntax(language: &str) -> bool {
    if language.is_empty() || language.len() > MAX_LANGUAGE_CHARS {
        return false;
    }
    language.split('+').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// Whether every `+`-separated segment of `language` is listed in `installed`.
///
/// Split purely on the argument shape so the rule is unit-testable without a
/// Tesseract binary; the caller validates the syntax first.
fn language_is_installed(language: &str, installed: &[String]) -> bool {
    language.split('+').all(|segment| {
        installed
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(segment))
    })
}

/// Read an image through the size cap.
fn read_image(path: &Path) -> Result<Vec<u8>, Error> {
    let file =
        File::open(path).map_err(|error| Error::Image(format!("{}: {error}", path.display())))?;
    let metadata = file
        .metadata()
        .map_err(|error| Error::Image(format!("{}: {error}", path.display())))?;
    if !metadata.is_file() {
        return Err(Error::Image(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    let length = metadata.len();
    if length > MAX_IMAGE_BYTES as u64 {
        return Err(Error::Image(format!(
            "{} is {length} bytes, above the {MAX_IMAGE_BYTES} byte limit",
            path.display()
        )));
    }

    let capped = read_capped(file, MAX_IMAGE_BYTES)
        .map_err(|error| Error::Image(format!("failed to read {}: {error}", path.display())))?;
    if capped.exceeded {
        return Err(Error::Image(format!(
            "{} grew above the {MAX_IMAGE_BYTES} byte limit while reading",
            path.display()
        )));
    }
    if capped.data.is_empty() {
        return Err(Error::Image(format!("{} is empty", path.display())));
    }
    Ok(capped.data)
}

/// Read up to `limit` bytes and report whether the stream continued past it.
///
/// Stops reading once the cap is crossed; the caller kills the child so a
/// producer cannot be left blocked on a full pipe.
fn read_capped(mut reader: impl Read, limit: usize) -> io::Result<CappedBytes> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(CappedBytes {
                data,
                exceeded: false,
            });
        }
        if data.len().saturating_add(read) > limit {
            let room = limit.saturating_sub(data.len());
            if let Some(prefix) = buffer.get(..room) {
                data.extend_from_slice(prefix);
            }
            return Ok(CappedBytes {
                data,
                exceeded: true,
            });
        }
        data.extend_from_slice(&buffer[..read]);
    }
}

/// Drain a stream, keeping at most `limit` bytes and reporting truncation.
fn read_drained(mut reader: impl Read, limit: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut data = Vec::new();
    let mut truncated = false;
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok((data, truncated));
        }
        let room = limit.saturating_sub(data.len());
        if read > room {
            if let Some(prefix) = buffer.get(..room) {
                data.extend_from_slice(prefix);
            }
            truncated = true;
        } else if let Some(bytes) = buffer.get(..read) {
            data.extend_from_slice(bytes);
        }
    }
}

/// Wait for the child, killing and reaping it on timeout, output overflow or
/// cancellation.
fn wait_with_timeout(
    child: &mut Child,
    timeout: Duration,
    overflow: &AtomicBool,
    output_limit: usize,
    cancel: Option<&Cancel>,
) -> Result<ExitStatus, Error> {
    let started = Instant::now();
    loop {
        if overflow.load(Ordering::Relaxed) {
            terminate(child);
            return Err(Error::OutputTooLarge {
                limit: output_limit,
            });
        }
        if cancel.is_some_and(Cancel::is_cancelled) {
            terminate(child);
            return Err(Error::Cancelled);
        }

        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => {
                terminate(child);
                return Err(Error::Ocr(format!(
                    "failed while waiting for Tesseract: {error}"
                )));
            }
        }

        let elapsed = started.elapsed();
        if elapsed >= timeout {
            terminate(child);
            return Err(Error::Timeout(timeout));
        }
        thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(elapsed)));
    }
}

/// Kill and reap a child that will not be awaited normally.
///
/// On Unix the whole process group is signalled first: a child that spawned
/// helpers leaves them holding the inherited stdout/stderr pipes, and the
/// reader threads would keep the run blocked past the deadline until those
/// helpers exit on their own. The child leads its group by construction
/// (see `run`), so signalling the group also kills the child itself; the
/// direct kill below stays as the fallback for a missing `kill` command and
/// for non-Unix platforms.
fn terminate(child: &mut Child) {
    #[cfg(unix)]
    kill_process_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// Signal an entire process group, ignoring failures.
///
/// The standard library has no signal API and the workspace adds no `libc`
/// dependency, so the group signal goes through the `kill` command. A failed
/// spawn or signal is harmless here: [`terminate`] kills and reaps the direct
/// child afterwards regardless.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Collapse control characters and whitespace in stderr and cap its length.
fn sanitize_stderr(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut cleaned = String::new();
    let mut pending_space = false;
    for character in text.chars() {
        if character.is_whitespace() || character.is_control() {
            if !cleaned.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                cleaned.push(' ');
                pending_space = false;
            }
            cleaned.push(character);
        }
    }
    truncate_chars(cleaned.trim(), MAX_STDERR_CHARS)
}

/// Keep at most `limit` characters and mark the cut.
fn truncate_chars(text: &str, limit: usize) -> String {
    let mut truncated: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        truncated.push_str("...");
    }
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ocr_sample.png")
    }

    #[test]
    fn language_codes_are_validated_before_becoming_arguments() {
        for language in ["eng", "ara", "eng+ara", "chi_sim", "osd", "eng2"] {
            let provider = TesseractOcr::new("tesseract")
                .with_language(language)
                .expect("valid language should be accepted");
            assert_eq!(provider.language(), language);
        }
    }

    #[test]
    fn invalid_language_codes_are_rejected() {
        for language in [
            "", " ", "-l", "--psm", "eng ara", "eng;rm", "eng++ara", "+eng", "eng+", "eng\n", "é",
            "eng/ara", "eng\\ara",
        ] {
            let error = TesseractOcr::new("tesseract")
                .with_language(language)
                .expect_err("invalid language must be rejected");
            assert!(
                matches!(error, Error::UnsupportedLanguage(_)),
                "unexpected error for {language:?}: {error:?}"
            );
        }
    }

    #[test]
    fn invalid_language_is_rejected_before_spawning_the_binary() {
        let provider = TesseractOcr::new("/nonexistent/subtitlerust/tesseract");
        let error = provider
            .ocr_bytes(b"not an image", Some("eng --psm 1"), None)
            .expect_err("invalid language must win over process spawn");
        assert!(matches!(error, Error::UnsupportedLanguage(_)));
    }

    #[test]
    fn missing_binary_is_a_typed_error() {
        let provider = TesseractOcr::new("/nonexistent/subtitlerust/tesseract");
        assert!(!provider.is_available());

        let error = provider
            .ocr_file(&fixture_path(), Some("eng"), None)
            .expect_err("missing binary must fail");
        assert!(
            matches!(error, Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn has_language_reports_a_missing_binary_as_unavailable() {
        let provider = TesseractOcr::new("/nonexistent/subtitlerust/tesseract");
        let error = provider
            .has_language("eng+ara")
            .expect_err("the language probe needs the binary");
        assert!(
            matches!(error, Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn combined_language_arguments_need_every_segment_installed() {
        let installed: Vec<String> = ["eng", "ara", "osd"]
            .iter()
            .map(|code| code.to_string())
            .collect();

        assert!(language_is_installed("ara", &installed));
        assert!(language_is_installed("eng+ara", &installed));
        assert!(language_is_installed("ara+eng", &installed));
        assert!(!language_is_installed("eng+ara+chi_sim", &installed));
        assert!(!language_is_installed("chi_sim", &installed));
        assert!(!language_is_installed("eng+chi_sim", &installed));
        assert!(!language_is_installed("eng", &[]));
    }

    #[test]
    fn installed_language_matching_ignores_case() {
        let installed = vec!["ARA".to_string()];
        assert!(language_is_installed("ara", &installed));
        assert!(language_is_installed(
            "eng+ara",
            &["eng".to_string(), "ara".to_string()]
        ));
    }

    #[test]
    fn stderr_is_sanitised_and_capped() {
        let mut bytes = vec![b'A'; MAX_STDERR_BYTES];
        bytes.extend_from_slice(b"\n\x07  tail");
        let cleaned = sanitize_stderr(&bytes);
        assert!(cleaned.len() <= MAX_STDERR_CHARS + 3);
        assert!(!cleaned.contains('\x07'));
        assert!(!cleaned.contains('\n'));

        let long = "x".repeat(MAX_STDERR_CHARS + 50);
        let capped = sanitize_stderr(long.as_bytes());
        assert!(capped.ends_with("..."));
        assert_eq!(capped.chars().count(), MAX_STDERR_CHARS + 3);
    }

    #[test]
    fn capped_reader_stops_at_the_limit() {
        let data = vec![b'x'; 32];
        let capped = read_capped(data.as_slice(), 16).expect("in-memory read");
        assert!(capped.exceeded);
        assert_eq!(capped.data.len(), 16);
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_and_reaps_a_slow_child() {
        let mut child = Command::new("sh")
            .args(["-c", "sleep 5"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn a bounded sleep");
        let overflow = AtomicBool::new(false);
        let started = Instant::now();

        let error = wait_with_timeout(&mut child, Duration::from_millis(50), &overflow, 16, None)
            .expect_err("the child must time out");
        assert!(matches!(error, Error::Timeout(_)));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    /// Read the pid a child recorded, bounded like every other read: a pid is
    /// under 64 bytes, so one fill is the whole answer.
    #[cfg(unix)]
    fn read_pid(path: &Path) -> String {
        use std::io::Read as _;
        let mut file = std::fs::File::open(path).expect("the child recorded its pid");
        let mut buffer = [0u8; 64];
        let read = file.read(&mut buffer).expect("the pid file reads");
        String::from_utf8_lossy(&buffer[..read]).trim().to_string()
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_kills_and_reaps_a_running_child() {
        // No tempfile dependency here: the pid lands in the process's own
        // temporary directory, named for this test.
        let pid_file = std::env::temp_dir().join(format!(
            "subtitle-rust-ocr-cancel-{}.pid",
            std::process::id()
        ));
        let mut child = Command::new("sh")
            .args([
                "-c",
                &format!("echo $$ > {}; exec sleep 30", pid_file.display()),
                "sh",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn a bounded sleep");

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let started = Instant::now();
        let wait = std::thread::spawn(move || {
            let overflow = AtomicBool::new(false);
            wait_with_timeout(
                &mut child,
                Duration::from_secs(60),
                &overflow,
                16,
                Some(&worker),
            )
        });

        for _ in 0..500 {
            if pid_file.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        cancel.cancel();

        let error = wait
            .join()
            .expect("the wait returns")
            .expect_err("the cancelled wait answers");
        assert!(matches!(error, Error::Cancelled), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(3));
        let pid = read_pid(&pid_file);
        let alive = Command::new("kill")
            .arg("-0")
            .arg(&pid)
            .status()
            .is_ok_and(|status| status.success());
        let _ = std::fs::remove_file(&pid_file);
        assert!(!alive, "the child {pid} is still running");
    }
}
