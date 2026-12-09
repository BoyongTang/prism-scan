# prism-scan · English

[All languages](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filters newline-delimited JSON (NDJSON) and computes aggregates while preserving input order. Its scanner tracks quoted strings across chunks, so a newline inside a string does not start a new record.

## Installation

Choose the archive for your operating system and processor. Before extracting it, compare its SHA-256 digest with the entry in `SHA256SUMS`. Building from source requires Rust 1.80 or later and a native C toolchain.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Checksums](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang en --help
```

## Scan and query

The commands below generate valid NDJSON, verify the scanner against its independent scalar reference, and summarize latency for records with status ≥ 500. Diagnostic output from --stats goes to stderr, leaving stdout available for pipes.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang en scan "$input" --verify-oracle --stats
prism --lang en query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang en query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Benchmark results

The table uses a 1 GiB input on an Apple M5 Pro with 48 GiB of unified memory and 16 KiB pages. Scan-core times and whole-process times cover different work. In the structured filter benchmark, jq and Prism emitted the same 426,259 records in the same order.

| 1 GiB | CLI | Benchmark results |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Scan kernel |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Scan kernel |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Scan kernel |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Whole process |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Scan kernel |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Whole process |

[Full benchmark report](../bench-v0.1.0.md)

## Release notes

v0.1.0 adds a double-buffered WGSL compute backend for Vulkan on Linux and Windows. Apple Silicon can use native zero-copy Metal or the same WGSL shader through wgpu-Metal. Auto falls back to CPU SIMD when only a software adapter is available. Scan and query accept mapped files and stdin.

[Release notes · v0.2.0](release-v0.2.0.md) · [Release notes · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
