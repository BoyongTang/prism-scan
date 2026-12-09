# Query and native Metal improvements

Measured on 2026-12-09 on an Apple M5 Pro (18 CPU cores, 48 GiB unified memory), macOS 27.3, 16 KiB pages. Both executables used a release build and the same 1,073,741,824-byte file, generated with seed `0x505249534D5F5031`. The baseline was the public v0.1.0 source at `b044672`. The measured query binary came from the first implementation in PR #1 (Git revision `7e43f05`). The executable digests and individual timings are recorded below.

## File queries

Each measurement starts a new process with `--engine simd --threads 0` and writes stdout to a regular file. One warm-up per binary and workload precedes five measured pairs with alternating order. Result verification occurs outside the timed region. These times include opening the file, evaluation, aggregation or ordered output, and process exit.

| Workload | v0.1.0 ms | Updated ms | Speedup | Updated GB/s | Updated GiB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rare event, ordered rows | 147.538 | 103.096 | 1.43× | 10.415 | 9.700 |
| Numeric conjunction, count | 253.806 | 203.325 | 1.25× | 5.281 | 4.918 |
| Auth errors, ordered rows | 264.220 | 143.220 | 1.84× | 7.497 | 6.982 |
| All error latencies, stats | 254.813 | 205.517 | 1.24× | 5.225 | 4.866 |
| Auth error latencies, stats | 259.657 | 136.884 | 1.90× | 7.844 | 7.305 |

In the 11,335,727-record input, the unescaped literal `"auth"` occurs in 2,835,493 rows. A row sieve for that literal can eliminate about 75% of this file before JSON validation. The structured filter subsequently selects 426,259 rows. Escaped rows remain eligible for exact evaluation. The rare event literal occurs in 22,384 rows. Workloads without a mandatory value literal use the shared field traversal without a literal prefilter.

### Expressions and samples

| ID | Query | v0.1.0 runs (ms) | Updated runs (ms) |
| --- | --- | --- | --- |
| Q1 | `.event == "payment_error"` | 145.627, 148.580, 143.539, 149.614, 147.538 | 102.528, 102.560, 104.794, 104.055, 103.096 |
| Q2 | `.status >= 500 and .latency_ms > 50 \| count` | 253.432, 250.859, 265.525, 253.806, 256.404 | 203.325, 200.180, 203.637, 208.945, 201.825 |
| W2 | `.status >= 500 and .service == "auth"` | 271.916, 264.213, 262.536, 267.337, 264.220 | 142.132, 140.798, 147.494, 143.220, 156.315 |
| W3 | `.status >= 500 \| stats(.latency_ms)` | 254.813, 270.956, 255.767, 253.262, 252.613 | 205.517, 201.321, 203.397, 205.875, 206.071 |
| compound | `.status >= 500 and .service == "auth" \| stats(.latency_ms)` | 260.814, 256.185, 259.657, 252.302, 270.072 | 136.884, 137.967, 136.369, 136.120, 139.445 |

Executable SHA-256: baseline `58a155eff99b7ebf577a37d07c4fd80fcd95245725dc7232e2c7e3a520a82607`, updated `4f678b352f7e8c75ed6a314e31c859192682ac46d2a31855df16fa8d798dee90`. The ordered W2 digest after trimming trailing JSON whitespace was `043aa7b97e5d0b8dc600e84bfda6d507c64574e49e512029498ee01da83177d6` on every run. The numeric count, sum, min, max and mean were checked against the generator or a separate Python JSON reference.

### Reproduce

Run from a checkout of the updated source. Temporary files include the old checkout and the shared input.

```sh
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/old"
git archive v0.1.0 | tar -x -C "$work/old"
cargo build --locked --release --manifest-path "$work/old/Cargo.toml" -p prism-cli
cargo build --locked --release -p prism-cli --bin prism
python3 scripts/generate_query_bench.py "$work/events.ndjson" --bytes 1073741824 > "$work/expected.json"
python3 -B scripts/bench_query_delta.py "$work/old/target/release/prism-cli" target/release/prism "$work/events.ndjson" "$work/expected.json" --rounds 5
```

## Native Metal scan

Apple M5 Pro, macOS 27.3, 48 GiB unified memory, 16 KiB VM pages. The baseline is the local v0.1.0 release benchmark binary. To isolate the Metal change, the candidate was built from the same tag with the native Metal changes and shared suffix-parity helper. Both used the same release profile. Times are the scan measurements from the CLI. They include host preparation, mapped-buffer submission, GPU work and ordered reduction. Process startup and the independent scalar oracle are timed separately by the CLI.

