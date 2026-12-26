//! The session's front over the protocol: engine events become `session/update`
//! frames, and a settled turn is held for the prompt that asked for it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::AgentEventSink;

use super::asker::AcpAsker;
use super::editor::AcpEditor;
use super::peer::Peer;
use super::permission;
use super::reminders::AcpReminders;
use super::schema::Offers;
use super::sink::Sink;
use super::turn_usage::TurnUsage;
use super::updates::Chunks;
use crate::agent::tools::consent::Answer;
use crate::chat::{AskHost, ChatEvent, ChatFront, ChatOutcome, EditorHost, Question, ReminderHost};
use crate::interactive::session::tasks::SessionTasks;
use crate::plugins::memory::TypedWords;

/// One session's front.
pub(super) struct AcpFront {
    sink: Arc<Sink>,
    ended: Mutex<Option<ChatOutcome>>,
    pub(super) peer: Arc<Peer>,
    pub(super) session: String,
    /// Fired when the editor cancels: a question waiting on it is a no.
    pub(super) cancel: tokio::sync::watch::Sender<u64>,
    /// The client's editor, when it advertised it can insert text.
    editor: Option<Arc<dyn EditorHost>>,
    /// The person the client can put a question to, when it advertised it.
    asker: Option<Arc<dyn AskHost>>,
    /// The reminders the client keeps, when it advertised them.
    reminders: Option<Arc<dyn ReminderHost>>,
    /// The host's hook for structured SQL events, when it asked for them.
    sql: Option<crate::chat::db::SqlEvents>,
    /// Whether the client shows spending notices.
    spending: bool,
    /// The connections the run could not open, as it told them.
    skipped: Mutex<Vec<(String, String)>>,
}

impl AcpFront {
    pub(super) fn new(
        chunks: Chunks,
        thinking: bool,
        peer: Arc<Peer>,
        session: &str,
        offers: Offers,
    ) -> Self {
        let editor = offers
            .inserts
            .then(|| Arc::new(AcpEditor::new(Arc::clone(&peer), session)) as Arc<dyn EditorHost>);
        let asker = offers
            .asks
            .then(|| Arc::new(AcpAsker::new(Arc::clone(&peer), session)) as Arc<dyn AskHost>);
        let reminders = offers.reminders.then(|| {
            Arc::new(AcpReminders::new(Arc::clone(&peer), session)) as Arc<dyn ReminderHost>
        });
        let sink = Arc::new(Sink {
            chunks,
            thinking,
            calls: Mutex::default(),
            answer: Mutex::default(),
            tasks: Mutex::new(None),
            typed: Mutex::new(None),
            window: AtomicU64::new(0),
            usage: Mutex::default(),
            measured: AtomicU64::new(0),
            children: std::sync::OnceLock::new(),
            phase: Mutex::new("build"),
            escalated: Mutex::default(),
        });
        let sql = offers
            .sql_events
            .then(|| super::db::sql_events(&sink))
            .flatten();
        Self {
            editor,
            asker,
            reminders,
            sql,
            spending: offers.spending,
            skipped: Mutex::default(),
            peer,
            session: session.to_owned(),
            cancel: tokio::sync::watch::channel(0).0,
            sink,
            ended: Mutex::new(None),
        }
    }

    /// States the session's children, so a helper the model starts is
    /// announced as a session of its own.
    pub(super) fn set_children(&self, children: Arc<super::children::Children>) {
        let _ = self.sink.children.set(children);
    }

    /// The turn ended: a helper still open ended with it.
    pub(super) async fn end_children(&self, cancelled: bool) {
        if let Some(children) = self.sink.children.get() {
            children.end_turn(cancelled).await;
        }
    }

    pub(super) async fn end_open_calls(&self) {
        let left = self.sink.calls().abandoned();
        for update in left {
            self.sink.chunks.send(update).await;
        }
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.sink.chunks
    }

    /// Reads this task list when the model writes it, to send the plan, and
    /// what `remember` saved, to state it on its call.
    pub(super) fn watch(&self, tasks: SessionTasks, typed: Arc<TypedWords>) {
        *self
            .sink
            .typed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(typed);
        *self
            .sink
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(tasks);
    }

    /// States the model's context window, or that it is not known.
    pub(super) fn set_window(&self, tokens: Option<u64>) {
        self.sink
            .window
            .store(tokens.unwrap_or(0), Ordering::Relaxed);
    }

    /// The editor cancelled: any question waiting on it is answered no.
    pub(super) fn cancel_questions(&self) {
        self.cancel.send_modify(|generation| *generation += 1);
    }

    /// The input tokens the provider last reported, when it has.
    pub(super) fn measured_input(&self) -> Option<u64> {
        match self.sink.measured.load(Ordering::Relaxed) {
            0 => None,
            tokens => Some(tokens),
        }
    }

    /// Call ids continue past `last`, the newest one a loaded record holds.
    pub(super) fn number_calls_after(&self, last: u64) {
        self.sink.calls().after(last);
    }

    /// The turn's steps as the record keeps them, taken once.
    pub(super) fn take_steps(&self) -> (Vec<saya_store::RedactedStep>, u32) {
        self.sink.calls().kept.take()
    }

