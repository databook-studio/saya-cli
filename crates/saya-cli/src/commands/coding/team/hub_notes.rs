//! What the team notes of a worker as it runs: its waits, steps, files, tests,
//! usage and pause.

use super::hub::TeamHub;
use super::view::line;
use super::{MAX_FILES, MAX_TAIL_ITEMS, STEP_CHARS, Status};

impl TeamHub {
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
}
