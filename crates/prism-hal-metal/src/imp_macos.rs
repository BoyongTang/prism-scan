use crate::{GpuTileSummary, TILE_BYTES};
use objc2::{
    rc::{autoreleasepool, Retained},
    runtime::ProtocolObject,
};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBarrierScope, MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLCommandQueue, MTLComputeCommandEncoder, MTLComputePipelineState,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLResourceOptions, MTLSize,
};
use prism_core::{
    reduce_summaries, ChunkKernel, ChunkPlan, ChunkRawSummary, MmapFile, PrismError, ScanStats,
};
use prism_hal_simd::{
    sieve::{sieve_tile, SieveTile, MAX_ANCHORS, MAX_ANCHOR_BYTES},
    SimdEngine,
};
use std::{collections::VecDeque, mem, ptr::NonNull};

type Metal<T> = Retained<ProtocolObject<T>>;
type TileResult = (bool, ChunkRawSummary);

const THREADS_PER_TILE: usize = TILE_BYTES / 64;
// Checked by static_assert(sizeof(GroupScratch)) in kernel.metal.
const GROUP_SCRATCH_BYTES: usize = 32;
const TILE_GROUP: MTLSize = MTLSize {
    width: THREADS_PER_TILE,
    height: 1,
    depth: 1,
};

pub struct MetalEngine {
    device: Metal<dyn MTLDevice>,
    queue: Metal<dyn MTLCommandQueue>,
    entry_pipeline: Metal<dyn MTLComputePipelineState>,
    pipeline: Metal<dyn MTLComputePipelineState>,
    sieve_pipeline: Metal<dyn MTLComputePipelineState>,
}

/// Never cache the no-copy input, whose lifetime is tied to a single mmap.
/// Each in-flight command has exclusive use of both shared scratch buffers.
#[derive(Clone)]
struct Scratch {
    entries: Metal<dyn MTLBuffer>,
    output: Metal<dyn MTLBuffer>,
}

/// One caller's reusable GPU storage. Keep Metal buffers local to the
/// submission thread; sharing an engine never shares writable buffers.
pub struct MetalSieve<'a> {
    device: &'a MetalEngine,
    spare: Option<Scratch>,
}

impl MetalSieve<'_> {
    /// Replace a window, reusing only storage from completed commands.
    pub fn sieve_into(
        &mut self,
        mmap: &MmapFile,
        range: std::ops::Range<usize>,
        incoming_escape: bool,
        anchors: &[Vec<u8>],
        tiles: &mut Vec<SieveTile>,
    ) -> Result<(), PrismError> {
        tiles.clear();
        let bytes = mmap.as_slice().get(range).ok_or(PrismError::Invariant(
            "Metal sieve range exceeds the mapped input",
        ))?;
        autoreleasepool(|_| {
            self.device.sieve_inner(
                bytes,
                mmap.page_size(),
                incoming_escape,
                anchors,
                tiles,
                &mut self.spare,
            )
        })
    }
}

// hasUnifiedMemory is available starting with macOS Catalina.
fn device() -> Option<Metal<dyn MTLDevice>> {
    if objc2::available!(macos = 10.15) {
        MTLCreateSystemDefaultDevice().filter(|d| d.hasUnifiedMemory())
    } else {
        None
    }
}

impl MetalEngine {
    pub fn is_available() -> bool {
        autoreleasepool(|_| device().is_some())
    }

