//! What the running-work panel and `/work` read from the registry: the rows in
//! their order, the words of each state, what is kept and for how long.
use super::view::{HelperRow, HelperState, KEEP_FINISHED, MAX_FINISHED};
use super::{BackgroundHelpers, State};
use saya_agent::{BackgroundOutcome, BackgroundResult};
use saya_types::AgentId;
use std::time::{Duration, Instant};

fn registry() -> BackgroundHelpers {
    BackgroundHelpers::new(&saya_config::ResolvedAgents::default())
}

fn id(text: &str) -> AgentId {
    AgentId::parse(text).unwrap()
}

fn launched(helpers: &BackgroundHelpers, agent: &str, description: &str) {
    helpers.push_for_test(id(agent), "explore", description);
}

fn finished(helpers: &BackgroundHelpers, agent: &str, done: bool, class: Option<&str>) {
    helpers
        .finish(
            &id(agent),
            done,
            format!(r#"{{"summary":"found {agent}"}}"#),
            class.map(str::to_owned),
        )
        .expect("the helper is registered");
}

#[test]
fn a_running_row_names_its_kind_its_age_and_its_task() {
    let helpers = registry();
    launched(&helpers, "helper-2", "map the auth module");
    let rows = helpers.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, HelperState::Running);
    let line = rows[0].line();
    assert!(
        line.starts_with("helper-2 \u{b7} explore \u{b7} running "),
        "{line}"
    );
    assert!(line.ends_with(" \u{b7} \"map the auth module\""), "{line}");
}

#[test]
fn rows_are_listed_running_then_waiting_then_finished_newest_first() {
    let helpers = registry();
    for agent in ["helper-1", "helper-2", "helper-3", "helper-4"] {
        launched(&helpers, agent, "task");
    }
    finished(&helpers, "helper-1", true, None);
    finished(&helpers, "helper-4", false, Some("provider_error"));
    helpers.note_waiting("helper-3", true);
    let order: Vec<(String, HelperState)> = helpers
        .rows()
        .into_iter()
        .map(|row| (row.id, row.state))
        .collect();
    assert_eq!(
        order,
        vec![
            ("helper-2".to_owned(), HelperState::Running),
            ("helper-3".to_owned(), HelperState::Waiting),
            (
                "helper-4".to_owned(),
                HelperState::Failed {
                    class: Some("provider_error".into())
                }
            ),
            ("helper-1".to_owned(), HelperState::Done { queued: true }),
        ]
    );
}

#[test]
fn every_state_has_its_own_words() {
    let facts = |state: HelperState| {
        HelperRow {
            id: "helper-2".into(),
            kind: "explore".into(),
            description: "t".into(),
            state,
            elapsed: Duration::from_secs(72),
            summary: None,
        }
        .facts()
    };
    assert_eq!(
        facts(HelperState::Running),
        "explore \u{b7} running 1m12s \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Waiting),
        "explore \u{b7} waiting for your approval \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Done { queued: true }),
        "explore \u{b7} done \u{b7} result queued \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Done { queued: false }),
        "explore \u{b7} done \u{b7} result sent \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Written { files: 1 }),
        "explore \u{b7} done \u{b7} changes ready (1 file) \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Written { files: 3 }),
        "explore \u{b7} done \u{b7} changes ready (3 files) \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Stopped),
        "explore \u{b7} stopped \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Failed {
            class: Some("provider_error".into())
        }),
        "explore \u{b7} failed: provider_error \u{b7} \"t\""
    );
    assert_eq!(
        facts(HelperState::Failed { class: None }),
        "explore \u{b7} failed \u{b7} \"t\""
    );
}

#[test]
fn a_finished_row_says_its_result_is_queued_until_the_loop_took_it() {
    let helpers = registry();
    launched(&helpers, "helper-1", "one");
    launched(&helpers, "helper-2", "two");
    finished(&helpers, "helper-1", true, None);
    finished(&helpers, "helper-2", true, None);
    // The queue holds the results nobody has taken: only the newest remains.
    helpers.results().clear();
    helpers.results().push(BackgroundResult {
        agent: "helper-2".into(),
        kind: "explore".into(),
        outcome: BackgroundOutcome::Done,
        body: "x".into(),
    });
    let rows = helpers.rows();
    assert_eq!(rows[0].id, "helper-2");
    assert_eq!(rows[0].state, HelperState::Done { queued: true });
    assert_eq!(rows[1].state, HelperState::Done { queued: false });
}

#[test]
fn a_user_stopped_helper_reads_stopped_and_keeps_no_summary() {
    let helpers = registry();
    launched(&helpers, "helper-1", "one");
    assert!(helpers.stop_one(&id("helper-1")));
    let rows = helpers.rows();
    assert_eq!(rows[0].state, HelperState::Stopped);
    assert_eq!(rows[0].summary, None);
}

