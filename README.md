# prism-scan

**[简体中文](README.zh-CN.md) · [All 41 languages](docs/i18n/README.md)**

Scan NDJSON logs, return the original matching records in file order, or aggregate selected fields. `prism` reads rotated files, gzip and Zstandard streams, and standard input. Its scanner tracks quotes and escapes across chunk boundaries, including raw newlines inside quoted strings.

## Install

From a source checkout, use Rust 1.80 or newer and a native C toolchain for the bundled Zstandard decoder.

```sh
cargo install --locked --path crates/prism-cli
prism --help
```

v0.2.0 includes `prism` and the compatible `prism-cli` command. Download the native archive for Apple Silicon macOS, x86-64 or ARM64 Linux, or x86-64 Windows. Verify it against `SHA256SUMS` before extracting. [v0.2.0 downloads and checksums](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0) · [Release notes in 41 languages](docs/i18n/release-v0.2.0.md)

## Prism, jq and ripgrep on 1 GiB of logs

These **v0.1.0** medians include process startup, scanning, evaluation and writing output. Measurements used an Apple M5 Pro with 48 GiB unified memory and 16 KiB pages, three runs per tool, and 11,335,727 valid NDJSON records.

| Workload | Prism auto | jq | ripgrep |
| --- | ---: | ---: | ---: |
| Write auth-service records with status ≥ 500 | **285.021 ms** | 13,376.513 ms | 204.173 ms for the status regex alone |
| Aggregate latency for all records with status ≥ 500 | **266.453 ms** | 21,772.647 ms | — |

Prism and jq wrote the same 426,259 records in the same order in the first test, and computed the same statistics for 1,700,751 records in the second. Their median time ratios were **46.93×** and **81.71×**. The regex matched 1,700,751 rows across all services. The separately measured **138.55 GB/s** figure covers the P2 NEON scan kernel. [Commands, hashes and raw measurements](docs/bench-v0.1.0.md) · [P2 scan methodology](docs/bench-p2.md)

In a separate five-pair comparison on the same 1 GiB fixture, the query implementation measured during v0.2.0 development reduced the ordered auth filter from **264.220 to 143.220 ms** (1.84×) and the combined auth filter and latency aggregation from **259.657 to 136.884 ms** (1.90×). [Before-and-after measurements](docs/bench-query-metal.md)

The [post-v0.2.0 query benchmarks](docs/bench-query-pipeline.md) compare this branch with the released v0.2.0 on the same M5 Pro. Across five pairs of fresh processes, the 1 GiB NEON latency aggregation fell from **208.182 to 95.004 ms**. Ordered three-field projection fell from **737.267 to 297.244 ms**. The report includes all four query backends, compressed rotations, raw timings and memory profiles for full output and projection.

## Search rotated logs

```sh
# Process each argument in order. A quoted pattern expands in sorted order.
prism query '.status >= 500 and .service == "auth"' 'logs/*.ndjson*' --limit 5

# Return a JSON object with the service and the first error code.
prism query 'exists(.errors[0].code) | select(.service, .errors[0].code)' events.ndjson

# Aggregate across files or use - for stdin.
prism query '.status >= 500 | group_by(.service) | count' yesterday.gz today.zst
prism query '.status >= 500 | stats(.latency_ms)' - --stats < today.ndjson

# Generate a fixture and compare the scanner against an independent scalar implementation.
prism datagen --output sample.ndjson --target-bytes 64MiB --dirty-ratio 0.15
prism scan sample.ndjson --verify-oracle --repeat 5 --json
```

