# prism-scan · Deutsch

[Alle Sprachen](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan filtert NDJSON-Datensätze in ihrer ursprünglichen Reihenfolge und berechnet Kennzahlen für numerische Felder. Beim Ermitteln der Datensatzgrenzen berücksichtigt der Scanner Anführungszeichen und Escape-Sequenzen. So kann er auch Protokolle verarbeiten, die innerhalb einer Zeichenkette einen Zeilenumbruch enthalten.

## Installation

Für macOS auf Apple Silicon und für Linux auf x86_64 stehen tar.gz-Archive bereit. Prüfen Sie die Prüfsumme des heruntergeladenen Archivs anhand der Datei `SHA256SUMS`. Zum Bauen aus dem Quellcode benötigen Sie Rust ab Version 1.80 und den Linker für Ihre Zielplattform.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256-Prüfsummen](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang de --help
```

## Erste Schritte

Das Beispiel erzeugt gültige NDJSON-Daten, prüft das Scanergebnis mit der skalaren Referenzimplementierung und berechnet die Latenzstatistik für Datensätze mit `.status >= 500`. Mit `--stats` schreibt prism-scan die Diagnoseausgabe auf stderr. Die Ergebnisse stehen auf stdout für die Weiterverarbeitung bereit.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang de scan "$input" --verify-oracle --stats
prism-cli --lang de query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Leistungsmessung

Die Messungen verwenden jeweils 1 GiB Eingabedaten auf einem Apple M5 Pro mit 48 GiB gemeinsamem Speicher und 16 KiB großen Speicherseiten. Die reine Scanzeit und die Laufzeit des gesamten Prozesses erfassen unterschiedliche Arbeitsschritte. Beim strukturierten Filter W2 gaben jq und prism-scan jeweils dieselben 426.259 Datensätze in derselben Reihenfolge aus.

| 1 GiB | CLI | Leistungsmessung |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Scan-Kern |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Scan-Kern |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Scan-Kern |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Gesamter Prozess |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Scan-Kern |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Gesamter Prozess |

[Vollständiger Benchmarkbericht](../bench-v0.1.0.md)

## Neuerungen in v0.1.0

v0.1.0 ergänzt die CPU-Pfade und das native Metal-Backend für macOS um ein GPU-Backend mit WGSL und zwei abwechselnd genutzten Übertragungspuffern. Unter Linux und Windows nutzt es Vulkan. Steht nur ein Software-Vulkan-Adapter zur Verfügung, wählt `auto` den SIMD-Pfad der CPU. Dateien und die Standardeingabe lassen sich direkt verarbeiten.

[Neuerungen in v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
