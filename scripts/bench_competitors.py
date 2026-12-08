"""Measure complete processes and check their answers on one valid NDJSON file."""

import argparse
from datetime import datetime
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shlex
import shutil
from statistics import median
import subprocess
import sys
import tempfile
import time

from generate_query_bench import generate


FILTER = '.status >= 500 and .service == "auth"'
AGGREGATE = '.status >= 500 | stats(.latency_ms)'
JQ_STATS = """reduce inputs as $r
  ({matched_records:0, numeric_count:0, sum:0, min:null, max:null};
   if $r.status >= 500 then
     .matched_records += 1 | .numeric_count += 1 | .sum += $r.latency_ms |
     (if .min == null or $r.latency_ms < .min then .min = $r.latency_ms else . end) |
     (if $r.latency_ms > .max then .max = $r.latency_ms else . end)
   else . end)
  | .mean = (if .numeric_count > 0 then .sum / .numeric_count else null end)"""


def command_text(*args):
    return subprocess.check_output(args, text=True).strip()


def machine():
    if sys.platform == "darwin":
        cpu = command_text("sysctl", "-n", "machdep.cpu.brand_string")
        ram = int(command_text("sysctl", "-n", "hw.memsize"))
        os_name = "macOS " + platform.mac_ver()[0]
    else:
        info = Path("/proc/cpuinfo")
        cpu = platform.machine()
        if info.exists():
            for line in info.read_text().splitlines():
                if line.startswith("model name"):
                    cpu = line.partition(":")[2].strip()
                    break
        ram = os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")
        os_name = platform.platform()
    return f"{cpu}, {ram / (1 << 30):.1f} GiB RAM, {os_name}, {platform.machine()}, page {os.sysconf('SC_PAGE_SIZE')} B"


def row_summary(path):
    # jq compacts the final record's padding. Ignore trailing JSON whitespace only.
    digest = hashlib.sha256()
    count = 0
    with path.open("rb") as rows:
        for row in rows:
            digest.update(row.rstrip(b" \t\r\n") + b"\n")
            count += 1
    return count, digest.hexdigest()


def check_stats(value, source):
    wanted = dict(matched_records=source["errors"], numeric_count=source["errors"],
                  sum=source["latency_sum"], min=source["latency_min"], max=source["latency_max"])
    for key, expected in wanted.items():
        if value[key] != expected:
            raise ValueError(f"{key}: {value[key]} != {expected}")
    count = source["errors"]
    mean = value["mean"]
    if (count and not math.isclose(mean, wanted["sum"] / count, rel_tol=1e-12)) or (not count and mean is not None):
        raise ValueError(f"bad mean: {mean}")
    return str(count)