#[test]
fn stop_all_stops_every_running_helper_and_counts_them() {
    let helpers = registry();
    launched(&helpers, "helper-1", "one");
    launched(&helpers, "helper-2", "two");
    launched(&helpers, "helper-3", "three");
    finished(&helpers, "helper-3", true, None);
    assert_eq!(helpers.stop_all(), 2);
    assert_eq!(helpers.stop_all(), 0);
    assert!(
        helpers
            .rows()
            .iter()
            .filter(|row| row.id != "helper-3")
            .all(|row| row.state == HelperState::Stopped)
    );
}

#[test]
fn a_finished_row_keeps_its_summary_for_the_panel() {
    let helpers = registry();
    launched(&helpers, "helper-1", "one");
    finished(&helpers, "helper-1", true, None);
    assert_eq!(helpers.rows()[0].summary.as_deref(), Some("found helper-1"));
}

#[test]
fn finished_rows_are_kept_five_minutes_then_dropped() {
    let helpers = registry();
    launched(&helpers, "helper-1", "old");
    launched(&helpers, "helper-2", "new");
    finished(&helpers, "helper-1", true, None);
    finished(&helpers, "helper-2", true, None);
    let later = Instant::now() + KEEP_FINISHED + Duration::from_secs(1);
    // Only the first ended long enough ago: age it, as the clock would.
    helpers.age_for_test(&id("helper-1"), KEEP_FINISHED + Duration::from_secs(2));
    let rows = helpers.rows_at(Instant::now());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "helper-2");
    assert!(helpers.rows_at(later).is_empty());
}

#[test]
fn only_the_last_twenty_finished_rows_are_kept() {
    let helpers = registry();
    for n in 1..=(MAX_FINISHED + 3) {
        let agent = format!("helper-{n}");
        launched(&helpers, &agent, "t");
        finished(&helpers, &agent, true, None);
    }
    let rows = helpers.rows();
    assert_eq!(rows.len(), MAX_FINISHED);
    assert_eq!(rows[0].id, format!("helper-{}", MAX_FINISHED + 3));
    assert!(rows.iter().all(|row| row.id != "helper-1"));
}

#[test]
fn a_description_is_one_redacted_bounded_line() {
    let helpers = registry();
    let long = "x".repeat(300);
    launched(
        &helpers,
        "helper-1",
        &format!("first\u{1b}[31m line {long}"),
    );
    let row = &helpers.rows()[0];
    assert!(!row.description.contains('\n'));
    assert!(!row.description.contains('\u{1b}'));
    assert!(row.description.chars().count() <= 80, "{}", row.description);
    assert_eq!(State::Running, State::Running);
}

fn delivered(helpers: &BackgroundHelpers) -> Vec<String> {
    let mut messages = Vec::new();
    helpers.results().set_turn(4);
    helpers.results().deliver(&mut messages);
    messages
        .into_iter()
        .map(|message| message.content)
        .collect()
}

#[test]
fn a_rewind_marks_what_was_queued_and_what_was_running_but_not_what_comes_after() {
    let helpers = registry();
    launched(&helpers, "helper-1", "queued before");
    launched(&helpers, "helper-2", "running through");
    finished(&helpers, "helper-1", true, None);
    helpers.note_rewind();
    finished(&helpers, "helper-2", true, None);
    launched(&helpers, "helper-3", "started after");
    finished(&helpers, "helper-3", true, None);
    let texts = delivered(&helpers);
    assert_eq!(texts.len(), 3);
    assert!(
        texts[0].starts_with("[background helper helper-1")
            && texts[0]
                .lines()
                .next()
                .unwrap()
                .ends_with("files were rewound since this ran]"),
        "queued before the rewind: {}",
        texts[0]
    );
    assert!(
        texts[1].contains("\"note\":\"files were rewound since this ran\""),
        "running when the rewind came: {}",
        texts[1]
    );
    assert!(
        !texts[2].contains("rewound"),
        "after the rewind: {}",
        texts[2]
    );
}

#[test]
fn a_rewound_helper_keeps_a_readable_summary_for_the_panel() {
    let helpers = registry();
    launched(&helpers, "helper-1", "one");
    helpers.note_rewind();
    finished(&helpers, "helper-1", true, None);
    assert_eq!(helpers.rows()[0].summary.as_deref(), Some("found helper-1"));
}

#[test]
fn a_rewind_with_no_helper_changes_nothing() {
    let helpers = registry();
    helpers.note_rewind();
    assert!(helpers.rows().is_empty());
    assert!(delivered(&helpers).is_empty());
}
