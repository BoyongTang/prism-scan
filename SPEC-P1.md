# `prism-scan` 阶段一工程规格书（SPEC-P1.md）

- **目标版本标签**：`v0.1.0-p1`
- **阶段定位**：零拷贝页对齐分块底座（`prism-core`）、确定性标量对拍裁判（`prism-scalar`）与可复现脏 NDJSON 生成及压测 CLI（`prism-cli`）
- **工具链基线**：Rust `edition = "2021"`（`rust-version = "1.80"`），支持 macOS（ARM64 16 KiB 页 / x86_64 4 KiB 页）与 Linux（x86_64 / ARM64 4 KiB–64 KiB 页）
- **许可证**：MIT

---

## 1. 阶段工程目标与非目标

### 1.1 核心目标
1. **为后续 GPU 零拷贝预留严格物理对齐契约**：在阶段一即按操作系统真实虚拟页大小（如 Apple Silicon 的 `16384` 字节、x86_64 的 `4096` 字节）切分宏块，确保所有主宏块满足“起始指针按页对齐、长度既是虚拟页整数倍也是 64 字节整数倍”，让阶段二（64 字节 SIMD）与阶段三（Metal `newBufferWithBytesNoCopy`）无需推翻底层内存布局。
2. **无数据依赖的跨块并行归约模型**：设计基于前向反斜杠回溯（`incoming_escape`）与双奇偶状态汇总（`ChunkRawSummary`）的分块归约协议，使任意跨块字符串、跨块连续反斜杠转义、字符串内嵌伪换行符（裸 `0x0A`）在分块独立扫描下的归约结果，与从字节 `0` 连续扫到文件末尾的单回路标量神谕（Contiguous Oracle）逐字段严格一致。
3. **跨块行缝合规划器**：提供面向完整记录提取的逻辑行切分与跨块碎片行缝合器（`seam`），覆盖单行跨越多页乃至多个宏块的极端场景，为阶段四谓词下推与记录输出打好基础。
4. **零随机外部依赖的可复现压测闭环**：内置确定性随机数生成器产出 GB 级对抗性脏 NDJSON 数据集，输出包含系统页大小、扫描耗时与有效带宽（`GB/s` 与 `GiB/s`）的阶段一基准报告 `docs/bench-p1.md`。

### 1.2 阶段一明确的非目标（严格禁止提前引入）
- **不引入手写 SIMD 内联指令**（禁止在阶段一使用 `std::arch`）。
- **不引入多线程并行库**（禁止引入 `rayon`，阶段一保持纯净的单核标量基准，便于阶段二精确衡量单核 SIMD 与多核扩展倍率）。
- **不引入任何 GPU / Metal / Vulkan 依赖**。
- **不实现 JSON 语法树构建或字段查询解析器**。

---

## 2. Workspace 目录结构与构建配置

### 2.1 标准目录布局

~~~text
prism-scan/
├── Cargo.toml
├── .gitignore
├── SPEC-P1.md
├── scripts/
│   └── pack_review.sh             # 一键打包源码与基准报告供阶段评审
├── docs/
│   └── bench-p1.md                # 阶段一真实运行产出的硬件与吞吐基准报告
└── crates/
    ├── prism-core/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── error.rs           # 统一错误类型 PrismError
    │       ├── mmap.rs            # 动态页大小探测、0 字节安全处理、mmap 与顺序预读提示
    │       ├── chunk.rs           # 页对齐 PhysicalChunk + TailResidue 规划与反向反斜杠探测
    │       ├── seam.rs            # 跨块逻辑行边界切分与超长跨块行缝合规划器
    │       └── stats.rs           # ScanStats、双奇偶 ChunkRawSummary 归约器与 ChunkKernel Trait
    ├── prism-scalar/
    │   ├── Cargo.toml
    │   └── src/
    │       └── lib.rs             # 单回路连续神谕 scan_contiguous_oracle 与分块 ScalarEngine
    └── prism-cli/
        ├── Cargo.toml
        └── src/
            ├── main.rs            # CLI 入口（scan 与 datagen 两个子命令）
            └── datagen.rs         # 基于 SplitMix64 的可复现对抗性脏 NDJSON 生成器
~~~

### 2.2 根 `Cargo.toml` 规范
仅允许引入最小化依赖：`memmap2`、`libc`（仅 Unix 目标）、`clap`（derive 特性），以及开发测试依赖 `tempfile`。

