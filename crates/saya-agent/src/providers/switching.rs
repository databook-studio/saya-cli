//! A provider that serves a run from one endpoint and can move it to another:
//! to the next of an ordered fallback chain when the serving one stays
//! unavailable, or to a stronger one when the run is stuck.
//!
//! The loop decides *when* (after its own retries; on a stuck verdict) and
//! this decides *where*. A move lasts for the run: [`ChatProvider::begin_run`]
//! puts the chain back on its own endpoint, so the next turn starts there.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;

use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    EscalationTrigger, PhysicalAttemptControl, ProviderError, ProviderStream, ReasoningEffort,
    RouteChange, RouteReason,
};

/// One endpoint a run can be served from: the provider built for it and the
/// names a route change reports.
pub struct RouteMember {
    label: Option<String>,
    provider_name: String,
    model: String,
    provider: Box<dyn ChatProvider>,
}

impl RouteMember {
    pub fn new(
        label: Option<String>,
        provider_name: String,
        model: String,
        provider: Box<dyn ChatProvider>,
    ) -> Self {
        Self {
            label,
            provider_name,
            model,
            provider,
        }
    }

    fn change(&self, reason: RouteReason) -> RouteChange {
        RouteChange {
            reason,
            label: self.label.clone(),
            provider: self.provider_name.clone(),
            model: self.model.clone(),
        }
    }
}

/// Asks the person whether a stuck run may move to the stronger endpoint.
#[async_trait]
pub trait EscalationAsker: Send + Sync {
    /// `true` when the move is allowed. Anything unclear is a no.
    async fn allow(&self, target: &RouteChange, trigger: EscalationTrigger) -> bool;
}

/// Whether escalation asks first or just moves.
pub enum EscalationMode {
    Ask(Arc<dyn EscalationAsker>),
    Auto,
}

struct Escalation {
    member: RouteMember,
    mode: EscalationMode,
}

struct Review {
    member: RouteMember,
    /// Raised by the surface while a review turn runs.
    flag: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Active {
    Primary,
    Review,
    Fallback(usize),
    Escalated,
}

struct State {
    active: Active,
    /// Escalation was offered this run (allowed or not): once per run.
    escalation_offered: bool,
}

/// The chain: the endpoint a run starts on, its fallbacks in order, and the
/// optional escalation target.
pub struct SwitchingProvider {
    primary: RouteMember,
    fallbacks: Vec<RouteMember>,
    escalation: Option<Escalation>,
    review: Option<Review>,
    state: Mutex<State>,
}

impl SwitchingProvider {
    pub fn new(primary: RouteMember, fallbacks: Vec<RouteMember>) -> Self {
        Self {
            primary,
            fallbacks,
            escalation: None,
            review: None,
            state: Mutex::new(State {
                active: Active::Primary,
                escalation_offered: false,
            }),
        }
    }

    /// Adds the stronger endpoint a stuck run may move to.
    #[must_use]
    pub fn with_escalation(mut self, member: RouteMember, mode: EscalationMode) -> Self {
        self.escalation = Some(Escalation { member, mode });
        self
    }

    /// Adds the endpoint a review turn runs on, while `flag` is raised.
    #[must_use]
    pub fn with_review(mut self, member: RouteMember, flag: Arc<AtomicBool>) -> Self {
        self.review = Some(Review { member, flag });
        self
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn member(&self, active: Active) -> &RouteMember {
        match active {
            Active::Primary => &self.primary,
            Active::Review => {
                &self
                    .review
                    .as_ref()
                    .expect("the review route exists only with a review endpoint")
                    .member
            }
            Active::Fallback(index) => &self.fallbacks[index],
            Active::Escalated => {
                &self
                    .escalation
                    .as_ref()
                    .expect("the escalated route exists only with an escalation target")
                    .member
            }
        }
    }

    fn active(&self) -> (Active, &RouteMember) {
        let active = self.state().active;
        (active, self.member(active))
    }

    /// The request, on the model of the endpoint now serving it.
    fn routed(&self, mut request: ChatRequest) -> ChatRequest {
        let (active, member) = self.active();
        if active != Active::Primary {
            request.model.clone_from(&member.model);
        }
        request
    }
}

#[async_trait]
impl ChatProvider for SwitchingProvider {
    fn name(&self) -> &str {
        self.active().1.provider.name()
    }
    fn carries_user_images(&self) -> bool {
        self.active().1.provider.carries_user_images()
    }
    fn retry_delays(&self) -> Vec<Duration> {
        self.active().1.provider.retry_delays()
    }
    fn request_timeout(&self) -> Duration {
        self.active().1.provider.request_timeout()
    }
    fn stall_timeout(&self) -> Duration {
        self.active().1.provider.stall_timeout()
    }
    fn max_output_tokens(&self) -> Option<u32> {
        self.active().1.provider.max_output_tokens()
    }
    fn configured_reasoning_effort(&self) -> Option<ReasoningEffort> {
        self.active().1.provider.configured_reasoning_effort()
    }

    fn begin_run(&self) -> Option<RouteChange> {
        let mut state = self.state();
        state.escalation_offered = false;
        match self
            .review
            .as_ref()
            .filter(|r| r.flag.load(Ordering::Acquire))
        {
            Some(review) => {
                state.active = Active::Review;
                Some(review.member.change(RouteReason::Review))
            }
            None => {
                state.active = Active::Primary;
                None
            }
        }
    }

    fn has_route_left(&self) -> bool {
        let next = match self.state().active {
            Active::Primary | Active::Review => 0,
            Active::Fallback(index) => index + 1,
            Active::Escalated => return false,
        };
        next < self.fallbacks.len()
    }

    fn advance_route(&self, error: &ProviderError) -> Option<RouteChange> {
        if !error.is_availability_failure() {
            return None;
        }
        let mut state = self.state();
        let next = match state.active {
            Active::Primary | Active::Review => 0,
            Active::Fallback(index) => index + 1,
            // An escalated run is on the endpoint the user chose to trust.
            Active::Escalated => return None,
        };
        let member = self.fallbacks.get(next)?;
        state.active = Active::Fallback(next);
        Some(member.change(RouteReason::Fallback))
    }

    async fn escalate(&self, trigger: EscalationTrigger) -> Option<RouteChange> {
        let escalation = self.escalation.as_ref()?;
        {
            let mut state = self.state();
            if state.escalation_offered || state.active == Active::Escalated {
                return None;
            }
            state.escalation_offered = true;
        }
        let target = escalation.member.change(RouteReason::Escalate);
        if let EscalationMode::Ask(asker) = &escalation.mode
            && !asker.allow(&target, trigger).await
        {
            return None;
        }
        self.state().active = Active::Escalated;
        Some(target)
    }

    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        let request = self.routed(request);
        self.active().1.provider.complete(request).await
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        let request = self.routed(request);
        self.active().1.provider.stream(request, cancellation).await
    }

    async fn stream_with_physical_attempts(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: &mut PhysicalAttemptControl<'_>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let request = self.routed(request);
        self.active()
            .1
            .provider
            .stream_with_physical_attempts(request, cancellation, attempts)
            .await
    }
}
