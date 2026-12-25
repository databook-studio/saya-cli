// A removal that stopped part-way leaves a renamed job folder. Every delete and
// every start finishes it, and until it is gone the chat is not deleted.

fn left_behind(jobs: &Path, job: &str) -> PathBuf {
    let folder = jobs.join(format!(".deleting-{job}-1"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("tool-events.jsonl"), "words").unwrap();
    folder
}

#[cfg(unix)]
#[test]
fn a_job_folder_that_cannot_be_removed_keeps_the_delete_pending() {
    use std::os::unix::fs::PermissionsExt as _;
    let sessions = scratch("interrupted-blocked");
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-1", "sess-1");
    let job = job_records(&jobs, "sess-1", JobOrigin::Session, Some("completed"));
    fs::set_permissions(&job, fs::Permissions::from_mode(0o500)).unwrap();
    let store = FsSessionStore::new(&sessions);
    let delete = || delete_saved_session(&store, &sessions, &jobs, "sess-1", None, false);
    for attempt in 0..2 {
        let outcome = delete();
        assert!(
            matches!(outcome, DeleteOutcome::Pending { .. }),
            "{attempt}: {outcome:?}"
        );
    }
    assert!(sessions.join("sess-1.json").exists(), "the chat stays listed");
    for entry in fs::read_dir(&jobs).unwrap().flatten() {
        let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o700));
    }
    assert_eq!(delete(), DeleteOutcome::Deleted);
    assert!(!jobs.read_dir().unwrap().flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with(".deleting-")
    }));
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

#[test]
fn any_delete_finishes_a_folder_an_earlier_one_left() {
    let sessions = scratch("interrupted-swept");
    let jobs = jobs(&sessions);
    let folder = left_behind(&jobs, "sess-gone");
    fs::write(sessions.join("plain.json"), "{\"id\":\"plain\"}").unwrap();
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "plain", None, false);
    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(!folder.exists());
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

/// On a disk that ignores case, another spelling would remove the record and
/// leave everything filed under the real one.
#[test]
fn an_id_spelled_otherwise_is_not_that_chat() {
    let sessions = scratch("interrupted-case");
    let jobs = jobs(&sessions);
    linked_record(&sessions, "sess-case", "sess-case");
    let job = job_records(&jobs, "sess-case", JobOrigin::Session, Some("completed"));
    let store = FsSessionStore::new(&sessions);
    let outcome = delete_saved_session(&store, &sessions, &jobs, "SESS-CASE", None, false);
    assert_eq!(outcome, DeleteOutcome::NoSuchSession);
    assert!(sessions.join("sess-case.json").exists() && job.exists());
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}

/// A job a saved record still links is not a leftover of the chat it names.
#[test]
fn a_job_another_record_links_is_not_reported_as_left_over() {
    let sessions = scratch("interrupted-fork");
    let jobs = jobs(&sessions);
    linked_record(&sessions, "fork", "source");
    let job = job_records(&jobs, "source", JobOrigin::Session, Some("completed"));
    fs::write(
        job.join("request.json"),
        r#"{"job_id":"source","task":"session source","write_paths":[],"origin":"session"}"#,
    )
    .unwrap();
    let store = FsSessionStore::new(&sessions);
    let left = crate::commands::saved_sessions::owned::leftovers(&store, &sessions, &jobs);
    assert!(left.0.is_empty() && left.1, "{left:?}");
    let _ = fs::remove_dir_all(sessions.parent().unwrap());
}
