//! The direct commands a run's operator types (`03` §4.1), end to end: the
//! line in through the pure update, the command performed on the launch's own
//! dependencies, and the answer folded back through `Msg::Worker` — the path
//! the runtime takes, with no terminal in it.

use std::path::Path;

use super::direct::{Direct, RUN_MOVED};
use super::direct_db::NOTHING_TO_CHART;
use super::direct_fixture::{Fixture, submit};
use super::direct_run;
use super::msg::{Cmd, Msg, Worker};
use super::update::update;
use crate::front::Entry;
use crate::interactive::tui::write_result_overwrite;

/// The newest turn's entries, as the transcript shows them.
fn entries(model: &super::model::Model) -> Vec<&Entry> {
    model
        .turns()
        .last()
        .map(|turn| turn.entries().iter().collect())
        .unwrap_or_default()
}

/// The newest result entry's preview, or a failure naming what was there.
fn preview(model: &super::model::Model) -> &crate::front::ResultPreview {
    entries(model)
        .into_iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::ResultPreview(preview) => Some(preview),
            _ => None,
        })
        .expect("the transcript holds a result entry")
}

/// Runs one direct command through the same worker the port would use and
/// folds its answer back in, as the runtime does.
fn answer(model: &mut super::model::Model, fixture: &Fixture, command: &Direct) {
    let worker = direct_run::perform(&fixture.deps, command.clone());
    update(model, Msg::Worker(worker));
}

#[test]
fn a_select_lands_its_rows_as_a_result_entry() {
    let fixture = Fixture::new("select");
    let mut model = fixture.model();
    let cmds = submit(&mut model, "/sql SELECT id, label FROM events ORDER BY id");
    assert_eq!(
        cmds.len(),
        1,
        "a direct command is one command, never a turn"
    );
    let Cmd::Direct(command) = &cmds[0] else {
        panic!("`/sql` is a direct command, got {:?}", cmds[0]);
    };
    answer(&mut model, &fixture, command);

    let preview = preview(&model);
    assert_eq!(preview.sql, "SELECT id, label FROM events ORDER BY id");
    assert_eq!(
        preview.result.row_count, 2,
        "the fixture's two rows came back"
    );
    assert_eq!(
        preview.result.rows,
        vec![serde_json::json!([1, "one"]), serde_json::json!([2, "two"]),],
        "the rows are the fixture's, in order"
    );
    assert!(
        preview.refusal.is_none(),
        "a held result has no refusal under it"
    );
}

#[test]
fn a_drop_is_refused_by_the_safety_layer_and_renders_the_refusal() {
    let fixture = Fixture::new("refused");
    let mut model = fixture.model();
    let cmds = submit(&mut model, "/sql DROP TABLE events");
    let Cmd::Direct(command) = &cmds[0] else {
        panic!("`/sql` is a direct command, got {:?}", cmds[0]);
    };
    answer(&mut model, &fixture, command);

    assert!(
        !entries(&model)
            .into_iter()
            .any(|entry| matches!(entry, Entry::ResultPreview(_))),
        "a refused statement never lands as rows"
    );
    let refusal = entries(&model)
        .into_iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Error(error) => Some(error.message.clone()),
            _ => None,
        })
        .expect("the refusal is a line of its own");
    assert!(
        refusal.contains("query rejected by read-only safety policy"),
        "the refusal is the safety layer's own words, got {refusal:?}"
    );
    assert!(
        refusal.contains("DROP"),
        "the refusal names the statement it refused, got {refusal:?}"
    );
}

