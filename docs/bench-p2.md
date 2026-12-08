# prism-scan 阶段二标量、SIMD 与多线程扫描基准

在 Apple M5 Pro 上，1 GiB 输入的单线程标量中位带宽为 **1.277100 GB/s**。使用 **simd-neon** 和 18 个线程后，中位带宽为 **138.552552 GB/s（129.037120 GiB/s）**，相对同批单线程标量为 **108.49×**。四个组合各扫描五次，二十次扫描的全部七项语义统计均通过连续标量 oracle 校验。

## 2×2 实测

| 实际后端 | 实际线程 | 最小 ms | 中位 ms | 最大 ms | 中位 GB/s | 中位 GiB/s | 相对本次单线程标量 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| scalar | 1 | 819.048333 | 840.765833 | 854.392167 | 1.277100 | 1.189392 | 1.00× |
| simd-neon | 1 | 93.003000 | 95.994042 | 131.234000 | 11.185505 | 10.417313 | 8.76× |
| scalar | 18 | 55.735375 | 56.037875 | 64.278250 | 19.161002 | 17.845074 | 15.00× |
| simd-neon | 18 | 7.625333 | 7.749708 | 20.860000 | 138.552552 | 129.037120 | 108.49× |

固定一个线程，SIMD 相对标量为 **8.76×**。固定后端，从一个线程增至 18 个线程，标量加速 **15.00×**，SIMD 加速 **12.39×**。所有倍率均为同一批次相应两组中位核心扫描耗时之比。阶段一同机单线程标量在三次独立进程扫描中的中位数为 834.744209 ms，本次在一次映射上重复五轮的中位数为 840.765833 ms。[阶段一原始报告](bench-p1.md)

## 环境与计时

| 项目 | 本次实测环境 |
| --- | --- |
| 矩阵开始时间 | 2026-12-09T00:46:13+08:00 |
| 硬件 | Apple M5 Pro，Mac17,8，arm64，18 个物理核，18 个逻辑核，48 GiB 内存 |
| 操作系统 | macOS 27.3（26C60） |
| 虚拟页大小 | CLI 实测 16384 字节，系统 `hw.pagesize` 同值 |
| 编译器与构建 | rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)，cargo 1.100.1 (3acc79c0c 2026-11-05) (Homebrew)。release，opt-level 3，fat LTO，1 个 codegen unit |
| 布局 | 1,073,741,824 字节，默认 16 MiB 宏块，64 个物理块，0 字节尾部残页 |

同一份文件按表中顺序交给四个进程，保留操作系统自然页缓存。每个进程打开一次映射，建立一次分块计划，准备该组合的执行器，随后五轮依次扫描完整文件。单线程走顺序路径，多线程复用同一个 Rayon 池。每轮计时包含布局检查、分片扫描与有序归约。`total_ms` 包含打开映射至第五轮完成的时间，oracle 在此后执行一次，逐轮核对各自保留的统计。

中位带宽以输入字节数除以五轮的中位扫描秒数，再分别除以 10⁹ 和 2³⁰。四组均得到 6,798,688 条记录、6,798,688 个有效换行、78,379,240 个有效引号和 60,016,721 个结构字符，与同种子阶段一语料的统计一致。表中绝对带宽反映本机缓存条件、此语料及当前编译配置。

## NEON 的 Prefix-XOR 选择

在同一台机器上用两份 release CLI 进行单线程对照。两者使用同一份源代码、依赖锁、NEON 分类器和 `scan_blocks`，修改点仅为 `neon.rs` 传给 `scan_blocks` 的前缀函数。PMULL 版调用 `prefix_xor`，shift 版调用 `bitmath::prefix_xor_64_portable`。使用相同种子、相同脏数据比例生成独立的 128 MiB 文件，两种二进制都使用 `--engine simd --threads 1 --repeat 5 --verify-oracle --json`。每轮对照均通过 oracle 校验。

| 启动顺序 | 前缀实现 | 五次核心扫描 ms（运行顺序） | 中位 ms |
| ---: | --- | --- | ---: |
| 1 | PMULL | 17.308541、11.895875、11.823292、11.832500、11.787875 | 11.832500 |
| 2 | shift | 31.489000、15.346792、14.014458、12.807291、12.076667 | 14.014458 |
| 3 | shift | 16.165083、11.395625、11.518083、11.478333、11.422500 | 11.478333 |
| 4 | PMULL | 16.558417、11.693125、11.662666、11.685833、11.702625 | 11.693125 |

交换启动顺序后，两种实现各有一组中位耗时较低。这次对照未观察到稳定的胜出者，正式的 NEON 内核沿用 PMULL。1 GiB 矩阵全部使用这一原生 ARM64 release 构建。

## 复现命令

```sh
cargo build --release
./target/release/prism-cli datagen --output /tmp/prism_p2_bench.ndjson --target-bytes 1GiB --seed 0x505249534D5F5031 --dirty-ratio 0.15
./target/release/prism-cli scan /tmp/prism_p2_bench.ndjson --engine scalar --threads 1 --repeat 5 --verify-oracle --json
./target/release/prism-cli scan /tmp/prism_p2_bench.ndjson --engine simd --threads 1 --repeat 5 --verify-oracle --json
./target/release/prism-cli scan /tmp/prism_p2_bench.ndjson --engine scalar --threads 0 --repeat 5 --verify-oracle --json
./target/release/prism-cli scan /tmp/prism_p2_bench.ndjson --engine simd --threads 0 --repeat 5 --verify-oracle --json
rm /tmp/prism_p2_bench.ndjson
```

## 二进制标准输出

```text
output=/tmp/prism_p2_bench.ndjson bytes=1073741824 seed=0x505249534d5f5031 dirty_ratio=0.15
```

**scalar，1 线程**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":840.765833,"total_ms":4188.508333,"GB/s":1.277099737,"GiB/s":1.189391815,"oracle_verified":true,"oracle_ms":1117.769125,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"scalar","backend":"scalar","threads":1,"threads_used":1,"repeat":5,"scan_ms_runs":[854.392167,826.555333,819.048333,840.765833,842.271792],"scan_ms_min":819.048333,"scan_ms_median":840.765833,"scan_ms_max":854.392167}
```

**simd-neon，1 线程**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":95.994042,"total_ms":535.617750,"GB/s":11.185504867,"GiB/s":10.417313191,"oracle_verified":true,"oracle_ms":1078.068417,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":1,"threads_used":1,"repeat":5,"scan_ms_runs":[131.234000,93.003000,114.441750,95.994042,95.607375],"scan_ms_min":93.003000,"scan_ms_median":95.994042,"scan_ms_max":131.234000}
```

**scalar，18 线程**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":56.037875,"total_ms":295.735041,"GB/s":19.161001805,"GiB/s":17.845073533,"oracle_verified":true,"oracle_ms":1060.590958,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"scalar","backend":"scalar","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[64.278250,58.242583,55.970958,55.735375,56.037875],"scan_ms_min":55.735375,"scan_ms_median":56.037875,"scan_ms_max":64.278250}
```

**simd-neon，18 线程**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":7.749708,"total_ms":56.702875,"GB/s":138.552552432,"GiB/s":129.037119850,"oracle_verified":true,"oracle_ms":1016.448542,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[20.860000,7.644875,7.749708,7.625333,7.842167],"scan_ms_min":7.625333,"scan_ms_median":7.749708,"scan_ms_max":20.860000}
```
