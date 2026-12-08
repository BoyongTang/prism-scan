# prism-scan

prism-scan 在 NDJSON 日志中定界记录、筛选原始行并计算数值聚合。扫描器逐字节识别引号和反斜杠，字符串中的裸换行可以跨越 CPU 块、GPU 分片和 stdin 读取窗口。查询结果保留输入顺序。

## 从源码安装

需要 Rust 1.80 或更新版本、目标平台的 Rust 链接工具链。Linux 和 Windows 的 WGSL 路径需要系统 Vulkan 驱动，Apple Silicon 可以使用原生 Metal。WGSL 源码嵌入二进制，创建设备管线时由 Rust 的 wgpu/Naga 处理，无需安装 glslc。

~~~sh
cargo install --locked --path crates/prism-cli
prism-cli --help
~~~

## 扫描与查询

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
| WGSL | Linux / Windows 选择 Vulkan。每条逻辑通道用两个 u32 处理 64 字节。两个预分配上传槽将 CPU 填充与 GPU 计算重叠。macOS 可用同一份着色器走 wgpu Metal 适配器。 |

文件默认从 64 MiB 起尝试硬件 GPU，阈值可用 `--gpu-threshold-mb` 调整。只有软件 Vulkan 适配器时，auto 走 CPU，显式 `--engine vulkan` 可用于 Lavapipe 验证。查询先在分片上筛必选字节锚点和有效换行，再对候选记录做字段求值。跨分片的记录保留为候选，避免丢失被切开的键或字符串。

## 本机性能

下表各输入均为 1 GiB，机器为 Apple M5 Pro、18 个逻辑 CPU、48 GiB 统一内存，系统为 macOS 27.3，页大小 16,384 字节。P1–P3 使用同一 SplitMix64 种子 `0x505249534D5F5031` 和脏数据比例 0.15。P4–P5 使用业务字段生成器、相同种子和 11,335,727 条有效记录。扫描列给出核心计时，查询与竞品列给出整个进程的墙钟中位数。

| 阶段与工作负载 | 中位 ms | GB/s | GiB/s | 实测明细 |
| --- | ---: | ---: | ---: | --- |
| P1 · 单线程标量扫描 | 834.744 | 1.2863 | 1.1980 | [P1](docs/bench-p1.md) |
| P2 · 18 线程 NEON 扫描 | 7.750 | 138.5526 | 129.0371 | [P2 四组对照](docs/bench-p2.md) |
| P3 · 同批多核 NEON 扫描 | 7.802 | 137.6195 | 128.1682 | [P3 五档体积](docs/bench-p3.md) |
| P3 · 原生 Metal 零拷贝扫描 | 17.963 | 59.7744 | 55.6692 | [P3](docs/bench-p3.md) |
| P4 · 输出稀有事件，命中 0.197% | 286.030 | 3.7539 | 3.4961 | [P4 三类查询](docs/bench-p4.md) |
| P5 · WGSL 扫描，完整进程 | 93.351 | 11.5022 | 10.7123 | [发布版对照](docs/bench-v0.1.0.md) |
| P5 · 筛选并写出 auth 错误行 | 471.422 | 2.2777 | 2.1212 | [发布版对照](docs/bench-v0.1.0.md) |
| P5 · 按状态过滤并聚合延迟 | 434.272 | 2.4725 | 2.3027 | [发布版对照](docs/bench-v0.1.0.md) |

在这台机器上，多核 NEON 在 64 MiB、256 MiB、1 GiB 与 4 GiB 的核心扫描中均快于原生 Metal。默认阈值是路由策略，实际选择可从 `--stats` 查看。[五档尺寸与初始化成本](docs/bench-p3.md)

在业务语料上，prism 与 jq 写出的 426,259 条匹配记录内容和顺序一致。过滤写出的墙钟中位耗时分别为 471.422 ms 和 13,474.712 ms。数值聚合均覆盖 1,700,751 条记录，耗时分别为 434.272 ms 和 21,604.581 ms。ripgrep 的正则涵盖所有服务，命中 1,700,751 行。[逐轮读数、命令和校验方式](docs/bench-v0.1.0.md)

## 复现与交付

~~~sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --release
./scripts/bench_competitors.sh --runs 3 --wgpu
./scripts/pack_review.sh
~~~

竞品脚本依次运行已安装的 wc、ripgrep、jq 和 release CLI。它独立核对记录数、行内容与顺序、聚合值，并自动清理输入和输出。缺少的外部命令标为 N/A。在无可用 GPU 的主机运行竞品套件时可省略 `--wgpu`。各阶段报告附完整命令与计时范围。[外部工具实测](docs/bench-v0.1.0.md)

CI 在 Apple Silicon 和 Linux x86_64 上检查格式、Clippy 与 release 测试。Linux 指定 Mesa Lavapipe 并要求 WGSL 测试实际取得设备。macOS 显式运行原生 Metal oracle 对拍。GitHub 已退役原规格使用的 macos-14 镜像，工作流使用 macos-15 ARM64。[CI 工作流](.github/workflows/ci.yml) · [镜像退役记录](https://github.com/actions/runner-images/issues/13518)

本次 release 在 M5 Pro 上通过 56 项测试，在本机运行的 Linux x86_64 容器中通过 51 项测试。Linux 的 WGSL 对拍实际使用 Mesa llvmpipe，页大小 4,096 字节，auto 在该环境回退到 simd-portable。CI 还会分别检查 macOS 的 NEON 和 Linux 的 AVX2 后端名。Rust 1.80.0 已检查整个工作区的 macOS ARM64 与 Windows GNU x86_64 目标。使用 Rust 1.100.1 在 macOS 构建时，Cargo 对 wgpu 的间接依赖 block 0.1.6 给出未来兼容性提示，可用 `cargo report future-incompatibilities` 查看。

推送 v 开头的标签会触发 Release 工作流，分别生成 aarch64-apple-darwin 和 x86_64-unknown-linux-gnu 的 prism-cli 压缩包与 SHA256SUMS 清单。[Release 工作流](.github/workflows/release.yml) · [MIT 许可证](LICENSE)
