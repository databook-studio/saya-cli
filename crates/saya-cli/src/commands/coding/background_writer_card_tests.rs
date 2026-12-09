//! What a writing helper's calls put to the operator: the checkout they
//! really happen in, read from the value its tools execute in, and the id of
//! the helper asking.
#![cfg(unix)]

use super::background_writer_fixture::{Written, call, job_with_operator, until};
use super::parent_turn_provider::{Reply, Scripted};
use crate::agent::tools::consent::{Answer, Operator};
use crate::chat::Checkout;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::{
    fs,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Recorder {
    asked: Mutex<Vec<(String, Value, Option<Checkout>)>>,
}

impl Recorder {
    fn note(&self, subject: &str, arguments: &Value, checkout: Option<&Checkout>) {
        self.asked
            .lock()
            .unwrap()
            .push((subject.to_owned(), arguments.clone(), checkout.cloned()));
    }
}

#[async_trait]
impl Operator for Recorder {
    async fn ask(&self, subject: &str, arguments: &Value) -> bool {
        self.note(subject, arguments, None);
        true
    }

    async fn ask_at(&self, subject: &str, arguments: &Value, checkout: Option<&Checkout>) -> bool {
        self.note(subject, arguments, checkout);
        true
    }

    async fn answer_at(
        &self,
        subject: &str,
        arguments: &Value,
        checkout: Option<&Checkout>,
    ) -> Answer {
        self.note(subject, arguments, checkout);
        Answer::Once
    }
}

fn script() -> Scripted {
    Scripted::start_with_script(vec![
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "pwd > cwd_marker.txt"}),
        },
        Reply::Write {
            path: "made.txt",
            content: "from the helper\n",
        },
        Reply::Text("wrote made.txt"),
    ])
}

#[tokio::test]
async fn a_writers_asks_carry_its_checkout_and_its_command_runs_there() {
    let provider = script();
    let recorder = Arc::new(Recorder::default());
    let f = job_with_operator("writer-card", &provider, recorder.clone()).await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let done = Written::of(&f);
    let checkout = done.checkout.canonicalize().unwrap();

    let asked = recorder.asked.lock().unwrap().clone();
    let writes: Vec<_> = asked
        .iter()
        .filter(|(_, arguments, _)| arguments["path"] == "made.txt")
        .collect();
    assert_eq!(
        writes.len(),
        1,
        "the write is put to the operator: {asked:?}"
    );
    for (subject, _, place) in &asked {
        assert!(
            subject.starts_with("Helper helper-1 wants to"),
            "the helper's own words: {subject}"
        );
        let place = place.as_ref().expect("every ask names where it happens");
        assert_eq!(place.owner, "helper-1");
        assert_eq!(
            std::path::Path::new(&place.path).canonicalize().unwrap(),
            checkout,
            "the card's location is the checkout the tools execute in"
        );
    }

    // The command ran with the checkout as its working directory.
    let marker = fs::read_to_string(done.checkout.join("cwd_marker.txt"))
        .expect("the command wrote its marker in the checkout");
    assert_eq!(
        std::path::Path::new(marker.trim()).canonicalize().unwrap(),
        checkout
    );
    assert!(!f.repository().join("cwd_marker.txt").exists());
}
