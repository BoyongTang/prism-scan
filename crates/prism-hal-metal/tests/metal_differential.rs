use prism_hal_metal::MetalEngine;

#[test]
fn availability_and_construction_agree() {
    if MetalEngine::is_available() {
        MetalEngine::new().expect("a supported device must compile and initialize the scan kernel");
    } else {
        let error = MetalEngine::new()
            .err()
            .expect("constructing without a supported Metal device should return an error");
        assert!(!error.to_string().is_empty());
    }
    #[cfg(not(target_os = "macos"))]
    assert!(!MetalEngine::is_available());
}

#[cfg(target_os = "macos")]
mod gpu {
    use super::*;
    use prism_core::{ChunkKernel, ChunkPlan, MmapFile, ScanStats, DEFAULT_MACRO_CHUNK_BYTES};
    use prism_hal_simd::SimdEngine;
    use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
    use proptest::prelude::*;
    use proptest::test_runner::{Config, FileFailurePersistence, TestRunner};
    use std::fs;
    use std::io::{Seek, SeekFrom, Write};
    use std::path::Path;
    use tempfile::tempdir;

    const TILE: usize = 16 * 1024;
    const BATCH: usize = 256 * 1024 * 1024;

    fn hardware() -> Option<MetalEngine> {
        let available = MetalEngine::is_available();
        assert!(
            available || std::env::var("PRISM_REQUIRE_METAL").as_deref() != Ok("1"),
            "native Metal device required"
        );
        available.then(|| {
            MetalEngine::new()
                .expect("Metal device found but the GPU pipeline failed to initialize")
        })
    }

    fn four_way(engine: &MetalEngine, path: &Path, chunk: usize, batch: usize) -> ScanStats {
        let mmap = MmapFile::open(path).unwrap();
        let bytes = mmap.as_slice();
        let plan = ChunkPlan::build(bytes, mmap.page_size(), chunk).unwrap();
        let expected = ScanStats {
            chunks_processed: plan.chunks.len(),
            tail_residue_bytes: bytes.len() % mmap.page_size(),
            ..scan_contiguous_oracle(bytes)
        };
        assert_eq!(ScalarEngine.scan_plan(&mmap, &plan).unwrap(), expected);
        assert_eq!(
            SimdEngine::detect().scan_plan(&mmap, &plan).unwrap(),
            expected
        );
        let gpu = engine.scan(&mmap, &plan, batch).unwrap();
        assert_eq!(
            gpu,
            expected,
            "len={} chunk={chunk} batch={batch}",
            bytes.len()
        );
        gpu
    }

    #[test]
    fn exact_and_partial_tiles_including_cpu_only_inputs() {
        let Some(engine) = hardware() else { return };
        let dir = tempdir().unwrap();
        let path = dir.path().join("bounds");
        let motif = b"\\\"\xff,\n]}\" \\\\\\\"{,:\n";
        for len in [
            0,
            1,
            63,
            64,
            TILE - 1,
            TILE,
            TILE + 1,
            3 * TILE,
            3 * TILE + 1,
            3 * TILE + 4096,
            3 * TILE + 8192,
            3 * TILE + 12288,
        ] {
            let data: Vec<_> = motif.iter().copied().cycle().take(len).collect();
            fs::write(&path, data).unwrap();
            four_way(&engine, &path, 2 * TILE, TILE);
        }
    }

    #[test]
    fn long_backslash_runs_cross_tile_and_batch_starts() {
        let Some(engine) = hardware() else { return };
        let dir = tempdir().unwrap();
        let path = dir.path().join("slashes");
        for run in [40_000usize, 40_001, 80_001] {
            let len = (run + 6).div_ceil(TILE) * TILE + TILE + 1;
            let mut data = vec![b'x'; len];
            data[0] = b'{';
            data[1..=run].fill(b'\\');
            data[run + 1..run + 4].copy_from_slice(b"\"}\n");
            data[len - 1] = b'\n';
            fs::write(&path, data).unwrap();
            for batch in [TILE, 2 * TILE, 4 * TILE] {
                let stats = four_way(&engine, &path, TILE, batch);
                let open = run % 2 == 0;
                assert_eq!(stats.unclosed_string_at_eof, open);
                assert_eq!(stats.clean_quotes, u64::from(open));
                assert_eq!(stats.structural_chars, if open { 1 } else { 2 });
                assert_eq!(stats.record_newlines, if open { 0 } else { 2 });
            }
        }
    }

