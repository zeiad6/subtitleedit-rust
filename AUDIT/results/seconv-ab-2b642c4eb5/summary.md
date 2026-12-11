# SeConv candidate/baseline/candidate A/B evidence

Generated: `2026-12-11T06:13:47.712162+00:00`

> [MemoryDiagnoser] measures the process that spawns seconv, not seconv, so the per-run memory columns are host information only.

No memory claim about seconv is made. Welch z is a screening heuristic only; this is not TOST or a calibrated p-value analysis.

Gate thresholds: N >= 15; repeatability <= 3.0% plus overlapping CIs; control drift <= 2.0% plus overlapping CIs; effect >= 5.0%; |Welch z| >= 2.0.

## Run evidence

| Run | Report | SHA-256 | Methods | Errors |
|---|---|---|---:|---|
| candidate-1 | `/tmp/se-ab/results/candidate-1/results/Nikse.SubtitleEdit.Benchmarks.SeConvEndToEndBenchmarks-report-full.json` | `23f22873692ae16fa5da49b9fce78eede32dad0f314eeb6f62cb4b5c69bc1ca2` | 4 | none |
| baseline | `/tmp/se-ab/results/baseline/results/Nikse.SubtitleEdit.Benchmarks.SeConvEndToEndBenchmarks-report-full.json` | `9a18b7824f354e9294b6aa0f7fe7ba623ce95c52955b1509a7e304dcaa33654f` | 4 | none |
| candidate-2 | `/tmp/se-ab/results/candidate-2/results/Nikse.SubtitleEdit.Benchmarks.SeConvEndToEndBenchmarks-report-full.json` | `7c1e0b01023923a5ec5692d4b7eebbe10e859a7b05c7742155ea5f1a85f1e35f` | 4 | none |

Input SHA-256 record: `5608ccc79bc844dc10fb035fcfc1a6db2ba2d13bfd33f1672c058e4c0d7b3bc4  /tmp/se-ab/input/big.srt`

- candidate commit `2b642c4eb5b14d30454cbbb97a27402e2ee29373`; environment `/tmp/se-ab/env/candidate.json`; environment SHA-256 `797cacc363e1c36435ffc9da854cda2de67dd29f99e15f81412bfe4535d560dc`
- baseline commit `772d63c044f57680aae3cdfb8fa336f1eeba6faf`; environment `/tmp/se-ab/env/baseline.json`; environment SHA-256 `47f3605ec9227e0bc35260706bedade59b7ef5b01a51c324f198a5a95259cff7`

## Raw statistics

Times are the native BenchmarkDotNet `Statistics.Mean` unit (normally ns). Confidence intervals are read from BDN, not recomputed.

| Method | Run | N | Mean | Std. error | Std. dev. | BDN CI lower | BDN CI upper |
|---|---|---:|---:|---:|---:|---:|---:|
| `BatchConvert200SmallFiles` | candidate-1 | 24 | 3.52976e+08 | 1.7998e+06 | 8.81721e+06 | 3.46195e+08 | 3.59757e+08 |
| `BatchConvert200SmallFiles` | baseline | 24 | 3.50787e+08 | 1.8372e+06 | 9.00041e+06 | 3.43865e+08 | 3.57709e+08 |
| `BatchConvert200SmallFiles` | candidate-2 | 21 | 3.56694e+08 | 1.65775e+06 | 7.59678e+06 | 3.50312e+08 | 3.63075e+08 |
| `Convert50kSrtToAss` | candidate-1 | 15 | 4.10937e+08 | 1.46387e+06 | 5.66956e+06 | 4.04876e+08 | 4.16998e+08 |
| `Convert50kSrtToAss` | baseline | 15 | 4.1262e+08 | 1.72273e+06 | 6.6721e+06 | 4.05487e+08 | 4.19753e+08 |
| `Convert50kSrtToAss` | candidate-2 | 15 | 4.12759e+08 | 1.11497e+06 | 4.31825e+06 | 4.08143e+08 | 4.17376e+08 |
| `Convert50kSrtToWebVtt` | candidate-1 | 15 | 5.6491e+08 | 1.95854e+06 | 7.58539e+06 | 5.568e+08 | 5.73019e+08 |
| `Convert50kSrtToWebVtt` | baseline | 15 | 5.69439e+08 | 1.55914e+06 | 6.03851e+06 | 5.62983e+08 | 5.75894e+08 |
| `Convert50kSrtToWebVtt` | candidate-2 | 14 | 5.73497e+08 | 1.31942e+06 | 4.93682e+06 | 5.67928e+08 | 5.79066e+08 |
| `SubRipParseControl` | candidate-1 | 72 | 2.29678e+07 | 130737 | 1.10934e+06 | 2.2519e+07 | 2.34166e+07 |
| `SubRipParseControl` | baseline | 38 | 2.36966e+07 | 132350 | 815860 | 2.32236e+07 | 2.41695e+07 |
| `SubRipParseControl` | candidate-2 | 99 | 2.40316e+07 | 156833 | 1.56047e+06 | 2.34996e+07 | 2.45637e+07 |

## Decisions

Control stable: **False**.

| Method | c1/baseline | c2/baseline | c1/c2 | Welch z c1 / c2 | Decision | Reasons |
|---|---:|---:|---:|---:|---|---|
| `BatchConvert200SmallFiles` | 1.00624 | 1.01684 | 0.989577 | 0.850988 / 2.38688 | **no statistically supported difference** | SubRipParseControl drift gate failed; a candidate/baseline confidence interval overlaps; Welch z screening is unavailable or below 2.0; relative effect is unavailable or below 5.0% |
| `Convert50kSrtToAss` | 0.995922 | 1.00034 | 0.995587 | -0.74424 / 0.0678383 | **no statistically supported difference** | SubRipParseControl drift gate failed; a candidate/baseline confidence interval overlaps; Welch z screening is unavailable or below 2.0; relative effect is unavailable or below 5.0%; candidate passes do not show the same nonzero direction |
| `Convert50kSrtToWebVtt` | 0.992047 | 1.00713 | 0.985026 | -1.80918 / 1.98712 | **no statistically supported difference** | fewer than 15 measured iterations; SubRipParseControl drift gate failed; a candidate/baseline confidence interval overlaps; Welch z screening is unavailable or below 2.0; relative effect is unavailable or below 5.0%; candidate passes do not show the same nonzero direction |
| `SubRipParseControl` | 0.969244 | 1.01414 | 0.955731 | -3.91761 / 1.6327 | **no statistically supported difference** | candidate passes are not repeatable within the configured gate; a candidate/baseline confidence interval overlaps; Welch z screening is unavailable or below 2.0; relative effect is unavailable or below 5.0%; candidate passes do not show the same nonzero direction |
