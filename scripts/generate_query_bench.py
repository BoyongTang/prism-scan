#!/usr/bin/env python3
"""Generate valid NDJSON for query benchmarks and independently tally expected answers."""

import argparse
import hashlib
import json
from pathlib import Path


def generate(path, size, seed):
    if size < 256:
        raise ValueError("use at least 256 bytes for this workload")
    services = ("api", "auth", "jobs", "billing")
    state = seed & 0xFFFFFFFF
    rows = errors = rare = auth_errors = total_latency = 0
    minimum = maximum = None
    rare_digest = hashlib.sha256()
    auth_digest = hashlib.sha256()
    remaining = size
    # Exclusive creation also protects an existing benchmark or mapped input.
    with path.open("xb", buffering=8 << 20) as out:
        while remaining:
            state = (1664525 * state + 1013904223) & 0xFFFFFFFF
            bucket = (state >> 5) % 1000
            error = bucket < 150
            payment_error = bucket < 2
            service = services[(state >> 24) % len(services)]
            status = (500, 502, 503)[state % 3] if error else 200
            latency = 51 + ((state >> 8) % 950) if error else 1 + (state % 75)
            level = "error" if error else "info"
            event = "payment_error" if payment_error else "request"
            row = (
                f'{{"id":{rows},"service":"{service}","status":{status},'
                f'"latency_ms":{latency},"level":"{level}","event":"{event}"}}\n'
            ).encode("ascii")
            slack = remaining - len(row)
            if slack < 256:
                row = row[:-1] + b" " * slack + b"\n"
            out.write(row)
            remaining -= len(row)
            rows += 1
            if payment_error:
                rare += 1
                rare_digest.update(row)
            if error:
                errors += 1
                if service == "auth":
                    auth_errors += 1
                    auth_digest.update(row.rstrip() + b"\n")
                total_latency += latency
                minimum = latency if minimum is None else min(minimum, latency)
                maximum = latency if maximum is None else max(maximum, latency)
    return dict(bytes=size, seed=seed, records=rows, rare=rare,
                rare_sha256=rare_digest.hexdigest(), errors=errors, auth_errors=auth_errors,
                auth_sha256=auth_digest.hexdigest(),
                latency_sum=total_latency, latency_min=minimum, latency_max=maximum)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("output", type=Path)
    p.add_argument("--bytes", type=int, default=1 << 30)
    p.add_argument("--seed", type=lambda s: int(s, 0), default=0x505249534D5F5031)
    args = p.parse_args()
    print(json.dumps(generate(args.output, args.bytes, args.seed)))
