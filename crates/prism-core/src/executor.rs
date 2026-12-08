//! Independent slice scans with an indexed parallel collection and a serial reduction.

use crate::{reduce_summaries, ChunkKernel, ChunkPlan, MmapFile, PrismError, ScanStats};
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Reuses a private pool across scans. A sequential or single-slice scan never
/// initializes Rayon. A zero request uses the process's available parallelism.
pub struct PlanExecutor {
    threads: usize,
    pool: OnceLock<Result<ThreadPool, String>>,
}

impl PlanExecutor {
    pub fn new(threads: usize) -> Self {
        Self {
            threads,
            pool: OnceLock::new(),
        }
    }

    fn pool_for(&self, plan: &ChunkPlan) -> Result<Option<&ThreadPool>, PrismError> {
        let slices = plan.chunks.len() + usize::from(plan.tail_residue.is_some());
        if self.threads == 1 || slices <= 1 {
            return Ok(None);
        }
        let pool = self.pool.get_or_init(|| {
            let count = if self.threads == 0 {
                std::thread::available_parallelism()
                    .map_err(|e| e.to_string())?
                    .get()
            } else {
                self.threads
            };
            if count > rayon::max_num_threads() {
                return Err(format!("{count} exceeds Rayon's thread limit"));
            }
            ThreadPoolBuilder::new()
                .num_threads(count)
                .build()
                .map_err(|e| e.to_string())
        });
        pool.as_ref()
            .map(Some)
            .map_err(|message| PrismError::ThreadPool(message.clone()))
    }

    /// Effective worker count for this plan. Can be called before timing to
    /// separate pool startup from repeated scan measurements.
    pub fn thread_count(&self, plan: &ChunkPlan) -> Result<usize, PrismError> {
        Ok(self
            .pool_for(plan)?
            .map_or(1, ThreadPool::current_num_threads))
    }

    pub fn execute(
        &self,
        kernel: &(impl ChunkKernel + ?Sized),
        mmap: &MmapFile,
        plan: &ChunkPlan,
    ) -> Result<ScanStats, PrismError> {
        self.execute_inner(kernel, mmap, plan, false)
            .map(|(stats, _)| stats)
    }

    /// Separate the measured ordered reducer from slice scans for CLI profiling.
    pub fn execute_profiled(
        &self,
        kernel: &(impl ChunkKernel + ?Sized),
        mmap: &MmapFile,
        plan: &ChunkPlan,
    ) -> Result<(ScanStats, Duration), PrismError> {
        self.execute_inner(kernel, mmap, plan, true)
    }

    fn execute_inner(
        &self,
        kernel: &(impl ChunkKernel + ?Sized),
        mmap: &MmapFile,
        plan: &ChunkPlan,
        profile: bool,
    ) -> Result<(ScanStats, Duration), PrismError> {
        let buf = mmap.as_slice();
        plan.validate_layout(buf)?;
        // Each range is validated and immutable. The tail, if any, is the last
        // item of the same indexed sequence used for both execution modes.
        let span = |index: usize| {
            if let Some(c) = plan.chunks.get(index) {
                (c.offset, c.len, c.incoming_escape)
            } else {
                let t = plan.tail_residue.expect("validated final tail");
                (t.offset, t.len, t.incoming_escape)
            }
        };
        let scan = |i| {
            let (offset, len, incoming) = span(i);
            kernel.scan_slice(&buf[offset..offset + len], incoming)
        };
        let chunks = plan.chunks.len();
        let tail_bytes = plan.tail_residue.map_or(0, |t| t.len);
        let indices = 0..chunks + usize::from(tail_bytes != 0);
        let pool = self.pool_for(plan)?;
        let mut reduce_time = Duration::ZERO;
        let stats = if profile || pool.is_some() {
            let raw: Vec<_> = match pool {
                Some(pool) => pool.install(|| indices.into_par_iter().map(scan).collect()),
                None => indices.map(scan).collect(),
            };
            let begin = profile.then(Instant::now);
            let stats = reduce_summaries(
                raw.into_iter().enumerate().map(|(i, s)| (span(i).2, s)),
                chunks,
                tail_bytes,
            )?;
            if let Some(begin) = begin {
                reduce_time = begin.elapsed();
            }
            stats
        } else {
            reduce_summaries(indices.map(|i| (span(i).2, scan(i))), chunks, tail_bytes)?
        };
        if stats.bytes_scanned != buf.len() as u64 {
            return Err(PrismError::Invariant(
                "summaries do not cover the mapped bytes",
            ));
        }
        Ok((stats, reduce_time))
    }
}

pub fn execute_plan(
    kernel: &(impl ChunkKernel + ?Sized),
    mmap: &MmapFile,
    plan: &ChunkPlan,
    threads: usize,
) -> Result<ScanStats, PrismError> {
    PlanExecutor::new(threads).execute(kernel, mmap, plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_and_single_slice_plans_never_create_a_pool() {
        let serial = PlanExecutor::new(1);
        let many = ChunkPlan::build(&[0; 256], 64, 64).unwrap();
        assert_eq!(serial.thread_count(&many).unwrap(), 1);
        assert!(serial.pool.get().is_none());

        let parallel = PlanExecutor::new(4);
        for len in [0, 1, 63, 64] {
            let plan = ChunkPlan::build(&[0; 64][..len], 64, 64).unwrap();
            assert_eq!(parallel.thread_count(&plan).unwrap(), 1);
        }
        assert!(parallel.pool.get().is_none());
        // One full page and a residue are two separate scan jobs.
        let two = ChunkPlan::build(&[0; 65], 64, 64).unwrap();
        assert_eq!(parallel.thread_count(&two).unwrap(), 4);
        assert!(parallel.pool.get().is_some());
    }
}
