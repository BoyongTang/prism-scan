use prism_core::{ChunkKernel, ChunkPlan, MmapFile, PrismError, ScanStats};
use prism_hal_simd::{sieve::sieve_tile, SimdEngine};
use prism_hal_vulkan::VulkanEngine;
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use std::{fs, path::Path};
use tempfile::tempdir;

const TILE: usize = 16 * 1024;

fn device() -> Option<VulkanEngine> {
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
            Some(e)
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
fn scan(engine: &VulkanEngine, path: &Path, buf: &[u8]) -> ScanStats {
    fs::write(path, buf).unwrap();
    let mmap = MmapFile::open(path).unwrap();
    let page = mmap.page_size();
    let plan = ChunkPlan::build(mmap.as_slice(), page, 3 * page).unwrap();
    let expected = ScanStats {
        chunks_processed: plan.chunks.len(),
        tail_residue_bytes: buf.len() % page,
        ..scan_contiguous_oracle(buf)
    };
    assert_eq!(ScalarEngine.scan_plan(&mmap, &plan).unwrap(), expected);
    assert_eq!(
        SimdEngine::detect().scan_plan(&mmap, &plan).unwrap(),
        expected
    );
    let actual = engine.scan(&mmap, &plan).unwrap();
    assert_eq!(actual, expected, "bytes={}", buf.len());
    actual
}

fn sieve(engine: &VulkanEngine, buf: &[u8], mut incoming: bool, anchors: &[Vec<u8>]) {
    let tiles = engine.sieve(buf, incoming, anchors).unwrap();
    assert_eq!(tiles.len(), buf.len().div_ceil(TILE));
    for (i, (tile, data)) in tiles.iter().zip(buf.chunks(TILE)).enumerate() {
        let expected = sieve_tile(data, incoming, anchors, true);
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
    if explicit.is_software() {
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
        scan(&engine, &path, &bytes[..len]);
        sieve(&engine, &bytes[..len], true, &[b"XYZ".to_vec()]);
    }
    for n in [0, 1, 31, 32, 63, 64, TILE - 1, TILE] {
        scan(&engine, &path, &bytes[..n]);
        sieve(&engine, &bytes[..n], false, &[]);
    }
    sieve(&engine, &bytes[..6 * TILE], false, &[]);
    let mut slashes = vec![b'\\'; 7 * TILE + 1];
    slashes[0] = b'{';
    // All-slash groups preserve a preceding odd carry through three batches.
    slashes[7 * TILE] = b'"';
    let stats = scan(&engine, &path, &slashes);
    assert_eq!(stats.clean_quotes, 0);
    assert!(!stats.unclosed_string_at_eof);
    sieve(&engine, &slashes[..7 * TILE], true, &[b"absent".to_vec()]);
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
    sieve(&engine, &bytes, false, &anchors);
    let tiles = engine.sieve(&bytes, false, &anchors).unwrap();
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
fn seeded_1024_scan_and_sieve_device_differentials() {
    let Some(engine) = device() else { return };
    let dir = tempdir().unwrap();
    let path = dir.path().join("fuzz");
    let mut rng = Gen(0x5052_4953_4d5f_5035);
    for case in 0..1024 {
        let full = (1 + case % 6) * TILE;
        let length = full + rng.next() as usize % TILE;
        let mut bytes: Vec<_> = (0..length).map(|_| rng.byte()).collect();
        // Include clean miss tiles as well as arbitrary (including non-UTF8)
        // streams and long generated/propagated escape runs.
        if case % 4 == 0 {
            bytes[..TILE].fill(b'x');
        }
        if case % 3 == 0 && full > 2 * TILE {
            let start = TILE - 1;
            let end = (2 * TILE + 65).min(full - 1);
            bytes[start..end].fill(b'\\');
            bytes[end] = b'"';
        }
        scan(&engine, &path, &bytes);
        sieve(
            &engine,
            &bytes,
            case % 2 == 0,
            &[b"needle".to_vec(), b"\"x\"".to_vec()],
        );
    }
}
