//! Local external spell-checker adapter speaking the ispell `-a` protocol.
//!
//! Works with `enchant-2`, `hunspell` and `aspell` in pipe mode: each input
//! line is a word prefixed with `^`, and each response is one record separated
//! by a blank line (`*`/`+`/`-` for correct, `& …: suggestions` or `#` for a
//! misspelling). The workspace bundles no dictionary data.

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::SpellCheckError;

/// Maximum suggestions kept for one word.
pub const MAX_SUGGESTIONS: usize = 10;

/// Maximum stdout accepted from the backend, in bytes.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Maximum stderr kept for an error message, in bytes.
const MAX_STDERR_BYTES: usize = 8 * 1024;

/// Default wall-clock budget for one batch.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// The backend's answer for one word.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Verdict {
    /// True when the dictionary accepts the word.
    pub correct: bool,
    /// Suggested replacements, already capped at [`MAX_SUGGESTIONS`].
    pub suggestions: Vec<String>,
}

/// A dictionary that answers correctness and suggestions for a batch of words.
///
/// [`SpellChecker`](crate::SpellChecker) owns one backend and caches answers per word;
/// batching lets an external process be started once per batch instead of once per word.
pub trait DictionaryBackend {
    /// Judge `words`, returning one [`Verdict`] per input word in order.
    fn check_words(&self, words: &[String]) -> Result<Vec<Verdict>, SpellCheckError>;
}

/// An in-memory dictionary for tests and embedding.
///
/// The word set is matched exactly (case-sensitive), like a Hunspell dictionary
/// without `KEEPCASE` tricks; add every accepted spelling explicitly.
#[derive(Debug, Clone, Default)]
pub struct MemoryBackend {
    words: HashSet<String>,
    suggestions: HashMap<String, Vec<String>>,
}

impl MemoryBackend {
    /// An empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// A dictionary that accepts every word in `words`.
    pub fn from_words<I, S>(words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            words: words.into_iter().map(Into::into).collect(),
            suggestions: HashMap::new(),
        }
    }

    /// Accept `word`.
    pub fn add_word(&mut self, word: impl Into<String>) {
        self.words.insert(word.into());
    }

    /// Return these suggestions when `word` is judged.
    pub fn set_suggestions<I, S>(&mut self, word: &str, suggestions: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut seen = HashSet::new();
        let list: Vec<String> = suggestions
            .into_iter()
            .map(Into::into)
            .filter(|suggestion| seen.insert(suggestion.clone()))
            .take(MAX_SUGGESTIONS)
            .collect();
        self.suggestions.insert(word.to_string(), list);
    }

    /// True when `word` is in the accepted set.
    pub fn contains(&self, word: &str) -> bool {
        self.words.contains(word)
    }
}

impl DictionaryBackend for MemoryBackend {
    fn check_words(&self, words: &[String]) -> Result<Vec<Verdict>, SpellCheckError> {
        Ok(words
            .iter()
            .map(|word| {
                let correct = self.words.contains(word);
                let suggestions = if correct {
                    Vec::new()
                } else {
                    self.suggestions.get(word).cloned().unwrap_or_default()
                };
                Verdict {
                    correct,
                    suggestions,
                }
            })
            .collect())
    }
}

/// How one external spell checker is invoked.
#[derive(Debug, Clone)]
pub struct IspellBackend {
    binary: PathBuf,
    dictionary: String,
    dictionary_folder: Option<PathBuf>,
    timeout: Duration,
}

impl IspellBackend {
    /// Create a backend for `binary` and a dictionary name such as `en_US`.
    pub fn new(binary: impl Into<PathBuf>, dictionary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            dictionary: dictionary.into(),
            dictionary_folder: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Point the backend at a dictionary folder (`DICPATH`).
    pub fn with_dictionary_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.dictionary_folder = Some(folder.into());
        self
    }

    /// Override the wall-clock timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The configured binary path.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// The configured dictionary name.
    pub fn dictionary(&self) -> &str {
        &self.dictionary
    }

