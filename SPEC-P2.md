# `prism-scan` 阶段二工程规格书（SPEC-P2.md）

- **目标版本标签**：`v0.1.0-p2`（基于 `v0.1.0-p1` 增量演进）
- **阶段定位**：64 字节无分支位掩码结构索引引擎（`prism-hal-simd`：ARM64 NEON + x86_64 AVX2 + 可移植回退）、`rayon` 多核并行块归约执行器，以及 `proptest` 差分模糊测试套件
- **工具链基线**：Rust `edition = "2021"`（`rust-version = "1.80"`），保持 Workspace 级 `unsafe_op_in_unsafe_fn = "deny"` 与 `clippy::undocumented_unsafe_blocks = "deny"`

---

## 1. 阶段工程目标与非目标

### 1.1 核心目标
1. **建立无分支 64 位词法位运算内核**：将阶段一的逐字节条件分支状态机改写为每次处理 64 字节的位平面算法（字节分类位投影 → 无循环反斜杠奇偶进位消解 → `Prefix-XOR` 字符串区间求解 → 双奇偶 `popcnt` 统计），同时验证这套位代数在任意畸形输入下与阶段一标量神谕语义一致。
2. **双硬件架构原生 SIMD + 安全可移植回退**：
   - `aarch64`（小端序）：实现基于 `core::arch::aarch64` NEON 的 64 字节向量分类与 `vpaddq_u8` 位压缩，并支持基于 `vmull_p64`（运行时检测 `aes`/PMULL 特性）的无进位乘法 `Prefix-XOR`。
   - `x86_64`：实现基于 `core::arch::x86_64` AVX2（运行时检测 `avx2` 与 `pclmulqdq`）的 64 字节向量分类、`_mm256_movemask_epi8` 位提取及 `_mm_clmulepi64_si128` 无进位乘法 `Prefix-XOR`。
   - 通用回退（`Portable64`）：纯整数寄存器级 64 字节实现，确保任意架构或关闭硬件特性时仍可运行与交叉对拍。
3. **解耦“指令级加速”与“多核并行加速”**：接入 `rayon` 支持对 `ChunkPlan` 的主宏块进行多线程无锁并行扫描，主线程按块序号确定性执行 `reduce_summaries`；支持 `--threads 1` 与 `--threads N` 切换，以便在 `docs/bench-p2.md` 中分离测出 `Scalar vs SIMD` 与 `1-Thread vs N-Threads` 的 2×2 加速矩阵。
4. **万级随机样本差分模糊测试（Differential Fuzzing）**：引入 `proptest`，针对高密度连续反斜杠、跨 64 字节与跨页边界引号、裸换行符、非 UTF-8 随机二进制流进行自动化三方对拍（`scan_contiguous_oracle` vs `ScalarEngine` vs `SimdEngine`）。

### 1.2 阶段二明确的非目标
- **暂不引入 GPU / Metal / Vulkan 依赖**（留待阶段三 `v0.1.0-p3`）。
- **暂不解析具体 JSON 键名或过滤表达式**（留待阶段四 `v0.1.0-p4`）。

---

## 2. Workspace 增量结构与依赖规范

### 2.1 目录新增与修改范围

~~~text
prism-scan/
├── Cargo.toml                     # 新增 crates/prism-hal-simd 成员；新增 rayon 与 proptest 依赖声明
├── SPEC-P1.md
├── SPEC-P2.md
├── scripts/
│   └── pack_review.sh             # 确保覆盖新增 crate 与 docs/bench-p2.md
├── docs/
│   ├── bench-p1.md                # 保留不动，作为历史基线对照
│   └── bench-p2.md                # 阶段二 2×2 矩阵（Scalar/SIMD × 单核/多核）实测报告
└── crates/
    ├── prism-core/                # 为 ChunkKernel 增加 Send + Sync 约束及并行归约辅助接口
    ├── prism-scalar/              # 保持阶段一逻辑，适配 Send + Sync（通常零改动自动满足）
    ├── prism-hal-simd/            # [新增] CPU 向量与 64 位无分支位运算后端
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs             # SimdEngine、BackendKind 枚举与运行时硬件特性自动派发
    │   │   ├── bitmath.rs         # resolve_escapes_64、prefix_xor_64_portable 与块内双奇偶归约核心
    │   │   ├── portable.rs        # 纯标量 64 字节掩码投影器（参考基线与兜底后端）
    │   │   ├── neon.rs            # #[cfg(all(target_arch = "aarch64", target_endian = "little"))] NEON + PMULL 内核
    │   │   └── avx2.rs            # #[cfg(target_arch = "x86_64")] AVX2 + PCLMULQDQ 内核
    │   └── tests/
    │       └── differential.rs    # proptest 差分模糊测试套件与跨 64 字节边界专项测试
    └── prism-cli/                 # 扩展 scan 子命令：--engine <auto|simd|scalar>、--threads <N>、--repeat <N>
