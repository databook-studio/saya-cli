//! A remote MCP server over Streamable HTTP, behind the same blocking
//! [`Transport`] seam a stdio server has.
//!
//! The client composes servers from synchronous code and calls them from
//! `spawn_blocking`, so this transport owns a private worker thread with its own
//! single-threaded runtime, the way a stdio server owns its reader thread. A
//! caller hands the worker one request and waits for its answer under a
//! deadline; the worker does the HTTP ([`wire`]) and replies. That keeps the
//! transport usable from any context — inside a runtime or outside one —
//! without ever blocking a runtime's worker on a socket.
//!
//! Bounds, all explicit:
//!
//! - **One exchange at a time per server**, like stdio: the id of a reply is
//!   matched by equality, and a remote server is not given more concurrency
//!   than a local one.
//! - **Request** at most [`MAX_REMOTE_REQUEST_BYTES`]; **response** at most
//!   [`MAX_FRAME_BYTES`] per frame and [`MAX_REMOTE_RESPONSE_BYTES`] in total.
//! - **Time**: the call's timeout covers connect, headers, and the whole body;
//!   the caller's own wait is that plus a short grace, so a stuck worker cannot
//!   hold a turn.
//! - **Origin**: redirects stay on the configured origin, and credentials go
//!   nowhere else (see [`wire`]).
//!
//! Dropping the transport closes the worker's queue; the worker then ends the
//! session (best effort, bounded) and exits. No process and no thread outlives
//! the client that composed it by more than that short request.

mod body;
mod client;
mod resume;
mod sse;
#[cfg(test)]
pub(crate) mod tests;
mod wire;

use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use reqwest::header::HeaderMap;
use saya_config::{RemoteMcpServer, ResolvedMcpServer, SecretResolver};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use url::Url;

use super::bounds::{
    MAX_FRAME_BYTES, MAX_REMOTE_REQUEST_BYTES, MAX_REMOTE_RESPONSE_BYTES, REMOTE_PROTOCOL_VERSION,
};
use super::transport::Transport;
use crate::mcp::oauth::{SignInFlag, TokenProvider};
use wire::Wire;

/// The caller's wait beyond the call's own timeout: the worker enforces the
/// timeout itself, so this only covers the worker failing to answer at all.
const GRACE: Duration = Duration::from_secs(3);

enum Job {
    Post {
        frame: Vec<u8>,
        id: Option<u64>,
        timeout: Duration,
        reply: SyncSender<Result<Option<Vec<u8>>, String>>,
    },
    Version(String),
}

pub(crate) struct RemoteTransport {
    jobs: UnboundedSender<Job>,
    /// One request-and-reply at a time.
    serial: Mutex<()>,
    provider: Option<std::sync::Arc<TokenProvider>>,
}

impl RemoteTransport {
    /// Resolves nothing new — `headers` are already values — and starts the
    /// worker, or says why the server cannot be reached.
    pub(crate) fn connect(
        server: &ResolvedMcpServer,
        remote: &RemoteMcpServer,
        headers: Vec<(String, String)>,
        resolver: &dyn SecretResolver,
        sign_in: &SignInFlag,
    ) -> Result<Self, String> {
        let url = Url::parse(remote.url()).map_err(|_| "the url is not valid".to_owned())?;
        let mut map = HeaderMap::new();
        for (name, value) in &headers {
            let (name, value) = wire::header(name, value)?;
            map.insert(name, value);
        }
        let provider = if remote.oauth() {
            let secret = crate::mcp::oauth::resolve_client_secret(server.name(), remote, resolver)
                .map_err(|error| error.to_string())?;
            Some(std::sync::Arc::new(
                TokenProvider::open(
                    server.name(),
                    remote.url(),
                    resolver.key_store(),
                    secret,
                    sign_in,
                )
                .map_err(|error| error.to_string())?,
            ))
        } else {
            None
        };
        let (jobs, queue) = unbounded_channel();
        let (ready_tx, ready_rx) = sync_channel(1);
        let name = server.name().to_owned();
        let worker_provider = provider.clone();
        let flag = sign_in.clone();
        std::thread::Builder::new()
            .name(format!("saya-mcp-http-{name}"))
            .spawn(move || run_worker(&name, url, map, (worker_provider, flag), queue, &ready_tx))
            .map_err(|_| "the transport's worker thread could not start".to_owned())?;
        match ready_rx.recv_timeout(GRACE) {
            Ok(Ok(())) => Ok(Self {
                jobs,
                serial: Mutex::new(()),
                provider,
            }),
            Ok(Err(reason)) => Err(reason),
            Err(_) => Err("the transport's worker did not start".to_owned()),
        }
    }

