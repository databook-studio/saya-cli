//! One endpoint of a chain, and whether the run may use it.

use std::sync::Arc;

use crate::{ChatProvider, RouteChange, RouteReason};

/// Says whether a run may use an endpoint now: the host's rule, asked before
/// every move to it and every request it would serve.
pub trait RouteGate: Send + Sync {
    fn open(&self) -> bool;
    /// The endpoint was passed over because it is closed.
    fn refused(&self);
}

/// One endpoint a run can be served from: the provider built for it and the
/// names a route change reports.
pub struct RouteMember {
    label: Option<String>,
    provider_name: String,
    pub(super) model: String,
    pub(super) provider: Box<dyn ChatProvider>,
    gate: Option<Arc<dyn RouteGate>>,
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
            gate: None,
        }
    }

    /// Uses the endpoint only while `gate` is open, else as if it were not
    /// configured.
    #[must_use]
    pub fn gated(mut self, gate: Arc<dyn RouteGate>) -> Self {
        self.gate = Some(gate);
        self
    }

    pub(super) fn open(&self) -> bool {
        self.gate.as_ref().is_none_or(|gate| gate.open())
    }

    /// The same, reporting an endpoint passed over.
    pub(super) fn admit(&self) -> bool {
        let open = self.open();
        if let (false, Some(gate)) = (open, &self.gate) {
            gate.refused();
        }
        open
    }

    pub(super) fn change(&self, reason: RouteReason) -> RouteChange {
        RouteChange {
            reason,
            label: self.label.clone(),
            provider: self.provider_name.clone(),
            model: self.model.clone(),
        }
    }
}
