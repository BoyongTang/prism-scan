//! Bit i corresponds to input byte i, independently of host byte order.

use prism_core::ChunkRawSummary;

#[derive(Clone, Copy, Default)]
pub(crate) struct BlockMasks {
    pub(crate) bs: u64,
    pub(crate) quote: u64,
    pub(crate) nl: u64,
    pub(crate) structural: u64,
}

const EVEN_BITS: u64 = 0x5555_5555_5555_5555;
const ODD_BITS: u64 = !EVEN_BITS;

/// Mark bytes preceded by an odd-length run of backslashes and return the
/// escape state immediately after byte 63. Addition carries across whole runs.
#[inline(always)]
pub fn resolve_escapes_64(bs_mask: u64, incoming_escape: bool) -> (u64, bool) {
    let incoming = u64::from(incoming_escape);
    let p = bs_mask & !incoming;
    let starts = p & !(p << 1);
    let from_even = p.wrapping_add(starts & EVEN_BITS);
    let (from_odd, carry_out) = p.overflowing_add(starts & ODD_BITS);
    let escaped = ((from_even ^ p) & ODD_BITS) | ((from_odd ^ p) & EVEN_BITS) | incoming;
    (escaped, carry_out)
}

#[inline(always)]
pub fn prefix_xor_64_portable(mut x: u64) -> u64 {
    x ^= x << 1;
    x ^= x << 2;
    x ^= x << 4;
    x ^= x << 8;
    x ^= x << 16;
    x ^ (x << 32)
}

// Return both effective LF masks, so the caller can inspect the last actual
// byte. The caller truncates the tail's classification masks before this step.
#[inline(always)]
fn accumulate(
    summary: &mut ChunkRawSummary,
    parity: &mut u64,
    masks: BlockMasks,
    escaped: u64,
    prefix: &impl Fn(u64) -> u64,
) -> (u64, u64) {
    let clean = masks.quote & !escaped;
    let in_string = prefix(clean) ^ *parity;
    *parity = ((in_string as i64) >> 63) as u64;
    let closed_nl = masks.nl & !in_string;
    let open_nl = masks.nl & in_string;
    summary.clean_quotes += u64::from(clean.count_ones());
    summary.structural_when_closed += u64::from((masks.structural & !in_string).count_ones());
    summary.structural_when_open += u64::from((masks.structural & in_string).count_ones());
    summary.newlines_when_closed += u64::from(closed_nl.count_ones());
    summary.newlines_when_open += u64::from(open_nl.count_ones());
    (closed_nl, open_nl)
}

#[inline(always)]
pub(crate) fn scan_blocks(
    slice: &[u8],
    incoming: bool,
    project: impl Fn(&[u8; 64]) -> BlockMasks,
    prefix: impl Fn(u64) -> u64,
) -> ChunkRawSummary {
    let mut summary = ChunkRawSummary {
        bytes_len: slice.len() as u64,
        outgoing_escape_carry: incoming,
        ..Default::default()
    };
    if slice.is_empty() {
        return summary;
    }
    let mut parity = 0;
    let mut last_nl = (0, 0);
    let mut last_bit = 63;
    let blocks = slice.chunks_exact(64);
    let tail = blocks.remainder();
    for block in blocks {
        let masks = project(block.try_into().expect("chunks_exact(64)"));
        let (escaped, next) = resolve_escapes_64(masks.bs, summary.outgoing_escape_carry);
        summary.outgoing_escape_carry = next;
        last_nl = accumulate(&mut summary, &mut parity, masks, escaped, &prefix);
    }
    if !tail.is_empty() {
        let rem = tail.len();
        let mut pad = [0; 64];
        pad[..rem].copy_from_slice(tail);
        let mut masks = project(&pad);
        let valid = (1u64 << rem) - 1;
        masks.bs &= valid;
        masks.quote &= valid;
        masks.nl &= valid;
        masks.structural &= valid;
        let (escaped, _) = resolve_escapes_64(masks.bs, summary.outgoing_escape_carry);
        // Padding follows the real slice, so its first byte's incoming state
        // is the outgoing escape at EOF. The full-block carry is 64 - rem bits later.
        summary.outgoing_escape_carry = ((escaped >> rem) & 1) != 0;
        last_nl = accumulate(&mut summary, &mut parity, masks, escaped, &prefix);
        last_bit = rem - 1;
    }
    summary.last_byte_nl_when_closed = ((last_nl.0 >> last_bit) & 1) != 0;
    summary.last_byte_nl_when_open = ((last_nl.1 >> last_bit) & 1) != 0;
    summary
}
