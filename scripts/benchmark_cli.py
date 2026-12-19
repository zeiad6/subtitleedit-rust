#!/usr/bin/env python3
"""Repeatable stdlib-only benchmark harness for subtitle-edit-cli.

Measures wall-clock time and child peak RSS for selected CLI commands over
deterministic SRT fixtures. No external packages. Intended to be run from the
repository root (or any directory) with Python 3.

Notes on RSS:
- On Linux, per-child ru_maxrss is reported by os.wait4() in KiB and reflects
  the peak resident set size of that specific waited child. We use os.wait4()
  (not resource.getrusage(RUSAGE_CHILDREN) deltas) so each run is measured
  independently.
- On non-Linux platforms ru_maxrss units may differ (bytes on macOS); the
  script reports the raw unit label.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


DEFAULT_SIZES = [100, 1000, 10000]
DEFAULT_RUNS = 5


def parse_sizes(value: str) -> list[int]:
    sizes = []
    for part in value.split(","):
        part = part.strip()
        if not part:
            continue
        n = int(part)
        if n <= 0:
            raise argparse.ArgumentTypeError("sizes must be positive integers")
        sizes.append(n)
    if not sizes:
        raise argparse.ArgumentTypeError("at least one size is required")
    return sizes


def ms(total_seconds: float) -> float:
    return total_seconds * 1000.0


def format_ms(value: float) -> str:
    return f"{value:.1f} ms"


def format_rss_kib(value_kib: int) -> str:
    mib = value_kib / 1024.0
    return f"{mib:.1f} MiB ({value_kib} KiB)"


def make_srt(cues: int) -> str:
    # Deterministic: 1 text line per cue, 1-second cues with 500ms gap pattern.
    # Cue n starts at n seconds, ends at n seconds + 500ms.
    # This keeps timestamps valid and monotonic for all requested sizes.
    lines: list[str] = []
    for i in range(1, cues + 1):
        start = (i - 1) * 1000  # ms
        end = start + 500
        lines.append(str(i))
        lines.append(f"{fmt_ts(start)} --> {fmt_ts(end)}")
        lines.append(f"Cue {i:05d} subtitle text line")
        lines.append("")
    return "\n".join(lines) + "\n"


def fmt_ts(total_ms: int) -> str:
    hours = total_ms // 3_600_000
    rem = total_ms % 3_600_000
    minutes = rem // 60_000
    rem = rem % 60_000
    seconds = rem // 1000
    millis = rem % 1000
    return f"{hours:02d}:{minutes:02d}:{seconds:02d},{millis:03d}"


def ensure_binary(repo: Path, build: bool) -> Path:
    binary = repo / "target" / "debug" / "subtitle-edit-cli"
    if build or not binary.exists():
        cmd = ["cargo", "build", "-p", "subtitle-edit-cli", "--locked"]
        print(f"+ {' '.join(cmd)}", flush=True)
        proc = subprocess.run(cmd, cwd=repo)
        if proc.returncode != 0:
            raise SystemExit(proc.returncode)
    if not binary.exists():
        raise SystemExit(f"CLI binary not found after build: {binary}")
    return binary


def run_once(cmd: list[str], cwd: Path) -> dict:
    t0 = time.perf_counter()
    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    pid, status, ru = os.wait4(proc.pid, 0)
    elapsed = time.perf_counter() - t0
    # Drain pipes (child already exited).
    stdout = proc.stdout.read() if proc.stdout else b""
    stderr = proc.stderr.read() if proc.stderr else b""
    if proc.stdout:
        proc.stdout.close()
    if proc.stderr:
        proc.stderr.close()
    # Decode exit code like subprocess does.
    if os.WIFEXITED(status):
        returncode = os.WEXITSTATUS(status)
    elif os.WIFSIGNALED(status):
        returncode = -os.WTERMSIG(status)
    else:
        returncode = status
    return {
        "seconds": elapsed,
        "rss_kib": int(ru.ru_maxrss),
        "returncode": returncode,
        "stdout_bytes": len(stdout),
        "stderr": stderr.decode("utf-8", errors="replace"),
        "cmd": cmd,
    }


def run_bench(name: str, cmd: list[str], cwd: Path, runs: int) -> dict:
    samples = []
    for _ in range(runs):
        r = run_once(cmd, cwd)
        if r["returncode"] != 0:
            raise SystemExit(
                f"command failed ({r['returncode']}): {' '.join(cmd)}\n{r['stderr']}"
            )
        samples.append(r)
    times = [s["seconds"] for s in samples]
    rss = [s["rss_kib"] for s in samples]
    return {
        "name": name,
        "command": cmd,
        "runs": runs,
        "min_ms": ms(min(times)),
        "median_ms": ms(statistics.median(times)),
        "min_rss_kib": min(rss),
        "max_rss_kib": max(rss),
        "median_rss_kib": int(statistics.median(rss)),
    }


def command_cases(binary: Path, src: Path, out_dir: Path) -> list[tuple[str, list[str]]]:
    b = str(binary)
    s = str(src)
    # Convert targets chosen because they are actually supported by the CLI:
    # - vtt: text writer by extension
    # - ssa: resolves to Sub Station Alpha (text writer, .ass extension)
    # - EBU STL: binary writer selected by explicit name (avoids ambiguous .stl)
    # We also measure Avid STL by explicit name for comparison.
    return [
        ("info (detect+parse)", [b, "info", s]),
        ("convert srt->vtt", [b, "convert", s, "--to", "vtt", "-o", str(out_dir / "out.vtt"), "--force"]),
        ("convert srt->ssa (Sub Station Alpha)", [b, "convert", s, "--to", "ssa", "-o", str(out_dir / "out.ass"), "--force"]),
        ("convert srt->EBU STL (binary)", [b, "convert", s, "--to", "EBU STL", "-o", str(out_dir / "out-ebu.stl"), "--force"]),
        ("convert srt->Avid STL (binary)", [b, "convert", s, "--to", "Avid STL", "-o", str(out_dir / "out-avid.stl"), "--force"]),
    ]


def print_table(results: list[dict]) -> None:
    headers = ["size", "operation", "min", "median", "peak RSS (median/max)"]
    rows = []
    for r in results:
        rows.append([
            str(r["size"]),
            r["name"],
            format_ms(r["min_ms"]),
            format_ms(r["median_ms"]),
            f"{format_rss_kib(r['median_rss_kib'])} / {r['max_rss_kib']} KiB max",
        ])
    widths = [len(h) for h in headers]
    for row in rows:
        for i, cell in enumerate(row):
            widths[i] = max(widths[i], len(cell))
    def fmt_row(row: list[str]) -> str:
        return "  ".join(cell.ljust(widths[i]) for i, cell in enumerate(row))
    print(fmt_row(headers))
    print(fmt_row(["-" * w for w in widths]))
    for row in rows:
        print(fmt_row(row))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sizes", type=parse_sizes, default=DEFAULT_SIZES,
                        help="Comma-separated cue counts (default: 100,1000,10000)")
    parser.add_argument("--runs", type=int, default=DEFAULT_RUNS,
                        help="Runs per command per size (default: 5)")
    parser.add_argument("--build", action="store_true",
                        help="Build debug CLI before measuring (default: build only if missing)")
    parser.add_argument("--binary", type=Path,
                        help="Path to subtitle-edit-cli binary (default: target/debug/subtitle-edit-cli)")
    parser.add_argument("--json", type=Path,
                        help="Write JSON results to this path")
    parser.add_argument("--max-median-ms", type=float, default=None,
                        help="Exit non-zero if any measured median exceeds this threshold (ms)")
    parser.add_argument("--keep-fixtures", type=Path,
                        help="Write generated fixtures under this directory instead of a temp dir")
    args = parser.parse_args()

    if args.runs <= 0:
        parser.error("--runs must be positive")

    repo = Path(__file__).resolve().parents[1]
    if args.binary:
        binary = args.binary.resolve()
        if not binary.exists():
            parser.error(f"binary not found: {binary}")
    else:
        binary = ensure_binary(repo, args.build)

    temp_root: Path | None = None
    if args.keep_fixtures:
        fixture_root = args.keep_fixtures.resolve()
        fixture_root.mkdir(parents=True, exist_ok=True)
    else:
        temp_root = Path(tempfile.mkdtemp(prefix="subtitle-bench-", dir="/tmp/opencode"))
        fixture_root = temp_root

    try:
        results: list[dict] = []
        meta = {
            "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "platform": platform.platform(),
            "python": sys.version.split()[0],
            "binary": str(binary),
            "sizes": args.sizes,
            "runs": args.runs,
            "rss_note": "per-child ru_maxrss from os.wait4() (Linux: KiB)",
        }
        print(f"binary: {binary}")
        print(f"platform: {meta['platform']}")
        print(f"sizes: {args.sizes}  runs: {args.runs}")
        print(f"fixtures: {fixture_root}")
        print()

        for size in args.sizes:
            size_dir = fixture_root / f"srt-{size}"
            size_dir.mkdir(parents=True, exist_ok=True)
            src = size_dir / f"sample-{size}.srt"
            src.write_text(make_srt(size), encoding="utf-8")
            out_dir = size_dir / "out"
            out_dir.mkdir(exist_ok=True)
            for name, cmd in command_cases(binary, src, out_dir):
                r = run_bench(name, cmd, repo, args.runs)
                r["size"] = size
                r["fixture_bytes"] = src.stat().st_size
                results.append(r)
                print(
                    f"[{size:>5} cues] {name}: min={format_ms(r['min_ms'])} "
                    f"median={format_ms(r['median_ms'])} rss_median={format_rss_kib(r['median_rss_kib'])}",
                    flush=True,
                )

        print()
        print_table(results)

        threshold_failures = []
        if args.max_median_ms is not None:
            for r in results:
                if r["median_ms"] > args.max_median_ms:
                    threshold_failures.append(r)
            print()
            if threshold_failures:
                print(f"THRESHOLD FAILED: {len(threshold_failures)} measurement(s) exceeded --max-median-ms {args.max_median_ms}")
                for r in threshold_failures:
                    print(f"  - size={r['size']} {r['name']}: median={format_ms(r['median_ms'])}")
            else:
                print(f"THRESHOLD OK: all medians <= {args.max_median_ms} ms")

        if args.json:
            args.json.parent.mkdir(parents=True, exist_ok=True)
            payload = {"meta": meta, "results": results, "threshold_ms": args.max_median_ms,
                       "threshold_failures": [r["name"] + f"@{r['size']}" for r in threshold_failures]}
            args.json.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
            print(f"JSON: {args.json}")

        return 1 if threshold_failures else 0
    finally:
        if temp_root and temp_root.exists():
            shutil.rmtree(temp_root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
