# v0.1.0 · 跨后端与外部工具基准

实测时间 2026-12-09T02:23:23+08:00。Apple M5 Pro, 48.0 GiB RAM, macOS 27.3, arm64, page 16384 B。
构建工具链为 rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)，release 二进制 SHA-256 为 `58a155eff99b7ebf577a37d07c4fd80fcd95245725dc7232e2c7e3a520a82607`。

本机工具为 wc（/usr/bin/wc），rg（ripgrep 16.0.0），jq（jq-1.8.2）。
跨平台着色器设备报告为 `adapter=Apple M5 Pro adapter_backend=metal adapter_is_software=false`。

两份输入各 1,073,741,824 字节，种子 `0x505249534d5f5031`。标准输入由字段生成器生成，含 11,335,727 条合法记录；脏输入使用 CLI 的六模板生成器和 0.15 脏数据比例。脏输入有 7,817,276 个物理 LF，标量连续 oracle 识别出 6,798,688 条逻辑记录。

计时单位为独立进程从启动至退出的墙钟时间，含设备初始化、文件映射、计算和 stdout 写入本地临时文件。计时前分别用标量连续 oracle 校验两个输入，保留系统自然页缓存。各轮轮换起始命令，每次输出校验在计时外进行。GB/s 和 GiB/s 均用完整输入字节数除以中位时间。

| 负载 | 工具或引擎 | 已核验计数 | 各轮耗时（ms） | 中位 ms | GB/s | GiB/s |
| --- | --- | ---: | --- | ---: | ---: | ---: |
| W1 valid | wc | 11,335,727 | 603.195 / 627.184 / 684.227 | 627.184 | 1.7120 | 1.5944 |
| W1 valid | auto | 11,335,727 | 34.772 / 34.338 / 35.648 | 34.772 | 30.8795 | 28.7588 |
| W1 valid | scalar | 11,335,727 | 79.186 / 75.767 / 78.143 | 78.143 | 13.7407 | 12.7970 |
| W1 valid | simd | 11,335,727 | 35.952 / 34.345 / 33.210 | 34.345 | 31.2634 | 29.1163 |
| W1 valid | metal | 11,335,727 | 127.279 / 132.595 / 133.332 | 132.595 | 8.0979 | 7.5418 |
| W1 valid | vulkan | 11,335,727 | 87.695 / 89.592 / 88.911 | 88.911 | 12.0766 | 11.2472 |
| W1 dirty | wc | 7,817,276 | 741.582 / 696.689 / 704.569 | 704.569 | 1.5240 | 1.4193 |
| W1 dirty | auto | 6,798,688 | 35.550 / 34.406 / 34.895 | 34.895 | 30.7710 | 28.6577 |
| W1 dirty | scalar | 6,798,688 | 83.040 / 80.810 / 77.930 | 80.810 | 13.2872 | 12.3747 |
| W1 dirty | simd | 6,798,688 | 35.525 / 36.536 / 34.564 | 35.525 | 30.2253 | 28.1495 |
| W1 dirty | metal | 6,798,688 | 126.958 / 128.356 / 125.391 | 126.958 | 8.4575 | 7.8766 |
| W1 dirty | vulkan | 6,798,688 | 87.967 / 88.371 / 90.137 | 88.371 | 12.1505 | 11.3160 |
| W2 valid | jq | 426,259 | 13376.513 / 13483.620 / 13312.527 | 13376.513 | 0.0803 | 0.0748 |
| W2 valid | rg | 1,700,751 | 204.173 / 208.155 / 202.002 | 204.173 | 5.2590 | 4.8978 |
| W2 valid | auto | 426,259 | 288.474 / 283.656 / 285.021 | 285.021 | 3.7672 | 3.5085 |
| W2 valid | scalar | 426,259 | 325.202 / 325.750 / 312.192 | 325.202 | 3.3018 | 3.0750 |
| W2 valid | simd | 426,259 | 287.017 / 283.925 / 273.480 | 283.925 | 3.7818 | 3.5221 |
| W2 valid | metal | 426,259 | 455.469 / 460.900 / 447.564 | 455.469 | 2.3574 | 2.1955 |
| W2 valid | vulkan | 426,259 | 521.105 / 535.267 / 492.369 | 521.105 | 2.0605 | 1.9190 |
| W3 valid | jq | 1,700,751 | 22039.758 / 21708.967 / 21772.647 | 21772.647 | 0.0493 | 0.0459 |
| W3 valid | auto | 1,700,751 | 266.453 / 267.108 / 264.132 | 266.453 | 4.0298 | 3.7530 |
| W3 valid | scalar | 1,700,751 | 334.562 / 324.150 / 312.261 | 324.150 | 3.3125 | 3.0850 |
| W3 valid | simd | 1,700,751 | 266.493 / 280.721 / 260.691 | 266.493 | 4.0292 | 3.7525 |
| W3 valid | metal | 1,700,751 | 452.242 / 433.332 / 430.600 | 433.332 | 2.4779 | 2.3077 |
| W3 valid | vulkan | 1,700,751 | 487.219 / 476.459 / 475.509 | 476.459 | 2.2536 | 2.0988 |

