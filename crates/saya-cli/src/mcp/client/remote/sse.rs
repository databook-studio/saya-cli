//! A bounded, total Server-Sent Events reader.
//!
//! A remote server may answer one POST with an event stream. The bytes are
//! hostile until proven otherwise, so the parser holds three promises:
//!
//! - **Bounded.** One line and one event's data are each capped; a stream that
//!   never ends a line, or never ends an event, is refused at the cap rather
//!   than buffered.
//! - **Total.** Any byte sequence, split at any boundary, yields the same
//!   events or the same refusal. It never panics and never depends on how the
//!   network cut the chunks — a property the tests check over arbitrary splits.
//! - **Dumb.** Only `data` and `event` fields are read; `id`, `retry` and
//!   comments are ignored, because this client never resumes a stream.
//!
//! Events whose type is not `message` (or absent) are dropped: the reply this
//! client waits for is always a message.

/// Why a stream was refused.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum SseError {
    /// A line or an event's data passed the cap.
    Oversized,
}

#[derive(Default)]
pub(super) struct SseParser {
    cap: usize,
    line: Vec<u8>,
    data: Vec<u8>,
    has_data: bool,
    kind: Vec<u8>,
    skip_lf: bool,
}

/// Longest event type kept; a longer one is simply not `message`.
const MAX_KIND: usize = 64;

impl SseParser {
    /// A parser whose events carry at most `cap` bytes of data.
    pub(super) fn new(cap: usize) -> Self {
        Self {
            cap,
            ..Self::default()
        }
    }

    /// Feeds one chunk and returns the events it completed, in order.
    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>, SseError> {
        let mut events = Vec::new();
        for &byte in chunk {
            if self.skip_lf {
                self.skip_lf = false;
                if byte == b'\n' {
                    continue;
                }
            }
            match byte {
                b'\n' => self.end_line(&mut events)?,
                b'\r' => {
                    self.end_line(&mut events)?;
                    self.skip_lf = true;
                }
                other => {
                    if self.line.len() >= self.cap.saturating_add(MAX_KIND) {
                        return Err(SseError::Oversized);
                    }
                    self.line.push(other);
                }
            }
        }
        Ok(events)
    }

    /// The stream ended: a last line with no terminator still counts.
    pub(super) fn finish(&mut self) -> Result<Vec<Vec<u8>>, SseError> {
        let mut events = Vec::new();
        if !self.line.is_empty() {
            self.end_line(&mut events)?;
        }
        self.dispatch(&mut events);
        Ok(events)
    }

    fn end_line(&mut self, events: &mut Vec<Vec<u8>>) -> Result<(), SseError> {
        let line = std::mem::take(&mut self.line);
        if line.is_empty() {
            self.dispatch(events);
            return Ok(());
        }
        if line.first() == Some(&b':') {
            return Ok(());
        }
        let (field, value) = match line.iter().position(|b| *b == b':') {
            Some(at) => {
                let value = &line[at + 1..];
                (&line[..at], value.strip_prefix(b" ").unwrap_or(value))
            }
            None => (&line[..], &b""[..]),
        };
        match field {
            b"data" => {
                if self.data.len() + value.len() + 1 > self.cap.saturating_add(1) {
                    return Err(SseError::Oversized);
                }
                self.data.extend_from_slice(value);
                self.data.push(b'\n');
                self.has_data = true;
            }
            b"event" => {
                self.kind = if value.len() <= MAX_KIND {
                    value.to_vec()
                } else {
                    b"?".to_vec()
                };
            }
            _ => {}
        }
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<Vec<u8>>) {
        let kind = std::mem::take(&mut self.kind);
        let mut data = std::mem::take(&mut self.data);
        if !std::mem::take(&mut self.has_data) {
            return;
        }
        data.pop();
        if kind.is_empty() || kind == b"message" {
            events.push(data);
        }
    }
}
