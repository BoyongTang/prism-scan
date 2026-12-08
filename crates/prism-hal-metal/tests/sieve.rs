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
            let actual = engine.sieve(mmap.as_slice(), incoming, &anchors).unwrap();
            let mut carry = incoming;
            for (tile, chunk) in actual.iter().zip(bytes.chunks_exact(TILE_BYTES)) {
                let scalar = sieve_tile(chunk, carry, &anchors, true);
                assert_eq!(*tile, scalar);
                carry = scalar.outgoing_escape;
            }
            assert_eq!(actual.len(), 4);
        }
    }
    assert!(engine
        .sieve(&mmap.as_slice()[1..1 + TILE_BYTES], false, &[])
        .is_err());
}
