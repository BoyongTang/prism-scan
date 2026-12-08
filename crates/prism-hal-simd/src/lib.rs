//! Runtime-dispatched 64-byte lexical scanner. CPU detection happens at
//! construction and the choice of inner loop is made once per slice.

#[cfg(target_arch = "x86_64")]
mod avx2;
pub mod bitmath;
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod neon;
mod portable;
pub mod sieve;

use prism_core::{ChunkKernel, ChunkRawSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Portable,
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    Neon,
    #[cfg(target_arch = "x86_64")]
    Avx2,
}

#[derive(Debug, Clone, Copy)]
pub struct SimdEngine {
    kind: BackendKind,
}

impl SimdEngine {
    pub fn detect() -> Self {
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        if neon::available() {
            return Self {
                kind: BackendKind::Neon,
            };
        }
        #[cfg(target_arch = "x86_64")]
        if avx2::available() {
            return Self {
                kind: BackendKind::Avx2,
            };
        }
        Self::portable()
    }

    pub fn portable() -> Self {
        Self {
            kind: BackendKind::Portable,
        }
    }

    pub fn backend(&self) -> BackendKind {
        self.kind
    }

    /// Exercise the same carry-less multiply used by the detected native backend.
    pub fn hardware_prefix_xor(&self, x: u64) -> Option<u64> {
        match self.kind {
            BackendKind::Portable => {
                let _ = x;
                None
            }
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            BackendKind::Neon => {
                // SAFETY: Only detect() constructs Neon after checking NEON and
                // AES/PMULL. This register-only operation takes no pointers.
                Some(unsafe { neon::prefix_xor(x) })
            }
            #[cfg(target_arch = "x86_64")]
            BackendKind::Avx2 => {
                // SAFETY: detect() checked AVX2 and PCLMULQDQ; no memory is accessed.
                Some(unsafe { avx2::prefix_xor(x) })
            }
        }
    }
}

impl Default for SimdEngine {
    fn default() -> Self {
        Self::detect()
    }
}

impl ChunkKernel for SimdEngine {
    fn name(&self) -> &'static str {
        match self.kind {
            BackendKind::Portable => "simd-portable",
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            BackendKind::Neon => "simd-neon",
            #[cfg(target_arch = "x86_64")]
            BackendKind::Avx2 => "simd-avx2",
        }
    }

    fn scan_slice(&self, slice: &[u8], incoming_escape: bool) -> ChunkRawSummary {
        match self.kind {
            BackendKind::Portable => bitmath::scan_blocks(
                slice,
                incoming_escape,
                portable::project,
                bitmath::prefix_xor_64_portable,
            ),
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            BackendKind::Neon => {
                // SAFETY: detect() established NEON and AES/PMULL. The shared
                // slice is valid for its length; unaligned loads see only full
                // 64-byte arrays, including the separately padded tail.
                unsafe { neon::scan(slice, incoming_escape) }
            }
            #[cfg(target_arch = "x86_64")]
            BackendKind::Avx2 => {
                // SAFETY: detect() established AVX2 and PCLMULQDQ. The shared
                // slice is valid for its length; unaligned loads see only full
                // 64-byte arrays, including the separately padded tail.
                unsafe { avx2::scan(slice, incoming_escape) }
            }
        }
    }
}
