#!/usr/bin/env python3
"""Measure P4 queries in fresh release processes and verify each result."""

import argparse
import hashlib
import json
import math
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import time


QUERIES = {
    "Q1": '.event == "payment_error"',
    "Q2": '.status >= 500 and .latency_ms > 50 | count',
    "Q3": '.level == "error" | stats(.latency_ms)',
}
ENGINES = ("auto", "simd", "scalar")


def digest(path):
    with path.open("rb") as stream:
        h = hashlib.sha256()
        for block in iter(lambda: stream.read(1 << 20), b""):
            h.update(block)
        return h.hexdigest()


def check_output(workload, output, expected):
    if workload == "Q1":
        if digest(output) != expected["rare_sha256"]:
            raise ValueError("Q1 row bytes or order differ from the generator")
        return
    if workload == "Q2":
        if output.read_bytes() != f"{expected['errors']}\n".encode():
            raise ValueError("Q2 count differs from the generator")
        return
    stats = json.loads(output.read_bytes())
    wanted = {
        "matched_records": expected["errors"],
        "numeric_count": expected["errors"],
        "sum": expected["latency_sum"],
        "min": expected["latency_min"],
        "max": expected["latency_max"],
    }
    if any(stats[key] != n for key, n in wanted.items()):
        raise ValueError(f"Q3 aggregate differs from the generator: {stats}")
    if expected["errors"]:
        if not math.isclose(stats["mean"], expected["latency_sum"] / expected["errors"], rel_tol=1e-9):
            raise ValueError(f"Q3 mean differs: {stats['mean']}")
    elif stats["mean"] is not None:
        raise ValueError("empty aggregate must have null mean")


def benchmark(args):
    expected = json.loads(args.expected.read_text())
    size = args.input.stat().st_size
    if size != expected["bytes"]:
        raise ValueError("input size differs from generator manifest")
    routes = {}
    for engine in ENGINES:
        scan = json.loads(subprocess.check_output(
            [args.binary, "scan", args.input, "--engine", engine, "--verify-oracle", "--json"]
        ))
        if scan["oracle_verified"] is not True or scan["records"] != expected["records"]:
            raise ValueError(f"scan mismatch for {engine}")
        routes[engine] = {key: scan[key] for key in ("backend", "selection_reason", "page_size")}

    results = {q: {engine: [] for engine in ENGINES} for q in QUERIES}
    with tempfile.TemporaryDirectory(prefix="prism-p4-output-", dir=args.input.parent) as temp:
        output = Path(temp) / "rows"
        for iteration in range(args.runs):
            for index, (q, expression) in enumerate(QUERIES.items()):
                rotation = (iteration + index) % len(ENGINES)
                for engine in ENGINES[rotation:] + ENGINES[:rotation]:
                    with output.open("wb") as stream:
                        begin = time.perf_counter_ns()
                        subprocess.run([args.binary, "query", expression, args.input,
                                        "--engine", engine], stdout=stream, check=True)
                        elapsed = time.perf_counter_ns() - begin
                    check_output(q, output, expected)
                    results[q][engine].append(elapsed)
                    print(f"{q} {engine} round {iteration + 1}: {elapsed / 1e6:.3f} ms", file=sys.stderr)

    for workload in results.values():
        for engine, samples in workload.items():
            ns = median(samples)
            workload[engine] = dict(wall_ns=samples, median_ms=ns / 1e6, GB_s=size / ns,
                                    GiB_s=(size / (1 << 30)) / (ns / 1e9))
    return dict(binary_sha256=digest(args.binary), generator=expected, routes=routes,
                queries=QUERIES, results=results)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("input", type=Path, help="stable NDJSON made by generate_query_bench.py")
    p.add_argument("expected", type=Path, help="JSON manifest printed by the generator")
    p.add_argument("--binary", type=Path, default=Path("target/release/prism-cli"))
    p.add_argument("--runs", type=int, default=3)
    args = p.parse_args()
    if args.runs < 1:
        p.error("--runs must be positive")
    print(json.dumps(benchmark(args), indent=2))
