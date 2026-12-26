//! One session: a run composed exactly as the full-screen surface composes its
//! own, driven through the same chat session, with this protocol's front.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;

use super::content::Prompt;
use super::front::AcpFront;
use super::record::Record;
use super::updates::{Chunks, Stop, one_line, stop_of};
use crate::agent::tools::shell_policy::ModeCell;
use crate::chat::document_attach::{ReadDocuments, Sent};
use crate::chat::{Admission, ChatOutcome, ChatSession};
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
    /// What requests read of the run while an operation holds `line`.
    pub(super) run: RefCell<super::run_view::RunView>,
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
    pub(super) holds: Option<Arc<super::hold::Holds>>,
    /// The folder access the editor was last told.
    pub(super) told: RefCell<Option<serde_json::Value>>,
    /// The host asked for model-written titles.
    pub(super) titles: bool,
    /// The one title request this session makes, once it started.
    pub(super) title_task: RefCell<Option<tokio::task::JoinHandle<()>>>,
    /// The title was sent to the host: it is sent once.
    pub(super) titled: Cell<bool>,
    /// Why the last turn paused, for its answer's `_meta.saya.stopped`.
    pub(super) stopped: RefCell<Option<serde_json::Value>>,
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
    pub(super) sent: String,
    pub(super) left_out: Vec<String>,
    /// The turn goes on with a prompt already being answered, so that
    /// prompt's usage goes on counting.
    pub(super) continues: bool,
    /// The documents the turn carries.
    pub(super) documents: Vec<Sent>,
}

impl Composed {
    /// The turn that carries out an approved plan.
    pub(super) fn plan_approved() -> Self {
        Self {
            said: crate::chat::plan_handoff::APPROVED.to_owned(),
            sent: crate::chat::plan_handoff::CARRY_OUT.to_owned(),
            left_out: Vec::new(),
            continues: true,
            documents: Vec::new(),
        }
    }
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
            sent,
            left_out,
            continues,
            documents: _,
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
        self.say_left_out(&left_out).await;
        self.front.begin_turn(continues);
        if let Some(job) = self.line.borrow().run_job() {
            let turn = self.record.borrow().state.turns.len() + 1;
            let previous = self.record.borrow().run().map(|run| run.job.to_string());
            let turn = u32::try_from(turn).unwrap_or(u32::MAX);
            job.note_conversation_turn(turn, previous.as_deref());
        }
        let admission = chat.send(sent).await;
        let outcome = self.front.take_outcome();
        // A helper still open when the turn ends ended with it.
        // A cancel during the review leaves the request answered, and the
        // prompt still says it was cancelled.
        let review_cancelled = chat.take_review_ending() == Some(ChatOutcome::Cancelled);
        let cancelled = review_cancelled || matches!(outcome, Some(ChatOutcome::Cancelled));
        self.front.end_children(cancelled).await;
        let answer = self.front.take_answer();
        if cancelled {
            self.front.end_open_calls().await;
        }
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
        let reported = match review_cancelled {
            true => ChatOutcome::Cancelled,
            false => outcome,
        };
        let stop = self.line.borrow().run_job().and_then(|job| job.turn_stop());
        let paused = super::client_words::paused(stop)
            .filter(|_| matches!(reported, ChatOutcome::Paused { .. }));
        let stopped = stop_of(&reported);
        let stopped = match (paused, stopped) {
            (Some((sentence, why)), Stop::Reason(reason, _)) => {
                *self.stopped.borrow_mut() = Some(why);
                Stop::Reason(reason, Some(sentence))
            }
            (_, stopped) => stopped,
        };
        match stopped {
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
            Stop::Failed(message) => Err(super::client_words::without_commands(&message)),
        }
    }

    /// The turn's boundary: the compaction the terminal surfaces run, the run
    /// it may roll over to, and the record of the turn.
    // The line is held across the boundary's await on purpose: `busy` refuses
    // every other operation on it, and requests read `run` instead.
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
        let (ended, data_derived, left_unused) = {
            let mut line = self.line.borrow_mut();
            self.hold_line().await;
            line.settled(text, &settled).await;
            let unused = line.take_left_unused();
            (line.take_ending(), line.data_derived(), unused)
        };
        // Said to the editor after the answer, and no part of what is saved.
        for note in left_unused {
            (self.chunks())
                .send(json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": format!("\n\n{note}") },
                }))
                .await;
        }
        self.refresh();
        self.announce_access().await;
        let link = self.line.borrow().run_link();
        self.record.borrow_mut().state.task_list = self.tasks.current();
        let steps = self.front.take_steps();
        let save =
            self.record
                .borrow_mut()
                .settle(text, answer, (ended, data_derived), steps, link);
        self.hold_save().await;
        match save.write().await {
            Ok(()) => self.record.borrow_mut().mark_saved(),
            Err(error) => eprintln!(
                "saya acp: the session record was not saved: {}",
                one_line(&error)
            ),
        }
    }

    pub(super) async fn hold_line(&self) {
        if let Some(holds) = &self.holds {
            holds.at(&holds.line).await;
        }
    }

    pub(super) async fn hold_save(&self) {
        if let Some(holds) = &self.holds {
            holds.at(&holds.save).await;
        }
    }

    /// Tells the host the session's title once it has one: the words
    /// `session/list` shows, derived from the first question (no model call).
    async fn send_title(&self) {
        if self.titled.get() {
            return;
        }
        let title = {
            let record = self.record.borrow();
            super::titles::of(record.state.title.as_deref(), &record.state.turns)
        };
        if let Some(title) = title {
            self.titled.set(true);
            let update = json!({"sessionUpdate": "session_info_update", "title": title});
            self.chunks().send(update).await;
        }
    }

    /// Tells the client what it attached that the model was not given. Shown
    /// before the answer, and no part of what is saved.
    async fn say_left_out(&self, left_out: &[String]) {
        if left_out.is_empty() {
            return;
        }
        let text: String = left_out.iter().map(|line| format!("{line}\n")).collect();
        self.say(&format!("{text}\n")).await;
    }

    /// One piece of text shown in the answer, and no part of what is saved.
    pub(super) async fn say(&self, text: &str) {
        let update = json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": text },
        });
        self.chunks().send(update).await;
        self.chunks().flush().await;
    }

    pub(super) fn chunks(&self) -> &Chunks {
        self.front.chunks()
    }

    /// The message the run receives for `prompt`: mentions read, images staged,
    /// `documents` held.
    /// A refusal (a model that takes no images, too many images) is the
    /// prompt's own and says so.
    pub(super) fn compose(
        &self,
        prompt: Prompt,
        documents: ReadDocuments,
    ) -> Result<Composed, String> {
        let outgoing = self.line.borrow_mut().composed_with(
            prompt.text,
            prompt.images,
            &prompt.context,
            documents,
        )?;
        let mut left_out = prompt.left_out;
        left_out.extend(outgoing.left_out);
        Ok(Composed {
            said: outgoing.said,
            sent: outgoing.sent,
            left_out,
            continues: false,
            documents: outgoing.documents,
        })
    }

    /// The editor cancelled: a question waiting on it is a no, and the turn in
    /// flight stops (its prompt then answers `cancelled`).
    pub(super) async fn cancel(&self) {
        // Before the turn starts there is only the reading to stop.
        let documents = self.line.try_borrow().map(|line| line.documents());
        if documents.is_ok_and(|documents| documents.stop_reading()) {
            return;
        }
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
        self.drop_title_request();
        self.record.borrow_mut().release();
        Ok(())
    }
}
