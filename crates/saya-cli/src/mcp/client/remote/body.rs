//! Reading the answer to one POST: a JSON body or an event stream, bounded as
//! it arrives.
//!
//! The declared length is checked first and every decoded chunk against a
//! running total, so a server that streams forever, or a compressed body that
//! inflates, costs the cap and no more. A frame counts as the answer only if it
//! is a *response* carrying our id: a server may send its own requests and
//! notifications on a stream, and one of them may reuse the id.

use reqwest::Response;
use serde_json::Value;

use super::sse::SseParser;
use crate::mcp::client::bounds::{MAX_FRAME_BYTES, MAX_REMOTE_RESPONSE_BYTES, MAX_SKIPPED_FRAMES};

/// A transport failure as a fixed phrase: the error's own text would name the
/// URL, and a URL may carry a query.
pub(super) fn describe(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "the server did not answer in time"
    } else if error.is_connect() {
        "could not connect to the server"
    } else if error.is_redirect() {
        "the server redirected too many times"
    } else {
        "the request to the server failed"
    }
    .to_owned()
}

/// Whether `value` is a response (not a request or notification) to `id`.
/// A server may send its own requests on a stream, and one may reuse our id.
fn answers(value: &Value, id: u64) -> bool {
    value.is_object()
        && value.get("method").is_none()
        && (value.get("result").is_some() || value.get("error").is_some())
        && value.get("id").and_then(Value::as_u64) == Some(id)
}

pub(super) async fn read_json(mut response: Response, id: u64) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_FRAME_BYTES as u64)
    {
        return Err(format!(
            "the server sent a frame longer than {MAX_FRAME_BYTES} bytes"
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| describe(&error))? {
        if body.len() + chunk.len() > MAX_FRAME_BYTES {
            return Err(format!(
                "the server sent a frame longer than {MAX_FRAME_BYTES} bytes"
            ));
        }
        body.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&body)
        .map_err(|_| "the server's reply was not a protocol message".to_owned())?;
    match value {
        Value::Array(items) => items
            .into_iter()
            .find(|item| answers(item, id))
            .and_then(|item| serde_json::to_vec(&item).ok())
            .ok_or_else(|| "the server sent no reply to this request".to_owned()),
        other if answers(&other, id) => Ok(body),
        _ => Err("the server sent no reply to this request".to_owned()),
    }
}

pub(super) async fn read_stream(mut response: Response, id: u64) -> Result<Vec<u8>, String> {
    let mut parser = SseParser::new(MAX_FRAME_BYTES);
    let mut total = 0usize;
    let mut skipped = 0usize;
    let oversized = || format!("the server sent a frame longer than {MAX_FRAME_BYTES} bytes");
    loop {
        let chunk = response.chunk().await.map_err(|error| describe(&error))?;
        let events = match &chunk {
            Some(chunk) => {
                total += chunk.len();
                if total > MAX_REMOTE_RESPONSE_BYTES {
                    return Err(format!(
                        "the server's response was longer than {MAX_REMOTE_RESPONSE_BYTES} bytes"
                    ));
                }
                parser.push(chunk).map_err(|_| oversized())?
            }
            None => parser.finish().map_err(|_| oversized())?,
        };
        for event in events {
            match serde_json::from_slice::<Value>(&event) {
                Ok(value) if answers(&value, id) => return Ok(event),
                Ok(_) => {
                    skipped += 1;
                    if skipped > MAX_SKIPPED_FRAMES {
                        return Err("the server sent no reply, only other messages".to_owned());
                    }
                }
                Err(_) => return Err("the server's reply was not a protocol message".to_owned()),
            }
        }
        if chunk.is_none() {
            return Err("the server's response ended without an answer".to_owned());
        }
    }
}
