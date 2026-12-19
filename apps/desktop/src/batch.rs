//! The batch converter: plan a set of inputs to outputs, then convert them.
//!
//! Planning is separated from execution so every rule - a missing input, an
//! unknown target format, two inputs that would write the same output - is
//! testable without a window, and a run reports one outcome per file instead
//! of stopping at the first failure.
//!
//! # Semantics
//!
//! The naming rules follow the CLI's batch mode: an output is the input stem
//! plus the writer extension, inside the chosen output folder, and two inputs
//! that would write the same path are rejected before anything is written.
//! With [`BatchTarget::Keep`] each file keeps the extension it came in as, so
//! the document's own writer is used; with [`BatchTarget::Format`] the target
//! is resolved by name first and extension second, exactly as `--to` is.
//!
//! # Safety
//!
//! An existing output is skipped unless the caller asked to overwrite, an
//! input is never converted onto itself, reads are bounded by the document
//! loader's cap, and each file is written through a temporary file and a
//! rename so a crash leaves the old file or the new one, never half of each.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use subtitle_formats::{BinaryFormatRegistry, FormatRegistry};

use crate::document::{Document, DocumentError};
use crate::fsutil::write_atomic;

/// What the batch writes: each file's own format, or one chosen format.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BatchTarget {
    /// Keep the extension each input came in as.
    #[default]
    Keep,
    /// Convert every file to this format spec (a name or an extension).
    Format(String),
}

impl BatchTarget {
    /// Parse the panel's text: an empty spec keeps each file's format.
    pub fn parse(spec: &str) -> Self {
        let spec = spec.trim();
        if spec.is_empty() {
            Self::Keep
        } else {
            Self::Format(spec.to_string())
        }
    }
}

/// One input and the output path chosen for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchJob {
    /// The file to read.
    pub input: PathBuf,
    /// The file to write.
    pub output: PathBuf,
}

/// Why a batch could not be planned.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BatchError {
    #[error("add at least one input file")]
    NoInputs,

    #[error("{0} is not a file")]
    NotAFile(PathBuf),

    #[error("{0} has no extension to keep; choose a target format instead")]
    NoExtension(PathBuf),

    #[error("\"{0}\" is not a known format")]
    UnknownFormat(String),

    #[error("{0} is not a directory")]
    OutputNotDirectory(PathBuf),

    #[error("{output} would be written twice, from {first} and from {second}")]
    Collision {
        output: PathBuf,
        first: PathBuf,
        second: PathBuf,
    },

    #[error("{0}")]
    Task(String),
}

/// Why one file was skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchSkip {
    /// The output already exists and the run may not replace it.
    OutputExists,
    /// The output is the input, so converting would rewrite the source.
    SameFile,
}

/// Why one file failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchFailure {
    /// The file could not be read.
    Read(String),
    /// No registered format recognised it.
    NotDetected,
    /// A reader recognised it but could not parse it.
    Load { format: String, message: String },
    /// A writer could not serialize it.
    Save { format: String, message: String },
    /// The output could not be written.
    Write(String),
}

impl From<DocumentError> for BatchFailure {
    fn from(error: DocumentError) -> Self {
        match error {
            DocumentError::Read(message) => Self::Read(message),
            DocumentError::Write(message) => Self::Write(message),
            DocumentError::NotDetected => Self::NotDetected,
            DocumentError::Load { format, message } => Self::Load { format, message },
            DocumentError::Save { format, message } => Self::Save { format, message },
        }
    }
}

/// What happened to one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchOutcome {
    /// Written: the output path and how many cues it holds.
    Converted {
        input: PathBuf,
        output: PathBuf,
        cues: usize,
    },
    /// Left alone, with the reason.
    Skipped {
        input: PathBuf,
        output: PathBuf,
        reason: BatchSkip,
    },
    /// Not written, with the reason.
    Failed {
        input: PathBuf,
        output: PathBuf,
        reason: BatchFailure,
    },
}

/// Every outcome of one run, in input order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchReport {
    /// One entry per planned file.
    pub outcomes: Vec<BatchOutcome>,
}

impl BatchReport {
    /// How many files were written.
    pub fn converted(&self) -> usize {
        self.count(|outcome| matches!(outcome, BatchOutcome::Converted { .. }))
    }

    /// How many files were left alone.
    pub fn skipped(&self) -> usize {
        self.count(|outcome| matches!(outcome, BatchOutcome::Skipped { .. }))
    }

