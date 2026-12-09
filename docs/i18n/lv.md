# prism-scan · Latviešu

[Visas valodas](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrē NDJSON ierakstus sākotnējā secībā un aprēķina skaitlisko lauku statistiku. Nosakot ierakstu robežas, skeneris ņem vērā pēdiņas un atsoļa secības, tāpēc atpazīst arī rindas pārtraukumu rakstzīmju virknes iekšpusē.

## Instalēšana

Izvēlieties savai operētājsistēmai un procesora arhitektūrai piemērotu arhīvu. Pirms atarhivēšanas salīdziniet tā SHA-256 kontrolsummu ar vērtību failā `SHA256SUMS`. Būvēšanai no pirmkoda vajadzīga Rust 1.80 vai jaunāka versija un jūsu platformai paredzētie C kompilēšanas rīki.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 kontrolsummas](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang lv --help
```

## Pirmie soļi

Piemērā tiek izveidots derīgs NDJSON fails, skenēšanas rezultāts tiek pārbaudīts ar skalāro atsauces realizāciju un tiek aprēķināta aiztures statistika ierakstiem, kas atbilst nosacījumam `.status >= 500`. Ar opciju `--stats` diagnostikas ziņojumi tiek rakstīti stderr, bet rezultāti paliek stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang lv scan "$input" --verify-oracle --stats
prism --lang lv query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang lv query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Veiktspēja

Katrā mērījumā ar Apple M5 Pro apstrādāts 1 GiB datu. Datoram bija 48 GiB vienotās atmiņas un 16 KiB atmiņas lapas. Skenēšanas laiks un visa procesa ilgums aptver atšķirīgus darba posmus. Filtrēšanas uzdevumā W2 gan jq, gan prism-scan izvadīja tos pašus 426 259 ierakstus vienādā secībā.

| 1 GiB | CLI | Veiktspēja |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skenēšanas kodols |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skenēšanas kodols |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skenēšanas kodols |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Viss process |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skenēšanas kodols |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Viss process |

[Pilns veiktspējas mērījumu pārskats](../bench-v0.1.0.md)

## Jaunumi versijā v0.1.0

Versija v0.1.0 papildina apstrādi ar CPU un macOS iebūvēto Metal atbalstu ar GPU aprēķiniem, kuros izmanto WGSL un divus pārmaiņus lietotus pārsūtīšanas buferus. Linux un Windows sistēmās šī realizācija izmanto Vulkan. Ja pieejams tikai programmatūras Vulkan adapteris, `auto` izvēlas CPU SIMD instrukcijas. Datus var lasīt no faila vai standarta ievades.

[Jaunumi versijā v0.2.0](release-v0.2.0.md) · [Jaunumi versijā v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
