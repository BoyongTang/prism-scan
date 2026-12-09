# prism-scan · 日本語

[言語一覧](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan は NDJSON のレコードを元の順序のまま抽出し、数値フィールドを集計します。レコードの境界を判定するときに引用符とエスケープを追跡するため、文字列の途中に改行が混入したログもスキャンできます。

## インストール

お使いの OS と CPU に合うアーカイブを選び、展開前に SHA-256 の値を `SHA256SUMS` と照合してください。ソースからビルドするには、Rust 1.80 以降と、その環境向けの C ツールチェーンが必要です。

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 チェックサム](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang ja --help
```

## 使い方

以下の例では、正しい形式の NDJSON を生成し、スキャン結果をスカラー参照実装と照合してから、`.status >= 500` のレコードについてレイテンシーを集計します。`--stats` を指定すると診断情報は標準エラー出力に書き込まれるため、標準出力の結果をそのままパイプで渡せます。

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang ja scan "$input" --verify-oracle --stats
prism --lang ja query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang ja query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## ベンチマーク

計測には、ユニファイドメモリ 48 GiB、ページサイズ 16 KiB の Apple M5 Pro を使用しました。入力は各 1 GiB です。スキャン処理のみの時間と、起動から出力完了までの時間では計測範囲が異なります。構造化フィルターを使う W2 では、jq と prism-scan が同じ 426,259 件のレコードを同じ順序で出力しました。

| 1 GiB | CLI | ベンチマーク |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | スキャンカーネル |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | スキャンカーネル |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | スキャンカーネル |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | プロセス全体 |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | スキャンカーネル |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | プロセス全体 |

[ベンチマークの詳細](../bench-v0.1.0.md)

## v0.1.0 の主な変更点

v0.1.0 では、CPU と macOS のネイティブ Metal に加え、WGSL シェーダーと転送用のダブルバッファを使う GPU バックエンドが利用できます。Linux と Windows では Vulkan を使用します。ソフトウェアの Vulkan アダプターしかない環境では、`auto` は CPU の SIMD を選択します。ファイルと標準入力の両方に対応しています。

[v0.2.0 の主な変更点](release-v0.2.0.md) · [v0.1.0 の主な変更点](release-v0.1.0.md) · [MIT](../../LICENSE)
