//! Windowed query execution. Bitmap jobs retain slice references, and the
//! ordered writer discards a window's matches before processing the next one.
use crate::ast::{AggSpec, Query};
use crate::json_eval::{group_key, Prepared, Selected, Spans};
use prism_core::{seam::take_record, MmapFile, PrismError};
use prism_hal_metal::{MetalEngine, TILE_BYTES};
use prism_hal_simd::sieve::{sieve_tile, SieveTile};
use prism_hal_vulkan::VulkanEngine;
use rayon::prelude::*;
use rayon::ThreadPool;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::ops::Range;
use std::sync::OnceLock;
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

#[derive(Debug, Default, Clone)]
pub struct QueryStats {
    pub profile: Option<QueryProfile>,
    pub matched_records: u64,
    pub numeric_count: u64,
    pub sum: f64,
    correction: f64,
    groups: BTreeMap<Vec<u8>, u64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl QueryStats {
    pub fn mean(&self) -> Option<f64> {
        (self.numeric_count != 0).then(|| (self.sum + self.correction) / self.numeric_count as f64)
    }

    // Neumaier compensation survives merging partial sums across tiles and files.
    fn accumulate(&mut self, n: f64) {
        let next = self.sum + n;
        if next.is_finite() {
            self.correction += if self.sum.abs() >= n.abs() {
                (self.sum - next) + n
            } else {
                (n - next) + self.sum
            };
        }
        self.sum = next;
    }

    fn add(&mut self, number: Option<f64>) {
        self.matched_records += 1;
        if let Some(n) = number {
            self.numeric_count += 1;
            self.accumulate(n);
            self.min = Some(self.min.map_or(n, |m| m.min(n)));
            self.max = Some(self.max.map_or(n, |m| m.max(n)));
        }
    }

    /// Update the aggregate and report whether this record needs writing.
    fn selects_row<'a>(
        &mut self,
        body: &'a [u8],
        q: &Prepared<'_>,
        projected: &mut Vec<u8>,
        scratch: &mut Spans<'a>,
    ) -> bool {
        let Some(selected) = q.select(body, scratch) else {
            return false;
        };
        match selected {
            Selected::Row => {
                self.matched_records += 1;
                return true;
            }
            Selected::Count => self.matched_records += 1,
            Selected::Number(n) => self.add(n),
            Selected::Group(raw) => {
                self.matched_records += 1;
                let key = group_key(raw);
                if let Some(n) = self.groups.get_mut(key.as_ref()) {
                    *n += 1;
                } else {
                    self.groups.insert(key.into_owned(), 1);
                }
            }
            Selected::Project { valid } => {
                self.matched_records += 1;
                for field in &q.projection {
                    projected.extend_from_slice(&field.prefix);
                    let value = if valid { scratch[field.slot] } else { None };
                    project_value(projected, value.unwrap_or(b"null"));
                }
                projected.extend(b"}\n");
            }
        }
        false
    }

    fn merge(&mut self, other: Self) {
        self.matched_records += other.matched_records;
        self.numeric_count += other.numeric_count;
        if other.numeric_count != 0 {
            self.accumulate(other.sum);
            self.accumulate(other.correction);
        }
        for (key, n) in other.groups {
            *self.groups.entry(key).or_default() += n;
        }
        if let (Some(lo), Some(hi)) = (other.min, other.max) {
            self.min = Some(self.min.map_or(lo, |m| m.min(lo)));
            self.max = Some(self.max.map_or(hi, |m| m.max(hi)));
        }
        if let (Some(total), Some(p)) = (&mut self.profile, other.profile) {
            total.input_records += p.input_records;
            total.input_bytes += p.input_bytes;
            total.sieve += p.sieve;
            total.eval_reduce += p.eval_reduce;
            total.write += p.write;
        }
    }

    fn time_write(&mut self, write: impl FnOnce(&Self) -> io::Result<()>) -> io::Result<()> {
        let begin = self.profile.as_ref().map(|_| Instant::now());
        write(self)?;
        if let (Some(p), Some(begin)) = (&mut self.profile, begin) {
            p.write += begin.elapsed();
        }
        Ok(())
    }

