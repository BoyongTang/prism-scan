# `prism-scan` 阶段五工程规格书（SPEC-P5.md）

- **目标版本标签**：`v0.1.0`（首个正式开源发布版，基于 `v0.1.0-p4` 收官演进）
- **阶段定位**：跨平台 GPU 计算后端（`prism-hal-vulkan`，基于零外部 C++ 编译链依赖的 WGSL/Vulkan 异步双缓冲管线）、CLI `--stats` 硬件带宽剖析面板、对比 `jq` / `ripgrep` 的外部竞品基准套件、双平台 GitHub Actions CI/Release 工作流与旗舰级 `README.md`

---

## 1. 阶段工程目标与关键技术决策

### 1.1 跨平台 GPU 后端的技术选型（避免构建链陷阱）
为了使 Linux（NVIDIA / AMD / Intel Vulkan 驱动及 Ubuntu CI 的 Mesa `lavapipe` 软光栅计算驱动）和 Windows 无需安装庞大的外部 Vulkan C++ SDK 或 `glslc` 编译器即可直接通过 `cargo build --release` 构建，同时允许开发者在 macOS 主力机上本地直接运行并模糊测试该跨平台着色器：
- 新建 `crates/prism-hal-vulkan`，采用纯 Rust 编译 WGSL 着色器的 `wgpu`（启用计算所需的最小特性集；在 Linux/Windows 上优先指定 `Backends::VULKAN`，并提供测试辅助构造函数允许在 macOS 上挂载本地适配器直接对拍同一份 `.wgsl` 着色器）。
- **关键着色器兼容性设计（`vec2<u32>` 替代 `u64`）**：标准 WGSL 与部分通用 Vulkan 驱动默认不开启 `SHADER_INT64` 扩展。因此 `kernel.wgsl` 必须将每个线程负责的 `64` 字节拆分为低 32 字节（`lo: u32`）与高 32 字节（`hi: u32`）两个 32 位掩码：
  - 由于 `32` 同样是偶数，阶段二/三的无分支反斜杠进位公式在 32 位下（`EVEN_BITS_32 = 0x55555555u`，`ODD_BITS_32 = 0xAAAAAAAAu`）完全同构：先对 `lo` 执行 `resolve_escapes_32(bs_lo, in_esc)` 得到 `(esc_lo, mid_esc)`，再对 `hi` 执行 `resolve_escapes_32(bs_hi, mid_esc)` 得到 `(esc_hi, out_esc)`；线程组级 `(gen, prop)` 超前进位判断 `prop = (bs_lo == 0xFFFFFFFFu) && (bs_hi == 0xFFFFFFFFu)`。
  - 32 位 `Prefix-XOR` 仅需 5 步移位异或（`1, 2, 4, 8, 16`），`hi` 段再异或 `(px_lo >> 31)` 传播的奇偶掩码。这套纯 `u32` 位代数可在几乎所有支持 Vulkan 1.1+ 的物理显卡与 CI 软驱动上原生运行。
- **异步双缓冲锁页暂存环（Double-Buffered Staging Ring）**：针对非统一内存的独立显卡场景，预分配 2 组固定容量（默认 `2 × 32 MiB`，可通过 `--batch-mb` 调整）的宿主机映射上传缓冲区与设备侧存储缓冲区，交替执行“CPU 填充下一批 `mmap` 数据切片”与“GPU 计算当前批次”，并在无可用物理 GPU（或适配器识别为纯 CPU 软光栅 `DeviceType::Cpu`）时，在 `--engine auto` 模式下自动让位给原生多核 `SimdEngine`（仅在显式指定 `--engine vulkan` 时强制运行以供 CI 验证）。