    /// Starts counting a prompt's usage and steps afresh.
    /// Clears what the last turn kept. A turn that continues a prompt keeps
    /// that prompt's usage.
    pub(super) fn begin_turn(&self, continues: bool) {
        self.sink.calls().kept.take();
        if continues {
            return;
        }
        *self
            .sink
            .usage
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = TurnUsage::default();
    }

    /// The `_meta` the prompt's result carries, when its calls reported usage.
    pub(super) fn usage_meta(&self) -> Option<serde_json::Value> {
        self.sink
            .usage
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .meta()
    }

    /// States the phase the next route change is said in.
    pub(super) fn set_phase(&self, phase: &'static str) {
        *self
            .sink
            .phase
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = phase;
    }

    /// The escalation the turn accepted, taken once.
    pub(super) fn take_escalation(&self) -> Option<saya_agent::RouteChange> {
        self.sink
            .escalated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// The answer the turn said, taken once.
    pub(super) fn take_answer(&self) -> String {
        std::mem::take(
            &mut *self
                .sink
                .answer
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// The connections the run could not open, taken once.
    pub(super) fn take_skipped(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.skipped.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// How the turn that just ended settled, taken once.
    pub(super) fn take_outcome(&self) -> Option<ChatOutcome> {
        self.ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

#[async_trait]
impl ChatFront for AcpFront {
    fn sink(&self) -> Arc<dyn AgentEventSink> {
        Arc::clone(&self.sink) as Arc<dyn AgentEventSink>
    }

    /// Puts the call to the editor and waits for its answer. A cancel, a
    /// closed transport, an error or anything unclear is a no; the answer is
    /// never [`Answer::Always`].
    async fn ask(&self, question: &Question) -> Answer {
        // A worker's call says whose it is, and the worker says it waits.
        let children = self.sink.children.get();
        let worker = children.and_then(|children| children.worker_of(question));
        // It is none of the session's own calls, so it takes no card of theirs.
        let workers = worker.is_some()
            || question.checkout.is_some()
            || question.caller.starts_with("Helper ");
        let call = (!workers).then(|| self.sink.calls().awaiting()).flatten();
        let (id, tool) = match call {
            Some(call) => call,
            None => (self.sink.calls().spare_id(), String::new()),
        };
        let mut params = permission::request(&self.session, &id, &tool, question);
        let _waiting = children
            .zip(worker.as_ref())
            .map(|(children, worker)| children.wait_on(worker));
        if let Some(worker) = &worker {
            params["_meta"]["saya"]["worker"] =
                serde_json::json!({"id": worker.child, "label": worker.title});
        }
        let mut cancelled = self.cancel.subscribe();
        let reply = tokio::select! {
            reply = self.peer.request("session/request_permission", params) => reply,
            _ = cancelled.changed() => return Answer::Deny,
        };
        if reply.as_ref().is_ok_and(|reply| {
            permission::chosen(reply) && permission::answer_of(reply, true) == Answer::Deny
        }) {
            self.sink.calls().rejected(&id);
        }
        let answer = permission::settled(reply.ok(), question.grant.is_some());
        if matches!(answer, Answer::Once | Answer::Session) {
            let update = self.sink.calls().granted(&id);
            if let Some(update) = update {
                self.sink.chunks.send(update).await;
            }
        }
        answer
    }

    async fn ask_escalation(&self, id: u64, ask: &crate::chat::EscalationAsk) -> bool {
        self.put_escalation(id, ask).await
    }

    fn can_obtain_approval(&self) -> bool {
        true
    }

    /// The session shows a worker as a child session and carries its result
    /// into the next prompt, so it offers a background launch.
    fn delivers_background(&self) -> bool {
        true
    }

    fn gone(&self) -> saya_agent::CancellationToken {
        self.peer.gone()
    }

    fn editor(&self) -> Option<Arc<dyn EditorHost>> {
        self.editor.clone()
    }

    fn asker(&self) -> Option<Arc<dyn AskHost>> {
        self.asker.clone()
    }

    fn reminders(&self) -> Option<Arc<dyn ReminderHost>> {
        self.reminders.clone()
    }

    fn sql_events(&self) -> Option<crate::chat::db::SqlEvents> {
        self.sql.clone()
    }

    fn databases_skipped(&self, failures: &[(String, String)]) {
        *self.skipped.lock().unwrap_or_else(PoisonError::into_inner) = failures.to_vec();
    }

    fn emit(&self, event: ChatEvent) {
        match event {
            ChatEvent::TurnEnded(outcome) => {
                *self.ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
            }
            // The session's own words go to the log, one redacted line, never
            // to stdout: stdout is the protocol.
            ChatEvent::Notice { message } => {
                eprintln!("saya acp: {}", super::updates::one_line(&message));
            }
            // A client that did not ask for them has the notice in its log.
            ChatEvent::Spending(notice) if self.spending => {
                let mut params = super::spending::notice(&notice);
                params["sessionId"] = serde_json::json!(self.session);
                self.sink.chunks.notify("_saya/spending/notice", params);
            }
            ChatEvent::Spending(notice) => {
                let words = crate::spending::words::notice(&notice);
                eprintln!("saya acp: {}", super::updates::one_line(&words));
            }
            _ => {}
        }
    }
}
