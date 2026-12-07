//! The `@` list's two kinds of rows and its session cache: tables beside files,
//! a listing kept until a turn changes files, and the walk asked again, narrowed,
//! when its bounds cut it short.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::changes_fixture::model_with_edits;
use super::model::Model;
use super::model_mention::MentionAnswer;
use super::msg::{Cmd, Msg};
use super::update::update;
use crate::chat::mention_rank::MentionKind;
use crate::chat::{ChatEvent, ChatOutcome};

fn typed(model: &mut Model, text: &str) -> Vec<Cmd> {
    text.chars()
        .flat_map(|character| {
            let key = KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE);
            update(model, Msg::Key(key))
        })
        .collect()
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn full(paths: &[&str], more: bool, tables: &[&str]) -> Msg {
    Msg::Mentions(MentionAnswer {
        paths: names(paths),
        more,
        tables: Some(names(tables)),
        ..MentionAnswer::default()
    })
}

fn texts(model: &Model) -> Vec<(MentionKind, String)> {
    model
        .mention_rows()
        .into_iter()
        .map(|row| (row.kind, row.text))
        .collect()
}

/// A connected database's tables stay in the list, ahead of the files.
#[test]
fn tables_and_files_are_offered_together() {
    let mut model = Model::default();
    let _ = typed(&mut model, "@");
    let _ = update(
        &mut model,
        full(&["src/orders.rs", "README.md"], false, &["orders"]),
    );
    assert_eq!(
        texts(&model),
        vec![
            (MentionKind::Table, "orders".to_owned()),
            (MentionKind::File, "README.md".to_owned()),
            (MentionKind::File, "src/orders.rs".to_owned()),
        ]
    );
    let _ = typed(&mut model, "order");
    assert_eq!(texts(&model).len(), 2, "the fragment filters both kinds");
    // Choosing the table inserts `@orders` like any other name.
    let _ = update(
        &mut model,
        Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
    );
    assert_eq!(model.composer(), "@orders ");
}

/// With no workspace the walk finds nothing and the list is the tables alone.
#[test]
fn no_workspace_offers_tables_only() {
    let mut model = Model::default();
    let _ = typed(&mut model, "@");
    let _ = update(&mut model, full(&[], false, &["orders", "customers"]));
    assert!(
        texts(&model)
            .iter()
            .all(|(kind, _)| *kind == MentionKind::Table)
    );
    assert_eq!(texts(&model).len(), 2);
}

/// The listing is walked once and kept: reopening the list asks for nothing.
#[test]
fn the_listing_is_cached_for_the_session() {
    let mut model = Model::default();
    assert_eq!(typed(&mut model, "@"), vec![Cmd::Mentions(String::new())]);
    let _ = update(&mut model, full(&["a.rs"], false, &[]));
    model.close_mention();
    model.composer.clear();
    let cmds = typed(&mut model, "@");
    assert!(
        cmds.is_empty(),
        "the cached listing serves the reopen: {cmds:?}"
    );
    assert_eq!(texts(&model).len(), 1, "the rows are there at once");
}

/// A turn that changed files outdates the listing; one that did not, does not.
#[test]
fn a_turn_that_changed_files_refreshes_the_listing() {
    let mut model = model_with_edits();
    let _ = typed(&mut model, "@");
    let _ = update(&mut model, full(&["a.rs"], false, &[]));
    model.close_mention();
    model.composer.clear();
    let _ = update(
        &mut model,
        Msg::Chat(ChatEvent::TurnEnded(ChatOutcome::Answered)),
    );
    assert_eq!(
        typed(&mut model, "@"),
        vec![Cmd::Mentions(String::new())],
        "the reopen after a turn that wrote files walks again"
    );

    let mut quiet = Model::default();
    let _ = typed(&mut quiet, "@");
    let _ = update(&mut quiet, full(&["a.rs"], false, &[]));
    quiet.close_mention();
    quiet.composer.clear();
    let _ = update(
        &mut quiet,
        Msg::Chat(ChatEvent::TurnEnded(ChatOutcome::Answered)),
    );
    assert!(
        typed(&mut quiet, "@").is_empty(),
        "no file changed, nothing to refresh"
    );
}

/// A listing a bound cut short is walked again for what is typed; a complete one
/// is not, and an answer for a fragment no longer typed is dropped.
#[test]
fn typing_over_a_cut_short_listing_walks_it_narrowed() {
    let mut model = Model::default();
    let _ = typed(&mut model, "@");
    let _ = update(&mut model, full(&["a.rs"], true, &[]));
    assert_eq!(typed(&mut model, "z"), vec![Cmd::Mentions("z".to_owned())]);
    let stale = Msg::Mentions(MentionAnswer {
        asked: "q".to_owned(),
        paths: names(&["q.rs"]),
        ..MentionAnswer::default()
    });
    assert!(update(&mut model, stale).is_empty());
    assert!(
        texts(&model).is_empty(),
        "an answer for another fragment is dropped"
    );
    let answer = Msg::Mentions(MentionAnswer {
        asked: "z".to_owned(),
        paths: names(&["zz/z.rs"]),
        ..MentionAnswer::default()
    });
    let _ = update(&mut model, answer);
    assert_eq!(texts(&model).len(), 1);

    let mut whole = Model::default();
    let _ = typed(&mut whole, "@");
    let _ = update(&mut whole, full(&["a.rs"], false, &[]));
    assert!(
        typed(&mut whole, "a").is_empty(),
        "a complete listing needs no second walk"
    );
}
