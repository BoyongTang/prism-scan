# 阶段三 · 多核 SIMD 与 Metal 零拷贝扫描

## 结果

16 MiB 时，Metal 的中位核心扫描耗时为 0.834 ms，SIMD 为 1.454 ms。到 64 MiB，领先者转为 SIMD，并在 256 MiB、1 GiB 和 4 GiB 保持领先。这五个采样点没有出现随文件增大而由多核 SIMD 转为 Metal 领先的区间。

| 输入 | 实际后端 | 主机线程数 | 五轮中位 scan_ms | 五轮 total_ms | GB/s | GiB/s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 16MiB | simd-neon | 1 | 1.454250 | 7.991875 | 11.536679 | 10.744370 |
| 16MiB | metal | 1 | 0.833666 | 78.079208 | 20.124625 | 18.742518 |
| 64MiB | simd-neon | 18 | 1.697208 | 10.332291 | 39.540742 | 36.825186 |
| 64MiB | metal | 1 | 2.806833 | 52.176083 | 23.909105 | 22.267089 |
| 256MiB | simd-neon | 18 | 2.957833 | 18.382042 | 90.754095 | 84.521337 |
| 256MiB | metal | 1 | 5.506250 | 89.659584 | 48.751048 | 45.402951 |
| 1GiB | simd-neon | 18 | 9.203625 | 62.917750 | 116.665099 | 108.652841 |
| 1GiB | metal | 1 | 17.325875 | 212.906958 | 61.973310 | 57.717143 |
| 4GiB | simd-neon | 18 | 67.899500 | 431.581750 | 63.254771 | 58.910596 |
| 4GiB | metal | 1 | 128.716000 | 1310.871834 | 33.367781 | 31.076168 |

16 MiB 只有 1 个物理宏块，CPU 使用 1 个线程。该档 Metal/CPU 中位带宽比为 1.744。64 MiB 档有 4 个宏块，表中 18 是 Rayon 线程池容量。Metal 的 1 是主机提交线程数。计入初始化的五轮总耗时，16 MiB 档 SIMD 为 7.992 ms，Metal 为 78.079 ms。CLI 默认的 64 MiB 自动路由阈值属于软件策略，这组比较为每次运行显式指定了后端。

## 环境与计时

本轮测量于上海时间 2026-12-09T01:25:16+08:00 开始，2026-12-09T01:25:35+08:00 结束。机器为 Apple M5 Pro（Mac17,8），统一内存 48 GiB，逻辑 CPU 18 个，macOS 27.3（26C60）。release CLI 实测虚拟页大小为 16384 字节，五档结果均与 `getconf PAGESIZE` 一致。

本次使用正式 P3 的 release 二进制。调用 Metal NoCopy 接口前，程序逐批校验起始地址和非零长度，要求二者同时对齐系统虚拟页和 16 KiB 分片，批次长度还须在设备允许的上限以内。二进制 SHA-256 为 `3f0d663effacc83882a91e4d7e3c5bca51808234e682004634ccb81b7f00b85e`。测量环境的默认编译器为 `rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)`。

各档按表格顺序运行，每档都从相同种子独立生成指定字节数，在同一文件上先运行 SIMD、再运行 Metal。每个后端单独启动一次进程，复用同一文件映射执行五轮。保留操作系统自然页缓存，运行顺序可能影响首次扫描。

`scan_ms` 覆盖引擎扫描和有序归约，Metal 还包含 GPU 提交、等待和读取摘要。有效带宽按输入字节数除以中位耗时计算，GB 采用十进制，GiB 采用二进制。`total_ms` 为打开文件、建立映射、初始化引擎及完成五次扫描的进程内耗时。五轮结束后，各进程运行一次连续 oracle，逐轮比较七项语义统计。每档的 SIMD 与 Metal 输出也逐字段比较了这七项，十份输出均记录了 `oracle_verified=true`。每档完成后立即删除该档输入。

## 复现命令

```sh
set -eu
cargo build --release --locked
work=$(mktemp -d /tmp/prism-p3-bench.XXXXXX)
trap 'rm -f "$work/input.ndjson"; rmdir "$work"' 0
for size in 16MiB 64MiB 256MiB 1GiB 4GiB; do
  ./target/release/prism-cli datagen --output "$work/input.ndjson" --target-bytes "$size" --seed 0x505249534D5F5031 --dirty-ratio 0.15
  for engine in simd metal; do
    ./target/release/prism-cli scan "$work/input.ndjson" --engine "$engine" --threads 0 --batch-mb 256 --repeat 5 --verify-oracle --json
  done
  rm "$work/input.ndjson"
done
```

## 原始 CLI 输出

**16MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":16777216,"physical_chunks":1,"scan_ms":1.454250,"total_ms":7.991875,"GB/s":11.536679388,"GiB/s":10.744369950,"oracle_verified":true,"oracle_ms":19.426125,"bytes_scanned":16777216,"chunks_processed":1,"tail_residue_bytes":0,"clean_quotes":1167840,"structural_chars":894272,"record_newlines":101041,"records":101041,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[2.017667,1.450292,1.449791,1.454250,1.467542],"scan_ms_min":1.449791,"scan_ms_median":1.454250,"scan_ms_max":2.017667,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**16MiB · metal**

