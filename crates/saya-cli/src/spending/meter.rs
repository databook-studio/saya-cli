//! A provider whose requests are checked before they leave and recorded when
//! they end.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    EscalationTrigger, PhysicalAttemptControl, ProviderError, ProviderStream, ReasoningEffort,
    RouteChange, TokenUsage,
};
use saya_config::ResolvedAi;
use saya_store::{SpendingBasis, SpendingEntry};

use super::Payer;
use super::calendar::today;
use super::ledger::Ledger;
use super::meter_stream::{Call, metered};
use super::notice::SpendingNotice;
use super::policy::Route;
use super::price::{Endpoint, priced};

/// The most characters of a model's name the record keeps.
const MODEL_CHARS: usize = 200;

/// What one provider's calls are counted with.
pub(super) struct Meter {
    payer: Payer,
    endpoint: Endpoint,
    route: Route,
}

impl Meter {
    fn ledger(&self) -> Option<&Arc<Ledger>> {
        self.payer.spending.0.as_ref().map(|inner| &inner.ledger)
    }

    /// Whether a request to `model` may start.
    async fn check(&self, model: &str) -> Result<(), ProviderError> {
        // What costs nothing uses up no limit.
        if self.endpoint.is_free(model) {
            return Ok(());
        }
        match self.payer.stop().await {
            Some(stop) => Err(ProviderError::SpendingLimit(Box::new(stop))),
            None => Ok(()),
        }
    }

    /// The row one finished call adds.
    pub(super) fn entry(&self, model: &str, usage: Option<&TokenUsage>) -> SpendingEntry {
        let policy = (self.payer.spending.0.as_ref())
            .map(|inner| inner.policy.current())
            .unwrap_or_default();
        let on_ai_route = policy.is_ai_route(&self.route);
        let priced = priced(usage, model, &self.endpoint, (&policy.prices, on_ai_route));
        SpendingEntry {
            day: today(),
            chat: self.payer.by.id().to_owned(),
            call: self.payer.call.as_str(),
            provider: self.endpoint.provider.clone(),
            model: saya_types::redact(model)
                .chars()
                .take(MODEL_CHARS)
                .collect(),
            basis: priced.basis,
            input_tokens: priced.input_tokens,
            output_tokens: priced.output_tokens,
            micros: priced.micros,
        }
    }

    pub(super) async fn record(&self, model: &str, usage: Option<&TokenUsage>) {
        let Some(ledger) = self.ledger() else { return };
        let entry = self.entry(model, usage);
        let unknown = unknown(&entry);
        let answer = ledger.add(entry).await;
        self.payer.say(&answer, unknown);
    }

    /// The same for a call whose caller is gone, and what there is to say of it.
    pub(super) fn record_dropped(meter: &Arc<Self>, model: &str, usage: &TokenUsage) {
        let Some(ledger) = meter.ledger() else { return };
        let entry = meter.entry(model, Some(usage));
        let unknown = unknown(&entry);
        let payer = meter.payer.clone();
        ledger.add_detached(entry, move |answer| payer.say(&answer, unknown));
    }
}

/// That no limit can count `entry`, when none can.
fn unknown(entry: &SpendingEntry) -> Option<SpendingNotice> {
    (entry.basis == SpendingBasis::Unknown).then(|| SpendingNotice::Unpriced {
        provider: entry.provider.clone(),
        model: entry.model.clone(),
        reported: entry.input_tokens > 0 || entry.output_tokens > 0,
    })
}

pub(super) struct Metered {
    inner: Box<dyn ChatProvider>,
    meter: Arc<Meter>,
}

impl Metered {
    pub(super) fn new(inner: Box<dyn ChatProvider>, payer: Payer, ai: &ResolvedAi) -> Self {
        Self {
            inner,
            meter: Arc::new(Meter {
                payer,
                endpoint: Endpoint::of(ai),
                route: Route::of(ai),
            }),
        }
    }

    /// The call a checked request opens: recorded however it ends, once it was
    /// `sent`.
    fn open(&self, request: &ChatRequest, sent: Arc<AtomicBool>) -> Call {
        Call::new(Arc::clone(&self.meter), request, sent)
    }
}

/// Whether a failed call may have been charged. A refusal, a request that
/// never left and an endpoint that was not reached were not.
fn may_have_cost(error: &ProviderError) -> bool {
    !matches!(
        error,
        ProviderError::Configuration(_) | ProviderError::SpendingLimit(_)
    ) && error.failure_kind().is_none()
}

#[async_trait]
impl ChatProvider for Metered {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn carries_user_images(&self) -> bool {
        self.inner.carries_user_images()
    }
    fn retry_delays(&self) -> Vec<Duration> {
        self.inner.retry_delays()
    }
    fn request_timeout(&self) -> Duration {
        self.inner.request_timeout()
    }
    fn stall_timeout(&self) -> Duration {
        self.inner.stall_timeout()
    }
    fn max_output_tokens(&self) -> Option<u32> {
        self.inner.max_output_tokens()
    }
    fn configured_reasoning_effort(&self) -> Option<ReasoningEffort> {
        self.inner.configured_reasoning_effort()
    }
    fn begin_run(&self) -> Option<RouteChange> {
        self.inner.begin_run()
    }
    fn has_route_left(&self) -> bool {
        self.inner.has_route_left()
    }
    fn advance_route(&self, error: &ProviderError) -> Option<RouteChange> {
        self.inner.advance_route(error)
    }
    async fn escalate(&self, trigger: EscalationTrigger) -> Option<RouteChange> {
        self.inner.escalate(trigger).await
    }

    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.meter.check(&request.model).await?;
        let call = self.open(&request, Arc::new(AtomicBool::new(true)));
        match self.inner.complete(request).await {
            Ok(response) => {
                call.answered(response.usage).await;
                Ok(response)
            }
            Err(error) => Err(call.failed(error, may_have_cost).await),
        }
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        self.meter.check(&request.model).await?;
        if cancellation.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let call = self.open(&request, Arc::new(AtomicBool::new(true)));
        match self.inner.stream(request, cancellation).await {
            Ok(stream) => Ok(metered(stream, call)),
            Err(error) => Err(call.failed(error, may_have_cost).await),
        }
    }

    async fn stream_with_physical_attempts(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: &mut PhysicalAttemptControl<'_>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        self.meter.check(&request.model).await?;
        if cancellation.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }
        let call = self.open(&request, attempts.dispatch_flag());
        let sent = self
            .inner
            .stream_with_physical_attempts(request, cancellation, attempts);
        match sent.await {
            Ok(stream) => Ok(metered(stream, call)),
            Err(ControlledProviderError::Provider(error)) => {
                Err(call.failed(error, may_have_cost).await.into())
            }
            // The owner refused the send, so there was none.
            Err(error) => {
                call.never_sent();
                Err(error)
            }
        }
    }
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stopped_tests.rs"]
mod stopped_tests;
