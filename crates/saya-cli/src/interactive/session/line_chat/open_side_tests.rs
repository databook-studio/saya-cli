//! The memory-learning pass runs on the side role's endpoint when one is set,
//! over any provider; with none it keeps the main route's side model.

use std::sync::Arc;

use super::open::session_run;
use super::open_tests::{Recording, stale_session};
use crate::chat::ChatFront;

/// A session whose memory is on and whose pool has a `local` endpoint on
/// another provider, with `side` pointing at it (or at nothing).
fn learning_session(
    label: &str,
    side: Option<&str>,
) -> (std::path::PathBuf, super::open::LineSession) {
    let (root, mut parts) = stale_session(label);
    let runtime = Arc::get_mut(&mut parts.runtime).expect("the runtime is not shared yet");
    runtime.resolved.memory.mode = saya_config::MemoryMode::Assisted;
    let mut local = runtime.resolved.endpoints["orchestrator"].clone();
    local.name = "local".into();
    local.provider = saya_config::AiProvider::Ollama;
    local.preset = None;
    local.model = "qwen".into();
    local.base_url = Some("http://127.0.0.1:11434".into());
    local.api_key = None;
    runtime.resolved.endpoints.insert("local".into(), local);
    runtime.resolved.roles.side = side.map(str::to_owned);
    (root, parts)
}

async fn run_of(label: &str, side: Option<&str>) -> crate::chat::SessionRun {
    let (root, parts) = learning_session(label, side);
    let run = session_run(
        &parts,
        Arc::new(Recording::default()) as Arc<dyn ChatFront>,
        String::from("stale-profile-row"),
        &crate::chat::WorkspaceShape::Writable,
    )
    .await
    .expect("the run opens");
    drop(root);
    run
}

#[tokio::test]
async fn learning_asks_the_side_endpoints_model_when_a_side_role_is_set() {
    let run = run_of("learn-side", Some("local")).await;
    assert!(run.learning.is_some(), "memory is on");
    assert_eq!(run.learning_model.as_deref(), Some("qwen"));
}

#[tokio::test]
async fn learning_keeps_the_main_routes_side_model_without_a_side_role() {
    let run = run_of("learn-main", None).await;
    assert!(run.learning.is_some());
    assert_eq!(run.learning_model, None);
}
