//! The session's front over the protocol: engine events become `session/update`
//! frames, and a settled turn is held for the prompt that asked for it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink, UsageCall};

use super::editor::AcpEditor;
use super::peer::Peer;
use super::permission;
use super::plan;
use super::schema::Offers;
use super::tool_report::Calls;
use super::turn_usage::TurnUsage;
use super::updates::{Chunks, Kind};
use crate::agent::tools::consent::Answer;
use crate::chat::{ChatEvent, ChatFront, ChatOutcome, EditorHost, Question};
use crate::interactive::session::tasks::SessionTasks;

/// The one line sent when a stream was cut and the answer starts over: the
/// protocol has no way to retract text already sent.
const RETRYING: &str = "retrying after a stream interruption\n";

/// What the engine's stream is turned into.
pub(super) struct Sink {
    chunks: Chunks,
    /// `[ui] show_thinking`: reasoning is shown only when the user asked for it.
    thinking: bool,
    calls: Mutex<Calls>,
    /// The words of the turn's answer so far: what its record keeps.
    answer: Mutex<String>,
    /// The session's task list: read when the model writes it, for a plan update.
    tasks: Mutex<Option<SessionTasks>>,
    /// The model's context window in tokens; zero when it is not known, and
    /// then no usage update is sent.
    window: AtomicU64,
    /// What this prompt's answering calls reported so far.
    usage: Mutex<TurnUsage>,
    /// The input tokens of the last answering call the provider reported:
    /// what the context was measured at. Zero until one reported.
    measured: AtomicU64,
}

impl Sink {
    pub(super) fn calls(&self) -> std::sync::MutexGuard<'_, Calls> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.chunks
    }
}

#[async_trait]
impl AgentEventSink for Sink {
    async fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::AssistantText { text } => {
                self.answer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_str(&text);
                self.chunks.push(Kind::Message, &text).await;
            }
            AgentEvent::ReasoningText { text } if self.thinking => {
                self.chunks.push(Kind::Thought, &text).await;
            }
            AgentEvent::TurnReset => {
                // The retried stream says the whole answer again.
                self.answer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
                self.chunks.push(Kind::Thought, RETRYING).await;
            }
            AgentEvent::TurnStarted => self.calls().new_turn(),
            AgentEvent::Usage {
                call: UsageCall::Answer,
                usage,
            } => {
                self.usage
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .add(&usage);
                self.measured.store(usage.input_tokens, Ordering::Relaxed);
                let size = self.window.load(Ordering::Relaxed);
                if size > 0 {
                    self.chunks
                        .send(plan::usage(usage.input_tokens, size))
                        .await;
                }
            }
            AgentEvent::ToolCompleted {
                name, caller: None, ..
            } if name == "checklist" => {
                let list = self
                    .tasks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .map(SessionTasks::current);
                if let Some(list) = list {
                    self.chunks.send(plan::plan(&list)).await;
                }
            }
            // A helper's own calls are the helper's: only the root's are reported.
            AgentEvent::ToolRequested {
                name,
                arguments,
                caller: None,
                ..
            } => {
                let call = self.calls().requested(&name, &arguments);
                self.chunks.send(call).await;
            }
            AgentEvent::ToolCompleted {
                name,
                summary,
                output,
                caller: None,
            } => {
                let update = self.calls().completed(&name, &summary, output.as_deref());
                if let Some(update) = update {
                    self.chunks.send(update).await;
                }
            }
            AgentEvent::ToolDenied {
                name,
                reason,
                caller: None,
                ..
            } => {
                let update = self.calls().denied(&name, &reason);
                if let Some(update) = update {
                    self.chunks.send(update).await;
                }
            }
            _ => {}
        }
    }
}

/// One session's front.
pub(super) struct AcpFront {
    sink: Arc<Sink>,
    ended: Mutex<Option<ChatOutcome>>,
    peer: Arc<Peer>,
    session: String,
    /// Fired when the editor cancels: a question waiting on it is a no.
    cancel: tokio::sync::watch::Sender<u64>,
    /// The client's editor, when it advertised it can insert text.
    editor: Option<Arc<dyn EditorHost>>,
    /// The host's hook for structured SQL events, when it asked for them.
    sql: Option<crate::chat::db::SqlEvents>,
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
        let sink = Arc::new(Sink {
            chunks,
            thinking,
            calls: Mutex::default(),
            answer: Mutex::default(),
            tasks: Mutex::new(None),
            window: AtomicU64::new(0),
            usage: Mutex::default(),
            measured: AtomicU64::new(0),
        });
        let sql = offers
            .sql_events
            .then(|| super::db::sql_events(&sink))
            .flatten();
        Self {
            editor,
            sql,
            skipped: Mutex::default(),
            peer,
            session: session.to_owned(),
            cancel: tokio::sync::watch::channel(0).0,
            sink,
            ended: Mutex::new(None),
        }
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.sink.chunks
    }

    /// Reads this task list when the model writes it, to send the plan.
    pub(super) fn watch(&self, tasks: SessionTasks) {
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

    /// Starts counting a prompt's usage afresh.
    pub(super) fn reset_usage(&self) {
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
        let call = self.sink.calls().awaiting();
        let (id, tool) = match call {
            Some(call) => call,
            None => (self.sink.calls().spare_id(), String::new()),
        };
        let params = permission::request(&self.session, &id, &tool, question);
        let mut cancelled = self.cancel.subscribe();
        let reply = tokio::select! {
            reply = self.peer.request("session/request_permission", params) => reply,
            _ = cancelled.changed() => return Answer::Deny,
        };
        let answer = match reply {
            Ok(reply) => permission::answer_of(&reply, question.grant.is_some()),
            Err(_) => Answer::Deny,
        };
        if matches!(answer, Answer::Once | Answer::Session) {
            let update = self.sink.calls().granted(&id);
            if let Some(update) = update {
                self.sink.chunks.send(update).await;
            }
        }
        answer
    }

    fn can_obtain_approval(&self) -> bool {
        true
    }

    fn editor(&self) -> Option<Arc<dyn EditorHost>> {
        self.editor.clone()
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
            _ => {}
        }
    }
}
