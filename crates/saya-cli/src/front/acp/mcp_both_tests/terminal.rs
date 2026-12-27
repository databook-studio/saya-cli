//! What only the terminal does: asking, `--yes`, `--replace`, `--allow-key`,
//! and saying what it will start.

use super::*;

fn fresh(label: &str) -> (Rig, Settings) {
    let rig = Rig::new(label, vec![]);
    let settings = settings(&rig, &Arc::new(MemoryKeyStore::new()), false);
    (rig, settings)
}

#[test]
fn the_statement_is_shown_and_asked_before_anything_is_written() {
    let (rig, settings) = fresh("mcp-term-ask");
    let words = &["add", "a", "--", "no-such-program", "-v"];
    let (outcome, asked) = typed(&settings, words, Some(false));
    assert!(outcome.unwrap_err().contains("nothing was changed"));
    for part in [
        "command: no-such-program -v",
        "runs: NOT FOUND",
        "Save this server?",
    ] {
        assert!(asked.contains(part), "{part}: {asked}");
    }
    let (outcome, _) = typed(&settings, words, None);
    let why = outcome.unwrap_err();
    assert!(
        why.contains("no terminal") && why.contains("--yes"),
        "{why}"
    );
    assert_eq!(config(&rig), BEFORE);
    let (outcome, asked) = typed(&settings, &["add", "a", "-y", "--", "p"], None);
    let said = outcome.unwrap();
    assert!(asked.is_empty(), "{asked}");
    assert!(
        said.contains("command: p") && said.contains("Saved a"),
        "{said}"
    );
}

#[test]
fn an_existing_name_needs_replace() {
    let (rig, settings) = fresh("mcp-term-replace");
    let (outcome, _) = typed(&settings, &["add", "x", "--yes", "--", "other"], None);
    assert!(outcome.unwrap_err().contains("--replace"));
    assert_eq!(config(&rig), BEFORE);
    let words = &["add", "x", "--replace", "--yes", "--", "other"];
    typed(&settings, words, None).0.unwrap();
    assert!(config(&rig).contains("\"other\""));
}

#[test]
fn a_key_that_is_not_the_servers_own_has_its_own_flag_and_values_are_not_repeated() {
    let (rig, settings) = fresh("mcp-term-keys");
    let words = &[
        "add",
        "a",
        "--env",
        "TOKEN=keyring:openai",
        "--allow-key",
        "TOKEN",
        "--yes",
        "--",
        "p",
    ];
    let said = typed(&settings, words, None).0.unwrap();
    assert!(said.contains("NOT this server's own key"), "{said}");
    for typed_value in ["TOKEN=hunter2hunter2", "hunter2hunter2"] {
        let words = &["add", "b", "--env", typed_value, "--yes", "--", "p"];
        let why = typed(&settings, words, None).0.unwrap_err();
        assert!(!why.contains("hunter2"), "{why}");
        assert!(why.contains("keyring:"), "{why}");
    }
    let words = &["add", "b", "--allow-key", "NONE", "--yes", "--", "p"];
    assert!(typed(&settings, words, None).0.is_err());
    assert!(!config(&rig).contains("[mcp_servers.b]"));
}

#[test]
fn remove_names_the_keys_nothing_uses_now() {
    let (rig, settings) = fresh("mcp-term-remove");
    let words = &["add", "a", "--env", "T=keyring:mcp.a.t", "--yes", "--", "p"];
    typed(&settings, words, None).0.unwrap();
    let said = typed(&settings, &["remove", "a"], None).0.unwrap();
    assert!(said.contains("saya config key delete mcp.a.t"), "{said}");
    assert_eq!(config(&rig).trim(), BEFORE.trim());
    let again = typed(&settings, &["remove", "a"], None).0.unwrap_err();
    assert_eq!(again, "no MCP server with that name");
}

#[test]
fn test_says_what_it_starts_and_a_failed_test_saves_nothing() {
    let (rig, settings) = fresh("mcp-term-test");
    let (outcome, said) = typed(&settings, &["test", "x"], None);
    assert!(outcome.unwrap_err().contains("The test failed"));
    assert!(
        said.starts_with("This starts:") && said.contains("command: mine"),
        "{said}"
    );
    let words = &["add", "a", "--test", "--yes", "--", "no-such-program"];
    let why = typed(&settings, words, None).0.unwrap_err();
    assert!(why.contains("nothing was saved"), "{why}");
    assert_eq!(config(&rig), BEFORE);
    let (outcome, _) = typed(&settings, &["test", "absent"], None);
    assert!(
        outcome
            .unwrap_err()
            .contains("no MCP server with that name")
    );
}

/// What happens and for how long is said before the start; a server that ran
/// out of time is not a bare failure.
#[cfg(unix)]
#[test]
fn a_test_says_that_a_first_start_may_take_long_and_what_ran_out() {
    let (rig, settings) = fresh("mcp-term-slow");
    let server = |more: &str| {
        let toml = format!("[mcp_servers.x]\ncommand = \"sleep\"\nargs = [\"300\"]\n{more}");
        rig.write_config("config.toml", &toml);
    };
    server("startup_timeout_ms = 1000\n");
    let (outcome, said) = typed(&settings, &["test", "x"], None);
    assert!(said.contains("may download something"), "{said}");
    assert!(said.contains("up to 1 s"), "{said}");
    let why = outcome.unwrap_err();
    assert!(
        why.contains("did not answer within 1 s; its first start may take longer"),
        "{why}"
    );
    assert!(why.contains("Run this again"), "{why}");
}
