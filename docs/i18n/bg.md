# prism-scan · Български

[Всички езици](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan филтрира записи във формат NDJSON, запазва първоначалния им ред и изчислява статистики за числовите полета. При определяне на границите на записите скенерът следи кавичките и екраниращите знаци, така че разпознава и нов ред вътре в низ.

## Инсталиране

Изберете архива за вашата операционна система и процесорна архитектура. Преди разархивиране сравнете контролната му сума SHA-256 със стойността в `SHA256SUMS`. За компилиране от изходен код са необходими Rust 1.80 или по-нова версия и инструменти за компилиране на C за вашата платформа.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Контролни суми SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang bg --help
```

## Първи стъпки

Примерът създава валиден файл NDJSON, сверява резултата от сканирането с еталонната скаларна реализация и изчислява статистики за времето за отговор на записите с `.status >= 500`. С `--stats` диагностичните данни се извеждат на stderr, а резултатите остават на stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang bg scan "$input" --verify-oracle --stats
prism --lang bg query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang bg query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Производителност

За всяко измерване са използвани 1 GiB данни на Apple M5 Pro с 48 GiB обединена памет и страници от 16 KiB. Времето за самото сканиране и времето за целия процес обхващат различни етапи. При структурирания филтър W2 jq и prism-scan извеждат едни и същи 426 259 записа в еднакъв ред.

| 1 GiB | CLI | Производителност |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Ядро за сканиране |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Ядро за сканиране |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Ядро за сканиране |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Целият процес |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Ядро за сканиране |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Целият процес |

[Пълен доклад от измерванията](../bench-v0.1.0.md)

## Ново във v0.1.0

Версия v0.1.0 добавя обработка на GPU с WGSL и два редуващи се буфера за пренос. В Linux и Windows този режим използва Vulkan, а в macOS е налична и собствена реализация за Metal. Ако е наличен само софтуерен Vulkan адаптер, `auto` избира SIMD на процесора. Входните данни могат да идват от файл или от стандартния вход.

[Ново във v0.2.0](release-v0.2.0.md) · [Ново във v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
