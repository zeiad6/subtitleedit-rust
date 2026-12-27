//! Local speech surfaces for the editor: whisper.cpp transcription (ASR),
//! forced alignment of an existing document against audio, and local
//! text-to-speech synthesis (TTS).
//!
//! All run only the locally installed binaries discovered by `asr-engine`
//! (`whisper-cli`) and `tts-engine` (`piper` or `espeak-ng`); nothing is
//! downloaded and no audio or text leaves this machine. The panel supplies
//! the model path and language for transcription and alignment and the output
//! path for synthesis; the user picks or types the paths.
//!
//! # Limits
//!
//! - A transcription or alignment run is bounded by the `asr-engine` process
//!   limits: a transcript over its byte cap, a timeout or a cancellation
//!   fails the run and leaves the document untouched.
//! - Forced alignment keeps the reference wording and measures only the
//!   timings; a recognizer result with no matching word is refused rather
//!   than given invented times.
//! - The gap that starts a new cue must be finite and between 0 and
//!   [`MAX_GAP_MS`] milliseconds.
//! - The panel's cue batch keeps at most [`MAX_CUES`] cues, each capped at
//!   [`MAX_CUE_CHARS`] characters, and the preview at [`MAX_PREVIEW_CHARS`].
//! - One synthesis run speaks at most [`MAX_SYNTH_CHARS`] characters and
//!   never overwrites an existing file (the `tts-engine` contract).

use std::path::{Path, PathBuf};

use asr_engine::runtime::WhisperCli;
use asr_engine::{WordSegment, align_to_subtitle};
use core::{Cancel, Subtitle};
use tts_engine::tts::Synthesizer;

/// The default gap that starts a new cue when aligning words.
pub const DEFAULT_GAP_MS: f64 = 800.0;
/// The largest accepted gap between two words before a new cue starts.
pub const MAX_GAP_MS: f64 = 60_000.0;
/// The most cues one transcription may insert.
pub const MAX_CUES: usize = 5_000;
/// The most characters kept from one transcribed cue.
pub const MAX_CUE_CHARS: usize = 2_000;
/// The most characters shown in the panel preview.
pub const MAX_PREVIEW_CHARS: usize = 4_000;
/// The most characters one synthesis run will speak.
pub const MAX_SYNTH_CHARS: usize = 20_000;

/// A completed transcription run and the audio it came from.
#[derive(Clone, Debug)]
pub struct Transcription {
    /// The audio or video file that was transcribed.
    pub audio_path: PathBuf,
    /// The whisper.cpp language argument used.
    pub language: String,
    /// The gap used to split words into cues, in milliseconds.
    pub gap_ms: f64,
    /// The number of word segments whisper.cpp reported.
    pub words: usize,
    /// The aligned cues, in document order.
    pub subtitle: Subtitle,
}

impl Transcription {
    /// The audio file's name for the panel heading.
    pub fn display_name(&self) -> String {
        audio_display_name(&self.audio_path)
    }

    /// The panel's one-line result summary.
    pub fn summary(&self) -> String {
        result_summary(self.words, self.cue_count(), &self.language)
    }

    /// The number of non-empty cues, before the insertion cap.
    pub fn cue_count(&self) -> usize {
        cue_count(&self.subtitle)
    }

    /// Every non-empty cue as `(text, start_ms, end_ms)`.
    ///
    /// Cues are capped at [`MAX_CUES`] entries and [`MAX_CUE_CHARS`]
    /// characters each, so an unexpectedly long transcript cannot become an
    /// unbounded document edit.
    pub fn cues(&self) -> Vec<(String, f64, f64)> {
        subtitle_cues(&self.subtitle)
    }

    /// The first [`MAX_PREVIEW_CHARS`] characters of the transcript, one cue
    /// per row.
    pub fn preview(&self) -> String {
        subtitle_preview(&self.subtitle)
    }
}

/// A completed forced-alignment run and the audio it came from.
///
/// The wording belongs to the reference transcript the user aligned; only the
/// timings were measured from the audio.
#[derive(Clone, Debug)]
pub struct Alignment {
    /// The audio or video file that was measured.
    pub audio_path: PathBuf,
    /// The whisper.cpp language argument used.
    pub language: String,
    /// The number of reference words given a measured or interpolated time.
    pub words: usize,
    /// The aligned cues, in document order.
    pub subtitle: Subtitle,
}

impl Alignment {
    /// The audio file's name for the panel heading.
    pub fn display_name(&self) -> String {
        audio_display_name(&self.audio_path)
    }

    /// The panel's one-line result summary.
    pub fn summary(&self) -> String {
        result_summary(self.words, self.cue_count(), &self.language)
    }

    /// The number of non-empty cues, before the insertion cap.
    pub fn cue_count(&self) -> usize {
        cue_count(&self.subtitle)
    }

