# prism-scan · Svenska

[Alla språk](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrerar NDJSON-poster och beräknar aggregat i indatafilens ordning. Skannern följer citerade strängar över blockgränser så att radbrytningar i en sträng inte delar upp posten.

## Installation

Välj arkivet för ditt operativsystem och din processorarkitektur. Jämför SHA-256-kontrollsumman med värdet i `SHA256SUMS` innan du packar upp arkivet. För att bygga från källkoden behöver du Rust 1.80 eller senare och C-byggverktyg för din plattform.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrollsummor](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang sv --help
```

## Skanning och frågor

Kommandona nedan genererar giltig NDJSON, jämför skanningen med en oberoende skalär referens och sammanställer svarstider för poster med status ≥ 500. Flaggan --stats skickar diagnostik till stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang sv scan "$input" --verify-oracle --stats
prism --lang sv query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang sv query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Prestanda

Tabellen gäller 1 GiB data på en Apple M5 Pro med 48 GiB enhetligt minne och sidstorleken 16 KiB. Tiden i skanningskärnan och tiden för hela processen avser olika delar av arbetet. För det strukturerade filtret skrev jq och Prism ut samma 426 259 poster i samma ordning.

| 1 GiB | CLI | Prestanda |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skanningskärna |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skanningskärna |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skanningskärna |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Hela processen |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skanningskärna |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Hela processen |

[Fullständig prestandarapport](../bench-v0.1.0.md)

## Versionsinformation

Version 0.1.0 tillför en dubbelbuffrad WGSL-motor för Vulkan på Linux och Windows. Apple Silicon kan använda inbyggd Metal utan kopiering. I automatiskt läge väljs CPU-SIMD om bara ett programvarubaserat grafikkort är tillgängligt. Både skanning och frågor kan läsa filer eller standardindata.

[Versionsinformation · v0.2.0](release-v0.2.0.md) · [Versionsinformation · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
