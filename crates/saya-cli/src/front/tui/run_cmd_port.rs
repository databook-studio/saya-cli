//! The real port: the session's API, the front's pending asks, and the launch's
//! own configuration and state — what each command is actually performed on.
//!
//! It is a second file because it is a second concern: [`super::run_cmd`] states
//! what a performer must offer, and this is the only implementation of it a run
//! uses. Everything here is today's code called, never re-written: a turn runs
//! through the chat session's own `send`, a direct command through
//! [`super::direct_run`], and a reload through the crate's reload core.

use crate::chat::{ChatEvent, ChatFront, ChatOutcome};
use crate::slash::user_commands::UserLine;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use saya_agent::PermissionMode;

use super::direct::Direct;
use super::direct_run::DirectDeps;
use super::jobs_open::JobDeps;
use super::line_surface::SurfaceLine;
use super::live::LiveRuntime;
use super::ops::{self, Asked, OpsDeps};
use super::reload;
use super::run_cmd::CmdPort;
use super::run_front::Forward;
use super::setup;
use crate::agent::tools::consent::Answer;
use crate::cli::GlobalOptions;
use crate::config::reload::ReloadInputs;
use crate::interactive::SessionState;
use crate::interactive::tui::TerminalModes;
use crate::setup::cloud_route::CloudChoice;
use crate::slash::SlashCommand;

/// Everything the real port is built from: the session's API, the front's
/// pending asks, the chat layer's one author of a mode switch, what the launch's
/// direct commands need, the launch's own options, the configuration and
/// session state a reload moves, and what opening a job needs.
pub(crate) struct PortParts {
    /// The line the surface drives: the run it is on now, its transcript, its
    /// compaction and its rollover — the same session the line loop holds.
    pub(crate) line: Arc<SurfaceLine>,
    pub(crate) front: Arc<Forward>,
    pub(crate) direct: Arc<DirectDeps>,
    pub(crate) deps: Arc<OpsDeps>,
    pub(crate) options: GlobalOptions,
    pub(crate) runtime: Arc<LiveRuntime>,
    pub(crate) state: Arc<Mutex<SessionState>>,
    /// What opening a job needs from the launch (`/start`, `02` §8).
    pub(crate) jobs: Arc<JobDeps>,
    /// Whether `bypass` is reachable at all in this launch: the answer the mode
    /// switch is stated with.
    pub(crate) allow_bypass: bool,
    /// Where this session's job records live, when the launch stated a root of
    /// its own: a resume looks for a folder's lease there, exactly where the run
    /// took it. `None` is the configured root, read when a resume asks.
    pub(crate) state_root: Option<std::path::PathBuf>,
}

/// The real port.
pub(crate) struct SessionPort {
    pub(super) line: Arc<SurfaceLine>,
    pub(super) front: Arc<Forward>,
    pub(super) allow_bypass: bool,
    pub(super) direct: Arc<DirectDeps>,
    pub(super) deps: Arc<OpsDeps>,
    /// The launch's own options: what `/reload` re-reads and what the guided
    /// setup's flow is built from, exactly as the old surface built it.
    options: GlobalOptions,
    /// The configuration in force, shared with the direct commands.
    pub(super) runtime: Arc<LiveRuntime>,
    /// The session's state, shared with the launch: a reload re-seeds it, and
    /// the record the launch saves afterwards carries the re-seed.
    pub(super) state: Arc<Mutex<SessionState>>,
    /// What opening a job needs from the launch (`/start`, `02` §8).
    pub(super) jobs: Arc<JobDeps>,
    /// The one-release notes the job spellings have already said in this
    /// session (`chat::ops_job`).
    pub(super) notes: Mutex<crate::chat::JobNotes>,
    /// Where the run's job records live: a resume reads a record's folder lease
    /// where the run took it ([`super::ops::Asked::Resume`]).
    pub(super) state_root: Option<std::path::PathBuf>,
}

impl SessionPort {
    /// A port over one session and everything a command of the surface's needs.
    pub(crate) fn new(parts: PortParts) -> Self {
        let PortParts {
            line,
            front,
            direct,
            deps,
            options,
            runtime,
            state,
            jobs,
            allow_bypass,
            state_root,
        } = parts;
        Self {
            line,
            front,
            allow_bypass,
            direct,
            deps,
            options,
            runtime,
            state,
            jobs,
            state_root,
            notes: Mutex::new(crate::chat::JobNotes::default()),
        }
    }

    /// The one reload: the crate's re-read over the launch's options, the swap,
    /// and the plan's own words as the surface's answer.
    fn reload_asked(&self) -> Asked {
        let inputs = ReloadInputs::from_launch(&self.options);
        reload::apply(&inputs, &self.runtime, &mut self.state())
    }

    /// The session's state, with a poisoned lock read as the value it last
    /// held: a panicking reader must not take the session's own state with it.
    pub(super) fn state(&self) -> MutexGuard<'_, SessionState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SessionPort {
    /// The message an own command's `/name` line stands for, or `None` after a
    /// refused one has ended its turn. Every other line is itself.
    fn expanded(&self, message: String) -> Option<String> {
        match self.deps.commands.route(&message) {
            UserLine::Builtin => Some(message),
            UserLine::Prompt(prompt) => Some(prompt),
            UserLine::Refused(words) => {
                let failed = ChatOutcome::Failed { message: words };
                self.front.emit(ChatEvent::TurnEnded(failed));
                let _ = self.front.take_settled();
                None
            }
        }
    }
}

