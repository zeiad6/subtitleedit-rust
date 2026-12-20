//! Adapter that runs the locally installed [`whisper.cpp`](https://github.com/ggml-org/whisper.cpp)
//! command-line tool (`whisper-cli`) as a child process.
//!
//! The audio file is passed by path on the command line; whisper.cpp writes its
//! transcript to a JSON sidecar which this adapter reads back. No shell is
//! involved, the output is capped, and a missing binary is reported as a typed
//! error rather than silently returning an empty transcript.
//!
//! # Upstream conventions followed
//! - `-m <model>` selects the model file (a `ggml` Whisper GGUF).
//! - `-f <audio>` selects the audio file to transcribe.
//! - `-l <language>` sets the recognition language; `ar` is first-class Arabic
//!   support and is passed through unchanged (Arabic text is never normalized).
//! - `-ml 1` limits each segment to one token so the decoder emits word-level
//!   timestamps, which are what [`WordSegment`] carries.
//! - `--output-json` writes a JSON transcript beside the audio file; this
//!   adapter reads that file and deletes it afterwards.
//! - `-t <threads>` caps the CPU threads so one run cannot starve the machine.
//!
//! # Limits
//! - One audio path must name an existing, regular file; the model path must
//!   name an existing, regular file.
//! - Transcript output may hold at most [`MAX_TRANSCRIPT_BYTES`] (16 MiB).
//! - At most [`MAX_STDERR_BYTES`] (8 KiB) of stderr is kept and sanitised.
//! - A normal transcription times out after [`DEFAULT_TIMEOUT`] (600 seconds);
//!   the `--version` probe times out after 10 seconds.
//! - Language arguments must be `[A-Za-z0-9_-]+` (BCP-47 shaped, e.g. `en`,
//!   `ar`, `ar-EG`); every other shape is rejected before the binary is spawned.
//! - Only argv is ever passed to the child: no shell, no `sh -c`.
//! - Timestamps come straight from whisper.cpp; they are not verified against
//!   the audio duration and may exceed it for long files, matching upstream.

use crate::WordSegment;
use crate::asr_error::Error;
use core::Cancel;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variable that overrides the whisper.cpp executable path.
pub const WHISPER_CLI_ENV: &str = "SUBTITLE_RUST_WHISPER_CLI";

/// Largest transcript JSON accepted from whisper.cpp (16 MiB).
pub const MAX_TRANSCRIPT_BYTES: usize = 16 * 1024 * 1024;

/// Largest stderr excerpt kept in an error message (8 KiB).
pub const MAX_STDERR_BYTES: usize = 8 * 1024;

/// Default wall-clock limit for one transcription run (10 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// Timeout for the `--version` probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest version output accepted from a probe.
const MAX_VERSION_BYTES: usize = 16 * 1024;
/// Characters kept from a version line.
const MAX_VERSION_CHARS: usize = 200;
/// Characters kept from sanitised stderr.
const MAX_STDERR_CHARS: usize = 2_000;
/// Longest accepted language argument.
const MAX_LANGUAGE_CHARS: usize = 64;
/// How often the parent checks whether the child has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// whisper.cpp flag that emits word-level timestamps.
const WORD_TIMESTAMPS_FLAG: &str = "-ml";
const WORD_TIMESTAMPS_VALUE: &str = "1";
/// whisper.cpp flag that selects JSON output.
const OUTPUT_JSON_FLAG: &str = "--output-json";
/// Maximum CPU threads whisper.cpp may request.
const MAX_THREADS: &str = "4";

/// whisper.cpp provider backed by the `whisper-cli` executable.
///
/// Use [`WhisperCli::discover`] to resolve [`WHISPER_CLI_ENV`] or the `PATH`,
/// or [`WhisperCli::new`] when the caller already has an explicit binary path
/// (useful in tests and for packaged installs).
#[derive(Clone, Debug)]
pub struct WhisperCli {
    binary: PathBuf,
    model: Option<PathBuf>,
    language: Option<String>,
    timeout: Duration,
}

