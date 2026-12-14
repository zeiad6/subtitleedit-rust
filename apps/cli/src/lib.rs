//! Batch conversion and inspection for the subtitle format registry.
//!
//! This is the real CLI backend: it loads a file through the same registries
//! the desktop uses, detects binary formats from bytes before decoding text,
//! and writes the result through the requested writer. There is no second
//! parser here, and no fallback that would label an undetected file as plain
//! text.
//!
//! # Limits
//!
//! - Inputs are capped at 64 MiB, the same ceiling the desktop loader applies.
//! - A conversion never overwrites an existing output unless `force` is set.
//! - Batch outputs are named after the input stem; two inputs that would
//!   produce the same output are rejected before any file is written.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use subtitle_formats::text::decode_lines;
use subtitle_formats::{
    BinaryFormatRegistry, BinarySubtitleFormat, FormatRegistry, Subtitle, SubtitleFormat,
};

/// The most bytes a CLI input may hold.
pub const MAX_INPUT_BYTES: u64 = 64 * 1024 * 1024;

/// A failure the CLI reports to the user.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The input could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The path that failed.
        path: PathBuf,
        /// The operating-system error.
        source: io::Error,
    },
    /// The input is larger than the cap.
    #[error("{path} is larger than {limit} bytes")]
    TooLarge {
        /// The path that failed.
        path: PathBuf,
        /// The byte cap.
        limit: u64,
    },
    /// The output could not be written.
    #[error("cannot write {path}: {source}")]
    Write {
        /// The path that failed.
        path: PathBuf,
        /// The operating-system error.
        source: io::Error,
    },
    /// No registered reader claimed the file.
    #[error("the format of {0} was not detected")]
    NotDetected(PathBuf),
    /// A detected reader rejected the file.
    #[error("{format} could not load {path}: {message}")]
    Load {
        /// The input path.
        path: PathBuf,
        /// The reader's display name.
        format: String,
        /// The reader's message.
        message: String,
    },
    /// The requested writer rejected the document.
    #[error("{format} could not serialize the document: {message}")]
    Serialize {
        /// The writer's display name.
        format: String,
        /// The writer's message.
        message: String,
    },
    /// No format matched the user's `--to` value.
    #[error("no registered format matches '{0}'")]
    UnknownFormat(String),
    /// An output would replace an existing file without `--force`.
    #[error("{0} already exists; pass --force to replace it")]
    Exists(PathBuf),
    /// The output and the input are the same file.
    #[error("the input and output are the same file: {0}")]
    SameFile(PathBuf),
    /// Two inputs would produce one output.
    #[error("both {first} and {second} would write {output}")]
    Collision {
        /// The shared output path.
        output: PathBuf,
        /// The first input.
        first: PathBuf,
        /// The second input.
        second: PathBuf,
    },
    /// More than one input needs a directory output.
    #[error("--output must be a directory when converting more than one input")]
    OutputNotDirectory(PathBuf),
    /// The single output's extension does not match the chosen writer.
    #[error("output {path} has extension '.{actual}', but --to selects '.{expected}'")]
    OutputExtension {
        /// The supplied output path.
        path: PathBuf,
        /// The writer's extension.
        expected: String,
        /// The supplied extension.
        actual: String,
    },
    /// An input path is missing or not a regular file.
    #[error("{0} is not a regular file")]
    NotAFile(PathBuf),
}

/// A loaded document and the reader that claimed it.
#[derive(Debug)]
pub struct LoadedSubtitle {
    /// The parsed document.
    pub subtitle: Subtitle,
    /// The reader's display name.
    pub format_name: String,
    /// The reader's file extension, without a dot.
    pub extension: String,
    /// Whether the reader consumed bytes rather than decoded lines.
    pub binary: bool,
    /// The detected text encoding, absent for binary formats.
    pub encoding: Option<String>,
}

/// The writer selected by `--to`.
pub struct Writer {
    kind: WriterKind,
}

enum WriterKind {
    Text(Box<dyn SubtitleFormat>),
    Binary(Box<dyn BinarySubtitleFormat>),
}

impl Writer {
    /// The writer's display name.
    pub fn name(&self) -> &str {
        match &self.kind {
            WriterKind::Text(format) => format.name(),
            WriterKind::Binary(format) => format.name(),
        }
    }

