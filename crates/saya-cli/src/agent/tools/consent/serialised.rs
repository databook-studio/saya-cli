//! One job's asks, one at a time.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{CancellationToken, SessionGrants};
use serde_json::Value;

use super::{Answer, Operator};
use crate::chat::Checkout;

/// Serialises asks so one is pending at a time, whatever the caller:
/// several helpers of one job may ask at once, and the operator answers them
/// one at a time, in the order the gate admits them. A waiting ask still
/// honours cancellation — a cancelled job never holds the gate and never
/// reaches the operator.
pub(crate) struct SerialisedOperator {
    inner: Arc<dyn Operator>,
    gate: tokio::sync::Mutex<()>,
    cancellation: CancellationToken,
}

impl SerialisedOperator {
    pub(crate) fn new(inner: Arc<dyn Operator>, cancellation: CancellationToken) -> Self {
        Self {
            inner,
            gate: tokio::sync::Mutex::new(()),
            cancellation,
        }
    }
}

#[async_trait]
impl Operator for SerialisedOperator {
    async fn ask(&self, subject: &str, arguments: &Value) -> bool {
        let guard = tokio::select! {
            _ = self.cancellation.cancelled() => return false,
            guard = self.gate.lock() => guard,
        };
        let answer = self.inner.ask(subject, arguments).await;
        drop(guard);
        answer
    }

    /// Serialised like every other ask: two writes of one job never hold two
    /// pending prompts, and the answer's kind survives the gate. A cancelled
    /// job never holds it, and its write is refused.
    async fn answer(&self, subject: &str, arguments: &Value) -> Answer {
        let guard = tokio::select! {
            _ = self.cancellation.cancelled() => return Answer::Deny,
            guard = self.gate.lock() => guard,
        };
        let answer = self.inner.answer(subject, arguments).await;
        drop(guard);
        answer
    }

    /// The same gate, with the checkout the call happens in passed through.
    async fn ask_at(&self, subject: &str, arguments: &Value, checkout: Option<&Checkout>) -> bool {
        let guard = tokio::select! {
            _ = self.cancellation.cancelled() => return false,
            guard = self.gate.lock() => guard,
        };
        let answer = self.inner.ask_at(subject, arguments, checkout).await;
        drop(guard);
        answer
    }

    async fn answer_at(
        &self,
        subject: &str,
        arguments: &Value,
        checkout: Option<&Checkout>,
    ) -> Answer {
        let guard = tokio::select! {
            _ = self.cancellation.cancelled() => return Answer::Deny,
            guard = self.gate.lock() => guard,
        };
        let answer = self.inner.answer_at(subject, arguments, checkout).await;
        drop(guard);
        answer
    }

    async fn ask_because(
        &self,
        subject: &str,
        arguments: &Value,
        checkout: Option<&Checkout>,
        why: &'static str,
    ) -> bool {
        let guard = tokio::select! {
            _ = self.cancellation.cancelled() => return false,
            guard = self.gate.lock() => guard,
        };
        let answer = self
            .inner
            .ask_because(subject, arguments, checkout, why)
            .await;
        drop(guard);
        answer
    }

    fn attended(&self) -> bool {
        self.inner.attended()
    }

    /// The wrapped operator's store: one job serialises its asks, not its
    /// memory, so the grants a caller records are the ones every caller reads.
    fn grants(&self) -> Option<SessionGrants> {
        self.inner.grants()
    }
}
