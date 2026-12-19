#!/usr/bin/env python3
"""Repeatable stdlib-only benchmark harness for subtitle-edit-cli.

Measures wall-clock time and child peak RSS for the CLI commands that actually
exist, over deterministic SRT fixtures at 100, 1,000 and 10,000 cues. No
external packages. Runs from any directory with Python 3.

Measured paths:
- open/info: detect the format, parse it, report the cues.
- edit: load, apply casing, serialize and write.
- repair: load, validate, repair, serialize and write.
- repair --check: load, validate and repair in memory, write nothing.
- save/convert: load, detect, serialize through a chosen writer and write.

Notes on RSS:
- On Linux, per-child ru_maxrss is reported by os.wait4() in KiB and reflects
  the peak resident set size of that specific waited child. We use os.wait4()
  (not resource.getrusage(RUSAGE_CHILDREN) deltas) so each run is measured
  independently.
- On non-Linux platforms ru_maxrss units may differ (bytes on macOS); the
  script reports the raw unit label. Platforms without os.wait4() (Windows)
  measure wall time only and report RSS as unavailable.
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
from typing import NamedTuple


DEFAULT_SIZES = [100, 1000, 10000]
DEFAULT_RUNS = 5
HAS_WAIT4 = hasattr(os, "wait4")


class Case(NamedTuple):
    """One measured command and the exit codes that count as success."""

    name: str
    cmd: list[str]
    ok_codes: tuple[int, ...] = (0,)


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
    if not HAS_WAIT4:
        return "n/a"
    mib = value_kib / 1024.0
    return f"{mib:.1f} MiB ({value_kib} KiB)"


def make_srt(cues: int) -> str:
    # Deterministic: 1 text line per cue, 1-second cues with 500ms gap pattern.
    # Cue n starts at n seconds, ends at n seconds + 500ms.
    # This keeps timestamps valid and monotonic for all requested sizes, and
    # deliberately leaves every cue short enough for the repair pass to touch.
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


def target_root(repo: Path) -> Path:
    """Cargo's target directory, honouring CARGO_TARGET_DIR like cargo does."""
    configured = os.environ.get("CARGO_TARGET_DIR")
    if not configured:
        return repo / "target"
    root = Path(configured)
    return root if root.is_absolute() else repo / root


def binary_name() -> str:
    return "subtitle-edit-cli.exe" if os.name == "nt" else "subtitle-edit-cli"


def ensure_binary(repo: Path, build: bool, release: bool) -> Path:
    profile = "release" if release else "debug"
    binary = target_root(repo) / profile / binary_name()
    if build or not binary.exists():
        cmd = ["cargo", "build", "-p", "subtitle-edit-cli", "--locked"]
        if release:
            cmd.append("--release")
        print(f"+ {' '.join(cmd)}", flush=True)
        proc = subprocess.run(cmd, cwd=repo)
        if proc.returncode != 0:
            raise SystemExit(proc.returncode)
    if not binary.exists():
        raise SystemExit(f"CLI binary not found after build: {binary}")
    return binary


def run_once(cmd: list[str], cwd: Path) -> dict:
    t0 = time.perf_counter()
    if HAS_WAIT4:
        # Files, not pipes: a child that prints more than a pipe buffer (a
        # repair report over 10,000 cues does) would block forever before we
        # could read it.
        with tempfile.TemporaryFile() as out_file, tempfile.TemporaryFile() as err_file:
            proc = subprocess.Popen(cmd, cwd=cwd, stdout=out_file, stderr=err_file)
            _, status, ru = os.wait4(proc.pid, 0)
            elapsed = time.perf_counter() - t0
            out_file.seek(0)
            stdout = out_file.read()
            err_file.seek(0)
            stderr = err_file.read()
        if os.WIFEXITED(status):
            returncode = os.WEXITSTATUS(status)
        elif os.WIFSIGNALED(status):
            returncode = -os.WTERMSIG(status)
        else:
            returncode = status
        proc.returncode = returncode
        rss_kib = int(ru.ru_maxrss)
    else:
        completed = subprocess.run(cmd, cwd=cwd, capture_output=True)
        elapsed = time.perf_counter() - t0
        stdout = completed.stdout
        stderr = completed.stderr
        returncode = completed.returncode
        rss_kib = 0
    return {
        "seconds": elapsed,
        "rss_kib": rss_kib,
        "returncode": returncode,
        "stdout_bytes": len(stdout),
        "stderr": stderr.decode("utf-8", errors="replace"),
        "cmd": cmd,
    }