    pub fn new() -> Result<Self, PrismError> {
        autoreleasepool(|_| {
            let device = device().ok_or(PrismError::MetalUnavailable)?;
            let library = device
                .newLibraryWithSource_options_error(
                    &NSString::from_str(include_str!("kernel.metal")),
                    None,
                )
                .map_err(|e| PrismError::Metal(format!("shader compilation: {e}")))?;
            let make_pipeline = |name: &str| {
                let function = library
                    .newFunctionWithName(&NSString::from_str(name))
                    .ok_or_else(|| PrismError::Metal(format!("missing {name} entry point")))?;
                let pipeline = device
                    .newComputePipelineStateWithFunction_error(&function)
                    .map_err(|e| PrismError::Metal(format!("compute pipeline {name}: {e}")))?;
                let width = pipeline.threadExecutionWidth();
                if width == 0
                    || THREADS_PER_TILE % width != 0
                    || pipeline.maxTotalThreadsPerThreadgroup() < THREADS_PER_TILE
                {
                    return Err(PrismError::Metal(format!(
                        "{name} cannot dispatch complete SIMD groups in a 256-thread tile (width {width})"
                    )));
                }
                Ok(pipeline)
            };
            let entry_pipeline = make_pipeline("prepare_entries")?;
            let pipeline = make_pipeline("scan_tiles")?;
            let sieve_pipeline = make_pipeline("sieve_tiles_kernel")?;
            let queue = device
                .newCommandQueue()
                .ok_or_else(|| PrismError::Metal("cannot create command queue".into()))?;
            Ok(Self {
                device,
                queue,
                entry_pipeline,
                pipeline,
                sieve_pipeline,
            })
        })
    }

