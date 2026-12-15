// One group covers 256 logical 64-byte lanes (16 KiB). Pairing adjacent
// lanes lets Vulkan adapters with a 128-invocation group limit run this code.
// Packed input words use the least significant byte for the lowest address.
@group(0) @binding(0) var<storage, read> input_words: array<u32>;
@group(0) @binding(1) var<storage, read_write> output_words: array<u32>;
@group(0) @binding(2) var<storage, read> params: array<u32>;

var<workgroup> carry_tree: array<array<u32,128>,2>;
var<workgroup> quote_tree: array<array<u32,128>,2>;
var<workgroup> counts: array<vec4<u32>,128>;
var<workgroup> quotes: array<u32,128>;
var<workgroup> anchors_seen: array<u32,128>;
var<workgroup> last_flags: u32;

struct Masks {
    bs: vec2<u32>,
    quote: vec2<u32>,
    nl: vec2<u32>,
    structural: vec2<u32>,
}

fn input_byte(pos:u32) -> u32 {
    return (input_words[pos >> 2u] >> (8u * (pos & 3u))) & 255u;
}

fn zero_bytes(x:u32) -> u32 {
    let low = 0x7f7f7f7fu;
    return ~(((x & low) + low) | x | low);
}

fn packed4(high:u32) -> u32 {
    return ((high >> 7u) * 0x01020408u) >> 24u;
}

fn classify(first_word:u32) -> Masks {
    var masks: Masks;
    for (var half=0u; half<2u; half++) {
        var v=vec4<u32>(0u);
        for (var i=0u; i<8u; i++) {
            let x=input_words[first_word + half*8u+i];
            let lower=x|0x20202020u;
            let structural=zero_bytes(lower^0x7b7b7b7bu) | zero_bytes(lower^0x7d7d7d7du) |
                           zero_bytes(x^0x3a3a3a3au) | zero_bytes(x^0x2c2c2c2cu);
            let bits=vec4<u32>(packed4(zero_bytes(x^0x5c5c5c5cu)),
                               packed4(zero_bytes(x^0x22222222u)),
                               packed4(zero_bytes(x^0x0a0a0a0au)),packed4(structural));
            v |= bits << vec4<u32>(4u*i);
        }
        masks.bs[half]=v.x;
        masks.quote[half]=v.y;
        masks.nl[half]=v.z;
        masks.structural[half]=v.w;
    }
    return masks;
}

// x: escaped bits at positions 0..31, y: incoming escape for bit 32.
fn resolve_escapes_32(bs:u32, incoming:u32) -> vec2<u32> {
    let p=bs & ~incoming;
    let starts=p & ~(p<<1u);
    let even=0x55555555u;
    let sum_even=p+(starts&even);
    let sum_odd=p+(starts & ~even);
    return vec2<u32>(((sum_even^p)& ~even)|((sum_odd^p)&even)|incoming,
                     u32(sum_odd<p));
}

fn transfer(bs:vec2<u32>) -> u32 {
    // A full high half contributes an even 32 backslashes, so only the
    // preceding half decides suffix parity. A full lane propagates its input.
    let suffix=select(bs.y,bs.x,bs.y==0xffffffffu);
    let gen=countLeadingZeros(~suffix)&1u;
    let prop=u32(all(bs==vec2<u32>(0xffffffffu)));
    return gen | (prop<<1u);
}

// Packed generate/propagate. Composition applies left before right.
fn compose(left:u32,right:u32) -> u32 {
    return (right&1u) | ((right>>1u)&left&1u) | (right&left&2u);
}
fn apply_carry(pair:u32,incoming:u32) -> u32 {
    return (pair&1u) | ((pair>>1u)&incoming);
}

fn prefix32(bits:u32) -> u32 {
    var x=bits;
    x ^= x<<1u;
    x ^= x<<2u;
    x ^= x<<4u;
    x ^= x<<8u;
    return x^(x<<16u);
}

fn clean_quotes(m:Masks, incoming:u32) -> vec2<u32> {
    let lo=resolve_escapes_32(m.bs.x,incoming);
    let hi=resolve_escapes_32(m.bs.y,lo.y);
    return m.quote & ~vec2<u32>(lo.x,hi.x);
}

fn prefix64(q:vec2<u32>) -> vec2<u32> {
    let lo=prefix32(q.x);
    // Odd low-half parity flips *all* bits of the high half.
    return vec2<u32>(lo,prefix32(q.y)^(0u-(lo>>31u)));
}

fn bit_count(x:vec2<u32>) -> u32 {
    let n=countOneBits(x);
    return n.x+n.y;
}

// Four length fields and four little-endian 16-byte anchors follow the
// incoming parity and anchor count. Confirm a match even across lane edges.
fn anchor_byte(index:u32, position:u32) -> u32 {
    return (params[6u+index*4u+(position>>2u)]>>(8u*(position&3u)))&255u;
}

