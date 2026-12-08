use crate::{GpuTileSummary, TILE_BYTES};
use objc2::{
    rc::{autoreleasepool, Retained},
    runtime::ProtocolObject,
};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder, MTLCommandQueue,
    MTLComputeCommandEncoder, MTLComputePipelineState, MTLCreateSystemDefaultDevice, MTLDevice,
    MTLLibrary, MTLResourceOptions, MTLSize,
};
use prism_core::{
    reduce_summaries, ChunkKernel, ChunkPlan, ChunkRawSummary, MmapFile, PrismError, ScanStats,
};
use prism_hal_simd::SimdEngine;
use std::{collections::VecDeque, mem, ptr::NonNull};

type Metal<T> = Retained<ProtocolObject<T>>;
type TileResult = (bool, ChunkRawSummary);

pub struct MetalEngine {
    device: Metal<dyn MTLDevice>,
    queue: Metal<dyn MTLCommandQueue>,
    pipeline: Metal<dyn MTLComputePipelineState>,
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
            let function = library
                .newFunctionWithName(&NSString::from_str("scan_tiles"))
                .ok_or_else(|| PrismError::Metal("missing scan_tiles entry point".into()))?;
            let pipeline = device
                .newComputePipelineStateWithFunction_error(&function)
                .map_err(|e| PrismError::Metal(format!("compute pipeline: {e}")))?;
            if pipeline.maxTotalThreadsPerThreadgroup() < 256 {
                return Err(PrismError::Metal(
                    "pipeline cannot dispatch 256 threads per tile".into(),
                ));
            }
            let queue = device
                .newCommandQueue()
                .ok_or_else(|| PrismError::Metal("cannot create command queue".into()))?;
            Ok(Self {
                device,
                queue,
                pipeline,
            })
        })
    }

    /// Scan only complete, page-backed tiles on the GPU. The remaining full
    /// 4 KiB pages on Intel and the plan's residual page share one CPU scan.
    pub fn scan(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<ScanStats, PrismError> {
        autoreleasepool(|_| self.scan_inner(mmap, plan, batch_bytes))
    }

    fn scan_inner(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<ScanStats, PrismError> {
        let bytes = mmap.as_slice();
        plan.validate_layout(bytes)?;
        if batch_bytes == 0 {
            return Err(PrismError::InvalidChunkSize);
        }
        let residue = plan.tail_residue.map_or(0, |t| t.len);
        let page = mmap.page_size();
        let quantum = page.max(TILE_BYTES);
        let gpu_end = (bytes.len() - residue) / quantum * quantum;
        let batch = batch_bytes.min(self.device.maxBufferLength()) / quantum * quantum;
        if gpu_end > 0 && batch == 0 {
            return Err(PrismError::Metal(
                "batch limit is smaller than one aligned tile".into(),
            ));
        }
        let mut results = Vec::with_capacity(gpu_end / TILE_BYTES + 1);
        let mut pending = VecDeque::<Flight<'_>>::with_capacity(2);
        let mut incoming = false;
        let submit_result = (|| {
            for block in bytes[..gpu_end].chunks(batch.max(1)) {
                if pending.len() == 2 {
                    pending.pop_front().unwrap().collect(&mut results)?;
                }
                let flight = self.submit(block, page, incoming)?;
                pending.push_back(flight);
                // Look only in this batch. An even-length all-slash batch
                // preserves its input carry, including across many batches.
                incoming = suffix_escape(block, incoming);
            }
            // The last (up to two) command buffers are still in flight here.
            let tail = &bytes[gpu_end..];
            Ok::<_, PrismError>(
                (!tail.is_empty())
                    .then(|| (incoming, SimdEngine::detect().scan_slice(tail, incoming))),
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
        let stats = reduce_summaries(results, plan.chunks.len(), residue)?;
        if stats.bytes_scanned != bytes.len() as u64 {
            return Err(PrismError::Invariant(
                "Metal summaries do not cover the input",
            ));
        }
        Ok(stats)
    }

    fn submit<'a>(
        &self,
        bytes: &'a [u8],
        page: usize,
        incoming: bool,
    ) -> Result<Flight<'a>, PrismError> {
        let len = bytes.len();
        let pointer = bytes.as_ptr();
        if pointer as usize % page != 0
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
        // address and length satisfy the actual OS page size and GPU limits
        // checked above. The shader only reads buffer 0. The nil deallocator
        // leaves ownership with the mapping. Flight retains its borrow and
        // waits for the command before either buffer or mmap can be released.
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
        let output = self
            .device
            .newBufferWithLength_options(groups * mem::size_of::<GpuTileSummary>(), options)
            .ok_or_else(|| PrismError::Metal("cannot allocate tile summaries".into()))?;
        let command = self
            .queue
            .commandBuffer()
            .ok_or_else(|| PrismError::Metal("cannot create command buffer".into()))?;
        let encoder = command
            .computeCommandEncoder()
            .ok_or_else(|| PrismError::Metal("cannot create compute encoder".into()))?;
        encoder.setComputePipelineState(&self.pipeline);
        let carry = u32::from(incoming);
        // SAFETY: These are scan_tiles' three declared arguments. Buffer 0
        // covers groups complete tiles, buffer 1 one output struct per group.
        // Both offsets are zero. setBytes copies this initialized four-byte
        // constant into command storage before the stack variable expires.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(&input), 0, 0);
            encoder.setBuffer_offset_atIndex(Some(&output), 0, 1);
            encoder.setBytes_length_atIndex(NonNull::from(&carry).cast(), mem::size_of::<u32>(), 2);
        }
        encoder.dispatchThreadgroups_threadsPerThreadgroup(
            MTLSize {
                width: groups,
                height: 1,
                depth: 1,
            },
            MTLSize {
                width: 256,
                height: 1,
                depth: 1,
            },
        );
        encoder.endEncoding();
        command.commit();
        Ok(Flight {
            command,
            _input: input,
            output,
            bytes,
            incoming,
            waited: false,
        })
    }
}

fn suffix_escape(bytes: &[u8], incoming: bool) -> bool {
    let run = bytes.iter().rev().take_while(|&&b| b == b'\\').count();
    run % 2 == 1 || (run == bytes.len() && incoming)
}

struct Flight<'a> {
    command: Metal<dyn MTLCommandBuffer>,
    _input: Metal<dyn MTLBuffer>,
    output: Metal<dyn MTLBuffer>,
    bytes: &'a [u8],
    incoming: bool,
    waited: bool,
}