```json
{"page_size":16384,"file_bytes":16777216,"physical_chunks":1,"scan_ms":0.833666,"total_ms":78.079208,"GB/s":20.124625450,"GiB/s":18.742517987,"oracle_verified":true,"oracle_ms":19.763542,"bytes_scanned":16777216,"chunks_processed":1,"tail_residue_bytes":0,"clean_quotes":1167840,"structural_chars":894272,"record_newlines":101041,"records":101041,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[5.940292,1.291667,0.833666,0.822167,0.787791],"scan_ms_min":0.787791,"scan_ms_median":0.833666,"scan_ms_max":5.940292,"selection_reason":"explicit Metal request","batch_mb":256}
```

**64MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":67108864,"physical_chunks":4,"scan_ms":1.697208,"total_ms":10.332291,"GB/s":39.540742207,"GiB/s":36.825185835,"oracle_verified":true,"oracle_ms":77.730458,"bytes_scanned":67108864,"chunks_processed":4,"tail_residue_bytes":0,"clean_quotes":4895886,"structural_chars":3748199,"record_newlines":424498,"records":424498,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[2.874791,1.659625,1.747000,1.697208,1.631750],"scan_ms_min":1.631750,"scan_ms_median":1.697208,"scan_ms_max":2.874791,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**64MiB · metal**

```json
{"page_size":16384,"file_bytes":67108864,"physical_chunks":4,"scan_ms":2.806833,"total_ms":52.176083,"GB/s":23.909104674,"GiB/s":22.267088922,"oracle_verified":true,"oracle_ms":72.884417,"bytes_scanned":67108864,"chunks_processed":4,"tail_residue_bytes":0,"clean_quotes":4895886,"structural_chars":3748199,"record_newlines":424498,"records":424498,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[8.885458,5.256917,2.806833,1.987834,1.979125],"scan_ms_min":1.979125,"scan_ms_median":2.806833,"scan_ms_max":8.885458,"selection_reason":"explicit Metal request","batch_mb":256}
```

**256MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":268435456,"physical_chunks":16,"scan_ms":2.957833,"total_ms":18.382042,"GB/s":90.754094636,"GiB/s":84.521337073,"oracle_verified":true,"oracle_ms":327.643167,"bytes_scanned":268435456,"chunks_processed":16,"tail_residue_bytes":0,"clean_quotes":19433540,"structural_chars":14878443,"record_newlines":1685304,"records":1685304,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[6.465375,2.197750,3.077708,2.957833,2.347500],"scan_ms_min":2.197750,"scan_ms_median":2.957833,"scan_ms_max":6.465375,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**256MiB · metal**

```json
{"page_size":16384,"file_bytes":268435456,"physical_chunks":16,"scan_ms":5.506250,"total_ms":89.659584,"GB/s":48.751047628,"GiB/s":45.402951192,"oracle_verified":true,"oracle_ms":299.800291,"bytes_scanned":268435456,"chunks_processed":16,"tail_residue_bytes":0,"clean_quotes":19433540,"structural_chars":14878443,"record_newlines":1685304,"records":1685304,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[28.762250,10.962209,5.506250,4.691584,4.362542],"scan_ms_min":4.362542,"scan_ms_median":5.506250,"scan_ms_max":28.762250,"selection_reason":"explicit Metal request","batch_mb":256}
```

**1GiB · simd-neon**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":9.203625,"total_ms":62.917750,"GB/s":116.665099241,"GiB/s":108.652840593,"oracle_verified":true,"oracle_ms":1218.782500,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[21.953375,9.595000,9.176333,8.758042,9.203625],"scan_ms_min":8.758042,"scan_ms_median":9.203625,"scan_ms_max":21.953375,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**1GiB · metal**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":17.325875,"total_ms":212.906958,"GB/s":61.973310093,"GiB/s":57.717142713,"oracle_verified":true,"oracle_ms":1309.573167,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[98.972292,17.036125,16.763292,17.688167,17.325875],"scan_ms_min":16.763292,"scan_ms_median":17.325875,"scan_ms_max":98.972292,"selection_reason":"explicit Metal request","batch_mb":256}
```

**4GiB · simd-neon**

```json
{"page_size":16384,"file_bytes":4294967296,"physical_chunks":256,"scan_ms":67.899500,"total_ms":431.581750,"GB/s":63.254770595,"GiB/s":58.910595807,"oracle_verified":true,"oracle_ms":5240.538666,"bytes_scanned":4294967296,"chunks_processed":256,"tail_residue_bytes":0,"clean_quotes":313854400,"structural_chars":240320602,"record_newlines":27231881,"records":27231881,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[138.466250,56.329667,67.899500,67.853083,82.014916],"scan_ms_min":56.329667,"scan_ms_median":67.899500,"scan_ms_max":138.466250,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**4GiB · metal**

```json
{"page_size":16384,"file_bytes":4294967296,"physical_chunks":256,"scan_ms":128.716000,"total_ms":1310.871834,"GB/s":33.367780975,"GiB/s":31.076167687,"oracle_verified":true,"oracle_ms":4885.413666,"bytes_scanned":4294967296,"chunks_processed":256,"tail_residue_bytes":0,"clean_quotes":313854400,"structural_chars":240320602,"record_newlines":27231881,"records":27231881,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[737.447417,127.948083,129.021958,128.716000,127.106375],"scan_ms_min":127.106375,"scan_ms_median":128.716000,"scan_ms_max":737.447417,"selection_reason":"explicit Metal request","batch_mb":256}
```
