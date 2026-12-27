//! The connection loop: stdin lines in, protocol frames out, one writer.
//!
//! Stdin is the protocol and nothing else reads it. Every outbound frame goes
//! through one bounded queue to one writer task, so frames never interleave and
//! a stalled peer cannot grow memory. Logs go to stderr and carry no content.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use saya_store::SqliteStateStore;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinSet, LocalSet};

use super::peer::Peer;
use super::schema::Offers;
use super::session::Session;
use super::wire::{self, INVALID_REQUEST, Inbound, LineReader, Next, PARSE_ERROR, Rejected};
use crate::config::runtime::RuntimeConfig;

/// Frames waiting on the writer; bounded so a stalled stdout cannot grow memory.
const OUT_DEPTH: usize = 256;

/// How a folder's configuration loads.
pub(crate) type RuntimeLoader = Arc<dyn Fn(&Path) -> Result<RuntimeConfig, String> + Send + Sync>;

/// What the server needs from its host: how a folder's configuration loads,
/// where state lives. Tests state their own; the binary states the real ones.
#[derive(Clone)]
pub(crate) struct Settings {
    /// Loads the configuration for a session's folder.
    pub(crate) runtime: RuntimeLoader,
    pub(crate) store: SqliteStateStore,
    /// Where jobs record, when not the configured root.
    pub(crate) state_root: Option<PathBuf>,
    /// Where session records live.
    pub(crate) session_dir: PathBuf,
    /// The user's config home: commands and skills are read from here, and
    /// `_saya/setup/apply` writes its `config.toml`.
    pub(crate) config_home: PathBuf,
    /// Where `{ keyring = ... }` references resolve: the OS store in the
    /// process, an in-memory one in tests. Only ever read here: keys are never
    /// accepted over the protocol.
    pub(crate) keys: Arc<dyn saya_config::KeyStore>,
    /// How a sign-in to an MCP server reaches a browser, and how long it gets.
    pub(crate) sign_in: SignInMeans,
    /// How long `session/close` waits for a cancelled turn to stop.
    pub(crate) close_wait: Duration,
    /// A gate the close wait also needs open before it counts the turn as
    /// stopped: `None` in the process, held by tests that need a turn which
    /// provably has not settled.
    pub(crate) close_gate: Option<Arc<AtomicBool>>,
    /// Holds a session operation part-way: `None` in the process.
    pub(crate) holds: Option<Arc<super::hold::Holds>>,
}

/// What signing in to an MCP server needs from the host. A test states its own
/// opener: the real one starts a browser.
#[derive(Clone)]
pub(crate) struct SignInMeans {
    pub(crate) opener: Arc<dyn crate::mcp::oauth::Opener>,
    /// The longest one sign-in may take, from the request to the answer.
    pub(crate) limit: Duration,
}

/// How long `session/close` waits for a cancelled turn to stop.
pub(crate) const CLOSE_WAIT: Duration = Duration::from_secs(30);

/// The frames the server writes.
#[derive(Clone)]
pub(super) struct Out(mpsc::Sender<String>);

impl Out {
    /// A queue of `depth` frames and its reading end: what tests read instead
    /// of a writer.
    #[cfg(test)]
    pub(super) fn channel(depth: usize) -> (Self, mpsc::Receiver<String>) {
        let (frames, queued) = mpsc::channel(depth);
        (Self(frames), queued)
    }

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
    let (stop, stopped) = oneshot::channel();
    let writer = tokio::spawn(write_frames(writer, queued, stopped));
    let out = Out(frames);
    let server = Rc::new(Server {
        peer: Arc::new(Peer::new(out.clone())),
        out,
        settings: Arc::new(settings),
        sessions: RefCell::default(),
        children: RefCell::default(),
        opening: Cell::new(0),
        offers: Cell::new(Offers::default()),
        setup: RefCell::default(),
        tasks: RefCell::default(),
        searches: Arc::default(),
        sign_ins: RefCell::default(),
    });
    // Before the first request: a list answered now already has them gone.
    let (sessions, jobs) = (server.settings.session_dir.clone(), server.jobs_root());
    let _ =
        tokio::task::spawn_blocking(move || super::delete::finish_pending(&sessions, &jobs)).await;
    let mut lines = LineReader::new(reader);
    let code = loop {
        match lines.next().await {
            Ok(Next::Line(line)) => server.handle(&line).await,
            Ok(Next::Oversize(id)) => {
                let id = id.unwrap_or(Value::Null);
                let frame = wire::error(&id, INVALID_REQUEST, "request too large");
                server.out.send(frame).await;
            }
            Ok(Next::Eof) => {
                // No answer can come now: a call waiting on the editor is a no.
                server.peer.close();
                break 0;
            }
            Err(error) => {
                eprintln!("saya acp: stdin read failed: {}", error.kind());
                server.peer.close();
                break 1;
            }
        }
    };
    server.shutdown().await;
    // The writer is told to finish rather than waiting for every sender to
    // drop: a run's tasks may still hold the front, and so a sender, for a
    // moment after the session is closed.
    let _ = stop.send(());
    let _ = writer.await;
    code
}

async fn write_frames<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut queued: mpsc::Receiver<String>,
    mut stopped: oneshot::Receiver<()>,
) {
    let mut stopping = false;
    loop {
        let frame = if stopping {
            // Everything queued before the stop is still written.
            queued.try_recv().ok()
        } else {
            tokio::select! {
                frame = queued.recv() => frame,
                _ = &mut stopped => {
                    stopping = true;
                    continue;
                }
            }
        };
        let Some(frame) = frame else { return };
        if writer.write_all(frame.as_bytes()).await.is_err() || writer.flush().await.is_err() {
            eprintln!("saya acp: stdout write failed; the writer ends");
            return;
        }
    }
}

pub(super) struct Server {
    pub(super) out: Out,
    pub(super) peer: Arc<Peer>,
    pub(super) settings: Arc<Settings>,
    pub(super) sessions: RefCell<HashMap<String, Rc<Session>>>,
    /// The child sessions a host loaded for reading, by id, with the parent
    /// each belongs to. They have no run: nothing can be prompted in them.
    pub(super) children: RefCell<HashMap<String, String>>,
    /// Sessions being composed: counted against the limit before they exist.
    pub(super) opening: Cell<usize>,
    /// The extensions the client opted in to
    /// (`clientCapabilities._meta.saya.*`), as of the last `initialize`.
    pub(super) offers: Cell<Offers>,
    /// The setup plans waiting to be applied, and whether a probe is running.
    pub(super) setup: RefCell<super::setup::SetupState>,
    /// Opens and prompts in flight. They run beside the read loop, which must
    /// stay free to read the next frame (a second prompt, a cancel).
    pub(super) tasks: RefCell<JoinSet<()>>,
    /// The number of the newest search: an older one stops.
    pub(super) searches: Arc<std::sync::atomic::AtomicU64>,
    /// The sign-ins to MCP servers under way.
    pub(super) sign_ins: RefCell<super::mcp_sign_in::SignIns>,
}

impl Server {
    async fn handle(self: &Rc<Self>, line: &[u8]) {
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
                if let Some(frame) = self.request(&id, &method, params) {
                    self.out.send(frame).await;
                }
            }
            // Notifications are never answered, known or not.
            Ok(Inbound::Notification { method, params }) => self.notification(&method, &params),
            Ok(Inbound::Response { id, outcome }) => self.peer.resolve(&id, outcome),
        }
    }
}
