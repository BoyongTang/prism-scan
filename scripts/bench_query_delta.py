#!/usr/bin/env python3
"""Compare two release CLIs on one immutable input produced by generate_query_bench.py."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns

from bench_query import check_output, digest


def scan_pairs(tools, source, expected, engine, rounds):
    """One sample is the median of five core scans, with an untimed oracle check."""
    samples = {label: [] for label, _ in tools}
    backends = {}
    for i in range(rounds + 1):
        for label, exe in (tools if i % 2 == 0 else reversed(tools)):
            report = json.loads(subprocess.check_output(
                [exe, "scan", source, "--engine", engine, "--threads", "0", "--repeat", "5",
                 "--verify-oracle", "--json"], env=dict(os.environ, PRISM_LANG="en"),
            ))
            if (not report["oracle_verified"] or report["records"] != expected["records"]
                    or report["bytes_scanned"] != expected["bytes"]
                    or len(report["scan_ms_runs"]) != 5
                    or backends.setdefault(label, report["backend"]) != report["backend"]):
                raise ValueError(f"unexpected scan result from {label}: {report}")
            if i:
                samples[label].append(report["scan_ms_median"])
    return dict(backends=backends, samples_ms=samples,
                median_ms={k: median(v) for k, v in samples.items()})


def measure(before, after, source, manifest, rounds, engine="simd", extended=False, scan=False):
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
    projection = hashlib.sha256()
    groups = Counter()
    requests = 0
    if extended:
        cases.update({
            "project": "select(.id,.service,.latency_ms)",
            "group": "group_by(.service) | count",
            "raw": 'raw ~= "request" | count',
            "dense": ".status >= 0 | count",
            "miss": ".status == 599 | count",
        })
    # The generator emits compact JSON with literal keys, so its own service
    # spelling is a valid fast filter for this independent Python reference.
    n = total = 0
    low = high = None
    with source.open("rb") as stream:
        for row in stream:
            if not extended and b'"service":"auth"' not in row:
                continue
            obj = json.loads(row)
            if extended:
                fields = {k: obj[k] for k in ("id", "service", "latency_ms")}
                projection.update((json.dumps(fields, separators=(",", ":")) + "\n").encode())
                groups[obj["service"]] += 1
                requests += b"request" in row
            if obj["service"] == "auth" and obj["status"] >= 500:
                v = obj["latency_ms"]
                total += v
                n += 1
                low = v if low is None else min(low, v)
                high = v if high is None else max(high, v)
    if n != expected["auth_errors"] or (extended and sum(groups.values()) != expected["records"]):
        raise ValueError("input record counts differ from the generator manifest")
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
                        subprocess.run([exe, "query", expr, source, "--engine", engine, "--threads", "0"],
                                       stdout=out, env={**os.environ, "PRISM_LANG": "en"}, check=True)
                        ns = perf_counter_ns() - begin
                    if name == "project":
                        if digest(output) != projection.hexdigest():
                            raise ValueError(f"project from {label} differs in bytes or order")
                    elif name == "group":
                        actual = [json.loads(line) for line in output.read_bytes().splitlines()]
                        if actual != [{"key": k, "count": groups[k]} for k in sorted(groups)]:
                            raise ValueError(f"group counts or order from {label} differ")
                    elif name in ("dense", "raw", "miss"):
                        count = {"dense": expected["records"], "raw": requests, "miss": 0}[name]
                        if output.read_bytes() != f"{count}\n".encode():
                            raise ValueError(f"{name} count from {label} differs")
                    elif name == "W2":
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
    return dict(bytes=expected["bytes"], seed=expected["seed"], engine=engine, expressions=cases,
                scan=scan_pairs(tools, source, expected, engine, rounds) if scan else None,
                projection_sha256=projection.hexdigest() if extended else None,
                input_sha256=digest(source),
                before_sha256=digest(before), after_sha256=digest(after), elapsed_ms=results,
                median_ms={q: {v: median(times) for v, times in data.items()} for q, data in results.items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "source", "manifest"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--engine", choices=("auto", "scalar", "simd", "metal", "vulkan"), default="simd")
    parser.add_argument("--extended", action="store_true",
                        help="also check full projection, groups, raw search and both selectivity extremes")
    parser.add_argument("--scan", action="store_true",
                        help="also compare five-repeat core scans and check each with the scalar oracle")
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    print(json.dumps(measure(args.before.resolve(), args.after.resolve(), args.source,
                             args.manifest, args.rounds, args.engine, args.extended, args.scan), indent=2))
