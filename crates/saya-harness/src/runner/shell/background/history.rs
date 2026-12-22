//! What a run wrote, kept for a surface to read at an offset.
//!
//! The model reads a run with `shell_output`, which takes what is new and
//! clears it; a person looking at a jobs list must read the same run without
//! taking anything from the model, and read it again. So every byte a pump
//! reads is also kept here, in one chronological log of both streams, bounded
//! by [`HISTORY_CAP_BYTES`]: past the cap the oldest lines are dropped and the
//! log's start offset moves up, so an offset a surface holds stays meaningful
//! (a read before the start begins at it and says how many bytes were missed).
//!
//! Bytes are kept raw, in memory only, and leave through [`History::read`],
//! which passes them through the one redaction gate every captured byte
//! passes: the value registry, then `redact()`. A returned window always ends
//! on a line boundary when it can, so a secret is never split by the window.
//! A line is committed when its newline arrives (or when it passes
//! [`LINE_CAP_BYTES`]), so the two streams interleave by line, never mid-line.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use saya_types::redact;

use crate::runner::output::scrub_secrets;

/// The most bytes of one run's output a surface can read back.
pub const HISTORY_CAP_BYTES: usize = 256 * 1024;

/// A line longer than this is committed as it is, cut: it bounds what a stream
/// without newlines can hold back.
const LINE_CAP_BYTES: usize = 8 * 1024;

/// Where a pump hands a run's raw output: the history, once one is attached.
/// Held behind a lock the pump takes around its ring write and its history
/// write together, so attaching one mid-run seeds from the ring without losing
/// or repeating a byte.
pub(crate) type HistorySlot = Arc<Mutex<Option<Arc<History>>>>;

#[derive(Default)]
struct State {
    log: VecDeque<u8>,
    /// The offset of the log's first byte.
    base: u64,
    /// Bytes of each stream waiting for their newline.
    partial: [Vec<u8>; 2],
}

/// The bounded log of one run's output.
pub struct History {
    secrets: Arc<[String]>,
    state: Mutex<State>,
}

/// One read of a history.
pub(crate) struct Window {
    /// The redacted text of the window.
    pub(crate) text: String,
    /// Where the window starts: the request's offset, or the log's start when
    /// the request pointed at bytes already dropped.
    pub(crate) offset: u64,
    /// Where the next read starts.
    pub(crate) next: u64,
    /// The offset past the last byte committed so far.
    pub(crate) end: u64,
    /// How many bytes the request asked for that were already dropped.
    pub(crate) dropped: u64,
}

impl History {
    pub(crate) fn new(secrets: Arc<[String]>) -> Self {
        Self {
            secrets,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `chunk`, read from stdout or stderr.
    pub(crate) fn feed(&self, stderr: bool, chunk: &[u8]) {
        let mut state = self.lock();
        let at = usize::from(stderr);
        state.partial[at].extend_from_slice(chunk);
        if let Some(last) = state.partial[at].iter().rposition(|byte| *byte == b'\n') {
            let lines: Vec<u8> = state.partial[at].drain(..=last).collect();
            state.commit(&lines);
        }
        while state.partial[at].len() >= LINE_CAP_BYTES {
            let cut: Vec<u8> = state.partial[at].drain(..LINE_CAP_BYTES).collect();
            state.commit(&cut);
        }
    }

    /// Keeps what an earlier stream held before this history was attached.
    pub(crate) fn seed(&self, text: &str) {
        let mut state = self.lock();
        let mut bytes = text.as_bytes().to_vec();
        if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
            bytes.push(b'\n');
        }
        state.commit(&bytes);
    }

    /// The run ended: whatever each stream held back is committed.
    pub(crate) fn flush(&self) {
        let mut state = self.lock();
        for at in 0..2 {
            if !state.partial[at].is_empty() {
                let mut rest = std::mem::take(&mut state.partial[at]);
                rest.push(b'\n');
                state.commit(&rest);
            }
        }
    }

    /// Reads at most `limit` bytes from `offset`.
    pub(crate) fn read(&self, offset: u64, limit: usize) -> Window {
        let state = self.lock();
        let end = state.base + state.log.len() as u64;
        let start = offset.clamp(state.base, end);
        let dropped = state.base.saturating_sub(offset);
        let available = usize::try_from(end - start).unwrap_or(usize::MAX);
        let mut take = available.min(limit);
        let from = usize::try_from(start - state.base).unwrap_or(0);
        let mut bytes: Vec<u8> = state.log.iter().skip(from).take(take).copied().collect();
        if take < available {
            // More follows: end on a line when one fits, else on a character.
            let cut = bytes.iter().rposition(|byte| *byte == b'\n').map_or_else(
                || match char_boundary(&bytes) {
                    // Not even one whole character fits: take what there is.
                    0 => bytes.len(),
                    whole => whole,
                },
                |last| last + 1,
            );
            bytes.truncate(cut);
            take = cut;
        }
        let raw = String::from_utf8_lossy(&bytes);
        Window {
            text: redact(&scrub_secrets(&raw, &self.secrets)),
            offset: start,
            next: start + take as u64,
            end,
            dropped,
        }
    }
}

impl State {
    fn commit(&mut self, bytes: &[u8]) {
        self.log.extend(bytes.iter().copied());
        let over = self.log.len().saturating_sub(HISTORY_CAP_BYTES);
        if over == 0 {
            return;
        }
        // Drop the oldest bytes, then on to the next line start (within one
        // line's length) so the log begins on a whole line.
        let mut cut = over;
        let ahead = self
            .log
            .iter()
            .skip(over)
            .take(LINE_CAP_BYTES)
            .position(|byte| *byte == b'\n');
        if let Some(position) = ahead {
            cut += position + 1;
        } else {
            while self
                .log
                .get(cut)
                .is_some_and(|byte| byte & 0b1100_0000 == 0b1000_0000)
            {
                cut += 1;
            }
        }
        let cut = cut.min(self.log.len());
        self.log.drain(..cut);
        self.base += cut as u64;
    }
}

/// The length of the longest prefix of `bytes` that ends on a character.
fn char_boundary(bytes: &[u8]) -> usize {
    match std::str::from_utf8(bytes) {
        Ok(_) => bytes.len(),
        Err(error) => error.valid_up_to(),
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
