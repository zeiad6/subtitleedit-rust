//! Process-backed local translation through `llama-completion` (llama.cpp).
//!
//! One subtitle cue is translated per child-process run: the prompt is passed
//! through argv (never a shell), the model is a local GGUF file, and the
//! completion is read from stdout with a byte cap, a wall-clock timeout and an
//! optional cancellation flag. A missing binary or model is reported as
//! [`Error::NotAvailable`] so a caller can decide to fall back to another
//! provider; a run that started and failed is [`Error::Operation`].
//!
//! # Limits
//! - Input text is capped at [`MAX_INPUT_BYTES`] (4 KiB). A longer cue is
//!   refused rather than silently truncated.
//! - Stdout is capped at [`MAX_OUTPUT_BYTES`] (64 KiB); stderr is drained and
//!   at most [`MAX_STDERR_BYTES`] (8 KiB) is kept for an error message.
//! - A run times out after [`DEFAULT_TIMEOUT`] (120 seconds).
//! - A target language must be `[A-Za-z0-9_-]+` (BCP-47 shaped, e.g. `ar`,
//!   `ar-EG`) and at most 64 characters.
//! - The model file must be an existing regular file before it becomes an
//!   argument.
//! - Output is required to be valid UTF-8 and non-empty after removing the
//!   `[end of text]` marker llama.cpp prints.
//!
//! # Upstream conventions followed
//! - `-m <path>` selects the GGUF model.
//! - `-p <prompt>` passes the single-turn prompt; `--no-escape` stops
//!   backslash sequences in subtitle text from being rewritten.
//! - `--single-turn --no-display-prompt --temp 0 --seed 1` makes the adapter
//!   non-interactive and deterministic.
//! - `-n <tokens>` bounds generation, `-c <tokens>` bounds the context and
//!   `-t <threads>` bounds CPU use.
//! - `llama-completion` prints the completion to stdout and ends it with
//!   ` [end of text]` when the model emits end-of-sequence; stderr carries
//!   diagnostics only.
//!
//! Note: this build of `llama-completion` (Debian 8681) writes nothing to
//! stdout when `--log-disable` is passed, so the adapter does not pass it and
//! drains stderr instead.

use crate::local_error::Error;
use core::Cancel;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variable that overrides the `llama-completion` executable path.
pub const LLAMA_COMPLETION_ENV: &str = "SUBTITLE_RUST_LLAMA_COMPLETION";

/// Environment variable that names the local translation model (GGUF file).
pub const LLAMA_MODEL_ENV: &str = "SUBTITLE_RUST_LLAMA_MODEL";

/// Largest single cue text accepted for local translation (4 KiB).
pub const MAX_INPUT_BYTES: usize = 4 * 1024;

/// Largest stdout accepted from `llama-completion` (64 KiB).
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;

/// Largest stderr excerpt kept for an error message (8 KiB).
pub const MAX_STDERR_BYTES: usize = 8 * 1024;

/// Default wall-clock limit for one cue translation run.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Characters kept from sanitised stderr in an error message.
const MAX_STDERR_CHARS: usize = 500;

/// Longest accepted target-language argument.
const MAX_LANGUAGE_CHARS: usize = 64;

/// How often the parent checks whether the child exited, timed out or was
/// cancelled.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Token budget for one completion.
const MAX_NEW_TOKENS: &str = "512";

/// Context budget passed to llama.cpp (prompt + output).
const CONTEXT_SIZE: &str = "4096";

/// CPU threads requested from llama.cpp.
const MAX_THREADS: &str = "2";

/// The model's end-of-sequence marker in `llama-completion` stdout.
const END_OF_TEXT_MARKER: &str = "[end of text]";

/// Marker that ends the instructions in the prompt.
const PROMPT_SEPARATOR: char = '\n';

