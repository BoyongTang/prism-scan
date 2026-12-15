# prism-scan

[**English**](README.md) · [41 个语言版本](docs/i18n/README.md) · [简体中文](docs/i18n/zh-Hans.md) · [繁體中文](docs/i18n/zh-Hant.md) · [हिन्दी](docs/i18n/hi.md) · [Español](docs/i18n/es.md) · [العربية](docs/i18n/ar.md) · [Français](docs/i18n/fr.md)

prism-scan 在 NDJSON 日志中定界记录、筛选原始行并计算数值聚合。扫描器通过字节掩码识别引号和反斜杠，字符串中的裸换行可以跨越 CPU 块、GPU 分片和 stdin 读取窗口。查询结果保留输入顺序。

## 安装

v0.2.0 提供主命令 `prism` 和兼容命令 `prism-cli`。可下载 Apple Silicon macOS、x86-64 或 ARM64 Linux、x86-64 Windows 的原生归档，解压前用 `SHA256SUMS` 核对文件。[v0.2.0 下载与校验和](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

源码安装需要 Rust 1.80 或更新版本以及能编译内置 Zstandard 解码器的 C 工具链。Linux 和 Windows 的 WGSL 路径需要系统 Vulkan 驱动，Apple Silicon 可以使用原生 Metal。WGSL 源码嵌入二进制，创建设备管线时由 Rust 的 wgpu/Naga 处理，无需安装 glslc。

~~~sh
cargo install --locked --path crates/prism-cli
prism --lang zh-Hans --help
~~~

## 轮转日志、投影与分组

```sh
prism query '.status >= 500' 'logs/*.ndjson*' --limit 5
prism query 'exists(.errors[0].code) | select(.service, .errors[0].code)' events.ndjson
prism query '.status >= 500 | group_by(.service) | count' yesterday.gz today.zst
```

输入按参数顺序处理。带引号的通配符按路径排序展开。多文件查询共用计数、聚合与输出上限。普通 gzip、Zstandard 文件的限额查询可在后台解压，同时并行求值；stdin 和 FIFO 使用短读，写端保持打开也能返回。每个新文件重置引号和转义状态，同一命令内符合条件的普通文件复用 GPU 设备和管线。`--limit` 在聚合前对所有输入的匹配条数设定总上限。`--limit 0` 直接给出该输出模式的空结果，允许输入路径缺失、通配符无匹配或 stdin 仍打开。数组下标从 0 开始，投影缺失字段输出 null。分组按键稳定输出；内存开销随不同键的数量和长度增长。数值聚合采用 Neumaier 补偿求和。

v0.2.0 开发期间的查询实现与 v0.1.0 在同一份 1 GiB 输入上交替运行五轮，auth 错误日志保序输出从 264.220 ms 降至 143.220 ms（1.84 倍），同一筛选加延迟聚合从 259.657 ms 降至 136.884 ms（1.90 倍）。报告也列出普通日志和全反斜杠输入的原生 Metal 对比。[新版与 v0.1.0 对照实测](docs/bench-query-metal.md)

[v0.2.0 发布后的查询优化实测](docs/bench-query-pipeline.md)在同一台 M5 Pro 上对比本分支与 v0.2.0 正式版。两版各启动新进程交替测五轮，1 GiB 输入的 NEON 错误延迟聚合中位耗时从 **208.182 ms 降到 95.004 ms**，三字段保序投影从 **737.267 ms 降到 297.244 ms**。报告包含四种查询后端、压缩轮转日志、逐轮数据与内存开销。

## 扫描与查询

帮助、诊断与人类可读的扫描报告支持全局选项 `--lang`。例如，`prism-cli --lang fr query --help` 显示法语帮助。自动选取时依次读取 `PRISM_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG`。命令名、查询语法、JSON 字段及查询输出在各语言下通用。[语言代码与本地化指南](docs/i18n/README.md) · [v0.2.0 多语言版本说明](docs/i18n/release-v0.2.0.md)

~~~sh
# 生成精确大小的脏日志，核对标量 oracle，并查看重复扫描的分布
prism-cli datagen --output /tmp/prism-dirty.ndjson --target-bytes 64MiB \
  --seed 0x505249534D5F5031 --dirty-ratio 0.15
prism-cli scan /tmp/prism-dirty.ndjson --engine auto --repeat 5 --verify-oracle --json --stats

# 生成包含 status、service、latency_ms 的有效 NDJSON，输出路径需为新文件
python3 scripts/generate_query_bench.py /tmp/prism-events.ndjson --bytes 67108864
prism-cli query '.status >= 500 and .service == "auth"' /tmp/prism-events.ndjson --stats | head -n 5
prism-cli query '.status >= 500 | stats(.latency_ms)' /tmp/prism-events.ndjson
prism-cli query 'exists(.service) | count' - < /tmp/prism-events.ndjson

# 在有可用适配器的机器上显式验证 WGSL
prism-cli scan /tmp/prism-events.ndjson --engine vulkan --batch-mb 32 --verify-oracle --stats
~~~

`scan` 统计有效引号、结构符、记录和文件结束时的词法状态。普通文件在映射期间须保持内容和长度稳定。`--threads 1` 强制 CPU 顺序执行，`--threads 0` 使用可用核。对管道输入，auto 使用双缓冲流式 SIMD。

`query` 支持嵌套对象路径、数值和字符串比较、`~=` 子串、`exists`、`raw ~=`、`and/or/not`、`count` 与 `stats(.path)`。数值聚合返回匹配行数、有效数值个数、和、最小值、最大值与均值。字符串按解码后的内容比较，raw 按原始字节匹配。无效 JSON 可由 raw 匹配，其字段比较结果为未知。[查询语义与测试](docs/bench-p4.md)

`--stats` 写入 stderr。stdout 可直接交给下游工具。面板报告输入字节数、页大小、块与余数、实际后端、路由原因、分阶段时间以及处理速率。文件和流均可使用，stdin 的映射时间显示 N/A。面板速率按内核加求值归约时间计算，竞品报告另用完整进程墙钟计时。

直接在 Rust 中构造查询 AST 的调用者，需要用 `Segment::Key` 或 `Segment::Index` 表示每一层字段路径。文本查询继续通过 `prism_query::parse` 解析。

## 数据怎样经过硬件

~~~mermaid
flowchart TD
    A["普通文件 mmap 或 stdin"] --> B{"选择后端"}
    B --> S["1 · 标量 / 连续 oracle"]
    B --> V["2 · CPU SIMD / Rayon"]
    B --> M["3 · 统一内存 Metal"]
    B --> W["4 · WGSL / Vulkan"]
    S --> D["按输入顺序拼接词法状态"]
    V --> D
    M --> D
    W --> D
    D --> R["scan · 结构与记录统计"]
    D --> Q["query · 候选行精确求值"]
    Q --> O["原始行 / count / stats"]
~~~

| 后端 | 执行方式 |
| --- | --- |
| Scalar | 连续标量 oracle 提供独立参照。分块标量引擎与其他后端共享有序归约契约。 |
| CPU SIMD | 每 64 字节分类一次。NEON 或 AVX2 按运行时特性激活，缺少扩展时使用可移植路径。Rayon 线程独立扫描物理块，主线程按块序归约。 |
| 原生 Metal | 将页对齐的只读 mmap 直接挂载到统一内存设备。每个 16 KiB 分片先计算线程内掩码，再在工作组中传播转义和引号奇偶状态。 |
| WGSL | Linux / Windows 选择 Vulkan。一个工作组用 128 个调用处理 16 KiB 分片，每个调用处理两个 64 字节块。每块用一对 u32 掩码表示 64 个字节的位置，在线程内和工作组内分两级传播奇偶。两个预分配上传槽将 CPU 填充与 GPU 计算重叠。macOS 可用同一份着色器走 wgpu Metal 适配器。 |

文件输入的默认 GPU 探测阈值为 64 MiB。Apple Silicon 上，至少有 4 个可用 CPU 核且未把线程数限制在 4 以下时，4 GiB 以内优先使用 SIMD。此策略借鉴 P3 在 M5 Pro 上的实测范围，其他型号可按自己的负载覆盖阈值。可用 `--gpu-threshold-mb` 覆盖。Linux 和 Windows 的 auto 只选择硬件 Vulkan 适配器，只有 CPU 软件驱动时回退 SIMD。显式 `--engine vulkan` 允许 Lavapipe，在 macOS 上通过 wgpu 的 Metal 后端运行相同 WGSL。[路由校准数据](docs/bench-p3.md)

查询粗筛以 16 KiB 分片为单位。`or` 只保留两个分支共有的锚点，`not` 放弃正向锚点。含反斜杠的分片和跨分片的记录进入精确求值，避免因转义拼写或锚点截断漏掉结果。执行器按窗口有序写出，数值聚合只保存局部统计量，分组计数额外保存每个不同的键。[P4 全命中内存测量](docs/bench-p4.md)

## 1 GiB 性能演进

实测机器为 Apple M5 Pro，18 核 CPU、20 核 GPU、48 GiB 统一内存，macOS 27.3，页大小 16,384 字节。脏日志使用 SplitMix64 种子 `0x505249534D5F5031` 和脏数据比例 0.15。标准业务日志使用同一种子生成 11,335,727 条有效记录。下面给出各阶段原始报告中的中位数；前三阶段的扫描核心耗时不含进程启动，查询与外部工具的墙钟耗时包含启动、解析和写出。

| 阶段 | 1 GiB 工作负载 | 计时范围 | 中位 ms | GB/s | GiB/s |
| --- | --- | --- | ---: | ---: | ---: |
| [P1](docs/bench-p1.md) | 单线程标量扫描脏日志 | 扫描核心 | 834.744 | 1.2863 | 1.1980 |
| [P2](docs/bench-p2.md) | 18 线程 NEON 扫描脏日志 | 扫描核心 | 7.750 | 138.5526 | 129.0371 |
| [P3](docs/bench-p3.md) | 原生 Metal 零拷贝扫描脏日志 | 扫描核心 | 17.326 | 61.9733 | 57.7171 |
| P3 | 同轮多核 NEON 扫描脏日志 | 扫描核心 | 9.204 | 116.6651 | 108.6528 |
| [P4](docs/bench-p4.md) | auto 输出稀有事件，0.197% 命中 | 全进程 | 145.959 | 7.3565 | 6.8512 |
| P4 | auto 复合条件计数 | 全进程 | 246.987 | 4.3474 | 4.0488 |
| P4 | auto 错误日志延迟聚合 | 全进程 | 249.342 | 4.3063 | 4.0106 |
| [v0.1.0](docs/bench-v0.1.0.md) | WGSL 脏日志，wgpu-Metal | 扫描核心 | 30.701 | 34.9743 | 32.5724 |
| v0.1.0 | auto 扫描脏日志 | 全进程 | 34.895 | 30.7710 | 28.6577 |
| v0.1.0 | WGSL 扫描脏日志 | 全进程 | 88.371 | 12.1505 | 11.3160 |
| v0.1.0 | auto 输出 auth 错误日志 | 全进程 | 285.021 | 3.7672 | 3.5085 |
| v0.1.0 | jq 输出相同结构化结果 | 全进程 | 13376.513 | 0.0803 | 0.0748 |
| v0.1.0 | rg 状态码正则输出 | 全进程 | 204.173 | 5.2590 | 4.8978 |
| v0.1.0 | auto 聚合错误日志延迟 | 全进程 | 266.453 | 4.0298 | 3.7530 |
| v0.1.0 | jq 流式聚合相同数值 | 全进程 | 21772.647 | 0.0493 | 0.0459 |
| v0.1.0 | wc -l 统计标准日志物理换行 | 全进程 | 627.184 | 1.7120 | 1.5944 |

W1 区分物理换行和字符串感知的记录边界。W2 将状态码 ≥500 且服务为 auth 的原始记录按序写出。rg 的正则仅筛状态码，覆盖更多行。W3 对状态码 ≥500 的记录计算延迟统计。每个后端的每轮输出都与独立参考值核验。[所有后端和竞品逐轮读数](docs/bench-v0.1.0.md)

## 复现与交付

~~~sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --release
./scripts/bench_competitors.sh --runs 3 --wgpu
./scripts/pack_review.sh
~~~

竞品脚本生成标准和脏日志各 1 GiB，在独立进程中测量可用后端及 wc、jq、rg，并在退出时清理临时文件。缺失工具或适配器显示 N/A。`--wgpu` 要求有可用适配器，省略该参数可在纯 CPU 主机运行。P1–P4 的命令和不同规模的实测结果见各自报告。

CI 矩阵覆盖 Apple Silicon macOS、x86_64 与 ARM64 Linux、x86_64 Windows。每个作业检查格式、运行 Clippy 与 release 测试，并试运行同一归档里的两个命令。macOS 要求原生 Metal 和 wgpu 取得设备，Linux 使用 Mesa Lavapipe 强制运行 WGSL 对拍，Windows 在有可用适配器时运行 WGSL。macOS runner 可通过仓库变量 `PRISM_MACOS_RUNNER` 选择。[CI 配置](.github/workflows/ci.yml)

推送版本标签后，Release 工作流收集四个作业已测试的原生归档，为 macOS 与 Linux 提供 `.tar.gz`，为 Windows 提供 `.zip`，并生成和核对 SHA256SUMS。v0.1.0 的已发布资产覆盖 Apple Silicon macOS 和 x86_64 Linux。[已发布版本](https://github.com/BoyongTang/prism-scan/releases) · [Release 配置](.github/workflows/release.yml) · [MIT 许可证](LICENSE)
