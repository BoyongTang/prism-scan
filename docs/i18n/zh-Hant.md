# prism-scan · 繁體中文

[所有語言](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan 可依輸入順序篩選 NDJSON 記錄並計算彙總值。掃描器會跨區塊追蹤引號狀態，把字串內的換行視為內容，避免切斷記錄。

## 安裝

請選擇符合您的作業系統和處理器架構的壓縮檔，解壓縮前將 SHA-256 雜湊值與 `SHA256SUMS` 核對。從原始碼建置需要 Rust 1.80 以上版本，以及適用於該平台的 C 編譯工具鏈。

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [校驗碼](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang zh-Hant --help
```

## 掃描與查詢

以下指令會產生有效的 NDJSON，將掃描結果與獨立的純量參考實作比對，再彙整狀態碼大於或等於 500 的記錄延遲。--stats 會將診斷資料寫入標準錯誤串流，標準輸出可繼續接到管線。

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang zh-Hant scan "$input" --verify-oracle --stats
prism --lang zh-Hant query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang zh-Hant query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## 效能實測

下表使用 1 GiB 輸入，測試機為 Apple M5 Pro，配備 48 GiB 統一記憶體，分頁大小為 16 KiB。掃描核心與整個行程的計時範圍不同。在結構化篩選測試中，jq 與 Prism 依相同順序輸出了 426,259 筆記錄。

| 1 GiB | CLI | 效能實測 |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | 掃描核心 |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | 掃描核心 |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | 掃描核心 |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | 完整程序 |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | 掃描核心 |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | 完整程序 |

[完整效能報告](../bench-v0.1.0.md)

## 版本說明

v0.1.0 新增雙緩衝 WGSL 運算後端，可在 Linux 和 Windows 上透過 Vulkan 執行。Apple Silicon 可使用原生零拷貝 Metal，或透過 wgpu-Metal 執行同一份著色器。只有軟體轉譯器時，自動模式會選用 CPU SIMD。掃描與查詢皆可讀取記憶體映射檔案或標準輸入。

[版本說明 · v0.2.0](release-v0.2.0.md) · [版本說明 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
