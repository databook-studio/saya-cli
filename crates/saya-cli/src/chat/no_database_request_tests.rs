//! What a chat request of the no-database build says: no database tool, and no
//! database text anywhere in the bytes a turn sends.
//!
//! The build is the one a desktop agent bundles, so a plain turn, and a turn
//! that asks for database work, must both leave the database out of the tool
//! list, the system prompt and every tool's description. The request the
//! provider received is the oracle — not the composition that built it.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;
use std::time::Duration;

use saya_agent::{ApprovalPolicy, NoopEventSink};

use super::ChatFront;
use super::compose::RunComposition;
use super::compose_fixture::{self, Composed, RootGuard};
use super::operator_front_fixture;
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};
use crate::perf_guard;

/// Load ceiling, not a product bound: how long one scripted turn may take.
const TURN: Duration = Duration::from_secs(120);

/// A message that states nothing.
const PLAIN: &str = "summarise the notes in this folder";

/// A message that asks for database work in every way the evidence rule reads:
/// a statement, a table, and the word itself.
const ASKS_FOR_DATABASE: &str = "run SELECT count(*) FROM orders against the database and \
    show the schema of the orders table";

/// The request body the provider received for one turn of `message`.
async fn request_for(case: &'static str, message: &str) -> serde_json::Value {
    let provider = Scripted::start_with_script(vec![Reply::Text("done")]);
    let fixture = compose_fixture::in_place(case, &provider.endpoint).await;
    let front = operator_front_fixture::non_interactive();
    let (composition, _root) = composed(fixture, front.front(), case).await;
    let turn = tokio::time::timeout(
        TURN,
        composition.job().run_next_turn(&NoopEventSink, message),
    )
    .await
    .expect("the turn settles");
    assert!(turn.is_ok(), "the turn must run: {turn:?}");
    let bodies = provider.bodies();
    serde_json::from_str(&bodies[0]).expect("a request body is JSON")
}

async fn composed(
    fixture: compose_fixture::Fixture,
    front: Arc<dyn ChatFront>,
    session: &'static str,
) -> (RunComposition, RootGuard) {
    let Composed {
        application,
        run,
        root,
    } = fixture.into_parts(front, session, ApprovalPolicy::Ask);
    let composition = RunComposition::compose(application, run)
        .await
        .expect("the session's run composes");
    composition.open().await.expect("the run opens");
    (composition, root)
}

/// The names the request advertises.
fn tool_names(body: &serde_json::Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .expect("a request advertises its tools")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
        .collect()
}

/// The database words the whole request carries, lowercased.
fn leaked_words(body: &serde_json::Value) -> Vec<&'static str> {
    let text = body.to_string().to_lowercase();
    perf_guard::DATABASE_WORDS
        .iter()
        .copied()
        .filter(|word| text.contains(word))
        .collect()
}

#[tokio::test]
async fn a_plain_turn_advertises_no_database_tool() {
    let body = request_for("nodb-plain-tools", PLAIN).await;
    let names = tool_names(&body);
    assert!(
        names.iter().any(|name| name == "read"),
        "the request is read, and carries the file tools: {names:?}"
    );
    let database: Vec<&String> = names
        .iter()
        .filter(|name| perf_guard::DATABASE_TOOLS.contains(&name.as_str()))
        .collect();
    assert!(
        database.is_empty(),
        "database tools advertised: {database:?}"
    );
}

#[tokio::test]
async fn a_plain_turn_carries_no_database_text() {
    let body = request_for("nodb-plain-text", PLAIN).await;
    assert_eq!(leaked_words(&body), Vec::<&str>::new(), "{body:#}");
}

#[tokio::test]
async fn a_turn_that_asks_for_database_work_still_advertises_no_database_tool() {
    let body = request_for("nodb-asked-tools", ASKS_FOR_DATABASE).await;
    let names = tool_names(&body);
    let database: Vec<&String> = names
        .iter()
        .filter(|name| perf_guard::DATABASE_TOOLS.contains(&name.as_str()))
        .collect();
    assert!(
        database.is_empty(),
        "evidence in the request turned a database tool on: {database:?}"
    );
}

#[tokio::test]
async fn the_system_prompt_of_a_plain_turn_names_no_database() {
    let body = request_for("nodb-system", PLAIN).await;
    let system: String = body["messages"]
        .as_array()
        .expect("a request carries its messages")
        .iter()
        .filter(|message| message["role"] == "system")
        .map(|message| message["content"].to_string())
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    assert!(!system.is_empty(), "the request has a system prompt");
    for word in perf_guard::DATABASE_WORDS {
        assert!(
            !system.contains(word),
            "the system prompt says `{word}`:\n{system}"
        );
    }
}