impl Flight<'_> {
    fn collect(mut self, into: &mut Vec<TileResult>) -> Result<(), PrismError> {
        self.command.waitUntilCompleted();
        self.waited = true;
        if self.command.status() != MTLCommandBufferStatus::Completed {
            let reason = self.command.error().map_or_else(
                || format!("unexpected status {:?}", self.command.status()),
                |e| e.to_string(),
            );
            return Err(PrismError::Metal(format!("GPU command failed: {reason}")));
        }
        let count = self.bytes.len() / TILE_BYTES;
        let ptr = self.output.contents().cast::<GpuTileSummary>();
        if self.output.length() != count * mem::size_of::<GpuTileSummary>()
            || ptr.as_ptr() as usize % mem::align_of::<GpuTileSummary>() != 0
        {
            return Err(PrismError::Invariant("Metal summary buffer layout"));
        }
        // SAFETY: This completed dispatch wrote exactly one 64-byte C-layout
        // summary per group, with all eight u64 fields initialized. Shared
        // storage is coherent after the wait, owned by self.output, and aligned
        // and sized as checked above. No GPU command can write it again.
        let tiles = unsafe { std::slice::from_raw_parts(ptr.as_ptr(), count) };
        for (i, tile) in tiles.iter().enumerate() {
            let incoming = tile._reserved == 1;
            if tile.bytes_len != TILE_BYTES as u64
                || tile._reserved > 1
                || tile.flags & !7 != 0
                || (i == 0 && incoming != self.incoming)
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
