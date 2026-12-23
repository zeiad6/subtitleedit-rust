# FLEURS `ar_eg` / whisper.cpp through `asr-engine` — 30 clips

Local measurement of the Rust `asr-engine` adapter (`WhisperCli`) spawning a real
`whisper-cli` from whisper.cpp on the first 30 rows of the pinned FLEURS
`ar_eg` test split. The harness is committed at
`crates/asr-engine/examples/evaluate_arabic.rs`; it runs the same
`WhisperCli::transcribe_file` path the application uses.

## Controlled inputs

- Dataset: `google/fleurs`, `ar_eg`, test split, revision
  `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC-BY-4.0. TSV SHA-256
  `af9b9aa3f99c39f90e7f8417f10f2f45a7f783441c6a27abfc2c1bededed4af1`;
  audio archive SHA-256
  `787dc348725c0924ff58c8e379d4ef41a7e488dc2ab2990a0eba4a063856edb1`
  (243,532,527 bytes).
- Selection: first 30 TSV rows, not a random sample — 341.5 seconds of audio
  (4.02–18.6 s per clip), the same subset as
  `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/`.
- Engine: `whisper-cli` from whisper.cpp, version `1.9.6-dev`, built locally;
  binary SHA-256 `56f7039fd21e027d78768ee40f8bd02160d3e5e3e6b1f93f3a58350c8c364e1f`.
  The adapter invoked it with `-m <model> -f <audio> -sow -ml 1 --output-json -t 4 -l ar`.
- Models: `ggml-base.bin` (147,951,465 bytes, SHA-256
  `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`) and
  `ggml-tiny.bin` (77,691,713 bytes, SHA-256
  `be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21`).
- Host: aarch64 Linux 6.17.0-PRoot-Distro (Termux/PRoot), 8 logical CPUs,
  CPU-only inference, 4 whisper threads. `WhisperCli` starts one fresh
  `whisper-cli` process per clip, so model loading is repeated for every clip.
- **30/30 successful transcriptions per model, 0 failures, 0 empty
  hypotheses.**

## Results

| Model | Strict WER | Normalized WER | Strict CER | Normalized CER | Wall time | Process-per-clip RTF |
|---|---:|---:|---:|---:|---:|---:|
| `ggml-base.bin` | 53.8983% | 44.3316% | 17.2120% | 13.7168% | 259.73 s | 0.76055 |
| `ggml-tiny.bin` | 64.4068% | 57.0220% | 23.3312% | 19.6052% | 298.06 s | 0.87279 |

Aggregate edit counts are stored in `comparison.json` and each per-clip
reference/hypothesis pair plus its strict/normalized counts in
`base/report.json` and `tiny/report.json`. The Rust harness aggregate was
independently recomputed from those stored texts with a Python Levenshtein
implementation; all four rates and all edit counts matched for both models.

### Scoring

- **Strict**: words split on Unicode whitespace; punctuation and diacritics
  kept; CER drops whitespace only.
- **Normalized**: strip tatweel and Arabic diacritics
  `U+064B..U+065F`/`U+0670`; alef variants (`أ إ آ ٱ`) → `ا`; alef maqsura (`ى`)
  → `ي`; ta marbuta (`ة`) → `ه`; `ؤ` → `و`; `ئ` → `ي`; non-alphanumeric
  characters become word separators; CER counts alphanumeric characters only.
- Reference counts for these 30 clips: strict 590 words / 3,056 characters
  (identical to the earlier CrispASR benchmark), normalized 2,938 characters
  (identical), normalized 591 words (the earlier scorer reported 588; the
  separator rule differs on three tokens). Strict WER/CER denominators are
  therefore directly comparable; normalized WER denominators differ by 0.5%.

### Reading the numbers

This measures the Rust adapter end-to-end on Arabic and records the quality of
the two smallest whisper.cpp models on this Egyptian-Arabic read-speech subset.
The errors are substantially higher than the previously recorded CrispASR run
on the same 30 clips (Rumble-2-Flash Q8_0: normalized WER 14.1156%; Qwen3-ASR
0.6B Q4_K: 19.8980%). That is reported as measured: whisper `base`/`tiny` are
not a competitive Arabic default on this subset. The run uses whisper.cpp
default decoding except for the adapter's `-l ar -sow -ml 1`; no VAD, no prompt,
no per-model tuning, and no larger whisper model was downloaded.

Limits: 30 of 428 clips, one dialect (Egyptian Arabic), one run, one local
arm64 host. Timings are a single process-per-clip wall-clock measurement with
host load and thermal variation (the `tiny` run happened to take longer than
`base`; this is not a throughput ranking). No claim is made about whisper
models beyond the two measured, other Arabic dialects, GPU speed, or quality
parity with other engines.

## Files

- `manifest.json`: dataset/harness/engine/model/host identity, hashes, scoring
  description and attribution.
- `comparison.json`: per-model aggregate edit counts, rates, wall time and RTF.
- `<model>/report.json`: raw references, hypotheses, per-clip transcribe time
  and strict/normalized counts.
- `base/` = `ggml-base.bin`, `tiny/` = `ggml-tiny.bin`.

Audio, model weights and the local `whisper-cli` binary are not committed.

## Reproducing

```text
cargo run -q -p asr-engine --example evaluate_arabic --locked -- \
  --tsv <data/ar_eg/test.tsv> \
  --audio-dir <data/ar_eg/audio/test> \
  --model /path/to/ggml-base.bin \
  --binary /path/to/whisper-cli \
  --clips 30 \
  --output base-report.json
```

`whisper-cli` can also be discovered through `SUBTITLE_RUST_WHISPER_CLI` or
`PATH`. FLEURS is licensed CC-BY-4.0; attribute Google FLEURS when reusing the
transcripts or audio.
