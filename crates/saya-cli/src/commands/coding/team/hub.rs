//! The team's state: the workers a session started and the log of what was
//! said between them.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use saya_agent::BackgroundResults;

use super::mail::WorkerMail;
use super::view::line;
use super::{MAX_FILES, MAX_TAIL_ITEMS, MAX_WORKERS, Message, STEP_CHARS, Status, TeamListener};
use crate::commands::coding::HelperFacts;

pub(super) struct Rec {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) facts: HelperFacts,
    pub(super) started: Instant,
    pub(super) ended: Option<Instant>,
    pub(super) status: Status,
    pub(super) waiting: usize,
    pub(super) step: Option<String>,
    pub(super) touched: Vec<String>,
    pub(super) changed: Option<Vec<String>>,
    pub(super) tests: Vec<String>,
    pub(super) open: Vec<String>,
    pub(super) mail: Arc<dyn WorkerMail>,
    pub(super) sent: usize,
    pub(super) received: usize,
    /// The session's counter at this worker's last change.
    pub(super) seq: u64,
    /// Tokens its provider reported, summed; `None` while it reported none.
    pub(super) usage: Option<(u64, u64)>,
    /// The pause asked for and not yet taken back or reached.
    pub(super) pause: Option<u64>,
}

#[derive(Default)]
pub(super) struct Inner {
    pub(super) recs: Vec<Rec>,
    pub(super) expected: HashSet<String>,
    pub(super) messages: VecDeque<Message>,
    pub(super) numbered: u64,
    /// Bumped on every change to any worker.
    pub(super) seq: u64,
}

/// The session's team.
#[derive(Default)]
pub(crate) struct TeamHub {
    inner: Mutex<Inner>,
    listener: Mutex<Option<Arc<dyn TeamListener>>>,
    pub(super) lead: Mutex<Option<BackgroundResults>>,
    /// Where the surface is told, in one line, that a worker wrote to the lead.
    pub(super) notice: Mutex<Option<Notice>>,
}

/// A surface's line for the person.
pub(crate) type Notice = Arc<dyn Fn(String) + Send + Sync>;

/// What a worker holds to reach the team: the hub and its own id.
#[derive(Clone)]
pub(crate) struct TeamLink {
    pub(crate) hub: Arc<TeamHub>,
    pub(crate) me: String,
}

fn bounded_open(open: &[String]) -> Vec<String> {
    open.iter()
        .take(MAX_TAIL_ITEMS)
        .map(|issue| line(issue, 160))
        .filter(|issue| !issue.is_empty())
        .collect()
}

