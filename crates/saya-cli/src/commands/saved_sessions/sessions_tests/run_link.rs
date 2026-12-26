// What deleting a saved session does with the job its record links: the
// session's own finished run goes with the record, a run that is still open
// refuses the whole delete, and a job the session did not open is never
// touched.

use crate::commands::coding::{CodingJobRequest, JobOrigin};
use saya_store::RunLink;
use saya_types::JobId;
use std::{fs, path::Path};

fn job_id(id: &str) -> JobId {
    JobId::parse(id).expect("the fixture's job id parses")
}

/// The request a job of `origin` was created with, written where the job's own
/// records keep it.
fn write_request(job: &Path, id: &str, origin: JobOrigin) {
    let request = CodingJobRequest::new(job_id(id), format!("session {id}"), Vec::new())
        .expect("the fixture's request is valid")
        .with_origin(origin)
        .expect("the fixture's origin is valid");
    fs::write(
        job.join("request.json"),
        serde_json::to_vec(&request).expect("the request serializes"),
    )
    .expect("the job's records are writable");
}

/// A job's records directory under `jobs`, with its request and — when the job
/// recorded one — its terminal outcome block.
fn job_records(jobs: &Path, id: &str, origin: JobOrigin, state: Option<&str>) -> std::path::PathBuf {
    let job = jobs.join(id);
    fs::create_dir_all(&job).expect("the job's records are creatable");
    write_request(&job, id, origin);
    if let Some(state) = state {
        fs::write(job.join("outcome.json"), format!("{{\"state\":\"{state}\"}}"))
            .expect("the outcome block is writable");
    }
    job
}

/// A saved session whose record links `job`: the link a session writes once its
/// run is prepared.
fn linked_record(sessions: &Path, id: &str, job: &str) {
    let record = RedactedSession {
helper: None,
        id: id.to_owned(),
        run: Some(RunLink {
            job: job_id(job),
            epoch: 1,
        }),
        ..RedactedSession::default()
    };
    fs::write(
        sessions.join(format!("{id}.json")),
        serde_json::to_vec(&record).expect("the record serializes"),
    )
    .expect("the record is writable");
}

#[test]
fn a_finished_session_run_is_deleted_with_its_record() {
    let sessions = scratch("link-finished");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-one", "job-one");
    let job = job_records(&jobs, "job-one", JobOrigin::Session, Some("completed"));
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-one", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(
        !sessions.join("sess-one.json").exists(),
        "the record is gone"
    );
    assert!(!job.exists(), "the session's own finished run is gone");
    let (code, text) = render_delete(&outcome, "sess-one");
    assert_eq!(code, 0, "{text}");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_live_run_refuses_the_delete_and_keeps_both() {
    let sessions = scratch("link-live");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-live", "job-live");
    let job = job_records(&jobs, "job-live", JobOrigin::Session, None);
    // The in-place root the job works, and the lease a live run holds on it.
    fs::write(
        job.join("inplace-root.json"),
        format!(
            "{{\"version\":2,\"root_id\":\"loc-root-live\",\"root_path\":\"/tmp/site\",\
             \"snapshot_id\":\"snap-live\",\"plan_sha256\":\"{}\",\"git\":false}}",
            "a".repeat(64)
        ),
    )
    .expect("the root record is writable");
    let _run = crate::commands::coding::hold_job(&jobs, "job-live").expect("the run holds its job");
    let _lease = hold_lease(&jobs, "loc-root-live");
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-live", None, false);
    assert_eq!(
        outcome,
        DeleteOutcome::LiveRun {
            job: "job-live".to_owned()
        },
        "a held lease refuses the delete"
    );
    assert!(sessions.join("sess-live.json").exists(), "the record is kept");
    assert!(job.exists(), "the job is kept");
    assert!(
        !base.join("lifecycle").exists(),
        "no tombstone was written"
    );
    let (code, text) = render_delete(&outcome, "sess-live");
    assert_eq!(code, EXIT_SESSIONS_ERROR);
    assert!(text.contains("job-live"), "the refusal names the job: {text}");
    assert!(
        text.contains(RUN_STILL_OPEN),
        "the refusal is the one sentence: {text}"
    );
    let _ = fs::remove_dir_all(base);
}

/// The records of a job working in place over the folder `root`.
fn works_over(job: &Path, root: &str) {
    let record = format!(
        "{{\"version\":2,\"root_id\":\"{root}\",\"root_path\":\"/tmp/site\",\
         \"snapshot_id\":\"snap\",\"plan_sha256\":\"{}\",\"git\":false}}",
        "a".repeat(64)
    );
    fs::write(job.join("inplace-root.json"), record).expect("the root record is writable");
}

