//! Stopping a server from outside the thread that is talking to it: its whole
//! process group at once, and no further request after that.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::transport::Transport;

const SWEEPS: usize = 40;
/// The kills after the first one of a [`Stop::fire`].
const AGAIN: usize = 3;

/// What a stopped server's start answers.
pub(super) const STOPPED: &str = "it was stopped while it started";

#[derive(Default)]
struct State {
    stopped: bool,
    group: Option<u32>,
}

/// A handle on one started server, a test's or a session's.
#[derive(Default)]
pub(crate) struct Stop {
    state: Mutex<State>,
    told: tokio::sync::Notify,
    session: bool,
}

fn kill(group: Option<u32>) {
    if let Some(group) = group {
        let _ = saya_harness::proc::kill_process_group(group);
    }
}

impl Stop {
    /// For a server that a session goes on using once it has started.
    pub(super) fn for_session() -> Self {
        Self {
            session: true,
            ..Self::default()
        }
    }

    pub(super) fn is_test(&self) -> bool {
        !self.session
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A started process is this stop's to end, at once if it has fired.
    pub(super) fn adopt(&self, group: u32) {
        let mut state = self.state();
        state.group = Some(group);
        if state.stopped {
            kill(state.group);
        }
    }

    /// Ends the group, once, and gives it to the caller to [`sweep`] after it
    /// has reaped the leader. The caller has not reaped it yet.
    pub(super) fn end(&self) -> Option<u32> {
        let group = self.state().group.take();
        kill(group);
        group
    }

    /// Ends what was started and refuses anything further. More than once: a
    /// member being forked as the first kill lands is missed by it, and this
    /// program may end before whoever waits for the server sweeps up.
    pub(crate) fn fire(&self) {
        {
            let mut state = self.state();
            state.stopped = true;
            kill(state.group);
            for _ in 0..if state.group.is_some() { AGAIN } else { 0 } {
                std::thread::sleep(Duration::from_millis(1));
                kill(state.group);
            }
        }
        self.told.notify_one();
    }

    pub(super) fn stopped(&self) -> bool {
        self.state().stopped
    }

    /// Returns once [`Stop::fire`] has been called.
    pub(crate) async fn fired(&self) {
        while !self.stopped() {
            self.told.notified().await;
        }
    }
}

/// Kills what the first kill missed: a member being forked as it landed. The
/// group's number stays taken while it has members.
pub(super) fn sweep(group: u32) {
    for _ in 0..SWEEPS {
        if !saya_harness::proc::sweep_process_group(group) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Watched {
    inner: Box<dyn Transport>,
    stop: Arc<Stop>,
}

/// `inner`, refusing requests once `stop` has fired.
pub(super) fn watched(inner: Box<dyn Transport>, stop: &Arc<Stop>) -> Box<dyn Transport> {
    Box::new(Watched {
        inner,
        stop: Arc::clone(stop),
    })
}

impl Transport for Watched {
    fn exchange(&self, frame: &[u8], id: u64, timeout: Duration) -> Result<Vec<u8>, String> {
        if self.stop.stopped() {
            return Err(STOPPED.to_owned());
        }
        self.inner.exchange(frame, id, timeout)
    }

    fn notify(&self, frame: &[u8], timeout: Duration) -> Result<(), String> {
        self.inner.notify(frame, timeout)
    }

    fn diagnostics(&self) -> String {
        self.inner.diagnostics()
    }

    fn live_secrets(&self) -> Vec<String> {
        self.inner.live_secrets()
    }

    fn protocol_version(&self) -> &'static str {
        self.inner.protocol_version()
    }

    fn negotiated(&self, version: &str) {
        self.inner.negotiated(version);
    }
}
