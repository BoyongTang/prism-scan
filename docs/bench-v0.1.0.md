# v0.1.0 · 跨后端与外部工具基准

实测时间 2026-12-09T01:51:38+08:00。Apple M5 Pro, 48.0 GiB RAM, macOS 27.3, arm64, page 16384 B。
构建工具链为 rustc 1.100.1 (20ddd0171 2026-11-25) (Homebrew)，release 二进制 SHA-256 为 `f06cde538921924dd3bb7188163a105b5b96feca0df792bfea5b0ceab63a3e18`。

本机工具为 wc（/usr/bin/wc），rg（ripgrep 16.0.0），jq（jq-1.8.2）。
跨平台着色器设备报告为 `adapter=Apple M5 Pro adapter_backend=metal adapter_is_software=false`。

两份输入各 1,073,741,824 字节，种子 `0x505249534d5f5031`。标准输入由字段生成器生成，含 11,335,727 条合法记录；脏输入使用 CLI 的六模板生成器和 0.15 脏数据比例。脏输入有 7,817,276 个物理 LF，标量连续 oracle 识别出 6,798,688 条逻辑记录。

计时单位为独立进程从启动至退出的墙钟时间，含设备初始化、文件映射、计算和 stdout 写入本地临时文件。计时前分别用标量连续 oracle 校验两个输入，保留系统自然页缓存。各轮轮换起始命令，每次输出校验在计时外进行。GB/s 和 GiB/s 均用完整输入字节数除以中位时间。

| 负载 | 工具或引擎 | 已核验计数 | 各轮耗时（ms） | 中位 ms | GB/s | GiB/s |
| --- | --- | ---: | --- | ---: | ---: | ---: |
| W1 valid | wc | 11,335,727 | 656.269 / 632.796 / 663.315 | 656.269 | 1.6361 | 1.5238 |
| W1 valid | auto | 11,335,727 | 34.471 / 35.824 / 35.551 | 35.551 | 30.2031 | 28.1289 |
| W1 valid | scalar | 11,335,727 | 77.282 / 78.492 / 77.999 | 77.999 | 13.7662 | 12.8207 |
| W1 valid | simd | 11,335,727 | 47.868 / 35.027 / 35.682 | 35.682 | 30.0919 | 28.0252 |
| W1 valid | metal | 11,335,727 | 185.533 / 142.071 / 132.834 | 142.071 | 7.5578 | 7.0388 |
| W1 valid | vulkan | 11,335,727 | 103.159 / 92.600 / 91.266 | 92.600 | 11.5955 | 10.7992 |
| W1 dirty | wc | 7,817,276 | 693.296 / 721.511 / 685.043 | 693.296 | 1.5487 | 1.4424 |
| W1 dirty | auto | 6,798,688 | 35.217 / 36.201 / 36.499 | 36.201 | 29.6605 | 27.6235 |
| W1 dirty | scalar | 6,798,688 | 78.168 / 96.036 / 80.976 | 80.976 | 13.2599 | 12.3493 |
| W1 dirty | simd | 6,798,688 | 33.909 / 37.035 / 36.193 | 36.193 | 29.6674 | 27.6299 |
| W1 dirty | metal | 6,798,688 | 139.972 / 135.559 / 135.772 | 135.772 | 7.9084 | 7.3653 |
| W1 dirty | vulkan | 6,798,688 | 97.280 / 90.909 / 93.417 | 93.417 | 11.4941 | 10.7047 |
| W2 valid | jq | 426,259 | 13647.663 / 13429.593 / 13394.657 | 13429.593 | 0.0800 | 0.0745 |
| W2 valid | rg | 1,700,751 | 212.646 / 215.224 / 207.894 | 212.646 | 5.0494 | 4.7027 |
| W2 valid | auto | 426,259 | 291.826 / 269.470 / 282.825 | 282.825 | 3.7965 | 3.5358 |
| W2 valid | scalar | 426,259 | 320.084 / 303.959 / 325.937 | 320.084 | 3.3546 | 3.1242 |
| W2 valid | simd | 426,259 | 280.498 / 268.339 / 278.397 | 278.397 | 3.8569 | 3.5920 |
| W2 valid | metal | 426,259 | 521.423 / 458.209 / 471.358 | 471.358 | 2.2780 | 2.1215 |
| W2 valid | vulkan | 426,259 | 649.241 / 524.988 / 525.081 | 525.081 | 2.0449 | 1.9045 |
| W3 valid | jq | 1,700,751 | 22344.471 / 22159.324 / 22155.665 | 22159.324 | 0.0485 | 0.0451 |
| W3 valid | auto | 1,700,751 | 254.980 / 279.318 / 274.200 | 274.200 | 3.9159 | 3.6470 |
| W3 valid | scalar | 1,700,751 | 291.863 / 308.424 / 300.905 | 300.905 | 3.5684 | 3.3233 |
| W3 valid | simd | 1,700,751 | 258.488 / 265.012 / 262.010 | 262.010 | 4.0981 | 3.8166 |
| W3 valid | metal | 1,700,751 | 442.326 / 458.830 / 452.553 | 452.553 | 2.3726 | 2.2097 |
| W3 valid | vulkan | 1,700,751 | 488.486 / 499.962 / 504.899 | 499.962 | 2.1476 | 2.0002 |

