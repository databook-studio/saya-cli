//! One table of MCP changes run through both adapters, the editor's and the
//! terminal's, so neither can come to allow or say something else.

use std::sync::Arc;

use clap::Parser;
use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::server::Settings;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};
use crate::cli::{Cli, Command, McpCommand};
use crate::mcp::terminal::{Env, Outcome, run_with};

#[path = "mcp_both_tests/sign_in.rs"]
mod sign_in;
#[path = "mcp_both_tests/terminal.rs"]
mod terminal;

/// The user's file every case starts from.
const BEFORE: &str = "[mcp_servers.x]\ncommand = \"mine\"\n";

/// A case's settings. A stronger layer is the folder's own file, trusted, also
/// stating the server `x`.
fn settings(rig: &Rig, keys: &Arc<MemoryKeyStore>, stronger: bool) -> Settings {
    rig.write_config("config.toml", BEFORE);
    let mut settings = real(rig, &[], keys);
    if stronger {
        std::fs::create_dir_all(rig.folder.join(".saya")).unwrap();
        let theirs = "[mcp_servers.x]\ncommand = \"theirs\"\n";
        std::fs::write(rig.folder.join(".saya/config.toml"), theirs).unwrap();
        let (home, folder) = (settings.config_home.clone(), rig.folder.clone());
        let options = crate::GlobalOptions {
            trust_project_config: true,
            ..Default::default()
        };
        settings.runtime = Arc::new(move |_| {
            crate::load_with_sources(&options, &folder, &home, Default::default())
                .map_err(|error| error.to_string())
        });
    }
    settings
}

fn command(words: &[&str]) -> McpCommand {
    let cli = Cli::try_parse_from(["saya", "mcp"].iter().chain(words)).expect("parses");
    match cli.command {
        Some(Command::Mcp { command }) => command,
        other => panic!("{other:?}"),
    }
}

/// The terminal command, answering its question with `answer`.
fn typed(settings: &Settings, words: &[&str], answer: Option<bool>) -> (Outcome, String) {
    let mut asked = String::new();
    let mut said = String::new();
    let outcome = {
        let mut confirm = |text: &str| {
            asked.push_str(text);
            answer
        };
        let mut say = |text: &str| said.push_str(text);
        let load = || (settings.runtime)(&settings.config_home);
        let reload = || load().map(|_| ());
        let mut env = Env {
            runtime: load().expect("loads"),
            dir: settings.config_home.clone(),
            keys: Arc::clone(&settings.keys),
            confirm: &mut confirm,
            say: &mut say,
            reload: &reload,
        };
        run_with(&command(words), &mut env)
    };
    (outcome, asked + &said)
}

async fn planned(settings: Settings, entry: Value) -> Value {
    let (_, answer) = run(settings, async |client: &mut Client| {
        client
            .call("_saya/setup/plan", json!({"mcp": [entry]}))
            .await
    })
    .await;
    answer
}

struct Case {
    label: &'static str,
    wire: Value,
    words: &'static [&'static str],
    stronger: bool,
    /// What both say; empty for a change both take.
    refusal: &'static str,
}