    /// The writer's file extension, without a dot.
    pub fn extension(&self) -> &str {
        match &self.kind {
            WriterKind::Text(format) => format.extension(),
            WriterKind::Binary(format) => format.extension(),
        }
    }

    /// Serialize `subtitle` into this writer's bytes.
    pub fn serialize(&self, subtitle: &Subtitle) -> Result<Vec<u8>, CliError> {
        match &self.kind {
            WriterKind::Text(format) => format
                .to_text(subtitle, String::new())
                .map(String::into_bytes)
                .map_err(|error| CliError::Serialize {
                    format: format.name().to_string(),
                    message: error.to_string(),
                }),
            WriterKind::Binary(format) => {
                format
                    .to_bytes(subtitle)
                    .map_err(|error| CliError::Serialize {
                        format: format.name().to_string(),
                        message: error.to_string(),
                    })
            }
        }
    }
}

/// Resolve a `--to` value by exact name first, then by extension.
///
/// Exact names win because several formats share `.sub`, `.txt` or `.stl`.
/// `ssa` is the alias for the ASSA writer, and `dfxp` for the TTML writer,
/// matching the desktop Save-As aliases.
pub fn writer_for(spec: &str) -> Result<Writer, CliError> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(CliError::UnknownFormat(spec.to_string()));
    }
    let bare = spec.strip_prefix('.').unwrap_or(spec);

    for format in FormatRegistry::all() {
        if format.name().eq_ignore_ascii_case(spec) || format.name().eq_ignore_ascii_case(bare) {
            return Ok(Writer {
                kind: WriterKind::Text(format),
            });
        }
    }
    for format in BinaryFormatRegistry::all() {
        if format.name().eq_ignore_ascii_case(spec) || format.name().eq_ignore_ascii_case(bare) {
            return Ok(Writer {
                kind: WriterKind::Binary(format),
            });
        }
    }

    let extension = canonical_extension(bare);
    for format in BinaryFormatRegistry::all() {
        if format.extension().eq_ignore_ascii_case(&extension) {
            return Ok(Writer {
                kind: WriterKind::Binary(format),
            });
        }
    }
    for format in FormatRegistry::all() {
        if format.extension().eq_ignore_ascii_case(&extension) {
            return Ok(Writer {
                kind: WriterKind::Text(format),
            });
        }
    }
    Err(CliError::UnknownFormat(spec.to_string()))
}

/// The extension a writer expects, with the desktop's `.ssa`/`.dfxp` aliases.
fn canonical_extension(extension: &str) -> String {
    match extension.to_ascii_lowercase().as_str() {
        "ssa" => "ass".to_string(),
        "dfxp" => "ttml".to_string(),
        other => other.to_string(),
    }
}

