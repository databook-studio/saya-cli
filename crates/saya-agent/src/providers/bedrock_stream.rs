//! Drives a ConverseStream response body into provider events under the same
//! three bounds the other streaming providers keep: the gap between chunks,
//! the gap between content deltas, and the total request deadline.

use super::{bedrock_events::State, framing};
use crate::{CancellationToken, ProviderError, ProviderEvent, ProviderStream};
use futures_util::{Stream, StreamExt, stream};
use reqwest::Response;
use std::time::{Duration, Instant};

struct Driver<S> {
    body: S,
    state: State,
    cancellation: CancellationToken,
    idle: Duration,
    started: Instant,
    request_timeout: Duration,
    /// An error held back until the events queued before it are delivered
    /// (usage ahead of a truncation error).
    deferred: Option<ProviderError>,
    finished: bool,
}

pub(super) fn parse(
    response: Response,
    cancellation: CancellationToken,
    idle: Duration,
    request_timeout: Duration,
    stall: Duration,
) -> ProviderStream {
    Box::pin(stream::unfold(
        Driver {
            body: response.bytes_stream(),
            state: State::new(stall),
            cancellation,
            idle,
            started: Instant::now(),
            request_timeout,
            deferred: None,
            finished: false,
        },
        next,
    ))
}

type Item = Result<ProviderEvent, ProviderError>;

async fn next<S>(mut driver: Driver<S>) -> Option<(Item, Driver<S>)>
where
    S: Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Unpin,
{
    loop {
        if driver.cancellation.is_cancelled() {
            return Some(fail(driver, ProviderError::Cancelled));
        }
        if let Some(event) = driver.state.pending.pop_front() {
            return Some((Ok(event), driver));
        }
        if let Some(error) = driver.deferred.take() {
            return Some(fail(driver, error));
        }
        if driver.state.done || driver.finished {
            return None;
        }
        let deadline = driver.started + driver.request_timeout;
        let stall = driver.state.progress.deadline(driver.started);
        let chunk = tokio::select! {
            _ = driver.cancellation.cancelled() => {
                return Some(fail(driver, ProviderError::Cancelled));
            }
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => {
                let cut = framing::request_cut(driver.request_timeout, driver.state.visible_bytes());
                return Some(fail(driver, cut));
            }
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(stall)) => {
                return Some(fail(driver, ProviderError::StreamStalled));
            }
            chunk = tokio::time::timeout(driver.idle, driver.body.next()) => match chunk {
                Ok(chunk) => chunk,
                Err(_) => {
                    let error = ProviderError::Request("provider stream stalled".into());
                    return Some(fail(driver, error));
                }
            }
        };
        let result = match chunk {
            Some(Ok(bytes)) => driver.state.push(&bytes),
            // After the stop frame a lost connection costs only the usage.
            Some(Err(_)) | None if driver.state.is_stopped() => driver.state.end(),
            Some(Err(_)) => Err(ProviderError::Request("network request failed".into())),
            None => driver.state.end(),
        };
        if let Err(error) = result {
            if driver.state.pending.is_empty() {
                return Some(fail(driver, error));
            }
            driver.deferred = Some(error);
        }
    }
}

fn fail<S>(mut driver: Driver<S>, error: ProviderError) -> (Item, Driver<S>) {
    driver.finished = true;
    (Err(error), driver)
}
