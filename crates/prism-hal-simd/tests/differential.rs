use prism_core::{detect_page_size, ChunkKernel, ChunkPlan, MmapFile, PlanExecutor, ScanStats};
use prism_hal_simd::bitmath::{prefix_xor_64_portable, resolve_escapes_64};
use prism_hal_simd::SimdEngine;
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use proptest::prelude::*;
use std::io::Write;
use std::sync::OnceLock;
use tempfile::NamedTempFile;

fn check_escapes(slashes: u64) {
    for incoming in [false, true] {
        let mut expected = 0u64;
        let mut carry = incoming;
        for i in 0..64 {
            expected |= u64::from(carry) << i;
            carry = !carry && (slashes >> i) & 1 != 0;
        }
        assert_eq!(
            resolve_escapes_64(slashes, incoming),
            (expected, carry),
            "slashes={slashes:#018x}, incoming={incoming}"
        );
    }
}

#[test]
fn escapes_match_bit_reference_for_both_carries() {
    for mask in [
        0,
        u64::MAX,
        u64::MAX - 1,
        1,
        1 << 63,
        0x5555_5555_5555_5555,
        0xaaaa_aaaa_aaaa_aaaa,
        0b0011_1011_0111_0101,
    ] {
        check_escapes(mask);
    }
    // Every single run, including runs touching bit 0 and/or bit 63.
    for start in 0..64 {
        for end in start..64 {
            check_escapes((u64::MAX << start) & (u64::MAX >> (63 - end)));
        }
    }
    // Every short multi-run configuration, including across SIMD lane joins.
    for bits in 0..=0xfffu64 {
        for offset in [0, 10, 26, 42, 52] {
            check_escapes(bits << offset);
        }
    }
}

#[test]
fn ten_thousand_hardware_prefix_products_equal_portable() {
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    let available = std::arch::is_aarch64_feature_detected!("neon")
        && std::arch::is_aarch64_feature_detected!("aes");
    #[cfg(target_arch = "x86_64")]
    let available = std::arch::is_x86_feature_detected!("avx2")
        && std::arch::is_x86_feature_detected!("pclmulqdq");
    #[cfg(not(any(
        all(target_arch = "aarch64", target_endian = "little"),
        target_arch = "x86_64"
    )))]
    let available = false;

    let native = SimdEngine::detect();
    assert_eq!(native.hardware_prefix_xor(0).is_some(), available);
    if available {
        let mut x = 0xc94f_e483_127f_5052u64;
        for _ in 0..10_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            assert_eq!(
                native.hardware_prefix_xor(x),
                Some(prefix_xor_64_portable(x))
            );
        }
    }
}

fn compare_raw(bytes: &[u8], engines: &[SimdEngine]) {
    for incoming in [false, true] {
        let reference = ScalarEngine.scan_slice(bytes, incoming);
        for engine in engines {
            assert_eq!(
                engine.scan_slice(bytes, incoming),
                reference,
                "backend={} len={} incoming={incoming}",
                engine.name(),
                bytes.len()
            );
        }
    }
}

#[test]
fn each_lane_and_partial_length_matches_all_nine_raw_fields() {
    let engines = [SimdEngine::detect(), SimdEngine::portable()];
    // Make each bit independently observable around quotes, punctuation and
    // LF. A signed low movemask with bit 31 set must leave lanes 32..64 clear.
    for lane in 0..64 {
        for &byte in b"\\\"\n{}[]:,x\x80\xff" {
            let mut block = [b'x'; 128];
            block[lane..lane + 4].copy_from_slice(&[byte, b'"', b'{', b'\n']);
            compare_raw(&block, &engines);
        }
    }
    // Shift the slice start off typical SIMD alignment. The last-byte and
    // outgoing-carry fields are checked at every possible final bit.
    let mut storage = [b'a'; 261];
    for &(start, pattern) in &[
        (62, &b"\\\\\"\n"[..]),
        (63, &b"\\\"\n{"[..]),
        (64, &b"\"\n\\\\\\"[..]),
        (65, &b"\n\\\"}"[..]),
        (127, &b"\\\\\\\"\n"[..]),
        (128, &b"\\\n\"["[..]),
    ] {
        let bytes = &mut storage[1..];
        bytes.fill(b'a');
        bytes[..8].copy_from_slice(b"\\\\\"{]\n:}");
        bytes[start..start + pattern.len()].copy_from_slice(pattern);
        for len in 0..=260 {
            compare_raw(&bytes[..len], &engines);
        }
    }
    for len in 0..=260 {
        compare_raw(&[b'\\'; 260][..len], &engines);
    }
}

