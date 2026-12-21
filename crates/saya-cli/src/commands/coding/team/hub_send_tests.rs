//! Sending between the lead, the person and the workers: delivery, naming,
//! refusals, caps and the kept log.

use super::hub_fixture::{lead_reads, team};
use super::{LEAD, MAX_KEPT_MESSAGES, MAX_SENDS, MAX_TEXT_BYTES, SendError, Status};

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
