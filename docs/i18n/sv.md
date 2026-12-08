# prism-scan · Svenska

[Alla språk](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtrerar NDJSON-poster och beräknar aggregat i indatafilens ordning. Skannern följer citerade strängar över blockgränser så att radbrytningar i en sträng inte delar upp posten.

## Installation

Hämta arkivet för macOS på Apple Silicon eller Linux på x86_64 och kontrollera det med SHA256SUMS. För att bygga från källkod behövs Rust 1.80 eller senare och en länkare.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Kontrollsummor](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang sv --help
```

## Skanning och frågor

Kommandona nedan genererar giltig NDJSON, jämför skanningen med en oberoende skalär referens och sammanställer svarstider för poster med status ≥ 500. Flaggan --stats skickar diagnostik till stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang sv scan "$input" --verify-oracle --stats
prism-cli --lang sv query '.status >= 500 | stats(.latency_ms)' - < "$input"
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

[Versionsinformation · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
