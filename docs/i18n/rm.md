# prism-scan · Rumantsch

[Tut las linguas](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrescha registraziuns NDJSON en lur successiun originala e calculescha statisticas per champs numerics. Per chattar ils cunfins da las registraziuns, resguarda il program las virgulettas e las sequenzas d’escape. Uschia identifitgescha el era in midament da lingia entaifer ina chadaina da caracters.

## Installaziun

Tscherni l’archiv adattà a Voss sistem operativ ed a Voss processur. Avant che l’extrair, cumparegliai sia summa da controlla SHA-256 cun la valur en la datoteca `SHA256SUMS`. Per compilar il program a partir dal code da funtauna duvrais Vus Rust 1.80 u ina versiun pli nova ed ils utensils da cumpilaziun C per Vossa plattafurma.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Summas da controlla SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang rm --help
```

## Emprims pass

L’exempel generescha ina datoteca NDJSON valaivla, controllescha il resultat da la lectura cun l’implementaziun scalara da referenza e calculescha statisticas dal temp da resposta per las registraziuns che correspundan a `.status >= 500`. Cun `--stats` vegnan ils messadis diagnostics scrits sin stderr ed ils resultats sin stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang rm scan "$input" --verify-oracle --stats
prism --lang rm query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang rm query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Prestaziun

Per mintga mesiraziun è vegnì elavurà 1 GiB da datas sin in Apple M5 Pro cun 48 GiB memoria unifitgada e paginas da memoria da 16 KiB. Il temp da lectura ed il temp da l’entir process cumpiglian differentas etappas. En il test da filtraziun W2 han jq e prism-scan furnì las medemas 426 259 registraziuns en la medema successiun.

| 1 GiB | CLI | Prestaziun |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Nuschel da lectura |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Nuschel da lectura |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Nuschel da lectura |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Entir process |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Nuschel da lectura |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Entir process |

[Rapport cumplet davart las mesiraziuns](../bench-v0.1.0.md)

## Novaziuns en la versiun v0.1.0

La versiun v0.1.0 agiunta a las opziuns per la CPU ed al sustegn nativ per Metal sin macOS in’implementaziun per la GPU cun WGSL e dus buffers che vegnan duvrads alternantamain per transferir datas. Sin Linux e Windows utilisescha ella Vulkan. Sch’i dat mo in adattatur Vulkan realisà cun software, tscherna `auto` SIMD sin la CPU. Las datas pon vegnir legidas d’ina datoteca u da l’entrada da standard.

[Novaziuns en la versiun v0.2.0](release-v0.2.0.md) · [Novaziuns en la versiun v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