/// A local translation provider for one subtitle cue at a time.
pub trait LocalTranslation: Send + Sync + 'static {
    /// Translate `text` into `target_language` (BCP-47 code such as `ar`).
    ///
    /// Returns [`Error::NotAvailable`] when no local model or runtime is
    /// configured, which tells the caller it may fall back to another
    /// provider. Returns [`Error::Operation`] for a failure after the local
    /// runtime started.
    fn translate_text(&self, text: &str, target_language: &str) -> Result<String, Error>;

    /// The provider identifier used in reports.
    fn id(&self) -> &str;
}

/// `llama-completion` (llama.cpp) backed translation provider.
///
/// Build one with [`LlamaCompletion::discover`] to resolve
/// [`LLAMA_COMPLETION_ENV`], `PATH` and [`LLAMA_MODEL_ENV`], or with
/// [`LlamaCompletion::new`] plus [`LlamaCompletion::with_model`] when the
/// caller has explicit paths (tests, packaged installs).
#[derive(Clone, Debug)]
pub struct LlamaCompletion {
    binary: PathBuf,
    model: Option<PathBuf>,
    timeout: Duration,
}

impl LlamaCompletion {
    /// Build a provider around an explicit executable path or command name.
    ///
    /// The binary is not started until a translation runs.
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            model: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Resolve the executable and model from the environment and `PATH`.
    ///
    /// An unusable [`LLAMA_COMPLETION_ENV`] or [`LLAMA_MODEL_ENV`] value is
    /// reported rather than silently ignored. With no model variable set the
    /// provider is still returned; a run then reports [`Error::NotAvailable`].
    pub fn discover() -> Result<Self, Error> {
        let binary = locate_binary()?;
        let provider = Self::new(binary);
        match env_model()? {
            Some(model) => provider.with_model(model),
            None => Ok(provider),
        }
    }

    /// The executable this provider invokes.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// The configured model file, if any.
    pub fn model(&self) -> Option<&Path> {
        self.model.as_deref()
    }

    /// Replace the model file, validating it before it becomes an argument.
    pub fn with_model(mut self, model: impl Into<PathBuf>) -> Result<Self, Error> {
        let model = model.into();
        validate_model_path(&model)?;
        self.model = Some(model);
        Ok(self)
    }

    /// Replace the wall-clock limit for a single translation run.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Translate one cue, additionally stopping if `cancel` is set.
    pub fn translate_text_cancellable(
        &self,
        text: &str,
        target_language: &str,
        cancel: Option<&Cancel>,
    ) -> Result<String, Error> {
        let target = target_language.trim();
        validate_language(target)?;

        if text.trim().is_empty() {
            return Ok(String::new());
        }
        if text.len() > MAX_INPUT_BYTES {
            return Err(Error::Operation(format!(
                "cue text is {} bytes; the local translation limit is {MAX_INPUT_BYTES}",
                text.len()
            )));
        }
        if text.contains('\0') {
            return Err(Error::Operation("cue text contains a NUL byte".to_string()));
        }

        let model = self.resolve_model()?;
        let prompt = build_prompt(text, target);
        let args = build_args(&model, &prompt);
        let output = run_process(&self.binary, &args, self.timeout, cancel)
            .map_err(|failure| self.classify_failure(failure))?;

        // The output cap is the primary refusal even when the child exits
        // non-zero after the parent closes its end of the pipe (for example
        // SIGPIPE on a flooded stream).
        if output.stdout_exceeded {
            return Err(Error::Operation(format!(
                "llama-completion output exceeded the {MAX_OUTPUT_BYTES} byte limit"
            )));
        }
        if !output.status.success() {
            return Err(self.command_failure(&output.status, &output.stderr));
        }
        clean_output(&output.stdout)
    }

    /// Resolve the model from configuration or [`LLAMA_MODEL_ENV`].
    fn resolve_model(&self) -> Result<PathBuf, Error> {
        if let Some(model) = &self.model {
            validate_model_path(model)?;
            return Ok(model.clone());
        }
        match env_model()? {
            Some(model) => Ok(model),
            None => Err(Error::NotAvailable(format!(
                "no local translation model configured; call with_model or set {LLAMA_MODEL_ENV}"
            ))),
        }
    }

