use serde_json::{Value, json};

use super::oversize::OVERSIZE_HEAD;
use super::wire::{Inbound, LineReader, Next, Rejected, parse};

fn text(value: Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

#[test]
fn a_request_has_an_id_and_a_method() {
    let frame = parse(&text(
        json!({"jsonrpc":"2.0","id":4,"method":"initialize","params":{"a":1}}),
    ));
    assert_eq!(
        frame,
        Ok(Inbound::Request {
            id: json!(4),
            method: "initialize".into(),
            params: json!({"a":1}),
        })
    );
}

#[test]
fn a_notification_has_no_id() {
    let frame = parse(&text(json!({"jsonrpc":"2.0","method":"session/cancel"})));
    assert_eq!(
        frame,
        Ok(Inbound::Notification {
            method: "session/cancel".into(),
            params: Value::Null,
        })
    );
}

#[test]
fn a_response_carries_a_result_or_an_error() {
    let ok = parse(&text(json!({"jsonrpc":"2.0","id":"a","result":{"x":1}})));
    assert_eq!(
        ok,
        Ok(Inbound::Response {
            id: json!("a"),
            outcome: Ok(json!({"x":1}))
        })
    );
    let bad = parse(&text(
        json!({"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"m"}}),
    ));
    assert!(matches!(
        bad,
        Ok(Inbound::Response { outcome: Err(ref error), .. }) if error.code == -32601
    ));
}

#[test]
fn text_that_is_not_json_is_a_parse_error() {
    assert_eq!(parse(b"{nope"), Err(Rejected::Parse));
}

#[test]
fn json_that_is_not_a_frame_is_invalid_and_keeps_its_id() {
    assert_eq!(parse(b"[1,2]"), Err(Rejected::Invalid(Value::Null)));
    assert_eq!(parse(br#"{"id":9}"#), Err(Rejected::Invalid(json!(9))));
    assert_eq!(
        parse(br#"{"jsonrpc":"1.0","id":9,"method":"x"}"#),
        Err(Rejected::Invalid(json!(9)))
    );
    assert_eq!(
        parse(br#"{"jsonrpc":"2.0","id":{"a":1},"method":"x"}"#),
        Err(Rejected::Invalid(Value::Null))
    );
}

#[tokio::test]
async fn an_oversize_line_is_dropped_whole_and_the_next_line_still_reads() {
    let mut input = Vec::new();
    input.extend_from_slice(b"short\n");
    input.extend(std::iter::repeat_n(b'x', 20_000));
    input.extend_from_slice(b"\nafter\ntrailing fragment");
    let mut reader = LineReader::with_cap(&input[..], 100);
    assert_eq!(reader.next().await.unwrap(), Next::Line(b"short".to_vec()));
    assert!(matches!(reader.next().await.unwrap(), Next::Oversize(_)));
    assert_eq!(reader.next().await.unwrap(), Next::Line(b"after".to_vec()));
    assert_eq!(reader.next().await.unwrap(), Next::Eof);
}

#[tokio::test]
async fn an_oversize_line_keeps_only_its_start_however_it_arrives() {
    for before in [0usize, 50, 9_000] {
        let mut input = b"{\"id\":7,\"method\":\"x\",\"p\":\"".to_vec();
        input.extend(std::iter::repeat_n(b'y', before + 40_000));
        input.extend_from_slice(b"\n");
        let mut reader = LineReader::with_cap(&input[..], 100);
        let Next::Oversize(head) = reader.next().await.unwrap() else {
            panic!("not oversize");
        };
        assert_eq!(head, input[..OVERSIZE_HEAD].to_vec());
    }
}
