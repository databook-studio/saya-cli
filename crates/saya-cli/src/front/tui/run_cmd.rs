//! What the runtime does with the commands an update answered with.
//!
//! [`update`](super::update) decides and never performs; this is the other half.
//! A [`Cmd`] reaches the session's own API — send, cancel, answer, state a mode
//! — through one small trait, so the loop can be driven by a fake in a test and
//! by the real session in a run, and so nothing above the session invents a
//! second way to send a turn. The real port lives next door
//! ([`super::run_cmd_port`]); this file is the boundary both answer to.

use std::io;

use saya_agent::PermissionMode;

#[cfg(feature = "databases")]
use super::direct::Direct;
use super::msg::Cmd;
use crate::agent::tools::consent::Answer;
use crate::interactive::tui::TerminalModes;
use crate::setup::cloud_route::CloudChoice;
use crate::slash::SlashCommand;

/// What a command is performed on: the session that runs the turns, and the
/// front that holds the operator's unanswered calls.
pub(crate) trait CmdPort: Send + Sync {
    /// Run one message as a turn.
    fn send(&self, message: String);
    /// Replace the last turn: rewind its file changes through the run's own
    /// checkpoints, say what changed, then run this message in its place.
    fn replace_last(&self, message: String);
    /// Steer one message into the turn in flight. A port with no turn to steer
    /// does nothing: the surface keeps the words until the turn ends.
    fn steer(&self, _message: String) {}
    /// Ask the turn in flight to stop.
    fn cancel(&self);
    /// Answer the call put under `id`.
    fn answer(&self, id: u64, answer: Answer);
    /// State a mode on the run's cell.
    fn switch_mode(&self, mode: PermissionMode);
    /// Put this text on the clipboard (`02` §6's `c`).
    fn copy(&self, text: String);
    #[cfg(feature = "databases")]
    /// Run one command the surface answers itself (`03` §4.1): the query, the
    /// export, the chart, the investigation.
    fn direct(&self, command: Direct);
    /// Run one command the operator typed with `!` through the run's own shell
    /// and policy, and note it for the next request. A port with no run says
    /// nothing, as it does for [`CmdPort::mentions`].
    fn bang(&self, _command: String) {}
    /// Answer the workspace-trust question by binding the launch folder
    /// (`02` §9.4): today's `bind_trusted`, exactly like `--workspace`.
    fn trust(&self);
    /// Trust a project package: fetch its pinned commit, check the digest the
    /// lock recorded, store it and record the trust. A port with no run does
    /// nothing.
    fn trust_package(&self, _entry: crate::plugins::packages::registry::Pending) {}
    /// Cancel the job this id names, through today's job plumbing (`02` §8's
    /// `x`, once its confirm has been answered).
    fn cancel_job(&self, id: String);
    /// Perform one job verb (`02` §8): `/start` opens the run's one job through
    /// today's worker, and the rest steer the job it opened.
    fn job(&self, request: crate::slash::JobRequest);
    /// Perform one line the surface does not answer itself: a session
    /// operation, named by the chat layer's table ([`super::ops`]).
    fn op(&self, command: SlashCommand);
    /// Open the saved session this id names, in place of the one the surface is
    /// on: `/resume <id>`, and the `↵` the picker's row states. The operation
    /// waits behind a turn in flight, exactly as `/clear` does.
    fn resume_session(&self, id: String);
    /// Re-read the configuration and swap the runtime this surface runs on:
    /// `/reload`, and the apply a closed guided setup runs ([`super::reload`]).
    fn reload(&self);
    /// Hand the terminal to the guided setup and apply what it wrote: `/setup`,
    /// or the questions of the cloud route a `/provider` pick chose.
    /// The terminal is the loop's, so the loop passes its mode pair here; the
    /// port owns the launch's options, the session and the words.
    fn guided_setup(
        &self,
        modes: &mut (dyn TerminalModes + Send),
        route: Option<CloudChoice>,
    ) -> io::Result<()>;
    /// Whether the configuration in force is already complete for this cloud
    /// route, so `/provider <route>` switches to it instead of asking again.
    fn route_ready(&self, route: CloudChoice) -> bool {
        let _ = route;
        false
    }
    /// Gather the paths the composer's `@` list offers. A surface with no
    /// workspace — and every test's fake port — offers nothing, which is the
    /// right answer for both: there is no file a run without one may read.
    fn mentions(&self, fragment: String) {
        let _ = fragment;
    }
}

/// Performs one command on the port that can.
pub(crate) fn perform(port: &dyn CmdPort, cmd: Cmd) {
    match cmd {
        Cmd::Send(message) => port.send(message),
        Cmd::ReplaceLastTurn(message) => port.replace_last(message),
        Cmd::Steer(message) => port.steer(message),
        Cmd::CancelTurn => port.cancel(),
        Cmd::Answer(id, answer) => port.answer(id, answer),
        Cmd::SwitchMode(mode) => port.switch_mode(mode),
        Cmd::SetMode(mode) => port.switch_mode(mode),
        Cmd::Copy(text) => port.copy(text),
        #[cfg(feature = "databases")]
        Cmd::Direct(command) => port.direct(command),
        Cmd::Bang(command) => port.bang(command),
        Cmd::Trust => port.trust(),
        Cmd::TrustPackage(entry) => port.trust_package(entry),
        Cmd::CancelJob(id) => port.cancel_job(id),
        Cmd::Job(request) => port.job(request),
        Cmd::Op(command) => port.op(command),
        Cmd::ResumeSession(id) => port.resume_session(id),
        Cmd::Mentions(fragment) => port.mentions(fragment),
        // The bell is the terminal's, not the session's: the loop rings it on
        // the screen it owns ([`super::run::Runtime::fold`]), so a port has
        // nothing to perform here.
        Cmd::Bell => {}
    }
}