~~~

### 2.2 允许新增的第三方依赖
- `rayon = "1.10"`（用于多核宏块并行扫描）
- `proptest = "1.5"`（仅 `[dev-dependencies]`，用于差分属性测试）

---

## 3. 核心位运算与 SIMD 算法规格

每个 64 字节切片 `block[0..64]` 映射为 `u64` 位掩码，约定 **比特 `i`（`0 <= i < 64`，LSB 为比特 `0`）严格对应 `block[i]`**。

### 3.1 Stage A：64 字节四路掩码投影（`BlockMasks`）
对每 64 字节输入一次性提取以下 4 个 `u64` 掩码：
- `bs_mask`：`block[i] == b'\\'` (`0x5C`)
- `quote_mask`：`block[i] == b'"'` (`0x22`)
- `nl_mask`：`block[i] == b'\n'` (`0x0A`)
- `struct_mask`：`block[i]` 属于 `{` (`0x7B`)、`}` (`0x7D`)、`[` (`0x5B`)、`]` (`0x5D`)、`:` (`0x3A`)、`,` (`0x2C`)

**无查表结构符向量化归并技巧**（NEON 与 AVX2 通用，避免字节序与 LUT 差异）：
- 注意 `0x5B | 0x20 == 0x7B`（仅匹配 `[` 与 `{`），`0x5D | 0x20 == 0x7D`（仅匹配 `]` 与 `}`）。
- 因此对输入字节向量 `v` 计算 `v_lower = v | 0x20`，只需 4 次向量相等比较并按位或：
  `is_struct = (v_lower == 0x7B) | (v_lower == 0x7D) | (v == b':') | (v == b',')`。

**各后端位提取实现要求**：
1. **`aarch64` NEON (`neon.rs`)**：
   - 使用 4 次 `vld1q_u8` 加载 64 字节（`vld1q_u8` 支持 1 字节对齐，可安全用于主宏块与任意测试切片）。
   - 将 4 个 `uint8x16_t` 比较结果（`0x00` 或 `0xFF`）分别与位权重常量 `[0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80]` 按位与，随后通过三级 `vpaddq_u8` 成对折叠，最后用 `vgetq_lane_u64(vreinterpretq_u64_u8(packed), 0)` 取出 64 位掩码。
2. **`x86_64` AVX2 (`avx2.rs`)**：
   - 使用 2 次 `_mm256_loadu_si256` 加载低 32 字节与高 32 字节。
   - **防符号扩展强制约束**：`_mm256_movemask_epi8` 返回有符号 `i32`！拼接 64 位掩码时**必须先转为无符号 `u32` 再拓宽为 `u64`**：
     `(lo_i32 as u32 as u64) | ((hi_i32 as u32 as u64) << 32)`，严禁直接写 `lo_i32 as u64`。

### 3.2 Stage B：无分支 64 位连续奇数反斜杠消解（`resolve_escapes_64`）
给定当前 64 字节块的 `bs_mask: u64` 与前序块传入的 `incoming_escape: bool`（表示 `block[0]` 是否已被前序块末尾的奇数个连续 `\` 转义），禁止逐比特循环，使用以下无分支算术进位公式求解 `(escaped_mask, outgoing_escape)`：

~~~rust
const EVEN_BITS: u64 = 0x5555_5555_5555_5555;
const ODD_BITS: u64  = 0xAAAA_AAAA_AAAA_AAAA;

#[inline(always)]
pub fn resolve_escapes_64(bs_mask: u64, incoming_escape: bool) -> (u64, bool) {
    let carry_in = u64::from(incoming_escape);
    // 若 byte 0 自身已被前序块转义，则 byte 0 即使为 '\' 也不能开启新的转义链
    let p = bs_mask & !carry_in;

    // 提取每段连续 '\' 序列的起始位 L
    let starts = p & !(p << 1);
    let even_starts = starts & EVEN_BITS;
    let odd_starts = starts & ODD_BITS;

    // 利用加法进位穿透连续的 1 直达序列末尾 R+1
    let (sum_even, _) = p.overflowing_add(even_starts);
    let (sum_odd, c_odd) = p.overflowing_add(odd_starts);

    // 起始于偶数位 L 的序列，在 (L+1)..=(R+1) 内的奇数位产生转义；起始于奇数位同理
    let escaped_from_even = (sum_even ^ p) & ODD_BITS;
    let escaped_from_odd = (sum_odd ^ p) & EVEN_BITS;

    let escaped_mask = escaped_from_even | escaped_from_odd | carry_in;
    (escaped_mask, c_odd)
}
~~~

### 3.3 Stage C：`Prefix-XOR` 字符串区间与块内双奇偶统计
1. **有效引号提取**：`clean_quotes = quote_mask & !escaped_mask`。
2. **`Prefix-XOR` 算子（含位置自身异或前缀和 $\bigoplus_{j=0}^{i} q_j$）**：
   - 可移植实现 `prefix_xor_64_portable(mut x: u64) -> u64`：依次执行 `x ^= x << 1; x ^= x << 2; x ^= x << 4; x ^= x << 8; x ^= x << 16; x ^= x << 32; x`。
   - `aarch64` 硬件实现（`#[target_feature(enable = "neon,aes")]`）：调用 `vmull_p64(x, !0u64)` 取低 64 位。
   - `x86_64` 硬件实现（`#[target_feature(enable = "avx2,pclmulqdq")]`）：调用 `_mm_clmulepi64_si128::<0x00>(_mm_cvtsi64_si128(x as i64), _mm_set1_epi8(-1))` 取低 64 位。
   - *注*：单测必须验证硬件无进位乘法与 `prefix_xor_64_portable` 输出一致；在 64 字节主循环中，允许根据实测寄存器搬运开销选择吞吐更高的 `Prefix-XOR` 路径（并在 `docs/bench-p2.md` 中说明实测取舍）。
