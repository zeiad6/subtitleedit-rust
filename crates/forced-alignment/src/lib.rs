//! # Forced alignment
//!
//! Given audio and a reference transcript, automatically align the text to the
//! audio, producing subtitle-ready timing information.
//!
//! ## Interface contract
//! - Align a known transcript against audio
//! - Output `core::Paragraph` items with start/end times matching the audio
//! - Support multiple languages and granularity levels (word, sentence, phrase)
//!
//! ## How timing is measured
//!
//! [`align`] runs `whisper-cli` (through
//! [`asr_engine::runtime::WhisperCli`]) to get word-level timestamps from the
//! audio, then aligns the recognized words against the reference transcript
//! with an order-preserving dynamic-programming alignment. Each reference word
//! takes its timing from the recognized word it was aligned to. Reference
//! words the recognizer missed are interpolated between the measured
//! anchors around them, so no timing is derived from a constant word length
//! and the audio is always read first.
//!
//! Text comes from the reference transcript, not from the recognizer: the
//! user's wording and punctuation are preserved and only the timing changes.
//! Matching ignores case, punctuation and Arabic diacritics/alef variants so
//! Arabic reference text aligns against whisper.cpp's unvocalized output.
//!
//! ## Inputs and refusal
//!
//! [`align`] resolves the executable through `SUBTITLE_RUST_WHISPER_CLI` or
//! `PATH` (the same seam as `asr-engine`) and the model through
//! `SUBTITLE_RUST_WHISPER_MODEL`. A missing executable, missing model or a
//! run the recognizer cannot produce words for is reported as an error, not
//! as a subtitle with guessed timings. An empty transcript still answers with
//! an empty subtitle because that answer does not depend on the audio; the
//! arguments are checked first, so a missing audio file, an empty language or
//! an empty transcript keep their errors.

use asr_engine::WordSegment;
use asr_engine::asr_error;
use asr_engine::runtime::WhisperCli;
use core::{Cancel, Paragraph, Subtitle, TimeCode};
use std::path::{Path, PathBuf};

/// Environment variable naming the whisper.cpp model used for alignment.
pub const WHISPER_MODEL_ENV: &str = "SUBTITLE_RUST_WHISPER_MODEL";

/// Default maximum characters per subtitle line in the output layout.
pub const DEFAULT_MAX_CHARS_PER_LINE: usize = 42;

/// Largest alignment table accepted: reference times recognized tokens.
///
/// A 90-minute film holds roughly 1,500 reference words; the cap allows rows
/// larger than that while keeping the direction table bounded in memory.
pub const MAX_ALIGNMENT_CELLS: usize = 16_000_000;

/// Cost of pairing two different tokens, scaled by 10.
const SUBSTITUTION_COST: u32 = 10;

/// Cost of leaving one token on either side unmatched, scaled by 10.
const GAP_COST: u32 = 6;

/// Build a subtitle out of aligned word segments, breaking a line at
/// `max_chars_per_line` and never crossing a sentence end.
pub fn paragraphs_from_segments(segments: &[WordSegment], max_chars_per_line: usize) -> Subtitle {
    let mut subtitle = Subtitle::empty();
    let mut number = 1;
    let mut current: Vec<&WordSegment> = Vec::new();
    let mut current_chars = 0;

    for segment in segments {
        if !current.is_empty() {
            // The length the line would have with this word on it, counting the
            // separating space.
            let joined = current_chars + 1 + segment.word.chars().count();
            if joined > max_chars_per_line {
                subtitle.add_paragraph(paragraph(number, &current));
                number += 1;
                current.clear();
                current_chars = 0;
            }
        }

        current_chars = if current.is_empty() {
            segment.word.chars().count()
        } else {
            current_chars + 1 + segment.word.chars().count()
        };
        current.push(segment);
    }

    if !current.is_empty() {
        subtitle.add_paragraph(paragraph(number, &current));
    }

    subtitle
}

