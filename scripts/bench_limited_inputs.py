"""Compare two release CLIs on sparse limits, escaped rows and rotated GPU input."""
import argparse
import gzip
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from statistics import median
from time import perf_counter_ns

ROWS = 1 << 20
ROW_BYTES = 128
STRIDE = 8192
LIMIT = 100
SHARDS = 16
SHARD_BYTES = 256 << 10


def inputs(work):
    plain = work / "events.ndjson"
    with plain.open("wb") as out:
        for i in range(ROWS):
            status = 503 if (i + 1) % STRIDE == 0 else 200
            row = rb'{"status":%d,"n":%d,"service":"auth","path":"C:\\logs\\daemon","msg":"log entry"}' % (status, i)
            out.write(row.ljust(ROW_BYTES - 1) + b"\n")
    gz = work / "events.gz"
    with plain.open("rb") as src, gzip.open(gz, "wb", compresslevel=1) as dest:
        shutil.copyfileobj(src, dest)
    zst = work / "events.zst"
    subprocess.run(["zstd", "-q", "-1", plain, "-o", zst], check=True)
    rotated = [work / f"part-{i:02d}.ndjson" for i in range(SHARDS)]
    with plain.open("rb") as src:
        for shard in rotated:
            shard.write_bytes(src.read(SHARD_BYTES))
    return (plain, gz, zst), rotated


def workloads(files, rotated, engines):
    samples = [i * STRIDE - 1 for i in range(1, LIMIT + 1)]
    stats = dict(matched_records=LIMIT, numeric_count=LIMIT, sum=sum(samples),
                 min=min(samples), max=max(samples), mean=sum(samples) / LIMIT)
    for path in files:
        args = ["query", ".status >= 500 | stats(.n)", path, "--limit", str(LIMIT),
                "--engine", "simd", "--threads", "0"]
        yield f"limit {path.suffix}", args, stats
    yield "raw miss", ["query", 'exists(.n) and raw ~= "absent-marker" | count',
                       files[0], "--engine", "simd", "--threads", "0"], 0
    for engine in engines:
        opts = ["--engine", engine, "--batch-mb", "1"]
        yield f"{engine} scan", ["scan", *rotated, *opts, "--json", "--verify-oracle"], None
        yield f"{engine} query", ["query", "| count", *rotated, *opts], SHARDS * SHARD_BYTES // ROW_BYTES


def check(output, expected, rotated):
    if expected is not None:
        if json.loads(output) != expected:
            raise ValueError(f"unexpected query output: {output!r}")
        return
    reports = [json.loads(line) for line in output.splitlines()]
    if len(reports) != len(rotated):
        raise ValueError("incomplete scan output")
    for result, path in zip(reports, rotated):
        if (result["path"], result["records"], result["oracle_verified"]) != (
                str(path), SHARD_BYTES // ROW_BYTES, True):
            raise ValueError(f"incorrect scan result for {path}")


def benchmark(before, after, engines, rounds):
    results = {}
    env = dict(os.environ, PRISM_LANG="en")
    with tempfile.TemporaryDirectory(prefix="prism-limit-bench-") as temp:
        files, rotated = inputs(Path(temp))
        for name, args, expected in workloads(files, rotated, engines):
            times = {"before": [], "after": []}
            pair = [("before", before), ("after", after)]
            for i in range(rounds + 1):
                for label, exe in (pair if i % 2 == 0 else reversed(pair)):
                    start = perf_counter_ns()
                    output = subprocess.check_output([exe, *args], env=env)
                    elapsed = (perf_counter_ns() - start) / 1e6
                    check(output, expected, rotated)
                    if i:
                        times[label].append(elapsed)
            results[name] = dict(samples_ms=times, medians_ms={k: median(v) for k, v in times.items()})
    return dict(results=results, executable_sha256={
        k: hashlib.sha256(p.read_bytes()).hexdigest() for k, p in [("before", before), ("after", after)]
    })


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--gpu", choices=("vulkan", "metal"), action="append", default=[])
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    print(json.dumps(benchmark(args.before.resolve(), args.after.resolve(), args.gpu, args.rounds), indent=2))
