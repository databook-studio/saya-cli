//! The gated scripted provider the background-helper tests drive: it holds
//! every child turn until the test opens its gate, then answers each with
//! `"<agent> finished its piece"`.
#![cfg(unix)]

use serde_json::json;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// A provider that holds every child turn until `open` is set.
pub(super) struct Gated {
    pub(super) endpoint: String,
    pub(super) open: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Gated {
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let open = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (gate, done) = (Arc::clone(&open), Arc::clone(&stop));
        let worker = thread::spawn(move || {
            let mut pending: Vec<(TcpStream, String)> = Vec::new();
            while !done.load(Ordering::Acquire) {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    if let Some(body) = read_request(&mut stream) {
                        pending.push((stream, helper_name(&body)));
                    }
                }
                if gate.load(Ordering::Acquire) {
                    for (mut stream, name) in pending.drain(..) {
                        let _ = stream.write_all(reply(&name).as_bytes());
                        let _ = stream.flush();
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
        Self {
            endpoint,
            open,
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Gated {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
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
            let header = String::from_utf8_lossy(&bytes[..index]);
            let length = header.lines().find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })?;
            if bytes.len() >= index + 4 + length {
                return String::from_utf8(bytes[index + 4..index + 4 + length].to_vec()).ok();
            }
        }
    }
}

fn helper_name(body: &str) -> String {
    // The first agent id: `helper-` and a number. A context block's own label
    // (`helper-type-instructions`) is not one.
    let Some(start) = body
        .match_indices("helper-")
        .map(|(start, _)| start)
        .find(|start| {
            body[start + "helper-".len()..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit())
        })
    else {
        return "helper-?".into();
    };
    let rest = &body[start..];
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .unwrap_or(rest.len());
    rest[..end].to_owned()
}

fn reply(name: &str) -> String {
    let body = format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"content":format!("{name} finished its piece")},"finish_reason":"stop"}]}),
        json!({"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5}})
    );
    format!(
        "HTTP/1.1 200 Status\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
