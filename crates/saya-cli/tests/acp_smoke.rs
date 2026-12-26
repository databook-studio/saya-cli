//! `saya acp` on the REAL binary, in an isolated home, driven by a scripted
//! client over its stdin and stdout against the scripted provider:
//! initialize, a session, a prompt that needs a permission, a cancel, and a
//! second process that loads the session back.
//!
//! Every line the binary writes to stdout is parsed as a JSON-RPC frame, so a
//! stray byte on the protocol channel fails the row.

#[path = "mvp/session_question_budget/harness.rs"]
#[allow(dead_code)] // shared harness: this row uses part of it
mod harness;
#[path = "acp_smoke/servers.rs"]
mod servers;

use std::net::TcpListener;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

use harness::{ScriptStep, SpawnedChild, spawn_child_with_config_extra, spawn_script_server};
use serde_json::{Value, json};

const CONFIG: &str = "[ai]\nallow_data_sharing = true\n\n[memory]\nmode = 'off'\n";

fn server(script: Vec<ScriptStep>) -> harness::MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    spawn_script_server(listener, script, Arc::new(AtomicBool::new(false)))
}

/// A scripted editor: it writes requests to the child's stdin and reads frames
/// back from its captured stdout.
struct Editor<'a> {
    child: &'a mut SpawnedChild,
    read: usize,
    next_id: u64,
    /// Every frame read, in order.
    seen: Vec<Value>,
}

impl<'a> Editor<'a> {
    fn new(child: &'a mut SpawnedChild) -> Self {
        Self {
            child,
            read: 0,
            next_id: 0,
            seen: Vec::new(),
        }
    }