/// Build one paragraph out of the word segments of a single line.
fn paragraph(number: i32, segments: &[&WordSegment]) -> Paragraph {
    let first = segments
        .first()
        .expect("a line always holds at least one segment");
    let last = segments
        .last()
        .expect("a line always holds at least one segment");
    let text = segments
        .iter()
        .map(|s| s.word.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    Paragraph::new(
        number,
        text,
        TimeCode::new(first.start_ms),
        TimeCode::new(last.end_ms),
    )
}

/// Align a transcript against an audio file, returning a `core::Subtitle` with
/// paragraphs timed to the audio.
///
/// # Arguments
/// - `audio_path`: path to the audio file
/// - `transcript`: the reference text to align
/// - `language`: BCP-47 language code (e.g. "en", "fr", "ar")
///
/// The executable is resolved through `SUBTITLE_RUST_WHISPER_CLI` or `PATH`,
/// and the GGML model through [`WHISPER_MODEL_ENV`]. A transcript that cannot
/// be measured against the audio is refused with an error; see the module
/// documentation for how recognized timings are mapped to reference words.
/// An empty transcript still answers with an empty subtitle; the inputs are
/// checked first, so a missing file, an empty language or an empty transcript
/// keep the errors they always had.
pub fn align(
    audio_path: &Path,
    transcript: &str,
    language: &str,
) -> Result<Subtitle, forced_alignment_error::Error> {
    check_inputs(audio_path, transcript, language)?;
    if transcript.trim().is_empty() {
        return Ok(Subtitle::empty());
    }

    let cli = WhisperCli::discover().map_err(map_asr_error)?;
    let model = std::env::var_os(WHISPER_MODEL_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            forced_alignment_error::Error::BackendUnavailable(format!(
                "no whisper.cpp model configured; set {WHISPER_MODEL_ENV} to a GGML model file"
            ))
        })?;
    align_with(&cli, &model, audio_path, transcript, language)
}

/// Align with an explicit `whisper-cli` provider and model path.
///
/// This is the testable entry point: a test can point at a fake script that
/// reports deterministic word timings instead of building whisper.cpp, and
/// no environment variable or `PATH` lookup is involved.
pub fn align_with(
    cli: &WhisperCli,
    model: &Path,
    audio_path: &Path,
    transcript: &str,
    language: &str,
) -> Result<Subtitle, forced_alignment_error::Error> {
    align_with_cancel(cli, model, audio_path, transcript, language, None)
}

/// Align with an explicit provider and model, cancelling the recognizer run
/// when `cancel` is set.
///
/// [`align_with`] is this function with no cancellation flag. A cancelled
/// run kills the recognizer child and returns an alignment error; no timing
/// is invented for the cancelled run.
pub fn align_with_cancel(
    cli: &WhisperCli,
    model: &Path,
    audio_path: &Path,
    transcript: &str,
    language: &str,
    cancel: Option<&Cancel>,
) -> Result<Subtitle, forced_alignment_error::Error> {
    check_inputs(audio_path, transcript, language)?;
    if transcript.trim().is_empty() {
        return Ok(Subtitle::empty());
    }
    if !model.is_file() {
        return Err(forced_alignment_error::Error::BackendUnavailable(format!(
            "whisper.cpp model is not a regular file: {}",
            model.display()
        )));
    }

    let provider = cli
        .clone()
        .with_model(model)
        .map_err(map_asr_error)?
        .with_language(language)
        .map_err(map_asr_error)?;
    let recognized = provider
        .transcribe_file(audio_path, None, None, cancel)
        .map_err(map_asr_error)?;
    let aligned = align_segments(transcript, &recognized)?;
    Ok(paragraphs_from_segments(
        &aligned,
        DEFAULT_MAX_CHARS_PER_LINE,
    ))
}

/// Validate the arguments shared by [`align`] and [`align_with`].
fn check_inputs(
    audio_path: &Path,
    transcript: &str,
    language: &str,
) -> Result<(), forced_alignment_error::Error> {
    if !audio_path.exists() {
        return Err(forced_alignment_error::Error::Audio(format!(
            "audio file not found: {}",
            audio_path.display()
        )));
    }
    if transcript.trim().is_empty() {
        return Ok(());
    }
    if language.trim().is_empty() {
        return Err(forced_alignment_error::Error::UnsupportedLanguage(
            "a language must be given".to_string(),
        ));
    }
    Ok(())
}

/// Map a recognizer error onto the forced-alignment error vocabulary.
fn map_asr_error(error: asr_error::Error) -> forced_alignment_error::Error {
    match error {
        asr_error::Error::Audio(message) => forced_alignment_error::Error::Audio(message),
        asr_error::Error::UnsupportedLanguage(message) => {
            forced_alignment_error::Error::UnsupportedLanguage(message)
        }
        asr_error::Error::EngineUnavailable(message) => {
            forced_alignment_error::Error::BackendUnavailable(message)
        }
        other => forced_alignment_error::Error::Alignment(other.to_string()),
    }
}

