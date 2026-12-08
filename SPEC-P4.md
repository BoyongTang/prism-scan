# `prism-scan` 阶段四工程规格书（SPEC-P4.md）

- **目标版本标签**：`v0.1.0-p4`（基于 `v0.1.0-p3` 增量演进）
- **阶段定位**：NDJSON 查询与聚合前端（`prism-query`）、硬件字面量锚点筛（GPU Metal / CPU SIMD）+ 零堆分配精确字段求值器（两阶段延迟物化架构），以及基于文件大小与输入源的自适应硬件调度器

---

## 1. 阶段工程目标与架构选型

### 1.1 核心目标
将前三个阶段打磨出的几十 GB/s 硬件词法扫描底座，升级为开发者日常可直接用来检索、过滤与聚合多 GB NDJSON 日志的实用查询引擎（`prism-cli query "<QUERY>" <PATH>`），在保持零误报、零漏报（与 `serde_json` 逐行解析神谕严格等价）的前提下，消除非命中记录的解析与堆分配开销。

### 1.2 两阶段延迟物化（Two-Stage Late Materialization）架构
不在 GPU 着色器内硬写完整递归 JSON 语法树解析器，而是采用工业界高性能列式/日志引擎标准的两阶段协同流水线：
1. **第一阶段：硬件记录定界与字面量锚点粗筛（Hardware Sieve）**：
   - 查询编译器从 AST 中提取**必选无转义 ASCII 字节锚点集**（`AnchorSet`，最多 4 个锚点，每个最长 16 字节，例如查询 `.status >= 500 and .service == "auth"` 可提取必选键锚点 `"\"status\""`、`"\"service\""` 与值锚点 `"\"auth\""`；对于 `or` 分支仅提取各分支交集中的公共锚点；若字符串含潜在 JSON 转义歧义则不提取为硬筛锚点，从而从代数上保证**零假阴性 / 零漏报**）。
   - GPU Metal 内核（新增筛选入口 `sieve_tiles_kernel`）或 CPU SIMD 内核在一次扫描中同时判定每个 `16 KiB` 分片是否包含全部必选锚点、统计分片有效记录换行，并对跨 `16 KiB` 分片边界处可能被截断锚点的首尾边界记录无条件置为候选（`boundary_passthrough = true`），彻底避免跨分片锚点漏检。
   - 直接跳过未命中必选锚点的整块 `16 KiB` 分片（在高选择率日志查询中通常可跳过绝大部分分片）。
2. **第二阶段：零堆分配精确切片求值与并行聚合/输出（Exact Span Evaluator）**：
   - 对存活分片及跨宏块缝合行（复用 `prism-core::seam`），按字符串感知的有效换行符（`nl & !in_string`）切出单条 NDJSON 记录 `&[u8]`。
   - 使用零堆分配字节游标（仅在遇到含 `\` 转义的字符串比较时使用栈上短缓冲或流式解码器比对 `\uXXXX` / `\"` / `\\` 等标准 JSON 转义）直接定位目标嵌套路径字段并求值谓词。
   - **行提取输出模式**：各 `rayon` 工作线程在线程局部缓冲拼接命中记录的原 `mmap` 切片引用或分块缓冲，按原始文件顺序确定性写入 `8 MiB` `BufWriter<StdoutLock>`。
   - **统计聚合模式**：各工作线程在寄存器/栈上维护局部聚合器（`count / sum / min / max`），最后主线程合并输出，全程 `O(1)` 内存占用。

---

## 2. 查询语法规格（`crates/prism-query`）

### 2.1 完整语法定义
查询字符串形式为：`[FILTER_EXPR] [| AGG_EXPR]`（允许仅传 `FILTER_EXPR`、仅传 `| AGG_EXPR` 如 `| count`，或两者组合 `FILTER_EXPR | AGG_EXPR`；空白查询报错 `PrismError::QueryParse`）。

1. **字段路径（`FieldPath`）**：以 `.` 开头，支持多级嵌套对象键访问，如 `.status`、`.http.request.method`（标识符支持 `[A-Za-z0-9_-]+`，或双引号包裹的任意键名 `."x-trace-id"`）。
2. **原子谓词（`Predicate`）**：
   - 字符串比较：`.path == "lit"`、`.path != "lit"`、`.path ~= "substr"`（字段为 JSON 字符串且解码后包含子串 `"substr"`）
   - 数值比较（自动兼容 JSON 整数 `i64` 与浮点数 `f64`）：`.path == NUM`、`!=`、`>`、`>=`、`<`、`<=`（字段缺失或非 JSON 数值类型时统一求值为 `false`；其中 `!=` 在字段存在且值不等于目标数时为 `true`，字段缺失时为 `false`，须与第 4 节参考神谕严格对齐并在文档写明）
   - 字面布尔与空值：`.path == true`、`.path == false`、`.path == null`、`.path != null`
   - 存在性断言：`exists(.path)`（路径在当前 JSON 对象中存在，即使其值为 `null` 也返回 `true`）
   - 原始行快速子串：`raw ~= "substr"`（当前记录原始 UTF-8 字节包含 `"substr"`）
3. **布尔组合与优先级**（由高到低）：
   - 括号 `( EXPR )`
   - 一元取反 `not EXPR`（或 `!EXPR`）
   - 逻辑与 `EXPR and EXPR`（或 `&&`）
   - 逻辑或 `EXPR or EXPR`（或 `||`）
