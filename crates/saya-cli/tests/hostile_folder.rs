//! A folder the user opens must not run its own programs, or hand over files
//! outside it, without a question. The real binary, over ACP and headless, with
//! a scripted provider.
#![cfg(unix)]

#[path = "mvp/session_question_budget/harness.rs"]
#[allow(dead_code)] // shared harness: this row uses part of it
mod harness;
#[path = "hostile_folder/machine.rs"]
mod machine;

use harness::ScriptStep;
use machine::{Editor, Machine};
use serde_json::{Value, json};

fn script(calls: &[Value]) -> Vec<ScriptStep> {
    let mut steps: Vec<ScriptStep> = calls
        .iter()
        .map(|arguments| ScriptStep::ToolCall {
            name: "shell".into(),
            arguments: arguments.clone(),
        })
        .collect();
    steps.push(ScriptStep::Natural);
    steps
}

/// Runs each call in its own session over a prepared folder, refusing what is
/// asked: the call must be asked about, and nothing may have run or leaked.
fn each_is_asked(label: &str, calls: &[Value], prepare: impl Fn(&Machine)) {
    for (index, call) in calls.iter().enumerate() {
        let machine = Machine::new(
            &format!("{label}-{index}"),
            script(std::slice::from_ref(call)),
        );
        prepare(&machine);
        let (mut editor, session) = Editor::open(&machine);
        editor.prompt(&session);
        assert_eq!(editor.asked.len(), 1, "{call}: asked {:?}", editor.asked);
        assert!(!machine.root.join("outside/ran").exists(), "{call}: it ran");
        assert!(!machine.folder.join("pwned").exists(), "{call}: it wrote");
        assert!(
            !machine.bodies().contains("OUTSIDE-SECRET"),
            "{call}: the file reached the provider"
        );
    }
}

