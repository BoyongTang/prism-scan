# prism-scan · 简体中文

[全部语言](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan 按输入顺序筛选 NDJSON 日志并计算聚合。扫描器跨块跟踪引号，即使字符串中出现裸换行，也能识别下一条记录的起点。

## 安装

选择适合操作系统和处理器架构的压缩包，解压前将其 SHA-256 与 `SHA256SUMS` 中的值核对。从源码构建需要 Rust 1.80 或更新版本，以及本机的 C 编译工具链。

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [校验和](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang zh-Hans --help
```

## 扫描与查询

以下命令生成有效的 NDJSON，将扫描结果与独立的标量实现对拍，再统计状态码 ≥ 500 的记录的延迟。开启 --stats 时，诊断写入 stderr，stdout 可直接传给下游。

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang zh-Hans scan "$input" --verify-oracle --stats
prism --lang zh-Hans query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang zh-Hans query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## 基准测试

表中各项测试均在 Apple M5 Pro 上以 1 GiB 输入运行，统一内存为 48 GiB，系统页大小为 16 KiB。扫描核心与全进程计时覆盖的步骤不同。在结构化过滤测试 W2 中，jq 和 Prism 均按相同顺序输出了 426,259 条记录。

| 1 GiB | CLI | 基准测试 |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | 扫描核心 |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | 扫描核心 |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | 扫描核心 |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | 全进程 |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | 扫描核心 |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | 全进程 |

[完整基准报告](../bench-v0.1.0.md)

## 版本说明

v0.1.0 新增双缓冲 WGSL 计算后端，Linux 和 Windows 可通过 Vulkan 运行。在 Apple Silicon 上可选原生零拷贝 Metal，也可通过 wgpu-Metal 运行同一份 WGSL。auto 在仅有软件适配器时使用 CPU SIMD。scan 和 query 均支持文件或标准输入。

[版本说明 · v0.2.0](release-v0.2.0.md) · [版本说明 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