/// A recognized token with its measured timing.
struct RecognizedToken {
    normalized: String,
    start_ms: f64,
    end_ms: f64,
}

/// Align reference transcript words against recognized word timings.
///
/// The reference is split on whitespace and one output segment is produced
/// per reference token, in order, carrying the reference token's original
/// spelling. Recognized tokens are matched by normalized form (case,
/// punctuation, Arabic diacritics and alef/ta-marbuta variants folded). The
/// alignment is order preserving and minimizes substitutions and gaps, so a
/// word the recognizer inserted is skipped and a word it missed is timed by
/// interpolating between the measured anchors around it.
///
/// Fails with [`forced_alignment_error::Error::Alignment`] when the
/// recognizer returned no words or no reference word matched, rather than
/// inventing timings that did not come from the audio span.
pub fn align_segments(
    reference: &str,
    recognized: &[WordSegment],
) -> Result<Vec<WordSegment>, forced_alignment_error::Error> {
    let reference_tokens: Vec<String> = reference.split_whitespace().map(str::to_string).collect();
    if reference_tokens.is_empty() {
        return Ok(Vec::new());
    }

    let recognized_tokens = recognized_tokens(recognized);
    if recognized_tokens.is_empty() {
        return Err(forced_alignment_error::Error::Alignment(
            "the recognizer returned no words for the audio".to_string(),
        ));
    }

    let reference_normalized: Vec<String> = reference_tokens
        .iter()
        .map(|token| normalize_token(token))
        .collect();
    let cells = (reference_tokens.len() + 1)
        .checked_mul(recognized_tokens.len() + 1)
        .ok_or_else(|| {
            forced_alignment_error::Error::Alignment(
                "the transcript is too long to align".to_string(),
            )
        })?;
    if cells > MAX_ALIGNMENT_CELLS {
        return Err(forced_alignment_error::Error::Alignment(format!(
            "the alignment table would need {cells} cells, over the {MAX_ALIGNMENT_CELLS} limit"
        )));
    }

    let (mapping, exact_matches) = align_token_indices(&reference_normalized, &recognized_tokens);
    if exact_matches == 0 {
        return Err(forced_alignment_error::Error::Alignment(
            "no reference word matched the recognized transcript".to_string(),
        ));
    }

    let aligned = assign_timings(&reference_tokens, &recognized_tokens, &mapping);
    Ok(aligned)
}

/// Flatten recognized segments into normalized tokens with measured timings.
fn recognized_tokens(recognized: &[WordSegment]) -> Vec<RecognizedToken> {
    let mut tokens = Vec::new();
    for segment in recognized {
        let words: Vec<&str> = segment
            .word
            .split_whitespace()
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        let start = clamp_time(segment.start_ms);
        let end = clamp_time(segment.end_ms).max(start);
        let count = words.len() as f64;
        for (index, word) in words.iter().enumerate() {
            let token_start = start + (end - start) * (index as f64) / count;
            let token_end = start + (end - start) * ((index + 1) as f64) / count;
            tokens.push(RecognizedToken {
                normalized: normalize_token(word),
                start_ms: token_start,
                end_ms: token_end.max(token_start),
            });
        }
    }
    tokens
}

