//! The scripted provider's wire format: reading one HTTP request and writing
//! the OpenAI-compatible stream events a reply is made of.

use std::io::Read;
use std::net::TcpStream;

use super::Reply;

pub(super) fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..count]);
        assert!(bytes.len() <= 1024 * 1024, "bounded fixture request");
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&bytes[..index]);
            let line = header.lines().next().unwrap_or("").to_owned();
            let length = header
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                })
                .or_else(|| line.starts_with("GET ").then_some(0))?;
            if bytes.len() >= index + 4 + length {
                let body = String::from_utf8(bytes[index + 4..index + 4 + length].to_vec()).ok()?;
                return Some((line, body));
            }
        }
    }
}

pub(super) fn answer(text: &str) -> String {
    let delta = serde_json::json!({
        "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": "stop"}]
    });
    format!(
        "data: {delta}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 5}})
    )
}

/// The stream's events, one per piece: each is written on its own with a gap
/// after it, so a front that batches what arrives together sees separate chunks.
pub(super) fn answer_chunks(parts: &[&str]) -> Vec<String> {
    let mut pieces = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let finish = (index + 1 == parts.len()).then_some("stop");
        let delta = serde_json::json!({
            "choices": [{"index": 0, "delta": {"content": part}, "finish_reason": finish}]
        });
        pieces.push(format!("data: {delta}\n\n"));
    }
    let usage =
        serde_json::json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 5}});
    pieces.push(format!("data: {usage}\n\ndata: [DONE]\n\n"));
    pieces
}

/// One tool call as the OpenAI-compatible stream carries it: the arguments are
/// the serialized object the model sent.
pub(super) fn tool_call(id: &str, name: &str, arguments: &serde_json::Value) -> String {
    let delta = serde_json::json!({
        "choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "id": id, "type": "function",
            "function": {"name": name, "arguments": arguments.to_string()}}]},
            "finish_reason": "tool_calls"}]
    });
    format!(
        "data: {delta}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 5}})
    )
}

/// A text or tool-call reply as Ollama's `/api/chat` streams it.
pub(super) fn ollama(reply: Option<&Reply>, turn: usize) -> String {
    let message = match reply {
        Some(Reply::Call { name, arguments }) => serde_json::json!({"content": "", "tool_calls": [
            {"id": format!("call-{turn}"), "function": {"name": name, "arguments": arguments}}]}),
        Some(Reply::Text(text)) => serde_json::json!({"content": text}),
        _ => serde_json::json!({"content": format!("turn {turn} answered")}),
    };
    format!(
        "{}\n{}\n",
        serde_json::json!({"message": message, "done": false}),
        serde_json::json!({"done": true, "done_reason": "stop", "prompt_eval_count": 10, "eval_count": 5})
    )
}
