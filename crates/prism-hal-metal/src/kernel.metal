#include <metal_stdlib>
using namespace metal;

// Each group consumes exactly 256 * 64 bytes and emits one cache line.
// On Apple platforms the low-order byte of each loaded ulong is byte zero.
struct alignas(64) GpuTileSummary {
    ulong bytes_len;
    ulong clean_quotes;
    ulong structural_when_closed;
    ulong structural_when_open;
    ulong newlines_when_closed;
    ulong newlines_when_open;
    ulong flags;
    ulong _reserved; // bit 0: supplied incoming escape parity
};
static_assert(sizeof(GpuTileSummary) == 64, "Rust/MSL tile summary size mismatch");
static_assert(alignof(GpuTileSummary) == 64, "Rust/MSL tile summary alignment mismatch");

struct Masks {
    ulong bs, quote, nl, structural;
};

// Exact zero-byte high bits, without borrow propagation across byte lanes.
inline ulong zero_bytes(ulong x) {
    const ulong low = 0x7f7f7f7f7f7f7f7ful;
    return ~(((x & low) + low) | x | low);
}

// Pack the high bits of eight adjacent bytes into their original order.
inline ulong pack_eight(ulong high) {
    return ((high >> 7) * 0x0102040810204080ul) >> 56;
}

inline Masks classify(device const ulong *words) {
    const ulong ones = 0x0101010101010101ul;
    Masks m = {};
    #pragma unroll
    for (uint i = 0; i < 8; ++i) {
        ulong x = words[i];
        ulong lower = x | (ones * 0x20);
        ulong structure = zero_bytes(lower ^ (ones * '{'))
                        | zero_bytes(lower ^ (ones * '}'))
                        | zero_bytes(x ^ (ones * ':'))
                        | zero_bytes(x ^ (ones * ','));
        uint shift = i * 8;
        m.bs |= pack_eight(zero_bytes(x ^ (ones * '\\'))) << shift;
        m.quote |= pack_eight(zero_bytes(x ^ (ones * '"'))) << shift;
        m.nl |= pack_eight(zero_bytes(x ^ (ones * '\n'))) << shift;
        m.structural |= pack_eight(structure) << shift;
    }
    return m;
}

struct Escapes {
    ulong mask;
    uint outgoing;
};

inline Escapes resolve_escapes(ulong bs, uint incoming) {
    const ulong even = 0x5555555555555555ul;
    const ulong odd = ~even;
    ulong p = bs & ~ulong(incoming);
    ulong starts = p & ~(p << 1);
    ulong a = p + (starts & even);
    ulong b = p + (starts & odd);
    return {((a ^ p) & odd) | ((b ^ p) & even) | ulong(incoming), uint(b < p)};
}

inline ulong prefix_xor(ulong q) {
    q ^= q << 1;
    q ^= q << 2;
    q ^= q << 4;
    q ^= q << 8;
    q ^= q << 16;
    return q ^ (q << 32);
}

// Storage is sized by the host from this pipeline's threadExecutionWidth.
struct GroupScratch {
    uint carry;
    uint quotes;
    uint hits;
    uint padding;
    uint4 counts;
};
static_assert(sizeof(GroupScratch) == 32, "Rust/MSL subgroup scratch size mismatch");

struct LexicalWord {
    Masks masks;
    ulong in_string;
    uint outgoing;
};

// A pair represents the function (incoming -> gen | (prop & incoming)).
// Within a SIMD group shuffle the associative prefix entirely in registers.
inline uint inclusive_carry(uint pair, uint lane, uint width) {
    for (uint step = 1; step < width; step <<= 1) {
        uint left = simd_shuffle_up(pair, ushort(step));
        if (lane >= step) {
            pair = (pair & 1u) | ((pair >> 1) & left & 1u) | (pair & left & 2u);
        }
    }
    return pair;
}

