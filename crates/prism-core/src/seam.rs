use crate::PrismError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSegmentKind {
    ChunkInterior,
    BoundarySeam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSegment {
    pub offset: usize,
    pub len: usize,
    pub kind: LineSegmentKind,
}

/// Seal the pending record at the exclusive end of a logical delimiter (or EOF).
/// The start offset may precede any number of tile or window boundaries.
pub fn take_record(start: &mut usize, end: usize) -> std::ops::Range<usize> {
    debug_assert!(*start < end);
    std::mem::replace(start, end)..end
}

/// Plan byte ranges for whole logical records. A quoted LF is payload; an
/// unterminated final record extends through EOF. Adjacent complete records in
/// one grid cell share an interior segment.
pub fn plan_line_segments(buf: &[u8], chunk_size: usize) -> Result<Vec<LineSegment>, PrismError> {
    if chunk_size == 0 {
        return Err(PrismError::InvalidChunkSize);
    }
    let mut segments = Vec::<LineSegment>::new();
    let mut start = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in buf.iter().enumerate() {
        if b == b'"' && !escaped {
            in_string = !in_string;
        }
        escaped = b == b'\\' && !escaped;
        let end = i + 1;
        if end != buf.len() && (b != b'\n' || in_string) {
            continue;
        }
        let record = take_record(&mut start, end);
        let cell = record.start / chunk_size;
        let kind = if i / chunk_size == cell {
            LineSegmentKind::ChunkInterior
        } else {
            LineSegmentKind::BoundarySeam
        };
        if let Some(last) = segments.last_mut() {
            if kind == LineSegmentKind::ChunkInterior
                && last.kind == kind
                && last.offset / chunk_size == cell
            {
                last.len += record.len();
                continue;
            }
        }
        segments.push(LineSegment {
            offset: record.start,
            len: record.len(),
            kind,
        });
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_interior_records_without_crossing_a_cell() {
        let parts = plan_line_segments(b"a\nb\nc\nxx\ny", 4).unwrap();
        use LineSegmentKind::{BoundarySeam, ChunkInterior};
        let layout: Vec<_> = parts.iter().map(|s| (s.offset, s.len, s.kind)).collect();
        assert_eq!(
            layout,
            [
                (0, 4, ChunkInterior),
                (4, 2, ChunkInterior),
                (6, 3, BoundarySeam),
                (9, 1, ChunkInterior)
            ]
        );
        assert!(plan_line_segments(b"", 0).is_err());
    }
}