    /// How many files failed.
    pub fn failed(&self) -> usize {
        self.count(|outcome| matches!(outcome, BatchOutcome::Failed { .. }))
    }

    fn count(&self, matches: impl Fn(&BatchOutcome) -> bool) -> usize {
        self.outcomes
            .iter()
            .filter(|outcome| matches(outcome))
            .count()
    }
}

/// Resolve a target spec to the extension a writer would use.
///
/// Exact names win over extensions because several formats share `.sub`,
/// `.txt` or `.stl`; `ssa` and `dfxp` are aliases for the ASSA and TTML
/// writers, matching the CLI and the desktop Save-As dialog.
pub fn resolve_extension(spec: &str) -> Option<String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let bare = spec.strip_prefix('.').unwrap_or(spec);

    for format in FormatRegistry::all() {
        if format.name().eq_ignore_ascii_case(spec) || format.name().eq_ignore_ascii_case(bare) {
            return Some(format.extension().to_string());
        }
    }
    for format in BinaryFormatRegistry::all() {
        if format.name().eq_ignore_ascii_case(spec) || format.name().eq_ignore_ascii_case(bare) {
            return Some(format.extension().to_string());
        }
    }

    let extension = canonical_extension(bare);
    for format in BinaryFormatRegistry::all() {
        if format.extension().eq_ignore_ascii_case(&extension) {
            return Some(format.extension().to_string());
        }
    }
    for format in FormatRegistry::all() {
        if format.extension().eq_ignore_ascii_case(&extension) {
            return Some(format.extension().to_string());
        }
    }
    None
}

/// The desktop's `.ssa`/`.dfxp` aliases, as the CLI canonicalizes them.
fn canonical_extension(extension: &str) -> String {
    match extension.to_ascii_lowercase().as_str() {
        "ssa" => "ass".to_string(),
        "dfxp" => "ttml".to_string(),
        other => other.to_string(),
    }
}

/// Build the batch plan, rejecting missing inputs, unknown formats and
/// output collisions before any file is written.
pub fn plan_jobs(
    inputs: &[PathBuf],
    output: &Path,
    target: &BatchTarget,
) -> Result<Vec<BatchJob>, BatchError> {
    if inputs.is_empty() {
        return Err(BatchError::NoInputs);
    }
    if output.exists() && !output.is_dir() {
        return Err(BatchError::OutputNotDirectory(output.to_path_buf()));
    }
    let fixed_extension = match target {
        BatchTarget::Keep => None,
        BatchTarget::Format(spec) => {
            Some(resolve_extension(spec).ok_or_else(|| BatchError::UnknownFormat(spec.clone()))?)
        }
    };

    let mut jobs = Vec::with_capacity(inputs.len());
    for input in inputs {
        let metadata = std::fs::metadata(input).map_err(|_| BatchError::NotAFile(input.clone()))?;
        if !metadata.is_file() {
            return Err(BatchError::NotAFile(input.clone()));
        }
        let stem = input
            .file_stem()
            .ok_or_else(|| BatchError::NotAFile(input.clone()))?;
        let extension = match &fixed_extension {
            Some(extension) => extension.clone(),
            None => input
                .extension()
                .and_then(OsStr::to_str)
                .filter(|extension| !extension.is_empty())
                .map(str::to_string)
                .ok_or_else(|| BatchError::NoExtension(input.clone()))?,
        };
        let mut name = stem.to_os_string();
        name.push(".");
        name.push(&extension);
        jobs.push(BatchJob {
            input: input.clone(),
            output: output.join(name),
        });
    }

    let mut seen: HashMap<&Path, &Path> = HashMap::new();
    for job in &jobs {
        if let Some(first) = seen.insert(&job.output, &job.input) {
            return Err(BatchError::Collision {
                output: job.output.clone(),
                first: first.to_path_buf(),
                second: job.input.clone(),
            });
        }
    }
    Ok(jobs)
}

/// Plan and run one batch: the single entry point a background task calls.
pub fn run_plan(
    inputs: &[PathBuf],
    output: &Path,
    target: &BatchTarget,
    overwrite: bool,
) -> Result<BatchReport, BatchError> {
    let jobs = plan_jobs(inputs, output, target)?;
    Ok(run(&jobs, overwrite))
}

