//! The id of a request too long to read, from its first bytes.

use serde_json::{Value, json};

use super::oversize::request_id;

#[test]
fn a_request_cut_short_still_names_itself() {
    for (head, id) in [
        (
            r#"{"jsonrpc":"2.0","id":7,"method":"session/prompt","params":{"a":"#,
            json!(7),
        ),
        (
            r#"{"jsonrpc":"2.0","id":"a-\"b","method":"x","p"#,
            json!("a-\"b"),
        ),
        (
            r#"  { "method" : "x" , "id" : -3 , "params" : [1"#,
            json!(-3),
        ),
        (
            r#"{"jsonrpc":"2.0","id":9,"params":{"data":"AAAA"#,
            json!(9),
        ),
    ] {
        assert_eq!(request_id(head.as_bytes()), Some(id), "{head}");
    }
}

/// No id is better than a wrong one: an answer under another request's id
/// would fail a request that was fine.
#[test]
fn what_does_not_plainly_name_a_request_names_none() {
    for head in [
        "",
        "xxxxxxxx",
        "[",
        r#"{"jsonrpc":"2.0","method":"x","params":{"id":5,"a":"#,
        r#"{"jsonrpc":"2.0","params":{"a":1},"id":5,"#,
        r#"{"jsonrpc":"2.0","id":5,"result":{"a":"#,
        r#"{"jsonrpc":"2.0","id":5,"error":{"a":"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"x","#,
        r#"{"jsonrpc":"2.0","id":{"n":1},"method":"x","#,
        r#"{"jsonrpc":"2.0","id":12"#,
        r#"{"jsonrpc":"2.0","id":"unfinished"#,
        r#"{"jsonrpc":"2.0","note":"id\":5,"#,
    ] {
        assert_eq!(request_id(head.as_bytes()), None, "{head}");
    }
}

/// Any bytes at all, cut anywhere: an answer or none, never a panic.
#[test]
fn every_prefix_and_every_byte_is_read_without_panicking() {
    let line = "{\"jsonrpc\":\"2.0\",\"id\":\"é\\u00e9\",\"method\":\"é\",\"p\":[{}]}".as_bytes();
    for end in 0..=line.len() {
        let _ = request_id(&line[..end]);
        for byte in [0, b'"', b'\\', b'{', 0xff] {
            let mut bent = line[..end].to_vec();
            bent.push(byte);
            let _: Option<Value> = request_id(&bent);
        }
    }
}

#[test]
fn an_id_longer_than_a_frame_should_need_is_not_echoed() {
    let head = format!(r#"{{"id":"{}","method":"x","#, "a".repeat(500));
    assert_eq!(request_id(head.as_bytes()), None);
}