#[test]
fn an_export_writes_the_bytes_todays_export_writes() {
    let fixture = Fixture::new("export");
    let mut model = fixture.model();
    let cmds = submit(&mut model, "/sql SELECT id, label FROM events ORDER BY id");
    let Cmd::Direct(command) = &cmds[0] else {
        panic!("`/sql` is a direct command, got {:?}", cmds[0]);
    };
    answer(&mut model, &fixture, command);
    let result = preview(&model).result.clone();

    let path = fixture.root.join("out.csv");
    let cmds = submit(&mut model, &format!("/export {}", path.display()));
    assert_eq!(cmds.len(), 1, "`/export` is one command, never a turn");
    let Cmd::Direct(command) = &cmds[0] else {
        panic!("`/export` is a direct command, got {:?}", cmds[0]);
    };
    answer(&mut model, &fixture, command);

    let written = std::fs::read(&path).expect("the export wrote the file");
    let today = fixture.root.join("today.csv");
    write_result_overwrite(&result, Path::new(&today), false).expect("today's export writes");
    assert_eq!(
        written,
        std::fs::read(&today).expect("today's export wrote the file"),
        "a new-surface export is byte for byte today's export"
    );
    assert!(
        !written.is_empty(),
        "the export wrote the fixture's rows, not nothing"
    );
}

#[test]
fn a_run_in_the_tui_prints_the_pointer_to_saya_run() {
    // O5: the harness run engine is out of scope for this surface. `/run`,
    // `/run cancel` and `/runs` are one pointer line, never a turn and never
    // a command: the line REPL keeps driving the same engine. The fixture is
    // made once; every form is read against a fresh model.
    let fixture = Fixture::new("run-pointer");
    for line in [
        "/run survey the data --allow workspace-read",
        "/run cancel r-1",
        "/runs",
        "/runs r-1",
    ] {
        let mut model = fixture.model();
        let cmds = submit(&mut model, line);
        assert!(
            cmds.is_empty(),
            "{line} is a pointer, not a command: {cmds:?}"
        );
        assert_eq!(
            model.toast(),
            Some(RUN_MOVED),
            "{line} says the one pointer line"
        );
        assert!(
            matches!(entries(&model).as_slice(), [Entry::UserMessage(message)] if message.text == *line),
            "{line} is echoed as the operator's own line and nothing else: {:?}",
            entries(&model)
        );
    }
}

#[test]
fn a_chart_with_no_result_says_so_in_a_toast() {
    let fixture = Fixture::new("chart");
    let mut model = fixture.model();
    let cmds = submit(&mut model, "/chart");
    assert!(cmds.is_empty(), "nothing is performed: no command");
    assert_eq!(
        model.toast(),
        Some(NOTHING_TO_CHART),
        "the surface says there is nothing to chart, in today's words"
    );
    assert!(
        matches!(entries(&model).as_slice(), [Entry::UserMessage(message)] if message.text == "/chart"),
        "nothing but the operator's own line was written into the transcript: {:?}",
        entries(&model)
    );
}

#[test]
fn a_save_with_no_query_keeps_todays_words() {
    let fixture = Fixture::new("save");
    let mut model = fixture.model();
    let cmds = submit(&mut model, "/investigation save revenue");
    let Cmd::Direct(command) = &cmds[0] else {
        panic!("`/investigation` is a direct command, got {:?}", cmds[0]);
    };
    let worker: Worker = direct_run::perform(&fixture.deps, command.clone());
    assert_eq!(
        worker.message, "Nothing to save yet: run a query first (or pass --sql).",
        "the fill refuses in the words today's TUI uses"
    );
    assert!(
        fixture.trust.bound().is_empty(),
        "nothing was bound by a save"
    );
}

/// A state change whose run could not be prepared says why once, through the
/// worker path: no message was sent, so none is held to resend.
#[test]
fn a_failed_state_change_lands_as_an_error_with_no_held_message() {
    let fixture = Fixture::new("restate-error");
    let mut model = fixture.model();
    let words = "no API key for groq: set GROQ_API_KEY".to_owned();
    update(
        &mut model,
        Msg::Worker(Worker {
            direct: Some(super::direct::DirectOutcome::Error(words.clone())),
            ..Worker::default()
        }),
    );
    let landed = entries(&model)
        .into_iter()
        .find_map(|entry| match entry {
            Entry::Error(error) => Some(error.clone()),
            _ => None,
        })
        .expect("the failure is a line of its own");
    assert_eq!(landed.message, words);
    assert!(!landed.kept, "no message was sent, so none is kept");
}
