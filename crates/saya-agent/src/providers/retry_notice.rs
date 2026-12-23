//! A wait inside the transport, told to whoever is listening. The transport
//! holds no event sink, so the loop listens around the send it awaits.

use std::future::Future;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::{AgentEvent, ProviderWaitCause};

tokio::task_local! {
    static LISTENER: UnboundedSender<AgentEvent>;
}

/// `future`, with the waits its transport announces arriving on the receiver.
pub(crate) fn listening<F: Future>(
    future: F,
) -> (
    impl Future<Output = F::Output>,
    UnboundedReceiver<AgentEvent>,
) {
    let (sender, receiver) = unbounded_channel();
    (LISTENER.scope(sender, future), receiver)
}

/// Says that retry `attempt` of `limit` starts after `delay`. With nobody
/// listening, nothing is said.
pub(crate) fn waiting(cause: ProviderWaitCause, delay: Duration, attempt: usize, limit: usize) {
    // A listener that has gone is not an error: nobody is waiting to be told.
    LISTENER
        .try_with(|listener| {
            let event = AgentEvent::provider_waiting(cause, delay, attempt, limit);
            let _ = listener.send(event);
        })
        .ok();
}