inline uint carry_before(uint pair, uint tile_in, uint sid, uint lane, uint width,
                         threadgroup GroupScratch *scratch) {
    uint end = inclusive_carry(pair, lane, width);
    uint previous = simd_shuffle_up(end, 1);
    if (lane + 1 == width) scratch[sid].carry = end;
    threadgroup_barrier(mem_flags::mem_threadgroup);

    // The last non-propagating subgroup fixes the carry. Encode its index
    // above the value bit so a single SIMD max selects the rightmost reset.
    uint reset = 0;
    for (uint i = lane; i < sid; i += width) {
        uint group_pair = scratch[i].carry;
        if (!(group_pair & 2u)) reset = ((i + 1) << 1) | group_pair;
    }
    reset = simd_max(reset);
    uint group_in = reset ? (reset & 1u) : tile_in;
    uint prior = lane ? previous : 2u;
    return (prior & 1u) | ((prior >> 1) & group_in);
}

// One workgroup handles 256 tiles. One lane inspects only its own tile's
// trailing backslash run; no lane revisits any earlier tile's bytes.
// entries[tiles..] holds the host's one carry byte per four-MiB stripe.
kernel void prepare_entries(device const ulong *input [[buffer(0)]],
                            device uchar *entries [[buffer(2)]],
                            constant uint &tiles [[buffer(3)]],
                            threadgroup GroupScratch *scratch [[threadgroup(0)]],
                            uint lane [[thread_index_in_simdgroup]],
                            uint sid [[simdgroup_index_in_threadgroup]],
                            uint width [[threads_per_simdgroup]],
                            uint3 group [[threadgroup_position_in_grid]]) {
    uint tile = group.x * 256 + sid * width + lane;
    uint pair = 2u;
    if (tile < tiles) {
        device const ulong *start = input + ulong(tile) * 2048;
        for (uint i = 2048; i != 0; --i) {
            ulong diff = start[i - 1] ^ 0x5c5c5c5c5c5c5c5cul;
            if (diff) {
                pair = (uint(clz(diff)) >> 3) & 1u;
                break;
            }
        }
    }
    uint incoming = carry_before(pair, entries[ulong(tiles) + group.x], sid, lane, width, scratch);
    if (tile < tiles) entries[tile] = uchar(incoming);
}

inline LexicalWord lexical_word(device const uchar *tile, uint tile_in, uint sid,
                                uint lane, uint width, threadgroup GroupScratch *scratch) {
    uint tid = sid * width + lane;
    Masks m = classify(reinterpret_cast<device const ulong *>(tile) + tid * 8);
    // A full 64-byte slash word propagates the incoming carry unchanged.
    // Otherwise the last run's parity is independent of incoming.
    uint pair = m.bs == ~0ul ? 2u : (uint(clz(~m.bs)) & 1u);
    uint incoming = carry_before(pair, tile_in, sid, lane, width, scratch);
    Escapes escapes = resolve_escapes(m.bs, incoming);
    ulong clean = m.quote & ~escapes.mask;
    uint quotes = uint(popcount(clean));
    uint prefix = simd_prefix_inclusive_sum(quotes);
    if (lane + 1 == width) scratch[sid].quotes = prefix;
    threadgroup_barrier(mem_flags::mem_threadgroup);

    uint earlier = 0;
    for (uint i = lane; i < sid; i += width) earlier += scratch[i].quotes;
    uint before = prefix - quotes + simd_sum(earlier);
    ulong in_string = prefix_xor(clean) ^ (0ul - ulong(before & 1u));
    return {m, in_string, escapes.outgoing};
}

kernel void scan_tiles(device const uchar *input [[buffer(0)]],
                       device GpuTileSummary *out [[buffer(1)]],
                       device const uchar *entries [[buffer(2)]],
                       threadgroup GroupScratch *scratch [[threadgroup(0)]],
                       uint lane [[thread_index_in_simdgroup]],
                       uint sid [[simdgroup_index_in_threadgroup]],
                       uint width [[threads_per_simdgroup]],
                       uint group_count [[simdgroups_per_threadgroup]],
                       uint3 group [[threadgroup_position_in_grid]]) {
    const ulong offset = ulong(group.x) * 16384ul;
    uint tile_in = entries[group.x];
    LexicalWord w = lexical_word(input + offset, tile_in, sid, lane, width, scratch);
    ulong closed_nl = w.masks.nl & ~w.in_string;
    ulong open_nl = w.masks.nl & w.in_string;
    uint4 counts = simd_sum(uint4(popcount(w.masks.structural & ~w.in_string),
                                  popcount(w.masks.structural & w.in_string),
                                  popcount(closed_nl), popcount(open_nl)));
    if (lane == 0) scratch[sid].counts = counts;
    threadgroup_barrier(mem_flags::mem_threadgroup);

    if (sid + 1 == group_count) {
        uint4 local_counts = 0;
        uint local_quotes = 0;
        for (uint i = lane; i < group_count; i += width) {
            local_counts += scratch[i].counts;
            local_quotes += scratch[i].quotes;
        }
        uint4 total = simd_sum(local_counts);
        uint quotes = simd_sum(local_quotes);
        if (lane + 1 == width) {
            uint flags = uint(closed_nl >> 63) | (uint(open_nl >> 63) << 1) | (w.outgoing << 2);
            out[group.x] = {16384ul, quotes, total.x, total.y, total.z, total.w, flags, tile_in};
        }
    }
}

