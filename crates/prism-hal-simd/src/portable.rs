use crate::bitmath::BlockMasks;

const ONES: u64 = 0x0101_0101_0101_0101;
const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;

// A high bit for each matching byte. The largest lane sum is 254, so
// addition cannot carry into an adjacent byte (including for 0x00/0x01).
#[inline(always)]
fn equal(word: u64, byte: u8) -> u64 {
    let diff = word ^ (ONES * u64::from(byte));
    !(((diff & LOW7) + LOW7) | diff | LOW7)
}

#[inline(always)]
fn pack(high_bits: u64) -> u64 {
    ((high_bits >> 7).wrapping_mul(0x0102_0408_1020_4080)) >> 56
}

#[inline]
pub(super) fn project(block: &[u8; 64]) -> BlockMasks {
    let mut masks = BlockMasks::default();
    for (i, lane) in block.chunks_exact(8).enumerate() {
        let v = u64::from_le_bytes(lane.try_into().expect("eight-byte lane"));
        let folded = v | (ONES * 0x20);
        let structural =
            equal(folded, b'{') | equal(folded, b'}') | equal(v, b':') | equal(v, b',');
        let shift = i * 8;
        masks.bs |= pack(equal(v, b'\\')) << shift;
        masks.quote |= pack(equal(v, b'"')) << shift;
        masks.nl |= pack(equal(v, b'\n')) << shift;
        masks.structural |= pack(structural) << shift;
    }
    masks
}

#[inline]
pub(super) fn equal_mask(block: &[u8; 64], byte: u8) -> u64 {
    let mut mask = 0;
    for (i, lane) in block.chunks_exact(8).enumerate() {
        let word = u64::from_le_bytes(lane.try_into().expect("eight-byte lane"));
        mask |= pack(equal(word, byte)) << (i * 8);
    }
    mask
}
