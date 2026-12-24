//! Measure the Rust `asr-engine` whisper.cpp adapter on a FLEURS Arabic split.
//!
//! The harness reads the first `--clips` rows of the pinned FLEURS test TSV
//! (`data/ar_eg/test.tsv` from `google/fleurs`), transcribes the matching WAV
//! files through [`WhisperCli`] with `-l ar`, and reports strict and
//! Arabic-normalized word/character error rates. Audio and model weights stay
//! outside the repository; only the small JSON report this writes is meant to
//! be committed under `AUDIT/results/`.
//!
//! Usage:
//!
//! ```text
//! cargo run -p asr-engine --example evaluate_arabic --locked -- \
//!   --tsv data/ar_eg/test.tsv \
//!   --audio-dir data/ar_eg/audio/test \
//!   --model /path/to/ggml-base.bin \
//!   --clips 30 \
//!   --output report.json
//! ```
//!
//! `whisper-cli` is resolved through `SUBTITLE_RUST_WHISPER_CLI` and `PATH`, or
//! named explicitly with `--binary`.

use std::error::Error;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use asr_engine::runtime::WhisperCli;
use serde_json::{Value, json};

/// Cap for the TSV and report readers; the full FLEURS test TSV is ~324 KiB.
const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;

struct Options {
    tsv: PathBuf,
    audio_dir: PathBuf,
    model: PathBuf,
    binary: Option<PathBuf>,
    clips: usize,
    output: Option<PathBuf>,
}

struct Utterance {
    id: String,
    audio: String,
    reference: String,
    hypothesis: String,
    elapsed_seconds: f64,
}

#[derive(Clone, Copy, Default)]
struct EditCounts {
    substitutions: usize,
    deletions: usize,
    insertions: usize,
}

impl EditCounts {
    fn distance(self) -> usize {
        self.substitutions + self.deletions + self.insertions
    }
}

fn parse_options() -> Result<Options, Box<dyn Error>> {
    let mut tsv = None;
    let mut audio_dir = None;
    let mut model = None;
    let mut binary = None;
    let mut clips = 30usize;
    let mut output = None;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        let mut take_value = || -> Result<String, Box<dyn Error>> {
            args.next()
                .ok_or_else(|| format!("missing value after {argument}").into())
        };
        match argument.as_str() {
            "--tsv" => tsv = Some(PathBuf::from(take_value()?)),
            "--audio-dir" => audio_dir = Some(PathBuf::from(take_value()?)),
            "--model" => model = Some(PathBuf::from(take_value()?)),
            "--binary" => binary = Some(PathBuf::from(take_value()?)),
            "--clips" => {
                let value = take_value()?;
                clips = value
                    .parse()
                    .map_err(|error| format!("invalid --clips {value}: {error}"))?;
            }
            "--output" => output = Some(PathBuf::from(take_value()?)),
            "--help" | "-h" => {
                return Err(
                    "usage: evaluate_arabic --tsv <test.tsv> --audio-dir <dir> --model <ggml> [--binary <whisper-cli>] [--clips 30] [--output <report.json>]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }
    if clips == 0 {
        return Err("--clips must be greater than zero".into());
    }
    Ok(Options {
        tsv: tsv.ok_or("--tsv is required")?,
        audio_dir: audio_dir.ok_or("--audio-dir is required")?,
        model: model.ok_or("--model is required")?,
        binary,
        clips,
        output,
    })
}

fn read_text_capped(path: &Path) -> Result<String, Box<dyn Error>> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut reader = file.take((MAX_TEXT_BYTES + 1) as u64);
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() > MAX_TEXT_BYTES {
            return Err(format!("{} exceeds {MAX_TEXT_BYTES} bytes", path.display()).into());
        }
    }
    String::from_utf8(bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", path.display()).into())
}

fn delta(current: (usize, EditCounts), candidate: (usize, EditCounts)) -> Option<EditCounts> {
    if candidate.0 < current.0 {
        Some(candidate.1)
    } else {
        None
    }
}

fn edit_counts<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> EditCounts {
    let mut table = vec![vec![EditCounts::default(); hypothesis.len() + 1]; reference.len() + 1];
    for (index, row) in table.iter_mut().enumerate() {
        row[0].deletions = index;
    }
    for (index, cell) in table[0].iter_mut().enumerate() {
        cell.insertions = index;
    }
    for i in 1..=reference.len() {
        for j in 1..=hypothesis.len() {
            let mut best = table[i - 1][j - 1];
            if reference[i - 1] != hypothesis[j - 1] {
                best.substitutions += 1;
            }
            let best_distance = best.distance();
            let mut current = (best_distance, best);
            let mut deletion = table[i - 1][j];
            deletion.deletions += 1;
            if let Some(candidate) = delta(current, (deletion.distance(), deletion)) {
                current = (deletion.distance(), candidate);
            }
            let mut insertion = table[i][j - 1];
            insertion.insertions += 1;
            if let Some(candidate) = delta(current, (insertion.distance(), insertion)) {
                current = (insertion.distance(), candidate);
            }
            table[i][j] = current.1;
        }
    }
    table[reference.len()][hypothesis.len()]
}

fn strict_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

fn skeletons(text: &str) -> Vec<String> {
    let mut normalized = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\u{0640}' || ('\u{064B}'..='\u{065F}').contains(&ch) || ch == '\u{0670}' {
            continue;
        }
        let mapped = match ch {
            '\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0671}' => '\u{0627}',
            '\u{0649}' => '\u{064A}',
            '\u{0629}' => '\u{0647}',
            '\u{0624}' => '\u{0648}',
            '\u{0626}' => '\u{064A}',
            other => other,
        };
        if mapped.is_alphanumeric() {
            normalized.push(mapped);
        } else {
            normalized.push(' ');
        }
    }
    normalized.split_whitespace().map(str::to_string).collect()
}