    /// Every non-empty cue as `(text, start_ms, end_ms)`, capped like a
    /// transcription's cues.
    pub fn cues(&self) -> Vec<(String, f64, f64)> {
        subtitle_cues(&self.subtitle)
    }

    /// The first [`MAX_PREVIEW_CHARS`] characters of the aligned text, one
    /// cue per row.
    pub fn preview(&self) -> String {
        subtitle_preview(&self.subtitle)
    }
}

/// The audio file's name for a panel heading.
fn audio_display_name(audio_path: &Path) -> String {
    audio_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| audio_path.display().to_string())
}

/// The one-line result summary shared by transcription and alignment.
fn result_summary(words: usize, cue_count: usize, language: &str) -> String {
    format!("{words} word(s) · {cue_count} cue(s) · {language}")
}

/// The number of non-empty cues in `subtitle`.
fn cue_count(subtitle: &Subtitle) -> usize {
    subtitle
        .paragraphs
        .iter()
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .count()
}

/// Every non-empty cue as `(text, start_ms, end_ms)`, capped at [`MAX_CUES`]
/// entries and [`MAX_CUE_CHARS`] characters each.
fn subtitle_cues(subtitle: &Subtitle) -> Vec<(String, f64, f64)> {
    subtitle
        .paragraphs
        .iter()
        .filter_map(|paragraph| {
            let text = paragraph.text.trim();
            if text.is_empty() {
                None
            } else {
                Some((
                    truncate_chars(text, MAX_CUE_CHARS),
                    paragraph.start_time.total_milliseconds(),
                    paragraph.end_time.total_milliseconds(),
                ))
            }
        })
        .take(MAX_CUES)
        .collect()
}

/// The first [`MAX_PREVIEW_CHARS`] characters of `subtitle`, one cue per row.
fn subtitle_preview(subtitle: &Subtitle) -> String {
    let mut preview = String::new();
    let mut used = 0usize;
    for paragraph in &subtitle.paragraphs {
        let text = paragraph.text.trim();
        if text.is_empty() {
            continue;
        }
        if used >= MAX_PREVIEW_CHARS {
            break;
        }
        if !preview.is_empty() {
            preview.push('\n');
            used += 1;
        }
        let remaining = MAX_PREVIEW_CHARS.saturating_sub(used);
        let piece = truncate_chars(text, remaining);
        used += piece.chars().count();
        preview.push_str(&piece);
    }
    preview
}

/// Keep at most `limit` characters of `text`.
fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// Validate the gap that starts a new cue.
///
/// The gap must be finite and inside `0..=MAX_GAP_MS`: a negative or NaN gap
/// would merge every word into one cue or compare unpredictably.
pub fn validate_gap_ms(gap_ms: f64) -> Result<f64, String> {
    if gap_ms.is_finite() && (0.0..=MAX_GAP_MS).contains(&gap_ms) {
        Ok(gap_ms)
    } else {
        Err(format!("the gap must be between 0 and {MAX_GAP_MS:.0} ms"))
    }
}

/// Transcribe `audio` with the locally installed whisper.cpp and align the
/// words into cues split by `gap_ms`.
///
/// `model` is the whisper.cpp model file; `language` is a BCP-47 code such
/// as `en` or `ar`. The binary is resolved by `asr-engine` from
/// `SUBTITLE_RUST_WHISPER_CLI` or `PATH`. Cancellation kills the child and
/// returns the engine's cancelled error.
pub fn transcribe(
    audio: &Path,
    model: &Path,
    language: &str,
    gap_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<Transcription, String> {
    let gap_ms = validate_gap_ms(gap_ms)?;
    let language = language.trim();
    let client = WhisperCli::discover()
        .map_err(|error| error.to_string())?
        .with_model(model)
        .map_err(|error| error.to_string())?
        .with_language(language)
        .map_err(|error| error.to_string())?;
    let segments: Vec<WordSegment> = client
        .transcribe_file(audio, None, None, cancel)
        .map_err(|error| error.to_string())?;
    let subtitle = align_to_subtitle(&segments, gap_ms).map_err(|error| error.to_string())?;
    Ok(Transcription {
        audio_path: audio.to_path_buf(),
        language: language.to_string(),
        gap_ms,
        words: segments.len(),
        subtitle,
    })
}

/// Align a reference transcript against `audio` with the locally installed
/// whisper.cpp.
///
/// `model` is the whisper.cpp model file, `language` is a BCP-47 code such
/// as `en` or `ar`, and `transcript` is the wording to keep. The recognizer
/// only measures timings: the returned cues carry the transcript's words,
/// split at [`forced_alignment::DEFAULT_MAX_CHARS_PER_LINE`] characters.
/// Cancellation kills the child and returns the engine's cancelled error.
pub fn align_transcript(
    audio: &Path,
    model: &Path,
    language: &str,
    transcript: &str,
    cancel: Option<&Cancel>,
) -> Result<Alignment, String> {
    let transcript = transcript.trim();
    if transcript.is_empty() {
        return Err("the transcript has no text to align".to_string());
    }
    let language = language.trim();
    let cli = WhisperCli::discover().map_err(|error| error.to_string())?;
    let subtitle =
        forced_alignment::align_with_cancel(&cli, model, audio, transcript, language, cancel)
            .map_err(|error| error.to_string())?;
    let words = subtitle
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.split_whitespace().count())
        .sum();
    Ok(Alignment {
        audio_path: audio.to_path_buf(),
        language: language.to_string(),
        words,
        subtitle,
    })
}

