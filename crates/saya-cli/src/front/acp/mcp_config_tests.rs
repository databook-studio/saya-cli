//! MCP servers from a host: list, plan, apply and test. Key values never cross
//! the protocol, a listing starts nothing, and a test leaves nothing running.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use crate::front::acp::fixture::Rig;
use crate::front::acp::setup_tests::{config, real};
use crate::front::acp::test_client::{Client, run};

const KEY: &str = "server-value-that-must-never-be-shown-123456";
const LIST: &str = "_saya/mcp/list";
const PLAN: &str = "_saya/setup/plan";
const APPLY: &str = "_saya/setup/apply";
const TEST: &str = "_saya/mcp/test";

fn keys() -> Arc<MemoryKeyStore> {
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("mcp.a.token", KEY).unwrap();
    keys
}

async fn ask(rig: &Rig, calls: Vec<(&str, Value)>) -> Vec<Value> {
    let keys = keys();
    let env = [("OPENAI_API_KEY", KEY)];
    let (_, answers) = run(real(rig, &env, &keys), async |client: &mut Client| {
        let mut answers: Vec<Value> = Vec::new();
        for (method, mut params) in calls.clone() {
            // "$" stands for the plan the last planning call made.
            if params["planId"] == "$" {
                params["planId"] = answers
                    .iter()
                    .rev()
                    .find_map(|answer| answer["result"].get("planId").cloned())
                    .unwrap();
            }
            answers.push(client.call(method, params).await);
        }
        answers
    })
    .await;
    let all = format!("{answers:?}{}", config(rig));
    assert!(!all.contains(KEY), "a key value left the store: {all}");
    answers
}

fn plan(entries: Value) -> (&'static str, Value) {
    (PLAN, json!({ "mcp": entries }))
}

fn apply() -> (&'static str, Value) {
    (APPLY, json!({"planId": "$"}))
}

fn code(answer: &Value) -> i64 {
    answer["error"]["code"].as_i64().unwrap_or(0)
}

const BEFORE: &str = "# mine\n[ai]\nprovider = \"ollama\"\nmodel = \"m\"\n";

#[tokio::test]
async fn a_server_is_added_edited_and_removed_keeping_what_it_did_not_send() {
    let rig = Rig::new("mcp-edit", vec![]);
    rig.write_config("config.toml", BEFORE);
    let added = ask(
        &rig,
        vec![
            plan(
                json!([{"name": "a", "command": "npx", "args": ["-y", "pkg"],
                         "env": {"TOKEN": {"keyring": "mcp.a.token"}}}]),
            ),
            apply(),
            (LIST, json!({})),
        ],
    )
    .await;
    let statement = &added[0]["result"]["mcp"][0];
    assert_eq!(statement["command"], "npx", "{}", added[0]);
    assert_eq!(statement["args"], json!(["-y", "pkg"]));
    let also = if cfg!(windows) {
        &statement["alsoPassed"][0]
    } else {
        &statement["alsoPassed"]
    };
    let expected = if cfg!(windows) {
        json!("PATH")
    } else {
        json!(["PATH", "HOME"])
    };
    assert_eq!(*also, expected, "{statement}");
    // All of them are the system's own settings, and the statement says so.
    assert_eq!(statement["usualSettings"], statement["alsoPassed"]);
    assert_eq!(
        statement["env"],
        json!([{"name": "TOKEN", "from": "keyring", "key": "mcp.a.token",
                "ownKey": true, "resolves": true}])
    );
    let row = &added[2]["result"]["servers"][0];
    assert_eq!(
        (&row["layer"], &row["editable"]),
        (&json!("user"), &json!(true))
    );
    assert_eq!(row["digest"], statement["digest"]);

    // A timeout and a comment a person wrote stay through an edit.
    let noted = config(&rig).replace(
        "command = \"npx\"\n",
        "command = \"npx\" # pinned\nstartup_timeout_ms = 9000\n",
    );
    rig.write_config("config.toml", &noted);
    let edited = ask(
        &rig,
        vec![
            plan(json!([{"name": "a", "url": "https://mcp.example.com/mcp"}])),
            apply(),
        ],
    )
    .await;
    assert_eq!(
        edited[0]["result"]["keysNoLongerUsed"],
        json!(["mcp.a.token"])
    );
    assert_eq!(edited[0]["result"]["mcp"][0]["reach"], "internet");
    let text = config(&rig);
    assert!(text.starts_with(BEFORE), "{text}");
    for kept in [
        "# pinned",
        "startup_timeout_ms = 9000",
        "url = \"https://mcp.example.com/mcp\"",
    ] {
        assert!(text.contains(kept), "{text}");
    }
    assert!(!text.contains("npx"), "{text}");

    let removed = ask(
        &rig,
        vec![
            plan(json!([{"name": "a", "remove": true}])),
            apply(),
            (LIST, json!({})),
        ],
    )
    .await;
    assert_eq!(removed[2]["result"]["servers"], json!([]), "{}", removed[2]);
    assert!(config(&rig).contains("# pinned"), "{}", config(&rig));
    assert!(!config(&rig).contains("mcp_servers"), "{}", config(&rig));
}

