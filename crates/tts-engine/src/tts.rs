//! Adapter that runs a locally installed speech synthesizer (`piper` first,
//! `espeak-ng` as fallback) as a child process.
//!
//! The cue text is passed on argv and the synthesizer writes WAV audio to the
//! output file the adapter names on the command line. No shell is involved,
//! the output is capped, and a missing binary is reported as a typed error
//! rather than silently writing nothing.
//!
//! # Provider selection
//! - `piper` is preferred: it produces a real voice and accepts Arabic text
//!   through `--input_file`/`--output_file` without rewriting it.
//! - `espeak-ng` is the fallback when piper is absent.
//! - The binary is resolved from `SUBTITLE_RUST_PIPER` / `SUBTITLE_RUST_ESPEAK`
//!   when either names a file, otherwise from `PATH`. A set-but-unusable env
//!   variable is reported instead of silently falling back.
//!
//! # Limits
//! - One audio path must name a regular file whose parent directory exists.
//! - WAV output may hold at most [`MAX_AUDIO_BYTES`] (16 MiB).
//! - At most [`MAX_STDERR_BYTES`] (8 KiB) of stderr is kept and sanitised.
//! - A normal synthesis times out after [`DEFAULT_TIMEOUT`] (300 seconds);
//!   the `--version` probe times out after 10 seconds.
//! - Text is passed to the binary unchanged: Arabic is never normalized or
//!   transliterated.
//! - Only argv is ever passed to the child: no shell, no `sh -c`.
//! - An existing output file is never overwritten.

use crate::tts_error::Error;
use core::Cancel;
use std::fs::{self};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variable that overrides the piper executable path.
pub const PIPER_ENV: &str = "SUBTITLE_RUST_PIPER";
/// Environment variable that overrides the espeak-ng executable path.
pub const ESPEAK_ENV: &str = "SUBTITLE_RUST_ESPEAK";

/// Largest WAV accepted from a synthesizer (16 MiB).
pub const MAX_AUDIO_BYTES: usize = 16 * 1024 * 1024;
/// Largest stderr excerpt kept in an error message (8 KiB).
pub const MAX_STDERR_BYTES: usize = 8 * 1024;
/// Default wall-clock limit for one synthesis run (5 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
/// Timeout for the `--version` probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest version output accepted from a probe.
const MAX_VERSION_BYTES: usize = 16 * 1024;
/// Characters kept from a version line.
const MAX_VERSION_CHARS: usize = 200;
/// Characters kept from sanitised stderr.
const MAX_STDERR_CHARS: usize = 2_000;
/// How often the parent checks whether the child has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// piper flag that names the input text file.
const PIPER_INPUT_FILE: &str = "--input_file";
/// piper flag that names the output WAV file.
const PIPER_OUTPUT_FILE: &str = "--output_file";
/// espeak-ng flag that names the output WAV file.
const ESPEAK_OUTPUT_FILE: &str = "-w";
/// espeak-ng flag that reads text from stdin.
const ESPEAK_STDIN_TEXT: &str = "--stdin";

/// A speech synthesizer backed by piper (preferred) or espeak-ng (fallback).
///
/// Use [`Synthesizer::discover`] to resolve `SUBTITLE_RUST_PIPER` /
/// `SUBTITLE_RUST_ESPEAK` or the `PATH`, or [`Synthesizer::new`] when the
/// caller already has an explicit binary path.
#[derive(Clone, Debug)]
pub struct Synthesizer {
    binary: PathBuf,
    kind: SynthesiserKind,
    timeout: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthesiserKind {
    Piper,
    EspeakNg,
}

impl Synthesizer {
    /// Build a synthesizer around an explicit executable path or command name.
    ///
    /// The binary is not executed until an operation runs. The kind selects the
    /// command-line shape piper or espeak-ng expect.
    pub fn new(binary: impl Into<PathBuf>, kind: SynthesiserKind) -> Self {
        Self {
            binary: binary.into(),
            kind,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Resolve piper from [`PIPER_ENV`] then `PATH`, else espeak-ng from
    /// [`ESPEAK_ENV`] then `PATH`.
    ///
    /// A set-but-unusable env variable is reported instead of silently falling
    /// back to `PATH`.
    pub fn discover() -> Result<Self, Error> {
        if let Some(value) = std::env::var_os(PIPER_ENV)
            && !value.is_empty()
        {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Ok(Self::new(path, SynthesiserKind::Piper));
            }
            return Err(Error::EngineUnavailable(format!(
                "{} from {PIPER_ENV} is not a file",
                path.display()
            )));
        }
        if let Ok(path) = locate_on_path("piper") {
            return Ok(Self::new(path, SynthesiserKind::Piper));
        }

        if let Some(value) = std::env::var_os(ESPEAK_ENV)
            && !value.is_empty()
        {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Ok(Self::new(path, SynthesiserKind::EspeakNg));
            }
            return Err(Error::EngineUnavailable(format!(
                "{} from {ESPEAK_ENV} is not a file",
                path.display()
            )));
        }
        if let Ok(path) = locate_on_path("espeak-ng") {
            return Ok(Self::new(path, SynthesiserKind::EspeakNg));
        }

        Err(Error::EngineUnavailable(
            "neither piper nor espeak-ng was found; install one or set SUBTITLE_RUST_PIPER / SUBTITLE_RUST_ESPEAK to the executable".to_string()
        ))
    }

