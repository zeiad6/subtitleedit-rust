//! Batch conversion, inspection, editing, forced alignment, local translation
//! and media track extraction for the subtitle format registry.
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
//! - Media commands are a thin layer over `video-engine`: ffprobe lists a
//!   container's tracks, ffmpeg extracts one subtitle track, and a missing
//!   tool is an error rather than an empty listing.
//! - A conversion never overwrites an existing output unless `force` is set.
//! - Batch outputs are named after the input stem; two inputs that would
//!   produce the same output are rejected before any file is written.
//! - Forced alignment goes through the `forced-alignment` crate: timed words
//!   come from whisper.cpp on the audio, never from a constant word length,
//!   and a run that measures nothing writes no file.
//! - Local translation sends each non-blank cue to `llama-completion` one at
//!   a time (`local-providers`); this CLI configures no cloud provider, so
//!   text stays on the machine and a missing local model is an error.

pub mod encoding;
pub mod lint;
pub mod settings;
pub mod spell_check;
pub mod transform;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::encoding::ConvertOptions;
use crate::transform::{ConvertTiming, ConvertTransforms};
use asr_engine::runtime::WhisperCli;
use cloud_providers::{CloudAi, cloud_error};
use local_providers::{LlamaCompletion, LocalTranslation};
use serde::Serialize;
use subtitle_engine::compare::{CellDiff, CompareOptions, CompareRowKind, Comparison, compare};
use subtitle_engine::{
    Casing, apply_casing_to_subtitle,
    repair::{RepairReport, repair},
    validation::{ValidationIssue, ValidationRules, ValidationSeverity, validate_with},
};
use subtitle_formats::text::{decode_lines, split_lines};
use subtitle_formats::{
    BinaryFormatRegistry, BinarySubtitleFormat, FormatRegistry, Subtitle, SubtitleFormat,
};
use translation_engine::{TranslationDirection, translate_subtitle_local_first};
use video_engine::tracks;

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
    /// A media tool was missing, or ffmpeg or ffprobe refused the file.
    #[error("{0}")]
    Media(String),
    /// The comparison could not be serialized as JSON.
    #[error("cannot serialize the comparison: {0}")]
    Json(String),
    /// An edit was requested with no operation selected.
    #[error("nothing to edit: pass --casing or --shift-ms")]
    NoEdit,
    /// A transcript file is not UTF-8 text.
    #[error("{path} is not UTF-8 transcript text: {message}")]
    Transcript {
        /// The transcript path.
        path: PathBuf,
        /// The UTF-8 error.
        message: String,
    },
    /// Options needed by an operation are incomplete or contradictory.
    #[error("{0}")]
    Usage(String),
    /// Forced alignment was refused or failed.
    #[error("alignment failed: {0}")]
    Alignment(String),
    /// Local translation was refused or failed.
    #[error("translation failed: {0}")]
    Translation(String),
    /// A spell-check configuration, backend or word-list failure.
    #[error("{0}")]
    SpellCheck(#[from] spellcheck::SpellCheckError),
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
    /// Whether a UTF-8 BOM (EF BB BF) was present at the start of the input
    /// and stripped during decoding. Used by `--encoding source` output to
    /// preserve BOM vs no-BOM.
    pub utf8_bom: bool,
    /// UTF-16 endianness for `--encoding source` output: `Some(true)` for
    /// little-endian, `Some(false)` for big-endian, `None` when the input is
    /// not UTF-16. Set for a UTF-16 BOM or for a no-BOM UTF-16 input found by
    /// the zero-byte sniff, so source output is written as UTF-16 with a BOM
    /// (matching the C# `Encoding.Unicode`/`BigEndianUnicode` preamble).
    pub utf16_bom: Option<bool>,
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

    /// Serialize `subtitle` into this writer's bytes, applying the C#
    /// `SaveTextFormat` policy with default options: exact `WebVTT` gets
    /// UTF-8 with BOM, exact `iTunes Timed Text` gets UTF-8 without BOM, an
    /// RTF writer gets ASCII, and everything else UTF-8 with BOM. Binary
    /// writers are unaffected.
    pub fn serialize(&self, subtitle: &Subtitle) -> Result<Vec<u8>, CliError> {
        self.serialize_encoded(
            subtitle,
            &encoding::ConvertOptions::default(),
            None,
            Some(self.extension()),
        )
    }

    /// Serialize like [`Writer::serialize`], but take the output path's
    /// extension into account for the `.rtf` ASCII rule (an extensionless
    /// path is not `.rtf`, matching C# `Path.GetExtension`).
    pub fn serialize_for_path(
        &self,
        subtitle: &Subtitle,
        output: &Path,
    ) -> Result<Vec<u8>, CliError> {
        self.serialize_encoded(
            subtitle,
            &encoding::ConvertOptions::default(),
            None,
            output.extension().and_then(std::ffi::OsStr::to_str),
        )
    }

    /// Serialize into bytes for `output`, applying the C# `SaveTextFormat`
    /// policy with `options` and `loaded` (for `--encoding source`).
    fn serialize_encoded(
        &self,
        subtitle: &Subtitle,
        options: &encoding::ConvertOptions,
        loaded: Option<&LoadedSubtitle>,
        output_extension: Option<&str>,
    ) -> Result<Vec<u8>, CliError> {
        match &self.kind {
            WriterKind::Binary(format) => {
                format
                    .to_bytes(subtitle)
                    .map_err(|error| CliError::Serialize {
                        format: format.name().to_string(),
                        message: error.to_string(),
                    })
            }
            WriterKind::Text(format) => {
                let text = format.to_text(subtitle, String::new()).map_err(|error| {
                    CliError::Serialize {
                        format: format.name().to_string(),
                        message: error.to_string(),
                    }
                })?;
                Ok(encode_text(
                    &text,
                    encoding::resolve_output_form(format.name(), output_extension, options),
                    loaded,
                ))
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
            utf8_bom: false,
            utf16_bom: None,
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
        utf8_bom: false,
        utf16_bom: None,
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

/// Load `input` with encoding options, through the binary registry first, then
/// the text registry. Binary inputs are unaffected by the options.
///
/// Text decoding precedence:
/// - Explicit `--encoding <name>` (not `source`): BOM at the start (UTF-8,
///   UTF-16LE, UTF-16BE) still determines decoding and is stripped; without
///   BOM the bytes are decoded with the selected encoding. The fallback is
///   ignored. UTF-32 BOMs are a typed error rather than silent corruption.
/// - `--encoding source` or only `--input-encoding-fallback`: BOMs first, then
///   no-BOM UTF-16 sniff, then a valid-UTF-8 check, else the fallback
///   encoding. `--encoding source` with no fallback uses the existing
///   `decode_lines` auto-detection and records BOM presence.
/// - Without `--encoding` and without fallback: existing `decode_lines`
///   behavior exactly.
pub fn load_with_encoding(
    path: &Path,
    options: &ConvertOptions,
) -> Result<LoadedSubtitle, CliError> {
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
            utf8_bom: false,
            utf16_bom: None,
        });
    }

    let has_utf8_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let has_utf16le_bom = bytes.starts_with(&[0xFF, 0xFE]);
    let has_utf16be_bom = bytes.starts_with(&[0xFE, 0xFF]);
    let has_utf32_bom =
        bytes.starts_with(&[0xFF, 0xFE, 0, 0]) || bytes.starts_with(&[0, 0, 0xFE, 0xFF]);

    if has_utf32_bom {
        return Err(CliError::Usage(
            "UTF-32 BOM input is not supported".to_string(),
        ));
    }

    let no_options = options.encoding.is_none() && options.input_encoding_fallback.is_none();
    let (lines, encoding_name, utf8_bom, utf16_bom) = if no_options {
        // Without encoding options, keep the existing `decode_lines` behavior
        // exactly (BOM handling, valid UTF-8, chardetng fallback).
        let (detected_lines, detected_encoding) = decode_lines(&bytes);
        (
            detected_lines,
            detected_encoding.to_string(),
            has_utf8_bom,
            if has_utf16le_bom {
                Some(true)
            } else if has_utf16be_bom {
                Some(false)
            } else {
                None
            },
        )
    } else {
        match encoding::decode_text_with_options(
            &bytes,
            options.encoding,
            options.input_encoding_fallback,
        ) {
            Ok(Some(detected)) => {
                let text = detected.decode(&bytes);
                let utf8_bom = matches!(detected, encoding::InputEncoding::Utf8 { bom: true });
                let utf16_bom = match detected {
                    encoding::InputEncoding::Utf16 { little_endian, .. } => Some(little_endian),
                    _ => None,
                };
                (
                    split_lines(&text),
                    detected.name().to_string(),
                    utf8_bom,
                    utf16_bom,
                )
            }
            Ok(None) => {
                // `--encoding source` with no fallback and nothing detected:
                // existing `decode_lines` auto-detection.
                let (detected_lines, detected_encoding) = decode_lines(&bytes);
                (detected_lines, detected_encoding.to_string(), false, None)
            }
            Err(error) => return Err(CliError::Usage(error.to_string())),
        }
    };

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
        encoding: Some(encoding_name),
        utf8_bom,
        utf16_bom,
    })
}

