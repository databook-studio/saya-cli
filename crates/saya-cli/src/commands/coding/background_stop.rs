//! Ending background helpers: one at the user's word, or all of them with the
//! session. A reading helper is cancelled through its child control, a writing
//! one through the token of its own job; either way its waiter task still ends
//! it, and nothing in a writer's checkout is touched.

use super::{BackgroundHelpers, Inner, State};
use saya_types::AgentId;
use tokio::task::JoinHandle;

impl BackgroundHelpers {
    /// Stops one running helper at the user's word. False when no such helper
    /// runs. Its waiter task still ends it: no result is queued, and the one
    /// notice says who stopped it.
    pub(crate) fn stop_one(&self, id: &AgentId) -> bool {
        self.stop_one_as(id, true)
    }

    /// The same stop, at the word of the lead (`by_user` false): its end is
    /// not announced as the user's, and no result is queued for the lead, which
    /// asked for it.
    pub(crate) fn stop_one_as(&self, id: &AgentId, by_user: bool) -> bool {
        let mut inner = self.lock();
        let Some(row) = inner
            .rows
            .iter_mut()
            .find(|row| &row.id == id && row.state == State::Running)
        else {
            return false;
        };
        row.state = State::Stopped;
        row.by_user = by_user;
        if let Some(control) = row.control.take() {
            control.cancel();
        }
        cancel_writer(&inner, id);
        true
    }

    /// Marks every running helper stopped and cancels it, returning the waiter
    /// tasks to join and how many were running.
    pub(crate) fn begin_stop(&self) -> (Vec<JoinHandle<()>>, usize) {
        let mut inner = self.lock();
        let mut tasks = Vec::new();
        let mut running = Vec::new();
        for row in &mut inner.rows {
            if row.state == State::Running {
                row.state = State::Stopped;
                running.push(row.id.clone());
                if let Some(control) = row.control.take() {
                    control.cancel();
                }
            }
            if let Some(task) = row.task.take() {
                tasks.push(task);
            }
        }
        for id in &running {
            cancel_writer(&inner, id);
        }
        (tasks, running.len())
    }
}

/// Cancels the job behind `id` when it is a writing helper.
fn cancel_writer(inner: &Inner, id: &AgentId) {
    if let Some(writer) = inner.writers.iter().find(|writer| &writer.id == id) {
        writer.token.cancel();
    }
}
