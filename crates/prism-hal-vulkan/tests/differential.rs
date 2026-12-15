use prism_core::{ChunkKernel, ChunkPlan, MmapFile, PrismError, ScanStats};
use prism_hal_simd::{sieve::sieve_tile, SimdEngine};
use prism_hal_vulkan::VulkanEngine;
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use proptest::prelude::*;
use proptest::test_runner::{Config, FileFailurePersistence, TestRunner};
use std::{fs, path::Path};
use tempfile::tempdir;

const TILE: usize = 16 * 1024;

struct Engines {
    wgsl: VulkanEngine,
    #[cfg(target_os = "macos")]
    metal: Option<prism_hal_metal::MetalEngine>,
}

fn device() -> Option<Engines> {
    match VulkanEngine::for_tests(2 * TILE) {
        Ok(e) => {
            eprintln!(
                "WGSL adapter: {} / {:?} ({})",
                e.name(),
                e.adapter_backend(),
                if e.is_software() {
                    "software"
                } else {
                    "hardware"
                }
            );
            #[cfg(target_os = "macos")]
            let metal = {
                use prism_hal_metal::MetalEngine;
                let native = MetalEngine::is_available().then(|| MetalEngine::new().unwrap());
                if std::env::var("PRISM_REQUIRE_WGPU").as_deref() == Ok("1") {
                    assert!(
                        native.is_some(),
                        "the macOS differential requires native Metal"
                    );
                }
                native
            };
            Some(Engines {
                wgsl: e,
                #[cfg(target_os = "macos")]
                metal,
            })
        }
        Err(PrismError::VulkanUnavailable)
            if std::env::var("PRISM_REQUIRE_WGPU").as_deref() != Ok("1") =>
        {
            eprintln!(
                "No WGSL adapter. Set PRISM_REQUIRE_WGPU=1 to require actual device execution."
            );
            None
        }
        Err(e) => panic!("could not run required WGSL device test: {e}"),
    }
}

// The real mmap path must preserve both semantic fields and P1 chunk/tail
// metadata. Recreate and close the writer before every new mapping.
fn mapping(path: &Path, bytes: &[u8]) -> MmapFile {
    fs::write(path, bytes).unwrap();
    MmapFile::open(path).unwrap()
}

fn scan(engine: &Engines, mmap: &MmapFile) -> ScanStats {
    let buf = mmap.as_slice();
    let page = mmap.page_size();
    let plan = ChunkPlan::build(mmap.as_slice(), page, 3 * page).unwrap();
    let expected = ScanStats {
        chunks_processed: plan.chunks.len(),
        tail_residue_bytes: buf.len() % page,
        ..scan_contiguous_oracle(buf)
    };
    assert_eq!(ScalarEngine.scan_plan(mmap, &plan).unwrap(), expected);
    assert_eq!(
        SimdEngine::detect().scan_plan(mmap, &plan).unwrap(),
        expected
    );
    #[cfg(target_os = "macos")]
    if let Some(metal) = &engine.metal {
        assert_eq!(metal.scan(mmap, &plan, 2 * TILE).unwrap(), expected);
    }
    let actual = engine.wgsl.scan(mmap, &plan).unwrap();
    assert_eq!(actual, expected, "bytes={}", buf.len());
    actual
}

fn sieve(engine: &Engines, mmap: &MmapFile, mut incoming: bool, anchors: &[Vec<u8>]) {
    let buf = mmap.as_slice();
    let tiles = engine.wgsl.sieve(buf, incoming, anchors).unwrap();
    #[cfg(target_os = "macos")]
    if let Some(metal) = &engine.metal {
        let quantum = TILE.max(mmap.page_size());
        let end = buf.len() / quantum * quantum;
        let native = metal.sieve(mmap, 0..end, incoming, anchors).unwrap();
        assert_eq!(native, tiles[..end / TILE]);
    }
    assert_eq!(tiles.len(), buf.len().div_ceil(TILE));
    for (i, (tile, data)) in tiles.iter().zip(buf.chunks(TILE)).enumerate() {
        let expected = sieve_tile(data, incoming, anchors, true);
        assert_eq!(sieve_tile(data, incoming, anchors, false), expected);
        assert_eq!(tile.odd_quotes, expected.odd_quotes, "tile {i}");
        assert_eq!(tile.outgoing_escape, expected.outgoing_escape, "tile {i}");
        assert_eq!(tile.candidate, expected.candidate, "tile {i}");
        assert_eq!(tile.newlines, expected.newlines, "tile {i}");
        assert_eq!(tile.outside_newlines, expected.outside_newlines, "tile {i}");
        incoming = expected.outgoing_escape;
    }
}

#[test]
fn auto_selection_excludes_software_adapters() {
    let Some(explicit) = device() else { return };
    let automatic = VulkanEngine::for_auto(2 * TILE);
    if explicit.wgsl.is_software() {
        // Explicit selection prefers eligible hardware too. If it selected
        // Lavapipe, auto must decline this same software-only configuration.
        assert!(matches!(automatic, Err(PrismError::VulkanUnavailable)));
    } else {
        assert!(!automatic.unwrap().is_software());
    }
}

