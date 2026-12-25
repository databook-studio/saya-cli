use serde_json::{Value, json};

use super::test_client::{bare_settings, run};
use super::wire::MAX_LINE;

#[tokio::test]
async fn initialize_answers_the_version_it_supports_whatever_the_client_offers() {
    let (_, answers) = run(bare_settings(), async |client| {
        let mut answers = Vec::new();
        for offered in [1, 7, 0] {
            answers.push(
                client
                    .call("initialize", json!({"protocolVersion": offered}))
                    .await,
            );
        }
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["result"]["protocolVersion"], 1, "{answer}");
    }
}

#[tokio::test]
async fn initialize_advertises_what_this_server_does_and_nothing_else() {
    let (_, answer) = run(bare_settings(), async |client| client.initialize().await).await;
    let result = &answer["result"];
    let caps = &result["agentCapabilities"];
    assert_eq!(caps["loadSession"], true);
    assert_eq!(
        caps["mcpCapabilities"],
        json!({"http": false, "sse": false})
    );
    assert_eq!(caps["promptCapabilities"]["audio"], false);
    assert_eq!(result["authMethods"], json!([]));
    assert_eq!(result["agentInfo"]["name"], "saya");
    assert!(result["agentInfo"]["version"].is_string());
}

#[tokio::test]
async fn initialize_without_a_version_is_invalid_params() {
    let (_, answer) = run(bare_settings(), async |client| {
        client.call("initialize", json!({})).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602);
}

#[tokio::test]
async fn a_line_that_is_not_json_is_answered_and_the_connection_continues() {
    let (_, (parse, after)) = run(bare_settings(), async |client| {
        client.send_raw("{not json\n").await;
        let parse = client.answer().await;
        (parse, client.initialize().await)
    })
    .await;
    assert_eq!(parse["error"]["code"], -32700);
    assert_eq!(parse["id"], Value::Null);
    assert_eq!(after["result"]["protocolVersion"], 1);
}

#[tokio::test]
async fn json_that_is_not_a_request_is_an_invalid_request_under_its_id() {
    let (_, answer) = run(bare_settings(), async |client| {
        client.send(json!({"id": 3})).await;
        client.answer().await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32600);
    assert_eq!(answer["id"], 3);
}

#[tokio::test]
async fn an_unknown_request_is_method_not_found_and_an_unknown_notification_is_silent() {
    let (_, (answer, notes)) = run(bare_settings(), async |client| {
        client.notify("editor/unknown", json!({})).await;
        let answer = client.call("editor/unknown", json!({})).await;
        (answer, client.notes.clone())
    })
    .await;
    assert_eq!(answer["error"]["code"], -32601);
    assert_eq!(answer["id"], 1);
    assert!(notes.is_empty(), "a notification was answered: {notes:?}");
}

#[tokio::test]
async fn an_oversize_line_is_refused_and_the_connection_continues() {
    let (_, (refused, after)) = run(bare_settings(), async |client| {
        let line = format!("{}\n", "x".repeat(MAX_LINE + 10));
        client.send_raw(&line).await;
        let refused = client.answer().await;
        (refused, client.initialize().await)
    })
    .await;
    assert_eq!(refused["error"]["code"], -32600);
    assert_eq!(refused["id"], Value::Null);
    assert_eq!(after["result"]["protocolVersion"], 1);
}

#[tokio::test]
async fn an_oversize_request_is_refused_under_its_own_id() {
    let (_, (refused, after)) = run(bare_settings(), async |client| {
        let line = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":41,\"method\":\"session/prompt\",\"params\":\"{}\"}}\n",
            "x".repeat(MAX_LINE)
        );
        client.send_raw(&line).await;
        let refused = client.answer().await;
        (refused, client.initialize().await)
    })
    .await;
    assert_eq!(refused["error"]["code"], -32600);
    assert_eq!(refused["id"], 41);
    assert_eq!(after["result"]["protocolVersion"], 1);
}

#[tokio::test]
async fn initialize_states_the_longest_request_it_reads() {
    let (_, answer) = run(bare_settings(), async |client| client.initialize().await).await;
    let stated = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["maxRequestBytes"];
    assert_eq!(stated.as_u64(), Some(20 * 1024 * 1024));
    assert_eq!(MAX_LINE, 20 * 1024 * 1024);
    // One picture's bound, so a host can shrink one before sending it.
    let picture = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["maxImageBytes"];
    assert_eq!(picture, 3 * 1024 * 1024, "{answer}");
}

#[tokio::test]
async fn every_line_on_stdout_is_a_protocol_frame() {
    // `frame` asserts each line parses as a JSON-RPC 2.0 frame.
    let (_, answers) = run(bare_settings(), async |client| {
        client.send_raw("garbage\n").await;
        client.send(json!([1])).await;
        client
            .send(json!({"jsonrpc":"2.0","id":8,"method":"nope"}))
            .await;
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push(client.frame().await.expect("a frame"));
        }
        frames
    })
    .await;
    assert_eq!(answers.len(), 3);
    assert!(answers.iter().all(|frame| frame.get("error").is_some()));
}

#[tokio::test]
async fn end_of_input_exits_zero() {
    let (code, ()) = run(bare_settings(), async |_| {}).await;
    assert_eq!(code, 0);
    let (code, ()) = run(bare_settings(), async |client| {
        client.send_raw(r#"{"jsonrpc":"2.0","id":1,"meth"#).await;
    })
    .await;
    assert_eq!(code, 0, "a trailing fragment is dropped, not an error");
}
