//! Real children, started as servers are: what reaches them.

use std::process::Command;
use std::time::Duration;

use super::ServerProcess;

const INNER: &str = "SAYA_TEST_ENV_PROBE";
const PLANTED: [&str; 3] = ["SAYA_TEST_API_KEY", "DATABASE_URL", "AWS_SECRET_ACCESS_KEY"];

/// Asks `command` for one reply holding the names in its environment.
fn names_seen(command: &str, args: &[String]) -> Vec<String> {
    let entry = [("ENTRY_OWN".to_owned(), "1".to_owned())];
    let server = ServerProcess::spawn(command, args, &entry, None).expect("the server starts");
    let reply = server
        .exchange(b"{}\n", 1, Duration::from_secs(60))
        .unwrap_or_else(|error| panic!("{error}: {}", server.stderr_tail()));
    let reply: serde_json::Value = serde_json::from_slice(&reply).expect("JSON");
    let names = reply["names"].as_str().expect("names");
    names.split(',').map(str::to_owned).collect()
}

#[cfg(unix)]
fn probe() -> Vec<String> {
    let script = "read line; names=$(env | sed 's/=.*//' | tr '\\n' ,); \
                  printf '{\"id\":1,\"names\":\"%s\"}\\n' \"$names\"; read line";
    names_seen("/bin/sh", &["-c".to_owned(), script.to_owned()])
}

#[cfg(windows)]
const SCRIPT: &str = "process.stdin.once('data', () => console.log(JSON.stringify(\
                      {id: 1, names: Object.keys(process.env).join(',')})))";

#[cfg(windows)]
fn probe() -> Vec<String> {
    names_seen("node", &["-e".to_owned(), SCRIPT.to_owned()])
}

/// The planted variables live in a child test process, never in this one.
#[test]
fn a_secret_of_the_parent_never_reaches_a_server() {
    if std::env::var_os(INNER).is_some() {
        let seen = probe();
        let has = |name: &str| seen.iter().any(|one| one.eq_ignore_ascii_case(name));
        for name in PLANTED.iter().chain([&INNER, &"CARGO_MANIFEST_DIR"]) {
            assert!(!has(name), "{name} reached the server: {seen:?}");
        }
        assert!(has("PATH") && has("ENTRY_OWN"), "{seen:?}");
        let system = if cfg!(windows) { "SystemRoot" } else { "HOME" };
        assert!(has(system), "{seen:?}");
        return;
    }
    let module = module_path!().split_once("::").expect("a crate path").1;
    let output = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "--test-threads=1"])
        .arg(format!(
            "{module}::a_secret_of_the_parent_never_reaches_a_server"
        ))
        .env(INNER, "1")
        .envs(PLANTED.map(|name| (name, "planted")))
        .output()
        .expect("the probe runs");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{said}"
    );
}

/// Package runners on Windows are `.cmd` scripts that start `node`.
#[cfg(windows)]
#[test]
fn a_cmd_script_starts_and_answers_with_exactly_that_environment() {
    let folder = std::env::temp_dir().join(format!("saya-cmd-server-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join("server.js"), SCRIPT).expect("the script");
    let launcher = folder.join("server.cmd");
    std::fs::write(&launcher, "@node \"%~dp0server.js\" %*\r\n").expect("the launcher");
    let seen = names_seen(launcher.to_str().expect("a UTF-8 path"), &[]);
    let has = |name: &str| seen.iter().any(|one| one.eq_ignore_ascii_case(name));
    for name in ["SystemRoot", "ComSpec", "PATHEXT", "TEMP", "USERPROFILE"] {
        assert!(has(name), "{name}: {seen:?}");
    }
    assert!(!has("CARGO_MANIFEST_DIR"), "{seen:?}");
    let _ = std::fs::remove_dir_all(&folder);
}