    fn write_aggregate(&self, query: &Query, out: &mut impl Write) -> io::Result<()> {
        let number = |n: Option<f64>| {
            n.filter(|v| v.is_finite())
                .map_or_else(|| "null".into(), |v| v.to_string())
        };
        match &query.agg {
            None | Some(AggSpec::Project(_)) => Ok(()),
            Some(AggSpec::GroupCount(_)) => {
                for (key,count) in &self.groups {
                    out.write_all(br#"{"key":"#)?;
                    out.write_all(key)?;
                    writeln!(out,",\"count\":{count}}}")?;
                }
                Ok(())
            }
            Some(AggSpec::Count) => writeln!(out, "{}", self.matched_records),
            Some(AggSpec::Stats(_)) => writeln!(out, "{{\"matched_records\":{},\"numeric_count\":{},\"sum\":{},\"min\":{},\"max\":{},\"mean\":{}}}",
                self.matched_records,self.numeric_count,number(Some(self.sum)),number(self.min),number(self.max),number(self.mean())),
        }
    }
}

// Preserve strings and number spellings. Compact containers so even a valid
// CR between nested tokens cannot introduce a line break into projected NDJSON.
fn project_value(out: &mut Vec<u8>, bytes: &[u8]) {
    if !matches!(bytes.first(), Some(b'{' | b'[')) {
        out.extend_from_slice(bytes);
        return;
    }
    let mut quoted = false;
    let mut escaped = false;
    for &b in bytes {
        if quoted {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quoted = false;
            }
        } else if b == b'"' {
            quoted = true;
        } else if b.is_ascii_whitespace() {
            continue;
        }
        out.push(b);
    }
}

mod windows;
use windows::owned_windows;
pub use windows::{stream_windows, StreamBuffers};

