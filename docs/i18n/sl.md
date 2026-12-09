# prism-scan · Slovenščina

[Vsi jeziki](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan filtrira zapise NDJSON v prvotnem zaporedju in izračuna statistiko številskih polj. Pri določanju meja med zapisi upošteva narekovaje in ubežna zaporedja, zato razpozna tudi prelom vrstice znotraj niza.

## Namestitev

Izberite arhiv za svoj operacijski sistem in procesorsko arhitekturo. Pred razširjanjem primerjajte njegovo kontrolno vsoto SHA-256 z vrednostjo v datoteki `SHA256SUMS`. Za gradnjo iz izvorne kode potrebujete Rust 1.80 ali novejši in orodja za prevajanje jezika C za svojo platformo.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Kontrolne vsote SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang sl --help
```

## Prvi koraki

Primer ustvari veljavno datoteko NDJSON, primerja rezultat pregledovanja z referenčno skalarno izvedbo in izračuna statistiko zakasnitev za zapise, ki ustrezajo pogoju `.status >= 500`. Z možnostjo `--stats` se diagnostika izpiše na stderr, rezultati pa na stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang sl scan "$input" --verify-oracle --stats
prism --lang sl query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang sl query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Zmogljivost

Pri vsaki meritvi smo obdelali 1 GiB podatkov na čipu Apple M5 Pro z 48 GiB enotnega pomnilnika in pomnilniškimi stranmi velikosti 16 KiB. Čas samega pregledovanja in čas celotnega procesa zajemata različne korake. Pri filtriranju v nalogi W2 sta jq in prism-scan izpisala istih 426.259 zapisov v enakem vrstnem redu.

| 1 GiB | CLI | Zmogljivost |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Jedro pregledovanja |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Jedro pregledovanja |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Jedro pregledovanja |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Celoten proces |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Jedro pregledovanja |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Celoten proces |

[Celotno poročilo o meritvah](../bench-v0.1.0.md)

## Novosti v različici v0.1.0

Različica v0.1.0 poleg izvedb za CPU in izvorne podpore za Metal v macOS prinaša obdelavo na GPU z WGSL in dvema izmeničnima prenosnima medpomnilnikoma. V Linuxu in Windows uporablja Vulkan. Kadar je na voljo samo programski vmesnik Vulkan brez strojnega pospeševanja, način `auto` izbere SIMD na CPU. Vhodne podatke lahko bere iz datoteke ali s standardnega vhoda.

[Novosti v različici v0.2.0](release-v0.2.0.md) · [Novosti v različici v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
