// A state folder holds far more job folders than one look used to read. Every
// one is looked at, and where that cannot be done in time nothing is removed
// and nothing is reported as deleted.

use crate::commands::coding::job_scan;

/// Job folders that are nobody's concern, named to list first.
fn crowd(jobs: &Path) {
    for n in 0..8_000 {
        fs::create_dir_all(jobs.join(format!("a-{n:05}"))).unwrap();
    }
}

/// A chat with a job and a helper's job holding changes, both listed last.
fn chat_past_the_crowd(sessions: &Path, jobs: &Path) -> (PathBuf, PathBuf) {
    linked_record(sessions, "zz-chat", "zz-chat");
    let job = job_records(jobs, "zz-chat", JobOrigin::Session, Some("completed"));
    let worker = job_records(jobs, "zz-worker", JobOrigin::Cli, Some("completed"));
    fs::write(worker.join("owner-job"), "zz-chat").unwrap();
    fs::write(worker.join("unapplied"), "").unwrap();
    (job, worker)
}

#[test]
fn jobs_listed_after_thousands_of_others_go_with_the_chat() {
    let sessions = scratch("many-found");
    let jobs = jobs(&sessions);
    crowd(&jobs);
    let (job, worker) = chat_past_the_crowd(&sessions, &jobs);
    // Several of them: however the folder lists, some fall past the old cut.
    let more: Vec<PathBuf> = (0..6)
        .map(|n| job_records(&jobs, &format!("zz-chat-p{n}"), JobOrigin::Session, None))
        .collect();
    for job in &more {
        write_request(job, "zz-chat", JobOrigin::Session);
    }
    let folder = left_behind(&jobs, "zz-gone");
    let store = FsSessionStore::new(&sessions);
    let delete = |force| delete_saved_session(&store, &sessions, &jobs, "zz-chat", None, force);
    let refused = delete(false);
    assert!(
        matches!(refused, DeleteOutcome::UnappliedChanges { .. }),
        "{refused:?}"
    );
    assert!(!folder.exists(), "an earlier removal is finished");
    assert_eq!(delete(true), DeleteOutcome::Deleted);
    assert!(!job.exists() && !worker.exists());
    assert!(more.iter().all(|job| !job.exists()));
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

#[test]
fn a_look_cut_short_removes_nothing_and_stays_unfinished() {
    let sessions = scratch("many-cut");
    let jobs = jobs(&sessions);
    let (job, worker) = chat_past_the_crowd(&sessions, &jobs);
    let store = FsSessionStore::new(&sessions);
    let delete = |force| delete_saved_session(&store, &sessions, &jobs, "zz-chat", None, force);
    let cut = job_scan::limited(Duration::ZERO, || delete(false));
    assert!(matches!(cut, DeleteOutcome::Pending { .. }), "{cut:?}");
    assert!(job.exists() && worker.exists() && sessions.join("zz-chat.json").exists());
    // Finished later, it still has no say-so to drop unapplied changes.
    assert!(crate::commands::saved_sessions::unforced(&jobs, "zz-chat"));
    let refused = delete(false);
    assert!(
        matches!(refused, DeleteOutcome::UnappliedChanges { .. }),
        "{refused:?}"
    );
    assert_eq!(delete(true), DeleteOutcome::Deleted);
    assert!(!job.exists() && !worker.exists());
    assert!(!crate::commands::saved_sessions::unforced(&jobs, "zz-chat"));
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

/// A forced delete was given that say-so, so finishing it keeps it.
#[test]
fn a_forced_delete_cut_short_stays_forced() {
    let sessions = scratch("many-forced");
    let jobs = jobs(&sessions);
    chat_past_the_crowd(&sessions, &jobs);
    let store = FsSessionStore::new(&sessions);
    let delete = |force| delete_saved_session(&store, &sessions, &jobs, "zz-chat", None, force);
    let cut = job_scan::limited(Duration::ZERO, || delete(true));
    assert!(matches!(cut, DeleteOutcome::Pending { .. }), "{cut:?}");
    assert!(!crate::commands::saved_sessions::unforced(&jobs, "zz-chat"));
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}