## 负载和判定

- W1 中 wc 计物理 LF，Prism 还识别被字符串包住的换行并统计结构符。每轮扫描的七项词法结果均与独立连续 oracle 相同。两个文件各引擎的实际后端如下。

| 输入 | auto | scalar | simd | metal | vulkan |
| --- | --- | --- | --- | --- | --- |
| W1 valid | simd-neon | scalar | simd-neon | metal | wgpu-metal |
| W1 dirty | simd-neon | scalar | simd-neon | metal | wgpu-metal |

- W2 查询 `.status >= 500 and .service == "auth"`。生成器独立记录 426,259 条预期命中及有序输出 SHA-256 `043aa7b97e5d0b8dc600e84bfda6d507c64574e49e512029498ee01da83177d6`。对 jq 与每个 Prism 后端逐次校验行数和摘要，忽略行尾的 JSON 空白。rg 的正则仅约束状态码，在本数据集中命中所有服务的 1,700,751 条记录。
- W3 查询 `.status >= 500 | stats(.latency_ms)`，jq 以 reduce inputs 流式聚合。匹配数和有效数均为 1,700,751，sum 为 888,364,979，min 为 51，max 为 994。每轮还以 1e-12 相对容差校验均值。

- W2 valid 的 jq / Prism auto 中位耗时比为 47.48×。
- W3 valid 的 jq / Prism auto 中位耗时比为 80.81×。

## WGSL 脏输入核心扫描

在同一映射上重复五次，包含主机填充、设备拷贝、着色器执行、回读及归约。各轮 scan_ms 为 [65.5065, 33.032834, 30.848542, 30.76475, 31.134834]，中位 31.134834 ms，34.4868 GB/s / 32.1184 GiB/s。五轮均通过 oracle。

~~~text
prism stats
input_source=mmap page_size=16384 input_bytes=1073741824 physical_chunks=64 tail_residue_bytes=0 geometry=scan_plan
backend=wgpu-metal selection_reason=explicit wgpu/WGSL request batch_mb=32 repeat=5
adapter=Apple M5 Pro adapter_backend=metal adapter_is_software=false
mmap_ms=5.116792 sieve_or_kernel_ms=190.837338 eval_reduce_ms=0.450122 io_write_ms=0.025708 total_ms=1207.950084
input_records=6798688 matched_records=N/A
GB/s=28.066184370 GiB/s=26.138671087 M_records/s=177.708669455 rate_scope=kernel_plus_eval_reduce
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