    /// Map an internal process failure to the provider's typed error.
    fn classify_failure(&self, failure: RunFailure) -> Error {
        match failure {
            RunFailure::Spawn { error, unavailable } => {
                let message = format!("{} could not be started: {error}", self.binary.display());
                if unavailable {
                    Error::NotAvailable(message)
                } else {
                    Error::Operation(message)
                }
            }
            RunFailure::Timeout(timeout) => {
                Error::Operation(format!("llama-completion timed out after {timeout:?}"))
            }
            RunFailure::Cancelled => {
                Error::Operation("the local translation run was cancelled".to_string())
            }
            RunFailure::OutputTooLarge => Error::Operation(format!(
                "llama-completion output exceeded the {MAX_OUTPUT_BYTES} byte limit"
            )),
            RunFailure::Wait(error) => Error::Operation(format!(
                "failed while waiting for llama-completion: {error}"
            )),
            RunFailure::Io(error) => {
                Error::Operation(format!("failed to read llama-completion output: {error}"))
            }
        }
    }

    /// Build a sanitised error for a non-zero exit status.
    fn command_failure(&self, status: &ExitStatus, stderr: &[u8]) -> Error {
        let mut detail = sanitize_stderr(stderr);
        if detail.is_empty() {
            detail = "no stderr output".to_string();
        }
        Error::Operation(format!(
            "{} translation failed ({status}): {detail}",
            self.binary.display()
        ))
    }
}

impl LocalTranslation for LlamaCompletion {
    fn translate_text(&self, text: &str, target_language: &str) -> Result<String, Error> {
        self.translate_text_cancellable(text, target_language, None)
    }

    fn id(&self) -> &str {
        "llama-completion"
    }
}

/// The prompt sent to the model for one cue.
fn build_prompt(text: &str, target_language: &str) -> String {
    format!(
        "Translate the following subtitle cue into {}. Output only the translation, with no quotes, notes, or explanation.{PROMPT_SEPARATOR}{text}",
        language_label(target_language)
    )
}

/// Human-readable label for a target language code.
///
/// Common BCP-47 codes are named so the instruction reads naturally; an
/// unknown code or region suffix falls back to the primary language name or
/// the code itself.
fn language_label(code: &str) -> String {
    if let Some(name) = language_name(code) {
        return name.to_string();
    }
    let primary = code.split(['-', '_']).next().unwrap_or(code);
    if primary != code
        && let Some(name) = language_name(primary)
    {
        return format!("{name} ({code})");
    }
    code.to_string()
}

fn language_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "ar" => "Arabic",
        "cs" => "Czech",
        "da" => "Danish",
        "de" => "German",
        "el" => "Greek",
        "en" => "English",
        "es" => "Spanish",
        "fa" => "Persian",
        "fi" => "Finnish",
        "fr" => "French",
        "he" => "Hebrew",
        "hi" => "Hindi",
        "hu" => "Hungarian",
        "id" => "Indonesian",
        "it" => "Italian",
        "ja" => "Japanese",
        "ko" => "Korean",
        "nl" => "Dutch",
        "no" => "Norwegian",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ro" => "Romanian",
        "ru" => "Russian",
        "sv" => "Swedish",
        "th" => "Thai",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "ur" => "Urdu",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        _ => return None,
    })
}

/// argv for one `llama-completion` run.
fn build_args(model: &Path, prompt: &str) -> Vec<String> {
    vec![
        "-m".to_string(),
        model.to_string_lossy().to_string(),
        "-p".to_string(),
        prompt.to_string(),
        "-n".to_string(),
        MAX_NEW_TOKENS.to_string(),
        "-c".to_string(),
        CONTEXT_SIZE.to_string(),
        "-t".to_string(),
        MAX_THREADS.to_string(),
        "--single-turn".to_string(),
        "--no-display-prompt".to_string(),
        "--no-escape".to_string(),
        "--temp".to_string(),
        "0".to_string(),
        "--seed".to_string(),
        "1".to_string(),
    ]
}

