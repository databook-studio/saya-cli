//! `_saya/team/list`, `_saya/team/messages`, `_saya/team/send` and
//! `_saya/team/control`: the session's background workers and what was said
//! between them, for a host's team panel. One operation answers each, the one
//! the model's team tools and the `/job` verbs use: a request here changes
//! nothing those could not.
//!
//! A worker is named by its child session id (the id `_saya/childSession`
//! announced), and so is a sender or recipient in a message; `lead` and `user`
//! stand for themselves. A worker past the child-session bound has no id, so
//! the protocol does not list it.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::super::server::Server;
use super::super::session::Session;
use super::super::wire::{self, BUSY, INVALID_PARAMS, RESOURCE_NOT_FOUND};
use crate::commands::coding::team::{
    Action, MAX_TEXT_BYTES, Message, SendError, TeamHub, USER, WorkerView,
};

/// The most messages one `_saya/team/messages` answer carries.
pub(in crate::front::acp) const MAX_LISTED: usize = 50;
/// The most messages one worker is sent in a run, as the capability says.
pub(in crate::front::acp) const MAX_MESSAGES: usize = crate::commands::coding::team::MAX_SENDS;

/// One worker, as the protocol states it.
pub(in crate::front::acp) fn worker_json(view: &WorkerView, child: &str) -> Value {
    let facts = &view.facts;
    let mut worker = json!({
        "id": child,
        "label": view.label,
        "profile": facts.profile,
        "provider": facts.provider,
        "model": facts.model,
        "agentType": facts.agent_type,
        "skills": facts.skills,
        "allowWrite": facts.allow_write,
        "background": facts.background,
        "status": view.status.as_str(),
        "step": view.step,
        "files": view.files,
        "elapsedMs": view.elapsed_ms,
        "tokens": view.tokens.map_or(Value::Null, |(input, output)| json!({"input": input, "output": output})),
        "seq": view.seq,
        "hasChanges": view.has_changes,
    });
    if let Some(stop) = &view.cost_stop {
        worker["stopped"] = crate::front::acp::client_words::cost_stop(stop);
    }
    worker
}

/// One message, its ends named as the protocol names them: `named` turns a
/// worker's own id into its child session id.
pub(in crate::front::acp) fn message_json(
    message: &Message,
    named: impl Fn(&str) -> String,
) -> Value {
    json!({
        "id": message.id,
        "from": named(&message.from),
        "to": named(&message.to),
        "text": message.text,
        "at": message.at,
    })
}

/// The `session/update` that carries a team fact to the host.
pub(in crate::front::acp) fn update_frame(session: &str, team: Value) -> String {
    super::super::updates::frame(
        session,
        json!({"sessionUpdate": "session_info_update", "_meta": {"saya": {"team": team}}}),
    )
}

fn refuse(id: &Value, code: i64, words: &str) -> Option<String> {
    Some(wire::error(id, code, words))
}

impl Session {
    /// The session's team, once its run exists.
    fn team_hub(&self) -> Option<Arc<TeamHub>> {
        self.handles().map(|handles| Arc::clone(handles.team()))
    }

    /// Worker `child`'s agent id, or the sentence that says there is none.
    fn worker_named(&self, child: &str) -> Result<String, String> {
        self.children.agent_of(child).ok_or_else(|| {
            let known = self.children.listed();
            format!(
                "no worker named {child}{}",
                if known.is_empty() {
                    ": there are no workers".to_owned()
                } else {
                    format!("; the workers are {}", known.join(", "))
                }
            )
        })
    }
}

impl Server {
    /// The most workers a session runs at once, as the configuration the host's
    /// process starts in resolves it: the cap on background helpers, counted
    /// with the cap on helpers. The default where no configuration loads.
    pub(in crate::front::acp) fn background_cap(&self) -> usize {
        let cwd = std::env::current_dir().unwrap_or_default();
        let agents = match (self.settings.runtime)(&cwd) {
            Ok(runtime) => runtime.resolved.agents.clone(),
            Err(_) => saya_config::ResolvedAgents::default(),
        };
        agents.max_background.min(agents.max_children)
    }