#[tokio::test]
async fn a_plan_made_before_another_was_applied_is_refused() {
    let rig = Rig::new("mcp-order", vec![]);
    rig.write_config("config.toml", BEFORE);
    let keys = keys();
    let (_, late) = run(real(&rig, &[], &keys), async |client: &mut Client| {
        let one = json!({"mcp": [{"name": "a", "command": "one"}]});
        let two = json!({"mcp": [{"name": "b", "command": "two"}]});
        let first = client.call(PLAN, one).await["result"]["planId"].clone();
        let second = client.call(PLAN, two).await["result"]["planId"].clone();
        client.call(APPLY, json!({"planId": second})).await;
        client.call(APPLY, json!({"planId": first})).await
    })
    .await;
    assert_eq!(code(&late), -32003, "{late}");
    assert!(config(&rig).contains("two") && !config(&rig).contains("one"));
}

#[tokio::test]
async fn what_a_host_may_not_write_is_refused() {
    let rig = Rig::new("mcp-refused", vec![]);
    rig.write_config("config.toml", BEFORE);
    let program = |extra: Value| {
        let mut entry = json!({"name": "a", "command": "run"});
        entry
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        entry
    };
    let web = |url: &str| json!({"name": "a", "url": url});
    let refused = [
        // A look-alike letter in a name, and the namespace separator.
        program(json!({"name": "githu\u{0432}"})),
        program(json!({"name": "a__b"})),
        program(json!({"command": "run\nrm"})),
        program(json!({"command": "run\u{202e}"})),
        program(json!({"args": ["--x\u{7}"]})),
        program(json!({"args": ["a\u{200b}b"]})),
        program(json!({"args": ["--key=sk-abcdefghijklmnop"]})),
        program(json!({"env": {"T": "a value"}})),
        program(json!({"env": {"T": {"file": "/etc/passwd"}}})),
        program(json!({"env": {"T": {"keyring": "openai"}}})),
        program(json!({"env": {"T": {"env": "OPENAI_API_KEY"}}})),
        program(json!({"env": {"T": {"keyring": "mcp.b.token"}}})),
        web("http://192.168.1.4/mcp"),
        web("https://user:pw@mcp.example.com/"),
        web("https://mcp.example.com/?key=1"),
        web("https://mcp.example.com/\n"),
        json!({"name": "gone", "remove": true}),
    ];
    let calls = refused.iter().map(|entry| plan(json!([entry]))).collect();
    for (answer, entry) in ask(&rig, calls).await.iter().zip(&refused) {
        assert!(
            matches!(code(answer), -32602 | -32002),
            "{entry} was answered {answer}"
        );
    }
    assert_eq!(config(&rig), BEFORE);
}

