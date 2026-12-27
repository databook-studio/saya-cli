//! A scripted client over in-memory pipes: it speaks the wire a real editor
//! speaks, and reads every line the server writes back as a JSON-RPC frame, so
//! a stray byte on the server's stdout fails the test that read it.

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, DuplexStream};

use super::server::{Settings, serve};
use super::wire::{LineReader, Next};

#[path = "test_client_answers.rs"]
mod answers;

/// How the scripted client answers the next permission request the server puts.
#[derive(Clone, Debug)]
pub(super) enum Perm {
    /// Pick the option with this id.
    Select(&'static str),
    Cancelled,
    /// A JSON-RPC error answer with this code.
    Error(i64),
    /// Never answer: the turn waits on the client.
    Hold,
}

/// How the scripted client answers the next `_saya/insertText` the server puts.
#[derive(Clone, Debug)]
pub(super) enum Insert {
    Applied(bool),
    /// A JSON-RPC error answer.
    Error,
    /// A result that does not say whether the text was applied.
    Malformed,
}

/// How the scripted client answers the next `_saya/askUser` the server puts.
#[derive(Clone, Debug)]
pub(super) enum Ask {
    /// The user's words (a chosen option's label, or free text).
    Answer(&'static str),
    /// The user dismissed the question.
    Cancelled,
    /// A JSON-RPC error answer.
    Error,
    /// A result that carries neither an answer nor a cancel.
    Malformed,
    /// Never answer: the turn waits on the client.
    Hold,
}

/// How the scripted client answers the next `_saya/reminder` the server puts;
/// an empty queue answers an error.
#[derive(Clone, Debug)]
pub(super) enum Remind {
    Result(Value),
    Error,
    Hold,
}

/// The longest a script waits for one frame: a frame the server never sends
/// fails the test instead of hanging it.
const FRAME_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) struct Client {
    writer: DuplexStream,
    reader: LineReader<DuplexStream>,
    /// Notifications that arrived while a call waited for its answer, in order.
    pub(super) notes: Vec<Value>,
    /// Every `session/request_permission` the server put, in order.
    pub(super) asked: Vec<Value>,
    /// What the next asks are answered with; an empty queue rejects.
    pub(super) policy: std::collections::VecDeque<Perm>,
    /// Every `_saya/insertText` the server put, in order.
    pub(super) inserted: Vec<Value>,
    /// Every frame, in order, as `{"dir": "client" | "agent", "frame": ...}`:
    /// what a recorded transcript is made of.
    pub(super) log: Vec<Value>,
    /// What the next inserts are answered with; an empty queue applies them.
    pub(super) inserts: std::collections::VecDeque<Insert>,
    /// Every `_saya/askUser` the server put, in order.
    pub(super) questions: Vec<Value>,
    /// What the next questions are answered with; an empty queue is cancelled.
    pub(super) answers: std::collections::VecDeque<Ask>,
    /// Every `_saya/reminder` the server put, in order.
    pub(super) asked_reminders: Vec<Value>,
    /// What the next reminder requests are answered with.
    pub(super) reminders: std::collections::VecDeque<Remind>,
    next_id: u64,
    /// Requests begun with [`Client::begin`] and not yet finished: a response
    /// to one of them that arrives while another call waits is kept, in order.
    pending: Vec<u64>,
    parked: Vec<Value>,
}

impl Client {
    pub(super) async fn send_raw(&mut self, text: &str) {
        self.writer.write_all(text.as_bytes()).await.unwrap();
    }

    pub(super) async fn send(&mut self, value: Value) {
        self.log.push(json!({"dir": "client", "frame": value}));
        self.send_raw(&format!("{value}\n")).await;
    }

    /// The next frame the server wrote; `None` once it closed its end.
    pub(super) async fn frame(&mut self) -> Option<Value> {
        let next = tokio::time::timeout(FRAME_WAIT, self.reader.next())
            .await
            .unwrap_or_else(|_| panic!("no frame from the server; parked: {:?}", self.parked));
        match next.unwrap() {
            Next::Line(line) => {
                let value: Value = serde_json::from_slice(&line)
                    .unwrap_or_else(|_| panic!("stdout carried a non-JSON line: {line:?}"));
                assert_eq!(value["jsonrpc"], "2.0", "a frame without jsonrpc: {value}");
                self.log.push(json!({"dir": "agent", "frame": value}));
                Some(value)
            }
            Next::Oversize(_) => panic!("the server wrote an oversize line"),
            Next::Eof => None,
        }
    }