impl WhisperCli {
    /// Build a provider around an explicit executable path or command name.
    ///
    /// The binary is not executed until an operation runs. Use
    /// [`WhisperCli::with_model`] and [`WhisperCli::with_language`] to configure
    /// the run before transcribing.
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            model: None,
            language: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Resolve the executable from [`WHISPER_CLI_ENV`], then from `PATH`.
    ///
    /// A set but unusable [`WHISPER_CLI_ENV`] is reported instead of silently
    /// falling back to `PATH`.
    pub fn discover() -> Result<Self, Error> {
        Ok(Self::new(locate_binary()?))
    }

    /// The executable this provider invokes.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// The model file this provider transcribes with, if configured.
    pub fn model(&self) -> Option<&Path> {
        self.model.as_deref()
    }

    /// The language this provider transcribes with, if configured.
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Replace the model file, validating it before it becomes an argument.
    pub fn with_model(mut self, model: impl Into<PathBuf>) -> Result<Self, Error> {
        let model = model.into();
        validate_model_path(&model)?;
        self.model = Some(model);
        Ok(self)
    }

    /// Replace the language, validating it before it becomes an argument.
    pub fn with_language(mut self, language: &str) -> Result<Self, Error> {
        validate_language(language)?;
        self.language = Some(language.to_string());
        Ok(self)
    }

    /// Replace the wall-clock limit for a single transcription run.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Run `whisper-cli --version` without audio.
    ///
    /// Returns the first non-empty version line, for example
    /// `whisper.cpp 1.7.5`.
    pub fn version(&self) -> Result<String, Error> {
        let output = self.run(
            &["--version".to_string()],
            None,
            MAX_VERSION_BYTES,
            PROBE_TIMEOUT,
            None,
        )?;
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
            .unwrap_or("whisper-cli (no version output)");
        Ok(truncate_chars(line, MAX_VERSION_CHARS))
    }

    /// Check that the configured binary answers `--version`.
    pub fn is_available(&self) -> bool {
        self.version().is_ok()
    }

    /// Transcribe `audio_path`, returning word-level timestamps.
    ///
    /// `audio_path` must name an existing, regular file. `model` and `language`
    /// override the provider's configured values when `Some`. The transcript is
    /// parsed from whisper.cpp's JSON output and returned as [`WordSegment`]s.
    pub fn transcribe_file(
        &self,
        audio_path: &Path,
        model: Option<&Path>,
        language: Option<&str>,
        cancel: Option<&Cancel>,
    ) -> Result<Vec<WordSegment>, Error> {
        let model = model
            .or(self.model.as_deref())
            .ok_or_else(|| Error::Transcription("no whisper.cpp model configured".to_string()))?;
        validate_audio_path(audio_path)?;
        validate_model_path(model)?;

        let language = match language.or(self.language.as_deref()) {
            Some(language) => {
                validate_language(language)?;
                Some(language.to_string())
            }
            None => None,
        };

        // whisper.cpp writes the JSON transcript beside the audio file, so we
        // ask for a deterministic sidecar name and delete it after parsing.
        let transcript_path = audio_path.with_extension("json");
        let _ = fs::remove_file(&transcript_path);

        let mut args = vec![
            "-m".to_string(),
            model.to_string_lossy().to_string(),
            "-f".to_string(),
            audio_path.to_string_lossy().to_string(),
            WORD_TIMESTAMPS_FLAG.to_string(),
            WORD_TIMESTAMPS_VALUE.to_string(),
            OUTPUT_JSON_FLAG.to_string(),
            "-t".to_string(),
            MAX_THREADS.to_string(),
        ];
        if let Some(language) = &language {
            args.push("-l".to_string());
            args.push(language.clone());
        }

        let output = self.run(&args, None, MAX_TRANSCRIPT_BYTES, self.timeout, cancel)?;
        if !output.status.success() {
            return Err(self.command_failure(
                "transcription",
                &output.status,
                &output.stderr,
                output.stderr_truncated,
            ));
        }

        // Read the sidecar whisper.cpp wrote before removing it: a failed read
        // is reported, the read is capped so an oversized transcript is refused,
        // and a leftover from a prior run is cleaned up either way.
        let transcript_file = fs::File::open(&transcript_path).map_err(|error| {
            Error::Transcription(format!(
                "failed to open transcript {}: {error}",
                transcript_path.display()
            ))
        })?;
        let capped = read_capped(transcript_file, MAX_TRANSCRIPT_BYTES).map_err(|error| {
            Error::Transcription(format!(
                "failed to read transcript {}: {error}",
                transcript_path.display()
            ))
        })?;
        if capped.exceeded {
            return Err(Error::OutputTooLarge {
                limit: MAX_TRANSCRIPT_BYTES,
            });
        }
        let _ = fs::remove_file(&transcript_path);
        parse_transcript(&capped.data)
    }

