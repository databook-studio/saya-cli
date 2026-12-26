//! The surface a chat session drives, and the only thing it talks to.
//!
//! One front per session, shared by the root turn and every helper: it owns the
//! engine event sink the turn is built with, answers the calls put to the
//! operator, and receives the session's own events. What any of it looks like
//! is the front's business — the session never renders and never prompts.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::AgentEventSink;

use super::{ChatEvent, EscalationAsk, Question};
use crate::agent::tools::consent::Answer;

/// The surface one session drives.
#[async_trait]
pub(crate) trait ChatFront: Send + Sync {
    /// The sink a turn is built with: the engine's own stream, so text, tool
    /// steps and metrics reach the surface without the session re-emitting
    /// them.
    fn sink(&self) -> Arc<dyn AgentEventSink>;

    /// Puts one call to the user and returns the answer. A front with nobody
    /// to ask — no terminal, a non-interactive run — answers [`Answer::Deny`]
    /// without waiting.
    async fn ask(&self, question: &Question) -> Answer;

    /// Puts a stuck run's offer to move to the stronger endpoint. The default
    /// is an ordinary question: a yes of either kind moves, anything else
    /// stays. A host with a card of its own for it overrides this.
    async fn ask_escalation(&self, id: u64, ask: &EscalationAsk) -> bool {
        self.ask(&ask.question(id)).await != Answer::Deny
    }

    /// Whether this front can obtain a per-call approval at all: an ask this
    /// surface can put to somebody, not merely a reader it may take answers
    /// from. It is the fact a write-shaped tool's advertisement is decided
    /// from, so the closed shape — a front with nobody to ask — is the
    /// default: such a front offers nothing whose call it could not ask about.
    fn can_obtain_approval(&self) -> bool {
        false
    }

    /// Whether this front is an interactive session that can show a helper's
    /// notice and carry its result into a later message: the fact the `helpers`
    /// tool's `background` argument is offered from. Closed by default, so
    /// `saya -p`, a non-interactive run and a turn file never offer it.
    fn delivers_background(&self) -> bool {
        false
    }

    /// Fires when whoever this front talks to has gone, so that nothing waits
    /// for an MCP server on their behalf. By default it never does.
    fn gone(&self) -> saya_agent::CancellationToken {
        saya_agent::CancellationToken::new()
    }

    /// The editor this surface can ask to insert text, when its host said it
    /// has one. Closed by default: a front with no editor offers the run no
    /// tool for it, so its requests carry no byte of the feature.
    fn editor(&self) -> Option<Arc<dyn super::EditorHost>> {
        None
    }

    /// The user this surface can put a question to in words, when its host said
    /// it can show one. Closed by default, like the editor: a front with nobody
    /// to ask offers the run no tool for it.
    fn asker(&self) -> Option<Arc<dyn super::AskHost>> {
        None
    }

    /// The host's reminders, when it said it keeps them. Closed by default: a
    /// front with none offers the run no tool for them.
    fn reminders(&self) -> Option<Arc<dyn super::ReminderHost>> {
        None
    }

    /// The host's hook for structured SQL events, when it asked for them. Closed
    /// by default: a front that did not ask installs nothing, so no event is
    /// built and no byte of one is sent.
    fn sql_events(&self) -> Option<super::db::SqlEvents> {
        None
    }

    /// The connections the run could not open, by name with the connector's
    /// reason, told once as the run is composed. Most surfaces say the primary
    /// one in their own voice; a host that supplied the connections reads them.
    fn databases_skipped(&self, _failures: &[(String, String)]) {}

    /// Hands the surface the run's running work once the run is composed, so
    /// its panel can list helpers and stop them. A surface with no panel keeps
    /// the default: nothing to hold.
    fn attach_work(&self, _work: Arc<dyn super::Work>) {}

    /// Delivers one session event to the surface.
    fn emit(&self, event: ChatEvent);
}
