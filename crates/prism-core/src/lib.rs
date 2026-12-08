//! File mappings, page-aligned scan plans and ordered reduction for prism-scan.

pub mod chunk;
pub mod error;
pub mod executor;
pub mod mmap;
pub mod seam;
pub mod stats;

pub use chunk::{ChunkPlan, PhysicalChunk, TailResidue, DEFAULT_MACRO_CHUNK_BYTES};
pub use error::PrismError;
pub use executor::{execute_plan, PlanExecutor};
pub use mmap::{detect_page_size, MmapFile};
pub use seam::{plan_line_segments, LineSegment, LineSegmentKind};
pub use stats::{reduce_summaries, ChunkKernel, ChunkRawSummary, ScanStats, SummaryReducer};