    /// Scan complete, doubly aligned tiles on the GPU and both edges on SIMD.
    pub fn scan(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<ScanStats, PrismError> {
        autoreleasepool(|_| self.scan_inner(mmap.as_slice(), mmap.page_size(), plan, batch_bytes))
    }

    /// Time the ordered host reduction after all GPU commands have completed.
    pub fn scan_profiled(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<(ScanStats, std::time::Duration), PrismError> {
        let mut reduce_time = std::time::Duration::ZERO;
        let stats = autoreleasepool(|_| {
            self.scan_inner_profiled(
                mmap.as_slice(),
                mmap.page_size(),
                plan,
                batch_bytes,
                Some(&mut reduce_time),
            )
        })?;
        Ok((stats, reduce_time))
    }

    /// Sieve native-page-aligned, complete 16 KiB tiles of this mapping.
    /// Compute each LF bitmap on the range's original tile grid. A mapped
    /// start between 16 KiB boundaries uses SIMD for those same tiles.
    /// The caller handles the final partial tile. Quote state is relative to
    /// a closed string on tile entry; escape state is carried between tiles.
    pub fn sieve(
        &self,
        mmap: &MmapFile,
        range: std::ops::Range<usize>,
        incoming_escape: bool,
        anchors: &[Vec<u8>],
    ) -> Result<Vec<SieveTile>, PrismError> {
        let mut tiles = Vec::new();
        self.sieve_session()
            .sieve_into(mmap, range, incoming_escape, anchors, &mut tiles)?;
        Ok(tiles)
    }

    pub fn sieve_session(&self) -> MetalSieve<'_> {
        MetalSieve {
            device: self,
            spare: None,
        }
    }

    fn sieve_inner(
        &self,
        bytes: &[u8],
        page: usize,
        incoming_escape: bool,
        anchors: &[Vec<u8>],
        result: &mut Vec<SieveTile>,
        spare: &mut Option<Scratch>,
    ) -> Result<(), PrismError> {
        if bytes.is_empty() {
            return Ok(());
        }
        if bytes.as_ptr() as usize % page != 0 || bytes.len() % page.max(TILE_BYTES) != 0 {
            return Err(PrismError::Invariant("invalid mapped Metal sieve range"));
        }
        if bytes.as_ptr() as usize % TILE_BYTES != 0 {
            // Each result describes a tile on the caller's grid. Peeling a
            // prefix here would shift every LF bit and anchor boundary.
            let mut carry = incoming_escape;
            result.extend(bytes.chunks_exact(TILE_BYTES).map(|chunk| {
                let tile = sieve_tile(chunk, carry, anchors, false);
                carry = tile.outgoing_escape;
                tile
            }));
            return Ok(());
        }
        let args = SieveArgs::new(anchors);
        let mut incoming = incoming_escape;
        result.reserve(bytes.len() / TILE_BYTES);
        let quantum = page.max(TILE_BYTES);
        let batch = self
            .device
            .maxBufferLength()
            .min(crate::DEFAULT_BATCH_BYTES)
            / quantum
            * quantum;
        if batch == 0 {
            return Err(PrismError::InvalidChunkSize);
        }
        for block in bytes.chunks(batch) {
            let mut flight = self.submit(block, page, incoming, Some(&args), spare.take())?;
            flight.wait()?;
            // SAFETY: Only sieve_tiles_kernel has been submitted for this
            // output, and the completed dispatch wrote one fully initialized
            // C-layout GpuSieveTile per group. It contains only u64 fields.
            let tiles = unsafe { flight.rows::<GpuSieveTile>()? };
            for tile in tiles {
                if tile.flags > 15 || ((tile.flags & 8 != 0) != incoming) {
                    return Err(PrismError::Invariant("invalid Metal sieve tile carry"));
                }
                incoming = tile.flags & 4 != 0;
                result.push(SieveTile {
                    newlines: tile.newlines,
                    outside_newlines: tile.outside,
                    odd_quotes: tile.flags & 1 != 0,
                    candidate: tile.flags & 2 != 0,
                    outgoing_escape: incoming,
                });
            }
            if incoming != flight.outgoing {
                return Err(PrismError::Invariant("Metal sieve terminal escape carry"));
            }
            // No borrowed rows or GPU work remain at the next submission.
            *spare = Some(flight.scratch.clone());
        }
        Ok(())
    }

    fn scan_inner(
        &self,
        bytes: &[u8],
        page: usize,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<ScanStats, PrismError> {
        self.scan_inner_profiled(bytes, page, plan, batch_bytes, None)
    }

    fn scan_inner_profiled(
        &self,
        bytes: &[u8],
        page: usize,
        plan: &ChunkPlan,
        batch_bytes: usize,
        reduce_time: Option<&mut std::time::Duration>,
    ) -> Result<ScanStats, PrismError> {
        plan.validate_layout(bytes)?;
        if page != plan.page_size {
            return Err(PrismError::Invariant(
                "Metal plan and mapping page sizes differ",
            ));
        }
        if batch_bytes == 0 {
            return Err(PrismError::InvalidChunkSize);
        }
        let residue = plan.tail_residue.map_or(0, |t| t.len);
        let quantum = page.max(TILE_BYTES);
        // Both alignments are powers of two. A 4 KiB-aligned mapping can
        // begin between 16 KiB boundaries, even at file offset zero.
        let gpu_start = bytes.as_ptr().align_offset(quantum).min(bytes.len());
        let gpu_len = (bytes.len() - gpu_start) / quantum * quantum;
        let gpu_end = gpu_start + gpu_len;
        let batch = batch_bytes.min(self.device.maxBufferLength()) / quantum * quantum;
        if gpu_len > 0 && batch == 0 {
            return Err(PrismError::Metal(
                "batch limit is smaller than one aligned tile".into(),
            ));
        }
        let mut results = Vec::with_capacity(gpu_len / TILE_BYTES + 2);
        let mut pending = VecDeque::<Flight<'_>>::with_capacity(2);
        let simd = SimdEngine::detect();
        let mut incoming = false;
        if gpu_start > 0 {
            let head = simd.scan_slice(&bytes[..gpu_start], false);
            incoming = head.outgoing_escape_carry;
            results.push((false, head));
        }
        let submit_result = (|| {
            for block in bytes[gpu_start..gpu_end].chunks(batch.max(1)) {
                let spare = if pending.len() == 2 {
                    let completed = pending.pop_front().unwrap();
                    let scratch = completed.scratch.clone();
                    completed.collect(&mut results)?;
                    Some(scratch)
                } else {
                    None
                };
                let flight = self.submit(block, page, incoming, None, spare)?;
                incoming = flight.outgoing;
                pending.push_back(flight);
            }
            // The last (up to two) command buffers are still in flight here.
            let tail = &bytes[gpu_end..];
            Ok::<_, PrismError>(
                (!tail.is_empty()).then(|| (incoming, simd.scan_slice(tail, incoming))),
            )
        })();

        // Even a submission error or failed GPU batch must drain every other
        // submitted job. collect() checks status and only reads a completed job.
        let mut drain_result = Ok(());
        while let Some(flight) = pending.pop_front() {
            let current = flight.collect(&mut results);
            drain_result = drain_result.and(current);
        }
        let tail = submit_result?;
        drain_result?;
        results.extend(tail);
        let begin = reduce_time.as_ref().map(|_| std::time::Instant::now());
        let stats = reduce_summaries(results, plan.chunks.len(), residue)?;
        if stats.bytes_scanned != bytes.len() as u64 {
            return Err(PrismError::Invariant(
                "Metal summaries do not cover the input",
            ));
        }
        if let (Some(elapsed), Some(begin)) = (reduce_time, begin) {
            *elapsed = begin.elapsed();
        }
        Ok(stats)
    }

    fn scratch(
        &self,
        groups: usize,
        stride: usize,
        previous: Option<Scratch>,
    ) -> Result<Scratch, PrismError> {
        let entries = groups + groups.div_ceil(THREADS_PER_TILE);
        let output = groups * stride;
        if let Some(buffers) = previous {
            if buffers.output.length() >= output && buffers.entries.length() >= entries {
                return Ok(buffers);
            }
        }
        let allocate = |len| {
            self.device
                .newBufferWithLength_options(len, MTLResourceOptions::StorageModeShared)
                .ok_or_else(|| PrismError::Metal("cannot allocate tile scratch buffers".into()))
        };
        Ok(Scratch {
            entries: allocate(entries)?,
            output: allocate(output)?,
        })
    }

    fn prepare_tile_entries(
        &self,
        encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
        input: &ProtocolObject<dyn MTLBuffer>,
        entries: &ProtocolObject<dyn MTLBuffer>,
        bytes: &[u8],
        incoming: bool,
    ) -> Result<bool, PrismError> {
        let groups = bytes.len() / TILE_BYTES;
        // Seed one four-MiB stripe at a time; touching every mmap page on the
        // CPU incurs sparse page faults even when ordinary JSON ends in LF.
        const STRIPE_TILES: usize = THREADS_PER_TILE;
        let stripes = groups.div_ceil(STRIPE_TILES);
        let tiles = u32::try_from(groups).map_err(|_| PrismError::InvalidChunkSize)?;
        let mut outgoing = incoming;
        // SAFETY: scratch() checked capacity for groups entries and stripes
        // seeds. The buffer is new or was returned after GPU completion.
        // This submission has exclusive use and initializes every seed before
        // encoding any GPU access, even when a prior batch had more tiles.
        let seeds = unsafe {
            std::slice::from_raw_parts_mut(
                entries
                    .contents()
                    .cast::<mem::MaybeUninit<u8>>()
                    .as_ptr()
                    .add(groups),
                stripes,
            )
        };
        for (seed, stripe) in seeds
            .iter_mut()
            .zip(bytes.chunks(STRIPE_TILES * TILE_BYTES))
        {
            seed.write(u8::from(outgoing));
            outgoing = prism_core::chunk::escape_at_end(stripe, outgoing);
        }
        encoder.setComputePipelineState(&self.entry_pipeline);
        // SAFETY: prepare_entries dispatches one group per stripe and guards
        // all partial-stripe lanes by tiles. Input spans whole aligned tiles.
        // It reads the initialized seeds, writes exactly groups distinct entry
        // bytes and uses one 32-byte GroupScratch per hardware SIMD group.
        // Flight retains input, entries and the mmap borrow through completion.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(input), 0, 0);
            encoder.setBuffer_offset_atIndex(Some(entries), 0, 2);
            encoder.setBytes_length_atIndex(NonNull::from(&tiles).cast(), mem::size_of::<u32>(), 3);
            encoder.setThreadgroupMemoryLength_atIndex(
                GROUP_SCRATCH_BYTES
                    * (THREADS_PER_TILE / self.entry_pipeline.threadExecutionWidth()),
                0,
            );
        }
        encoder.dispatchThreadgroups_threadsPerThreadgroup(
            MTLSize {
                width: stripes,
                height: 1,
                depth: 1,
            },
            TILE_GROUP,
        );
        encoder.memoryBarrierWithScope(MTLBarrierScope::Buffers);
        Ok(outgoing)
    }

    fn submit<'a>(
        &self,
        bytes: &'a [u8],
        page: usize,
        incoming: bool,
        sieve: Option<&SieveArgs>,
        spare: Option<Scratch>,
    ) -> Result<Flight<'a>, PrismError> {
        let len = bytes.len();
        let pointer = bytes.as_ptr();
        if pointer as usize % page != 0
            || pointer as usize % TILE_BYTES != 0
            || len == 0
            || len % page != 0
            || len % TILE_BYTES != 0
            || len > self.device.maxBufferLength()
        {
            return Err(PrismError::Invariant(
                "unaligned or oversized Metal no-copy batch",
            ));
        }
        let groups = len / TILE_BYTES;
        let options = MTLResourceOptions::StorageModeShared;
        let pointer = NonNull::from(bytes).cast();
        // SAFETY: bytes is a subrange of one stable MmapFile VM region. Its
        // address and nonzero length are multiples of both the OS page and
        // 16 KiB, and len is within maxBufferLength. The shader only reads
        // buffer 0. The nil deallocator leaves ownership with the mapping.
        // Flight retains its borrow and waits for the command before either
        // buffer or mmap can be released.
        let input = unsafe {
            self.device
                .newBufferWithBytesNoCopy_length_options_deallocator(pointer, len, options, None)
        }
        .ok_or_else(|| PrismError::Metal("cannot wrap mapped input with bytesNoCopy".into()))?;
        if input.contents() != pointer || input.length() != len {
            return Err(PrismError::Invariant(
                "Metal input does not alias the mapped range",
            ));
        }
        let stride = if sieve.is_some() {
            mem::size_of::<GpuSieveTile>()
        } else {
            mem::size_of::<GpuTileSummary>()
        };
        let scratch = self.scratch(groups, stride, spare)?;
        let command = self
            .queue
            .commandBuffer()
            .ok_or_else(|| PrismError::Metal("cannot create command buffer".into()))?;
        let encoder = command
            .computeCommandEncoder()
            .ok_or_else(|| PrismError::Metal("cannot create compute encoder".into()))?;
        let pipeline = if sieve.is_some() {
            &self.sieve_pipeline
        } else {
            &self.pipeline
        };
        let outgoing =
            self.prepare_tile_entries(&encoder, &input, &scratch.entries, bytes, incoming)?;
        encoder.setComputePipelineState(pipeline);
        // SAFETY: Both kernels read exactly the complete page- and tile-aligned
        // input and write one output struct per group. The offsets are zero,
        // Flight retains all three buffers and the mmap borrow through completion.
        // There is one carry byte per group, and one 32-byte MSL GroupScratch
        // per SIMD group (width divides 256, checked at pipeline creation).
        // setBytes copies the initialized sieve constants into command storage.
        unsafe {
            if let Some(args) = sieve {
                // Both kernels use zero offsets. Buffer 3 in the sieve kernel
                // is an initialized 84-byte constant, copied by setBytes.
                encoder.setBytes_length_atIndex(
                    NonNull::from(args).cast(),
                    mem::size_of::<SieveArgs>(),
                    3,
                );
            }
            encoder.setBuffer_offset_atIndex(Some(&scratch.output), 0, 1);
            encoder.setThreadgroupMemoryLength_atIndex(
                GROUP_SCRATCH_BYTES * (THREADS_PER_TILE / pipeline.threadExecutionWidth()),
                0,
            );
        }
        encoder.dispatchThreadgroups_threadsPerThreadgroup(
            MTLSize {
                width: groups,
                height: 1,
                depth: 1,
            },
            TILE_GROUP,
        );
        encoder.endEncoding();
        command.commit();
        Ok(Flight {
            command,
            _input: input,
            scratch,
            bytes,
            incoming,
            outgoing,
            waited: false,
        })
    }
}

