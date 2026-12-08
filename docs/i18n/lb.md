# prism-scan · Lëtzebuergesch

[All Sproochen](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtert NDJSON-Datesätz an hirer ursprénglecher Reiefolleg a berechent Statistike fir numeresch Felder. Beim Erkenne vun de Grenze vun engem Datesaz berücksichtegt de Scanner d’Uféierungszeechen an d’Escape-Sequenzen. Esou erkennt en och Zeilenëmbroch bannent enger Zeechekette.

## Installatioun

Fir macOS op Apple Silicon a fir Linux op x86_64 ginn et tar.gz-Archiven. Vergläicht d’SHA-256-Prüfsumm vum erofgeluedenen Archiv mam Wäert am Fichier `SHA256SUMS`. Fir de Programm aus dem Quellcode ze bauen, braucht Dir Rust 1.80 oder méi nei an e Linker fir Är Zilplattform.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256-Prüfsummen](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang lb --help
```

## Éischt Schrëtt

D’Beispill erstellt e gültegen NDJSON-Fichier, iwwerpréift d’Scanresultat mat der skalarer Referenzimplementatioun a berechent d’Latenzstatistike fir Datesätz mat `.status >= 500`. Mat der Optioun `--stats` ginn d’Diagnosmeldungen op stderr geschriwwen an d’Resultater op stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang lb scan "$input" --verify-oracle --stats
prism-cli --lang lb query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Leeschtung

Fir all Miessung gouf 1 GiB un Daten op engem Apple M5 Pro mat 48 GiB gemeinsamem Späicher a Späichersäite vu 16 KiB verschafft. D’Dauer vum Scan eleng an déi vum ganze Prozess decke verschidde Schrëtt of. Beim Filtertest W2 hu jq a prism-scan déiselwecht 426.259 Datesätz an därselwechter Reiefolleg ausginn.

| 1 GiB | CLI | Leeschtung |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Scan-Kär |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Scan-Kär |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Scan-Kär |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Ganze Prozess |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Scan-Kär |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Ganze Prozess |

[Vollstännege Rapport iwwer d’Leeschtungsmiessungen](../bench-v0.1.0.md)

## Neies an der Versioun v0.1.0

Nieft der Veraarbechtung op der CPU an der nativer Ënnerstëtzung fir Metal op macOS bitt v0.1.0 eng GPU-Implementatioun mat WGSL an zwee Transfertpufferen, déi sech ofwiesselen. Op Linux a Windows benotzt se Vulkan. Wann nëmmen e softwarebaséierte Vulkan-Adapter disponibel ass, wielt `auto` de SIMD-Modus vun der CPU. D’Date kënnen aus engem Fichier oder vun der Standardagab kommen.

[Neies an der Versioun v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