4. **聚合管道（`AGG_EXPR`）**：
   - `count`：统计命中记录总数。
   - `stats(.path)`：针对命中记录中 `.path` 为合法 JSON 数值的条目，一次扫描计算 `matched_records`（命中过滤条件的总行数）、`numeric_count`、`sum`、`min`、`max`、`mean`（当 `numeric_count == 0` 时 `min/max/mean` 输出 `null`）。

---

## 3. 目录增量与自适应硬件调度规格

### 3.1 新增与扩展模块

~~~text
prism-scan/
├── Cargo.toml                     # 新增 crates/prism-query；dev-dependencies 新增 serde_json 仅用于对拍神谕！
├── SPEC-P4.md
├── docs/
│   └── bench-p4.md                # 阶段四多场景查询与聚合实测报告
└── crates/
    ├── prism-query/               # [新增] 查询前端、锚点提取编译器与零分配 JSON 切片求值器
    │   ├── Cargo.toml             # 生产依赖严禁引入 serde_json（仅 [dev-dependencies] 允许用 serde_json 做神谕）
    │   ├── src/
    │   │   ├── lib.rs
    │   │   ├── ast.rs             # Expr、Predicate、AggSpec、FieldPath 定义
    │   │   ├── lexer_parser.rs    # 手写递归下降解析器（带精确列号错误提示）
    │   │   ├── planner.rs         # AnchorSet 提取（含 not/or 安全性推导）与执行计划生成
    │   │   ├── json_eval.rs       # 零堆分配 JSON 对象路径游标、转义字符串流式解码与数值比较
    │   │   └── executor.rs        # 串联 GPU/SIMD 分片粗筛 + 并行精确求值 + 保序流式写出/聚合
    │   └── tests/
    │       └── query_oracle.rs    # 与 serde_json::Value 参考神谕的 proptest 端到端对拍
    ├── prism-hal-simd/            # 扩展分片级 AnchorSet 快速向量子串筛与记录换行位图输出
    ├── prism-hal-metal/           # 扩展 kernel.metal：新增分片级 AnchorSet 并行字节匹配筛内核
    └── prism-cli/                 # 新增 `prism-cli query <QUERY> [PATH]`（支持文件 mmap 与 stdin 流回退）
~~~

### 3.2 自适应调度器（`AdaptiveDispatcher`）
在 `prism-cli query` 与 `prism-cli scan` 的 `--engine auto` 模式下，按以下确定性决策树路由：
1. 若输入来自标准输入管道（`PATH` 省略或为 `"-"`）：走双缓冲 `8 MiB` 块流式读取 + 多核 `SimdEngine`（无需落盘临时文件）。
2. 若输入为常规落盘文件：
   - 读取 `file_len`。默认 GPU 启用阈值 `DEFAULT_GPU_THRESHOLD_BYTES = 64 * 1024 * 1024`（64 MiB，可根据阶段三 `docs/bench-p3.md` 实测交叉点微调默认值，并支持 `--gpu-threshold-mb` 覆盖）。
   - 当 `file_len >= gpu_threshold` 且当前平台 GPU 引擎可用时，路由至 `MetalEngine`（协同 `SimdEngine` 处理残页与存活分片精筛）。
   - 当 `file_len < gpu_threshold` 或无可用 GPU 时，直接路由至多核 `SimdEngine`，省去 GPU 管线唤醒开销。

---

## 4. 强制测试矩阵与阶段四门禁

1. **解析器与锚点提取安全性单测**：
   - 验证 `not (.service == "auth")` 绝不会错误提取 `"auth"` 作为正向必选筛除锚点！
   - 验证 `(.service == "auth") or (.service == "billing")` 仅提取公共键 `"\"service\""` 而不会把 `"auth"` 当作必选锚点误杀 `"billing"` 行！
   - 验证含转义字符如 `.msg == "line1\nline2"` 或 `.msg ~= "quote\"here"` 时自动禁用不安全的原始字面量锚点，确保 100% 召回。
2. **跨 `16 KiB` 分片边界锚点截断专项测试**：
   - 构造必选锚点 `"\"payment_error\""` 恰好有一半字节落在 `offset 16380..16384`、另一半落在 `16384..16395` 的记录，验证 GPU Metal 与 CPU SIMD 粗筛均不会漏掉该跨界记录。
3. **`serde_json` 神谕万级对拍（`query_oracle.rs`）**：
   - 在 `[dev-dependencies]` 中编写基于 `serde_json::from_slice::<serde_json::Value>` 的 80 行参考神谕求值器；利用 `proptest` 随机生成包含嵌套对象、转义引号、`\u4e2d\u6587` Unicode 转义、负数/浮点数、`null`、缺失字段及畸形损坏 JSON 行（损坏 JSON 行在非 `raw ~=` 谓词下安全跳过而不崩溃）的 NDJSON 文本与随机复合查询表达式，强制校验 `prism-query`（分别在 Scalar、SIMD、Metal 粗筛后端下）的行输出与 `stats` 聚合值同神谕完全一致（浮点 `sum/mean` 允许 `1e-9` 相对误差）。
4. **阶段四实测报告（`docs/bench-p4.md`）**：
   - 在 `1 GiB` 合成数据集上实测三类典型负载的耗时与吞吐：
     - 负载 Q1（高选择率小于 1% 命中）：过滤特定稀有错误并输出匹配行
     - 负载 Q2（中等选择率约 15% 命中 + 复合数值条件）：`.status >= 500 and .latency_ms > 50 | count`
     - 负载 Q3（数值聚合）：`.level == "error" | stats(.latency_ms)`
