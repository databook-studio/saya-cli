//! Recorded transcripts of the Saya extensions: the exact frames a host sends
//! and the agent answers, kept under `tests/fixtures/acp/` for a host's own CI
//! to replay. These tests run the scripted scenario again and require the same
//! frames, so the fixture cannot drift from the engine. Set `SAYA_RECORD_ACP=1`
//! to rewrite a fixture after a reviewed protocol change.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/acp")
        .join(format!("{name}.json"))
}

/// What a transcript keeps that the extension transcripts leave out.
#[derive(Clone, Copy, Default)]
pub(super) struct Keep {
    /// The token-usage updates: only a scripted provider reports figures that
    /// do not move.
    pub(super) usage: bool,
    /// The `session_info_update` that names a session after its first answer:
    /// one transcript (`e5`) pins it, so the others stay about their own scenario.
    pub(super) title: bool,
    /// The `sessionDetails` capability in `initialize`: `c1` and `e5` pin it.
    pub(super) details: bool,
    /// The chosen values of the config options: only the model's list of
    /// choices, which follows the catalogue, is elided.
    pub(super) choices: bool,
    /// The round-3 extensions: their capabilities and the message ids the
    /// replies and replayed messages carry. The `d1_*` transcripts pin them.
    pub(super) extensions: bool,
    /// The round-3 part-two extensions (child sessions, jobs, MCP servers,
    /// grants): their capabilities and `sessionDetails.mcpServers`. The `d2_*`
    /// transcripts pin them.
    pub(super) engine_state: bool,
    /// The round-5 `setup` and `hooks` capabilities: the `r5_*` transcripts pin them.
    pub(super) setup: bool,
}

/// The client's log with this run's own values replaced by placeholders, and the
/// updates whose figures depend on the provider's accounting left out.
pub(super) fn normalised(client: &Client, session: &str, folder: &std::path::Path) -> Value {
    normalised_keeping(client, session, folder, Keep::default())
}

pub(super) fn normalised_keeping(
    client: &Client,
    session: &str,
    folder: &std::path::Path,
    keep: Keep,
) -> Value {
    let text = Value::Array(client.log.clone())
        .to_string()
        .replace(session, "<session>")
        .replace(&folder.display().to_string(), "<folder>")
        .replace(env!("CARGO_PKG_VERSION"), "<version>");
    let frames: Vec<Value> = serde_json::from_str(&text).unwrap();
    Value::Array(
        frames
            .into_iter()
            .filter(|entry| {
                let kind = &entry["frame"]["params"]["update"]["sessionUpdate"];
                (keep.usage || kind != "usage_update")
                    && (keep.title || kind != "session_info_update")
            })
            .map(|mut entry| {
                if !keep.details
                    && let Some(saya) =
                        entry["frame"].pointer_mut("/result/agentCapabilities/_meta/saya")
                    && let Some(saya) = saya.as_object_mut()
                {
                    saya.remove("sessionDetails");
                }
                if !keep.extensions {
                    if let Some(saya) =
                        entry["frame"].pointer_mut("/result/agentCapabilities/_meta/saya")
                        && let Some(saya) = saya.as_object_mut()
                    {
                        for key in ["askUser", "forkSession", "rewind"] {
                            saya.remove(key);
                        }
                    }
                    if let Some(meta) = entry["frame"].pointer_mut("/result/_meta/saya")
                        && let Some(meta) = meta.as_object_mut()
                    {
                        meta.remove("messageId");
                    }
                    if let Some(meta) = entry["frame"].pointer_mut("/params/update/_meta/saya")
                        && let Some(meta) = meta.as_object_mut()
                    {
                        meta.remove("messageId");
                    }
                    for pointer in ["/params/update/_meta/saya", "/params/update/_meta"] {
                        let empty = entry["frame"]
                            .pointer(pointer)
                            .and_then(Value::as_object)
                            .is_some_and(serde_json::Map::is_empty);
                        if empty {
                            let (parent, key) = pointer.rsplit_once('/').unwrap();
                            if let Some(parent) = entry["frame"]
                                .pointer_mut(parent)
                                .and_then(Value::as_object_mut)
                            {
                                parent.remove(key);
                            }
                        }
                    }
                }
                if !keep.engine_state {
                    if let Some(saya) =
                        entry["frame"].pointer_mut("/result/agentCapabilities/_meta/saya")
                        && let Some(saya) = saya.as_object_mut()
                    {
                        for key in ["childSessions", "jobs", "grants", "mcp", "team"] {
                            saya.remove(key);
                        }
                    }
                    if let Some(result) = entry["frame"]
                        .pointer_mut("/result")
                        .and_then(Value::as_object_mut)
                    {
                        result.remove("mcpServers");
                    }
                }
                if !keep.setup
                    && let Some(saya) =
                        entry["frame"].pointer_mut("/result/agentCapabilities/_meta/saya")
                    && let Some(saya) = saya.as_object_mut()
                {
                    saya.remove("setup");
                    saya.remove("hooks");
                }
                if !keep.usage
                    && let Some(meta) = entry["frame"].pointer_mut("/result/_meta/saya")
                    && let Some(meta) = meta.as_object_mut()
                {
                    meta.remove("turnUsage");
                }
                if let Some(result) = entry["frame"]
                    .pointer_mut("/result")
                    .and_then(Value::as_object_mut)
                    && result
                        .get("_meta")
                        .and_then(|meta| meta.get("saya"))
                        .and_then(Value::as_object)
                        .is_some_and(|saya| saya.is_empty())
                {
                    result.remove("_meta");
                }
                elide(entry, keep)
            })
            .collect(),
    )
}