/// Read a file, rejecting anything above [`MAX_INPUT_BYTES`].
pub fn read_capped(path: &Path) -> Result<Vec<u8>, CliError> {
    let mut file = File::open(path).map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer).map_err(|source| CliError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if read == 0 {
            return Ok(bytes);
        }
        if bytes.len() as u64 + read as u64 > MAX_INPUT_BYTES {
            return Err(CliError::TooLarge {
                path: path.to_path_buf(),
                limit: MAX_INPUT_BYTES,
            });
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
}

/// Load a file through the binary registry first, then the text registry.
pub fn load(path: &Path) -> Result<LoadedSubtitle, CliError> {
    let bytes = read_capped(path)?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    if let Some(format) = BinaryFormatRegistry::detect_best(&bytes, &file_name) {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle_bytes(&mut subtitle, &bytes, &file_name)
            .map_err(|error| CliError::Load {
                path: path.to_path_buf(),
                format: format.name().to_string(),
                message: error.to_string(),
            })?;
        return Ok(LoadedSubtitle {
            subtitle,
            format_name: format.name().to_string(),
            extension: format.extension().to_string(),
            binary: true,
            encoding: None,
        });
    }

    let (lines, encoding) = decode_lines(&bytes);
    let format = FormatRegistry::detect_best(&lines, &file_name)
        .ok_or_else(|| CliError::NotDetected(path.to_path_buf()))?;
    let mut subtitle = Subtitle::empty();
    format
        .load_subtitle(&mut subtitle, &lines, &file_name)
        .map_err(|error| CliError::Load {
            path: path.to_path_buf(),
            format: format.name().to_string(),
            message: error.to_string(),
        })?;
    Ok(LoadedSubtitle {
        subtitle,
        format_name: format.name().to_string(),
        extension: format.extension().to_string(),
        binary: false,
        encoding: Some(encoding.to_string()),
    })
}

/// What a conversion wrote.
#[derive(Debug)]
pub struct Conversion {
    /// The number of cues in the document.
    pub cues: usize,
    /// The bytes written.
    pub bytes: usize,
}

/// Load `input`, serialize it with `writer`, and write `output` atomically.
pub fn convert(
    input: &Path,
    writer: &Writer,
    output: &Path,
    force: bool,
) -> Result<Conversion, CliError> {
    if same_file(input, output) {
        return Err(CliError::SameFile(output.to_path_buf()));
    }
    if output.exists() && !force {
        return Err(CliError::Exists(output.to_path_buf()));
    }

    let loaded = load(input)?;
    let bytes = writer.serialize(&loaded.subtitle)?;
    if output.exists() && !force {
        return Err(CliError::Exists(output.to_path_buf()));
    }
    write_atomic(output, &bytes).map_err(|source| CliError::Write {
        path: output.to_path_buf(),
        source,
    })?;
    Ok(Conversion {
        cues: loaded.subtitle.paragraphs.len(),
        bytes: bytes.len(),
    })
}

/// Write through a sibling temporary file, then rename it into place.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, bytes)?;

    if let Err(error) = fs::rename(&temporary, path) {
        // Windows cannot replace an existing file with a rename. Removing the
        // destination first is the portable fallback; a crash between the two
        // calls leaves the old file or the new one, never a half-written file.
        if fs::remove_file(path).is_err() && path.exists() {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        if let Err(second) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(second);
        }
    }
    Ok(())
}

/// True when the two paths name the same existing file, or the same spelling.
fn same_file(first: &Path, second: &Path) -> bool {
    if first == second {
        return true;
    }
    match (fs::canonicalize(first), fs::canonicalize(second)) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

/// One input and the output path chosen for it.
#[derive(Debug)]
pub struct ConversionJob {
    /// The file to read.
    pub input: PathBuf,
    /// The file to write.
    pub output: PathBuf,
}

/// Build the batch plan, rejecting missing inputs, extension mismatches and
/// output collisions before any file is written.
pub fn plan_jobs(
    inputs: &[PathBuf],
    output: &Path,
    extension: &str,
) -> Result<Vec<ConversionJob>, CliError> {
    if inputs.len() > 1 {
        if output.exists() && !output.is_dir() {
            return Err(CliError::OutputNotDirectory(output.to_path_buf()));
        }
        let mut jobs = Vec::with_capacity(inputs.len());
        for input in inputs {
            check_input(input)?;
            jobs.push(ConversionJob {
                input: input.clone(),
                output: output.join(batch_name(input, extension)?),
            });
        }
        reject_collisions(&jobs)?;
        return Ok(jobs);
    }

    let input = inputs
        .first()
        .ok_or_else(|| CliError::NotAFile(PathBuf::new()))?;
    check_input(input)?;
    let output_path = if output.is_dir() {
        output.join(batch_name(input, extension)?)
    } else {
        match output.extension().and_then(std::ffi::OsStr::to_str) {
            Some(actual) if !actual.is_empty() => {
                if canonical_extension(actual) != canonical_extension(extension) {
                    return Err(CliError::OutputExtension {
                        path: output.to_path_buf(),
                        expected: extension.to_string(),
                        actual: actual.to_string(),
                    });
                }
                output.to_path_buf()
            }
            _ => {
                let mut path = output.as_os_str().to_os_string();
                path.push(".");
                path.push(extension);
                PathBuf::from(path)
            }
        }
    };
    Ok(vec![ConversionJob {
        input: input.clone(),
        output: output_path,
    }])
}

/// The output name for a batch entry: the input stem plus the writer extension.
fn batch_name(input: &Path, extension: &str) -> Result<PathBuf, CliError> {
    let stem = input
        .file_stem()
        .ok_or_else(|| CliError::NotAFile(input.to_path_buf()))?;
    let mut name = stem.to_os_string();
    name.push(".");
    name.push(extension);
    Ok(PathBuf::from(name))
}

/// Reject two planned outputs with the same path.
fn reject_collisions(jobs: &[ConversionJob]) -> Result<(), CliError> {
    let mut seen: HashMap<&Path, &Path> = HashMap::new();
    for job in jobs {
        if let Some(first) = seen.insert(&job.output, &job.input) {
            return Err(CliError::Collision {
                output: job.output.clone(),
                first: first.to_path_buf(),
                second: job.input.clone(),
            });
        }
    }
    Ok(())
}

/// Require an existing regular file.
fn check_input(path: &Path) -> Result<(), CliError> {
    let metadata = fs::metadata(path).map_err(|_| CliError::NotAFile(path.to_path_buf()))?;
    if !metadata.is_file() {
        return Err(CliError::NotAFile(path.to_path_buf()));
    }
    Ok(())
}

/// The facts `info` prints about one file.
#[derive(Debug)]
pub struct FileInfo {
    /// The reader's display name.
    pub format_name: String,
    /// The reader's extension, without a dot.
    pub extension: String,
    /// Whether the reader consumed bytes.
    pub binary: bool,
    /// The detected text encoding, absent for binary formats.
    pub encoding: Option<String>,
    /// Total cues, including comments.
    pub cues: usize,
    /// Comment cues.
    pub comments: usize,
    /// The span from the first start to the last end, in milliseconds.
    pub duration_ms: f64,
    /// The first cue start, in milliseconds.
    pub first_start_ms: f64,
    /// The last cue end, in milliseconds.
    pub last_end_ms: f64,
}

/// "h:mm:ss.mmm" for the info report, with hours only when they are nonzero.
pub fn format_time(milliseconds: f64) -> String {
    if !milliseconds.is_finite() || milliseconds < 0.0 {
        return "00:00.000".to_string();
    }
    let total = milliseconds.round() as u64;
    let hours = total / 3_600_000;
    let minutes = total / 60_000 % 60;
    let seconds = total / 1_000 % 60;
    let millis = total % 1_000;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}.{millis:03}")
    } else {
        format!("{minutes:02}:{seconds:02}.{millis:03}")
    }
}

