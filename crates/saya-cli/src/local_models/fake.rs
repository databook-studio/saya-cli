//! A fake loopback runtime for the discovery tests: it answers by path, counts
//! every request, and never listens on a fixed port.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// What a path answers.
#[derive(Clone)]
pub(super) enum Reply {
    Json(String),
    /// A body of this many bytes of valid-looking JSON padding.
    Huge(usize),
    /// Hold the connection open past any probe window.
    Stall,
}

pub(super) struct Fake {
    pub(super) port: u16,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Fake {
    /// Routes are `"GET /path"` or `"POST /path"`; anything else is a 404.
    pub(super) fn start(routes: &[(&str, Reply)]) -> Self {
        let routes: BTreeMap<String, Reply> = routes
            .iter()
            .map(|(key, reply)| ((*key).to_owned(), reply.clone()))
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback binds");
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (hits.clone(), stop.clone());
        let worker = thread::spawn(move || {
            while !halt.load(Ordering::SeqCst) {
                let Ok((stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                seen.fetch_add(1, Ordering::SeqCst);
                let routes = routes.clone();
                let halt = halt.clone();
                thread::spawn(move || serve(stream, &routes, &halt));
            }
        });
        Self {
            port,
            hits,
            stop,
            worker: Some(worker),
        }
    }

    pub(super) fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(mut stream: std::net::TcpStream, routes: &BTreeMap<String, Reply>, halt: &AtomicBool) {
    let _ = stream.set_nonblocking(false);
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            return;
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let mut first = text.lines().next().unwrap_or("").split_whitespace();
    let key = format!(
        "{} {}",
        first.next().unwrap_or(""),
        first.next().unwrap_or("")
    );
    let length = text
        .lines()
        .find_map(|line| {
            line.to_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
    let reply = match routes.get(&key) {
        Some(Reply::Json(body)) => response("200 OK", body),
        Some(Reply::Huge(bytes)) => {
            response("200 OK", &format!(r#"{{"pad":"{}"}}"#, "x".repeat(*bytes)))
        }
        Some(Reply::Stall) => {
            for _ in 0..200 {
                if halt.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        None => response("404 Not Found", "{}"),
    };
    let _ = stream.write_all(reply.as_bytes());
}

fn response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A port that nothing listens on: bound, noted, and released.
pub(super) fn closed_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
