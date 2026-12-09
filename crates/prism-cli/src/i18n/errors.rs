use super::Locale;
use clap::error::{ContextKind, ErrorKind};
use prism_core::PrismError;
use std::{
    error::Error,
    io::{self, Write},
};

/// A user-visible filesystem path plus the original OS or mapping error.
#[derive(Debug)]
pub(crate) struct FileError {
    path: std::path::PathBuf,
    cause: Box<dyn Error>,
}

impl FileError {
    pub(crate) fn new(path: &std::path::Path, cause: impl Error + 'static) -> Self {
        Self {
            path: path.to_owned(),
            cause: Box::new(cause),
        }
    }
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.cause)
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

pub(super) fn argument(
    locale: Locale,
    error: &clap::Error,
    out: &mut impl Write,
) -> io::Result<()> {
    let context = |kind| error.get(kind).map(|c| c.to_string()).unwrap_or_default();
    let value = context(ContextKind::InvalidValue);
    let arg = context(ContextKind::InvalidArg);
    let args = [("arg", arg.as_str()), ("value", value.as_str())];
    let key = match error.kind() {
        ErrorKind::InvalidValue if value.is_empty() => "required",
        ErrorKind::UnknownArgument => "unknown_arg",
        ErrorKind::InvalidSubcommand => "unknown_cmd",
        ErrorKind::MissingRequiredArgument | ErrorKind::MissingSubcommand => "required",
        ErrorKind::ArgumentConflict => "conflict",
        ErrorKind::InvalidValue
        | ErrorKind::ValueValidation
        | ErrorKind::InvalidUtf8
        | ErrorKind::TooFewValues
        | ErrorKind::TooManyValues
        | ErrorKind::WrongNumberOfValues => "bad_value",
        _ => "bad_args",
    };
    let message = if key == "unknown_cmd" {
        locale.format(key, &[("arg", &context(ContextKind::InvalidSubcommand))])
    } else {
        locale.format(key, &args)
    };
    writeln!(out, "{}: {message}", locale.text("error"))?;
    let allowed = context(ContextKind::ValidValue);
    if !allowed.is_empty() {
        writeln!(out, "{}: {allowed}", locale.text("values"))?;
    } else if error.kind() == ErrorKind::ValueValidation {
        let detail = if arg.starts_with("--target-bytes") {
            "bad_size"
        } else if arg.starts_with("--seed") {
            "bad_seed"
        } else if arg.starts_with("--repeat") || arg.starts_with("--batch-mb") {
            "positive_integer"
        } else if arg.starts_with("--dirty-ratio") {
            "bad_ratio"
        } else {
            "bad_integer"
        };
        writeln!(out, "{}", locale.text(detail))?;
    }
    writeln!(out, "{}", locale.text("hint_help"))
}

fn query_detail(locale: Locale, msg: &str) -> String {
    let key = match msg {
        "empty query" => "query_empty",
        "duplicate projection field" => "projection_duplicate",
        "expected count, stats(.path), project(.path, ...) or group_by(.path) | count" => {
            return locale.format(
                "query_expected",
                &[(
                    "token",
                    "count / stats(.path) / project(.path, ...) / group_by(.path) | count",
                )],
            );
        }
        "unexpected trailing input" => "query_trailing",
        "query complexity limit exceeded" => "query_complex",
        "expected comparison operator" => "query_op",
        "operator does not accept this literal type" => "query_type",
        "expected a field name" => "query_field",
        "leading zero in number" => "query_zero",
        "number out of range" => "query_range",
        "expected digit" => "query_digit",
        "expected four hexadecimal digits" => "query_hex",
        "unterminated string" => "query_string",
        "missing escape" | "invalid string escape" => "query_escape",
        "missing low surrogate" | "invalid low surrogate" | "invalid unicode escape" => {
            "query_unicode"
        }
        "control character in string" => "query_control",
        _ => {
            return msg.strip_prefix("expected ").map_or_else(
                || msg.to_owned(),
                |token| locale.format("query_expected", &[("token", token)]),
            )
        }
    };
    locale.text(key).into()
}

fn io_message(locale: Locale, err: &io::Error) -> String {
    let key = match err.kind() {
        io::ErrorKind::NotFound => "file_missing",
        io::ErrorKind::PermissionDenied => "permission",
        _ => "io_error",
    };
    if let Some(code) = err.raw_os_error() {
        format!("{} (OS {code})", locale.text(key))
    } else {
        format!("{}: {err}", locale.text(key))
    }
}

pub(crate) fn operational(error: &(dyn Error + 'static)) -> String {
    let locale = super::current();
    if locale.english() {
        return error.to_string();
    }
    if let Some(e) = error.downcast_ref::<FileError>() {
        return format!("{}: {}", e.path.display(), operational(e.cause.as_ref()));
    }
    if let Some(e) = error.downcast_ref::<PrismError>() {
        return match e {
            PrismError::Io(e) => io_message(locale, e),
            PrismError::InvalidPageSize => locale.text("invalid_page").into(),
            PrismError::InvalidChunkSize => locale.text("invalid_chunk").into(),
            PrismError::MetalUnavailable => locale.text("metal_missing").into(),
            PrismError::VulkanUnavailable => locale.text("vulkan_missing").into(),
            PrismError::Metal(info) => format!("{} (Metal): {info}", locale.text("backend_error")),
            PrismError::Vulkan(info) => format!("{} (wgpu): {info}", locale.text("backend_error")),
            PrismError::ThreadPool(info)
                if info == "thread limit exceeded"
                    || info.ends_with("exceeds Rayon's thread limit") =>
            {
                format!("{} (--threads)", locale.text("threads_error"))
            }
            PrismError::ThreadPool(info) => format!("{}: {info}", locale.text("threads_error")),
            PrismError::Invariant(info) => format!("{}: {info}", locale.text("invariant")),
            PrismError::QueryParse { column, message } => locale.format(
                "query_error",
                &[
                    ("column", &column.to_string()),
                    ("detail", &query_detail(locale, message)),
                ],
            ),
        };
    }
    if let Some(e) = error.downcast_ref::<io::Error>() {
        return io_message(locale, e);
    }
    if error.is::<std::collections::TryReserveError>() {
        return locale.text("allocation").into();
    }
    match error.to_string().as_str() {
        "GPU engines require a mapped file; use auto or simd for stdin"
        | "GPU engines require a mapped file; use auto or simd for streamed input" => {
            locale.text("stdin_gpu").into()
        }
        "GPU threshold exceeds u64" | "chunk size exceeds address space" => {
            locale.text("size_overflow").into()
        }
        other => format!("{}: {other}", locale.text("operation_failed")),
    }
}
