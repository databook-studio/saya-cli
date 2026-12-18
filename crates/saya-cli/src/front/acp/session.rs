//! One session: a run composed exactly as the full-screen surface composes its
//! own, driven through the same chat session, with this protocol's front.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;

use super::content::Prompt;
use super::front::AcpFront;
use super::modes;
use super::record::Record;
use super::updates::{Chunks, Stop, one_line, stop_of};
use crate::agent::tools::shell_policy::ModeCell;
use crate::chat::{Admission, ChatOutcome, ChatSession, OpsContext};
use crate::config::runtime::RuntimeConfig;
use crate::front::{SettledTurn, TurnRecord, TurnTotals};
use crate::interactive::session::line_chat::Line;
use crate::interactive::session::tasks::SessionTasks;
use crate::slash::user_commands::UserCommands;

pub(super) struct Session {
    pub(super) id: String,
    /// The run's chat session and mode cell. A compaction rolls the run over,
    /// so both are re-read from the line after every turn.
    pub(super) chat: RefCell<Arc<ChatSession>>,
    pub(super) mode: RefCell<ModeCell>,
    /// The mode the editor asked for, restated on a successor run.
    pub(super) want: Cell<&'static str>,
    pub(super) front: Arc<AcpFront>,
    /// Holds the run, and with it the folder's lease, for the session's life.
    pub(super) line: RefCell<Line>,
    pub(super) record: RefCell<Record>,
    /// The live task list the `checklist` tool writes: what a plan update reads.
    pub(super) tasks: SessionTasks,
    /// The configuration the session was opened on.
    pub(super) runtime: Arc<RuntimeConfig>,
    pub(super) cwd: PathBuf,
    /// Whether `bypass` is offered and accepted: the user's own
    /// `allow_bypass_in_editors`, read when the session opened.
    pub(super) allow_bypass: bool,
    /// How each connection the host provided opened, for the open's answer.
    pub(super) connections: Option<serde_json::Value>,
    /// The user's own commands, which a slash line may name.
    pub(super) commands: UserCommands,
    /// The helpers the run starts, shown as child sessions.
    pub(super) children: Arc<super::children::Children>,
    /// The MCP servers the host switched off for this session: restated on
    /// every run the session rolls over to.
    pub(super) mcp_off: RefCell<std::collections::BTreeSet<String>>,
    /// The providers the host may switch the session to, read when it opened.
    pub(super) offered: Vec<String>,
    /// A prompt is running: the next one is refused rather than queued.
    pub(super) busy: Cell<bool>,
    /// The title was sent to the host: it is sent once.
    pub(super) titled: Cell<bool>,
    /// How many recorded turns came before the current run, and which run that
    /// is: a run's checkpoints number its own turns from one.
    pub(super) run_base: Cell<(usize, usize)>,
    /// The session is in `plan` mode (the run itself reads read-only), and the
    /// mode it leaves for when a plan is approved.
    pub(super) planning: Cell<Option<&'static str>>,
    /// The answer a turn ended with in plan mode: the plan, taken once.
    pub(super) plan: RefCell<Option<String>>,
    /// A mode the host stated whose phase has not been applied yet: it waits
    /// for the run to be between turns (`phase_models`).
    pub(super) phase_want: Cell<Option<saya_agent::PermissionMode>>,
    /// The escalate endpoint the session's phase moved to, until the user
    /// chooses again.
    pub(super) escalated: RefCell<Option<String>>,
    /// The provider's live model list and the route it was read for.
    pub(super) live: RefCell<((String, String), Vec<crate::chat::pick::ListedModel>)>,
}

/// A prompt composed for the run: what the user said (mentions read, notes
/// attached), and the host's attached context blocks. The turn is sent as both;
/// only what the user said is recorded.
pub(super) struct Composed {
    pub(super) said: String,
    pub(super) context: String,
}