/// Validate the text and output path of one synthesis run.
///
/// The text must not be blank and must stay under [`MAX_SYNTH_CHARS`]; the
/// output path's parent directory must exist and the file must not exist yet,
/// matching the `tts-engine` overwrite contract.
pub fn validate_synthesis(text: &str, output: &Path) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("there is no text to synthesize".to_string());
    }
    let chars = text.chars().count();
    if chars > MAX_SYNTH_CHARS {
        return Err(format!(
            "the text is {chars} characters, over the {MAX_SYNTH_CHARS}-character limit"
        ));
    }
    if !output.parent().is_some_and(|parent| parent.is_dir()) {
        return Err(format!(
            "the output folder does not exist: {}",
            output.display()
        ));
    }
    if output.exists() {
        return Err(format!(
            "refusing to overwrite an existing file: {}",
            output.display()
        ));
    }
    Ok(())
}

/// Speak `text` into `output` with the locally installed synthesizer.
///
/// The binary is resolved by `tts-engine` from `SUBTITLE_RUST_PIPER` /
/// `SUBTITLE_RUST_ESPEAK` or `PATH` (piper first, espeak-ng as fallback).
/// Arabic text is passed through unchanged. An existing output file is never
/// overwritten.
pub fn synthesize(text: &str, output: &Path, cancel: Option<&Cancel>) -> Result<(), String> {
    synthesize_with(text, output, cancel, || {
        Synthesizer::discover().map_err(|error| error.to_string())
    })
}

