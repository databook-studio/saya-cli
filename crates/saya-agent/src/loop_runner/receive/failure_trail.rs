//! The failed attempts of one receive, read together: whether the send cap
//! that ended it was really the endpoint's availability running out.

use super::super::attempt;

/// What the failed attempts of one receive were. The physical-send cap ends a
/// receive that kept failing; when every failure before it was the endpoint's
/// availability, the cap is the retries running out, and a provider with
/// somewhere else to go may move on. Any other mix ends as unsupported
/// coverage, exactly as before.
#[derive(Debug)]
pub(super) struct FailureTrail {
    only_availability: bool,
    failures: u8,
    last: Option<crate::ProviderError>,
}

impl FailureTrail {
    pub(super) fn new() -> Self {
        Self {
            only_availability: true,
            failures: 0,
            last: None,
        }
    }

    pub(super) fn observe(&mut self, error: &attempt::AttemptError) {
        self.failures = self.failures.saturating_add(1);
        if let attempt::AttemptError::Retryable { error, .. } = error {
            self.last = Some(error.clone());
        }
        self.only_availability &= matches!(
            error,
            attempt::AttemptError::Retryable { error, .. } if error.is_availability_failure()
        );
    }

    /// The availability failure that was being retried when the cap stopped a
    /// receive with nowhere else to go: what the person is told, in place of
    /// the cap. `None` for any other ending.
    pub(super) fn retried_until_cap(
        &self,
        error: &attempt::AttemptError,
    ) -> Option<crate::AgentError> {
        (matches!(error, attempt::AttemptError::AttemptLimit) && self.only_availability)
            .then(|| self.last.clone())
            .flatten()
            .map(crate::AgentError::Provider)
    }

    /// The error that ends the receive when `error` is the cap and the trail
    /// qualifies; `None` leaves the cap's own ending.
    pub(super) fn exhausted_by_cap(
        &self,
        error: &attempt::AttemptError,
        route_left: bool,
    ) -> Option<crate::AgentError> {
        (route_left
            && matches!(error, attempt::AttemptError::AttemptLimit)
            && self.failures > 0
            && self.only_availability)
            .then(|| {
                crate::AgentError::Provider(crate::ProviderError::Unavailable(
                    "the provider stayed unavailable until the attempt limit".into(),
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::FailureTrail;
    use crate::loop_runner::attempt::AttemptError;
    use crate::{ProviderError, ProviderRecoveryReason};

    fn failed(error: ProviderError) -> AttemptError {
        AttemptError::Retryable {
            error,
            reason: ProviderRecoveryReason::ProviderFailure,
        }
    }

    #[test]
    fn a_cap_after_only_availability_failures_is_exhausted_retries() {
        let mut trail = FailureTrail::new();
        for _ in 0..3 {
            trail.observe(&failed(ProviderError::Unavailable("429".into())));
        }
        trail.observe(&failed(ProviderError::StreamEnded));
        let ended = trail.exhausted_by_cap(&AttemptError::AttemptLimit, true);
        assert!(matches!(
            ended,
            Some(crate::AgentError::Provider(ProviderError::Unavailable(_)))
        ));
    }

    #[test]
    fn a_cap_with_any_other_failure_among_the_sends_ends_as_today() {
        let mut trail = FailureTrail::new();
        trail.observe(&failed(ProviderError::Unavailable("429".into())));
        trail.observe(&failed(ProviderError::Request("401".into())));
        trail.observe(&failed(ProviderError::Unavailable("429".into())));
        assert!(
            trail
                .exhausted_by_cap(&AttemptError::AttemptLimit, true)
                .is_none()
        );
    }

    #[test]
    fn without_a_route_left_the_cap_ends_exactly_as_before() {
        let mut trail = FailureTrail::new();
        trail.observe(&failed(ProviderError::Unavailable("429".into())));
        assert!(
            trail
                .exhausted_by_cap(&AttemptError::AttemptLimit, false)
                .is_none()
        );
    }

    #[test]
    fn a_cap_with_no_failure_before_it_and_other_errors_are_untouched() {
        let trail = FailureTrail::new();
        assert!(
            trail
                .exhausted_by_cap(&AttemptError::AttemptLimit, true)
                .is_none()
        );
        let mut trail = FailureTrail::new();
        trail.observe(&failed(ProviderError::Unavailable("429".into())));
        assert!(
            trail
                .exhausted_by_cap(&AttemptError::UnsupportedPhysicalCoverage, true)
                .is_none()
        );
    }
}
