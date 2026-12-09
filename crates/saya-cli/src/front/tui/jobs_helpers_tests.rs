//! Background helpers in the drawer through the pure update: folded beside the
//! jobs in the order the panel lists them, walked and stopped with the same
//! keys, read with `↵`, and counted for the status row. `/work` opens it.

use ratatui::crossterm::event::KeyCode;

use super::jobs::JobReport;
use super::jobs_fixture::{ctrl_j, model, notices, press};
use super::msg::{Cmd, Msg, Worker};
use super::update::update;
use super::view::jobs::Job;
use super::view::jobs_fixture::{
    helper_done, helper_failed, helper_running, helper_stopped, helper_waiting,
};

fn helpers(rows: Vec<Job>) -> Msg {
    Msg::Worker(Worker {
        job: Some(JobReport::Helpers(rows)),
        ..Worker::default()
    })
}

fn ids(model: &super::model::Model) -> Vec<String> {
    model.jobs().rows.iter().map(|row| row.id.clone()).collect()
}

#[test]
fn helpers_are_listed_with_the_jobs_running_first_then_waiting_then_finished() {
    let mut model = model();
    update(
        &mut model,
        helpers(vec![
            helper_done(),
            helper_waiting(),
            helper_running(),
            helper_failed(),
        ]),
    );
    assert_eq!(
        ids(&model),
        vec![
            "fix-flaky",
            "helper-2",
            "docs-pass",
            "helper-3",
            "bump-deps",
            "helper-1",
            "helper-5"
        ],
        "running, then waiting or paused, then finished, each group in the order stated"
    );
}

#[test]
fn a_new_job_list_keeps_the_helpers_and_a_new_helper_list_keeps_the_jobs() {
    let mut model = model();
    update(&mut model, helpers(vec![helper_running()]));
    update(&mut model, super::jobs_fixture::listed());
    assert!(
        ids(&model).contains(&"helper-2".to_owned()),
        "{:?}",
        ids(&model)
    );
    update(&mut model, helpers(Vec::new()));
    assert_eq!(ids(&model), vec!["fix-flaky", "docs-pass", "bump-deps"]);
}

#[test]
fn the_selection_follows_its_row_when_the_list_changes() {
    let mut model = model();
    update(
        &mut model,
        helpers(vec![helper_running(), helper_stopped()]),
    );
    update(&mut model, ctrl_j());
    // fix-flaky, helper-2, docs-pass, bump-deps, helper-4: select helper-2.
    update(&mut model, press(KeyCode::Down));
    assert_eq!(model.jobs().selected_row().unwrap().id, "helper-2");
    update(
        &mut model,
        helpers(vec![helper_waiting(), helper_running()]),
    );
    assert_eq!(
        model.jobs().selected_row().unwrap().id,
        "helper-2",
        "the row stays selected though others came and went"
    );
}

#[test]
fn x_then_y_on_a_helper_row_stops_that_helper() {
    let mut model = model();
    update(&mut model, helpers(vec![helper_running()]));
    update(&mut model, ctrl_j());
    update(&mut model, press(KeyCode::Down));
    let cmds = update(&mut model, press(KeyCode::Char('x')));
    assert!(cmds.is_empty(), "x asks first: {cmds:?}");
    assert_eq!(model.jobs().ask().as_deref(), Some("stop helper-2? y/n"));
    let cmds = update(&mut model, press(KeyCode::Char('y')));
    assert_eq!(cmds, vec![Cmd::CancelJob("helper-2".to_owned())]);
}

#[test]
fn n_on_the_stop_confirm_stops_nothing() {
    let mut model = model();
    update(&mut model, helpers(vec![helper_running()]));
    update(&mut model, ctrl_j());
    update(&mut model, press(KeyCode::Down));
    update(&mut model, press(KeyCode::Char('x')));
    let cmds = update(&mut model, press(KeyCode::Char('n')));
    assert!(cmds.is_empty(), "{cmds:?}");
}

#[test]
fn enter_on_a_finished_helper_prints_its_summary_in_the_transcript() {
    let mut model = model();
    update(&mut model, helpers(vec![helper_done()]));
    update(&mut model, ctrl_j());
    // fix-flaky, docs-pass, bump-deps, helper-1 (finished rows last).
    for _ in 0..3 {
        update(&mut model, press(KeyCode::Down));
    }
    assert_eq!(model.jobs().selected_row().unwrap().id, "helper-1");
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert!(cmds.is_empty(), "reading asks nothing of the run: {cmds:?}");
    let said = notices(&model);
    assert!(
        said.iter()
            .any(|line| line == "The entry point is src/main.rs."),
        "{said:?}"
    );
    assert!(!model.jobs_open(), "the transcript is where it is read");
}

#[test]
fn the_status_counts_running_and_waiting_helpers_only() {
    let mut model = model();
    assert_eq!(model.running_helpers(), 0);
    update(
        &mut model,
        helpers(vec![
            helper_running(),
            helper_waiting(),
            helper_done(),
            helper_stopped(),
        ]),
    );
    assert_eq!(model.running_helpers(), 2);
}

#[test]
fn slash_work_opens_the_drawer_and_sends_nothing() {
    let mut model = model();
    model.insert("/work");
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert!(cmds.is_empty(), "`/work` is not a turn: {cmds:?}");
    assert!(model.jobs_open());
    assert_eq!(model.composer(), "");
}

fn cancelled() -> Msg {
    Msg::Chat(crate::chat::ChatEvent::TurnEnded(
        crate::chat::ChatOutcome::Cancelled,
    ))
}

#[test]
fn esc_says_how_many_background_helpers_still_run() {
    let mut model = model();
    update(
        &mut model,
        helpers(vec![helper_running(), helper_waiting(), helper_done()]),
    );
    update(&mut model, cancelled());
    assert!(
        notices(&model).contains(
            &"turn stopped \u{2014} 2 background helpers still running (Ctrl+J)".to_owned()
        ),
        "{:?}",
        notices(&model)
    );
}

#[test]
fn the_receipt_is_singular_for_one_and_silent_for_none() {
    let mut model = model();
    update(&mut model, helpers(vec![helper_running()]));
    update(&mut model, cancelled());
    assert!(
        notices(&model).contains(
            &"turn stopped \u{2014} 1 background helper still running (Ctrl+J)".to_owned()
        )
    );
    let mut quiet = super::jobs_fixture::model();
    update(&mut quiet, cancelled());
    assert!(
        !notices(&quiet)
            .iter()
            .any(|line| line.contains("background helper"))
    );
}
