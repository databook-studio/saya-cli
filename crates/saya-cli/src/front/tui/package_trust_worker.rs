//! The worker behind the package trust card's `y`: fetching the pinned commit
//! is network and file work, so it runs off the loop's thread like every other
//! worker of this surface, and says what happened in the transcript.

use std::sync::Arc;

use super::direct::DirectOutcome;
use super::msg::Worker;
use super::run_front::Forward;
use crate::plugins::packages::fetch::Fetcher;
use crate::plugins::packages::lock::Entry;
use crate::plugins::packages::registry::Pending;
use crate::plugins::packages::{ops, registry::Roots};

/// Trusts `entry` over the real folders and delivers the outcome.
pub(super) fn spawn(front: Arc<Forward>, pending: Pending) {
    tokio::task::spawn_blocking(move || {
        let roots = Roots::current();
        let fetcher = Fetcher::new(roots.state_dir.join("packages-tmp"));
        let entry = pending.entry;
        let outcome = ops::trust_and_install(
            &roots,
            &fetcher,
            &entry,
            &pending.project,
            env!("CARGO_PKG_VERSION"),
        );
        front.deliver(Worker {
            direct: Some(say(&entry, outcome)),
            ..Worker::default()
        });
    });
}

fn say(entry: &Entry, outcome: Result<(), ops::OpError>) -> DirectOutcome {
    match outcome {
        Ok(()) => DirectOutcome::Notice(format!(
            "Trusted the package {}. Its commands and skills load the next time Saya \
             starts in this folder.",
            entry.name
        )),
        Err(error) => DirectOutcome::Error(format!(
            "Could not trust the package {}: {error}",
            entry.name
        )),
    }
}
