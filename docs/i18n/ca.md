# prism-scan · Català

[Totes les llengües](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtra registres NDJSON en l’ordre original i calcula estadístiques dels camps numèrics. Per delimitar els registres, té en compte les cometes i les seqüències d’escapament, fins i tot quan hi ha un salt de línia dins d’una cadena de text.

## Instal·lació

La versió inclou arxius tar.gz per a macOS amb Apple Silicon i per a Linux x86_64. Compareu la suma SHA-256 de l’arxiu que heu baixat amb el valor del fitxer `SHA256SUMS`. Per compilar el codi font calen Rust 1.80 o posterior i un enllaçador per a la plataforma de destinació.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Sumes de verificació SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang ca --help
```

## Primers passos

L’exemple genera un fitxer NDJSON vàlid, comprova el resultat de l’escaneig amb la implementació escalar de referència i calcula les estadístiques de latència dels registres que compleixen `.status >= 500`. Amb `--stats`, els diagnòstics s’escriuen a stderr i els resultats a stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang ca scan "$input" --verify-oracle --stats
prism-cli --lang ca query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Rendiment

Cada mesura correspon a una entrada d’1 GiB en un Apple M5 Pro amb 48 GiB de memòria unificada i pàgines de 16 KiB. El temps d’escaneig i el temps del procés sencer cobreixen etapes diferents. A la prova de filtratge W2, jq i prism-scan van retornar els mateixos 426.259 registres en el mateix ordre.

| 1 GiB | CLI | Rendiment |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Nucli d’escaneig |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Nucli d’escaneig |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Nucli d’escaneig |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Procés complet |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Nucli d’escaneig |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Procés complet |

[Informe complet de rendiment](../bench-v0.1.0.md)

## Novetats de la versió v0.1.0

La versió v0.1.0 incorpora un motor de GPU amb WGSL i dos búfers de transferència que s’alternen, a més dels motors de CPU i del suport natiu per a Metal a macOS. A Linux i Windows, aquest motor fa servir Vulkan. Si només hi ha un adaptador de Vulkan per programari, `auto` tria SIMD a la CPU. Les dades es poden llegir d’un fitxer o de l’entrada estàndard.

[Novetats de la versió v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
