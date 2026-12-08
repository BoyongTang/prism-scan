use super::{scan_contiguous_oracle, ScalarEngine};
use prism_core::chunk::ChunkPlan;
use prism_core::mmap::{detect_page_size, MmapFile};
use prism_core::seam::{plan_line_segments, LineSegment, LineSegmentKind};
use prism_core::stats::{ChunkKernel, ScanStats};
use std::io::Write;
use tempfile::NamedTempFile;

fn page_size() -> usize {
    detect_page_size().unwrap()
}

// Exercise the public mmap and chunk-kernel entry points, including the physical
// alignment guarantee that a Vec-backed test slice cannot provide.
fn scan(bytes: &[u8], chunk_size: usize) -> ScanStats {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    let path = file.into_temp_path();
    let mmap = MmapFile::open(&path).unwrap();
    mmap.advise_sequential();
    let buf = mmap.as_slice();
    assert_eq!(buf, bytes);

    let page = page_size();
    let whole = bytes.len() / page * page;
    let plan = ChunkPlan::build(buf, page, chunk_size).unwrap();
    assert_eq!(plan.chunks.len(), whole.div_ceil(chunk_size));
    let mut cursor = 0;
    for (index, chunk) in plan.chunks.iter().enumerate() {
        assert_eq!(chunk.index, index);
        assert_eq!(chunk.offset, cursor);
        assert_eq!(chunk.offset % page, 0);
        assert_eq!((buf.as_ptr() as usize + chunk.offset) % page, 0);
        assert_eq!(chunk.len, chunk_size.min(whole - cursor));
        assert!(chunk.len > 0);
        assert_eq!(chunk.len % page, 0);
        assert_eq!(chunk.len % 64, 0);
        cursor += chunk.len;
    }
    assert_eq!(cursor, whole);
    let tail = bytes.len() - whole;
    assert_eq!(
        plan.tail_residue.as_ref().map(|r| (r.offset, r.len)),
        (tail > 0).then_some((whole, tail))
    );

    let stats = ScalarEngine.scan_plan(&mmap, &plan).unwrap();
    let oracle = scan_contiguous_oracle(bytes);
    assert_eq!(oracle.bytes_scanned, bytes.len() as u64);
    assert_eq!(oracle.chunks_processed, usize::from(!bytes.is_empty()));
    assert_eq!(stats.chunks_processed, plan.chunks.len());
    assert_eq!(stats.tail_residue_bytes, tail);
    assert!(stats.semantically_eq(&oracle), "{stats:?} vs {oracle:?}");
    assert_eq!(
        stats,
        ScanStats {
            chunks_processed: stats.chunks_processed,
            tail_residue_bytes: tail,
            ..oracle
        }
    );
    stats
}

fn assert_counts(
    stats: ScanStats,
    quotes: u64,
    structural: u64,
    newlines: u64,
    records: u64,
    open: bool,
    carry: bool,
) {
    assert_eq!(
        (
            stats.clean_quotes,
            stats.structural_chars,
            stats.record_newlines,
            stats.records,
            stats.unclosed_string_at_eof,
            stats.trailing_backslash_carry_at_eof
        ),
        (quotes, structural, newlines, records, open, carry)
    );
}

fn check_segments(buf: &[u8], size: usize) -> Vec<LineSegment> {
    let segments = plan_line_segments(buf, size).unwrap();
    let mut reconstructed = Vec::with_capacity(buf.len());
    for segment in &segments {
        assert_eq!(segment.offset, reconstructed.len());
        assert!(segment.len > 0);
        let end = segment.offset + segment.len;
        if end < buf.len() {
            assert_eq!(buf[end - 1], b'\n');
            assert!(!scan_contiguous_oracle(&buf[..end]).unclosed_string_at_eof);
        }
        reconstructed.extend_from_slice(&buf[segment.offset..end]);
    }
    assert_eq!(reconstructed, buf);
    segments
}

#[test]
fn empty_file_maps_and_scans() {
    let stats = scan(b"", page_size());
    assert_eq!(stats.chunks_processed, 0);
    assert_counts(stats, 0, 0, 0, 0, false, false);
    assert!(check_segments(b"", page_size()).is_empty());
}

#[test]
fn single_byte_lexical_states() {
    let page = page_size();
    assert_counts(scan(b"\n", page), 0, 0, 1, 1, false, false);
    assert_counts(scan(b"{", page), 0, 1, 0, 1, false, false);
    assert_counts(scan(b"\"", page), 1, 0, 0, 1, true, false);
    assert_counts(scan(b"\\", page), 0, 0, 0, 1, false, true);
}

#[test]
fn subpage_file_is_residue_only() {
    let page = page_size();
    let stats = scan(&vec![b','; page - 1], page);
    assert_eq!(stats.tail_residue_bytes, page - 1);
    assert_counts(stats, 0, (page - 1) as u64, 0, 1, false, false);
}

