# prism-scan · Español

[Todos los idiomas](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan identifica los registros de un archivo NDJSON, filtra las filas conservando su orden de entrada y calcula estadísticas sobre campos numéricos. Reconoce los saltos de línea dentro de una cadena entre comillas y los conserva como parte del registro.

## Instalación

Elige el archivo correspondiente a tu sistema operativo y procesador. Antes de extraerlo, compara su suma SHA-256 con la publicada en `SHA256SUMS`. Para compilar desde el código fuente necesitas Rust 1.80 o posterior y las herramientas de compilación de C de tu plataforma.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Sumas de comprobación SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang es --help
```

## Escaneo y consultas

Los comandos siguientes generan un archivo NDJSON válido, contrastan el resultado del escaneo con la implementación de referencia y calculan estadísticas de `latency_ms` para los registros con `status >= 500`. La opción `--stats` escribe las métricas de rendimiento en stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang es scan "$input" --verify-oracle --stats
prism --lang es query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang es query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Rendimiento

La tabla recoge mediciones con una entrada de 1 GiB en un Apple M5 Pro con 48 GiB de memoria y páginas de 16 KiB. El tiempo del núcleo de escaneo cubre solo esa fase. El tiempo total del proceso incluye el arranque y la escritura de la salida. En W2, jq y prism-scan aplicaron el mismo filtro y escribieron 426 259 registros cada uno.

| 1 GiB | CLI | Rendimiento |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Núcleo de escaneo |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Núcleo de escaneo |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Núcleo de escaneo |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Proceso completo |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Núcleo de escaneo |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Proceso completo |

[Informe completo de rendimiento](../bench-v0.1.0.md)

## Novedades de v0.1.0

El motor WGSL de v0.1.0 usa dos búferes para cargar un lote mientras la GPU procesa el anterior. Utiliza Vulkan en Linux y Windows. macOS también dispone de un motor Metal nativo. Si solo hay un adaptador de software que se ejecuta en la CPU, el modo `auto` elige SIMD. Se admiten archivos y entrada estándar (stdin).

[Novedades de v0.2.0](release-v0.2.0.md) · [Novedades de v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
