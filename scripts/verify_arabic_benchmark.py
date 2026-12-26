#!/usr/bin/env python3
"""Validate an `evaluate_arabic` JSON report against fixed expectations.

The hosted Arabic benchmark job runs `evaluate_arabic` on the first 30 rows of
the pinned FLEURS `ar_eg` test split with whisper.cpp `ggml-base.bin`. This
checker reads the report JSON from standard input and refuses a report that
evaluated fewer clips, left a hypothesis empty, lost the pinned dataset
identity, or crossed generous error ceilings, then prints a summary for the
GitHub job summary.

Usage:
    python3 scripts/verify_arabic_benchmark.py < REPORT \
        [--expected-clips 30] \
        [--max-strict-wer 0.70] \
        [--max-normalized-wer 0.60] \
        [--max-normalized-cer 0.25]
"""

import argparse
import json
import math
import sys

PINNED_REVISION = "70bb2e84b976b7e960aa89f1c648e09c59f894dd"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected-clips", type=int, default=30)
    parser.add_argument("--max-strict-wer", type=float, default=0.70)
    parser.add_argument("--max-normalized-wer", type=float, default=0.60)
    parser.add_argument("--max-normalized-cer", type=float, default=0.25)
    return parser.parse_args()


def finite_rate(value) -> bool:
    return isinstance(value, (int, float)) and math.isfinite(value) and value >= 0.0


def check_identity(
    report: dict, expected_clips: int, failures: list
) -> tuple[list, dict, object]:
    if report.get("schema_version") != "1.0":
        failures.append(f"schema_version is {report.get('schema_version')!r}")
    dataset = report.get("dataset", {})
    if dataset.get("name") != "google/fleurs ar_eg test":
        failures.append(f"unexpected dataset name: {dataset.get('name')!r}")
    if dataset.get("revision") != PINNED_REVISION:
        failures.append(f"unexpected dataset revision: {dataset.get('revision')!r}")
    utterances = report.get("utterances", [])
    aggregate = report.get("aggregate", {})
    clips = aggregate.get("clips")
    if dataset.get("clips") != expected_clips:
        failures.append(
            f"dataset clips {dataset.get('clips')!r} != {expected_clips}"
        )
    if clips != expected_clips:
        failures.append(f"aggregate clips {clips!r} != {expected_clips}")
    if len(utterances) != expected_clips:
        failures.append(
            f"utterances length {len(utterances)} != {expected_clips}"
        )
    return utterances, aggregate, clips


def check_utterances(utterances: list, failures: list) -> None:
    for index, utterance in enumerate(utterances):
        if not str(utterance.get("reference_text", "")).strip():
            failures.append(f"utterance {index} has an empty reference")
        if not str(utterance.get("hypothesis_text", "")).strip():
            failures.append(f"utterance {index} has an empty hypothesis")


def collect_rates(aggregate: dict, failures: list) -> dict:
    rates = {}
    for family in ("strict", "normalized"):
        for metric in ("wer", "cer"):
            value = aggregate.get(family, {}).get(metric, {}).get("rate")
            if not finite_rate(value):
                failures.append(f"{family} {metric} rate is not finite: {value!r}")
            else:
                rates[f"{family}_{metric}"] = value
    return rates


def check_ceilings(rates: dict, args: argparse.Namespace, failures: list) -> None:
    ceilings = {
        "strict_wer": args.max_strict_wer,
        "normalized_wer": args.max_normalized_wer,
        "normalized_cer": args.max_normalized_cer,
    }
    for key, ceiling in ceilings.items():
        value = rates.get(key)
        if value is not None and value > ceiling:
            failures.append(f"{key} {value:.4f} exceeds ceiling {ceiling:.4f}")


def print_summary(report: dict, clips, rates: dict) -> None:
    adapter = report.get("adapter", {})
    print(
        f"clips={clips} strict_wer={rates.get('strict_wer', float('nan')):.4f} "
        f"normalized_wer={rates.get('normalized_wer', float('nan')):.4f} "
        f"strict_cer={rates.get('strict_cer', float('nan')):.4f} "
        f"normalized_cer={rates.get('normalized_cer', float('nan')):.4f} "
        f"language={adapter.get('language')!r} model={adapter.get('model_file')!r}"
    )


def main() -> int:
    args = parse_args()
    report = json.load(sys.stdin)

    failures = []
    utterances, aggregate, clips = check_identity(
        report, args.expected_clips, failures
    )
    check_utterances(utterances, failures)
    rates = collect_rates(aggregate, failures)
    check_ceilings(rates, args, failures)

    print_summary(report, clips, rates)
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        return 1
    print("PASS: Arabic benchmark report meets all expectations")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
