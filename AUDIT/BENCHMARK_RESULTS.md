# Benchmark Results

This page records only measured numbers with method and command lines. No unmeasured claim is presented as a result.

## Measurement 2026-12-19 (this worktree, commit `37675b2`)

### Method / harness

- Commit: `37675b2` (`engineering/wave12-benchmarks`, measured before adding the harness/doc commit; code state is `37675b2`).
- Harness: `scripts/benchmark_cli.py` (stdlib-only Python 3, no external packages).
- Binary: debug profile `target/debug/subtitle-edit-cli` built with `cargo build -p subtitle-edit-cli --locked`.
- Fixture generation: deterministic SRT files generated in a temp dir under `/tmp/opencode` (100, 1000, 10000 cues; 1 text line per cue; timestamps advance deterministically `00:00:00,000 + (n-1)s --> +500ms`; cue text `Cue NNNNN subtitle text line`).
- Runs: 5 per command per size (`--runs 5`).
- Timing: wall-clock `time.perf_counter()` around the child process.
- RSS: per-child peak RSS from `os.wait4()` (`ru_maxrss`, Linux reports KiB). This is per waited child, not a cumulative `RUSAGE_CHILDREN` delta.
- Commands measured are the CLI commands that actually exist: `info` (detect + parse + report) and `convert` (load + detect + serialize + write). No edit/repair/lint command exists in the CLI.

### Platform

- `uname -a`: `Linux localhost 6.17.0-PRoot-Distro #1 SMP PREEMPT_DYNAMIC Fri, 10 Oct 2025 00:00:00 +0000 aarch64 GNU/Linux`
- Arch/CPUs: `aarch64`, `nproc=8` (PRoot/Android userland; CPU model not exposed by `/proc/cpuinfo` in this environment).
- Python: `3.14.4`.

### Exact command

```sh
python3 scripts/benchmark_cli.py --sizes 100,1000,10000 --runs 5 --json /tmp/opencode/bench-full.json
```

Threshold example (exits non-zero when any measured median exceeds limit):

```sh
python3 scripts/benchmark_cli.py --sizes 100,1000,10000 --runs 5 --max-median-ms 2000
```

### Results (debug build, 5 runs, min/median wall time, child peak RSS)

| size (cues) | operation | min | median | peak RSS median/max (Linux KiB) |
|---:|---|---:|---:|---:|
| 100 | info (detect+parse) | 54.3 ms | 62.2 ms | 15.9 MiB (16280 KiB) / 16280 KiB |
| 100 | convert srt->vtt | 92.9 ms | 95.8 ms | 15.9 MiB (16280 KiB) / 16280 KiB |
| 100 | convert srt->ssa (Sub Station Alpha) | 83.8 ms | 115.9 ms | 15.9 MiB (16280 KiB) / 16280 KiB |
| 100 | convert srt->EBU STL (binary, by name) | 82.7 ms | 136.3 ms | 15.9 MiB (16280 KiB) / 16280 KiB |
| 100 | convert srt->Avid STL (binary, by name) | 62.1 ms | 107.6 ms | 15.9 MiB (16280 KiB) / 16280 KiB |
| 1000 | info (detect+parse) | 228.1 ms | 273.9 ms | 16.2 MiB (16608 KiB) / 16608 KiB |
| 1000 | convert srt->vtt | 308.4 ms | 316.8 ms | 16.2 MiB (16608 KiB) / 16608 KiB |
| 1000 | convert srt->ssa (Sub Station Alpha) | 263.5 ms | 292.4 ms | 16.2 MiB (16608 KiB) / 16608 KiB |
| 1000 | convert srt->EBU STL (binary, by name) | 108.2 ms | 131.5 ms | 16.2 MiB (16608 KiB) / 16608 KiB |
| 1000 | convert srt->Avid STL (binary, by name) | 92.7 ms | 102.2 ms | 16.2 MiB (16608 KiB) / 16608 KiB |
| 10000 | info (detect+parse) | 594.5 ms | 690.2 ms | 19.6 MiB (20040 KiB) / 20040 KiB |
| 10000 | convert srt->vtt | 656.7 ms | 710.2 ms | 19.6 MiB (20040 KiB) / 20040 KiB |
| 10000 | convert srt->ssa (Sub Station Alpha) | 653.7 ms | 669.9 ms | 19.6 MiB (20040 KiB) / 20040 KiB |
| 10000 | convert srt->EBU STL (binary, by name) | 888.5 ms | 999.5 ms | 19.6 MiB (20040 KiB) / 20040 KiB |
| 10000 | convert srt->Avid STL (binary, by name) | 656.3 ms | 691.3 ms | 19.6 MiB (20040 KiB) / 20040 KiB |

Raw JSON artifact from this run: `/tmp/opencode/bench-full.json` (not committed; reproducible via the command above).

### What the numbers mean (constraints)

