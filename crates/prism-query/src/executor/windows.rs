//! Finite sources borrow storage from a session. An owned stdin reader can
//! outlive the consumer on a broken pipe, so it owns its buffers instead.
use super::{ConsumeWindow, WINDOW_BYTES};
use prism_core::PrismError;
use std::io::{self, Read};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

type Filled<B> = io::Result<(B, usize)>;

struct ReaderQueue<B> {
    recycle: Receiver<B>,
    ready: SyncSender<Filled<B>>,
}

struct ConsumerQueue<B> {
    release: SyncSender<B>,
    filled: Receiver<Filled<B>>,
}

fn double_buffers<B>(buffers: [B; 2]) -> (ReaderQueue<B>, ConsumerQueue<B>) {
    let (release, recycle) = sync_channel(2);
    let (ready, filled) = sync_channel(1);
    for buf in buffers {
        release.send(buf).expect("live reader channel");
    }
    (
        ReaderQueue { recycle, ready },
        ConsumerQueue { release, filled },
    )
}

// Report both the decoded prefix and any subsequent error. The consumer
// may satisfy --limit from that prefix before a damaged frame is needed.
fn read_window(input: &mut impl Read, buf: &mut [u8]) -> (usize, io::Result<()>) {
    let mut len = 0;
    while len < buf.len() {
        match input.read(&mut buf[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return (len, Err(e)),
        }
    }
    (len, Ok(()))
}

impl<B: AsMut<[u8]>> ReaderQueue<B> {
    fn fill(self, mut input: impl Read, mut target: usize, mut prefilled: usize) {
        while let Ok(mut buf) = self.recycle.recv() {
            let start = std::mem::take(&mut prefilled);
            let (n, result) = read_window(&mut input, &mut buf.as_mut()[start..target]);
            let len = start + n;
            if len != 0 && self.ready.send(Ok((buf, len))).is_err() {
                break;
            }
            if let Err(e) = result {
                let _ = self.ready.send(Err(e));
                break;
            }
            if len < target {
                break;
            }
            target = (target * 2).min(WINDOW_BYTES);
        }
    }
}

impl<B: AsRef<[u8]>> ConsumerQueue<B> {
    fn drain(self, consume: &mut ConsumeWindow<'_>) -> Result<(), PrismError> {
        for result in self.filled {
            let (buf, len) = result?;
            if !consume(&buf.as_ref()[..len])? {
                break;
            }
            let _ = self.release.send(buf);
        }
        Ok(())
    }
}

/// Lazily allocated decoded windows shared by successive finite files.
/// No file offsets, EOF state, escape bits or row references survive a call.
#[derive(Default)]
pub struct StreamBuffers {
    first: Option<Vec<u8>>,
    second: Option<Vec<u8>>,
}

impl StreamBuffers {
    pub(super) fn run(
        &mut self,
        mut input: impl Read + Send,
        first_window: usize,
        consume: &mut ConsumeWindow<'_>,
    ) -> Result<(), PrismError> {
        let first = self.first.get_or_insert_with(|| vec![0; WINDOW_BYTES]);
        // For a full scan the consumer needs the entire first window anyway.
        // A short file can finish here, without a thread, queues or second
        // buffer. Limited queries keep progressive background decoding.
        let mut prefilled = 0;
        if first_window == WINDOW_BYTES {
            let (len, result) = read_window(&mut input, first);
            if len < WINDOW_BYTES {
                if len > 0 && !consume(&first[..len])? {
                    return Ok(());
                }
                return result.map_err(PrismError::from);
            }
            prefilled = len;
        }
        let second = self.second.get_or_insert_with(|| vec![0; WINDOW_BYTES]);
        let (reader, consumer) = double_buffers([first.as_mut_slice(), second.as_mut_slice()]);
        // Dropping both channels cancels a blocked producer on early return.
        // The scoped borrow ends even on cancellation or a decoding error.
        std::thread::scope(|scope| {
            scope.spawn(move || reader.fill(input, first_window, prefilled));
            consumer.drain(consume)
        })
    }

    /// Deliver decoded bytes in order without retaining references into them.
    pub fn for_each(
        &mut self,
        input: impl Read + Send,
        mut consume: impl FnMut(&[u8]) -> Result<(), PrismError>,
    ) -> Result<(), PrismError> {
        self.run(input, WINDOW_BYTES, &mut |data| {
            consume(data)?;
            Ok(true)
        })
    }
}

/// One-shot stream reader. Reuse StreamBuffers for a sequence of files.
pub fn stream_windows(
    input: impl Read + Send,
    consume: impl FnMut(&[u8]) -> Result<(), PrismError>,
) -> Result<(), PrismError> {
    StreamBuffers::default().for_each(input, consume)
}

/// On an output error a blocked stdin reader must not delay CLI exit.
pub(super) fn owned_windows(
    input: impl Read + Send + 'static,
    consume: &mut ConsumeWindow<'_>,
) -> Result<(), PrismError> {
    let (reader, consumer) = double_buffers(std::array::from_fn(|_| vec![0u8; WINDOW_BYTES]));
    let handle = std::thread::Builder::new()
        .name("prism-stdin".into())
        .spawn(move || reader.fill(input, WINDOW_BYTES, 0))?;
    consumer.drain(consume)?;
    handle
        .join()
        .map_err(|_| PrismError::Invariant("stdin reader panicked"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_files_use_one_allocation_and_large_files_reuse_both_slots() {
        let mut buffers = StreamBuffers::default();
        buffers
            .for_each(&b"one"[..], |b| {
                assert_eq!(b, b"one");
                Ok(())
            })
            .unwrap();
        let first = buffers.first.as_ref().unwrap().as_ptr();
        assert!(buffers.second.is_none());
        for (len, marker) in [
            (0, 0u8),
            (WINDOW_BYTES - 1, 1),
            (WINDOW_BYTES, 2),
            (WINDOW_BYTES + 1, 3),
            (2 * WINDOW_BYTES + 19, 4),
            (7, 5),
        ] {
            let second = buffers.second.as_ref().map(Vec::as_ptr);
            let mut seen = 0;
            buffers
                .for_each(io::repeat(marker).take(len as u64), |b| {
                    assert_eq!(b.len(), (len - seen).min(WINDOW_BYTES));
                    assert!(b.iter().all(|&v| v == marker));
                    seen += b.len();
                    Ok(())
                })
                .unwrap();
            assert_eq!(seen, len);
            assert_eq!(buffers.first.as_ref().unwrap().as_ptr(), first);
            if let Some(ptr) = second {
                assert_eq!(buffers.second.as_ref().unwrap().as_ptr(), ptr);
            } else {
                assert_eq!(buffers.second.is_some(), len >= WINDOW_BYTES);
            }
        }
    }

    #[test]
    fn early_exit_and_write_failure_leave_both_borrowed_buffers_reusable() {
        let mut buffers = StreamBuffers::default();
        for fail in [true, false] {
            let result = buffers.run(io::repeat(3), 64 * 1024, &mut |_| {
                if fail {
                    Err(io::Error::from(io::ErrorKind::BrokenPipe).into())
                } else {
                    Ok(false)
                }
            });
            assert_eq!(result.is_err(), fail);
            let mut data = Vec::new();
            buffers
                .for_each(&b"fresh"[..], |b| {
                    data.extend_from_slice(b);
                    Ok(())
                })
                .unwrap();
            assert_eq!(data, b"fresh");
        }
    }
}