/// Another chat open on the same folder holds its lease and marks its own job;
/// this chat's run is over, so it goes.
#[test]
fn a_folder_in_use_by_someone_else_does_not_keep_a_finished_chat() {
    let sessions = scratch("link-folder");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-done", "job-done");
    let job = job_records(&jobs, "job-done", JobOrigin::Session, Some("completed"));
    works_over(&job, "loc-root-busy");
    let other = job_records(&jobs, "job-other", JobOrigin::Session, None);
    works_over(&other, "loc-root-busy");
    // The mark first: taking it makes the lease folder private, as a run does.
    let _run = crate::commands::coding::hold_job(&jobs, "job-other").expect("its own job");
    let _lease = hold_lease(&jobs, "loc-root-busy");
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-done", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(!job.exists() && other.exists());
    let _ = fs::remove_dir_all(base);
}

/// An earlier version holding the folder marks no job, so this chat's may be
/// the one it runs: nothing is removed until it lets go.
#[test]
fn a_folder_held_by_an_earlier_version_keeps_the_chat() {
    let sessions = scratch("link-earlier");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-old", "job-old");
    let job = job_records(&jobs, "job-old", JobOrigin::Session, Some("completed"));
    works_over(&job, "loc-root-old");
    let lease = hold_lease(&jobs, "loc-root-old");
    let store = FsSessionStore::new(&sessions);
    let delete = || delete_saved_session(&store, &sessions, &jobs, "sess-old", None, false);
    let refused = delete();
    assert!(
        matches!(refused, DeleteOutcome::LiveRun { .. }),
        "{refused:?}"
    );
    assert!(job.exists() && sessions.join("sess-old.json").exists());
    drop(lease);
    assert_eq!(delete(), DeleteOutcome::Deleted);
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_job_the_command_line_opened_is_kept_when_the_session_goes() {
    let sessions = scratch("link-cli");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-cli", "job-cli");
    let job = job_records(&jobs, "job-cli", JobOrigin::Cli, Some("completed"));
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-cli", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(
        !sessions.join("sess-cli.json").exists(),
        "the record still goes"
    );
    assert!(job.exists(), "a job the CLI opened is never touched");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_chats_job_that_never_recorded_an_end_goes_with_the_chat() {
    let sessions = scratch("link-unfinished");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-paused", "job-paused");
    let job = job_records(&jobs, "job-paused", JobOrigin::Session, None);
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-paused", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(
        !sessions.join("sess-paused.json").exists(),
        "the record goes"
    );
    assert!(!job.exists(), "a chat's job goes with the chat");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_record_without_a_link_deletes_as_it_always_did() {
    let sessions = scratch("link-none");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    fs::write(sessions.join("plain.json"), "{\"id\":\"plain\"}").unwrap();
    let unrelated = job_records(&jobs, "job-other", JobOrigin::Session, Some("completed"));
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "plain", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(!sessions.join("plain.json").exists(), "the record is gone");
    assert!(
        unrelated.exists(),
        "a record with no link names no job to remove"
    );
    let _ = fs::remove_dir_all(base);
}

/// Holds a folder's lease the way a live run does: one open descriptor on the
/// same lock file, taken with the same non-blocking lock this host's
/// `InPlaceLease` takes — a `flock` on unix and a byte-range lock on Windows, so
/// the refusal case has a lease to hold wherever the suite runs.
fn hold_lease(jobs: &Path, root_id: &str) -> fs::File {
    let directory = jobs.join("inplace-leases");
    fs::create_dir_all(&directory).unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join(format!("{root_id}.lock")))
        .unwrap();
    file.try_lock().expect("the test takes the lease");
    file
}

/// What a delete by an earlier version left: the job that names the chat is
/// still there with no record. Naming the chat removes it.
#[test]
fn records_left_by_an_earlier_delete_go_when_the_chat_is_named() {
    let sessions = scratch("link-leftover");
    let base = sessions.parent().unwrap().to_path_buf();
    let jobs = jobs(&sessions);
    let job = job_records(&jobs, "sess-gone", JobOrigin::Session, None);
    fs::write(
        job.join("request.json"),
        r#"{"job_id":"sess-gone","task":"session sess-gone","write_paths":[],"origin":"session"}"#,
    )
    .unwrap();
    let other = job_records(&jobs, "job-cli", JobOrigin::Cli, Some("completed"));
    fs::create_dir_all(jobs.join("snapshots").join("sess-gone")).unwrap();
    let store = FsSessionStore::new(&sessions);
    assert_eq!(
        crate::commands::saved_sessions::owned::leftovers(&store, &sessions, &jobs).0,
        ["sess-gone"]
    );
    let outcome = delete_saved_session(&store, &sessions, &jobs, "sess-gone", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted, "{outcome:?}");
    assert!(!job.exists() && !jobs.join("snapshots").join("sess-gone").exists());
    assert!(other.exists(), "a job that names no chat is left alone");
    let _ = fs::remove_dir_all(base);
}
