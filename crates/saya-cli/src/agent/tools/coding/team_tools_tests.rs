//! The team tools over a working-checkout root: offered only while there is
//! someone to talk to, appended after every other tool, and each one answers
//! through the same operation the `/job` verbs and the editor protocol use.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::{Arc, Mutex};

use saya_agent::{SteeringError, ToolExecutor};
use serde_json::{Value, json};

use super::TeamTools;
use super::direct::RootTools;
use super::direct_tools::DirectCodingTools;
use super::owner_denial::DenialTally;
use super::parent::CodingTools;
use crate::agent::tools::child::tests_root_compose_fixture as fixture;
use crate::commands::coding::HelperFacts;
use crate::commands::coding::team::{Status, TeamHub, WorkerMail};

#[derive(Default)]
struct Mail(Mutex<Vec<String>>);
#[async_trait::async_trait]
impl WorkerMail for Mail {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        self.0
            .lock()
            .unwrap()
            .push(format!("From {sender}: {text}"));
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

fn hub(case: &fixture::Fixture) -> Arc<TeamHub> {
    Arc::clone(case.delegate_job.handles().team())
}

fn worker(hub: &TeamHub, id: &str) -> Arc<Mail> {
    let mail = Arc::new(Mail::default());
    let facts = HelperFacts {
        background: true,
        profile: "wone".into(),
        provider: "openai_compatible".into(),
        model: "worker-model".into(),
        agent_type: "explore".into(),
        ..HelperFacts::default()
    };
    hub.register(id, &format!("task of {id}"), &facts, mail.clone());
    mail
}

async fn direct(case: &fixture::Fixture, team: Option<TeamTools>) -> DirectCodingTools {
    let workspace =
        super::direct_tests::compose_root_data(case, saya_config::ResolvedTools::default(), None)
            .await;
    let mut direct = DirectCodingTools::new(
        CodingTools {
            job: Arc::clone(&case.delegate_job),
            databases: None,
            denials: DenialTally::default(),
        },
        workspace.tools,
        workspace.definitions,
        workspace.approval,
        None,
        &saya_config::HelperAgents::default(),
        None,
        None,
        None,
        String::new(),
        saya_config::ResolvedTools::default(),
    );
    if let Some(team) = team {
        direct.attach_team(team);
    }
    direct
}

fn names(direct: &DirectCodingTools) -> Vec<String> {
    direct
        .advertised_definitions()
        .into_iter()
        .map(|definition| definition.name)
        .collect()
}

async fn lead(case: &fixture::Fixture) -> DirectCodingTools {
    direct(case, Some(TeamTools::lead(Arc::clone(&case.delegate_job)))).await
}

async fn call(root: DirectCodingTools, name: &str, args: Value) -> Result<Value, String> {
    RootTools::WorkingCheckout(Box::new(root))
        .execute(name, args)
        .await
        .map_err(|error| error.to_string())
}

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

#[tokio::test]
async fn team_status_lists_each_worker_and_the_last_ten_messages() {
    let case = fixture::Fixture::new("team-status", &["tracked.txt"]).await;
    let team = hub(&case);
    worker(&team, "helper-1");
    team.note_step("helper-1", "read src/lib.rs");
    for number in 0..12 {
        team.send("lead", "helper-1", &format!("note {number}"))
            .unwrap();
    }
    let status = call(lead(&case).await, "team_status", json!({}))
        .await
        .unwrap();
    let first = &status["workers"][0];
    assert_eq!(first["id"], "helper-1");
    assert_eq!(first["label"], "task of helper-1");
    assert_eq!(first["profile"], "wone");
    assert_eq!(first["provider"], "openai_compatible");
    assert_eq!(first["model"], "worker-model");
    assert_eq!(first["type"], "explore");
    assert_eq!(first["status"], "running");
    assert_eq!(first["step"], "read src/lib.rs");
    assert!(first["elapsed_ms"].is_u64());
    let messages = status["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 10);
    assert_eq!(messages[0]["text"], "note 2");
    assert_eq!(messages[9]["text"], "note 11");
}

#[tokio::test]
async fn team_send_reaches_the_worker_and_a_refusal_is_a_sentence() {
    let case = fixture::Fixture::new("team-send", &["tracked.txt"]).await;
    let team = hub(&case);
    let mail = worker(&team, "helper-1");
    let sent = call(
        lead(&case).await,
        "team_send",
        json!({"to": "helper-1", "text": "use the v2 schema"}),
    )
    .await
    .unwrap();
    assert_eq!(sent["sent"], true);
    assert_eq!(
        mail.0.lock().unwrap().as_slice(),
        ["From lead: use the v2 schema"]
    );
    let refused = call(
        lead(&case).await,
        "team_send",
        json!({"to": "helper-9", "text": "hello"}),
    )
    .await
    .unwrap_err();
    assert!(refused.contains("no worker named helper-9"), "{refused}");
}

#[tokio::test]
async fn a_worker_sends_to_the_lead_and_to_a_peer() {
    let case = fixture::Fixture::new("team-peer", &["tracked.txt"]).await;
    let team = hub(&case);
    worker(&team, "helper-1");
    let peer = worker(&team, "helper-2");
    let link = crate::commands::coding::team::TeamLink {
        hub: Arc::clone(&team),
        me: "helper-1".into(),
    };
    let root = direct(&case, Some(TeamTools::worker(link.clone()))).await;
    call(
        root,
        "team_send",
        json!({"to": "helper-2", "text": "api is up"}),
    )
    .await
    .unwrap();
    assert_eq!(
        peer.0.lock().unwrap().as_slice(),
        ["From helper-1 (task of helper-1): api is up"]
    );
    let root = direct(&case, Some(TeamTools::worker(link))).await;
    call(root, "team_send", json!({"to": "lead", "text": "blocked"}))
        .await
        .unwrap();
    let messages = team.messages(10);
    assert_eq!(messages.len(), 2);
    assert_eq!(
        (messages[1].from.as_str(), messages[1].to.as_str()),
        ("helper-1", "lead")
    );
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
