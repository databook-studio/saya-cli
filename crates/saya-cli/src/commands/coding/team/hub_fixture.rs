//! Shared fixtures for the team-state tests: a mailbox that records what
//! reaches it, a worker's facts, and a team over such mailboxes.

use std::sync::{Arc, Mutex};

use saya_agent::{BackgroundResults, SteeringError};

use super::hub::TeamHub;
use super::mail::WorkerMail;
use crate::commands::coding::HelperFacts;

#[derive(Default)]
pub(super) struct Mail {
    pub(super) got: Mutex<Vec<String>>,
    pub(super) full: Mutex<bool>,
    pub(super) paused: Mutex<Vec<&'static str>>,
}

#[async_trait::async_trait]
impl WorkerMail for Mail {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        if *self.full.lock().unwrap() {
            return Err(SteeringError::Full);
        }
        self.got
            .lock()
            .unwrap()
            .push(format!("From {sender}: {text}"));
        Ok(())
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        self.paused.lock().unwrap().push("pause");
        Ok(1)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        self.paused.lock().unwrap().push("resume");
        Ok(())
    }
    fn is_paused(&self, _ticket: u64) -> bool {
        true
    }
    async fn wait_paused(&self, _ticket: u64) -> bool {
        true
    }
}

pub(super) fn facts(write: bool) -> HelperFacts {
    HelperFacts {
        background: true,
        profile: "wone".into(),
        provider: "openai_compatible".into(),
        model: "worker-model".into(),
        agent_type: if write { "general" } else { "explore" }.into(),
        skills: vec!["review".into()],
        allow_write: write,
    }
}

pub(super) fn team(ids: &[&str]) -> (Arc<TeamHub>, Vec<Arc<Mail>>, BackgroundResults) {
    let hub = Arc::new(TeamHub::default());
    let results = BackgroundResults::default();
    hub.bind_lead(results.clone());
    let mails: Vec<Arc<Mail>> = ids.iter().map(|_| Arc::new(Mail::default())).collect();
    for (id, mail) in ids.iter().zip(&mails) {
        hub.register(id, &format!("label of {id}"), &facts(false), mail.clone());
    }
    (hub, mails, results)
}

pub(super) fn lead_reads(results: &BackgroundResults) -> Vec<String> {
    let mut messages = Vec::new();
    results.deliver(&mut messages);
    messages.into_iter().map(|m| m.content).collect()
}
