//! What a state change says when the run after it cannot be prepared: the
//! cause in words a person acts on, through the line's own `restate`.
#![cfg(all(test, unix))]

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use saya_agent::{ApprovalPolicy, SessionGrants};
use saya_store::{RedactedSession, SqliteStateStore};

use super::open::LineSession;
use super::{Begun, LineChat, Said};
use crate::GlobalOptions;
use crate::agent::turn_config::PromptOverrides;
use crate::config::runtime::load_with_sources;
use crate::plugins::database::DatabaseBudget;
use crate::render::RenderFormat;

fn private_dir(path: &Path) {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    builder.mode(0o700);
    builder.create(path).unwrap();
}

/// A private base directory, canonical, outside any repository.
fn case(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("saya-restate-{label}-{}-{stamp}", process::id()));
    for path in [base.clone(), base.join("site"), base.join("state")] {
        private_dir(&path);
    }
    base.canonicalize().unwrap()
}

/// A session on a local endpoint with no key, in an environment holding none.
fn session(base: &Path) -> LineSession {
    let folder = base.join("site");
    let records = base.join("records");
    private_dir(&records);
    let mut runtime = load_with_sources(
        &GlobalOptions::default(),
        &folder,
        &records,
        BTreeMap::new(),
    )
    .expect("the folder's runtime resolves");
    runtime.resolved.ai.provider = saya_config::AiProvider::OpenaiCompatible;
    runtime.resolved.ai.model = "restate-words".into();
    runtime.resolved.ai.base_url = Some("http://127.0.0.1:9".into());
    runtime.resolved.ai.api_key = None;
    LineSession {
        session: "session-restate-words".to_owned(),
        folder: Some(folder),
        runtime: Arc::new(runtime),
        store: SqliteStateStore::new(records.join("state.sqlite3")),
        mode: ApprovalPolicy::Bypass,
        overrides: PromptOverrides::default(),
        format: RenderFormat::Text,
        sink: None,
        budget: DatabaseBudget::defaults(),
        can_prompt: false,
        grants: SessionGrants::default(),
        state_root: Some(base.join("state")),
        cancellation: None,
        tasks: None,
        facts: None,
        seed: Vec::new(),
    }
}

/// Moving onto a preset whose key is not set says which variable to set, once,
/// and leaves the run the session is on as it was.
#[test]
fn a_provider_change_with_no_key_names_the_variable_to_set() {
    let base = case("no-key");
    let chat = match LineChat::begin(session(&base), RedactedSession::default()) {
        Ok(Begun::Open { chat, .. }) => chat,
        Ok(Begun::Refused { sentence }) => panic!("refused: {sentence}"),
        Err(error) => panic!("not composed: {error}"),
    };
    let groq = saya_config::preset("groq").expect("the groq preset");
    let said = chat.restate(PromptOverrides {
        provider: Some(groq.protocol),
        endpoint: Some(groq.base_url.to_owned()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    });
    let Said::Error(words) = said else {
        panic!("a missing key is said as an error, got {said:?}");
    };
    assert!(
        words.starts_with("no API key for groq: set GROQ_API_KEY"),
        "{words}"
    );
    assert!(!words.contains('\n'), "one line: {words}");
    assert!(!words.contains("could not be prepared"), "{words}");
    chat.end_prepared_run();
    drop(chat);
    let _ = fs::remove_dir_all(&base);
}