/// Encode already-serialized subtitle text according to the output form.
/// The form itself is resolved by [`encoding::resolve_output_form`] with
/// the C# `SaveTextFormat` policy.
///
/// - `Utf8WithBom`: BOM EF BB BF then UTF-8 bytes.
/// - `Utf8NoBom`: UTF-8 bytes only.
/// - `Utf16LeWithBom`: BOM FF FE then UTF-16LE bytes.
/// - `Utf16BeWithBom`: BOM FE FF then UTF-16BE bytes.
/// - `Named(enc)`: encode with `enc`; unmappable chars become `?` (C#
///   replacement fallback, not `encoding_rs` HTML numeric references).
/// - `Ascii`: every non-ASCII char becomes `?` (C# `Encoding.ASCII`).
/// - `Source`: use the encoding detected for the input (preserve UTF-8 BOM
///   vs no-BOM, UTF-16LE/BE BOM, legacy code page). For a binary input, or
///   when no input is known, write UTF-8 without BOM.
fn encode_text(text: &str, form: encoding::OutputForm, loaded: Option<&LoadedSubtitle>) -> Vec<u8> {
    match form {
        encoding::OutputForm::Utf8WithBom => {
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        encoding::OutputForm::Utf8NoBom => text.as_bytes().to_vec(),
        encoding::OutputForm::Utf16LeWithBom => {
            let mut bytes = vec![0xFF, 0xFE];
            for c in text.encode_utf16() {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
            bytes
        }
        encoding::OutputForm::Utf16BeWithBom => {
            let mut bytes = vec![0xFE, 0xFF];
            for c in text.encode_utf16() {
                bytes.extend_from_slice(&c.to_be_bytes());
            }
            bytes
        }
        encoding::OutputForm::Named(enc) => encoding::encode_with_question_replacement(enc, text),
        encoding::OutputForm::Ascii => encoding::encode_ascii(text),
        encoding::OutputForm::Source => {
            let Some(loaded) = loaded else {
                return text.as_bytes().to_vec();
            };
            if loaded.binary {
                // Binary input with --encoding source: no input text encoding
                // exists, so write text output as UTF-8 without BOM.
                return text.as_bytes().to_vec();
            }
            if loaded.utf8_bom {
                let mut bytes = vec![0xEF, 0xBB, 0xBF];
                bytes.extend_from_slice(text.as_bytes());
                return bytes;
            }
            match loaded.utf16_bom {
                Some(true) => {
                    let mut bytes = vec![0xFF, 0xFE];
                    for c in text.encode_utf16() {
                        bytes.extend_from_slice(&c.to_le_bytes());
                    }
                    return bytes;
                }
                Some(false) => {
                    let mut bytes = vec![0xFE, 0xFF];
                    for c in text.encode_utf16() {
                        bytes.extend_from_slice(&c.to_be_bytes());
                    }
                    return bytes;
                }
                None => {}
            }
            // UTF-8 without BOM: write UTF-8 bytes as-is (do not run through
            // `encoding_rs` where the UTF-8 encoder's BOM handling differs).
            if let Some(name) = &loaded.encoding
                && name.eq_ignore_ascii_case("utf-8")
            {
                return text.as_bytes().to_vec();
            }
            // Legacy code page: look up by the detected encoding name and
            // encode with `?` replacement for unmappable characters.
            if let Some(name) = &loaded.encoding
                && let Some(enc) = encoding_rs::Encoding::for_label(name.as_bytes())
            {
                return encoding::encode_with_question_replacement(enc, text);
            }
            text.as_bytes().to_vec()
        }
    }
}

impl Writer {
    /// Serialize `subtitle` into this writer's bytes, encoding text output
    /// according to `options` and the loaded input's detected encoding,
    /// applying the C# `SaveTextFormat` policy (format overrides and the
    /// `.rtf` rule use the writer's own extension here). Binary writers are
    /// unaffected by the options.
    pub fn serialize_with_encoding(
        &self,
        subtitle: &Subtitle,
        options: &ConvertOptions,
        loaded: &LoadedSubtitle,
    ) -> Result<Vec<u8>, CliError> {
        self.serialize_encoded(subtitle, options, Some(loaded), Some(self.extension()))
    }

    /// Like [`Writer::serialize_with_encoding`], but the `.rtf` ASCII rule
    /// keys off `output`'s actual extension, as C# `SaveTextFormat` does.
    pub fn serialize_with_encoding_for_path(
        &self,
        subtitle: &Subtitle,
        options: &ConvertOptions,
        loaded: &LoadedSubtitle,
        output: &Path,
    ) -> Result<Vec<u8>, CliError> {
        self.serialize_encoded(
            subtitle,
            options,
            Some(loaded),
            output.extension().and_then(std::ffi::OsStr::to_str),
        )
    }
}

/// Load `input`, apply `timing` (transforms plus `--settings` overlay values),
/// serialize it with `writer`, and write `output` atomically.
///
/// The transforms run after decoding and before serialization, in C# `seconv`
/// order (see [`ConvertTransforms::apply`]); [`ConvertTiming::limits`] and
/// [`ConvertTiming::settings_frame_rate`] carry the `--settings` overlay
/// values for `--adjust-duration` and as the default source rate for
/// `--target-fps`. Callers validate the transforms with
/// [`ConvertTransforms::validate`] first.
pub fn convert_with_transforms(
    input: &Path,
    writer: &Writer,
    output: &Path,
    force: bool,
    options: &ConvertOptions,
    timing: &ConvertTiming<'_>,
) -> Result<Conversion, CliError> {
    if same_file(input, output) {
        return Err(CliError::SameFile(output.to_path_buf()));
    }
    if output.exists() && !force {
        return Err(CliError::Exists(output.to_path_buf()));
    }

    let mut loaded = load_with_encoding(input, options)?;
    timing.transforms.apply(
        &mut loaded.subtitle,
        timing.limits,
        timing.settings_frame_rate,
    );
    let bytes =
        writer.serialize_with_encoding_for_path(&loaded.subtitle, options, &loaded, output)?;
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

/// Load `input` with `options`, serialize it with `writer`, and write
/// `output` atomically.
///
/// This is [`convert_with_transforms`] with no timing or cleanup transforms.
pub fn convert_with_options(
    input: &Path,
    writer: &Writer,
    output: &Path,
    force: bool,
    options: &ConvertOptions,
) -> Result<Conversion, CliError> {
    let transforms = ConvertTransforms::default();
    let limits = subtitle_timing::DisplayTimeLimits::default();
    let timing = ConvertTiming {
        transforms: &transforms,
        limits: &limits,
        settings_frame_rate: None,
    };
    convert_with_transforms(input, writer, output, force, options, &timing)
}

/// Load `input`, serialize it with `writer`, and write `output` atomically.
///
/// This is [`convert_with_options`] with default options, so text output
/// follows the C# `SaveTextFormat` default policy: UTF-8 with BOM, except
/// exact `WebVTT` (also BOM), exact `iTunes Timed Text` (no BOM), and a
/// `.rtf` output path (ASCII).
pub fn convert(
    input: &Path,
    writer: &Writer,
    output: &Path,
    force: bool,
) -> Result<Conversion, CliError> {
    convert_with_options(input, writer, output, force, &ConvertOptions::default())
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

/// The most detail lines one section of an edit or repair report prints.
const MAX_REPORTED_LINES: usize = 50;

/// What an `edit` pass changes in a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditOptions {
    /// Casing applied to every cue's text.
    pub casing: Option<Casing>,
    /// Milliseconds added to every start and end time; negative values move
    /// cues earlier.
    pub shift_ms: Option<i64>,
}

impl EditOptions {
    /// Whether at least one operation was selected.
    pub fn has_changes(&self) -> bool {
        self.casing.is_some() || self.shift_ms.is_some()
    }
}

/// What an `edit` pass changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditStats {
    /// Cues in the document after the pass.
    pub cues: usize,
    /// Cues whose start or end time moved.
    pub shifted: usize,
}

/// Apply `options` to `subtitle` in place.
///
/// Casing is the engine's [`apply_casing_to_subtitle`], the same rule the
/// desktop applies. A time shift clamps at zero: a cue that would start before
/// the beginning of the file starts at zero, and its end never falls before its
/// start, so a negative shift can shorten a cue but cannot invert it.
pub fn edit_subtitle(subtitle: &mut Subtitle, options: &EditOptions) -> EditStats {
    if let Some(casing) = options.casing {
        apply_casing_to_subtitle(subtitle, casing);
    }

    let mut shifted = 0;
    if let Some(shift) = options.shift_ms {
        let shift = shift as f64;
        for paragraph in &mut subtitle.paragraphs {
            let start = (paragraph.start_time.total_milliseconds + shift).max(0.0);
            let end = (paragraph.end_time.total_milliseconds + shift).max(start);
            if start != paragraph.start_time.total_milliseconds
                || end != paragraph.end_time.total_milliseconds
            {
                shifted += 1;
            }
            paragraph.start_time.total_milliseconds = start;
            paragraph.end_time.total_milliseconds = end;
        }
    }

    EditStats {
        cues: subtitle.paragraphs.len(),
        shifted,
    }
}

/// What `edit` changed and wrote.
#[derive(Debug)]
pub struct EditOutcome {
    /// The file that was read.
    pub input: PathBuf,
    /// The file that was written; equal to `input` for an in-place edit.
    pub output: PathBuf,
    /// The options that were applied.
    pub options: EditOptions,
    /// The applied changes.
    pub stats: EditStats,
    /// The writer's display name.
    pub format_name: String,
    /// The bytes written.
    pub bytes: usize,
}

impl EditOutcome {
    /// The plain-text report `edit` prints.
    pub fn render(&self) -> String {
        let mut out = format!(
            "{} -> {} [{}]\n  cues: {}\n",
            self.input.display(),
            self.output.display(),
            self.format_name,
            self.stats.cues
        );
        if let Some(casing) = self.options.casing {
            out.push_str(&format!("  casing: {}\n", casing_name(casing)));
        }
        if let Some(shift) = self.options.shift_ms {
            out.push_str(&format!(
                "  time shift: {shift:+} ms ({} cue(s) moved)\n",
                self.stats.shifted
            ));
        }
        out.push_str(&format!("  wrote: {} byte(s)\n", self.bytes));
        out
    }
}

/// The lowercase name of a casing rule, matching the `--casing` values.
fn casing_name(casing: Casing) -> &'static str {
    match casing {
        Casing::Normal => "normal",
        Casing::Upper => "upper",
        Casing::Lower => "lower",
        Casing::Title => "title",
    }
}

/// Load `input`, apply `options`, and write the result.
///
/// `output` defaults to the input itself, the in-place edit this command
/// exists for; an explicit path goes through [`plan_jobs`], so a directory or
/// a extension mismatch behaves exactly as it does for `convert`. `to`
/// defaults to the reader that detected the file, so an SRT stays SRT.
pub fn edit_file(
    input: &Path,
    output: Option<&Path>,
    to: Option<&str>,
    options: &EditOptions,
    force: bool,
) -> Result<EditOutcome, CliError> {
    if !options.has_changes() {
        return Err(CliError::NoEdit);
    }
    let mut loaded = load(input)?;
    let stats = edit_subtitle(&mut loaded.subtitle, options);
    let writer = resolve_writer(to, &loaded)?;
    let output = resolve_output(input, output, writer.extension())?;
    let bytes = writer.serialize_for_path(&loaded.subtitle, &output)?;
    write_result(input, &output, &bytes, force)?;
    Ok(EditOutcome {
        input: input.to_path_buf(),
        output,
        options: *options,
        stats,
        format_name: writer.name().to_string(),
        bytes: bytes.len(),
    })
}

/// What `repair` found, fixed and wrote.
#[derive(Debug)]
pub struct RepairOutcome {
    /// The file that was read.
    pub input: PathBuf,
    /// The file that was written; `None` under `--check`.
    pub output: Option<PathBuf>,
    /// The writer's display name; `None` under `--check`.
    pub format_name: Option<String>,
    /// Findings in the document before the repair pass.
    pub before: Vec<ValidationIssue>,
    /// What the repair pass applied and what it could not.
    pub report: RepairReport,
    /// Findings in the document after the repair pass.
    pub after: Vec<ValidationIssue>,
    /// Cues in the document after the pass.
    pub cues: usize,
    /// The bytes written; zero under `--check`.
    pub bytes: usize,
}

impl RepairOutcome {
    /// Whether the input had findings before any repair.
    pub fn had_findings(&self) -> bool {
        !self.before.is_empty()
    }

    /// The plain-text report `repair` prints.
    pub fn render(&self) -> String {
        let mut out = format!("{}\n", self.input.display());
        out.push_str(&format!(
            "  findings before: {} ({})\n",
            self.before.len(),
            summary_counts(&self.before)
        ));
        push_issue_lines(&mut out, &self.before);

        out.push_str(&format!(
            "  repairs applied: {}\n",
            self.report.applied_count()
        ));
        for repair in self.report.applied.iter().take(MAX_REPORTED_LINES) {
            out.push_str(&format!("    {}\n", repair.message()));
        }
        if self.report.applied_count() > MAX_REPORTED_LINES {
            out.push_str(&format!(
                "    ... {} more\n",
                self.report.applied_count() - MAX_REPORTED_LINES
            ));
        }

        out.push_str(&format!(
            "  unresolved: {}\n",
            self.report.unresolved_count()
        ));
        for repair in self.report.unresolved.iter().take(MAX_REPORTED_LINES) {
            out.push_str(&format!("    {}\n", repair.message()));
        }
        if self.report.unresolved_count() > MAX_REPORTED_LINES {
            out.push_str(&format!(
                "    ... {} more\n",
                self.report.unresolved_count() - MAX_REPORTED_LINES
            ));
        }

        out.push_str(&format!(
            "  findings after: {} ({})\n",
            self.after.len(),
            summary_counts(&self.after)
        ));
        match &self.output {
            Some(output) => out.push_str(&format!(
                "  wrote: {} cue(s), {} byte(s) to {}\n",
                self.cues,
                self.bytes,
                output.display()
            )),
            None => out.push_str("  --check: nothing written\n"),
        }
        out
    }
}

/// "N error(s), M warning(s)" for a finding list.
fn summary_counts(issues: &[ValidationIssue]) -> String {
    let errors = issues
        .iter()
        .filter(|issue| issue.severity() == ValidationSeverity::Error)
        .count();
    let warnings = issues.len() - errors;
    format!("{errors} error(s), {warnings} warning(s)")
}

/// Append a finding list, indented and capped at [`MAX_REPORTED_LINES`].
fn push_issue_lines(out: &mut String, issues: &[ValidationIssue]) {
    for issue in issues.iter().take(MAX_REPORTED_LINES) {
        out.push_str(&format!(
            "    [{}] {}\n",
            severity_name(issue.severity()),
            issue.message()
        ));
    }
    if issues.len() > MAX_REPORTED_LINES {
        out.push_str(&format!(
            "    ... {} more\n",
            issues.len() - MAX_REPORTED_LINES
        ));
    }
}

/// The lowercase name of a severity.
fn severity_name(severity: ValidationSeverity) -> &'static str {
    match severity {
        ValidationSeverity::Error => "error",
        ValidationSeverity::Warning => "warning",
    }
}