## 负载和判定

- W1 中 wc 计物理 LF，Prism 还识别被字符串包住的换行并统计结构符。每轮扫描的七项词法结果均与独立连续 oracle 相同。两个文件各引擎的实际后端如下。

| 输入 | auto | scalar | simd | metal | vulkan |
| --- | --- | --- | --- | --- | --- |
| W1 valid | simd-neon | scalar | simd-neon | metal | wgpu-metal |
| W1 dirty | simd-neon | scalar | simd-neon | metal | wgpu-metal |

- W2 查询 `.status >= 500 and .service == "auth"`。生成器独立记录 426,259 条预期命中及有序输出 SHA-256 `043aa7b97e5d0b8dc600e84bfda6d507c64574e49e512029498ee01da83177d6`。对 jq 与每个 Prism 后端逐次校验行数和摘要，忽略行尾的 JSON 空白。rg 的正则仅约束状态码，在本数据集中命中所有服务的 1,700,751 条记录。
- W3 查询 `.status >= 500 | stats(.latency_ms)`，jq 以 reduce inputs 流式聚合。匹配数和有效数均为 1,700,751，sum 为 888,364,979，min 为 51，max 为 994。每轮还以 1e-12 相对容差校验均值。

- W2 valid 的 jq / Prism auto 中位耗时比为 46.93×。
- W3 valid 的 jq / Prism auto 中位耗时比为 81.71×。

## WGSL 脏输入核心扫描

在同一映射上重复五次，包含主机填充、设备拷贝、着色器执行、回读及归约。各轮 scan_ms 为 [71.31225, 34.875625, 30.700875, 30.196708, 30.148209]，中位 30.700875 ms，34.9743 GB/s / 32.5724 GiB/s。五轮均通过 oracle。

~~~text
prism stats
input_source=mmap page_size=16384 input_bytes=1073741824 physical_chunks=64 tail_residue_bytes=0 geometry=scan_plan
backend=wgpu-metal selection_reason=explicit wgpu/WGSL request batch_mb=32 repeat=5
adapter=Apple M5 Pro adapter_backend=metal adapter_is_software=false
mmap_ms=4.611625 sieve_or_kernel_ms=196.777467 eval_reduce_ms=0.456200 io_write_ms=0.018625 total_ms=1368.747792
input_records=6798688 matched_records=N/A
GB/s=27.220044132 GiB/s=25.350641582 M_records/s=172.351102715 rate_scope=kernel_plus_eval_reduce
~~~

## 复现

~~~sh
./scripts/bench_competitors.sh --bytes 1073741824 --runs 3 --wgpu
~~~

以下为计时命令。VALID 和 DIRTY 分别指向临时标准数据集和脏数据集。

~~~sh
wc -l VALID
prism-cli scan VALID --engine auto --json
prism-cli scan VALID --engine scalar --json
prism-cli scan VALID --engine simd --json
prism-cli scan VALID --engine metal --json
prism-cli scan VALID --engine vulkan --json
wc -l DIRTY
prism-cli scan DIRTY --engine auto --json
prism-cli scan DIRTY --engine scalar --json
prism-cli scan DIRTY --engine simd --json
prism-cli scan DIRTY --engine metal --json
prism-cli scan DIRTY --engine vulkan --json
jq -c 'select(.status >= 500 and .service == "auth")' VALID
rg --no-config --color never --no-line-number --no-filename '"status":50[0-9]' VALID
prism-cli query '.status >= 500 and .service == "auth"' VALID --engine auto
prism-cli query '.status >= 500 and .service == "auth"' VALID --engine scalar
prism-cli query '.status >= 500 and .service == "auth"' VALID --engine simd
prism-cli query '.status >= 500 and .service == "auth"' VALID --engine metal
prism-cli query '.status >= 500 and .service == "auth"' VALID --engine vulkan
jq -n 'reduce inputs as $r
  ({matched_records:0, numeric_count:0, sum:0, min:null, max:null};
   if $r.status >= 500 then
     .matched_records += 1 | .numeric_count += 1 | .sum += $r.latency_ms |
     (if .min == null or $r.latency_ms < .min then .min = $r.latency_ms else . end) |
     (if $r.latency_ms > .max then .max = $r.latency_ms else . end)
   else . end)
  | .mean = (if .numeric_count > 0 then .sum / .numeric_count else null end)' VALID
prism-cli query '.status >= 500 | stats(.latency_ms)' VALID --engine auto
prism-cli query '.status >= 500 | stats(.latency_ms)' VALID --engine scalar
prism-cli query '.status >= 500 | stats(.latency_ms)' VALID --engine simd
prism-cli query '.status >= 500 | stats(.latency_ms)' VALID --engine metal
prism-cli query '.status >= 500 | stats(.latency_ms)' VALID --engine vulkan
~~~