/// Convert every job, collecting one outcome per file.
///
/// A failure is recorded and the run continues: the report is the point, so
/// one unreadable file never hides the fate of the others.
pub fn run(jobs: &[BatchJob], overwrite: bool) -> BatchReport {
    BatchReport {
        outcomes: jobs.iter().map(|job| convert_one(job, overwrite)).collect(),
    }
}

fn convert_one(job: &BatchJob, overwrite: bool) -> BatchOutcome {
    let input = job.input.clone();
    let output = job.output.clone();
    if same_file(&input, &output) {
        return BatchOutcome::Skipped {
            input,
            output,
            reason: BatchSkip::SameFile,
        };
    }
    if output.exists() && !overwrite {
        return BatchOutcome::Skipped {
            input,
            output,
            reason: BatchSkip::OutputExists,
        };
    }

    let document = match Document::load(&input) {
        Ok(document) => document,
        Err(error) => {
            return BatchOutcome::Failed {
                input,
                output,
                reason: error.into(),
            };
        }
    };
    let cues = document.paragraph_count();
    let bytes = match document.serialize_for(&output) {
        Ok(bytes) => bytes,
        Err(error) => {
            return BatchOutcome::Failed {
                input,
                output,
                reason: error.into(),
            };
        }
    };
    // Re-checked after the read, like the CLI: the file could have appeared
    // while this entry was being converted, and an unasked-for overwrite is
    // exactly what the check exists to prevent.
    if output.exists() && !overwrite {
        return BatchOutcome::Skipped {
            input,
            output,
            reason: BatchSkip::OutputExists,
        };
    }
    match write_atomic(&output, &bytes) {
        Ok(()) => BatchOutcome::Converted {
            input,
            output,
            cues,
        },
        Err(error) => BatchOutcome::Failed {
            input,
            output,
            reason: BatchFailure::Write(error.to_string()),
        },
    }
}

