//! The owner's durable admission and settlement calls run inside send futures
//! that a stop or a deadline may drop. Each call in flight is kept here, so
//! whoever settles the dropped send finishes it first: a drop after the owner
//! committed would otherwise leave its record and its own state apart.

use super::{ControlledProviderError, PhysicalAttemptControl};
use crate::{
    CancellationReason, EffectAdmissionError, EffectOwnerFailure, EffectPermit, PhysicalAttempt,
};
use std::{future::Future, pin::Pin};

pub(super) enum Step {
    Admitted(PhysicalAttempt, Result<EffectPermit, EffectAdmissionError>),
    Settled {
        usage_complete: bool,
        result: Result<(), EffectOwnerFailure>,
    },
}

pub(super) type Pending<'a> = Pin<Box<dyn Future<Output = Step> + Send + 'a>>;

impl<'a> PhysicalAttemptControl<'a> {
    pub(super) async fn run(
        &mut self,
        call: impl Future<Output = Step> + Send + 'a,
    ) -> Result<(), ControlledProviderError> {
        self.pending = Some(Box::pin(call));
        self.finish_pending().await
    }

    /// Completes the owner call in flight, if any, and applies its result.
    pub(super) async fn finish_pending(&mut self) -> Result<(), ControlledProviderError> {
        let Some(pending) = self.pending.as_mut() else {
            return Ok(());
        };
        let step = pending.as_mut().await;
        self.pending = None;
        match step {
            Step::Admitted(attempt, Ok(permit)) => {
                self.active = Some((attempt, permit, false));
                Ok(())
            }
            Step::Admitted(_, Err(EffectAdmissionError::Denied)) => {
                Err(ControlledProviderError::AdmissionDenied)
            }
            Step::Admitted(_, Err(EffectAdmissionError::OwnerFailure(error))) => {
                Err(self.owner_failed(error))
            }
            Step::Admitted(_, Err(EffectAdmissionError::UnsupportedPhysicalCoverage)) => {
                Err(ControlledProviderError::UnsupportedCoverage)
            }
            Step::Settled {
                usage_complete,
                result,
            } => {
                result.map_err(|error| self.owner_failed(error))?;
                self.usage_complete &= usage_complete;
                Ok(())
            }
        }
    }

    fn owner_failed(&self, error: EffectOwnerFailure) -> ControlledProviderError {
        self.cancellation
            .cancel_with_reason(CancellationReason::OwnerFailure);
        ControlledProviderError::OwnerFailure(error)
    }
}