### 1.2 `--stats` 硬件遥测诊断面板
为 `prism-cli scan` 与 `prism-cli query` 统一增加 `--stats` 标志：
- **通道隔离强制要求**：`--stats` 的所有诊断输出必须全部写入 **`stderr`**，绝不污染 `stdout` 的 NDJSON 记录流或 `--json` 结果，确保 `prism-cli query '.status >= 500' app.ndjson --stats | head -n 5` 管道完全正常。
- 输出内容包括：操作系统页大小、输入文件字节数、`PhysicalChunk` 与 `TailResidue` 分布、最终选定的计算后端及路由原因（如 `metal-zerocopy (file >= 64 MiB, unified memory)`）、分阶段耗时拆解（`mmap_ms` / `sieve_or_kernel_ms` / `eval_reduce_ms` / `io_write_ms` / `total_ms`）、有效内存扫描带宽（`GB/s` 与 `GiB/s`）以及每秒处理记录数（`M records/s`）。

---

## 2. 竞品对决基准、CI/CD 与开源文档规格

### 2.1 外部竞品对决脚本（`scripts/bench_competitors.sh` 与 `docs/bench-v0.1.0.md`）
编写可复现的一键评测脚本（自动检测本机是否安装 `jq`、`rg`、`wc`，对已安装工具运行同台对比并校验结果行数/计数值一致，未安装工具标注 `N/A`）：
1. **Workload 1（行数/记录定界）**：`wc -l`（仅作无字符串感知物理换行速度上限参考）vs `prism-cli scan`（完整字符串感知 JSON 记录与结构符精确统计）。
2. **Workload 2（高选择率结构化字段过滤写出）**：`jq -c 'select(.status >= 500 and .service == "auth")'` vs `rg '"status":50[0-9]'`（粗略正则对照）vs `prism-cli query '.status >= 500 and .service == "auth"'`（校验 `prism-cli` 与 `jq` 在无裸伪换行标准 NDJSON 数据集上的命中行数完全相等）。
3. **Workload 3（条件数值聚合）**：`jq` 流式求和/统计 vs `prism-cli query '.status >= 500 | stats(.latency_ms)'`。

### 2.2 GitHub Actions 工作流（`.github/workflows/`）
1. **`ci.yml`**（`push` 与 `pull_request` 触发）：
  - **Job 1 (`macos-arm64`)**：运行于 `macos-14`（Apple Silicon 16 KiB 页），执行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --release`（覆盖 NEON 与 Metal 路径）。
  - **Job 2 (`linux-x86_64`)**：运行于 `ubuntu-latest`（4 KiB 页），安装 `mesa-vulkan-drivers`（提供 Lavapipe Vulkan 软驱动以在 CI 中真跑 `prism-hal-vulkan` 着色器对拍！），执行 `fmt`、`clippy` 与 `cargo test --workspace --release`（覆盖 AVX2 与 Vulkan WGSL 路径）。
2. **`release.yml`**（推送 `v*` 标签触发）：
  - 在 `macos-14`（`aarch64-apple-darwin`）与 `ubuntu-latest`（`x86_64-unknown-linux-gnu`）上构建 `--release` 单二进制 `prism-cli`（建议二进制名通过 `[[bin]] name = "prism"` 同时提供简洁命令名 `prism`，或保持 `prism-cli` 统一命名并在 README 保持一致），打包 `tar.gz` 与 `SHA256SUMS` 自动上传至 GitHub Release。

### 2.3 旗舰级 `README.md` 与 `LICENSE`
- 添加根目录 `LICENSE`（标准 MIT 文本）。
- 撰写专业、克制、数据翔实的 `README.md`：
  1. 一句话定位与核心工程特性（虚拟页零拷贝统一内存挂载、无分支 64 位/SIMD 位掩码索引、两级 GPU `Prefix-XOR`、两阶段延迟物化查询引擎）。
  2. **真实实测性能表**：直接汇总 `docs/bench-p1.md` 到 `docs/bench-v0.1.0.md` 的真实本机硬件测试数据（明确标注芯片型号、内存、OS 页大小、数据集参数与复现命令，严禁使用未经实测的夸张口号）。
  3. 四级硬件并行架构图（使用简洁清晰的 Mermaid 流程图或紧凑结构表，避免在窄屏下折行错乱的超宽 ASCII 画框）。
  4. 快速安装、CLI `scan` / `query` / `datagen` / `--stats` 实战示例，以及一键复现 Benchmark 指南。
