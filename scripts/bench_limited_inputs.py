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
SMALL_BYTES = 32 << 10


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


def small_files(source, count):
    """Create ordered, distinct rotations from the same fixed-width records."""
    with source.open("rb") as stream:
        paths = []
        for i in range(count):
            path = source.parent / f"small-{i:04d}.ndjson"
            data = stream.read(SMALL_BYTES)
            if len(data) != SMALL_BYTES:
                raise ValueError("more rotations requested than the input can supply")
            path.write_bytes(data)
            path.with_suffix(".ndjson.gz").write_bytes(gzip.compress(data, compresslevel=1, mtime=0))
            paths.append(path)
    subprocess.run(["zstd", "-q", "-1", *paths], check=True)
    for suffix in ("", ".gz", ".zst"):
        yield [Path(str(path) + suffix) for path in paths]


def workloads(files, rotated, engines, rotations=0, dense_pivots=False):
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
        yield f"{engine} scan", ["scan", *rotated, *opts, "--json", "--verify-oracle"], (rotated, SHARD_BYTES)
        yield f"{engine} query", ["query", "| count", *rotated, *opts], SHARDS * SHARD_BYTES // ROW_BYTES
    if rotations:
        opts = ["--engine", "simd", "--threads", "0"]
        records = rotations * SMALL_BYTES // ROW_BYTES
        for parts in small_files(files[0], rotations):
            fmt = parts[0].suffix
            stats = dict(matched_records=records, numeric_count=records, sum=records * (records - 1) // 2,
                         min=0, max=records - 1, mean=(records - 1) / 2)
            yield f"rotated {fmt} query", ["query", "| stats(.n)", *parts, *opts], stats
            yield f"rotated {fmt} scan", ["scan", *parts, *opts, "--json", "--verify-oracle"], (parts, SMALL_BYTES)
    if dense_pivots:
        # Exercise the quoted anchor's first payload byte at nearly every
        # position. This deliberately adversarial case is not a log mix.
        dense = files[0].parent / "dense.ndjson"
        row = b'{"message":"' + b's' * 1009 + b'"}\n'
        assert len(row) == 1024
        block = row * 1024
        with dense.open("xb") as out:
            for _ in range(256):
                out.write(block)
        for engine in ["simd", *engines]:
            yield f"dense pivot {engine}", [
                "query", '.service == "auth" | count', dense, "--engine", engine,
            ], 0


def check(output, expected):
    if not isinstance(expected, tuple):
        if json.loads(output) != expected:
            raise ValueError(f"unexpected query output: {output!r}")
        return
    rotated, size = expected
    reports = [json.loads(line) for line in output.splitlines()]
    if len(reports) != len(rotated):
        raise ValueError("incomplete scan output")
    for result, path in zip(reports, rotated):
        if (result["path"], result["records"], result["oracle_verified"]) != (
                str(path), size // ROW_BYTES, True):
            raise ValueError(f"incorrect scan result for {path}")


def benchmark(before, after, engines, rounds, rotations=0, dense_pivots=False):
    results = {}
    env = dict(os.environ, PRISM_LANG="en")
    with tempfile.TemporaryDirectory(prefix="prism-limit-bench-") as temp:
        files, rotated = inputs(Path(temp))
        for name, args, expected in workloads(files, rotated, engines, rotations, dense_pivots):
            times = {"before": [], "after": []}
            pair = [("before", before), ("after", after)]
            for i in range(rounds + 1):
                for label, exe in (pair if i % 2 == 0 else reversed(pair)):
                    start = perf_counter_ns()
                    output = subprocess.check_output([exe, *args], env=env)
                    elapsed = (perf_counter_ns() - start) / 1e6
                    check(output, expected)
                    if i:
                        times[label].append(elapsed)
            results[name] = dict(samples_ms=times, medians_ms={k: median(v) for k, v in times.items()})
    return dict(results=results, rotations=rotations, rotation_bytes=SMALL_BYTES, executable_sha256={
        k: hashlib.sha256(p.read_bytes()).hexdigest() for k, p in [("before", before), ("after", after)]
    })


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--gpu", choices=("vulkan", "metal"), action="append", default=[])
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--rotations", type=int, default=0, help="also measure N small plain, gzip and zstd files")
    parser.add_argument("--dense-pivots", action="store_true",
                        help="also test a 256 MiB adversarial file full of near matches for quoted keys")
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    if args.rotations == 1 or args.rotations < 0 or args.rotations > ROWS * ROW_BYTES // SMALL_BYTES:
        parser.error("--rotations must be zero or between 2 and 4096")
    print(json.dumps(benchmark(args.before.resolve(), args.after.resolve(), args.gpu, args.rounds,
                               args.rotations, args.dense_pivots), indent=2))
