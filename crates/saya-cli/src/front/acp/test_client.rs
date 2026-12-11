//! A scripted client over in-memory pipes: it speaks the wire a real editor
//! speaks, and reads every line the server writes back as a JSON-RPC frame, so
//! a stray byte on the server's stdout fails the test that read it.

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, DuplexStream};

use super::server::{Settings, serve};
use super::wire::{LineReader, Next};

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

pub(super) struct Client {
    writer: DuplexStream,
    reader: LineReader<DuplexStream>,
    /// Notifications that arrived while a call waited for its answer, in order.
    pub(super) notes: Vec<Value>,
    /// Every `session/request_permission` the server put, in order.
    pub(super) asked: Vec<Value>,
    /// What the next asks are answered with; an empty queue rejects.
    pub(super) policy: std::collections::VecDeque<Perm>,
    next_id: u64,
}

impl Client {
    pub(super) async fn send_raw(&mut self, text: &str) {
        self.writer.write_all(text.as_bytes()).await.unwrap();
    }

    pub(super) async fn send(&mut self, value: Value) {
        self.send_raw(&format!("{value}\n")).await;
    }

    /// The next frame the server wrote; `None` once it closed its end.
    pub(super) async fn frame(&mut self) -> Option<Value> {
        match self.reader.next().await.unwrap() {
            Next::Line(line) => {
                let value: Value = serde_json::from_slice(&line)
                    .unwrap_or_else(|_| panic!("stdout carried a non-JSON line: {line:?}"));
                assert_eq!(value["jsonrpc"], "2.0", "a frame without jsonrpc: {value}");
                Some(value)
            }
            Next::Oversize => panic!("the server wrote an oversize line"),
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

    /// Answers a request the server made of this client, per the policy.
    async fn answer_server_request(&mut self, frame: &Value) {
        let id = frame["id"].clone();
        if frame["method"] != "session/request_permission" {
            let error = json!({"code": -32601, "message": "not supported"});
            self.send(json!({"jsonrpc": "2.0", "id": id, "error": error}))
                .await;
            return;
        }
        self.asked.push(frame.clone());
        let reply = match self
            .policy
            .pop_front()
            .unwrap_or(Perm::Select("reject_once"))
        {
            Perm::Select(option) => json!({"outcome": {"outcome": "selected", "optionId": option}}),
            Perm::Cancelled => json!({"outcome": {"outcome": "cancelled"}}),
            Perm::Error(code) => {
                let error = json!({"code": code, "message": "no"});
                self.send(json!({"jsonrpc": "2.0", "id": id, "error": error}))
                    .await;
                return;
            }
            Perm::Hold => return,
        };
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": reply}))
            .await;
    }

    /// One request and its answer; notifications met on the way are kept.
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        let answer = self.answer().await;
        assert_eq!(answer["id"], id, "answered a different request: {answer}");
        answer
    }

    pub(super) async fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await;
    }

    pub(super) async fn initialize(&mut self) -> Value {
        self.call("initialize", json!({"protocolVersion": 1})).await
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
        close_wait: super::server::CLOSE_WAIT,
        close_gate: None,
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
        next_id: 0,
    };
    let server = serve(server_in, server_out, settings);
    let script = async move {
        let out = script(&mut client).await;
        drop(client);
        out
    };
    tokio::join!(server, script)
}