impl CmdPort for SessionPort {
    fn send(&self, message: String) {
        // A typed line is a turn, and a turn starts only while the session's
        // reported spend sits below its ceiling. A slash command never reaches
        // here — it is an `op`, so `/usage --limit` can always raise it.
        if let Some(sentence) = self.ceiling_stop() {
            self.front.say(sentence);
            return;
        }
        self.state().typed.record(&message);
        let Some(message) = self.expanded(message) else {
            return;
        };
        // The turn runs on a task of its own: its events come back through the
        // front, so the loop keeps folding them and reading keys while the
        // session works. A turn that takes the loop's thread would freeze the
        // surface it is drawing. It runs as a turn of the line the surface
        // holds, so the boundary that follows it — the automatic compaction
        // included — is the line front's own.
        self.line.send(message);
    }

    fn replace_last(&self, message: String) {
        // The line's own operation: the rewind runs before the turn, on the
        // line's thread, and its words are said where a notice lands.
        self.state().typed.record(&message);
        if let Some(message) = self.expanded(message) {
            self.line.replace_last(message);
        }
    }

    fn steer(&self, message: String) {
        self.state().typed.record(&message);
        self.front.note_steer(&message);
        self.line.steer(&message);
    }

    fn cancel(&self) {
        self.line.cancel();
    }

    fn answer(&self, id: u64, answer: Answer) {
        self.front.answer(id, answer);
    }

    /// The `@` list's files and tables, gathered off the loop's thread.
    fn mentions(&self, fragment: String) {
        self.gather_mentions(fragment);
    }

    fn switch_mode(&self, mode: PermissionMode) {
        // A refusal is the operator's business, and the front is how this port
        // says anything: it lands as the surface's own words, never dropped. The
        // cell is the run's own, read through the line, so a rollover's cell is
        // the one the next switch moves.
        let Some(ops) = self.line.context(self.allow_bypass) else {
            return;
        };
        if let Err(refusal) = ops.state_mode(mode) {
            self.front.say(refusal);
            return;
        }
        // Entering or leaving plan moves the session between the plan and
        // build endpoints (`[ai.roles]`): said in the transcript, and the
        // next request is composed from the endpoint the phase names.
        let runtime = self.deps.runtime.current();
        let switch = crate::interactive::session::phase::on_mode(&mut self.state(), mode, &runtime);
        if let Some(switch) = switch {
            self.front.say(switch.words());
            self.line.restate(self.state().prompt_overrides());
            self.restated_row();
        }
    }

    fn copy(&self, text: String) {
        self.copy_text(text);
    }

    fn direct(&self, command: Direct) {
        self.run_direct(command);
    }

    fn bang(&self, command: String) {
        self.line.bang(command);
    }

    fn trust(&self) {
        self.trust_cwd();
    }

    fn trust_package(&self, entry: crate::plugins::packages::registry::Pending) {
        super::package_trust_worker::spawn(Arc::clone(&self.front), entry);
    }

    fn cancel_job(&self, id: String) {
        // The panel's own cancellation, exactly as the old TUI's `App` does it:
        // a job of this run is one of the front's workers, and cancelling it is a
        // token or a control message, never a second job runner (`02` §8).
        self.front.cancel_job(&id);
    }

    fn job(&self, request: crate::slash::JobRequest) {
        // The verb and its one-release note are the job surface's own code
        // (`super::jobs_open`), stated beside the worker it opens.
        self.perform_job(request);
    }

    fn op(&self, command: SlashCommand) {
        // The chat layer's table answers, and the surface says what it said: a
        // refusal is the operator's business, `/exit` asks the loop to leave,
        // and `/reload` is performed here, with the launch's own options. A
        // stateless statement — no turn is entered either way.
        //
        // The table states its operations over the run the session is on NOW: a
        // rollover replaced the run, so its port and its mode cell are re-stated
        // here before the command that reads them.
        if let Some(port) = self.line.run_port()
            && let Some(context) = self.line.context(self.allow_bypass)
        {
            self.deps.restate(crate::chat::ChatOps::new(port, context));
        }
        self.say(ops::perform(self.deps.as_ref(), command));
    }

    fn reload(&self) {
        // Performed in place; only a candidate that built swaps the configuration.
        let asked = self.reload_asked();
        self.say(asked);
    }

    /// The picker's `↵`: the row's id, resumed by the same operation `/resume
    /// <id>` states.
    fn resume_session(&self, id: String) {
        self.resume(id);
    }

    fn route_ready(&self, route: CloudChoice) -> bool {
        self.state()
            .ready_routes
            .iter()
            .any(|ready| ready.route == route)
    }

    fn guided_setup(
        &self,
        modes: &mut (dyn TerminalModes + Send),
        route: Option<CloudChoice>,
    ) -> io::Result<()> {
        // The busy gate: the wizard owns the screen, and a turn streaming behind
        // it would be painted under the wizard; the operator cancels the run.
        if self.line.busy() {
            self.front.say(setup::WHILE_BUSY);
            return Ok(());
        }
        let outcome = setup::run(modes, &self.options, route);
        // A completed setup — exit 0, including the wizard's own cancel — is
        // applied by the same reload `/reload` runs, without a restart.
        let asked = setup::landed(outcome, || self.reload_asked())?;
        self.say(asked);
        Ok(())
    }
}
