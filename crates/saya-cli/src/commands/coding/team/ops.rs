//! The operations the team's surfaces share: the model's `team_control`, the
//! `/job` verbs and the editor protocol each call these, so one action means
//! one thing whoever asks.

use saya_types::AgentId;

use super::Status;
use crate::commands::coding::{CodingError, NativeCodingJob};

/// What can be done to a running worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Pause,
    Resume,
    Cancel,
}

impl Action {
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "pause" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// Why an action was refused, in the words the asker is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ControlError {
    Unknown(String, Vec<String>),
    Finished(String),
    NotPaused(String),
}

impl std::fmt::Display for ControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name, known) => {
                write!(
                    f,
                    "no worker named {name}; the workers are {}",
                    known.join(", ")
                )
            }
            Self::Finished(name) => write!(f, "{name} has finished"),
            Self::NotPaused(name) => write!(f, "{name} is not paused"),
        }
    }
}

impl NativeCodingJob {
    /// Pauses, resumes or cancels worker `agent`; the status it stands in. A
    /// pause is asked for and takes hold at the worker's next step.
    pub(crate) fn team_control(&self, agent: &str, action: Action) -> Result<Status, ControlError> {
        self.team_act(agent, action).map(|(status, _)| status)
    }

    /// [`Self::team_control`], and the pause ticket a pause was given.
    fn team_act(&self, agent: &str, action: Action) -> Result<(Status, Option<u64>), ControlError> {
        let hub = self.handles.team();
        let Some(view) = hub.worker(agent) else {
            let known = hub.workers().into_iter().map(|w| w.id).collect();
            return Err(ControlError::Unknown(agent.to_owned(), known));
        };
        let finished = || ControlError::Finished(agent.to_owned());
        if !view.status.is_live() {
            return Err(finished());
        }
        let mail = hub.mail_of(agent).ok_or_else(finished)?;
        let mut ticket = None;
        match action {
            Action::Pause => {
                let asked = mail.pause().map_err(|_| finished())?;
                ticket = Some(asked);
                hub.pause_asked(agent, asked);
                Self::hold_when_reached(hub, agent, asked, mail);
            }
            Action::Resume => {
                if !hub.pause_open(agent) {
                    return Err(ControlError::NotPaused(agent.to_owned()));
                }
                mail.resume().map_err(|_| finished())?;
                hub.pause_undone(agent);
            }
            Action::Cancel => {
                let id = AgentId::parse(agent).map_err(|_| finished())?;
                if !self.background.stop_one_as(&id, false) {
                    return Err(finished());
                }
                hub.set_status(agent, Status::Cancelled);
            }
        }
        let status = hub
            .worker(agent)
            .map_or(Status::Cancelled, |view| view.status);
        Ok((status, ticket))
    }

    /// Says the worker paused once it reaches the boundary the pause waits for;
    /// a pause taken back first is never said.
    fn hold_when_reached(
        hub: &std::sync::Arc<super::TeamHub>,
        agent: &str,
        ticket: u64,
        mail: std::sync::Arc<dyn super::WorkerMail>,
    ) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let hub = std::sync::Arc::clone(hub);
        let agent = agent.to_owned();
        runtime.spawn(async move {
            if mail.wait_paused(ticket).await {
                hub.pause_held(&agent, ticket, || mail.is_paused(ticket));
            }
        });
    }

    /// A `/job` verb aimed at a worker of the team, answered by the team's own
    /// operations; `None` for any other agent, which the verb serves as ever.
    pub(in crate::commands::coding) fn team_verb(
        &self,
        command: &crate::cli::CodingCommand,
        agent: &str,
    ) -> Option<Result<serde_json::Value, CodingError>> {
        use crate::cli::CodingCommand;
        use serde_json::json;
        let team = self.handles.team();
        if !team.knows(agent) {
            return None;
        }
        let refused = |words: String| CodingError::Team(words);
        Some(match command {
            CodingCommand::Message { text, .. } => team
                .send(super::USER, agent, text)
                .map(|sent| json!({"queued": true, "id": sent.id}))
                .map_err(|error| refused(error.to_string())),
            CodingCommand::Pause { .. } => self
                .team_act(agent, Action::Pause)
                .map(|(_, ticket)| json!({"pause_requested": ticket, "acknowledged": false}))
                .map_err(|error| refused(error.to_string())),
            CodingCommand::Continue { .. } => self
                .team_control(agent, Action::Resume)
                .map(|_| json!({"continue_requested": true}))
                .map_err(|error| refused(error.to_string())),
            CodingCommand::CancelChild { .. } => self
                .team_control(agent, Action::Cancel)
                .map(|_| json!({"cancel_requested": true}))
                .map_err(|error| refused(error.to_string())),
            _ => return None,
        })
    }
}

impl NativeCodingJob {
    /// Worker `agent` was admitted: it joins the team, running.
    pub(in crate::commands::coding) fn team_joined(
        &self,
        agent: &AgentId,
        description: &str,
        kind: &str,
        extras: &crate::commands::coding::HelperExtras,
        mail: std::sync::Arc<dyn super::WorkerMail>,
    ) {
        let facts = self.helper_facts(kind, extras, true);
        self.handles
            .team()
            .register(agent.as_str(), description, &facts, mail);
    }

    /// Worker `agent` ended: stopped, finished or failed (or unknown to the
    /// registry, which is a failure), with the report it left.
    pub(in crate::commands::coding) fn team_ended(
        &self,
        agent: &AgentId,
        finished: Option<&crate::commands::coding::background::Finished>,
        report: &str,
    ) {
        let status = match finished {
            Some(finished) if finished.stopped => Status::Cancelled,
            Some(finished) if finished.done => Status::Done,
            _ => Status::Failed,
        };
        self.handles
            .team()
            .finish(agent.as_str(), status, super::open_issues(report));
    }

    /// What a worker's result tail says, as the delivered result carries it:
    /// the files it changed, the tests it ran and what its report leaves open.
    pub(in crate::commands::coding) fn team_tail(
        &self,
        agent: &AgentId,
        report: &str,
    ) -> serde_json::Value {
        let team = self.handles.team();
        team.set_open(agent.as_str(), super::open_issues(report));
        let tail = team.tail_of(agent.as_str());
        serde_json::json!({"files": tail.files, "tests": tail.tests, "open": tail.open})
    }

    /// The link a writing worker's job root holds, when it is one.
    pub(crate) fn team_link(&self) -> Option<super::TeamLink> {
        self.application
            .team_link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}
