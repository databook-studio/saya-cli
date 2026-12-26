//! One call from the moment it is sent until it is written down, however it
//! ends: answered, failed, cut, or dropped by whoever waited for it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::StreamExt;
use saya_agent::{ChatRequest, ProviderError, ProviderEvent, ProviderStream, TokenUsage};

use super::estimate::{Arrived, input_tokens};
use super::meter::Meter;

pub(super) struct Call {
    meter: Arc<Meter>,
    model: String,
    /// The input tokens the request is taken to have.
    input: u64,
    arrived: Arrived,
    /// Whether the request may have left.
    sent: Arc<AtomicBool>,
    open: bool,
}

impl Call {
    /// A call for `request`; `sent` turns true when it leaves.
    pub(super) fn new(meter: Arc<Meter>, request: &ChatRequest, sent: Arc<AtomicBool>) -> Self {
        Self {
            meter,
            model: request.model.clone(),
            input: input_tokens(request),
            arrived: Arrived::default(),
            sent,
            open: true,
        }
    }

    /// The whole answer came, with what the provider says it used.
    pub(super) async fn answered(mut self, usage: Option<TokenUsage>) {
        self.open = false;
        let usage = usage.or(self.arrived.reported());
        self.meter.record(&self.model, usage.as_ref()).await;
    }

    /// The answer ended before its end. `error` may know more of it.
    async fn cut(mut self, error: Option<&ProviderError>) {
        self.open = false;
        let mut told = 0;
        match error {
            Some(ProviderError::StreamItemLimit { usage: Some(usage) }) => {
                self.arrived.take_in(&ProviderEvent::Usage(**usage));
            }
            Some(ProviderError::StreamCut {
                estimated_tokens, ..
            }) => told = u64::from(*estimated_tokens),
            _ => {}
        }
        let usage = self.arrived.estimated(self.input, told);
        self.meter.record(&self.model, Some(&usage)).await;
    }

    /// Records a failure that may have been charged, and gives it back.
    pub(super) async fn failed(
        self,
        error: ProviderError,
        may_have_cost: impl Fn(&ProviderError) -> bool,
    ) -> ProviderError {
        // A stop that came before the request left cost nothing.
        let left = error != ProviderError::Cancelled || self.sent.load(Ordering::Acquire);
        match left && may_have_cost(&error) {
            true => self.cut(Some(&error)).await,
            false => self.never_sent(),
        }
        error
    }

    pub(super) fn never_sent(mut self) {
        self.open = false;
    }
}

impl Drop for Call {
    /// The caller stopped waiting.
    fn drop(&mut self) {
        if self.open && self.sent.load(Ordering::Acquire) {
            let usage = self.arrived.estimated(self.input, 0);
            Meter::record_dropped(&self.meter, &self.model, &usage);
        }
    }
}

/// `stream`, with `call` recorded before its last event is handed on: whoever
/// sends the next request finds this one counted.
pub(super) fn metered(stream: ProviderStream, call: Call) -> ProviderStream {
    call.sent.store(true, Ordering::Release);
    let state = (stream, Some(call));
    Box::pin(futures_util::stream::unfold(
        state,
        |(mut stream, mut call)| async move {
            let event = stream.next().await;
            match &event {
                Some(Ok(ProviderEvent::Done)) => {
                    if let Some(call) = call.take() {
                        call.answered(None).await;
                    }
                }
                Some(Ok(event)) => {
                    if let Some(call) = call.as_mut() {
                        call.arrived.take_in(event);
                    }
                }
                Some(Err(error)) => {
                    if let Some(call) = call.take() {
                        call.cut(Some(error)).await;
                    }
                }
                None => {
                    if let Some(call) = call.take() {
                        call.cut(None).await;
                    }
                }
            }
            event.map(|event| (event, (stream, call)))
        },
    ))
}
