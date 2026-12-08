# prism-scan · Lietuvių

[Visos kalbos](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtruoja NDJSON įrašus išlaikydamas pradinę jų eilę ir skaičiuoja skaitinių laukų statistiką. Nustatydamas įrašų ribas skaitytuvas atsižvelgia į kabutes bei kaitos sekas, todėl atpažįsta ir eilutės lūžį simbolių eilutės viduje.

## Diegimas

Leidime pateikti tar.gz archyvai, skirti „macOS“ kompiuteriams su „Apple Silicon“ ir x86_64 architektūros „Linux“ sistemoms. Atsisiųsto archyvo kontrolinę sumą palyginkite su faile `SHA256SUMS` nurodyta verte. Kompiliuoti iš pirminio kodo reikia „Rust“ 1.80 arba naujesnės versijos ir tikslinės platformos saistyklės.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256 kontrolinės sumos](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang lt --help
```

## Pirmieji žingsniai

Pavyzdyje sukuriamas taisyklingas NDJSON failas, nuskaitymo rezultatas patikrinamas naudojant etaloninę skaliarinę realizaciją ir apskaičiuojama įrašų, tenkinančių sąlygą `.status >= 500`, delsos statistika. Įjungus `--stats`, diagnostika rašoma į stderr, o rezultatai pateikiami per stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang lt scan "$input" --verify-oracle --stats
prism-cli --lang lt query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Našumas

Kiekvienam matavimui naudotas 1 GiB duomenų rinkinys ir „Apple M5 Pro“ su 48 GiB bendrosios atminties bei 16 KiB atminties puslapiais. Vien nuskaitymo laikas ir viso proceso trukmė apima skirtingus darbo etapus. W2 filtravimo užduotyje jq ir prism-scan ta pačia tvarka išvedė tuos pačius 426 259 įrašus.

| 1 GiB | CLI | Našumas |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Nuskaitymo branduolys |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Nuskaitymo branduolys |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Nuskaitymo branduolys |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Visas procesas |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Nuskaitymo branduolys |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Visas procesas |

[Išsami našumo matavimų ataskaita](../bench-v0.1.0.md)

## Kas naujo v0.1.0 leidime

Versijoje v0.1.0 greta skaičiavimų procesoriuje ir savosios „Metal“ realizacijos „macOS“ sistemai atsirado GPU realizacija su WGSL ir dviem pakaitomis naudojamais duomenų perdavimo buferiais. „Linux“ ir „Windows“ sistemose ji naudoja „Vulkan“. Jei prieinamas tik programinis „Vulkan“ adapteris, režimas `auto` parenka procesoriaus SIMD instrukcijas. Duomenys gali būti skaitomi iš failo arba standartinės įvesties.

[Kas naujo v0.1.0 leidime · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