* `--limit N` stops after N matching input records across all sources. In an aggregate it limits the population before counting or computing statistics. With `--limit 0`, the query returns the empty result for its output mode immediately after setup. Input paths and globs can be missing, and stdin can remain open.
* `select(.a, .b)` (also `project`) emits one object per match. Names come from the last path component. Missing fields produce `null`; duplicate output names are rejected. Array indices are zero-based.
* `group_by(.field) | count` emits one JSON object with `key` and `count` per group in deterministic order. Scalar keys retain their JSON type. Missing, null and container keys share the null group. Grouping requires memory proportional to the number and size of distinct keys.
* `stats(.field)` reports the number of matches, numeric count, sum, min, max and mean. The sum uses Neumaier compensation when adding records and combining parallel results.
* Plain-file scans use a read-only mapping. Keep the file’s contents and length stable while mapped. Streams use CPU workers. Limited queries on regular gzip or Zstandard files overlap decoding with evaluation; pipes use short reads so a match can return while the writer is still open. GPU devices and pipelines are shared across eligible files in one command. Multiple-file `scan --json` emits a report per input. Query output can be piped directly; `--stats` writes diagnostics to stderr. `--lang` selects the help and diagnostic language.

Rust callers constructing an AST directly use `Segment::Key` and `Segment::Index` for each `FieldPath` component. Callers that parse query text can keep using `prism_query::parse`.

## How the engines fit together

| Stage | Implementation |
| --- | --- |
| Map or stream | Page-aligned file chunks and ordered reduction; buffered decoding for gzip, Zstandard and stdin. |
| Classify bytes | Scalar reference or 64-byte NEON / AVX2 masks. Native Metal reads unified memory without copying the input. WGSL uses two 32-bit words and two staging buffers for Vulkan devices. |
| Filter and evaluate | Tile anchors discard impossible regions. A mandatory raw-byte literal can reject any row. Decoded string literals account for JSON escape spellings. A shared traversal validates candidate documents and locates nested fields used by predicates and aggregates. |
| Emit | Bounded windows preserve row order. Query syntax includes `and`, `or`, `not`, `exists`, `~=` and raw-byte matching; diagnostic output has its own channel. |

For regular files, `auto` starts trying hardware GPUs at 64 MiB. On Apple Silicon with at least four available and requested CPU workers (including the default automatic pool), it prefers SIMD through 4 GiB. This heuristic uses the range measured on the M5 Pro. Other models can override it with `--gpu-threshold-mb`; zero always tries a hardware GPU. On Linux and Windows, `auto` falls back to SIMD when only a software Vulkan adapter is available. An explicit `--engine vulkan` also supports Mesa Lavapipe and the wgpu Metal adapter on macOS. [Routing measurements](docs/bench-p3.md)

## Performance history and reproduction

| Phase | 1 GiB workload on the Apple M5 Pro | Median ms | GB/s | GiB/s |
| --- | --- | ---: | ---: | ---: |
| [P1](docs/bench-p1.md) | Single-thread scalar scan, kernel | 834.744 | 1.2863 | 1.1980 |
| [P2](docs/bench-p2.md) | 18-thread NEON scan, kernel | 7.750 | 138.5526 | 129.0371 |
| [P3](docs/bench-p3.md) | Zero-copy Metal scan, kernel | 17.326 | 61.9733 | 57.7171 |
| [P4](docs/bench-p4.md) | Rare-event query with ordered output, whole process | 145.959 | 7.3565 | 6.8512 |
| [v0.1.0](docs/bench-v0.1.0.md) | WGSL scan via wgpu-Metal, kernel | 30.701 | 34.9743 | 32.5724 |
| [v0.1.0](docs/bench-v0.1.0.md) | Structured auth filter with ordered output, whole process | 285.021 | 3.7672 | 3.5085 |

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --release
./scripts/bench_competitors.sh --runs 3 --wgpu
```

The competitor suite verifies individual results, records independent wall times, and removes its two temporary 1 GiB datasets. CI builds and exercises both commands on Apple Silicon macOS, x86-64 and ARM64 Linux, and x86-64 Windows. Tagged builds publish the tested archives and their checksums. [CI](.github/workflows/ci.yml) · [Release workflow](.github/workflows/release.yml) · [MIT license](LICENSE)