3. **跨 64 字节块引号奇偶传播与双奇偶累加**：
   - 在单个切片扫描循环内维护 `in_string_parity: u64 = 0`（`0` 表示前序有效引号数为偶数，`!0u64` 表示奇数）与 `carry_esc: bool = incoming_escape`。
   - 对每个完整 64 字节块：
     ~~~rust
     let (escaped_mask, next_esc) = resolve_escapes_64(masks.bs, carry_esc);
     carry_esc = next_esc;

     let clean_q = masks.quote & !escaped_mask;
     let local_in_string = prefix_xor_64(clean_q) ^ in_string_parity;
     // 算术右移 63 位将 bit 63 符号扩展为全 0 或全 1，无分支更新下一 64 字节块的奇偶掩码
     in_string_parity = ((local_in_string as i64) >> 63) as u64;

     let closed_struct = masks.structural & !local_in_string;
     let open_struct   = masks.structural & local_in_string;
     let closed_nl     = masks.nl & !local_in_string;
     let open_nl       = masks.nl & local_in_string;
     ~~~
   - 使用 `.count_ones() as u64` 累加 `clean_quotes`、`structural_when_closed`、`structural_when_open`、`newlines_when_closed`、`newlines_when_open`。
   - 若切片长度是 64 的非零整数倍，末尾字节状态直接取最后一个 64 字节块的最高位：`last_byte_nl_when_closed = (closed_nl >> 63) != 0`，`last_byte_nl_when_open = (open_nl >> 63) != 0`。

### 3.4 尾部不足 64 字节余数切片的精确边界处理（`0 < rem < 64`）
当 `scan_slice` 处理 `TailResidue` 或非 64 倍数测试切片时：
1. 若 `slice.is_empty()`：直接返回全 0 计数，`last_byte_nl_* = false`，`outgoing_escape_carry = incoming_escape`。
2. 对末尾 `0 < rem < 64` 字节：将其拷入栈上零初始化缓冲 `let mut pad = [0u8; 64]; pad[..rem].copy_from_slice(tail);`，复用同一个 64 字节投影函数获取掩码，并立即用 `valid_mask = (1u64 << rem) - 1` 截断四个输入掩码（`bs &= valid_mask` 等）。
3. **关键边界**：调用 `let (escaped_mask, _) = resolve_escapes_64(bs, carry_esc);` 后，长度为 `rem` 的部分块的传出转义进位**不是 `c_odd`（bit 64），而是 `escaped_mask` 的第 `rem` 位**：
   `carry_esc = ((escaped_mask >> rem) & 1) != 0;`
4. 末尾字节换行标志取第 `rem - 1` 位：
   `last_byte_nl_when_closed = ((closed_nl >> (rem - 1)) & 1) != 0;`
   `last_byte_nl_when_open   = ((open_nl >> (rem - 1)) & 1) != 0;`

---

## 4. 多核并行调度与 CLI 扩展规格

