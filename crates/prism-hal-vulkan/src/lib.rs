//! WGSL tile kernels with an asynchronous two-slot staging ring. Linux and
//! Windows select Vulkan. macOS runs the same shader through wgpu's Metal API.
mod ring;

use prism_core::{
    ChunkKernel, ChunkPlan, ChunkRawSummary, MmapFile, PrismError, ScanStats, SummaryReducer,
};
use prism_hal_simd::{
    sieve::{sieve_tile, SieveTile, MAX_ANCHORS, MAX_ANCHOR_BYTES, TILE_BYTES},
    SimdEngine,
};
use ring::{Slot, Ticket};
use std::{
    collections::VecDeque,
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const DEFAULT_BATCH_BYTES: usize = 32 * 1024 * 1024;
const SCAN_WORDS: usize = 8;
const SIEVE_WORDS: usize = 1025;
const PARAM_WORDS: usize = 2 + MAX_ANCHORS + MAX_ANCHORS * (MAX_ANCHOR_BYTES / 4);

#[derive(Clone, Copy)]
enum Mode {
    Scan,
    Sieve,
}
impl Mode {
    fn words(self) -> usize {
        match self {
            Self::Scan => SCAN_WORDS,
            Self::Sieve => SIEVE_WORDS,
        }
    }

    fn batch_bytes(self, whole_tiles: usize, capacity: usize) -> usize {
        match self {
            Self::Scan => capacity,
            // File queries supply bounded windows smaller than the default
            // ring slots. Give both slots work when there are at least two
            // tiles, so the second upload can overlap the first dispatch.
            Self::Sieve => (whole_tiles.div_ceil(2) * TILE_BYTES).min(capacity),
        }
    }
}
fn failure(message: impl fmt::Display) -> PrismError {
    PrismError::Vulkan(message.to_string())
}

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("one output word"))
}

fn params(anchors: &[Vec<u8>]) -> [u8; PARAM_WORDS * 4] {
    let mut bytes = [0; PARAM_WORDS * 4];
    // Unsupported sets conservatively retain every tile.
    if anchors.len() <= MAX_ANCHORS && anchors.iter().all(|a| a.len() <= MAX_ANCHOR_BYTES) {
        bytes[4..8].copy_from_slice(&(anchors.len() as u32).to_le_bytes());
        for (i, a) in anchors.iter().enumerate() {
            let offset = (2 + i) * 4;
            bytes[offset..offset + 4].copy_from_slice(&(a.len() as u32).to_le_bytes());
            let start = (2 + MAX_ANCHORS) * 4 + i * MAX_ANCHOR_BYTES;
            bytes[start..start + a.len()].copy_from_slice(a);
        }
    }
    bytes
}

// All GPU tiles have an even length. Every trailing eight-slash word
// preserves parity; the first mixed word determines it regardless of input.
fn tile_outgoing(tile: &[u8], incoming: bool) -> bool {
    if tile.last() != Some(&b'\\') {
        return false;
    }
    for word in tile.rchunks_exact(8) {
        let diff =
            u64::from_le_bytes(word.try_into().expect("eight-byte lane")) ^ 0x5c5c_5c5c_5c5c_5c5c;
        if diff != 0 {
            return (diff.leading_zeros() / 8) % 2 != 0;
        }
    }
    incoming
}

pub struct VulkanEngine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scan_pipeline: wgpu::ComputePipeline,
    sieve_pipeline: wgpu::ComputePipeline,
    slots: Mutex<[Slot; 2]>,
    errors: Arc<Mutex<Option<String>>>,
    capacity: usize,
    info: wgpu::AdapterInfo,
}

fn software(info: &wgpu::AdapterInfo) -> bool {
    let name = info.name.to_ascii_lowercase();
    info.device_type == wgpu::DeviceType::Cpu
        || ["lavapipe", "llvmpipe", "swiftshader"]
            .iter()
            .any(|s| name.contains(s))
}