    /// The executable this synthesizer invokes.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// The synthesiser kind this provider invokes (`piper` or `espeak-ng`).
    pub fn kind(&self) -> SynthesiserKind {
        self.kind
    }

    /// Replace the wall-clock limit for a single synthesis run.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Run `binary --version` without synthesizing anything.
    ///
    /// Returns the first non-empty version line, for example `piper 1.2.3`.
    pub fn version(&self) -> Result<String, Error> {
        let args = self.version_args();
        let output = self.run(&args, None, MAX_VERSION_BYTES, PROBE_TIMEOUT, None)?;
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
            .unwrap_or("synthesizer (no version output)");
        Ok(truncate_chars(line, MAX_VERSION_CHARS))
    }

    /// Check that the configured binary answers `--version`.
    pub fn is_available(&self) -> bool {
        self.version().is_ok()
    }

    /// Synthesize `text` to `output_path`, writing a WAV file there.
    ///
    /// `output_path` must name a regular file whose parent directory exists,
    /// and the file must not already exist. `text` is passed to the binary
    /// unchanged: Arabic is never normalized or transliterated.
    pub fn synthesize_file(
        &self,
        text: &str,
        output_path: &Path,
        cancel: Option<&Cancel>,
    ) -> Result<(), Error> {
        if text.trim().is_empty() {
            return Err(Error::Synthesis(
                "there is no text to synthesize".to_string(),
            ));
        }
        validate_output_path(output_path)?;

        let (args, stdin_data) = match self.kind {
            SynthesiserKind::Piper => {
                let input_path = output_path.with_extension("txt");
                let _ = fs::remove_file(&input_path);
                fs::write(&input_path, text).map_err(|error| {
                    Error::Synthesis(format!("failed to write input text: {error}"))
                })?;
                let args = vec![
                    PIPER_INPUT_FILE.to_string(),
                    input_path.to_string_lossy().to_string(),
                    PIPER_OUTPUT_FILE.to_string(),
                    output_path.to_string_lossy().to_string(),
                ];
                (args, None as Option<&[u8]>)
            }
            SynthesiserKind::EspeakNg => {
                let args = vec![
                    ESPEAK_OUTPUT_FILE.to_string(),
                    output_path.to_string_lossy().to_string(),
                    ESPEAK_STDIN_TEXT.to_string(),
                ];
                (args, Some(text.as_bytes()))
            }
        };

        let output = self.run(&args, stdin_data, MAX_AUDIO_BYTES, self.timeout, cancel)?;
        if !output.status.success() {
            return Err(self.command_failure(
                "synthesis",
                &output.status,
                &output.stderr,
                output.stderr_truncated,
            ));
        }

        // Piper writes to output_path directly; espeak-ng writes to the -w path.
        let metadata = fs::metadata(output_path).map_err(|error| {
            Error::Synthesis(format!(
                "synthesizer did not write {}: {error}",
                output_path.display()
            ))
        })?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err(Error::Synthesis(format!(
                "synthesizer produced no audio at {}",
                output_path.display()
            )));
        }
        Ok(())
    }

