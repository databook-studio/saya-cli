//! How the hub's records read: a worker as a surface sees it, one line of
//! text, and the reads the surfaces share.

use std::sync::Arc;
use std::time::Instant;

use super::hub::{Rec, TeamHub};
use super::mail::WorkerMail;
use super::{Message, Status, Tail, WorkerView};

/// One redacted line of at most `chars` characters.
pub(super) fn line(text: &str, chars: usize) -> String {
    let clean: String = saya_types::redact(text)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(chars)
        .collect()
}

pub(super) fn view(rec: &Rec, now: Instant) -> WorkerView {
    let status = if rec.status == Status::Running && rec.waiting > 0 {
        Status::WaitingApproval
    } else {
        rec.status
    };
    let files = rec.changed.clone().unwrap_or_else(|| rec.touched.clone());
    WorkerView {
        id: rec.id.clone(),
        label: rec.label.clone(),
        facts: rec.facts.clone(),
        status,
        step: rec.step.clone(),
        elapsed_ms: u64::try_from(
            rec.ended
                .unwrap_or(now)
                .saturating_duration_since(rec.started)
                .as_millis(),
        )
        .unwrap_or(u64::MAX),
        has_changes: !files.is_empty(),
        seq: rec.seq,
        tokens: rec.usage,
        cost_stop: rec.cost_stop.clone(),
        tail: (!status.is_live()).then(|| tail(rec)),
        files,
    }
}

pub(super) fn tail(rec: &Rec) -> Tail {
    Tail {
        files: rec.changed.clone().unwrap_or_else(|| rec.touched.clone()),
        tests: rec.tests.clone(),
        open: rec.open.clone(),
    }
}

impl TeamHub {
    pub(crate) fn workers(&self) -> Vec<WorkerView> {
        let now = Instant::now();
        self.lock().recs.iter().map(|rec| view(rec, now)).collect()
    }

    pub(crate) fn worker(&self, agent: &str) -> Option<WorkerView> {
        let now = Instant::now();
        self.lock()
            .recs
            .iter()
            .find(|rec| rec.id == agent)
            .map(|rec| view(rec, now))
    }

    /// The newest `limit` messages, oldest first.
    pub(crate) fn messages(&self, limit: usize) -> Vec<Message> {
        let inner = self.lock();
        let skip = inner.messages.len().saturating_sub(limit);
        inner.messages.iter().skip(skip).cloned().collect()
    }

    pub(crate) fn mail_of(&self, agent: &str) -> Option<Arc<dyn WorkerMail>> {
        self.lock()
            .recs
            .iter()
            .find(|rec| rec.id == agent)
            .map(|rec| Arc::clone(&rec.mail))
    }

    pub(crate) fn tail_of(&self, agent: &str) -> Tail {
        self.lock()
            .recs
            .iter()
            .find(|rec| rec.id == agent)
            .map(tail)
            .unwrap_or_default()
    }
}
