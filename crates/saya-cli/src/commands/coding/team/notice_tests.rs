//! A worker's message to the lead shows as one line on the surface, and still
//! reaches the lead's next turn.

use std::sync::{Arc, Mutex};

use crate::commands::coding::background_writer_fixture::{call, job, until};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

#[tokio::test]
async fn a_worker_messaging_the_lead_is_noticed_and_still_delivered() {
    let provider =
        Scripted::start_with_script(vec![Reply::FruitlessGrep, Reply::Text("looked everywhere")]);
    provider.hold_request(0);
    let f = job("team-notice", &provider, "").await;
    let notes = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&notes);
    f.job
        .deliver_background_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    let team = f.job.handles().team();
    team.send("helper-1", "lead", "found the config").unwrap();
    team.send("user", "helper-1", "carry on").unwrap();
    assert_eq!(
        notes.lock().unwrap().as_slice(),
        ["write helper-1 sent you a message"],
        "one line for the worker's message, none for the person's"
    );
    let mut delivered = Vec::new();
    f.job.background_results().deliver(&mut delivered);
    assert!(
        delivered.iter().any(|m| m
            .content
            .contains("From helper-1 (write helper-1): found the config")),
        "the message still reaches the lead's next turn"
    );
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
}
