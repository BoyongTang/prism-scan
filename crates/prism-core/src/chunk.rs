use crate::{mmap::validate_page_size, PrismError};

pub const DEFAULT_MACRO_CHUNK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalChunk {
    pub index: usize,
    pub offset: usize,
    pub len: usize,
    pub incoming_escape: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TailResidue {
    pub offset: usize,
    pub len: usize,
    pub incoming_escape: bool,
}

#[derive(Debug)]
pub struct ChunkPlan {
    pub page_size: usize,
    pub target_chunk_size: usize,
    pub chunks: Vec<PhysicalChunk>,
    pub tail_residue: Option<TailResidue>,
}

/// Parity of the slash run immediately before a valid boundary (including EOF).
pub fn has_odd_preceding_backslashes(full_buf: &[u8], offset: usize) -> bool {
    escape_at_end(&full_buf[..offset], false)
}

/// Escape parity at the end of a slice, relative to its incoming carry.
/// Each complete eight-backslash word preserves parity. Looking only within
/// this slice bounds the total work over disjoint chunks or GPU tiles.
pub fn escape_at_end(bytes: &[u8], incoming: bool) -> bool {
    if bytes.is_empty() {
        return incoming;
    }
    if bytes.last() != Some(&b'\\') {
        return false;
    }
    let words = bytes.rchunks_exact(8);
    let head = words.remainder();
    for word in words {
        let different =
            u64::from_le_bytes(word.try_into().expect("eight bytes")) ^ 0x5c5c_5c5c_5c5c_5c5c;
        if different != 0 {
            return (different.leading_zeros() / 8) & 1 != 0;
        }
    }
    let suffix = head.iter().rev().take_while(|&&byte| byte == b'\\').count();
    (suffix & 1 != 0) ^ (suffix == head.len() && incoming)
}

fn validate_sizes(page_size: usize, target_chunk_size: usize) -> Result<(), PrismError> {
    validate_page_size(page_size)?;
    if target_chunk_size == 0 || target_chunk_size % page_size != 0 || target_chunk_size % 64 != 0 {
        return Err(PrismError::InvalidChunkSize);
    }
    Ok(())
}

impl ChunkPlan {
    /// Validate offsets, lengths and base alignment before indexing a mapped file.
    pub fn validate_layout(&self, buf: &[u8]) -> Result<(), PrismError> {
        validate_sizes(self.page_size, self.target_chunk_size)?;
        let full = buf.len() / self.page_size * self.page_size;
        if full != 0 && buf.as_ptr() as usize % self.page_size != 0 {
            return Err(PrismError::Invariant(
                "mapping base is not aligned to plan pages",
            ));
        }
        let mut offset = 0;
        for (index, chunk) in self.chunks.iter().enumerate() {
            let len = self.target_chunk_size.min(full - offset);
            if len == 0 || (chunk.index, chunk.offset, chunk.len) != (index, offset, len) {
                return Err(PrismError::Invariant("invalid physical chunk geometry"));
            }
            offset += len;
        }
        let tail = self.tail_residue.map(|t| (t.offset, t.len));
        let expected_tail = (full < buf.len()).then_some((full, buf.len() - full));
        if offset != full || tail != expected_tail {
            return Err(PrismError::Invariant("plan does not cover the mapped file"));
        }
        Ok(())
    }

    pub fn build(
        buf: &[u8],
        page_size: usize,
        target_chunk_size: usize,
    ) -> Result<Self, PrismError> {
        validate_sizes(page_size, target_chunk_size)?;
        let full_pages_end = buf.len() / page_size * page_size;
        let mut chunks = Vec::new();
        let mut incoming_escape = false;
        for offset in (0..full_pages_end).step_by(target_chunk_size) {
            let len = target_chunk_size.min(full_pages_end - offset);
            debug_assert_eq!(offset % page_size, 0);
            debug_assert!(len > 0 && len % page_size == 0 && len % 64 == 0);
            chunks.push(PhysicalChunk {
                index: chunks.len(),
                offset,
                len,
                incoming_escape,
            });
            if offset + len < buf.len() {
                incoming_escape = escape_at_end(&buf[offset..offset + len], incoming_escape);
            }
        }
        let tail_residue = (full_pages_end < buf.len()).then_some(TailResidue {
            offset: full_pages_end,
            len: buf.len() - full_pages_end,
            incoming_escape,
        });
        Ok(Self {
            page_size,
            target_chunk_size,
            chunks,
            tail_residue,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_parity_matches_bytewise_state_for_all_word_remainders() {
        for len in 0..=65 {
            for slashes in 0..=len {
                let mut bytes = vec![0xff; len];
                bytes[len - slashes..].fill(b'\\');
                for incoming in [false, true] {
                    let expected = bytes
                        .iter()
                        .fold(incoming, |escaped, &byte| byte == b'\\' && !escaped);
                    assert_eq!(escape_at_end(&bytes, incoming), expected);
                }
            }
        }
    }

    #[test]
    fn rejects_invalid_page_or_macro_chunk() {
        for page in [0, 32, 96] {
            assert!(matches!(
                ChunkPlan::build(&[], page, 128),
                Err(PrismError::InvalidPageSize)
            ));
        }
        for chunk in [0, 63, 64, 129, 192] {
            assert!(matches!(
                ChunkPlan::build(&[], 128, chunk),
                Err(PrismError::InvalidChunkSize)
            ));
        }
    }

    #[test]
    fn plan_preserves_geometry_for_4k_16k_and_64k_pages() {
        for page in [4096, 16384, 65536] {
            let mut bytes = vec![0; 3 * page + 7];
            bytes[2 * page - 1] = b'\\';
            bytes[3 * page - 2..3 * page].fill(b'\\');
            let plan = ChunkPlan::build(&bytes, page, 2 * page).unwrap();
            assert_eq!(plan.chunks.len(), 2);
            assert_eq!(
                plan.chunks[0],
                PhysicalChunk {
                    index: 0,
                    offset: 0,
                    len: 2 * page,
                    incoming_escape: false,
                }
            );
            assert_eq!(
                plan.chunks[1],
                PhysicalChunk {
                    index: 1,
                    offset: 2 * page,
                    len: page,
                    incoming_escape: true,
                }
            );
            assert_eq!(
                plan.tail_residue,
                Some(TailResidue {
                    offset: 3 * page,
                    len: 7,
                    incoming_escape: false,
                })
            );
        }
    }

    #[test]
    fn preceding_parity_at_start_middle_and_eof() {
        let input = b"\\\\x\\";
        for (offset, odd) in [false, true, false, false, true].into_iter().enumerate() {
            assert_eq!(has_odd_preceding_backslashes(input, offset), odd);
        }
    }
}
