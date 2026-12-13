//! Built-in slash commands over the protocol: the ones that need no terminal
//! run through the operations the other fronts run, the rest are refused in
//! words, and none of them is ever sent to the model as text.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

/// What the agent said since `from`, joined.
fn said(notes: &[Value], from: usize) -> String {
    notes[from..]
        .iter()
        .map(|note| &note["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "agent_message_chunk")
        .filter_map(|update| update["content"]["text"].as_str())
        .collect()
}

/// Runs `line` as a prompt: the answer, and what the agent said for it.
async fn slash(client: &mut Client, id: &str, line: &str) -> (Value, String) {
    let from = client.notes.len();
    let answer = client.call("session/prompt", prompt(id, line)).await;
    let text = said(&client.notes, from);
    (answer, text)
}

#[tokio::test]
async fn help_runs_without_a_turn_and_names_the_commands() {
    let rig = Rig::new("slash-help", vec![]);
    let (_, (answer, text)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        slash(client, &id, "/help").await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert!(
        text.contains("/model") && text.contains("/compact"),
        "{text}"
    );
    assert_eq!(rig.provider.arrived(), 0, "no request reached the model");
}

#[tokio::test]
async fn a_bare_model_lists_the_catalogue_and_a_named_one_is_checked_against_it() {
    let rig = Rig::new("slash-model", vec![Reply::Text("fine")]);
    let (_, (listed, refused, switched)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let listed = slash(client, &id, "/model").await;
        let refused = slash(client, &id, "/model no-such-model-anywhere").await;
        let switched = slash(client, &id, "/model gpt-4o").await;
        (listed, refused, switched)
    })
    .await;
    assert!(
        listed.1.contains("Choose one with `/model <name>`"),
        "{}",
        listed.1
    );
    assert!(
        refused.1.to_lowercase().contains("not") && refused.1.contains("no-such-model-anywhere"),
        "{}",
        refused.1
    );
    assert!(switched.1.contains("gpt-4o"), "{}", switched.1);
    assert_eq!(rig.provider.arrived(), 0);
}

#[tokio::test]
async fn compact_and_clear_run_on_the_live_session() {
    let rig = Rig::new("slash-roll", vec![Reply::Text("one"), Reply::Text("two")]);
    let (_, (compact, clear, after)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let compact = slash(client, &id, "/compact").await;
        client
            .call("session/prompt", prompt(&id, "remember the owl"))
            .await;
        let clear = slash(client, &id, "/clear").await;
        let after = client.call("session/prompt", prompt(&id, "second")).await;
        (compact, clear, after)
    })
    .await;
    assert_eq!(
        compact.0["result"]["stopReason"], "end_turn",
        "{:?}",
        compact.0
    );
    assert!(!compact.1.is_empty(), "compact says what it did");
    assert_eq!(clear.0["result"]["stopReason"], "end_turn", "{:?}", clear.0);
    assert_eq!(after["result"]["stopReason"], "end_turn", "{after}");
    let bodies = rig.provider.bodies();
    assert!(
        !bodies.last().unwrap().contains("remember the owl"),
        "a cleared conversation is not replayed"
    );
}

#[tokio::test]
async fn mode_through_a_slash_line_is_the_one_mode_switch() {
    let rig = Rig::new("slash-mode", vec![]);
    let (_, (said_text, notes)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let (_, text) = slash(client, &id, "/mode read-only").await;
        (text, client.notes.clone())
    })
    .await;
    assert!(
        said_text.to_lowercase().contains("read-only"),
        "{said_text}"
    );
    assert!(
        notes.iter().any(
            |n| n["params"]["update"]["sessionUpdate"] == "current_mode_update"
                && n["params"]["update"]["currentModeId"] == "read-only"
        ),
        "{notes:?}"
    );
}

#[tokio::test]
async fn bypass_is_refused_over_a_slash_line() {
    let rig = Rig::new("slash-bypass", vec![]);
    let (_, (text, notes)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let (_, text) = slash(client, &id, "/mode bypass").await;
        (text, client.notes.clone())
    })
    .await;
    assert!(!text.is_empty(), "the refusal is said");
    assert!(
        !notes
            .iter()
            .any(|n| n["params"]["update"]["currentModeId"] == "bypass"),
        "{notes:?}"
    );
    assert_eq!(rig.provider.arrived(), 0);
}

#[tokio::test]
async fn a_command_that_needs_a_terminal_is_refused_in_words_not_sent_to_the_model() {
    let rig = Rig::new("slash-refused", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let mut answers = Vec::new();
        for line in ["/setup", "/exit", "/no-such-command"] {
            answers.push(slash(client, &id, line).await);
        }
        answers
    })
    .await;
    for (answer, text) in &answers {
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        assert!(!text.is_empty());
    }
    assert!(answers[0].1.contains("terminal"), "{}", answers[0].1);
    assert_eq!(rig.provider.arrived(), 0, "nothing reached the model");
}

#[tokio::test]
async fn the_available_commands_list_the_built_ins_that_run_and_not_the_ones_that_do_not() {
    let rig = Rig::new("slash-listed", vec![]);
    let (_, notes) = run(rig.settings("coding"), async |client| {
        open(client, &rig).await;
        client.notes_until(1).await.to_vec()
    })
    .await;
    let update = notes
        .iter()
        .map(|n| &n["params"]["update"])
        .find(|u| u["sessionUpdate"] == "available_commands_update")
        .expect("the commands are announced");
    let names: Vec<&str> = update["availableCommands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    for wanted in ["help", "model", "compact", "clear", "mode", "usage"] {
        assert!(names.contains(&wanted), "{wanted} in {names:?}");
    }
    assert!(!names.contains(&"setup"), "{names:?}");
    assert!(
        update["availableCommands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["description"].as_str().is_some_and(|d| !d.is_empty()))
    );
}

#[tokio::test]
async fn a_built_in_is_refused_while_a_prompt_runs() {
    let rig = Rig::new("slash-busy", vec![Reply::Text("slow")]);
    rig.provider.hold_first();
    let (_, busy) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":90,"method":"session/prompt","params":prompt(&id, "go")}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let busy = client.call("session/prompt", prompt(&id, "/clear")).await;
        client.notify("session/cancel", json!({"sessionId": id})).await;
        let _ = client.answer().await;
        rig.provider.release();
        busy
    })
    .await;
    assert_eq!(busy["error"]["code"], -32001, "{busy}");
}

#[tokio::test]
async fn usage_reads_the_sessions_own_figures() {
    let rig = Rig::new("slash-usage", vec![Reply::Text("one")]);
    let (_, (_, text)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "first")).await;
        slash(client, &id, "/usage").await
    })
    .await;
    assert!(text.to_lowercase().contains("token"), "{text}");
}

#[tokio::test]
async fn a_built_in_with_a_link_says_the_attachment_was_not_used() {
    let rig = Rig::new("slash-attach", vec![]);
    std::fs::write(rig.folder.join("notes.txt"), "x").unwrap();
    let link = json!({"type": "resource_link", "name": "notes",
        "uri": format!("file://{}", rig.folder.join("notes.txt").display())});
    let (_, (answer, text)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let from = client.notes.len();
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "/help"}, link]});
        let answer = client.call("session/prompt", params).await;
        (answer, said(&client.notes, from))
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert!(
        text.contains("attachment") && text.contains("not used"),
        "{text}"
    );
    assert!(text.contains("/model"), "the built-in still ran: {text}");
    assert_eq!(rig.provider.arrived(), 0);
}
