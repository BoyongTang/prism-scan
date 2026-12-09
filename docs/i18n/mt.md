# prism-scan · Malti

[Il-lingwi kollha](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan jiffiltra r-rekords NDJSON fl-ordni oriġinali tagħhom u jikkalkula statistika għall-oqsma numeriċi. Biex isib fejn jispiċċa kull rekord, iqis il-virgoletti u s-sekwenzi ta’ escape, anki meta jkun hemm bidla fil-linja ġewwa sensiela ta’ karattri.

## Installazzjoni

Agħżel l-arkivju li jaqbel mas-sistema operattiva u l-arkitettura tal-proċessur tiegħek. Qabel ma toħroġ il-fajls mill-arkivju, qabbel il-valur SHA-256 tiegħu ma’ dak fil-fajl `SHA256SUMS`. Biex tibni mill-kodiċi sors teħtieġ Rust 1.80 jew verżjoni aktar reċenti u l-għodod tal-kompilazzjoni C għall-pjattaforma tiegħek.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Valuri ta’ verifika SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang mt --help
```

## L-ewwel passi

L-eżempju joħloq fajl NDJSON validu, jivverifika r-riżultat tal-iskan permezz tal-implimentazzjoni skalari ta’ referenza u jikkalkula l-istatistika tal-latenza għar-rekords li jissodisfaw `.status >= 500`. Bl-għażla `--stats`, il-messaġġi dijanjostiċi jinkitbu fuq stderr u r-riżultati fuq stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang mt scan "$input" --verify-oracle --stats
prism --lang mt query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang mt query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Prestazzjoni

Għal kull kejl intuża 1 GiB ta’ data fuq Apple M5 Pro bi 48 GiB ta’ memorja unifikata u paġni ta’ 16 KiB. Il-ħin tal-iskan waħdu u dak tal-proċess kollu jkopru stadji differenti. Fit-test tal-filtru W2, jq u prism-scan it-tnejn taw l-istess 426,259 rekord fl-istess ordni.

| 1 GiB | CLI | Prestazzjoni |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Il-qalba tal-iskan |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Il-qalba tal-iskan |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Il-qalba tal-iskan |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Il-proċess kollu |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Il-qalba tal-iskan |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Il-proċess kollu |

[Ir-rapport sħiħ dwar il-prestazzjoni](../bench-v0.1.0.md)

## X’hemm ġdid fil-verżjoni v0.1.0

Minbarra l-ipproċessar fuq is-CPU u l-appoġġ nattiv għal Metal fuq macOS, il-verżjoni v0.1.0 żżid l-ipproċessar fuq il-GPU b’WGSL u żewġ buffers li jalternaw fit-trasferiment tad-data. Fuq Linux u Windows din l-implimentazzjoni tuża Vulkan. Jekk ikun hemm biss adapter Vulkan ibbażat fuq is-software, `auto` jagħżel SIMD fuq is-CPU. Id-data tista’ tinqara minn fajl jew mill-input standard.

[X’hemm ġdid fil-verżjoni v0.2.0](release-v0.2.0.md) · [X’hemm ġdid fil-verżjoni v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
