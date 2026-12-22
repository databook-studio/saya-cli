//! The team's state, over mailboxes that record what reaches them.

use std::sync::{Arc, Mutex};

use super::hub::TeamHub;
use super::hub_fixture::{Mail, facts, team};
use super::{MAX_FILES, MAX_WORKERS, Message, STEP_CHARS, Status, TeamListener, WorkerView};

#[test]
fn a_registered_worker_is_listed_with_what_it_runs_on() {
    let (hub, _, _) = team(&["helper-1"]);
    let workers = hub.workers();
    assert_eq!(workers.len(), 1);
    let worker = &workers[0];
    assert_eq!(worker.id, "helper-1");
    assert_eq!(worker.label, "label of helper-1");
    assert_eq!(worker.status, Status::Running);
    assert_eq!(worker.facts, facts(false));
    assert_eq!(worker.step, None);
    assert!(!worker.has_changes);
    assert_eq!(hub.live(), 1);
    assert!(hub.knows("helper-1") && !hub.knows("helper-9"));
}

#[test]
fn a_step_is_one_redacted_line_of_at_most_120_characters() {
    let (hub, _, _) = team(&["helper-1"]);
    hub.note_step("helper-1", &format!("read\n{}\tend", "a".repeat(300)));
    let step = hub.worker("helper-1").unwrap().step.unwrap();
    assert!(step.chars().count() <= STEP_CHARS, "{step}");
    assert!(!step.contains('\n') && !step.contains('\t'), "{step}");
    assert!(step.starts_with("read a"));
}

#[test]
fn the_files_a_worker_touched_are_unique_and_at_most_twenty() {
    let (hub, _, _) = team(&["helper-1"]);
    for number in 0..30 {
        hub.note_file("helper-1", &format!("src/f{number}.rs"));
    }
    hub.note_file("helper-1", "src/f0.rs");
    let worker = hub.worker("helper-1").unwrap();
    assert_eq!(worker.files.len(), MAX_FILES);
    assert_eq!(worker.files[0], "src/f0.rs");
    assert!(
        worker.has_changes,
        "a worker that touched a file has changes"
    );
}

#[test]
fn waiting_for_approval_shows_and_clears() {
    let (hub, _, _) = team(&["helper-1"]);
    hub.note_waiting("helper-1", true);
    assert_eq!(
        hub.worker("helper-1").unwrap().status,
        Status::WaitingApproval
    );
    hub.note_waiting("helper-1", false);
    assert_eq!(hub.worker("helper-1").unwrap().status, Status::Running);
    hub.set_status("helper-1", Status::Paused);
    assert_eq!(hub.worker("helper-1").unwrap().status, Status::Paused);
}

#[test]
fn finishing_a_worker_keeps_its_tail_and_ends_its_life() {
    let (hub, _, _) = team(&["helper-1", "helper-2"]);
    hub.note_file("helper-1", "a.rs");
    for number in 0..8 {
        hub.note_test("helper-1", &format!("cargo test case_{number}"));
    }
    hub.set_changes("helper-1", vec!["a.rs".into(), "b.rs".into()]);
    hub.finish("helper-1", Status::Done, vec!["flaky: retry".into()]);
    let worker = hub.worker("helper-1").unwrap();
    assert_eq!(worker.status, Status::Done);
    assert!(worker.has_changes);
    let tail = worker.tail.expect("a finished worker has a tail");
    assert_eq!(tail.files, ["a.rs", "b.rs"]);
    assert_eq!(tail.tests.len(), 5, "{:?}", tail.tests);
    assert_eq!(tail.open, ["flaky: retry"]);
    assert_eq!(hub.live(), 1);
    assert_eq!(hub.workers().len(), 2, "a finished worker stays listed");
}
#[derive(Default)]
struct Heard {
    workers: Mutex<Vec<WorkerView>>,
    messages: Mutex<Vec<Message>>,
}
impl TeamListener for Heard {
    fn worker(&self, view: &WorkerView) {
        self.workers.lock().unwrap().push(view.clone());
    }
    fn message(&self, message: &Message) {
        self.messages.lock().unwrap().push(message.clone());
    }
}

#[test]
fn a_listener_hears_every_change_and_message_once() {
    let hub = Arc::new(TeamHub::default());
    let heard = Arc::new(Heard::default());
    hub.set_listener(heard.clone());
    hub.register("helper-1", "look", &facts(false), Arc::new(Mail::default()));
    hub.note_step("helper-1", "read src/lib.rs");
    hub.note_step("helper-1", "read src/lib.rs");
    hub.send("user", "helper-1", "hi").unwrap();
    hub.finish("helper-1", Status::Done, vec![]);
    let states: Vec<(Status, Option<String>)> = heard
        .workers
        .lock()
        .unwrap()
        .iter()
        .map(|view| (view.status, view.step.clone()))
        .collect();
    assert_eq!(
        states,
        [
            (Status::Running, None),
            (Status::Running, Some("read src/lib.rs".into())),
            (Status::Done, Some("read src/lib.rs".into())),
        ]
    );
    assert_eq!(heard.messages.lock().unwrap().len(), 1);
}

#[test]
fn a_worker_expected_before_it_is_registered_gets_a_link_and_others_do_not() {
    let hub = Arc::new(TeamHub::default());
    assert!(hub.link_for("helper-1").is_none());
    hub.expect("helper-1");
    let link = hub
        .link_for("helper-1")
        .expect("expected workers get a link");
    assert_eq!(link.me, "helper-1");
    hub.forget_expected("helper-1");
    assert!(hub.link_for("helper-1").is_none());
}

#[test]
fn a_long_session_keeps_the_newest_workers_and_never_forgets_a_live_one() {
    let hub = Arc::new(TeamHub::default());
    hub.register(
        "helper-live",
        "still working",
        &facts(false),
        Arc::new(Mail::default()),
    );
    for number in 0..(MAX_WORKERS + 6) {
        let id = format!("helper-{number}");
        hub.register(
            &id,
            "done long ago",
            &facts(false),
            Arc::new(Mail::default()),
        );
        hub.finish(&id, Status::Done, vec![]);
    }
    let kept: Vec<String> = hub.workers().into_iter().map(|worker| worker.id).collect();
    assert_eq!(kept.len(), MAX_WORKERS);
    assert!(
        kept.contains(&"helper-live".to_owned()),
        "a live worker stays"
    );
    assert!(
        !kept.contains(&"helper-0".to_owned()),
        "the oldest finished one went"
    );
    assert!(
        kept.contains(&format!("helper-{}", MAX_WORKERS + 5)),
        "the newest stays"
    );
}
