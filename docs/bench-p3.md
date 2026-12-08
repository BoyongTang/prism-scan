# 阶段三 · Metal 零拷贝与多核 SIMD

按默认 16 MiB 宏块测试，Metal 仅在 16 MiB 的核心扫描中领先。该文件只产生一个宏块，CPU 自动走单线程。到 64 MiB 时领先者已变为 SIMD，且 SIMD 在 256 MiB、1 GiB 和 4 GiB 均保持领先。五个采样点未出现随文件增大而由多核 SIMD 转为 Metal 领先的交叉点。

## 环境与计时

实测于 2026-12-09T01:01:17+08:00，Apple M5 Pro，48 GiB 统一内存，18 个逻辑 CPU，macOS 27.3，虚拟页 16384 字节。使用 `rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)` 的 workspace release 配置。CPU 选择运行时 SIMD 和 Rayon 自动线程数。Metal 直接挂载整批页对齐映射，默认每批最多 256 MiB，最多两个命令缓冲区在途。

每个体积使用相同种子从头生成，先 SIMD 后 Metal，每种后端启动一个进程，在同一映射上重复五次。保留系统自然页缓存。`scan_ms` 包括一次完整的扫描与 CPU 归约，Metal 路径还包括派发、等待及读取摘要。`total_ms` 为该进程从打开文件到五轮全部结束的墙钟耗时，包含初始化。oracle 于计时后运行并核对五轮结果。每个输入的七项语义统计也在两个后端间逐项核对。

| 文件大小 | 后端 | 中位 scan_ms | 五轮 total_ms | 中位 GB/s | 中位 GiB/s |
| --- | --- | ---: | ---: | ---: | ---: |
| 16MiB | simd-neon | 1.867959 | 10.341083 | 8.981576 | 8.364745 |
| 16MiB | metal | 0.789917 | 70.437542 | 21.239214 | 19.780559 |
| 64MiB | simd-neon | 1.522292 | 9.320125 | 44.084094 | 41.056512 |
| 64MiB | metal | 2.812667 | 49.301000 | 23.859513 | 22.220903 |
| 256MiB | simd-neon | 2.158584 | 16.379041 | 124.357197 | 115.816665 |
| 256MiB | metal | 4.556792 | 78.676209 | 58.908867 | 54.863158 |
| 1GiB | simd-neon | 7.802250 | 57.379791 | 137.619510 | 128.168157 |
| 1GiB | metal | 17.963250 | 192.498542 | 59.774363 | 55.669214 |
| 4GiB | simd-neon | 44.102625 | 269.221292 | 97.385752 | 90.697549 |
| 4GiB | metal | 103.703833 | 1176.640791 | 41.415704 | 38.571380 |

GPU 路由的 64 MiB 是软件的选择策略。若关心这台机器的全文件扫描速度，可用显式引擎复现表中的比较。五轮总耗时也显示，16 MiB 时 Metal 的初始化成本超过核心扫描节省的时间。

## 复现

```sh
cargo build --release
work=$(mktemp -d)
for size in 16MiB 64MiB 256MiB 1GiB 4GiB; do
  ./target/release/prism-cli datagen --output "$work/input.ndjson" --target-bytes "$size" --seed 0x505249534D5F5031 --dirty-ratio 0.15
  for engine in simd metal; do
    ./target/release/prism-cli scan "$work/input.ndjson" --engine "$engine" --threads 0 --batch-mb 256 --repeat 5 --verify-oracle --json
  done
  rm "$work/input.ndjson"
done
rmdir "$work"
```

## CLI 实测记录

**16MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":16777216,"physical_chunks":1,"scan_ms":1.867959,"total_ms":10.341083,"GB/s":8.981576148,"GiB/s":8.364744622,"oracle_verified":true,"oracle_ms":19.560125,"bytes_scanned":16777216,"chunks_processed":1,"tail_residue_bytes":0,"clean_quotes":1167840,"structural_chars":894272,"record_newlines":101041,"records":101041,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[2.747083,1.873084,1.867959,1.826792,1.860458],"scan_ms_min":1.826792,"scan_ms_median":1.867959,"scan_ms_max":2.747083,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**16MiB · metal**

```json
{"page_size":16384,"file_bytes":16777216,"physical_chunks":1,"scan_ms":0.789917,"total_ms":70.437542,"GB/s":21.23921374,"GiB/s":19.780559223,"oracle_verified":true,"oracle_ms":16.429958,"bytes_scanned":16777216,"chunks_processed":1,"tail_residue_bytes":0,"clean_quotes":1167840,"structural_chars":894272,"record_newlines":101041,"records":101041,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[4.41075,0.764334,0.855584,0.789917,0.716417],"scan_ms_min":0.716417,"scan_ms_median":0.789917,"scan_ms_max":4.41075,"selection_reason":"explicit Metal request","batch_mb":256}
```