/// [`synthesize`] with an injected discovery step, so the missing-backend
/// path can be tested on a host that has `piper` or `espeak-ng` installed.
fn synthesize_with<F>(
    text: &str,
    output: &Path,
    cancel: Option<&Cancel>,
    discover: F,
) -> Result<(), String>
where
    F: FnOnce() -> Result<Synthesizer, String>,
{
    validate_synthesis(text, output)?;
    let synthesizer = discover()?;
    synthesizer
        .synthesize_file(text.trim(), output, cancel)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::TimeCode;

    fn word(text: &str, start_ms: f64, end_ms: f64) -> WordSegment {
        WordSegment {
            start_ms,
            end_ms,
            word: text.to_string(),
        }
    }

    fn transcription() -> Transcription {
        let segments = vec![
            word("hello", 0.0, 400.0),
            word("world", 400.0, 800.0),
            word("again", 2000.0, 2400.0),
        ];
        let subtitle = align_to_subtitle(&segments, DEFAULT_GAP_MS).expect("aligned");
        Transcription {
            audio_path: PathBuf::from("/tmp/interview.wav"),
            language: "en".to_string(),
            gap_ms: DEFAULT_GAP_MS,
            words: segments.len(),
            subtitle,
        }
    }

    #[test]
    fn cues_come_from_the_aligned_paragraphs() {
        let result = transcription();
        assert_eq!(result.cue_count(), 2);
        let cues = result.cues();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], ("hello world".to_string(), 0.0, 800.0));
        assert_eq!(cues[1], ("again".to_string(), 2000.0, 2400.0));
        assert_eq!(result.display_name(), "interview.wav");
        assert_eq!(result.summary(), "3 word(s) · 2 cue(s) · en");
        assert_eq!(result.preview(), "hello world\nagain");
    }

    #[test]
    fn blank_cues_are_skipped() {
        let mut result = transcription();
        result.subtitle.add_paragraph(core::Paragraph::new(
            3,
            "   ",
            TimeCode::new(3000.0),
            TimeCode::new(3500.0),
        ));
        assert_eq!(result.cue_count(), 2);
        assert_eq!(result.cues().len(), 2);
        assert_eq!(result.preview(), "hello world\nagain");
    }

    #[test]
    fn preview_is_bounded() {
        let mut result = transcription();
        result.subtitle.paragraphs[0].text = "x".repeat(MAX_PREVIEW_CHARS + 100);
        let preview = result.preview();
        assert!(preview.chars().count() <= MAX_PREVIEW_CHARS + 1);
        assert!(preview.starts_with(&"x".repeat(MAX_PREVIEW_CHARS)));
    }

    #[test]
    fn a_negative_or_non_finite_gap_is_refused() {
        assert!(validate_gap_ms(-1.0).is_err());
        assert!(validate_gap_ms(f64::NAN).is_err());
        assert!(validate_gap_ms(f64::INFINITY).is_err());
        assert!(validate_gap_ms(MAX_GAP_MS + 1.0).is_err());
        assert_eq!(validate_gap_ms(0.0), Ok(0.0));
        assert_eq!(validate_gap_ms(DEFAULT_GAP_MS), Ok(DEFAULT_GAP_MS));
    }

    #[test]
    fn alignment_refuses_an_empty_transcript_before_discovery() {
        let error = align_transcript(
            Path::new("/tmp/audio.wav"),
            Path::new("/tmp/model.bin"),
            "en",
            "   ",
            None,
        )
        .expect_err("empty transcript");
        assert!(error.contains("no text"), "unexpected error: {error}");
    }

    #[test]
    fn alignment_without_a_backend_fails() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("audio.wav");
        std::fs::write(&audio, b"audio").expect("the audio stages");
        let error = align_transcript(
            &audio,
            &directory.path().join("model.bin"),
            "en",
            "hello world",
            None,
        )
        .expect_err("no backend");
        assert!(
            error.contains("whisper") || error.contains("model"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn alignment_cues_and_preview_match_the_transcription_contract() {
        let mut subtitle = Subtitle::empty();
        subtitle.add_paragraph(core::Paragraph::new(
            1,
            "hello world",
            TimeCode::new(100.0),
            TimeCode::new(800.0),
        ));
        subtitle.add_paragraph(core::Paragraph::new(
            2,
            "   ",
            TimeCode::new(900.0),
            TimeCode::new(950.0),
        ));
        let alignment = Alignment {
            audio_path: PathBuf::from("/tmp/interview.wav"),
            language: "en".to_string(),
            words: 2,
            subtitle,
        };

        assert_eq!(alignment.display_name(), "interview.wav");
        assert_eq!(alignment.summary(), "2 word(s) · 1 cue(s) · en");
        assert_eq!(alignment.cue_count(), 1);
        assert_eq!(
            alignment.cues(),
            vec![("hello world".to_string(), 100.0, 800.0)]
        );
        assert_eq!(alignment.preview(), "hello world");
    }

    #[test]
    fn transcription_without_a_model_or_backend_fails() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("audio.wav");
        std::fs::write(&audio, b"audio").expect("the audio stages");
        let error = transcribe(
            &audio,
            &directory.path().join("model.bin"),
            "en",
            DEFAULT_GAP_MS,
            None,
        )
        .expect_err("no backend");
        assert!(
            error.contains("whisper") || error.contains("model"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn an_invalid_gap_is_refused_before_discovery() {
        let error = transcribe(
            Path::new("/tmp/audio.wav"),
            Path::new("/tmp/model.bin"),
            "en",
            -5.0,
            None,
        )
        .expect_err("negative gap");
        assert!(error.contains("gap"), "unexpected error: {error}");
    }

    #[test]
    fn synthesis_validates_text_and_output_before_discovery() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let output = directory.path().join("speech.wav");

        let empty = synthesize("   ", &output, None).expect_err("no text");
        assert!(empty.contains("no text"), "unexpected error: {empty}");

        let oversized = "x".repeat(MAX_SYNTH_CHARS + 1);
        let error = synthesize(&oversized, &output, None).expect_err("too long");
        assert!(error.contains("limit"), "unexpected error: {error}");

        let missing = synthesize("hello", &directory.path().join("missing/out.wav"), None)
            .expect_err("missing folder");
        assert!(
            missing.contains("output folder"),
            "unexpected error: {missing}"
        );

        std::fs::write(&output, b"existing").expect("the existing file stages");
        let existing = synthesize("hello", &output, None).expect_err("exists");
        assert!(
            existing.contains("overwrite"),
            "unexpected error: {existing}"
        );
    }

    #[test]
    fn synthesis_reports_a_missing_backend() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let output = directory.path().join("speech.wav");
        let error = synthesize_with("hello", &output, None, || {
            Err("neither piper nor espeak-ng was found; \
                 install one or set SUBTITLE_RUST_PIPER / SUBTITLE_RUST_ESPEAK \
                 to the executable"
                .to_string())
        })
        .expect_err("no backend");
        assert!(
            error.contains("piper") || error.contains("espeak") || error.contains("synthesizer"),
            "unexpected error: {error}"
        );
        assert!(!output.exists());
    }
}