### 4.1 并行块扫描与确定性顺序归约
1. 为 `prism_core::ChunkKernel` 增加 `Send + Sync` 超特征约束。
2. 提供支持指定线程数的计划执行函数（如 `execute_plan(kernel: &(impl ChunkKernel + ?Sized), mmap: &MmapFile, plan: &ChunkPlan, threads: usize) -> Result<ScanStats, PrismError>`）：
   - 当 `threads == 1` 或总块数小于等于 `1` 时：走单线程顺序循环，不构建 `rayon::ThreadPool`，避免线程调度开销。
   - 当 `threads == 0`（自动使用全部逻辑核）或 `threads > 1` 时：使用 `rayon`（`threads > 1` 时构建对应线程数的 `ThreadPool::install`）对所有分片并行执行 `kernel.scan_slice(slice, incoming_escape)` 收集为按原索引严格排列的 `Vec<ChunkRawSummary>`，再由主线程顺序调用阶段一的 `reduce_summaries` 完成状态合并与相邻块 `outgoing_escape_carry == next_incoming_escape` 校验。

### 4.2 `prism-cli scan` 新增参数（保持兼容阶段一所有参数）
~~~bash
prism-cli scan <PATH> [--engine <auto|simd|scalar>] [--threads <USIZE>] [--chunk-mb <USIZE>] [--repeat <USIZE>] [--verify-oracle] [--json]
~~~
- `--engine`：默认 `auto`（优先选当前平台最优 `SimdEngine` 后端，并打印具体后端名如 `simd-neon`、`simd-avx2` 或 `simd-portable`）。
- `--threads`：默认 `0`（自动使用全部可用核心）；传 `1` 时强制单线程顺序执行。
- `--repeat`：默认 `1`；当 `--repeat N`（`N > 1`）时，在同一次 `MmapFile` 映射上重复执行 `N` 次扫描，输出 `min / median / max` 的 `scan_ms` 与基于中位耗时的有效扫描带宽（`GB/s` 与 `GiB/s`），便于消除首次缺页中断（Page Fault）抖动，测出真实内存与计算吞吐。

---

## 5. 强制测试矩阵与阶段二交付门禁

### 5.1 必测用例（`crates/prism-hal-simd/tests/differential.rs` 及单测）
1. **`resolve_escapes_64` 专项穷举与边界验证**：
   - `bs_mask = 0`、`bs_mask = u64::MAX`（64 个连续 `\`）、`bs_mask = 0xFFFF_FFFF_FFFF_FFFE`、单比特位于 `0` 和 `63`、奇偶相邻序列，分别在 `incoming_escape = false / true` 下与逐比特循环参考实现 100% 一致。
2. **`Prefix-XOR` 硬件指令一致性测试**：
   - 随机 10,000 个 `u64` 输入，校验当前平台激活的 `vmull_p64` / `_mm_clmulepi64_si128` 与 `prefix_xor_64_portable` 输出完全相等。
3. **跨 64 字节边界与非 64 倍数尾部专项测试**：
   - 切片长度遍历 `0..=260` 的每一个字节长度，配合位于 `62, 63, 64, 65, 127, 128` 位置的连续反斜杠、引号与 `\n`，校验 `SimdEngine`（同时测原生 SIMD 后端与 `Portable64` 后端）输出的 `ChunkRawSummary` 全部 9 个字段与 `ScalarEngine` 逐字段相等。
4. **`proptest` 万级差分模糊测试**：
   - 配置不少于 `2,000` 个随机生成用例（开启 `--release` 运行可扩至 `5,000+`），自定义生成器高概率产出 `{`, `}`, `:`, `,`, `"`, `\`, `\n`, 多字节 UTF-8 与随机二进制字节，随机切分块大小并分别在 `threads = 1` 与 `threads = 4` 下运行，断言 `SimdEngine`、`ScalarEngine` 与 `scan_contiguous_oracle` 语义结果完全一致。

### 5.2 本机 2×2 实测基准报告（`docs/bench-p2.md`）
使用阶段一相同种子与脏数据比例（`--seed 0x505249534D5F5031 --dirty-ratio 0.15`）在 `/tmp` 生成 `1 GiB`（内存充裕时可加测 `4 GiB`）测试集，用 `--repeat 5 --verify-oracle` 实测并记录以下 4 组组合的真实耗时与带宽：
1. `--engine scalar --threads 1`（对照 `docs/bench-p1.md` 单核基线）
2. `--engine simd --threads 1`（衡量纯单核 SIMD 位平面加速倍率）
3. `--engine scalar --threads 0`（衡量纯多核扩展倍率）
4. `--engine simd --threads 0`（衡量多核 + SIMD 综合峰值带宽 `GB/s` / `GiB/s`）
测试完成后立即删除 `/tmp` 下的大文件，更新并运行 `./scripts/pack_review.sh`。
