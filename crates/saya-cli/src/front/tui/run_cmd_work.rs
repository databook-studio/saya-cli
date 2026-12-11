//! The port's off-the-loop work: the clipboard, a direct command and the
//! folder trust each run on a blocking task and hand their answer back through
//! the front. The loop's thread is painting the surface and never waits on them.

use std::sync::Arc;

#[cfg(feature = "databases")]
use super::direct::Direct;
#[cfg(feature = "databases")]
use super::direct_run::perform as perform_direct;
use super::direct_trust;
use super::run_cmd_port::SessionPort;
use crate::interactive::tui::{TrustResolution, copy_to_native_clipboard, osc52_copy};

impl SessionPort {
    pub(super) fn copy_text(&self, text: String) {
        // Copying shells out to a clipboard tool and waits on it, so it runs off
        // the loop's thread the way a turn does: the surface keeps reading keys
        // while the clipboard works. The attempt is the crate's one: the OS
        // tool first, then the terminal's own OSC 52, which is what reaches a
        // local clipboard over SSH (today's rule, `interactive::tui`).
        tokio::task::spawn_blocking(move || {
            if copy_to_native_clipboard(&text) {
                return;
            }
            let _ = osc52_copy(&mut std::io::stdout(), &text);
        });
    }

    #[cfg(feature = "databases")]
    pub(super) fn run_direct(&self, command: Direct) {
        // A direct command is a query or a file write: it takes as long as it
        // takes, so it runs on a blocking task and hands its answer back through
        // the front — never on the loop's thread, which is painting the surface.
        // The record keeps the count and nothing of the result: it is database
        // or file content, which a saved session never holds.
        {
            let mut state = self.state();
            state.direct_commands = state.direct_commands.saturating_add(1);
        }
        let deps = Arc::clone(&self.direct);
        let front = Arc::clone(&self.front);
        tokio::task::spawn_blocking(move || {
            front.deliver(perform_direct(&deps, command));
        });
    }

    pub(super) fn trust_cwd(&self) {
        // A `y` binds the launch folder through today's store — the live
        // session runtime's `bind_trusted` — which recomposes the universe and
        // canonicalises a path, so it runs off the loop's thread too.
        let store = Arc::clone(&self.direct.trust);
        let front = Arc::clone(&self.front);
        tokio::task::spawn_blocking(move || {
            front.deliver(direct_trust::answer(
                store.as_ref(),
                TrustResolution::TrustCwd,
            ));
        });
    }
}
