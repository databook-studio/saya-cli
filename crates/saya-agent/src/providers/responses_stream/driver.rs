use super::State;
use crate::{CancellationToken, ProviderError, ProviderEvent};
use futures_util::StreamExt;
use std::time::{Duration, Instant};

pub(super) struct Run<S> {
    pub(super) body: S,
    pub(super) state: State,
    pub(super) cancellation: CancellationToken,
    pub(super) idle: Duration,
    pub(super) started: Instant,
    pub(super) request_timeout: Duration,
}

/// One step of the stream: the next queued event, else the next network chunk
/// under the idle, stall and total-deadline clocks.
pub(super) async fn next<S>(
    mut run: Run<S>,
) -> Option<(Result<ProviderEvent, ProviderError>, Run<S>)>
where
    S: futures_util::Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Unpin,
{
    loop {
        if run.cancellation.is_cancelled() {
            run.state.done = true;
            return Some((Err(ProviderError::Cancelled), run));
        }
        if let Some(event) = run.state.pending.pop_front() {
            return Some((Ok(event), run));
        }
        if let Some(error) = run.state.deferred.take() {
            return Some((Err(error), run));
        }
        if run.state.done {
            return None;
        }
        let stall_at = tokio::time::Instant::from_std(run.state.progress.deadline(run.started));
        let deadline = tokio::time::Instant::from_std(run.started + run.request_timeout);
        let item = tokio::select! {
            _ = run.cancellation.cancelled() => return Some((Err(ProviderError::Cancelled), run)),
            _ = tokio::time::sleep_until(deadline) => {
                run.state.done = true;
                let cut = crate::providers::framing::request_cut(
                    run.request_timeout,
                    run.state.visible_bytes(),
                );
                return Some((Err(cut), run));
            }
            _ = tokio::time::sleep_until(stall_at) => {
                run.state.done = true;
                return Some((Err(ProviderError::StreamStalled), run));
            }
            item = tokio::time::timeout(run.idle, run.body.next()) => match item {
                Ok(item) => item,
                Err(_) => {
                    run.state.done = true;
                    return Some((
                        Err(ProviderError::Request("provider stream stalled".into())),
                        run,
                    ));
                }
            }
        };
        let error = match item {
            None => Some(ProviderError::StreamEnded),
            Some(Err(_)) => Some(ProviderError::Request("network request failed".into())),
            Some(Ok(chunk)) => run.state.push(&chunk).err(),
        };
        if let Some(error) = error {
            run.state.done = true;
            // Events queued earlier in this read are delivered first.
            if run.state.pending.is_empty() {
                return Some((Err(error), run));
            }
            run.state.deferred = Some(error);
        }
    }
}
