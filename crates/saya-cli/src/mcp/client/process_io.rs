//! Reading a server's pipes with a ceiling on what is held.

use std::io::{BufRead, BufReader, Read};
use std::process::ChildStdout;
use std::sync::{Arc, Mutex};

use super::bounds::{MAX_FRAME_BYTES, MAX_STDERR_BYTES};

/// One line the reader thread produced.
pub(super) enum Line {
    /// A complete frame, without its terminator.
    Frame(Vec<u8>),
    /// A line longer than the frame ceiling; its bytes were discarded.
    Oversized,
    /// stdout reached end of file: the server is gone.
    Closed,
}

/// Reads complete frames until the pipe closes. A line longer than the ceiling
/// has its bytes discarded as they arrive and is reported once, so memory
/// stays at the cap whatever the server sends.
pub(super) fn read_frames(stdout: ChildStdout, send: impl Fn(Line) -> bool) {
    let mut reader = BufReader::new(stdout);
    loop {
        match read_bounded_line(&mut reader, MAX_FRAME_BYTES) {
            Ok(Some(line)) => {
                if !send(Line::Frame(line)) {
                    return;
                }
            }
            Ok(None) => {
                send(Line::Closed);
                return;
            }
            Err(LineError::Oversized) => {
                if !send(Line::Oversized) {
                    return;
                }
            }
            Err(LineError::Io) => {
                send(Line::Closed);
                return;
            }
        }
    }
}

enum LineError {
    /// The line was longer than the cap; it has been discarded whole.
    Oversized,
    /// The pipe failed.
    Io,
}

/// One `\n`-terminated line, capped at `cap` bytes. `Ok(None)` is end of file
/// on a clean boundary. A line at the cap is still delivered: the cap bounds
/// the frame, and a frame of exactly `cap` bytes is one the transport can
/// carry.
fn read_bounded_line<R: BufRead>(reader: &mut R, cap: usize) -> Result<Option<Vec<u8>>, LineError> {
    let mut line = Vec::new();
    let mut oversized = false;
    loop {
        let available = match reader.fill_buf() {
            Ok(bytes) => bytes,
            Err(_) => return Err(LineError::Io),
        };
        if available.is_empty() {
            return if oversized {
                Err(LineError::Oversized)
            } else if line.is_empty() {
                Ok(None)
            } else {
                Ok(Some(line))
            };
        }
        match available.iter().position(|byte| *byte == b'\n') {
            Some(index) => {
                let (head, _) = available.split_at(index);
                if !oversized {
                    if line.len() + head.len() > cap {
                        oversized = true;
                    } else {
                        line.extend_from_slice(head);
                    }
                }
                // Consume the newline as well, so the next call starts on the
                // next line either way.
                reader.consume(index + 1);
                return if oversized {
                    Err(LineError::Oversized)
                } else {
                    Ok(Some(line))
                };
            }
            None => {
                let taken = available.len();
                if !oversized {
                    if line.len() + taken > cap {
                        oversized = true;
                    } else {
                        line.extend_from_slice(available);
                    }
                }
                reader.consume(taken);
            }
        }
    }
}

/// Drains a server's stderr into a bounded tail. The whole stream is read —
/// a full pipe would block the server — and only the last
/// [`MAX_STDERR_BYTES`] are kept.
pub(super) fn drain_stderr<R: Read>(mut stderr: R, retained: Arc<Mutex<Vec<u8>>>) {
    let mut chunk = [0u8; 4096];
    loop {
        match stderr.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(read) => {
                let mut tail = retained
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                tail.extend_from_slice(&chunk[..read]);
                let excess = tail.len().saturating_sub(MAX_STDERR_BYTES);
                if excess > 0 {
                    tail.drain(..excess);
                }
            }
        }
    }
}
