//! A provider that holds its first answer until released, then asks for one
//! read, and answers the next request with text.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) struct Provider {
    address: String,
    bodies: Arc<Mutex<Vec<String>>>,
    arrived: Arc<AtomicUsize>,
    released: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Provider {
    /// `hold` is the request whose answer waits for `release`.
    pub(crate) fn spawn(hold: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the provider binds");
        listener.set_nonblocking(true).expect("nonblocking");
        let address = format!("http://{}", listener.local_addr().expect("its address"));
        let bodies: Arc<Mutex<Vec<String>>> = Arc::default();
        let arrived = Arc::new(AtomicUsize::new(0));
        let released = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, count, open, done) = (
            Arc::clone(&bodies),
            Arc::clone(&arrived),
            Arc::clone(&released),
            Arc::clone(&stop),
        );
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                };
                stream.set_nonblocking(false).expect("blocking");
                let Some(body) = read_request(&mut stream) else {
                    continue;
                };
                let turn = count.fetch_add(1, Ordering::AcqRel);
                seen.lock().expect("bodies").push(body);
                if turn == hold {
                    let deadline = Instant::now() + Duration::from_secs(60);
                    while !open.load(Ordering::Acquire) && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                let reply = if turn < 2 {
                    delta(
                        serde_json::json!({"tool_calls": [{"index": 0, "id": "r1",
                        "type": "function", "function": {"name": "read",
                        "arguments": "{\"path\":\"notes.txt\"}"}}]}),
                        "tool_calls",
                    )
                } else {
                    delta(serde_json::json!({"content": "an answer"}), "stop")
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        Self {
            address,
            bodies,
            arrived,
            released,
            stop,
            worker: Some(worker),
        }
    }

    pub(crate) fn endpoint(&self) -> String {
        format!("{}/v1", self.address)
    }

    pub(crate) fn release(&self) {
        self.released.store(true, Ordering::Release);
    }

    pub(crate) fn bodies(&self) -> Vec<String> {
        self.bodies.lock().expect("bodies").clone()
    }

    pub(crate) fn wait_for_requests(&self, count: usize, within: Duration) {
        let started = Instant::now();
        while self.arrived.load(Ordering::Acquire) < count {
            assert!(
                started.elapsed() < within,
                "the provider never got {count} requests"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.released.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn delta(delta: serde_json::Value, finish: &str) -> String {
    let chunk =
        serde_json::json!({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
    let usage =
        serde_json::json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 5}});
    format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n")
}

fn read_request(stream: &mut TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..count]);
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&bytes[..index]).to_ascii_lowercase();
            let length = header.lines().find_map(|line| {
                line.strip_prefix("content-length:")?
                    .trim()
                    .parse::<usize>()
                    .ok()
            })?;
            if bytes.len() >= index + 4 + length {
                return String::from_utf8(bytes[index + 4..index + 4 + length].to_vec()).ok();
            }
        }
    }
}
