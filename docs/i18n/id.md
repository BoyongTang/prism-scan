# prism-scan · Bahasa Indonesia

[Semua bahasa](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan mengenali batas rekaman dalam log NDJSON, menulis rekaman yang lolos filter sesuai urutan masukan, dan menghitung statistik untuk kolom numerik. Karakter baris baru di dalam string yang diapit tanda kutip tetap menjadi bagian dari rekaman yang sama.

## Instalasi

Pilih arsip yang sesuai dengan sistem operasi dan arsitektur prosesor Anda. Sebelum mengekstrak arsip, cocokkan nilai SHA-256 dengan nilai dalam berkas `SHA256SUMS`. Untuk membangun dari kode sumber, gunakan Rust 1.80 atau yang lebih baru serta perangkat kompilasi C untuk platform Anda.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Checksum SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang id --help
```

## Pemindaian dan kueri

Perintah berikut menghasilkan berkas NDJSON yang valid, memeriksa hasil pemindaian dengan implementasi acuan, dan menghitung statistik `latency_ms` untuk rekaman yang memenuhi `status >= 500`. Opsi `--stats` mengirimkan metrik kinerja ke stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang id scan "$input" --verify-oracle --stats
prism --lang id query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang id query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Kinerja

Pengukuran pada tabel menggunakan masukan 1 GiB pada Apple M5 Pro dengan memori 48 GiB dan ukuran halaman 16 KiB. Waktu inti pemindaian hanya mencakup tahap pemindaian. Waktu proses secara keseluruhan juga mencakup waktu memulai program dan menulis hasil. Dalam pengujian W2, jq dan prism-scan masing-masing menghasilkan 426.259 rekaman dengan filter yang sama.

| 1 GiB | CLI | Kinerja |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Kernel pemindaian |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Kernel pemindaian |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Kernel pemindaian |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Seluruh proses |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Kernel pemindaian |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Seluruh proses |

[Laporan lengkap uji kinerja](../bench-v0.1.0.md)

## Yang baru di v0.1.0

Mesin WGSL pada v0.1.0 menggunakan dua buffer agar satu batch dapat diisi selagi GPU memproses batch sebelumnya. Mesin ini menggunakan Vulkan di Linux dan Windows. macOS juga memiliki mesin Metal bawaan. Jika yang tersedia hanya adaptor perangkat lunak yang berjalan di CPU, mode `auto` memilih SIMD. Masukan dapat berasal dari berkas atau stdin.

[Yang baru di v0.2.0](release-v0.2.0.md) · [Yang baru di v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