/// True when the two paths name the same existing file, or the same spelling.
fn same_file(first: &Path, second: &Path) -> bool {
    if first == second {
        return true;
    }
    match (std::fs::canonicalize(first), std::fs::canonicalize(second)) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nHello, world!\n\n2\n00:00:04,000 --> 00:00:06,000\nSecond cue\n";

    fn write_srt(directory: &Path, name: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, SRT).expect("the fixture is written");
        path
    }

    /// Read a converted file as text.
    ///
    /// Unbounded `fs::read`/`read_to_string` are disallowed by the workspace
    /// input policy, so the test goes through the same capped reader as the
    /// rest of the shell; these are files the test wrote itself.
    fn read_text(path: &Path) -> String {
        let bytes = crate::fsutil::read_capped(path, crate::fsutil::MAX_STATE_BYTES)
            .expect("the file reads");
        String::from_utf8(bytes).expect("the file is UTF-8")
    }

    #[test]
    fn an_empty_input_list_is_refused() {
        let directory = tempfile::tempdir().expect("a temp directory");
        assert_eq!(
            plan_jobs(&[], directory.path(), &BatchTarget::Keep),
            Err(BatchError::NoInputs)
        );
    }

    #[test]
    fn a_missing_or_directory_input_is_refused_before_anything_is_planned() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let missing = directory.path().join("missing.srt");
        assert_eq!(
            plan_jobs(
                std::slice::from_ref(&missing),
                directory.path(),
                &BatchTarget::Keep
            ),
            Err(BatchError::NotAFile(missing))
        );
        let nested = directory.path().join("nested");
        std::fs::create_dir(&nested).expect("the directory is made");
        assert_eq!(
            plan_jobs(
                std::slice::from_ref(&nested),
                directory.path(),
                &BatchTarget::Keep
            ),
            Err(BatchError::NotAFile(nested))
        );
    }

    #[test]
    fn an_output_that_is_a_file_is_refused() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = write_srt(directory.path(), "one.srt");
        let output = directory.path().join("not-a-folder");
        std::fs::write(&output, b"x").expect("the file is written");
        assert_eq!(
            plan_jobs(&[input], &output, &BatchTarget::Keep),
            Err(BatchError::OutputNotDirectory(output))
        );
    }

    #[test]
    fn an_unknown_target_format_is_refused() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = write_srt(directory.path(), "one.srt");
        assert_eq!(
            plan_jobs(
                &[input],
                directory.path(),
                &BatchTarget::Format("not-a-format".to_string())
            ),
            Err(BatchError::UnknownFormat("not-a-format".to_string()))
        );
    }

    #[test]
    fn a_target_resolves_by_name_then_by_extension_with_aliases() {
        assert_eq!(resolve_extension("SubRip").as_deref(), Some("srt"));
        assert_eq!(resolve_extension(" .SRT ").as_deref(), Some("srt"));
        assert_eq!(resolve_extension("vtt").as_deref(), Some("vtt"));
        assert_eq!(resolve_extension("ssa").as_deref(), Some("ass"));
        assert_eq!(resolve_extension("dfxp").as_deref(), Some("ttml"));
        assert_eq!(resolve_extension(""), None);
        assert_eq!(resolve_extension("nonsense"), None);
    }

    #[test]
    fn outputs_are_named_after_the_stem_with_the_target_extension() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first = write_srt(directory.path(), "first.srt");
        let second = write_srt(directory.path(), "second.srt");
        let output = directory.path().join("out");

        let jobs = plan_jobs(
            &[first.clone(), second.clone()],
            &output,
            &BatchTarget::Format("vtt".to_string()),
        )
        .expect("the plan builds");
        assert_eq!(
            jobs,
            vec![
                BatchJob {
                    input: first,
                    output: output.join("first.vtt"),
                },
                BatchJob {
                    input: second,
                    output: output.join("second.vtt"),
                },
            ]
        );
    }

    #[test]
    fn keeping_each_format_keeps_each_input_extension() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let srt = write_srt(directory.path(), "one.srt");
        let vtt = directory.path().join("two.vtt");
        std::fs::write(&vtt, "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n")
            .expect("the fixture is written");

        let jobs =
            plan_jobs(&[srt, vtt], directory.path(), &BatchTarget::Keep).expect("the plan builds");
        assert_eq!(jobs[0].output, directory.path().join("one.srt"));
        assert_eq!(jobs[1].output, directory.path().join("two.vtt"));
    }

    #[test]
    fn an_extensionless_input_cannot_be_kept() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("no-extension");
        std::fs::write(&input, SRT).expect("the fixture is written");
        assert_eq!(
            plan_jobs(
                std::slice::from_ref(&input),
                directory.path(),
                &BatchTarget::Keep
            ),
            Err(BatchError::NoExtension(input))
        );
    }

    #[test]
    fn two_inputs_that_would_write_the_same_output_are_rejected() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first_dir = directory.path().join("a");
        let second_dir = directory.path().join("b");
        std::fs::create_dir_all(&first_dir).expect("the directory is made");
        std::fs::create_dir_all(&second_dir).expect("the directory is made");
        let first = write_srt(&first_dir, "same.srt");
        let second = write_srt(&second_dir, "same.srt");

        let error = plan_jobs(
            &[first.clone(), second.clone()],
            directory.path(),
            &BatchTarget::Format("vtt".to_string()),
        )
        .expect_err("the collision is refused");
        assert_eq!(
            error,
            BatchError::Collision {
                output: directory.path().join("same.vtt"),
                first,
                second,
            }
        );
    }

    #[test]
    fn a_run_converts_every_file_and_reports_one_outcome_each() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first = write_srt(directory.path(), "first.srt");
        let second = write_srt(directory.path(), "second.srt");
        let output = directory.path().join("out");

        let report = run_plan(
            &[first.clone(), second.clone()],
            &output,
            &BatchTarget::Format("vtt".to_string()),
            false,
        )
        .expect("the batch runs");

        assert_eq!(report.converted(), 2);
        assert_eq!(report.skipped(), 0);
        assert_eq!(report.failed(), 0);
        assert_eq!(
            report.outcomes,
            vec![
                BatchOutcome::Converted {
                    input: first,
                    output: output.join("first.vtt"),
                    cues: 2,
                },
                BatchOutcome::Converted {
                    input: second,
                    output: output.join("second.vtt"),
                    cues: 2,
                },
            ]
        );
        let written = read_text(&output.join("first.vtt"));
        assert!(written.starts_with("WEBVTT"), "{written}");
        assert!(written.contains("Hello, world!"), "{written}");
    }

    #[test]
    fn keeping_each_format_writes_the_same_format_back() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = write_srt(directory.path(), "one.srt");
        let output = directory.path().join("out");

        let report = run_plan(
            std::slice::from_ref(&input),
            &output,
            &BatchTarget::Keep,
            false,
        )
        .expect("the batch runs");
        assert_eq!(report.converted(), 1);
        let written = read_text(&output.join("one.srt"));
        assert!(written.contains("Hello, world!"), "{written}");
        assert!(
            written.starts_with("1\n"),
            "the SRT numbering is kept: {written}"
        );
    }

    #[test]
    fn an_existing_output_is_skipped_unless_overwriting() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = write_srt(directory.path(), "one.srt");
        let output = directory.path().join("out");
        std::fs::create_dir_all(&output).expect("the directory is made");
        let existing = output.join("one.vtt");
        std::fs::write(&existing, "old").expect("the old file is written");

        let report = run_plan(
            std::slice::from_ref(&input),
            &output,
            &BatchTarget::Format("vtt".to_string()),
            false,
        )
        .expect("the batch runs");
        assert_eq!(report.skipped(), 1);
        assert_eq!(
            report.outcomes,
            vec![BatchOutcome::Skipped {
                input: input.clone(),
                output: existing.clone(),
                reason: BatchSkip::OutputExists,
            }]
        );
        assert_eq!(read_text(&existing), "old");

        let report = run_plan(
            &[input],
            &output,
            &BatchTarget::Format("vtt".to_string()),
            true,
        )
        .expect("the batch runs");
        assert_eq!(report.converted(), 1);
        assert!(read_text(&existing).starts_with("WEBVTT"));
    }

    #[test]
    fn converting_a_file_onto_itself_is_skipped_even_when_overwriting() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = write_srt(directory.path(), "one.srt");

        let report = run_plan(
            std::slice::from_ref(&input),
            directory.path(),
            &BatchTarget::Keep,
            true,
        )
        .expect("the batch runs");
        assert_eq!(
            report.outcomes,
            vec![BatchOutcome::Skipped {
                input: input.clone(),
                output: input.clone(),
                reason: BatchSkip::SameFile,
            }]
        );
        assert_eq!(read_text(&input), SRT, "the source is untouched");
    }

    #[test]
    fn a_failure_is_reported_per_file_and_the_rest_still_convert() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let good = write_srt(directory.path(), "good.srt");
        let bad = directory.path().join("bad.srt");
        std::fs::write(&bad, b"this is not a subtitle at all").expect("the fixture is written");
        let output = directory.path().join("out");

        let report = run_plan(
            &[bad.clone(), good],
            &output,
            &BatchTarget::Format("vtt".to_string()),
            false,
        )
        .expect("the batch runs");
        assert_eq!(report.converted(), 1);
        assert_eq!(report.failed(), 1);
        assert!(matches!(
            &report.outcomes[0],
            BatchOutcome::Failed {
                input,
                reason: BatchFailure::NotDetected,
                ..
            } if input == &bad
        ));
        assert!(matches!(
            &report.outcomes[1],
            BatchOutcome::Converted { .. }
        ));
    }

    #[test]
    fn an_input_deleted_after_planning_fails_without_stopping_the_run() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first = write_srt(directory.path(), "first.srt");
        let second = write_srt(directory.path(), "second.srt");
        let jobs = plan_jobs(
            &[first.clone(), second],
            &directory.path().join("out"),
            &BatchTarget::Format("vtt".to_string()),
        )
        .expect("the plan builds");
        std::fs::remove_file(&first).expect("the input is removed");

        let report = run(&jobs, false);
        assert_eq!(report.converted(), 1);
        assert!(matches!(
            &report.outcomes[0],
            BatchOutcome::Failed {
                reason: BatchFailure::Read(_),
                ..
            }
        ));
    }

    #[test]
    fn a_report_counts_only_its_own_kinds() {
        let report = BatchReport {
            outcomes: vec![
                BatchOutcome::Converted {
                    input: PathBuf::from("a.srt"),
                    output: PathBuf::from("a.vtt"),
                    cues: 1,
                },
                BatchOutcome::Skipped {
                    input: PathBuf::from("b.srt"),
                    output: PathBuf::from("b.vtt"),
                    reason: BatchSkip::OutputExists,
                },
                BatchOutcome::Failed {
                    input: PathBuf::from("c.srt"),
                    output: PathBuf::from("c.vtt"),
                    reason: BatchFailure::NotDetected,
                },
            ],
        };
        assert_eq!(report.converted(), 1);
        assert_eq!(report.skipped(), 1);
        assert_eq!(report.failed(), 1);
    }
}