**64MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":67108864,"physical_chunks":4,"scan_ms":1.522292,"total_ms":9.320125,"GB/s":44.084094247,"GiB/s":41.056512154,"oracle_verified":true,"oracle_ms":64.814292,"bytes_scanned":67108864,"chunks_processed":4,"tail_residue_bytes":0,"clean_quotes":4895886,"structural_chars":3748199,"record_newlines":424498,"records":424498,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[2.70975,1.528584,1.520667,1.522292,1.50375],"scan_ms_min":1.50375,"scan_ms_median":1.522292,"scan_ms_max":2.70975,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**64MiB · metal**

```json
{"page_size":16384,"file_bytes":67108864,"physical_chunks":4,"scan_ms":2.812667,"total_ms":49.301,"GB/s":23.859512697,"GiB/s":22.220902794,"oracle_verified":true,"oracle_ms":65.283084,"bytes_scanned":67108864,"chunks_processed":4,"tail_residue_bytes":0,"clean_quotes":4895886,"structural_chars":3748199,"record_newlines":424498,"records":424498,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[9.107166,2.51425,2.812667,2.964875,2.74975],"scan_ms_min":2.51425,"scan_ms_median":2.812667,"scan_ms_max":9.107166,"selection_reason":"explicit Metal request","batch_mb":256}
```

**256MiB · simd-neon**

```json
{"page_size":16384,"file_bytes":268435456,"physical_chunks":16,"scan_ms":2.158584,"total_ms":16.379041,"GB/s":124.357197126,"GiB/s":115.816664999,"oracle_verified":true,"oracle_ms":270.018375,"bytes_scanned":268435456,"chunks_processed":16,"tail_residue_bytes":0,"clean_quotes":19433540,"structural_chars":14878443,"record_newlines":1685304,"records":1685304,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[6.188542,2.172916,2.142166,2.158584,2.136709],"scan_ms_min":2.136709,"scan_ms_median":2.158584,"scan_ms_max":6.188542,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**256MiB · metal**

```json
{"page_size":16384,"file_bytes":268435456,"physical_chunks":16,"scan_ms":4.556792,"total_ms":78.676209,"GB/s":58.908867466,"GiB/s":54.863158116,"oracle_verified":true,"oracle_ms":270.313125,"bytes_scanned":268435456,"chunks_processed":16,"tail_residue_bytes":0,"clean_quotes":19433540,"structural_chars":14878443,"record_newlines":1685304,"records":1685304,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[25.73625,4.53875,4.556792,4.9125,4.521041],"scan_ms_min":4.521041,"scan_ms_median":4.556792,"scan_ms_max":25.73625,"selection_reason":"explicit Metal request","batch_mb":256}
```

**1GiB · simd-neon**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":7.80225,"total_ms":57.379791,"GB/s":137.619510269,"GiB/s":128.168156621,"oracle_verified":true,"oracle_ms":1009.903542,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[21.230042,7.486083,7.80225,7.790792,7.810541],"scan_ms_min":7.486083,"scan_ms_median":7.80225,"scan_ms_max":21.230042,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**1GiB · metal**

```json
{"page_size":16384,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":17.96325,"total_ms":192.498542,"GB/s":59.77436288,"GiB/s":55.669213533,"oracle_verified":true,"oracle_ms":1026.494,"bytes_scanned":1073741824,"chunks_processed":64,"tail_residue_bytes":0,"clean_quotes":78379240,"structural_chars":60016721,"record_newlines":6798688,"records":6798688,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[88.101375,16.816458,19.2625,16.743584,17.96325],"scan_ms_min":16.743584,"scan_ms_median":17.96325,"scan_ms_max":88.101375,"selection_reason":"explicit Metal request","batch_mb":256}
```

**4GiB · simd-neon**

```json
{"page_size":16384,"file_bytes":4294967296,"physical_chunks":256,"scan_ms":44.102625,"total_ms":269.221292,"GB/s":97.385751891,"GiB/s":90.697549182,"oracle_verified":true,"oracle_ms":4268.588709,"bytes_scanned":4294967296,"chunks_processed":256,"tail_residue_bytes":0,"clean_quotes":313854400,"structural_chars":240320602,"record_newlines":27231881,"records":27231881,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"simd","backend":"simd-neon","threads":0,"threads_used":18,"repeat":5,"scan_ms_runs":[79.090917,44.102625,49.629209,44.060083,30.275917],"scan_ms_min":30.275917,"scan_ms_median":44.102625,"scan_ms_max":79.090917,"selection_reason":"explicit SIMD request","batch_mb":256}
```

**4GiB · metal**

```json
{"page_size":16384,"file_bytes":4294967296,"physical_chunks":256,"scan_ms":103.703833,"total_ms":1176.640791,"GB/s":41.415704432,"GiB/s":38.571380481,"oracle_verified":true,"oracle_ms":4288.013667,"bytes_scanned":4294967296,"chunks_processed":256,"tail_residue_bytes":0,"clean_quotes":313854400,"structural_chars":240320602,"record_newlines":27231881,"records":27231881,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"metal","backend":"metal","threads":0,"threads_used":1,"repeat":5,"scan_ms_runs":[716.849375,103.703833,108.199625,97.458792,97.002417],"scan_ms_min":97.002417,"scan_ms_median":103.703833,"scan_ms_max":716.849375,"selection_reason":"explicit Metal request","batch_mb":256}
```