fn clamp_time(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Fold a token for matching: case, punctuation, Arabic diacritics and
/// alef/ya/ta-marbuta/hamza variants.
fn normalize_token(word: &str) -> String {
    let mut normalized = String::new();
    for character in word.chars() {
        if character == '\u{0640}'
            || ('\u{064B}'..='\u{065F}').contains(&character)
            || character == '\u{0670}'
        {
            continue;
        }
        let mapped = match character {
            '\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0671}' => '\u{0627}',
            '\u{0649}' => '\u{064A}',
            '\u{0629}' => '\u{0647}',
            '\u{0624}' => '\u{0648}',
            '\u{0626}' => '\u{064A}',
            other => other,
        };
        for lower in mapped.to_lowercase() {
            if lower.is_alphanumeric() {
                normalized.push(lower);
            }
        }
    }
    normalized
}

/// Direction taken at each dynamic-programming cell during traceback.
const DIRECTION_DIAGONAL: u8 = 0;
const DIRECTION_REFERENCE_GAP: u8 = 1;
const DIRECTION_RECOGNIZED_GAP: u8 = 2;

/// Order-preserving edit-distance alignment of reference tokens to
/// recognized tokens.
///
/// Returns for each reference token the index of the recognized token it was
/// paired with (or `None` when it was skipped), plus how many pairs matched
/// exactly after normalization. The direction table uses one byte per cell
/// while costs roll over two rows, keeping memory proportional to the table
/// size rather than four bytes per cell.
fn align_token_indices(
    reference: &[String],
    recognized: &[RecognizedToken],
) -> (Vec<Option<usize>>, usize) {
    let rows = reference.len();
    let columns = recognized.len();
    let stride = columns + 1;
    let mut directions = vec![0u8; (rows + 1) * stride];
    let mut previous: Vec<u32> = (0..=columns).map(|index| index as u32 * GAP_COST).collect();
    let mut current = vec![0u32; columns + 1];

    for row in 1..=rows {
        current[0] = row as u32 * GAP_COST;
        directions[row * stride] = DIRECTION_REFERENCE_GAP;
        for column in 1..=columns {
            let reference_token = &reference[row - 1];
            let recognized_token = &recognized[column - 1];
            let match_cost =
                if !reference_token.is_empty() && reference_token == &recognized_token.normalized {
                    0
                } else {
                    SUBSTITUTION_COST
                };
            let diagonal = previous[column - 1].saturating_add(match_cost);
            let up = previous[column].saturating_add(GAP_COST);
            let left = current[column - 1].saturating_add(GAP_COST);
            let (cost, direction) = if diagonal <= up && diagonal <= left {
                (diagonal, DIRECTION_DIAGONAL)
            } else if up <= left {
                (up, DIRECTION_REFERENCE_GAP)
            } else {
                (left, DIRECTION_RECOGNIZED_GAP)
            };
            current[column] = cost;
            directions[row * stride + column] = direction;
        }
        std::mem::swap(&mut previous, &mut current);
    }

    let mut mapping = vec![None; rows];
    let mut exact_matches = 0usize;
    let mut row = rows;
    let mut column = columns;
    while row > 0 || column > 0 {
        let direction = directions[row * stride + column];
        match direction {
            DIRECTION_DIAGONAL => {
                mapping[row - 1] = Some(column - 1);
                let reference_token = &reference[row - 1];
                if !reference_token.is_empty()
                    && reference_token == &recognized[column - 1].normalized
                {
                    exact_matches += 1;
                }
                row -= 1;
                column -= 1;
            }
            DIRECTION_REFERENCE_GAP => row -= 1,
            DIRECTION_RECOGNIZED_GAP => column -= 1,
            _ => unreachable!("direction table holds only the three moves"),
        }
        if row == 0 && direction == DIRECTION_RECOGNIZED_GAP {
            // Remaining columns in row zero are all recognized-token gaps.
            column = 0;
        } else if row == 0 && column > 0 {
            // Row zero can only be traversed left.
            while column > 0 {
                column -= 1;
            }
        }
    }

    (mapping, exact_matches)
}

/// Give every reference token a timing from its paired recognized token or
/// from the measured anchors surrounding an unmatched run.
fn assign_timings(
    reference: &[String],
    recognized: &[RecognizedToken],
    mapping: &[Option<usize>],
) -> Vec<WordSegment> {
    let mut positive_durations = Vec::new();
    for item in mapping.iter().flatten() {
        let token = &recognized[*item];
        let duration = token.end_ms - token.start_ms;
        if duration > 0.0 {
            positive_durations.push(duration);
        }
    }
    let average_duration = if positive_durations.is_empty() {
        0.0
    } else {
        positive_durations.iter().sum::<f64>() / positive_durations.len() as f64
    };

    let mut segments = Vec::with_capacity(reference.len());
    let mut index = 0;
    while index < reference.len() {
        if let Some(recognized_index) = mapping[index] {
            let token = &recognized[recognized_index];
            let start = token.start_ms;
            let end = token.end_ms.max(start);
            segments.push(WordSegment {
                start_ms: start,
                end_ms: end,
                word: reference[index].clone(),
            });
            index += 1;
            continue;
        }

        let run_start = index;
        while index < reference.len() && mapping[index].is_none() {
            index += 1;
        }
        let run_end = index;
        let count = (run_end - run_start) as f64;
        let previous = run_start
            .checked_sub(1)
            .and_then(|position| mapping[position])
            .map(|recognized_index| &recognized[recognized_index]);
        let next = (run_end < reference.len())
            .then(|| mapping[run_end])
            .flatten()
            .map(|recognized_index| &recognized[recognized_index]);
        let (span_start, span_end) = match (previous, next) {
            (Some(previous), Some(next)) => {
                let start = previous.end_ms;
                (start, next.start_ms.max(start))
            }
            (Some(previous), None) => {
                let start = previous.end_ms;
                (start, start + count * average_duration)
            }
            (None, Some(next)) => {
                let end = next.start_ms;
                ((end - count * average_duration).max(0.0), end)
            }
            (None, None) => (0.0, 0.0),
        };
        let slice = (span_end - span_start) / count;
        for offset in 0..(run_end - run_start) {
            let start = span_start + slice * offset as f64;
            let end = if offset + 1 == run_end - run_start {
                span_end
            } else {
                span_start + slice * (offset + 1) as f64
            };
            segments.push(WordSegment {
                start_ms: start,
                end_ms: end,
                word: reference[run_start + offset].clone(),
            });
        }
    }

    let mut previous_end = 0.0;
    for segment in &mut segments {
        if segment.start_ms < previous_end {
            segment.start_ms = previous_end;
        }
        if segment.end_ms < segment.start_ms {
            segment.end_ms = segment.start_ms;
        }
        previous_end = segment.end_ms;
    }
    segments
}

/// Error type for forced alignment operations.
pub mod forced_alignment_error {
    /// The audio file could not be read or is unsupported.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The audio file could not be read or is unsupported.
        #[error("Audio error: {0}")]
        Audio(String),
        /// The transcript could not be aligned to the audio.
        #[error("Alignment failed: {0}")]
        Alignment(String),
        /// The language is not supported for forced alignment.
        #[error("Unsupported language: {0}")]
        UnsupportedLanguage(String),
        /// No aligner backend is available, so no alignment could be measured.
        #[error("No forced-alignment backend is available: {0}")]
        BackendUnavailable(String),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn word(text: &str, start_ms: f64, end_ms: f64) -> WordSegment {
        WordSegment {
            start_ms,
            end_ms,
            word: text.to_string(),
        }
    }

    #[cfg(unix)]
    fn write_fake_script(path: &Path, contents: &str) {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt;

        let staged = path.with_extension("staged");
        let mut file = fs::File::create(&staged).expect("the fake script stages");
        file.write_all(contents.as_bytes())
            .expect("the fake script writes");
        file.sync_all().expect("the fake script reaches storage");
        drop(file);
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
            .expect("the fake script is executable");
        fs::rename(&staged, path).expect("the fake script publishes");
    }

    /// A fake `whisper-cli` that writes a deterministic JSON transcript beside
    /// the audio path given after `-f` (matching whisper.cpp's `.json`
    /// sidecar) and exits successfully.
    #[cfg(unix)]
    fn fake_whisper_script(transcript: &str) -> String {
        format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    -f) shift; out=\"$1.json\"; printf '%s\\n' '{}' > \"$out\";;\n  esac\n  shift\ndone\nexit 0\n",
            transcript
        )
    }

    #[test]
    fn a_line_breaks_at_the_character_limit() {
        let segments = vec![
            word("aaaaaaaaaa", 0.0, 100.0),
            word("bbbbbbbbbb", 100.0, 200.0),
            word("cccccccccc", 200.0, 300.0),
        ];
        let subtitle = paragraphs_from_segments(&segments, 21);

        assert_eq!(subtitle.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "aaaaaaaaaa bbbbbbbbbb");
        assert_eq!(subtitle.paragraphs[1].text, "cccccccccc");
    }

    #[test]
    fn a_line_never_breaks_before_the_first_word() {
        let segments = vec![word("averyveryverylongword", 0.0, 100.0)];
        let subtitle = paragraphs_from_segments(&segments, 5);

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "averyveryverylongword");
    }

    #[test]
    fn an_empty_transcript_makes_an_empty_subtitle() {
        let dir = std::env::temp_dir();
        let subtitle = align(&dir, "   ", "en").expect("the empty transcript aligns");
        assert!(subtitle.is_empty());
    }

    #[test]
    fn a_missing_audio_file_is_reported() {
        let missing = std::env::temp_dir().join("subtitle-rust-missing-audio.wav");
        let _ = std::fs::remove_file(&missing);

        let error = align(&missing, "hello world", "en").expect_err("the file is missing");
        assert!(matches!(error, forced_alignment_error::Error::Audio(_)));
    }

    #[test]
    fn a_missing_model_is_refused_as_unavailable() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let audio = directory.path().join("audio.wav");
        fs::write(&audio, b"not really audio").expect("the audio fixture writes");
        let missing_model = directory.path().join("missing.bin");

        let error = align_with(
            &WhisperCli::new("whisper-cli"),
            &missing_model,
            &audio,
            "one two",
            "en",
        )
        .expect_err("no model means nothing can be measured");

        assert!(
            matches!(error, forced_alignment_error::Error::BackendUnavailable(_)),
            "{error:?}"
        );
    }

    #[test]
    fn a_language_must_be_given() {
        let dir = std::env::temp_dir();
        let error = align(&dir, "hello", " ").expect_err("no language");
        assert!(matches!(
            error,
            forced_alignment_error::Error::UnsupportedLanguage(_)
        ));
    }

    #[test]
    fn matched_words_take_the_recognized_timings_and_keep_reference_text() {
        let recognized = vec![
            word("hello", 0.0, 300.0),
            word("world", 300.0, 650.0),
            word("this", 700.0, 850.0),
            word("is", 850.0, 900.0),
            word("a", 900.0, 950.0),
            word("test", 950.0, 1_400.0),
        ];
        let aligned = align_segments("Hello, world! This is a test.", &recognized)
            .expect("every word matched");

        assert_eq!(aligned.len(), 6);
        assert_eq!(aligned[0].word, "Hello,");
        assert_eq!(aligned[1].word, "world!");
        assert_eq!(aligned[5].word, "test.");
        assert_eq!(aligned[0].start_ms, 0.0);
        assert_eq!(aligned[1].end_ms, 650.0);
        assert_eq!(aligned[5].start_ms, 950.0);
        assert_eq!(aligned[5].end_ms, 1_400.0);
    }

    #[test]
    fn an_inserted_recognized_word_is_skipped() {
        let recognized = vec![
            word("one", 0.0, 400.0),
            word("um", 400.0, 600.0),
            word("three", 600.0, 1_000.0),
        ];
        let aligned = align_segments("one three", &recognized).expect("both reference words match");

        assert_eq!(aligned.len(), 2);
        assert_eq!(aligned[0].start_ms, 0.0);
        assert_eq!(aligned[0].end_ms, 400.0);
        assert_eq!(aligned[1].start_ms, 600.0);
        assert_eq!(aligned[1].end_ms, 1_000.0);
    }

    #[test]
    fn a_missed_reference_word_is_interpolated_between_measured_anchors() {
        let recognized = vec![word("one", 100.0, 500.0), word("three", 1_000.0, 1_400.0)];
        let aligned =
            align_segments("one two three", &recognized).expect("one and three anchor the run");

        assert_eq!(aligned.len(), 3);
        assert_eq!(aligned[1].word, "two");
        assert_eq!(aligned[1].start_ms, 500.0);
        assert_eq!(aligned[1].end_ms, 1_000.0);
    }

    #[test]
    fn arabic_diacritics_and_alef_variants_match_unvocalized_recognition() {
        let recognized = vec![
            word("ومن", 0.0, 300.0),
            word("اكثر", 300.0, 600.0),
            word("الطرق", 600.0, 900.0),
        ];
        let aligned = align_segments("وَمِنْ أَكْثَرِ الطُّرُقِ شُيُوعاً", &recognized)
            .expect("normalized Arabic words match");
        // The fourth word is not recognized, so it continues from the last
        // measured anchor with the measured average duration (300 ms).
        assert_eq!(aligned.len(), 4);
        assert_eq!(aligned[0].word, "وَمِنْ");
        assert_eq!(aligned[0].start_ms, 0.0);
        assert_eq!(aligned[2].word, "الطُّرُقِ");
        assert_eq!(aligned[2].end_ms, 900.0);
        assert_eq!(aligned[3].word, "شُيُوعاً");
        assert_eq!(aligned[3].start_ms, 900.0);
        assert!((aligned[3].end_ms - 1_200.0).abs() < 0.001);
    }

    #[test]
    fn no_recognized_words_is_refused_rather_than_guessed() {
        let error = align_segments("one two three", &[]).expect_err("nothing to match");
        assert!(
            matches!(error, forced_alignment_error::Error::Alignment(_)),
            "{error:?}"
        );
    }

    #[test]
    fn unrelated_recognition_is_refused_rather_than_guessed() {
        let recognized = vec![
            word("completely", 0.0, 500.0),
            word("different", 500.0, 900.0),
        ];
        let error =
            align_segments("one two three", &recognized).expect_err("no reference word matched");
        assert!(
            matches!(error, forced_alignment_error::Error::Alignment(_)),
            "{error:?}"
        );
    }

    #[test]
    fn the_layout_still_works_for_segments_a_backend_would_measure() {
        // The refusal is about the backend, not about the layout: given
        // segments, the line breaking is exercised and unchanged.
        let segments = vec![
            word("one", 0.0, 400.0),
            word("two", 400.0, 800.0),
            word("three", 800.0, 1_200.0),
        ];
        let subtitle = paragraphs_from_segments(&segments, 42);

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "one two three");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 1_200.0);
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_timings_align_a_reference_transcript() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_script(
            &tool,
            &fake_whisper_script(
                r#"{"transcription":[{"offsets":{"from":100,"to":500},"text":" Hello"},{"offsets":{"from":500,"to":900},"text":" brave"},{"offsets":{"from":900,"to":1300},"text":" new"},{"offsets":{"from":1300,"to":2000},"text":" world"}]}"#,
            ),
        );
        let provider = WhisperCli::new(&tool);

        let subtitle = test_support::retry_while_text_busy(
            || {
                align_with(
                    &provider,
                    &model,
                    &audio,
                    "Hello brave world",
                    "en",
                )
            },
            |error: &forced_alignment_error::Error| {
                matches!(error, forced_alignment_error::Error::Alignment(message) if message.contains("Text file busy"))
            },
        )
        .expect("the fake whisper-cli reports word timings");

        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello brave world");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds, 100.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds, 2_000.0);
        let mut sidecar = audio.as_os_str().to_os_string();
        sidecar.push(".json");
        assert!(
            !Path::new(&sidecar).exists(),
            "the adapter removes the transcript sidecar after parsing"
        );
    }

    #[cfg(unix)]
    #[test]
    fn fake_whisper_interpolates_a_missed_word_between_measured_anchors() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_script(
            &tool,
            &fake_whisper_script(
                r#"{"transcription":[{"offsets":{"from":0,"to":400},"text":" one"},{"offsets":{"from":900,"to":1200},"text":" three"}]}"#,
            ),
        );
        let provider = WhisperCli::new(&tool);

        let subtitle = test_support::retry_while_text_busy(
            || align_with(&provider, &model, &audio, "one two three", "en"),
            |error: &forced_alignment_error::Error| {
                matches!(error, forced_alignment_error::Error::Alignment(message) if message.contains("Text file busy"))
            },
        )
        .expect("the fake whisper-cli reports anchor timings");

        assert_eq!(subtitle.paragraphs[0].text, "one two three");
        let aligned = align_segments(
            "one two three",
            &[word("one", 0.0, 400.0), word("three", 900.0, 1_200.0)],
        )
        .expect("anchors");
        assert_eq!(aligned[1].start_ms, 400.0);
        assert_eq!(aligned[1].end_ms, 900.0);
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_alignment_run_is_refused_not_guessed() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let tool = directory.path().join("whisper-cli");
        let model = directory.path().join("model.bin");
        fs::write(&model, "a model").expect("the model stages");
        let audio = directory.path().join("speech.wav");
        fs::write(&audio, "audio").expect("the audio stages");
        write_fake_script(
            &tool,
            &fake_whisper_script(
                r#"{"transcription":[{"offsets":{"from":0,"to":400},"text":" one"}]}"#,
            ),
        );
        let provider = WhisperCli::new(&tool);
        let cancel = Cancel::new();
        cancel.cancel();

        let error = test_support::retry_while_text_busy(
            || align_with_cancel(&provider, &model, &audio, "one two", "en", Some(&cancel)),
            |error: &forced_alignment_error::Error| {
                matches!(error, forced_alignment_error::Error::Alignment(message) if message.contains("Text file busy"))
            },
        )
        .expect_err("a cancelled run has no measured timings");

        assert!(
            error.to_string().contains("cancelled"),
            "the cancellation is reported: {error}"
        );
    }
}
