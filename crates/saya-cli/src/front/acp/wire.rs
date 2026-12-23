//! JSON-RPC 2.0 over newline-delimited stdio: the bounded line reader, the
//! inbound frame classifier and the outbound frame encoders.
//!
//! Nothing here knows a method name. A frame is a request (id and method), a
//! notification (method, no id) or a response (id and a result or an error);
//! anything else is rejected with the id it carried, when it carried one.

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt};

/// The largest inbound line, newline excluded. A longer line is discarded as
/// it streams in (never buffered past this) and answered with `-32600`.
pub(crate) const MAX_LINE: usize = 1024 * 1024;

pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const INVALID_PARAMS: i64 = -32602;
pub(crate) const INTERNAL_ERROR: i64 = -32603;
/// The schema's "resource not found": a session that is not open (never was,
/// or was closed).
pub(crate) const RESOURCE_NOT_FOUND: i64 = -32002;
/// A prompt is already running on the session. The schema reserves `-32000`
/// for authentication, so this server-defined code is the next one down.
pub(crate) const BUSY: i64 = -32001;

const READ_CHUNK: usize = 8192;

/// What the reader found next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Line(Vec<u8>),
    /// A line over the cap, discarded unread to its newline.
    Oversize,
    Eof,
}

/// Assembles stdin bytes into lines under [`MAX_LINE`]: memory stays at the cap
/// plus one fixed read buffer whatever the peer sends.
pub(crate) struct LineReader<R> {
    reader: R,
    chunk: Box<[u8; READ_CHUNK]>,
    start: usize,
    end: usize,
    line: Vec<u8>,
    discarding: bool,
    cap: usize,
}

impl<R: AsyncRead + Unpin> LineReader<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self::with_cap(reader, MAX_LINE)
    }

    pub(crate) fn with_cap(reader: R, cap: usize) -> Self {
        Self {
            reader,
            chunk: Box::new([0; READ_CHUNK]),
            start: 0,
            end: 0,
            line: Vec::new(),
            discarding: false,
            cap,
        }
    }

    /// The next completed line. A line still open at end of input is dropped:
    /// a trailing fragment is not a request.
    pub(crate) async fn next(&mut self) -> std::io::Result<Next> {
        loop {
            if self.start == self.end {
                let read = self.reader.read(&mut self.chunk[..]).await?;
                if read == 0 {
                    return Ok(Next::Eof);
                }
                self.start = 0;
                self.end = read;
            }
            let (start, end) = (self.start, self.end);
            match self.chunk[start..end]
                .iter()
                .position(|byte| *byte == b'\n')
            {
                Some(offset) => {
                    self.start = start + offset + 1;
                    let piece = &self.chunk[start..start + offset];
                    if self.discarding || self.line.len() + piece.len() > self.cap {
                        self.discarding = false;
                        self.line.clear();
                        return Ok(Next::Oversize);
                    }
                    self.line.extend_from_slice(piece);
                    return Ok(Next::Line(std::mem::take(&mut self.line)));
                }
                None => {
                    self.start = end;
                    if !self.discarding {
                        if self.line.len() + (end - start) > self.cap {
                            self.line.clear();
                            self.discarding = true;
                        } else {
                            self.line.extend_from_slice(&self.chunk[start..end]);
                        }
                    }
                }
            }
        }
    }
}

/// An error object, as it travels in either direction.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpcError {
    pub(crate) code: i64,
    pub(crate) message: String,
}

/// One classified inbound frame.
#[derive(Debug, PartialEq)]
pub(crate) enum Inbound {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    Response {
        id: Value,
        outcome: Result<Value, RpcError>,
    },
}

/// Why a line is not a frame, with the id to answer under.
#[derive(Debug, PartialEq)]
pub(crate) enum Rejected {
    /// Not JSON: `-32700`, id null.
    Parse,
    /// JSON that is not a JSON-RPC 2.0 frame: `-32600`.
    Invalid(Value),
}

/// Classifies one line (no newline).
pub(crate) fn parse(line: &[u8]) -> Result<Inbound, Rejected> {
    let value: Value = serde_json::from_slice(line).map_err(|_| Rejected::Parse)?;
    let Some(object) = value.as_object() else {
        return Err(Rejected::Invalid(Value::Null));
    };
    let id = object.get("id").filter(|id| !id.is_null()).cloned();
    let invalid = || Rejected::Invalid(id.clone().unwrap_or(Value::Null));
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(invalid());
    }
    if matches!(&id, Some(id) if !(id.is_string() || id.is_number())) {
        return Err(Rejected::Invalid(Value::Null));
    }
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    if let Some(method) = object.get("method") {
        let Some(method) = method.as_str() else {
            return Err(invalid());
        };
        let method = method.to_owned();
        return Ok(match id {
            Some(id) => Inbound::Request { id, method, params },
            None => Inbound::Notification { method, params },
        });
    }
    let Some(id) = id.clone() else {
        return Err(invalid());
    };
    if let Some(result) = object.get("result") {
        return Ok(Inbound::Response {
            id,
            outcome: Ok(result.clone()),
        });
    }
    match object.get("error").and_then(Value::as_object) {
        Some(error) => Ok(Inbound::Response {
            id,
            outcome: Err(RpcError {
                code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            }),
        }),
        None => Err(invalid()),
    }
}

/// One outbound line, newline included.
fn line(value: Value) -> String {
    let mut text = value.to_string();
    text.push('\n');
    text
}

pub(crate) fn response(id: &Value, result: Value) -> String {
    line(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub(crate) fn error(id: &Value, code: i64, message: &str) -> String {
    line(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    }))
}

/// An error that also names, for a program, why.
pub(crate) fn error_because(id: &Value, code: i64, message: &str, reason: &str) -> String {
    line(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message, "data": { "reason": reason } },
    }))
}

pub(crate) fn notification(method: &str, params: Value) -> String {
    line(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
}

pub(crate) fn request(id: &Value, method: &str, params: Value) -> String {
    line(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
}

/// An error frame that also names, in its `data`, the message the failed
/// prompt was recorded as.
pub(super) fn naming_message(frame: String, message_id: &str) -> String {
    let Ok(mut value) = serde_json::from_str::<Value>(&frame) else {
        return frame;
    };
    value["error"]["data"]["messageId"] = Value::from(message_id);
    line(value)
}