fn char_tokens(text: &str, skeleton: bool) -> Vec<char> {
    if skeleton {
        skeletons(text)
            .into_iter()
            .flat_map(|word| word.chars().collect::<Vec<_>>())
            .collect()
    } else {
        text.chars().filter(|ch| !ch.is_whitespace()).collect()
    }
}

fn score(reference: &str, hypothesis: &str, words: bool, skeleton: bool) -> Value {
    let counts = if words {
        let reference_tokens = if skeleton {
            skeletons(reference)
        } else {
            strict_words(reference)
        };
        let hypothesis_tokens = if skeleton {
            skeletons(hypothesis)
        } else {
            strict_words(hypothesis)
        };
        let reference_length = reference_tokens.len();
        let counts = edit_counts(&reference_tokens, &hypothesis_tokens);
        (counts, reference_length)
    } else {
        let reference_tokens = char_tokens(reference, skeleton);
        let hypothesis_tokens = char_tokens(hypothesis, skeleton);
        let reference_length = reference_tokens.len();
        let counts = edit_counts(&reference_tokens, &hypothesis_tokens);
        (counts, reference_length)
    };
    let (counts, reference_length) = counts;
    let rate = if reference_length == 0 {
        Value::Null
    } else {
        json!(counts.distance() as f64 / reference_length as f64)
    };
    json!({
        "rate": rate,
        "reference_length": reference_length,
        "substitutions": counts.substitutions,
        "deletions": counts.deletions,
        "insertions": counts.insertions,
        "distance": counts.distance(),
        "undefined_reason": if reference_length == 0 { Some("empty reference") } else { None },
    })
}

fn load_rows(path: &Path, clips: usize) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let text = read_text_capped(path)?;
    let rows = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let _speaker_id = fields.next()?;
            let filename = fields.next()?.trim().to_string();
            let transcription = fields.next()?.trim().to_string();
            if filename.is_empty() || transcription.is_empty() {
                None
            } else {
                Some((filename, transcription))
            }
        })
        .collect::<Vec<_>>();
    if rows.len() < clips {
        return Err(format!(
            "{} has only {} usable rows; {clips} requested",
            path.display(),
            rows.len()
        )
        .into());
    }
    Ok(rows.into_iter().take(clips).collect())
}