struct Flight<'a> {
    command: Metal<dyn MTLCommandBuffer>,
    _input: Metal<dyn MTLBuffer>,
    scratch: Scratch,
    bytes: &'a [u8],
    incoming: bool,
    outgoing: bool,
    waited: bool,
}

impl Flight<'_> {
    fn wait(&mut self) -> Result<(), PrismError> {
        self.command.waitUntilCompleted();
        self.waited = true;
        if self.command.status() != MTLCommandBufferStatus::Completed {
            let reason = self.command.error().map_or_else(
                || format!("unexpected status {:?}", self.command.status()),
                |e| e.to_string(),
            );
            return Err(PrismError::Metal(format!("GPU command failed: {reason}")));
        }
        Ok(())
    }

    // Caller must match T with the submitted MSL output ABI and wait first.
    unsafe fn rows<T>(&self) -> Result<&[T], PrismError> {
        let count = self.bytes.len() / TILE_BYTES;
        let ptr = self.scratch.output.contents().cast::<T>();
        if self.scratch.output.length() < count * mem::size_of::<T>()
            || ptr.as_ptr() as usize % mem::align_of::<T>() != 0
        {
            return Err(PrismError::Invariant("Metal summary buffer layout"));
        }
        // SAFETY: The caller established completion and the exact T written
        // per group. Shared storage is coherent and aligned/sized as checked.
        // Read only this command's initialized prefix. Its borrow cannot
        // outlive Flight, so the storage cannot be reused while borrowed.
        Ok(unsafe { std::slice::from_raw_parts(ptr.as_ptr(), count) })
    }

    fn collect(mut self, into: &mut Vec<TileResult>) -> Result<(), PrismError> {
        self.wait()?;
        // SAFETY: Scan mode writes one completely initialized GpuTileSummary
        // per threadgroup. It consists entirely of u64 values.
        let tiles = unsafe { self.rows::<GpuTileSummary>()? };
        for (i, tile) in tiles.iter().enumerate() {
            let incoming = tile._reserved == 1;
            if tile.bytes_len != TILE_BYTES as u64
                || tile._reserved > 1
                || tile.flags & !7 != 0
                || (i == 0 && incoming != self.incoming)
                || (i + 1 == tiles.len() && (tile.flags & 4 != 0) != self.outgoing)
            {
                return Err(PrismError::Invariant(
                    "invalid GPU tile summary or batch carry",
                ));
            }
            into.push((
                incoming,
                ChunkRawSummary {
                    bytes_len: tile.bytes_len,
                    clean_quotes: tile.clean_quotes,
                    structural_when_closed: tile.structural_when_closed,
                    structural_when_open: tile.structural_when_open,
                    newlines_when_closed: tile.newlines_when_closed,
                    newlines_when_open: tile.newlines_when_open,
                    last_byte_nl_when_closed: tile.flags & 1 != 0,
                    last_byte_nl_when_open: tile.flags & 2 != 0,
                    outgoing_escape_carry: tile.flags & 4 != 0,
                },
            ));
        }
        Ok(())
    }
}

