//! What a surface may rely on in every worker state it reads: a sequence that
//! only rises, and the tokens the worker's provider reported.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use saya_agent::SteeringError;

use super::hub::TeamHub;
use super::mail::WorkerMail;
use super::{Message, Status, TeamListener, WorkerView};
use crate::commands::coding::HelperFacts;

struct Mail;

#[async_trait]
impl WorkerMail for Mail {
    fn send_from(&self, _sender: &str, _text: &str) -> Result<(), SteeringError> {
        Ok(())
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        Ok(1)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        Ok(())
    }
    fn is_paused(&self, _ticket: u64) -> bool {
        false
    }
    async fn wait_paused(&self, _ticket: u64) -> bool {
        false
    }
}

#[derive(Default)]
struct Heard(Mutex<Vec<WorkerView>>);

impl TeamListener for Heard {
    fn worker(&self, view: &WorkerView) {
        self.0.lock().unwrap().push(view.clone());
    }
    fn message(&self, _message: &Message) {}
}

fn team() -> (Arc<TeamHub>, Arc<Heard>) {
    let hub = Arc::new(TeamHub::default());
    let heard = Arc::new(Heard::default());
    hub.set_listener(heard.clone());
    for id in ["helper-1", "helper-2"] {
        hub.register(id, id, &HelperFacts::default(), Arc::new(Mail));
    }
    (hub, heard)
}

#[test]
fn every_update_of_a_worker_carries_a_higher_seq_than_the_one_before() {
    let (hub, heard) = team();
    hub.note_step("helper-1", "read a.rs");
    hub.note_step("helper-2", "read b.rs");
    hub.note_file("helper-1", "a.rs");
    hub.note_waiting("helper-1", true);
    hub.note_waiting("helper-1", false);
    hub.finish("helper-1", Status::Done, vec![]);
    let heard = heard.0.lock().unwrap();
    assert!(heard.len() >= 7, "{} updates", heard.len());
    for id in ["helper-1", "helper-2"] {
        let seqs: Vec<u64> = heard
            .iter()
            .filter(|view| view.id == id)
            .map(|view| view.seq)
            .collect();
        assert!(
            seqs.windows(2).all(|pair| pair[0] < pair[1]) && seqs[0] > 0,
            "{id}: {seqs:?}"
        );
    }
    let all: Vec<u64> = heard.iter().map(|view| view.seq).collect();
    assert!(
        all.windows(2).all(|pair| pair[0] < pair[1]),
        "one counter for the session: {all:?}"
    );
}

#[test]
fn a_listed_worker_carries_the_seq_of_its_last_update() {
    let (hub, heard) = team();
    hub.note_step("helper-1", "read a.rs");
    let last = heard.0.lock().unwrap().last().unwrap().seq;
    assert_eq!(hub.worker("helper-1").unwrap().seq, last);
    assert_eq!(hub.workers()[0].seq, last);
    assert!(hub.worker("helper-2").unwrap().seq < last);
}

#[test]
fn tokens_are_none_until_a_request_reports_usage_and_then_a_sum() {
    let (hub, heard) = team();
    assert_eq!(hub.worker("helper-1").unwrap().tokens, None);
    hub.note_usage("helper-1", 10, 5);
    hub.note_usage("helper-1", 7, 0);
    assert_eq!(hub.worker("helper-1").unwrap().tokens, Some((17, 5)));
    assert_eq!(hub.worker("helper-2").unwrap().tokens, None);
    let last = heard.0.lock().unwrap().last().unwrap().clone();
    assert_eq!((last.id.as_str(), last.tokens), ("helper-1", Some((17, 5))));
}

#[test]
fn a_reported_zero_is_a_number_not_an_absence() {
    let (hub, _) = team();
    hub.note_usage("helper-1", 0, 0);
    assert_eq!(hub.worker("helper-1").unwrap().tokens, Some((0, 0)));
}

#[test]
fn usage_after_a_worker_ends_changes_nothing() {
    let (hub, _) = team();
    hub.finish("helper-1", Status::Done, vec![]);
    hub.note_usage("helper-1", 3, 3);
    assert_eq!(hub.worker("helper-1").unwrap().tokens, None);
}
