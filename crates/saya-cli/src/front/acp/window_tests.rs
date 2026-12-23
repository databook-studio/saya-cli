//! The context window a host is told, for a model the built-in table does not
//! know: from the listing the session already read, never guessed.

use std::sync::Arc;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::server::Settings;
use super::test_client::{Client, run};

/// The rig's settings on `model`, with no declared window.
fn settings(rig: &Rig, model: &'static str) -> Settings {
    let mut settings = rig.settings("coding");
    let load = Arc::clone(&settings.runtime);
    settings.runtime = Arc::new(move |cwd| {
        let mut runtime = load(cwd)?;
        runtime.resolved.ai.model = model.into();
        runtime.resolved.ai.context_window_tokens = None;
        Ok(runtime)
    });
    settings
}

async fn context(client: &mut Client, rig: &Rig) -> Value {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    // The listing is read in the background; its arrival is announced.
    while !client
        .notes
        .iter()
        .any(|note| note["params"]["update"]["sessionUpdate"] == "config_option_update")
    {
        let seen = client.notes.len() + 1;
        client.notes_until(seen).await;
    }
    client
        .call("_saya/sessionDetails", json!({"sessionId": id}))
        .await["result"]["context"]
        .clone()
}

const LISTING: &str = r#"{"data":[
    {"id":"vendor/plain","context_length":200000},
    {"id":"vendor/own:free","context_length":32000},
    {"id":"vendor/own","context_length":64000},
    {"id":"vendor/silent"}
]}"#;

async fn window_of(label: &str, model: &'static str) -> Value {
    let rig = Rig::new(label, vec![]);
    rig.provider.serve_models(LISTING);
    let (_, context) = run(settings(&rig, model), async |client| {
        context(client, &rig).await
    })
    .await;
    context["windowTokens"].clone()
}

#[tokio::test]
async fn the_listing_states_the_window_of_a_model_the_table_lacks() {
    assert_eq!(window_of("window-exact", "vendor/own:free").await, 32000);
    assert_eq!(
        window_of("window-variant", "vendor/plain:floor").await,
        200000
    );
    assert_eq!(window_of("window-table", "glm-5.2:nitro").await, 1_048_576);
}

#[tokio::test]
async fn an_unknown_window_stays_unknown() {
    assert_eq!(
        window_of("window-silent", "vendor/silent").await,
        Value::Null
    );
    assert_eq!(
        window_of("window-tag", "vendor/plain:8b").await,
        Value::Null
    );
}
