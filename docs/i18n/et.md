# prism-scan · Eesti

[Kõik keeled](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtreerib NDJSON-kirjeid nende algses järjekorras ja arvutab arvuliste väljade statistikat. Kirjete piiride määramisel arvestab skanner jutumärke ja paojadasid, nii et see tunneb ära ka sõnesisese reavahetuse.

## Paigaldamine

Vali oma operatsioonisüsteemile ja protsessori arhitektuurile sobiv arhiiv. Enne lahtipakkimist võrdle selle SHA-256 kontrollsummat failis `SHA256SUMS` toodud väärtusega. Lähtekoodist ehitamiseks on vaja Rusti versiooni 1.80 või uuemat ning platvormile sobivaid C kompileerimise tööriistu.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 kontrollsummad](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang et --help
```

## Esimesed sammud

Näide loob korrektse NDJSON-faili, kontrollib skannimise tulemust skalaarse võrdlusteostuse abil ja arvutab viiteaja statistika kirjetele, mis vastavad tingimusele `.status >= 500`. Võtmega `--stats` kirjutatakse diagnostikateave standardveavoogu stderr ja tulemused standardväljundisse stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang et scan "$input" --verify-oracle --stats
prism --lang et query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang et query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Jõudlus

Igal mõõtmisel töödeldi 1 GiB andmeid Apple M5 Pro kiibil, millel oli 48 GiB ühismälu ja 16 KiB mäluleheküljed. Skannimise ja kogu protsessi ajad hõlmavad erinevaid tööetappe. Filtreerimiskatses W2 väljastasid jq ja prism-scan samad 426 259 kirjet samas järjekorras.

| 1 GiB | CLI | Jõudlus |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skannimistuum |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skannimistuum |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skannimistuum |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Kogu protsess |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skannimistuum |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Kogu protsess |

[Täielik jõudlusaruanne](../bench-v0.1.0.md)

## Muudatused versioonis v0.1.0

Versioon v0.1.0 lisab CPU-l töötavate lahenduste ja macOS-i Metal-toe kõrvale GPU-teostuse, mis kasutab WGSL-i ja kaht vaheldumisi täidetavat edastuspuhvrit. Linuxis ja Windowsis kasutatakse selleks Vulkanit. Kui saadaval on ainult tarkvaraline Vulkani adapter, valib `auto` CPU SIMD-käsud. Andmeid saab lugeda nii failist kui ka standardsisendist.

[Muudatused versioonis v0.2.0](release-v0.2.0.md) · [Muudatused versioonis v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