def run_bench(
    name: str, cmd: list[str], cwd: Path, runs: int, ok_codes: tuple[int, ...]
) -> dict:
    samples = []
    for _ in range(runs):
        r = run_once(cmd, cwd)
        if r["returncode"] not in ok_codes:
            raise SystemExit(
                f"command failed ({r['returncode']}, expected {ok_codes}): {' '.join(cmd)}\n"
                f"{r['stderr']}"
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


def command_cases(binary: Path, src: Path, out_dir: Path) -> list[Case]:
    b = str(binary)
    s = str(src)
    # Writers chosen because they are actually supported by the CLI:
    # - vtt: text writer by extension
    # - ssa: resolves to Sub Station Alpha (text writer, .ass extension)
    # - EBU STL: binary writer selected by explicit name (avoids ambiguous .stl)
    # We also measure Avid STL by explicit name for comparison.
    return [
        Case("info (detect+parse)", [b, "info", s]),
        Case(
            "edit casing upper (load+edit+save)",
            [b, "edit", s, "--casing", "upper", "-o", str(out_dir / "edited.srt"), "--force"],
        ),
        Case(
            "repair validate+fix+save",
            [b, "repair", s, "-o", str(out_dir / "repaired.srt"), "--force"],
        ),
        # The fixture's cues are short, so --check reports findings and exits 1
        # by design: both codes are a successful measurement of the check path.
        Case("repair --check (no save)", [b, "repair", s, "--check"], (0, 1)),
        Case(
            "convert srt->vtt",
            [b, "convert", s, "--to", "vtt", "-o", str(out_dir / "out.vtt"), "--force"],
        ),
        Case(
            "convert srt->ssa (Sub Station Alpha)",
            [b, "convert", s, "--to", "ssa", "-o", str(out_dir / "out.ass"), "--force"],
        ),
        Case(
            "convert srt->EBU STL (binary)",
            [b, "convert", s, "--to", "EBU STL", "-o", str(out_dir / "out-ebu.stl"), "--force"],
        ),
        Case(
            "convert srt->Avid STL (binary)",
            [b, "convert", s, "--to", "Avid STL", "-o", str(out_dir / "out-avid.stl"), "--force"],
        ),
    ]


def print_table(results: list[dict]) -> None:
    headers = ["size", "operation", "min", "median", "peak RSS (median/max)"]
    rows = []
    for r in results:
        rss = (
            f"{format_rss_kib(r['median_rss_kib'])} / {r['max_rss_kib']} KiB max"
            if HAS_WAIT4
            else "n/a"
        )
        rows.append([
            str(r["size"]),
            r["name"],
            format_ms(r["min_ms"]),
            format_ms(r["median_ms"]),
            rss,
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
                        help="Build the CLI before measuring (default: build only if missing)")
    parser.add_argument("--release", action="store_true",
                        help="Use the release-profile binary, building with --release when missing")
    parser.add_argument("--binary", type=Path,
                        help="Path to subtitle-edit-cli binary (overrides --release and the default target path)")
    parser.add_argument("--filter",
                        help="Only run cases whose name contains this text (case-insensitive)")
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
    profile = "custom"
    if args.binary:
        binary = args.binary.resolve()
        if not binary.exists():
            parser.error(f"binary not found: {binary}")
    else:
        binary = ensure_binary(repo, args.build, args.release)
        profile = "release" if args.release else "debug"

    temp_root: Path | None = None
    if args.keep_fixtures:
        fixture_root = args.keep_fixtures.resolve()
        fixture_root.mkdir(parents=True, exist_ok=True)
    else:
        preferred = Path("/tmp/opencode")
        temp_root = Path(tempfile.mkdtemp(
            prefix="subtitle-bench-",
            dir=preferred if preferred.is_dir() else None,
        ))
        fixture_root = temp_root

    try:
        results: list[dict] = []
        meta = {
            "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "platform": platform.platform(),
            "python": sys.version.split()[0],
            "binary": str(binary),
            "profile": profile,
            "sizes": args.sizes,
            "runs": args.runs,
            "rss_supported": HAS_WAIT4,
            "rss_note": "per-child ru_maxrss from os.wait4() (Linux: KiB)",
        }
        print(f"binary: {binary}")
        print(f"profile: {profile}")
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
            cases = command_cases(binary, src, out_dir)
            if args.filter:
                needle = args.filter.lower()
                cases = [case for case in cases if needle in case.name.lower()]
                if not cases:
                    parser.error(f"no benchmark case matches {args.filter!r}")
            for case in cases:
                r = run_bench(case.name, case.cmd, repo, args.runs, case.ok_codes)
                r["size"] = size
                r["fixture_bytes"] = src.stat().st_size
                results.append(r)
                print(
                    f"[{size:>5} cues] {case.name}: min={format_ms(r['min_ms'])} "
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
