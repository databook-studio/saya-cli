//! Match time: what a saved rule pre-answers. A rule never lets a chained or
//! substituted command through, plumbing is the only thing it ignores, and a
//! guarded family asks for its dangerous forms whatever the rule says.

use std::path::{Path, PathBuf};

use crate::{CommandDecision, CommandRule, CommandRules, decide};

fn saved(prefixes: &[&str]) -> CommandRules {
    CommandRules {
        allow: prefixes
            .iter()
            .map(|prefix| CommandRule::parse_saved(prefix).expect("a valid test rule"))
            .collect(),
        ..Default::default()
    }
}

fn stated(prefix: &str) -> CommandRules {
    CommandRules {
        allow: vec![CommandRule::parse(prefix).expect("a valid test rule")],
        ..Default::default()
    }
}

fn runs(rules: &[&str], command: &str) -> bool {
    decide(&saved(rules), command, None) == CommandDecision::Allow
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-match-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir.canonicalize().expect("canonical scratch dir")
}

/// A saved rule plus only output plumbing runs without asking.
#[test]
fn a_saved_rule_runs_with_plumbing_only() {
    for command in [
        "cargo test 2>&1 | tail -20",
        "cargo test 2>&1",
        "cargo test 1>&2",
        "cargo test >/dev/null",
        "cargo test > /dev/null 2>&1",
        "cargo test 2>/dev/null | head -5",
        "cargo test | head -n 5",
        "cargo test | grep -v ok | wc -l",
        "cargo test | grep \"test result\" | tail -3",
        "cargo test | rg -n foo",
        "cargo test | sort -u | uniq -c",
        "cargo test | cut -d, -f1",
        "cargo test | tr a-z A-Z",
        "cargo test | grep -A 2 -e fail",
        "cargo test | sort -k 2 -t ,",
    ] {
        assert!(runs(&["cargo test"], command), "{command}");
    }
}

/// Anything past plumbing still asks.
#[test]
fn a_saved_rule_still_asks_past_plumbing() {
    for command in [
        "cargo test > out.txt",
        "cargo test >> out.txt",
        "cargo test 2> err.txt",
        "cargo test | tee x",
        "cargo test | tail -f",
        "cargo test | tail -F x",
        "cargo test | tail -n 5 /etc/passwd",
        "cargo test | sort -o out",
        "cargo test | sort -uo out",
        "cargo test | sort --compress-program=evil",
        "cargo test | sort --output=out",
        "cargo test | grep -f patterns",
        "cargo test | grep -rn x",
        "cargo test | grep a b",
        "cargo test | grep -e a b",
        "cargo test | rg --pre ./evil x",
        "cargo test | rg -z x",
        "cargo test | head notes.txt",
        "cargo test | less",
        "cargo test | more",
        "cargo test | sh",
        "cargo test | xargs rm",
        "cargo test | cargo build",
        "cargo test && tail -5",
        "cargo test && rm -rf x",
        "cargo test ; rm x",
        "cargo test || rm x",
        "cargo test $(evil)",
        "cargo test `evil`",
        "cargo test <<EOF\nx\nEOF",
        "cargo test | tail -20 $(evil)",
        "evil | tail -20",
        "tail -20",
    ] {
        assert!(!runs(&["cargo test"], command), "{command}");
    }
}

#[cfg(windows)]
#[test]
fn a_saved_rule_runs_with_nul_redirection_on_windows() {
    assert!(runs(&["cargo test"], "cargo test >NUL 2>&1"));
    assert!(runs(&["cargo test"], "cargo test 2>nul"));
}

/// Every segment of a compound command must be allowed.
#[test]
fn every_segment_of_a_compound_command_must_be_allowed() {
    assert!(runs(
        &["cargo test", "cargo build"],
        "cargo test && cargo build"
    ));
    assert!(runs(
        &["cargo test", "cargo build"],
        "cargo test; cargo build"
    ));
    assert!(runs(
        &["cargo test", "cargo build"],
        "cargo test || cargo build"
    ));
    assert!(!runs(&["cargo test"], "cargo test && cargo build"));
}

