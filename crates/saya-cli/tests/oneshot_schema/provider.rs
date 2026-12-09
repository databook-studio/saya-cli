//! A scripted OpenAI-compatible provider that answers each accepted request
//! with the next text reply and records every request body it was sent.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// The provider's address and the request bodies it has received so far.
pub(super) struct Provider {
    pub address: String,
    pub bodies: Arc<Mutex<Vec<String>>>,
}

/// Serves one text reply per accepted request, in order, then stops.
pub(super) fn scripted(replies: Vec<&'static str>) -> Provider {
    let listener = TcpListener::bind("127.0.0.1:0").expect("scripted provider binds");
    let address = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&bodies);
    thread::spawn(move || {
        for reply in replies {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut buffer = [0_u8; 8192];
            let mut wanted = None;
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(size) => {
                        raw.extend_from_slice(&buffer[..size]);
                        if wanted.is_none()
                            && let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            let head = String::from_utf8_lossy(&raw[..end]);
                            wanted = head
                                .lines()
                                .find_map(|line| {
                                    line.strip_prefix("content-length: ")
                                        .or_else(|| line.strip_prefix("Content-Length: "))
                                })
                                .and_then(|value| value.trim().parse::<usize>().ok())
                                .map(|length| end + 4 + length);
                        }
                        if wanted.is_some_and(|wanted| raw.len() >= wanted) {
                            break;
                        }
                    }
                }
            }
            let start = raw
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map_or(0, |at| at + 4);
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&raw[start..]).into_owned());
            let chunk = serde_json::json!({"choices": [{"delta": {"content": reply}}]});
            let usage = serde_json::json!({"choices": [], "usage": {
                "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}});
            let body = format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.flush();
        }
    });
    Provider { address, bodies }
}
