# prism-scan · Norsk bokmål

[Alle språk](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrerer NDJSON og beregner statistikk uten å endre rekkefølgen på postene. Skanneren følger tekststrenger over blokkgrenser, slik at linjeskift i en streng ikke deler posten.

## Installasjon

Velg arkivet for operativsystemet og prosessorarkitekturen din. Sammenlign SHA-256-summen med verdien i `SHA256SUMS` før du pakker det ut. Bygging fra kildekode krever Rust 1.80 eller nyere og C-byggeverktøy for plattformen din.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrollsummer](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang nb --help
```

## Skanning og spørringer

Kommandoene nedenfor genererer gyldig NDJSON, sammenligner skanningen med en uavhengig skalar referanse og beregner statistikk for svartiden til poster med status ≥ 500. --stats skriver diagnostikk til stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang nb scan "$input" --verify-oracle --stats
prism --lang nb query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang nb query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Ytelse

Tabellen viser målinger med 1 GiB data på en Apple M5 Pro med 48 GiB felles minne og 16 KiB minnesider. Tiden for skannekjernen og tiden for hele prosessen dekker ulike deler av arbeidet. Ved strukturert filtrering skrev jq og Prism ut de samme 426 259 postene i samme rekkefølge.

| 1 GiB | CLI | Ytelse |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skannekjerne |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skannekjerne |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skannekjerne |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Hele prosessen |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skannekjerne |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Hele prosessen |

[Full målerapport](../bench-v0.1.0.md)

## Versjonsmerknader

Versjon 0.1.0 innfører en dobbeltbufret WGSL-motor for Vulkan på Linux og Windows. Apple Silicon kan bruke innebygd Metal uten kopiering. Med bare et programvarebasert grafikkort velger automatisk modus SIMD på CPU-en. Både skanning og spørringer kan lese fra filer eller standard inndata.

[Versjonsmerknader · v0.2.0](release-v0.2.0.md) · [Versjonsmerknader · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
