/// Reads one HTTP request from the mock's accepted connection to completion:
/// the headers, then exactly the `Content-Length` body bytes. Copied from
/// `tests/correctness/common.rs`.
fn drain_request(stream: &mut std::net::TcpStream) -> String {
    let (mut buffer, mut chunk) = (Vec::new(), [0_u8; 8192]);
    loop {
        let head = buffer.windows(4).position(|window| window == b"\r\n\r\n");
        if let Some(head) = head {
            let length = String::from_utf8_lossy(&buffer[..head])
                .lines()
                .find_map(|line| match line.split_once(':') {
                    Some((name, value)) if name.eq_ignore_ascii_case("content-length") => {
                        value.trim().parse::<usize>().ok()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            if buffer.len() >= head + 4 + length {
                return String::from_utf8_lossy(&buffer).into_owned();
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return String::from_utf8_lossy(&buffer).into_owned(),
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
        }
    }
}

/// A scripted OpenAI-compatible provider: one SSE body per connection in
/// script order (then the text fallback), capturing every request body. The
/// thread runs until `join` raises the stop flag (after the child exited), so
/// no timing assumption about child startup or round latency exists.
struct MockProvider {
    address: String,
    bodies: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

fn spawn_mock(responses: Vec<String>) -> MockProvider {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&bodies);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let mut script = responses.into_iter();
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    let request = drain_request(&mut stream);
                    captured.lock().unwrap().push(request);
                    let body = script.next().unwrap_or_else(|| text_body(FALLBACK_TEXT));
                    write_response(&mut stream, &body);
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if stopped.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("mock accept failed: {error}"),
            }
        }
    });
    MockProvider {
        address,
        bodies,
        stop,
        handle: Some(handle),
    }
}

fn write_response(stream: &mut std::net::TcpStream, body: &str) {
    use std::io::Write;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
    .unwrap();
    stream.flush().unwrap();
}

impl MockProvider {
    fn address(&self) -> &str {
        &self.address
    }

    /// Captured request bodies, in script order.
    fn bodies(&self) -> Vec<String> {
        self.bodies.lock().unwrap().clone()
    }

    /// Stops the mock once the child has exited and joins its thread. The
    /// child is synchronous with the mock, so every request was already
    /// captured when this is called.
    fn join(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

/// One SSE `data:` frame carrying a single tool call. Bodies are built with
/// `serde_json`, never by hand-escaping.
fn tool_call_body(call_id: &str, name: &str, args: serde_json::Value) -> String {
    let chunk = serde_json::json!({
        "choices": [{
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": call_id,
                    "function": {
                        "name": name,
                        "arguments": serde_json::to_string(&args).unwrap(),
                    },
                }],
            },
        }],
    });
    format!("data: {chunk}\n\ndata: [DONE]\n\n")
}

/// One SSE `data:` frame carrying a plain-text final answer.
fn text_body(text: &str) -> String {
    let chunk = serde_json::json!({
        "choices": [{
            "delta": { "content": text },
        }],
    });
    format!("data: {chunk}\n\ndata: [DONE]\n\n")
}

/// One SSE `data:` frame carrying the provider's output-token truncation
/// signal: `finish_reason: "length"`, which the OpenAI wire maps to the
/// typed `OutputTruncated` error the continuation ceiling bounds.
fn truncated_body() -> String {
    let chunk = serde_json::json!({
        "choices": [{
            "delta": { "content": "a partial answer that never completes" },
            "finish_reason": "length",
        }],
    });
    format!("data: {chunk}\n\ndata: [DONE]\n\n")
}
