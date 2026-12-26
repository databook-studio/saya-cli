//! The requests the server answers: what each method checks, and the tasks
//! that answer the slow ones (opening a session, running a prompt) beside the
//! read loop, which must stay free to read the next frame.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::content;
use super::schema;
use super::server::Server;
use super::session::{Composed, Session};
use super::wire::{
    self, BUSY, INTERNAL_ERROR, INVALID_PARAMS, METHOD_NOT_FOUND, RESOURCE_NOT_FOUND,
};

/// Open sessions per process.
pub(super) const MAX_SESSIONS: usize = 4;
/// The most prompt text one request may carry.
const MAX_PROMPT_BYTES: usize = 256 * 1024;

impl Server {
    /// The answer to one request, or `None` when a task answers it later.
    /// A notification: `session/cancel` stops the turn in flight, and anything
    /// else (or a cancel with nothing running) is ignored without an answer.
    pub(super) fn notification(self: &Rc<Self>, method: &str, params: &Value) {
        if method != "session/cancel" {
            return;
        }
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return;
        };
        let Some(session) = self.sessions.borrow().get(name).cloned() else {
            return;
        };
        if session.busy.get() {
            self.tasks
                .borrow_mut()
                .spawn_local(async move { session.cancel().await });
        }
    }

    pub(super) fn request(
        self: &Rc<Self>,
        id: &Value,
        method: &str,
        params: Value,
    ) -> Option<String> {
        let answered = match method {
            "initialize" => match schema::offered_version(&params) {
                Ok(_) => {
                    self.offers.set(schema::Offers::of(&params));
                    Ok(wire::response(
                        id,
                        schema::initialize_result(self.background_cap(), self.bypass_allowed()),
                    ))
                }
                Err(message) => Err((INVALID_PARAMS, message.to_owned())),
            },
            "session/new" => return self.new_session(id, &params),
            "session/load" => return self.load_session(id, &params),
            "session/prompt" => return self.prompt(id, &params),
            "session/set_mode" => return self.set_mode(id, &params),
            "session/list" => return self.list_sessions(id, &params),
            "session/close" => return self.close_session(id, &params),
            "session/delete" => return self.delete_session(id, &params),
            "_saya/sessions/search" => return self.search_sessions(id, &params),
            "_saya/forkSession" => return self.fork_session(id, &params),
            "_saya/rewind" => return self.rewind(id, &params),
            "_saya/sessionDetails" => return self.session_details(id, &params),
            "_saya/memory/add" => return self.add_memory(id, &params),
            "_saya/skills/list" => return self.list_skills(id, &params),
            "_saya/commands/list" => return self.list_commands(id, &params),
            "_saya/memory/forget" => return self.forget_memory(id, &params),
            "_saya/instructions/get" => return self.get_instructions(id),
            "_saya/instructions/set" => return self.set_instructions(id, &params),
            "_saya/jobs/list" => return self.list_jobs(id, &params),
            "_saya/jobs/output" => return self.job_output(id, &params),
            "_saya/jobs/stop" => return self.stop_job(id, &params),
            "_saya/team/list" => return self.team_list(id, &params),
            "_saya/team/messages" => return self.team_messages(id, &params),
            "_saya/team/send" => return self.team_send(id, &params),
            "_saya/team/control" => return self.team_control(id, &params),
            "_saya/team/review" => return self.team_review(id, &params),
            "_saya/team/apply" => return self.team_apply(id, &params),
            "_saya/spending/get" => return self.get_spending(id, &params),
            "_saya/setup/status" => return self.setup_status(id),
            "_saya/setup/providers" => return self.setup_providers(id),
            "_saya/setup/plan" => return self.setup_plan(id, &params),
            "_saya/setup/apply" => return self.setup_apply(id, &params),
            "_saya/setup/settings" => return self.setup_settings(id),
            "_saya/setup/probe" => return self.setup_probe(id),
            "_saya/setup/models" => return self.setup_models(id, &params),
            "_saya/setup/local" => return self.setup_local(id, &params),
            "_saya/setup/check" => return self.setup_check(id, &params),
            "_saya/websearch/test" => return self.web_search_test(id, &params),
            "_saya/setup/profiles" => return self.setup_profiles(id),
            "_saya/session/phaseModels" => return self.phase_models(id, &params),
            "_saya/session/setPhaseModel" => return self.set_phase_model(id, &params),
            "_saya/session/review" => return self.review_session(id, &params),
            "_saya/session/escalate" => return self.escalate_session(id, &params),
            "_saya/grants/list" => return self.list_grants(id, &params),
            "_saya/grants/remove" => return self.remove_grant(id, &params),
            "session/set_config_option" => return self.set_config_option(id, &params),
            _ => match self.mcp_request(id, method, &params) {
                Some(answered) => return answered,
                None => Err((METHOD_NOT_FOUND, "method not found".to_owned())),
            },
        };
        Some(answered.unwrap_or_else(|(code, message)| wire::error(id, code, &message)))
    }

    /// The open session a request names, or the frame that answers it: the
    /// schema's "resource not found" for an id that is not open.
    pub(super) fn session_of(&self, id: &Value, params: &Value) -> Result<Rc<Session>, String> {
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return Err(wire::error(id, INVALID_PARAMS, "sessionId is required"));
        };
        let found = self.sessions.borrow().get(name).cloned();
        if found.is_none()
            && let Some(parent) = self.children.borrow().get(name)
        {
            let words = format!(
                "this is a child session, which is read-only: send prompts to its parent session {parent}"
            );
            return Err(wire::error(id, INVALID_PARAMS, &words));
        }
        found.ok_or_else(|| wire::error(id, RESOURCE_NOT_FOUND, "session not found"))
    }

    fn set_mode(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(mode) = params.get("modeId").and_then(Value::as_str) else {
            return invalid("modeId is required");
        };
        let current = match session.set_mode(mode) {
            Ok(current) => current,
            Err(message) => return invalid(&message),
        };
        let held = session.hold_for_phase();
        let id = id.clone();
        self.answering(
            id.clone(),
            held.then(|| Rc::clone(&session)),
            async move |reply| {
                // The phase the mode moves to is settled before the answer, so the
                // next request meets a run already on its endpoint.
                if held {
                    session.settle_phase().await;
                    session.busy.set(false);
                }
                reply.send(wire::response(&id, json!({}))).await;
                let update =
                    json!({"sessionUpdate": "current_mode_update", "currentModeId": current});
                session.chunks().send(update).await;
            },
        );
        None
    }

    fn prompt(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let skills = Arc::clone(&session.record.borrow().state.skills);
        let prompt = match content::parse(
            params,
            &session.cwd,
            &session.commands,
            &skills,
            MAX_PROMPT_BYTES,
        ) {
            Ok(prompt) => prompt,
            Err(message) => return invalid(&message),
        };
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        if let Some(line) = prompt.slash {
            self.builtin(id, session, line, prompt.attachments_dropped);
            return None;
        }
        if super::documents::waits(&prompt.documents, &prompt.text) {
            self.prompt_with_documents(id, session, prompt);
            return None;
        }
        self.composed(id, session, prompt, Default::default())
    }

    /// Runs one turn on `session`, which the caller holds busy, and answers
    /// the request when it settles.
    pub(super) fn turn(
        self: &Rc<Self>,
        id: &Value,
        session: Rc<Session>,
        composed: Composed,
        review: bool,
    ) {
        let id = id.clone();
        let holding = Some(Rc::clone(&session));
        self.answering(id.clone(), holding, async move |reply| {
            let before = session.record.borrow().state.turns.len();
            let documents = super::documents::meta(&composed.documents);
            session.note_documents(&composed.documents, before + 1);
            let mut result = session.prompt(composed, review).await;
            match &result {
                Ok("end_turn") if session.offer_plan().await => {
                    // The answer goes on in the same place; a gap keeps the
                    // plan and what was done apart.
                    session.say("\n\n").await;
                    result = session.prompt(Composed::plan_approved(), false).await;
                }
                _ => drop(session.plan.borrow_mut().take()),
            }
            let after = session.record.borrow().state.turns.len();
            session.busy.set(false);
            let frame = match result {
                Ok(reason) => {
                    let mut result = json!({ "stopReason": reason });
                    if let Some(meta) = session.front.usage_meta() {
                        result["_meta"] = meta;
                    }
                    if let Some(why) = session.stopped.borrow_mut().take() {
                        result["_meta"]["saya"]["stopped"] = why;
                    }
                    if let Some(documents) = documents {
                        result["_meta"]["saya"]["documents"] = documents;
                    }
                    if review {
                        result["_meta"]["saya"]["kind"] = json!("review");
                    }
                    if after > before {
                        let named = super::messages::meta(after);
                        let slot = result
                            .pointer_mut("/_meta/saya")
                            .and_then(Value::as_object_mut);
                        match slot {
                            Some(slot) => {
                                slot.insert(
                                    "messageId".to_owned(),
                                    named["saya"]["messageId"].clone(),
                                );
                            }
                            None => result["_meta"] = named,
                        }
                    }
                    wire::response(&id, result)
                }
                Err(message) => {
                    let frame = match crate::provider_words::reason_of(&message) {
                        Some(reason) => wire::error_because(&id, INTERNAL_ERROR, &message, reason),
                        None => wire::error(&id, INTERNAL_ERROR, &message),
                    };
                    match (after > before).then(|| super::messages::id_of(after)) {
                        Some(named) => wire::naming_message(frame, &named),
                        None => frame,
                    }
                }
            };
            reply.send(frame).await;
            if after > before {
                session.name_chat();
            }
        });
    }

    /// End of input: stop what runs, let it answer, close every run.
    pub(super) async fn shutdown(&self) {
        // A search still scanning is nobody's now.
        self.searches
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let sessions: Vec<Rc<Session>> = self.sessions.borrow().values().cloned().collect();
        for session in &sessions {
            if session.busy.get() {
                session.cancel().await;
            }
        }
        // A server started to be tested ends with the connection.
        self.setup.borrow().stop_mcp_test();
        self.sign_ins.borrow().stop();
        let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        while tasks.join_next().await.is_some() {}
        for session in sessions {
            // At the end of input the process is leaving: a refusal changes nothing.
            let _ = session.close().await;
        }
    }
}
