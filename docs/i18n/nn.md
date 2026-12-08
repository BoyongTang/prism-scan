# prism-scan · Norsk nynorsk

[Alle språk](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtrerer NDJSON og reknar ut statistikk medan postane held på rekkjefølgja frå inndata. Skannaren følgjer tekststrengar over blokkgrenser, slik at eit linjeskift i ein streng ikkje deler posten.

## Installasjon

Last ned arkivet for macOS på Apple Silicon eller Linux på x86_64, og kontroller det med SHA256SUMS. For å byggje frå kjeldekoden treng du Rust 1.80 eller nyare og ein lenkjar.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Kontrollsummar](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang nn --help
```

## Skanning og spørjingar

Kommandoane nedanfor lagar gyldig NDJSON, samanliknar skanninga med ei uavhengig skalar referanseutgåve og reknar ut statistikk for svartida til postar med status ≥ 500. --stats skriv diagnostikk til stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang nn scan "$input" --verify-oracle --stats
prism-cli --lang nn query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Yting

Tabellen viser målingar med 1 GiB data på ein Apple M5 Pro med 48 GiB sams minne og minnesider på 16 KiB. Tida for skannekjernen og tida for heile prosessen dekkjer ulike delar av arbeidet. Ved strukturert filtrering skreiv jq og Prism ut dei same 426 259 postane i same rekkjefølgje.

| 1 GiB | CLI | Yting |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skannekjerne |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skannekjerne |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skannekjerne |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Heile prosessen |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skannekjerne |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Heile prosessen |

[Full målerapport](../bench-v0.1.0.md)

## Om utgåva

Versjon 0.1.0 legg til ein dobbeltbufra WGSL-motor for Vulkan på Linux og Windows. Apple Silicon kan nytte innebygd Metal utan kopiering. Dersom berre ein programvarebasert grafikkadapter er tilgjengeleg, vel automatisk modus SIMD på CPU-en. Både skanning og spørjingar kan lese frå filer eller standard innstraum.

[Om utgåva · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
