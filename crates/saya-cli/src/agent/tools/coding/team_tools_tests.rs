//! The team tools over a working-checkout root: offered only while there is
//! someone to talk to, appended after every other tool, and bounded in bytes.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;

use serde_json::json;

use super::TeamTools;
use super::team_tools_fixture::{call, direct, hub, lead, names, worker};
use crate::agent::tools::child::tests_root_compose_fixture as fixture;
use crate::commands::coding::team::Status;

#[tokio::test]
async fn a_session_with_no_live_worker_advertises_exactly_what_it_always_did() {
    let case = fixture::Fixture::new("team-none", &["tracked.txt"]).await;
    let with = lead(&case).await;
    let without = direct(&case, None).await;
    assert_eq!(
        serde_json::to_string(&with.advertised_definitions()).unwrap(),
        serde_json::to_string(&without.advertised_definitions()).unwrap(),
        "the request bytes are those of a session with no team"
    );
    assert!(!with.advertises("team_status"));
}

#[tokio::test]
async fn a_live_worker_adds_the_three_lead_tools_after_every_other_tool() {
    let case = fixture::Fixture::new("team-live", &["tracked.txt"]).await;
    let root = lead(&case).await;
    let before = names(&root);
    worker(&hub(&case), "helper-1");
    let after = names(&root);
    assert_eq!(after[..before.len()], before[..], "no tool moved");
    assert_eq!(
        after[before.len()..],
        ["team_status", "team_send", "team_control"]
    );
}

#[tokio::test]
async fn a_finished_worker_takes_the_tools_away_again() {
    let case = fixture::Fixture::new("team-ended", &["tracked.txt"]).await;
    let root = lead(&case).await;
    worker(&hub(&case), "helper-1");
    assert!(root.advertises("team_send"));
    hub(&case).finish("helper-1", Status::Done, vec![]);
    assert!(!root.advertises("team_send"), "nobody is left to talk to");
}

#[tokio::test]
async fn a_worker_is_offered_status_and_send_and_never_control() {
    let case = fixture::Fixture::new("team-worker", &["tracked.txt"]).await;
    let team = hub(&case);
    let mail = worker(&team, "helper-1");
    worker(&team, "helper-2");
    let link = crate::commands::coding::team::TeamLink {
        hub: Arc::clone(&team),
        me: "helper-1".into(),
    };
    let root = direct(&case, Some(TeamTools::worker(link))).await;
    let listed = names(&root);
    assert_eq!(listed[listed.len() - 2..], ["team_status", "team_send"]);
    assert!(!listed.iter().any(|name| name == "team_control"));
    let peers = call(root, "team_status", json!({})).await.unwrap();
    let ids: Vec<&str> = peers["peers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|peer| peer["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["helper-2"],
        "a worker sees its peers, not itself: {peers}"
    );
    assert!(
        peers["peers"][0].get("model").is_none(),
        "only id, label, status, step"
    );
    assert!(mail.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn every_team_description_is_at_most_two_hundred_bytes() {
    let case = fixture::Fixture::new("team-bytes", &["tracked.txt"]).await;
    worker(&hub(&case), "helper-1");
    let root = lead(&case).await;
    let team: Vec<_> = root
        .advertised_definitions()
        .into_iter()
        .filter(|definition| definition.name.starts_with("team_"))
        .collect();
    assert_eq!(team.len(), 3);
    for definition in &team {
        assert!(
            definition.description.len() <= 200,
            "{}: {} bytes",
            definition.name,
            definition.description.len()
        );
    }
}

/// What the team tools add to a request is part of the budget: a rise is a
/// reviewed change with a reason, never a quiet one.
#[tokio::test]
async fn the_team_tools_add_a_bounded_number_of_bytes() {
    let case = fixture::Fixture::new("team-budget", &["tracked.txt"]).await;
    let team = hub(&case);
    worker(&team, "helper-1");
    let sized = |definitions: Vec<saya_agent::ToolDefinition>| -> usize {
        definitions
            .iter()
            .filter(|definition| definition.name.starts_with("team_"))
            .map(|definition| serde_json::to_string(definition).unwrap().len())
            .sum()
    };
    let lead_bytes = sized(lead(&case).await.advertised_definitions());
    let link = crate::commands::coding::team::TeamLink {
        hub: Arc::clone(&team),
        me: "helper-1".into(),
    };
    let worker_bytes = sized(
        direct(&case, Some(TeamTools::worker(link)))
            .await
            .advertised_definitions(),
    );
    let tail = crate::commands::coding::team::OPEN_ISSUES_INSTRUCTION.len();
    eprintln!("TEAM BYTES lead={lead_bytes} worker={worker_bytes} tail_instruction={tail}");
    assert!(
        lead_bytes <= 1_350,
        "the lead's three tools: {lead_bytes} bytes"
    );
    assert!(
        worker_bytes <= 850,
        "a worker's two tools: {worker_bytes} bytes"
    );
    assert!(tail <= 100, "the report instruction: {tail} bytes");
}
