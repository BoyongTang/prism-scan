# prism-scan · Hrvatski

[Svi jezici](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrira zapise u formatu NDJSON, zadržava njihov izvorni redoslijed i računa statistiku brojčanih polja. Pri određivanju granica zapisa prati navodnike i izlazne sekvence pa prepoznaje i prijelom retka unutar znakovnog niza.

## Instalacija

Odaberite arhivu za svoj operacijski sustav i procesorsku arhitekturu. Prije raspakiravanja usporedite njezin kontrolni zbroj SHA-256 s vrijednošću u datoteci `SHA256SUMS`. Za izgradnju iz izvornog koda potrebni su Rust 1.80 ili noviji i alati za prevođenje jezika C za vašu platformu.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrolni zbrojevi SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang hr --help
```

## Prvi koraci

Primjer stvara valjanu datoteku NDJSON, provjerava rezultat skeniranja pomoću referentne skalarne implementacije i računa statistiku latencije za zapise koji zadovoljavaju `.status >= 500`. Uz `--stats` dijagnostičke se poruke ispisuju na stderr, a rezultati na stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang hr scan "$input" --verify-oracle --stats
prism --lang hr query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang hr query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Performanse

Za svako je mjerenje obrađeno 1 GiB podataka na čipu Apple M5 Pro s 48 GiB objedinjene memorije i memorijskim stranicama od 16 KiB. Vrijeme samog skeniranja i trajanje cijelog procesa obuhvaćaju različite faze. U zadatku W2 jq i prism-scan ispisali su istih 426 259 zapisa istim redoslijedom.

| 1 GiB | CLI | Performanse |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Jezgra skeniranja |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Jezgra skeniranja |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Jezgra skeniranja |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Cijeli proces |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Jezgra skeniranja |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Cijeli proces |

[Cjelovito izvješće o mjerenjima](../bench-v0.1.0.md)

## Novosti u izdanju v0.1.0

Izdanje v0.1.0 uz obradu na CPU-u i izvorni Metal na macOS-u uvodi obradu na GPU-u s pomoću WGSL-a i dvaju naizmjeničnih prijenosnih spremnika. Na Linuxu i Windowsima upotrebljava Vulkan. Ako je dostupan samo softverski adapter za Vulkan, `auto` odabire SIMD na CPU-u. Podaci se mogu čitati iz datoteke ili sa standardnog ulaza.

[Novosti u izdanju v0.2.0](release-v0.2.0.md) · [Novosti u izdanju v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
