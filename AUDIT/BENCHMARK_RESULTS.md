# Benchmark Results — measured 2026-12-13 at `1786c8a`

**There are no Criterion benchmarks in this repository.** Workstream W10 is
NOT STARTED; `benches/` does not exist and `criterion` is not a dependency
(`AUDIT/TECHNICAL_DEBT.md` §5). This page records the measurements that do
exist, with their method, so that no reader mistakes an absence for a claim.

## What was measured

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

## What is deliberately not claimed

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