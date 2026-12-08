use std::{fmt, io};

#[derive(Debug)]
pub enum PrismError {
    Io(io::Error),
    InvalidPageSize,
    InvalidChunkSize,
    Invariant(&'static str),
    ThreadPool(String),
    MetalUnavailable,
    VulkanUnavailable,
    Vulkan(String),
    Metal(String),
    QueryParse { column: usize, message: String },
}

impl fmt::Display for PrismError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::InvalidPageSize => {
                write!(f, "page size must be a power of two of at least 64 bytes")
            }
            Self::InvalidChunkSize => write!(f, "invalid chunk size for the requested grid"),
            Self::QueryParse { column, message } => write!(f, "query column {column}: {message}"),
            Self::VulkanUnavailable => write!(f, "no suitable wgpu compute adapter"),
            Self::Vulkan(message) => write!(f, "wgpu: {message}"),
            Self::MetalUnavailable => write!(f, "no suitable unified-memory Metal device"),
            Self::Metal(message) => write!(f, "Metal: {message}"),
            Self::ThreadPool(message) => write!(f, "failed to configure scan threads: {message}"),
            Self::Invariant(message) => write!(f, "scan invariant failed: {message}"),
        }
    }
}

impl std::error::Error for PrismError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PrismError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
