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

use saya_store::SqliteStateStore;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinSet, LocalSet};

use super::schema;
use super::session::{self, Session};
use super::updates::one_line;
use super::wire::{
    self, BUSY, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, Inbound, LineReader,
    METHOD_NOT_FOUND, Next, PARSE_ERROR, Rejected,
};
use crate::config::runtime::RuntimeConfig;

/// Open sessions per process.
const MAX_SESSIONS: usize = 4;
/// The most prompt text one request may carry.
const MAX_PROMPT_BYTES: usize = 256 * 1024;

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
    /// The user's config home: commands and skills are read from here.
    pub(crate) config_home: PathBuf,
}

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
    let server = Rc::new(Server {
        out: Out(frames),
        settings: Arc::new(settings),
        sessions: RefCell::default(),
        opening: Cell::new(0),
        tasks: RefCell::default(),
    });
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

struct Server {
    out: Out,
    settings: Arc<Settings>,
    sessions: RefCell<HashMap<String, Rc<Session>>>,
    /// Sessions being composed: counted against the limit before they exist.
    opening: Cell<usize>,
    /// Opens and prompts in flight. They run beside the read loop, which must
    /// stay free to read the next frame (a second prompt, a cancel).
    tasks: RefCell<JoinSet<()>>,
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
            Ok(Inbound::Notification { .. }) => {}
            Ok(Inbound::Response { .. }) => {}
        }
    }

    /// The answer to one request, or `None` when a task answers it later.
    fn request(self: &Rc<Self>, id: &Value, method: &str, params: Value) -> Option<String> {
        let answered = match method {
            "initialize" => match schema::offered_version(&params) {
                Ok(_) => Ok(wire::response(id, schema::initialize_result())),
                Err(message) => Err((INVALID_PARAMS, message.to_owned())),
            },
            "session/new" => return self.new_session(id, &params),
            "session/prompt" => return self.prompt(id, &params),
            _ => Err((METHOD_NOT_FOUND, "method not found".to_owned())),
        };
        Some(answered.unwrap_or_else(|(code, message)| wire::error(id, code, &message)))
    }

    fn new_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let cwd = match schema::session_folder(params) {
            Ok(cwd) => cwd,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        if self.sessions.borrow().len() + self.opening.get() >= MAX_SESSIONS {
            return Some(wire::error(id, INVALID_REQUEST, "too many open sessions"));
        }
        self.opening.set(self.opening.get() + 1);
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let session_id = crate::commands::coding::generate_job_id().to_string();
            let opened =
                session::open(&server.settings, server.out.clone(), session_id, &cwd).await;
            server.opening.set(server.opening.get() - 1);
            let frame = match opened {
                Ok(session) => {
                    let reply = wire::response(&id, json!({ "sessionId": session.id }));
                    server
                        .sessions
                        .borrow_mut()
                        .insert(session.id.clone(), Rc::new(session));
                    reply
                }
                Err(message) => wire::error(&id, INTERNAL_ERROR, &one_line(&message)),
            };
            server.out.send(frame).await;
        });
        None
    }

    fn prompt(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return invalid("sessionId is required");
        };
        let Some(session) = self.sessions.borrow().get(name).cloned() else {
            return invalid("unknown session");
        };
        let text = match schema::prompt_text(params, MAX_PROMPT_BYTES) {
            Ok(text) => text,
            Err(message) => return invalid(&message),
        };
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let result = session.prompt(text).await;
            session.busy.set(false);
            let frame = match result {
                Ok(reason) => wire::response(&id, json!({ "stopReason": reason })),
                Err(message) => wire::error(&id, INTERNAL_ERROR, &message),
            };
            server.out.send(frame).await;
        });
        None
    }

    /// End of input: stop what runs, let it answer, close every run.
    async fn shutdown(&self) {
        let sessions: Vec<Rc<Session>> = self.sessions.borrow().values().cloned().collect();
        for session in &sessions {
            if session.busy.get() {
                session.cancel().await;
            }
        }
        let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        while tasks.join_next().await.is_some() {}
        for session in sessions {
            session.close().await;
        }
    }
}