    fn frame(&mut self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let line = {
                let buffer = self.child.stdout_buf.lock().unwrap();
                buffer[self.read..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map(|end| buffer[self.read..self.read + end].to_vec())
            };
            if let Some(line) = line {
                self.read += line.len() + 1;
                let frame: Value = serde_json::from_slice(&line).unwrap_or_else(|_| {
                    panic!(
                        "stdout carried a non-frame line: {}",
                        String::from_utf8_lossy(&line)
                    )
                });
                assert_eq!(frame["jsonrpc"], "2.0", "{frame}");
                self.seen.push(frame.clone());
                return frame;
            }
            assert!(
                Instant::now() < deadline,
                "no frame; stderr: {}",
                stderr(self.child)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn send(&mut self, value: Value) {
        self.child.send(format!("{value}\n").as_bytes());
    }

    fn start(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// Reads frames until the answer to `id`, answering permission requests with
    /// `permission` (an option id) on the way.
    fn answer(&mut self, id: u64, permission: &str) -> Value {
        loop {
            let frame = self.frame();
            if frame["method"] == "session/request_permission" {
                let reply = json!({"outcome": {"outcome": "selected", "optionId": permission}});
                self.send(json!({"jsonrpc": "2.0", "id": frame["id"], "result": reply}));
            } else if frame["id"] == id && frame.get("method").is_none() {
                return frame;
            }
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.start(method, params);
        self.answer(id, "allow_once")
    }

    fn updates(&self, kind: &str) -> Vec<&Value> {
        self.seen
            .iter()
            .map(|frame| &frame["params"]["update"])
            .filter(|update| update["sessionUpdate"] == kind)
            .collect()
    }
}

fn stderr(child: &SpawnedChild) -> String {
    String::from_utf8_lossy(&child.stderr_buf.lock().unwrap()).into_owned()
}

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

#[test]
fn an_editor_can_open_prompt_approve_cancel_and_load_a_session() {
    let mut provider = server(vec![
        ScriptStep::ToolCall {
            name: "write".into(),
            arguments: json!({"path": "out.txt", "content": "from the model"}),
        },
        ScriptStep::Natural,
        ScriptStep::DelayedNatural {
            delay: Duration::from_secs(30),
        },
    ]);
    let mut child = spawn_child_with_config_extra(&provider.address, CONFIG, "acp-smoke", &["acp"]);
    let cwd = child.config_root().join("cwd");
    let session;
    {
        let mut editor = Editor::new(&mut child);
        let init = editor.call("initialize", json!({"protocolVersion": 1}));
        assert_eq!(init["result"]["protocolVersion"], 1, "{init}");
        let opened = editor.call("session/new", json!({"cwd": cwd, "mcpServers": []}));
        session = opened["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened} / {}", stderr(editor.child)))
            .to_owned();

        // A prompt that needs a permission: asked, allowed once, then run.
        let answer = editor.call("session/prompt", prompt(&session, "write a file"));
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        assert!(
            editor
                .seen
                .iter()
                .any(|f| f["method"] == "session/request_permission"),
            "the write was put to the editor"
        );
        assert_eq!(
            std::fs::read_to_string(cwd.join("out.txt")).unwrap(),
            "from the model"
        );
        assert!(!editor.updates("tool_call").is_empty());

        // A prompt that is cancelled while the provider holds its answer.
        let held = editor.start("session/prompt", prompt(&session, "think for a long time"));
        while provider.requests.load(std::sync::atomic::Ordering::SeqCst) < 3 {
            std::thread::sleep(Duration::from_millis(10));
        }
        editor.send(
            json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session}}),
        );
        let cancelled = editor.answer(held, "reject_once");
        assert_eq!(
            cancelled["result"]["stopReason"], "cancelled",
            "{cancelled}"
        );
    }
    // End of input is the exit: the process leaves cleanly and keeps its state.
    child.close_stdin();
    let status = child.guard.0.as_mut().unwrap().wait().unwrap();
    assert!(status.success(), "stderr: {}", stderr(&child));
    // The held request ends with the cancelled turn; the mock may still be
    // waiting out its delay, so it is reaped off to the side.
    std::thread::spawn(move || provider.join());

    // A second process takes the session back: its turns are replayed and its
    // conversation rides the next request.
    let mut second_provider = server(vec![ScriptStep::Natural]);
    let mut second =
        spawn_child_with_config_extra(&second_provider.address, CONFIG, "acp-smoke", &["acp"]);
    {
        let mut editor = Editor::new(&mut second);
        editor.call("initialize", json!({"protocolVersion": 1}));
        let loaded = editor.call(
            "session/load",
            json!({"sessionId": session, "cwd": cwd, "mcpServers": []}),
        );
        assert!(
            loaded["result"]["modes"].is_object(),
            "{loaded} / {}",
            stderr(editor.child)
        );
        let replayed: Vec<String> = editor
            .updates("user_message_chunk")
            .iter()
            .map(|u| u["content"]["text"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            replayed.iter().any(|text| text.contains("write a file")),
            "{replayed:?}"
        );
        let answer = editor.call("session/prompt", prompt(&session, "what did I ask first?"));
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    }
    let bodies = second_provider.bodies.lock().unwrap().clone();
    assert!(
        bodies.iter().any(|body| body.contains("write a file")),
        "history rode the request"
    );
    second.close_stdin();
    second.finish();
    second_provider.join();
}

#[test]
fn an_editor_can_list_close_and_reopen_a_session() {
    let mut provider = server(vec![ScriptStep::Natural]);
    let mut child = spawn_child_with_config_extra(&provider.address, CONFIG, "acp-list", &["acp"]);
    let cwd = child.config_root().join("cwd");
    {
        let mut editor = Editor::new(&mut child);
        let init = editor.call("initialize", json!({"protocolVersion": 1}));
        let caps = &init["result"]["agentCapabilities"]["sessionCapabilities"];
        assert_eq!(caps["list"], json!({}), "{init}");
        assert_eq!(caps["close"], json!({}), "{init}");
        let opened = editor.call("session/new", json!({"cwd": cwd, "mcpServers": []}));
        let session = opened["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened} / {}", stderr(editor.child)))
            .to_owned();
        let answer = editor.call("session/prompt", prompt(&session, "name this session"));
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");

        let listed = editor.call("session/list", json!({"cwd": cwd}));
        let rows = listed["result"]["sessions"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{listed}");
        assert_eq!(rows[0]["sessionId"], session, "{listed}");
        assert_eq!(rows[0]["title"], "name this session", "{listed}");
        assert!(rows[0]["updatedAt"].as_str().unwrap().ends_with('Z'));

        let closed = editor.call("session/close", json!({"sessionId": session}));
        assert_eq!(closed["result"], json!({}), "{closed}");
        let after = editor.call("session/prompt", prompt(&session, "still there?"));
        assert_eq!(after["error"]["code"], -32002, "{after}");

        // The record outlives the close, and its lock was released with it.
        let again = editor.call("session/list", json!({"cwd": cwd}));
        assert_eq!(again["result"]["sessions"][0]["sessionId"], session);
        let loaded = editor.call(
            "session/load",
            json!({"sessionId": session, "cwd": cwd, "mcpServers": []}),
        );
        assert!(loaded["result"]["modes"].is_object(), "{loaded}");
    }
    child.close_stdin();
    child.finish();
    provider.join();
}