/// Validate the target language before it becomes part of the prompt.
fn validate_language(language: &str) -> Result<(), Error> {
    let valid = !language.is_empty()
        && language.len() <= MAX_LANGUAGE_CHARS
        && !language.starts_with('-')
        && language
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(Error::Operation(format!(
            "invalid target language: {}",
            truncate_chars(language, MAX_LANGUAGE_CHARS)
        )))
    }
}

/// Validate a model path before it becomes a command-line argument.
fn validate_model_path(model: &Path) -> Result<(), Error> {
    if model.is_file() {
        Ok(())
    } else {
        Err(Error::NotAvailable(format!(
            "local translation model is not a regular file: {}",
            model.display()
        )))
    }
}

/// Read [`LLAMA_MODEL_ENV`] and validate it when present.
fn env_model() -> Result<Option<PathBuf>, Error> {
    let Some(value) = std::env::var_os(LLAMA_MODEL_ENV).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let path = PathBuf::from(value);
    validate_model_path(&path)?;
    Ok(Some(path))
}

/// Resolve `llama-completion` from [`LLAMA_COMPLETION_ENV`], then `PATH`.
fn locate_binary() -> Result<PathBuf, Error> {
    if let Some(value) = std::env::var_os(LLAMA_COMPLETION_ENV)
        && !value.is_empty()
    {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(Error::NotAvailable(format!(
            "{} from {LLAMA_COMPLETION_ENV} is not a file",
            path.display()
        )));
    }

    let path_value = std::env::var_os("PATH").unwrap_or_default();
    let names: &[&str] = if cfg!(windows) {
        &["llama-completion.exe", "llama-completion"]
    } else {
        &["llama-completion"]
    };
    for directory in std::env::split_paths(&path_value) {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    Err(Error::NotAvailable(format!(
        "llama-completion was not found on PATH; install llama.cpp or set {LLAMA_COMPLETION_ENV}"
    )))
}

/// Remove llama.cpp's end-of-text marker and surrounding whitespace.
fn clean_output(bytes: &[u8]) -> Result<String, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        Error::Operation("local translation output was not valid UTF-8".to_string())
    })?;
    let mut cleaned = text.trim();
    while let Some(stripped) = cleaned.strip_suffix(END_OF_TEXT_MARKER) {
        cleaned = stripped.trim();
    }
    if cleaned.is_empty() {
        return Err(Error::Operation(
            "local translation returned no text".to_string(),
        ));
    }
    Ok(cleaned.to_string())
}

/// Outcome of a bounded child process.
struct ProcessOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_exceeded: bool,
}

/// Internal process failure classes.
enum RunFailure {
    Spawn { error: io::Error, unavailable: bool },
    Timeout(Duration),
    Cancelled,
    OutputTooLarge,
    Wait(io::Error),
    Io(io::Error),
}

/// Bytes read from a stream and whether the cap was crossed.
struct CappedBytes {
    data: Vec<u8>,
    exceeded: bool,
}

/// Read at most `limit` bytes and report whether the stream kept going.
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

/// Drain a stream, keeping at most `limit` bytes.
fn read_drained(mut reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(data);
        }
        let room = limit.saturating_sub(data.len());
        let keep = read.min(room);
        if let Some(bytes) = buffer.get(..keep) {
            data.extend_from_slice(bytes);
        }
    }
}

