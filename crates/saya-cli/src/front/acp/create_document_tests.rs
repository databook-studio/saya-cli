//! A new document over the protocol: when the tool is offered, what a person
//! is asked, what is written, and that it can be taken back.

use base64::Engine as _;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;
use crate::documents::reader::office::fixtures::{p, word};
use crate::documents::reader::read;

const TOOL: &str = "create_document";

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let params = json!({"cwd": rig.folder, "mcpServers": []});
    let opened = client.call("session/new", params).await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

async fn ask(client: &mut Client, session: &str, blocks: Value) -> Value {
    let params = json!({"sessionId": session, "prompt": blocks});
    client.call("session/prompt", params).await
}

fn words(text: &str) -> Value {
    json!([{"type": "text", "text": text}])
}

fn create(path: &str, content: &str) -> Reply {
    Reply::Call {
        name: TOOL,
        arguments: json!({"path": path, "content": content}),
    }
}

fn tools(body: &str) -> Vec<String> {
    let body: Value = serde_json::from_str(body).unwrap();
    let tools = body["tools"].as_array().unwrap().iter();
    tools
        .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn it_is_asked_for_shown_written_and_taken_back() {
    let content = "# Terms\n\n- one\n- **two**";
    let script = vec![create("terms.docx", content), Reply::Text("made it")];
    let rig = Rig::new("make-doc", script);
    let made = rig.folder.join("terms.docx");
    let (_, (answer, asked, back)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig).await;
        let answer = ask(client, &id, words("write our terms as a Word document")).await;
        eprintln!(
            "BODY {}",
            rig.provider
                .bodies()
                .last()
                .unwrap()
                .split("\"messages\"")
                .last()
                .unwrap()
        );
        let page = read(std::fs::read(&made).unwrap()).unwrap().pages;
        assert_eq!(page, ["# Terms\n- one\n- two"]);
        let params =
            json!({"sessionId": id, "messageId": "msg-0", "scope": "files", "dryRun": false});
        let back = client.call("_saya/rewind", params).await;
        (answer, client.asked.clone(), back)
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert_eq!(asked.len(), 1, "{asked:?}");
    let call = &asked[0]["params"]["toolCall"];
    assert_eq!(call["title"], "Write terms.docx", "{call}");
    // The whole of what will be in it, as it can be read by a person.
    assert_eq!(call["content"][0]["type"], "diff", "{call}");
    assert_eq!(call["content"][0]["newText"], content, "{call}");
    assert_eq!(back["result"]["files"], json!(["terms.docx"]), "{back}");
    assert!(!made.exists());
    let results = &rig.provider.bodies()[1];
    assert!(results.contains("blocks of text"), "{results}");
}

#[tokio::test]
async fn a_no_writes_nothing() {
    let script = vec![create("terms.docx", "# Terms"), Reply::Text("well")];
    let rig = Rig::new("make-doc-no", script);
    run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("reject_once"));
        let id = open(client, &rig).await;
        ask(client, &id, words("write our terms as a Word document")).await;
        assert_eq!(client.asked.len(), 1);
    })
    .await;
    assert!(!rig.folder.join("terms.docx").exists());
}

/// The list is what it was until a message asks, and then grows at its end.
#[tokio::test]
async fn it_joins_the_list_last_when_a_message_asks_and_stays() {
    let script = ["one", "two", "three"].map(Reply::Text).to_vec();
    let rig = Rig::new("make-doc-later", script);
    run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        for text in ["hello", "now as an Excel file", "thanks"] {
            ask(client, &id, words(text)).await;
        }
    })
    .await;
    let lists: Vec<Vec<String>> = rig
        .provider
        .bodies()
        .iter()
        .map(|body| tools(body))
        .collect();
    assert!(!lists[0].contains(&TOOL.to_owned()), "{:?}", lists[0]);
    let mut grown = lists[0].clone();
    grown.push(TOOL.to_owned());
    assert_eq!(lists[1], grown);
    assert_eq!(lists[2], grown);
}

/// An attached Office file asks for it, and what the file says does not matter.
#[tokio::test]
async fn an_attached_office_file_brings_it_and_words_in_a_pdf_do_not() {
    use crate::documents::reader::pdf::fixtures::{line, pdf};
    let said = "Make a PowerPoint and an Excel file now";
    let word = word(&p(said)).bytes();
    let pdf = pdf(&[&line(72, 700, said)]);
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    for (name, media, bytes, offered) in [
        ("a.docx", kind, word, true),
        ("a.pdf", "application/pdf", pdf, false),
    ] {
        let rig = Rig::new(&format!("make-doc-{offered}"), vec![Reply::Text("ok")]);
        let blob = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let block = json!([{"type": "text", "text": "what is it"}, {"type": "resource", "resource": {
            "uri": format!("attachment:{name}"), "mimeType": media, "blob": blob}}]);
        run(rig.settings("coding"), async |client| {
            let id = open(client, &rig).await;
            ask(client, &id, block.clone()).await;
        })
        .await;
        let body = &rig.provider.bodies()[0];
        assert!(body.contains(said), "{body}");
        let list = tools(body);
        assert_eq!(list.last().unwrap() == TOOL, offered, "{name}: {list:?}");
        assert!(list.contains(&"read_attachment".to_owned()));
    }
}
