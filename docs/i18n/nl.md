# prism-scan · Nederlands

[Alle talen](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtert NDJSON en berekent aggregaten met behoud van de oorspronkelijke volgorde. De scanner houdt aanhalingstekens over blokgrenzen heen bij, ook bij regeleinden in een tekenreeks.

## Installatie

Download het archief voor macOS op Apple Silicon of voor x86_64 Linux en controleer de hash met SHA256SUMS. Voor compilatie vanuit de broncode zijn Rust 1.80 of hoger en een linker nodig.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Controlesommen](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang nl --help
```

## Scannen en zoeken

De opdrachten hieronder genereren geldige NDJSON, vergelijken de scanner met een onafhankelijke scalaire implementatie en berekenen statistieken over de latentie van records met status ≥ 500. De optie --stats schrijft diagnostische gegevens naar stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang nl scan "$input" --verify-oracle --stats
prism-cli --lang nl query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Prestaties

De metingen zijn uitgevoerd op 1 GiB aan gegevens op een Apple M5 Pro met 48 GiB centraal geheugen en geheugenpagina’s van 16 KiB. De tijd voor de scankern en de totale procestijd meten verschillende bewerkingen. Bij de gestructureerde filter gaven jq en Prism dezelfde 426.259 records in dezelfde volgorde terug.

| 1 GiB | CLI | Prestaties |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Scankern |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Scankern |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Scankern |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Volledig proces |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Scankern |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Volledig proces |

[Volledig benchmarkrapport](../bench-v0.1.0.md)

## Versie-informatie

Versie 0.1.0 voegt een dubbel gebufferde WGSL-backend toe voor Vulkan op Linux en Windows. Apple Silicon ondersteunt native zero-copy Metal. Als alleen een softwareadapter beschikbaar is, kiest de automatische modus CPU-SIMD. Scannen en zoeken werken met bestanden en standaardinvoer.

[Versie-informatie · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