/// Load `input`, validate, repair and optionally write the result.
///
/// `check` stops after the in-memory pass: nothing is written and the outcome
/// carries no output. The rules are [`ValidationRules::default`], the same
/// profile the desktop checks against.
pub fn repair_file(
    input: &Path,
    output: Option<&Path>,
    to: Option<&str>,
    force: bool,
    check: bool,
) -> Result<RepairOutcome, CliError> {
    let mut loaded = load(input)?;
    let rules = ValidationRules::default();
    let before = validate_with(&loaded.subtitle, &rules);
    let report = repair(&mut loaded.subtitle, &rules);
    let after = validate_with(&loaded.subtitle, &rules);

    if check {
        return Ok(RepairOutcome {
            input: input.to_path_buf(),
            output: None,
            format_name: None,
            before,
            report,
            after,
            cues: loaded.subtitle.paragraphs.len(),
            bytes: 0,
        });
    }

    let writer = resolve_writer(to, &loaded)?;
    let output = resolve_output(input, output, writer.extension())?;
    let bytes = writer.serialize_for_path(&loaded.subtitle, &output)?;
    write_result(input, &output, &bytes, force)?;
    Ok(RepairOutcome {
        input: input.to_path_buf(),
        output: Some(output),
        format_name: Some(writer.name().to_string()),
        before,
        report,
        after,
        cues: loaded.subtitle.paragraphs.len(),
        bytes: bytes.len(),
    })
}

/// The writer named by `to`, or the one matching the detected reader.
fn resolve_writer(to: Option<&str>, loaded: &LoadedSubtitle) -> Result<Writer, CliError> {
    match to {
        Some(spec) => writer_for(spec),
        None => writer_for(&loaded.format_name),
    }
}

/// The output path: the input for an in-place edit, otherwise the planned path.
fn resolve_output(
    input: &Path,
    output: Option<&Path>,
    extension: &str,
) -> Result<PathBuf, CliError> {
    match output {
        Some(path) => Ok(plan_jobs(&[input.to_path_buf()], path, extension)?
            .remove(0)
            .output),
        None => Ok(input.to_path_buf()),
    }
}

