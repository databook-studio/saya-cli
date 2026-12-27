//! One sign-in as whoever may end it holds it.
//!
//! Keeping the tokens is a single step that a stop either comes before or
//! after: a sign-in that was stopped stores nothing, whatever is still on its
//! way, and one that has begun to store is no longer stopped.

use std::sync::{Mutex, MutexGuard};

use tokio::sync::watch;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    Keeping,
    Stopped,
}

pub(crate) struct Attempt {
    phase: Mutex<Phase>,
    /// The address the browser was sent to. It carries the `state`, so it is
    /// given only to whoever asks for it, and never logged.
    address: Mutex<Option<String>>,
    told: watch::Sender<bool>,
}

impl Default for Attempt {
    fn default() -> Self {
        Self {
            phase: Mutex::new(Phase::Running),
            address: Mutex::default(),
            told: watch::Sender::new(false),
        }
    }
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Attempt {
    /// Ends the sign-in. `false` where it is already storing its tokens.
    pub(crate) fn stop(&self) -> bool {
        {
            let mut phase = held(&self.phase);
            if *phase == Phase::Keeping {
                return false;
            }
            *phase = Phase::Stopped;
        }
        *held(&self.address) = None;
        self.told.send_replace(true);
        true
    }

    /// Notes the address the browser is about to be sent to. `false` where the
    /// sign-in was stopped, and no browser may open.
    pub(super) fn opens(&self, address: &str) -> bool {
        let phase = held(&self.phase);
        if *phase != Phase::Running {
            return false;
        }
        *held(&self.address) = Some(address.to_owned());
        true
    }

    /// Takes the step to storing. `false` where the sign-in was stopped, and
    /// nothing may be stored.
    pub(super) fn keeps(&self) -> bool {
        let mut phase = held(&self.phase);
        if *phase != Phase::Running {
            return false;
        }
        *phase = Phase::Keeping;
        *held(&self.address) = None;
        true
    }

    /// The address the sign-in waits on, once a browser was sent there.
    pub(crate) fn address(&self) -> Option<String> {
        held(&self.address).clone()
    }

    /// Returns once [`Attempt::stop`] has ended it.
    pub(super) async fn stopped(&self) {
        // The sender lives as long as `self`, so this only returns when told.
        let _ = self.told.subscribe().wait_for(|told| *told).await;
    }
}
