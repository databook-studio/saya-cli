//! Who pays for a run's model calls: the chat it belongs to, else the job.

use std::sync::PoisonError;

use super::{CodingApplication, NativeCodingJob};
use crate::spending::{PaidBy, Payer, SpendCall};

impl CodingApplication {
    /// States who pays for this application's runs, when it is not the session
    /// the surface opened them for: a headless session of one turn, or the chat
    /// a writing helper works for.
    pub(crate) fn set_paid_by(&self, by: PaidBy) {
        *self.paid_by.lock().unwrap_or_else(PoisonError::into_inner) = Some(by);
    }

    fn paid_by(&self) -> Option<PaidBy> {
        let stated = self.paid_by.lock().unwrap_or_else(PoisonError::into_inner);
        stated
            .clone()
            .or_else(|| self.session_parent().map(PaidBy::Chat))
    }
}

impl NativeCodingJob {
    /// Who pays for this run.
    pub(crate) fn paid_by(&self) -> PaidBy {
        let stated = self.application.paid_by();
        stated.unwrap_or_else(|| PaidBy::Job(self.job_id().as_str().to_owned()))
    }

    /// The payer of this run's calls of one kind.
    pub(crate) fn payer(&self, call: SpendCall) -> Payer {
        self.application
            .runtime
            .spending
            .payer(self.paid_by(), call)
    }

    /// What the root's own calls are.
    pub(super) fn root_call(&self) -> SpendCall {
        let helper = self
            .application
            .helper_type
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        match self.paid_by() {
            _ if helper => SpendCall::Worker,
            PaidBy::Chat(_) => SpendCall::Main,
            _ => SpendCall::Job,
        }
    }
}