/// Run the child, stream both pipes, and enforce timeout/cancel/output caps.
fn run_process(
    binary: &Path,
    args: &[String],
    timeout: Duration,
    cancel: Option<&Cancel>,
) -> Result<ProcessOutput, RunFailure> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(RunFailure::Cancelled);
    }

    let mut command = Command::new(binary);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        // Lead a private Unix process group so timeout and cancellation can
        // signal any helper process the CLI spawned; otherwise a helper that
        // inherited stdout/stderr would keep the reader threads blocked.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|error| {
        let unavailable = matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
        );
        RunFailure::Spawn { error, unavailable }
    })?;

    let (Some(stdout_pipe), Some(stderr_pipe)) = (child.stdout.take(), child.stderr.take()) else {
        terminate(&mut child);
        return Err(RunFailure::Io(io::Error::other(
            "llama-completion pipes were not captured",
        )));
    };
    let overflow = Arc::new(AtomicBool::new(false));

    thread::scope(|scope| -> Result<ProcessOutput, RunFailure> {
        let overflow_reader = Arc::clone(&overflow);
        let stdout_reader = scope.spawn(move || {
            let result = read_capped(stdout_pipe, MAX_OUTPUT_BYTES);
            if matches!(&result, Ok(capped) if capped.exceeded) {
                overflow_reader.store(true, Ordering::Relaxed);
            }
            result
        });
        let stderr_reader = scope.spawn(move || read_drained(stderr_pipe, MAX_STDERR_BYTES));

        let status = wait_child(&mut child, timeout, &overflow, cancel);

        let stdout = join_reader(stdout_reader)?;
        let stderr = join_drain(stderr_reader)?;
        let status = status?;

        Ok(ProcessOutput {
            status,
            stdout: stdout.data,
            stderr,
            stdout_exceeded: stdout.exceeded,
        })
    })
}

/// Join a reader thread's result as an internal failure.
fn join_reader(
    handle: thread::ScopedJoinHandle<'_, io::Result<CappedBytes>>,
) -> Result<CappedBytes, RunFailure> {
    handle
        .join()
        .map_err(|_| RunFailure::Io(io::Error::other("output reader panicked")))?
        .map_err(RunFailure::Io)
}

/// Join a drain thread's result as an internal failure.
fn join_drain(
    handle: thread::ScopedJoinHandle<'_, io::Result<Vec<u8>>>,
) -> Result<Vec<u8>, RunFailure> {
    handle
        .join()
        .map_err(|_| RunFailure::Io(io::Error::other("stderr reader panicked")))?
        .map_err(RunFailure::Io)
}

/// Wait for the child and kill it on timeout, cancellation or output overflow.
fn wait_child(
    child: &mut Child,
    timeout: Duration,
    overflow: &AtomicBool,
    cancel: Option<&Cancel>,
) -> Result<ExitStatus, RunFailure> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => {
                terminate(child);
                return Err(RunFailure::Wait(error));
            }
        }

        if overflow.load(Ordering::Relaxed) {
            terminate(child);
            return Err(RunFailure::OutputTooLarge);
        }
        if cancel.is_some_and(Cancel::is_cancelled) {
            terminate(child);
            return Err(RunFailure::Cancelled);
        }

        let elapsed = started.elapsed();
        if elapsed >= timeout {
            terminate(child);
            return Err(RunFailure::Timeout(timeout));
        }
        thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(elapsed)));
    }
}

