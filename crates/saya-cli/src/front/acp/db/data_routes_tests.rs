//! With data sharing off, an endpoint that may not receive query data is sent
//! nothing of a turn that holds it, whatever route would have reached it: what
//! a local model and a cloud model each received, on the wire.

use std::sync::Arc;

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::server::Settings;
use super::super::test_client::{Client, Perm, run};
use super::sql_events_tests::studio;
use super::support::{fresh, say, seed_sqlite, session_id, settings};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

const DERIVED: &str = "the-first-user-is-ada";

fn query() -> Reply {
    Reply::Call {
        name: "bounded_sql_query",
        arguments: json!({"connection": "studio", "sql": "SELECT name FROM users"}),
    }
}

fn helper() -> Reply {
    Reply::Call {
        name: "helpers",
        arguments: json!({"description": "look", "prompt": "summarise what we found",
            "subagent_type": "explore", "profile": "far"}),
    }
}

/// The local model, and the cloud one beside it under `extra`'s roles.
struct Two {
    rig: Rig,
    cloud: Scripted,
}

impl Two {
    async fn new(label: &str, local: Vec<Reply>, cloud: Vec<Reply>, extra: &str) -> Self {
        let rig = Rig::new(&fresh(label), local);
        let cloud = Scripted::start_with_script(cloud);
        let near = rig.provider.endpoint.trim_end_matches("/v1").to_owned();
        rig.write_config(
            "config.toml",
            &format!(
                "[[ai.endpoints]]\nname = \"far\"\nprovider = \"openai_compatible\"\n\
                 model = \"far-model\"\nbase_url = \"{}\"\n\n\
                 [[ai.endpoints]]\nname = \"near\"\nprovider = \"ollama\"\n\
                 model = \"near-model\"\nbase_url = \"{near}\"\n\n{extra}",
                cloud.endpoint
            ),
        );
        seed_sqlite(&rig.root.join("studio.sqlite3"), 2).await;
        Self { rig, cloud }
    }

    /// The rig's settings with its model served as a local one.
    fn settings(&self, allow: bool) -> Settings {
        let mut settings = settings(&self.rig, allow);
        let near = self
            .rig
            .provider
            .endpoint
            .trim_end_matches("/v1")
            .to_owned();
        let inner = Arc::clone(&settings.runtime);
        settings.runtime = Arc::new(move |cwd| {
            let mut runtime = inner(cwd)?;
            runtime.resolved.ai.provider = saya_config::AiProvider::Ollama;
            runtime.resolved.ai.base_url = Some(near.clone());
            let own = runtime
                .resolved
                .endpoints
                .get_mut(saya_config::ORCHESTRATOR_ROLE)
                .expect("an orchestrator endpoint");
            own.provider = saya_config::AiProvider::Ollama;
            own.base_url = Some(near.clone());
            Ok(runtime)
        });
        settings
    }

    /// Sends each prompt in one session and answers the notes it produced.
    async fn ask(&self, allow: bool, prompts: &[&str]) -> String {
        let (_, notes) = run(self.settings(allow), async |client: &mut Client| {
            client.policy.push_back(Perm::Select("allow_once"));
            client.initialize().await;
            let db = self.rig.root.join("studio.sqlite3");
            let params = json!({"cwd": self.rig.folder, "mcpServers": [],
                "_meta": {"saya": {"connections": studio(&db)}}});
            let id = session_id(&client.call("session/new", params).await);
            for prompt in prompts {
                client.call("session/prompt", say(&id, prompt)).await;
            }
            Value::Array(client.notes.clone()).to_string()
        })
        .await;
        notes
    }
}

const FALLBACK: &str = "[ai.roles]\nfallback = [\"far\"]\n";
const SIDE: &str = "[memory]\nmode = \"assisted\"\n\n[ai.roles]\nside = \"far\"\n";

fn refusal(role: &str) -> String {
    format!("the {role} model far-model was not used: data sharing is off and it is not local")
}

#[tokio::test]
async fn a_cloud_fallback_gets_nothing_of_a_turn_that_queried() {
    let two = Two::new(
        "route-fb",
        vec![query(), Reply::Status(503)],
        vec![],
        FALLBACK,
    )
    .await;
    let notes = two.ask(false, &["query the database"]).await;
    let local = two.rig.provider.bodies();
    assert!(local[1].contains("ada"), "the query ran: {}", local[1]);
    assert_eq!(two.cloud.bodies(), Vec::<String>::new());
    assert!(notes.contains(&refusal("fallback")), "{notes}");
}

#[tokio::test]
async fn a_turn_with_no_query_data_still_falls_back() {
    let two = Two::new("route-fb-plain", vec![Reply::Status(503)], vec![], FALLBACK).await;
    let notes = two.ask(false, &["say hello"]).await;
    assert_eq!(two.cloud.bodies().len(), 1);
    assert!(!notes.contains("was not used"), "{notes}");
}

#[tokio::test]
async fn an_earlier_data_turn_stays_with_the_local_model() {
    let local = vec![query(), Reply::Text(DERIVED), Reply::Status(503)];
    let two = Two::new("route-fb-later", local, vec![], FALLBACK).await;
    two.ask(false, &["query the database", "say hello"]).await;
    let local = two.rig.provider.bodies();
    assert!(
        local[2].contains(DERIVED),
        "the local model keeps it: {}",
        local[2]
    );
    assert_eq!(two.cloud.bodies(), Vec::<String>::new());
}

#[tokio::test]
async fn a_cloud_side_model_learns_from_data_only_with_sharing_on() {
    let script = || vec![query(), Reply::Text(DERIVED)];
    let off = Two::new("route-side", script(), vec![], SIDE).await;
    let notes = off.ask(false, &["query the database"]).await;
    assert_eq!(off.cloud.bodies(), Vec::<String>::new());
    assert!(notes.contains(&refusal("side")), "{notes}");
    let on = Two::new("route-side-on", script(), vec![], SIDE).await;
    on.ask(true, &["query the database"]).await;
    assert!(
        !on.cloud.bodies().is_empty(),
        "the side model is the control"
    );
}

#[tokio::test]
async fn a_cloud_helper_model_gets_nothing_after_a_query() {
    let local = vec![
        query(),
        helper(),
        Reply::Text("report"),
        Reply::Text("done"),
    ];
    let two = Two::new("route-helper", local, vec![], "").await;
    let notes = two
        .ask(false, &["query the database, then use a helper"])
        .await;
    let local = two.rig.provider.bodies();
    assert_eq!(two.cloud.bodies(), Vec::<String>::new());
    assert!(local[2].contains("summarise what we found"), "{}", local[2]);
    // A chat's helpers hold no database tools, so none can hand one data.
    assert!(!local[2].contains("bounded_sql_query"), "{}", local[2]);
    assert!(notes.contains(&refusal("helper")), "{notes}");
}

#[tokio::test]
async fn a_cloud_helper_model_still_serves_a_turn_with_no_query_data() {
    let local = vec![helper(), Reply::Text("done")];
    let two = Two::new("route-helper-plain", local, vec![Reply::Text("report")], "").await;
    two.ask(false, &["use a helper to summarise"]).await;
    let cloud = two.cloud.bodies();
    assert_eq!(cloud.len(), 1, "{cloud:?}");
}
