//! One session: a run composed exactly as the full-screen surface composes its
//! own, driven through the same chat session, with this protocol's front.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_agent::ApprovalPolicy;
use serde_json::json;

use super::content::Prompt;
use super::front::AcpFront;
use super::modes;
use super::peer::Peer;
use super::record::Record;
use super::server::{Out, Settings};
use super::updates::{Chunks, Stop, one_line, stop_of};
use crate::agent::tools::shell_policy::ModeCell;
use crate::agent::turn_config::PromptOverrides;
use crate::chat::{Admission, ChatFront, ChatOutcome, ChatSession, OpsContext};
use crate::config::runtime::RuntimeConfig;
use crate::front::{SettledTurn, TurnRecord, TurnTotals};
use crate::interactive::session::line_chat::{Line, LineSession, open_surface};
use crate::interactive::session::tasks::SessionTasks;
use crate::plugins::database::DatabaseBudget;
use crate::render::RenderFormat;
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
    /// The user's own commands, which a slash line may name.
    pub(super) commands: UserCommands,
    /// A prompt is running: the next one is refused rather than queued.
    pub(super) busy: Cell<bool>,
}

/// Whether a session is new or one a record already holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    Fresh,
    Load,
}

/// The facts a session's run is composed from. The mode is `ask`, and calls
/// that need approval are put to the editor, so this surface can prompt.
pub(super) fn line_session(
    settings: &Settings,
    id: &str,
    cwd: &Path,
) -> Result<LineSession, String> {
    let runtime = (settings.runtime)(cwd)?;
    let budget = DatabaseBudget::of(&runtime);
    Ok(LineSession {
        session: id.to_owned(),
        folder: Some(cwd.to_path_buf()),
        runtime: Arc::new(runtime),
        store: settings.store.clone(),
        mode: ApprovalPolicy::Ask,
        overrides: PromptOverrides::default(),
        format: RenderFormat::Text,
        sink: None,
        budget,
        can_prompt: true,
        grants: saya_agent::SessionGrants::default(),
        state_root: settings.state_root.clone(),
        cancellation: None,
        tasks: Some(SessionTasks::default()),
        facts: None,
        seed: Vec::new(),
        skills: Arc::new(crate::plugins::skills::Skills::load_with(
            &settings.config_home,
            Some(cwd),
            &crate::plugins::packages::session::headless(&settings.config_home, Some(cwd)),
        )),
    })
}

/// Composes and opens a session over `cwd`, which the caller checked exists.
/// The session's record is claimed first, as every surface claims one.
pub(super) async fn open(
    settings: &Settings,
    out: Out,
    peer: Arc<Peer>,
    id: String,
    cwd: &Path,
    start: Start,
) -> Result<Session, String> {
    let mut parts = line_session(settings, &id, cwd)?;
    let mut record = match start {
        Start::Fresh => Record::fresh(&settings.session_dir, &id, &parts.runtime, cwd).await?,
        Start::Load => Record::existing(&settings.session_dir, &id, &parts.runtime).await?,
    };
    parts.facts = Some(Arc::clone(&record.facts));
    parts.seed = record.state.replayed_pairs();
    // Never wider than `ask`: a recorded bypass was clamped by the record.
    parts.mode = record
        .state
        .approval_mode
        .parse()
        .unwrap_or(ApprovalPolicy::Ask);
    let tasks = parts.tasks.clone().unwrap_or_default();
    tasks.replace(record.state.task_list.clone());
    record.state.skills = Arc::clone(&parts.skills);
    let runtime = Arc::clone(&parts.runtime);
    let thinking = runtime.resolved.ai.show_thinking;
    let front = Arc::new(AcpFront::new(Chunks::new(out, &id), thinking, peer, &id));
    front.watch(tasks.clone());
    front.set_window(crate::chat::window_tokens(&runtime, &record.state.model));
    let opened = open_surface(
        parts,
        &record.opening(),
        Arc::clone(&front) as Arc<dyn ChatFront>,
    )
    .await?;
    let line = opened.into_line();
    // The same packages the skills loaded, as the third source of commands;
    // their notices were already said once, so this read is quiet.
    let commands = crate::slash::user_commands::load_with(
        &settings.config_home,
        Some(&cwd.join(".saya").join("commands")),
        &crate::plugins::packages::session::quiet(&settings.config_home, Some(cwd)),
    );
    let chat = line
        .chat()
        .ok_or_else(|| "the session's run could not be opened".to_owned())?;
    let mode = line
        .mode_cell()
        .ok_or_else(|| "the session's run has no mode".to_owned())?;
    let want = modes::id_of(mode.get());
    Ok(Session {
        id,
        chat: RefCell::new(chat),
        mode: RefCell::new(mode),
        want: Cell::new(want),
        front,
        line: RefCell::new(line),
        record: RefCell::new(record),
        tasks,
        runtime,
        cwd: cwd.to_path_buf(),
        commands,
        busy: Cell::new(false),
    })
}

impl Session {
    /// Runs one turn on `text`: the stop reason it answers with, or the
    /// redacted one-line failure. The turn then crosses the boundary every
    /// surface crosses (compaction, rollover) and an answered one is recorded.
    pub(super) async fn prompt(&self, text: String, review: bool) -> Result<&'static str, String> {
        // `/review` runs read-only until the turn settles, on every way out.
        let _posture = self
            .line
            .borrow()
            .review_posture(review)
            .map_err(str::to_owned)?;
        let chat = Arc::clone(&self.chat.borrow());
        let admission = chat.send(text.clone()).await;
        let outcome = self.front.take_outcome();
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
    }

    /// Re-reads the run's handles: a compaction replaces the run, and the mode
    /// the editor asked for is stated on its successor.
    pub(super) fn refresh(&self) {
        let line = self.line.borrow();
        if let Some(chat) = line.chat() {
            *self.chat.borrow_mut() = chat;
        }
        if let Some(cell) = line.mode_cell() {
            *self.mode.borrow_mut() = cell;
            if let Some(mode) = modes::parse(self.want.get()) {
                let _ = OpsContext::new(self.mode.borrow().clone(), false).state_mode(mode);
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
        let mode = modes::parse(id).ok_or_else(|| format!("mode `{id}` is not offered"))?;
        OpsContext::new(self.mode.borrow().clone(), false).state_mode(mode)?;
        self.want.set(modes::id_of(self.mode.borrow().get()));
        Ok(self.mode_id())
    }

    pub(super) fn mode_id(&self) -> &'static str {
        modes::id_of(self.mode.borrow().get())
    }

    pub(super) fn chunks(&self) -> &Chunks {
        self.front.chunks()
    }

    /// The message the run receives for `prompt`: mentions read, images staged.
    /// A refusal (a model that takes no images, too many images) is the
    /// prompt's own and says so.
    pub(super) fn compose(&self, prompt: Prompt) -> Result<String, String> {
        self.line
            .borrow_mut()
            .composed_with(prompt.text, prompt.images)
    }

    /// The editor cancelled: a question waiting on it is a no, and the turn in
    /// flight stops (its prompt then answers `cancelled`).
    pub(super) async fn cancel(&self) {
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
