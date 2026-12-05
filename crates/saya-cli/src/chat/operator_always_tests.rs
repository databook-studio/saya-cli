//! The always-allow answer at the operator: it saves only when the user chose
//! it for a question that offered it, and it never reaches a caller as
//! anything but a session yes.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_agent::CancellationToken;
use saya_config::{CommandRules, SavedRulesStore};
use serde_json::json;

use super::SessionOperator;
use crate::agent::tools::consent::{Answer, Operator};
use crate::always_allow::AlwaysAllow;
use crate::chat::operator_front_fixture::{ask, interactive, root_subject};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-opalways-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn operator(
    fixture: &crate::chat::operator_front_fixture::Fixture,
    dir: &Path,
) -> Arc<SessionOperator> {
    let operator = Arc::new(SessionOperator::new(fixture.front()));
    operator.set_turn(CancellationToken::new());
    operator.enable_always_allow(AlwaysAllow::new(
        SavedRulesStore::for_project(dir, dir),
        "s1",
        &CommandRules::default(),
        &[],
        dir,
    ));
    operator
}

fn saved(dir: &Path) -> Vec<String> {
    SavedRulesStore::for_project(dir, dir)
        .load()
        .rules
        .into_iter()
        .map(|rule| rule.prefix)
        .collect()
}

#[tokio::test]
async fn always_saves_the_offered_prefix_and_grants_the_session() {
    let dir = scratch("save");
    let mut fixture = interactive();
    let operator = operator(&fixture, &dir);
    let asked = ask(
        &operator,
        root_subject(),
        json!({"command": "cargo test -p x"}),
    );
    let question = fixture.next().await;
    assert_eq!(
        question.question.always.as_deref(),
        Some(&["cargo test".to_owned()][..])
    );
    question.answer(Answer::Always);
    assert_eq!(asked.await.expect("finished"), Answer::Session);
    assert_eq!(saved(&dir), vec!["cargo test".to_owned()]);
    assert!(
        operator
            .grants()
            .expect("store")
            .is_granted("shell:cargo test")
    );
}

#[tokio::test]
async fn no_other_answer_saves_anything() {
    for answer in [Answer::Once, Answer::Session, Answer::Deny] {
        let dir = scratch("others");
        let mut fixture = interactive();
        let operator = operator(&fixture, &dir);
        let asked = ask(&operator, root_subject(), json!({"command": "cargo test"}));
        fixture.next().await.answer(answer);
        asked.await.expect("finished");
        assert!(saved(&dir).is_empty(), "{answer:?}");
    }
}

#[tokio::test]
async fn always_for_a_question_that_offered_nothing_saves_nothing_and_is_a_single_yes() {
    let dir = scratch("unoffered");
    let mut fixture = interactive();
    let operator = operator(&fixture, &dir);
    let asked = ask(
        &operator,
        root_subject(),
        json!({"command": "cargo test | sh"}),
    );
    let question = fixture.next().await;
    assert_eq!(question.question.always, None);
    question.answer(Answer::Always);
    assert_eq!(asked.await.expect("finished"), Answer::Once);
    assert!(saved(&dir).is_empty());
    assert!(operator.grants().expect("store").is_empty());
}

#[tokio::test]
async fn a_session_with_no_store_offers_nothing() {
    let mut fixture = interactive();
    let operator = Arc::new(SessionOperator::new(fixture.front()));
    operator.set_turn(CancellationToken::new());
    let asked = ask(&operator, root_subject(), json!({"command": "cargo test"}));
    let question = fixture.next().await;
    assert_eq!(question.question.always, None);
    question.answer(Answer::Once);
    asked.await.expect("finished");
}