/// Bounded reverse walks keep a long run of backslashes linear even when it
/// spans the entire window. Each boundary bit is independent scan input.
pub fn escape_inputs(bytes: &[u8], tile_size: usize, mut escaped: bool) -> Vec<bool> {
    bytes
        .chunks(tile_size)
        .map(|tile| {
            let incoming = escaped;
            escaped = prism_core::chunk::escape_at_end(tile, incoming);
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
    mapped: Option<(&MmapFile, usize)>,
    incoming: bool,
    anchors: &[Vec<u8>],
    pool: Option<&ThreadPool>,
    tiles: &mut Vec<SieveTile>,
) -> Result<(), PrismError> {
    tiles.clear();
    if let QueryBackend::Vulkan(device) = backend {
        return device.sieve_into(data, incoming, anchors, tiles);
    }
    let mut cpu = data;
    if let QueryBackend::Metal(metal) = backend {
        let (mmap, start) = mapped.ok_or(PrismError::Invariant("Metal sieve needs a mapping"))?;
        let alignment = mmap.page_size().max(TILE_BYTES);
        let whole = data.len() / alignment * alignment;
        if whole != 0 {
            metal.sieve_session().sieve_into(
                mmap,
                start..start + whole,
                incoming,
                anchors,
                tiles,
            )?;
            cpu = &data[whole..];
        }
    }
    if !cpu.is_empty() {
        let incoming = tiles.last().map_or(incoming, |t| t.outgoing_escape);
        let scalar = matches!(backend, QueryBackend::Scalar);
        if cpu.len() <= 2 * TILE_BYTES || !tiles.is_empty() {
            let mut carry = incoming;
            for slice in cpu.chunks(TILE_BYTES) {
                let tile = sieve_tile(slice, carry, anchors, scalar);
                carry = tile.outgoing_escape;
                tiles.push(tile);
            }
        } else {
            // Let each worker fault in its own pages. A boundary without a
            // trailing backslash always resets the escape state. If a run
            // crosses a boundary, compute all carries just once, so even an
            // all-backslash window takes linear work.
            let carries = OnceLock::new();
            in_pool(pool, || {
                cpu.par_chunks(TILE_BYTES)
                    .enumerate()
                    .map(|(i, slice)| {
                        let escape = if i == 0 {
                            incoming
                        } else {
                            cpu[i * TILE_BYTES - 1] == b'\\'
                                && carries.get_or_init(|| escape_inputs(cpu, TILE_BYTES, incoming))
                                    [i]
                        };
                        sieve_tile(slice, escape, anchors, scalar)
                    })
                    .collect_into_vec(tiles);
            });
        }
    }
    Ok(())
}

/// Pipeline the next GPU sieve with ordered CPU evaluation of the current
/// window. Only bitmap storage crosses threads. The file stays mapped and
/// Metal resources never leave the submission thread.
fn prefetch_gpu(
    mmap: &MmapFile,
    backend: QueryBackend<'_>,
    anchors: &[Vec<u8>],
    window: usize,
    mut consume: impl FnMut(&[SieveTile]) -> Result<(), PrismError>,
) -> Result<(), PrismError> {
    use std::sync::mpsc::sync_channel;
    std::thread::scope(|scope| {
        let (release, recycle) = sync_channel(2);
        let (ready, filled) = sync_channel(1);
        for _ in 0..2 {
            release.send(Vec::new()).expect("live GPU queue");
        }
        let producer = std::thread::Builder::new()
            .name("prism-sieve".into())
            .spawn_scoped(scope, move || {
                let mut metal = match backend {
                    QueryBackend::Metal(m) => Some(m.sieve_session()),
                    _ => None,
                };
                let mut incoming = false;
                for (index, bytes) in mmap.as_slice().chunks_exact(window).enumerate() {
                    let Ok(mut tiles) = recycle.recv() else { break };
                    if let Some(session) = &mut metal {
                        let start = index * window;
                        session.sieve_into(
                            mmap,
                            start..start + window,
                            incoming,
                            anchors,
                            &mut tiles,
                        )?;
                    } else if let QueryBackend::Vulkan(device) = backend {
                        device.sieve_into(bytes, incoming, anchors, &mut tiles)?;
                    } else {
                        return Err(PrismError::Invariant("GPU window requires a GPU backend"));
                    }
                    if tiles.len() != window / TILE_BYTES {
                        return Err(PrismError::Invariant("incomplete GPU sieve window"));
                    }
                    incoming = tiles.last().unwrap().outgoing_escape;
                    if ready.send(tiles).is_err() {
                        break;
                    }
                }
                Ok(())
            })?;
        // Both channels are scoped. An output error closes them before
        // joining the producer, including when either queue is full.
        for tiles in filled {
            consume(&tiles)?;
            let _ = release.send(tiles);
        }
        producer
            .join()
            .map_err(|_| PrismError::Invariant("GPU sieve thread panicked"))?
    })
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

const _: () = assert!(TILE_BYTES <= u16::MAX as usize);

#[derive(Default)]
struct Matches {
    stats: QueryStats,
    write_first: bool,
    projected: Vec<u8>,
    // Ranges are local to one tile. Adjacent hits share one write, including
    // when every row matches. Aggregate queries never allocate range storage.
    runs: Vec<Range<u16>>,
}

impl Matches {
    fn interior<'a>(
        &mut self,
        tile: &'a [u8],
        range: Range<usize>,
        q: &Prepared<'_>,
        scratch: &mut Spans<'a>,
    ) {
        let body = &tile[range.start..range.end - 1];
        if q.integer.as_ref().is_some_and(|guard| !guard.admits(body)) {
            return;
        }
        if !self
            .stats
            .selects_row(body, q, &mut self.projected, scratch)
        {
            return;
        }
        let range = range.start as u16..range.end as u16;
        if let Some(previous) = self.runs.last_mut() {
            if previous.end == range.start {
                previous.end = range.end;
                return;
            }
        }
        self.runs.push(range);
    }

    fn flush(
        &mut self,
        job: &Job<'_>,
        total: &mut QueryStats,
        out: &mut impl Write,
    ) -> io::Result<()> {
        total.merge(std::mem::take(&mut self.stats));
        if self.write_first || !self.runs.is_empty() || !self.projected.is_empty() {
            total.time_write(|_| {
                if let Some(row) = job.first.filter(|_| self.write_first) {
                    out.write_all(row)?;
                }
                out.write_all(&self.projected)?;
                for range in &self.runs {
                    out.write_all(&job.tile[usize::from(range.start)..usize::from(range.end)])?;
                }
                Ok(())
            })?;
            self.write_first = false;
            self.runs.clear();
            // Don't retain a giant cross-window row for the rest of a file.
            if self.projected.capacity() > 2 * TILE_BYTES {
                self.projected = Vec::new();
            } else {
                self.projected.clear();
            }
        }
        Ok(())
    }
}

impl Job<'_> {
    fn evaluate(&self, q: &Prepared<'_>, limit: u64) -> Matches {
        let mut hits = Matches::default();
        self.evaluate_into(q, limit, &mut hits);
        hits
    }

    fn evaluate_into(&self, q: &Prepared<'_>, limit: u64, hits: &mut Matches) {
        debug_assert!(hits.runs.is_empty() && hits.projected.is_empty() && !hits.write_first);
        debug_assert_eq!(hits.stats.matched_records, 0);
        let mut scratch = Spans::new();
        if limit == 0 {
            return;
        }
        if let Some(first) = self.first {
            hits.write_first = hits.stats.selects_row(
                &first[..first.len() - 1],
                q,
                &mut hits.projected,
                &mut scratch,
            );
        }
        let mut start = self.first_end;
        if self.last_end == start || hits.stats.matched_records >= limit {
            return;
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
            hits.interior(self.tile, start..self.last_end, q, &mut scratch);
        } else {
            for word in start / 64..=(self.last_end - 1) / 64 {
                let mut bits = mask(self.summary, self.open, word);
                if word == self.first_end / 64 {
                    bits &= u64::MAX << (self.first_end % 64);
                }
                while bits != 0 {
                    let end = word * 64 + bits.trailing_zeros() as usize + 1;
                    hits.interior(self.tile, take_record(&mut start, end), q, &mut scratch);
                    if hits.stats.matched_records >= limit {
                        return;
                    }
                    bits &= bits - 1;
                }
            }
        }
    }
}

struct Pipeline<'run, 'q> {
    query: &'run Prepared<'q>,
    limit: u64,
    backend: QueryBackend<'run>,
    pool: Option<&'run ThreadPool>,
    mmap: Option<&'run MmapFile>,
    tiles: Vec<SieveTile>,
    results: Vec<Matches>,
    open: bool,
    escape: bool,
    stats: QueryStats,
}

impl<'run, 'q> Pipeline<'run, 'q> {
    fn new(
        query: &'run Prepared<'q>,
        limit: u64,
        backend: QueryBackend<'run>,
        pool: Option<&'run ThreadPool>,
        mmap: Option<&'run MmapFile>,
    ) -> Self {
        Self {
            query,
            limit,
            backend,
            pool,
            mmap,
            tiles: Vec::new(),
            results: Vec::new(),
            open: false,
            escape: false,
            stats: QueryStats::default(),
        }
    }

    fn single(&mut self, row: &[u8], terminated: bool, out: &mut impl Write) -> io::Result<()> {
        if self.stats.matched_records >= self.limit {
            return Ok(());
        }
        let mut projected = Vec::new();
        let body = if terminated {
            &row[..row.len() - 1]
        } else {
            row
        };
        if self
            .stats
            .selects_row(body, self.query, &mut projected, &mut Spans::new())
        {
            self.stats.time_write(|_| out.write_all(row))?;
        } else if !projected.is_empty() {
            self.stats.time_write(|_| out.write_all(&projected))?;
        }
        Ok(())
    }

    fn window(
        &mut self,
        source: &[u8],
        window: Range<usize>,
        start: usize,
        prefix: &mut Vec<u8>,
        out: &mut impl Write,
    ) -> Result<usize, PrismError> {
        let data = &source[window.clone()];
        let begin = self.stats.profile.as_ref().map(|_| Instant::now());
        let mut tiles = std::mem::take(&mut self.tiles);
        sieve_window(
            data,
            self.backend,
            self.mmap.map(|m| (m, window.start)),
            self.escape,
            &self.query.anchors,
            self.pool,
            &mut tiles,
        )?;
        if let (Some(begin), Some(p)) = (begin, &mut self.stats.profile) {
            p.sieve += begin.elapsed();
            p.input_bytes += data.len() as u64;
        }
        let next = self.consume_window(source, window, start, prefix, out, &tiles);
        self.tiles = tiles;
        next
    }

    fn consume_window(
        &mut self,
        source: &[u8],
        window: Range<usize>,
        mut start: usize,
        prefix: &mut Vec<u8>,
        out: &mut impl Write,
        tiles: &[SieveTile],
    ) -> Result<usize, PrismError> {
        let data = &source[window.clone()];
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
                self.single(prefix, true, out)?;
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
        // Amortize the ordered join over several jobs per worker. Limit and
        // projection batches cover at most 2 MiB of tiles. Reduce the width
        // for wide projections as their output keys repeat on every match.
        let width = if data.len() <= 2 * TILE_BYTES {
            // Avoid a round trip to the pool for one or two short tiles.
            1
        } else if self.limit - self.stats.matched_records < data.len() as u64
            || matches!(query.query.agg, Some(AggSpec::Project(_)))
        {
            let workers = self
                .pool
                .map_or_else(rayon::current_num_threads, ThreadPool::current_num_threads);
            const MAX_TILES: usize = (2 * 1024 * 1024) / TILE_BYTES;
            let header: usize = query.projection.iter().map(|p| p.prefix.len() + 4).sum();
            let weight = header.div_ceil(64).max(1);
            (workers * 8).min((MAX_TILES / weight).max(1))
        } else {
            jobs.len().max(1)
        };
        'batches: for batch in jobs.chunks(width) {
            let remaining = self.limit - self.stats.matched_records;
            if remaining == 0 {
                break;
            }
            if let [job] = batch {
                job.evaluate(query, remaining)
                    .flush(job, &mut self.stats, out)?;
                continue;
            }
            if self.results.len() < batch.len() {
                self.results.resize_with(batch.len(), Matches::default);
            }
            let results = &mut self.results[..batch.len()];
            in_pool(self.pool, || {
                batch
                    .par_iter()
                    .zip(results.par_iter_mut())
                    .for_each(|(job, hits)| job.evaluate_into(query, remaining, hits))
            });
            for (job, hits) in batch.iter().zip(results) {
                let left = self.limit - self.stats.matched_records;
                if hits.stats.matched_records > left {
                    // Only the crossing tile needs its ordered prefix recomputed.
                    // Its aggregate and buffered rows have not yet been committed.
                    *hits = job.evaluate(query, left);
                }
                hits.flush(job, &mut self.stats, out)?;
                if self.stats.matched_records == self.limit {
                    break 'batches;
                }
            }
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
            self.single(tail, false, out)?;
        }
        if let (Some((begin, prev_write)), Some(p)) = (eval, &mut self.stats.profile) {
            p.eval_reduce += begin.elapsed().saturating_sub(p.write - prev_write);
        }

        Ok(self.stats)
    }
}

