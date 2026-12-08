# prism-scan · Türkçe

[Tüm diller](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan, NDJSON günlüklerinde kayıt sınırlarını belirler, süzgeçten geçen kayıtları giriş sırasıyla yazar ve sayısal alanlar için istatistik hesaplar. Tırnak içindeki bir metinde bulunan satır sonu, aynı kaydın parçası olarak işlenir.

## Kurulum

Sürüm sayfasından Apple Silicon tabanlı macOS veya x86_64 Linux için tar.gz arşivini indirin. Arşivi açmadan önce SHA-256 değerini `SHA256SUMS` dosyasındaki değerle karşılaştırın. Kaynak koddan derlemek için Rust 1.80 veya daha yeni bir sürüm gerekir.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256 sağlama toplamları](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang tr --help
```

## Tarama ve sorgulama

Aşağıdaki komutlar geçerli bir NDJSON dosyası oluşturur, tarama sonucunu referans uygulamayla doğrular ve `status >= 500` koşulunu sağlayan kayıtların `latency_ms` alanı için istatistik hesaplar. `--stats` seçeneği performans ölçümlerini standart hata akışına (stderr) yazar.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang tr scan "$input" --verify-oracle --stats
prism-cli --lang tr query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Performans

Tablodaki ölçümler 48 GiB belleğe ve 16 KiB bellek sayfalarına sahip bir Apple M5 Pro üzerinde 1 GiB girdiyle yapılmıştır. Tarama çekirdeğinin süresi yalnızca tarama aşamasını kapsar. Toplam süreç süresine programın başlatılması ve çıktının yazılması da dahildir. W2 testinde jq ve prism-scan aynı süzgeci uygulamış ve her biri 426.259 kayıt yazmıştır.

| 1 GiB | CLI | Performans |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Tarama çekirdeği |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Tarama çekirdeği |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Tarama çekirdeği |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Tüm süreç |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Tarama çekirdeği |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Tüm süreç |

[Ayrıntılı performans raporu](../bench-v0.1.0.md)

## v0.1.0 sürümündeki yenilikler

v0.1.0 sürümündeki WGSL motoru çift tampon kullanır. GPU bir veri grubunu işlerken sonraki grup yüklenebilir. Bu motor Linux ve Windows'ta Vulkan kullanır. macOS'ta ayrıca yerel Metal motoru bulunur. Yalnızca CPU üzerinde çalışan bir yazılım bağdaştırıcısı varsa `auto` modu SIMD yolunu seçer. Girdi bir dosyadan veya standart girdiden (stdin) okunabilir.

[v0.1.0 sürümündeki yenilikler · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
