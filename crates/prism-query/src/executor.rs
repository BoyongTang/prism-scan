//! Windowed query execution. Bitmap jobs retain slice references, and the
//! ordered writer discards a window's matches before processing the next one.
use crate::ast::{AggSpec, Query};
use crate::{json_eval::evaluate, planner::anchors};
use prism_core::{seam::take_record, MmapFile, PrismError};
use prism_hal_metal::{MetalEngine, TILE_BYTES};
use prism_hal_simd::sieve::{sieve_tile, SieveTile};
use prism_hal_vulkan::VulkanEngine;
use rayon::prelude::*;
use rayon::ThreadPool;
use std::io::{self, Read, Write};
use std::ops::Range;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::time::{Duration, Instant};

pub const WINDOW_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum QueryBackend<'a> {
    Scalar,
    Simd,
    Metal(&'a MetalEngine),
    Vulkan(&'a VulkanEngine),
}

#[derive(Debug, Default, Clone, Copy)]
pub struct QueryProfile {
    pub input_records: u64,
    pub input_bytes: u64,
    pub sieve: Duration,
    pub eval_reduce: Duration,
    pub write: Duration,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct QueryStats {
    pub profile: Option<QueryProfile>,
    pub matched_records: u64,
    pub numeric_count: u64,
    pub sum: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl QueryStats {
    pub fn mean(&self) -> Option<f64> {
        (self.numeric_count != 0).then(|| self.sum / self.numeric_count as f64)
    }

    fn add(&mut self, number: Option<f64>) {
        self.matched_records += 1;
        if let Some(n) = number {
            self.numeric_count += 1;
            self.sum += n;
            self.min = Some(self.min.map_or(n, |m| m.min(n)));
            self.max = Some(self.max.map_or(n, |m| m.max(n)));
        }
    }

    fn merge(&mut self, other: Self) {
        self.matched_records += other.matched_records;
        self.numeric_count += other.numeric_count;
        self.sum += other.sum;
        if let (Some(lo), Some(hi)) = (other.min, other.max) {
            self.min = Some(self.min.map_or(lo, |m| m.min(lo)));
            self.max = Some(self.max.map_or(hi, |m| m.max(hi)));
        }
    }

    fn write_aggregate(&self, query: &Query, out: &mut impl Write) -> io::Result<()> {
        let number = |n: Option<f64>| {
            n.filter(|v| v.is_finite())
                .map_or_else(|| "null".into(), |v| v.to_string())
        };
        match &query.agg {
            None => Ok(()),
            Some(AggSpec::Count) => writeln!(out, "{}", self.matched_records),
            Some(AggSpec::Stats(_)) => writeln!(out, "{{\"matched_records\":{},\"numeric_count\":{},\"sum\":{},\"min\":{},\"max\":{},\"mean\":{}}}",
                self.matched_records,self.numeric_count,number(Some(self.sum)),number(self.min),number(self.max),number(self.mean())),
        }
    }
}

type Filled = io::Result<(Vec<u8>, usize)>;

struct ReaderQueue {
    recycle: Receiver<Vec<u8>>,
    ready: SyncSender<Filled>,
}

struct ConsumerQueue {
    release: SyncSender<Vec<u8>>,
    filled: Receiver<Filled>,
}

fn double_buffers() -> (ReaderQueue, ConsumerQueue) {
    let (release, recycle) = sync_channel(2);
    let (ready, filled) = sync_channel(1);
    for _ in 0..2 {
        release
            .send(vec![0; WINDOW_BYTES])
            .expect("live reader channel");
    }
    (
        ReaderQueue { recycle, ready },
        ConsumerQueue { release, filled },
    )
}

impl ReaderQueue {
    fn fill(self, mut input: impl Read) {
        while let Ok(mut buf) = self.recycle.recv() {
            let mut len = 0;
            while len < buf.len() {
                match input.read(&mut buf[len..]) {
                    Ok(0) => break,
                    Ok(n) => len += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        let _ = self.ready.send(Err(e));
                        return;
                    }
                }
            }
            if len == 0 || self.ready.send(Ok((buf, len))).is_err() || len < WINDOW_BYTES {
                break;
            }
        }
    }
}

impl ConsumerQueue {
    fn drain(
        self,
        mut consume: impl FnMut(&[u8]) -> Result<(), PrismError>,
    ) -> Result<(), PrismError> {
        for result in self.filled {
            let (buf, len) = result?;
            consume(&buf[..len])?;
            let _ = self.release.send(buf);
        }
        Ok(())
    }
}

/// Fill two reusable buffers. Returning a buffer signals that all row references
/// into it have been consumed. A borrowed reader is joined before returning.
pub fn stream_windows(
    input: impl Read + Send,
    consume: impl FnMut(&[u8]) -> Result<(), PrismError>,
) -> Result<(), PrismError> {
    let (reader, consumer) = double_buffers();
    std::thread::scope(|scope| {
        scope.spawn(move || reader.fill(input));
        consumer.drain(consume)
    })
}

/// The CLI owns stdin for the rest of its lifetime. A downstream pipe can
/// close while the reader is blocked in an OS read waiting for more input.
/// Drop both queues on error and let the CLI exit without waiting for that read.
fn stdin_windows(consume: impl FnMut(&[u8]) -> Result<(), PrismError>) -> Result<(), PrismError> {
    let (reader, consumer) = double_buffers();
    let handle = std::thread::Builder::new()
        .name("prism-stdin".into())
        .spawn(move || reader.fill(io::stdin()))?;
    consumer.drain(consume)?;
    handle
        .join()
        .map_err(|_| PrismError::Invariant("stdin reader panicked"))
}

/// Bounded reverse walks keep a long run of backslashes linear even when it
/// spans the entire window. Each boundary bit is independent scan input.
pub fn escape_inputs(bytes: &[u8], tile_size: usize, mut escaped: bool) -> Vec<bool> {
    bytes
        .chunks(tile_size)
        .map(|tile| {
            let incoming = escaped;
            let count = tile.iter().rev().take_while(|&&b| b == b'\\').count();
            escaped = (count % 2 == 1) ^ (count == tile.len() && incoming);
            incoming
        })
        .collect()
}

fn in_pool<R: Send>(pool: Option<&ThreadPool>, f: impl FnOnce() -> R + Send) -> R {
    match pool {
        Some(pool) => pool.install(f),
        None => f(),
    }
}

fn sieve_window(
    data: &[u8],
    backend: QueryBackend<'_>,
    page: usize,
    incoming: bool,
    anchors: &[Vec<u8>],
    pool: Option<&ThreadPool>,
) -> Result<Vec<SieveTile>, PrismError> {
    if let QueryBackend::Vulkan(device) = backend {
        return device.sieve(data, incoming, anchors);
    }
    let mut tiles = Vec::new();
    let mut cpu = data;
    if let QueryBackend::Metal(metal) = backend {
        let alignment = page.max(TILE_BYTES);
        let whole = data.len() / alignment * alignment;
        if whole != 0 {
            tiles = metal.sieve(&data[..whole], incoming, anchors)?;
            cpu = &data[whole..];
        }
    }
    if !cpu.is_empty() {
        let incoming = tiles.last().map_or(incoming, |t| t.outgoing_escape);
        let carries = escape_inputs(cpu, TILE_BYTES, incoming);
        let scalar = matches!(backend, QueryBackend::Scalar);
        let scan = |(slice, escape): (&[u8], bool)| sieve_tile(slice, escape, anchors, scalar);
        if carries.len() == 1 {
            tiles.push(scan((cpu, carries[0])));
        } else {
            tiles.extend(in_pool(pool, || {
                cpu.par_chunks(TILE_BYTES)
                    .zip(carries)
                    .map(scan)
                    .collect::<Vec<_>>()
            }));
        }
    }
    Ok(tiles)
}

struct Job<'a> {
    first: Option<&'a [u8]>,
    tile: &'a [u8],
    summary: &'a SieveTile,
    open: bool,
    first_end: usize,
    last_end: usize,
}

fn mask(tile: &SieveTile, open: bool, word: usize) -> u64 {
    let closed = tile.outside_newlines[word];
    if open {
        closed ^ tile.newlines[word]
    } else {
        closed
    }
}

#[derive(Default)]
struct Matches<'a> {
    stats: QueryStats,
    rows: Vec<&'a [u8]>,
}