/// `find` is offered as a rule but its executing and deleting forms ask.
#[test]
fn a_saved_find_asks_for_its_executing_and_deleting_forms() {
    for command in ["find . -name x", "find src -type f | head -5"] {
        assert!(runs(&["find"], command), "{command}");
    }
    for command in [
        "find . -delete",
        "find . -name x -exec rm {} ;",
        "find . -execdir rm {} ;",
        "find . -ok rm {} ;",
        "find . -okdir rm {} ;",
        "find . -fprint out",
        "find . -fprint0 out",
        "find . -fprintf out x",
        "find . -fls out",
        "cargo test && find . -delete",
    ] {
        assert!(!runs(&["find", "cargo test"], command), "{command}");
    }
}

/// `git config` runs for reads and asks for anything that writes: a written
/// pager, alias or hook command would run on the next vetted `git`.
#[test]
fn a_saved_git_config_asks_for_writes() {
    for command in [
        "git config user.name",
        "git config --get user.name",
        "git config --list",
        "git config --global user.name",
    ] {
        assert!(runs(&["git config"], command), "{command}");
    }
    for command in [
        "git config user.name evil",
        "git config core.pager evil",
        "git config --global core.pager evil",
        "git config --add a b",
        "git config --unset a",
        "git config --edit",
        "git config -e",
    ] {
        assert!(!runs(&["git config"], command), "{command}");
    }
}

/// A workspace-relative script runs only when it resolves inside the workspace.
#[test]
fn a_saved_script_runs_only_inside_the_workspace() {
    let ws = scratch("script");
    std::fs::create_dir_all(ws.join("scripts")).unwrap();
    std::fs::write(ws.join("scripts/test.sh"), "#!/bin/sh\n").unwrap();
    std::fs::create_dir_all(ws.join("sub")).unwrap();
    std::fs::write(ws.join("sub/run.sh"), "#!/bin/sh\n").unwrap();
    let outside = scratch("outside");
    std::fs::create_dir_all(outside.join("scripts")).unwrap();
    std::fs::write(outside.join("scripts/test.sh"), "#!/bin/sh\n").unwrap();
    let rules = saved(&["./scripts/test.sh", "./run.sh"]);
    let decide_in = |command: &str| decide(&rules, command, Some(&ws));
    assert_eq!(
        decide_in("./scripts/test.sh --fast"),
        CommandDecision::Allow
    );
    assert_eq!(decide_in("cd sub && ./run.sh"), CommandDecision::Allow);
    assert_ne!(
        decide_in("./run.sh"),
        CommandDecision::Allow,
        "no such script"
    );
    let escaped = format!("{}/scripts/test.sh", outside.display());
    for command in [
        "../x/scripts/test.sh",
        "scripts/../scripts/test.sh",
        &escaped,
    ] {
        assert_ne!(decide_in(command), CommandDecision::Allow, "{command}");
    }
}

#[cfg(unix)]
#[test]
fn a_saved_script_behind_a_link_out_of_the_workspace_asks() {
    let outside = scratch("outside-link");
    std::fs::create_dir_all(outside.join("scripts")).unwrap();
    std::fs::write(outside.join("scripts/test.sh"), "#!/bin/sh\n").unwrap();
    let linked = scratch("linked");
    std::os::unix::fs::symlink(outside.join("scripts"), linked.join("scripts")).unwrap();
    assert_ne!(
        decide(
            &saved(&["./scripts/test.sh"]),
            "./scripts/test.sh",
            Some(&linked)
        ),
        CommandDecision::Allow,
        "a symlink out of the workspace"
    );
}

/// A rule the user wrote in configuration behaves as it always did: the guards
/// belong to saved rules only, and plumbing is a loosening for every rule.
#[test]
fn a_user_stated_rule_is_not_guarded() {
    let ws = scratch("user");
    std::fs::create_dir_all(ws.join("scripts")).unwrap();
    std::fs::write(ws.join("scripts/test.sh"), "#!/bin/sh\n").unwrap();
    for (rule, command) in [
        ("find", "find . -delete"),
        ("find", "find . -name x -exec rm {} \\;"),
        ("git config", "git config user.name evil"),
        ("git config", "git config --add a b"),
        ("./scripts/test.sh", "./scripts/test.sh"),
        ("./missing.sh", "./missing.sh"),
    ] {
        let rules = stated(rule);
        assert_eq!(
            decide(&rules, command, Some(&ws)),
            CommandDecision::Allow,
            "{command}"
        );
    }
    assert!(
        runs(&["cargo test"], "cargo test 2>&1 | tail -3"),
        "plumbing is for every rule"
    );
}
