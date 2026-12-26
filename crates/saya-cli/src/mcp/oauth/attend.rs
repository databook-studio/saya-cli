//! A sign-in run beside other work, for a surface that must go on answering:
//! the terminal's own [`login`](super::command::login), on a thread of its own
//! because the key store may block, and ended by a stop or a time limit.

use std::sync::Arc;
use std::time::Duration;

use saya_config::{ResolvedMcpServers, SecretResolver};

use super::attempt::Attempt;
use super::command;
use super::login::LoginContext;
use super::open::Opener;

/// How a sign-in ended. In every case but the first nothing was stored.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    SignedIn,
    Cancelled,
    TimedOut,
    Failed(command::Failure),
}

fn unrun(words: &str) -> Ended {
    Ended::Failed(command::Failure {
        words: words.to_owned(),
        needs_client: false,
    })
}

/// What a sign-in is run with.
pub(crate) struct Means {
    pub(crate) resolver: Box<dyn SecretResolver>,
    pub(crate) opener: Arc<dyn Opener>,
    /// The longest the whole of it may take.
    pub(crate) limit: Duration,
}

/// Signs in to `name` until it is done, `attempt` is stopped, or time is up.
pub(crate) async fn attend(
    servers: ResolvedMcpServers,
    name: String,
    means: Means,
    attempt: Arc<Attempt>,
) -> Ended {
    let limit = means.limit;
    let inside = Arc::clone(&attempt);
    let mut running = tokio::task::spawn_blocking(move || run(&servers, &name, &means, &inside));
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

fn run(servers: &ResolvedMcpServers, name: &str, means: &Means, attempt: &Attempt) -> Ended {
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
    };
    let mut unsaid = std::io::sink();
    let ended = runtime.block_on(async {
        tokio::select! {
            biased;
            () = attempt.stopped() => Ended::Cancelled,
            done = command::sign_in(servers, name, &context, &mut unsaid) => {
                match done {
                    Ok(()) => Ended::SignedIn,
                    Err(why) => Ended::Failed(why),
                }
            }
        }
    });
    // A name lookup still under way is not waited for.
    runtime.shutdown_background();
    ended
}
