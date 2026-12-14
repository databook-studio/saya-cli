//! What the real port says and does with an answer: the one place an
//! [`Asked`] becomes a transcript entry, a turn, a job, a rollover or a
//! resume. A second file because it is a second concern: `run_cmd_port` is the
//! port's shape and the commands it performs; this is what happens to what they
//! answer.

use std::sync::Arc;

use super::msg::Worker;
use super::ops::Asked;
use super::run_cmd::CmdPort;
use super::run_cmd_port::SessionPort;

impl SessionPort {
    /// Says what an operation answered: a notice, the refusal it is, or the
    /// loop leaving — the surface's one way of speaking.
    pub(super) fn say(&self, asked: Asked) {
        match asked {
            Asked::Notice(words) => self.front.deliver(Worker {
                direct: Some(super::direct::DirectOutcome::Notice(words)),
                ..Worker::default()
            }),
            Asked::Error(words) => self.front.deliver(Worker {
                direct: Some(super::direct::DirectOutcome::Error(words)),
                ..Worker::default()
            }),
            Asked::Quit => self.front.quit(),
            // The reload's own answer is its report, so saying it is doing it —
            // and `reload` answers with words only, never with this arm.
            Asked::Reload => self.reload(),
            // `/setup` is the loop's: it intercepts the command and hands the
            // terminal over before this table is reached. The arm keeps the
            // match total, and says nothing rather than saying something twice.
            Asked::Setup => {}
            // `/continue` is the one session op that states a turn: the chat
            // session sends the paused turn's message through its own path —
            // unless the ceiling stops it first, because it is a request too.
            Asked::Continue => match self.ceiling_stop() {
                Some(sentence) => self.front.say(sentence),
                None => self.line.continue_turn(),
            },
            // `/init` is an ordinary turn with a built-in prompt, sent the way a
            // typed line is — and stopped by the same ceiling.
            Asked::Send(prompt) => match self.ceiling_stop() {
                Some(sentence) => self.front.say(sentence),
                None => self.line.send(prompt),
            },
            // `/review` is the same turn, held read-only until it settles.
            Asked::Review(prompt) => match self.ceiling_stop() {
                Some(sentence) => self.front.say(sentence),
                None => self.line.review(prompt),
            },
            Asked::Escalate => self.escalate(),
            Asked::Job(request) => self.perform_job(request),
            // The running work: the run's one start, stop and listing, through
            // the front that holds the run's work.
            Asked::WorkList => self.front.list_work(),
            Asked::Bg(task) => self.front.start_helper(task),
            Asked::Stop(target) => self.front.stop_helpers(&target),
            // A rollover: the conversation's own two are the chat layer's
            // compaction and clear, which the session performs; the change
            // waits for a turn in flight, exactly as the line front's rule says.
            Asked::Roll { request, said } => self.roll(request, said),
            // One shared operation the surface reads or writes: it takes as long
            // as it takes, so it runs off the loop's thread and comes back as an
            // entry in the transcript.
            Asked::Work(work) => self.work(work),
            // The saved sessions (`/sessions`, bare `/resume`): the store's
            // listing, read off the loop's thread, opens the picker.
            Asked::Sessions => super::sessions_picker::open(&self.deps, &self.front),
            // `/model` or `/provider` typed bare: built off the loop's thread.
            Asked::Pick(kind) => super::pick_open::open(&self.deps, &self.front, kind),
            // `/resume <id>`: the one operation both surfaces share, performed on
            // the line's thread, so it waits behind a turn in flight rather than
            // swapping the run under one.
            Asked::Resume(id) => self.resume(id),
        }
    }

    /// `/escalate`: the current phase moves to the escalate endpoint for the
    /// session, said in the transcript, and the run is restated on it — the
    /// same operation `_saya/session/escalate` performs.
    pub(super) fn escalate(&self) {
        let runtime = self.runtime.current();
        let moved = crate::interactive::session::phase::escalate(
            &mut self.state(),
            &runtime.resolved,
            &runtime.secret_resolver(),
        );
        match moved {
            Ok(switch) => {
                self.front
                    .say(format!("escalate: {} {}", switch.provider, switch.model));
                self.line.restate(self.state().prompt_overrides());
                self.restated_row();
            }
            Err(refusal) => self.front.say(refusal),
        }
    }

    /// The one sentence the session's ceiling owes a turn that must not start,
    /// or `None` when the next request may go ahead. Only reported spend can
    /// trip a ceiling; an unreported cost leaves it silent.
    pub(super) fn ceiling_stop(&self) -> Option<String> {
        let state = self.state();
        crate::interactive::ceiling_stop(state.usage.cost_micros(), state.session_cost_limit_micros)
    }

    /// `/resume`: an id opens that record in place of this session, and an empty
    /// one opens the picker that names the records. The operation is the line's
    /// own, so it is queued behind whatever the line is doing.
    pub(super) fn resume(&self, id: String) {
        if id.trim().is_empty() {
            super::sessions_picker::open(&self.deps, &self.front);
            return;
        }
        let state_root = match &self.state_root {
            Some(root) => root.clone(),
            None => match crate::commands::coding::root_mode::session_state_root(
                &self.runtime.current(),
            ) {
                Ok(root) => root,
                Err(error) => {
                    self.front.say(error.to_string());
                    return;
                }
            },
        };
        self.line.resume(super::line_resume::ResumeAsk {
            id,
            store: self.deps.store.clone(),
            state: Arc::clone(&self.state),
            state_root,
        });
    }
}