/// Read a file's format, cue count and time range.
pub fn inspect(path: &Path) -> Result<FileInfo, CliError> {
    let loaded = load(path)?;
    let mut first_start_ms = f64::INFINITY;
    let mut last_end_ms = f64::NEG_INFINITY;
    let mut comments = 0;
    for paragraph in &loaded.subtitle.paragraphs {
        if paragraph.is_comment {
            comments += 1;
        }
        first_start_ms = first_start_ms.min(paragraph.start_time.total_milliseconds());
        last_end_ms = last_end_ms.max(paragraph.end_time.total_milliseconds());
    }
    let (first_start_ms, last_end_ms) = if loaded.subtitle.paragraphs.is_empty() {
        (0.0, 0.0)
    } else {
        (first_start_ms, last_end_ms)
    };
    Ok(FileInfo {
        format_name: loaded.format_name,
        extension: loaded.extension,
        binary: loaded.binary,
        encoding: loaded.encoding,
        cues: loaded.subtitle.paragraphs.len(),
        comments,
        duration_ms: last_end_ms - first_start_ms,
        first_start_ms,
        last_end_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_file(path: &Path, contents: &str) {
        std::fs::write(path, contents).expect("the fixture writes");
    }

    fn text(path: &Path) -> String {
        String::from_utf8(read_capped(path).expect("the file reads")).expect("the text is UTF-8")
    }

    const SRT: &str =
        "1\n00:00:00,500 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,500\nWorld\n";

    #[test]
    fn a_writer_resolves_by_name_extension_and_alias() {
        assert_eq!(writer_for("srt").expect("srt resolves").extension(), "srt");
        assert_eq!(
            writer_for(".SRT")
                .expect("a dotted extension resolves")
                .name(),
            "SubRip"
        );
        assert_eq!(
            writer_for("SubRip").expect("a name resolves").extension(),
            "srt"
        );
        let ssa = writer_for("ssa").expect("ssa resolves");
        assert_eq!(ssa.extension(), "ass");
        let dfxp = writer_for("dfxp").expect("dfxp resolves");
        assert_eq!(dfxp.extension(), "ttml");
        assert!(writer_for("not-a-format").is_err());
    }

    #[test]
    fn a_text_file_loads_with_its_detected_format_and_encoding() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("sample.srt");
        write_file(&path, SRT);

        let loaded = load(&path).expect("the SRT loads");
        assert_eq!(loaded.format_name, "SubRip");
        assert_eq!(loaded.extension, "srt");
        assert_eq!(loaded.encoding.as_deref(), Some("utf-8"));
        assert!(!loaded.binary);
        assert_eq!(loaded.subtitle.paragraphs.len(), 2);
    }

    #[test]
    fn converting_srt_to_vtt_writes_a_real_vtt_file() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        let output = directory.path().join("sample.vtt");
        write_file(&input, SRT);

        let writer = writer_for("vtt").expect("vtt resolves");
        let conversion = convert(&input, &writer, &output, false).expect("the conversion");
        assert_eq!(conversion.cues, 2);

        let written = text(&output);
        assert!(written.starts_with("WEBVTT"));
        assert!(written.contains("Hello"));
        assert!(written.contains("00:00.000 --> 00:02.000") || written.contains("00:00:00.500"));
        assert!(
            !directory.path().join("sample.vtt.tmp").exists(),
            "the temporary file is renamed away"
        );

        let loaded = load(&output).expect("the VTT loads");
        assert_eq!(loaded.format_name, "WebVTT");
        assert_eq!(loaded.subtitle.paragraphs.len(), 2);
    }

    #[test]
    fn an_existing_output_is_not_replaced_without_force() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        let output = directory.path().join("sample.vtt");
        write_file(&input, SRT);
        let writer = writer_for("vtt").expect("vtt resolves");

        convert(&input, &writer, &output, false).expect("the first conversion");
        let changed = SRT.replace("Hello", "Changed");
        write_file(&input, &changed);
        assert!(matches!(
            convert(&input, &writer, &output, false),
            Err(CliError::Exists(_))
        ));
        convert(&input, &writer, &output, true).expect("the forced conversion");
        let written = text(&output);
        assert!(written.contains("Changed"));
    }

    #[test]
    fn an_undetected_file_reports_its_path() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("garbage.bin");
        write_file(&input, "this is not a subtitle");
        let error = load(&input).expect_err("the file is not detected");
        assert!(matches!(error, CliError::NotDetected(path) if path == input));
    }

    #[test]
    fn a_collision_is_rejected_before_writing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first = directory.path().join("one").join("same.srt");
        let second = directory.path().join("two").join("same.srt");
        std::fs::create_dir_all(first.parent().expect("a parent")).expect("the first directory");
        std::fs::create_dir_all(second.parent().expect("a parent")).expect("the second directory");
        write_file(&first, SRT);
        write_file(&second, SRT);

        let output = directory.path().join("out");
        let error = plan_jobs(&[first, second], &output, "vtt").expect_err("the outputs collide");
        assert!(matches!(error, CliError::Collision { .. }));
        assert!(!output.exists(), "planning writes nothing");
    }

    #[test]
    fn a_single_output_extension_must_match_the_writer() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        write_file(&input, SRT);
        let error = plan_jobs(&[input], &directory.path().join("out.srt"), "vtt")
            .expect_err("vtt into .srt is refused");
        assert!(matches!(error, CliError::OutputExtension { .. }));
    }

    #[test]
    fn a_single_output_without_an_extension_gets_the_writer_one() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        write_file(&input, SRT);
        let jobs = plan_jobs(&[input], &directory.path().join("out"), "vtt").expect("the plan");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].output, directory.path().join("out.vtt"));
    }

    #[test]
    fn an_existing_directory_receives_the_input_stem() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        write_file(&input, SRT);
        let output = directory.path().join("converted");
        std::fs::create_dir(&output).expect("the output directory");

        let jobs = plan_jobs(&[input], &output, "vtt").expect("the plan");
        assert_eq!(jobs[0].output, output.join("sample.vtt"));
    }

    #[test]
    fn inspect_reports_the_time_range_and_comments() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("sample.srt");
        write_file(&path, SRT);

        let info = inspect(&path).expect("the file inspects");
        assert_eq!(info.format_name, "SubRip");
        assert_eq!(info.cues, 2);
        assert_eq!(info.comments, 0);
        assert!((info.first_start_ms - 500.0).abs() < 0.5);
        assert!((info.last_end_ms - 4_500.0).abs() < 0.5);
        assert!((info.duration_ms - 4_000.0).abs() < 0.5);
    }
}
