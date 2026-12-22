//! A stuck run's offer to move to the stronger endpoint is put to the person
//! through the run's one operator: one question at a time, a yes moves, and
//! anything else (a no, a stopped turn, nobody to ask) stays.

use std::sync::Arc;

use saya_agent::CancellationToken;

use super::SessionOperator;
use crate::agent::tools::consent::{Answer, Operator};
use crate::chat::EscalationAsk;
use crate::chat::operator_front_fixture::{interactive, non_interactive};

fn offer() -> EscalationAsk {
    EscalationAsk {
        profile: Some("strong".into()),
        provider: "anthropic".into(),
        model: "claude-big".into(),
        reason: "the same step failed several times in a row".into(),
    }
}

#[tokio::test]
async fn the_offer_is_one_question_naming_the_target_and_the_reason() {
    let mut fixture = interactive();
    let operator = Arc::new(SessionOperator::new(fixture.front()));
    operator.set_turn(CancellationToken::new());
    let asked = {
        let operator = Arc::clone(&operator);
        tokio::spawn(async move { operator.escalate(&offer()).await })
    };
    let pending = fixture.next().await;
    assert!(
        pending
            .question
            .facts
            .contains("Switch to strong for this task?"),
        "{:?}",
        pending.question.facts
    );
    assert!(pending.question.facts.contains("failed several times"));
    assert_eq!(pending.question.grant, None, "a yes is for this task only");
    pending.answer(Answer::Once);
    assert!(asked.await.unwrap());
}

#[tokio::test]
async fn a_no_stays_on_the_current_model() {
    let mut fixture = interactive();
    let operator = Arc::new(SessionOperator::new(fixture.front()));
    operator.set_turn(CancellationToken::new());
    let asked = {
        let operator = Arc::clone(&operator);
        tokio::spawn(async move { operator.escalate(&offer()).await })
    };
    fixture.next().await.answer(Answer::Deny);
    assert!(!asked.await.unwrap());
}

#[tokio::test]
async fn a_stopped_turn_and_a_front_with_nobody_to_ask_both_stay() {
    let mut fixture = interactive();
    let operator = Arc::new(SessionOperator::new(fixture.front()));
    let turn = CancellationToken::new();
    operator.set_turn(turn.clone());
    let asked = {
        let operator = Arc::clone(&operator);
        tokio::spawn(async move { operator.escalate(&offer()).await })
    };
    let _held = fixture.next().await;
    turn.cancel();
    assert!(!asked.await.unwrap());

    let nobody = non_interactive();
    let operator = SessionOperator::new(nobody.front());
    operator.set_turn(CancellationToken::new());
    assert!(!operator.escalate(&offer()).await);
}
