//! Child sessions: a helper the model starts is a read-only session of its own
//! under the session that started it, for a host to nest under it.
//!
//! The parent announces each one with the notification `_saya/childSession`
//! (`sessionId` and `parentSessionId` the parent, `childSessionId`, `title`,
//! `status` of `running`, `done`, `failed` or `cancelled`, and `summary` once
//! the helper ended). The child's record holds one turn: the assignment the
//! model gave and the helper's report. It is written when the helper starts
//! (so it can be loaded while it runs) and again when it ends, and it carries a
//! parent link marked as a child's, so `session/list` can say whose it is and
//! `session/load` opens it for reading only. A helper's own tool calls are not
//! part of it.
//!
//! The run states each helper's start and end through a
//! [`HelperObserver`]; the facts are handed to a task of the session's own,
//! which writes the records and sends the notifications in order, and a turn
//! waits for it to catch up before it answers. A turn that ends with a helper
//! still open (the host cancelled, or the turn failed) ends it too. At most
//! [`MAX_CHILDREN`] are made per session: past that the helpers still run,
//! with no child session of their own.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use saya_store::RedactedSession;

use serde_json::{Value, json};

use super::server::Out;
use crate::commands::coding::{CostStop, HelperEnd, HelperFacts, HelperObserver};
use tokio::sync::{mpsc, oneshot};

/// The most child sessions one session makes.
pub(super) const MAX_CHILDREN: usize = 64;
/// The prefix of the parent link's `rotation_id` that marks a child.
const MARK: &str = saya_store::CHILD_ROTATION_MARK;
/// The longest title, in characters.
const TITLE_CHARS: usize = 80;
/// The longest summary a notification carries, in characters.
pub(super) const SUMMARY_CHARS: usize = 1000;
/// The most bytes of a side of the child's one turn.
const TURN_BYTES: usize = 8 * 1024;

/// The parent a child record names, or `None` for any other record.
pub(super) fn parent_of(record: &RedactedSession) -> Option<&str> {
    let link = record.parent.as_ref()?;
    link.rotation_id
        .starts_with(MARK)
        .then_some(link.id.as_str())
}

/// The guard a helper's record names when a spending limit stopped it.
const COST: &str = "cost";

/// What a helper's session says of itself in `_meta.saya`. `live`: this engine
/// is running the helper; one whose engine ended did not finish.
pub(super) fn meta(record: &RedactedSession, parent: &str, live: bool) -> Value {
    let mut saya = json!({ "parentSessionId": parent });
    let Some(helper) = &record.helper else {
        return saya;
    };
    saya["description"] = json!(helper.description);
    saya["status"] = match helper.status.as_str() {
        "running" if !live => json!("failed"),
        status => json!(status),
    };
    let ended = record.turns.last().and_then(|turn| turn.ended.as_ref());
    if let Some(ended) = ended.filter(|ended| ended.guard.as_deref() == Some(COST)) {
        let limit = crate::commands::coding::PausedAt::of_ending(ended);
        saya["stopped"] = super::client_words::cost_stop(&CostStop(limit));
    }
    saya
}

fn bounded(text: &str, bytes: usize) -> String {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    saya_types::redact(&text[..end])
}

/// A worker as the host knows it: the engine's id for it, the child session it
/// is announced as and the title that session carries.
#[derive(Clone)]
pub(super) struct Known {
    pub(super) agent: String,
    pub(super) child: String,
    pub(super) title: String,
}

#[path = "children_team.rs"]
mod team;
use team::Live;
/// Review and apply of a writing worker's changes.
#[path = "team_apply.rs"]
mod team_apply;
/// The team's methods on the protocol, beside the children they name.
#[path = "team.rs"]
pub(super) mod team_wire;
/// The task that writes the child records and sends the notifications.
#[path = "children_worker.rs"]
mod worker;

struct Open {
    id: String,
    title: String,
    /// The record's short name, from the task.
    name: Option<String>,
    prompt: String,
    number: usize,
    facts: HelperFacts,
}

