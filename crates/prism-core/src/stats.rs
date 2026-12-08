use crate::{ChunkPlan, MmapFile, PrismError};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRawSummary {
    pub bytes_len: u64,
    pub clean_quotes: u64,
    pub structural_when_closed: u64,
    pub structural_when_open: u64,
    pub newlines_when_closed: u64,
    pub newlines_when_open: u64,
    pub last_byte_nl_when_closed: bool,
    pub last_byte_nl_when_open: bool,
    pub outgoing_escape_carry: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScanStats {
    pub bytes_scanned: u64,
    /// Number of full-page physical chunks. The residual slice is reported separately.
    pub chunks_processed: usize,
    pub tail_residue_bytes: usize,
    pub clean_quotes: u64,
    pub structural_chars: u64,
    pub record_newlines: u64,
    pub records: u64,
    pub unclosed_string_at_eof: bool,
    pub trailing_backslash_carry_at_eof: bool,
}

impl ScanStats {
    pub fn semantically_eq(&self, other: &Self) -> bool {
        Self {
            chunks_processed: other.chunks_processed,
            tail_residue_bytes: other.tail_residue_bytes,
            ..*self
        } == *other
    }
}

/// Reduce independent summaries in file order. Each bool is the boundary
/// parity predicted by the planner from the bytes before that slice.
pub fn reduce_summaries(
    summaries: impl IntoIterator<Item = (bool, ChunkRawSummary)>,
    chunks_processed: usize,
    tail_residue_bytes: usize,
) -> Result<ScanStats, PrismError> {
    let mut stats = ScanStats {
        chunks_processed,
        tail_residue_bytes,
        ..ScanStats::default()
    };
    let mut last_record_nl = false;
    for (incoming, raw) in summaries {
        if raw.bytes_len == 0 {
            continue;
        }
        if stats.trailing_backslash_carry_at_eof != incoming {
            return Err(PrismError::Invariant(
                "escape carry disagrees at slice boundary",
            ));
        }
        if stats.unclosed_string_at_eof {
            stats.structural_chars += raw.structural_when_open;
            stats.record_newlines += raw.newlines_when_open;
            last_record_nl = raw.last_byte_nl_when_open;
        } else {
            stats.structural_chars += raw.structural_when_closed;
            stats.record_newlines += raw.newlines_when_closed;
            last_record_nl = raw.last_byte_nl_when_closed;
        }
        stats.bytes_scanned += raw.bytes_len;
        stats.clean_quotes += raw.clean_quotes;
        stats.unclosed_string_at_eof ^= raw.clean_quotes % 2 == 1;
        stats.trailing_backslash_carry_at_eof = raw.outgoing_escape_carry;
    }
    stats.records = stats.record_newlines + u64::from(stats.bytes_scanned != 0 && !last_record_nl);
    Ok(stats)
}

pub trait ChunkKernel {
    fn name(&self) -> &'static str;
    fn scan_slice(&self, slice: &[u8], incoming_escape: bool) -> ChunkRawSummary;

    fn scan_plan(&self, mmap: &MmapFile, plan: &ChunkPlan) -> Result<ScanStats, PrismError> {
        let buf = mmap.as_slice();
        plan.validate_layout(buf)?;
        let chunks = plan
            .chunks
            .iter()
            .map(|c| (c.offset, c.len, c.incoming_escape));
        let tail = plan
            .tail_residue
            .iter()
            .map(|t| (t.offset, t.len, t.incoming_escape));
        let summaries = chunks.chain(tail).map(|(offset, len, incoming)| {
            (
                incoming,
                self.scan_slice(&buf[offset..offset + len], incoming),
            )
        });
        let stats = reduce_summaries(
            summaries,
            plan.chunks.len(),
            plan.tail_residue.map_or(0, |t| t.len),
        )?;
        if stats.bytes_scanned != buf.len() as u64 {
            return Err(PrismError::Invariant(
                "summaries do not cover the mapped bytes",
            ));
        }
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducer_checks_initial_and_adjacent_carries() {
        let chunk = ChunkRawSummary {
            bytes_len: 1,
            outgoing_escape_carry: true,
            ..Default::default()
        };
        assert!(reduce_summaries([(true, chunk)], 1, 0).is_err());
        assert!(reduce_summaries([(false, chunk), (false, chunk)], 1, 1).is_err());
        assert!(reduce_summaries([(false, chunk), (true, chunk)], 1, 1).is_ok());
    }
}