impl Session {
    /// Runs one turn on `text`: the stop reason it answers with, or the
    /// redacted one-line failure. The turn then crosses the boundary every
    /// surface crosses (compaction, rollover) and an answered one is recorded.
    pub(super) async fn prompt(
        &self,
        composed: Composed,
        review: bool,
    ) -> Result<&'static str, String> {
        let Composed {
            said: text,
            context,
        } = composed;
        // A mode stated while the last turn ran has its phase applied now.
        self.settle_phase().await;
        self.front
            .set_phase(self.record.borrow().state.phase.active.as_str());
        // `/review` runs read-only until the turn settles, on every way out.
        let _posture = self
            .line
            .borrow()
            .review_posture(review)
            .map_err(str::to_owned)?;
        let chat = Arc::clone(&self.chat.borrow());
        let sent = if context.is_empty() {
            text.clone()
        } else {
            format!("{context}\n\n{text}")
        };
        self.front.reset_usage();
        let admission = chat.send(sent).await;
        let outcome = self.front.take_outcome();
        // A helper still open when the turn ends ended with it.
        let cancelled = matches!(outcome, Some(ChatOutcome::Cancelled));
        self.front.end_children(cancelled).await;
        let answer = self.front.take_answer();
        let chunks = self.front.chunks();
        chunks.flush().await;
        match admission {
            Admission::Ran => {}
            Admission::Queued => return Err("the session is busy".to_owned()),
            Admission::Refused => return Err("the session is closed".to_owned()),
        }
        let Some(outcome) = outcome else {
            return Err("the turn ended without an outcome".to_owned());
        };
        self.cross_boundary(&text, &outcome, &answer).await;
        // An escalation the turn accepted moves the session's phase.
        self.settle_escalation().await;
        if self.planning.get().is_some()
            && outcome == ChatOutcome::Answered
            && !answer.trim().is_empty()
        {
            *self.plan.borrow_mut() = Some(answer.clone());
        }
        self.send_title().await;
        match stop_of(&outcome) {
            Stop::Reason(reason, said) => {
                if let Some(said) = said {
                    chunks
                        .send(json!({
                            "sessionUpdate": "agent_message_chunk",
                            "content": { "type": "text", "text": said },
                        }))
                        .await;
                }
                Ok(reason)
            }
            Stop::Failed(message) => Err(message),
        }
    }

    /// The turn's boundary: the compaction the terminal surfaces run, the run
    /// it may roll over to, and the record of an answered turn.
    // The line and the record are held across the boundary's awaits on purpose:
    // a prompt is the only user of either while it runs (`busy` refuses the next
    // one, and cancel, mode and close touch other cells), so nothing can borrow.
    #[allow(clippy::await_holding_refcell_ref)]
    async fn cross_boundary(&self, text: &str, outcome: &ChatOutcome, answer: &str) {
        let settled = SettledTurn {
            outcome: outcome.clone(),
            record: TurnRecord {
                totals: TurnTotals::default(),
                answer: answer.to_owned(),
                steers: Vec::new(),
            },
        };
        let said = self.line.borrow_mut().settled(text, &settled).await;
        let _ = said;
        self.refresh();
        if *outcome == ChatOutcome::Answered {
            let link = self.line.borrow().run_link();
            self.record.borrow_mut().state.task_list = self.tasks.current();
            let saved = self.record.borrow_mut().settle(text, answer, link).await;
            if let Err(error) = saved {
                eprintln!(
                    "saya acp: the session record was not saved: {}",
                    one_line(&error)
                );
            }
        }
        self.note_run();
    }

    /// A run the boundary (or a restatement) rolled over starts after the
    /// turns recorded so far: its checkpoints number its own turns from one.
    pub(super) fn note_run(&self) {
        let run = Arc::as_ptr(&*self.chat.borrow()) as usize;
        if self.run_base.get().1 != run {
            self.run_base
                .set((self.record.borrow().state.turns.len(), run));
        }
    }

    /// Tells the host the session's title once it has one: the words
    /// `session/list` shows, derived from the first question (no model call).
    async fn send_title(&self) {
        if self.titled.get() {
            return;
        }
        let title = super::record::title(&self.record.borrow().state.turns);
        if let Some(title) = title {
            self.titled.set(true);
            let update = json!({"sessionUpdate": "session_info_update", "title": title});
            self.chunks().send(update).await;
        }
    }

    /// Re-reads the run's handles: a compaction replaces the run, and the mode
    /// the editor asked for is stated on its successor.
    pub(super) fn refresh(&self) {
        self.rebind();
        let line = self.line.borrow();
        if let Some(chat) = line.chat() {
            *self.chat.borrow_mut() = chat;
        }
        if let Some(cell) = line.mode_cell() {
            *self.mode.borrow_mut() = cell;
            if let Some(mode) = modes::parse(self.want.get(), self.allow_bypass) {
                let _ = self.ops().state_mode(mode);
            }
        }
    }

    /// States what belongs to the session, not to one run, on the run it is on
    /// now: the observer of its helpers and the MCP servers switched off. A
    /// compaction replaces the run, so this is stated again after each turn.
    pub(super) fn rebind(&self) {
        let Some(job) = self.line.borrow().run_job() else {
            return;
        };
        let observer: Arc<dyn crate::commands::coding::HelperObserver> =
            Arc::clone(&self.children) as _;
        job.handles().set_observer(observer);
        self.children.bind_team(job.handles().team());
        if let Some(mcp) = job.handles().mcp() {
            for name in self.mcp_off.borrow().iter() {
                mcp.set_enabled(name, false);
            }
        }
    }

    /// The turns a loaded session replays to the editor.
    pub(super) fn replay(&self) -> Vec<saya_store::RedactedTurn> {
        self.record.borrow().replay()
    }

    /// States a mode on the run: the id the run now reads as. A switch never
    /// widens a run that is already narrower, so the answer is what is in force.
    pub(super) fn set_mode(&self, id: &str) -> Result<&'static str, String> {
        let mode = modes::parse(id, self.allow_bypass)
            .ok_or_else(|| format!("mode `{id}` is not offered"))?;
        self.state_mode(mode)?;
        Ok(self.mode_id())
    }

    /// States `mode` on the run and keeps the session's own record of it:
    /// `plan` is the run read-only plus the handoff, so the session notes which
    /// mode it leaves for. The words the switch answers with.
    pub(super) fn state_mode(&self, mode: saya_agent::PermissionMode) -> Result<String, String> {
        let leaving = self.mode_id();
        let words = self.ops().state_mode(mode)?;
        self.want.set(modes::id_of(self.mode.borrow().get()));
        self.want_phase(mode);
        if mode == saya_agent::PermissionMode::Plan {
            if self.planning.get().is_none() {
                self.planning.set(Some(leaving));
            }
        } else {
            self.planning.set(None);
        }
        Ok(words)
    }

    /// The mode operation over the run's cell, with `bypass` allowed only
    /// where the user's own config allows it for editors.
    pub(super) fn ops(&self) -> OpsContext {
        OpsContext::new(self.mode.borrow().clone(), self.allow_bypass)
    }

    pub(super) fn mode_id(&self) -> &'static str {
        if self.planning.get().is_some() {
            modes::PLAN
        } else {
            modes::id_of(self.mode.borrow().get())
        }
    }

    /// The grants the run's operator holds for this session: what the person
    /// answered "for this session" to. Read from the run now, since a
    /// compaction replaces the run and its operator.
    pub(super) fn grants(&self) -> saya_agent::SessionGrants {
        self.line.borrow().session_grants().unwrap_or_default()
    }

    pub(super) fn chunks(&self) -> &Chunks {
        self.front.chunks()
    }

    /// The message the run receives for `prompt`: mentions read, images staged.
    /// A refusal (a model that takes no images, too many images) is the
    /// prompt's own and says so.
    pub(super) fn compose(&self, prompt: Prompt) -> Result<Composed, String> {
        let said = self
            .line
            .borrow_mut()
            .composed_with(prompt.text, prompt.images)?;
        Ok(Composed {
            said,
            context: prompt.context,
        })
    }

    /// The editor cancelled: a question waiting on it is a no, and the turn in
    /// flight stops (its prompt then answers `cancelled`).
    pub(super) async fn cancel(&self) {
        self.children.cancelling();
        self.front.cancel_questions();
        let chat = Arc::clone(&self.chat.borrow());
        chat.cancel().await;
    }

    /// Closes the run: the lease is released and the session ends. The
    /// record's lock goes with it, so another process (or this one, loading
    /// the id again) can claim the session while a task still holds the handle.
    /// A turn that has not stopped refuses the quit: that is returned and
    /// nothing is released.
    pub(super) async fn close(&self) -> Result<(), String> {
        let chat = Arc::clone(&self.chat.borrow());
        chat.quit().await?;
        self.record.borrow_mut().release();
        Ok(())
    }
}
