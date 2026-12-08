# v0.1.0 · external tool benchmarks

Measured 2026-12-09T01:19:34+08:00. Apple M5 Pro, 48.0 GiB RAM, macOS 27.3, arm64, page 16384 B.
Release binary built with rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew). wc: /usr/bin/wc (OS tool); rg: ripgrep 16.0.0; jq: jq-1.8.2.

Valid NDJSON input: 1,073,741,824 bytes, 11,335,727 rows, seed 0x505249534d5f5031. The generator independently tallies the expected outputs. Each row contains service, status and latency_ms. Each sample starts a fresh process and writes stdout to the same temporary filesystem. Samples include startup, input, processing and output through process exit, with natural OS caching. All tools read the same file in the listed order each round. Verification runs outside the timer.

| Workload / tool | Checked count | Wall times in run order (ms) | Median (ms) | GB/s | GiB/s |
| --- | ---: | --- | ---: | ---: | ---: |
| W1 / wc | 11,335,727 | 785.511 / 641.152 / 623.736 | 641.152 | 1.6747 | 1.5597 |
| W1 / prism auto | 11,335,727 | 440.465 / 131.018 / 138.819 | 138.819 | 7.7348 | 7.2036 |
| W1 / prism WGSL | 11,335,727 | 93.478 / 87.762 / 93.351 | 93.351 | 11.5022 | 10.7123 |
| W2 / jq | 426,259 | 13474.712 / 13369.909 / 13517.368 | 13474.712 | 0.0797 | 0.0742 |
| W2 / rg | 1,700,751 | 206.169 / 223.607 / 217.870 | 217.870 | 4.9283 | 4.5899 |
| W2 / prism auto | 426,259 | 465.889 / 476.461 / 471.422 | 471.422 | 2.2777 | 2.1212 |
| W3 / jq | 1,700,751 | 21462.407 / 21706.575 / 21604.581 | 21604.581 | 0.0497 | 0.0463 |
| W3 / prism auto | 1,700,751 | 429.579 / 434.272 / 444.208 | 434.272 | 2.4725 | 2.3027 |

W1 counts physical newlines with wc. Prism indexes quotes and structural bytes and counts logical records. Both counts agree on this valid one-record-per-line input. Selected scan backends: W1 / prism auto = metal, W1 / prism WGSL = wgpu-metal.

W2 writes the 426,259 auth rows with status ≥ 500. The regular expression matches 1,700,751 rows across all services and serves as a coarse baseline. Structured output SHA-256 after trimming trailing record whitespace: 043aa7b97e5d0b8dc600e84bfda6d507c64574e49e512029498ee01da83177d6.

W3 checks every aggregate field against the generator: matched_records = numeric_count = 1,700,751, sum = 888,364,979, min = 51, max = 994. Mean is checked against sum / numeric_count, and is null for empty results.

W2: jq median / prism auto median = 28.58×.

W3: jq median / prism auto median = 49.75×.

## Explicit WGSL scan

Separate from the process comparisons above, this run scans one mapping five times with a 32 MiB batch limit and verifies all seven lexical results against the scalar oracle. Kernel scan times in execution order (ms): 76.714417 / 40.395917 / 37.523875 / 36.603209 / 43.791875. Median 40.395917 ms, 26.5805 GB/s, 24.7550 GiB/s.

Diagnostics captured from stderr:

~~~text
prism stats
input_source=mmap page_size=16384 input_bytes=1073741824 physical_chunks=64 tail_residue_bytes=0
backend=wgpu-metal selection_reason=explicit wgpu/WGSL request batch_mb=32 repeat=5
adapter=Apple M5 Pro adapter_backend=metal adapter_is_software=false
mmap_ms=5.118458 sieve_or_kernel_ms=234.527749 eval_reduce_ms=0.501544 io_write_ms=0.019042 total_ms=1288.135667
input_records=11335727 matched_records=N/A
GB/s=22.842723354 GiB/s=21.273943925 M_records/s=241.155620546 rate_scope=kernel_plus_eval_reduce
~~~

## Reproduce

~~~sh
./scripts/bench_competitors.sh --bytes 1073741824 --runs 3 --wgpu
~~~

Timed commands (INPUT is the generated file):

~~~sh
wc -l INPUT
prism-cli scan INPUT --json
prism-cli scan INPUT --engine vulkan --json
jq -c 'select(.status >= 500 and .service == "auth")' INPUT
rg --no-config --color never --no-filename --no-line-number '"status":50[0-9]' INPUT
prism-cli query '.status >= 500 and .service == "auth"' INPUT
jq -n 'reduce inputs as $r
  ({matched_records:0, numeric_count:0, sum:0, min:null, max:null};
   if $r.status >= 500 then
     .matched_records += 1 | .numeric_count += 1 | .sum += $r.latency_ms |
     (if .min == null or $r.latency_ms < .min then .min = $r.latency_ms else . end) |
     (if $r.latency_ms > .max then .max = $r.latency_ms else . end)
   else . end)
  | .mean = (if .numeric_count > 0 then .sum / .numeric_count else null end)' INPUT
prism-cli query '.status >= 500 | stats(.latency_ms)' INPUT
~~~