    #[test]
    fn hundreds_of_propagating_tiles_keep_their_entry_carry() {
        let Some(engine) = hardware() else { return };
        let dir = tempdir().unwrap();
        let path = dir.path().join("propagating-tiles");
        let mut data = vec![b'\\'; 512 * TILE];
        data.extend_from_slice(b"\"}\n");
        for odd in [false, true] {
            data[0] = if odd { b'x' } else { b'\\' };
            fs::write(&path, &data).unwrap();
            for batch in [32 * TILE, 512 * TILE] {
                let stats = four_way(&engine, &path, 32 * TILE, batch);
                assert_eq!(stats.clean_quotes, u64::from(!odd));
                assert_eq!(stats.record_newlines, u64::from(odd));
            }
        }
    }

    #[test]
    fn giant_string_crosses_two_256_mib_batch_boundaries() {
        let Some(engine) = hardware() else { return };
        let dir = tempdir().unwrap();
        let path = dir.path().join("sparse");
        let len = 2 * BATCH + TILE + 9;
        for closed in [false, true] {
            // Sparse zero-filled extents keep the stream exact without a huge
            // heap allocation. Close the writer before creating the mapping.
            let mut file = fs::File::create(&path).unwrap();
            file.set_len(len as u64).unwrap();
            let mut put = |at: usize, bytes: &[u8]| {
                file.seek(SeekFrom::Start(at as u64)).unwrap();
                file.write_all(bytes).unwrap();
            };
            put(0, b"{\"");
            for edge in [BATCH, 2 * BATCH] {
                put(edge - 1, b"\\\"\n{");
            }
            if closed {
                put(2 * BATCH + TILE / 2, b"\"}\n");
            }
            put(len - 1, b"\n");
            drop(file);
            let stats = four_way(&engine, &path, DEFAULT_MACRO_CHUNK_BYTES, BATCH);
            assert_eq!(stats.unclosed_string_at_eof, !closed);
            assert_eq!(stats.clean_quotes, if closed { 2 } else { 1 });
            assert_eq!(stats.structural_chars, if closed { 2 } else { 1 });
            assert_eq!(stats.record_newlines, if closed { 2 } else { 0 });
        }
    }

    fn corpus(tokens: &[(u8, u8)], len: usize) -> Vec<u8> {
        let mut motif = Vec::new();
        for &(kind, arg) in tokens {
            match kind % 16 {
                0..=2 => motif.resize(motif.len() + 1 + usize::from(arg), b'\\'),
                3..=4 => motif.push(b'"'),
                5 => motif.push(b'\n'),
                6..=8 => motif.push(b"{}[]:,"[usize::from(arg % 6)]),
                9 => motif.extend_from_slice("中🦀".as_bytes()),
                _ => motif.push(arg),
            }
        }
        motif.iter().copied().cycle().take(len).collect()
    }

    #[test]
    fn one_thousand_twenty_four_four_way_hardware_cases() {
        let Some(engine) = hardware() else { return };
        let dir = tempdir().unwrap();
        let path = dir.path().join("case");
        let strategy = (
            prop::collection::vec((any::<u8>(), any::<u8>()), 1..=96),
            2usize..=5,
            0usize..TILE,
            1usize..=3,
            1usize..=4,
            0usize..=129,
        );
        let mut runner = TestRunner::new(Config {
            cases: 1024,
            source_file: Some(file!()),
            failure_persistence: Some(Box::new(FileFailurePersistence::WithSource("regressions"))),
            ..Config::default()
        });
        runner
            .run(
                &strategy,
                |(tokens, tiles, tail, chunk_tiles, batch_tiles, run)| {
                    // At least two full 16 KiB tiles always enter the real GPU path.
                    let len = tiles * TILE + tail;
                    let mut bytes = corpus(&tokens, len);
                    if run != 0 {
                        for edge in (TILE..len).step_by(TILE) {
                            bytes[edge - run..edge].fill(b'\\');
                            bytes[edge] = b'"';
                        }
                    }
                    fs::write(&path, bytes).unwrap();
                    four_way(&engine, &path, chunk_tiles * TILE, batch_tiles * TILE);
                    Ok(())
                },
            )
            .unwrap();
    }
}
