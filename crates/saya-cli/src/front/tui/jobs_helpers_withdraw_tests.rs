//! A stopped helper's ask is withdrawn: its card leaves the screen, a held ask
//! is dropped, and the ask itself resolves as denied. Nothing answers it later.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ratatui::crossterm::event::KeyCode;
use tokio::sync::mpsc;

use super::jobs::JobReport;
use super::jobs_fixture::{card, model, press};
use super::msg::{Msg, Worker};
use super::run_front::Forward;
use super::update::update;
use super::view::jobs::State;
use super::view::jobs_fixture::helper_running;
use crate::agent::tools::consent::Answer;
use crate::chat::{ChatEvent, ChatFront, Question, Work};
use crate::commands::coding::HelperRow;
use crate::slash::StopTarget;

fn ask(id: u64) -> Msg {
    Msg::Chat(ChatEvent::Question(Question {
        id,
        caller: String::from("helper-2: run a shell command"),
        facts: String::from("$ ls"),
        background: Some(String::from("helper-2")),
        ..Default::default()
    }))
}

fn report(state: State) -> Msg {
    let mut helper = helper_running();
    helper.state = state;
    Msg::Worker(Worker {
        job: Some(JobReport::Helpers(vec![helper])),
        ..Worker::default()
    })
}

fn with_helper() -> super::model::Model {
    let mut model = model();
    update(&mut model, report(State::Running));
    model
}

#[test]
fn a_stopped_helpers_open_card_is_withdrawn() {
    let mut model = with_helper();
    update(&mut model, ask(5));
    assert_eq!(model.card().map(|card| card.id), Some(5));
    update(&mut model, report(State::Stopped));
    assert!(model.card().is_none(), "the card left with its helper");
}

#[test]
fn a_stopped_helpers_held_ask_is_dropped_and_never_promoted() {
    let mut model = with_helper();
    model.insert("typing");
    update(&mut model, ask(5));
    assert_eq!(model.approvals_waiting(), 1);
    update(&mut model, report(State::Stopped));
    assert_eq!(model.approvals_waiting(), 0);
    for _ in 0..6 {
        update(&mut model, press(KeyCode::Backspace));
    }
    assert!(model.card().is_none(), "nothing left to promote");
}

#[test]
fn withdrawing_a_card_hands_the_slot_to_the_next_ask() {
    let mut model = with_helper();
    update(&mut model, ask(5));
    update(&mut model, card(1));
    update(&mut model, report(State::Stopped));
    assert_eq!(model.card().map(|card| card.id), Some(1));
}

#[test]
fn a_running_helpers_card_stays() {
    let mut model = with_helper();
    update(&mut model, ask(5));
    update(&mut model, report(State::Running));
    assert_eq!(model.card().map(|card| card.id), Some(5));
}

/// Work whose one helper can be stopped between two looks.
struct Switch(Mutex<bool>);

#[async_trait]
impl Work for Switch {
    fn rows(&self) -> Vec<HelperRow> {
        Vec::new()
    }
    async fn listing(&self) -> String {
        String::new()
    }
    async fn start(&self, _: &str) -> Result<String, String> {
        Err(String::new())
    }
    fn is_background(&self, id: &str) -> bool {
        id == "helper-2" && *self.0.lock().unwrap()
    }
    fn note_waiting(&self, _: &str, _: bool) {}
    fn stop(&self, _: &StopTarget) -> Result<String, String> {
        *self.0.lock().unwrap() = false;
        Ok(String::from("stopping"))
    }
}

#[tokio::test]
async fn a_stopped_helpers_pending_ask_resolves_denied_and_takes_no_later_answer() {
    let (msgs, mut queue) = mpsc::unbounded_channel();
    let front = Arc::new(Forward::new(msgs));
    let work = Arc::new(Switch(Mutex::new(true)));
    front.attach_work(work.clone());
    let question = Question {
        id: 9,
        caller: String::from("Helper helper-2 wants to run a shell command for job j-1"),
        ..Default::default()
    };
    let asking = Arc::clone(&front);
    let pending = tokio::spawn(async move { asking.ask(&question).await });
    assert!(matches!(queue.recv().await, Some(Msg::Chat(_))));
    work.stop(&StopTarget::All).unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(5), pending)
        .await
        .expect("the ask ended with its helper")
        .unwrap();
    assert_eq!(answer, Answer::Deny);
    assert!(!front.answer(9, Answer::Once), "no later answer lands");
}
