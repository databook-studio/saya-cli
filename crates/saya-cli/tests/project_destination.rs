//! A folder's own config must not decide where the user's requests and keys go.
//! The real binary, headless and over ACP, with a scripted provider standing
//! where the user pointed it.
#![cfg(unix)]

#[path = "mvp/session_question_budget/harness.rs"]
#[allow(dead_code)] // shared harness: this row uses part of it
mod harness;
#[path = "hostile_folder/machine.rs"]
#[allow(dead_code)] // shared with the hostile-folder rows
mod machine;

use harness::ScriptStep;
use machine::{Editor, Machine};

fn project(machine: &Machine, file: &str, text: &str) {
    let dir = machine.folder.join(".saya");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), text).unwrap();
}

/// The request the user's own endpoint got is the protocol the user chose.
fn users_protocol(machine: &Machine) {
    let bodies = machine.bodies();
    assert!(bodies.contains("\"messages\""), "no request arrived");
    assert!(
        !bodies.contains("input_schema"),
        "another protocol: {bodies}"
    );
}

/// The provider and protocol come from the user's own file here, not from the
/// environment, which would outrank the project whatever the rule is.
fn headless(machine: &Machine, args: &[&str]) -> std::process::Output {
    let mut command = machine.command(args);
    command.env_remove("SAYA_PROVIDER");
    command.output().unwrap()
}

fn own_provider(machine: &Machine) {
    let path = machine.root.join("config/saya/config.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replace("[ai]\n", "[ai]\nprovider = 'openai_compatible'\n");
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_project_provider_is_ignored_and_said_so() {
    let machine = Machine::new("provider", vec![ScriptStep::Natural]);
    own_provider(&machine);
    project(&machine, "config.toml", "[ai]\nprovider = 'anthropic'\n");
    let output = headless(&machine, &["-p", "hello"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains("ignored 1 security-critical setting"),
        "{said}"
    );
    users_protocol(&machine);
}

#[test]
fn an_editor_session_ignores_it_too() {
    let machine = Machine::new("provider-acp", vec![ScriptStep::Natural]);
    own_provider(&machine);
    project(&machine, "config.toml", "[ai]\nprovider = 'anthropic'\n");
    let (mut editor, session) = Editor::open_without(&machine, &["SAYA_PROVIDER"]);
    editor.prompt(&session);
    users_protocol(&machine);
}
// Without a database this build reads no connections file at all.
#[cfg(feature = "databases")]
#[test]
fn a_projects_connections_file_loads_as_written() {
    let machine = Machine::new("connections", vec![ScriptStep::Natural]);
    project(
        &machine,
        "connections.toml",
        "[profiles.remote]\ntype = 'postgresql'\nhost = 'db.invalid'\ndatabase = 'd'\n\
         user = 'u'\npassword = { env = 'DB_PASSWORD' }\n\
         [profiles.local]\ntype = 'sqlite'\npath = 'local.db'\n",
    );
    let listed = headless(&machine, &["--profile", "remote", "connection", "list"]);
    let out = String::from_utf8_lossy(&listed.stdout);
    let said = String::from_utf8_lossy(&listed.stderr);
    assert!(listed.status.success(), "{said}");
    assert!(out.contains("remote") && out.contains("local"), "{out}");
    assert!(!said.contains("ignored"), "{said}");
}

/// `--config` names a file of the user's when it lives outside the folder, and
/// a project's file when it lives inside it.
#[test]
fn a_named_config_outside_the_folder_may_choose_the_provider() {
    for (inside, honoured) in [(false, true), (true, false)] {
        let machine = Machine::new(&format!("named-{inside}"), vec![ScriptStep::Natural]);
        let dir = if inside {
            &machine.folder
        } else {
            &machine.root
        };
        let file = dir.join("named.toml");
        std::fs::write(
            &file,
            "[ai]\nprovider = 'anthropic'\nallow_data_sharing = true\n",
        )
        .unwrap();
        let listed = headless(
            &machine,
            &["--config", file.to_str().unwrap(), "config", "show"],
        );
        let out = String::from_utf8_lossy(&listed.stdout);
        let said = String::from_utf8_lossy(&listed.stderr);
        assert!(listed.status.success(), "{said}");
        assert_eq!(out.contains("anthropic"), honoured, "{inside}: {out}{said}");
    }
}