/// Write an edited document, refusing to replace a different existing file
/// without `force`. Writing over the input itself is the in-place case and
/// needs no `force`.
fn write_result(input: &Path, output: &Path, bytes: &[u8], force: bool) -> Result<(), CliError> {
    if !same_file(input, output) && output.exists() && !force {
        return Err(CliError::Exists(output.to_path_buf()));
    }
    write_atomic(output, bytes).map_err(|source| CliError::Write {
        path: output.to_path_buf(),
        source,
    })
}

/// Options for one forced-alignment run.
#[derive(Clone, Copy, Debug)]
pub struct AlignOptions<'a> {
    /// BCP-47 language code of the transcript (for example `en` or `ar`).
    pub language: &'a str,
    /// Explicit `whisper-cli` executable; must be paired with
    /// [`AlignOptions::whisper_model`].
    pub whisper_cli: Option<&'a Path>,
    /// Explicit GGML/GGUF model file; must be paired with
    /// [`AlignOptions::whisper_cli`].
    pub whisper_model: Option<&'a Path>,
}

/// What a forced-alignment run wrote.
#[derive(Debug)]
pub struct AlignOutcome {
    /// The audio file the alignment measured.
    pub audio: PathBuf,
    /// The transcript file that supplied the text.
    pub transcript: PathBuf,
    /// The file that was written.
    pub output: PathBuf,
    /// The writer's display name.
    pub format_name: String,
    /// The language the run aligned against.
    pub language: String,
    /// The cues in the aligned subtitle.
    pub cues: usize,
    /// The bytes written.
    pub bytes: usize,
}

impl AlignOutcome {
    /// The plain-text report `align` prints.
    pub fn render(&self) -> String {
        format!(
            "{} + {} -> {} [{}]\n  language: {}\n  cues: {}\n  wrote: {} byte(s)\n",
            self.audio.display(),
            self.transcript.display(),
            self.output.display(),
            self.format_name,
            self.language,
            self.cues,
            self.bytes
        )
    }
}

/// Align a transcript file against audio and write the timed subtitle.
///
/// `to` names the output writer or extension; SubRip is used when absent.
/// Without `output` the result lands beside the audio as
/// `<stem>.aligned.<ext>`. Explicit `whisper_cli` and `whisper_model` paths
/// bypass environment discovery; when both are `None`,
/// `SUBTITLE_RUST_WHISPER_CLI` and `SUBTITLE_RUST_WHISPER_MODEL` (or
/// `whisper-cli` on `PATH`) are used. A refusal, a run that yields no
/// measured timings, or an existing output without `force` writes nothing.
pub fn align_audio(
    audio: &Path,
    transcript_path: &Path,
    output: Option<&Path>,
    to: Option<&str>,
    options: &AlignOptions<'_>,
    force: bool,
) -> Result<AlignOutcome, CliError> {
    check_input(audio)?;
    check_input(transcript_path)?;
    let writer = writer_for(to.unwrap_or("srt"))?;
    let output = match output {
        Some(path) => {
            plan_jobs(&[audio.to_path_buf()], path, writer.extension())?
                .remove(0)
                .output
        }
        None => default_aligned_output(audio, writer.extension()),
    };
    if same_file(audio, &output) || same_file(transcript_path, &output) {
        return Err(CliError::SameFile(output));
    }
    if output.exists() && !force {
        return Err(CliError::Exists(output.clone()));
    }

    let raw = read_capped(transcript_path)?;
    let transcript = String::from_utf8(raw).map_err(|error| CliError::Transcript {
        path: transcript_path.to_path_buf(),
        message: error.utf8_error().to_string(),
    })?;
    let transcript = transcript.strip_prefix('\u{feff}').unwrap_or(&transcript);
    if transcript.trim().is_empty() {
        return Err(CliError::Usage(
            "the transcript is empty; there is nothing to align".to_string(),
        ));
    }

    let subtitle = run_alignment(audio, transcript, options)?;
    let bytes = writer.serialize_for_path(&subtitle, &output)?;
    if output.exists() && !force {
        return Err(CliError::Exists(output));
    }
    write_atomic(&output, &bytes).map_err(|source| CliError::Write {
        path: output.clone(),
        source,
    })?;
    Ok(AlignOutcome {
        audio: audio.to_path_buf(),
        transcript: transcript_path.to_path_buf(),
        output,
        format_name: writer.name().to_string(),
        language: options.language.to_string(),
        cues: subtitle.paragraphs.len(),
        bytes: bytes.len(),
    })
}

/// Run the aligner with explicit tool paths or environment discovery.
fn run_alignment(
    audio: &Path,
    transcript: &str,
    options: &AlignOptions<'_>,
) -> Result<Subtitle, CliError> {
    let aligned = match (options.whisper_cli, options.whisper_model) {
        (Some(cli), Some(model)) => forced_alignment::align_with(
            &WhisperCli::new(cli),
            model,
            audio,
            transcript,
            options.language,
        ),
        (None, None) => forced_alignment::align(audio, transcript, options.language),
        _ => {
            return Err(CliError::Usage(
                "--whisper-cli and --whisper-model must be given together, or neither to use SUBTITLE_RUST_WHISPER_CLI and SUBTITLE_RUST_WHISPER_MODEL".to_string(),
            ));
        }
    };
    aligned.map_err(|error| CliError::Alignment(error.to_string()))
}

/// The default alignment output: beside the audio, with an `.aligned` suffix.
fn default_aligned_output(audio: &Path, extension: &str) -> PathBuf {
    let stem = audio
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let parent = audio.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}.aligned.{extension}"))
}

/// Options for one local-first translation run.
#[derive(Clone, Copy, Debug)]
pub struct TranslateOptions<'a> {
    /// Target language BCP-47 code (for example `ar` or `ar-EG`).
    pub target_language: &'a str,
    /// Explicit `llama-completion` executable; when `None` the provider is
    /// discovered from `SUBTITLE_RUST_LLAMA_COMPLETION` and `PATH`.
    pub llama_completion: Option<&'a Path>,
    /// Explicit GGUF model file; when `None` the provider reads
    /// `SUBTITLE_RUST_LLAMA_MODEL` at run time.
    pub llama_model: Option<&'a Path>,
}

/// What a local translation run wrote.
#[derive(Debug)]
pub struct TranslateOutcome {
    /// The file that was read.
    pub input: PathBuf,
    /// The file that was written; equal to `input` for in-place translation.
    pub output: PathBuf,
    /// The writer's display name.
    pub format_name: String,
    /// The target language code that was asked for.
    pub target_language: String,
    /// The local provider identifier.
    pub provider: String,
    /// Cues in the written document.
    pub cues: usize,
    /// Non-blank cues the local provider was asked to translate.
    pub translated: usize,
    /// The bytes written.
    pub bytes: usize,
}

impl TranslateOutcome {
    /// The plain-text report `translate` prints.
    pub fn render(&self) -> String {
        format!(
            "{} -> {} [{}]\n  target: {} via {}\n  cues: {} ({} translated)\n  wrote: {} byte(s)\n",
            self.input.display(),
            self.output.display(),
            self.format_name,
            self.target_language,
            self.provider,
            self.cues,
            self.translated,
            self.bytes
        )
    }
}

/// Translate a subtitle with a local `llama-completion` model, in place by
/// default.
///
/// The orchestration is [`translate_subtitle_local_first`] with a local
/// provider only: every non-blank cue is translated one at a time, keeping
/// its number, timings and layout, and blank cues are copied unchanged. The
/// CLI configures no cloud provider, so a local refusal that would trigger
/// the engine's cloud fallback is reported as an error instead of sending
/// text anywhere. `to_format` selects the output writer; the detected input
/// format is kept when absent. An existing output other than the input file
/// requires `force`.
pub fn translate_file(
    input: &Path,
    output: Option<&Path>,
    to_format: Option<&str>,
    options: &TranslateOptions<'_>,
    force: bool,
) -> Result<TranslateOutcome, CliError> {
    let loaded = load(input)?;
    let writer = resolve_writer(to_format, &loaded)?;
    let output = resolve_output(input, output, writer.extension())?;
    if !same_file(input, &output) && output.exists() && !force {
        return Err(CliError::Exists(output));
    }

    let provider = local_translation_provider(options.llama_completion, options.llama_model)?;
    let direction =
        TranslationDirection::new("auto".to_string(), options.target_language.to_string());
    let translated_cues = loaded
        .subtitle
        .paragraphs
        .iter()
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .count();
    let local: &dyn LocalTranslation = &provider;
    let translated =
        translate_subtitle_local_first(&loaded.subtitle, &direction, Some(local), &NoCloud)
            .map_err(|error| CliError::Translation(error.to_string()))?;
    let bytes = writer.serialize_for_path(&translated, &output)?;
    write_result(input, &output, &bytes, force)?;
    Ok(TranslateOutcome {
        input: input.to_path_buf(),
        output,
        format_name: writer.name().to_string(),
        target_language: options.target_language.to_string(),
        provider: provider.id().to_string(),
        cues: translated.paragraphs.len(),
        translated: translated_cues,
        bytes: bytes.len(),
    })
}

