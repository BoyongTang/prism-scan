use super::MetalEngine;
use crate::TILE_BYTES;
use objc2::rc::autoreleasepool;
use prism_core::{reduce_summaries, ChunkKernel, ChunkPlan, MmapFile, PrismError, ScanStats};
use prism_hal_simd::SimdEngine;
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use std::io::Write;

const PAGE: usize = 4096;
const CHUNK: usize = 3 * PAGE;

fn mapped_corpus() -> (tempfile::TempPath, MmapFile) {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    for index in 0..32 {
        let mut page = [b'x'; PAGE];
        page[..4].copy_from_slice(b"\"\n{:");
        if index % 2 == 0 {
            page[32] = b'"';
        }
        page[63..71].copy_from_slice(b",{}[]:\n\n");
        // Every 4 KiB seam has an odd slash run before its first quote. This
        // covers CPU -> GPU, GPU -> GPU and GPU -> CPU, whatever the VM base.
        let run = if index % 2 == 0 { 3 } else { 1 };
        page[PAGE - run..].fill(b'\\');
        file.write_all(&page).unwrap();
    }
    let path = file.into_temp_path();
    let mmap = MmapFile::open(&path).unwrap();
    (path, mmap)
}

// Keep using the caller's physical plan for the two CPU backends even though
// the synthetic 4 KiB-page view may begin in the middle of a native OS page.
fn scan_cpu(kernel: &dyn ChunkKernel, bytes: &[u8], plan: &ChunkPlan) -> ScanStats {
    let chunks = plan
        .chunks
        .iter()
        .map(|c| (c.offset, c.len, c.incoming_escape));
    let tail = plan
        .tail_residue
        .iter()
        .map(|t| (t.offset, t.len, t.incoming_escape));
    let summaries = chunks.chain(tail).map(|(start, len, incoming)| {
        (
            incoming,
            kernel.scan_slice(&bytes[start..start + len], incoming),
        )
    });
    reduce_summaries(
        summaries,
        plan.chunks.len(),
        plan.tail_residue.map_or(0, |t| t.len),
    )
    .unwrap()
}

#[test]
fn four_kib_page_offsets_scan_only_the_doubly_aligned_interior() {
    if !MetalEngine::is_available() {
        return;
    }
    let engine = MetalEngine::new().unwrap();
    let (_path, mmap) = mapped_corpus();
    let storage = mmap.as_slice();
    let base_mod = storage.as_ptr() as usize % TILE_BYTES;
    for address_mod in [PAGE, 2 * PAGE, 3 * PAGE] {
        let offset = (TILE_BYTES + address_mod - base_mod) % TILE_BYTES;
        let view = &storage[offset..];
        assert_eq!(view.as_ptr() as usize % TILE_BYTES, address_mod);
        // Reject an invalid address before invoking the native no-copy API,
        // even if the caller bypasses the scan planner and supplies a full tile.
        assert!(matches!(
            engine.submit(&view[..TILE_BYTES], PAGE, false, None, None),
            Err(PrismError::Invariant(_))
        ));
        let head = TILE_BYTES - address_mod;
        // The negative control has enough bytes for a tile if address
        // alignment is ignored, but lacks a complete aligned interval.
        for (len, has_gpu) in [
            (0, false),
            (head, false),
            (head + TILE_BYTES - 1, false),
            (head + TILE_BYTES, true),
            (head + 3 * TILE_BYTES + PAGE + 1, true),
        ] {
            let bytes = &view[..len];
            let plan = ChunkPlan::build(bytes, PAGE, CHUNK).unwrap();
            let expected = ScanStats {
                chunks_processed: (len / PAGE).div_ceil(CHUNK / PAGE),
                tail_residue_bytes: len % PAGE,
                ..scan_contiguous_oracle(bytes)
            };
            assert_eq!(scan_cpu(&ScalarEngine, bytes, &plan), expected);
            assert_eq!(scan_cpu(&SimdEngine::detect(), bytes, &plan), expected);

            // A nonzero sub-tile budget cannot submit a command. This test
            // would fail if scan_inner silently routed every case to the CPU.
            let small_batch = autoreleasepool(|_| engine.scan_inner(bytes, PAGE, &plan, PAGE));
            if has_gpu {
                assert!(matches!(small_batch, Err(PrismError::Metal(_))));
            } else {
                assert_eq!(small_batch.unwrap(), expected);
            }
            // With one tile per batch the longest case submits three commands,
            // recycling the first of two in-flight slots.
            let actual =
                autoreleasepool(|_| engine.scan_inner(bytes, PAGE, &plan, TILE_BYTES)).unwrap();
            assert_eq!(
                actual, expected,
                "pointer modulo 16 KiB={address_mod}, len={len}"
            );
        }
    }
}

#[test]
fn four_kib_sieve_preserves_each_original_tile_and_escape_carry() {
    use prism_hal_simd::sieve::sieve_tile;

    if !MetalEngine::is_available() {
        return;
    }
    let engine = MetalEngine::new().unwrap();
    let key = b"\"payment_error\"";
    let anchors = [key.to_vec()];
    let mut bytes = vec![b'x'; 16 * TILE_BYTES];
    for page in bytes.chunks_exact_mut(PAGE) {
        page[31..37].copy_from_slice(b"\"i\n\"o\n");
    }
    // Carry must survive the entire first tile for every tested start.
    bytes[..2 * TILE_BYTES].fill(b'\\');
    // Each possible 4 KiB phase has a split anchor in one pair of tiles,
    // and complete anchors in others. Both halves of a split are absent
    // from the tile-local candidates unless the spelling also occurs there.
    for phase in 0..4 {
        let begin = (4 + 3 * phase) * TILE_BYTES + phase * PAGE - 4;
        bytes[begin..begin + key.len()].copy_from_slice(key);
    }
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&bytes).unwrap();
    let mmap = MmapFile::open(file.path()).unwrap();
    let storage = mmap.as_slice();
    let base_mod = storage.as_ptr() as usize % TILE_BYTES;
    for address_mod in [PAGE, 2 * PAGE, 3 * PAGE] {
        let offset = (TILE_BYTES + address_mod - base_mod) % TILE_BYTES;
        let view = &storage[offset..offset + 15 * TILE_BYTES];
        assert_eq!(view.as_ptr() as usize % TILE_BYTES, address_mod);
        for incoming in [false, true] {
            let mut result = Vec::new();
            autoreleasepool(|_| {
                engine.sieve_inner(view, PAGE, incoming, &anchors, &mut result, &mut None)
            })
            .unwrap();
            let mut carry = incoming;
            let expected: Vec<_> = view
                .chunks_exact(TILE_BYTES)
                .map(|tile| {
                    let scalar = sieve_tile(tile, carry, &anchors, true);
                    carry = scalar.outgoing_escape;
                    scalar
                })
                .collect();
            assert_eq!(result[0].outgoing_escape, incoming);
            assert!(result.iter().any(|tile| !tile.candidate));
            assert!(result.iter().skip(2).any(|tile| tile.candidate));
            assert_eq!(result, expected, "pointer modulo 16 KiB={address_mod}");
        }
    }
}