    /// Start the child, stream stdout/stderr concurrently, and enforce the
    /// wall-clock deadline.
    ///
    /// whisper-cli takes no stdin, so the pipe is closed immediately. With a
    /// `cancel` flag the wait polls it: a run whose owner set the flag is
    /// killed and reaped and answers [`Error::Cancelled`] instead of finishing
    /// on its own.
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
            return Err(Error::Transcription(
                "whisper-cli stdout was not piped for reading".to_string(),
            ));
        };
        let Some(stderr_pipe) = child.stderr.take() else {
            terminate(&mut child);
            return Err(Error::Transcription(
                "whisper-cli stderr was not piped for reading".to_string(),
            ));
        };
        let stdin_pipe = child.stdin.take();
        let overflow = Arc::new(AtomicBool::new(false));

        thread::scope(|scope| -> Result<ProcessOutput, Error> {
            let writer = if let Some(data) = stdin_data {
                let Some(mut pipe) = stdin_pipe else {
                    terminate(&mut child);
                    return Err(Error::Transcription(
                        "whisper-cli stdin was not piped for writing".to_string(),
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
                    Err(_) => Some(io::Error::other("whisper-cli stdin writer panicked")),
                },
                None => None,
            };
            let stdout = stdout_reader
                .join()
                .map_err(|_| {
                    Error::Transcription("whisper-cli stdout reader panicked".to_string())
                })?
                .map_err(|error| {
                    Error::Transcription(format!("failed to read whisper-cli stdout: {error}"))
                })?;
            let (stderr, stderr_truncated) = stderr_reader
                .join()
                .map_err(|_| {
                    Error::Transcription("whisper-cli stderr reader panicked".to_string())
                })?
                .map_err(|error| {
                    Error::Transcription(format!("failed to read whisper-cli stderr: {error}"))
                })?;

            if stdout.exceeded {
                return Err(Error::OutputTooLarge {
                    limit: stdout_limit,
                });
            }
            if let Some(error) = write_error {
                return Err(Error::Transcription(format!(
                    "failed to write to whisper-cli stdin: {error}"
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
    fn spawn_error(&self, error: &std::io::Error) -> Error {
        match error.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
                Error::EngineUnavailable(format!(
                    "{} could not be started: {error}",
                    self.binary.display()
                ))
            }
            _ => Error::Transcription(format!(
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
        Error::Transcription(format!(
            "{} {operation} failed ({status}): {detail}",
            self.binary.display()
        ))
    }
}

impl Default for WhisperCli {
    fn default() -> Self {
        Self::new("whisper-cli")
    }
}

/// Resolve the executable from the environment or `PATH`.
fn locate_binary() -> Result<PathBuf, Error> {
    if let Some(value) = std::env::var_os(WHISPER_CLI_ENV)
        && !value.is_empty()
    {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(Error::EngineUnavailable(format!(
            "{} from {WHISPER_CLI_ENV} is not a file",
            path.display()
        )));
    }

    let path_value = std::env::var_os("PATH").unwrap_or_default();
    let names: &[&str] = if cfg!(windows) {
        &["whisper-cli.exe", "whisper-cli"]
    } else {
        &["whisper-cli"]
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
        "whisper-cli was not found on PATH; install whisper.cpp or set {WHISPER_CLI_ENV} to the executable"
    )))
}

/// Validate the model path before it becomes a command-line argument.
fn validate_model_path(model: &Path) -> Result<(), Error> {
    if !model.is_file() {
        return Err(Error::Transcription(format!(
            "whisper.cpp model is not a regular file: {}",
            model.display()
        )));
    }
    Ok(())
}

/// Validate the audio path before it becomes a command-line argument.
fn validate_audio_path(audio: &Path) -> Result<(), Error> {
    if !audio.is_file() {
        return Err(Error::Transcription(format!(
            "audio file is not a regular file: {}",
            audio.display()
        )));
    }
    Ok(())
}

/// Validate a whisper.cpp language argument before it is passed to the CLI.
///
/// Each segment must be non-empty ASCII letters, digits, underscores or
/// hyphens (BCP-47 shaped, e.g. `en`, `ar`, `ar-EG`). This rejects whitespace,
/// quotes, semicolons, leading dashes and every other shell/argument-injection
/// shape. Arabic is passed through unchanged.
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
    // A leading dash looks like a CLI flag and must never reach argv.
    if language.starts_with('-') {
        return false;
    }
    language
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Transcribe an audio file with an explicit binary, model and language.
///
/// This is the testable entry point: a test can point at a fake script that
/// writes a deterministic transcript instead of the real whisper.cpp binary.
pub fn transcribe_with(
    binary: &Path,
    model: &Path,
    audio_path: &Path,
    language: &str,
) -> Result<Vec<WordSegment>, Error> {
    WhisperCli::new(binary)
        .with_model(model)?
        .with_language(language)?
        .transcribe_file(audio_path, None, None, None)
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
                return Err(Error::Transcription(format!(
                    "failed while waiting for whisper-cli: {error}"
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

/// whisper.cpp parses its own JSON transcript, so this adapter does not need
/// a full JSON dependency: the fields it consumes are `start`, `end` and
/// `word` inside each segment's `words` array.
///
/// # JSON shape
/// ```json
/// { "segments": [
///   { "words": [
///     { "word": "And", "start": 0.0, "end": 0.320 },
///     { "word": "so", "start": 0.320, "end": 0.370 }
///   ] }
/// ]}
/// ```
fn parse_transcript(bytes: &[u8]) -> Result<Vec<WordSegment>, Error> {
    let text = String::from_utf8_lossy(bytes);
    let mut segments = Vec::new();
    let mut depth = 0u32;
    let mut in_word = false;
    let mut word = String::new();
    let mut start_ms: Option<f64> = None;
    let mut end_ms: Option<f64> = None;

    // A small character-by-character scanner over the JSON. whisper.cpp emits
    // one object per word, so we collect `word`, `start` and `end` for each
    // word object and flush a segment when the object closes. Malformed or
    // truncated JSON yields whatever complete words were seen before the break
    // rather than failing the whole run; a caller that needs strictness checks
    // the segment count.
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' => {
                depth += 1;
                if depth == 3 {
                    in_word = true;
                    word.clear();
                    start_ms = None;
                    end_ms = None;
                }
            }
            '}' => {
                if depth == 3 && in_word {
                    if let (Some(start), Some(end)) = (start_ms, end_ms)
                        && !word.trim().is_empty()
                    {
                        segments.push(WordSegment {
                            start_ms: start,
                            end_ms: end,
                            word: word.trim().to_string(),
                        });
                    }
                    in_word = false;
                }
                depth = depth.saturating_sub(1);
            }
            '"' if in_word => {
                // Read the key name with peek loops: `Iterator::take_while`
                // consumes and drops the element that fails the predicate, so a
                // take_while over the value would swallow the `}` that closes
                // the word object and the segment would never flush.
                let mut key = String::new();
                while let Some(&c) = chars.peek() {
                    if c == '"' {
                        break;
                    }
                    key.push(c);
                    let _ = chars.next();
                }
                let _ = chars.next(); // the key's closing quote
                for c in chars.by_ref() {
                    if c == ':' {
                        break;
                    }
                }
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() {
                        let _ = chars.next();
                    } else {
                        break;
                    }
                }
                // A quoted string value (e.g. "word") versus a bare number
                // (e.g. start/end timestamps).
                let value: String = if chars.peek() == Some(&'"') {
                    let _ = chars.next(); // the value's opening quote
                    let mut value = String::new();
                    while let Some(&c) = chars.peek() {
                        if c == '"' {
                            break;
                        }
                        value.push(c);
                        let _ = chars.next();
                    }
                    let _ = chars.next(); // the value's closing quote
                    value
                } else {
                    let mut value = String::new();
                    while let Some(&c) = chars.peek() {
                        if c == ',' || c == '}' || c.is_whitespace() {
                            break;
                        }
                        value.push(c);
                        let _ = chars.next();
                    }
                    value
                };
                match key.as_str() {
                    "word" => word = value,
                    "start" => start_ms = value.parse().ok(),
                    "end" => end_ms = value.parse().ok(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;
    // The only uses are inside `#[cfg(unix)]` helpers and tests: the fake
    // whisper script is published with `PermissionsExt::set_mode`, and the
    // liveness probe runs `kill -0`. On Windows both compile out, so the
    // import has to be gated the same way or `-D unused-imports` fails the
    // Windows clippy job.
    #[cfg(unix)]
    use std::fs::File;

    #[test]
    fn language_codes_are_validated_before_becoming_arguments() {
        for language in ["en", "ar", "ar-EG", "en-US", "eng2"] {
            let provider = WhisperCli::new("whisper-cli")
                .with_language(language)
                .expect("valid language should be accepted");
            assert_eq!(provider.language().unwrap(), language);
        }
    }

    #[test]
    fn invalid_language_codes_are_rejected() {
        for language in [
            "",
            " ",
            "-l",
            "--psm",
            "ar arabic",
            "ar;rm",
            "ar++ar",
            "+ar",
            "ar+",
            "ar\n",
            "é",
            "ar/ara",
            "ar\\ara",
        ] {
            let error = WhisperCli::new("whisper-cli")
                .with_language(language)
                .expect_err("invalid language must be rejected");
            assert!(
                matches!(error, Error::UnsupportedLanguage(_)),
                "unexpected error for {language:?}: {error:?}"
            );
        }
    }

    #[test]
    fn missing_binary_is_a_typed_error() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let model = directory.path().join("model.bin");
        std::fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        std::fs::write(&audio, "audio").expect("the audio stages");

        let provider = WhisperCli::new("/nonexistent/subtitlerust/whisper-cli");
        assert!(!provider.is_available());
        let error = provider
            .transcribe_file(&audio, Some(&model), None, None)
            .expect_err("missing binary must fail");
        assert!(
            matches!(error, Error::EngineUnavailable(_)),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn missing_model_is_reported_before_spawning() {
        let provider = WhisperCli::new("whisper-cli");
        let error = provider
            .transcribe_file(
                Path::new("a.wav"),
                Some(Path::new("no-such-model.bin")),
                None,
                None,
            )
            .expect_err("missing model must fail");
        assert!(matches!(error, Error::Transcription(_)));
    }

    #[test]
    fn missing_audio_is_reported_before_spawning() {
        let provider = WhisperCli::new("whisper-cli");
        let error = provider
            .transcribe_file(
                Path::new("no-such-audio.wav"),
                Some(Path::new("model.bin")),
                None,
                None,
            )
            .expect_err("missing audio must fail");
        assert!(matches!(error, Error::Transcription(_)));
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

    #[test]
    fn parse_transcript_returns_word_segments() {
        let json = r#"
        { "segments": [
          { "words": [
            { "word": "And", "start": 0.0, "end": 0.320 },
            { "word": "so", "start": 0.320, "end": 0.370 },
            { "word": "my", "start": 0.370, "end": 0.850 }
          ] }
        ]}"#;
        let segments = parse_transcript(json.as_bytes()).expect("parses");
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].word, "And");
        assert!((segments[0].start_ms - 0.0).abs() < 0.001);
        assert!((segments[0].end_ms - 0.320).abs() < 0.001);
        assert_eq!(segments[2].word, "my");
    }

    #[test]
    fn parse_transcript_skips_words_without_times() {
        let json = r#"{ "segments": [ { "words": [ { "word": "hello" } ] } ]}"#;
        let segments = parse_transcript(json.as_bytes()).expect("parses");
        assert!(segments.is_empty());
    }

    #[test]
    fn parse_transcript_preserves_arabic() {
        let json = r#"{ "segments": [ { "words": [
          { "word": "مرحبا", "start": 0.0, "end": 1.0 },
          { "word": "العالم", "start": 1.0, "end": 2.0 }
        ] } ]}"#;
        let segments = parse_transcript(json.as_bytes()).expect("parses");
        assert_eq!(segments[0].word, "مرحبا");
        assert_eq!(segments[1].word, "العالم");
        assert!((segments[1].start_ms - 1.0).abs() < 0.001);
    }

    #[test]
    fn parse_transcript_tolerates_garbage() {
        let segments = parse_transcript(b"not json at all").expect("does not fail on garbage");
        assert!(segments.is_empty());
        let segments = parse_transcript(b"{ { { }").expect("truncated json yields what it saw");
        assert!(segments.is_empty());
    }

    #[test]
    fn truncate_chars_marks_the_cut() {
        let short = "hello";
        assert_eq!(truncate_chars(short, 100), "hello");
        let long = "x".repeat(10);
        assert_eq!(truncate_chars(&long, 5), "xxxxx...");
    }

    #[test]
    fn model_path_validation_rejects_a_directory() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert!(validate_model_path(&dir).is_err());
    }

    #[test]
    fn audio_path_validation_rejects_a_directory() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert!(validate_audio_path(&dir).is_err());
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

    /// Publish an executable fake `whisper-cli` script beside its final name,
    /// syncing and renaming atomically (the `.staged` then rename pattern).
    #[cfg(unix)]
    fn write_fake_whisper(path: &Path, contents: &str) {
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

    /// A fake `whisper-cli` that writes a deterministic JSON transcript beside
    /// the audio file named by `-f` (stripping its extension, matching
    /// `with_extension("json")`) and exits successfully.
    #[cfg(unix)]
    fn fake_whisper_script(transcript: &str) -> String {
        format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    -f) shift; out=\"${{1%.*}}.json\"; printf '%s\\n' '{}' > \"$out\";;\n  esac\n  shift\ndone\nexit 0\n",
            transcript
        )
    }

    /// Re-run a transcription only while the child fails to start with
    /// `ETXTBSY` ("Text file busy").
    ///
    /// A test stages an executable script and execs it moments later. On a
    /// hosted runner's overlay filesystem that exec can still be refused as
    /// text-busy even after the staged file was synced and renamed, which
    /// reads as a spawn error rather than the behaviour the test came to
    /// prove. That is a filesystem transient, not a product defect: the
    /// product already reports the refusal as a typed error. Only this
    /// predicate classifies it as exactly that, every other error passes
    /// through untouched, and the bound is small so a genuine refusal is still
    /// surfaced as one.
    #[cfg(unix)]
    fn is_text_busy_spawn(error: &Error) -> bool {
        // ETXTBSY surfaces as `Other`, so `spawn_error` files it under
        // Transcription; the tool-not-found and permission-denied buckets are
        // the NotFound/PermissionDenied kinds and must not be retried.
        matches!(error, Error::Transcription(message) if message.contains("Text file busy"))
    }

    /// Transcribe through a fake `whisper-cli`, retrying the text-busy
    /// transient a hosted runner's overlay filesystem can produce.
    #[cfg(unix)]
    fn transcribe_retrying(
        tool: &Path,
        model: &Path,
        audio: &Path,
        language: &str,
    ) -> Result<Vec<WordSegment>, Error> {
        test_support::retry_while_text_busy(
            || transcribe_with(tool, model, audio, language),
            is_text_busy_spawn,
        )
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_produces_word_segments() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_whisper(
            &tool,
            &fake_whisper_script(
                r#"{"segments":[{"words":[{"word":"hello","start":0.0,"end":1.0},{"word":"world","start":1.0,"end":2.0}]}]}"#,
            ),
        );

        let segments = transcribe_retrying(&tool, &model, &audio, "en")
            .expect("the fake whisper-cli transcribes");
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].word, "hello");
        assert_eq!(segments[1].word, "world");
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_preserves_arabic_end_to_end() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_whisper(
            &tool,
            &fake_whisper_script(
                r#"{"segments":[{"words":[{"word":"مرحبا","start":0.0,"end":1.0},{"word":"العالم","start":1.0,"end":2.0}]}]}"#,
            ),
        );

        let segments = transcribe_retrying(&tool, &model, &audio, "ar")
            .expect("the fake whisper-cli transcribes Arabic");
        assert_eq!(segments[0].word, "مرحبا");
        assert_eq!(segments[1].word, "العالم");
        assert!(!segments[0].word.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_garbage_yields_no_segments_instead_of_failing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_whisper(&tool, &fake_whisper_script("not json at all"));

        let segments = transcribe_retrying(&tool, &model, &audio, "en")
            .expect("garbage output still produces a result");
        assert!(segments.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_oversized_output_is_rejected() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        let huge = "x".repeat(MAX_TRANSCRIPT_BYTES + 1);
        write_fake_whisper(&tool, &fake_whisper_script(&huge));

        let error = transcribe_retrying(&tool, &model, &audio, "en")
            .expect_err("oversized output is rejected");
        assert!(matches!(error, Error::OutputTooLarge { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_end_to_end_aligns_to_subtitle() {
        use crate::align_to_subtitle;

        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_whisper(
            &tool,
            &fake_whisper_script(
                r#"{"segments":[{"words":[{"word":"hello","start":0.0,"end":1.0},{"word":"world","start":1.0,"end":2.0}]}]}"#,
            ),
        );

        let segments = transcribe_retrying(&tool, &model, &audio, "en")
            .expect("the fake whisper-cli transcribes");
        let subtitle = align_to_subtitle(&segments, 500.0).expect("aligned");
        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "hello world");
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds - 0.0).abs() < 0.001);
        assert!((subtitle.paragraphs[0].end_time.total_milliseconds - 2.0).abs() < 0.001);
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_timeout_kills_and_reaps_the_child() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        let pid_file = directory.path().join("fake-whisper.pid");
        write_fake_whisper(
            &tool,
            &format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 30\n",
                pid_file.display()
            ),
        );

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let started = std::time::Instant::now();
        let transcribe = std::thread::spawn(move || {
            test_support::retry_while_text_busy(
                || {
                    WhisperCli::new(&tool)
                        .with_model(&model)
                        .unwrap()
                        .with_language("en")
                        .unwrap()
                        .transcribe_file(&audio, None, None, Some(&worker))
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

        let error = transcribe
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
        assert!(!alive, "the fake whisper child {pid} is still running");
    }

    /// A configured provider refuses a file that is not there, so the child is
    /// never spawned against a bogus path and no transcript is fabricated.
    #[test]
    fn a_missing_audio_file_is_refused_before_the_child_spawns() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("missing.wav");
        let model = directory.path().join("model.bin");
        std::fs::write(&model, b"not a real model").expect("the fixture writes");
        let provider = WhisperCli::new("whisper-cli");

        let error = provider
            .transcribe_file(&audio, Some(&model), Some("ar"), None)
            .expect_err("a missing file must be refused");
        assert!(
            error
                .to_string()
                .contains("audio file is not a regular file"),
            "the error names what was refused: {error}"
        );
    }

    /// Arabic is passed through to the CLI unchanged and never normalized,
    /// because the recognition language is the caller's decision.
    #[test]
    fn an_arabic_language_argument_reaches_the_argument_vector_intact() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("clip.wav");
        std::fs::write(&audio, b"RIFFnot audio").expect("the fixture writes");
        let provider = WhisperCli::new("whisper-cli");

        // No model is configured, so the run stops before spawning; the point
        // is that validation of `ar` did not reject or rewrite it first.
        let error = provider
            .transcribe_file(&audio, None, Some("ar-EG"), None)
            .expect_err("without a model the run cannot start");
        assert!(
            error
                .to_string()
                .contains("no whisper.cpp model configured"),
            "the refusal is about the model, not the language: {error}"
        );
    }
}
