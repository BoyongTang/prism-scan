# prism-scan · Dansk

[Alle sprog](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtrerer NDJSON og beregner aggregater uden at ændre posternes rækkefølge. Scanneren følger tekststrenge på tværs af blokke, så et linjeskift i en streng ikke deler posten.

## Installation

Hent arkivet til macOS på Apple Silicon eller Linux på x86_64, og kontrollér det med SHA256SUMS. Bygning fra kildekoden kræver Rust 1.80 eller nyere og en linker.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Kontrolsummer](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang da --help
```

## Scanning og forespørgsler

Kommandoerne nedenfor genererer gyldig NDJSON, kontrollerer scanningen mod en uafhængig skalarreference og beregner statistik over svartider for poster med status ≥ 500. Flaget --stats skriver diagnostik til stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang da scan "$input" --verify-oracle --stats
prism-cli --lang da query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Ydelse

Tabellen viser målinger på 1 GiB data på en Apple M5 Pro med 48 GiB samlet hukommelse og sider på 16 KiB. Tiden for scanningskernen og tiden for hele processen omfatter forskellige dele af arbejdet. I den strukturerede filtrering skrev jq og Prism de samme 426.259 poster i samme rækkefølge.

| 1 GiB | CLI | Ydelse |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Scanningskerne |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Scanningskerne |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Scanningskerne |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Hele processen |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Scanningskerne |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Hele processen |

[Fuld målerapport](../bench-v0.1.0.md)

## Udgivelsesnoter

Version 0.1.0 tilføjer en dobbeltbufferet WGSL-motor til Vulkan på Linux og Windows. Apple Silicon kan bruge den indbyggede Metal-motor uden kopiering. Hvis der kun findes en softwareadapter, vælger automatisk tilstand CPU-SIMD. Både scanning og forespørgsler kan læse fra filer eller standardinput.

[Udgivelsesnoter · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
