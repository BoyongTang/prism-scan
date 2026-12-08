//! Two independent, single-threaded implementations of the phase-one lexer.

use prism_core::{ChunkKernel, ChunkRawSummary, ScanStats};

/// Reference state machine. It never consults a chunk plan or summary.
pub fn scan_contiguous_oracle(buf: &[u8]) -> ScanStats {
    let mut stats = ScanStats {
        bytes_scanned: buf.len() as u64,
        chunks_processed: usize::from(!buf.is_empty()),
        ..ScanStats::default()
    };
    let mut quoted = false;
    let mut escaped = false;
    for &byte in buf {
        if byte == b'\\' {
            escaped = !escaped;
            continue;
        }
        match byte {
            b'"' if !escaped => {
                quoted = !quoted;
                stats.clean_quotes += 1;
            }
            b'\n' if !quoted => stats.record_newlines += 1,
            b'{' | b'}' | b'[' | b']' | b':' | b',' if !quoted => stats.structural_chars += 1,
            _ => {}
        }
        escaped = false;
    }
    let ends_with_record_nl = buf.last() == Some(&b'\n') && !quoted;
    stats.records = stats.record_newlines + u64::from(!buf.is_empty() && !ends_with_record_nl);
    stats.unclosed_string_at_eof = quoted;
    stats.trailing_backslash_carry_at_eof = escaped;
    stats
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ScalarEngine;

impl ChunkKernel for ScalarEngine {
    fn name(&self) -> &'static str {
        "scalar"
    }

    fn scan_slice(&self, slice: &[u8], incoming_escape: bool) -> ChunkRawSummary {
        let mut summary = ChunkRawSummary {
            bytes_len: slice.len() as u64,
            ..Default::default()
        };
        // For either possible entry quote state the clean-quote positions
        // coincide. Odd local parity swaps which entry state sees a delimiter.
        let mut odd_quotes = false;
        let mut slash_parity = incoming_escape;
        for &b in slice {
            match b {
                b'"' => {
                    let clean = !slash_parity;
                    summary.clean_quotes += u64::from(clean);
                    odd_quotes ^= clean;
                }
                b'{' | b'}' | b'[' | b']' | b':' | b',' => {
                    summary.structural_when_closed += u64::from(!odd_quotes);
                    summary.structural_when_open += u64::from(odd_quotes);
                }
                b'\n' => {
                    summary.newlines_when_closed += u64::from(!odd_quotes);
                    summary.newlines_when_open += u64::from(odd_quotes);
                }
                _ => {}
            }
            slash_parity = b == b'\\' && !slash_parity;
        }
        let ends_lf = slice.last() == Some(&b'\n');
        summary.last_byte_nl_when_closed = ends_lf && !odd_quotes;
        summary.last_byte_nl_when_open = ends_lf && odd_quotes;
        summary.outgoing_escape_carry = slash_parity;
        summary
    }
}

#[cfg(test)]
mod tests;