#[test]
fn cross_half_lane_tile_and_staging_boundaries() {
    let Some(engine) = device() else { return };
    let dir = tempdir().unwrap();
    let path = dir.path().join("edges");
    let mut bytes = vec![b'x'; 6 * TILE + 65];
    // Odd/even backslash runs and quote parity on either side of every
    // 32-bit half, 64-byte lane, 128-byte lane pair, tile and batch boundary.
    for pos in [31, 63, 127, 1023, TILE - 1, 2 * TILE - 1, 4 * TILE - 1] {
        bytes[pos - 2..pos + 6].copy_from_slice(b"\\\\\"{\n\\\"\n");
    }
    bytes[5 * TILE - 1] = b'\\';
    for tail in [0, 1, 31, 32, 33, 63, 64, 65, 4096, 8192, 12288] {
        let len = 5 * TILE + tail;
        let mmap = mapping(&path, &bytes[..len]);
        scan(&engine, &mmap);
        sieve(&engine, &mmap, true, &[b"XYZ".to_vec()]);
    }
    for n in [0, 1, 31, 32, 63, 64, TILE - 1, TILE] {
        let mmap = mapping(&path, &bytes[..n]);
        scan(&engine, &mmap);
        sieve(&engine, &mmap, false, &[]);
    }
    sieve(&engine, &mapping(&path, &bytes[..6 * TILE]), false, &[]);
    let mut slashes = vec![b'\\'; 7 * TILE + 1];
    slashes[0] = b'{';
    // All-slash groups preserve a preceding odd carry through three batches.
    slashes[7 * TILE] = b'"';
    let stats = scan(&engine, &mapping(&path, &slashes));
    assert_eq!(stats.clean_quotes, 0);
    assert!(!stats.unclosed_string_at_eof);
    sieve(
        &engine,
        &mapping(&path, &slashes[..7 * TILE]),
        true,
        &[b"absent".to_vec()],
    );
}

#[test]
fn quoted_anchor_pivots_preserve_previous_word_and_lane_edges() {
    let Some(engine) = device() else { return };
    let dir = tempdir().unwrap();
    let anchors = [br#""service""#.to_vec(), br#""a""#.to_vec()];
    // Each tile has exactly one copy of each anchor. A dense background of
    // the pivot bytes alone must never count as the quoted spelling.
    let mut data = vec![b's'; 130 * TILE];
    for (i, tile) in data.chunks_exact_mut(TILE).enumerate().take(129) {
        for (j, anchor) in anchors.iter().enumerate() {
            let at = if i == 128 {
                TILE - anchor.len() - j * 128
            } else {
                256 * j + i
            };
            tile[at..at + anchor.len()].copy_from_slice(anchor);
        }
    }
    let mmap = mapping(&dir.path().join("quoted-anchors"), &data);
    sieve(&engine, &mmap, false, &anchors);
    let tiles = engine.wgsl.sieve(&data, false, &anchors).unwrap();
    assert!(tiles[..129].iter().all(|t| t.candidate));
    assert!(!tiles[129].candidate);
}

#[test]
fn anchors_on_word_lane_and_tile_edges() {
    let Some(engine) = device() else { return };
    let anchors = [
        b"\"payment_error\"".to_vec(),
        b"YYY".to_vec(),
        Vec::new(),
        b"status".to_vec(),
    ];
    let mut bytes = vec![b'a'; 4 * TILE];
    for (tile, pos) in [(0, 127), (1, 31)] {
        let start = tile * TILE + pos;
        bytes[start..start + anchors[0].len()].copy_from_slice(&anchors[0]);
        bytes[start + 65..start + 68].copy_from_slice(b"YYY");
        bytes[start + 70..start + 76].copy_from_slice(b"status");
    }
    // The third tile lacks all anchors. The final tile carries an escape
    // and must pass even without any literal match.
    bytes[3 * TILE + 1024] = b'\\';
    let part = 3 * TILE - 4;
    bytes[part..part + anchors[0].len()].copy_from_slice(&anchors[0]);
    let dir = tempdir().unwrap();
    sieve(
        &engine,
        &mapping(&dir.path().join("anchors"), &bytes),
        false,
        &anchors,
    );
    let tiles = engine.wgsl.sieve(&bytes, false, &anchors).unwrap();
    let hit: Vec<_> = tiles.iter().map(|t| t.candidate).collect();
    assert_eq!(hit, [true, true, false, true]);
}

struct Gen(u64);
impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn byte(&mut self) -> u8 {
        let x = self.next();
        match x % 16 {
            0..=4 => b'\\',
            5..=6 => b'"',
            7 => b'\n',
            8..=10 => b"{}[]:,"[((x >> 9) % 6) as usize],
            _ => (x >> 56) as u8,
        }
    }
}

#[test]
fn proptest_1024_scan_and_sieve_device_differentials() {
    let Some(engine) = device() else { return };
    let dir = tempdir().unwrap();
    let path = dir.path().join("fuzz");
    let anchors = [b"needle".to_vec(), b"\"x\"".to_vec()];
    let cases = (
        any::<u64>(),
        1usize..=6,
        0usize..TILE,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::option::of(0usize..TILE),
    );
    let mut runner = TestRunner::new(Config {
        cases: 1024,
        source_file: Some(file!()),
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource("regressions"))),
        ..Config::default()
    });
    runner
        .run(
            &cases,
            |(seed, tiles, tail, clean, long_run, incoming, hit)| {
                let mut rng = Gen(seed | 1);
                let mut bytes: Vec<_> = (0..tiles * TILE + tail).map(|_| rng.byte()).collect();
                if clean {
                    bytes[..TILE].fill(b'x');
                }
                if let Some(start) = hit {
                    let needles = b"needle\"x\"";
                    if let Some(span) = bytes.get_mut(start..start + needles.len()) {
                        span.copy_from_slice(needles);
                    }
                }
                if long_run && tiles >= 3 {
                    bytes[TILE - 1..2 * TILE + 65].fill(b'\\');
                    bytes[2 * TILE + 65] = b'"';
                }
                let mmap = mapping(&path, &bytes);
                scan(&engine, &mmap);
                sieve(&engine, &mmap, incoming, &anchors);
                Ok(())
            },
        )
        .unwrap();
}
