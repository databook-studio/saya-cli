//! What a background run's pumps feed: the unread rings the model reads, and
//! the history a surface reads, behind one slot.

use std::{
    sync::{Arc, PoisonError},
    time::Duration,
};

use super::{
    output::OutputRing,
    shell::{History, HistorySlot},
};

/// The sink a background run attaches to each pump: every raw block the pump
/// reads is pushed straight into the run's unread ring, which a later read
/// drains, and into the run's history when one is attached. The ring and the
/// history take the block together, under the slot's lock, so a history
/// attached mid-run (a foreground call that moved to the background) seeds
/// from the ring without a byte lost or repeated. The ring is the whole
/// record the model reads, so the two sink finalisers only settle the history.
pub(crate) struct UnreadSink {
    pub(crate) ring: Arc<OutputRing>,
    pub(crate) history: HistorySlot,
    pub(crate) stderr: bool,
}

impl crate::proc::RawChunkSink for UnreadSink {
    fn observe(&self, chunk: &[u8], _secrets: &[String]) {
        let slot = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        self.ring.push(chunk);
        if let Some(history) = slot.as_ref() {
            history.feed(self.stderr, chunk);
        }
    }

    fn finish(&self, _secrets: &[String]) {
        self.settle();
    }

    fn finish_bounded(&self, _deadline: Duration) {
        self.settle();
    }
}

impl UnreadSink {
    fn settle(&self) {
        let slot = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(history) = slot.as_ref() {
            history.flush();
        }
    }
}

/// A run's unread pair — the two rings a background child's pumps feed, each
/// bounded by the same per-stream cap a joined capture honours — and the slot
/// its history is attached through.
#[derive(Clone)]
pub(crate) struct Unread {
    pub(crate) out: Arc<OutputRing>,
    pub(crate) err: Arc<OutputRing>,
    pub(crate) history: HistorySlot,
}

impl Unread {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            out: Arc::new(OutputRing::new(cap)),
            err: Arc::new(OutputRing::new(cap)),
            history: HistorySlot::default(),
        }
    }

    /// The two sinks a run's pumps are given.
    pub(crate) fn sinks(&self) -> crate::proc::OutputSinks {
        let sink = |ring: &Arc<OutputRing>, stderr| {
            Arc::new(UnreadSink {
                ring: Arc::clone(ring),
                history: Arc::clone(&self.history),
                stderr,
            }) as Arc<dyn crate::proc::RawChunkSink>
        };
        crate::proc::OutputSinks {
            stdout: Some(sink(&self.out, false)),
            stderr: Some(sink(&self.err, true)),
        }
    }

    /// Attaches the history of a run whose output so far is in the rings:
    /// seeded from them, then fed by every block after.
    pub(crate) fn attach(&self, history: Arc<History>) {
        let mut slot = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        history.seed(&self.out.snapshot().0);
        history.seed(&self.err.snapshot().0);
        *slot = Some(history);
    }

    /// Attaches an empty history from the first byte: a run started in the
    /// background.
    pub(crate) fn attach_empty(&self, secrets: Arc<[String]>) {
        *self.history.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Arc::new(History::new(secrets)));
    }

    /// The attached history, when there is one.
    pub(crate) fn history(&self) -> Option<Arc<History>> {
        self.history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
