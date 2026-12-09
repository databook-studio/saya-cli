//! The job's background helpers: helpers launched with `background: true`
//! that return at once and report later.
//!
//! The registry owns what the loop cannot: which helpers run in the background,
//! their control handles, and the waiter task that turns a finished helper into
//! one queued result. Delivery to the model is the loop's job
//! (`saya_agent::BackgroundResults`); the registry only fills that queue.
//! Background helpers are bounded by `[agents] max_background` and stopped with
//! the session, never by Esc. A reading helper runs in the session; a writing
//! one runs as a job in a managed checkout of its own (`background_writer`).

use super::CodingError;
use saya_agent::{BackgroundOutcome, BackgroundResult, BackgroundResults};
use saya_harness::coding::child::ChildControl;
use saya_types::AgentId;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};
use tokio::task::JoinHandle;

/// Where the registry says things that are not model input: the surface's
/// transcript notices.
pub(crate) type Notifier = Arc<dyn Fn(String) + Send + Sync>;

/// How one background helper stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

/// One background helper.
pub(crate) struct Row {
    pub(crate) id: AgentId,
    pub(crate) kind: String,
    pub(crate) description: String,
    pub(crate) started: Instant,
    /// When it ended, which the panel's retention counts from.
    ended: Option<Instant>,
    /// The place in the order helpers ended in: a queued result is the
    /// newest few of these.
    order: u64,
    /// The failure class a failed helper ended with, as the summary stated it.
    class: Option<String>,
    /// Calls the helper has put to the operator that nobody answered yet.
    waiting: usize,
    /// The working files were rewound while it ran: its result says so.
    rewound: bool,
    pub(crate) state: State,
    control: Option<ChildControl>,
    /// Stopped by the user, not by the session's end: the one stop that is
    /// said, helper by helper.
    by_user: bool,
    /// The redacted, capped summary once the helper ended: the result slot.
    pub(crate) result: Option<String>,
    task: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Inner {
    /// Running helpers plus launches that passed the cap and are not yet rows.
    live: usize,
    rows: Vec<Row>,
    /// How many helpers have ended: the next one's `order`.
    ended: u64,
    /// The writing helpers among `rows`: each one's own checkout and job.
    writers: Vec<writer_state::Writer>,
    /// Ids claimed by launches that are not rows yet: the id is taken in the
    /// same step that checks it is free, so two launches never share one.
    claimed: Vec<AgentId>,
}

pub(crate) struct BackgroundHelpers {
    cap: usize,
    delivers: std::sync::atomic::AtomicBool,
    results: BackgroundResults,
    inner: Mutex<Inner>,
    notifier: Mutex<Option<Notifier>>,
}

impl Row {
    fn new(id: AgentId, kind: String, description: String, control: Option<ChildControl>) -> Self {
        Self {
            id,
            kind,
            description,
            started: Instant::now(),
            ended: None,
            order: 0,
            class: None,
            waiting: 0,
            rewound: false,
            state: State::Running,
            control,
            by_user: false,
            result: None,
            task: None,
        }
    }
}

impl BackgroundHelpers {
    /// The cap is `[agents] max_background`, counted with `max_children`: a
    /// background helper holds a child slot, so it can never exceed it.
    pub(crate) fn new(agents: &saya_config::ResolvedAgents) -> Self {
        Self {
            cap: agents.max_background.min(agents.max_children),
            delivers: std::sync::atomic::AtomicBool::new(false),
            results: BackgroundResults::default(),
            inner: Mutex::new(Inner::default()),
            notifier: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The queue the loop reads at its safe point.
    pub(crate) fn results(&self) -> &BackgroundResults {
        &self.results
    }

    /// States that this surface can deliver a result later, and where its
    /// notices go. Stated once by the interactive session that owns the run.
    pub(crate) fn deliver_through(&self, notifier: Notifier) {
        *self.notifier.lock().unwrap_or_else(PoisonError::into_inner) = Some(notifier);
        self.delivers
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Whether a result can come back on this surface.
    pub(crate) fn delivers(&self) -> bool {
        self.delivers.load(std::sync::atomic::Ordering::Acquire)
    }

    pub(crate) fn notify(&self, line: String) {
        let notifier = self
            .notifier
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(notifier) = notifier {
            notifier(line);
        }
    }

    /// Takes a place under the cap AND the helper id, in one locked step. An
    /// explicit id that is already a row or claimed is refused; an assigned one
    /// (`auto`) moves on to the next free `helper-N`. Dropping the place frees
    /// both.
    pub(crate) fn reserve_id(
        &self,
        id: &AgentId,
        auto: bool,
    ) -> Result<(Place<'_>, AgentId), CodingError> {
        let mut inner = self.lock();
        if inner.live >= self.cap {
            return Err(CodingError::BackgroundCap {
                running: inner.live,
            });
        }
        let taken = |inner: &Inner, id: &AgentId| {
            inner.rows.iter().any(|row| &row.id == id) || inner.claimed.contains(id)
        };
        let mut id = id.clone();
        if auto {
            let mut n = id
                .as_str()
                .strip_prefix("helper-")
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(1);
            while taken(&inner, &id) {
                n += 1;
                id = AgentId::parse(&format!("helper-{n}")).map_err(CodingError::owner)?;
            }
        } else if taken(&inner, &id) {
            return Err(CodingError::InvalidRequest);
        }
        inner.live += 1;
        inner.claimed.push(id.clone());
        Ok((
            Place {
                owner: self,
                committed: false,
                id: Some(id.clone()),
            },
            id,
        ))
    }

    /// Records the helper a place was taken for.
    pub(crate) fn register(
        &self,
        mut place: Place<'_>,
        id: AgentId,
        kind: String,
        description: String,
        control: ChildControl,
    ) {
        let mut inner = self.lock();
        place.commit(&mut inner);
        inner
            .rows
            .push(Row::new(id, kind, description, Some(control)));
    }

    /// Hands the registry the waiter task of a registered helper, so ending the
    /// session can join it.
    pub(crate) fn attach_task(&self, id: &AgentId, task: JoinHandle<()>) {
        if let Some(row) = self.lock().rows.iter_mut().find(|row| &row.id == id) {
            row.task = Some(task);
        }
    }

    /// How many background helpers still run.
    pub(crate) fn running(&self) -> usize {
        self.lock().live
    }

    /// A helper ended. Returns how long it ran, whether it was stopped (no
    /// result then) and queues its result otherwise.
    pub(crate) fn finish(
        &self,
        id: &AgentId,
        done: bool,
        body: String,
        class: Option<String>,
    ) -> Option<Finished> {
        let mut inner = self.lock();
        inner.ended += 1;
        let order = inner.ended;
        let row = inner.rows.iter_mut().find(|row| &row.id == id)?;
        row.ended = Some(Instant::now());
        row.order = order;
        row.class = class;
        row.waiting = 0;
        let elapsed = row.started.elapsed();
        let kind = row.kind.clone();
        let stopped = row.state == State::Stopped;
        let by_user = row.by_user;
        let body = if row.rewound {
            view::rewound_body(&body)
        } else {
            body
        };
        if !stopped {
            row.state = if done { State::Done } else { State::Failed };
            row.result = Some(body.clone());
        }
        row.control = None;
        inner.live = inner.live.saturating_sub(1);
        drop(inner);
        if !stopped {
            self.results.push(BackgroundResult {
                agent: id.as_str().to_owned(),
                kind: kind.clone(),
                outcome: if done {
                    BackgroundOutcome::Done
                } else {
                    BackgroundOutcome::Failed
                },
                body,
            });
        }
        Some(Finished {
            kind,
            elapsed,
            stopped,
            by_user,
            done,
        })
    }
}

pub(crate) use words::{Finished, Place, elapsed_text};

#[path = "background_words.rs"]
mod words;

#[path = "background_view.rs"]
pub(super) mod view;

#[path = "background_stop.rs"]
mod stop;

#[path = "background_writer_state.rs"]
pub(crate) mod writer_state;

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "background_view_tests.rs"]
mod view_tests;