fn cases() -> Vec<Case> {
    let case = |label, wire, words, refusal| Case {
        label,
        wire,
        words,
        stronger: false,
        refusal,
    };
    let mut cases = vec![
        case(
            "good",
            json!({"name": "a", "command": "npx", "args": ["-y", "pkg"],
                   "env": {"TOKEN": {"keyring": "mcp.a.token"}}}),
            &[
                "add",
                "a",
                "--env",
                "TOKEN=keyring:mcp.a.token",
                "--",
                "npx",
                "-y",
                "pkg",
            ],
            "",
        ),
        case(
            "bad name",
            json!({"name": "A b", "command": "npx"}),
            &["add", "A b", "--", "npx"],
            "That name cannot be used. Use up to 32 lowercase letters, digits, \"-\" or \"_\", \
             without two underscores in a row.",
        ),
        case(
            "a word that reads as a key",
            json!({"name": "a", "command": "npx", "args": ["--key=sk-abcdefghijklmnop"]}),
            &["add", "a", "--", "npx", "--key=sk-abcdefghijklmnop"],
            "reads as a key",
        ),
        case(
            "a query in the address",
            json!({"name": "a", "url": "https://mcp.example.com/?k=1"}),
            &["add", "a", "--url", "https://mcp.example.com/?k=1"],
            "must not carry a query",
        ),
        case(
            "a server that signs in",
            json!({"name": "a", "url": "https://mcp.example.com/mcp", "signIn": true}),
            &[
                "add",
                "a",
                "--url",
                "https://mcp.example.com/mcp",
                "--sign-in",
            ],
            "",
        ),
        case(
            "a sign-in beside a key of its own",
            json!({"name": "a", "url": "https://mcp.example.com/mcp", "signIn": true,
                   "headers": {"Authorization": {"keyring": "mcp.a.auth"}}}),
            &[
                "add",
                "a",
                "--url",
                "https://mcp.example.com/mcp",
                "--sign-in",
                "--header",
                "Authorization=keyring:mcp.a.auth",
            ],
            "cannot also be sent an Authorization header",
        ),
        case(
            "a sign-in to an address with a query",
            json!({"name": "a", "url": "https://mcp.example.com/?k=1", "signIn": true}),
            &[
                "add",
                "a",
                "--url",
                "https://mcp.example.com/?k=1",
                "--sign-in",
            ],
            "must not carry a query",
        ),
        case(
            "http to the internet",
            json!({"name": "a", "url": "http://mcp.example.com/"}),
            &["add", "a", "--url", "http://mcp.example.com/"],
            "url ",
        ),
        case(
            "a character that cannot be shown",
            json!({"name": "a", "command": "npx", "args": ["a\u{202e}b"]}),
            &["add", "a", "--", "npx", "a\u{202e}b"],
            "cannot be shown",
        ),
        case(
            "a key not the server's own",
            json!({"name": "a", "command": "npx", "env": {"TOKEN": {"keyring": "openai"}}}),
            &[
                "add",
                "a",
                "--env",
                "TOKEN=keyring:openai",
                "--yes",
                "--",
                "npx",
            ],
            "TOKEN would give a a key not stored for it",
        ),
        case(
            "an empty variable name",
            json!({"name": "a", "command": "npx", "env": {"": {"env": "T"}}}),
            &["add", "a", "--env", "=env:T", "--", "npx"],
            "not an environment variable name",
        ),
    ];
    cases.push(Case {
        label: "a stronger layer",
        wire: json!({"name": "x", "command": "other"}),
        words: &["add", "x", "--replace", "--", "other"],
        stronger: true,
        refusal: "mcp_servers.x is set by the project layer; change it there",
    });
    cases
}

#[tokio::test]
async fn both_adapters_take_and_refuse_the_same_changes() {
    for (at, case) in cases().into_iter().enumerate() {
        let keys = Arc::new(MemoryKeyStore::new());
        let rig = Rig::new(&format!("mcp-both-wire-{at}"), vec![]);
        let wire = planned(settings(&rig, &keys, case.stronger), case.wire).await;
        let rig = Rig::new(&format!("mcp-both-term-{at}"), vec![]);
        let (outcome, _) = typed(
            &settings(&rig, &keys, case.stronger),
            case.words,
            Some(true),
        );
        let label = case.label;
        if case.refusal.is_empty() {
            assert!(wire["result"]["planId"].is_string(), "{label}: {wire}");
            assert!(outcome.is_ok(), "{label}: {outcome:?}");
            assert!(config(&rig).contains("[mcp_servers.a]"), "{label}");
            continue;
        }
        let said = wire["error"]["message"].as_str().unwrap_or_default();
        let printed = outcome.expect_err(label);
        assert!(said.contains(case.refusal), "{label}: {wire}");
        assert!(printed.contains(case.refusal), "{label}: {printed}");
        assert_eq!(config(&rig), BEFORE, "{label}: nothing was written");
    }
}
