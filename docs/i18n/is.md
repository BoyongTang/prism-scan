# prism-scan · Íslenska

[Öll tungumál](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan síar NDJSON-færslur og reiknar samantektir án þess að breyta röð færslanna. Skanninn fylgir gæsalöppum yfir skil milli blokka svo að línuskil innan strengs kljúfi ekki færsluna.

## Uppsetning

Veldu pakkann sem hentar stýrikerfinu og örgjörvanum þínum. Áður en þú afþjappar hann skaltu bera SHA-256-gildið saman við gildið í `SHA256SUMS`. Til að byggja úr frumkóða þarf Rust 1.80 eða nýrra og C-þýðingartól fyrir viðkomandi kerfi.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Gátstölur](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang is --help
```

## Skönnun og fyrirspurnir

Skipanirnar hér að neðan búa til gild NDJSON-gögn, sannreyna niðurstöðu skönnunar með óháðri viðmiðunarútfærslu og reikna tölfræði um svartíma færslna með stöðukóða 500 eða hærri. Valkosturinn --stats skrifar greiningarupplýsingar á stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang is scan "$input" --verify-oracle --stats
prism --lang is query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang is query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Afköst

Taflan sýnir mælingar á 1 GiB af gögnum á Apple M5 Pro með 48 GiB af sameiginlegu minni og 16 KiB minnissíðum. Mæling á skannakjarnanum og mæling á öllu ferlinu ná til ólíkra verkþátta. Í síun eftir reitum skiluðu jq og Prism sömu 426.259 færslunum í sömu röð.

| 1 GiB | CLI | Afköst |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skönnunarkjarni |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skönnunarkjarni |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skönnunarkjarni |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Allt ferlið |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skönnunarkjarni |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Allt ferlið |

[Heildarskýrsla um afköst](../bench-v0.1.0.md)

## Um útgáfuna

Útgáfa 0.1.0 bætir við WGSL-reiknivél með tvöföldum biðminnum fyrir Vulkan á Linux og Windows. Apple Silicon styður innbyggða Metal-vinnslu án afritunar. Ef aðeins er tiltækur hugbúnaðarrekill velur sjálfvirka stillingin SIMD á aðalörgjörvanum. Skönnun og fyrirspurnir geta lesið úr skrám og af staðalinntaki.

[Um útgáfuna · v0.2.0](release-v0.2.0.md) · [Um útgáfuna · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