fn find_anchors(first_word:u32, tile_start:u32, slashes:bool) -> u32 {
    let n=params[1];
    if (slashes) { return (1u<<n)-1u; }
    var seen=0u;
    for (var i=0u; i<n; i++) {
        let len=params[2u+i];
        if (len==0u) {
            seen |= 1u<<i;
            continue;
        }
        let pivot=u32(len>1u && anchor_byte(i,0u)==34u);
        let repeated=anchor_byte(i,pivot)*0x01010101u;
        var found=false;
        for (var w=first_word; w<first_word+32u && !found; w++) {
            let word=input_words[w];
            var starts=zero_bytes(word^repeated);
            if (pivot!=0u) {
                // Confirm the preceding quote in-register, except at byte
                // zero where the predecessor belongs to the previous word.
                starts &= (zero_bytes(word^0x22222222u)<<8u)|0x80u;
            }
            while (starts!=0u && !found) {
                let pos=w*4u+(firstTrailingBit(starts)>>3u);
                starts &= starts-1u;
                if (pos<tile_start+pivot) { continue; }
                let start=pos-pivot;
                if (start+len>tile_start+16384u) { continue; }
                found=true;
                for (var j=0u; j<len; j++) {
                    if (input_byte(start+j)!=anchor_byte(i,j)) {
                        found=false;
                        break;
                    }
                }
            }
        }
        seen |= u32(found)<<i;
    }
    return seen;
}

fn run_tile(tid:u32, tile:u32, sieve:bool) {
    let tile_start=tile*16384u;
    // Ring upload supplies one incoming bit per tile from a bounded host
    // suffix scan. The GPU independently computes each outgoing carry.
    // No group rereads a preceding tile, even on an all-backslash batch.
    let tile_in=params[22u+tile];
    let first_word=tile*4096u+tid*32u;
    let a=classify(first_word);
    let b=classify(first_word+16u);
    let a_transfer=transfer(a.bs);
    carry_tree[0][tid]=compose(a_transfer,transfer(b.bs));
    workgroupBarrier();

    var bank=0u;
    for (var step=1u;step<128u;step*=2u) {
        var left=2u;
        if (tid>=step) { left=carry_tree[bank][tid-step]; }
        carry_tree[bank^1u][tid]=compose(left,carry_tree[bank][tid]);
        workgroupBarrier();
        bank^=1u;
    }
    var prior=2u;
    if (tid>0u) { prior=carry_tree[bank][tid-1u]; }
    let carry_a=apply_carry(prior,tile_in);
    let qa=clean_quotes(a,carry_a);
    let qb=clean_quotes(b,apply_carry(a_transfer,carry_a));
    let pa=prefix64(qa);
    let pb=prefix64(qb);
    quote_tree[0][tid]=(pa.y^pb.y)>>31u;
    workgroupBarrier();

    bank=0u;
    for (var step=1u;step<128u;step*=2u) {
        var left=0u;
        if (tid>=step) { left=quote_tree[bank][tid-step]; }
        quote_tree[bank^1u][tid]=left^quote_tree[bank][tid];
        workgroupBarrier();
        bank^=1u;
    }
    var before=0u;
    if (tid>0u) { before=quote_tree[bank][tid-1u]; }
    let string_a=pa^vec2<u32>(0u-before);
    let string_b=pb^vec2<u32>(0u-(before^(pa.y>>31u)));
    let nl_a=a.nl & ~string_a;
    let nl_b=b.nl & ~string_b;

    if (sieve) {
        let out=tile*1025u+tid*4u;
        output_words[out]=a.nl.x;
        output_words[out+1u]=a.nl.y;
        output_words[out+2u]=b.nl.x;
        output_words[out+3u]=b.nl.y;
        output_words[out+512u]=nl_a.x;
        output_words[out+513u]=nl_a.y;
        output_words[out+514u]=nl_b.x;
        output_words[out+515u]=nl_b.y;
        anchors_seen[tid]=find_anchors(first_word,tile_start,any((a.bs|b.bs)!=vec2<u32>(0u)));
    } else {
        let closed=bit_count(a.structural & ~string_a)+bit_count(b.structural & ~string_b);
        let opened=bit_count(a.structural & string_a)+bit_count(b.structural & string_b);
        let effective=bit_count(nl_a)+bit_count(nl_b);
        counts[tid]=vec4<u32>(closed,opened,effective,
                              bit_count(a.nl)+bit_count(b.nl)-effective);
        quotes[tid]=bit_count(qa)+bit_count(qb);
        if (tid==127u) {
            last_flags=(nl_b.y>>31u) | (((b.nl.y&string_b.y)>>31u)<<1u);
        }
    }
    workgroupBarrier();
    for (var step=64u; step>0u; step/=2u) {
        if (tid<step) {
            if (sieve) {
                anchors_seen[tid] |= anchors_seen[tid+step];
            } else {
                counts[tid]+=counts[tid+step];
                quotes[tid]+=quotes[tid+step];
            }
        }
        workgroupBarrier();
    }
    if (tid==0u) {
        let outgoing=apply_carry(carry_tree[bank][127],tile_in);
        if (sieve) {
            let candidate=u32(anchors_seen[0]==(1u<<params[1])-1u);
            output_words[tile*1025u+1024u]=quote_tree[bank][127] | (candidate<<1u) |
                                          (outgoing<<2u) | (tile_in<<3u);
        } else {
            let out=tile*8u;
            output_words[out]=16384u;
            output_words[out+1u]=quotes[0];
            output_words[out+2u]=counts[0].x;
            output_words[out+3u]=counts[0].y;
            output_words[out+4u]=counts[0].z;
            output_words[out+5u]=counts[0].w;
            output_words[out+6u]=last_flags|(outgoing<<2u);
            output_words[out+7u]=tile_in;
        }
    }
}

@compute @workgroup_size(128)
fn scan_tiles(@builtin(workgroup_id) group:vec3<u32>, @builtin(local_invocation_index) tid:u32) {
    run_tile(tid,group.x,false);
}

@compute @workgroup_size(128)
fn sieve_tiles_kernel(@builtin(workgroup_id) group:vec3<u32>, @builtin(local_invocation_index) tid:u32) {
    run_tile(tid,group.x,true);
}
