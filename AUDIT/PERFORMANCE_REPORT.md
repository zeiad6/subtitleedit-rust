# Performance Report

## Current A/B status

**The controlled A/B run completed successfully. All four methods report `no statistically supported difference`; no speed improvement or regression is claimed.**

The authoritative workflow is `.github/workflows/benchmarks.yml`: one Ubuntu 24.04 runner, one deterministic 50,000-cue input, and candidate → baseline → candidate BenchmarkDotNet runs over `SeConvEndToEndBenchmarks`.

Successful evidence: [run 48725262183](https://github.com/zeiad6/subtitleedit/actions/runs/48725262183), candidate `2b642c4eb5b14d30454cbbb97a27402e2ee29373`, baseline `772d63c044f57680aae3cdfb8fa336f1eeba6faf`, artifact [16492906296](https://github.com/zeiad6/subtitleedit/actions/runs/48725262183/artifacts/16492906296). Input SHA-256 is `5608ccc79bc844dc10fb035fcfc1a6db2ba2d13bfd33f1672c058e4c0d7b3bc4`.

### Measured means (BenchmarkDotNet nanoseconds converted to milliseconds)

| Method | Candidate 1 (N) | Baseline (N) | Candidate 2 (N) | c1/baseline | c2/baseline | Decision |
|---|---:|---:|---:|---:|---:|---|
| `BatchConvert200SmallFiles` | 352.976 ms (24) | 350.787 ms (24) | 356.694 ms (21) | 1.00624 | 1.01684 | no statistically supported difference |
| `Convert50kSrtToAss` | 410.937 ms (15) | 412.620 ms (15) | 412.759 ms (15) | 0.995922 | 1.000337 | no statistically supported difference |
| `Convert50kSrtToWebVtt` | 564.910 ms (15) | 569.439 ms (15) | 573.497 ms (14) | 0.992047 | 1.007128 | no statistically supported difference |
| `SubRipParseControl` | 22.968 ms (72) | 23.697 ms (38) | 24.032 ms (99) | 0.969244 | 1.014139 | control unstable |

`SubRipParseControl` failed the repeatability/drift gate: candidate 1 to candidate 2 ratio was 0.955731, outside the 3% repeatability tolerance, and the candidate passes did not show one consistent direction against baseline. `Convert50kSrtToWebVtt` also had only 14 measured iterations in candidate 2, below the required 15. Every method additionally had at least one overlapping candidate/baseline confidence interval. These are reasons not to claim a difference, not evidence of equivalence.

The artifact contains all FullJSON reports, measurements, BDN logs, environment/commit manifests, harness hashes and `ab-summary.json`/`ab-summary.md`. A machine-readable copy is retained at `AUDIT/results/seconv-ab-2b642c4eb5/summary.json` with its manifest. The table above is a rounded presentation; raw values in that artifact are authoritative.

### Run history

| Run | Result | Meaning |
|---|---|---|
| [48718514597](https://github.com/zeiad6/subtitleedit/actions/runs/48718514597) (`5fc58333ab`) | Failed after all three BDN builds hit the default 120-second timeout | **No measurements.** FullJSON contained `Statistics: null`; this was not a slower/faster result |
| [48725262183](https://github.com/zeiad6/subtitleedit/actions/runs/48725262183) (`2b642c4eb5`) | Success with real measurements | No statistically supported difference in any method; control unstable and one method under the N gate |

The previous failure artifact ([16489476871](https://github.com/zeiad6/subtitleedit/actions/runs/48718514597/artifacts/16489476871)) remains failure evidence, including environment JSON, input hash and all three empty reports.

## Statistical acceptance policy

`tools/benchmarks/ab_summary.py` reads raw BenchmarkDotNet FullJSON and retains report hashes, environment/commit records, input SHA-256, N, mean, standard error/deviation, BDN confidence intervals and measurements.

A method may be labelled `faster` or `slower` only when:

- all three runs have at least 15 measured iterations;
- the two candidate passes agree within 3% and have overlapping BDN confidence intervals;
- `SubRipParseControl` remains within 2% with overlapping intervals;
- both candidate/baseline comparisons have the same direction, non-overlapping confidence intervals, at least 5% relative effect, and |Welch z| ≥ 2.

Otherwise the method is reported exactly as **`no statistically supported difference`**. Welch z is a screening heuristic, not TOST or a calibrated p-value claim.

**Memory warning:** `[MemoryDiagnoser] measures the process that spawns seconv, not seconv, so the per-run memory columns are host information only.` No seconv memory claim is made from those columns.

## Historical local baseline — not a comparative result

`PERFORMANCE_BASELINE.md` records earlier measurements on an aarch64 Android/PRoot host:

- 50,000-cue SRT → ASS median around 0.72 seconds in one build shape and 0.75 seconds from a packaged converter;
- peak RSS around 151–162 MB in that environment;
- UI startup measurements using software rasterization on that host.

Those numbers are environment-specific historical observations. They are not proof that this branch is faster than upstream, and they are not mixed with the GitHub-hosted A/B runner's measurements.

## Other performance areas

| Area | Status |
|---|---|
| Arabic ASR inference time/RTF | Measured for 30 `ar_eg` clips/model: Rumble 0.23847, Qwen3 0.27800 process-per-clip RTF; see `ASR_BENCHMARKS.md` and its run artifact |
| Peak ASR RAM/VRAM | Peak RSS measured for those CPU processes (1,208,436 vs 1,207,300 KiB); VRAM not measured because no GPU was used |
| UI frame rate/GPU compositing | Not measured |
| Model-download throughput at multi-GB scale | Not measured; resume/integrity logic is tested with controlled responses |
| Windows/macOS performance | Not measured; successful package/runtime checks are compatibility evidence, not timing evidence |
