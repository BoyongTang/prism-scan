use crate::bitmath::{scan_blocks, BlockMasks};
use core::arch::aarch64::*;
use prism_core::ChunkRawSummary;

pub(super) fn available() -> bool {
    std::arch::is_aarch64_feature_detected!("neon")
        && std::arch::is_aarch64_feature_detected!("aes")
}

#[inline]
#[target_feature(enable = "neon,aes")]
pub(super) unsafe fn prefix_xor(x: u64) -> u64 {
    // Rust 1.80 declares these register-only intrinsics unsafe.
    #[allow(unused_unsafe)]
    // SAFETY: The dispatch check guarantees AES/PMULL and NEON support.
    unsafe {
        vmull_p64(x, u64::MAX) as u64
    }
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn project(block: &[u8; 64]) -> BlockMasks {
    const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    // SAFETY: Dispatch checked NEON. Each unaligned load reads 16 bytes:
    // WEIGHTS has 16, and the four disjoint source windows lie within block.
    unsafe {
        let base = block.as_ptr();
        let vectors = [
            vld1q_u8(base),
            vld1q_u8(base.add(16)),
            vld1q_u8(base.add(32)),
            vld1q_u8(base.add(48)),
        ];
        let weights = vld1q_u8(WEIGHTS.as_ptr());
        let pack = |matches: [uint8x16_t; 4]| {
            let [a, b, c, d] = matches.map(|v| vandq_u8(v, weights));
            // Each group of eight input lanes has disjoint bit weights.
            // Three pairwise folds leave eight mask bytes in the low half.
            let pairs = vpaddq_u8(vpaddq_u8(a, b), vpaddq_u8(c, d));
            let packed = vpaddq_u8(pairs, pairs);
            vgetq_lane_u64::<0>(vreinterpretq_u64_u8(packed))
        };
        let equals = |byte| pack(vectors.map(|v| vceqq_u8(v, vdupq_n_u8(byte))));
        let structural = pack(vectors.map(|v| {
            let lower = vorrq_u8(v, vdupq_n_u8(0x20));
            let braces = vorrq_u8(
                vceqq_u8(lower, vdupq_n_u8(b'{')),
                vceqq_u8(lower, vdupq_n_u8(b'}')),
            );
            let punctuation =
                vorrq_u8(vceqq_u8(v, vdupq_n_u8(b':')), vceqq_u8(v, vdupq_n_u8(b',')));
            vorrq_u8(braces, punctuation)
        }));
        BlockMasks {
            bs: equals(b'\\'),
            quote: equals(b'"'),
            nl: equals(b'\n'),
            structural,
        }
    }
}

#[target_feature(enable = "neon,aes")]
pub(super) unsafe fn scan(slice: &[u8], incoming: bool) -> ChunkRawSummary {
    // SAFETY: Dispatch checked NEON and AES/PMULL before entering this function.
    // scan_blocks passes a complete array for both regular and padded blocks.
    unsafe { scan_blocks(slice, incoming, |block| project(block), |x| prefix_xor(x)) }
}

#[target_feature(enable = "neon,aes")]
pub(super) unsafe fn sieve(
    bytes: &[u8],
    incoming: bool,
    anchors: &[Vec<u8>],
) -> crate::sieve::SieveTile {
    // SAFETY: Dispatch established NEON/AES. Each load in both operations is
    // entirely inside a 64-byte array, including the zero-padded final block.
    unsafe {
        crate::sieve::vector_tile(
            bytes,
            incoming,
            anchors,
            |b| project(b),
            |q| prefix_xor(q),
            |b, byte| {
                let weights = [1u8, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
                let w = vld1q_u8(weights.as_ptr());
                let needle = vdupq_n_u8(byte);
                let [a, c, d, e] = [0, 16, 32, 48]
                    .map(|offset| vandq_u8(w, vceqq_u8(vld1q_u8(b.as_ptr().add(offset)), needle)));
                let halves = vpaddq_u8(vpaddq_u8(a, c), vpaddq_u8(d, e));
                vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(halves, halves)))
            },
        )
    }
}
