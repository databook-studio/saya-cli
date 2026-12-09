//! The surface's end of the run's background helpers: the rows the registry
//! states, read once per look and handed to the loop only when they changed,
//! and the stop the drawer's `x` asks for.
//!
//! Nothing here keeps a second list. The words of a row are the registry's
//! (`HelperRow::facts`), the stop is the one `/stop` runs, and the front only
//! holds the run's work and the last list it handed on, so an idle surface
//! sends nothing.

use std::sync::{Arc, MutexGuard, PoisonError};

use super::direct::DirectOutcome;
use super::jobs::JobReport;
use super::msg::Worker;
use super::run_front::Forward;
use super::view::jobs::{Job, Kind, State};
use crate::chat::Work;
use crate::commands::coding::{HelperRow, HelperState};
use crate::slash::StopTarget;

/// What `/bg`, `/stop` and `/work` say before the run they act on is open.
pub(super) const NO_RUN_YET: &str =
    "the session's run is not open yet: send a message first, then use /bg, /stop or /work";

/// What the front holds of the run's background helpers.
#[derive(Default)]
pub(super) struct Helpers {
    /// The run's work: replaced when a rollover composes a new run.
    work: Option<Arc<dyn Work>>,
    /// The list last handed to the loop. `None` until the first look at a run,
    /// so a new run with no helper still clears the old one's rows.
    last: Option<Vec<Job>>,
}

/// One registry row as the drawer lists it: the registry's own words, and the
/// state the drawer draws them under.
pub(super) fn job_of(row: &HelperRow) -> Job {
    let state = match row.state {
        HelperState::Running => State::Running,
        // Waiting on the operator is the drawer's paused row: ⏸.
        HelperState::Waiting => State::Paused,
        HelperState::Done { .. } | HelperState::Written { .. } => State::Finished,
        HelperState::Stopped => State::Stopped,
        HelperState::Failed { .. } => State::Failed,
    };
    Job {
        id: row.id.clone(),
        kind: Kind::Helper,
        state,
        summary: row.facts(),
        result: row.summary.clone(),
        ..Job::default()
    }
}

impl Forward {
    fn helpers(&self) -> MutexGuard<'_, Helpers> {
        self.helpers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the work of the run the session is on now, and forgets the list
    /// the old run's work stated.
    pub(crate) fn take_work(&self, work: Arc<dyn Work>) {
        let mut held = self.helpers();
        held.work = Some(work);
        held.last = None;
    }

    /// The run's work, for the commands that start and stop helpers.
    pub(crate) fn work(&self) -> Option<Arc<dyn Work>> {
        self.helpers().work.clone()
    }

    /// One look at the registry: the rows as the drawer lists them, handed to
    /// the loop when they are not the ones it already has.
    pub(super) fn look_at_helpers(&self) {
        let list = {
            let mut held = self.helpers();
            let Some(work) = held.work.clone() else {
                return;
            };
            let list: Vec<Job> = work.rows().iter().map(job_of).collect();
            if held.last.as_ref() == Some(&list) {
                return;
            }
            held.last = Some(list.clone());
            list
        };
        self.deliver(Worker {
            job: Some(JobReport::Helpers(list)),
            ..Worker::default()
        });
    }

    /// Stops the background helper this id names. False when none such runs,
    /// so the caller can try the jobs' own panel.
    pub(crate) fn stop_helper(&self, id: &str) -> bool {
        self.work()
            .is_some_and(|work| work.stop(&StopTarget::Helper(id.to_owned())).is_ok())
    }
}

impl Forward {
    /// Says `words` where a command's answer lands: a notice, or the refusal.
    fn say_result(&self, words: Result<String, String>) {
        match words {
            Ok(words) => self.note(words),
            Err(words) => self.deliver(Worker {
                direct: Some(DirectOutcome::Error(words)),
                ..Worker::default()
            }),
        }
    }

    /// `/bg <task>`: the run's one start operation, off the loop's thread. Its
    /// words land in the transcript when it answers.
    pub(crate) fn start_helper(self: &Arc<Self>, task: String) {
        let Some(work) = self.work() else {
            return self.say_result(Err(NO_RUN_YET.to_owned()));
        };
        let front = Arc::clone(self);
        tokio::spawn(async move { front.say_result(work.start(&task).await) });
    }

    /// `/stop <id|all>`: the run's one stop operation. A stopped helper says
    /// "stopped by user" itself once it has ended.
    pub(crate) fn stop_helpers(&self, target: &StopTarget) {
        match self.work() {
            Some(work) => self.say_result(work.stop(target)),
            None => self.say_result(Err(NO_RUN_YET.to_owned())),
        }
    }

    /// `/work` as words: the one listing the line surface prints.
    pub(crate) fn list_work(self: &Arc<Self>) {
        let Some(work) = self.work() else {
            return self.say_result(Err(NO_RUN_YET.to_owned()));
        };
        let front = Arc::clone(self);
        tokio::spawn(async move { front.say_result(Ok(work.listing().await)) });
    }
}

/// The run's work and the id of the background helper that asked.
pub(super) type HelperAsk = (Arc<dyn Work>, String);

/// A helper's row says it waits on the operator for as long as this lives.
pub(super) struct Waiting {
    work: Arc<dyn Work>,
    id: String,
}

impl Waiting {
    pub(super) fn begin(work: Arc<dyn Work>, id: String) -> Self {
        work.note_waiting(&id, true);
        Self { work, id }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.work.note_waiting(&self.id, false);
    }
}

impl Forward {
    /// The question as the card shows it: when a background helper asks, its
    /// id travels with it and the card names it (`helper-2: run a shell
    /// command`). Any other asker's question is returned as it came.
    pub(super) fn tag_background(
        &self,
        question: &crate::chat::Question,
    ) -> (crate::chat::Question, Option<HelperAsk>) {
        let mut tagged = question.clone();
        let Some(work) = self.work() else {
            return (tagged, None);
        };
        let Some((id, subject)) = crate::chat::ops_work::background_subject(&question.caller)
        else {
            return (tagged, None);
        };
        if !work.is_background(&id) {
            return (tagged, None);
        }
        tagged.caller = subject;
        tagged.background = Some(id.clone());
        (tagged, Some((work, id)))
    }
}

/// How often an ask checks that its background helper still works.
const HELPER_CHECK: std::time::Duration = std::time::Duration::from_millis(50);

impl Forward {
    /// The answer the card gives the ask `id`. A helper that ends (stopped by
    /// the user, by quit, or on its own) withdraws the call it waited on: the
    /// ask resolves denied and nothing is left waiting for a later answer.
    pub(super) async fn await_answer(
        &self,
        answer: tokio::sync::oneshot::Receiver<crate::agent::tools::consent::Answer>,
        id: u64,
        helper: Option<HelperAsk>,
    ) -> crate::agent::tools::consent::Answer {
        let ended = async {
            let Some((work, helper)) = helper else {
                return std::future::pending().await;
            };
            while work.is_background(&helper) {
                tokio::time::sleep(HELPER_CHECK).await;
            }
        };
        tokio::select! {
            answer = answer => answer.unwrap_or(crate::agent::tools::consent::Answer::Deny),
            () = ended => {
                self.pending().remove(&id);
                crate::agent::tools::consent::Answer::Deny
            }
        }
    }
}
