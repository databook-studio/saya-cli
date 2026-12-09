//! One session: a run composed exactly as the full-screen surface composes its
//! own, driven through the same chat session, with this protocol's front.

use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

use saya_agent::ApprovalPolicy;
use saya_store::RedactedSession;
use serde_json::json;

use super::front::AcpFront;
use super::server::{Out, Settings};
use super::updates::{Chunks, Stop, stop_of};
use crate::agent::turn_config::PromptOverrides;
use crate::chat::{Admission, ChatFront, ChatSession};
use crate::interactive::session::line_chat::{Line, LineSession, open_surface};
use crate::interactive::session::tasks::SessionTasks;
use crate::plugins::database::DatabaseBudget;
use crate::render::RenderFormat;

pub(super) struct Session {
    pub(super) id: String,
    chat: Arc<ChatSession>,
    front: Arc<AcpFront>,
    /// Holds the run, and with it the folder's lease, for the session's life.
    _line: Line,
    /// A prompt is running: the next one is refused rather than queued.
    pub(super) busy: Cell<bool>,
}

/// The facts a session's run is composed from. The mode is `ask` and approvals
/// cannot cross the protocol yet, so nothing that needs one is advertised.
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
        can_prompt: false,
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
pub(super) async fn open(
    settings: &Settings,
    out: Out,
    id: String,
    cwd: &Path,
) -> Result<Session, String> {
    let parts = line_session(settings, &id, cwd)?;
    let thinking = parts.runtime.resolved.ai.show_thinking;
    let front = Arc::new(AcpFront::new(Chunks::new(out, &id), thinking));
    let record = RedactedSession {
        id: id.clone(),
        ..RedactedSession::default()
    };
    let opened = open_surface(parts, &record, Arc::clone(&front) as Arc<dyn ChatFront>).await?;
    let line = opened.into_line();
    let chat = line
        .chat()
        .ok_or_else(|| "the session's run could not be opened".to_owned())?;
    Ok(Session {
        id,
        chat,
        front,
        _line: line,
        busy: Cell::new(false),
    })
}

impl Session {
    /// Runs one turn on `text`: the stop reason it answers with, or the
    /// redacted one-line failure.
    pub(super) async fn prompt(&self, text: String) -> Result<&'static str, String> {
        let admission = self.chat.send(text).await;
        let outcome = self.front.take_outcome();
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

    /// Asks the turn in flight to stop.
    pub(super) async fn cancel(&self) {
        self.chat.cancel().await;
    }

    /// Closes the run: the lease is released and the session ends.
    pub(super) async fn close(&self) {
        let _ = self.chat.quit().await;
    }
}
