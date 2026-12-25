//! The id of a request too long to read, found as the line streams past.

use serde_json::{Value, json};

use super::oversize::IdScan;

fn request_id(line: &[u8]) -> Option<Value> {
    let mut scan = IdScan::default();
    scan.feed(line);
    scan.finish()
}

#[test]
fn a_request_names_itself_wherever_its_id_stands() {
    for (line, id) in [
        (
            r#"{"jsonrpc":"2.0","id":7,"method":"session/prompt","params":{"a":1}}"#,
            json!(7),
        ),
        (r#"{"params":{"a":[{"id":1}],"b":"}"},"id":5}"#, json!(5)),
        (
            r#"  { "method" : "x" , "params" : [1,{}] , "id" : -3 }  "#,
            json!(-3),
        ),
        (
            r#"{"params":"a \" , \"id\":9 }","id":"a-\"b","method":"x"}"#,
            json!("a-\"b"),
        ),
        (r#"{"params":{},"\u0069d":4}"#, json!(4)),
    ] {
        assert_eq!(request_id(line.as_bytes()), Some(id), "{line}");
    }
}

/// No id is better than a wrong one: an answer under another request's id
/// would fail a request that was fine.
#[test]
fn what_does_not_plainly_name_a_request_names_none() {
    for line in [
        "",
        "xxxxxxxx",
        "[1]",
        r#"{"method":"x","params":{"id":5}}"#,
        r#"{"params":{"a":1},"id":5"#,
        r#"{"method":"x","params":{"t":"a","id":5}"#,
        r#"{"params":"unfinished,"id":5}"#,
        r#"{"id":5,"result":{}}"#,
        r#"{"error":{},"id":5}"#,
        r#"{"id":null,"method":"x"}"#,
        r#"{"id":{"n":1},"method":"x"}"#,
        r#"{"id":5}{"id":6}"#,
        r#"{"id":5,} trailing"#,
        r#"{"id":12abc}"#,
    ] {
        assert_eq!(request_id(line.as_bytes()), None, "{line}");
    }
}

/// The line arrives in pieces, cut anywhere.
#[test]
fn a_line_fed_a_byte_at_a_time_reads_the_same() {
    let mut scan = IdScan::default();
    for byte in br#"{"params":{"a":"\\"},"id":"q\"w"}"# {
        scan.feed(std::slice::from_ref(byte));
    }
    assert_eq!(scan.finish(), Some(json!("q\"w")));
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
    let head = format!(r#"{{"id":"{}","method":"x"}}"#, "a".repeat(500));
    assert_eq!(request_id(head.as_bytes()), None);
}