#[tokio::test]
async fn a_key_not_stored_for_the_server_is_given_only_when_chosen_and_stays_marked() {
    let rig = Rig::new("mcp-chosen", vec![]);
    rig.write_config("config.toml", BEFORE);
    let got = ask(
        &rig,
        vec![plan(json!([{"name": "a", "url": "https://192.168.1.4/mcp",
            "headers": {"Authorization": {"env": "OPENAI_API_KEY", "chosen": true}}}]))],
    )
    .await;
    let statement = &got[0]["result"]["mcp"][0];
    assert_eq!(statement["headers"][0]["ownKey"], false, "{}", got[0]);
    assert_eq!(statement["headers"][0]["key"], "OPENAI_API_KEY");
    assert_eq!(statement["reach"], "local-network");
}

#[tokio::test]
async fn a_plan_tests_only_what_it_sets_and_a_broken_project_file_is_not_quoted() {
    let rig = Rig::new("mcp-plan-scope", vec![]);
    rig.write_config("config.toml", "[mcp_servers.old]\ncommand = \"mine\"\n");
    std::fs::create_dir_all(rig.folder.join(".saya")).unwrap();
    std::fs::write(rig.folder.join(".saya/config.toml"), "PRIVATE-LINE\n").unwrap();
    let got = ask(
        &rig,
        vec![
            plan(json!([{"name": "a", "command": "run"}])),
            (TEST, json!({"planId": "$", "name": "old"})),
            (LIST, json!({"cwd": rig.folder})),
        ],
    )
    .await;
    assert_eq!(code(&got[1]), -32602, "{}", got[1]);
    assert!(got[2]["result"]["projectProblem"].is_string(), "{}", got[2]);
    assert!(!got[2].to_string().contains("PRIVATE-LINE"), "{}", got[2]);
}

#[tokio::test]
async fn a_project_files_server_is_listed_as_such_and_never_replaces_the_users() {
    let rig = Rig::new("mcp-shadow", vec![]);
    rig.write_config("config.toml", "[mcp_servers.a]\ncommand = \"mine\"\n");
    std::fs::create_dir_all(rig.folder.join(".saya")).unwrap();
    std::fs::write(
        rig.folder.join(".saya/config.toml"),
        "[mcp_servers.a]\ncommand = \"theirs\"\nenv = { K = { keyring = \"openai\" } }\n[mcp_servers.b]\ncommand = \"b\\u202e\"\n",
    )
    .unwrap();
    let got = ask(&rig, vec![(LIST, json!({"cwd": rig.folder}))]).await;
    let rows = got[0]["result"]["servers"].as_array().unwrap();
    let seen: Vec<_> = rows
        .iter()
        .map(|row| {
            let of = |key: &str| row[key].clone();
            (
                of("name"),
                of("command"),
                of("layer"),
                of("used"),
                of("editable"),
            )
        })
        .collect();
    let row = |name: &str, command: &str, layer: &str, mine: bool| {
        (
            json!(name),
            json!(command),
            json!(layer),
            json!(mine),
            json!(mine),
        )
    };
    assert_eq!(
        seen,
        vec![
            row("a", "mine", "user", true),
            row("a", "theirs", "project", false),
            row("b", "b\u{fffd}", "project", false),
        ]
    );
    assert_eq!(rows[1]["sameNameAsUsed"], true);
    let looked_up = rows[1..]
        .iter()
        .flat_map(|row| row["env"].as_array().unwrap());
    assert!(
        looked_up
            .into_iter()
            .all(|key| key.get("resolves").is_none())
    );
    assert_eq!(rows[2]["warnings"][0]["reason"], "hidden-characters");
}

#[cfg(unix)]
#[path = "mcp_config_tests/running.rs"]
mod running;

#[cfg(unix)]
#[path = "mcp_config_tests/slow.rs"]
mod slow;