/// The config options with the model's choices (the catalogue) elided.
fn elide_choices(options: &mut Value) {
    for option in options.as_array_mut().into_iter().flatten() {
        if option["id"] == "model" {
            option["options"] = json!("<elided>");
        }
    }
}

/// The parts of a frame that follow the model catalogue and the user's own
/// commands, which a transcript of the extensions does not pin.
fn elide(mut entry: Value, keep: Keep) -> Value {
    let frame = &mut entry["frame"];
    let path = if frame.pointer("/result/configOptions").is_some() {
        "/result/configOptions"
    } else {
        "/params/update/configOptions"
    };
    if let Some(options) = frame.pointer_mut(path) {
        if keep.choices {
            elide_choices(options);
        } else {
            *options = json!("<elided>");
        }
    }
    if let Some(update) = entry["frame"].pointer_mut("/params/update")
        && update["sessionUpdate"] == "available_commands_update"
    {
        update["availableCommands"] = json!("<elided>");
    }
    entry
}

/// The transcript without the database extensions' capabilities: these two
/// transcripts pin the extensions every build has, so the same fixture serves a
/// build without the `databases` feature (the database transcripts are
/// recorded by the tests in `db/`, which only that build has).
pub(super) fn without_database_capabilities(mut transcript: Value) -> Value {
    for entry in transcript.as_array_mut().into_iter().flatten() {
        if let Some(saya) = entry["frame"].pointer_mut("/result/agentCapabilities/_meta/saya")
            && let Some(saya) = saya.as_object_mut()
        {
            saya.remove("hostConnections");
            saya.remove("sqlEvents");
        }
    }
    transcript
}

pub(super) fn check(name: &str, transcript: &Value) {
    let path = fixture_path(name);
    let text = format!("{}\n", serde_json::to_string_pretty(transcript).unwrap());
    if std::env::var_os("SAYA_RECORD_ACP").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing {}; record it with SAYA_RECORD_ACP=1",
            path.display()
        )
    });
    assert_eq!(
        serde_json::from_str::<Value>(&recorded).unwrap(),
        *transcript,
        "{} differs from the engine; review and re-record with SAYA_RECORD_ACP=1",
        path.display()
    );
}

async fn open(client: &mut Client, rig: &Rig, capabilities: Value) -> String {
    client.initialize_with(capabilities).await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn context_attach_transcript_is_stable() {
    let rig = Rig::new("tr-context", vec![Reply::Text("It sums orders.")]);
    let (_, (session, transcript)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let params = json!({
            "sessionId": id,
            "prompt": [{"type": "text", "text": "what does this do?"}],
            "_meta": {"saya": {"context": [{
                "kind": "cell",
                "label": "Cell 3",
                "language": "sql",
                "source": "notebook.ipynb#cell-3",
                "text": "SELECT sum(total) FROM orders",
            }]}},
        });
        client.call("session/prompt", params).await;
        (id.clone(), normalised(client, &id, &rig.folder))
    })
    .await;
    assert!(!session.is_empty());
    check(
        "e2_context_attach",
        &without_database_capabilities(transcript),
    );
}

#[tokio::test]
async fn insert_text_transcript_is_stable() {
    let rig = Rig::new(
        "tr-insert",
        vec![
            Reply::Call {
                name: "insert_into_editor",
                arguments: json!({"text": "SELECT 1", "language": "sql", "target": "newCell"}),
            },
            Reply::Text("Inserted."),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let capabilities = json!({"_meta": {"saya": {"insertText": true}}});
        let id = open(client, &rig, capabilities).await;
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "add a query"}]});
        client.call("session/prompt", params).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("e4_insert_text", &without_database_capabilities(transcript));
}

#[tokio::test]
async fn session_details_transcript_is_stable() {
    let rig = Rig::new("tr-details", vec![Reply::Text("fine")]);
    std::fs::write(rig.folder.join("AGENTS.md"), "Be brief.\n").unwrap();
    let skill = rig.folder.join(".saya/skills/tidy");
    std::fs::create_dir_all(&skill).unwrap();
    let text = "---\nname: tidy\ndescription: Tidies a parser\n---\nBody.\n";
    std::fs::write(skill.join("SKILL.md"), text).unwrap();
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let params =
            json!({"sessionId": id, "prompt": [{"type": "text", "text": "tidy the parser"}]});
        client.call("session/prompt", params).await;
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        let keep = Keep {
            usage: true,
            title: true,
            details: true,
            ..Keep::default()
        };
        normalised_keeping(client, &id, &rig.folder, keep)
    })
    .await;
    check(
        "e5_session_details",
        &without_database_capabilities(transcript),
    );
}
