# Query pipeline performance after v0.2.0

On this 1 GiB log file, the NEON query for error latency fell from **208.182 to 95.004 ms**. Projecting three fields in input order took **297.244 ms** (2.48×). For a separate full-file echo, the native Metal process peaked at **77.74 MiB** of physical footprint. The operating system can still keep the entire input resident.

Measured on 2026-12-16 on an Apple M5 Pro with 18 CPU cores, 48 GiB unified memory and 16,384-byte pages. The host ran macOS 27.3 (26C60), Rust 1.100.1 (20ddd0171, aarch64-apple-darwin), Python 3.14.6 and Zstandard CLI 1.6.0. The baseline is [v0.2.0 at 03bdc4c](https://github.com/BoyongTang/prism-scan/commit/03bdc4cd3252bec6cd77e8a287da55a0212989dc). The candidate is [28d7169](https://github.com/BoyongTang/prism-scan/commit/28d7169923548ab367811414f80163335070e055). Both executables report version 0.2.0 and use the same locked release profile. No release tag identifies the candidate.

## How to read these numbers

Each query runs in a fresh process with `--threads 0`. A pair runs both binaries on the same input, alternating the order each round. One warm-up pair precedes five measured pairs. Tables show the median of each set of five and the ratio of the two medians (baseline divided by candidate). A ratio below 1 means a slower candidate. These are warm-cache measurements on one machine. Small differences can reflect process startup, filesystem caching or scheduling.

Query wall time includes startup, opening the input, hardware initialization, evaluation, output and process exit. The ten large-file queries write to a regular file. Output validation takes place after timing. Input bandwidth divides the entire uncompressed file size by elapsed time, even when the query rejects most rows. The scan table uses the separate in-process kernel timer.

The 1,073,741,824-byte fixture contains 11,335,727 valid NDJSON records generated with seed `0x505249534D5F5031`. There are 22,384 payment errors, 1,700,751 status errors and 426,259 auth-service status errors. The generator supplies counts, ordered row digests and numeric results. A separate Python pass parses each record to check the compound aggregate, projection digest, service counts and raw hits. Every warm-up and timed result passed. For auth rows the check normalizes trailing padding as the generator does.

## Full-file queries

NEON uses `--engine simd`. The latency query tests one numeric predicate, while the auth latency query adds a string predicate. Every projected row contains `id`, `service` and `latency_ms`.

| Workload | v0.2.0 ms | Candidate ms | Ratio | GB/s | GiB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rare event | 110.498 | 76.499 | 1.44× | 14.036 | 13.072 |
| Two numeric predicates | 212.068 | 94.987 | 2.23× | 11.304 | 10.528 |
| Auth errors | 147.751 | 105.656 | 1.40× | 10.163 | 9.465 |
| Latency statistics | 208.182 | 95.004 | 2.19× | 11.302 | 10.526 |
| Auth latency statistics | 141.062 | 87.248 | 1.62× | 12.307 | 11.462 |
| Three-field projection | 737.267 | 297.244 | 2.48× | 3.612 | 3.364 |
| Count by service | 206.476 | 166.126 | 1.24× | 6.463 | 6.020 |
| Raw substring | 218.353 | 77.598 | 2.81× | 13.837 | 12.887 |
| All status codes | 200.093 | 158.721 | 1.26× | 6.765 | 6.300 |
| No status matches | 202.954 | 84.057 | 2.41× | 12.774 | 11.897 |

The other three columns show v0.2.0 → candidate in milliseconds. Scalar uses the scalar sieve with the same automatic worker count. Metal uses the native zero-copy pipeline. On this Mac `--engine vulkan` runs the WGSL kernel through `wgpu-metal`. A physical Vulkan GPU and Mesa Lavapipe can have different performance.

| Workload | Native Metal | WGSL on Metal | Parallel scalar |
| --- | ---: | ---: | ---: |
| Rare event | 298.216 → 183.573 (1.62×) | 357.098 → 315.577 (1.13×) | 230.608 → 197.979 (1.16×) |
| Two numeric predicates | 435.006 → 206.185 (2.11×) | 610.418 → 393.887 (1.55×) | 260.841 → 138.889 (1.88×) |
| Auth errors | 367.174 → 217.370 (1.69×) | 457.394 → 339.453 (1.35×) | 192.877 → 152.397 (1.27×) |
| Latency statistics | 421.166 → 181.658 (2.32×) | 454.182 → 301.175 (1.51×) | 258.460 → 137.762 (1.88×) |
| Auth latency statistics | 346.325 → 197.336 (1.76×) | 488.049 → 329.850 (1.48×) | 186.062 → 131.457 (1.42×) |
| Three-field projection | 953.183 → 358.480 (2.66×) | 973.890 → 333.449 (2.92×) | 775.150 → 348.594 (2.22×) |
| Count by service | 388.692 → 218.829 (1.78×) | 445.618 → 298.898 (1.49×) | 253.253 → 210.769 (1.20×) |
| Raw substring | 419.724 → 179.024 (2.34×) | 461.330 → 296.723 (1.55×) | 265.208 → 118.013 (2.25×) |
| All status codes | 409.850 → 221.557 (1.85×) | 437.936 → 420.532 (1.04×) | 247.534 → 204.311 (1.21×) |
| No status matches | 408.364 → 181.616 (2.25×) | 447.207 → 309.471 (1.45×) | 244.488 → 119.986 (2.04×) |

### Exact query expressions

| Workload | Argument to `prism query` |
| --- | ---: |
| Rare event | `.event == "payment_error"` |
| Two numeric predicates | `.status >= 500 and .latency_ms > 50 \| count` |
| Auth errors | `.status >= 500 and .service == "auth"` |
| Latency statistics | `.status >= 500 \| stats(.latency_ms)` |
| Auth latency statistics | `.status >= 500 and .service == "auth" \| stats(.latency_ms)` |
| Three-field projection | `select(.id,.service,.latency_ms)` |
| Count by service | `group_by(.service) \| count` |
| Raw substring | `raw ~= "request" \| count` |
| All status codes | `.status >= 0 \| count` |
| No status matches | `.status == 599 \| count` |

## Limits and rotated logs

The limit workload asks for the first 100 errors and computes `stats(.n)` across 128 MiB of fixed-width, escaped logs. One record in 8,192 matches. The raw miss combines `exists(.n)` with a nonexistent verbatim marker. Each 256-file set has 32 KiB of uncompressed input per file, or 8 MiB total. The query checks all statistics over distinct row indices. The scan checks the ordered path, record count and scalar oracle for every file. Times include output to a pipe and, for scans here, the oracle itself.

| Workload | v0.2.0 ms | Candidate ms | Ratio |
| --- | ---: | ---: | ---: |
| Limit, plain | 48.370 | 16.781 | 2.88× |
| Limit, gzip | 49.141 | 32.281 | 1.52× |
| Limit, Zstandard | 43.888 | 20.522 | 2.14× |
| Raw miss, escaped data | 20.157 | 15.544 | 1.30× |
| 256 × plain, query | 41.706 | 16.639 | 2.51× |
| 256 × plain, scan | 20.853 | 20.487 | 1.02× |
| 256 × gzip, query | 63.264 | 19.737 | 3.21× |
| 256 × gzip, scan | 120.851 | 25.032 | 4.83× |
| 256 × Zstandard, query | 55.852 | 15.867 | 3.52× |
| 256 × Zstandard, scan | 111.268 | 20.354 | 5.47× |

The GPU rotation test processes 16 plain files of 256 KiB each with `--batch-mb 1`. The dense-pivot stress test deliberately fills a 256 MiB file with 1 KiB records whose message consists of repeated `s` bytes. The query searches for `.service == "auth" | count` and must return zero. This isolates the cost of confirming a very frequent first letter without a preceding quote. It is a synthetic worst case.

| Workload | v0.2.0 ms | Candidate ms | Ratio |
| --- | ---: | ---: | ---: |
| 16 × Metal scan | 57.072 | 57.303 | 1.00× |
| 16 × Metal query | 51.974 | 50.968 | 1.02× |
| 16 × WGSL scan | 46.651 | 45.896 | 1.02× |
| 16 × WGSL query | 45.867 | 45.928 | 1.00× |
| Dense pivot, NEON | 60.419 | 23.001 | 2.63× |
| Dense pivot, Metal | 109.378 | 78.562 | 1.39× |
| Dense pivot, WGSL | 104.846 | 96.287 | 1.09× |

Batch reuse makes the largest difference on compressed rotations. For the 16 small GPU files the medians differ by about 2% or less in either direction. In particular, the Metal scan and WGSL query medians rose slightly. The samples below retain those differences before rounding.

## Core scan control

Each process executes `scan --repeat 5 --verify-oracle --json` on the 1 GiB file. Each sample below is the median of those five in-process scans. After one warm-up pair we take the median of five such samples per executable. Every scan matched the scalar oracle. The timed region excludes command startup, the oracle and output.

| Backend | v0.2.0 ms | Candidate ms | Ratio | GB/s | GiB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| `simd-neon` | 7.995500 | 8.094208 | 0.99× | 132.656 | 123.545 |
| `metal` | 26.539416 | 24.481125 | 1.08× | 43.860 | 40.848 |
| `wgpu-metal` | 31.865792 | 31.422250 | 1.01× | 34.171 | 31.825 |
| `scalar` | 54.690917 | 55.719709 | 0.98× | 19.270 | 17.947 |

The NEON core scan median rose from 7.9955 to 8.0942 ms (about 1.2%). The parallel scalar scan moved from 54.691 to 55.720 ms (about 1.9%). In both cases the sample ranges overlap. The larger gains occur in query work and rotation handling. The fastest query backend can differ by hardware and workload, so automatic routing thresholds remain unchanged.

## Memory and correctness

`raw ~= ""` copies every input record to stdout. For each binary and backend, the probe compared the entire 1 GiB stream byte for byte while pausing the process at nine output positions. It paired each resident set size (RSS) with the input regions reported by `vmmap -pages`. The first two columns show the largest sampled values. Only clean input pages are subtracted. The last two columns are high-water marks from a second, uninterrupted run with stdout going to `/dev/null` and `/usr/bin/time -l`. All figures are MiB.

| Run | Dirty input | RSS less clean input | Peak RSS | Peak footprint |
| --- | ---: | ---: | ---: | ---: |
| NEON v0.2.0 | 0.00 | 17.48 | 1,041.67 | 15.34 |
| NEON candidate | 0.00 | 17.25 | 1,041.23 | 14.88 |
| Metal v0.2.0 | 1,015.53 | 1,040.72 | 1,049.05 | 1,099.61 |
| Metal candidate | 0.00 | 27.25 | 1,051.30 | 77.74 |

The macOS CLI selects the backend before mapping the already-open file. Native Metal now wraps a read-only shared mapping. With the private mapping used by v0.2.0, macOS reported dirty pages as the GPU accessed successive windows. With the shared mapping every sampled page stayed clean. Both processes had peak RSS close to the size of the file. The lower physical footprint reflects the difference in page accounting. The source file must remain stable until the mapping is dropped. The default library mapping, CPU paths and other platforms retain private mappings.

For the three-field NEON projection, median peak footprint over five separate runs went from **16.52 to 17.55 MiB**. The ordered writer keeps small per-tile results for reuse, drops projection allocations larger than 32 KiB after flushing, and limits projection batches to at most 2 MiB of tiles. One unusually long record or a high-cardinality group-by can still require additional memory.

A separate correctness check used `datagen --target-bytes 33554569 --seed 0x505249534D5F5031 --dirty-ratio 0.15`. This leaves 137 bytes after the final page. Scalar, NEON, native Metal, WGSL and forced GPU auto-selection (`--gpu-threshold-mb 0`) all matched the scan oracle. For each route, four queries ran with and without `--stats`. All 40 stdout streams matched v0.2.0 single-threaded scalar output byte for byte. These checks cover nested array projection, status aggregation, raw search and grouped counts. The input digest stayed unchanged.

## What changed

* CPU workers classify their own tiles. A trailing backslash triggers one shared carry calculation per window. A required integer comparison can reject a simple, definite miss before JSON parsing. Duplicate keys, ambiguous escapes and more complex numeric spellings take the exact path. Filters under `not` or `or` cannot supply the integer shortcut.
* Exact evaluation shares parsed field spans with projection. String and key equality decode escapes before comparison. This also fixes false matches between a literal backslash sequence and the character that sequence encodes.
* Plain CPU, native Metal and WGSL filters use preceding quotes to avoid unnecessary anchor confirmations. GPU queries without a limit can overlap the next full window with the current ordered CPU evaluation using two bitmap buffers. With overlap, `sieve_or_kernel_ms` counts only the exposed wait for full prefetched windows. Partial windows still use synchronous timing. It cannot be used as an independent GPU kernel clock.
* Small compressed files can finish in the first reusable buffer. Larger files use the second slot and background decoding. The CPU scan pool is reused across rotations. Limited reads remain progressive and honor the matched prefix before a later decoding error.

## Reproduce

Run from a checkout with both commits available. The shell example keeps the two builds and generated data in a fresh temporary directory. The performance table uses a real Apple GPU. Use only the engines available on another host. The memory probe requires macOS.

```sh
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export PRISM_LANG=en
for label in before after; do
  rev=v0.2.0
  if [ "$label" = after ]; then rev=28d7169923548ab367811414f80163335070e055; fi
  mkdir "$work/$label"
  git archive "$rev" | tar -xf - -C "$work/$label"
  (cd "$work/$label" && cargo build --locked --release -p prism-cli --bins)
done
before="$work/before/target/release/prism"
after="$work/after/target/release/prism"
cd "$work/after"
data="$work/events.ndjson"
python3 -B scripts/generate_query_bench.py "$data" --bytes 1073741824 \
  --seed 0x505249534D5F5031 > "$work/expected.json"
for e in simd metal vulkan scalar; do
  python3 -B scripts/bench_query_delta.py "$before" "$after" "$data" \
    "$work/expected.json" --rounds 5 --extended --scan --engine "$e"
done
python3 -B scripts/bench_limited_inputs.py "$before" "$after" \
  --rounds 5 --rotations 256 --dense-pivots --gpu metal --gpu vulkan
for bin in "$before" "$after"; do
  python3 -B scripts/profile_query_memory.py "$data" --binary "$bin" --engine simd
done
python3 -B scripts/profile_query_memory.py "$data" --binary "$before" --engine metal --include-dirty
python3 -B scripts/profile_query_memory.py "$data" --binary "$after" --engine metal
for i in 0 1 2 3 4 5; do
  if [ "$((i % 2))" = 0 ]; then set -- "$before" "$after"; else set -- "$after" "$before"; fi
  for bin do
    /usr/bin/time -l "$bin" query 'select(.id,.service,.latency_ms)' "$data" \
      --engine simd --threads 0 > /dev/null
  done
done
```

The projection memory loop discards pair zero. The baseline Metal probe opts in to counting dirty pages. By default the probe fails if it observes dirty input. The executable hashes identify the local builds. Build paths and toolchain versions may change them.

```text
2bea186a04bfdb46574b0057fd66ebb7b5853a4a1b8e2ce00bf89cec92cb6c71  prism v0.2.0
eb151b1da83a620c930c2d72596b6a15a99b6e358722c6da775be47abf53ba20  prism candidate
bce2e677c8ccbfd77c4cabd581ca8e51a0ca74a69e9494d1cf48ac8ff6a21413  input and both complete echoes per backend
c3ff4c321a5f95f398b000a309b1886b1239d57b5a78f7d4b920bb16722c64e3  projected output
```

## Individual measurements

The following tables give the measured pairs in round order, excluding warm-up. Times are in milliseconds. Scan rows show the five process medians described above.

<details>
<summary>NEON query and core scan samples</summary>

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| Rare event | 109.041250, 112.723042, 106.715667, 110.497750, 113.556750 | 76.570459, 76.499334, 75.645084, 76.404834, 76.573208 |
| Two numeric predicates | 217.104791, 214.691125, 206.580584, 209.591542, 212.067875 | 94.986541, 91.827792, 93.585416, 95.682792, 98.498458 |
| Auth errors | 147.751292, 149.882375, 147.045833, 147.668834, 150.321334 | 105.346291, 106.345667, 102.212667, 105.767958, 105.655750 |
| Latency statistics | 216.833792, 213.235166, 208.181666, 205.140042, 207.174500 | 97.945125, 97.511500, 91.397916, 91.957209, 95.004291 |
| Auth latency statistics | 141.062000, 148.135125, 141.271209, 139.271833, 139.814917 | 89.489333, 97.207666, 85.992667, 86.639959, 87.247792 |
| Three-field projection | 737.267250, 716.178041, 755.952917, 748.181292, 714.182750 | 290.396250, 304.486333, 301.776958, 297.244000, 293.919250 |
| Count by service | 222.499875, 205.531291, 208.574417, 206.475500, 204.331375 | 166.735167, 162.786709, 170.658083, 166.125875, 165.018875 |
| Raw substring | 219.227458, 210.289375, 218.353208, 210.856625, 221.720458 | 77.597625, 75.824083, 93.689208, 74.697042, 80.582750 |
| All status codes | 219.250917, 198.954917, 200.092625, 199.108000, 213.337209 | 163.854084, 153.931958, 160.672500, 155.757666, 158.721458 |
| No status matches | 219.501041, 199.110750, 199.307375, 202.953750, 221.264083 | 87.604917, 81.345667, 82.251250, 84.057209, 92.205792 |
| Core scan | 8.337417, 7.995500, 8.218750, 7.916333, 7.931375 | 8.030250, 8.602416, 7.970208, 8.371334, 8.094208 |

</details>

<details>
<summary>Metal query and core scan samples</summary>

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| Rare event | 307.349000, 303.619917, 289.050125, 293.272708, 298.216292 | 184.739875, 187.534333, 182.805500, 183.573166, 171.890833 |
| Two numeric predicates | 444.474375, 441.096958, 420.390375, 432.168083, 435.005583 | 211.610458, 200.345000, 206.185166, 212.899792, 205.257375 |
| Auth errors | 369.580917, 349.685667, 372.476708, 367.174167, 367.048250 | 217.369667, 201.965625, 231.904833, 211.611541, 221.006333 |
| Latency statistics | 422.898666, 427.876875, 414.964959, 415.069000, 421.166292 | 176.083375, 179.781584, 182.286667, 189.265792, 181.657750 |
| Auth latency statistics | 381.235125, 381.923916, 343.828292, 334.388459, 346.325125 | 227.687083, 197.336250, 202.045500, 187.594250, 190.957542 |
| Three-field projection | 959.432583, 948.634000, 939.004083, 965.744083, 953.183416 | 370.043375, 356.271458, 364.429041, 358.479750, 353.347542 |
| Count by service | 403.836291, 403.984291, 387.431833, 388.691875, 387.745792 | 218.826792, 217.515208, 259.594209, 221.082375, 218.829333 |
| Raw substring | 429.615709, 409.334375, 434.694541, 419.723542, 415.521584 | 178.147166, 177.908208, 179.023750, 181.531958, 182.605208 |
| All status codes | 392.802625, 422.673416, 409.849792, 402.426500, 418.743541 | 226.923417, 222.276833, 221.557083, 218.623625, 218.889167 |
| No status matches | 391.502333, 414.879250, 408.363833, 401.506625, 410.230750 | 180.991459, 186.638334, 181.616416, 174.586750, 188.481333 |
| Core scan | 25.374792, 26.539416, 31.488333, 24.994166, 29.601333 | 24.251625, 24.864500, 24.002709, 24.481125, 25.079916 |

</details>

<details>
<summary>WGSL query and core scan samples</summary>

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| Rare event | 384.524375, 357.097792, 355.908125, 355.843750, 357.795458 | 330.721708, 324.531042, 315.577250, 311.255792, 310.124792 |
| Two numeric predicates | 585.035875, 610.418042, 624.376709, 581.461791, 635.311250 | 393.887459, 438.591750, 413.534000, 312.749125, 323.942500 |
| Auth errors | 457.394417, 438.378375, 518.093917, 627.790042, 410.176833 | 339.452833, 305.685792, 452.784708, 337.424250, 492.499208 |
| Latency statistics | 454.182042, 452.588125, 436.656458, 457.282834, 459.092167 | 318.349709, 293.491750, 310.889667, 301.174708, 300.789500 |
| Auth latency statistics | 393.042500, 428.427041, 553.670708, 591.879583, 488.049125 | 314.673500, 329.850084, 326.050792, 487.129583, 359.086417 |
| Three-field projection | 999.754375, 950.067875, 973.890417, 946.166417, 974.978042 | 344.988208, 341.028666, 331.304292, 333.448542, 333.430000 |
| Count by service | 453.734833, 445.617875, 433.234500, 437.107083, 450.085083 | 318.464667, 291.951833, 300.180542, 298.898375, 294.676917 |
| Raw substring | 451.892917, 463.949333, 445.896083, 461.329583, 462.732250 | 296.722709, 299.215416, 294.388875, 298.634750, 296.703250 |
| All status codes | 435.700458, 437.935750, 437.534959, 454.813125, 446.160709 | 420.532125, 432.546917, 353.633291, 444.829125, 407.662250 |
| No status matches | 448.825834, 444.155666, 448.035208, 447.207000, 436.210500 | 309.471500, 314.109083, 307.569916, 317.019834, 300.911167 |
| Core scan | 31.968334, 31.461709, 31.543791, 31.865792, 33.435541 | 43.858625, 30.946625, 31.398083, 31.801541, 31.422250 |

</details>

<details>
<summary>Scalar query and core scan samples</summary>

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| Rare event | 230.608250, 236.824000, 230.464167, 241.003833, 213.386041 | 192.477875, 199.197541, 197.978875, 204.823542, 188.214542 |
| Two numeric predicates | 250.717083, 260.841375, 262.247000, 276.674709, 242.904459 | 138.888708, 135.252000, 139.816625, 143.282917, 128.455708 |
| Auth errors | 192.877000, 188.717166, 197.977250, 198.804792, 177.893958 | 146.551416, 156.450416, 170.552959, 152.397459, 135.273083 |
| Latency statistics | 275.164042, 258.460084, 256.728291, 282.310417, 242.714209 | 138.012542, 133.488584, 137.762250, 146.581250, 131.731458 |
| Auth latency statistics | 186.061709, 179.595583, 193.051166, 196.982667, 174.851958 | 129.250709, 131.456667, 133.658542, 134.935750, 126.980250 |
| Three-field projection | 770.674959, 790.745500, 801.702333, 775.150250, 731.422166 | 357.825083, 348.593500, 344.829125, 362.729333, 331.855042 |
| Count by service | 254.933292, 246.299000, 257.057791, 239.793625, 253.253458 | 213.900125, 210.769000, 226.147667, 200.985375, 205.421375 |
| Raw substring | 265.207708, 279.099583, 272.319000, 246.533042, 245.251417 | 118.013458, 127.572042, 118.249083, 112.514750, 104.654458 |
| All status codes | 243.797708, 259.436375, 259.014750, 229.514625, 247.533583 | 204.311041, 208.602584, 206.247375, 196.755833, 198.096667 |
| No status matches | 247.019667, 261.955084, 244.488167, 234.518750, 236.624500 | 121.483666, 124.266791, 119.985917, 116.837375, 112.234209 |
| Core scan | 53.585292, 54.978333, 60.281875, 54.690917, 54.030000 | 53.062125, 56.178625, 54.462750, 56.795667, 55.719709 |

</details>

<details>
<summary>Limit, multi-file and dense-pivot samples</summary>

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| Limit, plain | 48.370125, 47.129208, 51.490042, 48.521833, 47.713875 | 16.247709, 17.277833, 17.548958, 16.779417, 16.781084 |
| Limit, gzip | 50.326333, 46.804083, 49.141084, 48.046875, 53.974959 | 31.650333, 32.250542, 32.281250, 32.715166, 33.395417 |
| Limit, Zstandard | 43.458833, 43.887708, 45.535292, 42.587667, 45.906709 | 21.258084, 20.081000, 20.719083, 19.980250, 20.521709 |
| Raw miss, escaped data | 20.157417, 21.406750, 19.789583, 21.489375, 19.012833 | 15.776834, 14.657333, 15.544167, 16.531708, 14.607125 |
| 256 × plain, query | 38.531209, 39.194375, 42.001209, 44.215625, 41.705750 | 15.606459, 16.639042, 16.522041, 17.333584, 17.011000 |
| 256 × plain, scan | 20.936875, 20.677375, 21.374959, 20.671667, 20.853209 | 20.642125, 20.487000, 20.560167, 20.349167, 20.060208 |
| 256 × gzip, query | 61.863250, 66.171291, 73.562542, 63.263584, 60.407042 | 18.186167, 20.631334, 27.089833, 17.153792, 19.737333 |
| 256 × gzip, scan | 124.767833, 148.637875, 120.850792, 115.385458, 114.839667 | 25.275625, 26.217334, 25.031750, 22.167625, 21.886416 |
| 256 × Zstandard, query | 55.851875, 56.257459, 54.897792, 53.914500, 55.874000 | 15.607917, 15.867292, 15.829125, 16.769167, 16.012375 |
| 256 × Zstandard, scan | 111.267583, 110.575542, 115.272000, 114.303292, 110.593250 | 20.645542, 22.290209, 20.242583, 20.354417, 20.034542 |
| 16 × Metal scan | 60.227083, 57.072292, 56.516500, 57.737166, 53.649375 | 57.302750, 58.145958, 59.505583, 52.651917, 51.439625 |
| 16 × Metal query | 50.558916, 49.771167, 51.974083, 53.367708, 52.637167 | 50.967583, 50.061125, 48.776792, 59.331500, 56.269625 |
| 16 × WGSL scan | 46.805292, 46.681125, 45.716041, 46.061375, 46.651500 | 46.754666, 46.609917, 45.858375, 45.896125, 45.683375 |
| 16 × WGSL query | 45.841833, 45.868208, 45.729375, 45.866791, 46.535292 | 46.333500, 45.583709, 46.553625, 45.927916, 45.874708 |
| Dense pivot, NEON | 60.419167, 62.046750, 59.023666, 60.148250, 84.557500 | 23.135292, 23.001167, 21.815041, 22.535709, 25.995167 |
| Dense pivot, Metal | 109.086958, 109.378459, 107.874041, 145.734333, 111.458459 | 81.026917, 76.556917, 73.217667, 78.561917, 80.670333 |
| Dense pivot, WGSL | 121.687875, 102.434416, 109.922542, 103.432167, 104.846000 | 96.536834, 93.755916, 99.026542, 94.716375, 96.286875 |

</details>

<details>
<summary>Memory samples</summary>

Input dirty-page counts at each stdout position from the full echo. Each page is 16 KiB.

| Output bytes compared | NEON v0.2.0 | NEON candidate | Metal v0.2.0 | Metal candidate |
| --- | ---: | ---: | ---: | ---: |
| 1 | 0 | 0 | 512 | 0 |
| 134217728 | 0 | 0 | 8702 | 0 |
| 268435456 | 0 | 0 | 16890 | 0 |
| 402653184 | 0 | 0 | 25079 | 0 |
| 536870912 | 0 | 0 | 33265 | 0 |
| 671088640 | 0 | 0 | 41454 | 0 |
| 805306368 | 0 | 0 | 49641 | 0 |
| 939524096 | 0 | 0 | 57828 | 0 |
| 1056964608 | 0 | 0 | 64994 | 0 |

Individual peak footprints for ordered projection, in bytes.

| Workload | v0.2.0 | Candidate |
| --- | ---: | ---: |
| NEON projection | 17056920, 17319064, 17466520, 17171608, 17335448 | 18515216, 18482544, 18351376, 18400408, 18269480 |

</details>