/// Streaming queries may reach the end of a source without a final LF. Add a
/// separator only if the *next* source actually emits a record.
struct FileOutput<'a, W> {
    out: &'a mut W,
    pending: bool,
    trailing: &'a mut bool,
}
impl<W: Write> Write for FileOutput<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pending {
            self.out.write_all(b"\n")?;
            self.pending = false;
        }
        let n = self.out.write(buf)?;
        if n > 0 {
            *self.trailing = buf[n - 1] != b'\n';
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// One ordered result across independent files/streams, with lexical state
/// reset at each source boundary. Aggregates are written once by finish.
pub struct QuerySession<'q> {
    query: Prepared<'q>,
    buffers: StreamBuffers,
    total: QueryStats,
    limit: Option<u64>,
    trailing: bool,
}

impl<'q> QuerySession<'q> {
    pub fn new(query: &'q Query, limit: Option<u64>, profile: bool) -> Self {
        Self {
            query: Prepared::new(query),
            buffers: StreamBuffers::default(),
            limit,
            trailing: false,
            total: QueryStats {
                profile: profile.then(QueryProfile::default),
                ..Default::default()
            },
        }
    }
    pub fn is_full(&self) -> bool {
        self.limit.is_some_and(|n| self.total.matched_records >= n)
    }
    fn remaining(&self) -> u64 {
        self.limit
            .map_or(u64::MAX, |n| n - self.total.matched_records)
    }

