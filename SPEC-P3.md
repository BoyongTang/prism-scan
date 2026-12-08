# `prism-scan` 阶段三工程规格书（SPEC-P3.md）

- **目标版本标签**：`v0.1.0-p3`（基于 `v0.1.0-p2` 增量演进）
- **阶段定位**：macOS 统一内存零拷贝 GPU 扫描引擎（`prism-hal-metal`）、两级无分歧并行 `Prefix-XOR` 计算着色器、多命令缓冲区异步流水线，以及 CPU/GPU 吞吐交叉曲线测定
- **跨平台编译约束**：`prism-hal-metal` 在非 macOS 平台（Linux / Windows）必须能零警告通过编译与测试（通过 `#[cfg(target_os = "macos")]` 隔离原生绑定，非 macOS 平台暴露 `MetalEngine::is_available() == false` 安全桩）

---

## 1. 阶段工程目标与非目标

### 1.1 核心目标
1. **真正的虚拟页零拷贝挂载**：在 macOS 统一内存架构上，通过 `newBufferWithBytesNoCopy` 配合 `MTLResourceStorageModeShared` 直接将 `MmapFile` 的页对齐虚拟内存区间映射为 GPU 可读缓冲区，禁止在主路径中分配用户态中转缓冲或执行 `memcpy`。
2. **单次 DRAM 读取的无分歧 GPU 词法内核**：每个 GPU 线程固定处理连续 `64` 字节，以 `256` 线程（覆盖 `16 KiB` = `16,384` 字节分片，恰好对应 Apple Silicon 单个物理虚拟页）组成一个 Threadgroup，在单次全局内存读取内完成：四路位掩码提取、并行超前进位反斜杠消解、寄存器加片上共享内存两级 `Prefix-XOR` 字符串区间求解，以及双奇偶 `popcount` 归约。
3. **超大批次合并与双缓冲命令流水线**：支持将连续多个页对齐 `PhysicalChunk` 合并为受 `device.maxBufferLength()` 约束的大号零拷贝批次（默认单次挂载上限 `256 MiB`），采用 2 路在途 `MTLCommandBuffer` 异步流水线提交，同时利用等待间隙在 CPU 上调用 `SimdEngine` 并行扫完末尾不足一页的 `TailResidue`。
4. **四方逐位对拍与交叉点测定**：确保 `scan_contiguous_oracle`、`ScalarEngine`、`SimdEngine` 与 `MetalEngine` 在全部畸形边界与随机模糊测试上输出一致，并实测不同文件体积（`16 MiB`、`64 MiB`、`256 MiB`、`1 GiB`、`4 GiB`）下的 CPU SIMD 与 GPU Metal 吞吐交叉曲线。

### 1.2 阶段三非目标
- 暂不引入 JSON 键名过滤或查询表达式解析（留待阶段四 `v0.1.0-p4`）。
- 暂不引入 Linux Vulkan / WGSL 后端（留待阶段五 `v0.1.0`）。

---

## 2. 目录增量与依赖规范

### 2.1 目录新增与修改范围

~~~text
prism-scan/
├── Cargo.toml                     # 新增 crates/prism-hal-metal 成员与条件编译依赖
├── SPEC-P3.md
├── docs/
│   └── bench-p3.md                # 阶段三 CPU SIMD vs Metal 零拷贝多体积吞吐对比报告
└── crates/
    ├── prism-hal-metal/           # [新增] macOS Metal 零拷贝计算后端
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs             # MetalEngine 公共接口与跨平台条件导出
    │   │   ├── imp_macos.rs       # #[cfg(target_os = "macos")] 原生零拷贝缓冲区与双缓冲调度
    │   │   ├── imp_stub.rs        # #[cfg(not(target_os = "macos"))] 非 macOS 编译安全桩
    │   │   └── kernel.metal       # Metal Shading Language (MSL) 两级并行词法扫描内核
    │   └── tests/
    │       └── metal_differential.rs  # 四方差分模糊测试与极端全反斜杠/跨页长串测试
    └── prism-cli/                 # --engine 扩展为 <auto|metal|simd|scalar>，新增 --batch-mb <USIZE>
~~~

### 2.2 依赖约束
- 仅在 `crates/prism-hal-metal/Cargo.toml` 的 `[target.'cfg(target_os = "macos")'.dependencies]` 下引入 Metal 绑定库（优先选用 `objc2-metal` / `objc2` / `objc2-foundation`，或生态成熟的 `metal` crate；动工前须通过 `cargo check` 校验所选版本的实际 API 签名）。
- 着色器源码 `kernel.metal` 通过 `include_str!("kernel.metal")` 在进程初始化 `MetalEngine::new()` 时调用 `newLibraryWithSource` 编译并缓存 `MTLComputePipelineState`，无需外部 Xcode `metallib` 命令行工具链，保证纯 `cargo build` 在无完整 Xcode GUI 的命令行环境下也能一次编过。