~~~toml
[workspace]
resolver = "2"
members = [
    "crates/prism-core",
    "crates/prism-scalar",
    "crates/prism-cli",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.80"
license = "MIT"

[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"

[workspace.lints.clippy]
undocumented_unsafe_blocks = "deny"

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
debug = 1
~~~

> **注意**：所有 `unsafe` 代码块上方必须编写清晰的 `// SAFETY:` 注释说明前置不变式，否则将被 Clippy 门禁拦截。

### 2.3 `.gitignore` 规范
必须忽略 `/target`、`*.ndjson`、`*.log`、`*.bin`、`review_bundle.txt`、`.DS_Store`，严禁将大体积压测数据提交进 Git 历史。

---

## 3. 核心数据契约与算法规格

### 3.1 词法状态机精确定义（全阶段统一数学基准）
为了保证阶段一标量扫描与阶段二/三的 `simdjson` 风格无分支位运算流水线在**任意字节流（包括畸形日志与随机二进制模糊测试输入）**上完全等价，词法规则严格定义如下：

1. **反斜杠奇偶逃逸（`is_escaped`）**：位置 `i` 的字节被视为“已转义”，当且仅当紧邻位置 `i` 之前连续出现的 `0x5C`（`\`）字节数量为**奇数**。该判定不依赖当前是否处于引号内部。
2. **有效引号（`clean_quote`）**：位置 `i` 的字节为 `0x22`（`"`）且 `is_escaped == false`。每遇到一个 `clean_quote`，布尔状态 `in_string` 翻转一次（初始值为 `false`）。
3. **结构分隔符（`structural_chars`）**：当 `in_string == false` 时，命中的 `{`、`}`、`[`、`]`、`:`、`,`（共 6 种 ASCII 字节）计入结构分隔符；处于 `in_string == true` 期间出现的上述字节一律忽略。
4. **有效记录换行（`record_newlines`）**：当 `in_string == false` 时，命中的 `0x0A`（`\n`）计入有效记录换行；处于 `in_string == true` 期间出现的裸 `0x0A` 视为字符串内伪换行，一律忽略。
5. **总记录数（`records`）**：
   - 若文件总字节数为 `0`，`records = 0`。
   - 若文件总字节数大于 `0`：若文件最后一个字节（索引 `file_len - 1`）是有效记录换行（即该字节为 `0x0A` 且在该位置 `in_string == false`），则 `records = record_newlines`；否则末尾存在一条未以有效换行结尾的记录，`records = record_newlines + 1`。

### 3.2 动态页大小探测与零拷贝映射（`prism-core::mmap`）
1. **`detect_page_size() -> Result<usize, PrismError>`**：
   - 在 `#[cfg(unix)]` 下通过 `libc::sysconf(libc::_SC_PAGESIZE)` 动态获取系统虚拟页大小；在 `#[cfg(not(unix))]` 下返回默认值 `4096`。
   - 校验返回值必须是 2 的整数次幂且大于等于 `64`，否则返回 `PrismError::InvalidPageSize`。
2. **`MmapFile::open(path: impl AsRef<Path>) -> Result<Self, PrismError>`**：
   - **0 字节安全边界**：打开文件后先检查 `metadata()?.len()`。若长度为 `0`，**严禁调用操作系统 `mmap`**（POSIX 下映射 0 字节会返回 `EINVAL`），直接构造空映射对象，`as_slice()` 返回 `&[]`。
   - 非空文件通过 `memmap2::MmapOptions::new().map(&file)` 建立只读私有映射，并断言起始指针地址满足 `(ptr as usize) % page_size == 0`。
3. **`MmapFile::advise_sequential(&self)`**：
   - 在 `#[cfg(unix)]` 且映射非空时，调用 `libc::posix_madvise(ptr as *mut libc::c_void, len, libc::POSIX_MADV_SEQUENTIAL)` 提示内核顺序预读；若系统调用返回非零提示码，静默忽略而不中断主流程。

### 3.3 页对齐物理分块规划器（`prism-core::chunk`）
1. **默认宏块大小**：`DEFAULT_MACRO_CHUNK_BYTES = 16 * 1024 * 1024`（16 MiB）。
2. **合法性校验**：`ChunkPlan::build(buf: &[u8], page_size: usize, target_chunk_size: usize) -> Result<Self, PrismError>` 必须校验：
   - `page_size.is_power_of_two() && page_size >= 64`
   - `target_chunk_size > 0 && target_chunk_size % page_size == 0 && target_chunk_size % 64 == 0`
3. **主宏块与尾部残页划分**：
   - 计算整页对齐截止偏移：`full_pages_end = (buf.len() / page_size) * page_size`。
   - 在 `[0, full_pages_end)` 区间按 `target_chunk_size` 步进生成 `Vec<PhysicalChunk>`。每个 `PhysicalChunk` 包含 `index`、`offset`、`len` 与 `incoming_escape: bool`。
   - **关键硬件不变式**：每个 `PhysicalChunk` 必须满足 `offset % page_size == 0`、`len > 0`、`len % page_size == 0` 且 `len % 64 == 0`。
   - 若 `buf.len() > full_pages_end`，将 `[full_pages_end, buf.len())` 封装为 `Option<TailResidue>`（满足 `offset == full_pages_end` 且 `0 < len < page_size`）。
4. **跨块前向反斜杠奇偶回溯函数**：
   ~~~rust
   pub fn has_odd_preceding_backslashes(full_buf: &[u8], offset: usize) -> bool {
       let mut count = 0usize;
       let mut idx = offset;
       while idx > 0 && full_buf[idx - 1] == b'\\' {
           count += 1;
           idx -= 1;
       }
       (count & 1) == 1
   }
   ~~~

### 3.4 双奇偶块摘要与无依赖归约（`prism-core::stats`）
每个分块在不获知前序块引号开闭状态的前提下独立扫描，仅假设本块起始于 `local_in_string = false`，同时累计“起始在字符串外（`_when_closed`）”与“起始在字符串内（`_when_open`）”两套统计量：

~~~rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRawSummary {
    pub bytes_len: u64,
    pub clean_quotes: u64,
    pub structural_when_closed: u64,
    pub structural_when_open: u64,
    pub newlines_when_closed: u64,
    pub newlines_when_open: u64,
    pub last_byte_nl_when_closed: bool,
    pub last_byte_nl_when_open: bool,
    pub outgoing_escape_carry: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanStats {
    pub bytes_scanned: u64,
    pub chunks_processed: usize,
    pub tail_residue_bytes: usize,
    pub clean_quotes: u64,
    pub structural_chars: u64,
    pub record_newlines: u64,
    pub records: u64,
    pub unclosed_string_at_eof: bool,
    pub trailing_backslash_carry_at_eof: bool,
}
~~~

**归约规则（`reduce_summaries`）**：
- 维护全局布尔状态 `in_string = false`、`last_byte_is_record_nl = false`。
- 按块顺序遍历非空 `ChunkRawSummary`：
  - 若 `!in_string`：累加 `structural_when_closed` 与 `newlines_when_closed`，更新 `last_byte_is_record_nl = summary.last_byte_nl_when_closed`。
  - 若 `in_string`：累加 `structural_when_open` 与 `newlines_when_open`，更新 `last_byte_is_record_nl = summary.last_byte_nl_when_open`。
  - 累加 `clean_quotes`；若 `(summary.clean_quotes & 1) == 1`，翻转 `in_string = !in_string`。
- 同时校验相邻块的 `prev.outgoing_escape_carry == next_incoming_escape`，若不一致立即返回内部不变式错误或触发断言失败。
- 定义统一后端接口 `ChunkKernel`：
  ~~~rust
  pub trait ChunkKernel {
      fn name(&self) -> &'static str;
      fn scan_slice(&self, slice: &[u8], incoming_escape: bool) -> ChunkRawSummary;
      fn scan_plan(&self, mmap: &MmapFile, plan: &ChunkPlan) -> Result<ScanStats, PrismError> {
          // 默认实现：依次对 plan.chunks 与 plan.tail_residue 调用 scan_slice 并执行 reduce_summaries
          ...
      }
  }
  ~~~

### 3.5 跨块逻辑行边界缝合器（`prism-core::seam`）
实现 `plan_line_segments(buf: &[u8], chunk_size: usize) -> Result<Vec<LineSegment>, PrismError>`：
- 将 `[0, buf.len())` 按物理 `chunk_size` 网格切分为连续不重叠的 `LineSegment { offset, len, kind }`（`kind` 区分 `ChunkInterior` 与 `BoundarySeam`）。
- 保证除文件末尾外，每一个 `LineSegment` 的结束字节 `buf[offset + len - 1]` 均为 `0x0A`（`\n`）。
- 跨越多块且内部不含 `0x0A` 的超长记录必须自动合并为单个连续的 `BoundarySeam`，确保所有分段按序拼接后与原字节流 `buf` 逐字节相等，不漏扫、不重扫。

---

## 4. 标量神谕与分块引擎规格（`prism-scalar`）

`prism-scalar` 必须提供两套独立实现用于交叉互证：
1. **`scan_contiguous_oracle(buf: &[u8]) -> ScanStats`**：从索引 `0` 到 `buf.len()` 的极简、零分块单循环状态机，直接输出最终 `ScanStats`（其中 `chunks_processed` 固定填 `1` 或空文件填 `0`，比对语义指标时使用 `ScanStats::semantically_eq(&self, other: &Self) -> bool` 比较除 `chunks_processed / tail_residue_bytes` 以外的全部 7 项核心统计值）。
2. **`ScalarEngine`**：实现 `prism_core::ChunkKernel`，在单次遍历切片中同时统计 `_when_closed` 与 `_when_open` 双奇偶指标。

---

## 5. CLI 与可复现脏数据生成器规格（`prism-cli`）

### 5.1 `datagen` 子命令
~~~bash
prism-cli datagen --output <PATH> --target-bytes <SIZE> [--seed <U64>] [--dirty-ratio <F64>]
~~~
- `<SIZE>` 支持纯字节整数及不区分大小写的单位后缀：`K/KB/KiB`、`M/MB/MiB`、`G/GB/GiB`（按 `1024` 幂次换算 `KiB/MiB/GiB` 或统一按二进制幂次解析并在输出中打印精确字节数）。
- 内置 64 位确定性 `SplitMix64` 伪随机数生成器（默认 `--seed 0x505249534D5F5031`，默认 `--dirty-ratio 0.15`），配合 `8 MiB` 容量的 `BufWriter` 高速落盘。
- 按比例混合生成以下 6 类记录模板：
  1. 常规嵌套微服务结构化 JSON 日志。
  2. 连续奇数与偶数反斜杠转义引号串（如 `\"`、`\\\"`、`\\\\"`）。
  3. 字符串内部包含大量 `{ } [ ] : ,` 伪结构字符的载荷。
  4. 多字节 UTF-8 文本（中文日志描述、4 字节 Emoji）与转义混排。
  5. 当命中脏样本分支时，在字符串引号内部注入裸 `0x0A` 伪换行字节。
  6. 超长单行记录（单行长度 `32 KiB` 至 `128 KiB`，跨越多个 16 KiB 虚拟页并随机跨越 16 MiB 宏块边界）。

### 5.2 `scan` 子命令
~~~bash
prism-cli scan <PATH> [--chunk-mb <USIZE>] [--verify-oracle] [--json]
~~~
- 默认 `--chunk-mb 16`；将输入文件映射为 `MmapFile`，调用 `advise_sequential()`，构建 `ChunkPlan` 并使用 `ScalarEngine` 扫描。
- 精确分离并打印：`page_size`、文件总字节数、`PhysicalChunk` 数量、`TailResidue` 字节数、扫描核心耗时（`scan_ms`）、含映射总耗时（`total_ms`）、有效带宽（同时展示十进制 `GB/s` 与二进制 `GiB/s`）及完整 `ScanStats`。
- 若传入 `--verify-oracle`，额外执行 `scan_contiguous_oracle` 并逐项比对语义统计量；一旦出现任何偏差，向 `stderr` 打印差异详情并以退出码 `2` 终止进程。

---

## 6. 强制测试矩阵与交付物门禁

### 6.1 必测的 12 类极端边界用例
在 `crates/prism-core` 与 `crates/prism-scalar` 中必须包含覆盖以下全部场景的自动化测试：
1. `0` 字节空文件映射与扫描（不触发 `EINVAL`，`records == 0`）。
2. `1` 字节文件（分别为 `\n`、`{`、`"`、`\` 四种单字节输入）。
3. 文件长度小于 1 个 `page_size`（`PhysicalChunk` 为空，仅含 `TailResidue`）。
4. 文件长度恰好等于 `page_size` 的整数倍（`TailResidue` 为 `None`）。
5. `\n` 恰好落在宏块末尾最后 1 字节（`chunk_size - 1`）与下一宏块首字节（`chunk_size`）。
6. 连续 1、2、3、4 个反斜杠 `\` 跨越宏块边界，且下一宏块第 0 字节恰好为 `"`。
7. 单条字符串字面量横跨 3 个连续宏块（中间整个宏块全程处于 `in_string == true`）。
8. 字符串内部的裸 `0x0A` 伪换行恰好落在宏块切分点附近。
9. 单条不含 `\n` 的超长记录横跨 3 个以上宏块，验证 `plan_line_segments` 拼接还原与原字节流 100% 一致。
10. 文件末尾有 `\n` 与无 `\n` 的 `records` 计数精确性。
11. 3 字节中文与 4 字节 Emoji UTF-8 序列被物理宏块边界从中间截断时的状态机稳定性。
12. 随机语料压力对拍：使用固定种子随机生成 200 组含任意二进制字节与高密度转义的切片，以最小合法块大小（`chunk_size = page_size`）分块扫描，断言 `ScalarEngine` 分块结果与 `scan_contiguous_oracle` 100% 语义相等，且 `plan_line_segments` 分段拼接等于原始输入。

### 6.2 阶段评审脚本与基准文档
1. 提供可执行脚本 `scripts/pack_review.sh`，汇总最近 3 条 Git 提交、工作区目录树、`Cargo.toml`、`docs/bench-p1.md` 及全部 `.rs` 源码至 `review_bundle.txt`。
2. 在本机临时目录（如 `/tmp`）生成 `1 GiB` 测试数据（`--seed 0x505249534D5F5031 --dirty-ratio 0.15`），运行 `--release` 模式下的 `prism-cli scan --verify-oracle` 至少 3 次，将真实机器芯片型号、OS 页大小、测试命令与中位吞吐数据写入 `docs/bench-p1.md`，随后删除临时大文件。