fn main() -> Result<(), Box<dyn Error>> {
    let options = parse_options()?;
    let rows = load_rows(&options.tsv, options.clips)?;
    let binary = match options.binary {
        Some(path) => WhisperCli::new(path),
        None => WhisperCli::discover()?,
    };
    let version = binary.version()?;
    let provider = binary
        .with_model(options.model.clone())?
        .with_language("ar")?;

    let mut utterances = Vec::with_capacity(rows.len());
    let mut total_seconds = 0.0;
    for (index, (audio, reference)) in rows.into_iter().enumerate() {
        let audio_path = options.audio_dir.join(&audio);
        let started = Instant::now();
        let segments = provider
            .transcribe_file(&audio_path, None, None, None)
            .map_err(|error| format!("{}: {error}", audio_path.display()))?;
        let elapsed_seconds = started.elapsed().as_secs_f64();
        total_seconds += elapsed_seconds;
        let hypothesis = segments
            .iter()
            .map(|segment| segment.word.trim())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let stem = audio.strip_suffix(".wav").unwrap_or(&audio);
        utterances.push(Utterance {
            id: format!("ar_eg-test-{:04}-{stem}", index + 1),
            audio,
            reference,
            hypothesis,
            elapsed_seconds,
        });
    }

    let mut strict_wer = EditCounts::default();
    let mut strict_wer_ref = 0usize;
    let mut strict_cer = EditCounts::default();
    let mut strict_cer_ref = 0usize;
    let mut normalized_wer = EditCounts::default();
    let mut normalized_wer_ref = 0usize;
    let mut normalized_cer = EditCounts::default();
    let mut normalized_cer_ref = 0usize;
    let mut per_utterance = Vec::with_capacity(utterances.len());
    for utterance in &utterances {
        let strict_w = score(&utterance.reference, &utterance.hypothesis, true, false);
        let strict_c = score(&utterance.reference, &utterance.hypothesis, false, false);
        let normalized_w = score(&utterance.reference, &utterance.hypothesis, true, true);
        let normalized_c = score(&utterance.reference, &utterance.hypothesis, false, true);
        strict_wer.substitutions += strict_w["substitutions"].as_u64().unwrap_or(0) as usize;
        strict_wer.deletions += strict_w["deletions"].as_u64().unwrap_or(0) as usize;
        strict_wer.insertions += strict_w["insertions"].as_u64().unwrap_or(0) as usize;
        strict_wer_ref += strict_w["reference_length"].as_u64().unwrap_or(0) as usize;
        strict_cer.substitutions += strict_c["substitutions"].as_u64().unwrap_or(0) as usize;
        strict_cer.deletions += strict_c["deletions"].as_u64().unwrap_or(0) as usize;
        strict_cer.insertions += strict_c["insertions"].as_u64().unwrap_or(0) as usize;
        strict_cer_ref += strict_c["reference_length"].as_u64().unwrap_or(0) as usize;
        normalized_wer.substitutions +=
            normalized_w["substitutions"].as_u64().unwrap_or(0) as usize;
        normalized_wer.deletions += normalized_w["deletions"].as_u64().unwrap_or(0) as usize;
        normalized_wer.insertions += normalized_w["insertions"].as_u64().unwrap_or(0) as usize;
        normalized_wer_ref += normalized_w["reference_length"].as_u64().unwrap_or(0) as usize;
        normalized_cer.substitutions +=
            normalized_c["substitutions"].as_u64().unwrap_or(0) as usize;
        normalized_cer.deletions += normalized_c["deletions"].as_u64().unwrap_or(0) as usize;
        normalized_cer.insertions += normalized_c["insertions"].as_u64().unwrap_or(0) as usize;
        normalized_cer_ref += normalized_c["reference_length"].as_u64().unwrap_or(0) as usize;
        per_utterance.push(json!({
            "id": utterance.id,
            "audio": utterance.audio,
            "reference_text": utterance.reference,
            "hypothesis_text": utterance.hypothesis,
            "transcribe_seconds": utterance.elapsed_seconds,
            "strict": { "wer": strict_w, "cer": strict_c },
            "normalized": { "wer": normalized_w, "cer": normalized_c },
        }));
    }

    let aggregate = |counts: EditCounts, reference_length: usize| -> Value {
        json!({
            "rate": if reference_length == 0 { Value::Null } else { json!(counts.distance() as f64 / reference_length as f64) },
            "reference_length": reference_length,
            "substitutions": counts.substitutions,
            "deletions": counts.deletions,
            "insertions": counts.insertions,
            "distance": counts.distance(),
            "utterances_evaluated": utterances.len(),
            "undefined_reason": if reference_length == 0 { Some("empty reference") } else { None },
        })
    };

    let report = json!({
        "schema_version": "1.0",
        "dataset": {
            "name": "google/fleurs ar_eg test",
            "revision": "70bb2e84b976b7e960aa89f1c648e09c59f894dd",
            "license": "cc-by-4.0",
            "selection": "first N TSV rows, not a random sample",
            "clips": utterances.len(),
        },
        "adapter": {
            "crate": "asr-engine",
            "runtime": "whisper.cpp CLI through asr_engine::runtime::WhisperCli",
            "binary_version": version,
            "language": "ar",
            "model_file": options.model.file_name().map(|name| name.to_string_lossy().into_owned()),
        },
        "normalization": {
            "strict": "Unicode whitespace word split; punctuation and diacritics kept; CER drops whitespace only",
            "normalized": "strip tatweel and Arabic diacritics U+064B..U+065F/U+0670; alef variants -> alef, alef maqsura -> ya, ta marbuta -> ha, hamza carriers normalized; non-alphanumeric characters become word separators; CER drops separators",
        },
        "aggregate": {
            "clips": utterances.len(),
            "elapsed_seconds": total_seconds,
            "strict": {
                "wer": aggregate(strict_wer, strict_wer_ref),
                "cer": aggregate(strict_cer, strict_cer_ref),
            },
            "normalized": {
                "wer": aggregate(normalized_wer, normalized_wer_ref),
                "cer": aggregate(normalized_cer, normalized_cer_ref),
            },
        },
        "utterances": per_utterance,
    });

    if let Some(output) = options.output {
        std::fs::write(&output, serde_json::to_vec_pretty(&report)?)
            .map_err(|error| format!("{}: {error}", output.display()))?;
    }
    println!(
        "{} clips; strict WER {:.4}%, normalized WER {:.4}%, normalized CER {:.4}%, {:.2} s",
        utterances.len(),
        report["aggregate"]["strict"]["wer"]["rate"]
            .as_f64()
            .unwrap_or(f64::NAN)
            * 100.0,
        report["aggregate"]["normalized"]["wer"]["rate"]
            .as_f64()
            .unwrap_or(f64::NAN)
            * 100.0,
        report["aggregate"]["normalized"]["cer"]["rate"]
            .as_f64()
            .unwrap_or(f64::NAN)
            * 100.0,
        total_seconds
    );
    Ok(())
}
