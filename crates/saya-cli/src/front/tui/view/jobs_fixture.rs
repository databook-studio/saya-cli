//! The jobs the drawer's tests list: one in each of `02` §8's three states,
//! and the drawer over them.
//!
//! The fixture is the spec's own mock-up read back: `● fix-flaky running 3m · 2
//! helpers`, `⏸ docs-pass paused: no progress`, `✓ bump-deps finished · 4 files
//! changed`. A pane reworded into agreeing with itself would still fail.

use super::jobs::{Drawer, Job, Kind, State};

/// `02` §8's first row: a job that is working, with its age and its helpers.
pub(crate) fn running() -> Job {
    Job {
        id: String::from("fix-flaky"),
        state: State::Running,
        age: String::from("3m"),
        helpers: 2,
        summary: String::from("query demo · 3 rows"),
        call: None,
        ..Job::default()
    }
}

/// `02` §8's second row: a job that stopped itself, and why.
pub(crate) fn paused() -> Job {
    Job {
        id: String::from("docs-pass"),
        state: State::Paused,
        summary: String::from("no progress"),
        ..Job::default()
    }
}

/// `02` §8's third row: a job that finished, and what it ended with.
pub(crate) fn finished() -> Job {
    Job {
        id: String::from("bump-deps"),
        state: State::Finished,
        summary: String::from("4 files changed"),
        ..Job::default()
    }
}

/// The three rows, in the order the drawer lists them.
pub(crate) fn jobs() -> Vec<Job> {
    vec![running(), paused(), finished()]
}

/// The drawer over them, the first row selected.
pub(crate) fn drawer() -> Drawer {
    Drawer::new(jobs())
}

/// A background helper that is working: the surface's one line of facts is
/// the helper's own, as the registry words it.
pub(crate) fn helper_running() -> Job {
    Job {
        id: String::from("helper-2"),
        kind: Kind::Helper,
        state: State::Running,
        summary: String::from("explore · running 1m12s · \"map the auth module\""),
        ..Job::default()
    }
}

/// A helper whose own call waits for the operator.
pub(crate) fn helper_waiting() -> Job {
    Job {
        id: String::from("helper-3"),
        kind: Kind::Helper,
        state: State::Paused,
        summary: String::from("explore · waiting for your approval · \"read the lockfile\""),
        call: Some(7),
        ..Job::default()
    }
}

/// A helper that ended with a result nobody has read yet.
pub(crate) fn helper_done() -> Job {
    Job {
        id: String::from("helper-1"),
        kind: Kind::Helper,
        state: State::Finished,
        summary: String::from("explore · done · result queued · \"find the entry point\""),
        result: Some(String::from("The entry point is src/main.rs.")),
        ..Job::default()
    }
}

/// A helper the operator stopped.
pub(crate) fn helper_stopped() -> Job {
    Job {
        id: String::from("helper-4"),
        kind: Kind::Helper,
        state: State::Stopped,
        summary: String::from("explore · stopped · \"scan the logs\""),
        ..Job::default()
    }
}

/// A helper that failed, and the class it failed with.
pub(crate) fn helper_failed() -> Job {
    Job {
        id: String::from("helper-5"),
        kind: Kind::Helper,
        state: State::Failed,
        summary: String::from("explore · failed: provider_error · \"summarise the tests\""),
        ..Job::default()
    }
}

/// The drawer over every helper state, running first.
pub(crate) fn helper_drawer() -> Drawer {
    Drawer::new(vec![
        helper_running(),
        helper_waiting(),
        helper_done(),
        helper_stopped(),
        helper_failed(),
    ])
}