---

## 3. 零拷贝内存契约与 GPU 并行算法规格

### 3.1 零拷贝 `NoCopy` 硬件红线与批次合并
1. **页对齐强制校验**：调用 `newBufferWithBytesNoCopy` 前，必须在运行期显式校验：
   - `(ptr as usize) % page_size == 0`
   - `byte_len > 0 && byte_len % page_size == 0 && byte_len % 16384 == 0`
   - `byte_len <= device.maxBufferLength()`
   *特殊情况*：在 x86_64 macOS（`page_size == 4096`）上，若整页区间末尾存在不足 `16384` 字节的整页余数（`4096` 或 `8192` 或 `12288` 字节），将该不足 `16 KiB` 的尾部并入 CPU `SimdEngine` 扫尾切片，确保交给 GPU 的总字节数严格是 `16,384`（`256 threads * 64 bytes`）的整数倍。
2. **生命周期与 `deallocator = nil` 安全不变式**：
   - 底层内存由只读 `MmapFile` 持有，构造 `MTLBuffer` 时传入 `MTLResourceStorageModeShared` 且释放回调设为 `None`（`nil`）。
   - **安全铁律**：所有引用该 `MTLBuffer` 的 `MTLCommandBuffer` 必须在 `MmapFile` 作用域结束前执行完毕（`waitUntilCompleted`）并检查命令缓冲区状态（若 `status == Error`，提取错误信息返回 `PrismError`），严禁在 GPU 尚未完成时提前释放 `MmapFile`。

### 3.2 跨语言零填充对齐输出结构（`GpuTileSummary`）
为彻底消除 Rust 与 MSL 之间的结构体对齐填充差异，每个 `16 KiB` Threadgroup 输出一个固定 `64` 字节（恰好占满 1 条缓存行，避免伪共享）的全 `u64` 结构体：

~~~rust
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuTileSummary {
    pub bytes_len: u64,
    pub clean_quotes: u64,
    pub structural_when_closed: u64,
    pub structural_when_open: u64,
    pub newlines_when_closed: u64,
    pub newlines_when_open: u64,
    /// bit 0: last_byte_nl_when_closed
    /// bit 1: last_byte_nl_when_open
    /// bit 2: outgoing_escape_carry
    pub flags: u64,
    pub _reserved: u64,
}
~~~

在 MSL 侧声明完全对应的 `struct GpuTileSummary`（使用 `ulong` 字段），并在 Rust 侧通过编译期断言 `const _: () = assert!(core::mem::size_of::<GpuTileSummary>() == 64);` 锁死布局。

### 3.3 Threadgroup（256 线程 = 16 KiB 分片）无分歧内核算法（`kernel.metal`）
设每个 Threadgroup 固定配置 `threads_per_threadgroup = 256`，线程局部索引 `tid` 范围 `0..256`，分片索引 `tg_id`，当前批次起始传入转义标志 `batch_incoming_escape`（`0` 或 `1`）：