Each process mapped its input once, used a 256 MiB batch cap and ran seven scans. For the NDJSON case we used the median of fourteen timings per binary, launching baseline, candidate, candidate, baseline. Each slash-only case used the median of seven timings per binary, alternating launch order by file size. The 1 GiB file contained 11,335,727 valid records generated with seed `0x505249534D5F5031`. Each synthetic stress input consisted entirely of byte `0x5c`. All timed scans passed the scalar oracle.

| Input | v0.1.0 ms | Updated ms | v0.1.0 / updated | Updated GB/s | Updated GiB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 GiB valid NDJSON | 19.530 | 19.270 | 1.01× | 55.721 | 51.894 |
| 8 MiB backslashes | 155.043 | 0.981 | 158.00× | 8.549 | 7.961 |
| 16 MiB backslashes | 566.744 | 1.451 | 390.68× | 11.565 | 10.771 |
| 32 MiB backslashes | 2029.635 | 1.910 | 1062.75× | 17.570 | 16.363 |

The host supplies one escape seed for every 256 tiles (4 MiB). A GPU preparation pass computes one entry byte per tile from disjoint, bounded suffixes. The counting and anchor-sieve kernels each use three threadgroup barriers for carry propagation, quote propagation, and final reduction. The preparation pass uses one threadgroup barrier, with a GPU buffer barrier before the main pass. On the scan path a tile of all backslashes preserves the entering escape parity. Forwarding this state across stripes keeps total suffix work linear.

<details><summary>Individual scan timings in milliseconds</summary>

| Input | Binary | Timings (ms) |
| --- | --- | --- |
| slashes-8 | v0.1.0 / 1 | 146.001125, 144.692958, 166.434291, 155.042875, 146.267291, 166.725125, 172.989208 |
| slashes-8 | updated / 1 | 3.615708, 0.981292, 0.714708, 0.701625, 0.691083, 1.248125, 1.031334 |
| slashes-16 | updated / 1 | 5.111708, 2.105917, 1.524, 1.08525, 1.044917, 1.450667, 1.437667 |
| slashes-16 | v0.1.0 / 1 | 515.143875, 566.814083, 583.113792, 555.456708, 566.743709, 572.077834, 538.674459 |
| slashes-32 | v0.1.0 / 1 | 2027.193291, 2038.149167, 2161.438042, 2017.22625, 2029.634833, 2134.764167, 1975.729458 |
| slashes-32 | updated / 1 | 7.371583, 3.474166, 1.853167, 1.834084, 1.84, 1.983042, 1.909792 |
| events-1g | v0.1.0 / 1 | 237.652792, 19.898708, 20.964208, 17.599416, 19.99275, 19.812084, 18.035542 |
| events-1g | v0.1.0 / 2 | 91.049875, 19.142667, 18.593209, 18.815083, 18.315333, 19.247459, 21.447791 |
| events-1g | updated / 1 | 92.294625, 17.806875, 21.02175, 17.615166, 18.683, 19.553958, 18.126917 |
| events-1g | updated / 2 | 90.529, 18.985958, 20.589959, 20.161625, 17.867792, 17.663958, 21.750333 |

</details>

The measured binaries had SHA-256 digests v0.1.0 `58a155eff99b7ebf577a37d07c4fd80fcd95245725dc7232e2c7e3a520a82607`, updated `9d1dcff53a2727b3bf2a90b03ccc732e6c87d44368b0ff299ec2ef1ba44a8207`.

From the repository root, create the inputs in a temporary directory. Run the same scan command for the ordinary and slash-only files with each release binary.

```sh
bench_dir=$(mktemp -d)
python3 scripts/generate_query_bench.py "$bench_dir/events.ndjson" --bytes 1073741824 --seed 0x505249534D5F5031
python3 -c 'from pathlib import Path; import sys; [(Path(sys.argv[1]) / f"slashes-{mib}").write_bytes(bytes([92]) * (mib << 20)) for mib in (8, 16, 32)]' "$bench_dir"
prism-cli scan "$bench_dir/events.ndjson" --engine metal --batch-mb 256 --repeat 7 --verify-oracle --json
prism-cli scan "$bench_dir/slashes-32" --engine metal --batch-mb 256 --repeat 7 --verify-oracle --json
rm "$bench_dir/events.ndjson" "$bench_dir"/slashes-{8,16,32}
rmdir "$bench_dir"
```