/// Signal an entire Unix process group, ignoring failures.
///
/// The standard library exposes no signal API and the workspace adds no
/// `libc` dependency, so the group signal goes through the `kill` command,
/// mirroring `audio-engine`'s ffmpeg process-group termination. The direct
/// kill in [`terminate`] remains the fallback.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Kill and reap a child that will not be awaited normally.
///
/// On Unix the child's process group is signalled first so a helper process
/// holding the inherited pipes cannot outlive the deadline; the child itself
/// leads that group by construction.
fn terminate(child: &mut Child) {
    #[cfg(unix)]
    kill_process_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// Collapse whitespace/control characters in stderr and cap its length.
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
    use std::fs;
    use std::sync::atomic::AtomicU64;
    #[cfg(unix)]
    use std::sync::{Mutex, MutexGuard};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    /// Serializes tests that write and execute fake script binaries.
    ///
    /// Parallel test threads fork while another test may hold a write
    /// descriptor to its script; the child inherits that descriptor until
    /// exec, so executing the script can fail with ETXTBSY ("Text file busy").
    #[cfg(unix)]
    static SCRIPT_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[cfg(unix)]
    fn exclusive_script_test() -> MutexGuard<'static, ()> {
        SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A temporary directory removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("local-providers-test-{}-{id}", std::process::id()));
            fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Write a fake `llama-completion` script and return its path.
    #[cfg(unix)]
    fn fake_binary(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let path = dir.join("llama-completion");
        let contents = format!("#!/bin/sh\n{body}\n");
        fs::write(&path, contents).expect("write script");
        let mut permissions = fs::metadata(&path).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&path, permissions).expect("chmod script");
        path
    }

    fn model_file(dir: &Path) -> PathBuf {
        let path = dir.join("model.gguf");
        fs::write(&path, b"GGUF").expect("write model");
        path
    }

    #[cfg(unix)]
    #[test]
    fn a_completion_is_trimmed_and_the_end_marker_removed() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "printf 'مرحبا بكم [end of text]\\n\\n\\n'");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let translated = provider
            .translate_text("Hello world", "ar")
            .expect("fake completion answers");

        assert_eq!(translated, "مرحبا بكم");
        assert_eq!(provider.id(), "llama-completion");
    }

    #[cfg(unix)]
    #[test]
    fn the_arguments_name_the_model_single_turn_mode_and_prompt() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let log = dir.path().join("args.txt");
        let model = model_file(dir.path());
        let binary = fake_binary(
            dir.path(),
            &format!(
                "printf '%s\\0' \"$@\" > '{}'\nprintf 'translated [end of text]\\n'",
                log.display()
            ),
        );
        let provider = LlamaCompletion::new(binary)
            .with_model(&model)
            .expect("model exists");

        let translated = provider
            .translate_text("The quick brown fox", "ar")
            .expect("fake completion answers");
        assert_eq!(translated, "translated");

        let log_bytes = read_capped(
            fs::File::open(&log).expect("open args log"),
            MAX_OUTPUT_BYTES,
        )
        .expect("read args log")
        .data;
        let recorded = String::from_utf8(log_bytes).expect("utf-8 args log");
        let args: Vec<&str> = recorded
            .split('\0')
            .filter(|argument| !argument.is_empty())
            .collect();
        assert_eq!(args.first().copied(), Some("-m"));
        assert_eq!(args.get(1).copied(), Some(model.to_str().unwrap()));
        assert!(args.contains(&"--single-turn"), "{args:?}");
        assert!(args.contains(&"--no-display-prompt"), "{args:?}");
        assert!(args.contains(&"--no-escape"), "{args:?}");
        assert!(!args.contains(&"--log-disable"), "{args:?}");
        let prompt = args
            .iter()
            .position(|arg| *arg == "-p")
            .and_then(|index| args.get(index + 1))
            .expect("prompt argument");
        assert!(prompt.contains("into Arabic"), "{prompt}");
        assert!(prompt.contains("The quick brown fox"), "{prompt}");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_run_is_an_operation_error_with_the_stderr_excerpt() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "printf 'model file is corrupt\\n' >&2\nexit 3");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("non-zero exit fails");
        match error {
            Error::Operation(message) => {
                assert!(message.contains("failed"), "{message}");
                assert!(message.contains("model file is corrupt"), "{message}");
            }
            other => panic!("expected Operation, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_empty_completion_is_refused() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "printf ' [end of text]\\n'");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("no text is not a translation");
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("no text")),
            "{error:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn invalid_utf8_output_is_refused() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "printf '\\377\\376'");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("invalid bytes are not a translation");
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("UTF-8")),
            "{error:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_hanging_process_times_out_and_is_killed() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "sleep 5");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists")
            .with_timeout(Duration::from_millis(150));

        let started = Instant::now();
        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("a hang times out");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "timeout should stop the child promptly"
        );
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("timed out")),
            "{error:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_run_stops_before_spawning_or_mid_run() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "sleep 5");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let cancel = Cancel::new();
        cancel.cancel();
        let error = provider
            .translate_text_cancellable("Hello", "ar", Some(&cancel))
            .expect_err("an already cancelled flag stops the run");
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("cancelled")),
            "{error:?}"
        );

        let cancel = Cancel::new();
        let flag = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            flag.cancel();
        });
        let started = Instant::now();
        let error = provider
            .translate_text_cancellable("Hello", "ar", Some(&cancel))
            .expect_err("a mid-run cancel stops the run");
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("cancelled")),
            "{error:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn runaway_output_is_capped() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "head -c 200000 /dev/zero | tr '\\0' 'x'");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists")
            .with_timeout(Duration::from_secs(5));

        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("oversized output is refused");
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("exceeded")),
            "{error:?}"
        );
    }

    #[test]
    fn a_missing_model_or_binary_is_not_available() {
        let provider = LlamaCompletion::new("/nonexistent/llama-completion");
        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("no model is configured");
        assert!(matches!(error, Error::NotAvailable(_)), "{error:?}");

        let dir = TempDir::new();
        let provider = LlamaCompletion::new(dir.path().join("missing-binary"))
            .with_model(model_file(dir.path()))
            .expect("model exists");
        let error = provider
            .translate_text("Hello", "ar")
            .expect_err("the binary is missing");
        assert!(matches!(error, Error::NotAvailable(_)), "{error:?}");
    }

    #[test]
    fn with_model_rejects_a_missing_file() {
        let dir = TempDir::new();
        let error = LlamaCompletion::new("llama-completion")
            .with_model(dir.path().join("missing.gguf"))
            .expect_err("missing model is refused");
        assert!(matches!(error, Error::NotAvailable(_)), "{error:?}");
    }

    #[cfg(unix)]
    #[test]
    fn blank_text_is_returned_without_running_the_model() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "exit 99");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        assert_eq!(
            provider.translate_text("  \n\t ", "ar").expect("blank cue"),
            ""
        );
    }

    #[cfg(unix)]
    #[test]
    fn oversized_text_nul_bytes_and_invalid_languages_are_refused() {
        let _exclusive = exclusive_script_test();
        let dir = TempDir::new();
        let binary = fake_binary(dir.path(), "printf 'should not run'");
        let provider = LlamaCompletion::new(binary)
            .with_model(model_file(dir.path()))
            .expect("model exists");

        let too_long = "a".repeat(MAX_INPUT_BYTES + 1);
        let error = provider
            .translate_text(&too_long, "ar")
            .expect_err("oversized cue");
        assert!(
            matches!(&error, Error::Operation(message) if message.contains("limit")),
            "{error:?}"
        );

        let error = provider.translate_text("a\0b", "ar").expect_err("NUL byte");
        assert!(matches!(error, Error::Operation(_)), "{error:?}");

        for language in ["", "ar arabic", "-l", "ar;rm", "عربي"] {
            let error = provider
                .translate_text("Hello", language)
                .expect_err("invalid language");
            assert!(
                matches!(&error, Error::Operation(message) if message.contains("invalid target language")),
                "{language:?} -> {error:?}"
            );
        }
    }

    #[test]
    fn language_labels_are_human_readable() {
        assert_eq!(language_label("ar"), "Arabic");
        assert_eq!(language_label("ar-EG"), "Arabic (ar-EG)");
        assert_eq!(language_label("pt-BR"), "Portuguese (pt-BR)");
        assert_eq!(language_label("xx"), "xx");
        assert_eq!(language_label("xx-YY"), "xx-YY");
    }
}
