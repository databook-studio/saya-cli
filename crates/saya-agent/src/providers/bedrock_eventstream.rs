//! The AWS binary event-stream decoder Bedrock streams answer with.
//!
//! A frame is a 12-byte prelude (total length, header length, CRC32 of those
//! eight bytes), typed headers, a payload, and a CRC32 over everything before
//! it. The prelude is checked as soon as it arrives, so a hostile length is
//! refused before any body is buffered. Bounds: the frame size, the header
//! count, the header block, and the total bytes taken from one response.

use crate::ProviderError;

/// The largest frame accepted, prelude and CRC included.
pub(super) const MAX_FRAME_BYTES: usize = 1024 * 1024;
/// The most headers one frame may carry.
pub(super) const MAX_HEADERS: usize = 32;
/// The largest header block accepted.
pub(super) const MAX_HEADER_BYTES: usize = 16 * 1024;
/// The most wire bytes read from one response. Frames carry a few dozen bytes
/// of framing around each small delta, so this sits above the content bound.
pub(super) const MAX_WIRE_BYTES: usize = 16 * 1024 * 1024;

const PRELUDE: usize = 12;
const TRAILER: usize = 4;

/// One decoded frame. Only the routing headers are kept.
pub(super) struct Frame {
    pub(super) message_type: Option<String>,
    pub(super) event_type: Option<String>,
    pub(super) exception_type: Option<String>,
    pub(super) payload: Vec<u8>,
}

pub(super) struct Decoder {
    buffer: Vec<u8>,
    start: usize,
    taken: usize,
    limit: usize,
}

impl Decoder {
    pub(super) fn new() -> Self {
        Self::with_total_limit(MAX_WIRE_BYTES)
    }

    pub(super) fn with_total_limit(limit: usize) -> Self {
        Self {
            buffer: Vec::new(),
            start: 0,
            taken: 0,
            limit,
        }
    }

    /// Takes a chunk off the wire, counting it against the total bound.
    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<(), ProviderError> {
        self.taken = self.taken.saturating_add(chunk.len());
        if self.taken > self.limit {
            return Err(ProviderError::Request(
                "provider stream exceeded size limit".into(),
            ));
        }
        if self.start > 0 {
            self.buffer.drain(..self.start);
            self.start = 0;
        }
        self.buffer.extend_from_slice(chunk);
        Ok(())
    }

    /// No bytes of a frame are waiting: a clean place for a stream to end.
    pub(super) fn is_empty(&self) -> bool {
        self.start == self.buffer.len()
    }

    /// The next complete frame, `None` while more bytes are needed.
    pub(super) fn next_frame(&mut self) -> Result<Option<Frame>, ProviderError> {
        let pending = &self.buffer[self.start..];
        if pending.len() < PRELUDE {
            return Ok(None);
        }
        let total = be32(&pending[0..4]);
        let headers = be32(&pending[4..8]);
        if crc32fast::hash(&pending[..8]) != be32(&pending[8..12]) as u32 {
            return Err(ProviderError::InvalidResponse);
        }
        let minimum = PRELUDE + TRAILER;
        if total < minimum
            || total > MAX_FRAME_BYTES
            || headers > MAX_HEADER_BYTES
            || headers > total - minimum
        {
            return Err(ProviderError::InvalidResponse);
        }
        if pending.len() < total {
            return Ok(None);
        }
        let frame = &pending[..total];
        if crc32fast::hash(&frame[..total - TRAILER]) != be32(&frame[total - TRAILER..]) as u32 {
            return Err(ProviderError::InvalidResponse);
        }
        let decoded = decode(
            &frame[PRELUDE..PRELUDE + headers],
            &frame[PRELUDE + headers..total - TRAILER],
        )?;
        self.start += total;
        Ok(Some(decoded))
    }
}

fn be32(bytes: &[u8]) -> usize {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

fn decode(mut block: &[u8], payload: &[u8]) -> Result<Frame, ProviderError> {
    let mut frame = Frame {
        message_type: None,
        event_type: None,
        exception_type: None,
        payload: payload.to_vec(),
    };
    let mut count = 0;
    while !block.is_empty() {
        count += 1;
        if count > MAX_HEADERS {
            return Err(ProviderError::InvalidResponse);
        }
        let name_len = usize::from(block[0]);
        let name = take(&mut block, 1, name_len)?;
        let kind = take(&mut block, 0, 1)?[0];
        let value = match kind {
            0 | 1 => &[][..],
            2 => take(&mut block, 0, 1)?,
            3 => take(&mut block, 0, 2)?,
            4 => take(&mut block, 0, 4)?,
            5 | 8 => take(&mut block, 0, 8)?,
            6 | 7 => {
                let len = take(&mut block, 0, 2)?;
                take(
                    &mut block,
                    0,
                    usize::from(u16::from_be_bytes([len[0], len[1]])),
                )?
            }
            9 => take(&mut block, 0, 16)?,
            _ => return Err(ProviderError::InvalidResponse),
        };
        let slot = match name {
            b":message-type" => &mut frame.message_type,
            b":event-type" => &mut frame.event_type,
            b":exception-type" => &mut frame.exception_type,
            _ => continue,
        };
        if kind != 7 {
            return Err(ProviderError::InvalidResponse);
        }
        *slot =
            Some(String::from_utf8(value.to_vec()).map_err(|_| ProviderError::InvalidResponse)?);
    }
    Ok(frame)
}

/// Splits `skip + len` bytes off the front of `block`, returning the last
/// `len`; a header that claims more than the block holds is refused.
fn take<'a>(block: &mut &'a [u8], skip: usize, len: usize) -> Result<&'a [u8], ProviderError> {
    let end = skip.checked_add(len).filter(|end| *end <= block.len());
    let Some(end) = end else {
        return Err(ProviderError::InvalidResponse);
    };
    let (head, rest) = block.split_at(end);
    *block = rest;
    Ok(&head[skip..])
}