/// What the run states, in the order it states it.
enum Event {
    Started {
        agent: String,
        description: String,
        prompt: String,
        facts: HelperFacts,
    },
    Finished {
        agent: String,
        end: HelperEnd,
        report: String,
        cost: Option<CostStop>,
    },
    /// The turn ended: everything before this is sent, then what is open ends.
    EndTurn {
        cancelled: bool,
        done: oneshot::Sender<()>,
    },
    /// A fact of the team: a worker changed, or a message was sent.
    Team(Live),
}

/// One session's children: the run's view of its helpers, and the host's.
pub(super) struct Children {
    events: mpsc::UnboundedSender<Event>,
    /// The host cancelled the turn: a helper that ends while this is set was
    /// stopped by it, however the engine words its own report.
    cancelling: Arc<AtomicBool>,
    /// Every worker announced, by the id the engine and the host each use.
    known: Arc<Mutex<Vec<Known>>>,
    /// The child sessions whose helper is running now.
    running: Arc<Mutex<HashSet<String>>>,
    /// The session's team, once its run states it.
    hub: Mutex<Option<std::sync::Weak<crate::commands::coding::team::TeamHub>>>,
}

/// The task that turns the run's facts into records and notifications.
struct Worker {
    out: Out,
    /// The host asked for titles: a child is named from its task.
    titles: bool,
    parent: String,
    session_dir: PathBuf,
    /// The parent's own facts (provider, model, folder) a child's record
    /// states, with no conversation of the parent's.
    template: RedactedSession,
    made: usize,
    open: HashMap<String, Open>,
    cancelling: Arc<AtomicBool>,
    known: Arc<Mutex<Vec<Known>>>,
    running: Arc<Mutex<HashSet<String>>>,
}

impl Children {
    /// The session's children. The task that serves them runs on the current
    /// local set and ends with the session.
    pub(super) fn new(
        (out, titles): (Out, bool),
        parent: &str,
        session_dir: PathBuf,
        mut template: RedactedSession,
    ) -> Self {
        template.turns.clear();
        template.messages.clear();
        template.task_list = Default::default();
        template.run = None;
        template.continuation = None;
        template.compaction_summary = None;
        template.direct_commands = 0;
        template.title = None;
        // A child opened by another surface is read-only there too.
        template.approval_mode = "read-only".to_owned();
        template.agent_mode = String::new();
        let (events, queue) = mpsc::unbounded_channel();
        let cancelling = Arc::new(AtomicBool::new(false));
        let known = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::<Mutex<HashSet<String>>>::default();
        let worker = Worker {
            running: Arc::clone(&running),
            titles,
            known: Arc::clone(&known),
            cancelling: Arc::clone(&cancelling),
            out,
            parent: parent.to_owned(),
            session_dir,
            template,
            made: 0,
            open: HashMap::new(),
        };
        tokio::task::spawn_local(worker.serve(queue));
        Self {
            events,
            cancelling,
            known,
            running,
            hub: Mutex::new(None),
        }
    }

    /// Whether the helper of child session `id` is running now.
    pub(super) fn is_running(&self, id: &str) -> bool {
        let running = self.running.lock();
        (running.unwrap_or_else(std::sync::PoisonError::into_inner)).contains(id)
    }

    /// The host cancelled the turn in flight.
    pub(super) fn cancelling(&self) {
        self.cancelling.store(true, Ordering::Release);
    }

    /// The turn ended: a helper still open ended with it. Returns once every
    /// fact the run stated is sent, so the turn's answer never overtakes a
    /// child's notification.
    pub(super) async fn end_turn(&self, cancelled: bool) {
        let (done, sent) = oneshot::channel();
        if self.events.send(Event::EndTurn { cancelled, done }).is_ok() {
            let _ = sent.await;
        }
    }
}

impl HelperObserver for Children {
    fn started(&self, agent: &str, description: &str, prompt: &str, facts: &HelperFacts) {
        let _ = self.events.send(Event::Started {
            agent: agent.to_owned(),
            description: description.to_owned(),
            prompt: prompt.to_owned(),
            facts: facts.clone(),
        });
    }

    fn finished(&self, agent: &str, end: HelperEnd, report: &str, cost: Option<&CostStop>) {
        let _ = self.events.send(Event::Finished {
            agent: agent.to_owned(),
            end,
            report: report.to_owned(),
            cost: cost.cloned(),
        });
    }
}
