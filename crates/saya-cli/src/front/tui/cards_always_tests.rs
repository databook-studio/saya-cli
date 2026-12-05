//! The always-allow answer on the card: its key answers only where the call
//! offered a prefix, and its row states that prefix verbatim.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::cards_keys::{CardIntent, answers, card_intent};
use super::view::cards_fixture::shell_question;
use crate::agent::tools::consent::Answer;

fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

#[test]
fn p_saves_only_where_a_prefix_was_offered() {
    let mut question = shell_question();
    question.always = Some(vec!["cargo test".to_owned()]);
    for character in ['p', 'P'] {
        assert_eq!(
            card_intent(
                &question,
                press(KeyCode::Char(character), KeyModifiers::NONE)
            ),
            Some(CardIntent::Answer(Answer::Always)),
        );
    }
    question.always = None;
    assert_eq!(
        card_intent(&question, press(KeyCode::Char('p'), KeyModifiers::NONE)),
        None,
        "no offer, no answer"
    );
}

#[test]
fn a_held_modifier_is_never_the_always_answer() {
    let mut question = shell_question();
    question.always = Some(vec!["cargo test".to_owned()]);
    for modifiers in [
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
        KeyModifiers::SUPER,
    ] {
        assert_eq!(
            card_intent(&question, press(KeyCode::Char('p'), modifiers)),
            None
        );
    }
}

#[test]
fn the_row_states_the_exact_prefix_and_appears_only_when_offered() {
    let mut question = shell_question();
    assert!(answers(&question).iter().all(|choice| choice.key != "p"));
    question.always = Some(vec!["cargo test".to_owned()]);
    let row = answers(&question)
        .into_iter()
        .find(|choice| choice.key == "p")
        .expect("the offered answer is listed");
    assert!(row.label.contains("cargo test"), "{}", row.label);
    assert!(row.label.contains("project"), "{}", row.label);
}

#[test]
fn a_compound_offer_lists_every_prefix_it_saves() {
    let mut question = shell_question();
    question.always = Some(vec!["cargo build".to_owned(), "cargo test".to_owned()]);
    let row = answers(&question)
        .into_iter()
        .find(|choice| choice.key == "p")
        .expect("the offered answer is listed");
    assert!(
        row.label.contains("`cargo build`, `cargo test`"),
        "{}",
        row.label
    );
    let line = crate::grant_token::always_answer_suffix(question.always.as_deref());
    assert!(line.contains("`cargo build`, `cargo test`"), "{line}");
}
