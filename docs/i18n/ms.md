# prism-scan · Bahasa Melayu

[Semua bahasa](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan mengenal pasti sempadan rekod dalam log NDJSON, menulis rekod yang sepadan mengikut susunan asal dan mengira statistik bagi medan berangka. Pemisah baris di dalam rentetan yang diapit tanda petik kekal sebagai sebahagian daripada rekod yang sama.

## Pemasangan

Pilih arkib yang sepadan dengan sistem pengendalian dan seni bina pemproses anda. Sebelum mengekstrak arkib, semak nilai SHA-256 dengan nilai dalam fail `SHA256SUMS`. Untuk membina daripada kod sumber, gunakan Rust 1.80 atau lebih baharu serta alat kompilasi C untuk platform anda.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Hasil tambah semak SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang ms --help
```

## Imbasan dan pertanyaan

Arahan di bawah menghasilkan fail NDJSON yang sah, menyemak hasil imbasan dengan pelaksanaan rujukan dan mengira statistik `latency_ms` bagi rekod yang memenuhi syarat `status >= 500`. Pilihan `--stats` menulis ukuran prestasi ke saluran ralat piawai (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang ms scan "$input" --verify-oracle --stats
prism --lang ms query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang ms query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Prestasi

Ukuran dalam jadual menggunakan input 1 GiB pada Apple M5 Pro dengan memori 48 GiB dan saiz halaman memori 16 KiB. Masa teras imbasan hanya meliputi peringkat imbasan. Masa keseluruhan proses turut merangkumi masa memulakan program dan menulis output. Dalam ujian W2, jq dan prism-scan menggunakan penapis yang sama dan masing-masing menulis 426,259 rekod.

| 1 GiB | CLI | Prestasi |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Kernel imbasan |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Kernel imbasan |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Kernel imbasan |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Keseluruhan proses |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Kernel imbasan |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Keseluruhan proses |

[Laporan penuh penanda aras](../bench-v0.1.0.md)

## Perubahan dalam v0.1.0

Enjin WGSL dalam v0.1.0 menggunakan dua penimbal supaya kelompok data seterusnya boleh dimuatkan semasa GPU memproses kelompok sebelumnya. Enjin ini menggunakan Vulkan pada Linux dan Windows. macOS turut menyediakan enjin Metal asli. Jika hanya penyesuai perisian yang berjalan pada CPU tersedia, mod `auto` memilih SIMD. Input boleh dibaca daripada fail atau input piawai (stdin).

[Perubahan dalam v0.2.0](release-v0.2.0.md) · [Perubahan dalam v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
