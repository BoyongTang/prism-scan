//! Keep plain regular files mapped and decode compressed sources incrementally.
//! Probing and mapping use the same open file so log rotation cannot switch the
//! data between the two operations.
use super::i18n::FileError;
use prism_core::{MmapFile, PrismError};
use std::{
    fs::File,
    io::{self, BufReader, Cursor, Read},
    path::{Path, PathBuf},
};

pub(super) enum Input {
    Mapped(MmapFile),
    Stream {
        reader: Box<dyn Read + Send>,
        source: &'static str,
        regular_file: bool,
    },
}

#[derive(Clone, Copy)]
enum Compression {
    Gzip,
    Zstd,
}

const GZIP: &[u8] = &[0x1f, 0x8b];
const ZSTD: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd];

impl Compression {
    fn extension(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("gz") || ext.eq_ignore_ascii_case("gzip") {
            Some(Self::Gzip)
        } else if ext.eq_ignore_ascii_case("zst") || ext.eq_ignore_ascii_case("zstd") {
            Some(Self::Zstd)
        } else {
            None
        }
    }

    fn decode(self, reader: impl Read + Send + 'static, regular_file: bool) -> io::Result<Input> {
        let buffered = BufReader::with_capacity(64 * 1024, reader);
        let (source, reader): (_, Box<dyn Read + Send>) = match self {
            Self::Gzip => (
                "gzip",
                Box::new(flate2::bufread::MultiGzDecoder::new(buffered)),
            ),
            Self::Zstd => ("zstd", Box::new(zstd::Decoder::with_buffer(buffered)?)),
        };
        Ok(Input::Stream {
            reader,
            source,
            regular_file,
        })
    }
}

/// Read at most four bytes, stopping at the first unambiguous prefix even if
/// the producer leaves a pipe open. Replay every byte to stream decoders.
fn sniff(reader: &mut impl Read) -> io::Result<(Option<Compression>, Vec<u8>)> {
    let mut bytes = [0; 4];
    let mut len = 0;
    while len < bytes.len() {
        match reader.read(&mut bytes[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
        let prefix = &bytes[..len];
        if prefix.starts_with(GZIP) {
            return Ok((Some(Compression::Gzip), prefix.to_vec()));
        }
        // A standard Zstandard archive can begin with a skippable frame.
        let skippable = [bytes[0], 0x2a, 0x4d, 0x18];
        let could_skip = (0x50..=0x5f).contains(&bytes[0]) && skippable.starts_with(prefix);
        if prefix == ZSTD || (could_skip && len == 4) {
            return Ok((Some(Compression::Zstd), prefix.to_vec()));
        }
        if !GZIP.starts_with(prefix) && !ZSTD.starts_with(prefix) && !could_skip {
            break;
        }
    }
    Ok((None, bytes[..len].to_vec()))
}

impl Input {
    pub fn open(path: &Path) -> Result<Self, PrismError> {
        if path == Path::new("-") {
            return Ok(Self::stream(io::stdin(), "stdin")?);
        }
        let mut file = File::open(path)?;
        let regular_file = file.metadata()?.is_file();
        if let Some(codec) = Compression::extension(path) {
            return Ok(codec.decode(file, regular_file)?);
        }
        if !regular_file {
            return Ok(Self::stream(file, "stream")?);
        }
        let (codec, prefix) = sniff(&mut file)?;
        if let Some(codec) = codec {
            return Ok(codec.decode(Cursor::new(prefix).chain(file), true)?);
        }
        let mmap = MmapFile::from_file(&file)?;
        mmap.advise_sequential();
        Ok(Self::Mapped(mmap))
    }

    fn stream(mut reader: impl Read + Send + 'static, source: &'static str) -> io::Result<Self> {
        let (codec, prefix) = sniff(&mut reader)?;
        let reader = Cursor::new(prefix).chain(reader);
        match codec {
            Some(codec) => codec.decode(reader, false),
            None => Ok(Self::Stream {
                reader: Box::new(reader),
                source,
                regular_file: false,
            }),
        }
    }
}

pub(super) fn stream_reason(source: &'static str) -> &'static str {
    match source {
        "stdin" => "stdin stream with CPU workers",
        "stream" => "input stream with CPU workers",
        _ => "compressed stream with CPU workers",
    }
}

/// The shell may supply an expanded list (Unix) or pass a wildcard literally
/// (Windows or a quoted pattern). An existing literal filename takes priority.
pub(super) fn is_pattern(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|text| text.contains(['*', '?', '[']))
        && !path.exists()
}

pub(super) fn paths(args: &[PathBuf]) -> impl Iterator<Item = PathResult> + '_ {
    args.iter().map(PathBuf::as_path).flat_map(expand)
}

type PathResult = Result<PathBuf, FileError>;

fn expand(path: &Path) -> Box<dyn Iterator<Item = PathResult> + '_> {
    if !is_pattern(path) {
        return Box::new(std::iter::once(Ok(path.to_owned())));
    }
    let options = glob::MatchOptions {
        case_sensitive: !cfg!(windows),
        require_literal_leading_dot: !cfg!(windows),
        require_literal_separator: true,
    };
    match glob::glob_with(path.to_str().expect("checked by is_pattern"), options) {
        Ok(paths) => {
            let mut matches = paths
                .map(|r| {
                    r.map_err(|e| {
                        let failed_path = e.path().to_owned();
                        FileError::new(&failed_path, io::Error::from(e))
                    })
                })
                .peekable();
            if matches.peek().is_none() {
                Box::new(std::iter::once(Err(FileError::new(
                    path,
                    io::Error::from(io::ErrorKind::NotFound),
                ))))
            } else {
                Box::new(matches)
            }
        }
        Err(e) => Box::new(std::iter::once(Err(FileError::new(path, e)))),
    }
}
