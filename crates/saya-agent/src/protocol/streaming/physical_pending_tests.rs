//! A caller that drops a send future mid-way (a stop or a deadline) must not
//! leave the owner's admission or settlement half done.

use super::{CancellationToken, PhysicalAttemptControl};
use crate::{
    EffectAdmission, EffectAdmissionError, EffectCallKind, EffectOwnerFailure, EffectPermit,
    EffectSettlement, PhysicalAttempt,
};
use async_trait::async_trait;
use std::num::NonZeroU64;
use std::sync::Mutex;

/// An owner whose durable calls each suspend once before they are recorded.
#[derive(Default)]
struct SlowOwner(Mutex<Vec<String>>);

impl SlowOwner {
    async fn record(&self, what: String) {
        tokio::task::yield_now().await;
        self.0.lock().unwrap().push(what);
    }
}

fn permit(id: u64) -> EffectPermit {
    EffectPermit::new(NonZeroU64::new(id).unwrap())
}

#[async_trait]
impl EffectAdmission for SlowOwner {
    async fn admit_model_request(&self) -> Result<EffectPermit, EffectAdmissionError> {
        Ok(permit(1))
    }
    async fn admit_tool_batch(
        &self,
        _effects: &[crate::ToolEffect],
    ) -> Result<Vec<EffectPermit>, EffectAdmissionError> {
        Ok(Vec::new())
    }
    async fn admit_physical_attempt(
        &self,
        _attempt: PhysicalAttempt,
    ) -> Result<EffectPermit, EffectAdmissionError> {
        self.record("admitted".into()).await;
        Ok(permit(2))
    }
    async fn settle(
        &self,
        _permit: EffectPermit,
        settlement: EffectSettlement,
    ) -> Result<(), EffectOwnerFailure> {
        let EffectSettlement::PhysicalAttempt { outcome, .. } = settlement else {
            panic!("only a physical attempt is settled here");
        };
        self.record(format!("settled {outcome:?}")).await;
        Ok(())
    }
}

/// Polls `call` once and drops it, as a cancellation branch does.
async fn abandon(call: impl std::future::Future) {
    tokio::select! {
        biased;
        _ = call => panic!("the call finished before it could be dropped"),
        () = std::future::ready(()) => {}
    }
}

#[tokio::test]
async fn an_admission_dropped_mid_way_is_finished_and_settled() {
    let owner = SlowOwner::default();
    let cancellation = CancellationToken::new();
    let mut control = PhysicalAttemptControl::new(
        &owner,
        &cancellation,
        permit(1),
        EffectCallKind::Answer,
        None,
    );
    abandon(control.admit_before_send()).await;
    control.settle_aborted_establishment().await.unwrap();
    assert_eq!(*owner.0.lock().unwrap(), ["admitted", "settled NotStarted"]);
}

#[tokio::test]
async fn a_settlement_dropped_mid_way_is_finished_once() {
    let owner = SlowOwner::default();
    let cancellation = CancellationToken::new();
    let mut control = PhysicalAttemptControl::new(
        &owner,
        &cancellation,
        permit(1),
        EffectCallKind::Answer,
        None,
    );
    control.admit_before_send().await.unwrap();
    control.dispatch_started().unwrap();
    abandon(control.settle_cancelled()).await;
    control.settle_aborted_establishment().await.unwrap();
    assert_eq!(*owner.0.lock().unwrap(), ["admitted", "settled Unknown"]);
}