/// Resolve the local translation provider from explicit paths or the
/// environment.
fn local_translation_provider(
    binary: Option<&Path>,
    model: Option<&Path>,
) -> Result<LlamaCompletion, CliError> {
    let provider = match binary {
        Some(path) => LlamaCompletion::new(path),
        None => {
            LlamaCompletion::discover().map_err(|error| CliError::Translation(error.to_string()))?
        }
    };
    match model {
        Some(path) => provider
            .with_model(path)
            .map_err(|error| CliError::Translation(error.to_string())),
        None => Ok(provider),
    }
}

/// The CLI configures no cloud translation provider: the local-first engine
/// still takes a `CloudAi` for its fallback path, and this one refuses
/// without making a request.
struct NoCloud;

impl CloudAi for NoCloud {
    fn translate(
        &self,
        _subtitle: &Subtitle,
        _target_language: &str,
    ) -> Result<Subtitle, cloud_error::Error> {
        Err(cloud_error::Error::Operation(
            "no cloud provider is configured in subtitle-edit-cli; the local translator was unavailable (check --llama-completion, --llama-model, SUBTITLE_RUST_LLAMA_COMPLETION and SUBTITLE_RUST_LLAMA_MODEL)"
                .to_string(),
        ))
    }

    fn summarize(&self, _subtitle: &Subtitle) -> Result<String, cloud_error::Error> {
        Err(cloud_error::Error::Operation(
            "summarization is not configured in subtitle-edit-cli".to_string(),
        ))
    }

    fn id(&self) -> &str {
        "none"
    }
}

/// The container's tracks, in container order.
///
/// The listing is ffprobe's answer, not the analysis's: a file whose audio
/// cannot decode can still carry a readable subtitle track. A missing ffprobe
/// is reported, so a machine without it does not look like a file with no
/// tracks.
pub fn stream_list(path: &Path) -> Result<Vec<tracks::StreamInfo>, CliError> {
    if !path.is_file() {
        return Err(CliError::NotAFile(path.to_path_buf()));
    }
    tracks::stream_info(path).map_err(|error| CliError::Media(error.to_string()))
}

/// Extract one subtitle track from `input` into `output`.
///
/// The engine's refusals are the CLI's: the output may not replace the media
/// it came from, and a bitmap subtitle is refused rather than copied, because
/// reading it as text is OCR. A track that is not a subtitle track is refused
/// here, where the index and the kind the container reports are both known.
pub fn extract_subtitle_track(
    input: &Path,
    stream_index: u32,
    output: &Path,
) -> Result<(), CliError> {
    if !input.is_file() {
        return Err(CliError::NotAFile(input.to_path_buf()));
    }
    let streams = tracks::stream_info(input).map_err(|error| CliError::Media(error.to_string()))?;
    let Some(stream) = streams.iter().find(|stream| stream.index == stream_index) else {
        return Err(CliError::Media(format!(
            "the media file has no stream #{stream_index}"
        )));
    };
    if stream.kind != tracks::StreamKind::Subtitle {
        return Err(CliError::Media(format!(
            "stream #{stream_index} is {} ({}), not a subtitle track",
            stream.kind, stream.codec
        )));
    }
    tracks::extract_stream(input, stream_index, output)
        .map(|_| ())
        .map_err(|error| CliError::Media(error.to_string()))
}

/// Two loaded files and the comparison between them.
#[derive(Debug)]
pub struct FileComparison {
    /// The left (current) document.
    pub left: LoadedSubtitle,
    /// The right (reference) document.
    pub right: LoadedSubtitle,
    /// The aligned rows and counts.
    pub comparison: Comparison,
}

/// Compare two subtitle files cue by cue under `options`.
///
/// Formatting removal and the aligner's time tolerance are the engine's:
/// [`CompareOptions`] carries them straight through. Sync points are not
/// exposed on the command line; callers that need them use the engine directly.
pub fn compare_files(
    left: &Path,
    right: &Path,
    options: &CompareOptions,
) -> Result<FileComparison, CliError> {
    let left_loaded = load(left)?;
    let right_loaded = load(right)?;
    let comparison = compare(&left_loaded.subtitle, &right_loaded.subtitle, options, &[]);
    Ok(FileComparison {
        left: left_loaded,
        right: right_loaded,
        comparison,
    })
}

impl FileComparison {
    /// The plain-text report: one line per kept row, then the totals.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for row in &self.comparison.rows {
            let sync = if row.is_sync_point { " *sync" } else { "" };
            out.push_str(&format!(
                "[{}{}] L {} | R {} | differs: {}\n",
                kind_name(row.kind),
                sync,
                side_text(&self.left, row.left),
                side_text(&self.right, row.right),
                differs_text(&row.differs),
            ));
        }
        out.push_str(&format!(
            "{} aligned rows, {} difference(s), {} text difference(s)\n",
            self.comparison.all_count,
            self.comparison.difference_count,
            self.comparison.text_difference_count,
        ));
        out.push_str(&format!(
            "{} of {} word(s) changed\n",
            self.comparison.words_changed, self.comparison.total_words,
        ));
        out
    }

    /// The machine-readable report, with each row's cue data and diff flags.
    pub fn json(&self) -> Result<String, CliError> {
        let rows = self
            .comparison
            .rows
            .iter()
            .map(|row| CompareJsonRow {
                left: side_json(&self.left, row.left),
                right: side_json(&self.right, row.right),
                kind: kind_name(row.kind),
                differs: CompareJsonDiffers {
                    number: row.differs.number,
                    start_time: row.differs.start_time,
                    end_time: row.differs.end_time,
                    text: row.differs.text,
                },
                is_sync_point: row.is_sync_point,
            })
            .collect();
        let report = CompareJson {
            rows,
            all_count: self.comparison.all_count,
            difference_count: self.comparison.difference_count,
            text_difference_count: self.comparison.text_difference_count,
            total_words: self.comparison.total_words,
            words_changed: self.comparison.words_changed,
        };
        serde_json::to_string_pretty(&report).map_err(|error| CliError::Json(error.to_string()))
    }
}

/// The JSON report's shape.
#[derive(Debug, Serialize)]
pub struct CompareJson {
    rows: Vec<CompareJsonRow>,
    all_count: usize,
    difference_count: usize,
    text_difference_count: usize,
    total_words: usize,
    words_changed: usize,
}

#[derive(Debug, Serialize)]
struct CompareJsonRow {
    left: Option<CompareJsonSide>,
    right: Option<CompareJsonSide>,
    kind: &'static str,
    differs: CompareJsonDiffers,
    is_sync_point: bool,
}

#[derive(Debug, Serialize)]
struct CompareJsonSide {
    index: usize,
    number: i32,
    start_ms: f64,
    end_ms: f64,
    text: String,
}

#[derive(Debug, Serialize)]
struct CompareJsonDiffers {
    number: bool,
    start_time: bool,
    end_time: bool,
    text: bool,
}

fn kind_name(kind: CompareRowKind) -> &'static str {
    match kind {
        CompareRowKind::Same => "same",
        CompareRowKind::Changed => "changed",
        CompareRowKind::NumberOnly => "number-only",
        CompareRowKind::OnlyLeft => "only-left",
        CompareRowKind::OnlyRight => "only-right",
    }
}

fn differs_text(differs: &CellDiff) -> String {
    let mut parts = Vec::new();
    if differs.number {
        parts.push("number");
    }
    if differs.start_time {
        parts.push("start");
    }
    if differs.end_time {
        parts.push("end");
    }
    if differs.text {
        parts.push("text");
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(",")
    }
}

fn side_text(loaded: &LoadedSubtitle, index: Option<usize>) -> String {
    let Some(paragraph) = index.and_then(|index| loaded.subtitle.paragraphs.get(index)) else {
        return "(missing)".to_string();
    };
    format!(
        "#{} {} --> {} \"{}\"",
        paragraph.number,
        format_time(paragraph.start_time.total_milliseconds()),
        format_time(paragraph.end_time.total_milliseconds()),
        escape_text(&paragraph.text),
    )
}

