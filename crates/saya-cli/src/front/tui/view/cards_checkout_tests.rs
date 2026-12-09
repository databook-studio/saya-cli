//! A card names where the call really happens: a job's or a writing helper's
//! own checkout, never the folder the session was opened in, and a background
//! helper's card carries its id in the title.

use super::cards::approval;
use super::cards_fixture::{FOLDER, SCREEN_ROWS, shell_question, write_question};
use crate::chat::{Checkout, Question};

const CHECKOUT: &str = "/state/saya/coding/worktrees/work-28c5d0a1";

fn in_checkout(question: Question, owner: &str) -> Question {
    Question {
        checkout: Some(Checkout {
            owner: owner.to_owned(),
            path: CHECKOUT.to_owned(),
        }),
        ..question
    }
}

fn bare_command() -> Question {
    Question {
        facts: "in: .\n$ ls".to_owned(),
        ..shell_question()
    }
}

#[test]
fn a_writers_file_change_names_its_checkout_not_the_users_folder() {
    let question = in_checkout(write_question(), "helper-1");
    let card = approval(&question, FOLDER, SCREEN_ROWS);
    let line = card.place().expect("a write has a place").line();
    assert_eq!(
        line,
        format!("in helper-1's checkout {CHECKOUT} \u{b7} inside the workspace")
    );
    assert!(!line.contains("shop"), "{line}");
}

#[test]
fn a_writers_command_names_its_checkout_and_keeps_the_lane_fact() {
    let question = in_checkout(bare_command(), "helper-1");
    let card = approval(&question, FOLDER, SCREEN_ROWS);
    let line = card.place().expect("a command has a place").line();
    assert_eq!(
        line,
        format!("in helper-1's checkout {CHECKOUT} \u{b7} on your machine, not sandboxed")
    );
}

#[test]
fn a_card_with_no_checkout_names_the_folder_as_before() {
    let card = approval(&bare_command(), FOLDER, SCREEN_ROWS);
    let line = card.place().unwrap().line();
    assert!(
        line.contains("not sandboxed") && !line.contains("checkout"),
        "{line}"
    );
}

#[test]
fn a_background_helpers_card_title_carries_its_id() {
    let question = Question {
        background: Some("helper-1".to_owned()),
        ..write_question()
    };
    let card = approval(&question, FOLDER, SCREEN_ROWS);
    assert_eq!(card.title(), "helper-1: Allow this file change?");
    let plain = approval(&write_question(), FOLDER, SCREEN_ROWS);
    assert_eq!(plain.title(), "Allow this file change?");
}
