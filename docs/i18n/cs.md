# prism-scan · Čeština

[Všechny jazyky](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtruje záznamy NDJSON v původním pořadí a počítá statistiky číselných polí. Při hledání hranic záznamů sleduje uvozovky a únikové sekvence, takže rozezná i zalomení řádku uvnitř řetězce.

## Instalace

Pro macOS na čipech Apple Silicon a pro Linux x86_64 jsou k dispozici archivy tar.gz. Kontrolní součet staženého archivu porovnejte s hodnotou v souboru `SHA256SUMS`. K sestavení ze zdrojového kódu potřebujete Rust 1.80 nebo novější a linker pro cílovou platformu.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Kontrolní součty SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang cs --help
```

## První kroky

Ukázka vytvoří platný soubor NDJSON, ověří výsledek skenování pomocí referenční skalární implementace a spočítá statistiky latence pro záznamy splňující `.status >= 500`. S přepínačem `--stats` se diagnostika zapisuje na stderr a výsledky na stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang cs scan "$input" --verify-oracle --stats
prism-cli --lang cs query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Výkon

Každé měření pracovalo s 1 GiB dat na počítači s čipem Apple M5 Pro, 48 GiB sjednocené paměti a stránkami o velikosti 16 KiB. Čas samotného skenování a čas běhu celého procesu zahrnují různé fáze. Ve filtrační úloze W2 vypsaly jq i prism-scan stejných 426 259 záznamů ve stejném pořadí.

| 1 GiB | CLI | Výkon |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Jádro skenování |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Jádro skenování |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Jádro skenování |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Celý proces |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Jádro skenování |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Celý proces |

[Úplná zpráva o měření výkonu](../bench-v0.1.0.md)

## Novinky ve verzi v0.1.0

Verze v0.1.0 doplňuje výpočty na CPU a nativní Metal na macOS o GPU backend s WGSL a dvojicí střídavých přenosových bufferů. V Linuxu a Windows využívá Vulkan. Pokud je k dispozici pouze softwarový adaptér Vulkan, režim `auto` zvolí SIMD na CPU. Vstupem může být soubor i standardní vstup.

[Novinky ve verzi v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
