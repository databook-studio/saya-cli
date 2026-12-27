//! A provider that prices every answer: each request is answered by the script,
//! told its number and its body, and reports the cost the script states.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

pub(super) enum Say {
    Text(&'static str),
    Call(&'static str, Value),
}

/// One answer and what the provider says it cost, in US dollars.
pub(super) type Answer = (Say, f64);

pub(super) struct Provider {
    pub(super) address: String,
    asked: Arc<AtomicUsize>,
}

impl Provider {
    pub(super) fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

pub(super) fn priced(answer: impl Fn(usize, &str) -> Answer + Send + Sync + 'static) -> Provider {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the provider binds");
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let (count, answer) = (Arc::clone(&asked), Arc::new(answer));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (count, answer) = (Arc::clone(&count), Arc::clone(&answer));
            // Helpers ask beside each other.
            thread::spawn(move || serve(stream, &count, answer.as_ref()));
        }
    });
    Provider { address, asked }
}

fn serve(mut stream: TcpStream, count: &AtomicUsize, answer: &dyn Fn(usize, &str) -> Answer) {
    let Some(body) = request(&mut stream) else {
        return;
    };
    let number = count.fetch_add(1, Ordering::SeqCst);
    let (say, cost) = answer(number, &body);
    let delta = match say {
        Say::Text(text) => json!({"content": text}),
        Say::Call(name, arguments) => json!({"tool_calls": [{
            "index": 0, "id": format!("call_{number}"),
            "function": {"name": name, "arguments": arguments.to_string()}
        }]}),
    };
    let chunk = json!({"choices": [{"delta": delta}]});
    let usage = json!({"choices": [], "usage": {
        "prompt_tokens": 10, "completion_tokens": 5, "cost": cost}});
    let body = format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\n\
         Connection: close\r\n\r\n{body}",
        body.len(),
    );
    let _ = stream.flush();
}

fn request(stream: &mut TcpStream) -> Option<String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let (mut raw, mut buffer) = (Vec::new(), [0_u8; 8192]);
    loop {
        let size = stream.read(&mut buffer).ok().filter(|size| *size > 0)?;
        raw.extend_from_slice(&buffer[..size]);
        let Some(end) = raw.windows(4).position(|at| at == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .and_then(|length| length.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if raw.len() >= end + 4 + length {
            return Some(String::from_utf8_lossy(&raw[end + 4..]).into_owned());
        }
    }
}
