//! The running work of the run this line is on, for the commands that list,
//! start and stop it: `/work`, `/bg` and `/stop` on the line surface.
//!
//! The words are [`crate::chat::RunWork`]'s: the line adds only the runtime to
//! block on and the "no run open" answer.

use super::LineChat;
use crate::chat::{RunWork, Work};
use crate::slash::StopTarget;

impl LineChat {
    fn work(&self) -> Option<RunWork> {
        self.lock().work()
    }

    /// `/work`: the rows, printed.
    pub(crate) fn work_listing(&self) -> String {
        match self.work() {
            Some(work) => self.runtime.block_on(work.listing()),
            None => crate::chat::ops_work::NOTHING_RUNNING.to_owned(),
        }
    }

    /// `/bg <task>`: a read-only explore helper in the background.
    pub(crate) fn work_start(&self, task: &str) -> Result<String, String> {
        match self.work() {
            Some(work) => self.runtime.block_on(work.start(task)),
            None => Err(crate::chat::ops_work::NOT_HERE.to_owned()),
        }
    }

    /// `/stop <id|all>`: background helpers stopped.
    pub(crate) fn work_stop(&self, target: &StopTarget) -> Result<String, String> {
        match self.work() {
            Some(work) => work.stop(target),
            None => Err(crate::chat::ops_work::NO_RUN.to_owned()),
        }
    }
}
