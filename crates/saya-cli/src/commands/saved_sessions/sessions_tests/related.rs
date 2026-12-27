// What belongs only to a session goes with it: its helpers' records and its
// writing workers' jobs. Another chat's records, and a job another chat names,
// stay.

use crate::commands::coding::job_records::owner;
use saya_store::{CHILD_ROTATION_MARK, ParentLink};

fn child_of(sessions: &Path, id: &str, parent: &str, mark: &str) {
    let record = RedactedSession {
helper: None,
        id: id.to_owned(),
        parent: Some(ParentLink {
            id: parent.to_owned(),
            rotation_id: format!("{mark}1"),
        }),
        ..RedactedSession::default()
    };
    let bytes = serde_json::to_vec(&record).expect("the record serializes");
    fs::write(sessions.join(format!("{id}.json")), bytes).expect("written");
}

/// A chat on `job-chat` with one finished writing worker on `job-writer`.
fn chat_with_writer(label: &str) -> (PathBuf, PathBuf, FsSessionStore) {
    let sessions = scratch(label);
    let jobs = jobs(&sessions);
    linked_record(&sessions, "chat", "job-chat");
    job_records(&jobs, "job-chat", JobOrigin::Session, Some("completed"));
    job_records(&jobs, "job-writer", JobOrigin::Session, Some("completed"));
    owner::record_owner(&jobs, &job_id("job-writer"), &job_id("job-chat")).unwrap();
    let store = FsSessionStore::new(&sessions);
    (sessions, jobs, store)
}

fn gone(sessions: &Path, id: &str) -> bool {
    !sessions.join(format!("{id}.json")).exists()
}

#[test]
fn helpers_and_workers_go_with_the_chat_and_forks_stay() {
    let (sessions, jobs, store) = chat_with_writer("related-all");
    child_of(&sessions, "helper", "chat", CHILD_ROTATION_MARK);
    child_of(&sessions, "successor", "chat", "rotation-");
    child_of(&sessions, "other-helper", "another", CHILD_ROTATION_MARK);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "chat", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(gone(&sessions, "chat") && gone(&sessions, "helper"));
    assert!(!gone(&sessions, "successor") && !gone(&sessions, "other-helper"));
    assert!(!jobs.join("job-chat").exists() && !jobs.join("job-writer").exists());
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

#[test]
fn unapplied_changes_refuse_the_delete_until_forced() {
    let (sessions, jobs, store) = chat_with_writer("related-unapplied");
    child_of(&sessions, "helper", "chat", CHILD_ROTATION_MARK);
    owner::set_unapplied(&jobs, &job_id("job-writer"), true).unwrap();
    let outcome = delete_saved_session(&store, &sessions, &jobs, "chat", None, false);
    assert_eq!(
        outcome,
        DeleteOutcome::UnappliedChanges {
            job: "job-writer".into()
        }
    );
    assert!(!gone(&sessions, "chat") && !gone(&sessions, "helper"));
    assert!(jobs.join("job-writer").exists() && jobs.join("job-chat").exists());
    let (code, text) = render_delete(&outcome, "chat");
    assert!(code != 0 && text.contains("--force"), "{text}");
    let outcome = delete_saved_session(&store, &sessions, &jobs, "chat", None, true);
    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(gone(&sessions, "chat") && !jobs.join("job-writer").exists());
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

#[test]
fn a_job_another_chat_names_stays_with_its_workers() {
    let (sessions, jobs, store) = chat_with_writer("related-shared");
    linked_record(&sessions, "fork", "job-chat");
    let outcome = delete_saved_session(&store, &sessions, &jobs, "chat", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(gone(&sessions, "chat") && !gone(&sessions, "fork"));
    assert!(jobs.join("job-chat").exists() && jobs.join("job-writer").exists());
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}
