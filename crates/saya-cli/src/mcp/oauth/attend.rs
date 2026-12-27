//! A sign-in run beside other work, for a surface that must go on answering:
//! the two steps of the terminal's own [`login`](super::command::login), each
//! ended by a stop or a time limit. The second has a thread of its own, because
//! the key store may block.

use std::sync::Arc;
use std::time::Duration;

use saya_config::{ResolvedMcpServer, SecretResolver};

use super::attempt::Attempt;
use super::command;
use super::login::{Found, LoginContext, look_up};
use super::open::Opener;

/// How a sign-in ended. In every case but the first nothing was stored.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    SignedIn,
    Cancelled,
    TimedOut,
    Failed(command::Failure),
}

impl Ended {
    /// Out of time is one end, whichever clock ran out first.
    pub(super) fn of(done: Result<(), command::Failure>) -> Self {
        match done {
            Ok(()) => Self::SignedIn,
            Err(why) if why.timed_out => Self::TimedOut,
            Err(why) => Self::Failed(why),
        }
    }
}

fn unrun(words: &str) -> Ended {
    Ended::Failed(command::Failure::of_words(words.to_owned()))
}

/// What a sign-in is run with.
pub(crate) struct Means {
    pub(crate) resolver: Box<dyn SecretResolver>,
    pub(crate) opener: Arc<dyn Opener>,
    /// The longest the whole of it may take.
    pub(crate) limit: Duration,
    /// Whether the configuration, read again, still has this very server.
    pub(crate) still: Box<dyn Fn(&ResolvedMcpServer) -> bool + Send>,
}

/// Finds out where `server` signs people in, unless `attempt` is stopped or
/// time is up first.
pub(crate) async fn find(
    server: &ResolvedMcpServer,
    limit: Duration,
    attempt: &Attempt,
) -> Result<Found, Ended> {
    tokio::select! {
        biased;
        () = attempt.stopped() => Err(Ended::Cancelled),
        found = look_up(server) => found.map_err(|error| {
            Ended::Failed(command::Failure::of(server.name(), &error))
        }),
        () = tokio::time::sleep(limit) => Err(Ended::TimedOut),
    }
}

/// Signs in where `found` says until it is done, `attempt` is stopped, or time is up.
pub(crate) async fn attend(found: Found, means: Means, attempt: Arc<Attempt>) -> Ended {
    let limit = means.limit;
    let inside = Arc::clone(&attempt);
    let mut running = tokio::task::spawn_blocking(move || run(found, &means, &inside));
    let ended = tokio::select! {
        // The thread notices a stop too, and winds down by itself.
        () = attempt.stopped() => return Ended::Cancelled,
        ended = &mut running => ended,
        () = tokio::time::sleep(limit) => {
            if attempt.stop() {
                return Ended::TimedOut;
            }
            running.await
        }
    };
    ended.unwrap_or_else(|_| unrun("the sign-in did not finish"))
}

fn run(found: Found, means: &Means, attempt: &Attempt) -> Ended {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return unrun("the sign-in could not be started");
    };
    let context = LoginContext {
        resolver: &*means.resolver,
        opener: &*means.opener,
        wait: means.limit,
        attempt,
        still: &*means.still,
    };
    let ended = runtime.block_on(async {
        tokio::select! {
            biased;
            () = attempt.stopped() => Ended::Cancelled,
            done = command::sign_in(found, &context) => Ended::of(done),
        }
    });
    // A name lookup still under way is not waited for.
    runtime.shutdown_background();
    ended
}
