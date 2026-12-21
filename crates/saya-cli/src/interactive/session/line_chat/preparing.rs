//! The run a line session composed ahead of its first line, split from the
//! session's [`super`] glue.

use super::Begun;

/// One word for a prepare that could not be waited for, and one for a session
/// whose prepare never started: the first line states either in its own turn.
const PREPARE_LOST: &str = "the session's run could not be prepared: the prepare ended \
     without answering";
const PREPARE_UNSTARTED: &str = "the session's run could not be prepared: no prepare was \
     started";

/// The run a line session composed ahead of its first line.
pub(crate) struct Preparing {
    worker: Option<std::thread::JoinHandle<Result<Begun, String>>>,
}

impl Preparing {
    /// A handle over the thread composing the run.
    pub(super) fn new(worker: std::thread::JoinHandle<Result<Begun, String>>) -> Self {
        Self {
            worker: Some(worker),
        }
    }

    /// Waits for the composition and hands the session back: the run it opened,
    /// or the error the first line states exactly as it would have.
    pub(crate) fn adopt(mut self) -> Result<Begun, String> {
        match self.worker.take() {
            Some(worker) => worker
                .join()
                .unwrap_or_else(|_| Err(PREPARE_LOST.to_owned())),
            None => Err(PREPARE_UNSTARTED.to_owned()),
        }
    }

    /// Ends a prepare no line adopted — a slash command made the run stale, or
    /// no line ever came: the run it composed is closed and its job ended, so
    /// nothing is left working, no folder is left held and no job is left
    /// recorded for a session that has said nothing.
    pub(crate) fn abandon(mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        if let Ok(Begun::Open { chat, .. }) = worker.join().unwrap_or_else(|_| {
            Ok(Begun::Refused {
                sentence: PREPARE_LOST.to_owned(),
            })
        }) {
            chat.end_prepared_run();
        }
    }
}