1. **Step 1 — 分片起始转义回溯（仅 `tid == 0` 执行）**：
   - 计算当前分片在批次缓冲区内的字节偏移 `tile_offset = tg_id * 16384ul`。
   - 若 `tile_offset == 0`，则 `tile_in_esc = (batch_incoming_escape != 0)`。
   - 若 `tile_offset > 0`：先检查前 1 字节 `batch_ptr[tile_offset - 1] != 0x5C`（绝大多数正常数据在此 1 次读取后立即判定 `tile_in_esc = false`）；若命中 `0x5C`，则按 8 字节对齐步长向前快速扫描连续 `0x5C5C5C5C5C5C5C5Cul` 字并补扫剩余单字节，统计紧邻 `tile_offset` 之前的连续 `\` 数量 `run_len`。若回溯一直抵达 `pos == 0`，则 `tile_in_esc = ((run_len & 1ul) != 0) ^ (batch_incoming_escape != 0)`；否则 `tile_in_esc = ((run_len & 1ul) != 0)`。写入 `threadgroup` 共享变量供全组读取。

2. **Step 2 — 64 字节合并加载与四路掩码生成**：
   - 每个线程 `tid` 读取 `batch_ptr + tile_offset + tid * 64` 处的连续 64 字节（4 个 `uchar16` 或 8 个 `ulong`），在寄存器内无分支构造 `bs_mask`、`quote_mask`、`nl_mask` 与 `struct_mask`（64 位掩码定义与 `SPEC-P2.md` 严格一致：bit `i` 对应第 `i` 字节）。

3. **Step 3 — 线程组级超前进位反斜杠消解（基于 64 为偶数的结合律扫描）**：
   - 由于 64 是偶数，当某线程 `bs_mask == 0xFFFFFFFFFFFFFFFFul` 时，该 64 字节块会将传入转义奇偶原样透传（`prop = true, gen = false`）；当 `bs_mask != 0xFFFFFFFFFFFFFFFFul` 时，该块传出转义仅由自身尾部连续 `\` 决定，与传入转义无关（`prop = false, gen = resolve_escapes_64(bs_mask, false).outgoing_carry`）。
   - 定义结合算子：左状态 `(g_L, p_L)` 与右状态 `(g_R, p_R)` 合并为 `(g_R || (p_R && g_L), p_R && p_L)`。
   - 在 `threadgroup` 共享内存中对 256 个线程执行 8 步并行前缀归约，直接求得每个线程的精确传入转义：
     - `tid == 0`: `in_esc = tile_in_esc`
     - `tid > 0`: `in_esc = prefix_g[tid - 1] || (prefix_p[tid - 1] && tile_in_esc)`
     - 分片整体传出转义（由 `tid == 255` 产出）：`tile_out_esc = prefix_g[255] || (prefix_p[255] && tile_in_esc)`。
   - 每个线程调用与阶段二完全等价的 `resolve_escapes_64(bs_mask, in_esc)` 得到各自的 `escaped_mask`，计算 `clean_q = quote_mask & ~escaped_mask`。

4. **Step 4 — 两级 `Prefix-XOR` 字符串区间与双奇偶归约**：
   - **第一级（寄存器内）**：对 `clean_q` 执行 6 步移位异或（`1, 2, 4, 8, 16, 32`）得到 `local_px`，取最高位 `uint q_parity = uint(local_px >> 63)`。
   - **第二级（片上共享内存）**：对 256 个线程的 `q_parity` 执行排他前缀异或（Exclusive Prefix-XOR）得到 `prior_parity`（`0` 或 `1`），计算 `ulong local_in_string = prior_parity ? ~local_px : local_px`。
   - 计算 `closed_struct`、`open_struct`、`closed_nl`、`open_nl` 四个掩码，使用 MSL 内置 `popcount()` 得到 5 个局部计数值，在 `threadgroup` 内存内完成 256 线程树状求和，连同 `tid == 255` 的最高位换行标志与 `tile_out_esc` 一并由 `tid == 0` 写入 `out_summaries[tg_id]`。

5. **Step 5 — CPU 侧双缓冲流水线与汇总归约**：
   - 将所有批次产出的 `GpuTileSummary` 转换为 `ChunkRawSummary`，连同 CPU `SimdEngine` 处理的末尾残余切片摘要一起，交给 `prism_core::reduce_summaries` 执行顺序状态归约并校验相邻分片 `outgoing_escape_carry == next_incoming_escape`。

---

## 4. 强制测试矩阵与阶段三基准门禁

1. **无 GPU / Headless 环境优雅降级测试**：当 `MTLCreateSystemDefaultDevice()` 返回空或处于非 macOS 平台时，`MetalEngine::new()` 返回明确的不可用状态而不触发 `panic` 或段错误，`--engine auto` 平滑落回 `SimdEngine`。
2. **极端跨分片转义与长串测试**：
   - 构造连续 `40,000` 个 `\`（横跨两个以上 `16 KiB` Threadgroup 分片）后接 `"` 的输入；
   - 构造横跨多个 `256 MiB` 批次边界的未闭合/闭合巨型字符串；
   - 构造文件长度为 `16384 * 3 + 1`、`16384 * 3 + 4096`、`0`、`63`、`64`、`16384` 等精细边界，校验 `MetalEngine` 与 `SimdEngine`、`scan_contiguous_oracle` 结果逐字段相等。
3. **`proptest` 四方差分模糊测试**：不少于 `1,000` 组随机高密度转义与二进制畸形样本（在支持 Metal 的机器上强制跑真 GPU 路径），验证 `MetalEngine` 零误差。
4. **多尺寸吞吐交叉曲线建档（`docs/bench-p3.md`）**：
   - 在 `/tmp` 依次针对 `16 MiB`、`64 MiB`、`256 MiB`、`1 GiB`（磁盘与内存允许时加测 `4 GiB`）脏 NDJSON 数据集，使用 `--repeat 5 --verify-oracle` 对比 `simd --threads 0` 与 `metal`，记录各自的中位 `scan_ms`、总耗时与 `GB/s` / `GiB/s` 带宽，找出本机 GPU 超过多核 CPU SIMD 的真实文件体积交叉点，测试后清理临时大文件。