    pub fn mmap(
        &mut self,
        mmap: &MmapFile,
        backend: QueryBackend<'_>,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
        batch_bytes: usize,
    ) -> Result<(), PrismError> {
        if self.is_full() {
            return Ok(());
        }
        let source = mmap.as_slice();
        let mut pipe = Pipeline::new(&self.query, self.remaining(), backend, pool, Some(mmap));
        pipe.stats.profile = self.total.profile.map(|_| QueryProfile::default());
        let mut out = FileOutput {
            out,
            pending: self.trailing,
            trailing: &mut self.trailing,
        };
        let mut start = 0;
        let mut prefix = Vec::new();
        let alignment = mmap.page_size().max(TILE_BYTES);
        let window = if matches!(backend, QueryBackend::Metal(_)) {
            WINDOW_BYTES.min(batch_bytes) / alignment * alignment
        } else {
            WINDOW_BYTES
        };
        if window == 0 {
            return Err(PrismError::InvalidChunkSize);
        }
        let mut offset = 0;
        // Keep early termination demand-driven. Only full GPU windows are
        // prefetched; a partial last window continues with the same state.
        if self.limit.is_none()
            && matches!(backend, QueryBackend::Metal(_) | QueryBackend::Vulkan(_))
            && source.len() / window >= 2
        {
            let mut waiting = pipe.stats.profile.as_ref().map(|_| Instant::now());
            prefetch_gpu(mmap, backend, &self.query.anchors, window, |tiles| {
                if let (Some(begin), Some(p)) = (waiting, &mut pipe.stats.profile) {
                    // Attribute only exposed GPU latency. Evaluation and I/O
                    // overlapping the next dispatch are already accounted for.
                    p.sieve += begin.elapsed();
                    p.input_bytes += window as u64;
                }
                let end = offset + window;
                start =
                    pipe.consume_window(source, offset..end, start, &mut prefix, &mut out, tiles)?;
                offset = end;
                waiting = pipe.stats.profile.as_ref().map(|_| Instant::now());
                Ok(())
            })?;
        }
        // For interactive queries try a single tile before growing the batch.
        let mut step = if self.limit.is_some() {
            window.min(alignment)
        } else {
            window
        };
        while offset < source.len() && pipe.stats.matched_records < pipe.limit {
            let end = offset + step.min(source.len() - offset);
            start = pipe.window(source, offset..end, start, &mut prefix, &mut out)?;
            offset = end;
            step = window.min(step.saturating_mul(2));
        }
        let tail = if offset == source.len() && pipe.stats.matched_records < pipe.limit {
            &source[start..]
        } else {
            &[]
        };
        self.total.merge(pipe.finish(tail, &mut out)?);
        Ok(())
    }

