//! Hand-built AWS event-stream frames for tests: the prelude, typed headers,
//! payload and both CRC32s, written byte by byte so no test depends on the
//! decoder it checks. Included by path from the loopback integration tests,
//! none of which uses every helper.
#![allow(dead_code)]

/// A header value of each type the format defines.
pub enum Header<'a> {
    True(&'a str),
    False(&'a str),
    Byte(&'a str, u8),
    Short(&'a str, i16),
    Int(&'a str, i32),
    Long(&'a str, i64),
    Bytes(&'a str, &'a [u8]),
    Text(&'a str, &'a str),
    Timestamp(&'a str, i64),
    Uuid(&'a str, [u8; 16]),
    /// A type byte the format does not define, with a one-byte value.
    Undefined(&'a str, u8),
}

fn header_bytes(header: &Header<'_>) -> Vec<u8> {
    let (name, kind, value): (&str, u8, Vec<u8>) = match header {
        Header::True(n) => (n, 0, vec![]),
        Header::False(n) => (n, 1, vec![]),
        Header::Byte(n, v) => (n, 2, vec![*v]),
        Header::Short(n, v) => (n, 3, v.to_be_bytes().to_vec()),
        Header::Int(n, v) => (n, 4, v.to_be_bytes().to_vec()),
        Header::Long(n, v) => (n, 5, v.to_be_bytes().to_vec()),
        Header::Bytes(n, v) => (n, 6, [&(v.len() as u16).to_be_bytes()[..], v].concat()),
        Header::Text(n, v) => (
            n,
            7,
            [&(v.len() as u16).to_be_bytes()[..], v.as_bytes()].concat(),
        ),
        Header::Timestamp(n, v) => (n, 8, v.to_be_bytes().to_vec()),
        Header::Uuid(n, v) => (n, 9, v.to_vec()),
        Header::Undefined(n, v) => (n, 42, vec![*v]),
    };
    let mut out = vec![name.len() as u8];
    out.extend_from_slice(name.as_bytes());
    out.push(kind);
    out.extend_from_slice(&value);
    out
}

/// One complete frame with valid CRCs.
pub fn frame(headers: &[Header<'_>], payload: &[u8]) -> Vec<u8> {
    let header_block: Vec<u8> = headers.iter().flat_map(header_bytes).collect();
    let total = 16 + header_block.len() + payload.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&(total as u32).to_be_bytes());
    out.extend_from_slice(&(header_block.len() as u32).to_be_bytes());
    out.extend_from_slice(&crc32fast::hash(&out).to_be_bytes());
    out.extend_from_slice(&header_block);
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc32fast::hash(&out).to_be_bytes());
    out
}

/// A ConverseStream event frame: `kind` is the `:event-type`.
pub fn event(kind: &str, json: &str) -> Vec<u8> {
    frame(
        &[
            Header::Text(":event-type", kind),
            Header::Text(":content-type", "application/json"),
            Header::Text(":message-type", "event"),
        ],
        json.as_bytes(),
    )
}

/// An exception frame: `kind` is the `:exception-type`.
pub fn exception(kind: &str, json: &str) -> Vec<u8> {
    frame(
        &[
            Header::Text(":exception-type", kind),
            Header::Text(":content-type", "application/json"),
            Header::Text(":message-type", "exception"),
        ],
        json.as_bytes(),
    )
}
