use std::sync::Arc;

use super::super::list_text;
use super::fixtures::{Folders, text};
use crate::interactive::SessionAction;
use crate::interactive::session::state::SessionState;
use crate::slash::SlashCommand;

#[test]
fn skills_answers_with_the_listing_of_the_session_s_skills() {
    let folders = Folders::new();
    folders.user("review", &text("review", "Review a diff", "body"));
    folders.project("deploy", &text("deploy", "Ship it", "body"));
    let mut state = SessionState::new("s1", None, "m");
    state.skills = Arc::new(folders.load());
    let SessionAction::Message(words) = state.apply(SlashCommand::Skills, &[]) else {
        panic!("`/skills` answers with a message");
    };
    assert_eq!(words, list_text(&state.skills));
    assert!(
        words.contains("review") && words.contains("deploy"),
        "{words}"
    );
}

#[test]
fn a_session_with_no_skills_says_where_they_go() {
    let mut state = SessionState::new("s1", None, "m");
    let SessionAction::Message(words) = state.apply(SlashCommand::Skills, &[]) else {
        panic!("`/skills` answers with a message");
    };
    assert!(words.starts_with("No skills found"), "{words}");
}
