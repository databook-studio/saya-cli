//! Text typed while a turn runs stays on screen in the composer, in every
//! state a running turn can be in, so Ctrl+T steers words the operator can see.

use super::composer::{State, state};
use super::composer_frame::rows;
use crate::front::tui::model::Model;
use crate::front::tui::theme::Charset;
use crate::front::tui::update::update;
use crate::front::tui::update_fixture::{enter, typed};

fn painted(model: &Model) -> String {
    rows(model, 80, Charset::Utf8)
        .iter()
        .map(super::composer::Row::text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_draft_typed_while_a_turn_runs_replaces_the_placeholder() {
    let mut model = Model::default();
    typed(&mut model, "first");
    update(&mut model, enter());
    assert_eq!(state(&model), State::TurnRunning);
    assert!(painted(&model).contains("Type a follow-up"));

    typed(&mut model, "Also answer in French.");
    let screen = painted(&model);
    assert!(screen.contains("Also answer in French."), "{screen}");
    assert!(!screen.contains("Type a follow-up"), "{screen}");
}
