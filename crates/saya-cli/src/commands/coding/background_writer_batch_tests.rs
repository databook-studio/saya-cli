//! Two writing helpers launched in one tool batch: each gets an id of its own,
//! so stopping and ending the session reach both.
#![cfg(unix)]

use super::background_writer_fixture::{call, job, until};
use super::parent_turn_provider::{Reply, Scripted};
use saya_types::AgentId;
use std::time::Duration;

fn held() -> Scripted {
    let provider = Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from a helper\n",
        },
        Reply::Text("wrote made.txt"),
    ]);
    provider.hold_request(1);
    provider
}

fn unnamed(kind: &str) -> serde_json::Value {
    let mut call = call(kind, "helper-1", true);
    call.as_object_mut().unwrap().remove("agent_id");
    call
}

#[tokio::test]
async fn two_unnamed_writers_in_one_batch_get_distinct_ids_and_both_stop() {
    let provider = held();
    let f = job("writer-batch", &provider, "").await;
    let (a, b) = tokio::join!(
        f.job.task_run(unnamed("general")),
        f.job.task_run(unnamed("general"))
    );
    let mut ids = vec![
        a.expect("first launches")["agent"]
            .as_str()
            .unwrap()
            .to_owned(),
        b.expect("second launches")["agent"]
            .as_str()
            .unwrap()
            .to_owned(),
    ];
    ids.sort();
    assert_eq!(ids, ["helper-1", "helper-2"]);
    assert_eq!(f.job.background_running(), 2);
    for id in &ids {
        assert!(
            f.job
                .background
                .writer_job(&AgentId::parse(id).unwrap())
                .is_some()
        );
    }
    let stop = async {
        tokio::join!(f.job.stop_background(), async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            provider.release();
        })
    };
    tokio::time::timeout(Duration::from_secs(60), stop)
        .await
        .expect("stopping joins both writers");
    until("both writers to end", || f.job.background_running() == 0).await;
}

#[tokio::test]
async fn a_failed_creation_frees_the_id_and_the_place() {
    let provider = held();
    let f = job("writer-free", &provider, "").await;
    let mut bad = call("no-such-type", "scout", true);
    bad["subagent_type"] = "no-such-type".into();
    f.job
        .task_run(bad)
        .await
        .expect_err("an unknown type is refused");
    assert_eq!(f.job.background_running(), 0);
    let scout = AgentId::parse("scout").unwrap();
    f.job
        .background
        .reserve_id(&scout, false)
        .expect("the id is free again");
}
