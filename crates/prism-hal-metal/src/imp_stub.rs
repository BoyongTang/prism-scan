use prism_core::{ChunkPlan, MmapFile, PrismError, ScanStats};

/// Native Metal is unavailable on this platform.
pub struct MetalEngine {
    _private: (),
}

impl MetalEngine {
    pub fn is_available() -> bool {
        false
    }

    pub fn new() -> Result<Self, PrismError> {
        Err(PrismError::MetalUnavailable)
    }

    pub fn sieve(
        &self,
        _: &MmapFile,
        _: std::ops::Range<usize>,
        _: bool,
        _: &[Vec<u8>],
    ) -> Result<Vec<prism_hal_simd::sieve::SieveTile>, PrismError> {
        Err(PrismError::MetalUnavailable)
    }

    pub fn scan_profiled(
        &self,
        _: &MmapFile,
        _: &ChunkPlan,
        _: usize,
    ) -> Result<(ScanStats, std::time::Duration), PrismError> {
        Err(PrismError::MetalUnavailable)
    }

    pub fn sieve_session(&self) -> MetalSieve<'_> {
        MetalSieve { _device: self }
    }

    pub fn scan(&self, _: &MmapFile, _: &ChunkPlan, _: usize) -> Result<ScanStats, PrismError> {
        Err(PrismError::MetalUnavailable)
    }
}

pub struct MetalSieve<'a> {
    _device: &'a MetalEngine,
}

impl MetalSieve<'_> {
    pub fn sieve_into(
        &mut self,
        _: &MmapFile,
        _: std::ops::Range<usize>,
        _: bool,
        _: &[Vec<u8>],
        _: &mut Vec<prism_hal_simd::sieve::SieveTile>,
    ) -> Result<(), PrismError> {
        Err(PrismError::MetalUnavailable)
    }
}
