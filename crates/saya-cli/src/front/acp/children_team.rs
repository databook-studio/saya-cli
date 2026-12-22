//! The team's facts on the session's wire: each change of a worker and each
//! message is a `session_info_update` the host reads live, and the id a worker
//! goes by here is its child session id.

use std::sync::Arc;

use serde_json::json;

use super::team_wire::{message_json, update_frame, worker_json};
use super::{Children, Event, Known, Worker};
use crate::commands::coding::team::{Message, TeamHub, TeamListener, WorkerView};

/// What the team states, in the order it states it.
pub(in crate::front::acp) enum Live {
    Worker(Box<WorkerView>),
    Message(Message),
}

impl Worker {
    /// A fact of the team, sent after the child notifications the run stated
    /// before it, so a worker's id is known when its first update goes out.
    pub(in crate::front::acp) async fn team_fact(&self, live: Live) {
        let Some(team) = self.team_json(&live) else {
            return;
        };
        self.out.send(update_frame(&self.parent, team)).await;
    }

    /// The fact as the protocol states it, or `None` for a worker the host has
    /// no id for.
    fn team_json(&self, live: &Live) -> Option<serde_json::Value> {
        let known = self
            .known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let child = |name: &str| known.iter().find(|worker| worker.agent == name);
        Some(match live {
            Live::Worker(view) => json!({"worker": worker_json(view, &child(&view.id)?.child)}),
            Live::Message(message) => json!({"message": message_json(message, |name| {
                child(name).map_or_else(|| name.to_owned(), |worker| worker.child.clone())
            })}),
        })
    }
}

impl Children {
    /// Hears the session's team: its changes and messages become updates.
    pub(in crate::front::acp) fn bind_team(self: &Arc<Self>, hub: &Arc<TeamHub>) {
        *self
            .hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::downgrade(hub));
        hub.set_listener(Arc::clone(self) as Arc<dyn TeamListener>);
    }

    /// A call of worker `agent`'s waits for the host's answer, or no longer does.
    pub(in crate::front::acp) fn waiting(&self, agent: &str, waiting: bool) {
        let hub = self
            .hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(std::sync::Weak::upgrade);
        if let Some(hub) = hub {
            hub.note_waiting(agent, waiting);
        }
    }

    /// The worker whose agent id is `agent`, as the host knows it.
    pub(in crate::front::acp) fn child_of(&self, agent: &str) -> Option<Known> {
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|worker| worker.agent == agent)
            .cloned()
    }

    /// The agent id of the worker the host knows as `child`.
    pub(in crate::front::acp) fn agent_of(&self, child: &str) -> Option<String> {
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|worker| worker.child == child)
            .map(|worker| worker.agent.clone())
    }

    /// The ids the host knows the workers by.
    pub(in crate::front::acp) fn listed(&self) -> Vec<String> {
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|worker| worker.child.clone())
            .collect()
    }

    /// `name` as a message names its ends: a worker by its child session id.
    pub(in crate::front::acp) fn named(&self, name: &str) -> String {
        self.child_of(name)
            .map_or_else(|| name.to_owned(), |worker| worker.child)
    }
}

/// A worker whose call waits for the host: says so while it does, and stops
/// saying so however the wait ends.
pub(in crate::front::acp) struct Waiting {
    children: Arc<Children>,
    agent: String,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.children.waiting(&self.agent, false);
    }
}

impl Children {
    /// The worker a question to the host comes from, when it comes from one:
    /// named by the checkout its call happens in, or by its line ("Helper
    /// helper-2 wants to ...").
    pub(in crate::front::acp) fn worker_of(
        &self,
        question: &crate::chat::Question,
    ) -> Option<Known> {
        let agent = question
            .checkout
            .as_ref()
            .map(|checkout| checkout.owner.clone())
            .or_else(|| {
                let rest = question.caller.strip_prefix("Helper ")?;
                rest.split_whitespace().next().map(str::to_owned)
            })?;
        self.child_of(&agent)
    }

    /// Marks `worker` as waiting for the host until the guard drops.
    pub(in crate::front::acp) fn wait_on(self: &Arc<Self>, worker: &Known) -> Waiting {
        self.waiting(&worker.agent, true);
        Waiting {
            children: Arc::clone(self),
            agent: worker.agent.clone(),
        }
    }
}

impl TeamListener for Children {
    fn worker(&self, view: &WorkerView) {
        let _ = self
            .events
            .send(Event::Team(Live::Worker(Box::new(view.clone()))));
    }

    fn message(&self, message: &Message) {
        let _ = self
            .events
            .send(Event::Team(Live::Message(message.clone())));
    }
}
