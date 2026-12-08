use crate::bitmath::{scan_blocks, BlockMasks};
use core::arch::x86_64::*;
use prism_core::ChunkRawSummary;

pub(super) fn available() -> bool {
    std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("pclmulqdq")
}

#[inline]
#[target_feature(enable = "avx2,pclmulqdq")]
pub(super) unsafe fn prefix_xor(x: u64) -> u64 {
    // Rust 1.80 declares these register-only intrinsics unsafe.
    #[allow(unused_unsafe)]
    // SAFETY: Dispatch checked AVX2 and PCLMULQDQ. Immediate zero selects
    // the low 64 bits of both vectors for carry-less multiplication.
    unsafe {
        let product = _mm_clmulepi64_si128::<0x00>(_mm_cvtsi64_si128(x as i64), _mm_set1_epi8(-1));
        _mm_cvtsi128_si64(product) as u64
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn project(block: &[u8; 64]) -> BlockMasks {
    // SAFETY: Dispatch checked AVX2. Each loadu reads a complete 32-byte
    // window of the 64-byte input array and permits any byte alignment.
    unsafe {
        let base = block.as_ptr();
        let vectors = [
            _mm256_loadu_si256(base.cast()),
            _mm256_loadu_si256(base.add(32).cast()),
        ];
        let pack = |[lo, hi]: [__m256i; 2]| {
            let low = _mm256_movemask_epi8(lo) as u32 as u64;
            let high = _mm256_movemask_epi8(hi) as u32 as u64;
            low | (high << 32)
        };
        let compare = |v, byte: u8| _mm256_cmpeq_epi8(v, _mm256_set1_epi8(byte as i8));
        let equals = |byte| pack(vectors.map(|v| compare(v, byte)));
        let structural = pack(vectors.map(|v| {
            let lower = _mm256_or_si256(v, _mm256_set1_epi8(0x20));
            let braces = _mm256_or_si256(compare(lower, b'{'), compare(lower, b'}'));
            let punctuation = _mm256_or_si256(compare(v, b':'), compare(v, b','));
            _mm256_or_si256(braces, punctuation)
        }));
        BlockMasks {
            bs: equals(b'\\'),
            quote: equals(b'"'),
            nl: equals(b'\n'),
            structural,
        }
    }
}

#[target_feature(enable = "avx2,pclmulqdq")]
pub(super) unsafe fn scan(slice: &[u8], incoming: bool) -> ChunkRawSummary {
    // SAFETY: Dispatch checked AVX2 and PCLMULQDQ before entering this function.
    // scan_blocks passes a complete array for both regular and padded blocks.
    unsafe { scan_blocks(slice, incoming, |block| project(block), |x| prefix_xor(x)) }
}

#[target_feature(enable = "avx2,pclmulqdq")]
pub(super) unsafe fn sieve(
    bytes: &[u8],
    incoming: bool,
    anchors: &[Vec<u8>],
) -> crate::sieve::SieveTile {
    // SAFETY: Dispatch established AVX2/PCLMULQDQ. The two unaligned loads
    // read precisely the complete input or padded block passed by vector_tile.
    unsafe {
        crate::sieve::vector_tile(
            bytes,
            incoming,
            anchors,
            |b| project(b),
            |q| prefix_xor(q),
            |b, byte| {
                let needle = _mm256_set1_epi8(byte as i8);
                let [lo, hi] = [0, 32].map(|offset| {
                    let v = _mm256_loadu_si256(b.as_ptr().add(offset).cast());
                    _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, needle)) as u32 as u64
                });
                lo | (hi << 32)
            },
        )
    }
}