## Limited queries and rotated inputs

Paired measurements on the same Apple M5 Pro, macOS 27.3, 16 KiB pages. The before binary came from the reviewed branch at `7274a54`; the after binary used the follow-up implementation at `9f112cb`. Each CLI ran in a fresh process. One warm-up pair preceded five measured pairs per workload, with alternating launch order. The table reports whole-process wall time, including startup, GPU preparation where applicable and collecting stdout. Result validation ran after each timed process.

| Workload | Before (ms) | After (ms) | Speedup |
| --- | ---: | ---: | ---: |
| Limited query · mmap | 97.580 | 42.421 | 2.30× |
| Limited query · gzip | 230.630 | 42.718 | 5.40× |
| Limited query · Zstandard | 220.966 | 37.939 | 5.82× |
| Absent raw literal on escaped rows | 33.620 | 17.091 | 1.97× |
| Rotated logs · native Metal scan | 80.547 | 48.074 | 1.68× |
| Rotated logs · native Metal query | 75.395 | 43.457 | 1.73× |
| Rotated logs · wgpu scan | 86.817 | 43.632 | 1.99× |
| Rotated logs · wgpu query | 95.190 | 43.576 | 2.18× |

The 128 MiB fixture contains 1,048,576 rows of 128 bytes, each with an escaped Windows path. Every 8,192nd row has status 503. The query `.status >= 500 | stats(.n)` used `--limit 100 --engine simd --threads 0`. Its 100th match ends at 100 MiB of logical input. All six statistical fields were checked against the indices of those 100 rows for plain input and both compressed encodings. The raw-literal case used `exists(.n) and raw ~= "absent-marker" | count` on the full file and returned zero.

The rotation test passed 16 separate 256 KiB files to one process. Each scan used `--batch-mb 1 --verify-oracle --json` and verified the path, count and oracle result for each input. Each `| count` query returned 32,768. Explicit `--engine vulkan` used wgpu’s Metal adapter on this host. These timings cover 4 MiB across all files.

<details><summary>Five measured samples per binary, milliseconds</summary>

| Workload | Before | After |
| --- | --- | --- |
| Limited query · mmap | 96.442, 97.580, 97.680, 98.690, 97.280 | 41.764, 38.883, 43.716, 42.797, 42.421 |
| Limited query · gzip | 227.591, 232.037, 230.630, 231.242, 225.464 | 43.360, 42.718, 41.984, 42.945, 41.837 |
| Limited query · Zstandard | 222.325, 220.966, 219.957, 224.238, 217.398 | 35.443, 38.611, 37.074, 37.939, 38.568 |
| Absent raw literal on escaped rows | 33.587, 34.161, 33.620, 34.103, 33.321 | 16.925, 17.091, 16.797, 17.728, 17.189 |
| Rotated logs · native Metal scan | 80.547, 81.581, 80.288, 82.496, 76.456 | 48.074, 43.981, 52.662, 47.757, 48.734 |
| Rotated logs · native Metal query | 79.190, 74.608, 77.581, 75.395, 73.593 | 45.411, 43.457, 42.925, 42.665, 44.138 |
| Rotated logs · wgpu scan | 86.817, 87.102, 85.686, 87.771, 85.430 | 44.525, 43.179, 43.869, 43.480, 43.632 |
| Rotated logs · wgpu query | 94.084, 94.534, 95.190, 95.824, 96.453 | 43.647, 43.633, 43.576, 42.713, 43.091 |

</details>

Executable SHA-256 values were `88a41196c646c6ab72f767b45c89bdaf9b4a5a9ad71f92c471dee495935d6add` (before) and `6a3b03f850b999a3ed04f02f9a45aa930359572ef52bbd00b784b6c26e42a39d` (after).

Build both revisions with `cargo build --locked --release -p prism-cli --bin prism`. Pass their executable paths to the script below. Python 3 and the `zstd` executable are required. Omit either GPU option to run on a host without that backend. The script creates and removes its temporary inputs.

```sh
python3 -B scripts/bench_limited_inputs.py /path/to/before/prism target/release/prism --gpu metal --gpu vulkan --rounds 5
```
