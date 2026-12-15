//! Query tile metadata. Each bitmap word describes 64 bytes, low bit first.
use crate::bitmath::{prefix_xor_64_portable, resolve_escapes_64, BlockMasks};

pub const TILE_BYTES: usize = 16 * 1024;
pub const MAX_ANCHORS: usize = 4;
pub const MAX_ANCHOR_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SieveTile {
    pub newlines: [u64; 256],
    /// Effective LFs assuming the quote state was closed on entry.
    pub outside_newlines: [u64; 256],
    pub odd_quotes: bool,
    /// Crossing records must still be examined even when this flag is false.
    pub candidate: bool,
    pub outgoing_escape: bool,
}

impl SieveTile {
    fn empty(incoming: bool) -> Self {
        Self {
            newlines: [0; 256],
            outside_newlines: [0; 256],
            odd_quotes: false,
            candidate: false,
            outgoing_escape: incoming,
        }
    }
}

/// Scan at most one tile. The scalar path is an independent byte-by-byte
/// reference. An unsupported anchor set conservatively retains all records.
pub fn sieve_tile(
    bytes: &[u8],
    incoming_escape: bool,
    anchors: &[Vec<u8>],
    scalar: bool,
) -> SieveTile {
    assert!(
        bytes.len() <= TILE_BYTES,
        "expected at most one 16 KiB tile"
    );
    let anchors =
        if anchors.len() <= MAX_ANCHORS && anchors.iter().all(|a| a.len() <= MAX_ANCHOR_BYTES) {
            anchors
        } else {
            &[]
        };
    if scalar {
        return scalar_tile(bytes, incoming_escape, anchors);
    }
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if crate::neon::available() {
        // SAFETY: The runtime detector established NEON and AES/PMULL.
        return unsafe { crate::neon::sieve(bytes, incoming_escape, anchors) };
    }
    #[cfg(target_arch = "x86_64")]
    if crate::avx2::available() {
        // SAFETY: The runtime detector established AVX2 and PCLMULQDQ.
        return unsafe { crate::avx2::sieve(bytes, incoming_escape, anchors) };
    }
    vector_tile(
        bytes,
        incoming_escape,
        anchors,
        crate::portable::project,
        prefix_xor_64_portable,
        crate::portable::equal_mask,
    )
}

fn scalar_tile(bytes: &[u8], incoming: bool, anchors: &[Vec<u8>]) -> SieveTile {
    let mut tile = SieveTile::empty(incoming);
    let mut slash_seen = false;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' && !tile.outgoing_escape {
            tile.odd_quotes = !tile.odd_quotes;
        }
        if b == b'\n' {
            let bit = 1u64 << (i % 64);
            tile.newlines[i / 64] |= bit;
            if !tile.odd_quotes {
                tile.outside_newlines[i / 64] |= bit;
            }
        }
        slash_seen |= b == b'\\';
        tile.outgoing_escape = b == b'\\' && !tile.outgoing_escape;
    }
    tile.candidate = slash_seen
        || anchors
            .iter()
            .all(|a| a.is_empty() || bytes.windows(a.len()).any(|w| w == a));
    tile
}

