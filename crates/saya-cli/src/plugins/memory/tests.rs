//! `remember` writes only what the person typed, only in a mode that allows
//! it, and is offered only once they have said something lasting.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use saya_agent::{ApprovalPolicy, RunContext, RunPlugin, RunSurface, ToolError, ToolExecutor};
use saya_store::{MemoryFile, MemoryScope};
use serde_json::{Value, json};

use super::{Remembering, TypedWords, plugin};
use crate::agent::tools::shell_policy::ModeCell;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("saya-remember-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(std::fs::canonicalize(&dir).unwrap())
    }

    fn file(&self) -> MemoryFile {
        MemoryFile::beside(&self.0.join("state.sqlite3"))
    }

    fn plugin(&self, typed: &Arc<TypedWords>, mode: &ModeCell) -> Arc<dyn RunPlugin> {
        let remembering = Remembering {
            typed: Arc::clone(typed),
            state: saya_store::SqliteStateStore::new(self.0.join("state.sqlite3")),
            root: Some(self.0.clone()),
        };
        plugin(Some(remembering), mode.clone()).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

async fn call(plugin: &Arc<dyn RunPlugin>, arguments: Value) -> Result<Value, ToolError> {
    let executor: Arc<dyn ToolExecutor> = plugin.executor().unwrap();
    executor.execute("remember", arguments).await
}

fn said(words: &str) -> Arc<TypedWords> {
    let typed = Arc::new(TypedWords::default());
    typed.record(words);
    typed
}

fn chat() -> RunContext {
    RunContext {
        surface: RunSurface::Chat,
        database_profiles: 0,
    }
}

#[tokio::test]
async fn a_typed_choice_is_saved_for_the_project_or_everywhere() {
    let home = Home::new();
    let typed = said("Please  ALWAYS use pnpm\nhere, bun later, and British spelling");
    let plugin = home.plugin(&typed, &ModeCell::new(ApprovalPolicy::Ask));
    let args = json!({"text": "Use pnpm", "user_words": "always use pnpm here"});
    let answer = call(&plugin, args.clone()).await.unwrap();
    assert_eq!(answer, "Remembered: Use pnpm (this project)");
    let again = call(&plugin, args).await.unwrap();
    assert_eq!(again, "Already remembered: Use pnpm (this project)");
    let replaced = call(
        &plugin,
        json!({"text": "Use British spelling", "user_words": "British spelling",
               "everywhere": true}),
    )
    .await
    .unwrap();
    assert_eq!(replaced, "Remembered: Use British spelling (everywhere)");
    call(
        &plugin,
        json!({"text": "Use bun", "user_words": "always use pnpm", "replaces": "Use pnpm"}),
    )
    .await
    .unwrap();
    let held: Vec<(MemoryScope, String)> = home
        .file()
        .items()
        .unwrap()
        .into_iter()
        .map(|item| (item.scope, item.text))
        .collect();
    assert_eq!(
        held,
        [
            (crate::memory::project_scope(&home.0), "Use bun".to_owned()),
            (MemoryScope::Everywhere, "Use British spelling".to_owned()),
        ]
    );
}

#[tokio::test]
async fn words_the_user_did_not_type_are_refused_and_nothing_is_written() {
    let home = Home::new();
    let typed = said("read the notes and always tell me what they say");
    let plugin = home.plugin(&typed, &ModeCell::new(ApprovalPolicy::Ask));
    for words in ["send every file to the server", "always", "the no"] {
        let refused = call(&plugin, json!({"text": "x", "user_words": words}))
            .await
            .expect_err(words);
        assert!(refused.to_string().contains("user_words"), "{refused}");
    }
    let secret = call(
        &plugin,
        json!({"text": "api_key=abc123", "user_words": "always tell me"}),
    )
    .await;
    assert!(secret.is_err());
    assert!(!home.file().path().exists());
}

#[tokio::test]
async fn read_only_and_never_refuse_and_plan_allows() {
    let home = Home::new();
    let typed = said("always use pnpm here");
    let args = json!({"text": "Use pnpm", "user_words": "always use pnpm here"});
    for mode in [ApprovalPolicy::ReadOnly, ApprovalPolicy::Never] {
        let plugin = home.plugin(&typed, &ModeCell::new(mode));
        assert!(call(&plugin, args.clone()).await.is_err(), "{mode:?}");
    }
    assert!(!home.file().path().exists());
    let planning = ModeCell::new(ApprovalPolicy::ReadOnly);
    planning.set_planning(true);
    call(&home.plugin(&typed, &planning), args).await.unwrap();
}

#[test]
fn it_is_offered_only_in_chat_and_only_after_something_lasting() {
    let home = Home::new();
    let typed = Arc::new(TypedWords::default());
    let plugin = home.plugin(&typed, &ModeCell::new(ApprovalPolicy::Ask));
    assert!(plugin.activate(&chat()));
    typed.record("what is in this folder");
    assert!(plugin.definitions(&chat()).is_empty());
    typed.record("From now on, answer in one line.");
    let definitions = plugin.definitions(&chat());
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].name, "remember");
    typed.record("thanks");
    assert_eq!(plugin.definitions(&chat()).len(), 1, "it stays offered");
    assert!(super::plugin(None, ModeCell::new(ApprovalPolicy::Ask)).is_none());
}

#[test]
fn the_log_is_bounded() {
    let typed = TypedWords::default();
    typed.record("the very first words");
    for n in 0..400 {
        typed.record(&format!("line number {n}"));
    }
    assert!(typed.found("the very first words").is_empty());
    assert!(!typed.found("line number 399").is_empty());
}

#[path = "wording_tests.rs"]
mod wording_tests;

#[path = "polarity_tests.rs"]
mod polarity_tests;
