//! The grammar table: the prefixes an approved command may be saved as, and
//! every construct that is refused, each with its own reason.

use super::{AlwaysRefusal, always_allow_prefix};
use crate::{CommandRule, CommandRules};

fn deny(rules: &[&str]) -> CommandRules {
    CommandRules {
        deny: rules
            .iter()
            .map(|rule| CommandRule::parse(rule).expect("a valid test rule"))
            .collect(),
        ..Default::default()
    }
}

fn offer(command: &str) -> Result<String, AlwaysRefusal> {
    always_allow_prefix(command, &CommandRules::default(), None)
}

/// A plain program with a plain argument is offered as exactly its first two
/// words, whatever follows.
#[test]
fn a_plain_program_and_subcommand_is_offered_as_its_two_word_prefix() {
    for (command, prefix) in [
        ("cargo test", "cargo test"),
        ("cargo test -p saya-cli -- --nocapture", "cargo test"),
        ("git   status", "git status"),
        ("npm run build", "npm run"),
        ("cargo test \"x\"", "cargo test"),
        ("cargo test ../../x", "cargo test"),
        ("cargo test ~", "cargo test"),
        ("make build", "make build"),
        ("cargo.exe build", "cargo.exe build"),
    ] {
        assert_eq!(offer(command), Ok(prefix.to_owned()), "{command}");
    }
}

/// Every refused construct, with the reason it is refused for. The refusal
/// order is part of the table: the first matching construct names itself.
#[test]
fn every_refused_construct_is_refused_with_its_own_reason() {
    use AlwaysRefusal::*;
    for (command, reason) in [
        ("", Empty),
        ("   ", Empty),
        ("cargo", ProgramOnly),
        ("ls", ProgramOnly),
        ("FOO=1 cargo test", EnvAssignment),
        ("CI=true cargo test", EnvAssignment),
        ("cargo test <<EOF\nx\nEOF", Heredoc),
        ("cat <<'EOF'", Heredoc),
        ("echo $(whoami)", Substitution),
        ("echo `whoami`", Substitution),
        ("diff <(ls) x", Substitution),
        ("tee >(cat) x", Substitution),
        ("cargo test > out.txt", Redirection),
        ("cargo test >> out.txt", Redirection),
        ("cargo test 2>&1", Redirection),
        ("cargo test < in.txt", Redirection),
        ("cargo test &> out", Redirection),
        ("cargo test | sh", Compound),
        ("cargo test | tee out", Compound),
        ("cargo test && rm x", Compound),
        ("cargo test || true", Compound),
        ("cargo test; rm x", Compound),
        ("cargo test &", Compound),
        ("cargo test\nrm x", Compound),
        ("cargo test\rrm x", Compound),
        ("c*rgo test", Glob),
        ("ca?go test", Glob),
        ("[c]argo test", Glob),
        ("cd sub && cargo test", Compound),
        ("cargo 'unbalanced", NotPlain),
        ("cargo \"unbalanced", NotPlain),
        ("cargo te\\st", NotPlain),
        ("./run.sh test", PathProgram),
        ("/bin/rm file", PathProgram),
        ("../x test", PathProgram),
        ("tools\\x test", PathProgram),
        ("sh -c 'ls'", Interpreter),
        ("bash script.sh", Interpreter),
        ("zsh -c ls", Interpreter),
        ("python -c print(1)", Interpreter),
        ("python3 -c x", Interpreter),
        ("node -e x", Interpreter),
        ("perl -e x", Interpreter),
        ("ruby -e x", Interpreter),
        ("pwsh -Command x", Interpreter),
        ("powershell -c x", Interpreter),
        ("cmd /c dir", Interpreter),
        ("deno eval x", Interpreter),
        ("env cargo test", Launcher),
        ("sudo cargo test", Launcher),
        ("xargs rm", Launcher),
        ("timeout 5 cargo", Launcher),
        ("nohup cargo test", Launcher),
        ("command ls x", Launcher),
        ("exec ls x", Launcher),
        ("eval ls x", Launcher),
        ("find . -exec rm", Launcher),
        ("cargo --version", FlagAfterProgram),
        ("git -C x push", FlagAfterProgram),
        ("ls -la", FlagAfterProgram),
        ("cargo ..", NotPlain),
        ("cargo test 'unbalanced", NotPlain),
        ("cargo test \"unbalanced", NotPlain),
        ("python3 tools/check.py --all", Interpreter),
        ("cargo t$HOME", NotPlain),
        ("cargo t{a,b}", NotPlain),
    ] {
        let got = offer(command);
        assert_eq!(got, Err(reason), "{command:?}");
    }
}