def benchmark(args, directory):
    binary = str(Path("target/release/prism-cli").resolve())
    data = directory / "events.ndjson"
    row_output = directory / "stdout"
    seed = 0x505249534D5F5031
    source = generate(data, args.bytes, seed)
    commands = [
        ("W1 / wc", "wc", ["wc", "-l", data]),
        ("W1 / prism auto", "scan", [binary, "scan", data, "--json"]),
        ("W2 / jq", "filter", ["jq", "-c", "select(" + FILTER + ")", data]),
        ("W2 / rg", "regex", ["rg", "--no-config", "--color", "never", "--no-filename", "--no-line-number", '"status":50[0-9]', data]),
        ("W2 / prism auto", "filter", [binary, "query", FILTER, data]),
        ("W3 / jq", "aggregate", ["jq", "-n", JQ_STATS, data]),
        ("W3 / prism auto", "aggregate", [binary, "query", AGGREGATE, data]),
    ]
    if args.wgpu:
        commands.insert(2, ("W1 / prism WGSL", "scan", [binary, "scan", data, "--engine", "vulkan", "--json"]))
    tools = {}
    for program in ("wc", "rg", "jq"):
        path = shutil.which(program)
        if path:
            version = subprocess.run([path, "--version"], capture_output=True, text=True)
            tools[program] = version.stdout.splitlines()[0] if version.returncode == 0 and version.stdout else path + " (OS tool)"
    results = {name: [] for name, _, _ in commands}
    outcomes = {}
    backends = {}
    filter_digest = None
    scan_signature = None
    semantics = ("bytes_scanned", "clean_quotes", "structural_chars", "record_newlines", "records",
                 "unclosed_string_at_eof", "trailing_backslash_carry_at_eof")
    for iteration in range(args.runs):
        for name, mode, cmd in commands:
            if cmd[0] != binary and cmd[0] not in tools:
                continue
            print(f"Round {iteration + 1}/{args.runs} • {name}", file=sys.stderr, flush=True)
            with row_output.open("wb") as out:
                start = time.perf_counter_ns()
                rc = subprocess.run(cmd, stdout=out).returncode
                elapsed = (time.perf_counter_ns() - start) / 1e6
            if rc and not (mode == "regex" and rc == 1 and source["errors"] == 0):
                raise subprocess.CalledProcessError(rc, cmd)
            if mode == "wc":
                actual, expected = int(row_output.read_bytes().split()[0]), source["records"]
            elif mode == "scan":
                value = json.loads(row_output.read_bytes())
                actual, expected = value["records"], source["records"]
                if value["bytes_scanned"] != args.bytes or value["record_newlines"] != expected:
                    raise ValueError(f"scan disagrees with generator: {value}")
                signature = tuple(value[key] for key in semantics)
                if scan_signature is not None and signature != scan_signature:
                    raise ValueError(f"{name} lexical statistics differ")
                scan_signature = signature
                backends[name] = value["backend"]
            elif mode == "aggregate":
                actual, expected = int(check_stats(json.loads(row_output.read_bytes()), source)), source["errors"]
            else:
                actual, digest = row_summary(row_output)
                expected = source["auth_errors"] if mode == "filter" else source["errors"]
                if mode == "filter":
                    if filter_digest is not None and digest != filter_digest:
                        raise ValueError(f"{name} row contents or order differ")
                    filter_digest = digest
            if actual != expected:
                raise ValueError(f"{name}: {actual} != {expected}")
            results[name].append(elapsed)
            outcomes[name] = actual
    # Every result below has passed its workload-specific check outside the timed section.
    report = [
        "# v0.1.0 · external tool benchmarks", "",
        f"Measured {datetime.now().astimezone().isoformat(timespec='seconds')}. {machine()}.",
        f"Release binary built with {command_text('rustc', '--version')}. "
        + "; ".join(f"{tool}: {tools.get(tool, 'N/A')}" for tool in ("wc", "rg", "jq")) + ".", "",
        f"Valid NDJSON input: {args.bytes:,} bytes, {source['records']:,} rows, seed {seed:#x}. "
        "The generator independently tallies the expected outputs. Each row contains service, status and latency_ms. "
        "Each sample starts a fresh process and writes stdout to the same temporary filesystem. "
        "Samples include startup, input, processing and output through process exit, with natural OS caching. "
        "All tools read the same file in the listed order each round. Verification runs outside the timer.", "",
        "| Workload / tool | Checked count | Wall times in run order (ms) | Median (ms) | GB/s | GiB/s |",
        "| --- | ---: | --- | ---: | ---: | ---: |",
    ]
    for name, _, _ in commands:
        samples = results[name]
        if samples:
            ms = median(samples)
            report.append(f"| {name} | {outcomes[name]:,} | " + " / ".join(f"{s:.3f}" for s in samples)
                          + f" | {ms:.3f} | {args.bytes / 1e6 / ms:.4f} | {args.bytes * 1000 / (1 << 30) / ms:.4f} |")
        else:
            report.append(f"| {name} | N/A | unavailable | — | — | — |")
    report += ["", "W1 counts physical newlines with wc. Prism indexes quotes and structural bytes and counts logical records. "
               "Both counts agree on this valid one-record-per-line input. Selected scan backends: "
               + ", ".join(f"{k} = {v}" for k, v in backends.items()) + ".", "",
               f"W2 writes the {source['auth_errors']:,} auth rows with status ≥ 500. "
               f"The regular expression matches {source['errors']:,} rows across all services and serves as a coarse baseline. "
               f"Structured output SHA-256 after trimming trailing record whitespace: {filter_digest}.", "",
               f"W3 checks every aggregate field against the generator: matched_records = numeric_count = {source['errors']:,}, "
               f"sum = {source['latency_sum']:,}, min = {json.dumps(source['latency_min'])}, max = {json.dumps(source['latency_max'])}. "
               "Mean is checked against sum / numeric_count, and is null for empty results.", ""]
    for work in ("W2", "W3"):
        if results[f"{work} / jq"]:
            speedup = median(results[f"{work} / jq"]) / median(results[f"{work} / prism auto"])
            report.append(f"{work}: jq median / prism auto median = {speedup:.2f}×.")
            report.append("")
    if args.wgpu:
        verify = subprocess.run([binary, "scan", data, "--engine", "vulkan", "--repeat", "5",
                                 "--batch-mb", "32", "--verify-oracle", "--json", "--stats"],
                                check=True, text=True, capture_output=True)
        sample = json.loads(verify.stdout)
        if sample["oracle_verified"] is not True or tuple(sample[key] for key in semantics) != scan_signature:
            raise ValueError("explicit WGSL oracle verification failed")
        report += ["## Explicit WGSL scan", "",
                   "Separate from the process comparisons above, this run scans one mapping five times "
                   "with a 32 MiB batch limit and verifies all seven lexical results against the scalar oracle. "
                   "Kernel scan times in execution order (ms): " + " / ".join(map(str, sample["scan_ms_runs"])) + ". "
                   + f'Median {sample["scan_ms_median"]} ms, {sample["GB/s"]:.4f} GB/s, {sample["GiB/s"]:.4f} GiB/s.',
                   "", "Diagnostics captured from stderr:", "", "~~~text", verify.stderr.rstrip(), "~~~", ""]
    report += ["## Reproduce", "", "~~~sh", f"./scripts/bench_competitors.sh --bytes {args.bytes} --runs {args.runs}"
               + (" --wgpu" if args.wgpu else ""), "~~~", "", "Timed commands (INPUT is the generated file):", "", "~~~sh"]
    for _, _, cmd in commands:
        report.append(shlex.join(["prism-cli" if x == binary else "INPUT" if x == data else str(x) for x in cmd]))
    report += ["~~~", ""]
    return "\n".join(report)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bytes", type=int, default=1 << 30)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--wgpu", action="store_true", help="also time explicit WGSL execution on a supported adapter")
    parser.add_argument("--output", type=Path, help="write the complete report after all checks pass")
    args = parser.parse_args()
    if args.runs < 1 or args.bytes < 256:
        parser.error("--runs must be positive and --bytes at least 256")
    with tempfile.TemporaryDirectory(prefix="prism-competitors-") as tmp:
        report = benchmark(args, Path(tmp))
    if args.output:
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report)


if __name__ == "__main__":
    main()