    fn windows(
        &mut self,
        scalar: bool,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
        pump: impl FnOnce(&mut StreamBuffers, &mut ConsumeWindow<'_>) -> Result<(), PrismError>,
    ) -> Result<(), PrismError> {
        if self.is_full() {
            return Ok(());
        }
        let backend = if scalar {
            QueryBackend::Scalar
        } else {
            QueryBackend::Simd
        };
        let mut pipe = Pipeline::new(&self.query, self.remaining(), backend, pool, None);
        pipe.stats.profile = self.total.profile.map(|_| QueryProfile::default());
        let mut out = FileOutput {
            out,
            pending: self.trailing,
            trailing: &mut self.trailing,
        };
        let mut carry = Vec::new();
        pump(&mut self.buffers, &mut |data| {
            let start = pipe.window(data, 0..data.len(), 0, &mut carry, &mut out)?;
            if pipe.stats.matched_records == pipe.limit {
                carry.clear();
                return Ok(false);
            }
            carry.extend_from_slice(&data[start..]);
            Ok(true)
        })?;
        self.total.merge(pipe.finish(&carry, &mut out)?);
        Ok(())
    }

    /// Query a finite, potentially compressed file. The producer can read ahead
    /// while workers evaluate the preceding window. Use a short first window
    /// for limited queries so an early hit does not require decoding 8 MiB.
    pub fn file_stream(
        &mut self,
        input: impl Read + Send,
        scalar: bool,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
    ) -> Result<(), PrismError> {
        let first_window = if self.limit.is_some() {
            64 * 1024
        } else {
            WINDOW_BYTES
        };
        self.windows(scalar, pool, out, |buffers, consume| {
            buffers.run(input, first_window, consume)
        })
    }

    pub fn stream(
        &mut self,
        input: impl Read + Send,
        scalar: bool,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
    ) -> Result<(), PrismError> {
        let limited = self.limit.is_some();
        self.windows(scalar, pool, out, |buffers, consume| {
            if limited {
                read_until(input, consume)
            } else {
                buffers.run(input, WINDOW_BYTES, consume)
            }
        })
    }
    pub fn owned_stream(
        &mut self,
        input: impl Read + Send + 'static,
        scalar: bool,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
    ) -> Result<(), PrismError> {
        let limited = self.limit.is_some();
        self.windows(scalar, pool, out, |_, consume| {
            if limited {
                read_until(input, consume)
            } else {
                owned_windows(input, consume)
            }
        })
    }
    pub fn stdin(
        &mut self,
        scalar: bool,
        pool: Option<&ThreadPool>,
        out: &mut impl Write,
    ) -> Result<(), PrismError> {
        self.owned_stream(io::stdin(), scalar, pool, out)
    }
    pub fn finish(mut self, out: &mut impl Write) -> Result<QueryStats, PrismError> {
        self.total.sum += self.total.correction;
        self.total.correction = 0.0;
        if self.query.query.agg.is_some() {
            self.total
                .time_write(|s| s.write_aggregate(self.query.query, out))?;
        }
        Ok(self.total)
    }
}

type ConsumeWindow<'a> = dyn FnMut(&[u8]) -> Result<bool, PrismError> + 'a;

// Read once per window: filling a fixed buffer before yielding would block
// forever when a live producer writes one matching line and leaves stdin open.
fn read_until(mut input: impl Read, consume: &mut ConsumeWindow<'_>) -> Result<(), PrismError> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = match input.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if n == 0 || !consume(&buffer[..n])? {
            return Ok(());
        }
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
    let mut session = QuerySession::new(query, None, profile);
    session.mmap(mmap, backend, pool, out, batch_bytes)?;
    session.finish(out)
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
    let mut session = QuerySession::new(query, None, profile);
    session.stream(input, scalar, pool, out)?;
    session.finish(out)
}

