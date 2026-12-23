# ASR Benchmarks and Evaluation Status

## Measured result: Rust `asr-engine` adapter with whisper.cpp on 30 FLEURS `ar_eg` clips

A local, controlled run of the application's own `asr_engine::runtime::WhisperCli`
adapter against a real `whisper-cli` (whisper.cpp `1.9.6-dev`) on the first 30
rows of the same pinned FLEURS `ar_eg` test split (341.5 s of audio,
revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC-BY-4.0):

- Commit `22fb52f` adds the reproducible harness
  `crates/asr-engine/examples/evaluate_arabic.rs` and the evidence under
  `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/` (manifest with input/model/binary
  hashes, per-clip references and hypotheses, `comparison.json`, README).
- Host: aarch64 Linux 6.17.0-PRoot-Distro (Termux/PRoot), 8 logical CPUs,
  CPU-only, `-t 4`, one fresh `whisper-cli` process per clip (model loaded per
  clip); 30/30 transcriptions succeeded for each model, 0 empty hypotheses.
- An independent Python Levenshtein recomputation from the stored texts matched
  every Rust aggregate edit count and rate.

| Model | Strict WER | Normalized WER | Strict CER | Normalized CER | Wall time | Process-per-clip RTF |
|---|---:|---:|---:|---:|---:|---:|
| `ggml-base.bin` | 53.8983% | 44.3316% | 17.2120% | 13.7168% | 259.73 s | 0.76055 |
| `ggml-tiny.bin` | 64.4068% | 57.0220% | 23.3312% | 19.6052% | 298.06 s | 0.87279 |

These numbers are higher than the CrispASR run above on the same 30 clips
(Rumble-2-Flash normalized WER 14.1156%, Qwen3-ASR 19.8980%). Strict reference
counts match exactly (590 words, 3,056 characters); normalized character counts
match (2,938) while the normalized word denominators differ slightly (591 here
vs 588 in the earlier scorer, a 3-token separator-handling difference). This is
a measurement of the two smallest whisper models through the Rust adapter, not
a claim that whisper is the best Arabic engine. Limits: 30 of 428 clips, one
dialect (Egyptian Arabic), one local run, whisper.cpp default decoding with
`-l ar -sow -ml 1` and no VAD/prompt/tuning; the single wall-time ordering
(`tiny` slower than `base`) is host/thermal noise, not a throughput ranking.
D-025 is closed as a measurement gap by `22fb52f`; larger whisper models and
other dialects remain unmeasured.

## Measured result: 30 FLEURS `ar_eg` clips, two CPU models

A real, controlled inference run completed successfully for both models on the same 30 clips and Ubuntu 24.04 x64 runner:

- [GitHub Actions run 48737091031](https://github.com/zeiad6/subtitleedit/actions/runs/48737091031), head `a3c2b35ffed9b5b152c0165a25e2fa4ec18adb0a`.
- Artifact `asr-fleurs-ar_eg-30-clips` / ID `16496449390`.
- Machine-readable evidence: `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/`.
- CrispASR v0.8.56 CPU; engine, model and FLEURS audio archive hashes verified.
- First 30 rows of the pinned test TSV; 341.5 seconds of audio; **30/30 successful transcriptions per model, no failures**.

| Model | Strict WER | Normalized WER | Strict CER | Normalized CER | Wall time | Process-per-clip RTF | Peak RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rumble-2-Flash Q8_0 | 23.2203% | 14.1156% | 7.1662% | 4.6971% | 81.437 s | 0.23847 | 1,208,436 KiB |
| Qwen3-ASR 0.6B Q4_K | 30.3390% | 19.8980% | 10.0131% | 7.3519% | 94.936 s | 0.27800 | 1,207,300 KiB |

Rumble's normalized WER was **5.7823 percentage points lower** in this exact run, a 29.0598% relative reduction. Its RTF was 14.2196% lower. Aggregate CPU utilization was 376.97% for Rumble and 377.59% for Qwen, derived from every clip's `/usr/bin/time -v` record.

### Interpretation limits

This is one run over one Arabic configuration. It shows lower errors and process time for Rumble **on this exact 30-clip subset**. It is not a universal model ranking, a statistical significance test, a full 428-clip result, an English evaluation, a dialect leaderboard, or a persistent-server throughput benchmark. Timing includes a fresh process/model initialization for every clip. VRAM was not used or measured.

No claim is made that application code improved recognition accuracy: the comparison is between two existing models run by the same engine and scorer.

## Scoring harness CI

Workflow `.github/workflows/asr-eval.yml` also passes. It validates strict/normalized WER/CER, Arabic-aware normalization, timestamps, DER, schemas and canonical golden JSON. That synthetic suite proves the calculator, independently of the real inference run above.

## Dataset identity

Source: Hugging Face `google/fleurs` at immutable revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, licensed **CC-BY-4.0**.

| Config | Test clips identified | Current inference coverage |
|---|---:|---|
| `ar_eg` | 428 | First 30 clips evaluated for both models |
| `en_us` | 647 | Source metadata identified; **not run** |

The audio archive's LFS SHA-256 was verified before extracting the selected clips. The TSV's measured SHA-256, engine/model hashes and runtime manifests are retained. No additional Arabic FLEURS subset is claimed.

## Required next comparisons

`tools/asr-eval/BENCHMARK.md` is the authoritative protocol. Future runs should:

1. retain the same pinned inputs and run all 428 `ar_eg` clips before calling this a full-config result;
2. run `en_us` for multilingual comparison and separately licensed corpora for other Arabic dialects;
3. preserve raw hypotheses and repeat timing-sensitive comparisons to measure variability;
4. keep clean-audio controls and any VAD/noise/separation settings explicit;
5. use authorized GPU infrastructure for VRAM/CUDA/TensorRT results rather than assigning zero to unavailable counters;
6. retain timestamps/DER for engines that produce the required paired timing and speaker evidence.

## Leaderboard status

| Category | Evidence-backed status |
|---|---|
| Best Arabic model in this exact comparison | Rumble has the lower measured WER/CER and RTF; no universal claim |
| Best multilingual model | **Not determined — `en_us` and other language runs absent** |
| Best CPU model overall | **Not determined — only two models, one dataset and one run** |
| Best NVIDIA GPU model | **Blocked — no authorized GPU environment** |
| Best speed/accuracy balance in this comparison | Rumble is better on both measures in this run; broader comparison required |
| Best low-memory model | **Not determined — peak RSS is nearly identical and this is one measurement per model** |