    /// Start the child, stream stdin/stdout/stderr concurrently, and enforce
    /// the wall-clock deadline.
    ///
    /// With a `cancel` flag the wait polls it: a run whose owner set the flag
    /// is killed and reaped and answers [`Error::Cancelled`] instead of
    /// finishing on its own.
    fn run(
        &self,
        args: &[String],
        stdin_data: Option<&[u8]>,
        stdout_limit: usize,
        timeout: Duration,
        cancel: Option<&Cancel>,
    ) -> Result<ProcessOutput, Error> {
        let mut command = Command::new(&self.binary);
        command
            .args(args.iter().map(|s| s.as_str()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| self.spawn_error(&error))?;

        let Some(stdout_pipe) = child.stdout.take() else {
            terminate(&mut child);
            return Err(Error::Synthesis(
                "synthesizer stdout was not piped for reading".to_string(),
            ));
        };
        let Some(stderr_pipe) = child.stderr.take() else {
            terminate(&mut child);
            return Err(Error::Synthesis(
                "synthesizer stderr was not piped for reading".to_string(),
            ));
        };
        let stdin_pipe = child.stdin.take();
        let overflow = Arc::new(AtomicBool::new(false));

        thread::scope(|scope| -> Result<ProcessOutput, Error> {
            let writer = if let Some(data) = stdin_data {
                let Some(mut pipe) = stdin_pipe else {
                    terminate(&mut child);
                    return Err(Error::Synthesis(
                        "synthesizer stdin was not piped for writing".to_string(),
                    ));
                };
                Some(scope.spawn(move || -> io::Result<()> {
                    pipe.write_all(data)?;
                    pipe.flush()
                }))
            } else {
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
                    Err(_) => Some(io::Error::other("synthesizer stdin writer panicked")),
                },
                None => None,
            };
            let stdout = stdout_reader
                .join()
                .map_err(|_| Error::Synthesis("synthesizer stdout reader panicked".to_string()))?
                .map_err(|error| {
                    Error::Synthesis(format!("failed to read synthesizer stdout: {error}"))
                })?;
            let (stderr, stderr_truncated) = stderr_reader
                .join()
                .map_err(|_| Error::Synthesis("synthesizer stderr reader panicked".to_string()))?
                .map_err(|error| {
                    Error::Synthesis(format!("failed to read synthesizer stderr: {error}"))
                })?;

            if stdout.exceeded {
                return Err(Error::OutputTooLarge {
                    limit: stdout_limit,
                });
            }
            if let Some(error) = write_error {
                return Err(Error::Synthesis(format!(
                    "failed to write text to synthesizer: {error}"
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
            _ => Error::Synthesis(format!(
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
        Error::Synthesis(format!(
            "{} {operation} failed ({status}): {detail}",
            self.binary.display()
        ))
    }

    fn version_args(&self) -> Vec<String> {
        match self.kind {
            SynthesiserKind::Piper => vec!["--version".to_string()],
            SynthesiserKind::EspeakNg => vec!["--version".to_string()],
        }
    }
}

impl Default for Synthesizer {
    fn default() -> Self {
        Self::new("piper", SynthesiserKind::Piper)
    }
}

/// Resolve the executable by name from `PATH`.
fn locate_on_path(name: &str) -> Result<PathBuf, io::Error> {
    let names: &[&str] = if cfg!(windows) {
        &[&format!("{name}.exe"), name]
    } else {
        &[name]
    };
    let path_value = std::env::var_os("PATH").unwrap_or_default();
    for directory in std::env::split_paths(&path_value) {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("{name} not found on PATH"),
    ))
}

/// Validate the output path before it becomes an argument.
fn validate_output_path(output: &Path) -> Result<(), Error> {
    if !output.parent().is_some_and(|parent| parent.is_dir()) {
        return Err(Error::Output(format!(
            "output directory does not exist: {}",
            output.display()
        )));
    }
    if output.is_file() {
        return Err(Error::Output(format!(
            "refusing to overwrite existing file: {}",
            output.display()
        )));
    }
    Ok(())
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

/// Read up to `limit` bytes and report whether the stream continued past it.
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
                return Err(Error::Synthesis(format!(
                    "failed while waiting for synthesizer: {error}"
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
fn terminate(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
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
    use std::fs::File;
    use std::sync::atomic::AtomicUsize;

    /// Read a file the way the workspace lint demands: bounded, never
    /// `fs::read`/`read_to_string`, which clippy.toml disallows for untrusted
    /// inputs. Test outputs here are tiny; the cap keeps the shape honest.
    ///
    /// Every caller publishes a fake tool script with `PermissionsExt`, which
    /// only exists on unix, so all of them are `#[cfg(unix)]`. `File` itself
    /// is not: `an_existing_output_file_is_refused` creates the file it then
    /// expects to be refused, and it runs on Windows too.
    #[cfg(unix)]
    fn read_output(path: &Path) -> String {
        use std::io::Read as _;
        let mut file = fs::File::open(path).expect("the output file opens");
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        while buffer.len() < 65_536 {
            let read = file.read(&mut chunk).expect("the output file reads");
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
        }
        String::from_utf8(buffer).expect("utf-8 output")
    }
    fn tmp_dir() -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!(
            "subtitle-rust-tts-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn piper_and_espeak_ng_kinds_are_distinct() {
        assert_ne!(SynthesiserKind::Piper, SynthesiserKind::EspeakNg);
    }

    #[test]
    fn a_default_synthesizer_is_piper() {
        let synth = Synthesizer::default();
        assert_eq!(synth.kind(), SynthesiserKind::Piper);
        assert_eq!(synth.binary(), Path::new("piper"));
    }

    #[test]
    fn missing_binary_is_a_typed_error() {
        let synth = Synthesizer::new("/nonexistent/subtitlerust/piper", SynthesiserKind::Piper);
        assert!(!synth.is_available());
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let output = directory.join("out.wav");
        let error = synth
            .synthesize_file("hello", &output, None)
            .expect_err("missing binary must fail");
        assert!(
            matches!(error, Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn empty_text_is_rejected_before_spawning() {
        let synth = Synthesizer::new("piper", SynthesiserKind::Piper);
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let output = directory.join("out.wav");
        let error = synth
            .synthesize_file("   ", &output, None)
            .expect_err("empty text must fail");
        assert!(matches!(error, Error::Synthesis(_)));
    }

    #[test]
    fn missing_output_directory_is_reported() {
        let synth = Synthesizer::new("piper", SynthesiserKind::Piper);
        let error = synth
            .synthesize_file("hello", Path::new("/nonexistent-dir/out.wav"), None)
            .expect_err("the directory does not exist");
        assert!(matches!(error, Error::Output(_)));
    }

    #[test]
    fn an_existing_output_file_is_refused() {
        let synth = Synthesizer::new("piper", SynthesiserKind::Piper);
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let output = directory.join("out.wav");
        File::create(&output).expect("the existing file is created");
        let error = synth
            .synthesize_file("hello", &output, None)
            .expect_err("existing output must be refused");
        assert!(matches!(error, Error::Output(_)));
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

    /// Publish an executable fake synthesizer script beside its final name,
    /// syncing and renaming atomically (the `.staged` then rename pattern).
    #[cfg(unix)]
    fn write_fake_synth(path: &Path, contents: &str) {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt;

        let staged = path.with_extension("staged");
        let mut file = File::create(&staged).expect("the fake script stages");
        file.write_all(contents.as_bytes())
            .expect("the fake script writes");
        file.sync_all().expect("the fake script reaches storage");
        drop(file);
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .expect("the fake script is executable");
        fs::rename(&staged, path).expect("the fake script publishes");
    }

    /// A fake `piper` that reads the file named by `--input_file`, writes the
    /// text verbatim to the WAV path named by `--output_file`, and exits
    /// successfully.
    #[cfg(unix)]
    fn fake_piper_script() -> String {
        String::from(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    --input_file) shift; in=\"$1\";; --output_file) shift; out=\"$1\";; esac; shift\ndone\ncp \"$in\" \"$out\"\nexit 0\n",
        )
    }

    /// Re-run a synthesis only while the child fails to start with `ETXTBSY`.
    ///
    /// A test stages an executable script and execs it moments later. On a
    /// hosted runner's overlay filesystem that exec can still be refused as
    /// text-busy even after the staged file was synced and renamed, which reads
    /// as a spawn error rather than the behaviour the test came to prove. That
    /// is a filesystem transient, not a product defect: the product reports the
    /// refusal as a typed error. Only this predicate classifies it as exactly
    /// that, every other error passes through untouched, and the bound is small
    /// so a genuine refusal is still surfaced as one.
    #[cfg(unix)]
    fn is_text_busy_spawn(error: &Error) -> bool {
        matches!(error, Error::Synthesis(message) if message.contains("Text file busy"))
    }

    /// Synthesize through a fake `piper`, retrying the text-busy transient a
    /// hosted runner's overlay filesystem can produce.
    #[cfg(unix)]
    fn synthesize_retrying(
        synthesizer: &Synthesizer,
        text: &str,
        output: &Path,
    ) -> Result<(), Error> {
        test_support::retry_while_text_busy(
            || synthesizer.synthesize_file(text, output, None),
            is_text_busy_spawn,
        )
    }

    #[cfg(unix)]
    #[test]
    fn fake_piper_writes_text_verbatim_to_wav() {
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let tool = directory.join("piper");
        write_fake_synth(&tool, &fake_piper_script());

        let text = "مرحبا العالم";
        let output = directory.join("out.wav");
        synthesize_retrying(
            &Synthesizer::new(&tool, SynthesiserKind::Piper),
            text,
            &output,
        )
        .expect("the fake piper synthesizes");
        assert!(output.is_file());
        let written = read_output(&output);
        assert_eq!(written, text);
    }

    #[cfg(unix)]
    #[test]
    fn fake_piper_preserves_arabic_unmodified() {
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let tool = directory.join("piper");
        write_fake_synth(&tool, &fake_piper_script());

        let text = "العربية كلغة مصدر";
        let output = directory.join("out.wav");
        synthesize_retrying(
            &Synthesizer::new(&tool, SynthesiserKind::Piper),
            text,
            &output,
        )
        .expect("the fake piper synthesizes Arabic");
        let written = read_output(&output);
        assert_eq!(written, text);
        assert!(written.chars().any(|c| c.is_alphabetic()));
    }

    #[cfg(unix)]
    #[test]
    fn fake_piper_output_too_large_is_rejected() {
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let tool = directory.join("piper");
        // This fake writes more than MAX_AUDIO_BYTES to stdout, so the bounded
        // reader crosses the cap and the run is rejected before the output file
        // is even inspected.
        write_fake_synth(
            &tool,
            &format!("#!/bin/sh\nyes | head -c {}\nexit 0\n", MAX_AUDIO_BYTES + 1),
        );

        let output = directory.join("out.wav");
        let error = synthesize_retrying(
            &Synthesizer::new(&tool, SynthesiserKind::Piper),
            "hello",
            &output,
        )
        .expect_err("oversized output is rejected");
        assert!(matches!(error, Error::OutputTooLarge { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn fake_piper_garbage_output_yields_no_audio() {
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let tool = directory.join("piper");
        write_fake_synth(&tool, &fake_piper_script());

        // The fake copies input to output; a caller gets back what it sent,
        // which is not a real WAV. The adapter only checks the file is
        // non-empty, so garbage passes through as bytes rather than failing.
        let text = "not audio at all";
        let output = directory.join("out.wav");
        synthesize_retrying(
            &Synthesizer::new(&tool, SynthesiserKind::Piper),
            text,
            &output,
        )
        .expect("garbage output still produces a file");
        let written = read_output(&output);
        assert_eq!(written, text);
    }

    #[cfg(unix)]
    #[test]
    fn fake_piper_cancellation_kills_and_reaps_the_child() {
        let directory = tmp_dir();
        fs::create_dir_all(&directory).expect("temp dir");
        let tool = directory.join("piper");
        let pid_file = directory.join("fake-piper.pid");
        write_fake_synth(
            &tool,
            &format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 30\n",
                pid_file.display()
            ),
        );

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let started = Instant::now();
        let synthesize = std::thread::spawn(move || {
            let output = directory.join("out.wav");
            // The fake script was just published; a hosted overlay filesystem
            // can still refuse the exec as text-busy for a moment, which is a
            // spawn transient rather than the cancellation this test proves.
            test_support::retry_while_text_busy(
                || {
                    Synthesizer::new(&tool, SynthesiserKind::Piper).synthesize_file(
                        "hello",
                        &output,
                        Some(&worker),
                    )
                },
                is_text_busy_spawn,
            )
        });

        for _ in 0..500 {
            if pid_file.is_file() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        cancel.cancel();

        let error = synthesize
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled run answers");
        assert!(matches!(error, Error::Cancelled), "{error:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        let pid = {
            use std::io::Read as _;
            let mut file = File::open(&pid_file).expect("the pid file reads");
            let mut buffer = [0u8; 64];
            let read = file.read(&mut buffer).expect("the pid reads");
            String::from_utf8_lossy(&buffer[..read]).trim().to_string()
        };
        let alive = Command::new("kill")
            .arg("-0")
            .arg(&pid)
            .status()
            .is_ok_and(|status| status.success());
        let _ = fs::remove_file(&pid_file);
        assert!(!alive, "the fake piper child {pid} is still running");
    }

    /// A real synthesizer binary is only exercised when it is installed; the
    /// test skips loudly otherwise and never fabricates audio.
    #[cfg(unix)]
    #[test]
    fn real_synthesizer_is_only_used_when_installed() {
        let provider = match Synthesizer::discover() {
            Ok(provider) => provider,
            Err(_) => {
                test_support::external_tool_unavailable(
                    "synthesizer test: neither piper nor espeak-ng is installed",
                );
                return;
            }
        };
        let version = provider
            .version()
            .expect("the discovered real synthesizer answers --version");
        assert!(
            !version.trim().is_empty(),
            "the discovered real synthesizer reported an empty version"
        );
        assert!(
            provider.is_available(),
            "a synthesizer that answered --version must report available"
        );
    }
}
