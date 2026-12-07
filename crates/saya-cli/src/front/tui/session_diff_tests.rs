//! The whole-session view of the changes pane (`/diff`): the keys that reach it
//! and leave it, the line that opens it, and what it paints — on the same typed
//! diff the slash command's text is rendered from.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::changes_fixture::{model_with_edits, read_step};
use super::direct::{Read, read};
use super::model::Model;
use super::msg::{Cmd, Msg};
use super::run_draw::{Facts, frame};
use super::theme::Charset;
use super::update::update;
use super::update_fixture::{enter, typed};
use crate::commands::recovery::{Body, Fate, FileChange, RecoveryCommand, SessionDiff};
use crate::slash::SlashCommand;

/// A session that changed a text file and a binary one, and left three out.
fn session() -> SessionDiff {
    SessionDiff {
        files: vec![
            FileChange {
                path: "src/calc.py".into(),
                fate: Fate::Edited,
                on_disk: false,
                body: Body::Rows {
                    rows: vec![
                        "@@ -1,1 +1,1 @@".into(),
                        "-old total".into(),
                        "+new total".into(),
                    ],
                    added: 1,
                    removed: 1,
                },
            },
            FileChange {
                path: "logo.png".into(),
                fate: Fate::Edited,
                on_disk: true,
                body: Body::Binary {
                    before_bytes: 6,
                    now_bytes: 8,
                },
            },
        ],
        more_files: 3,
    }
}

fn tab(model: &mut Model) -> Vec<Cmd> {
    update(
        model,
        Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
    )
}

fn painted(model: &Model, charset: Charset, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("backend");
    let facts = Facts {
        charset,
        ..Facts::default()
    };
    terminal
        .draw(|area| frame(model, &facts, area))
        .expect("frame");
    format!("{}", terminal.backend())
        .lines()
        .map(|row| row.trim_matches('"').to_owned())
        .collect()
}

fn row_of(rows: &[String], needle: &str) -> usize {
    rows.iter()
        .position(|row| row.contains(needle))
        .unwrap_or_else(|| panic!("no row says {needle:?} in {rows:#?}"))
}

#[test]
fn tab_in_the_turn_pane_asks_for_the_session_diff_through_the_one_command() {
    let mut model = model_with_edits();
    model.open_changes();
    let cmds = tab(&mut model);
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Recovery(
            RecoveryCommand::SessionDiff
        ))]
    );
}

#[test]
fn the_session_diff_opens_the_pane_on_its_first_row() {
    let mut model = model_with_edits();
    update(&mut model, Msg::SessionDiff(session()));
    let pane = model.changes().expect("the changes pane is open");
    assert_eq!(pane.session, Some(session()));
    assert_eq!(pane.scroll, 0);
}

#[test]
fn tab_in_the_session_pane_returns_to_the_last_turn() {
    let mut model = model_with_edits();
    update(&mut model, Msg::SessionDiff(session()));
    let cmds = tab(&mut model);
    assert!(cmds.is_empty(), "going back asks for nothing: {cmds:?}");
    let pane = model.changes().expect("the pane stays open");
    assert_eq!(pane.session, None);
}

#[test]
fn diff_turn_opens_the_turn_pane_and_diff_asks_the_session_op() {
    let mut model = model_with_edits();
    typed(&mut model, "/diff turn");
    update(&mut model, enter());
    let pane = model.changes().expect("/diff turn opens the pane");
    assert_eq!(pane.session, None);

    let mut model = model_with_edits();
    typed(&mut model, "/diff");
    let cmds = update(&mut model, enter());
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Recovery(
            RecoveryCommand::SessionDiff
        ))],
        "/diff is the session op's, read by the chat layer's table"
    );
}

#[test]
fn diff_turn_with_no_changed_file_says_so_and_opens_nothing() {
    let mut model = Model::default();
    model.begin_turn(String::from("how many orders?"));
    model
        .transcript
        .current()
        .push(crate::front::view::Entry::Activity(
            crate::front::view::Activity {
                steps: vec![read_step()],
                ended: true,
                ..Default::default()
            },
        ));
    let Read::Said(words) = read(&model, "/diff turn") else {
        panic!("nothing changed, so the line is answered with words");
    };
    assert_eq!(words, super::view::changes::NOTHING);
}

#[test]
fn the_session_pane_paints_each_file_and_says_what_was_left_out() {
    let mut model = model_with_edits();
    update(&mut model, Msg::SessionDiff(session()));
    let rows = painted(&model, Charset::Utf8, 100, 30);
    let title = row_of(&rows, "╭ Changed · session");
    let first = row_of(&rows, "src/calc.py  [+1 −1]  edited");
    let minus = row_of(&rows, "-old total");
    let plus = row_of(&rows, "+new total");
    let binary = row_of(&rows, "logo.png  binary · 6 → 8 bytes · not shown");
    let more = row_of(&rows, "+3 more files not shown (limit 20)");
    let keys = row_of(&rows, "Tab turn");
    assert!(title < first && first < minus && minus < plus, "{rows:#?}");
    assert!(plus < binary && binary < more && more < keys, "{rows:#?}");
    assert!(rows[binary].contains("changed on disk"), "{rows:#?}");
}

#[test]
fn the_turn_pane_names_the_key_that_reaches_the_session() {
    let mut model = model_with_edits();
    model.open_changes();
    let rows = painted(&model, Charset::Utf8, 100, 30);
    row_of(&rows, "Tab session");
}

#[test]
fn the_session_pane_fits_sixty_columns_and_ascii() {
    let mut model = model_with_edits();
    update(&mut model, Msg::SessionDiff(session()));
    for charset in [Charset::Utf8, Charset::Ascii] {
        let rows = painted(&model, charset, 60, 24);
        assert!(
            rows.iter().all(|row| row.chars().count() <= 60),
            "{rows:#?}"
        );
        row_of(&rows, "Changed");
    }
}

#[test]
fn the_pane_op_and_the_slash_text_say_the_same_words() {
    use super::ops_fixture::Fixture;
    use super::ops_work::{Work, perform};
    let fixture = Fixture::new("diff-parity");
    let pane = format!("{:?}", perform(&fixture.deps, Work::SessionDiff));
    let text = format!(
        "{:?}",
        perform(&fixture.deps, Work::Recovery(RecoveryCommand::SessionDiff))
    );
    assert_eq!(pane, text);
    assert!(pane.len() > "Notice(\"\")".len(), "{pane}");
}

#[test]
fn no_recorded_edit_opens_the_last_turns_pane_when_a_turn_changed_files() {
    let mut model = model_with_edits();
    update(
        &mut model,
        Msg::NoSessionEdits(String::from("nothing recorded")),
    );
    let pane = model
        .changes()
        .expect("the turn's changes need no recovery");
    assert_eq!(pane.session, None, "it is the last turn's view");
}

#[test]
fn no_recorded_edit_and_no_changed_turn_says_the_words() {
    let mut model = Model::default();
    update(
        &mut model,
        Msg::NoSessionEdits(String::from("nothing recorded")),
    );
    assert!(model.changes().is_none(), "there is nothing to open");
    let shown = format!("{:?}", model.transcript);
    assert!(shown.contains("nothing recorded"), "{shown}");
}
