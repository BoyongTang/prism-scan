# prism-scan · Norsk nynorsk

[Alle språk](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrerer NDJSON og reknar ut statistikk medan postane held på rekkjefølgja frå inndata. Skannaren følgjer tekststrengar over blokkgrenser, slik at eit linjeskift i ein streng ikkje deler posten.

## Installasjon

Vel arkivet som passar til operativsystemet og prosessoren din. Samanlikn SHA-256-summen med verdien i `SHA256SUMS` før du pakkar ut arkivet. For å byggje frå kjeldekoden treng du Rust 1.80 eller nyare og C-byggjeverktøy for plattforma di.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrollsummar](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang nn --help
```

## Skanning og spørjingar

Kommandoane nedanfor lagar gyldig NDJSON, samanliknar skanninga med ei uavhengig skalar referanseutgåve og reknar ut statistikk for svartida til postar med status ≥ 500. --stats skriv diagnostikk til stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang nn scan "$input" --verify-oracle --stats
prism --lang nn query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang nn query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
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

[Om utgåva · v0.2.0](release-v0.2.0.md) · [Om utgåva · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