/// A command over the rule ceiling is not offered, and neither is one with a
/// control character.
#[test]
fn an_unboundable_command_is_refused() {
    let long = format!("cargo test {}", "a".repeat(300));
    assert_eq!(offer(&long), Err(AlwaysRefusal::TooLong));
    assert_eq!(offer("cargo test\u{7}"), Err(AlwaysRefusal::NotPlain));
}

/// A deny rule keeps the offer from being made: the prefix, or the command
/// that carries it, would be refused by the rule anyway.
#[test]
fn a_denied_program_or_prefix_is_never_offered() {
    let rules = deny(&["cargo publish", "git"]);
    assert_eq!(
        always_allow_prefix("cargo publish --dry-run", &rules, None),
        Err(AlwaysRefusal::Denied)
    );
    assert_eq!(
        always_allow_prefix("git status", &rules, None),
        Err(AlwaysRefusal::Denied)
    );
    assert_eq!(
        always_allow_prefix("cargo test", &rules, None),
        Ok("cargo test".to_owned())
    );
}

/// A deny rule longer than the prefix still refuses the command that matches
/// it, and leaves the shorter commands offered.
#[test]
fn a_deny_rule_longer_than_the_prefix_refuses_only_what_it_matches() {
    let rules = deny(&["cargo test -p secret"]);
    assert_eq!(
        always_allow_prefix("cargo test -p secret", &rules, None),
        Err(AlwaysRefusal::Denied)
    );
    assert_eq!(
        always_allow_prefix("cargo test -p other", &rules, None),
        Ok("cargo test".to_owned())
    );
}

/// Programs whose longer forms destroy or exfiltrate are never offered, one
/// family at a time; the same table refuses a stored rule on load.
#[test]
fn destructive_programs_are_never_offered() {
    for (family, commands) in [
        (
            "files",
            &[
                "rm x",
                "rmdir x",
                "dd if=a",
                "truncate x",
                "shred x",
                "RM x",
                "rm.exe x",
            ][..],
        ),
        ("ownership", &["chmod x y", "chown x y", "chgrp x y"][..]),
        ("process", &["kill 1", "pkill x", "killall x"][..]),
        (
            "network",
            &[
                "curl x",
                "wget x",
                "nc x",
                "ncat x",
                "scp a b",
                "rsync a b",
                "ftp x",
                "sftp x",
            ][..],
        ),
        (
            "git",
            &[
                "git push origin",
                "git reset x",
                "git clean x",
                "git rebase x",
                "git filter-branch x",
                "git gc x",
                "git update-ref x",
                "GIT push x",
            ][..],
        ),
    ] {
        for command in commands {
            let command = command.replace("GIT", "git").replace("RM", "rm");
            assert_eq!(
                offer(&command),
                Err(AlwaysRefusal::Destructive),
                "{family}: {command}"
            );
        }
    }
}

/// The narrowed table: copy, move, link, install, `tee` as a program, and the
/// git subcommands that only change the working tree or configuration, are
/// offered like any other program.
#[test]
fn the_narrowed_destructive_table_offers_copy_move_link_install_and_local_git() {
    for (command, prefix) in [
        ("cp a b", "cp a"),
        ("mv a b", "mv a"),
        ("ln a b", "ln a"),
        ("install a b", "install a"),
        ("tee x", "tee x"),
        ("git checkout main", "git checkout"),
        ("git restore x", "git restore"),
        ("git config user.name", "git config"),
    ] {
        assert_eq!(offer(command), Ok(prefix.to_owned()), "{command}");
    }
}

#[test]
fn read_only_git_and_other_tools_are_still_offered() {
    for command in ["git status", "git diff --stat", "git log -5", "cargo build"] {
        assert!(offer(command).is_ok(), "{command}");
    }
}

#[test]
fn a_stored_destructive_prefix_is_not_offerable() {
    for prefix in ["rm x", "git push origin", "curl x", "chmod x y"] {
        assert!(!super::is_offerable_prefix(prefix), "{prefix}");
    }
    for prefix in ["git status", "cp a", "git checkout", "git config"] {
        assert!(super::is_offerable_prefix(prefix), "{prefix}");
    }
}
