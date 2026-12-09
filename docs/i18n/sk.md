# prism-scan · Slovenčina

[Všetky jazyky](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtruje záznamy NDJSON v pôvodnom poradí a počíta štatistiky číselných polí. Pri určovaní hraníc záznamov sleduje úvodzovky a únikové sekvencie, takže rozpozná aj zalomenie riadka vnútri reťazca.

## Inštalácia

Vyberte archív pre svoj operačný systém a architektúru procesora. Pred rozbalením porovnajte jeho kontrolný súčet SHA-256 s hodnotou v súbore `SHA256SUMS`. Na zostavenie zo zdrojového kódu potrebujete Rust 1.80 alebo novší a nástroje na preklad jazyka C pre vašu platformu.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrolné súčty SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang sk --help
```

## Prvé kroky

Príklad vytvorí platný súbor NDJSON, overí výsledok skenovania pomocou referenčnej skalárnej implementácie a vypočíta štatistiky latencie pre záznamy spĺňajúce `.status >= 500`. S prepínačom `--stats` sa diagnostika zapisuje na stderr a výsledky na stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang sk scan "$input" --verify-oracle --stats
prism --lang sk query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang sk query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Výkon

Pri každom meraní sa spracoval 1 GiB dát na čipe Apple M5 Pro so 48 GiB zjednotenej pamäte a pamäťovými stránkami s veľkosťou 16 KiB. Čas samotného skenovania a čas behu celého procesu zahŕňajú rôzne fázy. Vo filtračnej úlohe W2 vypísali jq aj prism-scan rovnakých 426 259 záznamov v rovnakom poradí.

| 1 GiB | CLI | Výkon |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Jadro skenovania |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Jadro skenovania |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Jadro skenovania |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Celý proces |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Jadro skenovania |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Celý proces |

[Úplná správa o meraniach](../bench-v0.1.0.md)

## Novinky vo verzii v0.1.0

Verzia v0.1.0 dopĺňa spracovanie na CPU a natívny Metal na macOS o výpočty na GPU s WGSL a dvojicou striedajúcich sa prenosových vyrovnávacích pamätí. V Linuxe a vo Windows tento režim používa Vulkan. Ak je k dispozícii iba softvérový adaptér Vulkan, `auto` vyberie SIMD na CPU. Dáta možno čítať zo súboru aj zo štandardného vstupu.

[Novinky vo verzii v0.2.0](release-v0.2.0.md) · [Novinky vo verzii v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
