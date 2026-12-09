//! The connection loop: stdin lines in, protocol frames out, one writer.
//!
//! Stdin is the protocol and nothing else reads it. Every outbound frame goes
//! through one bounded queue to one writer task, so frames never interleave and
//! a stalled peer cannot grow memory. Logs go to stderr and carry no content.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_store::SqliteStateStore;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::task::LocalSet;

use super::schema;
use super::wire::{
    self, INVALID_PARAMS, INVALID_REQUEST, Inbound, LineReader, METHOD_NOT_FOUND, Next,
    PARSE_ERROR, Rejected,
};
use crate::config::runtime::RuntimeConfig;

/// Frames waiting on the writer; bounded so a stalled stdout cannot grow memory.
const OUT_DEPTH: usize = 256;

/// What the server needs from its host: how a folder's configuration loads,
/// where state lives. Tests state their own; the binary states the real ones.
pub(crate) struct Settings {
    /// Loads the configuration for a session's folder.
    pub(crate) runtime: Arc<dyn Fn(&Path) -> Result<RuntimeConfig, String> + Send + Sync>,
    pub(crate) store: SqliteStateStore,
    /// Where jobs record, when not the configured root.
    pub(crate) state_root: Option<PathBuf>,
    /// The user's config home: commands and skills are read from here.
    pub(crate) config_home: PathBuf,
}

/// The frames the server writes.
#[derive(Clone)]
pub(super) struct Out(mpsc::Sender<String>);

impl Out {
    /// Queues one frame. A peer that went away is the loop's to notice (end of
    /// input), so a closed writer is not an error here.
    pub(super) async fn send(&self, frame: String) {
        let _ = self.0.send(frame).await;
    }
}

/// Serves the process's own stdio until end of input; the exit code.
pub(crate) fn serve_stdio(settings: Settings) -> i32 {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("saya acp: the runtime could not be built: {}", error.kind());
            return 1;
        }
    };
    runtime.block_on(serve(tokio::io::stdin(), tokio::io::stdout(), settings))
}

/// Serves one connection until end of input. Sessions are not `Send` (a run's
/// composition holds a writer across suspension points), so the connection runs
/// on a local set and its tasks stay on this thread.
pub(crate) async fn serve<R, W>(reader: R, writer: W, settings: Settings) -> i32
where
    R: AsyncRead + Unpin + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    LocalSet::new()
        .run_until(connection(reader, writer, settings))
        .await
}

async fn connection<R, W>(reader: R, writer: W, settings: Settings) -> i32
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (frames, queued) = mpsc::channel(OUT_DEPTH);
    let writer = tokio::spawn(write_frames(writer, queued));
    let server = Server {
        out: Out(frames),
        _settings: Arc::new(settings),
    };
    let mut lines = LineReader::new(reader);
    let code = loop {
        match lines.next().await {
            Ok(Next::Line(line)) => server.handle(&line).await,
            Ok(Next::Oversize) => {
                let frame = wire::error(&Value::Null, INVALID_REQUEST, "request too large");
                server.out.send(frame).await;
            }
            Ok(Next::Eof) => break 0,
            Err(error) => {
                eprintln!("saya acp: stdin read failed: {}", error.kind());
                break 1;
            }
        }
    };
    drop(server);
    let _ = writer.await;
    code
}

async fn write_frames<W: AsyncWrite + Unpin>(mut writer: W, mut queued: mpsc::Receiver<String>) {
    while let Some(frame) = queued.recv().await {
        if writer.write_all(frame.as_bytes()).await.is_err() || writer.flush().await.is_err() {
            eprintln!("saya acp: stdout write failed; the writer ends");
            return;
        }
    }
}

struct Server {
    out: Out,
    _settings: Arc<Settings>,
}

impl Server {
    async fn handle(&self, line: &[u8]) {
        if line.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        match wire::parse(line) {
            Err(Rejected::Parse) => {
                let frame = wire::error(&Value::Null, PARSE_ERROR, "parse error");
                self.out.send(frame).await;
            }
            Err(Rejected::Invalid(id)) => {
                let frame = wire::error(&id, INVALID_REQUEST, "invalid request");
                self.out.send(frame).await;
            }
            Ok(Inbound::Request { id, method, params }) => {
                let frame = self.request(&id, &method, &params).await;
                self.out.send(frame).await;
            }
            // Notifications are never answered, known or not.
            Ok(Inbound::Notification { .. }) => {}
            Ok(Inbound::Response { .. }) => {}
        }
    }

    async fn request(&self, id: &Value, method: &str, params: &Value) -> String {
        match method {
            "initialize" => match schema::offered_version(params) {
                Ok(_) => wire::response(id, schema::initialize_result()),
                Err(message) => wire::error(id, INVALID_PARAMS, message),
            },
            _ => wire::error(id, METHOD_NOT_FOUND, "method not found"),
        }
    }
}