#[test]
fn exact_pages_allow_short_final_macro_chunk_without_tail() {
    let page = page_size();
    let stats = scan(&vec![b'x'; 3 * page], 2 * page);
    assert_eq!(stats.tail_residue_bytes, 0);
    assert_eq!(stats.chunks_processed, 2);
    assert_counts(stats, 0, 0, 0, 1, false, false);
}

#[test]
fn newlines_at_both_edges_of_macro_chunks() {
    let page = page_size();
    let mut bytes = vec![b'x'; 2 * page];
    bytes[page - 1..page + 1].fill(b'\n');
    assert_counts(scan(&bytes, page), 0, 0, 2, 3, false, false);
}

#[test]
fn boundary_quotes_after_one_to_four_backslashes() {
    let page = page_size();
    for run in 1..=4 {
        // First place the quote exactly at the grid. Then split the slash
        // run itself across it, leaving the quote in the second chunk.
        for quote in [page, page + run / 2] {
            let mut bytes = vec![b'x'; 2 * page];
            bytes[quote - run..quote].fill(b'\\');
            bytes[quote] = b'"';
            bytes[quote + 1] = b'{';
            bytes[2 * page - 1] = b'\n';
            let open = run % 2 == 0;
            assert_counts(
                scan(&bytes, page),
                u64::from(open),
                u64::from(!open),
                u64::from(!open),
                1,
                open,
                false,
            );
        }
    }
    // No non-backslash resets the incoming odd carry over entire pages.
    let mut bytes = vec![b'\\'; 3 * page + 1];
    bytes[0] = b'x';
    assert_counts(scan(&bytes[..3 * page], page), 0, 0, 0, 1, false, true);
    assert_counts(scan(&bytes, page), 0, 0, 0, 1, false, false);
    bytes[3 * page] = b'"';
    assert_counts(scan(&bytes, page), 0, 0, 0, 1, false, false);
}

#[test]
fn string_spans_three_chunks_and_hides_entire_middle_chunk() {
    let page = page_size();
    let mut bytes = vec![b'x'; 3 * page];
    bytes[page - 1] = b'"';
    bytes[page..2 * page].fill(b':');
    bytes[2 * page] = b'"';
    bytes[2 * page + 1] = b'}';
    bytes[3 * page - 1] = b'\n';
    assert_counts(scan(&bytes, page), 2, 1, 1, 1, false, false);
}

#[test]
fn quoted_bare_newlines_surround_grid_boundary() {
    let page = page_size();
    let mut bytes = vec![b'x'; 2 * page];
    bytes[page - 3] = b'"';
    bytes[page - 1..page + 2].fill(b'\n');
    bytes[page + 3] = b'"';
    bytes[page + 4] = b'\n';
    bytes[2 * page - 1] = b'\n';
    assert_counts(scan(&bytes, page), 2, 0, 2, 2, false, false);
    check_segments(&bytes, page);
}

#[test]
fn unbroken_record_across_four_chunks_is_one_seam() {
    let page = page_size();
    let bytes = vec![b'a'; 4 * page + 7];
    let segments = check_segments(&bytes, page);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].kind, LineSegmentKind::BoundarySeam);
    assert_counts(scan(&bytes, page), 0, 0, 0, 1, false, false);
}

#[test]
fn record_count_uses_effective_newline_at_eof() {
    let page = page_size();
    assert_counts(scan(b"a\nb\n", page), 0, 0, 2, 2, false, false);
    assert_counts(scan(b"a\nb", page), 0, 0, 1, 2, false, false);
    assert_counts(scan(b"a\n\"b\n", page), 1, 0, 1, 2, true, false);
    assert_counts(scan(b"\\{\n\n", page), 0, 1, 2, 2, false, false);
}

#[test]
fn utf8_code_points_split_at_each_interior_byte() {
    let page = page_size();
    for code_point in ["中", "🦀"] {
        for split in 1..code_point.len() {
            let mut bytes = vec![b'x'; 2 * page];
            bytes[0] = b'{';
            bytes[1] = b'"';
            let start = page - split;
            bytes[start..start + code_point.len()].copy_from_slice(code_point.as_bytes());
            bytes[2 * page - 3..].copy_from_slice(b"\"}\n");
            assert_counts(scan(&bytes, page), 2, 2, 1, 1, false, false);
        }
    }
}

struct FuzzRng(u64);

impl FuzzRng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn byte(&mut self) -> u8 {
        let word = self.next();
        match word & 7 {
            0..=2 => b'\\',
            3 => b'"',
            4 => b"\n{}[]:,"[((word >> 8) % 7) as usize],
            _ => (word >> 56) as u8,
        }
    }
}

#[test]
fn two_hundred_seeded_binary_corpora_match_oracle_and_reassemble() {
    let page = page_size();
    let mut rng = FuzzRng(0x5052_4953_4d5f_465a);
    for case in 0..200 {
        let len = match case % 5 {
            0 => page - 1,
            1 => 2 * page,
            _ => 2 * page + (rng.next() as usize % (3 * page)),
        };
        let bytes: Vec<_> = (0..len).map(|_| rng.byte()).collect();
        scan(&bytes, page);
        check_segments(&bytes, page);
    }
}
