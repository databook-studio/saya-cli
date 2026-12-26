//! The scripted provider the turn-per-message tests drive: one request per
//! root turn, answered with a final text. It can hold its first answer, so a
//! turn that is still running is observable while it runs, and it keeps every
//! request body it received.

// The rows that script every helper below are Unix-only; the candidates'
// preflight row asks only for the plain answer, so a non-Unix test build leaves
// the rest unused.
#![cfg_attr(not(unix), allow(dead_code))]

#[path = "parent_turn_wire.rs"]
mod wire;
use wire::{answer, answer_chunks, ollama, read_request, tool_call};

use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Load ceiling, not a product bound: how long a held turn waits for its test
/// before the provider answers anyway.
const HOLD: Duration = Duration::from_secs(60);
/// The pause after each piece of a chunked answer: longer than the ACP front's
/// batching window, so every piece reaches the editor as its own update.
const CHUNK_GAP: Duration = Duration::from_millis(150);

/// One request's scripted reply, in the order requests arrive: a `write` call
/// makes the turn change one file of the working checkout, a `read` or a search
/// call asks for one that changes nothing, and a text ends the turn that asked
/// for it. A request past the script is answered with text, as an unscripted
/// provider answers every request.
#[derive(Clone)]
pub(crate) enum Reply {
    Text(&'static str),
    /// A final text streamed as several content chunks, in this order.
    Chunks(&'static [&'static str]),
    Write {
        path: &'static str,
        content: &'static str,
    },
    /// A `write` to a file named for the request that asked for it: a long
    /// scripted turn that makes progress on every call, with no repeated call.
    DistinctWrite,
    /// A `grep` for a pattern nothing matches, named for the request that asked
    /// for it: a settled call that moves nothing, and is never the same call
    /// twice, so the no-progress streak grows without tripping the repeat guard.
    FruitlessGrep,
    /// One call to a tool the test names — a plugin's tool, or any other name a
    /// scripted turn must reach with the arguments the test states.
    Call {
        name: &'static str,
        arguments: serde_json::Value,
    },
    /// An HTTP error status with no body: a rate limit (429), an overloaded or
    /// failing server (5xx), an auth failure (401).
    Status(u16),
    /// An HTTP error status with a body, as a provider explains a refusal.
    Refused(u16, &'static str),
    /// A stream that ends before it says anything.
    Dropped,
    /// The connection closes with no response at all.
    HangUp,
}

/// A local scripted provider: every request is one root turn, answered with a
/// final text. The first answer can be held, so a turn that is still running
/// is observable while it runs.
pub(crate) struct Scripted {
    pub(crate) endpoint: String,
    bodies: Arc<Mutex<Vec<String>>>,
    arrived: Arc<AtomicUsize>,
    held: Arc<AtomicBool>,
    /// The one request whose answer is held instead: the scripted helper's own
    /// request, so a helper that is working is observable while it works.
    held_at: Arc<AtomicUsize>,
    released: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// What `GET .../models` answers, when a test states a listing; with none
    /// the request is dropped, as a provider with no listing would.
    models: Arc<Mutex<Option<String>>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Scripted {
    /// A provider that answers every request with text.
    pub(crate) fn start() -> Self {
        Self::start_with_script(Vec::new())
    }

    /// The same, with the first `replies.len()` requests answered as scripted:
    /// one `write` call per turn, then the text that ends it.
    pub(crate) fn start_with_script(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let bodies: Arc<Mutex<Vec<String>>> = Arc::default();
        let arrived = Arc::new(AtomicUsize::new(0));
        let held = Arc::new(AtomicBool::new(false));
        let held_at = Arc::new(AtomicUsize::new(usize::MAX));
        let released = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (captured, seen, holding, holding_at, open, done) = (
            Arc::clone(&bodies),
            Arc::clone(&arrived),
            Arc::clone(&held),
            Arc::clone(&held_at),
            Arc::clone(&released),
            Arc::clone(&stop),
        );
        let script = Arc::new(replies);
        let listing: Arc<Mutex<Option<String>>> = Arc::default();
        let listed = Arc::clone(&listing);
        let worker = thread::spawn(move || {
            let mut quiet = Vec::new();
            while !done.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => quiet.push(stream),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => break,
                }
                let Some(mut stream) = speaking(&mut quiet) else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(30)))
                    .unwrap();
                let Some((line, body)) = read_request(&mut stream) else {
                    continue;
                };
                if line.starts_with("GET ") {
                    if let Some(text) = listed.lock().unwrap().clone() {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                            text.len()
                        );
                    }
                    continue;
                }
                let turn = seen.fetch_add(1, Ordering::AcqRel);
                captured.lock().unwrap().push(body);
                if (holding.load(Ordering::Acquire) && turn == 0)
                    || turn == holding_at.load(Ordering::Acquire)
                {
                    let deadline = Instant::now() + HOLD;
                    while !open.load(Ordering::Acquire) && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(5));
                    }
                }
                if let Some(Reply::Status(code)) = script.get(turn) {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {code} Scripted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.flush();
                    continue;
                }
                if let Some(Reply::Refused(code, body)) = script.get(turn) {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {code} Scripted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.flush();
                    continue;
                }
                if matches!(script.get(turn), Some(Reply::HangUp)) {
                    continue;
                }
                let mut pieces = Vec::new();
                let response = match script.get(turn) {
                    Some(Reply::Text(text)) => answer(text),
                    Some(Reply::Chunks(parts)) => {
                        pieces = answer_chunks(parts);
                        pieces.concat()
                    }
                    Some(Reply::Write { path, content }) => tool_call(
                        &format!("call-{turn}"),
                        "write",
                        &serde_json::json!({"path": path, "content": content}),
                    ),
                    Some(Reply::DistinctWrite) => tool_call(
                        &format!("call-{turn}"),
                        "write",
                        &serde_json::json!({
                            "path": format!("note-{turn}.txt"),
                            "content": format!("note {turn}\n"),
                        }),
                    ),
                    Some(Reply::FruitlessGrep) => tool_call(
                        &format!("call-{turn}"),
                        "grep",
                        &serde_json::json!({"pattern": format!("nothing-matches-{turn}")}),
                    ),
                    Some(Reply::Call { name, arguments }) => {
                        tool_call(&format!("call-{turn}"), name, arguments)
                    }
                    Some(Reply::Status(_) | Reply::Refused(..) | Reply::HangUp) => {
                        unreachable!("answered above")
                    }
                    Some(Reply::Dropped) => String::new(),
                    None => answer(&format!("turn {turn} answered")),
                };
                // An Ollama client reads its own format from the same script.
                let response = match line.contains("/api/chat") {
                    true => ollama(script.get(turn), turn),
                    false => response,
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    response.len()
                );
                if pieces.is_empty() {
                    let _ = stream.write_all(response.as_bytes());
                }
                for piece in &pieces {
                    let _ = stream.write_all(piece.as_bytes());
                    let _ = stream.flush();
                    thread::sleep(CHUNK_GAP);
                }
                let _ = stream.flush();
            }
        });
        Self {
            endpoint,
            bodies,
            arrived,
            held,
            held_at,
            released,
            stop,
            models: listing,
            worker: Some(worker),
        }
    }

    /// Holds the answer to `request` — the request at that index — until
    /// `release`, so the loop that sent it is still running: a scripted
    /// helper's own request is the second one.
    pub(crate) fn hold_request(&self, request: usize) {
        self.held_at.store(request, Ordering::Release);
    }

    /// Holds the first answer until `release`, so the turn that sent it is
    /// still running.
    pub(crate) fn hold_first(&self) {
        self.held.store(true, Ordering::Release);
    }

    pub(crate) fn release(&self) {
        self.released.store(true, Ordering::Release);
    }

    /// States the listing `GET .../models` answers.
    pub(crate) fn serve_models(&self, body: &str) {
        *self.models.lock().unwrap() = Some(body.to_owned());
    }

    /// How many requests have arrived so far.
    pub(crate) fn arrived(&self) -> usize {
        self.arrived.load(Ordering::Acquire)
    }

    /// The request bodies as they arrived, in order.
    pub(crate) fn bodies(&self) -> Vec<String> {
        self.bodies.lock().unwrap().clone()
    }
}

/// The first connection that has said something or was closed. One that was
/// opened and says nothing is left waiting, so it holds up no other.
fn speaking(quiet: &mut Vec<TcpStream>) -> Option<TcpStream> {
    let ready = quiet.iter().position(|stream| {
        stream.set_nonblocking(true).unwrap();
        !matches!(stream.peek(&mut [0]), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    })?;
    Some(quiet.remove(ready))
}

#[test]
fn a_connection_that_says_nothing_holds_up_no_other() {
    let scripted = Scripted::start();
    let address = scripted.endpoint["http://".len()..].trim_end_matches("/v1");
    let _silent = TcpStream::connect(address).unwrap();
    // Taken up before the one that speaks is there.
    thread::sleep(Duration::from_millis(50));
    let mut speaks = TcpStream::connect(address).unwrap();
    let wait = Some(Duration::from_secs(10));
    speaks.set_read_timeout(wait).unwrap();
    let request = b"POST /v1/chat/completions HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}";
    std::io::Write::write_all(&mut speaks, request).unwrap();
    assert!(std::io::Read::read(&mut speaks, &mut [0; 16]).unwrap() > 0);
}

impl Drop for Scripted {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
