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

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use saya_store::{ParentLink, RedactedSession, RedactedTurn};
use serde_json::json;

use super::record::Record;
use super::server::Out;
use super::updates::one_line;
use super::wire;
use crate::commands::coding::{HelperEnd, HelperFacts, HelperObserver};
use tokio::sync::{mpsc, oneshot};

/// The most child sessions one session makes.
pub(super) const MAX_CHILDREN: usize = 64;
/// The prefix of the parent link's `rotation_id` that marks a child.
const MARK: &str = "child-";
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

struct Open {
    id: String,
    title: String,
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
    /// The session's team, once its run states it.
    hub: Mutex<Option<std::sync::Weak<crate::commands::coding::team::TeamHub>>>,
}

/// The task that turns the run's facts into records and notifications.
struct Worker {
    out: Out,
    parent: String,
    session_dir: PathBuf,
    /// The parent's own facts (provider, model, folder) a child's record
    /// states, with no conversation of the parent's.
    template: RedactedSession,
    made: usize,
    open: HashMap<String, Open>,
    cancelling: Arc<AtomicBool>,
    known: Arc<Mutex<Vec<Known>>>,
}

impl Children {
    /// The session's children. The task that serves them runs on the current
    /// local set and ends with the session.
    pub(super) fn new(
        out: Out,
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
        // A child opened by another surface is read-only there too.
        template.approval_mode = "read-only".to_owned();
        template.agent_mode = String::new();
        let (events, queue) = mpsc::unbounded_channel();
        let cancelling = Arc::new(AtomicBool::new(false));
        let known = Arc::new(Mutex::new(Vec::new()));
        let worker = Worker {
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
            hub: Mutex::new(None),
        }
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

    fn finished(&self, agent: &str, end: HelperEnd, report: &str) {
        let _ = self.events.send(Event::Finished {
            agent: agent.to_owned(),
            end,
            report: report.to_owned(),
        });
    }
}

impl Worker {
    async fn serve(mut self, mut queue: mpsc::UnboundedReceiver<Event>) {
        while let Some(event) = queue.recv().await {
            match event {
                Event::Started {
                    agent,
                    description,
                    prompt,
                    facts,
                } => self.started(agent, &description, &prompt, facts).await,
                Event::Team(live) => self.team_fact(live).await,
                Event::Finished { agent, end, report } => {
                    if let Some(open) = self.open.remove(&agent) {
                        self.finish(open, end, &report).await;
                    }
                }
                Event::EndTurn { cancelled, done } => {
                    let end = if cancelled {
                        HelperEnd::Cancelled
                    } else {
                        HelperEnd::Failed
                    };
                    let report = if cancelled {
                        "the helper was cancelled"
                    } else {
                        "the helper did not report: its turn ended"
                    };
                    // A background worker outlives the turn: only the helpers
                    // the turn held in the foreground end with it.
                    let (kept, rest): (HashMap<String, Open>, HashMap<String, Open>) =
                        std::mem::take(&mut self.open)
                            .into_iter()
                            .partition(|(_, open)| open.facts.background);
                    self.open = kept;
                    for open in rest.into_values() {
                        self.finish(open, end, report).await;
                    }
                    self.cancelling.store(false, Ordering::Release);
                    let _ = done.send(());
                }
            }
        }
    }

    /// A helper was admitted: the child session it makes, announced as running.
    async fn started(
        &mut self,
        agent: String,
        description: &str,
        prompt: &str,
        facts: HelperFacts,
    ) {
        if self.made >= MAX_CHILDREN {
            return;
        }
        self.made += 1;
        let line: String = one_line(description).chars().take(TITLE_CHARS).collect();
        let open = Open {
            id: crate::commands::coding::generate_job_id().to_string(),
            title: if line.is_empty() {
                "helper".to_owned()
            } else {
                line
            },
            prompt: bounded(prompt, TURN_BYTES),
            number: self.made,
            facts,
        };
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Known {
                agent: agent.clone(),
                child: open.id.clone(),
                title: open.title.clone(),
            });
        self.write(&open, "").await;
        self.announce(&open, "running", None).await;
        self.open.insert(agent, open);
    }

    async fn finish(&self, open: Open, end: HelperEnd, report: &str) {
        let end = match end {
            HelperEnd::Failed
                if !open.facts.background && self.cancelling.load(Ordering::Acquire) =>
            {
                HelperEnd::Cancelled
            }
            other => other,
        };
        let status = match end {
            HelperEnd::Done => "done",
            HelperEnd::Failed => "failed",
            HelperEnd::Cancelled => "cancelled",
        };
        let report = bounded(report, TURN_BYTES);
        self.write(&open, &report).await;
        let summary: String = one_line(&report).chars().take(SUMMARY_CHARS).collect();
        self.announce(&open, status, Some(&summary)).await;
    }

    async fn announce(&self, open: &Open, status: &str, summary: Option<&str>) {
        let mut params = json!({
            "sessionId": self.parent,
            "parentSessionId": self.parent,
            "childSessionId": open.id,
            "title": open.title,
            "status": status,
        });
        if let Some(summary) = summary.filter(|text| !text.is_empty()) {
            params["summary"] = json!(summary);
        }
        let facts = &open.facts;
        params["background"] = json!(facts.background);
        params["label"] = json!(open.title);
        params["profile"] = json!(facts.profile);
        params["provider"] = json!(facts.provider);
        params["model"] = json!(facts.model);
        params["agentType"] = json!(facts.agent_type);
        params["skills"] = json!(facts.skills);
        params["allowWrite"] = json!(facts.allow_write);
        self.out
            .send(wire::notification("_saya/childSession", params))
            .await;
    }

    /// Writes the child's record: its one turn, as far as it has gone.
    async fn write(&self, open: &Open, report: &str) {
        let mut record = self.template.clone();
        record.id = open.id.clone();
        record.parent = Some(ParentLink {
            id: self.parent.clone(),
            rotation_id: format!("{MARK}{}", open.number),
        });
        let user = if open.prompt.is_empty() {
            &open.title
        } else {
            &open.prompt
        };
        record.turns.push(RedactedTurn {
            user: user.clone(),
            assistant: report.to_owned(),
            ..RedactedTurn::default()
        });
        if let Err(error) = Record::write(&self.session_dir, record).await {
            eprintln!(
                "saya acp: a child session record was not saved: {}",
                one_line(&error)
            );
        }
    }
}
