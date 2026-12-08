# prism-scan 阶段一标量扫描基准

在 Apple M5 Pro 上连续扫描同一份 1,073,741,824 字节语料，三次均与连续 oracle 的七项语义统计完全一致。按扫描核心耗时计算，中位有效带宽为 **1.286312397 GB/s（1.197971773 GiB/s）**。

## 测试环境

| 项目 | 实测环境 |
| --- | --- |
| 开始时间 | 2026-12-08 23:59:14 CST (+0800) |
| 机器 | Mac17,8，Apple M5 Pro，arm64 |
| 核心与内存 | 18 个物理核，18 个逻辑核，48 GiB 内存 |
| 操作系统 | macOS 27.3（26C60） |
| 虚拟页大小 | CLI 报告 16384 字节，与 `sysctl -n hw.pagesize` 一致 |
| 工具链 | `rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)`，`cargo 1.100.1 (3acc79c0c 2026-11-05) (Homebrew)` |
| Release 配置 | opt-level 3，fat LTO，1 个 codegen unit，debug 1，panic abort |

## 运行方法

```sh
cargo build --release
./target/release/prism-cli datagen --output /tmp/prism_p1_bench.ndjson --target-bytes 1GiB --seed 0x505249534D5F5031 --dirty-ratio 0.15
for run in 1 2 3; do
    ./target/release/prism-cli scan /tmp/prism_p1_bench.ndjson --verify-oracle
done
rm /tmp/prism_p1_bench.ndjson
```

生成完成后连续启动三个独立的扫描进程，保留系统自然页缓存状态。每个进程使用一个扫描线程，调用顺序预读提示，按默认 16 MiB 宏块扫描。每轮处理 64 个页对齐物理块，尾部残页 0 字节。输入由已完成写入的文件建立私有只读映射，扫描期间保持文件内容及长度稳定。

## 三次实测

| 轮次 | scan_ms | total_ms | oracle_ms | GB/s | GiB/s | oracle |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | 872.890292 | 879.026542 | 1043.388417 | 1.230099399 | 1.145619340 | 通过 |
| 2 | 834.744209 | 840.608167 | 1009.569000 | 1.286312397 | 1.197971773 | 通过 |
| 3 | 824.509125 | 829.928250 | 1018.547667 | 1.302280098 | 1.212842854 | 通过 |

`scan_ms` 从进入 `ScalarEngine::scan_plan` 前计至其返回，包含布局检查、分块扫描和归约。`total_ms` 从打开输入前计至同一个扫描终点，包含映射、顺序预读提示和建块。`oracle_ms` 单独度量随后执行的连续扫描。有效带宽用文件字节数除以核心扫描秒数，再分别除以 10⁹ 和 2³⁰。三次 `scan_ms` 的中位数为 **834.744209 ms**。

## release 二进制标准输出

数据生成

```text
output=/tmp/prism_p1_bench.ndjson bytes=1073741824 seed=0x505249534d5f5031 dirty_ratio=0.15
```

第 1 次

```text
page_size=16384
file_bytes=1073741824
physical_chunks=64
scan_ms=872.890292
total_ms=879.026542
GB/s=1.230099399
GiB/s=1.145619340
oracle_verified=true
oracle_ms=1043.388417
bytes_scanned=1073741824
chunks_processed=64
tail_residue_bytes=0
clean_quotes=78379240
structural_chars=60016721
record_newlines=6798688
records=6798688
unclosed_string_at_eof=false
trailing_backslash_carry_at_eof=false
```

第 2 次

```text
page_size=16384
file_bytes=1073741824
physical_chunks=64
scan_ms=834.744209
total_ms=840.608167
GB/s=1.286312397
GiB/s=1.197971773
oracle_verified=true
oracle_ms=1009.569000
bytes_scanned=1073741824
chunks_processed=64
tail_residue_bytes=0
clean_quotes=78379240
structural_chars=60016721
record_newlines=6798688
records=6798688
unclosed_string_at_eof=false
trailing_backslash_carry_at_eof=false
```

第 3 次

```text
page_size=16384
file_bytes=1073741824
physical_chunks=64
scan_ms=824.509125
total_ms=829.928250
GB/s=1.302280098
GiB/s=1.212842854
oracle_verified=true
oracle_ms=1018.547667
bytes_scanned=1073741824
chunks_processed=64
tail_residue_bytes=0
clean_quotes=78379240
structural_chars=60016721
record_newlines=6798688
records=6798688
unclosed_string_at_eof=false
trailing_backslash_carry_at_eof=false
```
