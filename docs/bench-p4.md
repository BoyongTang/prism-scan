# 阶段四 · 1 GiB 查询与聚合

实测于 2026-12-09T01:07:37+08:00，Apple M5 Pro，48 GiB 统一内存，macOS 27.3，页大小 16384 字节，release 构建。输入是 1,073,741,824 字节的有效 UTF-8 NDJSON，共 11,335,727 条记录。固定种子 0x505249534D5F5031。使用 query 工作负载生成器，其顶层字段包括 status、service、latency_ms、level 和 event。前三阶段的脏日志扫描语料用于词法索引，两种语料的吞吐应分别比较。

| 工作负载 | 命中记录 | 命中率 | 三次端到端 ms（运行顺序） | 中位 ms | GB/s | GiB/s | stdout 字节 |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| Q1 · 稀有事件行输出 | 22,384 | 0.197% | 772.676 / 282.433 / 286.030 | 286.030 | 3.7539 | 3.4961 | 2,293,262 |
| Q2 · 复合条件计数 | 1,700,751 | 15.003% | 415.073 / 464.862 / 509.399 | 464.862 | 2.3098 | 2.1512 | 8 |
| Q3 · 条件数值聚合 | 1,700,751 | 15.003% | 406.930 / 410.185 / 418.488 | 410.185 | 2.6177 | 2.4379 | 112 |

三次独立进程均使用默认 auto 策略和同一份 mmap 文件。1 GiB 超过默认 64 MiB GPU 阈值，本机使用统一内存 Metal 做锚点筛选和记录定界，CPU 并行执行精确字段比较，按原始顺序写入本地临时文件。墙钟计时从启动 release CLI 到退出，覆盖映射、着色器初始化、筛选、求值、聚合和输出。各轮复用自然页缓存。带宽为输入字节数除以中位墙钟秒数。

生成器独立累计标准答案。Q1 的 stdout 逐字节 SHA-256 为 `2700275782bcde4388503e1d9836b5d3cc5fe6b1d109e7b126d4d36dc4ee27b9`，三次均与生成时计算的摘要相等。Q2 与源记录数值条件的计数一致。Q3 的 matched_records 和 numeric_count 均为 1,700,751，sum 为 888,364,979，min 为 51，max 为 994。三次 mean 均与 sum / numeric_count 核对。

## 复现

```sh
cargo build --release
dir=$(mktemp -d)
python3 scripts/generate_query_bench.py "$dir/query.ndjson"
for round in 1 2 3; do
./target/release/prism-cli query '.event == "payment_error"' "$dir/query.ndjson" --engine auto > "$dir/result"
./target/release/prism-cli query '.status >= 500 and .latency_ms > 50 | count' "$dir/query.ndjson" --engine auto > "$dir/result"
./target/release/prism-cli query '.level == "error" | stats(.latency_ms)' "$dir/query.ndjson" --engine auto > "$dir/result"
done
rm "$dir/query.ndjson" "$dir/result"
rmdir "$dir"
```

## 查询语义

字段比较按 JSON 类型求值。缺失字段和非数值字段参与数值比较时返回 false，包括 `!=`。exists 对存在且值为 null 的键返回 true。字符串比较使用解码后的 Unicode 文本，raw 搜索记录的原始字节。无效 JSON 记录可以匹配 raw。其字段谓词为未知，取反仍未知，只有复合条件最终明确为真才输出。聚合只纳入匹配记录中的有效数值。空数值集的 min、max、mean 输出 null。
