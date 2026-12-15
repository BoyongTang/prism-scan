#!/usr/bin/env python3
"""Profile an all-matches NDJSON query on macOS and print the evidence as JSON.

Requires Python 3.9+, macOS libproc, vmmap, time, pgrep, ps and a release
prism-cli. Run as the same user as the query with permission to inspect it.
Use a stable input of at least 16 MiB. The first run compares stdout with the
input byte for byte while collecting snapshots. The second runs uninterrupted
with stdout redirected to /dev/null, for independent process high-water marks.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time

MIB = 1024 * 1024
QUERY = 'raw ~= ""'
DEFAULT_BINARY = Path(__file__).resolve().parents[1] / "target/release/prism-cli"


class RUsageInfoV0(ctypes.Structure):
    # <sys/resource.h>, struct rusage_info_v0.
    _fields_ = [("uuid", ctypes.c_ubyte * 16)] + [
        (name, ctypes.c_uint64) for name in (
            "user_time", "system_time", "pkg_idle_wkups", "interrupt_wkups",
            "pageins", "wired_size", "resident_size", "phys_footprint",
            "proc_start_abstime", "proc_exit_abstime",
        )
    ]


def process_usage(pid):
    proc = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
    call = proc.proc_pid_rusage
    call.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.POINTER(RUsageInfoV0)]
    call.restype = ctypes.c_int
    usage = RUsageInfoV0()
    if call(pid, 0, ctypes.byref(usage)) != 0:  # RUSAGE_INFO_V0
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error))
    return usage


def query_pid(time_pid, binary):
    children = subprocess.check_output(
        ["/usr/bin/pgrep", "-P", str(time_pid)], text=True
    ).splitlines()
    if len(children) != 1:
        raise RuntimeError(f"expected one child of time, found {children}")
    pid = int(children[0])
    command = subprocess.check_output(
        ["/bin/ps", "-p", str(pid), "-o", "comm="], text=True
    ).strip()
    if Path(command).name != binary.name:
        raise RuntimeError(f"unexpected child: {command}")
    return pid


def snapshot(pid, path, size, include_dirty):
    """Freeze the query, pair its RSS with its own resident input pages."""
    os.kill(pid, signal.SIGSTOP)
    try:
        for _ in range(50):
            state = subprocess.check_output(
                ["/bin/ps", "-p", str(pid), "-o", "state="], text=True
            ).strip()
            if state.startswith("T"):
                break
            time.sleep(0.002)
        else:
            raise RuntimeError("query did not stop for snapshot")

        before = process_usage(pid)
        vmmap = subprocess.check_output([
            "/usr/bin/vmmap", "-pages", "-wide", "-noCoalesce", str(pid)
        ], text=True)
        after = process_usage(pid)
    finally:
        os.kill(pid, signal.SIGCONT)

    rows = [line for line in vmmap.splitlines() if line.rstrip().endswith(" " + str(path))]
    page = os.sysconf("SC_PAGESIZE")
    vm_pages = resident_pages = dirty_pages = 0
    for line in rows:
        # -pages prints integral counts. Current permissions must be r--.
        match = re.search(r"\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*\]\s+r--/", line)
        if not match:
            raise RuntimeError(f"unexpected input mapping: {line}")
        vm, resident, dirty, _ = map(int, match.groups())
        vm_pages += vm
        resident_pages += resident
        dirty_pages += dirty
    if vm_pages != (size + page - 1) // page or dirty_pages > resident_pages:
        raise RuntimeError(f"missing or inconsistent read-only input mapping: {rows}")
    if dirty_pages and not include_dirty:
        raise RuntimeError(f"missing, incomplete or dirty read-only input mapping: {rows}")
    resident_input = resident_pages * page
    if resident_input > before.resident_size:
        raise RuntimeError("resident input exceeds the query process RSS")
    return {
        "page_bytes": page, "input_regions": len(rows), "input_vm_bytes": vm_pages * page,
        "input_resident_bytes": resident_input, "input_dirty_pages": dirty_pages,
        "rss_bytes": before.resident_size, "phys_footprint_bytes": before.phys_footprint,
        "rss_minus_input_bytes": before.resident_size - resident_input,
        "rss_minus_clean_input_bytes": before.resident_size - resident_input + dirty_pages * page,
        "rss_after_vmmap_bytes": after.resident_size, "vmmap_input_rows": rows,
    }


def peaks(log):
    def metric(label):
        match = re.search(r"^\s*(\d+)\s+" + re.escape(label) + r"\s*$", log, re.MULTILINE)
        if not match:
            raise RuntimeError(f"missing {label!r} in time -l output: {log}")
        return int(match.group(1))
    return {
        "peak_rss_bytes": metric("maximum resident set size"),
        "peak_footprint_bytes": metric("peak memory footprint"),
        "time_l": log,
    }


def file_identity(path):
    stat = path.stat()
    return stat.st_ino, stat.st_size, stat.st_mtime_ns


def measure(path, binary, engine="auto", include_dirty=False):
    identity = file_identity(path)
    size = identity[1]
    if size < 16 * MIB:
        raise ValueError("this backpressure probe requires an input of at least 16 MiB")
    binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
    sha_in = hashlib.sha256()
    sha_out = hashlib.sha256()
    compared = 0
    samples = []
    # Allow at least two windows before EOF. The mapping can be dropped before
    # the final BufWriter flush, when only buffered output remains.
    stride = max(8 * MIB, size // 8)
    last = max(1, size - 16 * MIB)
    points = sorted({1, *range(stride, last + 1, stride), last})
    command = ["/usr/bin/time", "-l", str(binary), "query", QUERY, str(path), "--engine", engine]
    child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             bufsize=0, start_new_session=True)
    pid = None
    try:
        with path.open("rb", buffering=0) as source:
            def compare(limit):
                nonlocal compared
                chunk = child.stdout.read(min(MIB, limit - compared))
                if not chunk:
                    raise RuntimeError(f"query ended before byte {compared} of {size}")
                expected = source.read(len(chunk))
                if expected != chunk:
                    raise RuntimeError(f"stdout mismatch in chunk beginning at byte {compared}")
                sha_in.update(expected)
                sha_out.update(chunk)
                compared += len(chunk)

            for point in points:
                while compared < point:
                    compare(point)
                if pid is None:
                    pid = query_pid(child.pid, binary)
                row = snapshot(pid, path, size, include_dirty)
                row["stdout_bytes_compared"] = compared
                samples.append(row)
            while compared < size:
                compare(size)
            if source.read(1) or child.stdout.read(1):
                raise RuntimeError("unexpected additional input or output")
        log = child.stderr.read().decode()
        if child.wait() != 0:
            raise RuntimeError(log)
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
        child.stdout.close()
        child.stderr.close()

    with open(os.devnull, "wb") as sink:
        uninterrupted = subprocess.run(command, stdout=sink, stderr=subprocess.PIPE,
                                       text=True, check=True)
    if file_identity(path) != identity or hashlib.sha256(binary.read_bytes()).hexdigest() != binary_sha:
        raise RuntimeError("input file or executable changed during measurement")
    return {
        "input": str(path), "input_bytes": size, "query": QUERY, "engine": engine,
        "binary_sha256": binary_sha, "compared_bytes": compared,
        "input_sha256": sha_in.hexdigest(), "stdout_sha256": sha_out.hexdigest(),
        "sampled_rss_minus_input_min_bytes": min(r["rss_minus_input_bytes"] for r in samples),
        "sampled_rss_minus_input_max_bytes": max(r["rss_minus_input_bytes"] for r in samples),
        "sampled_rss_minus_clean_input_max_bytes": max(
            r["rss_minus_clean_input_bytes"] for r in samples
        ),
        "sampled_dirty_input_max_bytes": max(
            r["input_dirty_pages"] * r["page_bytes"] for r in samples
        ),
        "samples": samples, "sampled_process": peaks(log),
        "uninterrupted_process": peaks(uninterrupted.stderr),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("input", type=Path)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--engine", choices=("auto", "scalar", "simd", "metal", "vulkan"), default="auto")
    parser.add_argument(
        "--include-dirty", action="store_true",
        help="allow dirty read-only pages and count them in RSS minus clean input (legacy Metal)",
    )
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this probe requires macOS")
    print(json.dumps(measure(args.input.resolve(strict=True),
                             args.binary.resolve(strict=True), args.engine, args.include_dirty), indent=2))


if __name__ == "__main__":
    main()
