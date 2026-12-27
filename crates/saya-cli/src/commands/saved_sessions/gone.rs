//! Which ids name nothing any more: neither a saved chat nor a job.

use std::collections::HashSet;
use std::path::Path;

/// The ones of `ids` that are gone from this user's folders.
pub(crate) fn gone(ids: Vec<String>) -> Vec<String> {
    let sessions = crate::interactive::session::lifecycle::paths::default_session_dir();
    let jobs = crate::commands::coding::job_records::root();
    gone_from(&sessions, &jobs, ids)
}

/// Nothing is taken for gone while a folder cannot be read. A program that runs
/// no job has no folder of them.
fn gone_from(sessions: &Path, jobs: &Path, mut ids: Vec<String>) -> Vec<String> {
    let Some(saved) = names(sessions) else {
        return Vec::new();
    };
    let jobs = match jobs.exists() {
        true => names(jobs),
        false => Some(HashSet::new()),
    };
    let Some(jobs) = jobs else {
        return Vec::new();
    };
    ids.retain(|id| {
        let record = format!("{id}.json");
        !saved.contains(id) && !saved.contains(&record) && !jobs.contains(id)
    });
    ids
}

fn names(folder: &Path) -> Option<HashSet<String>> {
    let mut names = HashSet::new();
    for entry in std::fs::read_dir(folder).ok()? {
        names.extend(entry.ok()?.file_name().into_string());
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_gone_when_neither_a_chat_nor_a_job_has_it() {
        let root = crate::spending::test_support::scratch("gone");
        let (sessions, jobs) = (root.join("sessions"), root.join("coding"));
        let ids = || ["saved", "open", "job", "left"].map(str::to_owned).to_vec();
        assert!(gone_from(&sessions, &jobs, ids()).is_empty(), "not known");
        std::fs::create_dir_all(sessions.join("open")).unwrap();
        std::fs::write(sessions.join("saved.json"), "{}").unwrap();
        assert_eq!(gone_from(&sessions, &jobs, ids()), ["job", "left"]);
        std::fs::create_dir_all(jobs.join("job")).unwrap();
        assert_eq!(gone_from(&sessions, &jobs, ids()), ["left"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
