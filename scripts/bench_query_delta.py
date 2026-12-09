#!/usr/bin/env python3
"""Compare two release CLIs on one immutable input produced by generate_query_bench.py."""
import argparse
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns

from bench_query import check_output, digest


def measure(before, after, source, manifest, rounds):
    expected = json.loads(manifest.read_text())
    if source.stat().st_size != expected["bytes"]:
        raise ValueError("input size differs from the generator manifest")
    cases = {
        "Q1": '.event == "payment_error"',
        "Q2": '.status >= 500 and .latency_ms > 50 | count',
        "W2": '.status >= 500 and .service == "auth"',
        "W3": '.status >= 500 | stats(.latency_ms)',
        "compound": '.status >= 500 and .service == "auth" | stats(.latency_ms)',
    }
    # The generator emits compact JSON with literal keys, so its own service
    # spelling is a valid fast filter for this independent Python reference.
    n = total = 0
    low = high = None
    with source.open("rb") as stream:
        for row in stream:
            if b'"service":"auth"' in row:
                obj = json.loads(row)
                if obj["status"] >= 500:
                    v = obj["latency_ms"]
                    total += v
                    n += 1
                    low = v if low is None else min(low, v)
                    high = v if high is None else max(high, v)
    compound = dict(expected, errors=n, latency_sum=total, latency_min=low, latency_max=high)
    results = {name: {"before": [], "after": []} for name in cases}
    tools = [("before", before), ("after", after)]
    with tempfile.TemporaryDirectory(prefix="prism-delta-", dir=source.parent) as work:
        output = Path(work) / "rows"
        for round_no in range(rounds + 1):  # First pair warms the file cache and both executables.
            for i, (name, expr) in enumerate(cases.items()):
                for label, exe in tools[::1 if (round_no + i) % 2 == 0 else -1]:
                    with output.open("wb") as out:
                        begin = perf_counter_ns()
                        subprocess.run([exe, "query", expr, source, "--engine", "simd", "--threads", "0"],
                                       stdout=out, env={**os.environ, "PRISM_LANG": "en"}, check=True)
                        ns = perf_counter_ns() - begin
                    if name == "W2":
                        h = hashlib.sha256()
                        count = 0
                        with output.open("rb") as rows:
                            for row in rows:
                                h.update(row.rstrip() + b"\n")
                                count += 1
                        if (count, h.hexdigest()) != (expected["auth_errors"], expected["auth_sha256"]):
                            raise ValueError(f"W2 output from {label} differs from the generator")
                    else:
                        check_output("Q3" if name in ("compound", "W3") else name,
                                     output, compound if name == "compound" else expected)
                    if round_no:
                        results[name][label].append(ns / 1e6)
    return dict(bytes=expected["bytes"], seed=expected["seed"], expressions=cases,
                before_sha256=digest(before), after_sha256=digest(after), elapsed_ms=results,
                median_ms={q: {v: median(times) for v, times in data.items()} for q, data in results.items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "source", "manifest"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    print(json.dumps(measure(args.before.resolve(), args.after.resolve(), args.source,
                             args.manifest, args.rounds), indent=2))