impl VulkanEngine {
    /// Explicit selection permits CPU Vulkan implementations such as Lavapipe.
    pub fn new(batch_bytes: usize) -> Result<Self, PrismError> {
        Self::create(batch_bytes, true)
    }
    pub fn for_tests(batch_bytes: usize) -> Result<Self, PrismError> {
        Self::new(batch_bytes)
    }
    /// Reject software adapters before creating devices, pipelines, or ring buffers.
    pub fn for_auto(batch_bytes: usize) -> Result<Self, PrismError> {
        Self::create(batch_bytes, false)
    }
    pub fn name(&self) -> &str {
        &self.info.name
    }
    pub fn is_software(&self) -> bool {
        software(&self.info)
    }
    pub fn adapter_backend(&self) -> &'static str {
        match self.info.backend {
            wgpu::Backend::Metal => "metal",
            _ => "vulkan",
        }
    }

    fn create(batch_bytes: usize, allow_software: bool) -> Result<Self, PrismError> {
        if batch_bytes < TILE_BYTES {
            return Err(PrismError::InvalidChunkSize);
        }
        let backends = if cfg!(target_os = "macos") {
            wgpu::Backends::METAL
        } else {
            wgpu::Backends::VULKAN
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let adapter = instance
            .enumerate_adapters(backends)
            .into_iter()
            .filter(|a| {
                let limits = a.limits();
                (allow_software || !software(&a.get_info()))
                    && a.get_downlevel_capabilities()
                        .flags
                        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
                    && limits.max_compute_workgroup_size_x >= 128
                    && limits.max_compute_invocations_per_workgroup >= 128
                    && limits.max_storage_buffers_per_shader_stage >= 3
                    && limits.max_compute_workgroup_storage_size >= 8192
            })
            .min_by_key(|a| {
                let info = a.get_info();
                (
                    software(&info),
                    match info.device_type {
                        wgpu::DeviceType::DiscreteGpu => 0,
                        wgpu::DeviceType::IntegratedGpu => 1,
                        _ => 2,
                    },
                )
            })
            .ok_or(PrismError::VulkanUnavailable)?;
        let info = adapter.get_info();
        let limits = adapter.limits();
        let capacity = (batch_bytes as u64)
            .min(limits.max_buffer_size)
            .min(u64::from(limits.max_storage_buffer_binding_size))
            .min(u64::from(limits.max_compute_workgroups_per_dimension) * TILE_BYTES as u64)
            as usize
            / TILE_BYTES
            * TILE_BYTES;
        if capacity == 0 {
            return Err(PrismError::VulkanUnavailable);
        }
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("prism WGSL compute"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(failure)?;
        let errors = Arc::new(Mutex::new(None));
        let uncaptured = Arc::clone(&errors);
        device.on_uncaptured_error(Box::new(move |e| {
            if let Ok(mut first) = uncaptured.lock() {
                first.get_or_insert_with(|| e.to_string());
            }
        }));
        let lost = Arc::clone(&errors);
        device.set_device_lost_callback(move |reason, msg| {
            if let Ok(mut first) = lost.lock() {
                first.get_or_insert_with(|| format!("device lost ({reason:?}): {msg}"));
            }
        });
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("prism WGSL tiles"),
            source: wgpu::ShaderSource::Wgsl(include_str!("kernel.wgsl").into()),
        });
        let entry = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            count: None,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("prism WGSL tile layout"),
            entries: &[entry(0, true), entry(1, false), entry(2, true)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("prism WGSL pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: name,
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let scan_pipeline = pipeline("scan_tiles");
        let sieve_pipeline = pipeline("sieve_tiles_kernel");
        if let Some(e) = pollster::block_on(device.pop_error_scope()) {
            return Err(failure(e));
        }
        let slots = Mutex::new(std::array::from_fn(|_| {
            Slot::new(&device, &layout, capacity)
        }));
        let engine = Self {
            device,
            queue,
            scan_pipeline,
            sieve_pipeline,
            slots,
            errors,
            capacity,
            info,
        };
        engine.check_device()?;
        Ok(engine)
    }

    fn check_device(&self) -> Result<(), PrismError> {
        if let Some(error) = self.errors.lock().map_err(failure)?.as_ref() {
            Err(failure(error))
        } else {
            Ok(())
        }
    }

    // Read back in submission order while allowing two outstanding batches.
    // Each tile gets its entry carry from a bounded host suffix walk. The GPU
    // computes its outgoing carry independently; ordered reduction checks them.
    fn batches(
        &self,
        bytes: &[u8],
        mut incoming: bool,
        anchors: &[Vec<u8>],
        mode: Mode,
        mut consume: impl FnMut(&[u8], bool) -> Result<(), PrismError>,
    ) -> Result<bool, PrismError> {
        if bytes.is_empty() {
            return Ok(incoming);
        }
        let slots = self.slots.lock().map_err(failure)?;
        self.check_device()?;
        let batch_size = mode.batch_bytes(bytes.len() / TILE_BYTES, self.capacity);
        let mut arguments = params(anchors).to_vec();
        arguments.resize(
            (PARAM_WORDS + bytes.len().min(batch_size) / TILE_BYTES) * 4,
            0,
        );
        let mut pending = VecDeque::<(usize, Ticket)>::with_capacity(2);
        let mut result = Ok(());
        for (i, batch) in bytes.chunks(batch_size).enumerate() {
            if pending.len() == 2 {
                let (slot, ticket) = pending.pop_front().expect("two pending slots");
                result = slots[slot].collect(self, ticket, &mut consume);
                if result.is_err() {
                    break;
                }
            }
            let slot = i % 2;
            let batch_in = incoming;
            arguments[..4].copy_from_slice(&u32::from(batch_in).to_le_bytes());
            let params_len = (PARAM_WORDS + batch.len() / TILE_BYTES) * 4;
            for (tile, entry) in batch
                .chunks_exact(TILE_BYTES)
                .zip(arguments[PARAM_WORDS * 4..params_len].chunks_exact_mut(4))
            {
                entry.copy_from_slice(&u32::from(incoming).to_le_bytes());
                incoming = tile_outgoing(tile, incoming);
            }
            let ticket = slots[slot].submit(self, batch, batch_in, &arguments[..params_len], mode);
            pending.push_back((slot, ticket));
        }
        while let Some((slot, ticket)) = pending.pop_front() {
            let next = slots[slot].collect(self, ticket, &mut consume);
            result = result.and(next);
        }
        // A failed mapping cannot be reused as a healthy slot.
        if let Err(error) = &result {
            self.errors
                .lock()
                .map_err(failure)?
                .get_or_insert_with(|| error.to_string());
        }
        result.map(|()| incoming)
    }

    pub fn scan(&self, mmap: &MmapFile, plan: &ChunkPlan) -> Result<ScanStats, PrismError> {
        self.scan_inner(mmap, plan, false).map(|(stats, _)| stats)
    }

    pub fn scan_profiled(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
    ) -> Result<(ScanStats, Duration), PrismError> {
        self.scan_inner(mmap, plan, true)
    }

    fn scan_inner(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        profile: bool,
    ) -> Result<(ScanStats, Duration), PrismError> {
        let bytes = mmap.as_slice();
        plan.validate_layout(bytes)?;
        let residue = plan.tail_residue.map_or(0, |t| t.len);
        // Staging copies also admit complete tiles within a native page (for
        // example on 64 KiB-page Linux). Only the final partial tile needs SIMD.
        let end = bytes.len() / TILE_BYTES * TILE_BYTES;
        let mut reducer = SummaryReducer::default();
        let mut reduce_time = Duration::ZERO;
        let tail_in = self.batches(&bytes[..end], false, &[], Mode::Scan, |data, first_in| {
            let start = profile.then(Instant::now);
            for (index, tile) in data.chunks_exact(SCAN_WORDS * 4).enumerate() {
                let flags = word(tile, 6);
                let incoming = word(tile, 7);
                if word(tile, 0) != TILE_BYTES as u32
                    || flags > 7
                    || incoming > 1
                    || (index == 0 && (incoming != 0) != first_in)
                {
                    return Err(PrismError::Invariant("invalid WGSL scan tile"));
                }
                reducer.push(
                    incoming != 0,
                    ChunkRawSummary {
                        bytes_len: TILE_BYTES as u64,
                        clean_quotes: word(tile, 1).into(),
                        structural_when_closed: word(tile, 2).into(),
                        structural_when_open: word(tile, 3).into(),
                        newlines_when_closed: word(tile, 4).into(),
                        newlines_when_open: word(tile, 5).into(),
                        last_byte_nl_when_closed: flags & 1 != 0,
                        last_byte_nl_when_open: flags & 2 != 0,
                        outgoing_escape_carry: flags & 4 != 0,
                    },
                )?;
            }
            if let Some(start) = start {
                reduce_time += start.elapsed();
            }
            Ok(())
        })?;
        let tail = SimdEngine::detect().scan_slice(&bytes[end..], tail_in);
        let start = profile.then(Instant::now);
        reducer.push(tail_in, tail)?;
        let stats = reducer.finish(plan.chunks.len(), residue);
        if end == bytes.len() && stats.trailing_backslash_carry_at_eof != tail_in {
            return Err(PrismError::Invariant("WGSL terminal escape carry"));
        }
        if stats.bytes_scanned != bytes.len() as u64 {
            return Err(PrismError::Invariant("WGSL scan coverage"));
        }
        if let Some(start) = start {
            reduce_time += start.elapsed();
        }
        Ok((stats, reduce_time))
    }

    pub fn sieve(
        &self,
        bytes: &[u8],
        incoming_escape: bool,
        anchors: &[Vec<u8>],
    ) -> Result<Vec<SieveTile>, PrismError> {
        let end = bytes.len() / TILE_BYTES * TILE_BYTES;
        let mut result = Vec::with_capacity(bytes.len().div_ceil(TILE_BYTES));
        let mut expected = incoming_escape;
        let carry = self.batches(
            &bytes[..end],
            incoming_escape,
            anchors,
            Mode::Sieve,
            |data, first_in| {
                if expected != first_in {
                    return Err(PrismError::Invariant("WGSL sieve batch carry"));
                }
                for tile in data.chunks_exact(SIEVE_WORDS * 4) {
                    let flags = word(tile, 1024);
                    if flags > 15 || (flags & 8 != 0) != expected {
                        return Err(PrismError::Invariant("invalid WGSL sieve tile"));
                    }
                    let mask =
                        |i| u64::from(word(tile, 2 * i)) | (u64::from(word(tile, 2 * i + 1)) << 32);
                    expected = flags & 4 != 0;
                    result.push(SieveTile {
                        newlines: std::array::from_fn(mask),
                        outside_newlines: std::array::from_fn(|i| mask(i + 256)),
                        odd_quotes: flags & 1 != 0,
                        candidate: flags & 2 != 0,
                        outgoing_escape: expected,
                    });
                }
                Ok(())
            },
        )?;
        if carry != expected {
            return Err(PrismError::Invariant("WGSL sieve terminal carry"));
        }
        if end < bytes.len() {
            result.push(sieve_tile(&bytes[end..], carry, anchors, false));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_windows_can_fill_both_slots_below_the_default_capacity() {
        let window = 8 * 1024 * 1024;
        let capacity = DEFAULT_BATCH_BYTES;
        assert_eq!(
            Mode::Sieve.batch_bytes(window / TILE_BYTES, capacity),
            window / 2
        );
        assert_eq!(Mode::Sieve.batch_bytes(1, capacity), TILE_BYTES);
        assert_eq!(Mode::Sieve.batch_bytes(3, capacity), 2 * TILE_BYTES);
        assert_eq!(
            Mode::Sieve.batch_bytes(3 * capacity / TILE_BYTES, capacity),
            capacity
        );
        assert_eq!(
            Mode::Scan.batch_bytes(window / TILE_BYTES, capacity),
            capacity
        );
    }
}