fn side_json(loaded: &LoadedSubtitle, index: Option<usize>) -> Option<CompareJsonSide> {
    let index = index?;
    let paragraph = loaded.subtitle.paragraphs.get(index)?;
    Some(CompareJsonSide {
        index,
        number: paragraph.number,
        start_ms: paragraph.start_time.total_milliseconds(),
        end_ms: paragraph.end_time.total_milliseconds(),
        text: paragraph.text.clone(),
    })
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            _ => out.push(character),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use subtitle_engine::compare::CompareVisual;

    fn write_file(path: &Path, contents: &str) {
        std::fs::write(path, contents).expect("the fixture writes");
    }

    /// Read a fixture as text, stripping a leading UTF-8 BOM (the C#
    /// `SaveTextFormat` default writers now emit one).
    fn text(path: &Path) -> String {
        let text = String::from_utf8(read_capped(path).expect("the file reads"))
            .expect("the text is UTF-8");
        text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
    }

    fn raw_bytes(path: &Path) -> Vec<u8> {
        read_capped(path).expect("the file reads")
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

    #[test]
    fn a_stream_listing_of_a_missing_file_is_a_cli_error_not_an_empty_list() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let error =
            stream_list(&directory.path().join("absent.mp4")).expect_err("the file does not exist");
        assert!(matches!(error, CliError::NotAFile(_)), "{error:?}");
    }

    #[test]
    fn an_extraction_of_a_missing_input_is_a_cli_error() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let error = extract_subtitle_track(
            &directory.path().join("absent.mp4"),
            2,
            &directory.path().join("out.srt"),
        )
        .expect_err("the file does not exist");
        assert!(matches!(error, CliError::NotAFile(_)), "{error:?}");
    }

    /// A clip with a video track and an embedded text subtitle, built with the
    /// installed ffmpeg exactly the way a user's file would hold one.
    fn make_media_with_subtitle(directory: &Path) -> Option<PathBuf> {
        use std::process::{Command, Stdio};

        let subtitles = directory.join("embedded.srt");
        std::fs::write(
            &subtitles,
            b"1\n00:00:00,000 --> 00:00:01,000\nExtracted subtitle line\n",
        )
        .expect("the subtitle fixture writes");
        let path = directory.join("media.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:size=160x120:rate=10:duration=1",
                "-i",
                subtitles.to_str().expect("a utf-8 fixture path"),
                "-map",
                "0:v",
                "-map",
                "1:s",
                "-c:v",
                "libx264",
                "-c:s",
                "mov_text",
                "-y",
            ])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    fn tool_available(binary: &str) -> bool {
        use std::process::{Command, Stdio};
        Command::new(binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn a_container_lists_its_tracks_and_its_subtitle_extracts_as_text() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the media CLI test: ffmpeg and ffprobe are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(media) = make_media_with_subtitle(directory.path()) else {
            eprintln!("skipping the media CLI test: this ffmpeg cannot encode the clip");
            return;
        };

        let streams = stream_list(&media).expect("the container is listed");
        let subtitle = streams
            .iter()
            .find(|stream| stream.kind == tracks::StreamKind::Subtitle)
            .expect("the clip carries a subtitle track");
        assert!(tracks::is_text_subtitle(&subtitle.codec), "{subtitle:?}");

        let output = directory.path().join("extracted.srt");
        extract_subtitle_track(&media, subtitle.index, &output)
            .expect("the subtitle track extracts as text");
        let text = String::from_utf8_lossy(&read_capped(&output).expect("the extraction reads"))
            .to_string();
        assert!(text.contains("Extracted subtitle line"), "{text}");
    }

    #[test]
    fn extracting_a_video_track_is_refused_with_its_kind_named() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the media CLI test: ffmpeg and ffprobe are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(media) = make_media_with_subtitle(directory.path()) else {
            eprintln!("skipping the media CLI test: this ffmpeg cannot encode the clip");
            return;
        };

        // Stream #0 is the video track: extracting it as a subtitle is the
        // request this command refuses, and the refusal names the index and
        // the kind the container reported.
        let error = extract_subtitle_track(&media, 0, &directory.path().join("out.srt"))
            .expect_err("stream #0 is the video track");
        let message = error.to_string();
        assert!(message.contains("stream #0"), "{message}");
        assert!(message.contains("not a subtitle track"), "{message}");
    }

    #[test]
    fn comparing_two_files_reports_rows_counts_and_json() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let left = directory.path().join("left.srt");
        let right = directory.path().join("right.srt");
        write_file(&left, SRT);
        write_file(&right, &SRT.replace("World", "Changed"));

        let result =
            compare_files(&left, &right, &CompareOptions::default()).expect("the compare loads");
        assert_eq!(result.comparison.all_count, 2);
        assert_eq!(result.comparison.difference_count, 1);
        assert_eq!(result.comparison.text_difference_count, 1);

        let rendered = result.render();
        assert!(
            rendered.contains("[same] L #1 00:00.500 --> 00:02.000 \"Hello\""),
            "{rendered}"
        );
        assert!(rendered.contains("[changed]"), "{rendered}");
        assert!(rendered.contains("differs: text"), "{rendered}");
        assert!(
            rendered.contains("2 aligned rows, 1 difference(s), 1 text difference(s)"),
            "{rendered}"
        );

        let json: serde_json::Value =
            serde_json::from_str(&result.json().expect("the report serializes"))
                .expect("the report is valid JSON");
        assert_eq!(json["all_count"], 2);
        assert_eq!(json["difference_count"], 1);
        assert_eq!(json["rows"][0]["kind"], "same");
        assert_eq!(json["rows"][1]["kind"], "changed");
        assert_eq!(json["rows"][1]["left"]["text"], "World");
        assert_eq!(json["rows"][1]["differs"]["text"], true);
    }

    #[test]
    fn compare_options_filter_rows_and_tolerate_time() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let left = directory.path().join("left.srt");
        let right = directory.path().join("right.srt");
        write_file(&left, SRT);
        write_file(
            &right,
            "1\n00:00:00,505 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,500\nWorld\n",
        );

        let strict =
            compare_files(&left, &right, &CompareOptions::default()).expect("the compare loads");
        assert_eq!(strict.comparison.difference_count, 1);
        assert_eq!(strict.comparison.text_difference_count, 0);
        assert!(strict.render().contains("[changed]"));

        let tolerant = compare_files(
            &left,
            &right,
            &CompareOptions {
                ignore_time_difference_ms: 10,
                ..CompareOptions::default()
            },
        )
        .expect("the compare loads");
        assert_eq!(tolerant.comparison.difference_count, 0);
        assert_eq!(tolerant.comparison.rows[0].kind, CompareRowKind::Same);

        let text_only = compare_files(
            &left,
            &right,
            &CompareOptions {
                visual: CompareVisual::ShowOnlyDifferencesInText,
                ..CompareOptions::default()
            },
        )
        .expect("the compare loads");
        assert!(text_only.comparison.rows.is_empty());
        assert_eq!(text_only.comparison.all_count, 2);
        assert_eq!(text_only.comparison.difference_count, 1);
    }

    #[test]
    fn a_cue_on_one_side_only_renders_as_missing_on_the_other() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let left = directory.path().join("left.srt");
        let right = directory.path().join("right.srt");
        write_file(&left, SRT);
        write_file(
            &right,
            "1\n00:00:00,500 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,500\nWorld\n\n3\n00:00:05,000 --> 00:00:06,000\nExtra\n",
        );

        let result =
            compare_files(&left, &right, &CompareOptions::default()).expect("the compare loads");
        let rendered = result.render();
        assert!(rendered.contains("[only-right] L (missing)"), "{rendered}");
        assert!(rendered.contains("\"Extra\""), "{rendered}");
        assert_eq!(result.comparison.difference_count, 1);
        assert_eq!(result.comparison.text_difference_count, 1);
    }

    const SHORT_SRT: &str = "1\n00:00:00,000 --> 00:00:00,100\nToo short\n";

    #[test]
    fn editing_applies_casing_and_a_clamped_shift() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        let output = directory.path().join("edited.srt");
        write_file(&input, SRT);

        let outcome = edit_file(
            &input,
            Some(&output),
            None,
            &EditOptions {
                casing: Some(Casing::Upper),
                shift_ms: Some(-1_000),
            },
            false,
        )
        .expect("the edit writes");

        assert_eq!(outcome.stats.cues, 2);
        assert_eq!(outcome.stats.shifted, 2);
        assert_eq!(outcome.format_name, "SubRip");
        assert!(!outcome.render().contains("--check"));
        let edited = text(&output);
        assert!(edited.contains("HELLO"), "{edited}");
        assert!(edited.contains("WORLD"), "{edited}");
        // The first cue would start at -500 ms: it starts at zero instead and
        // keeps a non-negative span.
        assert!(edited.contains("00:00:00,000 --> 00:00:01,000"), "{edited}");
        assert!(edited.contains("00:00:02,000 --> 00:00:03,500"), "{edited}");
    }

    #[test]
    fn editing_in_place_keeps_the_detected_format() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        write_file(&input, SRT);

        let outcome = edit_file(
            &input,
            None,
            None,
            &EditOptions {
                casing: Some(Casing::Lower),
                shift_ms: None,
            },
            false,
        )
        .expect("the in-place edit writes");

        assert_eq!(outcome.output, input);
        assert_eq!(outcome.format_name, "SubRip");
        let edited = text(&input);
        assert!(edited.contains("hello"), "{edited}");
        assert!(edited.contains("world"), "{edited}");
        assert!(!directory.path().join("sample.srt.tmp").exists());
    }

    #[test]
    fn editing_to_another_writer_converts_the_extension() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        let output = directory.path().join("edited.vtt");
        write_file(&input, SRT);

        edit_file(
            &input,
            Some(&output),
            Some("vtt"),
            &EditOptions {
                casing: Some(Casing::Upper),
                shift_ms: None,
            },
            false,
        )
        .expect("the edit writes");

        let edited = text(&output);
        assert!(edited.starts_with("WEBVTT"), "{edited}");
        assert!(edited.contains("HELLO"), "{edited}");
    }

    #[test]
    fn editing_without_an_operation_is_refused() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("sample.srt");
        write_file(&input, SRT);

        let error = edit_file(&input, None, None, &EditOptions::default(), false)
            .expect_err("no operation was selected");
        assert!(matches!(error, CliError::NoEdit), "{error:?}");
    }

    #[test]
    fn repairing_extends_a_short_cue_and_reports_the_pass() {
        use subtitle_engine::repair::RepairKind;

        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("short.srt");
        let output = directory.path().join("repaired.srt");
        write_file(&input, SHORT_SRT);

        let outcome =
            repair_file(&input, Some(&output), None, false, false).expect("the repair writes");

        assert!(outcome.had_findings());
        assert!(
            outcome
                .report
                .applied
                .iter()
                .any(|repair| repair.kind == RepairKind::ShortDuration),
            "{:?}",
            outcome.report
        );
        assert!(outcome.after.is_empty(), "{:?}", outcome.after);
        assert_eq!(outcome.output.as_deref(), Some(output.as_path()));
        let repaired = text(&output);
        assert!(
            repaired.contains("00:00:00,000 --> 00:00:01,000"),
            "{repaired}"
        );

        let rendered = outcome.render();
        assert!(rendered.contains("findings before: 2"), "{rendered}");
        assert!(rendered.contains("repairs applied: 1"), "{rendered}");
        assert!(rendered.contains("findings after: 0"), "{rendered}");
    }

    #[test]
    fn repairing_in_check_mode_reports_without_writing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("short.srt");
        let never = directory.path().join("never.srt");
        write_file(&input, SHORT_SRT);

        let outcome = repair_file(&input, Some(&never), None, false, true).expect("the check runs");

        assert!(outcome.had_findings());
        assert!(outcome.output.is_none());
        assert!(outcome.format_name.is_none());
        assert_eq!(outcome.bytes, 0);
        assert!(!never.exists());
        assert!(outcome.render().contains("--check: nothing written"));
    }

    #[test]
    fn repairing_refuses_to_replace_an_existing_output_without_force() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("short.srt");
        let output = directory.path().join("repaired.srt");
        write_file(&input, SHORT_SRT);
        write_file(&output, "existing");

        let error =
            repair_file(&input, Some(&output), None, false, false).expect_err("the output exists");
        assert!(matches!(error, CliError::Exists(path) if path == output));

        repair_file(&input, Some(&output), None, true, false).expect("the forced repair");
        assert!(text(&output).contains("Too short"));
    }

    #[test]
    fn the_default_alignment_output_sits_beside_the_audio() {
        assert_eq!(
            default_aligned_output(Path::new("/media/movie.mkv"), "srt"),
            Path::new("/media/movie.aligned.srt")
        );
        assert_eq!(
            default_aligned_output(Path::new("movie.wav"), "vtt"),
            Path::new("movie.aligned.vtt")
        );
    }

    #[test]
    fn partial_explicit_alignment_tools_are_a_usage_error() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        let model = directory.path().join("model.bin");
        write_file(&audio, "audio");
        write_file(&transcript, "Hello world");
        write_file(&model, "model");

        let error = align_audio(
            &audio,
            &transcript,
            None,
            None,
            &AlignOptions {
                language: "en",
                whisper_cli: Some(&directory.path().join("missing-whisper-cli")),
                whisper_model: None,
            },
            false,
        )
        .expect_err("a missing model path is refused before any run");
        assert!(matches!(error, CliError::Usage(_)), "{error:?}");

        let error = align_audio(
            &audio,
            &transcript,
            None,
            None,
            &AlignOptions {
                language: "en",
                whisper_cli: None,
                whisper_model: Some(&model),
            },
            false,
        )
        .expect_err("a missing executable path is refused before any run");
        assert!(matches!(error, CliError::Usage(_)), "{error:?}");
    }

    #[test]
    fn a_non_utf8_transcript_is_refused() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        write_file(&audio, "audio");
        std::fs::write(&transcript, [0xff_u8, 0xfe, 0x00]).expect("the bytes write");

        let error = align_audio(
            &audio,
            &transcript,
            None,
            None,
            &AlignOptions {
                language: "en",
                whisper_cli: None,
                whisper_model: None,
            },
            false,
        )
        .expect_err("an invalid UTF-8 transcript is refused");
        assert!(matches!(error, CliError::Transcript { .. }), "{error:?}");
        assert!(
            !directory.path().join("speech.aligned.srt").exists(),
            "nothing is written for a refused transcript"
        );
    }

    #[test]
    fn an_existing_alignment_output_needs_force() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        let output = directory.path().join("timed.srt");
        write_file(&audio, "audio");
        write_file(&transcript, "Hello world");
        write_file(&output, "existing");

        let error = align_audio(
            &audio,
            &transcript,
            Some(&output),
            None,
            &AlignOptions {
                language: "en",
                whisper_cli: None,
                whisper_model: None,
            },
            false,
        )
        .expect_err("an existing output is not replaced without force");
        assert!(
            matches!(&error, CliError::Exists(path) if path == &output),
            "{error:?}"
        );
        assert_eq!(text(&output), "existing");
    }

    #[test]
    fn a_cloud_fallback_is_refused_by_the_cli() {
        let subtitle = Subtitle::empty();
        let error = NoCloud
            .translate(&subtitle, "ar")
            .expect_err("the CLI has no cloud provider");
        let message = error.to_string();
        assert!(
            message.contains("no cloud provider is configured"),
            "{message}"
        );
        assert!(
            message.contains("local translator was unavailable"),
            "{message}"
        );
        assert!(NoCloud.summarize(&subtitle).is_err());
        assert_eq!(NoCloud.id(), "none");
    }

    #[test]
    fn a_missing_local_model_refuses_translation_without_writing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("input.srt");
        let output = directory.path().join("translated.srt");
        write_file(&input, SRT);
        let missing_model = directory.path().join("missing.gguf");

        let error = translate_file(
            &input,
            Some(&output),
            None,
            &TranslateOptions {
                target_language: "ar",
                llama_completion: Some(&directory.path().join("missing-llama-completion")),
                llama_model: Some(&missing_model),
            },
            false,
        )
        .expect_err("a missing model is refused before any run");
        let message = error.to_string();
        assert!(message.contains("local translation model"), "{message}");
        assert!(
            !output.exists(),
            "nothing is written when the model is missing"
        );
        assert_eq!(text(&input), SRT);
    }

    #[test]
    fn an_unavailable_local_translator_reports_the_no_cloud_error() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("input.srt");
        write_file(&input, SRT);
        let model = directory.path().join("model.gguf");
        write_file(&model, "GGUF");

        let error = translate_file(
            &input,
            None,
            None,
            &TranslateOptions {
                target_language: "ar",
                llama_completion: Some(&directory.path().join("missing-llama-completion")),
                llama_model: Some(&model),
            },
            false,
        )
        .expect_err("a missing binary is not available");
        let message = error.to_string();
        assert!(
            message.contains("no cloud provider is configured"),
            "{message}"
        );
        assert_eq!(text(&input), SRT, "the input is unchanged");
    }

    #[test]
    fn an_empty_transcript_is_refused_without_writing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        let output = directory.path().join("timed.srt");
        write_file(&audio, "audio");
        write_file(&transcript, " \n\t\n");

        let error = align_audio(
            &audio,
            &transcript,
            Some(&output),
            None,
            &AlignOptions {
                language: "en",
                whisper_cli: None,
                whisper_model: None,
            },
            false,
        )
        .expect_err("an empty transcript has nothing to align");
        assert!(
            matches!(&error, CliError::Usage(message) if message.contains("transcript is empty")),
            "{error:?}"
        );
        assert!(!output.exists(), "nothing is written");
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

    #[cfg(unix)]
    fn fake_whisper_script(transcript: &str) -> String {
        format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    -f) shift; out=\"$1.json\"; printf '%s\\n' '{}' > \"$out\";;\n  esac\n  shift\ndone\nexit 0\n",
            transcript
        )
    }

    /// Re-run a script-backed attempt only while the child fails to start
    /// with the hosted filesystem's text-busy transient (`ADR-W21-16`).
    #[cfg(unix)]
    fn retry_text_busy<T>(attempt: impl FnMut() -> Result<T, CliError>) -> Result<T, CliError> {
        test_support::retry_while_text_busy(attempt, |error| {
            error.to_string().contains("Text file busy")
        })
    }

    #[cfg(unix)]
    #[test]
    fn forced_alignment_through_a_fake_whisper_cli_writes_timed_srt() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        let model = directory.path().join("ggml-base.bin");
        let tool = directory.path().join("whisper-cli");
        let output = directory.path().join("timed.srt");
        write_file(&audio, "audio");
        write_file(&transcript, "Hello world");
        write_file(&model, "a model");
        write_script(
            &tool,
            &fake_whisper_script(
                r#"{"transcription":[{"offsets":{"from":0,"to":600},"text":" hello"},{"offsets":{"from":600,"to":1200},"text":" world"}]}"#,
            ),
        );

        let options = AlignOptions {
            language: "en",
            whisper_cli: Some(&tool),
            whisper_model: Some(&model),
        };
        let outcome = retry_text_busy(|| {
            align_audio(
                &audio,
                &transcript,
                Some(&output),
                Some("srt"),
                &options,
                false,
            )
        })
        .expect("the fake whisper-cli aligns");

        assert_eq!(outcome.format_name, "SubRip");
        assert_eq!(outcome.language, "en");
        assert_eq!(outcome.cues, 1);
        let written = text(&output);
        assert_eq!(outcome.bytes, raw_bytes(&output).len());
        assert!(written.contains("Hello world"), "{written}");
        assert!(
            written.contains("00:00:00,000 --> 00:00:01,200"),
            "{written}"
        );
        let report = outcome.render();
        assert!(report.contains("language: en"), "{report}");
        assert!(report.contains("cues: 1"), "{report}");
    }

    #[cfg(unix)]
    #[test]
    fn forced_alignment_keeps_an_arabic_transcript_with_its_diacritics() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("speech.wav");
        let transcript = directory.path().join("script.txt");
        let model = directory.path().join("ggml-base.bin");
        let tool = directory.path().join("whisper-cli");
        let output = directory.path().join("timed.srt");
        write_file(&audio, "audio");
        write_file(&transcript, "مَرْحَبًا بِالْعَالَمِ");
        write_file(&model, "a model");
        write_script(
            &tool,
            &fake_whisper_script(
                r#"{"transcription":[{"offsets":{"from":0,"to":400},"text":" مرحبا"},{"offsets":{"from":400,"to":900},"text":" بالعالم"}]}"#,
            ),
        );

        let options = AlignOptions {
            language: "ar",
            whisper_cli: Some(&tool),
            whisper_model: Some(&model),
        };
        let outcome = retry_text_busy(|| {
            align_audio(&audio, &transcript, Some(&output), None, &options, false)
        })
        .expect("the fake whisper-cli aligns Arabic");

        assert_eq!(outcome.language, "ar");
        assert_eq!(outcome.cues, 1);
        let written = text(&output);
        assert!(written.contains("مَرْحَبًا بِالْعَالَمِ"), "{written}");
    }

    #[cfg(unix)]
    #[test]
    fn local_translation_through_a_fake_llama_completion_writes_vtt() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("input.srt");
        let output = directory.path().join("translated.vtt");
        let model = directory.path().join("model.gguf");
        let tool = directory.path().join("llama-completion");
        write_file(&input, SRT);
        write_file(&model, "GGUF");
        write_script(&tool, "#!/bin/sh\nprintf 'مرحبا [end of text]\\n\\n\\n'\n");

        let options = TranslateOptions {
            target_language: "ar",
            llama_completion: Some(&tool),
            llama_model: Some(&model),
        };
        let outcome =
            retry_text_busy(|| translate_file(&input, Some(&output), Some("vtt"), &options, false))
                .expect("the fake llama-completion translates");

        assert_eq!(outcome.provider, "llama-completion");
        assert_eq!(outcome.target_language, "ar");
        assert_eq!(outcome.format_name, "WebVTT");
        assert_eq!(outcome.cues, 2);
        assert_eq!(outcome.translated, 2);
        let written = text(&output);
        assert_eq!(outcome.bytes, raw_bytes(&output).len());
        assert!(written.starts_with("WEBVTT"), "{written}");
        assert_eq!(written.matches("مرحبا").count(), 2, "{written}");
        assert!(!written.contains("[end of text]"), "{written}");
        assert_eq!(text(&input), SRT, "the input is unchanged");
        let report = outcome.render();
        assert!(report.contains("via llama-completion"), "{report}");
        assert!(report.contains("(2 translated)"), "{report}");
    }

    /// Convert `SRT` to `out_name` through `writer` with `options` and
    /// return the raw output bytes.
    fn convert_raw(
        directory: &Path,
        out_name: &str,
        writer: &Writer,
        options: &ConvertOptions,
    ) -> Vec<u8> {
        let input = directory.join("sample.srt");
        let output = directory.join(out_name);
        write_file(&input, SRT);
        convert_with_options(&input, writer, &output, false, options).expect("the conversion");
        raw_bytes(&output)
    }

    fn options_with(name: &str) -> ConvertOptions {
        ConvertOptions {
            encoding: Some(encoding::parse_encoding(name, true, false).expect("encoding parses")),
            input_encoding_fallback: None,
        }
    }

    #[test]
    fn default_text_output_carries_a_utf8_bom() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("srt").expect("srt resolves");
        let bytes = convert_raw(
            directory.path(),
            "out.srt",
            &writer,
            &ConvertOptions::default(),
        );
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "{bytes:?}");
        assert!(text(&directory.path().join("out.srt")).contains("Hello"));
    }

    #[test]
    fn explicit_encoding_variants_control_the_bom() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("srt").expect("srt resolves");

        let no_bom = convert_raw(
            directory.path(),
            "no-bom.srt",
            &writer,
            &options_with("utf-8-no-bom"),
        );
        assert!(!no_bom.starts_with(&[0xEF, 0xBB, 0xBF]), "{no_bom:?}");
        assert!(no_bom.starts_with(b"1\n"), "{no_bom:?}");

        let with_bom = convert_raw(
            directory.path(),
            "bom.srt",
            &writer,
            &options_with("utf-8-bom"),
        );
        assert!(with_bom.starts_with(&[0xEF, 0xBB, 0xBF]), "{with_bom:?}");
    }

    #[test]
    fn webvtt_writer_forces_a_bom_over_explicit_no_bom() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("vtt").expect("vtt resolves");
        assert_eq!(writer.name(), "WebVTT");
        let bytes = convert_raw(
            directory.path(),
            "out.vtt",
            &writer,
            &options_with("utf-8-no-bom"),
        );
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "{bytes:?}");
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF, b'W']), "{bytes:?}");
    }

    #[test]
    fn itunes_timed_text_forces_no_bom_over_explicit_bom() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("iTunes Timed Text").expect("itt resolves");
        assert_eq!(writer.name(), "iTunes Timed Text");
        let bytes = convert_raw(
            directory.path(),
            "out.itt",
            &writer,
            &options_with("utf-8-bom"),
        );
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "{bytes:?}");
        assert!(bytes.starts_with(b"<"), "{bytes:?}");
    }

    #[test]
    fn source_encoding_preserves_the_input_bom_state() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("srt").expect("srt resolves");
        let options = options_with("source");

        // Input without BOM stays without BOM.
        let input = directory.path().join("plain.srt");
        write_file(&input, SRT);
        let out_plain = directory.path().join("plain-out.srt");
        convert_with_options(&input, &writer, &out_plain, false, &options).expect("the conversion");
        assert!(!raw_bytes(&out_plain).starts_with(&[0xEF, 0xBB, 0xBF]));

        // Input with a BOM keeps it.
        let input_bom = directory.path().join("bom.srt");
        let mut bommed = vec![0xEF, 0xBB, 0xBF];
        bommed.extend_from_slice(SRT.as_bytes());
        std::fs::write(&input_bom, &bommed).expect("the fixture writes");
        let out_bom = directory.path().join("bom-out.srt");
        convert_with_options(&input_bom, &writer, &out_bom, false, &options)
            .expect("the conversion");
        assert!(raw_bytes(&out_bom).starts_with(&[0xEF, 0xBB, 0xBF]));
    }

    #[test]
    fn rtf_output_is_ascii_with_question_mark_replacement() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let writer = writer_for("rtf").expect("rtf resolves");
        let input = directory.path().join("sample.srt");
        let output = directory.path().join("out.rtf");
        write_file(&input, "1\n00:00:00,500 --> 00:00:02,000\ncafé ☃\n");
        convert_with_options(&input, &writer, &output, false, &ConvertOptions::default())
            .expect("the conversion");
        let bytes = raw_bytes(&output);
        assert!(bytes.iter().all(|byte| *byte < 0x80), "{bytes:?}");
        // No raw UTF-8 for é (C3 A9) survives the ASCII encoding: either it
        // was escaped by the RTF writer itself (\u233?) or replaced by ?.
        assert!(
            !bytes.windows(2).any(|pair| pair == [0xC3, 0xA9]),
            "{bytes:?}"
        );
        assert!(bytes.contains(&b'?'), "{bytes:?}");
    }
}