- **Debug profile, unoptimized** (`dev` profile). These are upper-bound/debug numbers, not release throughput claims.
- **Detection cost is included.** `info` and `convert` both load through `FormatRegistry`/`BinaryFormatRegistry` detection (binary-first, then text detect), so cost includes detection/parse and grows with registry size.
- **Single host, shared PRoot/Android environment, no CPU pinning, no statistical model** beyond min/median of 5 runs. Variance is visible (e.g. 100-cue STL conversions show wider spread than 10000-cue info).
- **RSS is per-child peak (`ru_maxrss`) via `os.wait4()` on Linux (KiB).** It is not a heap profile and not a system-wide memory measurement.
- **STL selection note:** `--to stl` resolves to Avid STL by extension precedence in the current CLI; EBU STL is measured by explicit writer name `EBU STL` (both are registered binary STL writers).
- **Fixture shape:** simple 1-line-per-cue SRT. Real-world files with complex styling, long text, or different formats will differ.

### Supported / not measured

| Item | Status | Reason |
|---|---|---|
| CLI load/info (detect+parse) | **MEASURED** | `subtitle-edit-cli info` exists. |
| CLI convert/save (srt->vtt, srt->ssa, srt->EBU STL, srt->Avid STL) | **MEASURED** | `subtitle-edit-cli convert --to <format> -o <path>` exists. |
| CLI edit/repair/lint commands | **NOT MEASURED (not supported)** | No edit/repair/lint subcommands exist in the CLI (`formats/info/streams/extract/compare/convert` only). |
| Desktop scroll latency / frame time | **NOT MEASURED** | No window manager / GUI frame capture available in this session (headless PRoot). |
| Desktop startup time on Windows or macOS | **NOT MEASURED** | No Windows/macOS desktop run in this session. |
| ASR accuracy / WER/CER / TTS latency / OCR accuracy | **NOT MEASURED on this build** | No ASR/OCR/TTS benchmark harness executed here; upstream/original-repo figures are not this repo's measurements. |
| Media decode throughput | **NOT MEASURED** | No ffmpeg decode timing harness in this run; `streams`/`extract` require media fixtures and ffmpeg tooling not benchmarked here. |
| Memory ceiling for very large documents | **NOT MEASURED** | Only 100/1000/10000-cue SRT fixtures measured; no large-document stress/ceiling run. |
| Release-profile throughput | **NOT MEASURED** | Only debug profile built/measured. |

## Historical measurement 2026-12-13 at `1786c8a` (kept for evidence)

The following earlier measurement is preserved as historical evidence; it was not re-run in this session.

**There are no Criterion benchmarks in this repository.** Workstream W10 is
NOT STARTED; `benches/` does not exist and `criterion` is not a dependency
(`AUDIT/TECHNICAL_DEBT.md` §5). This page records the measurements that do
exist, with their method, so that no reader mistakes an absence for a claim.

### What was measured

The CLI was used as the measurement harness over a generated 1,000-cue
SubRip file (109,385 bytes, one text line per cue, `00:00:00,000` →
`00:49:850`). Each row is five runs, minimum and median reported, warm page
cache, debug-profile binary (`cargo build -p subtitle-edit-cli --locked`).
Peak child RSS was read through `getrusage(RUSAGE_CHILDREN)`.

| Operation | min | median | child peak RSS |
|---|---|---|---|
| process startup (`--help`) | 4.5 ms | 4.9 ms | — |
| `formats` (list every reader) | 4.3 ms | 4.5 ms | — |
| `info` — detect, parse 1,000 cues, report | 82.2 ms | 84.4 ms | 15 MiB |
| `convert` srt → vtt | 84.8 ms | 85.7 ms | 15 MiB |
| `convert` srt → ass | 87.2 ms | 95.8 ms | 15 MiB |
| `convert` srt → EBU STL (binary) | 139.2 ms | 140.4 ms | 15 MiB |

Subtracting the 4.5 ms process baseline, the measured per-cue cost of parsing
plus writing a text format is roughly 75–90 µs per cue in a **debug** build. No
release-profile figure is recorded, because measuring an unoptimised binary and
reporting it as throughput would be exactly the sort of number this repository
refuses to publish.

Constraints on these numbers, stated:

- Debug profile, unoptimised: absolute values are an upper bound, not a
  service-level target.
- Single host, single run, no interleaving; no statistical model beyond
  min/median.
- Detection included, and it walks the whole registry in registration order,
  so `info` cost grows with the number of registered formats — a fact worth
  remembering as the format catalogue expands.

### What is deliberately not claimed

| Claim | Status |
|---|---|
| Desktop scroll latency | **NOT MEASURED** — no window manager is available in this session, so no frame-time capture was possible (blocker B3) |
| Desktop startup time on Windows or macOS | **NOT MEASURED** |
| ASR accuracy, WER/CER, TTS latency, OCR accuracy | **NOT MEASURED on this build**; `AUDIT/ASR_ENGINE_EVALUATION.md` carries figures from the original repository's artifacts, which are not this repository's results |
| Media decode throughput | **NOT MEASURED**; the ffmpeg paths have real tests but no timing harness |
| Memory ceiling for a very large document | **NOT MEASURED**; 15 MiB for 1,000 cues is the only data point |

## Making this page real — workstream W10

1. Add `criterion` as a dev-dependency of `subtitle-formats` and `subtitle-engine`
   and create `benches/` with a fixture generator for 100 / 1,000 / 10,000 cues.
2. Measure detection order cost, parse, write, and the validation pass over the
   same fixture, and record the numbers here with the criterion command line.
3. Add a scroll-latency capture that runs under Xvfb with a window manager, or
   on real hardware, before any UI performance claim is made.

Until then, this page stays short and honest rather than impressive.
