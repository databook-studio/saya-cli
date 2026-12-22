//! A fake loopback endpoint for the model listing's tests.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Serves `reply` to one request on a loopback port and returns what the
/// request head said. `stall` holds the connection open without answering.
pub(crate) fn serve(reply: Vec<u8>, stall: bool) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback binds");
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one request arrives");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                break;
            }
            head.push(byte[0]);
        }
        // Read the body too: closing a socket with unread bytes resets the
        // connection on Windows and drops the reply the client has not read.
        let head_text = String::from_utf8_lossy(&head).to_lowercase();
        let length = head_text
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let mut body = vec![0u8; length];
        let _ = stream.read_exact(&mut body);
        if stall {
            thread::sleep(Duration::from_millis(800));
        } else {
            let _ = stream.write_all(&reply);
        }
        String::from_utf8_lossy(&head).to_lowercase()
    });
    (base, server)
}

pub(crate) fn json(status: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}