    /// The next frame, skipping (and keeping) notifications.
    pub(super) async fn answer(&mut self) -> Value {
        loop {
            let frame = self
                .frame()
                .await
                .expect("the server closed before answering");
            if frame.get("method").is_some() && frame.get("id").is_none() {
                self.notes.push(frame);
                continue;
            }
            if frame.get("method").is_some() {
                self.answer_server_request(&frame).await;
                continue;
            }
            return frame;
        }
    }

    /// One request and its answer; notifications met on the way are kept.
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        loop {
            let answer = self.answer().await;
            if answer["id"] == id {
                return answer;
            }
            let other = answer["id"].as_u64();
            assert!(
                other.is_some_and(|other| self.pending.contains(&other)),
                "answered a different request: {answer}"
            );
            self.parked.push(answer);
        }
    }

    /// Sends a request and returns its id without waiting for the answer: for
    /// a prompt that keeps running while the script makes other requests.
    pub(super) async fn begin(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.pending.push(id);
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        id
    }

    /// Reads one frame the server sent unasked: a notification is kept, a
    /// request of the server's is answered, a response to a request begun with
    /// [`Client::begin`] is parked.
    pub(super) async fn pump(&mut self) {
        let frame = self.frame().await.expect("the server closed early");
        if frame.get("method").is_some() && frame.get("id").is_some() {
            self.answer_server_request(&frame).await;
        } else if frame.get("method").is_some() {
            self.notes.push(frame);
        } else {
            self.parked.push(frame);
        }
    }

    /// The answer to a request begun with [`Client::begin`].
    pub(super) async fn finish(&mut self, id: u64) -> Value {
        let found = loop {
            if let Some(at) = self.parked.iter().position(|frame| frame["id"] == id) {
                break self.parked.remove(at);
            }
            let answer = self.answer().await;
            if answer["id"] == id {
                break answer;
            }
            self.parked.push(answer);
        };
        self.pending.retain(|pending| *pending != id);
        found
    }

    pub(super) async fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await;
    }

    pub(super) async fn initialize(&mut self) -> Value {
        self.call("initialize", json!({"protocolVersion": 1})).await
    }

    /// `initialize` as a host that states `capabilities` (the client's
    /// `clientCapabilities` object).
    pub(super) async fn initialize_with(&mut self, capabilities: Value) -> Value {
        let params = json!({"protocolVersion": 1, "clientCapabilities": capabilities});
        self.call("initialize", params).await
    }

    /// Reads frames until `count` notifications are held, then returns them all.
    pub(super) async fn notes_until(&mut self, count: usize) -> &[Value] {
        while self.notes.len() < count {
            let frame = self.frame().await.expect("the server closed early");
            if frame.get("method").is_some() && frame.get("id").is_some() {
                self.answer_server_request(&frame).await;
            } else {
                self.notes.push(frame);
            }
        }
        &self.notes
    }
}

/// Settings whose runtime never loads: enough for every test that opens no
/// session.
pub(super) fn bare_settings() -> Settings {
    Settings {
        runtime: Arc::new(|_| Err("no runtime in this test".to_owned())),
        store: saya_store::SqliteStateStore::new(
            std::env::temp_dir().join("saya-acp-bare-unused.sqlite3"),
        ),
        state_root: None,
        session_dir: std::env::temp_dir().join("saya-acp-bare-sessions"),
        config_home: std::env::temp_dir().join("saya-acp-bare-config"),
        keys: Arc::new(saya_config::MemoryKeyStore::new()),
        sign_in: super::fixture::no_browser(),
        close_wait: super::server::CLOSE_WAIT,
        close_gate: None,
        holds: None,
    }
}

/// Runs the server against a client the script drives, and returns the server's
/// exit code with what the script returned. The client's end closes when the
/// script ends, which is the server's end of input.
pub(super) async fn run<T>(
    settings: Settings,
    script: impl AsyncFnOnce(&mut Client) -> T,
) -> (i32, T) {
    let (client_end, server_in) = tokio::io::duplex(1 << 20);
    let (server_out, client_in) = tokio::io::duplex(1 << 20);
    let mut client = Client {
        writer: client_end,
        reader: LineReader::new(client_in),
        notes: Vec::new(),
        asked: Vec::new(),
        policy: Default::default(),
        inserted: Vec::new(),
        log: Vec::new(),
        inserts: Default::default(),
        questions: Vec::new(),
        answers: Default::default(),
        asked_reminders: Vec::new(),
        reminders: Default::default(),
        next_id: 0,
        pending: Vec::new(),
        parked: Vec::new(),
    };
    let server = serve(server_in, server_out, settings);
    let script = async move {
        let out = script(&mut client).await;
        drop(client);
        out
    };
    tokio::join!(server, script)
}