    /// Whether the user's own config lets editors offer Bypass permissions
    /// (the `bypass` capability); closed where no configuration loads.
    pub(in crate::front::acp) fn bypass_allowed(&self) -> bool {
        let cwd = std::env::current_dir().unwrap_or_default();
        (self.settings.runtime)(&cwd)
            .is_ok_and(|runtime| crate::config::runtime::allow_bypass_in_editors(&runtime))
    }

    pub(in crate::front::acp) fn team_list(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let workers: Vec<Value> = session
            .team_hub()
            .map(|hub| hub.workers())
            .unwrap_or_default()
            .iter()
            .filter_map(|view| {
                let child = session.children.child_of(&view.id)?;
                Some(worker_json(view, &child.child))
            })
            .collect();
        Some(wire::response(id, json!({ "workers": workers })))
    }

    pub(in crate::front::acp) fn team_messages(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let limit = match params.get("limit") {
            None | Some(Value::Null) => MAX_LISTED,
            Some(value) => match value.as_u64().and_then(|n| usize::try_from(n).ok()) {
                Some(limit) if (1..=MAX_LISTED).contains(&limit) => limit,
                _ => return refuse(id, INVALID_PARAMS, "limit must be between 1 and 50"),
            },
        };
        let messages: Vec<Value> = session
            .team_hub()
            .map(|hub| hub.messages(limit))
            .unwrap_or_default()
            .iter()
            .map(|message| message_json(message, |name| session.children.named(name)))
            .collect();
        Some(wire::response(id, json!({ "messages": messages })))
    }

    pub(in crate::front::acp) fn team_send(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (Some(worker), Some(text)) = (
            params.get("workerId").and_then(Value::as_str),
            params.get("text").and_then(Value::as_str),
        ) else {
            return refuse(id, INVALID_PARAMS, "workerId and text are required");
        };
        if text.len() > MAX_TEXT_BYTES {
            return refuse(id, INVALID_PARAMS, &SendError::TooLong.to_string());
        }
        let agent = match session.worker_named(worker) {
            Ok(agent) => agent,
            Err(words) => return refuse(id, RESOURCE_NOT_FOUND, &words),
        };
        let Some(hub) = session.team_hub() else {
            return refuse(id, RESOURCE_NOT_FOUND, "there are no workers");
        };
        match hub.send(USER, &agent, text) {
            Ok(_) => Some(wire::response(id, json!({"queued": true}))),
            Err(SendError::TooLong) => refuse(id, INVALID_PARAMS, &SendError::TooLong.to_string()),
            Err(error) => refuse(id, RESOURCE_NOT_FOUND, &error.to_string()),
        }
    }

    pub(in crate::front::acp) fn team_control(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (Some(worker), Some(action)) = (
            params.get("workerId").and_then(Value::as_str),
            params.get("action").and_then(Value::as_str),
        ) else {
            return refuse(id, INVALID_PARAMS, "workerId and action are required");
        };
        let Some(action) = Action::parse(action) else {
            return refuse(id, INVALID_PARAMS, "action must be pause, resume or cancel");
        };
        let job = match session.run_job() {
            Ok(job) => job,
            Err(words) => return refuse(id, BUSY, words),
        };
        let agent = match session.worker_named(worker) {
            Ok(agent) => agent,
            Err(words) => return refuse(id, RESOURCE_NOT_FOUND, &words),
        };
        let Some(job) = job else {
            return refuse(id, RESOURCE_NOT_FOUND, "there are no workers");
        };
        match job.team_control(&agent, action) {
            Ok(status) => Some(wire::response(id, json!({"status": status.as_str()}))),
            Err(error) => refuse(id, RESOURCE_NOT_FOUND, &error.to_string()),
        }
    }
}
