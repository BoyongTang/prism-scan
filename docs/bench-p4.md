# 阶段四 · 1 GiB NDJSON 查询与聚合

在 Apple M5 Pro 上，对 11,335,727 条记录运行 `query`。默认 `auto` 选择 `simd-neon`，稀有事件原文输出为 **7.356 GB/s**，复合条件计数为 **4.347 GB/s**，数值聚合为 **4.306 GB/s**。这些带宽以独立进程从启动到完成写出的墙钟时间计算。

## 三类负载与校验

| 负载 | 查询 | 生成时独立累计的答案 |
| --- | --- | --- |
| Q1 稀有事件原文输出 | `.event == "payment_error"` | 22,384 行，占 0.197%，共 2,293,262 字节 |
| Q2 复合条件计数 | `.status >= 500 and .latency_ms > 50 \| count` | 1,700,751 行，占 15.003% |
| Q3 数值聚合 | `.level == "error" \| stats(.latency_ms)` | 匹配数和有效数均为 1,700,751，sum 为 888,364,979，min 为 51，max 为 994，mean 为 522.3368847056389 |

所有 27 次运行都核验了结果。Q1 的完整输出 SHA-256 为 `2700275782bcde4388503e1d9836b5d3cc5fe6b1d109e7b126d4d36dc4ee27b9`，与生成器依照输入顺序逐行累积的摘要一致。Q2 逐字节校验计数文本，Q3 逐字段校验 JSON 聚合，均值采用 `1e-9` 相对容差。另用 `--engine metal` 在同一份 1 GiB 数据上执行了三个查询，也通过以上校验。

## 实测矩阵

| 负载 | CLI 引擎 | 第 1 / 2 / 3 轮墙钟耗时（ms） | 中位 ms | GB/s | GiB/s |
| --- | --- | --- | ---: | ---: | ---: |
| Q1 | `auto` | 170.214750 / 143.245167 / 145.959125 | 145.959125 | 7.3565 | 6.8512 |
| Q1 | `simd` | 190.824667 / 139.206000 / 142.023875 | 142.023875 | 7.5603 | 7.0411 |
| Q1 | `scalar` | 287.105458 / 252.415875 / 269.379958 | 269.379958 | 3.9860 | 3.7122 |
| Q2 | `auto` | 261.514250 / 246.811375 / 246.986584 | 246.986584 | 4.3474 | 4.0488 |
| Q2 | `simd` | 260.075958 / 251.316625 / 249.698958 | 251.316625 | 4.2725 | 3.9790 |
| Q2 | `scalar` | 295.901458 / 283.499500 / 281.513042 | 283.499500 | 3.7875 | 3.5273 |
| Q3 | `auto` | 248.786917 / 249.341833 / 249.947125 | 249.341833 | 4.3063 | 4.0106 |
| Q3 | `simd` | 253.447500 / 251.032042 / 263.790750 | 253.447500 | 4.2365 | 3.9456 |
| Q3 | `scalar` | 292.435875 / 287.473958 / 296.307041 | 292.435875 | 3.6717 | 3.4196 |

- **环境**　Mac17,8，Apple M5 Pro，18 个 CPU 核，20 个 GPU 核，48 GiB 统一内存。macOS 27.3（26C60），arm64，虚拟页大小 16,384 字节。编译器为 Homebrew rustc 1.100.1（20ddd0171），release 二进制 SHA-256 为 `64e1583acdedee5e83366a5969ed864f876788cd24e3490f2c6c5f93b468b521`。
- **输入**　合成的有效 UTF-8 NDJSON，1,073,741,824 字节，种子 `0x505249534D5F5031`。生成器以种子的低 32 位初始化 LCG，使稀有事件、错误状态和延迟都有可独立检验的答案。前三阶段使用的脏日志用于词法扫描，此处的吞吐包含逐行过滤或聚合的成本。
- **计时**　上海时间 2026-12-09 01:36:13 至 01:36:22。三个引擎均使用默认 `--threads 0`，包括标量粗筛引擎。每组启动三个独立进程，轮换各引擎的执行次序，保留自然页缓存。每次计时覆盖进程启动、映射、线程池、粗筛、精确求值及写到本机临时文件。结果校验在计时结束后执行。带宽分母为中位时间，GB 取 10⁹ 字节，GiB 取 2³⁰ 字节。
- **实际路由**　计时前对三种引擎执行 `scan --verify-oracle --json`，均得到 11,335,727 条记录。文件 `scan` 和 `query` 共用调度器。1 GiB 时 `auto` 与显式 `simd` 均选择 NEON，它们的差异反映本轮波动。显式 `scalar` 用标量进行分片粗筛，三组均在 CPU 上并行精确求值。