    /// The arguments for the detected tool family.
    fn arguments(&self) -> Vec<String> {
        let name = self
            .binary
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let mut args = Vec::new();
        if name.contains("aspell") {
            args.push("--encoding=utf-8".to_string());
            args.push("-a".to_string());
            args.push("-d".to_string());
            args.push(self.dictionary.clone());
            if let Some(folder) = &self.dictionary_folder {
                args.push(format!("--dict-dir={}", folder.display()));
            }
        } else {
            args.push("-a".to_string());
            args.push("-d".to_string());
            args.push(self.dictionary.clone());
        }
        args
    }

    /// Check a batch of words in one process run. The returned verdicts are in
    /// the same order as `words`.
    pub fn check_words(&self, words: &[String]) -> Result<Vec<Verdict>, SpellCheckError> {
        if words.is_empty() {
            return Ok(Vec::new());
        }
        for word in words {
            if word.is_empty() || word.contains(['\n', '\r']) {
                return Err(SpellCheckError::Backend(format!(
                    "word cannot be sent to the spell checker: {word:?}"
                )));
            }
        }
        let mut command = Command::new(&self.binary);
        command
            .args(self.arguments())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(folder) = &self.dictionary_folder {
            command.env("DICPATH", folder);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| {
            SpellCheckError::Backend(format!(
                "failed to start spell checker {}: {error}",
                self.binary.display()
            ))
        })?;
        let (stdout, stderr, timed_out) = self.communicate(&mut child, words)?;
        if timed_out {
            return Err(SpellCheckError::Backend(format!(
                "spell checker {} timed out after {} ms",
                self.binary.display(),
                self.timeout.as_millis()
            )));
        }
        if stdout.len() > MAX_OUTPUT_BYTES {
            return Err(SpellCheckError::Backend(format!(
                "spell checker output exceeded {MAX_OUTPUT_BYTES} bytes"
            )));
        }
        parse_ispell_output(&stdout, words.len(), &stderr)
    }

    fn communicate(
        &self,
        child: &mut Child,
        words: &[String],
    ) -> Result<(String, String, bool), SpellCheckError> {
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| SpellCheckError::Backend("spell checker stdin was not piped".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| SpellCheckError::Backend("spell checker stdout was not piped".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| SpellCheckError::Backend("spell checker stderr was not piped".into()))?;
        let input = words
            .iter()
            .map(|word| format!("^{word}\n"))
            .collect::<String>();
        let (sender, receiver) = mpsc::channel::<(u8, String)>();
        let mut timed_out = false;
        let result = thread::scope(|scope| -> Result<(), SpellCheckError> {
            let stdout_sender = sender.clone();
            let stdout_handle = scope.spawn(move || {
                let text = read_limited(stdout, MAX_OUTPUT_BYTES);
                let _ = stdout_sender.send((0, text));
            });
            let stderr_sender = sender.clone();
            let stderr_handle = scope.spawn(move || {
                let text = read_limited(stderr, MAX_STDERR_BYTES);
                let _ = stderr_sender.send((1, text));
            });
            let writer_handle = scope.spawn(move || {
                let mut pipe = stdin;
                let _ = pipe.write_all(input.as_bytes());
                let _ = pipe.flush();
            });

            let started = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => {}
                    Err(error) => {
                        return Err(SpellCheckError::Backend(format!(
                            "waiting for spell checker failed: {error}"
                        )));
                    }
                }
                let elapsed = started.elapsed();
                if elapsed >= self.timeout {
                    timed_out = true;
                    terminate_child(child);
                    break;
                }
                thread::sleep(POLL_INTERVAL.min(self.timeout.saturating_sub(elapsed)));
            }
            if timed_out {
                terminate_child(child);
            }
            drop(sender);
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            let _ = writer_handle.join();
            Ok(())
        });
        result?;
        let mut stdout_text = String::new();
        let mut stderr_text = String::new();
        for _ in 0..2 {
            let Ok((kind, text)) = receiver.recv_timeout(Duration::from_secs(5)) else {
                break;
            };
            if kind == 0 {
                stdout_text = text;
            } else {
                stderr_text = text;
            }
        }
        Ok((stdout_text, stderr_text, timed_out))
    }
}

impl DictionaryBackend for IspellBackend {
    fn check_words(&self, words: &[String]) -> Result<Vec<Verdict>, SpellCheckError> {
        IspellBackend::check_words(self, words)
    }
}

