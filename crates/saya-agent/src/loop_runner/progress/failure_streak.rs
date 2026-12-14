//! The same call failing again and again: the signal, besides the progress
//! guards, that a run is stuck and a stronger endpoint may help.

/// Consecutive failures of one call before the streak is raised.
pub(super) const ESCALATE_AFTER_FAILURES: u32 = 3;

#[derive(Debug, Default)]
pub(super) struct FailureStreak {
    last: Option<String>,
    count: u32,
    raised: bool,
}

impl FailureStreak {
    /// One settled call: a failure of the same call extends the streak, any
    /// success or different call starts it over.
    pub(super) fn observe(&mut self, key: &str, succeeded: bool) {
        if succeeded {
            self.last = None;
            self.count = 0;
            return;
        }
        if self.last.as_deref() == Some(key) {
            self.count = self.count.saturating_add(1);
        } else {
            self.last = Some(key.to_owned());
            self.count = 1;
        }
        if self.count == ESCALATE_AFTER_FAILURES {
            self.raised = true;
        }
    }

    /// Whether the streak was raised since the last take.
    pub(super) fn take(&mut self) -> bool {
        std::mem::take(&mut self.raised)
    }
}