impl<'a> Matches<'a> {
    fn record(&mut self, bytes: &'a [u8], terminated: bool, q: &Query) {
        let body = if terminated {
            &bytes[..bytes.len() - 1]
        } else {
            bytes
        };
        if let Some(value) = evaluate(body, q) {
            self.stats.add(value);
            if q.agg.is_none() {
                self.rows.push(bytes);
            }
        }
    }

    fn flush(self, total: &mut QueryStats, out: &mut impl Write) -> io::Result<()> {
        total.merge(self.stats);
        if !self.rows.is_empty() {
            let begin = total.profile.as_ref().map(|_| Instant::now());
            for row in self.rows {
                out.write_all(row)?;
            }
            if let (Some(begin), Some(p)) = (begin, &mut total.profile) {
                p.write += begin.elapsed();
            }
        }
        Ok(())
    }
}

impl Job<'_> {
    fn evaluate<'a>(&'a self, q: &Query) -> Matches<'a> {
        let mut hits = Matches::default();
        if let Some(first) = self.first {
            hits.record(first, true, q);
        }
        let mut start = self.first_end;
        if self.last_end == start {
            return hits;
        }
        // Only the final complete record needs inspection in a rejected tile.
        // Locate its start directly from the previous set bit.
        if !self.summary.candidate {
            let last_bit = self.last_end - 1;
            let last_word = last_bit / 64;
            for word in (0..=last_word).rev() {
                let mut bits = mask(self.summary, self.open, word);
                if word == last_word {
                    bits &= (1u64 << (last_bit % 64)) - 1;
                }
                if bits != 0 {
                    start = word * 64 + 64 - bits.leading_zeros() as usize;
                    break;
                }
            }
            hits.record(&self.tile[start..self.last_end], true, q);
        } else {
            for word in start / 64..=(self.last_end - 1) / 64 {
                let mut bits = mask(self.summary, self.open, word);
                if word == self.first_end / 64 {
                    bits &= u64::MAX << (self.first_end % 64);
                }
                while bits != 0 {
                    let end = word * 64 + bits.trailing_zeros() as usize + 1;
                    hits.record(&self.tile[take_record(&mut start, end)], true, q);
                    bits &= bits - 1;
                }
            }
        }
        hits
    }
}

