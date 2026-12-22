//! The team tools: what the lead and each worker call to see the team and to
//! talk to it. Each answers through the operations the `/job` verbs and the
//! editor protocol share, so one action means one thing whoever asks.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{ToolDefinition, ToolError, ToolExecutor};
use serde_json::{Value, json};

use super::parent::refusal;
use super::team_defs::{CONTROL, SEND, STATUS};
use crate::commands::coding::NativeCodingJob;
use crate::commands::coding::team::{Action, LEAD, TeamHub, TeamLink, WorkerView};

/// The messages the lead's status shows.
const STATUS_MESSAGES: usize = 10;

enum Who {
    Lead(Arc<NativeCodingJob>),
    Worker(TeamLink),
}

/// The tools a member of the team calls: the lead's three, a worker's two.
pub(crate) struct TeamTools {
    who: Who,
}

impl TeamTools {
    pub(crate) fn lead(job: Arc<NativeCodingJob>) -> Self {
        Self {
            who: Who::Lead(job),
        }
    }

    pub(crate) fn worker(link: TeamLink) -> Self {
        Self {
            who: Who::Worker(link),
        }
    }

    pub(crate) fn definitions(&self) -> Vec<ToolDefinition> {
        match self.who {
            Who::Lead(_) => super::team_defs::lead(),
            Who::Worker(_) => super::team_defs::worker(),
        }
    }

    pub(crate) fn owns(name: &str) -> bool {
        matches!(name, STATUS | SEND | CONTROL)
    }

    /// States a call of a worker's own root to the team: the step it is on,
    /// the files it changes, the tests it runs. The lead states nothing.
    pub(crate) fn note(&self, name: &str, arguments: &Value) {
        if let Who::Worker(link) = &self.who
            && !Self::owns(name)
        {
            crate::commands::coding::team::note_call(link, name, arguments);
        }
    }

    fn hub(&self) -> &TeamHub {
        match &self.who {
            Who::Lead(job) => job.handles().team(),
            Who::Worker(link) => &link.hub,
        }
    }

    /// Whether there is anyone to talk to: the lead's tools are offered while a
    /// worker lives, a worker's for as long as it runs.
    pub(crate) fn offered(&self) -> bool {
        match &self.who {
            Who::Lead(_) => self.hub().live() > 0,
            Who::Worker(_) => true,
        }
    }

    fn me(&self) -> &str {
        match &self.who {
            Who::Lead(_) => LEAD,
            Who::Worker(link) => &link.me,
        }
    }

    fn status(&self) -> Value {
        let hub = self.hub();
        match &self.who {
            Who::Lead(_) => json!({
                "workers": hub.workers().iter().map(lead_row).collect::<Vec<_>>(),
                "messages": hub.messages(STATUS_MESSAGES).iter().map(|m| json!({
                    "from": m.from, "to": m.to, "text": m.text,
                })).collect::<Vec<_>>(),
            }),
            Who::Worker(link) => json!({
                "peers": hub.workers().iter().filter(|w| w.id != link.me).map(|w| json!({
                    "id": w.id, "label": w.label, "status": w.status.as_str(), "step": w.step,
                })).collect::<Vec<_>>(),
            }),
        }
    }

    fn send(&self, args: &Value) -> Result<Value, ToolError> {
        let (Some(to), Some(text)) = (
            args.get("to").and_then(Value::as_str),
            args.get("text").and_then(Value::as_str),
        ) else {
            return Err(refusal("team_send needs `to` and `text`"));
        };
        let sent = self
            .hub()
            .send(self.me(), to, text)
            .map_err(|error| refusal(&error.to_string()))?;
        Ok(json!({"sent": true, "to": sent.to, "id": sent.id}))
    }

    fn control(&self, args: &Value) -> Result<Value, ToolError> {
        let Who::Lead(job) = &self.who else {
            return Err(ToolError::UnsupportedTool);
        };
        let (Some(worker), Some(action)) = (
            args.get("worker").and_then(Value::as_str),
            args.get("action")
                .and_then(Value::as_str)
                .and_then(Action::parse),
        ) else {
            return Err(refusal(
                "team_control needs `worker` and an `action` of pause, resume or cancel",
            ));
        };
        let status = job
            .team_control(worker, action)
            .map_err(|error| refusal(&error.to_string()))?;
        Ok(json!({"worker": worker, "status": status.as_str()}))
    }
}

/// One worker as the lead's status reports it.
fn lead_row(worker: &WorkerView) -> Value {
    let facts = &worker.facts;
    let mut row = json!({
        "id": worker.id,
        "label": worker.label,
        "profile": facts.profile,
        "provider": facts.provider,
        "model": facts.model,
        "type": facts.agent_type,
        "skills": facts.skills,
        "status": worker.status.as_str(),
        "step": worker.step,
        "files": worker.files,
        "elapsed_ms": worker.elapsed_ms,
        "has_changes": worker.has_changes,
    });
    if let Some(tail) = &worker.tail {
        row["tail"] = json!({"files": tail.files, "tests": tail.tests, "open": tail.open});
    }
    row
}

#[async_trait]
impl ToolExecutor for TeamTools {
    async fn execute(&self, name: &str, args: Value) -> Result<Value, ToolError> {
        match name {
            STATUS => Ok(self.status()),
            SEND => self.send(&args),
            CONTROL => self.control(&args),
            _ => Err(ToolError::UnsupportedTool),
        }
    }
}
