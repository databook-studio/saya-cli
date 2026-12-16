//! The team's state, over mailboxes that record what reaches them.

use std::sync::{Arc, Mutex};

use saya_agent::{BackgroundResults, SteeringError};

use super::hub::TeamHub;
use super::mail::WorkerMail;
use super::{
    LEAD, MAX_FILES, MAX_KEPT_MESSAGES, MAX_SENDS, MAX_TEXT_BYTES, MAX_WORKERS, Message,
    STEP_CHARS, SendError, Status, TeamListener, WorkerView,
};
use crate::commands::coding::HelperFacts;

#[derive(Default)]
struct Mail {
    got: Mutex<Vec<String>>,
    full: Mutex<bool>,
    paused: Mutex<Vec<&'static str>>,
}

#[async_trait::async_trait]
impl WorkerMail for Mail {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        if *self.full.lock().unwrap() {
            return Err(SteeringError::Full);
        }
        self.got
            .lock()
            .unwrap()
            .push(format!("From {sender}: {text}"));
        Ok(())
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        self.paused.lock().unwrap().push("pause");
        Ok(1)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        self.paused.lock().unwrap().push("resume");
        Ok(())
    }
    fn is_paused(&self, _ticket: u64) -> bool {
        true
    }
    async fn wait_paused(&self, _ticket: u64) -> bool {
        true
    }
}

fn facts(write: bool) -> HelperFacts {
    HelperFacts {
        background: true,
        profile: "wone".into(),
        provider: "openai_compatible".into(),
        model: "worker-model".into(),
        agent_type: if write { "general" } else { "explore" }.into(),
        skills: vec!["review".into()],
        allow_write: write,
    }
}

fn team(ids: &[&str]) -> (Arc<TeamHub>, Vec<Arc<Mail>>, BackgroundResults) {
    let hub = Arc::new(TeamHub::default());
    let results = BackgroundResults::default();
    hub.bind_lead(results.clone());
    let mails: Vec<Arc<Mail>> = ids.iter().map(|_| Arc::new(Mail::default())).collect();
    for (id, mail) in ids.iter().zip(&mails) {
        hub.register(id, &format!("label of {id}"), &facts(false), mail.clone());
    }
    (hub, mails, results)
}

fn lead_reads(results: &BackgroundResults) -> Vec<String> {
    let mut messages = Vec::new();
    results.deliver(&mut messages);
    messages.into_iter().map(|m| m.content).collect()
}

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

#[test]
fn the_lead_reaches_a_worker_through_its_mailbox_and_the_log() {
    let (hub, mails, _) = team(&["helper-1"]);
    let sent = hub.send(LEAD, "helper-1", "use the v2 schema").unwrap();
    assert_eq!(
        mails[0].got.lock().unwrap().as_slice(),
        ["From lead: use the v2 schema"]
    );
    assert_eq!((sent.from.as_str(), sent.to.as_str()), ("lead", "helper-1"));
    assert_eq!(hub.messages(50), vec![sent]);
}

#[test]
fn the_person_is_named_in_the_workers_transcript() {
    let (hub, mails, _) = team(&["helper-1"]);
    hub.send("user", "helper-1", "stop touching the tests")
        .unwrap();
    assert_eq!(
        mails[0].got.lock().unwrap().as_slice(),
        ["From the user: stop touching the tests"]
    );
}

#[test]
fn a_worker_reaches_a_peer_and_names_itself_by_id_and_label() {
    let (hub, mails, _) = team(&["helper-1", "helper-2"]);
    hub.send("helper-1", "helper-2", "the API is ready")
        .unwrap();
    assert_eq!(
        mails[1].got.lock().unwrap().as_slice(),
        ["From helper-1 (label of helper-1): the API is ready"]
    );
    assert!(mails[0].got.lock().unwrap().is_empty());
}

#[test]
fn a_worker_reaches_the_lead_with_the_leads_next_turn_input_only() {
    let (hub, _, results) = team(&["helper-1"]);
    hub.send("helper-1", LEAD, "blocked on the schema").unwrap();
    assert!(results.has_unread());
    assert_eq!(
        lead_reads(&results),
        ["[team message] From helper-1 (label of helper-1): blocked on the schema"]
    );
}

#[test]
fn a_refused_send_says_why_and_logs_nothing() {
    let (hub, _, results) = team(&["helper-1", "helper-2"]);
    hub.set_status("helper-2", Status::Running);
    hub.finish("helper-2", Status::Done, vec![]);
    let cases = [
        (hub.send(LEAD, "helper-9", "hi"), "no worker named helper-9"),
        (hub.send(LEAD, "helper-2", "hi"), "helper-2 has finished"),
        (hub.send("helper-1", "helper-1", "hi"), "itself"),
        (hub.send(LEAD, LEAD, "hi"), "no worker named lead"),
        (
            hub.send(LEAD, "helper-1", &"x".repeat(MAX_TEXT_BYTES + 1)),
            "2048",
        ),
    ];
    for (result, words) in cases {
        let error = result.expect_err(words);
        assert!(error.to_string().contains(words), "{error}: wants {words}");
    }
    assert!(
        matches!(hub.send(LEAD, "helper-9", "x"), Err(SendError::Unknown(_, known)) if known.contains(&"helper-1".to_owned()))
    );
    assert!(hub.messages(50).is_empty());
    assert!(!results.has_unread());
}

#[test]
fn a_worker_sends_at_most_thirty_two_and_is_sent_at_most_thirty_two() {
    let (hub, mails, _) = team(&["helper-1", "helper-2"]);
    for _ in 0..MAX_SENDS {
        hub.send("helper-1", LEAD, "update").unwrap();
    }
    let capped = hub.send("helper-1", "helper-2", "one more").unwrap_err();
    assert_eq!(capped, SendError::SenderCap);
    assert!(capped.to_string().contains("32"), "{capped}");
    for _ in 0..MAX_SENDS {
        hub.send(LEAD, "helper-2", "hello").unwrap();
    }
    let full = hub.send("user", "helper-2", "hello").unwrap_err();
    assert_eq!(full, SendError::RecipientCap("helper-2".into()));
    assert!(full.to_string().contains("32"), "{full}");
    assert_eq!(mails[1].got.lock().unwrap().len(), MAX_SENDS);
}

#[test]
fn a_full_inbox_is_said_in_a_sentence() {
    let (hub, mails, _) = team(&["helper-1"]);
    *mails[0].full.lock().unwrap() = true;
    let error = hub.send(LEAD, "helper-1", "hi").unwrap_err();
    assert_eq!(error, SendError::InboxFull("helper-1".into()));
    assert!(error.to_string().contains("inbox is full"), "{error}");
    assert!(hub.messages(50).is_empty());
}

#[test]
fn the_log_keeps_the_newest_two_hundred_and_serves_the_newest_n_last() {
    let ids: Vec<String> = (0..8).map(|n| format!("helper-{n}")).collect();
    let (hub, _, _) = team(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    for number in 0..240 {
        hub.send("user", &ids[number % 8], &format!("m{number}"))
            .unwrap();
    }
    let all = hub.messages(usize::MAX);
    assert_eq!(all.len(), MAX_KEPT_MESSAGES);
    assert_eq!(all[0].text, "m40", "the oldest forty fell out");
    assert_eq!(all.last().unwrap().text, "m239");
    let last = hub.messages(3);
    assert_eq!(
        last.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
        ["m237", "m238", "m239"]
    );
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