#[inline(always)]
pub(crate) fn vector_tile(
    bytes: &[u8],
    incoming: bool,
    anchors: &[Vec<u8>],
    project: impl Fn(&[u8; 64]) -> BlockMasks,
    prefix: impl Fn(u64) -> u64,
    equal: impl Fn(&[u8; 64], u8) -> u64,
) -> SieveTile {
    let mut tile = SieveTile::empty(incoming);
    let mut missing = (1u8 << anchors.len()) - 1;
    for (i, a) in anchors.iter().enumerate() {
        if a.is_empty() {
            missing &= !(1 << i);
        }
    }
    for (word, chunk) in bytes.chunks(64).enumerate() {
        let mut pad = [0u8; 64];
        let (block, valid) = if let Ok(full) = <&[u8; 64]>::try_from(chunk) {
            (full, u64::MAX)
        } else {
            pad[..chunk.len()].copy_from_slice(chunk);
            (&pad, (1u64 << chunk.len()) - 1)
        };
        let masks = project(block);
        let (escaped, carry) = resolve_escapes_64(masks.bs, tile.outgoing_escape);
        tile.outgoing_escape = if chunk.len() == 64 {
            carry
        } else {
            escaped >> chunk.len() & 1 != 0
        };
        let quote_state =
            prefix(masks.quote & !escaped) ^ 0u64.wrapping_sub(u64::from(tile.odd_quotes));
        tile.odd_quotes = quote_state >> 63 != 0;
        tile.newlines[word] = masks.nl;
        tile.outside_newlines[word] = masks.nl & !quote_state;
        if masks.bs != 0 {
            missing = 0;
        }
        let mut todo = missing;
        while todo != 0 {
            let idx = todo.trailing_zeros() as usize;
            todo &= todo - 1;
            let a = &anchors[idx];
            // For quoted keys/values, search for the first payload character.
            // A vector equality identifies candidate positions, including keys
            // whose confirmation straddles two words within this tile.
            let pivot = usize::from(a.len() > 1 && a[0] == b'"');
            let mut hits = equal(block, a[pivot]) & valid;
            if pivot != 0 {
                // The payload must immediately follow a quote. Keep lane
                // zero for exact confirmation against the preceding word.
                hits &= (masks.quote << 1) | 1;
            }
            while hits != 0 {
                let pos = word * 64 + hits.trailing_zeros() as usize;
                hits &= hits - 1;
                if pos >= pivot && bytes[pos - pivot..].starts_with(a) {
                    missing &= !(1 << idx);
                    break;
                }
            }
        }
    }
    tile.candidate = missing == 0;
    tile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_sieve_matches_reference_across_words_and_short_tails() {
        let mut data = [b'x'; 270];
        let key = b"\"status\"".to_vec();
        for (offset, value) in [
            (31, &b"\n\"hidden\n\""[..]),
            (62, &key),
            (126, b"\\\"\n"),
            (190, &key),
        ] {
            data[offset..offset + value.len()].copy_from_slice(value);
        }
        for size in 0..=data.len() {
            for incoming in [false, true] {
                let anchors = [key.clone(), b"absent".to_vec()];
                let assert_same = |anchors: &[Vec<u8>]| {
                    assert_eq!(
                        sieve_tile(&data[..size], incoming, anchors, true),
                        sieve_tile(&data[..size], incoming, anchors, false)
                    );
                };
                assert_same(&anchors[..1]);
                assert_same(&anchors);
            }
        }
        assert!(!sieve_tile(&data[..62], false, std::slice::from_ref(&key), false).candidate);
        assert!(sieve_tile(&data[..70], false, &[key], false).candidate);
        assert!(sieve_tile(&data, false, &[b"absent".to_vec()], false).candidate);
    }

    #[test]
    fn pivot_masks_cover_every_byte_lane_and_ignore_tail_padding() {
        // Include the high bit, NUL and 0x01 to exercise exact byte
        // equality and guard the padded final word against spurious hits.
        for anchor in [vec![0, 1, 0xff], b"\"z\"".to_vec()] {
            let anchors = [anchor];
            for start in 0..128 {
                let mut data = [b'x'; 131];
                let end = start + anchors[0].len();
                data[start..end].copy_from_slice(&anchors[0]);
                for (len, matched) in [(end - 1, false), (end, true)] {
                    let input = &data[..len];
                    let reference = scalar_tile(input, false, &anchors);
                    assert_eq!(reference.candidate, matched);
                    let portable = vector_tile(
                        input,
                        false,
                        &anchors,
                        crate::portable::project,
                        prefix_xor_64_portable,
                        crate::portable::equal_mask,
                    );
                    assert_eq!(portable, reference);
                    assert_eq!(sieve_tile(input, false, &anchors, false), reference);
                }
            }
        }
    }
}