struct Pipeline<'q> {
    query: &'q Query,
    anchors: Vec<Vec<u8>>,
    backend: QueryBackend<'q>,
    pool: Option<&'q ThreadPool>,
    page: usize,
    open: bool,
    escape: bool,
    stats: QueryStats,
}

impl<'q> Pipeline<'q> {
    fn new(
        query: &'q Query,
        backend: QueryBackend<'q>,
        pool: Option<&'q ThreadPool>,
        page: usize,
    ) -> Self {
        Self {
            query,
            anchors: anchors(query),
            backend,
            pool,
            page,
            open: false,
            escape: false,
            stats: QueryStats::default(),
        }
    }

    fn window(
        &mut self,
        source: &[u8],
        window: Range<usize>,
        mut start: usize,
        prefix: &mut Vec<u8>,
        out: &mut impl Write,
    ) -> Result<usize, PrismError> {
        let data = &source[window.clone()];
        let begin = self.stats.profile.as_ref().map(|_| Instant::now());
        let tiles = sieve_window(
            data,
            self.backend,
            self.page,
            self.escape,
            &self.anchors,
            self.pool,
        )?;
        if let (Some(begin), Some(p)) = (begin, &mut self.stats.profile) {
            p.sieve += begin.elapsed();
            p.input_bytes += data.len() as u64;
        }
        let eval = self
            .stats
            .profile
            .as_ref()
            .map(|p| (Instant::now(), p.write));
        let mut jobs = Vec::with_capacity(tiles.len());
        for (index, (summary, tile)) in tiles.iter().zip(data.chunks(TILE_BYTES)).enumerate() {
            let open = self.open;
            self.open ^= summary.odd_quotes;
            self.escape = summary.outgoing_escape;
            let words = tile.len().div_ceil(64);
            if let Some(p) = &mut self.stats.profile {
                p.input_records += (0..words)
                    .map(|i| u64::from(mask(summary, open, i).count_ones()))
                    .sum::<u64>();
            }
            let Some(first_word) = (0..words).find(|&w| mask(summary, open, w) != 0) else {
                continue;
            };
            let last_word = (first_word..words)
                .rfind(|&w| mask(summary, open, w) != 0)
                .unwrap();
            let first_end =
                first_word * 64 + mask(summary, open, first_word).trailing_zeros() as usize + 1;
            let last_end =
                last_word * 64 + 64 - mask(summary, open, last_word).leading_zeros() as usize;
            let base = window.start + index * TILE_BYTES;
            let first_record = &source[take_record(&mut start, base + first_end)];
            let first = if prefix.is_empty() {
                Some(first_record)
            } else {
                // Only a pipe record crossing read windows needs stitching.
                prefix.extend_from_slice(first_record);
                let mut hits = Matches::default();
                hits.record(prefix, true, self.query);
                hits.flush(&mut self.stats, out)?;
                prefix.clear();
                None
            };
            jobs.push(Job {
                first,
                tile,
                summary,
                open,
                first_end,
                last_end,
            });
            start = base + last_end;
        }
        let query = self.query;
        let results = if jobs.len() == 1 {
            vec![jobs[0].evaluate(query)]
        } else {
            in_pool(self.pool, || {
                jobs.par_iter().map(|j| j.evaluate(query)).collect()
            })
        };
        for hits in results {
            hits.flush(&mut self.stats, out)?;
        }
        if let (Some((begin, prev_write)), Some(p)) = (eval, &mut self.stats.profile) {
            p.eval_reduce += begin.elapsed().saturating_sub(p.write - prev_write);
        }
        Ok(start)
    }