fn read_limited(mut stream: impl std::io::Read, limit: usize) -> String {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                let remaining = limit.saturating_add(1).saturating_sub(bytes.len());
                let take = remaining.min(read);
                bytes.extend_from_slice(&chunk[..take]);
                if bytes.len() > limit {
                    break;
                }
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn terminate_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-9", &format!("-{}", child.id())])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Parse ispell `-a` output for `expected` input words.
pub fn parse_ispell_output(
    output: &str,
    expected: usize,
    stderr: &str,
) -> Result<Vec<Verdict>, SpellCheckError> {
    let records = collect_records(output);
    if records.len() < expected {
        let detail = stderr.trim();
        let suffix = if detail.is_empty() {
            String::new()
        } else {
            format!(": {detail}")
        };
        return Err(SpellCheckError::Backend(format!(
            "spell checker returned {} response(s) for {expected} word(s){suffix}",
            records.len()
        )));
    }
    let mut verdicts = Vec::with_capacity(expected);
    for record in records.into_iter().take(expected) {
        verdicts.push(parse_record(&record)?);
    }
    Ok(verdicts)
}

fn is_record_start(line: &str) -> bool {
    matches!(line.chars().next(), Some('*' | '+' | '-' | '&' | '?' | '#'))
}

fn collect_records(output: &str) -> Vec<String> {
    let mut records: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let flush = |current: &mut Vec<&str>, records: &mut Vec<String>| {
        if !current.is_empty() {
            records.push(current.join("\n"));
            current.clear();
        }
    };
    for raw in output.lines() {
        let line = raw.trim_end_matches('\r');
        if line.starts_with("@(#)") {
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut current, &mut records);
            continue;
        }
        if is_record_start(line) {
            flush(&mut current, &mut records);
        }
        current.push(line);
    }
    flush(&mut current, &mut records);
    records
}

fn parse_record(record: &str) -> Result<Verdict, SpellCheckError> {
    let first = record.lines().next().unwrap_or_default().trim();
    if first.starts_with('*') || first.starts_with('+') || first.starts_with('-') {
        return Ok(Verdict {
            correct: true,
            suggestions: Vec::new(),
        });
    }
    if first.starts_with('#') {
        return Ok(Verdict::default());
    }
    if first.starts_with('&') || first.starts_with('?') {
        let suggestions = if let Some((_, tail)) = first.split_once(':') {
            tail.split(", ")
                .map(str::trim)
                .filter(|suggestion| !suggestion.is_empty())
                .take(MAX_SUGGESTIONS)
                .map(str::to_string)
                .collect()
        } else {
            Vec::new()
        };
        return Ok(Verdict {
            correct: false,
            suggestions,
        });
    }
    Err(SpellCheckError::Backend(format!(
        "unexpected spell checker response: {first}"
    )))
}

/// Look for a system spell checker on `PATH`, in preference order.
pub fn find_system_backend() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names = ["enchant-2", "hunspell", "aspell"];
    for directory in std::env::split_paths(&path) {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(windows)]
            {
                let candidate = directory.join(format!("{name}.exe"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Convert a list of words to lowercase keys for lookups.
pub fn lowercase_map(words: &[String]) -> HashMap<String, usize> {
    words
        .iter()
        .enumerate()
        .map(|(index, word)| (word.to_lowercase(), index))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_banner_records_and_suggestions() {
        let output = "@(#) International Ispell Version 3.1.20\n\n\
            *\n\n\
            & helo 2 0: hello, help\n\n\
            #\n\n\
            +\n\n";
        let verdicts = parse_ispell_output(output, 4, "").expect("parses");
        assert!(verdicts[0].correct);
        assert_eq!(verdicts[1].suggestions, vec!["hello", "help"]);
        assert!(!verdicts[2].correct);
        assert!(verdicts[2].suggestions.is_empty());
        assert!(verdicts[3].correct);
    }

    #[test]
    fn caps_suggestions_and_reports_short_output() {
        let output = "& w 20 0: a, b, c, d, e, f, g, h, i, j, k, l\n";
        let verdicts = parse_ispell_output(output, 1, "").expect("parses");
        assert_eq!(verdicts[0].suggestions.len(), MAX_SUGGESTIONS);
        let error = parse_ispell_output("*\n", 2, "boom").expect_err("too few");
        assert!(error.to_string().contains("boom"));
    }
}
