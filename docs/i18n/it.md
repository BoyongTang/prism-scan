# prism-scan · Italiano

[Tutte le lingue](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtra i record NDJSON mantenendo l’ordine originale e calcola statistiche sui campi numerici. Per individuare i confini dei record, lo scanner tiene conto delle virgolette e delle sequenze di escape, anche nei log che contengono un ritorno a capo all’interno di una stringa.

## Installazione

Scegli l’archivio per il tuo sistema operativo e l’architettura del processore. Prima di estrarlo, confronta la sua somma SHA-256 con il valore riportato in `SHA256SUMS`. Per compilare dai sorgenti servono Rust 1.80 o successivo e gli strumenti di compilazione C per la tua piattaforma.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Impronte SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang it --help
```

## Primi passi

L’esempio genera un file NDJSON valido, verifica la scansione con l’implementazione scalare di riferimento e calcola le statistiche di latenza per i record con `.status >= 500`. Con `--stats`, le informazioni diagnostiche vengono scritte su stderr. I risultati su stdout possono essere passati al comando successivo.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang it scan "$input" --verify-oracle --stats
prism --lang it query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang it query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Prestazioni

Ogni misura usa 1 GiB di dati in ingresso su un Apple M5 Pro con 48 GiB di memoria unificata e pagine da 16 KiB. Il tempo della sola scansione e quello dell’intero processo coprono fasi diverse. Nel test W2, jq e prism-scan hanno restituito gli stessi 426.259 record nello stesso ordine.

| 1 GiB | CLI | Prestazioni |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Kernel di scansione |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Kernel di scansione |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Kernel di scansione |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Intero processo |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Kernel di scansione |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Intero processo |

[Rapporto completo sui benchmark](../bench-v0.1.0.md)

## Novità della versione v0.1.0

La versione v0.1.0 affianca ai percorsi CPU e a Metal nativo su macOS un backend GPU che usa WGSL e due buffer di trasferimento alternati. Su Linux e Windows questo backend usa Vulkan. Se è disponibile solo un adattatore Vulkan software, `auto` seleziona SIMD sulla CPU. L’ingresso può essere un file o lo standard input.

[Novità della versione v0.2.0](release-v0.2.0.md) · [Novità della versione v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