    fn finish(mut self, tail: &[u8], out: &mut impl Write) -> Result<QueryStats, PrismError> {
        let eval = self
            .stats
            .profile
            .as_ref()
            .map(|p| (Instant::now(), p.write));
        if !tail.is_empty() {
            if let Some(p) = &mut self.stats.profile {
                p.input_records += 1;
            }
            let mut hits = Matches::default();
            hits.record(tail, false, self.query);
            hits.flush(&mut self.stats, out)?;
        }
        if let (Some((begin, prev_write)), Some(p)) = (eval, &mut self.stats.profile) {
            p.eval_reduce += begin.elapsed().saturating_sub(p.write - prev_write);
        }
        if self.query.agg.is_some() {
            let begin = self.stats.profile.as_ref().map(|_| Instant::now());
            self.stats.write_aggregate(self.query, out)?;
            if let (Some(begin), Some(p)) = (begin, &mut self.stats.profile) {
                p.write += begin.elapsed();
            }
        }
        Ok(self.stats)
    }
}

pub fn execute_mmap(
    mmap: &MmapFile,
    query: &Query,
    backend: QueryBackend<'_>,
    out: &mut impl Write,
) -> Result<QueryStats, PrismError> {
    execute_mmap_in(mmap, query, backend, None, out)
}

pub fn execute_mmap_in(
    mmap: &MmapFile,
    query: &Query,
    backend: QueryBackend<'_>,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
) -> Result<QueryStats, PrismError> {
    execute_mmap_profiled(mmap, query, backend, pool, out, false, WINDOW_BYTES)
}

pub fn execute_mmap_profiled(
    mmap: &MmapFile,
    query: &Query,
    backend: QueryBackend<'_>,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
    profile: bool,
    batch_bytes: usize,
) -> Result<QueryStats, PrismError> {
    let source = mmap.as_slice();
    let mut pipe = Pipeline::new(query, backend, pool, mmap.page_size());
    pipe.stats.profile = profile.then(QueryProfile::default);
    let mut start = 0;
    let mut prefix = Vec::new();
    let window = if matches!(backend, QueryBackend::Metal(_)) {
        let align = mmap.page_size().max(TILE_BYTES);
        (WINDOW_BYTES.min(batch_bytes) / align) * align
    } else {
        WINDOW_BYTES
    };
    if window == 0 {
        return Err(PrismError::InvalidChunkSize);
    }
    for offset in (0..source.len()).step_by(window) {
        start = pipe.window(
            source,
            offset..offset + window.min(source.len() - offset),
            start,
            &mut prefix,
            out,
        )?;
    }
    pipe.finish(&source[start..], out)
}

pub fn execute_stream(
    input: impl Read + Send,
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
) -> Result<QueryStats, PrismError> {
    execute_stream_profiled(input, query, scalar, pool, out, false)
}

pub fn execute_stream_profiled(
    input: impl Read + Send,
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
    profile: bool,
) -> Result<QueryStats, PrismError> {
    execute_windows(query, scalar, pool, out, profile, |f| {
        stream_windows(input, f)
    })
}

/// CLI stdin can cancel immediately when a downstream consumer closes stdout.
pub fn execute_stdin_profiled(
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
    profile: bool,
) -> Result<QueryStats, PrismError> {
    execute_windows(query, scalar, pool, out, profile, |f| stdin_windows(f))
}

type ConsumeWindow<'a> = dyn FnMut(&[u8]) -> Result<(), PrismError> + 'a;

fn execute_windows(
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
    profile: bool,
    pump: impl FnOnce(&mut ConsumeWindow<'_>) -> Result<(), PrismError>,
) -> Result<QueryStats, PrismError> {
    let backend = if scalar {
        QueryBackend::Scalar
    } else {
        QueryBackend::Simd
    };
    let mut pipe = Pipeline::new(query, backend, pool, 1);
    pipe.stats.profile = profile.then(QueryProfile::default);
    let mut carry = Vec::new();
    pump(&mut |data| {
        let start = pipe.window(data, 0..data.len(), 0, &mut carry, out)?;
        carry.extend_from_slice(&data[start..]);
        Ok(())
    })?;
    pipe.finish(&carry, out)
}
