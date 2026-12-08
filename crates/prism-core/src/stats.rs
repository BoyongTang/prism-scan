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

/// Ordered reduction that can span multiple buffers of an unseekable stream.
#[derive(Default, Clone, Copy)]
pub struct SummaryReducer {
    stats: ScanStats,
    last_record_nl: bool,
}

impl SummaryReducer {
    pub fn push(&mut self, incoming: bool, raw: ChunkRawSummary) -> Result<(), PrismError> {
        let stats = &mut self.stats;
        if raw.bytes_len == 0 {
            return Ok(());
        }
        if stats.trailing_backslash_carry_at_eof != incoming {
            return Err(PrismError::Invariant(
                "escape carry disagrees at slice boundary",
            ));
        }
        if stats.unclosed_string_at_eof {
            stats.structural_chars += raw.structural_when_open;
            stats.record_newlines += raw.newlines_when_open;
            self.last_record_nl = raw.last_byte_nl_when_open;
        } else {
            stats.structural_chars += raw.structural_when_closed;
            stats.record_newlines += raw.newlines_when_closed;
            self.last_record_nl = raw.last_byte_nl_when_closed;
        }
        stats.bytes_scanned += raw.bytes_len;
        stats.clean_quotes += raw.clean_quotes;
        stats.unclosed_string_at_eof ^= raw.clean_quotes % 2 == 1;
        stats.trailing_backslash_carry_at_eof = raw.outgoing_escape_carry;
        Ok(())
    }
    pub fn finish(mut self, chunks_processed: usize, tail_residue_bytes: usize) -> ScanStats {
        self.stats.chunks_processed = chunks_processed;
        self.stats.tail_residue_bytes = tail_residue_bytes;
        self.stats.records = self.stats.record_newlines
            + u64::from(self.stats.bytes_scanned != 0 && !self.last_record_nl);
        self.stats
    }
}

/// Reduce independent summaries in file order. Each bool is the boundary
/// parity predicted by the planner from the bytes before that slice.
pub fn reduce_summaries(
    summaries: impl IntoIterator<Item = (bool, ChunkRawSummary)>,
    chunks_processed: usize,
    tail_residue_bytes: usize,
) -> Result<ScanStats, PrismError> {
    let mut state = SummaryReducer::default();
    for (incoming, raw) in summaries {
        state.push(incoming, raw)?;
    }
    Ok(state.finish(chunks_processed, tail_residue_bytes))
}

pub trait ChunkKernel: Send + Sync {
    fn name(&self) -> &'static str;
    fn scan_slice(&self, slice: &[u8], incoming_escape: bool) -> ChunkRawSummary;

    fn scan_plan(&self, mmap: &MmapFile, plan: &ChunkPlan) -> Result<ScanStats, PrismError> {
        crate::execute_plan(self, mmap, plan, 1)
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
