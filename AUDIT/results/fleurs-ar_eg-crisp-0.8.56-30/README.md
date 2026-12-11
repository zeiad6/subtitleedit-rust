# FLEURS `ar_eg` / CrispASR CPU evidence — 30 clips

Source: GitHub Actions [run 48737091031](https://github.com/zeiad6/subtitleedit/actions/runs/48737091031), artifact `asr-fleurs-ar_eg-30-clips` / artifact ID `16496449390`, head `a3c2b35ffed9b5b152c0165a25e2fa4ec18adb0a`.

## Controlled inputs

- Dataset: `google/fleurs`, `ar_eg`, test split, revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC-BY-4.0.
- Selection: first 30 TSV rows, not a random sample; 341.5 seconds of audio.
- Engine: CrispASR v0.8.56 Linux x64 CPU, archive SHA-256 verified.
- Models: Rumble-2-Flash Q8_0 and Qwen3-ASR 0.6B Q4_K, each model SHA-256/size verified.
- Execution: one fresh process per clip on the same Ubuntu 24.04 runner; all 60 transcription processes succeeded.

## Results

| Model | Strict WER | Normalized WER | Strict CER | Normalized CER | Wall time | Process-per-clip RTF | Peak RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rumble-2-Flash Q8_0 | 23.2203% | 14.1156% | 7.1662% | 4.6971% | 81.437 s | 0.23847 | 1,208,436 KiB |
| Qwen3-ASR 0.6B Q4_K | 30.3390% | 19.8980% | 10.0131% | 7.3519% | 94.936 s | 0.27800 | 1,207,300 KiB |

Rumble's normalized WER was 5.7823 percentage points lower in this exact run (29.0598% relative reduction). Its process-per-clip RTF was 14.2196% lower. Aggregate CPU utilization from `/usr/bin/time -v` was 376.97% for Rumble and 377.59% for Qwen on the multi-core runner.

These are measured results for this exact 30-clip subset and configuration. They are not a universal ranking, a full 428-clip result, an English result, coverage of other Arabic dialects, a persistent-server throughput benchmark, or a statistical significance test.

## Files

- `manifest.json`: dataset/engine/model hashes, license and selection evidence.
- `comparison.json`: scorer and runtime aggregates produced in CI.
- `derived-runtime.json`: CPU-time fields parsed from the per-clip `/usr/bin/time` logs and relative differences.
- `<model>/input.json`: raw references and hypotheses.
- `<model>/output.json`: strict/normalized WER/CER and raw edit counts.
- `<model>/runtime.json`: per-clip wall time, RTF, RSS and failure fields.
- `engine-version.txt`: actual engine version probe.

Audio files and model weights are not committed. Full per-clip stdout/stderr logs remain in the CI artifact.
