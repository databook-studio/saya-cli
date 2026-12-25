//! The id of a request too long to keep, found as the line streams past and is
//! thrown away, so its refusal reaches the caller that is waiting for it.
//!
//! Only strings and nesting are followed: an `id` is taken from the request's
//! own members and never from anything inside them, wherever it stands.

use serde_json::Value;

/// The longest key or id, as written, that is kept.
const MAX_TOKEN: usize = 128;

/// Where the request's own object is.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum At {
    #[default]
    Start,
    Key,
    Colon,
    Value,
    Comma,
    Closed,
    /// Not a line an id can be trusted from.
    Broken,
}

/// Constant memory whatever the line holds.
#[derive(Default)]
pub(super) struct IdScan {
    at: At,
    depth: usize,
    in_string: bool,
    escaped: bool,
    /// The key or value of the request's own object being read.
    token: Vec<u8>,
    literal: bool,
    key_is_id: bool,
    response: bool,
    id: Option<Value>,
}

impl IdScan {
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.at == At::Broken {
                return;
            }
            self.byte(byte);
        }
    }

    /// The id, when the line closed as one object that is a request.
    pub(super) fn finish(self) -> Option<Value> {
        (self.at == At::Closed && !self.response)
            .then_some(self.id)
            .flatten()
    }

    fn byte(&mut self, byte: u8) {
        if self.in_string {
            self.keep(byte);
            if self.escaped {
                self.escaped = false;
            } else if byte == b'\\' {
                self.escaped = true;
            } else if byte == b'"' {
                self.in_string = false;
                if self.depth == 1 {
                    self.end_token();
                }
            }
            return;
        }
        if self.literal {
            if !matches!(byte, b',' | b'}' | b' ' | b'\t' | b'\r') {
                return self.keep(byte);
            }
            self.literal = false;
            self.end_token();
        }
        match byte {
            b' ' | b'\t' | b'\r' => {}
            b'"' => {
                self.expect(self.depth > 1 || matches!(self.at, At::Key | At::Value));
                self.in_string = true;
                self.token.clear();
                self.keep(byte);
            }
            b'{' | b'[' => self.open(byte),
            b'}' | b']' => self.close(byte),
            b',' if self.depth == 1 => self.step(At::Comma, At::Key),
            b':' if self.depth == 1 => self.step(At::Colon, At::Value),
            b',' | b':' => self.expect(self.depth > 1),
            _ if self.depth == 1 => {
                self.expect(self.at == At::Value);
                self.literal = true;
                self.token.clear();
                self.keep(byte);
            }
            _ => self.expect(self.depth > 1),
        }
    }

    fn open(&mut self, byte: u8) {
        if self.depth == 0 {
            self.expect(self.at == At::Start && byte == b'{');
            self.step(At::Start, At::Key);
        } else if self.depth == 1 {
            // A nested value: an `id` of this shape names nothing.
            if self.key_is_id {
                self.id = None;
            }
            self.step(At::Value, At::Comma);
        }
        self.depth = self.depth.saturating_add(1);
    }

    fn close(&mut self, byte: u8) {
        let Some(depth) = self.depth.checked_sub(1) else {
            return self.expect(false);
        };
        self.depth = depth;
        if depth == 0 {
            self.expect(byte == b'}' && matches!(self.at, At::Key | At::Comma));
            if self.at != At::Broken {
                self.at = At::Closed;
            }
        }
    }

    /// Keeps a byte of the request's own key or value, to a bound.
    fn keep(&mut self, byte: u8) {
        if self.depth == 1 && self.token.len() <= MAX_TOKEN {
            self.token.push(byte);
        }
    }

    fn end_token(&mut self) {
        let whole = (self.token.len() <= MAX_TOKEN).then_some(self.token.as_slice());
        match self.at {
            At::Key => {
                let key = whole.and_then(|key| serde_json::from_slice::<String>(key).ok());
                let key = key.as_deref();
                self.key_is_id = key == Some("id");
                self.response |= matches!(key, Some("result" | "error"));
                self.at = At::Colon;
            }
            At::Value => {
                if self.key_is_id {
                    let value = whole.and_then(|value| serde_json::from_slice::<Value>(value).ok());
                    self.id = value.filter(|value| value.is_string() || value.is_number());
                }
                self.at = At::Comma;
            }
            _ => self.at = At::Broken,
        }
    }

    fn expect(&mut self, held: bool) {
        if !held {
            self.at = At::Broken;
        }
    }

    fn step(&mut self, from: At, to: At) {
        self.at = if self.at == from { to } else { At::Broken };
    }
}
