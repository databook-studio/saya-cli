//! The task behind a session's children: it turns the run's facts into child
//! records and `_saya/childSession` notifications, in order.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use saya_store::{HelperRecord, ParentLink, RedactedTurn, TurnEndKind, TurnEnding};
use serde_json::json;

use super::{
    COST, Event, Known, MARK, MAX_CHILDREN, Open, SUMMARY_CHARS, TITLE_CHARS, TURN_BYTES, Worker,
    bounded,
};
use crate::commands::coding::{CostStop, HelperEnd, HelperFacts, PausedAt};
use crate::front::acp::record::Record;
use crate::front::acp::titles;
use crate::front::acp::updates::one_line;
use crate::front::acp::wire;
use tokio::sync::mpsc;

impl Worker {
    pub(super) async fn serve(mut self, mut queue: mpsc::UnboundedReceiver<Event>) {
        while let Some(event) = queue.recv().await {
            match event {
                Event::Started {
                    agent,
                    description,
                    prompt,
                    facts,
                } => self.started(agent, &description, &prompt, facts).await,
                Event::Team(live) => self.team_fact(live).await,
                Event::Finished {
                    agent,
                    end,
                    report,
                    cost,
                } => {
                    if let Some(open) = self.open.remove(&agent) {
                        self.finish(open, end, &report, cost.as_ref()).await;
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
                        self.finish(open, end, report, None).await;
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
        let name = self.titles.then(|| titles::worker_name(prompt)).flatten();
        let open = Open {
            id: crate::commands::coding::generate_job_id().to_string(),
            title: if line.is_empty() {
                name.clone().unwrap_or_else(|| "helper".to_owned())
            } else {
                line
            },
            name,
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
        self.running(|running| running.insert(open.id.clone()));
        self.write(&open, "running", "", None).await;
        self.announce(&open, "running", None).await;
        self.open.insert(agent, open);
    }

    async fn finish(&self, open: Open, end: HelperEnd, report: &str, cost: Option<&CostStop>) {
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
        let cost = cost.filter(|_| end == HelperEnd::Failed);
        self.write(&open, status, &report, cost).await;
        self.running(|running| running.remove(&open.id));
        let summary: String = one_line(&report).chars().take(SUMMARY_CHARS).collect();
        self.announce(&open, status, Some((&summary, cost))).await;
    }

    /// `ended` is the summary of one that ended, and the cost it stopped on.
    async fn announce(&self, open: &Open, status: &str, ended: Option<(&str, Option<&CostStop>)>) {
        let mut params = json!({
            "sessionId": self.parent,
            "parentSessionId": self.parent,
            "childSessionId": open.id,
            "title": open.title,
            "status": status,
        });
        if let Some((summary, cost)) = ended {
            if !summary.is_empty() {
                params["summary"] = json!(summary);
            }
            if let Some(cost) = cost {
                params["stopped"] = crate::front::acp::client_words::cost_stop(cost);
            }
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

    fn running(&self, change: impl FnOnce(&mut HashSet<String>) -> bool) {
        let running = self.running.lock();
        change(&mut running.unwrap_or_else(std::sync::PoisonError::into_inner));
    }

    /// Writes the child's record: its one turn, as far as it has gone, how the
    /// helper stands and the limit it stopped on.
    async fn write(&self, open: &Open, status: &str, report: &str, cost: Option<&CostStop>) {
        let mut record = self.template.clone();
        record.id = open.id.clone();
        record.title.clone_from(&open.name);
        record.helper = Some(HelperRecord {
            description: open.title.clone(),
            status: status.to_owned(),
        });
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
            ended: cost.map(|CostStop(limit)| {
                let mut ending = TurnEnding::new(TurnEndKind::Paused, "");
                ending.guard = Some(COST.to_owned());
                ending.limit = limit.as_ref().and_then(PausedAt::kept);
                ending
            }),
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