struct SieveArgs {
    uint count;
    uint lengths[4];
    uchar bytes[4][16];
};
struct GpuSieveTile {
    ulong newlines[256];
    ulong outside[256];
    ulong flags;
};
static_assert(sizeof(SieveArgs) == 84 && sizeof(GpuSieveTile) == 4104, "sieve ABI mismatch");

kernel void sieve_tiles_kernel(device const uchar *input [[buffer(0)]],
                               device GpuSieveTile *out [[buffer(1)]],
                               device const uchar *entries [[buffer(2)]],
                               constant SieveArgs &args [[buffer(3)]],
                               threadgroup GroupScratch *scratch [[threadgroup(0)]],
                               uint lane [[thread_index_in_simdgroup]],
                               uint sid [[simdgroup_index_in_threadgroup]],
                               uint width [[threads_per_simdgroup]],
                               uint group_count [[simdgroups_per_threadgroup]],
                               uint3 group [[threadgroup_position_in_grid]]) {
    const ulong offset = ulong(group.x) * 16384ul;
    uint tid = sid * width + lane;
    uint tile_in = entries[group.x];
    LexicalWord w = lexical_word(input + offset, tile_in, sid, lane, width, scratch);
    out[group.x].newlines[tid] = w.masks.nl;
    out[group.x].outside[tid] = w.masks.nl & ~w.in_string;
    device const uchar *tile = input + offset;
    device const ulong *words = reinterpret_cast<device const ulong *>(tile) + tid * 8;
    // Each lane probes 64 start positions in parallel with an exact 8-byte
    // SIMD-within-a-register equality. Confirm only surviving positions.
    uint hits = w.masks.bs != 0 ? 16u : 0u;
    // One backslash in any lane retains the tile, even if an anchor was
    // spelled as a JSON escape. That lane can skip all literal comparisons.
    for (uint a = 0; a < args.count && !(hits & 16u); ++a) {
        uint len = args.lengths[a];
        uint pivot = uint(len > 1 && args.bytes[a][0] == '"');
        ulong splat = 0x0101010101010101ul * ulong(args.bytes[a][pivot]);
        // Keep the first byte for a quote in the previous 64-byte lane.
        ulong eligible = pivot ? ((w.masks.quote << 1) | 1ul) : ~0ul;
        bool matched = len == 0;
        for (uint i = 0; i < 8 && !matched; ++i) {
            ulong candidates = pack_eight(zero_bytes(words[i] ^ splat)) & (eligible >> (i * 8));
            while (candidates && !matched) {
                uint pos = tid * 64 + i * 8 + uint(ctz(candidates));
                candidates &= candidates - 1;
                if (pos < pivot || pos - pivot + len > 16384u) continue;
                matched = true;
                for (uint j = 0; j < len; ++j) {
                    if (tile[pos - pivot + j] != args.bytes[a][j]) { matched = false; break; }
                }
            }
        }
        hits |= uint(matched) << a;
    }
    uint group_hits = simd_or(hits);
    if (lane == 0) scratch[sid].hits = group_hits;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (sid + 1 == group_count) {
        uint partial = 0;
        for (uint i = lane; i < group_count; i += width) partial |= scratch[i].hits;
        uint found = simd_or(partial);
        if (lane + 1 == width) {
            uint required = (1u << args.count) - 1u;
            uint candidate = uint((found & 16u) || ((found & required) == required));
            out[group.x].flags = (w.in_string >> 63) | (ulong(candidate) << 1)
                               | (ulong(w.outgoing) << 2) | (ulong(tile_in) << 3);
        }
    }
}
