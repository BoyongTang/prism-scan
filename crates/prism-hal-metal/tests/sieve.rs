#[cfg(target_os = "macos")]
#[test]
fn gpu_sieve_matches_independent_cpu_word_masks_and_anchor_candidates() {
    use prism_core::MmapFile;
    use prism_hal_metal::{MetalEngine, TILE_BYTES};
    use prism_hal_simd::sieve::sieve_tile;
    use std::io::Write;
    if !MetalEngine::is_available() {
        return;
    }
    let engine = MetalEngine::new().unwrap();
    let key = b"\"long_anchor\"";
    let mut bytes = vec![b'x'; TILE_BYTES * 4];
    bytes[2..12].copy_from_slice(b"\"abc\n\",\n\n\n");
    bytes[62..62 + key.len()].copy_from_slice(key);
    bytes[TILE_BYTES - 1] = b'\\';
    bytes[TILE_BYTES..TILE_BYTES * 2].fill(b'\\');
    bytes[2 * TILE_BYTES..2 * TILE_BYTES + 5].copy_from_slice(b"\"\n\":\n");
    let s = 3 * TILE_BYTES - 5;
    bytes[s..s + key.len()].copy_from_slice(key);
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&bytes).unwrap();
    let mmap = MmapFile::open(f.path()).unwrap();
    for anchors in [
        vec![key.to_vec()],
        vec![key.to_vec(), b"missing".to_vec()],
        vec![],
    ] {
        for incoming in [false, true] {
            let actual = engine
                .sieve(&mmap, 0..bytes.len(), incoming, &anchors)
                .unwrap();
            let mut carry = incoming;
            for (tile, chunk) in actual.iter().zip(bytes.chunks_exact(TILE_BYTES)) {
                let scalar = sieve_tile(chunk, carry, &anchors, true);
                assert_eq!(*tile, scalar);
                carry = scalar.outgoing_escape;
            }
            assert_eq!(actual.len(), 4);
        }
    }
    assert!(engine.sieve(&mmap, 1..1 + TILE_BYTES, false, &[]).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn gpu_sieve_requires_all_four_anchors_across_lanes() {
    use prism_core::MmapFile;
    use prism_hal_metal::{MetalEngine, TILE_BYTES};
    use prism_hal_simd::sieve::sieve_tile;
    use std::io::Write;

    if !MetalEngine::is_available() {
        return;
    }
    let engine = MetalEngine::new().unwrap();
    let anchors = [
        b"\"status\"".to_vec(),
        b"0123456789abcdef".to_vec(),
        b"\"auth\"".to_vec(),
        b"z".to_vec(),
    ];
    let mut bytes = vec![b'x'; 3 * TILE_BYTES];
    // A quoted pivot can lie in the next lane. A maximum-length anchor can
    // straddle two words. The last-byte pivot must set the high bitmap bit.
    for tile in bytes.chunks_exact_mut(TILE_BYTES) {
        for (a, start) in anchors.iter().zip([63, 123, 7 * 64 + 31, TILE_BYTES - 1]) {
            tile[start..start + a.len()].copy_from_slice(a);
        }
    }
    bytes[2 * TILE_BYTES - 1] = b'x';
    bytes[2 * TILE_BYTES + 123 + 3] = b'x';
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&bytes).unwrap();
    let mmap = MmapFile::open(f.path()).unwrap();
    // Also cover the type-checked mapping range at zero length and at EOF.
    assert!(engine
        .sieve(&mmap, bytes.len()..bytes.len(), true, &anchors)
        .unwrap()
        .is_empty());
    assert!(engine
        .sieve(&mmap, 0..bytes.len() + TILE_BYTES, false, &anchors)
        .is_err());
    let actual = engine
        .sieve(&mmap, 0..bytes.len(), false, &anchors)
        .unwrap();
    assert_eq!(
        actual.iter().map(|tile| tile.candidate).collect::<Vec<_>>(),
        [true, false, false]
    );
    for (result, bytes) in actual.iter().zip(bytes.chunks_exact(TILE_BYTES)) {
        let reference = sieve_tile(bytes, false, &anchors, true);
        assert_eq!(result, &reference);
        assert_eq!(sieve_tile(bytes, false, &anchors, false), reference);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn mixed_carries_cross_simd_groups_and_a_partial_final_stripe() {
    use prism_core::MmapFile;
    use prism_hal_metal::{MetalEngine, TILE_BYTES};
    use prism_hal_simd::sieve::sieve_tile;
    use std::io::Write;

    if !MetalEngine::is_available() {
        return;
    }
    let engine = MetalEngine::new().unwrap();
    let mut bytes = vec![b'\\'; (256 + 65) * TILE_BYTES];
    // The all-slash tiles propagate. Each mixed tile observes its entry via
    // a leading quote and LF, then fixes the carry for subsequent tiles.
    for (i, tile) in bytes.chunks_exact_mut(TILE_BYTES).enumerate() {
        if i % 17 == 5 || matches!(i, 31 | 32 | 63 | 255 | 256 | 320) {
            tile[..3].copy_from_slice(b"\"\n,");
            let suffix = 1 + (i % 6);
            tile[TILE_BYTES - suffix - 1] = b'x';
        }
    }
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&bytes).unwrap();
    let mmap = MmapFile::open(file.path()).unwrap();
    for incoming in [false, true] {
        let result = engine.sieve(&mmap, 0..bytes.len(), incoming, &[]).unwrap();
        assert_eq!(result.len(), bytes.len() / TILE_BYTES);
        let mut carry = incoming;
        for (i, (tile, got)) in bytes.chunks_exact(TILE_BYTES).zip(result).enumerate() {
            let expected = sieve_tile(tile, carry, &[], true);
            assert_eq!(got, expected, "tile {i}, incoming={carry}");
            carry = expected.outgoing_escape;
        }
    }
}