impl TeamHub {
    pub(super) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn heard(&self) -> Option<Arc<dyn TeamListener>> {
        self.listener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// States who hears every change and message from now on.
    pub(crate) fn set_listener(&self, listener: Arc<dyn TeamListener>) {
        *self.listener.lock().unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    /// States the queue the lead's next turn reads its messages from.
    pub(crate) fn bind_lead(&self, results: BackgroundResults) {
        *self.lead.lock().unwrap_or_else(PoisonError::into_inner) = Some(results);
    }

    /// States where a worker's message to the lead is noticed.
    pub(crate) fn notice_through(&self, notice: Notice) {
        *self.notice.lock().unwrap_or_else(PoisonError::into_inner) = Some(notice);
    }

    /// States that `agent` is about to be a worker, so its composition gives it
    /// the team tools. Taken back by [`Self::forget_expected`] when the launch
    /// is refused.
    pub(crate) fn expect(&self, agent: &str) {
        self.lock().expected.insert(agent.to_owned());
    }

    pub(crate) fn forget_expected(&self, agent: &str) {
        self.lock().expected.remove(agent);
    }

    /// The link a worker's composition holds, for an agent expected as one.
    pub(crate) fn link_for(self: &Arc<Self>, agent: &str) -> Option<TeamLink> {
        self.lock().expected.contains(agent).then(|| TeamLink {
            hub: Arc::clone(self),
            me: agent.to_owned(),
        })
    }

    /// Adds a running worker.
    pub(crate) fn register(
        &self,
        agent: &str,
        label: &str,
        facts: &HelperFacts,
        mail: Arc<dyn WorkerMail>,
    ) {
        {
            let mut inner = self.lock();
            inner.expected.remove(agent);
            inner.recs.retain(|rec| rec.id != agent);
            // The oldest finished workers are forgotten past the bound.
            while inner.recs.len() >= MAX_WORKERS {
                let Some(oldest) = inner.recs.iter().position(|rec| !rec.status.is_live()) else {
                    break;
                };
                inner.recs.remove(oldest);
            }
            inner.seq += 1;
            let seq = inner.seq;
            inner.recs.push(Rec {
                id: agent.to_owned(),
                label: line(label, 80),
                facts: facts.clone(),
                started: Instant::now(),
                ended: None,
                status: Status::Running,
                waiting: 0,
                step: None,
                touched: Vec::new(),
                changed: None,
                tests: Vec::new(),
                open: Vec::new(),
                mail,
                sent: 0,
                received: 0,
                seq,
                usage: None,
                pause: None,
            });
        }
        self.changed(agent);
    }

    pub(crate) fn knows(&self, agent: &str) -> bool {
        self.lock().recs.iter().any(|rec| rec.id == agent)
    }

    /// How many workers still work.
    pub(crate) fn live(&self) -> usize {
        self.lock()
            .recs
            .iter()
            .filter(|rec| rec.status.is_live())
            .count()
    }

    /// Tells the listener where `agent` stands now.
    fn changed(&self, agent: &str) {
        if let (Some(listener), Some(view)) = (self.heard(), self.worker(agent)) {
            listener.worker(&view);
        }
    }

    fn update(&self, agent: &str, change: impl FnOnce(&mut Rec) -> bool) {
        let moved = {
            let mut inner = self.lock();
            let next = inner.seq + 1;
            let moved = inner
                .recs
                .iter_mut()
                .find(|rec| rec.id == agent)
                .is_some_and(|rec| {
                    let moved = change(rec);
                    if moved {
                        rec.seq = next;
                    }
                    moved
                });
            if moved {
                inner.seq = next;
            }
            moved
        };
        if moved {
            self.changed(agent);
        }
    }

    pub(crate) fn set_status(&self, agent: &str, status: Status) {
        self.update(agent, |rec| {
            let moved = rec.status != status && rec.status.is_live();
            if moved {
                rec.status = status;
            }
            moved
        });
    }

    /// One of the worker's own calls waits for the operator, or no longer does.
    pub(crate) fn note_waiting(&self, agent: &str, waiting: bool) {
        self.update(agent, |rec| {
            rec.waiting = if waiting {
                rec.waiting + 1
            } else {
                rec.waiting.saturating_sub(1)
            };
            true
        });
    }

    /// Tokens one request of the worker's provider reported.
    pub(crate) fn note_usage(&self, agent: &str, input: u64, output: u64) {
        self.update(agent, |rec| {
            if rec.ended.is_some() {
                return false;
            }
            let (so_far_in, so_far_out) = rec.usage.unwrap_or_default();
            rec.usage = Some((
                so_far_in.saturating_add(input),
                so_far_out.saturating_add(output),
            ));
            true
        });
    }

    /// A pause was asked for as `ticket`; it is held when the worker reaches it.
    pub(crate) fn pause_asked(&self, agent: &str, ticket: u64) {
        self.update(agent, |rec| {
            rec.pause = Some(ticket);
            false
        });
    }

    /// Whether a pause is asked for or held.
    pub(crate) fn pause_open(&self, agent: &str) -> bool {
        self.lock()
            .recs
            .iter()
            .find(|rec| rec.id == agent)
            .is_some_and(|rec| rec.pause.is_some() || rec.status == Status::Paused)
    }

    /// The worker reached the pause asked for as `ticket`, when it is still
    /// the one asked for and still held (`still_held` reads the worker).
    pub(crate) fn pause_held(&self, agent: &str, ticket: u64, still_held: impl FnOnce() -> bool) {
        self.update(agent, |rec| {
            let moved = rec.pause == Some(ticket) && rec.status == Status::Running && still_held();
            if moved {
                rec.status = Status::Paused;
            }
            moved
        });
    }

    /// The pause was taken back: a held worker runs again.
    pub(crate) fn pause_undone(&self, agent: &str) {
        self.update(agent, |rec| {
            rec.pause = None;
            let moved = rec.status == Status::Paused;
            if moved {
                rec.status = Status::Running;
            }
            moved
        });
    }

    pub(crate) fn note_step(&self, agent: &str, text: &str) {
        let step = line(text, STEP_CHARS);
        self.update(agent, |rec| {
            let moved = !step.is_empty() && rec.step.as_deref() != Some(step.as_str());
            if moved {
                rec.step = Some(step);
            }
            moved
        });
    }

    /// A file the worker writes, edits or deletes.
    pub(crate) fn note_file(&self, agent: &str, path: &str) {
        let path = line(path, 200);
        self.update(agent, |rec| {
            let moved =
                !path.is_empty() && rec.touched.len() < MAX_FILES && !rec.touched.contains(&path);
            if moved {
                rec.touched.push(path);
            }
            moved
        });
    }

    /// A test command the worker ran.
    pub(crate) fn note_test(&self, agent: &str, command: &str) {
        let command = line(command, STEP_CHARS);
        self.update(agent, |rec| {
            if command.is_empty() {
                return false;
            }
            if rec.tests.len() == MAX_TAIL_ITEMS {
                rec.tests.remove(0);
            }
            rec.tests.push(command);
            false
        });
    }

    /// What the worker's own checkout holds against its snapshot, once read.
    pub(crate) fn set_changes(&self, agent: &str, files: Vec<String>) {
        let files: Vec<String> = files
            .iter()
            .take(MAX_FILES)
            .map(|path| line(path, 200))
            .collect();
        self.update(agent, |rec| {
            rec.changed = Some(files);
            true
        });
    }

    /// What the worker's report says is left open, read before it ends so the
    /// result it delivers can carry it.
    pub(crate) fn set_open(&self, agent: &str, open: Vec<String>) {
        let open = bounded_open(&open);
        self.update(agent, |rec| {
            rec.open = open;
            false
        });
    }

    /// The worker ended as `status`, leaving `open` issues (as it reported them).
    pub(crate) fn finish(&self, agent: &str, status: Status, open: Vec<String>) {
        let open = bounded_open(&open);
        self.update(agent, |rec| {
            if rec.ended.is_some() {
                return false;
            }
            // A worker already stated as `status` (a cancel states itself) is
            // not stated twice.
            let stated = rec.status == status;
            rec.status = status;
            rec.ended = Some(Instant::now());
            rec.waiting = 0;
            rec.pause = None;
            rec.open = open;
            !stated
        });
    }
}
