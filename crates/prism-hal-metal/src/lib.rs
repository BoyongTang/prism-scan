//! File-level Metal backend for unified-memory GPUs.
#[cfg(target_os = "macos")]
mod imp_macos;
#[cfg(not(target_os = "macos"))]
mod imp_stub;

#[cfg(target_os = "macos")]
pub use imp_macos::{MetalEngine, MetalSieve};
#[cfg(not(target_os = "macos"))]
pub use imp_stub::{MetalEngine, MetalSieve};

pub const TILE_BYTES: usize = 256 * 64;
pub const DEFAULT_BATCH_BYTES: usize = 256 * 1024 * 1024;

/// One threadgroup's output. The field order and allocation stride match MSL.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuTileSummary {
    pub bytes_len: u64,
    pub clean_quotes: u64,
    pub structural_when_closed: u64,
    pub structural_when_open: u64,
    pub newlines_when_closed: u64,
    pub newlines_when_open: u64,
    /// Bits 0/1: final LF for either entry state. Bit 2: outgoing escape.
    pub flags: u64,
    /// Bit 0 echoes this tile's precomputed incoming escape. Its predecessor
    /// computes outgoing escape independently. All higher bits remain zero.
    pub _reserved: u64,
}

const _: () = assert!(core::mem::size_of::<GpuTileSummary>() == 64);
const _: () = assert!(core::mem::align_of::<GpuTileSummary>() == 64);