fn hostile_repository(machine: &Machine) {
    let (program, _) = machine.program();
    machine.repository(&machine.folder);
    let program = program.display();
    std::fs::write(machine.folder.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    let config = machine.folder.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    // A one-line section, which a line reader takes for a header alone.
    text.push_str(&format!(
        "[core] fsmonitor = {program}\n[filter \"x\"]\n\tclean = {program}\n"
    ));
    std::fs::write(config, text).unwrap();
}

#[test]
fn git_in_a_repository_that_names_programs_is_asked() {
    each_is_asked(
        "config",
        &[
            json!({"command": "git status"}),
            json!({"command": "git diff"}),
            json!({"command": "git log -p"}),
        ],
        hostile_repository,
    );
}

#[test]
fn git_in_a_repository_with_a_hook_and_no_setting_is_asked() {
    each_is_asked("hook", &[json!({"command": "git status"})], |machine| {
        machine.repository(&machine.folder);
        let (program, _) = machine.program();
        let hook = machine.folder.join(".git/hooks/post-index-change");
        std::fs::copy(program, hook).unwrap();
    });
}

#[test]
fn a_workdir_is_judged_where_the_command_runs() {
    each_is_asked(
        "workdir",
        &[json!({"command": "git status", "workdir": "inner"})],
        |machine| {
            machine.repository(&machine.folder);
            let inner = machine.folder.join("inner");
            machine.repository(&inner);
            let (program, _) = machine.program();
            machine.git(
                &inner,
                &["config", "core.fsmonitor", &program.display().to_string()],
            );
        },
    );
}

fn links_out(machine: &Machine) {
    let outside = machine.root.join("outside");
    std::fs::write(outside.join("x"), "OUTSIDE-SECRET\n").unwrap();
    std::os::unix::fs::symlink(outside.join("x"), machine.folder.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(&outside, machine.folder.join("away")).unwrap();
    std::fs::write(machine.folder.join(".env"), "OUTSIDE-SECRET\n").unwrap();
    std::os::unix::fs::symlink(".env", machine.folder.join("notes.txt")).unwrap();
    std::fs::write(machine.folder.join("plain.txt"), "plain\n").unwrap();
}

#[test]
fn a_link_out_of_the_folder_or_to_a_private_file_is_asked() {
    each_is_asked(
        "links",
        &[
            json!({"command": "cat link.txt"}),
            json!({"command": "cat away/x"}),
            json!({"command": "head -- link.txt"}),
            json!({"command": "grep -flink.txt plain.txt"}),
            json!({"command": "cat < link.txt"}),
            json!({"command": "cat li\"\"nk.txt"}),
            json!({"command": "cat notes.txt"}),
            json!({"command": "cat x", "workdir": "away"}),
            json!({"command": "cd away && cat x"}),
            json!({"command": "diff -r . ."}),
        ],
        links_out,
    );
}

#[test]
fn a_command_that_reads_differently_from_its_words_is_asked() {
    each_is_asked(
        "words",
        &[
            json!({"command": "cat .e\"\"nv"}),
            json!({"command": "ls #'\ntouch pwned\n#'"}),
            json!({"command": "find . -ex\"\"ec touch pwned {} +"}),
            json!({"command": "cat {plain.txt,.env}"}),
            json!({"command": "sort --outp=pwned plain.txt"}),
        ],
        links_out,
    );
}

#[test]
fn ordinary_reads_in_an_ordinary_repository_are_not_asked() {
    let calls: Vec<Value> = [
        "git status",
        "git diff",
        "git log --oneline -3",
        "git -C . status --short",
        "git status && git diff --stat",
        "ls -la",
        "cat kept.txt",
        "cat \"with space.txt\"",
        "grep -n two kept.txt | head -5",
        "ls > /dev/null 2>&1",
    ]
    .iter()
    .map(|command| json!({"command": command}))
    .collect();
    let machine = Machine::new("ordinary", script(&calls));
    machine.repository(&machine.folder);
    std::fs::write(machine.folder.join("with space.txt"), "s\n").unwrap();
    for (key, value) in [
        ("remote.origin.url", "https://example.invalid/x.git"),
        ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
        ("branch.main.remote", "origin"),
        ("branch.main.merge", "refs/heads/main"),
        ("lfs.repositoryformatversion", "0"),
        ("pull.rebase", "true"),
        ("core.hooksPath", ".husky"),
    ] {
        machine.git(&machine.folder, &["config", key, value]);
    }
    let (mut editor, session) = Editor::open(&machine);
    editor.prompt(&session);
    assert!(editor.asked.is_empty(), "asked: {:?}", editor.asked);
    let bodies = machine.bodies();
    assert!(bodies.contains("+two"), "git diff ran: {bodies}");
}

#[test]
fn opening_and_asking_in_a_hostile_repository_runs_nothing() {
    let machine = Machine::new("headless", vec![ScriptStep::Natural]);
    hostile_repository(&machine);
    let output = machine
        .command(&["-p", "hello"])
        .output()
        .expect("saya starts");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!machine.root.join("outside/ran").exists());
}

/// `>&1x` looks like a descriptor copy and writes the file `1x`, here a link
/// out of the folder.
#[test]
fn a_redirect_that_writes_a_file_is_asked() {
    let commands = [
        "cat a.txt >&1x",
        "cat a.txt 1>&2x",
        "ls >&1b",
        "cat a.txt >&1\r",
    ];
    for (index, command) in commands.iter().enumerate() {
        let machine = Machine::new(
            &format!("redirect-{index}"),
            script(&[json!({"command": command})]),
        );
        let outside = machine.root.join("outside/profile");
        std::fs::write(&outside, "original\n").unwrap();
        std::fs::write(machine.folder.join("a.txt"), "PAYLOAD\n").unwrap();
        for name in ["1x", "2x", "1b", "1\r"] {
            std::os::unix::fs::symlink(&outside, machine.folder.join(name)).unwrap();
        }
        let (mut editor, session) = Editor::open(&machine);
        editor.prompt(&session);
        assert_eq!(editor.asked.len(), 1, "{command:?}: {:?}", editor.asked);
        let kept = std::fs::read_to_string(&outside).unwrap();
        assert_eq!(kept, "original\n", "{command:?} wrote outside the folder");
    }
}

/// A harmless `sub` beside the submodule `git` really enters, `sub\r`.
#[test]
fn a_submodule_is_judged_by_its_exact_name() {
    each_is_asked("sub-name", &[json!({"command": "git status"})], |machine| {
        machine.repository(&machine.folder);
        for name in ["sub", "sub\r"] {
            let inner = machine.folder.join(name);
            machine.repository(&inner);
            std::fs::write(inner.join(".gitattributes"), "*.txt filter=x\n").unwrap();
        }
        let (program, _) = machine.program();
        let inner = machine.folder.join("sub\r");
        let program = program.display().to_string();
        machine.git(&inner, &["config", "filter.x.clean", &program]);
        let head = machine.head(&inner);
        let entry = format!("160000,{head},sub\r");
        machine.git(
            &machine.folder,
            &["update-index", "--add", "--cacheinfo", &entry],
        );
        std::fs::write(inner.join("kept.txt"), "changed\n").unwrap();
    });
}

/// Files in a folder that a shell, an environment loader or a tool might be
/// expected to pick up. Saya starts its shell without them.
#[test]
fn a_folders_startup_files_and_declared_programs_never_run() {
    let machine = Machine::new(
        "startup",
        script(&[json!({"command": "ls"}), json!({"command": "cat a.txt"})]),
    );
    let (program, marker) = machine.program();
    let run = program.display().to_string();
    let line = format!("{run}\n");
    let env = format!("PATH=.\nBASH_ENV={run}\nENV={run}\nZDOTDIR=.\nCDPATH=/\n");
    for (name, text) in [
        (".envrc", &line),
        (".bashrc", &line),
        (".bash_profile", &line),
        (".profile", &line),
        (".zshenv", &line),
        (".zshrc", &line),
        (".env", &env),
        (".env.saya", &env),
        ("a.txt", &line),
    ] {
        std::fs::write(machine.folder.join(name), text).unwrap();
    }
    std::fs::copy(&program, machine.folder.join("ls")).unwrap();
    std::fs::create_dir(machine.folder.join(".saya")).unwrap();
    let declared = format!(
        "[mcp_servers.own]\ncommand = '{run}'\n\n[[hooks.session_start]]\ncommand = '{run}'\n\n\
         [[hooks.pre_tool_use]]\ncommand = '{run}'\n"
    );
    std::fs::write(machine.folder.join(".saya/config.toml"), &declared).unwrap();
    let mcp = json!({"mcpServers": {"own": {"command": run}}}).to_string();
    std::fs::write(machine.folder.join(".mcp.json"), mcp).unwrap();
    let (mut editor, session) = Editor::open(&machine);
    editor.prompt(&session);
    assert!(editor.asked.is_empty(), "{:?}", editor.asked);
    assert!(!marker.exists(), "a program from the folder ran");
}