fn map_corpus(buf: &[u8]) -> (tempfile::TempPath, MmapFile) {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(buf).unwrap();
    let path = file.into_temp_path();
    let mmap = MmapFile::open(&path).unwrap();
    (path, mmap)
}

#[test]
fn parallel_reduction_rejects_corrupt_tail_carry_at_real_page_boundary() {
    let page = detect_page_size().unwrap();
    let mut bytes = vec![b'x'; page * 4 + 3];
    bytes[page * 4 - 1..].copy_from_slice(b"\\\"\n}");
    let (_path, mmap) = map_corpus(&bytes);
    let mut plan = ChunkPlan::build(mmap.as_slice(), page, page).unwrap();
    let engine = SimdEngine::detect();
    let executor = PlanExecutor::new(4);
    assert!(executor
        .execute(&engine, &mmap, &plan)
        .unwrap()
        .semantically_eq(&scan_contiguous_oracle(&bytes)));

    let tail = plan.tail_residue.as_mut().unwrap();
    assert!(tail.incoming_escape);
    tail.incoming_escape = false;
    assert!(executor.execute(&engine, &mmap, &plan).is_err());
    assert!(PlanExecutor::new(1).execute(&engine, &mmap, &plan).is_err());
}

// Proptest shrinks both the token stream and the chunk geometry. Opaque bytes
// use an independent operand, so all 256 values remain possible.
fn expand_tokens(tokens: &[(u8, u8)], len: usize) -> Vec<u8> {
    let mut motif = Vec::new();
    for &(op, arg) in tokens {
        match op % 16 {
            0..=2 => motif.resize(motif.len() + 1 + usize::from(arg % 72), b'\\'),
            3..=4 => motif.push(b'"'),
            5 => motif.push(b'\n'),
            6..=8 => motif.push(b"{}[]:,"[usize::from(arg % 6)]),
            9 => motif.extend_from_slice("中🦀".as_bytes()),
            _ => motif.push(arg),
        }
    }
    motif.iter().copied().cycle().take(len).collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: if cfg!(debug_assertions) { 2_000 } else { 10_000 },
        ..ProptestConfig::default()
    })]

    #[test]
    fn chunked_engines_match_contiguous_oracle_at_one_and_four_threads(
        tokens in prop::collection::vec((any::<u8>(), any::<u8>()), 1..=96),
        page_selector in 0u8..32, pages_per_chunk in 1usize..=3,
        full_chunks in 2usize..=5, tail_selector in any::<u16>(), slash_run in 0usize..=65,
    ) {
        // Smaller legal plan pages make multiple physical chunks routine. The
        // largest selector exercises the host OS page on the same mmap path.
        let os_page = detect_page_size().unwrap();
        let page = if page_selector == 31 { os_page } else { (64usize << (page_selector % 4)).min(os_page) };
        let chunk = page * pages_per_chunk;
        let len = chunk * full_chunks + usize::from(tail_selector) % page;
        let mut buf = expand_tokens(&tokens, len);
        // Keep unmodified random streams, and frequently force escape runs
        // to end exactly before byte 0 of the next physical chunk.
        if slash_run > 0 {
            for boundary in (chunk..len).step_by(chunk) {
                let start = boundary.saturating_sub(slash_run);
                buf[start..boundary].fill(b'\\');
                buf[boundary] = b'"';
            }
        }
        let (_path, mmap) = map_corpus(&buf);
        let plan = ChunkPlan::build(mmap.as_slice(), page, chunk).unwrap();
        let expected = ScanStats {
            chunks_processed: plan.chunks.len(),
            tail_residue_bytes: len % page,
            ..scan_contiguous_oracle(&buf)
        };

        static FOUR: OnceLock<PlanExecutor> = OnceLock::new();
        let four = FOUR.get_or_init(|| PlanExecutor::new(4));
        let one = PlanExecutor::new(1);
        let native = SimdEngine::detect();
        let portable = SimdEngine::portable();
        for (threads, executor) in [(1, &one), (4, four)] {
            prop_assert_eq!(executor.thread_count(&plan).unwrap(), threads);
            for kernel in [&ScalarEngine as &dyn ChunkKernel, &native, &portable] {
                let actual = executor.execute(kernel, &mmap, &plan).unwrap();
                prop_assert_eq!(actual, expected, "threads={} backend={}", threads, kernel.name());
            }
        }
    }
}
