//! What a run does once it holds database data: an endpoint that may not
//! receive query data is left unused, and the turn says so.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, ProviderError, ProviderStream, ReasoningEffort, RouteGate,
};

use crate::chat::{ChatEvent, ChatFront};
use crate::data_replay::may_send;

/// Set for good once the run holds database data: its history replays such a
/// turn, or a turn has read some.
#[derive(Default)]
pub(crate) struct DataHold {
    held: AtomicBool,
    /// What this turn has already said.
    said: Mutex<Vec<String>>,
    tell: OnceLock<Box<dyn Fn(String) + Send + Sync>>,
}

impl DataHold {
    pub(crate) fn hold(&self) {
        self.held.store(true, Ordering::Release);
    }

    /// The front that shows the notes; with none they go to stderr.
    pub(crate) fn tell_front(&self, front: &Arc<dyn ChatFront>) {
        let front = Arc::clone(front);
        let _ = self.tell.set(Box::new(move |message| {
            front.emit(ChatEvent::Notice { message });
        }));
    }

    /// What this turn has said, for a surface that sends it on itself.
    pub(crate) fn said(&self) -> Vec<String> {
        (self.said.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A new turn says its own.
    pub(crate) fn new_turn(&self) {
        (self.said.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn note(&self, note: String) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        if said.contains(&note) {
            return;
        }
        said.push(note.clone());
        match self.tell.get() {
            Some(tell) => tell(note),
            None => eprintln!("{note}"),
        }
    }
}

/// The gate of one endpoint that may not receive query data.
pub(crate) struct Withheld {
    hold: Arc<DataHold>,
    role: &'static str,
    model: String,
}

impl Withheld {
    pub(crate) fn gate(hold: &Arc<DataHold>, role: &'static str, model: &str) -> Arc<Self> {
        Arc::new(Self {
            hold: Arc::clone(hold),
            role,
            model: model.to_owned(),
        })
    }
}

impl RouteGate for Withheld {
    fn open(&self) -> bool {
        may_send(self.hold.held.load(Ordering::Acquire), false)
    }

    fn refused(&self) {
        self.hold.note(format!(
            "the {} model {} was not used: data sharing is off and it is not local",
            self.role, self.model
        ));
    }
}

/// A side or helper model that may not receive query data, with the run's own
/// model taking its requests once the run holds some.
pub(crate) struct Guarded {
    pub(crate) preferred: Arc<dyn ChatProvider>,
    pub(crate) gate: Arc<Withheld>,
    pub(crate) own: Arc<dyn ChatProvider>,
    pub(crate) own_model: String,
}

impl Guarded {
    fn pick(&self) -> &Arc<dyn ChatProvider> {
        if self.gate.open() {
            &self.preferred
        } else {
            &self.own
        }
    }

    fn route(&self, mut request: ChatRequest) -> (&Arc<dyn ChatProvider>, ChatRequest) {
        if self.gate.open() {
            return (&self.preferred, request);
        }
        self.gate.refused();
        request.model.clone_from(&self.own_model);
        (&self.own, request)
    }
}

#[async_trait]
impl ChatProvider for Guarded {
    fn name(&self) -> &str {
        self.pick().name()
    }
    fn carries_user_images(&self) -> bool {
        self.pick().carries_user_images()
    }
    fn retry_delays(&self) -> Vec<Duration> {
        self.pick().retry_delays()
    }
    fn request_timeout(&self) -> Duration {
        self.pick().request_timeout()
    }
    fn stall_timeout(&self) -> Duration {
        self.pick().stall_timeout()
    }
    fn max_output_tokens(&self) -> Option<u32> {
        self.pick().max_output_tokens()
    }
    fn configured_reasoning_effort(&self) -> Option<ReasoningEffort> {
        self.pick().configured_reasoning_effort()
    }

    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        let (provider, request) = self.route(request);
        provider.complete(request).await
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        let (provider, request) = self.route(request);
        provider.stream(request, cancellation).await
    }

    async fn stream_with_physical_attempts(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: &mut PhysicalAttemptControl<'_>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let (provider, request) = self.route(request);
        provider
            .stream_with_physical_attempts(request, cancellation, attempts)
            .await
    }
}