pub fn execute_stdin(
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
) -> Result<QueryStats, PrismError> {
    execute_stdin_profiled(query, scalar, pool, out, false)
}

/// CLI stdin can cancel immediately when a downstream consumer closes stdout.
pub fn execute_stdin_profiled(
    query: &Query,
    scalar: bool,
    pool: Option<&ThreadPool>,
    out: &mut impl Write,
    profile: bool,
) -> Result<QueryStats, PrismError> {
    let mut session = QuerySession::new(query, None, profile);
    session.stdin(scalar, pool, out)?;
    session.finish(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_tile_inputs_match_serial_carries_and_clear_old_windows() {
        let mut tiles = Vec::new();
        let mut data = vec![b'\\'; 7 * TILE_BYTES + 11];
        data[3 * TILE_BYTES] = b'"';
        data[3 * TILE_BYTES + 1] = b'\n';
        data[4 * TILE_BYTES - 2] = b'x';
        data[6 * TILE_BYTES] = b'"';
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        for bytes in [data.as_slice(), &data[..TILE_BYTES + 3], b"{}\n", b""] {
            for incoming in [false, true] {
                sieve_window(
                    bytes,
                    QueryBackend::Simd,
                    None,
                    incoming,
                    &[],
                    Some(&pool),
                    &mut tiles,
                )
                .unwrap();
                let mut carry = incoming;
                assert_eq!(tiles.len(), bytes.len().div_ceil(TILE_BYTES));
                for (tile, input) in tiles.iter().zip(bytes.chunks(TILE_BYTES)) {
                    let expected = sieve_tile(input, carry, &[], true);
                    assert_eq!(tile, &expected);
                    carry = expected.outgoing_escape;
                }
            }
        }
    }

    #[test]
    fn ordered_output_reuses_small_slots_and_releases_oversized_rows() {
        let query = crate::parse("select(.id)").unwrap();
        let plan = Prepared::new(&query);
        let mut reused = Matches::default();
        let mut stats = QueryStats::default();
        let mut out = Vec::new();
        for n in [1, 2, 3] {
            let row = format!("{{\"id\":{n}}}\n");
            let tile = row.as_bytes();
            let summary = sieve_tile(tile, false, &[], true);
            let job = Job {
                first: Some(tile),
                tile,
                summary: &summary,
                open: false,
                first_end: tile.len(),
                last_end: tile.len(),
            };
            let old = reused.projected.as_ptr();
            job.evaluate_into(&plan, u64::MAX, &mut reused);
            if n > 1 {
                assert_eq!(reused.projected.as_ptr(), old);
            }
            if n == 3 {
                reused.projected.reserve(3 * TILE_BYTES);
            }
            reused.flush(&job, &mut stats, &mut out).unwrap();
            assert_eq!(stats.matched_records, n);
            assert!(reused.projected.is_empty());
        }
        assert_eq!(out, b"{\"id\":1}\n{\"id\":2}\n{\"id\":3}\n");
        assert_eq!(reused.projected.capacity(), 0);
    }

    #[test]
    fn adjacent_matches_share_writes_and_aggregates_allocate_no_output_ranges() {
        let mut tile = b"x\n".repeat(TILE_BYTES / 2);
        tile[TILE_BYTES / 2] = b'y';
        let summary = sieve_tile(&tile, false, &[], true);
        let job = Job {
            first: Some(&tile[..2]),
            tile: &tile,
            summary: &summary,
            open: false,
            first_end: 2,
            last_end: tile.len(),
        };
        let mut rows = job.evaluate(
            &Prepared::new(&crate::parse(r#"raw ~= "x""#).unwrap()),
            u64::MAX,
        );
        assert!(rows.write_first);
        assert_eq!(rows.runs, [2..8192, 8194..16384]);
        let mut out = Vec::new();
        let mut stats = QueryStats::default();
        rows.flush(&job, &mut stats, &mut out).unwrap();
        assert_eq!(out, b"x\n".repeat(TILE_BYTES / 2 - 1));

        let count = job.evaluate(
            &Prepared::new(&crate::parse(r#"raw ~= "x" | count"#).unwrap()),
            u64::MAX,
        );
        assert_eq!(count.stats.matched_records, (TILE_BYTES / 2 - 1) as u64);
        assert!(!count.write_first);
        assert_eq!(count.runs.capacity(), 0);
    }

    #[test]
    fn rare_limited_matches_use_multiple_workers_for_exact_evaluation() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        pool.broadcast(|_| crate::json_eval::DOCUMENTS.set(0));
        let row = b"{\"n\":0}\n";
        let mut data = row.repeat(WINDOW_BYTES / row.len() - 1);
        data.extend_from_slice(b"{\"n\":1}\n");
        let query = crate::parse(".n == 1 | count").unwrap();
        let mut session = QuerySession::new(&query, Some(1), false);
        let mut out = Vec::new();
        session
            .windows(false, Some(&pool), &mut out, |_, consume| {
                consume(&data).map(|_| ())
            })
            .unwrap();
        session.finish(&mut out).unwrap();
        assert_eq!(out, b"1\n");
        let counts = pool.broadcast(|_| crate::json_eval::DOCUMENTS.get());
        assert!(counts.iter().filter(|&&n| n > 0).count() > 1, "{counts:?}");
    }

    #[test]
    fn profile_counts_dirty_records_and_times_stitched_interior_and_eof_writes() {
        #[derive(Default)]
        struct TimedWriter {
            output: Vec<u8>,
            elapsed: Duration,
        }
        impl Write for TimedWriter {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let begin = Instant::now();
                // Give every call measurable latency, including a stitched
                // pipe record and an unterminated final record.
                std::thread::sleep(Duration::from_millis(1));
                self.output.extend_from_slice(bytes);
                self.elapsed += begin.elapsed();
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let left = b"{\"x\":\"hit";
        let right = b"\nend\"}\n{\"hit\":2}\n{}\n{\"hit\":3}";
        let query = crate::parse(r#"raw ~= "hit""#).unwrap();
        let mut writer = TimedWriter::default();
        let mut session = QuerySession::new(&query, None, true);
        session
            .windows(false, None, &mut writer, |_, consume| {
                consume(left)?;
                consume(right).map(|_| ())
            })
            .unwrap();
        let stats = session.finish(&mut writer).unwrap();
        assert_eq!(
            writer.output,
            b"{\"x\":\"hit\nend\"}\n{\"hit\":2}\n{\"hit\":3}"
        );
        assert_eq!(stats.matched_records, 3);
        let profile = stats.profile.unwrap();
        assert_eq!(profile.input_records, 4);
        assert_eq!(profile.input_bytes, (left.len() + right.len()) as u64);
        assert!(profile.write >= writer.elapsed);
    }
}