impl Drop for Flight<'_> {
    fn drop(&mut self) {
        if !self.waited {
            // Unwinding also has to finish commands before releasing resources
            // or the mmap borrow. Normal/error paths use collect() for NSError.
            self.command.waitUntilCompleted();
        }
    }
}

#[repr(C)]
struct SieveArgs {
    count: u32,
    lengths: [u32; MAX_ANCHORS],
    bytes: [[u8; MAX_ANCHOR_BYTES]; MAX_ANCHORS],
}

impl SieveArgs {
    fn new(anchors: &[Vec<u8>]) -> Self {
        let mut args = Self {
            count: 0,
            lengths: [0; MAX_ANCHORS],
            bytes: [[0; MAX_ANCHOR_BYTES]; MAX_ANCHORS],
        };
        // Unsupported anchor sets retain every tile, as on CPU.
        if anchors.len() <= MAX_ANCHORS && anchors.iter().all(|a| a.len() <= MAX_ANCHOR_BYTES) {
            args.count = anchors.len() as u32;
            for (i, a) in anchors.iter().enumerate() {
                args.lengths[i] = a.len() as u32;
                args.bytes[i][..a.len()].copy_from_slice(a);
            }
        }
        args
    }
}
#[repr(C)]
struct GpuSieveTile {
    newlines: [u64; 256],
    outside: [u64; 256],
    flags: u64,
}
const _: () = assert!(mem::size_of::<GpuSieveTile>() == 4104);
const _: () = assert!(mem::size_of::<SieveArgs>() == 84);

#[cfg(test)]
mod alignment_tests;