    fn call(
        &self,
        frame: &[u8],
        id: Option<u64>,
        timeout: Duration,
    ) -> Result<Option<Vec<u8>>, String> {
        if frame.len() > MAX_REMOTE_REQUEST_BYTES {
            return Err(format!(
                "the request is longer than {MAX_REMOTE_REQUEST_BYTES} bytes"
            ));
        }
        let _one_at_a_time = self
            .serial
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (reply, answer) = sync_channel(1);
        self.jobs
            .send(Job::Post {
                frame: frame.to_vec(),
                id,
                timeout,
                reply,
            })
            .map_err(|_| "the connection to the server has stopped".to_owned())?;
        match answer.recv_timeout(timeout + GRACE) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(format!(
                "the server did not answer within {} ms",
                timeout.as_millis()
            )),
            Err(RecvTimeoutError::Disconnected) => {
                Err("the connection to the server has stopped".to_owned())
            }
        }
    }
}

impl Transport for RemoteTransport {
    fn exchange(&self, frame: &[u8], id: u64, timeout: Duration) -> Result<Vec<u8>, String> {
        self.call(frame, Some(id), timeout)?
            .ok_or_else(|| "the server sent no reply".to_owned())
    }

    fn notify(&self, frame: &[u8], timeout: Duration) -> Result<(), String> {
        self.call(frame, None, timeout).map(|_| ())
    }

    fn live_secrets(&self) -> Vec<String> {
        self.provider
            .iter()
            .flat_map(|provider| {
                std::iter::once(provider.current())
                    .chain(provider.client_secret().map(str::to_owned))
            })
            .collect()
    }

    fn protocol_version(&self) -> &'static str {
        REMOTE_PROTOCOL_VERSION
    }

    fn negotiated(&self, version: &str) {
        let _ = self.jobs.send(Job::Version(version.to_owned()));
    }
}

fn run_worker(
    name: &str,
    url: Url,
    headers: HeaderMap,
    (provider, flag): (Option<std::sync::Arc<TokenProvider>>, SignInFlag),
    mut queue: tokio::sync::mpsc::UnboundedReceiver<Job>,
    ready: &SyncSender<Result<(), String>>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            let _ = ready.send(Err("the transport's runtime could not start".to_owned()));
            return;
        }
    };
    runtime.block_on(async move {
        let mut wire = match Wire::new(name, url, headers, provider, flag) {
            Ok(wire) => wire,
            Err(reason) => {
                let _ = ready.send(Err(reason));
                return;
            }
        };
        let _ = ready.send(Ok(()));
        while let Some(job) = queue.recv().await {
            match job {
                Job::Version(version) => wire.set_version(&version),
                Job::Post {
                    frame,
                    id,
                    timeout,
                    reply,
                } => {
                    let _ = reply.send(wire.post(&frame, id, timeout).await);
                }
            }
        }
        wire.end_session().await;
    });
}

// The caps are named in the module docs; this keeps them referenced.
const _: (usize, usize) = (MAX_FRAME_BYTES, MAX_REMOTE_RESPONSE_BYTES);