阶段三在同一机器测得，1 GiB 的 SIMD 和 Metal 词法扫描核心中位带宽分别为 116.665099 和 61.973310 GB/s。16 MiB 时 Metal 核心较快，但计入初始化后 SIMD 总耗时更短。到 4 GiB 的五个实测点均由 SIMD 在进程内总耗时上领先。因此本机默认在 ≤4 GiB 时选择 SIMD。超过实测范围沿用规格的 GPU 探测策略，其他机器的默认阈值为 64 MiB。`--gpu-threshold-mb` 可显式覆盖，文件查询可用 `--engine` 直接选取后端。[阶段三原始测量](bench-p3.md)

## 全量命中输出的内存

使用 `raw ~= ""` 令所有记录命中，分别将 64 MiB 和 1 GiB 输入完整写入管道。消费者按顺序逐字节比较源文件和 stdout，两档均相等。1 GiB 输入与输出的 SHA-256 同为 `bce2e677c8ccbfd77c4cabd581ca8e51a0ca74a69e9494d1cf48ac8ff6a21413`。

| 输入和输出大小 | 采样数 | 扣除只读输入映射后的 RSS 采样范围（MiB） | 独立进程峰值 RSS（MiB，含映射） | 独立进程峰值 footprint（MiB） |
| --- | ---: | ---: | ---: | ---: |
| 64 MiB | 7 | 15.766–16.281 | 80.109 | 13.797 |
| 1 GiB | 9 | 15.703–16.688 | 1040.984 | 15.095 |

在固定输出进度暂停查询进程，从 `proc_pid_rusage` 读取 RSS，同时从 `vmmap -pages` 取该文件只读映射的实际驻留页数，按 16,384 字节/页扣除。1 GiB 组输出到 1,008 MiB 时，RSS 为 1032.6875 MiB，输入映射已驻留 1016 MiB，差值为 **16.6875 MiB**。表中差值取自离散快照，快照之间的瞬时峰值未知。后两列为另一个进程连续运行、输出到 `/dev/null` 时由 macOS `/usr/bin/time -l` 记录的全程峰值，footprint 使用 Darwin 自身的内存记账口径。

文件执行器每轮处理 8 MiB，分片内用 16 位偏移记录相邻命中的连续区间。主线程按位置写入 8 MiB 的 `BufWriter` 后释放窗口。跨窗记录在原映射上借用切片；stdin 使用两个 8 MiB 读缓冲，并保留尚未读完的单条记录，因此流输入的额外空间取决于最长记录。聚合只合并各分片的计数、和及极值。

## 正确性与复现

锚点规划对 `and` 取必选项并集，对 `or` 只取交集，对 `not` 返回空集。带转义歧义的字面量不作为原始字节锚点。含反斜杠的分片以及跨分片的记录都进入精确求值，以兼容 JSON 键和值的等价转义拼写。字段路径和字符串比较直接读取输入切片。测试分配计数器在嵌套路径、重复键、Unicode 代理对与数值聚合的逐行求值上记录到 0 次堆分配。

数值比较要求字段存在且类型为数值，含 `!=` 在内的六种比较对缺失或其他类型均返回 false。`exists(.key)` 在键存在且值为 null 时返回 true。损坏记录的字段谓词为未知，只有整体条件能明确为真时才输出，例如原始字节匹配的 `raw` 分支。空数值集的 min、max、mean 输出 null。

macOS release 全工作区 61 项通过，包括 10,000 组对照 `serde_json::Value` 的查询语料。每组都包含完整 16 KiB 分片，同时经过 Scalar、SIMD 和真实 Metal。Linux x86_64、4 KiB 页、Rust 1.80.1 的 release 测试通过 53 项，覆盖 Metal 不可用时的回退。两个平台 Clippy 零警告。命令中的 `PRISM_REQUIRE_METAL=1` 用于要求本机必须有可用 Metal 设备。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
# 在有 Metal 设备的 macOS 上强制执行 GPU 查询对拍
PRISM_REQUIRE_METAL=1 cargo test --release -p prism-query --test query_oracle
cargo build --release --locked
```

以下命令从仓库根目录运行。计时脚本输出每次墙钟纳秒数、分组中位数、实际后端和数据校验结果。macOS 内存脚本输出每次采样使用的系统计数与映射明细。

```sh
set -eu
work=$(mktemp -d /tmp/prism-p4-bench.XXXXXX)
trap 'rm -f "$work/events.ndjson" "$work/small.ndjson" "$work/expected.json"; rmdir "$work"' EXIT
python3 scripts/generate_query_bench.py "$work/events.ndjson" \
  --bytes 1073741824 --seed 0x505249534D5F5031 > "$work/expected.json"
python3 scripts/bench_query.py "$work/events.ndjson" "$work/expected.json" --runs 3

# 全命中内存测量（macOS）
python3 scripts/generate_query_bench.py "$work/small.ndjson" \
  --bytes 67108864 --seed 0x505249534D5F5031 > /dev/null
python3 scripts/profile_query_memory.py "$work/small.ndjson"
python3 scripts/profile_query_memory.py "$work/events.ndjson"
```
